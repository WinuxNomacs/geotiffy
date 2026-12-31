//! What stands above the ground.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    BUILDING_MARK, BareGround, Change, ConvertOptions, Crs, Edit, Editing, GroundFilter, Named,
    Numbers, Raster, Spot, Standing, TREE_MARK, TakenOff, Task, Under, Window, compute,
    preview_computed, write_bare_ground,
};
use tempfile::TempDir;

/// The pixels of the site, in metres.
const PIXEL: f64 = 0.5;
const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn folder() -> (TempDir, impl Fn(&str) -> PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    (folder, move |name: &str| path.join(name))
}

/// The ground: rising 8 % to the east, in waves of 1.5 m to the north, so up to 13 % in all.
fn ground(x: usize, y: usize) -> f64 {
    let (east, north) = (x as f64 * PIXEL, y as f64 * PIXEL);
    0.08 * east + 1.5 * (north / 15.0).sin()
}

/// What stands on it, in pixels: buildings with flat roofs as (left, top, right, bottom, height), a tree as a cone.
const BUILDINGS: [(usize, usize, usize, usize, f64); 2] =
    [(40, 30, 64, 54, 6.0), (150, 120, 190, 150, 4.0)];
const TREE: (f64, f64, f64, f64) = (110.0, 80.0, 8.0, 7.0);
const PIT: (usize, usize) = (200, 30);
const SIZE: (usize, usize) = (240, 200);

/// How high something stands on the ground there.
fn standing(x: usize, y: usize) -> f64 {
    for (left, top, right, bottom, height) in BUILDINGS {
        if (left..right).contains(&x) && (top..bottom).contains(&y) {
            return height;
        }
    }
    let (column, row, radius, height) = TREE;
    let distance = (x as f64 - column).hypot(y as f64 - row);
    (height * (1.0 - distance / radius)).max(0.0)
}

/// How far a pixel lies from all that stands on the ground, in pixels.
fn clear_of_things(x: usize, y: usize) -> f64 {
    let mut nearest = f64::INFINITY;
    for (left, top, right, bottom, _) in BUILDINGS {
        let dx = (left as f64 - x as f64)
            .max(x as f64 - (right - 1) as f64)
            .max(0.0);
        let dy = (top as f64 - y as f64)
            .max(y as f64 - (bottom - 1) as f64)
            .max(0.0);
        nearest = nearest.min(dx.hypot(dy));
    }
    let (column, row, radius, _) = TREE;
    nearest = nearest.min(((x as f64 - column).hypot(y as f64 - row) - radius).max(0.0));
    nearest.min((x as f64 - PIT.0 as f64).hypot(y as f64 - PIT.1 as f64))
}

fn has_no_data(x: usize, y: usize) -> bool {
    x < 10 && y < 10
}

/// The site, in metres or with heights in another unit.
fn write_site(
    path: &Path,
    size: (usize, usize),
    unit: Option<(&str, f64)>,
    standing: impl Fn(usize, usize) -> f64,
) {
    let per_metre = unit.map_or(1.0, |(_, metre)| 1.0 / metre);
    test_files::write_heights(path, size, CORNER, PIXEL, |x, y| {
        if has_no_data(x, y) {
            return f32::NAN;
        }
        let low = if (x, y) == PIT { -10.0 } else { 0.0 };
        ((ground(x, y) + standing(x, y) + low) * per_metre) as f32
    });
    if let Some((name, _)) = unit {
        test_files::measure_in(path, name);
    }
}

/// The result is as large as was foretold, and lies alone in its folder.
fn attempt(
    file: &Path,
    filter: GroundFilter,
    options: &ConvertOptions,
) -> Result<(TempDir, Raster), String> {
    let task = Task::NotGround { band: 1, filter };
    let folder = tempfile::tempdir().unwrap();
    let result = folder.path().join("mask.tif");
    let raster = &Raster::open(file).unwrap();
    let named = [Named { name: "it", raster }];
    let outcome = compute(&task, &named, &result, options, &mut go_on);
    let left = fs::read_dir(folder.path()).unwrap().count();
    if let Err(error) = outcome {
        assert_eq!(left, 0);
        return Err(error.to_string());
    }
    assert_eq!(left, 1);
    let made = Raster::open(&result).unwrap();
    let outlook = preview_computed(&task, &named, options).unwrap();
    let info = made.info();
    assert_eq!((outlook.width, outlook.height), (info.width, info.height));
    Ok((folder, made))
}

