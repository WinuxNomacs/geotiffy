//! A raster of features: each pixel that a feature covers takes its value. Polygons cover the pixels whose middle lies inside
//! them, lines a pixel for each step along them as Bresenham's way goes (as GDAL's do), and points the pixel they lie in; or
//! every pixel that a shape passes through.

use std::path::Path;

use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use super::on_pixels::{Pixels, conversion_to, crs_of};
use super::rows_of;
use crate::convert::{ConvertOptions, Outlook, check_pixel_size};
use crate::cut::{Fill, Polygon};
use crate::error::{Error, Result};
use crate::features::{Entry, Features, ShapeKind};
use crate::job::OnProgress;
use crate::numbers::Numbers;
use crate::raster::Window;

/// What each pixel a feature covers takes from it.
#[derive(Debug, Clone, PartialEq)]
pub enum FeatureValues {
    /// 1, which with [`Overlap::Sum`] counts the features over each pixel.
    One,
    /// The height of a point, and along a line those between its corners. Polygons have none to give.
    Heights,
    /// A column of numbers, counted from 0.
    Column(usize),
}

/// What a pixel takes where several features cover it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlap {
    /// That of the last of them, in the order of the layer.
    Last,
    Sum,
    Lowest,
    Highest,
}

/// What [`Features::rasterize`] is to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Rasterizing {
    pub values: FeatureValues,
    pub overlap: Overlap,
    /// Every pixel that a shape passes through, not only those whose middle a polygon covers or that a line steps on.
    pub all_touched: bool,
    /// The value of pixels that no feature covers. Without one, they have none.
    pub elsewhere: Option<f64>,
    /// The pixels, as for [`super::Interpolating`]: those of `like`, or with sides of `pixel_size` over the features or `cut`.
    pub options: ConvertOptions,
}

/// What [`Features::rasterize`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct Rasterized {
    /// The features put on the pixels.
    pub features: usize,
    /// Features without a value, which were left out.
    pub without_value: usize,
    /// Features with a corner that the coordinate system of the result cannot hold, which were left out.
    pub outside: usize,
    pub width: usize,
    pub height: usize,
    /// What the pixels hold: the smallest kind that holds every value and leaves one for pixels without.
    pub numbers: Numbers,
}

/// A feature on the pixels, its corners as columns and rows.
struct Laid {
    /// Its value, or NaN when its corners give theirs.
    value: f64,
    points: Vec<Corner>,
    lines: Vec<Vec<Corner>>,
    /// Its polygons, each with its outlines.
    polygons: Option<Fill>,
    outlines: Vec<Vec<Corner>>,
}

#[derive(Debug, Clone, Copy)]
struct Corner {
    x: f64,
    y: f64,
    /// Its value when the corners give theirs, else NaN.
    value: f64,
}

/// Everything known before the pixels are worked out.
struct Prepared {
    laid: Vec<Laid>,
    pixels: Pixels,
    name: String,
    numbers: Numbers,
    nodata: Option<f64>,
    without_value: usize,
    outside: usize,
}

impl Features {
    /// A raster of one band in which each pixel that the features of `among`, or all, cover has their value, as `how` says.
    pub fn rasterize(
        &self,
        how: &Rasterizing,
        among: Option<&[usize]>,
        result: &Path,
        on_progress: OnProgress,
    ) -> Result<Rasterized> {
        let Prepared {
            laid,
            pixels,
            name,
            numbers,
            nodata,
            without_value,
            outside,
        } = self.prepared(how, among)?;
        let values = match &how.values {
            FeatureValues::One => "1".to_owned(),
            FeatureValues::Heights => "heights".to_owned(),
            FeatureValues::Column(_) => format!("the column {name}"),
        };
        let mut said = vec![
            ("Values", values),
            ("Overlap", overlap_words(how.overlap).to_owned()),
        ];
        if how.all_touched {
            said.push(("Pixels", "every pixel touched".to_owned()));
        }
        if let Some(elsewhere) = how.elsewhere {
            said.push(("Elsewhere", crate::identify::number_text(elsewhere)));
        }
        let new = pixels.new_raster(
            self,
            &how.options,
            numbers,
            nodata,
            &name,
            result,
            "rasterize",
            said,
        )?;
        let found = RTree::bulk_load(
            (laid.iter().enumerate())
                .filter_map(|(at, laid)| {
                    let (low, high) = laid.bounds()?;
                    Some(GeomWithData::new(Rectangle::from_corners(low, high), at))
                })
                .collect(),
        );
        let (width, height) = pixels.size;
        let work = |tile: Window| {
            let values = burn(&laid, &found, how, &pixels, tile);
            let mut bytes = vec![0; values.len() * numbers.bytes()];
            let blank = nodata.unwrap_or(f64::NAN);
            for (value, stored) in values.iter().zip(bytes.chunks_exact_mut(numbers.bytes())) {
                let value = if value.is_nan() { blank } else { *value };
                numbers.store(value, stored);
            }
            bytes
        };
        pixels.write_all(new, work, 0.1, on_progress)?;
        Ok(Rasterized {
            features: laid.len(),
            without_value,
            outside,
            width,
            height,
            numbers,
        })
    }

