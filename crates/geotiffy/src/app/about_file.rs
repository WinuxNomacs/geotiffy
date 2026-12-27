//! "About this file" in the menu of a raster layer: what `geotiffy info` says about it, and how it was made when it says.

use crate::app::keyboard::Following;
use eframe::egui::{self, Id};
use geotiffy_core::{LayerData, LayerId, MadeBy, Raster, RasterInfo};

use super::App;

pub struct AboutFile {
    name: String,
    /// What the file says about itself, by label, as `geotiffy info` puts it.
    lines: Vec<(String, String)>,
    made_by: Option<MadeBy>,
    /// Why the record could not be read, when the file cannot be opened now.
    problem: Option<String>,
}

impl AboutFile {
    pub fn of(name: &str, info: &RasterInfo) -> Self {
        let opened = Raster::open_layer(&info.path, info.layer.as_deref());
        let (made_by, problem) = match opened {
            Ok(raster) => (raster.made_by(), None),
            Err(error) => (None, Some(error.to_string())),
        };
        AboutFile {
            name: name.to_owned(),
            lines: lines_of(info),
            made_by,
            problem,
        }
    }
}

fn lines_of(info: &RasterInfo) -> Vec<(String, String)> {
    let mut lines = vec![
        ("File".to_owned(), info.path.display().to_string()),
        ("Kind".to_owned(), info.format.to_owned()),
        (
            "Size".to_owned(),
            format!(
                "{} x {} pixels, {} bytes",
                info.width, info.height, info.file_size
            ),
        ),
        (
            "Compression".to_owned(),
            info.compression.clone().unwrap_or_else(|| "none".into()),
        ),
        (
            "CRS".to_owned(),
            match &info.crs {
                Some(crs) => match crs.epsg {
                    Some(code) => format!("{} (EPSG:{code})", crs.name),
                    None => crs.name.clone(),
                },
                None => "none".to_owned(),
            },
        ),
    ];
    for (index, band) in info.bands.iter().enumerate() {
        let mut value = band.data_type.clone();
        if let Some(nodata) = band.nodata {
            value += &format!(", nodata {nodata}");
        }
        if let Some(unit) = &band.unit {
            value += &format!(", in {unit}");
        }
        if let Some(name) = &band.name {
            value += &format!(", named {name}");
        }
        if info.opacity_band == Some(index + 1) {
            value += ", opacity";
        }
        lines.push((format!("Band {}", index + 1), value));
    }
    if info.has_mask {
        lines.push(("Mask".to_owned(), "marks pixels without data".to_owned()));
    }
    lines
}

/// One step of the record, and those before it inside, each a section that opens.
fn show_step(ui: &mut egui::Ui, made: &MadeBy, depth: usize) {
    ui.label(format!(
        "{} {}, {}, on {}",
        made.program, made.version, made.tool, made.date
    ));
    egui::Grid::new(("settings of step", depth))
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for setting in &made.settings {
                ui.label(&setting.name);
                ui.add(egui::Label::new(&setting.value).wrap());
                ui.end_row();
            }
        });
    for (index, read) in made.read.iter().enumerate() {
        match &read.made_by {
            Some(before) => {
                let header = format!("Read {}, made by {}", read.name, before.tool);
                egui::CollapsingHeader::new(header)
                    .id_salt(("step read", depth, index))
                    .show(ui, |ui| show_step(ui, before, depth + 1));
            }
            None => {
                ui.label(format!("Read {}", read.name));
            }
        }
    }
    if made.more_read > 0 {
        ui.label(format!("and {} more files", made.more_read));
    }
    if made.cut {
        ui.label("Older steps were left out, to keep the record short.");
    }
}

impl App {
    pub(super) fn open_about_file(&mut self, layer: LayerId) {
        let Some(layer) = self.map.layer(layer) else {
            return;
        };
        if let LayerData::Raster(raster) = &layer.data {
            self.about_file = Some(AboutFile::of(&layer.name, &raster.info));
        }
    }

    pub(super) fn show_about_file(&mut self, context: &egui::Context) {
        let Some(about) = &self.about_file else {
            return;
        };
        let modal = egui::Modal::new(Id::unique("about this file")).show(context, |ui| {
            let room = context.content_rect().size();
            ui.set_width((room.x - 60.0).min(600.0));
            ui.heading(format!("About {}", about.name));
            egui::ScrollArea::vertical()
                .max_height((room.y - 200.0).max(120.0))
                .show_following(ui, |ui| {
                    egui::Grid::new("about this file")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            for (label, value) in &about.lines {
                                ui.label(label);
                                ui.add(egui::Label::new(value).wrap());
                                ui.end_row();
                            }
                        });
                    ui.add_space(8.0);
                    ui.strong("How it was made");
                    match (&about.made_by, &about.problem) {
                        (Some(made), _) => show_step(ui, made, 0),
                        (None, Some(problem)) => {
                            ui.label(format!("The file cannot be read now: {problem}"));
                        }
                        (None, None) => {
                            ui.label("The file does not say. Geotiffy records it when \"Record how files are made\" is on in the settings, under \"File\".");
                        }
                    }
                });
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                ui.close();
            }
        });
        if modal.should_close() {
            self.about_file = None;
        }
    }
}