/// Whether each pixel is marked as not ground.
fn marked(raster: &Raster) -> Vec<bool> {
    let info = raster.info();
    let (width, height) = (info.width, info.height);
    let everything = Window {
        x: 0,
        y: 0,
        width,
        height,
    };
    let values = raster.read(1, everything, width, height).unwrap();
    assert!(values.iter().all(|&value| value == 0.0 || value == 1.0));
    values.into_iter().map(|value| value == 1.0).collect()
}

#[test]
fn buildings_trees_and_a_pit_are_not_ground_and_the_sloping_ground_is() {
    let (_folder, at) = folder();
    let file = at("site.tif");
    write_site(&file, SIZE, None, standing);
    let (_made, mask) =
        attempt(&file, GroundFilter::default(), &ConvertOptions::default()).unwrap();
    let band = &mask.info().bands[0];
    assert_eq!((band.data_type.as_str(), band.nodata), ("Byte", Some(0.0)));
    let marked = marked(&mask);
    let mut wrong = Vec::new();
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let is_marked = marked[y * SIZE.0 + x];
            let stands = standing(x, y) > 2.0 || (x, y) == PIT;
            let problem = if has_no_data(x, y) {
                is_marked.then_some("without data, and marked")
            } else if near_a_wall(x, y) {
                // The ground and the roof are a pixel or two apart there.
                None
            } else if stands {
                (!is_marked).then_some("stands, and is ground")
            } else {
                (clear_of_things(x, y) > 6.0 && is_marked).then_some("ground, and marked")
            };
            wrong.extend(problem.map(|problem| (x, y, problem)));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong, such as {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(10)]
    );
}

/// Within two pixels of the wall of a building, inside or outside.
fn near_a_wall(x: usize, y: usize) -> bool {
    BUILDINGS.iter().any(|&(left, top, right, bottom, _)| {
        let within =
            |from: usize, to: usize, at: usize| (from.saturating_sub(2)..to + 2).contains(&at);
        let inside = |from: usize, to: usize, at: usize| (from + 2..to - 2).contains(&at);
        within(left, right, x)
            && within(top, bottom, y)
            && !(inside(left, right, x) && inside(top, bottom, y))
    })
}

const FILLED: BareGround = BareGround {
    band: 1,
    under: Under::Filled { smoothing: None },
    keeps_buildings: false,
    overwrite: false,
    record: false,
};

/// All heights of a file, from the top row down, and not a number where it has no data.
fn heights(file: &Path) -> Vec<f64> {
    let raster = Raster::open(file).unwrap();
    let info = raster.info();
    let (width, height) = (info.width, info.height);
    let everything = Window {
        x: 0,
        y: 0,
        width,
        height,
    };
    let nodata = info.bands[0].nodata;
    let values = raster.read(1, everything, width, height).unwrap();
    let is_empty = |value: f64| nodata.is_some_and(|nodata| value == nodata);
    (values.into_iter())
        .map(|value| if is_empty(value) { f64::NAN } else { value })
        .collect()
}

