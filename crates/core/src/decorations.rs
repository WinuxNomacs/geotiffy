//! What lies over a map to read it by: a scale bar, a north arrow, a grid with its coordinates, a title and a note.
//!
//! The core places them, as a [`Sketch`] of lines, fills and texts in points of the view, and every output draws that: a
//! picture through the ink, the window with its own painter.

use serde::{Deserialize, Serialize};

use crate::crs::{Conversion, Crs};
use crate::error::{Error, printable};
use crate::ink::Ink;
use crate::placed::Area;
use crate::ruler::Ruler;
use crate::text::Writer;

/// Each is drawn when it is there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decorations {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_bar: Option<ScaleBar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub north_arrow: Option<NorthArrow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Caption>,
    /// A line of small text: who made the map, when, from what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Caption>,
}

/// Where on the view a decoration stands. Those in one place are stacked, from the edge inwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    TopLeft,
    Top,
    TopRight,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Place {
    pub const ALL: [Place; 6] = [
        Place::TopLeft,
        Place::Top,
        Place::TopRight,
        Place::BottomLeft,
        Place::Bottom,
        Place::BottomRight,
    ];

    /// As people read it, such as "top left".
    pub fn name(self) -> &'static str {
        match self {
            Place::TopLeft => "top left",
            Place::Top => "top",
            Place::TopRight => "top right",
            Place::BottomLeft => "bottom left",
            Place::Bottom => "bottom",
            Place::BottomRight => "bottom right",
        }
    }

    /// The place of a name as [`Place::name`] gives it, or with a hyphen in the place of the space.
    pub fn of_name(name: &str) -> Option<Place> {
        let name = name.replace('-', " ");
        Place::ALL.into_iter().find(|place| place.name() == name)
    }

    fn is_top(self) -> bool {
        matches!(self, Place::TopLeft | Place::Top | Place::TopRight)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScaleBar {
    pub units: Units,
    pub place: Place,
}

impl Default for ScaleBar {
    fn default() -> Self {
        ScaleBar {
            units: Units::Metric,
            place: Place::BottomLeft,
        }
    }
}

/// What a scale bar measures in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Units {
    /// Metres, and kilometres from 1000 metres.
    Metric,
    /// Feet, and miles from a mile.
    Imperial,
    /// Nautical miles.
    Nautical,
}

impl Units {
    pub const ALL: [Units; 3] = [Units::Metric, Units::Imperial, Units::Nautical];

