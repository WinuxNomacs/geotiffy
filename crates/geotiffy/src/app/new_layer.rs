//! "New layer" in the menu of the panel "Layers": an empty GeoPackage, GeoJSON or Shapefile in the coordinate system of the map,
//! which opens in the panel "Edit" to draw its features.

use std::path::PathBuf;

use eframe::egui;
use geotiffy_core::{Features, LineFile, ShapeKind};

use super::jobs::Job;
use super::selection::is_same_file;
use super::table::sentence;
use super::{App, open_dialog, saving};

/// What the menu offers, and the kind of shape each makes a layer for. Any kind only in a GeoPackage or GeoJSON.
pub const CHOICES: [(&str, Option<ShapeKind>); 4] = [
    ("Points", Some(ShapeKind::Points)),
    ("Lines", Some(ShapeKind::Line)),
    ("Polygons", Some(ShapeKind::Polygon)),
    ("Any kind of shape", None),
];

/// A new file being made, once it is known where.
pub type MakingLayer = Job<Result<Option<PathBuf>, String>>;

impl App {
    /// Asks where to make a new layer of the kind chosen in the menu.
    pub(super) fn ask_for_new_layer(
        &mut self,
        choice: usize,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(&(_, kind)) = CHOICES.get(choice) else {
            return;
        };
        let name = match kind {
            Some(ShapeKind::Points) => "points.gpkg",
            Some(ShapeKind::Line) => "lines.gpkg",
            Some(ShapeKind::Polygon) => "polygons.gpkg",
            None => "features.gpkg",
        };
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(name)
            .add_filter("GeoPackage", &["gpkg"])
            .add_filter("GeoJSON", &["geojson", "json"]);
        if kind.is_some() {
            dialog = dialog.add_filter("Shapefile", &["shp"]);
        }
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.make_layer(kind, context, move || {
            open_dialog::ask_where_to_save(dialog, "New layer", &folders)
        });
    }

    /// Makes a new layer where `ask` says, in the thread that does the work, and opens it to be edited.
    pub(super) fn make_layer(
        &mut self,
        kind: Option<ShapeKind>,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        if self.making_layer.is_some() {
            return;
        }
        let crs = self.map.crs().cloned();
        // No file that the map shows is replaced.
        let in_use = self.files_shown();
        self.making_layer = Some(Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            let (file, overwrite) = saving::lines_name(chosen, LineFile::GeoPackage);
            if in_use.iter().any(|other| is_same_file(other, &file)) {
                return Err(format!(
                    "Cannot make {}: the map shows this file. Choose another name.",
                    file.display()
                ));
            }
            Features::create(&file, kind, crs.as_ref(), overwrite)
                .map_err(|error| format!("{}.", sentence(&error.to_string())))?;
            Ok(Some(file))
        }));
    }

    /// The files of all layers.
    pub(super) fn files_shown(&self) -> Vec<PathBuf> {
        let rasters = (self.shown.values()).map(|shown| shown.file.path().to_owned());
        rasters
            .chain(self.vector_files().map(|(_, file)| file))
            .collect()
    }

    /// Opens the new layer once it is made, to be edited.
    pub(super) fn receive_new_layer(&mut self) {
        let Some(job) = self.making_layer.take() else {
            return;
        };
        match job.result() {
            None => self.making_layer = Some(job),
            Some(Some(Ok(Some(file)))) => {
                self.edit_when_opened.push(file.clone());
                self.waiting.push_back(file);
            }
            Some(Some(Ok(None))) => {}
            Some(Some(Err(problem))) => self.messages.push(problem),
            Some(None) => self
                .messages
                .push("Making the layer stopped unexpectedly.".into()),
        }
    }
}
