//! Every place where water stands over a whole layer: the hollows that filling raises, each with its size, where it runs over
//! and what holds the water there. Worked out from a [`FlowField`], a tile at a time: the pieces of a hollow in neighbouring
//! tiles are joined along their edges, since cells under water that touch always stand at one level.

use std::path::Path;

use gdal::DriverManager;
use gdal::raster::{Buffer, RasterCreationOptions};
use gdal::vector::OGRFieldType;

use super::drained::{Target, target};
use super::field::{Reader, new_shapes};
use super::layout::{AROUND, pairs, ring_of};
use super::{FlowField, Heights, Source, in_turn};
use crate::engine;
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};
use crate::lines::Field;
use crate::polygonize::{copy_polygons, draw};
use crate::pond_checks::{CHECK_COLUMNS, PondCheck, check_fields};
use crate::raster::{Raster, Window};

/// How far from the place where a hollow runs over the ground under its water is looked at, to say what holds it, in metres: from
/// where an edge that a drone sees blurred is over, to its foot, and then farther away.
const FOOT: (f64, f64) = (0.1, 0.2);
const BEHIND: (f64, f64) = (0.3, 0.5);
/// A step rises at least so much, in metres. Less is within the noise of a survey.
const LEAST_STEP: f64 = 0.015;
/// So much of the whole rise is at the edge itself when it is a step. Of an even slope it would be less than half.
const AT_ONCE: f64 = 0.6;

/// Where a place lies, as cells of a grid over the layer say.
pub(crate) const UNSEEN: u8 = 1;
pub(crate) const NEAR_BUILDING: u8 = 2;
pub(crate) const ROOF: u8 = 4;

/// What stands around, on cells of a grid over the layer.
pub(crate) struct Surroundings {
    /// How many pixels of the layer a cell is wide and high, and how many cells lie in a row.
    pub(crate) pixels: (usize, usize),
    pub(crate) columns: usize,
    pub(crate) flags: Vec<u8>,
}

impl Surroundings {
    pub(crate) fn at(&self, (x, y): (usize, usize)) -> u8 {
        self.flags[(y / self.pixels.1) * self.columns + x / self.pixels.0]
    }
}

/// A place where water stands once enough of it has run there.
#[derive(Debug, Clone, PartialEq)]
pub struct Pond {
    /// From 1, the one that holds the most first.
    pub number: u32,
    /// The middle of its deepest pixel, in the coordinates of the raster.
    pub deepest: (f64, f64),
    /// How deep it is there, and the height of the water when it is full, in the unit of the heights.
    pub depth: f64,
    pub level: f64,
    /// Under its water, in square metres.
    pub area: f64,
    /// Of its water, in cubic metres. Where areas are in units of the raster, area times depth.
    pub volume: f64,
    /// The area that drains into it and through it, in square metres.
    pub drains: f64,
    /// Where it runs over, in the coordinates of the raster.
    pub spill: (f64, f64),
    pub place: PondPlace,
    /// How much of its area nobody has seen, from 0 to 1: under trees, or at the edge of the survey.
    pub unseen: f64,
    /// What holds the water where it runs over. `None` where that was not seen.
    pub held_by: Option<Holding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PondPlace {
    Ground,
    AgainstBuilding,
    Roof,
}

impl PondPlace {
    /// As files and scripts name it.
    pub fn name(self) -> &'static str {
        match self {
            PondPlace::Ground => "ground",
            PondPlace::AgainstBuilding => "building",
            PondPlace::Roof => "roof",
        }
    }
}

/// What holds the water of a pond where it runs over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Holding {
    /// An edge, such as that of the next slab, a kerb or a wall, which rises so much at once: in metres.
    Step(f64),
    /// Ground that rises gently: so much over the last half metre, in metres.
    Rise(f64),
}

impl Holding {
    pub fn name(self) -> &'static str {
        match self {
            Holding::Step(_) => "step",
            Holding::Rise(_) => "rise",
        }
    }

    pub fn height(self) -> f64 {
        match self {
            Holding::Step(height) | Holding::Rise(height) => height,
        }
    }
}

