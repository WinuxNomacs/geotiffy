//! What the user says about a site in the job "Find standing water": where water leaves, what is a tree and what a building, and where the
//! ground is soft. Drains are clicked, and the rest is painted over what Geotiffy has found.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Change, Colours, Crs, GREEN, LayerId, Style, UniqueValues, convert_points, write_soft_ground,
};
use tempfile::TempDir;

use super::super::editing::{Brush, Editor};
use super::super::jobs::Job;
use super::super::layers::{Action, note, warning};
use super::super::panels::name;
use super::super::selection::is_same_file;
use super::super::sources::{Candidate, Source};
use super::super::standing::Standing;
use super::super::styling::steady;

/// The values of the marks, as the engine has them, with their names and colours.
const KINDS: [(f64, &str, [u8; 4]); 3] = [
    (2.0, "Building", [235, 130, 20, 150]),
    (1.0, "Tree", [30, 130, 60, 150]),
    (0.0, "Ground", [0; 4]),
];
const SOFT: [(f64, &str, [u8; 4]); 2] = [(1.0, "Soft", [70, 190, 60, 150]), (0.0, "Paved", [0; 4])];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tool {
    Drains,
    Correct(Marked),
}

/// What marks are about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Marked {
    Kinds,
    Soft,
}

impl Marked {
    fn values(self) -> &'static [(f64, &'static str, [u8; 4])] {
        match self {
            Marked::Kinds => &KINDS,
            Marked::Soft => &SOFT,
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Marked::Kinds => "trees-and-buildings.tif",
            Marked::Soft => "soft-ground.tif",
        }
    }

    /// The ground is seen through what is not marked.
    fn look(self) -> Style {
        Style::from(Colours::Values(self.colours()))
    }

    fn colours(self) -> UniqueValues {
        let mut values = UniqueValues::new(1);
        values.others = [0; 4];
        for &(value, text, colour) in self.values().iter().filter(|it| it.2[3] > 0) {
            values.add(value, None);
            // They are kept in the order of their values, so the new one is not the last.
            let new = values
                .values_mut()
                .iter_mut()
                .find(|it| it.value() == value);
            if let Some(new) = new {
                (new.name, new.colour) = (text.to_owned(), colour);
            }
        }
        values
    }
}

/// A layer with marks, and the surface or the picture that they were found in.
struct Marks {
    what: Marked,
    layer: LayerId,
    of: Source,
}

/// Marks that are being written, or are about to be a layer.
struct Making {
    what: Marked,
    of: Source,
    job: Job<Result<(TempDir, PathBuf), String>>,
}

#[derive(Default)]
pub struct PondTools {
    tool: Option<Tool>,
    /// On the map, in this system.
    drains: Vec<(f64, f64)>,
    drains_in: Option<Crs>,
    /// A click for a drain had no ground below it.
    missed: bool,
    marks: Vec<Marks>,
    making: Option<Making>,
    written: Option<(PathBuf, Marked, Source)>,
    trouble: Option<String>,
    /// Those that others have taken the place of, until their layer is removed.
    replaced: Vec<LayerId>,
    /// The marks that the ponds are found with, as they were then.
    used: Option<Source>,
    /// Which of the values the brush paints, by its place in the list, and its width in pixels of the marks.
    paints: usize,
    width: Option<f64>,
    /// The marks that are seen while they are corrected, and hidden afterwards.
    seen: Option<LayerId>,
    folders: Vec<TempDir>,
}

impl PondTools {
    /// Another surface.
    pub fn start_over(&mut self) {
        self.put_down();
        (self.drains, self.used, self.trouble) = (Vec::new(), None, None);
    }

    pub fn put_down(&mut self) {
        (self.tool, self.missed) = (None, false);
    }

    /// There is nothing to say about soft ground now.
    pub fn put_soft_down(&mut self) {
        if self.tool == Some(Tool::Correct(Marked::Soft)) {
            self.put_down();
        }
    }

