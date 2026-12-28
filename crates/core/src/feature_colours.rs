//! The colour of each feature of a layer, by what it holds.

use std::collections::BTreeMap;

use crate::classes::Split;
use crate::features::{Entry, Features, FileLook, Holds};
use crate::ramps::Ramp;

/// The most classes that numbers are divided into.
pub const MOST_FEATURE_CLASSES: usize = 32;

/// The most values of a column that get a colour of their own. More could not be told apart, and fill no legend.
pub const MOST_FEATURE_VALUES: usize = 100;

/// The most characters in the name of a column, or in a value, that a rule keeps.
const LONGEST_TEXT: usize = 1000;

/// Colours that are told apart easily, also by most of those who see colours differently.
pub(crate) const DISTINCT: [[u8; 3]; 12] = [
    [230, 25, 75],
    [0, 130, 200],
    [255, 225, 25],
    [245, 130, 48],
    [145, 30, 180],
    [60, 180, 75],
    [70, 240, 240],
    [240, 50, 230],
    [170, 110, 40],
    [0, 128, 128],
    [128, 128, 0],
    [0, 0, 128],
];

/// What features that have none of the listed values are drawn in.
const OTHERS: [u8; 3] = [128, 128, 128];

/// A number that each feature has, or lacks.
#[derive(Debug, Clone, PartialEq)]
pub enum Quantity {
    /// What a column holds, by its name. Texts are no numbers.
    Column(String),
    /// The height of a feature: the middle between its lowest and its highest corner.
    Height,
}

/// A value of a column that has a colour of its own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Whole(i64),
    Text(String),
}

/// What the colour of each feature follows from. A feature that the rule says nothing about, since it has no value, has the
/// colour of its layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ColourBy {
    /// All in the colour of the layer.
    #[default]
    One,
    /// From the first colour of a ramp at `low` to its last at `high`.
    Ramp {
        of: Quantity,
        ramp: Ramp,
        is_reversed: bool,
        low: f64,
        high: f64,
    },
    /// One colour of a ramp for each range of numbers: below the first limit, from each limit up to the next, and from the
    /// last one on.
    Classes {
        of: Quantity,
        ramp: Ramp,
        is_reversed: bool,
        split: Split,
        limits: Vec<f64>,
    },
    /// One colour for each value of a column, and one for all that are not listed.
    Values {
        column: String,
        values: Vec<(Key, [u8; 3])>,
        others: [u8; 3],
    },
    /// As the file says each feature looks, as a KML does with its styles: the colours of its lines, fill and points, how
    /// much they cover, the width of its lines, and whether a polygon is filled and outlined. What the file leaves out is as
    /// the layer has it.
    File,
}

/// What a legend shows of a rule.
#[derive(Debug, Clone, PartialEq)]
pub enum Legend {
    /// The colours from a low number to a high one.
    Ramp {
        ramp: Ramp,
        is_reversed: bool,
        low: f64,
        high: f64,
    },
    /// A colour for each line of text.
    Entries(Vec<([u8; 3], String)>),
}

impl Quantity {
    /// The number of a feature. `None` when it has none.
    pub fn number(&self, features: &Features, feature: usize) -> Option<f64> {
        Numbers::new(self, features).of(feature)
    }

    /// The lowest and the highest number that the features have.
    pub fn range(&self, features: &Features) -> Option<(f64, f64)> {
        let numbers = Numbers::new(self, features);
        let all = (0..features.len()).filter_map(|feature| numbers.of(feature));
        all.fold(None, |range, number| match range {
            None => Some((number, number)),
            Some((low, high)) => Some((f64::min(low, number), f64::max(high, number))),
        })
    }

    pub(crate) fn name(&self) -> &str {
        match self {
            Quantity::Column(name) => name,
            Quantity::Height => "",
        }
    }
}

/// A quantity of the features of one file, with its column looked up.
struct Numbers<'a> {
    features: &'a Features,
    /// `None` for the height. A column that the file lacks gives no numbers.
    column: Option<Option<usize>>,
}

impl<'a> Numbers<'a> {
    fn new(quantity: &Quantity, features: &'a Features) -> Self {
        let column = match quantity {
            Quantity::Column(name) => Some(column(features, name.as_str())),
            Quantity::Height => None,
        };
        Numbers { features, column }
    }

