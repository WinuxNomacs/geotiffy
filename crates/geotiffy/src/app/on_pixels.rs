//! Rasters made from the features of a layer on the pixels that the form of a new file describes (`making.rs`): the tools
//! "Heatmap", "Line density", "Rasterize" and "Distance" of the panel "Analyse", and what they share with "Interpolate"
//! (`interpolating.rs`). "Distance" also measures to the cells of a raster, on its own pixels. Each raster becomes a layer.

use std::path::Path;
use std::sync::{Arc, Weak};

use eframe::egui::Ui;
use geotiffy_core::{
    ConvertOptions, Crs, Density, DistanceToFeatures, FeatureValues, Features, Holds,
    Interpolating, Interpolation, LayerId, MadeDensity, MadeDistance, OnProgress, Outlook, Overlap,
    PointValues, Rasterized, Rasterizing,
};

use super::interpolating::{interpolated_text, suggested_size};
use super::jobs::Job;
use super::layers::{Action, note, warning};
use super::making::{Around, Making, Model, Recipe, field, sized_field};
use super::shaping::{FeatureLayer, assuming};
use super::sizes::{self, Grid, Typed};
use super::sources::Candidate;
use super::styling::{band_name, choice};

/// What a raster made from features holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Make {
    Interpolate {
        by: Interpolation,
        values: PointValues,
    },
    Heatmap {
        /// In metres, as every distance here, where the features have a coordinate system.
        radius: f64,
        weight: Option<usize>,
    },
    LineDensity {
        radius: f64,
        weight: Option<usize>,
    },
    Rasterize {
        values: FeatureValues,
        overlap: Overlap,
        all_touched: bool,
        elsewhere: Option<f64>,
    },
    Distance {
        within: Option<f64>,
    },
}

/// What a raster is made from: the features of a layer, and what to make of them.
#[derive(Debug, Clone)]
pub struct FromFeatures {
    /// The name of the layer.
    pub name: String,
    /// That of its file, without the ending.
    pub stem: String,
    pub features: Arc<Features>,
    /// The system to take them in when they name none.
    pub crs: Option<Crs>,
    /// Those to use, or all.
    pub rows: Option<Arc<[usize]>>,
    pub make: Make,
}

impl PartialEq for FromFeatures {
    /// The same features, and the same selection of them: the panel asks again at each frame.
    fn eq(&self, other: &FromFeatures) -> bool {
        let same_rows = match (&self.rows, &other.rows) {
            (Some(rows), Some(others)) => Arc::ptr_eq(rows, others),
            (rows, others) => rows.is_none() && others.is_none(),
        };
        Arc::ptr_eq(&self.features, &other.features)
            && same_rows
            && self.crs == other.crs
            && self.make == other.make
    }
}

impl FromFeatures {
    /// A distance in the unit of the pixels.
    fn on_pixels(&self, metres: f64, options: &ConvertOptions) -> f64 {
        metres / options.metres_per_unit(self.crs.as_ref())
    }

    /// The same for what a pixel takes its value from.
    fn taken_from(&self, by: Interpolation, options: &ConvertOptions) -> Interpolation {
        match by {
            Interpolation::Distance {
                power,
                points,
                within,
            } => Interpolation::Distance {
                power,
                points,
                within: within.map(|within| self.on_pixels(within, options)),
            },
            by => by,
        }
    }

    fn density(&self, radius: f64, weight: Option<usize>, options: &ConvertOptions) -> Density {
        Density {
            radius: self.on_pixels(radius, options),
            weight,
            options: options.clone(),
        }
    }

    pub fn outlook(&self, options: &ConvertOptions) -> geotiffy_core::Result<Outlook> {
        let features = assuming(self.features.clone(), self.crs.clone());
        let among = self.rows.as_deref();
        match &self.make {
            Make::Interpolate { by, values } => {
                let how = Interpolating {
                    by: self.taken_from(*by, options),
                    values: values.clone(),
                    options: options.clone(),
                };
                features.interpolation_outlook(&how, among)
            }
            Make::Heatmap { radius, weight } => {
                features.heatmap_outlook(&self.density(*radius, *weight, options), among)
            }
            Make::LineDensity { radius, weight } => {
                features.line_density_outlook(&self.density(*radius, *weight, options), among)
            }
            Make::Rasterize {
                values,
                overlap,
                all_touched,
                elsewhere,
            } => {
                let how = Rasterizing {
                    values: values.clone(),
                    overlap: *overlap,
                    all_touched: *all_touched,
                    elsewhere: *elsewhere,
                    options: options.clone(),
                };
                features.rasterize_outlook(&how, among)
            }
            Make::Distance { within } => {
                let how = DistanceToFeatures {
                    within: within.map(|within| self.on_pixels(within, options)),
                    options: options.clone(),
                };
                features.distance_outlook(&how, among)
            }
        }
    }

