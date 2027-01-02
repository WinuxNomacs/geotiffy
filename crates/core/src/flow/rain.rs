//! What becomes of an amount of rain: each hollow gets the rain of the land that drains to it, a full one runs over into the
//! next, and two full ones side by side become one. This is Fill-Spill-Merge (Barnes, Callaghan and Wickert, 2021,
//! <https://esurf.copernicus.org/articles/9/105/2021/>), worked out over tiles: a tile says where the water of each cell runs,
//! and keeps of the passes between its waters only those that its own shortest tree needs, since no other can matter in the
//! whole layer. From these the tree of all hollows is made, and with it any amount of rain is answered without the heights.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

use super::layout::{AROUND, Layout, pairs, ring_cell, ring_index, ring_of};
use super::store::{self, Store};
use super::{Measures, Source, in_turn};
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};
use crate::raster::Window;

/// What lies outside the layer, or has no heights: water that gets there is gone.
const OUTSIDE: u32 = 0;
/// A cell without a height, as a label in a tile.
const NO_HEIGHT: u32 = u32::MAX;
/// How finely it is known how much water a hollow holds up to a height: in steps of so many metres, and so many at most for each.
/// Where a step begins and ends it is exact.
const STEP: f64 = 0.005;
const MOST_STEPS: f64 = 64.0;
/// The most lowest places a layer can have. They take about 200 bytes each.
pub(super) const MOST_PITS: usize = 10_000_000;

/// The lowest way from one water to another: over the higher of two cells side by side. Of ways as high it is settled by
/// the numbers of the cells, so that the tiles make no difference.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pass {
    height: f64,
    high: u64,
    low: u64,
}

impl Pass {
    fn between(one: (f64, u64), two: (f64, u64)) -> Pass {
        let is_higher = one.0 > two.0 || (one.0 == two.0 && one.1 > two.1);
        let (high, low) = if is_higher { (one, two) } else { (two, one) };
        Pass {
            height: high.0,
            high: high.1,
            low: low.1,
        }
    }

    fn cmp(&self, other: &Pass) -> Ordering {
        (self.height.total_cmp(&other.height))
            .then(self.high.cmp(&other.high))
            .then(self.low.cmp(&other.low))
    }
}

type Ways = Vec<(u32, u32, Pass)>;

/// Those of some passes that a shortest tree over `count` waters needs.
fn needed(mut ways: Ways, count: usize) -> Ways {
    ways.sort_unstable_by(|one, two| one.2.cmp(&two.2));
    let mut joined: Vec<u32> = (0..count as u32).collect();
    ways.retain(|&(one, two, _)| {
        let (one, two) = (first_of(&mut joined, one), first_of(&mut joined, two));
        joined[one.max(two) as usize] = one.min(two);
        one != two
    });
    ways
}

/// The first of those that one is joined with.
fn first_of(joined: &mut [u32], mut at: u32) -> u32 {
    while joined[at as usize] != at {
        joined[at as usize] = joined[joined[at as usize] as usize];
        at = joined[at as usize];
    }
    at
}

/// What one tile knows of where its water runs.
struct Part {
    /// The cells that are lower than all around them. Their labels are from 1 on.
    pits: Vec<(f64, u64)>,
    count: u32,
    /// The cells of other tiles that water runs into. Their labels come after those of the pits.
    exits: Vec<u64>,
    ways: Ways,
    ring: Vec<u32>,
    heights: Vec<f64>,
}

