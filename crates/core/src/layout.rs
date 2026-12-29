//! Pages to print: maps, their legends, scale bars and north arrows, texts and pictures, each in a rectangle on a sheet of
//! paper. Places and sizes on the page are in millimetres from its top left; texts and lines in points.

use std::ops::RangeInclusive;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::decorations::{Decorations, Grid, North, Units};
use crate::error::{Error, printable};
use crate::map::LayerId;

/// The most layouts in a project.
pub const MOST_LAYOUTS: usize = 100;
/// The most items on a page.
pub const MOST_ITEMS: usize = 1000;
/// Of each side of a page, in millimetres.
pub const PAGE_SIDES: RangeInclusive<f64> = 10.0..=5000.0;
/// Dots per inch of a printed page.
pub const DOTS_PER_INCH: RangeInclusive<u32> = 72..=600;
pub const USUAL_DOTS_PER_INCH: u32 = 300;
/// Of a preview of an item, which may be coarser than a printed page: a whole A0 page fits a screen at 10.
pub const PREVIEW_DOTS_PER_INCH: RangeInclusive<u32> = 10..=600;
/// Of a text item, in points.
pub const TEXT_SIZES: RangeInclusive<f32> = 1.0..=500.0;
/// Of a frame, in points.
pub const FRAME_WIDTHS: RangeInclusive<f32> = 0.0..=20.0;
/// Of a legend.
pub const MOST_COLUMNS: u8 = 10;
pub const POINTS_PER_MM: f64 = 72.0 / 25.4;
/// Of an atlas.
pub const MOST_PAGES: usize = 10_000;
/// Of the room around the feature that a map follows, in percent of the feature's width and height.
pub const MARGINS: RangeInclusive<f64> = 0.0..=500.0;
pub const USUAL_MARGIN: f64 = 10.0;
const LONGEST_NAME: usize = 1000;
const LONGEST_TEXT: usize = 5000;
const INK: [u8; 4] = [33, 33, 33, 255];

/// A page to print, under a name. `L` names the layers of the map: [`LayerId`] in the window, the place in the list in a
/// project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintLayout<L = LayerId> {
    pub name: String,
    pub page: Page,
    /// With one, the layout is printed as a page for each feature of a layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atlas: Option<Atlas<L>>,
    /// Drawn in this order, the first at the bottom.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<PageItem<L>>,
}

/// A layout of a project: its layers by their places in the list, counted from 0.
pub type ProjectLayout = PrintLayout<usize>;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub paper: Paper,
    /// With its longer side across.
    #[serde(default)]
    pub landscape: bool,
    /// In millimetres, on every side: what the designer snaps to.
    #[serde(default = "usual_margin")]
    pub margin: f64,
}

fn usual_margin() -> f64 {
    10.0
}

impl Default for Page {
    fn default() -> Self {
        Page {
            paper: Paper::A4,
            landscape: false,
            margin: usual_margin(),
        }
    }
}

/// A page for each feature of a layer of points, lines or polygons, whose map follows the feature, and whose texts say what
/// the feature holds in its columns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Atlas<L = LayerId> {
    pub layer: L,
    /// Only the features for which this expression is true, as the panel "Table" filters them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<String>,
    /// The column whose values put the pages in order, the lowest first. `None`: in the order of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    /// The highest first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub descending: bool,
    #[serde(default)]
    pub others: Others,
}

/// How the map of an atlas page shows the other features of the atlas's layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Others {
    /// Fainter than the feature of the page.
    #[default]
    Faded,
    /// As the layer's style draws them.
    Styled,
    /// Not at all.
    Hidden,
}

impl Others {
    pub const ALL: [Others; 3] = [Others::Faded, Others::Styled, Others::Hidden];

    pub fn name(self) -> &'static str {
        match self {
            Others::Faded => "faded",
            Others::Styled => "styled",
            Others::Hidden => "hidden",
        }
    }

    pub fn of_name(name: &str) -> Option<Others> {
        Others::ALL.into_iter().find(|others| others.name() == name)
    }
}

/// The size of a sheet.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Paper {
    A5,
    A4,
    A3,
    A2,
    A1,
    A0,
    Letter,
    Legal,
    Tabloid,
    /// In millimetres.
    Own {
        width: f64,
        height: f64,
    },
}

