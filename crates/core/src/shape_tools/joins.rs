//! Joins by where features lie: the values of the features of another layer beside those of the features they meet, or of
//! the nearest of them, and counts of points and lengths of lines in polygons.

use std::collections::HashMap;

use geo::bool_ops::FillRule;
use geo::{
    Area, BooleanOps, BoundingRect, Distance, Euclidean, Geometry, Intersects, Length,
    PreparedGeometry, Rect, Relate,
};

use super::location::Relation;
use super::pairing::{Other, geometry, lines_of, points_of, polygons_of};
use super::{Local, Parts, ShapesMade, each_row, placed, rows_of};
use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::features::{Added, Entry, Features, Holds, PairedFeature};
use crate::job::{OnProgress, report};
use crate::ruler::Ruler;

/// What a feature that meets several of the other's features gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matches {
    /// A feature for each of them, with its values: nothing is lost, and a feature may be repeated.
    Each,
    /// One feature, with the values of the one it overlaps most: by area where both have polygons, else by the length of
    /// lines inside polygons, else the first.
    Most,
    /// One feature, with how many they are, and the sum, the mean, the lowest and the highest of each of their columns of
    /// numbers.
    Summaries,
}

/// How a join by location goes.
#[derive(Debug, Clone, PartialEq)]
pub struct LocationJoin {
    /// A feature of the other is a match when it passes one of these.
    pub tests: Vec<Relation>,
    pub matches: Matches,
    /// Whether a feature without a match is kept, with no values in the other's columns.
    pub keep_unmatched: bool,
}

/// How a join by a column goes.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnJoin {
    /// The column of this layer, and that of the other, that must hold the same.
    pub columns: (usize, usize),
    /// What a feature gets that matches several rows; [`Matches::Most`] takes the first of them.
    pub matches: Matches,
    /// Whether a feature without a match is kept, with no values in the other's columns.
    pub keep_unmatched: bool,
}

/// How a join to the nearest of the other's features goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Nearest {
    /// How many of them, the nearest first, each a feature of its own.
    pub count: usize,
    /// Only those within this distance: in metres for a layer in degrees, else in the units of its coordinate system.
    pub within: Option<f64>,
    /// Whether a feature with none of them near is kept, with no values in the other's columns.
    pub keep_unmatched: bool,
}

/// A number from a column of numbers.
fn number(entry: Option<Entry>) -> Option<f64> {
    match entry {
        Some(Entry::Whole(whole)) => Some(whole as f64),
        Some(Entry::Number(number)) => Some(number),
        _ => None,
    }
}

impl Features {
    /// The features of `among`, or all, with the values of the features of `other` (of `other_among`, or all) that pass one
    /// of the tests against them, as `joining` says. `other` is taken into the coordinate system of this layer first. A
    /// feature left out for having no match is counted.
    pub fn join_by_location(
        &self,
        other: &Features,
        joining: &LocationJoin,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        if joining.tests.is_empty() {
            return Err(Error::new(
                "say how the features must lie against the other's",
            ));
        }
        if joining.tests.contains(&Relation::Apart) {
            return Err(Error::new(
                "a join takes the features that meet: apart from all is no test for it",
            ));
        }
        let rows = rows_of(self, among)?;
        let others = Other::of(self, other, other_among, &mut |done| {
            on_progress(done * 0.3)
        })?;
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        let found = each_row(
            &rows,
            &mut |done| on_progress(0.3 + done * 0.7),
            || Ok(()),
            |(), row| {
                let shape = geometry(Parts::of(&placed(self, row, in_degrees)));
                let Some(bounds) = shape.bounding_rect() else {
                    return Ok(Vec::new());
                };
                let prepared = PreparedGeometry::from(&shape);
                let mut places: Vec<usize> = (others.near(bounds))
                    .filter(|&place| {
                        let matrix = prepared.relate(others.shape(place));
                        joining.tests.iter().any(|test| test.passed(&matrix))
                    })
                    .collect();
                places.sort_unstable();
                if joining.matches == Matches::Most && places.len() > 1 {
                    let mut best = (places[0], overlap(&shape, others.shape(places[0])));
                    for &place in &places[1..] {
                        let overlap = overlap(&shape, others.shape(place));
                        if overlap > best.1 {
                            best = (place, overlap);
                        }
                    }
                    places = vec![best.0];
                }
                Ok(places)
            },
        )?;
        let kept: Vec<(usize, Vec<usize>)> = (rows.iter().copied().zip(found))
            .filter(|(row, places)| {
                (joining.keep_unmatched || !places.is_empty())
                    && !self.shape_corners(*row).is_empty()
            })
            .collect();
        let left_out = rows.len() - kept.len();
        let features = match joining.matches {
            Matches::Each | Matches::Most => {
                let mut made = Vec::new();
                for (row, places) in &kept {
                    let theirs: Vec<Option<usize>> = match places.is_empty() {
                        true => vec![None],
                        false => places.iter().map(|&it| Some(others.row(it))).collect(),
                    };
                    for other in theirs {
                        made.push(PairedFeature {
                            first: Some(*row),
                            other,
                            shapes: self.shape_corners(*row),
                        });
                    }
                }
                self.paired(&others.features, made)?
            }
            Matches::Summaries => {
                let matched: Vec<Vec<usize>> = (kept.iter())
                    .map(|(_, places)| places.iter().map(|&it| others.row(it)).collect())
                    .collect();
                let added = summaries(&others.features, &matched);
                let rows: Vec<usize> = kept.iter().map(|it| it.0).collect();
                self.with_added(&rows, added)?
            }
        };
        Ok(ShapesMade { features, left_out })
    }