/// The label of each cell of a tile, with what the other tiles need to know. `framed` are the heights of the tile with one
/// cell around it, not a number outside the layer.
fn part_of(
    framed: &[f64],
    window: Window,
    layout: &Layout,
    lengths: &[(f64, f64)],
) -> (Part, Vec<u32>) {
    let (width, height) = (window.width, window.height);
    let wide = width + 2;
    let in_frame = |cell: usize| (cell / width + 1) * wide + cell % width + 1;
    let in_layer = |x: usize, y: usize| (y * layout.width + x) as u64;
    let number = |cell: usize| in_layer(window.x + cell % width, window.y + cell / width);
    let beside = |cell: usize, (right, down): (isize, isize)| {
        let (x, y) = (window.x + cell % width, window.y + cell / width);
        in_layer(x.wrapping_add_signed(right), y.wrapping_add_signed(down))
    };
    const UNKNOWN: u32 = u32::MAX - 1;
    let mut labels = vec![UNKNOWN; width * height];
    let mut pits = Vec::new();
    let mut exits: Vec<u64> = Vec::new();
    // Which cell of the tile the water of each runs to. What ends here or leaves the tile gets its label at once, with the
    // ways out marked from the end of the numbers down until the pits are counted.
    let mut onwards = vec![0u32; width * height];
    let mut known: HashMap<u64, u32> = HashMap::new();
    const LEAVING: u32 = 1 << 31;
    for cell in 0..width * height {
        let at = in_frame(cell);
        let own = framed[at];
        if own.is_nan() {
            labels[cell] = NO_HEIGHT;
            continue;
        }
        let (across, down) = lengths[cell / width];
        let slant = across.hypot(down);
        let mut steepest: Option<(f64, usize)> = None;
        let mut level: Option<(u64, usize)> = None;
        let mut by_nothing = false;
        for (way, &step) in AROUND.iter().enumerate() {
            let next = framed[at.wrapping_add_signed(step.1 * wide as isize + step.0)];
            if next.is_nan() {
                by_nothing = true;
            } else if next < own {
                let length = match step {
                    (_, 0) => across,
                    (0, _) => down,
                    _ => slant,
                };
                let slope = (own - next) / length;
                if steepest.is_none_or(|(most, _)| slope > most) {
                    steepest = Some((slope, way));
                }
            } else if next == own {
                let next = beside(cell, step);
                if next < number(cell) && level.is_none_or(|(first, _)| next < first) {
                    level = Some((next, way));
                }
            }
        }
        // Level ground is led to its first cell. Should it lie higher than what is beside it, that holds no water and passes
        // all of it on.
        let way = match (steepest, level) {
            (Some((_, way)), _) => way,
            (None, _) if by_nothing => {
                labels[cell] = OUTSIDE;
                continue;
            }
            (None, Some((_, way))) => way,
            (None, None) => {
                pits.push((own, number(cell)));
                labels[cell] = pits.len() as u32;
                continue;
            }
        };
        let (x, y) = (
            (cell % width).wrapping_add_signed(AROUND[way].0),
            (cell / width).wrapping_add_signed(AROUND[way].1),
        );
        if x < width && y < height {
            onwards[cell] = (y * width + x) as u32;
        } else {
            let to = beside(cell, AROUND[way]);
            let exit = *known.entry(to).or_insert_with(|| {
                exits.push(to);
                exits.len() as u32 - 1
            });
            labels[cell] = LEAVING | exit;
        }
    }
    let mut passed = Vec::new();
    for cell in 0..labels.len() {
        let mut at = cell;
        while labels[at] == UNKNOWN {
            passed.push(at);
            at = onwards[at] as usize;
        }
        for before in passed.drain(..) {
            labels[before] = labels[at];
        }
    }
    drop(onwards);
    for label in &mut labels {
        if *label != NO_HEIGHT && *label & LEAVING != 0 {
            *label = (*label & !LEAVING) + 1 + pits.len() as u32;
        }
    }
    // The lowest way between each two waters that touch.
    let mut lowest: HashMap<(u32, u32), Pass> = HashMap::new();
    let mut note = |one: u32, two: u32, pass: Pass| {
        let kept = lowest.entry((one.min(two), one.max(two))).or_insert(pass);
        if pass.cmp(kept) == Ordering::Less {
            *kept = pass;
        }
    };
    for (cell, &label) in labels.iter().enumerate() {
        if label == NO_HEIGHT {
            continue;
        }
        let at = in_frame(cell);
        let own = (framed[at], number(cell));
        let (x, y) = (cell % width, cell / width);
        for (way, step) in AROUND.into_iter().enumerate() {
            let next = framed[at.wrapping_add_signed(step.1 * wide as isize + step.0)];
            if next.is_nan() {
                if label != OUTSIDE {
                    note(label, OUTSIDE, Pass::between(own, own));
                }
                continue;
            }
            // Each two cells once.
            let (x, y) = (x.wrapping_add_signed(step.0), y.wrapping_add_signed(step.1));
            if way > 3 || x >= width || y >= height {
                continue;
            }
            let other = labels[y * width + x];
            if other != label {
                note(label, other, Pass::between(own, (next, beside(cell, step))));
            }
        }
    }
    let ways = lowest
        .into_iter()
        .map(|((one, two), pass)| (one, two, pass))
        .collect();
    let ring = ring_of(&labels, width, height);
    let heights = (0..height).flat_map(|y| {
        let from = (y + 1) * wide + 1;
        framed[from..from + width].iter().copied()
    });
    let heights = ring_of(&heights.collect::<Vec<f64>>(), width, height);
    let part = Part {
        ways: needed(ways, 1 + pits.len() + exits.len()),
        count: pits.len() as u32,
        pits,
        exits,
        ring,
        heights,
    };
    (part, labels)
}

