//! Streams: the cells that drain at least a given area, as lines from one join to the next, each with its order (Strahler,
//! 1957): 1 for a stream that nothing joins, and where two of the same order meet, one more.
//!
//! Each tile traces the pieces of streams within it. A piece starts where a stream begins, where two meet, or where one comes
//! in from another tile, and ends where it meets another, leaves the tile or leaves the layer. The orders are worked out on
//! the pieces of the whole layer, which are far fewer than its cells, and the pieces between two joins become one line.

use std::collections::HashMap;

use super::directions::NO_DATA;
use super::drained::{Target, target};
use super::layout::{AROUND, ring_cell, ring_index};
use crate::error::{Error, Result};
use crate::raster::Window;

/// A piece of a stream within one tile.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    /// Its first cell, in the layer.
    pub(crate) start: u64,
    /// The cell in the layer of the piece it runs into: where it meets another, or the first in the next tile. `None` where
    /// it leaves the layer.
    pub(crate) end: Option<u64>,
    /// Whether it carries on a stream from another tile, which nothing else joins there.
    pub(crate) continues: bool,
    /// How long it is, with the step into the piece it runs into.
    pub(crate) length: f64,
    /// What drains through its last cell.
    pub(crate) drains: f64,
    pub(crate) tile: u32,
    /// Where its cells lie among those that its tile keeps, and how many there are.
    pub(crate) first: u32,
    pub(crate) count: u32,
}

/// The pieces of streams in a tile, and their cells in it, one piece after the other. `from_outside` counts, for each cell
/// along the edge of the tile, the streams that run into it from other tiles; `lengths` holds the lengths of the steps
/// across and down, row by row.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pieces(
    directions: &[u8],
    gathered: &[f64],
    window: Window,
    layer_width: usize,
    tile: usize,
    least: f64,
    from_outside: &[u8],
    lengths: &[(f64, f64)],
) -> (Vec<Piece>, Vec<u32>) {
    let (width, height) = (window.width, window.height);
    let count = width * height;
    let is_stream = |cell: usize| directions[cell] != NO_DATA && gathered[cell] >= least;
    let in_layer = |x: usize, y: usize| ((window.y + y) * layer_width + window.x + x) as u64;
    // How many streams run into each cell, and how many of them from within the tile.
    let mut joined = vec![0u8; count];
    let mut within = vec![0u8; count];
    for (cell, &direction) in directions.iter().enumerate() {
        if !is_stream(cell) {
            continue;
        }
        if let Target::Inside(next) = target(cell, direction, width, height) {
            joined[next] += 1;
            within[next] += 1;
        }
    }
    for (index, &streams) in from_outside.iter().enumerate() {
        let (x, y) = ring_cell(index, width, height);
        joined[y * width + x] += streams;
    }
    let mut pieces = Vec::new();
    let mut cells = Vec::new();
    for start in 0..count {
        // A cell that one stream from within the tile runs into lies in the middle of a piece.
        if !is_stream(start) || joined[start] == 1 && within[start] == 1 {
            continue;
        }
        let first = cells.len() as u32;
        let mut cell = start;
        let mut length = 0.0;
        let end = loop {
            cells.push(cell as u32);
            let direction = directions[cell];
            let (x, y) = (cell % width, cell / width);
            let step = match direction.trailing_zeros() as usize {
                way if way < 8 => {
                    let (across, down) = lengths[y];
                    match AROUND[way] {
                        (_, 0) => across,
                        (0, _) => down,
                        _ => across.hypot(down),
                    }
                }
                _ => 0.0,
            };
            match target(cell, direction, width, height) {
                Target::Inside(next) => {
                    length += step;
                    debug_assert!(is_stream(next), "what a stream runs into drains more");
                    if joined[next] >= 2 {
                        break Some(in_layer(next % width, next / width));
                    }
                    cell = next;
                }
                Target::Beyond => {
                    length += step;
                    let (right, down) = AROUND[direction.trailing_zeros() as usize];
                    let x = (window.x + x).wrapping_add_signed(right);
                    let y = (window.y + y).wrapping_add_signed(down);
                    debug_assert!(
                        ring_index((cell % width, cell / width), width, height).is_some()
                    );
                    break Some((y * layer_width + x) as u64);
                }
                Target::Nowhere => break None,
            }
        };
        let (x, y) = (start % width, start / width);
        pieces.push(Piece {
            start: in_layer(x, y),
            end,
            continues: joined[start] == 1 && within[start] == 0,
            length,
            drains: gathered[cell],
            tile: tile as u32,
            first,
            count: cells.len() as u32 - first,
        });
    }
    (pieces, cells)
}