    fn of(&self, feature: usize) -> Option<f64> {
        let number = match self.column {
            Some(column) => match self.features.entry(feature, column?)? {
                Entry::Whole(number) => number as f64,
                Entry::Number(number) => number,
                Entry::Text(_) => return None,
            },
            None => {
                let (low, high) = self.features.heights(feature)?;
                low / 2.0 + high / 2.0
            }
        };
        number.is_finite().then_some(number)
    }
}

fn column(features: &Features, name: &str) -> Option<usize> {
    let columns = features.info().columns.iter();
    columns.into_iter().position(|column| column.name == name)
}

impl ColourBy {
    /// A ramp over all the numbers that the features have. From 0 to 1 when they have none. One colour for a column whose
    /// name is longer than a rule keeps.
    pub fn ramp(features: &Features, of: Quantity, ramp: Ramp) -> Self {
        if !is_short(of.name()) {
            return ColourBy::One;
        }
        let (low, high) = of.range(features).unwrap_or((0.0, 1.0));
        ColourBy::Ramp {
            of,
            ramp,
            is_reversed: false,
            low,
            high,
        }
    }

    /// Classes of the numbers that the features have: in equal steps from the lowest to the highest, or with as many
    /// features in each as can be. Fewer than `count` when the numbers do not differ enough. One colour for a column
    /// whose name is longer than a rule keeps.
    pub fn classes(
        features: &Features,
        of: Quantity,
        split: Split,
        count: usize,
        ramp: Ramp,
    ) -> Self {
        if !is_short(of.name()) {
            return ColourBy::One;
        }
        let count = count.clamp(1, MOST_FEATURE_CLASSES);
        let numbers = Numbers::new(&of, features);
        let mut limits: Vec<f64> = match split {
            Split::EqualCounts => {
                let mut all: Vec<f64> = (0..features.len())
                    .filter_map(|it| numbers.of(it))
                    .collect();
                all.sort_unstable_by(f64::total_cmp);
                // Where one number is so frequent that a limit would lie at the lowest, the next number is the limit,
                // so that the frequent one has a class of its own.
                let lowest = all.first().copied();
                let next = all.iter().find(|&&number| Some(number) > lowest).copied();
                let limit = |class: usize| {
                    let limit = all.get(class * all.len() / count).copied()?;
                    Some(limit.max(next?))
                };
                (1..count).filter_map(limit).collect()
            }
            Split::EqualSteps | Split::Typed => match of.range(features) {
                Some((low, high)) if high > low => {
                    let step = high / count as f64 - low / count as f64;
                    (1..count).map(|class| low + step * class as f64).collect()
                }
                _ => Vec::new(),
            },
        };
        limits.dedup();
        // A limit at the lowest number would leave the first class empty.
        if let (Some((low, _)), Some(&first)) = (of.range(features), limits.first())
            && first <= low
        {
            limits.remove(0);
        }
        ColourBy::Classes {
            of,
            ramp,
            is_reversed: false,
            split,
            limits,
        }
    }

    /// A colour for each value that a column of text or of whole numbers holds, the most frequent ones when there are more
    /// than [`MOST_FEATURE_VALUES`]. Also says how many values share the colour of the others: the less frequent ones,
    /// and texts that are longer than a rule keeps. `None` for a column that is not there, that holds numbers with
    /// decimals, or whose name is longer than a rule keeps.
    pub fn values(features: &Features, name: &str) -> Option<(Self, usize)> {
        let index = column(features, name)?;
        if features.info().columns[index].holds == Holds::Number || !is_short(name) {
            return None;
        }
        // Counted without a copy of each text: a file can hold millions of them.
        let (mut texts, mut wholes) = (BTreeMap::<&str, usize>::new(), BTreeMap::new());
        for feature in 0..features.len() {
            match features.entry(feature, index) {
                Some(Entry::Text(text)) => *texts.entry(text).or_default() += 1,
                Some(Entry::Whole(number)) => *wholes.entry(number).or_default() += 1,
                Some(Entry::Number(_)) | None => {}
            }
        }
        let distinct = texts.len() + wholes.len();
        texts.retain(|text, _| is_short(text));
        let wholes = wholes
            .into_iter()
            .map(|(number, count)| (Key::Whole(number), count));
        let texts = texts
            .into_iter()
            .map(|(text, count)| (Key::Text(text.to_owned()), count));
        let mut found = most_frequent(wholes.chain(texts).collect());
        found.sort_by(|one, other| one.0.cmp(&other.0));
        let more = distinct - found.len();
        let values = found.into_iter().enumerate();
        let values = values.map(|(index, (key, _))| (key, DISTINCT[index % DISTINCT.len()]));
        let rule = ColourBy::Values {
            column: name.to_owned(),
            values: values.collect(),
            others: OTHERS,
        };
        Some((rule, more))
    }

