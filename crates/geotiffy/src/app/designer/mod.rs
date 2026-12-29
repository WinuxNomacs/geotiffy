//! The page "Layouts": pages to print, made in the place of the map. A list of layouts and of the items of the one chosen on
//! the left, the page in the middle, where items are added, moved and sized, and the settings of the item chosen on the right.
//! The engine prints each item, as `geotiffy print` would, and the page shows what it printed.

mod atlas;
mod history;
mod page;
mod previews;
mod settings;
mod snapping;

use crate::app::keyboard::Following;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Id, Key, Modifiers, Rect, RichText, Ui, UiBuilder, vec2};
use geotiffy_core::{
    ItemContent, LayerId, LegendItem, MOST_ITEMS, MOST_LAYOUTS, MapItem, MapPlace, NorthArrowItem,
    Page, PageItem, Paper, PictureItem, PrintLayout, ScaleBarItem, TextItem, Units,
};

use super::jobs::Job;
use super::panels::name;
use super::{App, Chosen};
use history::History;
use previews::Previews;
pub use previews::Printer;

/// Of the columns on either side of the page, in points of the window.
const LIST_WIDTH: f32 = 190.0;
const SETTINGS_WIDTH: f32 = 260.0;

/// With some room for the page between its lists and settings.
pub(super) const LEAST_WIDTH: f32 = LIST_WIDTH + SETTINGS_WIDTH + 300.0;

/// What "Add:" adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Map,
    Legend,
    ScaleBar,
    NorthArrow,
    Text,
    Picture,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Map,
        Kind::Legend,
        Kind::ScaleBar,
        Kind::NorthArrow,
        Kind::Text,
        Kind::Picture,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Map => "Map",
            Kind::Legend => "Legend",
            Kind::ScaleBar => "Scale bar",
            Kind::NorthArrow => "North arrow",
            Kind::Text => "Text",
            Kind::Picture => "Picture",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Kind::Map => "A part of the map: a view, a bookmark or a place of its own",
            Kind::Legend => "What the colours of the layers of a map stand for",
            Kind::ScaleBar => "A bar of a round length on the ground, for a map",
            Kind::NorthArrow => "An arrow that points north, on a map",
            Kind::Text => "Lines of text, with fields such as {date} and {scale}",
            Kind::Picture => "A PNG or JPEG file, such as a logo",
        }
    }

    /// The size an item is given by a click, in millimetres.
    fn size(self) -> (f64, f64) {
        match self {
            Kind::Map => (120.0, 90.0),
            Kind::Legend => (50.0, 60.0),
            Kind::ScaleBar => (60.0, 12.0),
            Kind::NorthArrow => (15.0, 15.0),
            Kind::Text => (80.0, 12.0),
            Kind::Picture => (30.0, 30.0),
        }
    }

    /// Whether it belongs to a map item.
    fn needs_map(self) -> bool {
        matches!(self, Kind::Legend | Kind::ScaleBar | Kind::NorthArrow)
    }
}

/// An item being added: what it is, and the file of a picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Adding {
    pub kind: Kind,
    pub file: Option<PathBuf>,
}

#[derive(Default)]
pub struct Designer {
    pub is_open: bool,
    /// The layout shown, by its place in the list.
    pub chosen: usize,
    /// The item chosen on it.
    pub item: Option<usize>,
    pub adding: Option<Adding>,
    /// "Move the map": a drag in a map item moves what it shows.
    pub moving_map: bool,
    pub(in crate::app) page: page::PageView,
    histories: Vec<History>,
    /// Whether this frame undid or redid a step, which is no change of its own.
    has_undone: bool,
    pub(in crate::app) previews: Previews,
    /// A layout being renamed, with the name as typed.
    renaming: Option<(usize, String)>,
    /// A layout the user is asked about deleting.
    deleting: Option<usize>,
    /// The dialog "Export", with what is chosen in it.
    exporting: Option<ExportChoice>,
    /// A picture file being chosen, for a new item or for the item at this place.
    picking: Option<(Option<usize>, Job<Chosen>)>,
    settings: settings::SettingsState,
    /// The pages of the atlas of the layout shown, and the page shown.
    pub(in crate::app) atlas: atlas::AtlasState,
    /// How far an export of many pages is, which can be stopped.
    exported: Option<super::jobs::Progress>,
}

/// What the dialog "Export" chooses.
#[derive(Clone, Copy)]
struct ExportChoice {
    dots: u32,
    /// Whether the pictures of maps in a PDF are JPEG, and of what quality.
    jpeg: bool,
    quality: u8,
    /// Which pages of an atlas, and into which files.
    pages: ExportPages,
    /// Whether files of each page may replace files of their names, which the file dialog did not ask about.
    replace: bool,
}

/// The pages of an atlas that the dialog "Export" prints.
#[derive(Clone, Copy, PartialEq)]
enum ExportPages {
    /// In one PDF.
    All,
    /// Each in a file of its own, named by the fields in the name of the file.
    Each,
    /// The page shown.
    This,
}

