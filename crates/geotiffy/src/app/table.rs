//! The panel "Table": the features of a vector layer as rows, sorted by a column and filtered by an expression, and which of
//! them are selected. Only the rows in sight are drawn, so a layer of a million features scrolls as one of ten does.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Id, Rect, Sense, Ui, pos2, vec2};
use geotiffy_core::{ColumnSummary, Entry, Expression, Features, LayerData, LayerId, Map};

use super::identify::{Ring, shown};
use super::jobs::{Job, Progress};
use super::layers::{Action, warning};
use super::measuring::{Kind, Measuring};
use super::panels::{name, name_field};
use super::status::number_text;
use super::vectors::VectorShown;

/// The height of a row, and of the titles of the columns.
const ROW: f32 = 18.0;

/// The width of the column with the numbers of the features.
const NUMBERS: f32 = 56.0;

/// A column is at least and at most this wide, from its title and the first rows.
const NARROWEST: f32 = 48.0;
const WIDEST: f32 = 260.0;

/// Of so many rows the width of a column is measured.
const MEASURED_ROWS: usize = 50;

/// How many entries a summary names.
const COMMON_SHOWN: usize = 3;

/// How the features picked are combined with those selected before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combine {
    Replace,
    Add,
    Remove,
}

impl Combine {
    const ALL: [Combine; 3] = [Combine::Replace, Combine::Add, Combine::Remove];

    fn text(self) -> &'static str {
        match self {
            Combine::Replace => "replace the selection",
            Combine::Add => "are added to it",
            Combine::Remove => "are taken out of it",
        }
    }
}

/// The features of a layer that are selected, by their number in the file.
#[derive(Default)]
pub struct Selected {
    rows: BTreeSet<usize>,
    /// Raised at each change, so that what follows from them is worked out again.
    version: u64,
}

impl Selected {
    pub fn rows(&self) -> &BTreeSet<usize> {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn combine(&mut self, picked: impl IntoIterator<Item = usize>, how: Combine) {
        match how {
            Combine::Replace => self.rows = picked.into_iter().collect(),
            Combine::Add => self.rows.extend(picked),
            Combine::Remove => {
                for row in picked {
                    self.rows.remove(&row);
                }
            }
        }
        self.version += 1;
    }

    /// Selects a feature that is not, and the reverse.
    pub fn toggle(&mut self, row: usize) {
        if !self.rows.remove(&row) {
            self.rows.insert(row);
        }
        self.version += 1;
    }

    /// Selects those of `count` features that are not, in place of those that are.
    pub fn invert(&mut self, count: usize) {
        self.rows = (0..count).filter(|row| !self.rows.contains(row)).collect();
        self.version += 1;
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.version += 1;
    }
}

/// The parts of the selected features that are drawn around on the map, for the selection and the places that they were
/// worked out for.
pub struct Outlined {
    pub key: (u64, u64),
    pub rings: Vec<Ring>,
    /// Of how many features. Very many are not all drawn around.
    pub features: usize,
}

/// How features are picked on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickBy {
    Click,
    Rectangle,
    Polygon,
}

/// Picking features on the map, and what has been drawn for it.
pub struct Picking {
    pub by: PickBy,
    pub drawing: Option<Measuring>,
}

impl Picking {
    pub fn new(by: PickBy) -> Self {
        let kind = match by {
            PickBy::Click => None,
            PickBy::Rectangle => Some(Kind::Rectangle),
            PickBy::Polygon => Some(Kind::Area),
        };
        Picking {
            by,
            drawing: kind.map(Measuring::new),
        }
    }
}

/// What the rows that are shown follow from.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    layer: LayerId,
    /// The version of the file of the layer as the window has it.
    file: u64,
    filter: Option<String>,
    /// The column sorted by, counted from 0, and whether from the largest down.
    sort: Option<(usize, bool)>,
    /// The column whose summary is shown.
    summarised: Option<usize>,
    /// The version of the selection, when only the selected features are shown.
    only_selected: Option<u64>,
}

/// The rows in the order shown, with what they were worked out for.
struct Rows {
    asked: Asked,
    rows: Arc<Vec<usize>>,
    summary: Option<ColumnSummary>,
}

type Worked = Result<Rows, String>;

/// The features for which an expression is true.
type Picked = Result<Vec<usize>, String>;

/// A layer, and the version of its file as the window has it.
type WidthsOf = (Option<LayerId>, u64);

