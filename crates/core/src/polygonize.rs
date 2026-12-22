//! Polygons around the pixels of one value that touch each other, such as the classes of a land cover map or the areas of cut and
//! fill.

use std::cell::{Cell, RefCell};
use std::iter;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::cpl::CslStringList;
use gdal::raster::{Buffer, RasterCreationOptions};
use gdal::vector::{FieldDefn, LayerAccess, LayerOptions, OGRFieldType, OGRwkbGeometryType};
use gdal::{Dataset, DriverManager};

use crate::compute::check_rows;
use crate::convert::{ConvertOptions, Outlook, Plan, Resampling, about_making};
use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result};
use crate::features::refuse_unwritten_changes;
use crate::job::{OnProgress, Watcher, watch};
use crate::lines::{Field, LineFile, VALUE, VALUE_COLUMNS, in_transaction};
use crate::new_file::NewFile;
use crate::patches::MOST_PIECES;
use crate::placed::Affine;
use crate::raster::Raster;
use crate::task::values_of;

/// More polygons than this are refused unless more are allowed: a noisy raster makes millions, which few programs can show.
pub const MOST_POLYGONS: usize = 1_000_000;

/// What marks a pixel without data among the values that GDAL reads. No value that is drawn may have it.
pub(crate) const NO_VALUE: i32 = i32::MIN;

/// How to draw the polygons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Polygonize {
    /// Whether pixels that only share a corner lie in one polygon.
    pub with_corners: bool,
    /// Polygons of fewer pixels are left out. With 1, none is.
    pub smallest: usize,
    /// More polygons than this are refused before any is drawn.
    pub most: usize,
}

impl Default for Polygonize {
    fn default() -> Self {
        Polygonize {
            with_corners: false,
            smallest: 1,
            most: MOST_POLYGONS,
        }
    }
}

/// What [`write_polygons`] has written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Polygonized {
    pub polygons: usize,
    /// Those smaller than the smallest to keep.
    pub left_out: usize,
}

/// What [`write_polygons`] would draw its polygons on. Reads none or few of the pixels.
pub fn preview_polygons(source: &Raster, band: usize, options: &ConvertOptions) -> Result<Outlook> {
    let plan = values_of(source, band, &by_nearest(options))?;
    let crs = options.crs.as_ref().or(source.info().crs.as_ref());
    Ok(plan.foretell(&[source], crs))
}