/// The heights of a tile with a frame of one cell, not a number outside the layer.
fn framed(source: &mut dyn Source, window: Window, layout: &Layout) -> Result<Vec<f64>> {
    let (left, top) = (window.x.min(1), window.y.min(1));
    let wider = Window {
        x: window.x - left,
        y: window.y - top,
        width: (window.x + window.width + 1).min(layout.width) - (window.x - left),
        height: (window.y + window.height + 1).min(layout.height) - (window.y - top),
    };
    let values = source.read(wider)?;
    let wide = window.width + 2;
    let mut framed = vec![f64::NAN; wide * (window.height + 2)];
    for (y, row) in values.chunks_exact(wider.width).enumerate() {
        let from = (y + 1 - top) * wide + 1 - left;
        framed[from..from + wider.width].copy_from_slice(row);
    }
    Ok(framed)
}

/// A hollow: of its own from `floor` up to `spill`, and below that the two that became one there. One with nothing below
/// starts at its lowest cell.
#[derive(Debug, Clone, Copy)]
struct Hollow {
    floor: f64,
    spill: f64,
    /// The one it becomes a part of, or [`OUTSIDE`] when it runs over for good.
    parent: u32,
    /// The other part of that one.
    beside: u32,
    /// The lowest hollow that its water runs to when it runs over, or [`OUTSIDE`].
    beyond: u32,
    /// An ancestor farther up, to get there in few steps.
    jump: u32,
    /// The lowest of those below with nothing below them.
    lowest: u32,
    /// The area that lies under water when it starts to fill, and how much it holds from there on, as area times height.
    area: f64,
    holds: f64,
}

/// What is under a step and not under the one before: its area, and how much water stands on it at the top of the step.
#[derive(Debug, Clone, Copy, Default)]
struct Step {
    area: f64,
    holds: f64,
}

/// The land that drains to one lowest hollow, and how much of it is soft.
#[derive(Debug, Clone, Copy, Default)]
struct Land {
    area: f64,
    soft: f64,
}

/// The tree of all hollows of a layer. The first, [`OUTSIDE`], is none; then come those with nothing below, and after them
/// the others, each after what it is made of.
pub(crate) struct RainTree {
    layout: Layout,
    hollows: Vec<Hollow>,
    /// The cell of each that has nothing below.
    pits: Vec<u64>,
    steps: Vec<Step>,
    /// Where the steps of each hollow begin, and after the last where they end.
    starts: Vec<u32>,
    land: Vec<Land>,
    /// The labels of the cells of each tile, and what each of them is in the whole layer.
    labels: Store,
    names: Vec<Vec<u32>>,
}

/// Where the water of some rain is.
#[derive(Debug, Clone)]
pub(crate) struct Fallen {
    /// As area times height, all of it.
    pub(crate) fell: f64,
    pub(crate) soaked: f64,
    pub(crate) left: f64,
    /// What each hollow holds of its own.
    pub(crate) water: Vec<f64>,
}

/// Water that stands at one level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pool {
    pub(crate) level: f64,
    pub(crate) area: f64,
    /// Its deepest place.
    pub(crate) deepest: (usize, usize),
    pub(crate) depth: f64,
    /// The hollow it stands in.
    pub(crate) hollow: u32,
}

