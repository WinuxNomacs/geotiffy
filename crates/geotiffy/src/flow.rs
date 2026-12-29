//! The command that works out where water runs over a whole file, and where it runs from one place and what drains to one.

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::{ArgGroup, Args};
use geotiffy_core::{
    Crs, Downhill, Flow, FlowFiles, LEAST_DEPTH, MOST_SNAP, Outlet, PlacedRaster, Raster,
    Watershed, given_twice,
};
use serde_json::{Value, json};

use crate::convert::{epsg, refuse_loose};
use crate::output::{self, number};
use crate::progress::Progress;
use crate::sources;
use crate::water::place;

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
    /// Follow the water from this place to where it leaves the file, as easting and northing, or longitude and latitude
    #[arg(long, value_name = "X,Y", value_parser = place, allow_hyphen_values = true, group = "files")]
    path_from: Option<(f64, f64)>,
    /// Write the way of the water as a line, with its length and drop, into this GeoJSON, Shapefile or GeoPackage
    #[arg(long, value_name = "FILE", requires = "path_from")]
    path: Option<PathBuf>,
    /// Name the hollows on the way that are at least this deep, in the unit of the heights: water gathers in them first
    #[arg(long, value_name = "DEPTH", default_value_t = LEAST_DEPTH, requires = "path_from")]
    least_depth: f64,
    /// Find the land that drains to this place, as easting and northing, or longitude and latitude
    #[arg(long, value_name = "X,Y", value_parser = place, allow_hyphen_values = true, group = "files")]
    drains_to: Option<(f64, f64)>,
    /// Move that place first onto the pixel within so many pixels that most drains to
    #[arg(
        long,
        value_name = "PIXELS",
        default_value_t = 0,
        requires = "drains_to"
    )]
    snap: usize,
    /// Write a polygon around the land that drains there, with its area, into this GeoJSON, Shapefile or GeoPackage
    #[arg(long, value_name = "FILE", requires = "drains_to")]
    watershed: Option<PathBuf>,
    /// The EPSG code of the coordinate system that the places are given in, if it is another than that of the file
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    at_crs: Option<u32>,
    /// Replace those files if they exist
    #[arg(long)]
    overwrite: bool,
    /// Record in the rasters how it was made: the tool, its settings, the date and the names of the files read, without their
    /// folders. `info` shows it
    #[arg(long)]
    record: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
}