/// A stream from one join to the next.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Link {
    pub(crate) order: u32,
    /// What drains through its last cell.
    pub(crate) drains: f64,
    pub(crate) length: f64,
    /// Where its cells lie among those of all lines, and how many there are.
    pub(crate) first: u64,
    pub(crate) count: u64,
}

/// The lines of the streams, and where the cells of each piece go among theirs: for each piece, the first place. A line that
/// runs into a join ends at the cell where it meets the others, the first of the next line: those cells are listed apart.
pub(crate) struct Network {
    pub(crate) links: Vec<Link>,
    pub(crate) places: Vec<u64>,
    /// A place, and the cell of the layer that goes there.
    pub(crate) joins: Vec<(u64, u64)>,
    pub(crate) cells: u64,
}

/// Puts the pieces of the whole layer together.
pub(crate) fn network(pieces: &[Piece]) -> Result<Network> {
    let broken = || Error::new("the streams are not joined up across the tiles");
    let index: HashMap<u64, usize> = (pieces.iter().enumerate())
        .map(|(at, piece)| (piece.start, at))
        .collect();
    let mut down = Vec::with_capacity(pieces.len());
    for piece in pieces {
        down.push(match piece.end {
            Some(end) => Some(*index.get(&end).ok_or_else(broken)?),
            None => None,
        });
    }
    // The orders, from the first pieces of streams down.
    let mut waiting_for = vec![0u32; pieces.len()];
    for &next in down.iter().flatten() {
        waiting_for[next] += 1;
    }
    let mut orders = vec![0u32; pieces.len()];
    // The highest order that runs into each piece, and how many of that order do.
    let mut highest = vec![(0u32, 0u32); pieces.len()];
    let mut ready: Vec<usize> = (0..pieces.len())
        .filter(|&at| waiting_for[at] == 0)
        .collect();
    let mut done = 0;
    while let Some(at) = ready.pop() {
        done += 1;
        let (order, many) = highest[at];
        orders[at] = match (order, many) {
            (0, _) => 1,
            (order, 1) => order,
            (order, _) => order + 1,
        };
        if let Some(next) = down[at] {
            let (order, many) = &mut highest[next];
            match orders[at].cmp(order) {
                std::cmp::Ordering::Greater => (*order, *many) = (orders[at], 1),
                std::cmp::Ordering::Equal => *many += 1,
                std::cmp::Ordering::Less => {}
            }
            waiting_for[next] -= 1;
            if waiting_for[next] == 0 {
                ready.push(next);
            }
        }
    }
    if done != pieces.len() {
        return Err(Error::new("the streams run in a circle"));
    }
    // The lines, in the order of the cells they begin at.
    let mut heads: Vec<usize> = (0..pieces.len())
        .filter(|&at| !pieces[at].continues)
        .collect();
    heads.sort_unstable_by_key(|&at| pieces[at].start);
    let mut places = vec![u64::MAX; pieces.len()];
    let mut links = Vec::with_capacity(heads.len());
    let mut joins = Vec::new();
    let mut cells = 0u64;
    for head in heads {
        let first = cells;
        let (mut length, mut at) = (0.0, head);
        loop {
            places[at] = cells;
            cells += u64::from(pieces[at].count);
            length += pieces[at].length;
            match down[at] {
                Some(next) if pieces[next].continues => at = next,
                _ => break,
            }
        }
        if let Some(end) = pieces[at].end {
            joins.push((cells, end));
            cells += 1;
        }
        links.push(Link {
            order: orders[head],
            drains: pieces[at].drains,
            length,
            first,
            count: cells - first,
        });
    }
    if places.contains(&u64::MAX) {
        return Err(broken());
    }
    Ok(Network {
        links,
        places,
        joins,
        cells,
    })
}
