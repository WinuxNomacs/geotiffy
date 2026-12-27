//! What can be seen from a place: for the ground around an eye above it, how high a thing standing there must be for the eye
//! to see its top. A thing at least that high is seen. GDAL's viewshed works it out (after Wang, Robinson and White, 2000),
//! on heights read into memory in metres, with the curvature of the earth and the bending of light by the air.

use std::ffi::{c_char, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use gdal::raster::{Buffer, RasterCreationOptions};
use gdal::spatial_ref::SpatialRef;
use gdal::{Dataset, DriverManager};

use crate::areas::PixelAreas;
use crate::compute::{join_all, succeeded};
use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};
use crate::made_by::{Recording, place_words};
use crate::new_file::NewFile;
use crate::placed::Affine;
use crate::raster::{Raster, Window};
use crate::relief::metres_of;

/// The most cells it is worked out on: with what is kept of each while it works, about 500 MB. Past it, cells span more
/// pixels.
const MOST_CELLS: usize = 25_000_000;
/// About how many cells are read or written at a time, in whole rows.
const ROWS_READ: usize = 1 << 20;
/// How much less the earth curves for light than for the ground, as the air bends it: GDAL's own.
pub const REFRACTION: f64 = 0.85714;
/// That of the ellipsoid of GPS at the equator, in metres, which GDAL takes without a coordinate system.
pub(crate) const EARTH_RADIUS: f64 = 6_378_137.0;
/// How high the eye is at first: that of a person standing, in metres.
pub const EYE_HEIGHT: f64 = 1.6;
/// What files of seen ground hold.
const SEEN: u8 = 1;
const UNSEEN: u8 = 0;
const NO_SIGHT: u8 = 255;

/// From where, and how far, to look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seeing {
    /// How high the eye is above the ground, in the unit of the heights.
    pub eye_height: f64,
    /// How high what is looked at stands above the ground, in the unit of the heights. Ground that is seen is that where a
    /// thing this high is seen.
    pub target_height: f64,
    /// How far the eye looks, in metres on the ground. `None` for the whole layer.
    pub as_far_as: Option<f64>,
    /// Each cell spans at least this many pixels across and down: 1 for full detail.
    pub pixels_per_cell: usize,
}

impl Default for Seeing {
    fn default() -> Self {
        Seeing {
            eye_height: EYE_HEIGHT,
            target_height: 0.0,
            as_far_as: None,
            pixels_per_cell: 1,
        }
    }
}

/// What a file of what can be seen holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sighting {
    /// 1 where it is seen and 0 where it is not, as bytes.
    Seen,
    /// How high a thing must be to be seen, in the unit of the heights: 0 where the ground itself is.
    HeightNeeded,
}

/// What can be seen from an eye.
#[derive(Debug, Clone, PartialEq)]
pub struct Viewshed {
    /// The place of the eye, in the coordinates of the raster, or of the map for [`crate::PlacedRaster::viewshed`].
    pub eye: (f64, f64),
    /// The height of the ground under the eye, in the unit of the heights.
    pub ground: f64,
    pub seeing: Seeing,
    /// Of the ground that the eye looks over: what is seen and what is not, in square metres, or square units of the raster
    /// when `in_metres` is false.
    pub seen_area: f64,
    pub unseen_area: f64,
    pub in_metres: bool,
    /// That of the heights.
    pub unit: Option<String>,
    /// How many pixels of the raster each cell spans across and down: 1 at full detail, more when it looks over too many.
    pub reduction: usize,
    cells: Cells,
    recording: Recording,
}

/// The cells around the eye.
#[derive(Debug, Clone, PartialEq)]
struct Cells {
    width: usize,
    height: usize,
    /// Of the cells, as GDAL gives one.
    transform: [f64; 6],
    crs: Option<Crs>,
    /// How high a thing must stand above the ground to be seen, in the unit of the heights. Not a number beyond the distance
    /// and without heights.
    needed: Vec<f32>,
    /// Of the ground, in the unit of the heights. Not a number without them.
    heights: Vec<f32>,
}

