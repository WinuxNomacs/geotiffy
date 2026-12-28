//! The 3D view: the heights of one raster layer, with the pictures of the layers of the 2D map over them. What it shows
//! and which tiles it wants is in `crates/scene`; the window adds the pointer, the keys, the labels and the compass.

use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{self, Pos2, Rect, Ui};
use eframe::{egui_wgpu, wgpu};
use geotiffy_core::{
    Area, Camera, EXAGGERATION, FIELD_OF_VIEW, FINEST_3D_LEVEL, HeightModel, HeightsProblem, In3d,
    LabelsAt, LayerData, LayerId, MOST_TILT, Picture, Ruler, Service, Shapes3d, Styled, TileGrid,
    TilePlace, Web,
};
use geotiffy_scene::{Frame, Made, NotMade, OpenGround, Seen, gpu, make_shapes, place_labels};

use super::App;
use super::background::{self, Background, Kind};
use super::basemaps::Basemaps;
use super::heights;
use super::jobs::Job;
use super::reader::{Version, Wanted};

pub use geotiffy_scene::{Draped, Lifting, MadeOf, OnCard, grid};
#[cfg(test)]
pub use gpu::Held;

type Key = geotiffy_scene::Key;

/// What the 3D view keeps for the graphics card, in the renderer of the window.
pub struct Resources {
    renderer: gpu::Renderer<Key>,
    shower: gpu::Shower,
}

/// Prepares the window to draw in 3D. Gives what tells which tiles are on the card.
pub fn install(state: &egui_wgpu::RenderState) -> OnCard {
    let renderer = gpu::Renderer::new(&state.device);
    let on_card = renderer.on_card();
    let shower = gpu::Shower::new(&state.device, state.target_format);
    let resources = Resources { renderer, shower };
    state.renderer.write().callback_resources.insert(resources);
    on_card
}

/// Where the picture of a frame of the 3D view comes, once it is read from the graphics card.
pub type PictureSlot = Arc<Mutex<Option<Result<Picture, String>>>>;

/// The 3D view of the map in a view of the window: the scene, with what the window adds to it.
pub struct Scene {
    scene: geotiffy_scene::Scene,
    /// The place under the pointer, with its height.
    pub pointed: Option<((f64, f64), f64)>,
    /// The ground as the last frame showed it.
    pub in_sight: Option<Arc<InSight>>,
    /// Whether a drag with the first button moves something over the ground, and not the ground.
    pub is_held: bool,
    /// Where to put the picture of the next frame, when one is wanted.
    to_read: Option<PictureSlot>,
    /// The labels written in the last frame, with their places in the window.
    pub labels_shown: Vec<(String, Pos2)>,
    /// Those of the frame that is read, in its pixels.
    pub labels_read: Option<LabelsAt>,
    /// What is being made of the vector layers drawn above the ground, by layer.
    jobs: Vec<(LayerId, Job<Result<Made, NotMade>>)>,
}

impl Deref for Scene {
    type Target = geotiffy_scene::Scene;

    fn deref(&self) -> &Self::Target {
        &self.scene
    }
}

impl DerefMut for Scene {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.scene
    }
}

impl Scene {
    /// Over the tiles of the 2D map, which `grid` lays out.
    pub fn new(
        layer: LayerId,
        band: usize,
        version: Version,
        extent: Area,
        grid: TileGrid,
        ruler: Option<&Ruler>,
        on_card: OnCard,
    ) -> Self {
        Scene {
            scene: geotiffy_scene::Scene::new(layer, band, version, extent, grid, ruler, on_card),
            pointed: None,
            in_sight: None,
            is_held: false,
            to_read: None,
            labels_shown: Vec::new(),
            labels_read: None,
            jobs: Vec::new(),
        }
    }

    /// Follows the vector layers that may be drawn above the ground, from the bottom up: makes their shapes anew when they
    /// have changed, and takes those that are made.
    pub fn lift(&mut self, context: &egui::Context, liftings: Vec<Lifting>) {
        let to_make = self.scene.lift(liftings);
        let scene = &self.scene;
        self.jobs.retain(|(layer, _)| scene.lifts(*layer));
        for lifting in to_make {
            let layer = lifting.layer;
            self.jobs.retain(|(other, _)| *other != layer);
            let job = Job::start(context, move || make_shapes(lifting));
            self.jobs.push((layer, job));
        }
        let mut index = 0;
        while index < self.jobs.len() {
            match self.jobs[index].1.result() {
                Some(made) => {
                    let (layer, _) = self.jobs.remove(index);
                    self.scene.made(layer, made);
                }
                None => index += 1,
            }
        }
    }

