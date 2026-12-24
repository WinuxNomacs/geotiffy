//! A raster of values between the points of a layer, and the corners of its lines and polygons: on the Delaunay triangles over
//! them, or by the inverse of the distance to the nearest. Worked out in the coordinates of the result, scaled to metres where
//! they are degrees.

use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::thread;

use rstar::RTree;
use rstar::primitives::{GeomWithData, Rectangle};

use super::rows_of;
use super::triangulated::{Corners, mesh_of};
use crate::compute::join_all;
use crate::convert::{ConvertOptions, Outlook, check_pixel_size};
use crate::crs::{Conversion, Crs};
use crate::cut::{Polygon, Shape};
use crate::description::{BandDescription, Description};
use crate::error::{Error, Result};
use crate::features::{Entry, Features, Holds};
use crate::identify::number_text;
use crate::job::{OnProgress, report};
use crate::made_by::Recording;
use crate::numbers::Numbers;
use crate::pixels::{Blank, NewRaster};
use crate::raster::Window;
use crate::triangulation::MOST_POINTS;

/// The side of the parts of the raster that are worked out at once, each in a thread of its own.
const TILE: usize = 256;

/// The most points that a pixel takes its value from by distance.
pub const MOST_NEAREST: usize = 1000;

/// The mean radius of the earth, in metres, by which degrees become metres.
const EARTH_RADIUS: f64 = 6_371_008.8;

/// How far outside a triangle, as a share of it, a pixel still counts as inside: its middle may lie on an edge, which rounding
/// moves a little.
const ON_EDGE: f64 = 1e-10;

/// How the value of a pixel is found from the points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Interpolation {
    /// On the plane through the corners of the Delaunay triangle the middle of the pixel lies in, with the edges of lines and of
    /// polygons kept as edges of the triangles. Pixels outside all triangles have none.
    Triangles,
    /// The mean of the values of the `points` nearest, each weighted by 1 over its distance to the `power`. Only points
    /// `within` this distance count, when it is set, and a pixel without any has no value. A pixel on a point has its value.
    /// Distances are in the units of the coordinate system of the result, and in metres where those are degrees.
    Distance {
        power: f64,
        points: usize,
        within: Option<f64>,
    },
}

impl Interpolation {
    pub const POWER: f64 = 2.0;
    pub const POINTS: usize = 12;

    /// By distance, from the 12 nearest points, to the power 2.
    pub fn distance() -> Interpolation {
        Interpolation::Distance {
            power: Interpolation::POWER,
            points: Interpolation::POINTS,
            within: None,
        }
    }

    fn check(&self) -> Result<()> {
        if let Interpolation::Distance {
            power,
            points,
            within,
        } = *self
        {
            if !(power.is_finite() && power >= 0.0) {
                return Err(Error::new("the power must be a number of 0 or more"));
            }
            if !(1..=MOST_NEAREST).contains(&points) {
                return Err(Error::new(format!(
                    "a pixel can take its value from 1 to {MOST_NEAREST} points"
                )));
            }
            if within.is_some_and(|within| !(within.is_finite() && within > 0.0)) {
                return Err(Error::new("the distance to points must be more than 0"));
            }
        }
        Ok(())
    }

    fn words(&self) -> String {
        match *self {
            Interpolation::Triangles => "on triangles".to_owned(),
            Interpolation::Distance {
                power,
                points,
                within,
            } => {
                let nearest = match points {
                    1 => "the nearest point".to_owned(),
                    _ => format!("the {points} nearest points"),
                };
                let mut words = format!(
                    "by distance, to the power {}, from {nearest}",
                    number_text(power)
                );
                if let Some(within) = within {
                    words += &format!(" within {}", number_text(within));
                }
                words
            }
        }
    }
}

/// Where the value of each corner comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum PointValues {
    /// Its height.
    Heights,
    /// A column of numbers, counted from 0.
    Column(usize),
}

