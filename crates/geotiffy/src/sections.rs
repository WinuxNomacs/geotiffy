//! The command that draws sections across a line, and measures the cut and fill between two surfaces in them.

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::Args;
use geotiffy_core::{Crs, PlacedRaster, ProfileValues, Raster, Ruler, Sections, SectionsCompared};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::output::{self, number};
use crate::profile::Corners;
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    /// The surfaces to look at. With two, the cut and fill of the second against the first. They are only read
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// The corners of the line, each as easting and northing, or longitude and latitude
    #[arg(
        long,
        value_name = "X,Y,X,Y...",
        required = true,
        allow_hyphen_values = true
    )]
    line: Corners,
    /// The EPSG code of the coordinate system that the line is given in, if it is another than that of the first file
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    line_crs: Option<u32>,
    /// How far apart the sections lie along the line, in metres, or in units of the map where it has none
    #[arg(long, value_name = "DISTANCE")]
    every: f64,
    /// How wide each section is, half on each side of the line
    #[arg(long, value_name = "DISTANCE")]
    width: f64,
    /// The band to look at in each file, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Write a drawing of the sections into a DXF file, each flat and one under the other
    #[arg(long, value_name = "FILE")]
    drawing: Option<PathBuf>,
    /// Replace the drawing if it exists
    #[arg(long, requires = "drawing")]
    overwrite: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
    /// Print each place of each section with its values, with commas, for spreadsheets
    #[arg(long, conflicts_with = "json")]
    csv: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let rasters: Vec<Raster> = (arguments.files.iter())
        .map(sources::open)
        .collect::<Result<_, _>>()?;
    let first = rasters[0].info();
    let map = match arguments.line_crs {
        Some(_) if first.crs.is_none() => {
            return Err(
                "the first file names no coordinate system, so the line cannot be converted to it"
                    .into(),
            );
        }
        Some(code) => Some(Crs::from_epsg(code)?),
        None => first.crs.clone(),
    };
    let placed: Vec<PlacedRaster> = (rasters.into_iter())
        .map(|raster| PlacedRaster::new(raster, map.as_ref()))
        .collect::<Result<_, _>>()?;
    let step = (placed.iter())
        .map(PlacedRaster::shorter_side)
        .fold(f64::INFINITY, f64::min);
    let ruler = Ruler::new(map.as_ref())?;
    let sections = Sections::across(
        &arguments.line.0,
        &ruler,
        arguments.every,
        arguments.width,
        step,
    )?;
    let names = column_names(&arguments.files);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut progress = Progress::new("Reading");
    let two = placed.len() == 2;
    let share = if two { 0.5 } else { 1.0 };
    let bands: Vec<(&PlacedRaster, usize)> = placed.iter().map(|it| (it, arguments.band)).collect();
    let values = sections.values(&bands, &mut |done| progress.update(done * share))?;
    let compared = match two {
        true => {
            let compared = sections.compare(&values, 0, 1)?;
            let (before, after) = (placed[0].raster(), placed[1].raster());
            output::note_heights(before, arguments.band);
            output::note_heights(after, arguments.band);
            output::note_height_systems(
                (
                    &arguments.files[0].display().to_string(),
                    before.info().crs.as_ref(),
                ),
                (
                    &arguments.files[1].display().to_string(),
                    after.info().crs.as_ref(),
                ),
                after.info().middle(),
            );
            let grid = sections.volumes_in_strip(
                (before, arguments.band),
                (after, arguments.band),
                map.as_ref(),
                &mut |done| progress.update(0.5 + done * 0.5),
            )?;
            Some((compared, grid))
        }
        false => None,
    };
    drop(progress);
    if let Some(drawing) = &arguments.drawing {
        let sources: Vec<&Path> = arguments.files.iter().map(PathBuf::as_path).collect();
        sections.write_drawing(&values, &names, drawing, &sources, arguments.overwrite)?;
    }
    if let Some(&(one, other)) = sections.crossing.first() {
        output::note(format_args!(
            "{} pairs of sections cross each other, such as {} and {}, where the line bends sharply for their width: make them narrower, or the line smoother",
            sections.crossing.len(),
            one + 1,
            other + 1
        ));
    }
    if arguments.csv {
        return output::print(&sections.table(&values, &names).csv());
    }
    if arguments.json {
        return output::print_json(&as_json(arguments, &sections, &values, compared.as_ref()));
    }
    output::print(&describe(
        arguments,
        &sections,
        &values,
        &names,
        compared.as_ref(),
    ))
}

