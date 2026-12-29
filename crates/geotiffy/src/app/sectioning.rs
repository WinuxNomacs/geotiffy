//! The tool "Sections across a line": sections square to the line of the profile, across the layers with heights, and the cut
//! and fill between two of them. The engine works them out (`sections.rs` in the core).

use std::sync::Arc;

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Crs, CutFill, LayerId, Measure, PlacedRaster, ProfileValues, Ruler, Sections, SectionsCompared,
};

use super::chart::{self, Line};
use super::files::InUse;
use super::heights::Matching;
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::sizes::{self, length_text, plain_text, volume_text};
use super::sources::{Candidate, Source};
use super::status::number_text;
use super::styling::{choice, labelled};
use super::view::Placing;

/// What the sections are asked for.
#[derive(Clone, PartialEq)]
pub struct Asked {
    pub line: Vec<(f64, f64)>,
    pub map: Option<Crs>,
    /// With their bands, from the top down.
    pub sources: Vec<(Source, usize)>,
    /// On the ground. `None` while the user has not chosen it: then it comes from the length of the line.
    pub every: Option<f64>,
    pub width: Option<f64>,
    /// How many metres one of the unit is in which a distance that is not chosen is a round number. 1 when it is chosen.
    pub round_in: f64,
    /// The earlier surface and the later, by their place in `sources`, when two are compared.
    pub compare: Option<(usize, usize)>,
}

/// The sections, and what they found.
pub struct Found {
    pub asked: Asked,
    /// Of the surfaces, each once, for the tables and the drawing.
    pub names: Vec<String>,
    pub every: f64,
    pub width: f64,
    pub sections: Sections,
    /// For each section, one for each source.
    pub values: Vec<Vec<ProfileValues>>,
    /// The cut and fill from the sections, with that from every pixel between them.
    pub compared: Option<(SectionsCompared, CutFill)>,
}

impl Found {
    /// Draws the sections on the map, or over the ground of the 3D view, the one the chart shows in `colour`.
    pub fn draw(
        &self,
        painter: &egui::Painter,
        (window, placing): (egui::Rect, &Placing),
        chosen: usize,
        colour: egui::Color32,
    ) {
        let halo = egui::Stroke::new(4.0, egui::Color32::from_black_alpha(140));
        let list = &self.sections.list;
        // So many that they would make a block of colour are drawn one in so many.
        let every = list.len().div_ceil(400).max(1);
        for (index, section) in list.iter().enumerate() {
            if index % every != 0 && index != chosen && index + 1 != list.len() {
                continue;
            }
            let (width, ink) = match index == chosen {
                true => (3.0, colour),
                false => (1.5, egui::Color32::WHITE),
            };
            // Up and down with the ground in 3D.
            for piece in placing.path(window, &section.ends()) {
                painter.add(egui::Shape::line(piece.clone(), halo));
                painter.add(egui::Shape::line(piece, egui::Stroke::new(width, ink)));
            }
            if index == chosen
                && let Some(centre) = placing.to_window(window, section.centre)
            {
                painter.circle_filled(centre, 3.0, ink);
            }
        }
    }

    pub fn files(&self) -> Vec<std::path::PathBuf> {
        let files = self.asked.sources.iter();
        files
            .map(|(source, _)| source.file.path().to_owned())
            .collect()
    }

    /// Each place of each section with its heights, to be saved.
    pub fn table(&self) -> Action {
        let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
        Action::SaveTable {
            table: Box::new(self.sections.table(&self.values, &names)),
            name: "sections.csv".into(),
            sources: self.files(),
        }
    }

    /// The cut and fill of each section and between it and the next, to be saved, when two surfaces are compared.
    pub fn areas(&self) -> Option<Action> {
        let (compared, _) = self.compared.as_ref()?;
        Some(Action::SaveTable {
            table: Box::new(compared.table(&self.sections)),
            name: "sections-areas.csv".into(),
            sources: self.files(),
        })
    }
}

