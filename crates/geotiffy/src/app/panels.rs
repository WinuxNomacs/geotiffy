use crate::app::keyboard::{self, Following};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Id, Layout, Pos2, Rect, RichText, Sense, Ui, Vec2, vec2,
};

/// Where a panel is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    Left,
    Right,
    /// Below the map, between the panels on both sides.
    Bottom,
    /// On top of the map, with its top left corner here.
    Floating(Pos2),
}

/// A panel dropped this close to the side of the window docks there.
const DOCKS_WITHIN: f32 = 60.0;

const WIDTH: f32 = 280.0;

/// Of those below the map.
const HEIGHT: f32 = 220.0;

/// A panel at a side is at least this high. When there is no room for all, the side scrolls.
const LOWEST: f32 = 130.0;

/// Of the strip that the panels on the left fold to.
const STRIP_WIDTH: f32 = 26.0;

/// The room for the buttons at the end of a title.
const BUTTONS_WIDTH: f32 = 56.0;

pub struct Panel {
    name: &'static str,
    pub place: Place,
    pub is_open: bool,
    can_close: bool,
    /// Menus in its menu, by their titles, and what they offer. One is not shown when that is nothing.
    pub submenus: Vec<(&'static str, Vec<String>)>,
    /// What the user has just chosen from them: the menu, and the choice, by their places.
    pub chosen: Option<(usize, usize)>,
    /// Buttons in its menu, above the menus.
    buttons: Vec<&'static str>,
    /// The one that the user has just pressed.
    pub pressed: Option<&'static str>,
    /// What it shows is as large as the panel, so that nothing has to scroll.
    fills: bool,
    /// Drawn in this frame. One that moves is drawn in its new place from the next frame on, never twice in one.
    is_drawn: bool,
    /// From the corner of the panel to the pointer that moves it.
    held: Option<Vec2>,
    /// Where the focus was when a key opened it.
    opener: Option<Id>,
    /// Its title gets the focus as soon as it is drawn.
    takes_focus: bool,
    /// Something in it has the focus.
    holds_focus: bool,
}

impl Panel {
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn new(name: &'static str) -> Self {
        Panel {
            name,
            place: Place::Left,
            is_open: true,
            can_close: false,
            submenus: Vec::new(),
            chosen: None,
            buttons: Vec::new(),
            pressed: None,
            fills: false,
            is_drawn: false,
            held: None,
            opener: None,
            takes_focus: false,
            holds_focus: false,
        }
    }

    /// It has just been opened, by a key when there is an `opener`: then the focus goes to its title, and Tab from there into it.
    pub fn opened(&mut self, opener: Option<Id>) {
        self.opener = opener;
        self.takes_focus = opener.is_some();
    }

    /// It has just been closed: the focus goes back when it was in here.
    pub fn closed_again(&mut self, context: &egui::Context) {
        let opener = self.opener.take().filter(|_| self.holds_focus);
        self.holds_focus = false;
        if let Some(opener) = opener.filter(|it| context.read_response(*it).is_some()) {
            keyboard::give_focus(context, opener);
        }
    }

    pub fn with_submenus(name: &'static str, titles: &[&'static str]) -> Self {
        Panel {
            submenus: titles.iter().map(|title| (*title, Vec::new())).collect(),
            ..Panel::new(name)
        }
    }

