//! Lining up a surface with another of the same ground, such as two flights over a site: the shift that makes their slopes agree,
//! and a copy moved by it, whose heights can also be brought onto those of the other where the ground did not change.
//!
//! Slopes are compared rather than heights, since a survey that lies too high or too low has the same slopes. In samples spread
//! over the overlap, the shift is looked for at whole pixels, from coarse to fine, and then to a part of a pixel by least squares.
//! Samples that disagree, such as where the ground changed, are left out.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use crate::convert::{ConvertOptions, Plan, about_making, pixel_size, write_new};
use crate::cut::Outlines;
use crate::error::{Error, Result};
use crate::formula::{Formula, Named};
use crate::job::{OnProgress, report};
use crate::made_by::Setting;
use crate::placed::Affine;
use crate::raster::{Raster, Window};
use crate::task::{Task, planned, values_together};
use crate::within::Within;

/// The farthest shift that is looked for, in pixels, unless another is chosen: a 32nd of the shorter side of the overlap, and
/// at most this.
const USUAL_FARTHEST: f64 = 64.0;
const LEAST_FARTHEST: f64 = 2.0;
/// Farther shifts take samples so large that few fit.
pub const MOST_FARTHEST: f64 = 256.0;

/// At each level from coarse to fine, the shift is looked for this many pixels around the last one.
const COARSE_REACH: usize = 4;
const FINE_REACH: i64 = 2;
/// The samples across and down, at most.
const MOST_SAMPLES: usize = 8;
/// Of each surface, in all samples together.
const MOST_PIXELS_READ: usize = 24_000_000;
/// How far a sample may lie from the others to agree with them, in pixels.
const AGREEING: f64 = 0.5;
const LEAST_AGREEING: usize = 3;
/// A sample is left out when its slopes differ by more than this part of their own size once it is moved, or when they say
/// less than this about one direction than about the other.
const MOST_MISMATCH: f64 = 0.5;
const LEAST_RELIEF: f64 = 0.01;
/// More differences of height than this are thinned out before their median is taken.
const MOST_DIFFERENCES: usize = 4_000_000;

/// What [`Raster::find_shift`] finds.
#[derive(Debug, Clone, PartialEq)]
pub struct Shift {
    /// What the surface is moved by to lie on the other: across and down, in its pixels.
    pub pixels: (f64, f64),
    /// The same towards the east and the north, in the unit of its coordinate system.
    pub distance: (f64, f64),
    /// That unit, such as "metre", unless the surface has no coordinate system or it has no name.
    pub unit: Option<String>,
    /// The samples with enough relief to say something, and those of them that agree on the shift.
    pub samples: usize,
    pub agreeing: usize,
    /// How far those that agree lie from the shift, on average, in pixels.
    pub spread: f64,
}

impl Shift {
    /// Whether it is so far that slopes show as cut and fill that is not there: by more than a fifth of a pixel.
    pub fn matters(&self) -> bool {
        self.pixels.0.hypot(self.pixels.1) > 0.2
    }
}

/// How to line up a surface.
#[derive(Debug, Clone, Default)]
pub struct LineUp {
    /// The farthest shift that is looked for, in the unit of the coordinate system of the surface. Without it, a 32nd of the
    /// shorter side of the overlap, and at most 64 pixels.
    pub farthest: Option<f64>,
    /// Ground that did not change between the surveys, where the heights of both are compared. The median difference is taken
    /// off the heights of the copy.
    pub unchanged: Option<Outlines>,
}

/// What [`line_up`] has written.
#[derive(Debug, Clone, PartialEq)]
pub struct LinedUp {
    pub shift: Shift,
    /// How much higher the surface lay than the other on the unchanged ground, which was taken off its heights.
    pub height: Option<f64>,
    /// The pixels of unchanged ground that the heights were compared on.
    pub unchanged_pixels: usize,
}

impl Raster {
    /// What a band of this surface is to be moved by to lie on a band of another surface of the same ground, found from their
    /// slopes. The other is brought onto the pixels of this one.
    pub fn find_shift(
        &self,
        band: usize,
        other: &Raster,
        other_band: usize,
        farthest: Option<f64>,
        on_progress: OnProgress,
    ) -> Result<Shift> {
        find(self, band, other, other_band, farthest, on_progress)
            .map_err(|error| about_making(error, format_args!("cannot line up the surfaces")))
    }
}

