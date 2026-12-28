//! The panel to change a layer in: its pixels, and what its file says about itself. Edits show on the map at once, and get
//! into the file when the user saves them.

mod about;
pub mod shapes;
mod window;
mod work;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui::{self, Key, Modifiers, Ui};

use super::canvas::shortcut;
use geotiffy_core::{
    Change, Crs, Cut, Edit, Editing, LayerId, Level, MOST_ROUNDS, RasterInfo, Saving, Spot,
    WIDEST_KEEPING_EDGES,
};

use super::jobs::Opened;
use super::layers::{Action, PolygonsFor, note, warning};
use super::making::{
    USUAL_SMOOTHING, field, radius_of_smoothing, sized_field, smoothing_of_filled,
};
use super::measuring::{Kind, Measuring};
use super::panels::name_field;
use super::polygon_choice::{PolygonChoice, PolygonLayer, Polygons};
use super::sizes::{self, Differences, Typed};
use super::sources::{Candidate, Pick};
use super::styling::{band_name, choice, steady};
use about::About;
pub use work::{Found, Place, Step};
use work::{Known, Outcome, Working};

/// The most spikes that are marked on the map. Of more, one in so many is.
const MOST_MARKS: usize = 5000;

/// Which pixels are changed.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Where {
    Pixel,
    Rectangle,
    Outline,
    LayerPolygons,
    Polygons,
    Marked,
    Brush,
    Everything,
}

impl Where {
    const ALL: [Where; 8] = [
        Where::Pixel,
        Where::Rectangle,
        Where::Outline,
        Where::LayerPolygons,
        Where::Polygons,
        Where::Marked,
        Where::Brush,
        Where::Everything,
    ];

    fn name(self) -> &'static str {
        match self {
            Where::Pixel => "The pixel that you click",
            Where::Rectangle => "A drawn rectangle",
            Where::Outline => "A drawn outline",
            Where::LayerPolygons => "The polygons of a layer",
            Where::Polygons => "The polygons of a file",
            Where::Marked => "The pixels another layer marks",
            Where::Brush => "A brush",
            Where::Everything => "Everything",
        }
    }

    fn drawn(self) -> Option<Kind> {
        match self {
            Where::Rectangle => Some(Kind::Rectangle),
            Where::Outline => Some(Kind::Area),
            _ => None,
        }
    }
}

/// What the chosen pixels become.
#[derive(Debug, Clone, Copy, PartialEq)]
enum How {
    Value,
    NoData,
    Fill,
    Raise,
    Multiply,
    Smooth,
    KeepEdges,
    Level,
    Copy,
    Spikes,
}

impl How {
    const ALL: [How; 10] = [
        How::Value,
        How::NoData,
        How::Fill,
        How::Spikes,
        How::Level,
        How::Copy,
        How::Raise,
        How::Multiply,
        How::Smooth,
        How::KeepEdges,
    ];

    fn name(self) -> &'static str {
        match self {
            How::Value => "Set to a value",
            How::NoData => "Set to no data",
            How::Fill => "Filled from around them",
            How::Raise => "Raised or lowered",
            How::Multiply => "Multiplied",
            How::Smooth => "Smoothed",
            How::KeepEdges => "Smoothed, keeping edges",
            How::Level => "Levelled to the ground around",
            How::Copy => "Copied from another layer",
            How::Spikes => "Spikes filled from around",
        }
    }

    /// The label of the number that each band gets, and what it means.
    fn number(self) -> Option<(&'static str, &'static str)> {
        match self {
            How::Value => Some((
                "Value:",
                "As a click on the map shows it, with the scale and the offset of the band",
            )),
            How::Raise => Some((
                "Add:",
                "Added to what a click on the map shows. Below 0 lowers the pixels",
            )),
            How::Multiply => Some((
                "Multiply by:",
                "What a click on the map shows is multiplied by it",
            )),
            How::NoData
            | How::Fill
            | How::Smooth
            | How::KeepEdges
            | How::Level
            | How::Copy
            | How::Spikes => None,
        }
    }
}

/// What a stroke on the map changes, when the brush is chosen and can paint.
#[derive(Clone)]
pub struct Brush {
    pub layer: LayerId,
    /// In pixels of the layer's file.
    pub radius: f64,
    bands: Vec<usize>,
    change: Change,
}

impl Brush {
    /// `width` is in pixels of the layer's file.
    pub fn new(layer: LayerId, width: f64, bands: Vec<usize>, change: Change) -> Brush {
        Brush {
            layer,
            radius: width / 2.0,
            bands,
            change,
        }
    }

    /// The edit of a stroke along `line`, in the coordinates of the map.
    pub fn edit(&self, line: Vec<(f64, f64)>, map: Option<Crs>) -> Edit {
        Edit {
            spot: Spot::Stroke {
                line,
                crs: map,
                radius: self.radius,
            },
            bands: self.bands.clone(),
            change: self.change.clone(),
        }
    }
}

/// The edits to one layer.
#[derive(Default)]
struct Edits {
    /// Away while a thread works with it.
    editing: Option<Box<Editing>>,
    known: Option<Known>,
    saving: Option<Saving>,
    working: Option<Working>,
    /// What the last step did, or why it failed.
    said: Option<Result<String, String>>,
    about: Option<About>,
    /// The spikes found last, while the panel asks for the same.
    found: Option<Found>,
    /// They are in another file, so that nothing is lost without them.
    is_kept: bool,
    /// The file is not the one that it was when editing began.
    was_saved: bool,
}

