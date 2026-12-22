//! Numbers about parts of a raster: inside outlines, or where another raster has the same value.

use std::collections::HashMap;

use crate::counting::MOST_COUNTED;
use crate::cut::Outlines;
use crate::error::{Error, Result};
use crate::job::OnProgress;
use crate::numbers::Numbers;
use crate::raster::Raster;
use crate::statistics::{Sum, Values};
use crate::table::{Cell, Table};
use crate::within::Within;

/// The most different values that are counted, for all zones together, to find the most common ones.
const MOST_KEPT: usize = 5_000_000;

/// What makes the zones.
pub enum Zones<'a> {
    /// Those of pixels whose middle lies inside. A pixel in several outlines counts in each of them.
    Outlines(&'a Outlines),
    /// The pixels with the same value in a band of another raster, counted from 1. It is brought onto the pixels that are
    /// summed up.
    Values { raster: &'a Raster, band: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zoned {
    /// In the order of the outlines, or of the values.
    pub zones: Vec<Zone>,
    /// Whether areas are in square metres. If not, they are in square units of the raster.
    pub in_metres: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub name: ZoneName,
    /// Those with data.
    pub pixels: u64,
    pub area: f64,
    /// Also that of an outline beside the raster.
    pub area_without_data: f64,
    pub sum: f64,
    /// `None` without data.
    pub values: Option<Values>,
    /// Of whole numbers only, and the lowest one when there are several. `None` for all zones when they hold more than five
    /// million different values together.
    pub most_common: Option<f64>,
    /// How much of the zone each value covers, from the lowest value up. Of whole numbers only, such as classes, and `None`
    /// as `most_common` is.
    pub value_areas: Option<Vec<ValueArea>>,
}

impl Zone {
    /// How much of the zone's area with data an area is, in percent: 0 of a zone without data.
    pub fn percent(&self, area: f64) -> f64 {
        match self.area > 0.0 {
            true => area * 100.0 / self.area,
            false => 0.0,
        }
    }
}

/// How much of a zone one value covers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueArea {
    pub value: f64,
    pub pixels: u64,
    pub area: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ZoneName {
    /// Of an outline.
    Text(String),
    /// Of the pixels in the other raster.
    Value(f64),
}

impl std::fmt::Display for ZoneName {
    fn fmt(&self, text: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ZoneName::Text(name) => name.fmt(text),
            ZoneName::Value(value) => value.fmt(text),
        }
    }
}

#[derive(Default)]
struct Found {
    sum: Sum,
    total: f64,
    area: f64,
    without_data: f64,
    /// The pixels and the area of each value, by its bits.
    counts: HashMap<u64, (u64, f64)>,
}

impl Raster {
    /// Sums up what the values of a band, counted from 1, stand for in each zone.
    pub fn zones(&self, band: usize, zones: &Zones, on_progress: OnProgress) -> Result<Zoned> {
        let about = self.number_band(band)?;
        let is_whole = Numbers::named(&about.data_type).is_some_and(Numbers::is_whole);
        let mut most_common = Common {
            is_counted: is_whole,
            kept: 0,
        };
        match zones {
            Zones::Outlines(outlines) => {
                let within = Within::new(&[(self, band)], false, Some(outlines))?;
                let mut found: Vec<Found> = Vec::new();
                found.resize_with(within.count(), Found::default);
                within.each_row(on_progress, &mut |row| {
                    let found = &mut found[row.zone];
                    for (index, _) in row.inside.iter().enumerate().filter(|(_, inside)| **inside) {
                        found.add(row.bands[0][index], row.areas[index], &mut most_common);
                    }
                    Ok(())
                })?;
                let zones = found.into_iter().zip(&outlines.list).enumerate();
                let zones = zones.map(|(index, (mut found, outline))| {
                    found.without_data += within.beside(index);
                    found.summed(ZoneName::Text(outline.name.clone()), &most_common)
                });
                Ok(Zoned {
                    zones: zones.collect(),
                    in_metres: within.in_metres(),
                })
            }
            &Zones::Values {
                raster,
                band: names,
            } => {
                raster.number_band(names)?;
                let within = Within::new(&[(self, band), (raster, names)], true, None)?;
                let mut places: HashMap<u64, usize> = HashMap::new();
                let mut found: Vec<(f64, Found)> = Vec::new();
                within.each_row(on_progress, &mut |row| {
                    let mut start = 0;
                    for same in row.bands[1].chunk_by(|one, next| one == next) {
                        let from = start;
                        start += same.len();
                        if same[0].is_nan() {
                            continue;
                        }
                        // So that 0 and -0 are the same.
                        let name = same[0] + 0.0;
                        let place = *places.entry(name.to_bits()).or_insert_with(|| {
                            found.push((name, Found::default()));
                            found.len() - 1
                        });
                        for index in from..start {
                            let (value, area) = (row.bands[0][index], row.areas[index]);
                            found[place].1.add(value, area, &mut most_common);
                        }
                    }
                    match found.len() > MOST_COUNTED {
                        true => Err(Error::new(format!(
                            "{} holds more than {MOST_COUNTED} different values, which are too many zones",
                            raster.info().path.display()
                        ))),
                        false => Ok(()),
                    }
                })?;
                if found.is_empty() {
                    return Err(Error::new("no zone lies where the file has pixels"));
                }
                found.sort_unstable_by(|one, next| one.0.total_cmp(&next.0));
                let zones = found
                    .into_iter()
                    .map(|(name, found)| found.summed(ZoneName::Value(name), &most_common));
                Ok(Zoned {
                    zones: zones.collect(),
                    in_metres: within.in_metres(),
                })
            }
        }
    }
}

