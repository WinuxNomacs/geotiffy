//! Map tiles in one file, a database, opened as a raster: its finest level, with the others as overviews.

use std::path::Path;

use gdal::{Dataset, GdalOpenFlags};

use crate::basemap::FINEST_LEVEL;
use crate::database::Database;
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::features::refuse_unwritten_changes;

const NO_TILES: &str = "it holds no map tiles";

/// Opens one, and says what its tiles are compressed with.
pub(crate) fn open(path: &Path) -> Result<(Dataset, Option<&'static str>)> {
    refuse_unwritten_changes(path)?;
    let about = About::read(path)?;
    // GDAL gives no reason for these.
    if about.format.as_deref() == Some("pbf") {
        return Err(Error::new(
            "its tiles hold shapes, and only those that hold pictures can be opened",
        ));
    }
    let Some((_, finest)) = about.levels else {
        return Err(Error::new(NO_TILES));
    };
    if !(0..=i64::from(FINEST_LEVEL)).contains(&finest) {
        return Err(Error::new(format!(
            "it has tiles of level {finest}, and {FINEST_LEVEL} is the finest that can be opened"
        )));
    }
    let opened = engine::open_read_only(path, GdalOpenFlags::GDAL_OF_RASTER, &["MBTiles"], &[])?;
    let dataset = opened.ok_or_else(|| {
        Error::new("GDAL cannot open it: it covers too much for the level of its tiles")
    })?;
    let (width, height) = dataset.raster_size();
    if dataset.raster_count() == 0 || width == 0 || height == 0 {
        return Err(Error::new("the place that it gives for its tiles is empty"));
    }
    let compression = match about.format.as_deref() {
        Some("jpg" | "jpeg") => Some("JPEG"),
        Some("png") => Some("PNG"),
        Some("webp") => Some("WEBP"),
        _ => None,
    };
    Ok((dataset, compression))
}

/// The most steps of SQLite to look for the levels of a file. Even one without an index takes a few for each of its tiles.
const MOST_STEPS: i32 = 300_000_000;

struct About {
    format: Option<String>,
    /// The coarsest and the finest that have a tile.
    levels: Option<(i64, i64)>,
}

impl About {
    fn read(path: &Path) -> Result<About> {
        let database = Database::read(path)?;
        database.give_up_after(MOST_STEPS);
        let mut tables = database.prepare(
            "SELECT count(*) FROM sqlite_master WHERE type IN ('table', 'view') AND name IN ('tiles', 'metadata')",
        )?;
        let found = tables.first(&[])?.and_then(|row| row.whole(0));
        if found != Some(2) {
            return Err(Error::new(NO_TILES));
        }
        // GDAL reads all of them on a connection of its own, which has no limit.
        database
            .prepare("SELECT count(*) FROM metadata")?
            .first(&[])?;
        let mut format = database.prepare("SELECT value FROM metadata WHERE name = 'format'")?;
        let format = format.first(&[])?.and_then(|row| row.text(0));
        // Each is found in the index at once, which one statement for both is not.
        let level = |which: &str| -> Result<Option<i64>> {
            let mut statement =
                database.prepare(&format!("SELECT {which}(zoom_level) FROM tiles"))?;
            Ok(statement.first(&[])?.and_then(|row| row.whole(0)))
        };
        Ok(About {
            format: format.map(|format| printable(&format).to_lowercase()),
            levels: level("min")?.zip(level("max")?),
        })
    }
}
