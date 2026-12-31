//! The commands that mark what stands above the ground, such as buildings and trees, and that take it off.

use std::error::Error;
use std::path::PathBuf;
use std::slice;

use clap::Args;
use geotiffy_core::{BareGround, GroundFilter, Standing, TakenOff, Task, Under, write_bare_ground};

use crate::compute::run;
use crate::convert::Changes;
use crate::output::{note_heights, print};
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    /// The surface to read, such as that of a drone survey. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes: 1 where it is not ground, and no data where it is
    result: PathBuf,
    #[command(flatten)]
    finding: Finding,
    /// Tell buildings from trees: 1 for trees and all else that stands on the ground, and 2 for buildings. What lies below the
    /// ground, such as a pit, is not marked then
    #[arg(long)]
    kinds: bool,
    /// The band to take, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Args)]
pub struct TakingOff {
    /// The surface to read, such as that of a drone survey. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes: the surface without what
    /// stands on it
    result: PathBuf,
    /// A file that marks what stands on the ground, such as a corrected one of not-ground: the pixels where its first band has
    /// data other than 0. Without it, what not-ground marks is taken off
    #[arg(long, value_name = "FILE", conflicts_with_all = ["window", "slope", "threshold", "scalar", "cell"])]
    not_ground: Option<PathBuf>,
    #[command(flatten)]
    finding: Finding,
    /// Leave buildings where they are, and take off trees and all else: a surface for following water, which runs around
    /// buildings. With --not-ground, buildings are where that file holds 2, as not-ground --kinds writes it
    #[arg(long)]
    keep_buildings: bool,
    /// Leave no data where something stood, in place of the heights of the ground around
    #[arg(long, conflicts_with = "smooth")]
    no_data: bool,
    /// Smooth what is filled within so many pixels, and nothing else
    #[arg(long, value_name = "PIXELS")]
    smooth: Option<usize>,
    /// The band with the heights, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Replace the result if it exists
    #[arg(long)]
    overwrite: bool,
    /// Record in the file how it was made: the tool, its settings, the date and the names of the files read, without their
    /// folders. `info` shows it
    #[arg(long)]
    record: bool,
}

/// How to tell the ground from what stands on it.
#[derive(Args)]
pub(crate) struct Finding {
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
}

impl Finding {
    pub(crate) fn filter(&self) -> GroundFilter {
        GroundFilter {
            window: self.window,
            slope: self.slope / 100.0,
            threshold: self.threshold,
            scalar: self.scalar,
            cell: self.cell,
        }
    }
}

pub fn run_not_ground(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let sources = slice::from_ref(&arguments.source);
    let (band, filter) = (arguments.band, arguments.finding.filter());
    run(
        &match arguments.kinds {
            true => Task::Standing { band, filter },
            false => Task::NotGround { band, filter },
        },
        sources,
        &arguments.result,
        &arguments.changes,
        "Finding the ground",
    )
}

pub fn run_ground(arguments: &TakingOff) -> Result<(), Box<dyn Error>> {
    let surface = sources::open(&arguments.source)?;
    let marks = arguments
        .not_ground
        .as_ref()
        .map(sources::open)
        .transpose()?;
    note_heights(&surface, arguments.band);
    let standing = match &marks {
        Some(marks) => Standing::Marked(marks),
        None => Standing::Found(arguments.finding.filter()),
    };
    let how = BareGround {
        band: arguments.band,
        under: match arguments.no_data {
            true => Under::NoData,
            false => Under::Filled {
                smoothing: arguments.smooth,
            },
        },
        keeps_buildings: arguments.keep_buildings,
        overwrite: arguments.overwrite,
        record: arguments.record,
    };
    let mut progress = Progress::new("Taking off what stands on the ground");
    let taken_off = write_bare_ground(&surface, standing, &how, &arguments.result, &mut |done| {
        progress.update(done)
    })?;
    drop(progress);
    let mut text = taken_off_text(&taken_off);
    if arguments.keep_buildings {
        text += &match taken_off.kept {
            0 => " No buildings were found to keep.".to_owned(),
            1 => " The buildings, on 1 pixel, are as they were.".to_owned(),
            kept => format!(" The buildings, on {kept} pixels, are as they were."),
        };
    }
    print(&(text + "\n"))
}

/// What the user is told about bare ground.
pub fn taken_off_text(taken_off: &TakenOff) -> String {
    let pixels = |count: u64| match count {
        1 => "1 pixel".to_owned(),
        count => format!("{count} pixels"),
    };
    let taken = format!("Took off what stands on {}", pixels(taken_off.pixels));
    match taken_off.empty {
        0 => format!("{taken}, and filled them from the ground around."),
        empty if empty == taken_off.pixels => format!("{taken}, which have no data now."),
        empty => format!(
            "{taken}, and filled them from the ground around. {} of them have no data, since the ground is too far away.",
            pixels(empty)
        ),
    }
}