    pub fn name(self) -> &'static str {
        match self {
            Units::Metric => "metric",
            Units::Imperial => "imperial",
            Units::Nautical => "nautical",
        }
    }

    pub fn of_name(name: &str) -> Option<Units> {
        Units::ALL.into_iter().find(|units| units.name() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NorthArrow {
    pub north: North,
    pub place: Place,
}

impl Default for NorthArrow {
    fn default() -> Self {
        NorthArrow {
            north: North::True,
            place: Place::TopRight,
        }
    }
}

/// Which north an arrow points to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum North {
    /// Towards the pole, at the middle of the view.
    True,
    /// Up, along the lines of the map's own grid.
    Grid,
}

impl North {
    pub fn name(self) -> &'static str {
        match self {
            North::True => "true",
            North::Grid => "grid",
        }
    }

    pub fn of_name(name: &str) -> Option<North> {
        [North::True, North::Grid]
            .into_iter()
            .find(|north| north.name() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    /// The coordinate system of its lines, by its EPSG code: 4326 for degrees. `None`: that of the map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epsg: Option<u32>,
    /// How far apart its lines are, in the units of its system. `None`: as far as suits the view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    /// Small crosses where the lines meet, in the place of the lines.
    #[serde(default)]
    pub crosses: bool,
    /// How degrees are written.
    #[serde(default = "Degrees::default")]
    pub degrees: Degrees,
    /// The coordinates of the lines along the left and bottom edges.
    #[serde(default = "yes")]
    pub coordinates: bool,
}

fn yes() -> bool {
    true
}

impl Default for Grid {
    fn default() -> Self {
        Grid {
            epsg: None,
            spacing: None,
            crosses: false,
            degrees: Degrees::Decimal,
            coordinates: true,
        }
    }
}

/// The code of longitude and latitude on WGS 84.
pub const DEGREES: u32 = 4326;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Degrees {
    /// As 45.25°N.
    #[default]
    Decimal,
    /// As 45°15'N.
    Minutes,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Caption {
    pub text: String,
    pub place: Place,
}

/// The most characters of a title or a note.
pub const LONGEST_CAPTION: usize = 500;

/// Lines and shapes to draw, in points of the view from its top left.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sketch {
    pub marks: Vec<Mark>,
    /// What could not be drawn as asked, and why.
    pub notes: Vec<String>,
    /// How far apart the lines of the grid are across and up, in the units of its system, where there is one.
    pub spacing: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// Through points, with round ends and corners.
    Line {
        points: Vec<(f32, f32)>,
        width: f32,
        colour: [u8; 4],
    },
    /// A shape that bends only one way.
    Fill {
        corners: Vec<(f32, f32)>,
        colour: [u8; 4],
    },
    /// Text on one line of the built-in font, standing on a line that begins at `from`. `size` is that of the font (its
    /// em), and `rise` how far its letters rise above the line at most.
    Text {
        text: String,
        from: (f32, f32),
        size: f32,
        rise: f32,
        colour: [u8; 4],
    },
}

const INK: [u8; 4] = [33, 33, 33, 255];
const PAPER: [u8; 4] = [255, 255, 255, 255];
const BOX: [u8; 4] = [255, 255, 255, 210];
const GRID_LINE: [u8; 4] = [33, 33, 33, 150];

/// From the edges of the view, and between decorations in one place.
const MARGIN: f32 = 10.0;
/// Inside a box, around what it holds.
const PADDING: f32 = 4.0;
const TITLE_SIZE: f32 = 20.0;
const TEXT_SIZE: f32 = 12.0;
const SMALL_SIZE: f32 = 10.0;

/// Lines of a grid are never closer than this, in points.
const CLOSEST_LINES: f64 = 6.0;
/// And they are near this far apart, unless a spacing is given.
const LINES_APART: f64 = 100.0;
/// How far a line of the grid may lie from the straight pieces it is drawn as, in points.
const FLATNESS: f64 = 0.5;

impl Decorations {
    pub fn is_empty(&self) -> bool {
        *self == Decorations::default()
    }

    /// As a project file holds them.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("decorations are plain data")
    }

    /// Reads them as a project file holds them.
    pub fn from_json(text: &str) -> crate::error::Result<Decorations> {
        let cannot = |why: String| Error::new(format!("cannot use the decorations: {why}"));
        let read: Decorations =
            serde_json::from_str(text).map_err(|error| cannot(printable(&error.to_string())))?;
        read.checked().map_err(cannot)
    }

    /// Without the control characters that a file changed by hand might hold in their texts, or what is wrong with them.
    pub(crate) fn checked(mut self) -> Result<Decorations, String> {
        for caption in [&mut self.title, &mut self.note].into_iter().flatten() {
            caption.text = printable(&caption.text);
        }
        match self.mistake() {
            Some(mistake) => Err(mistake),
            None => Ok(self),
        }
    }

    /// What is wrong with them, if anything.
    pub fn mistake(&self) -> Option<String> {
        if let Some(grid) = &self.grid
            && let Some(spacing) = grid.spacing
            && !(spacing.is_finite() && spacing > 0.0)
        {
            return Some("the spacing of the grid must be a number above 0".to_owned());
        }
        for (caption, what) in [(&self.title, "title"), (&self.note, "note")] {
            if (caption.as_ref()).is_some_and(|it| it.text.chars().count() > LONGEST_CAPTION) {
                return Some(format!(
                    "the {what} is longer than {LONGEST_CAPTION} characters"
                ));
            }
        }
        None
    }

    /// Where everything goes over a view of `area` on a map in `crs`, `size` points wide and high.
    pub fn sketch(&self, area: Area, crs: Option<&Crs>, size: (f32, f32)) -> Sketch {
        Decorator::new(crs).sketch(self, area, size)
    }
}

/// What sketches need of a map's coordinate system, made once for many of them: making it takes longer than placing
/// everything.
pub struct Decorator {
    crs: Option<Crs>,
    ruler: Ruler,
    /// The system of a grid by its code, once one was asked for.
    grid: Option<(Option<u32>, Result<GridSystem, String>)>,
}

impl Decorator {
    pub fn new(crs: Option<&Crs>) -> Decorator {
        Decorator {
            crs: crs.cloned(),
            ruler: Ruler::new(crs).unwrap_or_else(|_| Ruler::new(None).expect("a flat ruler")),
            grid: None,
        }
    }

    /// Whether it is for a map in this system.
    pub fn is_for(&self, crs: Option<&Crs>) -> bool {
        self.crs.as_ref() == crs
    }

    /// Where everything goes over a view of `area`, `size` points wide and high.
    pub fn sketch(&mut self, decorations: &Decorations, area: Area, size: (f32, f32)) -> Sketch {
        self.sketch_in(decorations, area, size, [0.0, 0.0, size.0, size.1])
    }

    /// The same, with the scale bar, north arrow, title and note inside `room`: the left, top, right and bottom of the part of
    /// the view that nothing else covers, in points. The grid covers the whole view.
    pub fn sketch_in(
        &mut self,
        decorations: &Decorations,
        area: Area,
        size: (f32, f32),
        room: [f32; 4],
    ) -> Sketch {
        let mut sketch = Sketch::default();
        let is_real = size.0 >= 1.0
            && size.1 >= 1.0
            && size.0.is_finite()
            && size.1.is_finite()
            && area.width() > 0.0
            && area.height() > 0.0;
        if decorations.is_empty() || !is_real {
            return sketch;
        }
        let view = View { area, size };
        let ruler = &self.ruler;
        // From the edge inwards, in this order.
        let mut items: Vec<(Place, Item)> = Vec::new();
        if let Some(title) = decorations
            .title
            .as_ref()
            .filter(|it| !it.text.trim().is_empty())
        {
            items.push((title.place, Item::caption(&title.text, TITLE_SIZE)));
        }
        if let Some(arrow) = &decorations.north_arrow {
            let (turn, note) = arrow.turn(&view, ruler);
            sketch.notes.extend(note);
            items.push((arrow.place, Item::north_arrow(turn)));
        }
        if let Some(bar) = &decorations.scale_bar {
            match bar.item(&view, ruler, None) {
                Ok((item, note)) => {
                    sketch.notes.extend(note);
                    items.push((bar.place, item));
                }
                Err(note) => sketch.notes.push(note),
            }
        }
        if let Some(note) = decorations
            .note
            .as_ref()
            .filter(|it| !it.text.trim().is_empty())
        {
            items.push((note.place, Item::caption(&note.text, SMALL_SIZE)));
        }
        // A room that is too small, or none, is the whole view.
        let room = match room[2] - room[0] >= 1.0 && room[3] - room[1] >= 1.0 {
            true => room.map(|it| if it.is_finite() { it } else { 0.0 }),
            false => [0.0, 0.0, size.0, size.1],
        };
        let [left, top, right, bottom] = room;
        let mut reached = [MARGIN; 6];
        let mut placed = Vec::new();
        // What covers the view around the room, where the labels of the grid could not be read.
        let mut taken = vec![
            [0.0, 0.0, size.0, top],
            [0.0, bottom, size.0, size.1],
            [0.0, 0.0, left, size.1],
            [right, 0.0, size.0, size.1],
        ];
        taken.retain(|[left, top, right, bottom]| right > left && bottom > top);
        for (place, item) in items {
            let index = Place::ALL.iter().position(|it| *it == place).unwrap_or(0);
            let x = match place {
                Place::TopLeft | Place::BottomLeft => left + MARGIN,
                Place::Top | Place::Bottom => (left + right - item.size.0) / 2.0,
                Place::TopRight | Place::BottomRight => right - MARGIN - item.size.0,
            };
            let y = match place.is_top() {
                true => top + reached[index],
                false => bottom - reached[index] - item.size.1,
            };
            reached[index] += item.size.1 + MARGIN;
            taken.push([x, y, x + item.size.0, y + item.size.1]);
            placed.extend(item.marks.into_iter().map(|mark| mark.moved((x, y))));
        }
        if let Some(grid) = &decorations.grid {
            let is_known = (self.grid.as_ref()).is_some_and(|(epsg, _)| *epsg == grid.epsg);
            if !is_known {
                self.grid = Some((grid.epsg, grid.system(self.crs.as_ref())));
            }
            match &self.grid.as_ref().expect("made above").1 {
                Ok(system) => grid.sketch(&view, system, &taken, &mut sketch),
                Err(note) => sketch.notes.push(note.clone()),
            }
        }
        // Over the grid.
        sketch.marks.extend(placed);
        sketch
    }
}

/// The part of a map in view, and its size in points.
struct View {
    area: Area,
    size: (f32, f32),
}

impl View {
    /// Map units in a point.
    fn units_per_point(&self) -> f64 {
        self.area.width() / f64::from(self.size.0)
    }

    fn middle(&self) -> (f64, f64) {
        let area = &self.area;
        (
            (area.west + area.east) / 2.0,
            (area.south + area.north) / 2.0,
        )
    }

    /// Where a place of the map is, in points from the top left.
    fn point(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let area = &self.area;
        (
            (x - area.west) / area.width() * f64::from(self.size.0),
            (area.north - y) / area.height() * f64::from(self.size.1),
        )
    }
}

/// Something stacked in a place: its marks from its own top left, and its width and height.
struct Item {
    marks: Vec<Mark>,
    size: (f32, f32),
}

/// A decoration drawn on its own, as on a printed page.
pub(crate) struct Alone {
    /// From its top left, in points.
    pub(crate) marks: Vec<Mark>,
    /// Its width and height in points.
    pub(crate) size: (f32, f32),
    /// What it could not show as it should.
    pub(crate) note: Option<String>,
}

/// A scale bar for a map of `area` in `crs`, `size` points wide and high, at most `longest` points long, with a note when it is
/// in map units; or why there is none.
pub(crate) fn scale_bar_within(
    bar: &ScaleBar,
    area: Area,
    crs: Option<&Crs>,
    size: (f32, f32),
    longest: f32,
) -> Result<Alone, String> {
    let ruler = Ruler::new(crs).unwrap_or_else(|_| Ruler::new(None).expect("a flat ruler"));
    let (item, note) = bar.item(&View { area, size }, &ruler, Some(longest))?;
    Ok(Alone {
        marks: item.marks,
        size: item.size,
        note,
    })
}

/// A north arrow for a map of `area` in `crs`, `size` points wide and high, turned clockwise by `more` radians besides, with a
/// note when it cannot point to true north. Without an area, as for a map seen in 3D, it is turned by `more` alone.
pub(crate) fn north_arrow_within(
    arrow: &NorthArrow,
    area: Option<Area>,
    crs: Option<&Crs>,
    size: (f32, f32),
    more: f64,
) -> Alone {
    let (turn, note) = match area {
        Some(area) => {
            let ruler = Ruler::new(crs).unwrap_or_else(|_| Ruler::new(None).expect("a flat ruler"));
            arrow.turn(&View { area, size }, &ruler)
        }
        None => (0.0, None),
    };
    let item = Item::north_arrow(turn + more);
    Alone {
        marks: item.marks,
        size: item.size,
        note,
    }
}

impl Mark {
    /// Made `factor` times larger, from the top left.
    pub(crate) fn scaled(self, factor: f32) -> Mark {
        let at = |(x, y): (f32, f32)| (x * factor, y * factor);
        match self {
            Mark::Line {
                points,
                width,
                colour,
            } => Mark::Line {
                points: points.into_iter().map(at).collect(),
                width: width * factor,
                colour,
            },
            Mark::Fill { corners, colour } => Mark::Fill {
                corners: corners.into_iter().map(at).collect(),
                colour,
            },
            Mark::Text {
                text,
                from,
                size,
                rise,
                colour,
            } => Mark::Text {
                text,
                from: at(from),
                size: size * factor,
                rise: rise * factor,
                colour,
            },
        }
    }

    pub(crate) fn moved(self, (x, y): (f32, f32)) -> Mark {
        let at = |(a, b): (f32, f32)| (a + x, b + y);
        match self {
            Mark::Line {
                points,
                width,
                colour,
            } => Mark::Line {
                points: points.into_iter().map(at).collect(),
                width,
                colour,
            },
            Mark::Fill { corners, colour } => Mark::Fill {
                corners: corners.into_iter().map(at).collect(),
                colour,
            },
            Mark::Text {
                text,
                from,
                size,
                rise,
                colour,
            } => Mark::Text {
                text,
                from: at(from),
                size,
                rise,
                colour,
            },
        }
    }
}

fn rectangle(left: f32, top: f32, right: f32, bottom: f32) -> Vec<(f32, f32)> {
    vec![(left, top), (right, top), (right, bottom), (left, bottom)]
}

/// Text of a size, and its width.
fn text(text: &str, size: f32, from: (f32, f32)) -> (Mark, f32) {
    let writer = Writer::new(size);
    let width = writer.write(text).width;
    let mark = Mark::Text {
        text: text.to_owned(),
        from,
        size,
        rise: writer.rise,
        colour: INK,
    };
    (mark, width)
}

/// How high a line of text of a size is, and how much of it lies above the line it stands on.
fn line_of(size: f32) -> (f32, f32) {
    let writer = Writer::new(size);
    (writer.rise + writer.fall, writer.rise)
}

impl Item {
    fn caption(words: &str, size: f32) -> Item {
        let words: String = words.chars().filter(|it| !it.is_control()).collect();
        let (height, rise) = line_of(size);
        let (mark, width) = text(&words, size, (PADDING, PADDING + rise));
        let size = (width + 2.0 * PADDING, height + 2.0 * PADDING);
        Item {
            marks: vec![
                Mark::Fill {
                    corners: rectangle(0.0, 0.0, size.0, size.1),
                    colour: BOX,
                },
                mark,
            ],
            size,
        }
    }

    /// An arrow turned clockwise by `turn` radians from up.
    fn north_arrow(turn: f64) -> Item {
        let (n_height, n_rise) = line_of(TEXT_SIZE);
        let writer = Writer::new(TEXT_SIZE);
        let n_width = writer.write("N").width;
        // The letter stays upright beyond the tip, however the arrow turns, so the disc reaches past its far corners.
        let from_middle = 15.0 + 2.0 + n_height / 2.0;
        let radius = from_middle + (n_width / 2.0).hypot(n_height / 2.0) + 1.0;
        let middle = radius;
        let side = 2.0 * radius;
        let (sin, cos) = (turn as f32).sin_cos();
        let at = |(x, y): (f32, f32)| (middle + x * cos - y * sin, middle + x * sin + y * cos);
        let (tip, left, notch, right) = ((0.0, -15.0), (-8.0, 13.0), (0.0, 7.0), (8.0, 13.0));
        let circle = (0..32)
            .map(|step| {
                let angle = step as f32 / 32.0 * std::f32::consts::TAU;
                (middle + radius * angle.cos(), middle + radius * angle.sin())
            })
            .collect();
        let beyond = at((0.0, -from_middle));
        let (n, _) = text(
            "N",
            TEXT_SIZE,
            (beyond.0 - n_width / 2.0, beyond.1 - n_height / 2.0 + n_rise),
        );
        let outline = [tip, notch, right, tip].into_iter().map(at).collect();
        Item {
            marks: vec![
                Mark::Fill {
                    corners: circle,
                    colour: BOX,
                },
                Mark::Fill {
                    corners: [tip, left, notch].into_iter().map(at).collect(),
                    colour: INK,
                },
                Mark::Fill {
                    corners: [tip, notch, right].into_iter().map(at).collect(),
                    colour: PAPER,
                },
                Mark::Line {
                    points: outline,
                    width: 1.0,
                    colour: INK,
                },
                n,
            ],
            size: (side, side),
        }
    }
}

impl NorthArrow {
    /// How far the arrow is turned clockwise from up, in radians, and a note when it cannot point to true north.
    fn turn(&self, view: &View, ruler: &Ruler) -> (f64, Option<String>) {
        if self.north == North::Grid {
            return (0.0, None);
        }
        let middle = view.middle();
        let up = (middle.0, middle.1 + view.area.height() / 100.0);
        match ruler.bearing(middle, up) {
            Some(bearing) if bearing.from_true_north => (-bearing.degrees.to_radians(), None),
            Some(_) => (
                0.0,
                Some("the north arrow points up: the map has no coordinate system".to_owned()),
            ),
            None => (
                0.0,
                Some(
                    "the north arrow points up: the middle of the view is nowhere on the earth"
                        .to_owned(),
                ),
            ),
        }
    }
}

impl ScaleBar {
    /// The bar, at most `longest` points long or else a fifth of the view, with a note when it is in map units; or why there
    /// is none.
    fn item(
        &self,
        view: &View,
        ruler: &Ruler,
        longest: Option<f32>,
    ) -> Result<(Item, Option<String>), String> {
        const ACROSS: f64 = 100.0;
        let middle = view.middle();
        let half = ACROSS / 2.0 * view.units_per_point();
        let ends = [(middle.0 - half, middle.1), (middle.0 + half, middle.1)];
        let measured = ruler.length(&ends).filter(|it| it.value > 0.0);
        let Some(measured) = measured else {
            return Err(
                "there is no scale bar: the middle of the view is nowhere on the earth".to_owned(),
            );
        };
        let per_point = measured.value / ACROSS;
        // At most a fifth of the view, and never too short to read.
        let longest = f64::from(longest.unwrap_or((view.size.0 / 5.0).max(40.0))) * per_point;
        let (length, unit, words) = match measured.in_metres {
            false => (nice_below(longest), 1.0, "units"),
            true => match self.units {
                Units::Metric if longest >= 1000.0 => (nice_below(longest / 1000.0), 1000.0, "km"),
                Units::Metric => (nice_below(longest), 1.0, "m"),
                Units::Imperial if longest >= MILE => (nice_below(longest / MILE), MILE, "mi"),
                Units::Imperial => (nice_below(longest / FOOT), FOOT, "ft"),
                Units::Nautical => (nice_below(longest / NAUTICAL_MILE), NAUTICAL_MILE, "nmi"),
            },
        };
        let points = (length * unit / per_point) as f32;
        let note = (!measured.in_metres)
            .then(|| "the scale bar is in map units: the map has no coordinate system".to_owned());
        Ok((bar(points, &format!("{} {words}", number(length))), note))
    }
}

const FOOT: f64 = 0.3048;
const MILE: f64 = 5280.0 * FOOT;
const NAUTICAL_MILE: f64 = 1852.0;

/// The bar itself, `long` points long, in four parts.
fn bar(long: f32, last: &str) -> Item {
    const HIGH: f32 = 6.0;
    let (height, rise) = line_of(SMALL_SIZE);
    let writer = Writer::new(SMALL_SIZE);
    let (zero, last_width) = (writer.write("0").width, writer.write(last).width);
    // The words at the ends are centred on them, and the box holds them.
    let left = PADDING + zero / 2.0;
    let right_room = (last_width / 2.0).max(0.0);
    let width = left + long + right_room + PADDING;
    let top = PADDING;
    let mut marks = vec![Mark::Fill {
        corners: rectangle(0.0, 0.0, width, top + HIGH + 2.0 + height + PADDING),
        colour: BOX,
    }];
    for part in 0..4 {
        let (from, to) = (
            left + long * part as f32 / 4.0,
            left + long * (part + 1) as f32 / 4.0,
        );
        marks.push(Mark::Fill {
            corners: rectangle(from, top, to, top + HIGH),
            colour: if part % 2 == 0 { INK } else { PAPER },
        });
    }
    marks.push(Mark::Line {
        points: rectangle(left, top, left + long, top + HIGH)
            .into_iter()
            .chain([(left, top)])
            .collect(),
        width: 1.0,
        colour: INK,
    });
    let below = top + HIGH + 2.0 + rise;
    marks.push(text("0", SMALL_SIZE, (left - zero / 2.0, below)).0);
    marks.push(text(last, SMALL_SIZE, (left + long - last_width / 2.0, below)).0);
    Item {
        marks,
        size: (width, top + HIGH + 2.0 + height + PADDING),
    }
}

/// The largest of 1, 2 or 5 times a power of ten that is at most `most`.
fn nice_below(most: f64) -> f64 {
    let power = 10_f64.powf(most.log10().floor());
    [5.0, 2.0, 1.0]
        .into_iter()
        .map(|step| step * power)
        .find(|it| *it <= most * (1.0 + 1e-9))
        .unwrap_or(power)
}

/// The smallest step of a list, or of 1, 2 or 5 times a power of ten, that is at least `least`.
fn nice_above(least: f64, in_degrees: bool) -> f64 {
    const DEGREE_STEPS: [f64; 19] = [
        1.0 / 3600.0,
        2.0 / 3600.0,
        5.0 / 3600.0,
        10.0 / 3600.0,
        15.0 / 3600.0,
        30.0 / 3600.0,
        1.0 / 60.0,
        2.0 / 60.0,
        5.0 / 60.0,
        10.0 / 60.0,
        15.0 / 60.0,
        30.0 / 60.0,
        1.0,
        2.0,
        5.0,
        10.0,
        15.0,
        30.0,
        45.0,
    ];
    if in_degrees && least >= DEGREE_STEPS[0] {
        let found = DEGREE_STEPS
            .into_iter()
            .find(|it| *it >= least * (1.0 - 1e-9));
        return found.unwrap_or(90.0);
    }
    let power = 10_f64.powf(least.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|step| step * power)
        .find(|it| *it >= least * (1.0 - 1e-9))
        .unwrap_or(10.0 * power)
}

/// A number as short as it can be written, without a trailing zero.
fn number(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".to_owned(),
        text => text.to_owned(),
    }
}

