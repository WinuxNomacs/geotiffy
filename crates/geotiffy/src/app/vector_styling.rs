//! The panel "Style" for a layer of points, lines and polygons.

use std::sync::Arc;

use eframe::egui::{self, DragValue, RichText, Ui, vec2};
use geotiffy_core::{
    ColourBy, Features, Finish, Holds, Key, LayerId, MOST_FEATURE_CLASSES, PointShape, Quantity,
    Ramp, Split, VectorLayer, VectorStyle,
};

use super::layers::{Action, note};
use super::legend::{number, show_ramp};
use super::panels;
use super::styling::{Styling, choice, choose_ramp, labelled, steady};

/// The colours that numbers get until others are chosen.
const FIRST_RAMP: Ramp = Ramp::Viridis;
/// As many classes as numbers get until another count is asked for.
const FIRST_CLASSES: usize = 5;

/// What the colours of the features follow.
#[derive(Debug, Clone, PartialEq)]
enum By {
    One,
    Height,
    Column(String),
}

impl By {
    fn of(colours: &ColourBy) -> Self {
        let of = match colours {
            ColourBy::One => return By::One,
            ColourBy::Ramp { of, .. } | ColourBy::Classes { of, .. } => of,
            ColourBy::Values { column, .. } => return By::Column(column.clone()),
        };
        match of {
            Quantity::Height => By::Height,
            Quantity::Column(name) => By::Column(name.clone()),
        }
    }

    fn name(&self) -> &str {
        match self {
            By::One => "One colour",
            By::Height => "The height",
            By::Column(name) => name,
        }
    }
}

/// How what the features hold becomes colours.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Ramp,
    Classes,
    Values,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Ramp => "A ramp of colours",
            Kind::Classes => "Classes",
            Kind::Values => "A colour for each value",
        }
    }
}

pub fn shape_name(shape: PointShape) -> &'static str {
    match shape {
        PointShape::Circle => "Circles",
        PointShape::Square => "Squares",
        PointShape::Triangle => "Triangles",
        PointShape::Diamond => "Diamonds",
        PointShape::Cross => "Crosses",
    }
}

/// How many values of a column share the colour of the others, and what that was counted for.
pub struct Others {
    layer: LayerId,
    column: String,
    /// The features that were counted, which a reload replaces.
    features: usize,
    listed: usize,
    count: usize,
}

impl Styling {
    /// `features` are those of the layer, once the window has them.
    pub(super) fn show_vector(
        &mut self,
        ui: &mut Ui,
        id: LayerId,
        vector: &VectorLayer,
        features: Option<&Arc<Features>>,
        actions: &mut Vec<Action>,
    ) {
        let mut style = vector.style.clone();
        show_marks(ui, &mut style);
        ui.separator();
        if let Some(features) = features {
            self.show_colours(ui, id, vector, features, &mut style);
        }
        // Drawn anew only when something is different, and never as something that cannot be drawn.
        if style != vector.style && style.is_possible() {
            actions.push(Action::ChangeVectorStyle(id, Box::new(style)));
        }
    }

