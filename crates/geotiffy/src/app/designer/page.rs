//! The page in the middle of the page "Layouts": its items as the engine printed them, with handles to move and size the one
//! chosen, and the guides they snap to.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CursorIcon, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use geotiffy_core::{Area, ItemContent, MapPlace, PageItem};

use super::previews::{self, Preview};
use super::snapping::{self, Edges, Guides, Rectangle};
use super::{App, map_for, new_item};
use crate::app::sizes::units_of_bars;

/// How near a guide an edge snaps, and how near a handle the pointer takes it, in points of the window.
const SNAP_REACH: f32 = 6.0;
const HANDLE: f32 = 7.0;
/// The most and least points of the window to a millimetre of the page.
const ZOOM: (f32, f32) = (0.05, 40.0);

/// How the page lies in its room: `None` until it is first drawn, and after "Fit".
#[derive(Default)]
pub struct PageView {
    zoom: Option<Zoom>,
    gesture: Option<Gesture>,
    /// The guides snapped to in this drag.
    snapped: (Option<f64>, Option<f64>),
    /// Where the page was drawn last, with its room.
    drawn: Option<(Rect, Zoom)>,
}

#[derive(Clone, Copy)]
struct Zoom {
    /// Points of the window to a millimetre.
    scale: f32,
    /// Where the top left of the page is, from the top left of its room.
    origin: Vec2,
}

enum Gesture {
    /// Drawing the rectangle of a new item, from a corner in millimetres.
    Drawing { from: (f64, f64) },
    /// The item at this place moves, or some of its edges.
    Changing {
        place: usize,
        edges: Option<Edges>,
        start: Rectangle,
        from: (f64, f64),
    },
    /// What the map item at this place shows moves.
    MovingMap {
        place: usize,
        start: Area,
        from: (f64, f64),
    },
    /// The page moves in its room.
    Panning,
}

impl PageView {
    pub fn fit(&mut self) {
        self.zoom = None;
    }

    /// Where a place of the page, in millimetres from its top left, was in the window in the last frame.
    #[cfg(test)]
    pub fn on_screen(&self, at: (f64, f64)) -> Pos2 {
        let (room, zoom) = self.drawn.expect("the page is drawn");
        zoom.to_screen(room, at)
    }

    /// Points of the window to a millimetre of the page, in the last frame.
    #[cfg(test)]
    pub fn scale(&self) -> f32 {
        self.drawn.expect("the page is drawn").1.scale
    }
}

fn rectangle_of(item: &PageItem) -> Rectangle {
    Rectangle {
        x: item.x,
        y: item.y,
        width: item.width,
        height: item.height,
    }
}

impl Zoom {
    fn fitted(room: Rect, page: (f64, f64)) -> Zoom {
        let around = 24.0;
        let scale = ((room.width() - 2.0 * around) / page.0 as f32)
            .min((room.height() - 2.0 * around) / page.1 as f32)
            .clamp(ZOOM.0, ZOOM.1);
        let size = vec2(page.0 as f32, page.1 as f32) * scale;
        Zoom {
            scale,
            origin: (room.size() - size) / 2.0,
        }
    }

    fn to_screen(self, room: Rect, (x, y): (f64, f64)) -> Pos2 {
        room.min + self.origin + vec2(x as f32, y as f32) * self.scale
    }

    fn to_page(self, room: Rect, at: Pos2) -> (f64, f64) {
        let on_page = (at - room.min - self.origin) / self.scale;
        (f64::from(on_page.x), f64::from(on_page.y))
    }

    fn rect(&self, room: Rect, rectangle: &Rectangle) -> Rect {
        Rect::from_min_max(
            self.to_screen(room, (rectangle.x, rectangle.y)),
            self.to_screen(
                room,
                (
                    rectangle.x + rectangle.width,
                    rectangle.y + rectangle.height,
                ),
            ),
        )
    }
}

