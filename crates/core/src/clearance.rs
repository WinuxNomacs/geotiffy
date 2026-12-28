//! How close lines with heights come to the ground below them, as the routes of a drone: measured along all of each line, since
//! the ground can rise between two of its corners.

use std::fmt;
use std::sync::Arc;

use crate::crs::{Crs, convert_points};
use crate::error::{Error, Result};
use crate::features::{Features, ShapeKind, is_a_place};
use crate::heights::{HeightsFrom, ModelFolder};
use crate::job::{OnProgress, report};
use crate::over_surface::HeightsProblem;
use crate::placed::PlacedRaster;
use crate::relief::metres;
use crate::ruler::Ruler;
use crate::surveyed::{column_called_name, entry_text};
use crate::table::{Cell, Table};

/// The most places at which the ground is looked at below all lines together. Beyond it they lie further apart than half a
/// pixel.
const MOST_PLACES: f64 = 50_000_000.0;

/// How many of them are read together.
const TOGETHER: usize = 65_536;

/// How far lines are above a surface.
#[derive(Debug, Clone, PartialEq)]
pub struct Clearance {
    /// One for each feature with lines, in the order of the file.
    pub routes: Vec<RouteClearance>,
    /// Whether lengths along the lines are in metres. If not, they are in the units of the map. Heights always are.
    pub in_metres: bool,
    /// How far apart the places are at which the ground was looked at, at the most, in the units of the map.
    pub every: f64,
    /// What the result takes for granted.
    pub notes: Vec<&'static str>,
}

/// How far one line, or the lines of one feature, are above a surface.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteClearance {
    /// Counted from 0, as in the file.
    pub feature: usize,
    pub name: Arc<str>,
    /// On the ground, without climbs.
    pub length: f64,
    /// `None` when nothing of it could be checked.
    pub lowest: Option<LowestClearance>,
    /// How much of the length was not checked, since the surface has no height there.
    pub without_ground: f64,
    /// How much of it was not checked, since the line has no height there.
    pub without_height: f64,
    /// Whether it follows the ground at a height above it, so that it is as far above this surface as it was planned.
    pub follows_ground: bool,
}

/// Where a line is closest to the ground below it, the first of several places as close.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LowestClearance {
    /// In metres. Less than 0 where the line is below the ground.
    pub clearance: f64,
    /// On the map.
    pub place: (f64, f64),
    /// From the start of the line.
    pub along: f64,
    /// In metres, counted from what the heights of the surface count from.
    pub height: f64,
    pub ground: f64,
}

/// Why the clearance is not known.
#[derive(Debug, Clone, PartialEq)]
pub enum ClearanceProblem {
    /// The heights of the lines cannot be brought to those of the surface.
    Heights(HeightsProblem),
    Other(Error),
}

impl fmt::Display for ClearanceProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClearanceProblem::Heights(problem) => {
                write!(f, "the clearance is not known: {problem}")
            }
            ClearanceProblem::Other(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ClearanceProblem {}

/// What is measured above a surface.
#[derive(Debug, Clone, Copy)]
pub struct AboveSurface<'a> {
    /// The band with the heights of the surface, counted from 1.
    pub band: usize,
    /// The map that the surface was placed on.
    pub map: Option<&'a Crs>,
    pub lines: &'a Features,
    /// The coordinate system of the lines, for a file that names none.
    pub lines_crs: Option<&'a Crs>,
    /// What the heights of the surface count from, for a file that does not say it.
    pub said: Option<HeightsFrom>,
    pub models: &'a ModelFolder,
}

impl From<Error> for ClearanceProblem {
    fn from(error: Error) -> Self {
        ClearanceProblem::Other(error)
    }
}

impl Clearance {
    pub fn table(&self) -> Table {
        let titles = [
            "name",
            "lowest clearance",
            "x",
            "y",
            "along",
            "height",
            "ground",
            "length",
            "without ground",
            "without height",
        ];
        let rows = self.routes.iter().map(|route| {
            let lowest =
                |value: fn(&LowestClearance) -> f64| Cell::from(route.lowest.as_ref().map(value));
            vec![
                Cell::Text(route.name.to_string()),
                lowest(|it| it.clearance),
                lowest(|it| it.place.0),
                lowest(|it| it.place.1),
                lowest(|it| it.along),
                lowest(|it| it.height),
                lowest(|it| it.ground),
                Cell::Number(route.length),
                Cell::Number(route.without_ground),
                Cell::Number(route.without_height),
            ]
        });
        Table::new(titles.map(str::to_owned).to_vec(), rows.collect())
    }
}

