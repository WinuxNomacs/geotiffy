//! The panel with the layers, and the window to choose the coordinate system of the map in.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, Color32, DragAndDrop, Id, RichText, Ui};
use geotiffy_core::{
    Area, Crs, GroupId, HeightModel, HeightsFrom, LayerData, LayerId, Listed, LiveOf, Map,
    MissingLook, MoveTo, Part, PrintLayout, RasterInfo, RowAt, Scales, Shade, Style, Table,
    VectorInfo, VectorStyle, number_text,
};

use super::basemaps::{self, Basemaps};
use super::editing::{Editor, Step};
use super::feature_editing::FeatureStep;
use super::ground::Ground;
use super::jobs::Build;
use super::making::Maker;
use super::panels::{name, name_field};
use super::polygon_choice::PolygonLayer;
use super::shaping::Recipe;
use super::status::three_digits;
use super::vectors::VectorShown;
use super::{Overviews, Shown, legend};

/// What the polygons of a file are for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PolygonsFor {
    /// To keep only what is inside.
    File(Maker),
    Summing,
    Editing,
}

/// What the user asked for. Done once the panels are drawn.
pub enum Action {
    /// Asks for files to put on the map.
    OpenFiles,
    StartJob(super::guide::SurveyJob),
    /// What the heights of a layer count from, which its file does not say.
    SayHeights(LayerId, HeightsFrom),
    /// Gets models of the sea that are not on this computer.
    DownloadModels(Vec<&'static HeightModel>),
    ZoomTo(LayerId),
    ActualSize(LayerId),
    AboutFile(LayerId),
    Remove(LayerId),
    /// Moves a layer or a group in the list of layers.
    MoveRow(Listed, MoveTo),
    /// Takes a group away and leaves what was inside it in its place.
    Ungroup(GroupId),
    /// Takes a group away with its layers.
    RemoveGroup(GroupId),
    /// Shows the map as a map theme keeps it.
    UseTheme(String),
    Reload(LayerId),
    BuildAgain(LayerId),
    StopBuilding,
    ChooseCrs,
    UseCrs(Crs),
    GiveUpOpening,
    /// Opens the panel with the style of a layer.
    ShowStyle(LayerId),
    ChangeStyle(LayerId, Box<Style>),
    ChangeVectorStyle(LayerId, Box<VectorStyle>),
    /// Gives a layer a style that was made for another one.
    UseStyle(LayerId, Box<Style>),
    /// Writes the style beside the file, which opens with it from then on.
    SaveStyle(LayerId),
    SaveStyleAs(LayerId),
    LoadStyle(LayerId),
    /// Gives a layer the style that suits its file, as if nothing had been chosen.
    FirstStyle(LayerId),
    /// Opens the panel to change a layer in.
    ShowEditor(LayerId),
    /// Changes a layer, takes that back or saves it.
    Edit(LayerId, Step),
    /// Asks where to write a new file with the edits of a layer.
    SaveEditsAs(LayerId),
    /// Opens the panel to make a new file from a layer.
    ShowExport(LayerId),
    /// Opens the panel with the features of a vector layer as rows.
    ShowTable(LayerId),
    /// Begins to edit the values and columns of the features of a vector layer, in the panel "Table".
    StartEditingFeatures(LayerId),
    /// Stops editing them, once nothing would be lost with it.
    StopEditingFeatures(LayerId),
    /// Changes the features of a vector layer, takes that back or saves it.
    EditFeatures(LayerId, FeatureStep),
    /// Shows the selected features of a layer whole.
    ZoomToSelected(LayerId),
    /// Shows the water of the tool "Fill with water" whole.
    ZoomToWater,
    /// Asks where to save the features of a layer as a new file: all, or only the selected ones.
    SaveFeatures(LayerId, bool),
    /// Asks for a table to join features to by a column, for the shape tools.
    ChooseTable,
    /// Writes the file that a panel describes.
    Write(Maker),
    /// Writes the marks that the job "Clean to bare ground" describes, to a file that is only kept until the window closes.
    FindNotGround,
    /// Saves the ponds of the job "Find standing water", as they are now.
    SavePonds,
    /// Asks where to keep the findings, for the panel "Findings".
    NewFindings,
    /// Asks for a file of findings to open.
    OpenFindings,
    /// Puts a finding into the list of the panel "Findings", whose place is in this coordinate system.
    AddFinding(Box<geotiffy_core::Finding>, Option<Crs>),
    /// Asks for photos, for the panel "Findings": of a visit, to be offered to the findings by their places, or for the chosen finding.
    AddPhotos(bool),
    /// Asks where to write the report of the findings, and their table.
    SaveFindingsReport,
    SaveFindingsTable,
    /// Asks where to save a photo of a finding with its marks, as a picture of its own.
    SaveMarkedPhoto(PathBuf),
    /// Moves the map so that a place of it is in sight, as near as it is now.
    GoTo((f64, f64)),
    /// Adds marks that a job has written for the user to correct.
    OpenMarks(std::path::PathBuf, Box<geotiffy_core::Style>),
    SetVisible(LayerId, bool),
    /// Adds a layer to the map that is worked out from others while it is drawn, with its name and the style that suits it.
    AddLive(Box<LiveOf>, String, Option<Box<Style>>),
    /// Keeps in the style of a layer that one of its bands plays a part of the light, which no other band plays then.
    KeepPart(LayerId, Part, usize),
    /// Has the heights of another layer light and darken the colours of a raster, or nothing.
    Shade(LayerId, Option<(LayerId, Shade)>),
    /// Opens the panel to look into the values of a layer.
    ShowAnalysis(LayerId),
    /// Asks where to save the shapes that a recipe makes from the features of a layer: all, or only the selected ones.
    MakeShapes(LayerId, Recipe, bool),
    /// Checks the shapes of the features of a layer: all, or only the selected ones.
    CheckShapes(LayerId, bool),
    /// Selects a feature of a layer, alone, and shows it whole.
    ShowFeature(LayerId, usize),
    /// Has the 3D view and the tools take their heights from this layer, or from one that Geotiffy finds.
    SayGround(Option<LayerId>),
    /// Puts two layers beside each other, the first one on the left.
    Compare(LayerId, LayerId),
    /// Opens the panel for charts, or closes it where a tool has none.
    ShowChart(bool),
    /// Has the next clicks on the map draw the line of a profile, or the outline of what is summed up.
    Draw,
    /// Closes the numbers that were summed up.
    CloseNumbers,
    /// Shows a part of the map, given in a coordinate system that may not be its own.
    ShowPlace(Area, Option<Crs>),
    /// Asks where to write a table. The name is only suggested, and the sources are never replaced.
    SaveTable {
        table: Box<Table>,
        name: String,
        sources: Vec<PathBuf>,
    },
    /// Asks for a file with polygons.
    ChoosePolygons(PolygonsFor),
    /// Reads the polygons of a layer of the map, which can have millions of corners.
    ReadPolygons(PolygonsFor, PolygonLayer),
    /// Asks for a file with new values for old ones.
    LoadTable,
    /// Finds the ranges of a layer again, in what the map shows now.
    LookAgain(LayerId),
    /// Asks for the file of a layer whose file is missing.
    FindFile(LayerId),
    /// Lets a listed service see which area is looked at, now and for later projects.
    AgreeToBasemap(String),
    /// Opens the window to add the service in that a layer of a project names.
    AddService(LayerId),
    /// Asks for the tiles of a basemap that failed again.
    TryBasemapAgain(LayerId),
    /// Asks where to write the depth of the water of a hollow, which becomes a layer.
    WriteDepths(std::sync::Arc<super::water::Filled>),
    /// Asks where to write what an eye sees, which becomes a layer.
    WriteSeen(
        std::sync::Arc<super::viewshed::Looked>,
        geotiffy_core::Sighting,
    ),
    /// Asks where to write the way of the water from a place, or what drains to one, which becomes a layer.
    WriteFlowFound(std::sync::Arc<super::flowing::Found>),
    /// Asks where to write a drawing of the sections.
    SaveSections(std::sync::Arc<super::sectioning::Found>),
    /// Asks where to write the report of the piles whose volumes were measured.
    /// Writes a page to a PDF file.
    SavePage(Box<geotiffy_core::PrintLayout>),
    /// Keeps a page as a layout, and shows it in the page "Layouts".
    OpenPage(Box<geotiffy_core::PrintLayout>),
    SaveReport(std::sync::Arc<dyn super::saving::Reporting>),
    /// Saves the outlines drawn on the map as a layer.
    SaveOutlines,
}

/// The layer or group whose name is being changed, and the new name.
pub type Renaming = Option<(Listed, String)>;

/// The map theme whose name is being changed, and the new name.
pub type ThemeRenaming = Option<(String, String)>;

/// How far the rows inside a group are moved to the right, for each group they are in.
const INDENT: f32 = 14.0;

/// The layer whose scales are being typed, and the closest and farthest as typed.
pub type ScalesTyped = Option<(LayerId, [String; 2])>;

/// The entry of a layer's menu that lists the other rasters.
const COMPARE: &str = "Compare with";

pub struct Panel<'a> {
    pub map: &'a mut Map,
    /// The layer that is worked on, whose row has the buttons of the panels.
    pub chosen: &'a mut Option<LayerId>,
    pub shown: &'a HashMap<LayerId, Shown>,
    pub ground: &'a Ground,
    pub vectors: &'a HashMap<LayerId, VectorShown>,
    pub basemaps: &'a Basemaps,
    pub building: Option<&'a Build>,
    pub editing: &'a Editor,
    /// Names of files: the one being opened, and those that are next.
    pub opening: Vec<String>,
    /// The styles of the layers that the map does not draw in their own one now.
    pub lent: Vec<(LayerId, Style)>,
    pub renaming: &'a mut Renaming,
    /// How many times smaller than the earth the map is shown now, if that is known.
    pub scale: Option<f64>,
    pub scales_typed: &'a mut ScalesTyped,
    /// Whether the map themes are listed above the layers.
    pub themes_open: &'a mut bool,
    pub theme_renaming: &'a mut ThemeRenaming,
    /// The themes that the views are drawn with.
    pub view_themes: Vec<&'a mut Option<String>>,
    /// The layouts, whose map items name themes.
    pub layouts: &'a mut Vec<PrintLayout>,
    pub actions: &'a mut Vec<Action>,
}

