//! The panel "Map tiles": the map as tiles for web maps and phones, in one file or a folder.

use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{self, Ui};
use geotiffy_core::{
    MBTILES_ENDING, Project, SavedTiles, TileFormat, TileLevel, TileOptions, TilePlan,
    USUAL_TILE_QUALITY,
};

use super::jobs::{Job, Progress};
use super::layers::{note, warning};
use super::panels::name;
use super::styling::{choice, labelled};
use super::{App, open_dialog, saving};
use crate::output::bytes_text;

/// The finest level that can be made.
const FINEST: u8 = geotiffy_core::FINEST_LEVEL;

pub struct MapTiles {
    is_folder: bool,
    format: TileFormat,
    /// Kept while PNG, which takes none, is chosen.
    quality: u8,
    is_double: bool,
    /// The coarsest and the finest, when they are not those that suit the map.
    levels: Option<(u8, u8)>,
    /// What the tiles would be, for this map and these options.
    plan: Option<(Asked, Planned)>,
    planning: Option<(Asked, Progress, Job<Planned>)>,
    making: Option<(Progress, Job<Outcome>)>,
    /// The button was pressed in this frame.
    is_asked: bool,
}

type Asked = (Project, TileOptions);

type Planned = Result<TilePlan, String>;

/// Where they are and what they are, or `None` when the user chose no place or stopped it.
type Outcome = Result<Option<(PathBuf, SavedTiles)>, String>;

impl Default for MapTiles {
    fn default() -> Self {
        MapTiles {
            is_folder: false,
            format: TileFormat::default(),
            quality: USUAL_TILE_QUALITY,
            is_double: false,
            levels: None,
            plan: None,
            planning: None,
            making: None,
            is_asked: false,
        }
    }
}

impl MapTiles {
    pub fn options(&self) -> TileOptions {
        TileOptions {
            levels: self.levels.map(|(coarsest, finest)| coarsest..=finest),
            format: self.format,
            is_double: self.is_double,
            quality: self.format.has_quality().then_some(self.quality),
            name: None,
        }
    }

    /// Nobody looks at what the tiles would be any more. Those being made go on.
    pub fn rest(&mut self) {
        if let Some((_, progress, _)) = self.planning.take() {
            progress.stop();
        }
        self.plan = None;
    }

    pub fn stop(&mut self) {
        self.rest();
        if let Some((progress, _)) = &self.making {
            progress.stop();
        }
    }

    /// The thread deletes what is half made, so it gets the time to do that. One that still asks where to write has nothing.
    pub fn close(&mut self) {
        if let Some((progress, job)) = self.making.take()
            && progress.done() > 0.0
        {
            job.wait(Duration::from_secs(5));
        }
    }

    fn show_options(&mut self, ui: &mut Ui) {
        let place = |is_folder: bool| match is_folder {
            false => "One MBTiles file",
            true => "A folder of pictures",
        };
        choice(ui, "Make:", place(self.is_folder), |ui| {
            let one = ui.selectable_value(&mut self.is_folder, false, place(false));
            one.on_hover_text("For apps on phones, and for QGIS");
            let folder = ui.selectable_value(&mut self.is_folder, true, place(true));
            folder.on_hover_text("For a web site, with a picture for each tile");
        });
        choice(ui, "Tiles:", self.format.name(), |ui| {
            for format in TileFormat::ALL {
                let hint = match format {
                    TileFormat::Png => "Loses no detail, and is see-through where the map is empty",
                    TileFormat::Jpeg => "Smaller, and white where the map is empty",
                    TileFormat::WebP => {
                        "Smaller, and see-through where the map is empty. Old programs cannot show it"
                    }
                };
                ui.selectable_value(&mut self.format, format, format.name())
                    .on_hover_text(hint);
            }
        });
        if self.format.has_quality() {
            labelled(ui, "Quality:", |ui, label| {
                let drag = egui::DragValue::new(&mut self.quality).range(1..=100);
                ui.add(drag).labelled_by(label);
            });
        }
        let hint = "Twice as many pixels for each tile, with lines and letters as large as before on such a screen";
        ui.checkbox(&mut self.is_double, "Sharp on phones")
            .on_hover_text(hint);
        let mut suits = self.levels.is_none();
        let hint = "From the whole map in one tile to its finest raster as it is. Each level is twice as fine as the one before";
        let is_changed = ui
            .checkbox(&mut suits, "Levels that suit the map")
            .on_hover_text(hint)
            .changed();
        if is_changed {
            self.levels = match suits {
                true => None,
                // They begin as those that suited it.
                false => Some(self.planned_levels().unwrap_or((14, 18))),
            };
        }
        if let Some((coarsest, finest)) = &mut self.levels {
            ui.horizontal(|ui| {
                ui.label("From");
                let drag = ui.add(egui::DragValue::new(coarsest).range(0..=*finest));
                name(&drag, "Coarsest level");
                ui.label("to");
                let drag = ui.add(egui::DragValue::new(finest).range(*coarsest..=FINEST));
                name(&drag, "Finest level");
            });
        }
    }

