//! Points, lines and polygons, read from a file into memory whole.

use std::collections::HashSet;
use std::ffi::{CStr, c_int};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use gdal::vector::{
    Geometry, LayerAccess, OGRFieldType, OGRwkbGeometryType, geometry_type_flatten,
    geometry_type_has_z,
};
use gdal::{Dataset, GdalOpenFlags};

use crate::crs::Crs;
use crate::cut::Outlines;
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::job::{OnProgress, report};
use crate::new_file::SHAPEFILE;
use crate::placed::Area;

mod columns;
mod editing;
mod markup;
mod mission;
pub use mission::layer_of_routes;
mod points;
mod recounting;
mod table_writing;
mod updating;
mod writing;

pub use columns::{ColumnSummary, MOST_COMMON, NumberSummary};
pub use editing::{
    FeatureCorner, NewFeature, ShapeCorners, VectorEdit, VectorEdited, VectorEditing,
};
pub use recounting::HeightsIn;
pub use writing::GeometryKind;

pub(crate) use editing::{Added, MadeFeature, PairedFeature};

pub(crate) use markup::{Markup, Overlay, inside_zip, listed as markup_contents};

pub use points::{
    DecimalMark, PointTable, Separator, TableColumn, TableGuess, TableLayout, TableReading,
    TableSample,
};

/// The kinds of file that can be opened: GDAL's name for each, ours, and what their names end in.
const FORMATS: [(&str, &str, &[&str]); 5] = [
    ("GeoJSON", "GeoJSON", &["geojson", "json"]),
    (
        "GeoJSONSeq",
        "GeoJSON lines",
        &["geojsonl", "geojsons", "ndjson"],
    ),
    ("ESRI Shapefile", "Shapefile", &["shp"]),
    ("DXF", "DXF", &["dxf"]),
    (GEOPACKAGE, "GeoPackage", &["gpkg"]),
];

/// GDAL's name for the reader of GeoPackages.
pub(crate) const GEOPACKAGE: &str = "GPKG";

/// How a database of SQLite begins, which a GeoPackage is.
const DATABASE: &[u8] = b"SQLite format 3\0";

/// A file with more layers is a mistake, or meant to do harm.
pub(crate) const MOST_LAYERS: usize = 10_000;

/// As many layers are named when a message lists those of a file.
pub(crate) const LAYERS_NAMED: usize = 20;
/// How the file beside a database begins that says how to undo a change, while the change is not finished.
const UNFINISHED: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
pub(crate) const NO_SHAPES: &str = "it holds no points, lines or polygons";

/// The largest file, with those that belong to it. GDAL holds some kinds in memory whole while it reads them.
const MOST_BYTES: u64 = 1024 * 1024 * 1024;

/// How much memory the features of a file may take.
pub(crate) const MOST_MEMORY: usize = 1024 * 1024 * 1024;

/// A table with more is a mistake, or meant to do harm.
const MOST_COLUMNS: usize = 4096;

/// Of so many different texts in a column, each is kept once. A column with more has hardly any twice.
const MOST_SHARED: usize = 10_000;

/// After so many features the caller hears of the progress, and can stop.
const FEATURES_AT_ONCE: usize = 1024;

/// What a file with points, lines or polygons says about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorInfo {
    pub path: PathBuf,
    /// Which layer of the file it is, for a file that can hold several: a GeoPackage, KML, KMZ or GPX.
    pub layer: Option<String>,
    /// The kind of file, such as `GeoJSON` or `Shapefile`.
    pub format: &'static str,
    /// With the files that belong to it.
    pub file_size: u64,
    pub crs: Option<Crs>,
    /// Where the features lie. `None` when there are none.
    pub extent: Option<Area>,
    pub features: usize,
    /// How many features have points, how many lines, and how many polygons. One can have several of them.
    pub points: usize,
    pub lines: usize,
    pub polygons: usize,
    /// The one kind of shape the layer takes, when its file says so: a Shapefile, or a layer of a GeoPackage made for one.
    pub declared: Option<ShapeKind>,
    /// How many have no place on a map.
    pub without_place: usize,
    /// How many rows of a table were left out, since they could not be read as a point, and the line of the first.
    pub left_out: usize,
    pub first_left_out: Option<usize>,
    /// How many links to other files or to addresses it has, such as KML's `NetworkLink`. None is ever followed.
    pub links: usize,
    /// How many features the file gives a look of their own, as a KML does with its styles.
    pub styled: usize,
    /// All points, and all corners of lines and polygons.
    pub corners: usize,
    /// The lowest and the highest, when there are any.
    pub heights: Option<(f64, f64)>,
    pub columns: Vec<Column>,
    /// How a table of text was read as points. `None` for other files.
    pub table: Option<TableLayout>,
}

/// One of the layers of points, lines and polygons that a file holds.
#[derive(Debug, Clone, PartialEq)]
pub struct FileLayer {
    pub name: String,
    /// What its features are said to be: "points", "lines", "polygons", or "shapes" when they can be any of them.
    pub shapes: &'static str,
    /// How many features it has, when the file tells without reading them all.
    pub features: Option<u64>,
    pub crs: Option<Crs>,
}

/// What a file knows about each of its features, beside its shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub holds: Holds,
    /// Set when the file that it comes from holds something else there, which a new file gets as a text or a number.
    pub(crate) foreign: Option<Foreign>,
}

