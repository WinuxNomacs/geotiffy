//! What the shape of a surface says about each of its pixels.

use crate::error::{Error, Result};
use crate::fitted::{FARTHEST_FIT, Fit, Reach, fit_rows, fit_square};
use crate::measures::length_in_both;
use crate::numbers::Numbers;
use crate::raster::Window;
use crate::relief::{Ground, Heights, Light, Steps};

/// What to find out about every pixel of a surface, from its height and those of the eight around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Terrain {
    /// How steep the ground is: in degrees, from 0 to 90, or in percent, where 100 is as steep as 45 degrees.
    Slope { in_percent: bool },
    /// The direction in which the ground falls, in degrees clockwise from the top of the map. Level ground has none.
    Aspect,
    /// How much of the light each place gets, from 1 to 255.
    Hillshade(Light),
    /// How much the heights around a pixel differ from its own: the root of the sum of the squares (Riley, 1999).
    Ruggedness,
    /// The difference between the highest and the lowest of the nine heights.
    Roughness,
    /// How much higher a pixel lies than the mean of those around it. Below 0 in hollows.
    Position,
    /// How the ground bends along the way it falls, in 1/m: above 0 where it is convex, as over the brow of a hill, where
    /// water runs faster; below 0 where it is concave, as at the foot of a slope, where it slows down.
    ProfileCurvature,
    /// How the contour line through a place bends, in 1/m: above 0 on a spur, where water spreads out; below 0 in a valley,
    /// where it gathers. Level ground has 0.
    PlanCurvature,
    /// The mean of how the ground bends in every direction, in 1/m: above 0 on a hilltop, below 0 in a hollow.
    MeanCurvature,
}

impl Terrain {
    /// The kind of number that holds the result.
    pub(crate) fn numbers(self) -> Numbers {
        match self {
            Terrain::Hillshade(_) => Numbers::UInt8,
            _ => Numbers::Float32,
        }
    }

    /// The unit of the result, for a surface with this one.
    pub(crate) fn unit(self, of_surface: &str) -> String {
        match self {
            Terrain::Slope { in_percent: true } => "%",
            Terrain::Slope { in_percent: false } | Terrain::Aspect => "°",
            Terrain::Hillshade(_) => "",
            Terrain::Ruggedness | Terrain::Roughness | Terrain::Position => of_surface,
            Terrain::ProfileCurvature | Terrain::PlanCurvature | Terrain::MeanCurvature => "1/m",
        }
        .to_owned()
    }

    /// In words, for the record of how a file was made.
    pub(crate) fn words(self) -> String {
        let number = crate::identify::number_text;
        match self {
            Terrain::Slope { in_percent: true } => "slope in percent".to_owned(),
            Terrain::Slope { in_percent: false } => "slope in degrees".to_owned(),
            Terrain::Aspect => "aspect".to_owned(),
            Terrain::Hillshade(light) if light.from_several_sides => format!(
                "hillshade, light from several sides {}° high, relief {} times",
                number(light.height),
                number(light.exaggeration)
            ),
            Terrain::Hillshade(light) => format!(
                "hillshade, light from {}° and {}° high, relief {} times",
                number(light.direction),
                number(light.height),
                number(light.exaggeration)
            ),
            Terrain::Ruggedness => "ruggedness".to_owned(),
            Terrain::Roughness => "roughness".to_owned(),
            Terrain::Position => "position".to_owned(),
            Terrain::ProfileCurvature => "profile curvature".to_owned(),
            Terrain::PlanCurvature => "plan curvature".to_owned(),
            Terrain::MeanCurvature => "mean curvature".to_owned(),
        }
    }

    /// Whether it comes from a surface fitted to the heights, which can be fitted over a distance.
    pub fn can_be_over_a_distance(self) -> bool {
        !matches!(
            self,
            Terrain::Ruggedness | Terrain::Roughness | Terrain::Position
        )
    }

    /// Whether the heights have to be in metres for it, as distances on the ground are.
    pub fn needs_metres(self) -> bool {
        !matches!(
            self,
            Terrain::Aspect | Terrain::Ruggedness | Terrain::Roughness | Terrain::Position
        )
    }

    /// Whether projects of version 5 knew it.
    pub(crate) fn can_be_drawn_by_version_5(self) -> bool {
        !self.is_curvature()
    }

    fn is_curvature(self) -> bool {
        matches!(
            self,
            Terrain::ProfileCurvature | Terrain::PlanCurvature | Terrain::MeanCurvature
        )
    }

    pub(crate) fn is_possible(self) -> bool {
        match self {
            Terrain::Hillshade(light) => light.is_possible(),
            _ => true,
        }
    }
}

