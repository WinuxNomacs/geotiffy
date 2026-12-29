//! Statistics of the pixels within a distance of each one.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    ConvertOptions, Named, Raster, Statistic, Task, Window, compute, preview_computed,
};
use tempfile::TempDir;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn folder() -> (TempDir, impl Fn(&str) -> PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    (folder, move |name: &str| path.join(name))
}

/// The result is as large as was foretold, and lies alone in its folder.
fn attempt(statistic: Statistic, within: f64, file: &Path) -> Result<(TempDir, Raster), String> {
    let task = Task::Around {
        band: 1,
        statistic,
        within,
    };
    let folder = tempfile::tempdir().unwrap();
    let result = folder.path().join("result.tif");
    let raster = &Raster::open(file).unwrap();
    let named = [Named { name: "it", raster }];
    let options = ConvertOptions::default();
    let outcome = compute(&task, &named, &result, &options, &mut go_on);
    let left = fs::read_dir(folder.path()).unwrap().count();
    if let Err(error) = outcome {
        assert_eq!(left, 0);
        return Err(error.to_string());
    }
    assert_eq!(left, 1);
    let made = Raster::open(&result).unwrap();
    let outlook = preview_computed(&task, &named, &options).unwrap();
    let info = made.info();
    assert_eq!((outlook.width, outlook.height), (info.width, info.height));
    Ok((folder, made))
}

/// Those of the first band. One without data is not a number.
fn values(raster: &Raster) -> Vec<f64> {
    let (width, height) = (raster.info().width, raster.info().height);
    let everything = Window {
        x: 0,
        y: 0,
        width,
        height,
    };
    let stored = raster.read(1, everything, width, height).unwrap();
    (stored.into_iter())
        .zip(test_files::visible(&raster.info().path))
        .map(|(value, is_visible)| if is_visible { value } else { f64::NAN })
        .collect()
}

/// Each statistic of a file larger than the pieces it is worked out in is that of a list of the values of the pixels whose
/// middles lie within the distance, on the ground, where 0.9996 m of the map is a metre.
#[test]
fn each_statistic_of_a_large_file_is_that_of_the_pixels_within_the_distance_on_the_ground() {
    let (_folder, at) = folder();
    let file = at("bumps.tif");
    let (width, height, pixel) = (1300, 700, 2.0);
    let surface = |column: usize, row: usize| match (column * 7 + row * 3) % 41 {
        0 => f32::NAN,
        _ => (100.0 + ((column * 7919 + row * 104_729) % 1009) as f64 / 37.0) as f32,
    };
    test_files::write_surface(&file, (width, height), pixel, surface);
    let heights = values(&Raster::open(&file).unwrap());
    // 5.1 m on the ground is 2.549 pixels of the map: two on each side in the middle row and the next, one two rows away.
    let within = 5.1;
    let side = pixel / 0.9996;
    for statistic in [
        Statistic::Mean,
        Statistic::Median,
        Statistic::Lowest,
        Statistic::Highest,
        Statistic::Range,
        Statistic::Spread,
    ] {
        let found = values(&attempt(statistic, within, &file).unwrap().1);
        for row in 0..height {
            for column in 0..width {
                let index = row * width + column;
                if heights[index].is_nan() {
                    assert!(found[index].is_nan(), "{statistic:?} at {column}, {row}");
                    continue;
                }
                let mut seen = Vec::new();
                for down in -3_isize..=3 {
                    for across in -3_isize..=3 {
                        let (x, y) = (column as isize + across, row as isize + down);
                        let is_within = (across as f64 * side).hypot(down as f64 * side) <= within;
                        if is_within
                            && (0..width as isize).contains(&x)
                            && (0..height as isize).contains(&y)
                        {
                            let value = heights[y as usize * width + x as usize];
                            if !value.is_nan() {
                                seen.push(value);
                            }
                        }
                    }
                }
                seen.sort_by(f64::total_cmp);
                let count = seen.len() as f64;
                let mean = seen.iter().sum::<f64>() / count;
                let expected = match statistic {
                    Statistic::Mean => mean,
                    Statistic::Median => match seen.len() % 2 {
                        1 => seen[seen.len() / 2],
                        _ => (seen[seen.len() / 2 - 1] + seen[seen.len() / 2]) / 2.0,
                    },
                    Statistic::Lowest => seen[0],
                    Statistic::Highest => seen[seen.len() - 1],
                    Statistic::Range => seen[seen.len() - 1] - seen[0],
                    _ => (seen.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / count)
                        .sqrt(),
                };
                assert!(
                    (found[index] - expected).abs() <= 1e-4,
                    "{statistic:?} at {column}, {row}: {} {expected}",
                    found[index]
                );
            }
        }
    }
}