impl Panel<'_> {
    pub fn show(mut self, ui: &mut Ui) {
        if *self.themes_open {
            self.show_themes(ui);
            ui.separator();
        }
        for (index, file) in self.opening.iter().enumerate() {
            if index > 0 {
                ui.weak(format!("Next: {file}"));
                continue;
            }
            ui.horizontal(|ui| {
                ui.spinner();
                if ui.small_button("Stop").clicked() {
                    self.actions.push(Action::GiveUpOpening);
                }
                ui.add(egui::Label::new(format!("Opening {file}")).truncate());
            });
        }
        let rows: Vec<RowAt> = self.map.rows().to_vec();
        if rows.is_empty() {
            if self.opening.is_empty() {
                ui.weak("No layers yet.");
            }
            return;
        }
        // The depth of a folded group, whose rows are not shown.
        let mut folded: Option<usize> = None;
        for (place, at) in rows.iter().enumerate() {
            if folded.is_some_and(|depth| at.depth > depth) {
                continue;
            }
            folded = None;
            if place > 0 {
                ui.separator();
            }
            let mut show = |ui: &mut Ui| match at.row {
                Listed::Layer(id) => self.row(ui, id),
                Listed::Group(id) => self.group_row(ui, id),
            };
            let row = ui.push_id(at.row, |ui| match at.depth {
                0 => show(ui),
                depth => {
                    ui.horizontal_top(|ui| {
                        ui.add_space(INDENT * depth.min(8) as f32);
                        ui.vertical(show);
                    });
                }
            });
            if let Listed::Group(id) = at.row
                && self.map.group(id).is_some_and(|group| !group.is_open)
            {
                folded = Some(at.depth);
            }
            self.accept_dropped(ui, &row.response, *at);
        }
        self.accept_at_bottom(ui);
    }

    /// The map themes: each brings back which layers and groups are shown, with their opacities and styles.
    fn show_themes(&mut self, ui: &mut Ui) {
        ui.strong("Map themes");
        let in_use = self.map.theme_in_use().map(str::to_owned);
        let names: Vec<String> = (self.map.themes().iter())
            .map(|theme| theme.name.clone())
            .collect();
        if names.is_empty() {
            let text = "None yet. A theme keeps which layers and groups are shown, with their opacity and style.";
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        }
        for theme in names {
            ui.horizontal(|ui| {
                if let Some((_, text)) = self
                    .theme_renaming
                    .as_mut()
                    .filter(|(old, _)| *old == theme)
                {
                    let edit = egui::TextEdit::singleline(text).id(Id::unique(("theme", &theme)));
                    let edit = ui.add(edit);
                    name_field(&edit, &format!("New name of {theme}"), text);
                    if edit.lost_focus() {
                        let is_given_up = ui.input(|input| input.key_pressed(egui::Key::Escape));
                        let new = text.trim().to_owned();
                        if !is_given_up
                            && !new.is_empty()
                            && self.map.rename_theme(&theme, new.clone())
                        {
                            // The views drawn with it follow it, and the map items of the layouts.
                            for view_theme in &mut self.view_themes {
                                if view_theme.as_ref() == Some(&theme) {
                                    **view_theme = Some(new.clone());
                                }
                            }
                            for layout in self.layouts.iter_mut() {
                                layout.rename_theme(&theme, &new);
                            }
                        }
                        *self.theme_renaming = None;
                    } else if !edit.has_focus() {
                        edit.request_focus();
                    }
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let menu = ui.menu_button("...", |ui| {
                        let update = ui
                            .button("Update")
                            .on_hover_text("Keeps in it the map as it looks now");
                        if update.clicked() {
                            self.map.save_theme(theme.clone());
                            ui.close();
                        }
                        if ui.button("Rename").clicked() {
                            *self.theme_renaming = Some((theme.clone(), theme.clone()));
                            ui.close();
                        }
                        if ui.button("Delete").clicked() {
                            self.map.remove_theme(&theme);
                            // The views drawn with it show the map as it is.
                            for view_theme in &mut self.view_themes {
                                if view_theme.as_ref() == Some(&theme) {
                                    **view_theme = None;
                                }
                            }
                            ui.close();
                        }
                    });
                    name(&menu.response, &format!("More for the theme {theme}"));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let is_in_use = in_use.as_ref() == Some(&theme);
                        let chosen = ui.selectable_label(is_in_use, &theme);
                        chosen.widget_info(|| {
                            let label = format!("Theme {theme}");
                            egui::WidgetInfo::selected(egui::Role::Button, true, is_in_use, label)
                        });
                        if chosen
                            .on_hover_text("Shows the map as the theme keeps it")
                            .clicked()
                        {
                            self.actions.push(Action::UseTheme(theme.clone()));
                        }
                    });
                });
            });
        }
        ui.horizontal(|ui| {
            let new = ui.button("New theme").on_hover_text(
                "Keeps which layers and groups are shown now, with their opacity and style",
            );
            if new.clicked() {
                let name = self.map.new_theme_name();
                self.map.save_theme(name.clone());
                *self.theme_renaming = Some((name.clone(), name));
            }
            if ui.button("Done").clicked() {
                *self.themes_open = false;
                *self.theme_renaming = None;
            }
        });
    }

    /// A group: what it is called, whether it is shown, and whether its rows are.
    fn group_row(&mut self, ui: &mut Ui, id: GroupId) {
        let row = Listed::Group(id);
        let up = self.map.step_to(row, true);
        let down = self.map.step_to(row, false);
        let layers = self.map.layers_in(id).len();
        let Some(group) = self.map.group(id) else {
            return;
        };
        let (mut is_visible, is_open) = (group.is_visible(), group.is_open);
        let mut group_name = group.name.clone();
        ui.horizontal(|ui| {
            let handle = Id::unique(("handle", row));
            let dragged = ui.dnd_drag_source(handle, row, show_handle).response;
            name(&dragged, &format!("Drag {group_name}"));
            dragged.on_hover_text("Drag to change the order");
            let fold = show_fold(ui, is_open);
            let fold_text = match is_open {
                true => "Fold",
                false => "Open",
            };
            name(&fold, &format!("{fold_text} {group_name}"));
            if fold.clicked()
                && let Some(group) = self.map.group_mut(id)
            {
                group.is_open = !is_open;
            }
            let label = format!("Show {group_name}");
            let check = ui.checkbox(&mut is_visible, "");
            check.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, is_visible, &label)
            });
            if check.changed() {
                self.map.show_group(id, is_visible);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let menu = ui.menu_button("...", |ui| {
                    for (text, to) in [("Move up", up), ("Move down", down)] {
                        if ui
                            .add_enabled(to.is_some(), egui::Button::new(text))
                            .clicked()
                        {
                            self.actions.extend(to.map(|to| Action::MoveRow(row, to)));
                            ui.close();
                        }
                    }
                    if ui.button("Rename").clicked() {
                        *self.renaming = Some((row, group_name.clone()));
                        ui.close();
                    }
                    let ungroup = ui
                        .button("Ungroup")
                        .on_hover_text("Takes the group away and leaves its layers in its place");
                    if ungroup.clicked() {
                        self.actions.push(Action::Ungroup(id));
                        ui.close();
                    }
                    if ui.button("Remove with its layers").clicked() {
                        self.actions.push(Action::RemoveGroup(id));
                        ui.close();
                    }
                });
                name(&menu.response, &format!("More for {group_name}"));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    show_name(ui, row, &mut group_name, self.renaming, None);
                });
            });
        });
        if let Some(group) = self.map.group_mut(id) {
            group.name = group_name;
        }
        let text = match layers {
            0 => "No layers yet: drag them here".to_owned(),
            1 => "1 layer".to_owned(),
            count => format!("{count} layers"),
        };
        if layers == 0 || !is_open {
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        }
    }

    fn row(&mut self, ui: &mut Ui, id: LayerId) {
        let row = Listed::Layer(id);
        let up = self.map.step_to(row, true);
        let down = self.map.step_to(row, false);
        let crs = match basemaps::is_bare(self.map) {
            true => self.map.crs().or(basemaps::mercator()).cloned(),
            false => self.map.crs().cloned(),
        };
        let others = self.map.layers().iter().filter(|layer| layer.id() != id);
        let others = others.filter(|layer| matches!(layer.data, LayerData::Raster(_)));
        let others: Vec<_> = others.map(|it| (it.id(), it.name.clone())).collect();
        let Some(layer) = self.map.layer_mut(id) else {
            return;
        };
        let is_missing = matches!(layer.data, LayerData::Missing(_));
        let is_raster = matches!(layer.data, LayerData::Raster(_));
        let is_vector = matches!(layer.data, LayerData::Vector(_));
        let is_live = matches!(&layer.data, LayerData::Raster(raster) if raster.live.is_some());
        ui.horizontal(|ui| {
            let handle = Id::unique(("handle", row));
            let dragged = ui.dnd_drag_source(handle, row, show_handle).response;
            name(&dragged, &format!("Drag {}", layer.name));
            dragged.on_hover_text("Drag to change the order");
            let label = format!("Show {}", layer.name);
            let check = ui.checkbox(&mut layer.is_visible, "");
            check.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, layer.is_visible, &label)
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let menu = ui.menu_button("...", |ui| {
                    let any_file = is_raster || is_vector;
                    let has_own_file = is_raster && !is_live;
                    let entries = [
                        (is_missing, "Find the file", Some(Action::FindFile(id))),
                        (any_file, "Zoom to layer", Some(Action::ZoomTo(id))),
                        (is_raster, "Actual size", Some(Action::ActualSize(id))),
                        (is_raster, COMPARE, None),
                        (true, "Move up", up.map(|to| Action::MoveRow(row, to))),
                        (true, "Move down", down.map(|to| Action::MoveRow(row, to))),
                        (has_own_file, "About this file", Some(Action::AboutFile(id))),
                        (is_vector, "Save as", Some(Action::SaveFeatures(id, false))),
                        (any_file, "Reload", Some(Action::Reload(id))),
                        (true, "Remove from the map", Some(Action::Remove(id))),
                    ];
                    for (is_offered, text, action) in entries {
                        if !is_offered {
                            continue;
                        }
                        if text == COMPARE {
                            ui.add_enabled_ui(!others.is_empty(), |ui| {
                                ui.menu_button(COMPARE, |ui| {
                                    for (other, name) in &others {
                                        if ui.button(name).clicked() {
                                            self.actions.push(Action::Compare(id, *other));
                                            ui.close();
                                        }
                                    }
                                });
                            });
                            continue;
                        }
                        let button = egui::Button::new(text);
                        if ui.add_enabled(action.is_some(), button).clicked() {
                            self.actions.extend(action);
                            ui.close();
                        }
                    }
                    if is_raster {
                        let is_said = self.ground.said() == Some(id);
                        let is_ground = self.ground.layer() == Some(id);
                        let (text, said) = match (is_said, is_ground) {
                            (true, _) => ("Find the ground again", None),
                            (false, true) => ("Keep as the ground", Some(id)),
                            (false, false) => ("Use as the ground", Some(id)),
                        };
                        let hint = match is_said || is_ground {
                            true => "The 3D view and the tools take their heights from this layer",
                            false => {
                                "The 3D view and the tools then take their heights from this layer"
                            }
                        };
                        if ui.button(text).on_hover_text(hint).clicked() {
                            self.actions.push(Action::SayGround(said));
                            ui.close();
                        }
                    }
                    if ui.button("Rename").clicked() {
                        *self.renaming = Some((row, layer.name.clone()));
                        ui.close();
                    }
                    let text = |end: Option<f64>| end.map(number_text).unwrap_or_default();
                    let scales = ui
                        .button("Scales")
                        .on_hover_text("The scales the layer is drawn at");
                    if scales.clicked() {
                        let ends = [text(layer.scales.closest), text(layer.scales.farthest)];
                        *self.scales_typed = Some((id, ends));
                        ui.close();
                    }
                });
                name(&menu.response, &format!("More for {}", layer.name));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let is_chosen = Some(*self.chosen == Some(id));
                    if show_name(ui, row, &mut layer.name, self.renaming, is_chosen) {
                        *self.chosen = Some(id);
                    }
                });
            });
        });
        if *self.chosen == Some(id) && (is_raster || is_vector) {
            // What works on pixels is not offered for points, lines and polygons.
            let last = match (is_vector, is_live) {
                (true, _) => ("Table", Action::ShowTable(id)),
                (_, true) => ("Make a file", Action::ShowExport(id)),
                _ => ("Export", Action::ShowExport(id)),
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (text, action) in [
                    ("Style", Action::ShowStyle(id)),
                    ("Analyse", Action::ShowAnalysis(id)),
                    ("Edit", Action::ShowEditor(id)),
                    last,
                ] {
                    let button = ui.button(text);
                    // The panels have the same titles.
                    self::name(&button, &format!("{text} of {}", layer.name));
                    if button.clicked() {
                        self.actions.push(action);
                    }
                }
            });
        }
        if self
            .scales_typed
            .as_ref()
            .is_some_and(|(typed, _)| *typed == id)
        {
            show_scales(ui, &mut layer.scales, self.scale, self.scales_typed);
        }
        if layer.is_in_hidden_group() {
            let text = RichText::new("Not drawn: its group is hidden")
                .weak()
                .small();
            ui.add(egui::Label::new(text).wrap());
        } else if !layer.scales.contains(self.scale) {
            let text = format!(
                "Not drawn at this scale: only {}",
                scales_text(layer.scales)
            );
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        }
        let mut percent = layer.opacity * 100.0;
        let slider = egui::Slider::new(&mut percent, 0.0..=100.0)
            .suffix(" %")
            .fixed_decimals(0)
            .text("Opacity");
        if ui.add(slider).changed() {
            layer.opacity = percent / 100.0;
        }
        match &layer.data {
            LayerData::Raster(raster) => {
                let (text, hint) = match &raster.live {
                    Some(live) => {
                        let names: Vec<&str> =
                            live.sources.iter().map(|(name, _)| &name[..]).collect();
                        let text = format!("Worked out from {}", names.join(", "));
                        (
                            text,
                            "Worked out while it is drawn. It has no file of its own".to_owned(),
                        )
                    }
                    None => {
                        let tiled = self.shown.get(&id).and_then(|shown| shown.file.tiled());
                        let tiles =
                            tiled.map_or_else(String::new, |tiled| match tiled.tiles().len() {
                                1 => "1 tile, ".to_owned(),
                                count => format!("{count} tiles, "),
                            });
                        (
                            tiles + &summary(&raster.info),
                            raster.info.path.display().to_string(),
                        )
                    }
                };
                let text = RichText::new(text).weak().small();
                ui.add(egui::Label::new(text).wrap()).on_hover_text(hint);
                let lent = self.lent.iter().find(|(layer, _)| *layer == id);
                let style = lent.map_or(&raster.style, |(_, style)| style);
                legend::show(ui, &raster.info, style);
            }
            LayerData::Missing(missing) => {
                warning(ui, &format!("Not shown: {}", missing.reason));
                let text = match &missing.look {
                    MissingLook::Live { live, .. } => {
                        let names: Vec<&str> =
                            live.sources.iter().map(|(name, _)| &name[..]).collect();
                        format!("Worked out from {}", names.join(", "))
                    }
                    _ => missing.file.display().to_string(),
                };
                let text = RichText::new(text).weak().small();
                ui.add(egui::Label::new(text).wrap());
                let has_file = !matches!(missing.look, MissingLook::Live { .. });
                let text = match super::projects::is_folder_of_tiles(&missing.look) {
                    true => "Find the folder",
                    false => "Find the file",
                };
                if has_file && ui.small_button(text).clicked() {
                    self.actions.push(Action::FindFile(id));
                }
            }
            LayerData::Basemap(basemap) => {
                let service = &basemap.service;
                basemaps::show_row(ui, id, service, self.basemaps, crs.as_ref(), self.actions);
            }
            LayerData::Vector(vector) => {
                ui.horizontal(|ui| {
                    let [red, green, blue] = vector.style.colour;
                    let size = egui::vec2(12.0, 12.0);
                    let (place, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let colour = Color32::from_rgb(red, green, blue);
                    ui.painter().rect_filled(place, 2.0, colour);
                    let text = RichText::new(vector_summary(&vector.info)).weak().small();
                    ui.add(egui::Label::new(text).wrap())
                        .on_hover_text(vector.info.path.display().to_string());
                });
                if let Some(first) = vector.info.first_left_out {
                    let rows = match vector.info.left_out {
                        1 => "1 row of the table is no point".to_owned(),
                        count => format!("{count} rows of the table are no points"),
                    };
                    let text = format!("{rows}, the first in line {first}.");
                    ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
                }
                legend::show_vector(ui, &vector.style);
                let is_placed_as_the_map = vector.crs().is_none() && crs.is_some();
                if let Some(shown) = self.vectors.get(&id) {
                    match &shown.placed {
                        Err(reason) => warning(ui, &format!("Not shown: {reason}")),
                        Ok(placed) if placed.missing() > 0 => {
                            let missing = placed.missing();
                            warning(
                                ui,
                                &format!(
                                    "{missing} of its features are not shown: the coordinate system of the map cannot \
                                     show them."
                                ),
                            );
                        }
                        Ok(_) => {}
                    }
                    if is_placed_as_the_map {
                        note(
                            ui,
                            "The file names no coordinate system. It is placed as if it had that of the map.",
                        );
                    }
                    if let Some(mark) = shown.edits.as_ref().and_then(|edits| edits.mark()) {
                        note(ui, mark);
                    }
                    if let Some(problem) = &shown.style_problem {
                        warning(ui, &format!("Shown in its first look: {problem}"));
                    }
                    if let Some(problem) = &shown.problem {
                        warning(ui, problem);
                        if ui.small_button("Reload").clicked() {
                            self.actions.push(Action::Reload(id));
                        }
                    }
                }
            }
            _ => {}
        }
        if let Some(shown) = self.shown.get(&id) {
            self.notes(ui, id, shown, crs.is_some());
        }
    }

    /// What is unusual about a layer, and what can be done about it.
    fn notes(&mut self, ui: &mut Ui, id: LayerId, shown: &Shown, has_map_crs: bool) {
        if let Some(mark) = self.editing.mark(id) {
            note(ui, mark);
        }
        // New overviews would change the file that the edits are for.
        let can_build = !self.editing.has_steps(id);
        let build = |ui: &mut Ui, text: &str| {
            ui.add_enabled(can_build, egui::Button::new(text).small())
                .on_disabled_hover_text(
                    "Not while its edits can be taken back. Save them, and reload the layer first.",
                )
                .clicked()
        };
        if let Err(reason) = &shown.position {
            warning(ui, &format!("Not shown: {reason}"));
        }
        if !shown.has_position {
            note(
                ui,
                "The file does not say where it lies. Its top left corner is at 0, 0.",
            );
        } else if !shown.has_crs && has_map_crs {
            note(
                ui,
                "The file names no coordinate system. It is placed as if it had that of the map.",
            );
        }
        match shown.file.tiled().map_or(&[][..], |tiled| tiled.left_out()) {
            [] => {}
            left_out => {
                let count = match left_out.len() {
                    1 => "1 file of the folder is".to_owned(),
                    count => format!("{count} files of the folder are"),
                };
                warning(
                    ui,
                    &format!("{count} left out. \"About this file\" in its menu says why."),
                );
            }
        }
        if let Some(problem) = &shown.problem {
            warning(ui, problem);
            if ui.small_button("Reload").clicked() {
                self.actions.push(Action::Reload(id));
            }
        }
        if let Some(problem) = &shown.style_problem {
            warning(ui, &format!("Shown in its first look: {problem}"));
        }
        match &shown.overviews {
            Overviews::Fine => {}
            Overviews::Asked => match self.building.filter(|build| build.layer == id) {
                Some(build) => {
                    note(
                        ui,
                        "Building overviews. Until then it may be shown roughly.",
                    );
                    ui.horizontal(|ui| {
                        let stop = egui::Button::new("Stop").small();
                        if ui
                            .add_enabled(!build.progress.is_stopping(), stop)
                            .clicked()
                        {
                            self.actions.push(Action::StopBuilding);
                        }
                        ui.add(egui::ProgressBar::new(build.progress.done()).show_percentage());
                    });
                }
                None => {
                    note(ui, "Its overviews are built after those of another layer.");
                }
            },
            Overviews::Temporary(reason) => {
                note(
                    ui,
                    &format!("Its overviews are deleted when the window closes: {reason}"),
                );
            }
            Overviews::Missing(reason) => {
                warning(
                    ui,
                    &format!("Without overviews it is shown slowly or roughly: {reason}"),
                );
                if build(ui, "Build overviews") {
                    self.actions.push(Action::BuildAgain(id));
                }
            }
            Overviews::Old => {
                warning(
                    ui,
                    "The file has changed since its overviews were built, so they may show what it held before.",
                );
                if build(ui, "Build them again") {
                    self.actions.push(Action::BuildAgain(id));
                }
            }
        }
    }

    /// Moves a layer or a group that is dropped on this row: above it, below it, or into it when it is an open group.
    fn accept_dropped(&mut self, ui: &Ui, row: &egui::Response, at: RowAt) {
        let context = ui.ctx();
        let (Some(dragged), Some(pointer)) = (
            DragAndDrop::payload::<Listed>(context),
            context.pointer_interact_pos(),
        ) else {
            return;
        };
        if !row.rect.expand2(egui::vec2(0.0, 4.0)).contains(pointer) {
            return;
        }
        // Nothing goes beside itself, and a group never goes inside itself.
        let mut outer = Some(at.row);
        while let Some(one) = outer {
            if one == *dragged {
                return;
            }
            outer = self.map.group_of(one).map(Listed::Group);
        }
        let is_open_group = match at.row {
            Listed::Group(group) => self.map.group(group).is_some_and(|group| group.is_open),
            Listed::Layer(_) => false,
        };
        let (to, line, from_left) = match (pointer.y < row.rect.center().y, at.row) {
            (true, _) => (MoveTo::Above(at.row), row.rect.top(), 0.0),
            (false, Listed::Group(group)) if is_open_group => {
                (MoveTo::Into(group), row.rect.bottom(), INDENT)
            }
            (false, _) => (MoveTo::Below(at.row), row.rect.bottom(), 0.0),
        };
        let stroke = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
        let left = row.rect.left() + from_left + INDENT * at.depth.min(8) as f32;
        ui.painter()
            .hline(left.min(row.rect.right())..=row.rect.right(), line, stroke);
        if context.input(|input| input.pointer.any_released()) {
            self.actions.push(Action::MoveRow(*dragged, to));
            DragAndDrop::clear_payload(context);
        }
    }

    /// Below the last row, while something is dragged: a place to drop it at the bottom of the list, outside every group.
    fn accept_at_bottom(&mut self, ui: &mut Ui) {
        let context = ui.ctx().clone();
        let Some(dragged) = DragAndDrop::payload::<Listed>(&context) else {
            return;
        };
        let size = egui::vec2(ui.available_width(), 16.0);
        let (rect, zone) = ui.allocate_exact_size(size, egui::Sense::hover());
        name(&zone, "The bottom of the list");
        let Some(pointer) = context.pointer_interact_pos() else {
            return;
        };
        if !rect.contains(pointer) {
            return;
        }
        let stroke = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
        ui.painter().hline(rect.x_range(), rect.top(), stroke);
        if context.input(|input| input.pointer.any_released()) {
            self.actions.push(Action::MoveRow(*dragged, MoveTo::Bottom));
            DragAndDrop::clear_payload(&context);
        }
    }
}

