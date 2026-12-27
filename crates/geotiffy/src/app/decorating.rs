//! The panel "Decorations": a scale bar, a north arrow, a grid, a title and a note over each flat view of the map, which the
//! project keeps and saved pictures show. The engine places them; this draws what it placed.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Rect, RichText, Shape, Stroke, Ui, vec2,
};
use geotiffy_core::{
    Area, Caption, Crs, DEGREES, Decorations, Decorator, Degrees, Grid, LONGEST_CAPTION, Mark,
    North, NorthArrow, Place, ScaleBar, Sketch, Units,
};

use super::App;
use super::panels::{name, name_field};
use super::sizes;
use super::table::sentence;

/// The decorations of the map, and what the panel keeps besides them.
#[derive(Default)]
pub struct Decorating {
    pub decorations: Decorations,
    /// The settings of those turned off, to turn them on again as they were.
    off: Decorations,
    /// The code of the grid's coordinate system as typed, while "Another" is chosen.
    code_typed: Option<String>,
    /// Whether the system of a code is in degrees, once asked.
    in_degrees: Option<(u32, bool)>,
    decorator: Option<Decorator>,
}

/// The sketch of one view, and what it was made for.
pub struct Decorated {
    area: Area,
    size: egui::Vec2,
    pub(super) room: [f32; 4],
    crs: Option<Crs>,
    decorations: Decorations,
    pub sketch: Sketch,
}

impl Decorating {
    /// Those of a project, or none for a new map.
    pub fn set(&mut self, decorations: Decorations) {
        *self = Decorating {
            decorations,
            decorator: self.decorator.take(),
            ..Decorating::default()
        };
    }