    /// Whether shapes of the vector layers are still being made.
    #[cfg(test)]
    pub fn is_lifting(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// Has the next frame read from the graphics card, as it is drawn, into the slot that this gives.
    pub fn read_picture(&mut self) -> PictureSlot {
        let slot = PictureSlot::default();
        self.to_read = Some(slot.clone());
        slot
    }

    /// What the renderer draws behind the ground.
    fn backdrop(&self, background: Background, is_dark: bool) -> gpu::Backdrop {
        match background.kind {
            Kind::Grid => {
                let [floor, lines, strong] = background::grid_colours(is_dark).map(|colour| {
                    let [red, green, blue, _] = colour.to_array();
                    [red, green, blue]
                });
                gpu::Backdrop::Grid {
                    height: self.grid_floor(),
                    floor,
                    lines,
                    strong,
                }
            }
            Kind::Sky => gpu::Backdrop::Sky,
            Kind::Space => gpu::Backdrop::Space,
            Kind::Plain | Kind::Colour => {
                let colour = match background.kind {
                    Kind::Plain => background::plain(is_dark),
                    _ => background.colour,
                };
                let [red, green, blue, _] = colour.to_array();
                gpu::Backdrop::Colour([red, green, blue])
            }
        }
    }

    /// Shows the scene in `window`, follows the pointer and the keys, and says which tiles to read.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        response: &egui::Response,
        window: Rect,
        background: Background,
        has_keys: bool,
    ) -> Vec<Wanted> {
        let context = ui.ctx().clone();
        let pixels_per_point = f64::from(context.pixels_per_point());
        let size = (
            (f64::from(window.width()) * pixels_per_point)
                .round()
                .max(1.0),
            (f64::from(window.height()) * pixels_per_point)
                .round()
                .max(1.0),
        );
        self.follow_input(ui, response, window, has_keys);
        // Those that the renderer has let go are read again.
        self.scene.forget_what_the_card_let_go();
        let mut frame = self.scene.frame(size);
        let wanted = std::mem::take(&mut frame.wanted);
        let in_sight = InSight {
            seen: self.scene.seen(&frame),
            grid: self.grid,
            coarsest: self.grid.coarsest(&self.extent),
            lifted: self.scene.lifted_shapes(),
        };
        self.pointed = (response.hover_pos()).and_then(|pointer| in_sight.place(window, pointer));
        let in_sight = Arc::new(in_sight);
        self.in_sight = Some(in_sight.clone());
        let read = self.to_read.take();
        if read.is_some() {
            let pixels = (size.0 as usize, size.1 as usize);
            let labels = self.scene.labels();
            let scale = pixels_per_point as f32;
            self.labels_read = Some(place_labels(labels, &in_sight.seen, pixels, scale));
        }
        let paint = Paint {
            backdrop: self.backdrop(background, ui.visuals().dark_mode),
            frame,
            read,
            number: self.number,
        };
        let callback = egui_wgpu::Callback::new_paint_callback(window, paint);
        ui.painter().with_clip_rect(window).add(callback);
        self.show_labels(ui, window, &in_sight);
        self.show_compass(ui, window);
        let mut told = Vec::from_iter(self.scene.lifting_problem().cloned());
        if self.scene.heights_problem() == Some(&HeightsProblem::NotSaid) {
            told.push("Say it at \"The ground counts from:\", over the map.".to_owned());
        }
        if let (true, Some(problem)) = (told.is_empty(), &self.problem) {
            told.push(format!("Part of it cannot be shown: {problem}"));
        }
        told.extend(self.scene.about_heights());
        if !told.is_empty() {
            egui::Area::new(egui::Id::unique(("problem in 3D", self.number)))
                .fixed_pos(window.left_bottom() + egui::vec2(8.0, -12.0))
                .pivot(egui::Align2::LEFT_BOTTOM)
                .show(&context, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        for line in told {
                            ui.label(line);
                        }
                    });
                });
        }
        if !wanted.is_empty() {
            // Pictures on their way are taken in by the next frame.
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
        wanted
    }

    /// Dragging moves the ground with the pointer, dragging with the other button turns and tilts the camera, and the
    /// wheel goes nearer to or further from the place under the pointer. The keys do the same as on the 2D map, and turn
    /// and tilt.
    /// Without `has_keys`, the keys are for the other view.
    fn follow_input(&mut self, ui: &Ui, response: &egui::Response, window: Rect, has_keys: bool) {
        let aspect = f64::from(window.width()) / f64::from(window.height().max(1.0));
        let sight = self.camera.sight(aspect);
        if response.dragged_by(egui::PointerButton::Primary) && !self.is_held {
            // Where the pointer is can be unknown for a moment, as when it has left the window.
            let pointer = response.interact_pointer_pos().unwrap_or(window.center());
            let before = pointer - response.drag_delta();
            let on_plane = |at: egui::Pos2| on_plane(&Camera::ray(&sight, ndc(window, at)));
            if let (Some(from), Some(to)) = (on_plane(before), on_plane(pointer)) {
                let (across, down) = self.ground.metres_per_unit;
                let extent = self.extent;
                let target = &mut self.camera.target;
                target.0 = (target.0 - (to[0] - from[0]) / across).clamp(extent.west, extent.east);
                target.1 = (target.1 - (to[1] - from[1]) / down).clamp(extent.south, extent.north);
            }
        }
        if response.drag_stopped() && !self.is_held {
            self.stand_on_ground();
        }
        if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            let delta = response.drag_delta();
            self.camera.heading = (self.camera.heading - f64::from(delta.x) * 0.008)
                .rem_euclid(std::f64::consts::TAU);
            self.camera.tilt =
                (self.camera.tilt - f64::from(delta.y) * 0.006).clamp(0.0, MOST_TILT);
        }
        if response.hovered() {
            let (scroll, pinch) =
                ui.input(|input| (input.smooth_scroll_delta().y, input.zoom_delta()));
            let factor = (-f64::from(scroll) / 260.0).exp() / f64::from(pinch);
            if factor != 1.0 {
                let pointed = self.pointed;
                self.zoom(factor, pointed);
            }
        }
        if !has_keys || ui.memory(|memory| memory.focused().is_some()) {
            return;
        }
        let pressed = |key: egui::Key| crate::app::keyboard::is_pressed_alone(ui, key);
        // A quarter of the way to the place looked at, along the ground, ahead or to the side.
        let step = self.camera.distance * self.camera.tilt.sin().max(0.3) / 4.0;
        let (sin, cos) = self.camera.heading.sin_cos();
        let mut moved = false;
        for (key, (ahead, aside)) in [
            (egui::Key::ArrowUp, (1.0, 0.0)),
            (egui::Key::ArrowDown, (-1.0, 0.0)),
            (egui::Key::ArrowRight, (0.0, 1.0)),
            (egui::Key::ArrowLeft, (0.0, -1.0)),
        ] {
            if pressed(key) {
                let (across, down) = self.ground.metres_per_unit;
                let extent = self.extent;
                let target = &mut self.camera.target;
                target.0 = (target.0 + step * (ahead * sin + aside * cos) / across)
                    .clamp(extent.west, extent.east);
                target.1 = (target.1 + step * (ahead * cos - aside * sin) / down)
                    .clamp(extent.south, extent.north);
                moved = true;
            }
        }
        if moved {
            self.stand_on_ground();
        }
        if pressed(egui::Key::Plus) || pressed(egui::Key::Equals) {
            self.zoom(0.5, None);
        }
        if pressed(egui::Key::Minus) {
            self.zoom(2.0, None);
        }
        for (key, by) in [(egui::Key::Q, 0.2), (egui::Key::E, -0.2)] {
            if pressed(key) {
                self.camera.heading = (self.camera.heading + by).rem_euclid(std::f64::consts::TAU);
            }
        }
        for (key, by) in [(egui::Key::PageUp, 0.1), (egui::Key::PageDown, -0.1)] {
            if pressed(key) {
                self.camera.tilt = (self.camera.tilt + by).clamp(0.0, MOST_TILT);
            }
        }
        if pressed(egui::Key::Home) {
            self.see_all();
        }
    }

    /// Writes the labels of the features drawn above the ground at their places in the window, the nearest first, leaving
    /// out those that the ground is in front of and those that would lie over another.
    fn show_labels(&mut self, ui: &Ui, window: Rect, in_sight: &InSight) {
        self.labels_shown.clear();
        let size = (
            window.width().round() as usize,
            window.height().round() as usize,
        );
        let placed = place_labels(self.scene.labels(), &in_sight.seen, size, 1.0);
        let painter = ui.painter().with_clip_rect(window);
        for placed in &placed.placed {
            let label = &placed.label;
            let font = egui::FontId::proportional(label.size);
            let corner = window.min + egui::vec2(placed.corner.0, placed.corner.1);
            let [red, green, blue] = label.edge();
            let edge = egui::Color32::from_rgb(red, green, blue);
            let edged = painter.layout_no_wrap(placed.text.clone(), font.clone(), edge);
            for (x, y) in [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let offset = egui::vec2(x as f32, y as f32);
                painter.galley(corner + offset, edged.clone(), edge);
            }
            let [red, green, blue] = label.colour;
            let colour = egui::Color32::from_rgb(red, green, blue);
            let galley = painter.layout_no_wrap(placed.text.clone(), font, colour);
            painter.galley(corner, galley, colour);
            let at = window.min + egui::vec2(placed.at.0, placed.at.1);
            self.labels_shown.push((placed.text.clone(), at));
        }
    }

    /// A compass at the bottom right of the view, above the credits of basemaps, whose needle points north. A click turns
    /// north up.
    fn show_compass(&mut self, ui: &mut Ui, window: Rect) {
        const RADIUS: f32 = 18.0;
        let middle = window.right_bottom() + egui::vec2(-RADIUS - 12.0, -RADIUS - 40.0);
        let rect = Rect::from_center_size(middle, egui::Vec2::splat(RADIUS * 2.0));
        let response = ui
            .interact(
                rect,
                egui::Id::unique(("compass in 3D", self.number)),
                egui::Sense::click(),
            )
            .on_hover_text("North. Click to turn north up");
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Turn north up"));
        if response.clicked() {
            self.camera.heading = 0.0;
        }
        let visuals = ui.style().interact(&response);
        let painter = ui.painter().with_clip_rect(window);
        painter.circle(
            middle,
            RADIUS,
            ui.visuals().window_fill.gamma_multiply(0.85),
            visuals.bg_stroke,
        );
        // Up the screen is the way the camera looks.
        let (sin, cos) = self.camera.heading.sin_cos();
        let north = egui::vec2(-sin as f32, -cos as f32);
        let side = egui::vec2(-north.y, north.x) * RADIUS * 0.22;
        let tip = |length: f32| middle + north * RADIUS * length;
        let half = |end: egui::Pos2, colour: egui::Color32| {
            egui::Shape::convex_polygon(
                vec![end, middle + side, middle - side],
                colour,
                egui::Stroke::NONE,
            )
        };
        painter.add(half(tip(-0.5), ui.visuals().weak_text_color()));
        painter.add(half(tip(0.5), egui::Color32::from_rgb(214, 64, 52)));
        painter.text(
            tip(0.72),
            egui::Align2::CENTER_CENTER,
            "N",
            egui::FontId::proportional(10.0),
            visuals.text_color(),
        );
    }
}

