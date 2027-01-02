//! The panel "Findings": what was found on a site, whatever found it, as a list and as numbered marks on the map. They are kept
//! in a file of their own, which is written anew with every change, so that nothing has to be saved by hand.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Stroke, Ui};
use geotiffy_core::{
    Crs, Finding, FindingState, Findings, FindingsReport, LimitIs, MOST_FINDING_LEVELS, MeasuredBy,
    Measures, PerPage, SurveyFacts, convert_points,
};

use super::decorating::name_list;
use super::files::LayerFile;
use super::keyboard::Following;
use super::layers::{Action, note, warning};
use super::panels::{name, name_field};
use super::saving::Reporting;
use super::view::Placing;

mod marking;
mod photos;

pub use marking::marked_name;

/// A click this near to a mark, in points of the window, chooses its finding.
const REACH: f32 = 11.0;

/// Of a mark.
const RADIUS: f32 = 9.0;

/// The findings of a file, and the file.
struct Kept {
    file: PathBuf,
    findings: Findings,
    /// Changed since the file was written.
    is_changed: bool,
    /// The last writing went wrong, and nothing has changed since: it is not tried with every frame, but again before the
    /// findings are let go of.
    has_failed: bool,
}

/// The findings as they were when their report was asked for, and what it is made with.
struct Reported {
    findings: Findings,
    file: PathBuf,
    /// The picture under the map of the report.
    under: Option<LayerFile>,
    per_page: PerPage,
    title: String,
    name: String,
}

impl Reporting for Reported {
    fn name(&self) -> &str {
        &self.name
    }

    fn write(&self, file: &Path, _: Measures, overwrite: bool) -> Result<(), String> {
        // Without its picture the map shows the findings on white, which is better than no report.
        let under = self.under.as_ref().and_then(|it| it.open().ok());
        let report = self.findings.report(&FindingsReport {
            title: &self.title,
            file: Some(&self.file),
            under: under.as_ref().map(|(_, raster)| raster),
            per_page: self.per_page,
        });
        let report = report.map_err(|error| error.to_string())?;
        let under = self.under.as_ref().map(LayerFile::path);
        let sources: Vec<&Path> = Some(self.file.as_path()).into_iter().chain(under).collect();
        (report.save(file, &sources, overwrite)).map_err(|error| error.to_string())
    }
}

fn per_page_title(per_page: PerPage) -> &'static str {
    match per_page {
        PerPage::AsFit => "As many as fit",
        PerPage::One => "One finding",
        PerPage::Two => "Two findings",
    }
}

/// The finding that is chosen, as it is typed: the engine keeps texts without the spaces around them, which cannot be typed then.
struct Typing {
    index: usize,
    /// Of the findings when this was taken from them.
    version: u64,
    finding: Finding,
    measured: String,
    limit: String,
    /// Another number for each finding that is chosen: the fields of one must not be those of the one before to egui,
    /// which keeps what Ctrl+Z brings back by field.
    round: u64,
    /// What the engine does not take of it, said below the fields.
    refused: Option<String>,
}

/// What is known about the survey, as it is typed.
struct TypingSurvey {
    version: u64,
    survey: SurveyFacts,
}

/// Where the findings are on a map: its coordinate system, the version of the findings, and the places.
type OnMap = (Option<Crs>, u64, Vec<Option<(f64, f64)>>);

