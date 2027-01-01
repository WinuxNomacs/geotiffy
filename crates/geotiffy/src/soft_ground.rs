//! The command that marks soft ground, such as lawns, by its colour.

use std::error::Error;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{GREEN, write_soft_ground};

use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    /// The picture in colour to read, such as an orthophoto. It is only read
    picture: PathBuf,
    /// The GeoTIFF file to write, on cells of about 25 cm: 1 where the ground is soft, 0 where it is not, and no data where the
    /// picture shows nothing
    result: PathBuf,
    /// How green soft ground is at least, from the index ExG: paving lies near 0, and grass from about 0.1 on
    #[arg(long, value_name = "INDEX", default_value_t = GREEN, allow_negative_numbers = true)]
    green: f64,
    /// Replace the result if it exists
    #[arg(long)]
    overwrite: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let picture = sources::open(&arguments.picture)?;
    let mut progress = Progress::new("Looking for soft ground");
    write_soft_ground(
        &picture,
        arguments.green,
        &arguments.result,
        arguments.overwrite,
        &mut |done| progress.update(done),
    )?;
    Ok(())
}