/// What is found at the places asked about.
struct Asked {
    downhill: Option<Downhill>,
    watershed: Option<Watershed>,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let files = FlowFiles {
        filled: arguments.filled.clone(),
        directions: arguments.directions.clone(),
        drained: arguments.drained.clone(),
        streams: arguments.streams.clone(),
        basins: arguments.basins.clone(),
        basin_outlines: arguments.basin_outlines.clone(),
        stream_area: arguments.stream_area.map(|hectares| hectares * 10_000.0),
        most_streams: Some(arguments.most_streams),
        record: arguments.record,
    };
    let has_basins = files.basins.is_some() || files.basin_outlines.is_some();
    refuse_loose(&[
        (
            files.stream_area.is_some(),
            "--stream-area",
            files.streams.is_some() || has_basins,
            "--streams, --basins or --basin-outlines",
        ),
        (
            arguments.most_streams != geotiffy_core::MOST_STREAMS,
            "--most-streams",
            files.streams.is_some(),
            "--streams",
        ),
        (
            arguments.at_crs.is_some(),
            "--at-crs",
            arguments.path_from.is_some() || arguments.drains_to.is_some(),
            "--path-from or --drains-to",
        ),
    ]);
    // Before anything is written, since the later one would take the place of the other.
    let results = (files.all()).chain(
        [&arguments.path, &arguments.watershed]
            .into_iter()
            .filter_map(|it| it.as_deref()),
    );
    if let Some(file) = given_twice(results) {
        return Err(format!("{} is given for two of the files", file.display()).into());
    }
    let raster = sources::open(&arguments.file)?;
    if arguments.snap > MOST_SNAP {
        return Err(format!("a place is moved at most {MOST_SNAP} pixels onto a stream").into());
    }
    let makes_files = files.all().next().is_some();
    let flow = match makes_files {
        true => {
            let mut progress = Progress::new("Following the water");
            let flow = raster.flow(arguments.band, &files, arguments.overwrite, &mut |done| {
                progress.update(done)
            })?;
            Some(flow)
        }
        false => None,
    };
    let unit = (raster.info().bands.get(arguments.band - 1)).and_then(|band| band.height_unit());
    let unit = unit.map(str::to_owned);
    output::note_heights(&raster, arguments.band);
    let path = raster.info().path.clone();
    let (flow, asked) = match arguments.path_from.is_some() || arguments.drains_to.is_some() {
        true => {
            let (field_flow, asked) = ask(arguments, raster)?;
            (flow.unwrap_or(field_flow), asked)
        }
        false => {
            let flow = flow.expect("a file is asked for, or a place");
            let asked = Asked {
                downhill: None,
                watershed: None,
            };
            (flow, asked)
        }
    };
    if arguments.json {
        let mut found = as_json(&flow, &path, arguments.band, &files, unit);
        found["downhill"] = (asked.downhill.as_ref()).map_or(Value::Null, |it| {
            downhill_json(it, arguments.path.as_deref())
        });
        found["watershed"] = (asked.watershed.as_ref()).map_or(Value::Null, |it| {
            watershed_json(it, arguments.watershed.as_deref())
        });
        return output::print_json(&found);
    }
    let mut text = describe(&flow, &files, unit.as_deref());
    if let Some(downhill) = &asked.downhill {
        text += &describe_downhill(downhill, unit.as_deref(), arguments.path.as_deref());
    }
    if let Some(watershed) = &asked.watershed {
        text += &describe_watershed(watershed, arguments.watershed.as_deref());
    }
    output::print(&text)
}

/// Works out the flow of the whole file, and finds and writes what is asked about the places.
fn ask(arguments: &Arguments, raster: Raster) -> Result<(Flow, Asked), Box<dyn Error>> {
    let map = match arguments.at_crs {
        Some(_) if raster.info().crs.is_none() => {
            return Err(
                "the file names no coordinate system, so the place cannot be converted to it"
                    .into(),
            );
        }
        Some(code) => Some(Crs::from_epsg(code)?),
        None => raster.info().crs.clone(),
    };
    let path = raster.info().path.clone();
    let sources = [path.as_path()];
    let field = {
        let mut progress = Progress::new("Following the water");
        raster.flow_field(arguments.band, &mut |done| progress.update(done))?
    };
    let placed = PlacedRaster::new(raster, map.as_ref())?;
    let downhill = match arguments.path_from {
        Some(from) => {
            let mut progress = Progress::new("Measuring the hollows");
            let downhill = placed.downhill(
                &field,
                arguments.band,
                from,
                arguments.least_depth,
                &mut |done| progress.update(done),
            )?;
            if let Some(file) = &arguments.path {
                downhill.write(file, map.as_ref(), &sources, arguments.overwrite)?;
            }
            Some(downhill)
        }
        None => None,
    };
    let watershed = match arguments.drains_to {
        Some(to) => {
            let mut progress = Progress::new("Finding what drains there");
            let watershed = placed.drains_to(&field, to, arguments.snap, &mut |done| {
                progress.update(done)
            })?;
            if let Some(file) = &arguments.watershed {
                watershed.write(file, &sources, arguments.overwrite)?;
            }
            Some(watershed)
        }
        None => None,
    };
    let flow = field.flow().clone();
    Ok((
        flow,
        Asked {
            downhill,
            watershed,
        },
    ))
}

