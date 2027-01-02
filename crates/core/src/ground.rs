//! What stands above the ground, such as buildings, trees and machines: the simple morphological filter (SMRF) of Pingel,
//! Clarke and McBride (2013), as their own code (smrf-matlab, BSD) and PDAL's `filters.smrf` (BSD) work it out, read on
//! 2026-12-23. The paper itself was not read.
//!
//! On cells larger than the pixels: the lowest height in each, with empty cells filled; openings with a disk that grows by one
//! cell at a time mark what each takes off by more than the slope allows; the same on the surface upside down marks what lies
//! too low. Without the marked cells, filled again, that is the ground, and its slope. Then each pixel of the file is not ground
//! where it lies farther from that ground than the threshold and so many times the slope.

use std::num::NonZero;
use std::path::Path;
use std::thread;

use gdal::DriverManager;
use gdal::raster::{Buffer, RasterCreationOptions};

use crate::compute::join_all;
use crate::convert::ConvertOptions;
use crate::engine;
use crate::error::{Error, Result};
use crate::gaps::Gaps;
use crate::identify::number_text;
use crate::job::OnProgress;
use crate::measures::length_in_both;
use crate::raster::{Raster, Window};
use crate::relief::{Ground, metres_of};
use crate::task::values_of;

/// The most cells the ground is worked out on, all in memory at once, several times over.
pub const MOST_CELLS: usize = 25_000_000;

/// The widest window, in cells.
pub const WIDEST_IN_CELLS: usize = 200;

/// How a cell is marked when the surface turned upside down is opened: by a disk of one cell, with this slope, as both codes do.
const LOW_SLOPE: f64 = 5.0;

/// How what stands above the ground is marked by its kind: trees and all else that is no building, and buildings.
pub const TREE_MARK: f64 = 1.0;
pub const BUILDING_MARK: f64 = 2.0;

/// How to tell the ground from what stands on it. Lengths and heights in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundFilter {
    /// Half the width of the widest thing that stands on the ground, such as a building: the radius of the largest disk, as
    /// PDAL's `filters.smrf` takes it. What is wider is taken for ground.
    pub window: f64,
    /// The steepest that the ground rises, as rise over run.
    pub slope: f64,
    /// How far a pixel may lie above or below the ground on level ground, and still be ground.
    pub threshold: f64,
    /// So many times the slope of the ground is added to that, since a small shift gives a large difference on a slope.
    pub scalar: f64,
    /// The width of the cells that the ground is worked out on. The nearest whole number of pixels, and at least one.
    pub cell: f64,
}

impl Default for GroundFilter {
    /// PDAL's defaults.
    fn default() -> Self {
        GroundFilter {
            window: 18.0,
            slope: 0.15,
            threshold: 0.5,
            scalar: 1.25,
            cell: 1.0,
        }
    }
}

impl GroundFilter {
    pub(crate) fn check(&self) -> Result<()> {
        let is_length = |value: f64| value.is_finite() && value > 0.0;
        if !is_length(self.cell) {
            return Err(Error::new(
                "the size of the cells has to be a number above 0",
            ));
        }
        if !is_length(self.window) {
            return Err(Error::new(
                "the widest thing on the ground has to be a number above 0",
            ));
        }
        if !is_length(self.slope) {
            return Err(Error::new(
                "the slope of the ground has to be a number above 0",
            ));
        }
        if !(self.threshold.is_finite() && self.threshold >= 0.0) {
            return Err(Error::new(
                "the height above the ground has to be a number from 0",
            ));
        }
        if !(self.scalar.is_finite() && self.scalar >= 0.0) {
            return Err(Error::new(
                "what the slope of the ground adds has to be a number from 0",
            ));
        }
        Ok(())
    }

