//! Rasters of how dense features are: a heatmap of points, by the quartic kernel of Silverman (1986), as QGIS and ArcGIS
//! make them, and the length of lines within a circle around each pixel, as ArcGIS's line density. Both per square kilometre,
//! whatever the unit of the grid, so that a heatmap adds up over its area to the number of points, or the sum of their weights.

use std::f64::consts::PI;
use std::path::Path;

use rstar::primitives::{GeomWithData, Line};
use rstar::{AABB, RTree};

use super::on_pixels::{EARTH_RADIUS, Pixels, conversion_to, crs_of};
use super::rows_of;
use crate::convert::{ConvertOptions, Outlook, check_pixel_size};
use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::features::{Entry, Features, ShapeKind};
use crate::identify::number_text;
use crate::job::OnProgress;
use crate::numbers::Numbers;
use crate::raster::Window;

/// What [`Features::heatmap`] and [`Features::line_density`] are to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Density {
    /// How far from a pixel a point or a line counts: in the units of the coordinate system of the result, and in metres
    /// where those are degrees.
    pub radius: f64,
    /// A column of numbers that each point, or the length of each line, is multiplied by, counted from 0. Without one, 1.
    pub weight: Option<usize>,
    /// The pixels, as for [`super::Interpolating`]: those of `like`, or with sides of `pixel_size` over the features widened by
    /// the radius, or over `cut`.
    pub options: ConvertOptions,
}

/// What [`Features::heatmap`] or [`Features::line_density`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeDensity {
    /// The points, or the lines, that count.
    pub used: usize,
    /// Features without a weight, which were left out.
    pub without_value: usize,
    /// Features with a corner that the coordinate system of the result cannot hold, which were left out.
    pub outside: usize,
    pub width: usize,
    pub height: usize,
}

/// The points of a feature, or the corners of one of its lines.
type Part = Vec<(f64, f64)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    Points,
    Lines,
}

/// Everything known before the pixels are worked out, in the coordinates of the result scaled to metres where they are degrees.
struct Prepared {
    pixels: Pixels,
    scale: (f64, f64),
    /// The radius in those coordinates.
    radius: f64,
    /// What a value in those units becomes per square kilometre.
    per_square_kilometre: f64,
    points: RTree<GeomWithData<[f64; 2], f64>>,
    lines: RTree<GeomWithData<Line<[f64; 2]>, f64>>,
    used: usize,
    without_value: usize,
    outside: usize,
    name: String,
}

impl Features {
    /// A raster of one band of 32-bit fractions: how many of the points of the features of `among`, or of all, lie around each
    /// pixel per square kilometre, each counting less the farther it is, down to nothing at the radius (the quartic kernel).
    /// Layers of lines or polygons are refused. Pixels outside a cut of polygons hold NaN.
    pub fn heatmap(
        &self,
        how: &Density,
        among: Option<&[usize]>,
        result: &Path,
        on_progress: OnProgress,
    ) -> Result<MadeDensity> {
        self.density(Of::Points, how, among, result, on_progress)
    }

    /// A raster of one band of 32-bit fractions: the length of the lines of the features of `among`, or of all, within the
    /// radius of each pixel, in kilometres per square kilometre of the circle. Points and polygons are refused.
    pub fn line_density(
        &self,
        how: &Density,
        among: Option<&[usize]>,
        result: &Path,
        on_progress: OnProgress,
    ) -> Result<MadeDensity> {
        self.density(Of::Lines, how, among, result, on_progress)
    }

    /// The size of the raster that [`Features::heatmap`] would make, found without making it.
    pub fn heatmap_outlook(&self, how: &Density, among: Option<&[usize]>) -> Result<Outlook> {
        Ok(self
            .density_prepared(Of::Points, how, among)?
            .pixels
            .outlook(Numbers::Float32))
    }

