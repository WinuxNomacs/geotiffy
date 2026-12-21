//! What changed between two surveys: cut, fill, and the areas of each.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{Base, Changing, CutAndFill, Raster, Window, write_change_areas};
use tempfile::TempDir;
use test_files::{NODATA, write_heights};

const CORNER: (f64, f64) = (500_000.0, 4_000_000.0);
/// So that a pixel covers 4 square metres.
const PIXEL: f64 = 2.0;
const SIZE: (usize, usize) = (40, 30);

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

/// Sloping ground, without data in its first pixel.
fn ground(x: usize, y: usize) -> f32 {
    match (x, y) {
        (0, 0) => f32::NAN,
        _ => 100.0 + 0.1 * x as f32 - 0.05 * y as f32,
    }
}

/// A heap of 2 metres with a hole dug 1 metre deep in it, a pit of 1 metre that is 1.5 deep in one place, a speck raised by half a
/// metre and a change of 4 millimetres. Without data in the last pixel.
fn changed(x: usize, y: usize) -> f32 {
    let change = match (x, y) {
        (9..11, 7) => -1.0,
        (5..15, 5..10) => 2.0,
        (27, 22) => -1.5,
        (25..30, 20..24) => -1.0,
        (35, 2) => 0.5,
        (20, 15) => 0.004,
        (39, 29) => f32::NAN,
        _ => 0.0,
    };
    ground(x, y) + change
}

fn surveys() -> (TempDir, PathBuf, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let (before, after) = (
        folder.path().join("before.tif"),
        folder.path().join("after.tif"),
    );
    write_heights(&before, SIZE, CORNER, PIXEL, ground);
    write_heights(&after, SIZE, CORNER, PIXEL, changed);
    (folder, before, after)
}

fn all(path: &Path) -> Vec<f64> {
    let raster = Raster::open(path).unwrap();
    let window = Window {
        x: 0,
        y: 0,
        width: SIZE.0,
        height: SIZE.1,
    };
    let values = raster.read(1, window, SIZE.0, SIZE.1).unwrap();
    let real = |value: f64| match value == NODATA {
        true => f64::NAN,
        false => value,
    };
    values.into_iter().map(real).collect()
}

/// The ground that a pixel covers, in square metres: a map in UTM stretches it a little, here by 0.08 %.
fn ground_of_pixel(found: &CutAndFill) -> f64 {
    let area = found.area_without_data / 2.0;
    assert!(near(area, PIXEL * PIXEL, 0.01), "{found:?}");
    area
}

/// Cut, fill, what is ignored, and the area without data, from the values as they are stored.
fn summed(before: &Path, after: &Path, ignore_below: f64, area: f64) -> [f64; 4] {
    let mut sums = [0.0; 4];
    for (after, before) in all(after).into_iter().zip(all(before)) {
        let change = after - before;
        match change {
            _ if change.is_nan() => sums[3] += area,
            _ if change.abs() < ignore_below => sums[2] += change.abs() * area,
            _ if change < 0.0 => sums[0] -= change * area,
            _ => sums[1] += change * area,
        }
    }
    sums
}

fn near(found: f64, wanted: f64, within: f64) -> bool {
    (found - wanted).abs() <= within
}

