//! The tools of the panel "Analyse" for a layer of points, lines or polygons: each makes shapes from its shapes, a buffer, hulls
//! and the rest, and saves them as a new file, which becomes a layer (through `selection.rs`). And the check of its shapes, whose
//! problems lead to their features.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Buffering, Corners, Ends, Features, Grouping, Hull, LayerData, LayerId, Map, OnProgress,
    ShapeProblem, ShapesMade,
};

use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::making::field;
use super::styling::choice;
use super::vectors::VectorShown;

/// Of the problems found, so many are listed.
const MOST_LISTED: usize = 200;

/// A layer of points, lines or polygons, as the panel offers it.
pub struct FeatureLayer {
    pub layer: LayerId,
    pub name: String,
    pub features: Arc<Features>,
    /// How many of its features are selected.
    pub selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Tool {
    #[default]
    Buffer,
    Dissolve,
    Hull,
    Centroids,
    Simplify,
    Densify,
    Outlines,
    Polygons,
    Parts,
    Check,
    Fix,
}

impl Tool {
    const ALL: [Tool; 11] = [
        Tool::Buffer,
        Tool::Dissolve,
        Tool::Hull,
        Tool::Centroids,
        Tool::Simplify,
        Tool::Densify,
        Tool::Outlines,
        Tool::Polygons,
        Tool::Parts,
        Tool::Check,
        Tool::Fix,
    ];

    fn name(self) -> &'static str {
        match self {
            Tool::Buffer => "Buffer",
            Tool::Dissolve => "Dissolve",
            Tool::Hull => "Hull",
            Tool::Centroids => "Centroids",
            Tool::Simplify => "Simplify",
            Tool::Densify => "Densify",
            Tool::Outlines => "Polygons to lines",
            Tool::Polygons => "Lines to polygons",
            Tool::Parts => "Parts",
            Tool::Check => "Check shapes",
            Tool::Fix => "Fix shapes",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Tool::Buffer => {
                "A polygon around each feature, at the distance from it. A negative distance shrinks polygons."
            }
            Tool::Dissolve => {
                "Features with the same values become one, without the borders between them. Each keeps the values of the first."
            }
            Tool::Hull => "A polygon around the features, without inward corners.",
            Tool::Centroids => "A point at the middle of each feature.",
            Tool::Simplify => {
                "Fewer corners, each line moving at most the tolerance. Borders that polygons share stay shared."
            }
            Tool::Densify => "More corners, so that no edge is longer than this.",
            Tool::Outlines => "The outlines of polygons, and of their holes, as lines.",
            Tool::Polygons => "Each closed line becomes a polygon.",
            Tool::Parts => "Each part of a feature of several becomes a feature of its own.",
            Tool::Check => {
                "Finds outlines that cross themselves, rings of fewer than 3 corners, holes outside their polygon and the like."
            }
            Tool::Fix => {
                "Mends what the check finds: an outline that crosses itself becomes polygons that do not, for one."
            }
        }
    }
}

/// What is made, and how.
#[derive(Debug, Clone, PartialEq)]
pub enum Recipe {
    Buffer(Buffering),
    /// By these columns, counted from 0.
    Dissolve(Vec<usize>),
    Hull(Hull, Grouping),
    Centroids {
        inside: bool,
    },
    Simplify(f64),
    Densify(f64),
    Outlines,
    Polygons,
    Parts,
    Fix,
}

impl Recipe {
    /// What the name of the new file ends in.
    pub fn file_name(&self) -> &'static str {
        match self {
            Recipe::Buffer(_) => "buffer",
            Recipe::Dissolve(_) => "dissolved",
            Recipe::Hull(..) => "hull",
            Recipe::Centroids { inside: false } => "centroids",
            Recipe::Centroids { inside: true } => "points",
            Recipe::Simplify(_) => "simplified",
            Recipe::Densify(_) => "densified",
            Recipe::Outlines => "outlines",
            Recipe::Polygons => "polygons",
            Recipe::Parts => "parts",
            Recipe::Fix => "fixed",
        }
    }

    /// Makes shapes from those of the features, or of those among `among`, with the problems that could not be fixed.
    pub fn make(
        &self,
        features: &Features,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> geotiffy_core::Result<(ShapesMade, Vec<ShapeProblem>)> {
        let made = match self {
            Recipe::Buffer(how) => features.buffer(how, among, on_progress),
            Recipe::Dissolve(by) => features.dissolve(by, among, on_progress),
            Recipe::Hull(hull, grouping) => features.hulls(*hull, grouping, among, on_progress),
            Recipe::Centroids { inside } => features.centroids(*inside, among, on_progress),
            Recipe::Simplify(tolerance) => features.simplify(*tolerance, among, on_progress),
            Recipe::Densify(longest) => features.densify(*longest, among, on_progress),
            Recipe::Outlines => features.outlines(among, on_progress),
            Recipe::Polygons => features.lines_to_polygons(among, on_progress),
            Recipe::Parts => features.parts(among, on_progress),
            Recipe::Fix => return features.fix_shapes(among, on_progress),
        };
        made.map(|made| (made, Vec::new()))
    }
}

