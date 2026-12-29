//! The water a hollow holds, against a plain search of the cells below a level.

use std::ops::ControlFlow;
use std::path::Path;

use gdal::Dataset;
use geotiffy_core::{Base, Crs, Filling, Outlet, PlacedRaster, Raster, Water, transform_point};
use test_files::GROUND_CORNER;

const SIZE: (usize, usize) = (120, 80);
const CHANNEL: f64 = 16.25;
const NOTCH: f64 = 18.0;
/// The bottoms of the two bowls.
const A: (usize, usize) = (30, 40);
const B: (usize, usize) = (75, 40);

fn distance((x, y): (usize, usize), (to_x, to_y): (usize, usize)) -> f64 {
    (x as f64 - to_x as f64).hypot(y as f64 - to_y as f64)
}

/// Ground that slopes down towards bowl A, 10 m deep, with bowl B, 5 m deep, beside it. A channel at 16.25 m joins them, and
/// a notch at 18 m runs from B to the right edge. A dimple 3 cm deep lies above A, and a terrace of flat ground at 21 m drains
/// towards it at its west side.
fn basins(x: usize, y: usize) -> f64 {
    let base = 20.0 + 0.02 * distance((x, y), A);
    let terrace = (70..=115).contains(&x) && (2..=20).contains(&y);
    let base = match terrace {
        true => base.min(21.0),
        false => base,
    };
    let bowl_a = 10.0 + 10.0 * (distance((x, y), A) / 15.0).powi(2);
    let bowl_b = 5.0 + 15.0 * (distance((x, y), B) / 15.0).powi(2);
    let mut height = base.min(bowl_a).min(bowl_b);
    if (39..=41).contains(&y) && (A.0..=B.0).contains(&x) {
        height = height.min(CHANNEL);
    }
    if (39..=41).contains(&y) && x >= B.0 {
        height = height.min(NOTCH);
    }
    if (x, y) == DIMPLE {
        height -= 0.05;
    }
    height
}

const DIMPLE: (usize, usize) = (30, 20);

fn write(path: &Path, heights: impl Fn(usize, usize) -> f64) {
    test_files::write_surface(path, SIZE, 1.0, |x, y| heights(x, y) as f32);
}

/// The heights as the file holds them.
fn heights(path: &Path) -> Vec<f64> {
    let dataset = Dataset::open(path).unwrap();
    let band = dataset.rasterband(1).unwrap();
    let values = band.read_as::<f32>((0, 0), SIZE, SIZE, None).unwrap();
    (values.data().iter())
        .map(|&value| match f64::from(value) {
            value if value == test_files::NODATA => f64::NAN,
            value => value,
        })
        .collect()
}

/// The cells below a level that water from a cell reaches through cells below it, one way or the diagonal one.
fn under(heights: &[f64], from: (usize, usize), level: f64) -> Vec<bool> {
    let (width, height) = SIZE;
    let mut wet = vec![false; heights.len()];
    let mut stack = vec![from];
    while let Some((x, y)) = stack.pop() {
        let index = y * width + x;
        if wet[index] || heights[index].is_nan() || heights[index] >= level {
            continue;
        }
        wet[index] = true;
        for (right, down) in [
            (1, 0),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (-1, -1),
            (1, -1),
        ] {
            let (Some(x), Some(y)) = (x.checked_add_signed(right), y.checked_add_signed(down))
            else {
                continue;
            };
            if x < width && y < height {
                stack.push((x, y));
            }
        }
    }
    wet
}

