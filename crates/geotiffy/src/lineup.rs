//! The command that lines up a surface with another of the same ground.

use std::error::Error;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{LineUp, Shift, line_up};
use serde_json::json;

use crate::convert::{Storing, polygons};
use crate::output::{self, number};
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct LiningUp {
    /// The surface to move, such as a later survey. It is only read
    source: PathBuf,
    /// The surface to line it up with, such as an earlier survey of the same ground. It is only read
    other: PathBuf,
    /// The lined up copy to write, ending in .tif or .tiff, or as another kind of file that convert writes. Without it, the shift is only found
    result: Option<PathBuf>,
    /// The farthest shift to look for, in the unit of the coordinate system of the surface. By default a 32nd of the shorter
    /// side of the overlap, and at most 64 pixels
    #[arg(long, value_name = "DISTANCE")]
    farthest: Option<f64>,
    /// Ground that did not change between the surveys, such as roads and roofs: the polygons of a file. The heights of the
    /// copy are moved by how much higher or lower they lie there, the median
    #[arg(long, value_name = "FILE", requires = "result")]
    unchanged: Option<PathBuf>,
    /// The layer of that file whose polygons are used, when it holds several, such as a GeoPackage
    #[arg(long, value_name = "NAME", requires = "unchanged")]
    unchanged_layer: Option<String>,
    /// The band of the surface, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// The band of the other surface, counted from 1
    #[arg(long, value_name = "BAND", default_value_t = 1)]
    other_band: usize,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
    #[command(flatten)]
    storing: Storing,
}

pub fn run(arguments: &LiningUp) -> Result<(), Box<dyn Error>> {
    let source = sources::open(&arguments.source)?;
    let other = sources::open(&arguments.other)?;
    let (band, other_band) = (arguments.band, arguments.other_band);
    let unchanged = (arguments.unchanged.as_ref())
        .map(|file| polygons(file, arguments.unchanged_layer.as_deref(), None))
        .transpose()?;
    let mut progress = Progress::new("Lining up");
    let on_progress = &mut |done| progress.update(done);
    let (shift, higher, pixels) = match &arguments.result {
        None => {
            let shift =
                source.find_shift(band, &other, other_band, arguments.farthest, on_progress)?;
            (shift, None, None)
        }
        Some(result) => {
            let how = LineUp {
                farthest: arguments.farthest,
                unchanged,
            };
            let options = geotiffy_core::ConvertOptions {
                made_from: arguments.unchanged.iter().cloned().collect(),
                ..arguments.storing.options(result)
            };
            let made = line_up(
                &source,
                band,
                &other,
                other_band,
                &how,
                result,
                &options,
                on_progress,
            )?;
            let pixels = made.height.map(|_| made.unchanged_pixels);
            (made.shift, made.height, pixels)
        }
    };
    drop(progress);
    if arguments.json {
        return output::print_json(&json!({
            "file": arguments.source.display().to_string(),
            "other": arguments.other.display().to_string(),
            "result": arguments.result.as_ref().map(|result| result.display().to_string()),
            "moved": {
                "east": number(shift.distance.0),
                "north": number(shift.distance.1),
                "unit": shift.unit,
                "across": number(shift.pixels.0),
                "down": number(shift.pixels.1),
            },
            "samples": shift.samples,
            "agreeing": shift.agreeing,
            "spread": number(shift.spread),
            "higher_by": higher.map(number),
            "unchanged_pixels": pixels,
        }));
    }
    let mut text = describe(&shift, arguments.result.is_some()) + "\n";
    if let (Some(higher), Some(pixels)) = (higher, pixels) {
        let unit = source.info().bands[band - 1].unit.as_deref();
        text += &(heights_text(higher, pixels, unit) + "\n");
    }
    output::print(&text)
}

/// How much the heights were moved, from how much higher the surface lay on `pixels` of unchanged ground.
pub fn heights_text(higher: f64, pixels: usize, unit: Option<&str>) -> String {
    let (how, by) = match higher > 0.0 {
        true => ("Lowered", "higher"),
        false => ("Raised", "lower"),
    };
    let amount = match unit {
        Some(unit) => format!("{:.3} {unit}", higher.abs()),
        None => format!("{:.3}", higher.abs()),
    };
    format!("{how} by {amount}: it lay that much {by} on {pixels} pixels of unchanged ground.")
}

/// The shift, in the unit of the coordinate system and in pixels.
pub fn describe(shift: &Shift, is_written: bool) -> String {
    let unit = shift.unit.as_deref();
    let (east, north) = shift.distance;
    let across = match east < 0.0 {
        true => "west",
        false => "east",
    };
    let up = match north < 0.0 {
        true => "south",
        false => "north",
    };
    let doing = match is_written {
        true => "Moved",
        false => "To be moved",
    };
    format!(
        "{doing} {} {across} and {} {up}: {:.2} pixels across and {:.2} down, on which {} of {} samples agree within {:.2} pixels.",
        amount(east.abs(), unit),
        amount(north.abs(), unit),
        shift.pixels.0,
        shift.pixels.1,
        shift.agreeing,
        shift.samples,
        shift.spread,
    )
}

/// A distance with its unit, to a thousandth of a metre or about as finely.
fn amount(value: f64, unit: Option<&str>) -> String {
    match unit {
        Some("metre") => format!("{value:.3} m"),
        Some("degree") => format!("{value:.8}°"),
        Some(unit) => format!("{value:.3} {unit}"),
        None => format!("{value:.3}"),
    }
}
