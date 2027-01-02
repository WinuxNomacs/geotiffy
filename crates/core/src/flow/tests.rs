//! Checked against plain versions that work on the whole layer at once, on layers small enough for them.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::ops::ControlFlow;

use super::rain::RainTree;
use super::*;
use crate::water::Outlet;

/// Heights in memory, with what came out.
#[derive(Debug)]
struct Memory {
    width: usize,
    heights: Vec<f64>,
    filled: Vec<f64>,
    directions: Vec<u8>,
    drained: Vec<f64>,
    basins: Vec<u32>,
    /// Each line's order, what drains through its last cell, its length and its cells.
    streams: Vec<(u32, f64, f64, Vec<u64>)>,
}

impl Memory {
    fn new(heights: &[f64], width: usize) -> Self {
        let count = heights.len();
        Memory {
            width,
            heights: heights.to_vec(),
            filled: vec![-1.0; count],
            directions: vec![254; count],
            drained: vec![-1.0; count],
            basins: vec![u32::MAX; count],
            streams: Vec::new(),
        }
    }

    fn put<T: Copy>(width: usize, into: &mut [T], window: Window, values: &[T]) {
        for y in 0..window.height {
            for x in 0..window.width {
                into[(window.y + y) * width + window.x + x] = values[y * window.width + x];
            }
        }
    }
}

impl Source for Memory {
    fn read(&mut self, window: Window) -> Result<Vec<f64>> {
        let mut values = Vec::with_capacity(window.width * window.height);
        for y in window.y..window.y + window.height {
            let from = y * self.width + window.x;
            values.extend_from_slice(&self.heights[from..from + window.width]);
        }
        Ok(values)
    }
}

impl Sink for Memory {
    fn filled(&mut self, window: Window, _heights: &[f64], values: &[f64]) -> Result<()> {
        Memory::put(self.width, &mut self.filled, window, values);
        Ok(())
    }

    fn directions(&mut self, window: Window, values: &[u8]) -> Result<()> {
        Memory::put(self.width, &mut self.directions, window, values);
        Ok(())
    }

    fn drained(&mut self, window: Window, values: &[f64]) -> Result<()> {
        Memory::put(self.width, &mut self.drained, window, values);
        Ok(())
    }

    fn basins(&mut self, window: Window, values: &[u32]) -> Result<()> {
        Memory::put(self.width, &mut self.basins, window, values);
        Ok(())
    }

    fn streams(&mut self, links: &[Link], cells: &mut Spread) -> Result<usize> {
        for link in links {
            let found = cells.read(link.first, link.count)?;
            self.streams
                .push((link.order, link.drains, link.length, found));
        }
        Ok(links.len())
    }
}

/// Steps of 1 across and 2 down, so that cells are 2 large.
const ACROSS: f64 = 1.0;
const DOWN: f64 = 2.0;

fn measures(width: usize, height: usize) -> Measures {
    Measures {
        lengths: vec![(ACROSS, DOWN); height],
        areas: PixelAreas::under(None, [0.0, ACROSS, 0.0, 0.0, 0.0, -DOWN], (width, height)),
    }
}

const ALL: Wanted = Wanted {
    filled: true,
    directions: true,
    drained: true,
    streams: false,
    basins: false,
    least: f64::INFINITY,
    most_lines: MOST_STREAMS,
};

fn flow_in(
    heights: &[f64],
    width: usize,
    tile: (usize, usize),
    kept: usize,
) -> (Memory, Flow, bool) {
    flow_with(heights, width, tile, kept, ALL).unwrap()
}

fn flow_with(
    heights: &[f64],
    width: usize,
    tile: (usize, usize),
    kept: usize,
    wanted: Wanted,
) -> Result<(Memory, Flow, bool)> {
    let height = heights.len() / width;
    let layout = Layout::new(width, height, tile);
    let mut memory = Memory::new(heights, width);
    let folder = tempfile::tempdir().unwrap();
    let mut store = Store::new(folder.path(), kept);
    let mut source = Memory::new(heights, width);
    let flow = run(
        &layout,
        &mut source,
        &measures(width, height),
        wanted,
        &mut memory,
        &mut store,
        &mut |_| ControlFlow::Continue(()),
    )?;
    Ok((memory, flow, store.used_files()))
}

fn neighbours(cell: usize, width: usize, height: usize) -> impl Iterator<Item = (usize, usize)> {
    let (x, y) = (cell % width, cell / width);
    AROUND_WAYS
        .iter()
        .enumerate()
        .filter_map(move |(way, &(right, down))| {
            let x = x.checked_add_signed(right).filter(|&x| x < width)?;
            let y = y.checked_add_signed(down).filter(|&y| y < height)?;
            Some((way, y * width + x))
        })
}

use layout::AROUND as AROUND_WAYS;

/// Priority-Flood over the whole layer, from its edge and from the cells next to ground without heights.
fn filled_whole(heights: &[f64], width: usize) -> Vec<f64> {
    let height = heights.len() / width;
    let mut filled = heights.to_vec();
    let mut closed = vec![false; heights.len()];
    let mut open = BinaryHeap::new();
    for cell in 0..heights.len() {
        if heights[cell].is_nan() {
            continue;
        }
        let (x, y) = (cell % width, cell / width);
        let on_edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
        if on_edge || neighbours(cell, width, height).any(|(_, next)| heights[next].is_nan()) {
            closed[cell] = true;
            open.push(Reverse((Ordered(heights[cell]), cell)));
        }
    }
    while let Some(Reverse((Ordered(level), cell))) = open.pop() {
        for (_, next) in neighbours(cell, width, height) {
            if closed[next] || heights[next].is_nan() {
                continue;
            }
            closed[next] = true;
            filled[next] = filled[next].max(level);
            open.push(Reverse((Ordered(filled[next]), next)));
        }
        let _ = cell;
    }
    filled
}

#[derive(PartialEq, Clone, Copy)]
struct Ordered(f64);

impl Eq for Ordered {}

