//! Statistics of a band of a raster in polygons, as new columns: of the pixels whose middle lies inside, as the zones of a
//! raster count them, in one pass over the raster.

use std::collections::HashMap;
use std::ops::ControlFlow;

use geo::InteriorPoint;

use super::from_raster::{OnRaster, name_of, read};
use super::{Parts, rows_of};
use crate::cut::{Outline, Outlines};
use crate::error::{Error, Result};
use crate::features::{Added, Features, ShapeKind};
use crate::identify::number_text;
use crate::job::OnProgress;
use crate::numbers::Numbers;
use crate::raster::Raster;
use crate::statistics::Sum;
use crate::within::{OUTSIDE, Within};

/// The most values kept for the medians, of all polygons together: 8 bytes each.
pub const MOST_FOR_MEDIANS: usize = 50_000_000;

/// The most different values counted for the most common value and the shares, in all polygons together.
const MOST_COUNTED: usize = 5_000_000;

/// The most values that get a column of their share.
pub const MOST_SHARES: usize = 100;

/// What is worked out of the pixels inside each polygon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolygonStatistic {
    /// Those with data.
    Pixels,
    Sum,
    Mean,
    Median,
    Lowest,
    Highest,
    /// The highest less the lowest.
    Range,
    /// The standard deviation, over the count of the values.
    Spread,
    /// The value that most pixels have, the lowest of those that tie. Only for whole numbers, such as classes.
    MostCommon,
    /// For each value, how much of the polygon's area with data it covers, in percent: a column each. Only for whole
    /// numbers, such as classes.
    Shares,
}

impl PolygonStatistic {
    pub const ALL: [PolygonStatistic; 10] = [
        PolygonStatistic::Pixels,
        PolygonStatistic::Sum,
        PolygonStatistic::Mean,
        PolygonStatistic::Median,
        PolygonStatistic::Lowest,
        PolygonStatistic::Highest,
        PolygonStatistic::Range,
        PolygonStatistic::Spread,
        PolygonStatistic::MostCommon,
        PolygonStatistic::Shares,
    ];

    /// Its name in commands and Python; its column's name ends with it, `-` becoming `_`.
    pub fn name(self) -> &'static str {
        match self {
            PolygonStatistic::Pixels => "pixels",
            PolygonStatistic::Sum => "sum",
            PolygonStatistic::Mean => "mean",
            PolygonStatistic::Median => "median",
            PolygonStatistic::Lowest => "lowest",
            PolygonStatistic::Highest => "highest",
            PolygonStatistic::Range => "range",
            PolygonStatistic::Spread => "spread",
            PolygonStatistic::MostCommon => "most-common",
            PolygonStatistic::Shares => "shares",
        }
    }

    pub fn named(name: &str) -> Option<PolygonStatistic> {
        PolygonStatistic::ALL
            .into_iter()
            .find(|it| it.name() == name)
    }

    /// Whether it is only for whole numbers, such as classes.
    pub fn is_of_classes(self) -> bool {
        matches!(
            self,
            PolygonStatistic::MostCommon | PolygonStatistic::Shares
        )
    }
}

/// Which statistics of a raster go into the columns of polygons.
#[derive(Debug, Clone, PartialEq)]
pub struct StatisticsIn {
    /// Counted from 1.
    pub band: usize,
    /// A column for each, in this order.
    pub statistics: Vec<PolygonStatistic>,
    /// The start of the name of each column, which `_` and the statistic follow, or the value for a share. Without it,
    /// the name of the raster's file.
    pub prefix: Option<String>,
}

/// Polygons with statistics of a raster.
#[derive(Debug, Clone)]
pub struct PolygonsSummed {
    pub features: Features,
    /// Features without a pixel with data inside, which get none but a count of 0 pixels.
    pub without_value: usize,
    /// Features too small to hold the middle of a pixel, which took the pixel under a place inside them.
    pub too_small: usize,
}

/// What has been found of the pixels in one polygon.
#[derive(Default)]
struct Found {
    /// Whose middle lies inside, with data or without.
    inside: u64,
    sum: Sum,
    total: f64,
    /// Of the pixels with data.
    area: f64,
    /// For the median, sorted once all are found.
    values: Vec<f64>,
    /// The pixels and the area of each value, by its bits.
    counts: HashMap<u64, (u64, f64)>,
}

impl Found {
    fn add(&mut self, value: f64, area: f64, (median, counts): (bool, bool)) {
        self.sum.add(value);
        self.total += value;
        self.area += area;
        if median {
            self.values.push(value);
        }
        if counts {
            let (pixels, covered) = self.counts.entry((value + 0.0).to_bits()).or_default();
            *pixels += 1;
            *covered += area;
        }
    }

