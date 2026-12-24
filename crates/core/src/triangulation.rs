//! A Delaunay triangulation of points, of our own, so that it can later keep lines as edges, which GDAL's cannot. The tests of
//! which side of a line a point lies on, and whether it lies inside a circle, are exact (Shewchuk's, from `robust`), so any set
//! of points gives one, however they lie: in rows, on circles, close together. Points are put in one by one, as Bowyer and
//! Watson do: the triangles whose circle holds the new point are taken out, and the hole is filled with triangles to it. They
//! come in the order of a Hilbert curve, so that each is found near the one before. Around the outside, triangles with a corner
//! at infinity close the mesh, so that every triangle has three neighbours and a point outside is put in as one inside is.

use std::collections::HashMap;

use robust::{Coord, incircle, orient2d};

use crate::error::{Error, Result};
use crate::job::{OnProgress, report};

mod breaklines;

/// The corner at infinity of the triangles around the outside.
pub(crate) const GHOST: u32 = u32::MAX;

/// The most points triangulated at once: with their triangles, each takes about 70 bytes of memory.
pub(crate) const MOST_POINTS: usize = 10_000_000;

/// How many points are put in between reports of progress.
const ROUND: usize = 1 << 16;

/// Triangles over points, with the triangles around the outside.
#[derive(Debug, Clone)]
pub(crate) struct Mesh {
    places: Vec<(f64, f64)>,
    /// Counter-clockwise. A triangle around the outside has one corner [`GHOST`]; one taken out has all three.
    corners: Vec<[u32; 3]>,
    /// The triangle across the edge opposite each corner.
    neighbours: Vec<[u32; 3]>,
    /// Triangles taken out, whose places new ones take.
    free: Vec<u32>,
    /// A triangle that is not around the outside, where the search for the next point starts.
    start: u32,
    /// The point last put in when a triangle was found to go, so that none is taken twice.
    going: Vec<u32>,
    /// Which edges of each triangle are lines kept, a bit for the edge opposite each corner.
    kept: Vec<u8>,
    /// A triangle that each point is a corner of, once lines are kept.
    around: Vec<u32>,
}

impl Mesh {
    /// The Delaunay triangulation of these points, which must all be in different places. Fails for fewer than three, or for
    /// points that all lie on one line.
    pub(crate) fn new(places: Vec<(f64, f64)>, on_progress: OnProgress) -> Result<Mesh> {
        let count = places.len();
        if count > MOST_POINTS {
            return Err(Error::new(format!(
                "there are more than {MOST_POINTS} points, which are too many to make triangles of at once"
            )));
        }
        if count < 3 {
            return Err(Error::new(format!(
                "it takes at least 3 points in different places to make triangles, and there {}",
                match count {
                    1 => "is 1".to_owned(),
                    _ => format!("are {count}"),
                }
            )));
        }
        let order = hilbert_order(&places);
        let side = |a: u32, b: u32, c: u32| {
            orient(places[a as usize], places[b as usize], places[c as usize])
        };
        // The first triangle: the first two points, and the first after them that is not on their line.
        let (a, b) = (order[0], order[1]);
        let Some(third) = (2..count).find(|&at| side(a, b, order[at]) != 0.0) else {
            return Err(Error::new(
                "the points all lie on one line, which makes no triangles",
            ));
        };
        let c = order[third];
        let (b, c) = match side(a, b, c) > 0.0 {
            true => (b, c),
            false => (c, b),
        };
        let mut mesh = Mesh {
            places,
            corners: Vec::with_capacity(2 * count + 2),
            neighbours: Vec::with_capacity(2 * count + 2),
            free: Vec::new(),
            start: 0,
            going: Vec::with_capacity(2 * count + 2),
            kept: Vec::with_capacity(2 * count + 2),
            around: Vec::new(),
        };
        mesh.add_linked(&[[a, b, c], [b, a, GHOST], [c, b, GHOST], [a, c, GHOST]]);
        report(on_progress, 3, count)?;
        let rest = (order.iter().enumerate())
            .filter(|&(at, _)| at != 0 && at != 1 && at != third)
            .map(|(_, &point)| point);
        for (done, point) in rest.enumerate() {
            mesh.insert(point)?;
            if done % ROUND == ROUND - 1 {
                report(on_progress, done + 3, count)?;
            }
        }
        report(on_progress, count, count)?;
        Ok(mesh)
    }

