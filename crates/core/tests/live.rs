//! Layers that are computed while they are read.

use std::ops::ControlFlow;
use std::path::Path;

use gdal::Dataset;
use geotiffy_core::{
    Formula, Light, Live, Named, Raster, Recipe, Statistic, Task, Terrain, Window, compute,
};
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

#[test]
fn a_source_on_other_pixels_is_brought_onto_those_of_the_first_as_gdalwarp_does() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, shifted) = (
        folder.path().join("surface.tif"),
        folder.path().join("shifted.tif"),
    );
    test_files::write_hills(&surface, 32631, CORNER, (10.0, -10.0));
    // 1.3 pixels to the east and to the south: the first column and row are left uncovered, and no pixel's middle lies
    // on an edge of the other's pixels, where rounding decides (it did differently on the Mac than on Windows and Linux).
    test_files::write_hills(
        &shifted,
        32631,
        (CORNER.0 + 13.0, CORNER.1 - 13.0),
        (10.0, -10.0),
    );
    let live = live("surface - shifted", &[&surface, &shifted]);
    let raster = live.open().unwrap();
    assert_eq!((raster.info().width, raster.info().height), (WIDTH, HEIGHT));
    let values = raster.read(1, whole(&raster), WIDTH, HEIGHT).unwrap();

    let (east, south) = (
        CORNER.0 + 10.0 * WIDTH as f64,
        CORNER.1 - 10.0 * HEIGHT as f64,
    );
    let bounds = [CORNER.0, south, east, CORNER.1].map(|it| it.to_string());
    let size = [WIDTH, HEIGHT].map(|it| it.to_string());
    let mut options = vec!["-r", "bilinear", "-dstalpha", "-te"];
    options.extend(bounds.iter().map(String::as_str));
    options.push("-ts");
    options.extend(size.iter().map(String::as_str));
    let reference = test_files::gdalwarp(&shifted, &options);
    let (warped, seen) = (&reference.bands[0], &reference.bands[1]);
    let mut covered = 0;
    for (index, &value) in values.iter().enumerate() {
        let (x, y) = (index % WIDTH, index / WIDTH);
        assert_eq!(seen[index] == 0.0, x == 0 || y == 0, "{x}, {y}");
        if seen[index] == 0.0 {
            assert!(value.is_nan(), "{x}, {y}: {value}");
            continue;
        }
        covered += 1;
        let expected = f64::from(hill(x, y)) - warped[index];
        assert!(
            (value - expected).abs() < 1e-3,
            "{x}, {y}: {value}, {expected}"
        );
    }
    assert!(covered > WIDTH * HEIGHT * 9 / 10);
}

/// What `terrain` writes for the first band of a file, as it stores it.
fn made(terrain: Terrain, file: &Path) -> Vec<f64> {
    made_over(terrain, None, file)
}

fn made_over(terrain: Terrain, over: Option<f64>, file: &Path) -> Vec<f64> {
    let task = Task::Terrain {
        band: 1,
        terrain,
        over,
    };
    made_by(&task, file)
}

/// What the task writes into a file, read back.
fn made_by(task: &Task, file: &Path) -> Vec<f64> {
    let folder = tempfile::tempdir().unwrap();
    let result = folder.path().join("made.tif");
    let source = Raster::open(file).unwrap();
    let named = [Named {
        name: "A",
        raster: &source,
    }];
    compute(task, &named, &result, &Default::default(), &mut |_| {
        ControlFlow::Continue(())
    })
    .unwrap();
    let made = Raster::open(&result).unwrap();
    made.read(1, whole(&made), made.info().width, made.info().height)
        .unwrap()
}

