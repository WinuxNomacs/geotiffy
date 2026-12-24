//! The tool "Interpolate" of the panel "Analyse": a raster of the values between the corners of the features of a layer, on
//! the pixels that the form of a new file describes (`making.rs`), which becomes a layer.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::Ui;
use geotiffy_core::{
    ConvertOptions, Crs, Features, Holds, Interpolated, Interpolation, LayerId, OnProgress,
    Outlook, PointValues,
};

use super::layers::{Action, note, warning};
use super::making::{Around, Making, Model, Recipe, field};
use super::shaping::{FeatureLayer, assuming};
use super::styling::choice;

/// The pixels of the suggested size across the longer side of the features.
const SUGGESTED_ACROSS: f64 = 1000.0;

/// What a raster of values between the corners of features is made from, and how.
#[derive(Debug, Clone)]
pub struct Interpolate {
    /// The name of the layer.
    pub name: String,
    /// That of its file, without the ending.
    pub stem: String,
    pub features: Arc<Features>,
    /// The system to take them in when they name none.
    pub crs: Option<Crs>,
    /// Those to use, or all.
    pub rows: Option<Arc<[usize]>>,
    pub by: Interpolation,
    pub values: PointValues,
}

impl PartialEq for Interpolate {
    /// The same features, and the same selection of them: the panel asks again at each frame.
    fn eq(&self, other: &Interpolate) -> bool {
        let same_rows = match (&self.rows, &other.rows) {
            (Some(rows), Some(others)) => Arc::ptr_eq(rows, others),
            (rows, others) => rows.is_none() && others.is_none(),
        };
        Arc::ptr_eq(&self.features, &other.features)
            && same_rows
            && self.crs == other.crs
            && self.by == other.by
            && self.values == other.values
    }
}

impl Interpolate {
    fn how(&self, options: &ConvertOptions) -> geotiffy_core::Interpolating {
        geotiffy_core::Interpolating {
            by: self.by,
            values: self.values.clone(),
            options: options.clone(),
        }
    }

    pub fn outlook(&self, options: &ConvertOptions) -> geotiffy_core::Result<Outlook> {
        let features = assuming(self.features.clone(), self.crs.clone());
        features.interpolation_outlook(&self.how(options), self.rows.as_deref())
    }

    pub fn write(
        &self,
        result: &Path,
        options: &ConvertOptions,
        on_progress: OnProgress,
    ) -> geotiffy_core::Result<Interpolated> {
        let features = assuming(self.features.clone(), self.crs.clone());
        let how = self.how(options);
        features.interpolate(&how, self.rows.as_deref(), result, on_progress)
    }
}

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
fn suggested_size(longer: f64) -> Option<String> {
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
    pub layer: Option<LayerId>,
    only_selected: bool,
    /// The column of numbers that the values are from, by its name. `None` for the heights.
    values: Option<String>,
    by_distance: bool,
    power: String,
    points: String,
    within: String,
    /// The selected features of the layer, kept while the selection stays the same.
    rows: Option<(LayerId, Arc<[usize]>)>,
}

impl Interpolating {
    pub fn new() -> Self {
        Interpolating {
            layer: None,
            only_selected: false,
            values: None,
            by_distance: false,
            power: Interpolation::POWER.to_string(),
            points: Interpolation::POINTS.to_string(),
            within: String::new(),
            rows: None,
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
        let shown = (layers.iter()).find(|it| Some(it.layer) == self.layer);
        let Some(chosen) = shown.or(layers.first()) else {
            making.rest();
            ui.weak("No layers of points, lines or polygons yet.");
            return;
        };
        self.layer = Some(chosen.layer);
        choice(ui, "Layer:", &chosen.name, |ui| {
            for layer in layers {
                ui.selectable_value(&mut self.layer, Some(layer.layer), &layer.name);
            }
        });
        note(
            ui,
            "A raster of the values between the points of the layer, and the corners of its lines and polygons.",
        );
        let count = chosen.selection.len();
        let selected = match count {
            0 => "Only the selected features".to_owned(),
            1 => "Only the selected feature".to_owned(),
            count => format!("Only the {count} selected features"),
        };
        let only_selected = &mut self.only_selected;
        ui.add_enabled_ui(count > 0, |ui| ui.checkbox(only_selected, selected));
        let rows = match self.only_selected && count > 0 {
            true => Some(self.rows_of(chosen)),
            false => None,
        };

        let features = &chosen.features;
        let numbers: Vec<&str> = (features.info().columns.iter())
            .filter(|column| column.holds != Holds::Text)
            .map(|column| column.name.as_str())
            .collect();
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
        ui.separator();

        let is_new = making.begin(("interpolate", Some(chosen.layer)), 0);
        let longer = (features.info().extent).map(|area| {
            let (across, up) = (area.east - area.west, area.north - area.south);
            across.max(up)
        });
        if is_new && let Some(size) = longer.and_then(suggested_size) {
            making.suggest_pixel_size(size);
        }
        let limits = (features.info().extent).map_or([0.0; 4], |area| {
            [area.west, area.south, area.east, area.north]
        });
        let model = Model {
            name: &chosen.name,
            crs: chosen.system.as_ref(),
            limits,
            has_pixels: false,
        };
        making.show_area(ui, model, around, actions);
        making.show_grid(ui, model, around, true);
        making.show_storage(ui);
        ui.separator();
        match by {
            Ok(by) => {
                let interpolate = Interpolate {
                    name: chosen.name.clone(),
                    stem: (features.info().path.file_stem())
                        .map_or_else(|| "points".into(), |stem| stem.to_string_lossy().into()),
                    features: features.clone(),
                    crs: chosen.system.clone(),
                    rows,
                    by,
                    values,
                };
                making.ask(
                    Recipe::Interpolate(Box::new(interpolate)),
                    Vec::new(),
                    around,
                );
            }
            Err(problem) => {
                making.rest();
                warning(ui, &problem);
            }
        }
        let hint = "Writes a new file and adds it to the map. The layer stays as it is";
        making.show_end(ui, "Write to a file", hint, actions);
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

    /// The selected features of the layer, the same as before while they have not changed.
    fn rows_of(&mut self, chosen: &FeatureLayer) -> Arc<[usize]> {
        if let Some((layer, rows)) = &self.rows
            && *layer == chosen.layer
            && rows.iter().eq(chosen.selection.iter())
        {
            return rows.clone();
        }
        let rows: Arc<[usize]> = chosen.selection.iter().copied().collect();
        self.rows = Some((chosen.layer, rows.clone()));
        rows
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
