//! What the colours of a layer stand for, as a legend says it: worked out once here, and shown by the window, pictures and
//! pages alike.

use crate::classes::Classes;
use crate::feature_colours::{ColourBy, Legend, Quantity};
use crate::identify::number_text;
use crate::placed_features::{PointShape, VectorStyle};
use crate::ramps::Ramp;
use crate::raster::RasterInfo;
use crate::style::{Channel, Colours, Range, Style};

/// More entries than this are not listed: a palette can have 65,536 colours.
pub const MOST_LISTED: usize = 1000;

/// What a legend says of the colours of a layer.
#[derive(Debug, Clone, PartialEq)]
pub enum LegendKey {
    /// Words alone, as for bands shown as red, green and blue.
    Note(String),
    /// The colours from the lowest value to the highest, and the texts of both ends: one when they are the same, none when
    /// the range is not known yet.
    Ramp {
        colours: Vec<[u8; 4]>,
        ends: Option<(String, String)>,
    },
    /// A colour for each line of text, at most [`MOST_LISTED`] of `count`, with the words for one of them and for many,
    /// such as "class" and "classes".
    Swatches {
        entries: Vec<([u8; 4], String)>,
        count: usize,
        one: &'static str,
        many: &'static str,
    },
    /// The colours that a file gives its values, each with its value, as for [`LegendKey::Swatches`].
    Palette {
        entries: Vec<([u8; 4], String)>,
        count: usize,
    },
    /// One colour for everything.
    One([u8; 4]),
}

/// How the swatches of a key are drawn: as the features of the layer look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    /// A square of the colour, as for a raster.
    Square,
    Point(PointShape),
    Line,
    /// A filled square with an outline.
    Area,
}

/// What a legend shows of a vector layer: what its colours follow ("By height"), its key, and how its swatches look.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorKey {
    pub by: Option<String>,
    pub key: LegendKey,
    pub symbol: Symbol,
}

/// The key of a raster drawn with `style`. `None` for a palette that the file does not have.
pub fn raster_key(info: &RasterInfo, style: &Style) -> Option<LegendKey> {
    let conversion = |band: usize| {
        (band.checked_sub(1).and_then(|band| info.bands.get(band)))
            .map_or((1.0, 0.0), |band| band.conversion)
    };
    let finish = &style.finish;
    let finished = |colour: [u8; 4]| {
        let mut colours = [colour];
        finish.adjust(&mut colours);
        colours[0]
    };
    let key = match &style.colours {
        Colours::Bands(channels) => {
            let [red, green, blue] = channels.each_ref().map(|channel| channel.band);
            LegendKey::Note(format!(
                "Bands {red}, {green} and {blue} as red, green and blue"
            ))
        }
        Colours::Ramp {
            channel,
            ramp,
            is_reversed,
            ..
        } => {
            let mut colours = ramp_colours(*ramp);
            if *is_reversed {
                colours.reverse();
            }
            finish.adjust(&mut colours);
            LegendKey::Ramp {
                colours,
                ends: ends(channel, conversion(channel.band)),
            }
        }
        Colours::Classes(classes) => {
            let names = class_names(classes, conversion(classes.channel.band));
            let entries = classes.classes().iter().zip(names);
            let entries = entries.map(|(class, range)| match class.name.trim() {
                "" => (finished(class.colour), range),
                name => (finished(class.colour), name.to_owned()),
            });
            swatches(entries.collect(), "class", "classes")
        }
        Colours::Values(values) => {
            let entries = values.values().iter().map(|value| {
                let text = match value.name.trim() {
                    "" => match conversion(values.band) {
                        (1.0, 0.0) => value_name(info, values.band, value.value()),
                        (scale, offset) => number_text(value.value() * scale + offset),
                    },
                    name => name.to_owned(),
                };
                (finished(value.colour), text)
            });
            swatches(entries.collect(), "value", "values")
        }
        Colours::Relief { light, .. } => LegendKey::Note(match light.from_several_sides {
            false => format!("Relief, with light from {}°", light.direction),
            true => "Relief, with light from several sides".to_owned(),
        }),
        Colours::Palette { band, found } => {
            let palette = (band.checked_sub(1).and_then(|band| info.bands.get(band)))
                .and_then(|band| band.palette.as_ref())?;
            let entries = found
                .iter()
                .filter_map(|&value| Some((finished(*palette.get(value)?), value.to_string())));
            LegendKey::Palette {
                entries: entries.take(MOST_LISTED).collect(),
                count: found.len(),
            }
        }
    };
    Some(key)
}

/// The key of a layer of features drawn with `style`, whose features are points, lines and polygons as `kinds` counts them.
/// A layer of one colour has that colour, and one whose features look as the file says only says so.
pub fn vector_key(style: &VectorStyle, [points, lines, polygons]: [usize; 3]) -> VectorKey {
    let symbol = match () {
        _ if polygons > 0 => Symbol::Area,
        _ if lines > 0 => Symbol::Line,
        _ if points > 0 => Symbol::Point(style.shape),
        _ => Symbol::Area,
    };
    let [red, green, blue] = style.colour;
    let (of, one, many) = match &style.colours {
        ColourBy::One => {
            return VectorKey {
                by: None,
                key: LegendKey::One([red, green, blue, 255]),
                symbol,
            };
        }
        ColourBy::File => {
            return VectorKey {
                by: None,
                key: LegendKey::Note("As the file says".to_owned()),
                symbol,
            };
        }
        ColourBy::Ramp { of, .. } => (of.clone(), "", ""),
        ColourBy::Classes { of, .. } => (of.clone(), "class", "classes"),
        ColourBy::Values { column, .. } => (Quantity::Column(column.clone()), "colour", "colours"),
    };
    let by = match of {
        Quantity::Column(name) => format!("By {name}"),
        Quantity::Height => "By height".to_owned(),
    };
    let key = match style.colours.legend() {
        Some(Legend::Ramp {
            ramp,
            is_reversed,
            low,
            high,
        }) => {
            let mut colours = ramp_colours(ramp);
            if is_reversed {
                colours.reverse();
            }
            let [low, high] = [low, high].map(|value| number(value, high - low));
            LegendKey::Ramp {
                colours,
                ends: Some((low, high)),
            }
        }
        Some(Legend::Entries(entries)) => {
            let entries = entries.into_iter();
            let entries = entries.map(|([red, green, blue], text)| ([red, green, blue, 255], text));
            swatches(entries.collect(), one, many)
        }
        None => LegendKey::One([red, green, blue, 255]),
    };
    VectorKey {
        by: Some(by),
        key,
        symbol,
    }
}