#[test]
fn bare_ground_is_the_surface_with_the_ground_around_where_a_corrected_mask_marks() {
    let (_folder, at) = folder();
    let (file, result) = (at("site.tif"), at("ground.tif"));
    write_site(&file, SIZE, None, standing);
    let (_made, mask) =
        attempt(&file, GroundFilter::default(), &ConvertOptions::default()).unwrap();
    // Corrected, and not saved: the first building is marked with its walls, and the tree is not to go.
    let mut editing = Editing::new(&mask).unwrap();
    let mut paint = |(left, top, right, bottom): (usize, usize, usize, usize), change| {
        for (row, column) in (top..bottom).flat_map(|row| (left..right).map(move |it| (row, it))) {
            let spot = Spot::Pixel { column, row };
            let edit = Edit {
                spot,
                bands: Vec::new(),
                change: Change::clone(&change),
            };
            editing.edit(&edit, &mut go_on).unwrap();
        }
    };
    let around = (38, 28, 66, 32);
    paint(around, Change::Values(vec![1.0]));
    let tree = (100, 70, 120, 90);
    paint(tree, Change::NoData);
    let corrected = Raster::open_edited(&editing.view().unwrap()).unwrap();
    let marked = marked(&corrected);

    let surface = Raster::open(&file).unwrap();
    let how = BareGround {
        record: true,
        ..FILLED
    };
    let taken_off = write_bare_ground(
        &surface,
        Standing::Marked(&corrected),
        &how,
        &result,
        &mut go_on,
    )
    .unwrap();
    let count = marked.iter().filter(|is| **is).count() as u64;
    assert_eq!(
        taken_off,
        TakenOff {
            pixels: count,
            kept: 0,
            empty: 0
        }
    );
    let (before, after) = (heights(&file), heights(&result));
    for (index, is_marked) in marked.iter().enumerate() {
        let (x, y) = (index % SIZE.0, index / SIZE.0);
        let (before, after) = (before[index], after[index]);
        match is_marked {
            true => assert!((after - ground(x, y)).abs() < 1.0, "{x}, {y}: {after}"),
            false => assert!(before == after || before.is_nan() && after.is_nan()),
        }
    }
    assert!(marked[30 * SIZE.0 + 39] && !marked[80 * SIZE.0 + 110]);
    let made = Raster::open(&result).unwrap().made_by().unwrap();
    let said = format!("{:?}", made.settings);
    assert!(said.contains("filled from the data around: the pixels that mask.tif marks, band 1"));
}

#[test]
fn bare_ground_without_a_mask_is_that_of_what_is_found() {
    let (_folder, at) = folder();
    let file = at("site.tif");
    write_site(&file, SIZE, None, standing);
    let (_made, mask) =
        attempt(&file, GroundFilter::default(), &ConvertOptions::default()).unwrap();
    let surface = Raster::open(&file).unwrap();
    let write = |standing, name: &str| {
        let result = at(name);
        let taken_off = write_bare_ground(&surface, standing, &FILLED, &result, &mut go_on);
        taken_off.map(|it| (it, fs::read(&result).unwrap()))
    };
    let marked = write(Standing::Marked(&mask), "marked.tif").unwrap();
    let found = write(Standing::Found(GroundFilter::default()), "found.tif").unwrap();
    assert!(marked == found);
    let steep = GroundFilter {
        slope: 0.0,
        ..Default::default()
    };
    let error = write(Standing::Found(steep), "no.tif")
        .unwrap_err()
        .to_string();
    assert!(error.contains("the slope of the ground"), "{error}");
    assert!(!at("no.tif").exists());
}

/// What stands on the ground can be left without data, and is so where the ground is too far away to fill it from.
#[test]
fn ground_that_nobody_saw_has_no_data_and_not_the_height_of_what_stood_there() {
    let (_folder, at) = folder();
    let (file, mask) = (at("wood.tif"), at("mask.tif"));
    // A wood across a strip of land. In its middle the ground is more than 1000 pixels away on both sides.
    let size = (2200, 24);
    let is_wood = |x: usize, _: usize| (50..2150).contains(&x);
    let all = 2100 * 24;
    let height = |x, y| if is_wood(x, y) { 25.0 } else { 5.0 };
    test_files::write_heights(&file, size, CORNER, PIXEL, height);
    test_files::write_heights(&mask, size, CORNER, PIXEL, |x, y| match is_wood(x, y) {
        true => 1.0,
        false => f32::NAN,
    });
    let open = |file: &Path| Raster::open(file).unwrap();
    let (surface, marks) = (open(&file), open(&mask));
    let write = |under, name: &str| {
        let how = BareGround { under, ..FILLED };
        let result = at(name);
        let taken_off = write_bare_ground(
            &surface,
            Standing::Marked(&marks),
            &how,
            &result,
            &mut go_on,
        )
        .unwrap();
        (taken_off, heights(&result))
    };
    let (filled, heights) = write(Under::Filled { smoothing: None }, "filled.tif");
    let empty = |heights: &[f64]| heights.iter().filter(|it| it.is_nan()).count() as u64;
    assert_eq!(filled.pixels, all);
    // Those 1001 pixels and more from both ends.
    assert_eq!((filled.empty, empty(&heights)), (100 * 24, 100 * 24));
    assert!((heights.iter()).all(|height| height.is_nan() || (height - 5.0).abs() < 1e-3));

    let (left, heights) = write(Under::NoData, "empty.tif");
    assert_eq!((left.pixels, left.empty), (all, all));
    assert_eq!(empty(&heights), all);
}

