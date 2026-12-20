//! The waypoints, routes and tracks of a GPX file, each kind a layer, and the points of the tracks a layer of their own.

use quick_xml::events::BytesStart;

use super::{Collector, Handler, Place, Progress, Ring, attribute, numeral, walk};
use crate::error::Result;
use crate::features::ShapeKind;

/// The names of the layers, in the order of their numbers below.
const NAMES: [&str; 4] = ["waypoints", "routes", "tracks", "track_points"];
const WAYPOINTS: usize = 0;
const ROUTES: usize = 1;
const TRACKS: usize = 2;
const TRACK_POINTS: usize = 3;

const POINTS: [bool; 3] = [true, false, false];
const LINES: [bool; 3] = [false, true, false];

/// The elements whose values are theirs, and those whose values are nobody's (`metadata`, `link`).
const OWNERS: [&[u8]; 9] = [
    b"gpx",
    b"metadata",
    b"wpt",
    b"rte",
    b"rtept",
    b"trk",
    b"trkseg",
    b"trkpt",
    b"link",
];

/// A point that is being read, with its place and height.
struct Point {
    place: Place,
    corner: (f64, f64, f64),
}

struct Gpx<'c> {
    collector: &'c mut Collector,
    point: Option<Point>,
    route: Option<(Place, Ring)>,
    track: Option<(Place, Vec<Ring>)>,
    segment: Option<Ring>,
    /// How many tracks there were up to now, and segments in the last.
    tracks: usize,
    segments: usize,
}

/// Reads the text of a GPX file, and gives the names of its layers.
pub(super) fn read(
    text: &str,
    collector: &mut Collector,
    mut progress: Progress,
) -> Result<Vec<String>> {
    let mut gpx = Gpx {
        collector,
        point: None,
        route: None,
        track: None,
        segment: None,
        tracks: 0,
        segments: 0,
    };
    walk(text, "gpx", &mut gpx, &mut progress)?;
    Ok(NAMES.map(str::to_owned).to_vec())
}

/// Where a point is, by its attributes `lat` and `lon`: NaN when it does not say.
fn corner(element: &BytesStart) -> (f64, f64, f64) {
    let number = |name: &[u8]| {
        attribute(element, name)
            .and_then(|it| numeral(&it))
            .unwrap_or(f64::NAN)
    };
    (number(b"lon"), number(b"lat"), f64::NAN)
}

impl Gpx<'_> {
    fn wants(&self, layer: usize) -> bool {
        self.collector.wants(layer)
    }
}

impl<'a> Handler<'a> for Gpx<'_> {
    fn start(&mut self, path: &[&'a [u8]], element: &BytesStart<'a>) -> Result<()> {
        match path[path.len() - 1] {
            b"wpt" | b"rtept" => {
                self.point = Some(Point {
                    place: Place::default(),
                    corner: corner(element),
                })
            }
            b"trkpt" => {
                let mut place = Place::default();
                if self.wants(TRACK_POINTS) {
                    place.value("track", &self.tracks.to_string());
                    place.value("segment", &self.segments.to_string());
                }
                self.point = Some(Point {
                    place,
                    corner: corner(element),
                });
            }
            b"rte" => self.route = Some((Place::default(), Ring::new())),
            b"trk" => {
                self.tracks += 1;
                self.segments = 0;
                self.track = Some((Place::default(), Vec::new()));
            }
            b"trkseg" => {
                self.segments += 1;
                self.segment = Some(Ring::new());
            }
            _ => {}
        }
        Ok(())
    }

    fn end(&mut self, path: &[&'a [u8]], text: &str, is_leaf: bool) -> Result<()> {
        let name = path[path.len() - 1];
        match name {
            b"wpt" => {
                if let Some(point) = self.point.take() {
                    let place = self
                        .wants(WAYPOINTS)
                        .then(|| with_shape(point, ShapeKind::Points));
                    self.collector.add(WAYPOINTS, POINTS, place)?;
                }
                return Ok(());
            }
            b"rtept" => {
                if let (Some(point), Some((_, ring))) = (self.point.take(), &mut self.route) {
                    ring.push(point.corner);
                }
                return Ok(());
            }
            b"trkpt" => {
                if let Some(point) = self.point.take() {
                    if let Some(segment) = &mut self.segment {
                        segment.push(point.corner);
                    }
                    let place = self
                        .wants(TRACK_POINTS)
                        .then(|| with_shape(point, ShapeKind::Points));
                    self.collector.add(TRACK_POINTS, POINTS, place)?;
                }
                return Ok(());
            }
            b"trkseg" => {
                if let (Some(segment), Some((_, segments))) = (self.segment.take(), &mut self.track)
                {
                    segments.push(segment);
                }
                return Ok(());
            }
            b"rte" => {
                if let Some((mut place, ring)) = self.route.take() {
                    place.shapes.push((ShapeKind::Line, vec![ring]));
                    let place = self.wants(ROUTES).then_some(place);
                    self.collector.add(ROUTES, LINES, place)?;
                }
                return Ok(());
            }
            b"trk" => {
                if let Some((mut place, segments)) = self.track.take() {
                    for segment in segments {
                        place.shapes.push((ShapeKind::Line, vec![segment]));
                    }
                    let place = self.wants(TRACKS).then_some(place);
                    self.collector.add(TRACKS, LINES, place)?;
                }
                return Ok(());
            }
            _ => {}
        }
        if !is_leaf {
            return Ok(());
        }
        // The value of the nearest element that owns values, also from its `extensions`.
        let owner = path[..path.len() - 1]
            .iter()
            .rev()
            .find(|it| OWNERS.contains(it));
        let column = String::from_utf8_lossy(name);
        match (owner, name) {
            (Some(&(b"wpt" | b"rtept" | b"trkpt")), b"ele") => {
                if let Some(point) = &mut self.point {
                    point.corner.2 = numeral(text.trim()).unwrap_or(f64::NAN);
                }
            }
            (Some(&(b"wpt" | b"trkpt")), _) => {
                if let Some(point) = &mut self.point {
                    point.place.value(&column, text);
                }
            }
            (Some(&b"rte"), _) => {
                if let Some((place, _)) = &mut self.route {
                    place.value(&column, text);
                }
            }
            (Some(&b"trk"), _) => {
                if let Some((place, _)) = &mut self.track {
                    place.value(&column, text);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// The place of a point, with the point as its shape when it has one.
fn with_shape(point: Point, kind: ShapeKind) -> Place {
    let mut place = point.place;
    place.shapes.push((kind, vec![vec![point.corner]]));
    place
}