/// Whether the values of each zone are counted one by one, and how many are.
struct Common {
    is_counted: bool,
    kept: usize,
}

impl Found {
    fn add(&mut self, value: f64, area: f64, common: &mut Common) {
        if value.is_nan() {
            self.without_data += area;
            return;
        }
        self.sum.add(value);
        self.total += value;
        self.area += area;
        if common.is_counted {
            let (count, covered) = self.counts.entry(value.to_bits()).or_default();
            common.kept += usize::from(*count == 0);
            *count += 1;
            *covered += area;
            common.is_counted = common.kept <= MOST_KEPT;
        } else {
            self.counts = HashMap::new();
        }
    }

    fn summed(self, name: ZoneName, common: &Common) -> Zone {
        let mut value_areas: Vec<ValueArea> = (self.counts.into_iter())
            .map(|(value, (pixels, area))| ValueArea {
                value: f64::from_bits(value),
                pixels,
                area,
            })
            .collect();
        value_areas.sort_unstable_by(|one, other| one.value.total_cmp(&other.value));
        let most = (value_areas.iter()).reduce(|most, next| match next.pixels > most.pixels {
            true => next,
            false => most,
        });
        let most = most.map(|most| most.value);
        Zone {
            name,
            pixels: self.sum.count(),
            area: self.area,
            area_without_data: self.without_data,
            sum: self.total,
            values: self.sum.values(),
            most_common: most.filter(|_| common.is_counted),
            value_areas: common.is_counted.then_some(value_areas),
        }
    }
}

impl Zoned {
    /// A row for each value in each zone: how many pixels it has there, their area, and the share of the zone's area with
    /// data that they cover, in percent. `None` when the areas of the values are not known.
    pub fn value_table(&self) -> Option<Table> {
        let titles = ["zone", "value", "pixels", "area", "percent"];
        let mut rows = Vec::new();
        for zone in &self.zones {
            for found in zone.value_areas.as_ref()? {
                rows.push(vec![
                    zone_cell(&zone.name),
                    Cell::Number(found.value),
                    Cell::Count(found.pixels),
                    Cell::Number(found.area),
                    Cell::Number(zone.percent(found.area)),
                ]);
            }
        }
        Some(Table::new(titles.map(str::to_owned).to_vec(), rows))
    }

    pub fn table(&self) -> Table {
        let titles = [
            "zone",
            "pixels",
            "area",
            "area_without_data",
            "sum",
            "mean",
            "lowest",
            "highest",
            "standard_deviation",
            "most_common",
        ];
        let rows = self.zones.iter().map(|zone| {
            let value = |pick: fn(&Values) -> f64| zone.values.as_ref().map(pick).into();
            vec![
                zone_cell(&zone.name),
                Cell::Count(zone.pixels),
                Cell::Number(zone.area),
                Cell::Number(zone.area_without_data),
                Cell::Number(zone.sum),
                value(|values| values.mean),
                value(|values| values.lowest),
                value(|values| values.highest),
                value(|values| values.standard_deviation),
                zone.most_common.into(),
            ]
        });
        Table::new(titles.map(str::to_owned).to_vec(), rows.collect())
    }
}

fn zone_cell(name: &ZoneName) -> Cell {
    match name {
        ZoneName::Text(name) => Cell::Text(name.clone()),
        ZoneName::Value(value) => Cell::Number(*value),
    }
}
