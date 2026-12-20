//! Labels of points, lines and polygons: which features get one, where it goes, and the picture of them.

use crate::error::{Error, Result, printable};
use crate::feature_colours::{Quantity, is_short};
use crate::features::{Entry, Features, ShapeKind, between};
use crate::identify::number_text;
use crate::ink::Ink;
use crate::picture::Picture;
use crate::placed::Area;
use crate::placed_features::{PlacedFeatures, Tile, VectorStyle};
use crate::text::{Writer, Written};

/// What is written at each feature of a layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// What a column holds, texts as well as numbers, or the height.
    pub by: Quantity,
    /// The height of a line of text, in pixels of what is drawn.
    pub size: f32,
    pub colour: [u8; 3],
}

/// A label that was given its place in a picture.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLabel {
    /// Counted from 0, as in the file.
    pub feature: usize,
    pub text: String,
    /// The place on the map that it belongs to: a point, or a place inside a polygon.
    pub at: (f64, f64),
    /// The height of the feature there, when its file gives one.
    pub height: Option<f64>,
    /// Which way the text runs in the picture, one pixel long: to the right for level text.
    pub direction: (f32, f32),
    /// Where the line that the text stands on begins, in pixels.
    from: (f32, f32),
    written: Written,
    /// What it covers of the picture with its edge: left, top, right and bottom.
    around: [f32; 4],
}

/// The labels of a layer in one picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Labels {
    /// In the order of their features.
    pub placed: Vec<PlacedLabel>,
    /// How many features in the picture have text that is not shown, since it would lie over another label.
    pub left_out: usize,
    /// How many of the labels shown have a character that the font lacks.
    pub with_unknown_letters: usize,
    size: f32,
    colour: [u8; 3],
    edge: [u8; 3],
    width: usize,
    height: usize,
}

/// A label has at most this many characters. A longer text ends in three dots.
const LONGEST: usize = 40;

/// The most labels in one picture.
const MOST: usize = 2000;

/// The picture is divided into squares of this many pixels, each of which is free or taken by a label.
const SQUARE: usize = 4;

/// The font is a light one, made for larger letters than a map has: a line of this width along their outlines makes
/// them heavy enough to read there.
const WEIGHT: f32 = 1.0;

/// The room around a label that others stay out of, in pixels.
const ROOM: f32 = 2.0;

impl Label {
    pub const SMALLEST: f32 = 6.0;
    pub const LARGEST: f32 = 100.0;

    /// The label a layer gets when it is first asked for.
    pub fn new(by: Quantity) -> Self {
        Label {
            by,
            size: 13.0,
            colour: [0, 0, 0],
        }
    }

    /// Whether it can be drawn, and kept in a file.
    pub fn is_possible(&self) -> bool {
        (Self::SMALLEST..=Self::LARGEST).contains(&self.size) && is_short(self.by.name())
    }

    /// The colour around the letters, which they are read against on any ground: white around dark letters, and black
    /// around light ones.
    pub fn edge(&self) -> [u8; 3] {
        let [red, green, blue] = self.colour.map(f32::from);
        match 0.299 * red + 0.587 * green + 0.114 * blue > 140.0 {
            true => [0, 0, 0],
            false => [255, 255, 255],
        }
    }

    /// How wide the line around the letters is, in pixels, half of it beyond their outline.
    fn edge_width(&self) -> f32 {
        (self.size / 6.0).clamp(WEIGHT + 2.2, 8.0)
    }

    /// What is written at a feature. `None` when it has nothing to write, or the file lacks the column.
    pub fn text(&self, features: &Features, feature: usize) -> Option<String> {
        Texts::new(&self.by, features).of(feature)
    }

    /// Whether the file has what the label is made of: the column, or heights.
    pub fn is_in(&self, features: &Features) -> bool {
        match &self.by {
            Quantity::Column(name) => column(features, name).is_some(),
            Quantity::Height => features.info().heights.is_some(),
        }
    }
}

fn column(features: &Features, name: &str) -> Option<usize> {
    let mut columns = features.info().columns.iter();
    columns.position(|column| column.name == name)
}

/// The texts of the features of one file, with the column looked up once.
struct Texts<'a> {
    features: &'a Features,
    by: &'a Quantity,
    /// `None` for the height.
    column: Option<Option<usize>>,
}