    /// The size of the raster that [`Features::rasterize`] would make, found without making it.
    pub fn rasterize_outlook(&self, how: &Rasterizing, among: Option<&[usize]>) -> Result<Outlook> {
        let prepared = self.prepared(how, among)?;
        Ok(prepared.pixels.outlook(prepared.numbers))
    }

    fn prepared(&self, how: &Rasterizing, among: Option<&[usize]>) -> Result<Prepared> {
        let options = &how.options;
        options.check_like()?;
        check_pixel_size(options.pixel_size)?;
        if how.elsewhere.is_some_and(|it| !it.is_finite()) {
            return Err(Error::new("the value elsewhere must be a number"));
        }
        let rows = rows_of(self, among)?;
        if rows.is_empty() {
            return Err(Error::new("there are no features to put on the pixels"));
        }
        if how.values == FeatureValues::Heights && !self.has_heights().0 {
            return Err(Error::new("the features have no heights"));
        }
        let column = match how.values {
            FeatureValues::Column(column) => Some(self.number_column(column)?),
            _ => None,
        };
        let name = match (&how.values, &column) {
            (_, Some((_, name))) => name.clone(),
            (FeatureValues::Heights, _) => "height".to_owned(),
            _ => "features".to_owned(),
        };
        let crs = crs_of(self, options);
        let conversion = conversion_to(self, crs.as_ref())?;
        let heights = self.corner_heights();

        // The features in the coordinates of the result, first, to find the pixels.
        let mut moved = Vec::with_capacity(rows.len());
        let (mut without_value, mut outside) = (0, 0);
        for &row in &rows {
            let value = match (&how.values, &column) {
                (FeatureValues::One, _) => 1.0,
                (_, Some((column, _))) => match self.entry(row, *column) {
                    Some(Entry::Whole(whole)) => whole as f64,
                    Some(Entry::Number(number)) => number,
                    _ => f64::NAN,
                },
                _ => f64::NAN,
            };
            let shapes: Vec<(ShapeKind, Vec<(usize, usize)>)> = self.shapes_of(row).collect();
            let gives_heights = how.values == FeatureValues::Heights;
            if gives_heights && shapes.iter().any(|(kind, _)| *kind == ShapeKind::Polygon) {
                return Err(Error::new(format!(
                    "feature {row} is a polygon, which has no heights to give: give it a value from a column, or interpolate the heights of its corners"
                )));
            }
            let height_of = |corner: usize| heights.get(corner).copied().unwrap_or(f64::NAN);
            let has_value = match gives_heights {
                true => (shapes.iter().flat_map(|(_, rings)| rings))
                    .all(|&(first, end)| (first..end).all(|it| !height_of(it).is_nan())),
                false => !value.is_nan(),
            };
            if !has_value {
                without_value += 1;
                continue;
            }
            let mut rings: Vec<(ShapeKind, Vec<Vec<Corner>>)> = Vec::with_capacity(shapes.len());
            let mut is_placed = true;
            for (kind, ranges) in shapes {
                let mut placed = Vec::with_capacity(ranges.len());
                for (first, end) in ranges {
                    let mut places: Vec<(f64, f64)> = self.corners[first..end].to_vec();
                    if let Some(conversion) = &conversion {
                        conversion.convert(&mut places);
                    }
                    is_placed &= places.iter().all(|it| it.0.is_finite() && it.1.is_finite());
                    let corners = (places.iter().zip(first..end)).map(|(&(x, y), corner)| Corner {
                        x,
                        y,
                        value: if gives_heights {
                            height_of(corner)
                        } else {
                            f64::NAN
                        },
                    });
                    placed.push(corners.collect());
                }
                rings.push((kind, placed));
            }
            match is_placed {
                true => moved.push((value, rings)),
                false => outside += 1,
            }
        }
        let places = (moved.iter())
            .flat_map(|(_, rings)| rings.iter().flat_map(|(_, it)| it.iter().flatten()))
            .map(|corner| (corner.x, corner.y));
        if moved.is_empty() {
            return Err(Error::new(
                "no feature has a value that can be put on the pixels",
            ));
        }
        let pixels = Pixels::of(options, crs, places, (0.0, 0.0))?;

        let low_high = |values: &mut dyn Iterator<Item = f64>| {
            values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
                (low.min(value), high.max(value))
            })
        };
        let ranges: Vec<(f64, f64)> = (moved.iter())
            .map(|(value, rings)| match value.is_nan() {
                true => low_high(
                    &mut rings
                        .iter()
                        .flat_map(|(_, it)| it.iter().flatten())
                        .map(|it| it.value),
                ),
                false => (*value, *value),
            })
            .collect();
        // Heights along a line lie between those of its corners.
        let between = (moved.iter()).any(|(value, rings)| {
            value.is_nan() && rings.iter().any(|(kind, _)| *kind == ShapeKind::Line)
        });
        let laid: Vec<Laid> = (moved.into_iter())
            .map(|(value, rings)| Laid::of(value, rings, &pixels))
            .collect();
        let needs_nodata = how.elsewhere.is_none() || pixels.inside.is_some();
        let (numbers, nodata) =
            numbers_for(&ranges, between, how.overlap, how.elsewhere, needs_nodata);
        Ok(Prepared {
            laid,
            pixels,
            name,
            numbers,
            nodata,
            without_value,
            outside,
        })
    }
}

