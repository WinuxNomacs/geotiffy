//! What changed between two surveys of the same ground: the cut and the fill, and the areas of each.

use std::cell::{self, RefCell};
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::DriverManager;
use gdal::raster::{Buffer, RasterBand, RasterCreationOptions};
use gdal::vector::{Geometry, OGRFieldType};

use crate::convert::about_making;
use crate::crs::Crs;
use crate::cut::Outlines;
use crate::engine;
use crate::error::{Error, Result};
use crate::features::refuse_unwritten_changes;
use crate::job::OnProgress;
use crate::lines::{Field, LineFile};
use crate::new_file::NewFile;
use crate::placed::{Affine, Area};
use crate::polygonize::{MOST_POLYGONS, NO_VALUE, copy_polygons, draw};
use crate::raster::Raster;
use crate::relief::metres_of;
use crate::table::{Cell, Table};
use crate::within::Within;

/// Each group that areas are put together from takes memory: with this many, about 1.3 GB.
const MOST_PIECES: usize = 20_000_000;

/// How much was taken away and how much was added. Volumes and areas are not negative.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CutAndFill {
    /// Where the ground was lowered by as much as is not ignored, or more.
    pub cut: f64,
    pub cut_area: f64,
    /// Where it was raised so.
    pub fill: f64,
    pub fill_area: f64,
    /// What was lowered and raised by less, and is ignored, with its area. Ground that did not change at all is in that area too.
    pub ignored_cut: f64,
    pub ignored_fill: f64,
    pub ignored_area: f64,
    /// Where one of them has no data.
    pub area_without_data: f64,
    /// The most that the ground was lowered and raised anywhere, in the unit of the heights of the later survey. `None` without
    /// any cut or fill.
    pub largest_cut: Option<f64>,
    pub largest_fill: Option<f64>,
    /// Whether volumes are in cubic metres and areas in square metres. If not, a height counts as it is, and areas are in
    /// square units of the raster.
    pub in_metres: bool,
}

impl CutAndFill {
    /// What was added less what was taken away.
    pub fn net(&self) -> f64 {
        self.fill - self.cut
    }

    /// In one row.
    pub fn table(&self) -> Table {
        Table::new(CutAndFill::titles(), vec![self.cells()])
    }

    /// The same for everything, and below it for each area with a name.
    pub fn table_with(&self, within: &[(String, CutAndFill)]) -> Table {
        let mut titles = CutAndFill::titles();
        titles.insert(0, "name".to_owned());
        let row = |name: &str, change: &CutAndFill| {
            let mut cells = change.cells();
            cells.insert(0, Cell::Text(name.to_owned()));
            cells
        };
        let areas = within.iter().map(|(name, change)| row(name, change));
        let rows = std::iter::once(row("Everywhere", self)).chain(areas);
        Table::new(titles, rows.collect())
    }

    fn titles() -> Vec<String> {
        let titles = [
            "cut",
            "fill",
            "net",
            "cut_area",
            "fill_area",
            "ignored_cut",
            "ignored_fill",
            "ignored_area",
            "area_without_data",
            "largest_cut",
            "largest_fill",
        ];
        titles.map(str::to_owned).to_vec()
    }

    fn cells(&self) -> Vec<Cell> {
        vec![
            Cell::Number(self.cut),
            Cell::Number(self.fill),
            Cell::Number(self.net()),
            Cell::Number(self.cut_area),
            Cell::Number(self.fill_area),
            Cell::Number(self.ignored_cut),
            Cell::Number(self.ignored_fill),
            Cell::Number(self.ignored_area),
            Cell::Number(self.area_without_data),
            self.largest_cut.into(),
            self.largest_fill.into(),
        ]
    }
}