    /// Writes the raster, and says what the user is told of it.
    pub fn write(
        &self,
        result: &Path,
        options: &ConvertOptions,
        on_progress: OnProgress,
    ) -> geotiffy_core::Result<String> {
        let features = assuming(self.features.clone(), self.crs.clone());
        let among = self.rows.as_deref();
        match &self.make {
            Make::Interpolate { by, values } => {
                let how = Interpolating {
                    by: self.taken_from(*by, options),
                    values: values.clone(),
                    options: options.clone(),
                };
                let made = features.interpolate(&how, among, result, on_progress)?;
                Ok(interpolated_text(result, &made))
            }
            Make::Heatmap { radius, weight } => {
                let how = self.density(*radius, *weight, options);
                let made = features.heatmap(&how, among, result, on_progress)?;
                Ok(density_text(result, &made, false))
            }
            Make::LineDensity { radius, weight } => {
                let how = self.density(*radius, *weight, options);
                let made = features.line_density(&how, among, result, on_progress)?;
                Ok(density_text(result, &made, true))
            }
            Make::Rasterize {
                values,
                overlap,
                all_touched,
                elsewhere,
            } => {
                let how = Rasterizing {
                    values: values.clone(),
                    overlap: *overlap,
                    all_touched: *all_touched,
                    elsewhere: *elsewhere,
                    options: options.clone(),
                };
                let made = features.rasterize(&how, among, result, on_progress)?;
                Ok(rasterized_text(result, &made))
            }
            Make::Distance { within } => {
                let how = DistanceToFeatures {
                    within: within.map(|within| self.on_pixels(within, options)),
                    options: options.clone(),
                };
                let made = features.distance(&how, among, result, on_progress)?;
                Ok(distance_text(result, &made, false))
            }
        }
    }

    /// What the user is told while it is being written.
    pub fn doing(&self) -> String {
        let name = &self.name;
        match self.make {
            Make::Interpolate { .. } => format!("Interpolating {name}"),
            Make::Heatmap { .. } => format!("Making a heatmap of {name}"),
            Make::LineDensity { .. } => format!("Measuring the density of {name}"),
            Make::Rasterize { .. } => format!("Rasterizing {name}"),
            Make::Distance { .. } => format!("Measuring the distance to {name}"),
        }
    }

    /// What the name of the file ends in, before ".tif".
    pub fn ending(&self) -> &'static str {
        match self.make {
            Make::Interpolate { .. } => "interpolated",
            Make::Heatmap { .. } => "heatmap",
            Make::LineDensity { .. } => "line-density",
            Make::Rasterize { .. } => "rasterized",
            Make::Distance { .. } => "distance",
        }
    }
}

/// "1 point" or "3 points".
fn counted(count: impl Into<u64>, one: &str, many: &str) -> String {
    match count.into() {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    }
}

/// Adds what was left out, and why.
fn left_out(text: &mut String, (without_value, outside): (usize, usize), what: (&str, &str)) {
    let (one, many) = what;
    match without_value {
        0 => {}
        1 => text.push_str(&format!(" 1 {one} has no value, and is left out.")),
        count => text.push_str(&format!(" {count} {many} have no value, and are left out.")),
    }
    match outside {
        0 => {}
        1 => text.push_str(&format!(
            " 1 {one} lies outside the coordinate system of the result, and is left out."
        )),
        count => text.push_str(&format!(
            " {count} {many} lie outside the coordinate system of the result, and are left out."
        )),
    }
}