#[derive(Default)]
pub struct Listing {
    kept: Option<Kept>,
    pub chosen: Option<usize>,
    /// The next click on the map is the place of a new finding, or of the one that is chosen.
    placing: Option<Placed>,
    /// What went wrong with the last thing that was asked for.
    problem: Option<String>,
    typing: Option<Typing>,
    typing_survey: Option<TypingSurvey>,
    /// The words of the levels as they are typed, and of one to add.
    level_names: Option<(u64, Vec<String>)>,
    new_level: String,
    /// The user has asked to delete the chosen one, and has not said yes yet.
    deleting: bool,
    /// Goes up with every change of the findings.
    version: u64,
    /// How many times a finding was taken to be typed in.
    rounds: u64,
    /// Where the findings are on the map, for this coordinate system of it and this version.
    on_map: Option<OnMap>,
    photos: photos::Photos,
    /// Of the report, as they are typed and chosen.
    report_title: String,
    per_page: PerPage,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Placed {
    New,
    Chosen,
}

/// Gives the engine each field of what was typed that it takes, when it refuses the whole. Whether any was taken.
fn give_parts(findings: &mut Findings, index: usize, typed: &Finding) -> bool {
    let parts: [fn(&mut Finding, &Finding); 14] = [
        |to, from| to.title.clone_from(&from.title),
        |to, from| to.kind.clone_from(&from.kind),
        |to, from| to.level.clone_from(&from.level),
        |to, from| to.state = from.state,
        |to, from| to.to_do.clone_from(&from.to_do),
        |to, from| to.who.clone_from(&from.who),
        |to, from| to.measured = from.measured,
        |to, from| to.unit.clone_from(&from.unit),
        |to, from| to.measured_by = from.measured_by,
        |to, from| to.limit = from.limit,
        |to, from| to.limit_is = from.limit_is,
        |to, from| to.limit_from.clone_from(&from.limit_from),
        |to, from| to.found.clone_from(&from.found),
        |to, from| (to.note.clone_from(&from.note), to.new_page = from.new_page).1,
    ];
    let mut is_taken = false;
    for part in parts {
        let Some(kept) = findings.all().get(index) else {
            break;
        };
        let mut next = kept.clone();
        part(&mut next, typed);
        is_taken |= next != *kept && findings.change(index, next).is_ok();
    }
    is_taken
}

fn number(value: Option<f64>) -> String {
    value.map_or(String::new(), |value| format!("{value}"))
}

/// A number as people type it, with a point or a comma. `None` for what is none, and `Some(None)` for nothing.
fn typed_number(text: &str) -> Option<Option<f64>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let value: f64 = text.replace(',', ".").parse().ok()?;
    value.is_finite().then_some(Some(value))
}

fn state_title(state: FindingState) -> &'static str {
    match state {
        FindingState::Open => "Open",
        FindingState::Fixed => "Fixed",
        FindingState::CheckedAgain => "Checked again",
    }
}

/// The colour of a mark: the more serious, the redder, and what is done with is grey or green.
fn colour(finding: &Finding, findings: &Findings) -> Color32 {
    let [red, green, blue] = findings.colour(finding);
    Color32::from_rgb(red, green, blue)
}

impl Listing {
    pub fn file(&self) -> Option<&Path> {
        self.kept.as_ref().map(|kept| kept.file.as_path())
    }

    pub fn findings(&self) -> Option<&Findings> {
        self.kept.as_ref().map(|kept| &kept.findings)
    }

    /// What writes the report of the findings as they are now. `under` is the picture for its map.
    pub fn reported(&self, under: Option<LayerFile>) -> Option<Arc<dyn Reporting>> {
        let kept = self.kept.as_ref()?;
        let name = kept.file.file_stem().unwrap_or_default().to_string_lossy();
        Some(Arc::new(Reported {
            findings: kept.findings.clone(),
            file: kept.file.clone(),
            under,
            per_page: self.per_page,
            title: self.report_title.clone(),
            name: format!("{name}-report.html"),
        }))
    }

    /// The title of the report and what a printed page of it holds, as the section "Report" has them. `None` without a file of
    /// findings.
    pub fn report_asked(&self) -> Option<(String, PerPage)> {
        self.kept.as_ref()?;
        Some((self.report_title.clone(), self.per_page))
    }

    /// Whether the next click on the map is for it.
    pub fn takes_click(&self) -> bool {
        self.placing.is_some() && self.kept.is_some() && !self.photos.is_busy()
    }

    /// Chooses the finding whose mark was clicked. A question about deleting another one is over with it.
    pub fn pick(&mut self, index: usize) {
        if self.chosen != Some(index) {
            self.deleting = false;
        }
        self.chosen = Some(index);
    }

    /// Whether photos are asked for or copied.
    #[cfg(test)]
    pub fn is_busy_with_photos(&self) -> bool {
        self.photos.is_busy()
    }

    /// Whether every picture of a photo that was asked for is read.
    #[cfg(test)]
    pub fn has_read_photos(&self) -> bool {
        self.photos.is_read()
    }

    pub fn stop_placing(&mut self) {
        self.placing = None;
    }

    fn changed(&mut self) {
        self.version += 1;
        if let Some(kept) = &mut self.kept {
            kept.is_changed = true;
            kept.has_failed = false;
        }
    }

    /// Takes a file for the findings: one that is there is opened, and one that is not is made, with places in the coordinates
    /// of the map.
    pub fn keep_in(&mut self, file: &Path, map: Option<&Crs>) {
        self.save_now();
        let file = match file.extension() {
            Some(_) => file.to_owned(),
            None => file.with_extension("gpkg"),
        };
        let findings = match file.exists() {
            true => Findings::open(&file),
            false => {
                let findings = Findings::new(map.cloned());
                findings.save(&file, false).map(|()| findings)
            }
        };
        match findings {
            Ok(findings) => {
                *self = Listing {
                    kept: Some(Kept {
                        file,
                        findings,
                        is_changed: false,
                        has_failed: false,
                    }),
                    version: self.version + 1,
                    rounds: self.rounds,
                    ..Listing::default()
                };
            }
            Err(error) => self.problem = Some(format!("{error}.")),
        }
    }

