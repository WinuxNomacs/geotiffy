//! Outlines drawn one after another on the map, each with a name: the piles of a site, or zones, or ground that did not change.

use std::path::PathBuf;

use eframe::egui::{self, Rect, Ui};
use geotiffy_core::{Crs, LineFile, Outline, Outlines, Shape};

use super::jobs::Job;
use super::layers::{Action, note, warning};
use super::measuring::{Kind, Measuring};
use super::panels::{name, name_field};
use super::selection::is_same_file;
use super::table::sentence;
use super::view::Placing;
use super::{App, open_dialog, saving};

const CROSSED: &str = "The outline crosses itself. Draw it again.";
const TOO_FEW: &str = "An outline takes three corners or more. Draw it again.";

struct Area {
    /// Such as "Pile 3". The number is not given again, so that the others keep theirs when one is removed.
    usual: String,
    /// As typed. When empty, it is called as usual.
    name: String,
    drawn: Measuring,
}

impl Area {
    fn name(&self) -> &str {
        match self.name.trim() {
            "" => &self.usual,
            name => name,
        }
    }
}

#[derive(Default)]
pub struct Areas {
    kept: Vec<Area>,
    /// The next one, while they are being drawn.
    pub drawing: Option<Measuring>,
    given: usize,
    /// What one of them is, such as "Pile".
    noun: &'static str,
    problem: Option<&'static str>,
}

impl Areas {
    /// Goes on with the next one, until the user is done.
    pub fn start(&mut self, noun: &'static str) {
        self.noun = noun;
        self.problem = None;
        self.drawing = Some(Measuring::new(Kind::Area));
    }

    /// Keeps the one that has just been finished on the map, and goes on with the next. Returns whether there is one more.
    pub fn settle(&mut self) -> bool {
        let Some(drawn) = self.drawing.take_if(|it| it.is_finished()) else {
            return false;
        };
        self.drawing = Some(Measuring::new(Kind::Area));
        self.problem = match drawn.shape() {
            None => Some(TOO_FEW),
            Some(_) if drawn.crosses_itself() => Some(CROSSED),
            Some(_) => None,
        };
        if self.problem.is_some() {
            return false;
        }
        self.given += 1;
        let usual = format!("{} {}", self.noun, self.given);
        self.kept.push(Area {
            name: usual.clone(),
            usual,
            drawn,
        });
        true
    }

    pub fn stop(&mut self) {
        self.drawing = None;
        self.problem = None;
    }

    pub fn len(&self) -> usize {
        self.kept.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }

    pub fn clear(&mut self) {
        *self = Areas::default();
    }

    /// What is missing before they can be used.
    pub fn missing(&self) -> Option<&'static str> {
        match &self.drawing {
            Some(drawing) if !drawing.is_empty() => {
                Some("Finish the outline first, with a double-click or Enter")
            }
            _ if !self.kept.is_empty() => None,
            Some(_) => Some("Draw an outline first"),
            None => Some("Draw an outline on the map first"),
        }
    }

    /// Those that are finished, with their names, in the coordinates of the map. `None` when there are none.
    pub fn outlines(&self, map: Option<&Crs>) -> Option<Outlines> {
        let list: Vec<Outline> = (self.kept.iter())
            .filter_map(|area| match area.drawn.shape()? {
                Shape::Polygons(polygons) => Some(Outline {
                    name: area.name().to_owned(),
                    polygons,
                }),
                Shape::Area(_) => None,
            })
            .collect();
        (!list.is_empty()).then(|| Outlines {
            list,
            crs: map.cloned(),
            fields: Vec::new(),
            left_out: 0,
        })
    }

    /// Their names to be changed, and buttons to draw, to remove and to save them. Returns whether they are others now.
    pub fn show(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) -> bool {
        let mut removed = None;
        let mut is_changed = false;
        for (index, area) in self.kept.iter_mut().enumerate() {
            ui.push_id(&area.usual, |ui| {
                ui.horizontal(|ui| {
                    let usual = &area.usual;
                    let edit = egui::TextEdit::singleline(&mut area.name)
                        .hint_text(usual)
                        .desired_width(150.0);
                    let field = ui.add(edit);
                    name_field(&field, &format!("Name of {usual}"), &area.name);
                    is_changed |= field.changed();
                    let button = ui.button("Remove");
                    name(&button, &format!("Remove {usual}"));
                    if button.clicked() {
                        removed = Some(index);
                    }
                });
            });
        }
        if let Some(index) = removed {
            self.kept.remove(index);
            if self.kept.is_empty() {
                self.given = 0;
            }
            is_changed = true;
        }
        if let Some(problem) = self.problem {
            warning(ui, problem);
        }
        match &self.drawing {
            Some(_) => {
                let text = match self.kept.is_empty() {
                    true => {
                        "Click around it on the map, and double-click or press Enter to finish. Then draw the next one, if there are more."
                    }
                    false => {
                        "Click around the next one on the map, and double-click or press Enter. Press Done after the last one."
                    }
                };
                note(ui, text);
            }
            None if !self.kept.is_empty() => {
                let text = "They are lost when Geotiffy closes, unless they are saved as a layer.";
                note(ui, text);
            }
            None => {}
        }
        ui.horizontal_wrapped(|ui| {
            if self.drawing.is_some() {
                let done = ui.add_enabled(!self.kept.is_empty(), egui::Button::new("Done"));
                if done.clicked() {
                    self.stop();
                }
            } else {
                let text = match self.kept.is_empty() {
                    true => "Draw on the map",
                    false => "Draw more",
                };
                if ui.button(text).clicked() {
                    actions.push(Action::Draw);
                }
            }
            if !self.kept.is_empty() {
                save_button(ui, "Save as a layer", actions);
            }
        });
        is_changed
    }

    /// Those that are finished, on the map.
    pub fn draw(&self, painter: &egui::Painter, window: Rect, placing: &Placing) {
        for area in &self.kept {
            (area.drawn).draw(painter, window, placing, None, area.name());
        }
    }

    /// Takes them along to another coordinate system. One that has no place there is given up.
    pub fn move_to(&mut self, from: &Crs, to: &Crs) {
        for area in &mut self.kept {
            area.drawn.move_to(from, to);
        }
        self.kept.retain(|area| !area.drawn.is_empty());
        if let Some(drawing) = &mut self.drawing {
            drawing.move_to(from, to);
        }
    }
}

