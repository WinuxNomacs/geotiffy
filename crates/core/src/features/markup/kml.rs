//! The places of a KML file. Each folder that holds places is a layer, and so are the places outside of any folder.

use std::collections::HashSet;

use quick_xml::events::BytesStart;

use super::{Collector, Handler, Place, Progress, Ring, attribute, corners, numeral, walk};
use crate::error::Result;
use crate::features::ShapeKind;

/// What a folder without a name is called.
const UNNAMED: &str = "unnamed folder";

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
    /// Where its heights are measured from. Only `absolute` makes them heights.
    mode: Option<String>,
    /// The outline of a polygon.
    outline: Option<Ring>,
    /// The holes of a polygon, or the runs of others.
    rings: Vec<Ring>,
    /// Whether some of its corners were not numbers, which makes it none.
    is_broken: bool,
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
}

/// Reads the text of a KML. Gives the names of its layers, and how many links it has, which are never followed.
pub(super) fn read(
    text: &str,
    stem: &str,
    collector: &mut Collector,
    mut progress: Progress,
) -> Result<(Vec<String>, usize)> {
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
    };
    walk(text, "kml", &mut kml, &mut progress)?;
    Ok((kml.names(stem), kml.links))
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
        if shaping.is_broken || !reading.is_wanted {
            return;
        }
        let is_absolute = shaping
            .mode
            .as_deref()
            .is_some_and(|mode| mode.trim() == "absolute");
        let level = |mut ring: Ring| {
            if !is_absolute {
                for corner in &mut ring {
                    corner.2 = f64::NAN;
                }
            }
            ring
        };
        let shapes = &mut reading.place.shapes;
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
    }
}

impl<'a> Handler<'a> for Kml<'_> {
    fn start(&mut self, path: &[&'a [u8]], element: &BytesStart<'a>) -> Result<()> {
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
                self.reading = Some(Reading {
                    layer,
                    is_wanted: self.collector.wants(layer),
                    kinds: [false; 3],
                    place: Place::default(),
                    shaping: Vec::new(),
                    data: None,
                });
            }
            b"NetworkLink" => self.links += 1,
            _ => {}
        }
        let Some(reading) = &mut self.reading else {
            return Ok(());
        };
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
            });
        }
        if matches!(name, b"Data" | b"SimpleData") {
            reading.data = attribute(element, b"name");
        }
        Ok(())
    }

    fn end(&mut self, path: &[&'a [u8]], text: &str, _: bool) -> Result<()> {
        let name = path[path.len() - 1];
        let parent: &[u8] = path.len().checked_sub(2).map_or(b"", |at| path[at]);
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
            b"Placemark" => {
                if let Some(reading) = self.reading.take() {
                    let place = reading.is_wanted.then_some(reading.place);
                    self.collector.add(reading.layer, reading.kinds, place)?;
                }
                return Ok(());
            }
            _ => {}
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
        match (name, parent) {
            (b"name" | b"description", b"Placemark") => place.value(
                if name == b"name" {
                    "name"
                } else {
                    "description"
                },
                text,
            ),
            (b"when", b"TimeStamp") => place.value("time", text),
            (b"begin", b"TimeSpan") => place.value("begin", text),
            (b"end", b"TimeSpan") => place.value("end", text),
            (b"value", b"Data") => {
                if let Some(data) = &reading.data {
                    place.value(data, text);
                }
            }
            (b"SimpleData", _) => {
                if let Some(data) = reading.data.take() {
                    place.value(&data, text);
                }
            }
            (b"altitudeMode", _) if is_shape(parent, &path[..path.len() - 1]) => {
                if let Some(shaping) = reading.shaping.last_mut() {
                    shaping.mode = Some(text.trim().to_owned());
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
                let boundary = path.len().checked_sub(3).map(|at| path[at]);
                match boundary {
                    Some(b"outerBoundaryIs") => shaping.outline = Some(ring),
                    _ => shaping.rings.push(ring),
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
                    None => shaping.rings.push(vec![corner]),
                }
            }
            // Where a model of a building or the like stands: a point.
            (b"longitude" | b"latitude" | b"altitude", b"Location") if reading.is_wanted => {
                let Some(shaping) = reading.shaping.last_mut() else {
                    return Ok(());
                };
                if shaping.rings.is_empty() {
                    shaping.rings.push(vec![(f64::NAN, f64::NAN, f64::NAN)]);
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
