//! Text with a point in each line, easting, northing and value, when the points are the middles of the pixels of a grid. They can
//! come in any order, and leave some out. The text is read twice: once to find the grid, and then the parts that are asked for.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, thread};

use gdal::spatial_ref::SpatialRef;

use crate::compute::join_all;
use crate::error::{Error, Result};
use crate::features::{DecimalMark, PointTable, Separator};

use super::MOST_DECODED;
use super::georeference::tags;
use super::picture::{Colours, Numbers, Picture, Rect, Source};
use super::tiff::{Field, Order, ReadAt};
use super::units::{Attempt, Failure};

/// The text that is read at once, and the longest line that can be in it.
const PIECE: u64 = 1024 * 1024;
const LONGEST_LINE: u64 = 4096;
/// The most columns or rows of a grid.
const MOST_PLACES: usize = 1_000_000;
/// How far from its place on the grid a point may lie, in pixels, since coordinates are often rounded.
const TOLERANCE: f64 = 0.05;
/// The least of a grid that has to be there: points anywhere can be made to fit one that is fine enough.
const LEAST_FILLED: f64 = 0.01;
/// About how many pixels are read at once.
const PIXELS_AT_ONCE: usize = 1024 * 1024;
/// Numbers with more digits than this lose some in 32 bits.
const DIGITS_OF_FLOAT32: usize = 7;

/// Whether the name ends as those of such files do.
pub(super) fn is_named_so(path: &Path) -> bool {
    (path.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("xyz"))
}

/// How a line is read. Columns are counted from 0.
struct Lines {
    separator: Separator,
    decimal: DecimalMark,
    /// Those of the easting, the northing and the value.
    columns: [usize; 3],
}

/// The number, and how many digits it is written with.
fn number(field: &[u8], decimal: DecimalMark) -> Option<(f64, usize)> {
    let mut text = [0; 48];
    let text = text.get_mut(..field.len())?;
    text.copy_from_slice(field);
    if decimal == DecimalMark::Comma {
        for byte in text.iter_mut() {
            match byte {
                b',' => *byte = b'.',
                b'.' => return None,
                _ => {}
            }
        }
    }
    let number: f64 = std::str::from_utf8(text).ok()?.parse().ok()?;
    let mantissa = text.iter().take_while(|byte| !matches!(byte, b'e' | b'E'));
    let digits = mantissa
        .filter(|byte| byte.is_ascii_digit())
        .skip_while(|&&byte| byte == b'0')
        .count();
    Some((number, digits))
}

/// A point of a line: its place, and its value with the number of its digits. The value is not a number where none is known.
type Point = (f64, f64, f64, usize);

impl Lines {
    /// Finds out from the start of the file.
    fn of(start: &[u8], is_whole: bool) -> Result<Lines> {
        let text = String::from_utf8_lossy(start);
        // The last line can be cut off.
        let end = match is_whole {
            true => text.len(),
            false => text.rfind('\n').unwrap_or(text.len()),
        };
        let lines: Vec<&str> = (text[..end].lines())
            .filter(|line| !line.starts_with('#'))
            .collect();
        let guess = PointTable::of_text(lines.join("\n")).guess(None, None);
        let is_other = |taken: &[usize]| {
            let taken = taken.to_owned();
            (0..guess.names.len()).find(move |column| !taken.contains(column))
        };
        // Without a header that says otherwise, they come in this order.
        let (east, north) = match (guess.east, guess.north) {
            (Some(east), Some(north)) => (east, north),
            _ => (0, 1),
        };
        let value = guess.height.or_else(|| is_other(&[east, north]));
        let value = value.ok_or_else(|| {
            Error::new("its lines do not hold three numbers: easting, northing and a value")
        })?;
        Ok(Lines {
            separator: guess.separator,
            decimal: guess.decimal,
            columns: [east, north, value],
        })
    }