    pub(crate) fn places(&self) -> &[(f64, f64)] {
        &self.places
    }

    /// The triangles over the points, each counter-clockwise, without those around the outside.
    pub(crate) fn triangles(&self) -> impl Iterator<Item = [u32; 3]> + '_ {
        (self.corners.iter().copied()).filter(|corners| !corners.contains(&GHOST))
    }

    /// The points that each point shares an edge with, as the start of each point's in `ends`, and then all of them.
    pub(crate) fn joined(&self) -> (Vec<usize>, Vec<u32>) {
        let edges = || {
            (self.corners.iter())
                .filter(|corners| corners.iter().filter(|&&it| it == GHOST).count() < 3)
                .flat_map(|&corners| (0..3).map(move |at| (corners[at], corners[(at + 1) % 3])))
                .filter(|&(from, to)| from != GHOST && to != GHOST)
        };
        // Each edge is in two triangles, one each way round: one way gives each end its other end once.
        let mut starts = vec![0; self.places.len() + 1];
        for (from, _) in edges() {
            starts[from as usize + 1] += 1;
        }
        for at in 1..starts.len() {
            starts[at] += starts[at - 1];
        }
        let mut filled = starts.clone();
        let mut ends = vec![0; starts[self.places.len()]];
        for (from, to) in edges() {
            ends[filled[from as usize]] = to;
            filled[from as usize] += 1;
        }
        (starts, ends)
    }

    /// Puts a point in: the triangles whose circle holds it go, and the hole they leave is filled with triangles to it.
    fn insert(&mut self, point: u32) -> Result<()> {
        let place = self.places[point as usize];
        let first = self.locate(place)?;
        let mut going = vec![first];
        self.going[first as usize] = point;
        // The edges around the hole, each with the triangle outside it and the corner of that triangle opposite it.
        let mut around = Vec::new();
        let mut at = 0;
        while at < going.len() {
            let triangle = going[at];
            at += 1;
            for corner in 0..3 {
                let outside = self.neighbours[triangle as usize][corner];
                if self.going[outside as usize] == point {
                    continue;
                }
                if self.holds(outside, place) {
                    self.going[outside as usize] = point;
                    going.push(outside);
                } else {
                    let corners = self.corners[triangle as usize];
                    let edge = (corners[(corner + 1) % 3], corners[(corner + 2) % 3]);
                    around.push((edge, outside));
                }
            }
        }
        for &triangle in &going {
            self.corners[triangle as usize] = [GHOST; 3];
            self.free.push(triangle);
        }
        let mut made = Vec::with_capacity(around.len());
        let mut from: HashMap<u32, u32> = HashMap::with_capacity(around.len());
        for &((a, b), outside) in &around {
            let triangle = self.add([a, b, point]);
            let back = (self.corners[outside as usize].iter())
                .position(|&it| it != a && it != b)
                .expect("a triangle has a corner off each of its edges");
            self.neighbours[triangle as usize][2] = outside;
            self.neighbours[outside as usize][back] = triangle;
            from.insert(a, triangle);
            made.push(triangle);
        }
        for &triangle in &made {
            let b = self.corners[triangle as usize][1];
            let next = *from
                .get(&b)
                .ok_or_else(|| Error::new("the triangles around a point did not close"))?;
            self.neighbours[triangle as usize][0] = next;
            self.neighbours[next as usize][1] = triangle;
        }
        if let Some(&inside) =
            (made.iter()).find(|&&it| !self.corners[it as usize].contains(&GHOST))
        {
            self.start = inside;
        }
        Ok(())
    }

    /// A triangle whose circle holds the place: the one it lies in, or one around the outside that it lies beyond. Each step
    /// goes across the first edge that the place lies beyond, which always ends in a Delaunay triangulation.
    fn locate(&self, place: (f64, f64)) -> Result<u32> {
        let mut triangle = self.start;
        for _ in 0..=self.corners.len() {
            let corners = self.corners[triangle as usize];
            if corners.contains(&GHOST) {
                return Ok(triangle);
            }
            let beyond = (0..3).find(|&corner| {
                let (a, b) = (corners[(corner + 1) % 3], corners[(corner + 2) % 3]);
                orient(self.place(a), self.place(b), place) < 0.0
            });
            match beyond {
                Some(corner) => triangle = self.neighbours[triangle as usize][corner],
                None => return Ok(triangle),
            }
        }
        Err(Error::new("a point could not be found among the triangles"))
    }

    /// Whether the circle through the triangle holds the place inside it. For a triangle around the outside, whether the place
    /// lies beyond its edge, or on it between its ends.
    fn holds(&self, triangle: u32, place: (f64, f64)) -> bool {
        let [a, b, c] = self.corners[triangle as usize];
        let beyond = |u: u32, v: u32| {
            let (u, v) = (self.place(u), self.place(v));
            let side = orient(u, v, place);
            side > 0.0 || (side == 0.0 && is_between(u, v, place))
        };
        if c == GHOST {
            beyond(a, b)
        } else if a == GHOST {
            beyond(b, c)
        } else if b == GHOST {
            beyond(c, a)
        } else {
            let coord = |(x, y): (f64, f64)| Coord { x, y };
            let (a, b, c) = (self.place(a), self.place(b), self.place(c));
            incircle(coord(a), coord(b), coord(c), coord(place)) > 0.0
        }
    }

    fn place(&self, point: u32) -> (f64, f64) {
        self.places[point as usize]
    }

    /// A new triangle, in the place of one taken out if there is one, without neighbours yet.
    fn add(&mut self, corners: [u32; 3]) -> u32 {
        match self.free.pop() {
            Some(triangle) => {
                self.corners[triangle as usize] = corners;
                self.kept[triangle as usize] = 0;
                triangle
            }
            None => {
                self.corners.push(corners);
                self.neighbours.push([GHOST; 3]);
                self.going.push(GHOST);
                self.kept.push(0);
                (self.corners.len() - 1) as u32
            }
        }
    }

    /// New triangles, each the neighbour of the others it shares an edge with.
    fn add_linked(&mut self, all: &[[u32; 3]]) {
        let made: Vec<u32> = all.iter().map(|&corners| self.add(corners)).collect();
        let mut edges = HashMap::new();
        for &triangle in &made {
            let corners = self.corners[triangle as usize];
            for corner in 0..3 {
                edges.insert(
                    (corners[(corner + 1) % 3], corners[(corner + 2) % 3]),
                    (triangle, corner),
                );
            }
        }
        for (&(from, to), &(triangle, corner)) in &edges {
            if let Some(&(other, _)) = edges.get(&(to, from)) {
                self.neighbours[triangle as usize][corner] = other;
            }
        }
        self.start = made[0];
    }
}

