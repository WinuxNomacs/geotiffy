//! A page to print with everything in its place: a map with its title, legend, scale bar and north arrow, and the scale, the
//! coordinate system and the date. What it makes is a layout like any other, which can be changed afterwards.

use crate::crs::Crs;
use crate::decorations::{North, Units};
use crate::layout::{
    Align, Frame, ItemContent, LegendItem, MapItem, MapPlace, NorthArrowItem, POINTS_PER_MM, Page,
    PageItem, Paper, PrintLayout, ScaleBarItem, TextItem,
};
use crate::placed::Area;
use crate::ruler::{PAPER_POINTS_PER_METRE, POINTS_PER_METRE, Ruler};
use crate::text::Writer;

const MAP: &str = "Map 1";
const INK: [u8; 4] = [33, 33, 33, 255];
const GREY: [u8; 4] = [90, 90, 90, 255];
/// Between the items, in millimetres.
const GAP: f64 = 4.0;
/// Texts, in points: the usual size, and the least to which a long one shrinks.
const TITLE: (f32, f32) = (20.0, 8.0);
const ABOUT: (f32, f32) = (11.0, 6.0);
const DETAILS: (f32, f32) = (9.0, 5.0);
/// The height of a line of text, in its sizes.
const LINE: f64 = 1.25;
const ARROW: f64 = 18.0;
const SCALE_BAR: f64 = 12.0;

/// What a page is to show and say.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadyPage {
    /// Of the layout.
    pub name: String,
    pub paper: Paper,
    pub landscape: bool,
    pub place: MapPlace,
    /// 500 for 1:500. `None`: the place fills the map.
    pub scale: Option<f64>,
    /// Empty for none.
    pub title: String,
    /// A line below the title, such as the client and the site. Empty for none.
    pub about: String,
    /// The name of the coordinate system of the map, if it has one.
    pub crs: Option<String>,
    /// A map seen in 3D has no scale.
    pub is_in_3d: bool,
    pub units: Units,
}

/// A part of the page, in millimetres.
#[derive(Debug, Clone, Copy)]
struct Part {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

struct Parts {
    title: Part,
    about: Part,
    map: Part,
    legend: Part,
    arrow: Part,
    scale_bar: Part,
    details: Part,
}

impl ReadyPage {
    fn page(&self) -> Page {
        Page {
            paper: self.paper,
            landscape: self.landscape,
            ..Page::default()
        }
    }

    fn details(&self) -> String {
        let mut lines = Vec::new();
        if self.crs.is_some() && !self.is_in_3d {
            let inches = self.scale.filter(|_| self.units == Units::Imperial);
            let feet = inches
                .map(|scale| scale / 12.0)
                .filter(|it| it.fract() == 0.0);
            lines.push(match feet {
                Some(1.0) => "Scale {scale} (1 inch = 1 foot)".to_owned(),
                Some(feet) => format!("Scale {{scale}} (1 inch = {feet} feet)"),
                None => "Scale {scale}".to_owned(),
            });
        }
        if self.crs.is_some() {
            lines.push("{crs}".to_owned());
        }
        lines.push("{date}".to_owned());
        lines.join("\n")
    }

