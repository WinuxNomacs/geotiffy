//! Edits to the values and columns of the features of a vector layer, made in the panel "Table". They show in the table and on
//! the map at once, and get into the file when the user saves them.

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Key, Modifiers};
use geotiffy_core::{
    Features, LayerData, LayerId, PointTable, TableReading, VectorEdit, VectorEditing,
};

use super::jobs::{Job, Progress};
use super::layers::Action;
use super::table::sentence;
use super::{App, TABLE};

/// A step of the edits to the features of a layer.
#[derive(Debug, Clone, PartialEq)]
pub enum FeatureStep {
    Edit(VectorEdit),
    Undo,
    Redo,
    Save,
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
    /// What the last step did, or why it failed.
    pub said: Option<Result<String, String>>,
}

struct Working {
    saves: bool,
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
            said: None,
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
        self.has_unsaved() || self.working.as_ref().is_some_and(|working| !working.saves)
    }

    /// What the panel with the layers says about the layer.
    pub fn mark(&self) -> Option<&'static str> {
        self.has_unsaved().then_some("Edited, and not saved yet.")
    }

    /// Takes a step, unless another one is being taken.
    pub fn start(&mut self, context: &egui::Context, step: FeatureStep) {
        if self.working.is_some() {
            return;
        }
        let Some(mut editing) = self.editing.take() else {
            return;
        };
        self.said = None;
        let saves = step == FeatureStep::Save;
        let progress = Progress::default();
        let watched = progress.clone();
        let job = Job::start(context, move || {
            let outcome = take(&mut editing, step, &watched);
            Worked { editing, outcome }
        });
        self.working = Some(Working {
            saves,
            progress,
            job,
        });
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
                match outcome {
                    Ok(outcome) => {
                        self.said = outcome.said.clone().map(Ok);
                        Some(outcome)
                    }
                    Err(problem) => {
                        self.said = Some(Err(problem));
                        None
                    }
                }
            }
            // The edits went with the thread. What the table shows is what they were.
            Some(None) => {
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
        let Some(shown) = self.vectors.get_mut(&layer) else {
            return;
        };
        if shown.edits.is_none() {
            shown.edits = Some(FeatureEdits::new(&shown.features));
        }
        self.table.choose(layer);
        self.panels[TABLE].is_open = true;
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
            let is_done = !edits.is_working();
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

    /// The keys for the layer whose features are edited in the panel "Table".
    pub(super) fn feature_editing_key(&self, context: &egui::Context) -> Option<Action> {
        if !self.panels_open[TABLE] || self.question.is_some() {
            return None;
        }
        let layer = self.table.layer?;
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
