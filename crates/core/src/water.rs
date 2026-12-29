//! The water a hollow holds. From a place, water runs down to the bottom of the hollow it gathers in; from there it rises, over
//! the lowest ground at its shore first, until it would run out: over a pass into lower ground, off the edge of the layer, or
//! into ground without heights. Not a flood: no rain, no flow and no time, only the ground below a level.

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::ffi::CString;
use std::path::Path;

use gdal::DriverManager;
use gdal::raster::{Buffer, RasterCreationOptions};

use crate::areas::PixelAreas;
use crate::compute::succeeded;
use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};
use crate::made_by::{Recording, place_words};
use crate::new_file::NewFile;
use crate::placed::Affine;
use crate::raster::{BandInfo, Raster, Window};
use crate::relief::metres_of;
use crate::table::{Cell, Table};

/// The side of the squares of cells that are read and kept together.
const TILE: usize = 256;
/// The cells that water reaches, over which it is worked out on a coarser level. With the squares they lie in, about 1 GB.
const MOST_CELLS: usize = 40_000_000;
const MOST_TILES: usize = 1536;
/// Steps of the curve kept while the water rises. Past it, every other one is dropped.
const MOST_STAGES: usize = 1 << 20;
/// The levels of the curve that is handed over.
pub const CURVE_STEPS: usize = 200;
/// How deep a hollow must be to hold the water at first, in the unit of the heights: the ground of a survey has many small ones.
pub const LEAST_DEPTH: f64 = 0.1;
/// The neighbours of a cell.
const AROUND: [(isize, isize); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
    (1, -1),
];

/// How to fill a hollow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Filling {
    /// The height of the water. `None` for the height at which the hollow spills over. A level above it spreads over the
    /// spill to all the ground below it that the water reaches, as in a bathtub.
    pub level: Option<f64>,
    /// Hollows that are less deep than this, in the unit of the heights, are passed over.
    pub least_depth: f64,
}

impl Default for Filling {
    fn default() -> Self {
        Filling {
            level: None,
            least_depth: LEAST_DEPTH,
        }
    }
}

/// Where water runs out of a hollow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outlet {
    /// Over a pass, into lower ground.
    Pass,
    /// Off the edge of the layer.
    Edge,
    /// Into ground without heights.
    NoData,
}

impl Outlet {
    /// As scripts read it.
    pub fn name(self) -> &'static str {
        match self {
            Outlet::Pass => "pass",
            Outlet::Edge => "edge",
            Outlet::NoData => "no data",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spill {
    /// The level of the water when it runs out.
    pub height: f64,
    /// Where, in the coordinates of the raster, or of the map for [`crate::PlacedRaster::water`].
    pub place: (f64, f64),
    pub outlet: Outlet,
}

/// The water at a level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage {
    pub level: f64,
    pub area: f64,
    pub volume: f64,
}

/// The water of a hollow.
#[derive(Debug, Clone, PartialEq)]
pub struct Water {
    /// The height of the ground at the place given.
    pub clicked: f64,
    /// Where water from there gathers, and the height of the ground there.
    pub bottom: (f64, f64),
    pub bottom_height: f64,
    /// Where the hollow spills over.
    pub spill: Spill,
    /// Whether the hollow holds water up to the place given, at least as deep as asked. When not, the water from the place
    /// runs out at `spill`, off the layer or into ground without heights, and the water is what it fills on its way.
    pub holds_water: bool,
    /// The height of the water, in the unit of the heights.
    pub level: f64,
    /// Under the water, in square metres, or square units of the raster when `in_metres` is false.
    pub area: f64,
    /// In cubic metres, or the area times the unit of the heights when `in_metres` is false.
    pub volume: f64,
    /// The greatest depth, in the unit of the heights. 0 without water.
    pub deepest: f64,
    pub in_metres: bool,
    /// That of the heights.
    pub unit: Option<String>,
    /// The area and the volume at levels from the bottom up to that of the water, or of the spill when that is higher.
    pub curve: Vec<Stage>,
    /// How many pixels of the raster each cell spans across and down: 1 at full detail, more when the water reaches too
    /// many pixels to work it out at full detail.
    pub reduction: usize,
    /// Metres in the unit of the heights, or 1 when `in_metres` is false.
    metres: f64,
    depths: Depths,
    recording: Recording,
}

/// The depth of the water on a grid, to draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthGrid {
    pub width: usize,
    pub height: usize,
    /// Of its cells, as GDAL gives one.
    pub transform: [f64; 6],
    /// That of the raster.
    pub crs: Option<Crs>,
    /// Row by row, in the unit of the heights. Not a number where it is dry.
    pub depths: Vec<f32>,
}

