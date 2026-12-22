//! What can be seen from an eye, against GDAL's viewshed run on the file itself, and against the geometry of a wall; and the line of sight along a profile.

use std::ops::ControlFlow;
use std::path::Path;

use gdal::Dataset;
use geotiffy_core::{
    Crs, LineOfSight, PlacedRaster, Profile, Raster, Ruler, Seeing, Sighting, Viewshed,
    transform_point,
};
use test_files::GROUND_CORNER;

const SIZE: (usize, usize) = (120, 80);
/// Where the eye is, a column and a row.
const EYE: (usize, usize) = (20, 40);
/// A wall 10 m high on flat ground at 100 m, across the whole layer, 30 m east of the eye.
const WALL: usize = 50;

fn wall(x: usize, _: usize) -> f32 {
    if x == WALL { 110.0 } else { 100.0 }
}

/// Hills and hollows of a few metres.
fn hills(x: usize, y: usize) -> f32 {
    let (x, y) = (x as f64, y as f64);
    (100.0 + 6.0 * (x / 9.0).sin() * (y / 7.0).cos() + 0.05 * x) as f32
}

/// The middle of a pixel, in the coordinates of the file.
fn place((x, y): (usize, usize)) -> (f64, f64) {
    (
        GROUND_CORNER.0 + x as f64 + 0.5,
        GROUND_CORNER.1 - y as f64 - 0.5,
    )
}

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn look(file: &Path, at: (usize, usize), seeing: &Seeing) -> geotiffy_core::Result<Viewshed> {
    let raster = Raster::open(file).unwrap();
    let at = (at.0 as f64 + 0.5, at.1 as f64 + 0.5);
    raster.viewshed(1, at, seeing, &mut go_on)
}

/// How high a thing must be at each pixel of the file, with the column and row of the first: as many as the cells, at full
/// detail.
fn needed(viewshed: &Viewshed) -> ((usize, usize), (usize, usize), Vec<f32>) {
    let grid = viewshed.grid(usize::MAX);
    let corner = (
        (grid.transform[0] - GROUND_CORNER.0).round() as usize,
        (GROUND_CORNER.1 - grid.transform[3]).round() as usize,
    );
    (corner, (grid.width, grid.height), grid.needed)
}

#[test]
fn what_is_seen_is_what_gdal_sees_from_the_same_eye_over_the_whole_layer_and_within_a_distance() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_surface(&file, SIZE, 1.0, hills);
    // Cells exactly as far as the limit would lie on either side of it, as GDAL measures on the map and this on the ground.
    // Within the distance, from an eye far from the edges: GDAL then looks over fewer cells than it is given.
    for (eye, as_far_as) in [(EYE, None), ((60, 40), Some(30.5))] {
        let seeing = Seeing {
            as_far_as,
            ..Seeing::default()
        };
        let viewshed = look(&file, eye, &seeing).unwrap();
        let (corner, size, ours) = needed(&viewshed);
        let (their_corner, their_size, theirs) =
            test_files::gdal_viewshed(&file, place(eye), 1.6, as_far_as.unwrap_or(0.0));
        let mut compared = 0;
        for (index, &ours) in ours.iter().enumerate() {
            let (x, y) = (corner.0 + index % size.0, corner.1 + index / size.0);
            let within = x >= their_corner.0
                && y >= their_corner.1
                && x < their_corner.0 + their_size.0
                && y < their_corner.1 + their_size.1;
            let theirs = match within {
                true => theirs[(y - their_corner.1) * their_size.0 + x - their_corner.0],
                false => f64::NAN,
            };
            assert_eq!(ours.is_nan(), theirs.is_nan(), "{x}, {y}: {ours} {theirs}");
            if !theirs.is_nan() {
                // GDAL measures distances on the map, this on the ground, which is longer by 1 part in 2500 here: only the
                // curvature of the earth changes with it, by much less than a millimetre.
                assert!(
                    (f64::from(ours) - theirs).abs() < 1e-3,
                    "{x}, {y}: {ours} {theirs}"
                );
                compared += 1;
            }
        }
        let some_hidden = ours.iter().filter(|&&needed| needed > 0.5).count();
        assert!(some_hidden > 100, "{some_hidden}");
        // The pixels of the layer within the distance of the eye.
        let within = |(x, y): (usize, usize)| {
            let distance = (x as f64 - eye.0 as f64).hypot(y as f64 - eye.1 as f64);
            as_far_as.is_none_or(|most| distance <= most)
        };
        let pixels = (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y)));
        assert_eq!(compared, pixels.filter(|&pixel| within(pixel)).count());
        assert!(viewshed.seen_area > 0.0 && viewshed.unseen_area > 0.0);
        let looked_over = viewshed.seen_area + viewshed.unseen_area;
        assert!(
            (looked_over / compared as f64 - 1.0).abs() < 0.002,
            "{looked_over}"
        );
    }
}

