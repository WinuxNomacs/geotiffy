//! The report of what changed between two surveys: cut, fill and net, everywhere and in each of several areas, and a picture of
//! the change. It is a [`Report`], which a writer turns into a file.

use crate::change::{CutAndFill, Pixel, Summing, height_ratio};
use crate::crs::Crs;
use crate::cut::{Cut, Outlines, Polygon};
use crate::error::{Error, Result};
use crate::heights::HeightMismatch;
use crate::job::OnProgress;
use crate::made_by::today;
use crate::measures::Measures;
use crate::picture::Picture;
use crate::placed::{Affine, Area};
use crate::raster::Raster;
use crate::report::{Block, Figure, Report, ReportTable, grouped};
use crate::stockpiles::{count_text, name_of};
use crate::survey_report::{UNNAMED_HEIGHTS, rounded, systems};
use crate::surveyed::difference_colour;

/// The largest side of the picture, in pixels.
const PICTURE_SIDE: usize = 640;

/// Where nothing changed, or less than is not ignored.
const UNCHANGED: [u8; 4] = [226, 226, 226, 255];

/// What the report is asked for.
pub struct ChangeReport<'a> {
    /// That of the later survey, counted from 1.
    pub band: usize,
    pub before: &'a Raster,
    pub before_band: usize,
    /// Changes of the height by less than this are ignored, in the unit of the heights of the later survey.
    pub ignore_below: f64,
    /// Areas that get numbers of their own, such as the parts of a site.
    pub outlines: Option<&'a Outlines>,
    /// What the report shows sizes in. Without it, as the results are: metric, with heights in the unit of the file.
    pub units: Option<Measures>,
}

