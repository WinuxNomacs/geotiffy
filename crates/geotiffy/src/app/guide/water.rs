//! The job "Find standing water": the surface, and then the places where water stands on it, for any amount of rain.

use eframe::egui::{self, Ui};
use geotiffy_core::{
    CHECK_COLUMNS, Holding, LayerId, Measure, Measures, PondCheck, PondPlace, PondState, Rain,
    SmallPonds,
};

use super::super::analysing::Analysing;
use super::super::editing::{Brush, Editor};
use super::super::keyboard::{Following, in_row};
use super::super::layers::{Action, note, warning};
use super::super::making::Around;
use super::super::panels::{name, name_field};
use super::super::polygon_choice::PolygonLayer;
use super::super::sizes::{self, Differences, Typed, area_text, rounded};
use super::super::sources::{Candidate, Source};
use super::super::standing::{
    Asked, DARKEST, Found, SoftFrom, Standing, depth_text, short_area, water_text,
};
use super::super::styling::{choice, labelled};
use super::ground::why_not;
use super::pond_tools::PondTools;
use super::{RASTER_HINT, Steps, choose_raster, chosen_or_only, open_button};

const TITLES: [&str; 3] = ["The surface", "Where water stands", "The report"];
const REPORT: usize = 2;

/// The stops of the slider of rain, in the unit shown: how far apart, and up to where. Most hollows fill within the first inch, which
/// has more than half of them. After the last one comes the stop where every hollow is full.
fn stops(measures: Measures) -> [(f64, f64); 2] {
    match measures {
        Measures::Metric => [(1.0, 25.0), (5.0, 100.0)],
        Measures::Us => [(0.05, 1.0), (0.25, 4.0)],
    }
}

/// How many stops each part has.
fn counts(measures: Measures) -> [f64; 2] {
    let [(near, middle), (far, end)] = stops(measures);
    [(middle / near).round(), ((end - middle) / far).round()]
}

/// The most rain that can be typed, in metres.
const TYPED_RAIN: f64 = 2.0;

/// What the ponds were asked for of.
#[derive(Clone, PartialEq)]
struct Begun {
    source: Source,
    band: usize,
}

pub struct ForWater {
    /// As the user chose it. The only one on the map needs no choice.
    surface: Option<LayerId>,
    /// A step has asked for a file, which is taken as its answer.
    pub asks_for_file: bool,
    begun: Option<Begun>,
    /// In metres. `None` for as much as fills every hollow.
    rain: Option<f64>,
    /// How much soaks into soft ground, in percent.
    soaks: f64,
    /// The picture that tells where the ground is soft.
    picture: Option<LayerId>,
    least_depth: Typed,
    least_area: Typed,
    pub tools: PondTools,
    /// The depth that is typed for a pond, which is the one with its deepest place here.
    measured: Option<((f64, f64), Typed)>,
    /// What was seen on site was being taken from a layer when the chosen pond was last shown.
    was_taking: bool,
    /// The layer that the checks are taken from.
    checked_layer: Option<LayerId>,
    /// The user has gone on to the report. Until then the ponds stay open, though they are an answer as soon as they are found.
    at_report: bool,
}

impl Default for ForWater {
    fn default() -> Self {
        ForWater {
            surface: None,
            asks_for_file: false,
            begun: None,
            rain: None,
            soaks: 0.0,
            picture: None,
            least_depth: Typed::default(),
            least_area: Typed::default(),
            tools: PondTools::default(),
            measured: None,
            was_taking: false,
            checked_layer: None,
            at_report: false,
        }
    }
}

/// The stop where every hollow is full.
fn full(measures: Measures) -> f64 {
    counts(measures).iter().sum::<f64>() + 1.0
}

/// The stop nearest to an amount of rain.
fn on_slider(rain: Option<f64>, measures: Measures) -> f64 {
    let Some(rain) = rain else {
        return full(measures);
    };
    let [(near, middle), (far, _)] = stops(measures);
    let rain = measures.rain().of(rain);
    let stop = match rain <= middle {
        true => rain / near,
        false => counts(measures)[0] + (rain - middle) / far,
    };
    stop.round().min(full(measures) - 1.0)
}

/// The amount at a stop.
fn rain_at(stop: f64, measures: Measures) -> Option<f64> {
    let [(near, middle), (far, _)] = stops(measures);
    let first = counts(measures)[0];
    let amount = match stop <= first {
        true => stop * near,
        false => middle + (stop - first) * far,
    };
    (stop < full(measures)).then(|| measures.rain().to_metric(amount))
}

pub fn group_title(place: PondPlace) -> &'static str {
    match place {
        PondPlace::Ground => "On the ground",
        PondPlace::AgainstBuilding => "Against a building",
        PondPlace::Roof => "On a roof",
    }
}

/// Of the list of ponds.
enum Row {
    /// With how many ponds it has, and how many of them are confirmed.
    Group(PondPlace, usize, usize),
    Pond(usize),
}

impl ForWater {
    /// Returns whether a step had asked for it.
    pub fn opened(&mut self, layer: LayerId, is_raster: bool) -> bool {
        let is_answer = self.asks_for_file && is_raster;
        if is_answer {
            self.asks_for_file = false;
            self.surface = Some(layer);
        }
        is_answer
    }

