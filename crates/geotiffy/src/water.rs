//! The command that fills a hollow with water.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{Crs, Filling, LEAST_DEPTH, Outlet, PlacedRaster, Water};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::output::{self, number};
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    /// The heights
    file: PathBuf,
    /// A place in the hollow, or above it, as easting and northing, or longitude and latitude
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
    /// The height of the water, in the unit of the heights. Without it, that at which the hollow spills over
    #[arg(long, value_name = "HEIGHT", allow_hyphen_values = true)]
    level: Option<f64>,
    /// Pass over hollows less deep than this, in the unit of the heights, as water does that fills them up and runs on
    #[arg(long, value_name = "DEPTH", default_value_t = LEAST_DEPTH)]
    least_depth: f64,
    /// The band of the heights, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Write the depth of the water into this GeoTIFF file
    #[arg(long, value_name = "FILE")]
    depths: Option<PathBuf>,
    /// Replace that file if it exists
    #[arg(long, requires = "depths")]
    overwrite: bool,
    /// Record in the file how it was made: the tool, its settings, the date and the names of the files read, without their
    /// folders. `info` shows it
    #[arg(long, requires = "depths")]
    record: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
    /// Print the area and the volume under each level as a table with commas, for spreadsheets
    #[arg(long, conflicts_with = "json")]
    csv: bool,
}

/// Two numbers with a comma between them.
pub(crate) fn place(text: &str) -> Result<(f64, f64), String> {
    let numbers: Option<Vec<f64>> = (text.split(','))
        .map(|part| part.trim().parse().ok().filter(|it: &f64| it.is_finite()))
        .collect();
    match numbers.as_deref() {
        Some(&[x, y]) => Ok((x, y)),
        _ => Err("two numbers with a comma between them, such as 512300.5,4123400".to_owned()),
    }
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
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
    let filling = Filling {
        level: arguments.level,
        least_depth: arguments.least_depth,
    };
    let water = {
        let mut progress = Progress::new("Filling");
        placed.water(arguments.band, arguments.at, &filling, &mut |done| {
            progress.update(done)
        })?
    };
    if water.reduction > 1 {
        output::note(format_args!(
            "the water reaches too much ground to work it out at full detail: it is worked out on cells of {0} x {0} pixels",
            water.reduction
        ));
    }
    if water.level > water.spill.height {
        output::note(format_args!(
            "the water stands above the height at which the hollow spills over, {}: real water would run out there",
            water.spill.height
        ));
    }
    if let Some(depths) = &arguments.depths {
        water.write_depths(depths, &[&path], arguments.overwrite, arguments.record)?;
    }
    if arguments.csv {
        return output::print(&water.table().csv());
    }
    if arguments.json {
        return output::print_json(&as_json(&water, &path, arguments.band));
    }
    output::print(&describe(&water))
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn as_json(water: &Water, path: &std::path::Path, band: usize) -> Value {
    let curve = water.curve.iter().map(|stage| {
        json!({
            "level": number(stage.level),
            "area": stage.area,
            "volume": number(stage.volume),
        })
    });
    json!({
        "file": path.display().to_string(),
        "band": band,
        "unit": water.unit,
        "in_metres": water.in_metres,
        "ground": number(water.clicked),
        "bottom": {
            "x": water.bottom.0,
            "y": water.bottom.1,
            "height": number(water.bottom_height),
        },
        "spill": {
            "x": water.spill.place.0,
            "y": water.spill.place.1,
            "height": number(water.spill.height),
            "outlet": water.spill.outlet.name(),
        },
        "holds_water": water.holds_water,
        "level": number(water.level),
        "area": water.area,
        "volume": number(water.volume),
        "deepest": number(water.deepest),
        "mean_depth": water.mean_depth().map(number),
        "reduction": water.reduction,
        "curve": curve.collect::<Vec<Value>>(),
    })
}

fn describe(water: &Water) -> String {
    let (cubic, square) = match water.in_metres {
        true => ("m³", "m²"),
        false => ("cubic units", "square units"),
    };
    let height = |value: f64| match &water.unit {
        Some(unit) => format!("{value:.3} {unit}"),
        None => format!("{value:.3}"),
    };
    let place = |(x, y): (f64, f64)| format!("{x}, {y}");
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<21} {value}").expect("a String takes any text")
    };
    line("Ground here", height(water.clicked));
    line(
        "Bottom",
        format!(
            "{}, at {}",
            height(water.bottom_height),
            place(water.bottom)
        ),
    );
    let way = match water.spill.outlet {
        Outlet::Pass => "over a pass",
        Outlet::Edge => "off the edge",
        Outlet::NoData => "into ground without heights",
    };
    line(
        "Spills over",
        format!(
            "at {}, {way} at {}",
            height(water.spill.height),
            place(water.spill.place)
        ),
    );
    line(
        "Holds water",
        match water.holds_water {
            true => "yes, up to the place".into(),
            false => "no: water from the place runs out".into(),
        },
    );
    line("Water at", height(water.level));
    line("Area", format!("{:.3} {square}", water.area));
    line("Volume", format!("{:.3} {cubic}", water.volume));
    line("Deepest", height(water.deepest));
    if let Some(mean) = water.mean_depth() {
        line("Mean depth", height(mean));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_two_numbers() {
        assert_eq!(place("-1.5, 2"), Ok((-1.5, 2.0)));
        for wrong in ["", "1", "1,2,3", "1,x", "1,NaN", "1,inf"] {
            assert!(place(wrong).is_err(), "{wrong}");
        }
    }
}