/// What [`Features::interpolate`] is to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Interpolating {
    pub by: Interpolation,
    pub values: PointValues,
    /// The pixels: those of `like`, or in `crs` (that of the layer without it) with sides of `pixel_size`, over the points or
    /// over `cut`. Pixels outside the polygons of a cut have no value, and so have those outside its area on the pixels of
    /// another file. `compression`, `layout`, `overwrite`, `made_from` and `record` are as for converting; the rest is not used.
    pub options: ConvertOptions,
}

/// What [`Features::interpolate`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct Interpolated {
    /// The places with a value that the pixels have their values from.
    pub points: usize,
    /// Corners at the place of another, which became one with it.
    pub merged: usize,
    /// Places without a value, which were left out.
    pub without_value: usize,
    /// Corners that the coordinate system of the result cannot hold, which were left out.
    pub outside: usize,
    pub width: usize,
    pub height: usize,
}

/// The pixels of the result.
struct Pixels {
    crs: Option<Crs>,
    transform: [f64; 6],
    size: (usize, usize),
    /// Pixels whose middle lies outside all of these have no value.
    inside: Option<Vec<Polygon>>,
}

/// The points with a value, in the coordinates that the pixels are worked out in, and what was left out.
struct Placed {
    corners: Corners,
    /// The column the values are from, and its name.
    column: Option<(usize, String)>,
    pixels: Pixels,
    /// What the coordinates of the result were multiplied by: metres for degrees across and up.
    scale: (f64, f64),
    without_value: usize,
    outside: usize,
}

/// What the value of a pixel comes from.
enum Surface {
    Triangles {
        places: Vec<(f64, f64)>,
        values: Vec<f64>,
        triangles: Vec<[u32; 3]>,
        found: RTree<GeomWithData<Rectangle<[f64; 2]>, u32>>,
    },
    Distance {
        found: RTree<GeomWithData<[f64; 2], f64>>,
        power: f64,
        points: usize,
        /// The square of the farthest distance that counts.
        within: f64,
    },
}

