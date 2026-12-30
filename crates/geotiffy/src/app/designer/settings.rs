//! The column on the right of the page "Layouts": the settings of the item chosen, or of the page when none is.

use eframe::egui::{self, Key, Modifiers, RichText, Ui};
use geotiffy_core::{
    Align, Atlas, Crs, DEGREES, Expression, FRAME_WIDTHS, Frame, ItemContent, LayerData, LayerId,
    MARGINS, MOST_COLUMNS, MapPlace, Marks, North, Others, PAGE_SIDES, Paper, TEXT_SIZES,
    USUAL_MARGIN, Units,
};

use super::super::canvas::shortcut;
use super::super::decorating::{grid_settings, name_list, north_name};
use super::super::panels::{name, name_field};
use super::super::table::sentence;
use super::{App, item_name};

/// What the column keeps between frames.
#[derive(Default)]
pub struct SettingsState {
    /// The name of a map item as typed, until it is given.
    name_typed: Option<(usize, String)>,
    /// The code of the grid's coordinate system as typed, while "Another" is chosen.
    grid_code: Option<String>,
    /// Whether the system of a code is in degrees, once asked.
    in_degrees: Option<(u32, bool)>,
    /// The expression of the atlas of the layout at this place as typed, until it is given. One that is wrong stays here, since
    /// a project cannot be saved with it.
    only_typed: Option<(usize, String)>,
}

/// What the other features of an atlas's layer are called in the settings.
fn others_name(others: Others) -> &'static str {
    match others {
        Others::Faded => "Faded",
        Others::Styled => "As styled",
        Others::Hidden => "Hidden",
    }
}

impl App {
    /// The vector layers of the map, with their names and the names of their columns.
    fn vector_layers(&self) -> Vec<(LayerId, String, Vec<String>)> {
        (self.map.layers().iter())
            .filter_map(|layer| match &layer.data {
                LayerData::Vector(vector) => {
                    let columns = vector.info.columns.iter();
                    let columns = columns.map(|column| column.name.clone()).collect();
                    Some((layer.id(), layer.name.clone(), columns))
                }
                _ => None,
            })
            .collect()
    }

    /// The columns of the layer of the atlas of the layout shown, if it has one.
    fn atlas_columns(&self) -> Option<Vec<String>> {
        let atlas = self.layouts.get(self.designer.chosen)?.atlas.as_ref()?;
        let vectors = self.vector_layers();
        let (_, _, columns) = vectors.into_iter().find(|(id, ..)| *id == atlas.layer)?;
        Some(columns)
    }
}

fn small(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(RichText::new(text.into()).weak().small()).wrap());
}

fn colour(ui: &mut Ui, label: &str, colour: &mut [u8; 4]) {
    let button = ui.color_edit_button_srgba_unmultiplied(colour);
    name(&button, label);
}

fn millimetres(ui: &mut Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.label(format!("{label}:"));
    let drag = egui::DragValue::new(value)
        .range(range)
        .speed(0.5)
        .max_decimals(1)
        .suffix(" mm");
    name(&ui.add(drag), label);
}

impl App {
    pub(super) fn show_layout_settings(&mut self, ui: &mut Ui, frame: Option<&eframe::Frame>) {
        let chosen = self.designer.chosen;
        match self.designer.item {
            Some(place)
                if self
                    .layouts
                    .get(chosen)
                    .is_some_and(|layout| place < layout.items.len()) =>
            {
                self.show_item_settings(ui, place, frame)
            }
            _ => self.show_page_settings(ui),
        }
    }