impl ChangedAreas {
    /// One row for each numbered area.
    pub fn table(&self) -> Table {
        let titles = [
            "number", "change", "pixels", "area", "volume", "largest", "west", "south", "east",
            "north",
        ];
        let rows = self.areas.iter().map(|area| {
            let Area {
                west,
                south,
                east,
                north,
            } = area.bounds;
            vec![
                Cell::Count(area.number as u64),
                Cell::Text(change_name(area.is_cut).to_owned()),
                Cell::Count(area.pixels),
                Cell::Number(area.area),
                Cell::Number(area.volume),
                Cell::Number(area.largest),
                Cell::Number(west),
                Cell::Number(south),
                Cell::Number(east),
                Cell::Number(north),
            ]
        });
        Table::new(titles.map(str::to_owned).to_vec(), rows.collect())
    }
}

/// What a file of areas says that an area is.
fn change_name(is_cut: bool) -> &'static str {
    if is_cut { "cut" } else { "fill" }
}

/// What the heights in a band of an earlier survey are multiplied by to be in the unit of those of a later one.
pub fn height_ratio(
    after: &Raster,
    band: usize,
    before: &Raster,
    before_band: usize,
) -> Result<f64> {
    let own = after.number_band(band)?.height_unit();
    let others = before.number_band(before_band)?.height_unit();
    if others == own {
        return Ok(1.0);
    }
    let length = metres_of(others).map_err(|error| error.context(before.info().path.display()))?;
    Ok(length / metres_of(own)?)
}

/// How the areas of cut and fill are found.
#[derive(Debug, Clone, PartialEq)]
pub struct Changing {
    /// Changes of the height by less than this are ignored, in the unit of the heights of the later survey.
    pub ignore_below: f64,
    /// Areas of fewer pixels are not numbered. With 1, every one is.
    pub smallest: usize,
    /// More numbered areas than this are refused before any is drawn.
    pub most: usize,
    /// Other files that the user takes the areas together with, which the result never replaces.
    pub made_from: Vec<PathBuf>,
}

impl Default for Changing {
    fn default() -> Self {
        Changing {
            ignore_below: 0.0,
            smallest: 1,
            most: MOST_POLYGONS,
            made_from: Vec::new(),
        }
    }
}

/// A patch of cut or of fill whose pixels touch each other.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangedArea {
    /// From 1 on, the largest volume first.
    pub number: usize,
    pub is_cut: bool,
    pub pixels: u64,
    pub area: f64,
    /// Not negative.
    pub volume: f64,
    /// The most that it was lowered or raised, as [`CutAndFill::largest_cut`].
    pub largest: f64,
    /// Where it lies, in the coordinates of the later survey.
    pub bounds: Area,
}

/// What [`write_change_areas`] has found and written.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangedAreas {
    pub totals: CutAndFill,
    /// By their numbers.
    pub areas: Vec<ChangedArea>,
    /// The areas of fewer pixels than the smallest, which are not numbered, and their volumes of cut and fill. The totals
    /// count them.
    pub left_out: usize,
    pub left_out_cut: f64,
    pub left_out_fill: f64,
}

impl Raster {
    /// How a band of this surface, a later survey, differs from that of an earlier one of the same ground, which is brought onto
    /// its pixels. Bands are counted from 1, and heights are what their values stand for.
    pub fn cut_and_fill(
        &self,
        band: usize,
        before: &Raster,
        before_band: usize,
        ignore_below: f64,
        on_progress: OnProgress,
    ) -> Result<CutAndFill> {
        let summing = Summing::new(self, band, before, before_band, ignore_below, None)?;
        let summing = summing.go(on_progress, &mut |_, _| Ok(()))?;
        Ok(summing.change())
    }

    /// The same inside each of the outlines, in their order. A pixel in several of them counts in each.
    pub fn cut_and_fill_within(
        &self,
        band: usize,
        before: &Raster,
        before_band: usize,
        ignore_below: f64,
        outlines: &Outlines,
        on_progress: OnProgress,
    ) -> Result<Vec<CutAndFill>> {
        let outlines = Some(outlines);
        let summing = Summing::new(self, band, before, before_band, ignore_below, outlines)?;
        let summing = summing.go(on_progress, &mut |_, _| Ok(()))?;
        Ok(summing.changes().collect())
    }
}

