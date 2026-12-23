//! Smoothing that keeps edges: the way the surface faces is smoothed among the squares near each other that face nearly the
//! same way, and the heights then follow it, round after round. So noise goes, and the edge of a roof or a kerb stays sharp.
//!
//! As Sun and others (2007, "Fast and effective feature-preserving mesh denoising") do it for meshes, from training knowledge:
//! the faces are the squares between the middles of four pixels, whose ways are mixed with weights `(cos - cos edge)²` where
//! they lie less than the angle of the edges apart, and each pixel then moves up or down by the mean of how far it lies from the
//! planes of the squares at its corners, along their ways. A wall between two pixels is a square of its own, so a clean step
//! stays as it is. John Lindsay's FeaturePreservingSmoothing of WhiteboxTools (MIT licence, read on 2026-12-22) gives each pixel
//! a way of its own instead, by Horn's slope, which spans a step and halves it at the pixels beside it.

use std::num::NonZero;
use std::thread;

use crate::compute::join_all;
use crate::error::{Error, Result};
use crate::raster::Window;
use crate::relief::{Ground, Steps};

/// The widest that the way the surface faces is smoothed over, in squares on each side.
pub const WIDEST_KEEPING_EDGES: usize = 10;
/// The most rounds in which the heights follow it.
pub const MOST_ROUNDS: usize = 100;

/// Whether a surface can be smoothed so.
pub(crate) fn check(
    edges: f64,
    within: usize,
    rounds: usize,
    at_most: Option<f64>,
    has_classes: bool,
) -> Result<()> {
    if has_classes {
        return Err(Error::new(
            "the file holds classes, which have no heights to smooth",
        ));
    }
    if !(edges > 0.0 && edges <= 90.0) {
        return Err(Error::new(
            "the angle of the edges to keep goes from more than 0 to 90 degrees",
        ));
    }
    if !(1..=WIDEST_KEEPING_EDGES).contains(&within) {
        return Err(Error::new(format!(
            "how far the way the surface faces is smoothed goes from 1 to {WIDEST_KEEPING_EDGES} pixels"
        )));
    }
    if !(1..=MOST_ROUNDS).contains(&rounds) {
        return Err(Error::new(format!("the rounds go from 1 to {MOST_ROUNDS}")));
    }
    if let Some(at_most) = at_most
        && !(at_most.is_finite() && at_most > 0.0)
    {
        return Err(Error::new(
            "the most that a height may change has to be a number above 0",
        ));
    }
    Ok(())
}

/// How [`Change::SmoothKeepingEdges`](crate::Change::SmoothKeepingEdges) works out a band.
pub(crate) struct KeepingEdges {
    /// The cosine of the angle of the edges to keep: squares that face ways further apart than that do not mix.
    pub(crate) least_cosine: f64,
    pub(crate) within: usize,
    pub(crate) rounds: usize,
    pub(crate) ground: Ground,
}

/// Starting a thread for fewer rows takes longer than working them out.
const LEAST_ROWS: usize = 16;

/// The squares at the corners of a pixel, from the one up on the left, by how far their middles lie in columns and rows.
const CORNERS: [(isize, isize); 4] = [(-1, -1), (0, -1), (-1, 0), (0, 0)];

impl KeepingEdges {
    /// How many pixels around those that change their new heights depend on.
    pub(crate) fn margin(&self) -> usize {
        self.rounds + self.within + 1
    }

    /// The new heights of the pixels of `part`, as `values` stores them, for those that `moving` says may change: `values` and
    /// `moving` are those of the pixels of `around`, with those without data not a number. `unit` is how many metres a step
    /// of the values is, and `limit` how many steps a height may change at most. Not a number for pixels without data.
    pub(crate) fn smoothed(
        &self,
        values: &[f64],
        moving: &[bool],
        around: Window,
        part: Window,
        unit: f64,
        limit: f64,
    ) -> Vec<f64> {
        let (width, height) = (around.width, around.height);
        // Which pixels each step works on, in `around`: those that the next needs, and no more.
        let grown = |by: usize| {
            let (x, y) = (part.x.saturating_sub(by), part.y.saturating_sub(by));
            let (x, y) = (x.max(around.x), y.max(around.y));
            let right = (part.x + part.width + by).min(around.x + width);
            let bottom = (part.y + part.height + by).min(around.y + height);
            Window {
                x: x - around.x,
                y: y - around.y,
                width: right - x,
                height: bottom - y,
            }
        };
        // Square (x, y) lies between the pixels of columns x and x + 1 and rows y and y + 1.
        let squares = (width.saturating_sub(1), height.saturating_sub(1));
        let facing = self.facing(values, around, unit);
        // Those at the corners of the pixels that the rounds work on.
        let needed = grown(self.rounds);
        let needed = Window {
            x: needed.x.saturating_sub(1),
            y: needed.y.saturating_sub(1),
            width: (needed.x + needed.width).min(squares.0) - needed.x.saturating_sub(1),
            height: (needed.y + needed.height).min(squares.1) - needed.y.saturating_sub(1),
        };
        let smooth = self.smoothed_facing(&facing, squares, needed);
        let mut heights = values.to_vec();
        let mut next = heights.clone();
        for round in 1..=self.rounds {
            let region = grown(self.rounds - round);
            for y in region.y..region.y + region.height {
                let steps = self.steps(around, y as f64 + 0.5);
                for x in region.x..region.x + region.width {
                    let index = y * width + x;
                    let first = values[index];
                    if !moving[index] || first.is_nan() {
                        continue;
                    }
                    let (mut sum, mut count) = (0.0, 0);
                    for (dx, dy) in CORNERS {
                        let (Some(column), Some(row)) =
                            (x.checked_add_signed(dx), y.checked_add_signed(dy))
                        else {
                            continue;
                        };
                        if column >= squares.0 || row >= squares.1 {
                            continue;
                        }
                        let Some(faces) = smooth[row * squares.0 + column] else {
                            continue;
                        };
                        let corners =
                            [0, 1, width, width + 1].map(|at| heights[row * width + column + at]);
                        let middle = corners.iter().sum::<f64>() / 4.0;
                        // From the pixel to the middle of the square, in metres.
                        let (east, north) = steps.on_ground((
                            column as f64 + 0.5 - x as f64,
                            row as f64 + 0.5 - y as f64,
                        ));
                        let towards = faces[0] * east
                            + faces[1] * north
                            + faces[2] * (middle - heights[index]) * unit;
                        // Only the height moves, by as much of the way to the plane as goes up.
                        sum += faces[2] * towards;
                        count += 1;
                    }
                    if count > 0 {
                        let moved = heights[index] + sum / f64::from(count) / unit;
                        next[index] = moved.clamp(first - limit, first + limit);
                    }
                }
            }
            for y in region.y..region.y + region.height {
                let row = y * width + region.x..y * width + region.x + region.width;
                heights[row.clone()].copy_from_slice(&next[row]);
            }
        }
        let inner = grown(0);
        (0..part.width * part.height)
            .map(|index| {
                let (x, y) = (inner.x + index % part.width, inner.y + index / part.width);
                heights[y * width + x]
            })
            .collect()
    }

