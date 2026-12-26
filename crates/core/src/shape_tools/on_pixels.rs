//! The pixels of a raster made from features: where they lie, and how its parts are worked out in threads and written. The
//! tools that make such rasters share them, so that each has the same grid, the same cut and the same metres for degrees.

use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::thread;

use crate::compute::join_all;
use crate::convert::{ConvertOptions, Outlook};
use crate::crs::{Conversion, Crs};
use crate::cut::{Polygon, Shape};
use crate::description::{BandDescription, Description};
use crate::error::{Error, Result};
use crate::features::Features;
use crate::job::{OnProgress, report};
use crate::made_by::Recording;
use crate::numbers::Numbers;
use crate::pixels::{Blank, NewRaster};
use crate::raster::Window;

/// The side of the parts of the raster that are worked out at once, each in a thread of its own.
pub(super) const TILE: usize = 256;

pub(super) use crate::distance::EARTH_RADIUS;

/// The pixels of the result.
pub(super) struct Pixels {
    pub(super) crs: Option<Crs>,
    pub(super) transform: [f64; 6],
    pub(super) size: (usize, usize),
    /// Pixels whose middle lies outside all of these have no value.
    pub(super) inside: Option<Vec<Polygon>>,
}

impl Pixels {
    /// Those the options give, around the places of the features in the coordinate system of the result, `crs`, widened
    /// by `margin` across and up on each side when the pixels are not those of another file.
    pub(super) fn of(
        options: &ConvertOptions,
        crs: Option<Crs>,
        places: impl Iterator<Item = (f64, f64)>,
        margin: (f64, f64),
    ) -> Result<Pixels> {
        if let Some(like) = &options.like {
            let across = like.grid.transform[1];
            let inside = match &options.cut {
                Some(cut) => Some(cut.outlines(crs.as_ref(), across / 10.0)?),
                None => None,
            };
            return Ok(Pixels {
                crs,
                transform: like.grid.transform,
                size: like.grid.size,
                inside,
            });
        }
        let Some(size) = options.pixel_size else {
            return Err(Error::new(
                "the pixels need a size, or to be those of another file",
            ));
        };
        let (mut west, mut east, mut south, mut north) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        let mut inside = None;
        match &options.cut {
            Some(cut) => {
                let outlines = cut.outlines(crs.as_ref(), size / 10.0)?;
                for &(x, y) in outlines.iter().flatten().flatten() {
                    (west, east, south, north) =
                        (west.min(x), east.max(x), south.min(y), north.max(y));
                }
                if matches!(cut.shape, Shape::Polygons(_)) {
                    inside = Some(outlines);
                }
            }
            None => {
                for (x, y) in places {
                    (west, east, south, north) =
                        (west.min(x), east.max(x), south.min(y), north.max(y));
                }
                (west, east, south, north) = (
                    west - margin.0,
                    east + margin.0,
                    south - margin.1,
                    north + margin.1,
                );
            }
        }
        if !(west.is_finite() && south.is_finite()) {
            return Err(Error::new("no corner of the features has a value"));
        }
        let (west, south) = ((west / size).floor() * size, (south / size).floor() * size);
        let (mut east, mut north) = ((east / size).ceil() * size, (north / size).ceil() * size);
        if east <= west {
            east = west + size;
        }
        if north <= south {
            north = south + size;
        }
        // A side that is not a number of pixels becomes one.
        let count = |length: f64| (length / size).round().max(1.0);
        let (across, up) = (count(east - west), count(north - south));
        let most = i32::MAX as f64;
        if across > most || up > most {
            return Err(Error::new(format!(
                "the result would have {across} x {up} pixels, which is too many for a file"
            )));
        }
        Ok(Pixels {
            crs,
            transform: [west, size, 0.0, north, 0.0, -size],
            size: (across as usize, up as usize),
            inside,
        })
    }

    /// What the coordinates of the result are multiplied by to be metres across and up, at the middle of the pixels, where
    /// they are degrees: east-west shortened by the cosine of the latitude. Otherwise 1.
    pub(super) fn scale(&self) -> (f64, f64) {
        match self.crs.as_ref().is_some_and(Crs::is_geographic) {
            true => {
                let [_, _, _, north, _, up] = self.transform;
                let middle = (north + up * self.size.1 as f64 / 2.0).to_radians();
                let metres = EARTH_RADIUS.to_radians();
                (metres * middle.cos(), metres)
            }
            false => (1.0, 1.0),
        }
    }

    /// The middle of a pixel, in the coordinates of the result.
    pub(super) fn middle(&self, column: usize, row: usize) -> (f64, f64) {
        let [west, across, _, north, _, up] = self.transform;
        (
            west + (column as f64 + 0.5) * across,
            north + (row as f64 + 0.5) * up,
        )
    }

    /// The column and row of a place in the coordinates of the result, as fractions: the middle of the first pixel is (0.5, 0.5).
    pub(super) fn to_pixel(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let [west, across, _, north, _, up] = self.transform;
        ((x - west) / across, (y - north) / up)
    }

    /// Whether the middle of each pixel of the part lies inside the cut, row by row. `None` when there is no cut of polygons.
    pub(super) fn inside_of(&self, tile: Window) -> Option<Vec<bool>> {
        let inside = self.inside.as_ref()?;
        let mut all = Vec::with_capacity(tile.width * tile.height);
        for row in tile.y..tile.y + tile.height {
            let crossings = crossings(inside, self.middle(0, row).1);
            for column in tile.x..tile.x + tile.width {
                let x = self.middle(column, row).0;
                all.push((crossings.iter()).any(|it| it.partition_point(|&at| at < x) % 2 == 1));
            }
        }
        Some(all)
    }

