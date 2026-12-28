//! What the keyboard is about: what has the focus is scrolled to, and the focus goes where the user is. It goes to a panel that is opened by a
//! key, and back to where it came from when the panel, a menu, a list or a page over the window is closed.

use std::ops::Range;

use eframe::egui::style::ScrollAnimation;
use eframe::egui::{
    Context, Event, FocusDirection, Id, Key, Popup, ScrollArea, Stroke, StrokeKind, Ui, UiBuilder,
    accesskit, scroll_area,
};

/// Frames until an area in another that both had to move has settled.
const FOLLOWED_FOR: u8 = 3;

/// The width of the line around what has the focus.
const RING: f32 = 2.0;

/// Higher than every button and field.
const HIGH: f32 = 60.0;

/// What the areas around it scroll to.
#[derive(Clone, Copy)]
struct Followed {
    id: Id,
    frames: u8,
}

fn followed() -> Id {
    Id::unique("followed by the keyboard")
}

/// Whether this widget was drawn in this pass up to now.
pub fn is_drawn(context: &Context, id: Id) -> bool {
    context.viewport(|viewport| viewport.this_pass.widgets.get(id).is_some())
}

/// Gives it the focus, and scrolls to it.
pub fn give_focus(context: &Context, id: Id) {
    context.memory_mut(|memory| memory.request_focus(id));
    follow(context, id);
}

fn follow(context: &Context, id: Id) {
    let frames = FOLLOWED_FOR;
    context.data_mut(|data| data.insert_temp(followed(), Followed { id, frames }));
    context.request_repaint();
}

/// A key without Ctrl and the like, which are for the whole program: Ctrl and Plus makes the text larger.
pub fn is_pressed_alone(ui: &Ui, key: Key) -> bool {
    ui.input(|input| {
        let with = input.modifiers;
        input.key_pressed(key) && !(with.command || with.ctrl || with.alt)
    })
}

/// Where the focus was when a menu or a page over the window was opened.
#[derive(Default)]
struct Over {
    is_open: bool,
    from: Option<Id>,
}

#[derive(Default)]
pub struct Focus {
    /// What had it at the end of the last frame.
    before: Option<Id>,
    menu: Over,
    page: Over,
    /// It came there by a key.
    is_ringed: bool,
    /// A button may have been pressed by a key, or by a screen reader, in the last frame.
    is_by_key: bool,
}

impl Focus {
    /// Where the focus was when a key opened something in the last frame. What opens by itself, as when a chart is ready, does not
    /// take the focus from where the user may be typing.
    pub fn opener(&self, context: &Context) -> Option<Id> {
        let focused = context.memory(|memory| memory.focused());
        focused.filter(|_| self.is_by_key)
    }

    /// Call at the end of each frame.
    pub fn settle(&mut self, context: &Context) {
        let (focused, via) = context.memory(|memory| (memory.focused(), memory.focused_via()));
        let last = context.data(|data| data.get_temp::<Followed>(followed()));
        if let Some(Followed { id, frames }) = last {
            let frames = frames - 1;
            context.data_mut(|data| {
                data.remove::<Followed>(followed());
                if frames > 0 {
                    data.insert_temp(followed(), Followed { id, frames });
                }
            });
            context.request_repaint();
        }
        if let Some(id) = focused.filter(|_| focused != self.before)
            && via.is_some_and(|via| via != FocusDirection::None)
        {
            follow(context, id);
        }

        let page = context.memory(|memory| memory.top_modal_layer());
        let is_clicked =
            context.input(|input| input.pointer.any_pressed() || input.pointer.any_released());
        let is_free = focused.is_none() || focused == self.before;
        let menu = Popup::is_any_open(context);
        for (over, is_open) in [(&mut self.menu, menu), (&mut self.page, page.is_some())] {
            match (over.is_open, is_open) {
                // egui takes the focus from what is below a page before the page is seen here.
                (false, true) => over.from = focused.or(self.before),
                (true, false) => {
                    // A click elsewhere is for what is there.
                    let from = over.from.take().filter(|_| is_free && !is_clicked);
                    if let Some(from) = from.filter(|from| is_drawn(context, *from)) {
                        give_focus(context, from);
                    }
                }
                _ => {}
            }
            over.is_open = is_open;
        }
        let (focused, via) = context.memory(|memory| (memory.focused(), memory.focused_via()));
        if focused != self.before {
            let is_given = context.data(|data| data.get_temp::<Followed>(followed()).is_some());
            self.is_ringed = is_given || via.is_some_and(|via| via != FocusDirection::None);
        }
        if let Some(id) = focused.filter(|_| self.is_ringed) {
            ring(context, id);
        }
        self.before = focused;
        self.is_by_key = context.input(|input| {
            let is_click = |event: &Event| {
                matches!(event, Event::AccessKitActionRequest(asked)
                    if asked.action == accesskit::Action::Click)
            };
            input.key_pressed(Key::Enter)
                || input.key_pressed(Key::Space)
                || input.events.iter().any(is_click)
        });
    }
}

