//! Values at points, and a surface checked against points whose heights were surveyed.

use std::fmt::Write as _;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::Dataset;
use geotiffy_core::{
    Crs, Features, Hint, PlacedRaster, Raster, SurveyCheck, SurveyedPoints, geoid_height,
};
use tempfile::TempDir;
use test_files::GROUND_CORNER;

const UTM_31: u32 = 32631;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn utm() -> Crs {
    Crs::from_epsg(UTM_31).unwrap()
}

/// The ground of the test files, 300 by 300 pixels of 1 m from [`GROUND_CORNER`].
fn ground(folder: &TempDir) -> PathBuf {
    let path = folder.path().join("ground.tif");
    test_files::write_ground(&path, GROUND_CORNER, 1.0, (300, 300), (0.0, 0.0), |_, _| {
        0.0
    });
    path
}

fn placed(path: &Path) -> PlacedRaster {
    PlacedRaster::new(Raster::open(path).unwrap(), Some(&utm())).unwrap()
}

/// Places that follow no pattern, inside the square from `low` to `high` metres east and north of the corner's south-west.
fn scattered(count: usize, low: f64, high: f64) -> Vec<(f64, f64)> {
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        low + (seed >> 11) as f64 / (1_u64 << 53) as f64 * (high - low)
    };
    (0..count)
        .map(|_| (GROUND_CORNER.0 + next(), GROUND_CORNER.1 - next()))
        .collect()
}

/// A table of points with these heights, read as a file of them.
fn table(folder: &TempDir, places: &[(f64, f64)], height: impl Fn(usize) -> f64) -> Features {
    let mut text = String::from("name,x,y,z\n");
    for (index, (x, y)) in places.iter().enumerate() {
        writeln!(text, "P{index},{x},{y},{}", height(index)).unwrap();
    }
    let path = folder.path().join("points.csv");
    fs::write(&path, text).unwrap();
    Features::open_as(&path, None, None, &mut go_on).unwrap()
}

/// The surface checked against points that lie `difference` below it at each place.
fn check_with(count: usize, difference: impl Fn(usize, (f64, f64)) -> f64) -> SurveyCheck {
    let folder = tempfile::tempdir().unwrap();
    let surface = placed(&ground(&folder));
    let places = scattered(count, 20.0, 280.0);
    let heights = surface.sample(&places, 1, &mut go_on).unwrap().values;
    let features = table(&folder, &places, |index| {
        heights[index].unwrap() - difference(index, places[index])
    });
    let points = SurveyedPoints::of(&features, Some(&utm()), Some(&utm())).unwrap();
    surface.check(1, &points, &mut go_on).unwrap()
}

/// Small differences of a few centimetres that follow no pattern, as a good survey has.
fn noise(index: usize) -> f64 {
    ((index * 7919 % 113) as f64 / 113.0 - 0.5) * 0.06
}

#[test]
fn values_between_pixels_are_those_gdal_finds_between_their_middles() {
    let folder = tempfile::tempdir().unwrap();
    let path = ground(&folder);
    let places = scattered(2000, 1.0, 299.0);
    let ours = placed(&path).sample(&places, 1, &mut go_on).unwrap();
    let dataset = Dataset::open(&path).unwrap();
    let band = dataset.rasterband(1).unwrap();
    for (place, ours) in places.iter().zip(ours.values) {
        let (pixel, line) = (place.0 - GROUND_CORNER.0, GROUND_CORNER.1 - place.1);
        let (mut real, mut imaginary) = (0.0, 0.0);
        // SAFETY: the band belongs to the open dataset, and both values are written to locals.
        let result = unsafe {
            gdal_sys::GDALRasterInterpolateAtPoint(
                band.c_rasterband(),
                pixel,
                line,
                gdal_sys::GDALRIOResampleAlg::GRIORA_Bilinear,
                &mut real,
                &mut imaginary,
            )
        };
        assert_eq!(result, gdal_sys::CPLErr::CE_None);
        let ours = ours.unwrap();
        assert!(
            (ours - real).abs() < 1e-4,
            "{place:?}: {ours} and GDAL's {real}"
        );
    }
}