#[test]
fn cut_and_fill_are_summed_as_the_pixels_say_and_small_changes_are_ignored() {
    let (_folder, before_file, after_file) = surveys();
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    for ignore_below in [0.0, 0.01] {
        let found = after
            .cut_and_fill(1, &before, 1, ignore_below, &mut go_on)
            .unwrap();
        let pixel = ground_of_pixel(&found);
        let [cut, fill, ignored, without] = summed(&before_file, &after_file, ignore_below, pixel);
        assert!(found.in_metres);
        // Pixels in other rows cover a little more or less ground.
        assert!(
            near(found.cut, cut, 1e-4) && near(found.fill, fill, 1e-4),
            "{found:?} {cut} {fill}"
        );
        assert!(
            near(found.ignored_cut + found.ignored_fill, ignored, 1e-4),
            "{found:?}"
        );
        assert!(near(found.area_without_data, without, 1e-4));
        let area = found.cut_area + found.fill_area + found.ignored_area + found.area_without_data;
        assert!(near(area, (SIZE.0 * SIZE.1) as f64 * pixel, 0.01), "{area}");
        // What the heights were made with, but for the rounding of the file.
        let fill = 48.0 * 2.0 + 0.5 + if ignore_below > 0.0 { 0.0 } else { 0.004 };
        assert!(near(found.fill, fill * pixel, 0.01), "{found:?}");
        assert!(
            near(found.cut, (2.0 + 19.0 + 1.5) * pixel, 0.01),
            "{found:?}"
        );
        assert!(near(found.net(), found.fill - found.cut, 0.0));
        assert!(near(found.largest_cut.unwrap(), 1.5, 1e-4));
        assert!(near(found.largest_fill.unwrap(), 2.0, 1e-4));
    }
    let ignoring = after.cut_and_fill(1, &before, 1, 0.01, &mut go_on).unwrap();
    let pixel = ground_of_pixel(&ignoring);
    assert!(
        near(ignoring.ignored_fill, 0.004 * pixel, 1e-4),
        "{ignoring:?}"
    );
    assert!(near(ignoring.fill_area, 49.0 * pixel, 1e-6));
    // As the volume between them.
    let base = Base::Raster {
        raster: &before,
        band: 1,
    };
    let volume = &after.volumes(1, None, &base, &mut go_on).unwrap().volumes[0];
    let all = after.cut_and_fill(1, &before, 1, 0.0, &mut go_on).unwrap();
    assert!(near(volume.above, all.fill, 1e-9) && near(volume.below, all.cut, 1e-9));
}

#[test]
fn heights_in_another_unit_are_compared_in_that_of_the_later_survey() {
    let (folder, _, after_file) = surveys();
    let before_file = folder.path().join("feet.tif");
    write_heights(&before_file, SIZE, CORNER, PIXEL, |x, y| {
        ground(x, y) / 0.3048
    });
    test_files::measure_in(&before_file, "ft");
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    let found = after.cut_and_fill(1, &before, 1, 0.01, &mut go_on).unwrap();
    let pixel = ground_of_pixel(&found);
    assert!(
        near(found.fill, (48.0 * 2.0 + 0.5) * pixel, 0.01),
        "{found:?}"
    );
    assert!(near(found.cut, 22.5 * pixel, 0.01), "{found:?}");
}