/// A straight piece of a line, from one corner to the next.
struct Side {
    /// Its place in the result.
    route: usize,
    ends: [(f64, f64); 2],
    /// In metres: of the line, or above the ground where it follows that.
    heights: [f64; 2],
    follows_ground: bool,
    /// How far along the line it starts, and how long it is.
    start: f64,
    length: f64,
}

/// A place at which the ground is looked at.
struct Look {
    side: usize,
    part: f64,
    /// The length it stands for.
    length: f64,
}

impl PlacedRaster {
    /// How far the lines of a layer are above the ground of this surface. Lines that name what their heights count from need
    /// to know it of the surface too; those that do not are taken to count from the same.
    pub fn clearance(
        &self,
        asked: &AboveSurface<'_>,
        on_progress: OnProgress,
    ) -> std::result::Result<Clearance, ClearanceProblem> {
        let AboveSurface { band, lines, .. } = *asked;
        let unit = self
            .raster()
            .number_band(band)?
            .height_unit()
            .map(str::to_owned);
        let surface = self.surface_heights(band, asked.said);
        let own = lines.info().crs.as_ref();
        let names_heights = own.is_some_and(|crs| crs.heights().is_some()) && lines.has_heights().0;
        if names_heights && !surface.is_known() {
            return Err(ClearanceProblem::Heights(HeightsProblem::NotSaid));
        }
        let over = (surface.over(lines, asked.models)).map_err(ClearanceProblem::Heights)?;
        let heights = over.in_metres(lines)?;
        let mut notes = Vec::from_iter(lines.about_mission_heights());
        if lines.has_heights().0 && !names_heights {
            notes.push("The file of the lines does not say what their heights count from: taken as the same as those of the surface");
        }
        let (mut routes, sides, in_metres) = self.sides(asked, heights)?;
        let every = self.look_below(band, unit.as_deref(), &sides, &mut routes, on_progress)?;
        Ok(Clearance {
            routes,
            in_metres,
            every,
            notes,
        })
    }

    /// The pieces of the lines that have heights at both ends, and the lines with the lengths of the others.
    fn sides(
        &self,
        asked: &AboveSurface<'_>,
        mut heights: Vec<f64>,
    ) -> Result<(Vec<RouteClearance>, Vec<Side>, bool)> {
        let AboveSurface { lines, map, .. } = *asked;
        let own = lines.info().crs.as_ref().or(asked.lines_crs);
        let corners: Vec<(f64, f64)> = match (own, map) {
            (Some(own), Some(map)) => (convert_points(own, map, &lines.corners)?.into_iter())
                .map(|place| place.unwrap_or((f64::NAN, f64::NAN)))
                .collect(),
            (Some(_), None) => {
                return Err(Error::new(
                    "the surface has no coordinate system, so nobody can tell where the lines lie on it",
                ));
            }
            _ => lines.corners.to_vec(),
        };
        let above = lines.corner_heights_above_ground();
        let follows = |corner: usize| above.get(corner).is_some_and(|it| it.is_finite());
        heights.resize(corners.len(), f64::NAN);
        if !lines.is_mission() {
            // Straight between corners that each stand on the ground.
            let standing: Vec<usize> = (0..corners.len()).filter(|&it| follows(it)).collect();
            let places: Vec<_> = standing.iter().map(|&it| corners[it]).collect();
            let found = self.values_at_places(&places, asked.band)?;
            let step = metres(found.height_unit.as_deref().unwrap_or_default()).unwrap_or(1.0);
            for (corner, ground) in standing.into_iter().zip(found.values) {
                let ground = ground.filter(|it| it.is_finite());
                heights[corner] = ground.map_or(f64::NAN, |ground| ground * step + above[corner]);
            }
        }
        let ruler = Ruler::new(map).or_else(|_| Ruler::new(None))?;
        let names = column_called_name(lines);
        let (mut routes, mut sides, mut in_metres) = (Vec::new(), Vec::new(), true);
        for feature in 0..lines.len() {
            let rings: Vec<(usize, usize)> = (lines.shapes_of(feature))
                .filter(|(kind, _)| *kind == ShapeKind::Line)
                .flat_map(|(_, rings)| rings)
                .collect();
            if rings.is_empty() {
                continue;
            }
            let name = names.and_then(|column| lines.entry(feature, column));
            let name = name.map(entry_text).filter(|name| !name.is_empty());
            let mut route = RouteClearance {
                feature,
                name: name.unwrap_or_else(|| Arc::from(format!("Line {}", feature + 1))),
                length: 0.0,
                lowest: None,
                without_ground: 0.0,
                without_height: 0.0,
                follows_ground: false,
            };
            for corner in rings
                .into_iter()
                .flat_map(|(first, end)| first..end.saturating_sub(1))
            {
                let pair = [corner, corner + 1];
                let ends = pair.map(|it| corners[it]);
                let measure = Some(ends)
                    .filter(|ends| ends.iter().all(|&end| is_a_place(end)))
                    .and_then(|ends| ruler.length(&ends))
                    .ok_or_else(|| {
                        Error::new(format!("a part of {} lies nowhere on the map", route.name))
                    })?;
                in_metres = measure.in_metres;
                let start = route.length;
                route.length += measure.value;
                let follows_ground = lines.is_mission() && pair.into_iter().all(follows);
                let heights = pair.map(|it| {
                    if follows_ground {
                        above[it]
                    } else {
                        heights[it]
                    }
                });
                if heights.iter().all(|height| height.is_finite()) {
                    route.follows_ground |= follows_ground;
                    sides.push(Side {
                        route: routes.len(),
                        ends,
                        heights,
                        follows_ground,
                        start,
                        length: measure.value,
                    });
                } else if (0..2).all(|end| heights[end].is_finite() || follows(pair[end])) {
                    route.without_ground += measure.value;
                } else {
                    route.without_height += measure.value;
                }
            }
            routes.push(route);
        }
        if routes.is_empty() {
            return Err(Error::new("it has no lines"));
        }
        Ok((routes, sides, in_metres))
    }

