//! The panel "Job": what a surveyor wants done, as steps from top to bottom. The step at hand is open, and those that are done are
//! folded with their answers. A job is made of the tools of the panel "Analyse", and holds no raster logic.

mod accuracy;
mod cad;
mod ground;
mod page;
mod pond_tools;
mod stockpiles;
mod surveys;
mod water;

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText, Ui};
use geotiffy_core::LayerId;

use super::analysing::Analysing;
use super::editing::Editor;
use super::layers::{Action, PolygonsFor, warning};
use super::making::Around;
use super::panels::name;
use super::polygon_choice::{PolygonLayer, Unread};
use super::sources::Candidate;
use super::summing::Summing;
use accuracy::Accuracy;
use cad::ForCad;
use ground::CleanGround;
use page::ToPrint;
pub use page::{OnMap, file_name};
use stockpiles::Stockpiles;
use surveys::TwoSurveys;
use water::ForWater;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SurveyJob {
    Accuracy,
    Stockpiles,
    Water,
    Surveys,
    Ground,
    Cad,
    Page,
}

impl SurveyJob {
    pub const ALL: [SurveyJob; 7] = [
        SurveyJob::Accuracy,
        SurveyJob::Stockpiles,
        SurveyJob::Water,
        SurveyJob::Surveys,
        SurveyJob::Ground,
        SurveyJob::Cad,
        SurveyJob::Page,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SurveyJob::Accuracy => "Check accuracy",
            SurveyJob::Stockpiles => "Measure stockpiles",
            SurveyJob::Water => "Find standing water",
            SurveyJob::Surveys => "Compare two surveys",
            SurveyJob::Ground => "Clean to bare ground",
            SurveyJob::Cad => "Contours and sections for CAD",
            SurveyJob::Page => "Make a page to print",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            SurveyJob::Accuracy => {
                "How far a surface lies from surveyed points, and whether that is allowed, with a report to hand over"
            }
            SurveyJob::Surveys => {
                "What was taken away and what was added between two surveys of a site, with a report to hand over"
            }
            SurveyJob::Stockpiles => {
                "How much is in each pile, in cubic metres and tonnes, with a report to hand over"
            }
            SurveyJob::Water => {
                "Where rain stands on a site and on its roofs, how deep, and what holds it there"
            }
            SurveyJob::Ground => {
                "The ground without the buildings, trees and machines on it, from the surface of a flight"
            }
            SurveyJob::Cad => {
                "Contour lines of the ground, and sections across a line, as DXF drawings or other files"
            }
            SurveyJob::Page => {
                "The map for a client, with a title, a legend and a scale, on paper or as a PDF"
            }
        }
    }
}

/// The buttons of the jobs. Returns the one that is pressed.
pub fn choose(ui: &mut Ui) -> Option<SurveyJob> {
    let mut chosen = None;
    for job in SurveyJob::ALL {
        let button = ui.button(job.name()).on_hover_text(job.hint());
        if button.clicked() {
            chosen = Some(job);
        }
    }
    chosen
}

pub struct Guide {
    job: Option<SurveyJob>,
    steps: Steps,
    accuracy: Accuracy,
    stockpiles: Stockpiles,
    water: ForWater,
    surveys: TwoSurveys,
    ground: CleanGround,
    cad: ForCad,
    page: ToPrint,
}

impl Guide {
    pub fn new() -> Self {
        Guide {
            job: None,
            steps: Steps::default(),
            accuracy: Accuracy::default(),
            stockpiles: Stockpiles::default(),
            water: ForWater::default(),
            surveys: TwoSurveys::default(),
            ground: CleanGround::default(),
            cad: ForCad::default(),
            page: ToPrint::default(),
        }
    }

    /// What was done of the job before stays done.
    pub fn start(&mut self, job: SurveyJob) {
        self.job = Some(job);
        self.steps = Steps::default();
        // The chart is closed then.
        self.cad.has_chart = false;
    }