/// The depth of the water in the squares of cells that it reaches.
#[derive(Debug, Clone, PartialEq)]
struct Depths {
    /// Of the cells of the level.
    transform: [f64; 6],
    crs: Option<Crs>,
    /// The squares, in cells, each with a depth for each of its cells, not a number where it is dry.
    tiles: Vec<(Window, Vec<f32>)>,
}

impl Water {
    /// The mean depth under the water, in the unit of the heights. `None` without water.
    pub fn mean_depth(&self) -> Option<f64> {
        (self.area > 0.0).then(|| self.volume / self.area / self.metres)
    }

    /// Writes the depth of the water as a GeoTIFF file of 32-bit floats, with no data where it is dry. It covers the
    /// rectangle around the water, on the cells it was worked out on. `sources` are the files it is made from, which it can
    /// never replace. With `record`, the file says how it was made.
    pub fn write_depths(
        &self,
        result: &Path,
        sources: &[&Path],
        overwrite: bool,
        record: bool,
    ) -> Result<()> {
        let tiles = &self.depths.tiles;
        let Some(around) = tiles
            .iter()
            .map(|(window, _)| *window)
            .reduce(Window::around)
        else {
            return Err(Error::new("there is no water to write"));
        };
        let new = NewFile::create(result, sources, overwrite)?;
        engine::forget_error();
        let options = RasterCreationOptions::from_iter([
            "TILED=YES",
            "COMPRESS=DEFLATE",
            "PREDICTOR=3",
            "BIGTIFF=IF_SAFER",
        ]);
        let dataset = DriverManager::get_driver_by_name("GTiff")?
            .create_with_band_type_with_options::<f32, _>(
                new.path(),
                around.width,
                around.height,
                1,
                &options,
            )
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        let mut dataset = dataset;
        let corner = Affine(self.depths.transform).apply((around.x as f64, around.y as f64));
        let [_, across, x_down, _, y_across, down] = self.depths.transform;
        dataset.set_geo_transform(&[corner.0, across, x_down, corner.1, y_across, down])?;
        if let Some(crs) = &self.depths.crs {
            dataset.set_spatial_ref(&crs.reference()?)?;
        }
        if record {
            self.recording.write(&mut dataset)?;
        }
        {
            let mut band = dataset.rasterband(1)?;
            band.set_no_data_value(Some(f64::NAN))?;
            if let Some(unit) = &self.unit {
                let unit = CString::new(unit.as_str())
                    .map_err(|_| Error::new("the unit of the heights has no name"))?;
                // SAFETY: the handle belongs to the band, and GDAL copies the text.
                succeeded(unsafe {
                    gdal_sys::GDALSetRasterUnitType(band.c_rasterband(), unit.as_ptr())
                })?;
            }
            // Squares that the water does not reach stay without data.
            for y in (0..around.height).step_by(TILE) {
                for x in (0..around.width).step_by(TILE) {
                    let part = (TILE.min(around.width - x), TILE.min(around.height - y));
                    let mut nothing = Buffer::new(part, vec![f32::NAN; part.0 * part.1]);
                    band.write((x as isize, y as isize), part, &mut nothing)?;
                }
            }
            for (window, depths) in tiles {
                let at = (
                    (window.x - around.x) as isize,
                    (window.y - around.y) as isize,
                );
                let part = (window.width, window.height);
                band.write(at, part, &mut Buffer::new(part, depths.clone()))?;
            }
        }
        dataset.close()?;
        if let Some(error) = engine::failure() {
            return Err(error);
        }
        new.finish()
    }