    fn median(&self) -> Option<f64> {
        let middle = self.values.len() / 2;
        match self.values.len() {
            0 => None,
            count if count % 2 == 1 => Some(self.values[middle]),
            _ => Some((self.values[middle - 1] + self.values[middle]) / 2.0),
        }
    }

    fn most_common(&self) -> Option<f64> {
        let mut counted: Vec<(f64, u64)> = (self.counts.iter())
            .map(|(&value, &(pixels, _))| (f64::from_bits(value), pixels))
            .collect();
        counted.sort_unstable_by(|one, other| one.0.total_cmp(&other.0));
        let most = counted.iter().map(|it| it.1).max()?;
        counted.into_iter().find(|it| it.1 == most).map(|it| it.0)
    }
}

impl Features {
    /// The polygons of `among`, or all, each with a column for each statistic asked for of a band of a raster, worked out of
    /// the pixels whose middle lies inside, as [`Raster::zones`] counts them: a pixel in several polygons counts in each. A
    /// feature too small to hold the middle of a pixel takes the pixel under a place inside it; one without any pixel with
    /// data gets no values. The share of each value is a column for each value found in any of the polygons. Points and
    /// lines are refused, and so are the most common value and the shares of a band of fractions.
    pub fn statistics_in(
        &self,
        raster: &Raster,
        how: &StatisticsIn,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<PolygonsSummed> {
        if how.statistics.is_empty() {
            return Err(Error::new("no statistic was asked for"));
        }
        let about = raster.number_band(how.band)?;
        let has_classes = Numbers::named(&about.data_type).is_some_and(Numbers::is_whole);
        let whole = has_classes && about.conversion == (1.0, 0.0);
        let wants = (
            how.statistics.contains(&PolygonStatistic::Median),
            how.statistics.iter().any(|it| it.is_of_classes()),
        );
        if wants.1 && !has_classes {
            return Err(Error::new(format!(
                "band {} holds fractions: the most common value and the share of each are for whole numbers, such as classes",
                how.band
            )));
        }
        let on_raster = OnRaster::new(self, raster)?;
        let rows = rows_of(self, among)?;
        let mut list = Vec::with_capacity(rows.len());
        for &row in &rows {
            let mut polygons = Vec::new();
            for shape in self.shapes(row) {
                match shape.kind {
                    ShapeKind::Polygon => {
                        polygons.push(shape.rings().map(|(ring, _)| ring.to_vec()).collect());
                    }
                    ShapeKind::Points => {
                        return Err(Error::new(format!(
                            "feature {row} is a point: statistics are taken in polygons, and values read at points"
                        )));
                    }
                    ShapeKind::Line => {
                        return Err(Error::new(format!(
                            "feature {row} is a line: statistics are taken in polygons, which buffers make of lines"
                        )));
                    }
                }
            }
            list.push(Outline {
                name: String::new(),
                polygons,
            });
        }
        let outlines = Outlines {
            list,
            crs: self.info().crs.clone(),
            fields: Vec::new(),
            left_out: 0,
        };

        let mut found: Vec<Found> = (0..rows.len()).map(|_| Found::default()).collect();
        let within = match rows.is_empty() {
            true => None,
            false => match Within::new(&[(raster, how.band)], false, Some(&outlines)) {
                Ok(within) => Some(within),
                Err(error) if error.to_string() == OUTSIDE => None,
                Err(error) => return Err(error),
            },
        };
        if let Some(within) = within {
            let (mut kept, mut counted) = (0, 0);
            within.each_row(on_progress, &mut |row| {
                let found = &mut found[row.zone];
                for (index, _) in (row.inside.iter().enumerate()).filter(|(_, inside)| **inside) {
                    found.inside += 1;
                    let value = row.bands[0][index];
                    if value.is_nan() {
                        continue;
                    }
                    let is_new = !found.counts.contains_key(&(value + 0.0).to_bits());
                    found.add(value, row.areas[index], wants);
                    kept += usize::from(wants.0);
                    counted += usize::from(wants.1 && is_new);
                    if kept > MOST_FOR_MEDIANS {
                        return Err(Error::new(format!(
                            "the polygons hold more than {MOST_FOR_MEDIANS} pixels together, too many to find their medians"
                        )));
                    }
                    if counted > MOST_COUNTED {
                        return Err(Error::new(format!(
                            "the polygons hold more than {MOST_COUNTED} different values, too many to count each"
                        )));
                    }
                }
                Ok(())
            })?;
        }

        // Those that hold the middle of no pixel take the pixel under a place inside them.
        let small: Vec<usize> = (0..rows.len())
            .filter(|&at| found[at].inside == 0)
            .collect();
        let mut places: Vec<(f64, f64)> = (small.iter())
            .map(|&at| {
                let polygons = Parts::of(&self.shape_corners(rows[at])).polygons;
                (polygons.interior_point()).map_or((f64::NAN, f64::NAN), |it| (it.x(), it.y()))
            })
            .collect();
        on_raster.to_pixels(&mut places);
        let values = read(raster, &places, how.band, true, &mut |_| {
            ControlFlow::Continue(())
        })?;
        let mut too_small = 0;
        for (&at, value) in small.iter().zip(values) {
            if let Some(value) = value {
                too_small += 1;
                found[at].add(value, 1.0, wants);
            }
        }
        for found in &mut found {
            found.values.sort_unstable_by(f64::total_cmp);
        }
        let without_value = found.iter().filter(|it| it.sum.count() == 0).count();

        let prefix = name_of(how.prefix.as_deref(), raster);
        let of = |take: &dyn Fn(&Found) -> Option<f64>| -> Vec<Option<f64>> {
            found.iter().map(take).collect()
        };
        let as_band = |values: Vec<Option<f64>>| match whole {
            true => Added::Whole(values.iter().map(|it| it.map(|it| it as i64)).collect()),
            false => Added::Number(values),
        };
        let mut added = Vec::new();
        for &statistic in &how.statistics {
            let name = format!("{prefix}_{}", statistic.name().replace('-', "_"));
            let values = |found: &Found| found.sum.values();
            let column = match statistic {
                PolygonStatistic::Pixels => Added::Whole(
                    (found.iter())
                        .map(|it| Some(it.sum.count() as i64))
                        .collect(),
                ),
                PolygonStatistic::Sum => {
                    Added::Number(of(&|it| (it.sum.count() > 0).then_some(it.total)))
                }
                PolygonStatistic::Mean => Added::Number(of(&|it| values(it).map(|it| it.mean))),
                PolygonStatistic::Median => Added::Number(of(&Found::median)),
                PolygonStatistic::Lowest => as_band(of(&|it| values(it).map(|it| it.lowest))),
                PolygonStatistic::Highest => as_band(of(&|it| values(it).map(|it| it.highest))),
                PolygonStatistic::Range => {
                    as_band(of(&|it| values(it).map(|it| it.highest - it.lowest)))
                }
                PolygonStatistic::Spread => {
                    Added::Number(of(&|it| values(it).map(|it| it.standard_deviation)))
                }
                PolygonStatistic::MostCommon => as_band(of(&Found::most_common)),
                PolygonStatistic::Shares => {
                    let mut all: Vec<f64> = (found.iter())
                        .flat_map(|it| it.counts.keys())
                        .map(|&bits| f64::from_bits(bits))
                        .collect();
                    all.sort_unstable_by(f64::total_cmp);
                    all.dedup();
                    if all.len() > MOST_SHARES {
                        return Err(Error::new(format!(
                            "the polygons hold {} different values, more than the {MOST_SHARES} that can each have a column of its share",
                            all.len()
                        )));
                    }
                    for value in all {
                        let share = |it: &Found| {
                            (it.area > 0.0).then(|| {
                                let covered =
                                    it.counts.get(&value.to_bits()).map_or(0.0, |it| it.1);
                                covered * 100.0 / it.area
                            })
                        };
                        added.push((
                            format!("{prefix}_{}", number_text(value)),
                            Added::Number(of(&share)),
                        ));
                    }
                    continue;
                }
            };
            added.push((name, column));
        }
        Ok(PolygonsSummed {
            features: self.with_added(&rows, added)?,
            without_value,
            too_small,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_median_is_the_middle_value_or_between_the_two_middle_ones_and_ties_go_to_the_lowest() {
        let mut found = Found::default();
        assert_eq!((found.median(), found.most_common()), (None, None));
        for value in [7.0, 3.0, 3.0, 9.0, 7.0, 1.0] {
            found.add(value, 2.0, (true, true));
        }
        found.values.sort_unstable_by(f64::total_cmp);
        assert_eq!(found.median(), Some(5.0));
        assert_eq!(found.most_common(), Some(3.0));
        found.add(2.0, 2.0, (true, true));
        found.values.sort_unstable_by(f64::total_cmp);
        assert_eq!(found.median(), Some(3.0));
        // -0 is 0, a value of its own only once.
        found.add(-0.0, 1.0, (false, true));
        found.add(0.0, 1.0, (false, true));
        assert_eq!(found.counts.get(&0.0_f64.to_bits()), Some(&(2, 2.0)));
        assert_eq!(
            PolygonStatistic::named("most-common"),
            Some(PolygonStatistic::MostCommon)
        );
    }
}
