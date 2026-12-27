//! The job "Make a page to print": what of the map it shows, what it says, the paper and the scale, and the page itself, as a
//! PDF or in the page "Layouts".

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Area, Crs, LayerId, MapPlace, Paper, PrintLayout, ReadyPage, Units, round_scale,
};

use super::super::analysing::Analysing;
use super::super::layers::{Action, note, warning};
use super::super::making::field;
use super::super::sizes;
use super::super::styling::{choice, labelled};
use super::{Steps, open_button};
use crate::region::Region;

const TITLES: [&str; 4] = ["What it shows", "What it says", "The paper", "The page"];

/// The map, as a page can show it.
pub struct OnMap {
    /// Whether it has no layer, not even one that is hidden or a basemap.
    pub is_empty: bool,
    /// The visible ones from the top down, with where they lie, for those that have a place.
    pub layers: Vec<(LayerId, String, Area)>,
    /// The part that is seen, from above.
    pub view: Option<Area>,
    pub is_in_3d: bool,
    pub crs: Option<Crs>,
    /// The name of the project's file.
    pub project: Option<String>,
    /// Which edits are not in the files that the page is printed from.
    pub lacking: Option<String>,
    /// A file is being saved.
    pub is_saving: bool,
}

/// The scale of the map on the page.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Scale {
    /// The first round one at which all fits.
    Round,
    /// All of it, as large as the paper has room for.
    Filling,
    Own(f64),
}

pub struct ToPrint {
    /// The layer that is shown whole. `None`: what is seen of the map.
    layer: Option<LayerId>,
    /// A step has asked for a file, which is shown whole.
    pub asks_for_file: bool,
    title: String,
    about: String,
    /// The user has said what the page says.
    is_said: bool,
    /// As the user chose them.
    paper: Option<Paper>,
    landscape: Option<bool>,
    scale: Scale,
    region: Region,
    units: Units,
}

impl Default for ToPrint {
    fn default() -> Self {
        ToPrint {
            layer: None,
            asks_for_file: false,
            title: String::new(),
            about: String::new(),
            is_said: false,
            paper: None,
            landscape: None,
            scale: Scale::Round,
            region: Region::of_system(),
            units: Units::Metric,
        }
    }
}

impl ToPrint {
    /// Returns whether a step had asked for it.
    pub fn opened(&mut self, layer: LayerId) -> bool {
        let is_answer = std::mem::take(&mut self.asks_for_file);
        if is_answer {
            self.layer = Some(layer);
        }
        is_answer
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        steps: &mut Steps,
        analysing: &mut Analysing,
        on_map: &OnMap,
        actions: &mut Vec<Action>,
    ) {
        analysing.use_none();
        self.units = sizes::units_of_bars(sizes::measures(ui.ctx()));
        let layer = (on_map.layers.iter()).find(|(layer, ..)| Some(*layer) == self.layer);
        let title = match (&on_map.project, layer, &on_map.layers[..]) {
            (Some(project), ..) => project.clone(),
            (_, Some((_, name, _)), _) | (_, _, [(_, name, _), ..]) => name.clone(),
            _ => String::new(),
        };
        let made = self.made(on_map, layer.map(|(_, _, area)| *area), &title);
        let answers = [
            (!on_map.is_empty).then(|| match layer {
                Some((_, name, _)) => format!("All of {name}"),
                None => "The map as it is seen now".to_owned(),
            }),
            self.is_said.then(|| match made.about.is_empty() {
                true => made.title.clone(),
                false => format!("{}, {}", made.title, made.about),
            }),
            Some(paper_text(&made)),
        ];
        let open = steps.open(&TITLES, &answers);
        let mut goes_on = false;
        steps.show(ui, &TITLES, &answers, |ui| match open {
            0 => goes_on = self.show_what(ui, on_map, actions),
            1 => {
                field(
                    ui,
                    "Title:",
                    &mut self.title,
                    &title,
                    "In large letters at the top of the page",
                );
                let hint = "Such as the client and the site";
                field(ui, "Below it:", &mut self.about, "nothing", hint);
                note(
                    ui,
                    "The legend, the scale, the coordinate system and the date of today are on the page too.",
                );
                if ui.button("Go on").clicked() {
                    self.is_said = true;
                    goes_on = true;
                }
            }
            2 => {
                self.show_paper(ui, &made, on_map, layer.map(|(_, _, area)| *area));
                goes_on = ui.button("Go on").clicked();
            }
            _ => {
                if let Some(lacking) = &on_map.lacking {
                    warning(ui, lacking);
                }
                let layout = || Box::new(made.layout());
                let hint = "Writes the page to a file, with sharp lines and letters and with the map placed on the earth";
                let button = egui::Button::new("Save as PDF");
                let button = ui.add_enabled(!on_map.is_saving, button);
                if button.on_hover_text(hint).clicked() {
                    actions.push(Action::SavePage(layout()));
                }
                let hint = "Shows the page, where everything on it can be moved and changed, and a logo added";
                if ui.button("Open in Layouts").on_hover_text(hint).clicked() {
                    actions.push(Action::OpenPage(layout()));
                }
            }
        });
        if goes_on {
            steps.go_on();
        }
    }

