//! The commands that show the shape of the ground.

use std::error::Error;
use std::path::PathBuf;
use std::slice;

use clap::{Args, ValueEnum};
use geotiffy_core::{
    ContourOptions, Levels, Light, Task, Terrain, preview_contours, write_contours,
};

use crate::compute::run;
use crate::convert::{Changes, Place, warn_about, wrong};
use crate::output::note;
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Surveying {
    /// What to work out
    #[arg(value_enum)]
    what: What,
    /// The file with the heights. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// For slope: in percent, where 100 is as steep as 45 degrees
    #[arg(long)]
    percent: bool,
    /// For hillshade: where the light comes from, in degrees clockwise from the top of the map. 315 by default
    #[arg(long, value_name = "DEGREES", allow_hyphen_values = true)]
    direction: Option<f64>,
    /// For hillshade: light from the southwest round to the north at once, each direction as strong as a slope faces it,
    /// as GDAL's -multidirectional
    #[arg(long, conflicts_with = "direction")]
    several_sides: bool,
    /// For hillshade: how high the light stands above the horizon, from 1 to 90 degrees. 45 by default
    #[arg(long, value_name = "DEGREES")]
    height: Option<f64>,
    /// For hillshade: how many times higher the ground is made than it is. 1 by default
    #[arg(long, value_name = "TIMES")]
    exaggeration: Option<f64>,
    /// Fit a surface to the heights this many metres on each side of a pixel, and work out what it says, so that bumps
    /// smaller than that count for little. For slope, aspect, hillshade and the curvatures. Without it, a pixel and the eight
    /// around it count
    #[arg(long, value_name = "METRES")]
    over: Option<f64>,
    /// The band to take, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum What {
    /// How steep the ground is, in degrees
    Slope,
    /// The direction in which it falls, in degrees clockwise from the top of the map
    Aspect,
    /// Light and shadow, from 1 to 255
    Hillshade,
    /// How much the heights around a pixel differ from its own (Riley, 1999)
    Ruggedness,
    /// The highest of a pixel and the eight around it, less the lowest
    Roughness,
    /// How much higher a pixel lies than the mean of those around it
    Position,
    /// How the ground bends along the way it falls, in 1/m: above 0 where it is convex, below 0 where it is concave
    ProfileCurvature,
    /// How the contour line bends, in 1/m: above 0 on a spur, below 0 in a valley
    PlanCurvature,
    /// The mean of how the ground bends in every direction, in 1/m: above 0 on a hilltop, below 0 in a hollow
    MeanCurvature,
}

#[derive(Args)]
pub struct Colouring {
    /// The file to show in colour. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// A style saved by the window. Without it, the one kept beside the file is used, or else the first look
    #[arg(long)]
    style: Option<PathBuf>,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Args)]
pub struct Contouring {
    /// The file with the heights. It is only read
    source: PathBuf,
    /// The file to write, ending in .geojson, .shp, .gpkg or .dxf
    result: PathBuf,
    /// The distance in height from one line to the next
    #[arg(long, value_name = "HEIGHT", required_unless_present = "at")]
    interval: Option<f64>,
    /// A height that has a line, from which the others are counted
    #[arg(
        long,
        value_name = "HEIGHT",
        allow_hyphen_values = true,
        default_value_t = 0.0,
        conflicts_with = "at"
    )]
    base: f64,
    /// Lines at these heights alone, with commas between them
    #[arg(
        long,
        value_name = "HEIGHT,...",
        allow_hyphen_values = true,
        value_delimiter = ',',
        conflicts_with = "interval"
    )]
    at: Vec<f64>,
    /// The band to take, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Every so many lines is an index line, counted from --base or from the lowest of --at: on the layer INDEX of a DXF
    /// drawing, and with 1 in the column "index" of the other files
    #[arg(long, value_name = "COUNT")]
    index_every: Option<usize>,
    /// Leave out the lines that end where they begin and are shorter than this, in metres on the ground: specks
    #[arg(long, value_name = "METRES")]
    shortest_ring: Option<f64>,
    #[command(flatten)]
    place: Place,
    /// Replace the result if it exists
    #[arg(long)]
    overwrite: bool,
}

