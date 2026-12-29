//! The report of stockpiles: the volume of each pile above several bases side by side, the tonnes from a density, and for each
//! pile a picture of its outline and a section along its longest axis. It is a [`Report`], which a writer turns into a file.

use crate::crs::Crs;
use crate::cut::Outlines;
use crate::error::{Error, Result};
use crate::heights::HeightMismatch;
use crate::job::OnProgress;
use crate::made_by::today;
use crate::map_picture::{Drawn, draw_map};
use crate::measures::Measures;
use crate::placed::{Area, PlacedRaster};
use crate::profile::Profile;
use crate::ramps::Ramp;
use crate::raster::Raster;
use crate::relief::{Light, metres_of};
use crate::report::{Block, Chart, ChartLine, Figure, Report, ReportTable, grouped};
use crate::ruler::Ruler;
use crate::style::{Channel, Colours, Range, Rule, Style, Within};
use crate::volumes::{Base, Rim, Volumes};

/// Piles past this many are in the tables, but get no picture and no section: the file stays small enough to send.
pub const MOST_PICTURED: usize = 50;

/// The largest side of the picture of a pile, in pixels.
const PICTURE_SIDE: f64 = 360.0;

/// The most places along the section of a pile.
const MOST_PLACES: f64 = 400.0;

/// The most corners of an outline that its longest axis is looked for among.
const MOST_CORNERS: usize = 400;

/// What the report is asked for.
pub struct StockpileReport<'a> {
    /// That of the surface, counted from 1.
    pub band: usize,
    /// A base beside those from the rim of each pile: a level or another surface. One from the rim is among those already.
    pub chosen: Option<&'a Base<'a>>,
    /// In tonnes for each cubic metre.
    pub density: Option<f64>,
    /// What the report shows sizes in. Without it, as the results are: metric, with heights in the unit of the file.
    pub units: Option<Measures>,
}