/// A round distance near a tenth of the line, and a width twice that: 1, 2 or 5 times a power of ten.
fn round_below(value: f64) -> f64 {
    if !(value.is_finite() && value > 0.0) {
        return 1.0;
    }
    let power = 10_f64.powf(value.log10().floor());
    let steps = [5.0, 2.0, 1.0];
    let step = steps.into_iter().find(|step| step * power <= value);
    step.unwrap_or(1.0) * power
}

/// Works out the sections. `None` when it was stopped.
pub fn work(
    asked: Asked,
    names: Vec<String>,
    progress: &Progress,
) -> Result<Option<Found>, String> {
    let open = |source: &Source| -> Result<(InUse, PlacedRaster), String> {
        let (in_use, raster) = source.file.open()?;
        let placed = PlacedRaster::new(raster, asked.map.as_ref());
        Ok((in_use, placed.map_err(|error| error.to_string())?))
    };
    let opened: Vec<(InUse, PlacedRaster)> = (asked.sources.iter())
        .map(|(source, _)| open(source))
        .collect::<Result<_, _>>()?;
    let step = (opened.iter())
        .map(|(_, raster)| raster.shorter_side())
        .fold(f64::INFINITY, f64::min);
    // As in the window, a map with an incomplete system is flat.
    let ruler = (Ruler::new(asked.map.as_ref()).or_else(|_| Ruler::new(None)))
        .map_err(|error| error.to_string())?;
    let (length, unit) = match ruler.length(&asked.line) {
        Some(length) if length.in_metres => (length.value, asked.round_in),
        Some(length) => (length.value, 1.0),
        None => (0.0, 1.0),
    };
    let usual = || round_below(length / 10.0 / unit) * unit;
    let every = asked.every.unwrap_or_else(usual);
    let width = asked.width.unwrap_or(every * 2.0);
    let failed = |error: geotiffy_core::Error| match error.is_cancelled() {
        true => None,
        false => Some(error.to_string()),
    };
    let sections = Sections::across(&asked.line, &ruler, every, width, step)
        .map_err(|error| error.to_string())?;
    let bands: Vec<(&PlacedRaster, usize)> = (opened.iter().zip(&asked.sources))
        .map(|((_, raster), (_, band))| (raster, *band))
        .collect();
    let share = if asked.compare.is_some() { 0.5 } else { 1.0 };
    let values = sections.values(&bands, &mut |done| progress.report(done * share));
    let values = match values {
        Ok(values) => values,
        Err(error) => return failed(error).map_or(Ok(None), Err),
    };
    let compared = match asked.compare {
        None => None,
        Some((earlier, later)) => {
            let compared = sections.compare(&values, earlier, later);
            let compared = compared.map_err(|error| error.to_string())?;
            let grid = sections.volumes_in_strip(
                (opened[earlier].1.raster(), bands[earlier].1),
                (opened[later].1.raster(), bands[later].1),
                asked.map.as_ref(),
                &mut |done| progress.report(0.5 + done * 0.5),
            );
            match grid {
                Ok(grid) => Some((compared, grid)),
                Err(error) => return failed(error).map_or(Ok(None), Err),
            }
        }
    };
    Ok(Some(Found {
        asked,
        names,
        every,
        width,
        sections,
        values,
        compared,
    }))
}

struct Running {
    asked: Asked,
    progress: Progress,
    job: Job<Result<Option<Found>, String>>,
}

/// The tool, and what it has found.
pub struct Sectioning {
    pub every: Option<f64>,
    width: Option<f64>,
    /// The layer compared against the other, of two.
    earlier: Option<LayerId>,
    matching: Matching,
    running: Option<Running>,
    found: Option<Arc<Found>>,
    problem: Option<String>,
    /// What could not be worked out, so that it is not tried again and again.
    failed: Option<Asked>,
    /// The section that the chart shows, from 0.
    pub chosen: usize,
    /// The work waits, so that a test can stop it.
    #[cfg(test)]
    pub is_held: bool,
}