impl PartialOrd for Ordered {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ordered {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// The direction to the steepest lower neighbour, where there is one.
fn steepest(filled: &[f64], width: usize, cell: usize) -> Option<u8> {
    let height = filled.len() / width;
    let mut best = (0.0, None);
    for (way, next) in neighbours(cell, width, height) {
        if filled[next].is_nan() || filled[next] >= filled[cell] {
            continue;
        }
        let length = match way {
            0 | 4 => ACROSS,
            2 | 6 => DOWN,
            _ => ACROSS.hypot(DOWN),
        };
        let fall = (filled[cell] - filled[next]) / length;
        if fall > best.0 {
            best = (fall, Some(1u8 << way));
        }
    }
    best.1
}

fn is_outlet(filled: &[f64], width: usize, cell: usize) -> bool {
    let height = filled.len() / width;
    let (x, y) = (cell % width, cell / width);
    let on_edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
    on_edge || neighbours(cell, width, height).any(|(_, next)| filled[next].is_nan())
}

/// Where a direction leads.
fn next_of(cell: usize, direction: u8, width: usize, height: usize) -> Option<usize> {
    if direction == FLOWS_OUT || direction == NO_DIRECTION {
        return None;
    }
    let way = direction.trailing_zeros() as usize;
    let (right, down) = AROUND_WAYS[way];
    let x = (cell % width)
        .checked_add_signed(right)
        .filter(|&x| x < width)?;
    let y = (cell / width)
        .checked_add_signed(down)
        .filter(|&y| y < height)?;
    Some(y * width + x)
}

/// Checks that water from every cell runs downhill, or along level ground, to where it leaves the layer, and returns how
/// many steps it takes from each.
fn check_directions(filled: &[f64], directions: &[u8], width: usize) -> Vec<usize> {
    let height = filled.len() / width;
    let mut steps = vec![0; filled.len()];
    for start in 0..filled.len() {
        if filled[start].is_nan() {
            assert_eq!(directions[start], NO_DIRECTION, "{start}");
            continue;
        }
        let lower = steepest(filled, width, start);
        match lower {
            Some(direction) => assert_eq!(
                directions[start], direction,
                "the steepest way from {start}"
            ),
            None if is_outlet(filled, width, start) => {
                assert_eq!(directions[start], FLOWS_OUT, "{start}")
            }
            None => {}
        }
        let mut cell = start;
        let mut count = 0;
        while let Some(next) = next_of(cell, directions[cell], width, height) {
            assert!(
                filled[next] <= filled[cell],
                "water from {start} runs up from {cell} to {next}"
            );
            assert!(!filled[next].is_nan());
            cell = next;
            count += 1;
            assert!(count <= filled.len(), "water from {start} runs in a circle");
        }
        assert_eq!(
            directions[cell], FLOWS_OUT,
            "water from {start} stops at {cell}"
        );
        assert!(
            is_outlet(filled, width, cell),
            "water from {start} leaves the layer at {cell}"
        );
        steps[start] = count;
    }
    steps
}

/// The area through each cell, from the directions, over the whole layer.
fn drained_whole(directions: &[u8], width: usize) -> Vec<f64> {
    let height = directions.len() / width;
    let area = ACROSS * DOWN;
    let mut drained = vec![f64::NAN; directions.len()];
    let mut into = vec![0; directions.len()];
    for cell in 0..directions.len() {
        if let Some(next) = next_of(cell, directions[cell], width, height) {
            into[next] += 1;
        }
        if directions[cell] != NO_DIRECTION {
            drained[cell] = area;
        }
    }
    let mut waiting: VecDeque<usize> = (0..directions.len())
        .filter(|&cell| directions[cell] != NO_DIRECTION && into[cell] == 0)
        .collect();
    while let Some(cell) = waiting.pop_front() {
        if let Some(next) = next_of(cell, directions[cell], width, height) {
            drained[next] += drained[cell];
            into[next] -= 1;
            if into[next] == 0 {
                waiting.push_back(next);
            }
        }
    }
    drained
}

/// Numbers that look random, the same each time.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % below
    }
}

/// Ground of whole heights from 0 to `highest`, with many hollows and level stretches, and holes without data.
fn rough(width: usize, height: usize, highest: u64, holes: bool, seed: u64) -> Vec<f64> {
    let mut numbers = Numbers(seed);
    (0..width * height)
        .map(|_| match holes && numbers.next(17) == 0 {
            true => f64::NAN,
            false => numbers.next(highest + 1) as f64,
        })
        .collect()
}

fn check(heights: &[f64], width: usize, tile: (usize, usize)) -> Memory {
    let (memory, flow, _) = flow_in(heights, width, tile, usize::MAX);
    let expected = filled_whole(heights, width);
    for cell in 0..heights.len() {
        let (found, expected) = (memory.filled[cell], expected[cell]);
        assert!(
            found == expected || found.is_nan() && expected.is_nan(),
            "{width} wide in tiles of {tile:?}: cell {cell} filled to {found}, not {expected}"
        );
    }
    let raised = (0..heights.len())
        .filter(|&cell| expected[cell] > heights[cell])
        .count();
    assert_eq!(flow.raised, raised as u64);
    check_directions(&memory.filled, &memory.directions, width);
    let drained = drained_whole(&memory.directions, width);
    for cell in 0..heights.len() {
        let (found, expected) = (memory.drained[cell], drained[cell]);
        assert!(
            (found - expected).abs() <= 1e-9 * expected || found.is_nan() && expected.is_nan(),
            "{width} wide in tiles of {tile:?}: {found} drains through cell {cell}, not {expected}"
        );
    }
    let largest = drained
        .iter()
        .copied()
        .filter(|it| !it.is_nan())
        .fold(0.0, f64::max);
    let found = flow.largest_drained.unwrap();
    assert!(
        (found - largest).abs() <= 1e-9 * largest,
        "{found} {largest}"
    );
    memory
}

const TILES: [(usize, usize); 8] = [
    (1, 1),
    (2, 3),
    (3, 2),
    (4, 4),
    (5, 7),
    (1, 6),
    (6, 1),
    (1000, 1000),
];

#[test]
fn rough_ground_comes_out_the_same_in_tiles_of_any_size() {
    for (seed, (width, height)) in [(13, 9), (17, 23), (31, 30)].into_iter().enumerate() {
        for holes in [false, true] {
            let heights = rough(width, height, 6, holes, seed as u64 + 1);
            for tile in TILES {
                check(&heights, width, tile);
            }
        }
    }
}

#[test]
fn ground_with_a_height_of_its_own_for_each_cell_comes_out_the_same_in_tiles() {
    let heights = rough(25, 19, 1_000_000, true, 7);
    for tile in TILES {
        check(&heights, 25, tile);
    }
}

#[test]
fn layers_of_one_row_or_column_come_out_the_same_in_tiles() {
    for (width, height) in [(1, 20), (20, 1), (1, 1)] {
        let heights = rough(width, height, 4, false, 3);
        for tile in TILES {
            check(&heights, width, tile);
        }
    }
}

#[test]
fn a_hollow_over_many_tiles_fills_to_its_lowest_pass() {
    let size = 30;
    let mut heights = vec![0.0; size * size];
    for y in 0..size {
        for x in 0..size {
            let from_middle = (x as f64 - 15.0).hypot(y as f64 - 15.0);
            // A bowl with a rim from 12 to 14 cells from the middle, too thick to leak between its cells, and a pass in it to the east.
            heights[y * size + x] = match from_middle {
                d if d < 12.0 => d / 4.0,
                d if d < 14.0 => {
                    if x > 25 && (y as isize - 15).abs() <= 1 {
                        9.0
                    } else {
                        20.0
                    }
                }
                _ => 1.0,
            };
        }
    }
    let memory = check(&heights, size, (4, 4));
    assert_eq!(memory.filled[15 * size + 15], 9.0);
    assert_eq!(memory.filled[15 * size + 5], 9.0);
    // Everything in the bowl drains through the outer cells of the pass.
    let through: f64 = (14..=16).map(|y| memory.drained[y * size + 28]).sum();
    let bowl = heights.iter().filter(|&&it| it < 9.0 && it != 1.0).count();
    assert!(through >= bowl as f64 * ACROSS * DOWN, "{through} {bowl}");
}

#[test]
fn level_ground_drains_to_the_edge_by_short_ways_also_across_tiles() {
    let size = 40;
    let heights = vec![5.0; size * size];
    for tile in [(1000, 1000), (7, 7), (3, 5), (1, 1)] {
        let (memory, _, _) = flow_in(&heights, size, tile, usize::MAX);
        let steps = check_directions(&memory.filled, &memory.directions, size);
        for (cell, &steps) in steps.iter().enumerate() {
            let (x, y) = (cell % size, cell / size);
            let to_edge = x.min(y).min(size - 1 - x).min(size - 1 - y);
            assert!(
                steps <= 2 * to_edge + 2,
                "{tile:?}: {steps} steps from {x}, {y}"
            );
            if tile.0 > size {
                assert_eq!(steps, to_edge, "{x}, {y}");
            }
        }
    }
}

