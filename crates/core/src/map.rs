use std::path::PathBuf;

use crate::basemap::Service;
use crate::crs::Crs;
use crate::features::{TableReading, VectorInfo};
use crate::live::Recipe;
use crate::placed_features::VectorStyle;
use crate::raster::RasterInfo;
use crate::relief::Shade;
use crate::style::Style;

/// Layers drawn over each other, in one coordinate system.
#[derive(Debug, Clone, Default)]
pub struct Map {
    /// The coordinate system. The first layer that has one sets it. `None` until then: every layer lies at its own
    /// coordinates. What a vector layer set, the first raster that has one replaces, unless it was set with
    /// [`Map::set_crs`] since: files of points, lines and polygons are nearly always in degrees, which is seldom what a
    /// map is wanted in.
    crs: Option<Crs>,
    /// A vector layer set it, and nothing else has since.
    is_from_vector: bool,
    /// From the top down.
    layers: Vec<Layer>,
    last_id: u64,
}

/// Names a layer for as long as its map exists. Never used again for another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(u64);

#[derive(Debug, Clone)]
pub struct Layer {
    id: LayerId,
    pub name: String,
    pub is_visible: bool,
    /// From 0, which is see-through, to 1.
    pub opacity: f32,
    pub data: LayerData,
    /// The layer whose heights light and darken its colours, and how. Only that of a raster is drawn.
    pub shade: Option<(LayerId, Shade)>,
    /// The scales it is drawn at.
    pub scales: Scales,
}

/// The scales a layer is drawn at, by how many times smaller than the earth the map is (50000 for 1:50000): from the
/// closest, the smallest such number, to the farthest. Either may be left open.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Scales {
    pub closest: Option<f64>,
    pub farthest: Option<f64>,
}

impl Scales {
    /// The most that either can be.
    pub const MOST: f64 = 1e12;

    pub fn is_open(&self) -> bool {
        self.closest.is_none() && self.farthest.is_none()
    }

    /// Whether a layer is drawn at this scale, both ends included. On a map whose scale is not known, as one without a
    /// coordinate system, it is drawn at any.
    pub fn contains(&self, scale: Option<f64>) -> bool {
        let Some(scale) = scale else {
            return true;
        };
        self.closest.is_none_or(|closest| scale >= closest)
            && self.farthest.is_none_or(|farthest| scale <= farthest)
    }

    /// What is wrong with them, if anything.
    pub fn mistake(&self) -> Option<&'static str> {
        let is_wrong = |end: Option<f64>| end.is_some_and(|end| !(end > 0.0 && end <= Self::MOST));
        if is_wrong(self.closest) || is_wrong(self.farthest) {
            return Some("has a scale that is not a number above 0 and up to a million million");
        }
        match (self.closest, self.farthest) {
            (Some(closest), Some(farthest)) if closest > farthest => {
                Some("is shown from a closest scale that is farther than its farthest")
            }
            _ => None,
        }
    }
}

/// What a layer shows.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum LayerData {
    Raster(Box<RasterLayer>),
    /// A layer of a project whose file cannot be opened. It keeps its place and style until the file is found.
    Missing(Box<MissingLayer>),
    /// Tiles of a web service, drawn in the coordinate system of the map. It does not set that system.
    Basemap(Box<BasemapLayer>),
    /// Points, lines and polygons of a file.
    Vector(Box<VectorLayer>),
}

#[derive(Debug, Clone)]
pub struct VectorLayer {
    pub info: VectorInfo,
    pub style: VectorStyle,
    /// The coordinate system its numbers are taken to be in, when the file names none. `None` for that of the map.
    pub assumed: Option<Crs>,
    /// How its file was read, when that is a table of text.
    pub table: Option<TableReading>,
}

impl VectorLayer {
    /// The coordinate system of its numbers: what the file says, or else what was assumed.
    pub fn crs(&self) -> Option<&Crs> {
        self.info.crs.as_ref().or(self.assumed.as_ref())
    }
}

#[derive(Debug, Clone)]
pub struct BasemapLayer {
    pub service: Service,
}

#[derive(Debug, Clone)]
pub struct RasterLayer {
    pub info: RasterInfo,
    pub style: Style,
    /// What it is computed from, for a live layer, which has no file of its own.
    pub live: Option<LiveOf>,
}

/// What a live layer works out, and from which layers of the map.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveOf {
    pub recipe: Recipe,
    /// Each with the name that the recipe calls it by. The first one gives the pixels.
    pub sources: Vec<(String, LayerId)>,
}

#[derive(Debug, Clone)]
pub struct MissingLayer {
    pub file: PathBuf,
    pub look: MissingLook,
    /// Why it cannot be opened.
    pub reason: String,
}

