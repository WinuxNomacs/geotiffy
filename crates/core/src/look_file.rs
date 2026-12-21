//! How the look of points, lines and polygons is written down, in projects and in style files of its own.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::classes::Split;
use crate::error::{Error, Result, printable};
use crate::feature_colours::{ColourBy, Key, Quantity};
use crate::features_3d::{In3d, Raise};
use crate::labels::Label;
use crate::new_file::{NewFile, with_suffix};
use crate::placed_features::{PointShape, VectorStyle};
use crate::ramps::Ramp;
use crate::style_file::STYLE_SUFFIX;

/// Raised when an older program could not read the file any more.
const VERSION: u32 = 1;

/// The longest name of a layer that becomes part of the name of its style file: names of files have their limits.
const MOST_LETTERS: usize = 100;

/// Far more than the largest look that can be made.
const MOST_BYTES: u64 = 4 * 1024 * 1024;

impl VectorStyle {
    /// Where the style of a file of points, lines and polygons is kept, so that the file opens with it.
    pub fn beside(file: &Path) -> PathBuf {
        with_suffix(file, STYLE_SUFFIX)
    }

    /// Writes the style as a file. A failure leaves an existing one as it was. `sources` are never replaced.
    pub fn save(&self, file: &Path, sources: &[&Path], overwrite: bool) -> Result<()> {
        let save = || {
            let text = self.to_json()?;
            let new = NewFile::create(file, sources, overwrite)?;
            File::create_new(new.path())
                .and_then(|mut file| {
                    file.write_all(text.as_bytes())?;
                    file.write_all(b"\n")
                })
                .map_err(|error| Error::new(error.to_string()))?;
            new.finish()
        };
        save().map_err(|error: Error| {
            error.context(format_args!("cannot save the style {}", file.display()))
        })
    }

    /// What a file with the style holds.
    pub fn to_json(&self) -> Result<String> {
        if !self.is_possible() {
            return Err(Error::new(
                "cannot write the style: its sizes or the rule for its colours make no sense",
            ));
        }
        let document = FileDocument {
            geotiffy_vector_style: VERSION,
            vector: LookDocument::of(self),
        };
        serde_json::to_string_pretty(&document).map_err(|error| Error::new(error.to_string()))
    }

    /// Reads what a file with such a style holds.
    pub fn from_json(text: &str) -> Result<VectorStyle> {
        parse(text.as_bytes()).map_err(|error| error.context("cannot use the style"))
    }

    /// Reads such a style from a file.
    pub fn load(file: &Path) -> Result<VectorStyle> {
        read(file)
            .map_err(|error| error.context(format_args!("cannot use the style {}", file.display())))
    }

    /// Where the style of one layer of a file is kept: beside the file, with the name of the layer in its own, also when
    /// the file has only that one, so that a second layer changes nothing. Without a layer, as [`VectorStyle::beside`].
    /// A name that cannot be part of the name of a file is an error: a style file is never anywhere but beside its file.
    pub fn beside_layer(file: &Path, layer: Option<&str>) -> Result<PathBuf> {
        let Some(layer) = layer else {
            return Ok(Self::beside(file));
        };
        let fits = |c: char| !c.is_control() && !r#"<>:"/\|?*"#.contains(c);
        let length = layer.chars().count();
        match (1..=MOST_LETTERS).contains(&length) && layer.chars().all(fits) {
            true => Ok(with_suffix(file, &format!(".{layer}{STYLE_SUFFIX}"))),
            false => Err(Error::new(format!(
                "a style cannot be kept beside {} for this layer: its name cannot be part of the name of a file",
                file.display()
            ))),
        }
    }

    /// The style kept beside a file of points, lines and polygons. `None` when there is none.
    pub fn kept_beside(file: &Path) -> Option<Result<VectorStyle>> {
        Self::kept_beside_layer(file, None)
    }

    /// The style kept beside a file for one of its layers. `None` when there is none.
    pub fn kept_beside_layer(file: &Path, layer: Option<&str>) -> Option<Result<VectorStyle>> {
        let style = Self::beside_layer(file, layer).ok()?;
        style.exists().then(|| Self::load(&style))
    }

