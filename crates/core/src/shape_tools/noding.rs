//! Lines cut where they cross, and the areas that lines enclose together made polygons, as GEOS's noder and polygonizer do.
//! Our own: `geo` has no polygonizer, and its sweep for crossings calls itself once for each segment, which many segments
//! would take past the stack.

use std::collections::{HashMap, HashSet};

use geo::line_intersection::{LineIntersection, line_intersection};
use geo::{Contains, Coord, InteriorPoint, Line, LineString, Polygon};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

/// The bounds of a segment, as the index takes them.
pub(crate) fn bounds_of(line: &Line) -> Rectangle<[f64; 2]> {
    let (start, end) = (line.start, line.end);
    Rectangle::from_corners(
        [start.x.min(end.x), start.y.min(end.y)],
        [start.x.max(end.x), start.y.max(end.y)],
    )
}

pub(crate) fn envelope_of(line: &Line) -> AABB<[f64; 2]> {
    let (start, end) = (line.start, line.end);
    AABB::from_corners(
        [start.x.min(end.x), start.y.min(end.y)],
        [start.x.max(end.x), start.y.max(end.y)],
    )
}

/// The places where two segments meet: one, or the two ends of the part they share.
pub(crate) fn meeting(first: Line, second: Line) -> Vec<Coord> {
    match line_intersection(first, second) {
        Some(LineIntersection::SinglePoint { intersection, .. }) => vec![intersection],
        Some(LineIntersection::Collinear { intersection }) => {
            vec![intersection.start, intersection.end]
        }
        None => Vec::new(),
    }
}

/// How far along the segment the place lies, from 0 at its start to 1 at its end.
pub(crate) fn along(line: &Line, place: Coord) -> f64 {
    let (dx, dy) = (line.end.x - line.start.x, line.end.y - line.start.y);
    let length = dx * dx + dy * dy;
    match length > 0.0 {
        true => (((place.x - line.start.x) * dx + (place.y - line.start.y) * dy) / length)
            .clamp(0.0, 1.0),
        false => 0.0,
    }
}

fn key(place: Coord) -> (u64, u64) {
    ((place.x + 0.0).to_bits(), (place.y + 0.0).to_bits())
}

/// The segments cut wherever they meet one another, so that they meet only at their ends. A place where two meet is worked
/// out once, so that both get the same corner.
pub(crate) fn noded(segments: &[Line]) -> Vec<Line> {
    let index = RTree::bulk_load(
        (segments.iter().enumerate())
            .map(|(number, line)| GeomWithData::new(bounds_of(line), number))
            .collect(),
    );
    let mut cuts: Vec<Vec<Coord>> = vec![Vec::new(); segments.len()];
    for (number, line) in segments.iter().enumerate() {
        for found in index.locate_in_envelope_intersecting(envelope_of(line)) {
            let other = found.data;
            if other <= number {
                continue;
            }
            for place in meeting(*line, segments[other]) {
                cuts[number].push(place);
                cuts[other].push(place);
            }
        }
    }
    let mut made = Vec::with_capacity(segments.len());
    for (line, cuts) in segments.iter().zip(cuts) {
        let mut places: Vec<(f64, Coord)> = (cuts.into_iter())
            .filter(|&place| place != line.start && place != line.end)
            .map(|place| (along(line, place), place))
            .collect();
        places.push((0.0, line.start));
        places.push((1.0, line.end));
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        places.dedup_by(|a, b| a.1 == b.1);
        made.extend(
            (places.windows(2))
                .filter(|pair| pair[0].1 != pair[1].1)
                .map(|pair| Line::new(pair[0].1, pair[1].1)),
        );
    }
    made
}

/// The polygons of the areas that the segments enclose together, once they are cut where they meet. What does not enclose
/// an area (an end that leads nowhere, a segment that only joins two rings) is passed over, and a ring inside another
/// area is a hole of it.
pub(crate) fn polygonized(segments: &[Line]) -> Vec<Polygon> {
    let mut graph = Graph::of(&noded(segments));
    graph.leave_out_dangles();
    graph.leave_out_bridges();
    graph.leave_out_dangles();
    let (outlines, inner) = graph.rings();
    let mut holes: Vec<Vec<LineString>> = vec![Vec::new(); outlines.len()];
    let areas: Vec<f64> = outlines.iter().map(|it| twice_area(&it.0)).collect();
    let shells: Vec<Polygon> = (outlines.iter())
        .map(|it| Polygon::new(it.clone(), Vec::new()))
        .collect();
    for ring in inner {
        // The smallest area around it holds it; one that holds none is the outside of all.
        let place = ring.0[0];
        let around = (0..shells.len())
            .filter(|&shell| shells[shell].contains(&place))
            .min_by(|&a, &b| areas[a].total_cmp(&areas[b]));
        if let Some(shell) = around {
            holes[shell].push(ring);
        }
    }
    (outlines.into_iter().zip(holes))
        .map(|(outline, holes)| Polygon::new(outline, holes))
        .collect()
}

