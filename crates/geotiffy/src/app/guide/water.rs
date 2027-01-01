//! The job "Find standing water": the surface, and then the places where water stands on it, for any amount of rain.

use eframe::egui::{self, Ui};
use geotiffy_core::{Holding, LayerId, Measure, Measures, PondPlace, Rain, SmallPonds};

use super::super::analysing::Analysing;
use super::super::editing::{Brush, Editor};
use super::super::keyboard::{Following, in_row};
use super::super::layers::{Action, note, warning};
use super::super::making::Around;
use super::super::panels::{name, name_field};
use super::super::sizes::{self, Differences, Typed, area_text, rounded};
use super::super::sources::{Candidate, Source};
use super::super::standing::{
    Asked, DARKEST, Found, SoftFrom, Standing, depth_text, short_area, water_text,
};
use super::super::styling::{choice, labelled};
use super::ground::why_not;
use super::pond_tools::PondTools;
use super::{RASTER_HINT, Steps, choose_raster, chosen_or_only, open_button};

const TITLES: [&str; 2] = ["The surface", "Where water stands"];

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
    Group(PondPlace, usize),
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
        let begun = now.clone().filter(|now| self.begun.as_ref() == Some(now));
        let answers = [surface
            .filter(|_| begun.is_some())
            .map(|it| it.name.to_owned())];
        let open = steps.open(&TITLES, &answers);
        let mut goes_on = false;
        let mut brush = None;
        let hands = (editing, rasters, blocked);
        self.tools.follow(around.map);
        if open != 1 {
            self.tools.put_down();
        }
        let standing = &mut analysing.standing;
        steps.show(ui, &TITLES, &answers, |ui| match &begun {
            Some(begun) if open == 1 => {
                let (asked, painted) = self.show_settings(ui, begun, &around, hands, actions);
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
                    self.show_found(ui, standing, &found, actions);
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
        let pictures: Vec<&Candidate> = rasters
            .iter()
            .filter(|it| it.likeness == super::super::ground::Likeness::Picture && it.is_placed)
            .collect();
        let chosen = (pictures.iter())
            .find(|it| Some(it.layer()) == self.picture)
            .or_else(|| pictures.iter().find(|it| it.is_visible))
            .or(pictures.first());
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

    fn show_found(
        &mut self,
        ui: &mut Ui,
        standing: &mut Standing,
        found: &Found,
        actions: &mut Vec<Action>,
    ) {
        ui.separator();
        let measures = sizes::measures(ui.ctx());
        show_sums(ui, found, measures);
        if found.ponds.is_empty() {
            return;
        }
        if let Some(chosen) = standing.chosen {
            show_pond(ui, found, chosen, measures);
        } else {
            note(
                ui,
                "Click a pond, here or on the map, to see what holds it.",
            );
        }
        let hint = match found.after {
            Some(_) => {
                "Writes a polygon around the water that stands after this rain, with its numbers, which becomes a layer"
            }
            None => {
                "Writes a polygon around each pond when it is full, with its numbers, which becomes a layer"
            }
        };
        if ui
            .button("Save the ponds as a layer")
            .on_hover_text(hint)
            .clicked()
        {
            actions.push(Action::SavePonds);
        }
        if let Some(chosen) = show_list(ui, found, standing.chosen, measures) {
            standing.chosen = Some(chosen);
            if let Some(area) = found.area_of(chosen) {
                actions.push(Action::ShowPlace(around(area), found.asked.map.clone()));
            }
        }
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
    let count = found.ponds.len();
    let places = match count {
        0 => "No place holds water".to_owned(),
        1 => "1 place holds water".to_owned(),
        count => format!("{count} places hold water"),
    };
    let text = match &found.after {
        None if count == 0 => places,
        None => {
            let all = found.ponds.iter().map(|pond| pond.volume).sum();
            format!("{places}: {} when full", water(all))
        }
        Some(after) => {
            let full = after
                .ponds
                .iter()
                .filter(|pond| pond.share >= 0.999)
                .count();
            format!("{places}, {full} of them full")
        }
    };
    ui.add(egui::Label::new(egui::RichText::new(text).strong()).wrap());
    if let Some(after) = &found.after {
        egui::Grid::new("water of the rain")
            .num_columns(2)
            .show(ui, |ui| {
                let rows = [
                    ("Fell", after.fell),
                    ("Stands here", after.stands),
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
    if count > 0 {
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
            "Ground that rises gently, {} over the last half metre",
            depth_text(measures, height)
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
    measures: Measures,
) -> Option<usize> {
    let mut rows = Vec::new();
    for place in [
        PondPlace::Ground,
        PondPlace::AgainstBuilding,
        PondPlace::Roof,
    ] {
        let group = found.group(place);
        if !group.is_empty() {
            rows.push(Row::Group(place, group.len()));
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
                            Some(Row::Group(place, count)) => {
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
                                ui.label(found.depth_text(measures, index));
                                ui.label(short_area(measures, now.area, found.in_metres));
                                ui.label(water_text(measures, now.volume, found.in_metres));
                                ui.label(format!("{:.0} %", now.share * 100.0));
                                ui.weak(match found.is_mostly_unseen(index) {
                                    true => "mostly not seen",
                                    false => "",
                                });
                            }
                        }
                        ui.end_row();
                    }
                });
        });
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