impl Pond {
    /// What files say about it, with its size between what comes before and after.
    pub(crate) fn fields(&self, size: Vec<Field>) -> Vec<Field> {
        let mut fields = vec![
            Field::Whole(self.number as i32),
            Field::Text(self.place.name()),
        ];
        fields.extend(size);
        fields.extend([
            Field::Number(self.drains),
            Field::Number(self.unseen),
            (self.held_by).map_or(Field::Empty, |it| Field::Text(it.name())),
            (self.held_by).map_or(Field::Empty, |it| Field::Number(it.height())),
        ]);
        fields
    }
}

/// Of the values in a column of a file of ponds.
pub(crate) fn kind_of(column: &str) -> OGRFieldType::Type {
    match column {
        "number" | "on_path" => OGRFieldType::OFTInteger,
        "place" | "held_by" | "state" | "note" => OGRFieldType::OFTString,
        _ => OGRFieldType::OFTReal,
    }
}

/// The columns of the polygons that [`Ponds::write`] writes.
pub const POND_COLUMNS: [&str; 10] = [
    "number", "place", "depth", "level", "area", "volume", "drains", "unseen", "held_by", "rise",
];

/// Which hollows count: smaller ones are only counted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Least {
    /// In the unit of the heights.
    pub(crate) depth: f64,
    /// In square metres.
    pub(crate) area: f64,
}

/// What a piece of a hollow in one tile adds up to.
#[derive(Clone, Copy)]
struct Piece {
    cells: u64,
    area: f64,
    /// Depth times area.
    volume: f64,
    unseen: f64,
    roof: f64,
    is_near_building: bool,
    depth: f32,
    deepest: (usize, usize),
    /// What drains through the cell where the most water leaves it, that cell, and the one it runs to.
    exit: Option<(f32, (usize, usize))>,
    /// What drains through all the cells where water leaves it: over a level rim it leaves at many, each with a part.
    drains: f64,
}

impl Piece {
    const NONE: Piece = Piece {
        cells: 0,
        area: 0.0,
        volume: 0.0,
        unseen: 0.0,
        roof: 0.0,
        is_near_building: false,
        depth: 0.0,
        deepest: (0, 0),
        exit: None,
        drains: 0.0,
    };

    fn reaches(&mut self, depth: f32, cell: (usize, usize)) {
        let is_first = (cell.1, cell.0) < (self.deepest.1, self.deepest.0);
        if depth > self.depth || (depth == self.depth && is_first) {
            (self.depth, self.deepest) = (depth, cell);
        }
    }

    fn leaves(&mut self, drained: f32, to: (usize, usize)) {
        self.drains += f64::from(drained);
        self.leaves_most(drained, to);
    }

    fn leaves_most(&mut self, drained: f32, to: (usize, usize)) {
        // Of two alike the upper left one, so that the tiles make no difference.
        let is_more = |(most, at): (f32, (usize, usize))| {
            drained > most || (drained == most && (to.1, to.0) < (at.1, at.0))
        };
        if self.exit.is_none_or(is_more) {
            self.exit = Some((drained, to));
        }
    }

    fn add(&mut self, other: &Piece) {
        self.cells += other.cells;
        self.area += other.area;
        self.volume += other.volume;
        self.unseen += other.unseen;
        self.roof += other.roof;
        self.is_near_building |= other.is_near_building;
        self.reaches(other.depth, other.deepest);
        self.drains += other.drains;
        if let Some((drained, to)) = other.exit {
            self.leaves_most(drained, to);
        }
    }
}

/// The hollows of a layer, and which cells belong to each.
pub(crate) struct Ponds {
    pub(crate) list: Vec<Pond>,
    /// The deepest cell of each.
    pub(crate) deepest: Vec<(usize, usize)>,
    /// How many are smaller than asked.
    pub(crate) smaller: usize,
    /// For each tile, where the numbers of its pieces begin.
    starts: Vec<usize>,
    /// The number of the pond of each piece, 0 for none.
    numbers: Vec<u32>,
}

