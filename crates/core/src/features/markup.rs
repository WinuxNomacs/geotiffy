//! KML, KMZ and GPX: files of XML, read by a reader of our own. GDAL's would need one more library, and keep only the name
//! and description of a place in a KML.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::mission;
use super::points::{kind, number, utf16, windows_1252};
use super::{
    Column, DecimalMark, Entries, Features, FileLayer, FileLook, Holds, MOST_BYTES, MOST_COLUMNS,
    MOST_LAYERS, MOST_MEMORY, MOST_SHARED, NO_LOOK, NO_SHAPES, Reading, ShapeKind, Shared,
    VectorInfo, listing, too_much,
};
use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::job::{OnProgress, report};

mod gpx;
mod kml;
mod rewriting;

pub(crate) use kml::Overlay;
pub(super) use rewriting::{Measured, not_kept, rewrite};

/// How deep elements may be nested. KML nests folders in folders, but never nearly so deep.
pub(crate) const MOST_DEPTH: usize = 100;

/// After so many elements the caller hears of the progress, and can stop.
const ELEMENTS_AT_ONCE: usize = 64 * 1024;

/// The kinds of file that this reader reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Markup {
    Kml,
    /// A zip that holds a KML, and the pictures and icons it names.
    Kmz,
    Gpx,
}

/// What their names end in, in small letters and without the dot.
pub(super) const ENDINGS: [&str; 3] = ["kml", "kmz", "gpx"];

impl Markup {
    /// The kind of a file by the end of its name.
    pub(crate) fn of(path: &Path) -> Option<Markup> {
        let ending = path.extension()?.to_str()?.to_ascii_lowercase();
        match ending.as_str() {
            "kml" => Some(Markup::Kml),
            "kmz" => Some(Markup::Kmz),
            "gpx" => Some(Markup::Gpx),
            _ => None,
        }
    }

    /// Whether it can lay pictures on the ground, as KML does.
    pub(crate) fn has_pictures(self) -> bool {
        matches!(self, Markup::Kml | Markup::Kmz)
    }

    /// As `info` names it.
    pub(crate) fn format(self) -> &'static str {
        match self {
            Markup::Kml => "KML",
            Markup::Kmz => "KMZ",
            Markup::Gpx => "GPX",
        }
    }
}

/// The corners of a run, each with its height: NaN where there is none.
pub(super) type Ring = Vec<(f64, f64, f64)>;

/// A feature as it is read: its shapes with their rings, and what it has in each column, by the name of the column.
#[derive(Debug, Default)]
pub(super) struct Place {
    pub(super) shapes: Vec<(ShapeKind, Vec<Ring>)>,
    /// For each of `shapes`, whether its heights are above the ground, as a KML says with `relativeToGround`. Those that
    /// it leaves out are not.
    pub(super) above_ground: Vec<bool>,
    pub(super) values: Vec<(String, String)>,
    /// How the file says that it looks.
    pub(super) look: Option<FileLook>,
    /// Where it is in the text, when that is asked for.
    pub(super) spots: Option<Spots>,
}

impl Place {
    /// Keeps a value, without the white space around it. A column that has one already keeps the first.
    pub(super) fn value(&mut self, column: &str, text: &str) {
        let text = text.trim();
        if text.is_empty() || self.values.iter().any(|(name, _)| name == column) {
            return;
        }
        self.values.push((column.to_owned(), text.to_owned()));
    }
}

/// Where a value of a feature is in the text, so that it can be written anew.
#[derive(Debug, Clone)]
pub(super) struct Spot {
    /// The element whose text it is.
    pub(super) element: Range<usize>,
    /// Its text, between its tags: `None` when it has no end tag, as `<name/>`.
    pub(super) content: Option<Range<usize>>,
    /// What goes when the value goes: the element, or the `Data` that it is in.
    pub(super) holder: Range<usize>,
    /// Whether it holds more than white space.
    pub(super) has_text: bool,
}

/// An element: where its tags are, and the elements right in it, each by its local name and where it begins.
#[derive(Debug, Clone, Default)]
pub(super) struct Element {
    pub(super) start: Range<usize>,
    /// `None` when it has no end tag.
    pub(super) end: Option<Range<usize>>,
    pub(super) children: Vec<(String, usize)>,
}

/// Where a feature and its values are in the text.
#[derive(Debug, Clone, Default)]
pub(super) struct Spots {
    pub(super) feature: Element,
    /// The element in it that holds values of any name: KML's `ExtendedData`, GPX's `extensions`.
    pub(super) bag: Option<Element>,
    /// By the name of the column: the first element with text, or else the first one.
    pub(super) values: Vec<(String, Spot)>,
    pub(super) shape: ShapeSpots,
}

/// Where the shapes of a feature are in the text, so that they can be written anew.
#[derive(Debug, Clone, Default)]
pub(super) struct ShapeSpots {
    /// KML: each shape right in the placemark, whole. A `MultiGeometry` is one.
    pub(super) geometry: Vec<Range<usize>>,
    /// KML: the text of the `coordinates` of each run of corners of its shapes, in their order. `None` for one that is not
    /// read from a `coordinates` of its own: a point of several, a track of Google's, a model.
    pub(super) rings: Vec<Option<Range<usize>>>,
    /// GPX: the runs of points. A waypoint or a point of a track is one of itself, a route one, and a track one for each
    /// segment.
    pub(super) runs: Vec<Run>,
}

