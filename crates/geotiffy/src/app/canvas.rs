//! The map itself, with what lies on top of it.

use crate::app::keyboard::{self, Following};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui::{self, Id, Key, KeyboardShortcut, Modifiers, Popup, Rect, RichText, Ui, vec2};
use geotiffy_core::{Area, FINEST_LEVEL, LayerData, LayerId, Styled};

use super::about::About;
use super::measuring::{Kind, Measuring};
use super::panels::name;
use super::tiles::{Division, Seen};
use super::view::{Placing, View};
use super::views::Split;
use super::waiting::Waiting;
use super::{
    ANALYSE, App, EDIT, EXPORT, Leaving, MAP_TILES, PACK, TABLE, background, guide, labels,
    measuring, sizes,
};

/// Without a raster, all vector layers together are so many pixels of level 0 along their longer side: a few tiles.
const VECTOR_UNITS: f64 = 2048.0;

/// The map is at least this wide, or the panels on the left make room for it.
pub(super) const LEAST_WIDTH: f32 = 280.0;

/// The panels that the menu "View" opens and closes.
const VIEW_PANELS: [(&str, usize, &str); 4] = [
    (
        "Findings",
        super::FINDINGS,
        "What was found on the site, as a list and as numbered marks on the map",
    ),
    (
        "Bookmarks",
        super::BOOKMARKS,
        "Places kept under names, to go back to",
    ),
    (
        "Whole map",
        super::WHOLE_MAP,
        "Every layer, small, with the place of each view on it",
    ),
    (
        "Decorations",
        super::DECORATIONS,
        "A scale bar, a north arrow, a grid, a title and a note over the map",
    ),
];

