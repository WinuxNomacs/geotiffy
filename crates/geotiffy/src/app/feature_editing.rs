//! Edits to the values and columns of the features of a vector layer, made in the panel "Table". They show in the table and on
//! the map at once, and get into the file when the user saves them.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Key, Modifiers, Ui};
use geotiffy_core::{
    Crs, FeatureCorner, Features, LayerData, LayerId, PlacedRaster, PointTable, TableReading,
    VectorEdit, VectorEditing,
};

use super::canvas::{redo_shortcut, shortcut};
use super::files::LayerFile;
use super::jobs::{Job, Progress};
use super::layers::Action;
use super::table::sentence;
use super::{App, EDIT, TABLE};

/// A step of the edits to the features of a layer.
#[derive(Debug, Clone)]
pub enum FeatureStep {
    Edit(VectorEdit),
    /// An edit of shapes on the map, and the features selected once it is made, by their number then. New ones are selected
    /// whatever this says.
    Shapes {
        edit: VectorEdit,
        select: Vec<usize>,
        ground: Option<Box<Ground>>,
    },
    Undo,
    Redo,
    Save,
}

/// Where the corners of new features take their heights from: a raster under them, at their places on the map, in the
/// order of the corners of the edit. For a corner moved over the ground of the 3D view, its one place.
#[derive(Clone)]
pub struct Ground {
    pub file: LayerFile,
    pub map: Option<Crs>,
    pub band: usize,
    pub places: Vec<(f64, f64)>,
    /// Where a corner was moved to, in the coordinates of the file: the corners of the feature reshaped there take the
    /// height, which are both ends of a closed ring.
    pub moved: Option<(f64, f64)>,
}

impl std::fmt::Debug for Ground {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Ground of {}", self.file.path().display())
    }
}

/// The corners of the new features of an edit, in order.
fn new_corners(edit: &mut VectorEdit) -> impl Iterator<Item = &mut FeatureCorner> {
    let features = match edit {
        VectorEdit::Add { features } => &mut features[..],
        _ => &mut [],
    };
    (features.iter_mut())
        .flat_map(|feature| &mut feature.shapes)
        .flat_map(|shape| &mut shape.rings)
        .flatten()
}

/// The corners of a feature reshaped at a place, in the coordinates of the file.
fn corners_at(edit: &mut VectorEdit, at: (f64, f64)) -> impl Iterator<Item = &mut FeatureCorner> {
    let features = match edit {
        VectorEdit::Reshape { features } => &mut features[..],
        _ => &mut [],
    };
    (features.iter_mut())
        .flat_map(|(_, shapes)| shapes)
        .flat_map(|shape| &mut shape.rings)
        .flatten()
        .filter(move |corner| (corner.x, corner.y) == at)
}

/// Gives the corners of new features, or the one moved, the heights of the ground under them, where it has one.
fn lay_on(edit: &mut VectorEdit, ground: &Ground) -> Result<(), String> {
    let (_in_use, raster) = ground.file.open()?;
    let placed =
        PlacedRaster::new(raster, ground.map.as_ref()).map_err(|error| error.to_string())?;
    let heights = (placed.values_at_places(&ground.places, ground.band))
        .map_err(|error| error.to_string())?
        .values;
    if let Some(at) = ground.moved {
        let height = heights.first().copied().flatten().unwrap_or(f64::NAN);
        for corner in corners_at(edit, at) {
            corner.height = height;
        }
        return Ok(());
    }
    for (corner, height) in new_corners(edit).zip(heights) {
        corner.height = height.unwrap_or(f64::NAN);
    }
    Ok(())
}

/// What can be done with the edits, as it was after the last step.
#[derive(Debug, Clone, Copy, Default)]
struct Known {
    can_undo: bool,
    can_redo: bool,
    has_unsaved: bool,
}

impl Known {
    fn of(editing: &VectorEditing) -> Self {
        Known {
            can_undo: editing.can_undo(),
            can_redo: editing.can_redo(),
            has_unsaved: editing.has_unsaved(),
        }
    }
}

