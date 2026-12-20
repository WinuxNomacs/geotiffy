//! The trial of a 3D view of a raster of heights, with its 2D picture over them. Offered only when `GEOTIFFY_3D` is set.

mod gpu;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{self, Rect, Ui};
use eframe::{egui_wgpu, wgpu};
use geotiffy_core::{
    Area, Camera, Ground, HeightGrid, LayerId, MOST_TILT, Picture, Ruler, Sight, Surface, TileGrid,
    TilePlace, hit, tiles_in_sight,
};

use super::App;
use super::reader::{Drawn, TILE, TileKey, Version, Wanted};

/// What the graphics card knows a tile by: the same tile in another style is another picture.
type Key = (TileKey, Version);

/// The tiles that are on the graphics card, as the renderer says.
pub type OnCard = Arc<Mutex<HashSet<Key>>>;

/// The environment variable that offers the 3D view.
pub const OFFERED: &str = "GEOTIFFY_3D";

/// How much heights can be raised, or lowered.
pub const EXAGGERATION: std::ops::RangeInclusive<f64> = 0.1..=20.0;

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

/// The 3D view of one raster layer.
pub struct Scene {
    pub layer: LayerId,
    band: usize,
    /// Of the source of the layer, as the tiles are drawn now.
    version: Version,
    pub camera: Camera,
    pub ground: Ground,
    grid: TileGrid,
    extent: Area,
    kept: HashMap<TileKey, Kept>,
    /// Tiles that could not be read in this version.
    failed: HashSet<TileKey>,
    pub problem: Option<String>,
    on_card: OnCard,
    /// Whether the camera looks at the height of the ground yet.
    is_on_ground: bool,
    /// The place under the pointer, with its height.
    pub pointed: Option<((f64, f64), f64)>,
}

