//! The command that picks features of a file by an expression over their columns, and saves them.

use std::error::Error;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{Crs, Expression, Features, LineFile, PointTable};
use serde_json::json;

use crate::convert::epsg;
use crate::output;
use crate::progress::Progress;
use crate::table::HowToRead;
use crate::two_layers::{self, Test};

#[derive(Args)]
pub struct Arguments {
    /// The file of points, lines or polygons, such as a GeoPackage, GeoJSON, a Shapefile, KML, GPX or a table of points
    /// (.csv, .txt). It is only read
    source: PathBuf,
    /// The file to write, ending in .gpkg, .geojson or .shp. Without it, the features are only counted
    result: Option<PathBuf>,
    /// Which features to take, such as "height > 10 and kind = 'roof'": columns by their names, texts in single quotes.
    /// Without it, all of them
    #[arg(long = "where", value_name = "EXPRESSION")]
    expression: Option<String>,
    /// The layer of a GeoPackage, KML, KMZ or GPX file that holds several
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    /// Take the features that lie so against those of the file of --with. Can be given several times, or with commas: one
    /// of them is enough. With --where, a feature must pass both
    #[arg(long, value_enum, value_delimiter = ',', requires = "with")]
    location: Vec<Test>,
    /// The other file of points, lines or polygons, for --location, which may be the same file. It is only read
    #[arg(long = "with", value_name = "FILE", requires = "location")]
    with: Option<PathBuf>,
    /// The layer of the other file, when it holds several
    #[arg(long, value_name = "NAME", requires = "with")]
    with_layer: Option<String>,
    /// Which of the other's features to take, such as "kind = 'road'". Without it, all of them
    #[arg(long, value_name = "EXPRESSION", requires = "with")]
    with_where: Option<String>,
    /// For --location: the EPSG code of the coordinate system of the file, when it names none, as a table of points does
    #[arg(long, value_name = "EPSG", value_parser = epsg, requires = "location")]
    crs: Option<u32>,
    /// The EPSG code of the coordinate system of the other file, when it names none
    #[arg(long, value_name = "EPSG", value_parser = epsg, requires = "with")]
    with_crs: Option<u32>,
    /// The name of the layer in the file written, when it is not to be that of the layer read
    #[arg(long, value_name = "NAME", requires = "result")]
    as_layer: Option<String>,
    #[command(flatten)]
    table: HowToRead,
    /// Replace the file to write if it is there
    #[arg(long, requires = "result")]
    overwrite: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    // Before anything is read, since a mistake in it is quick to find.
    let expression = (arguments
        .expression
        .as_deref()
        .map(Expression::parse)
        .transpose())
    .map_err(|mistake| format!("--where is wrong {mistake}"))?;
    let with_where = (arguments
        .with_where
        .as_deref()
        .map(Expression::parse)
        .transpose())
    .map_err(|mistake| format!("--with-where is wrong {mistake}"))?;
    let crs = arguments.crs.map(Crs::from_epsg).transpose()?;
    let with_crs = arguments.with_crs.map(Crs::from_epsg).transpose()?;
    if let Some(result) = &arguments.result {
        LineFile::named(result)
            .ok()
            .filter(|file| *file != LineFile::Dxf)
            .ok_or_else(|| {
                format!(
                    "{}: its name must end in .gpkg, .geojson or .shp",
                    result.display()
                )
            })?;
    }
    let features = match PointTable::is_named_so(&arguments.source) {
        true => {
            if arguments.layer.is_some() {
                return Err(
                    "--layer is for a file that holds several layers, which a table never does"
                        .into(),
                );
            }
            arguments.table.read(&arguments.source)?.0
        }
        false => {
            arguments.table.refuse_for(&arguments.source)?;
            let mut progress = Progress::new("Reading");
            let layer = arguments.layer.as_deref();
            Features::open_layer(&arguments.source, layer, &mut |done| progress.update(done))?
        }
    };
    let features = two_layers::assuming(features, crs, "--crs");
    let mut selected = match &expression {
        Some(expression) => {
            let mut progress = Progress::new("Selecting");
            Some(features.select(expression, None, &mut |done| progress.update(done))?)
        }
        None => None,
    };
    if let Some(with) = &arguments.with {
        let layer = arguments.with_layer.as_deref();
        let other = two_layers::read_other(with, layer, with_where.as_ref(), with_crs, false)?;
        let mut progress = Progress::new("Selecting by location");
        selected = Some(features.related(
            &two_layers::relations(&arguments.location),
            &other.features,
            selected.as_deref(),
            other.among(),
            &mut |done| progress.update(done),
        )?);
    }
    let count = selected.as_ref().map_or(features.len(), Vec::len);
    let mut not_kept = Vec::new();
    if let Some(result) = &arguments.result {
        let file = LineFile::named(result)?;
        not_kept = features.not_kept(file, selected.as_deref())?;
        if !arguments.json {
            for note in &not_kept {
                output::note(note);
            }
        }
        let features = match &arguments.with {
            Some(with) => features.clone().also_from(with),
            None => features.clone(),
        };
        let mut progress = Progress::new("Saving");
        let layer = arguments.as_layer.as_deref();
        let on_progress = &mut |done| progress.update(done);
        features.save(
            result,
            layer,
            selected.as_deref(),
            arguments.overwrite,
            on_progress,
        )?;
    }
    if arguments.json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        return output::print_json(&json!({
            "file": arguments.source.display().to_string(),
            "features": features.len(),
            "selected": count,
            "result": arguments.result.as_ref().map(|result| result.display().to_string()),
            "not_kept": not_kept,
        }));
    }
    let of = match &selected {
        Some(_) => format!(" of {}", features.len()),
        None => String::new(),
    };
    let saved = match &arguments.result {
        Some(result) => format!(", saved in {}", result.display()),
        None => String::new(),
    };
    let features = match count {
        1 => "feature",
        _ => "features",
    };
    output::print(&format!("{count} {features}{of}{saved}\n"))
}