#[test]
fn a_wall_hides_the_ground_behind_it_up_to_the_line_from_the_eye_over_its_top() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("wall.tif");
    test_files::write_surface(&file, SIZE, 1.0, wall);
    let viewshed = look(&file, EYE, &Seeing::default()).unwrap();
    assert_eq!(viewshed.ground, 100.0);
    assert_eq!(viewshed.eye, place(EYE));
    let (_, (width, _), needed) = needed(&viewshed);
    let at = |x: usize| f64::from(needed[EYE.1 * width + x]);
    // The ground before the wall and the wall itself are seen.
    for x in [0, 10, 21, 49, WALL] {
        assert_eq!(at(x), 0.0, "{x}");
    }
    // From the eye at 101.6 m over the top of the wall 30 m away at 110 m, the line rises 0.28 m for each metre: 60 m from
    // the eye it is 1.6 + 16.8 m above the ground. The earth curves it less than a millimetre away.
    for (x, expected) in [(WALL + 1, 10.28), (80, 18.4), (110, 26.8)] {
        assert!((at(x) - expected).abs() < 0.01, "{x}: {}", at(x));
    }
    // Something as high as that is seen.
    let tall = look(
        &file,
        EYE,
        &Seeing {
            target_height: 30.0,
            ..Seeing::default()
        },
    )
    .unwrap();
    assert_eq!(tall.unseen_area, 0.0);
    assert!(viewshed.unseen_area > 1000.0);
    // An eye higher than the wall by far sees nearly all the ground behind it.
    let high = look(
        &file,
        EYE,
        &Seeing {
            eye_height: 1000.0,
            ..Seeing::default()
        },
    )
    .unwrap();
    assert!(high.unseen_area < viewshed.unseen_area / 10.0);
}

#[test]
fn the_curve_of_the_earth_hides_flat_ground_beyond_the_horizon() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("plain.tif");
    // 12 km of flat ground in pixels of 100 m.
    test_files::write_surface(&file, (121, 3), 100.0, |_, _| 50.0);
    let viewshed = look(&file, (0, 1), &Seeing::default()).unwrap();
    let (_, (width, _), needed) = needed(&viewshed);
    // The ground drops by 0.85714 times the square of the distance over the diameter of the earth, as light bends with
    // the air. The horizon of an eye 1.6 m up lies where that drop is 1.6 m; beyond it, a thing must reach the line from
    // the eye that touches the ground there.
    let drop = |distance: f64| 0.85714 * distance * distance / (2.0 * 6_378_137.0);
    let horizon = (1.6 / drop(1.0)).sqrt();
    assert!((4800.0..4950.0).contains(&horizon), "{horizon}");
    for x in [10, 40, 80, 120] {
        // On the ground, a little further than on the map.
        let distance = x as f64 * 100.0 * 1.0004;
        let expected = match distance > horizon {
            true => drop(distance - horizon),
            false => 0.0,
        };
        let found = f64::from(needed[width + x]);
        assert!((found - expected).abs() < 0.15, "{x}: {found} {expected}");
    }
    assert!(f64::from(needed[width + 120]) > 3.0);
}

