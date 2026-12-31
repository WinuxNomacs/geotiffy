//! The tool "Check against points": how far a surface lies from points whose heights were surveyed. The points come from a
//! layer of the map, a file of points or a table of them. The panel gives the numbers, what may explain them and a table of
//! the points that goes to each, and each point is drawn in the colour of its difference over the map, and over the ground
//! in 3D.

use crate::app::keyboard::{Following, in_row};
use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Stroke, Ui};
use geotiffy_core::{
    AccuracyReport, Area, BandInfo, Crs, Hint, LayerId, Measures, PlacedRaster, Raster,
    SurveyCheck, SurveyedPoints, difference_colour,
};

use super::files::InUse;
use super::heights::{self, Mismatched};
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::making::sized_field;
use super::polygon_choice::{LayerKey, PolygonLayer};
use super::saving::Reporting;
use super::sizes::{self, Differences, Typed, metres_of, rounded};
use super::sources::Source;
use super::styling::choice;
use super::summing::{Subject, note_heights};
use super::view::Placing;

/// The most points drawn on the map: the others are left out, evenly.
const MOST_DRAWN: usize = 20_000;
/// How many pixels of the surface the map shows around a point that the table goes to.
const AROUND: f64 = 40.0;

/// What is checked against what.
#[derive(Clone, PartialEq)]
pub struct Asked {
    pub source: Source,
    band: usize,
    points: LayerKey,
    map: Option<Crs>,
    /// Whether the heights of the points are converted first, where they count from something else than those of the surface.
    converts: bool,
}

impl Asked {
    fn pair(&self) -> (LayerId, LayerId) {
        (self.source.layer, self.points.0)
    }
}