    /// Whether the ponds are not those that Geotiffy finds by itself.
    pub fn have_said(&self) -> bool {
        self.used.is_some() || !self.drains.is_empty()
    }

    pub fn sets_drains(&self) -> bool {
        self.tool == Some(Tool::Drains)
    }

    pub fn drains(&self) -> &[(f64, f64)] {
        &self.drains
    }

    pub fn click_drain(&mut self, place: (f64, f64), nearest: Option<usize>, has_ground: bool) {
        self.missed = nearest.is_none() && !has_ground;
        match nearest {
            Some(nearest) => {
                self.drains.remove(nearest);
            }
            None if has_ground => self.drains.push(place),
            None => {}
        }
    }

    /// The drains stay where they are on the ground when the map is shown in another system.
    pub fn follow(&mut self, map: Option<&Crs>) {
        if self.drains_in.as_ref() == map {
            return;
        }
        if let (Some(from), Some(to)) = (&self.drains_in, map)
            && let Ok(places) = convert_points(from, to, &self.drains)
        {
            self.drains = places.into_iter().flatten().collect();
        }
        self.drains_in = map.cloned();
    }

    pub fn is_marks(&self, layer: LayerId) -> bool {
        self.marks.iter().any(|marks| marks.layer == layer)
    }

    /// The marks that the brush is for.
    pub fn correcting(&self) -> Option<LayerId> {
        let Some(Tool::Correct(what)) = self.tool else {
            return None;
        };
        let marks = self.marks.iter().find(|marks| marks.what == what);
        marks.map(|marks| marks.layer)
    }

    pub fn take_replaced(&mut self) -> Option<LayerId> {
        self.replaced.pop()
    }

    pub fn is_own_file(&self, file: &Path) -> bool {
        (self.folders.iter()).any(|folder| file.starts_with(folder.path()))
    }

    pub fn delete_files(&mut self) {
        self.folders.clear();
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.making.is_none() && self.written.is_none()
    }

    /// Returns whether the layer shows marks that were just written.
    pub fn marks_opened(&mut self, layer: LayerId, file: &Path) -> bool {
        let is_it = |(made, ..): &mut (PathBuf, Marked, Source)| is_same_file(made, file);
        let Some((_, what, of)) = self.written.take_if(is_it) else {
            return false;
        };
        let (before, others) = std::mem::take(&mut self.marks)
            .into_iter()
            .partition(|marks| marks.what == what);
        self.marks = others;
        self.replaced
            .extend(before.iter().map(|marks: &Marks| marks.layer));
        self.marks.push(Marks { what, layer, of });
        true
    }