/// How the grid is converted: from the map to its own system and back.
struct GridSystem {
    to_grid: Option<Conversion>,
    to_map: Option<Conversion>,
    in_degrees: bool,
    /// Where the system can be used, in its own units. Beyond it, PROJ may still give numbers, which mean nothing.
    reach: Option<Area>,
}

impl GridSystem {
    fn grid_of(&self, points: &mut [(f64, f64)]) {
        if let Some(conversion) = &self.to_grid {
            conversion.convert(points);
        }
    }

    fn map_of(&self, points: &mut [(f64, f64)]) {
        if let Some(conversion) = &self.to_map {
            conversion.convert(points);
        }
    }
}

fn is_real((x, y): (f64, f64)) -> bool {
    x.is_finite() && y.is_finite()
}

/// The lines of one direction: their places in the grid's system, and each drawn as pieces in points.
struct Lines {
    values: Vec<f64>,
    pieces: Vec<Vec<Vec<(f64, f64)>>>,
}

impl Grid {
    fn sketch(&self, view: &View, system: &GridSystem, taken: &[[f32; 4]], sketch: &mut Sketch) {
        let Some(range) = range(view, system) else {
            sketch.notes.push(
                "there is no grid: its coordinate system does not reach this part of the map"
                    .to_owned(),
            );
            return;
        };
        let size = (f64::from(view.size.0), f64::from(view.size.1));
        // Steps of minutes and seconds only where the coordinates are written in them.
        let in_minutes = system.in_degrees && self.degrees == Degrees::Minutes;
        let words = |value: f64| match system.in_degrees {
            true => degrees_text(value, self.degrees, None),
            false => number(value),
        };
        // Each way on its own: near a pole, the longitudes span far more than the latitudes.
        let mut spacing_of = |extent: f64, points: f64| {
            let points_per_unit = points / extent;
            let suited = nice_above(LINES_APART / points_per_unit, in_minutes);
            let closest = nice_above(CLOSEST_LINES / points_per_unit, in_minutes);
            match self.spacing {
                None => suited,
                Some(spacing) if spacing >= closest * (1.0 - 1e-9) => spacing,
                Some(spacing) => {
                    let note = format!(
                        "the grid is drawn every {} here: lines every {} would be closer than {CLOSEST_LINES} points",
                        words(closest),
                        words(spacing),
                    );
                    if !sketch.notes.contains(&note) {
                        sketch.notes.push(note);
                    }
                    closest
                }
            }
        };
        let spacings = (
            spacing_of(range.width(), size.0),
            spacing_of(range.height(), size.1),
        );
        sketch.spacing = Some(spacings);
        let along = |from: f64, to: f64, spacing: f64| {
            let first = (from / spacing).ceil() as i64;
            let last = (to / spacing).floor() as i64;
            (first..=last).map(move |step| step as f64 * spacing)
        };
        let xs: Vec<f64> = along(range.west, range.east, spacings.0).collect();
        // In degrees, the parallel of a pole is only a point.
        let ys: Vec<f64> = along(range.south, range.north, spacings.1)
            .filter(|y| !(system.in_degrees && y.abs() >= 90.0))
            .collect();
        let to_points = |line: &[(f64, f64)]| -> Vec<Option<(f64, f64)>> {
            let mut on_map = line.to_vec();
            system.map_of(&mut on_map);
            on_map
                .into_iter()
                .map(|place| is_real(place).then(|| view.point(place)))
                .collect()
        };
        let trace = |make: &dyn Fn(f64) -> (f64, f64), from: f64, to: f64| {
            trace_line(make, from, to, &to_points, size)
        };
        let meridians = Lines {
            pieces: (xs.iter())
                .map(|&x| trace(&|y| (x, y), range.south, range.north))
                .collect(),
            values: xs.clone(),
        };
        let parallels = Lines {
            pieces: (ys.iter())
                .map(|&y| trace(&|x| (x, y), range.west, range.east))
                .collect(),
            values: ys.clone(),
        };
        if self.crosses {
            const ARM: f64 = 5.0;
            let corners: Vec<(f64, f64)> = xs
                .iter()
                .flat_map(|&x| ys.iter().map(move |&y| (x, y)))
                .collect();
            let places = to_points(&corners);
            for (x, y) in places.into_iter().flatten() {
                if (0.0..=size.0).contains(&x) && (0.0..=size.1).contains(&y) {
                    for (dx, dy) in [(ARM, 0.0), (0.0, ARM)] {
                        sketch.marks.push(Mark::Line {
                            points: vec![
                                ((x - dx) as f32, (y - dy) as f32),
                                ((x + dx) as f32, (y + dy) as f32),
                            ],
                            width: 1.0,
                            colour: INK,
                        });
                    }
                }
            }
        } else {
            for piece in meridians.pieces.iter().chain(&parallels.pieces).flatten() {
                sketch.marks.push(Mark::Line {
                    points: piece.iter().map(|&(x, y)| (x as f32, y as f32)).collect(),
                    width: 0.8,
                    colour: GRID_LINE,
                });
            }
        }
        if self.coordinates {
            self.label(&meridians, &parallels, system, size, taken, sketch);
        }
    }

