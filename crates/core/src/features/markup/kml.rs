//! The places of a KML file. Each folder that holds places is a layer, and so are the places outside of any folder.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use quick_xml::events::BytesStart;

use super::{
    Collector, Handler, Place, Progress, Ring, Spot, Spots, Tags, attribute, corners, numeral, walk,
};
use crate::error::Result;
use crate::features::{FileLook, MOST_LAYERS, ShapeKind};
use crate::placed_features::VectorStyle;

/// What a folder without a name is called.
const UNNAMED: &str = "unnamed folder";

/// The most styles that are kept. A file with more means harm, and the others are left out.
const MOST_STYLES: usize = 100_000;

/// How many style maps are followed from one to the next, so that two that name each other end.
const MOST_HOPS: usize = 8;

/// A style as the file writes it. What it leaves out is `None`.
#[derive(Debug, Clone, Default)]
struct Written {
    line: Option<[u8; 4]>,
    width: Option<f32>,
    fill: Option<[u8; 4]>,
    is_filled: Option<bool>,
    is_outlined: Option<bool>,
    icon: Option<[u8; 4]>,
}

impl Written {
    /// What another one says, over what this one says.
    fn under(mut self, other: &Written) -> Self {
        self.line = other.line.or(self.line);
        self.width = other.width.or(self.width);
        self.fill = other.fill.or(self.fill);
        self.is_filled = other.is_filled.or(self.is_filled);
        self.is_outlined = other.is_outlined.or(self.is_outlined);
        self.icon = other.icon.or(self.icon);
        self
    }

    fn look(&self) -> FileLook {
        let all = FileLook::default();
        FileLook {
            line: self.line,
            width: self.width,
            fill: self.fill,
            is_filled: self.is_filled.unwrap_or(all.is_filled),
            is_outlined: self.is_outlined.unwrap_or(all.is_outlined),
            icon: self.icon,
        }
    }
}

/// What the normal style of a style map is.
#[derive(Debug, Clone)]
enum Normal {
    Named(String),
    Written(Written),
}

/// The shared styles of a file, by their `id`, and its style maps.
#[derive(Debug, Default)]
pub(super) struct Styles {
    styles: HashMap<String, Written>,
    maps: HashMap<String, Normal>,
}

impl Styles {
    /// The style that a `styleUrl` names: only one of this file, as `#id`. Nothing is fetched.
    fn named(&self, url: &str) -> Option<&Written> {
        let mut id = url.trim().strip_prefix('#')?;
        for _ in 0..MOST_HOPS {
            if let Some(style) = self.styles.get(id) {
                return Some(style);
            }
            match self.maps.get(id)? {
                Normal::Written(style) => return Some(style),
                Normal::Named(url) => id = url.trim().strip_prefix('#')?,
            }
        }
        None
    }

    fn is_full(&self) -> bool {
        self.styles.len() + self.maps.len() >= MOST_STYLES
    }
}

/// A picture that the file lays on the ground: a `GroundOverlay`. What it leaves out is `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Overlay {
    pub(crate) name: Option<String>,
    /// Where its picture is, as the file writes it.
    pub(crate) href: Option<String>,
    /// The sides of its `LatLonBox`, in degrees.
    pub(crate) north: Option<f64>,
    pub(crate) south: Option<f64>,
    pub(crate) east: Option<f64>,
    pub(crate) west: Option<f64>,
    /// How far it is turned about its middle, in degrees against the clock.
    pub(crate) rotation: Option<f64>,
    /// Whether it lies on four corners of its own instead (`gx:LatLonQuad`).
    pub(crate) is_quad: bool,
}

/// A style that is being read, and what holds it.
struct Styling {
    id: Option<String>,
    written: Written,
}

/// A `Pair` of a style map that is being read.
#[derive(Default)]
struct Pairing {
    key: Option<String>,
    url: Option<String>,
    written: Option<Written>,
}

/// A colour as KML writes it: `aabbggrr` in hexadecimal digits.
fn colour(text: &str) -> Option<[u8; 4]> {
    let text = text.trim();
    let text = text.strip_prefix('#').unwrap_or(text);
    if text.len() != 8 || !text.bytes().all(|it| it.is_ascii_hexdigit()) {
        return None;
    }
    let [alpha, blue, green, red] = u32::from_str_radix(text, 16).ok()?.to_be_bytes();
    Some([red, green, blue, alpha])
}