impl Designer {
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.previews.is_idle() && self.picking.is_none() && self.atlas.is_idle()
    }

    /// Another layer has taken the place of one: in the steps that can be undone, as in the layouts themselves.
    pub fn replace_layer(&mut self, replace: impl Fn(LayerId) -> Option<LayerId> + Copy) {
        for history in &mut self.histories {
            history.replace_layer(replace);
        }
    }

    /// Forgets what it knew of the layouts: the map has others.
    pub fn forget(&mut self) {
        *self = Designer {
            is_open: self.is_open,
            ..Designer::default()
        };
    }
}

/// A layout of A4 across, with a map of view 1 within its margins.
pub fn new_layout(name: String) -> PrintLayout {
    let page = Page {
        paper: Paper::A4,
        landscape: true,
        ..Page::default()
    };
    let (width, height) = page.size();
    let margin = page.margin;
    PrintLayout {
        name,
        page,
        atlas: None,
        items: vec![PageItem {
            x: margin,
            y: margin,
            width: width - 2.0 * margin,
            height: height - 2.0 * margin,
            frame: Some(geotiffy_core::Frame::default()),
            background: None,
            content: ItemContent::Map(MapItem {
                name: "Map 1".into(),
                place: MapPlace::View(1),
                theme: None,
                scale: None,
                follows: None,
                marks: None,
                grid: None,
            }),
        }],
    }
}

/// A name no layout of the list has: the first of `base`, `base 2`, `base 3`...
fn free_name(layouts: &[PrintLayout], base: &str) -> String {
    let is_free = |name: &str| layouts.iter().all(|layout| layout.name != name);
    if is_free(base) {
        return base.to_owned();
    }
    (2..)
        .map(|number| format!("{base} {number}"))
        .find(|name| is_free(name))
        .expect("a name is free")
}

/// What the list of items calls an item.
pub fn item_name(content: &ItemContent) -> String {
    match content {
        ItemContent::Map(map) => map.name.clone(),
        ItemContent::Legend(legend) => format!("Legend of {}", legend.map),
        ItemContent::ScaleBar(bar) => format!("Scale bar of {}", bar.map),
        ItemContent::NorthArrow(arrow) => format!("North arrow of {}", arrow.map),
        ItemContent::Text(text) => {
            let line = text
                .text
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("");
            let mut short: String = line.chars().take(30).collect();
            if line.chars().count() > 30 {
                short.push('…');
            }
            match short.is_empty() {
                true => "Text".to_owned(),
                false => format!("Text: {short}"),
            }
        }
        ItemContent::Picture(picture) => match picture.file.file_name() {
            Some(name) => format!("Picture: {}", name.to_string_lossy()),
            None => "Picture".to_owned(),
        },
    }
}

/// A new item of this kind in `rectangle`, on `layout`, for the map item `map` where it needs one. A scale bar is in `units`.
pub fn new_item(
    adding: &Adding,
    rectangle: snapping::Rectangle,
    layout: &PrintLayout,
    map: Option<&str>,
    units: Units,
) -> Option<PageItem> {
    let map = || map.map(str::to_owned);
    let content = match adding.kind {
        Kind::Map => ItemContent::Map(MapItem {
            name: layout.new_map_name(),
            place: MapPlace::View(1),
            theme: None,
            scale: None,
            follows: None,
            marks: None,
            grid: None,
        }),
        Kind::Legend => ItemContent::Legend(LegendItem {
            map: map()?,
            title: "Legend".into(),
            columns: 1,
            left_out: Vec::new(),
        }),
        Kind::ScaleBar => ItemContent::ScaleBar(ScaleBarItem { map: map()?, units }),
        Kind::NorthArrow => ItemContent::NorthArrow(NorthArrowItem {
            map: map()?,
            north: geotiffy_core::North::True,
        }),
        Kind::Text => ItemContent::Text(TextItem {
            text: "Text".into(),
            size: 12.0,
            align: geotiffy_core::Align::Left,
            colour: [33, 33, 33, 255],
            map: None,
        }),
        Kind::Picture => ItemContent::Picture(PictureItem {
            file: adding.file.clone()?,
        }),
    };
    Some(PageItem {
        x: rectangle.x,
        y: rectangle.y,
        width: rectangle.width,
        height: rectangle.height,
        frame: matches!(adding.kind, Kind::Map).then(geotiffy_core::Frame::default),
        background: None,
        content,
    })
}

/// The map item that an item of a kind that needs one is for: the one chosen, else the topmost.
fn map_for(layout: &PrintLayout, chosen: Option<usize>) -> Option<String> {
    let name_of = |item: &PageItem| match &item.content {
        ItemContent::Map(map) => Some(map.name.clone()),
        _ => None,
    };
    let chosen = chosen
        .and_then(|place| layout.items.get(place))
        .and_then(name_of);
    chosen.or_else(|| layout.items.iter().rev().find_map(name_of))
}

