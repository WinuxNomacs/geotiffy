//! The panel "Whole map": every layer the map shows, small, with the places of the views on it. A click or a drag there moves
//! the view in use.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Sense, Stroke, Ui, pos2, vec2};
use geotiffy_core::{Area, Crs, LayerId, Service, Shade, Style, VectorStyle};

use super::jobs::Job;
use super::saving::{self, Content};
use super::{App, MapView};

/// A drawing is asked for again this long after the last one, at the soonest, in seconds.
const AGAIN_AFTER: f64 = 0.5;

/// What it shows as it is drawn. It is drawn again when this changes.
#[derive(Clone, PartialEq)]
struct Seen {
    area: Area,
    width: usize,
    height: usize,
    crs: Option<Crs>,
    layers: Vec<(LayerId, f32, Option<u64>, Look)>,
}

#[derive(Clone, PartialEq)]
enum Look {
    Raster(PathBuf, Box<Style>, Option<(PathBuf, Shade)>),
    Basemap(Service),
    /// The features by where they are kept, which changes when they are edited.
    Vector(usize, VectorStyle),
}

impl Look {
    fn of(content: &Content) -> Look {
        match content {
            Content::Raster(file, style, shading) => Look::Raster(
                file.path().to_owned(),
                style.clone(),
                (shading.as_deref()).map(|(heights, shade)| (heights.path().to_owned(), *shade)),
            ),
            Content::Basemap(service, _) => Look::Basemap(service.clone()),
            Content::Vector(features, style) => {
                Look::Vector(Arc::as_ptr(features) as usize, style.clone())
            }
        }
    }
}

#[derive(Default)]
pub struct WholeMap {
    /// The picture, with the part of the map that it shows.
    shown: Option<(egui::TextureHandle, Area)>,
    /// What is being drawn, and what it is of.
    drawing: Option<(Job<Result<saving::Drawing, String>>, Seen)>,
    /// What the picture shown, or the one being drawn, is of, and when that was last looked at.
    asked: Option<(Seen, f64)>,
    /// What the picture shown is of.
    drawn: Option<Seen>,
    problem: Option<String>,
}

impl WholeMap {
    /// Lets go of the picture, as when the panel closes.
    pub fn forget(&mut self) {
        *self = WholeMap::default();
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.drawing.is_none()
    }

    /// The part of the map that the picture shows, and its size in pixels.
    #[cfg(test)]
    pub fn shown(&self) -> Option<(Area, [usize; 2])> {
        (self.shown.as_ref()).map(|(texture, area)| (*area, texture.resolution()))
    }

    /// The layers that it was last drawn with.
    #[cfg(test)]
    pub fn drawn_layers(&self) -> Vec<LayerId> {
        let drawn = self.drawn.iter().flat_map(|seen| &seen.layers);
        drawn.map(|(layer, ..)| *layer).collect()
    }
}

/// The size of a picture of an area within a box, keeping its shape.
fn fitted(area: &Area, room: egui::Vec2) -> egui::Vec2 {
    let shape = (area.width() / area.height()) as f32;
    match shape >= room.x / room.y {
        true => vec2(room.x, room.x / shape),
        false => vec2(room.y * shape, room.y),
    }
}

impl App {
    /// The map as the panel draws it: every layer it shows, as the map styles it, over the extent of all of them.
    fn whole_order(&self, area: Area, width: usize, height: usize) -> (saving::Order, Seen) {
        let pixels_per_point = self.pixels_per_point;
        let layers = self.map.layers().iter().rev();
        let layers = layers.filter(|layer| layer.is_seen_at(None));
        let mut seen = Vec::new();
        let mut parts = Vec::new();
        for layer in layers {
            let Some(content) = self.picture_content(layer, false, pixels_per_point) else {
                continue;
            };
            let version = (self.shown.get(&layer.id())).map(|shown| shown.version.file);
            seen.push((layer.id(), layer.opacity, version, Look::of(&content)));
            parts.push(saving::Part {
                content,
                opacity: layer.opacity,
                within: None,
            });
        }
        let crs = self.shown_crs().cloned();
        let order = saving::Order {
            layers: parts,
            web: self.basemaps.web.clone(),
            map: crs.clone(),
            area,
            width,
            height,
            line: None,
            scale: pixels_per_point,
            decorations: Default::default(),
        };
        let seen = Seen {
            area,
            width,
            height,
            crs,
            layers: seen,
        };
        (order, seen)
    }