#[test]
fn bare_ground_never_replaces_the_surface_or_the_mask() {
    let (_folder, at) = folder();
    let (file, mask) = (at("site.tif"), at("mask.tif"));
    write_site(&file, SIZE, None, standing);
    let (made, marks) =
        attempt(&file, GroundFilter::default(), &ConvertOptions::default()).unwrap();
    fs::copy(&marks.info().path, &mask).unwrap();
    drop((marks, made));
    let (surface, marks) = (Raster::open(&file).unwrap(), Raster::open(&mask).unwrap());
    let how = BareGround {
        overwrite: true,
        ..FILLED
    };
    for result in [&file, &mask, &at("./mask.tif")] {
        let before = fs::read(result).unwrap();
        let outcome =
            write_bare_ground(&surface, Standing::Marked(&marks), &how, result, &mut go_on);
        let error = outcome.unwrap_err().to_string();
        assert!(error.contains("it is the file being read"), "{error}");
        assert_eq!(fs::read(result).unwrap(), before);
    }
}

#[test]
fn heights_in_feet_give_the_same() {
    let (_folder, at) = folder();
    let (metres, feet) = (at("metres.tif"), at("feet.tif"));
    write_site(&metres, SIZE, None, standing);
    write_site(&feet, SIZE, Some(("ft", 0.3048)), standing);
    let plain = ConvertOptions::default();
    let (_one, in_metres) = attempt(&metres, GroundFilter::default(), &plain).unwrap();
    let (_other, in_feet) = attempt(&feet, GroundFilter::default(), &plain).unwrap();
    let (in_metres, in_feet) = (marked(&in_metres), marked(&in_feet));
    assert!(in_metres.iter().filter(|is| **is).count() > 1000);
    assert_eq!(in_metres, in_feet);
}

/// A pointed hill of ground whose sides fall 50 %: each opening, with a disk one cell wider than the one before, lowers its top by
/// half a cell more, which is more than 15 % of the radius up to three cells, so its top is marked. With 60 % allowed it is ground,
/// and nothing stands out.
#[test]
fn ground_steeper_than_the_slope_allowed_is_marked() {
    let (_folder, at) = folder();
    let file = at("hill.tif");
    let size = (120, 120);
    test_files::write_heights(&file, size, CORNER, PIXEL, |x, y| {
        let distance = (x as f64 - 60.0).hypot(y as f64 - 60.0) * PIXEL;
        (20.0 - 0.5 * distance) as f32
    });
    let plain = ConvertOptions::default();
    let (_one, steep) = attempt(&file, GroundFilter::default(), &plain).unwrap();
    let steep = marked(&steep);
    assert!(steep[60 * size.0 + 60]);
    // Far down the sides it is ground.
    assert!(!steep[60 * size.0 + 5] && !steep[5 * size.0 + 60]);
    let allowed = GroundFilter {
        slope: 0.6,
        ..Default::default()
    };
    let error = attempt(&file, allowed, &plain).err().unwrap();
    assert!(
        error.contains("nothing stands out from the ground"),
        "{error}"
    );
}

/// A building of 50 by 50 m: wider than a window of 18 m on each side, so it is taken for ground, and found with one of 30 m.
#[test]
fn the_window_says_how_wide_what_stands_on_the_ground_can_be() {
    let (_folder, at) = folder();
    let file = at("hall.tif");
    let size = (300, 300);
    // On ground that rises 5 % to the east: a roof on ground near the steepest allowed comes off a little at each step, by
    // less than the slope allows, and its corner would stay.
    test_files::write_heights(&file, size, CORNER, PIXEL, |x, y| {
        let hall = (100..200).contains(&x) && (100..200).contains(&y);
        (0.05 * x as f64 * PIXEL + if hall { 8.0 } else { 0.0 }) as f32
    });
    let plain = ConvertOptions::default();
    let middle = 150 * size.0 + 150;
    let (_one, narrow) = attempt(&file, GroundFilter::default(), &plain).unwrap();
    assert!(!marked(&narrow)[middle]);
    let wide = GroundFilter {
        window: 30.0,
        ..Default::default()
    };
    let (_other, found) = attempt(&file, wide, &plain).unwrap();
    let found = marked(&found);
    let inside = (105..195).flat_map(|y| (105..195).map(move |x| y * size.0 + x));
    assert!(inside.clone().all(|pixel| found[pixel]));
    // The ground around is not.
    assert!(!found[20 * size.0 + 250] && !found[250 * size.0 + 20]);
}

