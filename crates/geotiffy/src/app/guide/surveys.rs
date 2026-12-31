//! The job "Compare two surveys": the later and the earlier one, whether they line up, what is ignored, and the report.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Ui};
use geotiffy_core::{LayerId, Shift};

use crate::lineup::describe;

use super::super::analysing::Analysing;
use super::super::areas::{Areas, save_button};
use super::super::computing::Chosen;
use super::super::heights::{LEAVE, Matching};
use super::super::jobs::{Job, Progress};
use super::super::layers::{Action, note, warning};
use super::super::making::Around;
use super::super::panels::name;
use super::super::polygon_choice::PolygonLayer;
use super::super::selection::is_same_file;
use super::super::sizes;
use super::super::sources::Source;
use super::super::summing::Subject;
use super::super::summing::changes::show_change;
use super::super::summing::piles::Within;
use super::{
    POLYGONS_HINT, RASTER_HINT, Steps, choose_raster, chosen_or_only, open_button, read_polygons,
};

const TITLES: [&str; 5] = [
    "The later survey",
    "The earlier survey",
    "Do they line up?",
    "What to ignore",
    "The report",
];

/// The step where areas can be drawn.
const IGNORED: usize = 3;

/// The areas that get numbers of their own, beside those of everything.
#[derive(Clone, Copy, PartialEq)]
enum Parts {
    Layer(LayerId),
    /// On the map.
    Drawn,
}

/// What the file that a step has asked for is.
#[derive(Clone, Copy, PartialEq)]
enum Wanted {
    Later,
    Earlier,
    Parts,
}

/// The later and the earlier survey, with their bands.
#[derive(Clone, PartialEq)]
struct Pair {
    later: (Source, usize),
    earlier: (Source, usize),
}

/// How the later survey is shifted, or why nobody can say.
type Found = Result<Shift, String>;

struct Looking {
    pair: Pair,
    progress: Progress,
    job: Job<Found>,
}

#[derive(Default)]
pub struct TwoSurveys {
    /// As the user chose them. What is the only one left needs no choice.
    later: Option<LayerId>,
    earlier: Option<LayerId>,
    looking: Option<Looking>,
    found: Option<(Pair, Found)>,
    /// They do not line up, and the user goes on with them as they are.
    left_as_they_are: Option<Pair>,
    /// Whether the two count heights from the same.
    matching: Matching,
    /// They do not, and the user goes on with them as they are.
    left_with_heights: Option<Pair>,
    /// The earlier survey that the file which is written now, or can be, is lined up with, or converted to the heights of.
    lining_up: Option<LayerId>,
    /// That file, once it is written, until it is a layer.
    lined_up: Option<(PathBuf, LayerId)>,
    parts: Option<Parts>,
    /// The layer whose column with the names has been looked for.
    named: Option<LayerId>,
    /// A step has asked for a file, which is taken as its answer.
    wanted: Option<Wanted>,
}

impl TwoSurveys {
    /// Returns whether a step had asked for it.
    pub fn opened(&mut self, layer: LayerId, is_raster: bool, file: &Path) -> bool {
        let is_lined_up = |(made, _): &mut (PathBuf, LayerId)| is_same_file(made, file);
        if let Some((_, earlier)) = self.lined_up.take_if(is_lined_up) {
            (self.later, self.earlier) = (Some(layer), Some(earlier));
            return true;
        }
        match (self.wanted.take(), is_raster) {
            (Some(Wanted::Later), true) => self.later = Some(layer),
            (Some(Wanted::Earlier), true) => self.earlier = Some(layer),
            (Some(Wanted::Parts), false) => self.parts = Some(Parts::Layer(layer)),
            _ => return false,
        }
        true
    }

    /// The outlines drawn have been saved as a layer.
    pub fn saved(&mut self, layer: LayerId) {
        if self.parts == Some(Parts::Drawn) {
            self.parts = Some(Parts::Layer(layer));
        }
    }

    pub fn made(&mut self, file: Option<&Path>) {
        let earlier = self.lining_up.take();
        self.lined_up = file.map(Path::to_owned).zip(earlier);
    }

    pub fn rest(&mut self) {
        self.lining_up = None;
    }