/// The ground of one pixel, in square metres, as the engine counts it: the same everywhere in so small a file.
fn pixel_area(raster: &Raster) -> f64 {
    let volumes = raster
        .volumes(1, None, &Base::Level(0.0), &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap();
    volumes.volumes[0].area / (SIZE.0 * SIZE.1) as f64
}

fn fill(raster: &Raster, cell: (usize, usize), filling: Filling) -> Water {
    let at = (cell.0 as f64 + 0.5, cell.1 as f64 + 0.5);
    raster
        .water(1, at, &filling, &mut |_| ControlFlow::Continue(()))
        .unwrap()
}

/// The middle of a cell, in the coordinates of the file.
fn place((x, y): (usize, usize)) -> (f64, f64) {
    (
        GROUND_CORNER.0 + x as f64 + 0.5,
        GROUND_CORNER.1 - y as f64 - 0.5,
    )
}

/// That the area, the volume and the depths are those of the cells below the water's level that water from a cell reaches.
fn check_against_reference(water: &Water, raster: &Raster, heights: &[f64], from: (usize, usize)) {
    let wet = under(heights, from, water.level);
    let size = pixel_area(raster);
    let count = wet.iter().filter(|&&wet| wet).count();
    let depths: Vec<f64> = (wet.iter().zip(heights))
        .filter(|(wet, _)| **wet)
        .map(|(_, height)| water.level - height)
        .collect();
    assert!(count > 0);
    assert!(
        (water.area - count as f64 * size).abs() < 1e-6 * water.area,
        "{} {}",
        water.area,
        count as f64 * size
    );
    let volume: f64 = depths.iter().sum::<f64>() * size;
    assert!(
        (water.volume - volume).abs() < 1e-5 * volume,
        "{} {volume}",
        water.volume
    );
    let deepest = depths.iter().copied().fold(0.0, f64::max);
    assert!((water.deepest - deepest).abs() < 1e-5);
    let mean = water.mean_depth().unwrap();
    assert!((mean - volume / size / count as f64).abs() < 1e-5);
}

fn near(one: (f64, f64), other: (f64, f64), within: f64) -> bool {
    (one.0 - other.0).hypot(one.1 - other.1) <= within
}

#[test]
fn water_rises_in_a_hollow_until_it_runs_over_its_lowest_pass_and_fills_what_lies_below_that() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let heights = heights(&file);

    let water = fill(&raster, A, Filling::default());
    assert_eq!(water.bottom, place(A));
    assert_eq!(water.bottom_height, 10.0);
    assert_eq!(water.clicked, 10.0);
    assert!(water.holds_water);
    assert_eq!(water.spill.outlet, Outlet::Pass);
    assert_eq!(water.spill.height, CHANNEL);
    assert_eq!(water.level, CHANNEL);
    // In the channel, at the side of bowl A.
    let (x, y) = water.spill.place;
    let (column, row) = (x - GROUND_CORNER.0, GROUND_CORNER.1 - y);
    assert!((39.0..42.0).contains(&row), "{row}");
    assert!((40.0..50.0).contains(&column), "{column}");
    assert_eq!(water.reduction, 1);
    check_against_reference(&water, &raster, &heights, A);
    // Only bowl A: the channel is as high as the water.
    assert!(!under(&heights, A, CHANNEL)[B.1 * SIZE.0 + B.0]);

    // Bowl B, deeper, spills over the same pass, into A.
    let water = fill(&raster, B, Filling::default());
    assert_eq!(water.bottom, place(B));
    assert_eq!(water.spill.height, CHANNEL);
    assert_eq!(water.spill.outlet, Outlet::Pass);
    check_against_reference(&water, &raster, &heights, B);
}

#[test]
fn above_its_spill_the_water_spreads_over_the_pass_to_all_the_ground_below_it_as_in_a_bathtub() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let heights = heights(&file);
    let filling = Filling {
        level: Some(17.0),
        ..Filling::default()
    };
    let water = fill(&raster, A, filling);
    assert_eq!(water.level, 17.0);
    assert_eq!(water.spill.height, CHANNEL);
    assert!(water.holds_water);
    assert!(under(&heights, A, 17.0)[B.1 * SIZE.0 + B.0]);
    check_against_reference(&water, &raster, &heights, A);

    // Below the spill, less.
    let filling = Filling {
        level: Some(12.0),
        ..Filling::default()
    };
    let lower = fill(&raster, A, filling);
    assert_eq!(lower.spill.height, CHANNEL);
    assert_eq!(lower.level, 12.0);
    check_against_reference(&lower, &raster, &heights, A);
    assert!(lower.area < water.area);

    // Below the bottom, none.
    let filling = Filling {
        level: Some(9.0),
        ..Filling::default()
    };
    let none = fill(&raster, A, filling);
    assert_eq!((none.area, none.volume, none.deepest), (0.0, 0.0, 0.0));
    assert_eq!(none.mean_depth(), None);
}

#[test]
fn a_place_higher_than_the_pass_of_its_hollow_fills_the_hollows_it_joins_up_to_where_they_run_out()
{
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let heights = heights(&file);

    // On the wall of A, below its pass: A alone.
    let wall = (30, 29);
    assert!(heights[wall.1 * SIZE.0 + wall.0] < CHANNEL);
    let water = fill(&raster, wall, Filling::default());
    assert_eq!(water.bottom, place(A));
    assert_eq!(water.spill.height, CHANNEL);

    // Higher on the wall, above the pass: A and B together, up to the notch, where they run off the edge.
    let wall = (30, 27);
    let clicked = heights[wall.1 * SIZE.0 + wall.0];
    assert!(clicked > CHANNEL && clicked < NOTCH, "{clicked}");
    let water = fill(&raster, wall, Filling::default());
    assert_eq!(water.bottom, place(A));
    assert!(water.holds_water);
    assert_eq!(water.spill.outlet, Outlet::Edge);
    assert_eq!(water.spill.height, NOTCH);
    assert_eq!(water.spill.place.0, place((SIZE.0 - 1, 0)).0);
    check_against_reference(&water, &raster, &heights, A);

    // From higher ground, the same water, which the place is not under: it runs off.
    let water = fill(&raster, (5, 5), Filling::default());
    assert!(!water.holds_water);
    assert_eq!(water.bottom, place(A));
    assert_eq!(water.spill.outlet, Outlet::Edge);
    assert_eq!(water.spill.height, NOTCH);
}