    /// The size of the raster that [`Features::line_density`] would make, found without making it.
    pub fn line_density_outlook(&self, how: &Density, among: Option<&[usize]>) -> Result<Outlook> {
        Ok(self
            .density_prepared(Of::Lines, how, among)?
            .pixels
            .outlook(Numbers::Float32))
    }

    /// A radius for a heatmap of the points of `among`, or of all: Silverman's rule of thumb as ArcGIS adapts it to two
    /// dimensions, 0.9 min(SD, sqrt(1 / ln 2) Dm) n^-0.2, where SD is the standard distance of the points from their mean
    /// centre, Dm the median of those distances and n the number of points, or the sum of the weights (from training
    /// knowledge of ArcGIS's "How Kernel Density works", whose formula is a picture). In the units of the layer, and in metres
    /// where those are degrees. `None` without two points apart, or a sum of weights of more than 0.
    pub fn suggested_radius(
        &self,
        weight: Option<usize>,
        among: Option<&[usize]>,
    ) -> Result<Option<f64>> {
        let rows = rows_of(self, among)?;
        let weight = match weight {
            Some(column) => Some(self.number_column(column)?.0),
            None => None,
        };
        let mut points = Vec::new();
        for &row in &rows {
            let Some(weight) = self.weight_of(row, weight) else {
                continue;
            };
            for (kind, rings) in self.shapes_of(row) {
                if kind == ShapeKind::Points {
                    let corners = rings.iter().flat_map(|&(first, end)| first..end);
                    points.extend(corners.map(|corner| (self.corners[corner], weight)));
                }
            }
        }
        let geographic = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        Ok(silverman(&mut points, geographic))
    }

    fn density(
        &self,
        of: Of,
        how: &Density,
        among: Option<&[usize]>,
        result: &Path,
        on_progress: OnProgress,
    ) -> Result<MadeDensity> {
        let prepared = self.density_prepared(of, how, among)?;
        let (tool, band) = match of {
            Of::Points => ("heatmap", "points per square kilometre"),
            Of::Lines => ("line-density", "kilometres per square kilometre"),
        };
        let mut said = vec![("Radius", number_text(how.radius))];
        if how.weight.is_some() {
            said.push(("Weight", format!("the column {}", prepared.name)));
        }
        let pixels = &prepared.pixels;
        let new = pixels.new_raster(
            self,
            &how.options,
            Numbers::Float32,
            Some(f64::NAN),
            band,
            result,
            tool,
            said,
        )?;
        let work = |tile: Window| {
            let values = fill(&prepared, of, tile);
            values.iter().flat_map(|it| it.to_ne_bytes()).collect()
        };
        pixels.write_all(new, work, 0.1, on_progress)?;
        Ok(MadeDensity {
            used: prepared.used,
            without_value: prepared.without_value,
            outside: prepared.outside,
            width: pixels.size.0,
            height: pixels.size.1,
        })
    }

    /// The weight of a feature from the column, or 1 without one. `None` when it has none.
    fn weight_of(&self, row: usize, column: Option<usize>) -> Option<f64> {
        match column {
            None => Some(1.0),
            Some(column) => match self.entry(row, column) {
                Some(Entry::Whole(whole)) => Some(whole as f64),
                Some(Entry::Number(number)) if number.is_finite() => Some(number),
                _ => None,
            },
        }
    }

