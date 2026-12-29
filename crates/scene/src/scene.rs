//! What the 3D view shows and which tiles it wants, apart from any window: the window and pictures without one make
//! their frames from it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use geotiffy_core::{
    Area, CELLS, Camera, Crs, Ground, HeightGrid, HeightsFrom, HeightsOver, HeightsProblem, Label,
    LayerId, Light, ModelFolder, Picture, PlacedFeatures, PlacedRaster, Raster, Ruler, ShapeKind,
    Shapes3d, Sight, Surface, TileGrid, TilePlace, VectorStyle, tiles_in_sight,
};

use crate::gpu::{self, Held};
use crate::tiles::{Drawn, Look, TILE, TileKey, Version, Wanted};

/// What the graphics card knows heights and pictures by: the same tile in another style is another picture.
pub type Key = (TileKey, Version);

/// What is on the graphics card, as the renderer says.
pub type OnCard = Arc<Mutex<HashSet<Held<Key>>>>;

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

/// A vector layer that the 3D view may draw above the ground, as it is now.
pub struct Lifting {
    pub layer: LayerId,
    /// The name of the layer, for what is said of it.
    pub name: String,
    pub made_of: MadeOf,
    pub features: Arc<PlacedFeatures>,
    /// From 0 to 1.
    pub opacity: f32,
    /// What opens the raster of the heights, the coordinate system of the map and the band of the heights, for polygons
    /// raised from the ground.
    pub ground: Option<(OpenGround, Option<Crs>, usize)>,
    /// What is written at the features, in points of the window, and how large points are.
    pub label: Option<Label>,
    pub point_size: f32,
    /// The most that is drawn of the layer.
    pub most: usize,
    /// Where the models are that bring heights to those of the ground.
    pub models: ModelFolder,
}

/// Opens the raster of the heights of the ground, with what has to be kept as long as it is read.
pub type OpenGround = Box<dyn FnOnce() -> Result<(Box<dyn Send>, Raster), String> + Send>;

/// The label of a feature drawn above the ground, where its shapes count from.
pub struct Text3d {
    pub at: [f32; 3],
    pub text: String,
    /// The label of a point goes beside it.
    pub is_point: bool,
}

/// What is made of a vector layer for the 3D view, away from the thread of the window.
pub struct Made {
    shapes: Shapes3d,
    texts: Vec<Text3d>,
    /// What to know of its heights.
    about: Option<&'static str>,
}

/// Why nothing was made of a vector layer, so that it lies on the ground.
#[derive(Debug, Clone, PartialEq)]
pub enum NotMade {
    /// Its heights cannot be brought to those of the ground.
    Heights(HeightsProblem),
    Other(String),
}

impl std::fmt::Display for NotMade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotMade::Heights(problem) => problem.fmt(f),
            NotMade::Other(problem) => f.write_str(problem),
        }
    }
}

/// What the shapes of a lifted layer follow: when any of it changes, they are made again.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeOf {
    /// The [`Version::file`] of the layer.
    pub file: u64,
    /// In the pixels of the screen.
    pub style: VectorStyle,
    /// The [`Version::file`] of the layer of the heights, for polygons raised from the ground.
    pub ground: Option<u64>,
    /// What the user says that the heights of the ground count from.
    pub said: Option<HeightsFrom>,
    /// Another number when models have come to the computer.
    pub models: u64,
    pub metres_per_unit: (f64, f64),
}

/// What the 3D view keeps of a vector layer it may draw above the ground.
struct KeptShapes {
    made_of: MadeOf,
    /// The name of the layer, for what is said of it.
    name: String,
    /// The latest that came, with what the card knows them by. Those of another style stay until the new ones come.
    shapes: Option<(Version, Arc<Shapes3d>)>,
    /// Those of the features in `shapes`.
    texts: Vec<Text3d>,
    label: Option<Label>,
    point_size: f32,
    /// The features among them that are above the ground, when any are.
    left_out: Option<Arc<Vec<bool>>>,
    opacity: f32,
    /// Why it lies on the ground, whole and in short.
    problem: Option<(String, NotMade)>,
    /// What to know of its heights.
    about: Option<&'static str>,
}

