//! Overlay: the features of one layer cut by the polygons of another, as QGIS's clip, difference, intersection, symmetrical
//! difference and union do. Shapes are cut in the coordinates of the layer, in which its edges are straight.

use std::collections::HashMap;

use geo::bool_ops::FillRule;
use geo::{BooleanOps, BoundingRect, Intersects, LineString, MultiLineString, MultiPolygon, Point};

use super::pairing::{Other, polygons_of};
use super::{Parts, ShapesMade, each_row, finished, placed, polygon_shapes, rows_of};
use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::features::{
    FeatureCorner, Features, MadeFeature, PairedFeature, ShapeCorners, ShapeKind,
};
use crate::job::OnProgress;

/// How the polygons of the other layer cut the features of the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// The parts of the features inside the other's polygons, or on their outlines, with their own values.
    Clip,
    /// The parts of the features outside the other's polygons, with their own values.
    Difference,
    /// A feature for each place where a feature and a polygon of the other overlap, with the values of both.
    Intersection,
    /// Of two layers of polygons, what only one of them covers, with the values of the one that covers it.
    SymmetricalDifference,
    /// Of two layers of polygons, the intersection and both differences: what both cover with the values of both, and what
    /// one covers with its values.
    Union,
}

impl Features {
    /// The features of `among`, or all, cut by the polygons of `other` (those of `other_among`, or all), which is taken into
    /// the coordinate system of this layer first. A feature that gives no shape is counted as left out, and so is a polygon of
    /// the other's in a symmetrical difference or a union. The corners of lines and points that are kept keep their heights,
    /// and a corner where a line is cut gets the height between the ends of its edge; polygons that are cut have none.
    pub fn overlay(
        &self,
        how: Overlay,
        other: &Features,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        let both_polygons = matches!(how, Overlay::SymmetricalDifference | Overlay::Union);
        if both_polygons && (self.info().points > 0 || self.info().lines > 0) {
            return Err(Error::new(format!(
                "{} takes two layers of polygons, and the first has points or lines",
                match how {
                    Overlay::Union => "a union",
                    _ => "a symmetrical difference",
                }
            )));
        }
        if other.info().polygons == 0 {
            return Err(Error::new("the other layer has no polygons to cut with"));
        }
        let share = match both_polygons {
            true => 0.4,
            false => 0.8,
        };
        let others = Other::of(self, other, other_among, &mut |done| {
            on_progress(done * 0.2)
        })?;
        let mut on_first = |done: f64| on_progress(0.2 + done * share);
        match how {
            Overlay::Clip | Overlay::Difference => {
                let inside = how == Overlay::Clip;
                let made = each_row(
                    &rows,
                    &mut on_first,
                    || Ok(()),
                    |(), row| {
                        let placed = placed(self, row, in_degrees);
                        let near = polygons_near(&others, &placed);
                        let shapes = match (near.is_empty(), inside) {
                            (true, true) => Vec::new(),
                            (true, false) => self.shape_corners(row),
                            (false, _) => cut(&placed, &MultiPolygon(near).unioned(), inside),
                        };
                        Ok(MadeFeature { from: row, shapes })
                    },
                )?;
                finished(self, made, rows.len())
            }
            Overlay::Intersection | Overlay::SymmetricalDifference | Overlay::Union => {
                let pieces = each_row(
                    &rows,
                    &mut on_first,
                    || Ok(()),
                    |(), row| {
                        let shapes = placed(self, row, in_degrees);
                        let mut pieces = Vec::new();
                        if how != Overlay::SymmetricalDifference {
                            for place in places_near(&others, &shapes) {
                                let Some(polygons) = polygons_of(others.shape(place)) else {
                                    continue;
                                };
                                let shapes = cut(&shapes, polygons, true);
                                if !shapes.is_empty() {
                                    pieces.push(PairedFeature {
                                        first: Some(row),
                                        other: Some(others.row(place)),
                                        shapes,
                                    });
                                }
                            }
                        }
                        if how != Overlay::Intersection {
                            let near = polygons_near(&others, &shapes);
                            let outside = match near.is_empty() {
                                true => shapes,
                                false => cut(&shapes, &MultiPolygon(near).unioned(), false),
                            };
                            if !outside.is_empty() {
                                pieces.push(PairedFeature {
                                    first: Some(row),
                                    other: None,
                                    shapes: outside,
                                });
                            }
                        }
                        Ok(pieces)
                    },
                )?;
                let mut left_out = pieces.iter().filter(|pieces| pieces.is_empty()).count();
                let mut made: Vec<PairedFeature> = pieces.into_iter().flatten().collect();
                if both_polygons {
                    let firsts = Other::of(self, self, Some(&rows), &mut |_| {
                        std::ops::ControlFlow::Continue(())
                    })?;
                    let places: Vec<usize> = (0..others.len()).collect();
                    let theirs = each_row(
                        &places,
                        &mut |done| on_progress(0.6 + done * 0.4),
                        || Ok(()),
                        |(), place| {
                            let shapes = placed(&others.features, others.row(place), in_degrees);
                            let near = polygons_near(&firsts, &shapes);
                            let outside = match near.is_empty() {
                                true => shapes,
                                false => cut(&shapes, &MultiPolygon(near).unioned(), false),
                            };
                            Ok(PairedFeature {
                                first: None,
                                other: Some(others.row(place)),
                                shapes: outside,
                            })
                        },
                    )?;
                    left_out += theirs.iter().filter(|it| it.shapes.is_empty()).count();
                    made.extend(theirs.into_iter().filter(|it| !it.shapes.is_empty()));
                }
                Ok(ShapesMade {
                    features: self.paired(&others.features, made)?,
                    left_out,
                })
            }
        }
    }
}

