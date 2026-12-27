//! The job "Measure stockpiles": the surface, the piles, how they are measured, and the report.

use eframe::egui::Ui;
use geotiffy_core::LayerId;

use super::super::analysing::Analysing;
use super::super::areas::{Areas, save_button};
use super::super::layers::{Action, PolygonsFor, note, warning};
use super::super::making::Around;
use super::super::panels::name;
use super::super::polygon_choice::PolygonLayer;
use super::super::sources::Candidate;
use super::super::summing::Subject;
use super::super::summing::piles::{Within, show_piles};
use super::Steps;

const TITLES: [&str; 4] = [
    "The surface",
    "The piles",
    "How to measure them",
    "The report",
];

#[derive(Clone, Copy, PartialEq)]
enum Piles {
    Layer(LayerId),
    /// On the map.
    Drawn,
}

/// The step where the piles are chosen or drawn.
const PILES: usize = 1;

#[derive(Default)]
pub struct Stockpiles {
    /// As the user chose them. What is the only one of its kind on the map needs no choice.
    surface: Option<LayerId>,
    piles: Option<Piles>,
    /// The layer whose column with the names has been looked for.
    named: Option<LayerId>,
    /// They were being drawn a moment ago.
    was_drawing: bool,
    /// A step has asked for a file, which is taken as its answer.
    pub asks_for_file: bool,
}

impl Stockpiles {
    /// Returns whether a step had asked for it.
    pub fn opened(&mut self, layer: LayerId, is_raster: bool) -> bool {
        let is_asked = std::mem::take(&mut self.asks_for_file);
        if is_asked {
            match is_raster {
                true => self.surface = Some(layer),
                false => self.piles = Some(Piles::Layer(layer)),
            }
        }
        is_asked
    }

    /// Those drawn have been saved as a layer.
    pub fn saved(&mut self, layer: LayerId) {
        if self.piles == Some(Piles::Drawn) {
            self.piles = Some(Piles::Layer(layer));
        }
    }