/// Writes a polygon around each patch of cut and each patch of fill, numbered by volume, with what it is, its area, its volume and
/// its largest change: to GeoJSON, a Shapefile or a GeoPackage, by the ending of the name. Also sums up the change as
/// [`Raster::cut_and_fill`] does.
#[allow(clippy::too_many_arguments)]
pub fn write_change_areas(
    after: &Raster,
    band: usize,
    before: &Raster,
    before_band: usize,
    how: &Changing,
    result: &Path,
    overwrite: bool,
    on_progress: OnProgress,
) -> Result<ChangedAreas> {
    let write = || {
        let file = LineFile::named(result)?;
        if file == LineFile::Dxf {
            return Err(Error::new(
                "areas are written to GeoJSON, a Shapefile or a GeoPackage",
            ));
        }
        if how.most == 0 {
            return Err(Error::new("the most areas to allow is 1 or more"));
        }
        if how.smallest == 0 {
            return Err(Error::new(
                "the smallest area to number has 1 pixel or more",
            ));
        }
        let summing = Summing::new(after, band, before, before_band, how.ignore_below, None)?;
        let sources: Vec<&Path> = [&after.info().path, &before.info().path]
            .into_iter()
            .chain(&how.made_from)
            .map(PathBuf::as_path)
            .collect();
        let new = NewFile::create_with(result, file.others(), &sources, overwrite)?;
        if file == LineFile::GeoPackage {
            refuse_unwritten_changes(result)?;
        }
        let crs = after.info().crs.as_ref();
        let transform = after.transform().unwrap_or(Affine::UNPLACED.0);
        let to_pixels = Affine(transform)
            .inverse()
            .ok_or_else(|| Error::new("its pixels have no size"))?;
        let folder = new.path().parent().expect("it lies in a folder");
        let (values, drawn) = (folder.join("~classes.tif"), folder.join("~areas.gpkg"));

        let (on_progress, done) = (RefCell::new(on_progress), cell::Cell::new(0.0));
        let note = |part: f64| {
            done.set(part);
            (*on_progress.borrow_mut())(part)
        };
        let look = || match note(done.get()) {
            ControlFlow::Continue(()) => Ok(()),
            ControlFlow::Break(()) => Err(Error::cancelled()),
        };

        // The classes, -1 for cut and 1 for fill, go to a file that GDAL draws, and the patches are found on the way.
        let (width, height) = (after.info().width, after.info().height);
        let classes = Classes::create(&values, (width, height), crs, transform)?;
        let mut band = classes.band()?;
        let mut labels = Labels::new();
        let mut row_classes = Vec::with_capacity(width);
        let summing = summing.go(&mut |part| note(part * 0.4), &mut |row, pixels| {
            row_classes.clear();
            row_classes.extend(pixels.iter().map(|pixel| pixel.class));
            let whole: Vec<i32> = (row_classes.iter())
                .map(|&class| match class {
                    0 => NO_VALUE,
                    class => i32::from(class),
                })
                .collect();
            let mut buffer = Buffer::new((width, 1), whole);
            band.write((0, row as isize), (width, 1), &mut buffer)?;
            labels.add(row, pixels)
        })?;
        classes.close()?;
        let totals = summing.change();
        let own = summing.own;

        let groups = labels.groups();
        let (mut kept, small): (Vec<Group>, Vec<Group>) =
            (groups.iter().cloned()).partition(|group| group.pixels >= how.smallest as u64);
        let left_out_volume = |is_cut: bool| {
            let of_kind = small.iter().filter(|group| group.is_cut == is_cut);
            of_kind.map(|group| group.volume).sum::<f64>() * own
        };
        match kept.len() {
            0 if small.is_empty() => {
                return Err(Error::new(match how.ignore_below > 0.0 {
                    true => "nothing changed by as much as is not ignored",
                    false => "nothing changed where both have data",
                }));
            }
            0 => {
                return Err(Error::new(format!(
                    "every area of cut and fill is smaller than {} pixels",
                    how.smallest
                )));
            }
            many if many > how.most => {
                return Err(Error::new(format!(
                    "it would make {many} areas, and at most {} are allowed: ignore larger changes, number only larger areas, or allow more",
                    how.most
                )));
            }
            _ => {}
        }
        kept.sort_by(|one, other| {
            (other.volume.total_cmp(&one.volume)).then(one.first.cmp(&other.first))
        });
        let numbers: HashMap<(u32, u32), usize> = (kept.iter().enumerate())
            .map(|(index, group)| (group.first, index))
            .collect();

        draw(&values, &drawn, crs, false, &mut |part| {
            note(0.4 + part * 0.4)
        })?;
        let columns = [
            ("number", OGRFieldType::OFTInteger),
            ("change", OGRFieldType::OFTString),
            ("area", OGRFieldType::OFTReal),
            ("volume", OGRFieldType::OFTReal),
            ("largest", OGRFieldType::OFTReal),
        ];
        let count = groups.len() as u64;
        let written = file.write_areas(new.path(), "areas", crs, &columns, &look, |fill| {
            copy_polygons(&drawn, count, &note, &mut |_, polygon| {
                let Some(&index) = first_pixel(&polygon, to_pixels).and_then(|it| numbers.get(&it))
                else {
                    return Ok(());
                };
                let group = &kept[index];
                let number = i32::try_from(index + 1).expect("at most a million");
                let fields = [
                    Field::Whole(number),
                    Field::Text(change_name(group.is_cut)),
                    Field::Number(group.area),
                    Field::Number(group.volume * own),
                    Field::Number(group.largest),
                ];
                fill(&fields, polygon)
            })
        })?;
        if written != kept.len() {
            return Err(Error::new(format!(
                "GDAL drew {written} of the {} areas",
                kept.len()
            )));
        }
        if note(1.0).is_break() {
            return Err(Error::cancelled());
        }
        new.finish()?;
        let areas = (kept.iter().enumerate())
            .map(|(index, group)| ChangedArea {
                number: index + 1,
                is_cut: group.is_cut,
                pixels: group.pixels,
                area: group.area,
                volume: group.volume * own,
                largest: group.largest,
                bounds: group.bounds(transform),
            })
            .collect();
        Ok(ChangedAreas {
            totals,
            areas,
            left_out: small.len(),
            left_out_cut: left_out_volume(true),
            left_out_fill: left_out_volume(false),
        })
    };
    write().map_err(|error| {
        let doing = format_args!(
            "cannot write the areas of cut and fill to {}",
            result.display()
        );
        about_making(error, doing)
    })
}

