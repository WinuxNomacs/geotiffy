//! A histogram in the panel "Style" with handles to drag: the ends of a range, the limits of classes, and the limits of what is
//! seen. The map follows while they move.

use std::collections::HashMap;

use eframe::egui::{
    self, Color32, CursorIcon, Key, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use geotiffy_core::{Histogram, LayerId, Range};

use super::files::LayerFile;
use super::jobs::Job;

/// Of the whole histogram, in points of the window.
const HEIGHT: f32 = 56.0;

/// How far beside a handle the pointer takes it.
const REACH: f32 = 6.0;

/// What was counted: `None` when there is no pixel with data.
type Counted = Result<Option<Histogram>, String>;

/// The histograms of the bands that the panel shows, each counted on another thread from samples of a large file.
#[derive(Default)]
pub struct Histograms {
    kept: HashMap<(LayerId, usize), Kept>,
}

struct Kept {
    of: Of,
    counting: Option<Job<Counted>>,
    /// What was counted last. It is shown until what is being counted comes.
    counted: Option<Counted>,
}

/// What a histogram is counted from: a version of the file, and the values that the style hides.
#[derive(Clone, PartialEq)]
pub struct Of {
    pub file: u64,
    pub hidden: Vec<Range>,
}

impl Histograms {
    /// That of a band, counted from 1. `None` while it is first counted.
    pub fn of(
        &mut self,
        (layer, band): (LayerId, usize),
        file: &LayerFile,
        of: Of,
        context: &egui::Context,
    ) -> Option<Counted> {
        let kept = self.kept.entry((layer, band)).or_insert_with(|| Kept {
            of: of.clone(),
            counting: None,
            counted: None,
        });
        if kept.of != of || kept.counting.is_none() && kept.counted.is_none() {
            let (file, hidden) = (file.clone(), of.hidden.clone());
            kept.counting = Some(Job::start(context, move || {
                let (_in_use, raster) = file.open()?;
                let finish = geotiffy_core::Finish {
                    hidden,
                    ..Default::default()
                };
                (raster.quick_histogram(band, &finish))
                    .map_err(|error| format!("The values cannot be counted: {error}"))
            }));
            kept.of = of;
        }
        if let Some(result) = kept.counting.as_ref().and_then(Job::result) {
            let stopped = || Err("Counting the values stopped unexpectedly.".to_owned());
            kept.counted = Some(result.unwrap_or_else(stopped));
            kept.counting = None;
        }
        kept.counted.clone()
    }

    /// Those of layers that are gone are no longer needed.
    pub fn keep_only(&mut self, is_there: impl Fn(LayerId) -> bool) {
        self.kept.retain(|(layer, _), _| is_there(layer.to_owned()));
    }

    /// What was counted last for a band, if it could be, and it has data.
    pub fn counted(&self, band: (LayerId, usize)) -> Option<&Histogram> {
        let kept = self.kept.get(&band)?;
        kept.counted.as_ref()?.as_ref().ok()?.as_ref()
    }

    #[cfg(test)]
    pub fn is_counting(&self) -> bool {
        (self.kept.values())
            .any(|kept| kept.counting.as_ref().is_some_and(|job| !job.is_finished()))
    }
}

/// From one end of the histogram to the other: those of the values, and the handles where they lie beyond them.
#[derive(Clone, Copy)]
struct Axis {
    low: f64,
    high: f64,
    left: f32,
    width: f32,
}

impl Axis {
    fn x(&self, value: f64) -> f32 {
        self.left + ((value - self.low) / (self.high - self.low)) as f32 * self.width
    }

    fn value(&self, x: f32) -> f64 {
        self.low + f64::from((x - self.left) / self.width) * (self.high - self.low)
    }

    /// What one point of the window is worth.
    fn step(&self) -> f64 {
        (self.high - self.low) / f64::from(self.width)
    }
}

/// Rounded to what one point of the window can tell apart, so that a dragged end reads as 37.5 and not as 37.4831.
pub fn rounded(value: f64, step: f64) -> f64 {
    let power = step.log10().floor();
    if !power.is_finite() {
        return value;
    }
    // Divided by a whole number, which 0.01 is not in binary: 3748 / 100 is 37.48, and 3748 * 0.01 is not.
    match power < 0.0 {
        true => {
            let times = 10_f64.powf(-power);
            (value * times).round() / times
        }
        false => {
            let unit = 10_f64.powf(power);
            (value / unit).round() * unit
        }
    }
}

/// Handles on one histogram that stay in rising order, each between those beside it.
pub struct Group<'a> {
    pub values: &'a mut [f64],
    /// What each handle is, for those who do not see it.
    pub names: &'a [String],
    /// Whether they are the limits of what is seen. They are drawn in another colour, with what lies outside them shaded, and
    /// beside other handles they are taken in the upper half of the histogram, the others in the lower one.
    pub is_limit: bool,
}