/// What the user is told of shapes made from `used` features and saved in a file.
pub fn made_text(used: usize, made: &ShapesMade, problems: &[ShapeProblem], file: &Path) -> String {
    let features = |count: usize| match count {
        1 => "1 feature".to_owned(),
        count => format!("{count} features"),
    };
    let mut text = format!(
        "Made {} from {}, saved in {}.",
        features(made.features.len()),
        used,
        file.display()
    );
    match made.left_out {
        0 => {}
        1 => text.push_str(" 1 gave no shape, and is left out."),
        left_out => text.push_str(&format!(" {left_out} gave no shape, and are left out.")),
    }
    for problem in problems {
        text.push_str(&format!(
            " Feature {} cannot be fixed ({}), and is kept as it was.",
            problem.feature, problem.problem
        ));
    }
    text
}

/// What has been found of the shapes of a layer, and of which of its features.
struct Checked {
    layer: LayerId,
    /// Those that were checked, the same as the layer still has.
    features: Arc<Features>,
    found: Result<Vec<ShapeProblem>, String>,
}

/// A check that goes on.
struct Checking {
    layer: LayerId,
    features: Arc<Features>,
    progress: Progress,
    job: Job<Result<Vec<ShapeProblem>, String>>,
}

/// The state of the shape tools in the panel "Analyse".
pub struct Shaping {
    tool: Tool,
    pub layer: Option<LayerId>,
    only_selected: bool,
    distance: String,
    ends: Ends,
    corners: Corners,
    dissolve: bool,
    /// The columns that group features, for dissolving and hulls.
    by: Vec<String>,
    /// Around each feature, for hulls, else around all those of the same values.
    each: bool,
    concave: bool,
    concavity: String,
    inside: bool,
    tolerance: String,
    longest: String,
    checking: Option<Checking>,
    checked: Option<Checked>,
    /// What the button "Make a new file" makes, while it is shown.
    #[cfg(test)]
    pub offered: Option<(LayerId, Recipe, bool)>,
}