    pub fn stop(&self) {
        if let Some(looking) = &self.looking {
            looking.progress.stop();
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.looking.is_none()
    }

    #[cfg(test)]
    pub fn ask_for_earlier(&mut self) {
        self.wanted = Some(Wanted::Earlier);
    }

    /// Those chosen, as long as they are there.
    fn parts(&self, layers: &[PolygonLayer], areas: &Areas) -> Option<Parts> {
        self.parts.filter(|parts| match parts {
            Parts::Drawn => areas.drawing.is_some() || !areas.is_empty(),
            Parts::Layer(layer) => layers.iter().any(|it| it.layer == *layer),
        })
    }

    /// Finds out how two surveys are shifted, one pair after the other.
    fn look(&mut self, context: &egui::Context, later: Subject, earlier: Subject) {
        if let Some(looking) = self.looking.take() {
            match looking.job.result() {
                None => self.looking = Some(looking),
                Some(found) => {
                    let stopped = || Err("this stopped unexpectedly".into());
                    self.found = Some((looking.pair, found.unwrap_or_else(stopped)));
                }
            }
        }
        let pair = pair(later, earlier);
        if self.found.as_ref().is_some_and(|(of, _)| *of == pair) {
            return;
        }
        if let Some(looking) = &self.looking {
            if looking.pair != pair {
                looking.progress.stop();
            }
            // So that the bar moves, and the next pair starts.
            context.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        let progress = Progress::default();
        let reported = progress.clone();
        let (open_later, open_earlier) = (later.opener(), earlier.opener());
        let (band, earlier_band) = (later.band, earlier.band);
        let job = Job::start(context, move || {
            let (_in_use, later) = open_later()?;
            let (_also_in_use, earlier) = open_earlier()?;
            let shift = later.find_shift(band, &earlier, earlier_band, None, &mut |done| {
                reported.report(done)
            });
            shift.map_err(|error| match error.is_cancelled() {
                true => "it was stopped".to_owned(),
                false => error.to_string(),
            })
        });
        self.looking = Some(Looking {
            pair,
            progress,
            job,
        });
    }

    /// The answer to "Do they line up?", when it needs nothing from the user.
    fn alignment(&self, pair: &Pair) -> Option<String> {
        match self.found.as_ref().filter(|(of, _)| of == pair)? {
            (_, Err(problem)) => Some(format!("Not known: {problem}")),
            (_, Ok(shift)) if !shift.matters() => Some("Yes".to_owned()),
            (_, Ok(shift)) => (self.left_as_they_are.as_ref() == Some(pair))
                .then(|| format!("No, and left as they are. {}", describe(shift, false))),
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
        analysing.measure_change();
        let rasters = around.rasters;
        let raster = chosen_or_only(self.later, rasters, None);
        let later = raster.map(|raster| {
            analysing.heights.layer = Some(raster.layer());
            let band = analysing.heights.band(raster);
            Subject { raster, band }
        });
        let own = later.map(|it| it.raster.layer());
        if self.wanted == Some(Wanted::Earlier) {
            // With one more on the map it would be asked for again.
            self.later = own;
        }
        let raster = later.and_then(|_| chosen_or_only(self.earlier, rasters, own));
        let earlier = raster.map(|raster| analysing.summing.before(raster));
        let both = later.zip(earlier);
        if let Some((later, earlier)) = both {
            self.look(ui.ctx(), later, earlier);
        }
        let pair = both.map(|(later, earlier)| pair(later, earlier));
        let parts = self.parts(around.polygons, &analysing.summing.areas);
        // What is the matter with them, when something is.
        let mut unread = None;
        analysing
            .summing
            .divide_change(parts.map(|parts| match parts {
                Parts::Layer(_) => Within::Layer,
                Parts::Drawn => Within::Drawn,
            }));
        if let Some(Parts::Layer(layer)) = parts
            && let Some(layer) = around.polygons.iter().find(|it| it.layer == layer)
        {
            let summing = &mut analysing.summing;
            unread = read_polygons(summing, layer, &mut self.named, actions).err();
        }
        let summing = &analysing.summing;
        let wanted = both.map(|(later, earlier)| summing.change_wanted(later, earlier, around.map));
        let is_measured = (wanted.as_ref())
            .and_then(|wanted| summing.change_measured(wanted.as_ref().ok()?))
            .is_some();
        let is_left = pair.is_some() && self.left_with_heights == pair;
        let mismatched = both
            .and_then(|(later, earlier)| self.matching.of(later.raster, earlier.raster).cloned());
        let is_unsettled = mismatched.is_some() && !is_left;
        let answers = [
            later.map(|it| it.raster.name.to_owned()),
            earlier
                .filter(|_| !is_unsettled)
                .map(|it| match mismatched {
                    Some(_) => format!("{}, with other heights than the later one", it.raster.name),
                    None => it.raster.name.to_owned(),
                }),
            pair.as_ref().and_then(|pair| self.alignment(pair)),
            later
                .filter(|_| is_measured)
                .map(|later| summing.change_measured_from(sizes::measures(ui.ctx()), later)),
        ];

        let is_drawing = parts == Some(Parts::Drawn) && summing.areas.drawing.is_some();
        let open = steps.open(&TITLES, &answers);
        let was_lining_up = self.lining_up.is_some();
        let mut lines_up = false;
        let mut goes_on = false;
        steps.show(ui, &TITLES, &answers, |ui| match (open, both) {
            (0, _) => {
                note(
                    ui,
                    "The heights of the site as it is now, such as the surface model (DSM) of the last flight.",
                );
                let clicked = choose_raster(ui, "Later", own, rasters, None);
                self.later = clicked.or(self.later);
                goes_on = clicked.is_some();
                if open_button(ui, RASTER_HINT, actions) {
                    self.wanted = Some(Wanted::Later);
                }
            }
            (1, _) | (_, None) => {
                note(
                    ui,
                    "The heights of the same site before, which the later ones are compared with.",
                );
                let chosen = earlier.map(|it| it.raster.layer());
                let clicked = choose_raster(ui, "Earlier", chosen, rasters, own);
                self.earlier = clicked.or(self.earlier);
                goes_on = clicked.is_some();
                if open_button(ui, RASTER_HINT, actions) {
                    self.wanted = Some(Wanted::Earlier);
                }
                if let (Some(mismatched), Some((later, earlier))) = (&mismatched, both) {
                    mismatched.show(ui, later.raster.name, earlier.raster.name);
                    let later = Chosen {
                        raster: later.raster,
                        band: later.band,
                    };
                    let computing = &mut analysing.computing;
                    lines_up = computing.show_conversion(ui, later, mismatched, around, actions);
                    if ui.button(LEAVE).clicked() {
                        self.left_with_heights = pair.clone();
                        goes_on = true;
                    }
                }
            }
            (2, Some((later, earlier))) => {
                lines_up = self.show_alignment(ui, analysing, (later, earlier), around, actions);
                if lines_up && ui.button(LEAVE).clicked() {
                    self.left_as_they_are = pair.clone();
                    goes_on = true;
                }
            }
            (IGNORED, Some((later, earlier))) => {
                analysing.heights.choose_band(ui, "Band:", later.raster);
                let summing = &mut analysing.summing;
                summing.choose_before_band(ui, "Band of the earlier one:", earlier.raster);
                summing.show_ignored(ui, later);
                note(
                    ui,
                    "What is smaller than the errors of the two surveys says nothing.",
                );
                self.show_parts(ui, parts, analysing, around.polygons, actions);
                let missing = match unread {
                    Some(problem) => Some(problem.show(ui)),
                    None => wanted.as_ref().and_then(|it| it.as_ref().err().copied()),
                };
                let summing = &mut analysing.summing;
                let missing = missing.or(match parts {
                    Some(Parts::Drawn) => summing.areas.missing(),
                    _ => None,
                });
                if summing.show_change_start(ui, missing) {
                    // The change can become a layer of its own, and then there are more to choose from.
                    self.later = own;
                    self.earlier = Some(earlier.raster.layer());
                    summing.measure_change(ui.ctx(), later, earlier, around.map);
                    goes_on = true;
                }
                summing.show_change_progress(ui);
            }
            _ => {
                let summing = &analysing.summing;
                let wanted = wanted.as_ref().and_then(|it| it.as_ref().ok());
                if let Some(change) = wanted.and_then(|it| summing.change_measured(it)) {
                    show_change(ui, &change, summing.table(), actions);
                    if parts == Some(Parts::Drawn) {
                        save_button(ui, "Save the outlines as a layer", actions);
                    }
                }
            }
        });
        let making = &mut analysing.computing.making;
        if making.writing.is_none() {
            self.lining_up = earlier.filter(|_| lines_up).map(|it| it.raster.layer());
        }
        if !lines_up && !was_lining_up {
            making.rest();
        }
        if goes_on {
            steps.go_on();
        }
        if is_drawing && steps.open(&TITLES, &answers) != IGNORED {
            // The user has gone to another step, and does not draw on.
            analysing.summing.areas.stop();
        }
    }

    /// Returns whether they are shifted, and can be lined up.
    fn show_alignment(
        &mut self,
        ui: &mut Ui,
        analysing: &mut Analysing,
        (later, earlier): (Subject, Subject),
        around: Around,
        actions: &mut Vec<Action>,
    ) -> bool {
        note(
            ui,
            "Where one survey lies beside the other, slopes show as cut and fill that is not there.",
        );
        let pair = pair(later, earlier);
        match self.found.as_ref().filter(|(of, _)| *of == pair) {
            None => {
                if let Some(looking) = &self.looking {
                    ui.horizontal(|ui| {
                        let stop = egui::Button::new("Stop this").small();
                        if ui
                            .add_enabled(!looking.progress.is_stopping(), stop)
                            .clicked()
                        {
                            looking.progress.stop();
                        }
                        ui.add(egui::ProgressBar::new(looking.progress.done()).show_percentage());
                    });
                }
                false
            }
            Some((_, Err(problem))) => {
                warning(ui, &format!("It is not known: {problem}"));
                if ui.button("Look again").clicked() {
                    self.found = None;
                }
                false
            }
            Some((_, Ok(shift))) if !shift.matters() => {
                note(ui, &describe(shift, false));
                false
            }
            Some((_, Ok(_))) => {
                // By how much is said by what the new file will be like.
                warning(ui, "The surveys look shifted.");
                let chosen = |it: Subject<'_, '_>| (it.raster.layer(), it.band);
                let (one, other) = (chosen(later), chosen(earlier));
                let find = |(layer, band): (LayerId, usize)| {
                    let raster = around.rasters.iter().find(|it| it.layer() == layer)?;
                    Some(Chosen { raster, band })
                };
                let computing = &mut analysing.computing;
                if let Some((one, other)) = find(one).zip(find(other)) {
                    computing.ask_to_line_up(one, other, around);
                }
                let hint = "Writes a copy of the later survey, moved onto the earlier one. The copy is then compared";
                (computing.making).show_end(ui, "Line them up", hint, actions);
                true
            }
        }
    }

    /// "Also measure": the areas that get numbers of their own.
    fn show_parts(
        &mut self,
        ui: &mut Ui,
        parts: Option<Parts>,
        analysing: &mut Analysing,
        layers: &[PolygonLayer],
        actions: &mut Vec<Action>,
    ) {
        note(ui, "Areas with numbers of their own:");
        if crate::app::look::radio(ui, parts.is_none(), "None").clicked() {
            self.parts = None;
            analysing.summing.areas.stop();
        }
        for layer in layers {
            let of_layer = Parts::Layer(layer.layer);
            let choice = crate::app::look::radio(ui, parts == Some(of_layer), &layer.name);
            name(&choice, &format!("Areas {}", layer.name));
            if choice.clicked() {
                self.parts = Some(of_layer);
                analysing.summing.areas.stop();
            }
        }
        if let Some(Parts::Layer(_)) = parts {
            analysing.summing.choose_area_names(ui);
        }
        let has_drawn = parts == Some(Parts::Drawn);
        ui.horizontal_wrapped(|ui| {
            if !has_drawn && ui.button("Draw on the map").clicked() {
                self.parts = Some(Parts::Drawn);
                actions.push(Action::Draw);
            }
            if open_button(ui, POLYGONS_HINT, actions) {
                self.wanted = Some(Wanted::Parts);
            }
        });
        if has_drawn {
            ui.separator();
            analysing.summing.show_areas(ui, actions);
        }
    }
}

fn pair(later: Subject, earlier: Subject) -> Pair {
    let part = |it: Subject<'_, '_>| (it.raster.source.clone(), it.band);
    Pair {
        later: part(later),
        earlier: part(earlier),
    }
}
