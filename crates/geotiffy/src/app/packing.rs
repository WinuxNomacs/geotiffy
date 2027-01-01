//! The panel "Pack to share": the map with all its files in one folder, or one zip, to hand to somebody else.

use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{self, Ui};
use geotiffy_core::{PackReport, Packed, PerPage, Project};

use super::files::LayerFile;
use super::jobs::{Job, Progress};
use super::layers::{note, warning};
use super::panels::name;
use super::{App, open_dialog};
use crate::output::bytes_text;

/// What a pack would hold: its files with their sizes and where they lie, and what who packs should know.
struct Listed {
    files: Vec<(String, u64, PathBuf)>,
    bytes: u64,
    notes: Vec<String>,
    has_findings: bool,
}

/// Where the pack is and what it is, or `None` when the user chose no place or stopped it.
type Outcome = Result<Option<(PathBuf, Packed)>, String>;

/// The report that goes along: its title, what a printed page holds, and the picture under its map.
pub type Reported = (String, PerPage, Option<LayerFile>);

#[derive(Default)]
pub struct Packing {
    as_zip: bool,
    /// Asked for once: the tick is there from the first pack on.
    without_report: bool,
    /// For this map.
    listed: Option<(Project, Result<Listed, String>)>,
    listing: Option<(Project, Job<Result<Listed, String>>)>,
    making: Option<(Progress, Job<Outcome>)>,
    /// The button was pressed in this frame.
    is_asked: bool,
}

impl Packing {
    /// Nobody looks at what the pack would hold any more. One that is being written goes on.
    pub fn rest(&mut self) {
        self.listing = None;
        self.listed = None;
    }

    pub fn stop(&mut self) {
        self.rest();
        if let Some((progress, _)) = &self.making {
            progress.stop();
        }
    }

    /// The thread deletes what is half written, so it gets the time to do that. One that still asks where to write has nothing.
    pub fn close(&mut self) {
        if let Some((progress, job)) = self.making.take()
            && progress.done() > 0.0
        {
            job.wait(Duration::from_secs(5));
        }
    }

    /// Whether the report of the findings goes along.
    pub fn takes_report(&self) -> bool {
        let has_findings = matches!(&self.listed, Some((_, Ok(listed))) if listed.has_findings);
        has_findings && !self.without_report
    }

    /// Looks at the files when the map has changed.
    fn follow(&mut self, context: &egui::Context, project: Project) {
        if let Some((_, job)) = &self.listing
            && let Some(result) = job.result()
        {
            let (of, _) = self.listing.take().expect("it is there");
            let result = result.unwrap_or_else(|| Err("the files cannot be looked at".into()));
            self.listed = Some((of, result));
        }
        if self.listing.as_ref().is_some_and(|(of, _)| *of != project) {
            self.listing = None;
        }
        let is_known = self.listed.as_ref().is_some_and(|(of, _)| *of == project);
        if is_known || self.listing.is_some() {
            return;
        }
        let asked = project.clone();
        let job = Job::start(context, move || {
            let packing = asked.packing().map_err(|error| error.to_string())?;
            Ok(Listed {
                files: (packing.files().iter())
                    .map(|file| (file.name.clone(), file.bytes, file.from.clone()))
                    .collect(),
                bytes: packing.bytes(),
                notes: packing.notes().to_vec(),
                has_findings: packing.has_findings(),
            })
        });
        self.listing = Some((project, job));
    }