    /// The sketch of a view of `area`, `size` points wide and high, with the scale bar, north arrow, title and note inside
    /// `room` (as `Decorator::sketch_in` has it), made again only when something has changed.
    pub fn sketch<'a>(
        &mut self,
        crs: Option<&Crs>,
        (area, size, room): (Area, egui::Vec2, [f32; 4]),
        kept: &'a mut Option<Decorated>,
    ) -> &'a Sketch {
        let is_same = kept.as_ref().is_some_and(|kept| {
            kept.area == area
                && kept.size == size
                && kept.room == room
                && kept.crs.as_ref() == crs
                && kept.decorations == self.decorations
        });
        if !is_same {
            if !(self.decorator.as_ref()).is_some_and(|decorator| decorator.is_for(crs)) {
                self.decorator = Some(Decorator::new(crs));
            }
            let decorator = self.decorator.as_mut().expect("made above");
            *kept = Some(Decorated {
                area,
                size,
                room,
                crs: crs.cloned(),
                decorations: self.decorations.clone(),
                sketch: decorator.sketch_in(&self.decorations, area, (size.x, size.y), room),
            });
        }
        &kept.as_ref().expect("made above").sketch
    }

    /// Whether the grid's lines are in degrees, on a map in `map`.
    fn grid_in_degrees(&mut self, map: Option<&Crs>) -> bool {
        let Some(grid) = &self.decorations.grid else {
            return false;
        };
        match grid.epsg {
            None => map.is_some_and(Crs::is_geographic),
            Some(DEGREES) => true,
            Some(code) => match self.in_degrees {
                Some((known, is)) if known == code => is,
                _ => {
                    let is = Crs::from_epsg(code).is_ok_and(|crs| crs.is_geographic());
                    self.in_degrees = Some((code, is));
                    is
                }
            },
        }
    }

    fn show(&mut self, ui: &mut Ui, map: Option<&Crs>, drawn: Option<&Sketch>, in_3d: bool) {
        let note = "Over each flat view of the map, and in the pictures saved of it.";
        ui.add(egui::Label::new(RichText::new(note).weak().small()).wrap());
        let (on, off) = (&mut self.decorations, &mut self.off);
        switch(
            ui,
            "Title",
            "A line of large text",
            (&mut on.title, &mut off.title),
            || Caption {
                text: String::new(),
                place: Place::Top,
            },
        );
        if let Some(title) = &mut on.title {
            ui.indent("title", |ui| caption(ui, "title", title));
        }
        switch(
            ui,
            "North arrow",
            "An arrow that points north",
            (&mut on.north_arrow, &mut off.north_arrow),
            NorthArrow::default,
        );
        if let Some(arrow) = &mut on.north_arrow {
            ui.indent("north arrow", |ui| {
                ui.horizontal(|ui| {
                    ui.label("To:");
                    let to = egui::ComboBox::from_id_salt("north")
                        .selected_text(north_name(arrow.north))
                        .show_ui(ui, |ui| {
                            for (north, hint) in [
                                (North::True, "Where the meridians meet"),
                                (North::Grid, "Up, along the lines of the map's own grid"),
                            ] {
                                let entry =
                                    ui.selectable_value(&mut arrow.north, north, north_name(north));
                                entry.on_hover_text(hint);
                            }
                        });
                    name_list(&to.response, "North of the arrow");
                });
                place(ui, "north arrow", &mut arrow.place);
            });
        }
        let units = sizes::units_of_bars(sizes::measures(ui.ctx()));
        switch(
            ui,
            "Scale bar",
            "A bar of a round length on the ground, in the middle of the view",
            (&mut on.scale_bar, &mut off.scale_bar),
            || ScaleBar {
                units,
                ..ScaleBar::default()
            },
        );
        if let Some(bar) = &mut on.scale_bar {
            ui.indent("scale bar", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Units:");
                    let units = egui::ComboBox::from_id_salt("units")
                        .selected_text(sentence(bar.units.name()))
                        .show_ui(ui, |ui| {
                            for (units, hint) in [
                                (Units::Metric, "Metres and kilometres"),
                                (Units::Imperial, "Feet and miles"),
                                (Units::Nautical, "Nautical miles"),
                            ] {
                                let entry = ui.selectable_value(
                                    &mut bar.units,
                                    units,
                                    sentence(units.name()),
                                );
                                entry.on_hover_text(hint);
                            }
                        });
                    name_list(&units.response, "Units of the scale bar");
                });
                place(ui, "scale bar", &mut bar.place);
            });
        }
        switch(
            ui,
            "Grid",
            "Lines of equal coordinates, with the coordinates along the left and bottom edges",
            (&mut on.grid, &mut off.grid),
            Grid::default,
        );
        if self.decorations.grid.is_some() {
            let in_degrees = self.grid_in_degrees(map);
            ui.indent("grid", |ui| self.show_grid(ui, drawn, in_degrees));
        }
        switch(
            ui,
            "Note",
            "A line of small text: who made the map, when, from what",
            (&mut self.decorations.note, &mut self.off.note),
            || Caption {
                text: String::new(),
                place: Place::BottomLeft,
            },
        );
        if let Some(note) = &mut self.decorations.note {
            ui.indent("note", |ui| caption(ui, "note", note));
        }
        if in_3d && !self.decorations.is_empty() {
            let text = "The 3D view shows none of them.";
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        }
        for note in drawn.map(|sketch| &sketch.notes[..]).unwrap_or_default() {
            let text = format!("{}.", sentence(note));
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        }
    }

    fn show_grid(&mut self, ui: &mut Ui, drawn: Option<&Sketch>, in_degrees: bool) {
        let Some(grid) = &mut self.decorations.grid else {
            return;
        };
        let spacing = drawn.and_then(|sketch| sketch.spacing);
        grid_settings(ui, grid, &mut self.code_typed, spacing, in_degrees);
    }
}