/// Two columns of dots: something to drag by.
fn show_handle(ui: &mut Ui) {
    let size = egui::vec2(10.0, 16.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let colour = ui.visuals().weak_text_color();
    for x in [-2.5, 2.5] {
        for y in [-5.0, 0.0, 5.0] {
            let dot = rect.center() + egui::vec2(x, y);
            ui.painter().circle_filled(dot, 1.2, colour);
        }
    }
}

/// A triangle that points down when the rows of a group are shown, and right when they are folded.
fn show_fold(ui: &mut Ui, is_open: bool) -> egui::Response {
    let size = egui::vec2(12.0, 16.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let colour = match response.hovered() {
        true => ui.visuals().strong_text_color(),
        false => ui.visuals().text_color(),
    };
    let centre = rect.center();
    let points = match is_open {
        true => [
            centre + egui::vec2(-4.0, -2.5),
            centre + egui::vec2(4.0, -2.5),
            centre + egui::vec2(0.0, 3.5),
        ],
        false => [
            centre + egui::vec2(-2.5, -4.0),
            centre + egui::vec2(3.5, 0.0),
            centre + egui::vec2(-2.5, 4.0),
        ],
    };
    let triangle = egui::Shape::convex_polygon(points.to_vec(), colour, egui::Stroke::NONE);
    ui.painter().add(triangle);
    response.on_hover_text(match is_open {
        true => "Fold the group",
        false => "Show what is in the group",
    })
}

/// Where a layer is drawn, as "from 1:1000 to 1:50000", "closer than 1:50000" or "farther than 1:1000".
pub fn scales_text(scales: Scales) -> String {
    let scale = |value: f64| format!("1:{}", number_text(value));
    match (scales.closest, scales.farthest) {
        (Some(closest), Some(farthest)) => {
            format!("from {} to {}", scale(closest), scale(farthest))
        }
        (None, Some(farthest)) => format!("up to {}", scale(farthest)),
        (Some(closest), None) => format!("from {} out", scale(closest)),
        (None, None) => "at every scale".to_owned(),
    }
}

/// What is typed as a scale: "25000", "1:25000" or "25 000". `Ok(None)` when empty.
fn typed_scale(text: &str) -> Result<Option<f64>, ()> {
    let text: String = text
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .collect();
    let text = text.strip_prefix("1:").unwrap_or(&text);
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(Some(value)),
        _ => Err(()),
    }
}

/// The closest and the farthest scale a layer is drawn at, each typed or taken from the map as it is shown now, which they
/// take as soon as both make sense.
fn show_scales(ui: &mut Ui, scales: &mut Scales, now: Option<f64>, typed: &mut ScalesTyped) {
    let Some((_, [closest, farthest])) = typed.as_mut() else {
        return;
    };
    ui.label("Drawn only at the scales from:");
    let mut is_changed = false;
    for (label, hint, field) in [
        (
            "Closest:",
            "Hidden when zoomed in closer. Empty for no limit",
            &mut *closest,
        ),
        (
            "Farthest:",
            "Hidden when zoomed out farther. Empty for no limit",
            &mut *farthest,
        ),
    ] {
        ui.horizontal(|ui| {
            let height = ui.spacing().interact_size.y;
            ui.add_sized([64.0, height], egui::Label::new(label))
                .on_hover_text(hint);
            ui.label("1:");
            let edit = egui::TextEdit::singleline(field).desired_width(90.0);
            let response = ui.add(edit);
            name_field(&response, &format!("{label} 1:"), field);
            is_changed |= response.changed();
            let button = egui::Button::new("Now");
            let response = ui
                .add_enabled(now.is_some(), button)
                .on_hover_text("The scale the map is shown at now");
            name(&response, &format!("{label} now"));
            if response.clicked()
                && let Some(now) = now
            {
                *field = three_digits(now);
                is_changed = true;
            }
        });
    }
    let wanted = match (typed_scale(closest), typed_scale(farthest)) {
        (Ok(closest), Ok(farthest)) => Ok(Scales { closest, farthest }),
        _ => Err("A scale is a number, such as 25000 for 1:25000."),
    };
    let wanted = wanted.and_then(|wanted| match wanted.mistake() {
        Some(_) if wanted.closest > wanted.farthest && wanted.farthest.is_some() => {
            Err("The closest scale is the smaller number.")
        }
        Some(_) => Err("A scale is a number above 0."),
        None => Ok(wanted),
    });
    match wanted {
        Ok(wanted) if is_changed => *scales = wanted,
        Ok(_) => {}
        Err(mistake) => warning(ui, mistake),
    }
    let mut is_done = false;
    ui.horizontal(|ui| {
        if ui.button("Every scale").clicked() {
            *scales = Scales::default();
            closest.clear();
            farthest.clear();
        }
        is_done = ui.button("Done").clicked();
    });
    if is_done {
        *typed = None;
    }
}

/// The name of a layer or a group, or a field to change it in. A layer can be chosen, which `is_chosen` says, and this returns
/// whether it was clicked.
fn show_name(
    ui: &mut Ui,
    row: Listed,
    layer_name: &mut String,
    renaming: &mut Renaming,
    is_chosen: Option<bool>,
) -> bool {
    let Some((_, text)) = renaming.as_mut().filter(|(renamed, _)| *renamed == row) else {
        let text = RichText::new(layer_name.as_str()).strong();
        let label = match is_chosen {
            Some(is_chosen) => {
                let button = ui.add(egui::Button::selectable(is_chosen, text).truncate());
                button.widget_info(|| {
                    let label = format!("Layer {layer_name}");
                    egui::WidgetInfo::selected(egui::Role::Button, true, is_chosen, label)
                });
                button.on_hover_text("Click to choose it, double-click to rename")
            }
            None => {
                let label = egui::Label::new(text).truncate();
                let label = ui.add(label.sense(egui::Sense::click()));
                label.on_hover_text("Double-click to rename")
            }
        };
        if label.double_clicked() {
            *renaming = Some((row, layer_name.clone()));
        }
        return label.clicked();
    };
    let edit = ui.add(egui::TextEdit::singleline(text).id(Id::unique(("name", row))));
    if edit.lost_focus() {
        let is_given_up = ui.input(|input| input.key_pressed(egui::Key::Escape));
        if !is_given_up && !text.trim().is_empty() {
            *layer_name = text.trim().to_owned();
        }
        *renaming = None;
    } else if !edit.has_focus() {
        edit.request_focus();
    }
    false
}

pub fn note(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).small()).wrap());
}