    fn show_colours(
        &mut self,
        ui: &mut Ui,
        id: LayerId,
        vector: &VectorLayer,
        features: &Arc<Features>,
        style: &mut VectorStyle,
    ) {
        let columns = &vector.info.columns;
        let holds = |name: &str| columns.iter().find(|it| it.name == name).map(|it| it.holds);
        let before = By::of(&style.colours);
        let mut by = before.clone();
        choice(ui, "Colour by:", before.name(), |ui| {
            ui.selectable_value(&mut by, By::One, By::One.name());
            if vector.info.heights.is_some() {
                ui.selectable_value(&mut by, By::Height, By::Height.name());
            }
            for column in columns {
                let other = By::Column(column.name.clone());
                ui.selectable_value(&mut by, other, &column.name);
            }
        });
        if by != before {
            style.colours = match &by {
                By::One => ColourBy::One,
                By::Height => ColourBy::ramp(features, Quantity::Height, FIRST_RAMP),
                By::Column(name) if holds(name) == Some(Holds::Text) => values(features, name),
                By::Column(name) => {
                    ColourBy::ramp(features, Quantity::Column(name.clone()), FIRST_RAMP)
                }
            };
        }
        let (of, has_numbers, has_values) = match &by {
            By::One => return,
            By::Height => (Quantity::Height, true, false),
            By::Column(name) => {
                let holds = holds(name);
                if holds.is_none() {
                    note(
                        ui,
                        "The file has no such column, so that all features have the colour of the layer.",
                    );
                }
                (
                    Quantity::Column(name.clone()),
                    holds != Some(Holds::Text),
                    holds != Some(Holds::Number),
                )
            }
        };
        let kind_before = match &style.colours {
            ColourBy::Classes { .. } => Kind::Classes,
            ColourBy::Values { .. } => Kind::Values,
            _ => Kind::Ramp,
        };
        let mut kind = kind_before;
        if has_numbers && has_values {
            choice(ui, "Show as:", kind.name(), |ui| {
                for other in [Kind::Ramp, Kind::Classes, Kind::Values] {
                    ui.selectable_value(&mut kind, other, other.name());
                }
            });
        } else if has_numbers {
            choice(ui, "Show as:", kind.name(), |ui| {
                for other in [Kind::Ramp, Kind::Classes] {
                    ui.selectable_value(&mut kind, other, other.name());
                }
            });
        }
        if kind != kind_before {
            let (ramp, is_reversed) = match &style.colours {
                ColourBy::Ramp {
                    ramp, is_reversed, ..
                }
                | ColourBy::Classes {
                    ramp, is_reversed, ..
                } => (*ramp, *is_reversed),
                _ => (FIRST_RAMP, false),
            };
            style.colours = match kind {
                Kind::Ramp => ColourBy::ramp(features, of.clone(), ramp),
                Kind::Classes => {
                    ColourBy::classes(features, of.clone(), Split::EqualSteps, FIRST_CLASSES, ramp)
                }
                Kind::Values => match &of {
                    Quantity::Column(name) => values(features, name),
                    Quantity::Height => ColourBy::One,
                },
            };
            set_reversed(&mut style.colours, is_reversed);
        }
        match &mut style.colours {
            ColourBy::One => {}
            ColourBy::Ramp {
                ramp,
                is_reversed,
                low,
                high,
                ..
            } => {
                choose_ramp(ui, ramp);
                let size = vec2(ui.available_width(), 14.0);
                show_ramp(ui, *ramp, *is_reversed, &Finish::default(), size);
                ui.checkbox(is_reversed, "The other way round");
                let speed = ((*high - *low).abs() / 200.0).max(f64::MIN_POSITIVE);
                let (lowest, highest) = (*low, *high);
                labelled(ui, "From:", |ui, label| {
                    let field = DragValue::new(low).speed(speed).range(f64::MIN..=highest);
                    ui.add(field).labelled_by(label);
                });
                labelled(ui, "To:", |ui, label| {
                    let field = DragValue::new(high).speed(speed).range(lowest..=f64::MAX);
                    ui.add(field).labelled_by(label);
                });
                let hint = "From the lowest to the highest number that the features have";
                if ui.button("All numbers").on_hover_text(hint).clicked()
                    && let Some(all) = of.range(features)
                {
                    (*low, *high) = all;
                }
            }
            ColourBy::Classes { .. } => show_classes(ui, features, &mut style.colours),
            ColourBy::Values {
                column,
                values,
                others,
            } => {
                for (index, (key, colour)) in values.iter_mut().enumerate() {
                    let text = match key {
                        Key::Text(text) => text.clone(),
                        Key::Whole(number) => number.to_string(),
                    };
                    steady(ui, ("value", index), |ui| {
                        choose_colour(ui, colour, &text);
                        ui.add(egui::Label::new(text.as_str()).truncate());
                    });
                }
                steady(ui, "others", |ui| {
                    choose_colour(ui, others, "all others");
                    ui.label(RichText::new("All others").weak());
                });
                let listed = values.len();
                let count = self.count_others(id, column, values, features);
                if count > 0 {
                    let text = match count {
                        1 => "1 more value has the colour of the others.".to_owned(),
                        _ => format!("{count} more values share the colour of the others."),
                    };
                    note(ui, &text);
                } else if listed == 0 {
                    note(ui, "The column holds nothing.");
                }
            }
        }
    }

    /// How many values the column holds that the rule gives no colour of their own. Counted once: it reads every feature.
    fn count_others(
        &mut self,
        layer: LayerId,
        column: &str,
        listed: &[(Key, [u8; 3])],
        features: &Arc<Features>,
    ) -> usize {
        let counted = Arc::as_ptr(features) as usize;
        if let Some(others) = &self.others
            && (others.layer, others.column.as_str()) == (layer, column)
            && (others.features, others.listed) == (counted, listed.len())
        {
            return others.count;
        }
        let count = match ColourBy::values(features, column) {
            Some((ColourBy::Values { values, .. }, more)) => {
                let is_left_out =
                    |(key, _): &&(Key, [u8; 3])| !listed.iter().any(|it| it.0 == *key);
                more + values.iter().filter(is_left_out).count()
            }
            _ => 0,
        };
        self.others = Some(Others {
            layer,
            column: column.to_owned(),
            features: counted,
            listed: listed.len(),
            count,
        });
        count
    }
}

/// A colour for each value of a column, or one colour when it has no values to tell apart.
fn values(features: &Features, column: &str) -> ColourBy {
    ColourBy::values(features, column).map_or(ColourBy::One, |(rule, _)| rule)
}