    /// The features of `among`, or all, with the values of the rows of `other` (of `other_among`, or all) that hold the same
    /// in the columns that `join` names: `other` may be a table without shapes, and its coordinate system does not count.
    /// An empty value matches nothing. A feature left out for having no match is counted.
    pub fn join_by_column(
        &self,
        other: &Features,
        join: &ColumnJoin,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        let (mine, theirs) = join.columns;
        let column = |layer: &Features, column: usize, which: &str| {
            (layer.info().columns.get(column))
                .map(|it| it.holds)
                .ok_or_else(|| {
                    Error::new(format!(
                        "there is no column {column}: {which} has {}",
                        layer.info().columns.len()
                    ))
                })
        };
        let as_text = (column(self, mine, "the first layer")? == Holds::Text)
            || (column(other, theirs, "the other layer")? == Holds::Text);
        let rows = rows_of(self, among)?;
        let other_rows = rows_of(other, other_among)?;
        report(on_progress, 0, 2)?;
        let mut by_key: HashMap<Key, Vec<usize>> = HashMap::new();
        for &row in &other_rows {
            if let Some(key) = key(other.entry(row, theirs), as_text) {
                by_key.entry(key).or_default().push(row);
            }
        }
        report(on_progress, 1, 2)?;
        let mut kept: Vec<(usize, Vec<usize>)> = Vec::with_capacity(rows.len());
        for &row in &rows {
            let mut found = (key(self.entry(row, mine), as_text))
                .and_then(|key| by_key.get(&key).cloned())
                .unwrap_or_default();
            if join.matches == Matches::Most {
                found.truncate(1);
            }
            if join.keep_unmatched || !found.is_empty() {
                kept.push((row, found));
            }
        }
        let left_out = rows.len() - kept.len();
        let features = match join.matches {
            Matches::Each | Matches::Most => {
                let mut made = Vec::new();
                for (row, found) in &kept {
                    let theirs: Vec<Option<usize>> = match found.is_empty() {
                        true => vec![None],
                        false => found.iter().copied().map(Some).collect(),
                    };
                    for other in theirs {
                        made.push(PairedFeature {
                            first: Some(*row),
                            other,
                            shapes: self.shape_corners(*row),
                        });
                    }
                }
                self.paired_keeping_unshaped(other, made)?
            }
            Matches::Summaries => {
                let matched: Vec<Vec<usize>> = kept.iter().map(|it| it.1.clone()).collect();
                let rows: Vec<usize> = kept.iter().map(|it| it.0).collect();
                self.with_added(&rows, summaries(other, &matched))?
            }
        };
        report(on_progress, 2, 2)?;
        Ok(ShapesMade { features, left_out })
    }

