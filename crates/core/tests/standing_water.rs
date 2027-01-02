//! Every place where water stands after rain.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::vector::LayerAccess;
use geotiffy_core::{
    Block, CHECK_COLUMNS, Features, GREEN, GroundFilter, Holding, Measures, POND_COLUMNS, Pond,
    PondCheck, PondPicture, PondPlace, PondReport, PondState, RAINED_COLUMNS, Rain, RainSurface,
    Raster, Result, SmallPonds, Soft, Standing, StandingWater, Window, read_pond_checks,
    write_soft_ground,
};
use tempfile::TempDir;

use crate::ground::yard;

const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);
const FOUND: Option<Standing> = Some(Standing::Found(GroundFilter {
    window: 18.0,
    slope: 0.15,
    threshold: 0.5,
    scalar: 1.25,
    cell: 1.0,
}));

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn folder() -> (TempDir, impl Fn(&str) -> PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    (folder, move |name: &str| path.join(name))
}

fn water(file: &Path, standing: Option<Standing>, drains: &[(f64, f64)]) -> Result<StandingWater> {
    let surface = Raster::open(file)?;
    let rain = RainSurface::new(&surface, 1, standing, &mut go_on)?;
    rain.standing_water(drains, SmallPonds::default(), &mut go_on)
}

/// How far a place lies from the middle of a pixel, in metres.
fn away((x, y): (f64, f64), (column, row): (usize, usize), side: f64) -> f64 {
    let middle = (
        CORNER.0 + (column as f64 + 0.5) * side,
        CORNER.1 - (row as f64 + 0.5) * side,
    );
    (x - middle.0).hypot(y - middle.1)
}

fn only(water: &StandingWater, place: PondPlace) -> &Pond {
    let ponds: Vec<&Pond> = (water.ponds().iter())
        .filter(|pond| pond.place == place)
        .collect();
    assert_eq!(ponds.len(), 1, "{place:?}: {:?}", water.ponds());
    ponds[0]
}

/// A few millimetres, as surfaces from photos have.
fn noise(x: usize, y: usize) -> f64 {
    ((x * 31 + y * 17) % 7) as f64 / 1000.0
}

#[test]
fn water_stands_in_the_pit_and_on_the_flat_roof_of_a_yard_and_nowhere_else() {
    let (_folder, at) = folder();
    for (name, per_metre) in [("metres", 1.0), ("feet", 1.0 / 0.3048)] {
        let file = at(&format!("{name}.tif"));
        yard::write(&file, per_metre);
        if per_metre != 1.0 {
            test_files::measure_in_feet(&file);
        }
        let water = water(&file, FOUND, &[]).unwrap();
        // Neither under the trees and the car nor beside the walls, where taking them off could leave a moat.
        assert_eq!(water.ponds().len(), 2, "{name}: {:?}", water.ponds());
        assert!(water.in_metres());

        // A pit 0.8 m deep and 3 m wide, in ground that rises 4 %: full, its water stands as high as the lower side.
        let pit = only(&water, PondPlace::Ground);
        let depth = pit.depth / per_metre;
        assert!((0.77..0.82).contains(&depth), "{name}: {depth}");
        assert!((6.8..7.3).contains(&pit.area), "{name}: {}", pit.area);
        assert!((5.0..5.6).contains(&pit.volume), "{name}: {}", pit.volume);
        assert!(away(pit.deepest, yard::PIT, yard::PIXEL) < 1.6);
        assert!(away(pit.spill, yard::PIT, yard::PIXEL) < 1.8);
        assert_eq!(pit.unseen, 0.0);
        assert!(pit.drains >= pit.area, "{name}: {}", pit.drains);
        let Some(Holding::Step(step)) = pit.held_by else {
            panic!("{name}: {:?}", pit.held_by);
        };
        assert!((0.75..0.85).contains(&step), "{name}: {step}");

        // The roof inside its rim is 7.4 by 5.4 m, and the rim 40 cm high.
        let roof = only(&water, PondPlace::Roof);
        assert!((38.0..41.0).contains(&roof.area), "{name}: {}", roof.area);
        let depth = roof.depth / per_metre;
        // The roof rises with the ground.
        assert!((0.38..0.42).contains(&depth), "{name}: {depth}");
    }
}

#[test]
fn a_drain_empties_its_pond_also_when_it_is_pointed_at_from_beside_it() {
    let (_folder, at) = folder();
    let file = at("yard.tif");
    // The deepest place is one hole of a pixel, 3 cm below its surroundings.
    test_files::write_heights(&file, (400, 300), CORNER, 0.05, |x, y| {
        let away = (x as f64 - 200.0).hypot(y as f64 - 150.0) * 0.05;
        let hole = if (x, y) == (200, 150) { 0.03 } else { 0.0 };
        (0.01 * x as f64 * 0.05 - (0.3 - away * 0.1).max(0.0) - hole) as f32
    });
    assert_eq!(water(&file, None, &[]).unwrap().ponds().len(), 1);
    // 20 cm beside the drain, and then 40 cm.
    let drained = water(&file, None, &[(204.5, 150.5)]).unwrap();
    assert_eq!((drained.ponds(), drained.smaller()), (&[][..], 0));
    let missed = water(&file, None, &[(208.5, 150.5)]).unwrap();
    // The lowest part stays full, on less than counts as a pond.
    assert_eq!((missed.ponds(), missed.smaller()), (&[][..], 1));
}

