//! Which of the things that stand above the ground are buildings: those that are smooth, as a roof is and the crown of a tree
//! is not. Our own way, tried on the surface of a drone survey with pitched roofs, sheds and trees on 2026-12-31.
//!
//! On cells of about 10 cm: a cell belongs to the middle of a roof when it stands above the ground and the heights around it
//! lie close to a plane. Such cells that hold together over more than the roof of a car are a building, which then grows to
//! the edge of its roof and takes in what it surrounds, such as chimneys. All else that stands is a tree, or something like one.

use crate::error::Result;
use crate::ground::{Cells, Disk, Judging, Provisional, spread};
use crate::job::OnProgress;
use crate::raster::Raster;

/// The cells, in metres, unless the pixels are larger or the file would have too many of them.
const CELL: f64 = 0.1;
/// How far around a cell, to each side, its heights are held against a plane: in metres, and at least so many cells.
const AROUND: f64 = 0.4;
const LEAST_AROUND: usize = 2;
/// How far the heights of a roof lie from that plane, in metres, as a standard deviation.
const SMOOTH: f64 = 0.05;
/// What is narrower than twice this is not the middle of a roof, in metres.
const NARROW: f64 = 0.3;
/// The smallest middle of a roof, in square metres. That of a car is smaller, since its edges are not smooth.
const SMALLEST: f64 = 1.5;
/// How far a roof goes on from its middle, beyond the heights around a cell that were held against a plane.
const GROWS: f64 = 0.4;
/// Notches and gaps in a roof narrower than twice this belong to it.
const NOTCH: f64 = 1.0;

/// 1 on the cells of buildings and 0 on the others, as a grid over the file.
pub(crate) fn buildings(
    source: &Raster,
    band: usize,
    ground: &Provisional,
    judging: Judging,
    on_progress: OnProgress,
) -> Result<(Cells, Vec<f64>)> {
    let cells = Cells::at_most(source, CELL)?;
    let heights = cells.means(source, band, ground.unit, on_progress)?;
    let (width, height) = cells.size;
    let mut above = Vec::with_capacity(heights.len());
    // Above the ground, so that the numbers stay small and the ground's own slope does not count.
    let mut standing = heights;
    for y in 0..height {
        for x in 0..width {
            let value = &mut standing[y * width + x];
            let (low, slope) = ground.under(cells.middle(x, y));
            above.push(judging.is_above(*value / ground.unit, low, slope));
            *value -= low;
        }
    }
    let cell = cells.width();
    let around = ((AROUND / cell).round() as usize).max(LEAST_AROUND);
    let smooth = smooth(&standing, cells.size, around);
    drop(standing);
    let middles: Vec<bool> = smooth.iter().zip(&above).map(|(a, b)| *a && *b).collect();
    let middles = opened(&middles, &cells, NARROW);
    let mut roofs = pieces_of(
        &middles,
        width,
        SMALLEST / (cells.lengths.0 * cells.lengths.1),
    );
    let steps = around + (GROWS / cell).ceil() as usize;
    grow(&mut roofs, &above, width, steps);
    let closed = closed(&roofs, &cells, NOTCH);
    let inside = surrounded(&closed, width);
    let roofs = (closed.iter().zip(&inside).zip(&above))
        .map(|((&closed, &inside), &above)| f64::from(u8::from((closed || inside) && above)))
        .collect();
    Ok((cells, roofs))
}

/// The cells around which the heights lie close to a plane. Half of the cells around have to have one.
fn smooth(heights: &[f64], (width, height): (usize, usize), around: usize) -> Vec<bool> {
    /// Sums over cells: how many, then of x, y, z, xx, xy, yy, xz, yz and zz.
    type Sums = [f64; 10];
    let least = (2 * around + 1).pow(2) as f64 / 2.0;
    let mut columns = vec![Sums::default(); width];
    let mut smooth = Vec::with_capacity(heights.len());
    let of = |x: usize, y: usize| -> Sums {
        let z = heights[y * width + x];
        if !z.is_finite() {
            return Sums::default();
        }
        // Whole numbers for x and y, so that what is added is taken away again without a rest.
        let (x, y) = (x as f64, y as f64);
        [1.0, x, y, z, x * x, x * y, y * y, x * z, y * z, z * z]
    };
    for y in 0..height {
        // Worked out anew for each row: sums that run on over a whole file would gather errors.
        columns.fill(Sums::default());
        for row in y.saturating_sub(around)..(y + around + 1).min(height) {
            for (x, column) in columns.iter_mut().enumerate() {
                for (sum, value) in column.iter_mut().zip(of(x, row)) {
                    *sum += value;
                }
            }
        }
        for x in 0..width {
            let mut sums = Sums::default();
            for column in &columns[x.saturating_sub(around)..(x + around + 1).min(width)] {
                for (sum, value) in sums.iter_mut().zip(column) {
                    *sum += value;
                }
            }
            smooth.push(sums[0] >= least && off_plane(&sums) < SMOOTH);
        }
    }
    smooth
}