impl Raster {
    /// The report of the stockpiles in `outlines`, on this raster as their surface.
    pub fn stockpile_report(
        &self,
        outlines: &Outlines,
        asked: &StockpileReport,
        on_progress: OnProgress,
    ) -> Result<Report> {
        if let Some(density) = asked.density
            && !(density.is_finite() && density > 0.0)
        {
            return Err(Error::new("the density must be a number more than 0"));
        }
        let unit = self
            .number_band(asked.band)?
            .height_unit()
            .map(str::to_owned);
        let file = name_of(self);
        let rims = [
            (Rim::Plane, "Plane of the rim"),
            (Rim::Lowest, "Lowest of the rim"),
            (Rim::Mean, "Mean of the rim"),
        ];
        let mut bases: Vec<(String, Base)> = (rims.iter())
            .map(|(rim, name)| ((*name).to_owned(), Base::Rim(*rim)))
            .collect();
        let chosen_name = match asked.chosen {
            Some(Base::Level(level)) => {
                let name = format!("Level {}{}", plain(*level), unit_text(unit.as_deref()));
                bases.push((name.clone(), Base::Level(*level)));
                Some(name)
            }
            Some(Base::Raster { raster, band }) => {
                let name = format!("Surface {}", name_of(raster));
                let base = Base::Raster {
                    raster,
                    band: *band,
                };
                bases.push((name.clone(), base));
                Some(name)
            }
            Some(Base::Rim(rim)) => (rims.iter())
                .find(|(it, _)| it == rim)
                .map(|(_, name)| (*name).to_owned()),
            None => None,
        };
        // Each base reads the surface once, or twice for a rim; the pictures come last.
        let share = 0.8 / bases.len() as f64;
        let mut found: Vec<std::result::Result<Volumes, String>> = Vec::new();
        for (index, (_, base)) in bases.iter().enumerate() {
            let begun = index as f64 * share;
            let volumes = self.volumes(asked.band, Some(outlines), base, &mut |done| {
                on_progress(begun + done * share)
            });
            match volumes {
                Ok(volumes) => found.push(Ok(volumes)),
                Err(error) if error.is_cancelled() => return Err(error),
                Err(error) => found.push(Err(error.to_string())),
            }
        }
        let in_metres = (found.iter().flatten())
            .next()
            .is_none_or(|it| it.in_metres);
        let units = asked.units.unwrap_or_default();
        let (square, cubic) = units.of_results(in_metres);
        let volume_text = |value: f64| grouped(cubic.of(value), 1);
        let weight = units.weight();
        let weight_text = |tonnes: f64| grouped(weight.of(tonnes), 1);
        let square_text = |value: f64| grouped(square.of(value), 1);
        let (square, cubic) = (square.name, cubic.name);

        let mut blocks = vec![Block::Text(format!(
            "{} on {file}, band {}. Made with Geotiffy {} on {}.",
            count_text(outlines.list.len(), "pile", "piles"),
            asked.band,
            env!("CARGO_PKG_VERSION"),
            today()
        ))];
        let mut about = String::from(
            "The volume of a pile is what lies above its base, inside its outline. The base of the rim follows from the heights along the outline: the tilted plane closest to them, as under a pile on a slope, their lowest, or their mean.",
        );
        if let Some(name) = &chosen_name {
            about += &format!(" The base chosen is \"{name}\".");
        }
        blocks.push(Block::Text(about));
        if let Some(about) = self.number_band(asked.band)?.about_heights() {
            blocks.push(Block::Text(about));
        }
        if let Some(Base::Raster { raster, .. }) = asked.chosen
            && let Some((own, others)) = (self.info().crs.as_ref()).zip(raster.info().crs.as_ref())
            && let Some(mismatch) = HeightMismatch::between(own, others, self.info().middle())
        {
            blocks.push(Block::Text(mismatch.text(&file, &name_of(raster))));
        }
        if let Some(text) = units.explained() {
            blocks.push(Block::Text(text.into()));
        }
        for ((name, _), volumes) in bases.iter().zip(&found) {
            if let Err(problem) = volumes {
                blocks.push(Block::Text(format!(
                    "{name} could not be found: {problem}."
                )));
            }
        }
        let rim_found = found[0].as_ref().ok();
        for (index, outline) in outlines.list.iter().enumerate() {
            let share = rim_found.and_then(|it| it.volumes[index].rim_with_data);
            if let Some(share) = share.filter(|share| *share < 0.9) {
                blocks.push(Block::Text(format!(
                    "Only {:.0}% of the rim of {} has heights: its base may be off.",
                    share * 100.0,
                    outline.name
                )));
            }
        }
        if outlines.left_out > 0 {
            blocks.push(Block::Text(format!(
                "{} without an outline left out.",
                count_text(outlines.left_out, "feature", "features")
            )));
        }

        let area_of = |index: usize| {
            let area = (found.iter().flatten()).next()?.volumes[index].area;
            Some(square_text(area))
        };
        let volume_of = |base: usize, index: usize| -> Option<f64> {
            Some(found[base].as_ref().ok()?.volumes[index].above)
        };
        let mut titles = vec!["Pile".to_owned(), format!("Area, {square}")];
        titles.extend(bases.iter().map(|(name, _)| format!("{name}, {cubic}")));
        let rows = (outlines.list.iter().enumerate())
            .map(|(index, outline)| {
                let mut row = vec![outline.name.clone(), area_of(index).unwrap_or_default()];
                for base in 0..bases.len() {
                    row.push(volume_of(base, index).map_or_else(String::new, volume_text));
                }
                row
            })
            .collect();
        blocks.push(Block::Heading("Volume above each base".into()));
        blocks.push(Block::Table(ReportTable { titles, rows }));
        if let Some(density) = asked.density {
            blocks.push(Block::Heading(format!(
                "{} at {} {}",
                match units {
                    Measures::Metric => "Tonnes",
                    Measures::Us => "Tons",
                },
                units.density_text(density),
                units.density().name
            )));
            match in_metres {
                false => blocks.push(Block::Text(
                    "The surface does not say that its heights and places are in metres, so there are no weights.".into(),
                )),
                true => {
                    let mut titles = vec!["Pile".to_owned()];
                    titles.extend(bases.iter().map(|(name, _)| format!("{name}, {}", weight.name)));
                    let rows = (outlines.list.iter().enumerate())
                        .map(|(index, outline)| {
                            let mut row = vec![outline.name.clone()];
                            for base in 0..bases.len() {
                                let tonnes = volume_of(base, index).map(|it| it * density);
                                row.push(tonnes.map_or_else(String::new, weight_text));
                            }
                            row
                        })
                        .collect();
                    blocks.push(Block::Table(ReportTable { titles, rows }));
                }
            }
        }

        // The pictures and sections, on the map of the outlines.
        let placed = PlacedRaster::new(self.again()?, outlines.crs.as_ref())?;
        let other = match asked.chosen {
            Some(Base::Raster { raster, band }) => Some((
                PlacedRaster::new(raster.again()?, outlines.crs.as_ref())?,
                *band,
            )),
            _ => None,
        };
        let level = match asked.chosen {
            Some(Base::Level(level)) => Some(*level),
            _ => None,
        };
        let ruler = Ruler::new(outlines.crs.as_ref()).or_else(|_| Ruler::new(None))?;
        let in_degrees = outlines.crs.as_ref().is_some_and(Crs::is_geographic);
        let pictured = outlines.list.len().min(MOST_PICTURED);
        for (index, outline) in outlines.list.iter().take(pictured).enumerate() {
            blocks.push(Block::Heading(outline.name.clone()));
            let rows: Vec<Vec<String>> = (bases.iter().zip(&found))
                .filter_map(|((name, _), volumes)| {
                    let volume = &volumes.as_ref().ok()?.volumes[index];
                    let mut row = vec![
                        name.clone(),
                        volume_text(volume.above),
                        volume_text(volume.below),
                        volume_text(volume.net()),
                    ];
                    if let Some(density) = asked.density.filter(|_| in_metres) {
                        row.push(weight_text(volume.above * density));
                    }
                    Some(row)
                })
                .collect();
            let mut titles = vec![
                "Base".to_owned(),
                format!("Above, {cubic}"),
                format!("Below, {cubic}"),
                format!("Net, {cubic}"),
            ];
            if asked.density.is_some() && in_metres {
                titles.push(format!("Above, {}", weight.name));
            }
            blocks.push(Block::Table(ReportTable { titles, rows }));
            let corners: Vec<(f64, f64)> = (outline.polygons.iter())
                .filter_map(|polygon| polygon.first())
                .flatten()
                .copied()
                .collect();
            let Some((one, other_end)) = longest_axis(&corners, in_degrees) else {
                continue;
            };
            // In the units of the map, as the sides of the pixels are.
            let length = (one.0 - other_end.0).hypot(one.1 - other_end.1);
            let step = (placed.shorter_side()).max(length / MOST_PLACES);
            let section = Profile::along(&[one, other_end], &ruler, step)?;
            let surface = placed.values_along(&section, asked.band)?;
            let mut lines = vec![ChartLine {
                name: file.clone(),
                values: surface.values.clone(),
            }];
            if let Some((other, band)) = &other {
                let base = other.values_along(&section, *band)?;
                // Drawn in the unit of the pile.
                let ratio = match base.height_unit == surface.height_unit {
                    true => 1.0,
                    false => {
                        metres_of(base.height_unit.as_deref())?
                            / metres_of(surface.height_unit.as_deref())?
                    }
                };
                let values = base.values.into_iter();
                lines.push(ChartLine {
                    name: format!("Base: {}", name_of(other.raster())),
                    values: values.map(|it| it.map(|height| height * ratio)).collect(),
                });
            }
            if let Some(level) = level {
                lines.push(ChartLine {
                    name: format!("Base: level {}", plain(level)),
                    values: vec![Some(level); section.points.len()],
                });
            }
            let heights = surface.values.iter().flatten();
            let range = heights.fold(None, |range: Option<(f64, f64)>, &it| match range {
                None => Some((it, it)),
                Some((low, high)) => Some((low.min(it), high.max(it))),
            });
            blocks.push(Block::Figure(figure(
                &placed,
                asked.band,
                &outline.polygons,
                range,
                &outline.name,
            )?));
            let (length, length_unit) = match section.in_metres {
                true => (units.length().name, units.length().size),
                false => ("units of the map", 1.0),
            };
            blocks.push(Block::Chart(Chart {
                caption: format!("Section of {} along its longest axis", outline.name),
                across: format!("Along the axis, {length}"),
                up: format!(
                    "Height{}",
                    unit.as_deref()
                        .map_or(String::new(), |it| format!(", {it}"))
                ),
                distances: (section.points.iter())
                    .map(|it| it.distance / length_unit)
                    .collect(),
                lines,
            }));
            on_progress(0.8 + 0.2 * (index + 1) as f64 / pictured as f64)
                .is_continue()
                .then_some(())
                .ok_or_else(Error::cancelled)?;
        }
        if outlines.list.len() > pictured {
            blocks.push(Block::Text(format!(
                "Pictures and sections are given for the first {pictured} piles of {}.",
                outlines.list.len()
            )));
        }
        Ok(Report {
            title: format!("Stockpiles on {file}"),
            blocks,
        })
    }
}