impl App {
    /// The views of the map, with what lies over them all: the bar for 3D and comparing, the credits, the messages.
    pub(super) fn show_map(&mut self, ui: &mut Ui) {
        let window = ui.max_rect();
        let context = ui.ctx().clone();
        let has_raster = |app: &Self| {
            let mut layers = app.map.layers().iter();
            layers.any(|layer| app.position(layer.id()).is_some())
        };
        if self.division_is_of_vectors && has_raster(self) {
            self.lay_tiles_anew();
        }
        if self.division.is_none() {
            self.division_is_of_vectors = false;
            // Tiles that begin where the lowest layer does show its pixels, and its overviews, as they are.
            let mut layers = self.map.layers().iter().rev();
            let lowest = layers.find_map(|layer| self.position(layer.id()));
            self.division = lowest.map(|position| Division {
                corner: (position.extent.west, position.extent.north),
                unit: position.pixel_size,
            });
            // Without a raster there are no pixels to follow: all vector layers together take a few tiles of level 0.
            if let (None, Some(all)) = (self.division, self.everything_of_vectors()) {
                self.division = Some(Division {
                    corner: (all.west, all.north),
                    unit: all.width().max(all.height()) / VECTOR_UNITS,
                });
                self.division_is_of_vectors = true;
            }
        }
        match self.second.is_some() {
            true => self.show_views(ui, window),
            false => self.show_view(ui),
        }
        let is_opening = self.opening.is_some()
            || self.opening_vector.is_some()
            || !self.waiting.is_empty()
            || !self.together.is_empty()
            || self.is_fitting()
            || !self.project_layers.is_empty()
            || !self.waiting_live.is_empty()
            || self.loading_project.is_some();
        if self.map.layers().is_empty() && !is_opening {
            match show_hint(&context, window, &self.recent) {
                Some(Hinted::File(file)) => self.waiting.push_back(file),
                Some(Hinted::Job(job)) => self.starting = Some(job),
                None => {}
            }
        }
        self.show_map_bar(&context, window);
        let credits = self.show_credits(&context, window);
        let above = window.with_max_y(window.bottom() - credits);
        self.show_messages(&context, above);
        if context.input(|input| !input.raw.hovered_files.is_empty()) {
            let stroke = egui::Stroke::new(4.0, ui.visuals().selection.stroke.color);
            let painter = context.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                Id::unique("drop here"),
            ));
            painter.rect_stroke(window, 0.0, stroke, egui::StrokeKind::Inside);
        }
    }

    /// The view `here`, in the place of `ui`, as its theme shows the map.
    pub(super) fn show_view(&mut self, ui: &mut Ui) {
        self.follow_view_styles();
        self.in_view_theme(|app| app.show_view_now(ui));
    }

    fn show_view_now(&mut self, ui: &mut Ui) {
        let window = ui.max_rect();
        self.here.canvas = window;
        let context = ui.ctx().clone();
        let id = Id::unique(("map", self.here.number));
        let map = ui.interact(window, id, egui::Sense::click_and_drag());
        map.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Map"));
        if map.clicked() || map.dragged() {
            // Ends typing elsewhere, so that the keys move the map again.
            context.memory_mut(|memory| {
                if let Some(focused) = memory.focused() {
                    memory.surrender_focus(focused);
                }
            });
        }
        background::draw(
            ui.painter(),
            window,
            self.background,
            ui.visuals().dark_mode,
        );
        self.here.pointer = None;
        if self.here.view.is_none() {
            self.here.view = (self.everything()).map(|area| View::of(&area, window.size()));
        }
        // Also when the last layer has gone, and the view with it.
        self.check_comparing();
        if self.here.scene.is_some() && self.needs_flat_map() {
            self.here.scene = None;
        }
        if self.here.scene.is_none() {
            // The flat map draws every feature again.
            self.follow_lifted();
        }
        if self.here.scene.is_some() {
            // A drag of a corner or of features holds the camera still. The ground is as the last frame showed it.
            let ground = self
                .here
                .scene
                .as_ref()
                .and_then(|scene| scene.in_sight.clone());
            let is_held = ground
                .is_some_and(|ground| self.hold_shape(ui, &map, window, &Placing::Ground(ground)));
            if let Some(scene) = &mut self.here.scene {
                scene.is_held = is_held;
            }
            self.show_scene(ui, &map, window);
            let ground = self
                .here
                .scene
                .as_ref()
                .and_then(|scene| scene.in_sight.clone());
            if let Some(ground) = ground {
                self.use_tools(ui, &map, window, &Placing::Ground(ground));
            }
        } else if let Some(mut view) = self.here.view {
            let is_held = self.hold_line(ui, &map, window)
                || self.hold_shape(ui, &map, window, &Placing::Flat(view));
            self.follow_input(ui, &map, window, &mut view, is_held);
            self.here.view = Some(view);
            let now = context.input(|input| input.time);
            let could = self.here.history.can_go_back();
            let could = (could, self.here.history.can_go_forward());
            if let Some(left) = self.here.history.follow(view, now) {
                context.request_repaint_after(Duration::from_secs_f64(left));
            }
            // The toolbar was drawn before.
            let can = self.here.history.can_go_back();
            if could != (can, self.here.history.can_go_forward()) {
                context.request_repaint();
            }
            let painter = ui.painter().with_clip_rect(window);
            self.draw_layers(&painter, window, view);
            if let Some(drawn) = self.water_shown().and_then(|filled| filled.drawn.as_ref()) {
                drawn.picture.draw(&painter, window, view);
            }
            if let Some(looked) = self.viewshed_shown() {
                let show = self.analysing.viewing.show;
                looked.drawn(show).picture.draw(&painter, window, view);
            }
            // It would hide the marks that are being corrected.
            if self.standing_shown().is_some() && self.guide.correcting().is_none() {
                let seen = view.area(window);
                // Two maps would take it from each other again and again.
                if self.second.is_none() {
                    self.analysing.standing.sharpen(&context, seen);
                }
                let standing = &self.analysing.standing;
                match (standing.sharper(seen), standing.found()) {
                    (Some(sharper), _) => sharper.draw(&painter, window, view),
                    (None, Some(found)) => found.draw_picture(&painter, window, view),
                    _ => {}
                }
            }
            if let Some(found) = self.flow_shown() {
                found.draw_picture(&painter, window, view);
            }
            self.draw_decorations(&painter, window, view.area(window));
            self.draw_camera_of_other(ui, &painter, window, view);
            self.use_tools(ui, &map, window, &Placing::Flat(view));
            self.use_comparing(ui, window);
        } else {
            self.reader.want(self.here.number, Vec::new());
            self.basemaps.want(self.here.number, &[], &context);
        }
    }

    /// Clicks on the map measure when a tool for that is chosen, and ask for the values there when none is. On the ground
    /// of the 3D view, only measuring, the place of "Fill with water" and the values are used.
    fn use_tools(&mut self, ui: &Ui, map: &egui::Response, window: Rect, placing: &Placing) {
        let context = ui.ctx();
        let has_keys = self.map_has_keys(context);
        let painter = ui.painter().with_clip_rect(window);
        self.here.pointer = (map.hover_pos()).and_then(|pointer| placing.to_map(window, pointer));
        let drawn = match self.analysing.is_drawing() {
            true => Some(self.analysing.drawing()),
            false => {
                let drawings = [
                    (EXPORT, &mut self.exporting.making.drawing),
                    (ANALYSE, &mut self.analysing.computing.making.drawing),
                    (EDIT, &mut self.editing.drawing),
                ];
                let is_going_on = |drawing: &Option<Measuring>| {
                    (drawing.as_ref()).is_some_and(|drawing| !drawing.is_finished())
                };
                (drawings.into_iter())
                    .find(|(panel, drawing)| self.panels_open[*panel] && is_going_on(drawing))
                    .map(|(_, drawing)| drawing)
            }
        };
        if let Some(drawn) = drawn
            && let Some(drawing) = drawn
        {
            if map.hovered() {
                context.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if !drawing.follow_input(ui, map, window, placing, has_keys) {
                *drawn = None;
            }
            if context.input(|input| !input.events.is_empty()) {
                // The panel was drawn before this.
                context.request_repaint();
            }
        } else if let (Some(brush), Placing::Flat(view)) = (self.brush(), placing) {
            self.paint(ui, map, window, *view, &brush);
            if !map.dragged() {
                self.use_escape(context, has_keys);
            }
        } else if self.uses_shape_tools() {
            self.use_shape_tools(ui, map, window, placing, has_keys);
        } else if self.panels_open[TABLE] && self.table.is_picking() {
            self.pick(ui, map, window, placing, has_keys);
        } else if let Some(measuring) = &mut self.here.measuring {
            if map.hovered() {
                context.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if !measuring.follow_input(ui, map, window, placing, has_keys) {
                self.here.measuring = None;
            }
        } else if self.panels_open[ANALYSE] && self.analysing.takes_place() {
            // The place that the water comes from.
            if map.hovered() {
                context.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if map.clicked()
                && let Some(pointer) = map.interact_pointer_pos()
                && let Some((place, _)) = placing.clicked(window, pointer)
            {
                self.analysing.summing.water_place = Some(place);
                // The panel was drawn before this.
                context.request_repaint();
            }
            self.use_escape(context, has_keys);
        } else if self.panels_open[ANALYSE] && self.analysing.follows_pointer() {
            // The eye of the viewshed follows the pointer, and stays where it is clicked.
            let viewing = &mut self.analysing.viewing;
            if map.hovered() {
                context.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            let pointer = (map.hover_pos()).and_then(|pointer| placing.clicked(window, pointer));
            if pointer != viewing.pointer {
                viewing.pointer = pointer;
                // The panel was drawn before this.
                context.request_repaint();
            }
            if map.clicked()
                && let Some(pointer) = map.interact_pointer_pos()
                && let Some((place, _)) = placing.clicked(window, pointer)
            {
                viewing.clicked = Some(place);
                context.request_repaint();
            }
            self.use_escape(context, has_keys);
        } else if self.panels_open[ANALYSE] && self.analysing.asks_flow() {
            // The way of the water follows the pointer, and stays where it is clicked; what drains to a place takes a click.
            let flowing = &mut self.analysing.flowing;
            if map.hovered() {
                context.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            let pointer = (map.hover_pos()).and_then(|pointer| placing.clicked(window, pointer));
            if pointer != flowing.pointer {
                flowing.pointer = pointer;
                // The panel was drawn before this.
                context.request_repaint();
            }
            if map.clicked()
                && let Some(pointer) = map.interact_pointer_pos()
                && let Some(clicked) = placing.clicked(window, pointer)
            {
                flowing.clicked = Some(clicked);
                context.request_repaint();
            }
            self.use_escape(context, has_keys);
        } else if self.guide.sets_drains()
            && let Some(found) = self.standing_shown()
        {
            if map.hovered() {
                context.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if map.clicked()
                && let Some(pointer) = map.interact_pointer_pos()
                && let Some((place, _)) = placing.clicked(window, pointer)
            {
                let drains = self.guide.drains();
                let nearest = super::standing::drain_at(drains, window, placing, pointer);
                let has_ground = found.has_ground(place);
                self.guide.click_drain(place, nearest, has_ground);
                // The panel was drawn before this.
                context.request_repaint();
            }
            if has_keys && context.input(|input| input.key_pressed(Key::Escape)) {
                self.guide.put_brush_down();
                context.request_repaint();
            }
        } else if self.panels_open[super::FINDINGS] && self.findings.takes_click() {
            // The place of a finding.
            if map.hovered() {
                context.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if map.clicked()
                && let Some(pointer) = map.interact_pointer_pos()
                && let Some((place, _)) = placing.clicked(window, pointer)
            {
                let crs = self.shown_crs().cloned();
                self.findings.click(place, crs.as_ref());
                // The panel was drawn before this.
                context.request_repaint();
            }
            if has_keys && context.input(|input| input.key_pressed(Key::Escape)) {
                self.findings.stop_placing();
                context.request_repaint();
            }
        } else if map.clicked()
            && self.panels_open[super::FINDINGS]
            && let Some(pointer) = map.interact_pointer_pos()
            && let Some(finding) = {
                let crs = self.shown_crs().cloned();
                (self.findings).mark_at(window, placing, crs.as_ref(), pointer)
            }
        {
            self.findings.pick(finding);
            self.identified = None;
            // The panel was drawn before this.
            context.request_repaint();
        } else if map.clicked()
            && let Some(pointer) = map.interact_pointer_pos()
            && let Some((place, scale)) = placing.clicked(window, pointer)
        {
            match self
                .standing_shown()
                .and_then(|it| it.pond_at(place, scale))
            {
                Some(pond) => {
                    self.analysing.standing.chosen = Some(pond);
                    self.identified = None;
                    // The panel was drawn before this.
                    context.request_repaint();
                }
                None => self.identify(place, scale, context),
            }
        } else {
            self.use_escape(context, has_keys);
        }
        if self.analysing.summing.settle_areas() {
            context.request_repaint();
        }
        if let Some(identified) = &self.identified {
            let scale = self.scale_now();
            let is_shown = |layer: LayerId| {
                let layer = self.map.layer(layer);
                layer.is_some_and(|layer| layer.is_seen_at(scale))
            };
            identified.draw(&painter, window, placing, is_shown);
        }
        self.draw_selected(&painter, window, placing);
        let ruler = self.ruler.as_ref().map(|(_, ruler)| ruler);
        self.here.measured = (self.here.measuring.as_ref().zip(ruler))
            .map(|(measuring, ruler)| measuring.measured(ruler, self.here.pointer));
        if self.is_analysing()
            && let Some(areas) = self.analysing.areas()
        {
            areas.draw(&painter, window, placing);
        }
        for (drawing, is_open) in [
            (
                self.exporting.making.drawing.as_ref(),
                self.panels_open[EXPORT],
            ),
            (self.analysing.area(), self.panels_open[ANALYSE]),
            (self.editing.drawing.as_ref(), self.panels_open[EDIT]),
            (self.analysing.drawn(), self.is_analysing()),
        ] {
            if let (Some(drawing), Some(ruler), true) = (drawing, ruler, is_open) {
                let measured = drawing.measured(ruler, self.here.pointer);
                let text = measuring::text(sizes::measures(painter.ctx()), drawing.kind, &measured);
                drawing.draw(&painter, window, placing, self.here.pointer, &text);
            }
        }
        if let Some(filled) = self.water_shown() {
            if let Some(drawn) = &filled.drawn {
                drawn.draw_shore(&painter, window, placing);
            }
            // Where the water comes from, and where it would run out.
            let ring = egui::Stroke::new(2.0, egui::Color32::WHITE);
            if let Some(at) = placing.to_window(window, filled.asked.place) {
                painter.circle(at, 5.0, ui.visuals().selection.stroke.color, ring);
            }
            if let Some(at) = placing.to_window(window, filled.water.spill.place) {
                painter.circle(at, 5.0, egui::Color32::from_rgb(15, 50, 110), ring);
            }
            if let Some(at) = placing.to_window(window, filled.asked.place) {
                let text = filled.label(sizes::measures(painter.ctx()));
                measuring::draw_beside(&painter, window, at, &text);
            }
        }
        if let Some(looked) = self.viewshed_shown()
            && let Some(at) = placing.to_window(window, looked.viewshed.eye)
        {
            // The eye.
            let ring = egui::Stroke::new(2.0, egui::Color32::WHITE);
            painter.circle(at, 5.0, ui.visuals().selection.stroke.color, ring);
            painter.circle_stroke(at, 6.5, egui::Stroke::new(1.0, egui::Color32::BLACK));
        }
        if let Some(found) = self.flow_shown() {
            found.draw(&painter, window, placing);
        }
        if let Some(found) = self.standing_shown() {
            let standing = &self.analysing.standing;
            let seen = standing.seen_at(found);
            found.draw(&painter, window, placing, standing.chosen, &seen);
            super::standing::draw_drains(&painter, window, placing, self.guide.drains());
        }
        if self.panels_open[super::FINDINGS] {
            let crs = self.shown_crs().cloned();
            (self.findings).draw(&painter, window, placing, crs.as_ref());
        }
        if let Some(checked) = self.survey_shown() {
            checked.draw(&painter, window, placing, self.analysing.surveying.chosen);
        }
        if let Some(found) = self.clearance_shown() {
            found.draw(&painter, window, placing, self.analysing.clearing.chosen);
        }
        if let Some((found, chosen)) = self.sections_shown() {
            let colour = ui.visuals().selection.stroke.color;
            found.draw(&painter, (window, placing), chosen, colour);
        }
        if self.panels_open[EDIT] {
            // The spikes found in the panel "Edit".
            let (colour, ring) = (
                ui.visuals().selection.stroke.color,
                egui::Stroke::new(1.5, egui::Color32::WHITE),
            );
            for point in self.editing.spikes_shown() {
                if let Some(at) = placing.to_window(window, point) {
                    painter.circle(at, 4.0, colour, ring);
                }
            }
        }
        if let Some(place) = self.analysing.marked
            && let Some(at) = placing.to_window(window, place)
        {
            let colour = ui.visuals().selection.stroke.color;
            painter.circle(
                at,
                6.0,
                colour,
                egui::Stroke::new(2.0, egui::Color32::WHITE),
            );
            painter.circle_stroke(at, 7.5, egui::Stroke::new(1.0, egui::Color32::BLACK));
        }
        if let Some(waiting) = self.waiting_shown(context)
            && let Some(at) =
                (map.hover_pos()).or_else(|| placing.to_window(window, waiting.place?))
        {
            waiting.draw(ui, &painter, window, at);
        }
        if let (Some(measuring), Some(measured)) = (&self.here.measuring, &self.here.measured) {
            let text = measuring::label(sizes::measures(painter.ctx()), measuring.kind, measured);
            measuring.draw(&painter, window, placing, self.here.pointer, &text);
            if context.input(|input| input.pointer.is_moving() || input.pointer.any_released()) {
                // The panel with the results was drawn before this.
                context.request_repaint();
            }
        }
    }

    /// Takes away the clicked values first, and then the line between two layers.
    fn use_escape(&mut self, context: &egui::Context, has_keys: bool) {
        if has_keys
            && context.input(|input| input.key_pressed(Key::Escape))
            && self.identified.take().is_none()
        {
            self.end_comparing();
        }
    }

    /// Draws the layers from the bottom up, and asks for what is missing of them.
    fn draw_layers(&mut self, painter: &egui::Painter, window: Rect, view: View) {
        let crs = self.shown_crs().cloned();
        let mut seen = Vec::new();
        let mut under = Vec::new();
        let mut basemaps = Vec::new();
        let mut labelled = Vec::new();
        let layers = self.map.layers().iter().rev();
        let scale = self.scale_now();
        for layer in layers.filter(|layer| layer.is_seen_at(scale)) {
            let (id, opacity) = (layer.id(), layer.opacity);
            if let LayerData::Basemap(basemap) = &layer.data {
                let (service, place) = (&basemap.service, (self.here.number, window, view));
                let shape = (self.basemaps).draw(id, service, opacity, crs.as_ref(), place);
                basemaps.extend(shape.is_some().then_some(id));
                under.extend(shape);
            } else if let Some(shown) = self.shown.get(&id)
                && let Ok(position) = &shown.position
            {
                let (look, version) = self.look_in_view(id, shown.version);
                seen.push(Seen {
                    layer: id,
                    look,
                    extent: position.extent,
                    opacity,
                    version,
                    under: std::mem::take(&mut under),
                    part: (self.here.comparing.as_ref()).and_then(|it| it.part(id, window)),
                });
                // The heights of its heavier contour lines, over it as the labels of vector layers are.
                let style = match (
                    self.here.styled.get(&id).map(|styled| &styled.style),
                    &layer.data,
                ) {
                    (Some(Styled::Raster(style)), _) => Some(&**style),
                    (_, LayerData::Raster(raster)) => Some(&raster.style),
                    _ => None,
                };
                if let (Some(style), Some(division)) = (style, self.division)
                    && style
                        .contours
                        .as_ref()
                        .is_some_and(|lines| lines.has_labels)
                {
                    let pixel = view.scale / f64::from(painter.pixels_per_point());
                    let from = labels::From {
                        of: labels::Labelled::Contours {
                            file: &shown.file,
                            map: crs.as_ref(),
                            style,
                            pixel: division.tile_pixel(pixel),
                        },
                        version: shown.version,
                        opacity,
                    };
                    let shape = (self.here.labels).draw(id, from, (window, view), painter.ctx());
                    under.extend(shape);
                    labelled.push(id);
                }
            } else if let (LayerData::Vector(vector), Some(extent), Some(shown)) =
                (&layer.data, self.vector_extent(id), self.vectors.get(&id))
            {
                let vector = match self.here.styled.get(&id).map(|styled| &styled.style) {
                    Some(Styled::Vector(style)) => &**style,
                    _ => &vector.style,
                };
                let (look, version) = self.look_in_view(id, shown.version);
                // Half a line, or half a point, lies beyond the extent. A tile has pixels no larger than two of the window.
                let beyond = f64::from(vector.width.max(vector.size)) + 4.0;
                let beyond = beyond * view.scale;
                seen.push(Seen {
                    layer: id,
                    look,
                    extent: Area {
                        west: extent.west - beyond,
                        south: extent.south - beyond,
                        east: extent.east + beyond,
                        north: extent.north + beyond,
                    },
                    opacity,
                    version,
                    under: std::mem::take(&mut under),
                    part: None,
                });
                // Over the layer, and under the next one: its labels, drawn for this view and not in tiles.
                if vector.label.is_some()
                    && let Ok(features) = &shown.placed
                {
                    let from = labels::From {
                        of: labels::Labelled::Features {
                            features,
                            style: vector,
                        },
                        version: shown.version,
                        opacity,
                    };
                    let shape = (self.here.labels).draw(id, from, (window, view), painter.ctx());
                    under.extend(shape);
                    labelled.push(id);
                }
            }
        }
        self.here.labels.keep_only(&labelled);
        // Without a division no layer has a place, so there is none to draw.
        let wanted = match self.division {
            Some(division) => self.tiles.draw(painter, window, view, division, &seen),
            None => Vec::new(),
        };
        painter.extend(under);
        self.reader.want(self.here.number, wanted);
        self.basemaps
            .want(self.here.number, &basemaps, painter.ctx());
    }

    /// The water of a hollow, while the tool that fills it is in use.
    pub(super) fn water_shown(&self) -> Option<&super::water::Filled> {
        let filled = self.analysing.summing.water()?;
        (self.is_analysing() && self.analysing.takes_place()).then_some(&**filled)
    }

    /// What the tool in use is working out for a place on the map, once that takes long enough to say so.
    pub(super) fn waiting_shown(&self, context: &egui::Context) -> Option<Waiting<'_>> {
        let analysing = &self.analysing;
        let waiting = if !self.is_analysing() {
            None
        } else if analysing.takes_place() {
            analysing.summing.waiting()
        } else if analysing.follows_pointer() {
            analysing.viewing.waiting()
        } else if analysing.asks_flow() {
            analysing.flowing.waiting()
        } else {
            None
        };
        waiting.filter(|waiting| waiting.is_late(context))
    }

    /// What an eye sees, while the tool for it is in use.
    pub(super) fn viewshed_shown(&self) -> Option<&super::viewshed::Looked> {
        let looked = self.analysing.viewing.looked()?;
        (self.is_analysing() && self.analysing.follows_pointer()).then_some(&**looked)
    }

    /// The way of the water from a place, or what drains to one, while the tool for it is in use.
    pub(super) fn flow_shown(&self) -> Option<&super::flowing::Found> {
        let found = self.analysing.flowing.found()?;
        (self.is_analysing() && self.analysing.asks_flow()).then_some(&**found)
    }

    /// Where water stands, while the job that finds it is open.
    pub(super) fn standing_shown(&self) -> Option<&super::standing::Found> {
        let found = self.analysing.standing.found()?;
        (self.panels_open[super::JOB] && self.guide.is_water()).then_some(&**found)
    }

    /// The points that a surface is checked against, while the tool for it is in use.
    pub(super) fn survey_shown(&self) -> Option<&super::surveying::Checked> {
        let checked = self.analysing.surveying.checked()?;
        (self.is_analysing() && self.analysing.checks_points()).then_some(&**checked)
    }

    /// Where routes come closest to a surface, while the tool for it is in use.
    pub(super) fn clearance_shown(&self) -> Option<&super::clearing::Found> {
        let found = self.analysing.clearing.found()?;
        (self.is_analysing() && self.analysing.checks_routes()).then_some(found)
    }

    /// The sections across the line, with the one the chart shows, while the tool for them is in use.
    pub(super) fn sections_shown(&self) -> Option<(&super::sectioning::Found, usize)> {
        let sectioning = &self.analysing.sectioning;
        let found = sectioning.found()?;
        let is_shown = self.is_analysing() && self.analysing.shows_sections();
        is_shown.then_some((&**found, sectioning.chosen))
    }

    /// Whether clicks or drags on the map draw on it now.
    pub(super) fn is_drawing_on_map(&self) -> bool {
        self.here.measuring.is_some() || self.is_drawing_for_panel()
    }

    /// Whether clicks or drags on the map draw a shape for a panel, change the shapes of features, or paint with the brush.
    fn is_drawing_for_panel(&self) -> bool {
        self.uses_shape_tools() || self.draws_on_flat_map()
    }

    /// Whether clicks or drags on the map draw a shape for a panel, or paint with the brush, which the flat map takes.
    fn draws_on_flat_map(&self) -> bool {
        let drawings = [
            (EXPORT, &self.exporting.making.drawing),
            (ANALYSE, &self.analysing.computing.making.drawing),
            (EDIT, &self.editing.drawing),
        ];
        self.brush().is_some()
            || self.analysing.is_drawing()
            || drawings.iter().any(|(panel, drawing)| {
                let is_going_on = drawing.as_ref().is_some_and(|it| !it.is_finished());
                self.panels_open[*panel] && is_going_on
            })
    }

    /// Whether a tool is in use that works on the flat map only: a shape drawn for a panel, the brush, or the line between
    /// two layers compared. Choosing one ends the 3D view.
    fn needs_flat_map(&self) -> bool {
        self.draws_on_flat_map() || self.here.comparing.is_some()
    }

    /// With `is_held`, dragging moves something on the map, and not the map.
    fn follow_input(
        &self,
        ui: &Ui,
        map: &egui::Response,
        window: Rect,
        view: &mut View,
        is_held: bool,
    ) {
        let Some(scales) = self.scales(window) else {
            return;
        };
        // The left button paints while the brush is chosen.
        let is_painting = map.dragged_by(egui::PointerButton::Primary) && self.brush().is_some();
        if map.dragged() && !is_painting && !is_held {
            view.drag(map.drag_delta());
        }
        if let Some(pointer) = map.hover_pos() {
            let (scroll, pinch) =
                ui.input(|input| (input.smooth_scroll_delta().y, input.zoom_delta()));
            let factor = f64::from(pinch) * (f64::from(scroll) / 130.0).exp();
            if factor != 1.0 {
                view.zoom(window, pointer, factor, scales);
            }
        }
        // The keys are for the view in use.
        if self.drawing_other || ui.memory(|memory| memory.focused().is_some()) {
            return;
        }
        let pressed = |key: Key| keyboard::is_pressed_alone(ui, key);
        let step = window.width().min(window.height()) / 4.0;
        for (key, by) in [
            (Key::ArrowLeft, vec2(step, 0.0)),
            (Key::ArrowRight, vec2(-step, 0.0)),
            (Key::ArrowUp, vec2(0.0, step)),
            (Key::ArrowDown, vec2(0.0, -step)),
        ] {
            if pressed(key) {
                view.drag(by);
            }
        }
        if pressed(Key::Plus) || pressed(Key::Equals) {
            view.zoom(window, window.center(), 2.0, scales);
        }
        if pressed(Key::Minus) {
            view.zoom(window, window.center(), 0.5, scales);
        }
        if pressed(Key::Home)
            && let Some(all) = self.everything()
        {
            *view = View::of(&all, window.size());
        }
    }

    /// How far the map can be zoomed in and out: the least and the most of the map in a point of the window.
    pub(super) fn scales(&self, window: Rect) -> Option<(f64, f64)> {
        let all = self.everything()?;
        let smallest = (self.map.layers().iter())
            .filter_map(|layer| self.position(layer.id()))
            .map(|position| position.pixel_size)
            .fold(f64::INFINITY, f64::min);
        // Vector layers have no pixels. Their tiles go 20 levels below the one that shows all of them, which is a few
        // millimetres of a country, and a small layer beside a far one can still be seen large.
        let finest = (self.everything_of_vectors()).map_or(f64::INFINITY, |all| {
            all.width().max(all.height()) / VECTOR_UNITS / f64::from(1 << 20) * 200.0
        });
        let smallest = smallest.min(finest);
        // From a pixel that is 200 points wide, to all layers together in 20 points.
        let mut largest = all.width().max(all.height()) / 20.0;
        let mut smallest = smallest / 200.0;
        if let Some(world) = self.world() {
            let side = world.width().max(world.height());
            // Until everything that the coordinate system is made for is seen.
            largest = largest.max(side / f64::from(window.width().min(window.height()).max(1.0)));
            // Without a raster, as far as the finest tiles that a service can have.
            smallest = smallest.min(side / 256.0 / f64::from(1 << FINEST_LEVEL));
        }
        Some((smallest, largest.max(smallest)))
    }

    /// One pixel of the layer for each pixel of the screen.
    pub(super) fn show_actual_size(&mut self, layer: LayerId, context: &egui::Context) {
        let (Some(position), Some(view)) = (self.position(layer), &mut self.here.view) else {
            return;
        };
        let extent = position.extent;
        let (x, y) = view.centre;
        let is_inside =
            (extent.west..=extent.east).contains(&x) && (extent.south..=extent.north).contains(&y);
        if !is_inside {
            view.centre = extent.centre();
        }
        view.scale = position.pixel_size * f64::from(context.pixels_per_point());
    }

    /// The bar across the top of the window. It goes on in another row when the window is narrow.
    pub(super) fn show_toolbar(&mut self, ui: &mut Ui, frame: Option<&eframe::Frame>) {
        egui::Panel::top("toolbar").resizable(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| self.show_buttons(ui, frame));
        });
    }

    /// Over the map, while two layers are compared in the view in use, or it is in 3D.
    fn show_map_bar(&mut self, context: &egui::Context, window: Rect) {
        self.map_bar = Rect::NOTHING;
        if self.here.comparing.is_none() && self.here.scene.is_none() {
            return;
        }
        let bar = egui::Area::new(Id::unique("bar over the map"))
            .fixed_pos(window.min + vec2(8.0, 8.0))
            .constrain(false)
            .show(context, |ui| {
                ui.set_max_width((window.width() - 32.0).max(80.0));
                if self.here.scene.is_some() {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| self.show_3d_settings(ui));
                    });
                }
                if self.here.comparing.is_some() {
                    egui::Frame::popup(ui.style()).show(ui, |ui| self.show_comparing(ui));
                }
            });
        self.map_bar = bar.response.rect;
        if let Some(comparing) = &mut self.here.comparing {
            comparing.covered = self.map_bar.bottom() - window.top();
        }
    }

    fn show_file_menu(&mut self, ui: &mut Ui, frame: Option<&eframe::Frame>) {
        let context = ui.ctx().clone();
        let has_layers = !self.map.layers().is_empty();
        let item_with = |ui: &mut Ui, text: &str, keys: &str, is_possible: bool, hint: &str| {
            let button = egui::Button::new(text).shortcut_text(keys);
            let button = ui.add_enabled(is_possible, button);
            // Without the keys.
            name(&button, text);
            let clicked = button.on_hover_text(hint).clicked();
            if clicked {
                ui.close();
            }
            clicked
        };
        let item = |ui: &mut Ui, text: &str, is_possible: bool, hint: &str| {
            item_with(ui, text, "", is_possible, hint)
        };
        let keys = shortcut(&context, Modifiers::COMMAND, Key::O);
        let hint = "Add files as layers, or open a project in place of the map";
        if item_with(ui, "Open", &keys, self.asking.is_none(), hint) {
            self.ask_for_files(&context, frame);
        }
        let hint = "Add a folder of rasters that lie side by side as one layer";
        if item(ui, "Open a folder of tiles", self.asking.is_none(), hint) {
            self.ask_for_folder(&context, frame);
        }
        let recent = self.recent.clone();
        ui.add_enabled_ui(!recent.is_empty(), |ui| {
            ui.menu_button("Recent", |ui| {
                if let Some(file) = show_recent(ui, &recent) {
                    self.waiting.push_back(file);
                    ui.close();
                }
            });
        });
        let can_save = self.can_save_project();
        let hint = match &self.project {
            Some(current) => format!("Save the map as {}", current.file.display()),
            None => {
                "Save the layers, their order and styles, and the view, as a file to open again"
                    .into()
            }
        };
        let keys = shortcut(&context, Modifiers::COMMAND, Key::S);
        if item_with(ui, "Save project", &keys, can_save, &hint) {
            self.save_project(false, None, &context, frame);
        }
        let keys = shortcut(&context, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let hint = "Save the map as a new project";
        if item_with(ui, "Save project as", &keys, can_save, hint) {
            self.save_project(true, None, &context, frame);
        }
        let hint = "Copy the project, the files of its layers and the findings with their photos to one folder or zip, to hand to somebody else";
        if item(ui, "Pack to share", has_layers, hint) {
            self.panels[PACK].is_open = true;
            self.designer.is_open = false;
        }
        let can_empty = has_layers || self.project.is_some();
        if item(ui, "New", can_empty, "Empty the map, to start again") {
            self.leave(Leaving::New, &context);
        }
        ui.separator();
        let can_save =
            self.here.view.is_some() && self.saving.is_none() && self.picturing.is_none();
        if item(
            ui,
            "Save picture",
            can_save,
            "Save what the map shows as a PNG file",
        ) {
            self.save_picture(&context, frame);
        }
        let hint = "Make tiles of the map for a web site or an app on a phone";
        if item(ui, "Save map tiles", has_layers, hint) {
            self.panels[MAP_TILES].is_open = true;
            self.designer.is_open = false;
        }
        ui.separator();
        if item(
            ui,
            "Settings",
            true,
            "Your own settings, kept on this computer",
        ) {
            self.settings_page = true;
        }
        let hint = "Which version this is, and the licences of everything inside";
        if item(ui, "About Geotiffy", true, hint) {
            self.about = Some(About::new(&context));
        }
    }

    fn show_buttons(&mut self, ui: &mut Ui, frame: Option<&eframe::Frame>) {
        let button = |ui: &mut Ui, text: &str, is_possible: bool, hint: &str| {
            ui.add_enabled(is_possible, egui::Button::new(text))
                .on_hover_text(hint)
                .clicked()
        };
        ui.menu_button("File", |ui| self.show_file_menu(ui, frame));
        let jobs = ui.menu_button("Jobs", |ui| {
            if let Some(job) = guide::choose(ui) {
                self.starting = Some(job);
                ui.close();
            }
        });
        let hint = "What surveyors do most, step by step";
        jobs.response.on_hover_text(hint);
        ui.separator();
        let all = self.everything();
        let hint = "Show every layer whole (Home)";
        if button(ui, "Zoom to all", all.is_some(), hint)
            && let Some(all) = all
        {
            match &mut self.here.scene {
                Some(scene) => scene.see_all(),
                None => self.here.view = Some(View::of(&all, self.here.canvas.size())),
            }
        }
        let can_go_back = self.here.history.can_go_back();
        if button(ui, "Back", can_go_back, "The view before this one")
            && let Some(view) = &mut self.here.view
        {
            self.here.history.back(view);
        }
        let can_go_forward = self.here.history.can_go_forward();
        if button(ui, "Forward", can_go_forward, "The view after this one")
            && let Some(view) = &mut self.here.view
        {
            self.here.history.forward(view);
        }
        // What works on the map waits while the page "Layouts" is in its place.
        let has_map = !self.designer.is_open;
        self.show_3d_button(ui, has_map);
        let has_view = has_map && self.here.view.is_some();
        let split = egui::Button::new("Split").selected(self.second.is_some());
        let split = ui.add_enabled(has_view, split);
        Popup::menu(&split).show(|ui| self.show_split_menu(ui));
        split.on_hover_text("Show a second view of the map, beside or below this one");
        ui.separator();
        let measure = egui::Button::new("Measure").selected(self.here.measuring.is_some());
        let measure = ui.add_enabled(has_view, measure);
        // Panels have a button "Measure" too.
        name(&measure, "Measure on the map");
        Popup::menu(&measure).show(|ui| self.show_measure_menu(ui));
        measure.on_hover_text("Measure a length or an area on the map");
        let layouts = egui::Button::new("Layouts").selected(self.designer.is_open);
        let hint =
            "Pages to print: maps with their legends, scale bars, north arrows, texts and pictures";
        if ui.add(layouts).on_hover_text(hint).clicked() {
            self.designer.is_open = !self.designer.is_open;
        }
        let mut panels = VIEW_PANELS.iter();
        let is_on = panels.any(|(_, panel, _)| self.panels_open[*panel]);
        let view = ui.add(egui::Button::new("View").selected(is_on));
        Popup::menu(&view).show(|ui| self.show_view_menu(ui));
        view.on_hover_text(
            "Findings, bookmarks, a small map of everything, decorations and the background",
        );
        background::choose_colour(ui, &mut self.background);
        let is_writing = |saving: &super::Saving| saving.is_writing.load(Ordering::Relaxed);
        if self.moving.is_some()
            || self.saving.as_ref().is_some_and(is_writing)
            || self.exporting.making.writing.is_some()
            || self.analysing.computing.making.writing.is_some()
            || self.editing.is_saving()
            || (self.saving_features.as_ref()).is_some_and(|saving| saving.is_writing())
            || self.saving_project.is_some()
            || self.loading_project.is_some()
        {
            ui.spinner();
        }
    }

    fn show_split_menu(&mut self, ui: &mut Ui) {
        for (text, split, hint) in [
            (
                "Beside",
                Split::Beside,
                "Two views of the map, side by side",
            ),
            (
                "Below",
                Split::Below,
                "Two views of the map, one above the other",
            ),
        ] {
            let is_chosen = (self.second.as_ref()).is_some_and(|it| it.split == split);
            let button = egui::Button::new(text).selected(is_chosen);
            if ui.add(button).on_hover_text(hint).clicked() {
                self.split(split);
                ui.close();
            }
        }
    }

    fn show_measure_menu(&mut self, ui: &mut Ui) {
        for (text, kind, hint) in [
            ("Length", Kind::Length, "Click along a line on the map"),
            ("Area", Kind::Area, "Click around an area on the map"),
        ] {
            let is_chosen = (self.here.measuring.as_ref()).is_some_and(|it| it.kind == kind);
            let button = ui.add(egui::Button::new(text).selected(is_chosen));
            name(&button, &format!("Measure {}", text.to_lowercase()));
            if button.on_hover_text(hint).clicked() {
                self.here.measuring = (!is_chosen).then(|| Measuring::new(kind));
                self.stop_drawing_but(None);
                ui.close();
            }
        }
    }

    /// What is needed less often.
    fn show_view_menu(&mut self, ui: &mut Ui) {
        let top = (self.map.layers().iter())
            .find(|layer| layer.is_visible && self.position(layer.id()).is_some())
            .map(|layer| layer.id());
        let actual = ui.add_enabled(top.is_some(), egui::Button::new("Actual size"));
        let hint = "One pixel of the top layer for each pixel of the screen";
        if actual.on_hover_text(hint).clicked()
            && let Some(top) = top
        {
            let context = ui.ctx().clone();
            self.show_actual_size(top, &context);
            ui.close();
        }
        for (text, panel, hint) in VIEW_PANELS {
            let button = egui::Button::new(text).selected(self.panels_open[panel]);
            if ui.add(button).on_hover_text(hint).clicked() {
                self.toggling = Some(panel);
                ui.close();
            }
        }
        ui.add_enabled_ui(!self.designer.is_open, |ui| {
            background::choose(ui, &mut self.background);
        });
    }

    fn show_messages(&mut self, context: &egui::Context, window: Rect) {
        if self.messages.is_empty() {
            return;
        }
        egui::Area::new(Id::unique("messages"))
            .fixed_pos(window.left_bottom() + vec2(8.0, -8.0))
            .pivot(egui::Align2::LEFT_BOTTOM)
            .order(egui::Order::Foreground)
            .show(context, |ui| {
                ui.set_max_width((window.width() - 40.0).clamp(100.0, 560.0));
                let mut closed = None;
                if self.messages.len() > 1 && ui.button("Close all messages").clicked() {
                    return self.messages.clear();
                }
                egui::ScrollArea::vertical()
                    .max_height((window.height() * 0.4).max(60.0))
                    .stick_to_bottom(true)
                    .show_following(ui, |ui| {
                        for (index, message) in self.messages.iter().enumerate() {
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    if ui.small_button("Close").clicked() {
                                        closed = Some(index);
                                    }
                                    ui.add(egui::Label::new(message).wrap());
                                });
                            });
                        }
                    });
                if let Some(index) = closed {
                    self.messages.remove(index);
                }
            });
    }
}