impl Edits {
    /// Whether something can be taken back or made again, or is about to.
    fn has_steps(&self) -> bool {
        let has_steps = |known: &Known| known.can_undo || known.can_redo;
        self.known.as_ref().is_some_and(has_steps)
            || self.working.as_ref().is_some_and(|working| !working.begins)
    }

    fn has_unsaved(&self) -> bool {
        self.known.as_ref().is_some_and(|known| known.has_unsaved)
    }
}

/// What became of a step.
pub struct Finished {
    pub layer: LayerId,
    pub opened: Option<Opened>,
    /// A new file that holds the edits too.
    pub saved_as: Option<std::path::PathBuf>,
    /// The file was replaced.
    pub is_saved: bool,
    /// It was to write a file.
    pub saves: bool,
    /// The threads that draw have been told to close the file.
    pub was_closed: bool,
}

pub struct Editor {
    pick: Pick,
    /// The vector layer whose features the panel is about, in place of a raster.
    features: Option<LayerId>,
    /// The tools for the shapes of features.
    pub shapes: shapes::ShapeTools,
    place: Where,
    /// What is drawn on the map to be changed.
    pub drawing: Option<Measuring>,
    polygons: PolygonChoice,
    /// The layer that the values are for.
    layer: Option<LayerId>,
    how: How,
    /// For each band whether it changes, and the number it gets.
    values: Vec<(bool, String)>,
    /// For filling: whether only pixels without data change, and how far data may lie.
    only_gaps: bool,
    distance: String,
    /// Whether what is filled is smoothed, and how widely, in pixels.
    smoothing: (bool, usize),
    /// Of smoothing, in pixels.
    radius: usize,
    /// How levelling takes the ground around.
    level: Level,
    /// The layer copied from, and its band.
    copy: Pick,
    /// The layer that marks the pixels that change.
    marks: Pick,
    meets_edge: bool,
    /// Its file and the bands to copy, or what is missing.
    copying: Result<(PathBuf, Vec<usize>), &'static str>,
    /// For spikes: how far around the median is taken, and how far they stand out from it, in the unit of the band that is chosen.
    within: Typed,
    by: Typed,
    band_unit: (Option<String>, bool),
    /// For smoothing that keeps edges: their angle in degrees, how far around in pixels, the rounds, and the most a height may
    /// change.
    edges: String,
    keeping_within: usize,
    rounds: usize,
    at_most: String,
    /// The width of the brush, in pixels of the file.
    size: f64,
    brush: Option<Brush>,
    /// The brush of a job in the panel "Job", which paints although this panel is closed.
    lent: Option<Brush>,
    /// What the brush is painting, in the coordinates of the map.
    pub stroke: Vec<(f64, f64)>,
    /// Strokes whose edits are not shown yet.
    pub painted: Vec<Vec<(f64, f64)>>,
    /// Steps that wait until the one before them is done, such as strokes painted meanwhile.
    queued: Vec<(LayerId, Step, Place)>,
    keep_old: bool,
    /// Whether saving records how the file was made: the switch in the settings, which the window keeps here too.
    pub record: bool,
    edits: HashMap<LayerId, Edits>,
}

impl Editor {
    pub fn new() -> Self {
        Editor {
            pick: Pick::default(),
            features: None,
            shapes: shapes::ShapeTools::default(),
            place: Where::Pixel,
            drawing: None,
            polygons: PolygonChoice::default(),
            layer: None,
            how: How::Value,
            values: Vec::new(),
            only_gaps: false,
            distance: String::new(),
            smoothing: (false, USUAL_SMOOTHING),
            radius: 3,
            level: Level::Plane,
            copy: Pick::default(),
            marks: Pick::default(),
            meets_edge: false,
            copying: Err("Choose a layer to copy from."),
            within: Typed::default(),
            by: Typed::default(),
            band_unit: (None, false),
            edges: "15".to_owned(),
            keeping_within: 5,
            rounds: 5,
            at_most: String::new(),
            size: 10.0,
            brush: None,
            lent: None,
            stroke: Vec::new(),
            painted: Vec::new(),
            queued: Vec::new(),
            keep_old: false,
            record: false,
            edits: HashMap::new(),
        }
    }

    pub fn choose(&mut self, layer: LayerId) {
        self.pick.layer = Some(layer);
        self.features = None;
        self.shapes.stop();
    }

    /// Has the panel show the tools for the features of a vector layer. What was drawn for a raster goes.
    pub fn choose_features(&mut self, layer: LayerId) {
        if self.features != Some(layer) {
            self.shapes.stop();
        }
        self.features = Some(layer);
        self.drawing = None;
        if self.place == Where::Brush {
            self.place = Where::Pixel;
        }
        (self.brush, self.stroke) = (None, Vec::new());
    }

    /// The vector layer that the panel is about, when it is one.
    pub fn features(&self) -> Option<LayerId> {
        self.features
    }