    fn density_prepared(&self, of: Of, how: &Density, among: Option<&[usize]>) -> Result<Prepared> {
        if !(how.radius.is_finite() && how.radius > 0.0) {
            return Err(Error::new("the radius must be more than 0"));
        }
        let options = &how.options;
        options.check_like()?;
        check_pixel_size(options.pixel_size)?;
        let rows = rows_of(self, among)?;
        if rows.is_empty() {
            return Err(Error::new("there are no features to work from"));
        }
        let (weight, name) = match how.weight {
            Some(column) => {
                let (column, name) = self.number_column(column)?;
                (Some(column), name)
            }
            None => (None, String::new()),
        };
        let crs = crs_of(self, options);
        let conversion = conversion_to(self, crs.as_ref())?;

        // The points, or the edges of the lines, of each feature in the coordinates of the result, with its weight.
        let mut placed: Vec<(Vec<Part>, f64)> = Vec::with_capacity(rows.len());
        let (mut without_value, mut outside) = (0, 0);
        for &row in &rows {
            let mut parts = Vec::new();
            for (kind, rings) in self.shapes_of(row) {
                let wanted = match of {
                    Of::Points => ShapeKind::Points,
                    Of::Lines => ShapeKind::Line,
                };
                if kind != wanted {
                    return Err(Error::new(match (of, kind) {
                        (Of::Points, ShapeKind::Line) => format!(
                            "feature {row} is a line: a heatmap is made of points, and line density takes lines"
                        ),
                        (Of::Points, _) => format!(
                            "feature {row} is a polygon: a heatmap is made of points, which centroids make of polygons"
                        ),
                        (_, ShapeKind::Points) => format!(
                            "feature {row} is a point, which has no length: a heatmap takes points"
                        ),
                        _ => format!(
                            "feature {row} is a polygon: line density takes lines, which polygons become as their outlines"
                        ),
                    }));
                }
                for (first, end) in rings {
                    parts.push(self.corners[first..end].to_vec());
                }
            }
            let Some(weight) = self.weight_of(row, weight) else {
                without_value += 1;
                continue;
            };
            if let Some(conversion) = &conversion {
                for part in &mut parts {
                    conversion.convert(part);
                }
            }
            let is_placed = (parts.iter().flatten()).all(|it| it.0.is_finite() && it.1.is_finite());
            match is_placed {
                true => placed.push((parts, weight)),
                false => outside += 1,
            }
        }
        if placed.is_empty() {
            return Err(Error::new(
                "no feature has a weight and a place on the pixels",
            ));
        }

        // The radius in the units of the result: degrees across and up where it is in metres.
        let places = || {
            placed
                .iter()
                .flat_map(|(parts, _)| parts.iter().flatten().copied())
        };
        let margin = match crs.as_ref().is_some_and(Crs::is_geographic) {
            true => {
                let (south, north) = places()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), it| {
                        (low.min(it.1), high.max(it.1))
                    });
                let metres = EARTH_RADIUS.to_radians();
                let widest = south.abs().max(north.abs()).min(89.0).to_radians();
                (how.radius / (metres * widest.cos()), how.radius / metres)
            }
            false => (how.radius, how.radius),
        };
        let pixels = Pixels::of(options, crs.clone(), places(), margin)?;
        let scale = pixels.scale();
        let metres_per_unit = match &crs {
            Some(crs) if !crs.is_geographic() => crs.reference()?.linear_units(),
            _ => 1.0,
        };
        let per_square_kilometre = match of {
            Of::Points => 1e6 / (metres_per_unit * metres_per_unit),
            Of::Lines => 1e3 / metres_per_unit,
        };
        let scaled = |(x, y): (f64, f64)| [x * scale.0, y * scale.1];
        let mut points = Vec::new();
        let mut lines = Vec::new();
        for (parts, weight) in &placed {
            for part in parts {
                match of {
                    Of::Points => points.extend(
                        part.iter()
                            .map(|&it| GeomWithData::new(scaled(it), *weight)),
                    ),
                    Of::Lines => lines.extend(part.windows(2).map(|edge| {
                        GeomWithData::new(Line::new(scaled(edge[0]), scaled(edge[1])), *weight)
                    })),
                }
            }
        }
        let used = match of {
            Of::Points => points.len(),
            Of::Lines => placed.len(),
        };
        Ok(Prepared {
            pixels,
            scale,
            radius: how.radius,
            per_square_kilometre,
            points: RTree::bulk_load(points),
            lines: RTree::bulk_load(lines),
            used,
            without_value,
            outside,
            name,
        })
    }
}