impl Paper {
    pub const NAMED: [Paper; 9] = [
        Paper::A5,
        Paper::A4,
        Paper::A3,
        Paper::A2,
        Paper::A1,
        Paper::A0,
        Paper::Letter,
        Paper::Legal,
        Paper::Tabloid,
    ];

    /// As people write it, such as "A4". "Own" for a size of one's own.
    pub fn name(self) -> &'static str {
        match self {
            Paper::A5 => "A5",
            Paper::A4 => "A4",
            Paper::A3 => "A3",
            Paper::A2 => "A2",
            Paper::A1 => "A1",
            Paper::A0 => "A0",
            Paper::Letter => "Letter",
            Paper::Legal => "Legal",
            Paper::Tabloid => "Tabloid",
            Paper::Own { .. } => "Own",
        }
    }

    /// A named size by its name, in any case.
    pub fn of_name(name: &str) -> Option<Paper> {
        (Paper::NAMED.into_iter()).find(|paper| paper.name().eq_ignore_ascii_case(name))
    }

    /// Width and height upright, in millimetres: ISO 216 for the A sizes, ANSI for the others.
    pub fn size(self) -> (f64, f64) {
        match self {
            Paper::A5 => (148.0, 210.0),
            Paper::A4 => (210.0, 297.0),
            Paper::A3 => (297.0, 420.0),
            Paper::A2 => (420.0, 594.0),
            Paper::A1 => (594.0, 841.0),
            Paper::A0 => (841.0, 1189.0),
            Paper::Letter => (215.9, 279.4),
            Paper::Legal => (215.9, 355.6),
            Paper::Tabloid => (279.4, 431.8),
            Paper::Own { width, height } => (width, height),
        }
    }
}

impl Page {
    /// Width and height as printed, in millimetres.
    pub fn size(&self) -> (f64, f64) {
        let (width, height) = self.paper.size();
        let (short, long) = (width.min(height), width.max(height));
        match (self.paper, self.landscape) {
            (Paper::Own { .. }, false) => (width, height),
            (_, true) => (long, short),
            (_, false) => (short, long),
        }
    }
}

/// A rectangle of a page, and what it shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageItem<L = LayerId> {
    /// From the left of the page, in millimetres.
    pub x: f64,
    /// From the top of the page.
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// A line around it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    /// Under what it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<[u8; 4]>,
    #[serde(flatten)]
    pub content: ItemContent<L>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// In points.
    #[serde(default = "usual_frame")]
    pub width: f32,
    #[serde(default = "ink")]
    pub colour: [u8; 4],
}

impl Default for Frame {
    fn default() -> Self {
        Frame {
            width: usual_frame(),
            colour: INK,
        }
    }
}

fn usual_frame() -> f32 {
    0.5
}

fn ink() -> [u8; 4] {
    INK
}

/// What an item shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemContent<L = LayerId> {
    Map(MapItem),
    Legend(LegendItem<L>),
    ScaleBar(ScaleBarItem),
    NorthArrow(NorthArrowItem),
    Text(TextItem),
    Picture(PictureItem),
}

impl<L> ItemContent<L> {
    /// What people call it, such as "map".
    pub fn kind(&self) -> &'static str {
        match self {
            ItemContent::Map(_) => "map",
            ItemContent::Legend(_) => "legend",
            ItemContent::ScaleBar(_) => "scale bar",
            ItemContent::NorthArrow(_) => "north arrow",
            ItemContent::Text(_) => "text",
            ItemContent::Picture(_) => "picture",
        }
    }

    /// The map item it belongs to, by its name, if it belongs to one.
    pub fn map(&self) -> Option<&str> {
        match self {
            ItemContent::Legend(legend) => Some(&legend.map),
            ItemContent::ScaleBar(bar) => Some(&bar.map),
            ItemContent::NorthArrow(arrow) => Some(&arrow.map),
            ItemContent::Text(text) => text.map.as_deref(),
            ItemContent::Map(_) | ItemContent::Picture(_) => None,
        }
    }
}

