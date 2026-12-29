//! The command that says what changed between two surveys of the same ground.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{
    ChangeReport, ChangedAreas, Changing, CutAndFill, MOST_POLYGONS, Shift, write_change_areas,
};
use serde_json::{Value, json};

use crate::convert::{polygons, wrong};
use crate::lineup::describe;
use crate::output::{self, Units, number};
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Comparing {
    /// The earlier survey. It is only read
    before: PathBuf,
    /// The later survey, on whose pixels the change is measured. It is only read
    after: PathBuf,
    /// Changes of the height by less than this are ignored, in the unit of the heights of the later survey. By default 0:
    /// none is
    #[arg(long, value_name = "HEIGHT", default_value_t = 0.0)]
    ignore_below: f64,
    /// Write a polygon around each patch of cut and each patch of fill, numbered by volume, into a GeoJSON file, a Shapefile
    /// or a GeoPackage
    #[arg(long, value_name = "FILE")]
    areas: Option<PathBuf>,
    /// Areas of fewer pixels are not numbered, and a note says how much they hold
    #[arg(long, value_name = "PIXELS", default_value_t = 1, requires = "areas")]
    smallest: usize,
    /// More areas than this are an error, before any is drawn
    #[arg(long, value_name = "COUNT", default_value_t = MOST_POLYGONS, requires = "areas")]
    most: usize,
    /// Also the change inside each polygon of a file: GeoJSON, a Shapefile, a GeoPackage, KML or KMZ
    #[arg(long, value_name = "FILE")]
    polygons: Option<PathBuf>,
    /// The layer of that file whose polygons are used, when it holds several, such as a GeoPackage
    #[arg(long, value_name = "NAME", requires = "polygons")]
    polygons_layer: Option<String>,
    /// The column of that file that names the polygons. Without it they have numbers
    #[arg(long, value_name = "COLUMN", requires = "polygons")]
    name: Option<String>,
    /// Write a report into an HTML file: cut, fill and net, also inside each polygon, and a picture of the change
    #[arg(long, value_name = "FILE")]
    report: Option<PathBuf>,
    /// What the report shows sizes in. Without it, metric, with heights in the unit of the file
    #[arg(long, value_enum, value_name = "UNITS", requires = "report")]
    units: Option<Units>,
    /// The band of the later survey, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// The band of the earlier survey, counted from 1
    #[arg(long, value_name = "BAND", default_value_t = 1)]
    before_band: usize,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
    /// Replace the file of areas and the report if they exist
    #[arg(long)]
    overwrite: bool,
}

