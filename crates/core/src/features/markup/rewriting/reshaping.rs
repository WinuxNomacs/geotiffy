//! The shapes of features written into a KML or GPX file: corners moved in the text where they are, features that come
//! written beside those around them.

use std::ops::Range;

use super::{Edit, Element, Kind, Spots, at_end, escaped, indent_before, with_line, written_name};
use crate::error::{Error, Result};
use crate::features::markup::{PointSpot, Run, Tags};
use crate::features::{FeatureCorner, ShapeCorners, ShapeKind, is_a_place};

/// What writing the shapes of a feature changes, and what the writing of its values has to know of it.
#[derive(Debug, Default)]
pub(super) struct Shaped {
    pub(super) edits: Vec<Edit>,
    /// Elements in the feature that go, whole: no value is put before them.
    pub(super) gone: Vec<Range<usize>>,
    /// Parts written anew, whose values are not written apart.
    pub(super) inside: Vec<Range<usize>>,
    /// Elements of the feature's own, by name and text, which go where the schema puts them.
    pub(super) own: Vec<(String, String)>,
    /// Values that went with the shapes they were in, which are written anew as values.
    pub(super) values: Vec<(String, String)>,
    /// Columns whose values the shapes write.
    pub(super) written: Vec<&'static str>,
}

/// What the heights of a shape are measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::features) enum Measured {
    Nothing,
    Sea,
    Ground,
}

impl Measured {
    pub(in crate::features) fn of(shape: &ShapeCorners) -> Measured {
        let corners = || shape.rings.iter().flatten();
        if corners().any(|corner| corner.above_ground.is_finite()) {
            Measured::Ground
        } else if corners().any(|corner| corner.height.is_finite()) {
            Measured::Sea
        } else {
            Measured::Nothing
        }
    }

    /// The `altitudeMode` of KML that keeps such heights.
    pub(in crate::features) fn mode(self) -> Option<&'static str> {
        match self {
            Measured::Nothing => None,
            Measured::Sea => Some("absolute"),
            Measured::Ground => Some("relativeToGround"),
        }
    }
}

/// A number as the text writes it. Rust writes none with an exponent, and as few digits as read back the same.
fn written(value: f64) -> String {
    format!("{value}")
}

/// Whether two numbers are the same, those that are none too.
fn same(one: f64, other: f64) -> bool {
    one == other || (one.is_nan() && other.is_nan())
}

/// The white space that one more level of elements takes, as the text has it.
fn unit(indent: &str) -> &'static str {
    match indent.contains('\t') {
        true => "\t",
        false => "  ",
    }
}

/// An element with others in it, each on a line of its own when the element is on one, at `indent`.
pub(super) fn nested(open: &str, children: &[String], close: &str, indent: Option<&str>) -> String {
    match indent {
        Some(indent) if !children.is_empty() => {
            let unit = unit(indent);
            let inner: String = (children.iter())
                .map(|child| format!("\n{indent}{unit}{child}"))
                .collect();
            format!("{open}{inner}\n{indent}{close}")
        }
        _ => format!("{open}{}{close}", children.concat()),
    }
}

/// The white space of the elements in one at `indent`.
pub(super) fn inner(indent: Option<&str>) -> Option<String> {
    indent.map(|indent| format!("{indent}{}", unit(indent)))
}

// --- KML ---

/// A corner as KML's `coordinates` writes it, with its height when it has one.
fn kml_corner(corner: &FeatureCorner) -> String {
    let height = match corner.above_ground.is_finite() {
        true => corner.above_ground,
        false => corner.height,
    };
    match height.is_finite() {
        true => format!(
            "{},{},{}",
            written(corner.x),
            written(corner.y),
            written(height)
        ),
        false => format!("{},{}", written(corner.x), written(corner.y)),
    }
}

fn kml_corners(ring: &[FeatureCorner]) -> String {
    ring.iter().map(kml_corner).collect::<Vec<_>>().join(" ")
}

