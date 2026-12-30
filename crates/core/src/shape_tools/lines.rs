//! Tools of lines: the points where the lines of two layers cross, features split by the lines of another layer, and the
//! polygons of the areas that lines enclose together.

use std::collections::{BTreeMap, HashSet};
use std::slice;

use geo::line_intersection::{LineIntersection, line_intersection};
use geo::{BoundingRect, Coord, Line};
use rstar::RTree;
use rstar::primitives::{GeomWithData, Rectangle};

use super::noding::{along, bounds_of, envelope_of, lies_inside, meeting, polygonized};
use super::pairing::{Other, lines_of};
use super::{Parts, ShapesMade, each_row, placed, polygon_shapes, rows_of};
use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::features::{
    FeatureCorner, Features, MadeFeature, PairedFeature, ShapeCorners, ShapeKind,
};
use crate::job::{OnProgress, report};

/// The segments of the other's lines, each with the place of its feature.
type Segments = RTree<GeomWithData<Rectangle<[f64; 2]>, (usize, Line)>>;

impl Features {
    /// A point for each place where a line of a feature of `among` (or of all) crosses or meets a line of a feature of
    /// `other` (of `other_among`, or all), with the values of both, and the height between the ends of the first's edge
    /// there. Without `other`, the lines of these features against one another: each pair of features once, and a line
    /// never against itself.
    pub fn crossings(
        &self,
        other: Option<&Features>,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        if self.info().lines == 0 {
            return Err(Error::new("the first layer has no lines"));
        }
        // Only without another layer: the same layer given as the other is another like any.
        let itself = other.is_none();
        let (other, other_among) = match other {
            Some(other) => (other, other_among),
            None => (self, Some(rows.as_slice())),
        };
        if other.info().lines == 0 {
            return Err(Error::new("the other layer has no lines"));
        }
        let others = Other::of(self, other, other_among, &mut |done| {
            on_progress(done * 0.2)
        })?;
        let segments = segments_of(&others, false);
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        let made = each_row(
            &rows,
            &mut |done| on_progress(0.2 + done * 0.8),
            || Ok(()),
            |(), row| {
                let mut found: BTreeMap<usize, Vec<FeatureCorner>> = BTreeMap::new();
                let mut seen: HashSet<(usize, u64, u64)> = HashSet::new();
                for shape in placed(self, row, in_degrees)
                    .iter()
                    .filter(|it| it.kind == ShapeKind::Line)
                {
                    for ring in &shape.rings {
                        for pair in ring.windows(2) {
                            let edge = Line::new(coord(&pair[0]), coord(&pair[1]));
                            for hit in segments.locate_in_envelope_intersecting(envelope_of(&edge))
                            {
                                let (place, theirs) = hit.data;
                                if itself && others.row(place) <= row {
                                    continue;
                                }
                                let Some(LineIntersection::SinglePoint { intersection, .. }) =
                                    line_intersection(edge, theirs)
                                else {
                                    continue;
                                };
                                let at = (intersection.x + 0.0, intersection.y + 0.0);
                                if seen.insert((place, at.0.to_bits(), at.1.to_bits())) {
                                    let corner =
                                        between(&pair[0], &pair[1], along(&edge, intersection), at);
                                    found.entry(place).or_default().push(corner);
                                }
                            }
                        }
                    }
                }
                Ok((found.into_iter())
                    .flat_map(|(place, corners)| {
                        corners.into_iter().map(move |corner| (place, corner))
                    })
                    .map(|(place, corner)| PairedFeature {
                        first: Some(row),
                        other: Some(others.row(place)),
                        shapes: vec![ShapeCorners {
                            kind: ShapeKind::Points,
                            rings: vec![vec![corner]],
                        }],
                    })
                    .collect::<Vec<_>>())
            },
        )?;
        Ok(ShapesMade {
            features: self.paired(&others.features, made.into_iter().flatten().collect())?,
            left_out: 0,
        })
    }