/// How far heights lie from the plane that fits them best, as a standard deviation, from their sums.
fn off_plane(sums: &[f64; 10]) -> f64 {
    let [n, x, y, z, xx, xy, yy, xz, yz, zz] = *sums;
    let about = |both: f64, one: f64, other: f64| both / n - (one / n) * (other / n);
    let (xx, xy, yy) = (about(xx, x, x), about(xy, x, y), about(yy, y, y));
    let (xz, yz, zz) = (about(xz, x, z), about(yz, y, z), about(zz, z, z));
    let determinant = xx * yy - xy * xy;
    if determinant <= 0.0 {
        return f64::INFINITY;
    }
    let (a, b) = (
        (xz * yy - yz * xy) / determinant,
        (yz * xx - xz * xy) / determinant,
    );
    (zz - a * xz - b * yz).max(0.0).sqrt()
}

fn opened(marked: &[bool], cells: &Cells, radius: f64) -> Vec<bool> {
    let smaller = dilated(marked, cells, radius, true);
    dilated(&smaller, cells, radius, false)
}

fn closed(marked: &[bool], cells: &Cells, radius: f64) -> Vec<bool> {
    let larger = dilated(marked, cells, radius, false);
    dilated(&larger, cells, radius, true)
}

/// Grown by a disk, or shrunk by it.
fn dilated(marked: &[bool], cells: &Cells, radius: f64, shrinks: bool) -> Vec<bool> {
    let disk = Disk::new(radius, cells.lengths);
    let values: Vec<f64> = marked.iter().map(|&is| f64::from(u8::from(is))).collect();
    let spread = spread(&values, cells.size, &disk, !shrinks);
    spread.into_iter().map(|value| value > 0.5).collect()
}

/// The pieces of cells that touch at their sides and have at least so many cells.
fn pieces_of(marked: &[bool], width: usize, least: f64) -> Vec<bool> {
    let mut kept = vec![false; marked.len()];
    let mut seen = vec![false; marked.len()];
    let mut piece = Vec::new();
    for start in 0..marked.len() {
        if !marked[start] || seen[start] {
            continue;
        }
        piece.clear();
        piece.push(start);
        seen[start] = true;
        let mut next = 0;
        while let Some(&at) = piece.get(next) {
            next += 1;
            for beside in sides(at, width, marked.len()) {
                if marked[beside] && !seen[beside] {
                    seen[beside] = true;
                    piece.push(beside);
                }
            }
        }
        if piece.len() as f64 >= least {
            for &at in &piece {
                kept[at] = true;
            }
        }
    }
    kept
}

/// Grows cell by cell where `within` allows it, so that a gap stops it. Every other step goes over corners too, so that it reaches
/// about as far in every direction, and into the corners of a roof.
fn grow(marked: &mut [bool], within: &[bool], width: usize, steps: usize) {
    let mut edge: Vec<usize> = (0..marked.len()).filter(|&at| marked[at]).collect();
    for step in 0..steps {
        let mut next = Vec::new();
        for at in edge {
            let over_corners = (step % 2 == 0).then(|| corners(at, width, marked.len()));
            for beside in sides(at, width, marked.len()).chain(over_corners.into_iter().flatten()) {
                if within[beside] && !marked[beside] {
                    marked[beside] = true;
                    next.push(beside);
                }
            }
        }
        edge = next;
    }
}

/// The cells from which no way leads to the edge of the grid without crossing marked ones.
fn surrounded(marked: &[bool], width: usize) -> Vec<bool> {
    let count = marked.len();
    let mut inside: Vec<bool> = marked.iter().map(|is| !is).collect();
    let mut open: Vec<usize> = (0..count)
        .filter(|at| {
            at % width == 0 || at % width == width - 1 || *at < width || at + width >= count
        })
        .filter(|&at| !marked[at])
        .collect();
    for &at in &open {
        inside[at] = false;
    }
    while let Some(at) = open.pop() {
        for beside in sides(at, width, count) {
            if inside[beside] {
                inside[beside] = false;
                open.push(beside);
            }
        }
    }
    inside
}