impl App {
    /// The page "Layouts", in the place of the map.
    pub(super) fn show_designer(&mut self, ui: &mut Ui, frame: Option<&eframe::Frame>) {
        let window = ui.max_rect();
        let context = ui.ctx().clone();
        self.receive_picked_picture();
        let designer = &mut self.designer;
        if designer.histories.len() != self.layouts.len() {
            designer
                .histories
                .resize_with(self.layouts.len(), History::default);
        }
        if designer.chosen >= self.layouts.len() {
            designer.chosen = self.layouts.len().saturating_sub(1);
            designer.item = None;
        }
        let chosen = designer.chosen;
        let before = self.layouts.get(chosen).cloned();
        let count = self.layouts.len();

        let room = window;
        ui.painter().rect_filled(room, 0.0, ui.visuals().panel_fill);
        let mut bar = ui.new_child(UiBuilder::new().max_rect(room.shrink2(vec2(8.0, 2.0))));
        self.show_designer_bar(&mut bar, frame);
        // In a narrow window it goes on in more rows.
        let bar = Rect::from_min_max(
            room.min,
            egui::pos2(room.right(), bar.min_rect().bottom() + 4.0),
        );
        let lacking = self.lacking_edits("Pages");
        let notice = Rect::from_min_size(
            bar.left_bottom(),
            vec2(room.width(), if lacking.is_some() { 22.0 } else { 0.0 }),
        );
        let below = Rect::from_min_max(egui::pos2(room.left(), notice.bottom()), room.max);
        let lists = Rect::from_min_size(below.min, vec2(LIST_WIDTH, below.height()));
        let settings = Rect::from_min_max(
            egui::pos2(
                (below.right() - SETTINGS_WIDTH).max(lists.right()),
                below.top(),
            ),
            below.max,
        );
        let page_room = Rect::from_min_max(
            egui::pos2(lists.right(), below.top()),
            egui::pos2(settings.left(), below.bottom()),
        );
        if let Some(lacking) = &lacking {
            let place = UiBuilder::new().max_rect(notice.shrink2(vec2(8.0, 2.0)));
            super::layers::warning(&mut ui.new_child(place), lacking);
        }
        self.show_layout_lists(&mut ui.new_child(UiBuilder::new().max_rect(lists.shrink(8.0))));
        if !self.layouts.is_empty() {
            self.show_page(ui, page_room);
            let mut child = ui.new_child(UiBuilder::new().max_rect(settings.shrink(8.0)));
            egui::ScrollArea::vertical()
                .id_salt("layout settings")
                .show_following(&mut child, |ui| self.show_layout_settings(ui, frame));
        } else {
            let text = "No layouts yet: \"Add\" makes one, with a map of view 1 on a page of A4.";
            // There are no settings yet, so it has their room too.
            ui.put(
                page_room.union(settings).shrink(24.0),
                egui::Label::new(RichText::new(text).weak()).wrap(),
            );
        }
        self.designer_keys(&context);
        self.ask_about_deleting_layout(&context);
        self.show_export_dialog(&context, frame);

        // A change that goes on is one step once it ends: a drag, or typing in a field.
        let is_going_on = context.input(|input| input.pointer.any_down())
            || context.memory(|memory| memory.focused().is_some());
        let designer = &mut self.designer;
        let has_undone = std::mem::take(&mut designer.has_undone);
        if let (Some(before), true) = (
            before,
            self.layouts.len() == count && designer.chosen == chosen && !has_undone,
        ) && let (Some(now), Some(history)) =
            (self.layouts.get(chosen), designer.histories.get_mut(chosen))
        {
            history.follow(&before, now, is_going_on);
        }
    }