#[test]
fn heights_in_feet_see_as_far_as_the_same_heights_in_metres() {
    let folder = tempfile::tempdir().unwrap();
    let (metres, feet) = (folder.path().join("m.tif"), folder.path().join("ft.tif"));
    test_files::write_surface(&metres, SIZE, 1.0, hills);
    test_files::write_surface(&feet, SIZE, 1.0, |x, y| {
        (f64::from(hills(x, y)) / 0.3048) as f32
    });
    test_files::measure_in(&metres, "m");
    test_files::measure_in_feet(&feet);
    let in_metres = look(&metres, EYE, &Seeing::default()).unwrap();
    let in_feet = look(
        &feet,
        EYE,
        &Seeing {
            eye_height: 1.6 / 0.3048,
            ..Seeing::default()
        },
    )
    .unwrap();
    assert_eq!(in_feet.unit.as_deref(), Some("ft"));
    assert!((in_feet.ground * 0.3048 - in_metres.ground).abs() < 1e-4);
    let (_, _, metres_needed) = needed(&in_metres);
    let (_, _, feet_needed) = needed(&in_feet);
    for (in_metres, in_feet) in metres_needed.iter().zip(&feet_needed) {
        assert!((f64::from(*in_feet) * 0.3048 - f64::from(*in_metres)).abs() < 1e-3);
    }
    assert!((in_feet.seen_area / in_metres.seen_area - 1.0).abs() < 1e-3);
    // Over a plain, where the curve of the earth hides 3 m, and would hide 3 ft if feet were taken for metres.
    let (plain, plain_feet) = (folder.path().join("p.tif"), folder.path().join("pf.tif"));
    test_files::write_surface(&plain, (121, 3), 100.0, |_, _| 50.0);
    test_files::write_surface(&plain_feet, (121, 3), 100.0, |_, _| (50.0 / 0.3048) as f32);
    test_files::measure_in_feet(&plain_feet);
    let far = |file: &Path, eye_height: f64| {
        let seeing = Seeing {
            eye_height,
            ..Seeing::default()
        };
        let (_, (width, _), needed) = needed(&look(file, (0, 1), &seeing).unwrap());
        f64::from(needed[width + 120])
    };
    let (in_metres, in_feet) = (far(&plain, 1.6), far(&plain_feet, 1.6 / 0.3048));
    assert!(in_metres > 3.0, "{in_metres}");
    assert!(
        (in_feet * 0.3048 / in_metres - 1.0).abs() < 1e-3,
        "{in_feet} {in_metres}"
    );
    // Heights in a unit that is no length are refused, rather than taken for metres.
    test_files::measure_in(&metres, "dB");
    let error = look(&metres, EYE, &Seeing::default()).unwrap_err();
    assert!(
        error.to_string().contains("not known as a unit of length"),
        "{error}"
    );
}

#[test]
fn ground_without_heights_hides_nothing_and_is_not_said_to_be_seen() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hole.tif");
    // A hole without heights in front of the wall, and one under a place where an eye could be.
    let hole = |x: usize, y: usize| (30..40).contains(&x) && (35..45).contains(&y);
    test_files::write_surface(&file, SIZE, 1.0, |x, y| {
        match hole(x, y) || (x, y) == (5, 5) {
            true => f32::NAN,
            false => wall(x, y),
        }
    });
    let viewshed = look(&file, EYE, &Seeing::default()).unwrap();
    let (_, (width, _), needed) = needed(&viewshed);
    for (index, &needed) in needed.iter().enumerate() {
        let (x, y) = (index % width, index / width);
        match hole(x, y) || (x, y) == (5, 5) {
            true => assert!(needed.is_nan(), "{x}, {y}"),
            false if x <= WALL => assert_eq!(needed, 0.0, "{x}, {y}"),
            false => assert!(needed > 0.0, "{x}, {y}"),
        }
    }
    let error = look(&file, (5, 5), &Seeing::default()).unwrap_err();
    assert!(
        error.to_string().contains("no height under the eye"),
        "{error}"
    );
}