impl<'a> Texts<'a> {
    fn new(by: &'a Quantity, features: &'a Features) -> Self {
        let column = match by {
            Quantity::Column(name) => Some(column(features, name)),
            Quantity::Height => None,
        };
        Texts {
            features,
            by,
            column,
        }
    }

    fn of(&self, feature: usize) -> Option<String> {
        let Some(column) = self.column else {
            return (self.by.number(self.features, feature)).map(number_text);
        };
        match self.features.entry(feature, column?)? {
            Entry::Text(text) => tidy(text),
            Entry::Whole(number) => Some(number.to_string()),
            Entry::Number(number) => number.is_finite().then(|| number_text(number)),
        }
    }
}

/// Text from a file as a label can show it: its first line that says something, without characters that are not for
/// showing, and not longer than [`LONGEST`].
fn tidy(text: &str) -> Option<String> {
    let line = text.lines().map(printable).find(|line| !line.is_empty())?;
    Some(match line.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}...", line[..end].trim_end()),
        None => line,
    })
}

impl PlacedFeatures {
    /// Gives the features in a picture of `width` by `height` pixels their labels, as the style says. Features with lower
    /// numbers come first, and a label that would lie over one that has its place is left out. Polygons have theirs
    /// inside them, in the part that the picture shows, and points to the right of them. Without a label in the style
    /// there are none.
    pub fn labels(
        &self,
        style: &VectorStyle,
        area: Area,
        width: usize,
        height: usize,
    ) -> Result<Labels> {
        if width == 0 || height == 0 || !(area.width() > 0.0 && area.height() > 0.0) {
            return Err(Error::new(format!(
                "cannot label {width} x {height} pixels"
            )));
        }
        let none = Label::new(Quantity::Height);
        let label = style.label.as_ref().unwrap_or(&none);
        let mut labels = Labels {
            placed: Vec::new(),
            left_out: 0,
            with_unknown_letters: 0,
            size: label.size,
            colour: label.colour,
            edge: label.edge(),
            width,
            height,
        };
        if style.label.is_none() || !label.is_possible() {
            return Ok(labels);
        }
        let tile = Tile::new(area, width, height, style.reach());
        let features = &**self.features();
        let texts = Texts::new(&label.by, features);
        let writer = Writer::new(label.size);
        let room = ROOM + label.edge_width() / 2.0;
        let mut taken = Taken::new(width, height);

        let found = self.found(&tile.reach());
        let mut rest = found.as_slice();
        while let Some(&first) = rest.first() {
            let feature = features.ends.partition_point(|&end| end as usize <= first);
            let (_, end) = between(&features.ends, feature, |&end| end);
            let (shapes, others) = rest.split_at(rest.partition_point(|&shape| shape < end));
            rest = others;
            let Some((at, kind)) = self.anchor(shapes, &area) else {
                continue;
            };
            let pixel = tile.pixel(at);
            let pixel = (pixel.0 as f32, pixel.1 as f32);
            // Before the text is made: with very many features in a picture, nearly all end here.
            let is_full = labels.placed.len() >= MOST;
            if is_full || taken.is_taken([pixel.0, pixel.1, pixel.0, pixel.1]) {
                labels.left_out += usize::from(texts.of(feature).is_some());
                continue;
            }
            let Some(text) = texts.of(feature) else {
                continue;
            };
            let written = writer.write(&text);
            if written.width <= 0.0 {
                continue;
            }
            let left = match kind {
                ShapeKind::Points => pixel.0 + style.size.max(0.0) / 2.0 + room + 1.0,
                _ => pixel.0 - written.width / 2.0,
            };
            // On whole pixels, where the letters are sharpest.
            let from = (left.round(), (pixel.1 + writer.capital / 2.0).round());
            let around = [
                from.0 - room,
                from.1 - writer.rise - room,
                from.0 + written.width + room,
                from.1 + writer.fall + room,
            ];
            if !taken.is_in_picture(around) {
                continue;
            }
            if taken.is_taken(around) {
                labels.left_out += 1;
                continue;
            }
            taken.take(around);
            labels.with_unknown_letters += usize::from(written.missing > 0);
            labels.placed.push(PlacedLabel {
                feature,
                text,
                at,
                height: Quantity::Height.number(features, feature),
                direction: (1.0, 0.0),
                from,
                written,
                around,
            });
        }
        Ok(labels)
    }

