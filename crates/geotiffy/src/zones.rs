//! The commands that sum up parts of a file: zones, and volumes.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use geotiffy_core::{
    Base, Between, Crs, Outlines, Range, Rim, StockpileReport, Values, Volume, Volumes, ZoneName,
    Zoned, Zones,
};
use serde_json::{Value, json};

use crate::convert::{epsg, polygons, wrong};
use crate::output::{self, Units, number};
use crate::profile::Corners;
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Zoning {
    file: PathBuf,
    /// A file whose polygons are the zones: GeoJSON, a Shapefile, a GeoPackage, KML or KMZ
    #[arg(long, value_name = "FILE", required_unless_present = "zones")]
    polygons: Option<PathBuf>,
    /// The layer of that file whose polygons are used, when it holds several, such as a GeoPackage
    #[arg(long, value_name = "NAME", requires = "polygons")]
    polygons_layer: Option<String>,
    /// The column of that file that names the zones. Without it they have numbers
    #[arg(
        long,
        value_name = "COLUMN",
        requires = "polygons",
        conflicts_with = "zones"
    )]
    name: Option<String>,
    /// A file in which the pixels of a zone have the same value
    #[arg(long, value_name = "FILE", conflicts_with = "polygons")]
    zones: Option<PathBuf>,
    /// The band of that file, counted from 1
    #[arg(
        long,
        value_name = "BAND",
        default_value_t = 1,
        requires = "zones",
        conflicts_with = "polygons"
    )]
    zones_band: usize,
    /// The band to sum up, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Also the area of each value in each zone, for a band of whole numbers such as classes
    #[arg(long)]
    values: bool,
    #[command(flatten)]
    form: Form,
}

#[derive(Args)]
struct Form {
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
    /// Print a table with commas, for spreadsheets
    #[arg(long, conflicts_with = "json")]
    csv: bool,
}

#[derive(Args)]
#[group(id = "what", required = true, multiple = false, args = ["level", "base", "against", "between"])]
pub struct Measuring {
    /// The surface
    file: PathBuf,
    /// Compare with this height, in the unit of the surface
    #[arg(long, value_name = "HEIGHT", allow_hyphen_values = true)]
    level: Option<f64>,
    /// Compare with a base that follows from the heights along the outline
    #[arg(long)]
    base: Option<Along>,
    /// Compare with another surface, such as the ground or an earlier survey
    #[arg(long, value_name = "FILE")]
    against: Option<PathBuf>,
    /// The band of that file, counted from 1
    #[arg(
        long,
        value_name = "BAND",
        default_value_t = 1,
        requires = "against",
        conflicts_with_all = ["level", "base", "between"]
    )]
    against_band: usize,
    /// The area between two heights, what lies above the lower one and what is missing below the upper one, in the whole file
    #[arg(
        long,
        value_name = "LOW,HIGH",
        value_parser = limits,
        allow_hyphen_values = true,
        conflicts_with_all = ["outline", "polygons"]
    )]
    between: Option<Range>,
    /// Only inside the polygons of a file, each on its own: GeoJSON, a Shapefile, a GeoPackage, KML or KMZ
    #[arg(long, value_name = "FILE")]
    polygons: Option<PathBuf>,
    /// The layer of that file whose polygons are used, when it holds several, such as a GeoPackage
    #[arg(long, value_name = "NAME", requires = "polygons")]
    polygons_layer: Option<String>,
    /// The column of that file that names the polygons. Without it they have numbers
    #[arg(
        long,
        value_name = "COLUMN",
        requires = "polygons",
        conflicts_with = "outline"
    )]
    name: Option<String>,
    /// Only inside this outline: its corners, each as easting and northing, or longitude and latitude
    #[arg(
        long,
        value_name = "X,Y,X,Y...",
        conflicts_with = "polygons",
        allow_hyphen_values = true
    )]
    outline: Option<Corners>,
    /// The EPSG code of the coordinate system that the outline is given in, if it is another than that of the file
    #[arg(
        long,
        value_name = "EPSG",
        value_parser = epsg,
        requires = "outline",
        conflicts_with = "polygons"
    )]
    outline_crs: Option<u32>,
    /// The band of the surface, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Also the tonnes, from this density in tonnes for each cubic metre
    #[arg(long, value_name = "T/M3", conflicts_with = "between")]
    density: Option<f64>,
    /// Write a report of the piles into an HTML file: every base side by side, and a picture and a section of each pile
    #[arg(long, value_name = "FILE", conflicts_with = "between")]
    report: Option<PathBuf>,
    /// What the report shows sizes in. Without it, metric, with heights in the unit of the file
    #[arg(long, value_enum, value_name = "UNITS", requires = "report")]
    units: Option<Units>,
    /// Replace the report if it exists
    #[arg(long, requires = "report")]
    overwrite: bool,
    #[command(flatten)]
    form: Form,
}

