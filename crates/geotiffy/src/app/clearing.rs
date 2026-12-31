//! The tool "Clearance of routes": how far the routes of a drone, or other lines with heights, are above a surface at their
//! lowest, measured along all of each line. The panel lists the routes, and the map shows where each comes closest.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, Ui, vec2};
use geotiffy_core::{
    AboveSurface, Area, Clearance, ClearanceProblem, Crs, HeightsFrom, HeightsProblem, LayerId,
    Measure, Measures, PlacedRaster, Raster, RouteClearance,
};

use super::files::InUse;
use super::heights;
use super::jobs::{Job, Progress};
use super::keyboard::{Following, in_row};
use super::layers::{Action, note, warning};
use super::polygon_choice::{LayerKey, PolygonLayer};
use super::sizes::{self, Differences, length_text};
use super::sources::Source;
use super::styling::choice;
use super::summing::{Subject, note_heights};
use super::view::Placing;

/// How many pixels of the surface the map shows around a place that the table goes to.
const AROUND: f64 = 40.0;
/// Of more routes than this only the one that comes closest, and the chosen one, have their number on the map.
const MOST_WRITTEN: usize = 12;

/// What is measured above what.
#[derive(Clone, PartialEq)]
pub struct Asked {
    source: Source,
    band: usize,
    lines: LayerKey,
    map: Option<Crs>,
    said: Option<HeightsFrom>,
    /// How often models have been downloaded: one that was missing may be there now.
    models: u64,
}

/// What was found.
pub struct Found {
    asked: Asked,
    pub clearance: Clearance,
    /// The name of the layer with the lines.
    lines: String,
    lines_file: std::path::PathBuf,
    /// The routes that could be checked, from the lowest clearance up, and then the others.
    order: Vec<usize>,
    /// The length of a side of a pixel of the surface, on the map.
    pixel: f64,
}

fn metres_text(measures: Measures, metres: f64) -> String {
    Differences::new(measures, Some("m"), true).text(metres, 1)
}

impl Found {
    fn lowest(&self) -> Option<&RouteClearance> {
        let first = self.order.first().map(|&it| &self.clearance.routes[it]);
        first.filter(|route| route.lowest.is_some())
    }

    /// Where each route comes closest to the ground, with how close. The one chosen in the table is ringed.
    pub fn draw(
        &self,
        painter: &egui::Painter,
        window: Rect,
        placing: &Placing,
        chosen: Option<usize>,
    ) {
        let measures = sizes::measures(painter.ctx());
        let writes_all = self.order.len() <= MOST_WRITTEN;
        // The closest last, over the others.
        for (rank, &index) in self.order.iter().enumerate().rev() {
            let Some(lowest) = self.clearance.routes[index].lowest else {
                continue;
            };
            let Some(at) = placing.to_window(window, lowest.place) else {
                continue;
            };
            let is_chosen = chosen == Some(index);
            let colour = match lowest.clearance <= 0.0 {
                true => Color32::from_rgb(215, 25, 28),
                false => Color32::WHITE,
            };
            painter.circle(at, 5.0, colour, Stroke::new(2.0, Color32::BLACK));
            if is_chosen {
                painter.circle_stroke(at, 8.5, Stroke::new(2.5, Color32::WHITE));
                painter.circle_stroke(at, 10.0, Stroke::new(1.0, Color32::BLACK));
            }
            if writes_all || is_chosen || rank == 0 {
                let text = metres_text(measures, lowest.clearance);
                let text = painter.layout_no_wrap(text, FontId::proportional(13.0), Color32::WHITE);
                let place = Align2::LEFT_CENTER.anchor_size(at + vec2(16.0, 0.0), text.size());
                let behind = place.expand2(vec2(4.0, 2.0));
                painter.rect_filled(behind, 3.0, Color32::from_black_alpha(190));
                painter.galley(place.min, text, Color32::WHITE);
            }
        }
    }