/// The 3D view of the map, over the heights of one raster layer.
pub struct Scene {
    /// The number of the view that it is shown in.
    pub number: usize,
    /// The layer of the heights.
    pub layer: LayerId,
    pub band: usize,
    /// Of the source of the layer of the heights.
    pub version: Version,
    pub camera: Camera,
    pub ground: Ground,
    /// Whether the surface is lit, as a relief is.
    pub is_lit: bool,
    pub grid: TileGrid,
    pub extent: Area,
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
    /// The vector layers that may be drawn above the ground, from the bottom up.
    lifted: Vec<(LayerId, KeptShapes)>,
    /// The last number given to shapes, which the card knows them by.
    last_shapes: u64,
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

/// The label of a feature drawn above the ground, where it lies.
pub struct LabelAt<'a> {
    /// On the map.
    pub place: (f64, f64),
    pub height: f64,
    pub text: &'a Text3d,
    /// How it is written.
    pub label: &'a Label,
    /// How large the points of its layer are.
    pub point_size: f32,
}

/// A frame of the scene: what to put on the graphics card, and what to draw.
pub struct Frame {
    /// The tiles whose ground is drawn, with their heights.
    pub ground: Vec<(TilePlace, Arc<HeightGrid>)>,
    /// What to read for the tiles in sight, the most urgent first.
    pub wanted: Vec<Wanted>,
    /// Those that the card may not have yet.
    pub heights: Vec<(Key, Arc<HeightGrid>)>,
    pub pictures: Vec<(Key, Arc<Picture>)>,
    pub tiles: Vec<gpu::Placed<Key>>,
    /// Of the vector layers drawn above the ground, which the card may not have yet.
    pub shapes: Vec<(Key, Arc<Shapes3d>)>,
    pub lifted: Vec<gpu::Lifted<Key>>,
    pub sight: Sight,
    pub base: f64,
    pub exaggeration: f64,
    pub light: Option<[f64; 3]>,
    pub size: (u32, u32),
}

impl Frame {
    /// Puts on the card what it has not got.
    pub fn upload(
        &self,
        renderer: &mut gpu::Renderer<Key>,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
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
    }