/// The values of the pixels of a part of the raster, row by row.
fn fill(prepared: &Prepared, of: Of, tile: Window) -> Vec<f32> {
    let Prepared {
        pixels,
        scale,
        radius,
        per_square_kilometre,
        points,
        lines,
        ..
    } = prepared;
    let inside = pixels.inside_of(tile);
    let squared = radius * radius;
    let mut values = Vec::with_capacity(tile.width * tile.height);
    for row in tile.y..tile.y + tile.height {
        for column in tile.x..tile.x + tile.width {
            let at = values.len();
            if inside.as_ref().is_some_and(|inside| !inside[at]) {
                values.push(f32::NAN);
                continue;
            }
            let (x, y) = pixels.middle(column, row);
            let middle = [x * scale.0, y * scale.1];
            let value = match of {
                Of::Points => {
                    let near = points.locate_within_distance(middle, squared);
                    let sum: f64 = near
                        .map(|point| {
                            let (dx, dy) =
                                (point.geom()[0] - middle[0], point.geom()[1] - middle[1]);
                            let share = 1.0 - (dx * dx + dy * dy) / squared;
                            point.data * share * share
                        })
                        .sum();
                    sum * 3.0 / (PI * squared)
                }
                Of::Lines => {
                    let around = AABB::from_corners(
                        [middle[0] - radius, middle[1] - radius],
                        [middle[0] + radius, middle[1] + radius],
                    );
                    let near = lines.locate_in_envelope_intersecting(around);
                    let sum: f64 = near
                        .map(|edge| edge.data * within(edge.geom(), middle, *radius))
                        .sum();
                    sum / (PI * squared)
                }
            };
            values.push((value * per_square_kilometre) as f32);
        }
    }
    values
}

/// The length of the part of an edge within the circle of this radius around `middle`.
fn within(edge: &Line<[f64; 2]>, middle: [f64; 2], radius: f64) -> f64 {
    let (from, to) = (edge.from, edge.to);
    let along = [to[0] - from[0], to[1] - from[1]];
    let off = [from[0] - middle[0], from[1] - middle[1]];
    // Where along the edge, from 0 at its start to 1 at its end, it crosses the circle: a t t + b t + c = 0.
    let a = along[0] * along[0] + along[1] * along[1];
    if a == 0.0 {
        return 0.0;
    }
    let b = 2.0 * (off[0] * along[0] + off[1] * along[1]);
    let c = off[0] * off[0] + off[1] * off[1] - radius * radius;
    let discriminant = b * b - 4.0 * a * c;
    if discriminant <= 0.0 {
        return 0.0;
    }
    let root = discriminant.sqrt();
    let enters = ((-b - root) / (2.0 * a)).max(0.0);
    let leaves = ((-b + root) / (2.0 * a)).min(1.0);
    (leaves - enters).max(0.0) * a.sqrt()
}