impl RainTree {
    /// `unit` takes the heights to metres, and `most` is how many lowest places there can be.
    pub(super) fn build(
        layout: Layout,
        source: &mut dyn Source,
        measures: &Measures,
        unit: f64,
        (folder, kept): (&Path, usize),
        most: usize,
        on_progress: OnProgress,
    ) -> Result<RainTree> {
        let count = layout.count();
        let mut labels = Store::new(folder, kept);
        let mut parts: Vec<Part> = Vec::with_capacity(count);
        let mut pits: Vec<(f64, u64)> = vec![(f64::NEG_INFINITY, u64::MAX)];
        let mut starts = Vec::with_capacity(count);
        in_turn(
            count,
            |tile| framed(source, layout.window(tile), &layout),
            |tile, framed| {
                let window = layout.window(tile);
                let lengths = &measures.lengths[window.y..window.y + window.height];
                let (part, labels) = part_of(&framed, window, &layout, lengths);
                let mut bytes = Vec::new();
                store::from_labels(&labels, &mut bytes);
                Ok((part, bytes))
            },
            |tile, (mut part, bytes)| {
                labels.put(tile, bytes)?;
                starts.push(pits.len() as u32);
                pits.append(&mut part.pits);
                if pits.len() > most {
                    return Err(Error::new(format!(
                        "the surface has more than {most} low places, too many to follow rain over: make it coarser first"
                    )));
                }
                parts.push(part);
                report(on_progress, tile + 1, count * 2)
            },
        )?;
        let names = names_of(&layout, &parts, &starts)?;
        let ways = ways_of(&layout, parts, &names, pits.len());
        let hollows = tree_of(&pits, ways);
        let mut step_starts = Vec::with_capacity(hollows.len() + 1);
        let mut steps = 0u32;
        for hollow in &hollows {
            step_starts.push(steps);
            let rise = hollow.spill - hollow.floor;
            if rise > 0.0 && rise.is_finite() {
                steps += (rise * unit / STEP).ceil().clamp(1.0, MOST_STEPS) as u32;
            }
        }
        step_starts.push(steps);
        let mut tree = RainTree {
            layout,
            steps: vec![Step::default(); steps as usize],
            starts: step_starts,
            land: vec![Land::default(); pits.len()],
            hollows,
            pits: pits.into_iter().map(|(_, cell)| cell).collect(),
            labels,
            names,
        };
        tree.measure(source, measures, on_progress)?;
        tree.add_up();
        Ok(tree)
    }

    /// How much land drains to each, and what lies under each step.
    fn measure(
        &mut self,
        source: &mut dyn Source,
        measures: &Measures,
        on_progress: OnProgress,
    ) -> Result<()> {
        let count = self.layout.count();
        let (mut all_steps, mut all_land) = (
            std::mem::take(&mut self.steps),
            std::mem::take(&mut self.land),
        );
        let tree = &*self;
        in_turn(
            count,
            |tile| Ok((source.read(tree.layout.window(tile))?, tree.names(tile)?)),
            |tile, (heights, names)| {
                let areas = measures.areas(tree.layout.window(tile));
                let mut steps: HashMap<u32, Step> = HashMap::new();
                let mut land: HashMap<u32, f64> = HashMap::new();
                for ((&height, name), area) in heights.iter().zip(names).zip(areas) {
                    if name == NO_HEIGHT {
                        continue;
                    }
                    *land.entry(name).or_default() += area;
                    let Some(hollow) = tree.around(name, height) else {
                        continue;
                    };
                    let about = &tree.hollows[hollow as usize];
                    let (range, wide) = tree.steps_of(hollow);
                    // A hollow deeper than numbers reach has no steps.
                    if range.is_empty() {
                        continue;
                    }
                    let index = ((height - about.floor) / wide) as usize;
                    let index = index.min(range.len() - 1);
                    let step = steps.entry((range.start + index) as u32).or_default();
                    step.area += area;
                    // Never below 0 where the top of a step is rounded.
                    let top = about.floor + wide * (index + 1) as f64;
                    step.holds += area * (top - height).clamp(0.0, wide);
                }
                Ok((steps, land))
            },
            |tile, (steps, land)| {
                for (at, step) in steps {
                    all_steps[at as usize].area += step.area;
                    all_steps[at as usize].holds += step.holds;
                }
                for (name, area) in land {
                    all_land[name as usize].area += area;
                }
                report(on_progress, count + tile + 1, count * 2)
            },
        )?;
        (self.steps, self.land) = (all_steps, all_land);
        Ok(())
    }