    fn system(&self, crs: Option<&Crs>) -> Result<GridSystem, String> {
        let own = GridSystem {
            to_grid: None,
            to_map: None,
            in_degrees: crs.is_some_and(Crs::is_geographic),
            reach: None,
        };
        let Some(epsg) = self.epsg else {
            return Ok(own);
        };
        let Some(map) = crs else {
            return Err(
                "there is no grid in another coordinate system: the map has none".to_owned(),
            );
        };
        let grid = Crs::from_epsg(epsg)
            .map_err(|_| format!("there is no grid: there is no coordinate system EPSG:{epsg}"))?;
        let cannot = |_| format!("there is no grid: the map cannot be converted to EPSG:{epsg}");
        Ok(GridSystem {
            to_grid: Conversion::between(map, &grid).map_err(cannot)?,
            to_map: Conversion::between(&grid, map).map_err(cannot)?,
            in_degrees: grid.is_geographic(),
            reach: (!grid.is_geographic()).then(|| grid.extent()).flatten(),
        })
    }

    fn label(
        &self,
        meridians: &Lines,
        parallels: &Lines,
        system: &GridSystem,
        size: (f64, f64),
        taken: &[[f32; 4]],
        sketch: &mut Sketch,
    ) {
        const NEAR_EDGE: f64 = 0.01;
        let (height, rise) = line_of(SMALL_SIZE);
        let writer = Writer::new(SMALL_SIZE);
        // The decorations stacked in the corners, and the labels already placed.
        let mut taken: Vec<[f32; 4]> = taken.to_vec();
        let mut put = |words: String, at: (f64, f64), centred: bool, sketch: &mut Sketch| {
            let width = writer.write(&words).width;
            let box_width = width + 2.0 * PADDING;
            let box_height = height + 2.0 * PADDING;
            let (x, y) = (at.0 as f32, at.1 as f32);
            let (left, top) = match centred {
                // Along the bottom, centred on the line.
                true => (x - box_width / 2.0, size.1 as f32 - box_height),
                // Along the left, centred on the line.
                false => (0.0, y - box_height / 2.0),
            };
            let (left, top) = (
                left.clamp(0.0, (size.0 as f32 - box_width).max(0.0)),
                top.clamp(0.0, (size.1 as f32 - box_height).max(0.0)),
            );
            let around = [left, top, left + box_width, top + box_height];
            let overlaps = |other: &[f32; 4]| {
                around[0] < other[2]
                    && other[0] < around[2]
                    && around[1] < other[3]
                    && other[1] < around[3]
            };
            if taken.iter().any(overlaps) {
                return;
            }
            taken.push(around);
            sketch.marks.push(Mark::Fill {
                corners: rectangle(around[0], around[1], around[2], around[3]),
                colour: BOX,
            });
            sketch.marks.push(Mark::Text {
                text: words,
                from: (left + PADDING, top + PADDING + rise),
                size: SMALL_SIZE,
                rise,
                colour: INK,
            });
        };
        let text = |value: f64, is_x: bool| match system.in_degrees {
            true => degrees_text(value, self.degrees, Some(is_x)),
            false => number(value),
        };
        // Where a piece reaches an edge, which its first or last point then lies on.
        let reaching = |pieces: &[Vec<(f64, f64)>], is_on: &dyn Fn((f64, f64)) -> bool| {
            pieces
                .iter()
                .flat_map(|piece| [piece.first(), piece.last()])
                .flatten()
                .copied()
                .find(|place| is_on(*place))
        };
        let on_bottom = |place: (f64, f64)| (place.1 - size.1).abs() <= size.1 * NEAR_EDGE;
        let on_left = |place: (f64, f64)| place.0.abs() <= size.0 * NEAR_EDGE;
        for (value, pieces) in meridians.values.iter().zip(&meridians.pieces) {
            if let Some(at) = reaching(pieces, &on_bottom) {
                put(text(*value, true), at, true, sketch);
            }
        }
        for (value, pieces) in parallels.values.iter().zip(&parallels.pieces) {
            if let Some(at) = reaching(pieces, &on_left) {
                put(text(*value, false), at, false, sketch);
            }
        }
    }
}

