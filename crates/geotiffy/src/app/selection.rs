//! Selected features on the map: picking them, drawing around them, zooming to them, and saving features as a new file, or
//! the shapes that a tool of the panel "Analyse" makes from them.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Color32, Id, Painter, Rect, Ui};
use geotiffy_core::{Area, Features, LayerData, LayerId, LineFile, Reach, VectorStyle};

use super::identify::{Ring, draw_rings, rings};
use super::jobs::{Job, Progress};
use super::measuring::Measuring;
use super::shaping::{Other, Recipe, assuming, made_text, system_of};
use super::table::{Combine, Outlined, PickBy};
use super::view::{Placing, View};
use super::{App, CLICK_REACH, open_dialog, saving};

/// Of more selected features than fit in so many corners, the first ones are drawn around.
const MOST_OUTLINED: usize = 200_000;

/// Features being saved as a new file, which then becomes a layer.
pub struct SavingFeatures {
    stage: Stage,
    /// For shapes made from them, how far making them is, once the file is chosen.
    making: Option<(Progress, Arc<AtomicBool>)>,
}

enum Stage {
    /// Where to, and what the file would not keep. `None` when no file was chosen.
    Asking(Job<Result<Option<Planned>, String>>),
    /// What the file would not keep, for the user to agree to.
    Asked(Planned),
    Writing {
        job: Job<Result<PathBuf, String>>,
        is_writing: Arc<AtomicBool>,
        look: Option<VectorStyle>,
        /// What the user is told once the file is written.
        told: Option<String>,
    },
}

struct Planned {
    features: Arc<Features>,
    /// Only these, or all.
    rows: Option<Vec<usize>>,
    file: PathBuf,
    overwrite: bool,
    /// What the file does not keep.
    notes: Vec<String>,
    /// That of the layer it comes from, unless its shapes are new.
    look: Option<VectorStyle>,
    told: Option<String>,
}

impl SavingFeatures {
    /// Whether nothing goes on but a question to the user.
    #[cfg(test)]
    pub fn is_asking_user(&self) -> bool {
        matches!(self.stage, Stage::Asked(_))
    }

    pub fn is_writing(&self) -> bool {
        matches!(&self.stage, Stage::Writing { is_writing, .. } if is_writing.load(Ordering::Relaxed))
    }

    /// How far shapes are that are being made, once their file is chosen.
    pub fn making(&self) -> Option<&Progress> {
        match (&self.stage, &self.making) {
            (Stage::Asked(_), _) | (_, None) => None,
            (_, Some((progress, chosen))) => chosen.load(Ordering::Relaxed).then_some(progress),
        }
    }

    /// Waits for a file being written, so that it is whole or gone when the program ends.
    pub fn finish(self) {
        if let Stage::Writing { job, .. } = self.stage {
            job.wait(std::time::Duration::from_secs(5));
        }
    }
}

impl App {
    /// Picks features of the layer of the panel "Table" with a click on the map, or in a rectangle or an outline drawn on it.
    pub(super) fn pick(
        &mut self,
        ui: &Ui,
        map: &egui::Response,
        window: Rect,
        placing: &Placing,
        has_keys: bool,
    ) {
        let context = ui.ctx();
        if map.hovered() {
            context.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let (Some(layer), Some(picking)) = (self.table.layer, &mut self.table.picking) else {
            return;
        };
        let modifiers = super::table::click_modifiers(ui);
        let how = match (modifiers.command, modifiers.shift) {
            (true, _) => Combine::Add,
            (_, true) => Combine::Remove,
            _ => self.table.combine,
        };
        let placed =
            (self.vectors.get(&layer)).and_then(|shown| shown.placed.as_ref().ok().cloned());
        let picked = match (picking.by, &mut picking.drawing) {
            (PickBy::Click, _) => {
                if has_keys && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    self.table.picking = None;
                    return;
                }
                let clicked = (map.clicked().then(|| map.interact_pointer_pos()).flatten())
                    .and_then(|pointer| placing.clicked(window, pointer));
                let style = match self.map.layer(layer).map(|layer| &layer.data) {
                    Some(LayerData::Vector(vector)) => Some(vector.style.clone()),
                    _ => None,
                };
                match (clicked, &placed, style) {
                    (Some((place, scale)), Some(placed), Some(style)) => {
                        // As near as a click on the map tells what lies there.
                        let reach = |across: f32| f64::from(CLICK_REACH + across / 2.0) * scale;
                        let reach = Reach {
                            points: reach(style.size),
                            lines: reach(style.width),
                        };
                        Some(placed.find(place, reach, 1).features)
                    }
                    _ => None,
                }
            }
            (_, Some(drawing)) => {
                if !drawing.follow_input(ui, map, window, placing, has_keys) {
                    self.table.picking = None;
                    return;
                }
                let outline = drawing.outline();
                if drawing.is_finished() {
                    *drawing = Measuring::new(drawing.kind);
                }
                outline
                    .zip(placed.as_ref())
                    .map(|(outline, placed)| placed.touching(&outline))
            }
            (_, None) => None,
        };
        let Some(picked) = picked else {
            return;
        };
        if let Some(shown) = self.vectors.get_mut(&layer) {
            match (self.table.picking.as_ref().map(|it| it.by), how) {
                // A click with Ctrl takes a selected feature out again, as it does in the table.
                (Some(PickBy::Click), Combine::Add) if modifiers.command => {
                    for row in picked {
                        shown.selected.toggle(row);
                    }
                }
                _ => shown.selected.combine(picked, how),
            }
        }
        context.request_repaint();
    }

