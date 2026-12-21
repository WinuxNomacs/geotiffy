//! Polygons cut into triangles, for the 3D view: ear clipping of our own, since files are untrusted and the crates that do
//! it have `unsafe` code with open issues. Holes are first joined to the outline by a cut, from the one that reaches
//! furthest east. Every loop ends: a polygon that cannot be cut whole, as one that crosses itself can be, gives `None`.

type Place = (f64, f64);

/// The triangles of a polygon, counter-clockwise: three indices each into its corners, those of the outline first and
/// then those of each hole, in the order given. A ring may end where it begins, and may repeat a corner. No triangles when
/// it has no area, and `None` when it cannot be cut whole, or a corner is not a number.
pub(crate) fn triangles(rings: &[&[Place]]) -> Option<Vec<[u32; 3]>> {
    let corners: Vec<Place> = rings.iter().flat_map(|ring| ring.iter().copied()).collect();
    if corners.len() >= u32::MAX as usize
        || !(corners.iter()).all(|(x, y)| x.is_finite() && y.is_finite())
    {
        return None;
    }
    // Each ring as indices into all corners, without its closing corner and without a corner repeated next to itself.
    let mut loops = Vec::new();
    let mut first = 0;
    for ring in rings {
        let mut kept: Vec<u32> = Vec::with_capacity(ring.len());
        for index in first..first + ring.len() {
            if kept
                .last()
                .is_none_or(|&last| corners[last as usize] != corners[index])
            {
                kept.push(index as u32);
            }
        }
        while kept.len() > 1 && corners[kept[0] as usize] == corners[kept[kept.len() - 1] as usize]
        {
            kept.pop();
        }
        first += ring.len();
        loops.push(kept);
    }
    let Some((outline, holes)) = loops.split_first_mut() else {
        return Some(Vec::new());
    };
    if outline.len() < 3 {
        return Some(Vec::new());
    }
    // The outline turns counter-clockwise, and its holes clockwise.
    if twice_area(&corners, outline) < 0.0 {
        outline.reverse();
    }
    let mut holes: Vec<Vec<u32>> = (holes.iter_mut())
        .filter(|hole| hole.len() >= 3)
        .map(|hole| {
            if twice_area(&corners, hole) > 0.0 {
                hole.reverse();
            }
            std::mem::take(hole)
        })
        .collect();
    let east = |ring: &Vec<u32>| {
        (ring.iter()).fold(f64::NEG_INFINITY, |most, &corner| {
            most.max(corners[corner as usize].0)
        })
    };
    holes.sort_by(|one, other| east(other).total_cmp(&east(one)));
    let mut polygon = outline.clone();
    for hole in &holes {
        polygon = join(&corners, &polygon, hole)?;
    }
    clip(&corners, &polygon)
}

/// Twice the area that a ring encloses: more than 0 when it turns counter-clockwise.
fn twice_area(corners: &[Place], ring: &[u32]) -> f64 {
    let at = |index: usize| corners[ring[index % ring.len()] as usize];
    (0..ring.len())
        .map(|index| {
            // From the first corner, so that large coordinates keep their precision.
            let (one, other, origin) = (at(index), at(index + 1), at(0));
            (one.0 - origin.0) * (other.1 - origin.1) - (other.0 - origin.0) * (one.1 - origin.1)
        })
        .sum()
}

/// More than 0 when the way from `a` through `b` to `c` turns left.
fn turn(a: Place, b: Place, c: Place) -> f64 {
    (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)
}

/// Whether `p` lies in the counter-clockwise triangle, or on its sides.
fn is_inside(a: Place, b: Place, c: Place, p: Place) -> bool {
    turn(a, b, p) >= 0.0 && turn(b, c, p) >= 0.0 && turn(c, a, p) >= 0.0
}