#[test]
fn a_hollow_shallower_than_asked_lets_the_water_run_on_to_the_next_one() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let heights = heights(&file);
    let dimple = heights[DIMPLE.1 * SIZE.0 + DIMPLE.0];

    assert_eq!(Filling::default().least_depth, 0.1);
    // 3 cm deep, less than the usual least depth of 10 cm: on to A, and off the edge with it, since the dimple lies higher.
    let water = fill(&raster, DIMPLE, Filling::default());
    assert_eq!(water.clicked, dimple);
    assert_eq!(water.bottom, place(A));
    assert!(!water.holds_water);
    assert_eq!(water.spill.height, NOTCH);

    // Taken as it is, it holds a little.
    let filling = Filling {
        least_depth: 0.0,
        ..Filling::default()
    };
    let water = fill(&raster, DIMPLE, filling);
    assert_eq!(water.bottom, place(DIMPLE));
    assert!(water.holds_water);
    assert_eq!(water.spill.outlet, Outlet::Pass);
    assert!((water.spill.height - dimple - 0.03).abs() < 1e-4);
    check_against_reference(&water, &raster, &heights, DIMPLE);
    assert!(water.area < 1.01);
}

#[test]
fn water_crosses_flat_ground_to_where_it_falls_again() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let heights = heights(&file);
    let terrace = (110, 5);
    assert_eq!(heights[terrace.1 * SIZE.0 + terrace.0], 21.0);
    assert_eq!(heights[terrace.1 * SIZE.0 + terrace.0 - 1], 21.0);
    let water = fill(&raster, terrace, Filling::default());
    assert_eq!(water.bottom, place(A));
    // Also when no hollow is passed over, which would carry the water off a flat that holds none.
    let filling = Filling {
        least_depth: 0.0,
        ..Filling::default()
    };
    let water = fill(&raster, terrace, filling);
    assert_eq!(water.bottom, place(A));
}

#[test]
fn water_that_reaches_ground_without_heights_runs_out_there() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("holed.tif");
    // The bottom of B is missing, as a pond's often is in a survey from the air.
    write(&file, |x, y| match distance((x, y), B) < 3.0 {
        true => f64::NAN,
        false => basins(x, y),
    });
    let raster = Raster::open(&file).unwrap();
    let water = fill(&raster, (B.0, B.1 - 8), Filling::default());
    assert!(!water.holds_water);
    assert_eq!(water.spill.outlet, Outlet::NoData);
    assert_eq!(water.spill.height, water.bottom_height);
    assert!(distance(B, (B.0, B.1 - 3)) <= 3.0);
    let (x, y) = water.spill.place;
    let cell = (
        (x - GROUND_CORNER.0) as usize,
        (GROUND_CORNER.1 - y) as usize,
    );
    assert!(distance(cell, B) < 4.5, "{cell:?}");
    assert_eq!(water.area, 0.0);
    assert!(water.curve.is_empty());

    // A does not reach it below its own spill.
    let water = fill(&raster, A, Filling::default());
    assert!(water.holds_water);
    assert_eq!(water.spill.height, CHANNEL);
}

#[test]
fn water_from_ground_that_falls_off_the_layer_runs_off_with_none_held() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("slope.tif");
    write(&file, |x, y| {
        30.0 - x as f64 * 0.1 + (y as f64 - 40.0).abs() * 0.01
    });
    let raster = Raster::open(&file).unwrap();
    let water = fill(&raster, (60, 40), Filling::default());
    assert!(!water.holds_water);
    assert_eq!(water.spill.outlet, Outlet::Edge);
    assert_eq!(water.bottom, place((SIZE.0 - 1, 40)));
    assert_eq!(water.area, 0.0);
}