#[test]
fn each_patch_of_cut_and_fill_is_an_area_numbered_by_its_volume() {
    let (folder, before_file, after_file) = surveys();
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    let result = folder.path().join("areas.gpkg");
    let how = Changing {
        ignore_below: 0.01,
        smallest: 2,
        ..Changing::default()
    };
    let made = write_change_areas(&after, 1, &before, 1, &how, &result, false, &mut go_on).unwrap();
    assert_eq!(
        made.totals,
        after.cut_and_fill(1, &before, 1, 0.01, &mut go_on).unwrap()
    );
    let pixel = ground_of_pixel(&made.totals);
    // The speck is too small to number.
    assert_eq!(made.left_out, 1);
    assert!(near(made.left_out_fill, 0.5 * pixel, 1e-4) && made.left_out_cut == 0.0);
    let found: Vec<_> = (made.areas.iter())
        .map(|area| (area.number, area.is_cut, area.pixels))
        .collect();
    // The heap, with a hole where the pit within it lies, the pit, and the hole.
    assert_eq!(found, [(1, false, 48), (2, true, 20), (3, true, 2)]);
    for area in &made.areas {
        assert!(
            near(area.area, area.pixels as f64 * pixel, 1e-6),
            "{area:?}"
        );
    }
    let volumes = made.areas.iter().map(|area| area.volume);
    for (volume, wanted) in volumes.zip([48.0 * 2.0, 22.5 - 2.0, 2.0]) {
        assert!(near(volume, wanted * pixel, 0.01), "{volume} {wanted}");
    }
    assert!(near(made.areas[1].largest, 1.5, 1e-4));
    let heap = made.areas[0].bounds;
    assert_eq!(
        (heap.west, heap.east, heap.north, heap.south),
        (
            CORNER.0 + 10.0,
            CORNER.0 + 30.0,
            CORNER.1 - 10.0,
            CORNER.1 - 20.0
        )
    );

    let written = test_files::read_changed_areas(&result);
    assert_eq!(written.len(), 3);
    for (area, found) in written.iter().zip(&made.areas) {
        assert_eq!(area.number as usize, found.number);
        assert_eq!(area.change, if found.is_cut { "cut" } else { "fill" });
        // Each polygon is the patch whose numbers it carries, and its area is that on the map.
        assert!(
            near(area.drawn_area, found.pixels as f64 * PIXEL * PIXEL, 1e-6),
            "{area:?}"
        );
        assert!(near(area.area, found.area, 1e-9));
        assert!(near(area.volume, found.volume, 1e-9) && near(area.largest, found.largest, 1e-9));
        let bounds = found.bounds;
        assert_eq!(
            area.bounds,
            (bounds.west, bounds.south, bounds.east, bounds.north)
        );
    }

    // Every patch, as a GeoJSON file.
    let every = folder.path().join("every.geojson");
    let how = Changing { smallest: 1, ..how };
    let made = write_change_areas(&after, 1, &before, 1, &how, &every, false, &mut go_on).unwrap();
    assert_eq!((made.areas.len(), made.left_out), (4, 0));
    assert_eq!(test_files::read_changed_areas(&every).len(), 4);
}

#[test]
fn what_cannot_be_numbered_is_refused_and_leaves_nothing() {
    let (_folder, before_file, after_file) = surveys();
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    let refused = |how: Changing, name: &str| {
        let folder = tempfile::tempdir().unwrap();
        let result = folder.path().join(name);
        let made = write_change_areas(&after, 1, &before, 1, &how, &result, false, &mut go_on);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
        made.unwrap_err().to_string()
    };
    let usual = Changing {
        ignore_below: 0.01,
        ..Changing::default()
    };
    let cases = [
        (usual, "areas.dxf", "GeoJSON, a Shapefile or a GeoPackage"),
        (
            Changing {
                ignore_below: -1.0,
                ..usual
            },
            "areas.gpkg",
            "0 or more",
        ),
        (
            Changing {
                ignore_below: f64::NAN,
                ..usual
            },
            "areas.gpkg",
            "0 or more",
        ),
        (
            Changing {
                ignore_below: 10.0,
                ..usual
            },
            "areas.gpkg",
            "nothing changed by as much",
        ),
        (
            Changing {
                smallest: 1000,
                ..usual
            },
            "areas.gpkg",
            "smaller than 1000 pixels",
        ),
        (
            Changing { most: 2, ..usual },
            "areas.gpkg",
            "it would make 4 areas, and at most 2",
        ),
        (
            Changing {
                smallest: 0,
                ..usual
            },
            "areas.gpkg",
            "1 pixel or more",
        ),
    ];
    for (how, name, wanted) in cases {
        let message = refused(how, name);
        assert!(message.contains(wanted), "{message}");
    }
    let stopped = |done: f64| match done > 0.5 {
        true => ControlFlow::Break(()),
        false => ControlFlow::Continue(()),
    };
    let folder = tempfile::tempdir().unwrap();
    let result = folder.path().join("areas.gpkg");
    let made = write_change_areas(&after, 1, &before, 1, &usual, &result, false, &mut {
        stopped
    });
    assert!(made.unwrap_err().is_cancelled());
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}
