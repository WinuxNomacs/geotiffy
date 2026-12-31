//! The job "Check accuracy": the surface, the surveyed points, what is allowed, and the report.

use eframe::egui::Ui;
use geotiffy_core::LayerId;

use super::super::analysing::Analysing;
use super::super::layers::{Action, note, warning};
use super::super::making::Around;
use super::super::panels::name;
use super::super::polygon_choice::PolygonLayer;
use super::super::sizes;
use super::super::summing::{Subject, note_heights};
use super::super::surveying::{Asked, Surveying};
use super::{RASTER_HINT, Steps, choose_raster, chosen_or_only, open_button};

const TITLES: [&str; 4] = [
    "The surface",
    "The surveyed points",
    "What is allowed",
    "The report",
];

#[derive(Default)]
pub struct Accuracy {
    /// As the user chose them. What is the only one of its kind on the map needs no choice.
    surface: Option<LayerId>,
    points: Option<LayerId>,
    /// The user has said what is allowed, or that nothing is asked for.
    is_settled: bool,
    /// A step has asked for a file, which is taken as its answer.
    pub asks_for_file: bool,
}

impl Accuracy {
    /// Returns whether a step had asked for it.
    pub fn opened(&mut self, layer: LayerId, is_raster: bool) -> bool {
        let is_asked = std::mem::take(&mut self.asks_for_file);
        if is_asked {
            match is_raster {
                true => self.surface = Some(layer),
                false => self.points = Some(layer),
            }
        }
        is_asked
    }

    /// The layer of points: the chosen one, or else the only one.
    fn points<'a>(&self, layers: &'a [PolygonLayer]) -> Option<&'a PolygonLayer> {
        let chosen = layers.iter().find(|it| Some(it.layer) == self.points);
        chosen.or(match layers {
            [only] => Some(only),
            _ => None,
        })
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        steps: &mut Steps,
        analysing: &mut Analysing,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        analysing.check_against_points();
        let surface = chosen_or_only(self.surface, around.rasters, None);
        let subject = surface.map(|raster| {
            analysing.heights.layer = Some(raster.layer());
            let band = analysing.heights.band(raster);
            Subject { raster, band }
        });
        let points = self.points(around.points);
        let surveying = &mut analysing.surveying;
        // The check takes a moment, so it does not wait for the last step.
        let asked = (subject.zip(points))
            .map(|(subject, points)| surveying.check(ui.ctx(), subject, points, around.map));
        let (is_unsettled, is_left) = asked.as_ref().map_or((false, false), |asked| {
            (
                surveying.is_unsettled(asked),
                surveying.is_left_as_is(asked),
            )
        });
        let unusable = asked.as_ref().and_then(|asked| unusable(surveying, asked));
        let allowed = surveying.allowed();
        let measures = sizes::measures(ui.ctx());
        let shown = subject.map(|it| it.differences(measures).shown);
        let answers = [
            surface.map(|it| it.name.to_owned()),
            (points.filter(|_| unusable.is_none() && !is_unsettled)).map(|points| match is_left {
                true => format!("{}, with their heights as they are", points_text(points)),
                false => points_text(points),
            }),
            (allowed.ok().filter(|_| self.is_settled)).map(|allowed| match allowed {
                Some(allowed) => {
                    format!("An RMSE of {}", allowed.text_in(shown.unwrap_or_default()))
                }
                None => "Nothing is asked for".to_owned(),
            }),
        ];
        let open = steps.open(&TITLES, &answers);
        let mut goes_on = false;
        steps.show(ui, &TITLES, &answers, |ui| match (open, subject) {
            (0, _) | (_, None) => {
                note(
                    ui,
                    "The heights to check, such as the surface model (DSM) or the terrain model (DTM) of a drone survey.",
                );
                let chosen = surface.map(|it| it.layer());
                let clicked = choose_raster(ui, "Surface", chosen, around.rasters, None);
                self.surface = clicked.or(self.surface);
                goes_on = clicked.is_some();
                self.asks_for_file |= open_button(ui, RASTER_HINT, actions);
            }
            (1, _) => {
                goes_on = self.show_points(ui, points, around.points, actions);
                if let Some(problem) = &unusable {
                    warning(ui, problem);
                }
                if let Some(asked) = &asked {
                    goes_on |= analysing.surveying.show_heights(ui, asked, true);
                }
            }
            (2, Some(subject)) => {
                analysing.heights.choose_band(ui, "Band:", subject.raster);
                let surveying = &mut analysing.surveying;
                surveying.show_allowed(ui, subject);
                note_heights(ui, subject);
                note(
                    ui,
                    "The root mean square error (RMSE) of the heights that the job asks for. Leave it empty when it asks for none.",
                );
                let allowed = surveying.allowed();
                if let Err(problem) = allowed {
                    warning(ui, problem);
                }
                let button = eframe::egui::Button::new("Check");
                if ui.add_enabled(allowed.is_ok(), button).clicked() {
                    self.is_settled = true;
                    goes_on = true;
                }
            }
            _ => {
                if let Some(asked) = &asked {
                    analysing.surveying.show_outcome(ui, asked, actions);
                }
            }
        });
        if goes_on {
            steps.go_on();
        }
    }

    /// Returns whether a layer was chosen.
    fn show_points(
        &mut self,
        ui: &mut Ui,
        points: Option<&PolygonLayer>,
        layers: &[PolygonLayer],
        actions: &mut Vec<Action>,
    ) -> bool {
        note(
            ui,
            "Points measured on the ground with their heights, which the surface was not made with: check points, and not control points.",
        );
        let mut is_chosen = false;
        for layer in layers {
            let is_it = points.is_some_and(|it| it.layer == layer.layer);
            let choice = crate::app::look::radio(ui, is_it, &layer.name);
            name(&choice, &format!("Points {}", layer.name));
            if choice.clicked() {
                self.points = Some(layer.layer);
                is_chosen = true;
            }
        }
        let hint = "A table of points such as a CSV file, or points as GeoJSON, a Shapefile, a GeoPackage, KML or KMZ";
        self.asks_for_file |= open_button(ui, hint, actions);
        is_chosen
    }
}

/// Why the points say nothing about the surface, when they do not.
fn unusable(surveying: &Surveying, asked: &Asked) -> Option<String> {
    if let Some(problem) = surveying.problem_with(asked) {
        return Some(problem.to_owned());
    }
    let check = &surveying.found(asked)?.check;
    if check.summary.is_some() {
        return None;
    }
    Some(match check.without_height == check.points.len() {
        true => "None of these points has a height.".to_owned(),
        false => "None of these points could be compared: they have no height, or lie where the surface has no data.".to_owned(),
    })
}

fn points_text(layer: &PolygonLayer) -> String {
    match layer.features.info().points {
        1 => format!("{}, 1 point", layer.name),
        count => format!("{}, {count} points", layer.name),
    }
}
