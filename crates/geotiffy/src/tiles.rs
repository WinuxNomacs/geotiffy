use std::error::Error;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use geotiffy_core::{TileFormat, TileOptions, is_one_file};
use serde_json::json;

use crate::drawn::{DrawnFile, Opened};
use crate::output;
use crate::progress::Progress;

#[derive(Args)]
pub struct Arguments {
    #[command(flatten)]
    drawn: DrawnFile,
    /// One MBTiles file when its name ends in .mbtiles. Any other name is a new folder with a picture for each tile, as
    /// 14/8190/5449.png with rows counted from the north
    result: PathBuf,
    /// The coarsest and the finest level, such as 14-21, or a single one. Without it, from the level at which the map fits
    /// in a tile to the one that shows its finest raster as it is
    #[arg(long, value_name = "LEVELS", value_parser = levels)]
    levels: Option<RangeInclusive<u8>>,
    /// What each tile is
    #[arg(long, value_enum, default_value_t = Format::Png)]
    format: Format,
    /// How well JPEG and WebP keep the tiles, from 1 to 100. The usual is 85
    #[arg(long, value_name = "QUALITY", value_parser = clap::value_parser!(u8).range(1..=100))]
    quality: Option<u8>,
    /// The side of a tile in pixels: 512 is for screens with small ones, with lines and letters twice as large
    #[arg(long, value_name = "PIXELS", default_value = "256", value_parser = ["256", "512"])]
    tile_size: String,
    /// Replace an MBTiles file that exists. A folder that holds anything is never replaced
    #[arg(long)]
    overwrite: bool,
    /// Print what was made as JSON
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    /// See-through where the map shows nothing, and loses no detail
    Png,
    /// White where the map shows nothing. Smaller, and loses detail
    Jpeg,
    /// See-through where the map shows nothing. Smaller, and loses detail
    Webp,
}

impl From<Format> for TileFormat {
    fn from(format: Format) -> Self {
        match format {
            Format::Png => TileFormat::Png,
            Format::Jpeg => TileFormat::Jpeg,
            Format::Webp => TileFormat::WebP,
        }
    }
}

fn levels(text: &str) -> Result<RangeInclusive<u8>, String> {
    let level = |text: &str| {
        (text.trim().parse::<u8>()).map_err(|_| "give levels as 14-21, or a single one as 18")
    };
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    Ok(level(first)?..=level(last)?)
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let drawn = &arguments.drawn;
    let project = match drawn.open()? {
        Opened::Project(project) => project.as_drawn(None, drawn.theme.as_deref(), None)?.0,
        Opened::Vector(project) => *project,
        Opened::Raster(raster, style) => drawn.map_of_raster(&raster, *style)?,
    };
    let options = TileOptions {
        levels: arguments.levels.clone(),
        format: arguments.format.into(),
        is_double: arguments.tile_size == "512",
        quality: arguments.quality,
        name: None,
    };
    let saved = {
        let mut progress = Progress::new("Making map tiles");
        let on_progress = &mut |done| progress.update(done);
        project.save_tiles(
            &options,
            &arguments.result,
            arguments.overwrite,
            on_progress,
        )?
    };
    for note in &saved.notes {
        output::note(note);
    }
    if saved.is_rough {
        output::note(
            "drawn roughly, from samples, since a file is large and has no overviews. `geotiffy overviews` builds them",
        );
    }
    if arguments.json {
        let levels = saved.levels.iter();
        let levels: Vec<_> = levels
            .map(|level| json!({"level": level.level, "tiles": level.tiles}))
            .collect();
        let [west, south, east, north] = saved.bounds;
        return output::print_json(&json!({
            "file": std::path::absolute(&arguments.result)?,
            "is_folder": !is_one_file(&arguments.result),
            "levels": levels,
            "tiles": saved.tiles(),
            "bytes": saved.bytes,
            "bounds": {"west": west, "south": south, "east": east, "north": north},
        }));
    }
    let mut text = String::new();
    for level in &saved.levels {
        text += &format!("Level {}: {}\n", level.level, counted(level.tiles));
    }
    text += &format!(
        "{}, {}\n",
        counted(saved.tiles()),
        output::bytes_text(saved.bytes)
    );
    output::print(&text)
}

fn counted(tiles: u64) -> String {
    match tiles {
        1 => "1 tile".to_owned(),
        _ => format!("{tiles} tiles"),
    }
}
