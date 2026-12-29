//! Lining up a surface with another of the same ground.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    ConvertOptions, Crs, LineUp, LinedUp, Outlines, Raster, Shift, Window, line_up,
};
use tempfile::TempDir;
use test_files::{GROUND_CORNER, write_ground};

const SIDE: usize = 240;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

/// The ground from 30 to 270 metres east and north of its corner, with pixels of a metre.
fn before(folder: &TempDir) -> PathBuf {
    let path = folder.path().join("before.tif");
    let corner = (GROUND_CORNER.0 + 30.0, GROUND_CORNER.1 + 270.0);
    write_ground(&path, corner, 1.0, (SIDE, SIDE), (0.0, 0.0), |_, _| 0.0);
    path
}

/// A later survey from 20 to 250 metres, placed `wrong` away from where it was taken, with ground that changed.
fn after(
    folder: &TempDir,
    pixel: f64,
    wrong: (f64, f64),
    change: impl Fn(f64, f64) -> f64,
) -> PathBuf {
    let path = folder.path().join("after.tif");
    let side = (230.0 / pixel) as usize;
    let corner = (GROUND_CORNER.0 + 20.0, GROUND_CORNER.1 + 250.0);
    write_ground(&path, corner, pixel, (side, side), wrong, change);
    path
}

fn find(after: &Path, before: &Path, farthest: Option<f64>) -> geotiffy_core::Result<Shift> {
    let (after, before) = (Raster::open(after)?, Raster::open(before)?);
    after.find_shift(1, &before, 1, farthest, &mut go_on)
}

/// What the file lies on, and its values.
fn read(path: &Path) -> ((f64, f64), Vec<f64>) {
    let raster = Raster::open(path).unwrap();
    let info = raster.info();
    let window = Window {
        x: 0,
        y: 0,
        width: info.width,
        height: info.height,
    };
    let placement = info.placement.as_ref().unwrap();
    let values = raster.read(1, window, info.width, info.height).unwrap();
    ((placement.west, placement.north), values)
}

/// A pile on ground that is otherwise as it was.
fn pile(x: f64, y: f64) -> f64 {
    let distance = ((x - 170.0).powi(2) + (y - 160.0).powi(2)) / (25.0 * 25.0);
    6.0 * (-distance).exp()
}

#[test]
fn a_survey_placed_wrongly_is_found_to_a_tenth_of_a_pixel() {
    let folder = TempDir::new().unwrap();
    let before = before(&folder);
    for (pixel, wrong) in [
        (1.0, (0.37, -1.62)),
        (1.0, (-3.0, 2.0)),
        (1.0, (0.0, 0.0)),
        (0.8, (1.3, 0.45)),
    ] {
        let after = after(&folder, pixel, wrong, pile);
        let shift = find(&after, &before, None).unwrap();
        // It is moved back by what it is off, and a row down is south.
        let (east, north) = shift.distance;
        let near = |found: f64, wanted: f64| (found - wanted).abs() < 0.1 * pixel;
        assert!(
            near(east, -wrong.0) && near(north, -wrong.1),
            "{shift:?} for {wrong:?} at {pixel}"
        );
        assert!(near(shift.pixels.0 * pixel, east) && near(-shift.pixels.1 * pixel, north));
        assert!(
            shift.agreeing >= 3 && shift.agreeing <= shift.samples,
            "{shift:?}"
        );
        assert!(shift.spread < 0.1, "{shift:?}");
        assert_eq!(shift.unit.as_deref(), Some("metre"));
    }
}

#[test]
fn a_lined_up_copy_lies_on_the_other_survey_and_keeps_its_pixels() {
    let folder = TempDir::new().unwrap();
    let (before, after) = (
        before(&folder),
        after(&folder, 1.0, (0.37, -1.62), |_, _| 0.0),
    );
    let result = folder.path().join("lined up.tif");
    let lined_up = line_up(
        &Raster::open(&after).unwrap(),
        1,
        &Raster::open(&before).unwrap(),
        1,
        &LineUp::default(),
        &result,
        &ConvertOptions::default(),
        &mut go_on,
    )
    .unwrap();
    assert_eq!(lined_up.height, None);
    let (corner, values) = read(&result);
    let (old_corner, old_values) = read(&after);
    assert_eq!(values, old_values);
    let (east, north) = lined_up.shift.distance;
    assert!((corner.0 - old_corner.0 - east).abs() < 1e-6);
    assert!((corner.1 - old_corner.1 - north).abs() < 1e-6);
    // Where the pixels were taken.
    assert!((corner.0 - (old_corner.0 - 0.37)).abs() < 0.1, "{corner:?}");
    assert!((corner.1 - (old_corner.1 + 1.62)).abs() < 0.1, "{corner:?}");
    assert_eq!(
        Raster::open(&result).unwrap().info().bands[0].data_type,
        "Float32"
    );

    let grid = folder.path().join("lined up.asc");
    line_up(
        &Raster::open(&after).unwrap(),
        1,
        &Raster::open(&before).unwrap(),
        1,
        &LineUp::default(),
        &grid,
        &ConvertOptions::default(),
        &mut go_on,
    )
    .unwrap();
    assert!(std::fs::read_to_string(&grid).unwrap().starts_with("ncols"));
    assert_eq!(read(&grid).1, values);
}

