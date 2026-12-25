//! The 3D view: the heights of one raster layer, with the pictures of the layers of the 2D map over them.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{self, Pos2, Rect, Ui, pos2};
use eframe::{egui_wgpu, wgpu};
use geotiffy_core::{
    Area, CELLS, Camera, Crs, EXAGGERATION, FIELD_OF_VIEW, FINEST_3D_LEVEL, Ground, HeightGrid,
    In3d, Label, LayerData, LayerId, Light, MOST_TILT, Picture, PlacedFeatures, PlacedRaster,
    Ruler, Service, ShapeKind, Shapes3d, Sight, Styled, Surface, TileGrid, TilePlace, VectorStyle,
    hit, tiles_in_sight,
};

use geotiffy_scene::gpu;

use super::App;
use super::background::{self, Background, Kind};
use super::basemaps::Basemaps;
use super::files::LayerFile;
use super::jobs::Job;
use super::reader::{Drawn, Look, TILE, TileKey, Version, Wanted};

pub use gpu::Held;

/// What the graphics card knows heights and pictures by: the same tile in another style is another picture.
type Key = (TileKey, Version);

/// What is on the graphics card, as the renderer says.
pub type OnCard = Arc<Mutex<HashSet<Held<Key>>>>;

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

/// A layer whose pictures lie over the ground, as it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Draped {
    pub layer: LayerId,
    pub version: Version,
    /// From 0 to 1.
    pub opacity: f32,
    /// Where it has anything to show. Tiles elsewhere are not read.
    pub extent: Area,
    /// How far, in pixels of a tile, what is drawn of it can reach beyond its extent, as the symbols of points do.
    pub beyond: f64,
    /// Whether its pictures are drawn again by what makes them, as more of what they show arrives: those of a basemap.
    /// Every tile in sight is wanted of it, all the time, and a picture of the same file is never old.
    pub redraws_itself: bool,
}

/// Where the picture of a frame of the 3D view comes, once it is read from the graphics card.
pub type PictureSlot = Arc<Mutex<Option<Result<Picture, String>>>>;

/// A vector layer that the 3D view may draw above the ground, as it is now.
pub struct Lifting {
    pub layer: LayerId,
    /// The name of the layer, for what is said of it.
    pub name: String,
    pub made_of: MadeOf,
    pub features: Arc<PlacedFeatures>,
    /// From 0 to 1.
    pub opacity: f32,
    /// The file, the coordinate system of the map and the band of the heights, for polygons raised from the ground.
    pub ground: Option<(LayerFile, Option<Crs>, usize)>,
    /// What is written at the features, in points of the window, and how large points are.
    pub label: Option<Label>,
    pub point_size: f32,
    /// The most that is drawn of the layer.
    pub most: usize,
}

/// The label of a feature drawn above the ground, where its shapes count from.
struct Text3d {
    at: [f32; 3],
    text: String,
    /// The label of a point goes beside it.
    is_point: bool,
}

/// What a job makes of a vector layer for the 3D view.
type Made = (Shapes3d, Vec<Text3d>);

/// What the shapes of a lifted layer follow: when any of it changes, they are made again.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeOf {
    /// The [`Version::file`] of the layer.
    pub file: u64,
    /// In the pixels of the screen.
    pub style: VectorStyle,
    /// The [`Version::file`] of the layer of the heights, for polygons raised from the ground.
    pub ground: Option<u64>,
    pub metres_per_unit: (f64, f64),
}

/// What the 3D view keeps of a vector layer it may draw above the ground.
struct KeptShapes {
    made_of: MadeOf,
    /// Until the shapes of `made_of` are there.
    job: Option<Job<Result<Made, String>>>,
    /// The latest that came, with what the card knows them by. Those of another style stay until the new ones come.
    shapes: Option<(Version, Arc<Shapes3d>)>,
    /// Those of the features in `shapes`.
    texts: Vec<Text3d>,
    label: Option<Label>,
    point_size: f32,
    /// The features among them that are above the ground, when any are.
    left_out: Option<Arc<Vec<bool>>>,
    opacity: f32,
    /// Why it lies on the ground.
    problem: Option<String>,
}

/// The 3D view of the map, over the heights of one raster layer.
pub struct Scene {
    /// The number of the view that it is shown in.
    pub number: usize,
    /// The layer of the heights.
    pub layer: LayerId,
    band: usize,
    /// Of the source of the layer of the heights.
    version: Version,
    pub camera: Camera,
    pub ground: Ground,
    /// Whether the surface is lit, as a relief is.
    pub is_lit: bool,
    grid: TileGrid,
    extent: Area,
    /// Those of the layer of the heights.
    heights: HashMap<TileKey, KeptHeights>,
    /// Those of every layer over the ground.
    pictures: HashMap<TileKey, KeptPicture>,
    /// From the bottom up.
    draped: Vec<Draped>,
    /// Heights or pictures that could not be read, in the version they were read in.
    failed: HashSet<Key>,
    pub problem: Option<String>,
    on_card: OnCard,
    /// Whether the camera looks at the height of the ground yet.
    is_on_ground: bool,
    /// The place under the pointer, with its height.
    pub pointed: Option<((f64, f64), f64)>,
    /// The ground as the last frame showed it.
    pub in_sight: Option<Arc<InSight>>,
    /// Whether a drag with the first button moves something over the ground, and not the ground.
    pub is_held: bool,
    /// Where to put the picture of the next frame, when one is wanted.
    to_read: Option<PictureSlot>,
    /// The vector layers that may be drawn above the ground, from the bottom up.
    lifted: Vec<(LayerId, KeptShapes)>,
    /// The last number given to shapes, which the card knows them by.
    last_shapes: u64,
    /// The labels written in the last frame, with their places in the window.
    pub labels_shown: Vec<(String, Pos2)>,
    /// The most that the scene draws of a vector layer above the ground, as [`Shapes3d::size`] counts it.
    pub most_lifted: usize,
    /// The surface of the water of a hollow, or of what an eye sees, over all the rest.
    pub water: Option<Arc<Shapes3d>>,
    /// The surface that the card has, and the number it knows it by.
    water_on_card: Option<(Arc<Shapes3d>, u64)>,
}

struct KeptHeights {
    version: Version,
    heights: Arc<HeightGrid>,
    /// Until they are on the card.
    is_waiting: bool,
}