    /// Beside the map on a page across, and below it on an upright one, is room for all but the title.
    fn parts(&self) -> Parts {
        let page = self.page();
        let (width, height) = page.size();
        let margin = page.margin;
        let (left, right, bottom) = (margin, width - margin, height - margin);
        let line = |size: f32| f64::from(size) * LINE / POINTS_PER_MM;
        let mut top = margin;
        let mut text = |is_there: bool, size: f32| {
            let part = Part {
                x: left,
                y: top,
                width: right - left,
                height: line(size),
            };
            if is_there {
                top += part.height + 1.0;
            }
            part
        };
        let title = text(!self.title.trim().is_empty(), TITLE.0);
        let about = text(!self.about.trim().is_empty(), ABOUT.0);
        if top > margin {
            top += 1.0;
        }
        let lines = self.details().lines().count();
        let details = line(DETAILS.0) * lines as f64 + 1.0;
        let (map, legend, x, column) = if self.landscape {
            let column = (width * 0.2).max(50.0);
            let x = right - column;
            let map = Part {
                x: left,
                y: top,
                width: x - GAP - left,
                height: bottom - top,
            };
            let below = details + SCALE_BAR + ARROW + 3.0 * GAP;
            let legend = Part {
                x,
                y: top,
                width: column,
                height: bottom - below - top,
            };
            (map, legend, x, column)
        } else {
            let band = (height * 0.18).max(details + SCALE_BAR + ARROW + 2.0 * GAP);
            let column = ((right - left) * 0.36).max(50.0);
            let x = right - column;
            let map = Part {
                x: left,
                y: top,
                width: right - left,
                height: bottom - band - GAP - top,
            };
            let legend = Part {
                x: left,
                y: bottom - band,
                width: x - GAP - left,
                height: band,
            };
            (map, legend, x, column)
        };
        let details = Part {
            x,
            y: bottom - details,
            width: column,
            height: details,
        };
        let scale_bar = Part {
            x,
            y: details.y - GAP - SCALE_BAR,
            width: column,
            height: SCALE_BAR,
        };
        let arrow = Part {
            x,
            y: scale_bar.y - GAP - ARROW,
            width: ARROW,
            height: ARROW,
        };
        Parts {
            title,
            about,
            map,
            legend,
            arrow,
            scale_bar,
            details,
        }
    }

    /// Width and height of the map on the page, in millimetres.
    pub fn map_size(&self) -> (f64, f64) {
        let map = self.parts().map;
        (map.width, map.height)
    }

    /// The scale at which an area of the map just fits: 487.3 for 1:487.3. `None` when the map has no place on the earth.
    pub fn fitting_scale(&self, area: Area, crs: Option<&Crs>) -> Option<f64> {
        let (width, height) = self.map_size();
        let (width, height) = (width * POINTS_PER_MM, height * POINTS_PER_MM);
        let units_per_point = (area.width() / width).max(area.height() / height);
        let middle = (
            (area.west + area.east) / 2.0,
            (area.south + area.north) / 2.0,
        );
        let ruler = Ruler::new(Some(crs?)).ok()?;
        let in_window = ruler.scale(middle, units_per_point)?;
        let scale = in_window * PAPER_POINTS_PER_METRE / POINTS_PER_METRE;
        (scale.is_finite() && scale > 0.0).then_some(scale)
    }