fn overlap_words(overlap: Overlap) -> &'static str {
    match overlap {
        Overlap::Last => "the last",
        Overlap::Sum => "the sum",
        Overlap::Lowest => "the lowest",
        Overlap::Highest => "the highest",
    }
}

/// The smallest kind of numbers that holds every value the pixels can take, and the value for pixels without one when they
/// need it: 0 where that is not among them, else the highest or the lowest the kind holds. `between`: pixels can also take
/// values between those of the ranges.
fn numbers_for(
    ranges: &[(f64, f64)],
    between: bool,
    overlap: Overlap,
    elsewhere: Option<f64>,
    needs_nodata: bool,
) -> (Numbers, Option<f64>) {
    let (mut low, mut high) = match overlap {
        Overlap::Sum => {
            let (mut below, mut above) = (0.0, 0.0);
            let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
            for &(low, high) in ranges {
                below += low.min(0.0);
                above += high.max(0.0);
                (lowest, highest) = (lowest.min(low), highest.max(high));
            }
            // Positive values alone add up to no less than the lowest of them, negative ones to no more than the highest.
            (
                if below < 0.0 { below } else { lowest },
                if above > 0.0 { above } else { highest },
            )
        }
        _ => (ranges.iter()).fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), it| {
            (low.min(it.0), high.max(it.1))
        }),
    };
    if let Some(elsewhere) = elsewhere {
        (low, high) = (low.min(elsewhere), high.max(elsewhere));
    }
    let is_whole = !between
        && (ranges.iter())
            .chain(elsewhere.map(|it| (it, it)).as_ref())
            .all(|&(low, high)| low.fract() == 0.0 && high.fract() == 0.0);
    let fraction = match low >= f64::from(f32::MIN) && high <= f64::from(f32::MAX) {
        true => Numbers::Float32,
        false => Numbers::Float64,
    };
    if !is_whole {
        return (fraction, needs_nodata.then_some(f64::NAN));
    }
    let wholes = [
        Numbers::UInt8,
        Numbers::UInt16,
        Numbers::Int16,
        Numbers::UInt32,
        Numbers::Int32,
    ];
    for numbers in wholes {
        let (lowest, highest) = numbers.limits();
        if low < lowest || high > highest {
            continue;
        }
        if !needs_nodata {
            return (numbers, None);
        }
        let free = [0.0, highest, lowest]
            .into_iter()
            .find(|&it| !(low..=high).contains(&it));
        if let Some(free) = free {
            return (numbers, Some(free));
        }
    }
    (Numbers::Float64, needs_nodata.then_some(f64::NAN))
}