impl Column {
    pub(crate) fn new(name: String, holds: Holds) -> Column {
        Column {
            name,
            holds,
            foreign: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    Text,
    Whole,
    Number,
}

/// What a feature has in a column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Entry<'a> {
    Text(&'a str),
    Whole(i64),
    Number(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Points,
    Line,
    /// An outline and the holes in it. Each ends where it begins.
    Polygon,
}

/// A part of a feature.
#[derive(Debug, Clone, Copy)]
pub struct FeatureShape<'a> {
    pub kind: ShapeKind,
    features: &'a Features,
    /// Its rings, from the first up to the second.
    rings: (usize, usize),
}

/// The features of a file. They keep the coordinates of the file. A copy shares what it does not change, so it costs little.
#[derive(Debug, Clone)]
pub struct Features {
    info: VectorInfo,
    pub(crate) corners: Shared<Vec<(f64, f64)>>,
    /// One for each corner, or none at all. NaN for a corner without a height.
    heights: Shared<Vec<f64>>,
    /// Heights above the ground, as a KML says with `relativeToGround`, which only the 3D view counts: elsewhere they are
    /// none. One for each corner, or none at all, NaN for a corner without one.
    above_ground: Shared<Vec<f64>>,
    /// Where each run of corners ends.
    pub(crate) rings: Shared<Vec<u32>>,
    /// What each shape is, and where its rings end.
    pub(crate) shapes: Shared<Vec<(ShapeKind, u32)>>,
    /// Where the shapes of each feature end.
    pub(crate) ends: Shared<Vec<u32>>,
    /// In the order of the columns.
    entries: Vec<Shared<Entries>>,
    /// The number GDAL gives each feature, by which it finds it again, for a file read through GDAL. Empty for others.
    fids: Shared<Vec<i64>>,
    /// What all of it takes, in bytes, as it was counted while reading.
    memory: usize,
    /// The lowest and the highest corner of each feature, NaN without one, once somebody has asked for them.
    feature_heights: OnceLock<Arc<Vec<(f64, f64)>>>,
    /// The looks that the file gives its features, each once.
    looks: Vec<FileLook>,
    /// For each feature, its look in `looks`, or [`NO_LOOK`]. Empty when the file gives none.
    look_of: Shared<Vec<u32>>,
    /// The other files that they were made from, which saving them never replaces.
    made_from: Shared<Vec<PathBuf>>,
}

/// What a column holds that is read as a text or as a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Foreign {
    Date,
    Truth,
    Other,
}

/// A part of features that their copies share, until one of them changes it: then that one gets a copy of its own.
#[derive(Debug, Default)]
pub(crate) struct Shared<T>(Arc<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(Arc::clone(&self.0))
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Shared(Arc::new(value))
    }
}

/// A feature without a look of its own.
pub(crate) const NO_LOOK: u32 = u32::MAX;

/// How a file says that a feature looks, as a KML does with its styles. What it leaves out is as the layer has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileLook {
    /// Of lines and outlines: red, green, blue and how much it covers, from 0 to 255.
    pub line: Option<[u8; 4]>,
    /// Of lines and outlines, in pixels.
    pub width: Option<f32>,
    /// Of polygons.
    pub fill: Option<[u8; 4]>,
    pub is_filled: bool,
    pub is_outlined: bool,
    /// Of points.
    pub icon: Option<[u8; 4]>,
}

impl Default for FileLook {
    fn default() -> Self {
        FileLook {
            line: None,
            width: None,
            fill: None,
            is_filled: true,
            is_outlined: true,
            icon: None,
        }
    }
}

#[derive(Debug, Clone)]
enum Entries {
    Text(Vec<Option<Arc<str>>>),
    Whole(Vec<Option<i64>>),
    Number(Vec<Option<f64>>),
}

impl Features {
    /// Reads a GeoJSON, Shapefile or DXF file, or a GeoPackage, KML, KMZ or GPX file that holds one layer.
    pub fn open(path: impl AsRef<Path>, on_progress: OnProgress) -> Result<Self> {
        Features::open_layer(path, None, on_progress)
    }

