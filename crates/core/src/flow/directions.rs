//! The direction of flow from each cell of the filled heights: to the neighbour the ground falls to most steeply (D8). On
//! level ground water runs towards lower ground and away from higher, as Barnes, Lehman and Mulla (2014) lead it, with the
//! way towards lower ground counting twice. A level stretch that reaches over the edge of a tile is led out of each tile
//! towards the part of it, in the tile beside, that lies the fewest tiles from lower ground.

use std::collections::VecDeque;

use super::fill::NONE;
use super::layout::{AROUND, Layout, pairs, ring_cell, ring_length};

/// The direction of a cell without data.
pub(crate) const NO_DATA: u8 = 255;
/// The direction of a cell that water leaves the layer from, or runs into ground without heights from.
pub(crate) const OUT: u8 = 0;

/// The heights of a tile with a frame of one cell around it, from the tiles beside it. Not a number without data and outside
/// the layer.
pub(crate) struct Framed {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) values: Vec<f64>,
}

impl Framed {
    /// `frame` gives the height of a cell of the layer next to the tile, from its place in the tile, which lies outside it.
    pub(crate) fn new(
        heights: &[f64],
        width: usize,
        height: usize,
        frame: impl Fn(isize, isize) -> f64,
    ) -> Self {
        let mut values = vec![f64::NAN; (width + 2) * (height + 2)];
        for y in -1..=height as isize {
            for x in -1..=width as isize {
                let inside = x >= 0 && y >= 0 && x < width as isize && y < height as isize;
                values[(y + 1) as usize * (width + 2) + (x + 1) as usize] = match inside {
                    true => heights[y as usize * width + x as usize],
                    false => frame(x, y),
                };
            }
        }
        Framed {
            width,
            height,
            values,
        }
    }

    fn at(&self, cell: usize, way: usize) -> f64 {
        let (x, y) = (cell % self.width, cell / self.width);
        let (right, down) = AROUND[way];
        let x = (x + 1).wrapping_add_signed(right);
        let y = (y + 1).wrapping_add_signed(down);
        self.values[y * (self.width + 2) + x]
    }

    fn of(&self, cell: usize) -> f64 {
        let (x, y) = (cell % self.width, cell / self.width);
        self.values[(y + 1) * (self.width + 2) + x + 1]
    }

    /// The neighbour in the tile, unless it lies outside.
    fn inside(&self, cell: usize, way: usize) -> Option<usize> {
        let (x, y) = (cell % self.width, cell / self.width);
        let (right, down) = AROUND[way];
        let x = x.checked_add_signed(right).filter(|&x| x < self.width)?;
        let y = y.checked_add_signed(down).filter(|&y| y < self.height)?;
        Some(y * self.width + x)
    }
}

/// The level stretches of a tile: cells with no lower neighbour that water does not leave the layer from, each in a piece
/// of those as high that touch.
pub(crate) struct Flats {
    /// For each cell, its piece, or [`NONE`].
    pub(crate) pieces: Vec<u32>,
    pub(crate) count: usize,
}

impl Flats {
    pub(crate) fn is_flat(&self, cell: usize) -> bool {
        self.pieces[cell] != NONE
    }
}

pub(crate) fn flats(framed: &Framed) -> Flats {
    let count = framed.width * framed.height;
    let mut flat = vec![false; count];
    for (cell, flat) in flat.iter_mut().enumerate() {
        let height = framed.of(cell);
        if height.is_nan() {
            continue;
        }
        let mut is_flat = true;
        for way in 0..8 {
            let next = framed.at(cell, way);
            // Water leaves the layer next to ground without heights, or runs down.
            if next.is_nan() || next < height {
                is_flat = false;
                break;
            }
        }
        *flat = is_flat;
    }
    let mut pieces = vec![NONE; count];
    let mut next_piece = 0;
    let mut waiting = Vec::new();
    for start in 0..count {
        if !flat[start] || pieces[start] != NONE {
            continue;
        }
        pieces[start] = next_piece;
        waiting.push(start);
        let height = framed.of(start);
        while let Some(cell) = waiting.pop() {
            for way in 0..8 {
                if let Some(next) = framed.inside(cell, way)
                    && flat[next]
                    && pieces[next] == NONE
                    && framed.of(next) == height
                {
                    pieces[next] = next_piece;
                    waiting.push(next);
                }
            }
        }
        next_piece += 1;
    }
    Flats {
        pieces,
        count: next_piece as usize,
    }
}

/// Whether a cell is one that water leaves a level stretch by: it has a height, is not level itself, and is as high.
fn is_low_edge(framed: &Framed, flats: &Flats, cell: usize, height: f64) -> bool {
    !flats.is_flat(cell) && framed.of(cell) == height
}

/// What the tiles beside need to know of the level stretches along the edge of a tile.
pub(crate) struct FlatEdge {
    /// The filled heights of the cells along the edge.
    pub(crate) heights: Vec<f64>,
    /// For each of them, the piece it lies in, counted only among those that reach the edge, or [`NONE`].
    pub(crate) pieces: Vec<u32>,
    /// For each such piece, whether water leaves it within the tile.
    pub(crate) drains: Vec<bool>,
}

