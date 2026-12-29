//! The commands that make a GeoTIFF file from features on pixels of their own: `heatmap`, `line-density`, `rasterize` and
//! `distance`, which also measures to the cells of a raster. `interpolate` takes its pixels as they do, from [`Grid`].

use std::error::Error;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use geotiffy_core::{
    Area, ConvertOptions, Crs, Cut, Density, DistanceToCells, DistanceToFeatures, FeatureValues,
    MadeDensity, Overlap, Rasterizing, Shape,
};
use serde_json::{Value, json};

use crate::convert::{Numeric, Storing, epsg, like, polygons, wrong};
use crate::output::{self, note};
use crate::progress::Progress;
use crate::shapes::{ForFeatures, Taken, holds_features};
use crate::sources;

/// The pixels of a raster made from features.
#[derive(Args)]
pub struct Grid {
    /// Cover only this area: west, south, east and north, in the coordinate system of the result. Without it, the features
    #[arg(
        long,
        value_name = "W,S,E,N",
        allow_hyphen_values = true,
        conflicts_with = "polygons"
    )]
    area: Option<Numeric<4>>,
    /// The EPSG code of the coordinate system that the area is given in, if it is another than that of the result
    #[arg(
        long,
        value_name = "EPSG",
        value_parser = epsg,
        requires = "area",
        conflicts_with = "polygons"
    )]
    area_crs: Option<u32>,
    /// Give values only inside the polygons of this file: GeoJSON, a Shapefile, a GeoPackage, KML or KMZ
    #[arg(long, value_name = "FILE")]
    polygons: Option<PathBuf>,
    /// The layer of that file whose polygons are used, when it holds several
    #[arg(long, value_name = "NAME", requires = "polygons")]
    polygons_layer: Option<String>,
    /// The EPSG code of the coordinate system of the result, when it is not to be that of the layer
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    crs: Option<u32>,
    /// The side of a pixel, in units of the coordinate system of the result
    #[arg(long, value_name = "SIZE")]
    pixel_size: Option<f64>,
    /// Give the result the pixels of this file: its coordinate system, the size of its pixels and where they lie
    #[arg(long, value_name = "FILE", conflicts_with_all = ["crs", "pixel_size"])]
    like: Option<PathBuf>,
}

impl Grid {
    /// The options of the pixels with those of storing. Without a size of pixels or another file's, the command line is
    /// wrong.
    pub fn options(
        &self,
        storing: &Storing,
        result: &Path,
    ) -> Result<ConvertOptions, Box<dyn Error>> {
        if self.pixel_size.is_none() && self.like.is_none() {
            wrong(
                "the pixels need a size, --pixel-size SIZE, or to be those of another file, --like FILE",
            );
        }
        let cut = match (&self.polygons, self.area) {
            (Some(file), _) => Some(Cut::from(polygons(
                file,
                self.polygons_layer.as_deref(),
                None,
            )?)),
            (None, Some(Numeric([west, south, east, north]))) => Some(Cut {
                shape: Shape::Area(Area {
                    west,
                    south,
                    east,
                    north,
                }),
                crs: self.area_crs.map(Crs::from_epsg).transpose()?,
            }),
            (None, None) => None,
        };
        Ok(ConvertOptions {
            cut,
            crs: self.crs.map(Crs::from_epsg).transpose()?,
            pixel_size: self.pixel_size,
            like: self.like.as_deref().map(like).transpose()?,
            made_from: self.polygons.iter().chain(&self.like).cloned().collect(),
            ..storing.options(result)
        })
    }

    /// Whether any of these options was given.
    fn is_given(&self) -> bool {
        self.area.is_some()
            || self.polygons.is_some()
            || self.crs.is_some()
            || self.pixel_size.is_some()
            || self.like.is_some()
    }
}

/// The files of a command that makes a raster from features.
#[derive(Args)]
pub struct FromFeatures {
    /// The file of points, lines or polygons, such as a GeoPackage, GeoJSON, a Shapefile or a table of points (.csv, .txt).
    /// It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// The layer of a GeoPackage, KML, KMZ or GPX file that holds several
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    #[command(flatten)]
    grid: Grid,
    #[command(flatten)]
    storing: Storing,
    #[command(flatten)]
    features: ForFeatures,
}

impl FromFeatures {
    fn read(&self, command: &str) -> Result<(Taken, ConvertOptions), Box<dyn Error>> {
        let Self {
            source,
            layer,
            grid,
            storing,
            features,
            result,
        } = self;
        let layer = layer.as_deref();
        read(command, source, layer, result, grid, storing, features)
    }

    fn tell(&self, taken: &Taken, line: &str, fields: Value) -> Result<(), Box<dyn Error>> {
        tell(&self.features, &self.result, taken, line, fields)
    }
}

/// The features that `--where` picks, and the options of the pixels.
fn read(
    command: &str,
    source: &Path,
    layer: Option<&str>,
    result: &Path,
    grid: &Grid,
    storing: &Storing,
    features: &ForFeatures,
) -> Result<(Taken, ConvertOptions), Box<dyn Error>> {
    if features.as_layer.is_some() {
        wrong(&format!(
            "--as-layer is for a file of points, lines or polygons, and {command} writes a raster"
        ));
    }
    let options = grid.options(storing, result)?;
    let taken = features.taken_from(source, layer, None)?;
    Ok((taken, options))
}