    /// The table of the routes, to be saved.
    pub fn table(&self) -> Action {
        Action::SaveTable {
            table: Box::new(self.clearance.table()),
            name: format!("{}-clearance.csv", self.lines),
            sources: vec![
                self.asked.source.file.path().to_owned(),
                self.lines_file.clone(),
            ],
        }
    }
}

/// Why nothing was found.
#[derive(Clone)]
enum Trouble {
    Stopped,
    Heights(HeightsProblem),
    Other(String),
}

fn measure(
    asked: Asked,
    layer: PolygonLayer,
    open: impl FnOnce() -> Result<(InUse, Raster), String>,
    progress: &Progress,
) -> Result<Found, Trouble> {
    let (_in_use, raster) = open().map_err(Trouble::Other)?;
    let map = asked.map.as_ref();
    let placed = PlacedRaster::new(raster, map).map_err(|it| Trouble::Other(it.to_string()))?;
    let above = AboveSurface {
        band: asked.band,
        map,
        lines: &layer.features,
        lines_crs: layer.crs.as_ref(),
        said: asked.said,
        models: &heights::models(),
    };
    let found = placed.clearance(&above, &mut |done| progress.report(done));
    let clearance = found.map_err(|problem| match problem {
        ClearanceProblem::Other(error) if error.is_cancelled() => Trouble::Stopped,
        ClearanceProblem::Other(error) => Trouble::Other(error.to_string()),
        ClearanceProblem::Heights(problem) => Trouble::Heights(problem),
    })?;
    let mut order: Vec<usize> = (0..clearance.routes.len()).collect();
    let height = |&index: &usize| {
        let lowest = clearance.routes[index].lowest;
        lowest.map_or(f64::INFINITY, |lowest| lowest.clearance)
    };
    order.sort_by(|one, other| height(one).total_cmp(&height(other)));
    Ok(Found {
        order,
        clearance,
        lines: layer.name,
        lines_file: layer.features.info().path.clone(),
        pixel: placed.shorter_side(),
        asked,
    })
}

struct Running {
    asked: Asked,
    progress: Progress,
    job: Job<Result<Found, Trouble>>,
}

/// The tool, and what it has found.
#[derive(Default)]
pub struct Clearing {
    /// The layer of lines that is chosen. Until one is, the routes of a mission.
    layer: Option<LayerId>,
    running: Option<Running>,
    found: Option<Found>,
    /// What could not be measured, so that it is not tried again and again.
    failed: Option<(Asked, Trouble)>,
    /// The route that the table went to last, by its place in what was found.
    pub chosen: Option<usize>,
}

impl Clearing {
    /// What is shown on the map.
    pub fn found(&self) -> Option<&Found> {
        self.found.as_ref()
    }