pub fn run(arguments: &Comparing) -> Result<(), Box<dyn Error>> {
    if arguments.overwrite && arguments.areas.is_none() && arguments.report.is_none() {
        wrong("--overwrite is for the files of --areas and --report, and neither is given");
    }
    let before = sources::open(&arguments.before)?;
    let after = sources::open(&arguments.after)?;
    let (band, before_band) = (arguments.band, arguments.before_band);
    let ignore_below = arguments.ignore_below;
    let outlines = (arguments.polygons.as_ref())
        .map(|file| {
            let layer = arguments.polygons_layer.as_deref();
            polygons(file, layer, arguments.name.as_deref())
        })
        .transpose()?;
    let mut progress = Progress::new("Comparing");
    // Surveys that do not line up cannot say how they are shifted.
    let shift = after
        .find_shift(band, &before, before_band, None, &mut |done| {
            progress.update(done * 0.2)
        })
        .ok()
        .filter(Shift::matters);
    let on_progress = &mut |done| progress.update(0.2 + done * 0.8);
    let (totals, areas) = match &arguments.areas {
        None => {
            let totals =
                after.cut_and_fill(band, &before, before_band, ignore_below, on_progress)?;
            (totals, None)
        }
        Some(result) => {
            let how = Changing {
                ignore_below,
                smallest: arguments.smallest,
                most: arguments.most,
                made_from: arguments.polygons.iter().cloned().collect(),
            };
            let made = write_change_areas(
                &after,
                band,
                &before,
                before_band,
                &how,
                result,
                arguments.overwrite,
                on_progress,
            )?;
            (made.totals, Some(made))
        }
    };
    drop(progress);
    output::note_heights(&before, before_band);
    output::note_heights(&after, band);
    output::note_height_systems(
        (
            &arguments.before.display().to_string(),
            before.info().crs.as_ref(),
        ),
        (
            &arguments.after.display().to_string(),
            after.info().crs.as_ref(),
        ),
        after.info().middle(),
    );
    let within = match &outlines {
        Some(outlines) => {
            let mut progress = Progress::new("Reading");
            let on_progress = &mut |done| progress.update(done);
            after.cut_and_fill_within(
                band,
                &before,
                before_band,
                ignore_below,
                outlines,
                on_progress,
            )?
        }
        None => Vec::new(),
    };
    let within: Option<Vec<(&str, CutAndFill)>> = (outlines.as_ref()).map(|outlines| {
        let names = outlines.list.iter().map(|outline| &*outline.name);
        names.zip(within).collect()
    });
    if let Some(file) = &arguments.report {
        let asked = ChangeReport {
            units: arguments.units.map(Into::into),
            band,
            before: &before,
            before_band,
            ignore_below,
            outlines: outlines.as_ref(),
        };
        let report = {
            let mut progress = Progress::new("Reporting");
            after.change_report(&asked, &mut |done| progress.update(done))?
        };
        let mut sources = vec![arguments.before.as_path(), arguments.after.as_path()];
        sources.extend(arguments.polygons.as_deref());
        sources.extend(arguments.areas.as_deref());
        report.save(file, &sources, arguments.overwrite)?;
    }
    if let Some(shift) = &shift {
        output::note(format_args!(
            "the surveys look shifted. {} Slopes then show as cut and fill that is not there: line them up first, with geotiffy lineup",
            describe(shift, false)
        ));
    }
    let unit = after.info().bands[band - 1].height_unit();
    if arguments.json {
        let mut found = totals_json(&totals);
        let about = json!({
            "before": arguments.before.display().to_string(),
            "after": arguments.after.display().to_string(),
            "ignore_below": number(ignore_below),
            "unit": unit,
            "in_metres": totals.in_metres,
            "shift": shift.as_ref().map(shift_json),
            "areas": areas.as_ref().map(|made| areas_json(made, arguments)),
            "within": within.as_ref().map(|within| {
                let named = within.iter().map(|(name, change)| {
                    let mut found = totals_json(change);
                    found["name"] = (*name).into();
                    found
                });
                named.collect::<Vec<Value>>()
            }),
            "left_out": outlines.as_ref().map(|outlines| outlines.left_out),
        });
        if let (Value::Object(found), Value::Object(about)) = (&mut found, about) {
            found.extend(about);
        }
        return output::print_json(&found);
    }
    let mut text = describe_totals(&totals, ignore_below, unit);
    if let (Some(made), Some(file)) = (&areas, &arguments.areas) {
        text += &describe_areas(
            made,
            &file.display().to_string(),
            arguments.smallest,
            totals.in_metres,
        );
    }
    for (name, change) in within.iter().flatten() {
        write!(text, "\nInside {name}\n").expect("a String takes any text");
        text += &describe_totals(change, ignore_below, unit);
    }
    output::print(&text)
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn totals_json(totals: &CutAndFill) -> Value {
    json!({
        "cut": number(totals.cut),
        "fill": number(totals.fill),
        "net": number(totals.net()),
        "cut_area": number(totals.cut_area),
        "fill_area": number(totals.fill_area),
        "largest_cut": totals.largest_cut.map(number),
        "largest_fill": totals.largest_fill.map(number),
        "ignored_cut": number(totals.ignored_cut),
        "ignored_fill": number(totals.ignored_fill),
        "ignored_area": number(totals.ignored_area),
        "area_without_data": number(totals.area_without_data),
    })
}

fn shift_json(shift: &Shift) -> Value {
    json!({
        "east": number(shift.distance.0),
        "north": number(shift.distance.1),
        "unit": shift.unit,
        "across": number(shift.pixels.0),
        "down": number(shift.pixels.1),
    })
}

fn areas_json(made: &ChangedAreas, arguments: &Comparing) -> Value {
    let areas: Vec<Value> = (made.areas.iter())
        .map(|area| {
            json!({
                "number": area.number,
                "change": if area.is_cut { "cut" } else { "fill" },
                "pixels": area.pixels,
                "area": number(area.area),
                "volume": number(area.volume),
                "largest": number(area.largest),
                "west": number(area.bounds.west),
                "south": number(area.bounds.south),
                "east": number(area.bounds.east),
                "north": number(area.bounds.north),
            })
        })
        .collect();
    json!({
        "file": arguments.areas.as_ref().map(|file| file.display().to_string()),
        "list": areas,
        "left_out": made.left_out,
        "left_out_cut": number(made.left_out_cut),
        "left_out_fill": number(made.left_out_fill),
    })
}

/// The names of volumes and areas.
fn units(in_metres: bool) -> (&'static str, &'static str) {
    match in_metres {
        true => ("m³", "m²"),
        false => ("cubic units", "square units"),
    }
}

fn describe_totals(totals: &CutAndFill, ignore_below: f64, unit: Option<&str>) -> String {
    let (cubic, square) = units(totals.in_metres);
    let unit = unit.map(|unit| format!(" {unit}")).unwrap_or_default();
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<21} {value}").expect("a String takes any text")
    };
    let most = |largest: Option<f64>, how: &str| match largest {
        Some(largest) => format!(", {largest:.3}{unit} {how} at most"),
        None => String::new(),
    };
    line(
        "Cut",
        format!(
            "{:.3} {cubic} on {:.3} {square}{}",
            totals.cut,
            totals.cut_area,
            most(totals.largest_cut, "lower")
        ),
    );
    line(
        "Fill",
        format!(
            "{:.3} {cubic} on {:.3} {square}{}",
            totals.fill,
            totals.fill_area,
            most(totals.largest_fill, "higher")
        ),
    );
    line("Net", format!("{:.3} {cubic}", totals.net()));
    let ignored = match ignore_below > 0.0 {
        true => format!("Smaller than {ignore_below}{unit}"),
        false => "Not changed".to_owned(),
    };
    line(
        &ignored,
        format!(
            "{:.3} {cubic} of cut and {:.3} {cubic} of fill on {:.3} {square}, left out",
            totals.ignored_cut, totals.ignored_fill, totals.ignored_area
        ),
    );
    line(
        "Area without data",
        format!("{:.3} {square}", totals.area_without_data),
    );
    text
}

fn describe_areas(made: &ChangedAreas, file: &str, smallest: usize, in_metres: bool) -> String {
    let (cubic, _) = units(in_metres);
    let count = |count: usize| match count {
        1 => "1 area".to_owned(),
        count => format!("{count} areas"),
    };
    let mut text = format!("{} of cut and fill in {file}", count(made.areas.len()));
    if made.left_out > 0 {
        write!(
            text,
            ", without {} of fewer than {smallest} pixels, which hold {:.3} {cubic} of cut and {:.3} {cubic} of fill",
            count(made.left_out),
            made.left_out_cut,
            made.left_out_fill
        )
        .expect("a String takes any text");
    }
    text + ".\n"
}