fn set_reversed(colours: &mut ColourBy, reversed: bool) {
    if let ColourBy::Ramp { is_reversed, .. } | ColourBy::Classes { is_reversed, .. } = colours {
        *is_reversed = reversed;
    }
}

/// The colour of the layer, and what lines, points and fills look like.
fn show_marks(ui: &mut Ui, style: &mut VectorStyle) {
    labelled(ui, "Colour:", |ui, _| {
        choose_colour(ui, &mut style.colour, "the layer");
    });
    for (label, value) in [
        ("Line width:", &mut style.width),
        ("Point size:", &mut style.size),
    ] {
        labelled(ui, label, |ui, label| {
            let field = DragValue::new(value)
                .range(0.0..=VectorStyle::WIDEST)
                .speed(0.1)
                .max_decimals(1);
            ui.add(field).labelled_by(label);
        });
    }
    choice(ui, "Points as:", shape_name(style.shape), |ui| {
        for shape in PointShape::ALL {
            ui.selectable_value(&mut style.shape, shape, shape_name(shape));
        }
    });
    labelled(ui, "Fill:", |ui, label| {
        let before = (style.fill * 100.0).round();
        let mut percent = before;
        let field = DragValue::new(&mut percent)
            .range(0.0..=100.0)
            .speed(0.5)
            .max_decimals(0)
            .suffix(" %");
        ui.add(field)
            .on_hover_text("How much of what lies below the inside of a polygon hides")
            .labelled_by(label);
        // A fill between two whole numbers stays what it is until another is asked for.
        if percent != before {
            style.fill = percent / 100.0;
        }
    });
}

fn show_classes(ui: &mut Ui, features: &Features, colours: &mut ColourBy) {
    let ColourBy::Classes {
        of,
        ramp,
        is_reversed,
        split,
        limits,
    } = colours
    else {
        return;
    };
    let name = |split: Split| match split {
        Split::EqualSteps => "Equal steps",
        Split::EqualCounts => "Equal numbers of features",
        Split::Typed => "Typed in",
    };
    let (split_before, count_before) = (*split, limits.len() + 1);
    let mut count = count_before;
    choice(ui, "Limits:", name(*split), |ui| {
        for other in [Split::EqualSteps, Split::EqualCounts, Split::Typed] {
            ui.selectable_value(split, other, name(other));
        }
    });
    labelled(ui, "Classes:", |ui, label| {
        let field = DragValue::new(&mut count)
            .range(1..=MOST_FEATURE_CLASSES)
            .speed(0.05);
        ui.add(field).labelled_by(label);
    });
    choose_ramp(ui, ramp);
    ui.checkbox(is_reversed, "The other way round");
    // Limits that are typed stay until another count is asked for.
    let is_found_anew = count != count_before || (*split != split_before && *split != Split::Typed);
    if is_found_anew {
        let found = ColourBy::classes(features, of.clone(), *split, count, *ramp);
        if let ColourBy::Classes { limits: found, .. } = found {
            *limits = found;
        }
    }
    ui.separator();
    let shown = ColourBy::class_colours(*ramp, *is_reversed, limits.len() + 1);
    let spread = match (limits.first(), limits.last()) {
        (Some(first), Some(last)) if last > first => last - first,
        _ => 1.0,
    };
    let around = limits.clone();
    for (class, colour) in shown.into_iter().enumerate() {
        steady(ui, ("class", class), |ui| {
            show_colour(ui, colour);
            let Some(below) = class.checked_sub(1) else {
                ui.label(RichText::new("lowest").weak());
                return;
            };
            if *split != Split::Typed {
                ui.label(format!("from {}", number(around[below], spread)));
                return;
            }
            // Between its neighbours.
            let least = below.checked_sub(1).map_or(f64::MIN, |it| around[it]);
            let most = around.get(class).copied().unwrap_or(f64::MAX);
            let field = DragValue::new(&mut limits[below])
                .speed(spread / 200.0)
                .range(least..=most)
                .prefix("from ");
            let field = ui.add(field);
            let value = limits[below];
            field.widget_info(|| {
                let mut info = egui::WidgetInfo::drag_value(field.enabled(), value);
                info.label = Some(format!("Lower limit of class {}", class + 1));
                info
            });
        });
    }
}

fn show_colour(ui: &mut Ui, [red, green, blue]: [u8; 3]) {
    let size = vec2(
        ui.spacing().interact_size.y * 1.5,
        ui.spacing().interact_size.y,
    );
    let (place, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let colour = egui::Color32::from_rgb(red, green, blue);
    ui.painter().rect_filled(place, 2.0, colour);
}

fn choose_colour(ui: &mut Ui, colour: &mut [u8; 3], of: &str) {
    let button = ui.color_edit_button_srgb(colour);
    panels::name(&button, &format!("Colour of {of}"));
}