impl Shaping {
    pub fn new() -> Self {
        Shaping {
            tool: Tool::default(),
            layer: None,
            only_selected: false,
            distance: String::new(),
            ends: Ends::Round,
            corners: Corners::Round,
            dissolve: false,
            by: Vec::new(),
            each: false,
            concave: false,
            concavity: "2".into(),
            inside: false,
            tolerance: String::new(),
            longest: String::new(),
            checking: None,
            checked: None,
            #[cfg(test)]
            offered: None,
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.checking.is_none()
    }

    pub fn stop(&self) {
        if let Some(checking) = &self.checking {
            checking.progress.stop();
        }
    }

    /// Takes in the problems found, once they are.
    fn receive(&mut self) {
        let Some(checking) = self.checking.take() else {
            return;
        };
        match checking.job.result() {
            None => self.checking = Some(checking),
            Some(found) => {
                let stopped = || Err("The check stopped unexpectedly.".into());
                self.checked = Some(Checked {
                    layer: checking.layer,
                    features: checking.features,
                    found: found.unwrap_or_else(stopped),
                });
            }
        }
    }

    /// `making` is how far shapes being made are, while they are.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        layers: &[FeatureLayer],
        making: Option<&Progress>,
        actions: &mut Vec<Action>,
    ) {
        self.receive();
        #[cfg(test)]
        {
            self.offered = None;
        }
        let shown = (layers.iter()).find(|it| Some(it.layer) == self.layer);
        let Some(chosen) = shown.or(layers.first()) else {
            ui.weak("No layers of points, lines or polygons yet.");
            return;
        };
        self.layer = Some(chosen.layer);
        choice(ui, "Layer:", &chosen.name, |ui| {
            for layer in layers {
                ui.selectable_value(&mut self.layer, Some(layer.layer), &layer.name);
            }
        });
        choice(ui, "Make:", self.tool.name(), |ui| {
            for tool in Tool::ALL {
                ui.selectable_value(&mut self.tool, tool, tool.name());
            }
        });
        note(ui, self.tool.about());
        let selected = match chosen.selected {
            0 => "Only the selected features".to_owned(),
            1 => "Only the selected feature".to_owned(),
            count => format!("Only the {count} selected features"),
        };
        let only_selected = &mut self.only_selected;
        ui.add_enabled_ui(chosen.selected > 0, |ui| {
            ui.checkbox(only_selected, selected)
        });
        let only_selected = self.only_selected && chosen.selected > 0;
        ui.separator();
        let recipe = match self.tool {
            Tool::Check => return self.show_check(ui, chosen, only_selected, actions),
            Tool::Buffer => self.show_buffer(ui),
            Tool::Dissolve => {
                self.choose_columns(ui, chosen, "Features with the same values of:");
                note(ui, "With none chosen, all become one.");
                Ok(Recipe::Dissolve(columns_of(chosen, &self.by)))
            }
            Tool::Hull => self.show_hull(ui, chosen),
            Tool::Centroids => {
                ui.checkbox(&mut self.inside, "Inside each shape")
                    .on_hover_text("The middle of a curved shape can lie outside it: this puts the point on the shape");
                Ok(Recipe::Centroids {
                    inside: self.inside,
                })
            }
            Tool::Simplify => {
                let hint = "How far a line may move, in metres for a layer in longitudes and latitudes, otherwise in the units of its coordinate system";
                field(ui, "Tolerance:", &mut self.tolerance, "", hint);
                positive(&self.tolerance, "The tolerance").map(Recipe::Simplify)
            }
            Tool::Densify => {
                let hint = "In metres for a layer in longitudes and latitudes, otherwise in the units of its coordinate system";
                field(ui, "Longest edge:", &mut self.longest, "", hint);
                positive(&self.longest, "The longest edge").map(Recipe::Densify)
            }
            Tool::Outlines => Ok(Recipe::Outlines),
            Tool::Polygons => Ok(Recipe::Polygons),
            Tool::Parts => Ok(Recipe::Parts),
            Tool::Fix => Ok(Recipe::Fix),
        };
        ui.separator();
        if let Some(progress) = making {
            note(ui, "Making shapes");
            ui.horizontal(|ui| {
                let stop = egui::Button::new("Stop making shapes").small();
                if ui.add_enabled(!progress.is_stopping(), stop).clicked() {
                    progress.stop();
                }
                ui.add(egui::ProgressBar::new(progress.done()).show_percentage());
            });
            return;
        }
        match recipe {
            Ok(recipe) => {
                #[cfg(test)]
                {
                    self.offered = Some((chosen.layer, recipe.clone(), only_selected));
                }
                if ui.button("Make a new file").clicked() {
                    actions.push(Action::MakeShapes(chosen.layer, recipe, only_selected));
                }
            }
            Err(problem) => warning(ui, &problem),
        }
    }

    fn show_buffer(&mut self, ui: &mut Ui) -> Result<Recipe, String> {
        let hint = "In metres for a layer in longitudes and latitudes, otherwise in the units of its coordinate system. A negative distance shrinks polygons";
        field(ui, "Distance:", &mut self.distance, "", hint);
        let ends = |ends| match ends {
            Ends::Round => "round",
            Ends::Square => "square",
            Ends::Flat => "flat",
        };
        choice(ui, "Ends of lines:", ends(self.ends), |ui| {
            for kind in [Ends::Round, Ends::Square, Ends::Flat] {
                ui.selectable_value(&mut self.ends, kind, ends(kind));
            }
        });
        let corners = |corners| match corners {
            Corners::Round => "round",
            Corners::Mitred => "sharp",
            Corners::Bevelled => "cut off",
        };
        choice(ui, "Corners:", corners(self.corners), |ui| {
            for kind in [Corners::Round, Corners::Mitred, Corners::Bevelled] {
                ui.selectable_value(&mut self.corners, kind, corners(kind));
            }
        });
        ui.checkbox(&mut self.dissolve, "Join the polygons that overlap");
        let distance = number(&self.distance, "The distance")?;
        if distance == 0.0 {
            return Err("The distance cannot be 0.".into());
        }
        Ok(Recipe::Buffer(Buffering {
            distance,
            ends: self.ends,
            corners: self.corners,
            dissolve: self.dissolve,
        }))
    }

    fn show_hull(&mut self, ui: &mut Ui, chosen: &FeatureLayer) -> Result<Recipe, String> {
        ui.checkbox(&mut self.concave, "Concave, closer to the features");
        if self.concave {
            let hint = "2 makes a tight hull, a smaller number a tighter one, and a larger one a hull nearer to the convex one";
            field(ui, "Concavity:", &mut self.concavity, "", hint);
        }
        ui.checkbox(&mut self.each, "Around each feature");
        if !self.each {
            self.choose_columns(ui, chosen, "Around the features with the same values of:");
            note(ui, "With none chosen, one hull goes around all.");
        }
        let hull = match self.concave {
            true => Hull::Concave(positive(&self.concavity, "The concavity")?),
            false => Hull::Convex,
        };
        let grouping = match (self.each, columns_of(chosen, &self.by)) {
            (true, _) => Grouping::Each,
            (false, by) if by.is_empty() => Grouping::All,
            (false, by) => Grouping::By(by),
        };
        Ok(Recipe::Hull(hull, grouping))
    }