/// The pixel of a polygon that comes first from the top left, row after row: the top left corner of its outer ring, in rows and
/// columns.
fn first_pixel(polygon: &Geometry, to_pixels: Affine) -> Option<(u32, u32)> {
    let ring = polygon.get_geometry(0);
    let corners = (0..ring.point_count() as i32).map(|index| {
        let (x, y, _) = ring.get_point(index);
        let (column, row) = to_pixels.apply((x, y));
        (row.round() as u32, column.round() as u32)
    });
    corners.min()
}

/// What one pixel has become.
#[derive(Clone, Copy)]
pub(crate) struct Pixel {
    /// -1 for cut, 1 for fill, 0 for neither.
    pub(crate) class: i8,
    /// By how much its height changed, not a number without data, and the ground it covers.
    pub(crate) change: f64,
    area: f64,
}

/// Sums up the change, pixel by pixel.
pub(crate) struct Summing<'a> {
    within: Within<'a>,
    /// What the heights of the earlier survey are multiplied by to be in the unit of the later one.
    ratio: f64,
    /// What heights times areas are multiplied by to be volumes.
    own: f64,
    ignore_below: f64,
    /// One for each outline, or one for everything.
    changes: Vec<CutAndFill>,
}

impl<'a> Summing<'a> {
    pub(crate) fn new(
        after: &'a Raster,
        band: usize,
        before: &'a Raster,
        before_band: usize,
        ignore_below: f64,
        outlines: Option<&Outlines>,
    ) -> Result<Self> {
        if !(ignore_below.is_finite() && ignore_below >= 0.0) {
            return Err(Error::new(
                "the changes to ignore are those smaller than a number, 0 or more",
            ));
        }
        let about = after.number_band(band)?;
        let ratio = height_ratio(after, band, before, before_band)?;
        let within = Within::new(&[(after, band), (before, before_band)], false, outlines)?;
        let own = match within.in_metres() {
            true => metres_of(about.height_unit())?,
            false => 1.0,
        };
        let change = CutAndFill {
            in_metres: within.in_metres(),
            ..CutAndFill::default()
        };
        let changes = vec![change; within.count()];
        Ok(Summing {
            within,
            ratio,
            own,
            ignore_below,
            changes,
        })
    }

