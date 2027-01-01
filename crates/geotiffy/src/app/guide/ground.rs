//! The job "Clean to bare ground": the surface, what stands on it, which the user corrects on the map, and the ground without it.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Ui};
use geotiffy_core::{Change, GroundFilter, LayerId, Under};
use tempfile::TempDir;

use super::super::analysing::Analysing;
use super::super::computing::Chosen;
use super::super::editing::{Brush, Editor};
use super::super::layers::{Action, note, warning};
use super::super::making::{Around, USUAL_SMOOTHING, smoothing_of_filled};
use super::super::selection::is_same_file;
use super::super::sources::Candidate;
use super::super::styling::steady;
use super::{RASTER_HINT, Steps, choose_raster, chosen_or_only, open_button};

const TITLES: [&str; 4] = [
    "The surface",
    "What stands on it",
    "Correct it",
    "The ground",
];

const FINDING: usize = 1;
const CORRECTING: usize = 2;
const WRITING: usize = 3;

/// What the marks are found from.
#[derive(Clone, PartialEq)]
struct Asked {
    surface: LayerId,
    /// That of its file, which changes when edits are saved.
    version: u64,
    band: usize,
    filter: GroundFilter,
}

/// The layer that marks what stands on the ground.
struct Marks {
    layer: LayerId,
    from: Asked,
    /// The user has said that they are right.
    are_settled: bool,
}

/// What the file is that is written now, or can be.
enum Writes {
    Marks(Asked),
    Ground,
}

pub struct CleanGround {
    /// As the user chose it. The only one on the map needs no choice.
    surface: Option<LayerId>,
    /// A step has asked for a file, which is taken as its answer.
    pub asks_for_file: bool,
    writes: Option<Writes>,
    /// The file with the marks, once it is written, until it is a layer.
    written: Option<(PathBuf, Asked)>,
    marks: Option<Marks>,
    /// Those that others have taken the place of, until their layer is removed.
    replaced: Option<LayerId>,
    /// Whether the brush marks or takes marks away, when it is in use, and its width in pixels of the surface.
    brush: Option<bool>,
    width: f64,
    /// The marks, while the user corrects them.
    correcting: Option<LayerId>,
    /// Whether nothing is known about the ground where something stood, and else how that is smoothed.
    is_empty: bool,
    smoothing: (bool, usize),
    /// The ground has been written, from the marks as they are.
    is_written: bool,
    /// The marks are hidden so that the ground is seen, or are to be.
    hides: bool,
    are_hidden: bool,
    /// Those of the files with marks, which are only kept until the window closes.
    folders: Vec<TempDir>,
}

impl Default for CleanGround {
    fn default() -> Self {
        CleanGround {
            surface: None,
            asks_for_file: false,
            writes: None,
            written: None,
            marks: None,
            replaced: None,
            brush: None,
            width: 30.0,
            correcting: None,
            is_empty: false,
            smoothing: (false, USUAL_SMOOTHING),
            is_written: false,
            hides: false,
            are_hidden: false,
            folders: Vec::new(),
        }
    }
}

impl CleanGround {
    /// Returns whether a step had asked for it.
    pub fn opened(&mut self, layer: LayerId, is_raster: bool) -> bool {
        let is_answer = self.asks_for_file && is_raster;
        if is_answer {
            self.asks_for_file = false;
            self.surface = Some(layer);
        }
        is_answer
    }

    /// Returns whether the layer shows the marks that were just found.
    pub fn marks_opened(&mut self, layer: LayerId, file: &Path) -> bool {
        let is_it = |(made, _): &mut (PathBuf, Asked)| is_same_file(made, file);
        let Some((_, from)) = self.written.take_if(is_it) else {
            return false;
        };
        self.replaced = self.marks.take().map(|marks| marks.layer);
        self.marks = Some(Marks {
            layer,
            from,
            are_settled: false,
        });
        (self.is_written, self.hides, self.are_hidden) = (false, false, false);
        true
    }

    /// The marks that others have taken the place of.
    pub fn take_replaced(&mut self) -> Option<LayerId> {
        self.replaced.take()
    }

    /// A tool has written a file, or could not. Returns whether it holds the marks, which the user is not told about.
    pub fn made(&mut self, file: Option<&Path>) -> bool {
        match (self.writes.take(), file) {
            (Some(Writes::Marks(from)), Some(file)) => {
                self.written = Some((file.to_owned(), from));
                true
            }
            (Some(Writes::Ground), Some(_)) => {
                (self.is_written, self.hides) = (true, true);
                false
            }
            _ => false,
        }
    }

    /// Another job is shown or the panel is closed, and nothing is being written.
    pub fn rest(&mut self) {
        self.writes = None;
    }

    /// The map belongs to another tool.
    pub fn put_brush_down(&mut self) {
        self.brush = None;
    }