    fn show_page_settings(&mut self, ui: &mut Ui) {
        let Some(layout) = self.layouts.get_mut(self.designer.chosen) else {
            return;
        };
        ui.strong("Page");
        let page = &mut layout.page;
        ui.horizontal(|ui| {
            ui.label("Paper:");
            let list = egui::ComboBox::from_id_salt("paper")
                .selected_text(match page.paper {
                    Paper::Own { .. } => "Of its own size".to_owned(),
                    paper => paper.name().to_owned(),
                })
                .show_ui(ui, |ui| {
                    for paper in Paper::NAMED {
                        let (width, height) = paper.size();
                        let entry = ui.selectable_label(page.paper == paper, paper.name());
                        if entry
                            .on_hover_text(format!("{width} by {height} mm"))
                            .clicked()
                        {
                            if let Paper::Own { .. } = page.paper {
                                let (width, height) = page.size();
                                page.landscape = width > height;
                            }
                            page.paper = paper;
                        }
                    }
                    let is_own = matches!(page.paper, Paper::Own { .. });
                    if ui.selectable_label(is_own, "Of its own size").clicked() && !is_own {
                        let (width, height) = page.size();
                        page.paper = Paper::Own { width, height };
                        // Its width and height say it already.
                        page.landscape = false;
                    }
                });
            name_list(&list.response, "Paper");
        });
        match &mut page.paper {
            Paper::Own { width, height } => {
                ui.horizontal(|ui| millimetres(ui, "Width", width, PAGE_SIDES));
                ui.horizontal(|ui| millimetres(ui, "Height", height, PAGE_SIDES));
            }
            _ => {
                ui.checkbox(&mut page.landscape, "Across")
                    .on_hover_text("With its longer side across");
            }
        }
        let (width, height) = page.size();
        ui.horizontal(|ui| {
            millimetres(
                ui,
                "Margin",
                &mut page.margin,
                0.0..=width.min(height) / 2.0,
            )
        });
        small(
            ui,
            format!(
                "{width} by {height} mm. Items snap to the margins, and to the edges and middles of the page and of each other (not with Alt held)."
            ),
        );
        ui.add_space(8.0);
        let copy = shortcut(ui.ctx(), Modifiers::COMMAND, Key::D);
        small(
            ui,
            format!(
                "Click an item to choose it, drag it to move it, and its handles to size it. Arrow keys move it, Delete takes it away, {copy} copies it."
            ),
        );
        ui.add_space(8.0);
        self.show_atlas_settings(ui);
    }

