//! The polygons that "Export", "Edit", "Zones" and "Volume" take: those of a file, or those of a layer of the map.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Ui};
use geotiffy_core::{Crs, Cut, Features, LayerData, LayerId, Map, Outlines, VectorInfo};

use super::layers::{Action, PolygonsFor, note, warning};
use super::styling::choice;
use super::vectors::VectorShown;

/// A layer of the map with polygons, or with points for the tool "Check against points".
#[derive(Clone)]
pub struct PolygonLayer {
    pub layer: LayerId,
    pub name: String,
    pub features: Arc<Features>,
    /// The coordinate system of its numbers: what its file says, what was assumed for it, or else that of the map.
    pub crs: Option<Crs>,
}

/// A layer with the features it has now, and their coordinate system: when either changes, its polygons are read again.
pub type LayerKey = (LayerId, usize, Option<Crs>);

impl PolygonLayer {
    pub fn key(&self) -> LayerKey {
        let features = Arc::as_ptr(&self.features) as usize;
        (self.layer, features, self.crs.clone())
    }
}

/// The layers of the map with polygons, from the top down, hidden or not.
pub fn polygon_layers(map: &Map, vectors: &HashMap<LayerId, VectorShown>) -> Vec<PolygonLayer> {
    layers_with(map, vectors, |info| info.polygons > 0)
}

/// Those with points.
pub fn point_layers(map: &Map, vectors: &HashMap<LayerId, VectorShown>) -> Vec<PolygonLayer> {
    layers_with(map, vectors, |info| info.points > 0)
}

/// Those with lines.
pub fn line_layers(map: &Map, vectors: &HashMap<LayerId, VectorShown>) -> Vec<PolygonLayer> {
    layers_with(map, vectors, |info| info.lines > 0)
}

fn layers_with(
    map: &Map,
    vectors: &HashMap<LayerId, VectorShown>,
    holds: impl Fn(&VectorInfo) -> bool,
) -> Vec<PolygonLayer> {
    let layers = map.layers().iter().filter_map(|layer| {
        let LayerData::Vector(vector) = &layer.data else {
            return None;
        };
        let shown = vectors.get(&layer.id())?;
        holds(shown.features.info()).then(|| PolygonLayer {
            layer: layer.id(),
            name: layer.name.clone(),
            features: shown.features.clone(),
            crs: vector.crs().or(map.crs()).cloned(),
        })
    });
    layers.collect()
}

/// Where polygons come from.
#[derive(Clone)]
pub enum Origin {
    /// A file, and its layer when it holds several.
    File {
        file: PathBuf,
        layer: Option<String>,
    },
    /// A layer of the map, with the features it had when they were read.
    Layer(PolygonLayer),
}

/// Polygons that the user has chosen.
#[derive(Clone)]
pub struct Polygons {
    pub origin: Origin,
    cut: Arc<Cut>,
    /// The names of the columns they have.
    pub columns: Vec<String>,
    /// How many features have no polygons, and are left out.
    pub left_out: usize,
}

impl Polygons {
    /// Reads the polygons of a file, or of one of its layers. Not for the thread of the window.
    pub fn load(file: &Path, layer: Option<&str>) -> Result<Self, String> {
        let outlines = Outlines::load(file, layer, None).map_err(|error| error.to_string())?;
        let origin = Origin::File {
            file: file.to_owned(),
            layer: layer.map(str::to_owned),
        };
        Ok(Polygons::of(origin, outlines))
    }

    /// The polygons of a layer of the map. Not for the thread of the window: they can have millions of corners.
    pub fn of_layer(layer: PolygonLayer) -> Result<Self, String> {
        let outlines = Outlines::of_features(&layer.features, layer.crs.clone(), None);
        let outlines = outlines.map_err(|error| error.to_string())?;
        Ok(Polygons::of(Origin::Layer(layer), outlines))
    }

    fn of(origin: Origin, mut outlines: Outlines) -> Self {
        Polygons {
            origin,
            columns: std::mem::take(&mut outlines.fields),
            left_out: outlines.left_out,
            cut: Arc::new(outlines.into()),
        }
    }

    /// Each of them on its own, named from the column `names`, or else by its number. Not for the thread of the window: a file
    /// is read again.
    pub fn outlines(&self, names: Option<&str>) -> Result<Outlines, String> {
        let outlines = match &self.origin {
            Origin::File { file, layer } => Outlines::load(file, layer.as_deref(), names),
            Origin::Layer(layer) => {
                Outlines::of_features(&layer.features, layer.crs.clone(), names)
            }
        };
        outlines.map_err(|error| error.to_string())
    }

    /// The file they come from.
    pub fn file(&self) -> &Path {
        match &self.origin {
            Origin::File { file, .. } => file,
            Origin::Layer(layer) => &layer.features.info().path,
        }
    }

    /// The layer of the map they come from.
    pub fn layer(&self) -> Option<LayerId> {
        match &self.origin {
            Origin::File { .. } => None,
            Origin::Layer(layer) => Some(layer.layer),
        }
    }

    pub fn cut(&self) -> Cut {
        (*self.cut).clone()
    }

    /// What the panel calls them: the name of the file and the layer of it, or the name of the layer of the map.
    pub fn name(&self) -> String {
        match &self.origin {
            Origin::File { file, layer } => {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                match layer {
                    Some(layer) => format!("{name}, layer {layer}"),
                    None => name.into_owned(),
                }
            }
            Origin::Layer(layer) => layer.name.clone(),
        }
    }
}

