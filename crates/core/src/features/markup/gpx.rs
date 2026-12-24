//! The waypoints, routes and tracks of a GPX file, each kind a layer, and the points of the tracks a layer of their own.

use std::borrow::Cow;
use std::ops::Range;

use quick_xml::events::BytesStart;

use super::{
    Collector, Handler, Place, PointSpot, Progress, Ring, Run, Spots, Tags, attribute, numeral,
    walk,
};
use crate::error::Result;
use crate::features::ShapeKind;

/// The names of the layers, in the order of their numbers below.
const NAMES: [&str; 4] = ["waypoints", "routes", "tracks", "track_points"];
const WAYPOINTS: usize = 0;
const ROUTES: usize = 1;
const TRACKS: usize = 2;
const TRACK_POINTS: usize = 3;

/// The element of a feature of each layer.
const ELEMENTS: [&[u8]; 4] = [b"wpt", b"rte", b"trk", b"trkpt"];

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
    /// Where it is in the text, when that is asked for, and how deep it is.
    spot: Option<(usize, PointSpot)>,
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
    /// When the places in the text are asked for, those of the feature that is being read, and how deep it is.
    spotting: Option<(usize, Spots)>,
    /// And the runs of points of the route or track that is being read, and the segment.
    runs: Vec<Run>,
    run: Option<Run>,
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
        spotting: None,
        runs: Vec::new(),
        run: None,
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

/// Where the value of an attribute is in the text, between its quotes, for an element whose start tag is at `tag`.
fn value_at(element: &BytesStart, tag: &Range<usize>, name: &[u8]) -> Option<Range<usize>> {
    let mut attributes = element.attributes().filter_map(|it| it.ok());
    let found = attributes.find(|it| it.key.local_name().as_ref() == name)?;
    let Cow::Borrowed(value) = found.value else {
        return None;
    };
    // The bytes of the element are those of its start tag after `<`.
    let offset = (value.as_ptr() as usize).checked_sub(element.as_ptr() as usize)?;
    let start = tag.start + 1 + offset;
    (offset + value.len() <= element.len()).then_some(start..start + value.len())
}

impl Gpx<'_> {
    fn wants(&self, layer: usize) -> bool {
        self.collector.wants(layer)
    }

    /// Where the feature that ends is in the text, when that is asked for.
    fn spots(&mut self, path: &[&[u8]], tags: &Tags) -> Option<Spots> {
        match self.spotting.take() {
            Some((depth, mut spots)) if depth == path.len() => {
                spots.feature.end = tags.end.clone();
                Some(spots)
            }
            other => {
                self.spotting = other;
                None
            }
        }
    }
}

