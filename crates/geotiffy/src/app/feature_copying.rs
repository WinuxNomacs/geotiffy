//! Copying the selected features of a vector layer (Ctrl+C), and putting them into the layer being edited (Ctrl+V), this one
//! or another: with their shapes, placed in the coordinates of that layer, and their values in the columns of the same name.

use eframe::egui;
use geotiffy_core::{
    Crs, Holds, LayerData, LayerId, NewFeature, ShapeCorners, VectorEdit, convert_points,
};

use super::feature_editing::FeatureStep;
use super::table::typed_text;
use super::{App, EDIT, TABLE};

/// Features copied, as they were then.
pub struct CopiedFeatures {
    /// What the clipboard got: while it holds this, it holds these features.
    pub(super) text: String,
    /// The coordinate system of their corners, if the layer had one.
    crs: Option<Crs>,
    features: Vec<Copied>,
}

struct Copied {
    shapes: Vec<ShapeCorners>,
    /// By the name of the column.
    values: Vec<(String, String)>,
}

/// A value as a column of a kind takes it, or `None` when it does not fit.
fn fitted(value: &str, holds: Holds) -> Option<String> {
    let trimmed = value.trim();
    match holds {
        Holds::Text => Some(value.to_owned()),
        Holds::Whole if trimmed.parse::<i64>().is_ok() => Some(trimmed.to_owned()),
        Holds::Whole => {
            let number = trimmed.parse::<f64>().ok().filter(|it| it.is_finite())?;
            let rounded = number.round();
            (rounded.abs() < 9e15).then(|| (rounded as i64).to_string())
        }
        Holds::Number => (trimmed.parse::<f64>().ok())
            .filter(|it| it.is_finite())
            .map(|_| trimmed.to_owned()),
    }
}

impl App {
    /// The vector layer that copying and pasting are about: that of the panel "Edit", or else that of the panel "Table".
    fn layer_to_copy(&self) -> Option<LayerId> {
        let in_editor = (self.panels_open[EDIT])
            .then(|| self.editing.features())
            .flatten();
        let in_table = (self.panels_open[TABLE])
            .then_some(self.table.layer)
            .flatten();
        in_editor
            .or(in_table)
            .filter(|layer| self.vectors.contains_key(layer))
    }

    /// The coordinate system that the corners of a vector layer are in, if it has one.
    fn features_crs(&self, layer: LayerId) -> Option<Crs> {
        let shown = self.vectors.get(&layer)?;
        (shown.features.info().crs.clone()).or_else(|| match &self.map.layer(layer)?.data {
            LayerData::Vector(vector) => vector.assumed.clone(),
            _ => None,
        })
    }

    /// Ctrl+C and Ctrl+V, which the window gets as the events of the clipboard, while nothing is typed in.
    pub(super) fn use_clipboard(&mut self, context: &egui::Context) {
        if self.question.is_some() || context.memory(|memory| memory.focused().is_some()) {
            return;
        }
        let (copies, pasted) = context.input(|input| {
            let copies = (input.events.iter()).any(|event| matches!(event, egui::Event::Copy));
            let pasted = input.events.iter().find_map(|event| match event {
                egui::Event::Paste(text) => Some(text.clone()),
                _ => None,
            });
            (copies, pasted)
        });
        let Some(layer) = self.layer_to_copy() else {
            return;
        };
        if copies {
            self.copy_features(layer, context);
        }
        if let Some(text) = pasted {
            self.paste_features(layer, &text, context);
        }
    }