/// The part of the grid's system that the view covers. In degrees, longitudes may go past 180 to cross the date line.
fn range(view: &View, system: &GridSystem) -> Option<Area> {
    const ACROSS: usize = 32;
    let area = &view.area;
    let mut places = Vec::with_capacity((ACROSS + 1) * (ACROSS + 1));
    for down in 0..=ACROSS {
        for across in 0..=ACROSS {
            let (a, d) = (across as f64 / ACROSS as f64, down as f64 / ACROSS as f64);
            places.push((area.west + a * area.width(), area.north - d * area.height()));
        }
    }
    system.grid_of(&mut places);
    let is_reached = |(x, y): (f64, f64)| {
        system.reach.is_none_or(|reach| {
            (reach.west..=reach.east).contains(&x) && (reach.south..=reach.north).contains(&y)
        })
    };
    let mut places: Vec<(f64, f64)> = (places.into_iter())
        .filter(|it| is_real(*it) && is_reached(*it))
        .collect();
    if places.is_empty() {
        return None;
    }
    if system.in_degrees {
        // Across the date line, the longitudes are closer together once those west of it go round.
        let spread = |places: &[(f64, f64)]| {
            let (low, high) = places.iter().fold((f64::MAX, f64::MIN), |(low, high), it| {
                (low.min(it.0), high.max(it.0))
            });
            high - low
        };
        let turned: Vec<(f64, f64)> = places
            .iter()
            .map(|&(x, y)| (if x < 0.0 { x + 360.0 } else { x }, y))
            .collect();
        if spread(&turned) < spread(&places) {
            places = turned;
        }
    }
    let mut found = places.iter().fold(
        Area {
            west: f64::MAX,
            south: f64::MAX,
            east: f64::MIN,
            north: f64::MIN,
        },
        |all, &(x, y)| Area {
            west: all.west.min(x),
            south: all.south.min(y),
            east: all.east.max(x),
            north: all.north.max(y),
        },
    );
    if system.in_degrees {
        // A pole in view: every longitude meets there.
        for (pole, latitude) in [((0.0, 90.0), 90.0), ((0.0, -90.0), -90.0)] {
            let mut on_map = [pole];
            system.map_of(&mut on_map);
            let [(x, y)] = on_map;
            let is_inside = is_real((x, y))
                && (area.west..=area.east).contains(&x)
                && (area.south..=area.north).contains(&y);
            if is_inside {
                found.west = -180.0;
                found.east = 180.0;
                if latitude > 0.0 {
                    found.north = 90.0;
                } else {
                    found.south = -90.0;
                }
            }
        }
        found.south = found.south.max(-90.0);
        found.north = found.north.min(90.0);
    }
    if let Some(reach) = system.reach {
        found = Area {
            west: found.west.max(reach.west),
            south: found.south.max(reach.south),
            east: found.east.min(reach.east),
            north: found.north.min(reach.north),
        };
    }
    (found.width() > 0.0 && found.height() > 0.0).then_some(found)
}