impl<'a> Handler<'a> for Gpx<'_> {
    fn start(
        &mut self,
        path: &[&'a [u8]],
        element: &BytesStart<'a>,
        tag: &Range<usize>,
    ) -> Result<()> {
        let name = path[path.len() - 1];
        if let Some((depth, spots)) = &mut self.spotting {
            let below = path.len() - *depth;
            if below != 2 || path[*depth] == b"extensions" {
                spots.child(below, name, tag, b"extensions");
            }
        } else if self.collector.spots()
            && (0..ELEMENTS.len()).any(|layer| self.wants(layer) && ELEMENTS[layer] == name)
        {
            self.spotting = Some((path.len(), Spots::new(tag.clone())));
        }
        let spot = self.collector.spots().then(|| {
            let spot = PointSpot {
                element: Tags {
                    start: tag.clone(),
                    end: None,
                },
                corner: corner(element),
                lat: value_at(element, tag, b"lat"),
                lon: value_at(element, tag, b"lon"),
                ele: None,
            };
            (path.len(), spot)
        });
        match name {
            b"wpt" | b"rtept" => {
                self.point = Some(Point {
                    place: Place::default(),
                    corner: corner(element),
                    spot,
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
                    spot,
                });
            }
            b"rte" => {
                self.route = Some((Place::default(), Ring::new()));
                if self.collector.spots() {
                    let element = Tags {
                        start: tag.clone(),
                        end: None,
                    };
                    self.runs = vec![Run {
                        element,
                        points: Vec::new(),
                    }];
                }
            }
            b"trk" => {
                self.tracks += 1;
                self.segments = 0;
                self.track = Some((Place::default(), Vec::new()));
                self.runs.clear();
            }
            b"trkseg" => {
                self.segments += 1;
                self.segment = Some(Ring::new());
                if self.collector.spots() {
                    let element = Tags {
                        start: tag.clone(),
                        end: None,
                    };
                    self.run = Some(Run {
                        element,
                        points: Vec::new(),
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end(&mut self, path: &[&'a [u8]], text: &str, is_leaf: bool, tags: &Tags) -> Result<()> {
        let name = path[path.len() - 1];
        if name == b"extensions"
            && let Some((depth, spots)) = &mut self.spotting
            && path.len() == *depth + 1
            && let Some(bag) = &mut spots.bag
            && bag.start == tags.start
        {
            bag.end = tags.end.clone();
        }
        let mut spots = self.spots(path, tags);
        // The run of points that a point that ends belongs to, and the point as it is in the text.
        let point_spot = match (name, &mut self.point) {
            (b"wpt" | b"rtept" | b"trkpt", Some(point)) => {
                point.spot.take().map(|(_, mut spot)| {
                    spot.element.end = tags.end.clone();
                    spot.corner = point.corner;
                    spot
                })
            }
            _ => None,
        };
        let own_run = |spot: Option<PointSpot>, spots: &mut Option<Spots>| {
            if let (Some(spot), Some(spots)) = (spot, spots) {
                spots.shape.runs = vec![Run {
                    element: spot.element.clone(),
                    points: vec![spot],
                }];
            }
        };
        match name {
            b"wpt" => {
                own_run(point_spot, &mut spots);
                if let Some(point) = self.point.take() {
                    let place = self.wants(WAYPOINTS).then(|| Place {
                        spots,
                        ..with_shape(point, ShapeKind::Points)
                    });
                    self.collector.add(WAYPOINTS, POINTS, place)?;
                }
                return Ok(());
            }
            b"rtept" => {
                if let (Some(point), Some((_, ring))) = (self.point.take(), &mut self.route) {
                    ring.push(point.corner);
                }
                if let (Some(spot), Some(run)) = (point_spot, self.runs.last_mut()) {
                    run.points.push(spot);
                }
                return Ok(());
            }
            b"trkpt" => {
                if let (Some(spot), Some(run)) = (&point_spot, &mut self.run) {
                    run.points.push(spot.clone());
                }
                own_run(point_spot, &mut spots);
                if let Some(point) = self.point.take() {
                    if let Some(segment) = &mut self.segment {
                        segment.push(point.corner);
                    }
                    let place = self.wants(TRACK_POINTS).then(|| Place {
                        spots,
                        ..with_shape(point, ShapeKind::Points)
                    });
                    self.collector.add(TRACK_POINTS, POINTS, place)?;
                }
                return Ok(());
            }
            b"trkseg" => {
                if let (Some(segment), Some((_, segments))) = (self.segment.take(), &mut self.track)
                {
                    segments.push(segment);
                }
                if let Some(mut run) = self.run.take() {
                    run.element.end = tags.end.clone();
                    self.runs.push(run);
                }
                return Ok(());
            }
            b"rte" => {
                if let Some((mut place, ring)) = self.route.take() {
                    place.shapes.push((ShapeKind::Line, vec![ring]));
                    let mut runs = std::mem::take(&mut self.runs);
                    if let (Some(spots), Some(run)) = (&mut spots, runs.first_mut()) {
                        run.element.end = tags.end.clone();
                        spots.shape.runs = runs;
                    }
                    place.spots = spots;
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
                    let runs = std::mem::take(&mut self.runs);
                    if let Some(spots) = &mut spots {
                        spots.shape.runs = runs;
                    }
                    place.spots = spots;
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
        let owned_at = path[..path.len() - 1]
            .iter()
            .rposition(|it| OWNERS.contains(it));
        let owner = owned_at.map(|at| &path[at]);
        let column = String::from_utf8_lossy(name);
        if let Some((depth, spots)) = &mut self.spotting
            && owned_at == Some(*depth - 1)
            && !(name == b"ele" && matches!(owner, Some(&(b"wpt" | b"trkpt"))))
        {
            spots.value(&column, tags.spot(text));
        }
        match (owner, name) {
            (Some(&(b"wpt" | b"rtept" | b"trkpt")), b"ele") => {
                if let Some(point) = &mut self.point {
                    point.corner.2 = numeral(text.trim()).unwrap_or(f64::NAN);
                    if let Some((depth, spot)) = &mut point.spot
                        && path.len() == *depth + 1
                    {
                        spot.ele = Some(tags.spot(text));
                    }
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