/// The cells under water of a tile that touch, at a side or a corner, with a number for each piece from 1 on. 0 is dry.
fn label(depths: &[f32], (width, height): (usize, usize)) -> (Vec<u32>, usize) {
    let mut labels = vec![0u32; depths.len()];
    let mut count = 0;
    let mut open = Vec::new();
    for start in 0..depths.len() {
        if labels[start] != 0 || depths[start].is_nan() || depths[start] <= 0.0 {
            continue;
        }
        count += 1;
        labels[start] = count;
        open.push(start);
        while let Some(at) = open.pop() {
            let (x, y) = (at % width, at / width);
            for (right, down) in AROUND {
                let (Some(x), Some(y)) = (x.checked_add_signed(right), y.checked_add_signed(down))
                else {
                    continue;
                };
                let next = y * width + x;
                if x < width && y < height && labels[next] == 0 && depths[next] > 0.0 {
                    labels[next] = count;
                    open.push(next);
                }
            }
        }
    }
    (labels, count as usize)
}

/// The first of the pieces that one is joined with.
fn first_of(joined: &mut [usize], mut at: usize) -> usize {
    while joined[at] != at {
        joined[at] = joined[joined[at]];
        at = joined[at];
    }
    at
}

/// What one tile gives: its pieces, the labels along its edge, and the cells there whose water runs into another tile, with
/// what drains through each.
struct Found {
    pieces: Vec<Piece>,
    ring: Vec<u32>,
    beyond: Vec<(u32, f32, (usize, usize))>,
}

impl FlowField {
    /// `heights` are those the field was worked out from, and `unit` takes them to metres.
    pub(crate) fn ponds(
        &self,
        raster: &Raster,
        band: usize,
        unit: f64,
        least: Least,
        around: &Surroundings,
        on_progress: OnProgress,
    ) -> Result<Ponds> {
        self.check(raster)?;
        let about = raster.number_band(band)?;
        let mut heights = Heights {
            raster,
            band,
            about,
        };
        self.ponds_of(&mut heights, unit, least, around, on_progress)
    }