/// The polygon with a hole joined to it by a cut, there and back, from the hole's corner furthest east to a corner of the
/// polygon that it sees: the polygon goes into the hole, around it, and back out along the same cut.
fn join(corners: &[Place], polygon: &[u32], hole: &[u32]) -> Option<Vec<u32>> {
    let at = |corner: u32| corners[corner as usize];
    let (start, &m) = (hole.iter().enumerate())
        .max_by(|(_, one), (_, other)| at(**one).0.total_cmp(&at(**other).0))?;
    let from = at(m);
    let count = polygon.len();
    // The nearest side of the polygon that a line going east from that corner meets, and where.
    let mut nearest: Option<(f64, usize)> = None;
    for index in 0..count {
        let (a, b) = (at(polygon[index]), at(polygon[(index + 1) % count]));
        if (a.1 > from.1) == (b.1 > from.1) && a.1 != from.1 && b.1 != from.1 {
            continue;
        }
        let x = match a.1 == b.1 {
            // Along the line: its end nearer to the corner, if it is east of it.
            true if a.1 == from.1 => a.0.min(b.0).max(from.0),
            true => continue,
            false => a.0 + (from.1 - a.1) * (b.0 - a.0) / (b.1 - a.1),
        };
        if x >= from.0 && nearest.is_none_or(|(least, _)| x < least) {
            nearest = Some((x, index));
        }
    }
    let (x, side) = nearest?;
    let met = (x, from.1);
    let (one, other) = (side, (side + 1) % count);
    // Where the line meets a corner, that corner is seen. Otherwise the end of the side further east is, unless corners
    // that turn inwards lie in the triangle between the three: then the one at the least angle to the line is.
    let mut seen = match () {
        _ if at(polygon[one]) == met => one,
        _ if at(polygon[other]) == met => other,
        _ if at(polygon[one]).0 > at(polygon[other]).0 => one,
        _ => other,
    };
    let end = at(polygon[seen]);
    if end != met {
        let (a, b, c) = match from.1 < end.1 {
            true => (from, met, end),
            false => (from, end, met),
        };
        let mut best: Option<(f64, f64)> = None;
        for index in 0..count {
            let p = at(polygon[index]);
            let (before, after) = (
                at(polygon[(index + count - 1) % count]),
                at(polygon[(index + 1) % count]),
            );
            if p == from || turn(before, p, after) > 0.0 || !is_inside(a, b, c, p) {
                continue;
            }
            let (dx, dy) = (p.0 - from.0, p.1 - from.1);
            let angle = dy.abs() / dx.max(f64::MIN_POSITIVE);
            let distance = dx * dx + dy * dy;
            if dx > 0.0 && best.is_none_or(|best| (angle, distance) < best) {
                best = Some((angle, distance));
                seen = index;
            }
        }
    }
    let mut joined = Vec::with_capacity(count + hole.len() + 2);
    joined.extend_from_slice(&polygon[..=seen]);
    joined.extend((0..=hole.len()).map(|step| hole[(start + step) % hole.len()]));
    joined.push(polygon[seen]);
    joined.extend_from_slice(&polygon[seen + 1..]);
    Some(joined)
}