    /// The atlas of the layout: a page for each feature of a vector layer.
    fn show_atlas_settings(&mut self, ui: &mut Ui) {
        let vectors = self.vector_layers();
        let chosen = self.designer.chosen;
        let Some(layout) = self.layouts.get_mut(chosen) else {
            return;
        };
        let has_follower = layout.following_map().is_some();
        ui.strong("Atlas");
        let mut has = layout.atlas.is_some();
        let can = has || !vectors.is_empty();
        let check = ui.add_enabled(
            can,
            egui::Checkbox::new(&mut has, "One page for each feature of:"),
        );
        let check = match can {
            true => check.on_hover_text("Each feature a page, which a map that follows it shows"),
            false => {
                check.on_disabled_hover_text("Open a layer of points, lines or polygons first")
            }
        };
        if check.changed() {
            layout.atlas = match (has, vectors.first()) {
                (true, Some((layer, ..))) => Some(Atlas {
                    layer: *layer,
                    only: None,
                    order: None,
                    descending: false,
                    others: Others::Faded,
                }),
                _ => None,
            };
            self.designer.settings.only_typed = None;
        }
        let Some(atlas) = &mut layout.atlas else {
            small(
                ui,
                "A page for each feature of a layer that an expression chooses, with a map that follows it.",
            );
            return;
        };
        let columns = (vectors.iter())
            .find(|(id, ..)| *id == atlas.layer)
            .map(|(_, _, columns)| columns.clone())
            .unwrap_or_default();
        ui.horizontal(|ui| {
            let shown = (vectors.iter())
                .find(|(id, ..)| *id == atlas.layer)
                .map_or("A layer the map no longer has", |(_, name, _)| {
                    name.as_str()
                });
            let list = egui::ComboBox::from_id_salt("atlas layer")
                .selected_text(shown)
                .width(180.0)
                .show_ui(ui, |ui| {
                    for (id, name, _) in &vectors {
                        if ui.selectable_label(atlas.layer == *id, name).clicked()
                            && atlas.layer != *id
                        {
                            atlas.layer = *id;
                            atlas.order = None;
                        }
                    }
                });
            name_list(&list.response, "Layer of the atlas");
        });
        let mut wrong = None;
        ui.horizontal(|ui| {
            ui.label("Only where:");
            let state = &mut self.designer.settings;
            if state.only_typed.as_ref().is_some_and(|(place, _)| *place != chosen) {
                state.only_typed = None;
            }
            let (_, typed) = state.only_typed.get_or_insert_with(|| (chosen, atlas.only.clone().unwrap_or_default()));
            let edit = ui.add(
                egui::TextEdit::singleline(typed)
                    .char_limit(5000)
                    .hint_text("every feature")
                    .desired_width(150.0),
            );
            name_field(&edit, "Expression of the atlas", typed);
            let edit = edit.on_hover_text("An expression over the columns, as the panel \"Table\" takes it: height > 10 and kind = 'peak'");
            if edit.lost_focus() {
                let text = typed.trim().to_owned();
                if text.is_empty() || Expression::parse(&text).is_ok() {
                    atlas.only = (!text.is_empty()).then_some(text);
                    state.only_typed = None;
                }
            }
            if !edit.has_focus() {
                wrong = (state.only_typed.as_ref())
                    .filter(|(_, typed)| !typed.trim().is_empty())
                    .and_then(|(_, typed)| Expression::parse(typed.trim()).err());
                if wrong.is_none() {
                    state.only_typed = None;
                }
            }
        });
        if let Some(mistake) = wrong {
            let problem = format!("The expression is not used: it is wrong {mistake}.");
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        ui.horizontal(|ui| {
            ui.label("In the order of:");
            let shown = atlas.order.clone().unwrap_or_else(|| "The file".to_owned());
            let list = egui::ComboBox::from_id_salt("atlas order")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(atlas.order.is_none(), "The file")
                        .clicked()
                    {
                        atlas.order = None;
                    }
                    for column in &columns {
                        if ui
                            .selectable_label(atlas.order.as_ref() == Some(column), column)
                            .clicked()
                        {
                            atlas.order = Some(column.clone());
                        }
                    }
                });
            name_list(&list.response, "Order of the pages");
        });
        // On a line of its own: beside the list, it is wider than the column.
        if atlas.order.is_some() {
            ui.checkbox(&mut atlas.descending, "Highest first");
        }
        ui.horizontal(|ui| {
            ui.label("Other features:");
            let list = egui::ComboBox::from_id_salt("atlas others")
                .selected_text(others_name(atlas.others))
                .show_ui(ui, |ui| {
                    for others in Others::ALL {
                        ui.selectable_value(&mut atlas.others, others, others_name(others));
                    }
                });
            name_list(&list.response, "Other features of the layer");
        });
        let atlas_state = &self.designer.atlas;
        match atlas_state.shown() {
            Some(Ok(pages)) => {
                let without = match pages.without_place {
                    0 => String::new(),
                    1 => " One feature it chose has no place, and no page.".to_owned(),
                    count => format!(" {count} features it chose have no place, and no page."),
                };
                let count = match pages.len() {
                    0 => "No pages: no feature with a place was chosen.".to_owned(),
                    1 => "1 page.".to_owned(),
                    count => format!("{count} pages."),
                };
                small(ui, format!("{count}{without}"));
            }
            Some(Err(problem)) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("No pages: {problem}."));
            }
            None => small(ui, "The pages are being worked out."),
        }
        if !has_follower {
            small(
                ui,
                "No map follows the feature of each page yet: a map's settings have \"Follows the feature\".",
            );
        }
    }

    fn show_item_settings(&mut self, ui: &mut Ui, place: usize, frame: Option<&eframe::Frame>) {
        let chosen = self.designer.chosen;
        let maps: Vec<String> = (self.layouts[chosen].items.iter())
            .filter_map(|item| match &item.content {
                ItemContent::Map(map) => Some(map.name.clone()),
                _ => None,
            })
            .collect();
        let item_count = self.layouts[chosen].items.len();
        let title = item_name(&self.layouts[chosen].items[place].content);
        ui.strong(title);
        // Its place on the page, and its order.
        {
            let item = &mut self.layouts[chosen].items[place];
            let reach = -(PAGE_SIDES.end() * 2.0)..=PAGE_SIDES.end() * 2.0;
            egui::Grid::new("place of the item")
                .num_columns(4)
                .show(ui, |ui| {
                    millimetres(ui, "Left", &mut item.x, reach.clone());
                    millimetres(ui, "Top", &mut item.y, reach.clone());
                    ui.end_row();
                    millimetres(ui, "Width", &mut item.width, 1.0..=*reach.end());
                    millimetres(ui, "Height", &mut item.height, 1.0..=*reach.end());
                    ui.end_row();
                });
        }
        ui.horizontal_wrapped(|ui| {
            let layout = &mut self.layouts[chosen];
            let mut to = None;
            if ui
                .add_enabled(place + 1 < item_count, egui::Button::new("Forward"))
                .on_hover_text("Over the item above it")
                .clicked()
            {
                to = Some(place + 1);
            }
            if ui
                .add_enabled(place > 0, egui::Button::new("Back"))
                .on_hover_text("Under the item below it")
                .clicked()
            {
                to = Some(place - 1);
            }
            if ui
                .add_enabled(place + 1 < item_count, egui::Button::new("To the top"))
                .clicked()
            {
                to = Some(item_count - 1);
            }
            if ui
                .add_enabled(place > 0, egui::Button::new("To the bottom"))
                .clicked()
            {
                to = Some(0);
            }
            if let Some(to) = to {
                let item = layout.items.remove(place);
                layout.items.insert(to, item);
                self.designer.item = Some(to);
            }
        });
        let Some(place) = self.designer.item else {
            return;
        };
        ui.horizontal(|ui| {
            if ui.button("Delete item").on_hover_text("Take it away (Delete). A map takes its legends, scale bars and north arrows with it.").clicked() {
                self.layouts[chosen].remove_item(place);
                self.designer.item = None;
            }
        });
        let Some(place) = self.designer.item else {
            return;
        };
        // Its frame and background.
        {
            let item = &mut self.layouts[chosen].items[place];
            ui.horizontal(|ui| {
                let mut has = item.frame.is_some();
                if ui
                    .checkbox(&mut has, "Frame")
                    .on_hover_text("A line around it")
                    .changed()
                {
                    item.frame = has.then(Frame::default);
                }
                if let Some(frame) = &mut item.frame {
                    let drag = egui::DragValue::new(&mut frame.width)
                        .range(FRAME_WIDTHS)
                        .speed(0.1)
                        .suffix(" pt");
                    name(&ui.add(drag), "Width of the frame");
                    colour(ui, "Colour of the frame", &mut frame.colour);
                }
            });
            ui.horizontal(|ui| {
                let mut has = item.background.is_some();
                if ui
                    .checkbox(&mut has, "Background")
                    .on_hover_text("A colour under what it shows")
                    .changed()
                {
                    item.background = has.then_some([255, 255, 255, 255]);
                }
                if let Some(background) = &mut item.background {
                    colour(ui, "Colour of the background", background);
                }
            });
        }
        ui.separator();
        let is_map = matches!(
            self.layouts[chosen].items[place].content,
            ItemContent::Map(_)
        );
        match is_map {
            true => self.show_map_item_settings(ui, place),
            false => self.show_other_settings(ui, place, &maps, frame),
        }
        if let Some(preview) = self.designer.previews.last_of(place) {
            for note in &preview.notes {
                small(ui, format!("{}.", sentence(note)));
            }
            if let Some(problem) = &preview.problem {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("{}.", sentence(problem)),
                );
            }
        }
    }

    fn show_map_item_settings(&mut self, ui: &mut Ui, place: usize) {
        let chosen = self.designer.chosen;
        let themes: Vec<String> = self
            .map
            .themes()
            .iter()
            .map(|theme| theme.name.clone())
            .collect();
        let bookmarks: Vec<String> = self
            .bookmarks
            .iter()
            .map(|bookmark| bookmark.name.clone())
            .collect();
        let has_atlas = self.layouts[chosen].atlas.is_some();
        let others: Vec<String> = (self.layouts[chosen].items.iter().enumerate())
            .filter(|(other, _)| *other != place)
            .filter_map(|(_, item)| match &item.content {
                ItemContent::Map(map) => Some(map.name.clone()),
                _ => None,
            })
            .collect();
        let (first, second) = self.views_in_order();
        let place_of = |view: &super::super::MapView| view.view.map(|it| it.area(view.canvas));
        let views = [place_of(first), second.and_then(place_of)];
        let has_second = second.is_some();
        let crs = self.map.crs().cloned();
        let ItemContent::Map(map) = &self.layouts[chosen].items[place].content else {
            return;
        };
        let old_name = map.name.clone();
        // Its name, which others name it by.
        let state = &mut self.designer.settings;
        let typed = match &mut state.name_typed {
            Some((typed_for, typed)) if *typed_for == place => typed,
            other => {
                *other = Some((place, old_name.clone()));
                &mut other.as_mut().expect("set above").1
            }
        };
        let mut renamed = None;
        ui.horizontal(|ui| {
            ui.label("Name:");
            let edit = ui.add(
                egui::TextEdit::singleline(typed)
                    .char_limit(200)
                    .desired_width(140.0),
            );
            name_field(&edit, "Name of the map", typed);
            if edit.lost_focus() {
                renamed = Some(typed.trim().to_owned());
            }
        });
        if let Some(new) = renamed {
            let layout = &mut self.layouts[chosen];
            let is_free = layout.map_item(&new).is_none();
            if !new.is_empty() && new != old_name && is_free {
                layout.rename_map(&old_name, &new);
            }
            self.designer.settings.name_typed = None;
        }
        let ItemContent::Map(map) = &mut self.layouts[chosen].items[place].content else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Shows:");
            let shown = match &map.place {
                MapPlace::View(view) => format!("View {view}"),
                MapPlace::Bookmark(name) => format!("The bookmark {name}"),
                MapPlace::Area { .. } => "A place of its own".to_owned(),
            };
            let list = egui::ComboBox::from_id_salt("map place")
                .selected_text(shown)
                .width(160.0)
                .show_ui(ui, |ui| {
                    for view in 1..=2u8 {
                        if view == 2 && !has_second && map.place != MapPlace::View(2) {
                            continue;
                        }
                        let text = format!("View {view}");
                        let entry = ui.selectable_label(map.place == MapPlace::View(view), text);
                        if entry
                            .on_hover_text(
                                "As the view shows the map, and with its map theme, also in 3D",
                            )
                            .clicked()
                        {
                            map.place = MapPlace::View(view);
                        }
                    }
                    for bookmark in &bookmarks {
                        let is = map.place == MapPlace::Bookmark(bookmark.clone());
                        if ui
                            .selectable_label(is, format!("The bookmark {bookmark}"))
                            .clicked()
                        {
                            map.place = MapPlace::Bookmark(bookmark.clone());
                        }
                    }
                });
            name_list(&list.response, "What the map shows");
        });
        ui.horizontal_wrapped(|ui| {
            for (number, area) in views.iter().enumerate() {
                let Some(area) = area else {
                    continue;
                };
                let text = format!("Take the place of view {}", number + 1);
                let hint =
                    "Show what the view shows now, as a place of its own that stays where it is";
                if ui.button(text).on_hover_text(hint).clicked() {
                    map.place = MapPlace::Area {
                        west: area.west,
                        south: area.south,
                        east: area.east,
                        north: area.north,
                    };
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Theme:");
            let shown = map
                .theme
                .clone()
                .unwrap_or_else(|| "That of the view".to_owned());
            let list = egui::ComboBox::from_id_salt("map theme")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(map.theme.is_none(), "That of the view")
                        .clicked()
                    {
                        map.theme = None;
                    }
                    for theme in &themes {
                        if ui
                            .selectable_label(map.theme.as_ref() == Some(theme), theme)
                            .clicked()
                        {
                            map.theme = Some(theme.clone());
                        }
                    }
                });
            name_list(&list.response, "Theme of the map");
        });
        ui.horizontal(|ui| {
            let mut has_scale = map.scale.is_some();
            let check = ui.checkbox(&mut has_scale, "At a scale of 1:");
            let hint = "How many times smaller than the earth the map is at its middle; else its place fills it";
            if check.on_hover_text(hint).changed() {
                map.scale = has_scale.then_some(25_000.0);
            }
            match &mut map.scale {
                Some(scale) => {
                    let speed = *scale * 0.005;
                    let drag = egui::DragValue::new(scale).range(1.0..=1e9).speed(speed).max_decimals(0);
                    name(&ui.add(drag), "Scale of the map");
                }
                None => _ = ui.weak("its place fills it"),
            }
        });
        // In an atlas, the feature of each page.
        let mut follows = map.follows.is_some();
        let mut now_follows = false;
        ui.horizontal(|ui| {
            let can = has_atlas || follows;
            let check = ui.add_enabled(can, egui::Checkbox::new(&mut follows, "Follows the feature"));
            let check = match can {
                true => check.on_hover_text("Shows the feature of each page of the atlas, with room around it. One map at most"),
                false => check.on_disabled_hover_text("For a layout with an atlas, which the page's settings give it"),
            };
            if check.changed() {
                map.follows = follows.then_some(USUAL_MARGIN);
                now_follows = follows;
            }
            if let Some(margin) = &mut map.follows {
                let drag = egui::DragValue::new(margin)
                    .range(MARGINS)
                    .speed(0.5)
                    .max_decimals(0)
                    .suffix(" % around it");
                name(&ui.add(drag), "Room around the feature");
            }
        });
        if map.follows.is_some() && !has_atlas {
            small(ui, "The layout has no atlas: it shows its own place.");
        }
        // Where another map lies.
        ui.horizontal(|ui| {
            let mut has_marks = map.marks.is_some();
            let can = !others.is_empty() || has_marks;
            let check = ui.add_enabled(can, egui::Checkbox::new(&mut has_marks, "Marks where"));
            let check = match can {
                true => check.on_hover_text(
                    "Draws the rectangle that another map shows, so that this one locates it",
                ),
                false => check.on_disabled_hover_text("Add another map first"),
            };
            if check.changed() {
                map.marks = has_marks.then(|| Marks::of(&others[0]));
            }
            if let Some(marks) = &mut map.marks {
                let list = egui::ComboBox::from_id_salt("marked map")
                    .selected_text(marks.map.as_str())
                    .show_ui(ui, |ui| {
                        for other in &others {
                            if ui.selectable_label(&marks.map == other, other).clicked() {
                                marks.map = other.clone();
                            }
                        }
                    });
                name_list(&list.response, "Map it marks");
                ui.label("lies");
            }
        });
        if let Some(marks) = &mut map.marks {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                let drag = egui::DragValue::new(&mut marks.width)
                    .range(FRAME_WIDTHS)
                    .speed(0.1)
                    .suffix(" pt");
                name(&ui.add(drag), "Width of the marks");
                colour(ui, "Colour of the marks", &mut marks.colour);
            });
        }
        let mut has_grid = map.grid.is_some();
        let check = ui.checkbox(&mut has_grid, "Grid");
        if check
            .on_hover_text(
                "Lines of equal coordinates, with the coordinates along the left and bottom edges",
            )
            .changed()
        {
            map.grid = has_grid.then(geotiffy_core::Grid::default);
        }
        if let Some(grid) = &mut map.grid {
            let state = &mut self.designer.settings;
            let in_degrees = match grid.epsg {
                None => crs.as_ref().is_some_and(Crs::is_geographic),
                Some(DEGREES) => true,
                Some(code) => match state.in_degrees {
                    Some((known, is)) if known == code => is,
                    _ => {
                        let is = Crs::from_epsg(code).is_ok_and(|crs| crs.is_geographic());
                        state.in_degrees = Some((code, is));
                        is
                    }
                },
            };
            ui.indent("grid of the map", |ui| {
                grid_settings(ui, grid, &mut state.grid_code, None, in_degrees)
            });
        }
        // One map follows at most.
        if now_follows {
            for (other, item) in self.layouts[chosen].items.iter_mut().enumerate() {
                if let ItemContent::Map(map) = &mut item.content
                    && other != place
                {
                    map.follows = None;
                }
            }
        }
        ui.add_space(4.0);
        let hint = "Drag inside the map to move what it shows, and turn the wheel over it to show more or less";
        ui.checkbox(&mut self.designer.moving_map, "Move the map")
            .on_hover_text(hint);
        if self.designer.moving_map {
            small(
                ui,
                "A drag inside the chosen map moves what it shows, which becomes a place of its own; the wheel over it shows more or less of it.",
            );
        }
    }

    fn show_other_settings(
        &mut self,
        ui: &mut Ui,
        place: usize,
        maps: &[String],
        frame: Option<&eframe::Frame>,
    ) {
        let chosen = self.designer.chosen;
        let columns = self.atlas_columns();
        let layers: Vec<(geotiffy_core::LayerId, String)> = (self.map.layers().iter())
            .map(|layer| (layer.id(), layer.name.clone()))
            .collect();
        let mut pick = false;
        let item = &mut self.layouts[chosen].items[place];
        let map_list = |ui: &mut Ui, label: &str, map: &mut String| {
            ui.horizontal(|ui| {
                ui.label("Of:");
                let list = egui::ComboBox::from_id_salt(label)
                    .selected_text(map.as_str())
                    .show_ui(ui, |ui| {
                        for name in maps {
                            if ui.selectable_label(map == name, name).clicked() {
                                *map = name.clone();
                            }
                        }
                    });
                name_list(&list.response, label);
            });
        };
        match &mut item.content {
            ItemContent::Map(_) => {}
            ItemContent::Legend(legend) => {
                map_list(ui, "Map of the legend", &mut legend.map);
                ui.horizontal(|ui| {
                    ui.label("Title:");
                    let edit =
                        ui.add(egui::TextEdit::singleline(&mut legend.title).char_limit(200));
                    name_field(&edit, "Title of the legend", &legend.title);
                });
                ui.horizontal(|ui| {
                    ui.label("Columns:");
                    let drag = egui::DragValue::new(&mut legend.columns).range(1..=MOST_COLUMNS);
                    name(&ui.add(drag), "Columns of the legend");
                });
                ui.label("Layers:");
                for (id, layer) in &layers {
                    let mut is_listed = !legend.left_out.contains(id);
                    let check = ui.checkbox(&mut is_listed, layer);
                    check.widget_info(|| {
                        let label = format!("{layer} in the legend");
                        egui::WidgetInfo::selected(egui::Role::CheckBox, true, is_listed, label)
                    });
                    if check.changed() {
                        match is_listed {
                            true => legend.left_out.retain(|other| other != id),
                            false => legend.left_out.push(*id),
                        }
                    }
                }
                small(ui, "Those its map shows, as it shows them.");
            }
            ItemContent::ScaleBar(bar) => {
                map_list(ui, "Map of the scale bar", &mut bar.map);
                ui.horizontal(|ui| {
                    ui.label("Units:");
                    let list = egui::ComboBox::from_id_salt("bar units")
                        .selected_text(sentence(bar.units.name()))
                        .show_ui(ui, |ui| {
                            for units in [Units::Metric, Units::Imperial, Units::Nautical] {
                                ui.selectable_value(&mut bar.units, units, sentence(units.name()));
                            }
                        });
                    name_list(&list.response, "Units of the scale bar");
                });
            }
            ItemContent::NorthArrow(arrow) => {
                map_list(ui, "Map of the north arrow", &mut arrow.map);
                ui.horizontal(|ui| {
                    ui.label("To:");
                    let list = egui::ComboBox::from_id_salt("arrow north")
                        .selected_text(north_name(arrow.north))
                        .show_ui(ui, |ui| {
                            for north in [North::True, North::Grid] {
                                ui.selectable_value(&mut arrow.north, north, north_name(north));
                            }
                        });
                    name_list(&list.response, "North of the arrow");
                });
            }
            ItemContent::Text(text) => {
                let edit = ui.add(
                    egui::TextEdit::multiline(&mut text.text)
                        .desired_rows(3)
                        .char_limit(5000),
                );
                name_field(&edit, "Text", &text.text);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Add:");
                    for (field, hint) in [
                        ("{date}", "The date it is printed on"),
                        ("{project}", "The name of the project's file"),
                        ("{scale}", "The scale of its map"),
                        ("{crs}", "The coordinate system of its map"),
                    ] {
                        if ui.small_button(field).on_hover_text(hint).clicked() {
                            text.text.push_str(field);
                        }
                    }
                    if let Some(columns) = &columns {
                        for (field, hint) in [
                            ("{page}", "The number of the page of the atlas"),
                            ("{pages}", "How many pages the atlas has"),
                        ] {
                            if ui.small_button(field).on_hover_text(hint).clicked() {
                                text.text.push_str(field);
                            }
                        }
                        for column in columns {
                            let field = format!("{{feature.{column}}}");
                            let hint = format!("What the feature of the page holds in {column}");
                            if ui.small_button(&field).on_hover_text(hint).clicked() {
                                text.text.push_str(&field);
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Size:");
                    let drag = egui::DragValue::new(&mut text.size)
                        .range(TEXT_SIZES)
                        .speed(0.2)
                        .suffix(" pt");
                    name(&ui.add(drag), "Size of the text");
                    colour(ui, "Colour of the text", &mut text.colour);
                });
                ui.horizontal(|ui| {
                    ui.label("Lines:");
                    for (align, label) in [
                        (Align::Left, "Left"),
                        (Align::Centre, "Centre"),
                        (Align::Right, "Right"),
                    ] {
                        ui.selectable_value(&mut text.align, align, label);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Scale and system of:");
                    let shown = text
                        .map
                        .clone()
                        .unwrap_or_else(|| "The first map".to_owned());
                    let list = egui::ComboBox::from_id_salt("text map")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(text.map.is_none(), "The first map")
                                .clicked()
                            {
                                text.map = None;
                            }
                            for name in maps {
                                if ui
                                    .selectable_label(text.map.as_ref() == Some(name), name)
                                    .clicked()
                                {
                                    text.map = Some(name.clone());
                                }
                            }
                        });
                    name_list(&list.response, "Map of the text");
                });
            }
            ItemContent::Picture(picture) => {
                ui.label(picture.file.display().to_string());
                pick = ui
                    .button("Another picture…")
                    .on_hover_text("A PNG or JPEG file")
                    .clicked();
            }
        }
        if pick {
            let context = ui.ctx().clone();
            self.pick_picture(Some(place), &context, frame);
        }
    }
}