impl Raster {
    /// The report of how this surface, a later survey, differs from an earlier one of the same ground.
    pub fn change_report(&self, asked: &ChangeReport, on_progress: OnProgress) -> Result<Report> {
        let (band, before, before_band) = (asked.band, asked.before, asked.before_band);
        let unit = self.number_band(band)?.height_unit().map(str::to_owned);
        let unit = unit.as_deref().filter(|unit| !unit.is_empty());
        let ratio = height_ratio(self, band, before, before_band)?;
        // Surveys that do not line up cannot say how they are shifted.
        let shift = self.find_shift(band, before, before_band, None, &mut |done| {
            on_progress(done * 0.2)
        });
        let shift = match shift {
            Err(error) if error.is_cancelled() => return Err(error),
            shift => shift.ok().filter(|shift| shift.matters()),
        };
        let share = if asked.outlines.is_some() { 0.4 } else { 0.8 };
        let summing = Summing::new(self, band, before, before_band, asked.ignore_below, None)?;
        let mut map = ChangeMap::of((self.info().width, self.info().height));
        let summing = summing.go(
            &mut |done| on_progress(0.2 + done * share),
            &mut |row, pixels| {
                map.take(row, pixels);
                Ok(())
            },
        )?;
        let totals = summing.change();
        drop(summing);
        let within = match asked.outlines {
            Some(outlines) => self.cut_and_fill_within(
                band,
                before,
                before_band,
                asked.ignore_below,
                outlines,
                &mut |done| on_progress(0.6 + done * 0.4),
            )?,
            None => Vec::new(),
        };

        let (after_name, before_name) = (name_of(self), name_of(before));
        let (factor, shown_unit) = match asked.units {
            Some(units) => units.differences(unit, totals.in_metres),
            None => (1.0, unit.map(str::to_owned)),
        };
        let height = |value: f64| match &shown_unit {
            Some(unit) => format!("{} {unit}", rounded(value * factor)),
            None => rounded(value),
        };
        let units = asked.units.unwrap_or_default();
        let (square, cubic) = units.of_results(totals.in_metres);
        let volume = |value: f64| grouped(cubic.of(value), 1);
        let area = |value: f64| grouped(square.of(value), 1);
        let (square, cubic) = (square.name, cubic.name);
        let mut blocks = vec![Block::Text(format!(
            "How the ground changed from {before_name} to {after_name}. Made with Geotiffy {} on {}.",
            env!("CARGO_PKG_VERSION"),
            today()
        ))];
        blocks.push(Block::Text(
            "What was lowered is cut, and what was raised is fill. Net is fill less cut.".into(),
        ));
        for (raster, band, name) in [
            (before, before_band, &before_name),
            (self, band, &after_name),
        ] {
            if let Some(about) = raster.number_band(band)?.about_heights() {
                blocks.push(Block::Text(format!("{name}: {about}")));
            }
        }
        if let Some(text) = units.explained() {
            blocks.push(Block::Text(text.into()));
        }
        if let Some(shift) = &shift {
            let (east, north) = shift.distance;
            let pixels = format!("{:.1} pixels", shift.pixels.0.hypot(shift.pixels.1));
            let far = match shift.unit.as_deref() {
                Some("metre") => format!(
                    "{:.2} {}, which is {pixels}",
                    units.length().of(east.hypot(north)),
                    units.length().name
                ),
                _ => pixels,
            };
            blocks.push(Block::Text(format!(
                "The surveys look shifted against each other, by about {far}. Slopes then show as cut on one side and fill on the other that are not there: line the surveys up first."
            )));
        }

        blocks.push(Block::Heading("Cut and fill".into()));
        let mut rows = vec![
            vec!["Cut".into(), volume(totals.cut), area(totals.cut_area)],
            vec!["Fill".into(), volume(totals.fill), area(totals.fill_area)],
            vec!["Net".into(), volume(totals.net()), String::new()],
        ];
        let titles = |first: &str, others: &[String]| -> Vec<String> {
            let others = others.iter().cloned();
            std::iter::once(first.to_owned()).chain(others).collect()
        };
        if asked.ignore_below > 0.0 {
            let name = format!("Ignored, less than {}", height(asked.ignore_below));
            let ignored = [
                (format!("{name}: cut"), totals.ignored_cut, String::new()),
                (
                    format!("{name}: fill"),
                    totals.ignored_fill,
                    area(totals.ignored_area),
                ),
            ];
            rows.extend(ignored.map(|(name, size, area)| vec![name, volume(size), area]));
        } else {
            let area = area(totals.ignored_area);
            rows.push(vec!["Not changed".into(), String::new(), area]);
        }
        rows.push(vec![
            "Without data in one of them".into(),
            String::new(),
            area(totals.area_without_data),
        ]);
        let columns = [format!("Volume, {cubic}"), format!("Area, {square}")];
        blocks.push(Block::Table(ReportTable {
            titles: titles("Everywhere", &columns),
            rows,
        }));
        let mut most = Vec::new();
        if let Some(largest) = totals.largest_cut {
            most.push(format!("lowered by {} at most", height(largest)));
        }
        if let Some(largest) = totals.largest_fill {
            most.push(format!("raised by {} at most", height(largest)));
        }
        blocks.push(Block::Text(match most.is_empty() {
            true => "Nothing changed by as much as is not ignored.".into(),
            false => format!("The ground was {}.", most.join(" and ")),
        }));

        if let Some(outlines) = asked.outlines {
            blocks.push(Block::Heading("In each area".into()));
            let columns = [
                format!("Cut, {cubic}"),
                format!("Fill, {cubic}"),
                format!("Net, {cubic}"),
                format!("Area of cut, {square}"),
                format!("Area of fill, {square}"),
                format!("Without data, {square}"),
            ];
            let row = |name: &str, change: &CutAndFill| {
                vec![
                    name.to_owned(),
                    volume(change.cut),
                    volume(change.fill),
                    volume(change.net()),
                    area(change.cut_area),
                    area(change.fill_area),
                    area(change.area_without_data),
                ]
            };
            let named = outlines.list.iter().zip(&within);
            blocks.push(Block::Table(ReportTable {
                titles: titles("Area", &columns),
                rows: (named.map(|(outline, change)| row(&outline.name, change))).collect(),
            }));
            if outlines.left_out > 0 {
                blocks.push(Block::Text(format!(
                    "{} without an outline left out.",
                    count_text(outlines.left_out, "feature", "features")
                )));
            }
        }

        blocks.push(Block::Heading("Where the ground changed".into()));
        let strongest = map.strongest();
        let (outlines, labels) = match asked.outlines {
            Some(outlines) => self.on_picture(outlines, map.size)?,
            None => Default::default(),
        };
        let colours = match strongest {
            Some(strongest) => format!(
                "Cut in red and fill in blue, the strongest from {} on. Grey where nothing changed{}.",
                height(strongest),
                match asked.ignore_below > 0.0 {
                    true => format!(" by {} or more", height(asked.ignore_below)),
                    false => String::new(),
                }
            ),
            None => "Grey where nothing changed.".to_owned(),
        };
        blocks.push(Block::Figure(Figure {
            picture: map.picture(strongest.unwrap_or(1.0)),
            outlines,
            dots: Vec::new(),
            labels,
            caption: colours,
        }));

        blocks.push(Block::Heading("What was compared".into()));
        let crs = [before.info().crs.as_ref(), self.info().crs.as_ref()];
        let bands = [
            (before.number_band(before_band)?.height_unit()).map(str::to_owned),
            unit.map(str::to_owned),
        ];
        let rows = [
            ("Earlier survey", &before_name, before_band),
            ("Later survey", &after_name, band),
        ];
        let rows = rows.iter().zip(crs).zip(bands);
        let rows = rows.map(|(((what, name, band), crs), unit)| {
            let [place, heights] = systems(crs);
            let unit = unit.unwrap_or_else(|| "not named in the file".to_owned());
            vec![
                (*what).to_owned(),
                (*name).clone(),
                band.to_string(),
                place,
                heights,
                unit,
            ]
        });
        let columns = [
            "File",
            "Band",
            "Coordinate system",
            "Heights",
            "Unit of heights",
        ];
        blocks.push(Block::Table(ReportTable {
            titles: titles("", &columns.map(String::from)),
            rows: rows.collect(),
        }));
        if ratio != 1.0 {
            blocks.push(Block::Text(
                "The heights of the earlier survey were converted to the unit of the later one."
                    .into(),
            ));
        }
        for (raster, name) in [(before, &before_name), (self, &after_name)] {
            if let Some((from, to)) = raster.converted_heights() {
                blocks.push(Block::Text(format!(
                    "The heights of {name} were converted: from {from} to {to}."
                )));
            }
        }
        if let Some((before, after)) = crs[0].zip(crs[1])
            && let Some(mismatch) = HeightMismatch::between(before, after, self.info().middle())
        {
            blocks.push(Block::Text(mismatch.text(&before_name, &after_name)));
        }
        if crs.iter().any(|crs| crs.and_then(Crs::heights).is_none()) {
            blocks.push(Block::Text(UNNAMED_HEIGHTS.into()));
        }
        Ok(Report {
            title: format!("Change from {before_name} to {after_name}"),
            blocks,
        })
    }