#[test]
fn the_curve_gives_the_area_and_the_volume_below_each_level_up_to_the_spill() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let heights = heights(&file);
    let water = fill(&raster, A, Filling::default());
    let curve = &water.curve;
    assert_eq!(curve.len(), geotiffy_core::CURVE_STEPS);
    let last = curve.last().unwrap();
    assert_eq!(last.level, CHANNEL);
    assert!((last.area - water.area).abs() < 1e-6 * water.area);
    assert!((last.volume - water.volume).abs() < 1e-6 * water.volume);
    for pair in curve.windows(2) {
        assert!(pair[0].level < pair[1].level);
        assert!(pair[0].area <= pair[1].area && pair[0].volume <= pair[1].volume);
    }
    let size = pixel_area(&raster);
    for stage in curve.iter().step_by(37) {
        let wet = under(&heights, A, stage.level);
        let count = wet.iter().filter(|&&wet| wet).count();
        let volume: f64 = (wet.iter().zip(&heights))
            .filter(|(wet, _)| **wet)
            .map(|(_, height)| stage.level - height)
            .sum::<f64>()
            * size;
        assert!((stage.area - count as f64 * size).abs() < 1e-6 * (stage.area + 1.0));
        assert!(
            (stage.volume - volume).abs() < 1e-5 * (volume + 1.0),
            "{stage:?} {volume}"
        );
    }
    let csv = water.table().csv();
    assert_eq!(csv.lines().count(), curve.len() + 1);
    assert!(csv.starts_with("level,area,volume"));
}

#[test]
fn the_depths_written_are_those_of_the_water_and_none_where_it_is_dry() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let heights = heights(&file);
    let water = fill(&raster, A, Filling::default());
    let depths = folder.path().join("depths.tif");
    water.write_depths(&depths, &[&file], false, false).unwrap();

    let written = Dataset::open(&depths).unwrap();
    assert_eq!(written.raster_size(), SIZE);
    assert_eq!(
        written.geo_transform().unwrap(),
        Dataset::open(&file).unwrap().geo_transform().unwrap()
    );
    assert!(written.spatial_ref().unwrap().auth_code().unwrap() == 32631);
    let band = written.rasterband(1).unwrap();
    assert!(band.no_data_value().unwrap().is_nan());
    let values = band.read_as::<f32>((0, 0), SIZE, SIZE, None).unwrap();
    let wet = under(&heights, A, water.level);
    for (index, &value) in values.data().iter().enumerate() {
        match wet[index] {
            true => assert_eq!(
                f64::from(value),
                (water.level - heights[index]) as f32 as f64
            ),
            false => assert!(value.is_nan(), "{index}: {value}"),
        }
    }
    drop(written);
    // It never replaces its source, and an existing file only when asked.
    assert!(water.write_depths(&file, &[&file], true, false).is_err());
    assert!(water.write_depths(&depths, &[&file], false, false).is_err());
    water.write_depths(&depths, &[&file], true, false).unwrap();

    let dry = fill(
        &raster,
        (60, 40),
        Filling {
            level: Some(1.0),
            ..Filling::default()
        },
    );
    assert!(
        dry.write_depths(&folder.path().join("dry.tif"), &[&file], false, false)
            .is_err()
    );
    assert_eq!(dry.depth_grid(100), None);
}

#[test]
fn the_depths_to_draw_keep_the_deepest_of_the_cells_each_covers() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let heights = heights(&file);
    let water = fill(&raster, A, Filling::default());
    let wet = under(&heights, A, water.level);
    let depth = |column: usize, row: usize| {
        let index = row * SIZE.0 + column;
        wet[index].then(|| (water.level - heights[index]) as f32)
    };
    let transform = Dataset::open(&file).unwrap().geo_transform().unwrap();
    for most in [1000, 7] {
        let grid = water.depth_grid(most).unwrap();
        assert!(grid.width <= most && grid.height <= most, "{most}");
        assert_eq!(grid.crs.unwrap().epsg, Some(32631));
        // Its cells are squares of `step` pixels from the corner of the squares of 256 that the water reaches: here, of
        // the raster.
        let step = (grid.transform[1] / transform[1]).round() as usize;
        assert_eq!(grid.width, SIZE.0.div_ceil(step), "{most}");
        assert_eq!(
            [grid.transform[0], grid.transform[3], grid.transform[5]],
            [transform[0], transform[3], transform[5] * step as f64]
        );
        for (index, &found) in grid.depths.iter().enumerate() {
            let (x, y) = (index % grid.width * step, index / grid.width * step);
            let covered = (y..(y + step).min(SIZE.1))
                .flat_map(|row| (x..(x + step).min(SIZE.0)).map(move |column| (column, row)));
            let deepest = covered
                .filter_map(|(column, row)| depth(column, row))
                .reduce(f32::max);
            match deepest {
                Some(deepest) => assert_eq!(found, deepest, "{most}: {index}"),
                None => assert!(found.is_nan(), "{most}: {index}: {found}"),
            }
        }
    }
}