struct KeptPicture {
    version: Version,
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
            number: 0,
            layer,
            band,
            version,
            camera: Camera::of(&extent, 0.0, &ground),
            ground,
            is_lit: true,
            grid,
            extent,
            heights: HashMap::new(),
            pictures: HashMap::new(),
            draped: Vec::new(),
            failed: HashSet::new(),
            problem: None,
            on_card,
            is_on_ground: false,
            pointed: None,
            in_sight: None,
            is_held: false,
            to_read: None,
            lifted: Vec::new(),
            last_shapes: 0,
            labels_shown: Vec::new(),
            most_lifted: geotiffy_core::MOST_IN_3D,
            water: None,
            water_on_card: None,
        }
    }

    /// Follows the vector layers that may be drawn above the ground, from the bottom up: makes their shapes anew when they
    /// have changed, and takes those that are made.
    pub fn lift(&mut self, context: &egui::Context, liftings: Vec<Lifting>) {
        let mut before = std::mem::take(&mut self.lifted);
        for lifting in liftings {
            let (layer, name) = (lifting.layer, lifting.name.clone());
            let found = before.iter().position(|(before, _)| *before == layer);
            let mut kept = match found {
                Some(index) => before.swap_remove(index).1,
                None => KeptShapes {
                    made_of: lifting.made_of.clone(),
                    job: None,
                    shapes: None,
                    texts: Vec::new(),
                    label: None,
                    point_size: 0.0,
                    left_out: None,
                    opacity: lifting.opacity,
                    problem: None,
                },
            };
            kept.opacity = lifting.opacity;
            kept.label = lifting.label.clone();
            kept.point_size = lifting.point_size;
            let is_new = found.is_none() || kept.made_of != lifting.made_of;
            if is_new {
                // The features of another file have other numbers.
                let file = lifting.made_of.file;
                if (kept.shapes.as_ref()).is_some_and(|(version, _)| version.file != file) {
                    kept.shapes = None;
                    kept.texts = Vec::new();
                    kept.left_out = None;
                }
                kept.made_of = lifting.made_of.clone();
                kept.problem = None;
                kept.job = Some(Job::start(context, move || make_shapes(&lifting)));
            }
            let finished = kept.job.as_ref().and_then(Job::result);
            if let Some(result) = finished {
                kept.job = None;
                match result.unwrap_or_else(|| Err("making them stopped unexpectedly".into())) {
                    Ok((shapes, texts)) => {
                        kept.texts = texts;
                        self.last_shapes += 1;
                        let version = Version {
                            file: kept.made_of.file,
                            style: self.last_shapes,
                        };
                        let lifted = shapes.lifted.contains(&true);
                        kept.left_out = lifted.then(|| Arc::new(shapes.lifted.clone()));
                        kept.shapes = Some((version, Arc::new(shapes)));
                    }
                    Err(problem) => {
                        kept.problem = Some(format!("{name} lies on the ground, since {problem}"));
                        kept.shapes = None;
                        kept.texts = Vec::new();
                        kept.left_out = None;
                    }
                }
            }
            self.lifted.push((layer, kept));
        }
    }

    /// The features of a vector layer that are drawn above the ground, and so not over it, when any are.
    pub fn left_out(&self, layer: LayerId) -> Option<Arc<Vec<bool>>> {
        let kept = self.lifted.iter().find(|(lifted, _)| *lifted == layer);
        kept.and_then(|(_, kept)| kept.left_out.clone())
    }

    /// Whether shapes of the vector layers are still being made.
    #[cfg(test)]
    pub fn is_lifting(&self) -> bool {
        self.lifted.iter().any(|(_, kept)| kept.job.is_some())
    }

    /// Looks from where a project says, at the height it says, which the first heights do not change.
    pub fn place_camera(&mut self, camera: Camera) {
        self.camera = camera;
        self.is_on_ground = true;
    }

    /// About what the camera shows: a square around the place it looks at, which [`Camera::of`] would look at from where it
    /// is.
    pub fn seen_area(&self) -> Area {
        let half = self.camera.distance / 1.3 / 2.0;
        let (across, down) = self.ground.metres_per_unit;
        let (x, y) = self.camera.target;
        Area {
            west: x - half / across,
            south: y - half / down,
            east: x + half / across,
            north: y + half / down,
        }
    }

    /// Looks at the middle of an area from far enough to see it, in the direction it looked and as tilted.
    pub fn look_at(&mut self, area: &Area) {
        let fitted = Camera::of(area, self.camera.height, &self.ground);
        self.camera = Camera {
            heading: self.camera.heading,
            tilt: self.camera.tilt,
            ..fitted
        };
    }

    /// Has the next frame read from the graphics card, as it is drawn, into the slot that this gives.
    pub fn read_picture(&mut self) -> PictureSlot {
        let slot = PictureSlot::default();
        self.to_read = Some(slot.clone());
        slot
    }

    /// Whether what is drawn of a layer belongs to the scene.
    pub fn uses(&self, layer: LayerId) -> bool {
        layer == self.layer || self.draped.iter().any(|draped| draped.layer == layer)
    }

    /// The source of the layer of the heights has changed, or the layers over it have. Pictures in an old style stay
    /// until new ones replace them; heights and pictures of an old file go at once.
    pub fn follow(&mut self, version: Version, draped: Vec<Draped>) {
        if version.file != self.version.file {
            self.heights.clear();
        }
        if version != self.version {
            self.problem = None;
        }
        self.version = version;
        let current = |layer: LayerId| {
            let draped = draped.iter().find(|draped| draped.layer == layer);
            (draped.map(|draped| draped.version)).or((layer == self.layer).then_some(version))
        };
        (self.pictures).retain(|key, kept| {
            current(key.layer).is_some_and(|version| version.file == kept.version.file)
        });
        let changed = draped.iter().any(|now| {
            let before = self.draped.iter().find(|before| before.layer == now.layer);
            before.is_none_or(|before| before.version != now.version)
        });
        if changed {
            self.problem = None;
        }
        self.draped = draped;
        let current = |layer: LayerId| match layer == self.layer {
            true => Some(self.version),
            false => (self.draped.iter())
                .find(|draped| draped.layer == layer)
                .map(|draped| draped.version),
        };
        (self.failed).retain(|(key, version)| current(key.layer) == Some(*version));
    }

    /// Takes the heights or a picture that the threads have drawn for it.
    pub fn take(&mut self, drawn: Drawn) {
        let key = drawn.key;
        let current = match key.layer == self.layer {
            true => Some(self.version),
            false => (self.draped.iter())
                .find(|draped| draped.layer == key.layer)
                .map(|draped| draped.version),
        };
        let Some(current) = current.filter(|current| current.file == drawn.version.file) else {
            return;
        };
        match drawn.result {
            Ok(picture) => {
                if let Some(heights) = drawn.heights {
                    if !self.is_on_ground
                        && let Some((low, high)) = heights.range()
                    {
                        self.camera.height = (low + high) / 2.0;
                        self.is_on_ground = true;
                    }
                    let heights = KeptHeights {
                        version: drawn.version,
                        heights: Arc::new(heights),
                        is_waiting: true,
                    };
                    self.heights.insert(key, heights);
                }
                // That of the layer of the heights when it is hidden is not kept.
                if self.draped.iter().any(|draped| draped.layer == key.layer) {
                    let picture = KeptPicture {
                        version: drawn.version,
                        picture: Some(Arc::new(picture)),
                    };
                    self.pictures.insert(key, picture);
                }
            }
            Err(problem) => {
                // A basemap draws its tiles again as more arrive, each time with another style.
                let redraws_itself = (self.draped.iter())
                    .any(|draped| draped.layer == key.layer && draped.redraws_itself);
                if drawn.version == current || redraws_itself {
                    self.failed.insert((key, current));
                    self.problem.get_or_insert(problem);
                }
            }
        }
    }

    fn key(&self, layer: LayerId, place: TilePlace) -> TileKey {
        TileKey {
            layer,
            look: Look::View(self.number),
            level: place.level,
            x: place.x,
            y: place.y,
        }
    }

    /// Whether any heights have come in.
    #[cfg(test)]
    pub fn has_tiles(&self) -> bool {
        !self.heights.is_empty()
    }

    #[cfg(test)]
    pub fn kept_count(&self) -> usize {
        self.heights.len()
    }

    /// What the renderer draws behind the ground. The floor of the grid lies a little under the lowest ground shown so far.
    fn backdrop(&self, background: Background, is_dark: bool) -> gpu::Backdrop {
        match background.kind {
            Kind::Grid => {
                let (lowest, highest) =
                    (self.height_range()).unwrap_or((self.camera.height, self.camera.height));
                let under = 0.02 * (highest - lowest) + 1.0;
                let exaggeration = self.ground.exaggeration;
                let [floor, lines, strong] = background::grid_colours(is_dark).map(|colour| {
                    let [red, green, blue, _] = colour.to_array();
                    [red, green, blue]
                });
                gpu::Backdrop::Grid {
                    height: (lowest - under - self.camera.height) * exaggeration,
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

    /// The lowest and highest heights that the tiles have shown so far.
    fn height_range(&self) -> Option<(f64, f64)> {
        (self.heights.values())
            .filter_map(|kept| kept.heights.range())
            .reduce(|one, other| (one.0.min(other.0), one.1.max(other.1)))
    }

    /// Whether a layer over the ground has anything to show in a tile.
    fn reaches(&self, draped: &Draped, place: TilePlace) -> bool {
        let area = self.grid.area(place);
        let beyond = draped.beyond * area.width() / TILE as f64;
        let extent = &draped.extent;
        area.west < extent.east + beyond
            && area.east > extent.west - beyond
            && area.south < extent.north + beyond
            && area.north > extent.south - beyond
    }

    /// Where to draw the ground for the tiles in sight, and what to read for them, the most urgent first.
    fn choose(&self, needed: &[TilePlace]) -> (Vec<TilePlace>, Vec<Wanted>) {
        let coarsest = self.grid.coarsest(&self.extent);
        let mut drawn = HashSet::new();
        let mut wanted: HashMap<TileKey, Wanted> = HashMap::new();
        let is_failed = |key: TileKey, version: Version| self.failed.contains(&(key, version));
        for &place in needed {
            // Pictures, in the place they will be drawn once its heights are there.
            for draped in self
                .draped
                .iter()
                .filter(|draped| self.reaches(draped, place))
            {
                let key = self.key(draped.layer, place);
                let is_current = !draped.redraws_itself
                    && (self.pictures.get(&key)).is_some_and(|kept| kept.version == draped.version);
                if !is_current && !is_failed(key, draped.version) {
                    wanted.insert(key, self.wanted(key, None));
                }
            }
            // Until its heights are there, the nearest coarser ones that are stand in for them.
            let mut at = place;
            loop {
                let key = self.key(self.layer, at);
                let is_current = (self.heights.get(&key))
                    .is_some_and(|kept| kept.version.file == self.version.file);
                if !is_current && !is_failed(key, self.version) {
                    wanted.insert(key, self.wanted(key, Some(self.band)));
                }
                if self.heights.contains_key(&key) {
                    drawn.insert(at);
                    break;
                }
                if at.level >= coarsest {
                    break;
                }
                at = parent(at);
            }
        }
        // Ground that stands in for others hides those of them that are there, which would lie in the same place.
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
        let mut wanted: Vec<Wanted> = wanted.into_values().collect();
        let distance = |key: &TileKey| {
            let area = self.grid.area(place_of(*key));
            let local = (self.camera).local(&self.ground, area.centre(), self.camera.height);
            let eye = self.camera.sight(1.0).eye;
            let squares = (0..3).map(|axis| (local[axis] - eye[axis]).powi(2));
            squares.sum::<f64>()
        };
        // Coarser ones first, which stand in for the others soonest, then the nearest, heights before pictures.
        wanted.sort_by(|one, other| {
            let (one, other) = (&one.key, &other.key);
            (other.level.cmp(&one.level))
                .then(distance(one).total_cmp(&distance(other)))
                .then((one.layer != self.layer).cmp(&(other.layer != self.layer)))
                .then((one.y, one.x).cmp(&(other.y, other.x)))
                .then(self.order(one.layer).cmp(&self.order(other.layer)))
        });
        (drawn, wanted)
    }

    /// Where a layer lies among those over the ground, from the bottom.
    fn order(&self, layer: LayerId) -> usize {
        (self.draped.iter())
            .position(|draped| draped.layer == layer)
            .unwrap_or(usize::MAX)
    }

    /// A tile to read. The pictures of the layer of the heights come with them, and theirs with the picture of that
    /// layer when it is over the ground too.
    fn wanted(&self, key: TileKey, heights: Option<usize>) -> Wanted {
        let is_current = |kept: &KeptHeights| kept.version.file == self.version.file;
        let heights = match key.layer == self.layer {
            true => {
                heights.or((!self.heights.get(&key).is_some_and(is_current)).then_some(self.band))
            }
            false => None,
        };
        Wanted {
            key,
            area: self.grid.area(place_of(key)),
            heights,
        }
    }

    /// The pictures over the ground of a tile, from the bottom up. A coarser picture stands in, in part, for one that is
    /// missing.
    fn drapes(&self, place: TilePlace) -> Vec<gpu::Drape<Key>> {
        let coarsest = self.grid.coarsest(&self.extent);
        let mut drapes = Vec::new();
        for draped in self
            .draped
            .iter()
            .filter(|draped| self.reaches(draped, place))
        {
            let mut at = place;
            let found = loop {
                let key = self.key(draped.layer, at);
                if let Some(kept) = self.pictures.get(&key) {
                    break Some((key, kept.version));
                }
                if at.level >= coarsest {
                    break None;
                }
                at = parent(at);
            };
            let Some(picture) = found else {
                continue;
            };
            let across = 2_f64.powi(at.level - place.level);
            let west = (place.x as f64 - at.x as f64 * across) / across;
            let north = (place.y as f64 - at.y as f64 * across) / across;
            let size = 1.0 / across;
            drapes.push(gpu::Drape {
                picture,
                opacity: draped.opacity,
                within: [west as f32, north as f32, size as f32, size as f32],
            });
        }
        drapes
    }

    /// Whether a skirt hangs from the north, east, south and west edges of a tile: where the ground beside it is drawn
    /// coarser or finer, and so has other heights along the edge. Each of the two hangs one, since the crack opens
    /// below the edge that lies higher, which can be either. Tiles of the same level have the same heights there.
    /// `holding` has the places that hold finer drawn tiles, as `holding_finer` makes it.
    fn skirts(
        &self,
        place: TilePlace,
        drawn: &HashSet<TilePlace>,
        holding: &HashSet<TilePlace>,
    ) -> [bool; 4] {
        let coarsest = self.grid.coarsest(&self.extent);
        let differs = |(x, y): (i64, i64)| {
            let mut at = TilePlace {
                x: place.x + x,
                y: place.y + y,
                ..place
            };
            if holding.contains(&at) {
                return true;
            }
            while at.level < coarsest {
                at = parent(at);
                if drawn.contains(&at) {
                    return true;
                }
            }
            false
        };
        [(0, -1), (1, 0), (0, 1), (-1, 0)].map(differs)
    }

    /// The heights that the north, east, south and west edges of a tile take, as [`gpu::Placed`] has them: at each corner of
    /// cells, those of the coarsest drawn tile that touches it, if that one is coarser. Every tile that touches a place
    /// gives it the same height then, and the corners of four tiles too.
    fn edges(&self, place: TilePlace, drawn: &HashSet<TilePlace>) -> [Vec<f32>; 4] {
        let coarsest = self.grid.coarsest(&self.extent);
        // The drawn tile at a place of this level, or around it.
        let covering = |x: i64, y: i64| {
            let mut at = TilePlace { x, y, ..place };
            loop {
                if drawn.contains(&at) {
                    return Some(at);
                }
                if at.level >= coarsest {
                    return None;
                }
                at = parent(at);
            }
        };
        // The coarsest of the drawn tiles at the places beside, if it is coarser than this one.
        let coarser = |beside: &[(i64, i64)]| {
            (beside.iter())
                .filter_map(|(x, y)| covering(place.x + x, place.y + y))
                .filter(|tile| tile.level > place.level)
                .max_by_key(|tile| tile.level)
                .and_then(|tile| self.heights.get(&self.key(self.layer, tile)))
        };
        let area = self.grid.area(place);
        let last = CELLS;
        // The height of a coarser tile at a corner of cells, by its column and row in this one.
        let height = |kept: Option<&KeptHeights>, (column, row): (usize, usize)| {
            let x = area.west + column as f64 / last as f64 * area.width();
            let y = area.north - row as f64 / last as f64 * area.height();
            kept.and_then(|kept| kept.heights.height_at((x, y)))
                .map_or(f32::NAN, |height| height as f32)
        };
        let edge =
            |corner: fn(usize) -> (usize, usize), beside: (i64, i64), ends: [&[(i64, i64)]; 2]| {
                let (first, across, end) = (coarser(ends[0]), coarser(&[beside]), coarser(ends[1]));
                if first.is_none() && across.is_none() && end.is_none() {
                    return Vec::new();
                }
                (0..=last)
                    .map(|index| match index {
                        0 => height(first, corner(index)),
                        _ if index == last => height(end, corner(index)),
                        _ => height(across, corner(index)),
                    })
                    .collect()
            };
        // Around the north-west, north-east, south-east and south-west corners.
        let (nw, ne) = ([(-1, 0), (-1, -1), (0, -1)], [(0, -1), (1, -1), (1, 0)]);
        let (se, sw) = ([(1, 0), (1, 1), (0, 1)], [(0, 1), (-1, 1), (-1, 0)]);
        [
            edge(|index| (index, 0), (0, -1), [&nw, &ne]),
            edge(|index| (CELLS, index), (1, 0), [&ne, &se]),
            edge(|index| (index, CELLS), (0, 1), [&sw, &se]),
            edge(|index| (0, index), (-1, 0), [&nw, &sw]),
        ]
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
        let on_card = self
            .on_card
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        self.heights.retain(|key, kept| {
            let is_on_card = on_card.contains(&Held::Heights((*key, kept.version)));
            if is_on_card {
                kept.is_waiting = false;
            }
            is_on_card || kept.is_waiting
        });
        self.pictures.retain(|key, kept| {
            let is_on_card = on_card.contains(&Held::Picture((*key, kept.version)));
            if is_on_card {
                kept.picture = None;
            }
            is_on_card || kept.picture.is_some()
        });
        let surface = Surface {
            grid: self.grid,
            extent: self.extent,
            heights: self
                .height_range()
                .unwrap_or((self.camera.height, self.camera.height)),
        };
        let needed = tiles_in_sight(&self.camera, &self.ground, &surface, size, gpu::MOST_DRAWN);
        let (drawn, wanted) = self.choose(&needed);
        let sight = self.camera.sight(size.0 / size.1);
        let in_sight = InSight {
            camera: self.camera,
            ground: self.ground,
            sight,
            grid: self.grid,
            coarsest: self.grid.coarsest(&self.extent),
            tiles: (drawn.iter())
                .map(|place| {
                    let kept = &self.heights[&self.key(self.layer, *place)];
                    (*place, kept.heights.clone())
                })
                .collect(),
            lifted: (self.lifted.iter())
                .filter_map(|(_, kept)| Some(kept.shapes.as_ref()?.1.clone()))
                .collect(),
        };
        self.pointed = (response.hover_pos()).and_then(|pointer| in_sight.place(window, pointer));
        let in_sight = Arc::new(in_sight);
        self.in_sight = Some(in_sight.clone());
        let mut heights = Vec::new();
        let mut pictures = Vec::new();
        let mut tiles = Vec::new();
        let all: HashSet<TilePlace> = drawn.iter().copied().collect();
        let holding = holding_finer(&all, self.grid.coarsest(&self.extent));
        for place in drawn {
            let tile = self.key(self.layer, place);
            let kept = &self.heights[&tile];
            let key = (tile, kept.version);
            if kept.is_waiting {
                heights.push((key, kept.heights.clone()));
            }
            let drapes = self.drapes(place);
            for drape in &drapes {
                let kept = &self.pictures[&drape.picture.0];
                if let Some(picture) = &kept.picture {
                    pictures.push((drape.picture, picture.clone()));
                }
            }
            let area = self.grid.area(place);
            let local = |x, y| (self.camera).local(&self.ground, (x, y), self.camera.height);
            let (corner, far) = (local(area.west, area.north), local(area.east, area.south));
            tiles.push(gpu::Placed {
                heights: key,
                corner: [corner[0], corner[1]],
                far: [far[0], far[1]],
                skirts: self.skirts(place, &all, &holding),
                edges: self.edges(place, &all),
                drapes,
            });
        }
        let mut shapes = Vec::new();
        let mut lifted = Vec::new();
        for (layer, kept) in &self.lifted {
            let Some((version, made)) = &kept.shapes else {
                continue;
            };
            if made.size() == 0 {
                continue;
            }
            let key = (shapes_key(*layer, self.number), *version);
            shapes.push((key, made.clone()));
            let target = self.camera.target;
            let (across, down) = self.ground.metres_per_unit;
            lifted.push(gpu::Lifted {
                shapes: key,
                shift: [made.origin.0 - target.0, made.origin.1 - target.1],
                metres_per_unit: [across, down],
                opacity: kept.opacity,
            });
        }
        if let Some(water) = self.water.clone().filter(|water| water.size() > 0) {
            let known = (self.water_on_card.as_ref())
                .filter(|(on_card, _)| Arc::ptr_eq(on_card, &water))
                .map(|(_, number)| *number);
            let number = known.unwrap_or_else(|| {
                self.last_shapes += 1;
                self.last_shapes
            });
            self.water_on_card = Some((water.clone(), number));
            let version = Version {
                file: 0,
                style: number,
            };
            let key = (water_key(self.layer, self.number), version);
            shapes.push((key, water.clone()));
            let target = self.camera.target;
            let (across, down) = self.ground.metres_per_unit;
            lifted.push(gpu::Lifted {
                shapes: key,
                shift: [water.origin.0 - target.0, water.origin.1 - target.1],
                metres_per_unit: [across, down],
                opacity: 1.0,
            });
        }
        let paint = Paint {
            heights,
            pictures,
            tiles,
            shapes,
            lifted,
            sight,
            base: self.camera.height,
            exaggeration: self.ground.exaggeration,
            light: self.is_lit.then(|| towards(Light::USUAL)),
            backdrop: self.backdrop(background, ui.visuals().dark_mode),
            size: (size.0 as u32, size.1 as u32),
            read: self.to_read.take(),
            number: self.number,
        };
        let callback = egui_wgpu::Callback::new_paint_callback(window, paint);
        ui.painter().with_clip_rect(window).add(callback);
        self.show_labels(ui, window, &in_sight);
        self.show_compass(ui, window);
        let lifting = (self.lifted.iter()).filter_map(|(_, kept)| kept.problem.as_ref());
        if let Some(problem) = lifting.chain(&self.problem).next() {
            let problem = match Some(problem) == self.problem.as_ref() {
                true => format!("Part of it cannot be shown: {problem}"),
                false => problem.clone(),
            };
            egui::Area::new(egui::Id::unique(("problem in 3D", self.number)))
                .fixed_pos(window.left_bottom() + egui::vec2(8.0, -40.0))
                .show(&context, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(problem);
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
                let target = &mut self.camera.target;
                target.0 = (target.0 - (to[0] - from[0]) / across)
                    .clamp(self.extent.west, self.extent.east);
                target.1 = (target.1 - (to[1] - from[1]) / down)
                    .clamp(self.extent.south, self.extent.north);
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
                self.zoom(factor, self.pointed);
            }
        }
        if !has_keys || ui.memory(|memory| memory.focused().is_some()) {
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
            self.see_all();
        }
    }

    /// Writes the labels of the features drawn above the ground at their places in the window, the nearest first, leaving
    /// out those that the ground is in front of and those that would lie over another.
    fn show_labels(&mut self, ui: &Ui, window: Rect, in_sight: &InSight) {
        self.labels_shown.clear();
        let mut near = Vec::new();
        // From the top layer down, so that its labels win between two at the same distance.
        for (_, kept) in self.lifted.iter().rev() {
            let (Some(label), Some((_, shapes))) = (&kept.label, &kept.shapes) else {
                continue;
            };
            for text in &kept.texts {
                let place = (
                    shapes.origin.0 + f64::from(text.at[0]),
                    shapes.origin.1 + f64::from(text.at[1]),
                );
                let height = f64::from(text.at[2]);
                let Some(at) = in_sight.to_window(window, place, height) else {
                    continue;
                };
                if window.contains(at) {
                    let distance = in_sight.distance(place, height);
                    near.push((distance, at, text, label, kept.point_size));
                }
            }
        }
        near.sort_by(|one, other| one.0.total_cmp(&other.0));
        let painter = ui.painter().with_clip_rect(window);
        let mut taken: Vec<Rect> = Vec::new();
        for (distance, at, text, label, point_size) in near {
            if taken.len() >= MOST_LABELS_IN_3D {
                break;
            }
            let ground = in_sight.place(window, at);
            let is_behind = ground
                .is_some_and(|(place, height)| in_sight.distance(place, height) < distance * 0.99);
            if is_behind {
                continue;
            }
            let font = egui::FontId::proportional(label.size);
            let [red, green, blue] = label.colour;
            let colour = egui::Color32::from_rgb(red, green, blue);
            let galley = painter.layout_no_wrap(text.text.clone(), font.clone(), colour);
            let size = galley.size();
            let corner = match text.is_point {
                true => at + egui::vec2(point_size / 2.0 + 3.0, -size.y / 2.0),
                false => at - size / 2.0,
            };
            let around = Rect::from_min_size(corner, size).expand(2.0);
            if taken.iter().any(|other| other.intersects(around)) {
                continue;
            }
            taken.push(around);
            let [red, green, blue] = label.edge();
            let edge = egui::Color32::from_rgb(red, green, blue);
            let edged = painter.layout_no_wrap(text.text.clone(), font, edge);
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
            painter.galley(corner, galley, colour);
            self.labels_shown.push((text.text.clone(), at));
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

    /// Looks at the whole surface from the south, as at first.
    pub fn see_all(&mut self) {
        self.camera = Camera {
            height: self.camera.height,
            ..Camera::of(&self.extent, self.camera.height, &self.ground)
        };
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
        let finest = (self.heights.values())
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

/// The ground of the 3D view as the last frame showed it: where a point of the window lies on it, and where a place on it
/// shows in the window.
pub struct InSight {
    camera: Camera,
    ground: Ground,
    sight: Sight,
    grid: TileGrid,
    coarsest: i32,
    /// The heights of the tiles that were drawn.
    tiles: HashMap<TilePlace, Arc<HeightGrid>>,
    /// What was drawn above the ground.
    lifted: Vec<Arc<Shapes3d>>,
}

impl InSight {
    /// The place on the ground under a point of the window, with its height. `None` over the sky.
    pub fn place(&self, window: Rect, point: Pos2) -> Option<((f64, f64), f64)> {
        let ray = Camera::ray(&self.sight, ndc(window, point));
        let tiles = self.tiles.values().map(|heights| &**heights);
        hit(&self.camera, &self.ground, &ray, tiles)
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
                .find_map(|tile| self.tiles.get(&tile)?.height_at((x, y)))
        })
    }

    /// Where a place at a height shows in the window. `None` behind the camera, or too near it to be drawn.
    pub fn to_window(&self, window: Rect, place: (f64, f64), height: f64) -> Option<Pos2> {
        let local = self.camera.local(&self.ground, place, height);
        let [x, y, _, w] = self.sight.view_projection.apply(local);
        // Not a number too.
        if w.is_nan() || w < self.sight.near {
            return None;
        }
        let centre = window.center();
        Some(pos2(
            centre.x + (x / w) as f32 * window.width() / 2.0,
            centre.y - (y / w) as f32 * window.height() / 2.0,
        ))
    }

    /// How far a place at a height is from the eye, in metres as the view has them.
    pub fn distance(&self, place: (f64, f64), height: f64) -> f64 {
        let local = self.camera.local(&self.ground, place, height);
        let squares = (0..3).map(|axis| (local[axis] - self.sight.eye[axis]).powi(2));
        squares.sum::<f64>().sqrt()
    }

    /// What is drawn above the ground under a point of the window: its place on the map and its height. Surfaces are met by
    /// the ray through the point, lines and points where they are drawn within a few points of it. The nearest counts.
    pub fn lifted_at(&self, window: Rect, point: Pos2) -> Option<((f64, f64), f64)> {
        let ray = Camera::ray(&self.sight, ndc(window, point));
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
                    self.camera.local(&self.ground, place, height)
                };
                if let Some(t) = through_triangle(&ray, [local(0), local(1), local(2)]) {
                    let at = std::array::from_fn(|axis| ray.origin[axis] + t * ray.direction[axis]);
                    let (place, height) = self.camera.on_map(&self.ground, at);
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
        let local = self.camera.local(&self.ground, place, height);
        let squares = (0..3).map(|axis| (local[axis] - self.sight.eye[axis]).powi(2));
        let distance = squares.sum::<f64>().sqrt();
        let metres =
            distance * 2.0 * (FIELD_OF_VIEW / 2.0).tan() / f64::from(window.height().max(1.0));
        let (across, down) = self.ground.metres_per_unit;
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

    /// The button "3D" on the toolbar of the map, and while the map is in 3D, what it is drawn with.
    pub(super) fn show_3d_tools(&mut self, ui: &mut Ui) {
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
        let is_possible = is_on || (self.scene_card.is_some() && first.is_some());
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
            let ground = heights.map(|heights| (heights.file.clone(), map, scene.band));
            let made_of = MadeOf {
                file: shown.version.file,
                style: super::vectors::in_pixels(style.clone(), self.pixels_per_point),
                ground: ground.as_ref().map(|_| scene.version.file),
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

/// What the card knows the shapes of a vector layer by, with their version: no tile has this place.
fn shapes_key(layer: LayerId, number: usize) -> TileKey {
    TileKey {
        layer,
        look: Look::View(number),
        level: i32::MAX,
        x: 0,
        y: 0,
    }
}

/// What the card knows the surface of water by: neither a tile nor a vector layer has this place.
fn water_key(layer: LayerId, number: usize) -> TileKey {
    TileKey {
        layer,
        look: Look::View(number),
        level: i32::MAX,
        x: 1,
        y: 0,
    }
}

fn place_of(key: TileKey) -> TilePlace {
    TilePlace {
        level: key.level,
        x: key.x,
        y: key.y,
    }
}

/// The places of coarser levels, up to `coarsest`, that hold a drawn tile.
fn holding_finer(drawn: &HashSet<TilePlace>, coarsest: i32) -> HashSet<TilePlace> {
    let mut holding = HashSet::new();
    for place in drawn {
        let mut at = *place;
        while at.level < coarsest {
            at = parent(at);
            if !holding.insert(at) {
                break;
            }
        }
    }
    holding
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

/// Towards a light, in metres to the east, the north and up.
fn towards(light: Light) -> [f64; 3] {
    let (direction, height) = (light.direction.to_radians(), light.height.to_radians());
    [
        direction.sin() * height.cos(),
        direction.cos() * height.cos(),
        height.sin(),
    ]
}

/// The grid of the tiles of the 2D map.
pub fn grid(corner: (f64, f64), unit: f64) -> TileGrid {
    TileGrid {
        corner,
        unit,
        pixels: TILE,
    }
}

/// What the 3D view draws of a vector layer above the ground. Opens the file of the heights when it needs them: for
/// polygons raised from the ground, and for heights above it. Not for the thread of the window.
fn make_shapes(lifting: &Lifting) -> Result<Made, String> {
    let mut opened = None;
    let mut failed = None;
    let mut ground_at = |places: &[(f64, f64)]| {
        let Some((file, map, band)) = &lifting.ground else {
            return Ok(vec![None; places.len()]);
        };
        if opened.is_none() {
            match file.open() {
                Ok((in_use, raster)) => {
                    opened = Some((in_use, PlacedRaster::new(raster, map.as_ref())?));
                }
                Err(problem) => {
                    failed = Some(problem);
                    return Ok(vec![None; places.len()]);
                }
            }
        }
        let (_, raster) = opened.as_ref().expect("it was opened");
        Ok(raster.values_at_places(places, *band)?.values)
    };
    let made = &lifting.made_of;
    let shapes = (lifting.features).shapes_3d_within(
        &made.style,
        made.metres_per_unit,
        &mut ground_at,
        lifting.most,
    );
    if let Some(problem) = failed {
        return Err(format!(
            "the heights of the ground cannot be read: {problem}"
        ));
    }
    let shapes = shapes.map_err(|error| error.to_string())?;
    let features = lifting.features.features();
    let texts = (lifting.label.iter())
        .flat_map(|label| {
            (shapes.anchors.iter()).filter_map(|anchor| {
                Some(Text3d {
                    at: anchor.at,
                    text: label.text(features, anchor.feature)?,
                    is_point: anchor.kind == ShapeKind::Points,
                })
            })
        })
        .collect();
    Ok((shapes, texts))
}

/// The most labels the 3D view writes at once.
const MOST_LABELS_IN_3D: usize = 200;

/// How near a line or a point a click names it, in points of the window, beyond its width.
const PICK: f32 = 4.0;

/// A frame of the scene, for the graphics card.
struct Paint {
    heights: Vec<(Key, Arc<HeightGrid>)>,
    pictures: Vec<(Key, Arc<Picture>)>,
    tiles: Vec<gpu::Placed<Key>>,
    /// Of the vector layers drawn above the ground, to put on the card when it has not got them.
    shapes: Vec<(Key, Arc<Shapes3d>)>,
    lifted: Vec<gpu::Lifted<Key>>,
    sight: Sight,
    base: f64,
    exaggeration: f64,
    light: Option<[f64; 3]>,
    backdrop: gpu::Backdrop,
    size: (u32, u32),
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
        for (key, heights) in &self.heights {
            if !renderer.has(&Held::Heights(*key)) {
                renderer.upload_heights(device, queue, *key, heights);
            }
        }
        for (key, picture) in &self.pictures {
            if !renderer.has(&Held::Picture(*key)) {
                renderer.upload_picture(device, queue, *key, picture);
            }
        }
        for (key, shapes) in &self.shapes {
            if !renderer.has(&Held::Shapes(*key)) {
                renderer.upload_shapes(device, queue, *key, shapes);
            }
        }
        let view = gpu::View {
            sight: &self.sight,
            base: self.base,
            exaggeration: self.exaggeration,
            light: self.light,
            backdrop: self.backdrop,
            size: self.size,
            tiles: &self.tiles,
            lifted: &self.lifted,
        };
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
    use geotiffy_core::{CELLS, LayerData, Map, Raster, RasterLayer};

    use super::*;

    const VERSION: Version = Version { file: 1, style: 1 };

    /// A raster of 2048 pixels each way, in tiles up to level 2, with another layer that can lie over it.
    fn scene() -> (Scene, LayerId) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("map.tif");
        test_files::write(&path, "ZSTD");
        let raster = Raster::open(&path).unwrap();
        let (info, style) = (raster.info().clone(), raster.first_style().unwrap());
        let data = || {
            LayerData::Raster(Box::new(RasterLayer {
                info: info.clone(),
                style: style.clone(),
                live: None,
            }))
        };
        let mut map = Map::default();
        let layer = map.add("map", data());
        let other = map.add("other", data());
        let extent = Area {
            west: 0.0,
            south: -2048.0,
            east: 2048.0,
            north: 0.0,
        };
        let grid = grid((0.0, 0.0), 1.0);
        let scene = Scene::new(layer, 1, VERSION, extent, grid, None, OnCard::default());
        (scene, other)
    }

    fn place(level: i32, x: i64, y: i64) -> TilePlace {
        TilePlace { level, x, y }
    }

    fn drawn(
        scene: &Scene,
        layer: LayerId,
        place: TilePlace,
        version: Version,
        heights: bool,
    ) -> Drawn {
        let area = scene.grid.area(place);
        let side = CELLS + 3;
        Drawn {
            key: scene.key(layer, place),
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

    /// The places wanted of a layer, in their order, and whether heights are wanted with each.
    fn wanted_of(wanted: &[Wanted], layer: LayerId) -> Vec<(TilePlace, bool)> {
        (wanted.iter())
            .filter(|wanted| wanted.key.layer == layer)
            .map(|wanted| (place_of(wanted.key), wanted.heights == Some(1)))
            .collect()
    }

    fn over(layer: LayerId, version: Version, extent: Area) -> Draped {
        Draped {
            layer,
            version,
            opacity: 0.5,
            extent,
            beyond: 0.0,
            redraws_itself: false,
        }
    }

    #[test]
    fn coarser_heights_stand_in_for_missing_ones_and_hide_those_of_their_own_that_are_there() {
        let (mut scene, _) = scene();
        let layer = scene.layer;
        let needed = [place(1, 0, 0), place(1, 1, 0)];
        let (shown, wanted) = scene.choose(&needed);
        assert!(shown.is_empty());
        // The one that stands in for both comes first.
        let with = |place| (place, true);
        assert_eq!(
            wanted_of(&wanted, layer),
            [
                with(place(2, 0, 0)),
                with(place(1, 0, 0)),
                with(place(1, 1, 0))
            ]
        );
        for tile in [place(2, 0, 0), place(1, 0, 0)] {
            scene.take(drawn(&scene, layer, tile, VERSION, true));
        }
        let (shown, wanted) = scene.choose(&needed);
        assert_eq!(shown, [place(2, 0, 0)]);
        assert_eq!(wanted_of(&wanted, layer), [with(place(1, 1, 0))]);
        scene.take(drawn(&scene, layer, place(1, 1, 0), VERSION, true));
        let (shown, wanted) = scene.choose(&needed);
        assert_eq!(sorted(shown), [place(1, 0, 0), place(1, 1, 0)]);
        assert!(wanted.is_empty());
        // The first heights put the camera on the ground.
        assert_eq!(scene.camera.height, 2.0);
    }

    #[test]
    fn a_tile_drawn_without_heights_is_asked_for_again_and_one_that_failed_waits_for_a_change() {
        let (mut scene, _) = scene();
        let layer = scene.layer;
        let needed = [place(2, 0, 0)];
        scene.take(drawn(&scene, layer, place(2, 0, 0), VERSION, false));
        assert!(!scene.has_tiles());
        assert_eq!(
            wanted_of(&scene.choose(&needed).1, layer),
            [(needed[0], true)]
        );
        let failed = Drawn {
            result: Err("it has no band 3".into()),
            ..drawn(&scene, layer, place(2, 0, 0), VERSION, true)
        };
        scene.take(failed);
        assert_eq!(scene.problem.as_deref(), Some("it has no band 3"));
        assert!(scene.choose(&needed).1.is_empty());
        let restyled = Version {
            style: 2,
            ..VERSION
        };
        scene.follow(restyled, Vec::new());
        assert_eq!(scene.problem, None);
        assert_eq!(
            wanted_of(&scene.choose(&needed).1, layer),
            [(needed[0], true)]
        );
    }

    #[test]
    fn layers_lie_over_the_ground_from_the_bottom_up_and_a_coarser_picture_stands_in_with_its_part()
    {
        let (mut scene, other) = scene();
        let layer = scene.layer;
        let everywhere = scene.extent;
        // The heights' own layer at the bottom, the other one over it.
        let draped = vec![
            over(layer, VERSION, everywhere),
            over(other, VERSION, everywhere),
        ];
        scene.follow(VERSION, draped);
        let needed = [place(1, 1, 0)];
        let (_, wanted) = scene.choose(&needed);
        // The picture of the layer of the heights comes with them, that of the other one alone.
        assert_eq!(wanted_of(&wanted, other), [(place(1, 1, 0), false)]);
        assert!(
            wanted_of(&wanted, layer)
                .iter()
                .all(|(_, heights)| *heights)
        );
        scene.take(drawn(&scene, layer, place(1, 1, 0), VERSION, true));
        scene.take(drawn(&scene, other, place(2, 0, 0), VERSION, false));
        let drapes = scene.drapes(place(1, 1, 0));
        let keys: Vec<TileKey> = drapes.iter().map(|drape| drape.picture.0).collect();
        assert_eq!(
            keys,
            [
                scene.key(layer, place(1, 1, 0)),
                scene.key(other, place(2, 0, 0))
            ]
        );
        assert_eq!(drapes[0].within, [0.0, 0.0, 1.0, 1.0]);
        // The eastern half of the coarser picture, in the north.
        assert_eq!(drapes[1].within, [0.5, 0.0, 0.5, 0.5]);
        assert!(drapes.iter().all(|drape| drape.opacity == 0.5));
        // Its own picture is still wanted, and replaces the coarser one.
        assert_eq!(
            wanted_of(&scene.choose(&needed).1, other),
            [(place(1, 1, 0), false)]
        );
        scene.take(drawn(&scene, other, place(1, 1, 0), VERSION, false));
        assert_eq!(scene.drapes(place(1, 1, 0))[1].within, [0.0, 0.0, 1.0, 1.0]);
        assert!(scene.choose(&needed).1.is_empty());
    }

    #[test]
    fn a_layer_is_read_only_where_it_reaches_and_a_hidden_layer_of_heights_is_not_drawn_over_them()
    {
        let (mut scene, other) = scene();
        let layer = scene.layer;
        // The other layer covers only the western half; the layer of the heights is hidden.
        let west = Area {
            east: 1000.0,
            ..scene.extent
        };
        scene.follow(VERSION, vec![over(other, VERSION, west)]);
        assert!(scene.uses(layer) && scene.uses(other));
        let needed = [place(1, 0, 0), place(1, 1, 0)];
        let (_, wanted) = scene.choose(&needed);
        assert_eq!(wanted_of(&wanted, other), [(place(1, 0, 0), false)]);
        for tile in needed {
            scene.take(drawn(&scene, layer, tile, VERSION, true));
        }
        scene.take(drawn(&scene, other, place(1, 0, 0), VERSION, false));
        assert_eq!(scene.drapes(place(1, 0, 0)).len(), 1);
        assert!(scene.drapes(place(1, 1, 0)).is_empty());
        // Its heights are kept, and not its picture.
        assert!(scene.pictures.keys().all(|key| key.layer == other));
        let (shown, wanted) = scene.choose(&needed);
        assert_eq!(sorted(shown), needed);
        assert!(wanted.is_empty());
    }

    #[test]
    fn a_skirt_hangs_on_both_sides_of_an_edge_between_levels_and_nowhere_else() {
        let (scene, _) = scene();
        // Two tiles of level 0 side by side in the second row, and one of level 1 under both.
        let drawn = HashSet::from([place(0, 0, 1), place(0, 1, 1), place(1, 0, 1)]);
        let holding = holding_finer(&drawn, scene.grid.coarsest(&scene.extent));
        let skirts = |at| scene.skirts(at, &drawn, &holding);
        assert_eq!(skirts(place(0, 0, 1)), [false, false, true, false]);
        assert_eq!(skirts(place(0, 1, 1)), [false, false, true, false]);
        // The coarser one hangs one on its north, below the finer ones.
        assert_eq!(skirts(place(1, 0, 1)), [true, false, false, false]);
    }

    #[test]
    fn an_edge_beside_a_coarser_tile_takes_its_heights_and_so_do_the_corners_that_touch_it() {
        let (mut scene, _) = scene();
        // Two tiles of level 0 side by side in the second row, with heights 0, and one of level 1 under both, with 1.
        let tiles = [place(0, 0, 1), place(0, 1, 1), place(1, 0, 1)];
        scene.choose(&tiles);
        for tile in tiles {
            scene.take(drawn(&scene, scene.layer, tile, VERSION, true));
        }
        let drawn = HashSet::from(tiles);
        let edges = |at| {
            (scene.edges(at, &drawn)).map(|edge| {
                (edge.iter())
                    .map(|height| height.is_finite().then_some(*height))
                    .collect::<Vec<_>>()
            })
        };
        let south = vec![Some(1.0); CELLS + 1];
        let corner = [vec![None; CELLS], vec![Some(1.0)]].concat();
        for finer in [place(0, 0, 1), place(0, 1, 1)] {
            assert_eq!(
                edges(finer),
                [Vec::new(), corner.clone(), south.clone(), corner.clone()]
            );
        }
        assert_eq!(edges(place(1, 0, 1)), [const { Vec::new() }; 4]);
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
    fn a_new_style_keeps_the_old_pictures_until_it_comes_and_a_new_file_does_not() {
        let (mut scene, other) = scene();
        let extent = scene.extent;
        let tile = place(2, 0, 0);
        scene.follow(VERSION, vec![over(other, VERSION, extent)]);
        scene.take(drawn(&scene, scene.layer, tile, VERSION, true));
        scene.take(drawn(&scene, other, tile, VERSION, false));
        let restyled = Version {
            style: 2,
            ..VERSION
        };
        scene.follow(VERSION, vec![over(other, restyled, extent)]);
        assert_eq!(scene.drapes(tile).len(), 1);
        assert_eq!(wanted_of(&scene.choose(&[tile]).1, other), [(tile, false)]);
        // Drawn in the old style after the change: the old file is still the same, and it is wanted again.
        scene.take(drawn(&scene, other, tile, VERSION, false));
        assert_eq!(wanted_of(&scene.choose(&[tile]).1, other), [(tile, false)]);
        scene.take(drawn(&scene, other, tile, restyled, false));
        assert!(scene.choose(&[tile]).1.is_empty());
        let reopened = Version { file: 2, style: 3 };
        scene.follow(VERSION, vec![over(other, reopened, extent)]);
        assert!(scene.drapes(tile).is_empty());
        scene.take(drawn(&scene, other, tile, restyled, false));
        assert!(scene.drapes(tile).is_empty(), "drawn from the old file");
        // New heights of the same layer go at once too.
        scene.follow(reopened, vec![over(other, reopened, extent)]);
        assert!(!scene.has_tiles());
    }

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
            camera,
            ground: Ground {
                metres_per_unit: (1.0, 1.0),
                exaggeration: 1.0,
            },
            sight: camera.sight(1.5),
            grid,
            coarsest: 1,
            tiles: tiles.collect(),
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
        coarser.tiles.insert(place, Arc::new(tile));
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