#[test]
fn on_level_ground_water_turns_away_from_higher_ground() {
    // Level ground between a wall above and on the left and lower ground on the right, along which water leaves.
    let (width, height) = (8, 6);
    let mut heights = vec![5.0; width * height];
    for x in 0..width {
        heights[x] = 9.0;
        heights[(height - 1) * width + x] = 9.0;
    }
    for y in 0..height {
        heights[y * width] = 9.0;
        heights[y * width + width - 1] = 1.0;
    }
    let (memory, _, _) = flow_in(&heights, width, (1000, 1000), usize::MAX);
    check_directions(&memory.filled, &memory.directions, width);
    // Below the wall, water turns south-east, away from it, rather than straight east.
    assert_eq!(memory.directions[width + 2], 2);
    // Along the middle it runs east.
    let middle: Vec<u8> = (2..6).map(|x| memory.directions[2 * width + x]).collect();
    assert!(middle.contains(&1), "{middle:?}");
}

#[test]
fn water_leaves_the_layer_by_its_edge_and_by_ground_without_heights() {
    let (width, height) = (5, 5);
    let mut heights = vec![3.0; width * height];
    heights[12] = f64::NAN;
    let (memory, _, _) = flow_in(&heights, width, (2, 2), usize::MAX);
    for cell in 0..width * height {
        let expected = match cell {
            12 => NO_DIRECTION,
            // Every cell lies at the edge or next to the hole.
            _ => FLOWS_OUT,
        };
        assert_eq!(memory.directions[cell], expected, "{cell}");
        if cell != 12 {
            assert_eq!(memory.drained[cell], ACROSS * DOWN);
        }
    }
    assert!(memory.drained[12].is_nan() && memory.filled[12].is_nan());
}

#[test]
fn tiles_that_wait_in_files_give_the_same() {
    let heights = rough(23, 17, 5, true, 11);
    let (in_memory, _, used) = flow_in(&heights, 23, (4, 5), usize::MAX);
    assert!(!used);
    let (in_files, _, used) = flow_in(&heights, 23, (4, 5), 0);
    assert!(used);
    assert_eq!(in_memory.directions, in_files.directions);
    let bits = |values: &[f64]| values.iter().map(|it| it.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&in_memory.drained), bits(&in_files.drained));
    assert_eq!(bits(&in_memory.filled), bits(&in_files.filled));
}

#[test]
fn a_full_disk_stops_the_work_with_a_message() {
    let heights = rough(10, 10, 5, false, 2);
    let layout = Layout::new(10, 10, (3, 3));
    let folder = tempfile::tempdir().unwrap();
    let mut store = Store::new(folder.path(), 0);
    store.fails = true;
    let mut memory = Memory::new(&heights, 10);
    let mut source = Memory::new(&heights, 10);
    let error = run(
        &layout,
        &mut source,
        &measures(10, 10),
        ALL,
        &mut memory,
        &mut store,
        &mut |_| ControlFlow::Continue(()),
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("cannot keep a part of the work on the disk"),
        "{error}"
    );
}

#[test]
fn the_work_can_be_cancelled_and_reports_how_far_it_has_come() {
    let heights = rough(10, 10, 5, false, 2);
    let layout = Layout::new(10, 10, (3, 3));
    let folder = tempfile::tempdir().unwrap();
    for wanted in [
        ALL,
        Wanted {
            filled: true,
            directions: false,
            drained: false,
            ..ALL
        },
    ] {
        let mut store = Store::new(folder.path(), usize::MAX);
        let mut memory = Memory::new(&heights, 10);
        let mut source = Memory::new(&heights, 10);
        let mut reported = Vec::new();
        run(
            &layout,
            &mut source,
            &measures(10, 10),
            wanted,
            &mut memory,
            &mut store,
            &mut |done| {
                reported.push(done);
                ControlFlow::Continue(())
            },
        )
        .unwrap();
        assert!(
            reported.is_sorted() && reported.last() == Some(&1.0),
            "{reported:?}"
        );
        let mut store = Store::new(folder.path(), usize::MAX);
        let error = run(
            &layout,
            &mut source,
            &measures(10, 10),
            wanted,
            &mut memory,
            &mut store,
            &mut |done| match done > 0.5 {
                true => ControlFlow::Break(()),
                false => ControlFlow::Continue(()),
            },
        )
        .unwrap_err();
        assert!(error.is_cancelled());
    }
}

/// Everything, with streams that drain at least `cells` cells.
fn following(cells: f64) -> Wanted {
    Wanted {
        streams: true,
        basins: true,
        least: cells * ACROSS * DOWN,
        ..ALL
    }
}

/// The basin of each cell over the whole layer: the outlets that drain at least `least`, numbered in the order of the cells.
fn basins_whole(directions: &[u8], drained: &[f64], width: usize, least: f64) -> Vec<u32> {
    let height = directions.len() / width;
    let outlets: Vec<usize> = (0..directions.len())
        .filter(|&cell| directions[cell] == FLOWS_OUT && drained[cell] >= least)
        .collect();
    (0..directions.len())
        .map(|start| {
            if directions[start] == NO_DIRECTION {
                return 0;
            }
            let mut cell = start;
            while let Some(next) = next_of(cell, directions[cell], width, height) {
                cell = next;
            }
            outlets.binary_search(&cell).map_or(0, |at| at as u32 + 1)
        })
        .collect()
}

/// The lines of streams over the whole layer, in the order of the cells they begin at: each line's order, what drains through
/// its last cell, its length and its cells.
fn streams_whole(
    directions: &[u8],
    drained: &[f64],
    width: usize,
    least: f64,
) -> Vec<(u32, f64, f64, Vec<u64>)> {
    let height = directions.len() / width;
    let count = directions.len();
    let is_stream = |cell: usize| directions[cell] != NO_DIRECTION && drained[cell] >= least;
    let mut joined = vec![0; count];
    for cell in (0..count).filter(|&cell| is_stream(cell)) {
        if let Some(next) = next_of(cell, directions[cell], width, height) {
            joined[next] += 1;
        }
    }
    // The order of each cell, from the tops of the streams down.
    let mut orders = vec![0u32; count];
    let mut highest = vec![(0u32, 0u32); count];
    let mut waiting = joined.clone();
    let mut ready: Vec<usize> = (0..count)
        .filter(|&cell| is_stream(cell) && joined[cell] == 0)
        .collect();
    while let Some(cell) = ready.pop() {
        orders[cell] = match highest[cell] {
            (0, _) => 1,
            (order, 1) => order,
            (order, _) => order + 1,
        };
        if let Some(next) = next_of(cell, directions[cell], width, height) {
            let (order, many) = &mut highest[next];
            if orders[cell] > *order {
                (*order, *many) = (orders[cell], 1);
            } else if orders[cell] == *order {
                *many += 1;
            }
            waiting[next] -= 1;
            if waiting[next] == 0 {
                ready.push(next);
            }
        }
    }
    let step = |from: usize, to: usize| {
        let (right, down) = (to % width != from % width, to / width != from / width);
        match (right, down) {
            (true, false) => ACROSS,
            (false, true) => DOWN,
            _ => ACROSS.hypot(DOWN),
        }
    };
    let mut lines = Vec::new();
    for start in (0..count).filter(|&cell| is_stream(cell) && joined[cell] != 1) {
        let (mut cell, mut cells, mut length) = (start, vec![start as u64], 0.0);
        while let Some(next) = next_of(cell, directions[cell], width, height) {
            length += step(cell, next);
            cells.push(next as u64);
            if joined[next] >= 2 {
                break;
            }
            cell = next;
        }
        lines.push((orders[start], drained[cell], length, cells));
    }
    lines
}

