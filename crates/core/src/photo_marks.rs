//! What is drawn on a photo of a finding: arrows, circles, text, and rectangles that hide what nobody else is to see. The
//! marks are kept in a file beside the photo, which is never changed, and are put onto its pixels whenever it is shown.
//! Places are fractions of the upright picture, from its top left corner, so that they hold at any size.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ink::Ink;
use crate::new_file::NewFile;
use crate::photos::{photo_facts, photo_picture};
use crate::picture::{Picture, lossy_with};
use crate::text::Writer;

/// What the name of the file of marks adds to that of its photo.
pub const MARKS_SUFFIX: &str = ".marks";

/// The most marks on one photo, and the most characters of one text.
pub const MOST_MARKS: usize = 200;
pub const MOST_MARK_TEXT: usize = 200;

/// Raised when an older program could not read the file any more.
const VERSION: u32 = 1;

/// A file of marks is small: more than this is not one.
const LARGEST_FILE: u64 = 1024 * 1024;

/// How good the JPEG of a marked photo is, from 1 to 100.
const QUALITY: u8 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarkKind {
    /// From its tail to its tip.
    Arrow,
    /// The circle or oval that fills the box between two corners.
    Circle,
    /// A line of text whose top left corner is the first place.
    Text,
    /// The box between two corners, as large squares of one colour each.
    Blur,
}

impl MarkKind {
    pub const ALL: [MarkKind; 4] = [
        MarkKind::Arrow,
        MarkKind::Circle,
        MarkKind::Text,
        MarkKind::Blur,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MarkKind::Arrow => "arrow",
            MarkKind::Circle => "circle",
            MarkKind::Text => "text",
            MarkKind::Blur => "blur",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        MarkKind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarkColour {
    #[default]
    Red,
    Yellow,
    White,
    Black,
}

impl MarkColour {
    pub const ALL: [MarkColour; 4] = [
        MarkColour::Red,
        MarkColour::Yellow,
        MarkColour::White,
        MarkColour::Black,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MarkColour::Red => "red",
            MarkColour::Yellow => "yellow",
            MarkColour::White => "white",
            MarkColour::Black => "black",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        (MarkColour::ALL.into_iter()).find(|colour| colour.name() == name)
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            MarkColour::Red => [226, 32, 32],
            MarkColour::Yellow => [255, 214, 0],
            MarkColour::White => [255, 255, 255],
            MarkColour::Black => [0, 0, 0],
        }
    }

    /// What it is read against on any ground.
    fn edge(self) -> [u8; 3] {
        match self {
            MarkColour::Black => [255, 255, 255],
            _ => [0, 0, 0],
        }
    }
}

/// One mark on a photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhotoMark {
    pub kind: MarkKind,
    /// Across and down, each from 0 to 1 of the upright picture.
    pub from: (f64, f64),
    /// The other end or corner. A text has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<(f64, f64)>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// A blur has none.
    #[serde(default)]
    pub colour: MarkColour,
}

impl PhotoMark {
    fn end(&self) -> (f64, f64) {
        self.to.unwrap_or(self.from)
    }
}

#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    marks: Vec<PhotoMark>,
}

/// The file that holds the marks of a photo, beside it: `crack.jpg.marks` for `crack.jpg`.
///
/// It goes by the name that the photo really has: a short name of Windows, or other capitals, lead to the same photo, and
/// must lead to the same marks, since they can hide something.
pub fn marks_file(photo: &Path) -> PathBuf {
    let real = fs::canonicalize(photo).ok();
    let real = real.as_deref().and_then(Path::file_name);
    let mut name = real.or(photo.file_name()).unwrap_or_default().to_owned();
    name.push(MARKS_SUFFIX);
    photo.with_file_name(name)
}

