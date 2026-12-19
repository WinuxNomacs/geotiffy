//! How the rule for the colours of features is written down, in projects and in files of their own.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::classes::Split;
use crate::feature_colours::{ColourBy, Key, Quantity};
use crate::placed_features::VectorStyle;
use crate::ramps::Ramp;

/// What the colours of features follow from: the numbers of a column or the heights by a ramp, or by classes when there
/// are `classes`, or the values of a column each by its own colour.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ColourDocument {
    /// The name of a column. Without it, the heights.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    column: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ramp: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    reversed: bool,
    /// The numbers at the first and at the last colour of the ramp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    classes: Option<ClassesDocument>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    values: Option<Vec<ValueDocument>>,
    /// The colour of the values that are not listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    others: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClassesDocument {
    /// `equal_steps`, `equal_counts` or `typed`: how the limits were found.
    split: String,
    /// Where one class ends and the next begins, rising.
    limits: Vec<f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ValueDocument {
    /// A text or a whole number.
    value: Value,
    colour: String,
}

const SPLITS: [(Split, &str); 3] = [
    (Split::EqualSteps, "equal_steps"),
    (Split::EqualCounts, "equal_counts"),
    (Split::Typed, "typed"),
];

fn colour_text([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

impl ColourDocument {
    /// `None` for one colour, which needs no rule.
    pub(crate) fn of(rule: &ColourBy) -> Option<Self> {
        let column = |of: &Quantity| match of {
            Quantity::Column(name) => Some(name.clone()),
            Quantity::Height => None,
        };
        let empty = |column: Option<String>| ColourDocument {
            column,
            ramp: None,
            reversed: false,
            range: None,
            classes: None,
            values: None,
            others: None,
        };
        Some(match rule {
            ColourBy::One => return None,
            ColourBy::Ramp {
                of,
                ramp,
                is_reversed,
                low,
                high,
            } => ColourDocument {
                ramp: Some(ramp.name().to_owned()),
                reversed: *is_reversed,
                range: Some([*low, *high]),
                ..empty(column(of))
            },
            ColourBy::Classes {
                of,
                ramp,
                is_reversed,
                split,
                limits,
            } => {
                let split = SPLITS.iter().find(|(other, _)| other == split);
                ColourDocument {
                    ramp: Some(ramp.name().to_owned()),
                    reversed: *is_reversed,
                    classes: Some(ClassesDocument {
                        split: split.map_or("typed", |(_, name)| name).to_owned(),
                        limits: limits.clone(),
                    }),
                    ..empty(column(of))
                }
            }
            ColourBy::Values {
                column,
                values,
                others,
            } => {
                let value = |(key, colour): &(Key, [u8; 3])| ValueDocument {
                    value: match key {
                        Key::Text(text) => Value::from(text.as_str()),
                        Key::Whole(number) => Value::from(*number),
                    },
                    colour: colour_text(*colour),
                };
                ColourDocument {
                    values: Some(values.iter().map(value).collect()),
                    others: Some(colour_text(*others)),
                    ..empty(Some(column.clone()))
                }
            }
        })
    }

    /// The rule that it holds. Says what is wrong with it otherwise, to follow the name of what holds it.
    pub(crate) fn rule(self) -> Result<ColourBy, &'static str> {
        let colour = |text: &str| {
            VectorStyle::colour_from(text).ok_or("has a colour that is not written as #rrggbb")
        };
        let ramp = |name: &Option<String>| {
            let name = name
                .as_deref()
                .ok_or("gives colours by numbers without a ramp")?;
            Ramp::named(name).ok_or("names a ramp that this version of Geotiffy does not know")
        };
        let rule = match (self.values, self.classes, self.range) {
            (Some(values), None, None) if self.ramp.is_none() && !self.reversed => {
                let key = |value: &Value| match value {
                    Value::String(text) => Ok(Key::Text(text.clone())),
                    Value::Number(number) => (number.as_i64().map(Key::Whole))
                        .ok_or("gives a colour to a number that is not whole"),
                    _ => Err("gives a colour to what is neither a text nor a whole number"),
                };
                let value =
                    |value: &ValueDocument| Ok((key(&value.value)?, colour(&value.colour)?));
                ColourBy::Values {
                    column: self
                        .column
                        .ok_or("gives colours to values without a column")?,
                    values: values
                        .iter()
                        .map(value)
                        .collect::<Result<_, &'static str>>()?,
                    others: colour(self.others.as_deref().unwrap_or("#808080"))?,
                }
            }
            (None, classes, range) if self.others.is_none() => {
                let of = self.column.map_or(Quantity::Height, Quantity::Column);
                let (ramp, is_reversed) = (ramp(&self.ramp)?, self.reversed);
                match (classes, range) {
                    (Some(classes), None) => {
                        let split = SPLITS.iter().find(|(_, name)| *name == classes.split);
                        ColourBy::Classes {
                            of,
                            ramp,
                            is_reversed,
                            split: split
                                .ok_or("has classes that were found in a way it does not say")?
                                .0,
                            limits: classes.limits,
                        }
                    }
                    (None, Some([low, high])) => ColourBy::Ramp {
                        of,
                        ramp,
                        is_reversed,
                        low,
                        high,
                    },
                    _ => {
                        return Err(
                            "gives colours by a ramp and by classes at once, or by neither",
                        );
                    }
                }
            }
            _ => return Err("gives colours in more than one way at once"),
        };
        match rule.is_possible() {
            true => Ok(rule),
            false => Err("gives colours by a rule that makes no sense"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn again(rule: &ColourBy) -> ColourBy {
        let text = serde_json::to_string(&ColourDocument::of(rule).unwrap()).unwrap();
        let read: ColourDocument = serde_json::from_str(&text).unwrap();
        read.rule().unwrap()
    }

    fn problem(text: &str) -> &'static str {
        let read: ColourDocument = serde_json::from_str(text).unwrap();
        read.rule().unwrap_err()
    }

    #[test]
    fn every_rule_comes_back_as_it_was_written() {
        let ramp = ColourBy::Ramp {
            of: Quantity::Column("yield".into()),
            ramp: Ramp::Batlow,
            is_reversed: true,
            low: -1.5,
            high: 20.0,
        };
        let classes = ColourBy::Classes {
            of: Quantity::Height,
            ramp: Ramp::Viridis,
            is_reversed: false,
            split: Split::EqualCounts,
            limits: vec![1.0, 2.5],
        };
        let values = ColourBy::Values {
            column: "kind".into(),
            values: vec![
                (Key::Whole(-3), [1, 2, 3]),
                (Key::Text("oak".into()), [255, 0, 128]),
            ],
            others: [9, 9, 9],
        };
        for rule in [ramp, classes, values] {
            assert_eq!(again(&rule), rule);
        }
        assert!(ColourDocument::of(&ColourBy::One).is_none());
        let text = serde_json::to_string(&ColourDocument::of(&ColourBy::Classes {
            of: Quantity::Height,
            ramp: Ramp::Grey,
            is_reversed: false,
            split: Split::Typed,
            limits: vec![5.0],
        }))
        .unwrap();
        assert_eq!(
            text,
            r#"{"ramp":"grey","classes":{"split":"typed","limits":[5.0]}}"#
        );
    }

    #[test]
    fn a_rule_that_is_damaged_says_what_is_wrong() {
        for (text, wrong) in [
            (r##"{"column": "a"}"##, "without a ramp"),
            (r##"{"column": "a", "ramp": "viridis"}"##, "or by neither"),
            (
                r##"{"ramp": "viridis", "range": [0, 1], "classes": {"split": "typed", "limits": []}}"##,
                "at once",
            ),
            (r##"{"ramp": "rainbow", "range": [0, 1]}"##, "does not know"),
            (
                r##"{"column": "a", "ramp": "grey", "values": []}"##,
                "more than one way",
            ),
            (
                r##"{"column": "a", "reversed": true, "values": []}"##,
                "more than one way",
            ),
            (
                r##"{"column": "a", "values": [{"value": "x", "colour": "#000000"}, {"value": "x", "colour": "#ffffff"}]}"##,
                "makes no sense",
            ),
            (r##"{"ramp": "grey", "range": [2, 1]}"##, "makes no sense"),
            (
                r##"{"ramp": "grey", "classes": {"split": "typed", "limits": [2, 1]}}"##,
                "makes no sense",
            ),
            (
                r##"{"ramp": "grey", "classes": {"split": "halves", "limits": [1]}}"##,
                "does not say",
            ),
            (r##"{"values": []}"##, "without a column"),
            (
                r##"{"column": "a", "values": [{"value": 1.5, "colour": "#000000"}]}"##,
                "not whole",
            ),
            (
                r##"{"column": "a", "values": [{"value": true, "colour": "#000000"}]}"##,
                "neither a text",
            ),
            (
                r##"{"column": "a", "values": [{"value": "x", "colour": "red"}]}"##,
                "#rrggbb",
            ),
            (
                r##"{"column": "a", "values": [], "others": "grey"}"##,
                "#rrggbb",
            ),
            (
                r##"{"column": "a", "values": [], "range": [0, 1]}"##,
                "more than one way",
            ),
            (
                r##"{"ramp": "grey", "range": [0, 1], "others": "#000000"}"##,
                "more than one way",
            ),
        ] {
            assert!(problem(text).contains(wrong), "{text}: {}", problem(text));
        }
        assert!(serde_json::from_str::<ColourDocument>(r#"{"hologram": 1}"#).is_err());
    }
}
