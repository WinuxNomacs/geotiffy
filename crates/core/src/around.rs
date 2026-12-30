//! Statistics of the pixels within a distance of each one, on the ground: the tool "Around each pixel".
//!
//! The pixels whose middles lie within the distance count, those without data and those beyond the edge of the file left out. A
//! pixel without data stays without. Each statistic costs a few steps for each row of the circle, not one for each of its pixels:
//! sums run along the rows, the lowest and highest come from runs of the same width (van Herk, 1992; Gil and Werman, 1993), and the
//! median and the most common value are kept up to date as the circle moves along a row, in a tree of the ranks of the values.

use crate::error::{Error, Result};
use crate::measures::length_in_both;
use crate::numbers::Numbers;
use crate::raster::{Raster, Window};
use crate::relief::{Ground, Steps};

/// The most columns or rows on each side of a pixel that a circle reaches.
pub const FARTHEST_AROUND: usize = 100;

/// What is worked out from the pixels around each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Statistic {
    Mean,
    Median,
    Lowest,
    Highest,
    /// The highest less the lowest.
    Range,
    /// The standard deviation, over the count of the values.
    Spread,
    /// The value that most pixels have, the lowest of those that tie. Only for whole numbers, such as classes.
    MostCommon,
}

impl Statistic {
    pub const ALL: [Statistic; 7] = [
        Statistic::Mean,
        Statistic::Median,
        Statistic::Lowest,
        Statistic::Highest,
        Statistic::Range,
        Statistic::Spread,
        Statistic::MostCommon,
    ];

    /// Its name in commands, projects and Python.
    pub fn name(self) -> &'static str {
        match self {
            Statistic::Mean => "mean",
            Statistic::Median => "median",
            Statistic::Lowest => "lowest",
            Statistic::Highest => "highest",
            Statistic::Range => "range",
            Statistic::Spread => "spread",
            Statistic::MostCommon => "most-common",
        }
    }

    pub fn named(name: &str) -> Option<Statistic> {
        Statistic::ALL.into_iter().find(|it| it.name() == name)
    }

    /// In words, for the record of how a file was made.
    pub fn words(self) -> &'static str {
        match self {
            Statistic::MostCommon => "most common value",
            Statistic::Spread => "spread (standard deviation)",
            other => other.name(),
        }
    }

    /// Whether it gives values between those of the pixels, which classes cannot have.
    pub fn mixes(self) -> bool {
        self != Statistic::MostCommon
    }
}

/// The pixels within the distance of one, as the columns from it to the left and right in each row from `down` rows above it to
/// as many below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Circle {
    down: usize,
    /// For each row from the top, the first and the last column from the middle.
    spans: Vec<(isize, isize)>,
}

impl Circle {
    /// Of the pixels whose middles lie within `within` metres of the middle of one, with these steps to the next pixel. A pixel
    /// that is not square, or turned, makes it an ellipse in the grid.
    pub(crate) fn of(steps: &Steps, within: f64) -> Circle {
        // The distance of a step (u, v) squared is u² rr + 2 u v rb + v² bb.
        let (rr, rb, bb) = steps.gram();
        let size = rr * bb - rb * rb;
        let limit = within * within * (1.0 + 1e-9);
        // How far the ellipse reaches up and down, which is √(limit rr / size).
        let farthest = |length: f64| match length.is_finite() {
            true => length.floor().clamp(0.0, (1 << 20) as f64) as usize,
            false => 0,
        };
        let down = farthest((limit * rr / size).sqrt());
        let spans = (0..=2 * down)
            .map(|row| {
                let v = row as f64 - down as f64;
                let room = rb * rb * v * v - rr * (bb * v * v - limit);
                if room < 0.0 {
                    return (1, 0);
                }
                let (from, to) = ((-rb * v - room.sqrt()) / rr, (-rb * v + room.sqrt()) / rr);
                let clamp = |at: f64| at.clamp(-((1 << 20) as f64), (1 << 20) as f64);
                (clamp(from.ceil()) as isize, clamp(to.floor()) as isize)
            })
            .collect();
        Circle { down, spans }
    }

    /// The most columns or rows it reaches on each side.
    pub(crate) fn reach(&self) -> usize {
        (self.spans.iter())
            .flat_map(|&(from, to)| [from.unsigned_abs(), to.unsigned_abs()])
            .chain([self.down])
            .max()
            .unwrap_or(0)
    }
}