    /// Whether it can be drawn, and kept in a file: numbers that are numbers, limits that rise, each value once, and not
    /// more of anything than a rule may hold.
    pub fn is_possible(&self) -> bool {
        match self {
            ColourBy::One | ColourBy::File => true,
            ColourBy::Ramp { of, low, high, .. } => {
                is_short(of.name()) && low.is_finite() && high.is_finite() && low <= high
            }
            ColourBy::Classes { of, limits, .. } => {
                is_short(of.name())
                    && limits.len() < MOST_FEATURE_CLASSES
                    && limits.iter().all(|limit| limit.is_finite())
                    && limits.windows(2).all(|pair| pair[0] < pair[1])
            }
            ColourBy::Values { column, values, .. } => {
                let is_short_key = |(key, _): &(Key, [u8; 3])| match key {
                    Key::Text(text) => is_short(text),
                    Key::Whole(_) => true,
                };
                let mut keys: Vec<&Key> = values.iter().map(|(key, _)| key).collect();
                keys.sort_unstable();
                is_short(column)
                    && values.len() <= MOST_FEATURE_VALUES
                    && values.iter().all(is_short_key)
                    // A value has one colour.
                    && keys.windows(2).all(|pair| pair[0] != pair[1])
            }
        }
    }

    /// The colours of the classes, from the lowest on: one more than there are limits.
    pub fn class_colours(ramp: Ramp, is_reversed: bool, classes: usize) -> Vec<[u8; 3]> {
        let colour = |class: usize| {
            let part = match classes {
                0 | 1 => 0.5,
                _ => class as f64 / (classes - 1) as f64,
            };
            along(ramp, is_reversed, part)
        };
        (0..classes).map(colour).collect()
    }

    /// What says which colour stands for what. `None` for one colour.
    pub fn legend(&self) -> Option<Legend> {
        match self {
            ColourBy::One | ColourBy::File => None,
            ColourBy::Ramp {
                ramp,
                is_reversed,
                low,
                high,
                ..
            } => Some(Legend::Ramp {
                ramp: *ramp,
                is_reversed: *is_reversed,
                low: *low,
                high: *high,
            }),
            ColourBy::Classes {
                ramp,
                is_reversed,
                limits,
                ..
            } => {
                let colours = Self::class_colours(*ramp, *is_reversed, limits.len() + 1);
                // With the digits that tell the limits apart, and not all that a number holds: by the smallest step between
                // them, or the smallest of them when that is less. A limit alone keeps all but its last few digits.
                let gaps = limits.windows(2).map(|pair| pair[1] - pair[0]);
                let sizes = (limits.iter().map(|limit| limit.abs())).filter(|size| *size > 0.0);
                let gap = match limits.len() {
                    0 => 0.0,
                    1 => sizes.fold(0.0, f64::max) * 1e-8,
                    _ => gaps.chain(sizes).fold(f64::INFINITY, f64::min),
                };
                let text = |number: f64| limit_text(number, gap);
                let name = |class: usize| match (class.checked_sub(1), limits.get(class)) {
                    (None, None) => "All".to_owned(),
                    (None, Some(above)) => format!("Below {}", text(*above)),
                    (Some(below), None) => format!("{} and more", text(limits[below])),
                    (Some(below), Some(above)) => {
                        format!("{} to {}", text(limits[below]), text(*above))
                    }
                };
                let entries = colours.into_iter().enumerate();
                Some(Legend::Entries(
                    entries
                        .map(|(class, colour)| (colour, name(class)))
                        .collect(),
                ))
            }
            ColourBy::Values { values, others, .. } => {
                let name = |key: &Key| match key {
                    Key::Text(text) => text.clone(),
                    Key::Whole(number) => number.to_string(),
                };
                let mut entries: Vec<_> = (values.iter())
                    .map(|(key, colour)| (*colour, name(key)))
                    .collect();
                entries.push((*others, "Others".to_owned()));
                Some(Legend::Entries(entries))
            }
        }
    }