pub fn survey(arguments: &Surveying) -> Result<(), Box<dyn Error>> {
    if arguments.percent && arguments.what != What::Slope {
        wrong("--percent is for slope");
    }
    let usual = Light::USUAL;
    let light = [
        arguments.direction,
        arguments.height,
        arguments.exaggeration,
    ];
    let has_light = light.iter().any(Option::is_some) || arguments.several_sides;
    if has_light && arguments.what != What::Hillshade {
        wrong("--direction, --several-sides, --height and --exaggeration are for hillshade");
    }
    let terrain = match arguments.what {
        What::Slope => Terrain::Slope {
            in_percent: arguments.percent,
        },
        What::Aspect => Terrain::Aspect,
        What::Hillshade => Terrain::Hillshade(Light {
            direction: arguments.direction.unwrap_or(usual.direction),
            height: arguments.height.unwrap_or(usual.height),
            exaggeration: arguments.exaggeration.unwrap_or(usual.exaggeration),
            from_several_sides: arguments.several_sides,
        }),
        What::Ruggedness => Terrain::Ruggedness,
        What::Roughness => Terrain::Roughness,
        What::Position => Terrain::Position,
        What::ProfileCurvature => Terrain::ProfileCurvature,
        What::PlanCurvature => Terrain::PlanCurvature,
        What::MeanCurvature => Terrain::MeanCurvature,
    };
    if arguments.over.is_some() && !terrain.can_be_over_a_distance() {
        wrong("--over is for slope, aspect, hillshade and the curvatures");
    }
    let (band, over) = (arguments.band, arguments.over);
    let sources = slice::from_ref(&arguments.source);
    let (result, changes) = (&arguments.result, &arguments.changes);
    run(
        &Task::Terrain {
            band,
            terrain,
            over,
        },
        sources,
        result,
        changes,
        "Surveying",
    )
}

pub fn colour(arguments: &Colouring) -> Result<(), Box<dyn Error>> {
    let source = sources::open(&arguments.source)?;
    let style = source.style(arguments.style.as_deref())?;
    let sources = slice::from_ref(&arguments.source);
    let (result, changes) = (&arguments.result, &arguments.changes);
    run(
        &Task::Colour(Box::new(style)),
        sources,
        result,
        changes,
        "Colouring",
    )
}

pub fn contour(arguments: &Contouring) -> Result<(), Box<dyn Error>> {
    let levels = match arguments.interval {
        Some(interval) => Levels::Every {
            interval,
            base: arguments.base,
        },
        None => Levels::At(arguments.at.clone()),
    };
    let options = geotiffy_core::ConvertOptions {
        overwrite: arguments.overwrite,
        ..arguments.place.options()?
    };
    let source = sources::open(&arguments.source)?;
    let (band, result) = (arguments.band, &arguments.result);
    let marking = ContourOptions {
        index_every: arguments.index_every,
        shortest_ring: arguments.shortest_ring,
    };
    let mut progress = Progress::new("Drawing contours");
    let contours = write_contours(
        &source,
        band,
        &levels,
        &marking,
        result,
        &options,
        &mut |done| progress.update(done),
    )?;
    drop(progress);
    match contours.left_out {
        0 => {}
        1 => note("1 ring shorter than --shortest-ring was left out"),
        count => note(format!(
            "{count} rings shorter than --shortest-ring were left out"
        )),
    }
    if contours.has_lost_degrees {
        note(
            "the drawing is in degrees, which nothing in a DXF file says. With --crs it is in the units of another coordinate system",
        );
    }
    if options.crs.is_some() {
        warn_about(preview_contours(&source, band, &options));
    }
    Ok(())
}