    pub fn with_buttons(self, buttons: &[&'static str]) -> Self {
        Panel {
            buttons: buttons.to_vec(),
            ..self
        }
    }

    /// One that opens on the right when it is needed, and can be closed again.
    pub fn closed(name: &'static str) -> Self {
        Panel {
            place: Place::Right,
            is_open: false,
            can_close: true,
            ..Panel::new(name)
        }
    }

    /// One that opens on the left when it is needed, and can be closed again.
    pub fn closed_left(name: &'static str) -> Self {
        Panel {
            place: Place::Left,
            ..Panel::closed(name)
        }
    }

    /// One that opens below the map, and can be closed again.
    pub fn for_chart(name: &'static str) -> Self {
        Panel {
            place: Place::Bottom,
            fills: true,
            ..Panel::closed(name)
        }
    }

    /// The size when it floats.
    fn size(&self) -> Vec2 {
        match self.fills {
            true => vec2(520.0, 280.0),
            false => vec2(WIDTH, 320.0),
        }
    }

    /// Its title, and what it shows in the rest of the room. `height` is for both.
    fn show(
        &mut self,
        ui: &mut Ui,
        window: Rect,
        (height, shrinks): (f32, bool),
        show: &mut dyn FnMut(&mut Ui),
    ) {
        let top = ui.cursor().top();
        let context = ui.ctx().clone();
        let in_here = |context: &egui::Context| {
            let focused = context.memory(|memory| memory.focused());
            focused.is_some_and(|id| keyboard::is_drawn(context, id))
        };
        let is_before = in_here(&context);
        self.header(ui, window);
        let height = height - (ui.cursor().top() - top);
        // A scope of its own: panels side by side share their parent's, so the same label in two of them, such as
        // "Layer:" in "Analyse" and in "Export", would be one widget to egui, with one list.
        let name = self.name;
        let show = &mut |ui: &mut Ui| {
            ui.push_id(("panel", name), |ui| show(ui));
        };
        if self.fills {
            let size = vec2(ui.available_width(), height.max(60.0));
            ui.allocate_ui(size, |ui| {
                ui.set_max_height(size.y);
                show(ui);
            });
        } else {
            egui::ScrollArea::vertical()
                .id_salt(self.name)
                .max_height(height)
                .auto_shrink([false, shrinks])
                .show_following(ui, show);
        }
        self.holds_focus = !is_before && in_here(&context);
    }

    /// The title, which the panel is moved by.
    fn header(&mut self, ui: &mut Ui, window: Rect) {
        let id = Id::unique(("panel", self.name));
        let corner = ui.max_rect().min;
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        // Without the buttons at its end. A click alone does not move the panel: only Sense::drag would start at once.
        let title = bar.with_max_x(bar.right() - BUTTONS_WIDTH);
        if std::mem::take(&mut self.takes_focus) {
            keyboard::give_focus(ui.ctx(), id);
        }
        // Nothing can be done with it by keys, so it is no stop of Tab, but where Tab starts in a panel that a key has opened.
        let has_focus = ui.memory(|memory| memory.has_focus(id));
        let sense = match has_focus {
            true => Sense::click_and_drag(),
            false => Sense::click_and_drag() - Sense::FOCUSABLE,
        };
        let moved = ui
            .interact(title, id, sense)
            .on_hover_cursor(CursorIcon::Grab);
        if has_focus {
            let text = format!("The panel {}", self.name);
            moved.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
            let line = ui.visuals().selection.stroke;
            let inside = egui::StrokeKind::Inside;
            ui.painter().rect_stroke(title, 2.0, line, inside);
        }
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::left_to_right(Align::Center)),
        );
        content.add(egui::Label::new(RichText::new(self.name).strong()).selectable(false));
        content.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.can_close {
                let close = ui.button("×");
                name(&close, &format!("Close the panel {}", self.name));
                self.is_open &= !close.clicked();
            }
            let has_more = !self.buttons.is_empty()
                || self.submenus.iter().any(|(_, choices)| !choices.is_empty());
            let menu = ui.menu_button("...", |ui| {
                for button in &self.buttons {
                    if ui.button(*button).clicked() {
                        self.pressed = Some(button);
                        ui.close();
                    }
                }
                for (menu, (title, choices)) in self.submenus.iter().enumerate() {
                    if choices.is_empty() {
                        continue;
                    }
                    ui.menu_button(*title, |ui| {
                        for (index, choice) in choices.iter().enumerate() {
                            if ui.button(choice).clicked() {
                                self.chosen = Some((menu, index));
                                ui.close();
                            }
                        }
                    });
                }
                if has_more {
                    ui.separator();
                }
                let floating = Place::Floating(window.min + vec2(320.0, 60.0));
                for (text, place) in [
                    ("Dock on the left", Place::Left),
                    ("Dock on the right", Place::Right),
                    ("Dock at the bottom", Place::Bottom),
                    ("Float", floating),
                ] {
                    if ui.button(text).clicked() {
                        self.place = place;
                        ui.ctx().request_repaint();
                        ui.close();
                    }
                }
            });
            let about = match has_more {
                true => format!("More for the panel {}", self.name),
                false => format!("Move the panel {}", self.name),
            };
            name(&menu.response, &about);
        });

        let pointer = moved.interact_pointer_pos();
        // The pointer may have come far before the movement counts as dragging.
        let pressed = ui.input(|input| input.pointer.press_origin());
        if let (true, Some(pointer)) = (moved.drag_started(), pressed) {
            // A docked panel may be longer than one that floats, but is always held by its title.
            self.held = Some((pointer - corner).clamp(Vec2::ZERO, vec2(WIDTH, 24.0)));
        }
        if let (true, Some(held), Some(pointer)) = (moved.dragged(), self.held, pointer) {
            self.place = Place::Floating(pointer - held);
            // It is drawn there from the next frame on.
            ui.ctx().request_repaint();
            if let Some((side, _)) = near_side(window, pointer) {
                ui.ctx()
                    .layer_painter(egui::LayerId::new(egui::Order::Foreground, id))
                    .rect_filled(side, 0.0, Color32::from_rgba_unmultiplied(80, 140, 255, 60));
            }
        }
        if moved.drag_stopped() {
            self.held = None;
            if let Some((_, place)) = pointer.and_then(|pointer| near_side(window, pointer)) {
                self.place = place;
            }
        }
    }
}