    /// What it does, in words, for the record of how a file was made.
    pub(crate) fn words(&self) -> String {
        format!(
            "wider than {} m is ground, which slopes up to {} %, {} m above it and {} times its slope, on cells of {} m",
            number_text(2.0 * self.window),
            number_text(self.slope * 100.0),
            number_text(self.threshold),
            number_text(self.scalar),
            number_text(self.cell)
        )
    }
}

/// Whether a pixel is ground, from its height and those of the ground and its slope there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Judging {
    pub(crate) threshold: f64,
    pub(crate) scalar: f64,
    /// A height of the file times this is in metres.
    pub(crate) unit: f64,
}

impl Judging {
    /// Whether it stands above the ground: lower places, such as pits, do not.
    pub(crate) fn is_above(&self, height: f64, ground: f64, slope: f64) -> bool {
        height * self.unit - ground > self.threshold + self.scalar * slope
    }

    /// What stands there, from how much of a building lies there, from 0 to 1. No data where nothing stands.
    pub(crate) fn kind(&self, height: f64, ground: f64, slope: f64, building: f64) -> f64 {
        match self.is_above(height, ground, slope) {
            true if building >= 0.5 => BUILDING_MARK,
            true => TREE_MARK,
            false => f64::NAN,
        }
    }

    /// 1 where it is not ground, and no data where it is, or where something is not known.
    pub(crate) fn judge(&self, height: f64, ground: f64, slope: f64) -> f64 {
        let distance = (height * self.unit - ground).abs();
        match distance > self.threshold + self.scalar * slope {
            true => 1.0,
            false => f64::NAN,
        }
    }
}

/// The ground on cells of a file, worked out with [`GroundFilter`].
pub(crate) struct Provisional {
    pub(crate) cells: Cells,
    /// In metres.
    pub(crate) heights: Vec<f64>,
    /// As rise over run.
    pub(crate) slopes: Vec<f64>,
    pub(crate) unit: f64,
}

impl Provisional {
    /// Works out the ground under a band of a file. Reads all of its pixels once, a few rows at a time.
    pub(crate) fn of(
        source: &Raster,
        band: usize,
        filter: &GroundFilter,
        on_progress: OnProgress,
    ) -> Result<Provisional> {
        filter.check()?;
        let about = source.number_band(band)?;
        let unit = metres_of(about.height_unit())?;
        let grid = Cells::of(source, filter.cell)?;
        let Cells { size, lengths, .. } = grid;
        let cells = grid.count();
        if cells > MOST_CELLS {
            let larger = filter.cell * (cells as f64 / MOST_CELLS as f64).sqrt();
            return Err(Error::new(format!(
                "cells of {} are too many for a file this large: choose cells of {} or more",
                length_in_both(filter.cell, f64::round),
                length_in_both(larger.ceil(), f64::ceil)
            )));
        }
        let cell = grid.width();
        let steps = (filter.window / cell).ceil();
        if steps > WIDEST_IN_CELLS as f64 {
            return Err(Error::new(format!(
                "the widest thing on the ground spans more than {WIDEST_IN_CELLS} cells: choose larger cells"
            )));
        }
        let lowest = grid.lowest(source, band, unit, on_progress)?;
        let all = Window {
            x: 0,
            y: 0,
            width: size.0,
            height: size.1,
        };
        let fill = Gaps {
            reach: size.0.max(size.1),
            mixes: true,
            smoothing: 0,
        };
        let mut surface = Vec::new();
        fill.fill(&lowest, size.0, all, &mut surface);
        let surface = Surface {
            values: surface,
            size,
            lengths,
        };
        let mut marked = surface.marked(filter.slope, steps as usize, false);
        let low = surface.marked(LOW_SLOPE, 1, true);
        for (marked, low) in marked.iter_mut().zip(low) {
            *marked |= low;
        }
        let kept: Vec<f64> = (surface.values.iter().zip(&marked))
            .map(|(&height, &is_marked)| if is_marked { f64::NAN } else { height })
            .collect();
        if kept.iter().all(|height| height.is_nan()) {
            return Err(Error::new(
                "nothing is left that could be ground: allow a steeper slope",
            ));
        }
        let mut heights = Vec::new();
        fill.fill(&kept, size.0, all, &mut heights);
        let slopes = slopes(&heights, size, lengths);
        Ok(Provisional {
            cells: grid,
            heights,
            slopes,
            unit,
        })
    }

