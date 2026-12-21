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
    for (label, file) in [
        ("Filled heights", &files.filled),
        ("Directions", &files.directions),
        ("Drained area", &files.drained),
    ] {
        if let Some(file) = file {
            line(label, file.display().to_string());
        }
    }
    text
}
