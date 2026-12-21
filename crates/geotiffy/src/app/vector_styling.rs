//! The panel "Style" for a layer of points, lines and polygons.

use std::sync::Arc;

use eframe::egui::{self, DragValue, RichText, Ui, vec2};
use geotiffy_core::{
    ColourBy, Features, Finish, HIGHEST_RAISE, Holds, In3d, Key, Label, LayerId,
    MOST_FEATURE_CLASSES, PointShape, Quantity, Raise, Ramp, Split, VectorLayer, VectorStyle,
};

use super::labels::Told;

use super::layers::{Action, note, warning};
use super::legend::{number, show_ramp};
use super::panels;
use super::styling::{Styling, choice, choose_ramp, file_buttons, labelled, steady};

/// The colours that numbers get until others are chosen.
const FIRST_RAMP: Ramp = Ramp::Viridis;
/// As many classes as numbers get until another count is asked for.
const FIRST_CLASSES: usize = 5;
/// How high polygons are raised until another height is asked for, in the units of the heights.
const FIRST_RAISE: f64 = 10.0;

/// What the colours of the features follow.
#[derive(Debug, Clone, PartialEq)]
enum By {
    One,
    /// As the file says, as a KML does with its styles.
    File,
    Height,
    Column(String),
}

impl By {
    fn of(colours: &ColourBy) -> Self {
        let of = match colours {
            ColourBy::One => return By::One,
            ColourBy::File => return By::File,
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
            By::File => "As the file says",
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
    /// The values that have a colour of their own: a style from elsewhere can list as many, and others.
    listed: Vec<Key>,
    count: usize,
}

impl Styling {
    /// `features` are those of the layer, once the window has them, with what its labels came to in the view, and `others`
    /// the other layers of the kind.
    pub(super) fn show_vector(
        &mut self,
        ui: &mut Ui,
        id: LayerId,
        vector: &VectorLayer,
        features: Option<(&Arc<Features>, Option<&Told>)>,
        others: &[(LayerId, &str)],
        actions: &mut Vec<Action>,
    ) {
        let mut style = vector.style.clone();
        show_marks(ui, &mut style);
        ui.separator();
        if let Some((features, labels)) = features {
            self.show_colours(ui, id, vector, features, &mut style);
            ui.separator();
            show_labels(ui, vector, features, &mut style, labels);
        }
        ui.separator();
        show_in_3d(ui, vector, &mut style);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            file_buttons(ui, id, true, actions);
            if !others.is_empty() {
                ui.menu_button("Copy to", |ui| {
                    for (other, name) in others {
                        if ui.button(*name).clicked() {
                            let copied = Box::new(vector.style.clone());
                            actions.push(Action::ChangeVectorStyle(*other, copied));
                            ui.close();
                        }
                    }
                });
            }
        });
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
            // Only a file that gives its features looks of their own, or a style from elsewhere that asks for them.
            if features.info().styled > 0 || before == By::File {
                ui.selectable_value(&mut by, By::File, By::File.name());
            }
            if vector.info.heights.is_some() {
                ui.selectable_value(&mut by, By::Height, By::Height.name());
            }
            for column in columns {
                let other = By::Column(column.name.clone());
                // A rule keeps names up to a length.
                if is_kept(&column.name) {
                    ui.selectable_value(&mut by, other, &column.name);
                } else {
                    let entry = egui::Button::selectable(false, &column.name);
                    ui.add_enabled(false, entry)
                        .on_disabled_hover_text("The name is too long to colour by");
                }
            }
        });
        if by != before {
            style.colours = match &by {
                By::One => ColourBy::One,
                By::File => ColourBy::File,
                By::Height => ColourBy::ramp(features, Quantity::Height, FIRST_RAMP),
                By::Column(name) if holds(name) == Some(Holds::Text) => {
                    (self.values(id, features, name)).unwrap_or_else(|| style.colours.clone())
                }
                By::Column(name) => {
                    ColourBy::ramp(features, Quantity::Column(name.clone()), FIRST_RAMP)
                }
            };
            // What could not be made leaves what was there.
            by = By::of(&style.colours);
        }
        let (of, has_numbers, has_values) = match &by {
            By::One => return,
            By::File => {
                let text = match features.info().styled {
                    0 => {
                        "The file gives no feature a look of its own, so that all have the colour of the layer."
                    }
                    _ => {
                        "Each feature has the colours and width that its file gives it. What the file leaves out is as above."
                    }
                };
                note(ui, text);
                return;
            }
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
                    matches!(holds, Some(Holds::Text | Holds::Whole)),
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
        } else if kind_before != Kind::Values {
            // A rule from elsewhere, for a column that held numbers there.
            note(
                ui,
                "The column holds text, so that all features have the colour of the layer.",
            );
            choice(ui, "Show as:", kind.name(), |ui| {
                for other in [kind_before, Kind::Values] {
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
                    Quantity::Column(name) => {
                        (self.values(id, features, name)).unwrap_or_else(|| style.colours.clone())
                    }
                    Quantity::Height => style.colours.clone(),
                },
            };
            set_reversed(&mut style.colours, is_reversed);
        }
        match &mut style.colours {
            ColourBy::One | ColourBy::File => {}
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
                let speed = speed(*low, *high);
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
            ColourBy::Classes { .. } => {
                let counted = (id, Arc::as_ptr(features) as usize);
                show_classes(ui, features, &mut style.colours, counted, &mut self.asked);
            }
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

    /// A colour for each value of a column, with how many values share the colour of the others kept for the panel.
    /// `None` when the column has no values that can each have one.
    fn values(
        &mut self,
        layer: LayerId,
        features: &Arc<Features>,
        column: &str,
    ) -> Option<ColourBy> {
        let (rule, count) = ColourBy::values(features, column)?;
        let listed = match &rule {
            ColourBy::Values { values, .. } => keys(values),
            _ => Vec::new(),
        };
        self.others = Some(Others {
            layer,
            column: column.to_owned(),
            features: Arc::as_ptr(features) as usize,
            listed,
            count,
        });
        Some(rule)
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
            && others.features == counted
            && (others.listed.iter()).eq(listed.iter().map(|(key, _)| key))
        {
            return others.count;
        }
        let count = match ColourBy::values(features, column) {
            Some((ColourBy::Values { values, .. }, more)) => {
                // Counted here for a rule that came from elsewhere.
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
            listed: keys(listed),
            count,
        });
        count
    }
}

fn keys(values: &[(Key, [u8; 3])]) -> Vec<Key> {
    values.iter().map(|(key, _)| key.clone()).collect()
}

/// Whether a rule can name a column.
fn is_kept(column: &str) -> bool {
    let rule = ColourBy::Values {
        column: column.to_owned(),
        values: Vec::new(),
        others: [0; 3],
    };
    rule.is_possible()
}

/// How far a drag of one point moves a number between two others: a part of what lies between them, or of the numbers
/// themselves when nothing does. In parts, since the highest less the lowest can be more than a number holds.
fn speed(low: f64, high: f64) -> f64 {
    let speed = (high / 200.0 - low / 200.0).abs();
    match speed > 0.0 {
        true => speed,
        false => low.abs().max(1.0) / 200.0,
    }
}

/// What was last asked of the numbers of a layer: its features, how they were split, and into how many classes, with the
/// limits that were found. Limits that came from elsewhere since are no answer to it.
pub type Asked = ((LayerId, usize), Split, usize, Vec<f64>);

fn set_reversed(colours: &mut ColourBy, reversed: bool) {
    if let ColourBy::Ramp { is_reversed, .. } | ColourBy::Classes { is_reversed, .. } = colours {
        *is_reversed = reversed;
    }
}

/// What is written at the features, how large and in which colour.
fn show_labels(
    ui: &mut Ui,
    vector: &VectorLayer,
    features: &Features,
    style: &mut VectorStyle,
    counts: Option<&Told>,
) {
    const NONE: &str = "None";
    let name = |by: &Quantity| match by {
        Quantity::Height => By::Height.name().to_owned(),
        Quantity::Column(name) => name.clone(),
    };
    let before = style.label.as_ref().map(|label| label.by.clone());
    let mut by = before.clone();
    let chosen = before.as_ref().map_or(NONE.to_owned(), name);
    choice(ui, "Label by:", &chosen, |ui| {
        ui.selectable_value(&mut by, None, NONE);
        if vector.info.heights.is_some() {
            let height = Some(Quantity::Height);
            ui.selectable_value(&mut by, height, By::Height.name());
        }
        for column in &vector.info.columns {
            // A style keeps names up to a length.
            if is_kept(&column.name) {
                let other = Some(Quantity::Column(column.name.clone()));
                ui.selectable_value(&mut by, other, &column.name);
            } else {
                let entry = egui::Button::selectable(false, &column.name);
                ui.add_enabled(false, entry)
                    .on_disabled_hover_text("The name is too long to label by");
            }
        }
    });
    if by != before {
        // The size and the colour stay when the labels are of something else.
        style.label = by.map(|by| match style.label.take() {
            Some(label) => Label { by, ..label },
            None => Label::new(by),
        });
    }
    let Some(label) = &mut style.label else {
        return;
    };
    labelled(ui, "Text size:", |ui, id| {
        let field = DragValue::new(&mut label.size)
            .range(Label::SMALLEST..=Label::LARGEST)
            .speed(0.1)
            .max_decimals(0);
        ui.add(field).labelled_by(id);
    });
    labelled(ui, "Text colour:", |ui, _| {
        choose_colour(ui, &mut label.colour, "the labels");
    });
    if !label.is_in(features) {
        note(
            ui,
            "The file has no such column, so that the layer has no labels.",
        );
        return;
    }
    match counts {
        Some(Ok(counts)) => {
            if counts.left_out > 0 {
                let count = counts.left_out;
                let are = if count == 1 { "label is" } else { "labels are" };
                note(
                    ui,
                    &format!(
                        "{count} {are} left out here, to keep the others readable. Zoom in to see more."
                    ),
                );
            }
            if counts.with_unknown_letters > 0 {
                let count = counts.with_unknown_letters;
                let have = if count == 1 {
                    "label has"
                } else {
                    "labels have"
                };
                note(
                    ui,
                    &format!(
                        "{count} {have} letters that the built-in font lacks. They show as small boxes."
                    ),
                );
            }
        }
        Some(Err(message)) => warning(ui, message),
        None => {}
    }
}

/// Where the 3D view draws the features: at their heights, on the ground, or polygons raised from it.
fn show_in_3d(ui: &mut Ui, vector: &VectorLayer, style: &mut VectorStyle) {
    const AT_HEIGHTS: &str = "At their heights";
    const ON_GROUND: &str = "On the ground";
    const RAISED: &str = "Polygons raised";
    let info = &vector.info;
    let chosen = match &style.in_3d {
        In3d::AtHeights => AT_HEIGHTS,
        In3d::OnGround => ON_GROUND,
        In3d::Raised(_) => RAISED,
    };
    let mut in_3d = style.in_3d.clone();
    choice(ui, "In 3D:", chosen, |ui| {
        let hint = "Features with a height at every corner are drawn at them; the others lie on the ground";
        let at = ui.selectable_label(matches!(in_3d, In3d::AtHeights), AT_HEIGHTS);
        if at.on_hover_text(hint).clicked() {
            in_3d = In3d::AtHeights;
        }
        let hint = "All features lie on the ground, as on the flat map";
        let on = ui.selectable_label(matches!(in_3d, In3d::OnGround), ON_GROUND);
        if on.on_hover_text(hint).clicked() {
            in_3d = In3d::OnGround;
        }
        let hint = "Polygons stand on the lowest ground under their corners, with walls and a roof";
        let is_raised = matches!(in_3d, In3d::Raised(_));
        let raised = egui::Button::selectable(is_raised, RAISED);
        let raised = ui.add_enabled(info.polygons > 0, raised);
        let raised = raised
            .on_hover_text(hint)
            .on_disabled_hover_text("The layer has no polygons");
        if raised.clicked() && !is_raised {
            in_3d = In3d::Raised(Raise::By(FIRST_RAISE));
        }
    });
    if let In3d::Raised(raise) = &mut in_3d {
        const A_HEIGHT: &str = "A height";
        let chosen = match raise {
            Raise::By(_) => A_HEIGHT.to_owned(),
            Raise::Column(name) => name.clone(),
        };
        let mut picked = None;
        choice(ui, "Raised by:", &chosen, |ui| {
            let by = ui.selectable_label(matches!(raise, Raise::By(_)), A_HEIGHT);
            if by.on_hover_text("The same for all").clicked() {
                picked = Some(Raise::By(FIRST_RAISE));
            }
            for column in &info.columns {
                let is_it = matches!(raise, Raise::Column(name) if *name == column.name);
                // A style keeps names up to a length.
                if is_kept(&column.name) {
                    let label = ui.selectable_label(is_it, &column.name);
                    if label.clicked() && !is_it {
                        picked = Some(Raise::Column(column.name.clone()));
                    }
                } else {
                    let entry = egui::Button::selectable(false, &column.name);
                    ui.add_enabled(false, entry)
                        .on_disabled_hover_text("The name is too long to raise by");
                }
            }
        });
        if let Some(picked) = picked
            && !matches!((&picked, &*raise), (Raise::By(_), Raise::By(_)))
        {
            *raise = picked;
        }
        match raise {
            Raise::By(height) => {
                labelled(ui, "Height:", |ui, label| {
                    let field = DragValue::new(height)
                        .range(0.1..=HIGHEST_RAISE)
                        .speed(0.5)
                        .max_decimals(1);
                    ui.add(field)
                        .on_hover_text("In the units of the heights of the ground")
                        .labelled_by(label);
                });
            }
            Raise::Column(_) => note(
                ui,
                "Each polygon is raised by its number there, in the units of the heights of the ground. Those without one \
                 are drawn at their heights.",
            ),
        }
    }
    if matches!(in_3d, In3d::AtHeights) && info.heights.is_none() {
        note(
            ui,
            "The file has no heights, so that it lies on the ground.",
        );
    }
    style.in_3d = in_3d;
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

/// `counted` are the layer and its features, and `asked` what was last found out for them: numbers that do not differ
/// enough give fewer classes than asked for, and are not read again for the same count while the pointer moves.
fn show_classes(
    ui: &mut Ui,
    features: &Features,
    colours: &mut ColourBy,
    counted: (LayerId, usize),
    asked: &mut Option<Asked>,
) {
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
    if *split == Split::Typed {
        // Limits that are typed stay: fewer classes lose the highest ones, and more go on in the last step.
        *asked = None;
        limits.truncate(count - 1);
        while limits.len() < count - 1 {
            let next = match limits[..] {
                [.., before, last] => last + (last - before),
                [only] => only + 1.0,
                [] => (of.range(features)).map_or(0.0, |(low, high)| low / 2.0 + high / 2.0),
            };
            let rises = limits.last().is_none_or(|last| next > *last);
            if !(rises && next.is_finite()) {
                break;
            }
            limits.push(next);
        }
    } else if (count != count_before || *split != split_before)
        && !(asked.as_ref()).is_some_and(|(of, split_then, count_then, found)| {
            (*of, *split_then, *count_then) == (counted, *split, count) && found == limits
        })
    {
        let found = ColourBy::classes(features, of.clone(), *split, count, *ramp);
        if let ColourBy::Classes { limits: found, .. } = found {
            *limits = found;
        }
        *asked = Some((counted, *split, count, limits.clone()));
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
            // And never at one of them, which would leave a class without numbers.
            let field = DragValue::new(&mut limits[below])
                .speed(speed(
                    least.max(around[0]),
                    most.min(around[around.len() - 1]),
                ))
                .range(least.next_up()..=most.next_down())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_moves_a_number_also_when_nothing_or_too_much_lies_between_the_limits() {
        assert_eq!(speed(0.0, 10.0), 0.05);
        assert_eq!(speed(3.0, 3.0), 0.015);
        assert_eq!(speed(0.0, 0.0), 0.005);
        let widest = speed(-f64::MAX, f64::MAX);
        assert!(widest.is_finite() && widest > 1e305, "{widest}");
    }

    #[test]
    fn a_rule_names_columns_up_to_a_length() {
        assert!(is_kept("trees") && is_kept(&"n".repeat(1000)));
        assert!(!is_kept(&"n".repeat(1001)));
    }
}