impl App {
    pub(super) fn show_page(&mut self, ui: &mut Ui, room: Rect) {
        let context = ui.ctx().clone();
        let place = self.designer.chosen;
        let Some(layout) = self.layouts.get(place) else {
            return;
        };
        let page_size = layout.page.size();
        let zoom = *(self.designer.page.zoom).get_or_insert_with(|| Zoom::fitted(room, page_size));
        let response = ui.allocate_rect(room, Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "The page"));
        let painter = ui.painter_at(room);
        painter.rect_filled(room, 0.0, Color32::from_gray(150));
        let page_rect = zoom.rect(
            room,
            &Rectangle {
                x: 0.0,
                y: 0.0,
                width: page_size.0,
                height: page_size.1,
            },
        );
        painter.rect_filled(
            page_rect.translate(vec2(3.0, 3.0)),
            0.0,
            Color32::from_black_alpha(60),
        );
        painter.rect_filled(page_rect, 0.0, Color32::WHITE);

        // The previews, printed at what the zoom asks for.
        let pixels_per_mm = f64::from(zoom.scale * context.pixels_per_point());
        let dots = previews::dots_per_inch(pixels_per_mm);
        let mut project = self.current_project();
        let can_print = !self.is_opening_project() && place < project.arranged.layouts.len();
        if can_print {
            let layout = project.arranged.layouts.swap_remove(place);
            project.arranged.layouts.clear();
            let map = {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                format!("{project:?}").hash(&mut hasher);
                // The project only names the files: whether one was written or read anew is known by its layer.
                for layer in self.map.layers() {
                    let id = layer.id();
                    let raster = self.shown.get(&id).map(|shown| shown.version.file);
                    let vector = self.vectors.get(&id).map(|shown| shown.version.file);
                    (raster, vector).hash(&mut hasher);
                }
                hasher.finish()
            };
            let printer = self.printer();
            let project = Arc::new(project);
            // The pages of its atlas, made anew when the map or the atlas changes.
            let atlas_key = {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                (
                    map,
                    serde_json::to_string(&layout.atlas).unwrap_or_default(),
                )
                    .hash(&mut hasher);
                hasher.finish()
            };
            let atlas = &mut self.designer.atlas;
            atlas.follow(&context, &project, (place, &layout), atlas_key);
            let (page, made) = (atlas.page(), atlas.number());
            let previews = self.designer.previews.of(
                &context,
                (&project, map),
                (&layout, &page, made),
                dots,
                &printer,
            );
            let layout = &self.layouts[place];
            for (item, preview) in layout.items.iter().zip(previews) {
                draw_item(&painter, room, &zoom, item, preview);
            }
        }
        let layout = &self.layouts[place];
        // The margins, which items snap to.
        let margin = layout.page.margin;
        if margin > 0.0 {
            let inside = zoom.rect(
                room,
                &Rectangle {
                    x: margin,
                    y: margin,
                    width: page_size.0 - 2.0 * margin,
                    height: page_size.1 - 2.0 * margin,
                },
            );
            let corners = [
                inside.left_top(),
                inside.right_top(),
                inside.right_bottom(),
                inside.left_bottom(),
                inside.left_top(),
            ];
            let stroke = Stroke::new(1.0, Color32::from_rgb(150, 190, 230));
            painter.extend(Shape::dashed_line(&corners, stroke, 4.0, 4.0));
        }