    /// The parts of the raster that are worked out at once.
    pub(super) fn tiles(&self) -> Vec<Window> {
        let (width, height) = self.size;
        (0..height)
            .step_by(TILE)
            .flat_map(|y| {
                (0..width).step_by(TILE).map(move |x| Window {
                    x,
                    y,
                    width: TILE.min(width - x),
                    height: TILE.min(height - y),
                })
            })
            .collect()
    }

    /// The size of the raster of one band of these numbers, found without making it.
    pub(super) fn outlook(&self, numbers: Numbers) -> Outlook {
        let (width, height) = self.size;
        Outlook {
            width,
            height,
            bands: 1,
            pixel_width: self.transform[1],
            pixel_height: -self.transform[5],
            bytes: width as u64 * height as u64 * numbers.bytes() as u64,
            resampling: None,
            accuracy: None,
        }
    }

    /// A new raster of one band on these pixels, from the features, recording how it was made when the options say so: by
    /// `tool`, with `said` in words.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new_raster(
        &self,
        features: &Features,
        options: &ConvertOptions,
        numbers: Numbers,
        nodata: Option<f64>,
        band: &str,
        result: &Path,
        tool: &str,
        said: Vec<(&str, String)>,
    ) -> Result<NewRaster> {
        let options = &options.for_file(result)?;
        let mut sources: Vec<&Path> = vec![features.info().path.as_path()];
        sources.extend(options.made_from.iter().map(PathBuf::as_path));
        let (width, height) = self.size;
        let mut new = NewRaster::create(
            result,
            Blank {
                width,
                height,
                numbers,
                position: Some(self.transform),
                about: Description {
                    crs: self.crs.clone(),
                    nodata,
                    bands: vec![BandDescription {
                        name: band.to_owned(),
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
            let reading = (options.made_from.iter()).fold(
                Recording::new(tool).reading_file(&features.info().path),
                |recording, file| recording.reading_file(file),
            );
            let recording = (said.into_iter())
                .fold(reading, |recording, (name, value)| {
                    recording.with(name, value)
                })
                .with_all(options.settings());
            new.record(recording);
        }
        Ok(new)
    }

    /// Works out the parts of the raster in threads, each giving the bytes of its pixels row by row, and writes them into
    /// its only band; then finishes the file. The work takes `share` of the progress, finishing the rest after `before`.
    pub(super) fn write_all(
        &self,
        mut new: NewRaster,
        work: impl Fn(Window) -> Vec<u8> + Sync,
        before: f64,
        on_progress: OnProgress,
    ) -> Result<()> {
        let tiles = self.tiles();
        let threads = thread::available_parallelism().map_or(1, NonZero::get);
        let work = &work;
        let share = (1.0 - before) * 0.6;
        let mut filling = |done: f64| on_progress(before + done * share);
        for (round, now) in tiles.chunks(threads).enumerate() {
            let filled = thread::scope(|scope| {
                let threads = (now.iter())
                    .map(|&tile| scope.spawn(move || work(tile)))
                    .collect();
                join_all(threads)
            });
            for (tile, bytes) in now.iter().zip(filled) {
                new.write(1, *tile, &bytes)?;
            }
            report(&mut filling, round * threads + now.len(), tiles.len())?;
        }
        let rest = 1.0 - before - share;
        new.finish(&mut |done| on_progress(before + share + done * rest))
    }
}

/// The coordinate system of the result: that of the other file whose pixels it takes, the one asked for, or the layer's.
pub(super) fn crs_of(features: &Features, options: &ConvertOptions) -> Option<Crs> {
    match &options.like {
        Some(like) => like.crs.clone(),
        None => (options.crs.clone()).or_else(|| features.info().crs.clone()),
    }
}

/// From the coordinates of the layer to those of the result. `None` when they are the same, or neither says what it is.
pub(super) fn conversion_to(features: &Features, crs: Option<&Crs>) -> Result<Option<Conversion>> {
    match (&features.info().crs, crs) {
        (Some(own), Some(wanted)) => Conversion::between(own, wanted),
        (None, Some(_)) => Err(Error::new(
            "the layer does not say where it lies, so its points cannot be put on pixels in a coordinate system",
        )),
        _ => Ok(None),
    }
}

/// For each polygon, from west to east, where its outlines cross the line across at `y`. A place lies in a polygon when an odd
/// number of them are west of it.
pub(super) fn crossings(polygons: &[Polygon], y: f64) -> Vec<Vec<f64>> {
    (polygons.iter())
        .map(|outlines| {
            let mut crossed = Vec::new();
            for outline in outlines {
                for (at, &(x0, y0)) in outline.iter().enumerate() {
                    let (x1, y1) = outline[(at + 1) % outline.len()];
                    if (y0 > y) != (y1 > y) {
                        crossed.push(x0 + (y - y0) / (y1 - y0) * (x1 - x0));
                    }
                }
            }
            crossed.sort_by(f64::total_cmp);
            crossed
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_lies_in_a_polygon_with_an_odd_number_of_crossings_to_its_west_and_not_in_its_hole() {
        let outside = vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let hole = vec![(4.0, 4.0), (6.0, 4.0), (6.0, 6.0), (4.0, 6.0)];
        let found = crossings(&[vec![outside, hole]], 5.0);
        assert_eq!(found, vec![vec![0.0, 4.0, 6.0, 10.0]]);
        let is_in = |x: f64| found[0].partition_point(|&at| at < x) % 2 == 1;
        assert!(is_in(2.0) && !is_in(5.0) && is_in(8.0) && !is_in(11.0) && !is_in(-1.0));
    }
}