    /// Reads them all, and hands over each row of pixels with its number. With outlines, only the pixels inside them.
    pub(crate) fn go(
        mut self,
        on_progress: OnProgress,
        take: &mut dyn FnMut(usize, &[Pixel]) -> Result<()>,
    ) -> Result<Self> {
        let mut pixels = Vec::new();
        let within = &self.within;
        let (changes, ratio, ignore_below) = (&mut self.changes, self.ratio, self.ignore_below);
        within.each_row(on_progress, &mut |row| {
            pixels.clear();
            let change = &mut changes[row.zone];
            let pairs = row.bands[0].iter().zip(row.bands[1]);
            for (((&after, &before), &area), &is_inside) in pairs.zip(row.areas).zip(row.inside) {
                if !is_inside {
                    continue;
                }
                let height = after - before * ratio;
                let class = match height {
                    _ if height.is_nan() => {
                        change.area_without_data += area;
                        0
                    }
                    _ if height.abs() < ignore_below || height == 0.0 => {
                        change.ignored_area += area;
                        match height > 0.0 {
                            true => change.ignored_fill += height * area,
                            false => change.ignored_cut -= height * area,
                        }
                        0
                    }
                    _ if height > 0.0 => {
                        change.fill += height * area;
                        change.fill_area += area;
                        change.largest_fill = Some(change.largest_fill.unwrap_or(0.0).max(height));
                        1
                    }
                    _ => {
                        change.cut -= height * area;
                        change.cut_area += area;
                        change.largest_cut = Some(change.largest_cut.unwrap_or(0.0).max(-height));
                        -1
                    }
                };
                pixels.push(Pixel {
                    class,
                    change: height.abs(),
                    area,
                });
            }
            take(row.row, &pixels)
        })?;
        for (index, change) in self.changes.iter_mut().enumerate() {
            change.area_without_data += self.within.beside(index);
        }
        Ok(self)
    }

    /// That of everything, or of the first outline.
    pub(crate) fn change(&self) -> CutAndFill {
        self.changes().next().expect("one at least")
    }

    fn changes(&self) -> impl Iterator<Item = CutAndFill> {
        let own = self.own;
        self.changes.iter().map(move |change| CutAndFill {
            cut: change.cut * own,
            fill: change.fill * own,
            ignored_cut: change.ignored_cut * own,
            ignored_fill: change.ignored_fill * own,
            ..*change
        })
    }
}

/// The file of the classes that GDAL draws.
struct Classes {
    dataset: gdal::Dataset,
}