    /// Takes in the picture once it is drawn, and asks for another when the map has changed, but never two at once.
    fn draw_whole_map(&mut self, context: &egui::Context, area: Area, size: egui::Vec2) {
        if let Some((drawing, _)) = &self.whole_map.drawing
            && let Some(drawn) = drawing.result()
            && let Some((_, seen)) = self.whole_map.drawing.take()
        {
            match drawn {
                Some(Ok(drawing)) => {
                    let picture = drawing.picture;
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [picture.width, picture.height],
                        &picture.rgba,
                    );
                    let texture =
                        context.load_texture("whole map", image, egui::TextureOptions::LINEAR);
                    self.whole_map.shown = Some((texture, seen.area));
                    self.whole_map.drawn = Some(seen);
                    self.whole_map.problem = None;
                }
                Some(Err(problem)) => self.whole_map.problem = Some(problem),
                None => self.whole_map.problem = Some("It could not be drawn.".into()),
            }
        }
        if self.whole_map.drawing.is_some() {
            return;
        }
        let now = context.input(|input| input.time);
        if let Some((_, at)) = &self.whole_map.asked
            && now - at < AGAIN_AFTER
        {
            let left = AGAIN_AFTER - (now - at);
            context.request_repaint_after(std::time::Duration::from_secs_f64(left));
            return;
        }
        let pixels = |points: f32| ((points * self.pixels_per_point).round() as usize).max(1);
        let (width, height) = (pixels(size.x), pixels(size.y));
        let (order, seen) = self.whole_order(area, width, height);
        let is_same = (self.whole_map.asked.as_ref()).is_some_and(|(asked, _)| *asked == seen);
        self.whole_map.asked = Some((seen.clone(), now));
        if is_same {
            return;
        }
        let job = Job::start(context, move || saving::draw(&order));
        self.whole_map.drawing = Some((job, seen));
    }

    /// The picture of the whole map, with the place of each view on it.
    pub(super) fn show_whole_map(&mut self, ui: &mut Ui) {
        let Some(area) = self
            .everything()
            .filter(|all| all.width() > 0.0 && all.height() > 0.0)
        else {
            self.whole_map.forget();
            ui.weak("The map has no layers yet.");
            return;
        };
        let room = vec2(ui.available_width(), ui.available_width()).max(vec2(40.0, 40.0));
        let size = fitted(&area, room);
        self.draw_whole_map(&ui.ctx().clone(), area, size);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        super::panels::name(&response, "The whole map");
        let response = response.on_hover_text("Click or drag to move the view in use there");
        let painter = ui.painter_at(rect);
        let shown_area = match &self.whole_map.shown {
            Some((texture, drawn)) => {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(texture.id(), rect, uv, Color32::WHITE);
                *drawn
            }
            None => area,
        };
        let to_picture = |(x, y): (f64, f64)| {
            pos2(
                rect.left() + ((x - shown_area.west) / shown_area.width()) as f32 * rect.width(),
                rect.top() + ((shown_area.north - y) / shown_area.height()) as f32 * rect.height(),
            )
        };
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Inside,
        );
        let in_use = ui.visuals().selection.stroke.color;
        let views: Vec<&MapView> = std::iter::once(&self.here)
            .chain(self.second.as_ref().map(|second| &second.other))
            .collect();
        // The other view first, so that the view in use is drawn over it.
        for (place, view) in views.iter().enumerate().rev() {
            let colour = match place {
                0 => in_use,
                _ => ui.visuals().strong_text_color(),
            };
            let stroke = Stroke::new(2.0, colour);
            match &view.scene {
                Some(scene) => {
                    let camera = &scene.camera;
                    let (eye, _) = camera.on_map(&scene.ground, camera.sight(1.0).eye);
                    let (eye, target) = (to_picture(eye), to_picture(camera.target));
                    painter.line_segment([eye, target], stroke);
                    painter.circle(eye, 4.0, colour, Stroke::new(1.0, Color32::WHITE));
                    painter.circle_stroke(target, 3.0, stroke);
                }
                None => {
                    if let Some(shown) = view.view.map(|it| it.area(view.canvas)) {
                        let corners = Rect::from_two_pos(
                            to_picture((shown.west, shown.north)),
                            to_picture((shown.east, shown.south)),
                        );
                        // Never smaller than a dot.
                        let corners = corners
                            .expand2((vec2(3.0, 3.0) - corners.size() / 2.0).max(vec2(0.0, 0.0)));
                        painter.rect_stroke(corners, 0.0, stroke, egui::StrokeKind::Middle);
                    }
                }
            }
        }
        if let Some(problem) = &self.whole_map.problem {
            ui.add(egui::Label::new(egui::RichText::new(problem).weak().small()).wrap());
        }
        let pointer = response.interact_pointer_pos();
        if (response.clicked() || response.dragged())
            && let Some(pointer) = pointer
        {
            let place = (
                shown_area.west
                    + f64::from((pointer.x - rect.left()) / rect.width()) * shown_area.width(),
                shown_area.north
                    - f64::from((pointer.y - rect.top()) / rect.height()) * shown_area.height(),
            );
            self.move_view_to(place);
        }
    }

    /// Puts the middle of the view in use at a place of the map, its scale or distance kept.
    pub(super) fn move_view_to(&mut self, place: (f64, f64)) {
        match &mut self.here.scene {
            Some(scene) => scene.camera.target = place,
            None => {
                if let Some(view) = &mut self.here.view {
                    view.centre = place;
                }
            }
        }
    }
}