impl Laid {
    fn of(value: f64, rings: Vec<(ShapeKind, Vec<Vec<Corner>>)>, pixels: &Pixels) -> Laid {
        let on_pixels = |corners: Vec<Corner>| -> Vec<Corner> {
            (corners.into_iter())
                .map(|corner| {
                    let (x, y) = pixels.to_pixel((corner.x, corner.y));
                    Corner { x, y, ..corner }
                })
                .collect()
        };
        let mut laid = Laid {
            value,
            points: Vec::new(),
            lines: Vec::new(),
            polygons: None,
            outlines: Vec::new(),
        };
        let mut polygons: Vec<Polygon> = Vec::new();
        for (kind, rings) in rings {
            let rings: Vec<Vec<Corner>> = rings.into_iter().map(on_pixels).collect();
            match kind {
                ShapeKind::Points => laid.points.extend(rings.into_iter().flatten()),
                // From the last corner to the first, as GDAL goes: where a line runs halfway between two pixels, it then
                // takes the one GDAL takes.
                ShapeKind::Line => laid.lines.extend(rings.into_iter().map(|mut line| {
                    line.reverse();
                    line
                })),
                ShapeKind::Polygon => {
                    polygons.push(
                        (rings.iter())
                            .map(|ring| ring.iter().map(|it| (it.x, it.y)).collect())
                            .collect(),
                    );
                    laid.outlines.extend(rings);
                }
            }
        }
        if !polygons.is_empty() {
            laid.polygons = Some(Fill::new(&polygons, |corner| corner));
        }
        laid
    }

    /// Its bounds in columns and rows. `None` without corners.
    fn bounds(&self) -> Option<([f64; 2], [f64; 2])> {
        let all = (self.points.iter())
            .chain(self.lines.iter().flatten())
            .chain(self.outlines.iter().flatten());
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for corner in all {
            low = [low[0].min(corner.x), low[1].min(corner.y)];
            high = [high[0].max(corner.x), high[1].max(corner.y)];
        }
        low[0].is_finite().then_some((low, high))
    }
}

/// The values of the pixels of a part of the raster, row by row: NaN where no feature gives one.
fn burn(
    laid: &[Laid],
    found: &RTree<GeomWithData<Rectangle<[f64; 2]>, usize>>,
    how: &Rasterizing,
    pixels: &Pixels,
    tile: Window,
) -> Vec<f64> {
    let size = tile.width * tile.height;
    let mut values = vec![f64::NAN; size];
    // What the feature being burnt gives each pixel, so that one that covers a pixel twice counts once.
    let mut feature = vec![f64::NAN; size];
    let mut touched = Vec::new();
    let around = AABB::from_corners(
        [tile.x as f64 - 1.0, tile.y as f64 - 1.0],
        [
            (tile.x + tile.width) as f64 + 1.0,
            (tile.y + tile.height) as f64 + 1.0,
        ],
    );
    let mut near: Vec<usize> = (found.locate_in_envelope_intersecting(around))
        .map(|it| it.data)
        .collect();
    near.sort_unstable();
    for at in near {
        let laid = &laid[at];
        let mut put = |column: i64, row: i64, value: f64| {
            let (column, row) = (column - tile.x as i64, row - tile.y as i64);
            if (0..tile.width as i64).contains(&column) && (0..tile.height as i64).contains(&row) {
                let at = row as usize * tile.width + column as usize;
                if feature[at].is_nan() {
                    touched.push(at);
                }
                feature[at] = if laid.value.is_nan() {
                    value
                } else {
                    laid.value
                };
            }
        };
        for point in &laid.points {
            put(point.x.floor() as i64, point.y.floor() as i64, point.value);
        }
        for line in &laid.lines {
            match how.all_touched {
                true => through(line, false, &mut put),
                false => stepped(line, &mut put),
            }
        }
        if let Some(polygons) = &laid.polygons {
            for (at, &is_inside) in polygons.inside(tile).iter().enumerate() {
                if is_inside {
                    put(
                        (tile.x + at % tile.width) as i64,
                        (tile.y + at / tile.width) as i64,
                        laid.value,
                    );
                }
            }
            if how.all_touched {
                for outline in &laid.outlines {
                    through(outline, true, &mut put);
                }
            }
        }
        for &at in &touched {
            let value = std::mem::replace(&mut feature[at], f64::NAN);
            let now = values[at];
            values[at] = match (now.is_nan(), how.overlap) {
                (true, _) | (_, Overlap::Last) => value,
                (_, Overlap::Sum) => now + value,
                (_, Overlap::Lowest) => now.min(value),
                (_, Overlap::Highest) => now.max(value),
            };
        }
        touched.clear();
    }
    let inside = pixels.inside_of(tile);
    for (at, value) in values.iter_mut().enumerate() {
        if inside.as_ref().is_some_and(|inside| !inside[at]) {
            *value = f64::NAN;
        } else if value.is_nan()
            && let Some(elsewhere) = how.elsewhere
        {
            *value = elsewhere;
        }
    }
    values
}