    /// Returns whether something was chosen.
    fn show_what(&mut self, ui: &mut Ui, on_map: &OnMap, actions: &mut Vec<Action>) -> bool {
        let mut is_chosen = false;
        if on_map.is_empty {
            note(ui, "The map is empty.");
        } else {
            note(
                ui,
                "The page has every layer that is visible on the map. Which part of it?",
            );
            let is_seen = !on_map.layers.iter().any(|it| Some(it.0) == self.layer);
            if crate::app::look::radio(ui, is_seen, "The map as it is seen now").clicked() {
                self.layer = None;
                is_chosen = true;
            }
            for (layer, text, _) in &on_map.layers {
                let choice = crate::app::look::radio(
                    ui,
                    self.layer == Some(*layer),
                    format!("All of {text}"),
                );
                if choice.clicked() {
                    self.layer = Some(*layer);
                    is_chosen = true;
                }
            }
        }
        let hint = "A raster, or points, lines or polygons, to show whole";
        self.asks_for_file |= open_button(ui, hint, actions);
        is_chosen
    }

    fn show_paper(&mut self, ui: &mut Ui, made: &ReadyPage, on_map: &OnMap, layer: Option<Area>) {
        choice(ui, "Paper:", made.paper.name(), |ui| {
            let usual = self.region.papers();
            let others = Paper::NAMED.into_iter().filter(|it| !usual.contains(it));
            for paper in usual.into_iter().chain(others) {
                if (ui.selectable_label(made.paper == paper, paper.name())).clicked() {
                    self.paper = Some(paper);
                }
            }
        });
        ui.horizontal(|ui| {
            for (text, landscape) in [("Across", true), ("Upright", false)] {
                if crate::app::look::radio(ui, made.landscape == landscape, text).clicked() {
                    self.landscape = Some(landscape);
                }
            }
        });
        let fitting = self.fitting(made, on_map, layer);
        let Some(fitting) = fitting else {
            return note(
                ui,
                match on_map.is_in_3d && layer.is_none() {
                    true => "The map is seen in 3D, which has no scale.",
                    false => "The map has no coordinate system, so its scale is not known.",
                },
            );
        };
        let round = round_scale(fitting, self.units);
        let text = |scale: Scale| match scale {
            Scale::Round => format!("Round, 1:{round}"),
            Scale::Filling => "As large as it fits".to_owned(),
            Scale::Own(_) => "Of my own".to_owned(),
        };
        choice(ui, "Scale:", &text(self.scale), |ui| {
            for scale in [Scale::Round, Scale::Filling, Scale::Own(round)] {
                let is_it = std::mem::discriminant(&scale) == std::mem::discriminant(&self.scale);
                if ui.selectable_label(is_it, text(scale)).clicked() && !is_it {
                    self.scale = scale;
                }
            }
        });
        if let Scale::Own(own) = &mut self.scale {
            labelled(ui, "Scale 1:", |ui, label| {
                let speed = *own * 0.005;
                let drag = egui::DragValue::new(own).range(1.0..=1e9).speed(speed);
                ui.add(drag.max_decimals(0)).labelled_by(label);
            });
            if *own < fitting * (1.0 - 1e-9) {
                note(
                    ui,
                    "Not all of it fits at this scale: the page shows its middle.",
                );
            }
        }
    }

    /// The scale at which what is chosen just fits. `None` where it has none.
    fn fitting(&self, page: &ReadyPage, on_map: &OnMap, layer: Option<Area>) -> Option<f64> {
        match layer {
            None if on_map.is_in_3d => None,
            _ => page.fitting_scale(layer.or(on_map.view)?, on_map.crs.as_ref()),
        }
    }

    /// The page as everything is chosen now.
    fn made(&self, on_map: &OnMap, layer: Option<Area>, title: &str) -> ReadyPage {
        let area = layer.or(on_map.view);
        let is_in_3d = on_map.is_in_3d && layer.is_none();
        let place = match area.filter(|_| !is_in_3d) {
            // Not the view itself, which goes on moving.
            Some(area) => MapPlace::Area {
                west: area.west,
                south: area.south,
                east: area.east,
                north: area.north,
            },
            None => MapPlace::View(1),
        };
        let title = match self.title.trim() {
            "" => title,
            typed => typed,
        };
        let page = |landscape| ReadyPage {
            name: title.to_owned(),
            paper: self.paper.unwrap_or(self.region.papers()[0]),
            landscape,
            place: place.clone(),
            scale: None,
            title: title.to_owned(),
            about: self.about.trim().to_owned(),
            crs: on_map.crs.as_ref().map(|crs| crs.name.clone()),
            is_in_3d,
            units: self.units,
        };
        // The way round that shows more of it, or shows it larger.
        let is_wide = area.is_none_or(|area| {
            let room = |landscape| {
                let (width, height) = page(landscape).map_size();
                (width / area.width()).min(height / area.height())
            };
            room(true) >= room(false)
        });
        let mut page = page(self.landscape.unwrap_or(is_wide));
        page.scale = (self.fitting(&page, on_map, layer)).and_then(|fitting| match self.scale {
            Scale::Round => Some(round_scale(fitting, page.units)),
            Scale::Filling => None,
            Scale::Own(own) => Some(own),
        });
        page
    }
}

fn paper_text(page: &ReadyPage) -> String {
    let way = if page.landscape { "across" } else { "upright" };
    let scale = page
        .scale
        .map_or_else(String::new, |scale| format!(", 1:{scale}"));
    format!("{} {way}{scale}", page.paper.name())
}

/// The file that a page is saved in, without its ending.
pub fn file_name(layout: &PrintLayout) -> &str {
    match layout.name.trim() {
        "" => "page",
        name => name,
    }
}