/// A statistic of the pixels within a distance of each one.
pub(crate) struct Neighbourhood {
    pub(crate) statistic: Statistic,
    /// In metres on the ground.
    pub(crate) within: f64,
    pub(crate) ground: Ground,
}

impl Neighbourhood {
    /// For a band of a raster, counted from 1, if its values allow the statistic.
    pub(crate) fn of(
        raster: &Raster,
        band: usize,
        statistic: Statistic,
        within: f64,
    ) -> Result<Neighbourhood> {
        let about = raster.number_band(band)?;
        let has_classes = about.palette.is_some() || raster.seems_classified();
        if has_classes && statistic.mixes() {
            return Err(Error::new(
                "the file holds classes, whose values cannot be mixed: the most common value suits them",
            ));
        }
        let is_whole = Numbers::named(&about.data_type).is_some_and(Numbers::is_whole);
        if statistic == Statistic::MostCommon && !(is_whole && about.conversion == (1.0, 0.0)) {
            return Err(Error::new(
                "the most common value is for bands of whole numbers, such as classes",
            ));
        }
        let neighbourhood = Neighbourhood {
            statistic,
            within,
            ground: Ground::of(raster),
        };
        neighbourhood.check()?;
        Ok(neighbourhood)
    }

    /// Whether it can be worked out, with what is wrong in words if not.
    pub(crate) fn check(&self) -> Result<()> {
        let within = self.within;
        if !(within.is_finite() && within > 0.0) {
            return Err(Error::new("the distance has to be a number above 0"));
        }
        let middle = self
            .ground
            .steps(self.ground.rows() as f64 / 2.0, (1.0, 1.0));
        let (across, down) = middle.lengths();
        let side = across.min(down);
        if within < side * (1.0 - 1e-9) {
            return Err(Error::new(format!(
                "the distance is less than the side of a pixel, {}",
                length_in_both((side * 100.0).round() / 100.0, f64::ceil)
            )));
        }
        let farthest = self.reach_in_rows();
        if farthest > FARTHEST_AROUND {
            let most = within * FARTHEST_AROUND as f64 / farthest as f64;
            return Err(Error::new(format!(
                "within {} the circle would reach {farthest} pixels on each side, and it reaches at most {FARTHEST_AROUND}: \
                 choose at most {}, or make the pixels larger first",
                length_in_both(within, f64::round),
                length_in_both(most.floor(), f64::floor)
            )));
        }
        Ok(())
    }

    /// How many pixels around one have a say in its value, in its row or column.
    pub(crate) fn reach(&self) -> usize {
        self.reach_in_rows().min(FARTHEST_AROUND)
    }

    /// The farthest the circle reaches, of rows spread over the grid.
    fn reach_in_rows(&self) -> usize {
        let rows = self.ground.rows();
        (0..=256)
            .map(|place| self.circle_at(rows as f64 * place as f64 / 256.0).reach())
            .max()
            .unwrap_or(0)
    }

    fn circle_at(&self, row: f64) -> Circle {
        Circle::of(&self.ground.steps(row, (1.0, 1.0)), self.within)
    }

    /// Fills `found` for the rows of `inner` from `first` on. `values` are those of all pixels in `around`, a window of the
    /// grid, and `inner` lies inside that window. A pixel without data is not a number.
    pub(crate) fn run(
        &self,
        values: &[f64],
        around: Window,
        inner: Window,
        first: usize,
        found: &mut [f64],
    ) {
        let size = (around.width, around.height);
        self.run_from(values, size, around.y as f64, inner, first, found);
    }

    /// The same for values of a window `size` large whose first row is `top` in the grid, which can lie above it.
    pub(crate) fn run_from(
        &self,
        values: &[f64],
        (width, _): (usize, usize),
        top: f64,
        inner: Window,
        first: usize,
        found: &mut [f64],
    ) {
        let start = inner.y + first;
        let rows = found.len() / inner.width;
        let circle_of = |row: usize| self.circle_at(top + row as f64 + 0.5);
        // Rows with the same circle are worked out together.
        let mut row = start;
        while row < start + rows {
            let circle = circle_of(row);
            let mut end = row + 1;
            while end < start + rows && circle_of(end) == circle {
                end += 1;
            }
            let columns = inner.x..inner.x + inner.width;
            let place = |y: usize, x: usize| (y - start) * inner.width + x - inner.x;
            around_rows(
                values,
                width,
                row..end,
                columns,
                &circle,
                self.statistic,
                &mut |y, x, value| found[place(y, x)] = value,
            );
            row = end;
        }
    }
}