/// A part of the map, which the other items name it by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapItem {
    pub name: String,
    pub place: MapPlace,
    /// The map theme it is drawn with, by its name, in the place of that of the view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// How many times smaller than the earth the map is at its middle: 25000 for 1:25,000. `None`: the place fills the item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
    /// On the pages of an atlas, it shows the feature of the page, with this much room around it in percent of the
    /// feature's width and height (within [`MARGINS`]); at its scale, if it has one, it is only centred on the feature. A
    /// point, or a feature without a width or a height, is centred in what the map's place shows. One map of a layout at
    /// most follows the feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<f64>,
    /// A rectangle where another map item of the page lies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marks: Option<Marks>,
}

/// Where another map item lies, drawn as a rectangle on a map item: a locator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marks {
    /// The map item, by its name.
    pub map: String,
    #[serde(default = "mark_colour")]
    pub colour: [u8; 4],
    /// In points, within [`FRAME_WIDTHS`].
    #[serde(default = "mark_width")]
    pub width: f32,
}

fn mark_colour() -> [u8; 4] {
    [215, 25, 28, 255]
}

fn mark_width() -> f32 {
    1.5
}

impl Marks {
    /// The rectangle of the map item of this name, as it is drawn at first.
    pub fn of(map: &str) -> Marks {
        Marks {
            map: map.to_owned(),
            colour: mark_colour(),
            width: mark_width(),
        }
    }
}

/// What a map item shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum MapPlace {
    /// A view of the window, 1 or 2, as the project keeps it: from above or in 3D, with its map theme.
    View(u8),
    /// A bookmark, by its name: its place from above, or its camera when it was kept in 3D.
    Bookmark(String),
    /// A rectangle in the coordinate system of the map, from above.
    Area {
        west: f64,
        south: f64,
        east: f64,
        north: f64,
    },
}

/// What the colours of the layers of a map item stand for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegendItem<L = LayerId> {
    pub map: String,
    /// Above the layers; none when empty.
    #[serde(default = "legend_title")]
    pub title: String,
    #[serde(default = "one")]
    pub columns: u8,
    /// Layers it does not list, though the map shows them.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<L>,
}

fn legend_title() -> String {
    "Legend".to_owned()
}

fn one() -> u8 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScaleBarItem {
    pub map: String,
    #[serde(default = "metric")]
    pub units: Units,
}

fn metric() -> Units {
    Units::Metric
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NorthArrowItem {
    pub map: String,
    #[serde(default = "true_north")]
    pub north: North,
}

fn true_north() -> North {
    North::True
}

/// Lines of text, with fields that are filled in when the page is printed: `{date}`, `{project}`, and `{scale}` and
/// `{crs}` of a map item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextItem {
    pub text: String,
    /// In points.
    #[serde(default = "text_size")]
    pub size: f32,
    #[serde(default)]
    pub align: Align,
    #[serde(default = "ink")]
    pub colour: [u8; 4],
    /// The map item of `{scale}` and `{crs}`, by its name. `None`: the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
}

fn text_size() -> f32 {
    12.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    #[default]
    Left,
    Centre,
    Right,
}

impl Align {
    pub const ALL: [Align; 3] = [Align::Left, Align::Centre, Align::Right];

    pub fn name(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Centre => "centre",
            Align::Right => "right",
        }
    }

    pub fn of_name(name: &str) -> Option<Align> {
        Align::ALL.into_iter().find(|align| align.name() == name)
    }
}

/// A PNG or JPEG file, fitted into the item. A project names the file from its own folder when it can, as it does those of
/// layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PictureItem {
    pub file: PathBuf,
}