        // What the pointer does.
        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        let at = pointer.map(|pointer| zoom.to_page(room, pointer));
        let alt = context.input(|input| input.modifiers.alt);
        let space = context.input(|input| input.key_down(egui::Key::Space));
        let handle_under =
            |layout: &geotiffy_core::PrintLayout, chosen: Option<usize>, pointer: Pos2| {
                let item = chosen.and_then(|chosen| layout.items.get(chosen))?;
                let rectangle = rectangle_of(item);
                (Edges::HANDLES.into_iter()).find(|edges| {
                    let (x, y) = edges.handle(&rectangle);
                    zoom.to_screen(room, (x, y)).distance(pointer) <= HANDLE
                })
            };
        let item_under = |layout: &geotiffy_core::PrintLayout, (x, y): (f64, f64)| {
            (0..layout.items.len()).rev().find(|place| {
                let item = &layout.items[*place];
                x >= item.x && x <= item.x + item.width && y >= item.y && y <= item.y + item.height
            })
        };
        if let Some(pointer) = response.hover_pos()
            && self.designer.page.gesture.is_none()
        {
            let cursor = match handle_under(layout, self.designer.item, pointer) {
                _ if self.designer.adding.is_some() => CursorIcon::Crosshair,
                Some(edges) => match (edges.across, edges.down) {
                    (0, _) => CursorIcon::ResizeVertical,
                    (_, 0) => CursorIcon::ResizeHorizontal,
                    (across, down) if across == down => CursorIcon::ResizeNwSe,
                    _ => CursorIcon::ResizeNeSw,
                },
                None if at.and_then(|at| item_under(layout, at)).is_some() => CursorIcon::Move,
                None => CursorIcon::Default,
            };
            context.set_cursor_icon(cursor);
        }
        // The wheel zooms about the pointer, or over a map whose map moves, changes what it shows.
        let scroll = match response.hover_pos() {
            Some(_) => context.input(|input| input.smooth_scroll_delta.y),
            None => 0.0,
        };
        if scroll != 0.0
            && let (Some(pointer), Some(at)) = (response.hover_pos(), at)
        {
            let factor = (scroll * 0.002).exp();
            let over_map = (self.designer.moving_map)
                .then_some(self.designer.item)
                .flatten()
                .filter(|chosen| item_under(layout, at) == Some(*chosen));
            match over_map {
                Some(chosen) => self.scale_map_item(chosen, at, 1.0 / f64::from(factor)),
                None => {
                    let designer = &mut self.designer;
                    let zoom = designer.page.zoom.get_or_insert(zoom);
                    let scale = (zoom.scale * factor).clamp(ZOOM.0, ZOOM.1);
                    let anchor = pointer - room.min;
                    zoom.origin = anchor - (anchor - zoom.origin) * (scale / zoom.scale);
                    zoom.scale = scale;
                }
            }
        }
        let layout = &self.layouts[place];
        if response.drag_started_by(PointerButton::Middle)
            || (space && response.drag_started_by(PointerButton::Primary))
        {
            self.designer.page.gesture = Some(Gesture::Panning);
        } else if response.drag_started_by(PointerButton::Primary)
            && let Some(pointer) = response.interact_pointer_pos()
        {
            // Where the press began, not where the drag was first noticed.
            let pressed = context
                .input(|input| input.pointer.press_origin())
                .unwrap_or(pointer);
            let from = zoom.to_page(room, pressed);
            let chosen_map = self.designer.item.filter(|chosen| {
                self.designer.moving_map
                    && item_under(layout, from) == Some(*chosen)
                    && matches!(layout.items[*chosen].content, ItemContent::Map(_))
            });
            let area = chosen_map.and_then(|chosen| self.map_item_area(chosen));
            let designer = &mut self.designer;
            designer.page.gesture = if designer.adding.is_some() {
                Some(Gesture::Drawing { from })
            } else if let Some(chosen) = chosen_map {
                area.map(|start| Gesture::MovingMap {
                    place: chosen,
                    start,
                    from,
                })
            } else if let Some(edges) = handle_under(layout, designer.item, pressed) {
                let chosen = designer.item.expect("a handle is of the chosen item");
                Some(Gesture::Changing {
                    place: chosen,
                    edges: Some(edges),
                    start: rectangle_of(&layout.items[chosen]),
                    from,
                })
            } else if let Some(under) = item_under(layout, from) {
                designer.item = Some(under);
                Some(Gesture::Changing {
                    place: under,
                    edges: None,
                    start: rectangle_of(&layout.items[under]),
                    from,
                })
            } else {
                designer.item = None;
                None
            };
        }
        if response.dragged() {
            self.follow_gesture(&response, zoom, at, alt);
        }
        if response.drag_stopped() {
            self.end_gesture(at);
        }
        if response.clicked()
            && let Some(at) = at
        {
            match self.designer.adding.is_some() {
                true => self.add_item_at(at, None),
                false => self.designer.item = item_under(&self.layouts[place], at),
            }
        }