    pub(super) fn ponds_of(
        &self,
        heights: &mut dyn Source,
        unit: f64,
        least: Least,
        around: &Surroundings,
        on_progress: OnProgress,
    ) -> Result<Ponds> {
        let layout = &self.layout;
        let count = layout.count();
        let mut found = Vec::with_capacity(count);
        in_turn(
            count,
            |tile| Reader::new(self, true).take(tile),
            |_, read| {
                let window = read.window;
                let size = (window.width, window.height);
                let (labels, pieces) = label(&read.depths, size);
                let mut pieces = vec![Piece::NONE; pieces];
                let mut beyond = Vec::new();
                let areas = self.measures.areas(window);
                for (at, &label) in labels.iter().enumerate() {
                    if label == 0 {
                        continue;
                    }
                    let (x, y) = (at % size.0, at / size.0);
                    let cell = (window.x + x, window.y + y);
                    let piece = &mut pieces[label as usize - 1];
                    let (area, depth) = (areas[at], read.depths[at]);
                    piece.cells += 1;
                    piece.area += area;
                    piece.volume += f64::from(depth) * area;
                    piece.reaches(depth, cell);
                    let flags = around.at(cell);
                    if flags & UNSEEN != 0 {
                        piece.unseen += area;
                    }
                    if flags & ROOF != 0 {
                        piece.roof += area;
                    }
                    piece.is_near_building |= flags & NEAR_BUILDING != 0;
                    match target(at, read.directions[at], size.0, size.1) {
                        Target::Inside(next) if labels[next] == 0 => {
                            let next = (window.x + next % size.0, window.y + next / size.0);
                            piece.leaves(read.drained[at], next);
                        }
                        Target::Inside(_) => {}
                        Target::Beyond => {
                            let way = read.directions[at].trailing_zeros() as usize;
                            if let Some(next) = layout.beside(cell, AROUND[way]) {
                                beyond.push((label, read.drained[at], next));
                            }
                        }
                        // Water never leaves the layer from a cell that filling raised.
                        Target::Nowhere => {}
                    }
                }
                Ok(Found {
                    pieces,
                    ring: ring_of(&labels, size.0, size.1),
                    beyond,
                })
            },
            |tile, part| {
                found.push(part);
                report(on_progress, tile + 1, count)
            },
        )?;

        let mut starts = Vec::with_capacity(count);
        let mut all: Vec<Piece> = Vec::new();
        for part in &mut found {
            starts.push(all.len());
            all.append(&mut part.pieces);
        }
        let mut joined: Vec<usize> = (0..all.len()).collect();
        for (tile, part) in found.iter().enumerate() {
            for pair in pairs(layout, tile) {
                let Some((other, at)) = pair.other else {
                    continue;
                };
                let (one, two) = (part.ring[pair.index], found[other].ring[at]);
                if one != 0 && two != 0 {
                    let one = first_of(&mut joined, starts[tile] + one as usize - 1);
                    let two = first_of(&mut joined, starts[other] + two as usize - 1);
                    joined[one.max(two)] = one.min(two);
                }
            }
        }
        for (tile, part) in found.iter().enumerate() {
            for &(label, drained, next) in &part.beyond {
                let (other, x, y) = layout.find(next);
                let window = layout.window(other);
                let at = super::ring_index((x, y), window.width, window.height)
                    .expect("water enters a tile along its edge");
                if found[other].ring[at] == 0 {
                    all[starts[tile] + label as usize - 1].leaves(drained, next);
                }
            }
        }
        drop(found);
        for at in 0..all.len() {
            let first = first_of(&mut joined, at);
            if first != at {
                let piece = all[at];
                all[first].add(&piece);
            }
        }
        let is_first = |at: &usize| joined[*at] == *at;
        let whole = (0..all.len()).filter(is_first).count();
        let mut kept: Vec<usize> = (0..all.len())
            .filter(is_first)
            .filter(|&at| f64::from(all[at].depth) >= least.depth && all[at].area >= least.area)
            .collect();
        // Those that hold as much in the order of the rows, so that they always come out the same.
        kept.sort_by(|&one, &two| {
            (all[two].volume.total_cmp(&all[one].volume)).then_with(|| {
                let place = |at: usize| (all[at].deepest.1, all[at].deepest.0);
                place(one).cmp(&place(two))
            })
        });
        if kept.len() >= i32::MAX as usize {
            return Err(Error::new("there are too many ponds to number"));
        }
        let mut numbers = vec![0u32; all.len()];
        let mut reader = Reader::new(self, false);
        let mut list = Vec::with_capacity(kept.len());
        for (index, &at) in kept.iter().enumerate() {
            let number = index as u32 + 1;
            numbers[at] = number;
            let piece = &all[at];
            let (_, spill) = piece
                .exit
                .ok_or_else(|| Error::new("water runs into a hollow and never out of it"))?;
            let (x, y) = piece.deepest;
            let lowest = heights.read(Window {
                x,
                y,
                width: 1,
                height: 1,
            })?[0];
            let held_by = match around.at(spill) & UNSEEN != 0 {
                true => None,
                false => self.held_by(spill, unit, heights, &mut reader)?,
            };
            list.push(Pond {
                number,
                deepest: self.middle(piece.deepest),
                depth: f64::from(piece.depth),
                level: lowest + f64::from(piece.depth),
                area: piece.area,
                // In metres all of it, or as areas times heights.
                volume: piece.volume * if self.in_metres() { unit } else { 1.0 },
                drains: piece.drains,
                spill: self.middle(spill),
                place: if piece.roof > piece.area / 2.0 {
                    PondPlace::Roof
                } else if piece.is_near_building {
                    PondPlace::AgainstBuilding
                } else {
                    PondPlace::Ground
                },
                unseen: piece.unseen / piece.area,
                held_by,
            });
        }
        for at in 0..all.len() {
            numbers[at] = numbers[first_of(&mut joined, at)];
        }
        Ok(Ponds {
            smaller: whole - list.len(),
            deepest: kept.iter().map(|&at| all[at].deepest).collect(),
            list,
            starts,
            numbers,
        })
    }