struct Kept {
    version: Version,
    heights: Arc<HeightGrid>,
    /// Until it is on the card.
    picture: Option<Arc<Picture>>,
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
        let ground = Ground {
            metres_per_unit: metres_per_unit(ruler, &extent),
            exaggeration: 1.0,
        };
        Scene {
            layer,
            band,
            version,
            camera: Camera::of(&extent, 0.0, &ground),
            ground,
            grid,
            extent,
            kept: HashMap::new(),
            failed: HashSet::new(),
            problem: None,
            on_card,
            is_on_ground: false,
            pointed: None,
        }
    }

    /// The source of the layer has changed: tiles of the old style stay until the new ones replace them, those of an
    /// old file go at once.
    pub fn follow(&mut self, version: Version) {
        if version.file != self.version.file {
            self.kept.clear();
        }
        if version != self.version {
            self.failed.clear();
            self.problem = None;
        }
        self.version = version;
    }

    /// Takes a tile that the threads have drawn for it.
    pub fn take(&mut self, drawn: Drawn) {
        let key = drawn.key;
        if drawn.version.file != self.version.file {
            return;
        }
        match (drawn.result, drawn.heights) {
            (Ok(picture), Some(heights)) => {
                if !self.is_on_ground
                    && let Some((low, high)) = heights.range()
                {
                    self.camera.height = (low + high) / 2.0;
                    self.is_on_ground = true;
                }
                let picture = Some(Arc::new(picture));
                let heights = Arc::new(heights);
                let version = drawn.version;
                let kept = Kept {
                    version,
                    heights,
                    picture,
                };
                self.kept.insert(key, kept);
            }
            // Drawn for the 2D map before the switch: it is wanted again.
            (Ok(_), None) => {}
            (Err(problem), _) => {
                if drawn.version == self.version {
                    self.failed.insert(key);
                    self.problem.get_or_insert(problem);
                }
            }
        }
    }

    fn key(&self, place: TilePlace) -> TileKey {
        TileKey {
            layer: self.layer,
            level: place.level,
            x: place.x,
            y: place.y,
        }
    }

    /// Whether any tile has come in.
    #[cfg(test)]
    pub fn has_tiles(&self) -> bool {
        !self.kept.is_empty()
    }

    #[cfg(test)]
    pub fn kept_count(&self) -> usize {
        self.kept.len()
    }

    /// Whether the tile can be drawn, in whatever style.
    fn is_drawable(&self, place: TilePlace) -> bool {
        self.kept.contains_key(&self.key(place))
    }

    /// The lowest and highest heights that the tiles have shown so far.
    fn heights(&self) -> Option<(f64, f64)> {
        (self.kept.values())
            .filter_map(|kept| kept.heights.range())
            .reduce(|one, other| (one.0.min(other.0), one.1.max(other.1)))
    }

    /// What to draw for the tiles in sight, and what to read for them, the most urgent first.
    fn choose(&self, needed: &[TilePlace]) -> (Vec<TilePlace>, Vec<TilePlace>) {
        let coarsest = self.grid.coarsest(&self.extent);
        let mut drawn = HashSet::new();
        let mut wanted = HashSet::new();
        for &place in needed {
            let mut at = place;
            // Until it is there, the nearest coarser one that is stands in for it.
            loop {
                let key = self.key(at);
                let is_current =
                    (self.kept.get(&key)).is_some_and(|kept| kept.version == self.version);
                if !is_current && !self.failed.contains(&key) {
                    wanted.insert(at);
                }
                if self.is_drawable(at) {
                    drawn.insert(at);
                    break;
                }
                if at.level >= coarsest {
                    break;
                }
                at = parent(at);
            }
        }
        // A tile that stands in for others hides those of them that are there, which would lie in the same place.
        let drawn: Vec<TilePlace> = (drawn.iter())
            .filter(|place| {
                let mut at = **place;
                while at.level < coarsest {
                    at = parent(at);
                    if drawn.contains(&at) {
                        return false;
                    }
                }
                true
            })
            .copied()
            .collect();
        let mut wanted: Vec<TilePlace> = wanted.into_iter().collect();
        let distance = |place: &TilePlace| {
            let area = self.grid.area(*place);
            let local = (self.camera).local(&self.ground, area.centre(), self.camera.height);
            let eye = self.camera.sight(1.0).eye;
            let squares = (0..3).map(|axis| (local[axis] - eye[axis]).powi(2));
            squares.sum::<f64>()
        };
        // Coarser ones first, which stand in for the others soonest, then the nearest.
        wanted.sort_by(|one, other| {
            (other.level.cmp(&one.level))
                .then(distance(one).total_cmp(&distance(other)))
                .then((one.y, one.x).cmp(&(other.y, other.x)))
        });
        (drawn, wanted)
    }

    /// Shows the scene in `window`, follows the pointer and the keys, and says which tiles to read.
    pub fn show(&mut self, ui: &mut Ui, response: &egui::Response, window: Rect) -> Vec<Wanted> {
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
        self.follow_input(ui, response, window);
        // Those that the renderer has let go are read again.
        let on_card = self
            .on_card
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        self.kept.retain(|key, kept| {
            let is_on_card = on_card.contains(&(*key, kept.version));
            if is_on_card {
                kept.picture = None;
            }
            is_on_card || kept.picture.is_some()
        });
        let surface = Surface {
            grid: self.grid,
            extent: self.extent,
            heights: self
                .heights()
                .unwrap_or((self.camera.height, self.camera.height)),
        };
        let needed = tiles_in_sight(&self.camera, &self.ground, &surface, size, gpu::MOST_DRAWN);
        let (drawn, wanted) = self.choose(&needed);
        let sight = self.camera.sight(size.0 / size.1);
        self.pointed = (response.hover_pos()).and_then(|pointer| {
            let ray = Camera::ray(&sight, ndc(window, pointer));
            let tiles = drawn
                .iter()
                .filter_map(|place| self.kept.get(&self.key(*place)));
            hit(
                &self.camera,
                &self.ground,
                &ray,
                tiles.map(|kept| &*kept.heights),
            )
        });
        let mut uploads = Vec::new();
        let mut tiles = Vec::new();
        for place in drawn {
            let tile = self.key(place);
            let kept = &self.kept[&tile];
            let key = (tile, kept.version);
            if let Some(picture) = &kept.picture {
                uploads.push((key, picture.clone(), kept.heights.clone()));
            }
            let area = self.grid.area(place);
            let corner =
                (self.camera).local(&self.ground, (area.west, area.north), self.camera.height);
            let (across, down) = self.ground.metres_per_unit;
            tiles.push(gpu::Placed {
                key,
                corner: [corner[0], corner[1]],
                size: [area.width() * across, area.height() * down],
            });
        }
        let paint = Paint {
            uploads,
            tiles,
            sight,
            base: self.camera.height,
            exaggeration: self.ground.exaggeration,
            size: (size.0 as u32, size.1 as u32),
        };
        let callback = egui_wgpu::Callback::new_paint_callback(window, paint);
        ui.painter().with_clip_rect(window).add(callback);
        if let Some(problem) = &self.problem {
            egui::Area::new(egui::Id::unique("problem in 3D"))
                .fixed_pos(window.left_bottom() + egui::vec2(8.0, -40.0))
                .show(&context, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(format!("Part of it cannot be shown: {problem}"));
                    });
                });
        }
        if !wanted.is_empty() {
            // Pictures on their way are taken in by the next frame.
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let heights = Some(self.band);
        let wanted = wanted.into_iter().map(|place| Wanted {
            key: self.key(place),
            area: self.grid.area(place),
            heights,
        });
        wanted.collect()
    }

    /// Dragging moves the ground with the pointer, dragging with the other button turns and tilts the camera, and the
    /// wheel goes nearer to or further from the place under the pointer. The keys do the same as on the 2D map, and turn
    /// and tilt.
    fn follow_input(&mut self, ui: &Ui, response: &egui::Response, window: Rect) {
        let aspect = f64::from(window.width()) / f64::from(window.height().max(1.0));
        let sight = self.camera.sight(aspect);
        if response.dragged_by(egui::PointerButton::Primary) {
            // Where the pointer is can be unknown for a moment, as when it has left the window.
            let pointer = response.interact_pointer_pos().unwrap_or(window.center());
            let before = pointer - response.drag_delta();
            let on_plane = |at: egui::Pos2| on_plane(&Camera::ray(&sight, ndc(window, at)));
            if let (Some(from), Some(to)) = (on_plane(before), on_plane(pointer)) {
                let (across, down) = self.ground.metres_per_unit;
                let target = &mut self.camera.target;
                target.0 = (target.0 - (to[0] - from[0]) / across)
                    .clamp(self.extent.west, self.extent.east);
                target.1 = (target.1 - (to[1] - from[1]) / down)
                    .clamp(self.extent.south, self.extent.north);
            }
        }
        if response.drag_stopped() {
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
                self.zoom(factor, self.pointed);
            }
        }
        if ui.memory(|memory| memory.focused().is_some()) {
            return;
        }
        let pressed = |key: egui::Key| ui.input(|input| input.key_pressed(key));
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
                let target = &mut self.camera.target;
                target.0 = (target.0 + step * (ahead * sin + aside * cos) / across)
                    .clamp(self.extent.west, self.extent.east);
                target.1 = (target.1 + step * (ahead * cos - aside * sin) / down)
                    .clamp(self.extent.south, self.extent.north);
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
            self.camera = Camera {
                height: self.camera.height,
                ..Camera::of(&self.extent, self.camera.height, &self.ground)
            };
        }
    }

    /// Goes nearer by `factor` below 1, further above it, towards a place if one is given.
    fn zoom(&mut self, factor: f64, towards: Option<((f64, f64), f64)>) {
        let (across, down) = self.ground.metres_per_unit;
        let unit = self.grid.unit * across.max(down);
        let longest = (self.extent.width() * across).max(self.extent.height() * down);
        let distance = (self.camera.distance * factor).clamp(unit * 4.0, longest * 5.0);
        let moved = 1.0 - distance / self.camera.distance;
        self.camera.distance = distance;
        if let Some(((x, y), height)) = towards {
            let target = &mut self.camera.target;
            target.0 += (x - target.0) * moved;
            target.1 += (y - target.1) * moved;
            self.camera.height += (height - self.camera.height) * moved;
        }
    }

    /// Looks at the height of the ground under the place the camera looks at, from the finest tile there.
    fn stand_on_ground(&mut self) {
        let finest = (self.kept.values())
            .filter_map(|kept| {
                Some((
                    kept.heights.area.width(),
                    kept.heights.height_at(self.camera.target)?,
                ))
            })
            .min_by(|one, other| one.0.total_cmp(&other.0));
        if let Some((_, height)) = finest {
            self.camera.height = height;
        }
    }
}