trait Unioned {
    fn unioned(self) -> MultiPolygon;
}

impl Unioned for MultiPolygon {
    /// One polygon for each place they cover, where they overlap each other or not.
    fn unioned(self) -> MultiPolygon {
        match self.0.len() {
            0 | 1 => self,
            _ => geo::unary_union(&self.0),
        }
    }
}

/// The places of the other's features near the shapes, in their order.
fn places_near(others: &Other, shapes: &[ShapeCorners]) -> Vec<usize> {
    let bounds = (shapes.iter())
        .flat_map(|shape| shape.rings.iter().flatten())
        .map(|corner| Point::new(corner.x, corner.y))
        .collect::<geo::MultiPoint>()
        .bounding_rect();
    let mut places: Vec<usize> = match bounds {
        Some(bounds) => others.near(bounds).collect(),
        None => Vec::new(),
    };
    places.sort_unstable();
    places
}

/// The polygons of the other's features near the shapes.
fn polygons_near(others: &Other, shapes: &[ShapeCorners]) -> Vec<geo::Polygon> {
    (places_near(others, shapes).into_iter())
        .filter_map(|place| polygons_of(others.shape(place)))
        .flat_map(|polygons| polygons.0.iter().cloned())
        .collect()
}

/// The shapes with every longitude from -180 to 180. Those that go on past the 180th meridian, as shapes across it are held, are cut
/// there, and what lies beyond it comes in on the other side.
pub(super) fn in_the_world(shapes: Vec<ShapeCorners>) -> Vec<ShapeCorners> {
    let corners = || shapes.iter().flat_map(|shape| shape.rings.iter().flatten());
    let (mut west, mut east) = (f64::MAX, f64::MIN);
    let (mut south, mut north) = (f64::MAX, f64::MIN);
    for corner in corners() {
        (west, east) = (west.min(corner.x), east.max(corner.x));
        (south, north) = (south.min(corner.y), north.max(corner.y));
    }
    // What lies further out is no longitude.
    if (west >= -180.0 && east <= 180.0) || west < -540.0 || east > 540.0 {
        return shapes;
    }
    let (points, others): (Vec<ShapeCorners>, Vec<ShapeCorners>) =
        (shapes.into_iter()).partition(|shape| shape.kind == ShapeKind::Points);
    let mut made = Vec::new();
    for turn in [0.0, -360.0, 360.0] {
        let window = geo::Rect::new(
            geo::Coord {
                x: turn - 180.0,
                y: south - 1.0,
            },
            geo::Coord {
                x: turn + 180.0,
                y: north + 1.0,
            },
        );
        for mut shape in cut(&others, &MultiPolygon(vec![window.to_polygon()]), true) {
            for corner in shape.rings.iter_mut().flatten() {
                corner.x = (corner.x - turn).clamp(-180.0, 180.0);
            }
            made.push(shape);
        }
    }
    for mut shape in points {
        for corner in shape.rings.iter_mut().flatten() {
            if corner.x.abs() > 180.0 {
                corner.x = super::wrapped(corner.x);
            }
        }
        made.push(shape);
    }
    made
}

