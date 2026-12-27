//! The colours of the window in both themes. Those of egui are too faint to read in places: what is written has a contrast of at
//! least 4.5 with what is behind it, and the edge of what can be pressed or typed in one of 3 (WCAG 2.2, 1.4.3 and 1.4.11).

use eframe::egui::style::Visuals;
use eframe::egui::{Color32, Context, Response, Stroke, TextStyle, Theme, Ui, WidgetText};
use egui::theme::{DefaultStyle, StyleProvider};
use egui::widget_style::{CheckboxStyle, StyleArgs, TextEditStyle};

/// Of what explains, in points. That of egui is 9, beside 13 for the rest.
const SMALL: f32 = 10.5;

pub fn set(context: &Context) {
    for theme in [Theme::Dark, Theme::Light] {
        context.style_mut_of(theme, |style| {
            set_colours(&mut style.visuals);
            if let Some(small) = style.text_styles.get_mut(&TextStyle::Small) {
                small.size = SMALL;
            }
        });
    }
    context.replace_widget_theme::<CheckboxStyle>(Edged);
    context.replace_widget_theme::<TextEditStyle>(Edged);
}

fn set_colours(visuals: &mut Visuals) {
    let grey = Color32::from_gray;
    let is_dark = visuals.dark_mode;
    let pick = |dark: Color32, light: Color32| if is_dark { dark } else { light };
    // Clearly apart from what is faint.
    visuals.widgets.noninteractive.fg_stroke.color = pick(grey(185), grey(60));
    visuals.weak_text_color = Some(pick(grey(140), grey(105)));
    visuals.warn_fg_color = pick(
        Color32::from_rgb(255, 180, 90),
        Color32::from_rgb(160, 80, 0),
    );
    visuals.error_fg_color = pick(
        Color32::from_rgb(255, 110, 110),
        Color32::from_rgb(190, 0, 0),
    );
    visuals.hyperlink_color = pick(
        Color32::from_rgb(90, 170, 255),
        Color32::from_rgb(0, 95, 180),
    );
}

/// Around what can be ticked, chosen or typed in, whose own colour is nearly that of the panel.
fn edge(visuals: &Visuals) -> Stroke {
    Stroke::new(
        1.0,
        Color32::from_gray(if visuals.dark_mode { 110 } else { 135 }),
    )
}

/// Draws as egui does, with an edge. Buttons do without: their text says what they are.
struct Edged;

fn with_edge<S>(args: &StyleArgs<'_>) -> S
where
    DefaultStyle: StyleProvider<S>,
{
    let mut style = args.style.clone();
    style.visuals.widgets.inactive.bg_stroke = edge(&style.visuals);
    DefaultStyle.style(&StyleArgs {
        classes: args.classes,
        state: args.state,
        style: &style,
        stack: args.stack,
        ctx: args.ctx,
    })
}

impl StyleProvider<CheckboxStyle> for Edged {
    fn style(&mut self, args: &StyleArgs<'_>) -> CheckboxStyle {
        with_edge(args)
    }
}

impl StyleProvider<TextEditStyle> for Edged {
    fn style(&mut self, args: &StyleArgs<'_>) -> TextEditStyle {
        with_edge(args)
    }
}

/// One of several choices, with an edge as a checkbox has: egui has no style for these alone.
pub fn radio(ui: &mut Ui, is_chosen: bool, text: impl Into<WidgetText>) -> Response {
    let before = ui.visuals().widgets.inactive.bg_stroke;
    ui.visuals_mut().widgets.inactive.bg_stroke = edge(ui.visuals());
    let response = ui.radio(is_chosen, text.into());
    ui.visuals_mut().widgets.inactive.bg_stroke = before;
    response
}

/// The same for a value that it sets.
pub fn radio_value<T: PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    choice: T,
    text: impl Into<WidgetText>,
) -> Response {
    let mut response = radio(ui, *value == choice, text);
    if response.clicked() && *value != choice {
        *value = choice;
        response.mark_changed();
    }
    response
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Pos2, RawInput, Rect, Shape, vec2};

    use super::*;

    /// As the guidelines define it (WCAG 2.2, "contrast ratio").
    fn contrast(one: Color32, other: Color32) -> f64 {
        let light = |colour: Color32| {
            let linear = |value: u8| match f64::from(value) / 255.0 {
                value if value <= 0.04045 => value / 12.92,
                value => ((value + 0.055) / 1.055).powf(2.4),
            };
            0.2126 * linear(colour.r()) + 0.7152 * linear(colour.g()) + 0.0722 * linear(colour.b())
        };
        let (one, other) = (light(one), light(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    fn visuals(theme: Theme) -> Visuals {
        let context = Context::default();
        set(&context);
        context.style_of(theme).visuals.clone()
    }

    #[test]
    fn what_is_written_can_be_read_in_both_themes() {
        for theme in [Theme::Dark, Theme::Light] {
            let look = visuals(theme);
            for behind in [look.panel_fill, look.window_fill, look.text_edit_bg_color()] {
                for (what, colour) in [
                    ("text", look.text_color()),
                    ("faint text", look.weak_text_color()),
                    ("a warning", look.warn_fg_color),
                    ("an error", look.error_fg_color),
                    ("a link", look.hyperlink_color),
                ] {
                    let found = contrast(colour, behind);
                    assert!(
                        found >= 4.5,
                        "{theme:?}: {what} has {found:.1} on {behind:?}"
                    );
                }
            }
            let ring = contrast(look.selection.stroke.color, look.panel_fill);
            assert!(ring >= 3.0, "{theme:?}: what has the focus has {ring:.1}");
            // What is faint is still told apart.
            let apart = contrast(look.text_color(), look.weak_text_color());
            assert!(apart > 1.5, "{theme:?}: {apart:.1}");
        }
    }

    /// The colours of the edges of circles and rectangles that are drawn for a widget.
    fn edges(theme: Theme, add: impl Fn(&mut Ui)) -> Vec<Color32> {
        let context = Context::default();
        context.set_theme(theme);
        set(&context);
        let input = || RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0))),
            ..Default::default()
        };
        // The state of a widget is that of the frame before.
        let _ = context.run_ui(input(), |ui| add(ui));
        let drawn = context.run_ui(input(), |ui| add(ui));
        let mut found = Vec::new();
        let mut left: Vec<Shape> = drawn.shapes.into_iter().map(|it| it.shape).collect();
        while let Some(shape) = left.pop() {
            match shape {
                Shape::Vec(shapes) => left.extend(shapes),
                Shape::Rect(it) if it.stroke.width > 0.0 => found.push(it.stroke.color),
                Shape::Circle(it) if it.stroke.width > 0.0 => found.push(it.stroke.color),
                _ => {}
            }
        }
        found
    }

    type Widget = fn(&mut Ui);

    #[test]
    fn what_can_be_ticked_chosen_or_typed_in_has_an_edge_that_is_seen_in_both_themes() {
        for theme in [Theme::Dark, Theme::Light] {
            let look = visuals(theme);
            let widgets: [(&str, Widget); 3] = [
                ("a checkbox", |ui| drop(ui.checkbox(&mut false, "Shade"))),
                ("a choice", |ui| drop(radio(ui, false, "Across"))),
                ("a field", |ui| {
                    drop(ui.text_edit_singleline(&mut String::new()))
                }),
            ];
            for (what, add) in widgets {
                let edges = edges(theme, add);
                let is_seen = |edge: &Color32| contrast(*edge, look.panel_fill) >= 3.0;
                assert!(edges.iter().any(is_seen), "{theme:?}: {what} has {edges:?}");
            }
        }
    }
}
