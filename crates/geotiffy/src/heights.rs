//! The command `heights`: what heights count from, and heights counted from something else.

use std::error::Error;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{
    ConvertHeights, ConvertedHeights, Crs, HeightModel, HeightsFrom, HeightsIn, ModelFolder,
};
use serde_json::{Value, json};

use crate::convert::{Storing, epsg, wrong};
use crate::output::{self, bytes_text, note};
use crate::progress::Progress;
use crate::shapes::{ForFeatures, assuming, holds_features};
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    /// The surface, or the file of points, lines or polygons with heights, such as a GeoPackage or a table of points (.csv,
    /// .txt). It is only read
    source: PathBuf,
    /// The file to write. Without it, the command shows what the heights count from and which models there are for their place
    result: Option<PathBuf>,
    /// What to count the heights from: ellipsoid, a model such as EGM2008 or GEOID18, or the EPSG code of heights such as 5703
    #[arg(long, value_name = "HEIGHTS")]
    to: Option<String>,
    /// What they count from now, when the file does not say so or says it wrong
    #[arg(long, value_name = "HEIGHTS")]
    from: Option<String>,
    /// Download a model that is not on this computer yet, from the server of the PROJ project, and keep it
    #[arg(long)]
    download: bool,
    /// The band with the heights, counted from 1
    #[arg(long)]
    band: Option<usize>,
    /// For a file of points: the column with the heights, when they are not in the points themselves
    #[arg(long, value_name = "NAME")]
    column: Option<String>,
    /// For a file of points, lines or polygons: what its heights are in, such as m, ft or "US survey foot". Without it, feet
    /// where its coordinate system is in feet, or else metres
    #[arg(long)]
    unit: Option<String>,
    /// The EPSG code of the coordinate system of the features, when their file names none, as a table of points does
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    crs: Option<u32>,
    /// The layer of a file that holds several
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    #[command(flatten)]
    storing: Storing,
    #[command(flatten)]
    features: ForFeatures,
}

type Way = (HeightsFrom, HeightsFrom);

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    if arguments.result.is_some() != arguments.to.is_some() {
        wrong(
            "converting takes both the file to write and --to HEIGHTS; without them, the command shows what the heights count from",
        );
    }
    let models = ModelFolder::usual();
    match holds_features(&arguments.source, arguments.layer.as_deref())? {
        true => of_features(arguments, &models),
        false => of_raster(arguments, &models),
    }
}

fn of_raster(arguments: &Arguments, models: &ModelFolder) -> Result<(), Box<dyn Error>> {
    if arguments.column.is_some() || arguments.unit.is_some() || arguments.crs.is_some() {
        wrong("--column, --unit and --crs are for a file of points, lines or polygons");
    }
    if arguments.features.picks() {
        wrong("--where, --as-layer and the options of tables are for a file of features");
    }
    let raster = sources::open_layer(&arguments.source, arguments.layer.as_deref())?;
    let (crs, place) = (raster.info().crs.as_ref(), raster.middle_in_degrees());
    let Some((result, to)) = arguments.result.as_ref().zip(arguments.to.as_deref()) else {
        return show(arguments, crs, place, models);
    };
    let (from, to) = HeightsFrom::way(crs, place, arguments.from.as_deref(), to)?;
    let band = arguments.band.unwrap_or(1);
    let how = ConvertHeights {
        band,
        from,
        to,
        options: arguments.storing.options(result),
    };
    fetch((from, to), models, arguments.download)?;
    output::note_heights(&raster, band);
    let made = {
        let mut progress = Progress::new("Converting");
        raster.convert_heights(&how, models, result, &mut |done| progress.update(done))?
    };
    tell(arguments, (from, to), &made, "pixel", Vec::new())
}

fn of_features(arguments: &Arguments, models: &ModelFolder) -> Result<(), Box<dyn Error>> {
    if arguments.band.is_some() {
        wrong("--band is for a raster");
    }
    if let Some(option) = arguments.storing.raster_only() {
        wrong(&format!(
            "{option} is for a raster, and {} holds points, lines or polygons",
            arguments.source.display()
        ));
    }
    let layer = arguments.layer.as_deref();
    let given = arguments.crs.map(Crs::from_epsg).transpose()?;
    let Some((result, to)) = arguments.result.as_ref().zip(arguments.to.as_deref()) else {
        let taken = arguments
            .features
            .taken_from(&arguments.source, layer, None)?;
        let features = assuming(taken.features, given, "--crs");
        let (crs, place) = (features.info().crs.as_ref(), features.middle_in_degrees());
        return show(arguments, crs, place, models);
    };
    let taken = (arguments.features).read_as(&arguments.source, layer, result, given)?;
    let features = &taken.features;
    let held = match &arguments.column {
        Some(name) => HeightsIn::Column(taken.columns(std::slice::from_ref(name), "--column")?[0]),
        None => HeightsIn::Shapes,
    };
    let (crs, place) = (features.info().crs.as_ref(), features.middle_in_degrees());
    let way = HeightsFrom::way(crs, place, arguments.from.as_deref(), to)?;
    fetch(way, models, arguments.download)?;
    let (new, made) = features.convert_heights(held, way, arguments.unit.as_deref(), models)?;
    let overwrite = arguments.storing.overwrite();
    let not_kept = (arguments.features).write(&new, taken.among(), result, overwrite)?;
    let place = match held {
        HeightsIn::Shapes => "corner",
        HeightsIn::Column(_) => "feature",
    };
    tell(arguments, way, &made, place, not_kept)
}