#[test]
fn what_cannot_be_worked_out_is_refused() {
    let (_folder, at) = folder();
    let (file, unplaced, empty, large) = (
        at("site.tif"),
        at("unplaced.tif"),
        at("empty.tif"),
        at("large.tif"),
    );
    write_site(&file, (40, 40), None, |_, _| 0.0);
    test_files::write_numbers(&unplaced, (4, 4), &[1.0_f32; 16]);
    test_files::write_heights(&empty, (10, 10), CORNER, PIXEL, |_, _| f32::NAN);
    test_files::write_empty(&large, (6000, 5000));
    test_files::lie_at(&large, 32631, &[CORNER.0, 1.0, 0.0, CORNER.1, 0.0, -1.0]);
    let plain = ConvertOptions::default();
    let refused = |file: &Path, filter: GroundFilter, options: &ConvertOptions| match attempt(
        file, filter, options,
    ) {
        Ok(_) => panic!("{filter:?} is not refused"),
        Err(error) => error,
    };
    let usual = GroundFilter::default();
    for (filter, problem) in [
        (
            GroundFilter { cell: 0.0, ..usual },
            "size of the cells has to be a number above 0",
        ),
        (
            GroundFilter {
                window: f64::NAN,
                ..usual
            },
            "widest thing on the ground",
        ),
        (
            GroundFilter {
                slope: -0.1,
                ..usual
            },
            "slope of the ground has to be a number above 0",
        ),
        (
            GroundFilter {
                threshold: -1.0,
                ..usual
            },
            "height above the ground",
        ),
        (
            GroundFilter {
                scalar: f64::INFINITY,
                ..usual
            },
            "what the slope of the ground adds",
        ),
        (
            GroundFilter {
                window: 500.0,
                ..usual
            },
            "more than 200 cells",
        ),
        // Larger cells make it fewer, and the level site has nothing on it.
        (
            GroundFilter {
                window: 500.0,
                cell: 3.0,
                ..usual
            },
            "nothing stands out",
        ),
    ] {
        let error = refused(&file, filter, &plain);
        assert!(error.contains(problem), "{error}");
    }
    let elsewhere = ConvertOptions {
        crs: Some(Crs::from_epsg(4326).unwrap()),
        ..Default::default()
    };
    assert!(refused(&file, usual, &elsewhere).contains("on the pixels of the file"));
    let wider = ConvertOptions {
        numbers: Some(Numbers::Int16),
        ..Default::default()
    };
    assert!(refused(&file, usual, &wider).contains("whole number of 8 bits"));
    // The site is level.
    assert!(refused(&file, usual, &plain).contains("nothing stands out from the ground"));
    assert!(refused(&unplaced, usual, &plain).contains("does not say where it lies"));
    assert!(refused(&empty, usual, &plain).contains("no data"));
    let error = refused(&large, usual, &plain);
    assert!(
        error.contains(
            "cells of 1 m (3.28 ft) are too many for a file this large: choose cells of 2 m (6.57 ft) or more"
        ),
        "{error}"
    );
}

/// A yard of 40 by 30 m on pixels of 5 cm, as a drone sees one.
pub mod yard {
    pub const PIXEL: f64 = 0.05;
    pub const SIZE: (usize, usize) = (800, 600);

    /// What is where, for places well inside it.
    pub const RIDGE: (usize, usize) = (240, 200);
    pub const EAVES: (usize, usize) = (150, 200);
    pub const CHIMNEY: (usize, usize) = (290, 160);
    pub const FLAT_ROOF: (usize, usize) = (640, 140);
    pub const RIM: (usize, usize) = (562, 140);
    pub const TREE_AT_WALL: (usize, usize) = (410, 215);
    pub const TREE: (usize, usize) = (200, 460);
    pub const CAR: (usize, usize) = (480, 460);
    pub const PIT: (usize, usize) = (650, 450);

