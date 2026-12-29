//! The commands that give features the values of a raster: at points, statistics in polygons, and the heights of corners.
//! Each reads the layer and the raster, takes the features that `--where` picks, and saves them with the values in a new
//! file.

use std::error::Error;
use std::ops::ControlFlow;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{
    Crs, Draping, Features, PolygonStatistic, Raster, ShapesMade, StatisticsIn, ValuesAt,
};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::output::note;
use crate::progress::Progress;
use crate::shapes::{Shaping, Taken};
use crate::sources;

/// The raster of a command that gives features its values.
#[derive(Args)]
pub struct WithRaster {
    /// The raster whose values the features take, such as a surface of heights or a map of classes. It is only read
    #[arg(long, value_name = "FILE")]
    raster: PathBuf,
    /// The band of the raster, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// The EPSG code of the coordinate system of the features, when their file names none, as a table of points does
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    crs: Option<u32>,
}

#[derive(Args)]
pub struct AtPoints {
    #[command(flatten)]
    shaping: Shaping,
    #[command(flatten)]
    raster: WithRaster,
    /// A column for each band of the raster, named as --name says, followed by _ and the band
    #[arg(long, conflicts_with = "band")]
    all_bands: bool,
    /// From the nearest pixel, rather than between the four nearest. Whole numbers, which may be classes, always are
    #[arg(long)]
    nearest: bool,
    /// The name of the column. Without it, that of the raster's file
    #[arg(long, value_name = "NAME")]
    name: Option<String>,
}

#[derive(Args)]
pub struct InPolygons {
    #[command(flatten)]
    shaping: Shaping,
    #[command(flatten)]
    raster: WithRaster,
    /// What to work out of the pixels whose middle lies inside each polygon, a column each, separated by commas: pixels (with
    /// data), sum, mean, median, lowest, highest, range, spread (the standard deviation), most-common, and shares (a column
    /// for each value, with the percent of the area with data that it covers). The last two are for whole numbers, such as
    /// classes
    #[arg(
        long,
        value_name = "LIST",
        value_delimiter = ',',
        value_parser = statistic,
        default_values = ["pixels", "mean", "lowest", "highest"]
    )]
    stats: Vec<PolygonStatistic>,
    /// The start of the name of each column, which _ and the statistic follow. Without it, the name of the raster's file
    #[arg(long, value_name = "NAME")]
    prefix: Option<String>,
}

#[derive(Args)]
pub struct Draped {
    #[command(flatten)]
    shaping: Shaping,
    #[command(flatten)]
    raster: WithRaster,
    /// From the nearest pixel, rather than between the four nearest
    #[arg(long)]
    nearest: bool,
    /// Added to each height, in the unit of the band, such as for a flight over the ground
    #[arg(
        long,
        value_name = "HEIGHT",
        default_value_t = 0.0,
        allow_hyphen_values = true
    )]
    above: f64,
    /// Put corners along each edge first, a pixel of the raster apart, so that lines follow the ground
    #[arg(long)]
    along_edges: bool,
}

fn statistic(name: &str) -> Result<PolygonStatistic, String> {
    PolygonStatistic::named(name).ok_or_else(|| {
        let all: Vec<&str> = PolygonStatistic::ALL.iter().map(|it| it.name()).collect();
        format!("{name} is none of {}", all.join(", "))
    })
}

/// What a command made: the features, the facts for JSON, and the notes to say.
type Valued = (Features, Value, Vec<String>);

/// Reads the raster and the features, gives those taken the values, and saves them.
fn run(
    shaping: &Shaping,
    raster: &WithRaster,
    doing: &'static str,
    make: impl FnOnce(
        &Taken,
        &Raster,
        &mut dyn FnMut(f64) -> ControlFlow<()>,
    ) -> Result<Valued, Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let crs = raster.crs.map(Crs::from_epsg).transpose()?;
    let opened = sources::open(&raster.raster)?;
    let taken = shaping.taken_as(crs)?;
    let (features, mut more, notes) = {
        let mut progress = Progress::new(doing);
        make(&taken, &opened, &mut |done| progress.update(done))?
    };
    if !shaping.json() {
        for text in &notes {
            note(text);
        }
    }
    more["raster"] = json!(opened.info().path.display().to_string());
    let made = ShapesMade {
        features: features.also_from(&raster.raster),
        left_out: 0,
    };
    shaping.save(&taken, &made, more)
}

/// The note for `count` of something, in the words for one or for several, or none for 0.
fn told(count: usize, one: &str, several: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {several}")),
    }
}

pub fn values_at(arguments: &AtPoints) -> Result<(), Box<dyn Error>> {
    let raster = &arguments.raster;
    run(
        &arguments.shaping,
        raster,
        "Reading",
        |taken, opened, on_progress| {
            let bands = match arguments.all_bands {
                true => (1..=opened.info().bands.len()).collect(),
                false => vec![raster.band],
            };
            let how = ValuesAt {
                bands,
                nearest: arguments.nearest,
                name: arguments.name.clone(),
            };
            let made = (taken.features).values_at(opened, &how, taken.among(), on_progress)?;
            let notes = [
                told(
                    made.without_value,
                    "point lies beside the raster or on a pixel without data, and has no value",
                    "points lie beside the raster or on pixels without data, and have no value",
                ),
                told(
                    made.several,
                    "feature has several points, and no value: parts makes a feature of each",
                    "features have several points, and no value: parts makes a feature of each",
                ),
            ];
            // The names are documented in docs/command-line.md: scripts depend on them.
            let more = json!({"without_value": made.without_value, "several": made.several});
            Ok((made.features, more, notes.into_iter().flatten().collect()))
        },
    )
}

pub fn stats_in(arguments: &InPolygons) -> Result<(), Box<dyn Error>> {
    let raster = &arguments.raster;
    run(
        &arguments.shaping,
        raster,
        "Summing up",
        |taken, opened, on_progress| {
            let how = StatisticsIn {
                band: raster.band,
                statistics: arguments.stats.clone(),
                prefix: arguments.prefix.clone(),
            };
            let made = (taken.features).statistics_in(opened, &how, taken.among(), on_progress)?;
            let notes = [
                told(
                    made.without_value,
                    "polygon holds no pixel with data, and has no values",
                    "polygons hold no pixel with data, and have no values",
                ),
                told(
                    made.too_small,
                    "polygon is too small to hold the middle of a pixel, and took the pixel under it",
                    "polygons are too small to hold the middle of a pixel, and took the pixels under them",
                ),
            ];
            let more = json!({"without_value": made.without_value, "too_small": made.too_small});
            Ok((made.features, more, notes.into_iter().flatten().collect()))
        },
    )
}

pub fn drape(arguments: &Draped) -> Result<(), Box<dyn Error>> {
    let raster = &arguments.raster;
    run(
        &arguments.shaping,
        raster,
        "Draping",
        |taken, opened, on_progress| {
            let how = Draping {
                band: raster.band,
                nearest: arguments.nearest,
                above: arguments.above,
                along_edges: arguments.along_edges,
            };
            let made = (taken.features).drape(opened, &how, taken.among(), on_progress)?;
            let notes = [
                told(
                    made.kept,
                    "feature keeps its own heights where the raster has no value",
                    "features keep their own heights where the raster has no value",
                ),
                told(
                    made.between,
                    "corner where the raster has no value took its height from the nearest corners that have one",
                    "corners where the raster has no value took their height from the nearest corners that have one",
                ),
            ];
            let more = json!({"kept": made.kept, "between": made.between});
            Ok((made.features, more, notes.into_iter().flatten().collect()))
        },
    )
}