    /// A box for each column of the layer.
    fn choose_columns(&mut self, ui: &mut Ui, chosen: &FeatureLayer, label: &str) {
        let columns = &chosen.features.info().columns;
        if columns.is_empty() {
            return;
        }
        ui.label(label);
        for column in columns {
            let mut is_chosen = self.by.contains(&column.name);
            if ui.checkbox(&mut is_chosen, &column.name).changed() {
                match is_chosen {
                    true => self.by.push(column.name.clone()),
                    false => self.by.retain(|name| *name != column.name),
                }
            }
        }
    }

    fn show_check(
        &mut self,
        ui: &mut Ui,
        chosen: &FeatureLayer,
        only_selected: bool,
        actions: &mut Vec<Action>,
    ) {
        if let Some(Checking { progress, .. }) = &self.checking {
            ui.horizontal(|ui| {
                let stop = egui::Button::new("Stop the check").small();
                if ui.add_enabled(!progress.is_stopping(), stop).clicked() {
                    progress.stop();
                }
                ui.add(egui::ProgressBar::new(progress.done()).show_percentage());
            });
            return;
        }
        if ui.button("Check").clicked() {
            actions.push(Action::CheckShapes(chosen.layer, only_selected));
        }
        let Some(checked) = &self.checked else {
            return;
        };
        if checked.layer != chosen.layer || !Arc::ptr_eq(&checked.features, &chosen.features) {
            return;
        }
        match &checked.found {
            Err(problem) => warning(ui, problem),
            Ok(found) if found.is_empty() => note(ui, "No problems found."),
            Ok(found) => {
                let count = match found.len() {
                    1 => "1 feature has a problem".to_owned(),
                    count => format!("{count} features have problems"),
                };
                note(
                    ui,
                    &format!("{count}. A click selects the feature and shows it."),
                );
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for problem in found.iter().take(MOST_LISTED) {
                            let text = format!("Feature {}: {}", problem.feature, problem.problem);
                            if ui.link(text).clicked() {
                                actions.push(Action::ShowFeature(chosen.layer, problem.feature));
                            }
                        }
                        if found.len() > MOST_LISTED {
                            note(ui, &format!("And {} more.", found.len() - MOST_LISTED));
                        }
                    });
            }
        }
    }

    /// Checks the shapes of a layer, or of those of its features among `rows`, in the background.
    pub fn check(
        &mut self,
        context: &egui::Context,
        layer: LayerId,
        features: Arc<Features>,
        rows: Option<Vec<usize>>,
    ) {
        self.stop();
        let progress = Progress::default();
        let reporting = progress.clone();
        let checked = features.clone();
        let job = Job::start(context, move || {
            let found = checked.check_shapes(rows.as_deref(), &mut |done| reporting.report(done));
            found.map_err(|error| super::table::sentence(&error.to_string()))
        });
        self.checking = Some(Checking {
            layer,
            features,
            progress,
            job,
        });
    }

    /// The layer is gone, or its features have changed.
    pub fn forget(&mut self, layer: LayerId) {
        if self.checked.as_ref().is_some_and(|it| it.layer == layer) {
            self.checked = None;
        }
    }
}

/// The layers of the map with features, from the top down, hidden or not.
pub fn feature_layers(map: &Map, vectors: &HashMap<LayerId, VectorShown>) -> Vec<FeatureLayer> {
    let layers = map.layers().iter().filter_map(|layer| {
        let LayerData::Vector(_) = &layer.data else {
            return None;
        };
        let shown = vectors.get(&layer.id())?;
        Some(FeatureLayer {
            layer: layer.id(),
            name: layer.name.clone(),
            features: shown.features.clone(),
            selected: shown.selected.len(),
        })
    });
    layers.collect()
}

/// The columns named, counted from 0, in the order of the layer.
fn columns_of(chosen: &FeatureLayer, names: &[String]) -> Vec<usize> {
    let features = &chosen.features;
    let mut columns: Vec<usize> = (names.iter())
        .filter_map(|name| features.column_named(name))
        .collect();
    columns.sort_unstable();
    columns
}

fn number(text: &str, what: &str) -> Result<f64, String> {
    match text.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => Ok(number),
        _ if text.trim().is_empty() => Err(format!("{what} is needed.")),
        _ => Err(format!("{what} has to be a number.")),
    }
}

fn positive(text: &str, what: &str) -> Result<f64, String> {
    match number(text, what)? {
        number if number > 0.0 => Ok(number),
        _ => Err(format!("{what} has to be more than 0.")),
    }
}