impl Features {
    /// A raster of one band of 32-bit fractions, with the values of the corners of the features of `among`, or of all, in
    /// between them, as `how` says. Corners at one place are one point, with the mean of their values, and those without a
    /// value are left out. The pixels lie as for converting; without the pixels of another file, they cover the bounds of
    /// the points, or the cut, rounded out to whole pixels. Pixels without a value hold NaN.
    pub fn interpolate(
        &self,
        how: &Interpolating,
        among: Option<&[usize]>,
        result: &Path,
        on_progress: OnProgress,
    ) -> Result<Interpolated> {
        let Placed {
            mut corners,
            column,
            pixels,
            scale,
            without_value,
            outside,
        } = self.placed(how, among)?;
        let options = &how.options;
        let points = corners.places.len();

        let mut preparing = |done: f64| on_progress(done * 0.3);
        let surface = match how.by {
            Interpolation::Triangles => {
                let lines = corners.cut_lines();
                let mesh = mesh_of(corners.places.clone(), &lines, &mut preparing)?;
                let triangles: Vec<[u32; 3]> = mesh.triangles().collect();
                let place = |point: u32| corners.places[point as usize];
                let found = RTree::bulk_load(
                    (triangles.iter().enumerate())
                        .map(|(number, &[a, b, c])| {
                            let (a, b, c) = (place(a), place(b), place(c));
                            let low = [a.0.min(b.0).min(c.0), a.1.min(b.1).min(c.1)];
                            let high = [a.0.max(b.0).max(c.0), a.1.max(b.1).max(c.1)];
                            GeomWithData::new(Rectangle::from_corners(low, high), number as u32)
                        })
                        .collect(),
                );
                Surface::Triangles {
                    places: corners.places,
                    values: corners.values,
                    triangles,
                    found,
                }
            }
            Interpolation::Distance {
                power,
                points,
                within,
            } => Surface::Distance {
                found: RTree::bulk_load(
                    (corners.places.iter().zip(&corners.values))
                        .map(|(&(x, y), &value)| GeomWithData::new([x, y], value))
                        .collect(),
                ),
                power,
                points,
                within: within.map_or(f64::INFINITY, |within| within * within),
            },
        };
        report(&mut preparing, 1, 1)?;

        let name = (column.as_ref()).map_or_else(|| "height".to_owned(), |(_, name)| name.clone());
        let mut sources: Vec<&Path> = vec![self.info().path.as_path()];
        sources.extend(options.made_from.iter().map(PathBuf::as_path));
        let (width, height) = pixels.size;
        let mut new = NewRaster::create(
            result,
            Blank {
                width,
                height,
                numbers: Numbers::Float32,
                position: Some(pixels.transform),
                about: Description {
                    crs: pixels.crs.clone(),
                    nodata: Some(f64::NAN),
                    bands: vec![BandDescription {
                        name: name.clone(),
                        ..BandDescription::default()
                    }],
                    metadata: Vec::new(),
                },
                has_opacity: false,
                compression: options.compression,
                layout: options.layout,
                overwrite: options.overwrite,
            },
            &sources,
        )?;
        if options.record {
            let values = match column {
                None => "heights".to_owned(),
                Some(_) => format!("the column {name}"),
            };
            let recording = (options.made_from.iter())
                .fold(
                    Recording::new("interpolate").reading_file(&self.info().path),
                    |recording, file| recording.reading_file(file),
                )
                .with("Interpolation", how.by.words())
                .with("Values", values)
                .with_all(options.settings());
            new.record(recording);
        }

        let tiles: Vec<Window> = (0..height)
            .step_by(TILE)
            .flat_map(|y| {
                (0..width).step_by(TILE).map(move |x| Window {
                    x,
                    y,
                    width: TILE.min(width - x),
                    height: TILE.min(height - y),
                })
            })
            .collect();
        let threads = thread::available_parallelism().map_or(1, NonZero::get);
        let (surface, pixels) = (&surface, &pixels);
        let mut filling = |done: f64| on_progress(0.3 + done * 0.4);
        for (round, now) in tiles.chunks(threads).enumerate() {
            let filled = thread::scope(|scope| {
                let threads = (now.iter())
                    .map(|&tile| scope.spawn(move || fill(surface, pixels, tile, scale)))
                    .collect();
                join_all(threads)
            });
            for (tile, values) in now.iter().zip(filled) {
                let bytes: Vec<u8> = values.iter().flat_map(|it| it.to_ne_bytes()).collect();
                new.write(1, *tile, &bytes)?;
            }
            report(&mut filling, round * threads + now.len(), tiles.len())?;
        }
        new.finish(&mut |done| on_progress(0.7 + done * 0.3))?;
        Ok(Interpolated {
            points,
            merged: corners.merged,
            without_value,
            outside,
            width,
            height,
        })
    }

    /// The size of the raster that [`Features::interpolate`] would make, found without making it.
    pub fn interpolation_outlook(
        &self,
        how: &Interpolating,
        among: Option<&[usize]>,
    ) -> Result<Outlook> {
        let pixels = self.placed(how, among)?.pixels;
        let (width, height) = pixels.size;
        Ok(Outlook {
            width,
            height,
            bands: 1,
            pixel_width: pixels.transform[1],
            pixel_height: -pixels.transform[5],
            bytes: width as u64 * height as u64 * 4,
            resampling: None,
            accuracy: None,
        })
    }

