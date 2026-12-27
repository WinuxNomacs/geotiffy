//! The panel "Job": what a surveyor wants done, as steps from top to bottom. The step at hand is open, and those that are done are
//! folded with their answers. A job is made of the tools of the panel "Analyse", and holds no raster logic.

mod stockpiles;

use eframe::egui::{self, RichText, Ui};
use geotiffy_core::LayerId;

use super::analysing::Analysing;
use super::layers::Action;
use super::making::Around;
use super::panels::name;
use stockpiles::Stockpiles;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SurveyJob {
    Stockpiles,
}

impl SurveyJob {
    pub const ALL: [SurveyJob; 1] = [SurveyJob::Stockpiles];

    pub fn name(self) -> &'static str {
        match self {
            SurveyJob::Stockpiles => "Measure stockpiles",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            SurveyJob::Stockpiles => {
                "How much is in each pile, in cubic metres and tonnes, with a report to hand over"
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
    stockpiles: Stockpiles,
}

impl Guide {
    pub fn new() -> Self {
        Guide {
            job: None,
            steps: Steps::default(),
            stockpiles: Stockpiles::default(),
        }
    }

    /// What was done of the job before stays done.
    pub fn start(&mut self, job: SurveyJob) {
        self.job = Some(job);
        self.steps = Steps::default();
    }

    /// The user opened a file, perhaps since a step asked for one.
    pub fn opened(&mut self, layer: LayerId, is_raster: bool) {
        if self.stockpiles.opened(layer, is_raster) {
            self.steps.go_on();
        }
    }

    /// The piles that were drawn are a layer now.
    pub fn piles_saved(&mut self, layer: LayerId) {
        self.stockpiles.saved(layer);
    }

    /// A step asks for a file, as with its button "Open a file", whose dialog no test can answer.
    #[cfg(test)]
    pub fn ask_for_file(&mut self) {
        self.stockpiles.asks_for_file = true;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        analysing: &mut Analysing,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        match self.job {
            Some(SurveyJob::Stockpiles) => {
                ui.strong(SurveyJob::Stockpiles.name());
                (self.stockpiles).show(ui, &mut self.steps, analysing, around, actions);
            }
            None => {
                ui.weak("Choose a job:");
                if let Some(job) = choose(ui) {
                    actions.push(Action::StartJob(job));
                }
            }
        }
    }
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