/// The picture of a pile: the surface around its outline in colours for its heights, shaded, with the outline over it.
fn figure(
    placed: &PlacedRaster,
    band: usize,
    polygons: &[Vec<Vec<(f64, f64)>>],
    range: Option<(f64, f64)>,
    name: &str,
) -> Result<Figure> {
    let corners = polygons.iter().flatten().flatten();
    let (mut west, mut south, mut east, mut north) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for &(x, y) in corners {
        (west, south, east, north) = (west.min(x), south.min(y), east.max(x), north.max(y));
    }
    if !(west < east || south < north) {
        return Err(Error::new(format!("the outline of {name} has no size")));
    }
    // A margin around it, and room for a thin one.
    let margin = (east - west).max(north - south) * 0.15;
    let area = Area {
        west: west - margin,
        south: south - margin,
        east: east + margin,
        north: north + margin,
    };
    let scale = PICTURE_SIDE / area.width().max(area.height());
    let (width, height) = (
        (area.width() * scale).round().max(1.0) as usize,
        (area.height() * scale).round().max(1.0) as usize,
    );
    let (low, high) = range.unwrap_or((0.0, 1.0));
    let channel = Channel {
        band,
        rule: Rule::Typed,
        within: Within::File,
        range: Range::new(low, high.max(low)),
        is_estimate: false,
    };
    let style: Style = Colours::Ramp {
        channel,
        ramp: Ramp::Batlow,
        is_reversed: false,
        light: Some(Light::USUAL),
    }
    .into();
    let layer = Drawn::Raster {
        raster: placed,
        style: &style,
        opacity: 1.0,
        shade: None,
    };
    let drawing = draw_map(&[layer], area, width, height)?;
    let in_pixels = |(x, y): (f64, f64)| {
        (
            (x - area.west) / area.width() * width as f64,
            (area.north - y) / area.height() * height as f64,
        )
    };
    let outlines = (polygons.iter().flatten())
        .map(|ring| ring.iter().copied().map(in_pixels).collect())
        .collect();
    Ok(Figure {
        picture: drawing.picture,
        outlines,
        dots: Vec::new(),
        labels: Vec::new(),
        caption: format!("{name}, with its outline"),
    })
}