impl Sectioning {
    pub fn new() -> Self {
        Sectioning {
            every: None,
            width: None,
            earlier: None,
            matching: Matching::default(),
            running: None,
            found: None,
            problem: None,
            failed: None,
            chosen: 0,
            #[cfg(test)]
            is_held: false,
        }
    }

    pub fn found(&self) -> Option<&Arc<Found>> {
        self.found.as_ref()
    }

    pub fn stop(&self) {
        if let Some(running) = &self.running {
            running.progress.stop();
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.running.is_none()
    }

    /// The file of a layer has changed, or the layer is gone.
    pub fn forget(&mut self, layer: LayerId) {
        let is_about = |asked: &Asked| (asked.sources.iter()).any(|(it, _)| it.layer == layer);
        if let Some(running) = self.running.as_ref().filter(|it| is_about(&it.asked)) {
            running.progress.stop();
        }
        self.found.take_if(|found| is_about(&found.asked));
    }

    fn receive(&mut self) {
        let Some(running) = self.running.take() else {
            return;
        };
        match running.job.result() {
            None => self.running = Some(running),
            Some(Some(Ok(Some(found)))) => {
                let count = found.sections.list.len();
                self.chosen = self.chosen.min(count.saturating_sub(1));
                self.found = Some(Arc::new(found));
                self.problem = None;
            }
            // Stopped.
            Some(Some(Ok(None))) => {}
            Some(Some(Err(problem))) => {
                self.failed = Some(running.asked);
                self.problem = Some(problem);
                self.found = None;
            }
            Some(None) => {
                self.failed = Some(running.asked);
                self.problem = Some("This stopped unexpectedly".into());
            }
        }
    }

    /// The panel. `line` is the line of the profile, and `surfaces` the layers chosen for it, from the top down.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        line: Option<&[(f64, f64)]>,
        surfaces: &[&Candidate],
        map: Option<&Crs>,
        actions: &mut Vec<Action>,
    ) {
        self.receive();
        let in_metres = self.found.as_ref().is_none_or(|it| it.sections.in_metres);
        let (unit, size) = match in_metres {
            true => {
                let unit = sizes::measures(ui.ctx()).length();
                (format!(" {}", unit.name), unit.size)
            }
            false => (String::new(), 1.0),
        };
        let shown = self.found.as_ref().map(|it| (it.every, it.width));
        let distance = |ui: &mut Ui, label: &str, value: &mut Option<f64>, other: f64, hint| {
            labelled(ui, label, |ui, label| {
                let mut number = value.unwrap_or(other) / size;
                let drag = egui::DragValue::new(&mut number)
                    .range(0.001..=1e7)
                    .speed(1.0)
                    .suffix(&*unit);
                if ui
                    .add(drag)
                    .labelled_by(label)
                    .on_hover_text(hint)
                    .changed()
                {
                    *value = Some(number * size);
                }
            });
        };
        distance(
            ui,
            "Every:",
            &mut self.every,
            shown.map_or(10.0, |it| it.0),
            "How far apart the sections are along the line, on the ground",
        );
        distance(
            ui,
            "Width:",
            &mut self.width,
            shown.map_or(20.0, |it| it.1),
            "How wide each section is, on the ground, half to each side of the line",
        );
        let compare = match surfaces {
            [upper, _] => {
                let earlier = match self.earlier {
                    Some(layer) if layer == upper.layer() => 0,
                    _ => 1,
                };
                self.matching
                    .warn(ui, surfaces[1 - earlier], surfaces[earlier]);
                let name = surfaces[earlier].name;
                choice(ui, "Earlier:", name, |ui| {
                    for surface in surfaces {
                        let layer = Some(surface.layer());
                        let is_chosen = surfaces[earlier].layer() == surface.layer();
                        if ui.selectable_label(is_chosen, surface.name).clicked() {
                            self.earlier = layer;
                        }
                    }
                });
                let later = surfaces[1 - earlier].name;
                note(
                    ui,
                    &format!("Cut where {later} lies below {}, fill where above.", name),
                );
                Some((earlier, 1 - earlier))
            }
            _ => None,
        };
        let wanted = line.filter(|_| !surfaces.is_empty()).map(|line| Asked {
            line: line.to_vec(),
            map: map.cloned(),
            sources: (surfaces.iter())
                .map(|it| (it.source.clone(), it.band()))
                .collect(),
            every: self.every,
            width: self.width,
            round_in: match self.every {
                Some(_) => 1.0,
                None => sizes::measures(ui.ctx()).length().size,
            },
            compare,
        });
        let is_stopped = wanted.is_some() && self.failed == wanted && self.problem.is_none();
        self.want(ui.ctx(), wanted, names(surfaces));
        if let Some(running) = &self.running {
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(running.progress.done()).desired_width(160.0));
                if ui.button("Stop").clicked() {
                    running.progress.stop();
                    // Not again until something else is asked for.
                    self.failed = Some(running.asked.clone());
                }
            });
        } else if is_stopped {
            ui.horizontal(|ui| {
                ui.weak("Stopped.");
                if ui.button("Cut again").clicked() {
                    self.failed = None;
                }
            });
        }
        if let Some(problem) = &self.problem {
            warning(ui, problem);
        }
        let Some(found) = self.found.clone() else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Save as CSV")
                .on_hover_text("Each place of each section with its heights, in a table that spreadsheets open")
                .clicked()
            {
                actions.push(found.table());
            }
            if found.compared.is_some()
                && ui
                    .button("Save the areas as CSV")
                    .on_hover_text("The cut and fill of each section, and between it and the next")
                    .clicked()
            {
                actions.extend(found.areas());
            }
            if ui
                .button("Save as DXF")
                .on_hover_text("A drawing of the sections, one under the other, for CAD")
                .clicked()
            {
                actions.push(Action::SaveSections(found.clone()));
            }
        });
        show_numbers(ui, &found);
    }

    /// Starts on what is wanted once the work before is done: what changes while it works is worked out after it.
    fn want(&mut self, context: &egui::Context, wanted: Option<Asked>, names: Vec<String>) {
        let Some(wanted) = wanted else {
            self.stop();
            self.found = None;
            self.problem = None;
            return;
        };
        if (self.found.as_ref()).is_some_and(|found| found.asked == wanted)
            || self.failed.as_ref() == Some(&wanted)
        {
            return;
        }
        if let Some(running) = &self.running {
            if running.asked != wanted {
                running.progress.stop();
                context.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        let progress = Progress::default();
        #[cfg(test)]
        if self.is_held {
            progress.hold();
        }
        let reported = progress.clone();
        let asked = wanted.clone();
        self.running = Some(Running {
            asked: wanted,
            progress,
            job: Job::start(context, move || work(asked, names, &reported)),
        });
    }

    /// The chart of the chosen section. Says which place on the map the pointer is at in it.
    pub fn show_chart(&mut self, ui: &mut Ui, rasters: &[Candidate]) -> Option<(f64, f64)> {
        let Some(found) = self.found.clone() else {
            match self.running.is_some() {
                true => _ = ui.spinner(),
                false => _ = ui.weak("Draw a line on the map to see sections across it."),
            }
            return None;
        };
        let count = found.sections.list.len();
        let chosen = self.chosen.min(count - 1);
        let section = &found.sections.list[chosen];
        let measures = sizes::measures(ui.ctx());
        let length = |value: f64| {
            let in_metres = found.sections.in_metres;
            length_text(measures, Some(Measure { value, in_metres }))
        };
        ui.horizontal(|ui| {
            if ui
                .add_enabled(chosen > 0, egui::Button::new("Previous"))
                .clicked()
            {
                self.chosen = chosen - 1;
            }
            if (ui.add_enabled(chosen + 1 < count, egui::Button::new("Next"))).clicked() {
                self.chosen = chosen + 1;
            }
            ui.label(format!(
                "Section {} of {count}, {} along the line",
                chosen + 1,
                length(section.along)
            ));
            if let Some((compared, _)) = &found.compared {
                let area = &compared.areas[chosen];
                let (unit, _) = measures.of_results(compared.in_metres);
                let square = |value: f64| format!("{:.2} {}", unit.of(value), unit.name);
                ui.weak(format!(
                    "cut {}, fill {}",
                    square(area.cut),
                    square(area.fill)
                ));
            }
        });
        let name_of = |source: &Source| {
            let raster = rasters.iter().find(|it| it.layer() == source.layer);
            raster.map_or("", |it| it.name)
        };
        let lines: Vec<Line> = (found.asked.sources.iter().zip(&found.values[chosen]))
            .enumerate()
            .map(|(index, ((source, _), values))| Line {
                name: name_of(source),
                colour: index,
                unit: values.unit.as_deref(),
                values: &values.values,
            })
            .collect();
        let names: Vec<&str> = lines.iter().map(|line| line.name).collect();
        let describe = format!("Section {} of {}", chosen + 1, names.join(", "));
        chart::show_profile(ui, &section.across, -section.half, &lines, None, &describe)
    }
}

/// The names of the surfaces, each once: two layers can have the same.
fn names(surfaces: &[&Candidate]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for surface in surfaces {
        let name = surface.name;
        let mut unique = name.to_owned();
        let mut number = 2;
        while names.contains(&unique) {
            unique = format!("{name}_{number}");
            number += 1;
        }
        names.push(unique);
    }
    names
}

fn show_numbers(ui: &mut Ui, found: &Found) {
    let sections = &found.sections;
    let measures = sizes::measures(ui.ctx());
    let length = |value: f64| {
        let in_metres = sections.in_metres;
        length_text(measures, Some(Measure { value, in_metres }))
    };
    // As they were typed.
    let unit = measures.length();
    let chosen = |value: f64| match sections.in_metres {
        true => format!("{} {}", plain_text(unit.of(value)), unit.name),
        false => format!("{} units of the map", number_text(value)),
    };
    note(
        ui,
        &format!(
            "{} sections {} apart and {} wide, along a line {} long.",
            sections.list.len(),
            chosen(found.every),
            chosen(found.width),
            length(sections.length)
        ),
    );
    if !sections.crossing.is_empty() {
        let mut pairs: Vec<String> = (sections.crossing.iter().take(4))
            .map(|(one, other)| format!("{} and {}", one + 1, other + 1))
            .collect();
        if sections.crossing.len() > 4 {
            pairs.push(format!("{} more", sections.crossing.len() - 4));
        }
        warning(
            ui,
            &format!(
                "Sections cross each other where the line turns: {}. Make them narrower or further apart.",
                pairs.join(", ")
            ),
        );
    }
    let Some((compared, grid)) = &found.compared else {
        return;
    };
    let cubic = |volume: f64| volume_text(measures, volume, compared.in_metres);
    egui::Grid::new("volumes of the sections")
        .num_columns(3)
        .show(ui, |ui| {
            ui.label("");
            ui.strong("From the sections");
            ui.strong("From every pixel");
            ui.end_row();
            let (total, net) = (&compared.total, compared.total.fill - compared.total.cut);
            for (label, sections, pixels) in [
                ("Cut", total.cut, grid.cut),
                ("Fill", total.fill, grid.fill),
                ("Net", net, grid.fill - grid.cut),
            ] {
                ui.label(label);
                ui.label(cubic(sections));
                ui.label(cubic(pixels));
                ui.end_row();
            }
        });
    note(
        ui,
        "The sections give the volume by average end areas, as in the field. Every pixel of the strip between the first and the last gives the check: where they differ much, place the sections closer.",
    );
}