    /// Reads one layer of a file by its name, or without a name the only one it has. Only a GeoPackage, KML, KMZ or GPX
    /// file holds several.
    pub fn open_layer(
        path: impl AsRef<Path>,
        layer: Option<&str>,
        on_progress: OnProgress,
    ) -> Result<Self> {
        let path = path.as_ref();
        open(path, layer, on_progress)
            .map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Reads the values of a table, as a join by a column takes them: a CSV or text file whose rows need no places (all its
    /// columns are values), a table of a GeoPackage, which needs no shapes, or any layer of features.
    pub fn open_table(
        path: impl AsRef<Path>,
        layer: Option<&str>,
        on_progress: OnProgress,
    ) -> Result<Self> {
        let path = path.as_ref();
        if PointTable::is_named_so(path) {
            return PointTable::open_values(path, on_progress);
        }
        let whole = std::path::absolute(path).map_err(|error| Error::new(error.to_string()));
        let opened = whole.and_then(|whole| match Markup::of(&whole) {
            Some(_) => open(&whole, layer, on_progress),
            None => open_with(&whole, layer, true, on_progress),
        });
        opened.map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Whether a file is of a kind that holds several layers, each with a name: a GeoPackage, KML, KMZ or GPX.
    pub fn can_hold_several(path: &Path) -> bool {
        is_database(path) || Markup::of(path).is_some()
    }

    /// The name of the layer that is read when none is named: the only one of a file that can hold several, which is an
    /// error when it holds more or none. `None` for other files, whose layer has no name.
    pub fn only_layer(path: impl AsRef<Path>) -> Result<Option<String>> {
        let path = path.as_ref();
        if !Features::can_hold_several(path) {
            return Ok(None);
        }
        let mut layers = Features::layers(path)?;
        match layers.len() {
            1 => Ok(layers.pop().map(|layer| layer.name)),
            // Its message says which there are.
            _ => Features::open_layer(path, None, &mut |_| std::ops::ControlFlow::Continue(()))
                .map(|_| None),
        }
    }

    /// The layers of points, lines and polygons that a file holds, without reading their features. Tables that have no
    /// shapes are no layers.
    pub fn layers(path: impl AsRef<Path>) -> Result<Vec<FileLayer>> {
        let path = path.as_ref();
        layers(path).map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Reads a file that [`Features::open_layer`] reads, or a table of text as points: as `table` says, or else as it
    /// seems to be. Only a table has use for one, and only other files have layers.
    pub fn open_as(
        path: impl AsRef<Path>,
        layer: Option<&str>,
        table: Option<&TableReading>,
        on_progress: OnProgress,
    ) -> Result<Self> {
        let path = path.as_ref();
        let cannot = |why: &str| Err(Error::new(format!("cannot open {}: {why}", path.display())));
        match (PointTable::is_named_so(path), table, layer) {
            (true, _, Some(_)) => cannot("a table of text has no layers to name"),
            (true, table, None) => PointTable::open(path, table, on_progress),
            (false, None, layer) => Features::open_layer(path, layer, on_progress),
            (false, Some(_), _) => cannot("only a table of text (.csv, .txt) is read as a table"),
        }
    }

    /// Whether the name of a file ends as those do that [`Features::open_as`] reads: the files of points, lines and
    /// polygons, and tables of points.
    pub fn is_vector_file(path: &Path) -> bool {
        Features::is_named_so(path) || PointTable::is_named_so(path)
    }

    /// Whether the name of a file ends as those do that [`Features::open`] reads.
    pub fn is_named_so(path: &Path) -> bool {
        let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
        Features::endings().any(|known| ending == *known)
    }

    /// What the names of such files end in, in small letters and without the dot.
    pub fn endings() -> impl Iterator<Item = &'static str> {
        let endings = FORMATS.iter().flat_map(|(_, _, endings)| *endings).copied();
        endings.chain(markup::ENDINGS)
    }

    pub fn info(&self) -> &VectorInfo {
        &self.info
    }

    /// The same features, said to be in this coordinate system when they say none, as the points of a table, whose
    /// coordinates someone knows. Their corners are not moved.
    pub fn assuming(self, crs: Crs) -> Features {
        match self.info.crs {
            Some(_) => self,
            None => self.with_crs(Some(crs)),
        }
    }

    /// The same features, said to be made from this file too, such as the one they were selected or cut by. Saving them never
    /// replaces it.
    pub fn also_from(mut self, file: &Path) -> Features {
        self.made_from.push(file.to_owned());
        self
    }

    /// The same features, said to be in another coordinate system: their corners are not moved.
    pub(crate) fn with_crs(mut self, crs: Option<Crs>) -> Features {
        self.info.crs = crs;
        self
    }

    /// What the features take in memory, in bytes.
    pub(crate) fn memory(&self) -> usize {
        self.memory
    }

    /// The parts of a feature, which is counted from 0.
    pub fn shapes(&self, feature: usize) -> impl Iterator<Item = FeatureShape<'_>> {
        let (first, end) = between(&self.ends, feature, |&end| end);
        (first..end).map(|shape| FeatureShape {
            kind: self.shapes[shape].0,
            features: self,
            rings: between(&self.shapes, shape, |shape| shape.1),
        })
    }

    /// How many features there are.
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// The lowest and the highest corner of a feature. `None` when the file gives it no height. They are looked for
    /// once, for all features, since a rule for colours asks for each of them again with every tile.
    pub fn heights(&self, feature: usize) -> Option<(f64, f64)> {
        let of = |feature: usize| {
            let heights = (self.shapes(feature).flat_map(|shape| shape.rings()))
                .flat_map(|(_, heights)| heights.iter().copied())
                .filter(|height| height.is_finite());
            heights.fold((f64::NAN, f64::NAN), |(low, high), height| {
                (f64::min(low, height), f64::max(high, height))
            })
        };
        let all =
            (self.feature_heights).get_or_init(|| Arc::new((0..self.len()).map(of).collect()));
        all.get(feature).copied().filter(|(low, _)| !low.is_nan())
    }

    /// Whether corners have heights above the sea, and whether they have heights above the ground.
    pub fn has_heights(&self) -> (bool, bool) {
        let some = |all: &[f64]| all.iter().any(|height| !height.is_nan());
        (some(&self.heights), some(&self.above_ground))
    }

    /// The height of each corner, NaN where one has none. Empty when the file gives none.
    pub(crate) fn corner_heights(&self) -> &[f64] {
        &self.heights
    }

    /// The height of each corner above the ground, NaN where one has none. Empty when the file gives none.
    pub(crate) fn corner_heights_above_ground(&self) -> &[f64] {
        &self.above_ground
    }

    /// The shapes of a feature, each with where the corners of each of its rings begin and end.
    pub(crate) fn shapes_of(
        &self,
        feature: usize,
    ) -> impl Iterator<Item = (ShapeKind, Vec<(usize, usize)>)> + '_ {
        let (first, end) = between(&self.ends, feature, |&end| end);
        (first..end).map(|shape| {
            let (first, end) = between(&self.shapes, shape, |shape| shape.1);
            let rings = (first..end).map(|ring| between(&self.rings, ring, |&end| end));
            (self.shapes[shape].0, rings.collect())
        })
    }

    /// What a feature has in a column, both counted from 0. `None` when the file does not say, or has no such feature or column.
    pub fn entry(&self, feature: usize, column: usize) -> Option<Entry<'_>> {
        match &**self.entries.get(column)? {
            Entries::Text(all) => all.get(feature)?.as_deref().map(Entry::Text),
            Entries::Whole(all) => all.get(feature)?.map(Entry::Whole),
            Entries::Number(all) => all.get(feature)?.map(Entry::Number),
        }
    }

    /// The look that the file gives a feature. `None` when it gives none.
    /// The number GDAL gives a feature in its file, by which it is found again. `None` for a file not read through GDAL.
    pub(crate) fn fid(&self, feature: usize) -> Option<i64> {
        self.fids.get(feature).copied()
    }

    pub fn look(&self, feature: usize) -> Option<&FileLook> {
        let index = *self.look_of.get(feature)?;
        self.looks.get(index as usize)
    }

    /// The widest line of the looks that the file gives, in pixels.
    pub(crate) fn widest_look(&self) -> f32 {
        (self.looks.iter()).fold(0.0, |widest, look| widest.max(look.width.unwrap_or(0.0)))
    }
}

/// From where to where the parts of one of them go, when each only says where its own end.
pub(crate) fn between<T>(all: &[T], index: usize, end: impl Fn(&T) -> u32) -> (usize, usize) {
    let first = index.checked_sub(1).map_or(0, |before| end(&all[before]));
    (first as usize, end(&all[index]) as usize)
}