/// Classes cannot be mixed, and only their most common value is worked out, which keeps them whole numbers.
#[test]
fn classes_take_only_the_most_common_value_which_fractions_have_none_of() {
    let (_folder, at) = folder();
    let classes = at("classes.tif");
    // 10 left of the middle and 30 right of it, with 77 in the one pixel at the top left, on pixels of 10 m.
    test_files::write_codes(&classes, 40, 30);
    for statistic in [Statistic::Mean, Statistic::Median, Statistic::Range] {
        let refused = attempt(statistic, 25.0, &classes).err().unwrap();
        assert!(
            refused.contains("classes, whose values cannot be mixed"),
            "{refused}"
        );
    }
    let (_kept, made) = attempt(Statistic::MostCommon, 25.0, &classes).unwrap();
    assert_eq!(made.info().bands[0].data_type, "Byte");
    let found = values(&made);
    // The one pixel of 77 is outnumbered, and the border between the others stays where it was.
    assert_eq!(found[0], 10.0);
    for row in 0..30 {
        assert_eq!(found[row * 40 + 19], 10.0);
        assert_eq!(found[row * 40 + 22], 30.0);
    }

    let surface = at("surface.tif");
    test_files::write_surface(&surface, (20, 20), 1.0, |column, _| column as f32 + 0.5);
    let refused = attempt(Statistic::MostCommon, 3.0, &surface).err().unwrap();
    assert!(
        refused.contains("whole numbers, such as classes"),
        "{refused}"
    );
}

#[test]
fn a_distance_that_cannot_be_used_is_refused() {
    let (_folder, at) = folder();
    let file = at("surface.tif");
    test_files::write_surface(&file, (50, 40), 2.0, |column, row| (column + row) as f32);
    for (within, message) in [
        (0.0, "a number above 0"),
        (f64::NAN, "a number above 0"),
        (1.5, "less than the side of a pixel, 2 m (6.57 ft)"),
        (500.0, "it reaches at most 100: choose at most 200 m"),
    ] {
        let refused = attempt(Statistic::Mean, within, &file).err().unwrap();
        assert!(refused.contains(message), "{within}: {refused}");
    }
}

/// A value such as the lowest 32-bit number, when the file does not say that it means no data, and one that is infinite.
#[test]
fn a_huge_value_changes_the_mean_and_the_spread_of_the_pixels_near_it_and_of_no_other() {
    let (_folder, at) = folder();
    let (width, height) = (400, 30);
    let ground = |column: usize, row: usize| 100.0 + ((column * 7 + row * 13) % 11) as f32 / 4.0;
    let clean = at("clean.tif");
    test_files::write_surface(&clean, (width, height), 1.0, ground);
    // The first pixel, from which the sums once counted, and one within a row.
    for (huge, places) in [
        (f32::MIN, [(0, 0), (200, 15)]),
        (1e12, [(0, 0), (200, 15)]),
        (f32::INFINITY, [(3, 2), (200, 15)]),
    ] {
        let file = at("huge.tif");
        test_files::write_surface(&file, (width, height), 1.0, |column, row| {
            match places.contains(&(column, row)) {
                true => huge,
                false => ground(column, row),
            }
        });
        for statistic in [Statistic::Mean, Statistic::Spread] {
            let found = values(&attempt(statistic, 3.5, &file).unwrap().1);
            let expected = values(&attempt(statistic, 3.5, &clean).unwrap().1);
            for (index, (found, expected)) in found.iter().zip(&expected).enumerate() {
                let (column, row) = (index % width, index / width);
                let is_near = places.iter().any(|&(x, y): &(usize, usize)| {
                    (x as f64 - column as f64).hypot(y as f64 - row as f64) < 4.0
                });
                assert!(
                    is_near || (found - expected).abs() <= 1e-4,
                    "{statistic:?} of {huge} at {column}, {row}: {found} {expected}"
                );
            }
        }
    }
}