impl Classes {
    fn create(
        file: &Path,
        (width, height): (usize, usize),
        crs: Option<&Crs>,
        transform: [f64; 6],
    ) -> Result<Self> {
        engine::forget_error();
        let options =
            RasterCreationOptions::from_iter(["COMPRESS=ZSTD", "ZSTD_LEVEL=1", "BIGTIFF=IF_SAFER"]);
        let mut dataset = DriverManager::get_driver_by_name("GTiff")?
            .create_with_band_type_with_options::<i32, _>(file, width, height, 1, &options)
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        dataset.set_geo_transform(&transform)?;
        if let Some(crs) = crs {
            dataset.set_spatial_ref(&crs.reference()?)?;
        }
        dataset
            .rasterband(1)?
            .set_no_data_value(Some(f64::from(NO_VALUE)))?;
        Ok(Classes { dataset })
    }

    fn band(&self) -> Result<RasterBand<'_>> {
        Ok(self.dataset.rasterband(1)?)
    }

    fn close(self) -> Result<()> {
        self.dataset.close()?;
        engine::failure().map_or(Ok(()), Err)
    }
}

/// A patch of pixels of one class that touch, as far as it has been found.
#[derive(Debug, Clone)]
struct Group {
    is_cut: bool,
    /// The row and the column of the pixel that comes first.
    first: (u32, u32),
    pixels: u64,
    area: f64,
    /// Heights times areas.
    volume: f64,
    largest: f64,
    /// The first and the last column and row.
    columns: (u32, u32),
    rows: (u32, u32),
}

impl Group {
    fn bounds(&self, transform: [f64; 6]) -> Area {
        let affine = Affine(transform);
        let (left, right) = (f64::from(self.columns.0), f64::from(self.columns.1) + 1.0);
        let (top, bottom) = (f64::from(self.rows.0), f64::from(self.rows.1) + 1.0);
        let corners = [(left, top), (right, top), (right, bottom), (left, bottom)];
        Area::around(corners.into_iter().map(|corner| affine.apply(corner))).expect("four corners")
    }

    fn take(&mut self, other: &Group) {
        self.pixels += other.pixels;
        self.area += other.area;
        self.volume += other.volume;
        self.largest = self.largest.max(other.largest);
        self.columns = (
            self.columns.0.min(other.columns.0),
            self.columns.1.max(other.columns.1),
        );
        self.rows = (self.rows.0.min(other.rows.0), self.rows.1.max(other.rows.1));
    }
}

/// A pixel that belongs to no group.
const NONE: u32 = u32::MAX;

/// Finds the patches, row after row, with pixels that touch at a side, as GDAL draws them. Holds the groups of two rows only,
/// and what it knows of each group.
struct Labels {
    above: Vec<i8>,
    above_groups: Vec<u32>,
    classes: Vec<i8>,
    groups: Vec<u32>,
    /// Which group each group has been found to be part of. A group whose parent is itself holds what is known of all.
    parents: Vec<u32>,
    found: Vec<Group>,
}

impl Labels {
    fn new() -> Self {
        Labels {
            above: Vec::new(),
            above_groups: Vec::new(),
            classes: Vec::new(),
            groups: Vec::new(),
            parents: Vec::new(),
            found: Vec::new(),
        }
    }

    fn root(&mut self, mut group: u32) -> u32 {
        while self.parents[group as usize] != group {
            let parent = self.parents[group as usize];
            self.parents[group as usize] = self.parents[parent as usize];
            group = parent;
        }
        group
    }

    /// The group that came first goes on: it has the first pixel.
    fn join(&mut self, one: u32, other: u32) -> u32 {
        let (one, other) = (self.root(one), self.root(other));
        if one == other {
            return one;
        }
        let (kept, joined) = (one.min(other), one.max(other));
        self.parents[joined as usize] = kept;
        let taken = self.found[joined as usize].clone();
        self.found[kept as usize].take(&taken);
        kept
    }

