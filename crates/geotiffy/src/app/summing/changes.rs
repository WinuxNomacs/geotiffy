//! What the tool "Cut and fill" and the job "Compare two surveys" share. Both use the same fields, so that they give the same
//! numbers.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::{self, Ui};
use geotiffy_core::{ChangeReport, Crs, CutAndFill, Measures, Shift, height_ratio};

use super::super::layers::{Action, note, warning};
use super::super::making::sized_field;
use super::super::saving::Reporting;
use super::super::sizes::{self, volume_text};
use super::super::sources::Candidate;
use super::piles::Within;
use super::{
    Found, Inside, Kind, Shapes, Subject, Summing, Surveys, called, choose_names,
    show_change_button, unless_stopped,
};

/// Two surveys that are compared, and the areas that get numbers of their own. The report is made from it.
#[derive(PartialEq)]
pub struct Compared {
    pub surveys: Surveys,
    pub shapes: Option<Shapes>,
    name: String,
}

impl Reporting for Compared {
    fn name(&self) -> &str {
        &self.name
    }

    fn write(&self, file: &Path, measures: Measures, overwrite: bool) -> Result<(), String> {
        let Surveys {
            after,
            band,
            before,
            before_band,
            ignore_below,
            ..
        } = &self.surveys;
        let outlines = self.shapes.clone().map(Shapes::outlines).transpose()?;
        let (_in_use, later) = after.file.open()?;
        let (_also_in_use, earlier) = before.file.open()?;
        let asked = ChangeReport {
            units: Some(measures),
            band: *band,
            before: &earlier,
            before_band: *before_band,
            ignore_below: *ignore_below,
            outlines: outlines.as_ref(),
        };
        let going_on = &mut |_| std::ops::ControlFlow::Continue(());
        let report = later.change_report(&asked, going_on);
        let report = report.map_err(|error| error.to_string())?;
        let mut sources = vec![after.file.path(), before.file.path()];
        sources.extend(self.shapes.as_ref().and_then(Shapes::file));
        (report.save(file, &sources, overwrite)).map_err(|error| error.to_string())
    }
}

/// What was found of a change.
pub struct Change<'a> {
    totals: &'a CutAndFill,
    ratio: f64,
    within: &'a [(String, CutAndFill)],
    compared: &'a Arc<Compared>,
}

impl Summing {
    /// "Ignore changes smaller than:"
    pub fn show_ignored(&mut self, ui: &mut Ui, after: Subject) {
        let differences = after.differences(sizes::measures(ui.ctx()));
        self.ignore_below.show_in(differences.shown);
        let hint = "Changes of the height by less than this, up or down, count as none. Empty ignores nothing";
        sized_field(
            ui,
            "Ignore changes smaller than:",
            &mut self.ignore_below,
            "0",
            hint,
        );
    }