/// What can be seen, on a grid to draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct SeenGrid {
    pub width: usize,
    pub height: usize,
    /// Of its cells, as GDAL gives one.
    pub transform: [f64; 6],
    /// That of the raster.
    pub crs: Option<Crs>,
    /// Row by row, in the unit of the heights: how high a thing must be to be seen, from the middle of each cell. Not a number
    /// where the eye does not look.
    pub needed: Vec<f32>,
    /// The highest ground in each cell. Not a number without heights.
    pub heights: Vec<f32>,
    /// That of the [`Seeing`].
    pub target_height: f64,
}

impl SeenGrid {
    /// Whether a cell is seen. `None` where the eye does not look.
    pub fn is_seen(&self, index: usize) -> Option<bool> {
        let needed = self.needed[index];
        (!needed.is_nan()).then(|| f64::from(needed) <= self.target_height)
    }
}

impl Viewshed {
    /// How many cells it was worked out on, across and down.
    pub fn size(&self) -> (usize, usize) {
        (self.cells.width, self.cells.height)
    }

    /// What can be seen, with at most `most` cells along each side. Each cell of the grid has how high a thing must be at its
    /// middle, and the highest ground it covers.
    pub fn grid(&self, most: usize) -> SeenGrid {
        let cells = &self.cells;
        let step = cells.width.max(cells.height).div_ceil(most.max(1)).max(1);
        let (width, height) = (cells.width.div_ceil(step), cells.height.div_ceil(step));
        let mut needed = Vec::with_capacity(width * height);
        let mut heights = vec![f32::NAN; width * height];
        for row in 0..height {
            for column in 0..width {
                let middle = (
                    (column * step + step / 2).min(cells.width - 1),
                    (row * step + step / 2).min(cells.height - 1),
                );
                needed.push(cells.needed[middle.1 * cells.width + middle.0]);
            }
        }
        for (index, &ground) in cells.heights.iter().enumerate() {
            if ground.is_nan() {
                continue;
            }
            let (x, y) = (index % cells.width / step, index / cells.width / step);
            let highest = &mut heights[y * width + x];
            if highest.is_nan() || ground > *highest {
                *highest = ground;
            }
        }
        let [x, across, x_down, y, y_across, down] = cells.transform;
        let scale = step as f64;
        SeenGrid {
            width,
            height,
            transform: [
                x,
                across * scale,
                x_down * scale,
                y,
                y_across * scale,
                down * scale,
            ],
            crs: cells.crs.clone(),
            needed,
            heights,
            target_height: self.seeing.target_height,
        }
    }

