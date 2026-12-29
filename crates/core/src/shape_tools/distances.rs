//! How far the middle of each pixel lies from the nearest feature: exactly, to its edges and points, and 0 inside polygons.
//! Distances are in the units of the coordinate system of the result, and in metres where those are degrees, each row by the
//! length of a degree across at its own latitude.

use std::path::Path;

use rstar::RTree;
use rstar::primitives::Line;

use super::on_pixels::{Pixels, conversion_to, crs_of};
use super::rows_of;
use crate::convert::{ConvertOptions, Outlook, check_pixel_size};
use crate::crs::Crs;
use crate::cut::{Fill, Polygon};
use crate::distance::{EARTH_RADIUS, Lengths, MadeDistance, is_within};
use crate::error::{Error, Result};
use crate::features::{Features, ShapeKind};
use crate::identify::number_text;
use crate::job::OnProgress;
use crate::numbers::Numbers;
use crate::raster::Window;

/// What [`Features::distance`] is to make.
#[derive(Debug, Clone, PartialEq)]
pub struct DistanceToFeatures {
    /// Pixels farther than this from all the features have none. Without pixels of another file, the grid reaches this far
    /// around the features.
    pub within: Option<f64>,
    /// The pixels, as for [`super::Interpolating`].
    pub options: ConvertOptions,
}

/// The features on the pixels, in columns and rows.
struct Prepared {
    pixels: Pixels,
    edges: RTree<Line<[f64; 2]>>,
    points: RTree<[f64; 2]>,
    polygons: Option<Fill>,
    found: u64,
}

impl Features {
    /// A raster of one band of 32-bit fractions: how far the middle of each pixel lies from the nearest of the features of
    /// `among`, or of all. 0 inside polygons; NaN farther than `how.within`, and outside a cut of polygons.
    pub fn distance(
        &self,
        how: &DistanceToFeatures,
        among: Option<&[usize]>,
        result: &Path,
        on_progress: OnProgress,
    ) -> Result<MadeDistance> {
        let prepared = self.distance_prepared(how, among)?;
        let pixels = &prepared.pixels;
        let mut said = Vec::new();
        if let Some(within) = how.within {
            said.push(("Within", number_text(within)));
        }
        let new = pixels.new_raster(
            self,
            &how.options,
            Numbers::Float32,
            Some(f64::NAN),
            "distance",
            result,
            "distance",
            said,
        )?;
        let lengths = Lengths::of(pixels.crs.as_ref(), pixels.transform);
        let work = |tile: Window| {
            let values = fill(&prepared, &lengths, how.within, tile);
            values.iter().flat_map(|it| it.to_ne_bytes()).collect()
        };
        pixels.write_all(new, work, 0.1, on_progress)?;
        Ok(MadeDistance {
            found: prepared.found,
            width: pixels.size.0,
            height: pixels.size.1,
        })
    }

    /// The size of the raster that [`Features::distance`] would make, found without making it.
    pub fn distance_outlook(
        &self,
        how: &DistanceToFeatures,
        among: Option<&[usize]>,
    ) -> Result<Outlook> {
        Ok(self
            .distance_prepared(how, among)?
            .pixels
            .outlook(Numbers::Float32))
    }