    fn planned_levels(&self) -> Option<(u8, u8)> {
        let (_, Ok(plan)) = self.plan.as_ref()? else {
            return None;
        };
        Some((plan.levels.first()?.level, plan.levels.last()?.level))
    }

    /// Finds out what the tiles would be when the map or the options have changed.
    fn follow(&mut self, context: &egui::Context, asked: Asked) {
        if let Some((_, _, job)) = &self.planning
            && let Some(result) = job.result()
        {
            let (asked, ..) = self.planning.take().expect("it is there");
            let result = result.unwrap_or_else(|| Err("the map cannot be read".into()));
            self.plan = Some((asked, result));
        }
        if self.planning.as_ref().is_some_and(|(of, ..)| *of != asked) {
            let (_, progress, _) = self.planning.take().expect("it is there");
            progress.stop();
        }
        let is_known = self.plan.as_ref().is_some_and(|(of, _)| *of == asked);
        if is_known || self.planning.is_some() {
            return;
        }
        let progress = Progress::default();
        let (shown, (project, options)) = (progress.clone(), asked.clone());
        let job = Job::start(context, move || {
            (project.plan_tiles(&options, &mut |done| shown.report(done)))
                .map_err(|error| error.to_string())
        });
        self.planning = Some((asked, progress, job));
    }

    fn show_plan(&self, ui: &mut Ui) -> bool {
        match (&self.planning, &self.plan) {
            (Some(_), _) | (None, None) => {
                note(ui, "Looking at the map ...");
                false
            }
            (None, Some((_, Err(problem)))) => {
                warning(ui, &sentence(problem));
                false
            }
            (None, Some((_, Ok(plan)))) => {
                note(ui, &plan_text(plan));
                for text in &plan.notes {
                    note(ui, &sentence(text));
                }
                true
            }
        }
    }

    #[cfg(test)]
    pub fn is_quiet(&self) -> bool {
        self.planning.is_none() && self.making.is_none()
    }

    #[cfg(test)]
    pub fn set_levels(&mut self, coarsest: u8, finest: u8) {
        self.levels = Some((coarsest, finest));
    }

    /// Keeps the tiles from being done before they are stopped.
    #[cfg(test)]
    pub fn hold(&self) {
        self.making.as_ref().unwrap().0.hold();
    }
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).chain(['.']).collect()
}

fn levels_text(levels: &[TileLevel]) -> String {
    match (levels.first(), levels.last()) {
        (Some(first), Some(last)) if first.level != last.level => {
            format!("Levels {} to {}", first.level, last.level)
        }
        (Some(only), _) => format!("Level {}", only.level),
        _ => "No level".to_owned(),
    }
}

fn count_text(tiles: u64) -> String {
    match tiles {
        1 => "1 tile".to_owned(),
        tiles => format!("{tiles} tiles"),
    }
}

fn plan_text(plan: &TilePlan) -> String {
    format!(
        "{}: about {}, {} together.",
        levels_text(&plan.levels),
        count_text(plan.tiles()),
        bytes_text(plan.estimated_bytes)
    )
}