    fn add(&mut self, row: usize, pixels: &[Pixel]) -> Result<()> {
        let at_row = u32::try_from(row).map_err(|_| Error::new("it has too many rows"))?;
        self.classes.clear();
        self.groups.clear();
        for (x, pixel) in pixels.iter().enumerate() {
            let class = pixel.class;
            self.classes.push(class);
            if class == 0 {
                self.groups.push(NONE);
                continue;
            }
            let mut group = NONE;
            if x > 0 && self.classes[x - 1] == class {
                group = self.groups[x - 1];
            }
            if self.above.get(x) == Some(&class) {
                let above = self.above_groups[x];
                group = match group {
                    NONE => above,
                    group => self.join(group, above),
                };
            }
            let column = x as u32;
            let own = Group {
                is_cut: class < 0,
                first: (at_row, column),
                pixels: 1,
                area: pixel.area,
                volume: pixel.change * pixel.area,
                largest: pixel.change,
                columns: (column, column),
                rows: (at_row, at_row),
            };
            match group {
                NONE => {
                    if self.parents.len() >= MOST_PIECES {
                        return Err(Error::new(format!(
                            "its areas of cut and fill are put together from more than {} million pieces, which need too much memory: ignore larger changes, or take a part of it",
                            MOST_PIECES / 1_000_000
                        )));
                    }
                    group = self.parents.len() as u32;
                    self.parents.push(group);
                    self.found.push(own);
                }
                group => {
                    let root = self.root(group);
                    self.found[root as usize].take(&own);
                }
            }
            self.groups.push(group);
        }
        std::mem::swap(&mut self.above, &mut self.classes);
        std::mem::swap(&mut self.above_groups, &mut self.groups);
        Ok(())
    }

    /// Each patch once.
    fn groups(&mut self) -> Vec<Group> {
        let roots =
            (0..self.parents.len() as u32).filter(|&group| self.parents[group as usize] == group);
        roots
            .map(|group| self.found[group as usize].clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(class: i8, change: f64) -> Pixel {
        Pixel {
            class,
            change,
            area: 2.0,
        }
    }

    fn labelled(rows: &[&str]) -> Vec<Group> {
        let mut labels = Labels::new();
        for (row, text) in rows.iter().enumerate() {
            let pixels: Vec<Pixel> = (text.chars())
                .map(|it| match it {
                    '-' => pixel(-1, 1.0),
                    '+' => pixel(1, 3.0),
                    _ => pixel(0, 0.0),
                })
                .collect();
            labels.add(row, &pixels).unwrap();
        }
        let mut groups = labels.groups();
        groups.sort_by_key(|group| group.first);
        groups
    }

    #[test]
    fn pixels_that_touch_at_a_side_form_one_patch_and_at_a_corner_two() {
        let groups = labelled(&[
            "--.+", //
            ".-.+", //
            "+...", //
        ]);
        let found: Vec<_> = (groups.iter())
            .map(|group| (group.first, group.is_cut, group.pixels))
            .collect();
        assert_eq!(
            found,
            [((0, 0), true, 3), ((0, 3), false, 2), ((2, 0), false, 1)]
        );
        assert_eq!(groups[1].volume, 2.0 * 3.0 * 2.0);
        assert_eq!((groups[0].columns, groups[0].rows), ((0, 1), (0, 1)));
    }

    #[test]
    fn a_patch_that_joins_up_further_down_keeps_its_first_pixel_and_all_its_pixels() {
        // A U, whose arms meet only in the last row, and another patch inside.
        let groups = labelled(&[
            "+.+..+", //
            "+.+..+", //
            "+-+..+", //
            "++++++", //
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!((groups[0].first, groups[0].pixels), ((0, 0), 15));
        assert_eq!((groups[0].columns, groups[0].rows), ((0, 5), (0, 3)));
        assert_eq!((groups[1].first, groups[1].is_cut), ((2, 1), true));
    }
}