    /// Ground that rises 4 % to the east.
    pub fn ground(x: usize, y: usize) -> f64 {
        let (east, south) = (x as f64 * PIXEL, y as f64 * PIXEL);
        let pit = (east - 32.5).hypot(south - 22.5) < 1.5;
        0.04 * east - if pit { 0.8 } else { 0.0 }
    }

    /// The crown of a tree: leaves at heights that jump about, around a dome.
    fn crown(x: usize, y: usize, middle: (f64, f64), radius: f64, height: f64) -> f64 {
        let away = (x as f64 * PIXEL - middle.0).hypot(y as f64 * PIXEL - middle.1) / radius;
        // The same for the few pixels of a tuft.
        let tuft = ((x / 5) * 7919 + (y / 5) * 104_729) % 101;
        match away < 1.0 {
            true => height * (1.0 - away * away * 0.6) + tuft as f64 / 101.0 - 0.5,
            false => 0.0,
        }
    }

    pub fn standing(x: usize, y: usize) -> f64 {
        let within = |from: (usize, usize), to: (usize, usize)| {
            (from.0..to.0).contains(&x) && (from.1..to.1).contains(&y)
        };
        let mut height: f64 = 0.0;
        // A roof that rises 1 in 2 to a ridge, over walls of 3 m, with a chimney.
        if within((140, 100), (340, 300)) {
            let from_ridge = (x as f64 - 239.5).abs() * PIXEL;
            height = 3.0 + (5.0 - from_ridge) / 2.0;
            if within((283, 153), (297, 167)) {
                height += 1.2;
            }
        }
        // A flat roof with a rim 40 cm high.
        if within((560, 80), (720, 200)) {
            let is_rim = !within((566, 86), (714, 194));
            height = 4.0 + if is_rim { 0.4 } else { 0.0 };
        }
        // A car, with its lower front and back.
        if within((440, 440), (530, 478)) {
            height = if within((465, 444), (505, 474)) {
                1.5
            } else {
                0.9
            };
        }
        height
            .max(crown(x, y, (19.8, 10.5), 3.0, 6.0))
            .max(crown(x, y, (10.0, 23.0), 3.0, 7.0))
    }

    pub fn write(path: &std::path::Path, per_metre: f64) {
        test_files::write_heights(path, SIZE, super::CORNER, PIXEL, |x, y| {
            // A few millimetres of noise, as surfaces from photos have.
            let noise = ((x * 31 + y * 17) % 7) as f64 / 1000.0;
            ((ground(x, y) + standing(x, y) + noise) * per_metre) as f32
        });
    }
}

/// The kind that each pixel of a file of kinds has, 0 where nothing stands.
fn kinds(file: &Path) -> Vec<f64> {
    let kinds = heights(file).into_iter();
    kinds
        .map(|kind| if kind.is_nan() { 0.0 } else { kind })
        .collect()
}

fn write_kinds(file: &Path, result: &Path) {
    let raster = &Raster::open(file).unwrap();
    let task = Task::Standing {
        band: 1,
        filter: GroundFilter::default(),
    };
    let named = [Named { name: "it", raster }];
    let options = ConvertOptions::default();
    compute(&task, &named, result, &options, &mut go_on).unwrap();
}

#[test]
fn roofs_are_told_from_trees_and_cars_whatever_the_unit_of_the_heights() {
    let (_folder, at) = folder();
    for (name, per_metre) in [("metres", 1.0), ("feet", 1.0 / 0.3048)] {
        let (file, result) = (at(&format!("{name}.tif")), at(&format!("{name}-kinds.tif")));
        yard::write(&file, per_metre);
        if per_metre != 1.0 {
            test_files::measure_in_feet(&file);
        }
        write_kinds(&file, &result);
        let kinds = kinds(&result);
        let kind = |(x, y): (usize, usize)| kinds[y * yard::SIZE.0 + x];
        let places = [
            ("the ridge", yard::RIDGE, BUILDING_MARK),
            ("the eaves", yard::EAVES, BUILDING_MARK),
            ("the chimney", yard::CHIMNEY, BUILDING_MARK),
            ("the flat roof", yard::FLAT_ROOF, BUILDING_MARK),
            ("its rim", yard::RIM, BUILDING_MARK),
            ("the tree at the wall", yard::TREE_AT_WALL, TREE_MARK),
            ("the tree", yard::TREE, TREE_MARK),
            ("the car", yard::CAR, TREE_MARK),
            ("the pit", yard::PIT, 0.0),
            ("the lawn", (60, 60), 0.0),
        ];
        for (what, place, wanted) in places {
            assert_eq!(kind(place), wanted, "{what} in {name}");
        }
        // Two roofs of 10 by 10 m and 8 by 6 m, to a cell at each edge, and what grows into the tree beside the first.
        let area = kinds.iter().filter(|kind| **kind == BUILDING_MARK).count() as f64
            * yard::PIXEL.powi(2);
        assert!((143.0..153.0).contains(&area), "{area} m2 in {name}");
    }
}

