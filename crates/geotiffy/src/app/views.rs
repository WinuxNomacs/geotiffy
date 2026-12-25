//! Two views of the map, beside or below each other. The view in use is `App.here` and the other is kept here: it is drawn by
//! swapping it in, drawing it, and swapping it back, so that what draws and takes clicks works on `here` for either view.

use std::collections::HashMap;

use eframe::egui::{self, Id, Rect, Ui, vec2};
use geotiffy_core::{LEAST_SHARE, LayerData, LayerId, Styled};

use super::reader::{Look, Source, Version, What};
use super::view::View;
use super::{App, MapView, VIEWS, vectors};

/// How the window parts the map between two views.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Split {
    Beside,
    Below,
}

/// The view that is not in use, and how the two share the window.
pub struct Second {
    pub other: MapView,
    pub split: Split,
    /// What the first view takes of the window, the one on the left or at the top.
    pub share: f32,
    /// The number of the first view.
    pub first: usize,
    /// Whether each view follows the other: the one in use leads.
    pub follows: bool,
    /// How wide the bars of the views were in the last frame.
    pub bar_width: f32,
}

/// Between the views, in points.
const GAP: f32 = 2.0;

/// Where the line between the views can be taken, in points.
const LINE: f32 = 8.0;

impl Second {
    /// The places of the first view, the second, and the line between them that can be dragged.
    pub fn places(&self, window: Rect) -> [Rect; 3] {
        let share = self.share.clamp(LEAST_SHARE, 1.0 - LEAST_SHARE);
        match self.split {
            Split::Beside => {
                let x = window.left() + window.width() * share;
                [
                    window.with_max_x(x - GAP / 2.0),
                    window.with_min_x(x + GAP / 2.0),
                    Rect::from_x_y_ranges(x - LINE / 2.0..=x + LINE / 2.0, window.y_range()),
                ]
            }
            Split::Below => {
                let y = window.top() + window.height() * share;
                [
                    window.with_max_y(y - GAP / 2.0),
                    window.with_min_y(y + GAP / 2.0),
                    Rect::from_x_y_ranges(window.x_range(), y - LINE / 2.0..=y + LINE / 2.0),
                ]
            }
        }
    }
}

impl App {
    /// Shows a second view of the map beside or below the one in use, as a copy of it; with two views already, parts the
    /// window the other way.
    pub(super) fn split(&mut self, split: Split) {
        if let Some(second) = &mut self.second {
            second.split = split;
            return;
        }
        let number = 1 - self.here.number;
        let scene = self.here.scene.as_ref().and_then(|like| {
            let mut scene = self.new_scene(like.layer, Some(like), number)?;
            // Over the same heights, at the same height.
            scene.camera = like.camera;
            Some(scene)
        });
        let other = MapView {
            number,
            view: self.here.view,
            scene,
            ..MapView::default()
        };
        self.second = Some(Second {
            other,
            split,
            share: 0.5,
            first: self.here.number,
            follows: false,
            bar_width: 0.0,
        });
    }

    /// Closes a view, and the other takes the window. What the closed view wanted of what is shared is forgotten.
    pub(super) fn close_view(&mut self, number: usize, context: &egui::Context) {
        let Some(mut second) = self.second.take() else {
            return;
        };
        if self.here.number == number {
            std::mem::swap(&mut self.here, &mut second.other);
        }
        let closed = second.other.number;
        self.reader.want(closed, Vec::new());
        self.reader.forget_look(Look::View(closed));
        self.basemaps.forget_view(closed, context);
        // Without its bar, the view that stays would have no way to leave its theme: it shows the map as it is.
        self.set_view_theme(None);
        context.request_repaint();
    }

    /// Draws the view `here` with a theme of the map, or with the map as it is.
    pub(super) fn set_view_theme(&mut self, theme: Option<String>) {
        self.here.theme = theme;
        let layers: Vec<LayerId> = self.here.styled.drain().map(|(layer, _)| layer).collect();
        for layer in layers {
            self.set_view_look(layer, self.here.number);
        }
    }