/// Cuts ears off a counter-clockwise ring until a triangle is left: corners whose triangle with their neighbours holds no
/// corner that turns inwards. Corners are found in a grid of cells over the ring, so a large ring costs no more than its
/// ears do.
fn clip(corners: &[Place], polygon: &[u32]) -> Option<Vec<[u32; 3]>> {
    let count = polygon.len();
    let at = |node: usize| corners[polygon[node] as usize];
    let mut next: Vec<usize> = (1..=count).map(|node| node % count).collect();
    let mut previous: Vec<usize> = (0..count).map(|node| (node + count - 1) % count).collect();
    let mut is_left = vec![true; count];
    let grid = Grid::new((0..count).map(at));
    let mut left = count;
    let mut triangles = Vec::with_capacity(count.saturating_sub(2));
    let is_ear = |node: usize, previous: &[usize], next: &[usize], is_left: &[bool]| {
        let (a, b, c) = (at(previous[node]), at(node), at(next[node]));
        if turn(a, b, c) <= 0.0 {
            return false;
        }
        let low = (a.0.min(b.0).min(c.0), a.1.min(b.1).min(c.1));
        let high = (a.0.max(b.0).max(c.0), a.1.max(b.1).max(c.1));
        !grid.within(low, high).any(|other| {
            if !is_left[other] || other == node || other == previous[node] || other == next[node] {
                return false;
            }
            let p = at(other);
            p != a && is_inside(a, b, c, p) && turn(at(previous[other]), p, at(next[other])) <= 0.0
        })
    };
    let mut node = 0;
    let mut since_cut = 0;
    while left > 3 {
        if is_ear(node, &previous, &next, &is_left) {
            let (before, after) = (previous[node], next[node]);
            triangles.push([polygon[before], polygon[node], polygon[after]]);
            next[before] = after;
            previous[after] = before;
            is_left[node] = false;
            left -= 1;
            node = next[after];
            since_cut = 0;
            continue;
        }
        node = next[node];
        since_cut += 1;
        if since_cut < left {
            continue;
        }
        // Once around without an ear: corners in a straight line, or on the same place as the next, are left out, and
        // without any the ring cannot be cut.
        let mut is_changed = false;
        let mut at_node = node;
        let around = left;
        for _ in 0..around {
            let (before, after) = (previous[at_node], next[at_node]);
            if left > 3
                && (turn(at(before), at(at_node), at(after)) == 0.0 || at(at_node) == at(after))
            {
                next[before] = after;
                previous[after] = before;
                is_left[at_node] = false;
                left -= 1;
                is_changed = true;
                at_node = after;
            } else {
                at_node = next[at_node];
            }
        }
        if !is_changed {
            return None;
        }
        node = at_node;
        since_cut = 0;
    }
    if left == 3 {
        let (before, after) = (previous[node], next[node]);
        if turn(at(before), at(node), at(after)) > 0.0 {
            triangles.push([polygon[before], polygon[node], polygon[after]]);
        }
    }
    Some(triangles)
}

/// The corners of a ring in cells, about as many cells as corners.
struct Grid {
    low: Place,
    cell: Place,
    side: usize,
    cells: Vec<Vec<usize>>,
}