    /// Says which cells, in columns and rows, are soft ground.
    pub(super) fn soften(
        &mut self,
        measures: &Measures,
        is_soft: &(dyn Fn((usize, usize)) -> bool + Sync),
        on_progress: OnProgress,
    ) -> Result<()> {
        for land in &mut self.land {
            land.soft = 0.0;
        }
        let mut land = std::mem::take(&mut self.land);
        let count = self.layout.count();
        let done = in_turn(
            count,
            |tile| self.names(tile),
            |tile, names| {
                let window = self.layout.window(tile);
                let areas = measures.areas(window);
                let mut soft: HashMap<u32, f64> = HashMap::new();
                for (at, (&name, area)) in names.iter().zip(areas).enumerate() {
                    let cell = (window.x + at % window.width, window.y + at / window.width);
                    if name != NO_HEIGHT && is_soft(cell) {
                        *soft.entry(name).or_default() += area;
                    }
                }
                Ok(soft)
            },
            |tile, soft| {
                for (name, area) in soft {
                    land[name as usize].soft += area;
                }
                report(on_progress, tile + 1, count)
            },
        );
        self.land = land;
        done
    }

    /// How much each hollow holds, from its steps.
    fn add_up(&mut self) {
        for index in 1..self.hollows.len() {
            let about = self.hollows[index];
            let (range, wide) = self.steps_of(index as u32);
            let (mut area, mut holds) = (about.area, 0.0);
            for step in &self.steps[range] {
                holds += area * wide + step.holds;
                area += step.area;
            }
            self.hollows[index].holds = holds;
            if about.parent != OUTSIDE {
                self.hollows[about.parent as usize].area += area;
            }
        }
    }

    /// For each cell of a tile, the lowest hollow that its water runs to, [`OUTSIDE`], or [`NO_HEIGHT`].
    fn names(&self, tile: usize) -> Result<Vec<u32>> {
        let names = &self.names[tile];
        let labels = store::labels(&self.labels.read(tile)?);
        Ok((labels.into_iter())
            .map(|label| names.get(label as usize).copied().unwrap_or(NO_HEIGHT))
            .collect())
    }

    /// Which steps are those of a hollow, and how high each is.
    fn steps_of(&self, hollow: u32) -> (Range<usize>, f64) {
        let at = hollow as usize;
        let range = self.starts[at] as usize..self.starts[at + 1] as usize;
        let about = &self.hollows[at];
        let wide = match range.len() {
            0 => 0.0,
            count => (about.spill - about.floor) / count as f64,
        };
        (range, wide)
    }

    /// The hollow in which a height lies under water when it is full, and not when those below are: from the lowest that its
    /// water runs to. `None` when it is never under water.
    fn around(&self, lowest: u32, height: f64) -> Option<u32> {
        let mut at = lowest;
        // Only what lies outside never runs over.
        while self.hollows[at as usize].spill <= height {
            let about = &self.hollows[at as usize];
            at = match self.hollows[about.jump as usize].spill <= height {
                true => about.jump,
                false => about.parent,
            };
        }
        (at != OUTSIDE).then_some(at)
    }

    /// The largest hollow around a lowest one whose parts all begin under the height that it runs over for good: the pond that it is
    /// when full. Others that it only touches at that height are ponds of their own.
    fn pond_of(&self, lowest: u32) -> u32 {
        let mut last = lowest;
        loop {
            let about = &self.hollows[last as usize];
            last = match (about.jump, about.parent) {
                (OUTSIDE, OUTSIDE) => break,
                (OUTSIDE, parent) => parent,
                (jump, _) => jump,
            };
        }
        let level = self.hollows[last as usize].spill;
        let is_below = |at: u32| at != OUTSIDE && self.hollows[at as usize].floor < level;
        let mut at = lowest;
        loop {
            let about = &self.hollows[at as usize];
            at = match (is_below(about.jump), is_below(about.parent)) {
                (true, _) => about.jump,
                (false, true) => about.parent,
                (false, false) => return at,
            };
        }
    }

