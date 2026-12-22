//! The tool "Check against points": how far a surface lies from points whose heights were surveyed. The points come from a
//! layer of the map, a file of points or a table of them. The panel gives the numbers, what may explain them and a table of
//! the points that goes to each, and each point is drawn in the colour of its difference over the map, and over the ground
//! in 3D.

use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Stroke, Ui};
use geotiffy_core::{Area, Crs, PlacedRaster, Ramp, Raster, SurveyCheck, SurveyedPoints};

use super::files::InUse;
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::polygon_choice::{LayerKey, PolygonLayer};
use super::sources::Source;
use super::status::number_text;
use super::styling::choice;
use super::summing::Subject;
use super::view::Placing;

/// The most points drawn on the map: the others are left out, evenly.
const MOST_DRAWN: usize = 20_000;
/// How many pixels of the surface the map shows around a point that the table goes to.
const AROUND: f64 = 40.0;
/// How far from the middle of Vik the colours go, of 127.5: its ends are too dark to see on the map.
const SPAN: f64 = 100.0;

/// What is checked against what.
#[derive(Clone, PartialEq)]
pub struct Asked {
    pub source: Source,
    band: usize,
    points: LayerKey,
    map: Option<Crs>,
}

/// A surface checked against points, and what is drawn of it.
pub struct Checked {
    pub asked: Asked,
    pub check: SurveyCheck,
    /// The name of the layer of points, and its file.
    points: String,
    points_file: std::path::PathBuf,
    /// The points from the largest difference down, those without one last, by their place in `check.points`.
    order: Vec<usize>,
    /// The difference that the strongest colours stand for: three times one that two in three are within, which is about three
    /// standard deviations for errors that are spread normally, so that a few far off stand out and do not make all others
    /// look alike.
    strongest: f64,
    /// The length of a side of a pixel of the surface, on the map.
    pixel: f64,
}

impl Checked {
    /// Each point in the window, in the colour of its difference: a point without one is hollow. The one chosen in the
    /// table is ringed.
    pub fn draw(
        &self,
        painter: &egui::Painter,
        window: Rect,
        placing: &Placing,
        chosen: Option<usize>,
    ) {
        let colours = Ramp::Vik.colours();
        let points = &self.check.points;
        let step = points.len().div_ceil(MOST_DRAWN).max(1);
        let edge = Stroke::new(1.0, Color32::from_gray(30));
        for point in points.iter().step_by(step) {
            let Some(at) = placing.to_window(window, point.place) else {
                continue;
            };
            match point.difference() {
                Some(difference) => {
                    let share = (difference / self.strongest).clamp(-1.0, 1.0);
                    let [red, green, blue] = colours[(127.5 + share * SPAN).round() as usize];
                    painter.circle(at, 4.5, Color32::from_rgb(red, green, blue), edge);
                }
                None => {
                    painter.circle_stroke(at, 4.0, Stroke::new(1.5, Color32::from_gray(30)));
                }
            }
        }
        if let Some(point) = chosen.and_then(|index| points.get(index))
            && let Some(at) = placing.to_window(window, point.place)
        {
            painter.circle_stroke(at, 8.0, Stroke::new(2.5, Color32::WHITE));
            painter.circle_stroke(at, 9.5, Stroke::new(1.0, Color32::BLACK));
        }
    }

    /// The table of the points, to be saved.
    pub fn table(&self) -> Action {
        let mut sources = vec![self.asked.source.file.path().to_owned()];
        if !self.points_file.as_os_str().is_empty() {
            sources.push(self.points_file.clone());
        }
        Action::SaveTable {
            table: Box::new(self.check.table()),
            name: format!("{}-checked.csv", self.points),
            sources,
        }
    }
}

