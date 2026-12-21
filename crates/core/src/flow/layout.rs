//! How a layer is cut into tiles, and the cells along the edge of each.

use crate::raster::Window;

/// The neighbours of a cell, from the east clockwise, in the order that also numbers the directions of flow: water that runs
/// to the one at `AROUND[k]` has the direction `1 << k`.
pub(crate) const AROUND: [(isize, isize); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// The tiles of a layer, row by row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) width: usize,
    pub(crate) height: usize,
    /// The size of a whole tile. Those at the right and at the bottom can be smaller.
    pub(crate) tile: (usize, usize),
    pub(crate) columns: usize,
    pub(crate) rows: usize,
}

impl Layout {
    pub(crate) fn new(width: usize, height: usize, tile: (usize, usize)) -> Self {
        let tile = (
            tile.0.clamp(1, width.max(1)),
            tile.1.clamp(1, height.max(1)),
        );
        Layout {
            width,
            height,
            tile,
            columns: width.div_ceil(tile.0),
            rows: height.div_ceil(tile.1),
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.columns * self.rows
    }

    pub(crate) fn window(&self, tile: usize) -> Window {
        let (x, y) = (
            (tile % self.columns) * self.tile.0,
            (tile / self.columns) * self.tile.1,
        );
        Window {
            x,
            y,
            width: self.tile.0.min(self.width - x),
            height: self.tile.1.min(self.height - y),
        }
    }

    /// The tile a cell of the layer lies in, and where in it.
    pub(crate) fn find(&self, (x, y): (usize, usize)) -> (usize, usize, usize) {
        let (column, row) = (x / self.tile.0, y / self.tile.1);
        (
            row * self.columns + column,
            x % self.tile.0,
            y % self.tile.1,
        )
    }

    /// The cell next to one of the layer, unless that lies outside it.
    pub(crate) fn beside(
        &self,
        (x, y): (usize, usize),
        (right, down): (isize, isize),
    ) -> Option<(usize, usize)> {
        let x = x.checked_add_signed(right).filter(|&x| x < self.width)?;
        let y = y.checked_add_signed(down).filter(|&y| y < self.height)?;
        Some((x, y))
    }
}

/// How many cells lie along the edge of a tile.
pub(crate) fn ring_length(width: usize, height: usize) -> usize {
    match width == 1 || height == 1 {
        true => width * height,
        false => 2 * width + 2 * height - 4,
    }
}

/// Where a cell of a tile lies along its edge, clockwise from the top left one. `None` inside.
pub(crate) fn ring_index((x, y): (usize, usize), width: usize, height: usize) -> Option<usize> {
    if height == 1 {
        return Some(x);
    }
    if width == 1 {
        return Some(y);
    }
    if y == 0 {
        Some(x)
    } else if x == width - 1 {
        Some(width + y - 1)
    } else if y == height - 1 {
        Some(width + height - 1 + (width - 2 - x))
    } else if x == 0 {
        Some(2 * width + height - 2 + (height - 2 - y))
    } else {
        None
    }
}

/// The cell at a place along the edge of a tile.
pub(crate) fn ring_cell(index: usize, width: usize, height: usize) -> (usize, usize) {
    if height == 1 {
        return (index, 0);
    }
    if width == 1 {
        return (0, index);
    }
    if index < width {
        (index, 0)
    } else if index < width + height - 1 {
        (width - 1, index - width + 1)
    } else if index < 2 * width + height - 2 {
        (width - 2 - (index - (width + height - 1)), height - 1)
    } else {
        (0, height - 2 - (index - (2 * width + height - 2)))
    }
}

/// The values of the cells along the edge of a tile.
pub(crate) fn ring_of<T: Copy>(values: &[T], width: usize, height: usize) -> Vec<T> {
    (0..ring_length(width, height))
        .map(|index| {
            let (x, y) = ring_cell(index, width, height);
            values[y * width + x]
        })
        .collect()
}

/// A cell along the edge of a tile, and one next to it in another tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pair {
    /// Along the edge of its tile.
    pub(crate) index: usize,
    /// The other tile, and where the other cell lies along its edge.
    pub(crate) other: Option<(usize, usize)>,
    /// From the first cell to the other, as in [`AROUND`].
    pub(crate) way: usize,
}

/// For each cell along the edge of a tile, its neighbours in other tiles, and `other: None` for each that lies outside the
/// layer.
pub(crate) fn pairs(layout: &Layout, tile: usize) -> Vec<Pair> {
    let window = layout.window(tile);
    let mut found = Vec::new();
    for index in 0..ring_length(window.width, window.height) {
        let (x, y) = ring_cell(index, window.width, window.height);
        let cell = (window.x + x, window.y + y);
        for (way, &step) in AROUND.iter().enumerate() {
            match layout.beside(cell, step) {
                None => found.push(Pair {
                    index,
                    other: None,
                    way,
                }),
                Some(next) => {
                    let (other, x, y) = layout.find(next);
                    if other != tile {
                        let size = layout.window(other);
                        let at = ring_index((x, y), size.width, size.height)
                            .expect("a cell next to another tile lies along the edge of its own");
                        found.push(Pair {
                            index,
                            other: Some((other, at)),
                            way,
                        });
                    }
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cell_along_the_edge_of_a_tile_has_one_place_there() {
        for (width, height) in [(1, 1), (1, 5), (6, 1), (2, 2), (3, 2), (5, 7)] {
            let length = ring_length(width, height);
            let mut seen = vec![false; width * height];
            for index in 0..length {
                let cell = ring_cell(index, width, height);
                assert_eq!(ring_index(cell, width, height), Some(index));
                seen[cell.1 * width + cell.0] = true;
            }
            for y in 0..height {
                for x in 0..width {
                    let on_edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
                    assert_eq!(seen[y * width + x], on_edge, "{width} x {height}: {x}, {y}");
                    assert_eq!(ring_index((x, y), width, height).is_some(), on_edge);
                }
            }
        }
    }

    #[test]
    fn cells_next_to_another_tile_are_paired_both_ways() {
        let layout = Layout::new(7, 5, (3, 2));
        assert_eq!((layout.columns, layout.rows), (3, 3));
        for tile in 0..layout.count() {
            for pair in pairs(&layout, tile) {
                let Some((other, at)) = pair.other else {
                    continue;
                };
                let back = (pairs(&layout, other).into_iter()).find(|it| {
                    it.index == at
                        && it.other == Some((tile, pair.index))
                        && it.way == (pair.way + 4) % 8
                });
                assert!(back.is_some(), "{tile} {pair:?}");
            }
        }
    }
}