    /// The points of `among`, or of all, on the pixels of the result.
    fn placed(&self, how: &Interpolating, among: Option<&[usize]>) -> Result<Placed> {
        how.by.check()?;
        let options = &how.options;
        options.check_like()?;
        check_pixel_size(options.pixel_size)?;
        let rows = rows_of(self, among)?;
        let column = match how.values {
            PointValues::Heights => None,
            PointValues::Column(column) => Some(self.number_column(column)?),
        };
        let value = |row: usize, height: f64| match column {
            None => height,
            Some((column, _)) => match self.entry(row, column) {
                Some(Entry::Whole(whole)) => whole as f64,
                Some(Entry::Number(number)) => number,
                _ => f64::NAN,
            },
        };
        let corners = Corners::of(self, &rows, |row, corner| value(row, corner.height));
        if corners.places.len() > MOST_POINTS {
            return Err(Error::new(format!(
                "there are more than {MOST_POINTS} points, which are too many to work from"
            )));
        }

        let crs = match &options.like {
            Some(like) => like.crs.clone(),
            None => options.crs.clone().or_else(|| self.info().crs.clone()),
        };
        let conversion = match (&self.info().crs, &crs) {
            (Some(own), Some(wanted)) => Conversion::between(own, wanted)?,
            (None, Some(_)) => {
                return Err(Error::new(
                    "the layer does not say where it lies, so its points cannot be put on pixels in a coordinate system",
                ));
            }
            _ => None,
        };
        let mut moved = corners.places.clone();
        if let Some(conversion) = &conversion {
            conversion.convert(&mut moved);
        }
        let is_placed = |at: usize| moved[at].0.is_finite() && moved[at].1.is_finite();
        let outside = (0..moved.len()).filter(|&at| !is_placed(at)).count();
        let without_value = (0..moved.len())
            .filter(|&at| is_placed(at) && corners.values[at].is_nan())
            .count();
        let keep: Vec<bool> = (0..moved.len())
            .map(|at| is_placed(at) && !corners.values[at].is_nan())
            .collect();
        let kept = (moved.iter().zip(&keep)).filter(|(_, keep)| **keep);
        let pixels = Pixels::of(options, crs, kept.map(|(place, _)| *place))?;

        // Degrees across and up become metres at the middle of the pixels.
        let scale = match pixels.crs.as_ref().is_some_and(Crs::is_geographic) {
            true => {
                let [_, _, _, north, _, up] = pixels.transform;
                let middle = (north + up * pixels.size.1 as f64 / 2.0).to_radians();
                let metres = EARTH_RADIUS.to_radians();
                (metres * middle.cos(), metres)
            }
            false => (1.0, 1.0),
        };
        let scaled: Vec<(f64, f64)> = (moved.iter())
            .map(|&(x, y)| (x * scale.0, y * scale.1))
            .collect();
        let corners = corners.rebuilt(&scaled, |at| keep[at]);
        if corners.places.is_empty() {
            return Err(Error::new("no corner of the features has a value"));
        }
        Ok(Placed {
            corners,
            column,
            pixels,
            scale,
            without_value,
            outside,
        })
    }

    /// A column that holds numbers, and its name.
    fn number_column(&self, column: usize) -> Result<(usize, String)> {
        let columns = &self.info().columns;
        match columns.get(column) {
            Some(about) if about.holds == Holds::Text => Err(Error::new(format!(
                "the column {} does not hold numbers",
                about.name
            ))),
            Some(about) => Ok((column, about.name.clone())),
            None => Err(Error::new(format!(
                "there is no column {column}: the layer has {}",
                columns.len()
            ))),
        }
    }
}

