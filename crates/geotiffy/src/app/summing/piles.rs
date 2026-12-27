//! What the job "Measure stockpiles" needs of the tool "Volume". Both use the same fields, so that they give the same numbers.

use std::sync::Arc;

use eframe::egui::{self, Ui};
use geotiffy_core::{Crs, Measures, Volumes};

use super::super::layers::Action;
use super::super::sizes::{self, volume_text, weight_text};
use super::super::sources::Candidate;
use super::{
    Found, Inside, Kind, Reported, Subject, Summing, choose_names, note_unit, warn_of_gaps,
};

/// The outlines of the piles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Within {
    /// The polygons of the layer that has been chosen.
    Layer,
    Drawn,
}

impl Summing {
    pub fn measure_within(&mut self, within: Within) {
        self.volume = match within {
            Within::Layer => Inside::LayerPolygons,
            Within::Drawn => Inside::Outline,
        };
    }

    /// Takes the names of the piles from the column that is called so.
    pub fn find_names(&mut self) {
        let columns = self.polygons.of_layer().map(|it| &it.columns[..]);
        let named = |column: &&String| column.eq_ignore_ascii_case("name");
        self.names = columns.unwrap_or_default().iter().find(named).cloned();
    }

    /// What the volumes of the piles are to be measured of now, or what is missing for that.
    pub fn piles_wanted(
        &self,
        subject: Subject,
        rasters: &[Candidate],
        map: Option<&Crs>,
    ) -> Result<Reported, &'static str> {
        let shapes = self.shapes(self.volume, map);
        self.wanted(subject, rasters, shapes.ok_or("Choose the piles first")?)
    }

    /// The volumes, when they are those of what is wanted now.
    pub fn piles_measured(&self, wanted: &Reported) -> Option<(&Volumes, &Arc<Reported>)> {
        match self.found.as_ref()? {
            (
                _,
                Found::Volumes {
                    volumes, report, ..
                },
            ) => {
                let report = report.as_ref().filter(|report| ***report == *wanted)?;
                Some((volumes, report))
            }
            _ => None,
        }
    }

    /// The density, and what has a value that is right for most piles. Returns whether to measure now.
    pub fn show_piles_form(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        rasters: &[Candidate],
        missing: Option<&'static str>,
    ) -> bool {
        self.choose_density(ui);
        note_unit(ui, subject);
        egui::CollapsingHeader::new("More").show(ui, |ui| {
            self.choose_base(ui, subject, rasters);
            if self.volume == Inside::LayerPolygons
                && let Some(polygons) = self.polygons.of_layer()
            {
                choose_names(ui, &mut self.names, &polygons.columns);
            }
        });
        self.start_button(ui, Kind::Volume, missing)
    }

    pub fn show_piles_progress(&self, ui: &mut Ui) {
        self.show_progress(ui, Kind::Volume);
    }

    pub fn measure_piles(
        &mut self,
        context: &egui::Context,
        subject: Subject,
        rasters: &[Candidate],
        map: Option<&Crs>,
    ) {
        if let Some(shapes) = self.shapes(self.volume, map) {
            self.measure(context, subject, rasters, Some(shapes));
        }
    }

    /// How they are measured, in a few words.
    pub fn piles_measured_from(&self, measures: Measures) -> String {
        let base = self.against.name();
        match self.density() {
            Ok(Some(_)) => format!("{base}, {}", self.density.text_in(measures.density())),
            _ => base.to_owned(),
        }
    }
}

/// All piles together, and the files to hand over.
pub fn show_piles(
    ui: &mut Ui,
    volumes: &Volumes,
    report: &Arc<Reported>,
    table: Option<Action>,
    actions: &mut Vec<Action>,
) {
    let measures = sizes::measures(ui.ctx());
    let above: f64 = volumes.volumes.iter().map(|it| it.above).sum();
    let count = match volumes.volumes.len() {
        1 => "1 pile".to_owned(),
        count => format!("{count} piles"),
    };
    let mut text = format!(
        "{count}: {}",
        volume_text(measures, above, volumes.in_metres)
    );
    if let Some(density) = report.density.filter(|_| volumes.in_metres) {
        text = format!("{text}, {}", weight_text(measures, above * density));
    }
    ui.add(egui::Label::new(egui::RichText::new(text).strong()).wrap());
    super::note(
        ui,
        "What lies above the base. Each pile is in the panel Results.",
    );
    warn_of_gaps(ui, volumes);
    ui.horizontal_wrapped(|ui| {
        let hint =
            "A page to print or send: each pile with its picture, against every base side by side";
        let button = ui.button("Save the report").on_hover_text(hint);
        if button.clicked() {
            actions.push(Action::SaveReport(report.clone()));
        }
        let button = ui.button("Save a table");
        if button
            .on_hover_text("A CSV file, which spreadsheets open")
            .clicked()
        {
            actions.extend(table);
        }
    });
}
