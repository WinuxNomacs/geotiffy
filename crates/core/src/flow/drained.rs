//! The area that drains through each cell, tile by tile, as Barnes (2017) works it out: within each tile, every cell gathers
//! its own area and that of the cells that run to it; the water that leaves a tile along its edge runs into the next, and
//! where each cell along an edge sends what it receives is known from the tile alone. A graph of those cells carries the
//! water between tiles, and each tile is then worked out again with what flows into it from outside.

use std::collections::VecDeque;

use super::directions::{NO_DATA, OUT};
use super::fill::NONE;
use super::layout::{AROUND, Layout, ring_cell, ring_index, ring_length};
use crate::error::{Error, Result};

/// Where water from a cell of a tile runs.
pub(crate) enum Target {
    Inside(usize),
    /// Into another tile.
    Beyond,
    Nowhere,
}

pub(crate) fn target(cell: usize, direction: u8, width: usize, height: usize) -> Target {
    if direction == OUT || direction == NO_DATA {
        return Target::Nowhere;
    }
    let way = direction.trailing_zeros() as usize;
    let (right, down) = AROUND[way];
    let (x, y) = (cell % width, cell / width);
    match (x.checked_add_signed(right), y.checked_add_signed(down)) {
        (Some(x), Some(y)) if x < width && y < height => Target::Inside(y * width + x),
        _ => Target::Beyond,
    }
}

/// Gathers, for each cell, its weight and those of all cells that run to it. Without data, not a number. Returns the cells
/// in an order where each comes before the one it runs to.
pub(crate) fn gather(
    directions: &[u8],
    width: usize,
    height: usize,
    weights: &mut [f64],
) -> Result<Vec<u32>> {
    let order = order(directions, width, height)?;
    for &cell in &order {
        let cell = cell as usize;
        if let Target::Inside(next) = target(cell, directions[cell], width, height) {
            weights[next] += weights[cell];
        }
    }
    for (weight, &direction) in weights.iter_mut().zip(directions) {
        if direction == NO_DATA {
            *weight = f64::NAN;
        }
    }
    Ok(order)
}

/// The cells with data, in an order where each comes before the one it runs to.
pub(crate) fn order(directions: &[u8], width: usize, height: usize) -> Result<Vec<u32>> {
    let count = width * height;
    let mut waiting_for = vec![0u8; count];
    for (cell, &direction) in directions.iter().enumerate() {
        if let Target::Inside(next) = target(cell, direction, width, height) {
            waiting_for[next] += 1;
        }
    }
    let mut order = Vec::with_capacity(count);
    let mut waiting: VecDeque<usize> = (0..count)
        .filter(|&cell| directions[cell] != NO_DATA && waiting_for[cell] == 0)
        .collect();
    while let Some(cell) = waiting.pop_front() {
        order.push(cell as u32);
        if let Target::Inside(next) = target(cell, directions[cell], width, height) {
            waiting_for[next] -= 1;
            if waiting_for[next] == 0 {
                waiting.push_back(next);
            }
        }
    }
    let with_data = directions.iter().filter(|&&it| it != NO_DATA).count();
    if order.len() != with_data {
        return Err(Error::new("the directions of flow run in a circle"));
    }
    Ok(order)
}

/// What the graph between tiles needs to know about the cells along the edge of one.
pub(crate) struct DrainEdge {
    /// For each, the cell along the edge where its water leaves the tile, or [`NONE`] when it does not.
    pub(crate) exits: Vec<u32>,
    /// What each gathers from within the tile.
    pub(crate) gathered: Vec<f64>,
    pub(crate) directions: Vec<u8>,
    /// For each that keeps its water in the tile, the cell of the tile where water leaves the layer, or [`NONE`] without data.
    pub(crate) ends: Vec<u32>,
}

pub(crate) fn drain_edge(
    directions: &[u8],
    gathered: &[f64],
    order: &[u32],
    width: usize,
    height: usize,
) -> DrainEdge {
    let mut exit = vec![NONE; width * height];
    let mut end = vec![NONE; width * height];
    for &cell in order.iter().rev() {
        let cell = cell as usize;
        (exit[cell], end[cell]) = match target(cell, directions[cell], width, height) {
            Target::Inside(next) => (exit[next], end[next]),
            Target::Beyond => {
                let index = ring_index((cell % width, cell / width), width, height)
                    .expect("only a cell along the edge runs out of the tile");
                (index as u32, NONE)
            }
            Target::Nowhere => (NONE, cell as u32),
        };
    }
    let length = ring_length(width, height);
    let cells = (0..length).map(|index| {
        let (x, y) = ring_cell(index, width, height);
        y * width + x
    });
    let cells: Vec<usize> = cells.collect();
    DrainEdge {
        exits: cells.iter().map(|&cell| exit[cell]).collect(),
        gathered: cells.iter().map(|&cell| gathered[cell]).collect(),
        directions: cells.iter().map(|&cell| directions[cell]).collect(),
        ends: cells.iter().map(|&cell| end[cell]).collect(),
    }
}

