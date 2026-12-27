//! What lies between the limits of what is seen, in the panel "Style": the area there, and for heights what lies above the lower
//! limit and what is missing below the upper one. Measured on another thread once the limits stop moving.

use eframe::egui::{self, Ui};
use geotiffy_core::{Between, LayerId, Measure, Range, RasterInfo};

use super::files::LayerFile;
use super::jobs::{Job, Progress};
use super::layers::{note, warning};
use super::sizes::{self, area_text, volume_text};
use super::sources::conversion;
use super::status::number_text;

/// What is measured: limits as what the values stand for, in a version of the file of a layer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Of {
    layer: LayerId,
    band: usize,
    file: u64,
    limits: Range,
}

type Found = Result<Between, String>;

#[derive(Default)]
pub struct Limits {
    /// What is being measured. The job gives `None` when it was stopped.
    measuring: Option<(Of, Progress, Job<Option<Found>>)>,
    /// What was measured last. It is shown until the next comes.
    found: Option<(Of, Found)>,
}

impl Limits {
    /// What lies between the limits of what is seen, `only`, in a band of a layer, counted from 1. The limits are values as
    /// they are stored, as the style has them.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        layer: LayerId,
        file: Option<&(LayerFile, u64)>,
        info: &RasterInfo,
        band: usize,
        only: Range,
    ) {
        let Some((file, version)) = file else {
            return;
        };
        let (scale, offset) = conversion(info, band);
        let [low, high] = [only.low(), only.high()].map(|value| value * scale + offset);
        let Some(limits) = Range::new(low.min(high), low.max(high)) else {
            return;
        };
        let of = Of {
            layer,
            band,
            file: *version,
            limits,
        };
        // Not while a handle is being dragged, which would start a job for each frame.
        let is_moving = ui.input(|input| input.pointer.any_down());
        let is_found = self.found.as_ref().is_some_and(|(found, _)| *found == of);
        let is_measuring = (self.measuring.as_ref()).is_some_and(|(measured, ..)| *measured == of);
        if !is_found && !is_measuring && !is_moving {
            if let Some((_, progress, _)) = self.measuring.take() {
                progress.stop();
            }
            let progress = Progress::default();
            let (file, shown) = (file.clone(), progress.clone());
            let job = Job::start(ui.ctx(), move || {
                let (_in_use, raster) = match file.open() {
                    Ok(opened) => opened,
                    Err(problem) => return Some(Err(problem)),
                };
                match raster.between(band, limits, &mut |done| shown.report(done)) {
                    Ok(between) => Some(Ok(between)),
                    Err(error) if error.is_cancelled() => None,
                    Err(error) => Some(Err(format!(
                        "What lies between the limits cannot be measured: {error}"
                    ))),
                }
            });
            self.measuring = Some((of, progress, job));
        }
        if let Some((measured, _, job)) = &self.measuring
            && let Some(result) = job.result()
        {
            let measured = *measured;
            match result {
                Some(Some(found)) => self.found = Some((measured, found)),
                Some(None) => {}
                None => {
                    let problem = "Measuring stopped unexpectedly.".to_owned();
                    self.found = Some((measured, Err(problem)));
                }
            }
            self.measuring = None;
        }

        let of_band = |found: &&(Of, Found)| found.0.layer == layer && found.0.band == band;
        let Some((measured, found)) = self.found.as_ref().filter(of_band) else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak("Measuring what lies between them");
            });
            return;
        };
        let is_old = *measured != of;
        let between = match found {
            Ok(between) => between,
            Err(problem) => return warning(ui, problem),
        };
        let about = &info.bands[band - 1];
        let unit = (about.unit.as_deref()).map_or(String::new(), |unit| format!(" {unit}"));
        let measures = sizes::measures(ui.ctx());
        let mut rows = vec![(
            "Area shown:".to_owned(),
            area_text(
                measures,
                Some(Measure {
                    value: between.area,
                    in_metres: between.in_metres,
                }),
            ),
        )];
        // Bytes without a unit are colours or classes rather than heights.
        let is_heights = about.unit.is_some() || about.data_type != "Byte";
        if is_heights && let (Some(above), Some(below)) = (between.above, between.below) {
            let (low, high) = (measured.limits.low(), measured.limits.high());
            rows.push((
                format!("Above {}{unit}:", number_text(low)),
                volume_text(measures, above, between.in_metres),
            ));
            rows.push((
                format!("Below {}{unit}:", number_text(high)),
                volume_text(measures, below, between.in_metres),
            ));
        }
        egui::Grid::new(("between", layer, band))
            .num_columns(2)
            .show(ui, |ui| {
                for (label, value) in rows {
                    ui.label(label);
                    match is_old {
                        true => ui.weak(value),
                        false => ui.label(value),
                    };
                    ui.end_row();
                }
            });
        if let Some(text) = about.about_heights().filter(|_| is_heights) {
            note(ui, &text);
        }
        if is_old {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak("Measuring again");
            });
        }
    }

    /// Whether a measurement is still running, stopped ones too.
    #[cfg(test)]
    pub fn is_measuring(&self) -> bool {
        (self.measuring.as_ref()).is_some_and(|(_, _, job)| !job.is_finished())
    }
}
