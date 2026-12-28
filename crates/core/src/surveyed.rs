//! The values of a raster at points, and a surface checked against points whose heights were surveyed.

use std::sync::Arc;

use crate::crs::{Crs, convert_points};
use crate::error::{Error, Result};
use crate::features::{Entry, Features, Holds, ShapeKind};
use crate::heights::{HeightChange, HeightsFrom, ModelFolder, geoid_height};
use crate::identify::shortest;
use crate::job::{OnProgress, report};
use crate::numbers::Numbers;
use crate::placed::PlacedRaster;
use crate::profile::{ProfileValues, read_pixels, together};
use crate::ramps::Ramp;
use crate::raster::Raster;
use crate::relief::metres_of;
use crate::ruler::compass;
use crate::table::{Cell, Table};

/// The most points that are checked at once.
pub const MOST_SURVEYED: usize = 10_000_000;

/// How many points are read between two reports of progress.
const BETWEEN_REPORTS: usize = 4096;

/// Columns that name a point, as surveyors' tables call them, in the order they are looked for.
const NAME_COLUMNS: [&str; 9] = [
    "name", "id", "point", "label", "pt", "station", "number", "no", "nr",
];

/// How many times the spread of the differences their mean must be, to be called a shift of the whole surface.
const SHIFT: f64 = 3.0;
/// How close, in metres, a shift must come to the height of the geoid to be taken for it.
const GEOID_CLOSE: f64 = 2.0;
/// The geoid must lie at least this far from the ellipsoid, in metres, for a shift by it to be told from others.
const GEOID_LEAST: f64 = 3.0;
/// How close the ratio of the heights must come to that of feet and metres, as a part of it.
const FEET_CLOSE: f64 = 0.02;
/// Heights closer to 0 than this, in their unit, say little about the ratio of two units.
const FEET_LEAST: f64 = 1.0;
/// How far from the middle of Vik the colours of differences go, of 127.5: its ends are too dark to see on a map.
const SPAN: f64 = 100.0;
const FOOT: f64 = 0.3048;
/// The fewest points for a ratio or a shift, and for a tilt.
const FEWEST: usize = 3;
const FEWEST_FOR_TILT: usize = 6;

/// A pixel, by its column and row, and how much it counts. `None` for none.
type Weighed = (Option<(usize, usize)>, f64);

/// Points with the heights that were surveyed there, on a map.
#[derive(Debug, Clone, PartialEq)]
pub struct SurveyedPoints {
    pub points: Vec<SurveyedPoint>,
    /// The coordinate system of the map, `None` when it has none.
    pub map: Option<Crs>,
    /// What the heights counted from in the file and what they count from now, once they were converted.
    pub converted: Option<(HeightsFrom, HeightsFrom)>,
}

/// A point that was surveyed, and the surface there once it has been checked.
#[derive(Debug, Clone, PartialEq)]
pub struct SurveyedPoint {
    /// The feature it is a part of, counted from 0 in the order of the file.
    pub feature: usize,
    /// From a column such as "name" or "id", when the file has one.
    pub name: Option<Arc<str>>,
    /// On the map.
    pub place: (f64, f64),
    /// As it was surveyed. `None` when the file gives it none.
    pub height: Option<f64>,
    /// That of the surface there. `None` beside it, on no data, and before the check.
    pub surface: Option<f64>,
}

/// The colour of a difference: blue below 0, red above, and the darkest from `strongest` on.
pub fn difference_colour(difference: f64, strongest: f64) -> [u8; 3] {
    let share = (difference / strongest).clamp(-1.0, 1.0);
    Ramp::Vik.colours()[(127.5 + share * SPAN).round() as usize]
}

impl SurveyedPoint {
    /// How far the surface lies above the point, below it when less than 0.
    pub fn difference(&self) -> Option<f64> {
        Some(self.surface? - self.height?)
    }
}

