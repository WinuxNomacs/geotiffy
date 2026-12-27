//! The bar below the map: where the pointer is, how large the map is shown, and in which coordinate system.

use eframe::egui::{self, Align, Layout, TextStyle, Ui, vec2};
use geotiffy_core::{Crs, Ruler};

use super::layers::Action;
use super::panels::name;
use super::view::View;

pub const HEIGHT: f32 = 24.0;

pub struct Status<'a> {
    /// The place under the pointer.
    pub pointer: Option<(f64, f64)>,
    /// Of the place under the pointer, in the 3D view.
    pub height: Option<f64>,
    pub view: Option<View>,
    pub crs: Option<&'a Crs>,
    pub ruler: Option<&'a Ruler>,
    pub scale: Option<f64>,
}

impl Status<'_> {
    pub fn show(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let Some(view) = self.view else {
            return;
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let crs = self.crs.map_or("no coordinate system", |crs| &crs.name);
            // A long name leaves room for the place under the pointer.
            let room = vec2(ui.available_width() * 0.5, ui.available_height());
            let button = egui::Button::new(crs).small().truncate();
            let layout = Layout::right_to_left(Align::Center);
            let button = ui
                .allocate_ui_with_layout(room, layout, |ui| ui.add(button))
                .inner
                .on_hover_text("The coordinate system of the map. Click to choose another.");
            name(&button, "Coordinate system of the map");
            if button.clicked() {
                actions.push(Action::ChooseCrs);
            }
            if let Some(scale) = self.scale {
                ui.separator();
                ui.label(format!("1:{}", three_digits(scale)))
                    .on_hover_text(
                        "In the middle of the map, on a screen with 96 pixels to an inch",
                    );
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let Some(place) = self.pointer else {
                    return;
                };
                let degrees = self.ruler.and_then(|ruler| ruler.longitude_latitude(place));
                // A map in degrees shows the same numbers twice.
                let texts = [
                    (degrees != Some(place)).then(|| place_text(place, view.scale)),
                    degrees.map(degrees_text),
                    self.height.map(|height| format!("height {height:.2}")),
                ];
                let mut is_first = true;
                for text in texts.into_iter().flatten() {
                    let font = TextStyle::Body.resolve(ui.style());
                    let ink = ui.visuals().text_color();
                    let width = ui
                        .painter()
                        .layout_no_wrap(text.clone(), font, ink)
                        .size()
                        .x;
                    // What has no room is left out, so that nothing lies over the scale.
                    if width + 16.0 > ui.available_width() {
                        break;
                    }
                    if !std::mem::take(&mut is_first) {
                        ui.separator();
                    }
                    ui.label(text);
                }
            });
        });
    }
}

/// With as many decimals as a point of the window can tell apart.
pub fn place_text((x, y): (f64, f64), scale: f64) -> String {
    let decimals = (-scale.log10()).ceil().clamp(0.0, 9.0) as usize;
    format!("{x:.decimals$}, {y:.decimals$}")
}

pub fn degrees_text((longitude, latitude): (f64, f64)) -> String {
    let east = if longitude < 0.0 { "W" } else { "E" };
    let north = if latitude < 0.0 { "S" } else { "N" };
    format!(
        "{:.6}° {north}, {:.6}° {east}",
        latitude.abs(),
        longitude.abs()
    )
}

pub fn three_digits(value: f64) -> String {
    let step = 10_f64.powf(value.log10().floor() - 2.0).max(1.0);
    format!("{:.0}", (value / step).round() * step)
}

pub use geotiffy_core::number_text;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_have_the_decimals_that_the_map_can_show() {
        assert_eq!(place_text((500_123.456, -10.04), 10.0), "500123, -10");
        assert_eq!(place_text((500_123.456, -10.04), 0.3), "500123.5, -10.0");
        assert_eq!(degrees_text((-3.5, 45.25)), "45.250000° N, 3.500000° W");
    }

    #[test]
    fn scales_are_rounded_to_three_digits() {
        assert_eq!(three_digits(25_123.0), "25100");
        assert_eq!(three_digits(37.4), "37");
    }
}
