//! Lines kept as edges of the triangles, which makes a constrained Delaunay triangulation. Each line is followed from one end
//! through the triangles, and the edges it crosses are flipped until none does (Sloan's way, 1993); then the edges that made
//! are flipped back towards Delaunay wherever a point lies inside the circle of a triangle, never one that is a line kept.

use std::collections::VecDeque;

use robust::{Coord, incircle};

use super::{GHOST, Mesh, ROUND, orient};
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};

/// What following a line from its first end found.
enum Followed {
    /// It is an edge already.
    Edge,
    /// It runs through this point.
    Through(u32),
    /// The edges it crosses, from its first end on, each with its corner on the right of the line first.
    Crossing(Vec<(u32, u32)>),
}

impl Mesh {
    /// Makes each line, from one point to another, edges of the triangles: one edge, or one for each piece between the points
    /// it runs through. Fails when a line crosses one kept before, which lines cut where they cross never do.
    pub(crate) fn keep(&mut self, lines: &[(u32, u32)], on_progress: OnProgress) -> Result<()> {
        self.find_corners();
        report(on_progress, 0, lines.len())?;
        for (done, &line) in lines.iter().enumerate() {
            let mut left = vec![line];
            while let Some((from, to)) = left.pop() {
                if from == to {
                    continue;
                }
                match self.follow(from, to)? {
                    Followed::Edge => self.mark(from, to),
                    Followed::Through(point) => {
                        left.push((point, to));
                        left.push((from, point));
                    }
                    Followed::Crossing(crossed) => {
                        self.clear(from, to, crossed)?;
                        self.mark(from, to);
                    }
                }
            }
            if done % ROUND == ROUND - 1 {
                report(on_progress, done + 1, lines.len())?;
            }
        }
        report(on_progress, lines.len(), lines.len())
    }

    /// Notes a triangle that each point is a corner of.
    fn find_corners(&mut self) {
        self.around = vec![GHOST; self.places.len()];
        for (triangle, corners) in self.corners.iter().enumerate() {
            for &corner in corners.iter().filter(|&&it| it != GHOST) {
                self.around[corner as usize] = triangle as u32;
            }
        }
    }

    /// Whether the edge opposite the corner of the triangle is a line kept.
    pub(crate) fn is_kept(&self, triangle: u32, corner: usize) -> bool {
        self.kept[triangle as usize] & (1 << corner) != 0
    }

    /// The edges that the line from one point to another crosses, or the point it runs through first.
    fn follow(&self, from: u32, to: u32) -> Result<Followed> {
        let (start, end) = (self.place(from), self.place(to));
        let lost = || Error::new("a line could not be followed among the triangles");
        // The triangle around the first end that the line leaves it through.
        let first = self.around[from as usize];
        let mut triangle = first;
        let mut leaving = None;
        for _ in 0..self.corners.len() {
            let corners = self.corners[triangle as usize];
            let at = corners.iter().position(|&it| it == from).ok_or_else(lost)?;
            let (a, b) = (corners[(at + 1) % 3], corners[(at + 2) % 3]);
            if a == to || b == to {
                return Ok(Followed::Edge);
            }
            // A point on the line ahead lies between its ends: an edge has no point inside it, so none lies beyond the end.
            if a != GHOST
                && orient(start, end, self.place(a)) == 0.0
                && is_ahead(start, end, self.place(a))
            {
                return Ok(Followed::Through(a));
            }
            if a != GHOST
                && b != GHOST
                && orient(start, self.place(a), end) > 0.0
                && orient(start, self.place(b), end) < 0.0
            {
                leaving = Some((triangle, at, a, b));
                break;
            }
            triangle = self.neighbours[triangle as usize][(at + 1) % 3];
            if triangle == first {
                break;
            }
        }
        let (mut triangle, mut opposite, mut right, mut left) = leaving.ok_or_else(lost)?;
        let mut crossed = Vec::new();
        for _ in 0..self.corners.len() {
            if self.is_kept(triangle, opposite) {
                let (a, b) = (self.place(right), self.place(left));
                return Err(Error::new(format!(
                    "lines cross near {}, {} where they cannot both be kept as edges of the triangles",
                    (a.0 + b.0) / 2.0,
                    (a.1 + b.1) / 2.0
                )));
            }
            crossed.push((right, left));
            triangle = self.neighbours[triangle as usize][opposite];
            let corners = self.corners[triangle as usize];
            let beyond =
                (corners.iter().position(|&it| it != right && it != left)).ok_or_else(lost)?;
            let point = corners[beyond];
            if point == to {
                return Ok(Followed::Crossing(crossed));
            }
            if point == GHOST {
                return Err(lost());
            }
            let side = orient(start, end, self.place(point));
            if side == 0.0 {
                return Ok(Followed::Through(point));
            }
            match side > 0.0 {
                true => left = point,
                false => right = point,
            }
            opposite =
                (corners.iter().position(|&it| it != right && it != left)).ok_or_else(lost)?;
        }
        Err(lost())
    }