pub fn save_button(ui: &mut Ui, text: &str, actions: &mut Vec<Action>) {
    let hint =
        "Writes the outlines and their names into a file, where their corners can be changed too";
    if ui.button(text).on_hover_text(hint).clicked() {
        actions.push(Action::SaveOutlines);
    }
}

/// Outlines on their way into a file, which then becomes a layer.
pub struct SavingOutlines {
    outlines: Outlines,
    writing: Job<Result<Option<PathBuf>, String>>,
}

impl App {
    pub(super) fn ask_where_to_save_outlines(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let mut dialog = rfd::FileDialog::new()
            .set_file_name("outlines.gpkg")
            .add_filter("GeoPackage", &["gpkg"])
            .add_filter("GeoJSON", &["geojson", "json"])
            .add_filter("Shapefile", &["shp"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.save_outlines(context, move || {
            open_dialog::ask_where_to_save(dialog, "Save the outlines", &folders)
        });
    }

    /// Writes the drawn outlines where `ask` says, in the thread that does the work.
    pub(super) fn save_outlines(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let outlines = self.analysing.summing.areas.outlines(self.map.crs());
        let Some(outlines) = outlines.filter(|_| self.saving_outlines.is_none()) else {
            return;
        };
        // No file that the map shows is replaced.
        let in_use = self.files_shown();
        let written = outlines.clone();
        let writing = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            let (file, overwrite) = saving::lines_name(chosen, LineFile::GeoPackage);
            if in_use.iter().any(|other| is_same_file(other, &file)) {
                return Err(format!(
                    "Cannot write {}: the map shows this file. Choose another name.",
                    file.display()
                ));
            }
            (written.save(&file, overwrite, &mut |_| {
                std::ops::ControlFlow::Continue(())
            }))
            .map_err(|error| format!("{}.", sentence(&error.to_string())))?;
            Ok(Some(file))
        });
        self.saving_outlines = Some(SavingOutlines { outlines, writing });
    }

    /// Opens the file with the outlines once it is written.
    pub(super) fn receive_outlines(&mut self) {
        let Some(saving) = self.saving_outlines.take() else {
            return;
        };
        match saving.writing.result() {
            None => self.saving_outlines = Some(saving),
            Some(Some(Ok(Some(file)))) => {
                self.outlines_saved = Some((file.clone(), saving.outlines));
                self.waiting.push_back(file);
            }
            Some(Some(Ok(None))) => {}
            Some(Some(Err(problem))) => self.messages.push(problem),
            Some(None) => (self.messages).push("Saving the outlines stopped unexpectedly.".into()),
        }
    }

    /// A layer has been opened. When it holds the drawn outlines, it takes their place.
    pub(super) fn follow_saved_outlines(
        &mut self,
        layer: geotiffy_core::LayerId,
        file: &std::path::Path,
    ) {
        let is_it = |saved: &mut (PathBuf, Outlines)| is_same_file(&saved.0, file);
        if let Some((_, outlines)) = self.outlines_saved.take_if(is_it)
            && self.analysing.summing.take_saved(layer, &outlines)
        {
            self.guide.outlines_saved(layer);
        }
    }
}
