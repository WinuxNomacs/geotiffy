//! `interpolate`: a GeoTIFF file of the values of the points of a layer, and of the corners of its lines and polygons, in
//! between them.

use std::error::Error;
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use geotiffy_core::{Area, Crs, Cut, Interpolating, Interpolation, PointValues, Shape};
use serde_json::json;

use crate::convert::{Numeric, Storing, epsg, like, polygons, wrong};
use crate::output::{self, note};
use crate::progress::Progress;
use crate::shapes::ForFeatures;

#[derive(Args)]
pub struct Arguments {
    /// The file of points, lines or polygons, such as a GeoPackage, GeoJSON, a Shapefile or a table of points (.csv, .txt).
    /// It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff
    result: PathBuf,
    /// The layer of a GeoPackage, KML, KMZ or GPX file that holds several
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    /// How to find the value of a pixel: on the triangles between the points, or from the nearest points, the nearer
    /// counting more
    #[arg(long, value_enum, default_value_t = By::Triangles)]
    by: By,
    /// The column of numbers that holds the values. Without it, the heights of the points and corners
    #[arg(long, value_name = "COLUMN")]
    values: Option<String>,
    /// For --by distance: each point counts by 1 over its distance to this power
    #[arg(long, default_value_t = Interpolation::POWER)]
    power: f64,
    /// For --by distance: how many of the nearest points a pixel takes its value from
    #[arg(long, value_name = "COUNT", default_value_t = Interpolation::POINTS)]
    points: usize,
    /// For --by distance: only points this near count, in metres for pixels in longitudes and latitudes, otherwise in
    /// the units of their coordinate system. A pixel without any has no value
    #[arg(long, value_name = "DISTANCE")]
    within: Option<f64>,
    /// Cover only this area: west, south, east and north, in the coordinate system of the result. Without it, the points
    #[arg(
        long,
        value_name = "W,S,E,N",
        allow_hyphen_values = true,
        conflicts_with = "polygons"
    )]
    area: Option<Numeric<4>>,
    /// The EPSG code of the coordinate system that the area is given in, if it is another than that of the result
    #[arg(long, value_name = "EPSG", value_parser = epsg, requires = "area")]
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
    #[arg(long, value_name = "SIZE", required_unless_present = "like")]
    pixel_size: Option<f64>,
    /// Give the result the pixels of this file: its coordinate system, the size of its pixels and where they lie
    #[arg(long, value_name = "FILE", conflicts_with_all = ["crs", "pixel_size"])]
    like: Option<PathBuf>,
    #[command(flatten)]
    storing: Storing,
    #[command(flatten)]
    features: ForFeatures,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum By {
    /// On the plane through the three points of the Delaunay triangle each pixel lies in, with the edges of lines and
    /// polygons kept as edges of the triangles. Pixels outside the points have no value
    Triangles,
    /// The mean of the nearest points, each counting by 1 over its distance to --power
    Distance,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let by = match arguments.by {
        By::Triangles => {
            for (given, option) in [
                (arguments.power != Interpolation::POWER, "--power"),
                (arguments.points != Interpolation::POINTS, "--points"),
                (arguments.within.is_some(), "--within"),
            ] {
                if given {
                    wrong(&format!("{option} is for --by distance"));
                }
            }
            Interpolation::Triangles
        }
        By::Distance => Interpolation::Distance {
            power: arguments.power,
            points: arguments.points,
            within: arguments.within,
        },
    };
    if arguments.features.as_layer.is_some() {
        wrong(
            "--as-layer is for a file of points, lines or polygons, and interpolate writes a raster",
        );
    }
    let stored = arguments.storing.options();
    let cut = match (&arguments.polygons, arguments.area) {
        (Some(file), _) => Some(Cut::from(polygons(
            file,
            arguments.polygons_layer.as_deref(),
            None,
        )?)),
        (None, Some(Numeric([west, south, east, north]))) => Some(Cut {
            shape: Shape::Area(Area {
                west,
                south,
                east,
                north,
            }),
            crs: arguments.area_crs.map(Crs::from_epsg).transpose()?,
        }),
        (None, None) => None,
    };
    let options = geotiffy_core::ConvertOptions {
        cut,
        crs: arguments.crs.map(Crs::from_epsg).transpose()?,
        pixel_size: arguments.pixel_size,
        like: arguments.like.as_deref().map(like).transpose()?,
        made_from: arguments.polygons.iter().cloned().collect(),
        ..stored
    };

    let taken =
        (arguments.features).taken_from(&arguments.source, arguments.layer.as_deref(), None)?;
    let values = match &arguments.values {
        Some(name) => {
            PointValues::Column(taken.columns(std::slice::from_ref(name), "--values")?[0])
        }
        None => PointValues::Heights,
    };
    let how = Interpolating {
        by,
        values,
        options,
    };
    let made = {
        let mut progress = Progress::new("Interpolating");
        (taken.features).interpolate(&how, taken.among(), &arguments.result, &mut |done| {
            progress.update(done)
        })?
    };
    let source = taken.features.info().path.display().to_string();
    let result = arguments.result.display().to_string();
    if arguments.features.json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        return output::print_json(&json!({
            "file": source,
            "features": taken.features.len(),
            "used": taken.among().map_or(taken.features.len(), <[usize]>::len),
            "points": made.points,
            "merged": made.merged,
            "without_value": made.without_value,
            "outside": made.outside,
            "width": made.width,
            "height": made.height,
            "result": result,
        }));
    }
    let say = |count: usize, one: &str, many: &str| match count {
        0 => {}
        1 => note(format_args!("1 {one}")),
        _ => note(format_args!("{count} {many}")),
    };
    say(
        made.without_value,
        "place has no value, and is left out",
        "places have no value, and are left out",
    );
    say(
        made.merged,
        "corner lies at the place of another, and became one with it",
        "corners lie at the place of others, and became one with them",
    );
    say(
        made.outside,
        "corner lies outside the coordinate system of the result, and is left out",
        "corners lie outside the coordinate system of the result, and are left out",
    );
    let points = match made.points {
        1 => "1 point".to_owned(),
        count => format!("{count} points"),
    };
    output::print(&format!(
        "{} x {} pixels made from {points}, saved in {result}\n",
        made.width, made.height
    ))
}