    /// `None` for a line that is no point.
    fn point(&self, line: &[u8]) -> Option<Point> {
        let mut found: [Option<&[u8]>; 3] = [None; 3];
        let mut take = |index: usize, field| {
            for (found, _) in (found.iter_mut().zip(self.columns)).filter(|it| it.1 == index) {
                *found = Some(field);
            }
        };
        let byte = match self.separator {
            Separator::Comma => b',',
            Separator::Semicolon => b';',
            Separator::Tab => b'\t',
            Separator::Spaces => {
                let fields = line.split(u8::is_ascii_whitespace);
                for (index, field) in fields.filter(|field| !field.is_empty()).enumerate() {
                    take(index, field);
                }
                0
            }
        };
        if byte != 0 {
            for (index, field) in line.split(|it| *it == byte).enumerate() {
                let field = field.trim_ascii();
                let quoted = field
                    .strip_prefix(b"\"")
                    .and_then(|it| it.strip_suffix(b"\""));
                take(index, quoted.unwrap_or(field));
            }
        }
        let place = |field: Option<&[u8]>| {
            (number(field?, self.decimal).map(|it| it.0)).filter(|it| it.is_finite())
        };
        let (east, north) = (place(found[0])?, place(found[1])?);
        let (value, digits) = match found[2]? {
            [] => (f64::NAN, 0),
            value => number(value, self.decimal)?,
        };
        Some((east, north, value, digits))
    }

    /// Hands over the points of the lines that start in a piece of the text. Fails with the start of a line that is none.
    fn points(
        &self,
        read: ReadAt<'_>,
        length: u64,
        piece: u64,
        mut take: impl FnMut(Point),
    ) -> Result<()> {
        // One byte earlier, to see whether a line starts right here.
        let from = (piece * PIECE).saturating_sub(1);
        let to = ((piece + 1) * PIECE + LONGEST_LINE).min(length);
        let text = read(from, to.saturating_sub(from) as usize)?;
        let mut at = match piece {
            0 => 0,
            _ => match text.iter().position(|&byte| byte == b'\n') {
                Some(end) => end + 1,
                None => return Ok(()),
            },
        };
        while at < text.len() && from + (at as u64) < (piece + 1) * PIECE {
            let rest = &text[at..];
            let end = rest.iter().position(|&byte| byte == b'\n');
            if end.is_none() && to < length {
                return Err(Error::new("it has a line that is too long for a point"));
            }
            let line = rest[..end.unwrap_or(rest.len())].trim_ascii();
            let is_first = piece == 0 && at == 0;
            at += end.map_or(rest.len(), |end| end + 1);
            // The mark of UTF-8, which some programs put at the start.
            let line = line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line);
            if line.is_empty() || line.starts_with(b"#") {
                continue;
            }
            match self.point(line) {
                Some(point) => take(point),
                // A header can come after comments, all of which are in the first piece.
                None if is_first || piece == 0 && !line.iter().any(u8::is_ascii_digit) => {}
                None => {
                    let start = String::from_utf8_lossy(&line[..line.len().min(40)]).into_owned();
                    return Err(Error::new(format!(
                        "this line is not a point: {}",
                        crate::error::printable(&start)
                    )));
                }
            }
        }
        Ok(())
    }
}

/// What the points of a piece of the text have in common, or those of all.
struct Summary {
    easts: HashSet<u64>,
    norths: HashSet<u64>,
    count: u64,
    lowest: f64,
    highest: f64,
    is_whole: bool,
    digits: usize,
    has_missing: bool,
    /// West, south, east and north.
    around: [f64; 4],
}

impl Summary {
    fn new() -> Summary {
        Summary {
            easts: HashSet::new(),
            norths: HashSet::new(),
            count: 0,
            lowest: f64::INFINITY,
            highest: f64::NEG_INFINITY,
            is_whole: true,
            digits: 0,
            has_missing: false,
            around: [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ],
        }
    }

    fn add(&mut self, (east, north, value, digits): Point, last: &mut (f64, f64)) {
        // Zero has two signs, but is one place.
        if east != last.0 {
            self.easts.insert((east + 0.0).to_bits());
        }
        if north != last.1 {
            self.norths.insert((north + 0.0).to_bits());
        }
        *last = (east, north);
        self.count += 1;
        self.digits = self.digits.max(digits);
        self.widen([east, north, east, north]);
        if value.is_finite() {
            self.lowest = self.lowest.min(value);
            self.highest = self.highest.max(value);
            self.is_whole &= value.fract() == 0.0;
        } else {
            self.has_missing = true;
        }
    }