/// A surface checked against points, and what is drawn of it.
pub struct Checked {
    pub asked: Asked,
    pub check: SurveyCheck,
    /// Whether the surface has a coordinate system. Heights without a unit then count as metres.
    is_placed: bool,
    /// The name of the layer of points, and its file.
    points: String,
    points_file: std::path::PathBuf,
    /// The coordinate system that their file names, or that was assumed for it.
    points_crs: Option<Crs>,
    /// What is the matter when their heights count from something else than those of the surface.
    mismatched: Option<Mismatched>,
    /// The points from the largest difference down, those without one last, by their place in `check.points`.
    order: Vec<usize>,
    /// The difference that the strongest colours stand for.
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
        let points = &self.check.points;
        let step = points.len().div_ceil(MOST_DRAWN).max(1);
        let edge = Stroke::new(1.0, Color32::from_gray(30));
        for point in points.iter().step_by(step) {
            let Some(at) = placing.to_window(window, point.place) else {
                continue;
            };
            match point.difference() {
                Some(difference) => {
                    let [red, green, blue] = difference_colour(difference, self.strongest);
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

    fn differences(&self, measures: Measures) -> Differences {
        Differences::new(measures, self.check.unit.as_deref(), self.is_placed)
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
    let is_placed = raster.info().crs.is_some();
    let placed = PlacedRaster::new(raster, map).map_err(|error| error.to_string())?;
    let mut points = SurveyedPoints::of(&layer.features, layer.crs.as_ref(), map)
        .map_err(|error| format!("The points of {} cannot be used: {error}", layer.name))?;
    let info = layer.features.info();
    // One that is only the map's was not said by anyone.
    let assumed = layer.crs.filter(|crs| Some(crs) != map);
    let points_crs = info.crs.clone().or(assumed);
    let surface = placed.raster().info();
    let mismatched = (points_crs.as_ref().zip(surface.crs.as_ref()))
        .filter(|_| points.points.iter().any(|it| it.height.is_some()))
        .and_then(|(own, others)| Mismatched::between(own, others, surface.middle()));
    let way = mismatched.as_ref().filter(|_| asked.converts);
    if let Some(way) = way.and_then(Mismatched::way) {
        let models = heights::models();
        let band = surface.bands.get(asked.band - 1);
        let metres = metres_of(band.and_then(BandInfo::height_unit));
        let converted = models
            .complete(way, true, heights::CONVERT, &mut |done| {
                progress.report(done)
            })
            .and_then(|()| points.recounted(way, metres, &models));
        points = match converted {
            Ok(points) => points,
            Err(error) if error.is_cancelled() => return Ok(None),
            Err(error) => {
                return Err(format!(
                    "The heights of the points cannot be converted: {error}"
                ));
            }
        };
    }
    let check = match placed.check(asked.band, &points, &mut |done| progress.report(done)) {
        Ok(check) => check,
        Err(error) if error.is_cancelled() => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    Ok(Some(Checked {
        is_placed,
        order: check.furthest_first(),
        strongest: check.strongest(),
        check,
        points_crs,
        mismatched,
        points_file: info.path.clone(),
        points: layer.name,
        pixel: placed.shorter_side(),
        asked,
    }))
}

/// The report of a check, and the largest RMSE that is allowed.
pub struct Reported {
    checked: Arc<Checked>,
    allowed: Option<f64>,
    name: String,
}

impl Reporting for Reported {
    fn name(&self) -> &str {
        &self.name
    }

    fn write(
        &self,
        file: &std::path::Path,
        measures: Measures,
        overwrite: bool,
    ) -> Result<(), String> {
        let checked = &self.checked;
        let source = &checked.asked.source.file;
        let (_in_use, raster) = source.open()?;
        let placed = PlacedRaster::new(raster, checked.asked.map.as_ref());
        let placed = placed.map_err(|error| error.to_string())?;
        let points_name = checked.points_file.file_name();
        let points_name = points_name.map(|name| name.to_string_lossy());
        let report = placed.accuracy_report(&AccuracyReport {
            units: Some(measures),
            check: &checked.check,
            band: checked.asked.band,
            points: points_name.as_deref().unwrap_or(&checked.points),
            points_crs: checked.points_crs.as_ref(),
            allowed: self.allowed,
        });
        let report = report.map_err(|error| error.to_string())?;
        let mut sources = vec![source.path()];
        sources.extend(Some(&*checked.points_file).filter(|file| !file.as_os_str().is_empty()));
        (report.save(file, &sources, overwrite)).map_err(|error| error.to_string())
    }
}

struct Running {
    asked: Asked,
    progress: Progress,
    job: Job<Result<Option<Checked>, String>>,
}

/// The tool, and what it has found.
pub struct Surveying {
    /// The layer of points that is chosen. Until one is, the first one.
    layer: Option<LayerId>,
    running: Option<Running>,
    checked: Option<Arc<Checked>>,
    problem: Option<String>,
    /// What could not be checked, so that it is not tried again and again.
    failed: Option<Asked>,
    /// The point that the table went to last, by its place in the points checked.
    pub chosen: Option<usize>,
    /// The largest RMSE that is allowed.
    allowed: Typed,
    /// A surface and its points whose heights count from different things, and whether those of the points are converted or
    /// left as they are, once the user has said it.
    settled: Option<((LayerId, LayerId), bool)>,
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
            allowed: Typed::default(),
            settled: None,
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
    pub fn forget(&mut self, layer: LayerId) {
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
            Some(None) => {
                self.failed = Some(running.asked);
                self.problem = Some("This stopped unexpectedly".into());
            }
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
        let chosen = |chosen: Option<LayerId>| {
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
        self.show_allowed(ui, subject);
        note_heights(ui, subject);
        let asked = self.check(ui.ctx(), subject, layer, map);
        self.show_outcome(ui, &asked, actions);
    }

    /// Checks a surface against the points of a layer, unless that is done or running. Returns what is asked.
    pub fn check(
        &mut self,
        context: &egui::Context,
        subject: Subject,
        layer: &PolygonLayer,
        map: Option<&Crs>,
    ) -> Asked {
        self.receive();
        self.layer = Some(layer.layer);
        let asked = Asked {
            source: subject.raster.source.clone(),
            band: subject.band,
            points: layer.key(),
            map: map.cloned(),
            converts: self.settled == Some(((subject.raster.layer(), layer.layer), true)),
        };
        self.want(context, asked.clone(), layer, &subject);
        asked
    }

    /// What was found of what is asked.
    pub fn found(&self, asked: &Asked) -> Option<&Arc<Checked>> {
        self.checked.as_ref().filter(|it| it.asked == *asked)
    }

    /// Whether the heights count from different things and the user has yet to say what to do about it.
    pub fn is_unsettled(&self, asked: &Asked) -> bool {
        let is_mismatched = (self.found(asked)).is_some_and(|it| it.mismatched.is_some());
        is_mismatched && self.settled.is_none_or(|(pair, _)| pair != asked.pair())
    }

    /// Whether the user goes on with heights that count from different things.
    pub fn is_left_as_is(&self, asked: &Asked) -> bool {
        self.settled == Some((asked.pair(), false))
    }

    /// Says so when the heights of the points count from something else than those of the surface, or were converted, with what
    /// can be done about it. Returns whether the user settled it.
    pub fn show_heights(&mut self, ui: &mut Ui, asked: &Asked, asks: bool) -> bool {
        let failed = asked.converts && self.failed.as_ref() == Some(asked);
        let found = self.found(asked).cloned();
        let mismatched = found.as_ref().and_then(|it| it.mismatched.as_ref());
        let mut settled = None;
        if let Some((from, to)) = found.as_ref().and_then(|it| it.check.converted) {
            note(
                ui,
                &format!("The heights of the points were converted from {from} to {to}."),
            );
        } else if let Some(mismatched) = mismatched {
            mismatched.show(ui, "the points", "the surface");
            if mismatched.way().is_some() {
                let hint = "Only for the check: the file of the points stays as it is";
                if ui.button(heights::CONVERT).on_hover_text(hint).clicked() {
                    settled = Some(true);
                }
            }
            if asks && ui.button(heights::LEAVE).clicked() {
                settled = Some(false);
            }
        }
        let is_converted = failed || found.is_some_and(|it| it.check.converted.is_some());
        if is_converted && ui.button("Use them as they were").clicked() {
            settled = Some(false);
        }
        if let Some(converts) = settled {
            self.settled = Some((asked.pair(), converts));
        }
        settled.is_some()
    }

    /// Why what is asked could not be checked.
    pub fn problem_with(&self, asked: &Asked) -> Option<&str> {
        let is_it = self.failed.as_ref() == Some(asked);
        self.problem.as_deref().filter(|_| is_it)
    }

    /// "Largest RMSE allowed:"
    pub fn show_allowed(&mut self, ui: &mut Ui, subject: Subject) {
        let differences = subject.differences(sizes::measures(ui.ctx()));
        self.allowed.show_in(differences.shown);
        let hint = "What the job asks for. The numbers and the report then say whether it is met. Empty asks for nothing";
        sized_field(
            ui,
            "Largest RMSE allowed:",
            &mut self.allowed,
            "not asked for",
            hint,
        );
    }

    /// The largest RMSE that is allowed, when one is, or what is wrong with it.
    pub fn allowed(&self) -> Result<Option<&Typed>, &'static str> {
        if self.allowed.is_empty() {
            return Ok(None);
        }
        let is_right = self.allowed.metric().is_some_and(|allowed| allowed > 0.0);
        is_right
            .then_some(Some(&self.allowed))
            .ok_or("The largest RMSE allowed has to be a number more than 0, or empty.")
    }

    /// The same in the unit of the surface that was checked.
    fn allowed_of(&self, checked: &Checked) -> Result<Option<f64>, &'static str> {
        let unit = checked.check.unit.as_deref();
        let allowed = self.allowed()?;
        Ok(allowed.and_then(|allowed| allowed.of_file(unit, checked.is_placed)))
    }

    /// The report of what is shown, when there is anything to report.
    pub fn report(&self) -> Option<Arc<Reported>> {
        let checked = self.checked.clone()?;
        checked.check.summary?;
        let info = checked.asked.source.file.path().file_stem();
        let name = info.unwrap_or_default().to_string_lossy();
        Some(Arc::new(Reported {
            allowed: self.allowed_of(&checked).ok()?,
            name: format!("{name}-accuracy.html"),
            checked,
        }))
    }

    /// How far the check is, or what it found, with the files to save.
    pub fn show_outcome(&mut self, ui: &mut Ui, asked: &Asked, actions: &mut Vec<Action>) {
        if let Some(running) = &self.running {
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(running.progress.done()).desired_width(160.0));
                if ui.button("Stop").clicked() {
                    running.progress.stop();
                }
            });
        }
        if self.failed.as_ref() == Some(asked) && self.problem.is_none() {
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
        self.show_heights(ui, asked, false);
        let Some(checked) = self.checked.clone() else {
            return;
        };
        let differences = checked.differences(sizes::measures(ui.ctx()));
        show_numbers(ui, &checked, &differences);
        match (self.allowed_of(&checked), &checked.check.summary) {
            (Err(problem), _) => warning(ui, problem),
            (Ok(Some(allowed)), Some(summary)) => {
                let allowed_text = differences.text(allowed, 3);
                match summary.rmse <= allowed {
                    true => note(
                        ui,
                        &format!("The RMSE is within the {allowed_text} allowed."),
                    ),
                    false => warning(
                        ui,
                        &format!("The RMSE is more than the {allowed_text} allowed."),
                    ),
                }
            }
            _ => {}
        }
        ui.horizontal_wrapped(|ui| {
            let report = self.report();
            let button = egui::Button::new("Save the report");
            let hint = "A page to print or send: the numbers, a picture with the points, and a table of them";
            let button = ui.add_enabled(report.is_some(), button).on_hover_text(hint);
            if let Some(report) = report.filter(|_| button.clicked()) {
                actions.push(Action::SaveReport(report));
            }
            if ui
                .button("Save as CSV")
                .on_hover_text(
                    "The points, with the heights of the surface there and the differences",
                )
                .clicked()
            {
                actions.push(checked.table());
            }
        });
        self.show_points(ui, &checked, &differences, actions);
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
    fn show_points(
        &mut self,
        ui: &mut Ui,
        checked: &Checked,
        differences: &Differences,
        actions: &mut Vec<Action>,
    ) {
        let check = &checked.check;
        let has_heights = check.without_height < check.points.len();
        let text = match has_heights {
            true => format!(
                "Blue where the surface lies below a point, red where it lies above, the strongest from {} on. Click a name to go there.",
                differences.text(checked.strongest, 3)
            ),
            false => "Click a name to go there.".to_owned(),
        };
        note(ui, &text);
        let titles: &[&str] = match has_heights {
            true => &["Name", "Height", "Surface", "Difference"],
            false => &["Name", "Surface"],
        };
        let value = |value: Option<f64>| {
            value.map_or_else(|| "-".to_owned(), |value| rounded(differences.of(value), 3))
        };
        let height = ui.spacing().interact_size.y;
        let list = ui.scope_id().with("rows of points");
        egui::ScrollArea::both()
            .id_salt("checked points")
            .max_height(height * 16.0)
            .auto_shrink([false, true])
            .show_rows_following(ui, height, checked.order.len() + 1, |ui, rows| {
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
                            let is_chosen = self.chosen == Some(index);
                            let link =
                                in_row(ui, list, row, |ui| ui.selectable_label(is_chosen, name));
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

fn show_numbers(ui: &mut Ui, checked: &Checked, differences: &Differences) {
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
    let length = |value: f64| differences.text(value, 3);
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
        let hint = hint.times(differences.of(1.0));
        warning(ui, &hint.text(Some(&differences.shown.name)));
        if matches!(hint, Hint::Geoid { .. }) && checked.mismatched.is_none() {
            note(
                ui,
                "The tool \"Convert heights\" of the panel \"Analyse\" counts either from what the other does.",
            );
        }
    }
}
