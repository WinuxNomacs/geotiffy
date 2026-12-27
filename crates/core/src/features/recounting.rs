//! Heights of features counted from something else, in their corners or in a column.

use std::sync::OnceLock;

use super::{Entries, Features, Holds};
use crate::crs::Crs;
use crate::error::{Error, Result, printable};
use crate::heights::{
    AddedHeights, ConvertedHeights, HeightChange, HeightsFrom, ModelFolder, no_crs, notes,
};
use crate::raster::foot_of;
use crate::relief::metres;

/// Where the features of a layer have their heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeightsIn {
    /// In each corner.
    Shapes,
    /// In a column of numbers, counted from 0, for features that are one point each.
    Column(usize),
}

impl Features {
    /// The place in the middle, as longitude and latitude in degrees, to look for models with. `None` when the layer is empty or
    /// does not say where it is.
    pub fn middle_in_degrees(&self) -> Option<(f64, f64)> {
        let area = self.info.extent?;
        let middle = (
            (area.west + area.east) / 2.0,
            (area.south + area.north) / 2.0,
        );
        let degrees = Crs::from_epsg(4326).ok()?;
        crate::convert_points(self.info.crs.as_ref()?, &degrees, &[middle])
            .ok()?
            .pop()?
    }

    /// What its heights are in when nobody says otherwise: feet where its coordinate system is in feet, or else metres.
    pub fn height_unit(&self) -> &'static str {
        let reference = self.info.crs.as_ref().and_then(|crs| crs.reference().ok());
        reference.as_ref().and_then(foot_of).unwrap_or("m")
    }

    /// The same features with their heights counted from something else. The heights are in `unit`, or without it in
    /// [`Features::height_unit`]. The places
    /// stay, and so do heights above the ground. The system of the result names what heights in corners count from, where it
    /// can.
    pub fn convert_heights(
        &self,
        held: HeightsIn,
        (from, to): (HeightsFrom, HeightsFrom),
        unit: Option<&str>,
        models: &ModelFolder,
    ) -> Result<(Features, ConvertedHeights)> {
        let unit = unit.unwrap_or_else(|| self.height_unit());
        let metres = metres(unit).ok_or_else(|| {
            Error::new(format!(
                "\"{}\" is not known as a unit of length, such as m or ft",
                printable(unit)
            ))
        })?;
        let crs = self.info.crs.as_ref().ok_or_else(no_crs)?;
        let mut change = HeightChange::new(crs, from, to, models)?;
        let mut notes = notes(crs, from, to);
        let mut new = self.clone();
        let mut added = AddedHeights::default();
        match held {
            HeightsIn::Shapes => {
                if !self.has_heights().0 {
                    return Err(Error::new("its shapes have no heights"));
                }
                let changes = change.at(&self.corners)?;
                for (height, change) in new.heights.iter_mut().zip(changes) {
                    *height = added.to(*height, change / metres);
                }
                let named = match to {
                    HeightsFrom::Ellipsoid => crs.above_ellipsoid()?,
                    HeightsFrom::Model(model) => Some(crs.with_heights(model.to, metres)?),
                };
                if named.is_none() {
                    notes.push(crs.names_no_ellipsoid());
                }
                new.info.crs = Some(match named {
                    Some(named) => named,
                    None => crs.without_heights()?,
                });
                let known = new.heights.iter().copied().filter(|it| it.is_finite());
                new.info.heights = known.fold(None, |range, height| {
                    let (low, high) = range.unwrap_or((height, height));
                    Some((f64::min(low, height), f64::max(high, height)))
                });
                new.feature_heights = OnceLock::new();
            }
            HeightsIn::Column(column) => {
                let about = (self.info.columns.get(column))
                    .ok_or_else(|| Error::new("there is no such column"))?;
                let mut heights: Vec<Option<f64>> = match &*self.entries[column] {
                    Entries::Number(all) => all.clone(),
                    Entries::Whole(all) => all.iter().map(|it| it.map(|it| it as f64)).collect(),
                    Entries::Text(_) => {
                        return Err(Error::new(format!(
                            "the column {} holds text, not heights",
                            about.name
                        )));
                    }
                };
                let places = (0..self.len()).map(|feature| {
                    let mut corners = self.shapes(feature).flat_map(|it| it.rings());
                    match (corners.next(), corners.next()) {
                        (None, _) => Ok((f64::NAN, f64::NAN)),
                        (Some(([place], _)), None) => Ok(*place),
                        _ => Err(Error::new(format!(
                            "feature {feature} is not one point, so its height in a column has no one place"
                        ))),
                    }
                });
                let places: Vec<(f64, f64)> = places.collect::<Result<_>>()?;
                for (height, change) in heights.iter_mut().zip(change.at(&places)?) {
                    *height = height
                        .map(|height| added.to(height, change / metres))
                        .filter(|it| it.is_finite());
                }
                notes.push(format!(
                    "no file says what the heights in a column count from: name it in the name of the column, {}, or beside the file",
                    about.name
                ));
                new.entries[column] = Entries::Number(heights).into();
                new.info.columns[column].holds = Holds::Number;
            }
        }
        // It is no longer what its file holds.
        new.info.declared = None;
        new.info.table = None;
        new.fids = Vec::new().into();
        let made = ConvertedHeights {
            unit: Some(unit.to_owned()),
            ..added.finish(notes)?
        };
        Ok((new, made))
    }
}