    /// The depth of the water on the rectangle around it, with at most `most` cells along each side: each cell of the grid has
    /// the greatest depth of those of the water that it covers, so that narrow water is not lost. `None` without water.
    pub fn depth_grid(&self, most: usize) -> Option<DepthGrid> {
        let tiles = &self.depths.tiles;
        let around = tiles
            .iter()
            .map(|(window, _)| *window)
            .reduce(Window::around)?;
        let step = around.width.max(around.height).div_ceil(most.max(1)).max(1);
        let (width, height) = (around.width.div_ceil(step), around.height.div_ceil(step));
        let mut depths = vec![f32::NAN; width * height];
        for (window, values) in tiles {
            for (index, &depth) in values.iter().enumerate() {
                if depth.is_nan() {
                    continue;
                }
                let x = (window.x - around.x + index % window.width) / step;
                let y = (window.y - around.y + index / window.width) / step;
                let deepest = &mut depths[y * width + x];
                if deepest.is_nan() || depth > *deepest {
                    *deepest = depth;
                }
            }
        }
        let corner = Affine(self.depths.transform).apply((around.x as f64, around.y as f64));
        let [_, across, x_down, _, y_across, down] =
            self.depths.transform.map(|it| it * step as f64);
        Some(DepthGrid {
            width,
            height,
            transform: [corner.0, across, x_down, corner.1, y_across, down],
            crs: self.depths.crs.clone(),
            depths,
        })
    }

    /// The curve, a row for each level.
    pub fn table(&self) -> Table {
        let titles = ["level", "area", "volume"];
        let rows = self.curve.iter().map(|stage| {
            vec![
                Cell::Number(stage.level),
                Cell::Number(stage.area),
                Cell::Number(stage.volume),
            ]
        });
        Table::new(titles.map(str::to_owned).to_vec(), rows.collect())
    }

    /// Takes its places to other coordinates.
    pub(crate) fn convert_places(&mut self, convert: impl Fn(&mut [(f64, f64)])) {
        let mut places = [self.bottom, self.spill.place];
        convert(&mut places);
        [self.bottom, self.spill.place] = places;
    }
}

impl Raster {
    /// The water of the hollow that water from a place, in columns and rows, gathers in. `band` holds the heights, counted
    /// from 1.
    pub fn water(
        &self,
        band: usize,
        at: (f64, f64),
        filling: &Filling,
        on_progress: OnProgress,
    ) -> Result<Water> {
        let mut water =
            self.water_within(band, at, filling, (MOST_CELLS, MOST_TILES), on_progress)?;
        let level = match filling.level {
            Some(level) => crate::identify::number_text(level),
            None => "where it spills over".to_owned(),
        };
        water.recording = (Recording::new("water").reading(self))
            .with("Band", band.to_string())
            .with("Place", place_words(self, at))
            .with("Level", level)
            .with(
                "Least depth of a hollow",
                crate::identify::number_text(filling.least_depth),
            );
        Ok(water)
    }

    fn water_within(
        &self,
        band: usize,
        at: (f64, f64),
        filling: &Filling,
        most: (usize, usize),
        on_progress: OnProgress,
    ) -> Result<Water> {
        let about = self.number_band(band)?;
        if filling.level.is_some_and(|level| !level.is_finite()) {
            return Err(Error::new("the level of the water must be a number"));
        }
        if !(filling.least_depth.is_finite() && filling.least_depth >= 0.0) {
            return Err(Error::new(
                "the least depth of a hollow must be a number, 0 or more",
            ));
        }
        let (width, height) = (self.info().width, self.info().height);
        if !(at.0 >= 0.0 && at.1 >= 0.0 && at.0 < width as f64 && at.1 < height as f64) {
            return Err(Error::new("the place lies outside the layer"));
        }
        let mut reduction = 1;
        loop {
            let mut grid = Grid::new(self, band, about, reduction, most.1)?;
            let start = (
                (at.0 as usize / reduction).min(grid.size.0 - 1),
                (at.1 as usize / reduction).min(grid.size.1 - 1),
            );
            match grid.fill(start, filling, most.0, &mut *on_progress) {
                Ok(water) => {
                    // What it reports on the way is a share of the most it could reach.
                    report(&mut *on_progress, 1, 1)?;
                    return Ok(water);
                }
                Err(Stop::TooLarge) if grid.size.0.max(grid.size.1) > 2 => reduction *= 2,
                Err(Stop::TooLarge) => {
                    return Err(Error::new(
                        "the water reaches more ground than can be worked out",
                    ));
                }
                Err(Stop::Failed(error)) => return Err(error),
            }
        }
    }
}