/// A run of points of GPX, in the element that holds them: a `trkseg`, or else the feature.
#[derive(Debug, Clone)]
pub(super) struct Run {
    pub(super) element: Tags,
    pub(super) points: Vec<PointSpot>,
}

/// Where a point of GPX is in the text, and where it is on the ground, as it was read.
#[derive(Debug, Clone)]
pub(super) struct PointSpot {
    pub(super) element: Tags,
    pub(super) corner: (f64, f64, f64),
    /// The values of its attributes `lat` and `lon`, between their quotes.
    pub(super) lat: Option<Range<usize>>,
    pub(super) lon: Option<Range<usize>>,
    pub(super) ele: Option<Spot>,
}

impl Spots {
    pub(super) fn new(start: Range<usize>) -> Self {
        Spots {
            feature: Element {
                start,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    pub(super) fn value(&mut self, column: &str, spot: Spot) {
        match self.values.iter_mut().find(|(name, _)| name == column) {
            Some((_, known)) if !known.has_text && spot.has_text => *known = spot,
            Some(_) => {}
            None => self.values.push((column.to_owned(), spot)),
        }
    }

    /// An element in the feature begins, `depth` below it.
    pub(super) fn child(&mut self, depth: usize, name: &[u8], start: &Range<usize>, bag: &[u8]) {
        let name = String::from_utf8_lossy(name).into_owned();
        match depth {
            1 => {
                if name.as_bytes() == bag && self.bag.is_none() {
                    self.bag = Some(Element {
                        start: start.clone(),
                        ..Default::default()
                    });
                }
                self.feature.children.push((name, start.start));
            }
            // The caller knows that it is in the bag.
            2 => {
                if let Some(bag) = &mut self.bag {
                    bag.children.push((name, start.start));
                }
            }
            _ => {}
        }
    }
}

/// The tags of an element: its start tag, and its end tag unless it has none, as `<name/>`.
#[derive(Debug, Clone)]
pub(super) struct Tags {
    pub(super) start: Range<usize>,
    pub(super) end: Option<Range<usize>>,
}

impl Tags {
    pub(super) fn whole(&self) -> Range<usize> {
        let end = self.end.as_ref().map_or(self.start.end, |it| it.end);
        self.start.start..end
    }

    /// Where the value of a leaf is.
    pub(super) fn spot(&self, text: &str) -> Spot {
        Spot {
            element: self.whole(),
            content: (self.end.as_ref()).map(|end| self.start.end..end.start),
            holder: self.whole(),
            has_text: !text.trim().is_empty(),
        }
    }
}

/// What a pass over a file finds of a layer.
#[derive(Debug, Default, Clone)]
pub(super) struct Counted {
    pub(super) features: usize,
    /// Whether some of them are points, lines and polygons, in the order of [`ShapeKind`].
    pub(super) kinds: [bool; 3],
}

/// Takes the features of a pass over a file: it counts those of every layer, and keeps those of the one that is wanted.
pub(super) struct Collector {
    wanted: Option<usize>,
    counted: Vec<Counted>,
    building: Option<Building>,
    /// Where the features of the layer that is wanted are, when that is asked for instead of the features.
    spotted: Option<Vec<Spots>>,
}

impl Collector {
    fn new(wanted: Option<usize>) -> Self {
        Collector {
            wanted,
            counted: Vec::new(),
            building: wanted.map(|_| Building::new()),
            spotted: None,
        }
    }

    /// Whether the places of the features in the text are asked for.
    pub(super) fn spots(&self) -> bool {
        self.spotted.is_some()
    }

    /// Whether the features of this layer are kept. Only then do they need to be read whole.
    pub(super) fn wants(&self, layer: usize) -> bool {
        self.wanted == Some(layer)
    }

    /// A feature of a layer, which has these kinds of shapes. Its place is needed only when the layer is wanted.
    pub(super) fn add(
        &mut self,
        layer: usize,
        kinds: [bool; 3],
        place: Option<Place>,
    ) -> Result<()> {
        if self.counted.len() <= layer {
            self.counted.resize(layer + 1, Counted::default());
        }
        let counted = &mut self.counted[layer];
        counted.features += 1;
        for (has, is) in counted.kinds.iter_mut().zip(kinds) {
            *has |= is;
        }
        match (self.wanted == Some(layer), place, &mut self.building) {
            (true, Some(place), _) if self.spotted.is_some() => {
                let spotted = self.spotted.get_or_insert_default();
                spotted.push(place.spots.unwrap_or_default());
                Ok(())
            }
            (true, Some(place), Some(building)) => building.add(place),
            _ => Ok(()),
        }
    }
}

/// What a pass over a file finds.
struct Pass {
    /// Of all layers, empty ones too, in the order of the layers.
    names: Vec<String>,
    counted: Vec<Counted>,
    /// How many links to other files or to addresses it has. None is ever followed.
    links: usize,
    styles: kml::Styles,
    overlays: Vec<Overlay>,
    building: Option<Building>,
}

impl Pass {
    /// The layers that hold features, by their place in `names`.
    fn layers(&self) -> impl Iterator<Item = (usize, &str)> {
        let counted = |index: usize| self.counted.get(index).map_or(0, |it| it.features);
        (self.names.iter().enumerate())
            .filter(move |(index, _)| counted(*index) > 0)
            .map(|(index, name)| (index, name.as_str()))
    }
}

/// The layers of a file, after a pass over it that reads no shapes.
/// Names, each of which is told apart by a number from the same ones before it.
#[derive(Default)]
struct Names {
    taken: HashSet<String>,
    /// The last number given to each name, since counting from the start again takes forever with thousands of one name.
    numbers: HashMap<String, usize>,
}

impl Names {
    fn unique(&mut self, name: String) -> String {
        if self.taken.insert(name.clone()) {
            return name;
        }
        let number = self.numbers.entry(name.clone()).or_insert(1);
        loop {
            *number += 1;
            let unique = format!("{name} ({number})");
            if self.taken.insert(unique.clone()) {
                return unique;
            }
        }
    }
}

pub(super) fn layers(path: &Path, markup: Markup) -> Result<Vec<FileLayer>> {
    Ok(listed(path, markup)?.1)
}

/// What the format of a file is called, its layers, and its pictures, each with its name.
pub(crate) type Listed = (&'static str, Vec<FileLayer>, Vec<(String, Overlay)>);

/// The layers of a file and the pictures that it lays on the ground, each picture with its name: that of the overlay, or
/// else that of its picture, told apart from the layers and from each other by a number.
pub(crate) fn listed(path: &Path, markup: Markup) -> Result<Listed> {
    if let Some(mission) = mission::listed(path, markup)? {
        return Ok(mission);
    }
    let (text, _) = text_of(path, markup)?;
    let pass = pass(
        markup,
        &text,
        path,
        None,
        None,
        &mut |_| std::ops::ControlFlow::Continue(()),
        0,
        1,
    )?;
    if pass.overlays.len() > MOST_LAYERS {
        return Err(Error::new(format!(
            "it has more than {MOST_LAYERS} pictures, which is the most"
        )));
    }
    let mut names = Names::default();
    for (_, name) in pass.layers() {
        names.taken.insert(name.to_owned());
    }
    let mut overlays = Vec::new();
    for overlay in &pass.overlays {
        let picture = (overlay.href.as_deref())
            .and_then(|href| href.rsplit(['/', '\\']).next())
            .and_then(|name| Path::new(name).file_stem()?.to_str())
            .filter(|stem| !stem.trim().is_empty());
        let name = (overlay.name.as_deref())
            .or(picture)
            .unwrap_or("picture")
            .to_owned();
        overlays.push((names.unique(name), overlay.clone()));
    }
    let crs = Crs::from_epsg(4326)?;
    let layers = pass.layers().map(|(index, name)| {
        let counted = &pass.counted[index];
        FileLayer {
            name: name.to_owned(),
            shapes: match counted.kinds {
                [true, false, false] => "points",
                [false, true, false] => "lines",
                [false, false, true] => "polygons",
                _ => "shapes",
            },
            features: Some(counted.features as u64),
            crs: Some(crs.clone()),
        }
    });
    Ok((markup.format(), layers.collect(), overlays))
}

/// Reads a layer by its name, or without a name the only one. A first pass finds the layers, and a second reads the one
/// that is wanted, so that only its features take memory.
pub(super) fn open(
    path: &Path,
    markup: Markup,
    named: Option<&str>,
    on_progress: OnProgress,
) -> Result<Features> {
    report(on_progress, 0, 1)?;
    if let Some(mission) = mission::open(path, markup, named)? {
        report(on_progress, 1, 1)?;
        return Ok(mission);
    }
    let (text, file_size) = text_of(path, markup)?;
    let all = 2 * text.len().max(1);
    let first = pass(markup, &text, path, None, None, on_progress, 0, all)?;
    let (index, name) = wanted(&first, named)?;
    let second = pass(
        markup,
        &text,
        path,
        Some(index),
        Some(&first.styles),
        on_progress,
        text.len(),
        all,
    )?;
    drop(text);
    let building = second
        .building
        .ok_or_else(|| Error::new("it changed while it was read"))?;
    let info = VectorInfo {
        links: first.links,
        ..VectorInfo::of_markup(
            path,
            name,
            markup.format(),
            file_size,
            Crs::from_epsg(4326)?,
        )
    };
    let features = building.finish(info)?;
    report(on_progress, 1, 1)?;
    Ok(features)
}

impl VectorInfo {
    /// Of a layer whose features are still to be counted.
    pub(super) fn of_markup(
        path: &Path,
        layer: String,
        format: &'static str,
        file_size: u64,
        crs: Crs,
    ) -> VectorInfo {
        VectorInfo {
            path: path.to_owned(),
            layer: Some(layer),
            format,
            file_size,
            crs: Some(crs),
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
        }
    }
}

/// The layer of a file that is wanted, by its name, or without a name the only one: its place among those of a pass, and its
/// name.
fn wanted(pass: &Pass, named: Option<&str>) -> Result<(usize, String)> {
    named_layer(&pass.layers().collect::<Vec<_>>(), named)
}

/// The same among these layers, each with its place.
pub(super) fn named_layer(
    layers: &[(usize, &str)],
    named: Option<&str>,
) -> Result<(usize, String)> {
    let names = || listing(layers.iter().map(|(_, name)| *name), layers.len());
    let (index, name) = match named {
        _ if layers.is_empty() => return Err(Error::new(NO_SHAPES)),
        Some(name) => match layers.iter().find(|(_, it)| *it == name) {
            Some(&found) => found,
            None => {
                return Err(Error::new(format!(
                    "it has no layer {}: it has {}",
                    printable(name),
                    names()
                )));
            }
        },
        None if layers.len() > 1 => {
            return Err(Error::new(format!(
                "it has {} layers, of which one has to be named: {}",
                layers.len(),
                names()
            )));
        }
        None => layers[0],
    };
    Ok((index, name.to_owned()))
}

/// Where each feature of a layer is in the text, and its values, in the order of the features.
pub(super) fn spots(
    text: &str,
    path: &Path,
    markup: Markup,
    named: Option<&str>,
) -> Result<Vec<Spots>> {
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let first = pass(markup, text, path, None, None, &mut go_on, 0, 1)?;
    let (index, _) = wanted(&first, named)?;
    let mut collector = Collector::new(Some(index));
    collector.building = None;
    collector.spotted = Some(Vec::new());
    let progress = Progress {
        on_progress: &mut go_on,
        done: 0,
        all: 1,
    };
    match markup {
        Markup::Gpx => {
            gpx::read(text, &mut collector, progress)?;
        }
        Markup::Kml | Markup::Kmz => {
            kml::read(text, "", &mut collector, Some(&first.styles), progress)?;
        }
    }
    Ok(collector.spotted.unwrap_or_default())
}

/// One pass over the text, which reports its progress from `done` on, of `all`. The places of a KML take their looks from
/// the styles that an earlier pass found, `known`.
#[allow(clippy::too_many_arguments)]
fn pass(
    markup: Markup,
    text: &str,
    path: &Path,
    wanted: Option<usize>,
    known: Option<&kml::Styles>,
    on_progress: OnProgress,
    done: usize,
    all: usize,
) -> Result<Pass> {
    let mut collector = Collector::new(wanted);
    let progress = Progress {
        on_progress,
        done,
        all,
    };
    let read = match markup {
        Markup::Gpx => kml::Read {
            names: gpx::read(text, &mut collector, progress)?,
            links: 0,
            styles: kml::Styles::default(),
            overlays: Vec::new(),
        },
        Markup::Kml | Markup::Kmz => {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            kml::read(text, &stem, &mut collector, known, progress)?
        }
    };
    Ok(Pass {
        names: read.names,
        counted: collector.counted,
        links: read.links,
        styles: read.styles,
        overlays: read.overlays,
        building: collector.building,
    })
}

/// Where a pass reports its progress: from `done` on, of `all`.
pub(super) struct Progress<'a> {
    on_progress: OnProgress<'a>,
    done: usize,
    all: usize,
}

// --- The text of a file ---

/// The text of a file, and the size of the file. For a KMZ, the KML in it.
fn text_of(path: &Path, markup: Markup) -> Result<(String, u64)> {
    let (bytes, file_size) = bytes_of(path, markup)?;
    Ok((decoded(bytes)?, file_size))
}

/// The bytes of the text of a file, and the size of the file. For a KMZ, those of the KML in it.
pub(super) fn bytes_of(path: &Path, markup: Markup) -> Result<(Vec<u8>, u64)> {
    let cannot = |error: std::io::Error| Error::new(error.to_string());
    let about = fs::metadata(path).map_err(cannot)?;
    if !about.is_file() {
        return Err(Error::new("not a file"));
    }
    let file_size = about.len();
    let bytes = match markup {
        // Its pictures may make it large, while its KML is small: only what is read of it has a limit.
        Markup::Kmz => zipped(path)?,
        Markup::Kml | Markup::Gpx => {
            if file_size > MOST_BYTES {
                return Err(Error::new(format!(
                    "it is too large: {file_size} bytes, and {MOST_BYTES} is the most"
                )));
            }
            fs::read(path).map_err(cannot)?
        }
    };
    Ok((bytes, file_size))
}

/// What a text is written in, when it is not UTF-8: as the file names it, or "UTF-16".
pub(super) fn not_utf8(bytes: &[u8]) -> Option<String> {
    match bytes {
        [0xEF, 0xBB, 0xBF, ..] => None,
        [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] => Some("UTF-16".to_owned()),
        _ => match declared_encoding(bytes).as_deref() {
            None | Some("utf-8" | "utf8" | "us-ascii" | "ascii") => None,
            Some(_) => {
                let start = &bytes[..bytes.len().min(1024)];
                let original = String::from_utf8_lossy(start);
                let lower = original.to_ascii_lowercase();
                let name = declared_encoding(bytes)?;
                let at = lower.find(&name)?;
                Some(original[at..at + name.len()].to_owned())
            }
        },
    }
}

/// The text of bytes in the encoding that the file says it has. UTF-8 when it says none.
pub(super) fn decoded(bytes: Vec<u8>) -> Result<String> {
    let text = match bytes.as_slice() {
        [0xEF, 0xBB, 0xBF, ..] => utf8(bytes[3..].to_vec())?,
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => match declared_encoding(&bytes).as_deref() {
            None | Some("utf-8" | "utf8" | "us-ascii" | "ascii") => utf8(bytes)?,
            Some(LATIN_1 | "iso8859-1" | "latin1" | "latin-1" | "windows-1252" | "cp1252") => {
                bytes.into_iter().map(windows_1252).collect()
            }
            Some(other) => {
                return Err(Error::new(format!(
                    "it is written in {}, which is not read: UTF-8, UTF-16, ISO-8859-1 and Windows-1252 are",
                    printable(other)
                )));
            }
        },
    };
    Ok(text)
}

const LATIN_1: &str = "iso-8859-1";

fn utf8(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes).map_err(|not| {
        Error::new(format!(
            "it is not UTF-8 text, as it says it is: byte {} is none",
            not.utf8_error().valid_up_to()
        ))
    })
}

/// The encoding that the declaration at the start of a file names, in small letters.
pub(super) fn declared_encoding(bytes: &[u8]) -> Option<String> {
    let start = &bytes[..bytes.len().min(1024)];
    let declaration = start.strip_prefix(b"<?xml")?;
    let end = declaration.windows(2).position(|pair| pair == b"?>")?;
    let declaration = std::str::from_utf8(&declaration[..end]).ok()?;
    let after = &declaration[declaration.find("encoding")? + "encoding".len()..];
    let after = after.trim_start().strip_prefix('=')?.trim_start();
    let quote = after.chars().next().filter(|it| matches!(it, '"' | '\''))?;
    let value = &after[1..];
    Some(value[..value.find(quote)?].trim().to_ascii_lowercase())
}

/// The name by which GDAL reads inside a zip: `/vsizip/{file}`.
pub(crate) fn inside_zip(path: &Path) -> Result<String> {
    let whole = std::path::absolute(path).map_err(|error| Error::new(error.to_string()))?;
    let name =
        (whole.to_str()).ok_or_else(|| Error::new("its name is not text that GDAL reads"))?;
    // GDAL takes the file to end at the brace that closes the first, counting those in between.
    let mut depth = 0_i64;
    for letter in name.chars() {
        depth += match letter {
            '{' => 1,
            '}' => -1,
            _ => 0,
        };
        if depth < 0 {
            break;
        }
    }
    if depth != 0 {
        return Err(Error::new(
            "its name has braces that do not pair, and GDAL cannot read inside a zip of such a name",
        ));
    }
    Ok(format!("/vsizip/{{{name}}}"))
}

/// The KML in a KMZ: `doc.kml`, or else the first file at its top whose name ends in `.kml`.
fn zipped(path: &Path) -> Result<Vec<u8>> {
    let (archive, main) = main_of_zip(path)?;
    read_whole(&format!("{archive}/{main}"), MOST_BYTES)
}

/// The name by which GDAL reads inside a KMZ, and the name of the KML in it.
pub(super) fn main_of_zip(path: &Path) -> Result<(String, String)> {
    engine::start();
    let archive = inside_zip(path)?;
    engine::forget_error();
    let entries = gdal::vsi::read_dir(&archive, false).unwrap_or_default();
    if entries.is_empty() {
        return Err(engine::failure()
            .unwrap_or_else(|| Error::new("it is not a zip that holds a KML, as a KMZ is")));
    }
    let names: Vec<&str> = entries.iter().filter_map(|entry| entry.to_str()).collect();
    let is_kml = |name: &&str| {
        !name.contains(['/', '\\'])
            && Path::new(name)
                .extension()
                .is_some_and(|it| it.eq_ignore_ascii_case("kml"))
    };
    let main = (names
        .iter()
        .find(|name| name.eq_ignore_ascii_case("doc.kml")))
    .or_else(|| names.iter().find(|name| is_kml(name)))
    .ok_or_else(|| Error::new("it holds no KML at its top, as a KMZ does"))?;
    Ok((archive.clone(), (*main).to_owned()))
}

/// Reads a file that GDAL can reach, such as one in a zip, and stops at `most` bytes, whatever the zip says about its size:
/// GDAL unpacks all there is.
pub(crate) fn read_whole(name: &str, most: u64) -> Result<Vec<u8>> {
    let name = CString::new(name).map_err(|_| Error::new("its name holds a zero byte"))?;
    engine::forget_error();
    // SAFETY: the name outlives the call; the file is closed below, and is read only into memory of the size that is given.
    let file = unsafe { gdal_sys::VSIFOpenL(name.as_ptr(), c"rb".as_ptr()) };
    if file.is_null() {
        return Err(engine::failure().unwrap_or_else(|| Error::new("what it holds cannot be read")));
    }
    let mut bytes = Vec::new();
    let mut chunk = vec![0_u8; 1024 * 1024];
    let outcome = loop {
        // SAFETY: the file is open, and the chunk has room for as many bytes as are asked for.
        let read = unsafe { gdal_sys::VSIFReadL(chunk.as_mut_ptr().cast(), 1, chunk.len(), file) };
        if read == 0 {
            break Ok(());
        }
        if (bytes.len() + read) as u64 > most {
            break Err(Error::new(format!(
                "what it holds is too large: more than {most} bytes"
            )));
        }
        bytes.extend_from_slice(&chunk[..read]);
    };
    // SAFETY: opened above, and closed once.
    unsafe { gdal_sys::VSIFCloseL(file) };
    outcome?;
    // A zip that is damaged ends early, and says so only this way.
    match engine::failure() {
        Some(error) => Err(error),
        None => Ok(bytes),
    }
}

// --- Events of XML ---

/// Hears of the elements of a file, one after the other.
pub(super) trait Handler<'a> {
    /// An element begins, with its start tag at `tag` in the text. `path` holds the local names of those it is in, and its
    /// own last.
    fn start(
        &mut self,
        path: &[&'a [u8]],
        element: &BytesStart<'a>,
        tag: &Range<usize>,
    ) -> Result<()>;

    /// An element ends, with its text after the last element in it: all of its text when it has none, which `is_leaf` says.
    fn end(&mut self, path: &[&'a [u8]], text: &str, is_leaf: bool, tags: &Tags) -> Result<()>;
}

/// Goes through the elements of a text whose first element has the local name `root`, which names the kind of file.
pub(super) fn walk<'a>(
    text: &'a str,
    root: &str,
    handler: &mut impl Handler<'a>,
    progress: &mut Progress,
) -> Result<()> {
    let mut reader = Reader::from_str(text);
    let mut path: Vec<&'a [u8]> = Vec::new();
    // Where the text of each open element begins in `gathered`, whether it has elements in it, and its start tag.
    let mut open: Vec<(usize, bool, Range<usize>)> = Vec::new();
    let mut gathered = String::new();
    let mut has_root = false;
    let mut count = 0_usize;
    loop {
        let at = reader.buffer_position();
        let event = reader.read_event().map_err(|error| {
            Error::new(format!(
                "it is not well-formed XML, near byte {at}: {error}"
            ))
        })?;
        count += 1;
        if count.is_multiple_of(ELEMENTS_AT_ONCE) {
            let done = progress.done + reader.buffer_position() as usize;
            report(progress.on_progress, done, progress.all)?;
        }
        let (element, is_empty) = match event {
            Event::Start(element) => (element, false),
            Event::Empty(element) => (element, true),
            Event::End(_) => {
                let Some((start, has_inner, tag)) = open.pop() else {
                    return Err(Error::new("it ends an element that it did not begin"));
                };
                let tags = Tags {
                    start: tag,
                    end: Some(at as usize..reader.buffer_position() as usize),
                };
                handler.end(&path, &gathered[start..], !has_inner, &tags)?;
                gathered.truncate(start);
                path.pop();
                continue;
            }
            Event::Text(content) if !open.is_empty() => {
                gathered.push_str(&content.xml10_content().map_err(not_text)?);
                continue;
            }
            Event::CData(content) if !open.is_empty() => {
                gathered.push_str(&content.xml10_content().map_err(not_text)?);
                continue;
            }
            Event::GeneralRef(reference) => {
                let name = reference.decode().map_err(not_text)?;
                let letter = (reference.resolve_char_ref())
                    .map_err(|_| Error::new(format!("&{}; is no letter", printable(&name))))?;
                match (letter, resolve_predefined_entity(&name)) {
                    _ if open.is_empty() => {}
                    (Some(letter), _) => gathered.push(letter),
                    (None, Some(text)) => gathered.push_str(text),
                    (None, None) => {
                        return Err(Error::new(format!(
                            "it uses the entity &{};, which is not one of those of XML",
                            printable(&name)
                        )));
                    }
                }
                continue;
            }
            Event::DocType(declaration) => {
                // What a DTD declares could grow without end ("billion laughs"), or name a file or an address.
                if declaration.decode().map_err(not_text)?.contains("<!ENTITY") {
                    return Err(Error::new(
                        "it declares entities of its own in its DOCTYPE, which are not read",
                    ));
                }
                continue;
            }
            Event::Eof => {
                return match (has_root, path.is_empty()) {
                    (false, _) => Err(Error::new(format!(
                        "it is not {}: it holds no elements",
                        root.to_uppercase()
                    ))),
                    (true, false) => Err(Error::new("it ends inside an element: it is cut short")),
                    (true, true) => Ok(()),
                };
            }
            _ => continue,
        };
        if path.len() >= MOST_DEPTH {
            return Err(Error::new(format!(
                "its elements are nested more than {MOST_DEPTH} deep"
            )));
        }
        // What the element it is in held before it is not kept: only the text of elements with none in them is read.
        if let Some((start, has_inner, _)) = open.last_mut() {
            gathered.truncate(*start);
            *has_inner = true;
        }
        let local = of_text(text, element.local_name().into_inner())?;
        if path.is_empty() {
            if has_root {
                return Err(Error::new("it has more than one element at its top"));
            }
            if local != root.as_bytes() {
                return Err(Error::new(format!(
                    "it is not {}: it begins with <{}>",
                    root.to_uppercase(),
                    printable(&String::from_utf8_lossy(local))
                )));
            }
            has_root = true;
        }
        path.push(local);
        let tag = at as usize..reader.buffer_position() as usize;
        handler.start(&path, &element, &tag)?;
        match is_empty {
            true => {
                let tags = Tags {
                    start: tag,
                    end: None,
                };
                handler.end(&path, "", true, &tags)?;
                path.pop();
            }
            false => open.push((gathered.len(), false, tag)),
        }
    }
}

fn not_text(error: impl std::fmt::Display) -> Error {
    Error::new(format!("it holds what is not text: {error}"))
}

/// The same bytes as a part of the text, for as long as the text lives. The reader gives them only for as long as the event.
fn of_text<'a>(text: &'a str, part: &[u8]) -> Result<&'a [u8]> {
    let offset = (part.as_ptr() as usize).wrapping_sub(text.as_ptr() as usize);
    match offset.checked_add(part.len()) {
        Some(end) if end <= text.len() => Ok(&text.as_bytes()[offset..end]),
        _ => Err(Error::new("its names cannot be read")),
    }
}

/// The value of an attribute by its local name. `None` when it is not there or cannot be read.
pub(super) fn attribute(element: &BytesStart, name: &[u8]) -> Option<String> {
    let attributes = element.attributes().filter_map(|it| it.ok());
    let found = attributes
        .into_iter()
        .find(|it| it.key.local_name().as_ref() == name)?;
    let value = found.normalized_value(XmlVersion::Implicit1_0).ok()?;
    Some(value.into_owned())
}

/// A number written as XML writes them: with a point, and no other marks.
pub(super) fn numeral(text: &str) -> Option<f64> {
    number(text, DecimalMark::Point)
}

/// The corners of KML's `coordinates`: numbers separated by commas, and the corners from each other by white space. Some
/// writers put white space after a comma, which is read too. `None` when they are not two or three numbers each.
pub(super) fn corners(text: &str) -> Result<Option<Ring>> {
    let mut ring = Ring::new();
    let mut parts: Vec<&str> = Vec::new();
    let mut continues = false;
    let add = |parts: &[&str], ring: &mut Ring| -> Result<bool> {
        if ring.len() * size_of::<(f64, f64, f64)>() > MOST_MEMORY {
            return Err(too_much());
        }
        let numbers: Option<Vec<f64>> = parts.iter().map(|it| numeral(it)).collect();
        match numbers.as_deref() {
            Some(&[x, y]) => ring.push((x, y, f64::NAN)),
            Some(&[x, y, height]) => ring.push((x, y, height)),
            _ => return Ok(false),
        }
        Ok(true)
    };
    for word in text.split_ascii_whitespace() {
        if !parts.is_empty() && !continues && !word.starts_with(',') {
            if !add(&parts, &mut ring)? {
                return Ok(None);
            }
            parts.clear();
        }
        parts.extend(word.split(',').filter(|part| !part.is_empty()));
        continues = word.ends_with(',');
    }
    if !parts.is_empty() && !add(&parts, &mut ring)? {
        return Ok(None);
    }
    Ok(Some(ring))
}

// --- Features from what was read ---

/// The features of the layer that is wanted, while they are read.
pub(super) struct Building {
    reading: Reading,
    /// The columns by their names, in the order they were met.
    columns: HashMap<String, usize>,
    names: Vec<String>,
    /// For each column, the features that have a value in it, and the value.
    values: Vec<Vec<(u32, Arc<str>)>>,
    shared: HashSet<Arc<str>>,
    /// The looks that the file gives, each once, and where each is in `looks`.
    looks: Vec<FileLook>,
    known: HashMap<LookKey, u32>,
    /// For each feature, its look, or [`NO_LOOK`].
    look_of: Vec<u32>,
}

/// What tells looks apart.
type LookKey = (
    Option<[u8; 4]>,
    Option<u32>,
    Option<[u8; 4]>,
    bool,
    bool,
    Option<[u8; 4]>,
);

fn look_key(look: &FileLook) -> LookKey {
    (
        look.line,
        look.width.map(f32::to_bits),
        look.fill,
        look.is_filled,
        look.is_outlined,
        look.icon,
    )
}

impl Building {
    pub(super) fn new() -> Self {
        Building {
            reading: Reading::empty(),
            columns: HashMap::new(),
            names: Vec::new(),
            values: Vec::new(),
            shared: HashSet::new(),
            looks: Vec::new(),
            known: HashMap::new(),
            look_of: Vec::new(),
        }
    }