fn yes_or_no(text: &str) -> Option<bool> {
    match text.trim() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

/// A `Document` or `Folder`, or the file itself for the places outside of both.
struct Container {
    parent: Option<usize>,
    name: Option<String>,
    is_folder: bool,
    /// Which layer its places are, once one has been met.
    layer: Option<usize>,
}

/// A shape that is being read.
struct Shaping {
    kind: ShapeKind,
    /// Where its heights are measured from. Only `absolute` makes them heights; those `relativeToGround` are kept for the 3D
    /// view.
    mode: Option<String>,
    /// The outline of a polygon.
    outline: Option<Ring>,
    /// The holes of a polygon, or the runs of others.
    rings: Vec<Ring>,
    /// Whether some of its corners were not numbers, which makes it none.
    is_broken: bool,
    /// Where its `altitudeMode` is, when that is asked for.
    mode_spot: Option<Spot>,
    /// Where the text of `coordinates` of its outline is, and of each of `rings`, when that is asked for.
    outline_at: Option<Range<usize>>,
    rings_at: Vec<Option<Range<usize>>>,
}

/// A `Placemark` that is being read.
struct Reading {
    layer: usize,
    is_wanted: bool,
    kinds: [bool; 3],
    place: Place,
    shaping: Vec<Shaping>,
    /// The name of the value of `ExtendedData` that is being read.
    data: Option<String>,
    style_url: Option<String>,
    /// A style of its own, over the one that it names.
    style: Option<Written>,
    /// How deep the `Placemark` is.
    depth: usize,
    /// Where it is in the text, when that is asked for.
    spots: Option<Spots>,
    /// Where the `Data` or `SimpleData` that is being read begins.
    data_at: usize,
}

struct Kml<'c> {
    collector: &'c mut Collector,
    containers: Vec<Container>,
    /// Those that are open, the innermost last.
    open: Vec<usize>,
    /// The container of each layer.
    layers: Vec<usize>,
    reading: Option<Reading>,
    links: usize,
    styles: Styles,
    /// Those of a pass before, which knows those that come later in the file too.
    known: Option<&'c Styles>,
    styling: Option<Styling>,
    /// The `id` of the style map that is being read.
    map: Option<String>,
    pairing: Option<Pairing>,
    overlaying: Option<Overlay>,
    /// One more than the most, so that a file with too many can say so.
    overlays: Vec<Overlay>,
}

/// What a pass over a KML finds besides its features.
pub(super) struct Read {
    pub(super) names: Vec<String>,
    /// How many links it has, which are never followed.
    pub(super) links: usize,
    pub(super) styles: Styles,
    pub(super) overlays: Vec<Overlay>,
}

/// Reads the text of a KML. The looks of places come from the styles of an earlier pass, `known`, since a place can name
/// a style that the file gives only later.
pub(super) fn read(
    text: &str,
    stem: &str,
    collector: &mut Collector,
    known: Option<&Styles>,
    mut progress: Progress,
) -> Result<Read> {
    let mut kml = Kml {
        collector,
        containers: vec![Container {
            parent: None,
            name: None,
            is_folder: false,
            layer: None,
        }],
        open: vec![0],
        layers: Vec::new(),
        reading: None,
        links: 0,
        styles: Styles::default(),
        known,
        styling: None,
        map: None,
        pairing: None,
        overlaying: None,
        overlays: Vec::new(),
    };
    walk(text, "kml", &mut kml, &mut progress)?;
    Ok(Read {
        names: kml.names(stem),
        links: kml.links,
        styles: kml.styles,
        overlays: kml.overlays,
    })
}

/// The elements of KML that are a shape, or hold shapes, right in a placemark.
fn is_geometry(name: &[u8]) -> bool {
    matches!(
        name,
        b"Point"
            | b"LineString"
            | b"LinearRing"
            | b"Polygon"
            | b"MultiGeometry"
            | b"Model"
            | b"Track"
            | b"MultiTrack"
    )
}

/// The elements of KML that are a shape.
fn is_shape(name: &[u8], path: &[&[u8]]) -> bool {
    match name {
        b"Point" | b"LineString" | b"Polygon" | b"Track" | b"Model" => true,
        // The outline or a hole of a polygon is a part of it.
        b"LinearRing" => !matches!(
            path.iter().rev().nth(1),
            Some(&(b"outerBoundaryIs" | b"innerBoundaryIs"))
        ),
        _ => false,
    }
}