/// How to work it out for the pixels of one grid.
pub(crate) struct Survey {
    pub(crate) terrain: Terrain,
    pub(crate) ground: Ground,
    /// Metres for each step in the values.
    pub(crate) unit: f64,
    /// The distance on the ground, in metres, over which a surface is fitted to the heights on each side of a pixel. `None`
    /// takes the eight around it.
    pub(crate) over: Option<f64>,
}

/// Below this rise for each metre, ground counts as level, and has no way along which it falls: 0.001, as GRASS's
/// `r.slope.aspect` takes it.
const LEVEL: f64 = 0.001;

impl Survey {
    /// Whether it can be worked out, with what is wrong in words if not.
    pub(crate) fn check(&self) -> Result<()> {
        let Some(over) = self.over else {
            return Ok(());
        };
        if !self.terrain.can_be_over_a_distance() {
            return Err(Error::new(
                "only slope, aspect, hillshade and the curvatures can be worked out over a distance",
            ));
        }
        if !(over.is_finite() && over > 0.0) {
            return Err(Error::new("the distance has to be a number above 0"));
        }
        let middle = self
            .ground
            .steps(self.ground.rows() as f64 / 2.0, (1.0, 1.0));
        let (across, down) = middle.lengths();
        let side = across.min(down);
        if over < side * (1.0 - 1e-9) {
            return Err(Error::new(format!(
                "the distance is less than the side of a pixel, {}",
                length_in_both((side * 100.0).round() / 100.0, f64::ceil)
            )));
        }
        let farthest = self.reach_in_rows();
        if farthest > FARTHEST_FIT {
            let most = over * FARTHEST_FIT as f64 / farthest as f64;
            return Err(Error::new(format!(
                "over {} the fit would reach {farthest} pixels on each side, and it reaches at most {FARTHEST_FIT}: \
                 choose at most {}, or make the pixels larger first",
                length_in_both(over, f64::round),
                length_in_both(most.floor(), f64::floor)
            )));
        }
        Ok(())
    }

    /// How many pixels around one have a say in its value, in its row or column.
    pub(crate) fn reach(&self) -> usize {
        match self.over {
            None => 1,
            Some(_) => self.reach_in_rows().min(FARTHEST_FIT),
        }
    }

    /// The farthest a fit reaches, of rows spread over the grid, in columns or rows.
    fn reach_in_rows(&self) -> usize {
        let rows = self.ground.rows();
        (0..=256)
            .map(|place| {
                let row = rows as f64 * place as f64 / 256.0;
                let reach = self.reach_at(&self.ground.steps(row, (1.0, 1.0)));
                reach.across.max(reach.down)
            })
            .max()
            .unwrap_or(1)
    }

    /// How far the fit reaches from a pixel with these steps to the next one.
    fn reach_at(&self, steps: &Steps) -> Reach {
        let over = self.over.unwrap_or_default();
        let (across, down) = steps.lengths();
        let pixels = |length: f64| {
            let pixels = (over / length - 1e-9).ceil();
            match pixels.is_finite() {
                // Far enough to say how far, which is refused.
                true => (pixels.max(1.0) as usize).min(1 << 20),
                false => 1,
            }
        };
        Reach {
            across: pixels(across),
            down: pixels(down),
        }
    }

    /// Fills `found` for the rows of `inner` from `first` on. `values` are those of all pixels in `around`, a window of the
    /// grid, and `inner` lies inside that window. A pixel without data is not a number.
    pub(crate) fn run(
        &self,
        values: &[f64],
        around: Window,
        inner: Window,
        first: usize,
        found: &mut [f64],
    ) {
        let size = (around.width, around.height);
        self.run_from(values, size, around.y as f64, inner, first, found);
    }