/// The edits to the features of one layer, from "Edit" until they are given up.
pub struct FeatureEdits {
    /// Away while a thread works with it.
    editing: Option<Box<VectorEditing>>,
    known: Known,
    /// Why the edits cannot get into the file, when they cannot.
    not_into_file: Option<String>,
    working: Option<Working>,
    /// Steps to take after the one being taken.
    waiting: VecDeque<FeatureStep>,
    /// What the last step did, or why it failed.
    pub said: Option<Result<String, String>>,
    /// What to say too once the step being taken has been taken.
    note: Option<String>,
}

/// The "Editing:" row of the panels "Table" and "Edit": undo, redo, save and stop.
pub fn show_steps(ui: &mut Ui, layer: LayerId, edits: &FeatureEdits, actions: &mut Vec<Action>) {
    let step = |step| Action::EditFeatures(layer, step);
    let context = ui.ctx().clone();
    let keys = |key| shortcut(&context, Modifiers::COMMAND, key);
    ui.horizontal_wrapped(|ui| {
        ui.label("Editing:");
        let undo = ui
            .add_enabled(edits.can_undo(), egui::Button::new("Undo"))
            .on_hover_text(format!("Take the last edit back ({})", keys(Key::Z)));
        if undo.clicked() {
            actions.push(step(FeatureStep::Undo));
        }
        let redo = ui
            .add_enabled(edits.can_redo(), egui::Button::new("Redo"))
            .on_hover_text(format!(
                "Make the edit again that was taken back ({})",
                redo_shortcut(&context)
            ));
        if redo.clicked() {
            actions.push(step(FeatureStep::Redo));
        }
        let save = ui.add_enabled(edits.can_save(), egui::Button::new("Save"));
        let save = match edits.why_not_into_file() {
            Some(why) => save.on_disabled_hover_text(format!(
                "{why}. \"Save as\" in the menu of the layer writes a new file."
            )),
            None => save
                .on_hover_text(format!("Write the edits into the file ({})", keys(Key::S)))
                .on_disabled_hover_text("Nothing to save yet, or an edit is still being made."),
        };
        if save.clicked() {
            actions.push(step(FeatureStep::Save));
        }
        let done = ui
            .add_enabled(
                !edits.is_at_risk() || edits.is_lost(),
                egui::Button::new("Done"),
            )
            .on_hover_text("Stop editing")
            .on_disabled_hover_text("Save the edits, or take them back, first.");
        if done.clicked() {
            actions.push(Action::StopEditingFeatures(layer));
        }
        if edits.is_working() {
            ui.spinner();
        }
    });
}

struct Working {
    saves: bool,
    /// Whether columns can have other numbers after it.
    moves_columns: bool,
    progress: Progress,
    job: Job<Worked>,
}

struct Worked {
    editing: Box<VectorEditing>,
    outcome: Result<Outcome, String>,
}

/// What a step came to.
#[derive(Default)]
pub struct Outcome {
    said: Option<String>,
    /// The features as they are now, when they changed.
    pub features: Option<Arc<Features>>,
    /// How a table is read from now on: when it was saved, the columns of its place may have moved.
    pub table: Option<TableReading>,
    pub is_saved: bool,
    /// The features to select now, when the step says.
    pub select: Option<Vec<usize>>,
}

impl FeatureEdits {
    pub fn new(features: &Features) -> Self {
        let editing = VectorEditing::new(features);
        let not_into_file = (editing.can_save().err()).map(|error| sentence(&error.to_string()));
        FeatureEdits {
            known: Known::of(&editing),
            editing: Some(Box::new(editing)),
            not_into_file,
            working: None,
            waiting: VecDeque::new(),
            said: None,
            note: None,
        }
    }

    pub fn is_working(&self) -> bool {
        self.working.is_some()
    }

    pub fn is_saving(&self) -> bool {
        self.working.as_ref().is_some_and(|working| working.saves)
    }

    pub fn can_undo(&self) -> bool {
        self.known.can_undo && !self.is_working()
    }

    pub fn can_redo(&self) -> bool {
        self.known.can_redo && !self.is_working()
    }

    pub fn has_unsaved(&self) -> bool {
        self.known.has_unsaved
    }

    /// Whether the edits can get into the file now.
    pub fn can_save(&self) -> bool {
        self.has_unsaved() && !self.is_working() && self.not_into_file.is_none()
    }