/// What the user is told of a heatmap, or of the density of lines.
fn density_text(file: &Path, made: &MadeDensity, of_lines: bool) -> String {
    let what = match of_lines {
        false => ("point", "points"),
        true => ("line", "lines"),
    };
    let used = counted(made.used as u64, what.0, what.1);
    let holds = match of_lines {
        false => "how many points lie around it per km²",
        true => "the kilometres of lines around it per km²",
    };
    let mut text = format!(
        "Wrote {}: {} x {} pixels made from {used}. Each holds {holds}.",
        file.display(),
        made.width,
        made.height
    );
    left_out(&mut text, (made.without_value, made.outside), what);
    text
}

fn rasterized_text(file: &Path, made: &Rasterized) -> String {
    let features = counted(made.features as u64, "feature", "features");
    let mut text = format!(
        "Wrote {}: {} x {} pixels of {} made from {features}.",
        file.display(),
        made.width,
        made.height,
        made.numbers.name()
    );
    left_out(
        &mut text,
        (made.without_value, made.outside),
        ("feature", "features"),
    );
    text
}

/// What the user is told of distances to features, or to the cells of a raster.
pub fn distance_text(file: &Path, made: &MadeDistance, to_cells: bool) -> String {
    let to = match to_cells {
        false => counted(made.found, "feature", "features"),
        true => counted(made.found, "cell", "cells"),
    };
    format!(
        "Wrote {}: {} x {} pixels measured to {to}.",
        file.display(),
        made.width,
        made.height
    )
}

/// `value` with two digits that count.
pub(super) fn rounded(value: f64) -> String {
    if !(value.is_finite() && value > 0.0) {
        return value.to_string();
    }
    let power = value.log10().floor() - 1.0;
    let step = 10f64.powf(power);
    let value = (value / step).round() * step;
    match power >= 0.0 {
        true => format!("{value}"),
        false => {
            let text = format!("{value:.*}", -power as usize);
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        }
    }
}

/// A field for a distance, which can be left empty. In metres where the layer has a coordinate system.
pub fn distance_field(
    ui: &mut Ui,
    label: &str,
    typed: &mut Typed,
    grid: &Grid,
    (empty, hint): (&str, &str),
) -> Result<Option<f64>, String> {
    typed.show_in(grid.shown(sizes::measures(ui.ctx())));
    sized_field(ui, label, typed, empty, hint);
    (typed.positive()).map_err(|_| "The distance has to be a number more than 0.".into())
}

/// The features of a layer to use, or all.
type Rows = Option<Arc<[usize]>>;

/// A radius suggested for a heatmap, with what it is found for: the features in their system, the column of weights and the
/// selection.
struct Suggested {
    // These keep the places of what is gone from being used for something else, and so from being taken for it.
    features: Weak<Features>,
    rows: Option<Weak<[usize]>>,
    system: Option<Crs>,
    weight: Option<usize>,
    radius: Radius,
}

enum Radius {
    /// Millions of points take a while.
    Looking(Job<Option<f64>>),
    Found(Option<f64>),
}

impl Suggested {
    fn is_for(
        &self,
        chosen: &FeatureLayer,
        weight: Option<usize>,
        rows: Option<&Arc<[usize]>>,
    ) -> bool {
        let same_rows = match (&self.rows, rows) {
            (None, None) => true,
            (Some(before), Some(now)) => std::ptr::eq(before.as_ptr(), Arc::as_ptr(now)),
            _ => false,
        };
        std::ptr::eq(self.features.as_ptr(), Arc::as_ptr(&chosen.features))
            && same_rows
            && self.system == chosen.system
            && self.weight == weight
    }
}

/// The layer of features that a tool is used on, and whether only its selected features are.
pub struct FeaturePick {
    pub layer: Option<LayerId>,
    only_selected: bool,
    /// The selected features of the layer, kept while the selection stays the same.
    rows: Option<(LayerId, Arc<[usize]>)>,
}

impl FeaturePick {
    pub fn new() -> Self {
        FeaturePick {
            layer: None,
            only_selected: false,
            rows: None,
        }
    }