#[test]
fn an_eye_outside_the_layer_or_a_distance_of_nothing_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("wall.tif");
    test_files::write_surface(&file, SIZE, 1.0, wall);
    let raster = Raster::open(&file).unwrap();
    let error = |at: (f64, f64), seeing: Seeing| {
        let error = raster.viewshed(1, at, &seeing, &mut go_on).unwrap_err();
        error.to_string()
    };
    let usual = Seeing::default();
    assert!(error((-1.0, 3.0), usual).contains("outside the layer"));
    assert!(error((3.0, 80.0), usual).contains("outside the layer"));
    let nothing = Seeing {
        as_far_as: Some(0.0),
        ..usual
    };
    assert!(error((3.0, 3.0), nothing).contains("more than 0"));
    let below = Seeing {
        eye_height: -1.0,
        ..usual
    };
    assert!(error((3.0, 3.0), below).contains("height of the eye"));
    let unknown = Seeing {
        target_height: f64::NAN,
        ..usual
    };
    assert!(error((3.0, 3.0), unknown).contains("what is looked at"));
}

#[test]
fn an_eye_placed_on_a_map_in_another_system_sees_the_same_and_keeps_its_place() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_surface(&file, SIZE, 1.0, hills);
    let map = Crs::from_epsg(4326).unwrap();
    let placed = PlacedRaster::new(Raster::open(&file).unwrap(), Some(&map)).unwrap();
    let on_map = transform_point(32631, 4326, place(EYE).0, place(EYE).1).unwrap();
    let viewshed = placed
        .viewshed(1, on_map, &Seeing::default(), &mut go_on)
        .unwrap();
    assert!((viewshed.eye.0 - on_map.0).abs() < 1e-9 && (viewshed.eye.1 - on_map.1).abs() < 1e-9);
    let direct = look(&file, EYE, &Seeing::default()).unwrap();
    assert_eq!(needed(&viewshed).2, needed(&direct).2);
}

#[test]
fn what_is_seen_and_how_high_a_thing_must_be_are_written_as_files() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("wall.tif");
    test_files::write_surface(&file, SIZE, 1.0, |x, y| match (x, y) == (90, 10) {
        true => f32::NAN,
        false => wall(x, y),
    });
    test_files::measure_in(&file, "m");
    let seeing = Seeing {
        as_far_as: Some(80.0),
        ..Seeing::default()
    };
    let viewshed = look(&file, EYE, &seeing).unwrap();
    let (seen, height) = (
        folder.path().join("seen.tif"),
        folder.path().join("height.tif"),
    );
    viewshed
        .write(&seen, &[&file], false, Sighting::Seen, false)
        .unwrap();
    viewshed
        .write(&height, &[&file], false, Sighting::HeightNeeded, false)
        .unwrap();
    let read = |path: &Path| {
        let dataset = Dataset::open(path).unwrap();
        let band = dataset.rasterband(1).unwrap();
        let size = dataset.raster_size();
        let values = band.read_as::<f64>((0, 0), size, size, None).unwrap();
        let unit = band.unit();
        (
            dataset.geo_transform().unwrap(),
            size,
            band.no_data_value(),
            unit,
            values.data().to_vec(),
        )
    };
    let (transform, size, nodata, _, seen_values) = read(&seen);
    // From the left edge to 81 pixels east of the eye, the furthest that lies within 80 m.
    assert_eq!(size, (102, SIZE.1));
    assert_eq!(
        transform,
        [GROUND_CORNER.0, 1.0, 0.0, GROUND_CORNER.1, 0.0, -1.0]
    );
    assert_eq!(nodata, Some(255.0));
    let at = |values: &[f64], (x, y): (usize, usize)| values[y * size.0 + x];
    assert_eq!(at(&seen_values, (10, 40)), 1.0);
    assert_eq!(at(&seen_values, (80, 40)), 0.0);
    // Without heights, and further than 80 m.
    assert_eq!(at(&seen_values, (90, 10)), 255.0);
    assert_eq!(at(&seen_values, (101, 0)), 255.0);
    let (_, _, nodata, unit, heights) = read(&height);
    assert!(nodata.unwrap().is_nan());
    assert_eq!(unit, "m");
    assert!((at(&heights, (80, 40)) - 18.4).abs() < 0.01);
    assert!(at(&heights, (101, 0)).is_nan());
    // The file it is made from is never replaced.
    let error = viewshed
        .write(&file, &[&file], true, Sighting::Seen, false)
        .unwrap_err();
    assert!(!error.to_string().is_empty());
}

