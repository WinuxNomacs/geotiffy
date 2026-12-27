//! The dialog "Layers of a GeoPackage" (or of a KML, KMZ or GPX file): which layers of a file that holds several become layers
//! of the map, or whose polygons a tool takes.

use crate::app::keyboard::Following;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Id, RichText, Ui};
use geotiffy_core::{Contents, Features, FileLayer, FileRaster};

use super::App;
use super::jobs::Job;
use super::layers::PolygonsFor;
use super::polygon_choice::Polygons;

/// How high the list of the layers is at most, in points.
const LIST_HEIGHT: f32 = 320.0;

/// A file whose layers are being listed. `None` comes back for a file that has one layer without a name.
pub struct ListingLayers {
    pub file: PathBuf,
    job: Job<Result<Option<Contents>, String>>,
}

/// One of the things that a file holds, by its name: a layer of points, lines and polygons, or a raster.
pub enum Part {
    Layer(String),
    Raster(String),
}

/// What the dialog lists.
enum Listed {
    Layer(FileLayer),
    Raster(FileRaster),
}

impl Listed {
    fn name(&self) -> &str {
        match self {
            Listed::Layer(layer) => &layer.name,
            Listed::Raster(raster) => &raster.name,
        }
    }

    fn part(self) -> Part {
        match self {
            Listed::Layer(layer) => Part::Layer(layer.name),
            Listed::Raster(raster) => Part::Raster(raster.name),
        }
    }

    fn summary(&self) -> String {
        match self {
            Listed::Layer(layer) => summary(layer),
            Listed::Raster(raster) => raster_summary(raster),
        }
    }
}

/// The dialog, with the layers and rasters of the file and which of them are wanted.
pub struct LayersDialog {
    file: PathBuf,
    /// The kind of file, such as `GeoPackage` or `KML`.
    format: &'static str,
    layers: Vec<Listed>,
    ticked: Vec<bool>,
}

/// What a raster is said to hold: "raster, 300 x 200 pixels, 1 band, WGS 84".
fn raster_summary(raster: &FileRaster) -> String {
    let mut parts = vec!["raster".to_owned()];
    match raster.size {
        Some((width, height)) => parts.push(format!("{width} x {height} pixels")),
        // Adding it says why.
        None => return "raster, which cannot be opened".to_owned(),
    }
    parts.push(match raster.bands {
        1 => "1 band".to_owned(),
        count => format!("{count} bands"),
    });
    parts.push(match &raster.crs {
        Some(crs) => crs.name.clone(),
        None => "no coordinate system".to_owned(),
    });
    parts.join(", ")
}

/// What a layer is said to hold: "points, 12 features, WGS 84".
fn summary(layer: &FileLayer) -> String {
    let mut parts = vec![layer.shapes.to_owned()];
    parts.extend(layer.features.map(|count| match count {
        1 => "1 feature".to_owned(),
        count => format!("{count} features"),
    }));
    parts.push(match &layer.crs {
        Some(crs) => crs.name.clone(),
        None => "no coordinate system".to_owned(),
    });
    parts.join(", ")
}

impl LayersDialog {
    fn wanted(&self) -> usize {
        self.ticked.iter().filter(|is_ticked| **is_ticked).count()
    }

    /// Says `true` to add the ticked layers, and `false` to leave the file.
    fn show(&mut self, ui: &mut Ui) -> Option<bool> {
        ui.set_width(520.0);
        ui.heading(match self.format {
            "GeoPackage" => "Layers of a GeoPackage".to_owned(),
            format => format!("Layers of a {format} file"),
        });
        let name = self.file.file_name().unwrap_or_default().to_string_lossy();
        ui.label(name)
            .on_hover_text(self.file.display().to_string());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(format!(
                "It holds {} layers. Each ticked one becomes a layer of the map.",
                self.layers.len()
            ));
        });
        ui.horizontal(|ui| {
            if ui.button("Tick all").clicked() {
                self.ticked.fill(true);
            }
            if ui.button("Tick none").clicked() {
                self.ticked.fill(false);
            }
        });
        ui.separator();
        let row = ui.spacing().interact_size.y;
        // Only the rows in sight are laid out: a file can hold thousands of layers.
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show_rows_following(ui, row, self.layers.len(), |ui, rows| {
                for index in rows {
                    let layer = &self.layers[index];
                    ui.horizontal(|ui| {
                        // A name from a file: one line of it, without what would drive the screen.
                        let name: String = (layer.name().chars())
                            .map(|c| if c.is_control() { ' ' } else { c })
                            .collect();
                        ui.checkbox(&mut self.ticked[index], name);
                        ui.label(RichText::new(layer.summary()).weak());
                    });
                }
            });
        ui.separator();
        ui.add_space(4.0);
        let wanted = self.wanted();
        let add = match wanted {
            1 => "Add 1 layer".to_owned(),
            count => format!("Add {count} layers"),
        };
        ui.horizontal(|ui| {
            if ui.add_enabled(wanted > 0, egui::Button::new(add)).clicked() {
                Some(true)
            } else if ui.button("Cancel").clicked() {
                Some(false)
            } else {
                None
            }
        })
        .inner
    }
}