#[test]
fn whole_numbers_are_those_of_the_nearest_pixel_since_they_may_be_classes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("codes.tif");
    test_files::write_codes(&path, 64, 64);
    let raster = Raster::open(&path).unwrap();
    let crs = raster.info().crs.clone();
    let placed = PlacedRaster::new(raster, crs.as_ref()).unwrap();
    let corner = placed.extent();
    // The middle switches from 10 to 30 after column 32: places on either side, near the border.
    let at = |column: f64| (corner.west + column * 10.0, corner.north - 205.0);
    let found = placed
        .sample(&[at(32.9), at(33.1), at(0.2)], 1, &mut go_on)
        .unwrap();
    assert_eq!(found.values, [Some(10.0), Some(30.0), Some(10.0)]);
}

#[test]
fn a_place_without_data_has_no_value_and_a_neighbour_without_data_is_left_out() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("steps.tif");
    // Each column 10 higher than the one before.
    test_files::write_surface(&path, (8, 8), 1.0, |column, _| column as f32 * 10.0);
    test_files::make_holes(&path, &[(3, 3)]);
    let surface = placed(&path);
    let at = |x: f64, y: f64| (GROUND_CORNER.0 + x, GROUND_CORNER.1 - y);
    let places = [
        // Between the middles of columns 1 and 2: a quarter of the way.
        at(1.75, 1.5),
        // On the hole.
        at(3.5, 3.5),
        // Beside it: the pixels in row 2 count alone, where row 3 has the hole.
        at(2.75, 2.9),
        // In the last column, whose right neighbour is beside the raster.
        at(7.9, 5.5),
        // Beside the raster.
        at(8.5, 5.5),
    ];
    let found = surface.sample(&places, 1, &mut go_on).unwrap().values;
    assert_eq!(found[0], Some(12.5));
    assert_eq!(found[1], None);
    assert_eq!(found[3], Some(70.0));
    assert_eq!(found[4], None);
    // Columns 2 and 3 of rows 2 and 3, without the hole at column 3, row 3, which would count most.
    let (right, down) = (0.25, 0.4);
    let weights = [
        (1.0 - right) * (1.0 - down),
        right * (1.0 - down),
        (1.0 - right) * down,
    ];
    let expected =
        (weights[0] * 20.0 + weights[1] * 30.0 + weights[2] * 20.0) / weights.iter().sum::<f64>();
    assert!(
        (found[2].unwrap() - expected).abs() < 1e-9,
        "{:?}",
        found[2]
    );
}

#[test]
fn the_geoid_lies_where_egm96_puts_it() {
    // Read from us_nga_egm96_15.tif of PROJ-data 1.25.0 with rasterio 1.5.2, between the four nearest points of its grid.
    for (longitude, latitude, expected) in [
        (10.0, 50.0, 48.0294),
        (-75.0, 40.0, -34.0403),
        (0.0, 0.0, 17.1616),
        (147.3, -42.9, -3.7555),
    ] {
        let found = geoid_height(longitude, latitude).unwrap();
        assert!(
            (found - expected).abs() < 0.001,
            "{longitude}, {latitude}: {found}"
        );
    }
    assert_eq!(geoid_height(0.0, 91.0), None);
    assert_eq!(geoid_height(f64::NAN, 0.0), None);
}

#[test]
fn a_good_survey_gives_its_numbers_and_no_hints() {
    let check = check_with(50, |index, _| noise(index));
    let summary = check.summary.unwrap();
    assert_eq!(summary.count, 50);
    assert_eq!(
        (check.outside, check.on_no_data, check.without_height),
        (0, 0, 0)
    );
    assert!(summary.mean.abs() < 0.01, "{summary:?}");
    assert!(summary.rmse < 0.03 && summary.rmse > 0.01, "{summary:?}");
    assert!(summary.spread >= summary.rmse - summary.mean.abs() - 1e-9);
    let largest = check.points[summary.largest].difference().unwrap().abs();
    assert!(
        check
            .points
            .iter()
            .all(|point| point.difference().unwrap().abs() <= largest)
    );
    assert_eq!(check.hints, []);
    assert_eq!(check.points[7].name.as_deref(), Some("P7"));
}

