//! Opens the rasters that the commands read.

use std::path::Path;

use geotiffy_core::{Raster, Result};

use crate::output::note;

pub fn open(path: impl AsRef<Path>) -> Result<Raster> {
    open_layer(path, None)
}

/// Says which files of a folder of tiles are not part of the raster: a result without them is one of less than was asked for.
pub fn open_layer(path: impl AsRef<Path>, layer: Option<&str>) -> Result<Raster> {
    let raster = Raster::open_layer(path, layer)?;
    for left_out in raster
        .tiled()
        .into_iter()
        .flat_map(|tiles| tiles.left_out())
    {
        let path = left_out.path.display();
        note(format_args!("{path} is left out: {}", left_out.reason));
    }
    Ok(raster)
}