/// Downloads the models that are missing when the user agreed to it, or else says how to.
fn fetch(way: Way, models: &ModelFolder, agreed: bool) -> Result<(), Box<dyn Error>> {
    let mut progress = Progress::new("Downloading the model");
    models.complete(way, agreed, "--download", &mut |done| progress.update(done))?;
    Ok(())
}

/// What the file names, and the models for its place.
fn show(
    arguments: &Arguments,
    crs: Option<&Crs>,
    place: Option<(f64, f64)>,
    models: &ModelFolder,
) -> Result<(), Box<dyn Error>> {
    let for_converting = [
        (arguments.from.is_some(), "--from"),
        (arguments.download, "--download"),
        (arguments.band.is_some(), "--band"),
        (arguments.column.is_some(), "--column"),
        (arguments.unit.is_some(), "--unit"),
        (arguments.storing.overwrite(), "--overwrite"),
    ];
    let given = (for_converting.into_iter())
        .find_map(|(given, name)| given.then_some(name))
        .or_else(|| arguments.storing.raster_only());
    if let Some(option) = given {
        wrong(&format!(
            "{option} is for converting, with the file to write and --to HEIGHTS"
        ));
    }
    let named = crs
        .zip(place)
        .and_then(|(crs, place)| HeightsFrom::named(crs, place));
    let there: Vec<&HeightModel> = place
        .map(|(longitude, latitude)| HeightModel::at(longitude, latitude).collect())
        .unwrap_or_default();
    let from = match &named {
        Some(Ok(HeightsFrom::Ellipsoid)) => Some("ellipsoid"),
        Some(Ok(HeightsFrom::Model(model))) => Some(model.name.as_str()),
        _ => None,
    };
    let heights = crs.and_then(Crs::heights);
    if arguments.features.json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        let list: Vec<Value> = (there.iter())
            .map(|model| {
                json!({
                    "name": model.name,
                    "heights": model.heights(),
                    "epsg": model.to,
                    "area": model.area,
                    "accuracy": model.accuracy,
                    "here": models.has(model),
                    "bytes": model.bytes(),
                    "owner": model.owner,
                    "licence": model.licence,
                })
            })
            .collect();
        return output::print_json(&json!({
            "file": arguments.source.display().to_string(),
            "heights": heights,
            "from": from,
            "models": list,
        }));
    }
    let mut text = match (heights, from) {
        (None, _) => "Heights       the file does not say what they count from\n".to_owned(),
        (Some(heights), Some(model)) if model != "ellipsoid" => {
            format!("Heights       {heights} (by {model})\n")
        }
        (Some(heights), _) => format!("Heights       {heights}\n"),
    };
    if place.is_none() {
        text += "Models        the file does not say where it lies, so none can be offered\n";
    }
    for (index, model) in there.iter().enumerate() {
        let start = match index {
            0 => "Models",
            _ => "",
        };
        let has = match models.has(model) {
            true => "on this computer".to_owned(),
            false => format!("{} to download", bytes_text(model.bytes())),
        };
        text += &format!(
            "{start:<13} {:<10} {}, {}, {has}\n",
            model.name,
            model.heights(),
            model.area
        );
    }
    output::print(&text)
}

fn tell(
    arguments: &Arguments,
    (from, to): Way,
    made: &ConvertedHeights,
    place: &str,
    not_kept: Vec<String>,
) -> Result<(), Box<dyn Error>> {
    let result = arguments.result.as_ref().map(|it| it.display().to_string());
    let result = result.unwrap_or_default();
    let (least, mean, most) = made.added;
    if arguments.features.json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        let mut value = json!({
            "file": arguments.source.display().to_string(),
            "from": from.to_string(),
            "to": to.to_string(),
            "added": { "least": least, "mean": mean, "most": most },
            "unit": made.unit,
            "outside": made.outside,
            "notes": made.notes,
            "result": result,
        });
        if place != "pixel" {
            value["not_kept"] = json!(not_kept);
        }
        return output::print_json(&value);
    }
    for text in &made.notes {
        note(text);
    }
    match made.outside {
        0 => {}
        1 => note(format_args!(
            "1 {place} lies outside the model, and has no height now"
        )),
        many => note(format_args!(
            "{many} {place}s lie outside the model, and have no height now"
        )),
    }
    let unit = made.unit.as_deref().unwrap_or("m");
    output::print(&format!(
        "From {from} to {to}: {mean:+.3} {unit} on average, from {least:+.3} to {most:+.3}. Saved in {result}\n"
    ))
}