/// Writes a polygon around each group of pixels of a band that have the same value and touch each other, with that value: to
/// GeoJSON, a Shapefile or a GeoPackage, by the ending of the name. Only whole numbers form polygons, and pixels without data form
/// none. A polygon has holes where pixels of other values lie inside it. Of the options, those count that say where the pixels
/// lie; new pixels take the value of the nearest old one unless another rule is chosen.
pub fn write_polygons(
    source: &Raster,
    band: usize,
    how: &Polygonize,
    result: &Path,
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<Polygonized> {
    write_named_polygons(
        source,
        band,
        how,
        (result, "polygons"),
        options,
        on_progress,
    )
}

/// As [`write_polygons`], into a layer of this name where the file has one.
pub(crate) fn write_named_polygons(
    source: &Raster,
    band: usize,
    how: &Polygonize,
    (result, name): (&Path, &str),
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<Polygonized> {
    let write = || {
        let file = LineFile::named(result)?;
        if file == LineFile::Dxf {
            return Err(Error::new(
                "polygons are written to GeoJSON, a Shapefile or a GeoPackage",
            ));
        }
        if how.most == 0 {
            return Err(Error::new("the most polygons to allow is 1 or more"));
        }
        let others = options.made_from.iter().map(PathBuf::as_path);
        let sources: Vec<&Path> = iter::once(source.info().path.as_path())
            .chain(others)
            .collect();
        let new = NewFile::create_with(result, file.others(), &sources, options.overwrite)?;
        if file == LineFile::GeoPackage {
            // What another program has left beside the old file would be taken for changes to the new one.
            refuse_unwritten_changes(result)?;
        }
        let plan = values_of(source, band, &by_nearest(options))?;
        check_rows(plan.window.width)?;
        let crs = options.crs.as_ref().or(source.info().crs.as_ref());
        let transform = plan.transform.unwrap_or(Affine::UNPLACED.0);
        // Beside the result, and gone with its folder. Their names cannot be that of the result.
        let folder = new.path().parent().expect("it lies in a folder");
        let (values, drawn) = (folder.join("~values.tif"), folder.join("~polygons.gpkg"));

        let (on_progress, done) = (RefCell::new(on_progress), Cell::new(0.0));
        let note = |part: f64| {
            done.set(part);
            (*on_progress.borrow_mut())(part)
        };
        let look = || match note(done.get()) {
            ControlFlow::Continue(()) => Ok(()),
            ControlFlow::Break(()) => Err(Error::cancelled()),
        };
        let counter = write_values(
            &plan,
            &values,
            crs,
            transform,
            how.with_corners,
            &mut |part| note(part * 0.3),
        )?;
        match counter.polygons {
            0 => return Err(Error::new("it holds no data there")),
            many if many > how.most as u64 => {
                return Err(Error::new(format!(
                    "it would make {many} polygons, and at most {} are allowed: take larger pixels, remove small patches first, or allow more",
                    how.most
                )));
            }
            _ => {}
        }
        if counter.pieces > MOST_PIECES {
            return Err(Error::new(format!(
                "its polygons are put together from more than {} million pieces, which need too much memory: take a part of it or larger pixels",
                MOST_PIECES / 1_000_000
            )));
        }
        draw(&values, &drawn, crs, how.with_corners, &mut |part| {
            note(0.3 + part * 0.5)
        })?;

        let pixel = (transform[1] * transform[5] - transform[2] * transform[4]).abs();
        let mut left_out = 0;
        let polygons = file.write_areas(new.path(), name, crs, &VALUE_COLUMNS, &look, |fill| {
            copy_polygons(&drawn, counter.polygons, &note, &mut |value, polygon| {
                if how.smallest > 1 && (polygon.area() / pixel).round() < how.smallest as f64 {
                    left_out += 1;
                    return Ok(());
                }
                fill(&[Field::Whole(value)], polygon)
            })
        })?;
        if polygons == 0 {
            let all = match left_out {
                1 => "its one polygon is".to_owned(),
                many => format!("all {many} polygons are"),
            };
            return Err(Error::new(format!(
                "{all} smaller than {} pixels",
                how.smallest
            )));
        }
        if note(1.0).is_break() {
            return Err(Error::cancelled());
        }
        new.finish()?;
        Ok(Polygonized { polygons, left_out })
    };
    write().map_err(|error| {
        let doing = format_args!("cannot draw polygons in {}", result.display());
        about_making(error, doing)
    })
}

/// New pixels are not mixed from old ones, which would make values that no pixel has.
fn by_nearest(options: &ConvertOptions) -> ConvertOptions {
    ConvertOptions {
        resampling: options.resampling.or(Some(Resampling::Nearest)),
        ..options.clone()
    }
}

/// Writes the values as whole numbers of 32 bits, and counts the polygons that they make.
fn write_values(
    plan: &Plan,
    file: &Path,
    crs: Option<&Crs>,
    transform: [f64; 6],
    with_corners: bool,
    on_progress: OnProgress,
) -> Result<Counter> {
    let width = plan.window.width;
    let computed = plan.computed.as_ref().expect("they are always computed");
    engine::forget_error();
    let options =
        RasterCreationOptions::from_iter(["COMPRESS=ZSTD", "ZSTD_LEVEL=1", "BIGTIFF=IF_SAFER"]);
    let mut dataset = DriverManager::get_driver_by_name("GTiff")?
        .create_with_band_type_with_options::<i32, _>(file, width, plan.window.height, 1, &options)
        .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
    dataset.set_geo_transform(&transform)?;
    if let Some(crs) = crs {
        dataset.set_spatial_ref(&crs.reference()?)?;
    }
    let mut band = dataset.rasterband(1)?;
    band.set_no_data_value(Some(f64::from(NO_VALUE)))?;
    let mut counter = Counter::new(with_corners);
    let mut whole = Vec::new();
    let mut y = 0;
    computed.rows(on_progress, &mut |rows, count| {
        whole.clear();
        for row in rows.chunks_exact(width) {
            counter.add(row);
            for &value in row {
                whole.push(whole_number(value)?);
            }
        }
        let mut buffer = Buffer::new((width, count), std::mem::take(&mut whole));
        band.write((0, y as isize), (width, count), &mut buffer)?;
        whole = buffer.into_shape_and_vec().1;
        y += count;
        Ok(())
    })?;
    counter.finish();
    dataset.close()?;
    engine::failure().map_or(Ok(counter), Err)
}

/// The value as GDAL is to read it.
fn whole_number(value: f64) -> Result<i32> {
    if value.is_nan() {
        return Ok(NO_VALUE);
    }
    if value.fract() != 0.0 || !value.is_finite() {
        return Err(Error::new(format!(
            "only whole numbers form polygons, and it has {value}: round its values, or reclassify them, first"
        )));
    }
    match value > f64::from(NO_VALUE) && value <= f64::from(i32::MAX) {
        true => Ok(value as i32),
        false => Err(Error::new(format!(
            "it has {value}, and polygons are drawn around values from {} to {}",
            NO_VALUE + 1,
            i32::MAX
        ))),
    }
}

/// Has GDAL draw the polygons of the values into a GeoPackage.
pub(crate) fn draw(
    values: &Path,
    drawn: &Path,
    crs: Option<&Crs>,
    with_corners: bool,
    on_progress: OnProgress,
) -> Result<()> {
    engine::forget_error();
    let dataset = Dataset::open(values)?;
    let band = dataset.rasterband(1)?;
    let mask = band.open_mask_band()?;
    let mut package = DriverManager::get_driver_by_name("GPKG")?
        .create_with_band_type::<u8, _>(drawn, 0, 0, 0)
        .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
    let reference = crs.map(Crs::reference).transpose()?;
    let layer = package.create_layer(LayerOptions {
        name: "polygons",
        srs: reference.as_ref(),
        ty: OGRwkbGeometryType::wkbPolygon,
        options: Some(&["SPATIAL_INDEX=NO"]),
    })?;
    FieldDefn::new(VALUE, OGRFieldType::OFTInteger)?.add_to_layer(&layer)?;
    let mut options = CslStringList::new();
    if with_corners {
        options.set_name_value("8CONNECTED", "8")?;
    }
    in_transaction(&layer, gdal_sys::OGR_L_StartTransaction)?;
    let mut watcher = Watcher::new(on_progress);
    // SAFETY: the handles belong to the band, its mask and the layer, the options and the watcher to nothing else. All outlive
    // the call.
    let outcome = unsafe {
        gdal_sys::GDALPolygonize(
            band.c_rasterband(),
            mask.c_rasterband(),
            layer.c_layer(),
            0,
            options.as_ptr(),
            Some(watch),
            watcher.pointer(),
        )
    };
    watcher.outcome(outcome == gdal_sys::CPLErr::CE_None)?;
    in_transaction(&layer, gdal_sys::OGR_L_CommitTransaction)?;
    package.close()?;
    engine::failure().map_or(Ok(()), Err)
}

/// Hands over the polygons that GDAL has drawn, of which there are `count`.
pub(crate) fn copy_polygons(
    drawn: &Path,
    count: u64,
    note: &dyn Fn(f64) -> ControlFlow<()>,
    take: &mut dyn FnMut(i32, gdal::vector::Geometry) -> Result<()>,
) -> Result<()> {
    engine::forget_error();
    let package = Dataset::open(drawn)?;
    let mut layer = package.layer(0)?;
    for (index, feature) in layer.features().enumerate() {
        if index % 1000 == 0 && note(0.8 + 0.2 * index as f64 / count as f64).is_break() {
            return Err(Error::cancelled());
        }
        let value = feature.field_as_integer(0)?.unwrap_or(NO_VALUE);
        let Some(polygon) = feature.geometry() else {
            continue;
        };
        take(value, polygon.clone())?;
    }
    engine::failure().map_or(Ok(()), Err)
}

/// Counts the polygons and the pieces they are made of, row by row. Holds what it knows of two rows only.
struct Counter {
    with_corners: bool,
    /// The values of the row above, and the groups their pixels belong to.
    above: Vec<f64>,
    above_groups: Vec<u32>,
    groups: Vec<u32>,
    /// Which group each group has been found to be part of, as long as it is not complete.
    parents: Vec<u32>,
    /// Marks for groups, by their number.
    marks: Vec<u32>,
    mark: u32,
    polygons: u64,
    /// Where a polygon begins in a row, as GDAL counts them.
    pieces: u64,
}

/// A pixel without data belongs to no group.
const NONE: u32 = u32::MAX;

impl Counter {
    fn new(with_corners: bool) -> Self {
        Counter {
            with_corners,
            above: Vec::new(),
            above_groups: Vec::new(),
            groups: Vec::new(),
            parents: Vec::new(),
            marks: Vec::new(),
            mark: 0,
            polygons: 0,
            pieces: 0,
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

    fn join(&mut self, one: u32, other: u32) -> u32 {
        let (one, other) = (self.root(one), self.root(other));
        self.parents[one.max(other) as usize] = one.min(other);
        one.min(other)
    }

    fn add(&mut self, row: &[f64]) {
        let width = row.len();
        self.groups.clear();
        for x in 0..width {
            let value = row[x];
            if value.is_nan() {
                self.groups.push(NONE);
                continue;
            }
            let mut group = NONE;
            let mut neighbours = [NONE; 4];
            if x > 0 && row[x - 1] == value {
                neighbours[0] = self.groups[x - 1];
            }
            let above = |x: usize| self.above.get(x).copied().unwrap_or(f64::NAN);
            if above(x) == value {
                neighbours[1] = self.above_groups[x];
            }
            if self.with_corners {
                if x > 0 && above(x - 1) == value {
                    neighbours[2] = self.above_groups[x - 1];
                }
                if above(x + 1) == value {
                    neighbours[3] = self.above_groups[x + 1];
                }
            }
            for neighbour in neighbours.into_iter().filter(|&it| it != NONE) {
                group = match group {
                    NONE => neighbour,
                    group => self.join(group, neighbour),
                };
            }
            if group == NONE {
                group = self.parents.len() as u32;
                self.parents.push(group);
                self.pieces += 1;
            }
            self.groups.push(group);
        }

        // A group of the row above that goes on in none of this row is complete.
        self.next_mark();
        for x in 0..width {
            if self.groups[x] != NONE {
                let root = self.root(self.groups[x]);
                self.marks[root as usize] = self.mark;
            }
        }
        let going_on = self.mark;
        self.next_mark();
        for x in 0..self.above_groups.len() {
            if self.above_groups[x] != NONE {
                let root = self.root(self.above_groups[x]) as usize;
                if self.marks[root] != going_on && self.marks[root] != self.mark {
                    self.marks[root] = self.mark;
                    self.polygons += 1;
                }
            }
        }

        // The groups of this row get new numbers from 0, so that what is held does not grow.
        let mut numbers = vec![NONE; self.parents.len()];
        let mut count = 0;
        for x in 0..width {
            if self.groups[x] != NONE {
                let root = self.root(self.groups[x]) as usize;
                if numbers[root] == NONE {
                    numbers[root] = count;
                    count += 1;
                }
                self.groups[x] = numbers[root];
            }
        }
        self.parents.clear();
        self.parents.extend(0..count);
        std::mem::swap(&mut self.above_groups, &mut self.groups);
        self.above.clear();
        self.above.extend_from_slice(row);
    }

    fn next_mark(&mut self) {
        self.marks.resize(self.parents.len(), 0);
        self.mark += 1;
    }

    /// Counts the groups of the last row, which are complete too.
    fn finish(&mut self) {
        self.polygons += self.parents.len() as u64;
        self.parents.clear();
        self.above_groups.clear();
        self.above.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted(rows: &[&str], with_corners: bool) -> (u64, u64) {
        let mut counter = Counter::new(with_corners);
        for row in rows {
            // A space has no data.
            let row: Vec<f64> = (row.bytes())
                .map(|byte| {
                    if byte == b' ' {
                        f64::NAN
                    } else {
                        f64::from(byte)
                    }
                })
                .collect();
            counter.add(&row);
        }
        counter.finish();
        (counter.polygons, counter.pieces)
    }

    #[test]
    fn polygons_are_counted_once_each_however_they_wind() {
        assert_eq!(counted(&["aaa", "aaa"], false), (1, 1));
        assert_eq!(counted(&["aba", "bab"], false), (6, 6));
        assert_eq!(counted(&["aba", "bab"], true), (2, 3));
        // Two arms that meet below, and a ring around a hole.
        assert_eq!(counted(&["aba", "aba", "aaa"], false), (2, 3));
        assert_eq!(counted(&["aaaa", "abba", "aaaa"], false), (2, 2));
        // A comb whose teeth join only at the end, rows later.
        assert_eq!(
            counted(&["a a a", "a a a", "a a a", "aaaaa"], false),
            (1, 3)
        );
        // Pixels without data form none, and part polygons.
        assert_eq!(counted(&["a a", "   ", "a a"], true), (4, 4));
        assert_eq!(counted(&[" "], false), (0, 0));
    }

    #[test]
    fn what_is_held_does_not_grow_with_the_rows() {
        let mut counter = Counter::new(false);
        let row: Vec<f64> = (0..100).map(|x| f64::from(x % 2)).collect();
        for _ in 0..1000 {
            counter.add(&row);
            assert!(counter.parents.len() <= 100);
        }
        counter.finish();
        assert_eq!(counter.polygons, 100);
    }

    #[test]
    fn only_whole_numbers_in_range_are_drawn() {
        assert_eq!(whole_number(3.0).unwrap(), 3);
        assert_eq!(whole_number(-7.0).unwrap(), -7);
        assert_eq!(whole_number(f64::NAN).unwrap(), NO_VALUE);
        let refused = |value: f64| whole_number(value).unwrap_err().to_string();
        assert!(
            refused(2.5).contains("only whole numbers"),
            "{}",
            refused(2.5)
        );
        assert!(refused(f64::INFINITY).contains("only whole numbers"));
        assert!(refused(f64::from(i32::MIN)).contains("from -2147483647"));
        assert!(refused(1e10).contains("to 2147483647"));
    }
}