/// Prints what was made: the JSON of `fields` with the names every command gives, or a line.
fn tell(
    features: &ForFeatures,
    result: &Path,
    taken: &Taken,
    line: &str,
    fields: Value,
) -> Result<(), Box<dyn Error>> {
    {
        let result = result.display().to_string();
        if features.json {
            // The names are documented in docs/command-line.md: scripts depend on them.
            let mut value = json!({
                "file": taken.features.info().path.display().to_string(),
                "features": taken.features.len(),
                "used": taken.used(),
            });
            if let (Some(value), Value::Object(fields)) = (value.as_object_mut(), fields) {
                value.extend(fields);
                value.insert("result".to_owned(), Value::String(result));
            }
            return output::print_json(&value);
        }
        output::print(&format!("{line}, saved in {result}\n"))
    }
}

#[derive(Args)]
pub struct Densities {
    #[command(flatten)]
    files: FromFeatures,
    /// How far from a pixel a point or a line counts, in metres for pixels in longitudes and latitudes, otherwise in the
    /// units of their coordinate system
    #[arg(long, value_name = "DISTANCE")]
    radius: f64,
    /// A column of numbers that each point, or the length of each line, counts by. Without it, 1
    #[arg(long, value_name = "COLUMN")]
    weight: Option<String>,
}

pub fn heatmap(arguments: &Densities) -> Result<(), Box<dyn Error>> {
    density(arguments, true)
}

pub fn line_density(arguments: &Densities) -> Result<(), Box<dyn Error>> {
    density(arguments, false)
}

fn density(arguments: &Densities, of_points: bool) -> Result<(), Box<dyn Error>> {
    let files = &arguments.files;
    let command = match of_points {
        true => "heatmap",
        false => "line-density",
    };
    let (taken, options) = files.read(command)?;
    let weight = match &arguments.weight {
        Some(name) => Some(taken.columns(std::slice::from_ref(name), "--weight")?[0]),
        None => None,
    };
    let how = Density {
        radius: arguments.radius,
        weight,
        options,
    };
    let made: MadeDensity = {
        let mut progress = Progress::new("Measuring the density");
        let on_progress = &mut |done| progress.update(done);
        match of_points {
            true => (taken.features).heatmap(&how, taken.among(), &files.result, on_progress)?,
            false => {
                (taken.features).line_density(&how, taken.among(), &files.result, on_progress)?
            }
        }
    };
    let (one, many) = match of_points {
        true => ("point", "points"),
        false => ("line", "lines"),
    };
    if !files.features.json {
        match made.without_value {
            0 => {}
            1 => note("1 feature has no weight, and is left out"),
            count => note(format_args!(
                "{count} features have no weight, and are left out"
            )),
        }
        match made.outside {
            0 => {}
            1 => {
                note("1 feature lies outside the coordinate system of the result, and is left out")
            }
            count => note(format_args!(
                "{count} features lie outside the coordinate system of the result, and are left out"
            )),
        }
    }
    let counted = match made.used {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    };
    files.tell(
        &taken,
        &format!(
            "{} x {} pixels made from {counted}",
            made.width, made.height
        ),
        json!({
            many: made.used,
            "without_value": made.without_value,
            "outside": made.outside,
            "width": made.width,
            "height": made.height,
        }),
    )
}