#[test]
fn live_terrain_is_what_terrain_writes_and_zoomed_out_that_of_the_heights_read_so() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("heights.tif");
    test_files::write_hills(&heights, 32631, CORNER, (10.0, -10.0));
    test_files::make_holes(&heights, &[(40, 40)]);
    let source = Raster::open(&heights).unwrap();
    let named = [Named {
        name: "heights",
        raster: &source,
    }];
    // Each kind, and a part read on its own: the pixels around it are read with it.
    let part = Window {
        x: 37,
        y: 52,
        width: 40,
        height: 30,
    };
    for terrain in [
        Terrain::Slope { in_percent: false },
        Terrain::Aspect,
        Terrain::Hillshade(Light::USUAL),
        Terrain::Ruggedness,
        Terrain::Roughness,
        Terrain::Position,
    ] {
        let live = Live::new(
            &Recipe::Terrain {
                band: 1,
                terrain,
                over: None,
            },
            &named,
        )
        .unwrap();
        let raster = live.open().unwrap();
        let values = raster.read(1, whole(&raster), WIDTH, HEIGHT).unwrap();
        let expected = made(terrain, &heights);
        let hillshade = matches!(terrain, Terrain::Hillshade(_));
        for (index, (&value, &expected)) in values.iter().zip(&expected).enumerate() {
            // The file of a hillshade has no data where it is 0, below its darkest shadow.
            let expected = if hillshade && expected == 0.0 {
                f64::NAN
            } else {
                expected
            };
            let close = (value - expected).abs() <= 1e-4 * expected.abs().max(1.0);
            // The file keeps whole numbers.
            let close = close || hillshade && (value - expected).abs() <= 0.5;
            assert!(
                close || same(value, expected),
                "{terrain:?} {index}: {value}, {expected}"
            );
        }
        let alone = raster.read(1, part, part.width, part.height).unwrap();
        for row in 0..part.height {
            for column in 0..part.width {
                let whole_index = (part.y + row) * WIDTH + part.x + column;
                let (one, other) = (alone[row * part.width + column], values[whole_index]);
                assert!(
                    same(one, other),
                    "{terrain:?} {column}, {row}: {one}, {other}"
                );
            }
        }
    }

    // In degrees, a degree east is shorter the further north a row lies.
    let degrees = folder.path().join("degrees.tif");
    test_files::write_hills(&degrees, 4326, (5.0, 55.0), (0.1, -0.1));
    let in_degrees = Raster::open(&degrees).unwrap();
    let slope = Terrain::Slope { in_percent: false };
    let named_in_degrees = [Named {
        name: "degrees",
        raster: &in_degrees,
    }];
    let live = Live::new(
        &Recipe::Terrain {
            band: 1,
            terrain: slope,
            over: None,
        },
        &named_in_degrees,
    )
    .unwrap();
    let raster = live.open().unwrap();
    let values = raster.read(1, part, part.width, part.height).unwrap();
    let expected = made(slope, &degrees);
    for row in 0..part.height {
        for column in 0..part.width {
            let value = values[row * part.width + column];
            let expected = expected[(part.y + row) * WIDTH + part.x + column];
            let close = (value - expected).abs() <= 1e-5 * expected.abs().max(1.0);
            assert!(close, "in degrees {column}, {row}: {value}, {expected}");
        }
    }

    // Halved, it is worked out on the heights read at that size, whose pixels are twice as large.
    let slope = Terrain::Slope { in_percent: false };
    let live = Live::new(
        &Recipe::Terrain {
            band: 1,
            terrain: slope,
            over: None,
        },
        &named,
    )
    .unwrap();
    let raster = live.open().unwrap();
    let (width, height) = (WIDTH / 2, HEIGHT / 2);
    let halved = raster.read(1, whole(&raster), width, height).unwrap();
    let coarse = folder.path().join("coarse.tif");
    write_halved(&source, &coarse);
    let expected = made(slope, &coarse);
    for (index, (&value, &expected)) in halved.iter().zip(&expected).enumerate() {
        let close = (value - expected).abs() <= 1e-4 * expected.abs().max(1.0);
        assert!(
            close || same(value, expected),
            "halved {index}: {value}, {expected}"
        );
    }

    // At other sizes it is taken from the level just finer, read one to one: here from the halved one.
    let (width, height) = (WIDTH / 3, HEIGHT / 3);
    let thirds = raster.read(1, whole(&raster), width, height).unwrap();
    for row in 0..height {
        for column in 0..width {
            let middle = |at: usize, length: usize, whole: usize| {
                ((at as f64 + 0.5) * whole as f64 / length as f64 / 2.0).floor() as usize
            };
            let index = middle(row, height, HEIGHT) * WIDTH / 2 + middle(column, width, WIDTH);
            let (value, expected) = (thirds[row * width + column], halved[index]);
            assert!(
                same(value, expected),
                "thirds {column}, {row}: {value}, {expected}"
            );
        }
    }
}

