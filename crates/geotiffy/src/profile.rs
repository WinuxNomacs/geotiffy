use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{Crs, EYE_HEIGHT, PlacedRaster, Profile, Ruler};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::output::{self, number};
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    file: PathBuf,
    /// The corners of the line, each as easting and northing, or longitude and latitude
    #[arg(
        long,
        value_name = "X,Y,X,Y...",
        required = true,
        allow_hyphen_values = true
    )]
    line: Corners,
    /// The EPSG code of the coordinate system that the line is given in, if it is another than that of the file
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    line_crs: Option<u32>,
    /// The band to look at, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    /// Add the line of sight from an eye above the first corner to the top of what stands above the last, and where the
    /// ground hides it
    #[arg(long)]
    line_of_sight: bool,
    /// How high the eye is above the ground, in the unit of the heights
    #[arg(long, value_name = "HEIGHT", default_value_t = EYE_HEIGHT, requires = "line_of_sight")]
    eye_height: f64,
    /// How high what is looked at stands above the ground, in the unit of the heights
    #[arg(
        long,
        value_name = "HEIGHT",
        default_value_t = 0.0,
        requires = "line_of_sight"
    )]
    target_height: f64,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
    /// Print a table with commas, for spreadsheets
    #[arg(long, conflicts_with = "json")]
    csv: bool,
}

#[derive(Debug, Clone)]
pub struct Corners(pub Vec<(f64, f64)>);

impl std::str::FromStr for Corners {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let numbers: Result<Vec<f64>, _> =
            text.split(',').map(|part| part.trim().parse()).collect();
        let numbers = numbers.ok().filter(|numbers| {
            numbers.len() >= 4 && numbers.len() % 2 == 0 && numbers.iter().all(|it| it.is_finite())
        });
        let pairs = numbers.map(|numbers| {
            let pairs = numbers.as_chunks::<2>().0.iter();
            pairs.map(|&[x, y]| (x, y)).collect()
        });
        (pairs.map(Corners))
            .ok_or_else(|| "it takes two numbers for each corner, with commas between all".into())
    }
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let raster = sources::open(&arguments.file)?;
    let map = match arguments.line_crs {
        Some(_) if raster.info().crs.is_none() => {
            return Err(
                "the file names no coordinate system, so the line cannot be converted to it".into(),
            );
        }
        Some(code) => Some(Crs::from_epsg(code)?),
        None => raster.info().crs.clone(),
    };
    let path = raster.info().path.display().to_string();
    let placed = PlacedRaster::new(raster, map.as_ref())?;
    let ruler = Ruler::new(map.as_ref())?;
    let profile = Profile::along(&arguments.line.0, &ruler, placed.shorter_side())?;
    let found = placed.values_along(&profile, arguments.band)?;
    let sight = match arguments.line_of_sight {
        true => {
            output::note_heights(placed.raster(), arguments.band);
            Some(profile.line_of_sight(&found, arguments.eye_height, arguments.target_height)?)
        }
        false => None,
    };
    if arguments.csv {
        let line: Option<Vec<Option<f64>>> =
            (sight.as_ref()).map(|sight| sight.line.iter().copied().map(Some).collect());
        let mut columns: Vec<(&str, &[Option<f64>])> = vec![("value", &found.values)];
        if let Some(line) = &line {
            columns.push(("sight", line));
        }
        return output::print(&profile.table(&columns).csv());
    }
    let points = profile.points.iter().zip(&found.values);
    if arguments.json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        let points = points.enumerate().map(|(index, (point, value))| {
            let mut point = json!({
                "distance": point.distance,
                "x": point.place.0,
                "y": point.place.1,
                "value": value.map(number),
            });
            if let Some(sight) = &sight {
                point["sight"] = number(sight.line[index]);
            }
            point
        });
        let mut answer = json!({
            "file": path,
            "band": arguments.band,
            "unit": found.unit,
            "distance_in_metres": profile.in_metres,
            "points": points.collect::<Vec<Value>>(),
        });
        if let Some(sight) = &sight {
            let hidden = sight
                .hidden
                .iter()
                .map(|&(from, to)| json!({"from": from, "to": to}));
            answer["line_of_sight"] = json!({
                "eye": number(sight.eye),
                "target": number(sight.target),
                "seen": sight.is_seen(),
                "hidden": hidden.collect::<Vec<Value>>(),
            });
        }
        return output::print_json(&answer);
    }
    let height = |value: f64| match &found.unit {
        None => value.to_string(),
        Some(unit) => format!("{value} {unit}"),
    };
    let distance = if profile.in_metres { "Metres" } else { "Units" };
    let mut text = format!("{distance:<16}Value\n");
    for (point, value) in points {
        let value = match value {
            None => "no data".into(),
            Some(value) => height(*value),
        };
        writeln!(text, "{:<16.3}{value}", point.distance).expect("a String takes any text");
    }
    if let Some(sight) = &sight {
        let rounded = |value: f64| {
            let value = (value * 1000.0).round() / 1000.0;
            match &found.height_unit {
                None => value.to_string(),
                Some(unit) => format!("{value} {unit}"),
            }
        };
        let (eye, target) = (rounded(sight.eye), rounded(sight.target));
        match sight.is_seen() {
            true => writeln!(text, "\nThe eye at {eye} sees the top of what stands at the end, at {target}."),
            false => writeln!(text, "\nThe eye at {eye} does not see the top of what stands at the end, at {target}. The ground hides it:"),
        }
        .expect("a String takes any text");
        for (from, to) in &sight.hidden {
            writeln!(text, "  from {from:.3} to {to:.3}").expect("a String takes any text");
        }
    }
    output::print(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_pairs_of_numbers() {
        let parse = |text: &str| text.parse::<Corners>().map(|corners| corners.0);
        assert_eq!(parse("-1, 2,3.5,4"), Ok(vec![(-1.0, 2.0), (3.5, 4.0)]));
        for wrong in ["", "1,2", "1,2,3", "1,2,3,x", "1,2,3,NaN"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }
}