impl<'a> FeatureShape<'a> {
    /// Its points, its line, or its outline and then its holes, each with the height of every corner. The heights are empty when
    /// the file has none, and NaN where one is missing.
    pub fn rings(&self) -> impl Iterator<Item = (&'a [(f64, f64)], &'a [f64])> + use<'a> {
        let all = self.features;
        (self.rings.0..self.rings.1).map(move |ring| {
            let (first, end) = between(&all.rings, ring, |&end| end);
            let heights = match all.heights.is_empty() {
                true => &[][..],
                false => &all.heights[first..end],
            };
            (&all.corners[first..end], heights)
        })
    }
}

/// Opens a file with GDAL, with these of its drivers and no others.
pub(crate) fn open_vectors(file: &Path, drivers: &[&str], otherwise: &str) -> Result<Dataset> {
    engine::start();
    let cannot = |error: std::io::Error| Error::new(error.to_string());
    if !fs::metadata(file).map_err(cannot)?.is_file() {
        return Err(Error::new("not a file"));
    }
    // GDAL does not say when the system refuses.
    fs::File::open(file).map_err(cannot)?;
    // An absolute path to a file that exists is never taken for anything else by GDAL.
    let path = std::path::absolute(file).map_err(cannot)?;
    // A database is opened by the reader of GeoPackages and no other, and so that nothing is written beside it and no
    // lock is taken: opening one in the usual way makes files beside it when it is kept in write-ahead mode.
    let is_database = is_database(file);
    let geopackage = [GEOPACKAGE];
    let (drivers, options): (&[&str], Option<&[&str]>) = match is_database {
        true if drivers.contains(&GEOPACKAGE) => (&geopackage, Some(&["IMMUTABLE=YES"])),
        true => return Err(Error::new(otherwise)),
        false => (drivers, None),
    };
    if is_database {
        refuse_unwritten_changes(file)?;
    }
    let flags = GdalOpenFlags::GDAL_OF_VECTOR;
    let dataset = engine::open_read_only(&path, flags, drivers, options.unwrap_or_default())?;
    dataset.ok_or_else(|| match is_database && is_geopackage(file) {
        // GDAL opens none that has nothing of what was asked for.
        true => Error::new(NO_SHAPES),
        false => Error::new(otherwise),
    })
}

/// What a GeoPackage keeps about one of its layers under these names, as [`LineFile::write_points`](crate::lines::LineFile::write_points)
/// writes it. `None` for a name that it does not have.
pub(crate) fn about_layer(file: &Path, layer: &str, names: &[&str]) -> Result<Vec<Option<String>>> {
    use gdal::Metadata;
    let dataset = open_vectors(file, &[GEOPACKAGE], "it is no GeoPackage")?;
    engine::forget_error();
    let layer = dataset.layer_by_name(layer)?;
    Ok(names
        .iter()
        .map(|name| layer.metadata_item(name, ""))
        .collect())
}

/// Whether a database says in its first bytes that it is a GeoPackage, of any version.
fn is_geopackage(file: &Path) -> bool {
    use std::io::Read;
    let mut start = [0; 72];
    let read = fs::File::open(file).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok()
        && [b"GPKG", b"GP10", b"GP11"].contains(&&[start[68], start[69], start[70], start[71]])
}

/// Whether a file is a database of map tiles, by its name: such files need not say it themselves.
pub(crate) fn is_tiled(file: &Path) -> bool {
    begins_as_database(file) && crate::map_tiles::is_one_file(file) && !is_geopackage(file)
}

/// Whether a file is a database of SQLite that can hold layers, as a GeoPackage does.
pub(crate) fn is_database(file: &Path) -> bool {
    begins_as_database(file) && !is_tiled(file)
}

fn begins_as_database(file: &Path) -> bool {
    use std::io::Read;
    let mut start = [0; DATABASE.len()];
    let read = fs::File::open(file).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok() && start == DATABASE
}

/// A database in write-ahead mode keeps its latest changes in a file beside it until the program that made them puts
/// them into the database, and in the other modes a file beside it says how to undo a change that is not finished.
/// Opened so that nothing is written, the database shows without regard to either, which would be an old state, or half
/// of a new one.
pub(crate) fn refuse_unwritten_changes(file: &Path) -> Result<()> {
    use std::io::Read;
    let beside = |ending: &str| {
        let mut name = file.as_os_str().to_owned();
        name.push(ending);
        name
    };
    let is_ahead = fs::metadata(beside("-wal")).is_ok_and(|about| about.len() > 0);
    // One that has done its work is taken away, emptied, or loses these first bytes.
    let mut start = [0; UNFINISHED.len()];
    let journal = fs::File::open(beside("-journal"));
    let is_unfinished = journal.is_ok_and(|mut it| it.read_exact(&mut start).is_ok());
    match is_ahead || (is_unfinished && start == UNFINISHED) {
        true => Err(Error::new(
            "another program has not finished writing its changes to it: close it there, or open it there and close it",
        )),
        false => Ok(()),
    }
}

/// The one kind of shape a layer of a Shapefile or a GeoPackage takes, when it says so.
fn declared_of(kind: OGRwkbGeometryType::Type) -> Option<ShapeKind> {
    match shapes_of(kind) {
        "points" => Some(ShapeKind::Points),
        "lines" => Some(ShapeKind::Line),
        "polygons" => Some(ShapeKind::Polygon),
        _ => None,
    }
}

/// What the features of a layer are said to be.
fn shapes_of(kind: OGRwkbGeometryType::Type) -> &'static str {
    use OGRwkbGeometryType as G;
    match geometry_type_flatten(kind) {
        G::wkbPoint | G::wkbMultiPoint => "points",
        G::wkbLineString
        | G::wkbMultiLineString
        | G::wkbCircularString
        | G::wkbCompoundCurve
        | G::wkbCurve
        | G::wkbMultiCurve => "lines",
        G::wkbPolygon
        | G::wkbMultiPolygon
        | G::wkbCurvePolygon
        | G::wkbSurface
        | G::wkbMultiSurface
        | G::wkbTriangle
        | G::wkbTIN
        | G::wkbPolyhedralSurface => "polygons",
        _ => "shapes",
    }
}