    /// Gives each feature of a file its colour.
    pub(crate) fn painter<'a>(&'a self, features: &'a Features) -> Painter<'a> {
        let by = match self {
            ColourBy::One => By::Nothing,
            ColourBy::File => By::File,
            ColourBy::Ramp {
                of,
                ramp,
                is_reversed,
                low,
                high,
            } => By::Ramp {
                numbers: Numbers::new(of, features),
                ramp: *ramp,
                is_reversed: *is_reversed,
                low: *low,
                high: *high,
            },
            ColourBy::Classes {
                of,
                ramp,
                is_reversed,
                limits,
                ..
            } => By::Classes {
                numbers: Numbers::new(of, features),
                limits,
                colours: Self::class_colours(*ramp, *is_reversed, limits.len() + 1),
            },
            ColourBy::Values {
                column: name,
                values,
                others,
            } => By::Values {
                column: column(features, name),
                colours: values.iter().map(|(key, colour)| (key, *colour)).collect(),
                others: *others,
            },
        };
        Painter { features, by }
    }
}

/// The colour of a ramp at a part of its length, from 0 to 1.
fn along(ramp: Ramp, is_reversed: bool, part: f64) -> [u8; 3] {
    let part = if is_reversed { 1.0 - part } else { part };
    ramp.colours()[(part.clamp(0.0, 1.0) * 255.0).round() as usize]
}

pub(crate) fn is_short(text: &str) -> bool {
    text.chars().count() <= LONGEST_TEXT
}

/// The [`MOST_FEATURE_VALUES`] that are counted most often, and of those that are as frequent the first.
fn most_frequent(mut counted: Vec<(Key, usize)>) -> Vec<(Key, usize)> {
    if counted.len() > MOST_FEATURE_VALUES {
        counted.sort_by(|one, other| other.1.cmp(&one.1).then_with(|| one.0.cmp(&other.0)));
        counted.truncate(MOST_FEATURE_VALUES);
    }
    counted
}

/// A limit among others that lie `gap` apart, with three digits more than tell them apart.
fn limit_text(number: f64, gap: f64) -> String {
    let whole = crate::Number::Real(number).to_string();
    if !gap.is_finite() || gap <= 0.0 || number.abs() >= 1e15 {
        return whole;
    }
    let digits = 3.0 - gap.log10().floor();
    // More than a number shows anyway.
    if digits > 15.0 {
        return whole;
    }
    let digits = digits.max(0.0) as usize;
    let text = format!("{number:.digits$}");
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => &text,
    };
    // Never longer than the number as it is.
    match text {
        "-0" => "0".to_owned(),
        _ if text.len() < whole.len() => text.to_owned(),
        _ => whole,
    }
}

fn key(features: &Features, feature: usize, column: usize) -> Option<Key> {
    match features.entry(feature, column)? {
        Entry::Text(text) => Some(Key::Text(text.to_owned())),
        Entry::Whole(number) => Some(Key::Whole(number)),
        Entry::Number(_) => None,
    }
}

/// A rule with all that it needs to know of one file.
pub(crate) struct Painter<'a> {
    features: &'a Features,
    by: By<'a>,
}

enum By<'a> {
    Nothing,
    Ramp {
        numbers: Numbers<'a>,
        ramp: Ramp,
        is_reversed: bool,
        low: f64,
        high: f64,
    },
    Classes {
        numbers: Numbers<'a>,
        limits: &'a [f64],
        colours: Vec<[u8; 3]>,
    },
    Values {
        column: Option<usize>,
        colours: BTreeMap<&'a Key, [u8; 3]>,
        others: [u8; 3],
    },
    File,
}

