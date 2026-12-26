//! The command that marks what stands above the ground, such as buildings and trees.

use std::error::Error;
use std::path::PathBuf;
use std::slice;

use clap::Args;
use geotiffy_core::{GroundFilter, Task};

use crate::compute::run;
use crate::convert::Changes;

#[derive(Args)]
pub struct Arguments {
    /// The surface to read, such as that of a drone survey. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes: 1 where it is not ground, and no data where it is
    result: PathBuf,
    /// Half the width of the widest building or tree, in metres, as PDAL's filters.smrf takes it. What is wider is taken for
    /// ground
    #[arg(long, value_name = "METRES", default_value_t = GroundFilter::default().window)]
    window: f64,
    /// The steepest that the ground rises, in percent
    #[arg(long, value_name = "PERCENT", default_value_t = (GroundFilter::default().slope * 1e4).round() / 100.0)]
    slope: f64,
    /// How far above or below the ground a pixel may lie on level ground and still be ground, in metres
    #[arg(long, value_name = "METRES", default_value_t = GroundFilter::default().threshold)]
    threshold: f64,
    /// So many times the slope of the ground is allowed too, since a small shift makes a large difference on a slope
    #[arg(long, value_name = "TIMES", default_value_t = GroundFilter::default().scalar)]
    scalar: f64,
    /// The width of the cells that the ground is worked out on, in metres: a whole number of pixels, at least one
    #[arg(long, value_name = "METRES", default_value_t = GroundFilter::default().cell)]
    cell: f64,
    /// The band to take, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    #[command(flatten)]
    changes: Changes,
}

pub fn run_not_ground(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let filter = GroundFilter {
        window: arguments.window,
        slope: arguments.slope / 100.0,
        threshold: arguments.threshold,
        scalar: arguments.scalar,
        cell: arguments.cell,
    };
    let sources = slice::from_ref(&arguments.source);
    run(
        &Task::NotGround {
            band: arguments.band,
            filter,
        },
        sources,
        &arguments.result,
        &arguments.changes,
        "Finding the ground",
    )
}
