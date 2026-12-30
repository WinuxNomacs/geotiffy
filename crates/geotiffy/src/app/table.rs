//! The panel "Table": the features of a vector layer as rows, sorted by a column and filtered by an expression, and which of
//! them are selected. Only the rows in sight are drawn, so a layer of a million features scrolls as one of ten does.

use crate::app::keyboard::Following;
use std::collections::{BTreeSet, HashMap};
use std::ops::ControlFlow;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Id, Rect, Sense, Ui, pos2, vec2};
use geotiffy_core::{
    ColumnSummary, Entry, Expression, Features, Holds, LayerData, LayerId, Map, Relation,
    VectorEdit,
};

use super::canvas::command_key;
use super::feature_editing::{FeatureEdits, FeatureStep, show_steps};
use super::identify::{Ring, shown};
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::measuring::{Kind, Measuring};
use super::panels::{name, name_field};
use super::shaping::{assuming, system_of};
use super::status::number_text;
use super::vectors::VectorShown;

/// The height of a row, and of the titles of the columns.
const ROW: f32 = 18.0;

/// So many rows are seen at least. When there is no room for them, the panel scrolls.
const LEAST_ROWS: f32 = 4.0;

/// Of the button beside the title of a column while the features are edited.
const MORE_WIDTH: f32 = 20.0;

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
    /// The one selected first, which keeps its values when they are merged.
    first: Option<usize>,
    /// Raised at each change, so that what follows from them is worked out again.
    version: u64,
}

impl Selected {
    pub fn rows(&self) -> &BTreeSet<usize> {
        &self.rows
    }

    /// The one selected first while it stays selected, or else the first in the file.
    pub fn first(&self) -> Option<usize> {
        (self.first.filter(|row| self.rows.contains(row))).or_else(|| self.rows.first().copied())
    }

    /// The selected ones, the one selected first first, and the others in their order.
    pub fn in_order(&self) -> Vec<usize> {
        let first = self.first();
        first
            .into_iter()
            .chain(self.rows.iter().copied().filter(|&row| Some(row) != first))
            .collect()
    }

    /// Selects these in place of the others, after an edit, and forgets those that a layer of `count` no longer has.
    pub fn set(&mut self, rows: impl IntoIterator<Item = usize>, count: usize) {
        let rows: Vec<usize> = rows.into_iter().filter(|&row| row < count).collect();
        self.first = rows.first().copied();
        self.rows = rows.into_iter().collect();
        self.version += 1;
    }

    /// After an edit that changed the features: those past the end go.
    pub fn keep_within(&mut self, count: usize) {
        self.rows.retain(|&row| row < count);
        self.version += 1;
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
        let mut picked = picked.into_iter().peekable();
        let is_new_first = how == Combine::Replace || self.first().is_none();
        if let (true, Some(&first)) = (is_new_first, picked.peek()) {
            self.first = Some(first);
        }
        match how {
            Combine::Replace => self.rows = picked.collect(),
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
            if self.rows.is_empty() {
                self.first = Some(row);
            }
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
    /// What the rows are numbers of. An edit takes others in its place at once, and rows for those come later.
    features: Arc<Features>,
    rows: Arc<Vec<usize>>,
    summary: Option<ColumnSummary>,
}

type Worked = Result<Rows, String>;

/// The features for which an expression is true.
type Picked = Result<Vec<usize>, String>;

/// How a test of selecting by location reads in the panel, after "those that".
fn test_text(test: Relation) -> &'static str {
    match test {
        Relation::Intersects => "intersect",
        Relation::Touches => "touch",
        Relation::Within => "are within",
        Relation::Contains => "contain",
        Relation::Crosses => "cross",
        Relation::Overlaps => "overlap",
        Relation::Equals => "equal",
        Relation::Apart => "are apart from",
    }
}

/// Selecting features by how they lie against those of another layer.
struct Locating {
    test: Relation,
    /// The other layer, once one is chosen. Until then it follows the map.
    by: Option<LayerId>,
    /// Only its selected features.
    only_selected: bool,
    /// Asked by the button, and started before the panel is shown next, when the layers can be read together.
    is_asked: bool,
}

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
    working: Option<(Asked, Arc<Features>, Progress, Job<Worked>)>,
    /// Why the expression cannot be used.
    problem: Option<String>,
    pub combine: Combine,
    /// Whether what selects features is shown, once the user has said so.
    shows_selecting: Option<bool>,
    pub picking: Option<Picking>,
    /// Features being selected by the expression or by location: of which layer, and how they are combined.
    /// With the features they are looked for among.
    selecting: Option<(LayerId, Arc<Features>, Combine, Job<Picked>)>,
    locating: Locating,
    /// The widths of the columns, for a layer as it was read.
    widths: Option<(Arc<Features>, Vec<f32>)>,
    /// The names of the columns, of the layer that sorting and the summary are for.
    columns: Option<(LayerId, Vec<String>)>,
    typing: Typing,
}