    fn widen(&mut self, by: [f64; 4]) {
        let [west, south, east, north] = &mut self.around;
        *west = west.min(by[0]);
        *south = south.min(by[1]);
        *east = east.max(by[2]);
        *north = north.max(by[3]);
    }

    fn join(&mut self, other: Summary) {
        self.easts.extend(other.easts);
        self.norths.extend(other.norths);
        self.count += other.count;
        self.lowest = self.lowest.min(other.lowest);
        self.highest = self.highest.max(other.highest);
        self.is_whole &= other.is_whole;
        self.digits = self.digits.max(other.digits);
        self.has_missing |= other.has_missing;
        self.widen(other.around);
    }
}

/// Places along one direction, which lie at equal distances.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Axis {
    first: f64,
    step: f64,
    count: usize,
}

impl Axis {
    /// `None` when they do not lie so. One place alone has no step.
    fn of(places: &HashSet<u64>) -> Option<Axis> {
        let mut places: Vec<f64> = places.iter().map(|&it| f64::from_bits(it)).collect();
        places.sort_unstable_by(f64::total_cmp);
        let (&first, &last) = (places.first()?, places.last()?);
        // What computing has left between two that are the same.
        let same = first.abs().max(last.abs()) * 1e-12;
        places.dedup_by(|next, kept| *next - *kept <= same);
        if places.len() == 1 {
            return Some(Axis {
                first,
                step: 0.0,
                count: 1,
            });
        }
        let gaps = || places.windows(2).map(|pair| pair[1] - pair[0]);
        let smallest = gaps().fold(f64::INFINITY, f64::min);
        // As many steps as there are places when none is left out everywhere, or as the smallest gap says.
        let by_gap: f64 = gaps().map(|gap| (gap / smallest).round()).sum();
        [(places.len() - 1) as f64, by_gap]
            .into_iter()
            .filter(|&steps| steps < i32::MAX.into())
            .map(|steps| Axis {
                first,
                step: (last - first) / steps,
                count: steps as usize + 1,
            })
            .find(|axis| {
                let mut before = -1.0;
                places.iter().all(|place| {
                    let at = (place - first) / axis.step;
                    // Each has a place of its own.
                    let is_next = at.round() > before && (at - at.round()).abs() <= TOLERANCE;
                    before = at.round();
                    is_next
                })
            })
    }

    /// Counted from the first one.
    fn index(&self, place: f64) -> usize {
        match self.count {
            1 => 0,
            count => (((place - self.first) / self.step).round() as usize).min(count - 1),
        }
    }
}

/// The parts of the grid that are read at once.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Parts {
    /// So many whole rows: the text goes along them.
    Rows(usize),
    Columns(usize),
    /// All of it: the points come in another order.
    Whole,
}

pub(super) struct Points {
    lines: Lines,
    length: u64,
    /// The rows and columns that the points of each piece of the text lie in, both ends counted.
    pieces: Vec<Option<Rect>>,
    across: Axis,
    /// From the south.
    up: Axis,
    parts: Parts,
    numbers: Numbers,
    missing: f64,
}

