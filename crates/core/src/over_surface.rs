//! Bringing the heights of features to what those of the surface under them count from, and are measured in, so that both
//! can be shown and compared together.

use std::fmt;

use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::features::Features;
use crate::heights::{HeightChange, HeightModel, HeightsFrom, ModelFolder};
use crate::placed::PlacedRaster;
use crate::relief::{height_unit, metres};

/// What the heights of a surface count from, and how long one of them is.
#[derive(Debug, Clone)]
pub struct SurfaceHeights {
    /// The coordinate system of its file.
    crs: Option<Crs>,
    /// What the user said, for a file that does not say it.
    said: Option<HeightsFrom>,
    /// Metres for each step in its values.
    metres: f64,
}

/// What is done to the heights of features so that they fit a surface. The default leaves them as they are.
#[derive(Debug, Clone)]
pub struct HeightsOver {
    way: Option<(HeightsFrom, HeightsFrom)>,
    /// What each height becomes, once it counts from the right thing.
    times: f64,
    /// Steps in the values of the surface for each metre above it.
    per_metre: f64,
    models: ModelFolder,
}

impl Default for HeightsOver {
    fn default() -> Self {
        HeightsOver {
            way: None,
            times: 1.0,
            per_metre: 1.0,
            models: ModelFolder::default(),
        }
    }
}

/// Why the heights of features cannot be brought to those of a surface.
#[derive(Debug, Clone, PartialEq)]
pub enum HeightsProblem {
    /// Nothing says what the heights of the surface count from, and the features are of a mission of a drone, which has to
    /// be shown at its real height or not at all.
    NotSaid,
    /// These models are needed, and are not on this computer.
    Missing(Vec<&'static HeightModel>),
    /// They count from something that nothing here leads to.
    NoWay(String),
}

impl fmt::Display for HeightsProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HeightsProblem::NotSaid => {
                f.write_str("nothing says what the heights of the ground count from")
            }
            HeightsProblem::Missing(models) => {
                let names: Vec<&str> = models.iter().map(|it| it.name.as_str()).collect();
                let (needed, are) = match names.len() {
                    1 => ("the model", "is"),
                    _ => ("the models", "are"),
                };
                write!(
                    f,
                    "its heights and those of the ground do not count from the same, and {needed} {} {are} not on this computer",
                    names.join(" and ")
                )
            }
            HeightsProblem::NoWay(problem) => write!(
                f,
                "its heights and those of the ground do not count from the same, and cannot be converted: {problem}"
            ),
        }
    }
}

impl PlacedRaster {
    /// What the heights in a band count from. `said` is what the user says of them, which counts only when the file says
    /// nothing.
    pub fn surface_heights(&self, band: usize, said: Option<HeightsFrom>) -> SurfaceHeights {
        SurfaceHeights {
            crs: self.raster().info().crs.clone(),
            said,
            metres: height_unit(self.raster(), band),
        }
    }
}

impl SurfaceHeights {
    /// Whether the file or the user says what they count from.
    pub(crate) fn is_known(&self) -> bool {
        let named = self.crs.as_ref().is_some_and(|crs| crs.heights().is_some());
        named || self.said.is_some()
    }

    /// How heights of features get to those of the surface. Features that do not say what theirs count from keep them, and so do
    /// those over a surface of which nobody knows it, except a mission of a drone.
    pub fn over(
        &self,
        features: &Features,
        models: &ModelFolder,
    ) -> std::result::Result<HeightsOver, HeightsProblem> {
        let mut over = HeightsOver {
            way: None,
            times: 1.0,
            per_metre: 1.0 / self.metres,
            models: models.clone(),
        };
        let own = (features.info().crs.as_ref()).filter(|crs| crs.heights().is_some());
        let (Some(own), true) = (own, features.has_heights().0) else {
            return Ok(over);
        };
        let named = (self.crs.as_ref()).filter(|crs| crs.heights().is_some());
        if named.is_none() && self.said.is_none() {
            return match features.is_mission() {
                true => Err(HeightsProblem::NotSaid),
                false => Ok(over),
            };
        }
        let same = named.is_some_and(|named| named.vertical_datum() == own.vertical_datum());
        if !same {
            let way = || {
                let place = (features.middle_in_degrees())
                    .ok_or_else(|| Error::new("nobody can tell where they lie"))?;
                let from = HeightsFrom::named(own, place).expect("it names its heights")?;
                let to = match (named, self.said) {
                    (Some(named), _) => {
                        HeightsFrom::named(named, place).expect("it names its heights")?
                    }
                    (None, said) => said.expect("someone said it"),
                };
                Ok::<_, Error>((from, to))
            };
            let (from, to) = way().map_err(|error| HeightsProblem::NoWay(error.to_string()))?;
            let missing: Vec<_> = [from, to]
                .into_iter()
                .filter_map(|it| it.missing(models))
                .collect();
            if !missing.is_empty() {
                return Err(HeightsProblem::Missing(missing));
            }
            over.way = (from != to).then_some((from, to));
        }
        let unit = metres(features.height_unit()).unwrap_or(1.0);
        over.times = unit / self.metres;
        Ok(over)
    }
}

impl HeightsOver {
    /// Whether heights stay as they are.
    pub(crate) fn changes_none(&self) -> bool {
        self.way.is_none() && self.times == 1.0
    }

    /// What `metres` above the ground are in the values of the surface.
    pub(crate) fn above(&self, metres: f64) -> f64 {
        metres * self.per_metre
    }

    /// The heights of the corners of features as the surface has them. NaN where one has none, or a model has nothing.
    pub(crate) fn heights(&self, features: &Features) -> Result<Vec<f64>> {
        let mut heights = self.counted(features)?;
        for height in &mut heights {
            *height *= self.times;
        }
        Ok(heights)
    }

    /// The same in metres.
    pub(crate) fn in_metres(&self, features: &Features) -> Result<Vec<f64>> {
        let unit = metres(features.height_unit()).unwrap_or(1.0);
        let heights = self.counted(features)?;
        Ok(heights.into_iter().map(|height| height * unit).collect())
    }

    /// Counted from what those of the surface count from, in their own unit.
    fn counted(&self, features: &Features) -> Result<Vec<f64>> {
        let mut heights = features.corner_heights().to_vec();
        if let (Some((from, to)), Some(crs)) = (self.way, &features.info().crs) {
            let unit = metres(features.height_unit()).unwrap_or(1.0);
            let changes = HeightChange::new(crs, from, to, &self.models)?.at(&features.corners)?;
            for (height, change) in heights.iter_mut().zip(changes) {
                *height += change / unit;
            }
        }
        Ok(heights)
    }
}
