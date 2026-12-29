//! The questions of the tool "Water flow": where water from a place goes, and what drains to one. The flow of the layer is
//! worked out once, at the first click, and kept while its file is unchanged. Then the way of the water follows the pointer
//! over the map, and a click keeps it; what drains to a place takes a click. Both are drawn over the map, and over the ground
//! in 3D.

use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Stroke, Ui};
use geotiffy_core::{
    Crs, Downhill, FlowField, LEAST_DEPTH, LayerId, MOST_SNAP, MaskGrid, Measure, Outlet,
    PlacedRaster, Raster, VectorStyle, Watershed,
};

use super::files::InUse;
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::making::sized_field;
use super::overlay::{Grid, Overlay};
use super::sizes::{self, Differences, Typed, area_text, length_text, rounded};
use super::sources::Source;
use super::styling::choice;
use super::summing::{Subject, note_feet};
use super::view::Placing;

/// How far a place is moved onto a stream, in points of the window.
const SNAP: f64 = 10.0;
/// The most cells of the picture of a watershed along a side.
const PICTURE: usize = 1024;
/// How much the picture hides of what lies below it.
const FILL: u8 = 70;
/// The most points of the way of the water that are drawn: the others are left out, evenly.
const MOST_DRAWN: usize = 4000;
const WATER: Color32 = Color32::from_rgb(20, 90, 200);
const SHED: Color32 = Color32::from_rgb(230, 120, 20);

/// What the tool does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ask {
    #[default]
    Downhill,
    DrainsTo,
    Files,
}

impl Ask {
    const ALL: [Ask; 3] = [Ask::Downhill, Ask::DrainsTo, Ask::Files];

    fn name(self) -> &'static str {
        match self {
            Ask::Downhill => "Where does it flow?",
            Ask::DrainsTo => "What drains to here?",
            Ask::Files => "Make files",
        }
    }
}

/// The flow of a band of a layer.
struct Field {
    source: Source,
    band: usize,
    field: FlowField,
}

/// What is asked about a place.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Question {
    Downhill {
        least_depth: f64,
    },
    /// With how much of the map a point of the window shows there.
    DrainsTo {
        scale: f64,
    },
}

#[derive(Clone, PartialEq)]
pub struct Asked {
    pub source: Source,
    band: usize,
    /// On the map.
    place: (f64, f64),
    map: Option<Crs>,
    question: Question,
    /// Whether it was clicked, and does not follow the pointer.
    is_fixed: bool,
}

impl Asked {
    /// Whether it was clicked, and does not follow the pointer.
    pub fn is_fixed(&self) -> bool {
        self.is_fixed
    }
}

pub enum Answer {
    Downhill(Downhill),
    DrainsTo {
        watershed: Box<Watershed>,
        picture: Box<Overlay>,
        /// The edges of the watershed, on the map.
        outline: Vec<[(f64, f64); 2]>,
    },
}

/// What was found, and what is drawn of it.
pub struct Found {
    pub asked: Asked,
    pub answer: Answer,
    unit: Option<String>,
}

impl Found {
    /// The name of the file it is written to at first, and the look of its layer.
    pub fn file(&self) -> (&'static str, VectorStyle) {
        let mut look = VectorStyle::nth(0);
        match &self.answer {
            Answer::Downhill(_) => {
                look.colour = [WATER.r(), WATER.g(), WATER.b()];
                look.width = 2.5;
                ("downhill", look)
            }
            Answer::DrainsTo { .. } => {
                look.colour = [SHED.r(), SHED.g(), SHED.b()];
                look.width = 2.0;
                look.fill = 0.0;
                ("watershed", look)
            }
        }
    }

    /// Writes the line or the polygon.
    pub fn write(&self, file: &std::path::Path, overwrite: bool) -> Result<(), String> {
        let source = self.asked.source.file.path();
        let written = match &self.answer {
            Answer::Downhill(way) => way.write(file, self.asked.map.as_ref(), &[source], overwrite),
            Answer::DrainsTo { watershed, .. } => watershed.write(file, &[source], overwrite),
        };
        written.map_err(|error| format!("It cannot be written: {error}"))
    }

    /// Over the flat map, under what the tools draw.
    pub fn draw_picture(&self, painter: &egui::Painter, window: Rect, view: super::view::View) {
        if let Answer::DrainsTo { picture, .. } = &self.answer {
            picture.draw(painter, window, view);
        }
    }