    /// Takes the file of findings of a project that is opened. One that is gone is said, and not made anew: its findings
    /// may lie elsewhere.
    pub fn open(&mut self, file: &Path) {
        self.close();
        match file.exists() {
            true => self.keep_in(file, None),
            false => {
                self.problem = Some(format!(
                    "The file of findings of the project is not there: {}.",
                    file.display()
                ));
            }
        }
    }

    /// Saves what is not saved yet, and lets go of the file.
    pub fn close(&mut self) {
        self.save_now();
        *self = Listing::default();
    }

    /// Writes the file when the findings have changed. What goes wrong is said in the panel, and they stay as they are.
    pub fn save_now(&mut self) {
        let Some(kept) = self.kept.as_mut().filter(|kept| kept.is_changed) else {
            return;
        };
        match kept.findings.save(&kept.file, true) {
            Ok(()) => {
                if kept.has_failed {
                    self.problem = None;
                }
                (kept.is_changed, kept.has_failed) = (false, false);
            }
            Err(error) => {
                // They stay changed, so that closing, packing and the next change try again.
                kept.has_failed = true;
                self.problem = Some(format!("The findings are not saved: {error}."));
            }
        }
    }

    /// Writes the file once nobody types any more.
    pub fn settle(&mut self, context: &egui::Context) {
        // Not again with every frame after a writing that went wrong.
        let has_failed = self.kept.as_ref().is_some_and(|kept| kept.has_failed);
        if !has_failed && !context.egui_wants_keyboard_input() {
            self.save_now();
        }
    }

    /// Where the findings are in the coordinates of the map, in their order. `None` for one that has no place there.
    pub fn on_map(&mut self, map: Option<&Crs>) -> &[Option<(f64, f64)>] {
        let Some(kept) = &self.kept else {
            return &[];
        };
        let is_current = (self.on_map.as_ref())
            .is_some_and(|(of, version, _)| of.as_ref() == map && *version == self.version);
        if !is_current {
            let places: Vec<(f64, f64)> = kept.findings.all().iter().map(|it| it.place).collect();
            let converted = match (kept.findings.crs(), map) {
                (Some(own), Some(map)) if own != map => {
                    convert_points(own, map, &places).unwrap_or_else(|_| vec![None; places.len()])
                }
                _ => places.into_iter().map(Some).collect(),
            };
            self.on_map = Some((map.cloned(), self.version, converted));
        }
        &self.on_map.as_ref().expect("just made").2
    }

    /// A place of the map in the coordinates of the file.
    fn in_file(&self, place: (f64, f64), map: Option<&Crs>) -> Result<(f64, f64), String> {
        let own = self.kept.as_ref().and_then(|kept| kept.findings.crs());
        match (map, own) {
            (Some(map), Some(own)) if own != map => convert_points(map, own, &[place])
                .ok()
                .and_then(|converted| converted[0])
                .ok_or_else(|| {
                    "That place has no coordinates in the system of the file of findings."
                        .to_owned()
                }),
            _ => Ok(place),
        }
    }

    /// Adds a finding whose place is in the coordinates of the map, and chooses it. Returns whether it is there now.
    pub fn add(&mut self, mut finding: Finding, map: Option<&Crs>) -> bool {
        let added = self.in_file(finding.place, map).and_then(|place| {
            finding.place = place;
            let kept = (self.kept.as_mut()).ok_or("Choose a file for the findings first.")?;
            kept.findings
                .add(finding)
                .map_err(|error| format!("{error}."))
        });
        match added {
            Ok(index) => {
                self.chosen = Some(index);
                self.problem = None;
                self.deleting = false;
                self.changed();
                self.save_now();
                true
            }
            Err(problem) => {
                self.problem = Some(problem);
                false
            }
        }
    }

    /// A click on the map while it takes one: the place of a new finding, or the new place of the chosen one.
    pub fn click(&mut self, place: (f64, f64), map: Option<&Crs>) {
        let Some(placed) = self.placing.take() else {
            return;
        };
        match placed {
            Placed::New => {
                let count = self.findings().map_or(0, |it| it.all().len());
                let finding = Finding {
                    place,
                    title: format!("Finding {}", count + 1),
                    found: geotiffy_core::today(),
                    ..Finding::default()
                };
                self.add(finding, map);
            }
            Placed::Chosen => {
                let moved = self.in_file(place, map).and_then(|place| {
                    let index = self.chosen.ok_or("No finding is chosen.")?;
                    let kept = self.kept.as_mut().ok_or("There is no file of findings.")?;
                    let mut finding =
                        (kept.findings.all().get(index).cloned()).ok_or("That finding is gone.")?;
                    finding.place = place;
                    (kept.findings.change(index, finding)).map_err(|error| format!("{error}."))
                });
                match moved {
                    Ok(()) => {
                        self.changed();
                        self.save_now();
                    }
                    Err(problem) => self.problem = Some(problem),
                }
            }
        }
    }