fn outlet_name(outlet: Outlet) -> &'static str {
    match outlet {
        Outlet::NoData => "no data",
        _ => "edge",
    }
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn downhill_json(downhill: &Downhill, file: Option<&Path>) -> Value {
    let hollows = downhill.hollows.iter().map(|hollow| {
        json!({
            "x": hollow.deepest.0,
            "y": hollow.deepest.1,
            "depth": number(hollow.depth),
            "level": number(hollow.level),
            "area": hollow.area,
            "along": downhill.along[hollow.points.0],
            "whole": hollow.is_whole,
        })
    });
    let (start, end) = (
        downhill.line[0],
        *downhill.line.last().expect("it has a point"),
    );
    json!({
        "file": file.map(|it| it.display().to_string()),
        "start": {"x": start.0, "y": start.1, "height": number(downhill.start_height)},
        "end": {"x": end.0, "y": end.1, "height": number(downhill.end_height), "outlet": outlet_name(downhill.end)},
        "length": downhill.length,
        "drop": number(downhill.drop()),
        "points": downhill.line.len(),
        "hollows": hollows.collect::<Vec<Value>>(),
    })
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn watershed_json(watershed: &Watershed, file: Option<&Path>) -> Value {
    json!({
        "file": file.map(|it| it.display().to_string()),
        "x": watershed.outlet.0,
        "y": watershed.outlet.1,
        "moved": watershed.moved,
        "area": watershed.area,
        "pixels": watershed.cells,
    })
}

fn describe_downhill(downhill: &Downhill, unit: Option<&str>, file: Option<&Path>) -> String {
    let (length, height) = lengths(downhill.in_metres, unit);
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<21} {value}").expect("a String takes any text")
    };
    let way = match downhill.end {
        Outlet::NoData => "into ground without heights",
        _ => "off the edge",
    };
    line(
        "Water runs",
        format!(
            "{} {way}, {} lower",
            length(downhill.length),
            height(downhill.drop())
        ),
    );
    match downhill.hollows.first() {
        Some(hollow) => {
            let at_least = if hollow.is_whole { "" } else { "at least " };
            line(
                "First gathers",
                format!(
                    "after {}, in a hollow {at_least}{} deep at {}, {}",
                    length(downhill.along[hollow.points.0]),
                    height(hollow.depth),
                    hollow.deepest.0,
                    hollow.deepest.1
                ),
            );
            if downhill.hollows.len() > 1 {
                line("Hollows on the way", downhill.hollows.len().to_string());
            }
        }
        None => line("First gathers", "nowhere on the way".to_owned()),
    }
    if let Some(file) = file {
        line("Way of the water", file.display().to_string());
    }
    text
}

fn describe_watershed(watershed: &Watershed, file: Option<&Path>) -> String {
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<21} {value}").expect("a String takes any text")
    };
    let moved = match watershed.moved {
        0.0 => String::new(),
        pixels => format!(", moved {pixels:.1} pixels onto a stream"),
    };
    line(
        "Drains to",
        format!("{}, {}{moved}", watershed.outlet.0, watershed.outlet.1),
    );
    let area = match watershed.in_metres {
        true => format!("{} ha", hectares(watershed.area)),
        false => format!("{:.3} square units", watershed.area),
    };
    line("Watershed", format!("{area}, {} pixels", watershed.cells));
    if let Some(file) = file {
        line("Watershed file", file.display().to_string());
    }
    text
}

/// How lengths on the ground and heights are written.
fn lengths(
    in_metres: bool,
    unit: Option<&str>,
) -> (impl Fn(f64) -> String, impl Fn(f64) -> String) {
    let length = move |value: f64| match in_metres {
        true => format!("{value:.1} m"),
        false => format!("{value:.1} units"),
    };
    let unit = unit.map(str::to_owned);
    let height = move |value: f64| match &unit {
        Some(unit) => format!("{value:.3} {unit}"),
        None => format!("{value:.3}"),
    };
    (length, height)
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