    pub fn layout<L>(&self) -> PrintLayout<L> {
        let parts = self.parts();
        let item = |part: Part, content| PageItem {
            x: part.x,
            y: part.y,
            width: part.width,
            height: part.height,
            frame: None,
            background: None,
            content,
        };
        let written = |part: Part, text: &str, sizes, colour| {
            let size = fitting_size(text, self.crs.as_deref(), sizes, part.width);
            let text = ItemContent::Text(TextItem {
                text: text.to_owned(),
                size,
                align: Align::Left,
                colour,
                map: None,
            });
            item(part, text)
        };
        let map = ItemContent::Map(MapItem {
            name: MAP.into(),
            place: self.place.clone(),
            theme: None,
            scale: self.scale.filter(|_| !self.is_in_3d),
            follows: None,
            marks: None,
            grid: None,
        });
        let mut items = vec![PageItem {
            frame: Some(Frame::default()),
            ..item(parts.map, map)
        }];
        for (part, text, sizes, colour) in [
            (parts.title, &self.title, TITLE, INK),
            (parts.about, &self.about, ABOUT, GREY),
        ] {
            if !text.trim().is_empty() {
                items.push(written(part, text.trim(), sizes, colour));
            }
        }
        let legend = ItemContent::Legend(LegendItem {
            map: MAP.into(),
            title: "Legend".into(),
            columns: if self.landscape { 1 } else { 2 },
            left_out: Vec::new(),
        });
        items.push(item(parts.legend, legend));
        let arrow = ItemContent::NorthArrow(NorthArrowItem {
            map: MAP.into(),
            north: North::True,
        });
        items.push(item(parts.arrow, arrow));
        if !self.is_in_3d {
            let bar = ItemContent::ScaleBar(ScaleBarItem {
                map: MAP.into(),
                units: self.units,
            });
            items.push(item(parts.scale_bar, bar));
        }
        items.push(written(parts.details, &self.details(), DETAILS, INK));
        PrintLayout {
            name: self.name.clone(),
            page: self.page(),
            atlas: None,
            items,
        }
    }
}

/// The size at which every line of a text fits a width in millimetres, from the largest down to the least.
fn fitting_size(text: &str, crs: Option<&str>, (largest, least): (f32, f32), width: f64) -> f32 {
    let text = text
        .replace("{crs}", crs.unwrap_or_default())
        .replace("{scale}", "1:1,000,000")
        .replace("{date}", "2000-00-00");
    let writer = Writer::new(largest);
    let widest = (text.lines())
        .map(|line| f64::from(writer.write(line).width))
        .fold(0.0, f64::max);
    let room = width * POINTS_PER_MM;
    if widest <= room {
        return largest;
    }
    // Down to tenths, so that the layout holds a number people can read.
    let fitting = (f64::from(largest) * room / widest * 10.0).floor() / 10.0;
    (fitting as f32).max(least)
}

/// The first round scale at which all that fits at `fitting` still fits: 1:500, 1:1000, 1:2000, 1:2500 and so on, or in feet
/// 1 inch to 10, 20, 30, 40, 50 or 60 feet and so on.
pub fn round_scale(fitting: f64, units: Units) -> f64 {
    let (steps, unit): (&[f64], f64) = match units {
        Units::Imperial => (&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0], 12.0),
        _ => (&[1.0, 2.0, 2.5, 5.0, 10.0], 1.0),
    };
    let wanted = (fitting / unit).max(1.0);
    let power = 10_f64.powf(wanted.log10().floor());
    // A scale that is round already stays, whatever the last digit of a division was.
    let is_enough = |step: &&f64| **step * power >= wanted * (1.0 - 1e-9);
    let step = steps.iter().find(is_enough).unwrap_or(&10.0);
    // 1:2.5 is no scale that people use.
    (step * power).ceil() * unit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(paper: Paper, landscape: bool) -> ReadyPage {
        ReadyPage {
            name: "Page".into(),
            paper,
            landscape,
            place: MapPlace::View(1),
            scale: Some(500.0),
            title: "Quarry".into(),
            about: "June".into(),
            crs: Some("WGS 84 / UTM zone 31N".into()),
            is_in_3d: false,
            units: Units::Metric,
        }
    }

    #[test]
    fn on_every_paper_the_items_lie_within_the_margins_and_apart_and_the_map_is_the_largest() {
        for paper in Paper::NAMED {
            for landscape in [true, false] {
                for (title, about) in [("Quarry", "June"), ("Quarry", ""), ("", " ")] {
                    let ready = ReadyPage {
                        title: title.into(),
                        about: about.into(),
                        ..page(paper, landscape)
                    };
                    let layout: PrintLayout<usize> = ready.layout();
                    let told = format!("{} {landscape} {title:?}", paper.name());
                    assert_eq!(layout.mistake(1), None, "{told}");
                    let texts = [title, about].map(|it| usize::from(!it.trim().is_empty()));
                    assert_eq!(layout.items.len(), 5 + texts[0] + texts[1], "{told}");
                    let (width, height) = layout.page.size();
                    let margin = layout.page.margin - 1e-9;
                    for (index, one) in layout.items.iter().enumerate() {
                        let told = format!("{told}: {}", one.content.kind());
                        assert!(one.width > 10.0 && one.height > 3.0, "{told}");
                        assert!(one.x >= margin && one.y >= margin, "{told}");
                        assert!(one.x + one.width <= width - margin, "{told}");
                        assert!(one.y + one.height <= height - margin, "{told}");
                        for other in &layout.items[index + 1..] {
                            let is_apart = one.x + one.width <= other.x + 1e-9
                                || other.x + other.width <= one.x + 1e-9
                                || one.y + one.height <= other.y + 1e-9
                                || other.y + other.height <= one.y + 1e-9;
                            assert!(is_apart, "{told} over {}", other.content.kind());
                        }
                    }
                    let map = &layout.items[0];
                    assert!(map.width * map.height > width * height * 0.35, "{told}");
                }
            }
        }
    }