    /// Writes what can be seen as a GeoTIFF file over the ground that the eye looks over, on the cells it was worked out on,
    /// with no data where the eye does not look. `sources` are the files it is made from, which it can never replace. With
    /// `record`, the file says how it was made.
    pub fn write(
        &self,
        result: &Path,
        sources: &[&Path],
        overwrite: bool,
        sighting: Sighting,
        record: bool,
    ) -> Result<()> {
        let cells = &self.cells;
        let new = NewFile::create(result, sources, overwrite)?;
        engine::forget_error();
        let options = RasterCreationOptions::from_iter(match sighting {
            Sighting::Seen => [
                "TILED=YES",
                "COMPRESS=DEFLATE",
                "PREDICTOR=2",
                "BIGTIFF=IF_SAFER",
            ],
            Sighting::HeightNeeded => [
                "TILED=YES",
                "COMPRESS=DEFLATE",
                "PREDICTOR=3",
                "BIGTIFF=IF_SAFER",
            ],
        });
        let driver = DriverManager::get_driver_by_name("GTiff")?;
        let size = (cells.width, cells.height);
        let created = match sighting {
            Sighting::Seen => driver.create_with_band_type_with_options::<u8, _>(
                new.path(),
                size.0,
                size.1,
                1,
                &options,
            ),
            Sighting::HeightNeeded => driver.create_with_band_type_with_options::<f32, _>(
                new.path(),
                size.0,
                size.1,
                1,
                &options,
            ),
        };
        let mut dataset =
            created.map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        dataset.set_geo_transform(&cells.transform)?;
        if let Some(crs) = &cells.crs {
            dataset.set_spatial_ref(&crs.reference()?)?;
        }
        if record {
            let shows = match sighting {
                Sighting::Seen => "what is seen",
                Sighting::HeightNeeded => "the height needed to be seen",
            };
            self.recording
                .clone()
                .with("Shows", shows.to_owned())
                .write(&mut dataset)?;
        }
        {
            let mut band = dataset.rasterband(1)?;
            let rows = (ROWS_READ / size.0).max(1);
            match sighting {
                Sighting::Seen => {
                    band.set_no_data_value(Some(f64::from(NO_SIGHT)))?;
                    let target = self.seeing.target_height;
                    for y in (0..size.1).step_by(rows) {
                        let part = (size.0, rows.min(size.1 - y));
                        let from = y * size.0;
                        let values = cells.needed[from..from + part.0 * part.1].iter();
                        let values = values.map(|&needed| match needed.is_nan() {
                            true => NO_SIGHT,
                            false if f64::from(needed) <= target => SEEN,
                            false => UNSEEN,
                        });
                        band.write(
                            (0, y as isize),
                            part,
                            &mut Buffer::new(part, values.collect()),
                        )?;
                    }
                }
                Sighting::HeightNeeded => {
                    band.set_no_data_value(Some(f64::NAN))?;
                    if let Some(unit) = &self.unit {
                        let unit = std::ffi::CString::new(unit.as_str())
                            .map_err(|_| Error::new("the unit of the heights has no name"))?;
                        // SAFETY: the handle belongs to the band, and GDAL copies the text.
                        succeeded(unsafe {
                            gdal_sys::GDALSetRasterUnitType(band.c_rasterband(), unit.as_ptr())
                        })?;
                    }
                    for y in (0..size.1).step_by(rows) {
                        let part = (size.0, rows.min(size.1 - y));
                        let from = y * size.0;
                        let values = cells.needed[from..from + part.0 * part.1].to_vec();
                        band.write((0, y as isize), part, &mut Buffer::new(part, values))?;
                    }
                }
            }
        }
        dataset.close()?;
        if let Some(error) = engine::failure() {
            return Err(error);
        }
        new.finish()
    }

    /// Takes the place of the eye to other coordinates.
    pub(crate) fn convert_places(&mut self, convert: impl Fn(&mut [(f64, f64)])) {
        let mut places = [self.eye];
        convert(&mut places);
        [self.eye] = places;
    }
}

impl Raster {
    /// What can be seen from an eye above a place, in columns and rows. `band` holds the heights, counted from 1.
    pub fn viewshed(
        &self,
        band: usize,
        at: (f64, f64),
        seeing: &Seeing,
        on_progress: OnProgress,
    ) -> Result<Viewshed> {
        let mut viewshed = self.viewshed_within(band, at, seeing, MOST_CELLS, on_progress)?;
        let number = crate::identify::number_text;
        let mut recording = (Recording::new("viewshed").reading(self))
            .with("Band", band.to_string())
            .with("Eye", place_words(self, at))
            .with("Height of the eye", number(seeing.eye_height))
            .with("Height of what is looked at", number(seeing.target_height));
        if let Some(distance) = seeing.as_far_as {
            recording = recording.with("As far as", number(distance));
        }
        viewshed.recording = recording;
        Ok(viewshed)
    }

