//! Every place where water stands after rain.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::vector::LayerAccess;
use geotiffy_core::{
    GroundFilter, Holding, POND_COLUMNS, Pond, PondPlace, RainSurface, Raster, Result, SmallPonds,
    Standing, StandingWater,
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
    // Level but for half a percent, with a slab 3 m wide that lies 3 cm lower, its edges blurred over 10 cm, and a dish 20 cm deep, which rises 3 cm
    // within the width of an edge too, and goes on rising.
    test_files::write_heights(&file, (500, 200), CORNER, 0.05, |x, y| {
        let (east, south) = (x as f64 * 0.05, y as f64 * 0.05);
        let inside = (1.5 - (east - 6.0).abs()).min(1.5 - (south - 5.0).abs());
        let slab = 0.03 * (inside / 0.1).clamp(0.0, 1.0);
        let dish = 0.2 * (1.0 - (east - 17.0).hypot(south - 5.0).powi(2) / 4.0).max(0.0);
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
        Some(Holding::Rise(rise)) => assert!((0.04..0.09).contains(&rise), "{rise}"),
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
