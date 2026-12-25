//! What names the tiles of the 3D view and of the 2D map, and what is drawn for them.

use geotiffy_core::{Area, HeightGrid, LayerId, Picture};

/// The side of a tile, in pixels.
pub const TILE: usize = 512;

/// Which picture of a layer a tile is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Look {
    /// As the map shows the layer, which every 2D view that shows it so shares.
    #[default]
    Map,
    /// For one view alone, by its number: a 3D view, which leaves out of the pictures over the ground what it shows at its
    /// heights, and takes its tiles itself.
    View(usize),
}

/// Names a tile. Those of the next higher level are twice as wide and high.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub layer: LayerId,
    pub look: Look,
    pub level: i32,
    /// Counted to the east and to the south.
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct Wanted {
    pub key: TileKey,
    pub area: Area,
    /// The band whose heights the 3D view wants with the picture, of [`geotiffy_core::CELLS`] cells.
    pub heights: Option<usize>,
}

/// Tells what was drawn before a change from what was drawn after it. Each change gets a higher number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Version {
    /// The file is opened again when this changes.
    pub file: u64,
    /// The file stays open when only this changes, with what has been read of it.
    pub style: u64,
}

pub struct Drawn {
    pub key: TileKey,
    /// Of what it was drawn from, as it was then.
    pub version: Version,
    pub result: Result<Picture, String>,
    /// When they were wanted and the picture could be drawn.
    pub heights: Option<HeightGrid>,
    /// Whether it is shown smoothed when it is enlarged.
    pub is_smooth: bool,
}