    /// How far it is on the ground from one pixel to the next, this many rows down in `around`.
    fn steps(&self, around: Window, row: f64) -> Steps {
        self.ground.steps(around.y as f64 + row, (1.0, 1.0))
    }

    /// The way that each square between four pixels with data faces: up, and away from where it rises, as long as one.
    fn facing(&self, values: &[f64], around: Window, unit: f64) -> Vec<Option<[f64; 3]>> {
        let width = around.width;
        let (columns, rows) = (width.saturating_sub(1), around.height.saturating_sub(1));
        let mut facing = Vec::with_capacity(columns * rows);
        for row in 0..rows {
            let steps = self.steps(around, row as f64 + 1.0);
            for column in 0..columns {
                let at = row * width + column;
                let [a, b, c, d] = [at, at + 1, at + width, at + width + 1].map(|at| values[at]);
                if [a, b, c, d].iter().any(|value| value.is_nan()) {
                    facing.push(None);
                    continue;
                }
                let (to_right, to_below) = ((b - a + d - c) / 2.0, (c - a + d - b) / 2.0);
                let (east, north) = steps.slope((to_right * unit, to_below * unit));
                let length = (east * east + north * north + 1.0).sqrt();
                facing.push(Some([-east / length, -north / length, 1.0 / length]));
            }
        }
        facing
    }

    /// For the squares of `region`, the mean of the ways that the squares at most `within` columns and rows away face, of those
    /// that face less than the angle of the edges apart from it, the nearer the way the more. `None` elsewhere.
    fn smoothed_facing(
        &self,
        facing: &[Option<[f64; 3]>],
        (width, height): (usize, usize),
        region: Window,
    ) -> Vec<Option<[f64; 3]>> {
        let mut smooth = vec![None; facing.len()];
        if region.width == 0 || region.height == 0 {
            return smooth;
        }
        let threads = thread::available_parallelism().map_or(1, NonZero::get);
        let rows = region.height.div_ceil(threads).max(LEAST_ROWS);
        let first = region.y * width;
        let chunks = smooth[first..first + region.height * width].chunks_mut(rows * width);
        thread::scope(|scope| {
            let mut each = Vec::new();
            for (chunk, part) in chunks.enumerate() {
                each.push(scope.spawn(move || {
                    for (line, row) in part.chunks_mut(width).enumerate() {
                        let y = region.y + chunk * rows + line;
                        for x in region.x..region.x + region.width {
                            let Some(faces) = facing[y * width + x] else {
                                continue;
                            };
                            let mut sum = [0.0; 3];
                            let ys =
                                y.saturating_sub(self.within)..(y + self.within + 1).min(height);
                            let xs =
                                x.saturating_sub(self.within)..(x + self.within + 1).min(width);
                            for other in ys {
                                for &way in &facing[other * width..][xs.clone()] {
                                    let Some(way) = way else { continue };
                                    let cosine = dot(faces, way);
                                    if cosine > self.least_cosine {
                                        let weight = (cosine - self.least_cosine).powi(2);
                                        for axis in 0..3 {
                                            sum[axis] += way[axis] * weight;
                                        }
                                    }
                                }
                            }
                            // The square itself always counts, so the sum is never 0.
                            let length = dot(sum, sum).sqrt();
                            row[x] = Some(sum.map(|it| it / length));
                        }
                    }
                }));
            }
            join_all(each);
        });
        smooth
    }
}

fn dot(one: [f64; 3], other: [f64; 3]) -> f64 {
    one[0] * other[0] + one[1] * other[1] + one[2] * other[2]
}