/// The ground of the 3D view as the last frame showed it: where a point of the window lies on it, and where a place on it
/// shows in the window.
pub struct InSight {
    seen: Seen,
    grid: TileGrid,
    coarsest: i32,
    /// What was drawn above the ground.
    lifted: Vec<Arc<Shapes3d>>,
}

impl InSight {
    /// The place on the ground under a point of the window, with its height. `None` over the sky.
    pub fn place(&self, window: Rect, point: Pos2) -> Option<((f64, f64), f64)> {
        let at = point - window.min;
        (self.seen).ground_at(size_of(window), (f64::from(at.x), f64::from(at.y)))
    }

    /// The height of the ground at a place, from the tile drawn there. `None` where none is, or it has no height.
    pub fn height_at(&self, (x, y): (f64, f64)) -> Option<f64> {
        (FINEST_3D_LEVEL..=self.coarsest).find_map(|level| {
            let side = self.grid.side(level);
            let (column, row) = (
                (x - self.grid.corner.0) / side,
                (self.grid.corner.1 - y) / side,
            );
            // On the line between two tiles, either can be the one drawn.
            let both = |at: f64| {
                let first = at.floor() as i64;
                [first, if at == at.floor() { first - 1 } else { first }]
            };
            (both(row).into_iter())
                .flat_map(|y| both(column).map(|x| TilePlace { level, x, y }))
                .find_map(|tile| self.seen.tiles.get(&tile)?.height_at((x, y)))
        })
    }

    /// Where a place at a height shows in the window. `None` behind the camera, or too near it to be drawn.
    pub fn to_window(&self, window: Rect, place: (f64, f64), height: f64) -> Option<Pos2> {
        let (x, y) = self.seen.to_pixel(size_of(window), place, height)?;
        Some(window.min + egui::vec2(x as f32, y as f32))
    }

    /// How far a place at a height is from the eye, in metres as the view has them.
    pub fn distance(&self, place: (f64, f64), height: f64) -> f64 {
        self.seen.distance(place, height)
    }

    /// What is drawn above the ground under a point of the window: its place on the map and its height. Surfaces are met by
    /// the ray through the point, lines and points where they are drawn within a few points of it. The nearest counts.
    pub fn lifted_at(&self, window: Rect, point: Pos2) -> Option<((f64, f64), f64)> {
        let ray = Camera::ray(&self.seen.sight, ndc(window, point));
        let mut nearest: Option<(f64, (f64, f64), f64)> = None;
        let mut take = |distance: f64, place: (f64, f64), height: f64| {
            if nearest.is_none_or(|(before, _, _)| distance < before) {
                nearest = Some((distance, place, height));
            }
        };
        for shapes in &self.lifted {
            let on_map = |at: [f32; 3]| {
                let place = (
                    shapes.origin.0 + f64::from(at[0]),
                    shapes.origin.1 + f64::from(at[1]),
                );
                (place, f64::from(at[2]))
            };
            for corners in shapes.triangles.as_chunks::<3>().0 {
                let local = |index: usize| {
                    let (place, height) = on_map(corners[index].at);
                    self.seen.camera.local(&self.seen.ground, place, height)
                };
                if let Some(t) = through_triangle(&ray, [local(0), local(1), local(2)]) {
                    let at = std::array::from_fn(|axis| ray.origin[axis] + t * ray.direction[axis]);
                    let (place, height) = self.seen.camera.on_map(&self.seen.ground, at);
                    take(t, place, height);
                }
            }
            for piece in &shapes.pieces {
                let ((from, low), (to, high)) = (on_map(piece.from), on_map(piece.to));
                let ends =
                    (self.to_window(window, from, low)).zip(self.to_window(window, to, high));
                let Some((start, end)) = ends else {
                    continue;
                };
                let along = end - start;
                let share = match along.length_sq() > 0.0 {
                    true => ((point - start).dot(along) / along.length_sq()).clamp(0.0, 1.0),
                    false => 0.0,
                };
                if (start + along * share).distance(point) <= piece.width / 2.0 + PICK {
                    let share = f64::from(share);
                    let place = (
                        from.0 + (to.0 - from.0) * share,
                        from.1 + (to.1 - from.1) * share,
                    );
                    let height = low + (high - low) * share;
                    take(self.distance(place, height), place, height);
                }
            }
            for shown in &shapes.points {
                let (place, height) = on_map(shown.at);
                let is_near = (self.to_window(window, place, height))
                    .is_some_and(|at| at.distance(point) <= shown.size / 2.0 + PICK);
                if is_near {
                    take(self.distance(place, height), place, height);
                }
            }
        }
        nearest.map(|(_, place, height)| (place, height))
    }