/// A pixel for each step along a line, from the pixel of one corner to that of the next, as Bresenham steps: one in each
/// column it crosses where it runs more across than up, else one in each row. Each corner but the last is the start of the
/// next edge and not its end, so that no pixel is given twice.
fn stepped(line: &[Corner], put: &mut impl FnMut(i64, i64, f64)) {
    if line.len() == 1 {
        put(
            line[0].x.floor() as i64,
            line[0].y.floor() as i64,
            line[0].value,
        );
    }
    for (at, edge) in line.windows(2).enumerate() {
        let is_last = at + 2 == line.len();
        let (from, to) = (edge[0], edge[1]);
        let (mut x, mut y) = (from.x.floor() as i64, from.y.floor() as i64);
        let (end_x, end_y) = (to.x.floor() as i64, to.y.floor() as i64);
        let (across, up) = ((end_x - x).abs(), (end_y - y).abs());
        let (step_x, step_y) = (
            if end_x < x { -1 } else { 1 },
            if end_y < y { -1 } else { 1 },
        );
        let (long, short) = if across >= up {
            (across, up)
        } else {
            (up, across)
        };
        let change = match long {
            0 => 0.0,
            _ => (to.value - from.value) / long as f64,
        };
        let (when_straight, when_turning) = (2 * short, 2 * short - 2 * long);
        let mut error = 2 * short - long;
        let steps = if is_last { long + 1 } else { long };
        for step in 0..steps {
            put(x, y, from.value + change * step as f64);
            let turns = error > 0;
            error += if turns { when_turning } else { when_straight };
            if across >= up {
                x += step_x;
                y += if turns { step_y } else { 0 };
            } else {
                y += step_y;
                x += if turns { step_x } else { 0 };
            }
        }
    }
}