    /// The number that [`RainTree::ponds`] gives each hollow, 0 for none, from a cell in each pond.
    pub(crate) fn ponds(&self, cells: &[(usize, usize)]) -> Result<Vec<u32>> {
        let mut by_tile: Vec<(usize, usize, usize)> = (cells.iter().enumerate())
            .map(|(index, &cell)| {
                let (tile, x, y) = self.layout.find(cell);
                (tile, y * self.layout.window(tile).width + x, index)
            })
            .collect();
        by_tile.sort_unstable();
        let mut ponds = vec![0u32; self.hollows.len()];
        for cells in by_tile.chunk_by(|one, two| one.0 == two.0) {
            let names = self.names(cells[0].0)?;
            for &(_, at, index) in cells {
                match names[at] {
                    OUTSIDE | NO_HEIGHT => {
                        return Err(Error::new("a pond lies where no water gathers"));
                    }
                    lowest => ponds[self.pond_of(lowest) as usize] = index as u32 + 1,
                }
            }
        }
        for at in (1..ponds.len()).rev() {
            if ponds[at] == 0 {
                ponds[at] = ponds[self.hollows[at].parent as usize];
            }
        }
        Ok(ponds)
    }

    /// Lets so much rain fall, in the unit of the heights, of which soft ground takes up a part, from 0 to 1. All of it runs to
    /// where it stays: nothing is said about how long that takes.
    pub(crate) fn fall(&self, rain: f64, soaks: f64) -> Fallen {
        let mut water = vec![0.0; self.hollows.len()];
        // For each that is full, where more water runs to. The others stay.
        let mut next: Vec<u32> = (0..self.hollows.len() as u32).collect();
        let (mut fell, mut soaked, mut left) = (0.0, 0.0, 0.0);
        for (lowest, land) in self.land.iter().enumerate() {
            fell += rain * land.area;
            soaked += rain * land.soft * soaks;
            let mut more = rain * (land.area - land.soft * soaks);
            let mut at = first_of(&mut next, lowest as u32);
            while at != OUTSIDE && more > 0.0 {
                let about = &self.hollows[at as usize];
                let room = about.holds - water[at as usize];
                if more < room {
                    water[at as usize] += more;
                    more = 0.0;
                    break;
                }
                water[at as usize] = about.holds;
                more -= room;
                // Into the other part of what both become, and once that is full too, into what they become.
                let is_last =
                    about.parent != OUTSIDE && next[about.beside as usize] != about.beside;
                next[at as usize] = if is_last { about.parent } else { about.beyond };
                at = first_of(&mut next, at);
            }
            left += more;
        }
        Fallen {
            fell,
            soaked,
            left,
            water,
        }
    }

    /// As much water as there is room for.
    pub(crate) fn full(&self) -> Fallen {
        Fallen {
            fell: 0.0,
            soaked: 0.0,
            left: 0.0,
            water: self.holds().collect(),
        }
    }

    /// Where the water of some rain stands, and for each hollow the pool it lies in, as its place in the list.
    pub(crate) fn pools(&self, fallen: &Fallen) -> (Vec<Pool>, Vec<Option<u32>>) {
        let mut pools = Vec::new();
        let mut within: Vec<Option<u32>> = vec![None; self.hollows.len()];
        for at in (1..self.hollows.len()).rev() {
            let about = &self.hollows[at];
            within[at] = within[about.parent as usize];
            if within[at].is_some() || fallen.water[at] <= 0.0 {
                continue;
            }
            within[at] = Some(pools.len() as u32);
            let (level, area) = self.level(at as u32, fallen.water[at]);
            let cell = self.pits[about.lowest as usize];
            let wide = self.layout.width as u64;
            pools.push(Pool {
                level,
                area,
                deepest: ((cell % wide) as usize, (cell / wide) as usize),
                depth: level - self.hollows[about.lowest as usize].floor,
                hollow: at as u32,
            });
        }
        (pools, within)
    }

    /// For some cells of a tile, the lowest hollow that the water of each runs to. One without, or without a height, gives 0.
    pub(super) fn lowest(&self, tile: usize, cells: &[usize]) -> Result<Vec<u32>> {
        let names = self.names(tile)?;
        Ok((cells.iter())
            .map(|&cell| match names[cell] {
                NO_HEIGHT => OUTSIDE,
                name => name,
            })
            .collect())
    }