    /// Another job is shown, or none.
    pub fn stop_correcting(&mut self) {
        (self.brush, self.correcting) = (None, None);
    }

    pub fn marks(&self) -> Option<LayerId> {
        self.marks.as_ref().map(|marks| marks.layer)
    }

    pub fn correcting(&self) -> Option<LayerId> {
        self.correcting
    }

    /// Where to write the marks, in a folder that is deleted when the window closes.
    pub fn place_for_marks(&mut self, name: &str) -> Result<PathBuf, String> {
        let folder = tempfile::Builder::new().prefix("geotiffy-job-").tempdir();
        let folder = folder.map_err(|error| format!("Cannot write a temporary file: {error}"))?;
        let file = folder.path().join(name);
        self.folders.push(folder);
        Ok(file)
    }

    pub fn is_own_file(&self, file: &Path) -> bool {
        (self.folders.iter()).any(|folder| file.starts_with(folder.path()))
    }

    /// Nothing has them open any more.
    pub fn delete_files(&mut self) {
        self.folders.clear();
    }

    /// `blocked` says why the marks cannot be edited now. Returns the brush that the map is to be painted with.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        steps: &mut Steps,
        (analysing, editing): (&mut Analysing, &Editor),
        blocked: Option<&str>,
        around: Around,
        actions: &mut Vec<Action>,
    ) -> Option<Brush> {
        analysing.find_ground();
        let rasters = around.rasters;
        let surface = chosen_or_only(self.surface, rasters, self.marks());
        let own = surface.map(Candidate::layer);
        let unusable = surface.and_then(why_not);
        let chosen = surface.filter(|_| unusable.is_none()).map(|raster| {
            analysing.heights.layer = Some(raster.layer());
            let band = analysing.heights.band(raster);
            Chosen { raster, band }
        });
        let filter = analysing.computing.ground_filter();
        let asked = |filter: &GroundFilter| {
            let chosen = chosen.as_ref()?;
            Some(Asked {
                surface: chosen.raster.layer(),
                version: chosen.raster.source.version,
                band: chosen.band,
                filter: *filter,
            })
        };
        let asked = filter.as_ref().ok().and_then(asked);
        let own_marks = self.marks();
        let is_it = |marks: &&Marks| asked.as_ref() == Some(&marks.from);
        let found = self.marks.as_ref().filter(is_it);
        let are_settled = found.is_some_and(|marks| marks.are_settled);
        let marks = found.and_then(|marks| rasters.iter().find(|it| it.layer() == marks.layer));
        let answers = [
            chosen.as_ref().map(|it| it.raster.name.to_owned()),
            marks.map(|_| "Found".to_owned()),
            marks.filter(|_| are_settled).map(|marks| {
                match editing.can_undo(marks.layer()) {
                    true => "Corrected by hand",
                    false => "Left as it was found",
                }
                .to_owned()
            }),
        ];
        let open = steps.open(&TITLES, &answers);
        if open != CORRECTING {
            self.brush = None;
        }
        if open > 0 {
            // The marks and the ground become layers, and then there are more to choose from.
            self.surface = own;
        }
        let mut goes_on = false;
        let mut writes = None;
        let mut settles = false;
        let mut brush = None;
        steps.show(ui, &TITLES, &answers, |ui| {
            let Some(chosen) = chosen.filter(|_| open > 0) else {
                note(
                    ui,
                    "The heights with all that stands on the ground, such as the surface model (DSM) of a flight.",
                );
                let clicked = choose_raster(ui, "Surface", own, rasters, own_marks);
                self.surface = clicked.or(self.surface);
                goes_on = clicked.is_some();
                if let Some(problem) = unusable {
                    warning(ui, problem);
                }
                self.asks_for_file |= open_button(ui, RASTER_HINT, actions);
                return;
            };
            match (open, marks) {
                (FINDING, marks) => {
                    note(
                        ui,
                        "Buildings, trees, machines and all else that is to be taken off. You can correct what is found.",
                    );
                    analysing.heights.choose_band(ui, "Band:", chosen.raster);
                    analysing.computing.show_standing(ui, chosen);
                    if marks.is_some() {
                        // To find the same again would only lose what was corrected.
                        goes_on = ui.button("Go on").clicked();
                        return;
                    }
                    let asked = match (asked, &filter) {
                        (Some(asked), Ok(_)) => asked,
                        (_, Err(problem)) => return warning(ui, problem),
                        _ => return,
                    };
                    if own_marks.is_some_and(|before| editing.has_steps(before)) {
                        warning(ui, "What is found takes the place of the marks that you corrected.");
                    }
                    let computing = &mut analysing.computing;
                    computing.ask_for_marks(chosen, asked.filter, around);
                    if let Some(problem) = computing.making.problem() {
                        warning(ui, problem);
                    }
                    let hint = "Marks on the map what stands on the ground. The surface stays as it is";
                    if computing.making.show_button(ui, "Find it", hint) {
                        actions.push(Action::FindNotGround);
                    }
                    writes = Some(Writes::Marks(asked));
                }
                (CORRECTING, Some(marks)) => {
                    let layer = marks.layer();
                    note(
                        ui,
                        "What is red on the map is taken off. Mark what was missed, and unmark what is ground, such as a bank or a pile.",
                    );
                    let is_ready = blocked.is_none() && editing.has_begun(layer);
                    if let Some(reason) = blocked {
                        note(ui, reason);
                    }
                    ui.horizontal_wrapped(|ui| {
                        for (text, is_marking) in [("Mark more", true), ("Unmark", false)] {
                            let is_on = self.brush == Some(is_marking);
                            let button = egui::Button::new(text).selected(is_on);
                            if ui.add_enabled(is_ready, button).clicked() {
                                self.brush = (!is_on).then_some(is_marking);
                            }
                        }
                        editing.show_undo(ui, layer, actions);
                    });
                    if let Some(is_marking) = self.brush.filter(|_| is_ready) {
                        steady(ui, "Width of the brush:", |ui| {
                            let label = ui.label("Width of the brush:");
                            let width = egui::DragValue::new(&mut self.width)
                                .range(1.0..=1000.0)
                                .suffix(" pixels");
                            ui.add(width).labelled_by(label.id);
                        });
                        note(
                            ui,
                            "Drag on the map to paint, or click. The right or middle button moves the map.",
                        );
                        let change = match is_marking {
                            true => Change::Values(vec![1.0]),
                            false => Change::NoData,
                        };
                        brush = Some(Brush::new(layer, self.width, vec![1], change));
                    }
                    editing.show_working(ui, layer);
                    note(
                        ui,
                        "The marks are kept until Geotiffy closes. To keep them longer, press \"Save as\" for their layer in the panel \"Edit\".",
                    );
                    if ui.button("Go on").clicked() {
                        settles = true;
                        goes_on = true;
                    }
                }
                (WRITING, Some(marks)) => {
                    note(ui, "Where something stood, the ground is:");
                    crate::app::look::radio_value(ui, &mut self.is_empty, false, "Filled from the ground around");
                    crate::app::look::radio_value(ui, &mut self.is_empty, true, "Left without data")
                        .on_hover_text("Nobody has seen the ground there, so nothing is said about it");
                    let under = match self.is_empty {
                        true => Under::NoData,
                        false => {
                            smoothing_of_filled(ui, &mut self.smoothing);
                            let (is_on, radius) = self.smoothing;
                            Under::Filled {
                                smoothing: is_on.then_some(radius),
                            }
                        }
                    };
                    if editing.is_working(marks.layer()) {
                        note(ui, "The last marks are still being painted.");
                        return;
                    }
                    let computing = &mut analysing.computing;
                    computing.ask_for_ground(chosen, marks, under, around);
                    let hint = "Writes a new file and adds it to the map. The surface stays as it is";
                    (computing.making).show_end(ui, "Write the ground", hint, actions);
                    writes = Some(Writes::Ground);
                    if self.is_written {
                        note(
                            ui,
                            "The ground is on the map now, and the marks are hidden. If something is left on it, correct them in step 3 and write it again.",
                        );
                    }
                }
                _ => {}
            }
        });
        if goes_on {
            steps.go_on();
            brush = None;
        }
        if let Some(marks) = self.marks.as_mut().filter(|_| settles) {
            marks.are_settled = true;
        }
        let marked = marks.map(Candidate::layer);
        self.correcting = marked.filter(|_| open == CORRECTING && !goes_on);
        if let Some(layer) = marked {
            if self.correcting.is_some() {
                self.is_written = false;
                if std::mem::take(&mut self.are_hidden) {
                    actions.push(Action::SetVisible(layer, true));
                }
            } else if std::mem::take(&mut self.hides) {
                self.are_hidden = true;
                actions.push(Action::SetVisible(layer, false));
            }
        }
        let making = &mut analysing.computing.making;
        if writes.is_none() {
            making.rest();
        }
        if making.writing.is_none() {
            self.writes = writes;
        }
        brush
    }
}

/// Why the ground cannot be made from a layer. It is written as a copy of the file, so the file has to hold what is seen.
pub(super) fn why_not(raster: &Candidate) -> Option<&'static str> {
    let file = &raster.source.file;
    if file.is_live() {
        Some(
            "This layer is worked out from others and has no file of its own. Export it to a file, and choose that.",
        )
    } else if file.has_edits() {
        Some("This layer has edits that are not saved. Save them in the panel \"Edit\" first.")
    } else if file.layer().is_some() {
        Some(
            "This layer is one of several in its file. Export it to a file of its own, and choose that.",
        )
    } else if file.tiled().is_some() {
        Some(
            "This layer is a folder of tiles, which are only read. Export it to a file, and choose that.",
        )
    } else {
        None
    }
}