        // The chosen item, its handles, and the guides it snapped to.
        let layout = &self.layouts[place];
        let accent = ui.visuals().selection.stroke.color;
        if let Some(item) = self
            .designer
            .item
            .and_then(|chosen| layout.items.get(chosen))
        {
            let rect = zoom.rect(room, &rectangle_of(item));
            painter.rect_stroke(rect, 0.0, Stroke::new(1.5, accent), StrokeKind::Outside);
            for edges in Edges::HANDLES {
                let (x, y) = edges.handle(&rectangle_of(item));
                let middle = zoom.to_screen(room, (x, y));
                let square = Rect::from_center_size(middle, Vec2::splat(HANDLE));
                painter.rect_filled(square, 1.0, Color32::WHITE);
                painter.rect_stroke(square, 1.0, Stroke::new(1.0, accent), StrokeKind::Inside);
            }
        }
        if self.designer.page.gesture.is_some() {
            let guide = Stroke::new(1.0, Color32::from_rgb(230, 60, 160));
            let (across, down) = self.designer.page.snapped;
            if let Some(x) = across {
                let x = zoom.to_screen(room, (x, 0.0)).x;
                painter.line_segment([pos2(x, room.top()), pos2(x, room.bottom())], guide);
            }
            if let Some(y) = down {
                let y = zoom.to_screen(room, (0.0, y)).y;
                painter.line_segment([pos2(room.left(), y), pos2(room.right(), y)], guide);
            }
        }
        if let (Some(Gesture::Drawing { from }), Some(at)) = (&self.designer.page.gesture, at) {
            let rect = Rect::from_two_pos(zoom.to_screen(room, *from), zoom.to_screen(room, at));
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, accent), StrokeKind::Inside);
        }
        if self.designer.page.gesture.is_some() || !self.designer.previews.is_idle() {
            context.request_repaint();
        }
        self.designer.page.drawn = Some((room, self.designer.page.zoom.unwrap_or(zoom)));
    }

    fn follow_gesture(
        &mut self,
        response: &egui::Response,
        zoom: Zoom,
        at: Option<(f64, f64)>,
        alt: bool,
    ) {
        let designer = &mut self.designer;
        let Some(layout) = self.layouts.get_mut(designer.chosen) else {
            return;
        };
        let Some(at) = at else {
            return;
        };
        let reach = f64::from(SNAP_REACH / zoom.scale);
        match &designer.page.gesture {
            Some(Gesture::Panning) => {
                let zoom = designer.page.zoom.get_or_insert(zoom);
                zoom.origin += response.drag_delta();
            }
            Some(Gesture::Changing {
                place,
                edges,
                start,
                from,
            }) => {
                let others = (layout.items.iter().enumerate())
                    .filter(|(other, _)| other != place)
                    .map(|(_, item)| rectangle_of(item));
                let guides = Guides::of(layout.page.size(), layout.page.margin, others);
                let moved = (at.0 - from.0, at.1 - from.1);
                let snapped =
                    snapping::snap(*start, *edges, moved, (!alt).then_some(&guides), reach);
                if let Some(item) = layout.items.get_mut(*place) {
                    item.x = snapped.rectangle.x;
                    item.y = snapped.rectangle.y;
                    item.width = snapped.rectangle.width;
                    item.height = snapped.rectangle.height;
                }
                designer.page.snapped = (snapped.across, snapped.down);
            }
            Some(Gesture::MovingMap { place, start, from }) => {
                let Some(item) = layout.items.get_mut(*place) else {
                    return;
                };
                let per_mm = (start.width() / item.width, start.height() / item.height);
                let (dx, dy) = ((at.0 - from.0) * per_mm.0, (at.1 - from.1) * per_mm.1);
                if let ItemContent::Map(map) = &mut item.content {
                    map.place = MapPlace::Area {
                        west: start.west - dx,
                        east: start.east - dx,
                        south: start.south + dy,
                        north: start.north + dy,
                    };
                }
            }
            Some(Gesture::Drawing { .. }) | None => {}
        }
    }

    fn end_gesture(&mut self, at: Option<(f64, f64)>) {
        let gesture = self.designer.page.gesture.take();
        self.designer.page.snapped = (None, None);
        if let (Some(Gesture::Drawing { from }), Some(at)) = (gesture, at) {
            let rectangle = Rectangle {
                x: from.0.min(at.0),
                y: from.1.min(at.1),
                width: (at.0 - from.0).abs(),
                height: (at.1 - from.1).abs(),
            };
            // A drag of next to nothing is a click.
            match rectangle.width < 2.0 && rectangle.height < 2.0 {
                true => self.add_item_at(from, None),
                false => self.add_item_at(from, Some(rectangle)),
            }
        }
    }

    /// Adds the item being added: in `rectangle`, or of its own size from `at`.
    pub(super) fn add_item_at(&mut self, at: (f64, f64), rectangle: Option<Rectangle>) {
        let units = units_of_bars(self.measures());
        let designer = &mut self.designer;
        let (Some(adding), Some(layout)) = (
            designer.adding.clone(),
            self.layouts.get_mut(designer.chosen),
        ) else {
            return;
        };
        let rectangle = rectangle.unwrap_or_else(|| {
            let (width, height) = adding.kind.size();
            Rectangle {
                x: at.0,
                y: at.1,
                width,
                height,
            }
        });
        let rectangle = Rectangle {
            width: rectangle.width.max(snapping::SMALLEST),
            height: rectangle.height.max(snapping::SMALLEST),
            ..rectangle
        };
        let map = map_for(layout, designer.item);
        if let Some(item) = new_item(&adding, rectangle, layout, map.as_deref(), units) {
            layout.items.push(item);
            designer.item = Some(layout.items.len() - 1);
        }
        designer.adding = None;
    }

    /// What the map item at `place` of the chosen layout shows, as last printed.
    fn map_item_area(&self, place: usize) -> Option<Area> {
        self.designer.previews.area_of(place)
    }

    /// Makes the map item at `place` show `factor` times as much, about the place under `at` on the page.
    fn scale_map_item(&mut self, place: usize, at: (f64, f64), factor: f64) {
        let area = self.map_item_area(place);
        let Some(item) = (self.layouts.get_mut(self.designer.chosen))
            .and_then(|layout| layout.items.get_mut(place))
        else {
            return;
        };
        let ItemContent::Map(map) = &mut item.content else {
            return;
        };
        if let Some(scale) = &mut map.scale {
            *scale = (*scale * factor).clamp(1.0, 1e9);
            return;
        }
        let Some(area) = area else {
            return;
        };
        let across = (at.0 - item.x) / item.width;
        let down = (at.1 - item.y) / item.height;
        let x = area.west + across * area.width();
        let y = area.north - down * area.height();
        map.place = MapPlace::Area {
            west: x - (x - area.west) * factor,
            east: x + (area.east - x) * factor,
            south: y - (y - area.south) * factor,
            north: y + (area.north - y) * factor,
        };
    }
}