/// The strip that a panel docks in when it is dropped at the pointer.
fn near_side(window: Rect, pointer: Pos2) -> Option<(Rect, Place)> {
    let strip = |from: f32| Rect::from_x_y_ranges(from..=from + DOCKS_WITHIN, window.y_range());
    if pointer.x < window.left() + DOCKS_WITHIN {
        Some((strip(window.left()), Place::Left))
    } else if pointer.x > window.right() - DOCKS_WITHIN {
        Some((strip(window.right() - DOCKS_WITHIN), Place::Right))
    } else if pointer.y > window.bottom() - DOCKS_WITHIN {
        let strip = window.with_min_y(window.bottom() - DOCKS_WITHIN);
        Some((strip, Place::Bottom))
    } else {
        None
    }
}

/// Whether the panels on the left are folded to a strip, so that what is in the middle has room.
pub struct LeftSide {
    /// There is no room for them beside what is in the middle.
    is_tight: bool,
    /// The user has opened them all the same.
    is_opened: bool,
    /// Of the panels on the left and on the right, as they were last drawn.
    widths: [f32; 2],
    /// The panel that is shown on the right while the others are folded, since it has something to say.
    pub telling: Option<usize>,
}

impl Default for LeftSide {
    fn default() -> Self {
        LeftSide {
            is_tight: false,
            is_opened: false,
            widths: [WIDTH; 2],
            telling: None,
        }
    }
}

impl LeftSide {
    /// Folds them when the middle would be narrower than `least` beside the panels on the right, or, when `alone`, without any there.
    pub fn make_room(&mut self, ui: &Ui, panels: &[Panel], least: f32, alone: bool) {
        let has = |side: Place| (panels.iter()).any(|panel| panel.is_open && panel.place == side);
        let [left, right] = self.widths;
        let has_right = has(Place::Right);
        let middle = ui.available_width() - left - if has_right { right } else { 0.0 };
        self.is_tight = has(Place::Left) && (alone || has_right) && middle < least;
        self.is_opened &= self.is_tight;
    }

    /// A panel has been opened among them.
    pub fn open(&mut self) {
        self.is_opened = true;
    }

    /// The panel that is shown on the right for now.
    fn moved(&self, panels: &[Panel]) -> Option<usize> {
        let is_folded = self.is_tight && !self.is_opened;
        let is_on_left = |index: &usize| {
            let panel = &panels[*index];
            panel.is_open && panel.place == Place::Left
        };
        self.telling.filter(|_| is_folded).filter(is_on_left)
    }

    /// The strip, with the names of the panels in it from the top down. A press opens or folds them.
    fn show_strip(&mut self, ui: &mut Ui, names: &[&str]) {
        let strip = egui::Panel::left("strip").resizable(false);
        let frame = egui::Frame::side_top_panel(ui.style()).inner_margin(2.0);
        strip.frame(frame).exact_size(STRIP_WIDTH).show(ui, |ui| {
            let text = names.join("  ·  ");
            let font = egui::TextStyle::Button.resolve(ui.style());
            let ink = Color32::PLACEHOLDER;
            let text = ui.painter().layout_no_wrap(text, font, ink);
            let size = vec2(STRIP_WIDTH - 5.0, text.size().x + 20.0);
            let (place, strip) = ui.allocate_exact_size(size, Sense::click());
            let style = ui.style().interact_selectable(&strip, self.is_opened);
            let radius = style.corner_radius;
            ui.painter().rect(
                place,
                radius,
                style.weak_bg_fill,
                style.bg_stroke,
                egui::StrokeKind::Inside,
            );
            // It reads from the bottom up.
            let corner = place.center() + vec2(-text.size().y, text.size().x) / 2.0;
            let text = egui::epaint::TextShape::new(corner, text, style.text_color());
            (ui.painter()).add(text.with_angle(-std::f32::consts::FRAC_PI_2));
            let (what, hint) = match self.is_opened {
                true => ("Fold", "Fold these panels, which gives the map their room"),
                false => (
                    "Open",
                    "Show these panels, which are folded to leave room for the map",
                ),
            };
            name(&strip, &format!("{what} the panels on the left"));
            if strip.on_hover_text(hint).clicked() {
                self.is_opened = !self.is_opened;
                ui.ctx().request_repaint();
            }
        });
    }
}