    fn viewshed_within(
        &self,
        band: usize,
        at: (f64, f64),
        seeing: &Seeing,
        most: usize,
        on_progress: OnProgress,
    ) -> Result<Viewshed> {
        let about = self.number_band(band)?;
        let is_height = |value: f64| value.is_finite() && value >= 0.0;
        if !is_height(seeing.eye_height) {
            return Err(Error::new(
                "the height of the eye must be a number, 0 or more",
            ));
        }
        if !is_height(seeing.target_height) {
            return Err(Error::new(
                "the height of what is looked at must be a number, 0 or more",
            ));
        }
        if seeing
            .as_far_as
            .is_some_and(|distance| !(distance.is_finite() && distance > 0.0))
        {
            return Err(Error::new("the distance to look must be more than 0"));
        }
        let (width, height) = (self.info().width, self.info().height);
        if !(at.0 >= 0.0 && at.1 >= 0.0 && at.0 < width as f64 && at.1 < height as f64) {
            return Err(Error::new("the eye lies outside the layer"));
        }
        let eye = (at.0 as usize, at.1 as usize);
        // Metres across and down a pixel, at the eye.
        let pixel = self.ground().steps(at.1, (1.0, 1.0)).lengths();
        let pixels = match seeing.as_far_as {
            None => Window {
                x: 0,
                y: 0,
                width,
                height,
            },
            Some(distance) => {
                let reach = |metres: f64| (distance / metres).ceil().min(1e9) as usize + 1;
                let (across, down) = (reach(pixel.0), reach(pixel.1));
                let (x, y) = (eye.0.saturating_sub(across), eye.1.saturating_sub(down));
                Window {
                    x,
                    y,
                    width: (eye.0 + across + 1).min(width) - x,
                    height: (eye.1 + down + 1).min(height) - y,
                }
            }
        };
        let fewest = (pixels.width as f64 * pixels.height as f64 / most.max(1) as f64)
            .sqrt()
            .ceil() as usize;
        let reduction = seeing.pixels_per_cell.max(fewest).max(1);
        let size = (
            pixels.width.div_ceil(reduction),
            pixels.height.div_ceil(reduction),
        );
        let metres = metres_of(about.height_unit())?;
        let heights = self.heights_of(band, pixels, reduction, size, &mut |done| {
            on_progress(done * 0.3)
        })?;
        let eye_cell = (
            ((eye.0 - pixels.x) / reduction).min(size.0 - 1),
            ((eye.1 - pixels.y) / reduction).min(size.1 - 1),
        );
        let ground = f64::from(heights[eye_cell.1 * size.0 + eye_cell.0]);
        if ground.is_nan() {
            return Err(Error::new("there is no height under the eye"));
        }
        // Ground without heights hides nothing: it lies as low as the lowest there is.
        let lowest = (heights.iter().copied())
            .filter(|height| !height.is_nan())
            .fold(f32::INFINITY, f32::min);
        let in_metres = (heights.iter())
            .map(|&height| match height.is_nan() {
                true => lowest,
                false => height,
            } * metres as f32)
            .collect();
        let crs = self.info().crs.clone();
        let input = Input {
            heights: in_metres,
            size,
            cell: (pixel.0 * reduction as f64, pixel.1 * reduction as f64),
            eye: eye_cell,
            eye_height: seeing.eye_height * metres,
            as_far_as: seeing.as_far_as,
            crs: crs.clone(),
        };
        let mut needed = see(input, &mut |done| on_progress(0.3 + done * 0.65))?;
        for (needed, &height) in needed.iter_mut().zip(&heights) {
            *needed = match height.is_nan() {
                true => f32::NAN,
                false => *needed / metres as f32,
            };
        }
        let placing = Affine(self.transform().unwrap_or(Affine::UNPLACED.0));
        let [_, across, x_down, _, y_across, down] = placing.0;
        let corner = placing.apply((pixels.x as f64, pixels.y as f64));
        let scale = reduction as f64;
        let transform = [
            corner.0,
            across * scale,
            x_down * scale,
            corner.1,
            y_across * scale,
            down * scale,
        ];
        let reference = crs.as_ref().map(Crs::reference).transpose()?;
        let areas = PixelAreas::under(reference.as_ref(), transform, size);
        let (mut seen_area, mut unseen_area) = (0.0, 0.0);
        let mut sizes = Vec::new();
        for row in 0..size.1 {
            areas.row(row, 0, size.0, &mut sizes);
            let from = row * size.0;
            for (&needed, &area) in needed[from..from + size.0].iter().zip(&sizes) {
                if needed.is_nan() {
                    continue;
                }
                match f64::from(needed) <= seeing.target_height {
                    true => seen_area += area,
                    false => unseen_area += area,
                }
            }
        }
        report(on_progress, 1, 1)?;
        Ok(Viewshed {
            eye: placing.apply(at),
            ground,
            seeing: Seeing {
                pixels_per_cell: seeing.pixels_per_cell.max(1),
                ..*seeing
            },
            seen_area,
            unseen_area,
            in_metres: areas.in_metres(),
            unit: about.height_unit().map(str::to_owned),
            reduction,
            cells: Cells {
                width: size.0,
                height: size.1,
                transform,
                crs,
                needed,
                heights,
            },
            recording: Recording::default(),
        })
    }

