use std::path::PathBuf;

use crate::basemap::Service;
use crate::crs::Crs;
use crate::features::{TableReading, VectorInfo};
use crate::heights::HeightsFrom;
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
    /// From the top down, in the order of the rows.
    layers: Vec<Layer>,
    /// The rows of the list of layers from the top down: each group's row comes right before its own rows, one deeper.
    rows: Vec<RowAt>,
    groups: Vec<Group>,
    /// Map themes, in the order they were made.
    pub(crate) themes: Vec<crate::theme::Theme>,
    last_id: u64,
}

/// Names a group for as long as its map exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupId(u64);

/// Layers and other groups, shown or hidden together, as in QGIS.
#[derive(Debug, Clone)]
pub struct Group {
    id: GroupId,
    pub name: String,
    /// Whether its rows are listed under it.
    pub is_open: bool,
    is_visible: bool,
}

impl Group {
    pub fn id(&self) -> GroupId {
        self.id
    }

    /// Whether it is shown, which its layers need to be drawn: [`Map::show_group`] changes it.
    pub fn is_visible(&self) -> bool {
        self.is_visible
    }
}

/// What a row of the list of layers holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Listed {
    Layer(LayerId),
    Group(GroupId),
}

impl Listed {
    pub fn group(self) -> Option<GroupId> {
        match self {
            Listed::Group(group) => Some(group),
            Listed::Layer(_) => None,
        }
    }
}

/// A row, and how many groups it is inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowAt {
    pub row: Listed,
    pub depth: usize,
}

/// Where a row is moved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTo {
    /// Right above another row, in its group.
    Above(Listed),
    /// Right below another row and all that is inside it, in its group.
    Below(Listed),
    /// At the top of a group.
    Into(GroupId),
    /// At the bottom, in no group.
    Bottom,
}

/// Names a layer for as long as its map exists. Never used again for another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(u64);