    pub(super) fn add(&mut self, place: Place) -> Result<()> {
        let reading = &mut self.reading;
        let feature = reading.found.ends.len() as u32;
        let first = reading.found.shapes.len();
        let Place {
            shapes,
            above_ground,
            values,
            look,
            spots: _,
        } = place;
        let look = match look {
            None => NO_LOOK,
            Some(look) => match self.known.get(&look_key(&look)) {
                Some(&index) => index,
                None => {
                    reading.use_memory(2 * size_of::<FileLook>())?;
                    let index = self.looks.len() as u32;
                    self.known.insert(look_key(&look), index);
                    self.looks.push(look);
                    index
                }
            },
        };
        reading.use_memory(size_of::<u32>())?;
        self.look_of.push(look);
        for (shape, (kind, rings)) in shapes.into_iter().enumerate() {
            let above_ground = above_ground.get(shape).copied().unwrap_or(false);
            for (index, ring) in rings.iter().enumerate() {
                let closes = kind == ShapeKind::Polygon;
                let is_added = reading.add_corners(ring, above_ground, closes)?;
                // The holes of nothing are not a shape.
                if kind == ShapeKind::Polygon && index == 0 && !is_added {
                    break;
                }
            }
            reading.end_shape(kind)?;
        }
        reading.count_feature(first)?;
        for (name, text) in values {
            let column = match self.columns.get(&name) {
                Some(&column) => column,
                None => {
                    if self.names.len() >= MOST_COLUMNS {
                        return Err(Error::new(format!(
                            "it has more than {MOST_COLUMNS} columns, and {MOST_COLUMNS} is the most"
                        )));
                    }
                    reading.use_memory(name.len() + size_of::<Vec<(u32, Arc<str>)>>())?;
                    self.columns.insert(name.clone(), self.names.len());
                    self.names.push(name);
                    self.values.push(Vec::new());
                    self.names.len() - 1
                }
            };
            let value = match self.shared.get(text.as_str()) {
                Some(known) => known.clone(),
                None => {
                    let value: Arc<str> = text.into();
                    // With the two counters in front of the letters.
                    reading.use_memory(value.len() + 2 * size_of::<usize>())?;
                    if self.shared.len() < MOST_SHARED {
                        self.shared.insert(value.clone());
                    }
                    value
                }
            };
            reading.use_memory(size_of::<(u32, Arc<str>)>())?;
            self.values[column].push((feature, value));
        }
        Ok(())
    }