    /// The heights of cells of `reduction` pixels across and down, as the values stand for them. Not a number without data.
    fn heights_of(
        &self,
        band: usize,
        pixels: Window,
        reduction: usize,
        size: (usize, usize),
        on_progress: OnProgress,
    ) -> Result<Vec<f32>> {
        let about = self.number_band(band)?;
        let info = self.info();
        let (times, plus) = about.conversion;
        let mut heights = Vec::with_capacity(size.0 * size.1);
        let rows = (ROWS_READ / size.0).max(1);
        for row in (0..size.1).step_by(rows) {
            report(on_progress, row, size.1)?;
            let down = rows.min(size.1 - row);
            let top = pixels.y + row * reduction;
            let part = Window {
                x: pixels.x,
                y: top,
                width: pixels.width,
                height: (top + down * reduction).min(pixels.y + pixels.height) - top,
            };
            let values = self.read(band, part, size.0, down)?;
            let opacity = match info.opacity_band == Some(band) {
                true => None,
                false => self.opacity(part, size.0, down)?,
            };
            heights.extend(values.iter().enumerate().map(|(index, &value)| {
                let is_hidden = (opacity.as_ref()).is_some_and(|opacity| opacity[index] == 0.0);
                match is_hidden || about.is_missing(value) {
                    true => f32::NAN,
                    false => (value * times + plus) as f32,
                }
            }));
        }
        Ok(heights)
    }
}

/// What GDAL's viewshed is given, all in metres.
struct Input {
    /// Row by row, with a height everywhere.
    heights: Vec<f32>,
    size: (usize, usize),
    /// Across and down a cell.
    cell: (f64, f64),
    eye: (usize, usize),
    eye_height: f64,
    as_far_as: Option<f64>,
    /// For the size of the earth.
    crs: Option<Crs>,
}

/// How GDAL's threads and the one that waits for them speak to each other.
#[derive(Default)]
struct Watched {
    /// The part that is done, as the bits of a float.
    done: AtomicU64,
    cancelled: AtomicBool,
    finished: Mutex<bool>,
    changed: Condvar,
}

/// Says that the work is finished when it goes, also when it panics.
struct Finished<'a>(&'a Watched);

impl Drop for Finished<'_> {
    fn drop(&mut self) {
        *self
            .0
            .finished
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = true;
        self.0.changed.notify_all();
    }
}

/// Called by GDAL's threads, which stop when the answer is 0. The last argument is the [`Watched`] of the work.
unsafe extern "C" fn watch_sight(
    done: f64,
    _message: *const c_char,
    watched: *mut c_void,
) -> c_int {
    // SAFETY: `see` gives GDAL a `Watched` that outlives the work, and that is only read and written through atomics.
    let watched = unsafe { &*watched.cast::<Watched>() };
    watched.done.store(done.to_bits(), Ordering::Relaxed);
    c_int::from(!watched.cancelled.load(Ordering::Relaxed))
}

/// How high a thing must be at each cell to be seen, in metres, row by row: not a number beyond the distance. GDAL reports
/// its progress from threads of its own, so the work runs on a thread of this one, and the thread that called reports it.
fn see(input: Input, on_progress: OnProgress) -> Result<Vec<f32>> {
    let watched = Watched::default();
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let _finished = Finished(&watched);
            generate(input, &watched)
        });
        let mut finished = (watched.finished.lock()).unwrap_or_else(PoisonError::into_inner);
        while !*finished {
            finished = (watched
                .changed
                .wait_timeout(finished, Duration::from_millis(50)))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
            let done = f64::from_bits(watched.done.load(Ordering::Relaxed));
            if on_progress(done).is_break() {
                watched.cancelled.store(true, Ordering::Relaxed);
            }
        }
        drop(finished);
        // Joined, as the end of the scope would wait for it in another way.
        let outcome = join_all(vec![worker]).pop().expect("one was started");
        match watched.cancelled.load(Ordering::Relaxed) {
            true => Err(Error::cancelled()),
            false => outcome,
        }
    })
}