    /// The way of the water, dashed through the hollows where it gathers, or the edge of what drains to a place: over the map,
    /// or over the ground in 3D.
    pub fn draw(&self, painter: &egui::Painter, window: Rect, placing: &Placing) {
        let casing = Stroke::new(4.5, Color32::WHITE);
        let ring = Stroke::new(2.0, Color32::WHITE);
        match &self.answer {
            Answer::Downhill(way) => {
                let step = way.line.len().div_ceil(MOST_DRAWN).max(1);
                let in_hollow = |index: usize| {
                    (way.hollows.iter())
                        .any(|hollow| (hollow.points.0..hollow.points.1).contains(&index))
                };
                let at = |index: usize| placing.to_window(window, way.line[index]);
                // Stretches of points in the window, each through hollows or not; a place out of sight ends one.
                let mut stretches: Vec<(Vec<egui::Pos2>, bool)> = Vec::new();
                let mut index = 0;
                while index < way.line.len() {
                    // The piece that leads to the point.
                    let is_hollow = index > 0 && in_hollow(index - 1);
                    match (at(index), stretches.last_mut()) {
                        (Some(point), Some((points, was_hollow))) if *was_hollow == is_hollow => {
                            points.push(point);
                        }
                        (Some(point), last) => {
                            // A new stretch begins where the last one ends.
                            let mut points = (last.and_then(|(points, _)| points.last().copied()))
                                .into_iter()
                                .collect::<Vec<_>>();
                            points.push(point);
                            stretches.push((points, is_hollow));
                        }
                        (None, _) => stretches.push((Vec::new(), is_hollow)),
                    }
                    index = match index + 1 == way.line.len() {
                        true => index + 1,
                        false => (index + step).min(way.line.len() - 1),
                    };
                }
                for (points, _) in &stretches {
                    painter.add(egui::Shape::line(points.clone(), casing));
                }
                for (points, is_hollow) in stretches {
                    let stroke = Stroke::new(2.5, WATER);
                    match is_hollow {
                        true => painter.extend(egui::Shape::dashed_line(&points, stroke, 5.0, 4.0)),
                        false => _ = painter.add(egui::Shape::line(points, stroke)),
                    }
                }
                if let Some(start) = at(0) {
                    painter.circle(start, 5.0, WATER, ring);
                }
                if let Some(hollow) = way.hollows.first()
                    && let Some(deepest) = placing.to_window(window, hollow.deepest)
                {
                    painter.circle(deepest, 5.0, Color32::from_rgb(15, 50, 110), ring);
                }
            }
            Answer::DrainsTo {
                watershed, outline, ..
            } => {
                let pieces: Vec<[egui::Pos2; 2]> = (outline.iter())
                    .filter_map(|[from, to]| {
                        Some([
                            placing.to_window(window, *from)?,
                            placing.to_window(window, *to)?,
                        ])
                    })
                    .collect();
                for piece in &pieces {
                    painter.line_segment(*piece, Stroke::new(4.0, Color32::WHITE));
                }
                for piece in pieces {
                    painter.line_segment(piece, Stroke::new(2.0, SHED));
                }
                if let Some(outlet) = placing.to_window(window, watershed.outlet) {
                    painter.circle(outlet, 5.0, SHED, ring);
                }
            }
        }
    }
}

