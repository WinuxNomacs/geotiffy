//! Shapes that break the rules of simple features (OGC), and fixing them.

use std::collections::HashMap;

use geo::algorithm::validation::{
    InvalidLineString, InvalidMultiLineString, InvalidMultiPolygon, InvalidPolygon, RingRole,
};
use geo::{BooleanOps, MultiPolygon, Validation};

use super::{Parts, ShapesMade, each_row, polygon_shapes, rows_of};
use crate::error::Result;
use crate::features::{Features, MadeFeature, ShapeCorners, ShapeKind};
use crate::job::OnProgress;

/// What is wrong with a feature's shapes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeProblem {
    /// Counted from 0.
    pub feature: usize,
    pub problem: String,
}

fn ring(role: &RingRole) -> String {
    match role {
        RingRole::Exterior => "the outline".to_owned(),
        RingRole::Interior(index) => format!("hole {}", index + 1),
    }
}

fn of_polygon(problem: &InvalidPolygon) -> String {
    match problem {
        InvalidPolygon::TooFewPointsInRing(role) => {
            format!(
                "{} has fewer than 3 corners in different places",
                ring(role)
            )
        }
        InvalidPolygon::SelfIntersection(role) => format!("{} crosses itself", ring(role)),
        InvalidPolygon::NonFiniteCoord(role, _) => {
            format!("{} has a corner that is no place", ring(role))
        }
        InvalidPolygon::InteriorRingNotContainedInExteriorRing(role) => {
            format!("{} is not inside the outline", ring(role))
        }
        InvalidPolygon::IntersectingRingsOnALine(one, other) => {
            format!("{} and {} touch along an edge", ring(one), ring(other))
        }
        InvalidPolygon::IntersectingRingsOnAnArea(one, other) => {
            format!("{} and {} overlap", ring(one), ring(other))
        }
        InvalidPolygon::InteriorNotSimplyConnected(one, other) => {
            format!(
                "{} and {} touch so that they cut the polygon apart",
                ring(one),
                ring(other)
            )
        }
    }
}

fn of_polygons(problem: &InvalidMultiPolygon) -> String {
    match problem {
        InvalidMultiPolygon::InvalidPolygon(index, problem) => {
            format!("polygon {}: {}", index.0 + 1, of_polygon(problem))
        }
        InvalidMultiPolygon::ElementsOverlaps(one, other) => {
            format!("polygons {} and {} overlap", one.0 + 1, other.0 + 1)
        }
        InvalidMultiPolygon::ElementsTouchOnALine(one, other) => {
            format!(
                "polygons {} and {} touch along an edge",
                one.0 + 1,
                other.0 + 1
            )
        }
    }
}

fn of_lines(problem: &InvalidMultiLineString) -> String {
    match problem {
        InvalidMultiLineString::InvalidLineString(index, problem) => match problem {
            InvalidLineString::TooFewPoints => {
                format!(
                    "line {} has fewer than 2 corners in different places",
                    index.0 + 1
                )
            }
            InvalidLineString::NonFiniteCoord(_) => {
                format!("line {} has a corner that is no place", index.0 + 1)
            }
        },
    }
}

/// What is wrong with the shapes of a feature.
pub(super) fn problems(shapes: &[ShapeCorners]) -> Vec<String> {
    let parts = Parts::of(shapes);
    let polygons = parts.polygons.validation_errors();
    let lines = parts.lines.validation_errors();
    (polygons.iter().map(of_polygons))
        .chain(lines.iter().map(of_lines))
        .collect()
}

impl Features {
    /// What is wrong with the shapes of each feature of `among`, or of all, as the rules of simple features (OGC) say: rings
    /// that cross themselves or each other, holes outside their outline, polygons of a feature that overlap, and rings and
    /// lines with too few corners. One for each problem, in the order of the features.
    pub fn check_shapes(
        &self,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<Vec<ShapeProblem>> {
        let rows = rows_of(self, among)?;
        let found = each_row(
            &rows,
            on_progress,
            || Ok(()),
            |(), row| Ok(problems(&self.shape_corners(row))),
        )?;
        Ok((rows.iter().zip(found))
            .flat_map(|(&feature, problems)| {
                (problems.into_iter()).map(move |problem| ShapeProblem { feature, problem })
            })
            .collect())
    }

    /// The features with their polygons fixed, each by joining it with itself: a ring that crosses itself becomes polygons
    /// that do not, overlapping polygons become one. Corners that stay where they were keep their heights. A feature whose
    /// polygons were right is kept as it is, and so is one that this cannot fix: what is still wrong with it is returned.
    pub fn fix_shapes(
        &self,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<(ShapesMade, Vec<ShapeProblem>)> {
        let rows = rows_of(self, among)?;
        let made = each_row(
            &rows,
            on_progress,
            || Ok(()),
            |(), row| {
                let shapes = self.shape_corners(row);
                let wrong = problems(&shapes);
                if wrong.is_empty() {
                    return Ok((MadeFeature { from: row, shapes }, Vec::new()));
                }
                let (polygons, others): (Vec<ShapeCorners>, Vec<ShapeCorners>) = shapes
                    .iter()
                    .cloned()
                    .partition(|shape| shape.kind == ShapeKind::Polygon);
                let joined = Parts::of(&polygons)
                    .polygons
                    .union(&MultiPolygon(Vec::new()));
                let mut fixed = polygon_shapes(&joined);
                let heights: HashMap<(u64, u64), (f64, f64)> = (polygons.iter())
                    .flat_map(|shape| shape.rings.iter().flatten())
                    .map(|it| {
                        (
                            (it.x.to_bits(), it.y.to_bits()),
                            (it.height, it.above_ground),
                        )
                    })
                    .collect();
                for corner in fixed
                    .iter_mut()
                    .flat_map(|shape| shape.rings.iter_mut().flatten())
                {
                    if let Some(&(height, above)) =
                        heights.get(&(corner.x.to_bits(), corner.y.to_bits()))
                    {
                        (corner.height, corner.above_ground) = (height, above);
                    }
                }
                fixed.extend(others);
                let left = problems(&fixed);
                Ok(match left.is_empty() {
                    true => (
                        MadeFeature {
                            from: row,
                            shapes: fixed,
                        },
                        Vec::new(),
                    ),
                    false => (MadeFeature { from: row, shapes }, wrong),
                })
            },
        )?;
        let mut features = Vec::with_capacity(made.len());
        let mut left = Vec::new();
        for (feature, problems) in made {
            let row = feature.from;
            features.push(feature);
            left.extend(problems.into_iter().map(|problem| ShapeProblem {
                feature: row,
                problem,
            }));
        }
        let wanted = features.len();
        let made = self.made(features)?;
        Ok((
            ShapesMade {
                left_out: wanted.saturating_sub(made.len()),
                features: made,
            },
            left,
        ))
    }
}