    /// The user opened a file, perhaps since a step asked for one.
    pub fn opened(&mut self, layer: LayerId, is_raster: bool, file: &Path) {
        if self.water.tools.marks_opened(layer, file) {
            return;
        }
        if self.ground.marks_opened(layer, file) {
            // The user can have gone to another job meanwhile.
            if self.job == Some(SurveyJob::Ground) {
                self.steps.go_on();
            }
            return;
        }
        let is_answer = match self.job {
            Some(SurveyJob::Accuracy) => self.accuracy.opened(layer, is_raster),
            Some(SurveyJob::Stockpiles) => self.stockpiles.opened(layer, is_raster),
            Some(SurveyJob::Water) => self.water.opened(layer, is_raster),
            Some(SurveyJob::Surveys) => self.surveys.opened(layer, is_raster, file),
            Some(SurveyJob::Ground) => self.ground.opened(layer, is_raster),
            Some(SurveyJob::Cad) => self.cad.opened(layer, is_raster),
            Some(SurveyJob::Page) => self.page.opened(layer),
            None => false,
        };
        if is_answer {
            self.steps.go_on();
        }
    }

    /// The outlines that were drawn are a layer now.
    pub fn outlines_saved(&mut self, layer: LayerId) {
        self.stockpiles.saved(layer);
        self.surveys.saved(layer);
    }

    /// A tool has written a file, or could not. A step may have asked for it. Returns whether the file is only for the job, so
    /// that the user is not told where it is.
    pub fn made(&mut self, file: Option<&Path>) -> bool {
        self.surveys.made(file);
        if self.cad.made(file) && self.job == Some(SurveyJob::Cad) {
            self.steps.go_on();
        }
        self.ground.made(file)
    }

    /// Whether a layer holds marks that a job made for the user to correct. Its file goes when the window closes, so it belongs to no
    /// project.
    pub fn is_marks(&self, layer: LayerId) -> bool {
        self.ground.marks() == Some(layer) || self.water.tools.is_marks(layer)
    }

    /// Those marks, while the user corrects them.
    pub fn correcting(&self) -> Option<LayerId> {
        self.ground.correcting().or(self.water.tools.correcting())
    }

    /// Marks that others have taken the place of, whose layer goes.
    pub fn take_replaced(&mut self) -> Option<LayerId> {
        (self.ground.take_replaced()).or_else(|| self.water.tools.take_replaced())
    }

    pub fn place_for_marks(&mut self, name: &str) -> Result<PathBuf, String> {
        self.ground.place_for_marks(name)
    }

    /// Whether a job wrote it for itself.
    pub fn is_own_file(&self, file: &Path) -> bool {
        self.ground.is_own_file(file) || self.water.tools.is_own_file(file)
    }

    /// Deletes the files that jobs wrote for themselves, which nothing has open any more.
    pub fn delete_files(&mut self) {
        self.ground.delete_files();
        self.water.tools.delete_files();
    }

    /// Another tool takes the clicks on the map.
    pub fn put_brush_down(&mut self) {
        self.ground.put_brush_down();
        self.water.tools.put_down();
    }

    /// The panel is closed.
    pub fn stop_correcting(&mut self) {
        self.ground.stop_correcting();
        self.water.tools.put_down();
    }

    /// Hides the marks that are no longer corrected.
    pub fn settle_marks(&mut self, actions: &mut Vec<Action>) {
        self.water.tools.settle(actions);
    }

    /// The panel is closed and nothing is being written, so no file is expected any more.
    pub fn rest(&mut self) {
        self.surveys.rest();
        self.ground.rest();
        self.cad.rest();
    }

    /// Geotiffy closes, or a project is opened.
    pub fn stop(&self) {
        self.surveys.stop();
    }

    /// Whether the job at hand is a page, which has to know the whole map.
    pub fn is_page(&self) -> bool {
        self.job == Some(SurveyJob::Page)
    }

    /// Whether the job at hand shows where water stands, on the map too.
    pub fn is_water(&self) -> bool {
        self.job == Some(SurveyJob::Water)
    }

    /// Whether a click on the map sets a drain, or takes one away.
    pub fn sets_drains(&self) -> bool {
        self.is_water() && self.water.tools.sets_drains()
    }

    /// Where the user says that water leaves, on the map, while that job is at hand.
    pub fn drains(&self) -> &[(f64, f64)] {
        match self.is_water() {
            true => self.water.tools.drains(),
            false => &[],
        }
    }

