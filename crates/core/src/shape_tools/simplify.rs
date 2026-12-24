//! Simplifying lines and polygons so that the borders they share stay shared, as TopoJSON and mapshaper do. Rings are cut
//! into arcs where the rings that pass along them part, each arc is simplified once (Douglas-Peucker), and a corner left out
//! is put back where without it two edges would cross, or a ring would be too small to be one. The corners kept are the
//! features' own, with their heights.

use std::collections::{HashMap, HashSet};

use geo::algorithm::line_intersection::line_intersection;
use geo::{Coord, Line, LineIntersection};

use super::checking::problems;
use super::{Local, ShapesMade, each_row, finished, rows_of};
use crate::error::{Error, Result};
use crate::features::{FeatureCorner, Features, MadeFeature, ShapeCorners, ShapeKind};
use crate::job::OnProgress;

/// The cells of the index of edges, at most, across and down.
const MOST_CELLS: usize = 2048;

/// A ring of a feature, or a line, that is simplified.
struct Ring {
    /// Where it is: the feature, among those worked on, the shape and the ring.
    at: (usize, usize, usize),
    is_closed: bool,
    /// Without a corner where the one before is, and without the last of a closed ring, which is its first.
    corners: Vec<FeatureCorner>,
    points: Vec<u32>,
    /// For each corner, the arc and the place on it that it is.
    on_arc: Vec<(u32, u32)>,
}

/// A run of points between two junctions, kept once for all rings that pass along it.
struct Arc {
    points: Vec<u32>,
    kept: Vec<bool>,
}

/// What the rings that pass through a point have on both sides of it.
#[derive(Clone, Copy, PartialEq)]
enum Neighbours {
    Pair(u32, u32),
    /// Rings part here, or a line ends.
    Junction,
}