/// Shows the panels that are docked, and takes their room from `ui`: one beneath the other at the sides, and one beside the
/// other at the bottom.
pub fn show_docked(
    ui: &mut Ui,
    panels: &mut [Panel],
    left_side: &mut LeftSide,
    show: &mut dyn FnMut(usize, &mut Ui),
) {
    let window = ui.available_rect_before_wrap();
    let moved = left_side.moved(panels);
    for panel in &mut *panels {
        panel.is_drawn = false;
    }
    for side in [Place::Left, Place::Right, Place::Bottom] {
        let mut here: Vec<usize> = (0..panels.len())
            .filter(|&index| {
                let panel = &panels[index];
                panel.is_open && !panel.is_drawn && panel.place == side && moved != Some(index)
            })
            .collect();
        if side == Place::Right {
            here.extend(moved);
        }
        for &index in &here {
            panels[index].is_drawn = true;
        }
        if here.is_empty() {
            continue;
        }
        if side == Place::Left && left_side.is_tight {
            let names: Vec<&str> = here.iter().map(|&index| panels[index].name).collect();
            left_side.show_strip(ui, &names);
            if !left_side.is_opened {
                continue;
            }
        }
        if side == Place::Bottom {
            egui::Panel::bottom("bottom")
                .resizable(true)
                .default_size(HEIGHT)
                .min_size(120.0)
                .show(ui, |ui| {
                    let height = ui.available_height();
                    // Otherwise it would become as low as what it shows at first.
                    ui.set_min_height(height);
                    ui.columns(here.len(), |columns| {
                        for (ui, index) in columns.iter_mut().zip(here) {
                            let room = (height, false);
                            panels[index].show(ui, window, room, &mut |ui| show(index, ui));
                        }
                    });
                });
            continue;
        }
        let column = match side {
            Place::Left => egui::Panel::left("left"),
            _ => egui::Panel::right("right"),
        };
        let column = column
            .resizable(true)
            .default_size(WIDTH)
            .min_size(200.0)
            .show(ui, |ui| {
                let last = here.len() - 1;
                let least = LOWEST * here.len() as f32;
                let whole = ui.available_height().max(least);
                let column = egui::ScrollArea::vertical().id_salt("column");
                column.auto_shrink([false, false]).show_following(ui, |ui| {
                    let bottom = ui.cursor().top() + whole;
                    for (position, index) in here.into_iter().enumerate() {
                        let left = bottom - ui.cursor().top();
                        // Those below always have some room.
                        let others = LOWEST * (last - position) as f32;
                        let height = match position {
                            _ if position == last => left,
                            _ => (left * 0.65).min(left - others),
                        };
                        let room = (height.max(LOWEST - 12.0), position != last);
                        panels[index].show(ui, window, room, &mut |ui| show(index, ui));
                        if position != last {
                            ui.separator();
                        }
                    }
                });
            });
        let number = usize::from(side == Place::Right);
        left_side.widths[number] = column.response.rect.width();
    }
}

/// Shows the panels that float. Call after the map is drawn. `window` is all of it.
pub fn show_floating(
    context: &egui::Context,
    window: Rect,
    panels: &mut [Panel],
    show: &mut dyn FnMut(usize, &mut Ui),
) {
    for (index, panel) in panels.iter_mut().enumerate() {
        let is_next = panel.is_open && !panel.is_drawn;
        let (true, Place::Floating(corner)) = (is_next, panel.place) else {
            continue;
        };
        // The part that can be held stays within reach when the window gets smaller.
        let within = Rect::from_min_max(window.min, window.max - vec2(80.0, 30.0));
        let corner = if within.is_positive() {
            within.clamp(corner)
        } else {
            window.min
        };
        egui::Window::new(panel.name)
            .id(Id::unique(("floating", panel.name)))
            .title_bar(false)
            .movable(false)
            .constrain(false)
            .current_pos(corner)
            .default_size(panel.size())
            .show(context, |ui| {
                let room = (ui.available_height(), true);
                panel.show(ui, window, room, &mut |ui| show(index, ui));
            });
    }
}

/// Gives a widget whose text says too little a name for screen readers, and for tests.
pub fn name(response: &egui::Response, name: &str) {
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), name));
}

/// The same for a field with a text to type.
pub fn name_field(response: &egui::Response, name: &str, text: &str) {
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(response.enabled(), text, text, "");
        info.label = Some(name.to_owned());
        info
    });
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;

    #[test]
    fn a_panel_docks_only_when_it_is_dropped_at_a_side() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0));
        let place = |x: f32, y: f32| near_side(window, pos2(x, y)).map(|(_, place)| place);
        assert_eq!(place(10.0, 300.0), Some(Place::Left));
        assert_eq!(place(500.0, 300.0), None);
        assert_eq!(place(995.0, 300.0), Some(Place::Right));
        assert_eq!(place(500.0, 590.0), Some(Place::Bottom));
        // A side reaches down to the corner.
        assert_eq!(place(10.0, 590.0), Some(Place::Left));
    }
}