    /// How long a point of the window is, in units of the map, at a place on the ground at a height.
    pub fn scale_at(&self, window: Rect, place: (f64, f64), height: f64) -> f64 {
        let local = self.seen.camera.local(&self.seen.ground, place, height);
        let squares = (0..3).map(|axis| (local[axis] - self.seen.sight.eye[axis]).powi(2));
        let distance = squares.sum::<f64>().sqrt();
        let metres =
            distance * 2.0 * (FIELD_OF_VIEW / 2.0).tan() / f64::from(window.height().max(1.0));
        let (across, down) = self.seen.ground.metres_per_unit;
        metres / ((across + down) / 2.0)
    }
}

impl App {
    /// The layers that can give the heights of the 3D view, from the top: rasters and live layers with a place on the map.
    pub(super) fn height_layers(&self) -> Vec<LayerId> {
        let is_raster = |layer: &&geotiffy_core::Layer| matches!(layer.data, LayerData::Raster(_));
        (self.map.layers().iter().filter(is_raster))
            .map(geotiffy_core::Layer::id)
            .filter(|&layer| self.position(layer).is_some())
            .collect()
    }

    /// The layer whose heights the 3D view shows at first: the top one of a single band, or else the top one.
    pub(super) fn first_heights(&self) -> Option<LayerId> {
        let layers = self.height_layers();
        let bands = |layer: LayerId| match self.map.layer(layer).map(|layer| &layer.data) {
            Some(LayerData::Raster(raster)) => raster.info.bands.len(),
            _ => 0,
        };
        let single = layers.iter().find(|&&layer| bands(layer) == 1);
        single.or(layers.first()).copied()
    }

    /// Shows the map in 3D over the heights of a layer, in place of the 2D map. A 3D view that is shown already keeps its
    /// camera and its settings.
    pub(super) fn start_scene(&mut self, layer: LayerId) {
        let number = self.here.number;
        let Some(scene) = self.new_scene(layer, self.here.scene.as_ref(), number) else {
            return;
        };
        self.here.scene = Some(scene);
        // Measuring and the tools for the shapes of features go on over the ground; the other tools work on the flat map only.
        let tool = self.editing.shapes.tool;
        self.stop_drawing_but(None);
        self.editing.shapes.tool = tool;
        self.end_comparing();
    }

    /// A 3D view over the heights of a layer, for the view with `number`, with the camera and the settings of `like`.
    pub(super) fn new_scene(
        &self,
        layer: LayerId,
        like: Option<&Scene>,
        number: usize,
    ) -> Option<Scene> {
        let (Some(position), Some(shown), Some(division)) =
            (self.position(layer), self.shown.get(&layer), self.division)
        else {
            return None;
        };
        let band = match self.map.layer(layer).map(|layer| &layer.data) {
            Some(LayerData::Raster(raster)) => raster.style.bands().first().copied(),
            _ => None,
        };
        let ruler = self.ruler.as_ref().map(|(_, ruler)| ruler);
        let on_card = self.scene_card.clone().unwrap_or_default();
        let mut scene = Scene::new(
            layer,
            band.unwrap_or(1),
            shown.version,
            position.extent,
            grid(division.corner, division.unit),
            ruler,
            on_card,
        );
        if let Some(before) = like {
            scene.camera = Camera {
                height: scene.camera.height,
                ..before.camera
            };
            scene.ground.exaggeration = before.ground.exaggeration;
            scene.is_lit = before.is_lit;
        }
        scene.number = number;
        Some(scene)
    }

    /// The button "3D" on the toolbar.
    pub(in crate::app) fn show_3d_button(&mut self, ui: &mut Ui, has_map: bool) {
        let is_on = self.here.scene.is_some();
        let first = self.first_heights();
        let hint = match (self.scene_card.is_some(), first) {
            (false, _) => "The 3D view needs a graphics card that Geotiffy draws with",
            (true, None) => "The 3D view needs a raster of heights on the map",
            (true, Some(_)) => {
                "See the map in 3D, over the heights of a layer. Drag to move, drag with the right button to turn and tilt. \
                 Keys: arrows to move, + and - to zoom, Q and E to turn, Page Up and Page Down to tilt, Home to see it all."
            }
        };
        let is_possible = has_map && (is_on || (self.scene_card.is_some() && first.is_some()));
        let button = egui::Button::new("3D").selected(is_on);
        if ui
            .add_enabled(is_possible, button)
            .on_hover_text(hint)
            .clicked()
        {
            match (is_on, first) {
                (true, _) => self.here.scene = None,
                (false, Some(first)) => self.start_scene(first),
                (false, None) => {}
            }
        }
    }

    /// What the 3D view is set to, over the map while it is on.
    pub(in crate::app) fn show_3d_settings(&mut self, ui: &mut Ui) {
        let Some(scene) = &self.here.scene else {
            return;
        };
        let chosen = scene.layer;
        let name_of = |layer: LayerId| (self.map.layer(layer)).map_or("", |it| it.name.as_str());
        keep_together(ui, 250.0);
        let label = ui.label("Heights from:");
        let mut picked = None;
        egui::ComboBox::from_id_salt("heights in 3D")
            .selected_text(name_of(chosen))
            .width(140.0)
            .truncate()
            .show_ui(ui, |ui| {
                for layer in self.height_layers() {
                    let hint =
                        "Its heights are those of the ground; it lies over them when it is shown";
                    let label = ui.selectable_label(layer == chosen, name_of(layer));
                    if label.on_hover_text(hint).clicked() && layer != chosen {
                        picked = Some(layer);
                    }
                }
            })
            .response
            .labelled_by(label.id)
            .on_hover_text("The layer whose first band gives the heights of the ground");
        if let Some(picked) = picked {
            self.start_scene(picked);
        }
        let Some(scene) = &mut self.here.scene else {
            return;
        };
        keep_together(ui, ui.spacing().slider_width + 130.0);
        let slider = egui::Slider::new(&mut scene.ground.exaggeration, EXAGGERATION)
            .logarithmic(true)
            .text("× heights");
        ui.add(slider)
            .on_hover_text("How much the heights are raised");
        let hint = "Light the ground from the north-west, as a relief is, so that its shape shows under any colours";
        ui.checkbox(&mut scene.is_lit, "Light").on_hover_text(hint);
        self.ask_of_heights(ui, chosen);
    }