    /// The place on the map that the label of a feature belongs to, of which these shapes are in the picture, and what
    /// kind of shape it is the place of: inside the polygon that is widest there, or else at its first point in the
    /// picture.
    fn anchor(&self, shapes: &[usize], view: &Area) -> Option<((f64, f64), ShapeKind)> {
        let features = &**self.features();
        let kind = |shape: usize| features.shapes[shape].0;
        let polygons = shapes.iter().filter(|&&it| kind(it) == ShapeKind::Polygon);
        let widest = polygons
            .filter_map(|&shape| self.inside(shape, view))
            .max_by(|one, other| one.1.total_cmp(&other.1));
        if let Some((at, _)) = widest {
            return Some((at, ShapeKind::Polygon));
        }
        let is_in_view = |&(x, y): &(f64, f64)| {
            (view.west..=view.east).contains(&x) && (view.south..=view.north).contains(&y)
        };
        let points = shapes.iter().filter(|&&it| kind(it) == ShapeKind::Points);
        let mut corners = points.flat_map(|&shape| self.rings_of(shape).flatten().copied());
        let first = corners.find(is_in_view)?;
        Some((first, ShapeKind::Points))
    }

    /// A place that is surely inside a polygon and in the view, and how wide the polygon is there: on the level halfway
    /// up the part of it that the view shows, the middle of the widest stretch that lies inside.
    fn inside(&self, shape: usize, view: &Area) -> Option<((f64, f64), f64)> {
        let heights = self.rings_of(shape).flatten().map(|corner| corner.1);
        let (low, high) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), y| {
            (low.min(y), high.max(y))
        });
        let (south, north) = (low.max(view.south), high.min(view.north));
        if south.partial_cmp(&north) != Some(std::cmp::Ordering::Less) {
            return None;
        }
        let level = south / 2.0 + north / 2.0;
        // Where the outlines cross the level: between two of them in turn it is inside, also around holes.
        let mut crossings = Vec::new();
        for ring in self.rings_of(shape) {
            // Every outline ends where it begins: those that a file leaves open are closed when it is read.
            for [from, to] in ring.array_windows() {
                if (from.1 > level) != (to.1 > level) {
                    crossings.push(from.0 + (level - from.1) / (to.1 - from.1) * (to.0 - from.0));
                }
            }
        }
        crossings.sort_unstable_by(f64::total_cmp);
        let stretches = crossings.as_chunks::<2>().0.iter().filter_map(|pair| {
            let (west, east) = (pair[0].max(view.west), pair[1].min(view.east));
            (west < east).then_some((west, east))
        });
        let (west, east) = stretches.max_by(|one, other| {
            // Of two that are as wide, the one further west, whatever the order they were found in.
            (one.1 - one.0)
                .total_cmp(&(other.1 - other.0))
                .then(other.0.total_cmp(&one.0))
        })?;
        Some(((west / 2.0 + east / 2.0, level), east - west))
    }
}

/// Which squares of a picture have a label over them.
struct Taken {
    across: usize,
    down: usize,
    squares: Vec<bool>,
}

impl Taken {
    fn new(width: usize, height: usize) -> Self {
        let (across, down) = (width.div_ceil(SQUARE), height.div_ceil(SQUARE));
        Taken {
            across,
            down,
            squares: vec![false; across * down],
        }
    }

    /// The squares that a box of pixels touches, from one up to another across and down. `None` outside the picture.
    fn squares(&self, [left, top, right, bottom]: [f32; 4]) -> Option<[usize; 4]> {
        let span = |low: f32, high: f32, count: usize| {
            let first = (low / SQUARE as f32).floor().max(0.0);
            let end = ((high / SQUARE as f32).floor() + 1.0).min(count as f32);
            (first < end).then_some((first as usize, end as usize))
        };
        let (left, right) = span(left, right, self.across)?;
        let (top, bottom) = span(top, bottom, self.down)?;
        Some([left, top, right, bottom])
    }

    fn is_in_picture(&self, around: [f32; 4]) -> bool {
        self.squares(around).is_some()
    }

    fn is_taken(&self, around: [f32; 4]) -> bool {
        let Some([left, top, right, bottom]) = self.squares(around) else {
            return false;
        };
        (top..bottom).any(|row| self.squares[row * self.across..][left..right].contains(&true))
    }