impl PartialEq for Polygons {
    /// There can be millions of corners, and this is asked in every frame.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.cut, &other.cut)
    }
}

/// The polygons of a file and those of a layer that a tool has been given, each kept while the other is chosen.
#[derive(Clone, Default, PartialEq)]
pub struct PolygonChoice {
    pub file: Option<Polygons>,
    /// The layer that is chosen. Until one is, the first one with polygons.
    layer: Option<LayerId>,
    /// The polygons of a layer once they are read, or why they cannot be used.
    read: Option<(LayerKey, Result<Polygons, String>)>,
    /// The layer whose polygons are being read.
    reading: Option<LayerKey>,
}

/// Why the polygons of a layer are not there.
pub enum Unread {
    Reading,
    Unusable(String),
}

impl Unread {
    /// Says so, and returns what is missing.
    pub fn show(self, ui: &mut Ui) -> &'static str {
        match self {
            Unread::Reading => {
                ui.spinner();
                "Its polygons are being read"
            }
            Unread::Unusable(problem) => {
                warning(ui, &format!("Its polygons cannot be used: {problem}"));
                "Choose another layer"
            }
        }
    }
}

impl PolygonChoice {
    /// Chooses a layer, whose polygons are read when they are shown.
    pub fn choose(&mut self, layer: LayerId) {
        self.layer = Some(layer);
    }

    /// The polygons of the layer that is chosen, once they are read.
    pub fn of_layer(&self) -> Option<&Polygons> {
        match (&self.read, &self.reading) {
            (Some(((layer, ..), Ok(polygons))), None) if Some(*layer) == self.layer => {
                Some(polygons)
            }
            _ => None,
        }
    }

    /// The polygons of a layer have been read, or could not be.
    pub fn receive(&mut self, key: LayerKey, read: Result<Polygons, String>) {
        if self.reading.as_ref() == Some(&key) {
            self.reading = None;
            self.read = Some((key, read));
        }
    }

    /// "Choose a file", and the name of the file that was chosen. Returns its polygons.
    pub fn show_file(
        &self,
        ui: &mut Ui,
        purpose: PolygonsFor,
        about: &str,
        actions: &mut Vec<Action>,
    ) -> Option<&Polygons> {
        ui.horizontal(|ui| {
            if ui.button("Choose a file").clicked() {
                actions.push(Action::ChoosePolygons(purpose));
            }
            if let Some(polygons) = &self.file {
                ui.add(egui::Label::new(polygons.name()).truncate())
                    .on_hover_text(polygons.file().display().to_string());
            }
        });
        let kinds = "GeoJSON, a Shapefile, a GeoPackage, KML or KMZ.";
        note(ui, format!("{kinds} {about}").trim_end());
        let polygons = self.file.as_ref()?;
        left_out(ui, polygons.left_out);
        Some(polygons)
    }

    /// "Layer:", with the layers of the map that hold polygons. Returns the polygons of the chosen one, or what is missing.
    pub fn show_layer(
        &mut self,
        ui: &mut Ui,
        purpose: PolygonsFor,
        layers: &[PolygonLayer],
        actions: &mut Vec<Action>,
    ) -> Result<&Polygons, &'static str> {
        let chosen = |chosen: Option<LayerId>| {
            let layer = layers.iter().find(|layer| Some(layer.layer) == chosen);
            layer.or(layers.first())
        };
        let Some(layer) = chosen(self.layer) else {
            return Err("There is no layer with polygons on the map");
        };
        self.layer = Some(layer.layer);
        // The panels that show it have a "Layer:" of their own.
        ui.push_id("polygons", |ui| {
            choice(ui, "Layer:", &layer.name, |ui| {
                for layer in layers {
                    ui.selectable_value(&mut self.layer, Some(layer.layer), &layer.name);
                }
            });
        });
        let Some(layer) = chosen(self.layer) else {
            return Err("There is no layer with polygons on the map");
        };
        match self.read_layer(purpose, layer, actions) {
            Ok(polygons) => {
                left_out(ui, polygons.left_out);
                Ok(polygons)
            }
            Err(unread) => Err(unread.show(ui)),
        }
    }

    /// Chooses a layer and has its polygons read, unless they are.
    pub fn read_layer(
        &mut self,
        purpose: PolygonsFor,
        layer: &PolygonLayer,
        actions: &mut Vec<Action>,
    ) -> Result<&Polygons, Unread> {
        self.layer = Some(layer.layer);
        let key = layer.key();
        match &self.read {
            Some((read, Ok(polygons))) if *read == key => Ok(polygons),
            Some((read, Err(problem))) if *read == key => Err(Unread::Unusable(problem.clone())),
            _ => {
                if self.reading.as_ref() != Some(&key) {
                    self.reading = Some(key);
                    actions.push(Action::ReadPolygons(purpose, layer.clone()));
                }
                Err(Unread::Reading)
            }
        }
    }
}

/// Says how many features are left out, since they have no polygons.
fn left_out(ui: &mut Ui, count: usize) {
    match count {
        0 => {}
        1 => note(ui, "1 feature without polygons is left out."),
        count => note(
            ui,
            &format!("{count} features without polygons are left out."),
        ),
    }
}
