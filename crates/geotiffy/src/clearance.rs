//! How far the routes of a mission, and other lines with heights, are above a surface.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{
    AboveSurface, Clearance, ClearanceProblem, Crs, Features, HeightsFrom, HeightsProblem,
    ModelFolder, PlacedRaster, Web, layer_of_routes,
};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::output::{self, number};
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    /// The surface of heights
    file: PathBuf,
    /// The lines: a mission of a DJI drone (.kmz), or a file of lines with heights such as KML or a GeoPackage
    lines: PathBuf,
    /// The layer of a file that holds several. Without it, the routes of a mission
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    /// The EPSG code of the coordinate system of the lines, when their file names none
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    crs: Option<u32>,
    /// What the heights of the surface count from, when its file does not say it: ellipsoid, a model such as EGM2008 or
    /// GEOID18, or the EPSG code of heights such as 5703
    #[arg(long, value_name = "HEIGHTS")]
    surface_heights: Option<String>,
    /// Download a model that is needed and not on this computer yet, from the server of the PROJ project, and keep it
    #[arg(long)]
    download: bool,
    /// The band with the heights, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
    /// Print a table with commas, for spreadsheets
    #[arg(long, conflicts_with = "json")]
    csv: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let raster = sources::open(&arguments.file)?;
    let map = raster.info().crs.clone();
    let layer = match &arguments.layer {
        Some(layer) => Some(layer.as_str()),
        None => layer_of_routes(&arguments.lines)?,
    };
    let lines = {
        let mut progress = Progress::new("Reading");
        Features::open_layer(&arguments.lines, layer, &mut |done| progress.update(done))?
    };
    let given = arguments.crs.map(Crs::from_epsg).transpose()?;
    if let (Some(_), Some(own)) = (&given, &lines.info().crs) {
        output::note(format_args!(
            "{} names its coordinate system, {}, which counts instead of --crs",
            arguments.lines.display(),
            own.name
        ));
    }
    let said = match &arguments.surface_heights {
        None => None,
        Some(said) => {
            if let Some(own) = map.as_ref().and_then(Crs::heights) {
                output::note(format_args!(
                    "{} says what its heights count from, {own}, which counts instead of --surface-heights",
                    arguments.file.display(),
                ));
            }
            let place = raster.middle_in_degrees().ok_or(
                "the surface does not say where it lies, so --surface-heights cannot be used",
            )?;
            Some(HeightsFrom::asked(said, place)?)
        }
    };
    output::note_heights(&raster, arguments.band);
    let placed = PlacedRaster::new(raster, map.as_ref())?;
    let models = ModelFolder::usual();
    let asked = AboveSurface {
        band: arguments.band,
        map: map.as_ref(),
        lines: &lines,
        lines_crs: given.as_ref(),
        said,
        models: &models,
    };
    let measure = || {
        let mut progress = Progress::new("Measuring");
        placed.clearance(&asked, &mut |done| progress.update(done))
    };
    let mut found = measure();
    if let Err(ClearanceProblem::Heights(HeightsProblem::Missing(missing))) = &found
        && arguments.download
    {
        {
            let (web, mut progress) = (Web::new(None), Progress::new("Downloading the model"));
            for model in missing {
                models.download(model, &web, &mut |done| progress.update(done))?;
            }
        }
        found = measure();
    }
    let found = found.map_err(|problem| match problem {
        ClearanceProblem::Heights(HeightsProblem::NotSaid) => {
            format!("{problem}. Say it with --surface-heights")
        }
        ClearanceProblem::Heights(HeightsProblem::Missing(_)) => {
            format!("{problem}. --download gets it")
        }
        _ => problem.to_string(),
    })?;
    if arguments.csv {
        for text in &found.notes {
            output::note(text);
        }
        return output::print(&found.table().csv());
    }
    if arguments.json {
        return output::print_json(&as_json(&found, &lines, arguments));
    }
    for text in &found.notes {
        output::note(text);
    }
    output::print(&describe(&found))
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn as_json(found: &Clearance, lines: &Features, arguments: &Arguments) -> Value {
    let routes = found.routes.iter().map(|route| {
        let lowest = route.lowest.map(|lowest| {
            json!({
                "clearance": number(lowest.clearance),
                "x": number(lowest.place.0),
                "y": number(lowest.place.1),
                "along": number(lowest.along),
                "height": number(lowest.height),
                "ground": number(lowest.ground),
            })
        });
        json!({
            "name": &*route.name,
            "lowest": lowest,
            "length": number(route.length),
            "without_ground": number(route.without_ground),
            "without_height": number(route.without_height),
            "follows_ground": route.follows_ground,
        })
    });
    json!({
        "file": arguments.file.display().to_string(),
        "lines_file": arguments.lines.display().to_string(),
        "layer": lines.info().layer,
        "band": arguments.band,
        "in_metres": found.in_metres,
        "every": number(found.every),
        "notes": found.notes,
        "routes": routes.collect::<Vec<Value>>(),
    })
}

fn describe(found: &Clearance) -> String {
    let unit = if found.in_metres { " m" } else { "" };
    let rounded = |value: f64, unit: &str| format!("{}{unit}", (value * 100.0).round() / 100.0);
    let mut text = format!(
        "{:<20}{:<18}{:<16}{:<16}{:<14}{}\n",
        "Name", "Lowest clearance", "X", "Y", "Along", "Length"
    );
    for route in &found.routes {
        let length = rounded(route.length, unit);
        let line = match route.lowest {
            Some(lowest) => {
                // Metres to the centimetre, degrees as fine.
                let decimals = if lowest.place.0.abs() <= 360.0 { 7 } else { 2 };
                format!(
                    "{:<20}{:<18}{:<16.decimals$}{:<16.decimals$}{:<14}{length}",
                    route.name,
                    rounded(lowest.clearance, " m"),
                    lowest.place.0,
                    lowest.place.1,
                    rounded(lowest.along, unit),
                )
            }
            None => format!("{:<20}{:<18}{:<46}{length}", route.name, "not checked", ""),
        };
        writeln!(text, "{line}").expect("a String takes any text");
    }
    for route in &found.routes {
        for (length, why) in [
            (route.without_ground, "the surface has no height there"),
            (route.without_height, "the line has no height there"),
        ] {
            if length > 0.0 {
                let length = rounded(length, unit);
                writeln!(text, "{}: {length} not checked, since {why}.", route.name)
                    .expect("a String takes any text");
            }
        }
    }
    text.push_str(
        "\nMeasured straight from corner to corner. A drone may cut its turns, and drifts: this checks the plan, not the flight.\n",
    );
    text
}