/// Positive when c lies to the left of the line from a to b, negative to its right, and 0 on it, exactly.
pub(crate) fn orient(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    let coord = |(x, y): (f64, f64)| Coord { x, y };
    orient2d(coord(a), coord(b), coord(c))
}

/// Whether a place on the line through two others lies between them.
fn is_between(a: (f64, f64), b: (f64, f64), place: (f64, f64)) -> bool {
    let inside = |from: f64, to: f64, at: f64| from.min(to) < at && at < from.max(to);
    match a.0 != b.0 {
        true => inside(a.0, b.0, place.0),
        false => inside(a.1, b.1, place.1),
    }
}

/// The points in the order of a Hilbert curve over their bounds, so that each is near the one before.
fn hilbert_order(places: &[(f64, f64)]) -> Vec<u32> {
    let (mut west, mut east, mut south, mut north) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(x, y) in places {
        (west, east, south, north) = (west.min(x), east.max(x), south.min(y), north.max(y));
    }
    const SIDE: f64 = 65_535.0;
    let cell = |at: f64, low: f64, high: f64| match high > low {
        true => ((at - low) / (high - low) * SIDE).clamp(0.0, SIDE) as u32,
        false => 0,
    };
    let mut keyed: Vec<(u64, u32)> = (places.iter().enumerate())
        .map(|(at, &(x, y))| {
            (
                hilbert(cell(x, west, east), cell(y, south, north)),
                at as u32,
            )
        })
        .collect();
    keyed.sort_unstable();
    keyed.into_iter().map(|(_, point)| point).collect()
}