/// Works out the flow of a band. `None` when it was stopped.
fn work_out(
    band: usize,
    open: impl FnOnce() -> Result<(InUse, Raster), String>,
    progress: &Progress,
) -> Result<Option<FlowField>, String> {
    let (_in_use, raster) = open()?;
    match raster.flow_field(band, &mut |done| progress.report(done)) {
        Ok(field) => Ok(Some(field)),
        Err(error) if error.is_cancelled() => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Answers a question about a place. `None` when it was stopped.
fn answer(
    asked: Asked,
    field: &FlowField,
    open: impl FnOnce() -> Result<(InUse, Raster), String>,
    unit: Option<String>,
    progress: &Progress,
) -> Result<Option<Found>, String> {
    let (_in_use, raster) = open()?;
    let placed =
        PlacedRaster::new(raster, asked.map.as_ref()).map_err(|error| error.to_string())?;
    let on_progress = &mut |done| progress.report(done);
    let found = match asked.question {
        Question::Downhill { least_depth } => {
            let way = placed.downhill(field, asked.band, asked.place, least_depth, on_progress);
            way.map(Answer::Downhill)
        }
        Question::DrainsTo { scale } => {
            let side = placed.shorter_side();
            let snap = match side > 0.0 && scale.is_finite() {
                true => (SNAP * scale / side).round().clamp(0.0, MOST_SNAP as f64) as usize,
                false => 0,
            };
            match placed.drains_to(field, asked.place, snap, on_progress) {
                Ok(watershed) => {
                    let grid = watershed.grid(PICTURE);
                    let fill = Color32::from_rgba_unmultiplied(SHED.r(), SHED.g(), SHED.b(), FILL);
                    let pixels = (grid.cells.iter())
                        .map(|&is_in| if is_in { fill } else { Color32::TRANSPARENT })
                        .collect();
                    let map = asked.map.as_ref();
                    let picture = Overlay::new("watershed", &grid_of(&grid), pixels, map)?;
                    let outline = outline(&grid, map)?;
                    Ok(Answer::DrainsTo {
                        watershed: Box::new(watershed),
                        picture: Box::new(picture),
                        outline,
                    })
                }
                Err(error) => Err(error),
            }
        }
    };
    match found {
        Ok(answer) => Ok(Some(Found {
            asked,
            answer,
            unit,
        })),
        Err(error) if error.is_cancelled() => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn grid_of(grid: &MaskGrid) -> Grid<'_> {
    Grid {
        width: grid.width,
        height: grid.height,
        transform: grid.transform,
        crs: grid.crs.as_ref(),
    }
}

/// The edges between the cells of a watershed and those around it, joined along rows and columns, on the map.
fn outline(grid: &MaskGrid, map: Option<&Crs>) -> Result<Vec<[(f64, f64); 2]>, String> {
    let (width, height) = (grid.width, grid.height);
    let is_in = |column: isize, row: isize| {
        (0..width as isize).contains(&column)
            && (0..height as isize).contains(&row)
            && grid.cells[row as usize * width + column as usize]
    };
    let mut edges: Vec<[(f64, f64); 2]> = Vec::new();
    // Along the top of each row, and then along the left of each column, from one corner of a cell to the next.
    for row in 0..=height as isize {
        let mut from = None;
        for column in 0..=width as isize {
            let is_edge = column < width as isize && is_in(column, row) != is_in(column, row - 1);
            match (is_edge, from) {
                (true, None) => from = Some(column),
                (false, Some(start)) => {
                    edges.push([(start as f64, row as f64), (column as f64, row as f64)]);
                    from = None;
                }
                _ => {}
            }
        }
    }
    for column in 0..=width as isize {
        let mut from = None;
        for row in 0..=height as isize {
            let is_edge = row < height as isize && is_in(column, row) != is_in(column - 1, row);
            match (is_edge, from) {
                (true, None) => from = Some(row),
                (false, Some(start)) => {
                    edges.push([(column as f64, start as f64), (column as f64, row as f64)]);
                    from = None;
                }
                _ => {}
            }
        }
    }
    let ends: Vec<(f64, f64)> = edges.iter().flatten().copied().collect();
    let placed = grid_of(grid).on_map(ends, map)?;
    Ok((placed.chunks(2))
        .filter_map(|ends| Some([ends[0]?, ends[1]?]))
        .collect())
}

struct WorkingOut {
    source: Source,
    band: usize,
    progress: Progress,
    job: Job<Result<Option<FlowField>, String>>,
}

struct Running {
    asked: Asked,
    progress: Progress,
    job: Job<Result<Option<Found>, String>>,
}

/// The tool, and what it has found.
pub struct Flowing {
    pub ask: Ask,
    least_depth: Typed,
    /// Where the pointer is over the map, with how much of the map a point of the window shows: set by the map each frame.
    pub pointer: Option<((f64, f64), f64)>,
    /// A place clicked on the map, until the panel has seen it.
    pub clicked: Option<((f64, f64), f64)>,
    /// Where the question stays, once clicked.
    fixed: Option<((f64, f64), f64)>,
    field: Option<Arc<Field>>,
    working_out: Option<WorkingOut>,
    running: Option<Running>,
    found: Option<Arc<Found>>,
    problem: Option<String>,
    /// What could not be answered, so that it is not tried again and again.
    failed: Option<Asked>,
}

impl Flowing {
    pub fn new() -> Self {
        Flowing {
            ask: Ask::default(),
            least_depth: Typed::default(),
            pointer: None,
            clicked: None,
            fixed: None,
            field: None,
            working_out: None,
            running: None,
            found: None,
            problem: None,
            failed: None,
        }
    }

    /// Whether a question about places is asked, which takes the clicks on the map.
    pub fn asks(&self) -> bool {
        self.ask != Ask::Files
    }

    /// What is shown on the map, for the question asked.
    pub fn found(&self) -> Option<&Arc<Found>> {
        let found = self.found.as_ref()?;
        let is_asked = match found.answer {
            Answer::Downhill(_) => self.ask == Ask::Downhill,
            Answer::DrainsTo { .. } => self.ask == Ask::DrainsTo,
        };
        is_asked.then_some(found)
    }

    /// The tool is no longer in use: what follows the pointer stops, and what was clicked stays.
    pub fn rest(&mut self) {
        self.pointer = None;
        if let Some(running) = &self.running
            && !running.asked.is_fixed
        {
            running.progress.stop();
        }
        self.found.take_if(|found| !found.asked.is_fixed());
    }

    pub fn stop(&self) {
        if let Some(working_out) = &self.working_out {
            working_out.progress.stop();
        }
        if let Some(running) = &self.running {
            running.progress.stop();
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.running.is_none() && self.working_out.is_none()
    }

    /// Whether the flow of a band of a layer is known.
    #[cfg(test)]
    pub fn knows(&self, layer: LayerId, band: usize) -> bool {
        (self.field.as_ref()).is_some_and(|field| field.source.layer == layer && field.band == band)
    }

    /// The file of a layer has changed, or the layer is gone.
    pub fn forget(&mut self, layer: LayerId) {
        if let Some(working_out) = self
            .working_out
            .as_ref()
            .filter(|it| it.source.layer == layer)
        {
            working_out.progress.stop();
        }
        if let Some(running) = self
            .running
            .as_ref()
            .filter(|it| it.asked.source.layer == layer)
        {
            running.progress.stop();
        }
        // The place kept goes with the flow it was asked of.
        if (self.field.take_if(|field| field.source.layer == layer)).is_some() {
            self.fixed = None;
        }
        self.found
            .take_if(|found| found.asked.source.layer == layer);
    }

    fn receive(&mut self) {
        if let Some(working_out) = self.working_out.take() {
            match working_out.job.result() {
                None => self.working_out = Some(working_out),
                Some(Some(Ok(Some(field)))) => {
                    self.field = Some(Arc::new(Field {
                        source: working_out.source,
                        band: working_out.band,
                        field,
                    }));
                    self.problem = None;
                }
                // Stopped.
                Some(Some(Ok(None))) => self.fixed = None,
                Some(Some(Err(problem))) => {
                    self.problem = Some(format!("The flow cannot be worked out: {problem}"));
                    self.fixed = None;
                }
                Some(None) => self.problem = Some("This stopped unexpectedly".into()),
            }
        }
        let Some(running) = self.running.take() else {
            return;
        };
        match running.job.result() {
            None => self.running = Some(running),
            Some(Some(Ok(Some(found)))) => {
                self.found = Some(Arc::new(found));
                self.problem = None;
            }
            Some(Some(Ok(None))) => {}
            Some(Some(Err(problem))) => {
                // While it follows the pointer, a place without heights is no problem worth telling.
                if running.asked.is_fixed {
                    self.problem = Some(problem);
                }
                self.failed = Some(running.asked);
                self.found.take_if(|found| !found.asked.is_fixed());
            }
            Some(None) => {
                self.failed = Some(running.asked);
                self.problem = Some("This stopped unexpectedly".into());
            }
        }
    }

    /// "Ask:", and the rest of the panel when a question is asked.
    pub fn choose(&mut self, ui: &mut Ui) {
        let before = self.ask;
        choice(ui, "Ask:", self.ask.name(), |ui| {
            for ask in Ask::ALL {
                ui.selectable_value(&mut self.ask, ask, ask.name());
            }
        });
        if self.ask != before {
            self.fixed = None;
            self.rest();
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        map: Option<&Crs>,
        actions: &mut Vec<Action>,
    ) {
        self.receive();
        note_feet(ui, subject);
        let unit = subject.unit().map(str::to_owned);
        let source = subject.raster.source.clone();
        let is_known = (self.field.as_ref())
            .is_some_and(|field| field.source == source && field.band == subject.band);
        note(
            ui,
            match self.ask {
                Ask::Downhill if is_known => {
                    "Move the pointer over the map to see where water from there goes, and click to keep it. It gathers first in the hollows on the way, which are dashed."
                }
                Ask::Downhill => {
                    "Click the map: the flow of the layer is worked out first. Then the way of the water follows the pointer, and a click keeps it."
                }
                _ if is_known => {
                    "Click the map to see the land that drains to that place: a place beside a stream is moved onto it."
                }
                _ => {
                    "Click the map: the flow of the layer is worked out first, and then the land that drains to that place."
                }
            },
        );
        let least_depth = match self.ask {
            Ask::Downhill => least_depth(ui, &mut self.least_depth, &subject),
            _ => None,
        };
        if let Some(place) = self.clicked.take() {
            // The first click works out the flow; later ones keep a place, also while it is worked out.
            let is_working_out = (self.working_out.as_ref())
                .is_some_and(|it| it.source == source && it.band == subject.band);
            if is_known || is_working_out || self.ask == Ask::DrainsTo {
                self.fixed = Some(place);
            }
            if !is_known {
                self.work_out(ui.ctx(), &subject);
            }
        }
        let question = match self.ask {
            Ask::Downhill => least_depth.map(|least_depth| Question::Downhill { least_depth }),
            _ => None,
        };
        let wanted = match (self.ask, self.fixed, self.pointer) {
            (Ask::Downhill, Some(place), _) => question.map(|question| (place, question, true)),
            (Ask::Downhill, None, Some(place)) => question.map(|question| (place, question, false)),
            (Ask::DrainsTo, Some((place, scale)), _) => {
                Some(((place, scale), Question::DrainsTo { scale }, true))
            }
            _ => None,
        };
        let wanted = (wanted.filter(|_| is_known)).map(|((place, _), question, is_fixed)| Asked {
            source: source.clone(),
            band: subject.band,
            place,
            map: map.cloned(),
            question,
            is_fixed,
        });
        self.want(ui.ctx(), wanted, &subject, unit.clone());
        if let Some(working_out) = &self.working_out {
            note(
                ui,
                "Working out the flow of the layer, once while its file is unchanged.",
            );
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(working_out.progress.done()).desired_width(160.0));
                if ui.button("Stop").clicked() {
                    working_out.progress.stop();
                }
            });
        }
        if let Some(running) = self.running.as_ref().filter(|it| it.asked.is_fixed) {
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(running.progress.done()).desired_width(160.0));
                if ui.button("Stop").clicked() {
                    running.progress.stop();
                    // Or the same would start anew.
                    self.fixed = None;
                }
            });
        }
        let found = self.found().cloned();
        if self.ask == Ask::Downhill && self.fixed.is_some() || self.ask == Ask::DrainsTo {
            ui.horizontal(|ui| {
                if self.ask == Ask::Downhill
                    && ui
                        .button("Follow the pointer")
                        .on_hover_text("The way of the water starts where the pointer is again")
                        .clicked()
                {
                    self.fixed = None;
                }
                let can_write = found.as_ref().is_some_and(|found| found.asked.is_fixed());
                let hint = match self.ask {
                    Ask::Downhill => "Writes the way of the water as a line, with its length and drop, into a GeoPackage, which becomes a layer",
                    _ => "Writes a polygon around the land that drains there, with its area, into a GeoPackage, which becomes a layer",
                };
                let button = egui::Button::new("Make a file");
                if ui.add_enabled(can_write, button).on_hover_text(hint).clicked()
                    && let Some(found) = &found
                {
                    actions.push(Action::WriteFlowFound(found.clone()));
                }
            });
        }
        if let Some(problem) = &self.problem {
            warning(ui, problem);
        }
        if let Some(found) = &found {
            show_numbers(ui, found);
        }
    }

    fn work_out(&mut self, context: &egui::Context, subject: &Subject) {
        let source = subject.raster.source.clone();
        if (self.working_out.as_ref())
            .is_some_and(|it| it.source == source && it.band == subject.band)
        {
            return;
        }
        if let Some(working_out) = &self.working_out {
            working_out.progress.stop();
        }
        // Only one layer's flow is kept.
        self.field = None;
        self.found = None;
        self.failed = None;
        let progress = Progress::default();
        let reported = progress.clone();
        let (open, band) = (subject.opener(), subject.band);
        self.working_out = Some(WorkingOut {
            source,
            band,
            progress,
            job: Job::start(context, move || work_out(band, open, &reported)),
        });
    }

    /// Starts on what is wanted once the work before is done, or at once when a click asks for it: what follows the pointer
    /// only ever works out its newest place.
    fn want(
        &mut self,
        context: &egui::Context,
        wanted: Option<Asked>,
        subject: &Subject,
        unit: Option<String>,
    ) {
        let (Some(wanted), Some(field)) = (wanted, self.field.clone()) else {
            return;
        };
        let is_known = |asked: &Asked| *asked == wanted;
        if self
            .found
            .as_ref()
            .is_some_and(|found| is_known(&found.asked))
            || self.failed.as_ref().is_some_and(is_known)
        {
            return;
        }
        if let Some(running) = &self.running {
            if running.asked == wanted {
                return;
            }
            // A click comes before what follows the pointer, and settings changed before what they changed.
            if wanted.is_fixed || running.asked.is_fixed {
                running.progress.stop();
            }
            context.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        let progress = Progress::default();
        let reported = progress.clone();
        let open = subject.opener();
        let asked = wanted.clone();
        self.running = Some(Running {
            asked: wanted,
            progress,
            job: Job::start(context, move || {
                answer(asked, &field.field, open, unit, &reported)
            }),
        });
    }
}

