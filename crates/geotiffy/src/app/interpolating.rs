//! The tool "Interpolate" of the panel "Analyse": a raster of the values between the corners of the features of a layer, on
//! the pixels that the form of a new file describes (`making.rs`), which becomes a layer.

use std::path::Path;

use eframe::egui::Ui;
use geotiffy_core::{Interpolated, Interpolation, PointValues};

use super::layers::{Action, note, warning};
use super::making::{Around, Making, field};
use super::on_pixels::{FeaturePick, Make, numbers_of, show_form};
use super::shaping::FeatureLayer;
use super::styling::choice;

/// The pixels of the suggested size across the longer side of the features.
const SUGGESTED_ACROSS: f64 = 1000.0;

/// What the user is told of a raster that has been made.
pub fn interpolated_text(file: &Path, made: &Interpolated) -> String {
    let points = match made.points {
        1 => "1 point".to_owned(),
        count => format!("{count} points"),
    };
    let mut text = format!(
        "Wrote {}: {} x {} pixels made from {points}.",
        file.display(),
        made.width,
        made.height
    );
    let mut say = |count: usize, one: &str, many: &str| match count {
        0 => {}
        1 => text.push_str(&format!(" 1 {one}.")),
        count => text.push_str(&format!(" {count} {many}.")),
    };
    say(
        made.without_value,
        "place has no value, and is left out",
        "places have no value, and are left out",
    );
    say(
        made.merged,
        "corner lies at the place of another, and became one with it",
        "corners lie at the place of others, and became one with them",
    );
    say(
        made.outside,
        "corner lies outside the coordinate system of the result, and is left out",
        "corners lie outside the coordinate system of the result, and are left out",
    );
    text
}

/// A size of about a thousandth of `longer`, with one digit that is not 0.
pub fn suggested_size(longer: f64) -> Option<String> {
    let size = longer / SUGGESTED_ACROSS;
    if !(size.is_finite() && size > 0.0) {
        return None;
    }
    let mut power = size.log10().floor();
    let mut digit = (size / 10f64.powf(power)).round();
    if digit >= 10.0 {
        (digit, power) = (1.0, power + 1.0);
    }
    match power >= 0.0 {
        true => Some(format!("{}", digit * 10f64.powf(power))),
        false => Some(format!("{:.*}", -power as usize, digit * 10f64.powf(power))),
    }
}

/// The state of the tool.
pub struct Interpolating {
    pub pick: FeaturePick,
    /// The column of numbers that the values are from, by its name. `None` for the heights.
    values: Option<String>,
    by_distance: bool,
    power: String,
    points: String,
    within: String,
}

impl Interpolating {
    pub fn new() -> Self {
        Interpolating {
            pick: FeaturePick::new(),
            values: None,
            by_distance: false,
            power: Interpolation::POWER.to_string(),
            points: Interpolation::POINTS.to_string(),
            within: String::new(),
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        layers: &[FeatureLayer],
        making: &mut Making,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let Some(chosen) = self.pick.choose(ui, layers) else {
            making.rest();
            ui.weak("No layers of points, lines or polygons yet.");
            return;
        };
        note(
            ui,
            "A raster of the values between the points of the layer, and the corners of its lines and polygons.",
        );
        let rows = self.pick.selected(ui, chosen);

        let features = &chosen.features;
        let numbers = numbers_of(features);
        if (self.values.as_deref()).is_some_and(|name| !numbers.contains(&name)) {
            self.values = None;
        }
        let values_text = |values: Option<&str>| match values {
            None => "The heights".to_owned(),
            Some(name) => format!("The column {name}"),
        };
        choice(ui, "Values:", &values_text(self.values.as_deref()), |ui| {
            ui.selectable_value(&mut self.values, None, values_text(None));
            for name in &numbers {
                let text = values_text(Some(name));
                ui.selectable_value(&mut self.values, Some((*name).to_owned()), text);
            }
        });
        if self.values.is_none() && features.info().heights.is_none() {
            warning(
                ui,
                "The features have no heights: choose a column of numbers.",
            );
        }
        let values = match &self.values {
            None => PointValues::Heights,
            Some(name) => match features.column_named(name) {
                Some(column) => PointValues::Column(column),
                None => PointValues::Heights,
            },
        };

        let by_text = |by_distance: bool| match by_distance {
            false => "Triangles",
            true => "Distance",
        };
        choice(ui, "By:", by_text(self.by_distance), |ui| {
            for by_distance in [false, true] {
                ui.selectable_value(&mut self.by_distance, by_distance, by_text(by_distance));
            }
        });
        let by = match self.by_distance {
            false => {
                note(
                    ui,
                    "Each pixel lies on the plane of the triangle of points around it. The edges of lines and polygons are edges of the triangles, and pixels outside them have no value.",
                );
                Ok(Interpolation::Triangles)
            }
            true => {
                note(
                    ui,
                    "Each pixel has the mean of the nearest points, the nearer counting more.",
                );
                self.show_distance(ui)
            }
        };
        let made = by.map(|by| (rows, Make::Interpolate { by, values }));
        show_form(ui, (making, "interpolate"), chosen, made, around, actions);
    }

    fn show_distance(&mut self, ui: &mut Ui) -> Result<Interpolation, String> {
        let hint = "The higher, the more the nearest points count against those farther away";
        field(ui, "Power:", &mut self.power, "", hint);
        let hint = "How many of the nearest points each pixel takes its value from";
        field(ui, "Points:", &mut self.points, "", hint);
        let hint = "Only points this near count, and a pixel without any has no value. In metres for pixels in longitudes and latitudes, otherwise in the units of their coordinate system";
        field(ui, "Within:", &mut self.within, "any distance", hint);
        let power = match self.power.trim().parse::<f64>() {
            Ok(power) if power.is_finite() && power >= 0.0 => power,
            _ => return Err("The power has to be a number of 0 or more.".into()),
        };
        let points = match self.points.trim().parse::<usize>() {
            Ok(points) if (1..=geotiffy_core::MOST_NEAREST).contains(&points) => points,
            _ => {
                return Err(format!(
                    "The points have to be a whole number from 1 to {}.",
                    geotiffy_core::MOST_NEAREST
                ));
            }
        };
        let within = match self.within.trim() {
            "" => None,
            text => match text.parse::<f64>() {
                Ok(within) if within.is_finite() && within > 0.0 => Some(within),
                _ => return Err("The distance has to be a number more than 0.".into()),
            },
        };
        Ok(Interpolation::Distance {
            power,
            points,
            within,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_suggested_size_is_a_thousandth_of_the_longer_side_with_one_digit() {
        assert_eq!(suggested_size(1000.0).as_deref(), Some("1"));
        assert_eq!(suggested_size(2_600.0).as_deref(), Some("3"));
        assert_eq!(suggested_size(48_000.0).as_deref(), Some("50"));
        assert_eq!(suggested_size(0.3).as_deref(), Some("0.0003"));
        assert_eq!(suggested_size(0.95).as_deref(), Some("0.001"));
        assert_eq!(suggested_size(0.0), None);
    }
}