/// The settings of a grid: its system, spacing, lines or crosses, and coordinates. `code_typed` keeps the EPSG code as typed
/// while "Another system" is chosen, and `drawn_spacing` is the spacing it was last drawn with.
pub fn grid_settings(
    ui: &mut Ui,
    grid: &mut Grid,
    code_typed: &mut Option<String>,
    drawn_spacing: Option<(f64, f64)>,
    in_degrees: bool,
) {
    {
        let was_in = grid.epsg;
        ui.horizontal(|ui| {
            ui.label("In:");
            let chosen = match (&*code_typed, grid.epsg) {
                (Some(_), _) => "Another system",
                (None, None) => "The map's system",
                (None, Some(DEGREES)) => "Degrees",
                (None, Some(_)) => "Another system",
            };
            let list = egui::ComboBox::from_id_salt("grid system")
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    let choose = |ui: &mut Ui, text: &str, hint: &str| {
                        let entry = ui
                            .selectable_label(chosen == text, text)
                            .on_hover_text(hint);
                        entry.clicked()
                    };
                    if choose(ui, "The map's system", "The coordinates of the map") {
                        (grid.epsg, *code_typed) = (None, None);
                    }
                    if choose(ui, "Degrees", "Longitudes and latitudes") {
                        (grid.epsg, *code_typed) = (Some(DEGREES), None);
                    }
                    if choose(ui, "Another system", "A coordinate system by its EPSG code")
                        && code_typed.is_none()
                    {
                        let typed = grid.epsg.filter(|code| *code != DEGREES);
                        *code_typed = Some(typed.map(|it| it.to_string()).unwrap_or_default());
                    }
                });
            name_list(&list.response, "System of the grid");
        });
        let is_another = code_typed.is_some() || grid.epsg.is_some_and(|code| code != DEGREES);
        if is_another {
            let typed = code_typed
                .get_or_insert_with(|| grid.epsg.map(|it| it.to_string()).unwrap_or_default());
            ui.horizontal(|ui| {
                ui.label("EPSG:");
                let edit = egui::TextEdit::singleline(typed)
                    .desired_width(60.0)
                    .hint_text("32631")
                    .char_limit(9);
                let edit = ui.add(edit);
                name_field(&edit, "EPSG code of the grid", typed);
                if edit.changed()
                    && let Ok(code) = typed.trim().parse::<u32>()
                {
                    grid.epsg = Some(code);
                }
            });
        }
        // A spacing is in the units of the system it was chosen in.
        if grid.epsg != was_in {
            grid.spacing = None;
        }
        let minutes = grid.degrees == Degrees::Minutes;
        ui.horizontal(|ui| {
            let mut is_own = grid.spacing.is_some();
            let check = ui.checkbox(&mut is_own, "Spacing:");
            let hint = "How far apart the lines are, in the units of the grid's system";
            if check.on_hover_text(hint).changed() {
                grid.spacing = match is_own {
                    true => Some(drawn_spacing.map_or(1.0, |(across, _)| across)),
                    false => None,
                };
            }
            match &mut grid.spacing {
                Some(spacing) => {
                    let speed = *spacing * 0.01;
                    let drag = egui::DragValue::new(spacing)
                        .range(1e-9..=1e9)
                        .speed(speed)
                        .max_decimals(9);
                    let drag = ui.add(drag);
                    name(&drag, "Spacing of the grid");
                    if in_degrees {
                        ui.label("°");
                    }
                }
                None => {
                    let text = match drawn_spacing {
                        Some((across, up)) if across == up => {
                            format!("as suits the view: {}", amount(across, in_degrees, minutes))
                        }
                        Some((across, up)) => format!(
                            "as suits the view: {} across, {} up",
                            amount(across, in_degrees, minutes),
                            amount(up, in_degrees, minutes)
                        ),
                        None => "as suits the view".to_owned(),
                    };
                    ui.weak(text);
                }
            }
        });
        ui.checkbox(&mut grid.crosses, "Crosses only")
            .on_hover_text("Small crosses where the lines meet, in the place of the lines");
        ui.checkbox(&mut grid.coordinates, "Coordinates")
            .on_hover_text("The coordinates of the lines along the left and bottom edges");
        if in_degrees && grid.coordinates {
            ui.horizontal(|ui| {
                ui.label("Degrees:");
                let list = egui::ComboBox::from_id_salt("degrees")
                    .selected_text(degrees_name(grid.degrees))
                    .show_ui(ui, |ui| {
                        for degrees in [Degrees::Decimal, Degrees::Minutes] {
                            ui.selectable_value(&mut grid.degrees, degrees, degrees_name(degrees));
                        }
                    });
                name_list(&list.response, "Degrees of the grid");
            });
        }
    }
}

/// A check box that turns a decoration on and off, keeping its settings while it is off.
fn switch<T>(
    ui: &mut Ui,
    text: &str,
    hint: &str,
    (on, off): (&mut Option<T>, &mut Option<T>),
    made: impl FnOnce() -> T,
) {
    let mut is_on = on.is_some();
    if ui.checkbox(&mut is_on, text).on_hover_text(hint).changed() {
        match is_on {
            true => *on = Some(off.take().unwrap_or_else(made)),
            false => *off = on.take(),
        }
    }
}

/// Gives a list a name for screen readers, and for tests, which its label alone does not give it.
pub(super) fn name_list(response: &egui::Response, name: &str) {
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, response.enabled(), name));
}

/// The text of a title or a note, and its place.
fn caption(ui: &mut Ui, what: &str, caption: &mut Caption) {
    let edit = egui::TextEdit::singleline(&mut caption.text)
        .char_limit(LONGEST_CAPTION)
        .hint_text(format!("The {what}"));
    let edit = ui.add(edit);
    name_field(&edit, &format!("Text of the {what}"), &caption.text);
    place(ui, what, &mut caption.place);
}

