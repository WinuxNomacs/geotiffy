//! The ground of the map: the raster whose heights the 3D view and the tools use, whatever lies on top of it.

use geotiffy_core::{LayerId, LiveOf, RasterInfo, metres_in};

use super::{ANALYSE, App, MapView};

use super::sources::{Candidate, candidates};

/// With so many bands beside opacity, a raster is a photo or a multispectral image.
pub const BANDS_OF_PICTURE: usize = 3;

/// What surfaces and terrain models are called, as a part of the name of a layer.
const NAMES: [&str; 8] = [
    "dsm",
    "dtm",
    "dem",
    "surface",
    "terrain",
    "elevation",
    "height",
    "heights",
];

/// How much a raster looks like heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Likeness {
    /// A photo, a multispectral image or classes with colours of their own.
    Picture,
    /// One band, but of bytes, in a unit that is no length, or worked out from another layer, as shades and slopes are.
    Unlikely,
    /// The more so the higher the number: a length as the unit and a name that says it each count one.
    Heights(u8),
}

impl Likeness {
    pub fn of(name: &str, info: &RasterInfo, live: Option<&LiveOf>) -> Self {
        let is_alpha = |role: &Option<String>| role.as_deref() == Some("Alpha");
        let mut bands = info.bands.iter().filter(|band| !is_alpha(&band.role));
        let Some(first) = bands.next() else {
            return Likeness::Picture;
        };
        if bands.count() + 1 >= BANDS_OF_PICTURE || first.palette.is_some() {
            return Likeness::Picture;
        }
        let unit = first.unit.as_deref().filter(|unit| !unit.is_empty());
        let is_length = unit.is_some_and(|unit| metres_in(unit).is_some());
        let is_byte = matches!(first.data_type.as_str(), "Byte" | "Int8");
        if live.is_some() || is_byte || first.is_complex() || (unit.is_some() && !is_length) {
            return Likeness::Unlikely;
        }
        let name = name.to_lowercase();
        let mut words = name.split(|letter: char| !letter.is_alphanumeric());
        let is_named = words.any(|word| NAMES.contains(&word));
        Likeness::Heights(u8::from(is_length) + u8::from(is_named))
    }

    pub fn is_heights(self) -> bool {
        matches!(self, Likeness::Heights(_))
    }
}

/// The one that looks most like heights: of several, one that is shown, and then the uppermost. Never a picture.
pub fn likeliest<'a, 'b>(
    rasters: impl Iterator<Item = &'a Candidate<'b>>,
) -> Option<&'a Candidate<'b>>
where
    'b: 'a,
{
    let mut best: Option<&Candidate> = None;
    for raster in rasters.filter(|it| it.is_placed && it.likeness > Likeness::Picture) {
        let rank = |it: &Candidate| (it.likeness, it.is_visible);
        if best.is_none_or(|best| rank(raster) > rank(best)) {
            best = Some(raster);
        }
    }
    best
}

#[derive(Default)]
pub struct Ground {
    layer: Option<LayerId>,
    /// What the user says it is, as long as that layer is on the map.
    said: Option<LayerId>,
    /// Whether the 3D view or a tool has used it. It then stays when others come that look as much like heights, such as results.
    is_used: bool,
}

impl Ground {
    pub fn layer(&self) -> Option<LayerId> {
        self.layer
    }

    /// `None` when Geotiffy finds it.
    pub fn said(&self) -> Option<LayerId> {
        self.said
    }

    pub fn say(&mut self, layer: Option<LayerId>) {
        self.said = layer;
    }

    /// The 3D view of a project was over this layer.
    pub fn keep(&mut self, layer: LayerId) {
        self.layer = Some(layer);
        self.is_used = true;
    }

    /// Finds it among the rasters of the map, which are from the top down. Once it was used, another layer takes its place only
    /// when it does not look like heights and the other one does.
    pub fn follow(&mut self, rasters: &[Candidate], is_used: bool) {
        let find = |layer: Option<LayerId>| rasters.iter().find(|it| Some(it.layer()) == layer);
        if find(self.said).is_none() {
            self.said = None;
        }
        let placed = |layer| find(layer).filter(|it| it.is_placed);
        let likeliest = likeliest(rasters.iter());
        let better = likeliest.is_some_and(|it| it.likeness.is_heights());
        let kept =
            placed(self.layer).filter(|now| self.is_used && (now.likeness.is_heights() || !better));
        let ground = placed(self.said).or(kept).or(likeliest);
        self.is_used = is_used || kept.is_some();
        self.layer = ground.map(Candidate::layer);
    }
}

impl App {
    /// Finds the ground of the map, and takes the 3D views that are over it along to another one.
    pub(super) fn follow_ground(&mut self) {
        let before = self.ground.layer();
        let other = self.second.as_ref().map(|second| &second.other);
        let is_in_3d = self.here.scene.is_some() || other.is_some_and(|it| it.scene.is_some());
        let is_used = is_in_3d || (self.panels_open[ANALYSE] && self.analysing.uses_heights());
        let rasters = candidates(&self.map, &self.shown, before);
        self.ground.follow(&rasters, is_used);
        let (Some(before), Some(now)) = (before, self.ground.layer()) else {
            return;
        };
        if before == now {
            return;
        }
        let over_it = |view: &MapView| {
            let scene = view
                .scene
                .as_ref()
                .filter(|scene| scene.layer() == before)?;
            self.new_scene(now, Some(scene), view.number)
        };
        let here = over_it(&self.here);
        let other = other.and_then(over_it);
        if here.is_some() {
            self.here.scene = here;
        }
        if let (Some(second), true) = (&mut self.second, other.is_some()) {
            second.other.scene = other;
        }
    }
}