#[test]
fn looking_can_be_stopped() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_surface(&file, SIZE, 1.0, hills);
    let raster = Raster::open(&file).unwrap();
    // The second call comes while GDAL works, and the others go on.
    let mut calls = 0;
    let error = raster
        .viewshed(1, (20.5, 40.5), &Seeing::default(), &mut |_| {
            calls += 1;
            match calls == 2 {
                true => ControlFlow::Break(()),
                false => ControlFlow::Continue(()),
            }
        })
        .unwrap_err();
    assert!(error.is_cancelled());
}

/// A file in UTM on a map in UTM, and its ruler.
fn on_map(file: &Path) -> (PlacedRaster, Ruler) {
    let utm = Crs::from_epsg(32631).unwrap();
    let placed = PlacedRaster::new(Raster::open(file).unwrap(), Some(&utm)).unwrap();
    (placed, Ruler::new(Some(&utm)).unwrap())
}

/// The line of sight along a straight line from the middle of one pixel to that of another.
fn sight_line(
    (placed, ruler): &(PlacedRaster, Ruler),
    from: (usize, usize),
    to: (usize, usize),
    target: f64,
) -> geotiffy_core::Result<LineOfSight> {
    let profile = Profile::along(&[place(from), place(to)], ruler, placed.shorter_side()).unwrap();
    let heights = placed.values_along(&profile, 1).unwrap();
    profile.line_of_sight(&heights, 1.6, target)
}

#[test]
fn the_line_of_sight_over_a_wall_is_hidden_where_the_wall_rises_above_it() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("wall.tif");
    test_files::write_surface(&file, SIZE, 1.0, wall);
    let file = on_map(&file);
    let low = sight_line(&file, EYE, (80, 40), 0.0).unwrap();
    assert_eq!((low.eye, low.target), (101.6, 100.0));
    assert!(!low.is_seen());
    // The pixel of the wall lies from 29.5 m to 30.5 m from the middle of that of the eye.
    let [(from, to)] = low.hidden[..] else {
        panic!("{:?}", low.hidden);
    };
    assert!(
        (29.0..=29.6).contains(&from) && (30.4..=31.0).contains(&to),
        "{from} {to}"
    );
    // The line falls from the eye to the ground at the end, but for the curve of the earth, a fraction of a millimetre.
    let middle = low.line[low.line.len() / 2];
    assert!((middle - 100.8).abs() < 0.01, "{middle}");
    // What stands 30 m up at the end is seen over it, as the viewshed says of anything over 18.4 m there.
    assert!(sight_line(&file, EYE, (80, 40), 30.0).unwrap().is_seen());
    assert!(sight_line(&file, EYE, (40, 40), 0.0).unwrap().is_seen());
}