/// The least share of the sum of a row that a part of it is taken from: below it, too few of the digits are the part's own.
const LEAST_SHARE: f64 = 1e-9;

/// The middle one of up to a thousand or so values spread over a window, those without data left out. 0 without any.
fn usual(values: &[f64]) -> f64 {
    let mut some: Vec<f64> = (values.iter().copied())
        .filter(|value| value.is_finite())
        .step_by((values.len() / 1000).max(1))
        .collect();
    let middle = some.len() / 2;
    match some.is_empty() {
        true => 0.0,
        false => *some.select_nth_unstable_by(middle, f64::total_cmp).1,
    }
}

/// Works out `statistic` for each pixel of `columns` in each row of `rows`, from `values`, those of a window `width` pixels wide,
/// row by row, in which a pixel without data is not a number. Gives what it finds to `found`.
pub(crate) fn around_rows(
    values: &[f64],
    width: usize,
    rows: std::ops::Range<usize>,
    columns: std::ops::Range<usize>,
    circle: &Circle,
    statistic: Statistic,
    found: &mut impl FnMut(usize, usize, f64),
) {
    let height = values.len() / width;
    // The rows of the window that each row of the circle reads, for a row of the result.
    let lines = |y: usize| {
        (circle.spans.iter().enumerate()).filter_map(move |(index, &span)| {
            let line = (y + index)
                .checked_sub(circle.down)
                .filter(|&line| line < height)?;
            Some((line, span))
        })
    };
    // The columns of a span around `x` that the window has.
    let within = |x: usize, (from, to): (isize, isize)| {
        let first = (x as isize + from).max(0);
        let last = (x as isize + to).min(width as isize - 1);
        (first <= last).then_some((first as usize, last as usize))
    };
    match statistic {
        Statistic::Mean | Statistic::Spread => {
            // Sums along each row, from a usual value of the window, which keeps the squares small. They start where the window
            // does, so a part read alone can differ from the whole in the last digits: summing each span in turn would cost
            // its width.
            let shift = usual(values);
            let source =
                rows.start.saturating_sub(circle.down)..(rows.end + circle.down).min(height);
            let mut sums = vec![[0.0; 4]; source.len() * (width + 1)];
            for (line, y) in source.clone().enumerate() {
                let sums = &mut sums[line * (width + 1)..][..width + 1];
                for x in 0..width {
                    let value = values[y * width + x] - shift;
                    let [count, sum, squares, others] = sums[x];
                    sums[x + 1] = match value.is_nan() {
                        true => [count, sum, squares, others],
                        false => [
                            count + 1.0,
                            sum + value,
                            squares + value * value,
                            others + f64::from(value != 0.0),
                        ],
                    };
                }
            }
            for y in rows {
                for x in columns.clone() {
                    if values[y * width + x].is_nan() {
                        found(y, x, f64::NAN);
                        continue;
                    }
                    let [mut count, mut sum, mut squares] = [0.0; 3];
                    for (line, span) in lines(y) {
                        let Some((first, last)) = within(x, span) else {
                            continue;
                        };
                        let sums = &sums[(line - source.start) * (width + 1)..];
                        let (before, after) = (sums[first], sums[last + 1]);
                        count += after[0] - before[0];
                        // Every value of the span is the usual one.
                        if after[3] == before[3] {
                            continue;
                        }
                        let of_span = after[2] - before[2];
                        // After a huge value in the row, little or nothing of a span is left in the difference: it is
                        // summed on its own. So it is after one that is not finite.
                        if of_span >= after[2] * LEAST_SHARE {
                            sum += after[1] - before[1];
                            squares += of_span;
                            continue;
                        }
                        for &value in &values[line * width + first..=line * width + last] {
                            if !value.is_nan() {
                                sum += value - shift;
                                squares += (value - shift).powi(2);
                            }
                        }
                    }
                    let mean = sum / count;
                    found(
                        y,
                        x,
                        match statistic {
                            Statistic::Mean => mean + shift,
                            _ => {
                                // What is left of the squares less the square of the mean after rounding is no spread.
                                let spread = squares / count - mean * mean;
                                match spread <= squares / count * 1e-12 {
                                    true => 0.0,
                                    false => spread.sqrt(),
                                }
                            }
                        },
                    );
                }
            }
        }
        Statistic::Lowest | Statistic::Highest | Statistic::Range => {
            let wants_lowest = statistic != Statistic::Highest;
            let wants_highest = statistic != Statistic::Lowest;
            let count = columns.len();
            let (mut lowest, mut highest) = (vec![0.0; count], vec![0.0; count]);
            let (mut run, mut ends) = (Vec::new(), (Vec::new(), Vec::new()));
            for y in rows {
                lowest.fill(f64::INFINITY);
                highest.fill(f64::NEG_INFINITY);
                for (line, span) in lines(y) {
                    let row = &values[line * width..][..width];
                    if wants_lowest {
                        runs(
                            row,
                            columns.clone(),
                            span,
                            f64::min,
                            f64::INFINITY,
                            &mut run,
                            &mut ends,
                        );
                        for (lowest, &found) in lowest.iter_mut().zip(&run) {
                            *lowest = lowest.min(found);
                        }
                    }
                    if wants_highest {
                        runs(
                            row,
                            columns.clone(),
                            span,
                            f64::max,
                            f64::NEG_INFINITY,
                            &mut run,
                            &mut ends,
                        );
                        for (highest, &found) in highest.iter_mut().zip(&run) {
                            *highest = highest.max(found);
                        }
                    }
                }
                for (place, x) in columns.clone().enumerate() {
                    let value = match values[y * width + x].is_nan() {
                        true => f64::NAN,
                        false => match statistic {
                            Statistic::Lowest => lowest[place],
                            Statistic::Highest => highest[place],
                            _ => highest[place] - lowest[place],
                        },
                    };
                    found(y, x, value);
                }
            }
        }
        Statistic::Median | Statistic::MostCommon => {
            let source =
                rows.start.saturating_sub(circle.down)..(rows.end + circle.down).min(height);
            let from = source.start * width;
            let read = &values[from..source.end * width];
            let mut order: Vec<usize> = (0..read.len()).filter(|&at| !read[at].is_nan()).collect();
            order.sort_unstable_by(|&one, &other| read[one].total_cmp(&read[other]));
            // Each pixel with data by its rank, or by the rank of its value for the most common one, where equal values share it.
            let mut rank = vec![usize::MAX; read.len()];
            let mut distinct: Vec<f64> = Vec::new();
            for (place, &at) in order.iter().enumerate() {
                rank[at] = match statistic {
                    Statistic::Median => place,
                    _ => {
                        if distinct.last() != Some(&read[at]) {
                            distinct.push(read[at]);
                        }
                        distinct.len() - 1
                    }
                };
            }
            let ranked = |line: usize, x: usize| rank[(line - source.start) * width + x];
            let value_of = |rank: usize| match statistic {
                Statistic::Median => read[order[rank]],
                _ => distinct[rank],
            };
            let mut tree = match statistic {
                Statistic::Median => Counts::new(order.len(), false),
                _ => Counts::new(distinct.len(), true),
            };
            let mut held: Vec<usize> = Vec::new();
            for y in rows {
                for at in held.drain(..) {
                    tree.add(at, -1);
                }
                let mut columns_of = columns.clone();
                let Some(start) = columns_of.next() else {
                    return;
                };
                for (line, span) in lines(y) {
                    if let Some((first, last)) = within(start, span) {
                        for x in first..=last {
                            let at = ranked(line, x);
                            if at != usize::MAX {
                                tree.add(at, 1);
                            }
                        }
                    }
                }
                for x in start..columns.end {
                    if x > start {
                        for (line, (from, to)) in lines(y) {
                            let leaving = x as isize - 1 + from;
                            let coming = x as isize + to;
                            if (0..width as isize).contains(&leaving) {
                                let at = ranked(line, leaving as usize);
                                if at != usize::MAX {
                                    tree.add(at, -1);
                                }
                            }
                            if (0..width as isize).contains(&coming) {
                                let at = ranked(line, coming as usize);
                                if at != usize::MAX {
                                    tree.add(at, 1);
                                }
                            }
                        }
                    }
                    if values[y * width + x].is_nan() {
                        found(y, x, f64::NAN);
                        continue;
                    }
                    let value = match statistic {
                        Statistic::Median => {
                            let count = tree.total() as usize;
                            let lower = value_of(tree.nth((count - 1) / 2));
                            match count % 2 {
                                1 => lower,
                                _ => (lower + value_of(tree.nth(count / 2))) / 2.0,
                            }
                        }
                        _ => value_of(tree.most()),
                    };
                    found(y, x, value);
                }
                // What is left in the tree is taken out before the next row.
                let last = columns.end - 1;
                for (line, span) in lines(y) {
                    if let Some((first, end)) = within(last, span) {
                        held.extend(
                            (first..=end)
                                .map(|x| ranked(line, x))
                                .filter(|&at| at != usize::MAX),
                        );
                    }
                }
            }
        }
    }
}