/// A surface checked against points.
#[derive(Debug, Clone, PartialEq)]
pub struct SurveyCheck {
    pub points: Vec<SurveyedPoint>,
    /// What the surface's heights are measured in, when the file says it.
    pub unit: Option<String>,
    /// The points beside the surface, those on a pixel without data, and those without a height of their own.
    pub outside: usize,
    pub on_no_data: usize,
    pub without_height: usize,
    /// `None` when no point could be compared.
    pub summary: Option<Summary>,
    pub hints: Vec<Hint>,
    /// As [`SurveyedPoints::converted`].
    pub converted: Option<(HeightsFrom, HeightsFrom)>,
}

impl SurveyCheck {
    /// The points by their place in `points`, from the largest difference down. Those without one come last.
    pub fn furthest_first(&self) -> Vec<usize> {
        let size = |index: usize| self.points[index].difference().map(f64::abs);
        let mut order: Vec<usize> = (0..self.points.len()).collect();
        order.sort_by(|&one, &other| match (size(one), size(other)) {
            (Some(one), Some(other)) => other.total_cmp(&one),
            (one, other) => other.is_some().cmp(&one.is_some()),
        });
        order
    }

    /// The difference that the strongest colours stand for: three times one that two in three are within, which is about three
    /// standard deviations for errors that are spread normally, so that a few far off stand out and do not make all others
    /// look alike.
    pub fn strongest(&self) -> f64 {
        let differences = self.points.iter().filter_map(SurveyedPoint::difference);
        let mut sizes: Vec<f64> = differences.map(f64::abs).collect();
        sizes.sort_by(f64::total_cmp);
        let within = match sizes.len() {
            0 => return 1.0,
            count => sizes[(count - 1) * 68 / 100],
        };
        (3.0 * within).max(f64::EPSILON)
    }

    /// A row for each point: its name, its place on the map, its height, that of the surface, and the difference, which
    /// is empty where there is none. Without heights only the surface's, as `value`.
    pub fn table(&self) -> Table {
        let has_heights = self.without_height < self.points.len();
        let titles: &[&str] = match has_heights {
            true => &["name", "x", "y", "height", "surface", "difference"],
            false => &["name", "x", "y", "value"],
        };
        let rows = self.points.iter().map(|point| {
            let name = point
                .name
                .as_deref()
                .map_or(Cell::Nothing, |name| Cell::Text(name.into()));
            let mut row = vec![
                name,
                Cell::Number(point.place.0),
                Cell::Number(point.place.1),
            ];
            if has_heights {
                row.push(point.height.into());
            }
            row.push(point.surface.into());
            if has_heights {
                row.push(point.difference().into());
            }
            row
        });
        Table::new(
            titles.iter().map(|title| title.to_string()).collect(),
            rows.collect(),
        )
    }
}

/// What the differences of the points that could be compared amount to, in the unit of the surface. A difference is the
/// surface less the point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub count: usize,
    /// The mean, which is the offset of the surface from the points.
    pub mean: f64,
    /// The standard deviation, from the mean.
    pub spread: f64,
    /// The root mean square, from 0.
    pub rmse: f64,
    pub mean_absolute: f64,
    /// The point furthest from the surface, the first of several as far, counted from 0 in the points.
    pub largest: usize,
}

/// What may explain the differences, each with its numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hint {
    /// The surface lies above the points by about this everywhere, below them when it is less than 0.
    Shift { offset: f64 },
    /// It does so by about the height of the geoid there, which is in the unit of the surface: one has heights above the
    /// ellipsoid, the other above the sea.
    Geoid { offset: f64, geoid: f64 },
    /// The heights of one are about 0.3048 times those of the other.
    Feet {
        is_surface_in_feet: bool,
        ratio: f64,
    },
    /// Most points lie beside the surface.
    Outside { outside: usize, of: usize },
    /// The differences grow by `change` across the points, towards `bearing` degrees from north, clockwise.
    Tilt { change: f64, bearing: f64 },
}