    /// The marks of a surface or a picture, as they are now.
    fn marks_of<'a, 'b>(
        &self,
        what: Marked,
        of: &Source,
        rasters: &'a [Candidate<'b>],
    ) -> Option<&'a Candidate<'b>> {
        let marks = (self.marks.iter()).find(|marks| marks.what == what && marks.of == *of)?;
        rasters.iter().find(|it| it.layer() == marks.layer)
    }

    /// The soft ground of a picture, when the user has looked at it.
    pub fn soft_of(&self, picture: &Source, rasters: &[Candidate]) -> Option<Source> {
        (self.marks_of(Marked::Soft, picture, rasters)).map(|marks| marks.source.clone())
    }

    /// What the ponds are to be found with, unless it is what Geotiffy has found itself.
    pub fn kinds(&mut self, rasters: &[Candidate]) -> Option<Source> {
        let is_there = |used: &mut Source| rasters.iter().any(|it| it.layer() == used.layer);
        if self.used.take_if(|used| !is_there(used)).is_some() {
            self.put_down();
        }
        self.used.clone()
    }

    fn receive(&mut self, actions: &mut Vec<Action>) {
        let Some(making) = self.making.take() else {
            return;
        };
        let Some(result) = making.job.result() else {
            self.making = Some(making);
            return;
        };
        match result.unwrap_or_else(|| Err("This stopped unexpectedly".into())) {
            Ok((folder, file)) => {
                self.folders.push(folder);
                actions.push(Action::OpenMarks(
                    file.clone(),
                    Box::new(making.what.look()),
                ));
                self.written = Some((file, making.what, making.of));
            }
            Err(problem) => {
                self.put_down();
                self.trouble = Some(problem);
            }
        }
    }

    fn make(
        &mut self,
        context: &egui::Context,
        what: Marked,
        of: &Source,
        write: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
    ) {
        self.trouble = None;
        let job = Job::start(context, move || {
            let folder = tempfile::Builder::new().prefix("geotiffy-job-").tempdir();
            let folder =
                folder.map_err(|error| format!("Cannot write a temporary file: {error}"))?;
            let file = folder.path().join(what.file_name());
            write(&file)?;
            Ok((folder, file))
        });
        self.making = Some(Making {
            what,
            of: of.clone(),
            job,
        });
    }

    /// The button that takes a tool or puts it down.
    fn button(&mut self, ui: &mut Ui, tool: Tool, text: &str, hint: &str) {
        let is_on = self.tool == Some(tool);
        let button = egui::Button::new(text).selected(is_on);
        if ui.add(button).on_hover_text(hint).clicked() {
            self.put_down();
            self.paints = 0;
            self.tool = (!is_on).then_some(tool);
        }
    }

    /// The button for soft ground, and its brush.
    pub fn show_soft(
        &mut self,
        ui: &mut Ui,
        picture: &Source,
        around: (&Editor, &[Candidate], Option<&str>),
        actions: &mut Vec<Action>,
    ) -> Option<Brush> {
        let hint = "Shows on the map what counts as soft. You can correct it";
        self.button(ui, Tool::Correct(Marked::Soft), "Show soft ground", hint);
        if self.tool != Some(Tool::Correct(Marked::Soft)) {
            return None;
        }
        let file = picture.file.clone();
        let write = move |result: &Path| {
            let (_in_use, picture) = file.open()?;
            let go_on = &mut |_| std::ops::ControlFlow::Continue(());
            write_soft_ground(&picture, GREEN, result, false, go_on)
                .map_err(|error| error.to_string())
        };
        self.show_brush(ui, Marked::Soft, picture, around, write, actions)
    }

    /// Those for drains and for what stands on the ground. They are there once ponds are found.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        surface: &Source,
        standing: &mut Standing,
        around: (&Editor, &[Candidate], Option<&str>),
        actions: &mut Vec<Action>,
    ) -> Option<Brush> {
        self.receive(actions);
        ui.horizontal_wrapped(|ui| {
            let hint = "For a drain, a gutter or a pipe: click where it takes the water away";
            self.button(ui, Tool::Drains, "Water can leave here", hint);
            let hint = "When a pond looks wrong: shows what was taken for a tree or a building, and lets you correct it";
            let kinds = Tool::Correct(Marked::Kinds);
            self.button(ui, kinds, "Correct trees and buildings", hint);
        });
        if let Some(problem) = &self.trouble {
            warning(ui, problem);
        }
        if self.sets_drains() {
            note(
                ui,
                "Click on the map where water can leave. Click a drain again to take it away.",
            );
            if self.missed {
                warning(ui, "The surface has no heights there.");
            }
        }
        if !self.drains.is_empty() {
            ui.horizontal(|ui| {
                ui.label(match self.drains.len() {
                    1 => "Water leaves at 1 place.".to_owned(),
                    count => format!("Water leaves at {count} places."),
                });
                if ui.button("Take all away").clicked() {
                    self.drains.clear();
                }
            });
        }
        if self.tool != Some(Tool::Correct(Marked::Kinds)) {
            return None;
        }
        let write = standing.kinds_writer();
        let brush = self.show_brush(ui, Marked::Kinds, surface, around, write, actions);
        let (editing, rasters, _) = around;
        let marks = self.marks_of(Marked::Kinds, surface, rasters)?;
        let is_new = self.used.as_ref() != Some(&marks.source)
            && (self.used.is_some() || editing.can_undo(marks.layer()));
        let is_ready = is_new && !editing.is_working(marks.layer());
        let button = egui::Button::new("Find the ponds again");
        if ui.add_enabled(is_ready, button).clicked() {
            self.used = Some(marks.source.clone());
            self.put_down();
            return None;
        }
        brush
    }

    fn show_brush(
        &mut self,
        ui: &mut Ui,
        what: Marked,
        of: &Source,
        (editing, rasters, blocked): (&Editor, &[Candidate], Option<&str>),
        write: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
        actions: &mut Vec<Action>,
    ) -> Option<Brush> {
        let Some(marks) = self.marks_of(what, of, rasters) else {
            if self.making.is_none() && self.written.is_none() {
                self.make(ui.ctx(), what, of, write);
            }
            note(ui, "Getting the map ready for the brush.");
            return None;
        };
        let layer = marks.layer();
        note(
            ui,
            match what {
                Marked::Kinds => {
                    "Orange is a building, whose roof holds water. Green is a tree or something else that is taken off."
                }
                Marked::Soft => "Green on the map is soft ground, where some of the rain soaks in.",
            },
        );
        let is_ready = blocked.is_none() && editing.has_begun(layer);
        if let Some(reason) = blocked {
            note(ui, reason);
        }
        let values = what.values();
        ui.horizontal_wrapped(|ui| {
            ui.label("Paint:");
            for (index, (_, text, _)) in values.iter().enumerate() {
                let button = egui::Button::selectable(self.paints == index, *text);
                let button = ui.add_enabled(is_ready, button);
                name(&button, &format!("Paint {text}"));
                if button.clicked() {
                    self.paints = index;
                }
            }
        });
        let mut width = self.width.unwrap_or(30.0);
        steady(ui, "Width of the brush:", |ui| {
            let label = ui.label("Width of the brush:");
            let field = egui::DragValue::new(&mut width)
                .range(1.0..=1000.0)
                .suffix(" pixels");
            ui.add(field).labelled_by(label.id);
        });
        self.width = Some(width);
        ui.horizontal(|ui| editing.show_undo(ui, layer, actions));
        note(
            ui,
            "Drag on the map to paint, or click. The right or middle button moves the map. What you paint is kept until Geotiffy closes.",
        );
        editing.show_working(ui, layer);
        // In the marks of what stands on the ground, 0 is for no data, which an edit does not take as a value.
        let change = match values.get(self.paints) {
            Some((value, ..)) if what == Marked::Soft || *value > 0.0 => {
                Change::Values(vec![*value])
            }
            _ => Change::NoData,
        };
        is_ready.then(|| Brush::new(layer, width, vec![1], change))
    }

    /// The marks are on the map while they are corrected, and no longer, so that the ponds are seen.
    pub fn settle(&mut self, actions: &mut Vec<Action>) {
        let now = self.correcting();
        if self.seen == now {
            return;
        }
        for (layer, is_seen) in [(self.seen, false), (now, true)] {
            if let Some(layer) = layer.filter(|it| self.is_marks(*it)) {
                actions.push(Action::SetVisible(layer, is_seen));
            }
        }
        self.seen = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mark_has_its_own_name_and_colour() {
        let mut kinds = Marked::Kinds.colours();
        let shown: Vec<_> = kinds
            .values_mut()
            .iter()
            .map(|it| (it.value(), it.name.clone(), it.colour))
            .collect();
        let tree = (1.0, "Tree".to_owned(), [30, 130, 60, 150]);
        let building = (2.0, "Building".to_owned(), [235, 130, 20, 150]);
        assert_eq!(shown, [tree, building]);
    }
}