impl App {
    /// The map as its files have it. Which part of it is in view does not matter to tiles.
    fn tiled_project(&self) -> Project {
        let mut project = self.current_project();
        project.view = None;
        project.scene = None;
        project.views = Default::default();
        project
    }

    pub(super) fn show_map_tiles(&mut self, ui: &mut Ui) {
        self.map_tiles.show_options(ui);
        ui.separator();
        let asked = (self.tiled_project(), self.map_tiles.options());
        let making = self.map_tiles.making.is_some();
        if !making {
            self.map_tiles.follow(ui.ctx(), asked);
        }
        let is_possible = self.map_tiles.show_plan(ui);
        if let Some(lacking) = self.lacking_edits("Map tiles") {
            warning(ui, &lacking);
        }
        let button = ui.add_enabled(is_possible && !making, egui::Button::new("Save map tiles"));
        let hint = "Draws the layers that are shown, with their labels, at each level";
        if button.on_hover_text(hint).clicked() {
            self.map_tiles.is_asked = true;
        }
        let Some((progress, _)) = &self.map_tiles.making else {
            return;
        };
        ui.horizontal(|ui| {
            let stop = egui::Button::new("Stop").small();
            let stop = ui.add_enabled(!progress.is_stopping(), stop);
            name(&stop, "Stop making tiles");
            if stop.clicked() {
                progress.stop();
            }
            ui.add(egui::ProgressBar::new(progress.done()).show_percentage());
        });
    }

    /// Asks where to write the tiles once the button was pressed.
    pub(super) fn ask_for_map_tiles(
        &mut self,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        if !std::mem::take(&mut self.map_tiles.is_asked) {
            return;
        }
        let project = self.project.as_ref().and_then(|it| it.file.file_stem());
        let stem = project.map_or("map".into(), |stem| stem.to_string_lossy().into_owned());
        let is_folder = self.map_tiles.is_folder;
        let mut dialog = rfd::FileDialog::new();
        dialog = match is_folder {
            true => dialog.set_file_name(format!("{stem} tiles")),
            false => dialog
                .set_file_name(format!("{stem}.{MBTILES_ENDING}"))
                .add_filter("Map tiles in one file", &[MBTILES_ENDING]),
        };
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let title = match is_folder {
            true => "Name a new folder for the map tiles",
            false => "Save the map tiles",
        };
        let folders = self.folders.clone();
        self.make_map_tiles(context, move || {
            open_dialog::ask_where_to_save(dialog, title, &folders)
        });
    }

    /// `ask` finds out where to write, in the thread that does the work.
    pub(super) fn make_map_tiles(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let (project, options) = (self.tiled_project(), self.map_tiles.options());
        let is_folder = self.map_tiles.is_folder;
        let progress = Progress::default();
        let shown = progress.clone();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            let (result, overwrite) = match is_folder {
                true => (saving::folder_name(chosen), false),
                false => saving::mbtiles_name(chosen),
            };
            let on_progress = &mut |done| shown.report(done);
            match project.save_tiles(&options, &result, overwrite, on_progress) {
                Ok(saved) => Ok(Some((result, saved))),
                Err(error) if error.is_cancelled() => Ok(None),
                Err(error) => Err(error.to_string()),
            }
        });
        self.map_tiles.making = Some((progress, job));
    }

    pub(super) fn receive_map_tiles(&mut self) {
        let Some((_, job)) = &self.map_tiles.making else {
            return;
        };
        let Some(outcome) = job.result() else {
            return;
        };
        self.map_tiles.making = None;
        let message = match outcome {
            None => "The map tiles could not be made.".to_owned(),
            Some(Ok(None)) => return,
            Some(Err(problem)) => sentence(&problem),
            Some(Ok(Some((file, saved)))) => {
                let mut text = format!(
                    "Saved {} in {}, {} together.",
                    count_text(saved.tiles()),
                    file.display(),
                    bytes_text(saved.bytes)
                );
                for note in &saved.notes {
                    text += &format!(" {}", sentence(note));
                }
                if saved.is_rough {
                    text += " Some were drawn from samples, since a file is large and has no overviews yet.";
                }
                text
            }
        };
        self.messages.push(message);
    }
}