/// Writes the heights of a file of the size of the hills as the halved level of a live layer reads them, with pixels of 20 m.
fn write_halved(source: &Raster, coarse: &Path) {
    let (width, height) = (WIDTH / 2, HEIGHT / 2);
    let read = source.read(1, whole(source), width, height).unwrap();
    let driver = gdal::DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut file = driver
        .create_with_band_type::<f32, _>(coarse, width, height, 1)
        .unwrap();
    file.set_spatial_ref(&gdal::spatial_ref::SpatialRef::from_epsg(32631).unwrap())
        .unwrap();
    file.set_geo_transform(&[CORNER.0, 20.0, 0.0, CORNER.1, 0.0, -20.0])
        .unwrap();
    let mut band = file.rasterband(1).unwrap();
    band.set_no_data_value(source.info().bands[0].nodata)
        .unwrap();
    let read: Vec<f32> = read.into_iter().map(|value| value as f32).collect();
    let mut buffer = gdal::raster::Buffer::new((width, height), read);
    band.write((0, 0), (width, height), &mut buffer).unwrap();
}

/// Over a distance, the function reads the heights around what it is asked for itself, as far as the fit reaches. Zoomed out,
/// it fits the heights of the level over the same distance, which takes fewer of its larger pixels.
#[test]
fn live_terrain_over_a_distance_is_what_terrain_writes_and_zoomed_out_fits_the_same_distance() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("heights.tif");
    test_files::write_hills(&heights, 32631, CORNER, (10.0, -10.0));
    test_files::make_holes(&heights, &[(40, 40)]);
    let source = Raster::open(&heights).unwrap();
    let named = [Named {
        name: "heights",
        raster: &source,
    }];
    let part = Window {
        x: 37,
        y: 52,
        width: 40,
        height: 30,
    };
    let over = Some(60.0);
    let coarse = folder.path().join("coarse.tif");
    write_halved(&source, &coarse);
    for terrain in [
        Terrain::Slope { in_percent: false },
        Terrain::Aspect,
        Terrain::Hillshade(Light::USUAL),
        Terrain::ProfileCurvature,
        Terrain::PlanCurvature,
        Terrain::MeanCurvature,
    ] {
        let recipe = Recipe::Terrain {
            band: 1,
            terrain,
            over,
        };
        let live = Live::new(&recipe, &named).unwrap();
        let raster = live.open().unwrap();
        let hillshade = matches!(terrain, Terrain::Hillshade(_));
        let compare = |values: &[f64], expected: &[f64], what: &str| {
            for (index, (&value, &expected)) in values.iter().zip(expected).enumerate() {
                // The file of a hillshade has no data where it is 0, and keeps whole numbers.
                let expected = if hillshade && expected == 0.0 {
                    f64::NAN
                } else {
                    expected
                };
                let close = (value - expected).abs() <= 1e-4 * expected.abs().max(1e-3);
                let close = close || hillshade && (value - expected).abs() <= 0.5;
                assert!(
                    close || same(value, expected),
                    "{what} {terrain:?} {index}: {value}, {expected}"
                );
            }
        };
        let values = raster.read(1, whole(&raster), WIDTH, HEIGHT).unwrap();
        compare(&values, &made_over(terrain, over, &heights), "whole");
        let alone = raster.read(1, part, part.width, part.height).unwrap();
        for row in 0..part.height {
            for column in 0..part.width {
                let whole_index = (part.y + row) * WIDTH + part.x + column;
                let (one, other) = (alone[row * part.width + column], values[whole_index]);
                assert!(
                    same(one, other),
                    "{terrain:?} {column}, {row}: {one}, {other}"
                );
            }
        }
        let halved = raster
            .read(1, whole(&raster), WIDTH / 2, HEIGHT / 2)
            .unwrap();
        compare(&halved, &made_over(terrain, over, &coarse), "halved");
    }
}