/// Every colour of a ramp, from its first to its last.
fn ramp_colours(ramp: Ramp) -> Vec<[u8; 4]> {
    let colours = ramp
        .colours()
        .map(|[red, green, blue]| [red, green, blue, 255]);
    colours.to_vec()
}

fn swatches(
    mut entries: Vec<([u8; 4], String)>,
    one: &'static str,
    many: &'static str,
) -> LegendKey {
    let count = entries.len();
    entries.truncate(MOST_LISTED);
    LegendKey::Swatches {
        entries,
        count,
        one,
        many,
    }
}

/// Both ends of the range of a channel, as its values stand for, with the digits that tell its values apart.
fn ends(channel: &Channel, (scale, offset): (f64, f64)) -> Option<(String, String)> {
    let range = channel.range.as_ref()?;
    let spread = (range.high() - range.low()) * scale.abs();
    let [low, high] =
        [range.low(), range.high()].map(|value| number(value * scale + offset, spread));
    Some((low, high))
}

/// What the values of each class lie between, with the scale and the offset that turn a stored number into what it stands for.
pub fn class_names(classes: &Classes, (scale, offset): (f64, f64)) -> Vec<String> {
    let limits = classes.limits();
    let spread = class_spread(classes) * scale.abs();
    let text = |limit: &f64| number(limit * scale + offset, spread);
    let texts: Vec<String> = limits.iter().map(text).collect();
    let (Some(first), Some(last)) = (texts.first(), texts.last()) else {
        return vec!["Every value".into()];
    };
    // A negative scale turns them around.
    let is_turned = scale < 0.0;
    let between = texts.windows(2).map(|ends| match is_turned {
        true => format!("{} to {}", ends[1], ends[0]),
        false => format!("{} to {}", ends[0], ends[1]),
    });
    let (lowest, highest) = match is_turned {
        true => (format!("above {first}"), format!("{last} and less")),
        false => (format!("below {first}"), format!("{last} and more")),
    };
    std::iter::once(lowest)
        .chain(between)
        .chain([highest])
        .collect()
}

/// How far apart numbers lie that have to be told from the limits, which says how many digits they need. Where two limits lie
/// close to each other, the gap between them counts: two digits of it are shown.
pub fn class_spread(classes: &Classes) -> f64 {
    let limits = classes.limits();
    let spread = match (limits.first(), limits.last()) {
        (Some(first), Some(last)) if last > first => last - first,
        _ => (classes.channel.range).map_or(1.0, |range| range.high() - range.low()),
    };
    let gaps = limits.windows(2).map(|ends| ends[1] - ends[0]);
    let smallest = gaps.filter(|gap| *gap > 0.0).fold(f64::INFINITY, f64::min);
    let spread = spread.min(smallest * 100.0);
    if spread > 0.0 { spread } else { 1.0 }
}

/// A value with the digits that its band can hold.
pub fn value_name(info: &RasterInfo, band: usize, value: f64) -> String {
    let band = band.checked_sub(1).and_then(|band| info.bands.get(band));
    match band.is_some_and(|band| band.data_type == "Float32") {
        true => (value as f32).to_string(),
        false => value.to_string(),
    }
}

/// Both ends of a range, with as many digits as it takes to tell its values apart.
pub fn range_texts(range: &Range) -> [String; 2] {
    let spread = range.high() - range.low();
    [range.low(), range.high()].map(|value| number(value, spread))
}

/// A value among others that lie `spread` apart.
pub fn number(value: f64, spread: f64) -> String {
    if spread == 0.0 {
        return number_text(value);
    }
    if value.abs() >= 1e15 || spread < 1e-9 {
        return format!("{value:e}");
    }
    let digits = (3.0 - spread.log10().floor()).clamp(0.0, 12.0) as usize;
    let text = format!("{value:.digits$}");
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => &text,
    };
    if text == "-0" { "0" } else { text }.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_the_digits_that_matter() {
        let texts = |low, high| range_texts(&Range::new(low, high).unwrap()).join(" ");
        assert_eq!(texts(240.248_992_919, 258.660_003_662), "240.25 258.66");
        assert_eq!(texts(0.0, 65_535.0), "0 65535");
        assert_eq!(texts(1000.0, 2000.0), "1000 2000");
        assert_eq!(texts(-0.000_012, 0.812_345), "0 0.8123");
        assert_eq!(texts(7.5, 7.5), "7.5 7.5");
        assert_eq!(texts(-1e300, 1e300), "-1e300 1e300");
        assert_eq!(texts(1.0, 1.0 + 1e-12), "1e0 1.000000000001e0");
    }
}
