//! The dialog "Layers of a GeoPackage": which layers of a file that holds several become layers of the map.

use std::path::PathBuf;

use eframe::egui::{self, Id, RichText, Ui};
use geotiffy_core::{Features, FileLayer};

use super::App;
use super::jobs::Job;

/// How high the list of the layers is at most, in points.
const LIST_HEIGHT: f32 = 320.0;

/// A file whose layers are being listed. `None` comes back for a file that has one layer without a name.
pub struct ListingLayers {
    pub file: PathBuf,
    job: Job<Result<Option<Vec<FileLayer>>, String>>,
}

/// The dialog, with the layers of the file and which of them are wanted.
pub struct LayersDialog {
    file: PathBuf,
    layers: Vec<FileLayer>,
    ticked: Vec<bool>,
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
        ui.heading("Layers of a GeoPackage");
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
            .show_rows(ui, row, self.layers.len(), |ui, rows| {
                for index in rows {
                    let layer = &self.layers[index];
                    ui.horizontal(|ui| {
                        // A name from a file: one line of it, without what would drive the screen.
                        let name: String = (layer.name.chars())
                            .map(|c| if c.is_control() { ' ' } else { c })
                            .collect();
                        ui.checkbox(&mut self.ticked[index], name);
                        ui.label(RichText::new(summary(layer)).weak());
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

impl App {
    /// Starts finding out which layers a file of points, lines and polygons holds, to open it or ask which are wanted.
    pub(super) fn list_layers(&mut self, file: PathBuf, context: &egui::Context) {
        let path = file.clone();
        let job = Job::start(context, move || {
            if !Features::can_hold_several(&path) {
                return Ok(None);
            }
            (Features::layers(&path).map(Some)).map_err(|error| error.to_string())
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
            Some(Some(Ok(Some(layers)))) => match layers.len() {
                0 => format!(
                    "Cannot open {}: it holds no points, lines or polygons",
                    file.display()
                ),
                // The only one needs no name.
                1 => return self.open_vector(file, None, None, None, context),
                count => {
                    let ticked = vec![true; count];
                    return self.layers_dialog = Some(LayersDialog {
                        file,
                        layers,
                        ticked,
                    });
                }
            },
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
            (self.layers_waiting)
                .extend(wanted.map(|(layer, _)| (dialog.file.clone(), layer.name)));
        }
        context.request_repaint();
    }
}
