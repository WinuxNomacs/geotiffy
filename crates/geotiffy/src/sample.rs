//! The values of a raster at points, and a surface checked against points whose heights were surveyed.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{
    AccuracyReport, Crs, Features, Hint, PlacedRaster, PointTable, SurveyCheck, SurveyedPoints,
};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::output::{self, Units, number};
use crate::progress::Progress;
use crate::sources;
use crate::table::HowToRead;

#[derive(Args)]
pub struct Arguments {
    /// The raster, such as a surface of heights
    file: PathBuf,
    /// The points: a table (.csv, .txt), or a file of points such as GeoJSON, a GeoPackage, KML or GPX. With heights,
    /// the surface is checked against them
    points: PathBuf,
    /// The layer of a GeoPackage, KML, KMZ or GPX file that holds several
    #[arg(long, value_name = "NAME")]
    points_layer: Option<String>,
    /// The EPSG code of the coordinate system of the points, when their file names none, as a table does. Without it,
    /// they are taken to be in that of the raster
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    crs: Option<u32>,
    #[command(flatten)]
    table: HowToRead,
    /// The band to read, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
    /// Print a table with commas, for spreadsheets
    #[arg(long, conflicts_with = "json")]
    csv: bool,
    /// Write a report of the check into an HTML file: the numbers, a picture of the surface with the points, and a table of
    /// them, the furthest first. The points need heights
    #[arg(long, value_name = "FILE")]
    report: Option<PathBuf>,
    /// The largest RMSE that is allowed, in the unit of the surface: the report says whether it is met
    #[arg(long, value_name = "RMSE", requires = "report")]
    allowed: Option<f64>,
    /// What the report shows sizes in. Without it, metric, with heights in the unit of the file
    #[arg(long, value_enum, value_name = "UNITS", requires = "report")]
    units: Option<Units>,
    /// Replace the report if it exists
    #[arg(long, requires = "report")]
    overwrite: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let raster = sources::open(&arguments.file)?;
    let path = raster.info().path.display().to_string();
    let map = raster.info().crs.clone();
    let features = match PointTable::is_named_so(&arguments.points) {
        true => {
            if arguments.points_layer.is_some() {
                return Err("--points-layer is for a file that holds several layers, which a table never does".into());
            }
            arguments.table.read(&arguments.points)?.0
        }
        false => {
            arguments.table.refuse_for(&arguments.points)?;
            let mut progress = Progress::new("Reading");
            let layer = arguments.points_layer.as_deref();
            Features::open_layer(&arguments.points, layer, &mut |done| progress.update(done))?
        }
    };
    let given = arguments.crs.map(Crs::from_epsg).transpose()?;
    if let (Some(_), Some(own)) = (&given, &features.info().crs) {
        output::note(format_args!(
            "{} names its coordinate system, {}, which counts instead of --crs",
            arguments.points.display(),
            own.name
        ));
    }
    let points = SurveyedPoints::of(&features, given.as_ref(), map.as_ref())?;
    output::note_heights(&raster, arguments.band);
    output::note_height_systems(
        (&path, map.as_ref()),
        (
            &arguments.points.display().to_string(),
            features.info().crs.as_ref().or(given.as_ref()),
        ),
        raster.info().middle(),
    );
    let placed = PlacedRaster::new(raster, map.as_ref())?;
    let check = {
        let mut progress = Progress::new("Reading");
        placed.check(arguments.band, &points, &mut |done| progress.update(done))?
    };
    if let Some(file) = &arguments.report {
        let name = arguments.points.file_name().unwrap_or_default();
        let report = placed.accuracy_report(&AccuracyReport {
            units: arguments.units.map(Into::into),
            check: &check,
            band: arguments.band,
            points: &name.to_string_lossy(),
            points_crs: features.info().crs.as_ref().or(given.as_ref()),
            allowed: arguments.allowed,
        })?;
        let sources = [arguments.file.as_path(), arguments.points.as_path()];
        report.save(file, &sources, arguments.overwrite)?;
    }
    if arguments.csv {
        return output::print(&check.table().csv());
    }
    if arguments.json {
        return output::print_json(&as_json(&check, &path, arguments));
    }
    output::print(&describe(&check))
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn as_json(check: &SurveyCheck, path: &str, arguments: &Arguments) -> Value {
    let optional = |value: Option<f64>| value.map(number);
    let points = check.points.iter().map(|point| {
        json!({
            "name": point.name.as_deref(),
            "x": number(point.place.0),
            "y": number(point.place.1),
            "height": optional(point.height),
            "surface": optional(point.surface),
            "difference": optional(point.difference()),
        })
    });
    let summary = check.summary.map(|summary| {
        json!({
            "count": summary.count,
            "mean": number(summary.mean),
            "standard_deviation": number(summary.spread),
            "rmse": number(summary.rmse),
            "mean_absolute": number(summary.mean_absolute),
            "largest": summary.largest,
        })
    });
    let unit = check.unit.as_deref();
    let hints = check.hints.iter().map(|hint| {
        let mut answer = match *hint {
            Hint::Shift { offset } => json!({"kind": "shift", "offset": number(offset)}),
            Hint::Geoid { offset, geoid } => {
                json!({"kind": "geoid", "offset": number(offset), "geoid": number(geoid)})
            }
            Hint::Feet {
                is_surface_in_feet,
                ratio,
            } => json!({"kind": "feet", "surface_in_feet": is_surface_in_feet, "ratio": number(ratio)}),
            Hint::Outside { outside, of } => json!({"kind": "outside", "outside": outside, "of": of}),
            Hint::Tilt { change, bearing } => {
                json!({"kind": "tilt", "change": number(change), "bearing": number(bearing)})
            }
        };
        answer["text"] = hint.text(unit).into();
        answer
    });
    json!({
        "file": path,
        "points_file": arguments.points.display().to_string(),
        "band": arguments.band,
        "unit": unit,
        "points": points.collect::<Vec<Value>>(),
        "outside": check.outside,
        "on_no_data": check.on_no_data,
        "without_height": check.without_height,
        "summary": summary,
        "hints": hints.collect::<Vec<Value>>(),
    })
}

fn describe(check: &SurveyCheck) -> String {
    let unit = check.unit.as_deref().filter(|unit| !unit.is_empty());
    let length = |value: f64| {
        let value = (value * 1000.0).round() / 1000.0;
        match unit {
            Some(unit) => format!("{value} {unit}"),
            None => value.to_string(),
        }
    };
    let optional = |value: Option<f64>| value.map_or_else(|| "-".into(), length);
    let mut text = format!("{} points", check.points.len());
    let mut left_out = Vec::new();
    for (count, what) in [
        (check.outside, "beside the raster"),
        (check.on_no_data, "on pixels without data"),
        (check.without_height, "without a height"),
    ] {
        if count > 0 {
            left_out.push(format!("{count} {what}"));
        }
    }
    if !left_out.is_empty() {
        write!(text, ", of which {}", left_out.join(", ")).expect("a String takes any text");
    }
    text.push_str(".\n");
    if let Some(summary) = check.summary {
        let largest = &check.points[summary.largest];
        let name = (largest.name.as_deref())
            .map_or_else(|| format!("point {}", summary.largest + 1), str::to_owned);
        let lines = [
            ("Compared", summary.count.to_string()),
            ("Mean difference", length(summary.mean)),
            ("Standard deviation", length(summary.spread)),
            ("RMSE", length(summary.rmse)),
            ("Mean absolute", length(summary.mean_absolute)),
            (
                "Largest",
                format!("{} at {name}", optional(largest.difference())),
            ),
        ];
        text.push_str("\nThe difference is the height of the surface less that of the point.\n");
        for (title, value) in lines {
            writeln!(text, "{title:<20}{value}").expect("a String takes any text");
        }
    }
    if !check.hints.is_empty() {
        text.push('\n');
        for hint in &check.hints {
            writeln!(text, "{}", hint.text(unit)).expect("a String takes any text");
        }
    }
    let has_heights = check.without_height < check.points.len();
    text.push('\n');
    let titles = match has_heights {
        true => format!(
            "{:<16}{:<16}{:<16}{:<14}{:<14}{}",
            "Name", "X", "Y", "Height", "Surface", "Difference"
        ),
        false => format!("{:<16}{:<16}{:<16}{}", "Name", "X", "Y", "Value"),
    };
    text.push_str(titles.trim_end());
    text.push('\n');
    for point in &check.points {
        let name = point.name.as_deref().unwrap_or("-");
        let place = format!("{:<16}{:<16.3}{:<16.3}", name, point.place.0, point.place.1);
        let line = match has_heights {
            true => format!(
                "{place}{:<14}{:<14}{}",
                optional(point.height),
                optional(point.surface),
                optional(point.difference())
            ),
            false => format!("{place}{}", optional(point.surface)),
        };
        writeln!(text, "{}", line.trim_end()).expect("a String takes any text");
    }
    text
}