impl Features {
    /// The lines and polygons of `among`, or of all, with fewer corners: those that a line drawn through the corners on both
    /// sides passes within `tolerance` of are left out (Douglas-Peucker), in metres for a layer in degrees, otherwise in the
    /// units of its coordinate system. Borders that features share stay shared, so no gap or overlap opens between them; a
    /// corner is kept where leaving it out would make edges cross, or a ring too small to be one. Points stay as they are.
    pub fn simplify(
        &self,
        tolerance: f64,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        if !(tolerance.is_finite() && tolerance > 0.0) {
            return Err(Error::new("the tolerance must be a distance above 0"));
        }
        let rows = rows_of(self, among)?;
        let shapes: Vec<Vec<ShapeCorners>> =
            rows.iter().map(|&row| self.shape_corners(row)).collect();
        let mut places: Vec<(f64, f64)> = Vec::new();
        let mut rings = rings_of(&shapes, &mut places);
        let mut arcs = cut(&mut rings, places.len());
        let crs = self.info().crs.as_ref();
        let indices: Vec<usize> = (0..arcs.len()).collect();
        let kept = each_row(
            &indices,
            on_progress,
            || Local::of(crs),
            |local, index| douglas_peucker(&arcs[index].points, &places, local, tolerance),
        )?;
        for (arc, kept) in arcs.iter_mut().zip(kept) {
            arc.kept = kept;
        }
        let mut of_feature: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
        for (index, ring) in rings.iter().enumerate() {
            of_feature[ring.at.0].push(index);
        }
        let was_right: Vec<bool> = shapes.iter().map(|it| problems(it).is_empty()).collect();
        loop {
            // Rings first: a ring fallen to two corners has edges that lie on each other, which need only one corner back.
            while keep_rings(&rings, &mut arcs, &places) || keep_apart(&mut arcs, &places) {}
            let mut changed = false;
            for (feature, rings_of_feature) in of_feature.iter().enumerate() {
                if !was_right[feature] || rings_of_feature.is_empty() {
                    continue;
                }
                let shapes = simplified(&shapes[feature], rings_of_feature, &rings, &arcs);
                if problems(&shapes).is_empty() {
                    continue;
                }
                // A hole that a shorter outline leaves outside it, say, which no edges crossing tell: the rings get all
                // their corners back, on all arcs, so that the features beside it keep the borders they share with it.
                for &ring in rings_of_feature {
                    for &(arc, _) in &rings[ring].on_arc {
                        let kept = &mut arcs[arc as usize].kept;
                        changed |= kept.iter().any(|it| !it);
                        kept.fill(true);
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let made = (rows.iter().zip(&shapes).zip(&of_feature))
            .map(|((&from, shapes), rings_of_feature)| MadeFeature {
                from,
                shapes: simplified(shapes, rings_of_feature, &rings, &arcs),
            })
            .collect();
        finished(self, made, rows.len())
    }
}

/// The shapes of a feature with the corners of its rings that the arcs keep.
fn simplified(
    shapes: &[ShapeCorners],
    of_feature: &[usize],
    rings: &[Ring],
    arcs: &[Arc],
) -> Vec<ShapeCorners> {
    let mut shapes = shapes.to_vec();
    for ring in of_feature.iter().map(|&index| &rings[index]) {
        let (_, shape, index) = ring.at;
        let mut corners: Vec<FeatureCorner> = (ring.corners.iter().zip(&ring.on_arc))
            .filter(|&(_, &(arc, place))| arcs[arc as usize].kept[place as usize])
            .map(|(corner, _)| *corner)
            .collect();
        if ring.is_closed
            && let Some(&first) = corners.first()
        {
            corners.push(first);
        }
        shapes[shape].rings[index] = corners;
    }
    shapes
}

/// The rings of lines and polygons, each corner numbered by its place, the same number for the same place.
fn rings_of(shapes: &[Vec<ShapeCorners>], places: &mut Vec<(f64, f64)>) -> Vec<Ring> {
    let mut numbers: HashMap<(u64, u64), u32> = HashMap::new();
    let mut rings = Vec::new();
    for (feature, shapes) in shapes.iter().enumerate() {
        for (shape, corners) in shapes.iter().enumerate() {
            let is_closed = match corners.kind {
                ShapeKind::Points => continue,
                ShapeKind::Line => false,
                ShapeKind::Polygon => true,
            };
            for (index, ring) in corners.rings.iter().enumerate() {
                let mut kept: Vec<FeatureCorner> = Vec::with_capacity(ring.len());
                for corner in ring {
                    if kept
                        .last()
                        .is_none_or(|it| (it.x, it.y) != (corner.x, corner.y))
                    {
                        kept.push(*corner);
                    }
                }
                if is_closed
                    && kept.len() > 1
                    && (kept[0].x, kept[0].y) == {
                        let last = kept[kept.len() - 1];
                        (last.x, last.y)
                    }
                {
                    kept.pop();
                }
                let fewest = if is_closed { 3 } else { 2 };
                if kept.len() < fewest {
                    continue;
                }
                let points = (kept.iter())
                    .map(|corner| {
                        let place = (corner.x + 0.0, corner.y + 0.0);
                        let next = places.len() as u32;
                        *numbers
                            .entry((place.0.to_bits(), place.1.to_bits()))
                            .or_insert_with(|| {
                                places.push(place);
                                next
                            })
                    })
                    .collect();
                rings.push(Ring {
                    at: (feature, shape, index),
                    is_closed,
                    corners: kept,
                    points,
                    on_arc: Vec::new(),
                });
            }
        }
    }
    rings
}

/// Cuts the rings into arcs at their junctions, each arc once whichever way rings pass along it.
fn cut(rings: &mut [Ring], count: usize) -> Vec<Arc> {
    let mut sides: Vec<Option<Neighbours>> = vec![None; count];
    for ring in rings.iter() {
        let length = ring.points.len();
        for (index, &point) in ring.points.iter().enumerate() {
            let found = match (ring.is_closed, index) {
                (false, 0) => Neighbours::Junction,
                (false, last) if last + 1 == length => Neighbours::Junction,
                _ => {
                    let before = ring.points[(index + length - 1) % length];
                    let after = ring.points[(index + 1) % length];
                    Neighbours::Pair(before.min(after), before.max(after))
                }
            };
            let side = &mut sides[point as usize];
            *side = match *side {
                None => Some(found),
                Some(seen) if seen == found => Some(seen),
                Some(_) => Some(Neighbours::Junction),
            };
        }
    }
    let is_junction = |point: u32| sides[point as usize] == Some(Neighbours::Junction);
    // A closed ring that no other ring meets is cut at its lowest corner, so that two rings the same are cut alike.
    let mut lowest = HashSet::new();
    for ring in rings.iter() {
        if ring.is_closed && !ring.points.iter().any(|&point| is_junction(point)) {
            lowest.extend(ring.points.iter().copied().min());
        }
    }
    let is_end = |point: u32| is_junction(point) || lowest.contains(&point);
    let mut arcs: Vec<Arc> = Vec::new();
    let mut found: HashMap<Vec<u32>, u32> = HashMap::new();
    for ring in rings.iter_mut() {
        let length = ring.points.len();
        let start = (0..length)
            .find(|&index| is_end(ring.points[index]))
            .unwrap_or(0);
        let mut on_arc = vec![(0, 0); length];
        let mut run: Vec<usize> = vec![start];
        let steps = match ring.is_closed {
            true => length,
            false => length - 1 - start,
        };
        for step in 1..=steps {
            let index = (start + step) % length;
            run.push(index);
            if !is_end(ring.points[index]) && step < steps {
                continue;
            }
            let points: Vec<u32> = run.iter().map(|&index| ring.points[index]).collect();
            let backwards: Vec<u32> = points.iter().rev().copied().collect();
            let (key, is_reversed) = match backwards < points {
                true => (backwards, true),
                false => (points, false),
            };
            let next = arcs.len() as u32;
            let arc = *found.entry(key.clone()).or_insert_with(|| {
                arcs.push(Arc {
                    kept: vec![true; key.len()],
                    points: key,
                });
                next
            });
            let last = run.len() - 1;
            for (place, &index) in run.iter().enumerate() {
                let place = match is_reversed {
                    true => last - place,
                    false => place,
                };
                on_arc[index] = (arc, place as u32);
            }
            run = vec![index];
        }
        ring.on_arc = on_arc;
    }
    arcs
}

/// Which points of an arc Douglas-Peucker keeps: its ends always, and of the points between two kept ones, the farthest from
/// the line between them when it lies farther than the tolerance. Distances in metres, for an arc in degrees.
fn douglas_peucker(
    points: &[u32],
    places: &[(f64, f64)],
    local: &mut Option<Local>,
    tolerance: f64,
) -> Result<Vec<bool>> {
    let mut at: Vec<(f64, f64)> = points.iter().map(|&point| places[point as usize]).collect();
    if let Some(local) = local {
        let mut shapes = [ShapeCorners {
            kind: ShapeKind::Line,
            rings: vec![at.iter().map(|&(x, y)| FeatureCorner::at(x, y)).collect()],
        }];
        local.in_metres(&mut shapes)?;
        at = shapes[0].rings[0].iter().map(|it| (it.x, it.y)).collect();
    }
    let mut kept = vec![false; points.len()];
    let last = points.len() - 1;
    (kept[0], kept[last]) = (true, true);
    let mut between = vec![(0, last)];
    while let Some((first, end)) = between.pop() {
        let farthest = (first + 1..end)
            .map(|index| (index, off_edge(at[index], at[first], at[end])))
            .max_by(|one, other| one.1.total_cmp(&other.1));
        if let Some((index, distance)) = farthest
            && distance > tolerance
        {
            kept[index] = true;
            between.push((first, index));
            between.push((index, end));
        }
    }
    Ok(kept)
}

/// How far a point lies from the edge between two others, or from the one when both are the same.
fn off_edge(point: (f64, f64), from: (f64, f64), to: (f64, f64)) -> f64 {
    let (across, down) = (to.0 - from.0, to.1 - from.1);
    let squared = across * across + down * down;
    let along = match squared > 0.0 {
        true => {
            (((point.0 - from.0) * across + (point.1 - from.1) * down) / squared).clamp(0.0, 1.0)
        }
        false => 0.0,
    };
    (point.0 - from.0 - along * across).hypot(point.1 - from.1 - along * down)
}

/// Puts back the point left out between two kept ones that lies farthest from the edge between them. Whether there was one.
fn put_back_between(arc: &mut Arc, places: &[(f64, f64)], first: usize, end: usize) -> bool {
    let at = |index: usize| places[arc.points[index] as usize];
    let farthest = (first + 1..end)
        .map(|index| (index, off_edge(at(index), at(first), at(end))))
        .max_by(|one, other| one.1.total_cmp(&other.1));
    match farthest {
        Some((index, _)) => {
            arc.kept[index] = true;
            true
        }
        None => false,
    }
}

/// Keeps each ring a ring: a polygon's at least 3 corners in different places. Whether a point was put back.
fn keep_rings(rings: &[Ring], arcs: &mut [Arc], places: &[(f64, f64)]) -> bool {
    let mut changed = false;
    for ring in rings.iter().filter(|ring| ring.is_closed) {
        let kept: HashSet<u32> = (ring.points.iter().zip(&ring.on_arc))
            .filter(|&(_, &(arc, place))| arcs[arc as usize].kept[place as usize])
            .map(|(&point, _)| point)
            .collect();
        if kept.len() >= 3 {
            continue;
        }
        // The longest stretch left out on the ring's arcs gets its farthest point back.
        let mut longest: Option<(u32, usize, usize)> = None;
        for &(arc, _) in &ring.on_arc {
            let kept = &arcs[arc as usize].kept;
            let mut first = 0;
            for (index, _) in kept
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, is_kept)| **is_kept)
            {
                if longest.is_none_or(|(_, from, to)| index - first > to - from) {
                    longest = Some((arc, first, index));
                }
                first = index;
            }
        }
        if let Some((arc, first, end)) = longest {
            changed |= put_back_between(&mut arcs[arc as usize], places, first, end);
        }
    }
    changed
}

/// An edge of an arc between two kept points.
#[derive(Clone, Copy)]
struct Edge {
    arc: u32,
    first: u32,
    end: u32,
}

/// Puts points back where edges cross, or touch elsewhere than at a point they share, and one of them leaves points out.
/// Edges that cross in the features as they were are left so. Whether a point was put back.
fn keep_apart(arcs: &mut [Arc], places: &[(f64, f64)]) -> bool {
    let mut changed = false;
    for (arc, first, end) in crossing(arcs, places) {
        changed |= put_back_between(
            &mut arcs[arc as usize],
            places,
            first as usize,
            end as usize,
        );
    }
    changed
}

/// The edges that leave points out and cross another, or touch it elsewhere than at a point they share: the arc, and the
/// kept points the edge is between.
fn crossing(arcs: &[Arc], places: &[(f64, f64)]) -> Vec<(u32, u32, u32)> {
    let mut edges = Vec::new();
    for (number, arc) in arcs.iter().enumerate() {
        let mut first = 0;
        for (index, _) in arc
            .kept
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, is_kept)| **is_kept)
        {
            edges.push(Edge {
                arc: number as u32,
                first: first as u32,
                end: index as u32,
            });
            first = index;
        }
    }
    let ends = |edge: &Edge| {
        let points = &arcs[edge.arc as usize].points;
        (points[edge.first as usize], points[edge.end as usize])
    };
    let line = |edge: &Edge| {
        let (from, to) = ends(edge);
        let (from, to) = (places[from as usize], places[to as usize]);
        Line::new(
            Coord {
                x: from.0,
                y: from.1,
            },
            Coord { x: to.0, y: to.1 },
        )
    };
    let leaves_out = |edge: &Edge| edge.end - edge.first > 1;
    let mut split: HashSet<(u32, u32, u32)> = HashSet::new();
    for (one, other) in near_pairs(&edges, &line) {
        let (one, other) = (&edges[one], &edges[other]);
        if !leaves_out(one) && !leaves_out(other) {
            continue;
        }
        let Some(meeting) = line_intersection(line(one), line(other)) else {
            continue;
        };
        let (a, b) = (ends(one), ends(other));
        let shared = [a.0, a.1]
            .into_iter()
            .find(|point| *point == b.0 || *point == b.1);
        let is_fine = match (meeting, shared) {
            (LineIntersection::SinglePoint { intersection, .. }, Some(point)) => {
                let place = places[point as usize];
                (intersection.x, intersection.y) == place
            }
            _ => false,
        };
        if !is_fine {
            for edge in [one, other].into_iter().filter(|edge| leaves_out(edge)) {
                split.insert((edge.arc, edge.first, edge.end));
            }
        }
    }
    let mut split: Vec<(u32, u32, u32)> = split.into_iter().collect();
    split.sort_unstable();
    split
}