/// Which layers of a file hold shapes, counted from 0: a table of a database that has none is no layer here.
fn with_shapes(dataset: &Dataset) -> Result<Vec<usize>> {
    let count = dataset.layer_count();
    if count > MOST_LAYERS {
        return Err(Error::new(format!(
            "it has {count} layers, and {MOST_LAYERS} is the most"
        )));
    }
    let layers = dataset.layers().enumerate();
    Ok(layers
        .filter(|(_, layer)| layer.defn().geometry_type() != OGRwkbGeometryType::wkbNone)
        .map(|(index, _)| index)
        .collect())
}

pub(crate) fn layers(path: &Path) -> Result<Vec<FileLayer>> {
    if let Some(markup) = Markup::of(path) {
        return markup::layers(path, markup);
    }
    let dataset = open_vectors(
        path,
        &FORMATS.map(|format| format.0),
        "it is neither GeoJSON, a Shapefile, DXF nor a GeoPackage",
    )?;
    let with_shapes = with_shapes(&dataset)?;
    let layers = with_shapes.iter().map(|&index| {
        let layer = dataset.layer(index)?;
        // One that cannot be read is listed with the others, and says why when it is opened.
        Ok(FileLayer {
            name: layer.name(),
            shapes: shapes_of(layer.defn().geometry_type()),
            features: layer.try_feature_count(),
            crs: layer.spatial_ref().as_ref().map(Crs::of),
        })
    });
    layers.collect()
}

/// With the files beside it that GDAL reads together with it.
fn size_with_others(file: &Path) -> u64 {
    let size = |file: &Path| fs::metadata(file).map_or(0, |about| about.len());
    let is_shapefile = (file.extension()).is_some_and(|it| it.eq_ignore_ascii_case("shp"));
    let others = SHAPEFILE.iter().filter(|_| is_shapefile).map(|ending| {
        let beside = file.with_extension(ending);
        match beside.exists() {
            true => size(&beside),
            // Where small and capital letters are not the same, GDAL looks for both.
            false => size(&file.with_extension(ending.to_ascii_uppercase())),
        }
    });
    size(file) + others.sum::<u64>()
}

/// Farther from the middle than any coordinate system reaches: numbers of this size no longer tell places a metre apart.
const FARTHEST: f64 = 1e15;

/// Whether a corner can be drawn. One that is endless, or so far away that the size of all corners together has no end,
/// cannot.
pub(crate) fn is_a_place((x, y): (f64, f64)) -> bool {
    x.abs() <= FARTHEST && y.abs() <= FARTHEST
}

pub(crate) fn open(path: &Path, named: Option<&str>, on_progress: OnProgress) -> Result<Features> {
    open_with(path, named, false, on_progress)
}

/// Reads a layer, or with `tables` a table of a database too, which has no shapes.
fn open_with(
    path: &Path,
    named: Option<&str>,
    tables: bool,
    on_progress: OnProgress,
) -> Result<Features> {
    // As a raster does: what is drawn later is this file, wherever the program is then.
    let whole = std::path::absolute(path).map_err(|error| Error::new(error.to_string()))?;
    let path = whole.as_path();
    if let Some(markup) = Markup::of(path) {
        return markup::open(path, markup, named, on_progress);
    }
    let file_size = size_with_others(path);
    // A database is read row by row, and is often far larger than the one layer that is wanted of it: what is read of it
    // has its limit in memory.
    if file_size > MOST_BYTES && !is_database(path) {
        return Err(Error::new(format!(
            "it is too large: {file_size} bytes, and {MOST_BYTES} is the most"
        )));
    }
    report(on_progress, 0, 1)?;
    let dataset = open_vectors(
        path,
        &FORMATS.map(|format| format.0),
        "it is neither GeoJSON, a Shapefile, DXF nor a GeoPackage",
    )?;
    let driver = dataset.driver().short_name();
    let format = FORMATS.iter().find(|format| format.0 == driver);
    let format = format.map_or("unknown", |format| format.1);
    // A table without shapes, which only a join by a column takes, is one too then.
    let with_shapes = match tables {
        false => with_shapes(&dataset)?,
        true => (0..dataset.layer_count().min(MOST_LAYERS)).collect(),
    };
    // What another layer has wrong with it does not keep this one from being read.
    engine::forget_error();
    let count = with_shapes.len();
    let name_of = |index: usize| dataset.layer(index).map(|layer| layer.name());
    let names = || {
        let names = with_shapes.iter().take(LAYERS_NAMED);
        let names: Vec<String> = names.filter_map(|&index| name_of(index).ok()).collect();
        listing(names.iter().map(String::as_str), count)
    };
    let mut layer = match named {
        _ if count == 0 => {
            return Err(Error::new(NO_SHAPES));
        }
        Some(name) => {
            match (with_shapes.iter()).find(|&&index| name_of(index).is_ok_and(|it| it == name)) {
                Some(&index) => dataset.layer(index)?,
                None => {
                    return Err(Error::new(format!(
                        "it has no layer {}: it has {}",
                        printable(name),
                        names()
                    )));
                }
            }
        }
        None if count > 1 => {
            return Err(Error::new(format!(
                "it has {count} layers, of which one has to be named: {}",
                names()
            )));
        }
        None => dataset.layer(with_shapes[0])?,
    };
    // Only a file that can hold several says which one this is.
    let layer_name = (driver == GEOPACKAGE).then(|| layer.name());
    // Other files take any kind, whatever they say.
    let declared = match driver.as_str() {
        GEOPACKAGE | "ESRI Shapefile" => declared_of(layer.defn().geometry_type()),
        _ => None,
    };

    let definitions: Vec<_> = layer.defn().fields().collect();
    if definitions.len() > MOST_COLUMNS {
        return Err(Error::new(format!(
            "it has {} columns, and {MOST_COLUMNS} is the most",
            definitions.len()
        )));
    }
    let mut columns: Vec<Column> = (definitions.iter())
        .map(|field| Column {
            name: printable(&field.name()),
            foreign: None,
            holds: match field.field_type() {
                OGRFieldType::OFTInteger | OGRFieldType::OFTInteger64 => Holds::Whole,
                OGRFieldType::OFTReal => Holds::Number,
                _ => Holds::Text,
            },
        })
        .collect();
    for (index, (field, column)) in definitions.iter().zip(&mut columns).enumerate() {
        // SAFETY: the definitions belong to the layer, which outlives the calls, and it has a field of this number.
        let is_truth = unsafe {
            let field = gdal_sys::OGR_FD_GetFieldDefn(layer.defn().c_defn(), index as i32);
            gdal_sys::OGR_Fld_GetSubType(field) == gdal_sys::OGRFieldSubType::OFSTBoolean
        };
        column.foreign = match field.field_type() {
            OGRFieldType::OFTInteger if is_truth => Some(Foreign::Truth),
            OGRFieldType::OFTString
            | OGRFieldType::OFTInteger
            | OGRFieldType::OFTInteger64
            | OGRFieldType::OFTReal => None,
            OGRFieldType::OFTDate | OGRFieldType::OFTTime | OGRFieldType::OFTDateTime => {
                Some(Foreign::Date)
            }
            _ => Some(Foreign::Other),
        };
    }
    let mut reading = Reading {
        shared: vec![HashSet::new(); columns.len()],
        memory: 0,
        kinds: [0; 3],
        without_place: 0,
        found: Features {
            entries: (columns.iter())
                .map(|it| Entries::new(it.holds).into())
                .collect(),
            info: VectorInfo {
                path: path.to_owned(),
                layer: layer_name,
                format,
                file_size,
                crs: layer.spatial_ref().as_ref().map(Crs::of),
                extent: None,
                features: 0,
                points: 0,
                lines: 0,
                polygons: 0,
                declared,
                without_place: 0,
                left_out: 0,
                first_left_out: None,
                links: 0,
                styled: 0,
                corners: 0,
                heights: None,
                columns,
                table: None,
            },
            corners: Shared::default(),
            heights: Shared::default(),
            above_ground: Shared::default(),
            rings: Shared::default(),
            shapes: Shared::default(),
            ends: Shared::default(),
            fids: Shared::default(),
            memory: 0,
            feature_heights: OnceLock::new(),
            looks: Vec::new(),
            look_of: Shared::default(),
            made_from: Shared::default(),
        },
    };
    let expected = layer.try_feature_count().unwrap_or(0) as usize;
    for (index, feature) in layer.features().enumerate() {
        if index % FEATURES_AT_ONCE == 0 {
            report(on_progress, index.min(expected), expected)?;
        }
        reading.add(&feature)?;
    }
    if let Some(error) = engine::failure() {
        return Err(error);
    }
    report(on_progress, 1, 1)?;
    Ok(reading.finish())
}

