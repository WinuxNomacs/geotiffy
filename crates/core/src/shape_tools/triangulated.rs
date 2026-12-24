//! Tools made of triangles over the corners of features: the Delaunay triangles, and the Voronoi polygons around each corner.
//! Both are worked out in the coordinates of the layer, as QGIS does, also when they are degrees.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use geo::{Coord, Line};
use rstar::RTree;
use rstar::primitives::GeomWithData;

use super::noding::{along, bounds_of, envelope_of, meeting};
use super::{ShapesMade, rows_of};
use crate::error::{Error, Result};
use crate::features::{FeatureCorner, Features, MadeFeature, ShapeCorners, ShapeKind};
use crate::job::{OnProgress, report};
use crate::triangulation::Mesh;

/// How many Voronoi polygons are made between reports of progress.
const ROUND: usize = 4096;

/// How far the Voronoi polygons around the outside reach beyond the corners unless said, in percent of their width and height.
pub const VORONOI_MARGIN: f64 = 10.0;

/// The corners of features, each place once.
#[derive(Debug, Clone)]
pub(crate) struct Corners {
    pub(crate) places: Vec<(f64, f64)>,
    /// The mean of the values of the corners at each place that have one, NaN for none.
    pub(crate) values: Vec<f64>,
    /// The first feature with a corner at each place.
    pub(crate) features: Vec<usize>,
    /// The corners at the place of a corner of another feature, which became one with it.
    pub(crate) merged: usize,
    /// The edges of lines and of the rings of polygons, from place to place.
    pub(crate) lines: Vec<(u32, u32)>,
    /// Where each place is, by the bits of its coordinates.
    found: HashMap<(u64, u64), usize>,
}

impl Corners {
    /// Every corner of the features of `rows`: points, and the corners of lines and of polygons, with the edges between those.
    /// `value` gives each its value, NaN for none. Corners of one feature at one place, such as the first and last of an
    /// outline, are one without a word.
    pub(crate) fn of(
        features: &Features,
        rows: &[usize],
        value: impl Fn(usize, &FeatureCorner) -> f64,
    ) -> Corners {
        let mut corners = Corners {
            places: Vec::new(),
            values: Vec::new(),
            features: Vec::new(),
            merged: 0,
            lines: Vec::new(),
            found: HashMap::new(),
        };
        let found = &mut corners.found;
        let mut sums: Vec<(f64, u32)> = Vec::new();
        for &row in rows {
            for shape in features.shape_corners(row) {
                for ring in &shape.rings {
                    let mut before = None;
                    for corner in ring {
                        // -0.0 is the same place as 0.0.
                        let place = (corner.x + 0.0, corner.y + 0.0);
                        let value = value(row, corner);
                        let at = match found.entry((place.0.to_bits(), place.1.to_bits())) {
                            Entry::Vacant(vacant) => {
                                vacant.insert(corners.places.len());
                                corners.places.push(place);
                                corners.features.push(row);
                                sums.push((0.0, 0));
                                corners.places.len() - 1
                            }
                            Entry::Occupied(occupied) => {
                                let at = *occupied.get();
                                corners.merged += usize::from(corners.features[at] != row);
                                at
                            }
                        };
                        if value.is_finite() {
                            sums[at].0 += value;
                            sums[at].1 += 1;
                        }
                        if shape.kind != ShapeKind::Points
                            && let Some(before) = before.filter(|&it| it != at)
                        {
                            corners.lines.push((before as u32, at as u32));
                        }
                        before = Some(at);
                    }
                }
            }
        }
        corners.values = (sums.into_iter())
            .map(|(sum, count)| match count {
                0 => f64::NAN,
                _ => sum / f64::from(count),
            })
            .collect();
        corners
    }