/// Checks the surface. `None` when it was stopped.
fn check(
    asked: Asked,
    layer: PolygonLayer,
    open: impl FnOnce() -> Result<(InUse, Raster), String>,
    progress: &Progress,
) -> Result<Option<Checked>, String> {
    let (_in_use, raster) = open()?;
    let map = asked.map.as_ref();
    let placed = PlacedRaster::new(raster, map).map_err(|error| error.to_string())?;
    let points = SurveyedPoints::of(&layer.features, layer.crs.as_ref(), map)
        .map_err(|error| format!("The points of {} cannot be used: {error}", layer.name))?;
    let check = match placed.check(asked.band, &points, &mut |done| progress.report(done)) {
        Ok(check) => check,
        Err(error) if error.is_cancelled() => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let size = |index: usize| check.points[index].difference().map(f64::abs);
    let mut order: Vec<usize> = (0..check.points.len()).collect();
    order.sort_by(|&one, &other| match (size(one), size(other)) {
        (Some(one), Some(other)) => other.total_cmp(&one),
        (one, other) => other.is_some().cmp(&one.is_some()),
    });
    let sizes: Vec<f64> = order.iter().map_while(|&index| size(index)).collect();
    let strongest = match sizes.len() {
        0 => 1.0,
        count => 3.0 * sizes[count - 1 - (count - 1) * 68 / 100],
    };
    Ok(Some(Checked {
        asked,
        check,
        points_file: layer.features.info().path.clone(),
        points: layer.name,
        order,
        strongest: strongest.max(f64::EPSILON),
        pixel: placed.shorter_side(),
    }))
}

struct Running {
    asked: Asked,
    progress: Progress,
    job: Job<Result<Option<Checked>, String>>,
}

/// The tool, and what it has found.
pub struct Surveying {
    /// The layer of points that is chosen. Until one is, the first one.
    layer: Option<geotiffy_core::LayerId>,
    running: Option<Running>,
    checked: Option<Arc<Checked>>,
    problem: Option<String>,
    /// What could not be checked, so that it is not tried again and again.
    failed: Option<Asked>,
    /// The point that the table went to last, by its place in the points checked.
    pub chosen: Option<usize>,
}

impl Surveying {
    pub fn new() -> Self {
        Surveying {
            layer: None,
            running: None,
            checked: None,
            problem: None,
            failed: None,
            chosen: None,
        }
    }

    /// What is shown on the map.
    pub fn checked(&self) -> Option<&Arc<Checked>> {
        self.checked.as_ref()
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
    pub fn forget(&mut self, layer: geotiffy_core::LayerId) {
        let is_about = |asked: &Asked| asked.source.layer == layer || asked.points.0 == layer;
        if let Some(running) = self.running.as_ref().filter(|it| is_about(&it.asked)) {
            running.progress.stop();
        }
        if (self.checked.take_if(|checked| is_about(&checked.asked))).is_some() {
            self.chosen = None;
        }
        self.failed.take_if(|asked| is_about(asked));
    }

    fn receive(&mut self) {
        let Some(running) = self.running.take() else {
            return;
        };
        match running.job.result() {
            None => self.running = Some(running),
            Some(Some(Ok(Some(checked)))) => {
                self.checked = Some(Arc::new(checked));
                self.problem = None;
                self.chosen = None;
            }
            // Stopped: it is not tried again until something changes.
            Some(Some(Ok(None))) => self.failed = Some(running.asked),
            Some(Some(Err(problem))) => {
                self.problem = Some(problem);
                self.failed = Some(running.asked);
            }
            Some(None) => self.problem = Some("This stopped unexpectedly".into()),
        }
    }

    /// "Points:", and then the check of the surface against them, which starts as soon as both are chosen.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        layers: &[PolygonLayer],
        map: Option<&Crs>,
        actions: &mut Vec<Action>,
    ) {
        self.receive();
        let chosen = |chosen: Option<geotiffy_core::LayerId>| {
            let layer = layers.iter().find(|layer| Some(layer.layer) == chosen);
            layer.or(layers.first())
        };
        let Some(layer) = chosen(self.layer) else {
            self.forget_all();
            note(
                ui,
                "Open a file of points, or a table of them, as a layer: the surface is checked against the heights surveyed there.",
            );
            return;
        };
        self.layer = Some(layer.layer);
        choice(ui, "Points:", &layer.name, |ui| {
            for layer in layers {
                ui.selectable_value(&mut self.layer, Some(layer.layer), &layer.name);
            }
        });
        let Some(layer) = chosen(self.layer) else {
            return;
        };
        let asked = Asked {
            source: subject.raster.source.clone(),
            band: subject.band,
            points: layer.key(),
            map: map.cloned(),
        };
        self.want(ui.ctx(), asked.clone(), layer, &subject);
        if let Some(running) = &self.running {
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(running.progress.done()).desired_width(160.0));
                if ui.button("Stop").clicked() {
                    running.progress.stop();
                }
            });
        }
        if self.failed.as_ref() == Some(&asked) && self.problem.is_none() {
            ui.horizontal(|ui| {
                ui.weak("Stopped.");
                if ui.button("Check again").clicked() {
                    self.failed = None;
                }
            });
        }
        if let Some(problem) = &self.problem {
            warning(ui, problem);
        }
        let Some(checked) = self.checked.clone() else {
            return;
        };
        show_numbers(ui, &checked, subject.unit());
        if ui
            .button("Save as CSV")
            .on_hover_text("The points, with the heights of the surface there and the differences")
            .clicked()
        {
            actions.push(checked.table());
        }
        self.show_points(ui, &checked, actions);
    }

    /// No layer of points is left: nothing is shown.
    fn forget_all(&mut self) {
        self.stop();
        self.checked = None;
        self.chosen = None;
        self.problem = None;
    }

    /// Starts on what is asked, once what runs is done. What was shown stays until the new numbers come.
    fn want(
        &mut self,
        context: &egui::Context,
        asked: Asked,
        layer: &PolygonLayer,
        subject: &Subject,
    ) {
        let is_shown = (self.checked.as_ref()).is_some_and(|checked| checked.asked == asked);
        if is_shown || self.failed.as_ref() == Some(&asked) {
            return;
        }
        if self.checked.is_some() {
            self.checked = None;
            self.chosen = None;
        }
        if let Some(running) = &self.running {
            if running.asked != asked {
                running.progress.stop();
                context.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        self.problem = None;
        let progress = Progress::default();
        let reported = progress.clone();
        let open = subject.opener();
        let (job_asked, layer) = (asked.clone(), layer.clone());
        self.running = Some(Running {
            asked,
            progress,
            job: Job::start(context, move || check(job_asked, layer, open, &reported)),
        });
    }

    /// The points from the largest difference down: a click on a name goes there on the map.
    fn show_points(&mut self, ui: &mut Ui, checked: &Checked, actions: &mut Vec<Action>) {
        let check = &checked.check;
        let has_heights = check.without_height < check.points.len();
        let text = match has_heights {
            true => format!(
                "Blue where the surface lies below a point, red where it lies above, the strongest from {} on. Click a name to go there.",
                rounded(checked.strongest)
            ),
            false => "Click a name to go there.".to_owned(),
        };
        note(ui, &text);
        let titles: &[&str] = match has_heights {
            true => &["Name", "Height", "Surface", "Difference"],
            false => &["Name", "Surface"],
        };
        let value = |value: Option<f64>| value.map_or_else(|| "-".to_owned(), rounded);
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::both()
            .id_salt("checked points")
            .max_height(height * 16.0)
            .auto_shrink([false, true])
            .show_rows(ui, height, checked.order.len() + 1, |ui, rows| {
                let grid = egui::Grid::new("points").num_columns(titles.len());
                grid.striped(true)
                    .min_row_height(height)
                    .start_row(rows.start)
                    .show(ui, |ui| {
                        for row in rows {
                            let Some(&index) =
                                row.checked_sub(1).and_then(|row| checked.order.get(row))
                            else {
                                for title in titles {
                                    ui.strong(*title);
                                }
                                ui.end_row();
                                continue;
                            };
                            let point = &check.points[index];
                            let name = match &point.name {
                                Some(name) => name.to_string(),
                                None => format!("Point {}", index + 1),
                            };
                            let link = ui.selectable_label(self.chosen == Some(index), name);
                            if link.on_hover_text("Shows this point on the map").clicked() {
                                self.chosen = Some(index);
                                let (x, y) = point.place;
                                let around = AROUND * checked.pixel;
                                let area = Area {
                                    west: x - around,
                                    south: y - around,
                                    east: x + around,
                                    north: y + around,
                                };
                                actions.push(Action::ShowPlace(area, checked.asked.map.clone()));
                            }
                            if has_heights {
                                ui.label(value(point.height));
                            }
                            ui.label(value(point.surface));
                            if has_heights {
                                ui.label(value(point.difference()));
                            }
                            ui.end_row();
                        }
                    });
            });
    }
}

/// A height or a difference to three places, without the zeros at its end.
fn rounded(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    number_text(if rounded == 0.0 { 0.0 } else { rounded })
}

fn show_numbers(ui: &mut Ui, checked: &Checked, unit: Option<&str>) {
    let check = &checked.check;
    let count = check.points.len();
    let mut apart = Vec::new();
    for (number, what) in [
        (check.outside, "beside the surface"),
        (check.on_no_data, "on pixels without data"),
        (check.without_height, "without a height"),
    ] {
        if number > 0 {
            apart.push(format!("{number} {what}"));
        }
    }
    let points = match count {
        1 => "1 point".to_owned(),
        count => format!("{count} points"),
    };
    let text = match apart.is_empty() {
        true => format!("{points} in {}.", checked.points),
        false => format!(
            "{points} in {}, of which {}.",
            checked.points,
            apart.join(", ")
        ),
    };
    note(ui, &text);
    let length = |value: f64| match unit.filter(|unit| !unit.is_empty()) {
        Some(unit) => format!("{} {unit}", rounded(value)),
        None => rounded(value),
    };
    if let Some(summary) = &check.summary {
        note(
            ui,
            "The difference is the height of the surface less that of the point.",
        );
        let largest = &check.points[summary.largest];
        let largest_name = match &largest.name {
            Some(name) => name.to_string(),
            None => format!("point {}", summary.largest + 1),
        };
        let largest_text = match largest.difference() {
            Some(difference) => format!("{} at {largest_name}", length(difference)),
            None => largest_name,
        };
        egui::Grid::new("survey numbers").show(ui, |ui| {
            for (label, value) in [
                ("Compared", summary.count.to_string()),
                ("Mean difference", length(summary.mean)),
                ("Standard deviation", length(summary.spread)),
                ("RMSE", length(summary.rmse)),
                ("Mean absolute", length(summary.mean_absolute)),
                ("Largest", largest_text),
            ] {
                ui.label(label);
                ui.label(value);
                ui.end_row();
            }
        });
    }
    for hint in &check.hints {
        warning(ui, &hint.text(unit));
    }
}