pub fn warning(ui: &mut Ui, text: &str) {
    let colour = ui.visuals().warn_fg_color;
    ui.add(egui::Label::new(RichText::new(text).small().color(colour)).wrap());
}

/// The kind of file, how many features of which kinds, and the coordinate system.
fn vector_summary(info: &VectorInfo) -> String {
    let crs = match &info.crs {
        Some(crs) => crs.text(false),
        None => "no coordinate system".to_owned(),
    };
    let features = match info.features {
        1 => "1 feature".to_owned(),
        count => format!("{count} features"),
    };
    let kinds: Vec<String> = [
        (info.points, "points"),
        (info.lines, "lines"),
        (info.polygons, "polygons"),
    ]
    .iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, kind)| match *count == info.features {
        // All of them: a file of nothing but lines says so in a word.
        true => (*kind).to_owned(),
        false => format!("{count} with {kind}"),
    })
    .collect();
    let mut parts = vec![info.format.to_owned(), features];
    parts.extend(kinds);
    parts.push(crs);
    parts.join(", ")
}

fn summary(info: &RasterInfo) -> String {
    let crs = match &info.crs {
        Some(crs) => crs.text(false),
        None => "no coordinate system".to_owned(),
    };
    let bands = match info.bands.len() {
        1 => "1 band".into(),
        count => format!("{count} bands"),
    };
    format!("{} x {} pixels, {bands}, {crs}", info.width, info.height)
}