#[derive(Clone, Copy, ValueEnum)]
enum Along {
    /// The tilted plane that comes closest to them, as under a pile on a slope
    Plane,
    /// The lowest of them
    Lowest,
    /// Their mean
    Mean,
}

pub fn zones(arguments: &Zoning) -> Result<(), Box<dyn Error>> {
    let raster = sources::open(&arguments.file)?;
    let layer = arguments.polygons_layer.as_deref();
    let outlines = (arguments.polygons.as_ref())
        .map(|file| polygons(file, layer, arguments.name.as_deref()))
        .transpose()?;
    let other = arguments.zones.as_ref().map(sources::open).transpose()?;
    let zones = match (&outlines, &other) {
        (Some(outlines), _) => Zones::Outlines(outlines),
        (None, Some(raster)) => Zones::Values {
            raster,
            band: arguments.zones_band,
        },
        (None, None) => unreachable!("clap asks for one of them"),
    };
    let zoned = {
        let mut progress = Progress::new("Reading");
        raster.zones(arguments.band, &zones, &mut |done| progress.update(done))?
    };
    let value_table = match arguments.values {
        true => Some(zoned.value_table().ok_or(
            "--values needs a band of whole numbers, such as classes, with at most 5000000 different values in all zones together",
        )?),
        false => None,
    };
    if arguments.form.csv {
        let table = value_table.unwrap_or_else(|| zoned.table());
        return output::print(&table.csv());
    }
    let unit = raster.info().bands[arguments.band - 1].unit.as_deref();
    if arguments.form.json {
        return output::print_json(&json!({
            "file": raster.info().path.display().to_string(),
            "band": arguments.band,
            "unit": unit,
            "area_in_square_metres": zoned.in_metres,
            "left_out": outlines.as_ref().map(|outlines| outlines.left_out),
            "zones": zones_as_json(&zoned, arguments.values),
        }));
    }
    let mut text = describe_zones(&zoned);
    if arguments.values {
        text += &describe_values(&zoned);
    }
    output::print(&text)
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn zones_as_json(zoned: &Zoned, with_values: bool) -> Vec<Value> {
    (zoned.zones.iter())
        .map(|zone| {
            let value = |pick: fn(&Values) -> f64| zone.values.as_ref().map(pick).map(number);
            let mut found = json!({
                "zone": match &zone.name {
                    ZoneName::Text(name) => name.as_str().into(),
                    ZoneName::Value(value) => number(*value),
                },
                "pixels": zone.pixels,
                "area": zone.area,
                "area_without_data": zone.area_without_data,
                "sum": number(zone.sum),
                "mean": value(|values| values.mean),
                "lowest": value(|values| values.lowest),
                "highest": value(|values| values.highest),
                "standard_deviation": value(|values| values.standard_deviation),
                "most_common": zone.most_common.map(number),
            });
            if with_values {
                let areas = zone.value_areas.iter().flatten().map(|it| {
                    json!({
                        "value": number(it.value),
                        "pixels": it.pixels,
                        "area": it.area,
                        "percent": zone.percent(it.area),
                    })
                });
                found["values"] = areas.collect();
            }
            found
        })
        .collect()
}

/// Below the zones, for each the area of each value in it, in the unit of the zones above, and in percent of its area with data.
fn describe_values(zoned: &Zoned) -> String {
    let area = area_unit(zoned);
    let mut rows = vec![["Zone", "Value", "Pixels", area, "Percent"].map(str::to_owned)];
    for zone in &zoned.zones {
        for found in zone.value_areas.iter().flatten() {
            rows.push([
                zone.name.to_string(),
                found.value.to_string(),
                found.pixels.to_string(),
                format!("{:.3}", found.area),
                format!("{:.2}", zone.percent(found.area)),
            ]);
        }
    }
    format!("\nThe area of each value in each zone:\n{}", aligned(rows))
}

/// Rows of text, each column as wide as its widest cell.
fn aligned<const COLUMNS: usize>(rows: Vec<[String; COLUMNS]>) -> String {
    let widths: [usize; COLUMNS] = std::array::from_fn(|column| {
        let lengths = rows.iter().map(|row| row[column].chars().count());
        lengths.max().unwrap_or_default()
    });
    let mut text = String::new();
    for row in rows {
        let mut line = String::new();
        for (cell, width) in row.iter().zip(widths) {
            write!(line, "{cell:<width$}  ").expect("a String takes any text");
        }
        text += line.trim_end();
        text.push('\n');
    }
    text
}

fn area_unit(zoned: &Zoned) -> &'static str {
    match zoned.in_metres {
        true => "Square metres",
        false => "Square units",
    }
}

