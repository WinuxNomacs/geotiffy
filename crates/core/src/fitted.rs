//! A surface fitted to the heights around each pixel, for slope and curvature over a distance.
//!
//! As Esri's Surface Parameters and GRASS's `r.param.scale` do it: a quadratic, `z = a s² + b t² + c s t + d s + e t + f`, fitted
//! by least squares to the heights of a window that reaches as many columns and rows on each side of the pixel. Pixels without
//! data, and those beyond the edge of the file, do not count. The sums the fit needs are made across each row first and then
//! down, so a wide window costs its width and its height for each pixel, not their product.

use std::ops::Range;

/// The most columns or rows on each side of a pixel that a fit reaches.
pub const FARTHEST_FIT: usize = 100;

/// How far a fit reaches from a pixel, in columns and in rows, on each side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reach {
    pub(crate) across: usize,
    pub(crate) down: usize,
}

impl Reach {
    /// How many pixels its window holds.
    fn pixels(self) -> usize {
        (2 * self.across + 1) * (2 * self.down + 1)
    }
}

/// The fitted surface at the middle of a pixel, in steps of one column to the right and one row down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fit {
    /// How much it rises with each step to the right and down.
    pub(crate) rises: (f64, f64),
    /// How fast that changes: to the right with each step to the right, down with each step down, and to the right with each
    /// step down.
    pub(crate) bends: (f64, f64, f64),
}

/// The powers of `s` and `t` in each term of the quadratic, in the order of `a` to `f`.
const TERMS: [(usize, usize); 6] = [(2, 0), (0, 2), (1, 1), (1, 0), (0, 1), (0, 0)];

/// The sums of the pixels with data, each times `s` and `t` to these powers, that the fit needs: every pair up to the fourth
/// power.
fn moment(p: usize, q: usize) -> usize {
    // Ordered by p, then q, with p + q at most 4.
    let before: usize = (0..p).map(|p| 5 - p).sum();
    before + q
}
const MOMENTS: usize = 15;