    fn take(&mut self, around: [f32; 4]) {
        if let Some([left, top, right, bottom]) = self.squares(around) {
            for row in top..bottom {
                self.squares[row * self.across..][left..right].fill(true);
            }
        }
    }
}

impl Labels {
    pub fn is_empty(&self) -> bool {
        self.placed.is_empty()
    }

    /// Draws the labels over `rows` rows of the picture they were placed in, from the row `top` on. `rgba` holds those
    /// rows in their whole width.
    pub fn print(&self, rgba: &mut [u8], top: usize, rows: usize) {
        let rows = rows.min(rgba.len() / (self.width * 4));
        let (first, end) = (top as f32, (top + rows) as f32);
        let edge = self.edge_width();
        let shown =
            |label: &&PlacedLabel| label.around[1] - edge < end && label.around[3] + edge > first;
        let mut shown = self.placed.iter().filter(shown).peekable();
        if shown.peek().is_none() {
            return;
        }
        let shown: Vec<&PlacedLabel> = shown.collect();
        let mut ink = Ink::new(self.width, rows);
        let writer = Writer::new(self.size);
        // All edges below all letters, so that the edge of one label never lies over the letters of another.
        for (edge, colour) in [(edge, self.edge), (WEIGHT, self.colour)] {
            for label in &shown {
                let from = (label.from.0, label.from.1 - first);
                writer.draw(&label.written, &mut ink, from, label.direction, edge);
            }
            ink.print(rgba, colour);
        }
    }

    fn edge_width(&self) -> f32 {
        (self.size / 6.0).clamp(WEIGHT + 2.2, 8.0)
    }

    /// The labels alone, in a picture that is see-through where there are none.
    pub fn picture(&self) -> Picture {
        let mut picture = Picture {
            width: self.width,
            height: self.height,
            rgba: vec![0; self.width * self.height * 4],
        };
        self.print(&mut picture.rgba, 0, self.height);
        picture
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::features::Shapes;

    fn area(west: f64, south: f64, east: f64, north: f64) -> Area {
        Area {
            west,
            south,
            east,
            north,
        }
    }

    fn square(west: f64, south: f64, side: f64) -> Vec<(f64, f64)> {
        let (east, north) = (west + side, south + side);
        vec![
            (west, south),
            (east, south),
            (east, north),
            (west, north),
            (west, south),
        ]
    }

    fn point(x: f64, y: f64) -> Shapes {
        vec![(ShapeKind::Points, vec![vec![(x, y)]])]
    }

    type Row<'a> = (Option<&'a str>, Option<i64>, Option<f64>);

    fn placed(shapes: &[Shapes], rows: &[Row]) -> PlacedFeatures {
        let mut features = Features::from_shapes(None, shapes);
        features.set_columns_for_tests(rows);
        PlacedFeatures::new(Arc::new(features), None, None).unwrap()
    }

    fn by(column: &str) -> VectorStyle {
        VectorStyle {
            label: Some(Label::new(Quantity::Column(column.into()))),
            ..VectorStyle::nth(0)
        }
    }

    /// A picture of 200 by 100 pixels, one for each unit of the map.
    const VIEW: Area = Area {
        west: 0.0,
        south: 0.0,
        east: 200.0,
        north: 100.0,
    };

    fn texts(labels: &Labels) -> Vec<&str> {
        labels
            .placed
            .iter()
            .map(|label| label.text.as_str())
            .collect()
    }