/// Twice the area that a closed ring encloses: more than 0 when it turns counter-clockwise.
fn twice_area(ring: &[Coord]) -> f64 {
    ring.windows(2)
        .map(|it| it[0].x * it[1].y - it[1].x * it[0].y)
        .sum()
}

/// Whether a polygon made by [`polygonized`] lies inside another, by a point that lies inside it.
pub(crate) fn lies_inside(piece: &Polygon, of: &geo::MultiPolygon) -> bool {
    piece
        .interior_point()
        .is_some_and(|point| of.contains(&point))
}

/// The places where segments end, and the segments between them, without one twice.
struct Graph {
    places: Vec<Coord>,
    /// For each place, the places it is joined to.
    joined: Vec<Vec<usize>>,
}

impl Graph {
    fn of(segments: &[Line]) -> Graph {
        let mut numbers: HashMap<(u64, u64), usize> = HashMap::new();
        let mut places = Vec::new();
        let mut number = |place: Coord| {
            *numbers.entry(key(place)).or_insert_with(|| {
                places.push(place);
                places.len() - 1
            })
        };
        let mut edges: HashSet<(usize, usize)> = HashSet::new();
        for line in segments {
            let (from, to) = (number(line.start), number(line.end));
            if from != to {
                edges.insert((from.min(to), from.max(to)));
            }
        }
        let mut joined = vec![Vec::new(); places.len()];
        let mut edges: Vec<(usize, usize)> = edges.into_iter().collect();
        edges.sort_unstable();
        for (from, to) in edges {
            joined[from].push(to);
            joined[to].push(from);
        }
        Graph { places, joined }
    }

    fn take_out(&mut self, from: usize, to: usize) {
        self.joined[from].retain(|&it| it != to);
        self.joined[to].retain(|&it| it != from);
    }

    /// Takes out the segments that lead to a place nothing else leads to, until there are none.
    fn leave_out_dangles(&mut self) {
        let mut ends: Vec<usize> = (0..self.places.len())
            .filter(|&it| self.joined[it].len() == 1)
            .collect();
        while let Some(end) = ends.pop() {
            if let [to] = self.joined[end][..] {
                self.take_out(end, to);
                if self.joined[to].len() == 1 {
                    ends.push(to);
                }
            }
        }
    }

    /// Takes out the segments without which their two sides would not be joined (Tarjan's bridges, without recursion).
    fn leave_out_bridges(&mut self) {
        let count = self.places.len();
        let (mut found, mut lowest) = (vec![usize::MAX; count], vec![0; count]);
        let mut time = 0;
        let mut bridges = Vec::new();
        for start in 0..count {
            if found[start] != usize::MAX {
                continue;
            }
            // A place, the one it was reached from, and how many of its own it has gone through.
            let mut stack: Vec<(usize, usize, usize)> = vec![(start, usize::MAX, 0)];
            found[start] = time;
            lowest[start] = time;
            time += 1;
            while let Some(&mut (place, parent, ref mut next)) = stack.last_mut() {
                if let Some(&to) = self.joined[place].get(*next) {
                    *next += 1;
                    if to == parent {
                        continue;
                    }
                    if found[to] == usize::MAX {
                        found[to] = time;
                        lowest[to] = time;
                        time += 1;
                        stack.push((to, place, 0));
                    } else {
                        lowest[place] = lowest[place].min(found[to]);
                    }
                } else {
                    stack.pop();
                    if let Some(&(above, _, _)) = stack.last() {
                        lowest[above] = lowest[above].min(lowest[place]);
                        if lowest[place] > found[above] {
                            bridges.push((above, place));
                        }
                    }
                }
            }
        }
        for (from, to) in bridges {
            self.take_out(from, to);
        }
    }