    /// The finding whose mark is at a point of the window: the last of them, which is drawn on top.
    pub fn mark_at(
        &mut self,
        window: Rect,
        placing: &Placing,
        map: Option<&Crs>,
        pointer: Pos2,
    ) -> Option<usize> {
        let places = self.on_map(map);
        let near = |place: &Option<(f64, f64)>| {
            let at = placing.to_window(window, (*place)?)?;
            (at.distance(pointer) <= REACH).then_some(())
        };
        places.iter().rposition(|place| near(place).is_some())
    }

    /// A mark with its number for each finding. The chosen one has a ring around it.
    pub fn draw(&mut self, painter: &Painter, window: Rect, placing: &Placing, map: Option<&Crs>) {
        let chosen = self.chosen;
        let places = self.on_map(map).to_vec();
        let Some(findings) = self.findings() else {
            return;
        };
        let draw = |index: usize| {
            let (Some(finding), Some(place)) = (findings.all().get(index), places[index]) else {
                return;
            };
            let Some(at) = placing.to_window(window, place) else {
                return;
            };
            if !window.expand(RADIUS).contains(at) {
                return;
            }
            let is_chosen = chosen == Some(index);
            if is_chosen {
                painter.circle_stroke(at, RADIUS + 3.5, Stroke::new(2.0, Color32::BLACK));
                painter.circle_stroke(at, RADIUS + 2.0, Stroke::new(2.0, Color32::WHITE));
            }
            let ring = Stroke::new(1.5, Color32::WHITE);
            painter.circle(at, RADIUS, colour(finding, findings), ring);
            let size = if index + 1 >= 100 { 8.5 } else { 11.0 };
            painter.text(
                at,
                Align2::CENTER_CENTER,
                index + 1,
                FontId::proportional(size),
                Color32::WHITE,
            );
        };
        // The chosen one last, so that it lies on top.
        for index in (0..places.len()).filter(|index| chosen != Some(*index)) {
            draw(index);
        }
        if let Some(chosen) = chosen.filter(|chosen| *chosen < places.len()) {
            draw(chosen);
        }
        self.draw_photos(painter, window, placing, map);
    }