impl Hint {
    /// The same with its heights in another unit, of which there are so many in the unit of the surface.
    #[must_use]
    pub fn times(self, factor: f64) -> Hint {
        match self {
            Hint::Shift { offset } => Hint::Shift {
                offset: offset * factor,
            },
            Hint::Geoid { offset, geoid } => Hint::Geoid {
                offset: offset * factor,
                geoid: geoid * factor,
            },
            Hint::Tilt { change, bearing } => Hint::Tilt {
                change: change * factor,
                bearing,
            },
            Hint::Feet { .. } | Hint::Outside { .. } => self,
        }
    }

    /// In plain words, with the unit of the surface.
    pub fn text(&self, unit: Option<&str>) -> String {
        let length = |value: f64| {
            let value = (value * 1000.0).round() / 1000.0;
            match unit.filter(|unit| !unit.is_empty()) {
                Some(unit) => format!("{value} {unit}"),
                None => value.to_string(),
            }
        };
        let side = |value: f64| if value >= 0.0 { "above" } else { "below" };
        match *self {
            Hint::Shift { offset } => format!(
                "The surface lies {} {} the points nearly everywhere: they may be measured from another base, such as another \
                 height system or another known point.",
                length(offset.abs()),
                side(offset)
            ),
            Hint::Geoid { offset, geoid } => format!(
                "The surface lies {} {} the points, and the geoid lies {} {} the ellipsoid here (EGM2008): {}",
                length(offset.abs()),
                side(offset),
                length(geoid.abs()),
                side(geoid),
                match offset * geoid >= 0.0 {
                    true =>
                        "the surface likely has heights above the ellipsoid, and the points above the sea.",
                    false =>
                        "the points likely have heights above the ellipsoid, and the surface above the sea.",
                }
            ),
            Hint::Feet {
                is_surface_in_feet,
                ratio,
            } => format!(
                "The heights of the surface are about {} times those of the points: {} likely in feet, and {} in metres.",
                (ratio * 1000.0).round() / 1000.0,
                if is_surface_in_feet {
                    "the surface is"
                } else {
                    "the points are"
                },
                if is_surface_in_feet {
                    "the points"
                } else {
                    "the surface"
                },
            ),
            Hint::Outside { outside, of } => format!(
                "{outside} of {of} points lie beside the surface: they may be in another coordinate system than the one they \
                 were read in."
            ),
            Hint::Tilt { change, bearing } => format!(
                "The differences grow by {} across the points, towards the {}: the surface may be tilted.",
                length(change),
                compass(bearing)
            ),
        }
    }
}

impl SurveyedPoints {
    /// The points of a file on a map. `crs` is that of the points when the file does not say, as for a table of text, and
    /// without either they lie on the map as they are. Every corner of a feature of points is a point; lines and polygons
    /// are left out.
    pub fn of(features: &Features, crs: Option<&Crs>, map: Option<&Crs>) -> Result<SurveyedPoints> {
        let names = name_column(features);
        let mut points = Vec::new();
        for feature in 0..features.len() {
            let name = names.and_then(|column| features.entry(feature, column).map(entry_text));
            let shapes = features.shapes(feature);
            for shape in shapes.filter(|shape| shape.kind == ShapeKind::Points) {
                for (corners, heights) in shape.rings() {
                    for (index, &place) in corners.iter().enumerate() {
                        if points.len() == MOST_SURVEYED {
                            return Err(Error::new(format!(
                                "it has more than {MOST_SURVEYED} points, which are too many to check at once"
                            )));
                        }
                        let height = heights.get(index).copied().filter(|it| it.is_finite());
                        points.push(SurveyedPoint {
                            feature,
                            name: name.clone(),
                            place,
                            height,
                            surface: None,
                        });
                    }
                }
            }
        }
        if points.is_empty() {
            return Err(Error::new("it has no points"));
        }
        let own = features.info().crs.as_ref().or(crs);
        SurveyedPoints::on_map(points, own, map)
    }