impl Features {
    /// Features made in memory: one for each outline, with its name in the column `name`.
    pub(crate) fn of_outlines(outlines: &Outlines) -> Result<Features> {
        let mut reading = Reading::empty();
        reading.found.info.crs = outlines.crs.clone();
        for outline in &outlines.list {
            for polygon in &outline.polygons {
                reading.add_made(ShapeKind::Polygon, polygon)?;
            }
            let has_polygons = !outline.polygons.is_empty();
            reading.kinds[ShapeKind::Polygon as usize] += usize::from(has_polygons);
            reading.without_place += usize::from(!has_polygons);
            let shapes = reading.found.shapes.len() as u32;
            reading.found.ends.push(shapes);
        }
        let mut features = reading.finish();
        features.info.columns = vec![Column::new("name".to_owned(), Holds::Text)];
        let names = outlines.list.iter().map(|it| Some(it.name.as_str().into()));
        features.entries = vec![Entries::Text(names.collect()).into()];
        Ok(features)
    }
}

/// The shapes of one feature made in memory: the kind of each, and its rings.
#[cfg(test)]
pub(crate) type Shapes = Vec<(ShapeKind, Vec<Vec<(f64, f64)>>)>;

#[cfg(test)]
impl Features {
    /// Gives the features the columns `name`, `count` and `size`, with a row for each feature.
    pub(crate) fn set_columns_for_tests(
        &mut self,
        rows: &[(Option<&str>, Option<i64>, Option<f64>)],
    ) {
        assert_eq!(rows.len(), self.len());
        let column = |name: &str, holds: Holds| Column::new(name.to_owned(), holds);
        self.info.columns = vec![
            column("name", Holds::Text),
            column("count", Holds::Whole),
            column("size", Holds::Number),
        ];
        self.entries = vec![
            Entries::Text(rows.iter().map(|row| row.0.map(Arc::from)).collect()).into(),
            Entries::Whole(rows.iter().map(|row| row.1).collect()).into(),
            Entries::Number(rows.iter().map(|row| row.2).collect()).into(),
        ];
    }

    pub(crate) fn set_column_name_for_tests(&mut self, column: usize, name: &str) {
        self.info.columns[column].name = name.to_owned();
    }

    /// Gives each corner a height, by its number.
    pub(crate) fn set_heights_for_tests(&mut self, height: impl Fn(usize) -> f64) {
        self.heights = (0..self.corners.len())
            .map(height)
            .collect::<Vec<_>>()
            .into();
        self.feature_heights = OnceLock::new();
    }

    /// Gives each feature the look of the file, or none.
    pub(crate) fn set_looks_for_tests(&mut self, looks: &[Option<FileLook>]) {
        self.looks = looks.iter().flatten().copied().collect();
        let mut next = 0;
        self.look_of = Shared::from(
            (looks.iter())
                .map(|look| match look {
                    Some(_) => {
                        next += 1;
                        next - 1
                    }
                    None => NO_LOOK,
                })
                .collect::<Vec<_>>(),
        );
        self.info.styled = next as usize;
    }

    /// Features made in memory: for each one its shapes, and for each shape its rings.
    pub(crate) fn from_shapes(crs: Option<Crs>, features: &[Shapes]) -> Features {
        let mut reading = Reading::empty();
        reading.found.info.crs = crs;
        for shapes in features {
            for (kind, rings) in shapes {
                reading.add_made(*kind, rings).unwrap();
                reading.kinds[*kind as usize] += 1;
            }
            reading.without_place += usize::from(shapes.is_empty());
            reading.found.ends.push(reading.found.shapes.len() as u32);
        }
        reading.finish()
    }
}