/// How far along a Hilbert curve over 65,536 by 65,536 cells a cell is, as the usual `xy2d` works it out: each half of the
/// side in turn says which quarter the cell is in, and the quarter is turned so that the curve in it starts where the last ended.
fn hilbert(mut x: u32, mut y: u32) -> u64 {
    const SIDE: u32 = 1 << 16;
    let mut along = 0;
    let mut half = SIDE / 2;
    while half > 0 {
        let right = u32::from(x & half > 0);
        let up = u32::from(y & half > 0);
        along += u64::from(half) * u64::from(half) * u64::from((3 * right) ^ up);
        if up == 0 {
            if right == 1 {
                x = SIDE - 1 - x;
                y = SIDE - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        half /= 2;
    }
    along
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;

    use super::*;

    pub(super) fn go_on() -> impl FnMut(f64) -> ControlFlow<()> {
        |_| ControlFlow::Continue(())
    }

    /// Points that are random, but the same each time.
    pub(super) fn scattered(count: usize, seed: u64) -> Vec<(f64, f64)> {
        let mut state = seed;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..count)
            .map(|_| (1000.0 * next(), 1000.0 * next()))
            .collect()
    }

    /// The corners of each triangle, the lowest first, the triangles in order: the same for the same triangulation.
    fn sorted(triangles: impl Iterator<Item = [u32; 3]>) -> Vec<[u32; 3]> {
        let mut all: Vec<[u32; 3]> = triangles
            .map(|mut corners| {
                corners.sort_unstable();
                corners
            })
            .collect();
        all.sort_unstable();
        all
    }

    /// Whether every triangle turns counter-clockwise, has three neighbours that have it as theirs, and has no point inside
    /// its circle.
    fn is_delaunay(mesh: &Mesh) -> bool {
        let places = mesh.places();
        let coord = |(x, y): (f64, f64)| Coord { x, y };
        (0..mesh.corners.len()).all(|triangle| {
            let corners = mesh.corners[triangle];
            if corners.contains(&GHOST) {
                return true;
            }
            let [a, b, c] = corners.map(|it| places[it as usize]);
            let linked = (mesh.neighbours[triangle].iter())
                .all(|&other| mesh.neighbours[other as usize].contains(&(triangle as u32)));
            linked
                && orient(a, b, c) > 0.0
                && (places.iter())
                    .all(|&place| incircle(coord(a), coord(b), coord(c), coord(place)) <= 0.0)
        })
    }

    #[test]
    fn scattered_points_give_the_triangles_of_gdal_and_no_point_lies_inside_the_circle_of_any() {
        let places = scattered(400, 0x9e37_79b9_7f4a_7c15);
        let mesh = Mesh::new(places.clone(), &mut go_on()).unwrap();
        assert!(is_delaunay(&mesh));
        // Points in general position have one Delaunay triangulation: GDAL's, through qhull, must be the same.
        let (xs, ys): (Vec<f64>, Vec<f64>) = places.iter().copied().unzip();
        // SAFETY: the arrays hold as many points as are said, and the triangulation is read before it is freed.
        let gdal = unsafe {
            let made = gdal_sys::GDALTriangulationCreateDelaunay(
                places.len() as i32,
                xs.as_ptr(),
                ys.as_ptr(),
            );
            assert!(!made.is_null());
            let facets = std::slice::from_raw_parts((*made).pasFacets, (*made).nFacets as usize);
            let corners: Vec<[u32; 3]> = facets
                .iter()
                .map(|facet| facet.anVertexIdx.map(|it| it as u32))
                .collect();
            gdal_sys::GDALTriangulationFree(made);
            corners
        };
        assert_eq!(sorted(mesh.triangles()), sorted(gdal.into_iter()));
    }

    #[test]
    fn points_of_a_grid_on_circles_and_in_rows_along_the_outside_are_all_in_triangles_with_area() {
        // Every four corners of a cell lie on one circle, and every point of an edge on the line of the edge.
        let places: Vec<(f64, f64)> = (0..12)
            .flat_map(|row| {
                (0..9).map(move |column| (f64::from(column) * 2.0, f64::from(row) * 2.0))
            })
            .collect();
        let mesh = Mesh::new(places.clone(), &mut go_on()).unwrap();
        assert!(is_delaunay(&mesh));
        // Euler: 2n - 2 - h triangles for n points of which h are on the outside.
        let outside = 2 * (12 + 9) - 4;
        assert_eq!(mesh.triangles().count(), 2 * places.len() - 2 - outside);
        let twice: f64 = (mesh.triangles())
            .map(|corners| {
                let [a, b, c] = corners.map(|it| places[it as usize]);
                orient(a, b, c)
            })
            .sum();
        assert_eq!(twice / 2.0, 16.0 * 22.0);
        let (starts, ends) = mesh.joined();
        let middle = 5 * 9 + 4;
        let around = &ends[starts[middle]..starts[middle + 1]];
        // The four along the row and the column, and across those of the four cells around it cut through it.
        let steps: Vec<(i64, i64)> = (around.iter())
            .map(|&it| (it as i64 % 9 - 4, it as i64 / 9 - 5))
            .collect();
        assert!(
            [(0, 1), (0, -1), (1, 0), (-1, 0)]
                .iter()
                .all(|it| steps.contains(it))
        );
        assert!(steps.iter().all(|(x, y)| x.abs() <= 1 && y.abs() <= 1));
        assert!((4..=8).contains(&steps.len()));
    }

    #[test]
    fn points_in_a_line_or_too_few_make_no_triangles_and_points_far_apart_and_close_together_do() {
        let refused =
            |places: Vec<(f64, f64)>| Mesh::new(places, &mut go_on()).unwrap_err().to_string();
        assert_eq!(
            refused(vec![(0.0, 0.0), (1.0, 1.0)]),
            "it takes at least 3 points in different places to make triangles, and there are 2"
        );
        assert_eq!(
            refused(vec![(0.0, 0.0), (1.0, 1.0), (3.0, 3.0), (-2.0, -2.0)]),
            "the points all lie on one line, which makes no triangles"
        );
        // A line of points, then one off it: those of the line join it, also those beyond the first two.
        let mut places: Vec<(f64, f64)> = (0..20).map(|it| (f64::from(it), 0.0)).collect();
        places.push((7.5, 1e-9));
        let mesh = Mesh::new(places, &mut go_on()).unwrap();
        assert!(is_delaunay(&mesh));
        assert_eq!(mesh.triangles().count(), 19);
        // A cluster a millionth of a metre across, beside points kilometres away, in UTM.
        let mut places = scattered(200, 7)
            .into_iter()
            .map(|(x, y)| (500_000.0 + x * 5.0, 4_980_000.0 + y * 5.0))
            .collect::<Vec<_>>();
        places.extend(
            scattered(50, 11)
                .into_iter()
                .map(|(x, y)| (502_000.0 + x * 1e-9, 4_982_000.0 + y * 1e-9)),
        );
        let mesh = Mesh::new(places.clone(), &mut go_on()).unwrap();
        assert!(is_delaunay(&mesh));
        let used: std::collections::HashSet<u32> = mesh.triangles().flatten().collect();
        assert_eq!(used.len(), places.len());
    }

    #[test]
    fn a_stop_is_heard_while_points_are_put_in() {
        let (mut calls, mut stopped_at) = (0, None);
        let mut stop = |done: f64| {
            calls += 1;
            match calls > 1 {
                true => {
                    stopped_at = Some(done);
                    ControlFlow::Break(())
                }
                false => ControlFlow::Continue(()),
            }
        };
        let error = Mesh::new(scattered(3 * ROUND, 3), &mut stop).unwrap_err();
        assert!(error.is_cancelled(), "{error}");
        // While points were still to be put in, not at the end.
        assert!(stopped_at.is_some_and(|done| done < 0.5), "{stopped_at:?}");
    }

    #[test]
    fn the_hilbert_curve_visits_each_cell_once_and_steps_to_a_neighbour() {
        let side = 16u32;
        let scale = (1 << 16) / side;
        let mut cells: Vec<(u64, (i64, i64))> = (0..side)
            .flat_map(|x| {
                (0..side)
                    .map(move |y| (hilbert(x * scale, y * scale), (i64::from(x), i64::from(y))))
            })
            .collect();
        cells.sort_unstable();
        cells.dedup_by_key(|it| it.0);
        assert_eq!(cells.len(), (side * side) as usize);
        assert!(cells.windows(2).all(|pair| {
            let ((x0, y0), (x1, y1)) = (pair[0].1, pair[1].1);
            (x1 - x0).abs() + (y1 - y0).abs() == 1
        }));
    }
}
