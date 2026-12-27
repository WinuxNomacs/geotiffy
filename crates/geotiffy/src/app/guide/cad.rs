//! The job "Contours and sections for CAD": the ground, its contour lines, and sections across a line drawn on the map.

use std::path::Path;

use eframe::egui::{self, Ui};
use geotiffy_core::{LayerId, LineFile};

use super::super::analysing::Analysing;
use super::super::computing::{Chosen, ContourForm};
use super::super::layers::{Action, note, warning};
use super::super::making::Around;
use super::super::sources::Candidate;
use super::{RASTER_HINT, Steps, choose_raster, chosen_or_only, open_button};

const TITLES: [&str; 3] = ["The ground", "The contours", "The sections"];

const CONTOURS: usize = 1;
const SECTIONS: usize = 2;

pub struct ForCad {
    /// As the user chose it. The only one on the map needs no choice.
    ground: Option<LayerId>,
    /// A step has asked for a file, which is taken as its answer.
    pub asks_for_file: bool,
    form: ContourForm,
    /// Of which layer the file has the contours that is written now, or can be.
    writes: Option<LayerId>,
    /// What came of the contours of a layer: the name of their file, or that there are none.
    contours: Option<(LayerId, String)>,
    /// The chart was opened for the sections. The user may have closed it since.
    pub has_chart: bool,
}

impl Default for ForCad {
    fn default() -> Self {
        ForCad {
            ground: None,
            asks_for_file: false,
            form: ContourForm::new(LineFile::Dxf),
            writes: None,
            contours: None,
            has_chart: false,
        }
    }
}

impl ForCad {
    /// Returns whether a step had asked for it.
    pub fn opened(&mut self, layer: LayerId, is_raster: bool) -> bool {
        let is_answer = self.asks_for_file && is_raster;
        if is_answer {
            self.asks_for_file = false;
            self.ground = Some(layer);
        }
        is_answer
    }

    /// A tool has written a file, or could not. Returns whether it holds the contours.
    pub fn made(&mut self, file: Option<&Path>) -> bool {
        let written = self.writes.take().zip(file.and_then(Path::file_name));
        let Some((layer, name)) = written else {
            return false;
        };
        self.contours = Some((layer, name.to_string_lossy().into_owned()));
        true
    }

    /// Another job is shown or the panel is closed, and nothing is being written.
    pub fn rest(&mut self) {
        self.writes = None;
        self.has_chart = false;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        steps: &mut Steps,
        analysing: &mut Analysing,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let rasters = around.rasters;
        let ground = chosen_or_only(self.ground, rasters, None);
        let own = ground.map(Candidate::layer);
        let contours = (self.contours.as_ref()).filter(|(layer, _)| Some(*layer) == own);
        let answers = [
            ground.map(|it| it.name.to_owned()),
            contours.map(|(_, answer)| answer.clone()),
        ];
        let open = steps.open(&TITLES, &answers);
        match open {
            SECTIONS => analysing.draw_sections(),
            _ => analysing.draw_contours(),
        }
        if open > 0 {
            // More layers can be opened, and then there are several to choose from.
            self.ground = own;
        }
        let is_writing = analysing.computing.making.writing.is_some();
        let mut goes_on = false;
        let mut leaves_out = false;
        let mut writes = None;
        steps.show(ui, &TITLES, &answers, |ui| match (open, ground) {
            (CONTOURS, Some(raster)) => {
                let chosen = Chosen {
                    raster,
                    band: raster.band(),
                };
                (analysing.computing).show_contours_of_job(
                    ui,
                    chosen,
                    &mut self.form,
                    around,
                    actions,
                );
                writes = own;
                let (text, hint) = match contours {
                    Some(_) => ("Go on", "To the sections"),
                    None => ("Go on without contours", "When only sections are needed"),
                };
                let button = ui.add_enabled(!is_writing, egui::Button::new(text));
                if button.on_hover_text(hint).clicked() {
                    leaves_out = contours.is_none();
                    goes_on = true;
                }
            }
            (SECTIONS, Some(raster)) => {
                note(
                    ui,
                    "Sections square to a line that you draw on the map, such as the middle of a road. Leave this out when only the contours are needed.",
                );
                if !raster.is_placed {
                    return warning(
                        ui,
                        "This layer has no place on the map, so no line can be drawn across it.",
                    );
                }
                analysing.show_sections_of(ui, raster, around.map, actions);
                if !self.has_chart && analysing.drawn().is_some() {
                    self.has_chart = true;
                    actions.push(Action::ShowChart(true));
                }
            }
            _ => {
                note(
                    ui,
                    "The heights to draw, best of the bare ground, such as a terrain model (DTM). The job \"Clean to bare ground\" makes one of a surface.",
                );
                let clicked = choose_raster(ui, "Ground", own, rasters, None);
                self.ground = clicked.or(self.ground);
                goes_on = clicked.is_some();
                self.asks_for_file |= open_button(ui, RASTER_HINT, actions);
            }
        });
        if open != SECTIONS && std::mem::take(&mut self.has_chart) {
            actions.push(Action::ShowChart(false));
        }
        if let Some(layer) = own.filter(|_| leaves_out) {
            self.contours = Some((layer, "Left out".to_owned()));
        }
        if goes_on {
            steps.go_on();
        }
        let making = &mut analysing.computing.making;
        if writes.is_none() {
            making.rest();
        }
        if making.writing.is_none() {
            self.writes = writes;
        }
    }
}
