//! What somebody saw on site at a pond that a survey shows: whether it is there, how deep it was, and whether people walk there.
//! A check belongs to a place and not to a number, since another drain or another survey numbers the ponds anew.

use geo::{Coord, InteriorPoint, LineString, Polygon};

use crate::crs::{Crs, convert_points};
use crate::error::Result;
use crate::features::{Entry, Features, ShapeKind};
use crate::lines::Field;

/// The columns that a file of ponds has for what was seen on site, after those of the ponds.
pub const CHECK_COLUMNS: [&str; 4] = ["state", "measured", "on_path", "note"];

/// Whether water was seen where the survey shows a pond.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PondState {
    #[default]
    NotChecked,
    Confirmed,
    /// Somebody looked, and no water stands there.
    NotThere,
}

impl PondState {
    pub const ALL: [PondState; 3] = [
        PondState::NotChecked,
        PondState::Confirmed,
        PondState::NotThere,
    ];

    /// As files and scripts name it. One that is not checked has no name.
    pub fn name(self) -> Option<&'static str> {
        match self {
            PondState::NotChecked => None,
            PondState::Confirmed => Some("confirmed"),
            PondState::NotThere => Some("not there"),
        }
    }

    /// From the text of a file, which somebody may have typed: capitals and spaces around it do not count.
    pub fn named(name: &str) -> Option<PondState> {
        let name = name.trim().to_lowercase();
        PondState::ALL
            .into_iter()
            .find(|state| state.name().unwrap_or("") == name)
    }
}

/// What was seen on site at one pond.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PondCheck {
    /// A place in the pond, in the coordinates of the survey: its deepest, as long as it is the pond that was checked.
    pub place: (f64, f64),
    pub state: PondState,
    /// How deep the water was, in the unit of the heights.
    pub measured: Option<f64>,
    /// People walk there, so that ice is a danger.
    pub on_path: bool,
    pub note: String,
}

impl PondCheck {
    /// Whether it is the same as no check at all.
    pub fn says_nothing(&self) -> bool {
        self.state == PondState::NotChecked
            && self.measured.is_none()
            && !self.on_path
            && self.note.trim().is_empty()
    }
}

/// What a file says in [`CHECK_COLUMNS`] about a pond.
pub(crate) fn check_fields(check: Option<&PondCheck>) -> [Field; 4] {
    let Some(check) = check.filter(|check| !check.says_nothing()) else {
        return [Field::Empty, Field::Empty, Field::Whole(0), Field::Empty];
    };
    let note = check.note.trim();
    [
        check.state.name().map_or(Field::Empty, Field::Text),
        check.measured.map_or(Field::Empty, Field::Number),
        Field::Whole(i32::from(check.on_path)),
        match note.is_empty() {
            true => Field::Empty,
            false => Field::Words(note.to_owned()),
        },
    ]
}

/// The checks in a layer of ponds, as [`StandingWater::write_checked`](crate::StandingWater::write_checked) writes them: one for each
/// polygon that says something, at a place inside it, in the coordinates of the survey, whose system is `survey`. A polygon whose
/// place cannot be told there is left out. Columns that the layer lacks say nothing, and a state that is not one of the three is an
/// error that names it.
pub fn read_pond_checks(layer: &Features, survey: Option<&Crs>) -> Result<Vec<PondCheck>> {
    let info = layer.info();
    let column = |name: &str| info.columns.iter().position(|column| column.name == name);
    let [state, measured, on_path, note] = CHECK_COLUMNS.map(column);
    let entry = |feature: usize, column: Option<usize>| layer.entry(feature, column?);
    let mut checks = Vec::new();
    let mut places = Vec::new();
    for feature in 0..layer.len() {
        let state = match entry(feature, state) {
            Some(Entry::Text(name)) if !name.trim().is_empty() => PondState::named(name)
                .ok_or_else(|| {
                    crate::Error::new(format!(
                        "the state \"{name}\" of feature {} is none of \"confirmed\" and \"not there\"",
                        feature + 1
                    ))
                })?,
            _ => PondState::NotChecked,
        };
        let number = |entry| match entry {
            Some(Entry::Number(value)) => Some(value),
            Some(Entry::Whole(value)) => Some(value as f64),
            Some(Entry::Text(text)) => text.trim().parse().ok(),
            None => None,
        };
        let check = PondCheck {
            place: (f64::NAN, f64::NAN),
            state,
            measured: number(entry(feature, measured)).filter(|it| it.is_finite() && *it >= 0.0),
            on_path: number(entry(feature, on_path)).is_some_and(|it| it != 0.0),
            note: match entry(feature, note) {
                Some(Entry::Text(text)) => text.trim().to_owned(),
                _ => String::new(),
            },
        };
        if check.says_nothing() {
            continue;
        }
        let Some(place) = inside(layer, feature) else {
            continue;
        };
        checks.push(check);
        places.push(place);
    }
    let places: Vec<Option<(f64, f64)>> = match (info.crs.as_ref(), survey) {
        (Some(own), Some(survey)) if own != survey => convert_points(own, survey, &places)?,
        _ => places.into_iter().map(Some).collect(),
    };
    let placed = checks.into_iter().zip(places).filter_map(|(check, place)| {
        let place = place.filter(|(x, y)| x.is_finite() && y.is_finite())?;
        Some(PondCheck { place, ..check })
    });
    Ok(placed.collect())
}

/// A place inside the first polygon of a feature.
fn inside(layer: &Features, feature: usize) -> Option<(f64, f64)> {
    let polygon = layer
        .shapes(feature)
        .find(|shape| shape.kind == ShapeKind::Polygon)?;
    let mut rings = polygon.rings().map(|(corners, _)| {
        LineString::new(corners.iter().map(|&(x, y)| Coord { x, y }).collect())
    });
    let outline = rings.next()?;
    let point = Polygon::new(outline, rings.collect()).interior_point()?;
    Some((point.x(), point.y()))
}