pub(super) fn open(read: ReadAt<'_>, length: u64, path: &Path) -> Result<(Picture, Points)> {
    let start = read(0, length.min(64 * 1024) as usize)?;
    let lines = Lines::of(&start, length <= start.len() as u64)?;
    let (all, around) = survey(&lines, read, length)?;
    if all.count == 0 {
        return Err(Error::new("it holds no points"));
    }
    let ungridded = || {
        Error::new(
            "its points do not lie on a grid: give it a name that ends in .csv to open it as points",
        )
    };
    let across = Axis::of(&all.easts).ok_or_else(ungridded)?;
    let up = Axis::of(&all.norths).ok_or_else(ungridded)?;
    let (width, height) = (across.count, up.count);
    let pixels = width as u64 * height as u64;
    if all.count > pixels {
        return Err(Error::new("some of its points lie at the same place"));
    }
    if (all.count as f64) < pixels as f64 * LEAST_FILLED || pixels == 1 {
        return Err(ungridded());
    }
    let has_missing = all.has_missing || all.count < pixels;
    let fits = |low: f64, high: f64| all.is_whole && all.lowest > low && all.highest <= high;
    let (numbers, missing, nodata) = if fits(i16::MIN.into(), i16::MAX.into()) {
        (Numbers::Int16, f64::from(i16::MIN), "-32768")
    } else if fits(i32::MIN.into(), i32::MAX.into()) {
        (Numbers::Int32, f64::from(i32::MIN), "-2147483648")
    } else if all.digits <= DIGITS_OF_FLOAT32 {
        (Numbers::Float32, f64::NAN, "nan")
    } else {
        (Numbers::Float64, f64::NAN, "nan")
    };
    // A single row or column is as wide as the other says.
    let step = |own: &Axis, other: &Axis| if own.count == 1 { other.step } else { own.step };
    let (pixel_width, pixel_height) = (step(&across, &up), step(&up, &across));
    let north = up.first + pixel_height * (height as f64 - 0.5);
    let transform = [
        across.first - pixel_width / 2.0,
        pixel_width,
        0.0,
        north,
        0.0,
        -pixel_height,
    ];
    let mut fields = tags(system_beside(path).as_ref(), transform)
        .ok_or_else(|| Error::new("its place cannot be told"))?;
    if has_missing {
        fields.push(Field::nodata(nodata, Order::Little));
    }
    let pieces: Vec<Option<Rect>> = around
        .into_iter()
        .map(|around| {
            let [west, south, east, north] = around?;
            Some(Rect {
                left: across.index(west) as u64,
                top: (height - 1 - up.index(north)) as u64,
                right: across.index(east) as u64 + 1,
                bottom: (height - up.index(south)) as u64,
            })
        })
        .collect();
    let mut points = Points {
        lines,
        length,
        pieces,
        across,
        up,
        parts: Parts::Whole,
        numbers,
        missing,
    };
    points.parts = points.best_parts();
    if points.parts == Parts::Whole && pixels * numbers.bytes() as u64 > MOST_DECODED {
        return Err(Error::new(
            "its points come neither by rows nor by columns, and are too many to be put in order",
        ));
    }
    let picture = Picture {
        size: (width, height),
        bands: 1,
        numbers,
        colours: Colours::Grey,
        opacity: None,
        levels: 0,
        place: Some(fields),
        compression: None,
        format: "XYZ text",
    };
    Ok((picture, points))
}

/// The coordinate system that a file beside it says, as other programs write it.
fn system_beside(path: &Path) -> Option<SpatialRef> {
    let file = path.with_extension("prj");
    let text = fs::metadata(&file)
        .ok()
        .filter(|about| about.is_file() && about.len() < 1024 * 1024)
        .and_then(|_| fs::read_to_string(&file).ok())?;
    let system = SpatialRef::from_esri(text.trim()).or_else(|_| SpatialRef::from_wkt(&text));
    if system.is_err() {
        crate::engine::forget_error();
    }
    system.ok()
}

/// What all points have in common, and where those of each piece of the text lie.
#[expect(clippy::type_complexity)]
fn survey(
    lines: &Lines,
    read: ReadAt<'_>,
    length: u64,
) -> Result<(Summary, Vec<Option<[f64; 4]>>)> {
    let count = length.div_ceil(PIECE) as usize;
    let all = Mutex::new((Summary::new(), vec![None; count]));
    let failure = Mutex::new(None);
    let next = AtomicUsize::new(0);
    let held = |error: Error| {
        let mut failure = failure.lock().unwrap_or_else(|it| it.into_inner());
        failure.get_or_insert(error);
        next.store(count, Ordering::Relaxed);
    };
    let work = || {
        loop {
            let piece = next.fetch_add(1, Ordering::Relaxed);
            if piece >= count {
                return;
            }
            let mut own = Summary::new();
            let mut last = (f64::NAN, f64::NAN);
            let read = lines.points(read, length, piece as u64, |point| {
                own.add(point, &mut last)
            });
            if let Err(error) = read {
                return held(error);
            }
            let mut all = all.lock().unwrap_or_else(|it| it.into_inner());
            all.1[piece] = (own.count > 0).then_some(own.around);
            all.0.join(own);
            if all.0.easts.len().max(all.0.norths.len()) > MOST_PLACES {
                return held(Error::new(
                    "its points do not lie on a grid: give it a name that ends in .csv to open it as points",
                ));
            }
        }
    };
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        let threads = (1..threads.min(count)).map(|_| scope.spawn(work)).collect();
        work();
        join_all(threads);
    });
    match failure.into_inner().unwrap_or_else(|it| it.into_inner()) {
        Some(error) => Err(error),
        None => Ok(all.into_inner().unwrap_or_else(|it| it.into_inner())),
    }
}