    /// Why the edits cannot get into the file at all.
    pub fn why_not_into_file(&self) -> Option<&str> {
        self.not_into_file.as_deref()
    }

    /// Whether edits would be lost with the layer.
    pub fn is_at_risk(&self) -> bool {
        self.has_unsaved()
            || !self.waiting.is_empty()
            || self.working.as_ref().is_some_and(|working| !working.saves)
    }

    /// What the panel with the layers says about the layer.
    pub fn mark(&self) -> Option<&'static str> {
        self.has_unsaved().then_some("Edited, and not saved yet.")
    }

    /// Takes a step. While another one is being taken, it comes after it when it still means the same then: features have
    /// their numbers after a save, and new features need none. Columns have others after one was removed or came back.
    pub fn start(&mut self, context: &egui::Context, step: FeatureStep) {
        if let Some(working) = &self.working {
            let edit = match &step {
                FeatureStep::Edit(edit) | FeatureStep::Shapes { edit, .. } => Some(edit),
                _ => None,
            };
            match edit {
                Some(VectorEdit::Add { features })
                    if !working.moves_columns || features.iter().all(|it| it.values.is_empty()) =>
                {
                    self.waiting.push_back(step)
                }
                Some(_) if working.saves && self.waiting.is_empty() => self.waiting.push_back(step),
                Some(_) => {
                    self.note = Some("An edit made meanwhile was not taken: make it again.".into())
                }
                None if matches!(step, FeatureStep::Save) && !working.saves => {
                    self.waiting.push_back(step)
                }
                None => {}
            }
            return;
        }
        let Some(mut editing) = self.editing.take() else {
            return;
        };
        self.said = None;
        let saves = matches!(step, FeatureStep::Save);
        let moves_columns = matches!(
            step,
            FeatureStep::Edit(VectorEdit::RemoveColumn { .. })
                | FeatureStep::Undo
                | FeatureStep::Redo
        );
        let progress = Progress::default();
        let watched = progress.clone();
        let job = Job::start(context, move || {
            let outcome = take(&mut editing, step, &watched);
            Worked { editing, outcome }
        });
        self.working = Some(Working {
            saves,
            moves_columns,
            progress,
            job,
        });
    }

    /// Says this too, once the step being taken has been taken.
    pub fn note_after(&mut self, note: String) {
        self.note = Some(note);
    }

    /// Takes in what a step came to, when it is done. `None` while there is nothing new.
    pub fn receive(&mut self, context: &egui::Context) -> Option<Outcome> {
        let working = self.working.take()?;
        match working.job.result() {
            None => {
                context.request_repaint_after(Duration::from_millis(100));
                self.working = Some(working);
                None
            }
            Some(Some(Worked { editing, outcome })) => {
                self.known = Known::of(&editing);
                self.editing = Some(editing);
                let outcome = match outcome {
                    Ok(outcome) => {
                        let said = match (outcome.said.clone(), self.note.take()) {
                            (Some(said), Some(note)) => Some(format!("{said} {note}")),
                            (said, note) => said.or(note),
                        };
                        self.said = said.map(Ok);
                        Some(outcome)
                    }
                    Err(problem) => {
                        self.note = None;
                        self.said = Some(Err(problem));
                        None
                    }
                };
                if let Some(step) = self.waiting.pop_front() {
                    let said = self.said.take();
                    self.start(context, step);
                    self.said = said;
                }
                outcome
            }
            // The edits went with the thread. What the table shows is what they were.
            Some(None) => {
                self.waiting.clear();
                self.known = Known::default();
                self.said = Some(Err(
                    "The edits stopped unexpectedly, and are lost. Choose \"Done\", then \"Edit\" to begin again.".into(),
                ));
                None
            }
        }
    }

    /// Whether the edits are gone, since the thread that had them stopped unexpectedly.
    pub fn is_lost(&self) -> bool {
        self.editing.is_none() && self.working.is_none()
    }

    /// Stops a save that is under way. The file stays as it was.
    pub fn stop(&self) {
        if let Some(working) = &self.working {
            working.progress.stop();
        }
    }
}