/// Draws a histogram with the handles of each group. `colour` gives a value its colour on the map, if the bars are to show
/// it. Says for each group whether one of its handles was moved, by the pointer or by the arrow keys.
pub fn show(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    histogram: &Histogram,
    groups: &mut [Group],
    colour: impl Fn(f64) -> Option<Color32>,
) -> Vec<bool> {
    let mut moved = vec![false; groups.len()];
    let (whole, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let steps = histogram.counts.len();
    let values = groups.iter().flat_map(|group| group.values.iter());
    let ends = values.fold(
        (histogram.edge(0), histogram.edge(steps)),
        |(low, high), &value| (low.min(value), high.max(value)),
    );
    let more = match ends.1 > ends.0 {
        true => 0.0,
        false => ends.0.abs().max(1.0) * 0.01,
    };
    let axis = Axis {
        low: ends.0 - more,
        high: ends.1 + more,
        left: whole.left() + REACH,
        width: whole.width() - 2.0 * REACH,
    };
    if !(axis.width > 0.0 && (axis.high - axis.low).is_finite()) {
        return moved;
    }

    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(whole);
    let bottom = whole.bottom() - 4.0;
    let highest = histogram.counts.iter().copied().max().unwrap_or(0).max(1) as f32;
    let plain = visuals.weak_text_color().gamma_multiply(0.6);
    for (step, &count) in histogram.counts.iter().enumerate() {
        if count == 0 {
            continue;
        }
        let (from, to) = (histogram.edge(step), histogram.edge(step + 1));
        // At least a thin line, so that a step of few pixels can still be seen.
        let (left, right) = (axis.x(from), axis.x(to).max(axis.x(from) + 1.0));
        let top = bottom - (count as f32 / highest) * (bottom - whole.top() - 2.0);
        let bar = Rect::from_min_max(pos2(left, top.min(bottom - 1.0)), pos2(right, bottom));
        painter.rect_filled(bar, 0.0, colour((from + to) / 2.0).unwrap_or(plain));
    }
    let line = visuals.widgets.noninteractive.bg_stroke;
    painter.hline(whole.x_range(), bottom, line);

    let is_shared = groups.len() > 1;
    let middle = whole.center().y;
    for (number, group) in groups.iter_mut().enumerate() {
        let rows = match (is_shared, group.is_limit) {
            (false, _) => whole.y_range(),
            (true, true) => (whole.top()..=middle).into(),
            (true, false) => (middle..=whole.bottom()).into(),
        };
        let salt = (&salt, number);
        moved[number] = show_group(ui, salt, &axis, rows, group);
        if group.is_limit
            && let [low, .., high] = group.values[..]
        {
            // What is not seen is shaded.
            let shade = visuals.extreme_bg_color.gamma_multiply(0.7);
            let outside =
                |from: f32, to: f32| Rect::from_x_y_ranges(from..=to, whole.top()..=bottom);
            painter.rect_filled(outside(whole.left(), axis.x(low)), 0.0, shade);
            painter.rect_filled(outside(axis.x(high), whole.right()), 0.0, shade);
        }
    }
    for (number, group) in groups.iter().enumerate() {
        let id = |index: usize| ui.make_persistent_id(((&salt, number), "handle", index));
        for (index, &value) in group.values.iter().enumerate() {
            let is_held =
                ui.ctx().dragged_id() == Some(id(index)) || ui.memory(|it| it.has_focus(id(index)));
            let colour = match (is_held, group.is_limit) {
                (true, _) => visuals.selection.bg_fill,
                (false, true) => visuals.warn_fg_color,
                (false, false) => visuals.strong_text_color(),
            };
            let x = axis.x(value);
            painter.vline(x, whole.top()..=bottom, Stroke::new(1.5, colour));
            // Limits are held at the top, the others at the bottom.
            let at = match group.is_limit && is_shared {
                true => whole.top() + 5.0,
                false => bottom,
            };
            let grip = Rect::from_center_size(pos2(x, at), vec2(7.0, 9.0));
            painter.rect(
                grip,
                2.0,
                colour,
                Stroke::new(1.0, visuals.extreme_bg_color),
                StrokeKind::Middle,
            );
        }
    }
    moved
}

/// Lets the handles of a group be taken within `rows` of the histogram. Says whether one was moved.
fn show_group(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    axis: &Axis,
    rows: egui::Rangef,
    group: &mut Group,
) -> bool {
    let values = &mut *group.values;
    let mut is_moved = false;
    for index in 0..values.len() {
        let x = axis.x(values[index]);
        let reach = Rect::from_x_y_ranges(x - REACH..=x + REACH, rows);
        let id = ui.make_persistent_id((&salt, "handle", index));
        let handle = ui.interact(reach, id, Sense::click_and_drag());
        if handle.clicked() || handle.drag_started() {
            handle.request_focus();
        }
        let name = group.names.get(index).map_or("", String::as_str);
        let value = values[index];
        handle.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::Role::Slider, true, name);
            info.value = Some(value);
            info
        });
        let below = index.checked_sub(1).map_or(f64::MIN, |it| values[it]);
        let above = values.get(index + 1).copied().unwrap_or(f64::MAX);
        let mut moved = None;
        if handle.dragged()
            && let Some(pointer) = handle.interact_pointer_pos()
        {
            moved = Some(rounded(axis.value(pointer.x), axis.step()));
        }
        if handle.has_focus() {
            // Otherwise egui takes the arrows to move the focus to the next widget, and the map then takes the rest.
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                );
            });
            let (steps, shift) = ui.input(|input| {
                use egui::accesskit::Action;
                let presses = input.num_presses(Key::ArrowRight) as f64
                    - input.num_presses(Key::ArrowLeft) as f64;
                let asked = input.num_accesskit_action_requests(id, Action::Increment) as f64
                    - input.num_accesskit_action_requests(id, Action::Decrement) as f64;
                (presses + asked, input.modifiers.shift)
            });
            if steps != 0.0 {
                let by = axis.step() * if shift { 10.0 } else { 1.0 };
                moved = Some(rounded(value + steps * by, axis.step()));
            }
        }
        if let Some(to) = moved.map(|to| to.clamp(below, above))
            && to != value
        {
            values[index] = to;
            is_moved = true;
        }
        if handle.hovered() || handle.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        handle.on_hover_text(super::status::number_text(values[index]));
    }
    is_moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_value_has_the_digits_that_a_point_can_tell_apart() {
        assert_eq!(rounded(37.483_1, 1.02), 37.0);
        assert_eq!(rounded(37.483_1, 0.032), 37.48);
        assert!((rounded(0.123_456, 0.000_4) - 0.123_5).abs() < 1e-12);
        assert_eq!(rounded(1234.0, 0.0), 1234.0);
    }
}
