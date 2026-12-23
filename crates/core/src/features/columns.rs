//! What the table of features shows: features sorted by a column, and what a column holds.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use super::{Entries, Entry, Features};

/// How many of the most common values a summary names.
pub const MOST_COMMON: usize = 10;

/// What a column holds, among some features or all.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnSummary {
    /// How many features have an entry in it.
    pub filled: usize,
    /// How many have none.
    pub empty: usize,
    /// How many different entries there are.
    pub different: usize,
    /// For a column of numbers, of the entries that are numbers.
    pub numbers: Option<NumberSummary>,
    /// The most common entries as the table shows them, with how many features have each, the most first; among as many,
    /// in the order of the entries.
    pub most_common: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberSummary {
    pub lowest: f64,
    pub highest: f64,
    pub sum: f64,
    pub mean: f64,
    /// The middle one, or the mean of the two in the middle.
    pub median: f64,
}

impl Features {
    /// The features, `among` or all, in the order of what they have in a column, counted from 0: texts in the order of their
    /// letters whatever their case, numbers by size, those without an entry last. Features with the same entry keep their order.
    pub fn sorted(&self, column: usize, among: Option<&[usize]>, descending: bool) -> Vec<usize> {
        let mut rows: Vec<usize> = match among {
            Some(among) => among.to_vec(),
            None => (0..self.len()).collect(),
        };
        let order = |one: &usize, other: &usize| {
            let ordered = match (self.entry(*one, column), self.entry(*other, column)) {
                (None, None) => return Ordering::Equal,
                // Last either way.
                (None, Some(_)) => return Ordering::Greater,
                (Some(_), None) => return Ordering::Less,
                (Some(one), Some(other)) => compare(one, other),
            };
            match descending {
                true => ordered.reverse(),
                false => ordered,
            }
        };
        rows.sort_by(order);
        rows
    }

    /// What a column holds, among some features or all.
    pub fn summary(&self, column: usize, among: Option<&[usize]>) -> ColumnSummary {
        let count = among.map_or(self.len(), <[usize]>::len);
        let row = |index: usize| among.map_or(index, |among| among[index]);
        let (counts, numbers) = match &*self.entries[column] {
            Entries::Text(all) => {
                let mut counts: HashMap<&Arc<str>, usize> = HashMap::new();
                for index in 0..count {
                    if let Some(text) = &all[row(index)] {
                        *counts.entry(text).or_default() += 1;
                    }
                }
                let counts: Vec<(String, usize)> = counts
                    .into_iter()
                    .map(|(text, count)| (text.to_string(), count))
                    .collect();
                (counts, None)
            }
            Entries::Whole(all) => {
                let values: Vec<i64> = (0..count).filter_map(|index| all[row(index)]).collect();
                let mut counts: HashMap<i64, usize> = HashMap::new();
                for &value in &values {
                    *counts.entry(value).or_default() += 1;
                }
                let numbers = values.iter().map(|&value| value as f64).collect();
                let counts = counts
                    .into_iter()
                    .map(|(value, count)| (value.to_string(), count));
                (counts.collect(), Some(numbers))
            }
            Entries::Number(all) => {
                let values: Vec<f64> = (0..count)
                    .filter_map(|index| all[row(index)])
                    .filter(|value| value.is_finite())
                    .collect();
                let mut counts: HashMap<u64, usize> = HashMap::new();
                for &value in &values {
                    // 0 and -0 are one value.
                    *counts.entry((value + 0.0).to_bits()).or_default() += 1;
                }
                let counts = (counts.into_iter())
                    .map(|(bits, count)| (format!("{}", f64::from_bits(bits)), count));
                (counts.collect(), Some(values))
            }
        };
        let filled: usize = counts.iter().map(|(_, count)| count).sum();
        let different = counts.len();
        let mut most_common = counts;
        let entry_order = |one: &str, other: &str| match (one.parse::<f64>(), other.parse::<f64>())
        {
            (Ok(one), Ok(other)) if numbers.is_some() => one.total_cmp(&other),
            _ => compare(Entry::Text(one), Entry::Text(other)),
        };
        most_common.sort_by(|(one, many), (other, as_many)| {
            as_many.cmp(many).then_with(|| entry_order(one, other))
        });
        most_common.truncate(MOST_COMMON);
        ColumnSummary {
            filled,
            empty: count - filled,
            different,
            numbers: numbers.and_then(number_summary),
            most_common,
        }
    }
}