    /// Points given by their easting and northing, or longitude and latitude, each with its height or none, in `crs`, or
    /// without it on the map as they are. They have no names, and each is a feature of its own.
    pub fn of_places(
        places: &[(f64, f64, Option<f64>)],
        crs: Option<&Crs>,
        map: Option<&Crs>,
    ) -> Result<SurveyedPoints> {
        if places.len() > MOST_SURVEYED {
            return Err(Error::new(format!(
                "there are more than {MOST_SURVEYED} points, which are too many to check at once"
            )));
        }
        let points = (places.iter().enumerate())
            .map(|(feature, &(x, y, height))| SurveyedPoint {
                feature,
                name: None,
                place: (x, y),
                height: height.filter(|height| height.is_finite()),
                surface: None,
            })
            .collect();
        SurveyedPoints::on_map(points, crs, map)
    }

    /// The same points with their heights, in units of `metres` metres, counted from something else, so that they can be checked
    /// against a surface that counts from there. A point where the model has nothing has no height.
    pub fn recounted(
        &self,
        (from, to): (HeightsFrom, HeightsFrom),
        metres: f64,
        models: &ModelFolder,
    ) -> Result<SurveyedPoints> {
        let map = (self.map.as_ref()).ok_or_else(|| {
            Error::new("the map has no coordinate system, so nobody can tell where the points are")
        })?;
        let places: Vec<_> = self.points.iter().map(|point| point.place).collect();
        let changes = HeightChange::new(map, from, to, models)?.at(&places)?;
        let mut new = self.clone();
        for (point, change) in new.points.iter_mut().zip(changes) {
            let height = point.height.map(|height| height + change / metres);
            point.height = height.filter(|it| it.is_finite());
        }
        new.converted = Some((from, to));
        Ok(new)
    }

    fn on_map(
        mut points: Vec<SurveyedPoint>,
        own: Option<&Crs>,
        map: Option<&Crs>,
    ) -> Result<SurveyedPoints> {
        if let (Some(own), Some(map)) = (own, map) {
            let places: Vec<_> = points.iter().map(|point| point.place).collect();
            let converted = convert_points(own, map, &places)?;
            for (point, place) in points.iter_mut().zip(converted) {
                point.place = place.unwrap_or((f64::NAN, f64::NAN));
            }
        }
        Ok(SurveyedPoints {
            points,
            map: map.cloned(),
            converted: None,
        })
    }
}

/// What stands in a column, as the name of something.
pub(crate) fn entry_text(entry: Entry<'_>) -> Arc<str> {
    match entry {
        Entry::Text(text) => Arc::from(text),
        Entry::Whole(number) => Arc::from(number.to_string()),
        Entry::Number(number) => Arc::from(number.to_string()),
    }
}

/// The column that names each point: one called so, or else the first that holds text.
fn name_column(features: &Features) -> Option<usize> {
    let columns = &features.info().columns;
    let first_text = || {
        columns
            .iter()
            .position(|column| column.holds == Holds::Text)
    };
    column_called_name(features).or_else(first_text)
}

/// The column that is called so, or something alike.
pub(crate) fn column_called_name(features: &Features) -> Option<usize> {
    let columns = &features.info().columns;
    NAME_COLUMNS.into_iter().find_map(|name| {
        (columns.iter()).position(|column| column.name.trim().eq_ignore_ascii_case(name))
    })
}

impl PlacedRaster {
    /// The values of a band, counted from 1, at places on the map. Each is taken between the centres of the four nearest
    /// pixels, weighed by how near they are, or from the nearest pixel when the band holds whole numbers, which may be
    /// classes. A place on a pixel without data has none; a neighbour without data, or beside the raster, is left out of
    /// the weighing.
    pub fn sample(
        &self,
        places: &[(f64, f64)],
        band: usize,
        on_progress: OnProgress,
    ) -> Result<ProfileValues> {
        let mut pixels = places.to_vec();
        self.find_pixels(&mut pixels);
        sample_pixels(self.raster(), &pixels, band, false, on_progress)
    }

