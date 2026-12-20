//! The rasters of a GeoPackage, and what a file that holds several things holds.

use std::path::Path;

use gdal::vector::LayerAccess;
use gdal::vector::sql::Dialect;
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};

use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::features::{
    self, FileLayer, GEOPACKAGE, LAYERS_NAMED, MOST_LAYERS, Markup, NO_SHAPES,
    refuse_unwritten_changes,
};
use crate::ground_pictures;

/// One of the rasters of a file, as [`crate::Raster::layers`] lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileRaster {
    pub name: String,
    /// Its width and height in pixels. `None` when it cannot be opened: opening it says why.
    pub size: Option<(usize, usize)>,
    pub bands: usize,
    pub crs: Option<Crs>,
}

/// What a file holds that can hold several things, as a GeoPackage, KML, KMZ or GPX file does: layers of points, lines and
/// polygons, and rasters. Each has a name, and no two the same one.
#[derive(Debug, Clone, PartialEq)]
pub struct Contents {
    /// The kind of file, such as `GeoPackage` or `KML`.
    pub format: &'static str,
    pub layers: Vec<FileLayer>,
    pub rasters: Vec<FileRaster>,
}

impl Contents {
    /// Lists them without reading features or pixels. A file that holds neither is an error.
    pub fn of(path: impl AsRef<Path>) -> Result<Contents> {
        let path = path.as_ref();
        let listed = || {
            engine::start();
            let whole = std::path::absolute(path).map_err(|error| Error::new(error.to_string()))?;
            let markup = Markup::of(&whole).filter(|markup| markup.has_pictures());
            let (layers, rasters) = match markup {
                // One pass over the file finds both.
                Some(markup) => {
                    let (layers, overlays) = features::markup_contents(&whole, markup)?;
                    (layers, ground_pictures::listed(&whole, markup, overlays))
                }
                None => {
                    let layers = match features::layers(&whole) {
                        // It may hold rasters.
                        Err(error) if error.to_string() == NO_SHAPES => Vec::new(),
                        layers => layers?,
                    };
                    let rasters = match features::is_database(&whole) {
                        true => rasters(&whole)?,
                        false => Vec::new(),
                    };
                    (layers, rasters)
                }
            };
            match layers.is_empty() && rasters.is_empty() {
                true => Err(Error::new(format!("{NO_SHAPES}, and no raster"))),
                false => Ok(Contents {
                    format: Markup::of(&whole).map_or("GeoPackage", Markup::format),
                    layers,
                    rasters,
                }),
            }
        };
        listed().map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Whether a file is read as a raster under this name, or without a name as the only thing it holds: `false` for a
    /// file that cannot hold several things, and for one that does not tell, which says why when it is opened.
    pub fn is_raster_in(path: impl AsRef<Path>, name: Option<&str>) -> bool {
        Contents::names_raster(path, name).unwrap_or(false)
    }

    /// The same, where a file that holds several things and does not tell which is meant is an error that lists them.
    pub fn names_raster(path: impl AsRef<Path>, name: Option<&str>) -> Result<bool> {
        let path = path.as_ref();
        if !features::is_database(path) && !Markup::of(path).is_some_and(Markup::has_pictures) {
            return Ok(false);
        }
        let is_raster = Contents::of(path)?.is_raster(name);
        is_raster.map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Whether what has this name is a raster, or without a name the only thing that the file holds. An error says what
    /// there is to name.
    pub fn is_raster(&self, name: Option<&str>) -> Result<bool> {
        let count = self.layers.len() + self.rasters.len();
        let all = || {
            let layers = self.layers.iter().map(|layer| printable(&layer.name));
            let rasters = self.rasters.iter();
            let rasters = rasters.map(|raster| format!("{} (a raster)", printable(&raster.name)));
            let mut names: Vec<String> = layers.chain(rasters).take(LAYERS_NAMED).collect();
            if count > LAYERS_NAMED {
                names.push(format!("and {} more", count - LAYERS_NAMED));
            }
            names.join(", ")
        };
        match name {
            Some(name) if self.rasters.iter().any(|raster| raster.name == name) => Ok(true),
            Some(name) if self.layers.iter().any(|layer| layer.name == name) => Ok(false),
            Some(name) => Err(Error::new(format!(
                "it has no layer {}: it has {}",
                printable(name),
                all()
            ))),
            None if count == 1 => Ok(self.layers.is_empty()),
            None => Err(Error::new(format!(
                "it has {count} layers, of which one has to be named: {}",
                all()
            ))),
        }
    }
}

const NO_RASTER: &str = "it holds no raster";

/// The tables with tiles, as GDAL finds them.
const TABLES: &str = "SELECT c.table_name FROM gpkg_contents c JOIN gpkg_tile_matrix_set s \
                      ON c.table_name = s.table_name WHERE c.data_type IN ('tiles', '2d-gridded-coverage')";

/// Opens a database for its rasters, so that nothing is written into it or beside it: the one named, or else whatever GDAL
/// makes of all of them. `None` when it holds none.
fn open_database(path: &Path, table: Option<&str>) -> Result<Option<Dataset>> {
    refuse_unwritten_changes(path)?;
    let table = table.map(|name| format!("TABLE={name}"));
    let mut options = vec!["IMMUTABLE=YES"];
    options.extend(table.as_deref());
    engine::forget_error();
    let opened = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_READONLY | GdalOpenFlags::GDAL_OF_RASTER,
            allowed_drivers: Some(&[GEOPACKAGE]),
            open_options: Some(&options),
            ..Default::default()
        },
    );
    match (opened, engine::failure()) {
        (Ok(dataset), _) => Ok(Some(dataset)),
        (Err(_), Some(error)) => Err(error),
        // GDAL opens none that has nothing of what was asked for, and says nothing then.
        (Err(_), None) => Ok(None),
    }
}