#[test]
fn buildings_stay_as_they_were_and_the_ground_beside_them_does_not_rise_to_their_roofs() {
    let (_folder, at) = folder();
    let (file, marks) = (at("yard.tif"), at("kinds.tif"));
    yard::write(&file, 1.0);
    write_kinds(&file, &marks);
    let kinds = kinds(&marks);
    let (surface, marked) = (Raster::open(&file).unwrap(), Raster::open(&marks).unwrap());
    let how = BareGround {
        keeps_buildings: true,
        ..FILLED
    };
    let write = |standing, how: &BareGround, name: &str| {
        let taken_off = write_bare_ground(&surface, standing, how, &at(name), &mut go_on);
        (taken_off.unwrap(), heights(&at(name)))
    };
    let (taken_off, after) = write(Standing::Marked(&marked), &how, "marked.tif");
    let count = |wanted: f64| kinds.iter().filter(|kind| **kind == wanted).count() as u64;
    let expected = TakenOff {
        pixels: count(TREE_MARK),
        kept: count(BUILDING_MARK),
        empty: 0,
    };
    assert_eq!(taken_off, expected);
    let before = heights(&file);
    for (index, &kind) in kinds.iter().enumerate() {
        let (x, y) = (index % yard::SIZE.0, index / yard::SIZE.0);
        if kind == TREE_MARK {
            let ground = 0.04 * x as f64 * yard::PIXEL;
            assert!(
                (after[index] - ground).abs() < 0.3,
                "{x}, {y}: {}",
                after[index]
            );
        } else {
            assert_eq!(before[index], after[index], "{x}, {y}");
        }
    }
    let found = write(Standing::Found(GroundFilter::default()), &how, "found.tif");
    assert!(found == (taken_off, after));

    // Without the ground beneath the trees.
    let under = Under::NoData;
    let how = BareGround { under, ..how };
    let (left, heights) = write(Standing::Marked(&marked), &how, "empty.tif");
    assert_eq!(
        (left.pixels, left.empty),
        (expected.pixels, expected.pixels)
    );
    let empty = heights.iter().filter(|height| height.is_nan()).count() as u64;
    assert_eq!(empty, expected.pixels);
}

/// A yard without trees, and one without buildings.
#[test]
fn buildings_can_be_kept_where_there_is_nothing_else_or_none_of_them() {
    let (_folder, at) = folder();
    let size = (60, 40);
    let file = at("site.tif");
    test_files::write_heights(&file, size, CORNER, PIXEL, |x, _| {
        if (20..30).contains(&x) { 9.0 } else { 1.0 }
    });
    let surface = Raster::open(&file).unwrap();
    for (kind, pixels, kept) in [(TREE_MARK, 400, 0), (BUILDING_MARK, 0, 400)] {
        let (marks, result) = (
            at(&format!("{kind}.tif")),
            at(&format!("{kind}-result.tif")),
        );
        test_files::write_heights(&marks, size, CORNER, PIXEL, |x, _| {
            if (20..30).contains(&x) {
                kind as f32
            } else {
                0.0
            }
        });
        let how = BareGround {
            keeps_buildings: true,
            ..FILLED
        };
        let marks = Raster::open(&marks).unwrap();
        let taken_off = write_bare_ground(
            &surface,
            Standing::Marked(&marks),
            &how,
            &result,
            &mut go_on,
        );
        let expected = TakenOff {
            pixels,
            kept,
            empty: 0,
        };
        assert_eq!(taken_off.unwrap(), expected);
        let highest = heights(&result).into_iter().fold(0.0, f64::max);
        assert_eq!(highest, if kept > 0 { 9.0 } else { 1.0 });
    }
}