/// Why the water could not be worked out on a level.
enum Stop {
    TooLarge,
    Failed(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Stop::Failed(error)
    }
}

/// A square of cells.
struct Tile {
    /// Not a number without data.
    heights: Vec<f32>,
    /// The lowest level at which the water reaches each cell, once it has.
    reached: Vec<f32>,
    /// Whether each cell is waiting to be reached.
    waiting: Vec<bool>,
}

/// The cells of a raster at a level, read a square at a time.
struct Grid<'a> {
    raster: &'a Raster,
    band: usize,
    about: &'a BandInfo,
    reduction: usize,
    /// In cells.
    size: (usize, usize),
    /// Of the cells.
    transform: [f64; 6],
    areas: PixelAreas,
    tiles: HashMap<(usize, usize), Tile>,
    most_tiles: usize,
}

/// A cell waiting for the water, lowest first, and of those at the same height, the one that waited longest.
#[derive(Debug, Clone, Copy)]
struct Waiting {
    height: f32,
    order: u64,
    cell: (usize, usize),
}

impl PartialEq for Waiting {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Waiting {}

impl PartialOrd for Waiting {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Waiting {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.height.total_cmp(&other.height)).then(self.order.cmp(&other.order))
    }
}

/// The water so far, as the level rises: for each level that it has stood at, how much lies below it.
#[derive(Debug, Clone, Copy)]
struct Sums {
    level: f64,
    /// Of the cells that it reaches at that level or lower.
    area: f64,
    /// Their heights, each times its area.
    heights: f64,
}

/// What the water from one place has done so far.
struct Work {
    clicked: f64,
    filling: Filling,
    /// The bottoms of the hollows it has filled.
    bottoms: HashSet<(usize, usize)>,
    /// The cells it has reached or that wait for it, in the hollow it fills now.
    touched: Vec<(usize, usize)>,
    /// In all hollows together.
    reached: usize,
    most: usize,
}

/// How far the water rose in a hollow.
enum Risen {
    /// It ran over the pass of a shallow hollow, on to the bottom of another.
    Onwards((usize, usize)),
    Found {
        spill: Spill,
        holds_water: bool,
        up_to: f64,
        stages: Vec<Sums>,
    },
}

impl<'a> Grid<'a> {
    fn new(
        raster: &'a Raster,
        band: usize,
        about: &'a BandInfo,
        reduction: usize,
        most_tiles: usize,
    ) -> Result<Self> {
        let info = raster.info();
        let size = (
            info.width.div_ceil(reduction),
            info.height.div_ceil(reduction),
        );
        let [x, across, x_down, y, y_across, down] =
            raster.transform().unwrap_or(Affine::UNPLACED.0);
        let scale = reduction as f64;
        let transform = [
            x,
            across * scale,
            x_down * scale,
            y,
            y_across * scale,
            down * scale,
        ];
        let reference = info.crs.as_ref().map(Crs::reference).transpose()?;
        Ok(Grid {
            raster,
            band,
            about,
            reduction,
            size,
            transform,
            areas: PixelAreas::under(reference.as_ref(), transform, size),
            tiles: HashMap::new(),
            most_tiles,
        })
    }

    /// The cells of a square.
    fn window(&self, (column, row): (usize, usize)) -> Window {
        let (x, y) = (column * TILE, row * TILE);
        Window {
            x,
            y,
            width: TILE.min(self.size.0 - x),
            height: TILE.min(self.size.1 - y),
        }
    }