#[test]
fn heights_in_feet_give_volumes_in_cubic_metres_and_depths_in_feet() {
    let folder = tempfile::tempdir().unwrap();
    let (metres, feet) = (
        folder.path().join("metres.tif"),
        folder.path().join("feet.tif"),
    );
    write(&metres, basins);
    write(&feet, basins);
    test_files::measure_in_feet(&feet);
    let in_metres = fill(&Raster::open(&metres).unwrap(), A, Filling::default());
    let in_feet = fill(&Raster::open(&feet).unwrap(), A, Filling::default());
    assert_eq!(in_feet.level, in_metres.level);
    assert_eq!(in_feet.deepest, in_metres.deepest);
    assert_eq!(in_feet.area, in_metres.area);
    assert!((in_feet.volume - in_metres.volume * 0.3048).abs() < 1e-9 * in_metres.volume);
    assert_eq!(in_feet.mean_depth(), in_metres.mean_depth());
    assert_eq!(in_feet.unit.as_deref(), Some("ft"));
}

#[test]
fn a_place_without_heights_or_outside_the_layer_or_a_level_that_is_no_number_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("holed.tif");
    write(&file, |x, y| match (x, y) {
        (10, 10) => f64::NAN,
        _ => basins(x, y),
    });
    let raster = Raster::open(&file).unwrap();
    let mut go = |_| ControlFlow::Continue(());
    let usual = Filling::default();
    let error = raster.water(1, (10.5, 10.5), &usual, &mut go).unwrap_err();
    assert!(error.to_string().contains("no height"), "{error}");
    let error = raster.water(1, (-1.0, 10.0), &usual, &mut go).unwrap_err();
    assert!(error.to_string().contains("outside"), "{error}");
    let error = raster.water(1, (10.0, 80.0), &usual, &mut go).unwrap_err();
    assert!(error.to_string().contains("outside"), "{error}");
    let no_number = Filling {
        level: Some(f64::NAN),
        ..usual
    };
    assert!(raster.water(1, (30.5, 40.5), &no_number, &mut go).is_err());
    let negative = Filling {
        least_depth: -1.0,
        ..usual
    };
    assert!(raster.water(1, (30.5, 40.5), &negative, &mut go).is_err());
    assert!(raster.water(2, (30.5, 40.5), &usual, &mut go).is_err());
}

#[test]
fn it_can_be_cancelled() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let raster = Raster::open(&file).unwrap();
    let error = raster
        .water(1, (30.5, 40.5), &Filling::default(), &mut |_| {
            ControlFlow::Break(())
        })
        .unwrap_err();
    assert!(error.is_cancelled());
}

#[test]
fn on_a_map_in_another_coordinate_system_the_place_and_the_places_found_are_on_the_map() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("basins.tif");
    write(&file, basins);
    let map = Crs::from_epsg(4326).unwrap();
    let placed = PlacedRaster::new(Raster::open(&file).unwrap(), Some(&map)).unwrap();
    let to_map = |(x, y)| transform_point(32631, 4326, x, y).unwrap();
    let water = placed
        .water(1, to_map(place(A)), &Filling::default(), &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap();
    assert!(near(water.bottom, to_map(place(A)), 1e-9));
    assert_eq!(water.spill.height, CHANNEL);
    let in_file = fill(&Raster::open(&file).unwrap(), A, Filling::default());
    assert!(near(water.spill.place, to_map(in_file.spill.place), 1e-9));
    assert_eq!(water.area, in_file.area);
}

/// 16.3 is a little less as a 32-bit number, which is what the file holds and what the spill says.
#[test]
fn a_level_at_the_height_of_flat_ground_leaves_the_ground_dry_as_the_spill_does() {
    assert!(f64::from(16.3_f32) < 16.3);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("flat.tif");
    write(&file, |x, y| 16.3_f64.min(10.0 + distance((x, y), A)));
    let raster = Raster::open(&file).unwrap();
    let spilling = fill(&raster, A, Filling::default());
    assert_eq!(spilling.spill.height, f64::from(16.3_f32));
    let filling = Filling {
        level: Some(16.3),
        ..Filling::default()
    };
    let water = fill(&raster, A, filling);
    assert_eq!((water.level, water.area), (16.3, spilling.area));
    assert!((water.volume - spilling.volume).abs() < 1e-3);
    // A little higher, it spreads over all of it.
    let filling = Filling {
        level: Some(16.31),
        ..Filling::default()
    };
    assert!(fill(&raster, A, filling).area > 5.0 * water.area);
}
