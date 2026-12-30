//! The tools of the panel "Edit" for the features of a vector layer, on the flat map and over the ground of the 3D view: adding
//! features, moving their corners or the features, and deleting and merging them. Places on the map are turned into the
//! coordinates of the file.

use std::sync::Arc;

use eframe::egui::{self, Color32, Key, Rect, Stroke, Ui};
use geotiffy_core::{
    LayerData, LayerId, NewFeature, OnFeature, PlacedFeatures, Reach, ShapeCorners, ShapeKind,
    VectorEdit, convert_points,
};

use crate::app::canvas::command_key;
use crate::app::feature_editing::{FeatureStep, Ground, show_steps};
use crate::app::layers::{Action, note, warning};
use crate::app::measuring::{self, Kind, Measuring};
use crate::app::sizes;
use crate::app::sources::{Pick, candidates};
use crate::app::styling::choice;
use crate::app::table::Combine;
use crate::app::view::Placing;
use crate::app::{App, CLICK_REACH, EDIT};

/// How near the pointer, in points of the window, a corner or an edge is found and snapped to.
pub const SNAP: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Add,
    Corners,
    Move,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Add => "Add",
            Tool::Corners => "Corners",
            Tool::Move => "Move",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Tool::Add => "Draw a new feature on the map",
            Tool::Corners => {
                "Drag a corner of a selected feature, click on an edge to add one, Delete removes the one under the pointer"
            }
            Tool::Move => "Drag the selected features",
        }
    }
}

pub struct ShapeTools {
    /// The tool that takes the clicks on the map, if any.
    pub tool: Option<Tool>,
    /// The kind of shape that "Add" draws, once one is chosen.
    kind: Option<ShapeKind>,
    pub snap: bool,
    /// The raster that the corners of new features take their heights from, while the 3D view names none.
    heights: Pick,
    /// The corners of the feature being added, on the map.
    adding: Option<Measuring>,
    dragging: Option<Dragging>,
    /// Where the pointer is snapped to, on the map.
    snapped: Option<(f64, f64)>,
}

impl Default for ShapeTools {
    fn default() -> Self {
        ShapeTools {
            tool: None,
            kind: None,
            snap: true,
            heights: Pick::default(),
            adding: None,
            dragging: None,
            snapped: None,
        }
    }
}

/// What a drag on the map moves, until it ends.
#[derive(Debug, Clone, Copy)]
enum Dragging {
    Corner {
        layer: LayerId,
        at: OnFeature,
        to: (f64, f64),
    },
    Features {
        layer: LayerId,
        from: (f64, f64),
        to: (f64, f64),
    },
}

impl ShapeTools {
    /// Puts the tool down, and forgets what it was drawing.
    pub fn stop(&mut self) {
        self.tool = None;
        self.adding = None;
        self.dragging = None;
        self.snapped = None;
    }

    pub fn is_on(&self) -> bool {
        self.tool.is_some()
    }
}

/// The kinds of shape of a layer, by how many features have each: points, lines, polygons.
fn kinds_of(placed: &PlacedFeatures) -> [usize; 3] {
    let info = placed.features().info();
    [info.points, info.lines, info.polygons]
}

const KINDS: [(ShapeKind, &str); 3] = [
    (ShapeKind::Points, "Point"),
    (ShapeKind::Line, "Line"),
    (ShapeKind::Polygon, "Polygon"),
];

impl App {
    /// The layer whose features the tools of the panel "Edit" change, while one of them is chosen.
    fn shape_layer(&self) -> Option<LayerId> {
        let layer = (self.panels_open[EDIT]).then(|| self.editing.features())??;
        let has_edits = (self.vectors.get(&layer)).is_some_and(|shown| shown.edits.is_some());
        (has_edits && self.editing.shapes.is_on()).then_some(layer)
    }

    /// Whether the tools of the panel "Edit" take the clicks on the map.
    pub(in crate::app) fn uses_shape_tools(&self) -> bool {
        self.shape_layer().is_some()
    }