/// A file chosen for its polygons: what they are, or which of its layers is asked.
pub enum ChosenFile {
    Polygons(Polygons),
    Layers(PolygonLayersDialog),
}

impl ChosenFile {
    /// Reads the polygons of a file, or lists its layers when several of them can hold polygons. Not for the thread of the
    /// window.
    pub fn of(file: &Path) -> Result<Self, String> {
        if Features::can_hold_several(file) {
            let contents = Contents::of(file).map_err(|error| error.to_string())?;
            let count = contents.layers.len();
            let mut layers: Vec<FileLayer> = (contents.layers.into_iter())
                .filter(|layer| !matches!(layer.shapes, "points" | "lines"))
                .collect();
            match layers.len() {
                // Its only layer needs no name.
                _ if count == 1 => {}
                0 => {
                    let file = file.display();
                    return Err(format!(
                        "cannot use the polygons in {file}: none of its layers holds polygons"
                    ));
                }
                1 => {
                    let layer = layers.pop().map(|layer| layer.name);
                    return Polygons::load(file, layer.as_deref()).map(ChosenFile::Polygons);
                }
                _ => {
                    return Ok(ChosenFile::Layers(PolygonLayersDialog {
                        file: file.to_owned(),
                        format: contents.format,
                        layers,
                        chosen: 0,
                        purpose: None,
                    }));
                }
            }
        }
        Polygons::load(file, None).map(ChosenFile::Polygons)
    }
}

/// The dialog that asks which layer of a file gives a tool its polygons.
pub struct PolygonLayersDialog {
    file: PathBuf,
    format: &'static str,
    /// The layers that can hold polygons.
    layers: Vec<FileLayer>,
    chosen: usize,
    /// The tool that asked. Set before the dialog is shown.
    purpose: Option<PolygonsFor>,
}

impl PolygonLayersDialog {
    pub fn for_panel(self, purpose: PolygonsFor) -> Self {
        PolygonLayersDialog {
            purpose: Some(purpose),
            ..self
        }
    }

    /// Says `true` to use the chosen layer, and `false` to leave the file.
    fn show(&mut self, ui: &mut Ui) -> Option<bool> {
        ui.set_width(520.0);
        ui.heading(match self.format {
            "GeoPackage" => "Layers of a GeoPackage".to_owned(),
            format => format!("Layers of a {format} file"),
        });
        let name = self.file.file_name().unwrap_or_default().to_string_lossy();
        ui.label(name)
            .on_hover_text(self.file.display().to_string());
        ui.add_space(4.0);
        ui.label(format!(
            "{} of its layers can hold polygons. Choose the one whose polygons are used.",
            self.layers.len()
        ));
        ui.separator();
        let row = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show_rows_following(ui, row, self.layers.len(), |ui, rows| {
                for index in rows {
                    let layer = &self.layers[index];
                    ui.horizontal(|ui| {
                        let name: String = (layer.name.chars())
                            .map(|c| if c.is_control() { ' ' } else { c })
                            .collect();
                        crate::app::look::radio_value(ui, &mut self.chosen, index, name);
                        ui.label(RichText::new(summary(layer)).weak());
                    });
                }
            });
        ui.separator();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Use it").clicked() {
                Some(true)
            } else if ui.button("Cancel").clicked() {
                Some(false)
            } else {
                None
            }
        })
        .inner
    }
}

impl App {
    /// Starts finding out which layers and rasters a file holds that is named as one of points, lines and polygons, to open it
    /// or ask which are wanted.
    pub(super) fn list_layers(&mut self, file: PathBuf, context: &egui::Context) {
        let path = file.clone();
        let job = Job::start(context, move || {
            if !Features::can_hold_several(&path) {
                return Ok(None);
            }
            (Contents::of(&path).map(Some)).map_err(|error| error.to_string())
        });
        self.listing_layers = Some(ListingLayers { file, job });
    }