    /// Checks a band of heights, counted from 1, against points that were surveyed. The points must lie on the same map
    /// as the raster.
    pub fn check(
        &self,
        band: usize,
        points: &SurveyedPoints,
        on_progress: OnProgress,
    ) -> Result<SurveyCheck> {
        let places: Vec<_> = points.points.iter().map(|point| point.place).collect();
        let found = self.sample(&places, band, on_progress)?;
        let mut checked = points.points.clone();
        for (point, value) in checked.iter_mut().zip(&found.values) {
            point.surface = *value;
        }
        let mut places = places;
        self.find_pixels(&mut places);
        let info = self.raster().info();
        let (width, height) = (info.width as f64, info.height as f64);
        let is_inside = |&(x, y): &(f64, f64)| x >= 0.0 && y >= 0.0 && x < width && y < height;
        let outside = places.iter().filter(|place| !is_inside(place)).count();
        let on_no_data = (checked.iter().zip(&places))
            .filter(|(point, place)| is_inside(place) && point.surface.is_none())
            .count();
        let without_height = checked
            .iter()
            .filter(|point| point.height.is_none())
            .count();
        let summary = summary(&checked);
        let mut check = SurveyCheck {
            points: checked,
            unit: found.height_unit,
            outside,
            on_no_data,
            without_height,
            summary,
            hints: Vec::new(),
            converted: points.converted,
        };
        check.hints = hints(&check, points.map.as_ref());
        Ok(check)
    }
}

/// The values of a band, counted from 1, at places given in columns and rows of the raster, as [`PlacedRaster::sample`] reads
/// them; with `nearest`, from the nearest pixel also where the band holds fractions.
pub(crate) fn sample_pixels(
    raster: &Raster,
    pixels: &[(f64, f64)],
    band: usize,
    nearest: bool,
    on_progress: OnProgress,
) -> Result<ProfileValues> {
    let (info, about) = (raster.info(), raster.number_band(band)?);
    let is_whole = nearest || Numbers::named(&about.data_type).is_some_and(Numbers::is_whole);
    let (width, height) = (info.width as f64, info.height as f64);
    let is_inside = |&(x, y): &(f64, f64)| x >= 0.0 && y >= 0.0 && x < width && y < height;

    // The pixels that each place takes, its own first, and how much each counts.
    let mut wanted: Vec<[Weighed; 4]> = Vec::with_capacity(pixels.len());
    for &(x, y) in pixels {
        let mut four = [(None, 0.0); 4];
        if is_inside(&(x, y)) {
            four[0] = (Some((x as usize, y as usize)), 1.0);
            if !is_whole {
                let (left, top) = ((x - 0.5).floor(), (y - 0.5).floor());
                let (right_part, down_part) = (x - 0.5 - left, y - 0.5 - top);
                let corners = [
                    (left, top, (1.0 - right_part) * (1.0 - down_part)),
                    (left + 1.0, top, right_part * (1.0 - down_part)),
                    (left, top + 1.0, (1.0 - right_part) * down_part),
                    (left + 1.0, top + 1.0, right_part * down_part),
                ];
                let own = (x.floor(), y.floor());
                let mut others = 1;
                for (column, row, weight) in corners {
                    let pixel = (column + 0.5, row + 0.5);
                    if (column, row) == own {
                        four[0].1 = weight;
                    } else if is_inside(&pixel) {
                        four[others] = (Some((column as usize, row as usize)), weight);
                        others += 1;
                    }
                }
            }
        }
        wanted.push(four);
    }

    // Read in the order of the rows, so that places near each other are read together.
    let mut order: Vec<usize> = (0..pixels.len()).collect();
    order.sort_by_key(|&index| wanted[index][0].0.map(|(column, row)| (row, column)));
    let requests: Vec<Option<(usize, usize)>> = (order.iter())
        .flat_map(|&index| wanted[index].map(|(pixel, _)| pixel))
        .collect();
    let mut read = vec![None; requests.len()];
    let mut start = 0;
    let mut since_report = 0;
    while start < requests.len() {
        let (length, window) = together(&requests[start..]);
        if let Some(window) = window {
            let part = start..start + length;
            read_pixels(
                raster,
                band,
                window,
                &requests[part.clone()],
                &mut read[part],
            )?;
        }
        start += length;
        since_report += length;
        if since_report >= BETWEEN_REPORTS {
            since_report = 0;
            report(on_progress, start, requests.len())?;
        }
    }

    let (scale, offset) = about.conversion;
    let mut values = vec![None; pixels.len()];
    for (at, &index) in order.iter().enumerate() {
        let found = &read[at * 4..at * 4 + 4];
        let Some(_) = found[0] else {
            continue;
        };
        let (mut sum, mut weights) = (0.0, 0.0);
        for (value, (_, weight)) in found.iter().zip(wanted[index]) {
            if let Some(value) = value {
                let value = if about.data_type == "Float32" {
                    shortest(*value)
                } else {
                    *value
                };
                sum += value * weight;
                weights += weight;
            }
        }
        let value = if is_whole { sum } else { sum / weights };
        values[index] = Some(value * scale + offset);
    }
    report(on_progress, 1, 1)?;
    Ok(ProfileValues {
        values,
        unit: about.unit.clone(),
        height_unit: about.height_unit().map(str::to_owned),
    })
}