impl Points {
    fn size(&self) -> (usize, usize) {
        (self.across.count, self.up.count)
    }

    /// Those that need the least text read more than once.
    fn best_parts(&self) -> Parts {
        let (width, height) = self.size();
        let rows = Parts::Rows((PIXELS_AT_ONCE / width).clamp(1, height));
        let columns = Parts::Columns((PIXELS_AT_ONCE / height).clamp(1, width));
        let cost = |parts: Parts| {
            let (count, each) = self.count_of(parts);
            let read: u64 = (self.pieces.iter().flatten())
                .map(|piece| match parts {
                    Parts::Rows(_) => (piece.bottom - 1) / each - piece.top / each + 1,
                    Parts::Columns(_) => (piece.right - 1) / each - piece.left / each + 1,
                    Parts::Whole => 1,
                })
                .sum();
            (read, count)
        };
        // The pieces of the text and the parts of the grid do not end at the same places.
        let is_good = |parts: Parts| {
            let (read, count) = cost(parts);
            read <= 2 * (self.pieces.len() + count) as u64
        };
        match (is_good(rows), is_good(columns)) {
            (true, false) => rows,
            (false, true) => columns,
            (true, true) if cost(rows).0 <= cost(columns).0 => rows,
            (true, true) => columns,
            (false, false) => Parts::Whole,
        }
    }

    /// How many parts there are, and how many rows or columns each has.
    fn count_of(&self, parts: Parts) -> (usize, u64) {
        let (width, height) = self.size();
        match parts {
            Parts::Rows(rows) => (height.div_ceil(rows), rows as u64),
            Parts::Columns(columns) => (width.div_ceil(columns), columns as u64),
            Parts::Whole => (1, height as u64),
        }
    }

    fn part(&self, index: usize) -> Rect {
        let (width, height) = self.size();
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: width as u64,
            bottom: height as u64,
        };
        let each = self.count_of(self.parts).1;
        let first = index as u64 * each;
        match self.parts {
            Parts::Rows(_) => {
                rect.top = first;
                rect.bottom = (first + each).min(rect.bottom);
            }
            Parts::Columns(_) => {
                rect.left = first;
                rect.right = (first + each).min(rect.right);
            }
            Parts::Whole => {}
        }
        rect
    }
}

fn meet(one: &Rect, other: &Rect) -> bool {
    one.left < other.right
        && other.left < one.right
        && one.top < other.bottom
        && other.top < one.bottom
}

impl Source for Points {
    fn count(&self) -> usize {
        self.count_of(self.parts).0
    }

    fn largest(&self) -> usize {
        let part = self.part(0);
        (part.width() * part.height()) as usize
    }

    fn units(&self, _: usize, wanted: Rect) -> Vec<(usize, Rect)> {
        let each = self.count_of(self.parts).1;
        let (from, to) = match self.parts {
            Parts::Rows(_) => (wanted.top, wanted.bottom),
            Parts::Columns(_) => (wanted.left, wanted.right),
            Parts::Whole => (0, 1),
        };
        (from / each..to.div_ceil(each))
            .map(|index| (index as usize, self.part(index as usize)))
            .collect()
    }