    /// The lines cut wherever they cross one another or run into a corner of another, so that they meet only at their ends.
    /// Each place where two cross becomes a place of its own, unless one is there, with the value between the ends of the
    /// edge of the first there, in the order of the features. Edges that lie along one another become one.
    pub(crate) fn cut_lines(&mut self) -> Vec<(u32, u32)> {
        let coord = |places: &[(f64, f64)], point: u32| {
            let (x, y) = places[point as usize];
            Coord { x, y }
        };
        let segments: Vec<Line> = (self.lines.iter())
            .map(|&(from, to)| Line::new(coord(&self.places, from), coord(&self.places, to)))
            .collect();
        let index = RTree::bulk_load(
            (segments.iter().enumerate())
                .map(|(number, line)| GeomWithData::new(bounds_of(line), number))
                .collect(),
        );
        let mut cuts: Vec<Vec<usize>> = vec![Vec::new(); segments.len()];
        for (number, line) in segments.iter().enumerate() {
            for found in index.locate_in_envelope_intersecting(envelope_of(line)) {
                let other = found.data;
                if other <= number {
                    continue;
                }
                for place in meeting(*line, segments[other]) {
                    let (from, to) = self.lines[number];
                    let between = along(line, place);
                    let (start, end) = (self.values[from as usize], self.values[to as usize]);
                    let at = self.place_at(place, start + between * (end - start), from);
                    cuts[number].push(at);
                    cuts[other].push(at);
                }
            }
        }
        let mut pieces = Vec::with_capacity(segments.len());
        let mut seen = HashSet::new();
        for ((line, cuts), &(from, to)) in segments.iter().zip(cuts).zip(&self.lines) {
            let mut places: Vec<(f64, u32)> = (cuts.into_iter())
                .map(|at| at as u32)
                .filter(|&at| at != from && at != to)
                .map(|at| (along(line, coord(&self.places, at)), at))
                .collect();
            places.push((0.0, from));
            places.push((1.0, to));
            places.sort_by(|a, b| a.0.total_cmp(&b.0));
            places.dedup_by_key(|it| it.1);
            for pair in places.windows(2) {
                let (a, b) = (pair[0].1, pair[1].1);
                if a != b && seen.insert((a.min(b), a.max(b))) {
                    pieces.push((a, b));
                }
            }
        }
        pieces
    }

    /// The places moved to `moved`, one for each, but those `keep` leaves out. Places that come to one are made one, with the
    /// mean of their values, and counted in `merged`. A line goes with an end left out, or when both its ends become one.
    pub(crate) fn rebuilt(self, moved: &[(f64, f64)], keep: impl Fn(usize) -> bool) -> Corners {
        let mut rebuilt = Corners {
            places: Vec::new(),
            values: Vec::new(),
            features: Vec::new(),
            merged: self.merged,
            lines: Vec::new(),
            found: HashMap::new(),
        };
        let mut sums: Vec<(f64, u32)> = Vec::new();
        let mut now: Vec<Option<u32>> = vec![None; self.places.len()];
        for (at, &place) in moved.iter().enumerate() {
            if !keep(at) {
                continue;
            }
            let place = (place.0 + 0.0, place.1 + 0.0);
            let to = match rebuilt.found.entry((place.0.to_bits(), place.1.to_bits())) {
                Entry::Vacant(vacant) => {
                    vacant.insert(rebuilt.places.len());
                    rebuilt.places.push(place);
                    rebuilt.features.push(self.features[at]);
                    sums.push((0.0, 0));
                    rebuilt.places.len() - 1
                }
                Entry::Occupied(occupied) => {
                    rebuilt.merged += 1;
                    *occupied.get()
                }
            };
            if self.values[at].is_finite() {
                sums[to].0 += self.values[at];
                sums[to].1 += 1;
            }
            now[at] = Some(to as u32);
        }
        rebuilt.values = (sums.into_iter())
            .map(|(sum, count)| match count {
                0 => f64::NAN,
                _ => sum / f64::from(count),
            })
            .collect();
        rebuilt.lines = (self.lines.iter())
            .filter_map(|&(from, to)| match (now[from as usize], now[to as usize]) {
                (Some(from), Some(to)) if from != to => Some((from, to)),
                _ => None,
            })
            .collect();
        rebuilt
    }

    /// The place there, put in with this value and the feature of that place if there is none.
    fn place_at(&mut self, place: Coord, value: f64, like: u32) -> usize {
        let place = (place.x + 0.0, place.y + 0.0);
        match self.found.entry((place.0.to_bits(), place.1.to_bits())) {
            Entry::Occupied(occupied) => *occupied.get(),
            Entry::Vacant(vacant) => {
                vacant.insert(self.places.len());
                self.places.push(place);
                self.values.push(value);
                self.features.push(self.features[like as usize]);
                self.places.len() - 1
            }
        }
    }
}

/// The triangles over the places, with the lines kept as their edges, and a panic in the work made a message.
pub(crate) fn mesh_of(
    places: Vec<(f64, f64)>,
    lines: &[(u32, u32)],
    on_progress: OnProgress,
) -> Result<Mesh> {
    let share = match lines.is_empty() {
        true => 1.0,
        false => 0.5,
    };
    catch_unwind(AssertUnwindSafe(|| {
        let mut mesh = Mesh::new(places, &mut |done| on_progress(done * share))?;
        if !lines.is_empty() {
            mesh.keep(lines, &mut |done| on_progress(share + done * share))?;
        }
        Ok(mesh)
    }))
    .unwrap_or_else(|_| Err(Error::new("making the triangles failed")))
}