    #[test]
    fn a_page_seen_in_3d_or_without_a_coordinate_system_says_no_scale() {
        let in_3d = ReadyPage {
            is_in_3d: true,
            ..page(Paper::A4, true)
        };
        let layout: PrintLayout<usize> = in_3d.layout();
        let kinds: Vec<&str> = layout.items.iter().map(|it| it.content.kind()).collect();
        assert!(!kinds.contains(&"scale bar"), "{kinds:?}");
        let ItemContent::Map(map) = &layout.items[0].content else {
            panic!("the map is first");
        };
        assert_eq!(map.scale, None);
        assert_eq!(in_3d.details(), "{crs}\n{date}");
        let nowhere = ReadyPage {
            crs: None,
            ..page(Paper::A4, true)
        };
        assert_eq!(nowhere.details(), "{date}");
    }

    #[test]
    fn a_long_title_shrinks_until_it_fits_and_a_short_one_does_not() {
        let size = |title: &str| {
            let ready = ReadyPage {
                title: title.into(),
                ..page(Paper::A4, false)
            };
            let layout: PrintLayout<usize> = ready.layout();
            let ItemContent::Text(text) = &layout.items[1].content else {
                panic!("the title is second");
            };
            (text.size, layout.items[1].width)
        };
        assert_eq!(size("Quarry").0, 20.0);
        let long = "The quarry north of the river and its stockpiles before the works began";
        let (size, width) = size(long);
        assert!(size < 20.0 && size > 8.0, "{size}");
        let written = Writer::new(size).write(long).width;
        assert!(f64::from(written) <= width * POINTS_PER_MM, "{written}");
    }

    #[test]
    fn the_scale_that_fits_is_that_of_the_ground_on_the_paper() {
        let crs = Crs::from_epsg(32631).unwrap();
        let ready = page(Paper::A4, true);
        let (width, _) = ready.map_size();
        // On the central meridian of UTM, 0.9996 of the ground.
        let area = Area {
            west: 500_000.0 - width / 2.0,
            east: 500_000.0 + width / 2.0,
            south: 4_983_000.0,
            north: 4_983_010.0,
        };
        let scale = ready.fitting_scale(area, Some(&crs)).unwrap();
        assert!((scale - 1000.0 / 0.9996).abs() < 0.01, "{scale}");
        assert_eq!(ready.fitting_scale(area, None), None);
    }

    #[test]
    fn a_round_scale_is_the_next_that_people_use() {
        for (fitting, round) in [
            (487.3, 500.0),
            (500.0, 500.0),
            (500.1, 1000.0),
            (1001.0, 2000.0),
            (2001.0, 2500.0),
            (2600.0, 5000.0),
            (0.2, 1.0),
            (2.2, 3.0),
        ] {
            assert_eq!(round_scale(fitting, Units::Metric), round, "{fitting}");
        }
        // 1 inch to 40, 50 and 100 feet.
        for (fitting, round) in [(470.0, 480.0), (487.3, 600.0), (1000.0, 1200.0)] {
            assert_eq!(round_scale(fitting, Units::Imperial), round, "{fitting}");
        }
        let ready = ReadyPage {
            scale: Some(600.0),
            units: Units::Imperial,
            ..page(Paper::Letter, true)
        };
        assert!(
            ready
                .details()
                .starts_with("Scale {scale} (1 inch = 50 feet)\n")
        );
    }
}