    fn tile(&mut self, cell: (usize, usize)) -> std::result::Result<(&mut Tile, usize), Stop> {
        let key = (cell.0 / TILE, cell.1 / TILE);
        let window = self.window(key);
        let index = (cell.1 - window.y) * window.width + cell.0 - window.x;
        if !self.tiles.contains_key(&key) {
            if self.tiles.len() >= self.most_tiles {
                return Err(Stop::TooLarge);
            }
            let heights = self.read(window)?;
            let count = heights.len();
            let tile = Tile {
                heights,
                reached: vec![f32::NAN; count],
                waiting: vec![false; count],
            };
            self.tiles.insert(key, tile);
        }
        let tile = self.tiles.get_mut(&key).expect("it was just added");
        Ok((tile, index))
    }

    /// The heights of the cells of a window, as the values stand for them.
    fn read(&self, cells: Window) -> Result<Vec<f32>> {
        let info = self.raster.info();
        let r = self.reduction;
        let pixels = Window {
            x: cells.x * r,
            y: cells.y * r,
            width: ((cells.x + cells.width) * r).min(info.width) - cells.x * r,
            height: ((cells.y + cells.height) * r).min(info.height) - cells.y * r,
        };
        let (across, down) = (cells.width, cells.height);
        let values = self.raster.read(self.band, pixels, across, down)?;
        let opacity = match info.opacity_band == Some(self.band) {
            true => None,
            false => self.raster.opacity(pixels, across, down)?,
        };
        let (times, plus) = self.about.conversion;
        let heights = (values.iter().enumerate()).map(|(index, &value)| {
            let is_hidden = (opacity.as_ref()).is_some_and(|opacity| opacity[index] == 0.0);
            match is_hidden || self.about.is_missing(value) {
                true => f32::NAN,
                false => (value * times + plus) as f32,
            }
        });
        Ok(heights.collect())
    }

    fn height(&mut self, cell: (usize, usize)) -> std::result::Result<f32, Stop> {
        let (tile, index) = self.tile(cell)?;
        Ok(tile.heights[index])
    }

    fn neighbours(&self, (x, y): (usize, usize)) -> impl Iterator<Item = (usize, usize)> + use<> {
        let size = self.size;
        AROUND.into_iter().filter_map(move |(right, down)| {
            let (x, y) = (x.checked_add_signed(right)?, y.checked_add_signed(down)?);
            (x < size.0 && y < size.1).then_some((x, y))
        })
    }

    fn is_on_edge(&self, (x, y): (usize, usize)) -> bool {
        x == 0 || y == 0 || x + 1 == self.size.0 || y + 1 == self.size.1
    }

    fn area(&self, (x, y): (usize, usize), sizes: &mut Vec<f64>) -> f64 {
        self.areas.row(y, x, 1, sizes);
        sizes[0]
    }

    /// The middle of a cell, in the coordinates of the raster.
    fn place(&self, (x, y): (usize, usize)) -> (f64, f64) {
        Affine(self.transform).apply((x as f64 + 0.5, y as f64 + 0.5))
    }

