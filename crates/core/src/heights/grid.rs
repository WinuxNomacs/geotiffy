//! The height of the sea above an ellipsoid at any place, from the grid of a model.

use std::collections::HashMap;
use std::path::Path;

use super::packed::{Packed, SIDE};
use crate::error::{Error, Result};
use crate::raster::{Raster, Window};

/// Pieces of a grid that are kept unpacked. A survey needs up to four, a country some dozens.
const MOST_PIECES: usize = 64;

/// The grid of a geoid model: its height in metres at the crossings of meridians and parallels.
pub(crate) struct Grid {
    source: Source,
    /// The longitude and latitude of the first number, in degrees.
    west: f64,
    north: f64,
    /// Degrees from one number to the next, both more than 0.
    across: f64,
    down: f64,
    columns: usize,
    rows: usize,
    /// It goes around the whole earth, so the last column is beside the first.
    is_round: bool,
    pieces: HashMap<usize, Vec<f32>>,
}

enum Source {
    Packed(Packed),
    File { raster: Box<Raster>, band: usize },
}

impl Grid {
    /// One of the world, which starts at the north pole and at 180 degrees west.
    pub(super) fn packed(bytes: &'static [u8]) -> Result<Grid> {
        let packed = Packed::new(bytes)
            .ok_or_else(|| Error::new("the model inside the program is damaged"))?;
        let step = 360.0 / packed.columns as f64;
        Ok(Grid {
            west: -180.0,
            north: 90.0,
            across: step,
            down: step,
            columns: packed.columns,
            rows: packed.rows,
            is_round: true,
            source: Source::Packed(packed),
            pieces: HashMap::new(),
        })
    }

    /// One in a file as PROJ publishes them.
    pub(super) fn file(path: &Path) -> Result<Grid> {
        let raster = Raster::open(path)?;
        let info = raster.info();
        let [left, across, 0.0, top, 0.0, down] = raster
            .position()
            .ok_or_else(|| Error::new("the model does not say where it is"))?
        else {
            return Err(Error::new("the model is turned"));
        };
        let is_upright = across > 0.0 && down < 0.0 && info.width > 1 && info.height > 1;
        if !is_upright || !info.crs.as_ref().is_some_and(|crs| crs.is_geographic()) {
            return Err(Error::new(
                "the model is not a grid of longitudes and latitudes",
            ));
        }
        // Others tell how good the first one is.
        let named = |it: &crate::raster::BandInfo| it.name.as_deref() == Some("geoid_undulation");
        let band = info.bands.iter().position(named).unwrap_or(0) + 1;
        Ok(Grid {
            // A number stands for the middle of its pixel.
            west: left + across / 2.0,
            north: top + down / 2.0,
            across,
            down: -down,
            columns: info.width,
            rows: info.height,
            is_round: (info.width as f64 * across - 360.0).abs() < across / 2.0,
            source: Source::File {
                raster: Box::new(raster),
                band,
            },
            pieces: HashMap::new(),
        })
    }

    /// Between the four numbers around the place, as PROJ does it. NaN where the model has none.
    pub(crate) fn height(&mut self, longitude: f64, latitude: f64) -> Result<f64> {
        if !longitude.is_finite() || !latitude.is_finite() {
            return Ok(f64::NAN);
        }
        // A little outside by the rounding of its edges is on the edge.
        let slack = 1e-6;
        let mut column = (longitude - self.west).rem_euclid(360.0) / self.across;
        let row = (self.north - latitude) / self.down;
        let (last_column, last_row) = ((self.columns - 1) as f64, (self.rows - 1) as f64);
        if !self.is_round {
            let around = 360.0 / self.across;
            if column > around - slack {
                column = 0.0;
            }
            if column > last_column + slack {
                return Ok(f64::NAN);
            }
            column = column.min(last_column);
        }
        if row < -slack || row > last_row + slack {
            return Ok(f64::NAN);
        }
        let row = row.clamp(0.0, last_row);
        let (left, top) = (column.floor(), row.floor());
        let (right_part, lower_part) = (column - left, row - top);
        let mut height = 0.0;
        for (step_down, part_down) in [(0, 1.0 - lower_part), (1, lower_part)] {
            for (step_across, part_across) in [(0, 1.0 - right_part), (1, right_part)] {
                let part = part_down * part_across;
                if part > 0.0 {
                    let column = (left as usize + step_across) % self.columns;
                    height += part * self.number(column, top as usize + step_down)?;
                }
            }
        }
        Ok(height)
    }

    fn number(&mut self, column: usize, row: usize) -> Result<f64> {
        let left = column / SIDE;
        let width = SIDE.min(self.columns - left * SIDE);
        let piece = row / SIDE * self.columns.div_ceil(SIDE) + left;
        let at = row % SIDE * width + column % SIDE;
        if let Some(numbers) = self.pieces.get(&piece) {
            return Ok(f64::from(numbers[at]));
        }
        let numbers = match &self.source {
            Source::Packed(packed) => (packed.piece(piece))
                .ok_or_else(|| Error::new("the model inside the program is damaged"))?,
            Source::File { raster, band } => {
                let top = row / SIDE * SIDE;
                let window = Window {
                    x: left * SIDE,
                    y: top,
                    width,
                    height: SIDE.min(self.rows - top),
                };
                let about = raster.number_band(*band)?;
                (raster.read(*band, window, window.width, window.height)?)
                    .into_iter()
                    .map(|value| match about.is_missing(value) {
                        true => f32::NAN,
                        false => (value * about.conversion.0 + about.conversion.1) as f32,
                    })
                    .collect()
            }
        };
        if self.pieces.len() >= MOST_PIECES {
            self.pieces.clear();
        }
        let number = f64::from(numbers[at]);
        self.pieces.insert(piece, numbers);
        Ok(number)
    }
}