/// The pieces along the edge, and for each piece of the tile its number among them, or [`NONE`].
pub(crate) fn flat_edge(framed: &Framed, flats: &Flats) -> (FlatEdge, Vec<u32>) {
    let (width, height) = (framed.width, framed.height);
    let mut numbers = vec![NONE; flats.count];
    let mut next = 0;
    let length = ring_length(width, height);
    let mut heights = Vec::with_capacity(length);
    let mut pieces = Vec::with_capacity(length);
    for index in 0..length {
        let (x, y) = ring_cell(index, width, height);
        let cell = y * width + x;
        heights.push(framed.of(cell));
        let piece = flats.pieces[cell];
        pieces.push(match piece {
            NONE => NONE,
            piece => {
                if numbers[piece as usize] == NONE {
                    numbers[piece as usize] = next;
                    next += 1;
                }
                numbers[piece as usize]
            }
        });
    }
    let mut drains = vec![false; next as usize];
    for cell in 0..width * height {
        let piece = flats.pieces[cell];
        if piece == NONE || numbers[piece as usize] == NONE {
            continue;
        }
        let height = framed.of(cell);
        let drains_here = (0..8).any(|way| {
            (framed.inside(cell, way)).is_some_and(|next| is_low_edge(framed, flats, next, height))
        });
        if drains_here {
            drains[numbers[piece as usize] as usize] = true;
        }
    }
    (
        FlatEdge {
            heights,
            pieces,
            drains,
        },
        numbers,
    )
}

/// For the pieces of level ground along the edges of all tiles, how many tiles' pieces water crosses before it can run
/// lower: 0 for those it leaves within their own tile or straight into a lower cell of the next. The first of each tile's
/// comes after those of the tiles before it.
pub(crate) fn crossings(layout: &Layout, edges: &[FlatEdge]) -> (Vec<usize>, Vec<u32>) {
    let mut starts = Vec::with_capacity(edges.len());
    let mut count = 0;
    for edge in edges {
        starts.push(count);
        count += edge.drains.len();
    }
    let mut steps = vec![u32::MAX; count];
    let mut links: Vec<(u32, u32)> = Vec::new();
    for tile in 0..layout.count() {
        let edge = &edges[tile];
        for (piece, &drains) in edge.drains.iter().enumerate() {
            if drains {
                steps[starts[tile] + piece] = 0;
            }
        }
        for pair in pairs(layout, tile) {
            let piece = edge.pieces[pair.index];
            let Some((other, at)) = pair.other else {
                continue;
            };
            if piece == NONE {
                continue;
            }
            let beside = &edges[other];
            if beside.heights[at] != edge.heights[pair.index] {
                continue;
            }
            let here = starts[tile] + piece as usize;
            match beside.pieces[at] {
                NONE => steps[here] = 0,
                there if other > tile => {
                    links.push((here as u32, (starts[other] + there as usize) as u32))
                }
                _ => {}
            }
        }
    }
    let mut ends = vec![Vec::new(); count];
    for (a, b) in links {
        ends[a as usize].push(b);
        ends[b as usize].push(a);
    }
    let mut waiting: VecDeque<usize> = (0..count).filter(|&piece| steps[piece] == 0).collect();
    while let Some(piece) = waiting.pop_front() {
        for &next in &ends[piece] {
            let next = next as usize;
            if steps[next] == u32::MAX {
                steps[next] = steps[piece] + 1;
                waiting.push_back(next);
            }
        }
    }
    (starts, steps)
}

/// The ways out of a tile's pieces of level ground: for cells along its edge, the neighbour in another tile that water
/// runs on to, as in [`AROUND`].
pub(crate) fn exits(
    layout: &Layout,
    edges: &[FlatEdge],
    (starts, steps): (&[usize], &[u32]),
    tile: usize,
) -> Vec<(usize, usize)> {
    let edge = &edges[tile];
    let window = layout.window(tile);
    // For each cell along the edge, the best way and how good it is: lower than the piece itself.
    let mut best: Vec<Option<(u32, usize)>> = vec![None; edge.pieces.len()];
    for pair in pairs(layout, tile) {
        let piece = edge.pieces[pair.index];
        let Some((other, at)) = pair.other else {
            continue;
        };
        if piece == NONE {
            continue;
        }
        let own = steps[starts[tile] + piece as usize];
        let beside = &edges[other];
        if beside.heights[at] != edge.heights[pair.index] {
            continue;
        }
        let there = match beside.pieces[at] {
            // Lower ground lies next to that cell.
            NONE => 0,
            there => match steps[starts[other] + there as usize] {
                u32::MAX => continue,
                steps => steps + 1,
            },
        };
        // Into lower ground at once, or to a piece nearer to it than this one.
        let is_way = match own {
            0 => beside.pieces[at] == NONE,
            own => there <= own,
        };
        if is_way && best[pair.index].is_none_or(|(found, _)| there < found) {
            best[pair.index] = Some((there, pair.way));
        }
    }
    (best.into_iter().enumerate())
        .filter_map(|(index, best)| {
            let (_, way) = best?;
            let (x, y) = ring_cell(index, window.width, window.height);
            Some((y * window.width + x, way))
        })
        .collect()
}