    /// The style for a file of points, lines and polygons: the one in `style`, or without it the one kept beside the
    /// file, or else the first look.
    pub fn of_file(file: &Path, style: Option<&Path>) -> Result<VectorStyle> {
        Self::of_layer(file, None, style)
    }

    /// As [`VectorStyle::of_file`], for one layer of a file that holds several.
    pub fn of_layer(file: &Path, layer: Option<&str>, style: Option<&Path>) -> Result<VectorStyle> {
        match style {
            Some(style) => Self::load(style),
            // Another style than the one that was saved would go unnoticed in a script.
            None => Self::kept_beside_layer(file, layer)
                .unwrap_or_else(|| Ok(VectorStyle::nth_for(0, file))),
        }
    }
}

fn read(file: &Path) -> Result<VectorStyle> {
    let cannot = |error: std::io::Error| Error::new(error.to_string());
    let about = fs::metadata(file).map_err(cannot)?;
    if !about.is_file() {
        return Err(Error::new("it is not a file"));
    }
    let mut text = Vec::new();
    // One byte more than allowed, since the file can grow after it has been looked at.
    let reader = File::open(file).map_err(cannot)?;
    (reader.take(MOST_BYTES + 1).read_to_end(&mut text)).map_err(cannot)?;
    if text.len() as u64 > MOST_BYTES {
        return Err(Error::new("it is too large for a style"));
    }
    parse(&text)
}

fn parse(text: &[u8]) -> Result<VectorStyle> {
    let damaged = |error: serde_json::Error| {
        Error::new(format!("it is damaged: {}", printable(&error.to_string())))
    };
    let header: Header = serde_json::from_slice(text).map_err(damaged)?;
    match header.geotiffy_vector_style {
        None if header.geotiffy_style.is_some() || header.geotiffication_style.is_some() => {
            return Err(Error::new(
                "it is the style of a raster, and not one of points, lines and polygons",
            ));
        }
        None => return Err(Error::new("it is not a style made by Geotiffy")),
        Some(version) if version > VERSION => {
            return Err(Error::new("it was made by a later version of Geotiffy"));
        }
        Some(_) => {}
    }
    let document: FileDocument = serde_json::from_slice(text).map_err(damaged)?;
    let style = (document.vector.style())
        .map_err(|wrong| Error::new(format!("it is damaged: it {wrong}")))?;
    match style.is_possible() {
        true => Ok(style),
        false => Err(Error::new(
            "it is damaged: some of its numbers make no sense",
        )),
    }
}

/// Read first, since a later version may say the rest in another way.
#[derive(Deserialize)]
struct Header {
    geotiffy_vector_style: Option<u32>,
    /// Of the style of a raster, which is another kind of file.
    geotiffy_style: Option<serde::de::IgnoredAny>,
    geotiffication_style: Option<serde::de::IgnoredAny>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDocument {
    geotiffy_vector_style: u32,
    vector: LookDocument,
}

/// How the points, lines and polygons of a file look. Sizes are in pixels.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LookDocument {
    /// As `#rrggbb`.
    pub(crate) colour: String,
    pub(crate) line_width: f32,
    pub(crate) point_size: f32,
    /// How much of what lies below a fill hides, from 0 to 1.
    pub(crate) fill: f32,
    /// What points are drawn as. A circle without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) shape: Option<String>,
    /// What the colour of each feature follows from. Without it, all have `colour`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) colour_by: Option<ColourDocument>,
    /// What is written at each feature. Nothing without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) label: Option<LabelDocument>,
    /// Where the 3D view draws the features. At their heights without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) in_3d: Option<In3dDocument>,
}

/// Where the 3D view draws features: on the ground, or polygons raised by what a column holds or by a height. One of them.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct In3dDocument {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    on_ground: bool,
    /// The name of a column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    raised_by_column: Option<String>,
    /// In the units of the heights.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    raised_by: Option<f64>,
}

impl In3dDocument {
    fn of(in_3d: &In3d) -> Option<Self> {
        let document = In3dDocument {
            on_ground: false,
            raised_by_column: None,
            raised_by: None,
        };
        match in_3d {
            In3d::AtHeights => None,
            In3d::OnGround => Some(In3dDocument {
                on_ground: true,
                ..document
            }),
            In3d::Raised(Raise::Column(name)) => Some(In3dDocument {
                raised_by_column: Some(name.clone()),
                ..document
            }),
            In3d::Raised(Raise::By(height)) => Some(In3dDocument {
                raised_by: Some(*height),
                ..document
            }),
        }
    }