/// The shapes of a placemark in KML, in a `MultiGeometry` when they are several. Each says what its heights are measured
/// from; one without heights says `mode`, when it is given.
pub(super) fn kml_geometry(shapes: &[ShapeCorners], mode: Option<&str>) -> String {
    let coordinates =
        |ring: &[FeatureCorner]| format!("<coordinates>{}</coordinates>", kml_corners(ring));
    let mut parts = Vec::new();
    for shape in shapes {
        let mode = Measured::of(shape).mode().or(mode);
        let mode = mode.map_or(String::new(), |mode| {
            format!("<altitudeMode>{}</altitudeMode>", escaped(mode))
        });
        match shape.kind {
            ShapeKind::Points => {
                for corner in shape.rings.iter().flatten() {
                    let point = coordinates(std::slice::from_ref(corner));
                    parts.push(format!("<Point>{mode}{point}</Point>"));
                }
            }
            ShapeKind::Line => {
                for ring in &shape.rings {
                    parts.push(format!(
                        "<LineString>{mode}{}</LineString>",
                        coordinates(ring)
                    ));
                }
            }
            ShapeKind::Polygon => {
                let mut rings = shape.rings.iter();
                let Some(outline) = rings.next() else {
                    continue;
                };
                let holes: String = rings
                    .map(|hole| {
                        format!(
                            "<innerBoundaryIs><LinearRing>{}</LinearRing></innerBoundaryIs>",
                            coordinates(hole)
                        )
                    })
                    .collect();
                let outline = coordinates(outline);
                parts.push(format!(
                    "<Polygon>{mode}<outerBoundaryIs><LinearRing>{outline}</LinearRing></outerBoundaryIs>{holes}</Polygon>"
                ));
            }
        }
    }
    match parts.len() {
        0 | 1 => parts.concat(),
        _ => format!("<MultiGeometry>{}</MultiGeometry>", parts.concat()),
    }
}

/// The edits that give a placemark its shapes `now`, which were `first`. The text of the corners is written anew where the
/// shapes are still of the same kinds and runs; else the shapes are written anew, which loses what KML says of them besides
/// their corners and `altitudeMode` (such as `extrude`). `mode` is the value of the column "altitudeMode".
pub(super) fn kml(
    text: &str,
    spots: &Spots,
    first: &[ShapeCorners],
    now: &[ShapeCorners],
    mode: Option<&str>,
) -> Shaped {
    let mut shaped = Shaped::default();
    let rings = &spots.shape.rings;
    let first_rings: usize = first.iter().map(|shape| shape.rings.len()).sum();
    let is_alike = first.len() == now.len()
        && first.iter().zip(now).all(|(one, other)| {
            let measured = Measured::of(other);
            one.kind == other.kind
                && one.rings.len() == other.rings.len()
                && (measured == Measured::Nothing || measured == Measured::of(one))
        });
    if is_alike && rings.len() == first_rings && rings.iter().all(Option::is_some) {
        let pairs = first
            .iter()
            .zip(now)
            .flat_map(|(one, other)| one.rings.iter().zip(&other.rings));
        for ((old, new), at) in pairs.zip(rings.iter().flatten()) {
            if old != new {
                shaped.edits.push(Edit {
                    at: at.clone(),
                    text: kml_corners(new),
                });
            }
        }
        return shaped;
    }
    let geometry = kml_geometry(now, mode);
    let ranges = &spots.shape.geometry;
    shaped.inside.extend(ranges.iter().cloned());
    let remove = |range: &Range<usize>, shaped: &mut Shaped| {
        shaped.edits.push(Edit {
            at: with_line(text, range),
            text: String::new(),
        });
        shaped.gone.push(range.clone());
    };
    match ranges.split_first() {
        Some((range, others)) => {
            match geometry.is_empty() {
                true => remove(range, &mut shaped),
                false => shaped.edits.push(Edit {
                    at: range.clone(),
                    text: geometry,
                }),
            }
            for range in others {
                remove(range, &mut shaped);
            }
        }
        None if !geometry.is_empty() => shaped.edits.push(at_end(text, &spots.feature, &geometry)),
        None => {}
    }
    if !now.is_empty() {
        shaped.written.push("altitudeMode");
    } else if let Some(mode) = mode {
        // It was in a shape that went: it is kept as a value.
        let is_in_shape = (spots.values.iter())
            .find(|(name, _)| name == "altitudeMode")
            .is_some_and(|(_, spot)| {
                ranges
                    .iter()
                    .any(|range| range.contains(&spot.element.start))
            });
        if is_in_shape {
            shaped
                .values
                .push(("altitudeMode".to_owned(), mode.to_owned()));
        }
    }
    shaped
}

// --- GPX ---