/// How a layer whose file cannot be opened would be shown, by the kind of file it is.
#[derive(Debug, Clone)]
pub enum MissingLook {
    Raster {
        style: Style,
        /// Which raster of a file that holds several.
        layer: Option<String>,
    },
    /// With the coordinate system its numbers are taken to be in, as [`VectorLayer::assumed`].
    Vector {
        style: VectorStyle,
        assumed: Option<Crs>,
        table: Option<TableReading>,
        /// Which layer of a file that holds several.
        layer: Option<String>,
    },
    /// A live layer that cannot be worked out, as when a layer that it reads cannot be shown. It has no file.
    Live { live: LiveOf, style: Style },
}

impl Layer {
    pub fn id(&self) -> LayerId {
        self.id
    }

    /// Whether it is drawn on a map at this scale: shown, not see-through, and within its scales.
    pub fn is_seen_at(&self, scale: Option<f64>) -> bool {
        self.is_visible && self.opacity > 0.0 && self.scales.contains(scale)
    }
}

impl LayerData {
    pub fn crs(&self) -> Option<&Crs> {
        match self {
            LayerData::Raster(raster) => raster.info.crs.as_ref(),
            LayerData::Vector(vector) => vector.crs(),
            LayerData::Missing(_) | LayerData::Basemap(_) => None,
        }
    }
}