    pub fn stop(&self) {
        if let Some(running) = &self.running {
            running.progress.stop();
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.running.is_none()
    }

    /// The file of a layer has changed, or the layer is gone.
    pub fn forget(&mut self, layer: LayerId) {
        let is_about = |asked: &Asked| asked.source.layer == layer || asked.lines.0 == layer;
        if let Some(running) = self.running.as_ref().filter(|it| is_about(&it.asked)) {
            running.progress.stop();
        }
        if (self.found.take_if(|found| is_about(&found.asked))).is_some() {
            self.chosen = None;
        }
        self.failed.take_if(|(asked, _)| is_about(asked));
    }

    fn receive(&mut self) {
        let Some(running) = self.running.take() else {
            return;
        };
        match running.job.result() {
            None => self.running = Some(running),
            Some(Some(Ok(found))) => self.found = Some(found),
            Some(Some(Err(trouble))) => self.failed = Some((running.asked, trouble)),
            Some(None) => {
                let trouble = Trouble::Other("This stopped unexpectedly".into());
                self.failed = Some((running.asked, trouble));
            }
        }
    }

    /// "Routes:", and then how far they are above the surface, which starts as soon as both are chosen. `downloads` says how
    /// often models have been downloaded, and whether that is going on.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        layers: &[PolygonLayer],
        map: Option<&Crs>,
        downloads: (u64, bool),
        actions: &mut Vec<Action>,
    ) {
        self.receive();
        // Those with heights first: a mission can have a line of its survey area without any.
        let flies = |layer: &&PolygonLayer| {
            let (some, above) = layer.features.has_heights();
            some || above
        };
        let chosen = |chosen: Option<LayerId>| {
            let mission = || (layers.iter()).find(|it| it.features.is_mission() && flies(it));
            (layers.iter().find(|layer| Some(layer.layer) == chosen))
                .or_else(mission)
                .or_else(|| layers.iter().find(flies))
                .or(layers.first())
        };
        let Some(layer) = chosen(self.layer) else {
            self.stop();
            self.found = None;
            self.chosen = None;
            note(
                ui,
                "Open a mission of a drone, or a file of lines with heights, as a layer: how close each comes to the surface is measured along all of it.",
            );
            return;
        };
        let mut picked = layer.layer;
        choice(ui, "Routes:", &layer.name, |ui| {
            for layer in layers {
                ui.selectable_value(&mut picked, layer.layer, &layer.name);
            }
        });
        if picked != layer.layer {
            self.layer = Some(picked);
        }
        let Some(layer) = chosen(self.layer) else {
            return;
        };
        note_heights(ui, subject);
        let ground = subject.raster;
        let asked = Asked {
            source: ground.source.clone(),
            band: subject.band,
            lines: layer.key(),
            map: map.cloned(),
            said: ground.said,
            models: downloads.0,
        };
        self.want(ui.ctx(), &asked, layer, &subject);

        let trouble = (self.failed.as_ref()).filter(|(failed, _)| *failed == asked);
        let trouble = trouble.map(|(_, trouble)| trouble.clone());
        let is_silent = matches!(trouble, Some(Trouble::Heights(HeightsProblem::NotSaid)));
        if is_silent || ground.said.is_some() {
            if is_silent {
                warning(
                    ui,
                    "Nothing says what the heights of the ground count from, so the clearance is not known. Say it here:",
                );
            }
            let picked = heights::choose_ground(ui, ground.info.middle(), ground.said);
            if let Some(picked) = picked {
                actions.push(Action::SayHeights(ground.layer(), picked));
            }
        }
        match &trouble {
            Some(Trouble::Stopped) => {
                ui.horizontal(|ui| {
                    ui.weak("Stopped.");
                    if ui.button("Measure again").clicked() {
                        self.failed = None;
                    }
                });
            }
            Some(Trouble::Heights(HeightsProblem::NotSaid)) | None => {}
            Some(Trouble::Heights(problem)) => {
                warning(ui, &format!("The clearance is not known: {problem}."));
                if let HeightsProblem::Missing(missing) = problem
                    && heights::download_button(ui, missing, downloads.1)
                {
                    actions.push(Action::DownloadModels(missing.clone()));
                }
            }
            Some(Trouble::Other(problem)) => warning(ui, problem),
        }
        if let Some(running) = &self.running {
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(running.progress.done()).desired_width(160.0));
                if ui.button("Stop").clicked() {
                    running.progress.stop();
                }
            });
        }
        self.show_found(ui, actions);
    }

    /// Starts on what is asked, once what runs is done.
    fn want(
        &mut self,
        context: &egui::Context,
        asked: &Asked,
        layer: &PolygonLayer,
        subject: &Subject,
    ) {
        let is_done = self.found.as_ref().is_some_and(|it| it.asked == *asked)
            || self.failed.as_ref().is_some_and(|it| it.0 == *asked);
        if self.found.take_if(|it| it.asked != *asked).is_some() {
            self.chosen = None;
        }
        if is_done {
            return;
        }
        if let Some(running) = &self.running {
            if running.asked != *asked {
                running.progress.stop();
                context.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        let progress = Progress::default();
        let reported = progress.clone();
        let open = subject.opener();
        let (job_asked, layer) = (asked.clone(), layer.clone());
        self.running = Some(Running {
            asked: asked.clone(),
            progress,
            job: Job::start(context, move || measure(job_asked, layer, open, &reported)),
        });
    }

    fn show_found(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let Some(found) = &self.found else {
            return;
        };
        let measures = sizes::measures(ui.ctx());
        let in_metres = found.clearance.in_metres;
        let length = |value: f64| length_text(measures, Some(Measure { value, in_metres }));
        let routes = &found.clearance.routes;
        match found.lowest() {
            Some(route) => {
                let clearance = route.lowest.map_or(f64::NAN, |it| it.clearance);
                match clearance > 0.0 {
                    true => {
                        let text = metres_text(measures, clearance);
                        ui.strong(format!("Lowest clearance: {text}, on {}", route.name));
                    }
                    false => warning(ui, &format!("{} runs into the ground.", route.name)),
                }
            }
            None => warning(ui, "None of it could be checked."),
        }
        for text in &found.clearance.notes {
            note(ui, &format!("{text}."));
        }
        let missed = |part: fn(&RouteClearance) -> f64| routes.iter().map(part).sum::<f64>();
        for (missed, why) in [
            (
                missed(|it| it.without_ground),
                "where the surface has no heights",
            ),
            (
                missed(|it| it.without_height),
                "where the lines have no heights",
            ),
        ] {
            if missed > 0.0 {
                let whole = length(routes.iter().map(|it| it.length).sum());
                let missed = length(missed);
                warning(ui, &format!("{missed} of {whole} not checked, {why}."));
            }
        }
        if routes.iter().any(|route| route.follows_ground) {
            note(
                ui,
                "Routes that follow the ground are as far above it as they were planned.",
            );
        }
        note(
            ui,
            "This checks the plan, not the flight: a drone may cut its turns, and drifts.",
        );
        if (ui.button("Save as CSV"))
            .on_hover_text("The routes, with where each comes closest and how much was checked")
            .clicked()
        {
            actions.push(found.table());
        }
        note(ui, "Click a name to go to where it comes closest.");
        let row_height = ui.spacing().interact_size.y;
        let list = ui.scope_id().with("rows of routes");
        let mut clicked = None;
        egui::ScrollArea::both()
            .id_salt("clearance of routes")
            .max_height(row_height * 16.0)
            .auto_shrink([false, true])
            .show_rows_following(ui, row_height, found.order.len() + 1, |ui, rows| {
                let grid = egui::Grid::new("routes").num_columns(4);
                (grid.striped(true).min_row_height(row_height))
                    .start_row(rows.start)
                    .show(ui, |ui| {
                        for row in rows {
                            let index = row.checked_sub(1).and_then(|row| found.order.get(row));
                            let Some(&index) = index else {
                                for title in ["Name", "Clearance", "Along", "Not checked"] {
                                    ui.strong(title);
                                }
                                ui.end_row();
                                continue;
                            };
                            let route = &routes[index];
                            let is_chosen = self.chosen == Some(index);
                            let name = egui::Button::selectable(is_chosen, &*route.name);
                            let link = in_row(ui, list, row, |ui| {
                                ui.add_enabled(route.lowest.is_some(), name)
                            });
                            if (link.on_hover_text("Shows where it comes closest")).clicked() {
                                clicked = route.lowest.map(|lowest| (index, lowest.place));
                            }
                            let lowest =
                                |text: &dyn Fn(geotiffy_core::LowestClearance) -> String| {
                                    route.lowest.map_or_else(|| "-".to_owned(), text)
                                };
                            ui.label(lowest(&|it| metres_text(measures, it.clearance)));
                            ui.label(lowest(&|it| length(it.along)));
                            let missed = route.without_ground + route.without_height;
                            ui.label(match missed > 0.0 {
                                true => length(missed),
                                false => "-".to_owned(),
                            });
                            ui.end_row();
                        }
                    });
            });
        if let Some((index, (x, y))) = clicked {
            self.chosen = Some(index);
            let around = AROUND * found.pixel;
            let area = Area {
                west: x - around,
                south: y - around,
                east: x + around,
                north: y + around,
            };
            actions.push(Action::ShowPlace(area, found.asked.map.clone()));
        }
    }
}