    /// What is still to be known, or to be downloaded, for layers whose heights do not count from the same as those of the
    /// ground: asked while it is missing, and shown afterwards to be changed.
    fn ask_of_heights(&mut self, ui: &mut Ui, ground: LayerId) {
        let problem = (self.here.scene.as_ref()).and_then(|scene| scene.heights_problem());
        let said = self.map.layer(ground).and_then(|it| it.heights_from);
        let missing: Vec<&'static HeightModel> = match problem {
            Some(HeightsProblem::Missing(models)) => models.clone(),
            _ => Vec::new(),
        };
        if problem == Some(&HeightsProblem::NotSaid) || said.is_some() {
            keep_together(ui, 330.0);
            let label = ui.label("The ground counts from:");
            let place = match self.map.layer(ground).map(|it| &it.data) {
                Some(LayerData::Raster(raster)) => raster.info.middle(),
                _ => None,
            };
            let mut picked = None;
            let hint = "What the heights of this layer count from. Its file does not say it: ask who made it, since a wrong choice \
                        moves what flies over it up or down";
            egui::ComboBox::from_id_salt("what the ground counts from")
                .selected_text(said.map_or("choose".to_owned(), |it| it.to_string()))
                .width(160.0)
                .truncate()
                .show_ui(ui, |ui| {
                    for (heights, name) in heights::all_at(place) {
                        if ui.selectable_label(said == Some(heights), name).clicked() {
                            picked = Some(heights);
                        }
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(hint);
            if let (Some(picked), Some(layer)) = (picked, self.map.layer_mut(ground)) {
                layer.heights_from = Some(picked);
            }
        }
        if self.fetching_models.is_some() {
            ui.spinner();
            ui.label("Downloading the model of the sea");
        } else if !missing.is_empty() {
            keep_together(ui, 200.0);
            let button = ui.button(match missing.len() {
                1 => "Download the model",
                _ => "Download the models",
            });
            if button
                .on_hover_text(heights::download_text(&missing))
                .clicked()
            {
                let job = Job::start(ui.ctx(), move || {
                    let (models, web) = (heights::models(), Web::new(None));
                    let mut go_on = |_: f64| std::ops::ControlFlow::Continue(());
                    (missing.iter())
                        .try_for_each(|model| models.download(model, &web, &mut go_on))
                        .map_err(|error| error.to_string())
                });
                self.fetching_models = Some(job);
            }
        }
    }

    /// Takes the models that have been downloaded for the 3D view.
    pub(in crate::app) fn take_models(&mut self) {
        let Some(result) = self.fetching_models.as_ref().and_then(Job::result) else {
            return;
        };
        self.fetching_models = None;
        match result {
            Some(Ok(())) => self.models_fetched += 1,
            Some(Err(problem)) => self.messages.push(problem),
            None => (self.messages).push("Downloading a model stopped unexpectedly".into()),
        }
    }

    /// The layers that lie over the ground of the 3D view, from the bottom up, as the 2D map shows them.
    fn draped(&self) -> Vec<Draped> {
        let layers = self.map.layers().iter().rev();
        let scale = self.scale_now();
        let seen = layers.filter(|layer| layer.is_seen_at(scale));
        let draped = seen.filter_map(|layer| {
            let (id, opacity) = (layer.id(), layer.opacity);
            match &layer.data {
                LayerData::Raster(_) => {
                    let shown = self.shown.get(&id)?;
                    let extent = shown.position.as_ref().ok()?.extent;
                    let (_, version) = self.look_in_view(id, shown.version);
                    Some(Draped {
                        layer: id,
                        version,
                        opacity,
                        extent,
                        beyond: 0.0,
                        redraws_itself: false,
                    })
                }
                LayerData::Vector(vector) => {
                    let (extent, shown) = (self.vector_extent(id)?, self.vectors.get(&id)?);
                    let style = match self.style_in_view(id) {
                        Some(Styled::Vector(style)) => &**style,
                        _ => &vector.style,
                    };
                    // Half a line, or half a point, lies beyond the extent.
                    let beyond = f64::from(style.width.max(style.size)) + 4.0;
                    let (_, version) = self.look_in_view(id, shown.version);
                    Some(Draped {
                        layer: id,
                        version,
                        opacity,
                        extent,
                        beyond,
                        redraws_itself: false,
                    })
                }
                LayerData::Basemap(basemap) => {
                    let (service, map) = (&basemap.service, self.shown_crs());
                    if self.basemaps.hidden(id, service, map).is_some() {
                        return None;
                    }
                    Some(Draped {
                        layer: id,
                        version: Basemaps::drape_version(service, map?),
                        opacity,
                        // A basemap reaches everywhere.
                        extent: Area {
                            west: f64::NEG_INFINITY,
                            south: f64::NEG_INFINITY,
                            east: f64::INFINITY,
                            north: f64::INFINITY,
                        },
                        beyond: 0.0,
                        redraws_itself: true,
                    })
                }
                _ => None,
            }
        });
        draped.collect()
    }

    /// The vector layers that the 3D view may draw above the ground, from the bottom up: those shown that do not lie on it.
    fn liftings(&self, scene: &Scene) -> Vec<Lifting> {
        let layers = self.map.layers().iter().rev();
        let scale = self.scale_now();
        let seen = layers.filter(|layer| layer.is_seen_at(scale));
        let heights = self.shown.get(&scene.layer);
        let liftings = seen.filter_map(|layer| {
            let LayerData::Vector(vector) = &layer.data else {
                return None;
            };
            let style = match self.style_in_view(layer.id()) {
                Some(Styled::Vector(style)) => &**style,
                _ => &vector.style,
            };
            let shown = self.vectors.get(&layer.id())?;
            let features = shown.placed.as_ref().ok()?.clone();
            if style.in_3d == In3d::OnGround {
                return None;
            }
            // For polygons raised from the ground, and for heights above it.
            let map = self.map.crs().cloned();
            let ground = heights.map(|heights| {
                let file = heights.file.clone();
                let open: OpenGround = Box::new(move || {
                    let (in_use, raster) = file.open()?;
                    Ok((Box::new(in_use) as Box<dyn Send>, raster))
                });
                (open, map, scene.band)
            });
            let made_of = MadeOf {
                file: shown.version.file,
                style: super::vectors::in_pixels(style.clone(), self.pixels_per_point),
                ground: ground.as_ref().map(|_| scene.version.file),
                said: self.map.layer(scene.layer).and_then(|it| it.heights_from),
                models: self.models_fetched,
                metres_per_unit: scene.ground.metres_per_unit,
            };
            Some(Lifting {
                layer: layer.id(),
                name: layer.name.clone(),
                made_of,
                features,
                opacity: layer.opacity,
                ground,
                label: style.label.clone(),
                point_size: style.size,
                most: scene.most_lifted,
                models: heights::models(),
            })
        });
        liftings.collect()
    }

    /// The 3D view. When the layer of its heights is gone another gives them, and without one the map is flat again.
    pub(super) fn show_scene(&mut self, ui: &mut Ui, map: &egui::Response, window: Rect) {
        let Some(scene) = &self.here.scene else {
            return;
        };
        if !self.height_layers().contains(&scene.layer) {
            match self.first_heights() {
                Some(other) => self.start_scene(other),
                None => {
                    self.here.scene = None;
                    self.reader.want(self.here.number, Vec::new());
                    return;
                }
            }
        }
        if let Some(mut scene) = self.here.scene.take() {
            let liftings = self.liftings(&scene);
            scene.lift(ui.ctx(), liftings);
            self.here.scene = Some(scene);
        }
        // What is drawn above the ground is left out of the pictures over it, with a new version of them.
        self.follow_lifted();
        let draped = self.draped();
        let show = self.analysing.viewing.show;
        let water = (self.water_shown())
            .and_then(|filled| Some(filled.drawn.as_ref()?.surface.clone()))
            .or_else(|| Some(self.viewshed_shown()?.drawn(show).surface.clone()));
        let Some(scene) = &mut self.here.scene else {
            return;
        };
        let Some(shown) = self.shown.get(&scene.layer) else {
            return;
        };
        let basemaps: Vec<(LayerId, Service)> = (draped.iter())
            .filter(|draped| draped.redraws_itself)
            .filter_map(|draped| match &self.map.layer(draped.layer)?.data {
                LayerData::Basemap(basemap) => Some((draped.layer, basemap.service.clone())),
                _ => None,
            })
            .collect();
        scene.follow(shown.version, draped);
        scene.water = water;
        scene.number = self.here.number;
        let wanted = scene.show(ui, map, window, self.background, !self.drawing_other);
        // Basemaps draw their own tiles of the view, from those of their services.
        let (from_basemaps, wanted): (Vec<Wanted>, Vec<Wanted>) = (wanted.into_iter())
            .partition(|wanted| basemaps.iter().any(|(layer, _)| *layer == wanted.key.layer));
        let layers: Vec<(LayerId, Service, Vec<Wanted>)> = (basemaps.into_iter())
            .map(|(layer, service)| {
                let wanted = from_basemaps
                    .iter()
                    .filter(|wanted| wanted.key.layer == layer);
                (layer, service, wanted.copied().collect())
            })
            .collect();
        self.reader.want(self.here.number, wanted);
        let map = self.shown_crs().cloned();
        let drawn = (self.basemaps).drape(self.here.number, &layers, map.as_ref(), ui.ctx());
        if let Some(scene) = &mut self.here.scene {
            for drawn in drawn {
                scene.take(drawn);
            }
        }
    }
}

/// Starts the next row of a wrapping toolbar when what comes next, about `width` wide, does not fit in this one: the toolbar
/// wraps widget by widget, and would part a label from its list, or run a slider past its end.
pub(super) fn keep_together(ui: &mut Ui, width: f32) {
    if ui.available_size_before_wrap().x < width {
        ui.end_row();
    }
}

/// From -1 at the left and bottom of the window to 1 at its right and top.
/// The size of a part of the window, in points.
fn size_of(window: Rect) -> (f64, f64) {
    (f64::from(window.width()), f64::from(window.height()))
}

fn ndc(window: Rect, at: egui::Pos2) -> (f64, f64) {
    let centre = window.center();
    (
        f64::from((at.x - centre.x) / (window.width() / 2.0)),
        f64::from((centre.y - at.y) / (window.height() / 2.0)),
    )
}

/// Where a ray meets the level of the place the camera looks at, in metres around it.
fn on_plane(ray: &geotiffy_core::Ray) -> Option<[f64; 3]> {
    if ray.direction[2] > -1e-3 {
        return None;
    }
    let t = -ray.origin[2] / ray.direction[2];
    Some(std::array::from_fn(|axis| {
        ray.origin[axis] + t * ray.direction[axis]
    }))
}

/// Where a ray meets a triangle, in metres from the eye: `None` when it misses it.
fn through_triangle(ray: &geotiffy_core::Ray, [a, b, c]: [[f64; 3]; 3]) -> Option<f64> {
    let minus = |one: [f64; 3], other: [f64; 3]| -> [f64; 3] {
        std::array::from_fn(|axis| one[axis] - other[axis])
    };
    let cross = |one: [f64; 3], other: [f64; 3]| {
        [
            one[1] * other[2] - one[2] * other[1],
            one[2] * other[0] - one[0] * other[2],
            one[0] * other[1] - one[1] * other[0],
        ]
    };
    let dot =
        |one: [f64; 3], other: [f64; 3]| (0..3).map(|axis| one[axis] * other[axis]).sum::<f64>();
    let (first, second) = (minus(b, a), minus(c, a));
    let across = cross(ray.direction, second);
    let determinant = dot(first, across);
    if determinant.abs() < 1e-12 {
        return None;
    }
    let from = minus(ray.origin, a);
    let u = dot(from, across) / determinant;
    let turned = cross(from, first);
    let v = dot(ray.direction, turned) / determinant;
    let t = dot(second, turned) / determinant;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}

/// How near a line or a point a click names it, in points of the window, beyond its width.
const PICK: f32 = 4.0;

/// A frame of the scene, for the graphics card.
struct Paint {
    frame: Frame,
    backdrop: gpu::Backdrop,
    /// Where to put the picture of the frame, when it is wanted.
    read: Option<PictureSlot>,
    /// The number of the view it is drawn in.
    number: usize,
}

impl egui_wgpu::CallbackTrait for Paint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(Resources { renderer, shower }) = resources.get_mut::<Resources>() else {
            return Vec::new();
        };
        self.frame.upload(renderer, device, queue);
        let view = self.frame.view(self.backdrop);
        let number = self.number;
        match &self.read {
            None => renderer.draw_in(number, device, queue, encoder, &view),
            // Drawn at once, so that it can be read back before the window is.
            Some(slot) => {
                let mut own =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                renderer.draw_in(number, device, queue, &mut own, &view);
                let picture = renderer.read_in(number, device, queue, own);
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(picture);
            }
        }
        if let Some((_, drawn)) = renderer.drawn_in(number) {
            shower.show(number, device, drawn);
        }
        shower.keep_only(&renderer.views());
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(resources) = resources.get::<Resources>() {
            resources.shower.paint(self.number, pass);
        }
    }
}

