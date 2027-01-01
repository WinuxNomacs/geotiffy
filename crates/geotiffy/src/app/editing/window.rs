//! What the window does for the panel: it shows a layer as it is after each step, and asks before edits are lost.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, Id, Key, Modifiers, PointerButton, Rect, Stroke, Ui, ViewportCommand,
};
use geotiffy_core::{LayerData, LayerId, RasterFormat};

use super::{Brush, Place, Step};
use crate::app::feature_editing::FeatureStep;
use crate::app::layers::Action;
use crate::app::polygon_choice::polygon_layers;
use crate::app::sources::candidates;
use crate::app::styling::choice;
use crate::app::view::View;
use crate::app::{ANALYSE, App, EDIT, EXPORT, JOB, Leaving, Overviews, open_dialog};

impl App {
    pub(in crate::app) fn show_editor(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        if let Some(layer) = self.choose_in_editor(ui) {
            self.show_feature_tools(ui, layer, actions);
            return;
        }
        let blocked: Vec<(LayerId, String)> = (self.shown.keys())
            .filter_map(|&layer| Some((layer, self.why_not_to_edit(layer)?)))
            .collect();
        let rasters = candidates(&self.map, &self.shown, self.ground.layer());
        let polygons = polygon_layers(&self.map, &self.vectors);
        let was_drawing = self.editing.is_drawing();
        self.editing.show(
            ui,
            &rasters,
            |layer| self.identified.as_ref()?.pixel(layer),
            |layer| {
                let reason = blocked.iter().find(|(other, _)| *other == layer);
                reason.map(|(_, reason)| reason.as_str())
            },
            (self.map.crs(), &polygons),
            actions,
        );
        if !was_drawing && self.editing.is_drawing() {
            self.stop_drawing_but(Some(EDIT));
        }
    }

    /// The list of the layers of the panel, rasters and vector layers together. The vector layer chosen, if it is one.
    fn choose_in_editor(&mut self, ui: &mut Ui) -> Option<LayerId> {
        let vectors: Vec<(LayerId, String)> = (self.map.layers().iter())
            .filter(|layer| matches!(layer.data, LayerData::Vector(_)))
            .filter(|layer| self.vectors.contains_key(&layer.id()))
            .map(|layer| (layer.id(), layer.name.clone()))
            .collect();
        let rasters = candidates(&self.map, &self.shown, self.ground.layer());
        let is_there = |layer: &LayerId| vectors.iter().any(|(other, _)| other == layer);
        // Without rasters, the panel is about the features of the top vector layer.
        let features = match (self.editing.features.filter(is_there), vectors.first()) {
            (None, Some((first, _))) if rasters.is_empty() => Some(*first),
            (features, _) => features,
        };
        let raster = (self.editing.pick.chosen(&rasters, None)).map(|raster| raster.layer());
        let name = match features {
            Some(layer) => {
                (vectors.iter().find(|(other, _)| *other == layer)).map(|it| it.1.as_str())
            }
            None => (rasters.iter().find(|it| Some(it.layer()) == raster)).map(|it| it.name),
        };
        let mut picked = None;
        if vectors.is_empty() {
            // The panel shows the list of rasters itself.
        } else if rasters.len() + vectors.len() > 1 {
            choice(ui, "Layer:", name.unwrap_or_default(), |ui| {
                for other in &rasters {
                    let is_it = features.is_none() && raster == Some(other.layer());
                    if ui.selectable_label(is_it, other.name).clicked() {
                        picked = Some((other.layer(), false));
                    }
                }
                for (other, name) in &vectors {
                    if ui
                        .selectable_label(features == Some(*other), name)
                        .clicked()
                    {
                        picked = Some((*other, true));
                    }
                }
            });
        }
        drop(rasters);
        match (picked, features) {
            (Some((layer, true)), _) => {
                self.editing.choose_features(layer);
                self.begin_feature_edits(layer);
            }
            (Some((layer, false)), _) => self.editing.choose(layer),
            (None, Some(layer)) => self.editing.choose_features(layer),
            (None, None) if self.editing.features.is_some() => self.editing.features = None,
            (None, None) => {}
        }
        if vectors.is_empty() {
            return None;
        }
        self.editing.features
    }