    /// The features of a layer as they are placed on the map, once they are placed as they are now and no step is being taken.
    fn ready(&self, layer: LayerId) -> Option<Arc<PlacedFeatures>> {
        let shown = self.vectors.get(&layer)?;
        let placed = shown.placed.as_ref().ok()?;
        let is_now = Arc::ptr_eq(placed.features(), &shown.features);
        let is_idle = (shown.edits.as_ref()).is_some_and(|edits| !edits.is_working());
        (is_now && is_idle).then(|| placed.clone())
    }

    /// Places on the map in the coordinates of the file of a layer. `None` where one has no place there.
    fn to_file(&self, layer: LayerId, places: &[(f64, f64)]) -> Option<Vec<(f64, f64)>> {
        let shown = self.vectors.get(&layer)?;
        let own =
            (shown.features.info().crs.clone()).or_else(|| match &self.map.layer(layer)?.data {
                LayerData::Vector(vector) => vector.assumed.clone(),
                _ => None,
            });
        match (self.map.crs(), own) {
            (Some(map), Some(own)) => {
                let converted = convert_points(map, &own, places).ok()?;
                converted.into_iter().collect()
            }
            _ => Some(places.to_vec()),
        }
    }

    /// Where a place snaps to: the nearest corner, or else edge, of the features of the layers seen, within reach. `keep` says
    /// which of the layer being edited may be snapped to.
    fn snapped(
        &self,
        at: (f64, f64),
        scale: f64,
        layer: LayerId,
        keep: impl Fn(usize, usize, usize, usize) -> bool,
    ) -> Option<(f64, f64)> {
        if !self.editing.shapes.snap {
            return None;
        }
        let reach = f64::from(SNAP) * scale;
        let shown_at = self.scale_now();
        let seen = (self.map.layers().iter()).filter(|it| it.is_seen_at(shown_at));
        let mut best: Option<OnFeature> = None;
        for other in seen {
            let Some(Ok(placed)) = self.vectors.get(&other.id()).map(|it| &it.placed) else {
                continue;
            };
            let found = match other.id() == layer {
                true => placed.nearest(at, reach, true, &keep),
                false => placed.nearest(at, reach, true, |_, _, _, _| true),
            };
            // A corner comes before an edge.
            let is_better = |found: &OnFeature, best: &OnFeature| {
                (found.along.is_none(), -found.distance) > (best.along.is_none(), -best.distance)
            };
            if let Some(found) = found
                && best.is_none_or(|best| is_better(&found, &best))
            {
                best = Some(found);
            }
        }
        best.map(|it| it.place)
    }

    /// The kind of shape that "Add" draws in a layer: the only one its file takes, or else the one chosen, or else the one
    /// most of its features have.
    fn adding_kind(&self, layer: LayerId) -> ShapeKind {
        let info = (self.vectors.get(&layer)).map(|shown| shown.features.info());
        if let Some(declared) = info.and_then(|info| info.declared) {
            return declared;
        }
        let kinds = info.map_or([0; 3], |info| [info.points, info.lines, info.polygons]);
        let most = (KINDS.iter().zip(kinds))
            .filter(|(_, count)| *count > 0)
            .max_by_key(|(_, count)| *count)
            .map_or(ShapeKind::Polygon, |((kind, _), _)| *kind);
        self.editing.shapes.kind.unwrap_or(most)
    }