fn check_following(heights: &[f64], width: usize, tile: (usize, usize), cells: f64, kept: usize) {
    let wanted = following(cells);
    let (memory, flow, _) = match flow_with(heights, width, tile, kept, wanted) {
        Ok(found) => found,
        Err(error) => {
            // Nothing drains that much.
            let (_, flow, _) = flow_in(heights, width, tile, usize::MAX);
            assert!(flow.largest_drained.unwrap() < wanted.least, "{error}");
            assert!(
                error.to_string().contains("no place drains that much"),
                "{error}"
            );
            return;
        }
    };
    let whole = basins_whole(&memory.directions, &memory.drained, width, wanted.least);
    assert_eq!(
        memory.basins, whole,
        "{width} wide in tiles of {tile:?}, {cells} cells"
    );
    assert_eq!(
        flow.basins,
        Some(whole.iter().copied().max().unwrap_or(0) as usize)
    );
    let whole = streams_whole(&memory.directions, &memory.drained, width, wanted.least);
    assert_eq!(
        memory.streams.len(),
        whole.len(),
        "{width} wide in tiles of {tile:?}"
    );
    for (found, expected) in memory.streams.iter().zip(&whole) {
        let what =
            format!("{width} wide in tiles of {tile:?}, {cells} cells: {found:?} {expected:?}");
        assert_eq!((found.0, &found.3), (expected.0, &expected.3), "{what}");
        assert!((found.1 - expected.1).abs() <= 1e-9 * expected.1, "{what}");
        assert!(
            (found.2 - expected.2).abs() <= 1e-9 * expected.2.max(1.0),
            "{what}"
        );
    }
    assert_eq!(flow.streams, Some(whole.len()));
    assert_eq!(flow.highest_order, whole.iter().map(|it| it.0).max());
}

#[test]
fn streams_and_basins_come_out_the_same_in_tiles_of_any_size() {
    for (seed, (width, height)) in [(13, 9), (17, 23), (31, 30)].into_iter().enumerate() {
        for holes in [false, true] {
            let heights = rough(width, height, 6, holes, seed as u64 + 1);
            for tile in TILES {
                for cells in [1.0, 3.0, 12.0] {
                    check_following(&heights, width, tile, cells, usize::MAX);
                }
            }
        }
    }
}

#[test]
fn streams_of_higher_orders_form_on_rough_ground() {
    let heights = rough(40, 40, 1_000_000, false, 5);
    let (memory, _, _) = flow_with(&heights, 40, (7, 6), usize::MAX, following(2.0)).unwrap();
    let highest = memory.streams.iter().map(|it| it.0).max().unwrap();
    assert!(highest >= 3, "{highest}");
    // Lines meet: one that runs into a join ends at the first cell of the line that leaves it.
    let starts: Vec<u64> = memory.streams.iter().map(|it| it.3[0]).collect();
    for line in &memory.streams {
        let last = *line.3.last().unwrap();
        let joins = starts.contains(&last);
        assert!(joins || line.3.len() == 1 || memory.directions[last as usize] == FLOWS_OUT);
    }
}

#[test]
fn layers_of_one_row_or_column_have_streams_and_basins_in_tiles() {
    for (width, height) in [(1, 20), (20, 1), (1, 1)] {
        let heights = rough(width, height, 4, false, 3);
        for tile in TILES {
            check_following(&heights, width, tile, 2.0, usize::MAX);
        }
    }
}

#[test]
fn streams_whose_cells_wait_in_a_file_give_the_same() {
    let heights = rough(23, 17, 5, true, 11);
    let (in_memory, _, _) = flow_with(&heights, 23, (4, 5), usize::MAX, following(2.0)).unwrap();
    let (in_files, _, used) = flow_with(&heights, 23, (4, 5), 0, following(2.0)).unwrap();
    assert!(used);
    assert_eq!(in_memory.basins, in_files.basins);
    assert_eq!(in_memory.streams, in_files.streams);
    check_following(&heights, 23, (4, 5), 2.0, 0);
}

#[test]
fn streams_that_drain_more_than_any_place_are_refused_with_the_most_there_is() {
    let heights = rough(10, 10, 5, false, 2);
    let error = flow_with(&heights, 10, (3, 3), usize::MAX, following(1000.0)).unwrap_err();
    let error = error.to_string();
    assert!(
        error.contains("0.20 ha, and no place drains that much: the most is"),
        "{error}"
    );
}

#[test]
fn more_lines_of_streams_than_allowed_are_refused() {
    let heights = rough(20, 20, 5, false, 2);
    let (memory, _, _) = flow_with(&heights, 20, (6, 6), usize::MAX, following(1.0)).unwrap();
    let lines = memory.streams.len();
    let wanted = |most_lines| Wanted {
        most_lines,
        ..following(1.0)
    };
    assert!(flow_with(&heights, 20, (6, 6), usize::MAX, wanted(lines)).is_ok());
    let error = flow_with(&heights, 20, (6, 6), usize::MAX, wanted(lines - 1)).unwrap_err();
    assert!(error.to_string().contains("more than"), "{error}");
}

#[test]
fn hectares_are_written_as_people_read_them() {
    assert_eq!(hectares(0.0), "0 ha");
    assert_eq!(hectares(25_000.0), "2.50 ha");
    assert_eq!(hectares(3_456_789.0), "346 ha");
    assert_eq!(hectares(20.0), "0.0020 ha");
}

/// The flow of a layer kept to ask about places, worked out in tiles of `tile`, and what the same tiles give for the whole
/// layer.
fn field_in(
    heights: &[f64],
    width: usize,
    tile: (usize, usize),
    kept: usize,
) -> (FlowField, Memory) {
    let height = heights.len() / width;
    let layout = Layout::new(width, height, tile);
    let mut source = Memory::new(heights, width);
    let field = FlowField::build(
        layout,
        &mut source,
        measures(width, height),
        (Affine::UNPLACED, None),
        (&std::env::temp_dir(), (kept, kept)),
        &mut |_| ControlFlow::Continue(()),
    )
    .unwrap();
    let (memory, _, _) = flow_in(heights, width, tile, usize::MAX);
    (field, memory)
}

/// The cell whose middle is at a place of an unplaced raster.
fn cell_of((x, y): (f64, f64), width: usize) -> usize {
    (-y - 0.5).round() as usize * width + (x - 0.5).round() as usize
}

fn step_length(from: usize, to: usize, width: usize) -> f64 {
    match (from % width == to % width, from / width == to / width) {
        (false, true) => ACROSS,
        (true, false) => DOWN,
        _ => ACROSS.hypot(DOWN),
    }
}

/// The hollows along a way, over the whole layer: ground that filling raised, with the cells beside it, corners too, that
/// it raised. Each with its first and last point on the way, its greatest depth and its area.
fn hollows_whole(memory: &Memory, way: &[usize], least: f64) -> Vec<((usize, usize), f64, f64)> {
    let width = memory.width;
    let height = memory.heights.len() / width;
    let depth = |cell: usize| memory.filled[cell] - memory.heights[cell];
    let mut found = Vec::new();
    let mut index = 0;
    while index < way.len() {
        if depth(way[index]).is_nan() || depth(way[index]) <= 0.0 {
            index += 1;
            continue;
        }
        let first = index;
        while index + 1 < way.len() && depth(way[index + 1]) > 0.0 {
            index += 1;
        }
        let mut seen = vec![false; memory.heights.len()];
        let mut waiting = vec![way[first]];
        seen[way[first]] = true;
        let (mut deepest, mut cells) = (0.0f64, 0);
        while let Some(cell) = waiting.pop() {
            deepest = deepest.max(depth(cell));
            cells += 1;
            for (_, next) in neighbours(cell, width, height) {
                if depth(next) > 0.0 && !seen[next] {
                    seen[next] = true;
                    waiting.push(next);
                }
            }
        }
        if deepest >= least {
            found.push(((first, index), deepest, cells as f64 * ACROSS * DOWN));
        }
        index += 1;
    }
    found
}