/// [`Features::suggested_radius`] for points with weights, in degrees when `geographic`.
fn silverman(points: &mut [((f64, f64), f64)], geographic: bool) -> Option<f64> {
    let total: f64 = points.iter().map(|(_, weight)| weight).sum();
    if points.len() < 2 || total.is_nan() || total <= 0.0 {
        return None;
    }
    let (sum_x, sum_y) = (points.iter()).fold((0.0, 0.0), |(x, y), ((px, py), weight)| {
        (x + px * weight, y + py * weight)
    });
    let centre = (sum_x / total, sum_y / total);
    let scale = match geographic {
        true => {
            let metres = EARTH_RADIUS.to_radians();
            (metres * centre.1.to_radians().cos(), metres)
        }
        false => (1.0, 1.0),
    };
    let mut distances: Vec<(f64, f64)> = (points.iter())
        .map(|((x, y), weight)| {
            let (dx, dy) = ((x - centre.0) * scale.0, (y - centre.1) * scale.1);
            ((dx * dx + dy * dy).sqrt(), *weight)
        })
        .collect();
    let standard = ((distances.iter())
        .map(|(distance, weight)| distance * distance * weight)
        .sum::<f64>()
        / total)
        .sqrt();
    // The median, the weights counting as so many points.
    distances.sort_by(|one, other| one.0.total_cmp(&other.0));
    let mut passed = 0.0;
    let median = (distances.iter())
        .find(|(_, weight)| {
            passed += weight;
            passed >= total / 2.0
        })
        .map_or(0.0, |(distance, _)| *distance);
    let radius = 0.9 * standard.min((1.0 / 2f64.ln()).sqrt() * median) * total.powf(-0.2);
    (radius > 0.0).then_some(radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_of_an_edge_within_a_circle_is_as_long_as_its_chord_or_less() {
        let edge = |from: [f64; 2], to: [f64; 2]| Line::new(from, to);
        // Through the middle, longer than the circle: its diameter.
        assert!((within(&edge([-5.0, 0.0], [5.0, 0.0]), [0.0, 0.0], 2.0) - 4.0).abs() < 1e-12);
        // A chord 1 from the middle: 2 sqrt(4 - 1).
        let chord = within(&edge([-5.0, 1.0], [5.0, 1.0]), [0.0, 0.0], 2.0);
        assert!((chord - 2.0 * 3f64.sqrt()).abs() < 1e-12);
        // Starting inside: from its start to the circle.
        assert!((within(&edge([0.5, 0.0], [5.0, 0.0]), [0.0, 0.0], 2.0) - 1.5).abs() < 1e-12);
        // Wholly inside, outside, and a point.
        assert!((within(&edge([-1.0, 0.0], [1.0, 0.0]), [0.0, 0.0], 2.0) - 2.0).abs() < 1e-12);
        assert_eq!(within(&edge([-5.0, 3.0], [5.0, 3.0]), [0.0, 0.0], 2.0), 0.0);
        assert_eq!(within(&edge([3.0, 0.0], [5.0, 0.0]), [0.0, 0.0], 2.0), 0.0);
        assert_eq!(within(&edge([1.0, 0.0], [1.0, 0.0]), [0.0, 0.0], 2.0), 0.0);
    }

    #[test]
    fn the_suggested_radius_follows_silvermans_rule_with_the_weights_counting_as_points() {
        // Four corners of a square around (0, 0): every distance is sqrt(2), which is less than sqrt(1 / ln 2) sqrt(2).
        let mut square = [
            ((-1.0, -1.0), 1.0),
            ((1.0, -1.0), 1.0),
            ((1.0, 1.0), 1.0),
            ((-1.0, 1.0), 1.0),
        ];
        let expected = 0.9 * 2f64.sqrt() * 4f64.powf(-0.2);
        assert!((silverman(&mut square, false).unwrap() - expected).abs() < 1e-12);
        // Twice the weight is as many points again: the same spread, n of 8.
        let mut heavy = square.map(|(place, _)| (place, 2.0));
        let expected = 0.9 * 2f64.sqrt() * 8f64.powf(-0.2);
        assert!((silverman(&mut heavy, false).unwrap() - expected).abs() < 1e-12);
        // Most points at the mean centre: the median distance is 0, and the rule gives none.
        let mut crowded = [
            ((0.0, 0.0), 1.0),
            ((0.0, 0.0), 1.0),
            ((0.0, 0.0), 1.0),
            ((10.0, 0.0), 1.0),
            ((-10.0, 0.0), 1.0),
        ];
        assert_eq!(silverman(&mut crowded, false), None);
        assert_eq!(silverman(&mut [((1.0, 1.0), 1.0)], false), None);
        // In degrees, a degree up is about 111 km.
        let mut north_south = [((0.0, -0.5), 1.0), ((0.0, 0.5), 1.0)];
        let metres = silverman(&mut north_south, true).unwrap();
        let expected = 0.9 * (EARTH_RADIUS.to_radians() / 2.0) * 2f64.powf(-0.2);
        assert!((metres - expected).abs() < 1e-6, "{metres} {expected}");
    }
}