    fn copy_features(&mut self, layer: LayerId, context: &egui::Context) {
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        let rows = shown.selected.in_order();
        if rows.is_empty() {
            return;
        }
        let features = &shown.features;
        let columns = &features.info().columns;
        let copied: Vec<Copied> = (rows.iter())
            .map(|&row| Copied {
                shapes: features.shape_corners(row),
                values: (columns.iter().enumerate())
                    .filter(|(column, _)| features.entry(row, *column).is_some())
                    .map(|(column, it)| (it.name.clone(), typed_text(features, row, column)))
                    .collect(),
            })
            .collect();
        let name = self
            .map
            .layer(layer)
            .map_or("", |layer| layer.name.as_str());
        let text = match copied.len() {
            1 => format!("1 feature of {name}, copied in Geotiffy"),
            count => format!("{count} features of {name}, copied in Geotiffy"),
        };
        context.copy_text(text.clone());
        self.copied_features = Some(CopiedFeatures {
            text,
            crs: self.features_crs(layer),
            features: copied,
        });
    }

    /// Puts the features copied into the layer, if it is being edited and the clipboard still holds them. They are selected.
    fn paste_features(&mut self, layer: LayerId, text: &str, context: &egui::Context) {
        let Some(copied) = &self.copied_features else {
            return;
        };
        if copied.text != text {
            return;
        }
        let target = self.features_crs(layer);
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        let Some(edits) = &shown.edits else {
            return;
        };
        if edits.is_working() {
            return;
        }
        let columns = &shown.features.info().columns;
        let mut left_empty = 0;
        let mut features = Vec::with_capacity(copied.features.len());
        for feature in &copied.features {
            let mut shapes = feature.shapes.clone();
            if let (Some(from), Some(to)) = (&copied.crs, &target) {
                let places: Vec<(f64, f64)> = (shapes.iter())
                    .flat_map(|shape| &shape.rings)
                    .flatten()
                    .map(|corner| (corner.x, corner.y))
                    .collect();
                let converted = convert_points(from, to, &places).ok();
                let converted: Option<Vec<(f64, f64)>> =
                    converted.and_then(|places| places.into_iter().collect());
                let Some(converted) = converted else {
                    let edits = self
                        .vectors
                        .get_mut(&layer)
                        .and_then(|it| it.edits.as_mut());
                    if let Some(edits) = edits {
                        edits.said = Some(Err(
                            "The features copied have no place in the coordinate system of this layer.".into(),
                        ));
                    }
                    return;
                };
                let corners = shapes
                    .iter_mut()
                    .flat_map(|shape| &mut shape.rings)
                    .flatten();
                for (corner, (x, y)) in corners.zip(converted) {
                    (corner.x, corner.y) = (x, y);
                }
            }
            let mut values = Vec::new();
            for (name, value) in &feature.values {
                let Some(column) = columns.iter().position(|column| column.name == *name) else {
                    continue;
                };
                match fitted(value, columns[column].holds) {
                    Some(value) => values.push((column, value)),
                    None => left_empty += 1,
                }
            }
            features.push(NewFeature { shapes, values });
        }
        let count = shown.features.len();
        let select = (count..count + features.len()).collect();
        let said = match left_empty {
            0 => None,
            1 => Some("1 value did not fit its column, and was left out.".to_owned()),
            many => Some(format!(
                "{many} values did not fit their columns, and were left out."
            )),
        };
        let step = FeatureStep::Shapes {
            edit: VectorEdit::Add { features },
            select,
            ground: None,
        };
        self.edit_features(layer, step, context);
        if let (Some(said), Some(edits)) = (
            said,
            (self.vectors.get_mut(&layer)).and_then(|it| it.edits.as_mut()),
        ) {
            edits.note_after(said);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_goes_into_a_column_of_another_kind_only_where_it_fits() {
        assert_eq!(fitted(" 12 ", Holds::Whole).as_deref(), Some("12"));
        assert_eq!(fitted("2.6", Holds::Whole).as_deref(), Some("3"));
        assert_eq!(fitted("road", Holds::Whole), None);
        assert_eq!(fitted("1e300", Holds::Whole), None);
        assert_eq!(fitted("2.5", Holds::Number).as_deref(), Some("2.5"));
        assert_eq!(fitted("inf", Holds::Number), None);
        assert_eq!(fitted(" road ", Holds::Text).as_deref(), Some(" road "));
    }
}