    /// Does `draw` with the map shown as the theme of the view `here` shows it, and then as it was.
    pub(super) fn in_view_theme<R>(&mut self, draw: impl FnOnce(&mut Self) -> R) -> R {
        let theme = self.here.theme.as_deref();
        let Some(showing) = theme.and_then(|theme| self.map.showing_of(theme)) else {
            return draw(self);
        };
        let before = self.map.show_as(&showing);
        let drawn = draw(self);
        self.map.show_as(&before);
        drawn
    }

    /// The style that the view `here` draws a layer in, when its theme gives it one of its own.
    pub(super) fn style_in_view(&self, layer: LayerId) -> Option<&Styled> {
        self.here.styled.get(&layer).map(|styled| &styled.style)
    }

    /// How the view `here` asks for the tiles of a layer, and the version they are drawn in: its own, when its theme gives the
    /// layer a style of its own, or the map's.
    pub(super) fn look_in_view(&self, layer: LayerId, version: Version) -> (Look, Version) {
        match self.here.styled.get(&layer) {
            Some(styled) => (Look::View(self.here.number), styled.version),
            None => (Look::Map, version),
        }
    }

    /// Gives the reader the styles of the theme of the view `here` that differ from those of the map, and takes back those that
    /// no longer do. A layer is drawn anew for the view when its theme's style changes, or when the map's source of it does.
    pub(super) fn follow_view_styles(&mut self) {
        if (self.here.theme.as_ref())
            .is_some_and(|theme| !self.map.themes().iter().any(|it| &it.name == theme))
            && !self.is_opening_project()
        {
            // The theme has gone. A project that opens gives the map its themes once its layers are there.
            self.set_view_theme(None);
        }
        let mut wanted: HashMap<LayerId, (Styled, Version)> = HashMap::new();
        let theme = self.here.theme.as_ref();
        let theme = theme.and_then(|theme| self.map.themes().iter().find(|it| &it.name == theme));
        for kept in theme.iter().flat_map(|theme| &theme.layers) {
            let (Some(style), Some(layer)) = (&kept.style, self.map.layer(kept.layer)) else {
                continue;
            };
            let version = match (&layer.data, style) {
                (LayerData::Raster(raster), Styled::Raster(own)) if raster.style != **own => {
                    self.shown.get(&kept.layer).map(|shown| shown.version)
                }
                (LayerData::Vector(vector), Styled::Vector(own)) if vector.style != **own => {
                    self.vectors.get(&kept.layer).map(|shown| shown.version)
                }
                _ => None,
            };
            if let Some(version) = version {
                wanted.insert(kept.layer, (style.clone(), version));
            }
        }
        let gone: Vec<LayerId> = (self.here.styled.keys())
            .filter(|layer| !wanted.contains_key(layer))
            .copied()
            .collect();
        for layer in gone {
            self.here.styled.remove(&layer);
            self.set_view_look(layer, self.here.number);
        }
        for (layer, (style, map)) in wanted {
            let is_drawn = (self.here.styled.get(&layer))
                .is_some_and(|styled| styled.style == style && styled.map == map);
            if !is_drawn {
                let version = Version {
                    file: map.file,
                    style: 0,
                };
                let styled = ViewStyle {
                    style,
                    map,
                    version,
                };
                self.here.styled.insert(layer, styled);
                self.set_view_look(layer, self.here.number);
            }
        }
    }

    fn view_mut(&mut self, number: usize) -> Option<&mut MapView> {
        match self.here.number == number {
            true => Some(&mut self.here),
            false => (self.second.as_mut())
                .map(|second| &mut second.other)
                .filter(|it| it.number == number),
        }
    }