/// The direction of flow of each cell of a tile, as one bit for the neighbour in [`AROUND`] it runs to, [`OUT`] where water
/// leaves the layer, or [`NO_DATA`]. `lengths` gives, for each row, how long a step to the next column and to the next row
/// is. `exits` are the cells that lead level ground out of the tile, with the way.
pub(crate) fn directions(
    framed: &Framed,
    flats: &Flats,
    lengths: &[(f64, f64)],
    exits: &[(usize, usize)],
) -> Vec<u8> {
    let (width, height) = (framed.width, framed.height);
    let count = width * height;
    let mut found = vec![NO_DATA; count];
    for cell in 0..count {
        let here = framed.of(cell);
        if here.is_nan() || flats.is_flat(cell) {
            continue;
        }
        let (across, down) = lengths[cell / width];
        let diagonal = across.hypot(down);
        let mut steepest = (0.0, None);
        for way in 0..8 {
            let next = framed.at(cell, way);
            // Also where there are no heights.
            if next.is_nan() || next >= here {
                continue;
            }
            let length = match way {
                0 | 4 => across,
                2 | 6 => down,
                _ => diagonal,
            };
            let fall = (here - next) / length;
            if fall > steepest.0 {
                steepest = (fall, Some(way));
            }
        }
        found[cell] = match steepest.1 {
            Some(way) => 1 << way,
            // Nothing lower around, so ground without heights or the edge of the layer is next to it.
            None => OUT,
        };
    }
    if flats.count == 0 {
        return found;
    }
    // Towards lower ground: steps from it, over each piece.
    let mut towards = vec![u32::MAX; count];
    let mut waiting = VecDeque::new();
    for (cell, steps) in towards.iter_mut().enumerate() {
        let here = framed.of(cell);
        if here.is_nan() || flats.is_flat(cell) {
            continue;
        }
        let by_flat = (0..8).any(|way| {
            (framed.inside(cell, way))
                .is_some_and(|next| flats.is_flat(next) && framed.of(next) == here)
        });
        if by_flat {
            *steps = 0;
            waiting.push_back(cell);
        }
    }
    for &(cell, way) in exits {
        found[cell] = 1 << way;
        if towards[cell] == u32::MAX {
            towards[cell] = 1;
            waiting.push_back(cell);
        }
    }
    while let Some(cell) = waiting.pop_front() {
        let here = framed.of(cell);
        for way in 0..8 {
            if let Some(next) = framed.inside(cell, way)
                && flats.is_flat(next)
                && towards[next] == u32::MAX
                && framed.of(next) == here
            {
                towards[next] = towards[cell] + 1;
                waiting.push_back(next);
            }
        }
    }
    // Away from higher ground: steps from it, over each piece, with the most in each.
    let mut away = vec![u32::MAX; count];
    let mut highest = vec![0u32; flats.count];
    for (cell, steps) in away.iter_mut().enumerate() {
        if !flats.is_flat(cell) {
            continue;
        }
        let here = framed.of(cell);
        if (0..8).any(|way| framed.at(cell, way) > here) {
            *steps = 1;
            waiting.push_back(cell);
        }
    }
    while let Some(cell) = waiting.pop_front() {
        let piece = flats.pieces[cell] as usize;
        highest[piece] = highest[piece].max(away[cell]);
        for way in 0..8 {
            if let Some(next) = framed.inside(cell, way)
                && flats.pieces[next] == flats.pieces[cell]
                && away[next] == u32::MAX
            {
                away[next] = away[cell] + 1;
                waiting.push_back(next);
            }
        }
    }
    let mask = |cell: usize| -> i64 {
        if !flats.is_flat(cell) {
            return -1;
        }
        let towards = i64::from(towards[cell]);
        let away = match away[cell] {
            u32::MAX => 0,
            away => i64::from(highest[flats.pieces[cell] as usize] - away),
        };
        2 * towards + away
    };
    for cell in 0..count {
        if !flats.is_flat(cell) || found[cell] != NO_DATA {
            continue;
        }
        if towards[cell] == u32::MAX {
            // No way out was found, which filled heights do not have.
            found[cell] = OUT;
            continue;
        }
        let here = framed.of(cell);
        let own = mask(cell);
        let mut lowest = (own, None);
        for way in 0..8 {
            let Some(next) = framed.inside(cell, way) else {
                continue;
            };
            if framed.of(next) != here || towards[next] == u32::MAX {
                continue;
            }
            let is_same = flats.pieces[next] == flats.pieces[cell];
            if !is_same && flats.is_flat(next) {
                continue;
            }
            let value = mask(next);
            if value < lowest.0 {
                lowest = (value, Some(way));
            }
        }
        found[cell] = match lowest.1 {
            Some(way) => 1 << way,
            None => OUT,
        };
    }
    found
}