    /// How the ground rises from the water to the cell where a hollow runs over.
    fn held_by(
        &self,
        spill: (usize, usize),
        unit: f64,
        heights: &mut dyn Source,
        reader: &mut Reader,
    ) -> Result<Option<Holding>> {
        let (across, down) = self.measures.lengths[spill.1];
        let reach = |length: f64| ((BEHIND.1 / length).ceil() as usize).clamp(1, 200);
        let (wide, high) = (reach(across), reach(down));
        let (x, y) = (spill.0.saturating_sub(wide), spill.1.saturating_sub(high));
        let window = Window {
            x,
            y,
            width: (spill.0 + wide + 1).min(self.layout.width) - x,
            height: (spill.1 + high + 1).min(self.layout.height) - y,
        };
        let values = heights.read(window)?;
        let at = |(x, y): (usize, usize)| values[(y - window.y) * window.width + x - window.x];
        let level = at(spill);
        let (mut foot, mut behind) = (Vec::new(), Vec::new());
        let mut lowest = level;
        for y in window.y..window.y + window.height {
            for x in window.x..window.x + window.width {
                let away = ((x as f64 - spill.0 as f64) * across)
                    .hypot((y as f64 - spill.1 as f64) * down);
                let beside = x.abs_diff(spill.0) <= 1 && y.abs_diff(spill.1) <= 1;
                let height = at((x, y));
                if (away > BEHIND.1 && !beside)
                    || height.is_nan()
                    || height >= level
                    || reader.cell((x, y))?.2 <= 0.0
                {
                    continue;
                }
                lowest = lowest.min(height);
                if (FOOT.0..=FOOT.1).contains(&away) {
                    foot.push(height);
                } else if away >= BEHIND.0 {
                    behind.push(height);
                }
            }
        }
        if lowest >= level {
            return Ok(None);
        }
        // The middle one, so that the noise of a few pixels makes no step.
        let rise = |heights: &mut Vec<f64>| {
            let middle = heights.len() / 2;
            (!heights.is_empty())
                .then(|| (level - *heights.select_nth_unstable_by(middle, f64::total_cmp).1) * unit)
        };
        let whole = rise(&mut behind);
        // Wider pixels show no edge. A little more than on the map, whose scale is not that of the ground.
        let at_edge = rise(&mut foot).filter(|_| across.max(down) <= FOOT.0 * 1.02);
        Ok(Some(match (at_edge, whole) {
            (Some(edge), whole)
                if edge >= LEAST_STEP && whole.is_none_or(|whole| edge >= whole * AT_ONCE) =>
            {
                Holding::Step(edge)
            }
            _ => Holding::Rise(whole.unwrap_or((level - lowest) * unit)),
        }))
    }
}

impl Ponds {
    /// Writes a polygon around each, with [`POND_COLUMNS`] and then [`CHECK_COLUMNS`], to GeoJSON, a Shapefile or a GeoPackage, by the
    /// ending. `sources` are the files they are made from, which it can never replace. `checks` are what was seen on site at each, for as
    /// many as it has.
    pub(crate) fn write(
        &self,
        field: &FlowField,
        result: &Path,
        sources: &[&Path],
        overwrite: bool,
        checks: &[Option<PondCheck>],
        on_progress: OnProgress,
    ) -> Result<()> {
        let columns: Vec<_> = (POND_COLUMNS.iter().chain(&CHECK_COLUMNS))
            .map(|&name| (name, kind_of(name)))
            .collect();
        field.write_outlines(
            (result, sources, overwrite),
            &columns,
            self.list.len(),
            &mut |path, on_progress| self.write_numbers(field, path, on_progress),
            &|index| {
                let pond = &self.list[index];
                let size = [pond.depth, pond.level, pond.area, pond.volume];
                let mut fields = pond.fields(size.map(Field::Number).into());
                fields.extend(check_fields(checks.get(index).and_then(Option::as_ref)));
                fields
            },
            on_progress,
        )
    }