/// A software adapter where there is one, as kittest prefers. On Windows, only DirectX 12 is started, as in the window:
/// starting the others can crash inside a driver, as it does on the machine this was written on.
#[cfg(test)]
pub fn card() -> egui_wgpu::RenderState {
    card_of(true)
}

/// The same, with `software` false: a graphics card, where there is one.
#[cfg(test)]
pub fn card_of(software: bool) -> egui_wgpu::RenderState {
    use egui_kittest::wgpu::{create_render_state, default_wgpu_setup};

    let mut setup = default_wgpu_setup();
    if let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut setup {
        if cfg!(windows) {
            setup.instance_descriptor.backends = wgpu::Backends::DX12;
        }
        if !software {
            setup.native_adapter_selector = Some(Arc::new(|adapters, _| {
                let is_card = |adapter: &&wgpu::Adapter| {
                    adapter.get_info().device_type != wgpu::DeviceType::Cpu
                };
                let card = adapters.iter().find(is_card).or(adapters.first());
                card.cloned().ok_or_else(|| "no adapter".to_owned())
            }));
        }
    }
    let state = create_render_state(setup, egui_wgpu::RendererOptions::PREDICTABLE);
    eprintln!("drawn with {:?}", state.adapter.get_info());
    state
}

#[cfg(test)]
mod tests {
    use geotiffy_core::{CELLS, Ground, HeightGrid};