/// Shows what the keys go to: the map, the edges of panels and rows of tables look the same with and without the focus otherwise.
fn ring(context: &Context, id: Id) {
    let Some(response) = context.read_response(id) else {
        return;
    };
    let visuals = context.global_style().visuals.clone();
    let place = response.interact_rect;
    let painter = context.layer_painter(response.layer_id);
    let line = Stroke::new(RING, visuals.selection.stroke.color);
    painter.rect_stroke(place, 2.0, line, StrokeKind::Inside);
    if place.height() > HIGH {
        // What is on the map may have the colour of the ring.
        let within = Stroke::new(1.0, visuals.panel_fill);
        painter.rect_stroke(place.shrink(RING), 2.0, within, StrokeKind::Inside);
    }
}

/// Areas that scroll to what a key gives the focus. egui moves the focus to what is out of sight without showing it.
pub trait Following {
    fn show_following<R>(
        self,
        ui: &mut Ui,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> scroll_area::ScrollAreaOutput<R>;

    fn show_rows_following<R>(
        self,
        ui: &mut Ui,
        height: f32,
        count: usize,
        add: impl FnOnce(&mut Ui, Range<usize>) -> R,
    ) -> scroll_area::ScrollAreaOutput<R>;
}

impl Following for ScrollArea {
    fn show_following<R>(
        self,
        ui: &mut Ui,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> scroll_area::ScrollAreaOutput<R> {
        self.show(ui, |ui| following(ui, add))
    }

    fn show_rows_following<R>(
        self,
        ui: &mut Ui,
        height: f32,
        count: usize,
        add: impl FnOnce(&mut Ui, Range<usize>) -> R,
    ) -> scroll_area::ScrollAreaOutput<R> {
        // A bar that floats lies over the last row and takes the clicks meant for it.
        let scroll = &mut ui.spacing_mut().scroll;
        let floating = std::mem::replace(&mut scroll.floating_allocated_width, scroll.bar_width);
        let shown = self.show_rows(ui, height, count, |ui, rows| {
            following(ui, |ui| add(ui, rows))
        });
        ui.spacing_mut().scroll.floating_allocated_width = floating;
        shown
    }
}

/// Shows what can get the focus in a row of a grid that has only the rows in sight. egui tells widgets apart by their place among those that
/// are drawn, so it would lose the focus as soon as the list scrolls. `list` is an ID from outside the list.
pub fn in_row<R>(ui: &mut Ui, list: Id, row: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    let own = UiBuilder::new().scope_id(list.with(row));
    ui.scope_builder(own, add).inner
}

fn following<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let context = ui.ctx().clone();
    let asked = context.data(|data| data.get_temp::<Followed>(followed()));
    let asked = asked.map(|it| it.id);
    // One that is drawn before is in another area.
    let asked = asked.filter(|id| !is_drawn(&context, *id));
    let added = add(ui);
    let place = asked.and_then(|id| {
        context.viewport(|viewport| {
            let widget = viewport.this_pass.widgets.get(id)?;
            // A list that is opened here lies over the area.
            (widget.layer_id == ui.layer_id()).then_some(widget.rect)
        })
    });
    if let Some(place) = place {
        ui.scroll_to_rect_animation(place, None, ScrollAnimation::none());
    }
    added
}