impl App {
    /// Shows a layer in 3D, in place of the map.
    pub(super) fn start_scene(&mut self, layer: LayerId) {
        let (Some(position), Some(shown), Some(division)) =
            (self.position(layer), self.shown.get(&layer), self.division)
        else {
            return;
        };
        let band = match self.map.layer(layer).map(|layer| &layer.data) {
            Some(geotiffy_core::LayerData::Raster(raster)) => raster.style.bands().first().copied(),
            _ => None,
        };
        let ruler = self.ruler.as_ref().map(|(_, ruler)| ruler);
        let on_card = self.scene_card.clone().unwrap_or_default();
        self.scene = Some(Scene::new(
            layer,
            band.unwrap_or(1),
            shown.version,
            position.extent,
            grid(division.corner, division.unit),
            ruler,
            on_card,
        ));
        self.stop_drawing_but(None);
        self.measuring = None;
    }

    /// The 3D view, which ends when its layer is hidden or gone.
    pub(super) fn show_scene(&mut self, ui: &mut Ui, map: &egui::Response, window: Rect) {
        let Some(scene) = &mut self.scene else {
            return;
        };
        let layer = self.map.layer(scene.layer);
        let shown = (self.shown.get(&scene.layer)).filter(|shown| shown.position.is_ok());
        let (Some(shown), true) = (shown, layer.is_some_and(|layer| layer.is_visible)) else {
            self.scene = None;
            self.reader.want(Vec::new());
            return;
        };
        scene.follow(shown.version);
        let wanted = scene.show(ui, map, window);
        self.pointer = scene.pointed.map(|(place, _)| place);
        self.reader.want(wanted);
        self.basemaps.want(&[], ui.ctx());
    }
}

