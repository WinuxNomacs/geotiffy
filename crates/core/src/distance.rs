//! How far each pixel lies from the nearest cell of a band that has a value, or one of the values listed: the exact distance
//! between the middles of the pixels, in two passes as Meijster, Roerdink and Hesselink (2000) and Felzenszwalb and
//! Huttenlocher (2012) work it out (from training knowledge). The first goes down and up each column and finds how many rows
//! away the nearest such cell in it is; the second goes along each row and finds the nearest of those, by the lower envelope
//! of the parabolas they make. The first keeps what it found in a scratch file of 4 bytes for each pixel, row by row, so that
//! memory never holds the raster. Distances are in the units of the coordinate system, and in metres where those are degrees,
//! each row by the length of a degree across at its own latitude.

use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::thread;

use crate::compute::join_all;
use crate::convert::ConvertOptions;
use crate::crs::Crs;
use crate::description::{BandDescription, Description};
use crate::error::{Error, Result};
use crate::identify::number_text;
use crate::job::{OnProgress, report};
use crate::made_by::Recording;
use crate::numbers::Numbers;
use crate::pixels::{Blank, NewRaster};
use crate::raster::{MAX_PIXELS_PER_READ, Raster, Window};

/// The mean radius of the earth, in metres, by which degrees become metres.
pub(crate) const EARTH_RADIUS: f64 = 6_371_008.8;

/// No cell to measure to in a column.
const NONE: u32 = u32::MAX;

/// How many rows are read, or worked out in threads, at once.
const ROWS: usize = 256;

/// The same of a raster so wide, as many of them as can be read at once.
fn rows_at_once(width: usize) -> usize {
    (MAX_PIXELS_PER_READ / width.max(1)).clamp(1, ROWS)
}

/// Whether a distance is no more than the one asked for, but for what rounding adds: three steps of 0.1 are 0.3.
pub(crate) fn is_within(distance: f64, within: f64) -> bool {
    distance <= within * (1.0 + 1e-9)
}

/// Whether a number as a band stores it stands for a value asked for. The band may hold the nearest it can to the value: 0.1
/// as a 32-bit fraction is not 0.1, and neither is a stored 3 times a scale of 0.1 quite 0.3.
fn stands_for(
    stored: f64,
    asked: f64,
    (times, plus): (f64, f64),
    numbers: Option<Numbers>,
) -> bool {
    if stored * times + plus == asked {
        return true;
    }
    let wanted = (asked - plus) / times;
    match numbers {
        Some(Numbers::Float32) => stored == f64::from(wanted as f32),
        Some(Numbers::Float64) | None => {
            let largest = (stored * times).abs().max(plus.abs());
            (times, plus) != (1.0, 0.0)
                && (stored * times + plus - asked).abs() <= 4.0 * f64::EPSILON * largest
        }
        Some(_) => {
            stored == wanted.round() && (stored - wanted).abs() <= 1e-9 * stored.abs().max(1.0)
        }
    }
}

/// What [`Raster::distance`] is to make.
#[derive(Debug, Clone, PartialEq)]
pub struct DistanceToCells {
    /// Counted from 1.
    pub band: usize,
    /// The values of the cells to measure to, with the scale and the offset that the file names. Without any, every cell
    /// that has a value.
    pub values: Vec<f64>,
    /// Pixels farther than this from all such cells have none.
    pub within: Option<f64>,
    /// `compression`, `layout`, `overwrite`, `made_from` and `record` are as for converting; the rest is not used, since
    /// the result has the pixels of the raster.
    pub options: ConvertOptions,
}

/// What [`Raster::distance`] or [`crate::Features::distance`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeDistance {
    /// The cells, or the features, measured to.
    pub found: u64,
    pub width: usize,
    pub height: usize,
}

/// How long a step to the next column and to the next row is in each row of pixels: in the units of the coordinate system, or
/// in metres where those are degrees.
pub(crate) struct Lengths {
    across: f64,
    up: f64,
    /// For degrees, the latitude of the middle of the first row and how much it changes from one row to the next.
    latitudes: Option<(f64, f64)>,
}