    /// `nearest` is the drain that the click is meant for, if any.
    pub fn click_drain(&mut self, place: (f64, f64), nearest: Option<usize>, has_ground: bool) {
        self.water.tools.click_drain(place, nearest, has_ground);
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.surveys.is_idle() && self.water.tools.is_idle()
    }

    /// A step asks for a file, as with its button "Open a file", whose dialog no test can answer.
    #[cfg(test)]
    pub fn ask_for_file(&mut self) {
        match self.job {
            Some(SurveyJob::Accuracy) => self.accuracy.asks_for_file = true,
            Some(SurveyJob::Stockpiles) => self.stockpiles.asks_for_file = true,
            Some(SurveyJob::Water) => self.water.asks_for_file = true,
            Some(SurveyJob::Surveys) => self.surveys.ask_for_earlier(),
            Some(SurveyJob::Ground) => self.ground.asks_for_file = true,
            Some(SurveyJob::Cad) => self.cad.asks_for_file = true,
            Some(SurveyJob::Page) => self.page.asks_for_file = true,
            None => {}
        }
    }

    /// `blocked` says why the marks that the user corrects cannot be edited now, and `on_map` is there for a page.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        (analysing, editing): (&mut Analysing, &mut Editor),
        (blocked, on_map): (Option<&str>, Option<&OnMap>),
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        if let Some(job) = self.job {
            ui.strong(job.name());
        }
        let is_writing = analysing.computing.making.writing.is_some();
        if self.job != Some(SurveyJob::Ground) {
            self.ground.stop_correcting();
            if !is_writing {
                self.ground.rest();
            }
        }
        if self.job != Some(SurveyJob::Water) {
            self.water.tools.put_down();
            self.water.tools.settle(actions);
        }
        if self.job != Some(SurveyJob::Cad) && !is_writing {
            self.cad.rest();
        }
        let steps = &mut self.steps;
        let mut brush = None;
        match self.job {
            Some(SurveyJob::Accuracy) => self.accuracy.show(ui, steps, analysing, around, actions),
            Some(SurveyJob::Stockpiles) => {
                (self.stockpiles).show(ui, steps, analysing, around, actions);
            }
            Some(SurveyJob::Water) => {
                let tools = (analysing, &*editing);
                brush = (self.water).show(ui, steps, tools, blocked, around, actions);
            }
            Some(SurveyJob::Surveys) => self.surveys.show(ui, steps, analysing, around, actions),
            Some(SurveyJob::Ground) => {
                let tools = (analysing, &*editing);
                brush = (self.ground).show(ui, steps, tools, blocked, around, actions);
            }
            Some(SurveyJob::Cad) => self.cad.show(ui, steps, analysing, around, actions),
            Some(SurveyJob::Page) => {
                if let Some(on_map) = on_map {
                    self.page.show(ui, steps, analysing, on_map, actions);
                }
            }
            None => {
                ui.weak("Choose a job:");
                if let Some(job) = choose(ui) {
                    actions.push(Action::StartJob(job));
                }
            }
        }
        editing.lend(brush);
    }
}

/// The raster that was chosen for a step, or else the only one that shows heights. Never the one to leave out.
fn chosen_or_only<'a, 'b>(
    chosen: Option<LayerId>,
    rasters: &'a [Candidate<'b>],
    without: Option<LayerId>,
) -> Option<&'a Candidate<'b>> {
    let all = || rasters.iter().filter(|it| Some(it.layer()) != without);
    let mut heights = all().filter(|it| it.shows_heights());
    let only = heights.next().filter(|_| heights.next().is_none());
    all().find(|it| Some(it.layer()) == chosen).or(only)
}

