//! What stands above the ground.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    ConvertOptions, Crs, GroundFilter, Named, Numbers, Raster, Task, Window, compute,
    preview_computed,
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
            "cells have to be a number of metres above 0",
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
            "cells of 1 m are too many for a file this large: choose cells of 2 m or more"
        ),
        "{error}"
    );
}