impl<L> PrintLayout<L> {
    /// The same layout with the layers named another way. A layer that `name` has no name for is left out.
    pub fn with_layers<M>(self, mut name: impl FnMut(L) -> Option<M>) -> PrintLayout<M> {
        let items = (self.items.into_iter()).map(|item| PageItem {
            x: item.x,
            y: item.y,
            width: item.width,
            height: item.height,
            frame: item.frame,
            background: item.background,
            content: match item.content {
                ItemContent::Map(map) => ItemContent::Map(map),
                ItemContent::Legend(legend) => ItemContent::Legend(LegendItem {
                    map: legend.map,
                    title: legend.title,
                    columns: legend.columns,
                    left_out: legend.left_out.into_iter().filter_map(&mut name).collect(),
                }),
                ItemContent::ScaleBar(bar) => ItemContent::ScaleBar(bar),
                ItemContent::NorthArrow(arrow) => ItemContent::NorthArrow(arrow),
                ItemContent::Text(text) => ItemContent::Text(text),
                ItemContent::Picture(picture) => ItemContent::Picture(picture),
            },
        });
        let items: Vec<PageItem<M>> = items.collect();
        let atlas = self.atlas.and_then(|atlas| {
            Some(Atlas {
                layer: name(atlas.layer)?,
                only: atlas.only,
                order: atlas.order,
                descending: atlas.descending,
                others: atlas.others,
            })
        });
        PrintLayout {
            name: self.name,
            page: self.page,
            atlas,
            items,
        }
    }

    /// Its map item that follows the feature of an atlas page, if one does.
    pub fn following_map(&self) -> Option<&MapItem> {
        self.items.iter().find_map(|item| match &item.content {
            ItemContent::Map(map) if map.follows.is_some() => Some(map),
            _ => None,
        })
    }

    /// Its map items that show the bookmark `old` show it under its new name.
    pub fn rename_bookmark(&mut self, old: &str, new: &str) {
        for item in &mut self.items {
            if let ItemContent::Map(MapItem {
                place: MapPlace::Bookmark(name),
                ..
            }) = &mut item.content
                && name == old
            {
                *name = new.to_owned();
            }
        }
    }

    /// Its map items drawn with the map theme `old` are drawn with it under its new name.
    pub fn rename_theme(&mut self, old: &str, new: &str) {
        for item in &mut self.items {
            if let ItemContent::Map(map) = &mut item.content
                && map.theme.as_deref() == Some(old)
            {
                map.theme = Some(new.to_owned());
            }
        }
    }

    /// Its map item `old` is called `new`, and so are the items that name it.
    pub fn rename_map(&mut self, old: &str, new: &str) {
        for item in &mut self.items {
            if let ItemContent::Map(MapItem {
                marks: Some(marks), ..
            }) = &mut item.content
                && marks.map == old
            {
                marks.map = new.to_owned();
            }
            let name = match &mut item.content {
                ItemContent::Map(map) => Some(&mut map.name),
                ItemContent::Legend(legend) => Some(&mut legend.map),
                ItemContent::ScaleBar(bar) => Some(&mut bar.map),
                ItemContent::NorthArrow(arrow) => Some(&mut arrow.map),
                ItemContent::Text(text) => text.map.as_mut(),
                ItemContent::Picture(_) => None,
            };
            if let Some(name) = name
                && name == old
            {
                *name = new.to_owned();
            }
        }
    }

    /// Takes away its item at this place. A map item takes its legends, scale bars and north arrows with it, and the
    /// texts that named it take the first map item that is left.
    pub fn remove_item(&mut self, place: usize) {
        if place >= self.items.len() {
            return;
        }
        let removed = self.items.remove(place);
        let ItemContent::Map(map) = removed.content else {
            return;
        };
        self.items.retain(|item| match &item.content {
            ItemContent::Text(_) => true,
            content => content.map() != Some(map.name.as_str()),
        });
        for item in &mut self.items {
            match &mut item.content {
                ItemContent::Text(text) if text.map.as_deref() == Some(map.name.as_str()) => {
                    text.map = None;
                }
                ItemContent::Map(other)
                    if (other.marks.as_ref()).is_some_and(|marks| marks.map == map.name) =>
                {
                    other.marks = None;
                }
                _ => {}
            }
        }
    }

    /// A name for a new map item that no other one has: "Map 1", "Map 2" and so on.
    pub fn new_map_name(&self) -> String {
        (1..)
            .map(|number| format!("Map {number}"))
            .find(|name| self.map_item(name).is_none())
            .expect("a name is free")
    }

    /// The map item of this name.
    pub fn map_item(&self, name: &str) -> Option<&MapItem> {
        self.items.iter().find_map(|item| match &item.content {
            ItemContent::Map(map) if map.name == name => Some(map),
            _ => None,
        })
    }