    /// The features, with columns that hold numbers where every value in them is one.
    pub(super) fn finish(self, info: VectorInfo) -> Result<Features> {
        let mut reading = self.reading;
        let count = reading.found.ends.len();
        let mut columns = Vec::new();
        let mut entries = Vec::new();
        for (name, values) in self.names.into_iter().zip(self.values) {
            let holds = values.iter().fold(None, |holds, (_, value)| {
                Some(match (holds, kind(value, DecimalMark::Point)) {
                    (None, this) => this,
                    (Some(Holds::Text), _) | (_, Holds::Text) => Holds::Text,
                    (Some(Holds::Whole), Holds::Whole) => Holds::Whole,
                    _ => Holds::Number,
                })
            });
            let holds = holds.unwrap_or(Holds::Text);
            reading.use_memory(count * size_of::<Option<i64>>())?;
            let mut column = Entries::new(holds);
            match &mut column {
                Entries::Text(all) => {
                    all.resize(count, None);
                    for (feature, value) in values {
                        all[feature as usize] = Some(value);
                    }
                }
                Entries::Whole(all) => {
                    all.resize(count, None);
                    for (feature, value) in values {
                        all[feature as usize] = value.trim().parse().ok();
                    }
                }
                Entries::Number(all) => {
                    all.resize(count, None);
                    for (feature, value) in values {
                        all[feature as usize] = numeral(&value);
                    }
                }
            }
            columns.push(Column::new(name, holds));
            entries.push(column);
        }
        let styled = self.look_of.iter().filter(|&&look| look != NO_LOOK).count();
        reading.found.info = VectorInfo {
            columns,
            styled,
            ..info
        };
        reading.found.entries = entries.into_iter().map(Shared::from).collect();
        if styled > 0 {
            reading.found.looks = self.looks;
            reading.found.look_of = self.look_of.into();
        }
        Ok(reading.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zip can say that a file unpacks to a few bytes while it unpacks to gigabytes.
    #[test]
    fn what_a_zip_holds_is_read_up_to_the_limit_whatever_it_says_about_its_size() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("bomb.kmz");
        let spaces = vec![b' '; 3 * 1024 * 1024];
        test_files::write_zip_saying(&path, &[("doc.kml", &spaces, Some(100))]);
        engine::start();
        let name = format!("{}/doc.kml", inside_zip(&path).unwrap());
        assert_eq!(
            read_whole(&name, 4 * 1024 * 1024).unwrap().len(),
            spaces.len()
        );
        let error = read_whole(&name, 2 * 1024 * 1024).unwrap_err().to_string();
        assert_eq!(error, "what it holds is too large: more than 2097152 bytes");
    }
}