#[derive(Args)]
pub struct Rasterized {
    #[command(flatten)]
    files: FromFeatures,
    /// The column of numbers whose value a feature gives its pixels. Without it, or --heights, 1
    #[arg(long, value_name = "COLUMN", conflicts_with = "heights")]
    values: Option<String>,
    /// Give the pixels the heights of the points, and along lines those between their corners
    #[arg(long)]
    heights: bool,
    /// What a pixel that several features cover takes
    #[arg(long, value_enum, default_value_t = Overlapping::Last)]
    overlap: Overlapping,
    /// Every pixel a feature touches, rather than those whose middle a polygon covers and one for each step along a line
    #[arg(long)]
    all_touched: bool,
    /// The value of the pixels that no feature covers. Without it, none
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
    elsewhere: Option<f64>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Overlapping {
    /// That of the last of them in the file
    Last,
    /// Their sum, which counts them without --values
    Sum,
    Lowest,
    Highest,
}

pub fn rasterize(arguments: &Rasterized) -> Result<(), Box<dyn Error>> {
    let files = &arguments.files;
    let (taken, options) = files.read("rasterize")?;
    let values = match (&arguments.values, arguments.heights) {
        (Some(name), _) => {
            FeatureValues::Column(taken.columns(std::slice::from_ref(name), "--values")?[0])
        }
        (None, true) => FeatureValues::Heights,
        (None, false) => FeatureValues::One,
    };
    let how = Rasterizing {
        values,
        overlap: match arguments.overlap {
            Overlapping::Last => Overlap::Last,
            Overlapping::Sum => Overlap::Sum,
            Overlapping::Lowest => Overlap::Lowest,
            Overlapping::Highest => Overlap::Highest,
        },
        all_touched: arguments.all_touched,
        elsewhere: arguments.elsewhere,
        options,
    };
    let made = {
        let mut progress = Progress::new("Rasterizing");
        (taken.features).rasterize(&how, taken.among(), &files.result, &mut |done| {
            progress.update(done)
        })?
    };
    if !files.features.json {
        match made.without_value {
            0 => {}
            1 => note("1 feature has no value, and is left out"),
            count => note(format_args!(
                "{count} features have no value, and are left out"
            )),
        }
        match made.outside {
            0 => {}
            1 => {
                note("1 feature lies outside the coordinate system of the result, and is left out")
            }
            count => note(format_args!(
                "{count} features lie outside the coordinate system of the result, and are left out"
            )),
        }
    }
    let counted = match made.features {
        1 => "1 feature".to_owned(),
        count => format!("{count} features"),
    };
    files.tell(
        &taken,
        &format!(
            "{} x {} pixels made from {counted}",
            made.width, made.height
        ),
        json!({
            "rasterized": made.features,
            "without_value": made.without_value,
            "outside": made.outside,
            "width": made.width,
            "height": made.height,
            "numbers": made.numbers.name(),
        }),
    )
}

#[derive(Args)]
pub struct Distances {
    /// A raster, to measure to its cells, or a file of points, lines or polygons, to measure to its features. It is only
    /// read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// The layer of a GeoPackage, KML, KMZ or GPX file that holds several
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    /// For a raster: the band whose cells to measure to, counted from 1
    #[arg(long, value_name = "N")]
    band: Option<usize>,
    /// For a raster: measure only to cells of these values, such as 1,3. Without it, to every cell with a value
    #[arg(
        long,
        value_name = "LIST",
        value_delimiter = ',',
        allow_hyphen_values = true
    )]
    to_values: Vec<f64>,
    /// Pixels farther than this from all have no value, in metres for pixels in longitudes and latitudes, otherwise in the
    /// units of their coordinate system. Without pixels of another file, those of features reach as far around them
    #[arg(long, value_name = "DISTANCE")]
    within: Option<f64>,
    /// For features: the pixels, as for interpolate. A raster's are its own
    #[command(flatten)]
    grid: Grid,
    #[command(flatten)]
    storing: Storing,
    #[command(flatten)]
    features: ForFeatures,
}

pub fn distance(arguments: &Distances) -> Result<(), Box<dyn Error>> {
    if holds_features(&arguments.source, arguments.layer.as_deref())? {
        return distance_to_features(arguments);
    }
    if arguments.grid.is_given() {
        wrong(
            "--pixel-size, --like, --crs, --area and --polygons are for features: the distance to cells has the pixels of the raster",
        );
    }
    if arguments.features.picks() {
        wrong("--where, --as-layer and the options of tables are for a file of features");
    }
    let raster = sources::open_layer(&arguments.source, arguments.layer.as_deref())?;
    let band = arguments.band.unwrap_or(1);
    let how = DistanceToCells {
        band,
        values: arguments.to_values.clone(),
        within: arguments.within,
        options: arguments.storing.options(&arguments.result),
    };
    let made = {
        let mut progress = Progress::new("Measuring");
        raster.distance(&how, &arguments.result, &mut |done| progress.update(done))?
    };
    let result = arguments.result.display().to_string();
    if arguments.features.json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        return output::print_json(&json!({
            "file": raster.info().path.display().to_string(),
            "band": band,
            "cells": made.found,
            "width": made.width,
            "height": made.height,
            "result": result,
        }));
    }
    let cells = match made.found {
        1 => "1 cell".to_owned(),
        count => format!("{count} cells"),
    };
    output::print(&format!(
        "{} x {} pixels measured to {cells}, saved in {result}\n",
        made.width, made.height
    ))
}

fn distance_to_features(arguments: &Distances) -> Result<(), Box<dyn Error>> {
    if arguments.band.is_some() || !arguments.to_values.is_empty() {
        wrong("--band and --to-values are for a raster");
    }
    let (taken, options) = read(
        "distance",
        &arguments.source,
        arguments.layer.as_deref(),
        &arguments.result,
        &arguments.grid,
        &arguments.storing,
        &arguments.features,
    )?;
    let how = DistanceToFeatures {
        within: arguments.within,
        options,
    };
    let made = {
        let mut progress = Progress::new("Measuring");
        (taken.features).distance(&how, taken.among(), &arguments.result, &mut |done| {
            progress.update(done)
        })?
    };
    let counted = match made.found {
        1 => "1 feature".to_owned(),
        count => format!("{count} features"),
    };
    tell(
        &arguments.features,
        &arguments.result,
        &taken,
        &format!(
            "{} x {} pixels measured to {counted}",
            made.width, made.height
        ),
        json!({
            "measured": made.found,
            "width": made.width,
            "height": made.height,
        }),
    )
}