#[test]
fn a_drain_without_ground_is_refused() {
    let (_folder, at) = folder();
    let file = at("ground.tif");
    test_files::write_heights(&file, (60, 40), CORNER, 0.1, |x, _| match x < 20 {
        true => f32::NAN,
        false => x as f32 * 0.01,
    });
    for (drain, why) in [
        ((70.0, 5.0), "a drain lies outside the layer"),
        ((-0.5, 5.0), "a drain lies outside the layer"),
        ((f64::NAN, 5.0), "a drain lies outside the layer"),
        ((5.0, 5.0), "a drain lies where there are no heights"),
    ] {
        let error = water(&file, None, &[drain]).err().unwrap().to_string();
        assert!(error.contains(why), "{drain:?}: {error}");
    }
}

#[test]
fn the_edge_of_a_slab_is_told_from_ground_that_rises_gently() {
    let (_folder, at) = folder();
    let file = at("paved.tif");
    // Level but for half a percent, with a slab 3 m wide that lies 3 cm lower, its edges blurred over 10 cm, and a dish 40 cm deep, which rises 6 cm
    // within the width of an edge too, and goes on rising.
    test_files::write_heights(&file, (500, 200), CORNER, 0.05, |x, y| {
        let (east, south) = (x as f64 * 0.05, y as f64 * 0.05);
        let inside = (1.5 - (east - 6.0).abs()).min(1.5 - (south - 5.0).abs());
        let slab = 0.03 * (inside / 0.1).clamp(0.0, 1.0);
        let dish = 0.4 * (1.0 - (east - 17.0).hypot(south - 5.0).powi(2) / 4.0).max(0.0);
        (0.005 * east - slab - dish + noise(x, y)) as f32
    });
    let water = water(&file, None, &[]).unwrap();
    let near = |east: f64| {
        let is_near = |pond: &&Pond| (pond.deepest.0 - CORNER.0 - east).abs() < 2.0;
        (water.ponds().iter().find(is_near)).unwrap_or_else(|| panic!("{:?}", water.ponds()))
    };
    match near(6.0).held_by {
        Some(Holding::Step(step)) => assert!((0.022..0.035).contains(&step), "{step}"),
        other => panic!("{other:?}"),
    }
    match near(17.0).held_by {
        Some(Holding::Rise(rise)) => assert!((0.07..0.17).contains(&rise), "{rise}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_pond_at_the_edge_of_the_survey_or_under_a_tree_is_not_seen_and_nothing_is_said_to_hold_it() {
    let (_folder, at) = folder();
    let (file, marks) = (at("ground.tif"), at("kinds.tif"));
    // Three dishes: at the edge of the file, beside ground without data, and well inside, where the marks place a tree or a building.
    let dish = |x: usize, y: usize, middle: (f64, f64)| {
        let away = (x as f64 - middle.0).hypot(y as f64 - middle.1) * 0.1;
        0.2 * (1.0 - away).max(0.0)
    };
    test_files::write_heights(&file, (300, 200), CORNER, 0.1, |x, y| {
        if x > 200 && y < 60 {
            return f32::NAN;
        }
        let dishes = dish(x, y, (12.0, 100.0)) + dish(x, y, (250.0, 72.0));
        (0.002 * x as f64 - dishes - dish(x, y, (120.0, 100.0))) as f32
    });
    let mark = |mark: f32| {
        test_files::write_heights(&marks, (300, 200), CORNER, 0.1, |x, y| {
            let is_there = (105..135).contains(&x) && (85..115).contains(&y);
            if is_there { mark } else { 0.0 }
        });
    };
    let at_column = |water: &StandingWater, column: f64| {
        let is_there = |pond: &&Pond| (pond.deepest.0 - CORNER.0 - column * 0.1).abs() < 1.0;
        water.ponds().iter().find(is_there).cloned().unwrap()
    };
    let bare = water(&file, None, &[]).unwrap();
    for column in [12.0, 250.0] {
        let pond = at_column(&bare, column);
        // It reaches a little farther than the 2 m that count as the edge.
        assert!(pond.unseen > 0.8, "{column}: {}", pond.unseen);
        assert_eq!(pond.held_by, None, "{column}");
    }
    let inside = at_column(&bare, 120.0);
    assert_eq!(inside.unseen, 0.0);
    assert!(inside.held_by.is_some());
    assert_eq!(inside.place, PondPlace::Ground);

    // A building there keeps its heights, so the dish is one in its roof.
    mark(2.0);
    let other = Raster::open(&marks).unwrap();
    let marked = water(&file, Some(Standing::Marked(&other)), &[]).unwrap();
    let roof = at_column(&marked, 120.0);
    assert_eq!((roof.place, roof.depth), (PondPlace::Roof, inside.depth));
    drop(other);
    // A tree goes, and the ground under it is guessed from that around: no dish is known there.
    mark(1.0);
    let other = Raster::open(&marks).unwrap();
    let marked = water(&file, Some(Standing::Marked(&other)), &[]).unwrap();
    assert_eq!(marked.ponds().len(), bare.ponds().len() - 1);
}

#[test]
fn water_near_a_wall_stands_against_the_building() {
    let (_folder, at) = folder();
    let (file, marks) = (at("ground.tif"), at("kinds.tif"));
    // A building 5 m wide, and a dish that ends 40 cm from its wall, or 80 cm.
    for (gap, place) in [(4, PondPlace::AgainstBuilding), (8, PondPlace::Ground)] {
        let is_house = |x: usize, y: usize| (100..150).contains(&x) && (75..125).contains(&y);
        test_files::write_heights(&file, (300, 200), CORNER, 0.1, |x, y| {
            let away = (x as f64 - (150 + gap + 10) as f64).hypot(y as f64 - 100.0) * 0.1;
            let house = if is_house(x, y) { 3.0 } else { 0.0 };
            (0.001 * x as f64 + house - 0.2 * (1.0 - away).max(0.0)) as f32
        });
        test_files::write_heights(&marks, (300, 200), CORNER, 0.1, |x, y| {
            if is_house(x, y) { 2.0 } else { 0.0 }
        });
        let marks = Raster::open(&marks).unwrap();
        let water = water(&file, Some(Standing::Marked(&marks)), &[]).unwrap();
        only(&water, place);
    }
}

#[test]
fn a_slope_without_hollows_has_no_pond_and_no_file_is_written() {
    let (_folder, at) = folder();
    let file = at("slope.tif");
    test_files::write_heights(&file, (120, 80), CORNER, 0.1, |x, _| x as f32 * 0.01);
    // Nothing stands on it either.
    let water = water(&file, FOUND, &[]).unwrap();
    assert_eq!((water.ponds(), water.smaller()), (&[][..], 0));
    let result = at("ponds.gpkg");
    let error = water.write(&result, &[], false, &mut go_on).unwrap_err();
    assert!(
        error.to_string().contains("there is no pond to write"),
        "{error}"
    );
    assert!(!result.exists());
}

#[test]
fn ponds_are_written_as_polygons_with_their_numbers() {
    let (_folder, at) = folder();
    let file = at("yard.tif");
    yard::write(&file, 1.0);
    let water = water(&file, FOUND, &[]).unwrap();
    for name in ["ponds.gpkg", "ponds.geojson", "ponds.shp"] {
        let result = at(name);
        water.write(&result, &[], false, &mut go_on).unwrap();
        let dataset = gdal::Dataset::open(&result).unwrap();
        let mut layer = dataset.layer(0).unwrap();
        let columns: Vec<String> = layer.defn().fields().map(|field| field.name()).collect();
        let wanted: Vec<&str> = POND_COLUMNS.to_vec();
        let columns: Vec<&str> = (columns.iter().map(String::as_str))
            .filter(|name| wanted.contains(name))
            .collect();
        assert_eq!(columns, wanted, "{name}");
        let mut found = 0;
        for feature in layer.features() {
            let number = |column: &str| {
                let index = feature.field_index(column).unwrap();
                feature.field_as_double(index).unwrap().unwrap()
            };
            let text = |column: &str| {
                let index = feature.field_index(column).unwrap();
                feature.field_as_string(index).unwrap().unwrap()
            };
            let pond = &water.ponds()[number("number") as usize - 1];
            assert_eq!(text("place"), pond.place.name(), "{name}");
            assert!((number("depth") - pond.depth).abs() < 1e-6, "{name}");
            assert!((number("volume") - pond.volume).abs() < 1e-6, "{name}");
            assert_eq!(text("held_by"), pond.held_by.unwrap().name(), "{name}");
            if name != "ponds.geojson" {
                // That is in degrees. The areas of the pond are on the ground, where the map is up to 0.04 % off.
                let area = feature.geometry().unwrap().area();
                assert!((area / pond.area - 1.0).abs() < 1e-3, "{name}: {area}");
            }
            found += 1;
        }
        assert_eq!(found, water.ponds().len(), "{name}");
    }
    let error = water.write(&file, &[], true, &mut go_on).unwrap_err();
    assert!(error.to_string().starts_with("cannot write"), "{error}");
}

#[test]
fn a_pond_whose_cause_is_not_known_has_none_in_the_file() {
    let (_folder, at) = folder();
    let (file, result) = (at("edge.tif"), at("ponds.gpkg"));
    test_files::write_heights(&file, (60, 60), CORNER, 0.05, |x, y| {
        let is_low = (20..40).contains(&x) && (20..40).contains(&y);
        if is_low { 0.0 } else { 0.5 }
    });
    let water = water(&file, None, &[]).unwrap();
    assert_eq!(water.ponds()[0].held_by, None);
    water.write(&result, &[], false, &mut go_on).unwrap();
    let dataset = gdal::Dataset::open(&result).unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let feature = layer.features().next().unwrap();
    let index = feature.field_index("held_by").unwrap();
    assert_eq!(feature.field_as_string(index).unwrap(), None);
}

#[test]
fn stopping_and_wrong_sizes_leave_nothing_behind() {
    let (_folder, at) = folder();
    let file = at("yard.tif");
    yard::write(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let count = || fs::read_dir(file.parent().unwrap()).unwrap().count();
    // At each of its steps.
    for stop_at in [0.0, 0.2, 0.4, 0.6, 0.9] {
        let stop = &mut |done: f64| match done >= stop_at {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        };
        let error = RainSurface::new(&surface, 1, FOUND, stop).err().unwrap();
        assert!(error.is_cancelled(), "{stop_at}: {error}");
    }
    let rain = RainSurface::new(&surface, 1, FOUND, &mut go_on).unwrap();
    for stop_at in [0.0, 0.5, 0.8] {
        let stop = &mut |done: f64| match done >= stop_at {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        };
        let error = rain.standing_water(&[], SmallPonds::default(), stop);
        assert!(error.err().unwrap().is_cancelled(), "{stop_at}");
    }
    for (depth, area) in [(-1.0, 0.0), (f64::NAN, 0.0), (0.0, f64::INFINITY)] {
        let error = rain.standing_water(&[], SmallPonds { depth, area }, &mut go_on);
        let error = error.err().unwrap().to_string();
        assert!(error.contains("0 or more"), "{error}");
    }
    assert_eq!(count(), 1);
}

/// Two basins with upright sides in ground that falls 1 % to the west, on pixels of 10 cm: one of 2 x 2 m and 10 cm deep, and 10 m west of it, where
/// its water runs over to, one of 4 x 4 m and 30 cm deep.
fn basins(file: &Path, per_metre: f32) {
    test_files::write_heights(file, (300, 100), CORNER, 0.1, |x, y| {
        let within = |left: usize, top: usize, side: usize| {
            (left..left + side).contains(&x) && (top..top + side).contains(&y)
        };
        let height = match () {
            () if within(200, 40, 20) => 0.2 - 0.1,
            () if within(40, 30, 40) => 0.04 - 0.3,
            () => x as f32 * 0.001,
        };
        height * per_metre
    });
}

fn rain(millimetres: f64, soaks: f64) -> Rain {
    Rain {
        depth: millimetres / 1000.0,
        soaks,
    }
}

fn near(value: f64, wanted: f64, part: f64) {
    assert!(
        (value - wanted).abs() <= wanted * part,
        "{value} for {wanted}"
    );
}

#[test]
fn rain_fills_the_small_pond_first_and_runs_over_into_the_next() {
    let (_folder, at) = folder();
    let file = at("basins.tif");
    for per_metre in [1.0, 1.0 / 0.3048] {
        basins(&file, per_metre as f32);
        if per_metre != 1.0 {
            test_files::measure_in_feet(&file);
        }
        let surface = Raster::open(&file).unwrap();
        let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
        let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
        assert_eq!(water.ponds().len(), 2);
        let runoff = ground.runoff(&water, &mut go_on).unwrap();
        // Each gets the rain of the strip east of it, with a pixel more on each side, which falls into it too. The small one holds 0.396 m3.
        let (small, both) = (2.2 * 10.1, 4.2 * 26.1);
        let after = runoff.after(rain(10.0, 0.0)).unwrap();
        near(after.ponds[1].volume, small * 0.01, 0.002);
        near(after.ponds[1].depth / per_metre, small * 0.01 / 4.0, 0.002);
        near(after.ponds[1].area, 4.0, 0.001);
        let large = (both - small) * 0.01;
        near(after.ponds[0].volume, large, 0.002);
        near(after.ponds[0].depth / per_metre, large / 16.0, 0.01);
        near(after.ponds[0].share, large / water.ponds()[0].volume, 0.01);
        near(after.fell, 30.0 * 10.0 * 0.01, 0.001);
        // Three times as much fills it, and what is too much gets to the large one.
        let after = runoff.after(rain(30.0, 0.0)).unwrap();
        assert_eq!(after.ponds[1].share, 1.0);
        near(after.ponds[1].volume, water.ponds()[1].volume, 1e-5);
        near(
            after.ponds[0].volume,
            both * 0.03 - after.ponds[1].volume,
            0.002,
        );
        for depth in [0.0, 10.0, 30.0, 500.0] {
            let after = runoff.after(rain(depth, 0.0)).unwrap();
            let all = after.soaked + after.left + after.stands + after.elsewhere;
            assert!((all - after.fell).abs() <= 1e-9 * after.fell, "{after:?}");
        }
        assert!(after_all(&runoff).iter().all(|pond| pond.share == 1.0));
    }
}

fn after_all(runoff: &geotiffy_core::Runoff) -> Vec<geotiffy_core::RainedPond> {
    runoff.after(rain(1e5, 0.0)).unwrap().ponds
}

#[test]
fn a_picture_shows_the_water_of_any_rain_as_deep_as_it_is() {
    let (_folder, at) = folder();
    let file = at("basins.tif");
    basins(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    // How many cells of each pond are wet, and the deepest.
    let measure = |picture: &PondPicture, depths: &[f32]| {
        let mut ponds = [(0, 0.0_f64); 3];
        for (&pond, &depth) in picture.ponds.iter().zip(depths) {
            if !depth.is_nan() {
                let (count, deepest) = &mut ponds[pond as usize];
                *count += 1;
                *deepest = deepest.max(f64::from(depth));
            }
        }
        ponds
    };
    let every = ground
        .picture(&water, &runoff, None, 1000, &mut go_on)
        .unwrap();
    assert_eq!((every.width, every.height), (300, 100));
    let full = measure(&every, &every.when_full(&runoff));
    assert_eq!(full[0].0, 0);
    for pond in water.ponds() {
        let (count, deepest) = full[pond.number as usize];
        // Areas are those on the ground, which UTM draws 0.08 % smaller here.
        near(f64::from(count) * 0.01, pond.area, 0.001);
        near(deepest, pond.depth, 1e-5);
    }
    for depth in [0.0, 2.0, 10.0, 30.0] {
        let after = runoff.after(rain(depth, 0.0)).unwrap();
        let shown = measure(&every, &every.after(&after));
        assert_eq!(shown[0].0, 0);
        for (pond, &(count, deepest)) in after.ponds.iter().zip(&shown[1..]) {
            near(f64::from(count) * 0.01, pond.area, 0.001);
            near(deepest, pond.depth, 1e-5);
        }
    }

    // A quarter as many cells along each side, each with what its middle has.
    let coarse = ground
        .picture(&water, &runoff, None, 75, &mut go_on)
        .unwrap();
    assert_eq!((coarse.width, coarse.height), (75, 25));
    for (index, &pond) in coarse.ponds.iter().enumerate() {
        let (x, y) = (index % 75 * 4 + 2, index / 75 * 4 + 2);
        assert_eq!(pond, every.ponds[y * 300 + x]);
        assert_eq!(coarse.heights[index], every.heights[y * 300 + x]);
    }
    near(coarse.transform[1], 0.4, 1e-9);

    // The west of the survey, where the large one lies. What lies so near to the edge is not seen.
    let part = Window {
        x: 30,
        y: 10,
        width: 60,
        height: 80,
    };
    let west = (ground.picture(&water, &runoff, Some(part), 1000, &mut go_on)).unwrap();
    assert_eq!((west.width, west.height), (60, 80));
    near(west.transform[0], CORNER.0 + 3.0, 1e-12);
    near(west.transform[3], CORNER.1 - 1.0, 1e-12);
    let shown = measure(&west, &west.when_full(&runoff));
    assert_eq!((shown[1], shown[2].0), (full[1], 0));
    assert!(west.unseen[5 * 60 + 30] && !west.unseen[40 * 60 + 30]);

    let outside = Window { x: 290, ..part };
    let error = ground.picture(&water, &runoff, Some(outside), 1000, &mut go_on);
    assert!(
        error
            .unwrap_err()
            .to_string()
            .contains("does not lie in the survey")
    );
}

#[test]
fn a_picture_over_tiles_shows_a_pond_whole_and_none_that_is_not_in_the_list() {
    let (_folder, at) = folder();
    let file = at("long.tif");
    // A basin of 3 x 2 m over the edge of a tile, which is at column 1024, and one of 1 x 1 m east of it.
    let is_within = |x: usize, y: usize, left: usize, size: (usize, usize)| {
        (left..left + size.0).contains(&x) && (20..20 + size.1).contains(&y)
    };
    test_files::write_heights(&file, (1200, 60), CORNER, 0.1, |x, y| {
        let deep = is_within(x, y, 1010, (30, 20)) || is_within(x, y, 1100, (10, 10));
        x as f32 * 0.001 - if deep { 0.3 } else { 0.0 }
    });
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let small = SmallPonds {
        depth: 0.02,
        area: 3.0,
    };
    let water = ground.standing_water(&[], small, &mut go_on).unwrap();
    assert_eq!((water.ponds().len(), water.smaller()), (1, 1));
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    let picture = (ground.picture(&water, &runoff, None, 2000, &mut go_on)).unwrap();
    for (index, depth) in picture.when_full(&runoff).into_iter().enumerate() {
        let (x, y) = (index % 1200, index / 1200);
        let is_wet = is_within(x, y, 1010, (30, 20));
        assert_eq!(!depth.is_nan(), is_wet, "{x}, {y}: {depth}");
    }
}

#[test]
fn a_survey_is_not_kept_open_between_questions() {
    let (_folder, at) = folder();
    let (file, moved) = (at("basins.tif"), at("moved.tif"));
    basins(&file, 1.0);
    let ground = RainSurface::new(&Raster::open(&file).unwrap(), 1, None, &mut go_on).unwrap();
    let small = SmallPonds::default();
    let water = ground.standing_water(&[], small, &mut go_on).unwrap();
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    // Windows lets nobody move a file that is open.
    fs::rename(&file, &moved).unwrap();
    assert!(ground.standing_water(&[], small, &mut go_on).is_err());
    fs::rename(&moved, &file).unwrap();
    assert!(
        ground
            .picture(&water, &runoff, None, 100, &mut go_on)
            .is_ok()
    );
}

#[test]
fn a_drain_in_a_pond_takes_the_rain_that_would_stand_there() {
    let (_folder, at) = folder();
    let file = at("basins.tif");
    basins(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let small = SmallPonds::default();
    // In the large one.
    let water = (ground.standing_water(&[(60.5, 50.5)], small, &mut go_on)).unwrap();
    assert_eq!(water.ponds().len(), 1);
    let after = (ground
        .runoff(&water, &mut go_on)
        .unwrap()
        .after(rain(10.0, 0.0)))
    .unwrap();
    let small = 2.2 * 10.1 * 0.01;
    near(after.ponds[0].volume, small, 0.002);
    near(after.left, 3.0 - small, 0.002);
}

#[test]
fn rain_soaks_into_what_is_green_and_never_into_a_roof() {
    let (_folder, at) = folder();
    let (file, kinds, picture, soft) = (
        at("basins.tif"),
        at("kinds.tif"),
        at("picture.tif"),
        at("soft.tif"),
    );
    basins(&file, 1.0);
    // The eastern half is green in a picture with finer pixels that begins 10 m west of the survey: grass, and a dark green roof of 10 x 5 m in it. What is
    // hidden is not seen.
    let corner = (CORNER.0 - 10.0, CORNER.1);
    let transform = [corner.0, 0.05, 0.0, corner.1, 0.0, -0.05];
    test_files::write_rgba(&picture, (800, 200), transform, 32631, |x, _| match x {
        0..100 => [0, 255, 0, 0],
        100..500 => [150, 150, 145, 255],
        _ => [60, 90, 40, 255],
    });
    test_files::write_heights(&kinds, (300, 100), CORNER, 0.1, |x, y| {
        match x >= 200 && y < 50 {
            true => 2.0,
            false => 0.0,
        }
    });
    let picture = Raster::open(&picture).unwrap();
    write_soft_ground(&picture, GREEN, &soft, false, &mut go_on).unwrap();
    let marks = Raster::open(&soft).unwrap();
    let values = marks
        .read(
            1,
            Window {
                x: 0,
                y: 0,
                width: 160,
                height: 1,
            },
            160,
            1,
        )
        .unwrap();
    let counts = [255.0, 0.0, 1.0].map(|mark| values.iter().filter(|&&it| it == mark).count());
    assert_eq!(counts, [20, 80, 60]);

    let surface = Raster::open(&file).unwrap();
    let kinds = Raster::open(&kinds).unwrap();
    for (standing, green) in [
        (None, 15.0 * 10.0),
        (Some(Standing::Marked(&kinds)), 15.0 * 10.0 - 50.0),
    ] {
        let ground = RainSurface::new(&surface, 1, standing, &mut go_on).unwrap();
        let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
        let mut runoff = ground.runoff(&water, &mut go_on).unwrap();
        // Nothing is soft before it is said.
        assert_eq!(runoff.after(rain(10.0, 1.0)).unwrap().soaked, 0.0);
        for soft in [Soft::Green(&picture, GREEN), Soft::Marked(&marks)] {
            (ground.soften(&water, &mut runoff, soft, &mut go_on)).unwrap();
            let after = runoff.after(rain(10.0, 0.4)).unwrap();
            near(after.soaked, green * 0.01 * 0.4, 0.001);
            let all = after.soaked + after.left + after.stands + after.elsewhere;
            assert!((all - after.fell).abs() <= 1e-9 * after.fell, "{after:?}");
        }
    }
    // Heights are no picture.
    let error = write_soft_ground(&surface, GREEN, &at("no.tif"), false, &mut go_on).unwrap_err();
    assert!(error.to_string().contains("told by colour"), "{error}");
    assert!(!at("no.tif").exists());
}

#[test]
fn the_water_of_some_rain_is_drawn_up_to_where_it_stands() {
    let (_folder, at) = folder();
    let file = at("bowls.tif");
    // A bowl 60 cm deep, with a ridge across it that parts its water until it stands over the ridge.
    test_files::write_heights(&file, (200, 100), CORNER, 0.1, |x, y| {
        let bowl = |middle: f64, deep: f64| {
            let away = (x as f64 - middle).hypot(y as f64 - 50.0) * 0.1;
            deep * (1.0 - away / 3.0).max(0.0)
        };
        let ridge = if (59..=60).contains(&x) { 0.35 } else { 0.0 };
        (0.001 * x as f64 - bowl(60.0, 0.6) + ridge) as f32
    });
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
    assert_eq!(water.ponds().len(), 1);
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    for (depth, bodies) in [(0.0, 0), (5.0, 2), (200.0, 1)] {
        let after = runoff.after(rain(depth, 0.0)).unwrap();
        let result = at(&format!("water-{depth}.gpkg"));
        let of = (&ground, &water, &after);
        let drawn = runoff.write(of, &result, &[], false, &mut go_on).unwrap();
        assert_eq!((drawn, result.exists()), (bodies, bodies > 0), "{depth}");
        if bodies == 0 {
            continue;
        }
        let dataset = gdal::Dataset::open(&result).unwrap();
        let mut layer = dataset.layer(0).unwrap();
        let columns: Vec<String> = layer.defn().fields().map(|field| field.name()).collect();
        let wanted: Vec<&str> = (RAINED_COLUMNS.iter().chain(&CHECK_COLUMNS))
            .copied()
            .collect();
        assert_eq!(columns, wanted);
        let (mut areas, mut volumes) = (0.0, 0.0);
        for feature in layer.features() {
            let number = |column: &str| {
                let index = feature.field_index(column).unwrap();
                feature.field_as_double(index).unwrap().unwrap()
            };
            assert_eq!(number("number"), 1.0);
            near(number("share"), after.ponds[0].share, 1e-9);
            near(feature.geometry().unwrap().area(), number("area"), 0.03);
            areas += number("area");
            volumes += number("volume");
        }
        near(areas, after.ponds[0].area, 1e-9);
        near(volumes, after.ponds[0].volume, 1e-9);
    }
    // A pond has to be 50 cm deep now, and so has what is drawn.
    let small = SmallPonds {
        depth: 0.5,
        ..SmallPonds::default()
    };
    let deep = (ground.standing_water(&[], small, &mut go_on)).unwrap();
    assert_eq!(deep.ponds().len(), 1);
    let after = runoff.after(rain(5.0, 0.0)).unwrap();
    let of = (&ground, &deep, &after);
    let drawn = runoff.write(of, &at("none.gpkg"), &[], false, &mut go_on);
    assert_eq!(drawn.unwrap(), 0);
    // All of it under water is what the full pond covers.
    let (full, pond) = (after_all(&runoff)[0], &water.ponds()[0]);
    near(full.area, pond.area, 1e-9);
    near(full.depth, pond.depth, 1e-6);
}

#[test]
fn rain_that_cannot_be_is_refused_and_the_work_can_be_stopped() {
    let (_folder, at) = folder();
    let file = at("basins.tif");
    basins(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    for (wrong, why) in [
        (rain(-1.0, 0.0), "0 or more"),
        (rain(f64::NAN, 0.0), "0 or more"),
        (rain(1.0, 1.1), "0 to 100 %"),
        (rain(1.0, f64::NAN), "0 to 100 %"),
    ] {
        let error = runoff.after(wrong).unwrap_err().to_string();
        assert!(error.contains(why), "{wrong:?}: {error}");
    }
    for stop_at in [0.0, 0.5, 1.0] {
        let stop = &mut |done: f64| match done >= stop_at {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        };
        assert!(
            ground.runoff(&water, stop).err().unwrap().is_cancelled(),
            "{stop_at}"
        );
    }
}

#[test]
fn the_trees_and_buildings_that_were_found_can_be_written_and_given_back() {
    let (_folder, at) = folder();
    let (file, kinds) = (at("yard.tif"), at("kinds.tif"));
    yard::write(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let found = RainSurface::new(&surface, 1, FOUND, &mut go_on).unwrap();
    found.write_kinds(&kinds, false).unwrap();
    let error = found.write_kinds(&kinds, false).unwrap_err().to_string();
    assert!(error.contains("kinds.tif"), "{error}");
    let marks = Raster::open(&kinds).unwrap();
    let marked = Standing::Marked(&marks);
    let again = RainSurface::new(&surface, 1, Some(marked), &mut go_on).unwrap();
    let ponds = |surface: &RainSurface| {
        let water = surface.standing_water(&[], SmallPonds::default(), &mut go_on);
        water.unwrap().ponds().to_vec()
    };
    assert_eq!(ponds(&found).len(), 2);
    assert_eq!(ponds(&found), ponds(&again));
}

fn checks_of(file: &Path, survey: &Raster) -> Result<Vec<PondCheck>> {
    let layer = Features::open(file, &mut go_on)?;
    read_pond_checks(&layer, survey.info().crs.as_ref())
}

#[test]
fn what_was_seen_at_a_pond_is_written_with_it_and_found_again_at_its_place() {
    let (_folder, at) = folder();
    let file = at("basins.tif");
    basins(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    // Of the small one, which is the second.
    let seen = PondCheck {
        place: water.ponds()[1].deepest,
        state: PondState::Confirmed,
        measured: Some(0.04),
        on_path: true,
        note: " by the <b>door</b> ".into(),
    };
    let checks = [None, Some(seen.clone())];
    // In metres and, as GeoJSON, in degrees; full, and after rain that leaves both partly empty.
    for name in ["full.gpkg", "full.geojson", "full.shp", "rained.gpkg"] {
        let result = at(name);
        match name == "rained.gpkg" {
            false => (water.write_checked(&result, &[], false, &checks, &mut go_on)).unwrap(),
            true => {
                let after = runoff.after(rain(10.0, 0.0)).unwrap();
                let of = (&ground, &water, &after);
                let drawn = runoff.write_checked(of, &result, &[], false, &checks, &mut go_on);
                assert_eq!(drawn.unwrap(), 2);
            }
        }
        let read = checks_of(&result, &surface).unwrap();
        assert_eq!(read.len(), 1, "{name}");
        let wanted = PondCheck {
            place: read[0].place,
            note: "by the <b>door</b>".into(),
            ..seen.clone()
        };
        assert_eq!(read[0], wanted, "{name}");
        // The place is another one, inside the same pond.
        let ponds = ground.ponds_at(&water, &runoff, &[read[0].place, seen.place]);
        assert_eq!(ponds.unwrap(), [Some(1), Some(1)], "{name}");
    }
    // A layer without anything seen has the columns, and no check.
    let plain = at("plain.gpkg");
    water.write(&plain, &[], false, &mut go_on).unwrap();
    assert_eq!(checks_of(&plain, &surface).unwrap(), []);
    // Beside the water, on the rim and outside the survey, there is no pond.
    let (x, y) = seen.place;
    let places = [(x + 3.0, y), (x - 5.0, y), (x, y + 500.0), (f64::NAN, y)];
    let ponds = ground.ponds_at(&water, &runoff, &places).unwrap();
    assert_eq!(ponds, [None; 4]);
    // In the other one.
    let large = water.ponds()[0].deepest;
    let ponds = ground.ponds_at(&water, &runoff, &[(large.0 + 1.0, large.1 - 1.0)]);
    assert_eq!(ponds.unwrap(), [Some(0)]);
}

#[test]
fn a_check_stays_where_it_was_made_when_a_drain_takes_its_pond_away() {
    let (_folder, at) = folder();
    let file = at("basins.tif");
    basins(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let before = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
    let place = before.ponds()[1].deepest;
    // A drain in the small basin, whose pixels start 200 from the left and 40 from the top.
    let drained = ground.standing_water(&[(210.5, 50.5)], SmallPonds::default(), &mut go_on);
    let drained = drained.unwrap();
    assert_eq!(drained.ponds().len(), 1);
    let runoff = ground.runoff(&drained, &mut go_on).unwrap();
    let ponds = ground.ponds_at(&drained, &runoff, &[place, drained.ponds()[0].deepest]);
    assert_eq!(ponds.unwrap(), [None, Some(0)]);
}

#[test]
fn a_state_that_is_none_of_the_three_is_named_and_capitals_do_not_count() {
    let (_folder, at) = folder();
    let file = at("basins.tif");
    basins(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let square = |state: &str| {
        let (x, y) = (CORNER.0 + 5.0, CORNER.1 - 5.0);
        format!(
            r#"{{"type":"FeatureCollection","crs":{{"type":"name","properties":{{"name":"EPSG:32631"}}}},"features":[
            {{"type":"Feature","properties":{{"state":"{state}","measured":"0.05"}},"geometry":{{"type":"Polygon","coordinates":
            [[[{x},{y}],[{0},{y}],[{0},{1}],[{x},{1}],[{x},{y}]]]}}}}]}}"#,
            x + 2.0,
            y - 2.0
        )
    };
    let typed = at("typed.geojson");
    fs::write(&typed, square(" Not There ")).unwrap();
    let read = checks_of(&typed, &surface).unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(
        (read[0].state, read[0].measured),
        (PondState::NotThere, Some(0.05))
    );
    assert!(
        away(read[0].place, (60, 60), 0.1) < 1.0,
        "{:?}",
        read[0].place
    );
    fs::write(&typed, square("maybe")).unwrap();
    let error = checks_of(&typed, &surface).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("the state \"maybe\" of feature 1"),
        "{error}"
    );
}

#[test]
fn the_report_tells_each_pond_with_what_was_seen_and_leaves_out_of_the_sums_what_is_not_there() {
    let (_folder, at) = folder();
    let file = at("basins.tif");
    basins(&file, 1.0);
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    // The large one is not there, and the small one is on a path.
    let checks = [
        Some(PondCheck {
            state: PondState::NotThere,
            note: "a drain under the gravel".into(),
            ..PondCheck::default()
        }),
        Some(PondCheck {
            state: PondState::Confirmed,
            measured: Some(0.04),
            on_path: true,
            note: "by the <b>door</b>".into(),
            ..PondCheck::default()
        }),
    ];
    let asked = PondReport {
        checks: &checks,
        lost: 2,
        drains: 1,
        ..PondReport::default()
    };
    let report = (ground.pond_report(&water, &runoff, &asked, &mut go_on)).unwrap();
    assert_eq!(report.title, "Standing water: basins.tif");
    let html = report.html().unwrap();
    // The small basin holds 2 x 2 x 0.1 m.
    for part in [
        "1 pond with 396 L of water",
        "no study of its drainage",
        "Every low spot is shown full",
        "Water leaves at 1 place that was set by hand.",
        "less deep than 2 cm or smaller than 0.25 m²",
        "<h2>On the ground (1)</h2>",
        "<td>confirmed, on a path</td>",
        "<td>4.0 cm</td>",
        "by the &lt;b&gt;door&lt;/b&gt;",
        "<h2>Places for ice</h2>",
        "4.0 cm, measured on site",
        "<h2>Looked for on site, and not there</h2>",
        "a drain under the gravel",
        "2 places that were looked at on site hold no pond of this survey",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }
    // Nothing says where the survey lies on the computer, and nothing is run.
    let folder = file.parent().unwrap().to_string_lossy().into_owned();
    assert!(!html.contains(&folder) && !html.contains("<script"));
    assert!(!html.contains("Not seen from above") && !html.contains("Full"));
    // The map has water in the small basin, whose number it bears, and none in the large one.
    let figure = report.blocks.iter().find_map(|block| match block {
        Block::Figure(figure) => Some(figure),
        _ => None,
    });
    let figure = figure.unwrap();
    assert_eq!((figure.picture.width, figure.picture.height), (300, 100));
    let pixel = |x: usize, y: usize| {
        let at = (y * 300 + x) * 4;
        <[u8; 4]>::try_from(&figure.picture.rgba[at..at + 4]).unwrap()
    };
    let [red, _, blue, opacity] = pixel(210, 50);
    assert!(blue > red + 60 && opacity == 255, "{:?}", pixel(210, 50));
    let [red, _, blue, _] = pixel(60, 50);
    assert!(blue.abs_diff(red) < 10, "{:?}", pixel(60, 50));
    assert_eq!(figure.labels.len(), 1);
    assert_eq!(figure.labels[0].0, "2");
    assert_eq!(figure.dots.len(), 1);
    let (x, y) = figure.dots[0].place;
    assert!(
        (200.0..220.0).contains(&x) && (40.0..60.0).contains(&y),
        "{x}, {y}"
    );

    // After rain, in the units of the United States.
    let after = runoff.after(rain(10.0, 0.0)).unwrap();
    let asked = PondReport {
        after: Some(&after),
        units: Some(Measures::Us),
        ..PondReport::default()
    };
    let report = (ground.pond_report(&water, &runoff, &asked, &mut go_on)).unwrap();
    let html = report.html().unwrap();
    for part in [
        "After 0.39 in of rain, all at once: ",
        " gal fell, ",
        "<h2>On the ground (2)</h2>",
        "<th>Full</th>",
        "less deep than 0.79 in or smaller than 2.69 ft²",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }
    assert!(!html.contains("Places for ice") && !html.contains("not there"));
    let result = at("ponds.html");
    report.save(&result, &[&file], false).unwrap();
    assert!(
        fs::read_to_string(&result)
            .unwrap()
            .starts_with("<!DOCTYPE html>")
    );
}

#[test]
fn the_report_of_a_slope_says_that_no_place_holds_water_and_of_a_wood_what_nobody_has_seen() {
    let (_folder, at) = folder();
    let file = at("slope.tif");
    test_files::write_heights(&file, (120, 80), CORNER, 0.1, |x, _| x as f32 * 0.01);
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    let report = ground.pond_report(&water, &runoff, &PondReport::default(), &mut go_on);
    let report = report.unwrap();
    assert!(report.blocks.iter().all(|it| matches!(it, Block::Text(_))));
    assert!(report.html().unwrap().contains("no place holds water"));

    // A hollow at the edge of a survey, where its heights are weak.
    let file = at("edge.tif");
    test_files::write_heights(&file, (200, 100), CORNER, 0.1, |x, y| {
        let away = (x as f64 - 8.0).hypot(y as f64 - 50.0) * 0.1;
        (0.002 * x as f64 - 0.3 * (1.0 - away / 1.5).max(0.0)) as f32
    });
    let surface = Raster::open(&file).unwrap();
    let ground = RainSurface::new(&surface, 1, None, &mut go_on).unwrap();
    let water = (ground.standing_water(&[], SmallPonds::default(), &mut go_on)).unwrap();
    assert_eq!(water.ponds().len(), 1);
    assert!(water.ponds()[0].unseen > 0.5);
    let runoff = ground.runoff(&water, &mut go_on).unwrap();
    let report = ground.pond_report(&water, &runoff, &PondReport::default(), &mut go_on);
    let html = report.unwrap().html().unwrap();
    for part in [
        "<h2>Not seen from above</h2>",
        "1 of the 1 lies mostly under trees or at the edge of the survey, with 100 % of the water",
        "<td>mostly not</td>",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }
}

#[test]
fn a_large_surface_of_coarse_pixels_gets_larger_cells_and_an_answer() {
    let (_folder, at) = folder();
    // More pixels than there may be cells, and each pixel wider than a cell: a quarter more of one pixel is one pixel
    // again, and the cells have to grow all the same.
    let file = at("coarse.tif");
    test_files::write_empty(&file, (5100, 5000));
    test_files::place_in_utm(&file);
    let water = water(&file, None, &[]).unwrap();
    assert!(water.ponds().is_empty());
}