impl LayerId {
    /// Names the layer at a place of a project, for what draws a project without a map. Counted down from the largest
    /// number, so never the same as a layer of a map, which are counted up from 0.
    pub fn of_place(place: usize) -> LayerId {
        LayerId(u64::MAX - place as u64)
    }
}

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
    /// What the heights of a raster count from, as the user said for a file that does not say it.
    pub heights_from: Option<HeightsFrom>,
    /// Whether a group that it is inside is hidden.
    in_hidden_group: bool,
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
        /// Of a folder of tiles: those that make the raster.
        tiles: Option<Vec<PathBuf>>,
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

    /// Whether it is drawn on a map at this scale: shown, in no hidden group, not see-through, and within its scales.
    pub fn is_seen_at(&self, scale: Option<f64>) -> bool {
        self.is_visible
            && !self.in_hidden_group
            && self.opacity > 0.0
            && self.scales.contains(scale)
    }

    /// Whether a group that it is inside is hidden.
    pub fn is_in_hidden_group(&self) -> bool {
        self.in_hidden_group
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
            heights_from: None,
            in_hidden_group: false,
        };
        self.layers.insert(0, layer);
        let row = Listed::Layer(id);
        self.rows.insert(0, RowAt { row, depth: 0 });
        id
    }

    /// A map that is empty, or shows only basemaps, starts over: its next layer sets the coordinate system. The layers that it
    /// shaded are shaded no more.
    pub fn remove(&mut self, id: LayerId) {
        self.layers.retain(|layer| layer.id != id);
        self.rows.retain(|at| at.row != Listed::Layer(id));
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
    /// that it shaded are shaded by the other. Map themes show the other as they showed the one.
    pub fn replace_source(&mut self, old: LayerId, new: LayerId) {
        for theme in &mut self.themes {
            for kept in &mut theme.layers {
                if kept.layer == old {
                    kept.layer = new;
                }
            }
        }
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

    /// Moves a layer to a place among the layers counted from the top, as it will be when the layer is there: above the layer
    /// that is there now, in its group, or else at the bottom.
    pub fn move_to(&mut self, id: LayerId, place: usize) {
        let others = (self.layers.iter()).filter(|layer| layer.id != id);
        let to = match others.map(|layer| layer.id).nth(place) {
            Some(below) => MoveTo::Above(Listed::Layer(below)),
            None => MoveTo::Bottom,
        };
        self.move_row(Listed::Layer(id), to);
    }

    /// The rows of the list of layers, from the top down.
    pub fn rows(&self) -> &[RowAt] {
        &self.rows
    }

    /// In the order of their rows.
    pub fn groups(&self) -> impl Iterator<Item = &Group> {
        (self.rows.iter()).filter_map(|at| match at.row {
            Listed::Group(id) => self.group(id),
            Listed::Layer(_) => None,
        })
    }

    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    pub fn group_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.groups.iter_mut().find(|group| group.id == id)
    }

    /// Adds an empty group on top.
    pub fn add_group(&mut self, name: impl Into<String>) -> GroupId {
        self.last_id += 1;
        let id = GroupId(self.last_id);
        let name = name.into();
        self.groups.push(Group {
            id,
            name,
            is_open: true,
            is_visible: true,
        });
        let row = Listed::Group(id);
        self.rows.insert(0, RowAt { row, depth: 0 });
        id
    }

    /// Shows or hides a group, and with it what is inside.
    pub fn show_group(&mut self, id: GroupId, is_visible: bool) {
        if let Some(group) = self.group_mut(id) {
            group.is_visible = is_visible;
        }
        self.follow_rows();
    }

    /// The group that a row is inside, if any.
    pub fn group_of(&self, row: Listed) -> Option<GroupId> {
        let place = self.place_of(row)?;
        let depth = self.rows[place].depth;
        (self.rows[..place].iter().rev()).find_map(|at| match at.row {
            Listed::Group(group) if at.depth + 1 == depth => Some(group),
            _ => None,
        })
    }

    /// The layers inside a group, also inside the groups in it, from the top down.
    pub fn layers_in(&self, id: GroupId) -> Vec<LayerId> {
        let Some(place) = self.place_of(Listed::Group(id)) else {
            return Vec::new();
        };
        (self.rows[self.block(place)].iter())
            .filter_map(|at| match at.row {
                Listed::Layer(layer) => Some(layer),
                Listed::Group(_) => None,
            })
            .collect()
    }

    /// Takes a group away with all that is inside it, the layers too.
    pub fn remove_group(&mut self, id: GroupId) {
        for layer in self.layers_in(id) {
            self.remove(layer);
        }
        let Some(place) = self.place_of(Listed::Group(id)) else {
            return;
        };
        let gone: Vec<Listed> = self
            .rows
            .drain(self.block(place))
            .map(|at| at.row)
            .collect();
        self.groups
            .retain(|group| !gone.contains(&Listed::Group(group.id)));
        self.follow_rows();
    }

    /// Takes a group away and leaves what was inside it in its place.
    pub fn ungroup(&mut self, id: GroupId) {
        let Some(place) = self.place_of(Listed::Group(id)) else {
            return;
        };
        let block = self.block(place);
        for at in &mut self.rows[block.start + 1..block.end] {
            at.depth -= 1;
        }
        self.rows.remove(place);
        self.groups.retain(|group| group.id != id);
        self.follow_rows();
    }

    /// Moves a row, with all that is inside it. A group never goes inside itself: then nothing moves, and the answer is
    /// `false`.
    pub fn move_row(&mut self, row: Listed, to: MoveTo) -> bool {
        let Some(place) = self.place_of(row) else {
            return false;
        };
        let block = self.block(place);
        let target = match to {
            MoveTo::Above(target) | MoveTo::Below(target) => Some(target),
            MoveTo::Into(group) => Some(Listed::Group(group)),
            MoveTo::Bottom => None,
        };
        let target_place = target.map(|target| self.place_of(target));
        if target_place.is_some_and(|at| at.is_none_or(|at| block.contains(&at))) {
            return false;
        }
        // No deeper than a project can hold them.
        let depth_there = match (to, target_place.flatten()) {
            (MoveTo::Into(_), Some(at)) => self.rows[at].depth + 1,
            (_, Some(at)) => self.rows[at].depth,
            (_, None) => 0,
        };
        let deepest = (self.rows[block.clone()].iter())
            .map(|at| at.depth - self.rows[place].depth + usize::from(at.row.group().is_some()))
            .max()
            .unwrap_or(0);
        if depth_there + deepest > crate::project::DEEPEST_GROUPS {
            return false;
        }
        let mut moved: Vec<RowAt> = self.rows.drain(block.clone()).collect();
        let (at, depth) = match to {
            MoveTo::Bottom => (self.rows.len(), 0),
            MoveTo::Above(target) => {
                let at = self.place_of(target).unwrap_or(0);
                (at, self.rows[at].depth)
            }
            MoveTo::Below(target) => {
                let at = self.place_of(target).unwrap_or(0);
                (self.block(at).end, self.rows[at].depth)
            }
            MoveTo::Into(group) => {
                let at = self.place_of(Listed::Group(group)).unwrap_or(0);
                (at + 1, self.rows[at].depth + 1)
            }
        };
        let by = depth as isize - moved[0].depth as isize;
        for one in &mut moved {
            one.depth = one.depth.saturating_add_signed(by);
        }
        self.rows.splice(at..at, moved);
        self.follow_rows();
        true
    }

    /// Moves a row one step up: into the bottom of a group above it, or out of the top of its own.
    pub fn move_up(&mut self, row: Listed) -> bool {
        self.step_to(row, true)
            .is_some_and(|to| self.move_row(row, to))
    }

    /// Moves a row one step down: into the top of a group below it, or out of the bottom of its own.
    pub fn move_down(&mut self, row: Listed) -> bool {
        self.step_to(row, false)
            .is_some_and(|to| self.move_row(row, to))
    }

    /// Where a row goes one step up or down, or `None` at the top or the bottom of the list.
    pub fn step_to(&self, row: Listed, is_up: bool) -> Option<MoveTo> {
        let place = self.place_of(row)?;
        let depth = self.rows[place].depth;
        if is_up {
            let above = self.rows[place.checked_sub(1)?];
            return Some(match (above.depth.cmp(&depth), above.row) {
                (std::cmp::Ordering::Greater, _) => MoveTo::Below(above.row),
                (std::cmp::Ordering::Equal, Listed::Group(group)) => MoveTo::Into(group),
                _ => MoveTo::Above(above.row),
            });
        }
        match self.rows.get(self.block(place).end).copied() {
            Some(below) if below.depth == depth => Some(match below.row {
                Listed::Group(group) => MoveTo::Into(group),
                Listed::Layer(_) => MoveTo::Below(below.row),
            }),
            _ => Some(MoveTo::Below(Listed::Group(self.group_of(row)?))),
        }
    }

    /// A name for a new group that no other group has: "Group", "Group 2"...
    pub fn new_group_name(&self) -> String {
        let is_taken = |name: &str| self.groups.iter().any(|group| group.name == name);
        (1..)
            .map(|number| match number {
                1 => "Group".to_owned(),
                _ => format!("Group {number}"),
            })
            .find(|name| !is_taken(name))
            .unwrap_or_default()
    }

    /// Arranges the list of layers anew, as a project has it: each layer and each group once, any depth only inside a group
    /// above. Rows that break this change nothing, and the answer is `false`.
    pub fn set_rows(&mut self, rows: Vec<RowAt>) -> bool {
        let mut seen = std::collections::HashSet::new();
        let mut deepest = 0;
        for at in &rows {
            let is_known = match at.row {
                Listed::Layer(id) => self.layer(id).is_some(),
                Listed::Group(id) => self.group(id).is_some(),
            };
            if !is_known || !seen.insert(at.row) || at.depth > deepest {
                return false;
            }
            deepest = at.depth + usize::from(matches!(at.row, Listed::Group(_)));
        }
        if seen.len() != self.layers.len() + self.groups.len() {
            return false;
        }
        self.rows = rows;
        self.follow_rows();
        true
    }

    fn place_of(&self, row: Listed) -> Option<usize> {
        self.rows.iter().position(|at| at.row == row)
    }

    /// The rows from one to the last that is inside it.
    fn block(&self, place: usize) -> std::ops::Range<usize> {
        let depth = self.rows[place].depth;
        let end = (self.rows[place + 1..].iter())
            .position(|at| at.depth <= depth)
            .map_or(self.rows.len(), |after| place + 1 + after);
        place..end
    }

    /// Puts the layers in the order of their rows, and tells each whether a group that it is inside is hidden.
    fn follow_rows(&mut self) {
        let mut hidden_above: Vec<bool> = Vec::new();
        let mut order = Vec::new();
        for at in &self.rows {
            hidden_above.truncate(at.depth);
            let is_hidden = hidden_above.last().copied().unwrap_or(false);
            match at.row {
                Listed::Group(id) => {
                    let group = self.groups.iter().find(|group| group.id == id);
                    hidden_above.push(is_hidden || group.is_some_and(|group| !group.is_visible));
                }
                Listed::Layer(id) => order.push((id, is_hidden)),
            }
        }
        let mut layers = std::mem::take(&mut self.layers);
        for (id, is_hidden) in order {
            if let Some(place) = layers.iter().position(|layer| layer.id == id) {
                let mut layer = layers.remove(place);
                layer.in_hidden_group = is_hidden;
                self.layers.push(layer);
            }
        }
        self.layers.append(&mut layers);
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

    /// The rows as text: a group's name in brackets, one dot more for each group a row is in.
    fn rows(map: &Map) -> String {
        let row = |at: &RowAt| {
            let name = match at.row {
                Listed::Layer(id) => map.layer(id).unwrap().name.clone(),
                Listed::Group(id) => format!("[{}]", map.group(id).unwrap().name),
            };
            format!("{}{name}", ".".repeat(at.depth))
        };
        map.rows().iter().map(row).collect::<Vec<_>>().join(" ")
    }

    fn drawn(map: &Map) -> String {
        (map.layers().iter())
            .filter(|layer| layer.is_seen_at(None))
            .map(|layer| &layer.name[..])
            .collect()
    }

    #[test]
    fn a_layer_in_a_hidden_group_at_any_depth_is_not_drawn_and_layers_follow_their_rows() {
        let mut map = Map::default();
        let c = map.add("c", data(None));
        let b = map.add("b", data(None));
        let a = map.add("a", data(None));
        let outer = map.add_group("outer");
        let inner = map.add_group("inner");
        assert!(map.move_row(Listed::Group(inner), MoveTo::Into(outer)));
        assert!(map.move_row(Listed::Layer(c), MoveTo::Into(inner)));
        assert!(map.move_row(Listed::Layer(a), MoveTo::Below(Listed::Group(inner))));
        assert_eq!(rows(&map), "[outer] .[inner] ..c .a b");
        assert_eq!(names(&map), "cab");
        assert_eq!(map.group_of(Listed::Layer(c)), Some(inner));
        assert_eq!(map.group_of(Listed::Layer(a)), Some(outer));
        assert_eq!(map.group_of(Listed::Layer(b)), None);
        assert_eq!(map.layers_in(outer), [c, a]);

        map.show_group(inner, false);
        assert_eq!(drawn(&map), "ab");
        assert!(map.layer(c).unwrap().is_in_hidden_group() && map.layer(c).unwrap().is_visible);
        map.show_group(outer, false);
        assert_eq!(drawn(&map), "b");
        map.show_group(inner, true);
        assert_eq!(drawn(&map), "b");
        // Out of a hidden group, a layer is drawn again.
        map.move_row(Listed::Layer(c), MoveTo::Bottom);
        assert_eq!(
            (rows(&map), drawn(&map)),
            ("[outer] .[inner] .a b c".into(), "bc".into())
        );
        map.show_group(outer, true);
        assert_eq!(drawn(&map), "abc");
        // Added on top, in no group.
        map.add("d", data(None));
        assert_eq!(rows(&map), "d [outer] .[inner] .a b c");
    }

    #[test]
    fn a_group_moves_with_all_inside_it_and_never_into_itself() {
        let mut map = Map::default();
        let c = map.add("c", data(None));
        let b = map.add("b", data(None));
        let a = map.add("a", data(None));
        let outer = map.add_group("outer");
        let inner = map.add_group("inner");
        map.move_row(Listed::Group(inner), MoveTo::Into(outer));
        map.move_row(Listed::Layer(a), MoveTo::Into(inner));
        map.move_row(Listed::Layer(b), MoveTo::Above(Listed::Layer(a)));
        assert_eq!(rows(&map), "[outer] .[inner] ..b ..a c");

        for into_itself in [
            MoveTo::Into(outer),
            MoveTo::Into(inner),
            MoveTo::Above(Listed::Layer(a)),
            MoveTo::Below(Listed::Group(outer)),
        ] {
            assert!(
                !map.move_row(Listed::Group(outer), into_itself),
                "{into_itself:?}"
            );
        }
        assert_eq!(rows(&map), "[outer] .[inner] ..b ..a c");
        assert!(map.move_row(Listed::Group(outer), MoveTo::Below(Listed::Layer(c))));
        assert_eq!(rows(&map), "c [outer] .[inner] ..b ..a");
        assert_eq!(names(&map), "cba");
        assert!(map.move_row(Listed::Group(inner), MoveTo::Above(Listed::Layer(c))));
        assert_eq!(rows(&map), "[inner] .b .a c [outer]");
        // Below a group, past all that is inside it.
        assert!(map.move_row(Listed::Layer(c), MoveTo::Below(Listed::Group(inner))));
        assert_eq!(rows(&map), "[inner] .b .a c [outer]");
        assert!(map.move_row(Listed::Layer(c), MoveTo::Above(Listed::Group(inner))));
        // A move among the layers alone, as before groups, keeps to the group of the layer it lands above.
        map.move_to(c, 1);
        assert_eq!(rows(&map), "[inner] .b .c .a [outer]");
        map.move_to(c, 9);
        assert_eq!(rows(&map), "[inner] .b .a [outer] c");
    }

    #[test]
    fn a_group_removed_takes_its_layers_and_one_undone_leaves_them_in_its_place() {
        let mut map = Map::default();
        let c = map.add("c", data(Some(32631)));
        let b = map.add("b", data(None));
        let a = map.add("a", data(None));
        let outer = map.add_group("outer");
        let inner = map.add_group("inner");
        map.move_row(Listed::Group(inner), MoveTo::Into(outer));
        map.move_row(Listed::Layer(a), MoveTo::Into(inner));
        map.move_row(Listed::Layer(b), MoveTo::Below(Listed::Group(inner)));
        assert_eq!(rows(&map), "[outer] .[inner] ..a .b c");
        map.show_group(outer, false);
        map.ungroup(outer);
        assert_eq!(
            (rows(&map), drawn(&map)),
            ("[inner] .a b c".into(), "abc".into())
        );
        map.remove_group(inner);
        assert_eq!(rows(&map), "b c");
        assert!(map.layer(a).is_none() && map.group(inner).is_none() && map.group(outer).is_none());
        // An empty group stays until it is removed.
        let empty = map.add_group("empty");
        map.remove(b);
        map.remove(c);
        assert_eq!((rows(&map), map.crs()), ("[empty]".into(), None));
        map.remove_group(empty);
        assert!(map.rows().is_empty());
    }

    #[test]
    fn a_row_moved_up_or_down_steps_into_the_next_group_and_out_of_its_own() {
        let mut map = Map::default();
        let c = map.add("c", data(None));
        let b = map.add("b", data(None));
        let a = map.add("a", data(None));
        let group = map.add_group(map.new_group_name());
        map.move_row(Listed::Layer(a), MoveTo::Into(group));
        assert_eq!(rows(&map), "[Group] .a b c");
        let b = Listed::Layer(b);
        let mut steps = Vec::new();
        for up in [true, true, true, false, false, false, false] {
            let moved = match up {
                true => map.move_up(b),
                false => map.move_down(b),
            };
            steps.push(format!("{moved} {}", rows(&map)));
        }
        assert_eq!(
            steps,
            [
                "true [Group] .a .b c",
                "true [Group] .b .a c",
                "true b [Group] .a c",
                "true [Group] .b .a c",
                "true [Group] .a .b c",
                "true [Group] .a b c",
                "true [Group] .a c b",
            ]
        );
        assert!(!map.move_down(b) && !map.move_up(Listed::Group(group)));
        // An empty group is stepped into, and a group moves whole.
        let other = map.add_group(map.new_group_name());
        assert_eq!(map.group(other).unwrap().name, "Group 2");
        map.move_row(Listed::Group(other), MoveTo::Bottom);
        assert!(map.move_down(Listed::Layer(c)));
        assert_eq!(rows(&map), "[Group] .a b c [Group 2]");
        assert!(map.move_down(Listed::Layer(c)));
        assert_eq!(rows(&map), "[Group] .a b [Group 2] .c");
        assert!(map.move_down(Listed::Group(map.rows()[0].row.group().unwrap())));
        assert_eq!(rows(&map), "b [Group] .a [Group 2] .c");
    }

    #[test]
    fn groups_go_no_deeper_into_each_other_than_a_project_can_hold_them() {
        let mut map = Map::default();
        let layer = map.add("a", data(None));
        let most = crate::project::DEEPEST_GROUPS;
        let first = map.add_group("1");
        let mut inner = first;
        for number in 2..=most {
            let group = map.add_group(number.to_string());
            assert!(map.move_row(Listed::Group(group), MoveTo::Into(inner)));
            inner = group;
        }
        let one_more = map.add_group("one more");
        let before = map.rows().to_vec();
        assert!(!map.move_row(Listed::Group(one_more), MoveTo::Into(inner)));
        // Nor the whole of them into another.
        assert!(!map.move_row(Listed::Group(first), MoveTo::Into(one_more)));
        assert_eq!(map.rows(), before);
        // Beside the deepest there is room, and a layer goes into it.
        assert!(map.move_row(Listed::Group(one_more), MoveTo::Below(Listed::Group(inner))));
        assert!(map.move_row(Listed::Layer(layer), MoveTo::Into(inner)));
        assert_eq!(map.rows().iter().map(|at| at.depth).max(), Some(most));
    }

    #[test]
    fn rows_set_anew_hold_each_layer_and_group_once_and_go_deeper_only_in_a_group() {
        let mut map = Map::default();
        let b = map.add("b", data(None));
        let a = map.add("a", data(None));
        let group = map.add_group("g");
        map.show_group(group, false);
        let at = |row, depth| RowAt { row, depth };
        let (a, b, g) = (Listed::Layer(a), Listed::Layer(b), Listed::Group(group));
        for wrong in [
            vec![at(a, 0), at(g, 0)],
            vec![at(a, 0), at(g, 0), at(b, 0), at(a, 0)],
            vec![at(a, 0), at(b, 1), at(g, 0)],
            vec![at(g, 1), at(a, 0), at(b, 0)],
        ] {
            assert!(!map.set_rows(wrong.clone()), "{wrong:?}");
            assert_eq!(rows(&map), "[g] a b");
        }
        assert!(map.set_rows(vec![at(b, 0), at(g, 0), at(a, 1)]));
        assert_eq!(
            (rows(&map), names(&map), drawn(&map)),
            ("b [g] .a".into(), "ba".into(), "b".into())
        );
    }
}