    /// `blocked` says why the marks cannot be edited now. Returns the brush that the map is to be painted with.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        steps: &mut Steps,
        (analysing, editing): (&mut Analysing, &Editor),
        blocked: Option<&str>,
        around: Around,
        actions: &mut Vec<Action>,
    ) -> Option<Brush> {
        analysing.use_none();
        let rasters = around.rasters;
        let surface = chosen_or_only(self.surface, rasters, None);
        let unusable = surface.and_then(why_not);
        let now = surface.filter(|_| unusable.is_none()).map(|raster| {
            analysing.heights.layer = Some(raster.layer());
            Begun {
                source: raster.source.clone(),
                band: analysing.heights.band(raster),
            }
        });
        // A layer that is read anew, as when its overviews are done or the map gets another coordinate system, is still the
        // surface that was asked of: the job stays where it is, with its drains and what was seen on site.
        if let (Some(now), Some(begun)) = (&now, &mut self.begun)
            && (begun.source.layer, begun.band) == (now.source.layer, now.band)
        {
            begun.source = now.source.clone();
        }
        let begun = now.clone().filter(|now| self.begun.as_ref() == Some(now));
        let found = analysing.standing.found().filter(|_| begun.is_some());
        let answers = [
            surface
                .filter(|_| begun.is_some())
                .map(|it| it.name.to_owned()),
            found.map(|found| in_all(found, &analysing.standing)),
        ];
        self.at_report &= found.is_some();
        let mut open = steps.open(&TITLES, &answers);
        if open == REPORT && !self.at_report {
            steps.stay_at(REPORT - 1);
            open = REPORT - 1;
        }
        let mut goes_on = false;
        let mut to_report = false;
        let mut brush = None;
        let hands = (editing, rasters, blocked);
        self.tools.follow(around.map);
        if open != 1 {
            self.tools.put_down();
        }
        let standing = &mut analysing.standing;
        steps.show(ui, &TITLES, &answers, |ui| match &begun {
            Some(begun) if open == 1 => {
                let checked = standing.checked();
                let (asked, painted) =
                    self.show_settings(ui, begun, &around, hands, checked, actions);
                brush = painted;
                if let Some(asked) = asked {
                    standing.want(ui.ctx(), &asked);
                    show_work(ui, standing, &asked);
                }
                let found = standing.found().cloned();
                // What was said can leave nothing to find, and has to be taken back then.
                if found.is_some() || self.tools.have_said() {
                    let tools = &mut self.tools;
                    let painted = tools.show(ui, &begun.source, standing, hands, actions);
                    brush = painted.or(brush.take());
                }
                if let Some(found) = found {
                    to_report = self.show_found(ui, standing, &found, around.polygons, actions);
                }
            }
            Some(_) if open == REPORT => {
                if let Some(found) = standing.found().cloned() {
                    self.show_report(ui, standing, &found, rasters, actions);
                }
            }
            _ => {
                note(
                    ui,
                    "The heights with all that stands on the ground, such as the surface model (DSM) of a flight. Trees are taken off it, since rain falls through them, and buildings stay.",
                );
                let chosen = surface.map(Candidate::layer);
                let clicked = choose_raster(ui, "Surface", chosen, rasters, None);
                self.surface = clicked.or(self.surface);
                if let Some(problem) = unusable {
                    warning(ui, problem);
                }
                self.asks_for_file |= open_button(ui, RASTER_HINT, actions);
                let Some((surface, mut now)) = surface.zip(now) else {
                    return;
                };
                analysing.heights.choose_band(ui, "Band:", surface);
                now.band = analysing.heights.band(surface);
                let hint = "Finds every low spot where rain would stand. The surface stays as it is";
                let button = egui::Button::new("Find the ponds");
                if ui.add(button).on_hover_text(hint).clicked() {
                    // It stays the one when others are opened.
                    self.surface = Some(surface.layer());
                    if self.begun.as_ref() != Some(&now) {
                        self.tools.start_over();
                    }
                    self.begun = Some(now);
                    standing.try_again();
                    goes_on = true;
                }
            }
        });
        if goes_on {
            steps.go_on();
        }
        // A click on a step says where the user wants to be.
        let now = steps.open(&TITLES, &answers);
        if to_report {
            self.at_report = true;
            steps.go_on();
        } else if now == REPORT {
            self.at_report = true;
        } else if open == REPORT {
            self.at_report = false;
        }
        self.tools.settle(actions);
        brush.filter(|brush| self.tools.correcting() == Some(brush.layer))
    }

    /// How much it rains, how much soaks in, and which ponds are left out. `None` while something typed is no number.
    /// With it comes the brush for soft ground.
    fn show_settings(
        &mut self,
        ui: &mut Ui,
        begun: &Begun,
        around: &Around,
        hands: (&Editor, &[Candidate], Option<&str>),
        checked: Vec<((f64, f64), bool)>,
        actions: &mut Vec<Action>,
    ) -> (Option<Asked>, Option<Brush>) {
        let measures = sizes::measures(ui.ctx());
        self.show_rain(ui, measures);
        let (soft, brush) = match self.rain {
            Some(_) => self.show_soaking(ui, hands, actions),
            None => (None, None),
        };
        if soft.is_none() {
            self.tools.put_soft_down();
        }
        let small = self.show_smallest(ui, measures);
        let kinds = self.tools.kinds(around.rasters);
        let asked = small.map(|small| Asked {
            source: begun.source.clone(),
            band: begun.band,
            map: around.map.cloned(),
            kinds,
            drains: self.tools.drains().to_vec(),
            small,
            rain: self.rain.map(|depth| Rain {
                depth,
                soaks: match soft {
                    Some(_) => self.soaks / 100.0,
                    None => 0.0,
                },
            }),
            soft,
            checked,
        });
        (asked, brush)
    }

    fn show_rain(&mut self, ui: &mut Ui, measures: Measures) {
        let unit = measures.rain();
        labelled(ui, "Rain:", |ui, label| {
            let mut stop = on_slider(self.rain, measures);
            let slider = egui::Slider::new(&mut stop, 0.0..=full(measures))
                .show_value(false)
                .step_by(1.0);
            let slider = ui.add(slider).labelled_by(label);
            if slider.changed() {
                self.rain = rain_at(stop, measures);
            }
        });
        let Some(rain) = self.rain else {
            ui.strong("Every low spot full");
            note(
                ui,
                "The most that can stand. Move the slider for an amount of rain.",
            );
            return;
        };
        ui.horizontal_wrapped(|ui| {
            let mut amount = unit.of(rain);
            let (speed, decimals) = match measures {
                Measures::Metric => (0.5, 1),
                Measures::Us => (0.05, 2),
            };
            let field = egui::DragValue::new(&mut amount)
                .range(0.0..=unit.of(TYPED_RAIN))
                .speed(speed)
                .max_decimals(decimals)
                .suffix(format!(" {}", unit.name));
            let label = ui.label("Amount:");
            let field = ui.add(field).labelled_by(label.id);
            if field.changed() {
                self.rain = Some(unit.to_metric(amount));
            }
            if ui.button("Fill every low spot").clicked() {
                self.rain = None;
            }
        });
        note(
            ui,
            "All at once: this says where water ends up, and nothing about how long it takes.",
        );
    }

    /// Returns what tells where the ground is soft, when something does.
    fn show_soaking(
        &mut self,
        ui: &mut Ui,
        hands: (&Editor, &[Candidate], Option<&str>),
        actions: &mut Vec<Action>,
    ) -> (Option<SoftFrom>, Option<Brush>) {
        let rasters = hands.1;
        let pictures = pictures_of(rasters);
        let chosen = self.picture_of(&pictures);
        let Some(chosen) = chosen else {
            note(
                ui,
                "To have some of the rain soak into lawns, open a picture of the site in colour, such as its orthophoto.",
            );
            return (None, None);
        };
        let label = ui.label("Soaks into soft ground:");
        let slider = egui::Slider::new(&mut self.soaks, 0.0..=100.0)
            .step_by(1.0)
            .max_decimals(0)
            .suffix(" %");
        ui.add(slider).labelled_by(label.id).on_hover_text(
            "Your own estimate: dry sand takes up much, and clay or wet ground little",
        );
        if self.soaks <= 0.0 {
            note(ui, "All of it runs off, as on paving or on wet ground.");
            return (None, None);
        }
        note(
            ui,
            "Your own estimate, for what is green in the picture. Trees count as soft, and dry grass does not.",
        );
        let mut picked = chosen.layer();
        if pictures.len() > 1 {
            choice(ui, "Picture:", chosen.name, |ui| {
                for picture in &pictures {
                    ui.selectable_value(&mut picked, picture.layer(), picture.name);
                }
            });
            self.picture = Some(picked);
        }
        let picture = pictures.iter().find(|it| it.layer() == picked);
        let picture = picture.unwrap_or(chosen).source.clone();
        let brush = self.tools.show_soft(ui, &picture, hands, actions);
        let soft = match self.tools.soft_of(&picture, rasters) {
            Some(marks) => SoftFrom::Marks(marks),
            None => SoftFrom::Picture(picture),
        };
        (Some(soft), brush)
    }

    /// "Hide smaller than:". Nothing typed is what a survey tells from its own noise.
    fn show_smallest(&mut self, ui: &mut Ui, measures: Measures) -> Option<SmallPonds> {
        let usual = SmallPonds::default();
        let (depth, area) = (measures.depth(), measures.area());
        self.least_depth.show_in(depth);
        self.least_area.show_in(area);
        // On a line of their own: beside the label, the unit of the area went to the next line.
        ui.label("Hide smaller than:");
        ui.horizontal(|ui| {
            for (typed, unit, usual, what) in [
                (
                    &mut self.least_depth,
                    depth,
                    usual.depth,
                    "Hide less deep than",
                ),
                (
                    &mut self.least_area,
                    area,
                    usual.area,
                    "Hide less area than",
                ),
            ] {
                let field = egui::TextEdit::singleline(&mut typed.text)
                    .desired_width(44.0)
                    .hint_text(rounded(unit.of(usual), 2));
                let field = ui.add(field);
                name_field(&field, what, &typed.text);
                ui.label(unit.name);
            }
        });
        let size = |typed: &Typed, usual: f64| match typed.is_empty() {
            true => Some(usual),
            false => typed.metric().filter(|size| *size >= 0.0),
        };
        let small = size(&self.least_depth, usual.depth).zip(size(&self.least_area, usual.area));
        let Some((depth, area)) = small else {
            warning(ui, "Type a depth and an area of 0 or more.");
            return None;
        };
        Some(SmallPonds { depth, area })
    }

    /// The picture of the site that is chosen, or the one to take without a choice.
    fn picture_of<'a, 'b>(
        &self,
        pictures: &'b [&'a Candidate<'a>],
    ) -> Option<&'b &'a Candidate<'a>> {
        (pictures.iter())
            .find(|it| Some(it.layer()) == self.picture)
            .or_else(|| pictures.iter().find(|it| it.is_visible))
            .or(pictures.first())
    }

    /// What the report holds, the picture under its map, and the button that saves it.
    fn show_report(
        &mut self,
        ui: &mut Ui,
        standing: &mut Standing,
        found: &Found,
        rasters: &[Candidate],
        actions: &mut Vec<Action>,
    ) {
        note(
            ui,
            "A page to print or send: a map of the ponds with their numbers, a table for each group with what was seen on site, the places for ice, and what nobody has seen from above.",
        );
        let pictures = pictures_of(rasters);
        let chosen = self.picture_of(&pictures).copied();
        match chosen {
            Some(chosen) if pictures.len() > 1 => {
                let mut picked = chosen.layer();
                choice(ui, "Map over:", chosen.name, |ui| {
                    for picture in &pictures {
                        ui.selectable_value(&mut picked, picture.layer(), picture.name);
                    }
                });
                self.picture = Some(picked);
            }
            Some(chosen) => note(ui, &format!("Its map lies over {}.", chosen.name)),
            None => note(
                ui,
                "Its map shows the surface in grey. With a picture of the site in colour on the map, such as its orthophoto, it lies over that.",
            ),
        }
        let picture = (pictures.iter())
            .find(|it| Some(it.layer()) == self.picture)
            .copied()
            .or(chosen);
        standing.over = picture.map(|it| it.source.clone());
        let hint = "Writes the report as one file, which any browser opens and prints";
        let button = ui.button("Save the report").on_hover_text(hint);
        if button.clicked() {
            actions.push(Action::SaveReport(standing.report(found)));
        }
    }

    /// Returns whether the user goes on to the report.
    fn show_found(
        &mut self,
        ui: &mut Ui,
        standing: &mut Standing,
        found: &Found,
        layers: &[PolygonLayer],
        actions: &mut Vec<Action>,
    ) -> bool {
        ui.separator();
        let measures = sizes::measures(ui.ctx());
        show_sums(ui, found, measures);
        if found.ponds.is_empty() {
            return false;
        }
        let mut goes_to = {
            let seen = standing.seen_at(found);
            show_list(ui, found, standing.chosen, &seen, measures)
        };
        if let Some(chosen) = standing.chosen {
            show_pond(ui, found, chosen, measures);
            let next = self.show_on_site(ui, standing, found, chosen, measures, actions);
            goes_to = goes_to.or(next);
        } else {
            note(
                ui,
                "Click a pond, here or on the map, to see what holds it and to say what was seen on site.",
            );
        }
        if let Some(chosen) = goes_to {
            standing.chosen = Some(chosen);
            if let Some(area) = found.area_of(chosen) {
                actions.push(Action::ShowPlace(around(area), found.asked.map.clone()));
            }
        }
        self.show_taking(ui, standing, found, layers);
        let hint = match found.after {
            Some(_) => {
                "Writes a polygon around the water that stands after this rain, with its numbers and what was seen on site, which becomes a layer"
            }
            None => {
                "Writes a polygon around each pond when it is full, with its numbers and what was seen on site, which becomes a layer"
            }
        };
        let mut to_report = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Save the ponds as a layer")
                .on_hover_text(hint)
                .clicked()
            {
                actions.push(Action::SavePonds);
            }
            let hint = "A page to print or send, with the map, the ponds and what was seen on site";
            to_report = ui
                .button("Go on to the report")
                .on_hover_text(hint)
                .clicked();
        });
        to_report
    }

    /// What was seen at the chosen pond on site. Returns the pond to go to.
    fn show_on_site(
        &mut self,
        ui: &mut Ui,
        standing: &mut Standing,
        found: &Found,
        index: usize,
        measures: Measures,
        actions: &mut Vec<Action>,
    ) -> Option<usize> {
        // What is taken from a layer arrives later: the field is made of it then, and not read as typed against it.
        let is_taking = standing.is_taking();
        if is_taking || self.was_taking {
            self.measured = None;
        }
        self.was_taking = is_taking;
        let before = standing.seen_at(found)[index].cloned().unwrap_or_default();
        let mut check = before.clone();
        let unit = measures.depth();
        let place = found.places[index];
        // What is typed stays as it is typed, for as long as the pond is the same.
        let typed = match &mut self.measured {
            Some((of, typed)) if *of == place => typed,
            other => {
                let mut typed = Typed::default();
                typed.show_in(unit);
                if let Some(depth) = before.measured {
                    typed.text = rounded(unit.of(depth * found.metres), 2);
                }
                &mut other.insert((place, typed)).1
            }
        };
        typed.show_in(unit);
        let mut goes_to = None;
        ui.push_id("on site", |ui| {
            ui.add_space(4.0);
            ui.strong("On site");
            ui.horizontal_wrapped(|ui| {
                for state in PondState::ALL {
                    ui.radio_value(&mut check.state, state, state_title(state));
                }
            });
            ui.horizontal(|ui| {
                let label = ui.label("Depth measured:");
                let field = egui::TextEdit::singleline(&mut typed.text).desired_width(44.0);
                let field = ui.add(field).labelled_by(label.id);
                name_field(&field, "Depth measured", &typed.text);
                ui.label(unit.name);
            });
            match typed.is_empty() {
                true => check.measured = None,
                false => match typed.metric().filter(|depth| *depth >= 0.0) {
                    // What is there stays while the text is the one made of it.
                    Some(_)
                        if before.measured.is_some_and(|depth| {
                            typed.text == rounded(unit.of(depth * found.metres), 2)
                        }) => {}
                    Some(depth) => check.measured = Some(depth / found.metres),
                    None => warning(ui, "Type a depth of 0 or more."),
                },
            }
            ui.checkbox(&mut check.on_path, "On a path")
                .on_hover_text("People walk here, so that ice is a danger");
            ui.horizontal(|ui| {
                let label = ui.label("Note:");
                let field = egui::TextEdit::singleline(&mut check.note).desired_width(170.0);
                let field = ui.add(field).labelled_by(label.id);
                name_field(&field, "Note", &check.note);
            });
            let order = found.in_order();
            let at = order.iter().position(|&it| it == index);
            ui.horizontal(|ui| {
                let before = at.and_then(|at| at.checked_sub(1)).map(|at| order[at]);
                let after = at.and_then(|at| order.get(at + 1)).copied();
                for (title, pond, hint) in [
                    ("Previous", before, "The pond before this one in the list"),
                    ("Next", after, "The pond after this one in the list"),
                ] {
                    let button = ui.add_enabled(pond.is_some(), egui::Button::new(title));
                    if button.on_hover_text(hint).clicked() {
                        goes_to = pond;
                    }
                }
                let hint = "Puts this pond into the list of the panel \"Findings\", with its depth and the note, to say what to do about it and who does it";
                if ui.button("Add to findings").on_hover_text(hint).clicked() {
                    let finding = as_finding(found, index, &check, measures);
                    actions.push(Action::AddFinding(Box::new(finding), found.asked.map.clone()));
                }
            });
            note(
                ui,
                "Kept with \"Save the ponds as a layer\", and taken back from that layer.",
            );
        });
        if check != before {
            standing.see(found, index, check);
        }
        goes_to
    }

    /// Takes what was seen on site from a layer of ponds on the map, and says what became of the checks whose pond is gone.
    fn show_taking(
        &mut self,
        ui: &mut Ui,
        standing: &mut Standing,
        found: &Found,
        layers: &[PolygonLayer],
    ) {
        let has_checks = |layer: &&PolygonLayer| {
            let columns = &layer.features.info().columns;
            columns.iter().any(|it| it.name == CHECK_COLUMNS[0])
        };
        let layers: Vec<&PolygonLayer> = layers.iter().filter(has_checks).collect();
        let chosen = (layers.iter())
            .find(|it| Some(it.layer) == self.checked_layer)
            .or(layers.first())
            .copied();
        if let Some(chosen) = chosen {
            ui.push_id("checks of a layer", |ui| {
                let mut picked = chosen.layer;
                if layers.len() > 1 {
                    choice(ui, "Seen on site in:", &chosen.name, |ui| {
                        for layer in &layers {
                            ui.selectable_value(&mut picked, layer.layer, &layer.name);
                        }
                    });
                    self.checked_layer = Some(picked);
                }
                let layer = layers.iter().find(|it| it.layer == picked).unwrap_or(&chosen);
                let hint = format!(
                    "Takes what the layer \"{}\" says was seen on site, for the ponds at the same places",
                    layer.name
                );
                let button = egui::Button::new("Take what was seen on site");
                let button = ui.add_enabled(!standing.is_taking(), button);
                if button.on_hover_text(hint).clicked() {
                    standing.take_checks(ui.ctx(), found, &layer.features, layer.crs.as_ref());
                    self.measured = None;
                }
            });
        }
        match &standing.taken {
            Some(Ok(0)) => note(ui, "That layer says nothing that was seen on site."),
            Some(Ok(1)) => note(ui, "Taken for 1 pond."),
            Some(Ok(count)) => note(ui, &format!("Taken for {count} ponds.")),
            Some(Err(problem)) => warning(ui, problem),
            None => {}
        }
        let lost = standing.lost(found);
        if lost.is_empty() {
            return;
        }
        let title = match lost.len() {
            1 => "1 pond that was looked at is no longer found:".to_owned(),
            count => format!("{count} ponds that were looked at are no longer found:"),
        };
        warning(ui, &title);
        for check in lost.iter().take(5) {
            let depth = check
                .measured
                .map(|depth| format!(", {}", depth_text(measures_of(ui), depth * found.metres)));
            let note_of = match check.note.is_empty() {
                true => String::new(),
                false => format!(": {}", check.note),
            };
            let text = format!(
                "{}{}{note_of}",
                state_title(check.state),
                depth.unwrap_or_default()
            );
            ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
        }
        if lost.len() > 5 {
            ui.weak(format!("and {} more", lost.len() - 5));
        }
        note(ui, "They are not written with the layer.");
        if ui
            .button("Forget them")
            .on_hover_text("Takes away what was seen at ponds that are no longer found")
            .clicked()
        {
            standing.forget_lost(found);
        }
    }
}