    /// Follows the ground down from a cell, the steepest way, and over flat ground to where it falls again, to the bottom of
    /// the hollow it reaches.
    fn bottom(
        &mut self,
        start: (usize, usize),
        most: usize,
    ) -> std::result::Result<(usize, usize), Stop> {
        let (across, down) = (
            self.transform[1].hypot(self.transform[4]),
            self.transform[2].hypot(self.transform[5]),
        );
        let distance =
            |(right, down_by): (isize, isize)| (right as f64 * across).hypot(down_by as f64 * down);
        let mut at = start;
        let mut steps = 0;
        'down: loop {
            steps += 1;
            if steps > most {
                return Err(Stop::TooLarge);
            }
            let here = f64::from(self.height(at)?);
            let mut steepest: Option<((usize, usize), f64)> = None;
            for (right, down_by) in AROUND {
                let Some(next) =
                    at.0.checked_add_signed(right)
                        .zip(at.1.checked_add_signed(down_by))
                else {
                    continue;
                };
                if next.0 >= self.size.0 || next.1 >= self.size.1 {
                    continue;
                }
                let there = f64::from(self.height(next)?);
                if there < here {
                    let slope = (here - there) / distance((right, down_by));
                    if steepest.is_none_or(|(_, steepest)| slope > steepest) {
                        steepest = Some((next, slope));
                    }
                }
            }
            if let Some((next, _)) = steepest {
                at = next;
                continue;
            }
            // Flat ground: the nearest place on it where the ground falls further.
            let mut seen = HashSet::from([at]);
            let mut queue = VecDeque::from([at]);
            while let Some(cell) = queue.pop_front() {
                for next in self.neighbours(cell).collect::<Vec<_>>() {
                    let there = f64::from(self.height(next)?);
                    if there < here {
                        at = next;
                        continue 'down;
                    }
                    if there == here && seen.insert(next) {
                        if seen.len() > most {
                            return Err(Stop::TooLarge);
                        }
                        queue.push_back(next);
                    }
                }
            }
            return Ok(at);
        }
    }

    /// Fills the hollow that water from a cell gathers in.
    fn fill(
        &mut self,
        start: (usize, usize),
        filling: &Filling,
        most: usize,
        on_progress: OnProgress,
    ) -> std::result::Result<Water, Stop> {
        report(&mut *on_progress, 0, most)?;
        let clicked = f64::from(self.height(start)?);
        if clicked.is_nan() {
            return Err(Error::new("there is no height at that place").into());
        }
        let mut bottom = self.bottom(start, most)?;
        let mut work = Work {
            clicked,
            filling: *filling,
            bottoms: HashSet::new(),
            touched: Vec::new(),
            reached: 0,
            most,
        };
        loop {
            match self.rise(bottom, &mut work, &mut *on_progress)? {
                Risen::Onwards(next) => bottom = next,
                Risen::Found {
                    spill,
                    holds_water,
                    up_to,
                    stages,
                } => {
                    let bottom_height = f64::from(self.height(bottom)?);
                    let water = Water {
                        clicked,
                        bottom: self.place(bottom),
                        bottom_height,
                        spill,
                        holds_water,
                        level: up_to,
                        area: 0.0,
                        volume: 0.0,
                        deepest: 0.0,
                        in_metres: self.areas.in_metres(),
                        unit: self.about.height_unit().map(str::to_owned),
                        curve: Vec::new(),
                        reduction: self.reduction,
                        metres: 1.0,
                        depths: Depths {
                            transform: self.transform,
                            crs: self.raster.info().crs.clone(),
                            tiles: Vec::new(),
                        },
                        recording: Recording::default(),
                    };
                    let mut water = self.measured(water, &stages).map_err(Stop::Failed)?;
                    water.level = filling.level.unwrap_or(up_to);
                    return Ok(water);
                }
            }
        }
    }

    /// Raises the water from the bottom of a hollow until it runs out of it. A hollow less deep than asked lets the water run
    /// on over its pass, down to the next one, unless that is one it came from: then they fill together.
    fn rise(
        &mut self,
        bottom: (usize, usize),
        work: &mut Work,
        on_progress: OnProgress,
    ) -> std::result::Result<Risen, Stop> {
        for cell in work.touched.drain(..) {
            let key = (cell.0 / TILE, cell.1 / TILE);
            let window = self.window(key);
            let index = (cell.1 - window.y) * window.width + cell.0 - window.x;
            let tile = self.tiles.get_mut(&key).expect("touched cells were read");
            tile.reached[index] = f32::NAN;
            tile.waiting[index] = false;
        }
        work.bottoms.insert(bottom);
        let bottom_height = f64::from(self.height(bottom)?);
        let (clicked, filling) = (work.clicked, work.filling);
        // As the heights are held: a level that is the height of the ground does not reach above it by what rounding took.
        let asked = filling.level.map(|level| f64::from(level as f32));
        // The spill, whether the hollow holds water, and the level up to which the water is worked out. A pass with lower ground
        // beyond it that is not as high as the place given is no spill: the water fills both sides, as in a bathtub.
        let decide = |spill: Spill| -> Option<(Spill, bool, f64)> {
            let holds =
                spill.height > clicked && spill.height - bottom_height >= filling.least_depth;
            match holds || spill.outlet != Outlet::Pass {
                true => Some((spill, holds, asked.unwrap_or(spill.height))),
                false => None,
            }
        };

        let mut queue = BinaryHeap::new();
        let mut order = 0_u64;
        queue.push(Reverse(Waiting {
            height: bottom_height as f32,
            order,
            cell: bottom,
        }));
        {
            let (tile, index) = self.tile(bottom)?;
            tile.waiting[index] = true;
        }
        work.touched.push(bottom);
        let mut level = bottom_height;
        // The cell at which the level last rose, which is the pass when the water then runs into lower ground.
        let mut raised_at = bottom;
        let mut passed: Option<f64> = None;
        let mut sums = Sums {
            level,
            area: 0.0,
            heights: 0.0,
        };
        let mut stages: Vec<Sums> = Vec::new();
        let mut found: Option<(Spill, bool, f64)> = None;
        let mut sizes = Vec::new();
        while let Some(&Reverse(next)) = queue.peek() {
            let height = f64::from(next.height);
            if let Some((_, _, up_to)) = found
                && height.max(level) >= up_to
            {
                break;
            }
            queue.pop();
            let cell = next.cell;
            if height > level {
                stages.push(sums);
                if stages.len() > MOST_STAGES {
                    let mut index = 0;
                    stages.retain(|_| {
                        index += 1;
                        index % 2 == 1
                    });
                }
                level = height;
                raised_at = cell;
            } else if height < level && found.is_none() && passed != Some(level) {
                passed = Some(level);
                if level - bottom_height < filling.least_depth {
                    let onwards = self.bottom(cell, work.most)?;
                    if !work.bottoms.contains(&onwards) {
                        return Ok(Risen::Onwards(onwards));
                    }
                } else {
                    found = decide(Spill {
                        height: level,
                        place: self.place(raised_at),
                        outlet: Outlet::Pass,
                    });
                }
            }
            let area = self.area(cell, &mut sizes);
            sums.level = level;
            sums.area += area;
            sums.heights += height * area;
            {
                let (tile, index) = self.tile(cell)?;
                tile.reached[index] = level as f32;
            }
            work.reached += 1;
            if work.reached.is_multiple_of(65_536) {
                report(on_progress, work.reached, work.most)?;
            }
            if work.reached > work.most || queue.len() > work.most {
                return Err(Stop::TooLarge);
            }

            let mut outlet = self.is_on_edge(cell).then_some(Outlet::Edge);
            for neighbour in self.neighbours(cell).collect::<Vec<_>>() {
                let (tile, index) = self.tile(neighbour)?;
                let height = tile.heights[index];
                if height.is_nan() {
                    outlet = outlet.or(Some(Outlet::NoData));
                    continue;
                }
                if !tile.waiting[index] {
                    tile.waiting[index] = true;
                    work.touched.push(neighbour);
                    order += 1;
                    queue.push(Reverse(Waiting {
                        height,
                        order,
                        cell: neighbour,
                    }));
                }
            }
            if let Some(outlet) = outlet
                && found.is_none()
            {
                found = decide(Spill {
                    height: level,
                    place: self.place(cell),
                    outlet,
                });
            }
        }
        stages.push(sums);
        let Some((spill, holds_water, up_to)) = found else {
            return Err(Error::new("the water found no way out").into());
        };
        Ok(Risen::Found {
            spill,
            holds_water,
            up_to,
            stages,
        })
    }

    /// The area, the volume, the depths and the curve of the water at its level.
    fn measured(&self, mut water: Water, stages: &[Sums]) -> Result<Water> {
        let metres = match water.in_metres {
            true => metres_of(self.about.height_unit())?,
            false => 1.0,
        };
        let level = water.level;
        let (mut area, mut volume, mut deepest) = (0.0, 0.0, 0.0_f64);
        let mut sizes = Vec::new();
        let mut keys: Vec<&(usize, usize)> = self.tiles.keys().collect();
        keys.sort_unstable();
        for key in keys {
            let tile = &self.tiles[key];
            let window = self.window(*key);
            let mut depths = vec![f32::NAN; tile.heights.len()];
            let mut is_wet = false;
            for row in 0..window.height {
                self.areas
                    .row(window.y + row, window.x, window.width, &mut sizes);
                for (column, &size) in sizes.iter().enumerate() {
                    let index = row * window.width + column;
                    let height = f64::from(tile.heights[index]);
                    // Not reached, or only at the level itself or above it.
                    if tile.reached[index].is_nan() || f64::from(tile.reached[index]) >= level {
                        continue;
                    }
                    let depth = level - height;
                    area += size;
                    volume += depth * size;
                    deepest = deepest.max(depth);
                    depths[index] = depth as f32;
                    is_wet = true;
                }
            }
            if is_wet {
                water.depths.tiles.push((window, depths));
            }
        }
        water.area = area;
        water.volume = volume * metres;
        water.deepest = deepest;
        water.metres = metres;
        water.curve = curve(
            stages,
            water.bottom_height,
            level.max(water.spill.height),
            metres,
        );
        Ok(water)
    }
}