impl Features {
    /// The Delaunay triangles over every corner of the features of `among`, or of all, each a polygon without values, whose
    /// corners have the heights of the points, the mean of those at one place. The edges of lines and polygons are kept as
    /// edges of the triangles, which then cross none of them: they are cut where they cross, and the corner there gets the
    /// height between the ends of the edge of the first feature. `left_out` counts the corners of features at the place of
    /// one of another feature. Fails for fewer than three places, or places that all lie on one line.
    pub fn delaunay(&self, among: Option<&[usize]>, on_progress: OnProgress) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        let mut corners = Corners::of(self, &rows, |_, corner| corner.height);
        let lines = corners.cut_lines();
        let mesh = mesh_of(corners.places, &lines, on_progress)?;
        let places = mesh.places();
        let corner = |point: u32| FeatureCorner {
            height: corners.values[point as usize],
            ..FeatureCorner::at(places[point as usize].0, places[point as usize].1)
        };
        let made = (mesh.triangles())
            .map(|[a, b, c]| {
                vec![ShapeCorners {
                    kind: ShapeKind::Polygon,
                    rings: vec![vec![corner(a), corner(b), corner(c), corner(a)]],
                }]
            })
            .collect();
        Ok(ShapesMade {
            features: self.unvalued(made)?,
            left_out: corners.merged,
        })
    }

    /// A polygon around each corner of the features of `among`, or of all: the area nearer to it than to any other, with the
    /// values of its feature (of the first, for corners of several at one place). Lines are no breaklines here: the polygons
    /// of triangles bent by lines would not be the areas nearest each corner. Those around the outside are cut by the
    /// bounds of the corners, widened on each side by `margin` percent of their width and height. `left_out` counts the
    /// corners that became one with another. Fails as [`Features::delaunay`] does.
    pub fn voronoi(
        &self,
        margin: f64,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        if !(margin.is_finite() && margin >= 0.0) {
            return Err(Error::new("the margin must be a number of 0 or more"));
        }
        let rows = rows_of(self, among)?;
        let corners = Corners::of(self, &rows, |_, _| f64::NAN);
        let mut on_mesh = |done: f64| on_progress(done / 2.0);
        let mesh = mesh_of(corners.places, &[], &mut on_mesh)?;
        let places = mesh.places();
        let (mut west, mut east, mut south, mut north) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, y) in places {
            (west, east, south, north) = (west.min(x), east.max(x), south.min(y), north.max(y));
        }
        let (wider, higher) = (
            (east - west) * margin / 100.0,
            (north - south) * margin / 100.0,
        );
        let bounds = [
            (west - wider, south - higher),
            (east + wider, south - higher),
            (east + wider, north + higher),
            (west - wider, north + higher),
        ];
        let (starts, ends) = mesh.joined();
        let mut made = Vec::with_capacity(places.len());
        for (point, &place) in places.iter().enumerate() {
            let mut cell = bounds.to_vec();
            for &other in &ends[starts[point]..starts[point + 1]] {
                cell = nearer(&cell, place, places[other as usize]);
            }
            if cell.len() >= 3 {
                let mut ring: Vec<FeatureCorner> =
                    cell.iter().map(|&(x, y)| FeatureCorner::at(x, y)).collect();
                ring.push(ring[0]);
                made.push(MadeFeature {
                    from: corners.features[point],
                    shapes: vec![ShapeCorners {
                        kind: ShapeKind::Polygon,
                        rings: vec![ring],
                    }],
                });
            }
            if point % ROUND == ROUND - 1 {
                report(on_progress, places.len() + point, 2 * places.len())?;
            }
        }
        report(on_progress, 1, 1)?;
        Ok(ShapesMade {
            features: self.made(made)?,
            left_out: corners.merged,
        })
    }
}

/// The part of a convex polygon nearer to one place than to another: on the side of the line halfway between them that the
/// first lies on. Sutherland and Hodgman's clipping, in coordinates from the first place, which keeps their digits.
fn nearer(cell: &[(f64, f64)], from: (f64, f64), other: (f64, f64)) -> Vec<(f64, f64)> {
    let across = (other.0 - from.0, other.1 - from.1);
    let half = (across.0 * across.0 + across.1 * across.1) / 2.0;
    // Below 0 on the side of `from`.
    let side = |(x, y): (f64, f64)| (x - from.0) * across.0 + (y - from.1) * across.1 - half;
    let mut kept = Vec::with_capacity(cell.len() + 1);
    for (at, &corner) in cell.iter().enumerate() {
        let next = cell[(at + 1) % cell.len()];
        let (here, there) = (side(corner), side(next));
        if here <= 0.0 {
            kept.push(corner);
        }
        if (here < 0.0 && there > 0.0) || (here > 0.0 && there < 0.0) {
            let along = here / (here - there);
            kept.push((
                corner.0 + along * (next.0 - corner.0),
                corner.1 + along * (next.1 - corner.1),
            ));
        }
    }
    kept
}