pub struct Table {
    /// The layer whose features are shown.
    pub layer: Option<LayerId>,
    /// What is typed, to select by or to filter the rows by.
    pub expression: String,
    /// What the rows are filtered by.
    filter: Option<String>,
    sort: Option<(usize, bool)>,
    summarised: Option<usize>,
    pub only_selected: bool,
    shown: Option<Rows>,
    working: Option<(Asked, Progress, Job<Worked>)>,
    /// Why the expression cannot be used.
    problem: Option<String>,
    pub combine: Combine,
    pub picking: Option<Picking>,
    /// Features being selected by the expression: of which layer, and how they are combined.
    selecting: Option<(LayerId, Combine, Job<Picked>)>,
    /// The widths of the columns, for a layer as it was read.
    widths: Option<(WidthsOf, Vec<f32>)>,
}

impl Table {
    pub fn new() -> Self {
        Table {
            layer: None,
            expression: String::new(),
            filter: None,
            sort: None,
            summarised: None,
            only_selected: false,
            shown: None,
            working: None,
            problem: None,
            combine: Combine::Replace,
            picking: None,
            selecting: None,
            widths: None,
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.working.is_none() && self.selecting.is_none()
    }

    /// Whether clicks on the map pick features.
    pub fn is_picking(&self) -> bool {
        self.picking.is_some()
    }

    /// Shows the features of a layer, and starts again with what is chosen for it.
    pub fn choose(&mut self, layer: LayerId) {
        if self.layer != Some(layer) {
            self.forget_choices();
        }
        self.layer = Some(layer);
    }

    fn forget_choices(&mut self) {
        self.filter = None;
        self.sort = None;
        self.summarised = None;
        self.problem = None;
        self.picking = None;
    }

    /// The rows shown now, in their order.
    #[cfg(test)]
    pub fn rows(&self) -> Option<&[usize]> {
        self.shown.as_ref().map(|shown| &shown.rows[..])
    }

    #[cfg(test)]
    pub fn summary(&self) -> Option<&ColumnSummary> {
        self.shown.as_ref()?.summary.as_ref()
    }

    #[cfg(test)]
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        map: &Map,
        vectors: &mut HashMap<LayerId, VectorShown>,
        actions: &mut Vec<Action>,
    ) {
        let layers: Vec<(LayerId, &str)> = (map.layers().iter())
            .filter(|layer| matches!(layer.data, LayerData::Vector(_)))
            .filter(|layer| vectors.contains_key(&layer.id()))
            .map(|layer| (layer.id(), &layer.name[..]))
            .collect();
        if !layers.iter().any(|(layer, _)| Some(*layer) == self.layer) {
            self.forget_choices();
            self.layer = layers.first().map(|(layer, _)| *layer);
        }
        let Some(layer) = self.layer else {
            ui.weak("No layer of points, lines or polygons on the map.");
            return;
        };
        self.receive(vectors);
        let Some(vector) = vectors.get_mut(&layer) else {
            return;
        };
        let features = vector.features.clone();
        let asked = Asked {
            layer,
            file: vector.version.file,
            filter: self.filter.clone(),
            sort: self.sort,
            summarised: self.summarised,
            only_selected: self.only_selected.then_some(vector.selected.version()),
        };
        self.work_out(&asked, &features, &vector.selected, ui.ctx());

        let context = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Layer:");
            let chosen = (layers.iter()).find(|(id, _)| *id == layer);
            let mut picked = layer;
            egui::ComboBox::from_id_salt("table layer")
                .selected_text(chosen.map_or("", |(_, name)| *name))
                .width(160.0)
                .truncate()
                .show_ui(ui, |ui| {
                    for (id, name) in &layers {
                        ui.selectable_value(&mut picked, *id, *name);
                    }
                })
                .response
                .labelled_by(label.id);
            if picked != layer {
                self.choose(picked);
            }
            let count = features.len();
            let rows = self
                .shown
                .as_ref()
                .filter(|shown| shown.asked.layer == layer);
            let text = match rows.map(|shown| shown.rows.len()) {
                Some(shown) if shown != count => format!("{shown} of {count} shown"),
                _ if count == 1 => "1 feature".to_owned(),
                _ => format!("{count} features"),
            };
            ui.label(text);
            let selected = &mut vector.selected;
            ui.label(format!("{} selected", selected.len()));
            let any = !selected.is_empty();
            if ui
                .add_enabled(any, egui::Button::new("Zoom to them"))
                .on_hover_text("Show the selected features whole on the map")
                .clicked()
            {
                actions.push(Action::ZoomToSelected(layer));
            }
            if ui
                .add_enabled(any, egui::Button::new("Save them as"))
                .on_hover_text("Save the selected features as a new file, which becomes a layer")
                .clicked()
            {
                actions.push(Action::SaveFeatures(layer, true));
            }
            if ui
                .button("Invert")
                .on_hover_text(
                    "Select the features that are not selected, in place of those that are",
                )
                .clicked()
            {
                selected.invert(count);
            }
            if ui.add_enabled(any, egui::Button::new("Clear")).clicked() {
                selected.clear();
            }
            ui.checkbox(&mut self.only_selected, "Only the selected");
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Pick on the map:");
            for (by, text, hint) in [
                (
                    PickBy::Click,
                    "Click",
                    "Select by clicking on a feature. Ctrl adds to the selection, Shift takes out of it",
                ),
                (
                    PickBy::Rectangle,
                    "Rectangle",
                    "Select the features in a rectangle: click two opposite corners",
                ),
                (
                    PickBy::Polygon,
                    "Polygon",
                    "Select the features in an outline: click its corners, double-click or Enter to finish",
                ),
            ] {
                let is_chosen = (self.picking.as_ref()).is_some_and(|picking| picking.by == by);
                let button = ui
                    .add(egui::Button::new(text).selected(is_chosen))
                    .on_hover_text(hint);
                name(&button, &format!("Pick on the map: {text}"));
                if button.clicked() {
                    self.picking = (!is_chosen).then(|| Picking::new(by));
                }
            }
            let label = ui.label("Picked features");
            egui::ComboBox::from_id_salt("table combine")
                .selected_text(self.combine.text())
                .show_ui(ui, |ui| {
                    for how in Combine::ALL {
                        ui.selectable_value(&mut self.combine, how, how.text());
                    }
                })
                .response
                .labelled_by(label.id);
        });
        ui.horizontal_wrapped(|ui| {
            let field = egui::TextEdit::singleline(&mut self.expression)
                .hint_text("field = 'south' and $area > 1000")
                .desired_width(260.0);
            let field = ui.add(field).on_hover_text(
                "Columns by their names, texts in single quotes, and $area, $length, $perimeter, $x and $y",
            );
            name_field(&field, "Expression", &self.expression);
            let is_typed = !self.expression.trim().is_empty();
            let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let select = ui
                .add_enabled(is_typed, egui::Button::new("Select"))
                .on_hover_text("Select the features for which the expression is true");
            if is_typed && (select.clicked() || entered) {
                self.select(layer, features.clone(), &context);
            }
            let filter = ui
                .add_enabled(is_typed, egui::Button::new("Filter"))
                .on_hover_text("Show only the rows for which the expression is true");
            if filter.clicked() {
                self.filter = Some(self.expression.trim().to_owned());
                self.problem = None;
            }
            if self.filter.is_some() && ui.button("Show all").clicked() {
                self.filter = None;
                self.problem = None;
            }
            if self.working.is_some() || self.selecting.is_some() {
                ui.spinner();
            }
        });
        if let Some(problem) = &self.problem {
            warning(ui, problem);
        }
        if let Some(outlined) = &vector.outlined
            && outlined.features < vector.selected.len()
        {
            ui.weak(format!(
                "The map draws around the first {} of the selected features.",
                outlined.features
            ));
        }
        let Some(shown) = self
            .shown
            .as_ref()
            .filter(|shown| shown.asked.layer == layer)
        else {
            return;
        };
        let (rows, summary) = (shown.rows.clone(), shown.summary.clone());
        // What is left is for the rows, but for a line with the summary.
        let summary_height = match summary.is_some() {
            true => ROW + 4.0,
            false => 0.0,
        };
        let height = (ui.available_height() - summary_height).max(ROW * 3.0);
        ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
            let file = vector.version.file;
            self.show_rows(ui, (&features, file), &rows, &mut vector.selected);
        });
        if let (Some(summary), Some(column)) = (summary, self.summarised) {
            let name = features
                .info()
                .columns
                .get(column)
                .map_or("", |it| &it.name[..]);
            let text = summary_text(&shown_name(name), &summary);
            ui.add(egui::Label::new(egui::RichText::new(text).small()).truncate());
        }
    }

    /// Takes in what has been worked out.
    fn receive(&mut self, vectors: &mut HashMap<LayerId, VectorShown>) {
        if let Some((_, _, job)) = &self.working
            && let Some(result) = job.result()
        {
            self.working = None;
            match result {
                Some(Ok(rows)) => self.shown = Some(rows),
                Some(Err(problem)) => {
                    // The rows go on being shown without the filter.
                    self.problem = Some(problem);
                    self.filter = None;
                }
                None => self.problem = Some("Working out the rows stopped unexpectedly.".into()),
            }
        }
        if let Some((layer, how, job)) = &self.selecting
            && let Some(result) = job.result()
        {
            let (layer, how) = (*layer, *how);
            self.selecting = None;
            match result {
                Some(Ok(picked)) => {
                    if let Some(vector) = vectors.get_mut(&layer) {
                        vector.selected.combine(picked, how);
                    }
                    self.problem = None;
                }
                Some(Err(problem)) => self.problem = Some(problem),
                None => self.problem = Some("Selecting stopped unexpectedly.".into()),
            }
        }
    }

    /// Starts working out the rows, unless they are being worked out or shown already for what is asked now.
    fn work_out(
        &mut self,
        asked: &Asked,
        features: &Arc<Features>,
        selected: &Selected,
        context: &egui::Context,
    ) {
        let is_shown = self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.asked == *asked);
        let is_coming = (self.working.as_ref()).is_some_and(|(working, ..)| working == asked);
        if is_shown || is_coming {
            return;
        }
        if let Some((_, progress, _)) = self.working.take() {
            progress.stop();
        }
        let among: Option<Vec<usize>> =
            (asked.only_selected.is_some()).then(|| selected.rows().iter().copied().collect());
        let (features, sent, progress) = (features.clone(), asked.clone(), Progress::default());
        let watched = progress.clone();
        let job = Job::start(context, move || {
            let mut rows = match (&sent.filter, among) {
                (Some(text), among) => {
                    let expression = Expression::parse(text).map_err(|mistake| {
                        sentence(&format!("the expression is wrong {mistake}"))
                    })?;
                    let found = features.select(&expression, among.as_deref(), &mut |done| {
                        watched.report(done)
                    });
                    found.map_err(|error| sentence(&error.to_string()))?
                }
                (None, Some(among)) => among,
                (None, None) => (0..features.len()).collect(),
            };
            if let Some((column, descending)) = sent.sort {
                rows = features.sorted(column, Some(&rows), descending);
            }
            let summary = (sent.summarised).map(|column| features.summary(column, Some(&rows)));
            Ok(Rows {
                asked: sent,
                rows: Arc::new(rows),
                summary,
            })
        });
        self.working = Some((asked.clone(), progress, job));
    }

    /// Starts selecting the features for which the expression is true.
    fn select(&mut self, layer: LayerId, features: Arc<Features>, context: &egui::Context) {
        let (text, how) = (self.expression.trim().to_owned(), self.combine);
        let job = Job::start(context, move || {
            let expression = Expression::parse(&text)
                .map_err(|mistake| sentence(&format!("the expression is wrong {mistake}")))?;
            let found = features.select(&expression, None, &mut |_| {
                std::ops::ControlFlow::Continue(())
            });
            found.map_err(|error| sentence(&error.to_string()))
        });
        self.selecting = Some((layer, how, job));
    }

    /// The titles of the columns, which sort by them, and the rows in sight.
    fn show_rows(
        &mut self,
        ui: &mut Ui,
        (features, file): (&Features, u64),
        rows: &[usize],
        selected: &mut Selected,
    ) {
        let info = features.info();
        let widths = self.widths(ui, (features, file), rows);
        let whole = NUMBERS + widths.iter().sum::<f32>();
        let font = FontId::proportional(13.0);
        let text_colour = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        egui::ScrollArea::horizontal()
            .id_salt("table across")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let (titles, _) = ui.allocate_exact_size(vec2(whole, ROW + 2.0), Sense::hover());
                let painter = ui.painter();
                painter.text(
                    pos2(titles.left() + 4.0, titles.center().y),
                    Align2::LEFT_CENTER,
                    "#",
                    font.clone(),
                    weak,
                );
                let mut left = titles.left() + NUMBERS;
                for (column, (described, &width)) in info.columns.iter().zip(&widths).enumerate() {
                    let cell =
                        Rect::from_min_size(pos2(left, titles.top()), vec2(width, titles.height()));
                    left += width;
                    let response =
                        ui.interact(cell, Id::unique(("sort by", column)), Sense::click());
                    let title = shown_name(&described.name);
                    name(&response, &format!("Sort by {title}"));
                    let response = response.on_hover_text(format!(
                        "Sort by {title}, and sum it up below. A second click sorts from the end"
                    ));
                    if response.clicked() {
                        self.sort = Some(match self.sort {
                            Some((sorted, descending)) if sorted == column => (column, !descending),
                            _ => (column, false),
                        });
                        self.summarised = Some(column);
                    }
                    let painter = ui.painter().with_clip_rect(cell.shrink2(vec2(2.0, 0.0)));
                    if response.hovered() {
                        painter.rect_filled(cell, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
                    }
                    let strong = ui.visuals().strong_text_color();
                    let written = painter.text(
                        pos2(cell.left() + 4.0, cell.center().y),
                        Align2::LEFT_CENTER,
                        title,
                        FontId::proportional(13.0),
                        strong,
                    );
                    // A triangle after the title of the column sorted by, its point up from the smallest, down from the largest.
                    if let Some((sorted, descending)) = self.sort
                        && sorted == column
                    {
                        let (x, y) = (written.right() + 8.0, cell.center().y);
                        let (tip, base) = match descending {
                            false => (y - 3.0, y + 3.0),
                            true => (y + 3.0, y - 3.0),
                        };
                        let corners = vec![pos2(x - 4.0, base), pos2(x + 4.0, base), pos2(x, tip)];
                        painter.add(egui::Shape::convex_polygon(
                            corners,
                            strong,
                            egui::Stroke::NONE,
                        ));
                    }
                }
                ui.separator();
                let stripe = ui.visuals().faint_bg_color;
                let chosen = ui.visuals().selection.bg_fill;
                let chosen_text = ui.visuals().selection.stroke.color;
                egui::ScrollArea::vertical()
                    .id_salt("table down")
                    .auto_shrink([false, false])
                    .show_rows(ui, ROW, rows.len(), |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for index in range {
                            let row = rows[index];
                            let (place, response) =
                                ui.allocate_exact_size(vec2(whole, ROW), Sense::click());
                            name(&response, &format!("Feature {}", row + 1));
                            if response.clicked() {
                                match click_modifiers(ui).command {
                                    true => selected.toggle(row),
                                    false => selected.combine([row], Combine::Replace),
                                }
                            }
                            let is_selected = selected.rows().contains(&row);
                            let painter = ui.painter();
                            if is_selected {
                                painter.rect_filled(place, 0.0, chosen);
                            } else if index % 2 == 1 {
                                painter.rect_filled(place, 0.0, stripe);
                            }
                            let colour = if is_selected {
                                chosen_text
                            } else {
                                text_colour
                            };
                            painter.text(
                                pos2(place.left() + 4.0, place.center().y),
                                Align2::LEFT_CENTER,
                                (row + 1).to_string(),
                                font.clone(),
                                weak,
                            );
                            let mut left = place.left() + NUMBERS;
                            for (column, &width) in widths.iter().enumerate() {
                                let cell =
                                    Rect::from_min_size(pos2(left, place.top()), vec2(width, ROW));
                                left += width;
                                let Some((text, is_number)) = entry_text(features, row, column)
                                else {
                                    continue;
                                };
                                let painter = painter.with_clip_rect(cell.shrink2(vec2(4.0, 0.0)));
                                let (at, align) = match is_number {
                                    true => (
                                        pos2(cell.right() - 6.0, cell.center().y),
                                        Align2::RIGHT_CENTER,
                                    ),
                                    false => (
                                        pos2(cell.left() + 4.0, cell.center().y),
                                        Align2::LEFT_CENTER,
                                    ),
                                };
                                painter.text(at, align, text, font.clone(), colour);
                            }
                        }
                    });
            });
    }

    /// The widths of the columns, from their titles and the first rows, measured once for each layer as it was read.
    fn widths(&mut self, ui: &Ui, (features, file): (&Features, u64), rows: &[usize]) -> Vec<f32> {
        let key = (self.layer, file);
        if let Some((known, widths)) = &self.widths
            && *known == key
        {
            return widths.clone();
        }
        let font = FontId::proportional(13.0);
        let measure = |text: String| {
            let galley = ui
                .painter()
                .layout_no_wrap(text, font.clone(), Color32::WHITE);
            galley.size().x + 14.0
        };
        let columns = &features.info().columns;
        let widths: Vec<f32> = (0..columns.len())
            .map(|column| {
                // With room for the mark of the column sorted by.
                let title = measure(shown_name(&columns[column].name)) + 14.0;
                let entries = (rows.iter().take(MEASURED_ROWS))
                    .filter_map(|&row| entry_text(features, row, column))
                    .map(|(text, _)| measure(text));
                entries.fold(title, f32::max).clamp(NARROWEST, WIDEST)
            })
            .collect();
        self.widths = Some((key, widths.clone()));
        widths
    }
}