/// Features as they come from the file.
struct Reading {
    found: Features,
    /// The texts of each column that were met already.
    shared: Vec<HashSet<Arc<str>>>,
    /// What all of it takes, in bytes.
    memory: usize,
    /// As [`ShapeKind`] has them.
    kinds: [usize; 3],
    without_place: usize,
}

impl Entries {
    fn new(holds: Holds) -> Self {
        match holds {
            Holds::Text => Entries::Text(Vec::new()),
            Holds::Whole => Entries::Whole(Vec::new()),
            Holds::Number => Entries::Number(Vec::new()),
        }
    }
}

/// The names of the first layers of a file for a message, of `count` in all.
pub(crate) fn listing<'a>(names: impl Iterator<Item = &'a str>, count: usize) -> String {
    let mut names: Vec<String> = names.take(LAYERS_NAMED).map(printable).collect();
    if count > LAYERS_NAMED {
        names.push(format!("and {} more", count - LAYERS_NAMED));
    }
    names.join(", ")
}

/// Why a file whose features would take too much memory is not read.
pub(crate) fn too_much() -> Error {
    Error::new(format!(
        "it holds too much: its features would take more than {} MB of memory",
        MOST_MEMORY / (1024 * 1024)
    ))
}

impl Reading {
    /// No features yet, of no file.
    fn empty() -> Self {
        Reading {
            found: Features {
                info: VectorInfo {
                    path: PathBuf::new(),
                    layer: None,
                    format: "memory",
                    file_size: 0,
                    crs: None,
                    extent: None,
                    features: 0,
                    points: 0,
                    lines: 0,
                    polygons: 0,
                    declared: None,
                    without_place: 0,
                    left_out: 0,
                    first_left_out: None,
                    links: 0,
                    styled: 0,
                    corners: 0,
                    heights: None,
                    columns: Vec::new(),
                    table: None,
                },
                corners: Shared::default(),
                heights: Shared::default(),
                above_ground: Shared::default(),
                rings: Shared::default(),
                shapes: Shared::default(),
                ends: Shared::default(),
                entries: Vec::new(),
                fids: Shared::default(),
                memory: 0,
                feature_heights: OnceLock::new(),
                looks: Vec::new(),
                look_of: Shared::default(),
                made_from: Shared::default(),
            },
            shared: Vec::new(),
            memory: 0,
            kinds: [0; 3],
            without_place: 0,
        }
    }

    /// Adds a shape that comes from no file.
    fn add_made(&mut self, kind: ShapeKind, rings: &[Vec<(f64, f64)>]) -> Result<()> {
        for ring in rings {
            let found = &mut self.found;
            found.corners.extend(ring);
            // As the reader of files closes outlines.
            if kind == ShapeKind::Polygon && ring.first() != ring.last() {
                found.corners.extend(ring.first());
            }
            found.rings.push(found.corners.len() as u32);
        }
        self.end_shape(kind)
    }

    fn add(&mut self, feature: &gdal::vector::Feature) -> Result<()> {
        // SAFETY: the feature is GDAL's, and alive while it is read.
        let fid = unsafe { gdal_sys::OGR_F_GetFID(feature.c_feature()) };
        self.found.fids.push(fid);
        self.memory += size_of::<i64>();
        let first = self.found.shapes.len();
        // Not `Feature::geometry`, which panics for one that has none.
        if let Ok(geometry) = feature.geometry_by_index(0)
            && geometry.has_gdal_ptr()
        {
            self.add_shape(geometry)?;
        }
        self.count_feature(first)?;

        for column in 0..self.found.entries.len() {
            let mut text_size = 0;
            // SAFETY: the feature outlives the calls, and it has as many columns as its layer, whose number fits.
            unsafe {
                let (feature, field) = (feature.c_feature(), column as c_int);
                let is_there = gdal_sys::OGR_F_IsFieldSetAndNotNull(feature, field) != 0;
                match &mut *self.found.entries[column] {
                    Entries::Whole(all) => all.push(
                        is_there.then(|| gdal_sys::OGR_F_GetFieldAsInteger64(feature, field)),
                    ),
                    Entries::Number(all) => {
                        all.push(is_there.then(|| gdal_sys::OGR_F_GetFieldAsDouble(feature, field)))
                    }
                    Entries::Text(all) => all.push(is_there.then(|| {
                        let text = CStr::from_ptr(gdal_sys::OGR_F_GetFieldAsString(feature, field));
                        let text = text.to_string_lossy();
                        let shared = &mut self.shared[column];
                        if let Some(known) = shared.get(&*text) {
                            return known.clone();
                        }
                        let text: Arc<str> = text.into();
                        // With the two counters in front of the letters.
                        text_size = text.len() + 2 * size_of::<usize>();
                        if shared.len() < MOST_SHARED {
                            shared.insert(text.clone());
                        }
                        text
                    })),
                }
            }
            self.use_memory(size_of::<Option<i64>>() + text_size)?;
        }
        Ok(())
    }

    /// A feature ends, whose shapes are those from `first` on.
    fn count_feature(&mut self, first: usize) -> Result<()> {
        let added = &self.found.shapes[first..];
        self.without_place += usize::from(added.is_empty());
        for kind in [ShapeKind::Points, ShapeKind::Line, ShapeKind::Polygon] {
            self.kinds[kind as usize] += usize::from(added.iter().any(|shape| shape.0 == kind));
        }
        self.found.ends.push(self.found.shapes.len() as u32);
        self.use_memory(size_of::<u32>())
    }

    fn use_memory(&mut self, bytes: usize) -> Result<()> {
        self.memory += bytes;
        match self.memory > MOST_MEMORY {
            true => Err(too_much()),
            false => Ok(()),
        }
    }