/// Fits the surface for each pixel of `columns` in each row of `rows`, from `values`, those of a window `width` pixels wide,
/// row by row, in which a pixel without data is not a number. Gives what it finds row by row to `found`, `None` where the
/// pixel has no data, or too few of those around it have data for a fit.
pub(crate) fn fit_rows(
    values: &[f64],
    width: usize,
    rows: Range<usize>,
    columns: Range<usize>,
    reach: Reach,
    found: &mut impl FnMut(usize, usize, Option<Fit>),
) {
    let height = values.len() / width;
    let Reach { across, down } = reach;
    let (sides, tops) = (across as f64, down as f64);
    // The powers of s and t at each step from the middle, from -reach to reach.
    let powers = |reach: usize, side: f64| -> Vec<[f64; 5]> {
        (0..=2 * reach)
            .map(|step| {
                let at = (step as f64 - reach as f64) / side;
                [1.0, at, at * at, at * at * at, at * at * at * at]
            })
            .collect()
    };
    let (of_s, of_t) = (powers(across, sides), powers(down, tops));
    let source = rows.start.saturating_sub(down)..(rows.end + down).min(height);
    let count = columns.len();
    // Across: for each row of `source` and each column, the sums of the pixels with data times s⁰ to s⁴, and of their heights
    // times s⁰ to s².
    let mut with_data = vec![[0.0; 5]; source.len() * count];
    let mut heights = vec![[0.0; 3]; source.len() * count];
    let mut is_full = true;
    for (line, y) in source.clone().enumerate() {
        let row = &values[y * width..][..width];
        for (place, x) in columns.clone().enumerate() {
            let (mut sums, mut weighed) = ([0.0; 5], [0.0; 3]);
            for (step, power) in of_s.iter().enumerate() {
                let Some(from) = (x + step).checked_sub(across).filter(|&from| from < width) else {
                    is_full = false;
                    continue;
                };
                let value = row[from];
                if value.is_nan() {
                    is_full = false;
                    continue;
                }
                for (sum, power) in sums.iter_mut().zip(power) {
                    *sum += power;
                }
                for (sum, power) in weighed.iter_mut().zip(power) {
                    *sum += value * power;
                }
            }
            with_data[line * count + place] = sums;
            heights[line * count + place] = weighed;
        }
    }
    let full = solution(&full_moments(&of_s, &of_t));
    let least = reach.pixels().div_ceil(4);
    for y in rows {
        for (place, x) in columns.clone().enumerate() {
            if values[y * width + x].is_nan() {
                found(y, x, None);
                continue;
            }
            // Down: the sums of the window, each times t to its power.
            let mut moments = [0.0; MOMENTS];
            let mut sums = [0.0; 6];
            let needs_moments = !is_full || y < down || y + down >= height;
            for (step, power) in of_t.iter().enumerate() {
                let Some(from) = (y + step).checked_sub(down).filter(|&from| from < height) else {
                    continue;
                };
                let line = from - source.start;
                let across = &with_data[line * count + place];
                let weighed = &heights[line * count + place];
                if needs_moments {
                    for p in 0..=4 {
                        for q in 0..=4 - p {
                            moments[moment(p, q)] += across[p] * power[q];
                        }
                    }
                }
                for (sum, &(p, q)) in sums.iter_mut().zip(&TERMS) {
                    *sum += weighed[p] * power[q];
                }
            }
            let pixels = match needs_moments {
                true => moments[moment(0, 0)] as usize,
                false => reach.pixels(),
            };
            let coefficients = if pixels == reach.pixels() {
                full.as_ref().map(|inverse| times(inverse, &sums))
            } else if pixels < least {
                None
            } else {
                solved(normal(&moments), sums)
            };
            let fit = coefficients.map(|[a, b, c, d, e, _]| Fit {
                rises: (d / sides, e / tops),
                bends: (
                    2.0 * a / (sides * sides),
                    2.0 * b / (tops * tops),
                    c / (sides * tops),
                ),
            });
            found(y, x, fit);
        }
    }
}

/// The surface fitted to a pixel and the eight around it, given row by row, as Evans (1979) fits it: the same as
/// [`fit_rows`] reaching one pixel, in closed form.
pub(crate) fn fit_square(heights: &[f64; 9]) -> Fit {
    let [z1, z2, z3, z4, z5, z6, z7, z8, z9] = *heights;
    let a = (z1 + z3 + z4 + z6 + z7 + z9) / 6.0 - (z2 + z5 + z8) / 3.0;
    let b = (z1 + z2 + z3 + z7 + z8 + z9) / 6.0 - (z4 + z5 + z6) / 3.0;
    let c = (z1 - z3 - z7 + z9) / 4.0;
    let d = (z3 + z6 + z9 - z1 - z4 - z7) / 6.0;
    let e = (z7 + z8 + z9 - z1 - z2 - z3) / 6.0;
    Fit {
        rises: (d, e),
        bends: (2.0 * a, 2.0 * b, c),
    }
}

/// The sums of a whole window.
fn full_moments(of_s: &[[f64; 5]], of_t: &[[f64; 5]]) -> [f64; MOMENTS] {
    let mut moments = [0.0; MOMENTS];
    for s in of_s {
        for t in of_t {
            for p in 0..=4 {
                for q in 0..=4 - p {
                    moments[moment(p, q)] += s[p] * t[q];
                }
            }
        }
    }
    moments
}

/// The equations of least squares: what each term times each other gives, summed over the pixels with data.
fn normal(moments: &[f64; MOMENTS]) -> [[f64; 6]; 6] {
    let mut matrix = [[0.0; 6]; 6];
    for (i, &(p, q)) in TERMS.iter().enumerate() {
        for (j, &(r, s)) in TERMS.iter().enumerate() {
            matrix[i][j] = moments[moment(p + r, q + s)];
        }
    }
    matrix
}