    /// The height and the slope at a place in pixels of the file, mixed between the middles of the cells.
    pub(crate) fn under(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (width, height) = self.cells.size;
        let along = |at: f64, pixels: usize, count: usize| {
            let at = (at / pixels as f64 - 0.5).clamp(0.0, (count - 1) as f64);
            let first = at as usize;
            (first, (first + 1).min(count - 1), at - first as f64)
        };
        let (left, right, across) = along(x, self.cells.pixels.0, width);
        let (top, bottom, down) = along(y, self.cells.pixels.1, height);
        let mixed = |values: &[f64]| {
            let row = |y: usize| {
                values[y * width + left] * (1.0 - across) + values[y * width + right] * across
            };
            row(top) * (1.0 - down) + row(bottom) * down
        };
        (mixed(&self.heights), mixed(&self.slopes))
    }

    /// Writes the heights and slopes as the two bands of a GeoTIFF file, in the coordinate system of `source`.
    pub(crate) fn write(&self, source: &Raster, path: &Path) -> Result<()> {
        self.cells
            .write(&[&self.heights, &self.slopes], source, path)
    }
}

/// Cells of so many pixels of a file, from its top left corner.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cells {
    /// How many pixels a cell is wide and high.
    pub(crate) pixels: (usize, usize),
    pub(crate) size: (usize, usize),
    /// How wide and how high a cell is, in metres.
    pub(crate) lengths: (f64, f64),
    /// Of the cells, in the coordinates of the file.
    transform: [f64; 6],
}

impl Cells {
    /// Cells of the nearest whole number of pixels to a width in metres.
    fn of(source: &Raster, cell: f64) -> Result<Cells> {
        let Some([x, a, b, y, d, e]) = source.transform() else {
            return Err(Error::new(
                "the file does not say where it lies, so nothing in it is a length on the ground",
            ));
        };
        let info = source.info();
        let (width, height) = (info.width, info.height);
        let ground = Ground::of(source);
        let (across, down) = ground.steps(height as f64 / 2.0, (1.0, 1.0)).lengths();
        // So many pixels to a cell, at least one, and no more than the file has.
        let pixels_in =
            |length: f64, count: usize| ((cell / length).round().clamp(1.0, count as f64)) as usize;
        let (wide, high) = (pixels_in(across, width), pixels_in(down, height));
        let (across_cell, down_cell) = (wide as f64, high as f64);
        Ok(Cells {
            pixels: (wide, high),
            size: (width.div_ceil(wide), height.div_ceil(high)),
            lengths: (across_cell * across, down_cell * down),
            transform: [
                x,
                a * across_cell,
                b * down_cell,
                y,
                d * across_cell,
                e * down_cell,
            ],
        })
    }