/// The cells beside one, above, below, left and right of it.
fn sides(at: usize, width: usize, count: usize) -> impl Iterator<Item = usize> {
    let column = at % width;
    [
        (at >= width).then(|| at - width),
        (at + width < count).then_some(at + width),
        (column > 0).then(|| at - 1),
        (column + 1 < width).then_some(at + 1),
    ]
    .into_iter()
    .flatten()
}

/// The cells that touch one at a corner.
fn corners(at: usize, width: usize, count: usize) -> impl Iterator<Item = usize> {
    let column = at % width;
    let (above, below) = (at >= width, at + width < count);
    let (left, right) = (column > 0, column + 1 < width);
    [
        (above && left).then(|| at - width - 1),
        (above && right).then(|| at - width + 1),
        (below && left).then(|| at + width - 1),
        (below && right).then(|| at + width + 1),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(rows: &[&str]) -> (Vec<bool>, usize) {
        let cells = rows.iter().flat_map(|row| row.chars()).map(|it| it == '#');
        (cells.collect(), rows[0].len())
    }

    #[test]
    fn heights_on_a_slope_are_smooth_and_those_that_go_up_and_down_are_not() {
        let size = (20, 20);
        let slope = |x: usize, y: usize| 5.0 + 0.09 * x as f64 - 0.04 * y as f64;
        let heights = |rough: f64| -> Vec<f64> {
            (0..400)
                .map(|at| {
                    let (x, y) = (at % 20, at / 20);
                    slope(x, y) + if (x + y) % 2 == 0 { rough } else { -rough }
                })
                .collect()
        };
        // In a corner, too few cells lie around to say so.
        let inside = |smooth: Vec<bool>| -> Vec<bool> {
            let rows = smooth.chunks(20).skip(4).take(12);
            rows.flat_map(|row| row[4..16].to_vec()).collect()
        };
        assert!(inside(smooth(&heights(0.03), size, 4)).iter().all(|is| *is));
        assert!(!smooth(&heights(0.07), size, 4).iter().any(|is| *is));
    }

    #[test]
    fn a_cell_with_few_heights_around_it_is_not_smooth() {
        let mut heights = vec![f64::NAN; 400];
        for y in 0..20 {
            heights[y * 20..y * 20 + 10].fill(3.0);
        }
        let smooth = smooth(&heights, (20, 20), 4);
        assert!(smooth[10 * 20 + 5]);
        assert!(!smooth[10 * 20 + 13]);
    }

    #[test]
    fn only_pieces_large_enough_are_kept() {
        let (marked, width) = drawn(&["##...", "##..#", "....#"]);
        let (large, _) = drawn(&["##...", "##...", "....."]);
        assert_eq!(pieces_of(&marked, width, 3.0), large);
        assert_eq!(pieces_of(&marked, width, 2.0), marked);
    }

    #[test]
    fn growing_stops_at_a_gap_and_after_so_many_steps() {
        let (mut marked, width) = drawn(&["#......"]);
        let (within, _) = drawn(&["####.##"]);
        grow(&mut marked, &within, width, 2);
        assert_eq!(marked, drawn(&["###...."]).0);
        grow(&mut marked, &within, width, 9);
        assert_eq!(marked, drawn(&["####..."]).0);
    }

    #[test]
    fn growing_reaches_the_corners_of_a_roof() {
        let within = vec![true; 49];
        let mut marked = vec![false; 49];
        marked[24] = true;
        grow(&mut marked, &within, 7, 3);
        let row = |cells: &str| cells.to_owned();
        let shown: Vec<String> = (marked.chunks(7))
            .map(|cells| cells.iter().map(|is| if *is { '#' } else { '.' }).collect())
            .collect();
        let expected = [
            ".#####.", "#######", "#######", "#######", "#######", "#######", ".#####.",
        ];
        assert_eq!(shown, expected.map(row));
    }

    #[test]
    fn what_a_ring_surrounds_is_inside_and_a_bay_is_not() {
        let (marked, width) = drawn(&[".......", ".###.##", ".#.#.#.", ".###.##", "......."]);
        let inside = surrounded(&marked, width);
        let places: Vec<usize> = (0..inside.len()).filter(|&at| inside[at]).collect();
        assert_eq!(places, [2 * width + 2]);
    }
}