/// Takes a step of the edits, in a thread of its own.
fn take(
    editing: &mut VectorEditing,
    step: FeatureStep,
    progress: &Progress,
) -> Result<Outcome, String> {
    let wrong = |error: geotiffy_core::Error| sentence(&error.to_string());
    let now = |editing: &VectorEditing| Some(Arc::new(editing.features().clone()));
    match step {
        FeatureStep::Shapes {
            mut edit,
            select,
            ground,
        } => {
            // Without the ground, new corners have no heights, and a moved one keeps its own.
            let is_moved = ground.as_ref().is_some_and(|ground| ground.moved.is_some());
            let laid = ground.map(|ground| lay_on(&mut edit, &ground));
            let before = editing.features().len();
            let edited = editing.edit(&edit).map_err(wrong)?;
            let select = match &edit {
                VectorEdit::Add { .. } => (before..editing.features().len()).collect(),
                _ => select,
            };
            let said = match laid {
                Some(Err(problem)) => Some(format!(
                    "{}: the ground cannot be read: {}.",
                    match is_moved {
                        true => "The corner keeps its height",
                        false => "The new corners have no heights",
                    },
                    sentence(&problem)
                )),
                _ => None,
            };
            Ok(Outcome {
                said,
                features: edited.is_different.then(|| now(editing)).flatten(),
                select: edited.is_different.then_some(select),
                ..Outcome::default()
            })
        }
        FeatureStep::Edit(edit) => {
            let edited = editing.edit(&edit).map_err(wrong)?;
            let mut said = match &edit {
                VectorEdit::Calculate { column, .. } => Some(format!(
                    "{} set in \"{column}\".",
                    features_count(edited.changed)
                )),
                _ => None,
            };
            if edited.rounded > 0 {
                let rounded = match edited.rounded {
                    1 => "1 number was rounded to a whole number.".to_owned(),
                    count => format!("{count} numbers were rounded to whole numbers."),
                };
                said = Some(match said {
                    Some(said) => format!("{said} {rounded}"),
                    None => rounded,
                });
            }
            Ok(Outcome {
                said,
                features: edited.is_different.then(|| now(editing)).flatten(),
                ..Outcome::default()
            })
        }
        FeatureStep::Undo | FeatureStep::Redo => {
            let has_moved = match step {
                FeatureStep::Undo => editing.undo(),
                _ => editing.redo(),
            };
            Ok(Outcome {
                features: has_moved.then(|| now(editing)).flatten(),
                ..Outcome::default()
            })
        }
        FeatureStep::Save => {
            let lost = editing.not_kept().map_err(wrong)?;
            editing
                .save(&mut |done| progress.report(done))
                .map_err(wrong)?;
            let info = editing.features().info();
            let table = match &info.table {
                Some(layout) => {
                    let read = PointTable::read(&info.path).map_err(wrong)?;
                    Some(read.reading(layout))
                }
                None => None,
            };
            let mut said = format!("Saved {}.", info.path.display());
            for lost in lost {
                said.push(' ');
                said.push_str(&sentence(&lost));
                said.push('.');
            }
            Ok(Outcome {
                said: Some(said),
                features: now(editing),
                table,
                is_saved: true,
                select: None,
            })
        }
    }
}

fn features_count(count: usize) -> String {
    match count {
        1 => "1 feature".to_owned(),
        count => format!("{count} features"),
    }
}

impl App {
    /// Begins to edit the features of a vector layer, in the panel "Table".
    pub(super) fn start_editing_features(&mut self, layer: LayerId) {
        self.begin_feature_edits(layer);
        self.table.choose(layer);
        self.panels[TABLE].is_open = true;
    }

    /// Begins to edit the features of a vector layer, if that has not begun.
    pub(super) fn begin_feature_edits(&mut self, layer: LayerId) {
        if let Some(shown) = self.vectors.get_mut(&layer)
            && shown.edits.is_none()
        {
            shown.edits = Some(FeatureEdits::new(&shown.features));
        }
    }

    /// Stops editing, once nothing would be lost with it.
    pub(super) fn stop_editing_features(&mut self, layer: LayerId) {
        if let Some(shown) = self.vectors.get_mut(&layer)
            && (shown.edits.as_ref()).is_some_and(|edits| !edits.is_at_risk() || edits.is_lost())
        {
            shown.edits = None;
        }
    }