/// The keys held for a click: those of the button when it was let go in this frame, as a quick click with a key gives them.
pub fn click_modifiers(ui: &Ui) -> egui::Modifiers {
    ui.input(|input| {
        let released = input.events.iter().rev().find_map(|event| match event {
            egui::Event::PointerButton {
                pressed: false,
                modifiers,
                ..
            } => Some(*modifiers),
            _ => None,
        });
        released.unwrap_or(input.modifiers)
    })
}

/// What a feature has in a column, as the table shows it, and whether it is a number.
fn entry_text(features: &Features, row: usize, column: usize) -> Option<(String, bool)> {
    features.entry(row, column).map(|entry| match entry {
        Entry::Text(text) => (shown(text), false),
        Entry::Whole(number) => (number.to_string(), true),
        Entry::Number(number) => (number_text(number), true),
    })
}

/// The name of a column, on one line and not too long.
fn shown_name(name: &str) -> String {
    shown(name)
}

/// A message that begins as a sentence does.
pub fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What a column holds among the rows shown, in a line.
fn summary_text(name: &str, summary: &ColumnSummary) -> String {
    let mut text = format!(
        "{name}: {} filled, {} empty, {} different",
        summary.filled, summary.empty, summary.different
    );
    if let Some(numbers) = &summary.numbers {
        text.push_str(&format!(
            "; lowest {}, highest {}, mean {}, median {}, sum {}",
            number_text(numbers.lowest),
            number_text(numbers.highest),
            number_text(numbers.mean),
            number_text(numbers.median),
            number_text(numbers.sum),
        ));
    } else if !summary.most_common.is_empty() {
        let common: Vec<String> = (summary.most_common.iter().take(COMMON_SHOWN))
            .map(|(entry, count)| format!("{entry} ({count})"))
            .collect();
        text.push_str(&format!("; most common: {}", common.join(", ")));
    }
    text
}