    /// Looks at the ground below the pieces, at each half of a pixel. Returns how far apart the places are.
    fn look_below(
        &self,
        band: usize,
        unit: Option<&str>,
        sides: &[Side],
        routes: &mut [RouteClearance],
        on_progress: OnProgress,
    ) -> Result<f64> {
        let step = metres(unit.unwrap_or_default()).unwrap_or(1.0);
        let extent = self.extent();
        let is_beside = |side: &Side| {
            let [from, to] = side.ends;
            from.0.max(to.0) < extent.west
                || from.0.min(to.0) > extent.east
                || from.1.max(to.1) < extent.south
                || from.1.min(to.1) > extent.north
        };
        let across = |side: &Side| {
            let [from, to] = side.ends;
            (to.0 - from.0).hypot(to.1 - from.1)
        };
        let over_it = || {
            sides
                .iter()
                .enumerate()
                .filter(|(_, side)| !is_beside(side))
        };
        let whole: f64 = over_it().map(|(_, side)| across(side)).sum();
        let every = (self.shorter_side() / 2.0).max(whole / MOST_PLACES);
        for side in sides.iter().filter(|side| is_beside(side)) {
            routes[side.route].without_ground += side.length;
        }
        let looks = over_it().flat_map(|(index, side)| {
            let count = (across(side) / every).ceil().max(1.0);
            (0..=count as usize).map(move |at| Look {
                side: index,
                part: at as f64 / count,
                length: match at == 0 || at == count as usize {
                    true => side.length / count / 2.0,
                    false => side.length / count,
                },
            })
        });
        let mut looks = looks.peekable();
        // About as many as there are.
        let all = (whole / every) as usize + sides.len() * 2;
        let mut done = 0;
        while looks.peek().is_some() {
            let some: Vec<Look> = looks.by_ref().take(TOGETHER).collect();
            let between = |[from, to]: [f64; 2], part: f64| from + (to - from) * part;
            let places: Vec<(f64, f64)> = (some.iter())
                .map(|look| {
                    let [from, to] = sides[look.side].ends;
                    (
                        between([from.0, to.0], look.part),
                        between([from.1, to.1], look.part),
                    )
                })
                .collect();
            let found = self.values_at_places(&places, band)?;
            for ((look, place), ground) in some.iter().zip(places).zip(found.values) {
                let side = &sides[look.side];
                let route = &mut routes[side.route];
                let Some(ground) = ground.filter(|it| it.is_finite()) else {
                    route.without_ground += look.length;
                    continue;
                };
                let ground = ground * step;
                let height = between(side.heights, look.part);
                let (clearance, height) = match side.follows_ground {
                    true => (height, ground + height),
                    false => (height - ground, height),
                };
                if route
                    .lowest
                    .is_none_or(|lowest| clearance < lowest.clearance)
                {
                    route.lowest = Some(LowestClearance {
                        clearance,
                        place,
                        along: side.start + side.length * look.part,
                        height,
                        ground,
                    });
                }
            }
            done += some.len();
            report(on_progress, done.min(all), all)?;
        }
        report(on_progress, 1, 1)?;
        Ok(every)
    }
}
