//! The commands that work new values out from those of files.

use std::error::Error;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use geotiffy_core::{
    Formula, Index, MOST_POLYGONS, Named, Part, Patches, Polygonize, Raster, Reclassification, Row,
    Task, compute, index_formula, preview_computed, preview_polygons, write_polygons,
};

use crate::convert::{Changes, Place, refuse_features_options, warn_about};
use crate::output::{note, note_heights, say};
use crate::progress::Progress;
use crate::shapes::{self, ForFeatures};
use crate::sources;

#[derive(Args)]
pub struct Calculation {
    /// What to compute, in quotes, such as "A - B": A is the first file, B the second, and A@2 the second band of the first. A
    /// file also goes by its name without the ending
    #[arg(allow_hyphen_values = true)]
    formula: String,
    /// The files. They are only read
    #[arg(required = true)]
    sources: Vec<PathBuf>,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Args)]
pub struct Indexing {
    /// The index: ndvi, ndre, ndwi, savi, evi (of multispectral images), vari, exg or gli (of photos in colour)
    #[arg(value_parser = index_named)]
    index: Index,
    /// The files that hold its bands. They are only read
    #[arg(required = true)]
    sources: Vec<PathBuf>,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// The band that plays a part, where the files do not say it: blue, green, red, red_edge or nir, and the band as in a
    /// formula, such as nir=4 for the fourth band of the first file, or red=B@1. Can be given many times
    #[arg(long, value_name = "PART=BAND", value_parser = part_and_band)]
    band: Vec<(Part, String)>,
    /// For savi and evi, which suppose reflectance from 0 to 1: what turns the values into it, such as 0.0001
    #[arg(long, value_name = "FACTOR", default_value_t = 1.0)]
    reflectance: f64,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Args)]
pub struct Reclassifying {
    /// The file with the old values. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// Values from the first number up to the second one become the third. Leave a limit empty for none, and write nodata to
    /// remove values. Can be given many times
    #[arg(
        long,
        value_name = "FROM,TO,NEW",
        allow_hyphen_values = true,
        value_parser = row,
        required_unless_present = "table",
        conflicts_with = "table"
    )]
    row: Vec<Row>,
    /// A CSV file with such rows
    #[arg(long, value_name = "FILE")]
    table: Option<PathBuf>,
    /// What to do with values that no row is about
    #[arg(long, value_enum, default_value_t = Others::Keep)]
    others: Others,
    /// The band to take, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Others {
    /// They stay as they are
    Keep,
    /// Their pixels hold no data
    Nodata,
}