    /// Opens a file whose layers have been listed, or the dialog when it holds several.
    pub(super) fn receive_layers(&mut self, context: &egui::Context) {
        let Some(listing) = self.listing_layers.take() else {
            return;
        };
        let file = listing.file;
        let failed = match listing.job.result() {
            None => return self.listing_layers = Some(ListingLayers { file, ..listing }),
            Some(Some(Ok(None))) => return self.open_vector(file, None, None, None, context),
            Some(Some(Ok(Some(contents)))) => {
                let layers = contents.layers.into_iter().map(Listed::Layer);
                let rasters = contents.rasters.into_iter().map(Listed::Raster);
                let mut layers: Vec<Listed> = layers.chain(rasters).collect();
                return match layers.pop() {
                    // The only one needs no name.
                    Some(Listed::Layer(_)) if layers.is_empty() => {
                        self.open_vector(file, None, None, None, context)
                    }
                    Some(Listed::Raster(_)) if layers.is_empty() => {
                        self.open_raster(file, None, context)
                    }
                    Some(last) => {
                        layers.push(last);
                        let ticked = vec![true; layers.len()];
                        self.layers_dialog = Some(LayersDialog {
                            file,
                            format: contents.format,
                            layers,
                            ticked,
                        });
                    }
                    // A file that holds nothing is an error before.
                    None => self.open_vector(file, None, None, None, context),
                };
            }
            Some(Some(Err(message))) => message,
            Some(None) => format!("Opening {} stopped unexpectedly", file.display()),
        };
        self.forget(&file);
        self.messages.push(failed);
    }

    /// Shows the dialog, and lets the ticked layers wait to be opened, one after the other.
    pub(super) fn show_layers_dialog(&mut self, context: &egui::Context) {
        let Some(dialog) = &mut self.layers_dialog else {
            return;
        };
        let modal = egui::Modal::new(Id::unique("layers of a geopackage"))
            .show(context, |ui| dialog.show(ui));
        // Closed without an answer, the file is left.
        let closed = modal.should_close().then_some(false);
        let Some(is_wanted) = modal.inner.or(closed) else {
            return;
        };
        let Some(dialog) = self.layers_dialog.take() else {
            return;
        };
        if is_wanted {
            let wanted = dialog.layers.into_iter().zip(dialog.ticked);
            let wanted = wanted.filter(|(_, is_ticked)| *is_ticked);
            // The rasters first, so that the points, lines and polygons lie on top of them.
            let (rasters, layers): (Vec<Part>, Vec<Part>) = wanted
                .map(|(layer, _)| layer.part())
                .partition(|part| matches!(part, Part::Raster(_)));
            let parts = rasters.into_iter().chain(layers);
            // The first one to open sets the view, as a file alone does, and may be a single point.
            let is_new = self.map.layers().is_empty()
                || (self.map.crs().is_none() && super::basemaps::is_bare(&self.map));
            self.is_whole_view_waiting |= is_new;
            (self.layers_waiting).extend(parts.map(|part| (dialog.file.clone(), part)));
        }
        context.request_repaint();
    }

    /// Shows the dialog that asks which layer gives a tool its polygons, and reads them once one is chosen.
    pub(super) fn show_polygon_layers_dialog(&mut self, context: &egui::Context) {
        let Some(dialog) = &mut self.polygon_layers_dialog else {
            return;
        };
        let modal = egui::Modal::new(Id::unique("layers with polygons"))
            .show(context, |ui| dialog.show(ui));
        let closed = modal.should_close().then_some(false);
        let Some(is_wanted) = modal.inner.or(closed) else {
            return;
        };
        let Some(dialog) = self.polygon_layers_dialog.take() else {
            return;
        };
        if let (true, Some(purpose)) = (is_wanted, dialog.purpose)
            && let Some(layer) = dialog.layers.get(dialog.chosen)
            && self.choosing_polygons.is_none()
        {
            let (file, layer) = (dialog.file.clone(), layer.name.clone());
            let job = Job::start(context, move || {
                Polygons::load(&file, Some(&layer))
                    .map(|polygons| Some(ChosenFile::Polygons(polygons)))
            });
            self.choosing_polygons = Some((purpose, job));
        }
        context.request_repaint();
    }
}