/// The area and the volume at evenly spaced levels from the bottom up to `top`.
fn curve(stages: &[Sums], bottom: f64, top: f64, metres: f64) -> Vec<Stage> {
    if top.partial_cmp(&bottom) != Some(Ordering::Greater) {
        return Vec::new();
    }
    (1..=CURVE_STEPS)
        .map(|step| {
            let level = bottom + (top - bottom) * step as f64 / CURVE_STEPS as f64;
            // The cells under the water at a level are those it reached below that level.
            let below = stages.partition_point(|sums| sums.level < level);
            let (area, heights) = match below.checked_sub(1) {
                Some(index) => (stages[index].area, stages[index].heights),
                None => (0.0, 0.0),
            };
            Stage {
                level,
                area,
                volume: (level * area - heights) * metres,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;

    use super::*;

    /// A round bowl 10 m deep, with a notch at 15 m from it to the right edge.
    fn bowl(x: usize, y: usize) -> f32 {
        let distance = (x as f64 - 64.0).hypot(y as f64 - 64.0);
        let mut height = (10.0 + 10.0 * (distance / 40.0).powi(2)).min(20.0);
        if (63..=65).contains(&y) && x >= 64 {
            height = height.min(15.0);
        }
        height as f32
    }

    #[test]
    fn water_that_reaches_more_cells_than_allowed_is_worked_out_on_a_coarser_level() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("bowl.tif");
        test_files::write_surface(&file, (128, 128), 1.0, bowl);
        let raster = Raster::open(&file).unwrap();
        let filling = Filling::default();
        let at = (64.5, 64.5);
        let mut go = |_| ControlFlow::Continue(());
        let fine = raster.water(1, at, &filling, &mut go).unwrap();
        assert_eq!(fine.reduction, 1);
        assert_eq!(fine.spill.height, 15.0);
        // About 2000 cells lie under the water at full detail.
        assert!(fine.area > 1500.0 && fine.area < 3000.0, "{}", fine.area);
        let coarse = raster
            .water_within(1, at, &filling, (1500, MOST_TILES), &mut go)
            .unwrap();
        assert_eq!(coarse.reduction, 2);
        assert_eq!(coarse.spill.height, 15.0);
        assert!(
            (coarse.area / fine.area - 1.0).abs() < 0.1,
            "{} {}",
            coarse.area,
            fine.area
        );
        assert!((coarse.volume / fine.volume - 1.0).abs() < 0.1);
        // Too few squares for even one, at any level.
        let error = raster
            .water_within(1, at, &filling, (MOST_CELLS, 0), &mut go)
            .unwrap_err();
        assert!(error.to_string().contains("more ground"), "{error}");
    }
}