    /// Cells of a width, or larger ones where those would be more than [`MOST_CELLS`].
    pub(crate) fn at_most(source: &Raster, cell: f64) -> Result<Cells> {
        let mut cell = cell;
        loop {
            let cells = Cells::of(source, cell)?;
            if cells.count() <= MOST_CELLS {
                return Ok(cells);
            }
            // At least a pixel more across or down: a quarter more of one pixel is one pixel again, for ever.
            let (wide, high) = cells.pixels;
            let one_more = (cells.lengths.0 / wide as f64 * (wide + 1) as f64)
                .min(cells.lengths.1 / high as f64 * (high + 1) as f64);
            cell = (cells.width() * 1.25).max(one_more);
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.size.0.saturating_mul(self.size.1)
    }

    /// The side of a square as large as one, in metres.
    pub(crate) fn width(&self) -> f64 {
        (self.lengths.0 * self.lengths.1).sqrt()
    }

    /// The middle of a cell, in pixels of the file.
    pub(crate) fn middle(&self, x: usize, y: usize) -> (f64, f64) {
        (
            (x as f64 + 0.5) * self.pixels.0 as f64,
            (y as f64 + 0.5) * self.pixels.1 as f64,
        )
    }

    /// The mean height in metres in each, or not a number where no pixel has data.
    pub(crate) fn means(
        &self,
        source: &Raster,
        band: usize,
        unit: f64,
        on_progress: OnProgress,
    ) -> Result<Vec<f64>> {
        let mut means = vec![0.0; self.count()];
        let mut counts = vec![0u32; means.len()];
        self.gather(source, band, on_progress, &mut |cell, value| {
            means[cell] += value * unit;
            counts[cell] += 1;
        })?;
        for (mean, &count) in means.iter_mut().zip(&counts) {
            // No data gives 0 / 0, which is not a number.
            *mean /= f64::from(count);
        }
        Ok(means)
    }

    /// Hands over each value of a band with the number of its cell, a few rows at a time.
    pub(crate) fn gather(
        &self,
        source: &Raster,
        band: usize,
        on_progress: OnProgress,
        take: &mut dyn FnMut(usize, f64),
    ) -> Result<()> {
        let plan = values_of(source, band, &ConvertOptions::default())?;
        let values = plan.computed.as_ref().expect("they are always computed");
        let width = plan.window.width;
        let mut y = 0;
        values.rows(on_progress, &mut |rows, count| {
            for row in rows.chunks_exact(width).take(count) {
                let first = (y / self.pixels.1) * self.size.0;
                for (x, &value) in row.iter().enumerate() {
                    if value.is_finite() {
                        take(first + x / self.pixels.0, value);
                    }
                }
                y += 1;
            }
            Ok(())
        })
    }

    /// Writes values for all of them as the bands of a GeoTIFF file, in the coordinate system of `source`.
    pub(crate) fn write(&self, bands: &[&Vec<f64>], source: &Raster, path: &Path) -> Result<()> {
        engine::forget_error();
        let options =
            RasterCreationOptions::from_iter(["COMPRESS=ZSTD", "ZSTD_LEVEL=1", "BIGTIFF=IF_SAFER"]);
        let (width, height) = self.size;
        let mut dataset = DriverManager::get_driver_by_name("GTiff")?
            .create_with_band_type_with_options::<f64, _>(
                path,
                width,
                height,
                bands.len(),
                &options,
            )
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        dataset.set_geo_transform(&self.transform)?;
        if let Some(crs) = &source.info().crs {
            dataset.set_spatial_ref(&crs.reference()?)?;
        }
        for (index, &values) in bands.iter().enumerate() {
            let mut band = dataset.rasterband(index + 1)?;
            band.set_no_data_value(Some(f64::NAN))?;
            let mut buffer = Buffer::new(self.size, values.clone());
            band.write((0, 0), self.size, &mut buffer)?;
        }
        dataset.close()?;
        engine::failure().map_or(Ok(()), Err)
    }

    /// The mark of a cell without data.
    pub(crate) const NO_MARK: u8 = 255;

    /// Writes a mark for each of them as a GeoTIFF file, in the coordinate system of `source`.
    pub(crate) fn write_marks(&self, marks: Vec<u8>, source: &Raster, path: &Path) -> Result<()> {
        engine::forget_error();
        let options = RasterCreationOptions::from_iter(["COMPRESS=DEFLATE", "TILED=YES"]);
        let mut dataset = DriverManager::get_driver_by_name("GTiff")?
            .create_with_band_type_with_options::<u8, _>(
                path,
                self.size.0,
                self.size.1,
                1,
                &options,
            )
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        dataset.set_geo_transform(&self.transform)?;
        if let Some(crs) = &source.info().crs {
            dataset.set_spatial_ref(&crs.reference()?)?;
        }
        let mut band = dataset.rasterband(1)?;
        band.set_no_data_value(Some(f64::from(Cells::NO_MARK)))?;
        band.write((0, 0), self.size, &mut Buffer::new(self.size, marks))?;
        dataset.close()?;
        engine::failure().map_or(Ok(()), Err)
    }

    /// The lowest height in metres in each, or not a number where no pixel has data.
    fn lowest(
        &self,
        source: &Raster,
        band: usize,
        unit: f64,
        on_progress: OnProgress,
    ) -> Result<Vec<f64>> {
        let mut lowest = vec![f64::NAN; self.count()];
        self.gather(source, band, on_progress, &mut |cell, value| {
            let cell = &mut lowest[cell];
            // An empty cell is NaN.
            if cell.is_nan() || value * unit < *cell {
                *cell = value * unit;
            }
        })?;
        if lowest.iter().all(|value| value.is_nan()) {
            return Err(Error::new("it holds no data"));
        }
        Ok(lowest)
    }
}

/// Heights on cells, all with a value.
struct Surface {
    values: Vec<f64>,
    size: (usize, usize),
    /// How wide and how high a cell is, in metres.
    lengths: (f64, f64),
}

impl Surface {
    /// The cells that openings with a disk of 1 to `steps` cells take off by more than `slope` times the radius, each opening
    /// worked on what the one before left. `upside_down` turns the heights over first, which finds what lies too low.
    fn marked(&self, slope: f64, steps: usize, upside_down: bool) -> Vec<bool> {
        let cell = (self.lengths.0 * self.lengths.1).sqrt();
        let mut last: Vec<f64> = match upside_down {
            true => self.values.iter().map(|value| -value).collect(),
            false => self.values.clone(),
        };
        let mut marked = vec![false; last.len()];
        for step in 1..=steps {
            let radius = step as f64 * cell;
            let disk = Disk::new(radius, self.lengths);
            let opened = opened(&last, self.size, &disk);
            let limit = slope * radius;
            for ((marked, &last), &opened) in marked.iter_mut().zip(&last).zip(&opened) {
                *marked |= last - opened > limit;
            }
            last = opened;
        }
        marked
    }
}

/// The cells within a radius on the ground, as rows: how far each reaches to each side, from the top one to the bottom one.
pub(crate) struct Disk {
    half_widths: Vec<usize>,
}

impl Disk {
    pub(crate) fn new(radius: f64, (across, down): (f64, f64)) -> Disk {
        // Within a hair, so that a cell that lies just at the radius counts.
        let reach = radius * (1.0 + 1e-9);
        let rows = (reach / down).floor() as isize;
        let half_widths = (-rows..=rows)
            .map(|row| {
                let along = (row as f64 * down).abs();
                ((reach * reach - along * along).max(0.0).sqrt() / across).floor() as usize
            })
            .collect();
        Disk { half_widths }
    }

