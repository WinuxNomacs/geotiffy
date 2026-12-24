//! Polygons around features, at a distance from them.

use std::f64::consts::PI;

use geo::algorithm::buffer::{Buffer, BufferStyle, LineCap, LineJoin};
use geo::{MultiPolygon, unary_union};

use super::{
    Local, Parts, ShapesMade, check_distance, each_row, finished, polygon_shapes, rows_of,
};
use crate::error::{Error, Result};
use crate::features::{Features, MadeFeature, ShapeKind};
use crate::job::OnProgress;

/// The angle that each piece of a round end or corner turns by: 32 pieces to a circle, as JTS and QGIS make by default.
const ROUND: f64 = 0.2;

/// A sharp corner is cut off when its edges meet at less than this. It is QGIS's limit of 2 for mitres: 1 / sin(θ / 2) = 2.
const SHARPEST: f64 = PI / 3.0;

/// How the ends of lines, and the polygons around points, are shaped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ends {
    Round,
    Square,
    /// Ends at the end of the line. Points have none.
    Flat,
}

/// How the corners of lines and polygons are shaped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corners {
    Round,
    /// Sharp, unless the edges meet at less than 60°: then cut off.
    Mitred,
    Bevelled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Buffering {
    /// In metres for a layer in degrees, otherwise in the units of its coordinate system. A negative one shrinks polygons,
    /// and makes nothing of lines and points.
    pub distance: f64,
    pub ends: Ends,
    pub corners: Corners,
    /// All of them as one feature, with the values of the first.
    pub dissolve: bool,
}

impl Features {
    /// The polygons around each feature of `among`, or of all, at a distance from it. A feature they make nothing of is left
    /// out, and counted.
    pub fn buffer(
        &self,
        how: &Buffering,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        check_distance(how.distance, "the distance")?;
        let rows = rows_of(self, among)?;
        let has_points = || {
            (rows.iter()).any(|&row| {
                self.shapes(row)
                    .any(|shape| shape.kind == ShapeKind::Points)
            })
        };
        if how.ends == Ends::Flat && has_points() {
            return Err(Error::new(
                "points have no flat ends: choose round or square ones",
            ));
        }
        let style = || {
            let cap = match how.ends {
                Ends::Round => LineCap::Round(ROUND),
                Ends::Square => LineCap::Square,
                Ends::Flat => LineCap::Butt,
            };
            let join = match how.corners {
                Corners::Round => LineJoin::Round(ROUND),
                Corners::Mitred => LineJoin::Miter(SHARPEST),
                Corners::Bevelled => LineJoin::Bevel,
            };
            BufferStyle::new(how.distance).line_cap(cap).line_join(join)
        };
        let crs = self.info().crs.as_ref();
        let made = each_row(
            &rows,
            on_progress,
            || Local::of(crs),
            |local, row| {
                let mut shapes = self.shape_corners(row);
                let degree = match local {
                    Some(local) => Some(local.in_metres(&mut shapes)?),
                    None => None,
                };
                let parts = Parts::of(&shapes);
                let pieces: Vec<MultiPolygon> = [
                    parts.points.buffer_with_style(style()),
                    parts.lines.buffer_with_style(style()),
                    parts.polygons.buffer_with_style(style()),
                ]
                .into_iter()
                .filter(|it| !it.0.is_empty())
                .collect();
                let around = match pieces.len() {
                    0 | 1 => pieces
                        .into_iter()
                        .next()
                        .unwrap_or(MultiPolygon(Vec::new())),
                    _ => unary_union(&pieces),
                };
                let mut shapes = polygon_shapes(&around);
                if let (Some(local), Some(degree)) = (local, degree) {
                    local.back_to_degrees(degree, &mut shapes)?;
                }
                Ok(MadeFeature { from: row, shapes })
            },
        )?;
        match how.dissolve {
            false => finished(self, made, rows.len()),
            true => {
                let Some(first) = made
                    .iter()
                    .find(|it| !it.shapes.is_empty())
                    .map(|it| it.from)
                else {
                    return finished(self, Vec::new(), 1);
                };
                let all: Vec<MultiPolygon> = made
                    .iter()
                    .map(|it| Parts::of(&it.shapes).polygons)
                    .collect();
                let joined = super::guarded(first, || Ok(unary_union(&all)))?;
                let one = MadeFeature {
                    from: first,
                    shapes: polygon_shapes(&joined),
                };
                finished(self, vec![one], 1)
            }
        }
    }
}
