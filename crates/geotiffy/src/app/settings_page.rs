//! "Settings" in the menu "File": what is each user's own, kept on this computer with the rest that the window remembers.
//! Where it opens from and what else it holds are for the review of the whole interface.

use eframe::egui::{self, Id};

use super::App;

/// What the switch does, in a few words.
pub const RECORD_HINT: &str = "The files that the tools write say how they were made: the tool, its settings, the date and the names of the files read, without their folders. \"About this file\" in the menu of a layer shows it. The names travel with the file, so it is off unless turned on.";

impl App {
    pub(super) fn show_settings_page(&mut self, context: &egui::Context) {
        if !self.settings_page {
            return;
        }
        let modal = egui::Modal::new(Id::unique("settings page")).show(context, |ui| {
            let room = context.content_rect().size();
            ui.set_width((room.x - 60.0).min(440.0));
            ui.heading("Settings");
            ui.label("Your own, kept on this computer.");
            ui.add_space(8.0);
            ui.strong("Files");
            if ui
                .checkbox(&mut self.record, "Record how files are made")
                .on_hover_text(RECORD_HINT)
                .changed()
            {
                self.editing.record = self.record;
            }
            ui.add(egui::Label::new(egui::RichText::new(RECORD_HINT).small()).wrap());
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                ui.close();
            }
        });
        if modal.should_close() {
            self.settings_page = false;
        }
    }
}