impl Lengths {
    pub(crate) fn of(crs: Option<&Crs>, transform: [f64; 6]) -> Lengths {
        let [_, a, b, north, d, e] = transform;
        let (across, up) = (a.hypot(d), b.hypot(e));
        match crs.is_some_and(Crs::is_geographic) {
            true => {
                let metres = EARTH_RADIUS.to_radians();
                Lengths {
                    across: across * metres,
                    up: up * metres,
                    latitudes: Some((north + 0.5 * e, e)),
                }
            }
            false => Lengths {
                across,
                up,
                latitudes: None,
            },
        }
    }

    /// Those of a row, counted from 0.
    pub(crate) fn of_row(&self, row: usize) -> (f64, f64) {
        match self.latitudes {
            Some((first, step)) => {
                let latitude = (first + step * row as f64).clamp(-90.0, 90.0).to_radians();
                // Not quite 0 at a pole, so that a row there still has a length across to divide by.
                (self.across * latitude.cos().max(1e-9), self.up)
            }
            None => (self.across, self.up),
        }
    }
}

impl Raster {
    /// A raster of one band of 32-bit fractions on the pixels of this one: how far the middle of each lies from that of the
    /// nearest cell of `how.band` that has a value, or one of `how.values`. NaN farther than `how.within`.
    pub fn distance(
        &self,
        how: &DistanceToCells,
        result: &Path,
        on_progress: OnProgress,
    ) -> Result<MadeDistance> {
        let about = self.number_band(how.band)?;
        if how.within.is_some_and(|it| !(it.is_finite() && it > 0.0)) {
            return Err(Error::new("the distance within must be more than 0"));
        }
        if how.values.iter().any(|it| !it.is_finite()) {
            return Err(Error::new("the values to measure to must be numbers"));
        }
        let info = self.info();
        let (width, height) = (info.width, info.height);
        let transform = self.transform().unwrap_or([0.0, 1.0, 0.0, 0.0, 0.0, -1.0]);
        let lengths = Lengths::of(info.crs.as_ref(), transform);
        let options = &how.options.for_file(result)?;
        let mut sources: Vec<&Path> = vec![info.path.as_path()];
        sources.extend(options.made_from.iter().map(PathBuf::as_path));
        let mut new = NewRaster::create(
            result,
            Blank {
                width,
                height,
                numbers: Numbers::Float32,
                position: self.transform(),
                about: Description {
                    crs: info.crs.clone(),
                    nodata: Some(f64::NAN),
                    bands: vec![BandDescription {
                        name: "distance".to_owned(),
                        ..BandDescription::default()
                    }],
                    metadata: Vec::new(),
                },
                has_opacity: false,
                compression: options.compression,
                layout: options.layout,
                xyz: options.xyz,
                overwrite: options.overwrite,
            },
            &sources,
        )?;
        if options.record {
            let to = match how.values.is_empty() {
                true => "every cell with a value".to_owned(),
                false => {
                    let values: Vec<String> =
                        how.values.iter().map(|it| number_text(*it)).collect();
                    format!("cells of {}", values.join(", "))
                }
            };
            let mut recording = (Recording::new("distance").reading(self))
                .with("Band", how.band.to_string())
                .with("To", to);
            if let Some(within) = how.within {
                recording = recording.with("Within", number_text(within));
            }
            new.record(recording.with_all(options.settings()));
        }

        let beside = std::path::absolute(result)
            .ok()
            .and_then(|it| it.parent().map(Path::to_owned))
            .unwrap_or_default();
        let scratch = tempfile::Builder::new()
            .prefix("geotiffy-distance-")
            .tempdir_in(&beside)
            .map_err(|error| {
                Error::new(format!("cannot write in {}: {error}", beside.display()))
            })?;
        let rows_file = scratch.path().join("rows");
        let numbers = Numbers::named(&about.data_type);
        let is_target = |value: f64| match how.values.is_empty() {
            true => !value.is_nan(),
            false => (how.values.iter())
                .any(|&asked| stands_for(value, asked, about.conversion, numbers)),
        };
        let found = self.down_and_up(how.band, &rows_file, &is_target, &mut |done| {
            on_progress(done * 0.5)
        })?;
        if found == 0 {
            return Err(Error::new(match how.values.is_empty() {
                true => format!("no cell of band {} has a value", how.band),
                false => format!("no cell of band {} has one of the values", how.band),
            }));
        }
        along_rows(
            &rows_file,
            (width, height),
            &lengths,
            how.within,
            &mut new,
            &mut |done| on_progress(0.5 + done * 0.35),
        )?;
        drop(scratch);
        new.finish(&mut |done| on_progress(0.85 + done * 0.15))?;
        Ok(MadeDistance {
            found,
            width,
            height,
        })
    }

