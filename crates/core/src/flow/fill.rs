//! Filling the hollows of a layer tile by tile, as Barnes (2016) does: each tile is filled from its own edge with
//! Priority-Flood (Barnes, Lehman and Mulla, 2014), which also tells which cell of that edge the water of each cell runs out
//! at, and how high it must rise to pass from the water of one such cell to that of another. Those passes, and those
//! between the cells along the edges of neighbouring tiles, form a graph that is small beside the layer; flooded from what
//! lies outside the layer, it gives the level of each, and a cell is filled to the higher of that and its own fill.

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap, VecDeque};

use super::layout::{AROUND, Layout, pairs, ring_of};

/// The water that runs out of the layer, or into ground without heights.
pub(crate) const OUTSIDE: u32 = 0;
/// A cell without a height.
pub(crate) const NONE: u32 = u32::MAX;

/// A tile filled from its own edge.
pub(crate) struct Flooded {
    /// Not a number without data.
    pub(crate) fill: Vec<f64>,
    /// For each cell, the water it belongs to: [`OUTSIDE`], or from 1 on those of this tile. [`NONE`] without data.
    pub(crate) labels: Vec<u32>,
    /// How many labels of its own the tile has.
    pub(crate) count: u32,
    /// The lowest pass between two waters, each pair once.
    pub(crate) passes: Vec<(u32, u32, f64)>,
}

/// What other tiles need to know about the cells along the edge of a tile.
pub(crate) struct Edge {
    /// Their heights, which filling the tile from its edge leaves as they are. Not a number without data.
    pub(crate) heights: Vec<f64>,
    pub(crate) labels: Vec<u32>,
}

/// A cell waiting for the water, lowest first, and of those as high, the one that waited longest.
#[derive(Clone, Copy)]
struct Waiting {
    height: f64,
    order: u64,
    cell: u32,
}

impl PartialEq for Waiting {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Waiting {}

impl PartialOrd for Waiting {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Waiting {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.height.total_cmp(&other.height)).then(self.order.cmp(&other.order))
    }
}

/// The neighbours of a cell in a tile of this size.
pub(crate) fn around(
    cell: usize,
    width: usize,
    height: usize,
) -> impl Iterator<Item = (usize, usize)> {
    let (x, y) = (cell % width, cell / width);
    AROUND
        .iter()
        .enumerate()
        .filter_map(move |(way, &(right, down))| {
            let x = x.checked_add_signed(right).filter(|&x| x < width)?;
            let y = y.checked_add_signed(down).filter(|&y| y < height)?;
            Some((way, y * width + x))
        })
}

/// Fills a tile from the cells along its edge and from those next to cells without data, which belong to [`OUTSIDE`].
pub(crate) fn flood(heights: &[f64], width: usize, height: usize) -> Flooded {
    let count = width * height;
    let mut fill = heights.to_vec();
    let mut labels = vec![NONE; count];
    let mut closed = vec![false; count];
    let mut open = BinaryHeap::new();
    let mut pit = VecDeque::new();
    let mut order = 0;
    for cell in 0..count {
        if heights[cell].is_nan() {
            continue;
        }
        let (x, y) = (cell % width, cell / width);
        let on_edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
        let by_nothing = around(cell, width, height).any(|(_, next)| heights[next].is_nan());
        if by_nothing {
            labels[cell] = OUTSIDE;
        }
        if on_edge || by_nothing {
            closed[cell] = true;
            open.push(Reverse(Waiting {
                height: heights[cell],
                order,
                cell: cell as u32,
            }));
            order += 1;
        }
    }
    let mut next_label = 1;
    let mut passes: HashMap<(u32, u32), f64> = HashMap::new();
    loop {
        let cell = match pit.pop_front() {
            Some(cell) => cell,
            None => match open.pop() {
                Some(Reverse(waiting)) => waiting.cell as usize,
                None => break,
            },
        };
        let level = fill[cell];
        if labels[cell] == NONE {
            // A cell of the edge that no water has reached yet joins that of a neighbour no higher, or starts its own.
            let joined = around(cell, width, height)
                .map(|(_, next)| next)
                .find(|&next| labels[next] != NONE && fill[next] <= level);
            labels[cell] = match joined {
                Some(next) => labels[next],
                None => {
                    next_label += 1;
                    next_label - 1
                }
            };
        }
        let label = labels[cell];
        for (_, next) in around(cell, width, height) {
            if heights[next].is_nan() {
                continue;
            }
            let other = labels[next];
            if other != NONE && other != label {
                let pass = level.max(fill[next]);
                let key = (label.min(other), label.max(other));
                passes
                    .entry(key)
                    .and_modify(|lowest| *lowest = lowest.min(pass))
                    .or_insert(pass);
            }
            if closed[next] {
                continue;
            }
            closed[next] = true;
            labels[next] = label;
            if fill[next] <= level {
                fill[next] = level;
                pit.push_back(next);
            } else {
                open.push(Reverse(Waiting {
                    height: fill[next],
                    order,
                    cell: next as u32,
                }));
                order += 1;
            }
        }
    }
    Flooded {
        fill,
        labels,
        count: next_label - 1,
        passes: passes
            .into_iter()
            .map(|((a, b), pass)| (a, b, pass))
            .collect(),
    }
}