/// What a statement finds, each time in its first column. Names of the file are in a statement only between quotes, with
/// each quote in them doubled, so that they stay names.
fn found(dataset: &Dataset, statement: &str) -> Vec<String> {
    let answer = dataset.execute_sql(statement, None, Dialect::DEFAULT);
    let texts = answer.ok().flatten().map(|mut rows| {
        let texts = rows
            .features()
            .filter_map(|row| row.field_as_string(0).ok().flatten());
        texts.collect()
    });
    // A database without the table that is asked has nothing of the kind.
    engine::forget_error();
    texts.unwrap_or_default()
}

/// The names of the rasters.
fn names(path: &Path) -> Result<Vec<String>> {
    let Some(dataset) = open_database(path, None)? else {
        return Ok(Vec::new());
    };
    let names = found(&dataset, &format!("{TABLES} LIMIT {}", MOST_LAYERS + 1));
    if names.len() > MOST_LAYERS {
        return Err(Error::new(format!(
            "it has more than {MOST_LAYERS} rasters, which is the most"
        )));
    }
    Ok(names)
}

/// A file with tiles of this kind says so, and one that does not is known by how a tile begins.
fn refuse_webp(dataset: &Dataset, table: &str) -> Result<()> {
    let text = table.replace('\'', "''");
    let said = format!(
        "SELECT 1 FROM gpkg_extensions WHERE table_name = '{text}' AND lower(extension_name) = 'gpkg_webp'"
    );
    let name = table.replace('"', "\"\"");
    let start = format!("SELECT hex(substr(tile_data, 1, 12)) FROM \"{name}\" LIMIT 1");
    let begins_so = |start: &String| start.starts_with("52494646") && start.ends_with("57454250");
    if !found(dataset, &said).is_empty() || found(dataset, &start).iter().any(begins_so) {
        return Err(Error::new(
            "its tiles are WebP pictures, which are not read: those of PNG, JPEG and TIFF are",
        ));
    }
    Ok(())
}

/// Opens one raster of a database: the one named, or the only one. Returns its name with it.
pub(crate) fn open(path: &Path, named: Option<&str>) -> Result<(Dataset, String)> {
    let mut names = names(path)?;
    let count = names.len();
    let listed = |names: &[String]| {
        let mut listed: Vec<String> = (names.iter().take(LAYERS_NAMED))
            .map(|name| printable(name))
            .collect();
        if count > LAYERS_NAMED {
            listed.push(format!("and {} more", count - LAYERS_NAMED));
        }
        listed.join(", ")
    };
    let name = match named {
        _ if count == 0 => return Err(Error::new(NO_RASTER)),
        Some(name) => match names.iter().position(|it| it == name) {
            Some(index) => names.swap_remove(index),
            None => {
                return Err(Error::new(format!(
                    "it has no raster {}: it has {}",
                    printable(name),
                    listed(&names)
                )));
            }
        },
        None if count > 1 => {
            return Err(Error::new(format!(
                "it has {count} rasters, of which one has to be named: {}",
                listed(&names)
            )));
        }
        None => names.swap_remove(0),
    };
    let dataset = open_database(path, Some(&name))?
        .filter(|dataset| dataset.raster_count() > 0)
        .ok_or_else(|| Error::new(format!("its raster {} cannot be opened", printable(&name))))?;
    refuse_webp(&dataset, &name)?;
    Ok((dataset, name))
}

/// The rasters of a database, each opened for what it says about itself.
pub(crate) fn rasters(path: &Path) -> Result<Vec<FileRaster>> {
    let names = names(path)?;
    let rasters = names.into_iter().map(|name| {
        let dataset = open_database(path, Some(&name)).ok().flatten();
        let dataset = dataset.filter(|dataset| dataset.raster_count() > 0);
        // What one has wrong with it does not keep the others from being listed.
        engine::forget_error();
        FileRaster {
            size: dataset.as_ref().map(Dataset::raster_size),
            bands: dataset.as_ref().map_or(0, Dataset::raster_count),
            crs: (dataset.as_ref())
                .and_then(|dataset| dataset.spatial_ref().ok())
                .map(|crs| Crs::of(&crs)),
            name,
        }
    });
    Ok(rasters.collect())
}