#[cfg(test)]
mod tests {
    use geotiffy_core::NumberSummary;

    use super::*;

    #[test]
    fn a_selection_takes_what_is_picked_in_the_way_asked() {
        let mut selected = Selected::default();
        selected.combine([3, 1], Combine::Replace);
        selected.combine([5, 1], Combine::Add);
        assert_eq!(Vec::from_iter(selected.rows().iter().copied()), [1, 3, 5]);
        selected.combine([3, 9], Combine::Remove);
        assert_eq!(Vec::from_iter(selected.rows().iter().copied()), [1, 5]);
        selected.toggle(5);
        selected.toggle(2);
        assert_eq!(Vec::from_iter(selected.rows().iter().copied()), [1, 2]);
        let before = selected.version();
        selected.invert(4);
        assert_eq!(Vec::from_iter(selected.rows().iter().copied()), [0, 3]);
        assert!(selected.version() > before);
        selected.clear();
        assert!(selected.is_empty());
    }

    #[test]
    fn a_summary_says_what_a_column_holds_in_a_line() {
        let summary = ColumnSummary {
            filled: 4,
            empty: 1,
            different: 3,
            numbers: None,
            most_common: vec![
                ("south".into(), 2),
                ("north".into(), 1),
                ("east".into(), 1),
                ("west".into(), 1),
            ],
        };
        assert_eq!(
            summary_text("field", &summary),
            "field: 4 filled, 1 empty, 3 different; most common: south (2), north (1), east (1)"
        );
        let numbers = ColumnSummary {
            numbers: Some(NumberSummary {
                lowest: 1.0,
                highest: 9.0,
                sum: 18.0,
                mean: 4.5,
                median: 4.0,
            }),
            ..summary
        };
        assert_eq!(
            summary_text("size", &numbers),
            "size: 4 filled, 1 empty, 3 different; lowest 1, highest 9, mean 4.5, median 4, sum 18"
        );
        assert_eq!(
            sentence("the expression is wrong"),
            "The expression is wrong"
        );
    }
}