    /// The raster layer that the panel is about. None while it is about a vector layer.
    pub fn chosen<'a, 'b>(&self, rasters: &'a [Candidate<'b>]) -> Option<&'a Candidate<'b>> {
        match self.features {
            Some(_) => None,
            None => self.pick.chosen(rasters, None),
        }
    }

    /// The polygons whose pixels change.
    pub fn polygons(&mut self) -> &mut PolygonChoice {
        &mut self.polygons
    }

    /// Whether clicks on the map belong to the drawing, or to the brush.
    pub fn is_drawing(&self) -> bool {
        (self.drawing.as_ref()).is_some_and(|drawing| !drawing.is_finished())
            || self.place == Where::Brush
    }

    /// Another tool is used on the map, or the panel is closed. The brush is put down too.
    pub fn stop_drawing(&mut self) {
        self.shapes.stop();
        if (self.drawing.as_ref()).is_some_and(|drawing| !drawing.is_finished()) {
            self.drawing = None;
        }
        if self.place == Where::Brush {
            self.place = Where::Pixel;
            (self.brush, self.stroke) = (None, Vec::new());
            self.painted.clear();
        }
    }

    /// What a stroke on the map would change, if the brush is chosen in the panel or a job and can paint.
    pub fn brush(&self) -> Option<&Brush> {
        let own = self.brush.as_ref().filter(|_| self.place == Where::Brush);
        self.lent.as_ref().or(own)
    }

    pub fn has_lent(&self) -> bool {
        self.lent.is_some()
    }

    /// Lends the brush to a job, or takes it back.
    pub fn lend(&mut self, brush: Option<Brush>) {
        if brush.is_none() && self.lent.is_some() {
            self.stroke.clear();
            self.painted.clear();
        }
        self.lent = brush;
    }

    /// Whether it is known how the layer can be edited, so that steps can be taken.
    pub fn has_begun(&self, layer: LayerId) -> bool {
        self.edits.get(&layer).is_some_and(|it| it.known.is_some())
    }

    /// Whether something is being done with a layer, or waits.
    pub fn is_working(&self, layer: LayerId) -> bool {
        self.edits
            .get(&layer)
            .is_some_and(|it| it.working.is_some())
            || self.queued.iter().any(|(other, ..)| *other == layer)
    }

    /// Nothing is known about the layer yet, not even that it cannot be edited.
    pub fn is_new(&self, layer: LayerId) -> bool {
        !self.edits.contains_key(&layer)
    }

    /// Whether there is something to take back, to make again, or on its way.
    pub fn has_steps(&self, layer: LayerId) -> bool {
        self.edits.get(&layer).is_some_and(Edits::has_steps)
    }

    /// Whether edits would be lost with the layer.
    pub fn is_at_risk(&self, layer: LayerId) -> bool {
        self.edits.get(&layer).is_some_and(|edits| {
            let is_changing = |working: &Working| !working.begins && !working.saves;
            edits.has_unsaved() && !edits.is_kept || edits.working.as_ref().is_some_and(is_changing)
        })
    }

    /// Whether the edits of a layer can get into its own file now.
    pub fn can_save(&self, layer: LayerId) -> bool {
        self.edits.get(&layer).is_some_and(|edits| {
            edits.has_unsaved()
                && edits.editing.is_some()
                && edits.saving.is_some_and(|saving| saving.can_replace)
        })
    }

    pub fn can_undo(&self, layer: LayerId) -> bool {
        self.can(layer, |known| known.can_undo)
    }

    pub fn can_redo(&self, layer: LayerId) -> bool {
        self.can(layer, |known| known.can_redo)
    }

    fn can(&self, layer: LayerId, what: impl Fn(&Known) -> bool) -> bool {
        self.edits
            .get(&layer)
            .is_some_and(|edits| edits.editing.is_some() && edits.known.as_ref().is_some_and(what))
    }

    pub fn is_saving(&self) -> bool {
        (self.edits.values()).any(|edits| edits.working.as_ref().is_some_and(|it| it.saves))
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.queued.is_empty() && (self.edits.values()).all(|edits| edits.working.is_none())
    }

    pub fn saving_step(&self) -> Step {
        Step::Save {
            keep_old: self.keep_old,
            record: self.record,
        }
    }

    /// What the panel with the layers says about one.
    pub fn mark(&self, layer: LayerId) -> Option<&'static str> {
        let edits = self.edits.get(&layer)?;
        edits.has_unsaved().then_some(match edits.is_kept {
            true => "Edited. The edits are saved in another file, not in this one.",
            false => "Edited, and not saved yet.",
        })
    }

    /// Gives the edits of a layer up. Says whether its file has been replaced since editing began.
    pub fn forget(&mut self, layer: LayerId) -> bool {
        let Some(edits) = self.edits.remove(&layer) else {
            return false;
        };
        if let Some(working) = &edits.working {
            working.progress.stop();
        }
        edits.was_saved
    }

    /// The file has changed. Where nothing has been edited, what is known about it is found out again.
    pub fn forget_unedited(&mut self, layer: LayerId) {
        if !self.has_steps(layer) {
            self.forget(layer);
        }
    }

    /// Takes a step, unless another one is being taken. A change then waits until that is done.
    pub fn start(&mut self, context: &egui::Context, layer: LayerId, step: Step, place: Place) {
        let edits = self.edits.entry(layer).or_default();
        if edits.working.is_some() && matches!(step, Step::Change(_)) {
            self.queued.push((layer, step, place));
            return;
        }
        if edits.working.is_some() || edits.editing.is_none() && !matches!(step, Step::Begin) {
            return;
        }
        edits.said = None;
        let editing = edits.editing.take();
        edits.working = Some(Working::start(context, editing, step, place));
    }

    pub fn receive(&mut self, context: &egui::Context) -> Vec<Finished> {
        let mut finished = Vec::new();
        for (&layer, edits) in &mut self.edits {
            let Some(working) = edits.working.take() else {
                continue;
            };
            let done = match working.job.result() {
                None => {
                    // So that the bar moves.
                    context.request_repaint_after(Duration::from_millis(100));
                    edits.working = Some(working);
                    continue;
                }
                Some(Some(done)) => done,
                Some(None) => {
                    // The thread had the edits.
                    edits.known = None;
                    edits.said = Some(Err("This stopped unexpectedly".into()));
                    continue;
                }
            };
            if let Some((editing, known)) = done.editing {
                match &mut edits.about {
                    Some(about) => about.follow(&known.description),
                    None => edits.about = Some(About::new(&known.description)),
                }
                (edits.editing, edits.known) = (Some(editing), Some(known));
            }
            if done.saving.is_some() {
                edits.saving = done.saving;
            }
            let mut result = Finished {
                layer,
                opened: done.opened,
                saved_as: None,
                is_saved: false,
                saves: working.saves,
                was_closed: done.was_closed,
            };
            edits.said = match done.outcome {
                Ok(Outcome::Nothing) => None,
                Ok(Outcome::Changed(text)) => {
                    (edits.is_kept, edits.found) = (false, None);
                    Some(Ok(text))
                }
                Ok(Outcome::Found(found)) => {
                    let text = found_text(found.count);
                    edits.found = Some(found);
                    Some(Ok(text))
                }
                Ok(Outcome::Saved(text)) => {
                    (edits.was_saved, result.is_saved) = (true, true);
                    Some(Ok(text))
                }
                Ok(Outcome::SavedAs(file)) => {
                    edits.is_kept = true;
                    let text = format!("Saved {}.", file.display());
                    result.saved_as = Some(file);
                    Some(Ok(text))
                }
                Err(problem) => Some(Err(problem)),
            };
            finished.push(result);
        }
        // Those that waited for these.
        let queued = std::mem::take(&mut self.queued);
        for (layer, step, place) in queued {
            let is_free = (self.edits.get(&layer))
                .is_some_and(|edits| edits.working.is_none() && edits.editing.is_some());
            let is_first = !self.queued.iter().any(|(other, ..)| *other == layer);
            match is_free && is_first {
                true => self.start(context, layer, step, place),
                false if self.edits.contains_key(&layer) => self.queued.push((layer, step, place)),
                false => {}
            }
        }
        if self.edits.values().all(|edits| edits.working.is_none()) {
            self.painted.clear();
        }
        finished
    }

    /// Stops what is being done, and waits until nothing half-done is left.
    pub fn close(&mut self) {
        self.queued.clear();
        for edits in self.edits.values() {
            if let Some(working) = &edits.working {
                working.progress.stop();
            }
        }
        for edits in self.edits.values() {
            if let Some(working) = &edits.working
                // That has nothing to delete, and the dialog can stay open for long.
                && !working.is_asking.load(Ordering::Relaxed)
            {
                working.job.wait(Duration::from_secs(10));
            }
        }
        self.edits.clear();
    }

    /// `clicked` is the pixel of a layer where the map was clicked last, and `blocked` says why a layer cannot be edited now.
    pub fn show<'a>(
        &mut self,
        ui: &mut Ui,
        rasters: &[Candidate],
        clicked: impl Fn(LayerId) -> Option<(usize, usize)>,
        blocked: impl Fn(LayerId) -> Option<&'a str>,
        (map, polygons): (Option<&Crs>, &[PolygonLayer]),
        actions: &mut Vec<Action>,
    ) {
        // Until the panel shows that it can paint on this layer.
        self.brush = None;
        if rasters.is_empty() {
            ui.weak("No raster layers yet.");
            return;
        }
        // The window shows the list of the layers.
        let Some(raster) = self.pick.chosen(rasters, None) else {
            return;
        };
        self.pick.layer = Some(raster.layer());
        let layer = raster.layer();
        if let Some(reason) = blocked(layer) {
            note(ui, reason);
            return;
        }
        let Some(edits) = self.edits.get(&layer) else {
            ui.spinner();
            return;
        };
        if edits.known.is_none() {
            match &edits.said {
                Some(Err(problem)) => warning(ui, &format!("It cannot be edited: {problem}")),
                _ => {
                    ui.spinner();
                }
            }
            return;
        }
        self.show_saving(ui, layer, actions);
        ui.separator();
        let around = (rasters, map, polygons);
        self.show_pixels(ui, raster, clicked(layer), around, actions);
        ui.separator();
        ui.strong("What the file says");
        let Some(edits) = self.edits.get_mut(&layer) else {
            return;
        };
        let is_possible = edits.editing.is_some();
        if let Some(about) = &mut edits.about
            && let Some((description, change_pixels)) = about.show(ui, is_possible)
        {
            let step = Step::Describe(Box::new(description), change_pixels);
            actions.push(Action::Edit(layer, step));
        }
    }

    /// The middles of the spikes found, on the map, while the panel asks for the edit that found them. One in so many when there
    /// are many.
    pub fn spikes_shown(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        let found = self
            .layer
            .and_then(|layer| self.edits.get(&layer)?.found.as_ref());
        let points = found.map_or(&[][..], |found| &found.points[..]);
        let every = points.len().div_ceil(MOST_MARKS).max(1);
        points.iter().step_by(every).copied()
    }

    /// The buttons for what has been done, and how far the current step is.
    fn show_saving(&mut self, ui: &mut Ui, layer: LayerId, actions: &mut Vec<Action>) {
        let can_save = self.can_save(layer);
        let edits = &self.edits[&layer];
        let is_free = edits.editing.is_some();
        let context = ui.ctx().clone();
        let save_hint = format!(
            "Replaces the file, once the new one is complete and checked ({})",
            shortcut(&context, Modifiers::COMMAND, Key::S)
        );
        ui.horizontal_wrapped(|ui| {
            self.show_undo(ui, layer, actions);
            let mut button = |text: &str, is_possible: bool, hint: &str, action: Action| {
                let button = ui.add_enabled(is_possible, egui::Button::new(text));
                if button.on_hover_text(hint).clicked() {
                    actions.push(action);
                }
            };
            let save = Action::Edit(layer, self.saving_step());
            button("Save", can_save, &save_hint, save);
            let hint = "Writes a new GeoTIFF file with the edits";
            button("Save as", is_free, hint, Action::SaveEditsAs(layer));
        });
        if let Some(saving) = edits.saving {
            if saving.can_replace {
                let hint = "Beside the new one, with .old in its name";
                ui.checkbox(&mut self.keep_old, "Keep the old file")
                    .on_hover_text(hint);
            } else {
                note(
                    ui,
                    "Only GeoTIFF files can be changed. \"Save as\" makes one with the edits.",
                );
            }
            if saving.is_lossy {
                note(
                    ui,
                    "The file is stored as JPEG or WebP: when it is saved, a little detail is lost close to changed pixels.",
                );
            }
            if saving.loses_layout {
                note(
                    ui,
                    "When it is saved, it is not cloud-optimized any more. Export makes one that is.",
                );
            }
        }
        self.show_working(ui, layer);
        if let Some(Ok(text)) = &self.edits[&layer].said {
            note(ui, text);
        }
    }

    /// The buttons "Undo" and "Redo".
    pub fn show_undo(&self, ui: &mut Ui, layer: LayerId, actions: &mut Vec<Action>) {
        let context = ui.ctx().clone();
        let keys = |modifiers, key| shortcut(&context, modifiers, key);
        // On macOS, as other programs there; Ctrl+Y works too.
        let redo = match context.os() {
            egui::os::OperatingSystem::Mac => keys(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z),
            _ => keys(Modifiers::COMMAND, Key::Y),
        };
        let undo = keys(Modifiers::COMMAND, Key::Z);
        let buttons = [
            ("Undo", self.can_undo(layer), undo, Step::Undo),
            ("Redo", self.can_redo(layer), redo, Step::Redo),
        ];
        for (text, is_possible, keys, step) in buttons {
            let button = ui.add_enabled(is_possible, egui::Button::new(text));
            if button.on_hover_text(keys).clicked() {
                actions.push(Action::Edit(layer, step));
            }
        }
    }

    /// How far the current step of a layer is, or why the last one failed.
    pub fn show_working(&self, ui: &mut Ui, layer: LayerId) {
        let Some(edits) = self.edits.get(&layer) else {
            return;
        };
        if let Some(working) = &edits.working {
            let is_waiting = working.is_waiting.load(Ordering::Relaxed);
            note(
                ui,
                match is_waiting {
                    true => "Waiting until nothing else reads the file, such as an export",
                    false => working.doing,
                },
            );
            ui.horizontal(|ui| {
                let stop = egui::Button::new("Stop the edit").small();
                let is_running = !working.progress.is_stopping();
                if ui.add_enabled(is_running, stop).clicked() {
                    working.progress.stop();
                }
                ui.add(egui::ProgressBar::new(working.progress.done()).show_percentage());
            });
        }
        if let Some(Err(problem)) = &edits.said {
            warning(ui, problem);
        }
    }

    fn show_pixels(
        &mut self,
        ui: &mut Ui,
        raster: &Candidate,
        clicked: Option<(usize, usize)>,
        (rasters, map, polygons): (&[Candidate], Option<&Crs>, &[PolygonLayer]),
        actions: &mut Vec<Action>,
    ) {
        let around = (map, polygons);
        let layer = raster.layer();
        let bands = bands(raster.info);
        if self.layer != Some(layer) || self.values.len() != bands.len() {
            self.layer = Some(layer);
            self.values = vec![(true, String::new()); bands.len()];
        }
        ui.strong("Pixels");
        let spot = self.show_spot(ui, clicked, around, (rasters, layer), actions);
        let before = self.how;
        choice(ui, "They are:", self.how.name(), |ui| {
            for how in How::ALL {
                ui.selectable_value(&mut self.how, how, how.name());
            }
        });
        if self.how != before {
            // A number for one way would mean something else in another.
            self.values.iter_mut().for_each(|(_, text)| text.clear());
        }
        self.show_values(ui, raster.info, &bands);
        self.show_way(ui, rasters, layer);
        let change = self.change(&bands);
        if self.place == Where::Brush {
            match change {
                Ok((bands, change)) => {
                    let how = spot.err().unwrap_or_default();
                    note(ui, how);
                    self.brush = Some(Brush {
                        layer,
                        radius: self.size / 2.0,
                        bands,
                        change,
                    });
                }
                Err(missing) => note(ui, missing),
            }
            return;
        }
        let edit = spot.and_then(|spot| Ok((spot, change?)));
        if let Err(missing) = &edit {
            note(ui, missing);
        }
        if let Some(edits) = self.edits.get_mut(&layer)
            && let Some(found) = &edits.found
        {
            // Polygons are only made into a spot when they are used.
            let is_same = match &edit {
                Ok((spot, (bands, change))) => {
                    (spot.as_ref()).is_none_or(|spot| *spot == found.edit.spot)
                        && (found.edit.bands == *bands && found.edit.change == *change)
                }
                Err(_) => false,
            };
            if !is_same {
                edits.found = None;
            }
        }
        let is_possible = edit.is_ok() && self.edits[&layer].editing.is_some();
        let (mut finds, mut changes) = (false, false);
        ui.horizontal_wrapped(|ui| {
            if self.how == How::Spikes {
                let button = egui::Button::new("Find them");
                finds = (ui.add_enabled(is_possible, button))
                    .on_hover_text("Marks them on the map, and changes nothing")
                    .clicked();
            }
            let button = egui::Button::new("Change the pixels");
            changes = ui.add_enabled(is_possible, button).clicked();
        });
        if (finds || changes)
            && let Ok((spot, (bands, change))) = edit
        {
            let polygons = || {
                let polygons = match self.place {
                    Where::LayerPolygons => self.polygons.of_layer(),
                    _ => self.polygons.file.as_ref(),
                };
                polygons.map(Polygons::cut)
            };
            if let Some(spot) = spot.or_else(|| Some(Spot::Inside(polygons()?))) {
                let edit = Edit {
                    spot,
                    bands,
                    change,
                };
                let step = match finds {
                    true => Step::FindSpikes(edit),
                    false => Step::Change(edit),
                };
                actions.push(Action::Edit(layer, step));
            }
        }
    }

    /// The settings of filling, smoothing, levelling and copying. `layer` is the one edited.
    fn show_way(&mut self, ui: &mut Ui, rasters: &[Candidate], layer: LayerId) {
        match self.how {
            How::Fill => {
                let is_everything = self.place == Where::Everything;
                let mut only_gaps = self.only_gaps || is_everything;
                let only = egui::Checkbox::new(&mut only_gaps, "Only those without data");
                ui.add_enabled(!is_everything, only).on_hover_text(
                    "Leaves the pixels with data as they are. With everything chosen, only gaps can be filled",
                );
                if !is_everything {
                    self.only_gaps = only_gaps;
                }
                let empty = match only_gaps {
                    true => "100 pixels",
                    false => "far enough to reach their middle",
                };
                let hint =
                    "How far from the pixels the data may lie, from 1 to 1000 pixels of the file";
                field(ui, "Distance:", &mut self.distance, empty, hint);
                smoothing_of_filled(ui, &mut self.smoothing);
            }
            How::Smooth => {
                let hint = "Each pixel gets the mean of those with data this near, the nearer counting more";
                radius_of_smoothing(ui, &mut self.radius, hint);
            }
            How::KeepEdges => {
                let hint = "Where the surface turns by more than this, as at the edge of a roof, a wall or a kerb, it stays \
                            sharp: from more than 0 to 90 degrees";
                field(ui, "Edges sharper than:", &mut self.edges, "degrees", hint);
                let count = |ui: &mut Ui,
                             label: &str,
                             value: &mut usize,
                             most: usize,
                             suffix: &str,
                             hint: &str| {
                    steady(ui, label, |ui| {
                        let name = ui.label(label);
                        let drag = egui::DragValue::new(value).range(1..=most).suffix(suffix);
                        ui.add(drag).labelled_by(name.id).on_hover_text(hint);
                    });
                };
                let hint = "How far around the way the surface faces is smoothed";
                count(
                    ui,
                    "Over:",
                    &mut self.keeping_within,
                    WIDEST_KEEPING_EDGES,
                    " pixels",
                    hint,
                );
                let hint = "In how many rounds the heights follow it: the more, the smoother";
                count(ui, "Rounds:", &mut self.rounds, MOST_ROUNDS, "", hint);
                let hint = "The most that a height may change, in the unit of the band";
                field(
                    ui,
                    "Change heights by at most:",
                    &mut self.at_most,
                    "no limit",
                    hint,
                );
                note(
                    ui,
                    "Noise goes, and the edges of roofs, walls and kerbs stay sharp. Pixels without data stay so.",
                );
            }
            How::Level => {
                let text = |level: Level| match level {
                    Level::Plane => "A plane through the pixels around",
                    Level::Lowest => "The lowest of the pixels around",
                };
                choice(ui, "Level:", text(self.level), |ui| {
                    for level in [Level::Plane, Level::Lowest] {
                        ui.selectable_value(&mut self.level, level, text(level));
                    }
                });
                note(
                    ui,
                    "The pixels get heights from those beside them that are not chosen, such as the ground around a building \
                     on a slope. Pixels without data stay so.",
                );
            }
            How::Copy => self.show_copying(ui, rasters, layer),
            How::Spikes => {
                let hint = "How far around each pixel the median of the others is taken, on the ground: farther than \
                            the spikes are wide, and less far than what is to stay, since a building narrower than that stands \
                            out too";
                let measures = sizes::measures(ui.ctx());
                self.within.show_in(measures.length());
                sized_field(ui, "Within:", &mut self.within, "a distance", hint);
                self.band_unit = self.unit_of_changed(rasters, layer);
                let (unit, in_metres) = &self.band_unit;
                let differences = Differences::new(measures, unit.as_deref(), *in_metres);
                self.by.show_in(differences.shown);
                let hint = "Pixels more than this above or below that median are spikes";
                sized_field(ui, "Standing out by:", &mut self.by, "", hint);
                note(
                    ui,
                    "Pixels that stand out from those around them, such as birds, a crane or noise, are filled from the data \
                     around. \"Find them\" marks them on the map first.",
                );
            }
            How::Value | How::NoData | How::Raise | How::Multiply => {}
        }
    }

    /// The layer to copy from, and its band when one band changes.
    fn show_copying(&mut self, ui: &mut Ui, rasters: &[Candidate], layer: LayerId) {
        if self.copy.chosen(rasters, Some(layer)).is_none() {
            self.copying = Err("Open another raster layer to copy from.");
            return;
        }
        let is_one_band = self
            .values
            .iter()
            .filter(|(is_changed, _)| *is_changed)
            .count()
            == 1;
        match is_one_band {
            true => (self.copy).choose(ui, "From:", "Its band:", rasters, Some(layer)),
            false => (self.copy).choose_layer(ui, "From:", rasters, Some(layer)),
        }
        let Some(other) = self.copy.chosen(rasters, Some(layer)) else {
            return;
        };
        // Several bands take those of the same numbers.
        let bands = match is_one_band {
            true => vec![self.copy.band(other)],
            false => Vec::new(),
        };
        let file = &other.source.file;
        self.copying = if file.is_live() {
            Err("A live layer has no file to copy from: export it first.")
        } else if file.has_edits() {
            Err("That layer has edits that are not saved: save them first.")
        } else if file.layer().is_some() {
            Err("That layer is one of several rasters in its file: export it first.")
        } else if file.tiled().is_some() {
            Err("That layer is a folder of tiles: export it to one file first.")
        } else {
            Ok((file.path().to_owned(), bands))
        };
        ui.checkbox(&mut self.meets_edge, "Meet the heights at the edge")
            .on_hover_text(
                "Adds to what is copied the median of how much higher the pixels around the chosen ones are than the other \
                 layer there, for a patch from another survey",
            );
        note(
            ui,
            "Pixels that the other layer has no data for stay as they were. Those without data get it.",
        );
    }

    /// Lets the user choose which pixels change. Returns them, or what is still missing. `Ok(None)` stands for the polygons of
    /// a file or a layer, which can have millions of corners.
    fn show_spot(
        &mut self,
        ui: &mut Ui,
        clicked: Option<(usize, usize)>,
        (map, layers): (Option<&Crs>, &[PolygonLayer]),
        (rasters, edited): (&[Candidate], LayerId),
        actions: &mut Vec<Action>,
    ) -> Result<Option<Spot>, &'static str> {
        let before = self.place;
        choice(ui, "Change:", self.place.name(), |ui| {
            for place in Where::ALL {
                ui.selectable_value(&mut self.place, place, place.name());
            }
        });
        if self.place != before {
            self.drawing = self.place.drawn().map(Measuring::new);
        }
        match self.place {
            Where::Everything => Ok(Some(Spot::Everywhere)),
            Where::Brush => {
                steady(ui, "Size:", |ui| {
                    let label = ui.label("Size:");
                    let size = egui::DragValue::new(&mut self.size)
                        .range(1.0..=1000.0)
                        .speed(0.5)
                        .suffix(" pixels");
                    ui.add(size).labelled_by(label.id).on_hover_text(
                        "How wide the brush is, in pixels of the file. A brush of 1 paints the pixels that it passes through",
                    );
                });
                Err(
                    "Drag on the map to paint, or click. Each stroke is one edit. The right or middle button moves the map.",
                )
            }
            Where::Pixel => {
                let (column, row) = clicked.ok_or("Click on a pixel of the layer on the map.")?;
                note(ui, &format!("Column {column} and row {row}."));
                Ok(Some(Spot::Pixel { column, row }))
            }
            Where::LayerPolygons => {
                let polygons =
                    (self.polygons).show_layer(ui, PolygonsFor::Editing, layers, actions);
                polygons.map(|_| None)
            }
            Where::Marked => {
                if self.marks.chosen(rasters, Some(edited)).is_none() {
                    return Err(
                        "Open another raster layer that marks pixels, such as one made by \"What is not ground\" in the \
                                panel Analyse.",
                    );
                }
                (self.marks).choose_layer(ui, "Marked by:", rasters, Some(edited));
                let other = (self.marks.chosen(rasters, Some(edited)))
                    .ok_or("Choose the layer that marks the pixels.")?;
                note(
                    ui,
                    "The pixels where the first band of that layer has data other than 0, brought onto these pixels.",
                );
                let file = &other.source.file;
                if file.is_live() {
                    Err("A live layer has no file to mark pixels with: export it first.")
                } else if file.has_edits() {
                    Err("That layer has edits that are not saved: save them first.")
                } else if file.layer().is_some() {
                    Err("That layer is one of several rasters in its file: export it first.")
                } else if file.tiled().is_some() {
                    Err("That layer is a folder of tiles: export it to one file first.")
                } else {
                    let file = file.path().to_owned();
                    Ok(Some(Spot::Marked { file }))
                }
            }
            Where::Polygons => {
                let polygons = (self.polygons).show_file(ui, PolygonsFor::Editing, "", actions);
                match polygons {
                    Some(_) => Ok(None),
                    None => Err("Choose a file with polygons."),
                }
            }
            Where::Rectangle | Where::Outline => {
                if self.is_drawing() {
                    return Err(match self.place {
                        Where::Rectangle => "Click on two opposite corners on the map.",
                        _ => {
                            "Click around it on the map, and double-click or press Enter to finish."
                        }
                    });
                }
                let text = match self.drawing {
                    Some(_) => "Draw again",
                    None => "Draw it on the map",
                };
                if ui.button(text).clicked() {
                    self.drawing = self.place.drawn().map(Measuring::new);
                }
                let Some(drawing) = &self.drawing else {
                    return Err("Draw it on the map first.");
                };
                if drawing.crosses_itself() {
                    warning(ui, "The outline crosses itself.");
                }
                let shape = drawing.shape();
                Ok(Some(Spot::Inside(Cut {
                    shape: shape.ok_or("An outline takes three corners or more.")?,
                    crs: map.cloned(),
                })))
            }
        }
    }

    /// The numbers that the bands get, and which of them change when there are several.
    fn show_values(&mut self, ui: &mut Ui, info: &RasterInfo, bands: &[usize]) {
        let number = self.how.number();
        if bands.len() == 1 {
            if let Some((label, hint)) = number {
                field(ui, label, &mut self.values[0].1, "", hint);
            }
            return;
        }
        let hint = number.map_or("", |(_, hint)| hint);
        for (&band, (is_changed, value)) in bands.iter().zip(&mut self.values) {
            steady(ui, ("band", band), |ui| {
                let text = format!("Change {}", band_name(info, band));
                ui.checkbox(is_changed, text);
                if number.is_some() && *is_changed {
                    let edit = egui::TextEdit::singleline(value).desired_width(f32::INFINITY);
                    let edit = ui.add(edit).on_hover_text(hint);
                    name_field(&edit, &format!("Value of band {band}"), value);
                }
            });
        }
    }

    /// The unit of the first band that changes, and whether its values are heights in metres when it names none.
    fn unit_of_changed(&self, rasters: &[Candidate], layer: LayerId) -> (Option<String>, bool) {
        let Some(info) = (rasters.iter().find(|it| it.layer() == layer)).map(|it| it.info) else {
            return (None, false);
        };
        let changed = (bands(info).into_iter().zip(&self.values)).find(|(_, (is_on, _))| *is_on);
        let band = changed.and_then(|(band, _)| info.bands.get(band - 1));
        // Bytes without a unit are colours or classes rather than heights.
        let is_height = band.is_some_and(|band| band.data_type != "Byte") && info.crs.is_some();
        let unit = band.and_then(|band| match is_height {
            true => band.height_unit(),
            false => band.unit.as_deref(),
        });
        (unit.map(str::to_owned), is_height)
    }

    /// The bands that change, and how. Or what is still missing.
    fn change(&self, bands: &[usize]) -> Result<(Vec<usize>, Change), &'static str> {
        let changed: Vec<(usize, &str)> = (bands.iter().zip(&self.values))
            .filter(|(_, (is_changed, _))| *is_changed)
            .map(|(band, (_, value))| (*band, value.trim()))
            .collect();
        if changed.is_empty() {
            return Err("Choose at least one band.");
        }
        let numbers: Vec<usize> = changed.iter().map(|(band, _)| *band).collect();
        let change = match self.how {
            How::NoData => Change::NoData,
            How::Level => Change::Level(self.level),
            How::Copy => {
                let (file, bands) = self.copying.clone()?;
                Change::CopyFrom {
                    file,
                    bands,
                    meets_edge: self.meets_edge,
                }
            }
            How::Smooth => Change::Smooth {
                radius: self.radius,
            },
            How::KeepEdges => {
                let edges = match self.edges.trim() {
                    "" => return Err("Type the angle of the edges to keep."),
                    text => (text.parse().ok())
                        .ok_or("The angle of the edges has to be a number of degrees.")?,
                };
                let at_most = match self.at_most.trim() {
                    "" => None,
                    text => Some(
                        (text.parse().ok())
                            .ok_or("The most that a height may change has to be a number.")?,
                    ),
                };
                Change::SmoothKeepingEdges {
                    edges,
                    within: self.keeping_within,
                    rounds: self.rounds,
                    at_most,
                }
            }
            How::Spikes => {
                if numbers.len() != 1 {
                    return Err("Spikes are found in one band: choose one.");
                }
                let number = |typed: &Typed, number: Option<f64>, missing, wrong| {
                    number.ok_or(if typed.is_empty() { missing } else { wrong })
                };
                let (unit, in_metres) = &self.band_unit;
                Change::Spikes {
                    within: number(
                        &self.within,
                        self.within.metric(),
                        "Type how far around to look.",
                        "How far around to look has to be a number.",
                    )?,
                    by: number(
                        &self.by,
                        self.by.of_file(unit.as_deref(), *in_metres),
                        "Type how far spikes stand out.",
                        "How far spikes stand out has to be a number.",
                    )?,
                }
            }
            How::Fill => {
                let distance = match self.distance.trim() {
                    "" => None,
                    text => Some(
                        (text.parse().ok())
                            .ok_or("The distance has to be a whole number of pixels.")?,
                    ),
                };
                Change::Fill {
                    distance,
                    only_gaps: self.only_gaps,
                    smoothing: self.smoothing.0.then_some(self.smoothing.1),
                }
            }
            How::Value | How::Raise | How::Multiply => {
                if changed.iter().any(|(_, text)| text.is_empty()) {
                    return Err(match self.how {
                        How::Value => "Type the new value.",
                        How::Raise => "Type what to add.",
                        _ => "Type what to multiply by.",
                    });
                }
                let values = changed.iter().map(|(_, text)| text.parse().ok());
                let values: Option<Vec<f64>> = values.collect();
                let values = values.ok_or(match self.how {
                    How::Value => "The new value has to be a number.",
                    How::Raise => "What to add has to be a number.",
                    _ => "What to multiply by has to be a number.",
                })?;
                match self.how {
                    How::Value => Change::Values(values),
                    How::Raise => Change::Add(values),
                    _ => Change::Multiply(values),
                }
            }
        };
        Ok((numbers, change))
    }
}

/// What the user is told about the spikes found.
fn found_text(count: usize) -> String {
    let marked = match count.div_ceil(MOST_MARKS) {
        0 | 1 => String::new(),
        every => format!(" One in every {every} is marked on the map."),
    };
    match count {
        0 => "No pixel stands out that much.".to_owned(),
        1 => "1 pixel stands out. It is marked on the map.".to_owned(),
        count if marked.is_empty() => {
            format!("{count} pixels stand out. They are marked on the map.")
        }
        count => format!("{count} pixels stand out.{marked}"),
    }
}

/// Those that hold values. The one that says how opaque a pixel is follows them.
fn bands(info: &RasterInfo) -> Vec<usize> {
    let all = 1..=info.bands.len();
    let bands: Vec<usize> = all
        .filter(|band| Some(*band) != info.opacity_band)
        .collect();
    match bands.is_empty() {
        true => vec![1],
        false => bands,
    }
}