#[test]
fn the_numbers_of_a_check_are_those_of_its_differences() {
    let differences = [0.1, -0.1, 0.2, -0.3, 0.0];
    let check = check_with(5, |index, _| differences[index]);
    let summary = check.summary.unwrap();
    let close = |one: f64, other: f64| (one - other).abs() < 1e-5;
    assert!(close(summary.mean, -0.02), "{summary:?}");
    assert!(close(summary.rmse, (0.15_f64 / 5.0).sqrt()), "{summary:?}");
    assert!(close(summary.mean_absolute, 0.14), "{summary:?}");
    let squares: f64 = differences.iter().map(|it| (it + 0.02_f64).powi(2)).sum();
    assert!(close(summary.spread, (squares / 4.0).sqrt()), "{summary:?}");
    // The largest by size, below the surface.
    assert_eq!(summary.largest, 3);
}

#[test]
fn a_surface_that_lies_higher_everywhere_is_said_to_be_shifted() {
    let check = check_with(30, |index, _| 0.8 + noise(index));
    let [Hint::Shift { offset }] = check.hints[..] else {
        panic!("{:?}", check.hints);
    };
    assert!((offset - 0.8).abs() < 0.02, "{offset}");
    let text = check.hints[0].text(Some("m"));
    assert!(
        text.starts_with("The surface lies 0.") && text.contains(" m above the points"),
        "{text}"
    );
}

#[test]
fn a_shift_by_the_height_of_the_geoid_is_named_as_such() {
    let middle = (GROUND_CORNER.0 + 150.0, GROUND_CORNER.1 - 150.0);
    let degrees = Crs::from_epsg(4326).unwrap();
    let place = geotiffy_core::convert_points(&utm(), &degrees, &[middle]).unwrap()[0].unwrap();
    let geoid = geoid_height(place.0, place.1).unwrap();
    // The surface has heights above the ellipsoid, the points above the sea.
    let check = check_with(30, |index, _| geoid + noise(index));
    let [
        Hint::Geoid {
            offset,
            geoid: found,
        },
    ] = check.hints[..]
    else {
        panic!("{:?}", check.hints);
    };
    assert!(
        (offset - geoid).abs() < 0.02 && (found - geoid).abs() < 0.01,
        "{offset} {found}"
    );
    let text = check.hints[0].text(Some("m"));
    assert!(
        text.contains("the surface likely has heights above the ellipsoid"),
        "{text}"
    );
    // The other way round.
    let check = check_with(30, |index, _| -geoid + noise(index));
    assert!(
        matches!(check.hints[..], [Hint::Geoid { offset, .. }] if (offset + geoid).abs() < 0.02),
        "{:?}",
        check.hints
    );
    assert!(
        check.hints[0]
            .text(Some("m"))
            .contains("the points likely have heights above the ellipsoid")
    );
}

#[test]
fn points_in_feet_on_a_surface_in_metres_are_named_as_such() {
    let folder = tempfile::tempdir().unwrap();
    let surface = placed(&ground(&folder));
    let places = scattered(20, 20.0, 280.0);
    let heights = surface.sample(&places, 1, &mut go_on).unwrap().values;
    let features = table(&folder, &places, |index| heights[index].unwrap() / 0.3048);
    let points = SurveyedPoints::of(&features, Some(&utm()), Some(&utm())).unwrap();
    let check = surface.check(1, &points, &mut go_on).unwrap();
    let [
        Hint::Feet {
            is_surface_in_feet: false,
            ratio,
        },
    ] = check.hints[..]
    else {
        panic!("{:?}", check.hints);
    };
    assert!((ratio - 0.3048).abs() < 0.001, "{ratio}");
}