/// The pairs of edges whose boxes meet, each once, found through a grid over all of them.
fn near_pairs(edges: &[Edge], line: &dyn Fn(&Edge) -> Line) -> Vec<(usize, usize)> {
    let boxes: Vec<(f64, f64, f64, f64)> = (edges.iter())
        .map(|edge| {
            let line = line(edge);
            (
                line.start.x.min(line.end.x),
                line.start.y.min(line.end.y),
                line.start.x.max(line.end.x),
                line.start.y.max(line.end.y),
            )
        })
        .collect();
    let Some(all) = boxes.iter().copied().reduce(|all, it| {
        (
            all.0.min(it.0),
            all.1.min(it.1),
            all.2.max(it.2),
            all.3.max(it.3),
        )
    }) else {
        return Vec::new();
    };
    let cells = (edges.len() as f64)
        .sqrt()
        .ceil()
        .clamp(1.0, MOST_CELLS as f64) as usize;
    let (width, height) = (
        (all.2 - all.0).max(f64::MIN_POSITIVE),
        (all.3 - all.1).max(f64::MIN_POSITIVE),
    );
    let cell = |x: f64, y: f64| {
        let across = (((x - all.0) / width * cells as f64) as usize).min(cells - 1);
        let down = (((y - all.1) / height * cells as f64) as usize).min(cells - 1);
        (across, down)
    };
    let mut grid: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (index, it) in boxes.iter().enumerate() {
        let (from, to) = (cell(it.0, it.1), cell(it.2, it.3));
        for across in from.0..=to.0 {
            for down in from.1..=to.1 {
                grid.entry((across, down)).or_default().push(index);
            }
        }
    }
    let mut pairs = Vec::new();
    for (&place, inside) in &grid {
        for (position, &one) in inside.iter().enumerate() {
            for &other in &inside[position + 1..] {
                let (a, b) = (boxes[one], boxes[other]);
                let meet = (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
                // Each pair once: in the cell where the boxes begin to meet.
                if meet.0 <= meet.2 && meet.1 <= meet.3 && cell(meet.0, meet.1) == place {
                    pairs.push((one, other));
                }
            }
        }
    }
    pairs
}
