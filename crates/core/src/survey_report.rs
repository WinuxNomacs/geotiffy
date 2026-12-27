//! The report of a surface checked against surveyed points: how far it lies from them, what may explain it, a picture with the
//! points in the colours of their differences, and the points themselves. It is a [`Report`], which a writer turns into a file.

use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::heights::HeightMismatch;
use crate::made_by::today;
use crate::map_picture::{Drawn, draw_map};
use crate::measures::Measures;
use crate::placed::{Area, PlacedRaster};
use crate::ramps::Ramp;
use crate::relief::Light;
use crate::report::{Block, Dot, Figure, Report, ReportTable};
use crate::stockpiles::{count_text, name_of, plain};
use crate::style::{Channel, Colours, Range, Rule, Style, Within};
use crate::surveyed::{SurveyCheck, difference_colour};

/// Points past this many are left out of the table of the report, those with the smallest differences.
pub const MOST_POINTS_LISTED: usize = 1000;

/// Points past this many are left out of the picture, evenly.
const MOST_DRAWN: usize = 2000;

/// So many points with the largest differences have their names in the picture.
const MOST_NAMED: usize = 5;

/// The largest side of the picture, in pixels.
const PICTURE_SIDE: f64 = 640.0;

/// What the report is asked for.
pub struct AccuracyReport<'a> {
    pub check: &'a SurveyCheck,
    /// That of the surface which was checked, counted from 1.
    pub band: usize,
    /// What the points are called, such as the name of their file.
    pub points: &'a str,
    /// The coordinate system that their file names.
    pub points_crs: Option<&'a Crs>,
    /// The largest RMSE that is allowed, in the unit of the surface. The report says whether it is met.
    pub allowed: Option<f64>,
    /// What the report shows sizes in. Without it, as the results are: metric, with heights in the unit of the file.
    pub units: Option<Measures>,
}

/// What a report says of the coordinate system of a file and of what its heights are counted from.
pub(crate) fn systems(crs: Option<&Crs>) -> [String; 2] {
    let none = || "not named in the file".to_owned();
    [
        crs.map_or_else(none, |crs| crs.name.clone()),
        crs.and_then(Crs::heights).unwrap_or_else(none),
    ]
}

/// What to mind when the files do not say what their heights are counted from.
pub(crate) const UNNAMED_HEIGHTS: &str = "Not every file names what its heights are counted from. The numbers hold only if it is the same for all of them, such as the same height system or the same known point.";

/// To three places, without the digits that come only from binary numbers.
pub(crate) fn rounded(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    plain(if rounded == 0.0 { 0.0 } else { rounded })
}