/// The inverse of the equations for a whole window, which every pixel far enough from gaps and edges shares.
fn solution(moments: &[f64; MOMENTS]) -> Option<[[f64; 6]; 6]> {
    let matrix = normal(moments);
    let mut inverse = [[0.0; 6]; 6];
    for (column, unit) in (0..6).map(|index| {
        let mut unit = [0.0; 6];
        unit[index] = 1.0;
        (index, unit)
    }) {
        let solved = solved(matrix, unit)?;
        for (row, value) in solved.into_iter().enumerate() {
            inverse[row][column] = value;
        }
    }
    Some(inverse)
}

fn times(matrix: &[[f64; 6]; 6], vector: &[f64; 6]) -> [f64; 6] {
    matrix.map(|row| row.iter().zip(vector).map(|(a, b)| a * b).sum())
}

/// Solves the equations by Gauss's elimination with the largest pivot. `None` when the pixels with data cannot fix the
/// surface, as when they all lie in one row.
fn solved(mut matrix: [[f64; 6]; 6], mut sums: [f64; 6]) -> Option<[f64; 6]> {
    let largest = (0..6)
        .map(|index| matrix[index][index].abs())
        .fold(0.0, f64::max);
    for column in 0..6 {
        let pivot = (column..6)
            .max_by(|&a, &b| matrix[a][column].abs().total_cmp(&matrix[b][column].abs()))?;
        if matrix[pivot][column].abs() <= largest * 1e-12 {
            return None;
        }
        matrix.swap(column, pivot);
        sums.swap(column, pivot);
        for row in column + 1..6 {
            let factor = matrix[row][column] / matrix[column][column];
            for index in column..6 {
                matrix[row][index] -= factor * matrix[column][index];
            }
            sums[row] -= factor * sums[column];
        }
    }
    let mut solution = [0.0; 6];
    for row in (0..6).rev() {
        let rest: f64 = (row + 1..6)
            .map(|index| matrix[row][index] * solution[index])
            .sum();
        solution[row] = (sums[row] - rest) / matrix[row][row];
    }
    Some(solution)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fits each pixel by itself, from every pixel of its window with data.
    fn one_by_one(values: &[f64], width: usize, x: usize, y: usize, reach: Reach) -> Option<Fit> {
        let height = values.len() / width;
        if values[y * width + x].is_nan() {
            return None;
        }
        let mut matrix = [[0.0; 6]; 6];
        let mut sums = [0.0; 6];
        let mut count = 0;
        for row in y.saturating_sub(reach.down)..(y + reach.down + 1).min(height) {
            for column in x.saturating_sub(reach.across)..(x + reach.across + 1).min(width) {
                let value = values[row * width + column];
                if value.is_nan() {
                    continue;
                }
                count += 1;
                let s = (column as f64 - x as f64) / reach.across as f64;
                let t = (row as f64 - y as f64) / reach.down as f64;
                let terms = [s * s, t * t, s * t, s, t, 1.0];
                for i in 0..6 {
                    for j in 0..6 {
                        matrix[i][j] += terms[i] * terms[j];
                    }
                    sums[i] += terms[i] * value;
                }
            }
        }
        if count < reach.pixels().div_ceil(4) {
            return None;
        }
        let [a, b, c, d, e, _] = solved(matrix, sums)?;
        let (sides, tops) = (reach.across as f64, reach.down as f64);
        Some(Fit {
            rises: (d / sides, e / tops),
            bends: (
                2.0 * a / (sides * sides),
                2.0 * b / (tops * tops),
                c / (sides * tops),
            ),
        })
    }

    fn all(values: &[f64], width: usize, reach: Reach) -> Vec<Option<Fit>> {
        let height = values.len() / width;
        let mut fits = Vec::new();
        fit_rows(
            values,
            width,
            0..height,
            0..width,
            reach,
            &mut |_, _, fit| fits.push(fit),
        );
        fits
    }

    fn close(one: Option<Fit>, other: Option<Fit>, at: (usize, usize)) {
        match (one, other) {
            (None, None) => {}
            (Some(one), Some(other)) => {
                let numbers = |fit: Fit| {
                    [
                        fit.rises.0,
                        fit.rises.1,
                        fit.bends.0,
                        fit.bends.1,
                        fit.bends.2,
                    ]
                };
                for (one, other) in numbers(one).into_iter().zip(numbers(other)) {
                    assert!(
                        (one - other).abs() < 1e-7 * (1.0 + other.abs()),
                        "{at:?}: {one} {other}"
                    );
                }
            }
            _ => panic!("{at:?}: {one:?} {other:?}"),
        }
    }

    #[test]
    fn a_fit_is_the_same_as_fitting_each_pixel_by_itself_with_gaps_and_edges() {
        let (width, height) = (29, 23);
        let values: Vec<f64> = (0..width * height)
            .map(|index| match index % 11 {
                4 => f64::NAN,
                _ => 300.0 + ((index * 37) % 101) as f64 / 7.0,
            })
            .collect();
        for reach in [
            Reach { across: 1, down: 1 },
            Reach { across: 3, down: 2 },
            Reach { across: 5, down: 7 },
        ] {
            for (index, fit) in all(&values, width, reach).into_iter().enumerate() {
                let (x, y) = (index % width, index / width);
                close(fit, one_by_one(&values, width, x, y, reach), (x, y));
            }
        }
    }

    #[test]
    fn a_fit_of_columns_away_from_the_sides_is_cut_by_the_top_and_bottom_as_well() {
        // Without gaps and away from the sides, only the top and bottom rows cut a window.
        let (width, height) = (25, 19);
        let values: Vec<f64> = (0..width * height)
            .map(|index| 50.0 + ((index * 53) % 97) as f64 / 3.0)
            .collect();
        let reach = Reach { across: 4, down: 3 };
        let columns = reach.across..width - reach.across;
        let mut fits = Vec::new();
        fit_rows(
            &values,
            width,
            0..height,
            columns,
            reach,
            &mut |y, x, fit| fits.push((x, y, fit)),
        );
        assert_eq!(fits.len(), (width - 2 * reach.across) * height);
        for (x, y, fit) in fits {
            close(fit, one_by_one(&values, width, x, y, reach), (x, y));
        }
    }

    #[test]
    fn a_quadratic_surface_is_found_as_it_is() {
        let (width, height) = (31, 27);
        let surface =
            |x: f64, y: f64| 0.03 * x * x - 0.02 * y * y + 0.05 * x * y + 1.5 * x - 0.7 * y + 120.0;
        let values: Vec<f64> = (0..width * height)
            .map(|index| surface((index % width) as f64, (index / width) as f64))
            .collect();
        let reach = Reach { across: 4, down: 6 };
        for (index, fit) in all(&values, width, reach).into_iter().enumerate() {
            let (x, y) = ((index % width) as f64, (index / width) as f64);
            let expected = Fit {
                rises: (0.06 * x + 0.05 * y + 1.5, -0.04 * y + 0.05 * x - 0.7),
                bends: (0.06, -0.04, 0.05),
            };
            close(fit, Some(expected), (index % width, index / width));
        }
    }

    #[test]
    fn the_fit_of_a_square_is_that_of_a_window_reaching_one_pixel() {
        let heights = [3.0, 7.5, 2.0, 9.0, 4.0, 1.5, 6.0, 8.0, 5.5];
        let fits = all(&heights, 3, Reach { across: 1, down: 1 });
        close(Some(fit_square(&heights)), fits[4], (1, 1));
    }

    #[test]
    fn a_pixel_with_too_few_around_it_has_no_fit() {
        // One row of data in a window three rows high cannot say how the surface bends down.
        let width = 9;
        let mut values = vec![f64::NAN; width * 5];
        values[2 * width..3 * width].fill(4.0);
        let fits = all(&values, width, Reach { across: 3, down: 1 });
        assert!(fits.iter().all(Option::is_none));
    }
}