/// Converts places of the grid's system to points of the view: `None` where one cannot be.
type ToPoints<'a> = dyn Fn(&[(f64, f64)]) -> Vec<Option<(f64, f64)>> + 'a;

/// A line of the grid from `from` to `to` along it, in points, cut where it leaves the view or cannot be converted.
fn trace_line(
    make: &dyn Fn(f64) -> (f64, f64),
    from: f64,
    to: f64,
    to_points: &ToPoints,
    size: (f64, f64),
) -> Vec<Vec<(f64, f64)>> {
    const FIRST: usize = 32;
    const DEEPEST: usize = 5;
    let mut along: Vec<f64> = (0..=FIRST)
        .map(|step| from + (to - from) * step as f64 / FIRST as f64)
        .collect();
    let mut points = to_points(&along.iter().map(|&it| make(it)).collect::<Vec<_>>());
    // Halves the pieces whose middle lies off the straight way, a few times.
    for _ in 0..DEEPEST {
        let middles: Vec<f64> = along
            .windows(2)
            .map(|pair| (pair[0] + pair[1]) / 2.0)
            .collect();
        let at_middles = to_points(&middles.iter().map(|&it| make(it)).collect::<Vec<_>>());
        let mut new_along = Vec::with_capacity(along.len() * 2);
        let mut new_points = Vec::with_capacity(along.len() * 2);
        let mut has_split = false;
        for (index, middle) in middles.iter().enumerate() {
            new_along.push(along[index]);
            new_points.push(points[index]);
            let (one, other, at) = (points[index], points[index + 1], at_middles[index]);
            let is_bent = match (one, other, at) {
                (Some(one), Some(other), Some(at)) => {
                    let straight = ((one.0 + other.0) / 2.0, (one.1 + other.1) / 2.0);
                    let is_near = |(x, y): (f64, f64)| {
                        (-size.0..=2.0 * size.0).contains(&x)
                            && (-size.1..=2.0 * size.1).contains(&y)
                    };
                    (is_near(one) || is_near(other))
                        && (at.0 - straight.0).hypot(at.1 - straight.1) > FLATNESS
                }
                // Where one end cannot be converted, closer points find where the line ends.
                (Some(_), None, _) | (None, Some(_), _) => true,
                _ => false,
            };
            if is_bent {
                new_along.push(*middle);
                new_points.push(at);
                has_split = true;
            }
        }
        new_along.push(*along.last().expect("a line has ends"));
        new_points.push(*points.last().expect("a line has ends"));
        along = new_along;
        points = new_points;
        if !has_split {
            break;
        }
    }
    clipped_pieces(&points, size)
}