    fn in_3d(self) -> std::result::Result<In3d, &'static str> {
        match (self.on_ground, self.raised_by_column, self.raised_by) {
            (true, None, None) => Ok(In3d::OnGround),
            (false, Some(name), None) if name.is_empty() => {
                Err("raises polygons by a column without a name")
            }
            (false, Some(name), None) => Ok(In3d::Raised(Raise::Column(name))),
            (false, None, Some(height)) => Ok(In3d::Raised(Raise::By(height))),
            (false, None, None) => Err("says nothing of where the 3D view draws it"),
            _ => Err("says in more than one way where the 3D view draws it"),
        }
    }
}

/// What is written at each feature: what it has in a column, or without one its height.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LabelDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    column: Option<String>,
    /// The height of a line of text, in pixels.
    size: f32,
    /// As `#rrggbb`.
    colour: String,
}

impl LookDocument {
    pub(crate) fn of(style: &VectorStyle) -> Self {
        LookDocument {
            colour: style.colour_text(),
            line_width: style.width,
            point_size: style.size,
            fill: style.fill,
            shape: (style.shape != PointShape::Circle).then(|| style.shape.name().to_owned()),
            colour_by: ColourDocument::of(&style.colours),
            label: style.label.as_ref().map(|label| LabelDocument {
                column: match &label.by {
                    Quantity::Column(name) => Some(name.clone()),
                    Quantity::Height => None,
                },
                size: label.size,
                colour: colour_text(label.colour),
            }),
            in_3d: In3dDocument::of(&style.in_3d),
        }
    }

    /// The look that it holds, whose sizes are still to be checked. Says what is wrong with it otherwise, to follow the
    /// name of what holds it.
    pub(crate) fn style(self) -> std::result::Result<VectorStyle, &'static str> {
        let colour = VectorStyle::colour_from(&self.colour)
            .ok_or("has a colour that is not written as #rrggbb")?;
        let shape = match &self.shape {
            Some(name) => PointShape::named(name)
                .ok_or("has points of a shape that this version of Geotiffy does not know")?,
            None => PointShape::Circle,
        };
        let colours = match self.colour_by {
            Some(rule) => rule.rule()?,
            None => ColourBy::One,
        };
        let label = match self.label {
            Some(label) => Some(Label {
                by: label.column.map_or(Quantity::Height, Quantity::Column),
                size: label.size,
                colour: VectorStyle::colour_from(&label.colour)
                    .ok_or("has a label in a colour that is not written as #rrggbb")?,
            }),
            None => None,
        };
        let in_3d = match self.in_3d {
            Some(in_3d) => in_3d.in_3d()?,
            None => In3d::AtHeights,
        };
        Ok(VectorStyle {
            colour,
            width: self.line_width,
            size: self.point_size,
            fill: self.fill,
            shape,
            colours,
            label,
            look_scale: 1.0,
            in_3d,
        })
    }
}