    fn distance_prepared(
        &self,
        how: &DistanceToFeatures,
        among: Option<&[usize]>,
    ) -> Result<Prepared> {
        if how.within.is_some_and(|it| !(it.is_finite() && it > 0.0)) {
            return Err(Error::new("the distance within must be more than 0"));
        }
        let options = &how.options;
        options.check_like()?;
        check_pixel_size(options.pixel_size)?;
        let rows = rows_of(self, among)?;
        if rows.is_empty() {
            return Err(Error::new("there are no features to measure from"));
        }
        let crs = crs_of(self, options);
        let conversion = conversion_to(self, crs.as_ref())?;
        // The rings of each shape, in the coordinates of the result.
        let mut placed: Vec<(ShapeKind, Polygon)> = Vec::new();
        let mut found = 0;
        for &row in &rows {
            let mut shapes = Vec::new();
            let mut is_placed = true;
            for (kind, rings) in self.shapes_of(row) {
                let mut moved = Vec::with_capacity(rings.len());
                for (first, end) in rings {
                    let mut ring = self.corners[first..end].to_vec();
                    if let Some(conversion) = &conversion {
                        conversion.convert(&mut ring);
                    }
                    is_placed &= ring.iter().all(|it| it.0.is_finite() && it.1.is_finite());
                    moved.push(ring);
                }
                shapes.push((kind, moved));
            }
            if is_placed && !shapes.is_empty() {
                placed.extend(shapes);
                found += 1;
            }
        }
        if found == 0 {
            return Err(Error::new(
                "no feature has a place on the pixels to measure from",
            ));
        }
        let places = || {
            placed
                .iter()
                .flat_map(|(_, rings)| rings.iter().flatten().copied())
        };
        let margin = match how.within {
            None => (0.0, 0.0),
            Some(within) if crs.as_ref().is_some_and(Crs::is_geographic) => {
                let (south, north) = places()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), it| {
                        (low.min(it.1), high.max(it.1))
                    });
                let metres = EARTH_RADIUS.to_radians();
                let widest = south.abs().max(north.abs()).min(89.0).to_radians();
                (within / (metres * widest.cos()), within / metres)
            }
            Some(within) => (within, within),
        };
        let pixels = Pixels::of(options, crs, places(), margin)?;
        let on_pixels = |place: (f64, f64)| {
            let (column, row) = pixels.to_pixel(place);
            [column, row]
        };
        let (mut edges, mut points, mut polygons) = (Vec::new(), Vec::new(), Vec::<Polygon>::new());
        for (kind, rings) in &placed {
            for ring in rings {
                let corners: Vec<[f64; 2]> = ring.iter().map(|&it| on_pixels(it)).collect();
                match (kind, corners.len()) {
                    (ShapeKind::Points, _) | (_, 1) => points.extend(corners),
                    _ => {
                        edges.extend(corners.windows(2).map(|it| Line::new(it[0], it[1])));
                        if *kind == ShapeKind::Polygon && corners.first() != corners.last() {
                            edges.push(Line::new(corners[corners.len() - 1], corners[0]));
                        }
                    }
                }
            }
            if *kind == ShapeKind::Polygon {
                polygons.push(rings.clone());
            }
        }
        let polygons =
            (!polygons.is_empty()).then(|| Fill::new(&polygons, |it| pixels.to_pixel(it)));
        Ok(Prepared {
            pixels,
            edges: RTree::bulk_load(edges),
            points: RTree::bulk_load(points),
            polygons,
            found,
        })
    }
}

/// The distances of the pixels of a part of the raster, row by row.
fn fill(prepared: &Prepared, lengths: &Lengths, within: Option<f64>, tile: Window) -> Vec<f32> {
    let pixels = &prepared.pixels;
    let inside = pixels.inside_of(tile);
    let in_polygons = prepared.polygons.as_ref().map(|it| it.inside(tile));
    let farthest = within.unwrap_or(f64::INFINITY);
    let is_far = |distance: f64, best: f64| distance >= best || !is_within(distance, farthest);
    let mut values = Vec::with_capacity(tile.width * tile.height);
    for row in tile.y..tile.y + tile.height {
        let (across, up) = lengths.of_row(row);
        // A step of a pixel is at least this long, so no feature farther in pixels than the best distance over it is nearer.
        let shortest = across.min(up);
        let measured = |from: [f64; 2], to: [f64; 2], middle: [f64; 2]| {
            let scaled = |at: [f64; 2]| [(at[0] - middle[0]) * across, (at[1] - middle[1]) * up];
            to_edge(scaled(from), scaled(to))
        };
        for column in tile.x..tile.x + tile.width {
            let at = values.len();
            if inside.as_ref().is_some_and(|it| !it[at]) {
                values.push(f32::NAN);
                continue;
            }
            if in_polygons.as_ref().is_some_and(|it| it[at]) {
                values.push(0.0);
                continue;
            }
            let middle = [column as f64 + 0.5, row as f64 + 0.5];
            let mut best = f64::INFINITY;
            for (edge, squared) in prepared.edges.nearest_neighbor_iter_with_distance_2(middle) {
                if is_far(squared.sqrt() * shortest, best) {
                    break;
                }
                best = best.min(measured(edge.from, edge.to, middle));
            }
            for (point, squared) in prepared
                .points
                .nearest_neighbor_iter_with_distance_2(middle)
            {
                if is_far(squared.sqrt() * shortest, best) {
                    break;
                }
                best = best.min(measured(*point, *point, middle));
            }
            values.push(match best.is_finite() && is_within(best, farthest) {
                true => best as f32,
                false => f32::NAN,
            });
        }
    }
    values
}

/// How far (0, 0) lies from the edge from one place to the other.
fn to_edge(from: [f64; 2], to: [f64; 2]) -> f64 {
    let along = [to[0] - from[0], to[1] - from[1]];
    let length = along[0] * along[0] + along[1] * along[1];
    let share = match length > 0.0 {
        true => (-(from[0] * along[0] + from[1] * along[1]) / length).clamp(0.0, 1.0),
        false => 0.0,
    };
    (from[0] + share * along[0]).hypot(from[1] + share * along[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_to_an_edge_is_to_its_nearest_point_or_end() {
        assert_eq!(to_edge([-3.0, 4.0], [3.0, 4.0]), 4.0);
        assert_eq!(to_edge([3.0, 4.0], [9.0, 4.0]), 5.0);
        assert_eq!(to_edge([3.0, 4.0], [3.0, 4.0]), 5.0);
        assert!((to_edge([-1.0, 1.0], [1.0, -1.0])).abs() < 1e-15);
    }
}