    /// The tools for the features of a vector layer, in the panel "Edit".
    pub(in crate::app) fn show_feature_tools(
        &mut self,
        ui: &mut Ui,
        layer: LayerId,
        actions: &mut Vec<Action>,
    ) {
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        let Some(edits) = &shown.edits else {
            self.editing.shapes.stop();
            if ui
                .button("Edit the features")
                .on_hover_text(
                    "Change the shapes of the features, and their values in the panel \"Table\"",
                )
                .clicked()
            {
                self.begin_feature_edits(layer);
            }
            return;
        };
        show_steps(ui, layer, edits, actions);
        match &edits.said {
            Some(Ok(said)) => note(ui, said),
            Some(Err(problem)) => warning(ui, problem),
            None => {}
        }
        let (count, selected) = (shown.features.len(), shown.selected.in_order());
        let (has_heights, has_above) = shown.features.has_heights();
        let declared = shown.features.info().declared;
        let kinds = shown
            .placed
            .as_ref()
            .map_or([0; 3], |placed| kinds_of(placed));
        let is_working = edits.is_working();

        let tools = &mut self.editing.shapes;
        let was_on = tools.tool;
        ui.horizontal_wrapped(|ui| {
            ui.label("Tool:");
            for tool in [Tool::Add, Tool::Corners, Tool::Move] {
                let button = egui::Button::new(tool.name()).selected(tools.tool == Some(tool));
                if ui.add(button).on_hover_text(tool.hint()).clicked() {
                    tools.tool = (tools.tool != Some(tool)).then_some(tool);
                    tools.adding = None;
                    tools.dragging = None;
                }
            }
        });
        let has_one_kind = declared.is_some() || kinds.iter().filter(|it| **it > 0).count() == 1;
        if tools.tool == Some(Tool::Add) && !has_one_kind {
            let chosen = self.adding_kind(layer);
            let name = KINDS
                .iter()
                .find(|(kind, _)| *kind == chosen)
                .map_or("", |it| it.1);
            let tools = &mut self.editing.shapes;
            let mut picked = chosen;
            choice(ui, "Shape:", name, |ui| {
                for (kind, name) in KINDS {
                    ui.selectable_value(&mut picked, kind, name);
                }
            });
            if picked != chosen {
                tools.kind = Some(picked);
                tools.adding = None;
            }
        }
        let tools = &mut self.editing.shapes;
        ui.checkbox(&mut tools.snap, "Snap to corners and edges")
            .on_hover_text("Of the layers that are seen, within 10 points of the pointer");
        if has_heights && !has_above && self.here.scene.is_none() {
            let rasters = candidates(&self.map, &self.shown);
            let rasters: Vec<_> = rasters.into_iter().filter(|it| it.is_placed).collect();
            match rasters.is_empty() {
                true => {
                    ui.weak("New corners get no heights: there is no raster to take them from.");
                }
                false => {
                    let first = self.first_heights();
                    let tools = &mut self.editing.shapes;
                    if tools.heights.layer.is_none() {
                        tools.heights.layer = first;
                    }
                    tools
                        .heights
                        .choose_layer(ui, "Heights from:", &rasters, None);
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(match selected.len() {
                1 => "1 selected".to_owned(),
                count => format!("{count} selected"),
            });
            let delete = ui
                .add_enabled(!selected.is_empty() && !is_working, egui::Button::new("Delete"))
                .on_hover_text("Remove the selected features (Delete)");
            if delete.clicked() {
                let edit = VectorEdit::Remove {
                    features: selected.clone(),
                };
                actions.push(shapes_step(layer, edit, Vec::new(), None));
            }
            let merge = ui
                .add_enabled(selected.len() > 1 && !is_working, egui::Button::new("Merge"))
                .on_hover_text(
                    "Make the selected features one, with the parts of all and the values of the one selected first",
                );
            if merge.clicked() {
                let first = selected[0];
                let at = first - selected.iter().filter(|&&row| row < first).count();
                let edit = VectorEdit::Merge {
                    features: selected.clone(),
                };
                actions.push(shapes_step(layer, edit, vec![at], None));
            }
        });
        let tools = &self.editing.shapes;
        if let Some(adding) = &tools.adding
            && adding.crosses_itself()
        {
            warning(ui, "The outline crosses itself.");
        }
        let moving = format!(
            "Click on a feature to select it, with {} to add it. Drag the selected ones to move them.",
            command_key(ui.ctx())
        );
        let hint = match tools.tool {
            None if count == 0 => "Choose \"Add\" to draw features on the map.",
            None => {
                "Choose a tool, or select features in the panel \"Table\" or with a click while a tool is chosen."
            }
            Some(Tool::Add) => match self.adding_kind(layer) {
                ShapeKind::Points => "Click on the map to add a point.",
                _ => {
                    "Click on the map to add corners, double-click or press Enter to finish. Backspace takes one back, Escape clears."
                }
            },
            Some(Tool::Corners) => {
                "Click on a feature to select it. Drag a corner of a selected one, click on its edge to add a corner, Delete removes the one under the pointer."
            }
            Some(Tool::Move) => &moving,
        };
        ui.add(egui::Label::new(egui::RichText::new(hint).weak().small()).wrap());
        if was_on.is_none() && self.editing.shapes.is_on() {
            self.stop_drawing_but(Some(EDIT));
        }
    }

    /// Starts and follows a drag of a corner or of the selected features. Says whether one goes on, so that the map stays.
    pub(in crate::app) fn hold_shape(
        &mut self,
        ui: &Ui,
        map: &egui::Response,
        window: Rect,
        placing: &Placing,
    ) -> bool {
        let Some(layer) = self.shape_layer() else {
            self.editing.shapes.dragging = None;
            return false;
        };
        let tool = self.editing.shapes.tool;
        if map.drag_started_by(egui::PointerButton::Primary)
            && let Some(origin) = ui.input(|input| input.pointer.press_origin())
            && let Some((place, scale)) = placing.clicked(window, origin)
            && let Some(placed) = self.ready(layer)
        {
            let selected = &self.vectors[&layer].selected;
            let is_selected = |feature: usize| selected.rows().contains(&feature);
            self.editing.shapes.dragging = match tool {
                Some(Tool::Corners) => {
                    let reach = f64::from(SNAP) * scale;
                    let found = placed
                        .nearest(place, reach, false, |feature, _, _, _| is_selected(feature));
                    found.map(|at| Dragging::Corner {
                        layer,
                        at,
                        to: at.place,
                    })
                }
                Some(Tool::Move) => {
                    let found = placed.find(place, self.reach(layer, scale), usize::MAX);
                    (found.features.iter().any(|&feature| is_selected(feature))).then_some(
                        Dragging::Features {
                            layer,
                            from: place,
                            to: place,
                        },
                    )
                }
                _ => None,
            };
        }
        let Some(dragging) = self.editing.shapes.dragging else {
            return false;
        };
        let pointer = (map.interact_pointer_pos()).and_then(|it| placing.clicked(window, it));
        match dragging {
            Dragging::Corner { layer, at, .. } => {
                if let Some((place, scale)) = pointer {
                    let ring = self.vectors[&layer].placed.as_ref().ok();
                    let length = ring
                        .and_then(|placed| placed.ring(at.feature, at.shape, at.ring))
                        .map_or(0, <[(f64, f64)]>::len);
                    // Not to itself, nor to the edges at it.
                    let is_it = |corner: usize| {
                        corner == at.corner
                            || (at.corner == 0 && corner + 1 == length)
                            || (at.corner + 1 == length && corner == 0)
                    };
                    let keep = |feature, shape, ring, corner| {
                        (feature, shape, ring) != (at.feature, at.shape, at.ring) || !is_it(corner)
                    };
                    let snapped = self.snapped(place, scale, layer, keep);
                    self.editing.shapes.snapped = snapped;
                    let to = snapped.unwrap_or(place);
                    self.editing.shapes.dragging = Some(Dragging::Corner { layer, at, to });
                }
            }
            Dragging::Features { layer, from, .. } => {
                if let Some((place, _)) = pointer {
                    self.editing.shapes.dragging = Some(Dragging::Features {
                        layer,
                        from,
                        to: place,
                    });
                }
            }
        }
        if map.drag_stopped() {
            if let Some(dragging) = self.editing.shapes.dragging.take() {
                self.drop_shape(dragging, ui.ctx());
            }
            self.editing.shapes.snapped = None;
        }
        ui.ctx().request_repaint();
        true
    }

    /// How near a click is to a feature of a layer to pick it, as the panel "Table" picks.
    fn reach(&self, layer: LayerId, scale: f64) -> Reach {
        let (size, width) = match self.map.layer(layer).map(|layer| &layer.data) {
            Some(LayerData::Vector(vector)) => (vector.style.size, vector.style.width),
            _ => (0.0, 0.0),
        };
        let reach = |across: f32| f64::from(CLICK_REACH + across / 2.0) * scale;
        Reach {
            points: reach(size),
            lines: reach(width),
        }
    }

    /// Makes the edit that a drag comes to, when it ends. A corner moved over the ground of the 3D view, in a layer with
    /// heights above the sea, takes the height of the ground there.
    fn drop_shape(&mut self, dragging: Dragging, context: &egui::Context) {
        let action = match dragging {
            Dragging::Corner { layer, at, to } => {
                let Some(shown) = self.vectors.get(&layer) else {
                    return;
                };
                if to == at.place || at.feature >= shown.features.len() {
                    return;
                }
                let Some(in_file) = self.to_file(layer, &[to]) else {
                    return;
                };
                let mut shapes = shown.features.shape_corners(at.feature);
                let Some(shape) = shapes.get_mut(at.shape) else {
                    return;
                };
                if !shape.move_corner(at.ring, at.corner, in_file[0]) {
                    return;
                }
                let (has_heights, has_above) = shown.features.has_heights();
                let ground = (self.here.scene.is_some() && has_heights && !has_above)
                    .then(|| self.ground_for(vec![to], Some(in_file[0])))
                    .flatten();
                let edit = VectorEdit::Reshape {
                    features: vec![(at.feature, shapes)],
                };
                shapes_step(layer, edit, shown.selected.in_order(), ground)
            }
            Dragging::Features { layer, from, to } => {
                let Some(shown) = self.vectors.get(&layer) else {
                    return;
                };
                let Some(ends) = (from != to)
                    .then(|| self.to_file(layer, &[from, to]))
                    .flatten()
                else {
                    return;
                };
                let by = (ends[1].0 - ends[0].0, ends[1].1 - ends[0].1);
                let selected = shown.selected.in_order();
                let edit = VectorEdit::Move {
                    features: selected.clone(),
                    by,
                };
                shapes_step(layer, edit, selected, None)
            }
        };
        self.act_on_shapes(action, context);
    }

    fn act_on_shapes(&mut self, action: Action, context: &egui::Context) {
        if let Action::EditFeatures(layer, step) = action {
            self.edit_features(layer, step, context);
        }
    }

    /// The clicks and keys on the map for the tools of the panel "Edit", and what they draw.
    pub(in crate::app) fn use_shape_tools(
        &mut self,
        ui: &Ui,
        map: &egui::Response,
        window: Rect,
        placing: &Placing,
        has_keys: bool,
    ) {
        let Some(layer) = self.shape_layer() else {
            return;
        };
        let context = ui.ctx().clone();
        if map.hovered() {
            context.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let pointer = (map.hover_pos()).and_then(|pointer| placing.clicked(window, pointer));
        let clicked = (map.clicked().then(|| map.interact_pointer_pos()).flatten())
            .and_then(|pointer| placing.clicked(window, pointer));
        let pressed = |key: Key| has_keys && ui.input(|input| input.key_pressed(key));
        let tool = self.editing.shapes.tool;
        if self.editing.shapes.dragging.is_none() {
            self.editing.shapes.snapped = None;
        }
        match tool {
            Some(Tool::Add) => {
                let kind = self.adding_kind(layer);
                if let Some((place, scale)) = pointer {
                    self.editing.shapes.snapped =
                        self.snapped(place, scale, layer, |_, _, _, _| true);
                }
                if kind == ShapeKind::Points {
                    if let Some((place, scale)) = clicked {
                        let place =
                            (self.snapped(place, scale, layer, |_, _, _, _| true)).unwrap_or(place);
                        self.add_feature(layer, ShapeKind::Points, vec![place], &context);
                    }
                    if pressed(Key::Escape) {
                        self.editing.shapes.stop();
                    }
                } else {
                    let measured = match kind {
                        ShapeKind::Polygon => Kind::Area,
                        _ => Kind::Length,
                    };
                    let adding = (self.editing.shapes.adding)
                        .get_or_insert_with(|| Measuring::new(measured));
                    let before = adding.places().len();
                    let goes_on = adding.follow_input(ui, map, window, placing, has_keys);
                    let after = adding.places().len();
                    if after > before
                        && let Some(&last) = adding.places().last()
                    {
                        let scale = placing.scale_at(window, last).unwrap_or(0.0);
                        let snapped = self.snapped(last, scale, layer, |_, _, _, _| true);
                        if let (Some(snapped), Some(adding)) =
                            (snapped, &mut self.editing.shapes.adding)
                        {
                            adding.set_last(snapped);
                        }
                    }
                    let Some(adding) = &mut self.editing.shapes.adding else {
                        return;
                    };
                    if !goes_on {
                        self.editing.shapes.stop();
                    } else if adding.is_finished() {
                        let places = adding.places().to_vec();
                        *adding = Measuring::new(measured);
                        let fewest = match kind {
                            ShapeKind::Polygon => 3,
                            _ => 2,
                        };
                        if places.len() >= fewest {
                            self.add_feature(layer, kind, places, &context);
                        }
                    }
                }
            }
            Some(Tool::Corners | Tool::Move) => {
                if let Some((place, scale)) = clicked {
                    let edge = (tool == Some(Tool::Corners))
                        .then(|| self.edge_clicked(layer, place, scale))
                        .flatten();
                    match edge {
                        Some(action) => self.act_on_shapes(action, &context),
                        None => self.select_at(ui, layer, place, scale),
                    }
                }
                if pressed(Key::Delete) {
                    let corner = (tool == Some(Tool::Corners))
                        .then(|| {
                            pointer
                                .and_then(|(place, scale)| self.corner_removed(layer, place, scale))
                        })
                        .flatten();
                    let selected = self.vectors[&layer].selected.in_order();
                    // With "Corners", a key held or pressed twice is not to take the features after the corner.
                    let takes_features = tool == Some(Tool::Move);
                    let action = corner.or_else(|| {
                        let edit = VectorEdit::Remove {
                            features: selected.clone(),
                        };
                        (takes_features && !selected.is_empty())
                            .then(|| shapes_step(layer, edit, Vec::new(), None))
                    });
                    if let Some(action) = action {
                        self.act_on_shapes(action, &context);
                    }
                }
                if pressed(Key::Escape) {
                    self.editing.shapes.stop();
                }
            }
            None => {}
        }
        self.draw_shape_tools(ui, window, placing, layer);
    }

    /// Selects the feature under a click, with Ctrl adds it or takes it out, as the panel "Table" picks.
    fn select_at(&mut self, ui: &Ui, layer: LayerId, place: (f64, f64), scale: f64) {
        let Some(placed) = self.ready(layer) else {
            return;
        };
        let found = placed.find(place, self.reach(layer, scale), 1).features;
        let modifiers = crate::app::table::click_modifiers(ui);
        let Some(shown) = self.vectors.get_mut(&layer) else {
            return;
        };
        match (modifiers.command, modifiers.shift) {
            (true, _) => {
                for row in found {
                    shown.selected.toggle(row);
                }
            }
            (_, true) => shown.selected.combine(found, Combine::Remove),
            _ => shown.selected.combine(found, Combine::Replace),
        }
        ui.ctx().request_repaint();
    }

    /// A corner put on the edge of a selected feature that a click is on, with the height between its ends.
    fn edge_clicked(&self, layer: LayerId, place: (f64, f64), scale: f64) -> Option<Action> {
        let placed = self.ready(layer)?;
        let shown = self.vectors.get(&layer)?;
        let reach = f64::from(SNAP) * scale;
        let is_selected = |feature, _, _, _| shown.selected.rows().contains(&feature);
        let on = placed.nearest(place, reach, true, is_selected)?;
        let along = on.along?;
        let at = self.to_file(layer, &[on.place])?[0];
        let mut shapes = shown.features.shape_corners(on.feature);
        if !shapes
            .get_mut(on.shape)?
            .insert_corner(on.ring, on.corner, along, at)
        {
            return None;
        }
        let edit = VectorEdit::Reshape {
            features: vec![(on.feature, shapes)],
        };
        Some(shapes_step(layer, edit, shown.selected.in_order(), None))
    }

    /// The corner of a selected feature under the pointer, taken out.
    fn corner_removed(&self, layer: LayerId, place: (f64, f64), scale: f64) -> Option<Action> {
        let placed = self.ready(layer)?;
        let shown = self.vectors.get(&layer)?;
        let reach = f64::from(SNAP) * scale;
        let is_selected = |feature, _, _, _| shown.selected.rows().contains(&feature);
        let on = placed.nearest(place, reach, false, is_selected)?;
        let mut shapes = shown.features.shape_corners(on.feature);
        let shape = shapes.get_mut(on.shape)?;
        if !shape.remove_corner(on.ring, on.corner) {
            return None;
        }
        // A feature of points keeps the others.
        shapes.retain(|shape| !shape.rings.is_empty());
        let edit = match shapes.is_empty() {
            true => {
                return Some(shapes_step(
                    layer,
                    VectorEdit::Remove {
                        features: vec![on.feature],
                    },
                    Vec::new(),
                    None,
                ));
            }
            false => VectorEdit::Reshape {
                features: vec![(on.feature, shapes)],
            },
        };
        Some(shapes_step(layer, edit, shown.selected.in_order(), None))
    }

    /// Adds a feature of one shape with corners at places on the map, which gets selected. In a layer with heights above the
    /// sea, its corners take those of the ground; in one with heights above the ground, they lie on it.
    pub(in crate::app) fn add_feature(
        &mut self,
        layer: LayerId,
        kind: ShapeKind,
        places: Vec<(f64, f64)>,
        context: &egui::Context,
    ) {
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        if shown.edits.is_none() {
            return;
        }
        let Some(corners) = self.to_file(layer, &places) else {
            return;
        };
        let (has_heights, has_above) = shown.features.has_heights();
        let mut ring: Vec<_> = (corners.iter())
            .map(|&(x, y)| geotiffy_core::FeatureCorner::at(x, y))
            .collect();
        if has_above && !has_heights {
            for corner in &mut ring {
                corner.above_ground = 0.0;
            }
        }
        let rings = match kind {
            ShapeKind::Points => ring.into_iter().map(|corner| vec![corner]).collect(),
            _ => vec![ring],
        };
        let feature = NewFeature {
            shapes: vec![ShapeCorners { kind, rings }],
            values: Vec::new(),
        };
        let ground = (has_heights && !has_above)
            .then(|| self.ground_for(places, None))
            .flatten();
        let edit = VectorEdit::Add {
            features: vec![feature],
        };
        // It is selected by the step itself, since others may come before it.
        let action = shapes_step(layer, edit, Vec::new(), ground);
        self.act_on_shapes(action, context);
    }

    /// The raster that new corners, or one `moved` to a place in the file, take their heights from: the one of the 3D view,
    /// or else the one chosen in the panel.
    fn ground_for(
        &self,
        places: Vec<(f64, f64)>,
        moved: Option<(f64, f64)>,
    ) -> Option<Box<Ground>> {
        let rasters = candidates(&self.map, &self.shown);
        let rasters: Vec<_> = rasters.into_iter().filter(|it| it.is_placed).collect();
        let (raster, band) = match &self.here.scene {
            Some(scene) => (rasters.iter().find(|it| it.layer() == scene.layer)?, 1),
            None => {
                let pick = &self.editing.shapes.heights;
                let layer = pick.layer.or_else(|| self.first_heights());
                let raster = rasters.iter().find(|it| Some(it.layer()) == layer)?;
                (raster, raster.band())
            }
        };
        Some(Box::new(Ground {
            file: raster.source.file.clone(),
            map: self.map.crs().cloned(),
            band,
            places,
            moved,
        }))
    }

    /// Draws what a tool is doing: the corner or features being dragged, the feature being added, and the place snapped to.
    fn draw_shape_tools(&self, ui: &Ui, window: Rect, placing: &Placing, layer: LayerId) {
        let painter = ui.painter().with_clip_rect(window);
        let strokes = [(4.5, Color32::from_black_alpha(170)), (2.0, Color32::WHITE)];
        let draw_line = |places: &[(f64, f64)]| {
            for (width, colour) in strokes {
                for piece in placing.path(window, places) {
                    for side in piece.windows(2) {
                        painter.line_segment([side[0], side[1]], Stroke::new(width, colour));
                    }
                }
            }
        };
        let tools = &self.editing.shapes;
        let placed = (self.vectors.get(&layer)).and_then(|shown| shown.placed.as_ref().ok());
        match (tools.dragging, placed) {
            (Some(Dragging::Corner { at, to, .. }), Some(placed)) => {
                if let Some(ring) = placed.ring(at.feature, at.shape, at.ring) {
                    let last = ring.len().saturating_sub(1);
                    let is_closed = last > 0 && ring[0] == ring[last];
                    let before = match at.corner {
                        0 if is_closed => ring.get(last.wrapping_sub(1)),
                        0 => None,
                        corner => ring.get(corner - 1),
                    };
                    let after = match at.corner {
                        corner if corner == last && is_closed => ring.get(1),
                        corner => ring.get(corner + 1),
                    };
                    let line: Vec<(f64, f64)> = (before.into_iter().copied())
                        .chain([to])
                        .chain(after.copied())
                        .collect();
                    draw_line(&line);
                    if let Some(at) = placing.to_window(window, to) {
                        painter.circle(at, 4.0, Color32::WHITE, Stroke::new(1.5, Color32::BLACK));
                    }
                }
            }
            (Some(Dragging::Features { from, to, .. }), Some(placed)) => {
                let by = (to.0 - from.0, to.1 - from.1);
                if let Some(shown) = self.vectors.get(&layer) {
                    for &feature in shown.selected.rows().iter().take(1000) {
                        for (_, ring) in placed.rings(feature) {
                            let moved: Vec<_> =
                                ring.iter().map(|&(x, y)| (x + by.0, y + by.1)).collect();
                            match moved.len() {
                                1 => {
                                    if let Some(at) = placing.to_window(window, moved[0]) {
                                        painter.circle(
                                            at,
                                            4.0,
                                            Color32::WHITE,
                                            Stroke::new(1.5, Color32::BLACK),
                                        );
                                    }
                                }
                                _ => draw_line(&moved),
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        if let Some(adding) = &tools.adding {
            let ruler = self.ruler.as_ref().map(|(_, ruler)| ruler);
            let pointer = tools.snapped.or(self.here.pointer);
            let text = ruler.map_or(String::new(), |ruler| {
                measuring::text(
                    sizes::measures(painter.ctx()),
                    adding.kind,
                    &adding.measured(ruler, pointer),
                )
            });
            adding.draw(&painter, window, placing, pointer, &text);
        }
        if let Some(place) = tools.snapped
            && let Some(at) = placing.to_window(window, place)
        {
            painter.circle_stroke(at, 6.0, Stroke::new(2.0, Color32::from_rgb(255, 214, 0)));
        }
        // Corners of the selected features, to drag.
        if tools.tool == Some(Tool::Corners)
            && let (Some(placed), Some(shown)) = (placed, self.vectors.get(&layer))
        {
            let mut drawn = 0;
            for &feature in shown.selected.rows() {
                for (kind, ring) in placed.rings(feature) {
                    if kind == ShapeKind::Points {
                        continue;
                    }
                    for &corner in ring {
                        if drawn > 5000 {
                            return;
                        }
                        if let Some(at) = placing.to_window(window, corner)
                            && window.contains(at)
                        {
                            painter.rect_filled(
                                Rect::from_center_size(at, egui::vec2(6.0, 6.0)),
                                1.0,
                                Color32::WHITE,
                            );
                            drawn += 1;
                        }
                    }
                }
            }
        }
    }
}

fn shapes_step(
    layer: LayerId,
    edit: VectorEdit,
    select: Vec<usize>,
    ground: Option<Box<Ground>>,
) -> Action {
    Action::EditFeatures(
        layer,
        FeatureStep::Shapes {
            edit,
            select,
            ground,
        },
    )
}