    /// For each cell of a tile, the pool that covers it, counted from 1, or 0.
    pub(super) fn covered(
        &self,
        tile: usize,
        heights: &[f64],
        pools: &[Pool],
        within: &[Option<u32>],
    ) -> Result<Vec<i32>> {
        let names = self.names(tile)?;
        let covered = names.iter().zip(heights).map(|(&name, &height)| {
            let pool = within.get(name as usize).copied().flatten();
            match pool {
                Some(pool) if height < pools[pool as usize].level => pool as i32 + 1,
                _ => 0,
            }
        });
        Ok(covered.collect())
    }

    /// How high some water of its own stands in a hollow, and over which area.
    fn level(&self, hollow: u32, water: f64) -> (f64, f64) {
        let about = &self.hollows[hollow as usize];
        let (range, wide) = self.steps_of(hollow);
        let (mut area, mut left) = (about.area, water);
        let is_full = water >= about.holds;
        for (index, step) in self.steps[range].iter().enumerate() {
            let holds = area * wide + step.holds;
            if !is_full && left < holds {
                let (part, under) = part_of_step(area * wide, step, wide, left);
                return (about.floor + wide * (index as f64 + part), area + under);
            }
            left -= holds;
            area += step.area;
        }
        (about.spill, area)
    }

    /// How much each hollow holds of its own.
    pub(crate) fn holds(&self) -> impl Iterator<Item = f64> {
        self.hollows.iter().map(|it| it.holds)
    }

    /// For each hollow, the sum over it and all below it.
    pub(crate) fn sums(&self, values: &[f64]) -> Vec<f64> {
        let mut sums = values.to_vec();
        for at in 1..sums.len() {
            let parent = self.hollows[at].parent;
            if parent != OUTSIDE {
                sums[parent as usize] += sums[at];
            }
        }
        sums
    }
}

/// How far up a step `water` stands, from 0 to 1, and how much of the area of the step is under it. `even` is how much stands on what lies
/// under the step. That of the step itself comes under water evenly, sooner or later so that all of it holds what it should.
fn part_of_step(even: f64, step: &Step, wide: f64, water: f64) -> (f64, f64) {
    if step.holds <= 0.0 {
        return (water / even, 0.0);
    }
    let power = (step.area * wide / step.holds).max(1.0);
    let mut part = 1.0;
    for _ in 0..60 {
        let held = even * part + step.holds * part.powf(power);
        let rate = even + step.holds * power * part.powf(power - 1.0);
        // From above it comes nearer every time and never passes it.
        let less = (held - water) / rate;
        if less <= 1e-12 * part {
            break;
        }
        part -= less;
    }
    let part = part.clamp(0.0, 1.0);
    (part, step.area * part.powf(power - 1.0))
}

/// What the labels of each tile are in the whole layer: what runs into other tiles is followed to where it ends.
fn names_of(layout: &Layout, parts: &[Part], starts: &[u32]) -> Result<Vec<Vec<u32>>> {
    const UNKNOWN: u32 = u32::MAX - 1;
    let mut names: Vec<Vec<u32>> = (parts.iter().zip(starts))
        .map(|(part, &start)| {
            let own = start..start + part.count;
            let beyond = std::iter::repeat_n(UNKNOWN, part.exits.len());
            std::iter::once(OUTSIDE).chain(own).chain(beyond).collect()
        })
        .collect();
    let ends: Vec<Vec<(u32, u32)>> = (parts.iter())
        .map(|part| {
            let ends = part.exits.iter().map(|&cell| {
                let wide = layout.width as u64;
                let (tile, x, y) = layout.find(((cell % wide) as usize, (cell / wide) as usize));
                let window = layout.window(tile);
                let at = ring_index((x, y), window.width, window.height)
                    .expect("water enters a tile along its edge");
                (tile as u32, parts[tile].ring[at])
            });
            ends.collect()
        })
        .collect();
    let mut passed = Vec::new();
    for tile in 0..parts.len() {
        for exit in 0..parts[tile].exits.len() {
            let mut at = (tile, 1 + parts[tile].count as usize + exit);
            while names[at.0][at.1] == UNKNOWN {
                passed.push(at);
                let (next, label) = ends[at.0][at.1 - 1 - parts[at.0].count as usize];
                at = (next as usize, label as usize);
            }
            let name = names[at.0][at.1];
            for (tile, label) in passed.drain(..) {
                names[tile][label] = name;
            }
        }
    }
    Ok(names)
}