/// An item as last printed, or a box that says why it cannot be.
fn draw_item(
    painter: &egui::Painter,
    room: Rect,
    zoom: &Zoom,
    item: &PageItem,
    preview: Option<&Preview>,
) {
    let rect = zoom.rect(room, &rectangle_of(item));
    match preview {
        Some(Preview {
            problem: Some(problem),
            ..
        }) => {
            let colour = Color32::from_rgb(200, 60, 60);
            painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(200, 60, 60, 30));
            let step = 10.0;
            let mut shapes = Vec::new();
            let mut along = -rect.height();
            while along < rect.width() {
                let from = pos2(rect.left() + along, rect.bottom());
                let to = from + vec2(rect.height(), -rect.height());
                let clip = |point: Pos2| point.clamp(rect.min, rect.max);
                shapes.push(Shape::line_segment(
                    [clip(from), clip(to)],
                    Stroke::new(0.5, colour),
                ));
                along += step;
            }
            painter.extend(shapes);
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, colour), StrokeKind::Inside);
            let galley = painter.layout(
                problem.clone(),
                egui::FontId::proportional(11.0),
                Color32::from_rgb(120, 20, 20),
                (rect.width() - 8.0).max(40.0),
            );
            let text_at = rect.left_top() + vec2(4.0, 4.0);
            painter
                .with_clip_rect(rect.intersect(painter.clip_rect()))
                .galley(text_at, galley, Color32::BLACK);
        }
        Some(preview) => {
            if let Some(texture) = &preview.texture {
                // Stretched while it is printed again at another size.
                let stretch = match preview.item {
                    (width, height) if width > 0.0 && height > 0.0 => {
                        (item.width / width, item.height / height)
                    }
                    _ => (1.0, 1.0),
                };
                let shown = Rect::from_min_size(
                    zoom.to_screen(
                        room,
                        (
                            item.x + preview.at.0 * stretch.0,
                            item.y + preview.at.1 * stretch.1,
                        ),
                    ),
                    vec2(
                        (preview.size.0 * stretch.0) as f32,
                        (preview.size.1 * stretch.1) as f32,
                    ) * zoom.scale,
                );
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(texture.id(), shown, uv, Color32::WHITE);
            }
        }
        None => {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, Color32::from_gray(190)),
                StrokeKind::Inside,
            );
        }
    }
}