    #[test]
    fn a_point_has_its_label_to_the_right_and_a_polygon_inside() {
        let features = placed(
            &[
                point(20.0, 70.0),
                vec![(ShapeKind::Polygon, vec![square(100.0, 10.0, 60.0)])],
                vec![(ShapeKind::Line, vec![vec![(0.0, 95.0), (200.0, 95.0)]])],
            ],
            &[
                (Some("well"), Some(7), Some(2.5)),
                (Some("field"), Some(-3), None),
                (Some("path"), None, Some(1.0)),
            ],
        );
        let labels = features.labels(&by("name"), VIEW, 200, 100).unwrap();
        // Lines get theirs along them, which is another matter.
        assert_eq!(texts(&labels), ["well", "field"]);
        assert_eq!((labels.left_out, labels.with_unknown_letters), (0, 0));
        let (well, field) = (&labels.placed[0], &labels.placed[1]);
        assert_eq!((well.feature, well.at), (0, (20.0, 70.0)));
        assert_eq!((field.feature, field.at), (1, (130.0, 40.0)));
        // Right of the point, which is 6 pixels across, and with the middle of its capitals level with it.
        let writer = Writer::new(13.0);
        assert!((26.0..32.0).contains(&well.from.0), "{:?}", well.from);
        assert_eq!(well.from.1, (30.0 + writer.capital / 2.0).round());
        // The middle of the text is the place inside the field.
        let middle = field.from.0 + writer.write("field").width / 2.0;
        assert!((middle - 130.0).abs() <= 0.5, "{middle}");

        let picture = labels.picture();
        let pixel = |x: usize, y: usize| {
            let at = (y * 200 + x) * 4;
            [
                picture.rgba[at],
                picture.rgba[at + 1],
                picture.rgba[at + 2],
                picture.rgba[at + 3],
            ]
        };
        // Black letters with white around them, and nothing elsewhere: where the point is, and along the line.
        let within = |around: [f32; 4]| {
            let [left, top, right, bottom] = around.map(|it| it.max(0.0) as usize);
            (top..bottom).flat_map(move |y| (left..right).map(move |x| (x, y)))
        };
        let dark =
            within(well.around).filter(|&(x, y)| pixel(x, y)[0] < 80 && pixel(x, y)[3] == 255);
        let light =
            within(well.around).filter(|&(x, y)| pixel(x, y)[0] > 200 && pixel(x, y)[3] > 200);
        let (dark, light) = (dark.count(), light.count());
        assert!(dark > 30 && light > 60, "{dark} dark and {light} light");
        assert_eq!(pixel(20, 30)[3], 0);
        assert_eq!((0..200).filter(|&x| pixel(x, 5)[3] > 0).count(), 0);
        let outside = (0..200 * 100).filter(|index| {
            let (x, y) = ((index % 200) as f32, (index / 200) as f32);
            let is_in = |around: [f32; 4]| {
                (around[0]..around[2]).contains(&x) && (around[1]..around[3]).contains(&y)
            };
            picture.rgba[index * 4 + 3] > 0 && !is_in(well.around) && !is_in(field.around)
        });
        assert_eq!(outside.count(), 0);

        // Numbers are written as they are shown elsewhere, and a feature without one has no label.
        let labels = features.labels(&by("size"), VIEW, 200, 100).unwrap();
        assert_eq!(texts(&labels), ["2.5"]);
        let labels = features.labels(&by("count"), VIEW, 200, 100).unwrap();
        assert_eq!(texts(&labels), ["7", "-3"]);
        // A column that the file lacks gives none, and a style without a label neither.
        assert!(
            features
                .labels(&by("gone"), VIEW, 200, 100)
                .unwrap()
                .is_empty()
        );
        let plain = VectorStyle::nth(0);
        assert!(features.labels(&plain, VIEW, 200, 100).unwrap().is_empty());
        assert!(features.labels(&by("name"), VIEW, 0, 100).is_err());
        // A point just beyond the edge is drawn in part, and has no label: only what is in the picture has one.
        let beyond = area(22.0, 0.0, 222.0, 100.0);
        let labels = features.labels(&by("name"), beyond, 200, 100).unwrap();
        assert_eq!(texts(&labels), ["field"]);
    }

    #[test]
    fn a_label_that_would_lie_over_another_is_left_out_and_lower_numbers_come_first() {
        let rows: Vec<Row> = vec![(Some("one"), None, None); 4];
        let shapes = [
            point(50.0, 50.0),
            // Its label would begin in that of the first, and that of the next would end in it.
            point(60.0, 52.0),
            point(30.0, 48.0),
            point(50.0, 20.0),
        ];
        let features = placed(&shapes, &rows);
        let labels = features.labels(&by("name"), VIEW, 200, 100).unwrap();
        let shown: Vec<usize> = labels.placed.iter().map(|label| label.feature).collect();
        assert_eq!((shown, labels.left_out), (vec![0, 3], 2));
        // Nearer, there is room for all of them. The same features in another order of the file give the same picture
        // of those that are shown, since the order of the file decides.
        let near = area(20.0, 30.0, 70.0, 55.0);
        let labels = features.labels(&by("name"), near, 400, 200).unwrap();
        assert_eq!((labels.placed.len(), labels.left_out), (3, 0));

        // Very many in one place: one label, and the others are counted without their text being made.
        let crowd: Vec<Shapes> = (0..5000).map(|_| point(50.0, 50.0)).collect();
        let rows: Vec<Row> = (0..5000)
            .map(|index| (Some("x"), Some(index), None))
            .collect();
        let features = placed(&crowd, &rows);
        let labels = features.labels(&by("count"), VIEW, 200, 100).unwrap();
        assert_eq!((texts(&labels), labels.left_out), (vec!["0"], 4999));
    }