    /// The surface: the chosen one, or else the only layer that shows heights.
    fn surface<'a, 'b>(&self, rasters: &'a [Candidate<'b>]) -> Option<&'a Candidate<'b>> {
        let chosen = (rasters.iter()).find(|it| Some(it.layer()) == self.surface);
        let mut heights = rasters.iter().filter(|it| it.shows_heights());
        let only = heights.next().filter(|_| heights.next().is_none());
        chosen.or(only)
    }

    /// The piles: those chosen, or else the only layer with polygons, or else those that the tool "Volume" drew.
    fn piles(&self, layers: &[PolygonLayer], areas: &Areas) -> Option<Piles> {
        match self.piles {
            Some(Piles::Drawn) if areas.drawing.is_some() || !areas.is_empty() => {
                return self.piles;
            }
            Some(Piles::Layer(layer)) if layers.iter().any(|it| it.layer == layer) => {
                return self.piles;
            }
            _ => {}
        }
        match layers {
            [only] => Some(Piles::Layer(only.layer)),
            [] if !areas.is_empty() => Some(Piles::Drawn),
            _ => None,
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        steps: &mut Steps,
        analysing: &mut Analysing,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        analysing.measure_volumes();
        let rasters = around.rasters;
        let surface = self.surface(rasters);
        let mut answers = vec![surface.map(|it| it.name.to_owned())];
        let piles = self.piles(around.polygons, &analysing.summing.areas);
        // What is the matter with them, when something is.
        let mut unread = None;
        answers.push(match piles {
            Some(Piles::Layer(layer)) => {
                let layer = around.polygons.iter().find(|it| it.layer == layer);
                layer.and_then(|layer| {
                    let summing = &mut analysing.summing;
                    summing.measure_within(Within::Layer);
                    let read =
                        (summing.polygons()).read_layer(PolygonsFor::Summing, layer, actions);
                    match read.map(|polygons| polygons.left_out) {
                        Ok(left_out) => {
                            if self.named != Some(layer.layer) {
                                self.named = Some(layer.layer);
                                summing.find_names();
                            }
                            Some(polygons_text(layer, left_out))
                        }
                        Err(problem) => {
                            unread = Some(problem);
                            None
                        }
                    }
                })
            }
            Some(Piles::Drawn) => {
                analysing.summing.measure_within(Within::Drawn);
                match analysing.summing.areas.len() {
                    0 => None,
                    count => Some(format!("{count}, drawn on the map")),
                }
            }
            None => None,
        });
        let subject = surface.map(|raster| {
            analysing.pick.layer = Some(raster.layer());
            let band = analysing.pick.band(raster);
            Subject { raster, band }
        });
        let summing = &analysing.summing;
        let wanted = subject.map(|it| summing.piles_wanted(it, rasters, around.map));
        let measured = (wanted.as_ref())
            .and_then(|wanted| summing.piles_measured(wanted.as_ref().ok()?))
            .is_some();
        answers.push(measured.then(|| summing.piles_measured_from()));

        let is_drawing = piles == Some(Piles::Drawn) && analysing.summing.areas.drawing.is_some();
        if is_drawing {
            // The next pile can be drawn at once.
            steps.stay_at(PILES);
        } else if self.was_drawing {
            steps.go_on();
        }
        self.was_drawing = is_drawing;
        let open = steps.open(&TITLES, &answers);
        let mut goes_on = false;
        steps.show(ui, &TITLES, &answers, |ui| match (open, subject) {
            (0, _) | (_, None) => goes_on = self.show_surface(ui, surface, rasters, actions),
            (PILES, _) => {
                goes_on = self.show_piles(ui, piles, analysing, around.polygons, actions);
                if let Some(problem) = unread {
                    problem.show(ui);
                }
            }
            (2, Some(subject)) => {
                analysing.pick.choose_band(ui, "Band:", subject.raster);
                let missing = wanted.as_ref().and_then(|it| it.as_ref().err().copied());
                let summing = &mut analysing.summing;
                if summing.show_piles_form(ui, subject, rasters, missing) {
                    summing.measure_piles(ui.ctx(), subject, rasters, around.map);
                    goes_on = true;
                }
                summing.show_piles_progress(ui);
            }
            _ => {
                let summing = &analysing.summing;
                let wanted = wanted.as_ref().and_then(|it| it.as_ref().ok());
                if let Some((volumes, report)) = wanted.and_then(|it| summing.piles_measured(it)) {
                    show_piles(ui, volumes, report, summing.table(), actions);
                    if piles == Some(Piles::Drawn) {
                        save_button(ui, "Save the outlines as a layer", actions);
                    }
                }
            }
        });
        if goes_on {
            steps.go_on();
        }
        if is_drawing && steps.open(&TITLES, &answers) != PILES {
            // The user has gone to another step, and does not draw on.
            analysing.summing.areas.stop();
            self.was_drawing = false;
        }
    }

    fn open_button(&mut self, ui: &mut Ui, hint: &str, actions: &mut Vec<Action>) {
        if ui.button("Open a file").on_hover_text(hint).clicked() {
            self.asks_for_file = true;
            actions.push(Action::OpenFiles);
        }
    }

    /// Returns whether one was chosen.
    fn show_surface(
        &mut self,
        ui: &mut Ui,
        surface: Option<&Candidate>,
        rasters: &[Candidate],
        actions: &mut Vec<Action>,
    ) -> bool {
        note(
            ui,
            "The heights of the site with its piles, such as the surface model (DSM) of a drone survey.",
        );
        let has_heights = rasters.iter().any(Candidate::shows_heights);
        if !has_heights && !rasters.is_empty() {
            warning(ui, "No layer on the map looks like heights.");
        }
        let mut is_chosen = false;
        for raster in (rasters.iter()).filter(|it| !has_heights || it.shows_heights()) {
            let is_it = surface.is_some_and(|it| it.layer() == raster.layer());
            let choice = ui.radio(is_it, raster.name);
            name(&choice, &format!("Surface {}", raster.name));
            if choice.clicked() {
                self.surface = Some(raster.layer());
                is_chosen = true;
            }
        }
        self.open_button(ui, "A raster with heights, such as a GeoTIFF", actions);
        is_chosen
    }

    /// Returns whether they were chosen, or are to be drawn now.
    fn show_piles(
        &mut self,
        ui: &mut Ui,
        piles: Option<Piles>,
        analysing: &mut Analysing,
        layers: &[PolygonLayer],
        actions: &mut Vec<Action>,
    ) -> bool {
        note(
            ui,
            "An outline around the foot of each pile, on the ground beside it.",
        );
        let mut is_chosen = false;
        for layer in layers {
            let of_layer = Piles::Layer(layer.layer);
            let choice = ui.radio(piles == Some(of_layer), &layer.name);
            name(&choice, &format!("Piles {}", layer.name));
            if choice.clicked() {
                self.piles = Some(of_layer);
                analysing.summing.areas.stop();
                is_chosen = true;
            }
        }
        let has_drawn = piles == Some(Piles::Drawn);
        ui.horizontal_wrapped(|ui| {
            if !has_drawn && ui.button("Draw on the map").clicked() {
                self.piles = Some(Piles::Drawn);
                actions.push(Action::Draw);
            }
            let hint = "Polygons, as GeoJSON, a Shapefile, a GeoPackage, KML or KMZ";
            self.open_button(ui, hint, actions);
        });
        if has_drawn {
            ui.separator();
            analysing.summing.show_areas(ui, actions);
        }
        is_chosen
    }
}

fn polygons_text(layer: &PolygonLayer, left_out: usize) -> String {
    let mut text = match layer.features.info().polygons {
        1 => format!("{}, 1 polygon", layer.name),
        count => format!("{}, {count} polygons", layer.name),
    };
    match left_out {
        0 => {}
        1 => text += ". 1 feature without polygons is left out",
        count => text += &format!(". {count} features without polygons are left out"),
    }
    text
}