fn check_downhill(heights: &[f64], width: usize, tile: (usize, usize), kept: usize, least: f64) {
    let (mut field, memory) = field_in(heights, width, tile, kept);
    // Once with every hollow measured anew, and once with each kept from the first way that meets it.
    for large in [usize::MAX, 1] {
        field.large = large;
        check_ways(&field, &memory, heights, width, tile, least);
    }
}

fn check_ways(
    field: &FlowField,
    memory: &Memory,
    heights: &[f64],
    width: usize,
    tile: (usize, usize),
    least: f64,
) {
    let height = heights.len() / width;
    let height_at = |(x, y): (usize, usize)| Ok(heights[y * width + x]);
    for start in 0..heights.len() {
        let found = field.downhill_from(
            (start % width, start / width),
            least,
            &mut { height_at },
            usize::MAX,
            &mut |_| ControlFlow::Continue(()),
        );
        if heights[start].is_nan() {
            assert_eq!(found.unwrap_err().to_string(), "there is no data there");
            continue;
        }
        let found = found.unwrap();
        let mut way = vec![start];
        while let Some(next) = next_of(
            *way.last().unwrap(),
            memory.directions[*way.last().unwrap()],
            width,
            height,
        ) {
            way.push(next);
        }
        let cells: Vec<usize> = found
            .line
            .iter()
            .map(|&place| cell_of(place, width))
            .collect();
        assert_eq!(
            cells, way,
            "{width} wide in tiles of {tile:?}, from {start}"
        );
        let length: f64 = way
            .windows(2)
            .map(|pair| step_length(pair[0], pair[1], width))
            .sum();
        assert!(
            (found.length - length).abs() < 1e-9,
            "{} {length}",
            found.length
        );
        assert_eq!(found.along.len(), way.len());
        assert_eq!(found.along.last().copied(), Some(found.length));
        let end = *way.last().unwrap();
        let (x, y) = (end % width, end / width);
        let on_edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
        assert_eq!(
            found.end,
            if on_edge {
                Outlet::Edge
            } else {
                Outlet::NoData
            }
        );
        assert_eq!(found.drop(), heights[start] - heights[end]);
        let expected = hollows_whole(memory, &way, least);
        assert_eq!(
            found.hollows.len(),
            expected.len(),
            "{width} wide in tiles of {tile:?}, from {start}"
        );
        for (hollow, (points, depth, area)) in found.hollows.iter().zip(expected) {
            assert_eq!(hollow.points, points);
            assert!(
                (hollow.depth - depth).abs() <= 1e-6 * depth.max(1.0),
                "{} {depth}",
                hollow.depth
            );
            assert_eq!(hollow.area, area);
            assert!(hollow.is_whole);
            let deepest = cell_of(hollow.deepest, width);
            assert!(
                (memory.filled[deepest] - memory.heights[deepest] - depth).abs()
                    <= 1e-6 * depth.max(1.0)
            );
            assert!(
                (hollow.level - memory.filled[deepest]).abs() <= 1e-6 * hollow.level.abs().max(1.0)
            );
        }
    }
}

#[test]
fn the_way_of_water_follows_the_directions_to_where_it_leaves_the_layer_in_tiles_of_any_size() {
    for (seed, (width, height)) in [(13, 9), (17, 23)].into_iter().enumerate() {
        for holes in [false, true] {
            let heights = rough(width, height, 6, holes, seed as u64 + 1);
            for tile in TILES {
                for least in [0.0, 2.0] {
                    check_downhill(&heights, width, tile, usize::MAX, least);
                }
            }
        }
    }
    for (width, height) in [(1, 20), (20, 1), (1, 1)] {
        let heights = rough(width, height, 4, false, 3);
        for tile in TILES {
            check_downhill(&heights, width, tile, usize::MAX, 0.0);
        }
    }
}

#[test]
fn the_way_of_water_is_the_same_from_tiles_kept_in_files() {
    let heights = rough(17, 23, 6, true, 5);
    for tile in [(4, 4), (5, 7)] {
        check_downhill(&heights, 17, tile, 0, 1.0);
    }
}

/// Ground that falls to the west, with a bowl 3 deep in it.
fn sloping_bowl() -> (Vec<f64>, usize) {
    let (width, height) = (30, 11);
    let heights = (0..width * height)
        .map(|cell| {
            let (x, y) = ((cell % width) as isize, (cell / width) as isize);
            match (x - 10).abs() <= 2 && (y - 5).abs() <= 2 {
                true => 4.0,
                false => x as f64,
            }
        })
        .collect();
    (heights, width)
}