    /// Gives the reader what a view draws a layer from, when that is not the map's source of it: in the style of the view's
    /// theme, or without the features that the view shows above the ground in 3D.
    pub(super) fn set_view_look(&mut self, layer: LayerId, number: usize) {
        let look = Look::View(number);
        let styled = (self.view_mut(number))
            .and_then(|view| view.styled.get(&layer))
            .map(|styled| styled.style.clone());
        self.last_number += 1;
        let style_version = self.last_number;
        let source = match self.map.layer(layer).map(|layer| &layer.data) {
            Some(LayerData::Raster(_)) => {
                let (Some(Styled::Raster(style)), Some(shown)) = (styled, self.shown.get(&layer))
                else {
                    return self.reader.set_look(layer, look, None);
                };
                let version = Version {
                    file: shown.version.file,
                    style: style_version,
                };
                let source = shown.position.is_ok().then(|| Source {
                    version,
                    what: What::Raster {
                        file: shown.file.clone(),
                        style,
                        map: self.map.crs().cloned(),
                        has_wide_blocks: shown.has_wide_blocks,
                        shading: self.shading_of(layer).map(Box::new),
                    },
                });
                (version, source, shown.version)
            }
            Some(LayerData::Vector(vector)) => {
                let Some(shown) = self.vectors.get(&layer) else {
                    return self.reader.set_look(layer, look, None);
                };
                let left_out = shown.left_out.get(number).cloned().flatten();
                let (style, version) = match styled {
                    Some(Styled::Vector(style)) => (
                        *style,
                        Version {
                            file: shown.version.file,
                            style: style_version,
                        },
                    ),
                    _ if left_out.is_some() => (vector.style.clone(), shown.version),
                    _ => return self.reader.set_look(layer, look, None),
                };
                let source = shown.placed.as_ref().ok().map(|features| Source {
                    version,
                    what: What::Vector {
                        features: features.clone(),
                        style: vectors::for_tiles(style, self.pixels_per_point),
                        left_out,
                    },
                });
                (version, source, shown.version)
            }
            _ => return self.reader.set_look(layer, look, None),
        };
        let (version, source, map) = source;
        if let Some(styled) = (self.view_mut(number)).and_then(|view| view.styled.get_mut(&layer)) {
            styled.version = version;
            styled.map = map;
        }
        self.reader.set_look(layer, look, source);
    }

    /// The bar's list of themes, for the view with `number`.
    fn choose_view_theme(&mut self, ui: &mut Ui, number: usize) {
        if self.map.themes().is_empty() {
            return;
        }
        let Some(view) = self.view_mut(number) else {
            return;
        };
        let chosen = view.theme.clone();
        let names: Vec<String> = self
            .map
            .themes()
            .iter()
            .map(|theme| theme.name.clone())
            .collect();
        let mut picked = None;
        let label = ui.label("Theme:");
        egui::ComboBox::from_id_salt(("theme of the view", number))
            .selected_text(chosen.as_deref().unwrap_or("All layers"))
            .width(110.0)
            .truncate()
            .show_ui(ui, |ui| {
                let hint = "The map as it is, as the panel \"Layers\" shows it";
                if ui
                    .selectable_label(chosen.is_none(), "All layers")
                    .on_hover_text(hint)
                    .clicked()
                {
                    picked = Some(None);
                }
                for name in names {
                    let is_chosen = chosen.as_ref() == Some(&name);
                    if ui.selectable_label(is_chosen, &name).clicked() {
                        picked = Some(Some(name));
                    }
                }
            })
            .response
            .labelled_by(label.id)
            .on_hover_text(
                "Draw this view with a map theme: its layers shown, their opacity and styles",
            );
        if let Some(picked) = picked.filter(|picked| *picked != chosen) {
            let in_use = self.here.number;
            if number != in_use {
                self.swap_views();
            }
            self.set_view_theme(picked);
            if number != in_use {
                self.swap_views();
            }
            ui.ctx().request_repaint();
        }
    }

    /// Does `act` with each view as `here` in turn, the one in use first.
    pub(super) fn each_view(&mut self, mut act: impl FnMut(&mut Self)) {
        act(self);
        if self.second.is_some() {
            self.swap_views();
            act(self);
            self.swap_views();
        }
    }

    /// The other view becomes `here`, and `here` the other.
    pub(super) fn swap_views(&mut self) {
        if let Some(second) = &mut self.second {
            std::mem::swap(&mut self.here, &mut second.other);
        }
    }

