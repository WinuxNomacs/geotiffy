//! The command that finds every place where water stands after rain.

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::Args;
use geotiffy_core::{
    AfterRain, Crs, Features, GREEN, PlacedRaster, Pond, PondCheck, PondReport, Rain, RainSurface,
    RainedPond, SmallPonds, Soft, Standing, StandingWater, read_pond_checks,
};
use serde_json::{Value, json};

use crate::convert::{epsg, wrong};
use crate::not_ground::Finding;
use crate::output::{self, Units, number};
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
    /// Let so much rain fall, in millimetres, in place of filling every hollow: what stands then, and what runs off. All of it at once:
    /// nothing is said about time
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    rain: Option<f64>,
    /// How much of the rain on soft ground soaks in, in percent: your own estimate, which depends on the soil and on how wet it is
    #[arg(long, value_name = "PERCENT", allow_negative_numbers = true, requires_all = ["rain", "told"])]
    soaks: Option<f64>,
    /// A picture in colour, such as the orthophoto of the survey. For --soaks, what is green in it is soft ground, as soft-ground
    /// finds it, and the map of --report shows it under the water
    #[arg(long, value_name = "FILE", group = "told")]
    picture: Option<PathBuf>,
    /// A file that says where the ground is soft, such as a corrected one of soft-ground: where it has data other than 0
    #[arg(long, value_name = "FILE", requires = "soaks", group = "told")]
    soft: Option<PathBuf>,
    /// A layer of ponds that says what was seen on site, in its columns state, measured, on_path and note: each pond gets what
    /// the polygon at its place says
    #[arg(long, value_name = "FILE")]
    checked: Option<PathBuf>,
    /// The layer of that file, when it holds several, such as a GeoPackage
    #[arg(long, value_name = "NAME", requires = "checked")]
    checked_layer: Option<String>,
    /// Write a report into an HTML file: a map of the ponds, a table for each group, the places for ice and what nobody has seen
    #[arg(long, value_name = "FILE")]
    report: Option<PathBuf>,
    /// What the report shows sizes in. Without it, metric
    #[arg(long, value_enum, value_name = "UNITS", requires = "report")]
    units: Option<Units>,
    /// The band of the heights, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Replace the result and the report if they exist
    #[arg(long)]
    overwrite: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    if arguments.overwrite && arguments.result.is_none() && arguments.report.is_none() {
        wrong("--overwrite is for the result and the file of --report, and neither is given");
    }
    if arguments.picture.is_some() && arguments.soaks.is_none() && arguments.report.is_none() {
        wrong(
            "--picture says where the ground is soft for --soaks, or is the map of --report, and neither is given",
        );
    }
    let surface = sources::open(&arguments.source)?;
    let marks = arguments.kinds.as_ref().map(sources::open).transpose()?;
    output::note_heights(&surface, arguments.band);
    let path = surface.info().path.clone();
    let picture = arguments.picture.as_ref().map(sources::open).transpose()?;
    let soft = arguments.soft.as_ref().map(sources::open).transpose()?;
    let mut sources: Vec<&Path> = (marks.iter().chain(&picture).chain(&soft))
        .map(|marks| marks.info().path.as_path())
        .collect();
    sources.extend(arguments.checked.as_deref());
    let checked = match &arguments.checked {
        Some(file) => {
            let mut progress = Progress::new("Reading");
            let layer = arguments.checked_layer.as_deref();
            let layer = Features::open_layer(file, layer, &mut |done| progress.update(done))?;
            Some(read_pond_checks(&layer, surface.info().crs.as_ref())?)
        }
        None => None,
    };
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
    let rain = arguments.rain.map(|rain| Rain {
        depth: rain / 1000.0,
        soaks: arguments.soaks.unwrap_or(0.0) / 100.0,
    });
    // Known before the work.
    rain.as_ref().map(Rain::check).transpose()?;
    if let Some(result) = &arguments.result {
        StandingWater::check_result(result, &path, &sources, arguments.overwrite)?;
    }
    if let Some(report) =
        (arguments.report.as_ref()).filter(|it| !arguments.overwrite && it.exists())
    {
        return Err(format!("cannot write {}: it exists already", report.display()).into());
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
    let needs_runoff = rain.is_some() || arguments.report.is_some() || checked.is_some();
    let (ground, water, runoff, after) = {
        let mut progress = Progress::new("Finding standing water");
        let ground = RainSurface::new(&surface, arguments.band, standing, &mut |done| {
            progress.update(done * 0.6)
        })?;
        let drains = PlacedRaster::new(surface, map.as_ref())?.pixels_at(&arguments.drain);
        let water = ground.standing_water(&drains, small, &mut |done| {
            progress.update(0.6 + done * 0.2)
        })?;
        let mut runoff = match needs_runoff {
            true => Some(ground.runoff(&water, &mut |done| progress.update(0.8 + done * 0.1))?),
            false => None,
        };
        let after = match (rain, &mut runoff) {
            (Some(rain), Some(runoff)) => {
                let soft = match (&picture, &soft) {
                    (Some(picture), _) if arguments.soaks.is_some() => {
                        Some(Soft::Green(picture, GREEN))
                    }
                    (_, Some(marks)) => Some(Soft::Marked(marks)),
                    _ => None,
                };
                if let Some(soft) = soft {
                    ground.soften(&water, runoff, soft, &mut |done| {
                        progress.update(0.9 + done * 0.1)
                    })?;
                }
                Some(runoff.after(rain)?)
            }
            _ => None,
        };
        (ground, water, runoff, after)
    };
    // Each pond has what the first polygon at its place says.
    let mut checks: Vec<Option<PondCheck>> = vec![None; water.ponds().len()];
    let mut lost = 0;
    if let (Some(checked), Some(runoff)) = (checked, &runoff) {
        let places: Vec<(f64, f64)> = checked.iter().map(|check| check.place).collect();
        let ponds = ground.ponds_at(&water, runoff, &places)?;
        for (check, pond) in checked.into_iter().zip(ponds) {
            match pond {
                Some(pond) if checks[pond].is_none() => checks[pond] = Some(check),
                Some(_) => {}
                None => lost += 1,
            }
        }
        if lost > 0 {
            output::note(format_args!(
                "{lost} of the places that were looked at on site hold no pond now"
            ));
        }
    }
    if let Some(result) = &arguments.result {
        let mut progress = Progress::new("Drawing the ponds");
        let mut on_progress = |done| progress.update(done);
        let overwrite = arguments.overwrite;
        let drawn = match (&runoff, &after) {
            _ if water.ponds().is_empty() => 0,
            (Some(runoff), Some(after)) => {
                let of = (&ground, &water, after);
                runoff.write_checked(of, result, &sources, overwrite, &checks, &mut on_progress)?
            }
            _ => {
                water.write_checked(result, &sources, overwrite, &checks, &mut on_progress)?;
                water.ponds().len()
            }
        };
        drop(progress);
        if drawn == 0 {
            output::note("there is no pond, so no file was written");
        }
    }
    if let (Some(file), Some(runoff)) = (&arguments.report, &runoff) {
        let asked = PondReport {
            after: after.as_ref(),
            checks: &checks,
            lost,
            drains: arguments.drain.len(),
            picture: picture.as_ref(),
            units: arguments.units.map(Into::into),
        };
        let report = {
            let mut progress = Progress::new("Reporting");
            ground.pond_report(&water, runoff, &asked, &mut |done| progress.update(done))?
        };
        let mut all = vec![path.as_path()];
        all.extend(&sources);
        all.extend(arguments.result.as_deref());
        report.save(file, &all, arguments.overwrite)?;
    }
    if arguments.json {
        let mut json = as_json(&water, after.as_ref(), &path, arguments.band);
        if arguments.checked.is_some() {
            json["not_found"] = json!(lost);
            for (pond, check) in json["ponds"]
                .as_array_mut()
                .into_iter()
                .flatten()
                .zip(&checks)
            {
                pond["seen"] = check.as_ref().map_or(Value::Null, |check| {
                    json!({
                        "state": check.state.name(),
                        "measured": check.measured,
                        "on_path": check.on_path,
                        "note": check.note,
                    })
                });
            }
        }
        return output::print_json(&json);
    }
    output::print(&describe(&water, after.as_ref()))
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn as_json(water: &StandingWater, after: Option<&AfterRain>, path: &Path, band: usize) -> Value {
    let at = |(x, y): (f64, f64)| json!({ "x": x, "y": y });
    let ponds = water.ponds().iter().enumerate().map(|(index, pond)| {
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
            "after_rain": after.map(|after| {
                let pond = after.ponds[index];
                json!({
                    "volume": pond.volume,
                    "share": pond.share,
                    "depth": pond.depth,
                    "area": pond.area,
                })
            }),
        })
    });
    json!({
        "file": path.display().to_string(),
        "band": band,
        "unit": water.unit,
        "in_metres": water.in_metres(),
        "smaller": water.smaller(),
        "ponds": ponds.collect::<Vec<Value>>(),
        "rain": after.map(|after| json!({
            "millimetres": after.rain.depth * 1000.0,
            "soaks_percent": after.rain.soaks * 100.0,
            "fell": after.fell,
            "soaked": after.soaked,
            "left": after.left,
            "stands": after.stands,
            "elsewhere": after.elsewhere,
        })),
    })
}