/// The pictures in colour that lie on the map.
fn pictures_of<'a>(rasters: &'a [Candidate<'a>]) -> Vec<&'a Candidate<'a>> {
    rasters
        .iter()
        .filter(|it| it.likeness == super::super::ground::Likeness::Picture && it.is_placed)
        .collect()
}

/// The ponds in a few words, as the answer of their step.
fn in_all(found: &Found, standing: &Standing) -> String {
    let seen = standing.seen_at(found);
    let there = (0..found.ponds.len()).filter(|&index| !found.is_gone(index));
    let confirmed = (seen.iter().flatten()).filter(|it| it.state == PondState::Confirmed);
    let ponds = match there.count() {
        0 => "No pond".to_owned(),
        1 => "1 pond".to_owned(),
        count => format!("{count} ponds"),
    };
    match confirmed.count() {
        0 => ponds,
        confirmed => format!("{ponds}, {confirmed} confirmed"),
    }
}

fn measures_of(ui: &Ui) -> Measures {
    sizes::measures(ui.ctx())
}

pub fn state_title(state: PondState) -> &'static str {
    match state {
        PondState::NotChecked => "Not checked",
        PondState::Confirmed => "Confirmed",
        PondState::NotThere => "Not there",
    }
}

/// What the list says of a pond in a few words.
fn in_short(found: &Found, index: usize, check: Option<&PondCheck>) -> String {
    let state = match check.map(|it| it.state) {
        Some(PondState::Confirmed) => "confirmed",
        Some(PondState::NotThere) => "not there",
        _ if found.is_mostly_unseen(index) => "mostly not seen",
        _ => "",
    };
    match check.is_some_and(|it| it.on_path) {
        true if state.is_empty() => "on a path".to_owned(),
        true => format!("{state}, path"),
        false => state.to_owned(),
    }
}

