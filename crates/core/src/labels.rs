//! Labels of points, lines and polygons: which features get one, where it goes, and the picture of them.

use crate::canvas::{Canvas, Pixels};
use crate::error::{Error, Result, printable};
use crate::feature_colours::{Quantity, is_short};
use crate::features::{Entry, Features, ShapeKind, between};
use crate::identify::number_text;
use crate::ink::Ink;
use crate::picture::Picture;
use crate::placed::Area;
use crate::placed_features::{PlacedFeatures, Tile, VectorStyle, cut};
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
    /// The place on the map that it belongs to: a point, a place inside a polygon, or the middle of the part of a line
    /// that the picture shows.
    pub at: (f64, f64),
    /// The height of the feature there, when its file gives one.
    pub height: Option<f64>,
    /// Which way the text runs in the picture, one pixel long: to the right for level text, and along a line for the
    /// label of one.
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

/// The most labels for each [`MANY_PIXELS`] of a picture, and in all of a large one.
const MOST: usize = 2000;
const MANY_PIXELS: usize = 4 * 1024 * 1024;
const MOST_OF_ALL: usize = 200_000;

/// The most labels in a picture of this size: a screen has room for [`MOST`], and larger pictures for more.
fn most_in(width: usize, height: usize) -> usize {
    let parts = (width.saturating_mul(height) / MANY_PIXELS).max(1);
    parts.saturating_mul(MOST).min(MOST_OF_ALL)
}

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

    /// Whether it can be drawn at this size in pixels. A screen with small pixels has several of them to a point, so
    /// that this allows more than a style can ask for.
    fn can_be_drawn(&self) -> bool {
        (1.0..=Self::LARGEST * 8.0).contains(&self.size) && is_short(self.by.name())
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
    /// inside them, in the part that the picture shows, points to the right of them, and lines along them, where they
    /// are long and straight enough for it. Without a label in the style there are none.
    pub fn labels(
        &self,
        style: &VectorStyle,
        area: Area,
        width: usize,
        height: usize,
    ) -> Result<Labels> {
        self.labels_leaving_out(style, area, width, height, &[])
    }

    /// As [`Self::labels`], without the features that `left_out` says yes to, by their number, as
    /// [`PlacedFeatures::draw_leaving_out`] leaves them out.
    pub fn labels_leaving_out(
        &self,
        style: &VectorStyle,
        area: Area,
        width: usize,
        height: usize,
        left_out: &[bool],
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
        if style.label.is_none() || !label.can_be_drawn() {
            return Ok(labels);
        }
        let tile = Tile::new(area, width, height, style.reach());
        let features = &**self.features();
        let texts = Texts::new(&label.by, features);
        let writer = Writer::new(label.size);
        let room = ROOM + label.edge_width() / 2.0;
        let mut taken = Taken::new(width, height);
        let most = most_in(width, height);

        let found = self.found(&tile.reach());
        let mut rest = found.as_slice();
        while let Some(&first) = rest.first() {
            let feature = features.ends.partition_point(|&end| end as usize <= first);
            let (_, end) = between(&features.ends, feature, |&end| end);
            let (shapes, others) = rest.split_at(rest.partition_point(|&shape| shape < end));
            rest = others;
            if left_out.get(feature) == Some(&true) {
                continue;
            }
            let Some(anchor) = self.anchor(shapes, &tile) else {
                continue;
            };
            let middles: [Option<(f32, f32)>; 3] = match &anchor {
                Anchor::Point(at) | Anchor::Inside(at) => {
                    let pixel = tile.pixel(*at);
                    [Some((pixel.0 as f32, pixel.1 as f32)), None, None]
                }
                Anchor::Along(run) => PLACES.map(|part| Some(run.at(run.length * part))),
            };
            let is_free = |taken: &Taken, pixel: (f32, f32)| {
                !taken.is_taken(&[[pixel.0, pixel.1, pixel.0, pixel.1]])
            };
            // Before the text is made: with very many features in a picture, nearly all end here.
            let is_full = labels.placed.len() >= most;
            if is_full
                || !middles
                    .iter()
                    .flatten()
                    .any(|pixel| is_free(&taken, *pixel))
            {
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
            // Whether it had a place in the picture that another label has.
            let mut is_left_out = false;
            let mut place = None;
            for (pixel, part) in middles.iter().zip(PLACES) {
                let Some(pixel) = *pixel else {
                    continue;
                };
                if !is_free(&taken, pixel) {
                    is_left_out = true;
                    continue;
                }
                let line = match &anchor {
                    // On whole pixels, where the letters are sharpest.
                    Anchor::Point(_) => {
                        let left = pixel.0 + style.size.max(0.0) / 2.0 + room + 1.0;
                        let from = (left.round(), (pixel.1 + writer.capital / 2.0).round());
                        Some((from, (1.0, 0.0)))
                    }
                    Anchor::Inside(_) => {
                        let left = pixel.0 - written.width / 2.0;
                        let from = (left.round(), (pixel.1 + writer.capital / 2.0).round());
                        Some((from, (1.0, 0.0)))
                    }
                    // A line that is shorter than its text, or too bent for it, has none until it is looked at nearer.
                    Anchor::Along(run) => {
                        run.line_for(run.length * part, written.width, writer.capital)
                    }
                };
                let Some((from, direction)) = line else {
                    continue;
                };
                let room_of = Room {
                    from,
                    direction,
                    width: written.width,
                    rise: writer.rise,
                    fall: writer.fall,
                    capital: writer.capital,
                    room,
                };
                let around = room_of.around();
                let squares = room_of.squares();
                if !taken.is_in_picture(around) {
                    continue;
                }
                if taken.is_taken(&squares) {
                    is_left_out = true;
                    continue;
                }
                taken.take(&squares);
                let at = match &anchor {
                    Anchor::Point(at) | Anchor::Inside(at) => *at,
                    Anchor::Along(_) => tile.place((f64::from(pixel.0), f64::from(pixel.1))),
                };
                place = Some((at, from, direction, around));
                break;
            }
            let Some((at, from, direction, around)) = place else {
                labels.left_out += usize::from(is_left_out);
                continue;
            };
            labels.with_unknown_letters += usize::from(written.missing > 0);
            labels.placed.push(PlacedLabel {
                feature,
                text,
                at,
                height: Quantity::Height.number(features, feature),
                direction,
                from,
                written,
                around,
            });
        }
        Ok(labels)
    }

    /// Where the label of a feature belongs, of which these shapes are in the picture: inside the polygon that is widest
    /// there, or else at its first point in the picture, or else along the longest of its lines there.
    fn anchor(&self, shapes: &[usize], tile: &Tile) -> Option<Anchor> {
        let features = &**self.features();
        let view = &tile.area;
        let of_kind = |kind: ShapeKind| {
            let shapes = shapes.iter().copied();
            shapes.filter(move |&shape| features.shapes[shape].0 == kind)
        };
        let widest = of_kind(ShapeKind::Polygon)
            .filter_map(|shape| self.inside(shape, view))
            .max_by(|one, other| one.1.total_cmp(&other.1));
        if let Some((at, _)) = widest {
            return Some(Anchor::Inside(at));
        }
        let is_in_view = |&(x, y): &(f64, f64)| {
            (view.west..=view.east).contains(&x) && (view.south..=view.north).contains(&y)
        };
        let mut corners =
            of_kind(ShapeKind::Points).flat_map(|shape| self.rings_of(shape).flatten().copied());
        if let Some(first) = corners.find(is_in_view) {
            return Some(Anchor::Point(first));
        }
        let lines = of_kind(ShapeKind::Line).flat_map(|shape| self.rings_of(shape));
        let runs = lines.filter_map(|line| Run::longest(line, tile));
        // Of two that are as long, the first.
        let longest = runs.reduce(|longest, run| match run.length > longest.length {
            true => run,
            false => longest,
        })?;
        Some(Anchor::Along(longest))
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

/// Where the label of a feature belongs.
enum Anchor {
    /// At a point of the map, to the right of it.
    Point((f64, f64)),
    /// Around a place inside a polygon.
    Inside((f64, f64)),
    /// Along a line.
    Along(Run),
}

/// A part of a line that lies in the picture without a break, in pixels.
struct Run {
    corners: Vec<(f32, f32)>,
    length: f32,
}

/// Corners nearer than this to the last one, in pixels, are left out of a run.
const NEAR: f32 = 0.5;

/// Text follows a line when the straight way between the places where it begins and ends is at least this much of its
/// width. Where a line bends more, the text would leave it.
const STRAIGHT: f32 = 0.9;

impl Run {
    /// The longest part of a line that the picture shows without a break. `None` when it shows none of it.
    fn longest(line: &[(f64, f64)], tile: &Tile) -> Option<Run> {
        let pixels: Vec<(f64, f64)> = line.iter().map(|&place| tile.pixel(place)).collect();
        // Of two that are as long, the first.
        let runs = Run::all(&pixels, tile.size).into_iter();
        runs.reduce(|longest, run| match run.length > longest.length {
            true => run,
            false => longest,
        })
    }

    /// The parts of a line, in pixels, that a picture of this size shows without a break, each with some length.
    fn all(line: &[(f64, f64)], size: (f64, f64)) -> Vec<Run> {
        let edges = [0.0, 0.0, size.0, size.1];
        let empty = || Run {
            corners: Vec::new(),
            length: 0.0,
        };
        let (mut all, mut run) = (Vec::new(), empty());
        let mut keep = |run: &mut Run| {
            let ended = std::mem::replace(run, empty());
            if ended.length > 0.0 {
                all.push(ended);
            }
        };
        for &[start, end] in line.array_windows() {
            let Some((one, other)) = cut(start, end, edges) else {
                keep(&mut run);
                continue;
            };
            let (first, last) = (
                (one.0 as f32, one.1 as f32),
                (other.0 as f32, other.1 as f32),
            );
            // A run that left the picture has ended there, so this begins another.
            if run.corners.is_empty() {
                run.corners.push(first);
            }
            let before = *run.corners.last().expect("a run begins with a corner");
            let step = (last.0 - before.0).hypot(last.1 - before.1);
            if step >= NEAR {
                run.corners.push(last);
                run.length += step;
            }
            if other != end {
                keep(&mut run);
            }
        }
        keep(&mut run);
        all
    }

    /// The place that lies so far along the run from its beginning.
    fn at(&self, far: f32) -> (f32, f32) {
        let mut left = far.max(0.0);
        for [from, to] in self.corners.array_windows() {
            let step = (to.0 - from.0).hypot(to.1 - from.1);
            if left <= step && step > 0.0 {
                let part = left / step;
                return (
                    from.0 + (to.0 - from.0) * part,
                    from.1 + (to.1 - from.1) * part,
                );
            }
            left -= step;
        }
        self.corners.last().copied().unwrap_or((0.0, 0.0))
    }

    /// Where the line begins that a text of this width stands on, and its direction, so that the middle of the text is
    /// this far along the run, its capitals have the run through their middle, and it reads from left to right. `None`
    /// when the run has too little on either side for the text, or bends too much there.
    fn line_for(&self, middle: f32, width: f32, capital: f32) -> Option<((f32, f32), (f32, f32))> {
        let half = width / 2.0 + capital / 2.0;
        if middle < half || self.length - middle < half {
            return None;
        }
        let (mut start, mut end) = (self.at(middle - width / 2.0), self.at(middle + width / 2.0));
        // Never upside down. Straight up, it reads from below.
        if end.0 < start.0 || (end.0 == start.0 && end.1 > start.1) {
            (start, end) = (end, start);
        }
        let (across, down) = (end.0 - start.0, end.1 - start.1);
        let straight = across.hypot(down);
        if straight < width * STRAIGHT {
            return None;
        }
        let direction = (across / straight, down / straight);
        let centre = (start.0 / 2.0 + end.0 / 2.0, start.1 / 2.0 + end.1 / 2.0);
        // Half the text back from its middle, and half its capitals below the line that it follows.
        let from = (
            centre.0 - direction.0 * width / 2.0 - direction.1 * capital / 2.0,
            centre.1 - direction.1 * width / 2.0 + direction.0 * capital / 2.0,
        );
        Some((from, direction))
    }
}

/// How far along a run its label is tried, as parts of its length: in the middle first, and where another label is, to
/// either side.
const PLACES: [f32; 3] = [0.5, 0.25, 0.75];

/// About how far apart, in pixels, the labels along one line are.
const APART: f32 = 300.0;

/// A line with its text, the height it stands for, and its points in pixels of a picture.
pub(crate) type Labelled = (String, f64, Vec<(f64, f64)>);

/// Labels along lines given in pixels of a picture of `area` in `width` by `height` pixels: as many along each as fit about
/// [`APART`] pixels apart, where it is long and straight enough, and none that would lie over another. Earlier lines come
/// first.
pub(crate) fn along_lines(
    lines: &[Labelled],
    label: &Label,
    area: Area,
    width: usize,
    height: usize,
) -> Labels {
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
    if !label.can_be_drawn() || width == 0 || height == 0 {
        return labels;
    }
    let tile = Tile::new(area, width, height, 0.0);
    let writer = Writer::new(label.size);
    let room = ROOM + label.edge_width() / 2.0;
    let mut taken = Taken::new(width, height);
    let most = most_in(width, height);
    for (number, (text, height, line)) in lines.iter().enumerate() {
        let written = writer.write(text);
        if written.width <= 0.0 {
            continue;
        }
        for run in Run::all(line, tile.size) {
            let count = (run.length / APART).floor().max(1.0) as usize;
            for index in 0..count {
                let middle = run.length * (index as f32 + 0.5) / count as f32;
                let Some((from, direction)) = run.line_for(middle, written.width, writer.capital)
                else {
                    continue;
                };
                let room_of = Room {
                    from,
                    direction,
                    width: written.width,
                    rise: writer.rise,
                    fall: writer.fall,
                    capital: writer.capital,
                    room,
                };
                let around = room_of.around();
                if !taken.is_in_picture(around) {
                    continue;
                }
                let squares = room_of.squares();
                if labels.placed.len() >= most || taken.is_taken(&squares) {
                    labels.left_out += 1;
                    continue;
                }
                taken.take(&squares);
                let pixel = run.at(middle);
                labels.with_unknown_letters += usize::from(written.missing > 0);
                labels.placed.push(PlacedLabel {
                    feature: number,
                    text: text.clone(),
                    at: tile.place((f64::from(pixel.0), f64::from(pixel.1))),
                    height: Some(*height),
                    direction,
                    from,
                    written: written.clone(),
                    around,
                });
            }
        }
    }
    labels
}

/// What a label takes of a picture, whichever way it is turned.
struct Room {
    from: (f32, f32),
    direction: (f32, f32),
    width: f32,
    rise: f32,
    fall: f32,
    capital: f32,
    /// What others stay away from it, in pixels.
    room: f32,
}

impl Room {
    fn is_level(&self) -> bool {
        self.direction == (1.0, 0.0)
    }

    /// The box around all of it: left, top, right and bottom.
    fn around(&self) -> [f32; 4] {
        let (from, direction) = (self.from, self.direction);
        let up = (direction.1, -direction.0);
        let corner = |along: f32, above: f32| {
            (
                from.0 + direction.0 * along + up.0 * above,
                from.1 + direction.1 * along + up.1 * above,
            )
        };
        let corners = [
            corner(0.0, self.rise),
            corner(self.width, self.rise),
            corner(0.0, -self.fall),
            corner(self.width, -self.fall),
        ];
        let low = |of: fn(&(f32, f32)) -> f32| corners.iter().map(of).fold(f32::INFINITY, f32::min);
        let high =
            |of: fn(&(f32, f32)) -> f32| corners.iter().map(of).fold(f32::NEG_INFINITY, f32::max);
        [
            low(|it| it.0) - self.room,
            low(|it| it.1) - self.room,
            high(|it| it.0) + self.room,
            high(|it| it.1) + self.room,
        ]
    }

    /// Boxes that together cover it. Level text is one box. Turned text is a row of small ones along it, since the box
    /// around all of it would keep others away from far more than it covers.
    fn squares(&self) -> Vec<[f32; 4]> {
        if self.is_level() {
            return vec![self.around()];
        }
        let (from, direction) = (self.from, self.direction);
        let up = (direction.1, -direction.0);
        // Around the middle of the letters, as far as most of them reach.
        let half = self.capital / 2.0 + self.room;
        let middle = self.capital / 2.0;
        let steps = (self.width / SQUARE as f32).ceil().max(1.0) as usize;
        (0..=steps)
            .map(|step| {
                let along = self.width * step as f32 / steps as f32;
                let centre = (
                    from.0 + direction.0 * along + up.0 * middle,
                    from.1 + direction.1 * along + up.1 * middle,
                );
                [
                    centre.0 - half,
                    centre.1 - half,
                    centre.0 + half,
                    centre.1 + half,
                ]
            })
            .collect()
    }
}

/// Which squares of a picture have a label over them. They lie in blocks of [`BLOCK`] by [`BLOCK`], and only those with a label
/// take memory, since all map tiles of a level are labelled as one picture, which can be very large.
struct Taken {
    across: usize,
    down: usize,
    blocks_across: usize,
    /// For each row of a block, a bit for each square.
    blocks: Vec<Option<Box<[u64; BLOCK]>>>,
}

const BLOCK: usize = 64;

impl Taken {
    fn new(width: usize, height: usize) -> Self {
        let (across, down) = (width.div_ceil(SQUARE), height.div_ceil(SQUARE));
        let blocks_across = across.div_ceil(BLOCK);
        Taken {
            across,
            down,
            blocks_across,
            blocks: vec![None; blocks_across * down.div_ceil(BLOCK)],
        }
    }

    /// The blocks that a row of squares from `left` up to `right` touches, by their place, and the bits of those squares in each.
    fn bits(
        &self,
        row: usize,
        left: usize,
        right: usize,
    ) -> impl Iterator<Item = (usize, u64)> + use<> {
        let first = row / BLOCK * self.blocks_across;
        (left / BLOCK..=(right - 1) / BLOCK).map(move |block| {
            let from = left.max(block * BLOCK) - block * BLOCK;
            let end = right.min((block + 1) * BLOCK) - block * BLOCK;
            (first + block, u64::MAX >> (BLOCK - (end - from)) << from)
        })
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

    /// Whether any of these boxes touches a square that is taken.
    fn is_taken(&self, boxes: &[[f32; 4]]) -> bool {
        boxes.iter().any(|around| {
            let Some([left, top, right, bottom]) = self.squares(*around) else {
                return false;
            };
            (top..bottom).any(|row| {
                self.bits(row, left, right).any(|(block, bits)| {
                    (self.blocks[block].as_ref()).is_some_and(|rows| rows[row % BLOCK] & bits != 0)
                })
            })
        })
    }

    fn take(&mut self, boxes: &[[f32; 4]]) {
        for around in boxes {
            if let Some([left, top, right, bottom]) = self.squares(*around) {
                for row in top..bottom {
                    for (block, bits) in self.bits(row, left, right) {
                        let rows = self.blocks[block].get_or_insert_with(|| Box::new([0; BLOCK]));
                        rows[row % BLOCK] |= bits;
                    }
                }
            }
        }
    }
}

impl Labels {
    pub fn is_empty(&self) -> bool {
        self.placed.is_empty()
    }

    /// The box around all of them in the picture: left, top, right and bottom. `None` without any.
    pub(crate) fn around(&self) -> Option<[f32; 4]> {
        let boxes = self.placed.iter().map(|label| label.around);
        boxes.reduce(|one, other| {
            [
                one[0].min(other[0]),
                one[1].min(other[1]),
                one[2].max(other[2]),
                one[3].max(other[3]),
            ]
        })
    }

    /// Draws the labels over `rows` rows of the picture they were placed in, from the row `top` on. `rgba` holds those
    /// rows in their whole width.
    pub fn print(&self, rgba: &mut [u8], top: usize, rows: usize) {
        self.print_part(rgba, (0, top as i64), self.width, rows);
    }

    /// The same over a part of the picture that begins at a column and a row of it and is `width` pixels wide. It can lie
    /// beside the picture, where labels reach beyond it.
    pub(crate) fn print_part(
        &self,
        rgba: &mut [u8],
        (left, top): (i64, i64),
        width: usize,
        rows: usize,
    ) {
        let rows = rows.min(rgba.len() / (width * 4));
        let (first, end) = (top as f32, (top + rows as i64) as f32);
        let (start, stop) = (left as f32, (left + width as i64) as f32);
        let edge = self.edge_width();
        let shown = |label: &&PlacedLabel| {
            let [left, top, right, bottom] = label.around;
            top - edge < end && bottom + edge > first && left - edge < stop && right + edge > start
        };
        let mut shown = self.placed.iter().filter(shown).peekable();
        if shown.peek().is_none() {
            return;
        }
        let shown: Vec<&PlacedLabel> = shown.collect();
        let mut canvas = Pixels::new(rgba, width, rows);
        self.draw_on(&mut canvas, &shown, (start, first));
    }

    /// Draws `shown` of them on a canvas whose top left corner is at `corner` of the picture they were placed in.
    pub(crate) fn draw_on(
        &self,
        canvas: &mut impl Canvas,
        shown: &[&PlacedLabel],
        corner: (f32, f32),
    ) {
        let writer = Writer::new(self.size);
        let place = |label: &PlacedLabel| (label.from.0 - corner.0, label.from.1 - corner.1);
        // All edges below all letters, so that the edge of one label never lies over the letters of another.
        for label in shown {
            let from = place(label);
            canvas.edges(
                &writer,
                &label.written,
                from,
                label.direction,
                self.edge_width(),
            );
        }
        canvas.lay(self.edge, 1.0);
        for label in shown {
            let from = place(label);
            let (written, direction) = (&label.written, label.direction);
            canvas.letters(&writer, written, &label.text, from, direction, WEIGHT);
        }
        canvas.lay(self.colour, 1.0);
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

/// Labels at pixels of a picture, each with its own look, and none over another: those of the 3D view, placed nearest first.
pub struct LabelsAt {
    pub placed: Vec<LabelAtPixel>,
    width: usize,
    height: usize,
    /// One for each size of letters.
    writers: Vec<(f32, Writer)>,
}

/// A label written at a pixel.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelAtPixel {
    pub text: String,
    /// The pixel it belongs to.
    pub at: (f32, f32),
    /// The top left corner of its line of text, and the width and height of that line, in pixels.
    pub corner: (f32, f32),
    pub size: (f32, f32),
    pub label: Label,
    written: Written,
    /// Where the line that the text stands on begins.
    from: (f32, f32),
    /// What it covers with its edge and the room around it: left, top, right and bottom.
    around: [f32; 4],
}

/// The rows of a picture that labels are printed over at a time.
const ROWS_AT_A_TIME: usize = 256;

impl LabelsAt {
    pub fn new(width: usize, height: usize) -> LabelsAt {
        LabelsAt {
            placed: Vec::new(),
            width,
            height,
            writers: Vec::new(),
        }
    }

    /// Writes `text` at the pixel `at`: to the right of a point that is `point` pixels wide, or around the pixel for other
    /// features. It is left out when it would lie over a label written before, its pixel is outside the picture, or its
    /// letters are too small or too large. Says whether it was written.
    pub fn add(&mut self, text: &str, label: &Label, at: (f32, f32), point: Option<f32>) -> bool {
        let is_inside = |value: f32, length: usize| value >= 0.0 && value < length as f32;
        if !(is_inside(at.0, self.width) && is_inside(at.1, self.height)) || !label.can_be_drawn() {
            return false;
        }
        let place = match self
            .writers
            .iter()
            .position(|(size, _)| *size == label.size)
        {
            Some(place) => place,
            None => {
                self.writers.push((label.size, Writer::new(label.size)));
                self.writers.len() - 1
            }
        };
        let writer = &self.writers[place].1;
        let written = writer.write(text);
        if written.width <= 0.0 {
            return false;
        }
        let size = (written.width, writer.rise + writer.fall);
        let left = match point {
            Some(point) => at.0 + point.max(0.0) / 2.0 + 3.0,
            None => at.0 - size.0 / 2.0,
        };
        let corner = (left.round(), (at.1 - size.1 / 2.0).round());
        let room = ROOM + label.edge_width() / 2.0;
        let around = [
            corner.0 - room,
            corner.1 - room,
            corner.0 + size.0 + room,
            corner.1 + size.1 + room,
        ];
        let overlaps = |other: &[f32; 4]| {
            around[0] < other[2]
                && other[0] < around[2]
                && around[1] < other[3]
                && other[1] < around[3]
        };
        if self.placed.iter().any(|placed| overlaps(&placed.around)) {
            return false;
        }
        self.placed.push(LabelAtPixel {
            text: text.to_owned(),
            at,
            corner,
            size,
            label: label.clone(),
            from: (corner.0, corner.1 + writer.rise.round()),
            written,
            around,
        });
        true
    }

    /// Draws the labels over a picture of the size they were placed in.
    pub fn print(&self, rgba: &mut [u8]) {
        let rows_of = |rows: usize| rows * self.width * 4;
        if self.placed.is_empty() || rgba.len() < rows_of(self.height) {
            return;
        }
        let mut ink = Ink::new(self.width, ROWS_AT_A_TIME.min(self.height));
        for top in (0..self.height).step_by(ROWS_AT_A_TIME) {
            let rows = ROWS_AT_A_TIME.min(self.height - top);
            if rows < ROWS_AT_A_TIME {
                ink = Ink::new(self.width, rows);
            }
            let strip = &mut rgba[rows_of(top)..rows_of(top + rows)];
            let (first, end) = (top as f32, (top + rows) as f32);
            // Labels lie apart with their edges, so each can be drawn whole, edge and letters, before the next.
            for placed in (self.placed.iter())
                .filter(|placed| placed.around[1] < end && placed.around[3] > first)
            {
                let Some((_, writer)) =
                    (self.writers.iter()).find(|(size, _)| *size == placed.label.size)
                else {
                    continue;
                };
                let from = (placed.from.0, placed.from.1 - first);
                let label = &placed.label;
                for (edge, colour) in [(label.edge_width(), label.edge()), (WEIGHT, label.colour)] {
                    writer.draw(&placed.written, &mut ink, from, (1.0, 0.0), edge);
                    ink.print(strip, colour);
                }
            }
        }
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
            ],
            &[
                (Some("well"), Some(7), Some(2.5)),
                (Some("field"), Some(-3), None),
            ],
        );
        let labels = features.labels(&by("name"), VIEW, 200, 100).unwrap();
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
        // Black letters with white around them, and nothing elsewhere: where the point is, and along the bottom.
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

    fn line(corners: &[(f64, f64)]) -> Shapes {
        vec![(ShapeKind::Line, vec![corners.to_vec()])]
    }

    #[test]
    fn the_label_of_a_line_runs_along_it_and_is_never_upside_down() {
        let named = |shapes: &[Shapes]| {
            let rows: Vec<Row> = vec![(Some("Mill Lane"), None, None); shapes.len()];
            placed(shapes, &rows)
        };
        let one = |corners: &[(f64, f64)], view: Area| {
            let labels = named(&[line(corners)]).labels(&by("name"), view, 200, 100);
            labels.unwrap().placed.pop()
        };
        let writer = Writer::new(13.0);
        let width = writer.write("Mill Lane").width;
        let close = |one: (f32, f32), other: (f32, f32)| {
            assert!(
                (one.0 - other.0).abs() < 0.01 && (one.1 - other.1).abs() < 0.01,
                "{one:?} {other:?}"
            );
        };

        // Level, with its middle on the middle of the line, and the line through the middle of its capitals.
        let level = one(&[(0.0, 50.0), (200.0, 50.0)], VIEW).unwrap();
        assert_eq!((level.at, level.direction), ((100.0, 50.0), (1.0, 0.0)));
        close(
            level.from,
            (100.0 - width / 2.0, 50.0 + writer.capital / 2.0),
        );
        // Drawn from east to west, the line has the same label, and not one that stands on its head.
        let back = one(&[(200.0, 50.0), (0.0, 50.0)], VIEW).unwrap();
        assert_eq!(back.direction, (1.0, 0.0));
        close(back.from, level.from);

        // Rising to the north-east, which is up and to the right in the picture, whichever way it was drawn.
        let slant = std::f32::consts::FRAC_1_SQRT_2;
        for corners in [[(60.0, 10.0), (140.0, 90.0)], [(140.0, 90.0), (60.0, 10.0)]] {
            let rising = one(&corners, VIEW).unwrap();
            close(rising.direction, (slant, -slant));
            assert_eq!(rising.at, (100.0, 50.0));
        }
        // Straight up or down, it reads from below.
        for corners in [
            [(100.0, 0.0), (100.0, 100.0)],
            [(100.0, 100.0), (100.0, 0.0)],
        ] {
            close(one(&corners, VIEW).unwrap().direction, (0.0, -1.0));
        }

        // Too short for its text, a line has none until it is looked at nearer.
        let short = [(100.0, 50.0), (130.0, 50.0)];
        assert!(one(&short, VIEW).is_none());
        let near = area(90.0, 40.0, 140.0, 65.0);
        assert_eq!(one(&short, near).unwrap().at, (115.0, 50.0));
        // One that turns back where the text would be has it a quarter along instead, where it is straight.
        let hairpin = [(20.0, 52.0), (180.0, 52.0), (180.0, 48.0), (20.0, 48.0)];
        let label = one(&hairpin, VIEW).unwrap();
        assert_eq!((label.at, label.direction), ((101.0, 52.0), (1.0, 0.0)));
        // And one that is straight nowhere for the length of its text has none.
        let zigzag: Vec<(f64, f64)> = (0..=20)
            .map(|step| (f64::from(step) * 10.0, 50.0 + f64::from(step % 2) * 10.0))
            .collect();
        assert!(one(&zigzag, VIEW).is_none());
        // A gentle bend is followed: the text runs between where it begins and where it ends on the line.
        let bend = [(40.0, 40.0), (100.0, 50.0), (160.0, 40.0)];
        let bent = one(&bend, VIEW).unwrap();
        assert_eq!(bent.direction, (1.0, 0.0));
        assert!(bent.from.1 > level.from.1 + 2.0);

        // Of a line that leaves the picture and comes back, the longest part in it has the label, in its middle.
        let away = [
            (0.0, 80.0),
            (40.0, 80.0),
            (40.0, 300.0),
            (60.0, 300.0),
            (60.0, 20.0),
            (200.0, 20.0),
        ];
        let label = one(&away, VIEW).unwrap();
        // That part comes down from the top edge for 80 pixels and goes on to the east for 140: its middle is 30 along.
        assert_eq!(label.at, (90.0, 20.0));
        // So it is where the line comes straight back in, with no corner outside between.
        let back = [
            (0.0, 80.0),
            (40.0, 80.0),
            (50.0, 300.0),
            (60.0, 20.0),
            (200.0, 20.0),
        ];
        let label = one(&back, VIEW).unwrap();
        let top: f64 = 60.0 - 10.0 * 80.0 / 280.0;
        let down = (60.0 - top).hypot(80.0);
        close(
            (label.at.0 as f32, label.at.1 as f32),
            ((60.0 + (down + 140.0) / 2.0 - down) as f32, 20.0),
        );
        // A line that ends on the edge and goes on outside has its label in the middle of what is in the picture.
        let on_edge = [
            (0.0, 50.0),
            (200.0, 50.0),
            (300.0, 400.0),
            (100.0, 400.0),
            (100.0, 90.0),
        ];
        assert_eq!(one(&on_edge, VIEW).unwrap().at, (100.0, 50.0));
        // Of the lines of one feature, the longest has the label.
        let lines = |lines: &[&[(f64, f64)]]| {
            let lines = lines.iter().map(|line| line.to_vec()).collect();
            let labels =
                named(&[vec![(ShapeKind::Line, lines)]]).labels(&by("name"), VIEW, 200, 100);
            labels.unwrap().placed.pop().unwrap().at
        };
        let (shorter, longer): (&[_], &[_]) = (
            &[(20.0, 30.0), (120.0, 30.0)],
            &[(20.0, 70.0), (180.0, 70.0)],
        );
        assert_eq!(lines(&[shorter, longer]), (100.0, 70.0));
        assert_eq!(lines(&[longer, shorter]), (100.0, 70.0));
        // And of a line that is longer than the picture, what the picture shows.
        let through = one(&[(-1000.0, 50.0), (5000.0, 50.0)], VIEW).unwrap();
        assert_eq!(through.at, (100.0, 50.0));
    }

    #[test]
    fn a_label_that_would_lie_outside_the_picture_is_not_one_that_was_left_out() {
        // To the right of a point at the right edge there is no picture.
        let features = placed(&[point(199.0, 50.0)], &[(Some("well"), None, None)]);
        let labels = features.labels(&by("name"), VIEW, 200, 100).unwrap();
        assert_eq!((labels.placed.len(), labels.left_out), (0, 0));
    }

    #[test]
    fn text_along_a_line_needs_the_line_under_all_of_it() {
        let run = Run {
            corners: vec![(10.0, 20.0), (110.0, 20.0)],
            length: 100.0,
        };
        // 60 wide with capitals of 10: its middle is no nearer than 35 to either end.
        let line = |middle: f32| run.line_for(middle, 60.0, 10.0);
        assert_eq!(line(35.0), Some(((15.0, 25.0), (1.0, 0.0))));
        assert_eq!(line(65.0), Some(((45.0, 25.0), (1.0, 0.0))));
        assert_eq!((line(34.5), line(65.5)), (None, None));
    }

    #[test]
    fn a_line_has_its_label_to_one_side_where_another_label_is_in_its_middle() {
        let rows: Vec<Row> = vec![(Some("Mill Lane"), None, None); 3];
        let across = [(0.0, 20.0), (400.0, 80.0)];
        let wide = area(0.0, 0.0, 400.0, 100.0);
        let shapes = [
            vec![(ShapeKind::Points, vec![vec![(190.0, 50.0)]])],
            line(&across),
            // The same line again: the middle and the first quarter are taken, and three quarters along is free.
            line(&across),
            // And once more, for which nothing is left.
            line(&across),
        ];
        let rows = [rows, vec![(Some("Mill Lane"), None, None)]].concat();
        let labels = placed(&shapes, &rows)
            .labels(&by("name"), wide, 400, 100)
            .unwrap();
        let places: Vec<(f64, f64)> = labels.placed.iter().map(|label| label.at).collect();
        assert_eq!(places, [(190.0, 50.0), (100.0, 35.0), (300.0, 65.0)]);
        assert_eq!(labels.left_out, 1);
        // So it has where the label of a point covers only the end of its own: text along a line takes what it covers.
        let beside = [point(212.0, 57.0), line(&across)];
        let labels = placed(&beside, &rows[..2])
            .labels(&by("name"), wide, 400, 100)
            .unwrap();
        let places: Vec<(f64, f64)> = labels.placed.iter().map(|label| label.at).collect();
        assert_eq!(places, [(212.0, 57.0), (100.0, 35.0)]);
        // Alone, it has its label in the middle.
        let alone = placed(&shapes[1..2], &rows[..1]).labels(&by("name"), wide, 400, 100);
        assert_eq!(alone.unwrap().placed[0].at, (200.0, 50.0));
    }

    #[test]
    fn turned_labels_take_the_room_they_cover_and_no_more() {
        // Two lines side by side, 30 pixels apart: the boxes around their labels overlap, and the labels do not.
        let rows: Vec<Row> = vec![(Some("Mill Lane"), None, None); 3];
        let lines = [
            line(&[(20.0, 0.0), (120.0, 100.0)]),
            line(&[(62.0, 0.0), (162.0, 100.0)]),
            // This one crosses the first where its label is.
            line(&[(20.0, 100.0), (120.0, 0.0)]),
        ];
        let features = placed(&lines, &rows);
        let labels = features.labels(&by("name"), VIEW, 200, 100).unwrap();
        let shown: Vec<usize> = labels.placed.iter().map(|label| label.feature).collect();
        assert_eq!((shown, labels.left_out), (vec![0, 1], 1));
        let (one, other) = (labels.placed[0].around, labels.placed[1].around);
        assert!(one[2] > other[0] && one[3] > other[1], "{one:?} {other:?}");

        // The letters lie along the line: on it they are found, and beside it there are none.
        let picture = labels.picture();
        let alpha = |x: usize, y: usize| picture.rgba[(y * 200 + x) * 4 + 3];
        let on_line = (56..84).filter(|&x| alpha(x, 100 - (x - 20)) > 0).count();
        assert!(on_line > 24, "{on_line}");
        let beside = (45..95)
            .filter(|&x| alpha(x + 14, 100 - (x - 20) + 14) > 0)
            .count();
        assert_eq!(beside, 0);
        let label = &labels.placed[0];
        assert!(
            label.around[0] < 55.0 && label.around[2] > 85.0,
            "{:?}",
            label.around
        );
        // It rises to the right, so the end of the text is the highest of it.
        let half = Writer::new(13.0).write("Mill Lane").width / 2.0;
        let top = 50.0 - half * std::f32::consts::FRAC_1_SQRT_2;
        assert!(
            label.around[1] < top && label.around[3] > 100.0 - top,
            "{:?}",
            label.around
        );
        // A turned label is drawn in strips as in the whole picture.
        let mut strips = vec![0; 200 * 100 * 4];
        for (index, strip) in strips.chunks_mut(200 * 4 * 9).enumerate() {
            labels.print(strip, index * 9, 9);
        }
        let furthest = (strips.iter().zip(&picture.rgba)).map(|(one, other)| one.abs_diff(*other));
        assert!(furthest.max() <= Some(1));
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
        // On a screen with small pixels a label has more of them than a style may ask for, and is drawn all the same.
        let features = placed(&[point(20.0, 50.0)], &[(Some("well"), None, None)]);
        let count = |size: f32| {
            let style = VectorStyle {
                label: Some(Label {
                    size,
                    ..Label::new(Quantity::Column("name".into()))
                }),
                ..VectorStyle::nth(0)
            };
            features
                .labels(&style, area(0.0, 0.0, 2000.0, 1000.0), 2000, 1000)
                .unwrap()
                .placed
                .len()
        };
        assert_eq!([13.0, 200.0, 800.0].map(count), [1, 1, 1]);
        assert_eq!(
            [0.5, 801.0, f32::NAN, f32::INFINITY].map(count),
            [0, 0, 0, 0]
        );
        assert_eq!(label(13.0, [0, 0, 120]).edge(), [255; 3]);
        assert_eq!(label(13.0, [255, 255, 0]).edge(), [0; 3]);
    }

    #[test]
    fn labels_at_pixels_go_beside_points_and_around_other_places_and_never_over_another() {
        let label = Label::new(Quantity::Height);
        let mut labels = LabelsAt::new(300, 200);
        assert!(labels.add("Summit", &label, (100.0, 50.0), Some(8.0)));
        let summit = labels.placed[0].clone();
        // To the right of the point, with room for half of it and 3 pixels, and its middle at the height of the point.
        assert_eq!(summit.corner.0, 107.0);
        assert!(
            (summit.corner.1 + summit.size.1 / 2.0 - 50.0).abs() <= 0.5,
            "{summit:?}"
        );
        assert!(summit.size.0 > 30.0 && summit.size.1 > 10.0, "{summit:?}");
        assert!(labels.add("Lake", &label, (200.0, 150.0), None));
        let lake = &labels.placed[1];
        assert!(
            (lake.corner.0 + lake.size.0 / 2.0 - 200.0).abs() <= 0.5,
            "{lake:?}"
        );
        // Over the first one, or too near it for its edge; outside the picture.
        assert!(!labels.add("Ridge", &label, (110.0, 52.0), None));
        assert!(!labels.add(
            "Ridge",
            &label,
            (100.0, 50.0 + summit.size.1 + 2.0),
            Some(8.0)
        ));
        assert!(!labels.add("Ridge", &label, (-1.0, 50.0), None));
        assert!(!labels.add("Ridge", &label, (100.0, 200.0), None));
        // Below it with room to spare, and larger.
        let large = Label {
            size: 26.0,
            ..label
        };
        assert!(labels.add("Ridge", &large, (100.0, 120.0), Some(8.0)));
        assert!(labels.placed[2].size.1 > summit.size.1 * 1.8);
        assert_eq!(labels.placed.len(), 3);
    }

    #[test]
    fn labels_at_pixels_are_printed_in_their_colours_and_alike_wherever_they_lie() {
        let label = Label {
            colour: [200, 30, 30],
            ..Label::new(Quantity::Height)
        };
        // One across the rows where printing goes on to the next ones, and the same higher up.
        let (width, height) = (200, 400);
        let mut labels = LabelsAt::new(width, height);
        assert!(labels.add("Hill 42", &label, (60.0, ROWS_AT_A_TIME as f32), None));
        assert!(labels.add("Hill 42", &label, (60.0, 100.0), None));
        let mut rgba = vec![0; width * height * 4];
        labels.print(&mut rgba);
        let (low, upper) = (&labels.placed[0], &labels.placed[1]);
        let shift = (low.corner.1 - upper.corner.1) as usize;
        let pixel = |row: usize, column: usize| -> [u8; 4] {
            rgba[(row * width + column) * 4..][..4].try_into().unwrap()
        };
        let (mut letters, mut edges) = (0, 0);
        for row in 60..160 {
            for column in 0..width {
                assert_eq!(
                    pixel(row, column),
                    pixel(row + shift, column),
                    "{row} {column}"
                );
                let [red, green, blue, alpha] = pixel(row, column);
                letters += usize::from(alpha == 255 && red > 150 && green < 90 && blue < 90);
                edges += usize::from(alpha == 255 && red.min(green).min(blue) > 230);
            }
        }
        assert!(letters > 20 && edges > 20, "{letters} {edges}");
        // Nothing beyond the label and its edge.
        assert!((0..width).all(|column| pixel(30, column)[3] == 0 && pixel(399, column)[3] == 0));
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
    #[test]
    #[ignore]
    fn look_at_labels_of_lines() {
        let wave = |from: f64, height: f64, waves: f64| -> Vec<(f64, f64)> {
            (0..=120)
                .map(|step| {
                    let x = step as f64 * 5.0;
                    (
                        x,
                        from + height * (x / 600.0 * waves * std::f64::consts::TAU).sin(),
                    )
                })
                .collect()
        };
        let lines = vec![
            vec![(20.0, 380.0), (580.0, 380.0)],
            vec![(580.0, 20.0), (20.0, 340.0)],
            vec![(40.0, 20.0), (40.0, 360.0)],
            wave(200.0, 60.0, 1.0),
            wave(80.0, 25.0, 3.0),
            vec![(300.0, 300.0), (330.0, 310.0)],
            vec![(100.0, 20.0), (560.0, 60.0), (560.0, 200.0), (420.0, 330.0)],
        ];
        let names = [
            "High Street",
            "Mill Lane",
            "Fence",
            "River Wend",
            "Old winding road",
            "Too short for this",
            "Ring Road East",
        ];
        let shapes: Vec<crate::features::Shapes> = lines
            .into_iter()
            .map(|line| vec![(ShapeKind::Line, vec![line])])
            .collect();
        let rows: Vec<_> = names.iter().map(|name| (Some(*name), None, None)).collect();
        let mut features = Features::from_shapes(None, &shapes);
        features.set_columns_for_tests(&rows);
        let placed = PlacedFeatures::new(Arc::new(features), None, None).unwrap();
        let view = Area {
            west: 0.0,
            south: 0.0,
            east: 600.0,
            north: 400.0,
        };
        let style = VectorStyle {
            label: Some(Label::new(Quantity::Column("name".into()))),
            ..VectorStyle::nth(0)
        };
        let mut rgba: Vec<u8> = [225, 230, 215, 255].repeat(600 * 400);
        let drawn = placed.draw(&style, view, 600, 400).unwrap();
        for (below, above) in rgba.chunks_mut(4).zip(drawn.rgba.chunks(4)) {
            if above[3] > 0 {
                below.copy_from_slice(above);
            }
        }
        placed
            .labels(&style, view, 600, 400)
            .unwrap()
            .print(&mut rgba, 0, 400);
        let mut big = vec![0u8; 1200 * 800 * 4];
        for y in 0..800 {
            for x in 0..1200 {
                let s = ((y / 2) * 600 + x / 2) * 4;
                let d = (y * 1200 + x) * 4;
                big[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
            }
        }
        let picture = Picture {
            width: 1200,
            height: 800,
            rgba: big,
        };
        let to = std::env::var("LOOK").unwrap();
        picture
            .save_png(std::path::Path::new(&to), &[], true)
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