    /// The outer edges of outlines, and the name of each with its place, on a picture of the whole raster.
    #[allow(clippy::type_complexity)]
    fn on_picture(
        &self,
        outlines: &Outlines,
        (width, height): (usize, usize),
    ) -> Result<(Vec<Vec<(f64, f64)>>, Vec<(String, (f64, f64))>)> {
        let info = self.info();
        let transform = self.transform().unwrap_or(Affine::UNPLACED.0);
        let to_pixels =
            (Affine(transform).inverse()).ok_or_else(|| Error::new("its pixels have no size"))?;
        let across = width as f64 / info.width as f64;
        let down = height as f64 / info.height as f64;
        // To a tenth of a pixel of the picture.
        let pixel = transform[1]
            .hypot(transform[4])
            .min(transform[2].hypot(transform[5]));
        let exactness = pixel / across.max(down) / 10.0;
        let mut rings = Vec::new();
        let mut labels = Vec::new();
        for outline in &outlines.list {
            let cut = Cut {
                shape: crate::cut::Shape::Polygons(outline.polygons.clone()),
                crs: outlines.crs.clone(),
            };
            let polygons: Vec<Polygon> = cut.outlines(info.crs.as_ref(), exactness)?;
            let placed = polygons.iter().flatten().map(|ring| {
                let corners = ring.iter().map(|&corner| to_pixels.apply(corner));
                corners.map(|(x, y)| (x * across, y * down)).collect()
            });
            let first = rings.len();
            rings.extend(placed);
            let corners = rings.get(first).into_iter().flatten().copied();
            // In its middle, clear of the edges.
            if let Some(around) = Area::around(corners) {
                let middle = (
                    (around.west + around.east) / 2.0,
                    (around.south + around.north) / 2.0,
                );
                labels.push((outline.name.clone(), middle));
            }
        }
        Ok((rings, labels))
    }
}