fn place(ui: &mut Ui, what: &str, place: &mut Place) {
    ui.horizontal(|ui| {
        ui.label("Place:");
        let list = egui::ComboBox::from_id_salt(("place", what))
            .selected_text(sentence(place.name()))
            .show_ui(ui, |ui| {
                for each in Place::ALL {
                    ui.selectable_value(place, each, sentence(each.name()));
                }
            });
        name_list(&list.response, &format!("Place of the {what}"));
    });
}

pub(super) fn north_name(north: North) -> &'static str {
    match north {
        North::True => "True north",
        North::Grid => "Grid north",
    }
}

fn degrees_name(degrees: Degrees) -> &'static str {
    match degrees {
        Degrees::Decimal => "Decimal",
        Degrees::Minutes => "With minutes and seconds",
    }
}

/// A spacing, with as many decimals as it needs: in degrees, minutes or seconds when the coordinates are written with them.
fn amount(value: f64, in_degrees: bool, minutes: bool) -> String {
    if in_degrees && minutes && value < 1.0 {
        let (in_minutes, in_seconds) = (value * 60.0, value * 3600.0);
        return match (in_minutes - in_minutes.round()).abs() < 1e-6 {
            true => format!("{}'", in_minutes.round()),
            false => format!("{}\"", amount(in_seconds, false, false)),
        };
    }
    let decimals = (2.0 - value.abs().log10().floor()).clamp(0.0, 12.0) as usize;
    let text = format!("{value:.decimals$}");
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    };
    match in_degrees {
        true => format!("{text}°"),
        false => text,
    }
}

/// Draws a sketch over a view whose top left corner is that of `window`.
pub fn draw(painter: &Painter, window: Rect, sketch: &Sketch) {
    let at = |(x, y): (f32, f32)| window.min + vec2(x, y);
    let colour = |[red, green, blue, alpha]: [u8; 4]| {
        Color32::from_rgba_unmultiplied(red, green, blue, alpha)
    };
    for mark in &sketch.marks {
        match mark {
            Mark::Line {
                points,
                width,
                colour: ink,
            } => {
                let points = points.iter().copied().map(at).collect();
                painter.add(Shape::line(points, Stroke::new(*width, colour(*ink))));
            }
            Mark::Fill {
                corners,
                colour: ink,
            } => {
                let corners = corners.iter().copied().map(at).collect();
                painter.add(Shape::convex_polygon(corners, colour(*ink), Stroke::NONE));
            }
            Mark::Text {
                text,
                from,
                size,
                rise,
                colour: ink,
            } => {
                let top = at((from.0, from.1 - rise));
                let font = FontId::proportional(*size);
                painter.text(top, Align2::LEFT_TOP, text, font, colour(*ink));
            }
        }
    }
}

impl App {
    /// Draws the decorations over a flat view of `area`.
    pub(super) fn draw_decorations(&mut self, painter: &Painter, window: Rect, area: Area) {
        if self.decorating.decorations.is_empty() {
            self.here.decorated = None;
            return;
        }
        let crs = self.shown_crs().cloned();
        // Below the toolbar of the map, where it lies over this view.
        let mut room = [0.0, 0.0, window.width(), window.height()];
        let toolbar = self.toolbar;
        if toolbar.is_positive()
            && toolbar.intersects(window)
            && toolbar.center().y < window.center().y
        {
            room[1] = (toolbar.bottom() - window.top()).clamp(0.0, window.height());
        }
        let sketch = (self.decorating).sketch(
            crs.as_ref(),
            (area, window.size(), room),
            &mut self.here.decorated,
        );
        draw(painter, window, sketch);
    }

    pub(super) fn show_decorations(&mut self, ui: &mut Ui) {
        let map = self.shown_crs().cloned();
        let in_3d = self.here.scene.is_some();
        let drawn = (self.here.decorated.as_ref()).filter(|_| !in_3d);
        let drawn = drawn.map(|it| it.sketch.clone());
        (self.decorating).show(ui, map.as_ref(), drawn.as_ref(), in_3d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spacing_is_written_in_minutes_or_seconds_when_the_coordinates_are() {
        assert_eq!(amount(2.0 / 60.0, true, true), "2'");
        assert_eq!(amount(30.0 / 3600.0, true, true), "30\"");
        assert_eq!(amount(2.0 / 60.0, true, false), "0.0333°");
        assert_eq!(amount(2.0, true, true), "2°");
        assert_eq!(amount(250.0, false, true), "250");
    }
}