/// What is typed for the edits of the features.
struct Typing {
    /// The feature and the column of the cell being changed, and its text.
    cell: Option<(usize, usize, String)>,
    /// The new name of a column, in the menu of its title.
    renaming: String,
    new_column: String,
    holds: Holds,
    /// The column that "Calculate" puts values in, and the expression.
    column: String,
    formula: String,
    only_selected: bool,
}

impl Typing {
    fn new() -> Self {
        Typing {
            cell: None,
            renaming: String::new(),
            new_column: String::new(),
            holds: Holds::Text,
            column: String::new(),
            formula: String::new(),
            only_selected: false,
        }
    }
}

/// What a column holds, as the panel names it.
fn kind_name(holds: Holds) -> &'static str {
    match holds {
        Holds::Text => "texts",
        Holds::Whole => "whole numbers",
        Holds::Number => "numbers",
    }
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
            shows_selecting: None,
            selecting: None,
            locating: Locating {
                test: Relation::Intersects,
                by: None,
                only_selected: false,
                is_asked: false,
            },
            widths: None,
            columns: None,
            typing: Typing::new(),
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.working.is_none() && self.selecting.is_none() && !self.locating.is_asked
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
        self.typing = Typing::new();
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
        let height = ui.available_height();
        // In a low or narrow window what is above the rows leaves no room for them.
        let whole = egui::ScrollArea::vertical().id_salt("table whole");
        whole.auto_shrink([false, false]).show_following(ui, |ui| {
            self.show_whole(ui, height, map, vectors, actions);
        });
    }

    fn show_whole(
        &mut self,
        ui: &mut Ui,
        room: f32,
        map: &Map,
        vectors: &mut HashMap<LayerId, VectorShown>,
        actions: &mut Vec<Action>,
    ) {
        let top = ui.cursor().top();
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
            // What was shown or worked out is of a layer that is gone.
            (self.working, self.selecting, self.shown, self.widths) = (None, None, None, None);
            ui.weak("No layer of points, lines or polygons on the map.");
            return;
        };
        self.receive(vectors);
        let by = match self.locating.by {
            Some(by) if layers.iter().any(|(id, _)| *id == by) => by,
            // Another layer, which is what is meant most often: the lowest, which stays as new layers come on top.
            _ => (layers.iter().rev().find(|(id, _)| *id != layer)).map_or(layer, |(id, _)| *id),
        };
        if std::mem::take(&mut self.locating.is_asked) {
            self.select_by_location((layer, by), map, vectors, ui.ctx());
        }
        let by_selected = vectors.get(&by).map_or(0, |shown| shown.selected.len());
        let Some(vector) = vectors.get_mut(&layer) else {
            return;
        };
        let features = vector.features.clone();
        // Sorting and the summary name a column by its place, which an edit may give another. The edited features come
        // before the version of the layer changes, so the widths are measured again too.
        let names: Vec<String> = (features.info().columns.iter())
            .map(|column| column.name.clone())
            .collect();
        if self
            .columns
            .as_ref()
            .is_some_and(|(known, before)| *known == layer && *before != names)
        {
            (self.sort, self.summarised, self.widths) = (None, None, None);
        }
        self.columns = Some((layer, names));
        let asked = Asked {
            layer,
            file: vector.version.file,
            filter: self.filter.clone(),
            sort: self.sort,
            summarised: self.summarised,
            only_selected: self.only_selected.then_some(vector.selected.version()),
        };
        self.work_out(&asked, &features, &vector.selected, ui.ctx());

        // The rows come first where there is little room, as below what edits them.
        let has_room = vector.edits.is_none() && ui.available_width() > 640.0;
        let shows_selecting = self.shows_selecting.unwrap_or(has_room);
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
            if vector.edits.is_none()
                && ui
                    .button("Edit")
                    .on_hover_text("Change the values and the columns of the features")
                    .clicked()
            {
                actions.push(Action::StartEditingFeatures(layer));
            }
            let button = egui::Button::new("Select features").selected(shows_selecting);
            let hint = "Select on the map, by an expression, or by where features lie";
            if ui.add(button).on_hover_text(hint).clicked() {
                self.shows_selecting = Some(!shows_selecting);
            }
        });
        if let Some(edits) = &vector.edits {
            self.show_editing(ui, layer, &features, (edits, &vector.selected), actions);
        }
        if shows_selecting {
            let click = format!(
                "Select by clicking on a feature. {} adds to the selection, Shift takes out of it",
                command_key(ui.ctx())
            );
            ui.horizontal_wrapped(|ui| {
                ui.label("Pick on the map:");
                for (by, text, hint) in [
                    (
                        PickBy::Click,
                        "Click",
                        click.as_str(),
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
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Those that");
                let locating = &mut self.locating;
                egui::ComboBox::from_id_salt("table location test")
                    .selected_text(test_text(locating.test))
                    .show_ui(ui, |ui| {
                        for test in Relation::ALL {
                            ui.selectable_value(&mut locating.test, test, test_text(test));
                        }
                    })
                    .response
                    .labelled_by(label.id);
                let by_name = (layers.iter()).find(|(id, _)| *id == by);
                let mut picked = by;
                let list = egui::ComboBox::from_id_salt("table location layer")
                    .selected_text(by_name.map_or("", |(_, name)| *name))
                    .width(140.0)
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (id, name) in &layers {
                            ui.selectable_value(&mut picked, *id, *name);
                        }
                    })
                    .response;
                name(&list, "The other layer");
                if picked != by {
                    locating.by = Some(picked);
                }
                let text = match by_selected {
                    1 => "its selected one".to_owned(),
                    0 => "its selected ones".to_owned(),
                    count => format!("its {count} selected"),
                };
                let only_selected = &mut locating.only_selected;
                ui.add_enabled(by_selected > 0, egui::Checkbox::new(only_selected, text))
                    .on_hover_text("Only the features selected in the other layer");
                let select = ui.button("Select").on_hover_text(
                    "Select the features that lie so against those of the other layer",
                );
                name(&select, "Select by location");
                if select.clicked() {
                    locating.is_asked = true;
                    ui.ctx().request_repaint();
                }
            });
        }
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
        // After an edit, the rows stay as they were until those of the features as they are now have been worked out.
        let of_rows = shown.features.clone();
        let is_current = Arc::ptr_eq(&of_rows, &features);
        // What is left is for the rows, but for a line with the summary.
        let summary_height = match summary.is_some() {
            true => ROW + 4.0,
            false => 0.0,
        };
        let left = room - (ui.cursor().top() - top) - summary_height;
        let height = left.max(ROW * LEAST_ROWS);
        let editing =
            (vector.edits.as_ref()).map(|edits| (layer, edits.is_working() || !is_current));
        ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
            let selected = is_current.then_some(&mut vector.selected);
            self.show_rows(ui, &of_rows, &rows, selected, (editing, actions));
        });
        if let (Some(summary), Some(column)) = (summary, self.summarised) {
            let name = of_rows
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
        if let Some((.., job)) = &self.working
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
        if let Some((layer, among, how, job)) = &self.selecting
            && let Some(result) = job.result()
        {
            let (layer, among, how) = (*layer, among.clone(), *how);
            self.selecting = None;
            match result {
                Some(Ok(picked)) => {
                    self.problem = None;
                    if let Some(vector) = vectors.get_mut(&layer) {
                        // Their numbers may be those of others now.
                        match Arc::ptr_eq(&vector.features, &among) {
                            true => vector.selected.combine(picked, how),
                            false => {
                                self.problem = Some(
                                    "The features changed meanwhile, so none were selected. Select again."
                                        .into(),
                                )
                            }
                        }
                    }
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
            .is_some_and(|shown| shown.asked == *asked && Arc::ptr_eq(&shown.features, features));
        let is_coming = (self.working.as_ref())
            .is_some_and(|(working, of, ..)| working == asked && Arc::ptr_eq(of, features));
        if is_shown || is_coming {
            return;
        }
        if let Some((_, _, progress, _)) = self.working.take() {
            progress.stop();
        }
        let among: Option<Vec<usize>> =
            (asked.only_selected.is_some()).then(|| selected.rows().iter().copied().collect());
        let (features, sent, progress) = (features.clone(), asked.clone(), Progress::default());
        let watched = progress.clone();
        let among_these = features.clone();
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
                features,
                rows: Arc::new(rows),
                summary,
            })
        });
        self.working = Some((asked.clone(), among_these, progress, job));
    }

    /// Starts selecting the features for which the expression is true.
    pub fn select(&mut self, layer: LayerId, features: Arc<Features>, context: &egui::Context) {
        let (text, how) = (self.expression.trim().to_owned(), self.combine);
        let among_these = features.clone();
        let job = Job::start(context, move || {
            let expression = Expression::parse(&text)
                .map_err(|mistake| sentence(&format!("the expression is wrong {mistake}")))?;
            let found = features.select(&expression, None, &mut |_| {
                std::ops::ControlFlow::Continue(())
            });
            found.map_err(|error| sentence(&error.to_string()))
        });
        self.selecting = Some((layer, among_these, how, job));
    }

    /// Starts selecting the features that pass the test against those of the other layer.
    fn select_by_location(
        &mut self,
        (layer, by): (LayerId, LayerId),
        map: &Map,
        vectors: &HashMap<LayerId, VectorShown>,
        context: &egui::Context,
    ) {
        let (Some(shown), Some(other)) = (vectors.get(&layer), vectors.get(&by)) else {
            return;
        };
        let (features, crs) = (shown.features.clone(), system_of(map, layer));
        let (others, other_crs) = (other.features.clone(), system_of(map, by));
        let among = (self.locating.only_selected && !other.selected.is_empty())
            .then(|| other.selected.rows().iter().copied().collect::<Vec<_>>());
        let (test, how) = (self.locating.test, self.combine);
        let among_these = features.clone();
        let job = Job::start(context, move || {
            // In the system the map takes them in, as the shape tools do.
            let (features, others) = (assuming(features, crs), assuming(others, other_crs));
            let found = features.related(&[test], &others, None, among.as_deref(), &mut |_| {
                ControlFlow::Continue(())
            });
            found.map_err(|error| sentence(&error.to_string()))
        });
        self.selecting = Some((layer, among_these, how, job));
    }

    /// The titles of the columns, which sort by them, and the rows in sight.
    fn show_rows(
        &mut self,
        ui: &mut Ui,
        features: &Arc<Features>,
        rows: &[usize],
        mut selected: Option<&mut Selected>,
        (editing, actions): (Option<(LayerId, bool)>, &mut Vec<Action>),
    ) {
        let info = features.info();
        let widths = self.widths(ui, features, rows);
        let whole = NUMBERS + widths.iter().sum::<f32>();
        let font = FontId::proportional(13.0);
        let text_colour = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        egui::ScrollArea::horizontal()
            .id_salt("table across")
            .auto_shrink([false, false])
            .show_following(ui, |ui| {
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
                    let mut room = cell.shrink2(vec2(2.0, 0.0));
                    if let Some((layer, is_working)) = editing {
                        // The same menu at a right click on the title, and behind a button that keys reach.
                        let place = room.with_min_x(room.right() - MORE_WIDTH);
                        room.max.x = place.left();
                        // A child of its own takes no room from the rows below.
                        let place = place.shrink2(vec2(0.0, 2.0));
                        let mut beside = ui.new_child(
                            egui::UiBuilder::new()
                                .id_salt(("more", column))
                                .max_rect(place),
                        );
                        beside.spacing_mut().button_padding.x = 2.0;
                        let more = beside.put(place, egui::Button::new("...").small());
                        name(&more, &format!("Change the column {title}"));
                        if response.secondary_clicked() || more.clicked() {
                            self.typing.renaming = described.name.clone();
                        }
                        let typing = &mut self.typing;
                        let mut show = |ui: &mut Ui| {
                            let step = column_menu(ui, column, &mut typing.renaming, is_working);
                            if let Some(step) = step {
                                actions.push(Action::EditFeatures(layer, step));
                                ui.close();
                            }
                        };
                        response.context_menu(&mut show);
                        egui::Popup::menu(&more)
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                            .show(&mut show);
                    }
                    let painter = ui.painter().with_clip_rect(room);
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
                    .show_rows_following(ui, ROW, rows.len(), |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for index in range {
                            let row = rows[index];
                            let (place, response) =
                                ui.allocate_exact_size(vec2(whole, ROW), Sense::click());
                            name(&response, &format!("Feature {}", row + 1));
                            if let Some((_, false)) = editing
                                && response.double_clicked()
                                && let Some(pointer) = response.interact_pointer_pos()
                                && let Some(column) =
                                    column_at(&widths, pointer.x - place.left() - NUMBERS)
                            {
                                let text = typed_text(features, row, column);
                                self.typing.cell = Some((row, column, text));
                            }
                            if response.clicked()
                                && let Some(selected) = &mut selected
                            {
                                match click_modifiers(ui).command {
                                    true => selected.toggle(row),
                                    false => selected.combine([row], Combine::Replace),
                                }
                            }
                            let is_selected =
                                (selected.as_ref()).is_some_and(|it| it.rows().contains(&row));
                            // A field may be put in a cell meanwhile.
                            let painter = ui.painter().clone();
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
                                if let Some((layer, _)) = editing
                                    && let Some((typed_row, typed_column, text)) =
                                        &mut self.typing.cell
                                    && (*typed_row, *typed_column) == (row, column)
                                {
                                    match type_in_cell(ui, cell, text) {
                                        Some(true) => {
                                            let value = std::mem::take(text);
                                            let set = VectorEdit::Set {
                                                feature: row,
                                                column,
                                                value,
                                            };
                                            let step = FeatureStep::Edit(set);
                                            actions.push(Action::EditFeatures(layer, step));
                                            self.typing.cell = None;
                                        }
                                        Some(false) => self.typing.cell = None,
                                        None => {}
                                    }
                                    continue;
                                }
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
    fn widths(&mut self, ui: &Ui, features: &Arc<Features>, rows: &[usize]) -> Vec<f32> {
        if let Some((known, widths)) = &self.widths
            && Arc::ptr_eq(known, features)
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
                // With room for the mark of the column sorted by, and for the button of its menu.
                let title = measure(shown_name(&columns[column].name)) + 14.0 + MORE_WIDTH;
                let entries = (rows.iter().take(MEASURED_ROWS))
                    .filter_map(|&row| entry_text(features, row, column))
                    .map(|(text, _)| measure(text));
                entries.fold(title, f32::max).clamp(NARROWEST, WIDEST)
            })
            .collect();
        self.widths = Some((features.clone(), widths.clone()));
        widths
    }

    /// What edits the features: undo, redo and save, a new column, and values worked out by an expression.
    fn show_editing(
        &mut self,
        ui: &mut Ui,
        layer: LayerId,
        features: &Features,
        (edits, selected): (&FeatureEdits, &Selected),
        actions: &mut Vec<Action>,
    ) {
        let step = |step| Action::EditFeatures(layer, step);
        let is_working = edits.is_working();
        show_steps(ui, layer, edits, actions);
        ui.horizontal_wrapped(|ui| {
            let typing = &mut self.typing;
            let field = egui::TextEdit::singleline(&mut typing.new_column)
                .hint_text("name")
                .desired_width(120.0);
            let field = ui.add(field);
            name_field(&field, "Name of the new column", &typing.new_column);
            let label = ui.label("of");
            egui::ComboBox::from_id_salt("table new column")
                .selected_text(kind_name(typing.holds))
                .show_ui(ui, |ui| {
                    for holds in [Holds::Text, Holds::Whole, Holds::Number] {
                        ui.selectable_value(&mut typing.holds, holds, kind_name(holds));
                    }
                })
                .response
                .labelled_by(label.id);
            let name = typing.new_column.trim().to_owned();
            let add = ui
                .add_enabled(
                    !name.is_empty() && !is_working,
                    egui::Button::new("Add column"),
                )
                .on_hover_text("Add an empty column");
            if add.clicked() {
                let holds = typing.holds;
                actions.push(step(FeatureStep::Edit(VectorEdit::AddColumn {
                    name,
                    holds,
                })));
                typing.new_column.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            let typing = &mut self.typing;
            let column = egui::TextEdit::singleline(&mut typing.column)
                .hint_text("column")
                .desired_width(90.0);
            let column = ui.add(column).on_hover_text(
                "The column that gets the values. A new one is added, of the kind that the expression gives",
            );
            name_field(&column, "Column to calculate", &typing.column);
            ui.label("=");
            let formula = egui::TextEdit::singleline(&mut typing.formula)
                .hint_text("height * 0.3048")
                .desired_width(200.0);
            let formula = ui.add(formula).on_hover_text(
                "An expression over the columns, as the one that selects takes them",
            );
            name_field(&formula, "Expression to calculate", &typing.formula);
            let can_choose = !selected.is_empty();
            ui.add_enabled(
                can_choose,
                egui::Checkbox::new(&mut typing.only_selected, "For the selected only"),
            );
            let only_selected = typing.only_selected && can_choose;
            let (name, text) = (typing.column.trim(), typing.formula.trim());
            let is_typed = !name.is_empty() && !text.is_empty();
            let calculate = ui
                .add_enabled(is_typed && !is_working, egui::Button::new("Calculate"))
                .on_hover_text(match only_selected {
                    true => "Put what the expression gives in the column, for the selected features",
                    false => "Put what the expression gives in the column, for every feature",
                });
            if calculate.clicked() {
                let among = only_selected.then(|| selected.rows().iter().copied().collect());
                let edit = VectorEdit::Calculate {
                    column: name.to_owned(),
                    expression: text.to_owned(),
                    among,
                };
                actions.push(step(FeatureStep::Edit(edit)));
            }
        });
        match &edits.said {
            Some(Ok(said)) => note(ui, said),
            Some(Err(problem)) => warning(ui, problem),
            None if features.is_empty() => {}
            None => {
                ui.weak("Double-click a cell to change it, or press \"...\" beside the name of a column.");
            }
        }
    }
}

/// The menu of the title of a column while its features are edited: another name, or none of it.
fn column_menu(
    ui: &mut Ui,
    column: usize,
    renaming: &mut String,
    is_working: bool,
) -> Option<FeatureStep> {
    let mut step = None;
    ui.add_enabled_ui(!is_working, |ui| {
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(renaming).desired_width(140.0);
            let field = ui.add(field);
            name_field(&field, "New name of the column", renaming);
            let entered =
                field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let name = renaming.trim().to_owned();
            let rename = ui.add_enabled(!name.is_empty(), egui::Button::new("Rename"));
            if !name.is_empty() && (rename.clicked() || entered) {
                step = Some(FeatureStep::Edit(VectorEdit::RenameColumn { column, name }));
            }
        });
        if ui
            .button("Remove")
            .on_hover_text("Take the column away")
            .clicked()
        {
            step = Some(FeatureStep::Edit(VectorEdit::RemoveColumn { column }));
        }
    });
    step
}

/// The column at so many points from the left of the first one.
fn column_at(widths: &[f32], x: f32) -> Option<usize> {
    let mut left = 0.0;
    for (column, width) in widths.iter().enumerate() {
        if (left..left + width).contains(&x) {
            return Some(column);
        }
        left += width;
    }
    None
}

/// A field over a cell to type its new value in. `Some(true)` once it is entered, `Some(false)` when it is given up.
fn type_in_cell(ui: &mut Ui, cell: Rect, text: &mut String) -> Option<bool> {
    let field = egui::TextEdit::singleline(text).margin(vec2(2.0, 0.0));
    let field = ui.put(cell, field);
    name_field(&field, "Value of the cell", text);
    if !field.has_focus() && !field.lost_focus() {
        field.request_focus();
    }
    let keys = |key| ui.input(|input| input.key_pressed(key));
    if keys(egui::Key::Escape) {
        return Some(false);
    }
    if field.lost_focus() {
        return Some(keys(egui::Key::Enter));
    }
    None
}

/// What a feature has in a column, as it is typed to change it.
pub fn typed_text(features: &Features, row: usize, column: usize) -> String {
    match features.entry(row, column) {
        Some(Entry::Text(text)) => text.to_owned(),
        Some(Entry::Whole(number)) => number.to_string(),
        Some(Entry::Number(number)) => number.to_string(),
        None => String::new(),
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