impl PlacedRaster {
    /// The report of a check of this surface, on the map that it was checked on.
    pub fn accuracy_report(&self, asked: &AccuracyReport) -> Result<Report> {
        if let Some(allowed) = asked.allowed
            && !(allowed.is_finite() && allowed > 0.0)
        {
            return Err(Error::new("the RMSE allowed must be a number more than 0"));
        }
        let check = asked.check;
        let summary = (check.summary)
            .ok_or_else(|| Error::new("no point could be compared with the surface"))?;
        let unit = check.unit.as_deref().filter(|unit| !unit.is_empty());
        let is_placed = self.raster().info().crs.is_some();
        let (factor, unit) = match asked.units {
            Some(units) => units.differences(unit, is_placed),
            None => (1.0, unit.map(str::to_owned)),
        };
        let unit = unit.as_deref();
        let length = |value: f64| match unit {
            Some(unit) => format!("{} {unit}", rounded(value * factor)),
            None => rounded(value),
        };
        let in_unit = unit.map_or(String::new(), |unit| format!(", {unit}"));
        let file = name_of(self.raster());
        let name = |index: usize| match &check.points[index].name {
            Some(name) => name.to_string(),
            None => format!("Point {}", index + 1),
        };

        let mut blocks = vec![Block::Text(format!(
            "{file}, band {}, checked against {} of {}. Made with Geotiffy {} on {}.",
            asked.band,
            count_text(summary.count, "point", "points"),
            asked.points,
            env!("CARGO_PKG_VERSION"),
            today()
        ))];
        if let Some(about) = self.raster().number_band(asked.band)?.about_heights() {
            blocks.push(Block::Text(about));
        }
        if let Some(text) = asked.units.and_then(Measures::explained) {
            blocks.push(Block::Text(text.into()));
        }
        if let Some(allowed) = asked.allowed {
            let (rmse, allowed_text) = (length(summary.rmse), length(allowed));
            blocks.push(Block::Text(match summary.rmse <= allowed {
                true => format!("The RMSE is {rmse}, within the {allowed_text} allowed."),
                false => format!("The RMSE is {rmse}, more than the {allowed_text} allowed."),
            }));
        }
        let mut apart = Vec::new();
        for (count, what) in [
            (check.outside, "beside the surface"),
            (check.on_no_data, "on pixels without data"),
            (check.without_height, "without a height"),
        ] {
            if count > 0 {
                apart.push(format!("{count} {what}"));
            }
        }
        if !apart.is_empty() {
            blocks.push(Block::Text(format!(
                "Of {} in all, these were not compared: {}.",
                count_text(check.points.len(), "point", "points"),
                apart.join(", ")
            )));
        }

        blocks.push(Block::Heading("Differences".into()));
        blocks.push(Block::Text(
            "A difference is the height of the surface less that of the point: above 0 where the surface lies higher.".into(),
        ));
        let largest = check.points[summary.largest].difference().unwrap_or(0.0);
        let rows = [
            ("Mean".to_owned(), summary.mean),
            ("Standard deviation".to_owned(), summary.spread),
            ("RMSE".to_owned(), summary.rmse),
            ("Mean absolute".to_owned(), summary.mean_absolute),
            (format!("Largest, at {}", name(summary.largest)), largest),
        ];
        blocks.push(Block::Table(ReportTable {
            titles: vec!["".into(), unit.unwrap_or("Value").to_owned()],
            rows: rows
                .map(|(title, value)| vec![title, format!("{:.3}", value * factor)])
                .into(),
        }));
        for hint in &check.hints {
            blocks.push(Block::Text(hint.times(factor).text(unit)));
        }

        blocks.push(Block::Heading("What was compared".into()));
        let info = self.raster().info();
        let of_surface = systems(info.crs.as_ref());
        let of_points = systems(asked.points_crs);
        let row = |what: &str, name: &str, [place, heights]: &[String; 2]| {
            vec![what.into(), name.into(), place.clone(), heights.clone()]
        };
        blocks.push(Block::Table(ReportTable {
            titles: ["", "File", "Coordinate system", "Heights"]
                .map(String::from)
                .into(),
            rows: vec![
                row("Surface", &file, &of_surface),
                row("Points", asked.points, &of_points),
            ],
        }));
        if let Some((from, to)) = check.converted {
            blocks.push(Block::Text(format!(
                "The heights of the points were converted before the check: from {from} to {to}."
            )));
        } else if let Some((own, other)) = info.crs.as_ref().zip(asked.points_crs)
            && let Some(mismatch) = HeightMismatch::between(own, other, info.middle())
        {
            blocks.push(Block::Text(mismatch.text("the surface", "the points")));
        }
        let has_heights = |crs: Option<&Crs>| crs.and_then(Crs::heights).is_some();
        if !(has_heights(info.crs.as_ref()) && has_heights(asked.points_crs)) {
            blocks.push(Block::Text(UNNAMED_HEIGHTS.into()));
        }

        let order = check.furthest_first();
        blocks.push(Block::Heading("Where the differences are".into()));
        blocks.push(Block::Figure(self.points_figure(asked, &order, &length)?));

        blocks.push(Block::Heading("Points".into()));
        let value = |value: Option<f64>| {
            value.map_or_else(|| "-".to_owned(), |it| format!("{:.3}", it * factor))
        };
        // To a centimetre or finer, also in degrees.
        let places = match info.crs.as_ref().is_some_and(Crs::is_geographic) {
            true => 8,
            false => 3,
        };
        let rows = order.iter().take(MOST_POINTS_LISTED).map(|&index| {
            let point = &check.points[index];
            vec![
                name(index),
                format!("{:.places$}", point.place.0),
                format!("{:.places$}", point.place.1),
                value(point.height),
                value(point.surface),
                value(point.difference()),
            ]
        });
        let titles = [
            "Name".to_owned(),
            "X".to_owned(),
            "Y".to_owned(),
            format!("Height{in_unit}"),
            format!("Surface{in_unit}"),
            format!("Difference{in_unit}"),
        ];
        blocks.push(Block::Text("The largest differences come first.".into()));
        blocks.push(Block::Table(ReportTable {
            titles: titles.into(),
            rows: rows.collect(),
        }));
        if order.len() > MOST_POINTS_LISTED {
            blocks.push(Block::Text(format!(
                "The first {MOST_POINTS_LISTED} points of {} are listed.",
                order.len()
            )));
        }
        Ok(Report {
            title: format!("Accuracy of {file}"),
            blocks,
        })
    }