#[test]
fn heights_are_brought_onto_the_others_on_unchanged_ground_only() {
    let folder = TempDir::new().unwrap();
    let before = before(&folder);
    // Whole pixels, so that the copy lies on the pixels of the other, and the heights compare without resampling.
    let after = after(&folder, 1.0, (2.0, -3.0), |x, y| 0.8 + pile(x, y));
    test_files::measure_in(&after, "metre");
    let raster = Raster::open(&after).unwrap();
    let other = Raster::open(&before).unwrap();
    let road = vec![
        (GROUND_CORNER.0 + 50.0, GROUND_CORNER.1 + 60.0),
        (GROUND_CORNER.0 + 110.0, GROUND_CORNER.1 + 60.0),
        (GROUND_CORNER.0 + 110.0, GROUND_CORNER.1 + 80.0),
        (GROUND_CORNER.0 + 50.0, GROUND_CORNER.1 + 80.0),
    ];
    let attempt = |unchanged: Outlines, result: &Path| {
        let how = LineUp {
            farthest: Some(6.0),
            unchanged: Some(unchanged),
        };
        let options = ConvertOptions::default();
        line_up(&raster, 1, &other, 1, &how, result, &options, &mut go_on)
    };
    let result = folder.path().join("lined up.tif");
    let LinedUp {
        shift,
        height,
        unchanged_pixels,
    } = attempt(Outlines::one(vec![road.clone()], None), &result).unwrap();
    assert!((shift.distance.0 + 2.0).abs() < 0.1 && (shift.distance.1 - 3.0).abs() < 0.1);
    let height = height.unwrap();
    assert!((height - 0.8).abs() < 0.01, "{height}");
    assert!(
        (1150..=1250).contains(&unchanged_pixels),
        "{unchanged_pixels}"
    );
    let ((_, values), (_, old)) = (read(&result), read(&after));
    for (new, old) in values.iter().zip(&old) {
        assert!((new - (old - height)).abs() < 1e-4, "{new} from {old}");
    }
    let made = Raster::open(&result).unwrap();
    assert_eq!(made.info().bands[0].unit.as_deref(), Some("metre"));

    // In degrees, around the pile: the pile lies higher.
    let degrees = Crs::from_epsg(4326).unwrap();
    let around: Vec<(f64, f64)> = [
        (150.0, 140.0),
        (190.0, 140.0),
        (190.0, 180.0),
        (150.0, 180.0),
    ]
    .iter()
    .map(|&(x, y)| {
        geotiffy_core::transform_point(32631, 4326, GROUND_CORNER.0 + x, GROUND_CORNER.1 + y)
            .unwrap()
    })
    .collect();
    let piled = folder.path().join("piled.tif");
    let found = attempt(Outlines::one(vec![around], Some(degrees)), &piled).unwrap();
    assert!(found.height.unwrap() > 3.0, "{found:?}");
}

#[test]
fn what_cannot_be_lined_up_is_refused_and_leaves_nothing() {
    let folder = TempDir::new().unwrap();
    let before = before(&folder);
    let after = after(&folder, 1.0, (0.5, 0.5), |_, _| 0.0);
    let refused = |result: geotiffy_core::Result<Shift>, why: &str| {
        let error = result.unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
    };
    refused(
        find(&after, &before, Some(1000.0)),
        "at most 256 pixels far",
    );
    refused(find(&after, &before, Some(200.0)), "or look less far");
    refused(find(&after, &before, Some(0.0)), "more than nothing");

    let flat = folder.path().join("flat.tif");
    let corner = (GROUND_CORNER.0 + 30.0, GROUND_CORNER.1 + 270.0);
    write_ground(&flat, corner, 1.0, (SIDE, SIDE), (0.0, 0.0), |x, y| {
        x * 0.02 - test_files::ground(x, y)
    });
    refused(find(&flat, &before, None), "too little relief");
    let away = folder.path().join("away.tif");
    write_ground(
        &away,
        (GROUND_CORNER.0 + 9000.0, GROUND_CORNER.1),
        1.0,
        (SIDE, SIDE),
        (0.0, 0.0),
        |_, _| 0.0,
    );
    refused(find(&away, &before, None), "do not overlap");

    let result = folder.path().join("lined up.tif");
    let raster = Raster::open(&after).unwrap();
    let other = Raster::open(&before).unwrap();
    let attempt = |how: &LineUp, options: &ConvertOptions, stop: f64| {
        let mut stopping = |done: f64| match done >= stop {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        };
        let error = line_up(&raster, 1, &other, 1, how, &result, options, &mut stopping);
        let entries: Vec<_> = std::fs::read_dir(folder.path()).unwrap().collect();
        assert!(!result.exists() && entries.len() == 4, "{entries:?}");
        error.unwrap_err().to_string()
    };
    let in_degrees = ConvertOptions {
        crs: Some(Crs::from_epsg(4326).unwrap()),
        ..Default::default()
    };
    let error = attempt(&LineUp::default(), &in_degrees, 2.0);
    assert!(
        error.starts_with("cannot write a lined up copy to")
            && error.contains("no area, coordinate system"),
        "{error}"
    );
    let elsewhere = Outlines::one(vec![vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]], None);
    let how = LineUp {
        unchanged: Some(elsewhere),
        ..Default::default()
    };
    assert!(attempt(&how, &ConvertOptions::default(), 2.0).contains("outside the file"));
    let road = vec![
        (GROUND_CORNER.0 + 50.0, GROUND_CORNER.1 + 60.0),
        (GROUND_CORNER.0 + 110.0, GROUND_CORNER.1 + 60.0),
        (GROUND_CORNER.0 + 110.0, GROUND_CORNER.1 + 80.0),
    ];
    let how = LineUp {
        unchanged: Some(Outlines::one(vec![road], None)),
        ..Default::default()
    };
    for stop in [0.1, 0.4, 0.55, 0.9] {
        assert_eq!(attempt(&how, &ConvertOptions::default(), stop), "cancelled");
    }
}