    /// What the renderer draws, with `backdrop` behind the ground.
    pub fn view(&self, backdrop: gpu::Backdrop) -> gpu::View<'_, Key> {
        gpu::View {
            sight: &self.sight,
            base: self.base,
            exaggeration: self.exaggeration,
            light: self.light,
            backdrop,
            size: self.size,
            part: gpu::Part::WHOLE,
            tiles: &self.tiles,
            lifted: &self.lifted,
        }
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
            lifted: Vec::new(),
            last_shapes: 0,
            most_lifted: geotiffy_core::MOST_IN_3D,
            water: None,
            water_on_card: None,
        }
    }

    /// Follows the vector layers that may be drawn above the ground, from the bottom up. Gives those whose shapes are to be
    /// made anew, since they have changed: what [`make_shapes`] makes of them goes to [`Scene::made`].
    pub fn lift(&mut self, liftings: Vec<Lifting>) -> Vec<Lifting> {
        let mut before = std::mem::take(&mut self.lifted);
        let mut to_make = Vec::new();
        for lifting in liftings {
            let layer = lifting.layer;
            let found = before.iter().position(|(before, _)| *before == layer);
            let mut kept = match found {
                Some(index) => before.swap_remove(index).1,
                None => KeptShapes {
                    made_of: lifting.made_of.clone(),
                    name: lifting.name.clone(),
                    shapes: None,
                    texts: Vec::new(),
                    label: None,
                    point_size: 0.0,
                    left_out: None,
                    opacity: lifting.opacity,
                    problem: None,
                    about: None,
                },
            };
            kept.opacity = lifting.opacity;
            kept.label = lifting.label.clone();
            kept.point_size = lifting.point_size;
            kept.name = lifting.name.clone();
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
                to_make.push(lifting);
            }
            self.lifted.push((layer, kept));
        }
        to_make
    }

    /// Takes what was made of a vector layer that [`Scene::lift`] gave, `None` when the making stopped unexpectedly.
    pub fn made(&mut self, layer: LayerId, made: Option<Result<Made, NotMade>>) {
        let Some((_, kept)) = self.lifted.iter_mut().find(|(lifted, _)| *lifted == layer) else {
            return;
        };
        let stopped = || NotMade::Other("making them stopped unexpectedly".into());
        kept.about = None;
        match made.unwrap_or_else(|| Err(stopped())) {
            Ok(Made {
                shapes,
                texts,
                about,
            }) => {
                kept.texts = texts;
                kept.about = about;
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
                let whole = format!("{} lies on the ground, since {problem}", kept.name);
                kept.problem = Some((whole, problem));
                kept.shapes = None;
                kept.texts = Vec::new();
                kept.left_out = None;
            }
        }
    }

    /// Whether a vector layer is among those that may be drawn above the ground.
    pub fn lifts(&self, layer: LayerId) -> bool {
        self.lifted.iter().any(|(lifted, _)| *lifted == layer)
    }

    /// The features of a vector layer that are drawn above the ground, and so not over it, when any are.
    pub fn left_out(&self, layer: LayerId) -> Option<Arc<Vec<bool>>> {
        let kept = self.lifted.iter().find(|(lifted, _)| *lifted == layer);
        kept.and_then(|(_, kept)| kept.left_out.clone())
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

    /// Whether what is drawn of a layer belongs to the scene.
    pub fn uses(&self, layer: LayerId) -> bool {
        layer == self.layer || self.draped.iter().any(|draped| draped.layer == layer)
    }

    /// What lies over the ground, from the bottom up.
    pub fn draped(&self) -> &[Draped] {
        &self.draped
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
    pub fn has_tiles(&self) -> bool {
        !self.heights.is_empty()
    }

    /// How many tiles of heights it keeps.
    pub fn kept_count(&self) -> usize {
        self.heights.len()
    }

    /// The height of the floor of a grid behind the ground, as [`gpu::Backdrop::Grid`] has it: a little under the lowest
    /// ground shown so far.
    pub fn grid_floor(&self) -> f64 {
        let (lowest, highest) =
            (self.height_range()).unwrap_or((self.camera.height, self.camera.height));
        let under = 0.02 * (highest - lowest) + 1.0;
        (lowest - under - self.camera.height) * self.ground.exaggeration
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

    /// Lets go of the heights and pictures that the renderer has let go of, which are read again when they are wanted.
    pub fn forget_what_the_card_let_go(&mut self) {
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
    }

    /// A frame of `size` pixels, and the tiles to read for the frames that follow.
    pub fn frame(&mut self, size: (f64, f64)) -> Frame {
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
        let mut heights = Vec::new();
        let mut pictures = Vec::new();
        let mut tiles = Vec::new();
        let all: HashSet<TilePlace> = drawn.iter().copied().collect();
        let holding = holding_finer(&all, self.grid.coarsest(&self.extent));
        let mut ground = Vec::new();
        for place in drawn {
            let tile = self.key(self.layer, place);
            let kept = &self.heights[&tile];
            ground.push((place, kept.heights.clone()));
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
        Frame {
            ground,
            wanted,
            heights,
            pictures,
            tiles,
            shapes,
            lifted,
            sight,
            base: self.camera.height,
            exaggeration: self.ground.exaggeration,
            light: self.is_lit.then(|| towards(Light::USUAL)),
            size: (size.0 as u32, size.1 as u32),
        }
    }

    /// Why a vector layer that may be drawn above the ground lies on it, for the first that does.
    pub fn lifting_problem(&self) -> Option<&String> {
        (self.lifted.iter()).find_map(|(_, kept)| Some(&kept.problem.as_ref()?.0))
    }

    /// Why the heights of a vector layer could not be brought to those of the ground, for the first whose could not.
    pub fn heights_problem(&self) -> Option<&HeightsProblem> {
        (self.lifted.iter()).find_map(|(_, kept)| match &kept.problem {
            Some((_, NotMade::Heights(problem))) => Some(problem),
            _ => None,
        })
    }

    /// What to know of the heights of the layers, each with the layers that it holds for, from the top down.
    pub fn about_heights(&self) -> Vec<String> {
        let mut told: Vec<(&str, Vec<&str>)> = Vec::new();
        for (_, kept) in self.lifted.iter().rev() {
            let Some(about) = kept.about else { continue };
            match told.iter_mut().find(|(other, _)| *other == about) {
                Some((_, names)) => names.push(&kept.name),
                None => told.push((about, vec![&kept.name])),
            }
        }
        (told.into_iter())
            .map(|(about, names)| format!("{about}: {}", names.join(", ")))
            .collect()
    }

    /// What was drawn above the ground, of each vector layer, in the last frame.
    pub fn lifted_shapes(&self) -> Vec<Arc<Shapes3d>> {
        (self.lifted.iter())
            .filter_map(|(_, kept)| Some(kept.shapes.as_ref()?.1.clone()))
            .collect()
    }

    /// The labels of the features drawn above the ground, from the top layer down.
    pub fn labels(&self) -> Vec<LabelAt<'_>> {
        let mut labels = Vec::new();
        for (_, kept) in self.lifted.iter().rev() {
            let (Some(label), Some((_, shapes))) = (&kept.label, &kept.shapes) else {
                continue;
            };
            for text in &kept.texts {
                let place = (
                    shapes.origin.0 + f64::from(text.at[0]),
                    shapes.origin.1 + f64::from(text.at[1]),
                );
                labels.push(LabelAt {
                    place,
                    height: f64::from(text.at[2]),
                    text,
                    label,
                    point_size: kept.point_size,
                });
            }
        }
        labels
    }

    /// Looks at the whole surface from the south, as at first.
    pub fn see_all(&mut self) {
        self.camera = Camera {
            height: self.camera.height,
            ..Camera::of(&self.extent, self.camera.height, &self.ground)
        };
    }

    /// Goes nearer by `factor` below 1, further above it, towards a place if one is given.
    pub fn zoom(&mut self, factor: f64, towards: Option<((f64, f64), f64)>) {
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
    pub fn stand_on_ground(&mut self) {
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
/// polygons raised from the ground, for heights above it, and for those that say what they count from. Not for the thread of
/// the window.
pub fn make_shapes(lifting: Lifting) -> Result<Made, NotMade> {
    let (features, made_of) = (&*lifting.features, &lifting.made_of);
    let cannot = |problem: String| {
        NotMade::Other(format!(
            "the heights of the ground cannot be read: {problem}"
        ))
    };
    let (mut open, map, band) = match lifting.ground {
        Some((open, map, band)) => (Some(open), map, band),
        None => (None, None, 0),
    };
    let mut open = || -> Result<Option<_>, String> {
        let Some(open) = open.take() else {
            return Ok(None);
        };
        let (in_use, raster) = open()?;
        let placed = PlacedRaster::new(raster, map.as_ref()).map_err(|error| error.to_string())?;
        Ok(Some((in_use, placed)))
    };
    let all = features.features();
    let names_heights = (all.info().crs.as_ref()).is_some_and(|crs| crs.heights().is_some());
    let has_heights = all.has_heights();
    let mut opened = None;
    let mut over = HeightsOver::default();
    if has_heights.1 || (has_heights.0 && names_heights) {
        opened = open().map_err(cannot)?;
        if let Some((_, raster)) = &opened {
            over = (raster.surface_heights(band, made_of.said))
                .over(all, &lifting.models)
                .map_err(NotMade::Heights)?;
        }
    }
    let mut failed = None;
    let mut ground_at = |places: &[(f64, f64)]| {
        if opened.is_none() && failed.is_none() {
            match open() {
                Ok(found) => opened = found,
                Err(problem) => failed = Some(problem),
            }
        }
        match &opened {
            Some((_, raster)) => Ok(raster.values_at_places(places, band)?.values),
            None => Ok(vec![None; places.len()]),
        }
    };
    let label = lifting.label.as_ref();
    let made = shapes_with(
        features,
        made_of,
        label,
        lifting.most,
        &over,
        &mut ground_at,
    );
    match failed {
        Some(problem) => Err(cannot(problem)),
        None => made,
    }
}

/// What the 3D view draws of a vector layer above the ground, with the heights of the ground at places from `ground_at`.
/// `over` brings its own heights to those.
pub fn shapes_with(
    features: &PlacedFeatures,
    made_of: &MadeOf,
    label: Option<&Label>,
    most: usize,
    over: &HeightsOver,
    ground_at: &mut geotiffy_core::GroundAt<'_>,
) -> Result<Made, NotMade> {
    let shapes = features.shapes_3d_within(
        &made_of.style,
        made_of.metres_per_unit,
        over,
        ground_at,
        most,
    );
    let shapes = shapes.map_err(|error| NotMade::Other(error.to_string()))?;
    let all = features.features();
    let texts = (label.iter())
        .flat_map(|label| {
            (shapes.anchors.iter()).filter_map(|anchor| {
                Some(Text3d {
                    at: anchor.at,
                    text: label.text(all, anchor.feature)?,
                    is_point: anchor.kind == ShapeKind::Points,
                })
            })
        })
        .collect();
    Ok(Made {
        shapes,
        texts,
        about: all.about_mission_heights(),
    })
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
}
