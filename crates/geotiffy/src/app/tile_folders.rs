//! Tiles that become one layer: a folder of them, or several files opened together that lie side by side, after a question.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Id, Ui};
use geotiffy_core::{Features, PointTable, Project, TiledRaster};

use super::files::LayerFile;
use super::jobs::{self, Job};
use super::{App, open_dialog};

/// Files that were opened together, while it is found out whether some of them are parts of one map.
pub struct Fitting {
    files: Vec<PathBuf>,
    job: Job<Option<TiledRaster>>,
}

/// The dialog that asks whether they become one layer.
pub struct TilesDialog {
    files: Vec<PathBuf>,
    /// Those that lie side by side.
    tiled: TiledRaster,
}

enum Answer {
    One,
    Each,
    Neither,
}

/// Whether a file can be a part of a map. The text of points on a grid would be read through twice, and map tiles are
/// parts themselves.
fn can_be_tile(file: &Path) -> bool {
    let is_other = (file.extension())
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| {
            ["xyz", "mbtiles"]
                .iter()
                .any(|it| it.eq_ignore_ascii_case(ending))
        });
    !is_other
        && !Project::is_project(file)
        && !PointTable::is_named_so(file)
        && !Features::is_named_so(file)
}

/// Those of the files that are parts of one map. Reads what each says about itself, so it is not for the thread of the window.
fn parts_of_one_map(files: &[PathBuf]) -> Option<TiledRaster> {
    let rasters: Vec<PathBuf> = (files.iter())
        .filter(|file| can_be_tile(file) && file.is_file())
        .cloned()
        .collect();
    if rasters.len() < 2 {
        return None;
    }
    // Those that cannot be read say so when they are opened.
    let tiled = TiledRaster::of_files(&rasters).ok()?;
    tiled.lie_side_by_side().then_some(tiled)
}

impl TilesDialog {
    fn show(&self, ui: &mut Ui) -> Option<Answer> {
        ui.set_width(440.0);
        ui.heading("One layer or several?");
        ui.add_space(4.0);
        let count = self.tiled.tiles().len();
        let folder = self.tiled.folder();
        let others = self.files.len() - count;
        let text = match others {
            0 => format!(
                "These {count} files lie side by side, with the same pixels, as the tiles of one map do."
            ),
            _ => format!(
                "{count} of these {} files lie side by side, with the same pixels, as the tiles of one map do. The others open \
                 as layers of their own.",
                self.files.len()
            ),
        };
        ui.label(text).on_hover_text(folder.display().to_string());
        ui.add_space(4.0);
        ui.weak("One layer has one style and one place in the list, and every tool reads it as a whole. Its values are only read: to edit them, export it to one file.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("One layer").clicked() {
                Some(Answer::One)
            } else if ui.button("One layer each").clicked() {
                Some(Answer::Each)
            } else if ui.button("Cancel").clicked() {
                Some(Answer::Neither)
            } else {
                None
            }
        })
        .inner
    }
}

impl App {
    /// Opens files that were dropped or chosen together. Several rasters that are parts of one map can become one layer.
    pub(super) fn open_together(&mut self, files: Vec<PathBuf>) {
        match files.iter().filter(|file| can_be_tile(file)).count() {
            0 | 1 => self.waiting.extend(files),
            _ => self.together.push_back(files),
        }
    }

    /// Whether files that were opened together are looked at, or a question about them waits for its answer.
    pub(super) fn is_fitting(&self) -> bool {
        self.fitting.is_some() || self.tiles_dialog.is_some()
    }

    pub(super) fn start_fitting(&mut self, files: Vec<PathBuf>, context: &egui::Context) {
        let asked = files.clone();
        let job = Job::start(context, move || parts_of_one_map(&asked));
        self.fitting = Some(Fitting { files, job });
    }

    pub(super) fn receive_fitting(&mut self) {
        let Some(Fitting { files, job }) = self.fitting.take() else {
            return;
        };
        match job.result() {
            None => self.fitting = Some(Fitting { files, job }),
            Some(Some(Some(tiled))) => self.tiles_dialog = Some(TilesDialog { files, tiled }),
            // They say what is wrong with them as they are opened.
            Some(Some(None) | None) => self.waiting.extend(files),
        }
    }

    pub(super) fn show_tiles_dialog(&mut self, context: &egui::Context) {
        let Some(dialog) = &self.tiles_dialog else {
            return;
        };
        let modal =
            egui::Modal::new(Id::unique("tiles of one map")).show(context, |ui| dialog.show(ui));
        // Closed without an answer, the files are left.
        let closed = modal.should_close().then_some(Answer::Neither);
        let Some(answer) = modal.inner.or(closed) else {
            return;
        };
        let Some(TilesDialog { files, tiled }) = self.tiles_dialog.take() else {
            return;
        };
        match answer {
            Answer::One => {
                let is_part = |file: &PathBuf| {
                    std::path::absolute(file).is_ok_and(|file| tiled.tiles().contains(&file))
                };
                let others = files.into_iter().filter(|file| !is_part(file));
                self.waiting.extend(others);
                self.open_tiles(tiled.folder().to_owned(), tiled.tiles().to_vec(), context);
            }
            Answer::Each => self.waiting.extend(files),
            Answer::Neither => {}
        }
        context.request_repaint();
    }

    /// Starts opening these files of a folder as one layer.
    fn open_tiles(&mut self, folder: PathBuf, tiles: Vec<PathBuf>, context: &egui::Context) {
        let map = self.crs_for_a_raster();
        let job = Job::start(context, move || {
            jobs::open(&LayerFile::of_tiles(&tiles)?, map.as_ref(), None)
        });
        self.opening = Some((folder, job));
    }

    /// Asks for a folder of tiles, which becomes one layer.
    pub(super) fn ask_for_folder(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        if self.asking.is_some() {
            return;
        }
        let mut dialog = rfd::FileDialog::new();
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.asking = Some(Job::start(context, move || {
            let folder = open_dialog::ask_for_folder(dialog, "Open a folder of tiles", &folders)?;
            Ok(folder.into_iter().collect())
        }));
    }
}