    /// For each pixel, how many rows away the nearest cell to measure to in its column is, or [`NONE`], into `file` row by row.
    /// The number of such cells.
    fn down_and_up(
        &self,
        band: usize,
        file: &Path,
        is_target: &dyn Fn(f64) -> bool,
        on_progress: OnProgress,
    ) -> Result<u64> {
        let info = self.info();
        let (width, height) = (info.width, info.height);
        let about = self.number_band(band)?;
        let cannot =
            |error: std::io::Error| Error::new(format!("cannot write a scratch file: {error}"));
        let mut found = 0;
        // Down: rows since the last such cell above.
        {
            let mut out = BufWriter::new(File::create(file).map_err(cannot)?);
            let mut above = vec![NONE; width];
            let mut bytes = Vec::with_capacity(width * 4);
            let at_once = rows_at_once(width);
            for y in (0..height).step_by(at_once) {
                report(on_progress, y, 2 * height)?;
                let window = Window {
                    x: 0,
                    y,
                    width,
                    height: at_once.min(height - y),
                };
                let mut values = self.read(band, window, width, window.height)?;
                let opacity = match info.opacity_band == Some(band) {
                    true => None,
                    false => self.opacity(window, width, window.height)?,
                };
                for (index, value) in values.iter_mut().enumerate() {
                    let hidden = opacity.as_ref().is_some_and(|it| it[index] == 0.0);
                    if hidden || about.is_missing(*value) {
                        *value = f64::NAN;
                    }
                }
                for row in values.chunks_exact(width) {
                    bytes.clear();
                    for (rows, &value) in above.iter_mut().zip(row) {
                        *rows = match is_target(value) {
                            true => {
                                found += 1;
                                0
                            }
                            // Once none, it stays none: NONE + 1 is NONE.
                            false => rows.saturating_add(1),
                        };
                        bytes.extend_from_slice(&rows.to_ne_bytes());
                    }
                    out.write_all(&bytes).map_err(cannot)?;
                }
            }
            out.flush().map_err(cannot)?;
        }
        // Up: the nearer of the rows since the last such cell below and those above.
        let mut both = OpenOptions::new()
            .read(true)
            .write(true)
            .open(file)
            .map_err(cannot)?;
        let mut below = vec![NONE; width];
        let mut bytes = vec![0; width * 4];
        for row in (0..height).rev() {
            if row % ROWS == 0 {
                report(on_progress, 2 * height - row, 2 * height)?;
            }
            let at = SeekFrom::Start(row as u64 * width as u64 * 4);
            both.seek(at).map_err(cannot)?;
            both.read_exact(&mut bytes).map_err(cannot)?;
            for (rows, stored) in below.iter_mut().zip(bytes.as_chunks_mut::<4>().0) {
                let above = u32::from_ne_bytes(*stored);
                *rows = match above {
                    0 => 0,
                    _ => rows.saturating_add(1),
                };
                *stored = above.min(*rows).to_ne_bytes();
            }
            both.seek(at).map_err(cannot)?;
            both.write_all(&bytes).map_err(cannot)?;
        }
        both.flush().map_err(cannot)?;
        Ok(found)
    }
}

