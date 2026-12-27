//! "Settings" in the menu "File": what is each user's own, kept on this computer with the rest that the window remembers.

use eframe::egui::{self, Id, Key, Modifiers, ThemePreference, Ui};

use geotiffy_core::Measures;

use super::App;
use super::background;
use super::canvas::shortcut;
use super::keyboard::Following;
use super::styling::choice;

/// What the switch does, in a few words.
pub const RECORD_HINT: &str = "The files that the tools write say how they were made: the tool, its settings, the date and the names of the files read, without their folders. \"About this file\" in the menu of a layer shows it. The names travel with the file, so it is off unless turned on.";

/// Of text and buttons, in percent.
const SIZES: [u32; 8] = [80, 90, 100, 110, 125, 150, 175, 200];

fn units_name(measures: Measures) -> &'static str {
    match measures {
        Measures::Metric => "Metric",
        Measures::Us => "United States",
    }
}

fn units_about(measures: Measures) -> &'static str {
    match measures {
        Measures::Metric => {
            "Lengths, areas, volumes and weights that Geotiffy works out are in metres, hectares, cubic metres and tonnes. The heights that a file holds stay in its own unit."
        }
        Measures::Us => {
            "Lengths, areas, volumes and weights that Geotiffy works out are in feet, acres, cubic yards and tons. A foot is the international one, 0.3048 m, and a ton is 2000 pounds. The heights that a file holds stay in its own unit."
        }
    }
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(8.0);
    ui.strong(title);
}

/// What the setting above does.
fn about(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).small()).wrap());
}

fn theme_name(theme: ThemePreference) -> &'static str {
    match theme {
        ThemePreference::System => "As the system",
        ThemePreference::Light => "Light",
        ThemePreference::Dark => "Dark",
    }
}

/// egui keeps both choices itself, since its keys change the size too.
fn show_look(ui: &mut Ui) {
    let context = ui.ctx().clone();
    let theme = context.options(|options| options.theme_preference);
    choice(ui, "Theme:", theme_name(theme), |ui| {
        for one in [
            ThemePreference::System,
            ThemePreference::Light,
            ThemePreference::Dark,
        ] {
            if ui.selectable_label(one == theme, theme_name(one)).clicked() {
                context.set_theme(one);
            }
        }
    });
    let percent = |factor: f32| (factor * 100.0).round() as u32;
    let size = percent(context.zoom_factor());
    choice(ui, "Size:", &format!("{size} %"), |ui| {
        for one in SIZES {
            let entry = ui.selectable_label(one == size, format!("{one} %"));
            if entry.clicked() {
                context.set_zoom_factor(one as f32 / 100.0);
            }
        }
    });
    let keys = |key| shortcut(&context, Modifiers::COMMAND, key);
    about(
        ui,
        &format!(
            "The size of text and buttons. {} and {} change it too, and {} takes it back to 100 %.",
            keys(Key::Plus),
            keys(Key::Minus),
            keys(Key::Num0)
        ),
    );
}

impl App {
    pub(super) fn show_settings_page(&mut self, context: &egui::Context) {
        if !self.settings_page {
            return;
        }
        let modal = egui::Modal::new(Id::unique("settings page")).show(context, |ui| {
            let room = context.content_rect().size();
            ui.set_width((room.x - 60.0).min(440.0));
            let whole = egui::ScrollArea::vertical().max_height(room.y - 60.0);
            whole.show_following(ui, |ui| self.show_settings(ui));
        });
        if modal.should_close() {
            self.settings_page = false;
        }
    }

    fn show_settings(&mut self, ui: &mut Ui) {
        ui.heading("Settings");
        ui.label("Your own, kept on this computer.");
        section(ui, "Units");
        let measures = self.measures();
        choice(ui, "Units:", units_name(measures), |ui| {
            for one in Measures::ALL {
                let entry = ui.selectable_label(one == measures, units_name(one));
                // Also those of the country, which then stay when the country changes.
                if entry.clicked() {
                    self.units = Some(one);
                }
            }
        });
        about(ui, units_about(measures));
        section(ui, "Look");
        show_look(ui);
        section(ui, "Files");
        if ui
            .checkbox(&mut self.record, "Record how files are made")
            .on_hover_text(RECORD_HINT)
            .changed()
        {
            self.editing.record = self.record;
        }
        about(ui, RECORD_HINT);
        section(ui, "Map");
        background::choose_in_list(ui, &mut self.background);
        about(ui, background::ABOUT);
        ui.add_space(8.0);
        if ui.button("Close").clicked() {
            ui.close();
        }
    }
}