impl Kml<'_> {
    /// The layer of the places in a container, which is a new one for the first.
    fn layer_of(&mut self, container: usize) -> usize {
        if let Some(layer) = self.containers[container].layer {
            return layer;
        }
        let layer = self.layers.len();
        self.layers.push(container);
        self.containers[container].layer = Some(layer);
        layer
    }

    /// The name of each layer: those of its folders from the top, or that of its document, or else that of the file. Two
    /// layers of the same name are told apart by a number.
    fn names(&self, stem: &str) -> Vec<String> {
        let mut seen = HashSet::new();
        let names = self.layers.iter().map(|&container| {
            let it = &self.containers[container];
            let name = match it.is_folder {
                true => {
                    let mut folders = Vec::new();
                    let mut at = Some(container);
                    while let Some(index) = at {
                        let folder = &self.containers[index];
                        if folder.is_folder {
                            folders.push(folder.name.as_deref().unwrap_or(UNNAMED));
                        }
                        at = folder.parent;
                    }
                    folders.reverse();
                    folders.join(" - ")
                }
                false => it.name.clone().unwrap_or_else(|| stem.to_owned()),
            };
            let mut unique = name.clone();
            let mut number = 1;
            while !seen.insert(unique.clone()) {
                number += 1;
                unique = format!("{name} ({number})");
            }
            unique
        });
        names.collect()
    }

    /// A shape that ends, which becomes a part of its place.
    fn finish_shape(&mut self, shaping: Shaping) {
        let Some(reading) = &mut self.reading else {
            return;
        };
        if let Some(mode) = &shaping.mode {
            reading.place.value("altitudeMode", mode);
        }
        if let (Some(spots), Some(spot)) = (&mut reading.spots, shaping.mode_spot.clone()) {
            spots.value("altitudeMode", spot);
        }
        if shaping.is_broken || !reading.is_wanted {
            return;
        }
        // Where the text of each run of corners is, in the order the runs are kept below.
        if let Some(spots) = &mut reading.spots {
            let rings = &mut spots.shape.rings;
            let has_corners = |ring: &Ring| !ring.is_empty();
            match shaping.kind {
                ShapeKind::Points => {
                    if shaping.rings.iter().any(has_corners) {
                        let one = match shaping.rings_at.as_slice() {
                            [one] => one.clone(),
                            _ => None,
                        };
                        rings.push(one);
                    }
                }
                ShapeKind::Line => {
                    let runs = shaping.rings.iter().zip(&shaping.rings_at);
                    rings.extend(
                        runs.filter(|(ring, _)| has_corners(ring))
                            .map(|(_, at)| at.clone()),
                    );
                }
                ShapeKind::Polygon => {
                    if shaping.outline.as_ref().is_some_and(has_corners) {
                        rings.push(shaping.outline_at.clone());
                        let holes = shaping.rings.iter().zip(&shaping.rings_at);
                        rings.extend(
                            holes
                                .filter(|(ring, _)| has_corners(ring))
                                .map(|(_, at)| at.clone()),
                        );
                    }
                }
            }
        }
        let mode = shaping.mode.as_deref().map(str::trim);
        let (is_absolute, is_above_ground) =
            (mode == Some("absolute"), mode == Some("relativeToGround"));
        let level = |mut ring: Ring| {
            if !is_absolute && !is_above_ground {
                for corner in &mut ring {
                    corner.2 = f64::NAN;
                }
            }
            ring
        };
        let shapes = &mut reading.place.shapes;
        let before = shapes.len();
        match shaping.kind {
            ShapeKind::Points => {
                let corners: Ring = shaping.rings.into_iter().flatten().collect();
                if !corners.is_empty() {
                    shapes.push((ShapeKind::Points, vec![level(corners)]));
                }
            }
            ShapeKind::Line => {
                for ring in shaping.rings.into_iter().filter(|ring| !ring.is_empty()) {
                    shapes.push((ShapeKind::Line, vec![level(ring)]));
                }
            }
            ShapeKind::Polygon => {
                if let Some(outline) = shaping.outline.filter(|ring| !ring.is_empty()) {
                    let holes = shaping.rings.into_iter().filter(|ring| !ring.is_empty());
                    let rings = std::iter::once(outline).chain(holes).map(level).collect();
                    shapes.push((ShapeKind::Polygon, rings));
                }
            }
        }
        if is_above_ground {
            let (count, above) = (shapes.len(), &mut reading.place.above_ground);
            above.resize(before, false);
            above.resize(count, true);
        }
    }
}