    /// The features of `among`, or all, cut where the lines of `other` (those of `other_among`, or all) cross them: each
    /// piece of a line or a polygon that is cut becomes a feature with the values of its own, and a feature that is not cut
    /// stays as it was. The corners of a line keep their heights, and a corner where it is cut gets the height between the
    /// ends of its edge; the pieces of a polygon have none.
    pub fn split(
        &self,
        other: &Features,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        if other.info().lines == 0 {
            return Err(Error::new("the other layer has no lines to split with"));
        }
        let others = Other::of(self, other, other_among, &mut |done| {
            on_progress(done * 0.2)
        })?;
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        // Features that go on past the 180th meridian are not cut there, so the lines have to be found beyond it.
        let goes_on =
            (self.info().extent.as_ref()).is_some_and(|it| it.west < -180.0 || it.east > 180.0);
        let segments = segments_of(&others, in_degrees && goes_on);
        let made = each_row(
            &rows,
            &mut |done| on_progress(0.2 + done * 0.8),
            || Ok(()),
            |(), row| {
                let shapes = self.shape_corners(row);
                let mut pieces: Vec<Vec<ShapeCorners>> = Vec::new();
                let mut is_cut = false;
                for shape in &shapes {
                    match shape.kind {
                        ShapeKind::Points => pieces.push(vec![shape.clone()]),
                        ShapeKind::Line => {
                            for ring in &shape.rings {
                                let cut = split_line(ring, &segments);
                                is_cut |= cut.len() > 1;
                                pieces.extend(cut.into_iter().map(|piece| {
                                    vec![ShapeCorners {
                                        kind: ShapeKind::Line,
                                        rings: vec![piece],
                                    }]
                                }));
                            }
                        }
                        ShapeKind::Polygon => match split_polygon(shape, &segments)? {
                            Some(cut) => {
                                is_cut = true;
                                pieces.extend(cut.into_iter().map(|piece| vec![piece]));
                            }
                            None => pieces.push(vec![shape.clone()]),
                        },
                    }
                }
                Ok(match is_cut {
                    true => (pieces.into_iter())
                        .map(|shapes| MadeFeature { from: row, shapes })
                        .collect(),
                    false => vec![MadeFeature {
                        from: row,
                        shapes: self.shape_corners(row),
                    }],
                })
            },
        )?;
        Ok(ShapesMade {
            features: self.made(made.into_iter().flatten().collect())?,
            left_out: 0,
        })
    }

    /// A polygon for each area that the lines of `among`, or of all, enclose together once they are cut where they cross,
    /// as QGIS's "Polygonize" makes them: without values or heights. An end that leads nowhere is passed over, and a ring
    /// inside an area is a hole of it.
    pub fn enclosed(&self, among: Option<&[usize]>, on_progress: OnProgress) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        let mut segments = Vec::new();
        for &row in &rows {
            for shape in self
                .shape_corners(row)
                .iter()
                .filter(|it| it.kind == ShapeKind::Line)
            {
                for ring in &shape.rings {
                    segments.extend(
                        ring.windows(2)
                            .map(|it| Line::new(coord(&it[0]), coord(&it[1]))),
                    );
                }
            }
        }
        if segments.is_empty() {
            return Err(Error::new("there are no lines to make polygons of"));
        }
        let polygons = super::guarded(rows[0], || {
            polygonized(&segments, &mut |done| on_progress(done * 0.9))
        })?;
        report(on_progress, 9, 10)?;
        let made: Vec<Vec<ShapeCorners>> = (polygons.into_iter())
            .map(|polygon| polygon_shapes(&geo::MultiPolygon(vec![polygon])))
            .collect();
        let features = self.unvalued(made)?;
        report(on_progress, 2, 2)?;
        Ok(ShapesMade {
            features,
            left_out: 0,
        })
    }
}

/// `geo` panics on -0.0 in places, which is the same place as 0.0.
fn coord(corner: &FeatureCorner) -> Coord {
    Coord {
        x: corner.x + 0.0,
        y: corner.y + 0.0,
    }
}

/// A corner at this place, with the heights between those of the ends of its edge.
pub(super) fn between(
    from: &FeatureCorner,
    to: &FeatureCorner,
    along: f64,
    (x, y): (f64, f64),
) -> FeatureCorner {
    let between = |from: f64, to: f64| from + along * (to - from);
    FeatureCorner {
        x,
        y,
        height: between(from.height, to.height),
        above_ground: between(from.above_ground, to.above_ground),
    }
}