/// The pieces of a line of points that lie inside a view `size` points wide and high, broken where a point is `None`.
pub(crate) fn clipped_pieces(
    points: &[Option<(f64, f64)>],
    size: (f64, f64),
) -> Vec<Vec<(f64, f64)>> {
    let mut pieces: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut current: Vec<(f64, f64)> = Vec::new();
    for pair in points.windows(2) {
        let (Some(one), Some(other)) = (pair[0], pair[1]) else {
            if current.len() > 1 {
                pieces.push(std::mem::take(&mut current));
            }
            current.clear();
            continue;
        };
        match clip(one, other, size) {
            Some((start, end)) => {
                if current.last() != Some(&start) {
                    if current.len() > 1 {
                        pieces.push(std::mem::take(&mut current));
                    }
                    current.clear();
                    current.push(start);
                }
                current.push(end);
            }
            None => {
                if current.len() > 1 {
                    pieces.push(std::mem::take(&mut current));
                }
                current.clear();
            }
        }
    }
    if current.len() > 1 {
        pieces.push(current);
    }
    pieces
}

/// The part of a straight piece inside the view (Liang and Barsky).
fn clip(one: (f64, f64), other: (f64, f64), size: (f64, f64)) -> Option<((f64, f64), (f64, f64))> {
    let (dx, dy) = (other.0 - one.0, other.1 - one.1);
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, one.0),
        (dx, size.0 - one.0),
        (-dy, one.1),
        (dy, size.1 - one.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            low = low.max(t);
        } else {
            high = high.min(t);
        }
        if low > high {
            return None;
        }
    }
    // The ends themselves where they are inside, so that the next piece begins exactly where this one ends.
    let at = |t: f64| match t {
        0.0 => one,
        1.0 => other,
        t => (one.0 + t * dx, one.1 + t * dy),
    };
    Some((at(low), at(high)))
}