    /// "Layer:", the layer chosen, or the first.
    pub fn choose<'a, 'b>(
        &mut self,
        ui: &mut Ui,
        layers: &'a [FeatureLayer<'b>],
    ) -> Option<&'a FeatureLayer<'b>> {
        let shown = (layers.iter()).find(|it| Some(it.layer) == self.layer);
        let chosen = shown.or(layers.first())?;
        self.layer = Some(chosen.layer);
        choice(ui, "Layer:", &chosen.name, |ui| {
            for layer in layers {
                ui.selectable_value(&mut self.layer, Some(layer.layer), &layer.name);
            }
        });
        Some(chosen)
    }

    /// "Only the selected features", and the features to use, or all.
    pub fn selected(&mut self, ui: &mut Ui, chosen: &FeatureLayer) -> Rows {
        let count = chosen.selection.len();
        let selected = match count {
            0 => "Only the selected features".to_owned(),
            1 => "Only the selected feature".to_owned(),
            count => format!("Only the {count} selected features"),
        };
        let only_selected = &mut self.only_selected;
        ui.add_enabled_ui(count > 0, |ui| ui.checkbox(only_selected, selected));
        match self.only_selected && count > 0 {
            true => Some(self.rows_of(chosen)),
            false => None,
        }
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

/// The names of the columns of numbers of the features.
pub fn numbers_of(features: &Features) -> Vec<&str> {
    (features.info().columns.iter())
        .filter(|column| column.holds != Holds::Text)
        .map(|column| column.name.as_str())
        .collect()
}

/// The form of the pixels of a raster made from the features of `chosen`, with the size of about a thousandth of their longer
/// side suggested, then what it will be like and the button that writes it.
pub fn show_form(
    ui: &mut Ui,
    (making, tool): (&mut Making, &'static str),
    chosen: &FeatureLayer,
    made: Result<(Rows, Make), String>,
    around: Around,
    actions: &mut Vec<Action>,
) {
    ui.separator();
    let features = &chosen.features;
    let is_new = making.begin((tool, Some(chosen.layer)), 0);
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
    match made {
        Ok((rows, make)) => {
            let from = FromFeatures {
                name: chosen.name.clone(),
                stem: (features.info().path.file_stem())
                    .map_or_else(|| "points".into(), |stem| stem.to_string_lossy().into()),
                features: features.clone(),
                crs: chosen.system.clone(),
                rows,
                make,
            };
            making.ask(Recipe::FromFeatures(Box::new(from)), Vec::new(), around);
        }
        Err(problem) => {
            making.rest();
            warning(ui, &problem);
        }
    }
    let hint = "Writes a new file and adds it to the map. The layer stays as it is";
    making.show_end(ui, "Write to a file", hint, actions);
}

/// What the pixels of "Rasterize" take from the features.
#[derive(Debug, Clone, PartialEq)]
enum Values {
    One,
    Heights,
    Column(String),
}

/// The layer that "Distance" measures to.
enum Measured<'a, 'b> {
    Raster(&'a Candidate<'b>),
    Features(&'a FeatureLayer<'b>),
}

/// The state of the tools "Heatmap", "Line density", "Rasterize" and "Distance".
pub struct Pixeling {
    /// The layer of features of each, which they share.
    pub pick: FeaturePick,
    /// The column of numbers that each point or line counts as many times as, by its name. `None` for once.
    weight: Option<String>,
    radius: Typed,
    line_radius: Typed,
    suggested: Option<Suggested>,
    values: Values,
    overlap: Overlap,
    all_touched: bool,
    elsewhere: String,
    /// The layer that "Distance" measures to: a raster or a layer of features.
    pub distance_layer: Option<LayerId>,
    band: usize,
    to_any_value: bool,
    to_values: String,
    within: Typed,
}

impl Pixeling {
    pub fn new() -> Self {
        Pixeling {
            pick: FeaturePick::new(),
            weight: None,
            radius: Typed::default(),
            line_radius: Typed::default(),
            suggested: None,
            values: Values::One,
            overlap: Overlap::Last,
            all_touched: false,
            elsewhere: String::new(),
            distance_layer: None,
            band: 1,
            to_any_value: true,
            to_values: String::new(),
            within: Typed::default(),
        }
    }

    /// "Weight:", the column of numbers chosen, counted from 0.
    fn choose_weight(&mut self, ui: &mut Ui, features: &Features, each: &str) -> Option<usize> {
        let numbers = numbers_of(features);
        if (self.weight.as_deref()).is_some_and(|name| !numbers.contains(&name)) {
            self.weight = None;
        }
        let text = |weight: Option<&str>| match weight {
            None => each.to_owned(),
            Some(name) => format!("The column {name}"),
        };
        choice(ui, "Weight:", &text(self.weight.as_deref()), |ui| {
            ui.selectable_value(&mut self.weight, None, text(None));
            for name in &numbers {
                ui.selectable_value(&mut self.weight, Some((*name).to_owned()), text(Some(name)));
            }
        });
        (self.weight.as_deref()).and_then(|name| features.column_named(name))
    }

    /// The radius suggested for a heatmap, found again only when the features, the weight or the selection change. `None` while
    /// it is being found.
    fn suggested_radius(
        &mut self,
        ui: &Ui,
        chosen: &FeatureLayer,
        weight: Option<usize>,
        rows: Option<&Arc<[usize]>>,
    ) -> Option<Option<f64>> {
        self.suggested
            .take_if(|it| !it.is_for(chosen, weight, rows));
        let suggested = self.suggested.get_or_insert_with(|| {
            let (features, system) = (chosen.features.clone(), chosen.system.clone());
            let among = rows.cloned();
            let looking = Job::start(ui.ctx(), move || {
                let features = assuming(features, system);
                let found = features.suggested_radius(weight, among.as_deref());
                found.ok().flatten()
            });
            Suggested {
                features: Arc::downgrade(&chosen.features),
                rows: rows.map(Arc::downgrade),
                system: chosen.system.clone(),
                weight,
                radius: Radius::Looking(looking),
            }
        });
        if let Radius::Looking(job) = &suggested.radius
            && let Some(found) = job.result()
        {
            suggested.radius = Radius::Found(found.flatten());
        }
        match suggested.radius {
            Radius::Looking(_) => None,
            Radius::Found(radius) => Some(radius),
        }
    }

    #[cfg(test)]
    pub fn found_radius(&self) -> Option<f64> {
        match self.suggested.as_ref()?.radius {
            Radius::Looking(_) => None,
            Radius::Found(radius) => radius,
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        !matches!(&self.suggested, Some(it) if matches!(it.radius, Radius::Looking(_)))
    }

    pub fn show_heatmap(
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
            "A raster of how many of the points of the layer lie around each pixel, per km², each counting less the farther it is.",
        );
        let rows = self.pick.selected(ui, chosen);
        let weight = self.choose_weight(ui, &chosen.features, "None, each counts once");
        let suggested = self.suggested_radius(ui, chosen, weight, rows.as_ref());
        let is_looking = suggested.is_none();
        // It is in the unit of the layer, and is rounded as it is shown.
        let grid = Grid::of(chosen.system.as_ref());
        let (size, unit) = match &chosen.system {
            Some(crs) => (
                crs.metres_per_unit(),
                sizes::measures(ui.ctx()).length().size,
            ),
            None => (1.0, 1.0),
        };
        let suggested = (suggested.flatten()).map(|radius| rounded(radius * size / unit));
        let empty = (suggested.clone()).unwrap_or_else(|| match is_looking {
            true => "looking for one".to_owned(),
            false => "type a distance".to_owned(),
        });
        let hint = "How far from a pixel a point still counts. Left empty, one suggested by how the points are spread";
        let typed = distance_field(ui, "Radius:", &mut self.radius, &grid, (&empty, hint));
        let radius = typed.and_then(|typed| {
            let suggested = suggested.and_then(|text| text.parse::<f64>().ok());
            (typed.or(suggested.map(|radius| radius * unit))).ok_or_else(|| match is_looking {
                true => "Looking for a radius that suits the points.".to_owned(),
                false => "Type the radius.".to_owned(),
            })
        });
        let made = radius.map(|radius| (rows, Make::Heatmap { radius, weight }));
        show_form(ui, (making, "heatmap"), chosen, made, around, actions);
    }

    pub fn show_line_density(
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
            "A raster of the length of the lines of the layer within a radius of each pixel, in kilometres per km².",
        );
        let rows = self.pick.selected(ui, chosen);
        let weight = self.choose_weight(ui, &chosen.features, "None, each counts once");
        let texts = (
            "type a distance",
            "How far around each pixel the lines are measured",
        );
        let grid = Grid::of(chosen.system.as_ref());
        let radius = distance_field(ui, "Radius:", &mut self.line_radius, &grid, texts)
            .and_then(|radius| radius.ok_or_else(|| "Type the radius.".to_owned()));
        let made = radius.map(|radius| (rows, Make::LineDensity { radius, weight }));
        show_form(ui, (making, "line density"), chosen, made, around, actions);
    }

    pub fn show_rasterize(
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
            "A raster whose pixels take a value from the features that cover them: the middle of a pixel inside a polygon, or a pixel that a line or a point steps on.",
        );
        let rows = self.pick.selected(ui, chosen);
        let features = &chosen.features;
        let numbers = numbers_of(features);
        if matches!(&self.values, Values::Column(name) if !numbers.contains(&name.as_str())) {
            self.values = Values::One;
        }
        let values_text = |values: &Values| match values {
            Values::One => "1 for each feature".to_owned(),
            Values::Heights => "The heights".to_owned(),
            Values::Column(name) => format!("The column {name}"),
        };
        choice(ui, "Values:", &values_text(&self.values), |ui| {
            for values in [Values::One, Values::Heights] {
                let text = values_text(&values);
                ui.selectable_value(&mut self.values, values, text);
            }
            for name in &numbers {
                let values = Values::Column((*name).to_owned());
                let text = values_text(&values);
                ui.selectable_value(&mut self.values, values, text);
            }
        });
        if self.values == Values::Heights {
            note(
                ui,
                "Along a line, the heights between its corners. Polygons have none to give.",
            );
        }
        let overlap_text = |overlap: Overlap| match overlap {
            Overlap::Last => "The last of them",
            Overlap::Sum => "Their sum",
            Overlap::Lowest => "The lowest",
            Overlap::Highest => "The highest",
        };
        choice(
            ui,
            "Where they overlap:",
            overlap_text(self.overlap),
            |ui| {
                for overlap in [
                    Overlap::Last,
                    Overlap::Sum,
                    Overlap::Lowest,
                    Overlap::Highest,
                ] {
                    ui.selectable_value(&mut self.overlap, overlap, overlap_text(overlap));
                }
            },
        );
        ui.checkbox(&mut self.all_touched, "Every pixel they touch")
            .on_hover_text(
                "Not only the pixels whose middle a polygon covers, or that a line steps on",
            );
        let hint = "The value of the pixels that no feature covers. Left empty, they have none";
        field(ui, "Elsewhere:", &mut self.elsewhere, "no value", hint);
        let values = match &self.values {
            Values::One => FeatureValues::One,
            Values::Heights => FeatureValues::Heights,
            Values::Column(name) => match features.column_named(name) {
                Some(column) => FeatureValues::Column(column),
                None => FeatureValues::One,
            },
        };
        let elsewhere = match self.elsewhere.trim() {
            "" => Ok(None),
            text => match text.parse::<f64>() {
                Ok(value) if value.is_finite() => Ok(Some(value)),
                _ => Err(format!("\"{text}\" is not a number.")),
            },
        };
        let made = elsewhere.map(|elsewhere| {
            let make = Make::Rasterize {
                values,
                overlap: self.overlap,
                all_touched: self.all_touched,
                elsewhere,
            };
            (rows, make)
        });
        show_form(ui, (making, "rasterize"), chosen, made, around, actions);
    }

    pub fn show_distance(
        &mut self,
        ui: &mut Ui,
        (rasters, layers): (&[Candidate], &[FeatureLayer]),
        making: &mut Making,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let find = |layer: Option<LayerId>| {
            let raster = rasters.iter().find(|it| Some(it.layer()) == layer);
            let features = layers.iter().find(|it| Some(it.layer) == layer);
            (raster.map(Measured::Raster)).or(features.map(Measured::Features))
        };
        let first =
            (rasters.first().map(Measured::Raster)).or(layers.first().map(Measured::Features));
        let Some(measured) = find(self.distance_layer).or(first) else {
            making.rest();
            ui.weak("No layers yet.");
            return;
        };
        let (layer, name) = match &measured {
            Measured::Raster(raster) => (raster.layer(), raster.name),
            Measured::Features(chosen) => (chosen.layer, chosen.name.as_str()),
        };
        self.distance_layer = Some(layer);
        choice(ui, "Layer:", name, |ui| {
            for raster in rasters {
                ui.selectable_value(&mut self.distance_layer, Some(raster.layer()), raster.name);
            }
            for chosen in layers {
                ui.selectable_value(&mut self.distance_layer, Some(chosen.layer), &chosen.name);
            }
        });
        match measured {
            Measured::Raster(raster) => self.show_to_cells(ui, raster, making, around, actions),
            Measured::Features(chosen) => {
                note(
                    ui,
                    "A raster of how far the middle of each pixel lies from the nearest feature of the layer, and 0 inside its polygons: in metres for pixels in longitudes and latitudes, otherwise in the units of their coordinate system.",
                );
                self.pick.layer = Some(chosen.layer);
                let rows = self.pick.selected(ui, chosen);
                let within = self.show_within(ui, &Grid::of(chosen.system.as_ref()));
                let made = within.map(|within| (rows, Make::Distance { within }));
                show_form(ui, (making, "distance"), chosen, made, around, actions);
            }
        }
    }

    fn show_within(&mut self, ui: &mut Ui, grid: &Grid) -> Result<Option<f64>, String> {
        let texts = (
            "any distance",
            "Pixels farther than this have no value, and are found sooner",
        );
        distance_field(ui, "Within:", &mut self.within, grid, texts)
    }

    fn show_to_cells(
        &mut self,
        ui: &mut Ui,
        raster: &Candidate,
        making: &mut Making,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let info = raster.info;
        if !(1..=info.bands.len()).contains(&self.band) {
            self.band = 1;
        }
        if info.bands.len() > 1 {
            choice(ui, "Band:", &band_name(info, self.band), |ui| {
                for number in 1..=info.bands.len() {
                    ui.selectable_value(&mut self.band, number, band_name(info, number));
                }
            });
        }
        let to_text = |any: bool| match any {
            true => "Any value",
            false => "One of these values",
        };
        choice(ui, "To cells with:", to_text(self.to_any_value), |ui| {
            for any in [true, false] {
                ui.selectable_value(&mut self.to_any_value, any, to_text(any));
            }
        });
        let values = match self.to_any_value {
            true => Ok(Vec::new()),
            false => {
                let hint = "The values of the cells to measure to, separated by commas or spaces";
                field(ui, "Values:", &mut self.to_values, "such as 2, 7", hint);
                values_of(&self.to_values)
            }
        };
        note(
            ui,
            "A raster of how far the middle of each pixel lies from that of the nearest such cell, on the pixels of the layer: in metres for pixels in longitudes and latitudes, otherwise in the units of their coordinate system.",
        );
        let grid = Grid::of(raster.info.crs.as_ref());
        let within = (self.show_within(ui, &grid)).map(|_| self.within.of_grid(&grid));
        ui.separator();
        making.begin(("distance", Some(raster.layer())), 0);
        making.show_storage(ui);
        ui.separator();
        match values.and_then(|values| within.map(|within| (values, within))) {
            Ok((values, within)) => {
                let recipe = Recipe::Distance {
                    band: self.band,
                    values,
                    within,
                };
                making.ask(recipe, vec![raster.source.clone()], around);
            }
            Err(problem) => {
                making.rest();
                warning(ui, &problem);
            }
        }
        let hint = "Writes a new file and adds it to the map. The layer stays as it is";
        making.show_end(ui, "Write to a file", hint, actions);
    }
}