/// Every pixel that the edges of a line pass through, each with the value at the middle of the piece of the edge inside it.
/// `is_closed` joins the last corner to the first.
fn through(line: &[Corner], is_closed: bool, put: &mut impl FnMut(i64, i64, f64)) {
    if line.len() == 1 {
        put(
            line[0].x.floor() as i64,
            line[0].y.floor() as i64,
            line[0].value,
        );
    }
    let closing = (is_closed && line.len() > 2).then(|| [line[line.len() - 1], line[0]]);
    for edge in line.windows(2).chain(closing.as_ref().map(|it| &it[..])) {
        let (from, to) = (edge[0], edge[1]);
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let (mut column, mut row) = (from.x.floor() as i64, from.y.floor() as i64);
        let (end_column, end_row) = (to.x.floor() as i64, to.y.floor() as i64);
        let step = |delta: f64| if delta < 0.0 { -1 } else { 1 };
        let (step_x, step_y) = (step(dx), step(dy));
        // How far along the edge, from 0 to 1, it next crosses a side of a pixel, and how far it goes between such sides.
        let next = |at: f64, cell: i64, delta: f64| match delta == 0.0 {
            true => f64::INFINITY,
            false => ((cell + i64::from(delta > 0.0)) as f64 - at) / delta,
        };
        let (mut next_x, mut next_y) = (next(from.x, column, dx), next(from.y, row, dy));
        let (each_x, each_y) = (1.0 / dx.abs(), 1.0 / dy.abs());
        let mut entered = 0.0;
        let most = (end_column - column).abs() + (end_row - row).abs();
        for _ in 0..=most {
            let left = next_x.min(next_y).min(1.0);
            let middle = (entered + left) / 2.0;
            put(column, row, from.value + (to.value - from.value) * middle);
            if column == end_column && row == end_row {
                break;
            }
            entered = left;
            if next_x < next_y {
                column += step_x;
                next_x += each_x;
            } else {
                row += step_y;
                next_y += each_y;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(
        width: usize,
        height: usize,
        draw: impl Fn(&mut dyn FnMut(i64, i64, f64)),
    ) -> Vec<String> {
        let mut drawn = vec![vec!['.'; width]; height];
        let mut put = |column: i64, row: i64, _: f64| {
            if let Some(it) = drawn
                .get_mut(row as usize)
                .and_then(|it| it.get_mut(column as usize))
            {
                *it = '#';
            }
        };
        draw(&mut put);
        drawn.into_iter().map(String::from_iter).collect()
    }

    fn line(corners: &[(f64, f64)]) -> Vec<Corner> {
        (corners.iter())
            .map(|&(x, y)| Corner { x, y, value: x })
            .collect()
    }

    #[test]
    fn a_line_steps_on_one_pixel_in_each_column_or_row_and_through_takes_every_pixel_it_crosses() {
        let edge = line(&[(0.5, 0.5), (5.5, 2.5)]);
        assert_eq!(
            picture(6, 3, |put| stepped(&edge, &mut |x, y, v| put(x, y, v))),
            ["##....", "..##..", "....##"]
        );
        assert_eq!(
            picture(6, 3, |put| through(&edge, false, &mut |x, y, v| put(
                x, y, v
            ))),
            ["##....", ".####.", "....##"]
        );
        let steep = line(&[(0.5, 0.5), (1.5, 3.5)]);
        assert_eq!(
            picture(2, 4, |put| stepped(&steep, &mut |x, y, v| put(x, y, v))),
            ["#.", "#.", ".#", ".#"]
        );
    }

    #[test]
    fn a_corner_between_two_edges_is_given_once_and_the_values_lie_between_those_of_the_ends() {
        let bent = line(&[(0.5, 0.5), (3.5, 0.5), (3.5, 2.5)]);
        let mut given = Vec::new();
        stepped(&bent, &mut |x, y, value| given.push((x, y, value)));
        assert_eq!(
            given,
            [
                (0, 0, 0.5),
                (1, 0, 1.5),
                (2, 0, 2.5),
                (3, 0, 3.5),
                (3, 1, 3.5),
                (3, 2, 3.5)
            ]
        );
    }

    #[test]
    fn the_kind_of_numbers_is_the_smallest_that_holds_the_values_and_one_for_none() {
        let of = |ranges: &[(f64, f64)], overlap, elsewhere, needs_nodata| {
            numbers_for(ranges, false, overlap, elsewhere, needs_nodata)
        };
        let one = [(1.0, 1.0); 3];
        assert_eq!(
            of(&one, Overlap::Last, None, true),
            (Numbers::UInt8, Some(0.0))
        );
        assert_eq!(
            of(&one, Overlap::Sum, Some(0.0), false),
            (Numbers::UInt8, None)
        );
        let many = vec![(1.0, 1.0); 300];
        assert_eq!(
            of(&many, Overlap::Sum, None, true),
            (Numbers::UInt16, Some(0.0))
        );
        assert_eq!(
            of(&[(0.0, 0.0), (255.0, 255.0)], Overlap::Last, None, true),
            (Numbers::UInt16, Some(65535.0))
        );
        assert_eq!(
            of(&[(-3.0, -3.0), (7.0, 7.0)], Overlap::Highest, None, true),
            (Numbers::Int16, Some(32767.0))
        );
        assert_eq!(
            of(&[(0.5, 0.5)], Overlap::Last, None, true).0,
            Numbers::Float32
        );
        assert!(
            of(&[(0.5, 0.5)], Overlap::Last, None, true)
                .1
                .unwrap()
                .is_nan()
        );
        assert_eq!(
            of(&[(1e40, 1e40)], Overlap::Last, Some(0.0), false),
            (Numbers::Float64, None)
        );
        assert_eq!(
            of(&[(100.0, 200.0)], Overlap::Last, None, true),
            (Numbers::UInt8, Some(0.0))
        );
        // Heights along a line lie between whole ones.
        let between = numbers_for(&[(100.0, 200.0)], true, Overlap::Last, None, true);
        assert_eq!(between.0, Numbers::Float32);
    }
}