/// The parts of the shapes inside the polygons or on their outlines, or else outside them.
fn cut(shapes: &[ShapeCorners], polygons: &MultiPolygon, inside: bool) -> Vec<ShapeCorners> {
    let mut made = Vec::new();
    let mut points = Vec::new();
    for shape in shapes {
        match shape.kind {
            ShapeKind::Points => points.extend(
                (shape.rings.iter().flatten())
                    .filter(|corner| {
                        polygons.intersects(&Point::new(corner.x + 0.0, corner.y + 0.0)) == inside
                    })
                    .map(|corner| vec![*corner]),
            ),
            ShapeKind::Line => {
                for line in &shape.rings {
                    let flat = LineString::new(
                        line.iter()
                            .map(|it| geo::Coord {
                                x: it.x + 0.0,
                                y: it.y + 0.0,
                            })
                            .collect(),
                    );
                    let lines = MultiLineString(vec![flat]);
                    let pieces = polygons.clip_with_fill_rule(&lines, !inside, FillRule::NonZero);
                    made.extend((pieces.0.iter()).filter(|piece| piece.0.len() >= 2).map(
                        |piece| ShapeCorners {
                            kind: ShapeKind::Line,
                            rings: vec![with_heights(line, piece)],
                        },
                    ));
                }
            }
            ShapeKind::Polygon => {}
        }
    }
    let polygons_of_shapes = Parts::of(shapes).polygons;
    if !polygons_of_shapes.0.is_empty() {
        // By this rule, a place that two polygons of a feature cover is inside, not outside again.
        let rule = FillRule::NonZero;
        let cut = match inside {
            true => polygons_of_shapes.intersection_with_fill_rule(polygons, rule),
            false => polygons_of_shapes.difference_with_fill_rule(polygons, rule),
        };
        made.extend(polygon_shapes(&cut));
    }
    if !points.is_empty() {
        made.push(ShapeCorners {
            kind: ShapeKind::Points,
            rings: points,
        });
    }
    made
}

/// The corners of a piece cut from a line, with the heights of the line's own corners where they are the same place, and
/// between the ends of the nearest edge of the line elsewhere.
fn with_heights(line: &[FeatureCorner], piece: &LineString) -> Vec<FeatureCorner> {
    let has_heights =
        (line.iter()).any(|corner| !corner.height.is_nan() || !corner.above_ground.is_nan());
    let key = |x: f64, y: f64| ((x + 0.0).to_bits(), (y + 0.0).to_bits());
    let own: HashMap<(u64, u64), &FeatureCorner> = match has_heights {
        true => line
            .iter()
            .map(|corner| (key(corner.x, corner.y), corner))
            .collect(),
        false => HashMap::new(),
    };
    (piece.0.iter())
        .map(|place| {
            if !has_heights {
                return FeatureCorner::at(place.x, place.y);
            }
            if let Some(corner) = own.get(&key(place.x, place.y)) {
                return FeatureCorner {
                    x: place.x,
                    y: place.y,
                    ..**corner
                };
            }
            let (from, to, along) = nearest_edge(line, (place.x, place.y));
            let between = |from: f64, to: f64| from + along * (to - from);
            FeatureCorner {
                x: place.x,
                y: place.y,
                height: between(from.height, to.height),
                above_ground: between(from.above_ground, to.above_ground),
            }
        })
        .collect()
}

/// The edge of the line nearest the place, and how far along it the place lies, from 0 at its start to 1 at its end.
fn nearest_edge(line: &[FeatureCorner], (x, y): (f64, f64)) -> (FeatureCorner, FeatureCorner, f64) {
    let mut nearest = (line[0], line[0], 0.0, f64::MAX);
    for pair in line.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length = dx * dx + dy * dy;
        let along = match length > 0.0 {
            true => (((x - from.x) * dx + (y - from.y) * dy) / length).clamp(0.0, 1.0),
            false => 0.0,
        };
        let (nx, ny) = (from.x + along * dx, from.y + along * dy);
        let distance = (x - nx).powi(2) + (y - ny).powi(2);
        if distance < nearest.3 {
            nearest = (from, to, along, distance);
        }
    }
    (nearest.0, nearest.1, nearest.2)
}