/// The values typed, or why they are not numbers.
fn values_of(text: &str) -> Result<Vec<f64>, String> {
    let texts = text.split(|it: char| it.is_whitespace() || it == ',' || it == ';');
    let number = |text: &str| match text.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(value),
        _ => Err(format!("\"{text}\" is not a number.")),
    };
    let values: Vec<f64> = (texts.filter(|text| !text.is_empty()))
        .map(number)
        .collect::<Result<_, _>>()?;
    match values.is_empty() {
        true => Err("Type the values of the cells to measure to.".into()),
        false => Ok(values),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggested_radius_is_shown_with_two_digits_that_count() {
        assert_eq!(rounded(1234.5), "1200");
        assert_eq!(rounded(57.0), "57");
        assert_eq!(rounded(0.004_567), "0.0046");
        assert_eq!(rounded(9.96), "10");
        assert_eq!(rounded(0.0496), "0.05");
    }

    #[test]
    fn values_are_typed_with_commas_or_spaces() {
        assert_eq!(values_of("2, 7 9;-1.5"), Ok(vec![2.0, 7.0, 9.0, -1.5]));
        assert_eq!(values_of("2, x"), Err("\"x\" is not a number.".into()));
        assert_eq!(
            values_of(" , "),
            Err("Type the values of the cells to measure to.".into())
        );
    }
}