/// What an empty map offers.
enum Hinted {
    File(PathBuf),
    Job(guide::SurveyJob),
}

/// What to do on an empty map: the jobs, and the files opened last, to open one of them again. Returns the one chosen.
fn show_hint(context: &egui::Context, window: Rect, recent: &[PathBuf]) -> Option<Hinted> {
    egui::Area::new(Id::unique("hint"))
        .fixed_pos(window.center())
        .pivot(egui::Align2::CENTER_CENTER)
        .show(context, |ui| {
            let text =
                RichText::new("Drop rasters, vector files or a project here, or choose File, Open")
                    .size(16.0);
            egui::Frame::popup(ui.style())
                .inner_margin(16.0)
                .show(ui, |ui| {
                    // It stays between the panels, however little room they leave.
                    let room = (window.size() - vec2(48.0, 48.0)).max(vec2(120.0, 80.0));
                    ui.set_max_width(room.x);
                    let whole = egui::ScrollArea::vertical().max_height(room.y);
                    whole
                        .show_following(ui, |ui| {
                            ui.add(egui::Label::new(text).wrap());
                            ui.add_space(12.0);
                            ui.weak("Or start with a job:");
                            let job = guide::choose(ui).map(Hinted::Job);
                            if recent.is_empty() {
                                return job;
                            }
                            ui.add_space(12.0);
                            ui.weak("Opened last:");
                            job.or(show_recent(ui, recent).map(Hinted::File))
                        })
                        .inner
                })
                .inner
        })
        .inner
}