    /// Flips the edges that the line crosses until none does, then flips those made back towards Delaunay.
    fn clear(&mut self, from: u32, to: u32, crossed: Vec<(u32, u32)>) -> Result<()> {
        let (start, end) = (self.place(from), self.place(to));
        let stuck = || Error::new("the triangles across a line could not be cleared");
        // Sloan shows that each round of the queue flips at least one edge.
        let most = (crossed.len() + 1) * (crossed.len() + 1) * 4 + 64;
        let mut queue: VecDeque<(u32, u32)> = crossed.into();
        let mut made = Vec::new();
        let mut tries = 0;
        while let Some((a, b)) = queue.pop_front() {
            tries += 1;
            if tries > most {
                return Err(stuck());
            }
            let (triangle, corner) = self.edge(a, b).ok_or_else(stuck)?;
            match self.flip(triangle, corner) {
                Some([p, _, s, _]) => match self.crosses((start, end), (from, to), (p, s)) {
                    true => queue.push_back((p, s)),
                    false => made.push((p, s)),
                },
                None => queue.push_back((a, b)),
            }
        }
        while let Some((a, b)) = made.pop() {
            if (a, b) == (from, to) || (b, a) == (from, to) {
                continue;
            }
            let Some((triangle, corner)) = self.edge(a, b) else {
                continue;
            };
            if self.is_kept(triangle, corner) || !self.is_illegal(triangle, corner) {
                continue;
            }
            if let Some([p, q, s, r]) = self.flip(triangle, corner) {
                made.extend([(p, q), (q, s), (s, r), (r, p)]);
            }
        }
        Ok(())
    }

    /// Whether the line from `p` to `s` crosses the line between two points, other than at an end.
    fn crosses(
        &self,
        (start, end): ((f64, f64), (f64, f64)),
        ends: (u32, u32),
        (p, s): (u32, u32),
    ) -> bool {
        if [p, s].iter().any(|&it| it == ends.0 || it == ends.1) {
            return false;
        }
        let (at_p, at_s) = (self.place(p), self.place(s));
        let apart =
            |one: f64, other: f64| one != 0.0 && other != 0.0 && (one > 0.0) != (other > 0.0);
        apart(orient(start, end, at_p), orient(start, end, at_s))
            && apart(orient(at_p, at_s, start), orient(at_p, at_s, end))
    }

    /// Whether the point across the edge opposite the corner lies inside the circle of the triangle, both triangles being
    /// inside the outside.
    fn is_illegal(&self, triangle: u32, corner: usize) -> bool {
        let other = self.neighbours[triangle as usize][corner];
        let (corners, theirs) = (
            self.corners[triangle as usize],
            self.corners[other as usize],
        );
        if corners.contains(&GHOST) || theirs.contains(&GHOST) {
            return false;
        }
        let (q, r) = (corners[(corner + 1) % 3], corners[(corner + 2) % 3]);
        let Some(&s) = theirs.iter().find(|&&it| it != q && it != r) else {
            return false;
        };
        let coord = |point: u32| {
            let (x, y) = self.place(point);
            Coord { x, y }
        };
        let [a, b, c] = corners.map(coord);
        incircle(a, b, c, coord(s)) > 0.0
    }