/// The ways between the waters of the whole layer that its shortest tree needs, the lowest first.
fn ways_of(layout: &Layout, parts: Vec<Part>, names: &[Vec<u32>], count: usize) -> Ways {
    let mut ways = Vec::new();
    let mut add = |one: u32, two: u32, pass: Pass| {
        if one != two {
            ways.push((one, two, pass));
        }
    };
    for (tile, part) in parts.iter().enumerate() {
        for &(one, two, pass) in &part.ways {
            add(names[tile][one as usize], names[tile][two as usize], pass);
        }
        let number = |tile: usize, index: usize| {
            let window = layout.window(tile);
            let (x, y) = ring_cell(index, window.width, window.height);
            ((window.y + y) * layout.width + window.x + x) as u64
        };
        for pair in pairs(layout, tile) {
            let Some((other, at)) = pair.other.filter(|&(other, _)| other > tile) else {
                continue;
            };
            let (one, two) = (part.ring[pair.index], parts[other].ring[at]);
            if one == NO_HEIGHT || two == NO_HEIGHT {
                continue;
            }
            let pass = Pass::between(
                (part.heights[pair.index], number(tile, pair.index)),
                (parts[other].heights[at], number(other, at)),
            );
            add(names[tile][one as usize], names[other][two as usize], pass);
        }
    }
    drop(parts);
    needed(ways, count)
}

/// Joins the lowest hollows where the lowest ways lead over, until all water runs out of the layer.
fn tree_of(pits: &[(f64, u64)], ways: Ways) -> Vec<Hollow> {
    let alone = |index: usize, floor: f64| Hollow {
        floor,
        // What lies outside never runs over, and is a part of nothing.
        spill: f64::INFINITY,
        parent: OUTSIDE,
        beside: OUTSIDE,
        beyond: OUTSIDE,
        jump: OUTSIDE,
        lowest: index as u32,
        area: 0.0,
        holds: 0.0,
    };
    let mut hollows: Vec<Hollow> = Vec::with_capacity(pits.len() * 2);
    hollows.extend((pits.iter().enumerate()).map(|(index, pit)| alone(index, pit.0)));
    hollows[0].floor = f64::INFINITY;
    let mut joined: Vec<u32> = (0..pits.len() as u32).collect();
    // The hollow that all those joined with the first of them have become.
    let mut whole = joined.clone();
    for (one, two, pass) in ways {
        let firsts = (first_of(&mut joined, one), first_of(&mut joined, two));
        let (first, last) = (firsts.0.min(firsts.1), firsts.0.max(firsts.1));
        joined[last as usize] = first;
        let (a, b) = (whole[firsts.0 as usize], whole[firsts.1 as usize]);
        for (from, to) in [(a, two), (b, one)] {
            if from != OUTSIDE {
                let hollow = &mut hollows[from as usize];
                (hollow.spill, hollow.beyond) = (pass.height, to);
            }
        }
        // The first of those that run out is always what lies outside.
        if first == OUTSIDE {
            continue;
        }
        let new = hollows.len() as u32;
        (hollows[a as usize].parent, hollows[a as usize].beside) = (new, b);
        (hollows[b as usize].parent, hollows[b as usize].beside) = (new, a);
        let (left, right) = (hollows[a as usize].lowest, hollows[b as usize].lowest);
        let place = |at: u32| pits[at as usize];
        let is_left = (place(left).0.total_cmp(&place(right).0))
            .then(place(left).1.cmp(&place(right).1))
            .is_lt();
        let lowest = if is_left { left } else { right };
        hollows.push(alone(lowest as usize, pass.height));
        whole[first as usize] = new;
    }
    // Ancestors far enough up that any is reached in few steps, as in Myers' random-access lists.
    let mut above = vec![0u32; hollows.len()];
    for at in (1..hollows.len()).rev() {
        let parent = hollows[at].parent as usize;
        above[at] = above[parent] + 1;
        if parent == OUTSIDE as usize {
            continue;
        }
        let far = hollows[parent].jump as usize;
        let farther = hollows[far].jump as usize;
        let alike = above[parent] - above[far] == above[far] - above[farther];
        hollows[at].jump = if alike { farther } else { parent } as u32;
    }
    hollows
}