/// The second pass: the distance of each pixel, from the rows of `file`, written into the band of `new`.
fn along_rows(
    file: &Path,
    (width, height): (usize, usize),
    lengths: &Lengths,
    within: Option<f64>,
    new: &mut NewRaster,
    on_progress: OnProgress,
) -> Result<()> {
    let cannot = |error: std::io::Error| Error::new(format!("cannot read a scratch file: {error}"));
    let mut input = BufReader::new(File::open(file).map_err(cannot)?);
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    let mut bytes = vec![0; width * 4];
    let at_once = rows_at_once(width);
    for y in (0..height).step_by(at_once) {
        report(on_progress, y, height)?;
        let count = at_once.min(height - y);
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            input.read_exact(&mut bytes).map_err(cannot)?;
            let row: Vec<u32> = (bytes.as_chunks::<4>().0.iter())
                .map(|it| u32::from_ne_bytes(*it))
                .collect();
            rows.push(row);
        }
        let share = count.div_ceil(threads);
        let rows = &rows;
        let parts = thread::scope(|scope| {
            let threads = (0..count)
                .step_by(share)
                .map(|first| {
                    scope.spawn(move || {
                        let mut out = Vec::with_capacity(share * width * 4);
                        let mut squared = vec![0.0; width];
                        for (index, row) in
                            rows[first..(first + share).min(count)].iter().enumerate()
                        {
                            let (across, up) = lengths.of_row(y + first + index);
                            nearest(row, (up / across).powi(2), &mut squared);
                            for &value in &squared {
                                let distance = across * value.sqrt();
                                let value = match within.is_none_or(|it| is_within(distance, it)) {
                                    true => distance as f32,
                                    false => f32::NAN,
                                };
                                out.extend_from_slice(&value.to_ne_bytes());
                            }
                        }
                        out
                    })
                })
                .collect();
            join_all(threads)
        });
        let window = Window {
            x: 0,
            y,
            width,
            height: count,
        };
        new.write(1, window, &parts.concat())?;
    }
    report(on_progress, 1, 1)
}