impl<'a> Handler<'a> for Kml<'_> {
    fn start(
        &mut self,
        path: &[&'a [u8]],
        element: &BytesStart<'a>,
        tag: &Range<usize>,
    ) -> Result<()> {
        let name = path[path.len() - 1];
        match name {
            b"Document" | b"Folder" => {
                self.containers.push(Container {
                    parent: self.open.last().copied(),
                    name: None,
                    is_folder: name == b"Folder",
                    layer: None,
                });
                self.open.push(self.containers.len() - 1);
            }
            // One in another is not KML: what is in it belongs to the outer one.
            b"Placemark" if self.reading.is_none() => {
                let container = self.open.last().copied().unwrap_or(0);
                let layer = self.layer_of(container);
                let is_wanted = self.collector.wants(layer);
                self.reading = Some(Reading {
                    layer,
                    is_wanted,
                    kinds: [false; 3],
                    place: Place::default(),
                    shaping: Vec::new(),
                    data: None,
                    style_url: None,
                    style: None,
                    depth: path.len(),
                    spots: (is_wanted && self.collector.spots()).then(|| Spots::new(tag.clone())),
                    data_at: 0,
                });
                return Ok(());
            }
            b"NetworkLink" => self.links += 1,
            b"Style" => {
                self.styling = Some(Styling {
                    id: attribute(element, b"id"),
                    written: Written::default(),
                });
            }
            b"StyleMap" => self.map = attribute(element, b"id"),
            b"Pair" if self.map.is_some() => self.pairing = Some(Pairing::default()),
            b"GroundOverlay" if self.reading.is_none() => {
                self.overlaying = Some(Overlay::default())
            }
            b"LatLonQuad" => {
                if let Some(overlay) = &mut self.overlaying {
                    overlay.is_quad = true;
                }
            }
            _ => {}
        }
        let Some(reading) = &mut self.reading else {
            return Ok(());
        };
        if let Some(spots) = &mut reading.spots {
            let depth = path.len() - reading.depth;
            let is_in_bag = depth != 2 || path[reading.depth] == b"ExtendedData";
            if is_in_bag {
                spots.child(depth, name, tag, b"ExtendedData");
            }
        }
        if is_shape(name, path) {
            let kind = match name {
                b"Point" | b"Model" => ShapeKind::Points,
                b"Polygon" => ShapeKind::Polygon,
                _ => ShapeKind::Line,
            };
            reading.kinds[kind as usize] = true;
            reading.shaping.push(Shaping {
                kind,
                mode: None,
                outline: None,
                rings: Vec::new(),
                is_broken: false,
                mode_spot: None,
                outline_at: None,
                rings_at: Vec::new(),
            });
        }
        if matches!(name, b"Data" | b"SimpleData") {
            reading.data = attribute(element, b"name");
            reading.data_at = tag.start;
        }
        Ok(())
    }

    fn end(&mut self, path: &[&'a [u8]], text: &str, _: bool, tags: &Tags) -> Result<()> {
        let name = path[path.len() - 1];
        let parent: &[u8] = path.len().checked_sub(2).map_or(b"", |at| path[at]);
        if let Some(reading) = &mut self.reading
            && let Some(spots) = &mut reading.spots
            && path.len() == reading.depth + 1
            && is_geometry(name)
        {
            spots.shape.geometry.push(tags.whole());
        }
        match name {
            b"name" if matches!(parent, b"Document" | b"Folder") => {
                let text = text.trim();
                if let Some(&open) = self.open.last()
                    && !text.is_empty()
                {
                    self.containers[open].name = Some(text.to_owned());
                }
            }
            b"Document" | b"Folder" if self.open.len() > 1 => {
                self.open.pop();
            }
            b"Placemark"
                if self
                    .reading
                    .as_ref()
                    .is_some_and(|it| it.depth == path.len()) =>
            {
                if let Some(mut reading) = self.reading.take() {
                    if let Some(spots) = &mut reading.spots {
                        spots.feature.end = tags.end.clone();
                    }
                    joined_points(&mut reading.place);
                    let place = reading.is_wanted.then(|| {
                        let styles = self.known.unwrap_or(&self.styles);
                        let named = reading
                            .style_url
                            .as_deref()
                            .and_then(|url| styles.named(url));
                        let written = match (named, &reading.style) {
                            (None, None) => None,
                            (named, own) => Some(
                                named
                                    .cloned()
                                    .unwrap_or_default()
                                    .under(own.as_ref().unwrap_or(&Written::default())),
                            ),
                        };
                        Place {
                            look: written.map(|it| it.look()),
                            spots: reading.spots,
                            ..reading.place
                        }
                    });
                    self.collector.add(reading.layer, reading.kinds, place)?;
                }
                return Ok(());
            }
            b"Style" => {
                if let Some(Styling { id, written }) = self.styling.take() {
                    if let Some(pairing) = &mut self.pairing {
                        pairing.written = Some(written);
                    } else if let Some(reading) = &mut self.reading {
                        reading.style = Some(written);
                    } else if let Some(id) = id
                        && !self.styles.is_full()
                    {
                        self.styles.styles.insert(id, written);
                    }
                }
                return Ok(());
            }
            b"Pair" => {
                if let (Some(map), Some(pairing)) = (&self.map, self.pairing.take())
                    && pairing.key.as_deref().map(str::trim) == Some("normal")
                    && !self.styles.is_full()
                {
                    let normal = match (pairing.written, pairing.url) {
                        (Some(written), _) => Some(Normal::Written(written)),
                        (None, Some(url)) => Some(Normal::Named(url)),
                        (None, None) => None,
                    };
                    if let Some(normal) = normal {
                        self.styles.maps.insert(map.clone(), normal);
                    }
                }
                return Ok(());
            }
            b"StyleMap" => {
                self.map = None;
                return Ok(());
            }
            b"GroundOverlay" => {
                if let Some(overlay) = self.overlaying.take()
                    && self.overlays.len() <= MOST_LAYERS
                {
                    self.overlays.push(overlay);
                }
                return Ok(());
            }
            _ => {}
        }
        if let Some(overlay) = &mut self.overlaying
            && self.styling.is_none()
        {
            let text = text.trim();
            match (name, parent) {
                (b"name", b"GroundOverlay") if !text.is_empty() => {
                    overlay.name = Some(text.to_owned());
                }
                (b"href", b"Icon") => overlay.href = Some(text.to_owned()),
                (b"north", b"LatLonBox") => overlay.north = numeral(text),
                (b"south", b"LatLonBox") => overlay.south = numeral(text),
                (b"east", b"LatLonBox") => overlay.east = numeral(text),
                (b"west", b"LatLonBox") => overlay.west = numeral(text),
                (b"rotation", b"LatLonBox") => overlay.rotation = numeral(text),
                _ => {}
            }
            return Ok(());
        }
        if let Some(styling) = &mut self.styling {
            let written = &mut styling.written;
            match (name, parent) {
                (b"color", b"LineStyle") => written.line = colour(text),
                (b"width", b"LineStyle") => {
                    written.width = numeral(text)
                        .filter(|width| *width >= 0.0)
                        .map(|width| width.min(f64::from(VectorStyle::WIDEST)) as f32);
                }
                (b"color", b"PolyStyle") => written.fill = colour(text),
                (b"fill", b"PolyStyle") => written.is_filled = yes_or_no(text),
                (b"outline", b"PolyStyle") => written.is_outlined = yes_or_no(text),
                (b"color", b"IconStyle") => written.icon = colour(text),
                _ => {}
            }
            return Ok(());
        }
        if let Some(pairing) = &mut self.pairing {
            match name {
                b"key" => pairing.key = Some(text.to_owned()),
                b"styleUrl" => pairing.url = Some(text.to_owned()),
                _ => {}
            }
            return Ok(());
        }
        if self.reading.is_some() && is_shape(name, path) {
            let shaping = self.reading.as_mut().and_then(|it| it.shaping.pop());
            if let Some(shaping) = shaping {
                self.finish_shape(shaping);
            }
            return Ok(());
        }
        let Some(reading) = &mut self.reading else {
            return Ok(());
        };
        let place = &mut reading.place;
        let is_own = path.len() == reading.depth + 1;
        let column = match (name, parent) {
            (b"name", b"Placemark") if is_own => Some("name"),
            (b"description", b"Placemark") if is_own => Some("description"),
            (b"when", b"TimeStamp") => Some("time"),
            (b"begin", b"TimeSpan") => Some("begin"),
            (b"end", b"TimeSpan") => Some("end"),
            _ => None,
        };
        if let Some(column) = column {
            place.value(column, text);
            if let Some(spots) = &mut reading.spots {
                spots.value(column, tags.spot(text));
            }
            return Ok(());
        }
        if name == b"ExtendedData"
            && is_own
            && let Some(bag) = reading.spots.as_mut().and_then(|it| it.bag.as_mut())
            && bag.start == tags.start
        {
            bag.end = tags.end.clone();
        }
        match (name, parent) {
            (b"styleUrl", b"Placemark") => reading.style_url = Some(text.to_owned()),
            (b"value", b"Data") => {
                if let Some(data) = &reading.data {
                    place.value(data, text);
                    if let Some(spots) = &mut reading.spots {
                        // The rest of the `Data` is known at its end.
                        let spot = Spot {
                            holder: reading.data_at..tags.whole().end,
                            ..tags.spot(text)
                        };
                        spots.value(data, spot);
                    }
                }
            }
            (b"Data", _) => {
                if let (Some(data), Some(spots)) = (&reading.data, &mut reading.spots)
                    && let Some((_, spot)) = spots.values.iter_mut().find(|(name, _)| name == data)
                    && spot.holder.start == reading.data_at
                {
                    spot.holder.end = tags.whole().end;
                }
                reading.data = None;
            }
            (b"SimpleData", _) => {
                if let Some(data) = reading.data.take() {
                    place.value(&data, text);
                    if let Some(spots) = &mut reading.spots {
                        spots.value(&data, tags.spot(text));
                    }
                }
            }
            (b"altitudeMode", _) if is_shape(parent, &path[..path.len() - 1]) => {
                if let Some(shaping) = reading.shaping.last_mut() {
                    shaping.mode = Some(text.trim().to_owned());
                    if reading.spots.is_some() {
                        shaping.mode_spot = Some(tags.spot(text));
                    }
                }
            }
            (b"coordinates", _) if reading.is_wanted => {
                let Some(shaping) = reading.shaping.last_mut() else {
                    return Ok(());
                };
                let Some(ring) = corners(text)? else {
                    shaping.is_broken = true;
                    return Ok(());
                };
                let at = (tags.end.as_ref()).map(|end| tags.start.end..end.start);
                let boundary = path.len().checked_sub(3).map(|at| path[at]);
                match boundary {
                    Some(b"outerBoundaryIs") => {
                        shaping.outline = Some(ring);
                        shaping.outline_at = at;
                    }
                    _ => {
                        shaping.rings.push(ring);
                        shaping.rings_at.push(at);
                    }
                }
            }
            // Google's tracks: one corner in each, its numbers separated by spaces.
            (b"coord", b"Track") if reading.is_wanted => {
                let Some(shaping) = reading.shaping.last_mut() else {
                    return Ok(());
                };
                let numbers: Option<Vec<f64>> =
                    text.split_ascii_whitespace().map(numeral).collect();
                let corner = match numbers.as_deref() {
                    Some(&[x, y]) => (x, y, f64::NAN),
                    Some(&[x, y, height]) => (x, y, height),
                    _ => {
                        shaping.is_broken = true;
                        return Ok(());
                    }
                };
                match shaping.rings.last_mut() {
                    Some(ring) => ring.push(corner),
                    None => {
                        shaping.rings.push(vec![corner]);
                        shaping.rings_at.push(None);
                    }
                }
            }
            // Where a model of a building or the like stands: a point.
            (b"longitude" | b"latitude" | b"altitude", b"Location") if reading.is_wanted => {
                let Some(shaping) = reading.shaping.last_mut() else {
                    return Ok(());
                };
                if shaping.rings.is_empty() {
                    shaping.rings.push(vec![(f64::NAN, f64::NAN, f64::NAN)]);
                    shaping.rings_at.push(None);
                }
                let corner = &mut shaping.rings[0][0];
                let number = numeral(text).unwrap_or(f64::NAN);
                match name {
                    b"longitude" => corner.0 = number,
                    b"latitude" => corner.1 = number,
                    _ => corner.2 = number,
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// The points of a place that has only points are one shape of several, as other files keep them, when their heights are
/// all measured from the same.
fn joined_points(place: &mut Place) {
    let shapes = &place.shapes;
    let above = |shape: usize| place.above_ground.get(shape).copied().unwrap_or(false);
    let is_alike = (0..shapes.len()).all(|shape| above(shape) == above(0));
    if shapes.len() < 2 || !is_alike || shapes.iter().any(|(kind, _)| *kind != ShapeKind::Points) {
        return;
    }
    let is_above = above(0);
    let rings = std::mem::take(&mut place.shapes)
        .into_iter()
        .flat_map(|(_, rings)| rings);
    place.shapes = vec![(ShapeKind::Points, rings.collect())];
    place.above_ground = match is_above {
        true => vec![true],
        false => Vec::new(),
    };
}