fn describe(water: &StandingWater, after: Option<&AfterRain>) -> String {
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
    if let Some(after) = after {
        text += &rain_text(after, cubic);
    }
    for pond in ponds.iter().take(LISTED) {
        let unit = (water.unit.as_ref()).map_or_else(String::new, |unit| format!(" {unit}"));
        writeln!(
            text,
            "{:>4}  {}: {:.3}{unit} deep, {:.2} {square}, {:.3} {cubic}{}, at {}, {}{}",
            pond.number,
            place_text(pond),
            pond.depth,
            pond.area,
            pond.volume,
            after.map_or_else(String::new, |it| {
                share_text(&it.ponds[pond.number as usize - 1], &unit, square)
            }),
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

/// What became of the rain.
fn rain_text(after: &AfterRain, cubic: &str) -> String {
    let full = after.ponds.iter().filter(|pond| pond.share >= FULL).count();
    let mut text = format!(
        "Of {:.3} {cubic} of rain, {:.3} stand there, {:.3} stand in smaller hollows and {:.3} leave the survey",
        after.fell, after.stands, after.elsewhere, after.left
    );
    if after.rain.soaks > 0.0 {
        write!(text, ". {:.3} soak in", after.soaked).expect(FITS);
    }
    writeln!(text, ". {full} of {} are full.", after.ponds.len()).expect(FITS);
    text
}

/// So much of a pond is as good as all of it.
const FULL: f64 = 0.9995;

/// How full a pond is.
fn share_text(pond: &RainedPond, unit: &str, square: &str) -> String {
    match pond.share {
        share if share >= FULL => ", full".to_owned(),
        share if share < 0.0005 => ", dry".to_owned(),
        share => format!(
            ", {:.1} % full: {:.3}{unit} deep on {:.2} {square}",
            share * 100.0,
            pond.depth,
            pond.area
        ),
    }
}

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