fn summary(points: &[SurveyedPoint]) -> Option<Summary> {
    let differences: Vec<(usize, f64)> = (points.iter().enumerate())
        .filter_map(|(index, point)| Some((index, point.difference()?)))
        .collect();
    let count = differences.len();
    if count == 0 {
        return None;
    }
    let all = || differences.iter().map(|(_, difference)| *difference);
    let mean = all().sum::<f64>() / count as f64;
    let squares: f64 = all().map(|difference| (difference - mean).powi(2)).sum();
    let spread = match count {
        1 => 0.0,
        _ => (squares / (count - 1) as f64).sqrt(),
    };
    let rmse = (all().map(|difference| difference * difference).sum::<f64>() / count as f64).sqrt();
    let mean_absolute = all().map(f64::abs).sum::<f64>() / count as f64;
    let largest = (differences.iter())
        // The first of those that are equally far.
        .reduce(|largest, next| match next.1.abs() > largest.1.abs() {
            true => next,
            false => largest,
        })
        .map(|(index, _)| *index)?;
    Some(Summary {
        count,
        mean,
        spread,
        rmse,
        mean_absolute,
        largest,
    })
}

fn hints(check: &SurveyCheck, map: Option<&Crs>) -> Vec<Hint> {
    let mut hints = Vec::new();
    if check.outside * 2 > check.points.len() {
        hints.push(Hint::Outside {
            outside: check.outside,
            of: check.points.len(),
        });
    }
    let Some(summary) = check.summary else {
        return hints;
    };
    let compared: Vec<&SurveyedPoint> = (check.points.iter())
        .filter(|point| point.difference().is_some())
        .collect();

    if let Some(feet) = feet(&compared) {
        // A shift or a tilt says nothing while the heights are in different units.
        hints.push(feet);
        return hints;
    }
    if summary.count >= FEWEST && summary.mean.abs() > SHIFT * summary.spread && summary.mean != 0.0
    {
        let geoid = metres_of(check.unit.as_deref())
            .ok()
            .and_then(|metres| Some(geoid_here(&compared, map)? / metres));
        let close =
            metres_of(check.unit.as_deref()).map_or(f64::NAN, |metres| GEOID_CLOSE / metres);
        let least =
            metres_of(check.unit.as_deref()).map_or(f64::NAN, |metres| GEOID_LEAST / metres);
        hints.push(match geoid {
            Some(geoid)
                if geoid.abs() >= least && (summary.mean.abs() - geoid.abs()).abs() <= close =>
            {
                Hint::Geoid {
                    offset: summary.mean,
                    geoid,
                }
            }
            _ => Hint::Shift {
                offset: summary.mean,
            },
        });
    }
    if let Some(tilt) = tilt(&compared, map, summary.spread) {
        hints.push(tilt);
    }
    hints
}

