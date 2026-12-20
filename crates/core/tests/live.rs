//! Layers that are computed while they are read.

use std::path::Path;

use gdal::Dataset;
use geotiffy_core::{Formula, Live, Named, Raster, Recipe, Window};
use test_files::{HEIGHT, WIDTH, hill};

const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);

fn same(one: f64, other: f64) -> bool {
    one == other || one.is_nan() && other.is_nan()
}

fn whole(raster: &Raster) -> Window {
    Window {
        x: 0,
        y: 0,
        width: raster.info().width,
        height: raster.info().height,
    }
}

fn live(text: &str, paths: &[&Path]) -> Live {
    let rasters: Vec<(String, Raster)> = (paths.iter())
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            (name, Raster::open(path).unwrap())
        })
        .collect();
    let named: Vec<Named> = (rasters.iter())
        .map(|(name, raster)| Named { name, raster })
        .collect();
    Live::new(&Recipe::Formula(Formula::parse(text).unwrap()), &named).unwrap()
}

#[test]
fn a_live_formula_is_worked_out_pixel_by_pixel_and_missing_where_a_source_is() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, ground) = (
        folder.path().join("surface.tif"),
        folder.path().join("ground.tif"),
    );
    test_files::write_hills(&surface, 32631, CORNER, (10.0, -10.0));
    test_files::write(&ground, "DEFLATE");
    test_files::make_holes(&surface, &[(5, 5), (6, 5)]);
    test_files::make_holes(&ground, &[(6, 5), (299, 199)]);
    let live = live("surface - ground", &[&surface, &ground]);
    let raster = live.open().unwrap();
    let info = raster.info();
    assert_eq!((info.width, info.height), (WIDTH, HEIGHT));
    assert_eq!(info.crs.as_ref().unwrap().epsg, Some(32631));
    let place = info.placement.as_ref().unwrap();
    assert_eq!(
        (place.west, place.north, place.pixel_width),
        (CORNER.0, CORNER.1, 10.0)
    );
    assert!(info.bands[0].nodata.unwrap().is_nan());
    assert!(
        info.bands[0].overviews > 0,
        "the map never draws it from samples"
    );

    let values = raster.read(1, whole(&raster), WIDTH, HEIGHT).unwrap();
    for (index, &value) in values.iter().enumerate() {
        let (x, y) = (index % WIDTH, index / WIDTH);
        let expected = match (x, y) {
            (5 | 6, 5) | (299, 199) => f64::NAN,
            _ => f64::from(hill(x, y) - test_files::value(x, y)),
        };
        assert!(same(value, expected), "{x}, {y}: {value}, {expected}");
    }

    // Zoomed out, it is worked out on the pixels that its sources give for that size.
    let (width, height) = (WIDTH / 4, HEIGHT / 4);
    let halved = raster.read(1, whole(&raster), width, height).unwrap();
    let read = |path: &Path| {
        let source = Raster::open(path).unwrap();
        let values = source.read(1, whole(&source), width, height).unwrap();
        let about = &source.info().bands[0];
        let missing = |value: f64| {
            if about.is_missing(value) {
                f64::NAN
            } else {
                value
            }
        };
        values.into_iter().map(missing).collect::<Vec<_>>()
    };
    let (surface, ground) = (read(&surface), read(&ground));
    for index in 0..width * height {
        let expected = surface[index] - ground[index];
        assert!(
            same(halved[index], expected),
            "{index}: {}, {expected}",
            halved[index]
        );
    }
}

#[test]
fn a_live_formula_takes_what_values_stand_for_and_leaves_out_what_is_hidden() {
    let folder = tempfile::tempdir().unwrap();
    let (scaled, hidden) = (
        folder.path().join("scaled.tif"),
        folder.path().join("hidden.tif"),
    );
    test_files::write_hills(&scaled, 32631, CORNER, (10.0, -10.0));
    {
        let file = Dataset::open_ex(
            &scaled,
            gdal::DatasetOptions {
                open_flags: gdal::GdalOpenFlags::GDAL_OF_UPDATE,
                ..Default::default()
            },
        )
        .unwrap();
        let mut band = file.rasterband(1).unwrap();
        band.set_scale(0.5).unwrap();
        band.set_offset(10.0).unwrap();
    }
    test_files::write_half_hidden(&hidden, test_files::Hiding::Mask);
    let live_layer = live("A * 2", &[&scaled]);
    let raster = live_layer.open().unwrap();
    let values = raster.read(1, whole(&raster), WIDTH, HEIGHT).unwrap();
    assert_eq!(
        values[7 * WIDTH + 3],
        (f64::from(hill(3, 7)) * 0.5 + 10.0) * 2.0
    );

    let live_layer = live("A + 1", &[&hidden]);
    let raster = live_layer.open().unwrap();
    let size = (raster.info().width, raster.info().height);
    let values = raster.read(1, whole(&raster), size.0, size.1).unwrap();
    // The left half is hidden; the right half holds 100 in its first column.
    let middle = size.0 / 2;
    assert!(values[..middle].iter().all(|value| value.is_nan()));
    assert_eq!(values[middle], 101.0);
}