/// Marks as they are kept: inside the picture, and no more than a photo can hold.
fn checked(marks: &[PhotoMark]) -> Result<Vec<PhotoMark>> {
    if marks.len() > MOST_MARKS {
        return Err(Error::new(format!(
            "a photo has at most {MOST_MARKS} marks"
        )));
    }
    let inside = |(across, down): (f64, f64)| {
        let is_number = across.is_finite() && down.is_finite();
        is_number
            .then(|| (across.clamp(0.0, 1.0), down.clamp(0.0, 1.0)))
            .ok_or_else(|| Error::new("the place of a mark is no number"))
    };
    let mut kept = Vec::with_capacity(marks.len());
    for mark in marks {
        let from = inside(mark.from)?;
        let (to, words) = match mark.kind {
            MarkKind::Text => {
                let words: String = (mark.words.trim().chars())
                    .map(|it| if it.is_control() { ' ' } else { it })
                    .collect();
                if words.is_empty() {
                    return Err(Error::new("a text on a photo needs words"));
                }
                if words.chars().count() > MOST_MARK_TEXT {
                    return Err(Error::new(format!(
                        "a text on a photo has at most {MOST_MARK_TEXT} characters"
                    )));
                }
                (None, words)
            }
            kind => {
                let Some(to) = mark.to else {
                    return Err(Error::new(format!(
                        "{} on a photo needs two places",
                        match kind {
                            MarkKind::Arrow => "an arrow",
                            MarkKind::Circle => "a circle",
                            _ => "a blur",
                        }
                    )));
                };
                (Some(inside(to)?), String::new())
            }
        };
        kept.push(PhotoMark {
            kind: mark.kind,
            from,
            to,
            words,
            colour: match mark.kind {
                MarkKind::Blur => MarkColour::default(),
                _ => mark.colour,
            },
        });
    }
    Ok(kept)
}

/// The marks of a photo, in the order they were drawn. A photo without a file of marks has none.
pub fn photo_marks(photo: &Path) -> Result<Vec<PhotoMark>> {
    let file = marks_file(photo);
    let read = || -> Result<Vec<PhotoMark>> {
        let mut text = String::new();
        let opened = match File::open(&file) {
            Ok(opened) => opened,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(Error::new(error.to_string())),
        };
        (opened.take(LARGEST_FILE + 1).read_to_string(&mut text))
            .map_err(|error| Error::new(error.to_string()))?;
        if text.len() as u64 > LARGEST_FILE {
            return Err(Error::new("it is too large to be a file of marks"));
        }
        // The version first, so that a newer file is said to be one, whatever else it holds.
        let version = serde_json::from_str::<serde_json::Value>(&text)
            .map_err(|error| Error::new(format!("it is damaged: {error}")))?
            .get("version")
            .and_then(serde_json::Value::as_u64);
        if version.is_some_and(|version| version > u64::from(VERSION)) {
            return Err(Error::new(
                "it was written by a newer Geotiffy than this one",
            ));
        }
        let kept: Kept = serde_json::from_str(&text)
            .map_err(|error| Error::new(format!("it is damaged: {error}")))?;
        checked(&kept.marks)
    };
    read().map_err(|error| error.context(format_args!("cannot read the marks {}", file.display())))
}

/// Keeps the marks of a photo in the file beside it, in place of those it had. Without marks, the file goes.
pub fn keep_marks(photo: &Path, marks: &[PhotoMark]) -> Result<()> {
    let file = marks_file(photo);
    let keep = || -> Result<()> {
        let marks = checked(marks)?;
        if !photo.is_file() {
            return Err(Error::new(format!(
                "the photo {} is not there",
                photo.display()
            )));
        }
        if marks.is_empty() {
            return match fs::remove_file(&file) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    Err(Error::new(error.to_string()))
                }
                _ => Ok(()),
            };
        }
        let kept = Kept {
            version: VERSION,
            marks,
        };
        let text = serde_json::to_string_pretty(&kept).expect("marks are plain values");
        let new = NewFile::create(&file, &[photo], true)?;
        File::create_new(new.path())
            .and_then(|mut file| {
                file.write_all(text.as_bytes())?;
                file.write_all(b"\n")
            })
            .map_err(|error| Error::new(error.to_string()))?;
        new.finish()
    };
    keep().map_err(|error| error.context(format_args!("cannot keep the marks {}", file.display())))
}

/// The side of the smallest square of a blur, in pixels: large against the picture.
fn least_side(longest: usize) -> usize {
    longest.div_ceil(40).max(1)
}

/// The side of the squares of a blur, in pixels: large against the picture, and against the box, so that at most three
/// of them lie across its shorter side. A line of letters in the box is then no higher than three squares and each letter
/// no wider than two, which nobody reads.
fn square_side(longest: usize, width: usize, height: usize) -> usize {
    least_side(longest).max(width.min(height).div_ceil(3))
}