#[test]
fn the_line_of_sight_agrees_with_the_viewshed_about_what_is_clearly_seen_or_hidden() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_surface(&file, SIZE, 1.0, hills);
    let viewshed = look(&file, EYE, &Seeing::default()).unwrap();
    let (_, (width, _), needed) = needed(&viewshed);
    let (placed, ruler) = on_map(&file);
    let (mut agreed, mut compared) = (0, 0);
    for y in (0..SIZE.1).step_by(9) {
        for x in (30..SIZE.0).step_by(11) {
            let needed = f64::from(needed[y * width + x]);
            let ends = [place(EYE), place((x, y))];
            let profile = Profile::along(&ends, &ruler, placed.shorter_side()).unwrap();
            let heights = placed.values_along(&profile, 1).unwrap();
            // The two read the heights between their ends differently: near the edge of what is seen, they can differ.
            for target in [needed - 0.5, needed + 0.5]
                .into_iter()
                .filter(|&target| target >= 0.0)
            {
                let line = profile.line_of_sight(&heights, 1.6, target).unwrap();
                compared += 1;
                if line.is_seen() == (target > needed) {
                    agreed += 1;
                }
            }
        }
    }
    assert!(compared > 80, "{compared}");
    assert!(
        agreed as f64 / compared as f64 > 0.95,
        "{agreed} of {compared}"
    );
}

#[test]
fn the_curve_of_the_earth_hides_the_end_of_a_long_line_of_sight_over_flat_ground() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("plain.tif");
    test_files::write_surface(&file, (121, 3), 100.0, |_, _| 50.0);
    let (placed, ruler) = on_map(&file);
    let ends = [
        (GROUND_CORNER.0 + 50.0, GROUND_CORNER.1 - 150.0),
        (GROUND_CORNER.0 + 12_050.0, GROUND_CORNER.1 - 150.0),
    ];
    let profile = Profile::along(&ends, &ruler, 100.0).unwrap();
    let heights = placed.values_along(&profile, 1).unwrap();
    // From 1.6 m up, the horizon lies 4880 m away, and 12 km away a thing must be 3.4 m high to be seen.
    let line = |target: f64| profile.line_of_sight(&heights, 1.6, target).unwrap();
    assert!(!line(0.0).is_seen());
    assert!(!line(3.2).is_seen());
    assert!(line(3.6).is_seen());
    let hidden = &line(0.0).hidden;
    assert_eq!(hidden.len(), 1);
    assert!(hidden[0].1 > 11_900.0, "{hidden:?}");
    // The same in feet.
    let feet = folder.path().join("feet.tif");
    test_files::write_surface(&feet, (121, 3), 100.0, |_, _| (50.0 / 0.3048) as f32);
    test_files::measure_in_feet(&feet);
    let (placed, _) = on_map(&feet);
    let heights = placed.values_along(&profile, 1).unwrap();
    let line = |metres: f64| {
        let line = profile.line_of_sight(&heights, 1.6 / 0.3048, metres / 0.3048);
        line.unwrap()
    };
    assert!(!line(3.2).is_seen());
    assert!(line(3.6).is_seen());
}

#[test]
fn a_line_of_sight_needs_heights_at_its_ends_and_heights_that_are_numbers() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hole.tif");
    test_files::write_surface(&file, SIZE, 1.0, |x, y| match (x, y) == (5, 5) {
        true => f32::NAN,
        false => wall(x, y),
    });
    let file = on_map(&file);
    let error = sight_line(&file, (5, 5), (60, 5), 0.0).unwrap_err();
    assert!(
        error.to_string().contains("first and the last place"),
        "{error}"
    );
    let error = sight_line(&file, (60, 5), (5, 5), 0.0).unwrap_err();
    assert!(
        error.to_string().contains("first and the last place"),
        "{error}"
    );
    let error = sight_line(&file, (6, 5), (60, 5), -1.0).unwrap_err();
    assert!(error.to_string().contains("what is looked at"), "{error}");
}