/// Runs GDAL's viewshed on the heights.
fn generate(input: Input, watched: &Watched) -> Result<Vec<f32>> {
    let (width, height) = input.size;
    let memory = DriverManager::get_driver_by_name("MEM")?;
    let mut heights = memory.create_with_band_type::<f32, _>("", width, height, 1)?;
    heights.set_geo_transform(&[0.0, input.cell.0, 0.0, 0.0, 0.0, -input.cell.1])?;
    // GDAL takes the size of the earth from it, and curves the ground only with one.
    if let Some(crs) = &input.crs {
        let reference = crs
            .reference()
            .or_else(|_| SpatialRef::from_epsg(4326).map_err(Error::from))?;
        heights.set_spatial_ref(&reference)?;
    }
    let mut band = heights.rasterband(1)?;
    band.write(
        (0, 0),
        input.size,
        &mut Buffer::new(input.size, input.heights),
    )?;
    let observer = (
        (input.eye.0 as f64 + 0.5) * input.cell.0,
        -(input.eye.1 as f64 + 0.5) * input.cell.1,
    );
    engine::forget_error();
    // SAFETY: the band and the texts outlive the call, and the watcher outlives the work, which ends before the call returns.
    let output = unsafe {
        gdal_sys::GDALViewshedGenerate(
            band.c_rasterband(),
            c"MEM".as_ptr(),
            c"".as_ptr(),
            ptr::null_mut(),
            observer.0,
            observer.1,
            input.eye_height,
            0.0,
            255.0,
            0.0,
            f64::NAN,
            -1.0,
            REFRACTION,
            gdal_sys::GDALViewshedMode::GVM_Edge,
            input.as_far_as.unwrap_or(0.0),
            Some(watch_sight),
            ptr::from_ref(watched).cast_mut().cast(),
            gdal_sys::GDALViewshedOutputType::GVOT_MIN_TARGET_HEIGHT_FROM_GROUND,
            ptr::null_mut(),
        )
    };
    if output.is_null() {
        return Err(engine::last_error());
    }
    // SAFETY: GDAL made it for this call, and nothing else holds it.
    let output = unsafe { Dataset::from_c_dataset(output) };
    if watched.cancelled.load(Ordering::Relaxed) {
        return Err(Error::cancelled());
    }
    // GDAL looks only as far as asked, which can be less than the cells given.
    let transform = output.geo_transform()?;
    let (from_x, from_y) = (
        (transform[0] / input.cell.0).round() as usize,
        (-transform[3] / input.cell.1).round() as usize,
    );
    let (across, down) = output.raster_size();
    let found =
        (output.rasterband(1)?).read_as::<f32>((0, 0), (across, down), (across, down), None)?;
    let mut needed = vec![f32::NAN; width * height];
    for (row, values) in found.data().chunks_exact(across).enumerate() {
        let start = (from_y + row) * width + from_x;
        needed[start..start + across].copy_from_slice(values);
    }
    engine::system_error().map_or(Ok(needed), Err)
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;

    use super::*;

    #[test]
    fn a_layer_too_large_is_seen_over_coarser_cells() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("slope.tif");
        test_files::write_surface(&file, (200, 100), 1.0, |x, _| x as f32 * 0.1);
        let raster = Raster::open(&file).unwrap();
        let mut go = |_| ControlFlow::Continue(());
        let seeing = Seeing::default();
        let fine = raster.viewshed(1, (10.5, 50.5), &seeing, &mut go).unwrap();
        assert_eq!((fine.reduction, fine.size()), (1, (200, 100)));
        // Ground that rises away from the eye is seen everywhere.
        assert_eq!(fine.unseen_area, 0.0);
        assert!(
            (fine.seen_area / 20_000.0 - 1.0).abs() < 0.002,
            "{}",
            fine.seen_area
        );
        let coarse = raster
            .viewshed_within(1, (10.5, 50.5), &seeing, 5000, &mut go)
            .unwrap();
        assert_eq!((coarse.reduction, coarse.size()), (2, (100, 50)));
        assert!(
            (coarse.seen_area / 20_000.0 - 1.0).abs() < 0.002,
            "{}",
            coarse.seen_area
        );
    }
}