/// The change, on average in each of the squares of a picture.
struct ChangeMap {
    /// Of the raster.
    of: (usize, usize),
    /// Of the squares, across and down: not more than there are pixels.
    squares: (usize, usize),
    /// Of the picture.
    size: (usize, usize),
    /// The sum of the changes in each square, cut below 0, and how many pixels have data there.
    found: Vec<(f64, u32)>,
}

impl ChangeMap {
    fn of(of: (usize, usize)) -> Self {
        let scale = PICTURE_SIDE as f64 / of.0.max(of.1) as f64;
        let side = |length: usize| ((length as f64 * scale).round() as usize).max(1);
        let size = (side(of.0), side(of.1));
        let squares = (size.0.min(of.0), size.1.min(of.1));
        ChangeMap {
            of,
            squares,
            size,
            found: vec![(0.0, 0); squares.0 * squares.1],
        }
    }

    fn take(&mut self, row: usize, pixels: &[Pixel]) {
        let start = row * self.squares.1 / self.of.1 * self.squares.0;
        for (column, pixel) in pixels.iter().enumerate() {
            if pixel.change.is_nan() {
                continue;
            }
            let square = &mut self.found[start + column * self.squares.0 / self.of.0];
            square.0 += pixel.change * f64::from(pixel.class);
            square.1 += 1;
        }
    }

    fn changes(&self) -> impl Iterator<Item = Option<f64>> {
        (self.found.iter()).map(|&(sum, count)| (count > 0).then(|| sum / f64::from(count)))
    }

    /// The change that all but one in fifty of the squares that changed are within. `None` when none did.
    fn strongest(&self) -> Option<f64> {
        let changed = self.changes().flatten().filter(|change| *change != 0.0);
        let mut sizes: Vec<f64> = changed.map(f64::abs).collect();
        sizes.sort_by(f64::total_cmp);
        let last = sizes.len().checked_sub(1)?;
        Some(sizes[last * 98 / 100])
    }

    /// Without data it is see-through.
    fn picture(&self, strongest: f64) -> Picture {
        let colours: Vec<[u8; 4]> = (self.changes())
            .map(|change| match change {
                None => [0; 4],
                Some(0.0) => UNCHANGED,
                Some(change) => {
                    // Red for what was taken away.
                    let [red, green, blue] = difference_colour(-change, strongest);
                    [red, green, blue, 255]
                }
            })
            .collect();
        let (width, height) = self.size;
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            let start = y * self.squares.1 / height * self.squares.0;
            for x in 0..width {
                rgba.extend(colours[start + x * self.squares.0 / width]);
            }
        }
        Picture {
            width,
            height,
            rgba,
        }
    }
}
