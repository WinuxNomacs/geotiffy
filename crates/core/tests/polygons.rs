//! Polygons around the pixels of one value.

use std::collections::BTreeMap;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Area, ConvertOptions, Cut, Polygonize, Polygonized, Raster, Shape, preview_polygons,
    write_polygons,
};
use tempfile::TempDir;
use test_files::Polygon;

const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);
const PIXEL: f64 = 10.0;
const SIZE: (usize, usize) = (60, 40);

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

/// Two halves, 1 and 2. In the first lies an island of 7, of 3 x 3 pixels, and two specks of 9 that touch at a corner. In the
/// second, a speck of 5 at the edge. The pixels of the last row have no data, but for those of the first half.
fn classes(x: usize, y: usize) -> u8 {
    match (x, y) {
        (10..13, 10..13) => 7,
        (20, 20) | (21, 21) => 9,
        (59, 5) => 5,
        (30.., 39) => 0,
        (..30, _) => 1,
        _ => 2,
    }
}

fn write_classes(path: &Path) {
    test_files::write_bytes(path, (SIZE.0, SIZE.1, 1), CORNER, PIXEL, |x, y, _| {
        classes(x, y)
    });
    test_files::set_nodata(path, 0.0);
}

/// The pixels of each value.
fn counted() -> BTreeMap<i64, usize> {
    let mut counted = BTreeMap::new();
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            match classes(x, y) {
                0 => {}
                value => *counted.entry(i64::from(value)).or_default() += 1,
            }
        }
    }
    counted
}

/// The polygons, or why there are none, with nothing left behind then.
fn attempt(
    file: &Path,
    name: &str,
    how: &Polygonize,
    options: &ConvertOptions,
) -> Result<(TempDir, Polygonized, Vec<Polygon>), String> {
    let folder = tempfile::tempdir().unwrap();
    let source = Raster::open(file).unwrap();
    let result = folder.path().join(name);
    match write_polygons(&source, 1, how, &result, options, &mut go_on) {
        Ok(made) => {
            let (polygons, _) = test_files::read_polygons(&result);
            assert_eq!(polygons.len(), made.polygons);
            Ok((folder, made, polygons))
        }
        Err(error) => {
            assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
            Err(error.to_string())
        }
    }
}

fn folder() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("classes.tif");
    write_classes(&file);
    (folder, file)
}

/// Reference: the pixels of each value, counted, and the patches that the drawing shows.
#[test]
fn each_patch_becomes_a_polygon_with_its_value_its_area_and_its_holes() {
    let (_folder, file) = folder();
    let how = Polygonize::default();
    let (_result, made, polygons) =
        attempt(&file, "areas.gpkg", &how, &ConvertOptions::default()).unwrap();
    assert_eq!(
        made,
        Polygonized {
            polygons: 6,
            left_out: 0
        }
    );
    let mut areas = BTreeMap::new();
    for polygon in &polygons {
        *areas.entry(polygon.value).or_insert(0.0) += polygon.area / (PIXEL * PIXEL);
    }
    let pixels = counted()
        .into_iter()
        .map(|(value, count)| (value, count as f64));
    assert_eq!(areas, pixels.collect());
    // The first half has holes where the island and the specks lie.
    let first = polygons.iter().find(|polygon| polygon.value == 1).unwrap();
    assert_eq!(first.holes, 3);
    assert_eq!(
        first.bounds,
        (CORNER.0, CORNER.1 - 400.0, CORNER.0 + 300.0, CORNER.1)
    );
    let second = polygons.iter().find(|polygon| polygon.value == 2).unwrap();
    assert_eq!(
        second.bounds.1,
        CORNER.1 - 390.0,
        "the last row has no data"
    );

    // Over corners, the specks are one.
    let how = Polygonize {
        with_corners: true,
        ..how
    };
    let (_result, made, _) = attempt(&file, "areas.shp", &how, &ConvertOptions::default()).unwrap();
    assert_eq!(made.polygons, 5);
}

/// A board of noise, in which pixels touch in every way.
fn write_noise(path: &Path) {
    test_files::write_bytes(path, (150, 100, 1), CORNER, PIXEL, |x, y, _| {
        let hash = (x as u64 * 7919 + y as u64 * 104_729) * 2_654_435_761;
        1 + ((hash >> 13) % 3) as u8
    });
}

/// Reference: the polygons that GDAL draws. A limit that is one too low says how many there would be.
#[test]
fn the_polygons_are_counted_before_any_is_drawn() {
    let (folder, _) = folder();
    let file = folder.path().join("noise.tif");
    write_noise(&file);
    for with_corners in [false, true] {
        let how = Polygonize {
            with_corners,
            ..Default::default()
        };
        let (_result, made, _) =
            attempt(&file, "noise.gpkg", &how, &ConvertOptions::default()).unwrap();
        assert!(made.polygons > 1000, "{made:?}");
        let exactly = Polygonize {
            most: made.polygons,
            ..how
        };
        attempt(&file, "noise.gpkg", &exactly, &ConvertOptions::default()).unwrap();
        let fewer = Polygonize {
            most: made.polygons - 1,
            ..how
        };
        let error = attempt(&file, "noise.gpkg", &fewer, &ConvertOptions::default()).unwrap_err();
        let expected = format!("it would make {} polygons, and at most", made.polygons);
        assert!(error.contains(&expected), "{error}");
    }
}