/// Whether the heights of the surface are about those of the points in feet, or the other way round.
fn feet(compared: &[&SurveyedPoint]) -> Option<Hint> {
    let mut ratios: Vec<f64> = (compared.iter())
        .filter_map(|point| Some((point.surface?, point.height?)))
        .filter(|(surface, height)| height.abs() >= FEET_LEAST && surface.abs() >= FEET_LEAST)
        .map(|(surface, height)| surface / height)
        .collect();
    if ratios.len() < FEWEST {
        return None;
    }
    ratios.sort_by(f64::total_cmp);
    let ratio = ratios[ratios.len() / 2];
    let is_near = |to: f64| (ratio / to - 1.0).abs() <= FEET_CLOSE;
    if is_near(FOOT) {
        Some(Hint::Feet {
            is_surface_in_feet: false,
            ratio,
        })
    } else if is_near(1.0 / FOOT) {
        Some(Hint::Feet {
            is_surface_in_feet: true,
            ratio,
        })
    } else {
        None
    }
}

/// The height of the geoid in metres at the middle of the points.
fn geoid_here(compared: &[&SurveyedPoint], map: Option<&Crs>) -> Option<f64> {
    let map = map?;
    let count = compared.len() as f64;
    let middle = compared.iter().fold((0.0, 0.0), |(x, y), point| {
        (x + point.place.0 / count, y + point.place.1 / count)
    });
    let degrees = Crs::from_epsg(4326).ok()?;
    let [place] = convert_points(map, &degrees, &[middle]).ok()?[..] else {
        return None;
    };
    let (longitude, latitude) = place?;
    geoid_height(longitude, latitude)
}

/// Whether the differences grow from one side of the points to the other, as a plane fitted to them says, and by much
/// more than they stray from it.
fn tilt(compared: &[&SurveyedPoint], map: Option<&Crs>, spread: f64) -> Option<Hint> {
    if compared.len() < FEWEST_FOR_TILT {
        return None;
    }
    // East and north in about the same unit: on a map of degrees, a degree east is shorter away from the equator.
    let mut places: Vec<(f64, f64)> = compared.iter().map(|point| point.place).collect();
    if map.is_some_and(Crs::is_geographic) {
        let latitude = places.iter().map(|place| place.1).sum::<f64>() / places.len() as f64;
        let east = latitude.to_radians().cos();
        for place in &mut places {
            place.0 *= east;
        }
    }
    let count = places.len() as f64;
    let middle = places.iter().fold((0.0, 0.0), |(x, y), place| {
        (x + place.0 / count, y + place.1 / count)
    });
    let differences: Vec<f64> = compared
        .iter()
        .filter_map(|point| point.difference())
        .collect();
    let mean = differences.iter().sum::<f64>() / count;
    // Least squares for difference = mean + east * x + north * y, about the middle.
    let (mut xx, mut xy, mut yy, mut xd, mut yd) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (place, difference) in places.iter().zip(&differences) {
        let (x, y, d) = (place.0 - middle.0, place.1 - middle.1, difference - mean);
        xx += x * x;
        xy += x * y;
        yy += y * y;
        xd += x * d;
        yd += y * d;
    }
    let determinant = xx * yy - xy * xy;
    if determinant.abs() <= f64::EPSILON * (xx * yy).max(f64::MIN_POSITIVE) {
        return None;
    }
    let east = (xd * yy - yd * xy) / determinant;
    let north = (yd * xx - xd * xy) / determinant;
    let along = |place: &(f64, f64)| east * (place.0 - middle.0) + north * (place.1 - middle.1);
    let (low, high) = places
        .iter()
        .map(along)
        .fold((f64::MAX, f64::MIN), |(low, high), value| {
            (low.min(value), high.max(value))
        });
    let change = high - low;
    let left: f64 = places
        .iter()
        .zip(&differences)
        .map(|(place, difference)| (difference - mean - along(place)).powi(2))
        .sum();
    let left = (left / (count - 3.0).max(1.0)).sqrt();
    let is_tilted = change > SHIFT * left && left < 0.5 * spread;
    is_tilted.then(|| Hint::Tilt {
        change,
        bearing: east.atan2(north).to_degrees().rem_euclid(360.0),
    })
}