/// Hides a box of the picture: every square of it becomes the mean of its pixels, so that what was there cannot be
/// worked out from what is left.
fn blur(picture: &mut Picture, from: (f64, f64), to: (f64, f64)) {
    let (width, height) = (picture.width, picture.height);
    if width == 0 || height == 0 {
        return;
    }
    // Outwards to whole pixels: rather a pixel more is hidden than one less. A box smaller than one square hides
    // nothing, since the mean of a pixel is the pixel, so it grows to one around its middle.
    let least = least_side(width.max(height));
    let edges = |one: f64, other: f64, size: usize| {
        let first = ((one.min(other) * size as f64).floor() as usize).min(size - 1);
        let end = ((one.max(other) * size as f64).ceil() as usize).clamp(first + 1, size);
        let least = least.min(size);
        match end - first < least {
            true => {
                let first = ((first + end) / 2)
                    .saturating_sub(least / 2)
                    .min(size - least);
                (first, first + least)
            }
            false => (first, end),
        }
    };
    let (left, right) = edges(from.0, to.0, width);
    let (top, bottom) = edges(from.1, to.1, height);
    let side = square_side(width.max(height), right - left, bottom - top);
    // Whole squares only: what is left over is shared among them, since a strip one pixel wide at the edge would be
    // nearly what was there.
    let parts = |first: usize, end: usize| {
        let (length, count) = (end - first, ((end - first) / side).max(1));
        (0..count)
            .map(move |part| first + length * part / count..first + length * (part + 1) / count)
    };
    for rows in parts(top, bottom) {
        for columns in parts(left, right) {
            let mut sums = [0_u64; 4];
            for row in rows.clone() {
                let pixels =
                    &picture.rgba[(row * width + columns.start) * 4..][..columns.len() * 4];
                for pixel in pixels.as_chunks::<4>().0 {
                    for (sum, part) in sums.iter_mut().zip(pixel) {
                        *sum += u64::from(*part);
                    }
                }
            }
            let count = (rows.len() * columns.len()) as u64;
            let mean = sums.map(|sum| ((sum + count / 2) / count) as u8);
            for row in rows.clone() {
                let pixels =
                    &mut picture.rgba[(row * width + columns.start) * 4..][..columns.len() * 4];
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    *pixel = mean;
                }
            }
        }
    }
}

/// Which marks are put onto a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    All,
    /// Only what hides: for a copy that leaves the computer while the rest stays changeable.
    Blurs,
}

/// Puts marks onto a picture of their photo, of any size. What hides comes first, so that nothing drawn is hidden by it.
pub fn draw_marks(picture: &mut Picture, marks: &[PhotoMark], which: Which) {
    let (width, height) = (picture.width, picture.height);
    if width == 0 || height == 0 {
        return;
    }
    for mark in marks.iter().filter(|mark| mark.kind == MarkKind::Blur) {
        blur(picture, mark.from, mark.end());
    }
    if which == Which::Blurs {
        return;
    }
    let longest = width.max(height) as f32;
    let line = (longest / 250.0).max(1.5);
    let edge = (line * 0.5).max(1.0);
    let place =
        |(across, down): (f64, f64)| (across as f32 * width as f32, down as f32 * height as f32);
    let mut ink = Ink::new(width, height);
    for mark in marks {
        let (from, to) = (place(mark.from), place(mark.end()));
        // First what it is read against, a little wider, then the mark itself.
        for (colour, wider) in [(mark.colour.edge(), edge), (mark.colour.rgb(), 0.0)] {
            match mark.kind {
                MarkKind::Blur => continue,
                MarkKind::Arrow => arrow(&mut ink, from, to, line, wider),
                MarkKind::Circle => circle(&mut ink, from, to, line + wider * 2.0),
                MarkKind::Text => text(&mut ink, &mark.words, from, (width, height), wider),
            }
            ink.print(&mut picture.rgba, colour);
        }
    }
}