    fn decode(&self, read: ReadAt<'_>, _: usize, index: usize) -> Attempt<Vec<u8>> {
        let part = self.part(index);
        let width = part.width() as usize;
        let size = self.numbers.bytes();
        let put = |value: f64, to: &mut [u8]| match self.numbers {
            Numbers::Int16 => to.copy_from_slice(&(value as i16).to_le_bytes()),
            Numbers::Int32 => to.copy_from_slice(&(value as i32).to_le_bytes()),
            Numbers::Float32 => to.copy_from_slice(&(value as f32).to_le_bytes()),
            _ => to.copy_from_slice(&value.to_le_bytes()),
        };
        let mut empty = [0; 8];
        put(self.missing, &mut empty[..size]);
        let mut pixels = empty[..size].repeat(width * part.height() as usize);
        for (piece, _) in (self.pieces.iter().enumerate())
            .filter(|(_, piece)| piece.is_some_and(|piece| meet(&piece, &part)))
        {
            let taken = self.lines.points(read, self.length, piece as u64, |point| {
                let (east, north, value, _) = point;
                let column = self.across.index(east) as u64;
                let row = (self.up.count - 1 - self.up.index(north)) as u64;
                let is_here = (part.left..part.right).contains(&column)
                    && (part.top..part.bottom).contains(&row);
                if is_here && value.is_finite() {
                    let at = (row - part.top) as usize * width + (column - part.left) as usize;
                    put(value, &mut pixels[at * size..(at + 1) * size]);
                }
            });
            taken.map_err(|error| Failure {
                message: error.to_string(),
                is_lasting: false,
            })?;
        }
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(places: &[f64]) -> Option<(f64, f64, usize)> {
        let places = places.iter().map(|it| it.to_bits()).collect();
        Axis::of(&places).map(|axis| (axis.first, axis.step, axis.count))
    }

    #[test]
    fn places_at_equal_distances_are_found_also_when_rounded_or_with_some_left_out() {
        assert_eq!(axis(&[30.0, 10.0, 20.0]), Some((10.0, 10.0, 3)));
        assert_eq!(axis(&[10.0, 20.0, 50.0, 60.0]), Some((10.0, 10.0, 6)));
        assert_eq!(axis(&[7.0]), Some((7.0, 0.0, 1)));
        // An arc second, written with six decimals.
        let rounded: Vec<f64> = (0..3601)
            .map(|index| 6.0 + f64::from(index) / 3600.0)
            .map(|place| (place * 1e6).round() / 1e6)
            .collect();
        let (first, step, count) = axis(&rounded).unwrap();
        assert!(first == 6.0 && count == 3601 && (step - 1.0 / 3600.0).abs() < 1e-12);
        assert_eq!(axis(&[1.0, 5.0, 12.3, 100.0]), None);
        assert_eq!(axis(&[0.0, 1.0, 2.3, 3.0, 4.0]), None);
    }

    #[test]
    fn a_line_is_read_as_its_columns_say() {
        let lines = |start: &str| Lines::of(start.as_bytes(), true).unwrap();
        let of = |start: &str, line: &str| lines(start).point(line.as_bytes());
        assert_eq!(
            of("1.5 2 3.25\n2.5 2 3\n", "  4.5   6  7.250 "),
            Some((4.5, 6.0, 7.25, 4))
        );
        let german = "Rechtswert;Hochwert;Wert\n1,5;2;3\n2,5;2;4\n";
        assert_eq!(of(german, "4,5;6;0,012"), Some((4.5, 6.0, 0.012, 2)));
        let turned = "lat,lon,elevation\n45.5,6.5,100\n45.5,7.5,100\n";
        assert_eq!(of(turned, "45,6,7"), Some((6.0, 45.0, 7.0, 1)));
        let point = of("1 2 3\n2 2 3\n", "1 2 nan").unwrap();
        assert!(point.2.is_nan());
        assert!(of("1,2,3\n2,2,3\n", "1,2,").unwrap().2.is_nan());
        for line in ["1 2", "1 x 3", "inf 2 3", "1 2 3m"] {
            assert_eq!(of("1 2 3\n2 2 3\n", line), None, "{line}");
        }
    }
}