/// The files and projects opened last. Returns the one chosen.
fn show_recent(ui: &mut Ui, recent: &[PathBuf]) -> Option<PathBuf> {
    let mut chosen = None;
    for file in recent {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let button = egui::Button::new(name.as_ref()).frame(false);
        if ui
            .add(button)
            .on_hover_text(file.display().to_string())
            .clicked()
        {
            chosen = Some(file.clone());
        }
    }
    chosen
}

/// Keys as the system names them: Ctrl+O on Windows and Linux, and with the symbol of the Command key on macOS.
pub(super) fn shortcut(context: &egui::Context, modifiers: Modifiers, key: Key) -> String {
    context.format_shortcut(&KeyboardShortcut::new(modifiers, key))
}

/// The keys of "Redo". On macOS as other programs there; Ctrl+Y works too.
pub(super) fn redo_shortcut(context: &egui::Context) -> String {
    match context.os() {
        egui::os::OperatingSystem::Mac => {
            shortcut(context, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
        }
        _ => shortcut(context, Modifiers::COMMAND, Key::Y),
    }
}

/// The key held for more: Ctrl, and the symbol of the Command key on macOS.
pub(super) fn command_key(context: &egui::Context) -> String {
    context.format_modifiers(Modifiers::COMMAND)
}

#[cfg(test)]
mod tests {
    use eframe::egui::os::OperatingSystem;

    use super::*;

    #[test]
    fn shortcuts_name_the_keys_of_each_system() {
        let context = egui::Context::default();
        context.set_os(OperatingSystem::Windows);
        assert_eq!(shortcut(&context, Modifiers::COMMAND, Key::O), "Ctrl+O");
        context.set_os(OperatingSystem::Mac);
        let mac = shortcut(&context, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        assert!(!mac.contains("Ctrl"), "{mac}");
        assert!(mac.contains('⌘') || mac.contains("Cmd"), "{mac}");
        // Also in the hints of the panels.
        assert_eq!(redo_shortcut(&context), mac);
        assert!(mac.contains(&command_key(&context)), "{mac}");
        context.set_os(OperatingSystem::Windows);
        assert_eq!(redo_shortcut(&context), "Ctrl+Y");
        assert_eq!(command_key(&context), "Ctrl");
    }
}