/// What the colours of features follow from: the numbers of a column or the heights by a ramp, or by classes when there
/// are `classes`, or the values of a column each by its own colour, or the looks that the file gives, with `from_file`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ColourDocument {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    from_file: bool,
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
            from_file: false,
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
            ColourBy::File => ColourDocument {
                from_file: true,
                ..empty(None)
            },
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
    pub(crate) fn rule(self) -> std::result::Result<ColourBy, &'static str> {
        let colour = |text: &str| {
            VectorStyle::colour_from(text).ok_or("has a colour that is not written as #rrggbb")
        };
        let ramp = |name: &Option<String>| {
            let name = name
                .as_deref()
                .ok_or("gives colours by numbers without a ramp")?;
            Ramp::named(name).ok_or("names a ramp that this version of Geotiffy does not know")
        };
        if self.from_file {
            let is_alone = self.column.is_none()
                && self.ramp.is_none()
                && !self.reversed
                && self.range.is_none()
                && self.classes.is_none()
                && self.values.is_none()
                && self.others.is_none();
            return match is_alone {
                true => Ok(ColourBy::File),
                false => Err("gives colours in more than one way at once"),
            };
        }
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
                        .collect::<std::result::Result<_, &'static str>>()?,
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
        for rule in [ramp, classes, values, ColourBy::File] {
            assert_eq!(again(&rule), rule);
        }
        assert!(ColourDocument::of(&ColourBy::One).is_none());
        let text = serde_json::to_string(&ColourDocument::of(&ColourBy::File)).unwrap();
        assert_eq!(text, r#"{"from_file":true}"#);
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
    fn a_style_is_kept_beside_its_file_and_read_again_as_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("fields.geojson");
        fs::write(&file, "{}").unwrap();
        assert!(VectorStyle::kept_beside(&file).is_none());
        assert_eq!(
            VectorStyle::of_file(&file, None).unwrap(),
            VectorStyle::nth(0)
        );

        let style = VectorStyle {
            colour: [1, 2, 3],
            width: 2.5,
            size: 12.0,
            fill: 0.75,
            shape: PointShape::Diamond,
            colours: ColourBy::Classes {
                of: Quantity::Column("yield".into()),
                ramp: Ramp::Batlow,
                is_reversed: true,
                split: Split::Typed,
                limits: vec![1.0, 2.5],
            },
            label: Some(Label {
                by: Quantity::Column("name".into()),
                size: 17.5,
                colour: [250, 128, 0],
            }),
            look_scale: 1.0,
            in_3d: In3d::Raised(Raise::Column("storeys".into())),
        };
        let beside = VectorStyle::beside(&file);
        assert_eq!(beside, folder.path().join("fields.geojson.style.json"));
        style.save(&beside, &[&file], true).unwrap();
        assert_eq!(VectorStyle::kept_beside(&file).unwrap().unwrap(), style);
        assert_eq!(VectorStyle::of_file(&file, None).unwrap(), style);
        let text = fs::read_to_string(&beside).unwrap();
        let label = r##""label": {
      "column": "name",
      "size": 17.5,
      "colour": "#fa8000"
    }"##;
        assert!(text.contains(label), "{text}");
        let in_3d = r##""in_3d": {
      "raised_by_column": "storeys"
    }"##;
        assert!(text.contains(in_3d), "{text}");
        // Labelled by the height, it names no column, and at their heights it says nothing of the 3D view.
        let by_height = VectorStyle {
            label: Some(Label::new(Quantity::Height)),
            ..VectorStyle::nth(1)
        };
        let text = by_height.to_json().unwrap();
        assert!(
            text.contains(
                r##""label": {
      "size": 13.0,
      "colour": "#000000"
    }"##
            ),
            "{text}"
        );
        assert!(!text.contains("in_3d"), "{text}");
        assert_eq!(VectorStyle::from_json(&text).unwrap(), by_height);
        for in_3d in [In3d::OnGround, In3d::Raised(Raise::By(12.5))] {
            let style = VectorStyle {
                in_3d,
                ..VectorStyle::nth(2)
            };
            assert_eq!(
                VectorStyle::from_json(&style.to_json().unwrap()).unwrap(),
                style
            );
        }
        assert_eq!(
            VectorStyle::from_json(&style.to_json().unwrap()).unwrap(),
            style
        );
        // Another one is asked for by its name.
        let other = folder.path().join("other.style.json");
        VectorStyle::nth(3).save(&other, &[&file], false).unwrap();
        assert_eq!(
            VectorStyle::of_file(&file, Some(&other)).unwrap(),
            VectorStyle::nth(3)
        );

        // The file it belongs to is never written over, and neither is another style unless that is asked for.
        let refused = style.save(&file, &[&file], true).unwrap_err().to_string();
        assert!(refused.starts_with("cannot save the style"), "{refused}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "{}");
        assert!(style.save(&other, &[&file], false).is_err());
        assert_eq!(VectorStyle::load(&other).unwrap(), VectorStyle::nth(3));
        // What cannot be drawn is not written.
        let wide = VectorStyle {
            width: 500.0,
            ..VectorStyle::nth(0)
        };
        assert!(wide.to_json().is_err());
    }

    #[test]
    fn a_style_file_that_cannot_be_used_says_why() {
        let problem = |text: &str| VectorStyle::from_json(text).unwrap_err().to_string();
        let look =
            r##""vector": {"colour": "#102030", "line_width": 1, "point_size": 2, "fill": 0.5}"##;
        let good = format!(r#"{{"geotiffy_vector_style": 1, {look}}}"#);
        // A file from before there were labels has none.
        let read = VectorStyle::from_json(&good).unwrap();
        assert_eq!((read.colour, read.label), ([16, 32, 48], None));
        for (text, wrong) in [
            ("{".to_owned(), "it is damaged"),
            ("{}".to_owned(), "it is not a style made by Geotiffy"),
            (
                r#"{"geotiffy_style": 1, "show": {}}"#.to_owned(),
                "it is the style of a raster",
            ),
            (
                format!(r#"{{"geotiffy_vector_style": 2, {look}}}"#),
                "a later version",
            ),
            (
                format!(r#"{{"geotiffy_vector_style": 1, {look}, "more": 1}}"#),
                "it is damaged",
            ),
            (
                good.replace("#102030", "red"),
                "it has a colour that is not written as #rrggbb",
            ),
            (
                good.replace(r#""fill": 0.5"#, r#""fill": 0.5, "shape": "star""#),
                "it has points of a shape",
            ),
            (
                good.replace(r#""fill": 0.5"#, r#""fill": 7"#),
                "some of its numbers make no sense",
            ),
            (
                good.replace(
                    r#""fill": 0.5"#,
                    r#""fill": 0.5, "colour_by": {"column": "a"}"#,
                ),
                "without a ramp",
            ),
            (
                good.replace(
                    r#""fill": 0.5"#,
                    r#""fill": 0.5, "colour_by": {"from_file": true, "column": "a"}"#,
                ),
                "gives colours in more than one way at once",
            ),
            (
                good.replace(
                    r#""fill": 0.5"#,
                    r##""fill": 0.5, "label": {"size": 12, "colour": "black"}"##,
                ),
                "it has a label in a colour that is not written as #rrggbb",
            ),
            (
                good.replace(
                    r#""fill": 0.5"#,
                    r##""fill": 0.5, "label": {"size": 1000, "colour": "#000000"}"##,
                ),
                "some of its numbers make no sense",
            ),
            (
                good.replace(
                    r#""fill": 0.5"#,
                    r##""fill": 0.5, "label": {"size": 12, "colour": "#000000", "font": "Arial"}"##,
                ),
                "it is damaged",
            ),
            (
                good.replace(r#""fill": 0.5"#, r#""fill": 0.5, "in_3d": {}"#),
                "it says nothing of where the 3D view draws it",
            ),
            (
                good.replace(
                    r#""fill": 0.5"#,
                    r#""fill": 0.5, "in_3d": {"on_ground": true, "raised_by": 3}"#,
                ),
                "it says in more than one way where the 3D view draws it",
            ),
            (
                good.replace(
                    r#""fill": 0.5"#,
                    r#""fill": 0.5, "in_3d": {"raised_by": -3}"#,
                ),
                "some of its numbers make no sense",
            ),
            (
                good.replace(
                    r#""fill": 0.5"#,
                    r#""fill": 0.5, "in_3d": {"raised_by_column": ""}"#,
                ),
                "it raises polygons by a column without a name",
            ),
        ] {
            let said = problem(&text);
            assert!(
                said.starts_with("cannot use the style: ") && said.contains(wrong),
                "{text}: {said}"
            );
        }
        // A style of the other kind says so both ways.
        let raster = crate::Style::from_json(&good).unwrap_err().to_string();
        assert!(
            raster.contains("the style of points, lines and polygons"),
            "{raster}"
        );

        let folder = tempfile::tempdir().unwrap();
        let said = VectorStyle::load(folder.path()).unwrap_err().to_string();
        assert!(said.ends_with("it is not a file"), "{said}");
        let large = folder.path().join("large.style.json");
        fs::write(&large, vec![b' '; MOST_BYTES as usize + 1]).unwrap();
        let said = VectorStyle::load(&large).unwrap_err().to_string();
        assert!(said.ends_with("it is too large for a style"), "{said}");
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