    fn show_designer_bar(&mut self, ui: &mut Ui, frame: Option<&eframe::Frame>) {
        ui.horizontal_wrapped(|ui| {
            let back = ui.button("Back to the map");
            if back.on_hover_text("Show the map again (Escape)").clicked() {
                self.designer.is_open = false;
            }
            ui.separator();
            let layout = self.layouts.get(self.designer.chosen);
            let has_map = layout.is_some_and(|layout| map_for(layout, None).is_some());
            let is_full = layout.is_none_or(|layout| layout.items.len() >= MOST_ITEMS);
            ui.label("Add:");
            for kind in Kind::ALL {
                let can =
                    !is_full && (!kind.needs_map() || has_map) && self.designer.picking.is_none();
                let is_chosen =
                    (self.designer.adding.as_ref()).is_some_and(|adding| adding.kind == kind);
                let hint = match (kind.needs_map() && !has_map, is_chosen) {
                    (true, _) => format!("{}. Add a map first.", kind.hint()),
                    (false, true) => format!(
                        "{}: drag on the page where it goes, or click (Escape stops)",
                        kind.hint()
                    ),
                    (false, false) => kind.hint().to_owned(),
                };
                let button =
                    ui.add_enabled(can, egui::Button::new(kind.name()).selected(is_chosen));
                if button.on_hover_text(hint).clicked() {
                    match (is_chosen, kind) {
                        (true, _) => self.designer.adding = None,
                        (false, Kind::Picture) => {
                            let context = ui.ctx().clone();
                            self.pick_picture(None, &context, frame);
                        }
                        (false, _) => self.designer.adding = Some(Adding { kind, file: None }),
                    }
                }
            }
            ui.separator();
            self.show_atlas_pages(ui);
            let can_export =
                !self.layouts.is_empty() && self.saving.is_none() && !self.is_opening_project();
            let export = ui.add_enabled(can_export, egui::Button::new("Export"));
            if export
                .on_hover_text("Print the page as a PDF or PNG file")
                .clicked()
            {
                self.designer.exporting = Some(ExportChoice {
                    dots: geotiffy_core::USUAL_DOTS_PER_INCH,
                    jpeg: false,
                    quality: 85,
                    pages: ExportPages::All,
                    replace: false,
                });
            }
            if self.saving.is_none() {
                self.designer.exported = None;
            }
            let is_writing = (self.saving.as_ref())
                .is_some_and(|saving| saving.is_writing.load(std::sync::atomic::Ordering::Relaxed));
            if let (Some(progress), true) = (&self.designer.exported, is_writing) {
                let done = progress.done();
                let bar = egui::ProgressBar::new(done)
                    .desired_width(120.0)
                    .show_percentage();
                ui.add(bar).on_hover_text("The pages being printed");
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(200));
                let stop = ui.add_enabled(!progress.is_stopping(), egui::Button::new("Stop"));
                if stop
                    .on_hover_text("Stop printing: the files of the pages printed stay")
                    .clicked()
                {
                    progress.stop();
                }
            }
            ui.separator();
            let undo = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
            let redo = egui::KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            let history = self.designer.histories.get(self.designer.chosen);
            let (can_undo, can_redo) = (
                history.is_some_and(History::can_undo),
                history.is_some_and(History::can_redo),
            );
            let hint = format!(
                "Undo the last change to the page ({})",
                ui.ctx().format_shortcut(&undo)
            );
            if ui
                .add_enabled(can_undo, egui::Button::new("Undo"))
                .on_hover_text(hint)
                .clicked()
            {
                self.undo_layout(false);
            }
            let hint = format!(
                "Do again what was undone ({})",
                ui.ctx().format_shortcut(&redo)
            );
            if ui
                .add_enabled(can_redo, egui::Button::new("Redo"))
                .on_hover_text(hint)
                .clicked()
            {
                self.undo_layout(true);
            }
            ui.separator();
            if ui
                .button("Fit")
                .on_hover_text("The whole page in view")
                .clicked()
            {
                self.designer.page.fit();
            }
        });
    }

    /// "Page 2 of 7" of the atlas of the layout shown, with buttons to turn its pages.
    fn show_atlas_pages(&mut self, ui: &mut Ui) {
        let has_atlas =
            (self.layouts.get(self.designer.chosen)).is_some_and(|layout| layout.atlas.is_some());
        if !has_atlas {
            return;
        }
        let atlas = &mut self.designer.atlas;
        let count = match atlas.shown() {
            Some(Ok(pages)) => pages.len(),
            _ => 0,
        };
        let page = atlas.page;
        let back = ui.add_enabled(count > 0 && page > 0, egui::Button::new("Previous"));
        if back
            .on_hover_text("The page before, of the feature before")
            .clicked()
        {
            atlas.turn(-1);
        }
        match (atlas.shown(), atlas.is_making()) {
            (_, true) | (None, _) => {
                ui.add(egui::Spinner::new());
                ui.weak("Pages being worked out");
            }
            (Some(Ok(_)), false) if count == 0 => {
                ui.weak("No pages");
            }
            (Some(Ok(_)), false) => {
                ui.label(format!("Page {} of {count}", page + 1));
            }
            (Some(Err(_)), false) => {
                ui.colored_label(ui.visuals().error_fg_color, "No pages")
                    .on_hover_text("The settings of the page say why");
            }
        }
        let next = ui.add_enabled(page + 1 < count, egui::Button::new("Next"));
        if next
            .on_hover_text("The page after, of the feature after")
            .clicked()
        {
            atlas.turn(1);
        }
        ui.separator();
    }

    fn undo_layout(&mut self, again: bool) {
        let designer = &mut self.designer;
        let (Some(layout), Some(history)) = (
            self.layouts.get_mut(designer.chosen),
            designer.histories.get_mut(designer.chosen),
        ) else {
            return;
        };
        match again {
            true => history.redo(layout),
            false => history.undo(layout),
        }
        designer.has_undone = true;
        if designer.item.is_some_and(|item| item >= layout.items.len()) {
            designer.item = None;
        }
    }

    fn show_layout_lists(&mut self, ui: &mut Ui) {
        ui.strong("Layouts");
        let designer = &mut self.designer;
        egui::ScrollArea::vertical()
            .id_salt("layouts")
            .max_height(ui.available_height() * 0.4)
            .show_following(ui, |ui| {
                for place in 0..self.layouts.len() {
                    if let Some((renamed, typed)) = &mut designer.renaming
                        && *renamed == place
                    {
                        let edit = ui.add(egui::TextEdit::singleline(typed).char_limit(200));
                        super::panels::name_field(&edit, "Name of the layout", typed);
                        if !edit.has_focus() && !edit.lost_focus() {
                            edit.request_focus();
                        }
                        let is_done =
                            edit.lost_focus() || ui.input(|input| input.key_pressed(Key::Enter));
                        if is_done {
                            let typed = typed.trim().to_owned();
                            let is_free = (self.layouts.iter().enumerate())
                                .all(|(other, layout)| other == place || layout.name != typed);
                            if !typed.is_empty()
                                && is_free
                                && !ui.input(|input| input.key_pressed(Key::Escape))
                            {
                                self.layouts[place].name = typed;
                            }
                            designer.renaming = None;
                        }
                        continue;
                    }
                    let entry =
                        ui.selectable_label(designer.chosen == place, &self.layouts[place].name);
                    if entry.clicked() && designer.chosen != place {
                        designer.chosen = place;
                        designer.item = None;
                        designer.adding = None;
                        designer.page.fit();
                    }
                    if entry.double_clicked() {
                        designer.renaming = Some((place, self.layouts[place].name.clone()));
                    }
                }
            });
        ui.horizontal_wrapped(|ui| {
            let can_add = self.layouts.len() < MOST_LAYOUTS;
            if ui
                .add_enabled(can_add, egui::Button::new("Add"))
                .on_hover_text("A new layout: a page of A4 with a map of view 1")
                .clicked()
            {
                let name = free_name(&self.layouts, "Layout");
                self.layouts.push(new_layout(name));
                designer.histories.push(History::default());
                designer.chosen = self.layouts.len() - 1;
                designer.item = None;
                designer.page.fit();
            }
            let has_one = designer.chosen < self.layouts.len();
            if ui
                .add_enabled(can_add && has_one, egui::Button::new("Duplicate"))
                .on_hover_text("A copy of this layout")
                .clicked()
            {
                let mut copy = self.layouts[designer.chosen].clone();
                copy.name = free_name(&self.layouts, &format!("{} copy", copy.name));
                self.layouts.insert(designer.chosen + 1, copy);
                designer
                    .histories
                    .insert(designer.chosen + 1, History::default());
                designer.chosen += 1;
                designer.item = None;
            }
            if ui
                .add_enabled(has_one, egui::Button::new("Rename"))
                .on_hover_text("Give this layout another name (or double-click it)")
                .clicked()
            {
                designer.renaming =
                    Some((designer.chosen, self.layouts[designer.chosen].name.clone()));
            }
            if ui
                .add_enabled(has_one, egui::Button::new("Delete"))
                .on_hover_text("Take this layout away")
                .clicked()
            {
                designer.deleting = Some(designer.chosen);
            }
        });
        ui.separator();
        let Some(layout) = self.layouts.get(designer.chosen) else {
            return;
        };
        ui.strong("Items");
        ui.weak("The topmost first.");
        egui::ScrollArea::vertical()
            .id_salt("items")
            .show_following(ui, |ui| {
                for place in (0..layout.items.len()).rev() {
                    let text = item_name(&layout.items[place].content);
                    let entry = ui.selectable_label(designer.item == Some(place), text);
                    if entry.clicked() {
                        designer.item = Some(place);
                        designer.adding = None;
                    }
                }
                if layout.items.is_empty() {
                    ui.weak("None: \"Add:\" above the page adds them.");
                }
            });
    }

    fn ask_about_deleting_layout(&mut self, context: &egui::Context) {
        let Some(place) = self.designer.deleting else {
            return;
        };
        let Some(layout) = self.layouts.get(place) else {
            self.designer.deleting = None;
            return;
        };
        let name = layout.name.clone();
        let mut answer = None;
        let modal = egui::Modal::new(Id::unique("delete layout")).show(context, |ui| {
            ui.set_max_width(360.0);
            ui.label(format!("Delete the layout {name}? It cannot be undone."));
            ui.horizontal(|ui| {
                if ui.button("Delete").clicked() {
                    answer = Some(true);
                }
                if ui.button("Keep it").clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() {
            answer.get_or_insert(false);
        }
        match answer {
            Some(true) => {
                self.layouts.remove(place);
                let designer = &mut self.designer;
                if place < designer.histories.len() {
                    designer.histories.remove(place);
                }
                designer.chosen = designer.chosen.min(self.layouts.len().saturating_sub(1));
                designer.item = None;
                designer.deleting = None;
                designer.previews.forget();
            }
            Some(false) => self.designer.deleting = None,
            None => {}
        }
    }

    /// Keys for the page, when nothing else has them.
    fn designer_keys(&mut self, context: &egui::Context) {
        let is_free = context
            .memory(|memory| memory.focused().is_none() && memory.top_modal_layer().is_none())
            && !egui::Popup::is_any_open(context);
        if !is_free {
            return;
        }
        let pressed = |modifiers: Modifiers, key: Key| {
            context.input_mut(|input| {
                input.consume_shortcut(&egui::KeyboardShortcut::new(modifiers, key))
            })
        };
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || pressed(Modifiers::COMMAND, Key::Y)
        {
            self.undo_layout(true);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.undo_layout(false);
        }
        if context.input(|input| input.key_pressed(Key::Escape)) {
            let designer = &mut self.designer;
            if designer.adding.is_some() {
                designer.adding = None;
            } else if designer.item.is_some() {
                designer.item = None;
            } else {
                designer.is_open = false;
            }
            return;
        }
        let designer = &mut self.designer;
        let (Some(layout), Some(place)) = (self.layouts.get_mut(designer.chosen), designer.item)
        else {
            return;
        };
        if place >= layout.items.len() {
            designer.item = None;
            return;
        }
        if pressed(Modifiers::COMMAND, Key::D) && layout.items.len() < MOST_ITEMS {
            let mut copy = layout.items[place].clone();
            copy.x += 5.0;
            copy.y += 5.0;
            if let ItemContent::Map(map) = &mut copy.content {
                map.name = layout.new_map_name();
            }
            layout.items.push(copy);
            designer.item = Some(layout.items.len() - 1);
            return;
        }
        if context
            .input(|input| input.key_pressed(Key::Delete) || input.key_pressed(Key::Backspace))
        {
            layout.remove_item(place);
            designer.item = None;
            return;
        }
        let step = match context.input(|input| input.modifiers.shift) {
            true => 10.0,
            false => 1.0,
        };
        let item = &mut layout.items[place];
        context.input(|input| {
            for (key, (x, y)) in [
                (Key::ArrowLeft, (-step, 0.0)),
                (Key::ArrowRight, (step, 0.0)),
                (Key::ArrowUp, (0.0, -step)),
                (Key::ArrowDown, (0.0, step)),
            ] {
                if input.key_pressed(key) {
                    item.x += x;
                    item.y += y;
                }
            }
        });
    }

    /// Asks for a PNG or JPEG file: for a new item, or for the picture item at `place`.
    fn pick_picture(
        &mut self,
        place: Option<usize>,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let mut dialog = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        let job = Job::start(context, move || {
            let chosen = super::open_dialog::ask(dialog, "Choose a picture", &folders)?;
            Ok(chosen.into_iter().next())
        });
        self.designer.picking = Some((place, job));
    }

    fn receive_picked_picture(&mut self) {
        let Some((place, job)) = &self.designer.picking else {
            return;
        };
        let Some(result) = job.result() else {
            return;
        };
        let place = *place;
        self.designer.picking = None;
        match result.unwrap_or_else(|| Err("the dialog ended".to_owned())) {
            Ok(Some(file)) => self.picture_chosen(place, file),
            Ok(None) => {}
            Err(problem) => self
                .messages
                .push(format!("No picture was chosen: {problem}")),
        }
    }

    /// A picture chosen for a new item, or for the item at `place`.
    pub(super) fn picture_chosen(&mut self, place: Option<usize>, file: PathBuf) {
        match place {
            None => {
                self.designer.adding = Some(Adding {
                    kind: Kind::Picture,
                    file: Some(file),
                })
            }
            Some(place) => {
                let item = (self.layouts.get_mut(self.designer.chosen))
                    .and_then(|layout| layout.items.get_mut(place));
                if let Some(PageItem {
                    content: ItemContent::Picture(picture),
                    ..
                }) = item
                {
                    picture.file = file;
                }
            }
        }
    }

    /// What the engine prints with.
    pub(super) fn printer(&self) -> Printer {
        let project = (self.project.as_ref())
            .and_then(|current| current.file.file_stem())
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
        Printer {
            web: self.basemaps.web.clone(),
            own: self.basemaps.own.clone(),
            card: self.print_card.clone(),
            date: crate::print::local_date(),
            project,
        }
    }

    fn show_export_dialog(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        let Some(mut choice) = self.designer.exporting else {
            return;
        };
        let mut export = false;
        let modal = egui::Modal::new(Id::unique("export layout")).show(context, |ui| {
            ui.set_max_width(380.0);
            ui.heading("Export");
            if let Some(lacking) = self.lacking_edits("Pages") {
                super::layers::warning(ui, &lacking);
            }
            ui.label(
                "The page as a PDF or a PNG file, by the name it is given, printed as `geotiffy print` prints it. In a \
                 PDF, lines, shapes and text stay sharp at any size, and maps are placed on the earth.",
            );
            ui.horizontal(|ui| {
                ui.label("Resolution:");
                let range = geotiffy_core::DOTS_PER_INCH;
                let drag = ui.add(
                    egui::DragValue::new(&mut choice.dots)
                        .range(range)
                        .suffix(" dots per inch"),
                );
                name(&drag, "Resolution");
            });
            if let Some(layout) = self.layouts.get(self.designer.chosen) {
                let (width, height) = layout.page.size();
                let pixels = |mm: f64| (mm / 25.4 * f64::from(choice.dots)).round();
                ui.weak(format!(
                    "A PNG is {} by {} pixels. In a PDF, only the pictures of rasters, basemaps and 3D views are in pixels.",
                    pixels(width),
                    pixels(height)
                ));
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut choice.jpeg, "JPEG pictures in a PDF")
                    .on_hover_text("A smaller file, with pictures a little less exact. A PNG is always lossless");
                let drag = ui.add_enabled(
                    choice.jpeg,
                    egui::DragValue::new(&mut choice.quality)
                        .range(1..=100)
                        .prefix("quality "),
                );
                name(&drag, "JPEG quality");
            });
            let page = self.designer.atlas.page();
            let has_atlas = (self.layouts.get(self.designer.chosen)).is_some_and(|layout| layout.atlas.is_some());
            if has_atlas {
                ui.add_space(4.0);
                ui.label("Pages of the atlas:");
                crate::app::look::radio_value(ui, &mut choice.pages, ExportPages::All, "All, in one PDF");
                crate::app::look::radio_value(ui, &mut choice.pages, ExportPages::Each, "Each in a file of its own")
                    .on_hover_text(
                        "Named by the fields in the name of the file: {page}, {pages}, {layout}, {project}, {date}, and \
                         {feature.column} for what a column of its feature holds",
                    );
                if choice.pages == ExportPages::Each {
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.checkbox(&mut choice.replace, "Replace files of the same names")
                            .on_hover_text("Otherwise a file of one of their names stops the export before any is written");
                    });
                }
                let this = match &page {
                    Some((_, shown)) => format!("Page {} only", shown + 1),
                    None => "The page shown only".to_owned(),
                };
                ui.add_enabled_ui(page.is_some(), |ui| {
                    crate::app::look::radio_value(ui, &mut choice.pages, ExportPages::This, this)
                });
            }
            ui.horizontal(|ui| {
                if ui.button("Export…").clicked() {
                    export = true;
                    ui.close();
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        self.designer.exporting = Some(choice);
        if modal.should_close() {
            self.designer.exporting = None;
        }
        if export {
            let layout = self.layouts.get(self.designer.chosen);
            let name = layout.map_or("page".to_owned(), |layout| layout.name.clone());
            let has_atlas = layout.is_some_and(|layout| layout.atlas.is_some());
            let page = (self.designer.atlas.page())
                .filter(|_| has_atlas && choice.pages == ExportPages::This);
            let suggested = match (has_atlas, choice.pages, &page) {
                (true, ExportPages::Each, _) => "{layout} {page}.pdf".to_owned(),
                (true, ExportPages::This, Some((_, shown))) => format!("{name} {}.pdf", shown + 1),
                _ => format!("{name}.pdf"),
            };
            let replace = has_atlas && choice.pages == ExportPages::Each && choice.replace;
            let mut dialog = rfd::FileDialog::new()
                .set_file_name(suggested)
                .add_filter("PDF files", &["pdf"])
                .add_filter("PNG pictures", &["png"]);
            if let Some(frame) = frame {
                dialog = dialog.set_parent(frame);
            }
            let folders = self.folders.clone();
            let jpeg = choice.jpeg.then_some(choice.quality);
            self.export_layout_as(context, (choice.dots, jpeg), (page, replace), move || {
                super::open_dialog::ask_where_to_save(dialog, "Export the layout", &folders)
            });
        }
    }

    /// Prints the layout chosen at `dots` per inch into a file that `ask` finds, in a thread: a PDF when its name ends
    /// in .pdf, whose pictures of maps are JPEG of the quality `jpeg` if there is one, else a PNG. An atlas is printed
    /// whole, or only at `page`, into one file or a file of each page as its name says, which may replace files of
    /// their names when `replace` says so.
    pub(super) fn export_layout_as(
        &mut self,
        context: &egui::Context,
        (dots, jpeg): (u32, Option<u8>),
        (page, replace): (previews::OnPage, bool),
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let mut project = self.current_project();
        let place = self.designer.chosen;
        if place >= project.arranged.layouts.len() {
            return;
        }
        let layout = project.arranged.layouts.swap_remove(place);
        self.print_to_file(
            context,
            (project, layout),
            (dots, jpeg),
            (page, replace),
            ask,
        );
    }

    /// Prints a page that is no layout of the map into a PDF file, as good as it gets.
    pub(super) fn export_page(
        &mut self,
        layout: PrintLayout,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let project = self.current_project();
        // A page that was just made leaves out no layer, so it names none.
        let layout = layout.with_layers(|_| None);
        let how = (geotiffy_core::USUAL_DOTS_PER_INCH, None);
        self.print_to_file(context, (project, layout), how, (None, false), ask);
    }

    /// Adds a page to the layouts, and shows it.
    pub(super) fn open_page(&mut self, mut layout: PrintLayout) {
        if self.layouts.len() >= geotiffy_core::MOST_LAYOUTS {
            return (self.messages).push("The map has as many layouts as it can hold.".into());
        }
        let base = super::guide::file_name(&layout).to_owned();
        layout.name = free_name(&self.layouts, &base);
        self.designer.chosen = self.layouts.len();
        self.designer.item = None;
        self.designer.is_open = true;
        self.designer.page.fit();
        // The page needs the room.
        self.panels[super::JOB].is_open = false;
        self.layouts.push(layout);
    }

    fn print_to_file(
        &mut self,
        context: &egui::Context,
        (project, layout): (geotiffy_core::Project, geotiffy_core::ProjectLayout),
        (dots, jpeg): (u32, Option<u8>),
        (page, replace): (previews::OnPage, bool),
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let printer = self.printer();
        let project_file = self.project.as_ref().map(|current| current.file.clone());
        let project = Arc::new(project);
        let progress = layout.atlas.is_some().then(super::jobs::Progress::default);
        self.designer.exported = progress.clone();
        self.start_saving(
            context,
            Box::new(ask),
            super::saving::page_name,
            move |file, overwrite| {
                let web = printer.web.get();
                let own = &printer.own[..];
                let card = printer.card.clone();
                let in_3d =
                    move |project: &geotiffy_core::Project,
                          scene: &_,
                          size,
                          on_progress: geotiffy_core::OnProgress| {
                        let made;
                        let card = match &card {
                            Some(card) => &**card,
                            None => {
                                made = geotiffy_scene::card(false)?;
                                &made
                            }
                        };
                        geotiffy_scene::picture_on(
                            card,
                            project,
                            scene,
                            size,
                            web,
                            own,
                            on_progress,
                        )
                    };
                let printing = geotiffy_core::Printing {
                    dots_per_inch: dots,
                    date: printer.date.clone(),
                    project: printer.project.clone(),
                    web,
                    own,
                    in_3d: Some(&in_3d),
                    jpeg: None,
                    page: None,
                };
                let go_on = &mut |_| std::ops::ControlFlow::Continue(());
                let sources: Vec<PathBuf> = (project_file.iter().cloned())
                    .chain(project.files().map(PathBuf::from))
                    .collect();
                let is_pdf =
                    (file.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("pdf"));
                if let Some(progress) = progress {
                    let of_each = geotiffy_core::is_of_each_page(&file);
                    let printing = geotiffy_core::Printing {
                        jpeg: jpeg.filter(|_| is_pdf),
                        page: (page.as_ref())
                            .map(|(pages, page)| geotiffy_core::AtlasPage { pages, page: *page }),
                        ..printing
                    };
                    let sources: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();
                    let overwrite = match of_each {
                        true => replace,
                        false => overwrite,
                    };
                    let on_progress = &mut |done| progress.report(done);
                    return match project.print_layout_files(
                        &layout,
                        &file,
                        &sources,
                        overwrite,
                        &printing,
                        on_progress,
                    ) {
                        Ok(printed) => Ok(super::saving::said_of_files(
                            &printed.files,
                            &printed.credits,
                            &printed.notes,
                            printed.is_rough,
                        )),
                        Err(error) if error.is_cancelled() && of_each => Ok(
                            "The export was stopped: the files of the pages printed before stay."
                                .to_owned(),
                        ),
                        Err(error) if error.is_cancelled() => {
                            Ok("The export was stopped.".to_owned())
                        }
                        Err(error) => Err(error.to_string()),
                    };
                }
                if is_pdf {
                    let printing = geotiffy_core::Printing { jpeg, ..printing };
                    let sources: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();
                    let printed = project
                        .print_layout_pdf(&layout, &file, &sources, overwrite, &printing, go_on)
                        .map_err(|error| error.to_string())?;
                    return Ok(super::saving::said_of_pdf(
                        &file,
                        &printed.credits,
                        &printed.notes,
                        printed.is_rough,
                    ));
                }
                let printed = (project.print_layout(&layout, &printing, go_on))
                    .map_err(|error| error.to_string())?;
                let mut said = super::saving::save_view(
                    &printed.drawing.picture,
                    &file,
                    &sources,
                    &printed.credits,
                    overwrite,
                )?;
                for note in &printed.notes {
                    said.push_str(&format!(" Left out: {note}."));
                }
                Ok(said)
            },
        );
    }
}