    /// The polygons of `among`, or all, with a column "count" of the points of `other` (of `other_among`, or all) inside
    /// them or on their outlines, and with `weight`, a column of the sum of that column of theirs. A feature without
    /// polygons has neither.
    pub fn count_in(
        &self,
        other: &Features,
        weight: Option<usize>,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        if self.info().polygons == 0 {
            return Err(Error::new("the first layer has no polygons to count in"));
        }
        if other.info().points == 0 {
            return Err(Error::new("the other layer has no points to count"));
        }
        let weight_name = match weight {
            Some(column) => match other.info().columns.get(column) {
                Some(about) if about.holds == Holds::Text => {
                    return Err(Error::new(format!(
                        "the column {} does not hold numbers",
                        about.name
                    )));
                }
                Some(about) => Some(about.name.clone()),
                None => {
                    return Err(Error::new(format!(
                        "there is no column {column}: the other layer has {}",
                        other.info().columns.len()
                    )));
                }
            },
            None => None,
        };
        let rows = rows_of(self, among)?;
        let others = Other::of(self, other, other_among, &mut |done| {
            on_progress(done * 0.3)
        })?;
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        let counted = each_row(
            &rows,
            &mut |done| on_progress(0.3 + done * 0.7),
            || Ok(()),
            |(), row| {
                let polygons = Parts::of(&placed(self, row, in_degrees)).polygons;
                let Some(bounds) = polygons.bounding_rect() else {
                    return Ok((None, None));
                };
                let (mut count, mut sum) = (0, 0.0);
                for place in others.near(bounds) {
                    let Some(points) = points_of(others.shape(place)) else {
                        continue;
                    };
                    let inside = (points.0.iter())
                        .filter(|point| polygons.intersects(*point))
                        .count();
                    count += inside;
                    if let Some(column) = weight
                        && let Some(value) =
                            number(others.features.entry(others.row(place), column))
                    {
                        sum += value * inside as f64;
                    }
                }
                Ok((Some(count as i64), weight.map(|_| sum)))
            },
        )?;
        let mut added = vec![(
            "count".to_owned(),
            Added::Whole(counted.iter().map(|it| it.0).collect()),
        )];
        if let Some(name) = weight_name {
            added.push((
                format!("{name}_sum"),
                Added::Number(counted.iter().map(|it| it.1).collect()),
            ));
        }
        Ok(ShapesMade {
            features: self.with_added(&rows, added)?,
            left_out: 0,
        })
    }

    /// The polygons of `among`, or all, with a column "length" of the lines of `other` (of `other_among`, or all) inside
    /// them, measured as `$length` is (on the ellipsoid in a layer with a coordinate system), and a column "count" of the
    /// features whose lines lie partly inside. A feature without polygons has neither.
    pub fn lengths_in(
        &self,
        other: &Features,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        if self.info().polygons == 0 {
            return Err(Error::new("the first layer has no polygons to measure in"));
        }
        if other.info().lines == 0 {
            return Err(Error::new("the other layer has no lines to measure"));
        }
        let rows = rows_of(self, among)?;
        let others = Other::of(self, other, other_among, &mut |done| {
            on_progress(done * 0.3)
        })?;
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        let measured = each_row(
            &rows,
            &mut |done| on_progress(0.3 + done * 0.7),
            || Ruler::new(self.info().crs.as_ref()),
            |ruler, row| {
                let polygons = Parts::of(&placed(self, row, in_degrees)).polygons;
                let Some(bounds) = polygons.bounding_rect() else {
                    return Ok((None, None));
                };
                let (mut length, mut count) = (0.0, 0);
                for place in others.near(bounds) {
                    let Some(lines) = lines_of(others.shape(place)) else {
                        continue;
                    };
                    let inside = polygons.clip_with_fill_rule(lines, false, FillRule::NonZero);
                    if Euclidean.length(&inside) == 0.0 {
                        continue;
                    }
                    count += 1;
                    for piece in &inside.0 {
                        let places: Vec<(f64, f64)> =
                            piece.0.iter().map(|it| (it.x, it.y)).collect();
                        length += ruler.length(&places).map_or(0.0, |it| it.value);
                    }
                }
                Ok((Some(length), Some(count)))
            },
        )?;
        let added = vec![
            (
                "length".to_owned(),
                Added::Number(measured.iter().map(|it| it.0).collect()),
            ),
            (
                "count".to_owned(),
                Added::Whole(measured.iter().map(|it| it.1).collect()),
            ),
        ];
        Ok(ShapesMade {
            features: self.with_added(&rows, added)?,
            left_out: 0,
        })
    }