/// A statistic around each pixel reads the values around what it is asked for itself, as far as the circle reaches, and is what
/// `around` writes. Zoomed out, it takes the pixels of the level within the same distance, which are fewer and larger.
#[test]
fn a_live_statistic_around_each_pixel_is_what_around_writes_and_zoomed_out_takes_the_same_distance()
{
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("heights.tif");
    test_files::write_hills(&heights, 32631, CORNER, (10.0, -10.0));
    test_files::make_holes(&heights, &[(40, 40)]);
    let source = Raster::open(&heights).unwrap();
    let named = [Named {
        name: "heights",
        raster: &source,
    }];
    let part = Window {
        x: 37,
        y: 52,
        width: 40,
        height: 30,
    };
    let coarse = folder.path().join("coarse.tif");
    write_halved(&source, &coarse);
    let close = |values: &[f64], expected: &[f64], what: &str| {
        for (index, (&value, &expected)) in values.iter().zip(expected).enumerate() {
            let is_close = (value - expected).abs() <= 1e-4 * expected.abs().max(1e-3);
            assert!(
                is_close || same(value, expected),
                "{what} {index}: {value}, {expected}"
            );
        }
    };
    for statistic in [
        Statistic::Mean,
        Statistic::Median,
        Statistic::Lowest,
        Statistic::Highest,
        Statistic::Range,
        Statistic::Spread,
    ] {
        let (band, within) = (1, 45.0);
        let task = Task::Around {
            band,
            statistic,
            within,
        };
        let recipe = Recipe::Around {
            band,
            statistic,
            within,
        };
        let live = Live::new(&recipe, &named).unwrap();
        let raster = live.open().unwrap();
        let values = raster.read(1, whole(&raster), WIDTH, HEIGHT).unwrap();
        close(
            &values,
            &made_by(&task, &heights),
            &format!("whole {statistic:?}"),
        );
        let alone = raster.read(1, part, part.width, part.height).unwrap();
        for row in 0..part.height {
            for column in 0..part.width {
                let whole_index = (part.y + row) * WIDTH + part.x + column;
                let (one, other) = (alone[row * part.width + column], values[whole_index]);
                // Sums along the rows start where what is read does, which shows in the last digits.
                assert!(
                    same(one, other) || (one - other).abs() <= 1e-12 * other.abs(),
                    "{statistic:?} {column}, {row}: {one}, {other}"
                );
            }
        }
        let halved = raster
            .read(1, whole(&raster), WIDTH / 2, HEIGHT / 2)
            .unwrap();
        close(
            &halved,
            &made_by(&task, &coarse),
            &format!("halved {statistic:?}"),
        );
    }

    // Classes take their most common value, and nothing that mixes them.
    let classes = folder.path().join("classes.tif");
    test_files::write_codes(&classes, 60, 40);
    let source = Raster::open(&classes).unwrap();
    let named = [Named {
        name: "classes",
        raster: &source,
    }];
    let (band, within) = (1, 25.0);
    let recipe = Recipe::Around {
        band,
        statistic: Statistic::MostCommon,
        within,
    };
    let live = Live::new(&recipe, &named).unwrap();
    let raster = live.open().unwrap();
    let task = Task::Around {
        band,
        statistic: Statistic::MostCommon,
        within,
    };
    let values = raster.read(1, whole(&raster), 60, 40).unwrap();
    assert_eq!(values, made_by(&task, &classes));
    let mixed = Recipe::Around {
        band,
        statistic: Statistic::Mean,
        within,
    };
    let refused = Live::new(&mixed, &named).err().unwrap().to_string();
    assert!(refused.contains("cannot be mixed"), "{refused}");
}

/// The files that GDAL opens for it name it as GDAL knows it, which is not its path.
#[test]
fn a_live_formula_reads_a_jpeg_2000_picture() {
    let heights = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/decoded/heights.jp2");
    let live = live("heights * 2", &[&heights]);
    let raster = live.open().unwrap();
    let values = raster.read(1, whole(&raster), 300, 200).unwrap();
    for (index, value) in values.into_iter().enumerate() {
        let stored = ((index % 300) / 2 + (index / 300) / 3) as f64 * 7.0 - 900.0;
        assert_eq!(value, stored * 2.0, "{index}");
    }
}

/// A row alone has nothing above it, so no slope, as `terrain` finds none; and a long narrow raster shrinks to one.
#[test]
fn live_terrain_opens_rasters_of_one_row_or_column_and_long_narrow_ones() {
    let folder = tempfile::tempdir().unwrap();
    let slope = Terrain::Slope { in_percent: false };
    for size in [(300, 1), (1, 300), (1, 1), (3000, 3), (3, 3000)] {
        let file = folder.path().join("narrow.tif");
        test_files::write_heights(&file, size, CORNER, 1.0, |x, y| (x + y) as f32);
        let source = Raster::open(&file).unwrap();
        let named = [Named {
            name: "narrow",
            raster: &source,
        }];
        let recipe = Recipe::Terrain {
            band: 1,
            terrain: slope,
            over: None,
        };
        let live = Live::new(&recipe, &named).unwrap_or_else(|error| panic!("{size:?}: {error}"));
        let raster = live.open().unwrap();
        let values = raster.read(1, whole(&raster), size.0, size.1).unwrap();
        for (index, (&value, &expected)) in values.iter().zip(&made(slope, &file)).enumerate() {
            assert!(
                same(value, expected) || (value - expected).abs() < 1e-4,
                "{size:?} {index}: {value}, {expected}"
            );
        }
        // Zoomed out, by the level that is as small.
        let (width, height) = (size.0.div_ceil(8), size.1.div_ceil(8));
        raster.read(1, whole(&raster), width, height).unwrap();
    }
}