/// How water runs between the cells along the edges of the tiles.
pub(crate) struct Graph {
    /// For each tile, what flows into each cell along its edge from other tiles.
    pub(crate) inflows: Vec<Vec<f64>>,
    /// Where the first cell along the edge of each tile lies among all.
    pub(crate) starts: Vec<usize>,
    /// For each, where its water runs next: to where it leaves its tile, or from there into another; [`NONE`] when it stays.
    pub(crate) onwards: Vec<usize>,
    /// All of them, each before the one it runs to.
    pub(crate) order: Vec<usize>,
}

impl Graph {
    /// The tile that a cell along an edge belongs to.
    pub(crate) fn tile_of(&self, node: usize) -> usize {
        self.starts.partition_point(|&start| start <= node) - 1
    }
}

/// How water runs between the tiles, and what flows into each.
pub(crate) fn inflows(layout: &Layout, edges: &[DrainEdge]) -> Result<Graph> {
    let mut starts = Vec::with_capacity(edges.len());
    let mut count = 0usize;
    for edge in edges {
        starts.push(count);
        count += edge.exits.len();
    }
    // Each cell's exit within its tile, and where an exit sends its water.
    let mut onwards = vec![NONE as usize; count];
    let mut waiting_for = vec![0u32; count];
    for (tile, edge) in edges.iter().enumerate() {
        let window = layout.window(tile);
        for (index, &exit) in edge.exits.iter().enumerate() {
            let node = starts[tile] + index;
            if exit == NONE {
                continue;
            }
            if exit as usize != index {
                onwards[node] = starts[tile] + exit as usize;
                waiting_for[onwards[node]] += 1;
                continue;
            }
            let (x, y) = ring_cell(index, window.width, window.height);
            let way = edge.directions[index].trailing_zeros() as usize;
            let next = layout
                .beside((window.x + x, window.y + y), AROUND[way])
                .ok_or_else(|| {
                    Error::new("water runs out of the layer from a cell that should keep it")
                })?;
            let (other, x, y) = layout.find(next);
            let size = layout.window(other);
            let at = ring_index((x, y), size.width, size.height)
                .expect("water enters a tile along its edge");
            onwards[node] = starts[other] + at;
            waiting_for[onwards[node]] += 1;
        }
    }
    let mut from_outside = vec![0.0; count];
    let mut carried = vec![0.0; count];
    let mut is_exit = vec![false; count];
    for (tile, edge) in edges.iter().enumerate() {
        for (index, &exit) in edge.exits.iter().enumerate() {
            is_exit[starts[tile] + index] = exit as usize == index;
        }
    }
    let gathered: Vec<f64> = edges
        .iter()
        .flat_map(|edge| edge.gathered.iter().copied())
        .collect();
    let mut waiting: VecDeque<usize> = (0..count).filter(|&node| waiting_for[node] == 0).collect();
    let mut order = Vec::with_capacity(count);
    while let Some(node) = waiting.pop_front() {
        order.push(node);
        let next = onwards[node];
        if next == NONE as usize {
            continue;
        }
        if is_exit[node] {
            // Into the next tile: all that has gathered here.
            let sent = gathered[node] + carried[node];
            from_outside[next] += sent;
            carried[next] += sent;
        } else {
            // On to the exit of its tile: only what came from outside, since the tile counts its own.
            carried[next] += from_outside[node];
        }
        waiting_for[next] -= 1;
        if waiting_for[next] == 0 {
            waiting.push_back(next);
        }
    }
    if order.len() != count {
        return Err(Error::new("the directions of flow run in a circle"));
    }
    let inflows = (edges.iter().enumerate())
        .map(|(tile, edge)| from_outside[starts[tile]..starts[tile] + edge.exits.len()].to_vec())
        .collect();
    Ok(Graph {
        inflows,
        starts,
        onwards,
        order,
    })
}