    /// The panel. `map` is the coordinate system of the map, and `has_map` whether there is anything on it to click on.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        map: Option<&Crs>,
        has_map: bool,
        actions: &mut Vec<Action>,
    ) {
        if let Some(problem) = &self.problem {
            warning(ui, problem);
        }
        if self.photos.is_busy() {
            // The copies are for the findings as they are now.
            ui.disable();
        }
        let Some(kept) = &self.kept else {
            self.placing = None;
            note(
                ui,
                "What was found on a site, each with its place, how serious it is and what to do about it. They are kept in a file \
                 of their own, which is saved with every change.",
            );
            ui.horizontal_wrapped(|ui| {
                let new = ui
                    .button("New file of findings")
                    .on_hover_text("Asks where to keep them, and starts with none");
                if new.clicked() {
                    actions.push(Action::NewFindings);
                }
                let open = ui
                    .button("Open a file of findings")
                    .on_hover_text("One that was made here, or with \"geotiffy findings\"");
                if open.clicked() {
                    actions.push(Action::OpenFindings);
                }
            });
            return;
        };
        let file = kept.file.file_name().unwrap_or_default();
        let file = file.to_string_lossy().into_owned();
        let hint = kept.file.display().to_string();
        let count = kept.findings.all().len();
        ui.add(egui::Label::new(RichText::new(&file).weak().small()).truncate())
            .on_hover_text(hint);
        if !kept.findings.not_kept().is_empty() {
            let names = kept.findings.not_kept().join(", ");
            let text = format!(
                "This file holds what is not of findings, which a change here does not keep: {names}."
            );
            warning(ui, &text);
        }
        self.chosen = self.chosen.filter(|chosen| *chosen < count);
        if let Some(goes_to) = self.show_list(ui) {
            self.choose(goes_to, map, actions);
        }
        ui.horizontal_wrapped(|ui| {
            let is_placing = self.placing == Some(Placed::New);
            let add = ui
                .add_enabled(
                    has_map,
                    egui::Button::selectable(is_placing, "Add a finding"),
                )
                .on_hover_text("Then click the place on the map")
                .on_disabled_hover_text("Open a layer first: a finding has a place on the map");
            if add.clicked() {
                self.placing = (!is_placing).then_some(Placed::New);
            }
            ui.menu_button("File", |ui| {
                if ui.button("New file of findings").clicked() {
                    actions.push(Action::NewFindings);
                    ui.close();
                }
                if ui.button("Open a file of findings").clicked() {
                    actions.push(Action::OpenFindings);
                    ui.close();
                }
            })
            .response
            .on_hover_text("Another file of findings. This one is saved already");
        });
        if self.placing == Some(Placed::New) {
            note(ui, "Click the place on the map. Esc gives up.");
        }
        self.show_photo_tools(ui, actions);
        if let Some(index) = self.chosen {
            ui.separator();
            self.show_chosen(ui, index, map, actions);
        } else if count > 0 {
            note(
                ui,
                "Click a finding, here or on the map, to see and change it.",
            );
        }
        ui.separator();
        self.show_report(ui, count, actions);
        self.show_levels(ui);
        self.show_survey(ui);
    }

    /// What the report is to be like, and the buttons that save it and the table.
    fn show_report(&mut self, ui: &mut Ui, count: usize, actions: &mut Vec<Action>) {
        egui::CollapsingHeader::new("Report")
            .id_salt("report of findings")
            .show(ui, |ui| {
                note(
                    ui,
                    "A page for a browser, which prints it or saves it as PDF: the counts, a map with the topmost picture under \
                     the findings, a list, and each finding with its photos. No finding is cut across two printed pages.",
                );
                ui.horizontal(|ui| {
                    ui.label("Title:");
                    let field = egui::TextEdit::singleline(&mut self.report_title)
                        .hint_text("Findings")
                        .char_limit(200)
                        .desired_width(160.0);
                    let field = ui.add(field);
                    name_field(&field, "Title of the report", &self.report_title);
                });
                ui.horizontal(|ui| {
                    ui.label("On each page:");
                    let list = egui::ComboBox::from_id_salt("findings on each page")
                        .selected_text(per_page_title(self.per_page))
                        .show_ui(ui, |ui| {
                            for per_page in [PerPage::AsFit, PerPage::One, PerPage::Two] {
                                let title = per_page_title(per_page);
                                ui.selectable_value(&mut self.per_page, per_page, title);
                            }
                        });
                    name_list(&list.response, "On each page:");
                    list.response.on_hover_text(
                        "Of the printed report. A finding that says \"Starts a new page in the report\" does so anyway",
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    let none = "There are no findings yet";
                    let report = ui
                        .add_enabled(count > 0, egui::Button::new("Save the report"))
                        .on_hover_text("Asks where, and writes a page for a browser (.html)")
                        .on_disabled_hover_text(none);
                    if report.clicked() {
                        actions.push(Action::SaveFindingsReport);
                    }
                    let table = ui
                        .add_enabled(count > 0, egui::Button::new("Save as CSV"))
                        .on_hover_text("Asks where, and writes a table for a spreadsheet, a row for each finding")
                        .on_disabled_hover_text(none);
                    if table.clicked() {
                        actions.push(Action::SaveFindingsTable);
                    }
                });
            });
    }

    fn choose(&mut self, index: usize, map: Option<&Crs>, actions: &mut Vec<Action>) {
        self.chosen = Some(index);
        self.deleting = false;
        self.placing = None;
        if let Some(Some((x, y))) = self.on_map(map).get(index).copied() {
            actions.push(Action::GoTo((x, y)));
        }
    }

    /// The findings, each a row to click. Returns the one that was clicked.
    fn show_list(&mut self, ui: &mut Ui) -> Option<usize> {
        let findings = self.findings()?;
        if findings.all().is_empty() {
            note(ui, "None yet.");
            return None;
        }
        let mut clicked = None;
        let height = ui.spacing().interact_size.y;
        let list = ui.scope_id().with("rows of findings");
        let chosen = self.chosen;
        egui::ScrollArea::vertical()
            .id_salt("findings")
            .max_height(height * 10.0)
            .auto_shrink([false, true])
            .show_rows_following(ui, height, findings.all().len(), |ui, shown| {
                for index in shown {
                    let finding = &findings.all()[index];
                    super::keyboard::in_row(ui, list, index, |ui| {
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(
                                egui::vec2(10.0, height),
                                egui::Sense::hover(),
                            );
                            let fill = colour(finding, findings);
                            ui.painter().circle_filled(dot.center(), 4.5, fill);
                            let mut about = state_title(finding.state).to_owned();
                            if let Some(level) = &finding.level {
                                about = format!("{level}, {}", about.to_lowercase());
                            }
                            let text = format!("{}  {}", index + 1, finding.title);
                            let row = ui
                                .add(egui::Button::selectable(chosen == Some(index), text))
                                .on_hover_text(&about);
                            name(&row, &format!("Finding {}: {}", index + 1, finding.title));
                            if row.clicked() {
                                clicked = Some(index);
                            }
                            ui.add(
                                egui::Label::new(RichText::new(about).weak().small()).truncate(),
                            );
                        });
                    });
                }
            });
        clicked
    }

    /// The chosen finding, with every part of it to change.
    fn show_chosen(
        &mut self,
        ui: &mut Ui,
        index: usize,
        map: Option<&Crs>,
        actions: &mut Vec<Action>,
    ) {
        let version = self.version;
        let Some(kept) = &self.kept else {
            return;
        };
        let Some(before) = kept.findings.all().get(index) else {
            return;
        };
        let levels = kept.findings.levels().to_vec();
        if !(self.typing.as_ref()).is_some_and(|it| it.index == index && it.version == version) {
            // The same finding after a change from elsewhere keeps its fields, and so where the user types in them.
            let round = match &self.typing {
                Some(typing) if typing.index == index => typing.round,
                _ => {
                    self.rounds += 1;
                    self.rounds
                }
            };
            self.typing = Some(Typing {
                index,
                version,
                finding: before.clone(),
                measured: number(before.measured),
                limit: number(before.limit),
                round,
                refused: None,
            });
        }
        let typing = self.typing.as_mut().expect("just made");
        let typed_before = typing.finding.clone();
        let finding = &mut typing.finding;
        let refused = typing.refused.clone();
        ui.push_id(("finding", typing.round), |ui| {
            ui.strong(format!("Finding {}", index + 1));
            let line = |ui: &mut Ui, title: &str, text: &mut String, hint: &str| {
                ui.horizontal(|ui| {
                    let label = ui.label(format!("{title}:"));
                    let field = egui::TextEdit::singleline(text).desired_width(f32::INFINITY);
                    let field = ui.add(field).labelled_by(label.id);
                    name_field(&field, title, text);
                    if !hint.is_empty() {
                        field.on_hover_text(hint);
                    }
                });
            };
            line(ui, "Title", &mut finding.title, "");
            line(
                ui,
                "Kind",
                &mut finding.kind,
                "What kind of thing it is, such as water or thermal, in your own words",
            );
            ui.horizontal(|ui| {
                let label = ui.label("How serious:");
                let chosen = finding.level.clone().unwrap_or_else(|| "Not said".to_owned());
                let list = egui::ComboBox::from_id_salt("level")
                    .selected_text(chosen)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut finding.level, None, "Not said");
                        for level in &levels {
                            ui.selectable_value(&mut finding.level, Some(level.clone()), level);
                        }
                    });
                let list = list.response.labelled_by(label.id);
                name_list(&list, "How serious:");
                list.on_hover_text("The levels are your own words: see \"Levels\" below");
            });
            ui.horizontal_wrapped(|ui| {
                for state in FindingState::ALL {
                    ui.radio_value(&mut finding.state, state, state_title(state));
                }
            });
            let text = |ui: &mut Ui, title: &str, text: &mut String, hint: &str| {
                let label = ui.label(format!("{title}:"));
                let field = egui::TextEdit::multiline(text)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY);
                let field = ui.add(field).labelled_by(label.id);
                name_field(&field, title, text);
                if !hint.is_empty() {
                    field.on_hover_text(hint);
                }
            };
            text(ui, "What to do", &mut finding.to_do, "");
            line(ui, "Who does it", &mut finding.who, "");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = ui.label("Measured:");
                let field = egui::TextEdit::singleline(&mut typing.measured).desired_width(50.0);
                let field = ui.add(field).labelled_by(label.id);
                name_field(&field, "Measured", &typing.measured);
                let unit = egui::TextEdit::singleline(&mut finding.unit)
                    .desired_width(48.0)
                    .hint_text("unit");
                let unit = ui.add(unit);
                name_field(&unit, "Unit", &finding.unit);
                unit.on_hover_text("The unit of the measurement and of its limit, such as in, mm or %");
            });
            ui.horizontal_wrapped(|ui| {
                for (by, title, hint) in [
                    (MeasuredBy::Survey, "On the survey", "Measured on the layers of the map"),
                    (
                        MeasuredBy::Site,
                        "On site",
                        "Measured on site, such as with a tape, which reads a low step more exactly",
                    ),
                ] {
                    ui.radio_value(&mut finding.measured_by, by, title)
                        .on_hover_text(hint);
                }
            });
            ui.horizontal(|ui| {
                let label = ui.label("Limit:");
                let side = egui::ComboBox::from_id_salt("limit is")
                    .selected_text(finding.limit_is.name())
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        for is in LimitIs::ALL {
                            ui.selectable_value(&mut finding.limit_is, is, is.name());
                        }
                    });
                name_list(&side.response, "Side of the limit:");
                side.response
                    .on_hover_text("On which side of the limit the measurement passes");
                let field = egui::TextEdit::singleline(&mut typing.limit).desired_width(50.0);
                let field = ui.add(field).labelled_by(label.id);
                name_field(&field, "Limit", &typing.limit);
                ui.label(&finding.unit);
            });
            for (typed, value, what) in [
                (&typing.measured, &mut finding.measured, "measurement"),
                (&typing.limit, &mut finding.limit, "limit"),
            ] {
                match typed_number(typed) {
                    Some(number) => *value = number,
                    // The number stays as it was, and the other fields are taken.
                    None => warning(ui, &format!("The {what} is a number, such as 1.25.")),
                }
            }
            match finding.passes() {
                Some(true) => note(ui, "It passes."),
                Some(false) => warning(ui, "It fails: the measurement is beyond the limit."),
                None => {}
            }
            line(
                ui,
                "Limit from",
                &mut finding.limit_from,
                "The rule or the document that the limit is from. Geotiffy knows no rules: which one holds here is yours to say",
            );
            line(ui, "Found on", &mut finding.found, "The day, written as 2027-01-31");
            text(ui, "Note", &mut finding.note, "");
            ui.checkbox(&mut finding.new_page, "Starts a new page in the report");
            if let Some(refused) = &refused {
                warning(ui, refused);
            }
        });
        let typed = typing.finding.clone();
        if typed != typed_before {
            let kept = self.kept.as_mut().expect("it was there");
            let (is_taken, refused) = match kept.findings.change(index, typed.clone()) {
                Ok(()) => (true, None),
                // One field that is wrong must not hold back the others, which would be lost with the next finding chosen.
                Err(error) => (
                    give_parts(&mut kept.findings, index, &typed),
                    Some(format!("Not taken yet: {error}.")),
                ),
            };
            if is_taken {
                self.problem = None;
                self.changed();
            }
            // What was typed stays as it was typed.
            if let Some(typing) = &mut self.typing {
                typing.version = self.version;
                typing.refused = refused;
            }
        }
        self.show_photos(ui, index, actions);
        ui.horizontal_wrapped(|ui| {
            let is_moving = self.placing == Some(Placed::Chosen);
            let moved = ui
                .add(egui::Button::selectable(is_moving, "Move it"))
                .on_hover_text("Then click its new place on the map");
            if moved.clicked() {
                self.placing = (!is_moving).then_some(Placed::Chosen);
            }
            if ui
                .button("Show it")
                .on_hover_text("Moves the map to where it is")
                .clicked()
            {
                self.choose(index, map, actions);
            }
            match self.deleting {
                false => {
                    if ui.button("Delete").clicked() {
                        self.deleting = true;
                    }
                }
                true => {
                    let yes = ui.button("Delete it for good").on_hover_text(
                        "It is taken out of the file, and the numbers after it move up",
                    );
                    if yes.clicked() {
                        self.delete(index);
                    }
                    if ui.button("Keep it").clicked() {
                        self.deleting = false;
                    }
                }
            }
        });
        if self.placing == Some(Placed::Chosen) {
            note(ui, "Click its new place on the map. Esc gives up.");
        }
    }

    fn delete(&mut self, index: usize) {
        self.deleting = false;
        let Some(kept) = &mut self.kept else {
            return;
        };
        match kept.findings.remove(index) {
            Ok(_) => {
                self.chosen = None;
                self.typing = None;
                self.photos.forget_finding(index);
                self.changed();
                self.save_now();
            }
            Err(error) => self.problem = Some(format!("{error}.")),
        }
    }

    /// The levels, to give them the words of the user.
    fn show_levels(&mut self, ui: &mut Ui) {
        let version = self.version;
        let Some(kept) = &mut self.kept else {
            return;
        };
        let mut change: Option<Result<(), geotiffy_core::Error>> = None;
        egui::CollapsingHeader::new("Levels")
            .id_salt("levels of findings")
            .show(ui, |ui| {
                note(
                    ui,
                    "How serious a finding can be, in your own words, from the least serious to the most.",
                );
                let levels = kept.findings.levels().to_vec();
                if !(self.level_names.as_ref()).is_some_and(|(of, _)| *of == version) {
                    self.level_names = Some((version, levels.clone()));
                }
                let names = &mut self.level_names.as_mut().expect("just made").1;
                for (index, level) in levels.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let field = egui::TextEdit::singleline(&mut names[index]).desired_width(120.0);
                        let field = ui.add(field);
                        name_field(&field, &format!("Level {}", index + 1), &names[index]);
                        if field.lost_focus() && names[index].trim() != level {
                            change = Some(kept.findings.rename_level(level, &names[index]));
                        }
                        let up = ui
                            .add_enabled(index > 0, egui::Button::new("Up"))
                            .on_hover_text("Less serious than the one above it now");
                        name(&up, &format!("Move the level {level} up"));
                        if up.clicked() {
                            let mut order = levels.clone();
                            order.swap(index - 1, index);
                            change = Some(kept.findings.set_levels(&order));
                        }
                        let remove = ui
                            .add_enabled(levels.len() > 1, egui::Button::new("Remove"))
                            .on_hover_text("A level that findings have stays until they have another");
                        name(&remove, &format!("Remove the level {level}"));
                        if remove.clicked() {
                            let mut fewer = levels.clone();
                            fewer.remove(index);
                            change = Some(kept.findings.set_levels(&fewer));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    let field = egui::TextEdit::singleline(&mut self.new_level)
                        .desired_width(120.0)
                        .hint_text("Another level");
                    let field = ui.add(field);
                    name_field(&field, "Another level", &self.new_level);
                    let can_add =
                        !self.new_level.trim().is_empty() && levels.len() < MOST_FINDING_LEVELS;
                    let add = ui
                        .add_enabled(can_add, egui::Button::new("Add"))
                        .on_hover_text("The most serious, after the others");
                    name(&add, "Add the level");
                    if add.clicked() {
                        let mut more = levels.clone();
                        more.push(self.new_level.clone());
                        change = Some(kept.findings.set_levels(&more));
                    }
                });
            });
        match change {
            Some(Ok(())) => {
                self.new_level.clear();
                self.problem = None;
                self.level_names = None;
                self.typing = None;
                self.changed();
                self.save_now();
            }
            Some(Err(error)) => {
                let mut text = error.to_string();
                if let Some(first) = text.get(..1) {
                    text = first.to_uppercase() + &text[1..];
                }
                self.problem = Some(format!("{text}."));
                self.level_names = None;
            }
            None => {}
        }
    }

    /// What is known about the survey, which goes with the findings as evidence.
    fn show_survey(&mut self, ui: &mut Ui) {
        let version = self.version;
        let Some(kept) = &mut self.kept else {
            return;
        };
        let mut changed = None;
        egui::CollapsingHeader::new("The survey")
            .id_salt("survey of findings")
            .show(ui, |ui| {
                note(
                    ui,
                    "What the findings are from, which goes with them as evidence.",
                );
                if !(self.typing_survey.as_ref()).is_some_and(|it| it.version == version) {
                    self.typing_survey = Some(TypingSurvey {
                        version,
                        survey: kept.findings.survey().clone(),
                    });
                }
                let typing = self.typing_survey.as_mut().expect("just made");
                let before = typing.survey.clone();
                for (title, text, hint) in [
                    (
                        "Surveyed on",
                        &mut typing.survey.surveyed,
                        "The day, written as 2027-01-31",
                    ),
                    (
                        "Equipment",
                        &mut typing.survey.equipment,
                        "The drone, the camera and what else was used",
                    ),
                    (
                        "Conditions",
                        &mut typing.survey.conditions,
                        "The weather and the like on that day",
                    ),
                ] {
                    ui.horizontal(|ui| {
                        let label = ui.label(format!("{title}:"));
                        let field = egui::TextEdit::singleline(text).desired_width(f32::INFINITY);
                        let field = ui.add(field).labelled_by(label.id);
                        name_field(&field, title, text);
                        field.on_hover_text(hint);
                    });
                }
                if typing.survey != before {
                    changed = Some(kept.findings.set_survey(typing.survey.clone()));
                }
            });
        match changed {
            Some(Ok(())) => {
                self.problem = None;
                self.changed();
                if let Some(typing) = &mut self.typing_survey {
                    typing.version = self.version;
                }
                if let Some(typing) = &mut self.typing {
                    typing.version = self.version;
                }
                if let Some(names) = &mut self.level_names {
                    names.0 = self.version;
                }
            }
            Some(Err(error)) => self.problem = Some(format!("Not taken yet: {error}.")),
            None => {}
        }
    }
}