    /// The surface in greys, with the points that were compared.
    fn points_figure(
        &self,
        asked: &AccuracyReport,
        order: &[usize],
        length: &dyn Fn(f64) -> String,
    ) -> Result<Figure> {
        let points = &asked.check.points;
        let compared: Vec<usize> = (order.iter().copied())
            .take_while(|&index| points[index].difference().is_some())
            .collect();
        let around = Area::around(compared.iter().map(|&index| points[index].place))
            .ok_or_else(|| Error::new("no point could be compared with the surface"))?;
        // Around a single point there is something to see too.
        let least = 40.0 * self.shorter_side();
        let margin = (around.width().max(around.height()) * 0.1).max(least);
        let area = Area {
            west: around.west - margin,
            south: around.south - margin,
            east: around.east + margin,
            north: around.north + margin,
        };
        let scale = PICTURE_SIDE / area.width().max(area.height());
        let side = |length: f64| (length * scale).round().max(1.0) as usize;
        let (width, height) = (side(area.width()), side(area.height()));

        let surface = compared.iter().filter_map(|&index| points[index].surface);
        let (low, high) = surface.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), it| {
            (low.min(it), high.max(it))
        });
        let more = ((high - low) * 0.2).max(0.5);
        let channel = Channel {
            band: asked.band,
            rule: Rule::Typed,
            within: Within::File,
            range: Range::new(low - more, high + more),
            is_estimate: false,
        };
        let style: Style = Colours::Ramp {
            channel,
            ramp: Ramp::Grey,
            is_reversed: false,
            light: Some(Light::USUAL),
        }
        .into();
        let layer = Drawn::Raster {
            raster: self,
            style: &style,
            opacity: 1.0,
            shade: None,
        };
        let picture = draw_map(&[layer], area, width, height)?.picture;
        let in_pixels = |(x, y): (f64, f64)| {
            (
                (x - area.west) / area.width() * width as f64,
                (area.north - y) / area.height() * height as f64,
            )
        };
        let strongest = asked.check.strongest();
        let every = compared.len().div_ceil(MOST_DRAWN).max(1);
        // The largest differences are drawn last, over the others.
        let dots = (compared.iter().step_by(every).rev()).map(|&index| Dot {
            place: in_pixels(points[index].place),
            colour: difference_colour(points[index].difference().unwrap_or(0.0), strongest),
        });
        let labels = (compared.iter().take(MOST_NAMED)).map(|&index| {
            let name = (points[index].name.as_deref()).map(str::to_owned);
            let name = name.unwrap_or_else(|| format!("Point {}", index + 1));
            (name, in_pixels(points[index].place))
        });
        Ok(Figure {
            outlines: Vec::new(),
            dots: dots.collect(),
            labels: labels.collect(),
            caption: format!(
                "Blue where the surface lies below a point, red where it lies above, the strongest from {} on. The points with the largest differences are named.",
                length(strongest)
            ),
            picture,
        })
    }
}
