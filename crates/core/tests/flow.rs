//! Where water runs over whole files: the files written, on layers of more than one tile, in metres, feet and degrees. The
//! engine is checked against plain versions on the whole layer in its own tests.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::Dataset;
use geotiffy_core::{FLOWS_OUT, FlowFiles, NO_DIRECTION, Raster};
use test_files::GROUND_CORNER;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

struct Read {
    size: (usize, usize),
    transform: [f64; 6],
    projection: String,
    nodata: Option<f64>,
    unit: String,
    kind: String,
    values: Vec<f64>,
}

fn read(path: &Path) -> Read {
    let dataset = Dataset::open(path).unwrap();
    let band = dataset.rasterband(1).unwrap();
    let size = dataset.raster_size();
    let values = band.read_as::<f64>((0, 0), size, size, None).unwrap();
    Read {
        size,
        transform: dataset.geo_transform().unwrap(),
        projection: dataset.projection(),
        nodata: band.no_data_value(),
        unit: band.unit(),
        kind: band.band_type().name(),
        values: values.data().to_vec(),
    }
}

fn all(folder: &Path) -> FlowFiles {
    FlowFiles {
        filled: Some(folder.join("filled.tif")),
        directions: Some(folder.join("directions.tif")),
        drained: Some(folder.join("drained.tif")),
        ..FlowFiles::default()
    }
}

fn file(files: &FlowFiles, which: fn(&FlowFiles) -> &Option<PathBuf>) -> &Path {
    which(files).as_deref().unwrap()
}

/// Where a direction leads.
fn next_of(cell: usize, direction: u8, (width, height): (usize, usize)) -> Option<usize> {
    if direction == FLOWS_OUT || direction == NO_DIRECTION {
        return None;
    }
    const AROUND: [(isize, isize); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    let (right, down) = AROUND[direction.trailing_zeros() as usize];
    let x = (cell % width)
        .checked_add_signed(right)
        .filter(|&x| x < width)?;
    let y = (cell / width)
        .checked_add_signed(down)
        .filter(|&y| y < height)?;
    Some(y * width + x)
}

#[test]
fn water_over_a_layer_of_several_tiles_runs_downhill_and_all_of_it_leaves_somewhere() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("ground.tif");
    // Rolling ground with mounds and hollows, wider than a tile, with a hole without heights.
    let size = (1100, 60);
    test_files::write_surface(&heights, size, 1.0, |x, y| {
        match (500..520).contains(&x) && (20..30).contains(&y) {
            true => f32::NAN,
            false => test_files::ground(x as f64 * 0.27, y as f64) as f32,
        }
    });
    test_files::measure_in(&heights, "m");
    let raster = Raster::open(&heights).unwrap();
    let files = all(folder.path());
    let flow = raster.flow(1, &files, false, &mut go_on).unwrap();
    assert_eq!(flow.tiles, 2);
    assert!(flow.in_metres);
    assert!(flow.raised > 100, "{flow:?}");
    let source = read(&heights);
    let filled = read(file(&files, |it| &it.filled));
    let directions = read(file(&files, |it| &it.directions));
    let drained = read(file(&files, |it| &it.drained));
    for written in [&filled, &directions, &drained] {
        assert_eq!(written.size, size);
        assert_eq!(written.transform, source.transform);
        assert_eq!(written.projection, source.projection);
    }
    assert_eq!(
        (filled.kind.as_str(), filled.unit.as_str()),
        ("Float32", "m")
    );
    assert!(filled.nodata.unwrap().is_nan());
    assert_eq!(
        (directions.kind.as_str(), directions.nodata),
        ("Byte", Some(255.0))
    );
    assert_eq!(drained.kind.as_str(), "Float32");
    // A pixel of UTM is a little larger on the ground.
    let area = 1.0 / 0.9996f64.powi(2);
    let mut left = 0.0;
    let mut cells = 0;
    let mut deepest = 0.0f64;
    for cell in 0..size.0 * size.1 {
        let height = source.values[cell];
        if height == test_files::NODATA {
            assert!(filled.values[cell].is_nan() && drained.values[cell].is_nan());
            assert_eq!(directions.values[cell], 255.0);
            continue;
        }
        cells += 1;
        assert!(filled.values[cell] >= height);
        deepest = deepest.max(filled.values[cell] - height);
        assert!(drained.values[cell] >= area * 0.999);
        let direction = directions.values[cell] as u8;
        match next_of(cell, direction, size) {
            Some(next) => {
                assert!(filled.values[next] <= filled.values[cell], "{cell}");
                // What runs on from a cell is all that drains through it, and more joins on the way.
                assert!(drained.values[next] >= drained.values[cell], "{cell}");
            }
            None => {
                assert_eq!(direction, FLOWS_OUT);
                left += drained.values[cell];
            }
        }
    }
    // All the water leaves the layer, at its edge or into the hole.
    let total = cells as f64 * area;
    assert!((left / total - 1.0).abs() < 1e-5, "{left} {total}");
    assert!(
        (flow.deepest - deepest).abs() < 1e-3,
        "{} {deepest}",
        flow.deepest
    );
    assert!(flow.largest_drained.unwrap() > 1000.0);
    // Without being asked, files are not replaced; the heights never are.
    let error = raster.flow(1, &files, false, &mut go_on).unwrap_err();
    assert!(error.to_string().contains("exists"), "{error}");
    let onto_source = FlowFiles {
        drained: Some(heights.clone()),
        ..FlowFiles::default()
    };
    assert!(raster.flow(1, &onto_source, true, &mut go_on).is_err());
    assert_eq!(read(&heights).values, source.values);
}