#[test]
fn differences_that_grow_towards_one_side_are_called_a_tilt() {
    // 1 cm more for every 10 m east: 26 cm across the points.
    let check = check_with(40, |index, place| {
        noise(index) * 0.2 + (place.0 - GROUND_CORNER.0) * 0.001
    });
    let tilt = check.hints.iter().find_map(|hint| match hint {
        Hint::Tilt { change, bearing } => Some((*change, *bearing)),
        _ => None,
    });
    let (change, bearing) = tilt.unwrap_or_else(|| panic!("{:?}", check.hints));
    // The points lie further below the surface towards the east.
    assert!((bearing - 90.0).abs() < 5.0, "{bearing}");
    assert!(change > 0.2 && change < 0.3, "{change}");
    let hint = check
        .hints
        .iter()
        .find(|hint| matches!(hint, Hint::Tilt { .. }));
    assert!(hint.unwrap().text(Some("m")).contains("towards the east"));
}

#[test]
fn points_that_mostly_lie_beside_the_surface_may_be_in_another_coordinate_system() {
    let folder = tempfile::tempdir().unwrap();
    let surface = placed(&ground(&folder));
    let mut places = scattered(10, 20.0, 280.0);
    // Most of them 5 km away, as if read in another system.
    for place in &mut places[3..] {
        place.0 += 5000.0;
    }
    let features = table(&folder, &places, |_| 100.0);
    let points = SurveyedPoints::of(&features, Some(&utm()), Some(&utm())).unwrap();
    let check = surface.check(1, &points, &mut go_on).unwrap();
    assert_eq!(check.outside, 7);
    assert_eq!(check.summary.unwrap().count, 3);
    assert!(
        check.hints.contains(&Hint::Outside { outside: 7, of: 10 }),
        "{:?}",
        check.hints
    );
}

#[test]
fn points_in_another_coordinate_system_are_brought_onto_the_map() {
    let folder = tempfile::tempdir().unwrap();
    let surface = placed(&ground(&folder));
    let places = scattered(10, 20.0, 280.0);
    let heights = surface.sample(&places, 1, &mut go_on).unwrap().values;
    let degrees = Crs::from_epsg(4326).unwrap();
    let in_degrees: Vec<_> = (geotiffy_core::convert_points(&utm(), &degrees, &places).unwrap())
        .into_iter()
        .map(Option::unwrap)
        .collect();
    let features = table(&folder, &in_degrees, |index| heights[index].unwrap());
    let points = SurveyedPoints::of(&features, Some(&degrees), Some(&utm())).unwrap();
    let check = surface.check(1, &points, &mut go_on).unwrap();
    let summary = check.summary.unwrap();
    assert_eq!((summary.count, check.outside), (10, 0));
    assert!(summary.rmse < 0.01, "{summary:?}");
}

#[test]
fn points_without_heights_are_only_sampled() {
    let folder = tempfile::tempdir().unwrap();
    let surface = placed(&ground(&folder));
    let path = folder.path().join("places.csv");
    let (x, y) = (GROUND_CORNER.0 + 10.0, GROUND_CORNER.1 - 10.0);
    fs::write(&path, format!("x,y\n{x},{y}\n")).unwrap();
    let features = Features::open_as(&path, None, None, &mut go_on).unwrap();
    let points = SurveyedPoints::of(&features, Some(&utm()), Some(&utm())).unwrap();
    let check = surface.check(1, &points, &mut go_on).unwrap();
    assert_eq!(check.without_height, 1);
    assert_eq!(check.summary, None);
    assert!(check.points[0].surface.is_some());
    assert_eq!(check.hints, []);
}

#[test]
fn checking_many_points_can_be_stopped() {
    let folder = tempfile::tempdir().unwrap();
    let surface = placed(&ground(&folder));
    let places = scattered(50_000, 1.0, 299.0);
    let error = surface
        .sample(&places, 1, &mut |_| ControlFlow::Break(()))
        .unwrap_err();
    assert!(error.is_cancelled());
}