    pub(super) fn edit_features(
        &mut self,
        layer: LayerId,
        step: FeatureStep,
        context: &egui::Context,
    ) {
        let edits = (self.vectors.get_mut(&layer)).and_then(|shown| shown.edits.as_mut());
        if let Some(edits) = edits {
            edits.start(context, step);
        }
    }

    /// Shows the features as each step has left them.
    pub(super) fn receive_feature_edits(&mut self, context: &egui::Context) {
        let layers: Vec<LayerId> = self.vectors.keys().copied().collect();
        for layer in layers {
            let Some(edits) = (self.vectors.get_mut(&layer)).and_then(|it| it.edits.as_mut())
            else {
                continue;
            };
            let was_saving = edits.is_saving();
            let outcome = edits.receive(context);
            let is_done = !edits.is_saving();
            if was_saving && is_done && !outcome.as_ref().is_some_and(|it| it.is_saved) {
                // The panel says why.
                if self.after_saving.take().is_some() {
                    self.table.choose(layer);
                    self.panels[TABLE].is_open = true;
                }
            }
            let Some(outcome) = outcome else {
                continue;
            };
            if let Some(table) = outcome.table
                && let Some(LayerData::Vector(vector)) =
                    self.map.layer_mut(layer).map(|it| &mut it.data)
            {
                vector.table = Some(table);
            }
            if let Some(features) = outcome.features
                && let Some(shown) = self.vectors.get_mut(&layer)
            {
                match outcome.select {
                    Some(rows) => shown.selected.set(rows, features.len()),
                    None => shown.selected.keep_within(features.len()),
                }
                shown.features = features;
                // What was summed up inside its polygons may name its columns.
                self.analysing.forget(layer);
                self.place_vector_again(layer, context);
            }
        }
    }

    pub(super) fn is_saving_features(&self) -> bool {
        (self.vectors.values())
            .any(|shown| shown.edits.as_ref().is_some_and(FeatureEdits::is_saving))
    }

    /// Whether the features of a layer have edits that would be lost with it.
    pub(super) fn features_at_risk(&self, layer: LayerId) -> bool {
        (self.vectors.get(&layer))
            .and_then(|shown| shown.edits.as_ref())
            .is_some_and(FeatureEdits::is_at_risk)
    }

    pub(super) fn can_save_features(&self, layer: LayerId) -> bool {
        (self.vectors.get(&layer))
            .and_then(|shown| shown.edits.as_ref())
            .is_some_and(FeatureEdits::can_save)
    }

    /// Gives up the edits of the features of a layer.
    pub(super) fn give_up_feature_edits(&mut self, layer: LayerId) {
        if let Some(shown) = self.vectors.get_mut(&layer)
            && let Some(edits) = shown.edits.take()
        {
            edits.stop();
        }
    }

    /// The keys for the layer whose features are edited in the panel "Edit", or else in the panel "Table".
    pub(super) fn feature_editing_key(&self, context: &egui::Context) -> Option<Action> {
        if self.question.is_some() {
            return None;
        }
        let in_editor = (self.panels_open[EDIT])
            .then(|| self.editing.features())
            .flatten();
        let in_table = (self.panels_open[TABLE])
            .then_some(self.table.layer)
            .flatten();
        let with_edits =
            |layer: &LayerId| (self.vectors.get(layer)).is_some_and(|shown| shown.edits.is_some());
        let layer = in_editor.filter(with_edits).or(in_table)?;
        let edits = self.vectors.get(&layer)?.edits.as_ref()?;
        let is_typing = context.memory(|memory| memory.focused().is_some());
        let redo = Modifiers::COMMAND | Modifiers::SHIFT;
        let pressed = |keys, key| context.input_mut(|input| input.consume_key(keys, key));
        let step = if pressed(Modifiers::COMMAND, Key::S) {
            edits.can_save().then_some(FeatureStep::Save)
        } else if is_typing {
            // There they take back what was typed.
            None
        } else if pressed(redo, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            edits.can_redo().then_some(FeatureStep::Redo)
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            edits.can_undo().then_some(FeatureStep::Undo)
        } else {
            None
        };
        Some(Action::EditFeatures(layer, step?))
    }
}