    /// Without control characters in its names, and in its texts but for the ends of lines, as a file changed by hand might
    /// hold them.
    pub(crate) fn printable(mut self) -> Self {
        self.name = printable(&self.name);
        if let Some(atlas) = &mut self.atlas {
            atlas.only = atlas.only.as_deref().map(printable);
            atlas.order = atlas.order.as_deref().map(printable);
        }
        for item in &mut self.items {
            match &mut item.content {
                ItemContent::Map(map) => {
                    map.name = printable(&map.name);
                    map.theme = map.theme.as_deref().map(printable);
                    if let MapPlace::Bookmark(name) = &mut map.place {
                        *name = printable(name);
                    }
                    if let Some(marks) = &mut map.marks {
                        marks.map = printable(&marks.map);
                    }
                }
                ItemContent::Legend(legend) => {
                    legend.map = printable(&legend.map);
                    legend.title = printable(&legend.title);
                }
                ItemContent::ScaleBar(bar) => bar.map = printable(&bar.map),
                ItemContent::NorthArrow(arrow) => arrow.map = printable(&arrow.map),
                ItemContent::Text(text) => {
                    let lines = text.text.split('\n').map(|line| {
                        // A tab keeps the words beside it apart.
                        let line = line.replace('\t', " ");
                        let line: String = line.chars().filter(|it| !it.is_control()).collect();
                        line
                    });
                    text.text = lines.collect::<Vec<_>>().join("\n");
                    text.map = text.map.as_deref().map(printable);
                }
                ItemContent::Picture(_) => {}
            }
        }
        self
    }
}

