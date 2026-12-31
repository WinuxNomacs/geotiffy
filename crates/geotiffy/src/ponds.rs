//! The command that finds every place where water stands after rain.

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::Args;
use geotiffy_core::{Crs, PlacedRaster, Pond, RainSurface, SmallPonds, Standing, StandingWater};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::not_ground::Finding;
use crate::output::{self, number};
use crate::progress::Progress;
use crate::sources;
use crate::water::place;

/// How many are listed when there are more, unless JSON is asked for.
const LISTED: usize = 20;

#[derive(Args)]
pub struct Arguments {
    /// The heights, such as the surface of a drone survey. It is only read
    source: PathBuf,
    /// Draw a polygon around each pond into this GeoJSON file, Shapefile or GeoPackage
    result: Option<PathBuf>,
    /// A file that says what stands on the ground, such as a corrected one of not-ground --kinds: 2 where a building stands, and
    /// 1 where a tree or something else does. Without it, that is worked out
    #[arg(long, value_name = "FILE", conflicts_with_all = ["window", "slope", "threshold", "scalar", "cell"])]
    kinds: Option<PathBuf>,
    /// The heights are those of the ground already: take nothing off
    #[arg(long, conflicts_with_all = ["kinds", "window", "slope", "threshold", "scalar", "cell"])]
    as_is: bool,
    #[command(flatten)]
    finding: Finding,
    /// A place where water leaves, such as a drain, as easting and northing, or longitude and latitude: the lowest place within
    /// 30 cm of it. Can be given more than once
    #[arg(long, value_name = "X,Y", value_parser = place, allow_hyphen_values = true)]
    drain: Vec<(f64, f64)>,
    /// The EPSG code of the coordinate system that the drains are given in, if it is another than that of the file
    #[arg(long, value_name = "EPSG", value_parser = epsg, requires = "drain")]
    drain_crs: Option<u32>,
    /// Leave out ponds less deep than this, in metres
    #[arg(long, value_name = "METRES", default_value_t = SmallPonds::default().depth)]
    least_depth: f64,
    /// Leave out ponds with less area than this, in square metres
    #[arg(long, value_name = "M2", default_value_t = SmallPonds::default().area)]
    least_area: f64,
    /// The band of the heights, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Replace the result if it exists
    #[arg(long, requires = "result")]
    overwrite: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let surface = sources::open(&arguments.source)?;
    let marks = arguments.kinds.as_ref().map(sources::open).transpose()?;
    output::note_heights(&surface, arguments.band);
    let path = surface.info().path.clone();
    let sources: Vec<&Path> = (marks.iter())
        .map(|marks| marks.info().path.as_path())
        .collect();
    let map = match arguments.drain_crs {
        Some(_) if surface.info().crs.is_none() => {
            return Err(
                "the file names no coordinate system, so the drains cannot be converted to it"
                    .into(),
            );
        }
        Some(code) => Some(Crs::from_epsg(code)?),
        None => surface.info().crs.clone(),
    };
    if let Some(result) = &arguments.result {
        // Known before the work.
        StandingWater::check_result(result, &path, &sources, arguments.overwrite)?;
    }
    let standing = match &marks {
        _ if arguments.as_is => None,
        Some(marks) => Some(Standing::Marked(marks)),
        None => Some(Standing::Found(arguments.finding.filter())),
    };
    let small = SmallPonds {
        depth: arguments.least_depth,
        area: arguments.least_area,
    };
    let water = {
        let mut progress = Progress::new("Finding standing water");
        let ground = RainSurface::new(&surface, arguments.band, standing, &mut |done| {
            progress.update(done * 0.6)
        })?;
        let drains = PlacedRaster::new(surface, map.as_ref())?.pixels_at(&arguments.drain);
        ground.standing_water(&drains, small, &mut |done| {
            progress.update(0.6 + done * 0.4)
        })?
    };
    if let Some(result) = &arguments.result {
        if water.ponds().is_empty() {
            output::note("there is no pond, so no file was written");
        } else {
            let mut progress = Progress::new("Drawing the ponds");
            water.write(result, &sources, arguments.overwrite, &mut |done| {
                progress.update(done)
            })?;
        }
    }
    if arguments.json {
        return output::print_json(&as_json(&water, &path, arguments.band));
    }
    output::print(&describe(&water))
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn as_json(water: &StandingWater, path: &Path, band: usize) -> Value {
    let at = |(x, y): (f64, f64)| json!({ "x": x, "y": y });
    let ponds = water.ponds().iter().map(|pond| {
        json!({
            "number": pond.number,
            "place": pond.place.name(),
            "deepest": at(pond.deepest),
            "depth": number(pond.depth),
            "level": number(pond.level),
            "area": pond.area,
            "volume": number(pond.volume),
            "drains": pond.drains,
            "spill": at(pond.spill),
            "unseen": pond.unseen,
            "held_by": pond.held_by.map(|it| json!({
                "kind": it.name(),
                "height": it.height(),
            })),
        })
    });
    json!({
        "file": path.display().to_string(),
        "band": band,
        "unit": water.unit,
        "in_metres": water.in_metres(),
        "smaller": water.smaller(),
        "ponds": ponds.collect::<Vec<Value>>(),
    })
}

fn describe(water: &StandingWater) -> String {
    let (square, cubic) = match water.in_metres() {
        true => ("m²", "m³"),
        false => ("square units", "cubic units"),
    };
    let ponds = water.ponds();
    let mut text = match ponds.len() {
        0 => "No place holds water".to_owned(),
        1 => "1 place holds water".to_owned(),
        count => format!("{count} places hold water"),
    };
    match water.smaller() {
        0 => text += ".\n",
        1 => text += ". 1 smaller one was left out.\n",
        smaller => writeln!(text, ". {smaller} smaller ones were left out.").expect(FITS),
    }
    for pond in ponds.iter().take(LISTED) {
        let unit = (water.unit.as_ref()).map_or_else(String::new, |unit| format!(" {unit}"));
        writeln!(
            text,
            "{:>4}  {}: {:.3}{unit} deep, {:.2} {square}, {:.3} {cubic}, at {}, {}{}",
            pond.number,
            place_text(pond),
            pond.depth,
            pond.area,
            pond.volume,
            pond.deepest.0,
            pond.deepest.1,
            notes(pond),
        )
        .expect(FITS);
    }
    if ponds.len() > LISTED {
        writeln!(text, "      and {} more, with --json", ponds.len() - LISTED).expect(FITS);
    }
    text
}

const FITS: &str = "a String takes any text";

fn place_text(pond: &Pond) -> &'static str {
    match pond.place {
        geotiffy_core::PondPlace::Ground => "On the ground",
        geotiffy_core::PondPlace::AgainstBuilding => "Against a building",
        geotiffy_core::PondPlace::Roof => "On a roof",
    }
}

fn notes(pond: &Pond) -> String {
    use geotiffy_core::Holding;
    let mut text = match pond.held_by {
        Some(Holding::Step(height)) => format!(", held by a step of {:.0} cm", height * 100.0),
        Some(Holding::Rise(_)) => ", held by ground that rises".to_owned(),
        None => String::new(),
    };
    if pond.unseen >= 0.005 {
        write!(text, ", {:.0} % not seen", pond.unseen * 100.0).expect(FITS);
    }
    text
}
