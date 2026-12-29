//! The command that works out what can be seen from a place.

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::{ArgGroup, Args};
use geotiffy_core::{Crs, EYE_HEIGHT, PlacedRaster, Seeing, Sighting, Viewshed, given_twice};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::output::{self, number};
use crate::progress::Progress;
use crate::sources;
use crate::water::place;

#[derive(Args)]
#[command(group(ArgGroup::new("files").multiple(true)))]
pub struct Arguments {
    /// The heights
    file: PathBuf,
    /// The place of the eye, as easting and northing, or longitude and latitude
    #[arg(
        long,
        value_name = "X,Y",
        value_parser = place,
        required = true,
        allow_hyphen_values = true
    )]
    at: (f64, f64),
    /// The EPSG code of the coordinate system that the place is given in, if it is another than that of the file
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    at_crs: Option<u32>,
    /// How high the eye is above the ground, in the unit of the heights
    #[arg(long, value_name = "HEIGHT", default_value_t = EYE_HEIGHT)]
    eye_height: f64,
    /// How high what is looked at stands above the ground, in the unit of the heights
    #[arg(long, value_name = "HEIGHT", default_value_t = 0.0)]
    target_height: f64,
    /// How far to look, in metres on the ground. Without it, over the whole file
    #[arg(long, value_name = "METRES")]
    as_far_as: Option<f64>,
    /// The band of the heights, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Write what is seen into this GeoTIFF file: 1 where it is, 0 where it is not
    #[arg(long, value_name = "FILE", group = "files")]
    seen: Option<PathBuf>,
    /// Write how high a thing must be to be seen into this GeoTIFF file, in the unit of the heights
    #[arg(long, value_name = "FILE", group = "files")]
    heights_needed: Option<PathBuf>,
    /// Replace those files if they exist
    #[arg(long, requires = "files")]
    overwrite: bool,
    /// Record in the file how it was made: the tool, its settings, the date and the names of the files read, without their
    /// folders. `info` shows it
    #[arg(long, requires = "files")]
    record: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let results = [&arguments.seen, &arguments.heights_needed];
    if given_twice(results.into_iter().filter_map(|it| it.as_deref())).is_some() {
        return Err("--seen and --heights-needed name the same file".into());
    }
    let raster = sources::open(&arguments.file)?;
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
    output::note_heights(&raster, arguments.band);
    let placed = PlacedRaster::new(raster, map.as_ref())?;
    let seeing = Seeing {
        eye_height: arguments.eye_height,
        target_height: arguments.target_height,
        as_far_as: arguments.as_far_as,
        pixels_per_cell: 1,
    };
    let viewshed = {
        let mut progress = Progress::new("Looking");
        placed.viewshed(arguments.band, arguments.at, &seeing, &mut |done| {
            progress.update(done)
        })?
    };
    if viewshed.reduction > 1 {
        output::note(format_args!(
            "the eye looks over too much ground to work it out at full detail: it is worked out on cells of {0} x {0} pixels",
            viewshed.reduction
        ));
    }
    for (file, sighting) in [
        (&arguments.seen, Sighting::Seen),
        (&arguments.heights_needed, Sighting::HeightNeeded),
    ] {
        if let Some(file) = file {
            viewshed.write(
                file,
                &[&path],
                arguments.overwrite,
                sighting,
                arguments.record,
            )?;
        }
    }
    if arguments.json {
        return output::print_json(&as_json(&viewshed, &path, arguments.band));
    }
    output::print(&describe(&viewshed))
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn as_json(viewshed: &Viewshed, path: &Path, band: usize) -> Value {
    let seeing = &viewshed.seeing;
    json!({
        "file": path.display().to_string(),
        "band": band,
        "unit": viewshed.unit,
        "in_metres": viewshed.in_metres,
        "eye": {
            "x": viewshed.eye.0,
            "y": viewshed.eye.1,
            "ground": number(viewshed.ground),
            "height": seeing.eye_height,
        },
        "target_height": seeing.target_height,
        "as_far_as": seeing.as_far_as,
        "seen_area": viewshed.seen_area,
        "unseen_area": viewshed.unseen_area,
        "reduction": viewshed.reduction,
    })
}

fn describe(viewshed: &Viewshed) -> String {
    let square = match viewshed.in_metres {
        true => "m²",
        false => "square units",
    };
    let height = |value: f64| match &viewshed.unit {
        Some(unit) => format!("{value:.3} {unit}"),
        None => format!("{value:.3}"),
    };
    let seeing = &viewshed.seeing;
    let looked = viewshed.seen_area + viewshed.unseen_area;
    let share = |area: f64| match looked > 0.0 {
        true => format!(" ({:.1}%)", area / looked * 100.0),
        false => String::new(),
    };
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<21} {value}").expect("a String takes any text")
    };
    line(
        "Eye",
        format!(
            "{} above the ground at {}, {}",
            height(seeing.eye_height),
            viewshed.eye.0,
            viewshed.eye.1
        ),
    );
    line("Ground there", height(viewshed.ground));
    line(
        "Looking at",
        format!("{} above the ground", height(seeing.target_height)),
    );
    line(
        "As far as",
        match seeing.as_far_as {
            Some(distance) if viewshed.in_metres => format!("{distance} m"),
            Some(distance) => format!("{distance} units"),
            None => "the whole file".into(),
        },
    );
    line(
        "Seen",
        format!(
            "{:.3} {square}{}",
            viewshed.seen_area,
            share(viewshed.seen_area)
        ),
    );
    line(
        "Not seen",
        format!(
            "{:.3} {square}{}",
            viewshed.unseen_area,
            share(viewshed.unseen_area)
        ),
    );
    text
}