    /// The number of the pond of each cell, 0 for none, in a GeoTIFF file.
    fn write_numbers(&self, field: &FlowField, path: &Path, on_progress: OnProgress) -> Result<()> {
        field.write_whole_numbers(path, on_progress, &mut |tile| {
            let read = Reader::new(field, false).take(tile)?;
            let (labels, _) = label(&read.depths, (read.window.width, read.window.height));
            let numbers = labels.iter().map(|&label| match label {
                0 => 0,
                label => self.numbers[self.starts[tile] + label as usize - 1] as i32,
            });
            Ok(numbers.collect())
        })
    }
}

impl FlowField {
    /// Writes a whole number for each cell, which `numbers` gives tile by tile, to a GeoTIFF file where 0 is no data.
    pub(super) fn write_whole_numbers(
        &self,
        path: &Path,
        on_progress: OnProgress,
        numbers: &mut dyn FnMut(usize) -> Result<Vec<i32>>,
    ) -> Result<()> {
        engine::forget_error();
        let options = RasterCreationOptions::from_iter([
            "TILED=YES",
            "COMPRESS=ZSTD",
            "ZSTD_LEVEL=1",
            "BIGTIFF=IF_SAFER",
        ]);
        let layout = &self.layout;
        let mut dataset = DriverManager::get_driver_by_name("GTiff")?
            .create_with_band_type_with_options::<i32, _>(
                path,
                layout.width,
                layout.height,
                1,
                &options,
            )
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        dataset.set_geo_transform(&self.transform.0)?;
        if let Some(crs) = &self.crs {
            dataset.set_spatial_ref(&crs.reference()?)?;
        }
        let mut band = dataset.rasterband(1)?;
        band.set_no_data_value(Some(0.0))?;
        for tile in 0..layout.count() {
            let window = layout.window(tile);
            let size = (window.width, window.height);
            let place = (window.x as isize, window.y as isize);
            band.write(place, size, &mut Buffer::new(size, numbers(tile)?))?;
            report(on_progress, tile + 1, layout.count())?;
        }
        dataset.close()?;
        engine::failure().map_or(Ok(()), Err)
    }

    /// Draws a polygon around the cells of each number that `numbers` writes to a GeoTIFF file, and writes them with the values that
    /// `fields` gives for each to GeoJSON, a Shapefile or a GeoPackage, by the ending. `sources` are the files they are made
    /// from, which it can never replace.
    pub(crate) fn write_outlines(
        &self,
        (result, sources, overwrite): (&Path, &[&Path], bool),
        columns: &[(&str, OGRFieldType::Type)],
        count: usize,
        numbers: &mut dyn FnMut(&Path, OnProgress) -> Result<()>,
        fields: &dyn Fn(usize) -> Vec<Field>,
        on_progress: OnProgress,
    ) -> Result<()> {
        if count == 0 {
            return Err(Error::new("there is no pond to write"));
        }
        let (file, new) = new_shapes(result, sources, overwrite)?;
        // Beside the result, and gone with its folder.
        let folder = new.path().parent().expect("it lies in a folder");
        let (values, drawn) = (folder.join("~ponds.tif"), folder.join("~ponds.gpkg"));
        numbers(&values, &mut |done| on_progress(done * 0.4))?;
        let crs = self.crs.as_ref();
        draw(&values, &drawn, crs, true, &mut |done| {
            on_progress(0.4 + done * 0.3)
        })?;
        let on_progress = std::cell::RefCell::new(on_progress);
        let note = |done: f64| (on_progress.borrow_mut())(0.7 + (done - 0.8).max(0.0) * 1.5);
        file.write_areas(new.path(), "ponds", crs, columns, &|| Ok(()), |fill| {
            copy_polygons(&drawn, count as u64, &note, &mut |number, polygon| {
                fill(&fields(number as usize - 1), polygon)
            })
        })?;
        new.finish()
    }
}