    /// The triangle with the edge between two points, and its corner opposite the edge.
    fn edge(&self, a: u32, b: u32) -> Option<(u32, usize)> {
        let first = self.around[a as usize];
        let mut triangle = first;
        for _ in 0..self.corners.len() {
            let corners = self.corners[triangle as usize];
            let at = corners.iter().position(|&it| it == a)?;
            if corners[(at + 1) % 3] == b {
                return Some((triangle, (at + 2) % 3));
            }
            if corners[(at + 2) % 3] == b {
                return Some((triangle, (at + 1) % 3));
            }
            triangle = self.neighbours[triangle as usize][(at + 1) % 3];
            if triangle == first {
                return None;
            }
        }
        None
    }

    /// Makes the edge between two points a line kept, on both its sides.
    fn mark(&mut self, a: u32, b: u32) {
        if let Some((triangle, corner)) = self.edge(a, b) {
            self.kept[triangle as usize] |= 1 << corner;
            let other = self.neighbours[triangle as usize][corner];
            if let Some(at) =
                (self.corners[other as usize].iter()).position(|&it| it != a && it != b)
            {
                self.kept[other as usize] |= 1 << at;
            }
        }
    }

    /// Turns the edge opposite the corner of the triangle into the other diagonal of the two triangles beside it, when they
    /// make a shape that bulges outward on every side and neither is around the outside. The four corners of that shape,
    /// counter-clockwise, the new diagonal from the first to the third.
    fn flip(&mut self, triangle: u32, corner: usize) -> Option<[u32; 4]> {
        let (t, i) = (triangle as usize, corner);
        let corners = self.corners[t];
        let (p, q, r) = (corners[i], corners[(i + 1) % 3], corners[(i + 2) % 3]);
        let other = self.neighbours[t][i];
        let o = other as usize;
        let theirs = self.corners[o];
        if corners.contains(&GHOST) || theirs.contains(&GHOST) {
            return None;
        }
        let j = theirs.iter().position(|&it| it != q && it != r)?;
        let s = theirs[j];
        if !(orient(self.place(p), self.place(q), self.place(s)) > 0.0
            && orient(self.place(p), self.place(s), self.place(r)) > 0.0)
        {
            return None;
        }
        let bit = |triangle: usize, corner: usize| (self.kept[triangle] >> corner) & 1;
        let (beside_pq, beside_rp) = (
            self.neighbours[t][(i + 2) % 3],
            self.neighbours[t][(i + 1) % 3],
        );
        let (kept_pq, kept_rp) = (bit(t, (i + 2) % 3), bit(t, (i + 1) % 3));
        let (beside_sr, beside_qs) = (
            self.neighbours[o][(j + 2) % 3],
            self.neighbours[o][(j + 1) % 3],
        );
        let (kept_sr, kept_qs) = (bit(o, (j + 2) % 3), bit(o, (j + 1) % 3));
        self.corners[t] = [p, q, s];
        self.neighbours[t] = [beside_qs, other, beside_pq];
        self.kept[t] = kept_qs | (kept_pq << 2);
        self.corners[o] = [p, s, r];
        self.neighbours[o] = [beside_sr, beside_rp, triangle];
        self.kept[o] = kept_sr | (kept_rp << 1);
        self.relink(beside_qs, other, triangle);
        self.relink(beside_rp, triangle, other);
        for (point, triangle) in [(p, triangle), (q, triangle), (s, triangle), (r, other)] {
            self.around[point as usize] = triangle;
        }
        Some([p, q, s, r])
    }

    /// Makes a triangle that had one neighbour have another in its place.
    fn relink(&mut self, triangle: u32, was: u32, now: u32) {
        let neighbours = &mut self.neighbours[triangle as usize];
        if let Some(at) = neighbours.iter().position(|&it| it == was) {
            neighbours[at] = now;
        }
    }
}

/// Whether a place on the line from one place to another lies ahead of the first, towards the second.
fn is_ahead(start: (f64, f64), end: (f64, f64), place: (f64, f64)) -> bool {
    (place.0 - start.0) * (end.0 - start.0) + (place.1 - start.1) * (end.1 - start.1) > 0.0
}

#[cfg(test)]
mod tests {
    use super::super::tests::{go_on, scattered};
    use super::*;