#[derive(Args)]
pub struct Sieving {
    /// The file with small patches. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// Patches with fewer pixels than this get the value of the largest one beside them
    #[arg(long, value_name = "PIXELS")]
    smallest: usize,
    /// Pixels that only touch at a corner belong to one patch too
    #[arg(long)]
    corners: bool,
    /// The band to take, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Args)]
pub struct Polygonizing {
    /// The file with classes or other whole numbers; or a file of lines, each of which becomes a polygon. It is only read
    source: PathBuf,
    /// The file to write, ending in .geojson, .shp or .gpkg
    result: PathBuf,
    /// Pixels that only touch at a corner belong to one polygon too
    #[arg(long)]
    corners: bool,
    /// Leave out polygons of fewer pixels than this
    #[arg(long, value_name = "PIXELS", default_value_t = 1)]
    smallest: usize,
    /// Refuse to draw more polygons than this, before drawing any
    #[arg(long, value_name = "COUNT", default_value_t = MOST_POLYGONS)]
    most: usize,
    /// The band to take, counted from 1
    #[arg(long, default_value_t = 1)]
    band: usize,
    #[command(flatten)]
    place: Place,
    /// For a file of lines: the layer of a GeoPackage, KML, KMZ or GPX file that holds several
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    /// For a file of lines: a polygon of each area that the lines enclose together, where they cross or meet, rather than
    /// each line closed
    #[arg(long)]
    enclosed: bool,
    /// Replace the result if it exists
    #[arg(long)]
    overwrite: bool,
    #[command(flatten)]
    features: ForFeatures,
}

fn row(text: &str) -> Result<Row, String> {
    let rows = Reclassification::read(text).map_err(|error| error.to_string())?;
    match rows[..] {
        [row] => Ok(row),
        _ => Err("it takes the lower limit, the upper limit and the new value".to_owned()),
    }
}

fn index_named(text: &str) -> Result<Index, String> {
    Index::of_word(text).ok_or_else(|| {
        let words: Vec<&str> = Index::ALL.iter().map(|index| index.word()).collect();
        format!("it is one of {}", words.join(", "))
    })
}

fn part_and_band(text: &str) -> Result<(Part, String), String> {
    let words: Vec<&str> = Part::ALL.iter().map(|part| part.word()).collect();
    let wrong = || {
        format!(
            "it is a part, one of {}, then = and a band, as in nir=4",
            words.join(", ")
        )
    };
    let (part, band) = text.split_once('=').ok_or_else(wrong)?;
    let part = Part::of_word(part.trim()).ok_or_else(wrong)?;
    Ok((part, band.to_owned()))
}

pub fn index(arguments: &Indexing) -> Result<(), Box<dyn Error>> {
    let Indexing {
        index,
        sources,
        result,
        band,
        reflectance,
        changes,
    } = arguments;
    let files = open(sources)?;
    let named: Vec<Named> = (files.iter())
        .map(|(name, raster)| Named { name, raster })
        .collect();
    let given: Vec<(Part, &str)> = band
        .iter()
        .map(|(part, band)| (*part, band.as_str()))
        .collect();
    let made = index_formula(*index, &named, &given, *reflectance).map_err(|error| {
        let text = error.to_string();
        match text.ends_with("say which one is") {
            true => format!("{text}, with --band"),
            false => text,
        }
    })?;
    let parts: Vec<String> = (made.bands.iter())
        .map(|&(part, file, band)| {
            let part = part.name().to_lowercase();
            format!("{part} from band {band} of {}", named[file].name)
        })
        .collect();
    say(format_args!("{}: {}", index.name(), parts.join(", ")));
    let formula = Formula::parse(&made.text).map_err(geotiffy_core::Error::from)?;
    let task = Task::Calculate(formula);
    run_on(&task, &named, result, changes, "Working out the index")
}

pub fn calculate(arguments: &Calculation) -> Result<(), Box<dyn Error>> {
    let formula = Formula::parse(&arguments.formula).map_err(geotiffy_core::Error::from)?;
    let Calculation {
        sources,
        result,
        changes,
        ..
    } = arguments;
    run(
        &Task::Calculate(formula),
        sources,
        result,
        changes,
        "Calculating",
    )
}

pub fn reclassify(arguments: &Reclassifying) -> Result<(), Box<dyn Error>> {
    let rows = match &arguments.table {
        Some(file) => Reclassification::load(file)?,
        None => arguments.row.clone(),
    };
    let task = Task::Reclassify {
        band: arguments.band,
        table: Reclassification::new(rows, arguments.others == Others::Keep)?,
    };
    let sources = std::slice::from_ref(&arguments.source);
    let (result, changes) = (&arguments.result, &arguments.changes);
    run(&task, sources, result, changes, "Reclassifying")
}

pub fn sieve(arguments: &Sieving) -> Result<(), Box<dyn Error>> {
    let task = Task::RemovePatches {
        band: arguments.band,
        patches: Patches {
            smallest: arguments.smallest,
            with_corners: arguments.corners,
        },
    };
    let sources = std::slice::from_ref(&arguments.source);
    let (result, changes) = (&arguments.result, &arguments.changes);
    run(&task, sources, result, changes, "Removing patches")
}

pub fn run(
    task: &Task,
    sources: &[PathBuf],
    result: &Path,
    changes: &Changes,
    doing: &'static str,
) -> Result<(), Box<dyn Error>> {
    let files = open(sources)?;
    let named: Vec<Named> = (files.iter())
        .map(|(name, raster)| Named { name, raster })
        .collect();
    run_on(task, &named, result, changes, doing)
}

/// Each with its name without the ending, which a formula calls it by.
fn open(sources: &[PathBuf]) -> geotiffy_core::Result<Vec<(String, Raster)>> {
    (sources.iter())
        .map(|file| {
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            Ok((name.into_owned(), sources::open(file)?))
        })
        .collect()
}

fn run_on(
    task: &Task,
    named: &[Named],
    result: &Path,
    changes: &Changes,
    doing: &'static str,
) -> Result<(), Box<dyn Error>> {
    let options = changes.options(result)?;
    match *task {
        Task::Terrain { band, terrain, .. } if terrain.needs_metres() => {
            note_heights(named[0].raster, band);
        }
        Task::NotGround { band, .. } | Task::Standing { band, .. } => {
            note_heights(named[0].raster, band)
        }
        _ => {}
    }
    let mut progress = Progress::new(doing);
    compute(task, named, result, &options, &mut |done| {
        progress.update(done)
    })?;
    drop(progress);
    warn_about(preview_computed(task, named, &options));
    Ok(())
}

pub fn polygonize(arguments: &Polygonizing) -> Result<(), Box<dyn Error>> {
    let (source, layer) = (&arguments.source, arguments.layer.as_deref());
    if shapes::holds_features(source, layer)? {
        let given = [
            (arguments.corners, "--corners"),
            (arguments.smallest != 1, "--smallest"),
            (arguments.most != MOST_POLYGONS, "--most"),
            (arguments.band != 1, "--band"),
        ];
        let given = given
            .into_iter()
            .find_map(|(given, name)| given.then_some(name));
        if let Some(option) = given.or_else(|| arguments.place.raster_only(true)) {
            return Err(format!(
                "{option} is for rasters, and {} holds points, lines or polygons",
                source.display()
            )
            .into());
        }
        let (result, overwrite) = (&arguments.result, arguments.overwrite);
        let enclosed = arguments.enclosed;
        return shapes::lines_to_polygons(
            source,
            result,
            layer,
            overwrite,
            enclosed,
            &arguments.features,
        );
    }
    if arguments.enclosed {
        return Err(format!(
            "--enclosed is for a file of lines, and {} is a raster",
            source.display()
        )
        .into());
    }
    if layer.is_some() {
        return Err(format!(
            "--layer is for a file of lines that holds several layers, and {} is a raster",
            source.display()
        )
        .into());
    }
    refuse_features_options(&arguments.features, source)?;
    let how = Polygonize {
        with_corners: arguments.corners,
        smallest: arguments.smallest,
        most: arguments.most,
    };
    let options = geotiffy_core::ConvertOptions {
        overwrite: arguments.overwrite,
        ..arguments.place.options()?
    };
    let source = sources::open(&arguments.source)?;
    let (band, result) = (arguments.band, &arguments.result);
    let mut progress = Progress::new("Drawing polygons");
    let made = write_polygons(&source, band, &how, result, &options, &mut |done| {
        progress.update(done)
    })?;
    drop(progress);
    if made.left_out > 0 {
        let polygons = match made.left_out {
            1 => "1 polygon".to_owned(),
            many => format!("{many} polygons"),
        };
        note(format!(
            "{polygons} of fewer than {} pixels left out",
            how.smallest
        ));
    }
    if options.crs.is_some() {
        warn_about(preview_polygons(&source, band, &options));
    }
    Ok(())
}