/// Offers the rasters with heights, or all when none looks like heights. `what` one of them is comes before its name for those
/// who hear the window. Returns the one that is clicked.
fn choose_raster(
    ui: &mut Ui,
    what: &str,
    chosen: Option<LayerId>,
    rasters: &[Candidate],
    without: Option<LayerId>,
) -> Option<LayerId> {
    let all = || rasters.iter().filter(|it| Some(it.layer()) != without);
    let has_heights = all().any(Candidate::shows_heights);
    if !has_heights && all().next().is_some() {
        warning(ui, "No layer on the map looks like heights.");
    }
    let mut clicked = None;
    for raster in all().filter(|it| !has_heights || it.shows_heights()) {
        let choice = crate::app::look::radio(ui, chosen == Some(raster.layer()), raster.name);
        name(&choice, &format!("{what} {}", raster.name));
        if choice.clicked() {
            clicked = Some(raster.layer());
        }
    }
    clicked
}

/// "Open a file". Returns whether it was pressed.
fn open_button(ui: &mut Ui, hint: &str, actions: &mut Vec<Action>) -> bool {
    let is_clicked = ui.button("Open a file").on_hover_text(hint).clicked();
    if is_clicked {
        actions.push(Action::OpenFiles);
    }
    is_clicked
}

const RASTER_HINT: &str = "A raster with heights, such as a GeoTIFF";
const POLYGONS_HINT: &str = "Polygons, as GeoJSON, a Shapefile, a GeoPackage, KML or KMZ";

/// Has the polygons of a layer read, for the outlines of a job, and looks for the column with their names once: `named` is the
/// layer that this was done for. Returns what to call them.
fn read_polygons(
    summing: &mut Summing,
    layer: &PolygonLayer,
    named: &mut Option<LayerId>,
    actions: &mut Vec<Action>,
) -> Result<String, Unread> {
    let read = (summing.polygons()).read_layer(PolygonsFor::Summing, layer, actions);
    let left_out = read?.left_out;
    if *named != Some(layer.layer) {
        *named = Some(layer.layer);
        summing.find_names();
    }
    let mut text = match layer.features.info().polygons {
        1 => format!("{}, 1 polygon", layer.name),
        count => format!("{}, {count} polygons", layer.name),
    };
    match left_out {
        0 => {}
        1 => text += ". 1 feature without polygons is left out",
        count => text += &format!(". {count} features without polygons are left out"),
    }
    Ok(text)
}

/// Which step is open: the first without an answer, unless the user has gone back to one before it.
#[derive(Default)]
pub struct Steps {
    back_at: Option<usize>,
}

impl Steps {
    /// `answers` are those of the steps from the top down, as far as there are any.
    fn open(&self, titles: &[&str], answers: &[Option<String>]) -> usize {
        let at_hand = answers.iter().take_while(|it| it.is_some()).count();
        let at_hand = at_hand.min(titles.len() - 1);
        self.back_at.map_or(at_hand, |back| back.min(at_hand))
    }

    /// Shows the steps, and what is in the open one.
    fn show(
        &mut self,
        ui: &mut Ui,
        titles: &[&str],
        answers: &[Option<String>],
        show: impl FnOnce(&mut Ui),
    ) {
        let at_hand = answers.iter().take_while(|it| it.is_some()).count();
        let open = self.open(titles, answers);
        let mut show = Some(show);
        for (index, title) in titles.iter().enumerate() {
            ui.separator();
            let text = format!("{}. {title}", index + 1);
            let is_open = index == open;
            let text = match is_open {
                true => RichText::new(&text).strong(),
                false => RichText::new(&text),
            };
            let button = egui::Button::new(text).selected(is_open).frame(is_open);
            let step = ui.add_enabled(index <= at_hand, button);
            name(&step, &format!("Step {}: {title}", index + 1));
            if step.clicked() {
                self.back_at = (index < at_hand).then_some(index);
            }
            if is_open {
                if let Some(show) = show.take() {
                    ui.indent(("step", index), show);
                }
            } else if let Some(Some(answer)) = answers.get(index)
                && index < at_hand
            {
                ui.indent(("answer", index), |ui| {
                    ui.add(egui::Label::new(RichText::new(answer).weak()).wrap());
                });
            }
        }
    }

    /// Stays at a step that has an answer, until it is said to go on.
    fn stay_at(&mut self, step: usize) {
        self.back_at = Some(step);
    }

    /// The open step has its answer, so the next one is at hand.
    fn go_on(&mut self) {
        self.back_at = None;
    }
}
