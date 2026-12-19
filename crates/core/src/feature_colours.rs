//! The colour of each feature of a layer, by what it holds.

use std::collections::BTreeMap;

use crate::classes::Split;
use crate::features::{Entry, Features, Holds};
use crate::ramps::Ramp;

/// The most classes that numbers are divided into.
pub const MOST_FEATURE_CLASSES: usize = 32;

/// The most values of a column that get a colour of their own. More could not be told apart, and fill no legend.
pub const MOST_FEATURE_VALUES: usize = 100;

/// The most characters in the name of a column, or in a value, that a rule keeps.
const LONGEST_TEXT: usize = 1000;

/// Colours that are told apart easily, also by most of those who see colours differently.
const DISTINCT: [[u8; 3]; 12] = [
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

    fn name(&self) -> &str {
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
    /// A ramp over all the numbers that the features have. From 0 to 1 when they have none.
    pub fn ramp(features: &Features, of: Quantity, ramp: Ramp) -> Self {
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
    /// features in each as can be. Fewer than `count` when the numbers do not differ enough.
    pub fn classes(
        features: &Features,
        of: Quantity,
        split: Split,
        count: usize,
        ramp: Ramp,
    ) -> Self {
        let count = count.clamp(1, MOST_FEATURE_CLASSES);
        let numbers = Numbers::new(&of, features);
        let mut limits: Vec<f64> = match split {
            Split::EqualCounts => {
                let mut all: Vec<f64> = (0..features.len())
                    .filter_map(|it| numbers.of(it))
                    .collect();
                all.sort_unstable_by(f64::total_cmp);
                let limit = |class: usize| all.get(class * all.len() / count).copied();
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
    /// than [`MOST_FEATURE_VALUES`]. Also says how many values share the colour of the others. `None` for a column
    /// that is not there, or that holds numbers with decimals.
    pub fn values(features: &Features, name: &str) -> Option<(Self, usize)> {
        let index = column(features, name)?;
        if features.info().columns[index].holds == Holds::Number {
            return None;
        }
        let mut counts: BTreeMap<Key, usize> = BTreeMap::new();
        for feature in 0..features.len() {
            if let Some(key) = key(features, feature, index) {
                *counts.entry(key).or_default() += 1;
            }
        }
        let mut found: Vec<(Key, usize)> = counts.into_iter().collect();
        let more = found.len().saturating_sub(MOST_FEATURE_VALUES);
        if more > 0 {
            // The most frequent ones, and of those that are as frequent the first.
            found.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
            found.truncate(MOST_FEATURE_VALUES);
            found.sort_by(|one, other| one.0.cmp(&other.0));
        }
        let values = found.into_iter().enumerate();
        let values = values.map(|(index, (key, _))| (key, DISTINCT[index % DISTINCT.len()]));
        let rule = ColourBy::Values {
            column: name.to_owned(),
            values: values.collect(),
            others: OTHERS,
        };
        Some((rule, more))
    }

    /// Whether it can be drawn, and kept in a file: numbers that are numbers, limits that rise, and not more of anything
    /// than a rule may hold.
    pub fn is_possible(&self) -> bool {
        let is_short = |text: &str| text.chars().count() <= LONGEST_TEXT;
        match self {
            ColourBy::One => true,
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
                is_short(column)
                    && values.len() <= MOST_FEATURE_VALUES
                    && values.iter().all(is_short_key)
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
        let text = |number: f64| crate::Number::Real(number).to_string();
        match self {
            ColourBy::One => None,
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
}

impl Painter<'_> {
    /// Whether every feature has the colour of the layer.
    pub(crate) fn is_plain(&self) -> bool {
        matches!(self.by, By::Nothing)
    }

    /// The colour of a feature. `None` when it is that of the layer.
    pub(crate) fn colour(&self, feature: usize) -> Option<[u8; 3]> {
        match &self.by {
            By::Nothing => None,
            By::Ramp {
                numbers,
                ramp,
                is_reversed,
                low,
                high,
            } => {
                let number = numbers.of(feature)?;
                let part = match high > low {
                    true => (number - low) / (high - low),
                    false => 0.5,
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