#[test]
fn the_way_of_water_names_the_hollows_it_crosses_with_their_depth_and_level() {
    let (heights, width) = sloping_bowl();
    let (field, _) = field_in(&heights, width, (7, 4), usize::MAX);
    let height_at = |(x, y): (usize, usize)| Ok(heights[y * width + x]);
    let downhill = field
        .downhill_from((20, 5), 0.1, &mut { height_at }, usize::MAX, &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap();
    assert_eq!(downhill.end, Outlet::Edge);
    assert_eq!(downhill.drop(), 20.0);
    assert_eq!(downhill.line.len(), 21);
    let [hollow] = &downhill.hollows[..] else {
        panic!("{:?}", downhill.hollows);
    };
    // From the column 12 to the column 8.
    assert_eq!(hollow.points, (8, 12));
    assert_eq!((hollow.depth, hollow.level), (3.0, 7.0));
    assert_eq!(hollow.area, 25.0 * ACROSS * DOWN);
    assert!(hollow.is_whole);
    // Deeper than any hollow on the way, so none is named.
    let shallow = field
        .downhill_from((20, 5), 3.5, &mut { height_at }, usize::MAX, &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap();
    assert!(shallow.hollows.is_empty());
    // Measured only in part, it is at least as deep as found, and named.
    let partly = field
        .downhill_from((20, 5), 3.5, &mut { height_at }, 4, &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap();
    let [hollow] = &partly.hollows[..] else {
        panic!("{:?}", partly.hollows);
    };
    assert!(!hollow.is_whole);
    assert_eq!(hollow.area, 4.0 * ACROSS * DOWN);
}

/// Which cells drain to a cell: those whose water passes through it.
fn drains_to_whole(directions: &[u8], width: usize, outlet: usize) -> Vec<bool> {
    let height = directions.len() / width;
    (0..directions.len())
        .map(|start| {
            if directions[start] == NO_DIRECTION {
                return false;
            }
            let mut cell = start;
            loop {
                if cell == outlet {
                    return true;
                }
                match next_of(cell, directions[cell], width, height) {
                    Some(next) => cell = next,
                    None => return false,
                }
            }
        })
        .collect()
}

/// The cells of a watershed of an unplaced raster, in the whole layer.
fn cells_of(watershed: &Watershed, width: usize, height: usize) -> Vec<bool> {
    let grid = watershed.grid(usize::MAX);
    let (left, top) = (grid.transform[0] as usize, -grid.transform[3] as usize);
    let mut cells = vec![false; width * height];
    for (index, &inside) in grid.cells.iter().enumerate() {
        if inside {
            cells[(top + index / grid.width) * width + left + index % grid.width] = true;
        }
    }
    cells
}

fn check_drains_to(heights: &[f64], width: usize, tile: (usize, usize), kept: usize) {
    let (field, memory) = field_in(heights, width, tile, kept);
    let height = heights.len() / width;
    for outlet in 0..heights.len() {
        let at = ((outlet % width) as f64 + 0.5, (outlet / width) as f64 + 0.5);
        let found = field.drains_to(at, 0, &mut |_| ControlFlow::Continue(()));
        if heights[outlet].is_nan() {
            assert_eq!(found.unwrap_err().to_string(), "there is no data there");
            continue;
        }
        let found = found.unwrap();
        assert_eq!(cell_of(found.outlet, width), outlet);
        assert_eq!(found.moved, 0.0);
        let expected = drains_to_whole(&memory.directions, width, outlet);
        assert_eq!(
            cells_of(&found, width, height),
            expected,
            "{width} wide in tiles of {tile:?}, to {outlet}"
        );
        let count = expected.iter().filter(|&&it| it).count();
        assert_eq!(found.cells, count as u64);
        assert_eq!(found.area, count as f64 * ACROSS * DOWN);
        assert_eq!(found.area, memory.drained[outlet]);
    }
}

#[test]
fn what_drains_to_a_place_is_every_cell_whose_water_passes_it_in_tiles_of_any_size() {
    for (seed, (width, height)) in [(13, 9), (17, 23)].into_iter().enumerate() {
        for holes in [false, true] {
            let heights = rough(width, height, 6, holes, seed as u64 + 1);
            for tile in TILES {
                check_drains_to(&heights, width, tile, usize::MAX);
            }
        }
    }
    for (width, height) in [(1, 20), (20, 1), (1, 1)] {
        let heights = rough(width, height, 4, false, 3);
        for tile in TILES {
            check_drains_to(&heights, width, tile, usize::MAX);
        }
    }
    check_drains_to(&rough(17, 23, 6, true, 5), 17, (4, 4), 0);
}

#[test]
fn a_place_is_moved_onto_the_cell_nearby_that_drains_most() {
    let (width, height) = (17, 23);
    let heights = rough(width, height, 6, true, 9);
    let (field, memory) = field_in(&heights, width, (5, 7), usize::MAX);
    for snap in [1, 3] {
        for given in (0..heights.len()).step_by(7) {
            let (x, y) = (given % width, given / width);
            let found = field
                .drains_to((x as f64 + 0.5, y as f64 + 0.5), snap, &mut |_| {
                    ControlFlow::Continue(())
                })
                .unwrap();
            let mut best: Option<(usize, f64, usize)> = None;
            for (cell, &drained) in memory.drained.iter().enumerate() {
                let far = (cell % width).abs_diff(x).pow(2) + (cell / width).abs_diff(y).pow(2);
                if far > snap * snap || drained.is_nan() {
                    continue;
                }
                if best.is_none_or(|(_, most, nearest)| {
                    drained > most || drained == most && far < nearest
                }) {
                    best = Some((cell, drained, far));
                }
            }
            let (cell, drained, far) = best.unwrap();
            assert_eq!(cell_of(found.outlet, width), cell, "{snap} from {given}");
            assert_eq!(found.area, drained);
            assert_eq!(found.moved, (far as f64).sqrt());
        }
    }
    let error = field.drains_to(
        (0.5, 0.5),
        MOST_SNAP + 1,
        &mut |_| ControlFlow::Continue(()),
    );
    assert!(
        error
            .unwrap_err()
            .to_string()
            .contains("at most 1000 pixels")
    );
    let _ = height;
}

#[test]
fn places_outside_the_layer_and_hollows_of_no_depth_are_refused() {
    let (heights, width) = sloping_bowl();
    let (field, _) = field_in(&heights, width, (7, 4), usize::MAX);
    let outside = field.drains_to((30.0, 2.0), 0, &mut |_| ControlFlow::Continue(()));
    assert_eq!(
        outside.unwrap_err().to_string(),
        "the place lies outside the layer"
    );
    let outside = field.drains_to((2.0, -0.5), 0, &mut |_| ControlFlow::Continue(()));
    assert_eq!(
        outside.unwrap_err().to_string(),
        "the place lies outside the layer"
    );
    let height_at = |(x, y): (usize, usize)| Ok(heights[y * width + x]);
    let negative = field.downhill_from((20, 5), -1.0, &mut { height_at }, usize::MAX, &mut |_| {
        ControlFlow::Continue(())
    });
    assert!(negative.unwrap_err().to_string().contains("0 or more"));
}

/// Where a pond is deepest and runs over, as cells, with its depth, level, area, volume and what drains through it.
type PlainPond = ((usize, usize), [f64; 5]);

/// The ponds of a layer, cell by cell, as plainly as it can be said: cells that filling raised and that touch.
fn ponds_whole(memory: &Memory) -> Vec<PlainPond> {
    let (width, height) = (memory.width, memory.heights.len() / memory.width);
    let depth = |cell: usize| match memory.heights[cell].is_nan() {
        true => 0.0,
        false => memory.filled[cell] - memory.heights[cell],
    };
    let mut seen = vec![false; memory.heights.len()];
    let mut ponds = Vec::new();
    for start in 0..seen.len() {
        if seen[start] || depth(start) <= 0.0 {
            continue;
        }
        seen[start] = true;
        let mut cells = vec![start];
        let mut next = 0;
        while next < cells.len() {
            for (_, beside) in neighbours(cells[next], width, height) {
                if !seen[beside] && depth(beside) > 0.0 {
                    seen[beside] = true;
                    cells.push(beside);
                }
            }
            next += 1;
        }
        cells.sort_unstable();
        let mut deepest = start;
        let mut spill: Option<(f64, usize)> = None;
        // Over a level rim water leaves at several cells, each with a part of what drains through the pond.
        let mut through = 0.0;
        for &cell in &cells {
            if depth(cell) > depth(deepest) {
                deepest = cell;
            }
            let to = next_of(cell, memory.directions[cell], width, height).unwrap();
            let drained = memory.drained[cell];
            let is_more = |(most, at)| drained > most || (drained == most && to < at);
            if depth(to) <= 0.0 {
                through += drained;
                if spill.is_none_or(is_more) {
                    spill = Some((drained, to));
                }
            }
        }
        let (_, spill) = spill.unwrap();
        let drains = through;
        let depths: f64 = cells.iter().map(|&cell| depth(cell)).sum();
        let numbers = [
            depth(deepest),
            memory.filled[deepest],
            cells.len() as f64 * ACROSS * DOWN,
            depths * ACROSS * DOWN,
            drains,
        ];
        ponds.push(((deepest, spill), numbers));
    }
    ponds.sort_by_key(|pond| pond.0);
    ponds
}

fn nothing_around(width: usize, height: usize) -> Surroundings {
    Surroundings {
        pixels: (width, height),
        columns: 1,
        flags: vec![0],
    }
}

const EVERY: Least = Least {
    depth: 0.0,
    area: 0.0,
};

fn check_ponds(heights: &[f64], width: usize, tile: (usize, usize), kept: usize) -> usize {
    let (field, memory) = field_in(heights, width, tile, kept);
    let around = nothing_around(width, heights.len() / width);
    let mut source = Memory::new(heights, width);
    let go_on = &mut |_| ControlFlow::Continue(());
    let ponds = field
        .ponds_of(&mut source, 1.0, EVERY, &around, go_on)
        .unwrap();
    assert_eq!(ponds.smaller, 0);
    let volumes: Vec<f64> = ponds.list.iter().map(|pond| pond.volume).collect();
    assert!(volumes.is_sorted_by(|one, two| one >= two), "{volumes:?}");
    let mut found: Vec<PlainPond> = (ponds.list.iter())
        .map(|pond| {
            let cells = (cell_of(pond.deepest, width), cell_of(pond.spill, width));
            (
                cells,
                [pond.depth, pond.level, pond.area, pond.volume, pond.drains],
            )
        })
        .collect();
    found.sort_by_key(|pond| pond.0);
    // Its own cells drain through a pond at the least.
    for (cells, [_, _, area, _, drains]) in &found {
        assert!(
            drains >= area,
            "{drains} drain through the pond at {cells:?} of {area}"
        );
    }
    assert_eq!(found, ponds_whole(&memory), "tiles of {tile:?}");
    found.len()
}

#[test]
fn ponds_are_every_hollow_with_its_size_in_tiles_of_any_size() {
    let mut found = 0;
    for seed in 1..=12 {
        // Whole heights, of which few are many levels and ties, and many are hollows within hollows.
        let highest = [3, 9, 60][seed as usize % 3];
        let heights = rough(23, 17, highest, seed % 2 == 0, seed);
        for tile in [(100, 100), (8, 8), (5, 7), (3, 2), (1, 4), (1, 1)] {
            found += check_ponds(&heights, 23, tile, usize::MAX);
        }
        check_ponds(&heights, 23, (5, 5), 0);
    }
    assert!(found > 300, "{found}");
}

#[test]
fn ponds_smaller_than_asked_are_only_counted() {
    // Two hollows, 3 deep on one cell and 1 deep on four, in ground that is level.
    let mut heights = vec![5.0; 12 * 8];
    heights[2 * 12 + 2] = 2.0;
    heights[5 * 12 + 5..5 * 12 + 9].fill(4.0);
    let (field, _) = field_in(&heights, 12, (5, 5), usize::MAX);
    let around = nothing_around(12, 8);
    let ponds = |depth, area| {
        let mut source = Memory::new(&heights, 12);
        let least = Least { depth, area };
        let go_on = &mut |_| ControlFlow::Continue(());
        let ponds = field
            .ponds_of(&mut source, 1.0, least, &around, go_on)
            .unwrap();
        let depths: Vec<f64> = ponds.list.iter().map(|pond| pond.depth).collect();
        (depths, ponds.smaller)
    };
    assert_eq!(ponds(0.0, 0.0), (vec![1.0, 3.0], 0));
    assert_eq!(ponds(2.0, 0.0), (vec![3.0], 1));
    // A cell is 2 large.
    assert_eq!(ponds(0.0, 2.5), (vec![1.0], 1));
    assert_eq!(ponds(2.0, 2.5), (vec![], 2));
}

/// How high, and in which order of cells.
type Key = (f64, usize);

/// Where the water of each cell runs over the ground as it is: `Err` with the cell itself when it stays there, and `Ok(None)` out of the
/// layer.
fn runs_to(heights: &[f64], width: usize, start: usize) -> Option<usize> {
    let height = heights.len() / width;
    let mut cell = start;
    loop {
        let own = heights[cell];
        let mut steepest: Option<(f64, usize)> = None;
        let mut level = None;
        let mut beside = 0;
        for (_, next) in neighbours(cell, width, height) {
            if heights[next].is_nan() {
                continue;
            }
            beside += 1;
            let slope = (own - heights[next]) / step_length(cell, next, width);
            if slope > 0.0 && steepest.is_none_or(|(most, _)| slope > most) {
                steepest = Some((slope, next));
            }
            if slope == 0.0 && next < cell && level.is_none_or(|first| next < first) {
                level = Some(next);
            }
        }
        cell = match (steepest, level) {
            (Some((_, next)), _) => next,
            // Beside nothing, or beside the outside of the layer.
            (None, _) if beside < 8 => return None,
            (None, Some(next)) => next,
            (None, None) => return Some(cell),
        };
    }
}

/// A body of water as plainly as it can be said: the lowest places it covers, and how much there is.
#[derive(Debug, Clone)]
struct PlainPool {
    pits: Vec<usize>,
    water: f64,
    /// The full ones that became this one.
    parts: Vec<PlainPool>,
}

impl PlainPool {
    /// Those that stand for themselves: where no water came on top, the parts only touch.
    fn apart(self) -> Vec<PlainPool> {
        let below: f64 = self.parts.iter().map(|part| part.water).sum();
        match !self.parts.is_empty() && self.water <= below + 1e-9 {
            true => self.parts.into_iter().flat_map(PlainPool::apart).collect(),
            false => vec![self],
        }
    }
}

/// Lets rain fall on a layer held in memory, and moves what is too much from one body of water to the next, one at a time. Gives
/// what stands in each, by its lowest place, with its level, and what leaves the layer.
fn rain_whole(
    heights: &[f64],
    width: usize,
    runs_off: &dyn Fn(usize) -> f64,
) -> (Vec<(usize, f64, f64)>, f64) {
    let height = heights.len() / width;
    let with_data = |cell: &usize| !heights[*cell].is_nan();
    let ends: Vec<Option<usize>> = (0..heights.len())
        .map(|cell| {
            with_data(&cell)
                .then(|| runs_to(heights, width, cell))
                .flatten()
        })
        .collect();
    let mut left = 0.0;
    let mut pools: Vec<PlainPool> = Vec::new();
    for cell in (0..heights.len()).filter(with_data) {
        let water = runs_off(cell) * ACROSS * DOWN;
        match ends[cell] {
            None => left += water,
            Some(pit) => match pools.iter_mut().find(|pool| pool.pits[0] == pit) {
                Some(pool) => pool.water += water,
                None => pools.push(PlainPool {
                    pits: vec![pit],
                    water,
                    parts: Vec::new(),
                }),
            },
        }
    }
    let holds = |pits: &[usize], level: f64| -> f64 {
        (0..heights.len())
            .filter(|&cell| ends[cell].is_some_and(|end| pits.contains(&end)))
            .map(|cell| (level - heights[cell]).max(0.0) * ACROSS * DOWN)
            .sum()
    };
    // The lowest way out of a body of water, and the lowest place that it leads to.
    let way_out = |pits: &[usize]| -> (f64, Option<usize>) {
        let mut lowest: Option<((Key, Key), Option<usize>)> = None;
        for cell in (0..heights.len()).filter(with_data) {
            if !ends[cell].is_some_and(|end| pits.contains(&end)) {
                continue;
            }
            let own = (heights[cell], cell);
            let mut note = |key: (Key, Key), to| {
                if lowest.is_none_or(|(least, _)| key < least) {
                    lowest = Some((key, to));
                }
            };
            let mut beside = 0;
            for (_, next) in neighbours(cell, width, height) {
                if heights[next].is_nan() {
                    continue;
                }
                beside += 1;
                if ends[next].is_none_or(|end| !pits.contains(&end)) {
                    let other = (heights[next], next);
                    let is_higher = own > other;
                    let (high, low) = if is_higher {
                        (own, other)
                    } else {
                        (other, own)
                    };
                    note((high, (0.0, low.1)), ends[next]);
                }
            }
            if beside < 8 {
                note((own, (0.0, own.1)), None);
            }
        }
        let (key, to) = lowest.unwrap();
        (key.0.0, to)
    };
    loop {
        let too_full = pools.iter().enumerate().find_map(|(index, pool)| {
            let (level, to) = way_out(&pool.pits);
            let most = holds(&pool.pits, level);
            (pool.water > most + 1e-9).then_some((index, most, to))
        });
        let Some((index, most, to)) = too_full else {
            break;
        };
        let Some(to) = to else {
            left += pools[index].water - most;
            pools[index].water = most;
            continue;
        };
        let other = (pools.iter())
            .position(|pool| pool.pits.contains(&to))
            .unwrap();
        let (level, back) = way_out(&pools[other].pits);
        let other_holds = holds(&pools[other].pits, level);
        let is_full = pools[other].water >= other_holds - 1e-9;
        if is_full && back.is_some_and(|back| pools[index].pits.contains(&back)) {
            let (mut one, mut two) = (pools[index].clone(), pools[other].clone());
            // What is too much stands on top of both.
            let water = one.water + two.water;
            (one.water, two.water) = (most, other_holds);
            pools[index] = PlainPool {
                pits: [one.pits.as_slice(), &two.pits].concat(),
                water,
                parts: vec![one, two],
            };
            pools.remove(other);
        } else {
            pools[other].water += pools[index].water - most;
            pools[index].water = most;
        }
    }
    let mut found: Vec<(usize, f64, f64)> = (pools.into_iter())
        .flat_map(PlainPool::apart)
        .filter(|pool| pool.water > 1e-9)
        .map(|pool| {
            let (mut low, mut high) = (0.0, way_out(&pool.pits).0);
            for _ in 0..100 {
                let middle = (low + high) / 2.0;
                match holds(&pool.pits, middle) < pool.water {
                    true => low = middle,
                    false => high = middle,
                }
            }
            let place = |cell: &usize| (heights[*cell], *cell);
            let lowest = pool
                .pits
                .iter()
                .copied()
                .min_by(|one, two| place(one).partial_cmp(&place(two)).unwrap());
            (lowest.unwrap(), pool.water, high)
        })
        .collect();
    found.sort_by_key(|pool| pool.0);
    (found, left)
}

fn rain_tree(heights: &[f64], width: usize, tile: (usize, usize), kept: usize) -> RainTree {
    let height = heights.len() / width;
    RainTree::build(
        Layout::new(width, height, tile),
        &mut Memory::new(heights, width),
        &measures(width, height),
        1.0,
        (&std::env::temp_dir(), kept),
        usize::MAX,
        &mut |_| ControlFlow::Continue(()),
    )
    .unwrap()
}

/// How far apart the steps of the heights can be at most, on ground from 0 to `highest`.
fn check_rain(
    heights: &[f64],
    width: usize,
    tree: &RainTree,
    (rain, soaks): (f64, f64),
    highest: f64,
    expected: &(Vec<(usize, f64, f64)>, f64),
) {
    let fallen = tree.fall(rain, soaks);
    let (pools, _) = tree.pools(&fallen);
    let stands = tree.sums(&fallen.water);
    let mut found: Vec<(usize, f64, f64)> = (pools.iter())
        .map(|pool| {
            let (x, y) = pool.deepest;
            let depth = pool.level - heights[y * width + x];
            assert!((depth - pool.depth).abs() < 1e-12);
            (y * width + x, stands[pool.hollow as usize], pool.level)
        })
        .filter(|pool| pool.1 > 1e-9)
        .collect();
    found.sort_by_key(|pool| pool.0);
    assert_eq!(
        found.len(),
        expected.0.len(),
        "{rain}: {found:?} {expected:?}"
    );
    for (found, expected) in found.iter().zip(&expected.0) {
        assert_eq!(found.0, expected.0, "{rain}");
        assert!(
            (found.1 - expected.1).abs() < 1e-6,
            "{rain}: {found:?} {expected:?}"
        );
        let apart = (found.2 - expected.2).abs();
        assert!(apart <= highest / 64.0, "{rain}: {found:?} {expected:?}");
    }
    assert!(
        (fallen.left - expected.1).abs() < 1e-6,
        "{rain}: {fallen:?} {expected:?}"
    );
    let stands: f64 = fallen.water.iter().sum();
    let all = stands + fallen.soaked + fallen.left;
    assert!(
        (all - fallen.fell).abs() < 1e-9 * fallen.fell.max(1.0),
        "{all}"
    );
}

#[test]
fn rain_runs_from_hollow_to_hollow_as_one_by_one_in_tiles_of_any_size() {
    let (width, height) = (19, 14);
    let is_soft = |(x, y): (usize, usize)| (x / 4 + y / 3) % 2 == 0;
    let mut partly = 0;
    for seed in 1..=12 {
        let highest = [3, 9, 1000][seed as usize % 3];
        let heights = rough(width, height, highest, seed % 2 == 0, seed);
        let with_data = heights.iter().filter(|it| !it.is_nan()).count() as f64;
        let rains = [0.0, 0.05, 0.2, 0.6, 3.0].map(|part| part * highest as f64);
        let soaks = [0.0, 0.5, 1.0][seed as usize % 3];
        let expected = rains.map(|rain| {
            rain_whole(&heights, width, &|cell| {
                let soft = is_soft((cell % width, cell / width));
                rain * if soft { 1.0 - soaks } else { 1.0 }
            })
        });
        partly += expected[2].0.len();
        for (tile, kept) in [(100, 100), (8, 8), (5, 7), (3, 2), (1, 4), (1, 1), (6, 5)]
            .into_iter()
            .zip([
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                usize::MAX,
                0,
            ])
        {
            let mut tree = rain_tree(&heights, width, tile, kept);
            tree.soften(&measures(width, height), &is_soft, &mut |_| {
                ControlFlow::Continue(())
            })
            .unwrap();
            for (rain, expected) in rains.into_iter().zip(&expected) {
                check_rain(
                    &heights,
                    width,
                    &tree,
                    (rain, soaks),
                    highest as f64,
                    expected,
                );
                let fell = tree.fall(rain, soaks).fell;
                assert!((fell - rain * with_data * ACROSS * DOWN).abs() < 1e-6);
            }
        }
    }
    assert!(partly > 60, "{partly}");
}

#[test]
fn so_much_rain_that_all_is_full_gives_the_ponds_of_the_filled_heights() {
    for seed in 1..=12 {
        let highest = [3, 9, 1000][seed as usize % 3];
        let heights = rough(23, 17, highest, seed % 2 == 0, seed);
        for tile in [(100, 100), (5, 7), (3, 2)] {
            let (field, _) = field_in(&heights, 23, tile, usize::MAX);
            let mut source = Memory::new(&heights, 23);
            let around = nothing_around(23, 17);
            let go_on = &mut |_| ControlFlow::Continue(());
            let ponds = (field.ponds_of(&mut source, 1.0, EVERY, &around, go_on)).unwrap();
            let tree = rain_tree(&heights, 23, tile, usize::MAX);
            let cells: Vec<(usize, usize)> = (ponds.list.iter())
                .map(|pond| cell_of(pond.deepest, 23))
                .map(|cell| (cell % 23, cell / 23))
                .collect();
            let numbers = tree.ponds(&cells).unwrap();
            let fallen = tree.fall(1e9, 0.0);
            let mut stands = vec![0.0; ponds.list.len() + 1];
            for (&number, &water) in numbers.iter().zip(&fallen.water) {
                stands[number as usize] += water;
            }
            let (pools, _) = tree.pools(&fallen);
            assert!(
                stands[0] < 1e-9,
                "water stands beside the ponds: {stands:?}"
            );
            assert_eq!(pools.len(), ponds.list.len());
            for pool in pools {
                let pond = &ponds.list[numbers[pool.hollow as usize] as usize - 1];
                assert_eq!(pool.level, pond.level);
                assert!((pool.area - pond.area).abs() < 1e-6, "{pool:?} {pond:?}");
                assert!((stands[pond.number as usize] - pond.volume).abs() < 1e-3);
            }
        }
    }
}