/// With as much around it as lets one see where it lies.
fn around(area: geotiffy_core::Area) -> geotiffy_core::Area {
    let more = (area.east - area.west).max(area.north - area.south) * 1.5;
    geotiffy_core::Area {
        west: area.west - more,
        south: area.south - more,
        east: area.east + more,
        north: area.north + more,
    }
}

/// How far it is, or why it ended.
fn show_work(ui: &mut Ui, standing: &mut Standing, asked: &Asked) {
    // Another amount of rain is there before one can read this.
    let progress = standing.progress().filter(|it| {
        let is_late = it.has_taken().as_millis() > 300;
        if !is_late {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        is_late
    });
    if let Some(progress) = progress {
        note(ui, "Finding where water stands.");
        ui.horizontal(|ui| {
            ui.add(egui::ProgressBar::new(progress.done()).desired_width(160.0));
            if ui.button("Stop").clicked() {
                progress.stop();
            }
        });
    }
    let trouble = standing.trouble(asked).map(|why| why.map(str::to_owned));
    match trouble {
        Some(Some(problem)) => warning(ui, &problem),
        Some(None) => {
            ui.horizontal(|ui| {
                ui.weak("Stopped.");
                if ui.button("Go on finding").clicked() {
                    standing.try_again();
                }
            });
        }
        None => {}
    }
}

/// How many there are, and where the water of the rain is.
fn show_sums(ui: &mut Ui, found: &Found, measures: Measures) {
    let water = |volume: f64| water_text(measures, volume, found.in_metres);
    let gone: Vec<usize> = (0..found.ponds.len())
        .filter(|&index| found.is_gone(index))
        .collect();
    let count = found.ponds.len() - gone.len();
    let places = match count {
        0 => "No place holds water".to_owned(),
        1 => "1 place holds water".to_owned(),
        count => format!("{count} places hold water"),
    };
    let text = match &found.after {
        None if count == 0 => places,
        None => {
            let all = (found.ponds.iter().enumerate())
                .filter(|(index, _)| !found.is_gone(*index))
                .map(|(_, pond)| pond.volume)
                .sum();
            format!("{places}: {} when full", water(all))
        }
        Some(after) => {
            let full = (after.ponds.iter().enumerate())
                .filter(|(index, pond)| pond.share >= 0.999 && !found.is_gone(*index))
                .count();
            format!("{places}, {full} of them full")
        }
    };
    ui.add(egui::Label::new(egui::RichText::new(text).strong()).wrap());
    if let Some(after) = &found.after {
        egui::Grid::new("water of the rain")
            .num_columns(2)
            .show(ui, |ui| {
                let not_there: f64 = gone.iter().map(|&index| after.ponds[index].volume).sum();
                let rows = [
                    ("Fell", after.fell),
                    ("Stands here", after.stands - not_there),
                    ("Where no pond is", not_there),
                    ("Soaked in", after.soaked),
                    ("In smaller hollows", after.elsewhere),
                    ("Ran off", after.left),
                ];
                let is_told = |(what, volume): &(&str, f64)| *volume > 0.0 || *what == "Fell";
                for (what, volume) in rows.into_iter().filter(is_told) {
                    ui.label(what);
                    ui.label(water(volume));
                    ui.end_row();
                }
            });
    }
    match found.smaller {
        0 => {}
        1 => note(ui, "1 smaller hollow is left out."),
        smaller => note(ui, &format!("{smaller} smaller hollows are left out.")),
    }
    match gone.len() {
        0 => {}
        1 => note(ui, "1 more was looked for on site and is not there."),
        gone => note(
            ui,
            &format!("{gone} more were looked for on site and are not there."),
        ),
    }
    if !found.ponds.is_empty() {
        let darkest = measures.depth();
        let darkest = format!("{} {}", rounded(darkest.of(DARKEST), 0), darkest.name);
        note(
            ui,
            &format!(
                "Darker is deeper, and darkest from {darkest} on. Hatched: nobody has seen the ground there, so it is partly a guess."
            ),
        );
    }
}

/// All about the chosen one.
/// A pond as a finding, at its deepest place on the map: with the depth that was measured on site, or else that of the survey, in
/// the unit that the window shows depths in.
fn as_finding(
    found: &Found,
    index: usize,
    check: &PondCheck,
    measures: Measures,
) -> geotiffy_core::Finding {
    let unit = measures.depth();
    let (depth, measured_by) = match check.measured {
        Some(depth) => (depth, geotiffy_core::MeasuredBy::Site),
        None => (found.now(index).depth, geotiffy_core::MeasuredBy::Survey),
    };
    let measured: f64 = rounded(unit.of(depth * found.metres), 2)
        .parse()
        .unwrap_or(0.0);
    let mut note = check.note.trim().to_owned();
    if check.on_path {
        let ice = "On a path: a place for ice.";
        note = match note.is_empty() {
            true => ice.to_owned(),
            false => format!("{ice} {note}"),
        };
    }
    geotiffy_core::Finding {
        place: found.ponds[index].deepest,
        title: "Standing water".to_owned(),
        kind: "water".to_owned(),
        measured: Some(measured),
        unit: unit.name.to_owned(),
        measured_by,
        found: geotiffy_core::today(),
        note,
        ..geotiffy_core::Finding::default()
    }
}

fn show_pond(ui: &mut Ui, found: &Found, index: usize, measures: Measures) {
    let (pond, now) = (&found.ponds[index], found.now(index));
    let area = |value: f64| {
        area_text(
            measures,
            Some(Measure {
                value,
                in_metres: found.in_metres,
            }),
        )
    };
    let depth = found.depth_text(measures, index);
    let state = match now.share {
        share if share >= 0.999 => String::new(),
        share if share <= 0.0 => ", dry after this rain".to_owned(),
        share => format!(", {:.0} % full", (share * 100.0).clamp(1.0, 99.0)),
    };
    ui.strong(format!("Pond {}: {depth} deep{state}", index + 1));
    let heights = Differences::new(measures, found.unit.as_deref(), true);
    let held = match pond.held_by {
        Some(Holding::Step(height)) => format!(
            "An edge {} high, such as the next slab, a kerb or a wall",
            depth_text(measures, height)
        ),
        Some(Holding::Rise(height)) => format!(
            "Ground that rises gently, {} over the last {}",
            depth_text(measures, height),
            match measures {
                Measures::Us => "20 inches",
                Measures::Metric => "half metre",
            }
        ),
        None => "Not known: nobody has seen the ground there".to_owned(),
    };
    let mut rows = vec![
        ("Held by", held),
        ("When full", {
            let water = water_text(measures, pond.volume, found.in_metres);
            let depth = depth_text(measures, pond.depth * found.metres);
            format!("{depth} deep, {}, {water}", area(pond.area))
        }),
        ("Runs over at", heights.text(pond.level, 2)),
        ("Land that drains to it", area(pond.drains)),
    ];
    if pond.unseen > 0.0 {
        let unseen = (pond.unseen * 100.0).clamp(1.0, 100.0);
        rows.push((
            "Not seen",
            format!("{unseen:.0} % of it, under trees or at the edge"),
        ));
    }
    for (what, text) in rows {
        let text = egui::RichText::new(format!("{what}: {text}"));
        ui.add(egui::Label::new(text).wrap());
    }
    note(ui, "The dark dot on the map is where it runs over.");
}

/// The ponds in their groups. Returns the one that is clicked.
fn show_list(
    ui: &mut Ui,
    found: &Found,
    chosen: Option<usize>,
    seen: &[Option<&PondCheck>],
    measures: Measures,
) -> Option<usize> {
    let mut rows = Vec::new();
    let is_confirmed =
        |index: &usize| seen[*index].is_some_and(|it| it.state == PondState::Confirmed);
    let is_measured = |index: usize| {
        seen[index].is_some_and(|it| it.measured.is_some() && it.state != PondState::NotThere)
    };
    for place in [
        PondPlace::Ground,
        PondPlace::AgainstBuilding,
        PondPlace::Roof,
    ] {
        let group = found.group(place);
        if !group.is_empty() {
            let confirmed = group.iter().filter(|index| is_confirmed(index)).count();
            rows.push(Row::Group(place, group.len(), confirmed));
            rows.extend(group.into_iter().map(Row::Pond));
        }
    }
    let mut clicked = None;
    let height = ui.spacing().interact_size.y;
    let list = ui.scope_id().with("rows of ponds");
    egui::ScrollArea::both()
        .id_salt("ponds")
        .max_height(height * 16.0)
        .auto_shrink([false, true])
        .show_rows_following(ui, height, rows.len() + 1, |ui, shown| {
            egui::Grid::new("ponds")
                .num_columns(6)
                .striped(true)
                .min_row_height(height)
                .start_row(shown.start)
                .show(ui, |ui| {
                    for row in shown {
                        match row.checked_sub(1).and_then(|row| rows.get(row)) {
                            None => {
                                for title in ["Pond", "Depth", "Area", "Water", "Full", ""] {
                                    ui.strong(title);
                                }
                            }
                            Some(Row::Group(place, count, confirmed)) => {
                                // Across the row, so that it does not widen the column of the numbers.
                                let (cell, _) = ui.allocate_exact_size(
                                    egui::vec2(1.0, height),
                                    egui::Sense::hover(),
                                );
                                let across = egui::Rect::from_min_size(
                                    cell.min,
                                    egui::vec2(ui.clip_rect().right() - cell.left(), height),
                                );
                                let mut title = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(across)
                                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                );
                                let count = match confirmed {
                                    0 => count.to_string(),
                                    confirmed => format!("{count}, {confirmed} confirmed"),
                                };
                                title.strong(format!("{} ({count})", group_title(*place)));
                            }
                            Some(&Row::Pond(index)) => {
                                let now = found.now(index);
                                let number = (index + 1).to_string();
                                let button =
                                    egui::Button::selectable(chosen == Some(index), number);
                                let button = in_row(ui, list, row, |ui| ui.add(button));
                                name(&button, &format!("Pond {}", index + 1));
                                if button.on_hover_text("Shows it on the map").clicked() {
                                    clicked = Some(index);
                                }
                                let measured = seen[index]
                                    .and_then(|it| it.measured)
                                    .filter(|_| is_measured(index));
                                let depth = match measured {
                                    Some(depth) => {
                                        let depth = depth_text(measures, depth * found.metres);
                                        format!("{depth}*")
                                    }
                                    None => found.depth_text(measures, index),
                                };
                                let texts = [
                                    depth,
                                    short_area(measures, now.area, found.in_metres),
                                    water_text(measures, now.volume, found.in_metres),
                                    format!("{:.0} %", now.share * 100.0),
                                ];
                                for text in texts {
                                    match found.is_gone(index) {
                                        true => ui.weak(text),
                                        false => ui.label(text),
                                    };
                                }
                                ui.weak(in_short(found, index, seen[index]));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    if (0..found.ponds.len()).any(is_measured) {
        note(ui, "* measured on site");
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_gives_the_area_of_a_pond_no_more_closely_than_a_survey_tells_it() {
        assert_eq!(short_area(Measures::Metric, 53.437, true), "53 m²");
        assert_eq!(short_area(Measures::Metric, 2.26, true), "2.3 m²");
        assert_eq!(short_area(Measures::Us, 53.437, true), "575 ft²");
        assert_eq!(short_area(Measures::Metric, 0.0, true), "0 m²");
    }

    #[test]
    fn the_slider_of_rain_stops_at_round_amounts_and_then_fills_every_hollow() {
        for (measures, all) in [
            (
                Measures::Metric,
                [
                    (0.0, 0.0),
                    (1.0, 1.0),
                    (25.0, 25.0),
                    (26.0, 30.0),
                    (40.0, 100.0),
                ],
            ),
            (
                Measures::Us,
                [
                    (0.0, 0.0),
                    (1.0, 0.05),
                    (20.0, 1.0),
                    (21.0, 1.25),
                    (32.0, 4.0),
                ],
            ),
        ] {
            for (stop, amount) in all {
                let rain = measures.rain().of(rain_at(stop, measures).unwrap());
                assert!((rain - amount).abs() < 1e-9, "{stop}: {rain}");
            }
            let full = full(measures);
            assert_eq!(full, all[4].0 + 1.0);
            assert_eq!(rain_at(full, measures), None);
            // An arrow key moves it by one stop from wherever it is.
            for stop in 0..=full as u32 {
                let stop = f64::from(stop);
                assert_eq!(on_slider(rain_at(stop, measures), measures), stop);
            }
            // More than it has is typed.
            assert_eq!(on_slider(Some(0.5), measures), full - 1.0);
        }
    }
}