fn describe_zones(zoned: &Zoned) -> String {
    let area = area_unit(zoned);
    let mut rows = vec![["Zone", "Pixels", area, "Mean", "Lowest", "Highest"].map(str::to_owned)];
    rows.extend(zoned.zones.iter().map(|zone| {
        let value = |pick: fn(&Values) -> f64| {
            let value = zone.values.as_ref().map(pick);
            value.map_or_else(|| "no data".into(), |value| value.to_string())
        };
        [
            zone.name.to_string(),
            zone.pixels.to_string(),
            format!("{:.3}", zone.area),
            value(|values| values.mean),
            value(|values| values.lowest),
            value(|values| values.highest),
        ]
    }));
    aligned(rows)
}

/// Two numbers with a comma between them, the second not lower than the first.
fn limits(text: &str) -> Result<Range, String> {
    let parts: Vec<&str> = text.split(',').collect();
    let numbers: Option<Vec<f64>> = parts.iter().map(|part| part.trim().parse().ok()).collect();
    match numbers.as_deref() {
        Some(&[low, high]) => Range::new(low, high)
            .ok_or_else(|| "the first height must not be higher than the second".to_owned()),
        _ => Err("two heights with a comma between them, such as 100,120.5".to_owned()),
    }
}

pub fn volume(arguments: &Measuring) -> Result<(), Box<dyn Error>> {
    if let Some(limits) = arguments.between {
        return between(arguments, limits);
    }
    let outline_of = |corners: &Corners| match corners.0.len() {
        0..3 => wrong("--outline takes three corners or more"),
        _ => vec![corners.0.clone()],
    };
    let outline = arguments.outline.as_ref().map(outline_of);
    if arguments.base.is_some() && outline.is_none() && arguments.polygons.is_none() {
        wrong("--base needs --outline or --polygons: it follows from the heights along them");
    }
    if arguments.report.is_some() && outline.is_none() && arguments.polygons.is_none() {
        wrong("--report needs --outline or --polygons: it is a report of the piles inside them");
    }
    if let Some(density) = arguments.density
        && !(density.is_finite() && density > 0.0)
    {
        wrong("--density takes a number more than 0, in tonnes for each cubic metre");
    }
    let raster = sources::open(&arguments.file)?;
    let outlines = match (&arguments.polygons, outline) {
        (Some(file), _) => {
            let layer = arguments.polygons_layer.as_deref();
            Some(polygons(file, layer, arguments.name.as_deref())?)
        }
        (None, Some(polygon)) => {
            let crs = arguments.outline_crs.map(Crs::from_epsg).transpose()?;
            Some(Outlines::one(polygon, crs))
        }
        (None, None) => None,
    };
    let other = arguments.against.as_ref().map(sources::open).transpose()?;
    let base = match (arguments.level, arguments.base, &other) {
        (Some(level), ..) => Base::Level(level),
        (None, Some(along), _) => Base::Rim(match along {
            Along::Plane => Rim::Plane,
            Along::Lowest => Rim::Lowest,
            Along::Mean => Rim::Mean,
        }),
        (None, None, Some(raster)) => Base::Raster {
            raster,
            band: arguments.against_band,
        },
        (None, None, None) => unreachable!("clap asks for one of them"),
    };
    let found = {
        let mut progress = Progress::new("Reading");
        raster.volumes(arguments.band, outlines.as_ref(), &base, &mut |done| {
            progress.update(done)
        })?
    };
    output::note_heights(&raster, arguments.band);
    if let (Some(other), Some(file)) = (&other, &arguments.against) {
        output::note_heights(other, arguments.against_band);
        output::note_height_systems(
            (
                &arguments.file.display().to_string(),
                raster.info().crs.as_ref(),
            ),
            (&file.display().to_string(), other.info().crs.as_ref()),
            raster.info().middle(),
        );
    }
    if arguments.density.is_some() && !found.in_metres {
        return Err("--density needs a surface in metres, since the density is in tonnes for each cubic metre".into());
    }
    if let (Some(file), Some(outlines)) = (&arguments.report, &outlines) {
        let asked = StockpileReport {
            units: arguments.units.map(Into::into),
            band: arguments.band,
            chosen: Some(&base),
            density: arguments.density,
        };
        let report = {
            let mut progress = Progress::new("Reporting");
            raster.stockpile_report(outlines, &asked, &mut |done| progress.update(done))?
        };
        let mut sources = vec![arguments.file.as_path()];
        sources.extend(arguments.against.as_deref());
        sources.extend(arguments.polygons.as_deref());
        report.save(file, &sources, arguments.overwrite)?;
    }
    if arguments.form.csv {
        return output::print(&found.table().csv());
    }
    let unit = raster.info().bands[arguments.band - 1].height_unit();
    if arguments.form.json {
        return output::print_json(&json!({
            "file": raster.info().path.display().to_string(),
            "band": arguments.band,
            "unit": unit,
            "in_metres": found.in_metres,
            "left_out": (arguments.polygons.as_ref()).and(outlines.as_ref().map(|outlines| outlines.left_out)),
            "density": arguments.density,
            "volumes": volumes_as_json(&found, arguments.density),
        }));
    }
    output::print(&describe_volumes(&found, unit, arguments.density))
}