    /// The rings around each area, each closed: those that turn counter-clockwise go round an area, the others round the
    /// outside of a group of them.
    fn rings(&self) -> (Vec<LineString>, Vec<LineString>) {
        let angle = |from: usize, to: usize| {
            let (a, b) = (self.places[from], self.places[to]);
            (b.y - a.y).atan2(b.x - a.x)
        };
        let around: Vec<Vec<usize>> = (0..self.places.len())
            .map(|place| {
                let mut joined = self.joined[place].clone();
                joined.sort_by(|&a, &b| angle(place, a).total_cmp(&angle(place, b)));
                joined
            })
            .collect();
        let mut gone: HashSet<(usize, usize)> = HashSet::new();
        let (mut outlines, mut inner) = (Vec::new(), Vec::new());
        for start in 0..self.places.len() {
            for &first in &around[start] {
                if gone.contains(&(start, first)) {
                    continue;
                }
                let mut ring = vec![self.places[start]];
                let (mut from, mut to) = (start, first);
                while gone.insert((from, to)) {
                    ring.push(self.places[to]);
                    // Leaving to the right of the way it came: the area lies to the left.
                    let joined = &around[to];
                    let back = joined
                        .iter()
                        .position(|&it| it == from)
                        .expect("joined both ways");
                    let next = joined[(back + joined.len() - 1) % joined.len()];
                    (from, to) = (to, next);
                }
                if ring.len() < 4 {
                    continue;
                }
                let twice = twice_area(&ring);
                match twice > 0.0 {
                    true => outlines.push(LineString::new(ring)),
                    false if twice < 0.0 => inner.push(LineString::new(ring)),
                    false => {}
                }
            }
        }
        (outlines, inner)
    }
}

#[cfg(test)]
mod tests {
    use geo::Area;

    use super::*;

    fn lines(corners: &[&[(f64, f64)]]) -> Vec<Line> {
        (corners.iter())
            .flat_map(|line| line.windows(2).map(|it| Line::new(it[0], it[1])))
            .collect()
    }

    fn areas(polygons: &[Polygon]) -> Vec<f64> {
        let mut areas: Vec<f64> = polygons.iter().map(|it| it.unsigned_area()).collect();
        areas.sort_by(f64::total_cmp);
        areas
    }

    #[test]
    fn lines_that_cross_are_cut_where_they_cross_once_for_both() {
        let made = noded(&lines(&[
            &[(0.0, 0.0), (10.0, 10.0)],
            &[(0.0, 10.0), (10.0, 0.0)],
        ]));
        assert_eq!(made.len(), 4);
        let middle = Coord { x: 5.0, y: 5.0 };
        assert_eq!(
            made.iter()
                .filter(|it| it.end == middle || it.start == middle)
                .count(),
            4
        );
    }

    #[test]
    fn a_hash_of_lines_encloses_one_square_and_the_ends_that_lead_nowhere_are_left_out() {
        // Two lines each way, as #, crossing at 3 and 7.
        let made = polygonized(&lines(&[
            &[(0.0, 3.0), (10.0, 3.0)],
            &[(0.0, 7.0), (10.0, 7.0)],
            &[(3.0, 0.0), (3.0, 10.0)],
            &[(7.0, 0.0), (7.0, 10.0)],
        ]));
        assert_eq!(areas(&made), [16.0]);
    }

    #[test]
    fn a_ring_inside_an_area_is_its_hole_and_an_area_of_its_own_and_a_segment_that_only_joins_them_is_passed_over()
     {
        let made = polygonized(&lines(&[
            &[
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
                (0.0, 0.0),
            ],
            &[(4.0, 4.0), (6.0, 4.0), (6.0, 6.0), (4.0, 6.0), (4.0, 4.0)],
            // A bridge between the two.
            &[(0.0, 5.0), (4.0, 5.0)],
        ]));
        assert_eq!(areas(&made), [4.0, 96.0]);
        let holed = made
            .iter()
            .find(|it| it.interiors().len() == 1)
            .expect("one with a hole");
        assert!((holed.unsigned_area() - 96.0).abs() < 1e-9);
    }

    #[test]
    fn rings_side_by_side_are_two_areas_and_a_line_across_one_cuts_it_in_two() {
        let made = polygonized(&lines(&[
            &[
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
                (0.0, 0.0),
            ],
            &[(10.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0)],
            &[(-5.0, 5.0), (15.0, 5.0)],
        ]));
        // The line ends inside the second, which stays whole.
        assert_eq!(areas(&made), [50.0, 50.0, 100.0]);
    }
}