    /// What the brush paints with, when it is chosen in the panel "Edit". Closing the panel or choosing another tool puts it
    /// down.
    pub(in crate::app) fn brush(&self) -> Option<Brush> {
        self.editing.brush().cloned()
    }

    /// Paints with the brush: a drag with the left button, or a click, is one stroke, and one edit.
    pub(in crate::app) fn paint(
        &mut self,
        ui: &Ui,
        map: &egui::Response,
        window: Rect,
        view: View,
        brush: &Brush,
    ) {
        let context = ui.ctx().clone();
        let to_map = |point| view.to_map(window, point);
        let stroke = &mut self.editing.stroke;
        if map.drag_started_by(PointerButton::Primary) {
            stroke.clear();
            // Where the button went down, before the pointer had moved far enough for a drag.
            let origin = context.input(|input| input.pointer.press_origin());
            stroke.extend(origin.map(to_map));
        }
        let mut ends = map.drag_stopped_by(PointerButton::Primary);
        if map.clicked() {
            stroke.clear();
            ends = true;
        }
        if (map.dragged_by(PointerButton::Primary) || map.clicked())
            && let Some(point) = map.interact_pointer_pos()
            && stroke
                .last()
                .is_none_or(|last| view.to_window(window, *last).distance(point) >= 1.0)
        {
            stroke.push(to_map(point));
        }
        if map.hovered() {
            context.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if let Some(position) = self.position(brush.layer) {
            let painter = ui.painter().with_clip_rect(window);
            let radius = (brush.radius * position.pixel_size / view.scale) as f32;
            let colour = ui.visuals().selection.bg_fill.gamma_multiply(0.6);
            let strokes = self.editing.painted.iter().chain([&self.editing.stroke]);
            for stroke in strokes {
                let points: Vec<_> = stroke
                    .iter()
                    .map(|it| view.to_window(window, *it))
                    .collect();
                for &point in &points {
                    painter.circle_filled(point, radius, colour);
                }
                painter.add(egui::Shape::line(points, Stroke::new(2.0 * radius, colour)));
            }
            if let Some(pointer) = map.hover_pos() {
                let radius = radius.max(1.0);
                painter.circle_stroke(
                    pointer,
                    radius,
                    Stroke::new(3.0, Color32::from_black_alpha(170)),
                );
                painter.circle_stroke(pointer, radius, Stroke::new(1.2, Color32::WHITE));
            }
        }
        if ends && !self.editing.stroke.is_empty() {
            let line = std::mem::take(&mut self.editing.stroke);
            self.editing.painted.push(line.clone());
            let edit = brush.edit(line, self.map.crs().cloned());
            self.edit(brush.layer, Step::Change(edit), &context);
        }
    }

    /// The layer and the others that show its file.
    pub(in crate::app) fn with_same_file(&self, layer: LayerId) -> Vec<LayerId> {
        let Some(shown) = self.shown.get(&layer) else {
            return vec![layer];
        };
        (self.shown.iter())
            .filter(|(_, other)| Arc::ptr_eq(other.file.gate(), shown.file.gate()))
            .map(|(layer, _)| *layer)
            .collect()
    }

    /// Those that show the file of a layer, and the live layers that read it: what closes it before it is replaced.
    pub(in crate::app) fn closed_with(&self, layer: LayerId) -> Vec<LayerId> {
        let mut layers = self.with_same_file(layer);
        for same in layers.clone() {
            for reader in self.map.readers_of(same) {
                if !layers.contains(&reader) {
                    layers.push(reader);
                }
            }
        }
        layers
    }

    pub(in crate::app) fn why_not_to_edit(&self, layer: LayerId) -> Option<String> {
        if self
            .shown
            .get(&layer)
            .is_some_and(|shown| shown.file.is_live())
        {
            return Some(
                "It is worked out from other layers and has no file of its own. Export it to a file to edit that.".into(),
            );
        }
        if self
            .shown
            .get(&layer)
            .is_some_and(|shown| shown.file.tiled().is_some())
        {
            return Some(
                "It is a folder of tiles, which are only read. Export it to a file to edit that."
                    .into(),
            );
        }
        let same = self.with_same_file(layer);
        let is_asked = |layer: &LayerId| {
            (self.shown.get(layer)).is_some_and(|it| matches!(it.overviews, Overviews::Asked))
        };
        if same.iter().any(is_asked) {
            return Some("Its overviews are being built. It can be edited after that.".into());
        }
        let other = (same.into_iter()).find(|it| *it != layer && self.editing.has_steps(*it))?;
        Some(format!(
            "The layer {} shows the same file and has edits. Edit that one, or remove it first.",
            self.map.layer(other)?.name
        ))
    }

    /// Only one tool at a time takes the clicks on the map. `panel` is the one that goes on, or else it is measuring.
    pub(in crate::app) fn stop_drawing_but(&mut self, panel: Option<usize>) {
        if panel.is_some() {
            self.here.measuring = None;
        }
        if panel != Some(EXPORT) {
            self.exporting.making.stop_drawing();
        }
        if panel != Some(ANALYSE) {
            self.analysing.stop_drawing();
        }
        if panel != Some(EDIT) {
            self.editing.stop_drawing();
        }
        if panel != Some(JOB) {
            self.guide.put_brush_down();
            self.editing.lend(None);
        }
        if panel != Some(crate::app::TABLE) {
            self.table.picking = None;
        }
        if panel != Some(crate::app::FINDINGS) {
            self.findings.stop_placing();
        }
    }

    pub(in crate::app) fn edit(&mut self, layer: LayerId, step: Step, context: &egui::Context) {
        let changes = matches!(step, Step::Change(_) | Step::Describe(..));
        if changes && self.why_not_to_edit(layer).is_some() {
            return;
        }
        let Some(shown) = self.shown.get(&layer) else {
            return;
        };
        let place = Place {
            file: shown.file.clone(),
            map: self.map.crs().cloned(),
            style: self.style(layer).cloned(),
            layers: self.closed_with(layer),
            closer: self.reader.closer(),
        };
        self.editing.start(context, layer, step, place);
    }

    pub(in crate::app) fn ask_where_to_save_edits(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(shown) = self.shown.get(&layer) else {
            return;
        };
        let name = shown.file.path().file_stem().unwrap_or_default();
        let mut dialog =
            rfd::FileDialog::new().set_file_name(format!("{}-edited.tif", name.to_string_lossy()));
        for format in RasterFormat::ALL {
            dialog = dialog.add_filter(format.name(), format.endings());
        }
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.save_edits_as(layer, context, move || {
            let title = "Save the edits as a new file";
            open_dialog::ask_where_to_save(dialog, title, &folders)
        });
    }

    /// `ask` finds out where to write, in the thread that does the work.
    pub(in crate::app) fn save_edits_as(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let layers = self.map.layers().iter().filter_map(|layer| {
            let shown = self.shown.get(&layer.id())?;
            Some((layer.name.clone(), shown.file.path().to_owned()))
        });
        // Nor over the file of a vector layer.
        let layers = layers.chain(self.vector_files());
        let step = Step::SaveAs {
            ask: Box::new(ask),
            layers: layers.collect(),
            record: self.editing.record,
        };
        self.edit(layer, step, context);
    }

    /// Shows what the steps have come to, and begins to edit the layer that the panel is about.
    pub(in crate::app) fn receive_edits(&mut self, context: &egui::Context) {
        let finished = self.editing.receive(context);
        for step in finished {
            let same = self.with_same_file(step.layer);
            let is_shown = step.opened.is_some();
            if let Some(opened) = step.opened {
                self.analysing.forget(step.layer);
                self.refresh(step.layer, opened, context);
            }
            for layer in same {
                if layer == step.layer && is_shown {
                    continue;
                }
                if step.is_saved {
                    self.editing.forget_unedited(layer);
                    self.reload(layer, context);
                } else if step.was_closed {
                    self.read_anew(layer);
                }
            }
            self.waiting.extend(step.saved_as);
            if self.after_saving.is_some() && step.saves && !step.is_saved {
                // The panel says why.
                self.after_saving = None;
                self.show_editor_of(step.layer);
            }
        }
        // What has been edited meanwhile is asked about again.
        if !self.editing.is_saving()
            && !self.is_saving_features()
            && let Some(leaving) = self.after_saving.take()
        {
            self.leave(leaving, context);
        }
        let chosen = self.panels_open[EDIT].then(|| {
            let rasters = candidates(&self.map, &self.shown, self.ground.layer());
            self.editing.chosen(&rasters).map(|raster| raster.layer())
        });
        let wanted = [chosen.flatten(), self.guide.correcting()];
        for layer in wanted.into_iter().flatten() {
            if self.editing.is_new(layer) && self.why_not_to_edit(layer).is_none() {
                self.edit(layer, Step::Begin, context);
            }
        }
    }

    /// Opens the panel on a layer. For a vector layer, the editing of its features begins.
    pub(in crate::app) fn show_editor_of(&mut self, layer: LayerId) {
        match self.vectors.contains_key(&layer) {
            true => {
                self.editing.choose_features(layer);
                self.begin_feature_edits(layer);
            }
            false => self.editing.choose(layer),
        }
        self.panels[EDIT].is_open = true;
    }

    /// The keys for the layer that the panel is about, or for the marks that a job has the user correct.
    pub(in crate::app) fn editing_key(&self, context: &egui::Context) -> Option<Action> {
        if self.question.is_some() {
            return None;
        }
        let is_open = self.panels_open[EDIT];
        let layer = match is_open {
            true => (self.editing)
                .chosen(&candidates(&self.map, &self.shown, self.ground.layer()))?
                .layer(),
            false => self.guide.correcting()?,
        };
        let is_typing = context.memory(|memory| memory.focused().is_some());
        let redo = Modifiers::COMMAND | Modifiers::SHIFT;
        let pressed = |keys, key| context.input_mut(|input| input.consume_key(keys, key));
        let step = if is_open && pressed(Modifiers::COMMAND, Key::S) {
            self.editing
                .can_save(layer)
                .then(|| self.editing.saving_step())
        } else if is_typing {
            // There they take back what was typed.
            None
        } else if pressed(redo, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            self.editing.can_redo(layer).then_some(Step::Redo)
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.editing.can_undo(layer).then_some(Step::Undo)
        } else {
            None
        };
        Some(Action::Edit(layer, step?))
    }

    /// The layers whose edits would be lost.
    fn at_risk(&self, leaving: Leaving) -> Vec<LayerId> {
        let layers = self.map.layers().iter().map(|layer| layer.id());
        let in_group = match leaving {
            Leaving::RemoveGroup(group) => self.map.layers_in(group),
            _ => Vec::new(),
        };
        let is_meant = |layer: &LayerId| match leaving {
            Leaving::Remove(only) | Leaving::Reload(only) => *layer == only,
            Leaving::RemoveGroup(_) => in_group.contains(layer),
            Leaving::Close | Leaving::New | Leaving::OpenProject => true,
        };
        // The marks of a job go with the window. The job says so.
        let goes_with_window = matches!(
            leaving,
            Leaving::Close | Leaving::New | Leaving::OpenProject
        );
        (layers.filter(is_meant))
            .filter(|layer| !(goes_with_window && self.guide.is_marks(*layer)))
            .filter(|layer| self.editing.is_at_risk(*layer) || self.features_at_risk(*layer))
            .collect()
    }

    /// Removes or reloads a layer, or closes the window, once no edits are lost with it or the user agrees.
    pub(in crate::app) fn leave(&mut self, leaving: Leaving, context: &egui::Context) {
        match self.at_risk(leaving).is_empty() {
            true => self.leave_at_once(leaving, context),
            false => self.question = Some(leaving),
        }
    }

    pub(in crate::app) fn leave_at_once(&mut self, leaving: Leaving, context: &egui::Context) {
        match leaving {
            Leaving::Remove(layer) => self.remove_chosen(layer),
            Leaving::RemoveGroup(group) => {
                for layer in self.map.layers_in(group) {
                    self.remove_chosen(layer);
                }
                self.map.remove_group(group);
            }
            Leaving::Reload(layer) => {
                self.give_up_edits(layer);
                self.give_up_feature_edits(layer);
                self.reload(layer, context);
            }
            // A project with changes is asked about first.
            Leaving::Close | Leaving::New | Leaving::OpenProject => {
                match self.project_has_changes() {
                    true => self.project_question = Some(leaving),
                    false => self.finish_leaving(leaving, context),
                }
            }
        }
    }

    /// Shows the file as it is on the disk.
    fn give_up_edits(&mut self, layer: LayerId) {
        let was_saved = self.editing.forget(layer);
        let Some(shown) = self.shown.get_mut(&layer) else {
            return;
        };
        let mut file = shown.file.with_edits(None);
        if was_saved && file.overviews().is_some() {
            // They are of the file as it was before.
            file = file.with_overviews(None);
            shown.overviews = Overviews::Asked;
            self.to_build.push_back((layer, false));
        }
        shown.file = file;
        self.read_anew(layer);
    }

    /// Keeps the window open when closing it would lose edits, and asks what to do with them.
    pub(in crate::app) fn ask_before_leaving(&mut self, context: &egui::Context) {
        #[cfg_attr(not(any(windows, target_os = "macos")), expect(unused_mut))]
        let mut is_closing = context.input(|input| input.viewport().close_requested());
        let is_at_risk = !self.at_risk(Leaving::Close).is_empty() || self.project_has_changes();
        #[cfg(any(windows, target_os = "macos"))]
        {
            crate::app::shutdown::set_at_risk(is_at_risk && !self.may_close);
            is_closing |= crate::app::shutdown::was_refused();
        }
        if is_closing && !self.may_close && is_at_risk {
            context.send_viewport_cmd(ViewportCommand::CancelClose);
            // Edits first, then the project.
            self.leave(Leaving::Close, context);
        }
        let Some(leaving) = self.question else {
            return;
        };
        let layers = self.at_risk(leaving);
        if layers.is_empty() {
            // They have been saved or taken back meanwhile.
            self.question = None;
            return self.leave_at_once(leaving, context);
        }
        let names: Vec<String> = (layers.iter())
            .filter_map(|layer| Some(self.map.layer(*layer)?.name.clone()))
            .collect();
        let (doing, without) = match leaving {
            Leaving::Remove(_) | Leaving::RemoveGroup(_) => ("", "Remove without saving"),
            Leaving::Reload(_) => (
                " Reloading shows the file as it is on the disk.",
                "Reload without saving",
            ),
            Leaving::Close => ("", "Close without saving"),
            Leaving::New => ("", "Empty the map without saving"),
            Leaving::OpenProject => ("", "Open the project without saving"),
        };
        let text = match &names[..] {
            [name] => format!("The layer {name} has edits that are not saved.{doing}"),
            _ => format!(
                "These layers have edits that are not saved: {}.",
                names.join(", ")
            ),
        };
        let can_save = (layers.iter())
            .all(|layer| self.editing.can_save(*layer) || self.can_save_features(*layer));
        let modal = egui::Modal::new(Id::unique("unsaved edits")).show(context, |ui| {
            ui.set_width(340.0);
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let button = |ui: &mut Ui, text, is_possible| {
                    let button = ui.add_enabled(is_possible, egui::Button::new(text));
                    button
                        .on_disabled_hover_text(
                            "Not possible now: an edit is still being made, or the file cannot hold them. \"Save as\" writes a new one.",
                        )
                        .clicked()
                };
                if button(ui, "Save the edits", can_save) {
                    Some(true)
                } else if button(ui, without, true) {
                    Some(false)
                } else {
                    if button(ui, "Cancel", true) {
                        ui.close();
                    }
                    None
                }
            })
            .inner
        });
        match modal.inner {
            Some(true) => {
                for layer in layers {
                    match self.vectors.contains_key(&layer) {
                        true => self.edit_features(layer, FeatureStep::Save, context),
                        false => self.edit(layer, self.editing.saving_step(), context),
                    }
                }
                (self.after_saving, self.question) = (Some(leaving), None);
            }
            Some(false) => {
                self.question = None;
                self.leave_at_once(leaving, context);
            }
            None if modal.should_close() => (self.question, self.after_saving) = (None, None),
            None => {}
        }
    }
}
