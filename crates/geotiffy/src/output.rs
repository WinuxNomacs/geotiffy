//! What the commands print.

use std::error::Error;
use std::fmt::Display;
use std::io::{self, ErrorKind, Write as _};

use clap::ValueEnum;
use geotiffy_core::{Crs, HeightMismatch, Measures};
use serde_json::Value;

/// What a report shows sizes in.
#[derive(Clone, Copy, ValueEnum)]
pub enum Units {
    /// Metres, hectares, cubic metres and tonnes
    Metric,
    /// Feet, acres, cubic yards and tons of 2000 pounds
    Us,
}

impl From<Units> for Measures {
    fn from(units: Units) -> Self {
        match units {
            Units::Metric => Measures::Metric,
            Units::Us => Measures::Us,
        }
    }
}

pub fn print(text: &str) -> Result<(), Box<dyn Error>> {
    match io::stdout().lock().write_all(text.as_bytes()) {
        // The reader has seen enough, as with `| head`.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        outcome => Ok(outcome?),
    }
}

/// Says so when the heights count in feet though the file does not say it.
pub fn note_heights(raster: &geotiffy_core::Raster, band: usize) {
    let about = band
        .checked_sub(1)
        .and_then(|index| raster.info().bands.get(index));
    if let Some(text) = about.and_then(geotiffy_core::BandInfo::about_heights) {
        note(format_args!("{}: {text}", raster.info().path.display()));
    }
}

/// Says so when the heights of two files count from different things, which `one` and `other` are called.
pub fn note_height_systems(
    (one, one_crs): (&str, Option<&Crs>),
    (other, other_crs): (&str, Option<&Crs>),
    place: Option<(f64, f64)>,
) {
    let mismatch = one_crs.zip(other_crs);
    if let Some(mismatch) =
        mismatch.and_then(|(one, other)| HeightMismatch::between(one, other, place))
    {
        note(format_args!(
            "{} Convert one of them first, with geotiffy heights",
            mismatch.text(one, other)
        ));
    }
}

/// Something that the user should know besides the result.
pub fn note(text: impl Display) {
    say(format_args!("note: {text}"));
}

/// Writes a line to stderr. When nobody reads that any more, it is no reason to fail, as `eprintln!` would.
pub fn say(line: impl Display) {
    let _ = writeln!(io::stderr(), "{line}");
}

/// As 3.4 MB.
pub fn bytes_text(bytes: u64) -> String {
    let units = ["KB", "MB", "GB", "TB"];
    let mut size = bytes as f64 / 1000.0;
    let mut unit = 0;
    while size >= 1000.0 && unit + 1 < units.len() {
        size /= 1000.0;
        unit += 1;
    }
    format!("{size:.1} {}", units[unit])
}

pub fn print_json(value: &Value) -> Result<(), Box<dyn Error>> {
    print(&format!("{value:#}\n"))
}

/// JSON has no way to write these three as numbers, and leaving them out would hide a nodata value of NaN.
pub fn number(value: f64) -> Value {
    if value.is_finite() {
        value.into()
    } else if value.is_nan() {
        "NaN".into()
    } else if value > 0.0 {
        "Infinity".into()
    } else {
        "-Infinity".into()
    }
}