    /// Draws both views, the one in use first, with the line between them and the bars of each.
    pub(super) fn show_views(&mut self, ui: &mut Ui, window: Rect) {
        let Some(second) = &self.second else {
            return;
        };
        let places = second.places(window);
        let place_of = |second: &Second, number: usize| match number == second.first {
            true => places[0],
            false => places[1],
        };
        self.take_view_in_use(ui, &places);
        let draw = |app: &mut Self, ui: &mut Ui| {
            let Some(second) = &app.second else {
                return;
            };
            let place = place_of(second, app.here.number);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(place)
                    .id_salt(("view", app.here.number)),
            );
            child.set_clip_rect(place.intersect(ui.clip_rect()));
            app.show_view(&mut child);
        };
        draw(self, ui);
        self.swap_views();
        self.drawing_other = true;
        self.follow_view_in_use();
        draw(self, ui);
        self.drawing_other = false;
        self.swap_views();
        let Some(second) = &mut self.second else {
            return;
        };
        // The line between the views, which sets their shares.
        let line = ui.interact(
            places[2],
            Id::unique("line between the views"),
            egui::Sense::drag(),
        );
        line.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Splitter, true, "Line between the views")
        });
        let line = line.on_hover_text("Drag to give one view more of the window");
        if line.hovered() || line.dragged() {
            ui.ctx().set_cursor_icon(match second.split {
                Split::Beside => egui::CursorIcon::ResizeHorizontal,
                Split::Below => egui::CursorIcon::ResizeVertical,
            });
        }
        if line.dragged() {
            let (moved, length) = match second.split {
                Split::Beside => (line.drag_delta().x, window.width()),
                Split::Below => (line.drag_delta().y, window.height()),
            };
            second.share =
                (second.share + moved / length.max(1.0)).clamp(LEAST_SHARE, 1.0 - LEAST_SHARE);
        }
        let gap = match second.split {
            Split::Beside => places[2].shrink2(vec2((LINE - GAP) / 2.0, 0.0)),
            Split::Below => places[2].shrink2(vec2(0.0, (LINE - GAP) / 2.0)),
        };
        let visuals = ui.visuals();
        ui.painter()
            .rect_filled(gap, 0.0, visuals.widgets.noninteractive.bg_stroke.color);
        // The view in use, which the toolbar, the panels and the keys act on.
        let in_use = place_of(second, self.here.number);
        let stroke = egui::Stroke::new(2.0, visuals.selection.stroke.color);
        ui.painter()
            .rect_stroke(in_use, 0.0, stroke, egui::StrokeKind::Inside);
        let numbers = [second.first, 1 - second.first];
        let mut width: f32 = 0.0;
        for (number, place) in numbers.into_iter().zip(places) {
            width = width.max(self.show_view_bar(ui.ctx(), number, place));
        }
        if let Some(second) = &mut self.second {
            second.bar_width = width;
        }
    }

    /// The view that a press or a scroll goes to is the view in use from now on. Over a panel, a bar or the toolbar, neither
    /// view takes it.
    fn take_view_in_use(&mut self, ui: &Ui, places: &[Rect; 3]) {
        let Some(second) = &self.second else {
            return;
        };
        let (is_used, at) = ui.input(|input| {
            let is_used = input.pointer.any_pressed()
                || input.smooth_scroll_delta() != egui::Vec2::ZERO
                || input.zoom_delta() != 1.0;
            (is_used, input.pointer.interact_pos())
        });
        let Some(at) = at.filter(|_| is_used) else {
            return;
        };
        if ui.ctx().layer_id_at(at) != Some(ui.layer_id()) || places[2].contains(at) {
            return;
        }
        let number = match places[0].contains(at) {
            true => second.first,
            false if places[1].contains(at) => 1 - second.first,
            false => return,
        };
        if number != self.here.number {
            self.swap_views();
        }
    }

    /// The bar in the top right corner of a view, below the toolbar where it would cover it: following the other view, and
    /// closing this one. Returns its width.
    fn show_view_bar(&mut self, context: &egui::Context, number: usize, place: Rect) -> f32 {
        let mut close = false;
        let width = self.second.as_ref().map_or(0.0, |second| second.bar_width);
        let mut top = place.top() + 8.0;
        let toolbar = self.toolbar;
        if toolbar.right() + 8.0 > place.right() - 8.0 - width && toolbar.top() <= top {
            top = top.max(toolbar.bottom() + 8.0);
        }
        let area = egui::Area::new(Id::unique(("bar of the view", number)))
            .fixed_pos(egui::pos2(place.right() - 8.0, top))
            .pivot(egui::Align2::RIGHT_TOP)
            .constrain(false)
            .show(context, |ui| {
                // Goes on in another row when the view is narrow.
                ui.set_max_width((place.width() - 32.0).max(120.0));
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        self.choose_view_theme(ui, number);
                        let Some(second) = &mut self.second else {
                            return;
                        };
                        let hint = "Keep both views on the same place: the one you use leads, and a 3D view's camera shows on a map";
                        let follow =
                            egui::Button::new("Follow the other view").selected(second.follows);
                        if ui.add(follow).on_hover_text(hint).clicked() {
                            second.follows = !second.follows;
                        }
                        let hint = "The other view takes the window";
                        close = ui.button("Close this view").on_hover_text(hint).clicked();
                    });
                });
            });
        if close {
            self.close_view(number, context);
        }
        area.response.rect.width()
    }

    /// Puts the view drawn now where the view in use is, when the views follow each other: two maps keep the same middle and
    /// scale, a 3D view looks at the middle of a map, a map has its middle where a 3D view looks, and two 3D views have the
    /// same camera.
    fn follow_view_in_use(&mut self) {
        let Some(second) = &self.second else {
            return;
        };
        if !second.follows {
            return;
        }
        let (leader, follower) = (&second.other, &mut self.here);
        match (&leader.scene, &mut follower.scene) {
            (Some(leader), Some(follower)) => {
                follower.camera = match leader.layer == follower.layer {
                    true => leader.camera,
                    false => geotiffy_core::Camera {
                        height: follower.camera.height,
                        ..leader.camera
                    },
                };
            }
            (Some(leader), None) => {
                if let Some(view) = &mut follower.view {
                    view.centre = leader.camera.target;
                }
            }
            (None, Some(follower)) => {
                if let Some(view) = leader.view {
                    follower.camera.target = view.centre;
                }
            }
            (None, None) => {
                if leader.view.is_some() {
                    follower.view = leader.view;
                }
            }
        }
    }

    /// Where the camera of the other view is on the map and where it looks, while the views follow each other and the other
    /// is in 3D.
    pub(super) fn camera_of_other(&self) -> Option<((f64, f64), (f64, f64))> {
        let second = self.second.as_ref().filter(|second| second.follows)?;
        let scene = second.other.scene.as_ref()?;
        let camera = &scene.camera;
        let (eye, _) = camera.on_map(&scene.ground, camera.sight(1.0).eye);
        Some((eye, camera.target))
    }

    /// Marks the camera of the other view on the map.
    pub(super) fn draw_camera_of_other(
        &self,
        ui: &Ui,
        painter: &egui::Painter,
        window: Rect,
        view: View,
    ) {
        let Some((eye, target)) = self.camera_of_other() else {
            return;
        };
        let colour = ui.visuals().selection.stroke.color;
        let (eye, target) = (view.to_window(window, eye), view.to_window(window, target));
        painter.line_segment([eye, target], egui::Stroke::new(2.0, colour));
        let ring = egui::Stroke::new(2.0, egui::Color32::WHITE);
        painter.circle(eye, 6.0, colour, ring);
    }
}

/// The style that a view's theme gives a layer, which differs from the map's.
pub struct ViewStyle {
    pub style: Styled,
    /// The version of the map's source of the layer that it was drawn from.
    pub map: Version,
    /// Of the view's own source of the layer.
    pub version: Version,
}

const _: () = assert!(VIEWS == 2, "a view's number and the other's add up to 1");