    /// Whether there is something to pack.
    fn show_listed(&self, ui: &mut Ui) -> bool {
        let listed = match (&self.listing, &self.listed) {
            (Some(_), _) | (None, None) => {
                note(ui, "Looking at the files ...");
                return false;
            }
            (None, Some((_, Err(problem)))) => {
                warning(ui, &sentence(problem));
                return false;
            }
            (None, Some((_, Ok(listed)))) => listed,
        };
        let count = match listed.files.len() {
            1 => "1 file".to_owned(),
            count => format!("{count} files"),
        };
        note(
            ui,
            &format!(
                "{count} and the project, {} together.",
                bytes_text(listed.bytes)
            ),
        );
        // Where they come from is in sight without asking: a project of somebody else can name any file of this computer.
        let folders = folders_of(&listed.files);
        for (folder, count) in folders.iter().take(MOST_FOLDERS) {
            let files = match count {
                1 => "1 file".to_owned(),
                count => format!("{count} files"),
            };
            note(ui, &format!("From {}: {files}", folder.display()));
        }
        if folders.len() > MOST_FOLDERS {
            let more = folders.len() - MOST_FOLDERS;
            note(
                ui,
                &format!("And from {more} more folders, in the list below."),
            );
        }
        egui::CollapsingHeader::new("Files")
            .id_salt("files of the pack")
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("files of the pack")
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for (name, bytes, from) in &listed.files {
                            let text = format!("{name}, {}", bytes_text(*bytes));
                            let label = egui::Label::new(egui::RichText::new(text).small());
                            ui.add(label.truncate())
                                .on_hover_text(format!("From {}", from.display()));
                        }
                    });
            });
        for text in &listed.notes {
            warning(ui, &sentence(text));
        }
        true
    }

    #[cfg(test)]
    pub fn is_quiet(&self) -> bool {
        self.listing.is_none() && self.making.is_none()
    }

    /// Keeps the pack from being done before it is stopped.
    #[cfg(test)]
    pub fn hold(&self) {
        self.making.as_ref().unwrap().0.hold();
    }

    #[cfg(test)]
    pub fn set_zip(&mut self, as_zip: bool) {
        self.as_zip = as_zip;
    }
}

/// So many of the folders that the files come from are named above their list.
const MOST_FOLDERS: usize = 6;

/// The folders that files come from, with how many of each, those with the most first.
fn folders_of(files: &[(String, u64, PathBuf)]) -> Vec<(PathBuf, usize)> {
    let mut folders: Vec<(PathBuf, usize)> = Vec::new();
    for (_, _, from) in files {
        let folder = from.parent().unwrap_or(from).to_owned();
        match folders.iter_mut().find(|(known, _)| *known == folder) {
            Some((_, count)) => *count += 1,
            None => folders.push((folder, 1)),
        }
    }
    folders.sort_by(|one, other| other.1.cmp(&one.1).then_with(|| one.0.cmp(&other.0)));
    folders
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).chain(['.']).collect()
}

/// The name of a zip file, and whether it may replace one: only when the dialog asked about this very name.
fn zip_name(chosen: PathBuf) -> (PathBuf, bool) {
    let is_zip = (chosen.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("zip"));
    match is_zip {
        true => (chosen, true),
        false => {
            let mut name = chosen.into_os_string();
            name.push(".zip");
            (name.into(), false)
        }
    }
}

/// The name of a folder: with the ending of a zip file, it would become one.
fn folder_name(chosen: PathBuf) -> PathBuf {
    let is_zip = (chosen.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("zip"));
    match is_zip {
        true => chosen.with_extension(""),
        false => chosen,
    }
}

impl App {
    /// The map as it is packed. Where it is looked at does not change what goes in.
    fn packed_project(&self) -> Project {
        let mut project = self.current_project();
        project.view = None;
        project.scene = None;
        project.views = Default::default();
        project
    }