    /// The same for values of a window `size` large whose first row is `top` in the grid, which can lie above it.
    pub(crate) fn run_from(
        &self,
        values: &[f64],
        (width, height): (usize, usize),
        top: f64,
        inner: Window,
        first: usize,
        found: &mut [f64],
    ) {
        if self.over.is_some() {
            return self.run_fitted(values, width, top, inner, first, found);
        }
        let heights = Heights {
            values,
            is_missing: &|index| values[index].is_nan(),
            // Only its size counts here.
            window: Window {
                x: 0,
                y: 0,
                width,
                height,
            },
            width,
            height,
            unit: self.unit,
        };
        for (index, found) in found.chunks_mut(inner.width).enumerate() {
            let row = inner.y + first + index;
            let steps = (self.ground).steps(top + row as f64 + 0.5, (1.0, 1.0));
            for (index, found) in found.iter_mut().enumerate() {
                let Some(square) = heights.square(inner.x + index, row) else {
                    *found = f64::NAN;
                    continue;
                };
                let slope = || {
                    let (to_right, to_below) = square.rises();
                    steps.slope((to_right * self.unit, to_below * self.unit))
                };
                if self.terrain.is_curvature() {
                    *found = self.of_fit(fit_square(&square.0), &steps);
                    continue;
                }
                let heights = &square.0;
                let centre = heights[4];
                *found = match self.terrain {
                    Terrain::Slope { in_percent } => {
                        let (east, north) = slope();
                        let rise = east.hypot(north);
                        match in_percent {
                            true => rise * 100.0,
                            false => rise.atan().to_degrees(),
                        }
                    }
                    Terrain::Aspect => fall(slope()),
                    Terrain::Hillshade(light) => 1.0 + 254.0 * light.on(slope()),
                    Terrain::Ruggedness => {
                        let squares = heights.iter().map(|height| (height - centre).powi(2));
                        squares.sum::<f64>().sqrt()
                    }
                    Terrain::Roughness => {
                        let highest = heights.iter().copied().fold(centre, f64::max);
                        highest - heights.iter().copied().fold(centre, f64::min)
                    }
                    Terrain::Position => centre - (heights.iter().sum::<f64>() - centre) / 8.0,
                    Terrain::ProfileCurvature | Terrain::PlanCurvature | Terrain::MeanCurvature => {
                        unreachable!("worked out above")
                    }
                };
            }
        }
    }

    /// The same, from a surface fitted over the distance.
    fn run_fitted(
        &self,
        values: &[f64],
        width: usize,
        top: f64,
        inner: Window,
        first: usize,
        found: &mut [f64],
    ) {
        let start = inner.y + first;
        let rows = found.len() / inner.width;
        let steps_of = |row: usize| (self.ground).steps(top + row as f64 + 0.5, (1.0, 1.0));
        // Rows that reach as far are fitted together.
        let mut row = start;
        while row < start + rows {
            let reach = self.reach_at(&steps_of(row));
            let mut end = row + 1;
            while end < start + rows && self.reach_at(&steps_of(end)) == reach {
                end += 1;
            }
            let columns = inner.x..inner.x + inner.width;
            let mut steps = (row, steps_of(row));
            fit_rows(values, width, row..end, columns, reach, &mut |y, x, fit| {
                if steps.0 != y {
                    steps = (y, steps_of(y));
                }
                let value = fit.map_or(f64::NAN, |fit| self.of_fit(fit, &steps.1));
                found[(y - start) * inner.width + x - inner.x] = value;
            });
            row = end;
        }
    }

    /// What a fitted surface says, with these steps to the next pixel.
    fn of_fit(&self, fit: Fit, steps: &Steps) -> f64 {
        let unit = self.unit;
        let (p, q) = steps.slope((fit.rises.0 * unit, fit.rises.1 * unit));
        let (uu, vv, uv) = fit.bends;
        let (r, t, s) = steps.bends((uu * unit, vv * unit, uv * unit));
        let rise = p * p + q * q;
        let is_level = rise < LEVEL * LEVEL;
        match self.terrain {
            Terrain::Slope { in_percent: true } => rise.sqrt() * 100.0,
            Terrain::Slope { in_percent: false } => rise.sqrt().atan().to_degrees(),
            Terrain::Aspect => fall((p, q)),
            Terrain::Hillshade(light) => 1.0 + 254.0 * light.on((p, q)),
            // As Esri's Surface Parameters and GRASS's r.slope.aspect take them, above 0 where the ground is convex.
            Terrain::ProfileCurvature if is_level => 0.0,
            Terrain::ProfileCurvature => {
                -(p * p * r + 2.0 * p * q * s + q * q * t) / (rise * (1.0 + rise).powf(1.5))
            }
            Terrain::PlanCurvature if is_level => 0.0,
            Terrain::PlanCurvature => -(q * q * r - 2.0 * p * q * s + p * p * t) / rise.powf(1.5),
            Terrain::MeanCurvature => {
                -((1.0 + q * q) * r - 2.0 * p * q * s + (1.0 + p * p) * t)
                    / (2.0 * (1.0 + rise).powf(1.5))
            }
            Terrain::Ruggedness | Terrain::Roughness | Terrain::Position => f64::NAN,
        }
    }
}

/// The direction in which ground falls that rises this much to the east and to the north.
fn fall((east, north): (f64, f64)) -> f64 {
    if (east, north) == (0.0, 0.0) {
        return f64::NAN;
    }
    let direction = (-east).atan2(-north).to_degrees().rem_euclid(360.0);
    // What is just below 360 in 64 bits is 360 in 32.
    match direction as f32 >= 360.0 {
        true => 0.0,
        false => direction,
    }
}