/// What each file is called in a table and a drawing: its name without the ending, and a number after it when two are alike.
fn column_names(files: &[PathBuf]) -> Vec<String> {
    let stems: Vec<String> = (files.iter())
        .map(|file| {
            file.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    (stems.iter().enumerate())
        .map(
            |(index, stem)| match stems.iter().filter(|it| *it == stem).count() {
                1 => stem.clone(),
                _ => format!("{stem}_{}", index + 1),
            },
        )
        .collect()
}

/// The value of a surface where a section crosses the line.
fn on_line(sections: &Sections, values: &[Vec<ProfileValues>], section: usize) -> Vec<Option<f64>> {
    let it = &sections.list[section];
    let middle = (it.across.points.iter()).position(|point| point.place == it.centre);
    (values[section].iter())
        .map(|found| middle.and_then(|index| found.values[index]))
        .collect()
}

fn as_json(
    arguments: &Arguments,
    sections: &Sections,
    values: &[Vec<ProfileValues>],
    compared: Option<&(SectionsCompared, geotiffy_core::CutFill)>,
) -> Value {
    // The names are documented in docs/command-line.md: scripts depend on them.
    let list = (sections.list.iter().enumerate()).map(|(index, section)| {
        let [left, right] = section.ends();
        let points = (section.across.points.iter().enumerate()).map(|(place, point)| {
            let found = values[index].iter().map(|it| it.values[place].map(number));
            json!({
                "offset": number(section.offset(place)),
                "x": point.place.0,
                "y": point.place.1,
                "values": found.collect::<Vec<_>>(),
            })
        });
        let mut it = json!({
            "number": index + 1,
            "along": number(section.along),
            "x": section.centre.0,
            "y": section.centre.1,
            "left": [left.0, left.1],
            "right": [right.0, right.1],
            "points": points.collect::<Vec<_>>(),
        });
        if let Some((compared, _)) = compared {
            let area = compared.areas[index];
            it["cut_area"] = number(area.cut);
            it["fill_area"] = number(area.fill);
            it["without_data"] = number(area.without_data);
        }
        it
    });
    let units: Vec<Option<&str>> = (values.first().into_iter().flatten())
        .map(|it| it.unit.as_deref())
        .collect();
    let crossing = (sections.crossing.iter()).map(|&(one, other)| json!([one + 1, other + 1]));
    let mut answer = json!({
        "files": arguments.files.iter().map(|it| it.display().to_string()).collect::<Vec<_>>(),
        "band": arguments.band,
        "units": units,
        "in_metres": sections.in_metres,
        "length": number(sections.length),
        "every": number(arguments.every),
        "width": number(arguments.width),
        "crossing": crossing.collect::<Vec<_>>(),
        "sections": list.collect::<Vec<_>>(),
    });
    if let Some((compared, grid)) = compared {
        answer["volumes"] = json!({
            "cut": number(compared.total.cut),
            "fill": number(compared.total.fill),
            "net": number(compared.total.fill - compared.total.cut),
            "grid_cut": number(grid.cut),
            "grid_fill": number(grid.fill),
        });
    }
    answer
}

fn describe(
    arguments: &Arguments,
    sections: &Sections,
    values: &[Vec<ProfileValues>],
    names: &[&str],
    compared: Option<&(SectionsCompared, geotiffy_core::CutFill)>,
) -> String {
    let (length, square, cubic) = match sections.in_metres {
        true => ("m", "m²", "m³"),
        false => ("units", "square units", "cubic units"),
    };
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<14}{value}").expect("a String takes any text")
    };
    line(
        "Line",
        format!(
            "{:.3} {length} long, {} sections {} {length} apart and {} {length} wide",
            sections.length,
            sections.list.len(),
            arguments.every,
            arguments.width
        ),
    );
    let files = (arguments.files.iter().zip(names).enumerate())
        .map(|(index, (file, name))| format!("{} {name} ({})", index + 1, file.display()));
    line("Surfaces", files.collect::<Vec<_>>().join(", "));
    if let Some((compared, grid)) = compared {
        line(
            "Cut",
            format!(
                "{:.3} {cubic} from the sections, {:.3} {cubic} from every pixel between them",
                compared.total.cut, grid.cut
            ),
        );
        line(
            "Fill",
            format!(
                "{:.3} {cubic} from the sections, {:.3} {cubic} from every pixel between them",
                compared.total.fill, grid.fill
            ),
        );
    }
    let mut titles = vec!["Section".to_owned(), "Along".to_owned()];
    titles.extend(names.iter().map(|name| format!("{name} on the line")));
    if compared.is_some() {
        titles.extend([
            format!("Cut {square}"),
            format!("Fill {square}"),
            "Without data".to_owned(),
        ]);
    }
    let mut rows = vec![titles];
    for (index, section) in sections.list.iter().enumerate() {
        let mut row = vec![(index + 1).to_string(), format!("{:.3}", section.along)];
        let found = on_line(sections, values, index);
        row.extend(found.iter().map(|value| match value {
            Some(value) => value.to_string(),
            None => "no data".to_owned(),
        }));
        if let Some((compared, _)) = compared {
            let area = compared.areas[index];
            row.extend([area.cut, area.fill, area.without_data].map(|it| format!("{it:.3}")));
        }
        rows.push(row);
    }
    text.push('\n');
    text += &aligned(&rows);
    text
}

/// Rows of text, each column as wide as its widest cell.
fn aligned(rows: &[Vec<String>]) -> String {
    let columns = rows.first().map_or(0, Vec::len);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .max()
                .unwrap_or_default()
        })
        .collect();
    let mut text = String::new();
    for row in rows {
        let mut line = String::new();
        for (cell, width) in row.iter().zip(&widths) {
            write!(line, "{cell:<width$}  ").expect("a String takes any text");
        }
        text += line.trim_end();
        text.push('\n');
    }
    text
}