    #[test]
    fn the_labels_of_a_picture_are_bounded() {
        // A grid of points far enough from each other for every label.
        let count = 60 * 60;
        let shapes: Vec<Shapes> = (0..count)
            .map(|index| point((index % 60) as f64 * 50.0, (index / 60) as f64 * 30.0))
            .collect();
        let rows: Vec<Row> = (0..count)
            .map(|index| (None, Some(index as i64), None))
            .collect();
        let features = placed(&shapes, &rows);
        let all = area(-10.0, -10.0, 2990.0, 1790.0);
        let labels = features.labels(&by("count"), all, 3000, 1800).unwrap();
        assert_eq!((labels.placed.len(), labels.left_out), (MOST, count - MOST));
    }

    #[test]
    fn the_label_of_a_polygon_lies_in_it_and_in_the_picture() {
        // A ring around a hole, and a field shaped like a C, whose box has its middle outside it.
        let ring = vec![square(10.0, 10.0, 80.0), square(30.0, 30.0, 40.0)];
        let c = vec![
            (110.0, 10.0),
            (190.0, 10.0),
            (190.0, 30.0),
            (130.0, 30.0),
            (130.0, 70.0),
            (190.0, 70.0),
            (190.0, 90.0),
            (110.0, 90.0),
        ];
        let features = placed(
            &[
                vec![(ShapeKind::Polygon, ring)],
                vec![(ShapeKind::Polygon, vec![c])],
            ],
            &[(Some("o"), None, None), (Some("c"), None, None)],
        );
        let labels = features.labels(&by("name"), VIEW, 200, 100).unwrap();
        // Halfway up, the ring is 20 wide on both sides of its hole: the western side is taken.
        assert_eq!(labels.placed[0].at, (20.0, 50.0));
        // The C is open there, and has only its back.
        assert_eq!(labels.placed[1].at, (120.0, 50.0));

        // Looked at nearer, the label moves to what the picture shows of the field.
        let corner = area(150.0, 60.0, 200.0, 100.0);
        let labels = features.labels(&by("name"), corner, 100, 80).unwrap();
        assert_eq!(texts(&labels), ["c"]);
        assert_eq!(labels.placed[0].at, (170.0, 75.0));
        // Of the parts of a feature the widest has the label.
        let open = square(100.0, 10.0, 60.0);
        let parts = placed(
            &[
                vec![(ShapeKind::Polygon, vec![open])],
                vec![
                    (ShapeKind::Polygon, vec![square(10.0, 10.0, 10.0)]),
                    (ShapeKind::Polygon, vec![square(30.0, 30.0, 40.0)]),
                    (ShapeKind::Polygon, vec![square(80.0, 80.0, 5.0)]),
                ],
            ],
            &[(Some("open"), None, None), (Some("parts"), None, None)],
        );
        let labels = parts.labels(&by("name"), VIEW, 200, 100).unwrap();
        let places: Vec<(f64, f64)> = labels.placed.iter().map(|label| label.at).collect();
        assert_eq!(places, [(130.0, 40.0), (50.0, 50.0)]);
        // And where the picture shows only the hole, there is none.
        let hole = area(35.0, 35.0, 65.0, 65.0);
        assert!(
            features
                .labels(&by("name"), hole, 60, 60)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn text_from_a_file_is_made_fit_to_show() {
        assert_eq!(
            tidy("  \n\n second\tline \nthird"),
            Some("second line".into())
        );
        assert_eq!(tidy("a\u{7}b\u{1b}[31m"), Some("a b [31m".into()));
        assert_eq!(tidy(" \r\n\t"), None);
        let long = "x".repeat(100_000);
        assert_eq!(tidy(&long), Some(format!("{}...", "x".repeat(LONGEST))));
        // Counted in characters, and not in bytes.
        let wide = "\u{e9}".repeat(LONGEST);
        assert_eq!(tidy(&wide), Some(wide.clone()));

        let features = placed(
            &[point(20.0, 50.0), point(20.0, 20.0)],
            &[
                (Some("\u{4e2d}\u{6587} A"), None, Some(f64::NAN)),
                (Some(&long), None, Some(0.1 + 0.2)),
            ],
        );
        let labels = features.labels(&by("name"), VIEW, 200, 100).unwrap();
        assert_eq!(labels.with_unknown_letters, 1);
        assert_eq!(labels.placed[1].text.chars().count(), LONGEST + 3);
        // Drawn all the same, the unknown ones as the sign of the font for them.
        assert!(labels.picture().rgba.chunks(4).any(|pixel| pixel[3] == 255));
        let labels = features.labels(&by("size"), VIEW, 200, 100).unwrap();
        assert_eq!(texts(&labels), ["0.3"]);
    }

    #[test]
    fn a_picture_drawn_in_strips_has_the_labels_of_the_whole() {
        let shapes: Vec<Shapes> = (0..40)
            .map(|index| {
                point(
                    10.0 + (index % 8) as f64 * 24.0,
                    8.0 + (index / 8) as f64 * 19.0,
                )
            })
            .collect();
        let rows: Vec<Row> = (0..40)
            .map(|index| (None, Some(index * 37), None))
            .collect();
        let features = placed(&shapes, &rows);
        let style = VectorStyle {
            label: Some(Label {
                size: 17.0,
                colour: [255, 255, 0],
                ..Label::new(Quantity::Column("count".into()))
            }),
            ..VectorStyle::nth(0)
        };
        let labels = features.labels(&style, VIEW, 200, 100).unwrap();
        assert!(labels.placed.len() > 10);
        let whole = labels.picture();
        // Light letters have a dark edge.
        assert!(
            whole
                .rgba
                .chunks(4)
                .any(|pixel| pixel == [255, 255, 0, 255])
        );
        assert!(whole.rgba.chunks(4).any(|pixel| pixel == [0, 0, 0, 255]));
        let mut strips = vec![0; 200 * 100 * 4];
        for (index, strip) in strips.chunks_mut(200 * 4 * 7).enumerate() {
            labels.print(strip, index * 7, 7);
        }
        assert!(whole.rgba == strips);
    }

    #[test]
    fn heights_are_labels_too() {
        let mut features = Features::from_shapes(None, &[point(20.0, 50.0), point(20.0, 20.0)]);
        features.set_heights_for_tests(|corner| 101.25 + corner as f64);
        let features = PlacedFeatures::new(Arc::new(features), None, None).unwrap();
        let style = VectorStyle {
            label: Some(Label::new(Quantity::Height)),
            ..VectorStyle::nth(0)
        };
        let labels = features.labels(&style, VIEW, 200, 100).unwrap();
        assert_eq!(texts(&labels), ["101.25", "102.25"]);
        assert_eq!(labels.placed[1].height, Some(102.25));
        let label = style.label.unwrap();
        assert_eq!(label.text(features.features(), 0), Some("101.25".into()));
        assert!(!Label::new(Quantity::Column("name".into())).is_in(features.features()));
    }

    #[test]
    fn a_label_is_possible_within_its_sizes_and_has_an_edge_to_be_read_against() {
        let label = |size: f32, colour: [u8; 3]| Label {
            size,
            colour,
            ..Label::new(Quantity::Height)
        };
        assert!(label(6.0, [0; 3]).is_possible() && label(100.0, [0; 3]).is_possible());
        for size in [5.9, 100.1, f32::NAN, f32::INFINITY, -1.0] {
            assert!(!label(size, [0; 3]).is_possible(), "{size}");
        }
        let long = Label::new(Quantity::Column("x".repeat(100_000)));
        assert!(!long.is_possible());
        assert_eq!(label(13.0, [0, 0, 120]).edge(), [255; 3]);
        assert_eq!(label(13.0, [255, 255, 0]).edge(), [0; 3]);
    }
}

/// Not a test: writes a picture of labels to look at, to the file that `LOOK` names.
/// `cargo nextest run --release -E 'test(look_at_labels)' --run-ignored only`
#[cfg(test)]
mod look {
    use super::*;
    use std::sync::Arc;

    #[test]
    #[ignore]
    fn look_at_labels() {
        let shapes: Vec<crate::features::Shapes> = (0..24)
            .map(|index| {
                vec![(
                    ShapeKind::Points,
                    vec![vec![(
                        20.0 + (index % 4) as f64 * 150.0,
                        20.0 + (index / 4) as f64 * 45.0,
                    )]],
                )]
            })
            .collect();
        let names = [
            "Oak 12",
            "Quercus robur",
            "512.75",
            "Müller-Straße",
            "Ελληνικά",
            "Привет",
            "well 7b",
            "中文 box",
        ];
        let rows: Vec<_> = (0..24)
            .map(|index| (Some(names[index % 8]), None, None))
            .collect();
        let mut features = Features::from_shapes(None, &shapes);
        features.set_columns_for_tests(&rows);
        let placed = PlacedFeatures::new(Arc::new(features), None, None).unwrap();
        let view = Area {
            west: 0.0,
            south: 0.0,
            east: 600.0,
            north: 280.0,
        };
        let mut rgba: Vec<u8> = (0..600 * 280)
            .flat_map(|index| {
                let x = index % 600;
                let grey = (x * 255 / 600) as u8;
                if (index / 600) % 90 < 45 {
                    [grey, grey, grey, 255]
                } else {
                    [40, 110, 60, 255]
                }
            })
            .collect();
        for (row, (size, colour)) in [
            (10.0, [0, 0, 0]),
            (13.0, [0, 0, 0]),
            (13.0, [255, 255, 255]),
            (18.0, [0, 0, 120]),
            (28.0, [255, 230, 0]),
            (13.0, [200, 0, 0]),
        ]
        .into_iter()
        .enumerate()
        {
            let style = VectorStyle {
                label: Some(Label {
                    size,
                    colour,
                    ..Label::new(Quantity::Column("name".into()))
                }),
                ..VectorStyle::nth(0)
            };
            let band = Area {
                south: row as f64 * 45.0,
                north: row as f64 * 45.0 + 45.0,
                ..view
            };
            let labels = placed.labels(&style, band, 600, 45).unwrap();
            let top = (5 - row) * 45 + 5;
            let strip = &mut rgba[top * 600 * 4..(top + 45) * 600 * 4];
            let dots = placed.draw(&style, band, 600, 45).unwrap();
            for (below, above) in strip.chunks_mut(4).zip(dots.rgba.chunks(4)) {
                if above[3] > 0 {
                    below.copy_from_slice(above);
                }
            }
            labels.print(strip, 0, 45);
        }
        let mut big = vec![0u8; 900 * 840 * 4];
        for y in 0..840 {
            for x in 0..900 {
                let s = ((y / 3) * 600 + x / 3) * 4;
                let d = (y * 900 + x) * 4;
                big[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
            }
        }
        let rgba = big;
        let picture = Picture {
            width: 900,
            height: 840,
            rgba,
        };
        picture
            .save_png(
                std::path::Path::new(&std::env::var("LOOK").unwrap()),
                &[],
                true,
            )
            .unwrap();
    }
    /// Not a test: how long the labels of a million points take, all in one picture, and a hundredth of them.
    #[test]
    #[ignore]
    fn time_labels_of_a_million_points() {
        let shapes: Vec<crate::features::Shapes> = (0..1_000_000)
            .map(|index| {
                let place = ((index * 7919 % 1000) as f64, (index / 1000) as f64);
                vec![(ShapeKind::Points, vec![vec![place]])]
            })
            .collect();
        let rows: Vec<_> = (0..1_000_000)
            .map(|index| (None, Some(index as i64), None))
            .collect();
        let mut features = Features::from_shapes(None, &shapes);
        features.set_columns_for_tests(&rows);
        let placed = PlacedFeatures::new(Arc::new(features), None, None).unwrap();
        let style = VectorStyle {
            label: Some(Label::new(Quantity::Column("count".into()))),
            ..VectorStyle::nth(0)
        };
        for side in [1000.0, 100.0] {
            let view = Area {
                west: 0.0,
                south: 0.0,
                east: side,
                north: side,
            };
            let start = std::time::Instant::now();
            let labels = placed.labels(&style, view, 1600, 1000).unwrap();
            let placing = start.elapsed();
            let start = std::time::Instant::now();
            labels.picture();
            println!(
                "{side}: {} labels placed in {placing:?} ({} left out), drawn in {:?}",
                labels.placed.len(),
                labels.left_out,
                start.elapsed()
            );
        }
    }
}