impl Grid {
    fn new(places: impl Iterator<Item = Place> + Clone) -> Self {
        let count = places.clone().count().max(1);
        let (mut low, mut high) = (
            (f64::INFINITY, f64::INFINITY),
            (f64::NEG_INFINITY, f64::NEG_INFINITY),
        );
        for (x, y) in places.clone() {
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x), high.1.max(y));
        }
        let side = ((count as f64).sqrt().ceil() as usize).clamp(1, 1024);
        let cell = (
            ((high.0 - low.0) / side as f64).max(f64::MIN_POSITIVE),
            ((high.1 - low.1) / side as f64).max(f64::MIN_POSITIVE),
        );
        let mut grid = Grid {
            low,
            cell,
            side,
            cells: vec![Vec::new(); side * side],
        };
        for (node, place) in places.enumerate() {
            let (column, row) = grid.cell_of(place);
            grid.cells[row * side + column].push(node);
        }
        grid
    }

    fn cell_of(&self, (x, y): Place) -> (usize, usize) {
        let along = |at: f64, low: f64, cell: f64| {
            (((at - low) / cell).floor().max(0.0) as usize).min(self.side - 1)
        };
        (
            along(x, self.low.0, self.cell.0),
            along(y, self.low.1, self.cell.1),
        )
    }

    /// The corners in the cells that a box touches.
    fn within(&self, low: Place, high: Place) -> impl Iterator<Item = usize> + '_ {
        let (first, last) = (self.cell_of(low), self.cell_of(high));
        (first.1..=last.1).flat_map(move |row| {
            (first.0..=last.0)
                .flat_map(move |column| self.cells[row * self.side + column].iter().copied())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a place lies inside the rings, counted from how many sides a line from it to the east crosses.
    fn is_within(rings: &[&[Place]], (x, y): Place) -> bool {
        let mut is_within = false;
        for ring in rings {
            for index in 0..ring.len() {
                let (a, b) = (ring[index], ring[(index + 1) % ring.len()]);
                if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1) {
                    is_within = !is_within;
                }
            }
        }
        is_within
    }

    /// How many triangles a polygon is cut into, once it is checked that they turn counter-clockwise, lie inside it and
    /// cover its area.
    fn covers(rings: &[&[Place]], area: f64) -> usize {
        let corners: Vec<Place> = rings.iter().flat_map(|ring| ring.iter().copied()).collect();
        let found = triangles(rings).expect("cut whole");
        let mut total = 0.0;
        for [a, b, c] in &found {
            let [a, b, c] = [a, b, c].map(|index| corners[*index as usize]);
            let twice = turn(a, b, c);
            assert!(twice > 0.0, "{a:?} {b:?} {c:?} turns clockwise");
            total += twice / 2.0;
            let middle = ((a.0 + b.0 + c.0) / 3.0, (a.1 + b.1 + c.1) / 3.0);
            // Checked for all but the largest, which it would slow down.
            assert!(
                corners.len() > 1_000 || is_within(rings, middle),
                "{middle:?} is outside"
            );
        }
        assert!(
            (total - area).abs() <= 1e-9 * area.max(1.0),
            "{total} for {area}"
        );
        found.len()
    }

    fn square(west: f64, south: f64, side: f64) -> Vec<Place> {
        vec![
            (west, south),
            (west + side, south),
            (west + side, south + side),
            (west, south + side),
        ]
    }

    #[test]
    fn a_polygon_is_cut_into_triangles_that_cover_it_whichever_way_it_turns() {
        assert_eq!(covers(&[&square(500_000.0, 4_980_000.0, 10.0)], 100.0), 2);
        // Clockwise, and closed with its first corner again, with a corner repeated.
        let mut ring = square(0.0, 0.0, 4.0);
        ring.reverse();
        ring.insert(2, ring[1]);
        ring.push(ring[0]);
        assert_eq!(covers(&[&ring], 16.0), 2);
        // An L and a comb, which turn inwards.
        let l = [
            (0.0, 0.0),
            (3.0, 0.0),
            (3.0, 1.0),
            (1.0, 1.0),
            (1.0, 3.0),
            (0.0, 3.0),
        ];
        assert_eq!(covers(&[&l], 5.0), 4);
        // A bar along the bottom with five teeth up from it, each 1 wide and 4 high.
        let mut comb = vec![(0.0, 0.0), (9.0, 0.0)];
        for tooth in (0..5).rev() {
            let x = f64::from(tooth) * 2.0;
            comb.extend([(x + 1.0, 5.0), (x, 5.0)]);
            if tooth > 0 {
                comb.extend([(x, 1.0), (x - 1.0, 1.0)]);
            }
        }
        assert_eq!(covers(&[&comb], 29.0), comb.len() - 2);
    }

    #[test]
    fn holes_are_left_out_of_the_triangles() {
        let outline = square(0.0, 0.0, 10.0);
        let mut one = square(2.0, 2.0, 2.0);
        // Given counter-clockwise like the outline, and closed.
        one.push(one[0]);
        let mut other = square(6.0, 5.0, 3.0);
        other.reverse();
        covers(&[&outline, &one, &other], 100.0 - 4.0 - 9.0);
        // Two holes, the one to the west given first, whose cut goes east through the other unless that one is joined first.
        let west = [(1.0, 4.0), (3.0, 5.0), (1.0, 6.0)];
        covers(
            &[&outline, &west, &square(6.0, 3.0, 3.0)],
            100.0 - 2.0 - 9.0,
        );
        // A hole whose corner furthest east lies level with a corner of the outline.
        let diamond = [(0.0, 5.0), (5.0, 0.0), (10.0, 5.0), (5.0, 10.0)];
        let hole = [(4.0, 5.0), (5.0, 4.0), (6.0, 5.0), (5.0, 6.0)];
        covers(&[&diamond, &hole], 50.0 - 2.0);
        // A hole that touches the outline at a corner.
        let hole = [(2.0, 1.0), (10.0, 2.0), (2.0, 3.0)];
        covers(&[&outline, &hole], 100.0 - 8.0);
        // A spike down from the top of the outline, between the hole and the corner its cut would go to without it.
        let spiked = [
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (7.0, 10.0),
            (6.0, 5.5),
            (5.0, 10.0),
            (0.0, 10.0),
        ];
        let hole = [(2.0, 4.0), (4.0, 5.0), (2.0, 6.0)];
        covers(&[&spiked, &hole], 100.0 - 4.5 - 2.0);
    }

    #[test]
    fn a_polygon_without_area_gives_no_triangles_and_one_that_cannot_be_cut_gives_none() {
        let line = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 3.0)];
        assert_eq!(triangles(&[&line]), Some(Vec::new()));
        assert_eq!(
            triangles(&[&[(0.0, 0.0), (1.0, 0.0), (0.0, 0.0)]]),
            Some(Vec::new())
        );
        assert_eq!(triangles(&[]), Some(Vec::new()));
        assert_eq!(
            triangles(&[&[(0.0, 0.0), (f64::NAN, 0.0), (1.0, 1.0)]]),
            None
        );
        // A corner in a straight line along a side gives no triangle without area.
        covers(
            &[&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)]],
            4.0,
        );
        // A hole outside the outline.
        assert_eq!(
            triangles(&[&square(0.0, 0.0, 1.0), &square(5.0, 5.0, 1.0)]),
            None
        );
    }

    #[test]
    fn any_rings_end_with_triangles_of_their_own_corners() {
        let mut seed = 11_u64;
        let mut random = move |most: f64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 11) as f64 / (1_u64 << 53) as f64 * most).floor()
        };
        let mut is_cut = 0;
        for _ in 0..2_000 {
            // Corners on a small grid, so that many repeat, line up or cross; some rings are holes, inside or not.
            let rings: Vec<Vec<Place>> = (0..1 + random(3.0) as usize)
                .map(|_| {
                    (0..random(12.0) as usize)
                        .map(|_| (random(8.0), random(8.0)))
                        .collect()
                })
                .collect();
            let rings: Vec<&[Place]> = rings.iter().map(Vec::as_slice).collect();
            let count = rings.iter().map(|ring| ring.len()).sum::<usize>() as u32;
            if let Some(found) = triangles(&rings) {
                assert!(found.iter().flatten().all(|&corner| corner < count));
                is_cut += usize::from(!found.is_empty());
            }
        }
        assert!(is_cut > 100, "{is_cut}");
        // A star of five points, which crosses itself.
        let star: Vec<Place> = (0..5)
            .map(|index| {
                let angle = f64::from(index) * 4.0 * std::f64::consts::PI / 5.0;
                (angle.cos(), angle.sin())
            })
            .collect();
        let _ = triangles(&[&star]);
    }

    #[test]
    fn large_and_jagged_polygons_are_cut_whole() {
        // Rings with corners at random distances around a middle, which every line from it crosses once.
        let mut seed = 7_u64;
        let mut random = move || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 11) as f64 / (1_u64 << 53) as f64
        };
        for count in [3, 4, 7, 50, 500, 20_000] {
            let ring: Vec<Place> = (0..count)
                .map(|index| {
                    let angle = index as f64 / count as f64 * std::f64::consts::TAU;
                    let radius = 10.0 + 90.0 * random();
                    (
                        300_000.0 + radius * angle.cos(),
                        5_000_000.0 + radius * angle.sin(),
                    )
                })
                .collect();
            let area = twice_area(&ring, &(0..count as u32).collect::<Vec<_>>()) / 2.0;
            assert_eq!(covers(&[&ring], area), count - 2, "{count}");
        }
    }
}