fn parent(place: TilePlace) -> TilePlace {
    TilePlace {
        level: place.level + 1,
        x: place.x.div_euclid(2),
        y: place.y.div_euclid(2),
    }
}

/// From -1 at the left and bottom of the window to 1 at its right and top.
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

/// How many metres a unit of the map is long along its x and y, in the middle of the extent. 1 without a place on the
/// earth.
fn metres_per_unit(ruler: Option<&Ruler>, extent: &Area) -> (f64, f64) {
    let (x, y) = extent.centre();
    let half = extent.width().max(extent.height()) / 200.0;
    let along = |ends: [(f64, f64); 2]| {
        let length = ruler?.length(&ends)?;
        (length.in_metres && length.value > 0.0).then(|| length.value / (2.0 * half))
    };
    (
        along([(x - half, y), (x + half, y)]).unwrap_or(1.0),
        along([(x, y - half), (x, y + half)]).unwrap_or(1.0),
    )
}

/// The grid of the tiles of the 2D map.
pub fn grid(corner: (f64, f64), unit: f64) -> TileGrid {
    TileGrid {
        corner,
        unit,
        pixels: TILE,
    }
}

/// A frame of the scene, for the graphics card.
struct Paint {
    uploads: Vec<(Key, Arc<Picture>, Arc<HeightGrid>)>,
    tiles: Vec<gpu::Placed<Key>>,
    sight: Sight,
    base: f64,
    exaggeration: f64,
    size: (u32, u32),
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
        for (key, picture, heights) in &self.uploads {
            if !renderer.has(key) {
                renderer.upload(device, queue, *key, picture, heights);
            }
        }
        let view = gpu::View {
            sight: &self.sight,
            base: self.base,
            exaggeration: self.exaggeration,
            size: self.size,
            tiles: &self.tiles,
        };
        renderer.draw(device, queue, encoder, &view);
        if let Some((_, drawn)) = renderer.drawn() {
            shower.show(device, drawn);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(resources) = resources.get::<Resources>() {
            resources.shower.paint(pass);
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
    use geotiffy_core::{CELLS, LayerData, Map, Raster, RasterLayer};

    use super::*;

    const VERSION: Version = Version { file: 1, style: 1 };

    /// A raster of 2048 pixels each way, in tiles up to level 2.
    fn scene() -> Scene {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("map.tif");
        test_files::write(&path, "ZSTD");
        let raster = Raster::open(&path).unwrap();
        let (info, style) = (raster.info().clone(), raster.first_style().unwrap());
        let data = LayerData::Raster(Box::new(RasterLayer {
            info,
            style,
            live: None,
        }));
        let layer = Map::default().add("map", data);
        let extent = Area {
            west: 0.0,
            south: -2048.0,
            east: 2048.0,
            north: 0.0,
        };
        let grid = grid((0.0, 0.0), 1.0);
        Scene::new(layer, 1, VERSION, extent, grid, None, OnCard::default())
    }

    fn place(level: i32, x: i64, y: i64) -> TilePlace {
        TilePlace { level, x, y }
    }

    fn drawn(scene: &Scene, place: TilePlace, version: Version, heights: bool) -> Drawn {
        let area = scene.grid.area(place);
        let side = CELLS + 3;
        Drawn {
            key: scene.key(place),
            version,
            result: Ok(Picture {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            }),
            heights: heights.then(|| HeightGrid {
                area,
                cells: CELLS,
                heights: vec![place.level as f32; side * side],
            }),
            is_smooth: false,
        }
    }

    fn sorted(mut places: Vec<TilePlace>) -> Vec<TilePlace> {
        places.sort_by_key(|place| (place.level, place.x, place.y));
        places
    }

    #[test]
    fn a_coarser_tile_stands_in_for_missing_ones_and_hides_those_of_its_own_that_are_there() {
        let mut scene = scene();
        let needed = [place(1, 0, 0), place(1, 1, 0)];
        let (shown, wanted) = scene.choose(&needed);
        assert!(shown.is_empty());
        // The one that stands in for both comes first.
        assert_eq!(wanted, [place(2, 0, 0), place(1, 0, 0), place(1, 1, 0)]);
        for tile in [place(2, 0, 0), place(1, 0, 0)] {
            scene.take(drawn(&scene, tile, VERSION, true));
        }
        let (shown, wanted) = scene.choose(&needed);
        assert_eq!(shown, [place(2, 0, 0)]);
        assert_eq!(wanted, [place(1, 1, 0)]);
        scene.take(drawn(&scene, place(1, 1, 0), VERSION, true));
        let (shown, wanted) = scene.choose(&needed);
        assert_eq!(sorted(shown), [place(1, 0, 0), place(1, 1, 0)]);
        assert!(wanted.is_empty());
        // The first heights put the camera on the ground.
        assert_eq!(scene.camera.height, 2.0);
    }

    #[test]
    fn a_tile_drawn_without_heights_is_asked_for_again_and_one_that_failed_waits_for_a_change() {
        let mut scene = scene();
        let needed = [place(2, 0, 0)];
        scene.take(drawn(&scene, place(2, 0, 0), VERSION, false));
        assert!(!scene.has_tiles());
        assert_eq!(scene.choose(&needed).1, needed);
        let failed = Drawn {
            result: Err("it has no band 3".into()),
            ..drawn(&scene, place(2, 0, 0), VERSION, true)
        };
        scene.take(failed);
        assert_eq!(scene.problem.as_deref(), Some("it has no band 3"));
        assert!(scene.choose(&needed).1.is_empty());
        let restyled = Version {
            style: 2,
            ..VERSION
        };
        scene.follow(restyled);
        assert_eq!(scene.problem, None);
        assert_eq!(scene.choose(&needed).1, needed);
    }

    #[test]
    fn a_map_in_degrees_has_its_sides_in_metres_and_one_without_a_place_on_the_earth_in_its_units()
    {
        let around = |x: f64, y: f64, half: f64| Area {
            west: x - half,
            south: y - half,
            east: x + half,
            north: y + half,
        };
        let degrees = Ruler::new(Some(&geotiffy_core::Crs::from_epsg(4326).unwrap())).unwrap();
        let (across, down) = metres_per_unit(Some(&degrees), &around(3.0, 45.0, 0.1));
        // A degree of longitude at 45 degrees north, and one of latitude there, on WGS 84.
        assert!((across / 78_847.0 - 1.0).abs() < 0.002, "{across}");
        assert!((down / 111_132.0 - 1.0).abs() < 0.002, "{down}");
        let utm = Ruler::new(Some(&geotiffy_core::Crs::from_epsg(32631).unwrap())).unwrap();
        let (across, down) = metres_per_unit(Some(&utm), &around(500_000.0, 4_983_000.0, 1_000.0));
        // On the middle meridian of the zone, UTM shortens by 0.9996.
        assert!(
            (across - 1.0 / 0.9996).abs() < 1e-4 && (down - 1.0 / 0.9996).abs() < 1e-4,
            "{across} {down}"
        );
        let flat = Ruler::new(None).unwrap();
        assert_eq!(
            metres_per_unit(Some(&flat), &around(10.0, 10.0, 1.0)),
            (1.0, 1.0)
        );
        assert_eq!(metres_per_unit(None, &around(10.0, 10.0, 1.0)), (1.0, 1.0));
    }

    #[test]
    fn a_new_style_keeps_the_old_tiles_until_it_comes_and_a_new_file_does_not() {
        let mut scene = scene();
        let needed = [place(2, 0, 0)];
        scene.take(drawn(&scene, place(2, 0, 0), VERSION, true));
        let restyled = Version {
            style: 2,
            ..VERSION
        };
        scene.follow(restyled);
        assert_eq!(scene.choose(&needed), (needed.to_vec(), needed.to_vec()));
        // Drawn in the old style after the change: the old file is still the same.
        scene.take(drawn(&scene, place(2, 0, 0), restyled, true));
        assert_eq!(scene.choose(&needed), (needed.to_vec(), Vec::new()));
        let reopened = Version { file: 2, style: 3 };
        scene.follow(reopened);
        assert!(!scene.has_tiles());
        scene.take(drawn(&scene, place(2, 0, 0), restyled, true));
        assert!(!scene.has_tiles(), "drawn from the old file");
    }
}