    /// Draws around the selected features of the layers that are seen, and what is being drawn to pick them.
    pub(super) fn draw_selected(&mut self, painter: &Painter, window: Rect, placing: &Placing) {
        let strokes = [
            (5.0, Color32::from_black_alpha(170)),
            (2.5, Color32::from_rgb(255, 214, 0)),
        ];
        let scale = self.scale_now();
        let seen: Vec<LayerId> = (self.map.layers().iter().rev())
            .filter(|layer| layer.is_seen_at(scale))
            .map(|layer| layer.id())
            .collect();
        for layer in seen {
            let Some(shown) = self.vectors.get_mut(&layer) else {
                continue;
            };
            let Ok(placed) = &shown.placed else {
                continue;
            };
            if shown.selected.is_empty() {
                shown.outlined = None;
                continue;
            }
            let key = (shown.version.file, shown.selected.version());
            if shown
                .outlined
                .as_ref()
                .is_none_or(|outlined| outlined.key != key)
            {
                let (mut all, mut corners, mut features) = (Vec::new(), 0, 0);
                for &row in shown.selected.rows() {
                    let parts = rings(placed, row);
                    corners += parts.iter().map(Ring::len).sum::<usize>();
                    if corners > MOST_OUTLINED && features > 0 {
                        break;
                    }
                    all.extend(parts);
                    features += 1;
                }
                shown.outlined = Some(Outlined {
                    key,
                    rings: all,
                    features,
                });
            }
            if let Some(outlined) = &shown.outlined {
                let rings: Vec<&Ring> = outlined.rings.iter().collect();
                draw_rings(painter, (window, placing), &rings, strokes);
            }
        }
        let is_open = self.panels_open[super::TABLE];
        let drawing = (self.table.picking.as_ref()).and_then(|picking| picking.drawing.as_ref());
        if let (Some(drawing), Some((_, ruler)), true) = (drawing, &self.ruler, is_open) {
            let measured = drawing.measured(ruler, self.here.pointer);
            let text = super::measuring::text(
                super::sizes::measures(painter.ctx()),
                drawing.kind,
                &measured,
            );
            drawing.draw(painter, window, placing, self.here.pointer, &text);
        }
    }

    /// Shows the selected features of a layer whole.
    pub(super) fn zoom_to_selected(&mut self, layer: LayerId) {
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        let Ok(placed) = &shown.placed else {
            return;
        };
        let corners = (shown.selected.rows().iter())
            .flat_map(|&row| placed.rings(row))
            .flat_map(|(_, ring)| ring.iter().copied());
        if let Some(area) = Area::around(corners) {
            let area = Area::with_a_size(area);
            self.here.view = Some(View::of(&area, self.here.canvas.size()));
        }
    }

    pub(super) fn zoom_to_water(&mut self) {
        let area = (self.water_shown())
            .and_then(|filled| filled.drawn.as_ref())
            .and_then(|drawn| drawn.area);
        if let Some(area) = area {
            let area = Area::with_a_size(area);
            self.here.view = Some(View::of(&area, self.here.canvas.size()));
        }
    }