#[test]
fn heights_in_feet_or_degrees_run_the_same_ways_and_drain_square_metres() {
    let folder = tempfile::tempdir().unwrap();
    let (metres, feet) = (folder.path().join("m.tif"), folder.path().join("ft.tif"));
    let ground = |x: usize, y: usize| test_files::ground(x as f64, y as f64);
    test_files::write_surface(&metres, (120, 90), 1.0, |x, y| ground(x, y) as f32);
    test_files::write_surface(&feet, (120, 90), 1.0, |x, y| (ground(x, y) / 0.3048) as f32);
    test_files::measure_in_feet(&feet);
    let directions = |heights: &Path, name: &str| {
        let files = FlowFiles {
            directions: Some(folder.path().join(name)),
            ..FlowFiles::default()
        };
        let flow = Raster::open(heights)
            .unwrap()
            .flow(1, &files, false, &mut go_on)
            .unwrap();
        assert_eq!(flow.largest_drained, None);
        read(file(&files, |it| &it.directions)).values
    };
    let (in_metres, in_feet) = (
        directions(&metres, "m-ways.tif"),
        directions(&feet, "ft-ways.tif"),
    );
    let same = in_metres
        .iter()
        .zip(&in_feet)
        .filter(|(a, b)| a == b)
        .count();
    // Rounding to 32 bits can tip a few nearly level places either way.
    assert!(same as f64 > 0.99 * in_metres.len() as f64, "{same}");

    // The hills in degrees, with pixels of about 1 m by 1.4 m at 45 degrees north.
    let degrees = folder.path().join("degrees.tif");
    test_files::write_hills(&degrees, 4326, (3.0, 45.0), (1.8e-5, -1.25e-5));
    let files = FlowFiles {
        drained: Some(folder.path().join("drained.tif")),
        ..FlowFiles::default()
    };
    let flow = Raster::open(&degrees)
        .unwrap()
        .flow(1, &files, false, &mut go_on)
        .unwrap();
    assert!(flow.in_metres);
    let drained = read(file(&files, |it| &it.drained)).values;
    let smallest = drained.iter().copied().fold(f64::INFINITY, f64::min);
    let pixel = 1.8e-5f64.to_radians()
        * 6_378_137.0
        * 45f64.to_radians().cos()
        * 1.25e-5f64.to_radians()
        * 6_367_000.0;
    assert!((smallest / pixel - 1.0).abs() < 0.01, "{smallest} {pixel}");
    let _ = GROUND_CORNER;
}

#[test]
fn two_files_of_one_name_or_none_at_all_are_refused_and_the_work_can_be_stopped() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("ground.tif");
    test_files::write_surface(&heights, (60, 40), 1.0, |x, y| {
        test_files::ground(x as f64, y as f64) as f32
    });
    let raster = Raster::open(&heights).unwrap();
    let error = raster
        .flow(1, &FlowFiles::default(), false, &mut go_on)
        .unwrap_err();
    assert!(error.to_string().contains("at least one"), "{error}");
    let twice = FlowFiles {
        filled: Some(folder.path().join("a.tif")),
        drained: Some(folder.path().join("a.tif")),
        ..FlowFiles::default()
    };
    let error = raster.flow(1, &twice, false, &mut go_on).unwrap_err();
    assert!(error.to_string().contains("two of the files"), "{error}");
    let error = raster
        .flow(2, &all(folder.path()), false, &mut go_on)
        .unwrap_err();
    assert!(error.to_string().contains("band 2"), "{error}");
    let error = raster
        .flow(
            1,
            &all(folder.path()),
            false,
            &mut |done| match done > 0.3 {
                true => ControlFlow::Break(()),
                false => ControlFlow::Continue(()),
            },
        )
        .unwrap_err();
    assert!(error.is_cancelled());
    // Nothing is left behind.
    let mut names: Vec<_> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["ground.tif"]);
}