/// The lowest (or highest, as `better` chooses) of the values of `row` in `span` around each column of `columns`, into `run`. A
/// pixel without data, or beyond the row, counts as `worst`.
fn runs(
    row: &[f64],
    columns: std::ops::Range<usize>,
    (from, to): (isize, isize),
    better: fn(f64, f64) -> f64,
    worst: f64,
    run: &mut Vec<f64>,
    (before, after): &mut (Vec<f64>, Vec<f64>),
) {
    run.clear();
    if from > to {
        run.resize(columns.len(), worst);
        return;
    }
    let length = (to - from + 1) as usize;
    // The values from the first that the first column reads to the last that the last one does, in blocks of `length`: the best
    // of each block up to each place, and from each place to the end of its block.
    let first = columns.start as isize + from;
    let count = columns.len() + length - 1;
    let at = |place: usize| {
        let x = first + place as isize;
        match usize::try_from(x).ok().and_then(|x| row.get(x)) {
            Some(value) if !value.is_nan() => *value,
            _ => worst,
        }
    };
    before.clear();
    after.clear();
    before.resize(count, worst);
    after.resize(count, worst);
    for place in 0..count {
        before[place] = match place % length {
            0 => at(place),
            _ => better(before[place - 1], at(place)),
        };
    }
    for place in (0..count).rev() {
        after[place] = match place % length == length - 1 || place == count - 1 {
            true => at(place),
            false => better(after[place + 1], at(place)),
        };
    }
    run.extend((0..columns.len()).map(|place| better(after[place], before[place + length - 1])));
}