    /// The two surveys with what is ignored, or what is missing.
    pub fn surveys(&self, after: Subject, before: Subject) -> Result<Surveys, &'static str> {
        let in_metres = after.raster.info.crs.is_some();
        let ignore_below = match self.ignore_below.is_empty() {
            true => Some(0.0),
            false => (self.ignore_below.of_file(after.unit(), in_metres)).filter(|it| *it >= 0.0),
        };
        let ignore_below = ignore_below
            .ok_or("The changes to ignore are those smaller than a number, 0 or more")?;
        Ok(Surveys {
            after: after.raster.source.clone(),
            band: after.band,
            before: before.raster.source.clone(),
            before_band: before.band,
            ignore_below,
            unit: after.unit().map(str::to_owned),
            heights: ([after, before].iter())
                .filter_map(|it| Some(format!("{}: {}", it.raster.name, it.about_heights()?)))
                .collect(),
            names: (
                after.about(Kind::CutAndFill).name,
                before.about(Kind::CutAndFill).name,
            ),
            called: called(after.raster.name, before.raster.name),
        })
    }

    /// The earlier survey, with its band.
    pub fn before<'a, 'b>(&mut self, raster: &'a Candidate<'b>) -> Subject<'a, 'b> {
        self.other.layer = Some(raster.layer());
        Subject {
            raster,
            band: self.other.band(raster),
        }
    }

    pub fn choose_before_band(&mut self, ui: &mut Ui, label: &str, raster: &Candidate) {
        self.other.choose_band(ui, label, raster);
    }

    /// Which areas get numbers of their own, when any do.
    pub fn divide_change(&mut self, within: Option<Within>) {
        self.change = match within {
            None => Inside::Nowhere,
            Some(Within::Layer) => Inside::LayerPolygons,
            Some(Within::Drawn) => Inside::Outline,
        };
    }

    /// "Names:", for the polygons of a layer.
    pub fn choose_area_names(&mut self, ui: &mut Ui) {
        if let Some(polygons) = self.polygons.of_layer() {
            choose_names(ui, &mut self.names, &polygons.columns);
        }
    }

    /// What the change is to be measured of now, or what is missing for that.
    pub fn change_wanted(
        &self,
        after: Subject,
        before: Subject,
        map: Option<&Crs>,
    ) -> Result<Compared, &'static str> {
        let surveys = self.surveys(after, before)?;
        let shapes = match self.change {
            Inside::Nowhere => None,
            inside => Some(self.shapes(inside, map).ok_or("Choose the areas first")?),
        };
        Ok(Compared {
            name: format!("{}-change.html", surveys.names.0),
            surveys,
            shapes,
        })
    }

    /// The change, when it is that of what is wanted now.
    pub fn change_measured(&self, wanted: &Compared) -> Option<Change<'_>> {
        match self.found.as_ref()? {
            (
                _,
                Found::CutAndFill {
                    totals,
                    ratio,
                    within,
                    compared,
                    ..
                },
            ) if **compared == *wanted => Some(Change {
                totals,
                ratio: *ratio,
                within,
                compared,
            }),
            _ => None,
        }
    }

    /// What was ignored, in a few words.
    pub fn change_measured_from(&self, measures: Measures, after: Subject) -> String {
        match self.ignore_below.is_empty() {
            true => "Nothing is ignored".to_owned(),
            false => format!(
                "Changes smaller than {}",
                self.ignore_below.text_in(after.differences(measures).shown)
            ),
        }
    }

    /// The button "Measure". Returns whether it was pressed.
    pub fn show_change_start(&self, ui: &mut Ui, missing: Option<&str>) -> bool {
        self.start_button(ui, Kind::CutAndFill, missing)
    }

    pub fn show_change_progress(&self, ui: &mut Ui) {
        self.show_progress(ui, Kind::CutAndFill);
    }

    pub fn measure_change(
        &mut self,
        context: &egui::Context,
        after: Subject,
        before: Subject,
        map: Option<&Crs>,
    ) {
        let Ok(compared) = self.change_wanted(after, before, map) else {
            return;
        };
        self.areas.stop();
        let mut about = compared.surveys.about();
        about.is_drawn = self.change == Inside::Outline;
        about.polygons = self.polygons_of(self.change);
        let (open_after, open_before) = (after.opener(), before.opener());
        self.start(context, about, move |progress| {
            let Surveys {
                band,
                before_band,
                ignore_below,
                ..
            } = compared.surveys;
            let outlines = compared.shapes.clone().map(Shapes::outlines).transpose()?;
            let (_in_use, after) = open_after()?;
            let (_also_in_use, before) = open_before()?;
            // Surveys that do not line up cannot say how they are shifted.
            let shift = after
                .find_shift(band, &before, before_band, None, &mut |done| {
                    progress.report(done * 0.2)
                })
                .ok()
                .filter(Shift::matters);
            let ratio = height_ratio(&after, band, &before, before_band);
            let ratio = ratio.map_err(|error| error.to_string())?;
            let share = if outlines.is_some() { 0.4 } else { 0.8 };
            let totals =
                after.cut_and_fill(band, &before, before_band, ignore_below, &mut |done| {
                    progress.report(0.2 + done * share)
                });
            let Some(totals) = unless_stopped(totals)? else {
                return Ok(None);
            };
            let within = match outlines {
                None => Vec::new(),
                Some(outlines) => {
                    let found = after.cut_and_fill_within(
                        band,
                        &before,
                        before_band,
                        ignore_below,
                        &outlines,
                        &mut |done| progress.report(0.6 + done * 0.4),
                    );
                    let Some(found) = unless_stopped(found)? else {
                        return Ok(None);
                    };
                    let names = outlines.list.into_iter().map(|outline| outline.name);
                    names.zip(found).collect()
                }
            };
            Ok(Some(Found::CutAndFill {
                totals,
                shift,
                ratio,
                within,
                compared: Arc::new(compared),
            }))
        });
    }

    /// The change that is shown, for its report.
    #[cfg(test)]
    pub fn compared(&self) -> Option<Arc<Compared>> {
        match self.found.as_ref()? {
            (_, Found::CutAndFill { compared, .. }) => Some(compared.clone()),
            _ => None,
        }
    }
}

/// Cut, fill and net, and the files to hand over.
pub fn show_change(ui: &mut Ui, change: &Change, table: Option<Action>, actions: &mut Vec<Action>) {
    let totals = change.totals;
    let measures = sizes::measures(ui.ctx());
    let cubic = |volume: f64| volume_text(measures, volume, totals.in_metres);
    let text = format!(
        "Cut {}, fill {}, net {}",
        cubic(totals.cut),
        cubic(totals.fill),
        cubic(totals.net())
    );
    ui.add(egui::Label::new(egui::RichText::new(text).strong()).wrap());
    let more = match change.within.is_empty() {
        true => "Cut was taken away, and fill was added. More numbers are in the panel Results.",
        false => "Cut was taken away, and fill was added. Each area is in the panel Results.",
    };
    note(ui, more);
    if totals.cut == 0.0 && totals.fill == 0.0 {
        warning(ui, "Nothing changed by as much as is not ignored.");
    }
    ui.horizontal_wrapped(|ui| {
        let hint =
            "A page to print or send: cut, fill and net, and a picture of where the ground changed";
        let button = ui.button("Save the report").on_hover_text(hint);
        if button.clicked() {
            actions.push(Action::SaveReport(change.compared.clone()));
        }
        let button = ui.button("Save a table");
        if button
            .on_hover_text("A CSV file, which spreadsheets open")
            .clicked()
        {
            actions.extend(table);
        }
    });
    let surveys = &change.compared.surveys;
    show_change_button(ui, totals, change.ratio, surveys, actions);
}