/// The two corners furthest apart, among an even share of them when there are many.
fn longest_axis(corners: &[(f64, f64)], in_degrees: bool) -> Option<((f64, f64), (f64, f64))> {
    // A degree of longitude is shorter away from the equator.
    let across = match corners.first().filter(|_| in_degrees) {
        Some(corner) => corner.1.to_radians().cos(),
        None => 1.0,
    };
    let every = corners.len().div_ceil(MOST_CORNERS).max(1);
    let some: Vec<(f64, f64)> = corners.iter().step_by(every).copied().collect();
    let mut best = None;
    let mut longest = 0.0;
    for (index, one) in some.iter().enumerate() {
        for other in &some[index + 1..] {
            let length = ((one.0 - other.0) * across).hypot(one.1 - other.1);
            if length > longest {
                (longest, best) = (length, Some((*one, *other)));
            }
        }
    }
    best
}

pub(crate) fn name_of(raster: &Raster) -> String {
    let path = &raster.info().path;
    path.file_name().map_or_else(
        || path.display().to_string(),
        |it| it.to_string_lossy().into_owned(),
    )
}

fn unit_text(unit: Option<&str>) -> String {
    unit.map_or(String::new(), |it| format!(" {it}"))
}

pub(crate) fn count_text(count: usize, one: &str, more: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {more}"),
    }
}

/// Without the digits that come only from binary numbers.
pub(crate) fn plain(number: f64) -> String {
    crate::identify::number_text(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_longest_axis_joins_the_corners_furthest_apart() {
        let corners = [(0.0, 0.0), (10.0, 0.0), (10.0, 3.0), (0.0, 3.0)];
        let (one, other) = longest_axis(&corners, false).unwrap();
        assert_eq!((one.0 - other.0).hypot(one.1 - other.1), 109.0_f64.sqrt());
        assert_eq!(longest_axis(&[(1.0, 1.0)], false), None);
    }
}