/// A point of GPX: a waypoint or a point of a route or track, by the name of its element.
pub(super) fn gpx_point(
    name: &str,
    corner: &FeatureCorner,
    children: &[String],
    indent: Option<&str>,
) -> String {
    let open = format!(
        "<{name} lat=\"{}\" lon=\"{}\"",
        written(corner.y),
        written(corner.x)
    );
    let mut all = Vec::with_capacity(children.len() + 1);
    if corner.height.is_finite() {
        all.push(format!("<ele>{}</ele>", written(corner.height)));
    }
    all.extend(children.iter().cloned());
    match all.is_empty() {
        true => format!("{open}/>"),
        false => nested(&format!("{open}>"), &all, &format!("</{name}>"), indent),
    }
}

/// A segment of a track, at `indent`.
pub(super) fn gpx_segment(line: &[FeatureCorner], indent: Option<&str>) -> String {
    let points: Vec<String> = line
        .iter()
        .map(|corner| gpx_point("trkpt", corner, &[], None))
        .collect();
    nested("<trkseg>", &points, "</trkseg>", indent)
}

/// The edits that move a point of GPX. The height of a feature of its own goes through `shaped`, as its values do, since
/// they share where they are put.
fn point_edits(
    text: &str,
    point: &PointSpot,
    new: &FeatureCorner,
    is_feature: bool,
    shaped: &mut Shaped,
) {
    let start = &point.element.start;
    let name = written_name(text, start.start);
    for (at, old, value, attribute) in [
        (&point.lat, point.corner.1, new.y, "lat"),
        (&point.lon, point.corner.0, new.x, "lon"),
    ] {
        if same(old, value) {
            continue;
        }
        shaped.edits.push(match at {
            Some(at) => Edit {
                at: at.clone(),
                text: written(value),
            },
            None => {
                let after = start.start + 1 + name.len();
                Edit {
                    at: after..after,
                    text: format!(" {attribute}=\"{}\"", written(value)),
                }
            }
        });
    }
    let height = new.height;
    if same(point.corner.2, height) {
        return;
    }
    match (height.is_finite(), &point.ele) {
        (true, Some(ele)) => shaped.edits.push(match &ele.content {
            Some(content) => Edit {
                at: content.clone(),
                text: written(height),
            },
            None => {
                let ele_name = written_name(text, ele.element.start);
                Edit {
                    at: ele.element.clone(),
                    text: format!("<{ele_name}>{}</{ele_name}>", written(height)),
                }
            }
        }),
        (true, None) if is_feature => shaped.own.push(("ele".to_owned(), written(height))),
        (true, None) => {
            let ele = format!("<ele>{}</ele>", written(height));
            shaped.edits.push(match point.element.end {
                Some(_) => Edit {
                    at: start.end..start.end,
                    text: ele,
                },
                // Such as `<rtept lat="1" lon="2"/>`: it gets an end tag.
                None => Edit {
                    at: start.end - 2..start.end,
                    text: format!(">{ele}</{name}>"),
                },
            });
        }
        (false, Some(ele)) => {
            shaped.edits.push(Edit {
                at: with_line(text, &ele.holder),
                text: String::new(),
            });
            shaped.gone.push(ele.holder.clone());
        }
        (false, None) => {}
    }
}

/// Puts elements after the one at `after`, each on a line of its own when it is on one.
fn after(text: &str, after: &Tags, elements: &[String]) -> Edit {
    let end = after.whole().end;
    let text = match indent_before(text, after.start.start) {
        Some(indent) => elements
            .iter()
            .map(|element| format!("\n{indent}{element}"))
            .collect(),
        None => elements.concat(),
    };
    Edit { at: end..end, text }
}

/// Puts elements before the one at `before`, each on a line of its own when it is on one.
fn before(text: &str, before: &Tags, elements: &[String]) -> Edit {
    let start = before.start.start;
    let text = match indent_before(text, start) {
        Some(indent) => elements
            .iter()
            .map(|element| format!("{element}\n{indent}"))
            .collect(),
        None => elements.concat(),
    };
    Edit {
        at: start..start,
        text,
    }
}

/// The element of tags, for [`at_end`].
fn element_of(tags: &Tags) -> Element {
    Element {
        start: tags.start.clone(),
        end: tags.end.clone(),
        children: Vec::new(),
    }
}