impl Flooded {
    pub(crate) fn edge(&self, heights: &[f64], width: usize, height: usize) -> Edge {
        Edge {
            heights: ring_of(heights, width, height),
            labels: ring_of(&self.labels, width, height),
        }
    }
}

/// The labels of all tiles counted together: the first of each tile comes after those of the tiles before it, and 0 is
/// [`OUTSIDE`].
pub(crate) struct Labels {
    starts: Vec<u32>,
    pub(crate) count: usize,
}

impl Labels {
    pub(crate) fn new(counts: &[u32]) -> Self {
        let mut starts = Vec::with_capacity(counts.len());
        let mut next = 1u64;
        for &count in counts {
            starts.push(next as u32);
            next += u64::from(count);
        }
        Labels {
            starts,
            count: next as usize,
        }
    }

    pub(crate) fn of(&self, tile: usize, label: u32) -> usize {
        match label {
            OUTSIDE => 0,
            label => (self.starts[tile] + label - 1) as usize,
        }
    }
}

/// The level of the water of each label, from the passes within tiles and between them: the lowest height at which it can
/// run out of the layer. [`Labels`] says which is which.
pub(crate) fn levels(
    layout: &Layout,
    edges: &[Edge],
    counts: &[u32],
    within: Vec<Vec<(u32, u32, f64)>>,
) -> (Labels, Vec<f64>) {
    let labels = Labels::new(counts);
    let mut passes: Vec<(u32, u32, f64)> = Vec::new();
    for (tile, within) in within.into_iter().enumerate() {
        for (a, b, pass) in within {
            passes.push((labels.of(tile, a) as u32, labels.of(tile, b) as u32, pass));
        }
    }
    for tile in 0..layout.count() {
        let edge = &edges[tile];
        for pair in pairs(layout, tile) {
            let height = edge.heights[pair.index];
            if height.is_nan() {
                continue;
            }
            let label = labels.of(tile, edge.labels[pair.index]) as u32;
            match pair.other {
                None => passes.push((label, 0, height)),
                Some((other, at)) => {
                    let beside = edges[other].heights[at];
                    if beside.is_nan() {
                        passes.push((label, 0, height));
                    } else if other > tile {
                        let next = labels.of(other, edges[other].labels[at]) as u32;
                        passes.push((label, next, height.max(beside)));
                    }
                }
            }
        }
    }
    // The passes of each label, one after the other.
    let mut starts = vec![0usize; labels.count + 1];
    for &(a, b, _) in &passes {
        starts[a as usize + 1] += 1;
        starts[b as usize + 1] += 1;
    }
    for index in 1..starts.len() {
        starts[index] += starts[index - 1];
    }
    let mut filled = starts.clone();
    let mut ends = vec![(0u32, 0.0f64); passes.len() * 2];
    for &(a, b, pass) in &passes {
        ends[filled[a as usize]] = (b, pass);
        filled[a as usize] += 1;
        ends[filled[b as usize]] = (a, pass);
        filled[b as usize] += 1;
    }
    drop(passes);
    let mut level = vec![f64::INFINITY; labels.count];
    let mut done = vec![false; labels.count];
    let mut open = BinaryHeap::new();
    level[0] = f64::NEG_INFINITY;
    open.push(Reverse(Waiting {
        height: f64::NEG_INFINITY,
        order: 0,
        cell: 0,
    }));
    let mut order = 1;
    while let Some(Reverse(waiting)) = open.pop() {
        let label = waiting.cell as usize;
        if done[label] {
            continue;
        }
        done[label] = true;
        for &(next, pass) in &ends[starts[label]..starts[label + 1]] {
            let next = next as usize;
            let reached = level[label].max(pass);
            if !done[next] && reached < level[next] {
                level[next] = reached;
                open.push(Reverse(Waiting {
                    height: reached,
                    order,
                    cell: next as u32,
                }));
                order += 1;
            }
        }
    }
    // Every label touches the edge of the layer or ground without heights by some way; one that did not would stay as it is.
    for level in &mut level {
        if *level == f64::INFINITY {
            *level = f64::NEG_INFINITY;
        }
    }
    (labels, level)
}