/// The window to choose a coordinate system in.
pub struct CrsChoice {
    /// Those of the layers, and two that are used everywhere.
    known: Vec<Crs>,
    code: String,
    problem: Option<String>,
}

impl CrsChoice {
    pub fn new(map: &Map) -> Self {
        let of_layers = map
            .layers()
            .iter()
            .filter_map(|layer| layer.data.crs().cloned());
        let common = [4326, 3857]
            .into_iter()
            .filter_map(|code| Crs::from_epsg(code).ok());
        let mut known: Vec<Crs> = Vec::new();
        for crs in of_layers.chain(common) {
            let is_new = |other: &Crs| (other.epsg, &other.name) != (crs.epsg, &crs.name);
            if known.iter().all(is_new) {
                known.push(crs);
            }
        }
        CrsChoice {
            known,
            code: String::new(),
            problem: None,
        }
    }

    /// Whether the window stays open.
    pub fn show(&mut self, context: &egui::Context, map: &Map, actions: &mut Vec<Action>) -> bool {
        let mut is_open = true;
        let mut chosen = None;
        egui::Window::new("Coordinate system")
            .open(&mut is_open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .show(context, |ui| {
                for crs in &self.known {
                    let text = match crs.epsg {
                        Some(code) => format!("{} (EPSG:{code})", crs.name),
                        None => crs.name.clone(),
                    };
                    if crate::app::look::radio(ui, map.crs() == Some(crs), text).clicked() {
                        chosen = Some(crs.clone());
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let label = ui.label("EPSG code:");
                    let edit = egui::TextEdit::singleline(&mut self.code).desired_width(80.0);
                    let edit = ui.add(edit).labelled_by(label.id);
                    let is_entered =
                        edit.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    if ui.button("Use").clicked() || is_entered {
                        match self.code.trim().trim_start_matches("EPSG:").parse() {
                            Ok(code) => match Crs::from_epsg(code) {
                                Ok(crs) => chosen = Some(crs),
                                Err(error) => self.problem = Some(error.to_string()),
                            },
                            Err(_) => {
                                self.problem = Some("A code is a number, such as 25832".into());
                            }
                        }
                    }
                });
                if let Some(problem) = &self.problem {
                    warning(ui, problem);
                }
            });
        let is_chosen = chosen.is_some();
        actions.extend(chosen.map(Action::UseCrs));
        is_open && !is_chosen
    }
}
