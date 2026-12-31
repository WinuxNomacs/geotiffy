//! A ring that turns around the pointer while a tool works out what it is to show there, so that a result that is late is
//! not taken for one that is wrong.

use std::time::Duration;

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke, Ui, vec2};

use super::jobs::Progress;
use super::measuring;

/// Work that takes no longer than this shows no ring, which would only flicker.
const SOON: Duration = Duration::from_millis(200);
const SIZE: f32 = 32.0;

/// What a tool is working out for a place on the map.
pub struct Waiting<'a> {
    pub progress: &'a Progress,
    /// Said beside the ring, with how far it is, for work that takes long.
    pub about: Option<&'static str>,
    /// Where the ring turns when the pointer is not over the map.
    pub place: Option<(f64, f64)>,
}

impl Waiting<'_> {
    /// Whether it has taken so long that the ring is shown. Otherwise the window is drawn again when it has.
    pub fn is_late(&self, context: &egui::Context) -> bool {
        let left = SOON.saturating_sub(self.progress.has_taken());
        if !left.is_zero() {
            context.request_repaint_after(left);
        }
        left.is_zero()
    }

    pub fn draw(&self, ui: &Ui, painter: &Painter, window: Rect, at: Pos2) {
        let place = Rect::from_center_size(at, vec2(SIZE, SIZE));
        // Light on dark, so that it can be seen on any map.
        let behind = Stroke::new(6.0, Color32::from_black_alpha(150));
        painter.circle_stroke(at, SIZE / 2.0 - 2.0, behind);
        egui::Spinner::new()
            .color(Color32::WHITE)
            .paint_at(ui, place);
        if let Some(about) = self.about {
            let done = (self.progress.done() * 100.0).floor();
            measuring::draw_beside(
                painter,
                window,
                at + vec2(8.0, 4.0),
                &format!("{about}: {done} %"),
            );
        }
    }
}