fn arrow(ink: &mut Ink, from: (f32, f32), to: (f32, f32), line: f32, wider: f32) {
    let (across, down) = (to.0 - from.0, to.1 - from.1);
    let length = across.hypot(down);
    if length < 0.5 {
        ink.line(to, to, line * 2.0 + wider * 2.0);
        return;
    }
    let along = (across / length, down / length);
    let head = (line * 7.0).min(length * 0.6);
    let half = head * 0.5;
    // Where the head begins, which is where the shaft ends: its round end would else stand out at the tip.
    let neck = (to.0 - along.0 * head, to.1 - along.1 * head);
    let corners = [
        to,
        (neck.0 - along.1 * half, neck.1 + along.0 * half),
        (neck.0 + along.1 * half, neck.1 - along.0 * half),
    ];
    ink.line(from, neck, line + wider * 2.0);
    for (at, corner) in corners.iter().enumerate() {
        let next = corners[(at + 1) % 3];
        ink.side(*corner, next);
        if wider > 0.0 {
            ink.line(*corner, next, wider * 2.0);
        }
    }
    ink.fill(1.0);
}

fn circle(ink: &mut Ink, from: (f32, f32), to: (f32, f32), line: f32) {
    let middle = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    let radius = ((to.0 - from.0).abs() / 2.0, (to.1 - from.1).abs() / 2.0);
    // Pieces short enough to look round at any size.
    let pieces = ((radius.0.max(radius.1) * 0.5) as usize).clamp(24, 360);
    let at = |piece: usize| {
        let angle = piece as f32 / pieces as f32 * std::f32::consts::TAU;
        (
            middle.0 + radius.0 * angle.cos(),
            middle.1 + radius.1 * angle.sin(),
        )
    };
    for piece in 0..pieces {
        ink.line(at(piece), at(piece + 1), line);
    }
}

/// Text with its top left corner at a place. Words that would leave the picture on the right go on in a line below,
/// a word wider than the picture makes all of it smaller, and text put too near the right or the bottom begins further
/// left or up: all of it is seen.
fn text(ink: &mut Ink, words: &str, from: (f32, f32), (width, height): (usize, usize), wider: f32) {
    let (width, height) = (width as f32, height as f32);
    let margin = width.max(height) / 200.0;
    let room = (width - margin * 2.0).max(1.0);
    let mut writer = Writer::new((width.max(height) / 28.0).max(10.0));
    let widest = (words.split(' ').map(|word| writer.write(word).width)).fold(0.0, f32::max);
    if widest > room {
        writer = Writer::new((writer.size() * room / widest).max(1.0));
    }
    let mut lines: Vec<String> = Vec::new();
    for word in words.split(' ') {
        let longer = lines.last().map(|line| format!("{line} {word}"));
        match longer.filter(|longer| writer.write(longer).width <= room) {
            Some(longer) => *lines.last_mut().expect("it was longer than one") = longer,
            None => lines.push(word.to_owned()),
        }
    }
    let written: Vec<_> = lines.iter().map(|line| writer.write(line)).collect();
    let widest = written.iter().map(|line| line.width).fold(0.0, f32::max);
    let step = writer.size() * 1.2;
    let high = step * (written.len() - 1) as f32 + writer.rise + writer.fall;
    let left = from.0.min(width - margin - widest).max(margin);
    let top = from.1.min(height - margin - high).max(margin);
    // The letters of the font are thin: a line around each makes them strong enough to read on a photo.
    let strong = writer.size() / 14.0;
    let around = strong + wider * 2.0;
    for (at, line) in written.iter().enumerate() {
        let stands = top + writer.rise + step * at as f32;
        writer.draw(line, ink, (left, stands), (1.0, 0.0), around);
    }
}

/// A photo as a picture to look at, as [`photo_picture`] gives it, with its marks on it.
pub fn marked_picture(photo: &Path, longest: usize) -> Result<Picture> {
    let marks = photo_marks(photo)?;
    let mut picture = photo_picture(photo, longest)?;
    draw_marks(&mut picture, &marks, Which::All);
    Ok(picture)
}

/// The colours of a picture without its opacity, which a JPEG has none of: what is see-through is white.
pub(crate) fn on_white(picture: &Picture) -> Vec<u8> {
    (picture.rgba.as_chunks::<4>().0.iter())
        .flat_map(|[red, green, blue, opacity]| {
            let opacity = u32::from(*opacity);
            [red, green, blue]
                .map(|it| ((u32::from(*it) * opacity + 255 * (255 - opacity)) / 255) as u8)
        })
        .collect()
}

