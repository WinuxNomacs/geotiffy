//! What the colours of a layer stand for, as the core works it out.

use eframe::egui::{self, Color32, Mesh, Rect, RichText, Sense, Shape, Ui, Vec2, vec2};
use geotiffy_core::{Finish, LegendKey, Ramp, RasterInfo, Style, VectorStyle, raster_key};
pub use geotiffy_core::{class_names, class_spread, number, range_texts as texts, value_name};

/// More colours than this are shown only when the user asks for them.
const MOST_UNASKED: usize = 12;

pub fn show(ui: &mut Ui, info: &RasterInfo, style: &Style) {
    match raster_key(info, style) {
        Some(LegendKey::Note(text)) => {
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        }
        Some(key) => show_key(ui, key),
        None => {}
    }
}

/// What the colours of a layer of points, lines and polygons stand for. Nothing for a layer of one colour.
pub fn show_vector(ui: &mut Ui, style: &VectorStyle) {
    let key = geotiffy_core::vector_key(style, [0; 3]);
    if let LegendKey::Note(text) = &key.key {
        ui.add(egui::Label::new(RichText::new(text).weak().small()).truncate());
        return;
    }
    let Some(by) = key.by else {
        return;
    };
    ui.add(egui::Label::new(RichText::new(by).weak().small()).truncate());
    show_key(ui, key.key);
}

fn show_key(ui: &mut Ui, key: LegendKey) {
    match key {
        LegendKey::Note(text) => {
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        }
        LegendKey::Ramp { colours, ends } => {
            let size = vec2(ui.available_width(), 10.0);
            show_colours(ui, &colours, size);
            let Some((low, high)) = ends else {
                return;
            };
            if low == high {
                ui.small(low);
                return;
            }
            ui.horizontal(|ui| {
                ui.small(low);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(high);
                });
            });
        }
        LegendKey::Swatches {
            entries,
            count,
            one,
            many,
        } => show_entries(ui, one, many, count, entries),
        LegendKey::Palette { entries, count } => {
            let title = match count {
                1 => "1 colour".into(),
                count => format!("{count} colours"),
            };
            egui::CollapsingHeader::new(RichText::new(title).small())
                .id_salt("colours")
                .default_open(count <= MOST_UNASKED)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for ([red, green, blue, _], value) in entries {
                            let (place, _) =
                                ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                            let colour = Color32::from_rgb(red, green, blue);
                            ui.painter().rect_filled(place, 2.0, colour);
                            ui.small(value);
                        }
                    });
                });
        }
        LegendKey::One(_) => {}
    }
}

fn show_entries(ui: &mut Ui, one: &str, many: &str, count: usize, entries: Vec<([u8; 4], String)>) {
    if count == 0 {
        return;
    }
    let is_short = count <= MOST_UNASKED;
    let title = format!("{count} {}", if count == 1 { one } else { many });
    egui::CollapsingHeader::new(RichText::new(title).small())
        // Whether a short list is open says nothing about a long one.
        .id_salt(("entries", is_short))
        .default_open(is_short)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.spacing_mut().interact_size.y = 13.0;
            for (colour, text) in entries {
                ui.horizontal(|ui| {
                    show_colour(ui, colour);
                    ui.add(egui::Label::new(RichText::new(text).small()).truncate());
                });
            }
        });
}

fn show_colour(ui: &mut Ui, [red, green, blue, opacity]: [u8; 4]) {
    let (place, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    let colour = Color32::from_rgba_unmultiplied(red, green, blue, opacity);
    let edge = ui.visuals().widgets.noninteractive.bg_stroke;
    (ui.painter()).rect(place, 2.0, colour, edge, egui::StrokeKind::Inside);
}

/// A strip of colours side by side, the first on the left.
fn show_colours(ui: &mut Ui, colours: &[[u8; 4]], size: Vec2) {
    let (place, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(place) || colours.is_empty() {
        return;
    }
    let mut strip = Mesh::default();
    let width = place.width() / colours.len() as f32;
    for (index, [red, green, blue, _]) in colours.iter().copied().enumerate() {
        let left = place.left() + index as f32 * width;
        let part = Rect::from_x_y_ranges(left..=left + width, place.y_range());
        strip.add_colored_rect(part, Color32::from_rgb(red, green, blue));
    }
    ui.painter().add(Shape::mesh(strip));
}

/// A strip with every colour of a ramp.
pub fn show_ramp(
    ui: &mut Ui,
    ramp: Ramp,
    is_reversed: bool,
    finish: &Finish,
    size: Vec2,
) -> egui::Response {
    let (place, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(place) {
        let mut strip = Mesh::default();
        let width = place.width() / 256.0;
        let mut colours = ramp
            .colours()
            .map(|[red, green, blue]| [red, green, blue, 255]);
        finish.adjust(&mut colours);
        for (index, [red, green, blue, _]) in colours.into_iter().enumerate() {
            let index = if is_reversed { 255 - index } else { index };
            let left = place.left() + index as f32 * width;
            let part = Rect::from_x_y_ranges(left..=left + width, place.y_range());
            strip.add_colored_rect(part, Color32::from_rgb(red, green, blue));
        }
        ui.painter().add(Shape::mesh(strip));
    }
    response
}