/// "Pass over hollows less deep than:", in the unit of the heights, of this tool and of "Fill with water".
pub fn least_depth(ui: &mut Ui, typed: &mut Typed, subject: &Subject) -> Option<f64> {
    let differences = subject.differences(sizes::measures(ui.ctx()));
    typed.show_in(differences.shown.clone());
    sized_field(
        ui,
        "Pass over hollows less deep than:",
        typed,
        &rounded(differences.of(LEAST_DEPTH), 2),
        "Water fills smaller hollows and runs on over them, as on the ground of a survey with many small ones",
    );
    let depth = match typed.is_empty() {
        true => Some(LEAST_DEPTH),
        false => subject.typed(typed).filter(|depth| *depth >= 0.0),
    };
    if depth.is_none() {
        warning(ui, "Type a depth of 0 or more.");
    }
    depth
}

fn show_numbers(ui: &mut Ui, found: &Found) {
    let measures = sizes::measures(ui.ctx());
    let length =
        |value: f64, in_metres: bool| length_text(measures, Some(Measure { value, in_metres }));
    let rows: Vec<(&str, String)> = match &found.answer {
        Answer::Downhill(way) => {
            let differences = Differences::new(measures, found.unit.as_deref(), way.in_metres);
            let height =
                |value: f64| (differences.shown).after(&format!("{:.2}", differences.of(value)));
            let end = match way.end {
                Outlet::NoData => "into ground without heights",
                _ => "off the edge of the layer",
            };
            let mut rows = vec![
                (
                    "Water runs",
                    format!("{}, {end}", length(way.length, way.in_metres)),
                ),
                ("Drop", height(way.drop())),
            ];
            match way.hollows.first() {
                Some(hollow) => {
                    let along = length(way.along[hollow.points.0], way.in_metres);
                    let at_least = if hollow.is_whole { "" } else { "at least " };
                    rows.push(("First gathers", format!("after {along}")));
                    let depth = format!("{at_least}{} deep", height(hollow.depth));
                    rows.push(("In a hollow", depth));
                }
                None => rows.push(("First gathers", "nowhere on the way".into())),
            }
            if way.hollows.len() > 1 {
                rows.push(("Hollows on the way", way.hollows.len().to_string()));
            }
            rows
        }
        Answer::DrainsTo { watershed, .. } => {
            let area = area_text(
                measures,
                Some(Measure {
                    value: watershed.area,
                    in_metres: watershed.in_metres,
                }),
            );
            let mut rows = vec![
                ("Drains here", area),
                ("Pixels", watershed.cells.to_string()),
            ];
            if watershed.moved > 0.0 {
                rows.push((
                    "Moved onto a stream",
                    format!("by {:.1} pixels", watershed.moved),
                ));
            }
            rows
        }
    };
    egui::Grid::new("flow numbers").show(ui, |ui| {
        for (label, value) in rows {
            ui.label(label);
            ui.label(value);
            ui.end_row();
        }
    });
}