    /// The features of `among`, or all, each with the values of the nearest of the features of `other` (of `other_among`, or
    /// all), and a column "distance" to it between the nearest places of the two: in metres for a layer in degrees, worked
    /// out around the feature as buffers are, else in the units of its coordinate system. Several nearest are a feature
    /// each, the nearest first. A feature left out for having none near is counted.
    pub fn nearest(
        &self,
        other: &Features,
        nearest: &Nearest,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        if nearest.count == 0 {
            return Err(Error::new("say how many of the nearest to take: 1 or more"));
        }
        if let Some(within) = nearest.within
            && !(within.is_finite() && within >= 0.0)
        {
            return Err(Error::new("the distance to look within must be 0 or more"));
        }
        let rows = rows_of(self, among)?;
        let others = Other::of(self, other, other_among, &mut |done| {
            on_progress(done * 0.3)
        })?;
        let crs = self.info().crs.as_ref();
        let in_degrees = crs.is_some_and(Crs::is_geographic);
        let everything = others.extent();
        let found = each_row(
            &rows,
            &mut |done| on_progress(0.3 + done * 0.7),
            || Local::of(crs),
            |local, row| {
                let shapes = self.shape_corners(row);
                let (Some(everything), Some(bounds)) =
                    (everything, geometry(Parts::of(&shapes)).bounding_rect())
                else {
                    return Ok(Vec::new());
                };
                let (mine, degree) = match local {
                    Some(local) => {
                        let mut shapes = shapes.clone();
                        let degree = local.in_metres(&mut shapes)?;
                        (geometry(Parts::of(&shapes)), Some(degree))
                    }
                    None => (geometry(Parts::of(&shapes)), None),
                };
                let mut measured: HashMap<usize, f64> = HashMap::new();
                let first_reach = {
                    let across = (everything.width().hypot(everything.height())
                        / (others.len() as f64).sqrt())
                        * if in_degrees { 111_000.0 } else { 1.0 };
                    match across.is_finite() && across > 0.0 {
                        true => across,
                        false => 1.0,
                    }
                };
                let mut reach = nearest.within.unwrap_or(first_reach);
                loop {
                    let (windows, covers_all) = windows(bounds, reach, in_degrees, everything);
                    for window in windows {
                        for place in others.near(window) {
                            if measured.contains_key(&place) {
                                continue;
                            }
                            let distance = match (local.as_mut(), degree) {
                                (Some(local), Some(degree)) => {
                                    let mut theirs =
                                        others.features.shape_corners(others.row(place));
                                    local.in_metres_of(degree, &mut theirs)?;
                                    Euclidean.distance(&mine, &geometry(Parts::of(&theirs)))
                                }
                                _ => Euclidean.distance(&mine, others.shape(place)),
                            };
                            measured.insert(place, distance);
                        }
                    }
                    let mut near: Vec<(usize, f64)> = (measured.iter())
                        .filter(|(_, distance)| **distance <= reach)
                        .map(|(&place, &distance)| (place, distance))
                        .collect();
                    if near.len() >= nearest.count || covers_all || nearest.within.is_some() {
                        near.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
                        near.truncate(nearest.count);
                        return Ok(near);
                    }
                    reach *= 2.0;
                }
            },
        )?;
        let (mut made, mut distances) = (Vec::new(), Vec::new());
        let mut left_out = 0;
        for (&row, near) in rows.iter().zip(found) {
            let shapes = self.shape_corners(row);
            if shapes.is_empty() || (near.is_empty() && !nearest.keep_unmatched) {
                left_out += 1;
                continue;
            }
            if near.is_empty() {
                made.push(PairedFeature {
                    first: Some(row),
                    other: None,
                    shapes,
                });
                distances.push(None);
                continue;
            }
            for (place, distance) in near {
                made.push(PairedFeature {
                    first: Some(row),
                    other: Some(others.row(place)),
                    shapes: shapes.clone(),
                });
                distances.push(Some(distance));
            }
        }
        let paired = self.paired(&others.features, made)?;
        if paired.len() != distances.len() {
            return Err(Error::new("a feature could not be kept as it was"));
        }
        let all: Vec<usize> = (0..paired.len()).collect();
        Ok(ShapesMade {
            features: paired.with_added(
                &all,
                vec![("distance".to_owned(), Added::Number(distances))],
            )?,
            left_out,
        })
    }
}

/// A column "count" of how many rows of `other` each feature matched, and for each column of numbers of `other`, the sum,
/// the mean, the lowest and the highest of the matches, none without a match.
fn summaries(other: &Features, matched: &[Vec<usize>]) -> Vec<(String, Added)> {
    let mut added = vec![(
        "count".to_owned(),
        Added::Whole(matched.iter().map(|it| Some(it.len() as i64)).collect()),
    )];
    for (column, about) in other.info().columns.iter().enumerate() {
        if about.holds == Holds::Text {
            continue;
        }
        let values: Vec<Vec<f64>> = (matched.iter())
            .map(|rows| {
                (rows.iter())
                    .filter_map(|&row| number(other.entry(row, column)))
                    .collect()
            })
            .collect();
        let summary = |summary: &dyn Fn(&[f64]) -> f64| {
            Added::Number(
                (values.iter())
                    .map(|it| (!it.is_empty()).then(|| summary(it)))
                    .collect(),
            )
        };
        let sum = |it: &[f64]| it.iter().sum::<f64>();
        added.push((format!("{}_sum", about.name), summary(&sum)));
        added.push((
            format!("{}_mean", about.name),
            summary(&|it| sum(it) / it.len() as f64),
        ));
        added.push((
            format!("{}_min", about.name),
            summary(&|it| it.iter().copied().fold(f64::INFINITY, f64::min)),
        ));
        added.push((
            format!("{}_max", about.name),
            summary(&|it| it.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        ));
    }
    added
}

/// What a column holds, as a join by a column compares it: numbers by their value, whole or not, and texts as they are.
/// Against a column of texts, a number is the text the table shows for it, a whole one with all its digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Whole(i64),
    /// One with a fraction, or too large for a whole one.
    Number(u64),
    Text(String),
}