fn between(arguments: &Measuring, limits: Range) -> Result<(), Box<dyn Error>> {
    let raster = sources::open(&arguments.file)?;
    let found = {
        let mut progress = Progress::new("Reading");
        raster.between(arguments.band, limits, &mut |done| progress.update(done))?
    };
    output::note_heights(&raster, arguments.band);
    if arguments.form.csv {
        return output::print(&found.table().csv());
    }
    let unit = raster.info().bands[arguments.band - 1].unit.as_deref();
    if arguments.form.json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        return output::print_json(&json!({
            "file": raster.info().path.display().to_string(),
            "band": arguments.band,
            "unit": unit,
            "in_metres": found.in_metres,
            "lower": limits.low(),
            "upper": limits.high(),
            "area": found.area,
            "above_lower": found.above.map(number),
            "below_upper": found.below.map(number),
        }));
    }
    output::print(&describe_between(&found, unit))
}

fn describe_between(found: &Between, unit: Option<&str>) -> String {
    let (cubic, square) = match found.in_metres {
        true => ("m³", "m²"),
        false => ("cubic units", "square units"),
    };
    let unit = unit.map(|unit| format!(" {unit}")).unwrap_or_default();
    let (low, high) = (found.limits.low(), found.limits.high());
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<21} {value}").expect("a String takes any text")
    };
    line("Between", format!("{low} and {high}{unit}"));
    line("Area", format!("{:.3} {square}", found.area));
    if let (Some(above), Some(below)) = (found.above, found.below) {
        line(&format!("Above {low}{unit}"), format!("{above:.3} {cubic}"));
        line(
            &format!("Below {high}{unit}"),
            format!("{below:.3} {cubic}"),
        );
    }
    text
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn volumes_as_json(found: &Volumes, density: Option<f64>) -> Vec<Value> {
    (found.volumes.iter())
        .map(|volume| {
            let tonnes =
                |pick: fn(&Volume) -> f64| density.map(|density| number(pick(volume) * density));
            json!({
                "outline": volume.name,
                "above": number(volume.above),
                "below": number(volume.below),
                "net": number(volume.net()),
                "area": volume.area,
                "area_without_data": volume.area_without_data,
                "base_lowest": volume.base.map(|base| number(base.0)),
                "base_highest": volume.base.map(|base| number(base.1)),
                "outline_with_data": volume.rim_with_data,
                "above_tonnes": tonnes(|it| it.above),
                "below_tonnes": tonnes(|it| it.below),
                "net_tonnes": tonnes(Volume::net),
            })
        })
        .collect()
}

fn describe_volumes(found: &Volumes, unit: Option<&str>, density: Option<f64>) -> String {
    let (cubic, square) = match found.in_metres {
        true => ("m³", "m²"),
        false => ("cubic units", "square units"),
    };
    let unit = unit.map(|unit| format!(" {unit}")).unwrap_or_default();
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<21} {value}").expect("a String takes any text")
    };
    for volume in &found.volumes {
        if let Some(name) = volume.name.as_ref().filter(|_| found.volumes.len() > 1) {
            line("Outline", name.clone());
        }
        line("Above the base", format!("{:.3} {cubic}", volume.above));
        line("Below the base", format!("{:.3} {cubic}", volume.below));
        line("Net", format!("{:.3} {cubic}", volume.net()));
        if let Some(density) = density {
            line(
                "Above, in tonnes",
                format!("{:.3} t", volume.above * density),
            );
            line(
                "Below, in tonnes",
                format!("{:.3} t", volume.below * density),
            );
            line("Net, in tonnes", format!("{:.3} t", volume.net() * density));
        }
        line("Area", format!("{:.3} {square}", volume.area));
        line(
            "Area without data",
            format!("{:.3} {square}", volume.area_without_data),
        );
        if let Some((low, high)) = volume.base {
            let base = match low == high {
                true => format!("{low}{unit}"),
                false => format!("{low} to {high}{unit}"),
            };
            line("Base", base);
        }
        if let Some(share) = volume.rim_with_data {
            line("Outline with data", format!("{:.2}%", share * 100.0));
        }
    }
    text
}