impl ProjectLayout {
    /// As JSON, with its layers by their places from 0 and its pictures by their whole names, as a project holds it when it
    /// is open: how the Python package hands it over.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a layout is plain data")
    }

    /// Reads what [`ProjectLayout::to_json`] writes, for a project of this many layers.
    pub fn from_json(text: &str, layers: usize) -> crate::error::Result<ProjectLayout> {
        let cannot = |why: String| Error::new(format!("cannot use the layout: {why}"));
        let read: ProjectLayout =
            serde_json::from_str(text).map_err(|error| cannot(printable(&error.to_string())))?;
        let read = read.printable();
        match read.mistake(layers) {
            Some(mistake) => Err(Error::new(format!("the layout {} {mistake}", read.name))),
            None => Ok(read),
        }
    }

    /// What is wrong with it in a project of this many layers, if anything. What it names that the project lacks, a view,
    /// a bookmark, a map theme, a map item, a file, is said only when it is printed: the page still opens, to be put right.
    pub fn mistake(&self, layers: usize) -> Option<String> {
        if self.name.trim().is_empty() || self.name.chars().count() > LONGEST_NAME {
            return Some("has no name, or too long a one".to_owned());
        }
        let page = &self.page;
        let (width, height) = page.paper.size();
        if !(PAGE_SIDES.contains(&width) && PAGE_SIDES.contains(&height)) {
            return Some(format!(
                "has a page whose sides are not from {} to {} mm",
                PAGE_SIDES.start(),
                PAGE_SIDES.end()
            ));
        }
        if !(page.margin >= 0.0 && page.margin <= width.min(height) / 2.0) {
            return Some("has a margin that leaves no room on its page".to_owned());
        }
        if self.items.len() > MOST_ITEMS {
            return Some(format!("has more than {MOST_ITEMS} items"));
        }
        if let Some(atlas) = &self.atlas {
            if atlas.layer >= layers {
                return Some("has an atlas of a layer that the project does not have".to_owned());
            }
            if let Some(only) = &atlas.only
                && let Err(mistake) = crate::expression::Expression::parse(only)
            {
                return Some(format!("has an atlas whose expression is wrong {mistake}"));
            }
            let is_long = |text: &Option<String>| {
                (text.as_ref()).is_some_and(|text| text.chars().count() > LONGEST_TEXT)
            };
            if is_long(&atlas.only) || is_long(&atlas.order) {
                return Some("has an atlas with too long an expression or column".to_owned());
            }
            if (atlas.order.as_ref()).is_some_and(|column| column.is_empty()) {
                return Some("has an atlas in the order of a column without a name".to_owned());
            }
        }
        let mut maps: Vec<&str> = Vec::new();
        for (place, item) in self.items.iter().enumerate() {
            let wrong = |what: &str| Some(format!("has an item {} that {what}", place + 1));
            let largest = PAGE_SIDES.end() * 2.0;
            let is_in_reach = |value: f64| value.is_finite() && value.abs() <= largest;
            let is_real = [item.x, item.y, item.width, item.height]
                .into_iter()
                .all(is_in_reach);
            if !is_real || item.width <= 0.0 || item.height <= 0.0 {
                return wrong("has a place or a size that makes no sense");
            }
            if (item.frame).is_some_and(|frame| !FRAME_WIDTHS.contains(&frame.width)) {
                return wrong("has a frame too wide");
            }
            match &item.content {
                ItemContent::Map(map) => {
                    if map.name.trim().is_empty() || map.name.chars().count() > LONGEST_NAME {
                        return wrong("is a map without a name, or with too long a one");
                    }
                    if maps.contains(&map.name.as_str()) {
                        return wrong("is a map with the name of another one");
                    }
                    maps.push(&map.name);
                    let is_place = match &map.place {
                        MapPlace::View(view) => (1..=2).contains(view),
                        MapPlace::Bookmark(name) => !name.trim().is_empty(),
                        &MapPlace::Area {
                            west,
                            south,
                            east,
                            north,
                        } => {
                            [west, south, east, north].iter().all(|it| it.is_finite())
                                && west < east
                                && south < north
                        }
                    };
                    if !is_place {
                        return wrong("is a map of a place that makes no sense");
                    }
                    if (map.scale).is_some_and(|scale| !(scale.is_finite() && scale >= 1.0)) {
                        return wrong("is a map whose scale is not a number of 1 or more");
                    }
                    let grid = Decorations {
                        grid: map.grid,
                        ..Decorations::default()
                    };
                    if let Some(mistake) = grid.mistake() {
                        return wrong(&format!("is a map whose grid is wrong: {mistake}"));
                    }
                    if (map.follows).is_some_and(|margin| !MARGINS.contains(&margin)) {
                        return wrong(&format!(
                            "is a map that follows a feature with room around it not from {} to {} %",
                            MARGINS.start(),
                            MARGINS.end()
                        ));
                    }
                    if let Some(marks) = &map.marks {
                        if marks.map == map.name {
                            return wrong("is a map that marks where it lies itself");
                        }
                        if !FRAME_WIDTHS.contains(&marks.width) {
                            return wrong("is a map that marks another one with too wide a line");
                        }
                    }
                }
                ItemContent::Legend(legend) => {
                    if !(1..=MOST_COLUMNS).contains(&legend.columns) {
                        return wrong(&format!(
                            "is a legend whose columns are not from 1 to {MOST_COLUMNS}"
                        ));
                    }
                    if legend.title.chars().count() > LONGEST_NAME {
                        return wrong("is a legend with too long a title");
                    }
                    let mut seen = vec![false; layers];
                    for &layer in &legend.left_out {
                        let Some(is_seen) = seen.get_mut(layer).filter(|it| !**it) else {
                            return wrong(
                                "is a legend that leaves out a layer that the project does not have, or one twice",
                            );
                        };
                        *is_seen = true;
                    }
                }
                ItemContent::Text(text) => {
                    if text.text.chars().count() > LONGEST_TEXT {
                        return wrong(&format!("is a text longer than {LONGEST_TEXT} characters"));
                    }
                    if !TEXT_SIZES.contains(&text.size) {
                        return wrong(&format!(
                            "is a text whose size is not from {} to {} points",
                            TEXT_SIZES.start(),
                            TEXT_SIZES.end()
                        ));
                    }
                }
                ItemContent::Picture(picture) => {
                    if picture.file.as_os_str().is_empty() {
                        return wrong("is a picture without a file");
                    }
                }
                ItemContent::ScaleBar(_) | ItemContent::NorthArrow(_) => {}
            }
        }
        let following = (self.items.iter())
            .filter(|item| matches!(&item.content, ItemContent::Map(map) if map.follows.is_some()));
        if following.count() > 1 {
            return Some("has more than one map that follows the feature of an atlas".to_owned());
        }
        None
    }
}