/// With `around`, each is there again one turn around the world to the east and to the west.
fn segments_of(others: &Other, around: bool) -> Segments {
    let turns: &[f64] = match around {
        true => &[0.0, -360.0, 360.0],
        false => &[0.0],
    };
    let mut all = Vec::new();
    for place in 0..others.len() {
        if let Some(lines) = lines_of(others.shape(place)) {
            for line in &lines.0 {
                all.extend(line.lines().flat_map(|it| {
                    turns.iter().map(move |turn| {
                        let east = |it: Coord| Coord {
                            x: it.x + turn,
                            y: it.y,
                        };
                        let it = Line::new(east(it.start), east(it.end));
                        GeomWithData::new(bounds_of(&it), (place, it))
                    })
                }));
            }
        }
    }
    RTree::bulk_load(all)
}

/// The pieces of a line between the places where the segments meet it, each with at least two corners in two places.
fn split_line(line: &[FeatureCorner], segments: &Segments) -> Vec<Vec<FeatureCorner>> {
    let edges = line.len().saturating_sub(1);
    let mut at_corner = vec![false; line.len()];
    let mut inside: Vec<Vec<(f64, FeatureCorner)>> = vec![Vec::new(); edges];
    for edge in 0..edges {
        let (from, to) = (&line[edge], &line[edge + 1]);
        let segment = Line::new(coord(from), coord(to));
        for hit in segments.locate_in_envelope_intersecting(envelope_of(&segment)) {
            for place in meeting(segment, hit.data.1) {
                if place == segment.start {
                    at_corner[edge] = true;
                } else if place == segment.end {
                    at_corner[edge + 1] = true;
                } else {
                    let along = along(&segment, place);
                    inside[edge].push((along, between(from, to, along, (place.x, place.y))));
                }
            }
        }
    }
    let mut pieces = Vec::new();
    let mut piece = vec![line[0]];
    for edge in 0..edges {
        inside[edge].sort_by(|a, b| a.0.total_cmp(&b.0));
        inside[edge].dedup_by(|a, b| (a.1.x, a.1.y) == (b.1.x, b.1.y));
        for &(_, corner) in &inside[edge] {
            piece.push(corner);
            pieces.push(std::mem::replace(&mut piece, vec![corner]));
        }
        piece.push(line[edge + 1]);
        if edge + 1 < edges && at_corner[edge + 1] {
            pieces.push(std::mem::replace(&mut piece, vec![line[edge + 1]]));
        }
    }
    pieces.push(piece);
    pieces.retain(|piece| {
        piece
            .iter()
            .any(|it| (it.x, it.y) != (piece[0].x, piece[0].y))
    });
    pieces
}

/// The pieces of a polygon that the segments cut it into, or `None` when they do not cut it.
fn split_polygon(shape: &ShapeCorners, segments: &Segments) -> Result<Option<Vec<ShapeCorners>>> {
    let polygons = Parts::of(slice::from_ref(shape)).polygons;
    let Some(bounds) = polygons.bounding_rect() else {
        return Ok(None);
    };
    let envelope = rstar::AABB::from_corners(
        [bounds.min().x, bounds.min().y],
        [bounds.max().x, bounds.max().y],
    );
    let cutting: Vec<Line> = (segments.locate_in_envelope_intersecting(envelope))
        .map(|hit| hit.data.1)
        .collect();
    if cutting.is_empty() {
        return Ok(None);
    }
    let mut all: Vec<Line> = (polygons.0.iter())
        .flat_map(|polygon| std::iter::once(polygon.exterior()).chain(polygon.interiors()))
        .flat_map(|ring| ring.lines())
        .collect();
    all.extend(cutting);
    let pieces: Vec<geo::Polygon> =
        (polygonized(&all, &mut |_| std::ops::ControlFlow::Continue(()))?.into_iter())
            .filter(|piece| lies_inside(piece, &polygons))
            .collect();
    Ok((pieces.len() > 1).then(|| polygon_shapes(&geo::MultiPolygon(pieces))))
}
