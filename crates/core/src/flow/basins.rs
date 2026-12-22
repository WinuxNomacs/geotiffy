//! The land that drains to each outlet: every cell takes the number of the cell where its water leaves the layer, worked
//! out tile by tile. Along the edges of the tiles, where water ends is found on the graph between them; within each tile,
//! from the cell it runs to.

use super::drained::{Graph, Target, target};
use super::fill::NONE;
use super::layout::{Layout, ring_index};

/// Where water from a cell does not leave the layer: it has no data.
pub(crate) const NOWHERE: u64 = u64::MAX;

/// The number of a cell in the layer, row by row.
pub(crate) fn in_layer(layout: &Layout, tile: usize, cell: usize) -> u64 {
    let window = layout.window(tile);
    let (x, y) = (cell % window.width, cell / window.width);
    ((window.y + y) * layout.width + window.x + x) as u64
}

/// For each cell along the edges of the tiles, the cell of the layer where its water leaves it. `ends` holds, for each
/// tile, where water that stays in it leaves the layer, as in [`super::drained::DrainEdge`].
pub(crate) fn edge_outlets(layout: &Layout, graph: &Graph, ends: &[Vec<u32>]) -> Vec<u64> {
    let mut outlet = vec![NOWHERE; graph.onwards.len()];
    // From where water leaves the layer upwards.
    for &node in graph.order.iter().rev() {
        outlet[node] = match graph.onwards[node] {
            next if next != NONE as usize => outlet[next],
            _ => {
                let tile = graph.tile_of(node);
                match ends[tile][node - graph.starts[tile]] {
                    NONE => NOWHERE,
                    end => in_layer(layout, tile, end as usize),
                }
            }
        };
    }
    outlet
}

/// The outlets that have a basin, numbered from 1 in the order of the cells.
pub(crate) struct Outlets(pub(crate) Vec<u64>);

impl Outlets {
    /// The number of the basin of an outlet, or 0 when it has none.
    pub(crate) fn number(&self, cell: u64) -> u32 {
        match self.0.binary_search(&cell) {
            Ok(index) => index as u32 + 1,
            Err(_) => 0,
        }
    }
}

/// The number of the basin of each cell of a tile: 0 for none, and without data. `order` has each cell before the one it
/// runs to; `edge` is where water from each cell along the edge of the tile leaves the layer.
pub(crate) fn label(
    directions: &[u8],
    (width, height): (usize, usize),
    order: &[u32],
    edge: &[u64],
    outlets: &Outlets,
    in_layer: impl Fn(usize) -> u64,
) -> Vec<u32> {
    let mut labels = vec![0u32; width * height];
    for &cell in order.iter().rev() {
        let cell = cell as usize;
        labels[cell] = match target(cell, directions[cell], width, height) {
            Target::Inside(next) => labels[next],
            Target::Beyond => {
                let index = ring_index((cell % width, cell / width), width, height)
                    .expect("only a cell along the edge runs out of the tile");
                outlets.number(edge[index])
            }
            Target::Nowhere => outlets.number(in_layer(cell)),
        };
    }
    labels
}