fn number_summary(mut values: Vec<f64>) -> Option<NumberSummary> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let count = values.len();
    let sum: f64 = values.iter().sum();
    let median = match count % 2 {
        1 => values[count / 2],
        _ => (values[count / 2 - 1] + values[count / 2]) / 2.0,
    };
    Some(NumberSummary {
        lowest: values[0],
        highest: values[count - 1],
        sum,
        mean: sum / count as f64,
        median,
    })
}

fn compare(one: Entry, other: Entry) -> Ordering {
    match (one, other) {
        (Entry::Text(one), Entry::Text(other)) => {
            let folded = |text: &str| text.to_lowercase();
            folded(one).cmp(&folded(other)).then_with(|| one.cmp(other))
        }
        (Entry::Whole(one), Entry::Whole(other)) => one.cmp(&other),
        (Entry::Number(one), Entry::Number(other)) => one.total_cmp(&other),
        // A column holds one kind.
        _ => Ordering::Equal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::{ShapeKind, Shapes};

    fn features() -> Features {
        let point = |x: f64| -> Shapes { vec![(ShapeKind::Points, vec![vec![(x, 0.0)]])] };
        let mut features = Features::from_shapes(
            None,
            &[point(0.0), point(1.0), point(2.0), point(3.0), point(4.0)],
        );
        features.set_columns_for_tests(&[
            (Some("beta"), Some(3), Some(2.5)),
            (Some("Alpha"), None, Some(-1.0)),
            (None, Some(3), None),
            (Some("alpha"), Some(-7), Some(2.5)),
            (Some("beta"), Some(10), Some(-0.0)),
        ]);
        features
    }

    #[test]
    fn texts_sort_whatever_their_case_and_empty_entries_come_last_either_way() {
        let features = features();
        assert_eq!(features.sorted(0, None, false), [1, 3, 0, 4, 2]);
        // The other way round, but for those without one; "Alpha" and "alpha" differ only by case.
        assert_eq!(features.sorted(0, None, true), [0, 4, 3, 1, 2]);
        assert_eq!(features.sorted(1, None, false), [3, 0, 2, 4, 1]);
        assert_eq!(features.sorted(2, Some(&[4, 2, 0]), true), [0, 4, 2]);
    }

    #[test]
    fn a_summary_counts_entries_and_names_the_most_common() {
        let features = features();
        let names = features.summary(0, None);
        assert_eq!((names.filled, names.empty, names.different), (4, 1, 3));
        assert_eq!(names.numbers, None);
        assert_eq!(
            names.most_common,
            [
                ("beta".to_owned(), 2),
                ("Alpha".to_owned(), 1),
                ("alpha".to_owned(), 1)
            ]
        );

        let sizes = features.summary(2, None);
        assert_eq!((sizes.filled, sizes.empty, sizes.different), (4, 1, 3));
        let numbers = sizes.numbers.unwrap();
        assert_eq!(
            (numbers.lowest, numbers.highest, numbers.sum),
            (-1.0, 2.5, 4.0)
        );
        assert_eq!((numbers.mean, numbers.median), (1.0, 1.25));
        assert_eq!(sizes.most_common[0], ("2.5".to_owned(), 2));

        let counts = features.summary(1, Some(&[0, 1, 2]));
        assert_eq!((counts.filled, counts.empty, counts.different), (2, 1, 1));
        assert_eq!(counts.numbers.unwrap().median, 3.0);
    }

    #[test]
    fn a_summary_of_nothing_has_no_numbers() {
        let features = features();
        let none = features.summary(2, Some(&[2]));
        assert_eq!((none.filled, none.empty, none.numbers), (0, 1, None));
        assert!(none.most_common.is_empty());
    }
}