/// Writes a copy of a band of a surface that lies on another surface of the same ground: its pixels are those of the surface,
/// moved by the shift that [`Raster::find_shift`] finds. With unchanged ground, its heights are moved too. Of the options, those
/// count that say how the file is stored.
#[allow(clippy::too_many_arguments)]
pub fn line_up(
    source: &Raster,
    band: usize,
    other: &Raster,
    other_band: usize,
    how: &LineUp,
    result: &Path,
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<LinedUp> {
    let mut write = || {
        let moves = options.cut.is_some()
            || options.crs.is_some()
            || options.pixel_size.is_some()
            || options.like.is_some()
            || options.resampling.is_some()
            || options.fill_gaps.is_some()
            || options.numbers.is_some()
            || !options.bands.is_empty();
        if moves {
            return Err(Error::new(
                "a lined up copy keeps the pixels of its surface: it takes no area, coordinate system, pixel size or kind of number of its own",
            ));
        }
        let sources: Vec<&Path> = [source, other]
            .map(|raster| raster.info().path.as_path())
            .into_iter()
            .chain(options.made_from.iter().map(PathBuf::as_path))
            .collect();
        let options = &options.for_file(result)?;
        let mut lined_up = None;
        write_new(&sources, result, options.overwrite, |new| {
            let finding = &mut |done| on_progress(done * 0.2);
            let shift = find(source, band, other, other_band, how.farthest, finding)?;
            let own = ConvertOptions {
                bands: vec![band],
                ..Default::default()
            };
            let mut plan = Plan::of(&[source], None, &own, false)?;
            let number = crate::identify::number_text;
            let unit = shift
                .unit
                .as_deref()
                .map_or_else(String::new, |unit| format!(" {unit}"));
            let recording = options
                .recording("lineup", &[source, other])
                .with_first(vec![
                    said("Band", band.to_string()),
                    said("Band of the other surface", other_band.to_string()),
                    said(
                        "Farthest",
                        how.farthest.map_or_else(
                            || "as far as found".to_owned(),
                            |far| format!("{} pixels", number(far)),
                        ),
                    ),
                    said(
                        "Shift",
                        format!(
                            "{}{unit} east, {}{unit} north",
                            number(shift.distance.0),
                            number(shift.distance.1)
                        ),
                    ),
                ]);
            if options.record {
                plan.record(recording.clone());
            }
            plan.move_by(shift.pixels);
            plan.check_room(new, options.compression)?;
            let Some(unchanged) = &how.unchanged else {
                plan.write(new, options, &mut |done| on_progress(0.2 + done * 0.8))?;
                lined_up = Some(LinedUp {
                    shift,
                    height: None,
                    unchanged_pixels: 0,
                });
                return Ok(());
            };
            let aside = plan.write_aside(new, &mut |done| on_progress(0.2 + done * 0.3))?;
            let moved = Raster::open(&aside)?;
            let comparing = &mut |done| on_progress(0.5 + done * 0.1);
            let (height, pixels) = difference(&moved, other, other_band, unchanged, comparing)?;
            let formula = match height < 0.0 {
                true => format!("a + {}", -height),
                false => format!("a - {height}"),
            };
            let formula = Formula::parse(&formula).expect("a number is a formula");
            let files = [Named {
                name: "a",
                raster: &moved,
            }];
            let stored = ConvertOptions {
                compression: options.compression,
                layout: options.layout,
                format: options.format,
                xyz: options.xyz,
                ..Default::default()
            };
            let mut plan = planned(&Task::Calculate(formula), &files, &stored)?;
            if options.record {
                let outlines = match unchanged.list.len() {
                    1 => "inside 1 outline".to_owned(),
                    count => format!("inside {count} outlines"),
                };
                plan.record(recording.with(
                    "Heights moved by",
                    format!(
                        "{}, the median difference on unchanged ground {outlines}",
                        number(-height)
                    ),
                ));
            }
            plan.write(new, &stored, &mut |done| on_progress(0.6 + done * 0.4))?;
            lined_up = Some(LinedUp {
                shift,
                height: Some(height),
                unchanged_pixels: pixels,
            });
            Ok(())
        })?;
        Ok(lined_up.expect("it is known once the file is written"))
    };
    write().map_err(|error| {
        let doing = format_args!("cannot write a lined up copy to {}", result.display());
        about_making(error, doing)
    })
}

fn said(name: &str, value: String) -> Setting {
    Setting {
        name: name.to_owned(),
        value,
    }
}

/// The median of how much higher the first surface lies than the other inside the outlines, and how many pixels say so.
fn difference(
    surface: &Raster,
    other: &Raster,
    other_band: usize,
    unchanged: &Outlines,
    on_progress: OnProgress,
) -> Result<(f64, usize)> {
    let within = Within::new(&[(surface, 1), (other, other_band)], false, Some(unchanged))?;
    let (mut differences, mut every, mut seen) = (Vec::new(), 1, 0);
    within.each_row(on_progress, &mut |row| {
        let pairs = row.bands[0].iter().zip(row.bands[1]);
        for ((own, other), inside) in pairs.zip(row.inside) {
            if !*inside || own.is_nan() || other.is_nan() {
                continue;
            }
            if seen % every == 0 {
                differences.push(own - other);
                if differences.len() >= MOST_DIFFERENCES {
                    // An even spread of them, also of those still to come.
                    let mut index = 0;
                    differences.retain(|_| {
                        index += 1;
                        index % 2 == 1
                    });
                    every *= 2;
                }
            }
            seen += 1;
        }
        Ok(())
    })?;
    if differences.is_empty() {
        return Err(Error::new(
            "the unchanged ground holds no pixels where both surfaces have data",
        ));
    }
    Ok((median(&mut differences), seen))
}

/// Of an even count, the mean of the two in the middle. The values are reordered.
pub(crate) fn median(values: &mut [f64]) -> f64 {
    let (count, middle) = (values.len(), values.len() / 2);
    let (lower, &mut at, _) = values.select_nth_unstable_by(middle, f64::total_cmp);
    match count % 2 {
        1 => at,
        _ => (at + lower.iter().copied().fold(f64::NEG_INFINITY, f64::max)) / 2.0,
    }
}

fn find(
    source: &Raster,
    band: usize,
    other: &Raster,
    other_band: usize,
    farthest: Option<f64>,
    on_progress: OnProgress,
) -> Result<Shift> {
    source.number_band(band)?;
    other.number_band(other_band)?;
    let Some(transform) = source.transform() else {
        return Err(Error::new(
            "the surface does not say where it lies, so it cannot be lined up with another",
        ));
    };
    if other.transform().is_none() {
        return Err(Error::new(
            "the other surface does not say where it lies, so nothing can be lined up with it",
        ));
    }
    let bands = [(source, band), (other, other_band)];
    let plan = values_together(&bands, false)?;
    let computed = plan.computed.as_ref().expect("they are always computed");
    let places = computed.sheets.iter().map(|sheet| Some(sheet.place));
    let overlap = places.reduce(|all, next| all?.overlap(next?)).flatten();
    let overlap = overlap.and_then(|overlap| overlap.overlap(plan.window));
    let Some(overlap) = overlap else {
        return Err(Error::new("the surfaces do not overlap"));
    };
    let overlap = Window {
        x: overlap.x - plan.window.x,
        y: overlap.y - plan.window.y,
        ..overlap
    };
    let side = overlap.width.min(overlap.height);
    let reach = match farthest {
        None => (side as f64 / 32.0).clamp(LEAST_FARTHEST, USUAL_FARTHEST),
        Some(distance) => {
            let (across, down) = pixel_size(transform);
            let pixels = distance / across.min(down);
            if pixels.is_nan() || pixels <= 0.0 {
                return Err(Error::new(
                    "the farthest shift to look for is more than nothing",
                ));
            }
            if pixels > MOST_FARTHEST {
                return Err(Error::new(format!(
                    "it can look at most {MOST_FARTHEST} pixels far, and {distance} is {pixels:.0} of them: look less far, or take larger pixels"
                )));
            }
            pixels
        }
    };
    let sizes = Sizes::new(reach.ceil() as usize);
    let window = sizes.window;
    if window > overlap.width || window > overlap.height {
        let more = match farthest {
            Some(_) => ", or look less far",
            None => "",
        };
        return Err(Error::new(format!(
            "they overlap by {} by {} pixels, and lining them up takes at least {window} by {window}{more}",
            overlap.width, overlap.height
        )));
    }

    let starts = |from: usize, length: usize, count: usize| {
        let room = length - window;
        (0..count).map(move |index| match count {
            1 => from + room / 2,
            _ => from + room * index / (count - 1),
        })
    };
    let count = |length: usize| (1 + (length - window) / (window / 4)).min(MOST_SAMPLES);
    let (mut across, mut down) = (count(overlap.width), count(overlap.height));
    while across * down * window * window > MOST_PIXELS_READ && across * down > 1 {
        match across >= down {
            true => across -= 1,
            false => down -= 1,
        }
    }
    let places: Vec<Window> = starts(overlap.y, overlap.height, down)
        .flat_map(|y| {
            starts(overlap.x, overlap.width, across).map(move |x| Window {
                x,
                y,
                width: window,
                height: window,
            })
        })
        .collect();
    let mut found = Vec::new();
    for (index, &place) in places.iter().enumerate() {
        report(on_progress, index, places.len())?;
        let (own, others) = read(&bands, place)?;
        found.extend(sizes.compare(&own, &others));
    }
    report(on_progress, 1, 1)?;
    let unit = match &source.info().crs {
        Some(crs) => {
            let reference = crs.reference()?;
            match reference.is_geographic() {
                true => reference.angular_units_name(),
                false => reference.linear_units_name(),
            }
        }
        None => None,
    };
    agreed(&found).map(|(pixels, agreeing, spread)| {
        let affine = Affine(transform);
        let (start, end) = (affine.apply((0.0, 0.0)), affine.apply(pixels));
        Shift {
            pixels,
            distance: (end.0 - start.0, end.1 - start.1),
            unit,
            samples: found.len(),
            agreeing,
            spread,
        }
    })
}

/// Both bands in a part of the pixels of the first.
fn read(bands: &[(&Raster, usize); 2], place: Window) -> Result<(Vec<f64>, Vec<f64>)> {
    let mut plan = values_together(bands, false)?;
    plan.narrow(place);
    let computed = plan.computed.as_ref().expect("they are always computed");
    let count = place.width * place.height;
    let (mut own, mut other) = (Vec::with_capacity(count), Vec::with_capacity(count));
    let mut not_watched = |_| ControlFlow::Continue(());
    computed.rows(&mut not_watched, &mut |values, height| {
        let part = place.width * height;
        own.extend_from_slice(&values[..part]);
        other.extend_from_slice(&values[part..2 * part]);
        Ok(())
    })?;
    Ok((own, other))
}

/// The shift that the samples agree on, how many do, and how far they lie from it.
fn agreed(found: &[(f64, f64)]) -> Result<((f64, f64), usize, f64)> {
    if found.len() < LEAST_AGREEING {
        return Err(Error::new(
            "they have too little relief in common to line them up: slopes in more than one direction, such as mounds, banks or buildings",
        ));
    }
    let middle = (
        median(&mut found.iter().map(|it| it.0).collect::<Vec<_>>()),
        median(&mut found.iter().map(|it| it.1).collect::<Vec<_>>()),
    );
    let distance = |from: (f64, f64), to: &(f64, f64)| (to.0 - from.0).hypot(to.1 - from.1);
    let near: Vec<&(f64, f64)> = (found.iter())
        .filter(|shift| distance(middle, shift) <= AGREEING)
        .collect();
    if near.len() < LEAST_AGREEING || near.len() * 3 < found.len() {
        return Err(Error::new(format!(
            "their parts do not agree on how they are shifted ({} of {} do): they may show other ground, or have changed too much",
            near.len(),
            found.len()
        )));
    }
    let count = near.len() as f64;
    let shift = (
        near.iter().map(|it| it.0).sum::<f64>() / count,
        near.iter().map(|it| it.1).sum::<f64>() / count,
    );
    let spread = near.iter().map(|it| distance(shift, it)).sum::<f64>() / count;
    Ok((shift, near.len(), spread))
}

/// The sides of a sample, in pixels. Each is a whole number of the coarsest ones.
#[derive(Debug, Clone, Copy)]
struct Sizes {
    /// What is read of both surfaces.
    window: usize,
    /// The part of the first one that is compared with the second.
    core: usize,
    /// Around the core, on each side.
    margin: usize,
    /// The farthest shift that is looked for.
    reach: usize,
    /// How many pixels across and down make one at the coarsest level.
    coarsest: usize,
}

impl Sizes {
    fn new(reach: usize) -> Sizes {
        let mut coarsest = 1;
        while reach > COARSE_REACH * coarsest {
            coarsest *= 2;
        }
        let core = (16 * coarsest).max(64);
        let margin = (reach + 2 * coarsest + 4).div_ceil(coarsest) * coarsest;
        Sizes {
            window: core + 2 * margin,
            core,
            margin,
            reach,
            coarsest,
        }
    }

    /// What the first surface is moved by to lie on the second, in pixels, unless it cannot be told.
    fn compare(&self, own: &[f64], other: &[f64]) -> Option<(f64, f64)> {
        let mut factor = self.coarsest;
        let mut best = (0, 0);
        let mut reach = (self.reach.div_ceil(factor) + 1) as i64;
        loop {
            let side = self.window / factor;
            let own = Slopes::of(&averaged(own, self.window, factor), side);
            let other = Slopes::of(&averaged(other, self.window, factor), side);
            let core = (self.margin / factor, (self.margin + self.core) / factor);
            let most = (self.margin / factor) as i64 - 1;
            let around = best;
            let mut lowest = f64::INFINITY;
            for down in (around.1 - reach).max(-most)..=(around.1 + reach).min(most) {
                for across in (around.0 - reach).max(-most)..=(around.0 + reach).min(most) {
                    let mismatch = own.mismatch(&other, core, (across, down));
                    if mismatch < lowest {
                        (lowest, best) = (mismatch, (across, down));
                    }
                }
            }
            if !lowest.is_finite() {
                return None;
            }
            if factor == 1 {
                let core = (self.margin, self.margin + self.core);
                return own.refine(&other, core, best);
            }
            factor /= 2;
            best = (best.0 * 2, best.1 * 2);
            reach = FINE_REACH;
        }
    }
}

/// Averages blocks of pixels. A block with a pixel without data has none.
fn averaged(values: &[f64], side: usize, factor: usize) -> Vec<f64> {
    if factor == 1 {
        return values.to_vec();
    }
    let small = side / factor;
    let mut sums = vec![0.0; small * small];
    for (row, values) in values.chunks_exact(side).enumerate().take(small * factor) {
        let sums = &mut sums[row / factor * small..][..small];
        for (sum, values) in sums.iter_mut().zip(values.chunks_exact(factor)) {
            *sum += values.iter().sum::<f64>();
        }
    }
    let count = (factor * factor) as f64;
    sums.iter().map(|sum| sum / count).collect()
}

/// How the heights rise across and down at each pixel, in the unit of the heights for each pixel. Not numbers at the edges and
/// beside pixels without data.
struct Slopes {
    side: usize,
    across: Vec<f64>,
    down: Vec<f64>,
}

impl Slopes {
    fn of(heights: &[f64], side: usize) -> Slopes {
        let (mut across, mut down) = (vec![f64::NAN; side * side], vec![f64::NAN; side * side]);
        for row in 1..side.saturating_sub(1) {
            for column in 1..side - 1 {
                let at = row * side + column;
                across[at] = (heights[at + 1] - heights[at - 1]) / 2.0;
                down[at] = (heights[at + side] - heights[at - side]) / 2.0;
            }
        }
        Slopes { side, across, down }
    }

    /// The mean squared difference between these slopes in the core, and the other ones that far away, unless too few of them
    /// are known.
    fn mismatch(&self, other: &Slopes, (start, end): (usize, usize), shift: (i64, i64)) -> f64 {
        let (mut sum, mut count) = (0.0, 0);
        for row in start..end {
            let there = (row as i64 + shift.1) as usize * self.side;
            for column in start..end {
                let here = row * self.side + column;
                let there = there + (column as i64 + shift.0) as usize;
                let difference = (self.across[here] - other.across[there]).powi(2)
                    + (self.down[here] - other.down[there]).powi(2);
                if !difference.is_nan() {
                    sum += difference;
                    count += 1;
                }
            }
        }
        let all = (end - start) * (end - start);
        match count * 2 >= all {
            true => sum / count as f64,
            false => f64::INFINITY,
        }
    }

    /// The shift to a part of a pixel, from a whole one, by least squares: the other slopes are taken as a plane around each place
    /// that the shift moves along. `None` when the slopes say too little about one direction, still differ much, or the shift
    /// wanders off.
    fn refine(
        &self,
        other: &Slopes,
        (start, end): (usize, usize),
        whole: (i64, i64),
    ) -> Option<(f64, f64)> {
        const STEP: f64 = 0.25;
        let mut shift = (whole.0 as f64, whole.1 as f64);
        for _ in 0..20 {
            // The normal equations: a times the change is b.
            let (mut a, mut b) = ([0.0; 3], [0.0; 2]);
            let (mut mismatch, mut size, mut count) = (0.0, 0.0, 0);
            for row in start..end {
                for column in start..end {
                    let here = row * self.side + column;
                    let own = [self.across[here], self.down[here]];
                    let (x, y) = (column as f64 + shift.0, row as f64 + shift.1);
                    let (Some(there), Some(right), Some(left), Some(below), Some(above)) = (
                        other.at(x, y),
                        other.at(x + STEP, y),
                        other.at(x - STEP, y),
                        other.at(x, y + STEP),
                        other.at(x, y - STEP),
                    ) else {
                        continue;
                    };
                    if own.iter().any(|slope| slope.is_nan()) {
                        continue;
                    }
                    for part in 0..2 {
                        let along = (right[part] - left[part]) / (2.0 * STEP);
                        let along_down = (below[part] - above[part]) / (2.0 * STEP);
                        let left_over = own[part] - there[part];
                        a[0] += along * along;
                        a[1] += along * along_down;
                        a[2] += along_down * along_down;
                        b[0] += along * left_over;
                        b[1] += along_down * left_over;
                        mismatch += left_over * left_over;
                        size += own[part] * own[part];
                    }
                    count += 1;
                }
            }
            if count * 2 < (end - start) * (end - start) {
                return None;
            }
            let determinant = a[0] * a[2] - a[1] * a[1];
            let half = (a[0] + a[2]) / 2.0;
            let lowest = half - (half * half - determinant).max(0.0).sqrt();
            let highest = half + (half * half - determinant).max(0.0).sqrt();
            // Rounding leaves a little where the slopes change nowhere.
            if !(lowest > LEAST_RELIEF * highest && lowest > 1e-9 * size) {
                return None;
            }
            let change = (
                (a[2] * b[0] - a[1] * b[1]) / determinant,
                (a[0] * b[1] - a[1] * b[0]) / determinant,
            );
            shift = (shift.0 + change.0, shift.1 + change.1);
            let wandered = (shift.0 - whole.0 as f64).hypot(shift.1 - whole.1 as f64);
            if wandered.is_nan() || wandered > FINE_REACH as f64 {
                return None;
            }
            if change.0.hypot(change.1) < 0.001 {
                return (mismatch <= MOST_MISMATCH * size).then_some(shift);
            }
        }
        None
    }

    /// Both slopes at a place between pixels, by cubic convolution, unless one of the 16 pixels around it is not known.
    fn at(&self, x: f64, y: f64) -> Option<[f64; 2]> {
        let (column, row) = (x.floor(), y.floor());
        let (left, top) = (column as i64 - 1, row as i64 - 1);
        if left < 0 || top < 0 || left + 4 > self.side as i64 || top + 4 > self.side as i64 {
            return None;
        }
        let weights = |part: f64| {
            [
                cubic(1.0 + part),
                cubic(part),
                cubic(1.0 - part),
                cubic(2.0 - part),
            ]
        };
        let (across, down) = (weights(x - column), weights(y - row));
        let mut sums = [0.0; 2];
        for (line, weight) in down.iter().enumerate() {
            let start = (top as usize + line) * self.side + left as usize;
            for (offset, across) in across.iter().enumerate() {
                let weight = weight * across;
                sums[0] += weight * self.across[start + offset];
                sums[1] += weight * self.down[start + offset];
            }
        }
        sums.iter().all(|sum| !sum.is_nan()).then_some(sums)
    }
}

/// The weight of a pixel this far away, as Keys gives it.
fn cubic(distance: f64) -> f64 {
    const A: f64 = -0.5;
    let distance = distance.abs();
    if distance <= 1.0 {
        ((A + 2.0) * distance - (A + 3.0)) * distance * distance + 1.0
    } else if distance < 2.0 {
        ((A * distance - 5.0 * A) * distance + 8.0 * A) * distance - 4.0 * A
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mounds at a place in pixels.
    fn mounds(x: f64, y: f64) -> f64 {
        let places = [
            (20.0, 30.0, 6.0),
            (70.0, 50.0, 9.0),
            (45.0, 90.0, 5.0),
            (100.0, 100.0, 12.0),
            (90.0, 20.0, 7.0),
        ];
        let mut height = 0.1 * x;
        for (east, south, width) in places {
            for repeat in [0.0, 37.0, 74.0] {
                let distance =
                    ((x - east - repeat).powi(2) + (y - south + repeat).powi(2)) / (width * width);
                height += 5.0 * (-distance).exp();
            }
        }
        height
    }

    fn sample(sizes: &Sizes, shift: (f64, f64)) -> (Vec<f64>, Vec<f64>) {
        let side = sizes.window;
        let at = |index: usize| ((index % side) as f64, (index / side) as f64);
        let own = (0..side * side).map(|index| {
            let (x, y) = at(index);
            mounds(x + shift.0, y + shift.1)
        });
        let other = (0..side * side).map(|index| {
            let (x, y) = at(index);
            mounds(x, y)
        });
        (own.collect(), other.collect())
    }

    #[test]
    fn a_shift_is_found_to_a_small_part_of_a_pixel_however_far() {
        for (reach, shift) in [(4, (0.3, -0.45)), (8, (-6.7, 2.2)), (20, (17.25, -11.6))] {
            let sizes = Sizes::new(reach);
            let (own, other) = sample(&sizes, shift);
            let found = sizes
                .compare(&own, &other)
                .expect("the mounds say where they are");
            assert!((found.0 - shift.0).abs() < 0.02, "{found:?} for {shift:?}");
            assert!((found.1 - shift.1).abs() < 0.02, "{found:?} for {shift:?}");
        }
    }

    #[test]
    fn heights_that_differ_everywhere_by_the_same_do_not_move_it() {
        let sizes = Sizes::new(4);
        let (own, other) = sample(&sizes, (1.5, 0.0));
        let higher: Vec<f64> = own.iter().map(|height| height + 3.0).collect();
        let found = sizes
            .compare(&higher, &other)
            .expect("the slopes are the same");
        assert!(
            (found.0 - 1.5).abs() < 0.02 && found.1.abs() < 0.02,
            "{found:?}"
        );
    }

    #[test]
    fn a_sample_without_relief_in_two_directions_says_nothing() {
        let sizes = Sizes::new(4);
        let side = sizes.window;
        let plane: Vec<f64> = (0..side * side)
            .map(|index| (index % side) as f64 * 0.2)
            .collect();
        assert_eq!(sizes.compare(&plane, &plane), None);
        let ridges: Vec<f64> = (0..side * side)
            .map(|index| ((index % side) as f64 / 5.0).sin())
            .collect();
        assert_eq!(sizes.compare(&ridges, &ridges), None);
        let unknown = vec![f64::NAN; side * side];
        assert_eq!(sizes.compare(&unknown, &unknown), None);
    }

    #[test]
    fn samples_that_disagree_are_left_out() {
        let found = [
            (0.5, 0.2),
            (0.52, 0.18),
            (0.48, 0.21),
            (3.0, -4.0),
            (0.51, 0.2),
        ];
        let (shift, agreeing, spread) = agreed(&found).unwrap();
        assert_eq!(agreeing, 4);
        assert!(
            (shift.0 - 0.5025).abs() < 1e-9 && (shift.1 - 0.1975).abs() < 1e-9,
            "{shift:?}"
        );
        assert!(spread < 0.03);
        let scattered = [(0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (6.0, 0.0)];
        let error = agreed(&scattered).unwrap_err().to_string();
        assert!(error.contains("0 of 4 do"), "{error}");
        assert!(
            agreed(&found[..2])
                .unwrap_err()
                .to_string()
                .contains("too little relief")
        );
    }

    #[test]
    fn the_median_of_an_even_count_lies_between_the_middle_two() {
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&mut [5.0, 1.0, 3.0]), 3.0);
    }
}