fn is_png(file: &Path) -> bool {
    (file.extension().and_then(|it| it.to_str())).is_some_and(|it| it.eq_ignore_ascii_case("png"))
}

/// A picture as the bytes of a file of the kind that a name says: a PNG, or else a JPEG with what is `said` in it.
fn encoded(picture: &Picture, name: &Path, said: &[(String, String)]) -> Result<Vec<u8>> {
    if is_png(name) {
        let mut bytes = Vec::new();
        (picture.write_small_png(&mut bytes)).map_err(|error| Error::new(error.to_string()))?;
        return Ok(bytes);
    }
    let size = (picture.width, picture.height);
    lossy_with("JPEG", &on_white(picture), 3, size, QUALITY, said)
}

/// Saves a photo with its marks on it as a picture of its own, a JPEG or, when the name ends in `.png`, a PNG. It holds
/// pixels and nothing else: not where the photo was taken, nor when or with what.
pub fn save_marked(photo: &Path, result: &Path, longest: usize, overwrite: bool) -> Result<()> {
    let picture = marked_picture(photo, longest)?;
    let bytes = encoded(&picture, result, &[])?;
    let save = || -> Result<()> {
        let new = NewFile::create(result, &[photo, &marks_file(photo)], overwrite)?;
        File::create_new(new.path())
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|error| Error::new(error.to_string()))?;
        new.finish()
    };
    save().map_err(|error| error.context(format_args!("cannot save {}", result.display())))
}

/// Degrees as EXIF holds them: whole degrees, whole minutes, and seconds.
fn in_parts(degrees: f64) -> String {
    let degrees = degrees.abs();
    let minutes = degrees.fract() * 60.0;
    format!(
        "({}) ({}) ({:.4})",
        degrees.trunc(),
        minutes.trunc(),
        minutes.fract() * 60.0
    )
}

/// A photo for somebody else, when it has something to hide.
pub(crate) struct Hidden {
    /// The photo with what hides in its pixels, as a file of its own kind. It says where, when and in which direction
    /// it was taken, and nothing else.
    pub(crate) photo: Vec<u8>,
    /// The file of the marks that stay changeable, when there are any.
    pub(crate) marks: Option<Vec<u8>>,
}

/// A photo as it leaves the computer when something on it is hidden, or nothing when it hides nothing and goes as it is.
pub(crate) fn hidden(photo: &Path, longest: usize) -> Result<Option<Hidden>> {
    let marks = photo_marks(photo)?;
    if !marks.iter().any(|mark| mark.kind == MarkKind::Blur) {
        return Ok(None);
    }
    let facts = photo_facts(photo)?;
    let mut picture = photo_picture(photo, longest)?;
    draw_marks(&mut picture, &marks, Which::Blurs);
    let mut said = Vec::new();
    let mut say = |name: &str, value: String| said.push((format!("EXIF_{name}"), value));
    if let Some((longitude, latitude)) = facts.place {
        say(
            "GPSLatitudeRef",
            if latitude < 0.0 { "S" } else { "N" }.into(),
        );
        say("GPSLatitude", in_parts(latitude));
        say(
            "GPSLongitudeRef",
            if longitude < 0.0 { "W" } else { "E" }.into(),
        );
        say("GPSLongitude", in_parts(longitude));
    }
    if let Some(direction) = facts.direction {
        say("GPSImgDirectionRef", "T".into());
        say("GPSImgDirection", format!("({direction:.2})"));
    }
    if let Some((day, time)) = facts.taken.split_once(' ') {
        say(
            "DateTimeOriginal",
            format!("{} {time}", day.replace('-', ":")),
        );
    }
    let others: Vec<PhotoMark> = (marks.into_iter())
        .filter(|mark| mark.kind != MarkKind::Blur)
        .collect();
    let kept = Kept {
        version: VERSION,
        marks: others,
    };
    Ok(Some(Hidden {
        photo: encoded(&picture, photo, &said)?,
        marks: (!kept.marks.is_empty()).then(|| {
            let mut text = serde_json::to_string_pretty(&kept).expect("marks are plain values");
            text.push('\n');
            text.into_bytes()
        }),
    }))
}