    pub(super) fn show_packing(&mut self, ui: &mut Ui) {
        note(
            ui,
            "Copies the project, the files of all its layers, and the findings with their photos to one place, \
             to hand to somebody else. Nothing is changed where it lies.",
        );
        let making = self.packing.making.is_some();
        if !making {
            let project = self.packed_project();
            self.packing.follow(ui.ctx(), project);
        }
        let is_possible = self.packing.show_listed(ui);
        if let Some(lacking) = self.lacking_edits("Packs") {
            warning(ui, &lacking);
        }
        ui.separator();
        let hint = "One file to send, which is opened by unpacking it. It is not made smaller: rasters and photos are packed already";
        ui.checkbox(&mut self.packing.as_zip, "As one zip file")
            .on_hover_text(hint);
        let has_findings =
            matches!(&self.packing.listed, Some((_, Ok(listed))) if listed.has_findings);
        let mut with_report = has_findings && !self.packing.without_report;
        let tick = egui::Checkbox::new(&mut with_report, "With the report");
        let tick = ui.add_enabled(has_findings, tick);
        let hint = match has_findings {
            true => {
                "The report of the findings and their table, for who has no Geotiffy, as the section Report of the panel Findings sets them"
            }
            false => "The map has no findings",
        };
        if tick
            .on_hover_text(hint)
            .on_disabled_hover_text(hint)
            .changed()
        {
            self.packing.without_report = !with_report;
        }
        let button = egui::Button::new("Pack to share");
        let button = ui.add_enabled(is_possible && !making, button);
        name(&button, "Pack the map to share");
        if button.clicked() {
            self.packing.is_asked = true;
        }
        let Some((progress, _)) = &self.packing.making else {
            return;
        };
        ui.horizontal(|ui| {
            let stop = egui::Button::new("Stop").small();
            let stop = ui.add_enabled(!progress.is_stopping(), stop);
            name(&stop, "Stop packing");
            if stop.clicked() {
                progress.stop();
            }
            ui.add(egui::ProgressBar::new(progress.done()).show_percentage());
        });
    }

    /// Asks where to write the pack once the button was pressed.
    pub(super) fn ask_for_pack(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        if !std::mem::take(&mut self.packing.is_asked) {
            return;
        }
        let project = self.project.as_ref().and_then(|it| it.file.file_stem());
        let stem = project.map_or("map".into(), |stem| stem.to_string_lossy().into_owned());
        let as_zip = self.packing.as_zip;
        let mut dialog = rfd::FileDialog::new();
        dialog = match as_zip {
            true => dialog
                .set_file_name(format!("{stem} to share.zip"))
                .add_filter("Zip files", &["zip"]),
            false => dialog.set_file_name(format!("{stem} to share")),
        };
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let title = match as_zip {
            true => "Save the pack",
            false => "Name a new folder for the pack",
        };
        let folders = self.folders.clone();
        self.pack(context, move || {
            open_dialog::ask_where_to_save(dialog, title, &folders)
        });
    }

    /// `ask` finds out where to write, in the thread that does the work.
    pub(super) fn pack(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        // What was typed last is in the file of findings before it is copied.
        self.findings.save_now();
        let project = self.current_project();
        let as_zip = self.packing.as_zip;
        let reported: Option<Reported> = (self.packing.takes_report())
            .then(|| self.findings.report_asked())
            .flatten()
            .map(|(title, per_page)| (title, per_page, self.picture_under_findings()));
        let progress = Progress::default();
        let shown = progress.clone();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            let (result, overwrite) = match as_zip {
                true => zip_name(chosen),
                false => (folder_name(chosen), false),
            };
            let packing = project.packing().map_err(|error| error.to_string())?;
            // Without its picture the map of the report shows the findings on white, which is better than no pack.
            let under = (reported.as_ref())
                .and_then(|(_, _, under)| under.as_ref())
                .and_then(|file| file.open().ok());
            let report = reported.as_ref().map(|(title, per_page, _)| PackReport {
                title,
                per_page: *per_page,
                under: under.as_ref().map(|(_, raster)| raster),
            });
            let on_progress = &mut |done| shown.report(done);
            match packing.save(&result, report.as_ref(), overwrite, on_progress) {
                Ok(packed) => Ok(Some((result, packed))),
                Err(error) if error.is_cancelled() => Ok(None),
                Err(error) => Err(error.to_string()),
            }
        });
        self.packing.making = Some((progress, job));
    }

    pub(super) fn receive_pack(&mut self) {
        let Some((_, job)) = &self.packing.making else {
            return;
        };
        let Some(outcome) = job.result() else {
            return;
        };
        self.packing.making = None;
        let message = match outcome {
            None => "The map could not be packed.".to_owned(),
            Some(Ok(None)) => return,
            Some(Err(problem)) => sentence(&problem),
            Some(Ok(Some((file, packed)))) => format!(
                "Packed {} files, {} together, in {}. Open {} there to see the map.",
                packed.files,
                bytes_text(packed.bytes),
                file.display(),
                packed.project
            ),
        };
        self.messages.push(message);
    }
}