impl Painter<'_> {
    /// Whether every feature has the colour of the layer.
    pub(crate) fn is_plain(&self) -> bool {
        matches!(self.by, By::Nothing)
    }

    /// How the file says that a feature looks, when the rule follows the file.
    pub(crate) fn look(&self, feature: usize) -> Option<&FileLook> {
        match self.by {
            By::File => self.features.look(feature),
            _ => None,
        }
    }

    /// The widest line that the rule draws, beyond the width of the layer, in pixels.
    pub(crate) fn widest(&self) -> f32 {
        match self.by {
            By::File => self.features.widest_look(),
            _ => 0.0,
        }
    }

    /// The colour of a feature. `None` when it is that of the layer.
    pub(crate) fn colour(&self, feature: usize) -> Option<[u8; 3]> {
        match &self.by {
            By::Nothing => None,
            By::File => {
                let look = self.features.look(feature)?;
                let [red, green, blue, _] = look.line.or(look.fill).or(look.icon)?;
                Some([red, green, blue])
            }
            By::Ramp {
                numbers,
                ramp,
                is_reversed,
                low,
                high,
            } => {
                let number = numbers.of(feature)?;
                let span = high - low;
                let part = match (high > low, span.is_finite()) {
                    (false, _) => 0.5,
                    (true, true) => (number - low) / span,
                    // The highest less the lowest is more than a number holds. Numbers so large lose nothing in halves.
                    (true, false) => (number / 2.0 - low / 2.0) / (high / 2.0 - low / 2.0),
                };
                Some(along(*ramp, *is_reversed, part))
            }
            By::Classes {
                numbers,
                limits,
                colours,
            } => {
                let number = numbers.of(feature)?;
                let class = limits.partition_point(|&limit| limit <= number);
                colours.get(class).copied()
            }
            By::Values {
                column,
                colours,
                others,
            } => {
                let key = key(self.features, feature, (*column)?)?;
                Some(colours.get(&key).copied().unwrap_or(*others))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::ShapeKind;

    /// Points with a text, a whole number and a number each, and heights that rise by 10.
    fn features(rows: &[(Option<&str>, Option<i64>, Option<f64>)]) -> Features {
        let shapes: Vec<crate::features::Shapes> = (0..rows.len())
            .map(|row| vec![(ShapeKind::Points, vec![vec![(row as f64, 0.0)]])])
            .collect();
        let mut features = Features::from_shapes(None, &shapes);
        features.set_columns_for_tests(rows);
        features.set_heights_for_tests(|corner| corner as f64 * 10.0);
        features
    }

    fn trees() -> Features {
        features(&[
            (Some("oak"), Some(1), Some(0.0)),
            (Some("ash"), Some(2), Some(5.0)),
            (Some("oak"), Some(2), Some(10.0)),
            (None, None, None),
            (Some("elm"), Some(7), Some(f64::NAN)),
        ])
    }

    fn colours(rule: &ColourBy, features: &Features) -> Vec<Option<[u8; 3]>> {
        let painter = rule.painter(features);
        (0..features.len()).map(|it| painter.colour(it)).collect()
    }

    #[test]
    fn a_ramp_goes_from_the_lowest_number_to_the_highest() {
        let trees = trees();
        let rule = ColourBy::ramp(&trees, Quantity::Column("size".into()), Ramp::Viridis);
        let ColourBy::Ramp { low, high, .. } = rule else {
            panic!()
        };
        assert_eq!((low, high), (0.0, 10.0));
        let table = Ramp::Viridis.colours();
        // What has no number, or one that is none, keeps the colour of the layer.
        assert_eq!(
            colours(&rule, &trees),
            [
                Some(table[0]),
                Some(table[128]),
                Some(table[255]),
                None,
                None
            ]
        );
        // Whole numbers count, texts do not, and a column that is not there gives nothing.
        let by = |name: &str| Quantity::Column(name.into()).range(&trees);
        assert_eq!(by("count"), Some((1.0, 7.0)));
        assert_eq!((by("name"), by("missing")), (None, None));
        let none = ColourBy::ramp(&trees, Quantity::Column("missing".into()), Ramp::Grey);
        assert_eq!(colours(&none, &trees), [None; 5]);
        assert!(none.is_possible());

        // Turned round, and between two limits that are the same.
        let between = |is_reversed: bool, low: f64, high: f64| ColourBy::Ramp {
            of: Quantity::Column("size".into()),
            ramp: Ramp::Viridis,
            is_reversed,
            low,
            high,
        };
        assert_eq!(
            colours(&between(true, 0.0, 10.0), &trees)[0],
            Some(table[255])
        );
        assert_eq!(
            colours(&between(false, 5.0, 5.0), &trees)[0],
            Some(table[128])
        );
        // Beyond the limits, the colours of the ends.
        assert_eq!(
            colours(&between(false, 4.0, 6.0), &trees)[..3],
            [Some(table[0]), Some(table[128]), Some(table[255])]
        );
    }

    #[test]
    fn heights_are_a_quantity_too() {
        let trees = trees();
        assert_eq!(Quantity::Height.range(&trees), Some((0.0, 40.0)));
        let rule = ColourBy::ramp(&trees, Quantity::Height, Ramp::Grey);
        assert_eq!(colours(&rule, &trees)[2], Some([128; 3]));
    }

    #[test]
    fn classes_divide_the_numbers_in_equal_steps_or_in_equal_counts() {
        let rows: Vec<_> = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 100.0]
            .iter()
            .map(|&size| (None, None, Some(size)))
            .collect();
        let sizes = features(&rows);
        let of = || Quantity::Column("size".into());
        let limits = |rule: &ColourBy| match rule {
            ColourBy::Classes { limits, .. } => limits.clone(),
            _ => panic!(),
        };
        let steps = ColourBy::classes(&sizes, of(), Split::EqualSteps, 4, Ramp::Grey);
        assert_eq!(limits(&steps), [25.0, 50.0, 75.0]);
        let counts = ColourBy::classes(&sizes, of(), Split::EqualCounts, 4, Ramp::Grey);
        assert_eq!(limits(&counts), [2.0, 4.0, 6.0]);
        // A limit belongs to the class above it.
        let found = colours(&counts, &sizes);
        let grey = |level: u8| Some([level; 3]);
        assert_eq!(found[..3], [grey(0), grey(0), grey(85)]);
        assert_eq!(found[6..], [grey(255), grey(255)]);
        assert_eq!(
            counts.legend(),
            Some(Legend::Entries(vec![
                ([0; 3], "Below 2".into()),
                ([85; 3], "2 to 4".into()),
                ([170; 3], "4 to 6".into()),
                ([255; 3], "6 and more".into()),
            ]))
        );

        // Numbers that are all the same make one class, and so do none at all.
        let same = features(&[(None, None, Some(3.0)), (None, None, Some(3.0))]);
        for split in [Split::EqualSteps, Split::EqualCounts] {
            let rule = ColourBy::classes(&same, of(), split, 5, Ramp::Grey);
            assert_eq!(limits(&rule), [0.0_f64; 0], "{split:?}");
            assert_eq!(colours(&rule, &same), [Some([128; 3]); 2]);
        }
        let more = ColourBy::classes(&sizes, of(), Split::EqualSteps, 1000, Ramp::Grey);
        assert_eq!(limits(&more).len(), MOST_FEATURE_CLASSES - 1);
        assert!(more.is_possible());
    }

    #[test]
    fn each_value_of_a_column_gets_a_colour_and_the_others_share_one() {
        let trees = trees();
        let (rule, more) = ColourBy::values(&trees, "name").unwrap();
        assert_eq!(more, 0);
        let ColourBy::Values { values, others, .. } = &rule else {
            panic!()
        };
        let names: Vec<_> = values.iter().map(|(key, _)| key.clone()).collect();
        let text = |text: &str| Key::Text(text.into());
        assert_eq!(names, [text("ash"), text("elm"), text("oak")]);
        assert_eq!(
            colours(&rule, &trees),
            [
                Some(DISTINCT[2]),
                Some(DISTINCT[0]),
                Some(DISTINCT[2]),
                None,
                Some(DISTINCT[1])
            ]
        );
        // A value that the rule does not list, as after the file has changed.
        let fewer = ColourBy::Values {
            column: "name".into(),
            values: values[..1].to_vec(),
            others: *others,
        };
        assert_eq!(colours(&fewer, &trees)[0], Some(OTHERS));

        let (whole, _) = ColourBy::values(&trees, "count").unwrap();
        assert_eq!(colours(&whole, &trees)[4], Some(DISTINCT[2]));
        assert!(ColourBy::values(&trees, "size").is_none());
        assert!(ColourBy::values(&trees, "missing").is_none());
    }

    #[test]
    fn of_too_many_values_the_most_frequent_get_colours() {
        let names: Vec<String> = (0..MOST_FEATURE_VALUES + 5)
            .map(|it| format!("n{it:03}"))
            .collect();
        let mut rows: Vec<_> = names
            .iter()
            .map(|name| (Some(name.as_str()), None, None))
            .collect();
        // The last one twice.
        rows.push(*rows.last().unwrap());
        let many = features(&rows);
        let (rule, more) = ColourBy::values(&many, "name").unwrap();
        assert_eq!(more, 5);
        let ColourBy::Values { values, .. } = &rule else {
            panic!()
        };
        assert_eq!(values.len(), MOST_FEATURE_VALUES);
        assert_eq!(
            values.last().unwrap().0,
            Key::Text(names.last().unwrap().clone())
        );
        assert!(rule.is_possible());
        let found = colours(&rule, &many);
        assert_eq!(found[MOST_FEATURE_VALUES - 1], Some(OTHERS));
        assert_ne!(*found.last().unwrap(), Some(OTHERS));
    }

    #[test]
    fn a_rule_that_is_made_can_always_be_kept() {
        // A text and a name of a column that are longer than a rule keeps.
        let long = "x".repeat(LONGEST_TEXT + 1);
        let mut texts = features(&[
            (Some(&long), Some(1), Some(1.0)),
            (Some("oak"), Some(2), Some(2.0)),
        ]);
        let (rule, more) = ColourBy::values(&texts, "name").unwrap();
        assert!(rule.is_possible());
        let ColourBy::Values { values, .. } = &rule else {
            panic!()
        };
        assert_eq!(values.len(), 1);
        // The long one has the colour of the others, and is counted among them.
        assert_eq!(more, 1);
        assert_eq!(colours(&rule, &texts), [Some(OTHERS), Some(DISTINCT[0])]);

        texts.set_column_name_for_tests(1, &long);
        assert!(ColourBy::values(&texts, &long).is_none());
        let of = || Quantity::Column(long.clone());
        assert_eq!(ColourBy::ramp(&texts, of(), Ramp::Grey), ColourBy::One);
        let classes = ColourBy::classes(&texts, of(), Split::EqualSteps, 2, Ramp::Grey);
        assert_eq!(classes, ColourBy::One);
    }

    #[test]
    fn a_number_that_most_features_have_gets_a_class_of_its_own() {
        let rows: Vec<_> = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 5.0]
            .iter()
            .map(|&size| (None, None, Some(size)))
            .collect();
        let sizes = features(&rows);
        let of = Quantity::Column("size".into());
        let rule = ColourBy::classes(&sizes, of, Split::EqualCounts, 2, Ramp::Grey);
        let ColourBy::Classes { limits, .. } = &rule else {
            panic!()
        };
        assert_eq!(limits, &[1.0]);
        let found = colours(&rule, &sizes);
        assert_eq!((found[0], found[7]), (Some([0; 3]), Some([255; 3])));
    }

    #[test]
    fn a_ramp_between_the_largest_numbers_still_tells_them_apart() {
        let ends = features(&[
            (None, None, Some(-f64::MAX)),
            (None, None, Some(0.0)),
            (None, None, Some(f64::MAX)),
        ]);
        let rule = ColourBy::ramp(&ends, Quantity::Column("size".into()), Ramp::Grey);
        assert!(rule.is_possible());
        assert_eq!(
            colours(&rule, &ends),
            [Some([0; 3]), Some([128; 3]), Some([255; 3])]
        );
    }

    #[test]
    fn a_ramp_between_the_smallest_numbers_still_tells_them_apart() {
        let tiny = f64::from_bits(1);
        let ends = features(&[(None, None, Some(0.0)), (None, None, Some(tiny))]);
        let rule = ColourBy::ramp(&ends, Quantity::Column("size".into()), Ramp::Grey);
        assert_eq!(colours(&rule, &ends), [Some([0; 3]), Some([255; 3])]);
    }

    #[test]
    fn the_legend_of_classes_has_the_digits_that_tell_the_limits_apart() {
        let names = |limits: &[f64]| {
            let rule = ColourBy::Classes {
                of: Quantity::Height,
                ramp: Ramp::Grey,
                is_reversed: false,
                split: Split::Typed,
                limits: limits.to_vec(),
            };
            let Some(Legend::Entries(entries)) = rule.legend() else {
                panic!()
            };
            let names: Vec<String> = entries.into_iter().map(|(_, name)| name).collect();
            names.join(", ")
        };
        assert_eq!(
            names(&[1.0 / 3.0, 2.0 / 3.0]),
            "Below 0.3333, 0.3333 to 0.6667, 0.6667 and more"
        );
        assert_eq!(names(&[0.1 + 0.2]), "Below 0.3, 0.3 and more");
        // A limit alone is not cut to a few digits, and a small one beside a large step is not shown as 0.
        assert_eq!(names(&[1234.5]), "Below 1234.5, 1234.5 and more");
        assert_eq!(
            names(&[0.4, 2000.0]),
            "Below 0.4, 0.4 to 2000, 2000 and more"
        );
        assert_eq!(
            names(&[-0.0004, 0.0, 7.0]),
            "Below -0.0004, -0.0004 to 0, 0 to 7, 7 and more"
        );
        assert_eq!(
            names(&[1000.0, 2500.0]),
            "Below 1000, 1000 to 2500, 2500 and more"
        );
        // Limits that are closer than the digits would show stay whole.
        assert_eq!(
            names(&[1.0, 1.000_000_000_000_1]),
            "Below 1, 1 to 1.0000000000001, 1.0000000000001 and more"
        );
        assert_eq!(names(&[]), "All");
    }

    #[test]
    fn rules_that_make_no_sense_are_not_possible() {
        let of = || Quantity::Column("size".into());
        let ramp = |low: f64, high: f64| ColourBy::Ramp {
            of: of(),
            ramp: Ramp::Grey,
            is_reversed: false,
            low,
            high,
        };
        assert!(ramp(1.0, 1.0).is_possible());
        assert!(!ramp(2.0, 1.0).is_possible());
        assert!(!ramp(f64::NAN, 1.0).is_possible());
        assert!(!ramp(0.0, f64::INFINITY).is_possible());
        let classes = |limits: Vec<f64>| ColourBy::Classes {
            of: of(),
            ramp: Ramp::Grey,
            is_reversed: false,
            split: Split::Typed,
            limits,
        };
        assert!(classes(vec![1.0, 2.0]).is_possible());
        assert!(!classes(vec![2.0, 1.0]).is_possible());
        let twice = ColourBy::Values {
            column: "name".into(),
            values: vec![
                (Key::Text("oak".into()), [1; 3]),
                (Key::Whole(1), [2; 3]),
                (Key::Text("oak".into()), [3; 3]),
            ],
            others: OTHERS,
        };
        assert!(!twice.is_possible());
        assert!(!classes(vec![1.0, 1.0]).is_possible());
        assert!(!classes(vec![f64::NAN]).is_possible());
        assert!(!classes((0..MOST_FEATURE_CLASSES).map(|it| it as f64).collect()).is_possible());
        let long = "x".repeat(LONGEST_TEXT + 1);
        let values = |column: &str, count: usize| ColourBy::Values {
            column: column.into(),
            values: (0..count as i64)
                .map(|it| (Key::Whole(it), [0; 3]))
                .collect(),
            others: OTHERS,
        };
        assert!(values("kind", MOST_FEATURE_VALUES).is_possible());
        assert!(!values("kind", MOST_FEATURE_VALUES + 1).is_possible());
        assert!(!values(&long, 1).is_possible());
    }
}