    use super::*;

    /// Heights of tiles of 512 units on a side, from a function of the place; a missing height where it gives none.
    fn heights_of(area: Area, at: impl Fn(f64, f64) -> Option<f64>) -> HeightGrid {
        let side = CELLS + 3;
        let cell = area.width() / CELLS as f64;
        HeightGrid {
            area,
            cells: CELLS,
            heights: (0..side * side)
                .map(|index| {
                    let (column, row) = ((index % side) as f64 - 1.0, (index / side) as f64 - 1.0);
                    let (x, y) = (area.west + column * cell, area.north - row * cell);
                    at(x, y).map_or(f32::NAN, |height| height as f32)
                })
                .collect(),
        }
    }

    /// The ground of tiles of level 0, as a frame of a window of 900 x 600 showed it, looking north at the middle of
    /// four tiles.
    fn ground_of(tiles: &[(i64, i64)], at: impl Fn(f64, f64) -> Option<f64>) -> (InSight, Rect) {
        let grid = grid((0.0, 1024.0), 1.0);
        let camera = Camera {
            target: (512.0, 512.0),
            height: 0.0,
            heading: 0.0,
            tilt: 1.0,
            distance: 1500.0,
        };
        let window = Rect::from_min_size(egui::pos2(10.0, 30.0), egui::vec2(900.0, 600.0));
        let tiles = tiles.iter().map(|&(x, y)| {
            let place = TilePlace { level: 0, x, y };
            (place, Arc::new(heights_of(grid.area(place), &at)))
        });
        let ground = InSight {
            seen: Seen {
                camera,
                ground: Ground {
                    metres_per_unit: (1.0, 1.0),
                    exaggeration: 1.0,
                },
                sight: camera.sight(1.5),
                tiles: tiles.collect(),
            },
            grid,
            coarsest: 1,
            lifted: Vec::new(),
        };
        (ground, window)
    }

    #[test]
    fn a_place_on_the_ground_shows_where_the_window_points_at_it_and_the_sky_has_none() {
        let hill = |x: f64, y: f64| {
            Some(80.0 * (-((x - 512.0).powi(2) + (y - 600.0).powi(2)) / 40_000.0).exp())
        };
        // From north of the place looked at to south of the camera.
        let tiles: Vec<(i64, i64)> = (0..4).flat_map(|y| (-1..3).map(move |x| (x, y))).collect();
        let (ground, window) = ground_of(&tiles, hill);
        for by in [(0.0, 0.0), (-150.0, 120.0), (140.0, -60.0), (60.0, 200.0)] {
            let point = window.center() + egui::vec2(by.0, by.1);
            let (place, height) = ground.place(window, point).unwrap();
            assert!(
                (height - hill(place.0, place.1).unwrap()).abs() < 0.5,
                "{height}"
            );
            assert!((ground.height_at(place).unwrap() - height).abs() < 0.5);
            let shown = ground.to_window(window, place, height).unwrap();
            assert!(shown.distance(point) < 0.05, "{shown:?} {point:?}");
            // Nearer the camera, a point of the window is less of the map.
            assert!(ground.scale_at(window, place, height) > 0.0);
        }
        let near = ground
            .place(window, window.center_bottom() - egui::vec2(0.0, 5.0))
            .unwrap();
        let far = ground
            .place(window, window.center_top() + egui::vec2(0.0, 250.0))
            .unwrap();
        assert!(ground.scale_at(window, near.0, near.1) < ground.scale_at(window, far.0, far.1));
        // Above the tiles there is nothing, and nothing shows behind the camera.
        assert_eq!(
            ground.place(window, window.center_top() + egui::vec2(0.0, 5.0)),
            None
        );
        assert_eq!(ground.to_window(window, (512.0, -3000.0), 0.0), None);
        assert_eq!(ground.height_at((512.0, 1500.0)), None);
    }