impl Pixels {
    /// Those the options give, around the places of the points in the coordinate system of the result, `crs`.
    fn of(
        options: &ConvertOptions,
        crs: Option<Crs>,
        places: impl Iterator<Item = (f64, f64)>,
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
}

/// The values of the pixels of a part of the raster, row by row.
fn fill(surface: &Surface, pixels: &Pixels, tile: Window, scale: (f64, f64)) -> Vec<f32> {
    let [west, across, _, north, _, up] = pixels.transform;
    let mut values = Vec::with_capacity(tile.width * tile.height);
    for row in tile.y..tile.y + tile.height {
        let y = north + (row as f64 + 0.5) * up;
        let crossings = pixels.inside.as_ref().map(|inside| crossings(inside, y));
        for column in tile.x..tile.x + tile.width {
            let x = west + (column as f64 + 0.5) * across;
            let is_inside = crossings.as_ref().is_none_or(|crossings| {
                (crossings.iter()).any(|it| it.partition_point(|&at| at < x) % 2 == 1)
            });
            let value = match is_inside {
                true => surface.value_at((x * scale.0, y * scale.1)),
                false => f64::NAN,
            };
            values.push(value as f32);
        }
    }
    values
}

/// For each polygon, from west to east, where its outlines cross the line across at `y`. A place lies in a polygon when an odd
/// number of them are west of it.
fn crossings(polygons: &[Polygon], y: f64) -> Vec<Vec<f64>> {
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

impl Surface {
    fn value_at(&self, (x, y): (f64, f64)) -> f64 {
        match self {
            Surface::Triangles {
                places,
                values,
                triangles,
                found,
            } => {
                // Where a pixel lies on an edge, the triangle numbered first gives its value, whatever part it is worked in.
                let mut best: Option<(u32, f64)> = None;
                for candidate in found.locate_all_at_point([x, y]) {
                    let number = candidate.data;
                    if best.is_some_and(|(first, _)| first < number) {
                        continue;
                    }
                    let corners = triangles[number as usize];
                    let [a, b, c] = corners.map(|corner| places[corner as usize]);
                    if let Some([at_a, at_b, at_c]) = shares((x, y), a, b, c) {
                        let [va, vb, vc] = corners.map(|corner| values[corner as usize]);
                        best = Some((number, at_a * va + at_b * vb + at_c * vc));
                    }
                }
                best.map_or(f64::NAN, |(_, value)| value)
            }
            Surface::Distance {
                found,
                power,
                points,
                within,
            } => {
                let (mut sum, mut weights) = (0.0, 0.0);
                let mut nearest = None;
                let near = found.nearest_neighbor_iter_with_distance_2([x, y]);
                for (point, squared) in near.take(*points) {
                    if squared > *within {
                        break;
                    }
                    if squared == 0.0 {
                        return point.data;
                    }
                    // Weighed against the nearest, so that a high power neither overflows nor rounds all to 0.
                    let nearest = *nearest.get_or_insert(squared);
                    let weight = (nearest / squared).powf(power / 2.0);
                    sum += weight * point.data;
                    weights += weight;
                }
                match weights > 0.0 {
                    true => sum / weights,
                    false => f64::NAN,
                }
            }
        }
    }
}

/// How much of the value of each corner a place inside the triangle has, its barycentric coordinates. `None` outside it.
fn shares(place: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> Option<[f64; 3]> {
    let (to_b, to_c, to_place) = (
        (b.0 - a.0, b.1 - a.1),
        (c.0 - a.0, c.1 - a.1),
        (place.0 - a.0, place.1 - a.1),
    );
    let whole = to_b.0 * to_c.1 - to_c.0 * to_b.1;
    if whole == 0.0 {
        return None;
    }
    let at_b = (to_place.0 * to_c.1 - to_c.0 * to_place.1) / whole;
    let at_c = (to_b.0 * to_place.1 - to_place.0 * to_b.1) / whole;
    let at_a = 1.0 - at_b - at_c;
    (at_a >= -ON_EDGE && at_b >= -ON_EDGE && at_c >= -ON_EDGE).then_some([at_a, at_b, at_c])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_on_a_corner_or_an_edge_has_the_shares_of_its_ends_and_one_outside_has_none() {
        let (a, b, c) = ((0.0, 0.0), (4.0, 0.0), (0.0, 4.0));
        assert_eq!(shares(a, a, b, c), Some([1.0, 0.0, 0.0]));
        assert_eq!(shares((2.0, 0.0), a, b, c), Some([0.5, 0.5, 0.0]));
        assert_eq!(shares((1.0, 1.0), a, b, c), Some([0.5, 0.25, 0.25]));
        assert_eq!(shares((3.0, 3.0), a, b, c), None);
        assert_eq!(shares((-0.001, 1.0), a, b, c), None);
    }

    #[test]
    fn places_along_an_edge_lie_in_the_triangle_though_rounding_moves_them_off_it() {
        let (a, b, c) = ((0.1, 0.7), (0.9, 0.3), (0.3, 0.05));
        let along = (0..=1000).map(|step| {
            let t = f64::from(step) / 1000.0;
            (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
        });
        let missed: Vec<(f64, f64)> = along.filter(|&it| shares(it, a, b, c).is_none()).collect();
        assert!(missed.is_empty(), "{missed:?}");
    }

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