/// For each column of a row, the square of the distance to the nearest cell, in steps across: the least of (column - i)² +
/// `ratio` rows[i]² over the columns i with a cell in them, `ratio` being the square of a step up in steps across. Infinite
/// without any.
fn nearest(rows: &[u32], ratio: f64, squared: &mut [f64]) {
    let height = |column: usize| ratio * f64::from(rows[column]).powi(2);
    // The parabolas of the lower envelope, from west to east, and where each takes over from the one before.
    let mut lowest: Vec<usize> = Vec::with_capacity(rows.len());
    let mut from: Vec<f64> = Vec::with_capacity(rows.len());
    for (column, &rows_away) in rows.iter().enumerate() {
        if rows_away == NONE {
            continue;
        }
        let here = height(column) + (column * column) as f64;
        loop {
            let Some(&last) = lowest.last() else {
                lowest.push(column);
                from.push(f64::NEG_INFINITY);
                break;
            };
            let there = height(last) + (last * last) as f64;
            let meets = (here - there) / (2.0 * (column - last) as f64);
            if meets <= *from.last().expect("one for each") {
                lowest.pop();
                from.pop();
            } else {
                lowest.push(column);
                from.push(meets);
                break;
            }
        }
    }
    if lowest.is_empty() {
        squared.fill(f64::INFINITY);
        return;
    }
    let mut at = 0;
    for (column, squared) in squared.iter_mut().enumerate() {
        while at + 1 < lowest.len() && from[at + 1] < column as f64 {
            at += 1;
        }
        let off = column as f64 - lowest[at] as f64;
        *squared = off * off + height(lowest[at]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_stands_for_the_value_that_the_band_holds_as_nearly_as_it_can_and_for_no_other() {
        let plain = (1.0, 0.0);
        let single = Some(Numbers::Float32);
        assert!(stands_for(f64::from(0.1_f32), 0.1, plain, single));
        assert!(!stands_for(
            f64::from(0.1_f32.next_up()),
            0.1,
            plain,
            single
        ));
        assert!(!stands_for(f64::NAN, 0.1, plain, single));
        let byte = Some(Numbers::UInt8);
        assert!(stands_for(3.0, 0.3, (0.1, 0.0), byte));
        assert!(!stands_for(3.0, 0.31, (0.1, 0.0), byte));
        assert!(!stands_for(2.0, 2.4, plain, byte) && !stands_for(2.0, 1.6, plain, byte));
        let double = Some(Numbers::Float64);
        assert!(stands_for(3.0, 0.3, (0.1, 0.0), double));
        assert!(!stands_for(0.1_f64.next_up(), 0.1, plain, double));
    }

    #[test]
    fn a_very_wide_raster_is_taken_in_fewer_rows_at_once() {
        for width in [
            1,
            1000,
            262_144,
            262_145,
            1_000_000,
            MAX_PIXELS_PER_READ,
            usize::MAX,
        ] {
            let rows = rows_at_once(width);
            assert!((1..=ROWS).contains(&rows), "{width}: {rows}");
            assert!(
                rows == 1 || rows * width <= MAX_PIXELS_PER_READ,
                "{width}: {rows}"
            );
        }
        assert_eq!((rows_at_once(262_144), rows_at_once(262_145)), (256, 255));
    }

    /// The same by trying every column.
    fn every(rows: &[u32], ratio: f64) -> Vec<f64> {
        (0..rows.len())
            .map(|column| {
                (rows.iter().enumerate())
                    .filter(|(_, it)| **it != NONE)
                    .map(|(i, &it)| {
                        (column as f64 - i as f64).powi(2) + ratio * f64::from(it).powi(2)
                    })
                    .fold(f64::INFINITY, f64::min)
            })
            .collect()
    }

    #[test]
    fn the_lower_envelope_finds_the_nearest_cell_as_trying_every_column_does() {
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = |most: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % most
        };
        for round in 0..200 {
            let width = 1 + next(60) as usize;
            let rows: Vec<u32> = (0..width)
                .map(|_| match next(4) {
                    0 => NONE,
                    _ => next(30) as u32,
                })
                .collect();
            let ratio = [1.0, 0.25, 4.0, 2.7][round % 4];
            let mut squared = vec![0.0; width];
            nearest(&rows, ratio, &mut squared);
            let expected = every(&rows, ratio);
            for (one, other) in squared.iter().zip(&expected) {
                assert!(
                    one == other || (one - other).abs() < 1e-9 * other,
                    "{rows:?} {squared:?} {expected:?}"
                );
            }
        }
        let mut squared = vec![0.0; 3];
        nearest(&[NONE; 3], 1.0, &mut squared);
        assert_eq!(squared, [f64::INFINITY; 3]);
    }

    #[test]
    fn a_step_across_in_degrees_is_shorter_by_the_cosine_of_the_latitude_of_its_row() {
        let crs = Crs::from_epsg(4326).unwrap();
        let lengths = Lengths::of(Some(&crs), [10.0, 0.5, 0.0, 61.0, 0.0, -0.5]);
        let degree = EARTH_RADIUS.to_radians();
        // The middle of the third row is at 59.75.
        let (across, up) = lengths.of_row(2);
        assert!((across - 0.5 * degree * 59.75f64.to_radians().cos()).abs() < 1e-6);
        assert!((up - 0.5 * degree).abs() < 1e-6);
        let projected = Lengths::of(
            Some(&Crs::from_epsg(32633).unwrap()),
            [0.0, 2.0, 0.0, 0.0, 0.0, -3.0],
        );
        assert_eq!(projected.of_row(1000), (2.0, 3.0));
    }
}