/// How many values of each rank are held, with the sums over ranges of ranks (Fenwick, 1994) and the most held in a range.
struct Counts {
    /// Fenwick's tree, from 1.
    sums: Vec<i64>,
    /// For the most common value: the most of each node of a tree over the ranks, with the leaves from `leaves` on. Empty for
    /// the median, which needs only the sums.
    most: Vec<i64>,
    leaves: usize,
    total: i64,
}

impl Counts {
    fn new(ranks: usize, keeps_most: bool) -> Counts {
        let leaves = ranks.max(1).next_power_of_two();
        Counts {
            sums: vec![0; ranks + 1],
            most: vec![0; if keeps_most { 2 * leaves } else { 0 }],
            leaves,
            total: 0,
        }
    }

    fn add(&mut self, rank: usize, change: i64) {
        self.total += change;
        let mut at = rank + 1;
        while at < self.sums.len() {
            self.sums[at] += change;
            at += at & at.wrapping_neg();
        }
        if self.most.is_empty() {
            return;
        }
        let mut node = self.leaves + rank;
        self.most[node] += change;
        while node > 1 {
            node /= 2;
            self.most[node] = self.most[2 * node].max(self.most[2 * node + 1]);
        }
    }

    fn total(&self) -> i64 {
        self.total
    }

    /// The rank of the held value with `before` held values below it.
    fn nth(&self, before: usize) -> usize {
        let (mut at, mut left) = (0, before as i64);
        let mut step = (self.sums.len() - 1).next_power_of_two();
        while step > 0 {
            let next = at + step;
            if next < self.sums.len() && self.sums[next] <= left {
                at = next;
                left -= self.sums[next];
            }
            step /= 2;
        }
        at
    }