impl Map {
    /// From the top down.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn layer_mut(&mut self, id: LayerId) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|layer| layer.id == id)
    }

    pub fn layer(&self, id: LayerId) -> Option<&Layer> {
        self.layers.iter().find(|layer| layer.id == id)
    }

    /// Adds a layer on top of the others.
    pub fn add(&mut self, name: impl Into<String>, data: LayerData) -> LayerId {
        let is_vector = matches!(data, LayerData::Vector(_));
        let is_replaced = self.will_follow_a_raster() && matches!(data, LayerData::Raster(_));
        if let Some(crs) = data.crs()
            && (self.crs.is_none() || is_replaced)
        {
            self.crs = Some(crs.clone());
            self.is_from_vector = is_vector;
        }
        self.last_id += 1;
        let id = LayerId(self.last_id);
        let layer = Layer {
            id,
            name: name.into(),
            is_visible: true,
            opacity: 1.0,
            data,
            shade: None,
            scales: Scales::default(),
        };
        self.layers.insert(0, layer);
        id
    }

    /// A map that is empty, or shows only basemaps, starts over: its next layer sets the coordinate system. The layers that it
    /// shaded are shaded no more.
    pub fn remove(&mut self, id: LayerId) {
        self.layers.retain(|layer| layer.id != id);
        for layer in &mut self.layers {
            if layer.shade.is_some_and(|(heights, _)| heights == id) {
                layer.shade = None;
            }
        }
        let is_bare = (self.layers.iter()).all(|layer| matches!(layer.data, LayerData::Basemap(_)));
        if is_bare {
            self.crs = None;
            self.is_from_vector = false;
        }
    }

    pub fn crs(&self) -> Option<&Crs> {
        self.crs.as_ref()
    }

    /// Gives the map a coordinate system, as when the user chooses one or a project brings its own. No raster replaces it,
    /// also when it is the one that the map has already.
    pub fn set_crs(&mut self, crs: Option<Crs>) {
        self.crs = crs;
        self.is_from_vector = false;
    }

    /// Gives a map that has no coordinate system that of a layer, as when the layer is added: for a layer whose file
    /// names one only since it was read again.
    pub fn follow(&mut self, id: LayerId) {
        let layer = self.layers.iter().find(|layer| layer.id == id);
        if let (None, Some(layer)) = (&self.crs, layer)
            && let Some(crs) = layer.data.crs()
        {
            self.crs = Some(crs.clone());
            self.is_from_vector = matches!(layer.data, LayerData::Vector(_));
        }
    }

    /// Whether the first raster with a coordinate system will replace that of the map, which a vector layer set.
    pub fn will_follow_a_raster(&self) -> bool {
        self.crs.is_some() && self.is_from_vector
    }

    /// The layers that read the file of a layer, each once: the live layers worked out from it, also through other live layers,
    /// and the layers that its heights or theirs shade.
    pub fn readers_of(&self, id: LayerId) -> Vec<LayerId> {
        let mut readers: Vec<LayerId> = Vec::new();
        let mut live = vec![id];
        let mut next = vec![id];
        while let Some(read) = next.pop() {
            for layer in &self.layers {
                let LayerData::Raster(raster) = &layer.data else {
                    continue;
                };
                let reads = |live: &LiveOf| live.sources.iter().any(|(_, source)| *source == read);
                if raster.live.as_ref().is_some_and(reads)
                    && layer.id != id
                    && !readers.contains(&layer.id)
                {
                    readers.push(layer.id);
                    next.push(layer.id);
                    live.push(layer.id);
                }
            }
        }
        for layer in &self.layers {
            let is_shaded = layer
                .shade
                .is_some_and(|(heights, _)| live.contains(&heights));
            if is_shaded && layer.id != id && !readers.contains(&layer.id) {
                readers.push(layer.id);
            }
        }
        readers
    }

    /// Live layers worked out from one layer are worked out from another from now on, which takes its place, and the layers
    /// that it shaded are shaded by the other.
    pub fn replace_source(&mut self, old: LayerId, new: LayerId) {
        for layer in &mut self.layers {
            if let Some((heights, _)) = &mut layer.shade
                && *heights == old
            {
                *heights = new;
            }
            let live = match &mut layer.data {
                LayerData::Raster(raster) => raster.live.as_mut(),
                LayerData::Missing(missing) => match &mut missing.look {
                    MissingLook::Live { live, .. } => Some(live),
                    _ => None,
                },
                _ => None,
            };
            for (_, source) in live.into_iter().flat_map(|live| &mut live.sources) {
                if *source == old {
                    *source = new;
                }
            }
        }
    }

    /// Moves a layer to a place counted from the top, as it will be when the layer is there.
    pub fn move_to(&mut self, id: LayerId, place: usize) {
        if let Some(from) = self.layers.iter().position(|layer| layer.id == id) {
            let layer = self.layers.remove(from);
            self.layers.insert(place.min(self.layers.len()), layer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Channel, Rule};

    fn data(epsg: Option<u32>) -> LayerData {
        let info = RasterInfo {
            path: "map.tif".into(),
            layer: None,
            format: "GeoTIFF",
            file_size: 0,
            width: 1,
            height: 1,
            bands: Vec::new(),
            opacity_band: None,
            has_mask: false,
            compression: None,
            crs: epsg.map(|code| Crs::from_epsg(code).unwrap()),
            placement: None,
        };
        let style = Style::grey(Channel::new(1, Rule::USUAL));
        LayerData::Raster(Box::new(RasterLayer {
            info,
            style,
            live: None,
        }))
    }

    fn live(data: LayerData, sources: &[LayerId]) -> LayerData {
        let LayerData::Raster(mut raster) = data else {
            unreachable!("made as a raster");
        };
        let sources = sources.iter().map(|id| (String::new(), *id)).collect();
        let formula = crate::Formula::parse("A").unwrap();
        raster.live = Some(LiveOf {
            recipe: Recipe::Formula(formula),
            sources,
        });
        LayerData::Raster(raster)
    }

    fn names(map: &Map) -> String {
        map.layers().iter().map(|layer| &layer.name[..]).collect()
    }

    #[test]
    fn scales_take_in_both_their_ends_and_a_map_of_no_known_scale() {
        let scales = Scales {
            closest: Some(1000.0),
            farthest: Some(5000.0),
        };
        let drawn = [None, Some(999.0), Some(1000.0), Some(5000.0), Some(5001.0)]
            .map(|scale| scales.contains(scale));
        assert_eq!(drawn, [true, false, true, true, false]);
        let up_to = Scales {
            closest: None,
            ..scales
        };
        assert!(up_to.contains(Some(1.0)) && !up_to.is_open());
        assert!(Scales::default().contains(Some(Scales::MOST)) && Scales::default().is_open());
    }

    #[test]
    fn the_first_layer_with_a_coordinate_system_sets_that_of_the_map() {
        let mut map = Map::default();
        let scan = map.add("scan", data(None));
        assert_eq!(map.crs(), None);
        let photo = map.add("photo", data(Some(32631)));
        map.add("heights", data(Some(4326)));
        assert_eq!(map.crs().unwrap().epsg, Some(32631));
        for id in [scan, photo, map.layers()[0].id()] {
            map.remove(id);
        }
        assert!(map.layers().is_empty() && map.crs().is_none());
    }

    #[test]
    fn a_basemap_never_sets_the_coordinate_system_of_the_map() {
        let mut map = Map::default();
        let osm = Service::find("openstreetmap").unwrap();
        let basemap = || {
            LayerData::Basemap(Box::new(BasemapLayer {
                service: osm.clone(),
            }))
        };
        map.add("streets", basemap());
        assert_eq!(map.crs(), None);
        let photo = map.add("photo", data(Some(32631)));
        map.add("streets again", basemap());
        assert_eq!(map.crs().unwrap().epsg, Some(32631));
        map.remove(photo);
        assert_eq!(map.crs(), None, "only basemaps are left");
        assert_eq!(names(&map), "streets againstreets");
    }

    fn vector(epsg: Option<u32>) -> LayerData {
        let features = crate::features::Features::from_shapes(
            epsg.map(|code| Crs::from_epsg(code).unwrap()),
            &[],
        );
        LayerData::Vector(Box::new(VectorLayer {
            info: features.info().clone(),
            style: VectorStyle::nth(0),
            assumed: None,
            table: None,
        }))
    }

    #[test]
    fn a_layer_whose_file_got_a_coordinate_system_gives_it_to_a_map_without_one() {
        let epsg = |map: &Map| map.crs().and_then(|crs| crs.epsg);
        let mut map = Map::default();
        let roads = map.add("roads", vector(None));
        let scan = map.add("scan", data(None));
        map.follow(roads);
        assert_eq!(epsg(&map), None, "it still names none");
        // Read again, the file names one.
        map.layer_mut(roads).unwrap().data = vector(Some(4326));
        map.follow(scan);
        assert_eq!(epsg(&map), None, "the other layer has none");
        map.follow(roads);
        assert_eq!(epsg(&map), Some(4326));
        // As when it was added so: a raster replaces what a vector layer set.
        assert!(map.will_follow_a_raster());
        map.layer_mut(scan).unwrap().data = data(Some(32631));
        map.follow(scan);
        assert_eq!(epsg(&map), Some(4326), "the map has one already");
    }

    #[test]
    fn what_a_vector_layer_set_the_first_raster_replaces_unless_it_is_kept() {
        let epsg = |map: &Map| map.crs().and_then(|crs| crs.epsg);
        let mut map = Map::default();
        map.add("roads", vector(Some(4326)));
        assert_eq!(epsg(&map), Some(4326));
        map.add("more roads", vector(Some(3857)));
        map.add("scan", data(None));
        assert_eq!(
            epsg(&map),
            Some(4326),
            "neither has anything to replace it with"
        );
        assert!(map.will_follow_a_raster());
        map.add("photo", data(Some(32631)));
        assert_eq!(epsg(&map), Some(32631));
        map.add("heights", data(Some(32632)));
        assert_eq!(epsg(&map), Some(32631), "a raster set it");

        let mut map = Map::default();
        map.add("roads", vector(Some(4326)));
        // The very one it has, which the user confirms so.
        map.set_crs(map.crs().cloned());
        assert!(!map.will_follow_a_raster());
        map.add("photo", data(Some(32631)));
        assert_eq!(epsg(&map), Some(4326), "the user chose it");

        // A basemap or a missing layer has nothing to replace it with, and what is left when all but basemaps are gone
        // starts over.
        let mut map = Map::default();
        let roads = map.add("roads", vector(Some(4326)));
        map.remove(roads);
        assert!(!map.will_follow_a_raster() && map.crs().is_none());

        // One that names no system leaves the map as it is, and lies at its own numbers.
        let mut map = Map::default();
        map.add("points", vector(None));
        assert_eq!(epsg(&map), None);
        map.add("photo", data(Some(32631)));
        map.add("roads", vector(Some(4326)));
        assert_eq!(epsg(&map), Some(32631));
    }

    #[test]
    fn the_readers_of_a_layer_are_the_live_layers_that_read_it_also_through_others() {
        let mut map = Map::default();
        let ground = map.add("ground", data(None));
        let surface = map.add("surface", data(None));
        let slope = map.add("slope", live(data(None), &[ground]));
        let change = map.add("change", live(data(None), &[surface, ground]));
        let steep = map.add("steep", live(data(None), &[slope, change]));
        let mut readers = map.readers_of(ground);
        readers.sort();
        assert_eq!(readers, [slope, change, steep]);
        assert_eq!(map.readers_of(surface), [change, steep]);
        assert_eq!(map.readers_of(steep), []);
        // Shaded by the heights of a layer or of a live layer that reads it, but not through what it shades.
        let photo = map.add("photo", data(None));
        let shade = Some((slope, crate::Shade::new(1, crate::Light::USUAL)));
        map.layer_mut(photo).unwrap().shade = shade;
        let above = map.add("above", live(data(None), &[photo]));
        let mut readers = map.readers_of(ground);
        readers.sort();
        assert_eq!(readers, [slope, change, steep, photo]);
        assert_eq!(map.readers_of(photo), [above]);
        assert_eq!(map.readers_of(surface), [change, steep]);
        // Removed, it shades nothing, and a layer that takes its place does.
        map.replace_source(slope, ground);
        assert_eq!(map.layer(photo).unwrap().shade.unwrap().0, ground);
        map.remove(ground);
        assert!(map.layer(photo).unwrap().shade.is_none());
    }

    #[test]
    fn layers_can_be_moved_to_any_place() {
        let mut map = Map::default();
        let c = map.add("c", data(None));
        map.add("b", data(None));
        let a = map.add("a", data(None));
        assert_eq!(names(&map), "abc");
        map.move_to(a, 1);
        assert_eq!(names(&map), "bac");
        map.move_to(a, 99);
        assert_eq!(names(&map), "bca");
        map.move_to(c, 0);
        assert_eq!(names(&map), "cba");
    }
}
