//! Heights of the shuttle mission SRTM: a square of one degree, named after its corner in the south and west, and nothing but
//! numbers of 16 bits in it, the highest byte first.

use std::path::Path;

use gdal::spatial_ref::SpatialRef;

use crate::error::{Error, Result};

use super::georeference::tags;
use super::picture::{Colours, Numbers, Picture, Rect, Source};
use super::tiff::{Field, Order, ReadAt, turn};
use super::units::{Attempt, Failure};

/// The pixels of a file, across and down. Its size alone says which it is.
const SIZES: [(usize, usize); 4] = [(1201, 1201), (3601, 3601), (1801, 3601), (7201, 7201)];
/// What stands for no data.
const MISSING: &str = "-32768";
const ROWS_AT_ONCE: usize = 512;

/// Whether the name ends as those of such files do.
pub(super) fn is_named_so(path: &Path) -> bool {
    (path.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("hgt"))
}

/// The south and west of the square, in degrees.
fn corner(path: &Path) -> Option<(f64, f64)> {
    let name = path.file_name()?.to_str()?.to_ascii_uppercase();
    let (name, _) = name.split_once('.')?;
    if name.len() != 7 || !name.is_ascii() {
        return None;
    }
    let degrees = |part: &str, below: u32| {
        let is_number = part.bytes().all(|byte| byte.is_ascii_digit());
        let number: u32 = part.parse().ok().filter(|_| is_number)?;
        (number <= below).then_some(f64::from(number))
    };
    let (south, west) = (degrees(&name[1..3], 90)?, degrees(&name[4..], 180)?);
    let south = match name.as_bytes()[0] {
        b'N' => south,
        b'S' => -south,
        _ => return None,
    };
    let west = match name.as_bytes()[3] {
        b'E' => west,
        b'W' => -west,
        _ => return None,
    };
    Some((south, west))
}

pub(super) struct Heights {
    size: (usize, usize),
}

pub(super) fn open(path: &Path, length: u64) -> Result<(Picture, Heights)> {
    let (south, west) = corner(path).ok_or_else(|| {
        Error::new(
            "a file of SRTM heights says only by its name where it lies, such as N45E006.hgt: this name does not",
        )
    })?;
    let size = (SIZES.into_iter())
        .find(|size| (size.0 * size.1 * 2) as u64 == length)
        .ok_or_else(|| Error::new("it has not the size of a file of SRTM heights"))?;
    // The outer pixels lie with their middles on the edges of the square.
    let (across, down) = (1.0 / (size.0 - 1) as f64, 1.0 / (size.1 - 1) as f64);
    let place = [
        west - across / 2.0,
        across,
        0.0,
        south + 1.0 + down / 2.0,
        0.0,
        -down,
    ];
    let system = SpatialRef::from_epsg(4326)?;
    let mut fields = tags(Some(&system), place).unwrap_or_default();
    fields.push(Field::nodata(MISSING, Order::Little));
    fields.push(Field::unit("m", Order::Little));
    let picture = Picture {
        size,
        bands: 1,
        numbers: Numbers::Int16,
        colours: Colours::Grey,
        opacity: None,
        levels: 0,
        place: Some(fields),
        compression: None,
        format: "SRTM heights",
    };
    Ok((picture, Heights { size }))
}

impl Heights {
    fn rows(&self, unit: usize) -> std::ops::Range<usize> {
        let first = unit * ROWS_AT_ONCE;
        first..(first + ROWS_AT_ONCE).min(self.size.1)
    }
}

impl Source for Heights {
    fn count(&self) -> usize {
        self.size.1.div_ceil(ROWS_AT_ONCE)
    }

    fn largest(&self) -> usize {
        self.size.0 * ROWS_AT_ONCE
    }

    fn units(&self, _: usize, wanted: Rect) -> Vec<(usize, Rect)> {
        let last = (wanted.bottom as usize).div_ceil(ROWS_AT_ONCE);
        (wanted.top as usize / ROWS_AT_ONCE..last.min(self.count()))
            .map(|unit| {
                let rows = self.rows(unit);
                let rect = Rect {
                    left: 0,
                    top: rows.start as u64,
                    right: self.size.0 as u64,
                    bottom: rows.end as u64,
                };
                (unit, rect)
            })
            .collect()
    }

    fn decode(&self, read: ReadAt<'_>, _: usize, unit: usize) -> Attempt<Vec<u8>> {
        let rows = self.rows(unit);
        let row = self.size.0 * 2;
        let mut heights =
            read((rows.start * row) as u64, rows.len() * row).map_err(|error| Failure {
                message: error.to_string(),
                is_lasting: false,
            })?;
        turn(&mut heights, 2);
        Ok(heights)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_says_where_the_square_lies() {
        for (name, expected) in [
            ("N45E006.hgt", Some((45.0, 6.0))),
            ("s01w071.SRTMGL1.HGT", Some((-1.0, -71.0))),
            ("N00E180.hgt", Some((0.0, 180.0))),
            ("N91E006.hgt", None),
            ("N45E181.hgt", None),
            ("N4+E006.hgt", None),
            ("X45E006.hgt", None),
            ("heights.hgt", None),
            ("N45E0066.hgt", None),
        ] {
            assert_eq!(corner(Path::new(name)), expected, "{name}");
        }
    }
}