/// A longitude (`is_x`) or latitude, with its hemisphere. Without `is_x`, only the size of a step.
fn degrees_text(value: f64, degrees: Degrees, is_x: Option<bool>) -> String {
    let value = match is_x {
        // Into -180 up to 180.
        Some(true) => {
            let turned = (value + 180.0).rem_euclid(360.0) - 180.0;
            if (turned + 180.0).abs() < 1e-9 {
                180.0
            } else {
                turned
            }
        }
        _ => value,
    };
    let (size, side) = match is_x {
        None => (value.abs(), ""),
        Some(is_x) => {
            let is_zero = value.abs() < 1e-9 || (is_x && (value.abs() - 180.0).abs() < 1e-9);
            let side = match (is_x, value >= 0.0) {
                _ if is_zero => "",
                (true, true) => "E",
                (true, false) => "W",
                (false, true) => "N",
                (false, false) => "S",
            };
            (value.abs(), side)
        }
    };
    match degrees {
        Degrees::Decimal => format!("{}°{side}", number((size * 1e6).round() / 1e6)),
        Degrees::Minutes => {
            let seconds = (size * 3600.0).round() as u64;
            let (whole, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
            match (minutes, seconds) {
                (0, 0) => format!("{whole}°{side}"),
                (_, 0) => format!("{whole}°{minutes:02}'{side}"),
                _ => format!("{whole}°{minutes:02}'{seconds:02}\"{side}"),
            }
        }
    }
}

/// The marks of a sketch laid over rows of a picture `width` pixels wide, from row `top` on. Its points are `scale` pixels.
pub(crate) fn print(sketch: &Sketch, rgba: &mut [u8], width: usize, top: usize, scale: f32) {
    let rows = rgba.len() / (width * 4).max(1);
    if rows == 0 {
        return;
    }
    let mut ink = Ink::new(width, rows);
    let shift = top as f32;
    let place = |(x, y): (f32, f32)| (x * scale, y * scale - shift);
    let is_near = |points: &mut dyn Iterator<Item = (f32, f32)>, reach: f32| {
        let (low, high) = points.fold((f32::MAX, f32::MIN), |(low, high), (_, y)| {
            (low.min(y), high.max(y))
        });
        high + reach >= 0.0 && low - reach <= rows as f32
    };
    let alpha = |colour: [u8; 4]| f32::from(colour[3]) / 255.0;
    let rgb = |colour: [u8; 4]| [colour[0], colour[1], colour[2]];
    for mark in &sketch.marks {
        match mark {
            Mark::Line {
                points,
                width,
                colour,
            } => {
                let width = width * scale;
                if !is_near(&mut points.iter().map(|it| place(*it)), width) {
                    continue;
                }
                for pair in points.windows(2) {
                    ink.line(place(pair[0]), place(pair[1]), width);
                }
                ink.print_faded(rgba, rgb(*colour), alpha(*colour));
            }
            Mark::Fill { corners, colour } => {
                if corners.len() < 3 || !is_near(&mut corners.iter().map(|it| place(*it)), 1.0) {
                    continue;
                }
                for (index, corner) in corners.iter().enumerate() {
                    let next = corners[(index + 1) % corners.len()];
                    ink.side(place(*corner), place(next));
                }
                ink.fill(1.0);
                ink.print_faded(rgba, rgb(*colour), alpha(*colour));
            }
            Mark::Text {
                text,
                from,
                size,
                colour,
                ..
            } => {
                let at = place(*from);
                let reach = size * scale * 2.0;
                if at.1 + reach < 0.0 || at.1 - reach > rows as f32 {
                    continue;
                }
                let writer = Writer::new(*size * scale);
                let written = writer.write(text);
                writer.draw(&written, &mut ink, at, (1.0, 0.0), 0.0);
                ink.print_faded(rgba, rgb(*colour), alpha(*colour));
            }
        }
    }
}

impl Sketch {
    /// Lays it over a picture whose pixels are `scale` points, a strip at a time.
    pub fn print_over(&self, picture: &mut crate::picture::Picture, scale: f32) {
        const STRIP: usize = 4 * 1024 * 1024;
        let width = picture.width;
        if width == 0 || self.marks.is_empty() {
            return;
        }
        let rows = (STRIP / width).max(1);
        for (index, strip) in picture.rgba.chunks_mut(rows * width * 4).enumerate() {
            print(self, strip, width, index * rows, scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_one_two_or_five_times_a_power_of_ten() {
        assert_eq!(nice_below(740.0), 500.0);
        assert_eq!(nice_below(1999.0), 1000.0);
        assert_eq!(nice_below(0.3), 0.2);
        assert_eq!(nice_above(130.0, false), 200.0);
        assert_eq!(nice_above(0.04, false), 0.05);
        assert_eq!(nice_above(0.2, true), 0.25);
        assert_eq!(nice_above(20.0, true), 30.0);
    }

    #[test]
    fn degrees_are_written_with_their_side_of_the_earth() {
        assert_eq!(degrees_text(3.25, Degrees::Decimal, Some(true)), "3.25°E");
        assert_eq!(degrees_text(-45.5, Degrees::Decimal, Some(false)), "45.5°S");
        assert_eq!(degrees_text(190.0, Degrees::Decimal, Some(true)), "170°W");
        assert_eq!(degrees_text(180.0, Degrees::Decimal, Some(true)), "180°");
        assert_eq!(degrees_text(0.0, Degrees::Decimal, Some(false)), "0°");
        assert_eq!(
            degrees_text(45.25, Degrees::Minutes, Some(false)),
            "45°15'N"
        );
        assert_eq!(
            degrees_text(-3.0 - 30.0 / 3600.0, Degrees::Minutes, Some(true)),
            "3°00'30\"W"
        );
    }

    #[test]
    fn a_piece_is_cut_where_it_leaves_the_view() {
        let size = (100.0, 50.0);
        assert_eq!(
            clip((-50.0, 25.0), (150.0, 25.0), size),
            Some(((0.0, 25.0), (100.0, 25.0)))
        );
        assert_eq!(
            clip((10.0, 10.0), (20.0, 20.0), size),
            Some(((10.0, 10.0), (20.0, 20.0)))
        );
        assert_eq!(clip((-10.0, -10.0), (-5.0, 60.0), size), None);
    }
}