    /// Adds a shape, which can be several in one.
    fn add_shape(&mut self, geometry: &Geometry) -> Result<()> {
        let kind = match geometry_type_flatten(geometry.geometry_type()) {
            OGRwkbGeometryType::wkbPoint => ShapeKind::Points,
            OGRwkbGeometryType::wkbLineString | OGRwkbGeometryType::wkbLinearRing => {
                ShapeKind::Line
            }
            OGRwkbGeometryType::wkbPolygon | OGRwkbGeometryType::wkbTriangle => ShapeKind::Polygon,
            OGRwkbGeometryType::wkbMultiPoint => {
                for part in 0..geometry.geometry_count() {
                    self.add_ring(&geometry.get_geometry(part), false)?;
                }
                return self.end_shape(ShapeKind::Points);
            }
            // Those that hold others.
            _ => {
                for part in 0..geometry.geometry_count() {
                    self.add_shape(&geometry.get_geometry(part))?;
                }
                return Ok(());
            }
        };
        match kind {
            ShapeKind::Polygon => {
                for part in 0..geometry.geometry_count() {
                    let is_outline = part == 0;
                    let is_added = self.add_ring(&geometry.get_geometry(part), true)?;
                    // The holes of nothing are not a shape.
                    if is_outline && !is_added {
                        return Ok(());
                    }
                }
            }
            _ => {
                self.add_ring(geometry, false)?;
            }
        }
        self.end_shape(kind)
    }

    /// What rings were added since the last shape become one.
    fn end_shape(&mut self, kind: ShapeKind) -> Result<()> {
        let begun = self.found.shapes.last().map_or(0, |shape| shape.1);
        let end = self.found.rings.len() as u32;
        if end > begun {
            self.found.shapes.push((kind, end));
            self.use_memory(size_of::<(ShapeKind, u32)>())?;
        }
        Ok(())
    }

    /// Adds a run of corners, unless it is empty or has some that are not numbers. Says whether it did. An outline that does
    /// not end where it begins, which GDAL lets pass with a warning, gets its first corner again when `closes`: what fills
    /// it counts on that.
    fn add_ring(&mut self, geometry: &Geometry, closes: bool) -> Result<bool> {
        let has_heights = geometry_type_has_z(geometry.geometry_type());
        // With the corner that may be added. The copy is not made when the corners would take too much.
        let count = geometry.point_count() + usize::from(closes);
        if self.memory + count * size_of::<(f64, f64)>() > MOST_MEMORY {
            return Err(too_much());
        }
        let mut points = Vec::with_capacity(count);
        geometry.get_points(&mut points);
        self.add_points(points, has_heights, false, closes)
    }

    /// Adds a run of corners with their heights, NaN where one has none, as [`Reading::add_ring`] does. Heights
    /// `above_ground` are kept apart, and the corners have none.
    fn add_corners(
        &mut self,
        corners: &[(f64, f64, f64)],
        above_ground: bool,
        closes: bool,
    ) -> Result<bool> {
        let has_heights = corners.iter().any(|corner| !corner.2.is_nan());
        let (heights, above) = match above_ground {
            true => (false, has_heights),
            false => (has_heights, false),
        };
        self.add_points(corners.to_vec(), heights, above, closes)
    }

    fn add_points(
        &mut self,
        mut points: Vec<(f64, f64, f64)>,
        has_heights: bool,
        has_above: bool,
        closes: bool,
    ) -> Result<bool> {
        // With the corner that may be added.
        let count = points.len() + usize::from(closes);
        let found = &mut self.found;
        let widens = has_heights && found.heights.is_empty();
        let widens_above = has_above && found.above_ground.is_empty();
        let mut bytes = size_of::<u32>() + count * size_of::<(f64, f64)>();
        for (widens, has, kept) in [
            (widens, has_heights, &found.heights),
            (widens_above, has_above, &found.above_ground),
        ] {
            if widens {
                bytes += found.corners.len() * size_of::<f64>();
            }
            if has || !kept.is_empty() {
                bytes += count * size_of::<f64>();
            }
        }
        // Before any of it is copied.
        self.use_memory(bytes)?;
        if closes
            && let (Some(&first), Some(&last)) = (points.first(), points.last())
            && (first.0, first.1) != (last.0, last.1)
        {
            points.push(first);
        }
        let is_whole = points.iter().all(|point| is_a_place((point.0, point.1)));
        if points.is_empty() || !is_whole {
            return Ok(false);
        }
        let found = &mut self.found;
        if widens {
            found.heights.resize(found.corners.len(), f64::NAN);
        }
        if widens_above {
            found.above_ground.resize(found.corners.len(), f64::NAN);
        }
        found.corners.extend(points.iter().map(|it| (it.0, it.1)));
        for (has, kept) in [
            (has_heights, &mut found.heights),
            (has_above, &mut found.above_ground),
        ] {
            if has {
                kept.extend(points.iter().map(|it| it.2));
            } else if !kept.is_empty() {
                kept.resize(found.corners.len(), f64::NAN);
            }
        }
        found.rings.push(found.corners.len() as u32);
        Ok(true)
    }

    fn finish(self) -> Features {
        let mut found = self.found;
        found.memory = self.memory;
        let heights = found.heights.iter().copied().filter(|it| it.is_finite());
        let info = &mut found.info;
        info.heights = heights.fold(None, |all: Option<(f64, f64)>, height| {
            let (lowest, highest) = all.unwrap_or((height, height));
            Some((lowest.min(height), highest.max(height)))
        });
        info.extent = Area::around(found.corners.iter().copied());
        info.features = found.ends.len();
        info.corners = found.corners.len();
        [info.points, info.lines, info.polygons] = self.kinds;
        info.without_place = self.without_place;
        found
    }
}

#[cfg(test)]
mod tests {
    use crate::engine;

    unsafe extern "C" {
        fn CPLHTTPEnabled() -> std::ffi::c_int;
    }

    /// A GeoJSON file can name an address on the web as its coordinate system, and GDAL would ask there.
    #[test]
    fn gdal_cannot_use_the_network() {
        engine::start();
        // SAFETY: takes nothing and only answers.
        assert_eq!(unsafe { CPLHTTPEnabled() }, 0);
    }
}