fn key(entry: Option<Entry>, as_text: bool) -> Option<Key> {
    let number = match entry? {
        Entry::Text("") => return None,
        Entry::Text(text) => return Some(Key::Text(text.to_owned())),
        Entry::Whole(whole) => Ok(whole),
        // Each number below 2^63 without a fraction is a whole one, 0 and -0 the same.
        Entry::Number(number) if number.fract() == 0.0 && number.abs() < 2f64.powi(63) => {
            Ok(number as i64)
        }
        Entry::Number(number) => Err(number),
    };
    let number = match number {
        Ok(whole) if as_text => return Some(Key::Text(whole.to_string())),
        Ok(whole) => return Some(Key::Whole(whole)),
        Err(number) => number,
    };
    match as_text {
        true => Some(Key::Text(crate::identify::number_text(number))),
        false => Some(Key::Number(number.to_bits())),
    }
}

/// How much two features overlap: by area where both have polygons, else by the length of the lines of one inside the
/// polygons of the other, else not at all.
fn overlap(first: &Geometry, other: &Geometry) -> f64 {
    if let (Some(first), Some(other)) = (polygons_of(first), polygons_of(other)) {
        return first
            .intersection_with_fill_rule(other, FillRule::NonZero)
            .unsigned_area();
    }
    if let (Some(lines), Some(polygons)) = (lines_of(first), polygons_of(other)) {
        return Euclidean.length(&polygons.clip_with_fill_rule(lines, false, FillRule::NonZero));
    }
    if let (Some(polygons), Some(lines)) = (polygons_of(first), lines_of(other)) {
        return Euclidean.length(&polygons.clip_with_fill_rule(lines, false, FillRule::NonZero));
    }
    0.0
}

/// Where to look for features within `reach` of these bounds, and whether that takes in all of `everything`. In degrees,
/// `reach` is in metres, and the windows are wider than it: a degree of latitude is at least 110.5 km, and one of longitude
/// at least 111 km by the cosine of the latitude. Across the 180th meridian, a window goes on on the other side.
fn windows(bounds: Rect, reach: f64, in_degrees: bool, everything: Rect) -> (Vec<Rect>, bool) {
    let rect = |west: f64, south: f64, east: f64, north: f64| {
        Rect::new(
            geo::Coord { x: west, y: south },
            geo::Coord { x: east, y: north },
        )
    };
    let covers = |window: &Rect| {
        window.min().x <= everything.min().x
            && window.min().y <= everything.min().y
            && window.max().x >= everything.max().x
            && window.max().y >= everything.max().y
    };
    if !in_degrees {
        let window = rect(
            bounds.min().x - reach,
            bounds.min().y - reach,
            bounds.max().x + reach,
            bounds.max().y + reach,
        );
        let covers_all = covers(&window);
        return (vec![window], covers_all);
    }
    let across_latitude = reach / 110_000.0;
    let (south, north) = (
        bounds.min().y - across_latitude,
        bounds.max().y + across_latitude,
    );
    let farthest = south.abs().max(north.abs());
    let cosine = farthest.min(90.0).to_radians().cos();
    let across_longitude = match cosine > 1e-3 {
        true => reach / (111_000.0 * cosine),
        false => f64::INFINITY,
    };
    if across_longitude >= 180.0 {
        let window = rect(
            everything.min().x.min(-180.0),
            south,
            everything.max().x.max(180.0),
            north,
        );
        let covers_all = covers(&window);
        return (vec![window], covers_all);
    }
    let (west, east) = (
        bounds.min().x - across_longitude,
        bounds.max().x + across_longitude,
    );
    let mut windows = vec![rect(west, south, east, north)];
    if west < -180.0 {
        windows.push(rect(west + 360.0, south, 180.0, north));
    }
    if east > 180.0 {
        windows.push(rect(-180.0, south, east - 360.0, north));
    }
    let covers_all = windows.iter().any(covers);
    (windows, covers_all)
}