    /// The lowest rank of those held most often.
    fn most(&self) -> usize {
        let best = self.most[1];
        let mut node = 1;
        while node < self.leaves {
            node = match self.most[2 * node] == best {
                true => 2 * node,
                false => 2 * node + 1,
            };
        }
        node - self.leaves
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each pixel by itself, from a list of the values around it.
    fn one_by_one(values: &[f64], width: usize, circle: &Circle, statistic: Statistic) -> Vec<f64> {
        let height = values.len() / width;
        let mut all = Vec::new();
        for y in 0..height {
            for x in 0..width {
                if values[y * width + x].is_nan() {
                    all.push(f64::NAN);
                    continue;
                }
                let mut seen = Vec::new();
                for (index, &(from, to)) in circle.spans.iter().enumerate() {
                    let line = y as isize + index as isize - circle.down as isize;
                    for column in x as isize + from..=x as isize + to {
                        if (0..height as isize).contains(&line)
                            && (0..width as isize).contains(&column)
                        {
                            let value = values[line as usize * width + column as usize];
                            if !value.is_nan() {
                                seen.push(value);
                            }
                        }
                    }
                }
                seen.sort_by(f64::total_cmp);
                let count = seen.len() as f64;
                let mean = seen.iter().sum::<f64>() / count;
                all.push(match statistic {
                    Statistic::Mean => mean,
                    Statistic::Median => match seen.len() % 2 {
                        1 => seen[seen.len() / 2],
                        _ => (seen[seen.len() / 2 - 1] + seen[seen.len() / 2]) / 2.0,
                    },
                    Statistic::Lowest => seen[0],
                    Statistic::Highest => seen[seen.len() - 1],
                    Statistic::Range => seen[seen.len() - 1] - seen[0],
                    Statistic::Spread => {
                        (seen.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / count)
                            .sqrt()
                    }
                    Statistic::MostCommon => {
                        let mut best = (0, f64::NAN);
                        let mut at = 0;
                        while at < seen.len() {
                            let same = seen[at..]
                                .iter()
                                .take_while(|&&value| value == seen[at])
                                .count();
                            if same > best.0 {
                                best = (same, seen[at]);
                            }
                            at += same;
                        }
                        best.1
                    }
                });
            }
        }
        all
    }

    fn all(values: &[f64], width: usize, circle: &Circle, statistic: Statistic) -> Vec<f64> {
        let height = values.len() / width;
        let mut found = vec![0.0; values.len()];
        around_rows(
            values,
            width,
            0..height,
            0..width,
            circle,
            statistic,
            &mut |y, x, value| {
                found[y * width + x] = value;
            },
        );
        found
    }

    fn circle(right: (f64, f64), below: (f64, f64), within: f64) -> Circle {
        Circle::of(&Steps::new(right, below), within)
    }

    #[test]
    fn each_statistic_is_that_of_a_list_of_the_values_around_with_gaps_and_edges() {
        let (width, height) = (23, 19);
        let values: Vec<f64> = (0..width * height)
            .map(|index| match index % 13 {
                5 => f64::NAN,
                // Few values, so that some are as common as others.
                _ => ((index * 37) % 7) as f64 + 100.0,
            })
            .collect();
        for circle in [
            circle((1.0, 0.0), (0.0, -1.0), 1.0),
            circle((2.0, 0.0), (0.0, -3.0), 7.5),
            circle((1.5, 0.8), (0.6, -1.2), 4.0),
        ] {
            for statistic in Statistic::ALL {
                let expected = one_by_one(&values, width, &circle, statistic);
                for (index, (found, expected)) in all(&values, width, &circle, statistic)
                    .into_iter()
                    .zip(expected)
                    .enumerate()
                {
                    assert!(
                        (found.is_nan() && expected.is_nan()) || (found - expected).abs() < 1e-9,
                        "{statistic:?} at {}, {}: {found} {expected}",
                        index % width,
                        index / width
                    );
                }
            }
        }
    }

    #[test]
    fn some_rows_and_columns_are_the_same_as_in_the_whole() {
        let (width, height) = (31, 27);
        let values: Vec<f64> = (0..width * height)
            .map(|index| match index % 17 {
                3 => f64::NAN,
                _ => ((index * 53) % 11) as f64,
            })
            .collect();
        let circle = circle((1.0, 0.0), (0.0, -1.0), 3.5);
        for statistic in Statistic::ALL {
            let whole = all(&values, width, &circle, statistic);
            let (rows, columns) = (9..20, 6..25);
            let mut seen = 0;
            around_rows(
                &values,
                width,
                rows,
                columns,
                &circle,
                statistic,
                &mut |y, x, value| {
                    let expected = whole[y * width + x];
                    assert!(
                        (value.is_nan() && expected.is_nan()) || (value - expected).abs() < 1e-9,
                        "{statistic:?} at {x}, {y}: {value} {expected}"
                    );
                    seen += 1;
                },
            );
            assert_eq!(seen, 11 * 19);
        }
    }

    #[test]
    fn a_circle_holds_the_pixels_whose_middles_lie_within_the_distance() {
        let round = circle((1.0, 0.0), (0.0, -1.0), 2.0);
        assert_eq!(round.down, 2);
        assert_eq!(round.spans, vec![(0, 0), (-1, 1), (-2, 2), (-1, 1), (0, 0)]);
        // Pixels twice as wide as high reach half as many columns.
        let wide = circle((2.0, 0.0), (0.0, -1.0), 2.0);
        assert_eq!(wide.spans, vec![(0, 0), (0, 0), (-1, 1), (0, 0), (0, 0)]);
        assert_eq!(circle((1.0, 0.0), (0.0, -1.0), 1.0).reach(), 1);

        // On a sheared grid, whose rows lean, the ellipse leans with them.
        let (right, below, within) = ((6.0, 2.5), (3.0, -4.0), 20.0);
        let sheared = circle(right, below, within);
        let (rr, rb, bb) = Steps::new(right, below).gram();
        for v in -12_isize..=12 {
            for u in -12_isize..=12 {
                let (across, down) = (u as f64, v as f64);
                let is_within = across * across * rr + 2.0 * across * down * rb + down * down * bb
                    <= within * within;
                let row = v + sheared.down as isize;
                let span = usize::try_from(row)
                    .ok()
                    .and_then(|row| sheared.spans.get(row));
                let is_held = span.is_some_and(|&(from, to)| (from..=to).contains(&u));
                assert_eq!(is_held, is_within, "{u}, {v}");
            }
        }
    }

    /// In degrees, a pixel is narrower on the ground the farther north it lies, so rows have circles of their own.
    #[test]
    fn rows_whose_circles_differ_are_each_worked_out_with_their_own() {
        let mut crs = gdal::spatial_ref::SpatialRef::from_epsg(4326).unwrap();
        crs.set_axis_mapping_strategy(gdal::spatial_ref::AxisMappingStrategy::TraditionalGisOrder);
        let (width, height) = (40, 400);
        // From 80 degrees north to 70, where a pixel is about 480 and 950 m wide, and 2.8 km high.
        let transform = [10.0, 0.025, 0.0, 80.0, 0.0, -0.025];
        let values: Vec<f64> = (0..width * height)
            .map(|index| match index % 19 {
                5 => f64::NAN,
                _ => ((index * 37) % 13) as f64,
            })
            .collect();
        let whole = Window {
            x: 0,
            y: 0,
            width,
            height,
        };
        for statistic in [Statistic::Mean, Statistic::Median, Statistic::Range] {
            let neighbourhood = Neighbourhood {
                statistic,
                within: 5000.0,
                ground: Ground::under(Some(&crs), transform, (width, height)),
            };
            let mut found = vec![0.0; width * height];
            neighbourhood.run_from(&values, (width, height), 0.0, whole, 0, &mut found);
            let mut circles: Vec<Circle> = Vec::new();
            for y in 0..height {
                let circle = neighbourhood.circle_at(y as f64 + 0.5);
                assert!(neighbourhood.reach() >= circle.reach(), "row {y}");
                if !circles.contains(&circle) {
                    circles.push(circle.clone());
                }
                let expected = &mut |row: usize, x: usize, value: f64| {
                    let at = found[row * width + x];
                    assert!(
                        (at.is_nan() && value.is_nan()) || (at - value).abs() < 1e-9,
                        "{statistic:?} at {x}, {row}: {at} {value}"
                    );
                };
                around_rows(
                    &values,
                    width,
                    y..y + 1,
                    0..width,
                    &circle,
                    statistic,
                    expected,
                );
            }
            assert!(circles.len() >= 4, "{}", circles.len());
        }
    }
}