    fn rows(&self) -> isize {
        (self.half_widths.len() / 2) as isize
    }
}

/// What is left of a surface when all that is narrower than the disk is taken off: the lowest within it around each cell, then
/// the highest of those within it.
fn opened(values: &[f64], size: (usize, usize), disk: &Disk) -> Vec<f64> {
    let eroded = spread(values, size, disk, false);
    spread(&eroded, size, disk, true)
}

/// The lowest, or the highest, of the cells within the disk around each one. Cells beyond the edge do not count.
pub(crate) fn spread(
    values: &[f64],
    (width, height): (usize, usize),
    disk: &Disk,
    highest: bool,
) -> Vec<f64> {
    let mut spread = vec![0.0; values.len()];
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    let rows = height.div_ceil(threads).max(1);
    thread::scope(|scope| {
        let mut threads = Vec::new();
        for (index, part) in spread.chunks_mut(rows * width).enumerate() {
            threads.push(scope.spawn(move || {
                let mut padded = Vec::new();
                let mut along = vec![0.0; width];
                let first = index * rows;
                for (row, out) in part.chunks_exact_mut(width).enumerate() {
                    let y = (first + row) as isize;
                    out.fill(if highest {
                        f64::NEG_INFINITY
                    } else {
                        f64::INFINITY
                    });
                    for (offset, &half) in disk.half_widths.iter().enumerate() {
                        let other = y + offset as isize - disk.rows();
                        if other < 0 || other >= height as isize {
                            continue;
                        }
                        let line = &values[other as usize * width..][..width];
                        along_row(line, half, highest, &mut padded, &mut along);
                        for (out, &value) in out.iter_mut().zip(&along) {
                            *out = if highest {
                                out.max(value)
                            } else {
                                out.min(value)
                            };
                        }
                    }
                }
            }));
        }
        join_all(threads);
    });
    spread
}

/// The lowest or highest within `half` cells on each side of each cell of a row, as van Herk and Gil and Werman find it: two
/// passes over blocks as wide as the window, whatever its width.
fn along_row(line: &[f64], half: usize, highest: bool, padded: &mut Vec<f64>, along: &mut [f64]) {
    if half == 0 {
        along.copy_from_slice(line);
        return;
    }
    let pick = |one: f64, other: f64| {
        if highest {
            one.max(other)
        } else {
            one.min(other)
        }
    };
    let nothing = if highest {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    };
    let span = 2 * half + 1;
    padded.clear();
    padded.resize(half, nothing);
    padded.extend_from_slice(line);
    padded.resize(line.len() + 2 * half, nothing);
    let count = padded.len();
    // From the start of each block, and back from its end.
    let mut ahead = vec![nothing; count];
    let mut behind = vec![nothing; count];
    for index in 0..count {
        ahead[index] = match index % span {
            0 => padded[index],
            _ => pick(ahead[index - 1], padded[index]),
        };
    }
    for index in (0..count).rev() {
        behind[index] = match (index + 1) % span == 0 || index + 1 == count {
            true => padded[index],
            false => pick(behind[index + 1], padded[index]),
        };
    }
    for (x, along) in along.iter_mut().enumerate() {
        *along = pick(behind[x], ahead[x + span - 1]);
    }
}

/// How steep the surface is in each cell, as rise over run: from the cells on both sides, or at an edge from the one beside it.
fn slopes(values: &[f64], (width, height): (usize, usize), (across, down): (f64, f64)) -> Vec<f64> {
    let at = |x: usize, y: usize| values[y * width + x];
    let rise = |before: f64, after: f64, steps: usize, length: f64| match steps {
        0 => 0.0,
        _ => (after - before) / (steps as f64 * length),
    };
    let mut slopes = Vec::with_capacity(values.len());
    for y in 0..height {
        for x in 0..width {
            let (left, right) = (x.saturating_sub(1), (x + 1).min(width - 1));
            let (up, low) = (y.saturating_sub(1), (y + 1).min(height - 1));
            let east = rise(at(left, y), at(right, y), right - left, across);
            let south = rise(at(x, up), at(x, low), low - up, down);
            slopes.push(east.hypot(south));
        }
    }
    slopes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lowest or highest within the disk, cell by cell, as plainly as it can be said.
    fn spread_plainly(
        values: &[f64],
        (width, height): (usize, usize),
        disk: &Disk,
        highest: bool,
    ) -> Vec<f64> {
        let mut spread = Vec::new();
        for y in 0..height as isize {
            for x in 0..width as isize {
                let mut found = if highest {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                };
                for (offset, &half) in disk.half_widths.iter().enumerate() {
                    let other = y + offset as isize - disk.rows();
                    for column in x - half as isize..=x + half as isize {
                        if other < 0
                            || other >= height as isize
                            || column < 0
                            || column >= width as isize
                        {
                            continue;
                        }
                        let value = values[other as usize * width + column as usize];
                        found = if highest {
                            found.max(value)
                        } else {
                            found.min(value)
                        };
                    }
                }
                spread.push(found);
            }
        }
        spread
    }

    #[test]
    fn a_disk_holds_the_cells_within_its_radius_on_the_ground() {
        assert_eq!(Disk::new(1.0, (1.0, 1.0)).half_widths, [0, 1, 0]);
        assert_eq!(Disk::new(2.0, (1.0, 1.0)).half_widths, [0, 1, 2, 1, 0]);
        // Cells twice as high as wide: half as many rows.
        assert_eq!(Disk::new(2.0, (1.0, 2.0)).half_widths, [0, 2, 0]);
    }

    #[test]
    fn the_lowest_and_highest_in_a_disk_are_those_found_cell_by_cell() {
        let size = (37, 23);
        let values: Vec<f64> = (0..size.0 * size.1)
            .map(|index| ((index * 7919) % 101) as f64 - 50.0)
            .collect();
        for radius in [1.0, 2.5, 4.0, 9.0, 40.0] {
            for lengths in [(1.0, 1.0), (0.5, 1.5)] {
                let disk = Disk::new(radius, lengths);
                for highest in [false, true] {
                    let found = spread(&values, size, &disk, highest);
                    assert_eq!(
                        found,
                        spread_plainly(&values, size, &disk, highest),
                        "{radius} {lengths:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_opening_takes_off_what_is_narrower_than_its_disk_and_keeps_the_rest() {
        let size = (30, 30);
        let mut values = vec![0.0; size.0 * size.1];
        // A post of one cell, and a block of 15 by 15.
        values[5 * size.0 + 5] = 10.0;
        for y in 10..25 {
            for x in 10..25 {
                values[y * size.0 + x] = 8.0;
            }
        }
        let opened = opened(&values, size, &Disk::new(2.0, (1.0, 1.0)));
        assert_eq!(opened[5 * size.0 + 5], 0.0);
        assert_eq!(opened[17 * size.0 + 17], 8.0);
        assert!(
            opened
                .iter()
                .zip(&values)
                .all(|(opened, value)| opened <= value)
        );
    }

    #[test]
    fn slopes_are_rise_over_run_on_the_ground() {
        // Rising 1 m in 4 m to the east, on cells 2 m wide and 3 m high.
        let size = (5, 4);
        let values: Vec<f64> = (0..20).map(|index| (index % 5) as f64 * 0.5).collect();
        for slope in slopes(&values, size, (2.0, 3.0)) {
            assert!((slope - 0.25).abs() < 1e-12, "{slope}");
        }
    }

    #[test]
    fn a_pit_is_not_ground_but_nothing_stands_in_it() {
        let judging = Judging {
            threshold: 0.5,
            scalar: 0.0,
            unit: 1.0,
        };
        assert_eq!(judging.judge(1.0, 3.0, 0.0), 1.0);
        assert!(judging.kind(1.0, 3.0, 0.0, 1.0).is_nan());
        assert_eq!(judging.kind(5.0, 3.0, 0.0, 0.4), TREE_MARK);
        assert_eq!(judging.kind(5.0, 3.0, 0.0, 0.5), BUILDING_MARK);
        assert!(judging.kind(f64::NAN, 3.0, 0.0, 1.0).is_nan());
    }

    #[test]
    fn a_pixel_is_ground_within_the_threshold_and_what_the_slope_adds() {
        let judging = Judging {
            threshold: 0.5,
            scalar: 1.0,
            unit: 0.3048,
        };
        // 10 feet is 3.048 m.
        assert!(judging.judge(10.0, 3.0, 0.0).is_nan());
        assert_eq!(judging.judge(10.0, 2.0, 0.5), 1.0);
        assert!(judging.judge(10.0, 2.0, 0.6).is_nan());
        assert_eq!(judging.judge(0.0, 0.6, 0.0), 1.0);
    }
}