#[test]
fn small_polygons_are_left_out_and_counted() {
    let (_folder, file) = folder();
    let how = Polygonize {
        smallest: 2,
        ..Default::default()
    };
    let (_result, made, polygons) =
        attempt(&file, "areas.geojson", &how, &ConvertOptions::default()).unwrap();
    // The specks of one pixel.
    assert_eq!(
        made,
        Polygonized {
            polygons: 3,
            left_out: 3
        }
    );
    assert!(
        polygons
            .iter()
            .all(|polygon| ![5, 9].contains(&polygon.value))
    );
    let how = Polygonize {
        smallest: 10_000,
        ..how
    };
    let error = attempt(&file, "areas.geojson", &how, &ConvertOptions::default()).unwrap_err();
    assert!(
        error.contains("all 6 polygons are smaller than 10000 pixels"),
        "{error}"
    );
}

#[test]
fn geojson_holds_degrees() {
    let (_folder, file) = folder();
    let how = Polygonize::default();
    let (result, _, polygons) =
        attempt(&file, "areas.geojson", &how, &ConvertOptions::default()).unwrap();
    let (_, epsg) = test_files::read_polygons(&result.path().join("areas.geojson"));
    assert_eq!(epsg, Some(4326));
    let first = polygons.iter().find(|polygon| polygon.value == 1).unwrap();
    // UTM zone 31N, 500 km east, is 3 degrees east.
    assert!((first.bounds.0 - 3.0).abs() < 1e-6, "{:?}", first.bounds);
    assert!(
        (45.0..45.001).contains(&first.bounds.3),
        "{:?}",
        first.bounds
    );
}

#[test]
fn polygons_follow_the_area_and_the_pixels_they_are_drawn_on() {
    let (_folder, file) = folder();
    let source = Raster::open(&file).unwrap();
    // The right half, on pixels twice as large: the speck of 5 is gone or grown, and no value is mixed.
    let options = ConvertOptions {
        cut: Some(Cut {
            shape: Shape::Area(Area {
                west: CORNER.0 + 300.0,
                south: CORNER.1 - 300.0,
                east: CORNER.0 + 600.0,
                north: CORNER.1,
            }),
            crs: None,
        }),
        pixel_size: Some(20.0),
        ..Default::default()
    };
    let outlook = preview_polygons(&source, 1, &options).unwrap();
    assert_eq!((outlook.width, outlook.height), (15, 15));
    let how = Polygonize::default();
    let (_result, _, polygons) = attempt(&file, "right.gpkg", &how, &options).unwrap();
    assert!(
        polygons
            .iter()
            .all(|polygon| [2, 5].contains(&polygon.value))
    );
    let area: f64 = polygons.iter().map(|polygon| polygon.area).sum();
    assert_eq!(area, 300.0 * 300.0);

    // Pixels of 15 m lie across the edge between 1 and 2, and take one of them.
    let options = ConvertOptions {
        pixel_size: Some(15.0),
        ..Default::default()
    };
    let (_result, _, polygons) = attempt(&file, "all.gpkg", &how, &options).unwrap();
    let values: Vec<_> = polygons.iter().map(|polygon| polygon.value).collect();
    assert!(
        values.iter().all(|value| [1, 2, 5, 7, 9].contains(value)),
        "{values:?}"
    );
}

#[test]
fn what_cannot_form_polygons_is_refused_and_leaves_nothing() {
    let (folder, file) = folder();
    let how = Polygonize::default();
    let none = ConvertOptions::default();
    let error = attempt(&file, "areas.dxf", &how, &none).unwrap_err();
    assert!(
        error.contains("GeoJSON, a Shapefile or a GeoPackage"),
        "{error}"
    );
    let error = attempt(&file, "areas.txt", &how, &none).unwrap_err();
    assert!(error.contains("must end in"), "{error}");
    let never = Polygonize { most: 0, ..how };
    assert!(
        attempt(&file, "areas.gpkg", &never, &none)
            .unwrap_err()
            .contains("1 or more")
    );

    let fractions = folder.path().join("fractions.tif");
    test_files::write_numbers(&fractions, (2, 1), &[1.0_f32, 2.5]);
    let error = attempt(&fractions, "areas.gpkg", &how, &none).unwrap_err();
    assert!(
        error.contains("only whole numbers form polygons, and it has 2.5"),
        "{error}"
    );
    let empty = folder.path().join("empty.tif");
    test_files::write_bytes(&empty, (3, 3, 1), CORNER, PIXEL, |_, _, _| 0);
    test_files::set_nodata(&empty, 0.0);
    let error = attempt(&empty, "areas.gpkg", &how, &none).unwrap_err();
    assert!(error.contains("no data there"), "{error}");

    let source = Raster::open(&file).unwrap();
    let result = folder.path().join("stopped.gpkg");
    // While the values are written, while GDAL draws, and while the polygons are copied.
    for stop_at in [0.1, 0.5, 0.8] {
        let stopped = write_polygons(&source, 1, &how, &result, &none, &mut |done| match done
            >= stop_at
        {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        });
        assert!(stopped.unwrap_err().is_cancelled(), "{stop_at}");
        assert!(!result.exists());
    }
    let mut names: Vec<_> = fs::read_dir(folder.path())
        .unwrap()
        .map(|it| it.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["classes.tif", "empty.tif", "fractions.tif"]);
}