    /// Asks where to save the features of a layer, or only those selected, as a new file.
    pub(super) fn ask_where_to_save_features(
        &mut self,
        layer: LayerId,
        only_selected: bool,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        let source = &shown.features.info().path;
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let name = match only_selected {
            true => format!("{stem}-selected.gpkg"),
            false => format!("{stem}-copy.gpkg"),
        };
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(saving::possible_name(&name))
            .add_filter("GeoPackage", &["gpkg"])
            .add_filter("GeoJSON", &["geojson", "json"])
            .add_filter("Shapefile", &["shp"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.save_features(layer, only_selected, context, move || {
            open_dialog::ask_where_to_save(dialog, "Save features", &folders)
        });
    }

    /// Saves the features of a layer, or only those selected, where `ask` says, in the thread that does the work. What the
    /// file would not keep is asked about first.
    pub(super) fn save_features(
        &mut self,
        layer: LayerId,
        only_selected: bool,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        self.save_new_features(layer, only_selected, None, context, ask);
    }

    /// Asks where to save the shapes that a recipe makes from the features of a layer, or from those selected.
    pub(super) fn ask_where_to_make_shapes(
        &mut self,
        (layer, recipe, only_selected): (LayerId, Recipe, bool),
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        let source = &shown.features.info().path;
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let name = format!("{stem}-{}.gpkg", recipe.file_name());
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(saving::possible_name(&name))
            .add_filter("GeoPackage", &["gpkg"])
            .add_filter("GeoJSON", &["geojson", "json"])
            .add_filter("Shapefile", &["shp"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.make_shapes(layer, recipe, only_selected, context, move || {
            open_dialog::ask_where_to_save(dialog, "Save the new shapes", &folders)
        });
    }

    /// Makes shapes from the features of a layer, or from those selected, and saves them where `ask` says, as `save_features`
    /// does.
    pub(super) fn make_shapes(
        &mut self,
        layer: LayerId,
        recipe: Recipe,
        only_selected: bool,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        self.save_new_features(layer, only_selected, Some(recipe), context, ask);
    }

    fn save_new_features(
        &mut self,
        layer: LayerId,
        only_selected: bool,
        recipe: Option<Recipe>,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        if self.saving_features.is_some() {
            self.messages.push(
                "Another file of features is still being made or saved. Try again when it is done."
                    .into(),
            );
            return;
        }
        let (Some(shown), Some(LayerData::Vector(vector))) = (
            self.vectors.get(&layer),
            self.map.layer(layer).map(|layer| &layer.data),
        ) else {
            return;
        };
        let features = shown.features.clone();
        let rows = only_selected.then(|| shown.selected.rows().iter().copied().collect::<Vec<_>>());
        let look = recipe.is_none().then(|| vector.style.clone());
        // The tools work in the system the map takes the features in, the other layer's too.
        let crs = system_of(&self.map, layer);
        let other = match recipe.as_ref().and_then(Recipe::with) {
            None => None,
            Some(with) => match &with.other {
                Other::Table(table) => Some((table.clone(), None, None)),
                Other::Layer(other) => {
                    let Some(shown) = self.vectors.get(other) else {
                        let gone = "The other layer is no longer on the map.";
                        self.messages.push(gone.into());
                        return;
                    };
                    let selected = shown.selected.rows().iter().copied();
                    let rows = with.only_selected.then(|| selected.collect::<Vec<_>>());
                    let crs = system_of(&self.map, *other);
                    Some((shown.features.clone(), crs, rows))
                }
            },
        };
        let raster = match recipe.as_ref().and_then(Recipe::raster) {
            None => None,
            Some(raster) => match self.shown.get(&raster) {
                Some(shown) => Some(shown.file.clone()),
                None => {
                    let gone = "The raster layer is no longer on the map.";
                    self.messages.push(gone.into());
                    return;
                }
            },
        };
        let making: Option<(Progress, Arc<AtomicBool>)> = recipe
            .is_some()
            .then(|| (Progress::default(), Arc::default()));
        let (progress, chosen_yet) = making.clone().unwrap_or_default();
        // No file that the map shows is replaced.
        let rasters = self
            .shown
            .values()
            .map(|shown| shown.file.path().to_owned());
        let in_use: Vec<PathBuf> = rasters
            .chain(self.vector_files().map(|(_, file)| file))
            .collect();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            let (file, overwrite) = saving::lines_name(chosen, LineFile::GeoPackage);
            let cannot =
                |why: &dyn std::fmt::Display| format!("Cannot save {}: {why}", file.display());
            if in_use.iter().any(|other| is_same_file(other, &file)) {
                return Err(cannot(&"the map shows this file. Choose another name"));
            }
            let kind = LineFile::named(&file).map_err(|error| cannot(&error))?;
            chosen_yet.store(true, Ordering::Relaxed);
            let (features, rows, told) = match recipe {
                None => (features, rows, None),
                Some(recipe) => {
                    let source = assuming(features, crs);
                    let (other, other_rows) = match other {
                        Some((other, crs, rows)) => (assuming(other, crs), rows),
                        None => (source.clone(), None),
                    };
                    let used = rows.as_ref().map_or(source.len(), Vec::len);
                    // Read while the map does not replace it.
                    let opened = raster.map(|raster| raster.open()).transpose();
                    let opened = opened.map_err(|error| cannot(&error))?;
                    let made = recipe.make(
                        &source,
                        rows.as_deref(),
                        (&other, other_rows.as_deref()),
                        opened.as_ref().map(|(_, raster)| raster),
                        &mut |done| progress.report(done),
                    );
                    let (made, problems, told) = match made {
                        Err(error) if error.is_cancelled() => return Ok(None),
                        made => made.map_err(|error| cannot(&error))?,
                    };
                    let told = made_text((used, &recipe), (&made, &problems, &told), &file);
                    (Arc::new(made.features), None, Some(told))
                }
            };
            let notes = features.not_kept(kind, rows.as_deref());
            Ok(Some(Planned {
                notes: notes.map_err(|error| cannot(&error))?,
                features,
                rows,
                file,
                overwrite,
                look,
                told,
            }))
        });
        self.saving_features = Some(SavingFeatures {
            stage: Stage::Asking(job),
            making,
        });
    }

    fn write_features(
        &mut self,
        planned: Planned,
        making: Option<(Progress, Arc<AtomicBool>)>,
        context: &egui::Context,
    ) {
        let is_writing = Arc::new(AtomicBool::new(true));
        let progress = Progress::default();
        let Planned {
            features,
            rows,
            file,
            overwrite,
            look,
            told,
            ..
        } = planned;
        let job = Job::start(context, move || {
            let saved = features.save(&file, None, rows.as_deref(), overwrite, &mut |done| {
                progress.report(done)
            });
            saved.map_err(|error| super::table::sentence(&error.to_string()))?;
            Ok(file)
        });
        self.saving_features = Some(SavingFeatures {
            stage: Stage::Writing {
                job,
                is_writing,
                look,
                told,
            },
            making,
        });
    }

    /// Takes in what saving features has come to, and opens the new file as a layer, looking as the one it came from.
    pub(super) fn receive_saved_features(&mut self, context: &egui::Context) {
        let Some(SavingFeatures { stage, making }) = self.saving_features.take() else {
            return;
        };
        match stage {
            Stage::Asking(job) => match job.result() {
                None => {
                    self.saving_features = Some(SavingFeatures {
                        stage: Stage::Asking(job),
                        making,
                    })
                }
                Some(Some(Ok(Some(planned)))) if planned.notes.is_empty() => {
                    self.write_features(planned, making, context);
                }
                Some(Some(Ok(Some(planned)))) => {
                    self.saving_features = Some(SavingFeatures {
                        stage: Stage::Asked(planned),
                        making,
                    });
                }
                Some(Some(Ok(None))) => {}
                Some(Some(Err(problem))) => self.messages.push(problem),
                Some(None) => self.messages.push("Saving stopped unexpectedly.".into()),
            },
            Stage::Asked(planned) => {
                self.saving_features = Some(SavingFeatures {
                    stage: Stage::Asked(planned),
                    making,
                });
            }
            Stage::Writing {
                job,
                is_writing,
                look,
                told,
            } => match job.result() {
                None => {
                    self.saving_features = Some(SavingFeatures {
                        stage: Stage::Writing {
                            job,
                            is_writing,
                            look,
                            told,
                        },
                        making,
                    })
                }
                Some(Some(Ok(file))) => {
                    if let Some(look) = look {
                        self.vector_looks_waiting.insert(file.clone(), look);
                    }
                    self.messages.extend(told);
                    self.waiting.push_back(file);
                }
                Some(Some(Err(problem))) => self.messages.push(problem),
                Some(None) => self.messages.push("Saving stopped unexpectedly.".into()),
            },
        }
    }

    /// Asks whether to save in a file that does not keep everything.
    pub(super) fn ask_about_saving_features(&mut self, context: &egui::Context) {
        let Some(SavingFeatures {
            stage: Stage::Asked(planned),
            ..
        }) = &self.saving_features
        else {
            return;
        };
        let name = planned
            .file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let mut answer = None;
        egui::Modal::new(Id::unique("saving features")).show(context, |ui| {
            ui.set_width(420.0);
            ui.add(egui::Label::new(format!("{name} does not keep everything:")).wrap());
            for note in &planned.notes {
                ui.add(egui::Label::new(format!("- {}", super::table::sentence(note))).wrap());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save all the same").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        let Some(answer) = answer else {
            return;
        };
        let Some(SavingFeatures {
            stage: Stage::Asked(planned),
            making,
        }) = self.saving_features.take()
        else {
            return;
        };
        if answer {
            self.write_features(planned, making, context);
        }
    }
}

/// Whether two names are of the same file. One that does not exist yet is the same only by its name.
pub(super) fn is_same_file(one: &Path, other: &Path) -> bool {
    match (std::fs::canonicalize(one), std::fs::canonicalize(other)) {
        (Ok(one), Ok(other)) => one == other,
        _ => one == other,
    }
}
