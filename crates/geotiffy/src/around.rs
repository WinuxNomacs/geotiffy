//! The command that works out a statistic of the pixels around each one.

use std::error::Error;
use std::path::PathBuf;
use std::slice;

use clap::{Args, ValueEnum};
use geotiffy_core::{Statistic, Task};

use crate::compute::run;
use crate::convert::Changes;

#[derive(Args)]
pub struct Arguments {
    /// What to work out from the pixels around each one
    #[arg(value_enum)]
    what: What,
    /// The file to read. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// The pixels whose middles lie this many metres or less from that of a pixel, on the ground, count for it. Those
    /// without data are left out, and a pixel without data stays without
    #[arg(long, value_name = "METRES")]
    within: f64,
    /// The band to take, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Clone, Copy, ValueEnum)]
enum What {
    /// The mean of the values
    Mean,
    /// The middle value, or the mean of the two in the middle
    Median,
    /// The lowest value
    Lowest,
    /// The highest value
    Highest,
    /// The highest less the lowest
    Range,
    /// The standard deviation of the values
    Spread,
    /// The value that most pixels have, the lowest of those that tie. For whole numbers, such as classes
    MostCommon,
}

pub fn run_around(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let statistic = match arguments.what {
        What::Mean => Statistic::Mean,
        What::Median => Statistic::Median,
        What::Lowest => Statistic::Lowest,
        What::Highest => Statistic::Highest,
        What::Range => Statistic::Range,
        What::Spread => Statistic::Spread,
        What::MostCommon => Statistic::MostCommon,
    };
    let sources = slice::from_ref(&arguments.source);
    run(
        &Task::Around {
            band: arguments.band,
            statistic,
            within: arguments.within,
        },
        sources,
        &arguments.result,
        &arguments.changes,
        "Working out",
    )
}