/// The edits that make a run of points those of `line`. Those at its start and end that did not move are left as they are;
/// those between are moved in place, keeping what else they hold, and the others are added or taken out.
fn run_edits(text: &str, run: &Run, line: &[FeatureCorner], name: &str, shaped: &mut Shaped) {
    let points = &run.points;
    let is_same = |point: &PointSpot, corner: &FeatureCorner| {
        same(point.corner.0, corner.x)
            && same(point.corner.1, corner.y)
            && same(point.corner.2, corner.height)
    };
    let (old, new) = (points.len(), line.len());
    let mut start = 0;
    while start < old.min(new) && is_same(&points[start], &line[start]) {
        start += 1;
    }
    let mut end = 0;
    while end < (old - start).min(new - start)
        && is_same(&points[old - 1 - end], &line[new - 1 - end])
    {
        end += 1;
    }
    let moved = (old - start - end).min(new - start - end);
    for at in start..start + moved {
        point_edits(text, &points[at], &line[at], false, shaped);
    }
    let added = &line[start + moved..new - end];
    if !added.is_empty() {
        let added: Vec<String> = added
            .iter()
            .map(|corner| gpx_point(name, corner, &[], None))
            .collect();
        shaped.edits.push(match start + moved {
            0 if old > 0 => before(text, &points[0].element, &added),
            0 => at_end(text, &element_of(&run.element), &added.concat()),
            at => after(text, &points[at - 1].element, &added),
        });
    }
    for point in &points[start + moved..old - end] {
        let whole = point.element.whole();
        shaped.edits.push(Edit {
            at: with_line(text, &whole),
            text: String::new(),
        });
        shaped.gone.push(whole);
    }
}

/// Whether a run of points was read as a line: it has points, and each is a place.
fn is_read(run: &Run) -> bool {
    !run.points.is_empty()
        && (run.points.iter()).all(|point| is_a_place((point.corner.0, point.corner.1)))
}

/// The edits that give a feature of GPX its shapes `now`, which `check` has found that it can hold.
pub(super) fn gpx(
    text: &str,
    kind: Kind,
    layer: Option<&str>,
    spots: &Spots,
    first: &[ShapeCorners],
    now: &[ShapeCorners],
) -> Result<Shaped> {
    let mut shaped = Shaped::default();
    let runs = &spots.shape.runs;
    let changed = || Error::new("it changed while it was read");
    let lines: Vec<&[FeatureCorner]> = now
        .iter()
        .flat_map(|shape| shape.rings.iter().map(Vec::as_slice))
        .collect();
    match (kind, layer) {
        (Kind::Point, _) => {
            let (Some(run), [line]) = (runs.first(), lines.as_slice()) else {
                return Err(changed());
            };
            let (Some(point), [corner]) = (run.points.first(), line) else {
                return Err(changed());
            };
            point_edits(text, point, corner, true, &mut shaped);
        }
        (_, Some("routes")) => {
            let [run] = runs.as_slice() else {
                return Err(changed());
            };
            run_edits(
                text,
                run,
                lines.first().copied().unwrap_or_default(),
                "rtept",
                &mut shaped,
            );
        }
        _ => {
            let read: Vec<&Run> = runs.iter().filter(|run| is_read(run)).collect();
            if read.len() != first.iter().map(|shape| shape.rings.len()).sum::<usize>() {
                return Err(changed());
            }
            for (run, line) in read.iter().zip(&lines) {
                run_edits(text, run, line, "trkpt", &mut shaped);
            }
            for run in read.iter().skip(lines.len()) {
                let whole = run.element.whole();
                shaped.edits.push(Edit {
                    at: with_line(text, &whole),
                    text: String::new(),
                });
                shaped.gone.push(whole);
            }
            let added = &lines[read.len().min(lines.len())..];
            if !added.is_empty() {
                match runs.last() {
                    Some(last) => {
                        let indent = indent_before(text, last.element.start.start);
                        let segments: Vec<String> =
                            added.iter().map(|line| gpx_segment(line, indent)).collect();
                        shaped.edits.push(after(text, &last.element, &segments));
                    }
                    None => {
                        let indent = spots
                            .feature
                            .children
                            .last()
                            .and_then(|(_, at)| indent_before(text, *at));
                        let segments: String =
                            added.iter().map(|line| gpx_segment(line, indent)).collect();
                        shaped.edits.push(at_end(text, &spots.feature, &segments));
                    }
                }
            }
        }
    }
    Ok(shaped)
}