    /// Whether every triangle turns counter-clockwise and has three neighbours that have it as theirs, and every edge but a
    /// line kept has no point inside the circle of a triangle beside it.
    fn is_constrained_delaunay(mesh: &Mesh) -> bool {
        (0..mesh.corners.len() as u32).all(|triangle| {
            let corners = mesh.corners[triangle as usize];
            if corners.contains(&GHOST) {
                return true;
            }
            let [a, b, c] = corners.map(|it| mesh.place(it));
            let linked = (mesh.neighbours[triangle as usize].iter())
                .all(|&other| mesh.neighbours[other as usize].contains(&triangle));
            linked
                && orient(a, b, c) > 0.0
                && (0..3).all(|corner| {
                    mesh.is_kept(triangle, corner) || !mesh.is_illegal(triangle, corner)
                })
        })
    }

    #[test]
    fn lines_across_scattered_points_become_edges_and_the_other_edges_stay_delaunay() {
        let places = scattered(300, 5);
        let mut mesh = Mesh::new(places.clone(), &mut go_on()).unwrap();
        let triangles = mesh.triangles().count();
        // From point to point in the order of their eastings: long lines that cross many edges, and never one another.
        let mut order: Vec<u32> = (0..places.len() as u32).collect();
        order.sort_by(|&a, &b| places[a as usize].0.total_cmp(&places[b as usize].0));
        let lines: Vec<(u32, u32)> = order.windows(2).map(|pair| (pair[0], pair[1])).collect();
        mesh.keep(&lines, &mut go_on()).unwrap();
        assert!(is_constrained_delaunay(&mesh));
        assert_eq!(mesh.triangles().count(), triangles);
        for &(from, to) in &lines {
            let (triangle, corner) = mesh.edge(from, to).unwrap();
            let other = mesh.neighbours[triangle as usize][corner];
            let theirs = (mesh.corners[other as usize].iter())
                .position(|&it| it != from && it != to)
                .unwrap();
            assert!(mesh.is_kept(triangle, corner) && mesh.is_kept(other, theirs));
        }
        // Without them, the triangulation is Delaunay, and different.
        let mut plain = Mesh::new(places, &mut go_on()).unwrap();
        plain.find_corners();
        let missing = (lines.iter()).filter(|&&(from, to)| plain.edge(from, to).is_none());
        // 256 of the 299.
        assert!(missing.count() > lines.len() / 2);
    }

    #[test]
    fn a_line_through_points_is_kept_as_its_pieces_and_one_across_a_line_kept_is_refused() {
        let grid: Vec<(f64, f64)> = (0..5)
            .flat_map(|row| (0..5).map(move |column| (f64::from(column), f64::from(row))))
            .collect();
        let mut mesh = Mesh::new(grid, &mut go_on()).unwrap();
        // The two diagonals cross at the point in the middle.
        mesh.keep(&[(0, 24), (20, 4)], &mut go_on()).unwrap();
        assert!(is_constrained_delaunay(&mesh));
        for (from, to) in [
            (0, 6),
            (6, 12),
            (12, 18),
            (18, 24),
            (20, 16),
            (16, 12),
            (12, 8),
            (8, 4),
        ] {
            let (triangle, corner) = mesh.edge(from, to).unwrap();
            assert!(mesh.is_kept(triangle, corner), "{from} to {to}");
        }
        assert!(mesh.edge(0, 24).is_none());

        let square = vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let mut mesh = Mesh::new(square, &mut go_on()).unwrap();
        let error = mesh.keep(&[(0, 2), (1, 3)], &mut go_on()).unwrap_err();
        assert_eq!(
            error.to_string(),
            "lines cross near 5, 5 where they cannot both be kept as edges of the triangles"
        );
        // A circle through the four: either diagonal is Delaunay, and the one kept is the edge.
        let mut mesh = Mesh::new(
            vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
            &mut go_on(),
        )
        .unwrap();
        mesh.keep(&[(1, 3)], &mut go_on()).unwrap();
        mesh.keep(&[(1, 3)], &mut go_on()).unwrap();
        assert!(mesh.edge(1, 3).is_some() && mesh.edge(0, 2).is_none());
    }
}