    #[test]
    fn what_is_drawn_above_the_ground_is_found_under_the_pointer_and_the_nearest_counts() {
        let (mut ground, window) = ground_of(&[(0, 0)], |_, _| Some(0.0));
        let origin = (500.0, 500.0);
        let at = |x: f64, y: f64, height: f64| {
            [(x - origin.0) as f32, (y - origin.1) as f32, height as f32]
        };
        let colour = [255, 0, 0, 255];
        // A roof 100 up over a square, a line 90 up that passes under it, and a point 50 up.
        let roof = [
            at(450.0, 450.0, 100.0),
            at(550.0, 450.0, 100.0),
            at(550.0, 550.0, 100.0),
            at(450.0, 550.0, 100.0),
        ];
        let shapes = Shapes3d {
            origin,
            triangles: [0, 1, 2, 0, 2, 3]
                .map(|index| geotiffy_core::Corner3d {
                    at: roof[index],
                    colour,
                })
                .to_vec(),
            opaque: 6,
            pieces: vec![geotiffy_core::Piece3d {
                from: at(300.0, 500.0, 90.0),
                to: at(700.0, 500.0, 90.0),
                colour,
                width: 2.0,
            }],
            points: vec![geotiffy_core::Point3d {
                at: at(500.0, 300.0, 50.0),
                colour,
                size: 10.0,
            }],
            shape: geotiffy_core::PointShape::Circle,
            lifted: vec![true; 3],
            anchors: Vec::new(),
            heights: Some((50.0, 100.0)),
        };
        ground.lifted = vec![Arc::new(shapes)];
        let shown =
            |place: (f64, f64), height: f64| ground.to_window(window, place, height).unwrap();
        // The middle of the roof.
        let (place, height) = ground
            .lifted_at(window, shown((500.0, 500.0), 100.0))
            .unwrap();
        assert!(
            (place.0 - 500.0).abs() < 0.5 && (place.1 - 500.0).abs() < 0.5,
            "{place:?}"
        );
        assert!((height - 100.0).abs() < 1e-3);
        // Where the roof hides the line, the roof.
        let hidden = shown((500.0, 500.0), 90.0);
        let (place, height) = ground.lifted_at(window, hidden).unwrap();
        assert!(
            (height - 100.0).abs() < 1e-3 && place.1 < 500.0,
            "{place:?} {height}"
        );
        // The line beside the roof, a little off it on the window.
        let beside = shown((650.0, 500.0), 90.0) + egui::vec2(0.0, 3.0);
        let (place, height) = ground.lifted_at(window, beside).unwrap();
        assert!(
            (place.1 - 500.0).abs() < 5.0 && (height - 90.0).abs() < 1e-3,
            "{place:?}"
        );
        assert!(
            ground
                .lifted_at(window, beside + egui::vec2(0.0, 10.0))
                .is_none()
        );
        // The point, within its size.
        let point = shown((500.0, 300.0), 50.0) + egui::vec2(6.0, 0.0);
        let (place, _) = ground.lifted_at(window, point).unwrap();
        assert_eq!(place, (500.0, 300.0));
        assert!(
            ground
                .lifted_at(window, point + egui::vec2(10.0, 0.0))
                .is_none()
        );

        // A click on the roof names it; one on the ground beside it names the ground.
        let placing = crate::app::view::Placing::Ground(Arc::new(ground));
        let crate::app::view::Placing::Ground(ground) = &placing else {
            unreachable!()
        };
        let roof = ground.to_window(window, (500.0, 500.0), 100.0).unwrap();
        let ((x, y), _) = placing.clicked(window, roof).unwrap();
        assert!((x - 500.0).abs() < 0.5 && (y - 500.0).abs() < 0.5);
        let off = ground.to_window(window, (300.0, 700.0), 0.0).unwrap();
        let ((x, y), _) = placing.clicked(window, off).unwrap();
        assert!((x - 300.0).abs() < 0.5 && (y - 700.0).abs() < 0.5);
    }

    #[test]
    fn a_place_on_the_side_of_a_drawn_tile_has_its_height_whichever_tile_it_counts_in() {
        let (ground, _) = ground_of(&[(0, 0)], |x, _| Some(x / 10.0));
        // The east and south sides of the only tile, which are the west and north sides of tiles not drawn.
        assert!((ground.height_at((512.0, 700.0)).unwrap() - 51.2).abs() < 1e-3);
        assert!((ground.height_at((300.0, 512.0)).unwrap() - 30.0).abs() < 1e-3);
        assert_eq!(ground.height_at((512.5, 700.0)), None);
        // A coarser tile holds a place that no finer one does.
        let (mut coarser, _) = ground_of(&[], |_, _| None);
        let place = TilePlace {
            level: 1,
            x: 0,
            y: 0,
        };
        let tile = heights_of(coarser.grid.area(place), |_, _| Some(7.0));
        coarser.seen.tiles.insert(place, Arc::new(tile));
        assert_eq!(coarser.height_at((900.0, 100.0)), Some(7.0));
    }

    #[test]
    fn a_line_on_the_ground_follows_its_heights_and_leaves_out_where_it_has_none() {
        use super::super::view::{Placing, View};

        // A ridge from south to north, and no heights in a strip west of it.
        let ridge = |x: f64, _: f64| {
            let height = 150.0 * (-((x - 380.0) / 40.0).powi(2)).exp();
            (!(200.0..=300.0).contains(&x)).then_some(height)
        };
        let (ground, window) = ground_of(&[(0, 0), (1, 0), (0, 1), (1, 1)], ridge);
        let line = [(100.0, 600.0), (450.0, 600.0), (450.0, 400.0)];
        let pieces = Placing::Ground(Arc::new(ground)).path(window, &line);
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        // Over the ridge, the line goes up the window, away from the straight one between the ends of the side.
        let second = &pieces[1];
        let (from, to) = (second[0], second[second.len() - 1]);
        let off = |at: &Pos2| {
            let along = (to - from).normalized();
            let across = *at - from;
            (across.x * along.y - across.y * along.x).abs()
        };
        assert!(second.iter().map(off).fold(0.0, f32::max) > 20.0);
        assert!(second.len() > 10);
        // The outline of a large feature, with long sides, is drawn with no more points than a few short lines.
        let zigzag: Vec<(f64, f64)> = (0..10_000)
            .map(|index| {
                (
                    if index % 2 == 0 { 320.0 } else { 900.0 },
                    400.0 + index as f64 * 0.04,
                )
            })
            .collect();
        let (ground, window) = ground_of(&[(0, 0), (1, 0), (0, 1), (1, 1)], |_, _| Some(0.0));
        let drawn: usize = (Placing::Ground(Arc::new(ground))
            .path(window, &zigzag)
            .iter())
        .map(Vec::len)
        .sum();
        assert!((10_000..=30_000).contains(&drawn), "{drawn}");
        // On the flat map, the corners as they are.
        let view = View {
            centre: (512.0, 512.0),
            scale: 2.0,
        };
        let flat = Placing::Flat(view).path(window, &line);
        assert_eq!(flat.len(), 1);
        assert_eq!(flat[0], line.map(|place| view.to_window(window, place)));
    }
}
