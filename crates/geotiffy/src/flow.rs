//! The command that works out where water runs over a whole file.

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::{ArgGroup, Args};
use geotiffy_core::{Flow, FlowFiles, Raster};
use serde_json::{Value, json};

use crate::output::{self, number};
use crate::progress::Progress;

#[derive(Args)]
#[command(group(ArgGroup::new("files").multiple(true).required(true)))]
pub struct Arguments {
    /// The heights
    file: PathBuf,
    /// The band of the heights, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Write the heights with their hollows filled into this GeoTIFF file
    #[arg(long, value_name = "FILE", group = "files")]
    filled: Option<PathBuf>,
    /// Write the direction of flow from each pixel into this GeoTIFF file: 1 to the east, 2 to the south-east, and so on
    /// clockwise to 128 to the north-east, 0 where water leaves the file
    #[arg(long, value_name = "FILE", group = "files")]
    directions: Option<PathBuf>,
    /// Write the area that drains through each pixel into this GeoTIFF file, its own included
    #[arg(long, value_name = "FILE", group = "files")]
    drained: Option<PathBuf>,
    /// Write the streams as lines from one join to the next, with their order (Strahler), what drains through their last
    /// pixel and their length, into this GeoJSON, Shapefile or GeoPackage
    #[arg(long, value_name = "FILE", group = "files")]
    streams: Option<PathBuf>,
    /// The least area that streams drain, in hectares; at first that of about 1000 pixels
    #[arg(long, value_name = "HECTARES")]
    stream_area: Option<f64>,
    /// Refuse more lines of streams than this
    #[arg(long, value_name = "COUNT", default_value_t = geotiffy_core::MOST_STREAMS)]
    most_streams: usize,
    /// Write the number of the basin of each pixel into this GeoTIFF file: the land that drains to an outlet that drains at
    /// least the stream area, numbered from 1; 0, which is no data, elsewhere
    #[arg(long, value_name = "FILE", group = "files")]
    basins: Option<PathBuf>,
    /// Write a polygon around each basin, with its number, into this GeoJSON, Shapefile or GeoPackage
    #[arg(long, value_name = "FILE", group = "files")]
    basin_outlines: Option<PathBuf>,
    /// Replace those files if they exist
    #[arg(long)]
    overwrite: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let raster = Raster::open(&arguments.file)?;
    let files = FlowFiles {
        filled: arguments.filled.clone(),
        directions: arguments.directions.clone(),
        drained: arguments.drained.clone(),
        streams: arguments.streams.clone(),
        basins: arguments.basins.clone(),
        basin_outlines: arguments.basin_outlines.clone(),
        stream_area: arguments.stream_area.map(|hectares| hectares * 10_000.0),
        most_streams: Some(arguments.most_streams),
    };
    let flow = {
        let mut progress = Progress::new("Following the water");
        raster.flow(arguments.band, &files, arguments.overwrite, &mut |done| {
            progress.update(done)
        })?
    };
    let unit = (raster.info().bands.get(arguments.band - 1)).and_then(|band| band.unit.clone());
    let unit = unit.filter(|unit| !unit.is_empty());
    let path = raster.info().path.clone();
    if arguments.json {
        return output::print_json(&as_json(&flow, &path, arguments.band, &files, unit));
    }
    output::print(&describe(&flow, &files, unit.as_deref()))
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn as_json(
    flow: &Flow,
    path: &Path,
    band: usize,
    files: &FlowFiles,
    unit: Option<String>,
) -> Value {
    let name = |file: &Option<PathBuf>| file.as_ref().map(|file| file.display().to_string());
    json!({
        "file": path.display().to_string(),
        "band": band,
        "unit": unit,
        "in_metres": flow.in_metres,
        "filled": name(&files.filled),
        "directions": name(&files.directions),
        "drained": name(&files.drained),
        "raised": flow.raised,
        "deepest": number(flow.deepest),
        "largest_drained": flow.largest_drained.map(number),
        "tiles": flow.tiles,
        "streams": name(&files.streams),
        "basins": name(&files.basins),
        "basin_outlines": name(&files.basin_outlines),
        "stream_area": flow.stream_area.map(number),
        "stream_lines": flow.streams,
        "highest_order": flow.highest_order,
        "basin_count": flow.basins,
        "outline_count": flow.outlines,
    })
}

fn describe(flow: &Flow, files: &FlowFiles, unit: Option<&str>) -> String {
    let square = match flow.in_metres {
        true => "m²",
        false => "square units",
    };
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<21} {value}").expect("a String takes any text")
    };
    let deepest = match unit {
        Some(unit) => format!("{:.3} {unit}", flow.deepest),
        None => format!("{:.3}", flow.deepest),
    };
    line(
        "Filled",
        match flow.raised {
            0 => "no hollows".to_owned(),
            1 => format!("1 pixel raised, by {deepest}"),
            raised => format!("{raised} pixels raised, by at most {deepest}"),
        },
    );
    if let Some(largest) = flow.largest_drained {
        line(
            "Most drained",
            format!("{largest:.3} {square} through one pixel"),
        );
    }
    if let Some(area) = flow.stream_area {
        line("Streams drain", format!("at least {} ha", hectares(area)));
    }
    if let Some(lines) = flow.streams {
        let orders = match flow.highest_order {
            Some(highest) if highest > 1 => format!(", of orders 1 to {highest}"),
            _ => String::new(),
        };
        line("Streams", format!("{lines} lines{orders}"));
    }
    if let Some(basins) = flow.basins {
        line("Basins", basins.to_string());
    }
    for (label, file) in [
        ("Filled heights", &files.filled),
        ("Directions", &files.directions),
        ("Drained area", &files.drained),
        ("Stream lines", &files.streams),
        ("Basins file", &files.basins),
        ("Basin outlines", &files.basin_outlines),
    ] {
        if let Some(file) = file {
            line(label, file.display().to_string());
        }
    }
    text
}

/// Hectares, without digits that say nothing.
fn hectares(area: f64) -> String {
    let hectares = area / 10_000.0;
    let text = format!("{hectares:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_owned()
}
