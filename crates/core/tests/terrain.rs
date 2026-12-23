//! New files that show the shape of the ground, or the colours of a style.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Area, Channel, Classes, Colours, Compression, ConvertOptions, Crs, Cut, Finish, Fit, Layout,
    Light, Named, Numbers, PlacedRaster, Ramp, Range, Raster, Resampling, Rule, Shape, Split,
    Style, Task, Terrain, Window, compute, convert, preview_computed,
};
use tempfile::TempDir;
use test_files::{HEIGHT, Hiding, WIDTH};

const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);

const ALL: [Terrain; 10] = [
    Terrain::Slope { in_percent: false },
    Terrain::Slope { in_percent: true },
    Terrain::Aspect,
    Terrain::Hillshade(Light::USUAL),
    Terrain::Ruggedness,
    Terrain::Roughness,
    Terrain::Position,
    Terrain::ProfileCurvature,
    Terrain::PlanCurvature,
    Terrain::MeanCurvature,
];

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn folder() -> (TempDir, impl Fn(&str) -> PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    (folder, move |name: &str| path.join(name))
}

/// The result is as large as was foretold, and lies alone in its folder.
fn attempt(
    task: &Task,
    file: &Path,
    options: &ConvertOptions,
) -> Result<(TempDir, Raster), String> {
    let folder = tempfile::tempdir().unwrap();
    let result = folder.path().join("result.tif");
    let raster = &Raster::open(file).unwrap();
    let named = [Named { name: "it", raster }];
    let outcome = compute(task, &named, &result, options, &mut go_on);
    let left = fs::read_dir(folder.path()).unwrap().count();
    if let Err(error) = outcome {
        assert_eq!(left, 0);
        return Err(error.to_string());
    }
    assert_eq!(left, 1);
    let made = Raster::open(&result).unwrap();
    let outlook = preview_computed(task, &named, options).unwrap();
    let info = made.info();
    assert_eq!(
        (outlook.width, outlook.height, outlook.bands),
        (info.width, info.height, info.bands.len())
    );
    Ok((folder, made))
}

fn make(terrain: Terrain, file: &Path, options: &ConvertOptions) -> (TempDir, Raster) {
    attempt(
        &Task::Terrain {
            band: 1,
            terrain,
            over: None,
        },
        file,
        options,
    )
    .unwrap()
}

/// The pixels of a band as they are stored, also where none is seen.
fn stored(raster: &Raster, band: usize) -> Vec<f64> {
    let (width, height) = (raster.info().width, raster.info().height);
    let everything = Window {
        x: 0,
        y: 0,
        width,
        height,
    };
    raster.read(band, everything, width, height).unwrap()
}

/// Those of the first band. One without data is not a number.
fn values(raster: &Raster) -> Vec<f64> {
    (stored(raster, 1).into_iter())
        .zip(test_files::visible(&raster.info().path))
        .map(|(value, is_visible)| if is_visible { value } else { f64::NAN })
        .collect()
}

fn find_over(terrain: Terrain, over: Option<f64>, file: &Path) -> Vec<f64> {
    let task = Task::Terrain {
        band: 1,
        terrain,
        over,
    };
    values(&attempt(&task, file, &Default::default()).unwrap().1)
}

fn find(terrain: Terrain, file: &Path) -> Vec<f64> {
    values(&make(terrain, file, &Default::default()).1)
}

/// The shorter way round a circle, in degrees.
fn turn_between(one: f64, other: f64) -> f64 {
    let turn = (one - other).rem_euclid(360.0);
    turn.min(360.0 - turn)
}

fn write_hills(path: &Path) {
    test_files::write_hills(path, 32631, CORNER, (10.0, -10.0));
}

/// Reference: GDAL 3.13.4, which takes a unit of the map for a metre. In this zone that is 0.04% off.
#[test]
fn the_shape_of_the_ground_is_that_of_gdal() {
    let (_folder, at) = folder();
    let file = at("hills.tif");
    write_hills(&file);
    let several = Terrain::Hillshade(Light {
        from_several_sides: true,
        ..Light::USUAL
    });
    let cases: [(Terrain, &str, &[&str], f64); 8] = [
        (ALL[0], "slope", &[], 0.02),
        (ALL[1], "slope", &["-p"], 0.4),
        (ALL[2], "aspect", &[], 0.001),
        // GDAL's are rounded too.
        (ALL[3], "hillshade", &[], 1.0),
        (several, "hillshade", &["-multidirectional"], 1.0),
        (ALL[4], "TRI", &["-alg", "Riley"], 1e-4),
        (ALL[5], "roughness", &[], 1e-4),
        (ALL[6], "TPI", &[], 1e-4),
    ];
    for (terrain, name, options, tolerance) in cases {
        let (own, reference) = (
            find(terrain, &file),
            test_files::gdaldem(&file, name, options),
        );
        let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
        for row in 1..HEIGHT - 1 {
            for column in 1..WIDTH - 1 {
                let index = row * WIDTH + column;
                let away = match terrain {
                    Terrain::Aspect => turn_between(own[index], reference[index]),
                    _ => (own[index] - reference[index]).abs(),
                };
                assert!(away <= tolerance, "{terrain:?} {column}, {row}: {away}");
                lowest = lowest.min(own[index]);
                highest = highest.max(own[index]);
            }
        }
        assert!(
            highest - lowest > tolerance * 50.0,
            "{terrain:?}: nothing to compare"
        );
    }
}

/// So many that the file is read in parts, and several processors share the work.
#[test]
fn no_seams_show_in_a_large_file() {
    let (_folder, at) = folder();
    let file = at("large.tif");
    let (width, height) = (2500, 300);
    // Neighbours have nothing in common, so one that is left out shows.
    let numbers: Vec<f32> = (0..width * height)
        .map(|it| (it * 7919 % 1009) as f32)
        .collect();
    test_files::write_numbers(&file, (width, height), &numbers);
    let reference = test_files::gdaldem(&file, "TRI", &["-alg", "Riley"]);
    let own = find(Terrain::Ruggedness, &file);
    for row in 1..height - 1 {
        for column in 1..width - 1 {
            let index = row * width + column;
            let away = (own[index] - reference[index]).abs();
            assert!(away <= 1e-3, "{column}, {row}: {away}");
        }
    }
}

/// On an even slope every place is like the others, also at the edges and beside a hole.
#[test]
fn the_edges_of_the_data_are_no_cliffs() {
    let (_folder, at) = folder();
    let file = at("plane.tif");
    let heights: Vec<f32> = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| x as f32 * 3.0 + y as f32 * 4.0))
        .collect();
    test_files::write_numbers(&file, (WIDTH, HEIGHT), &heights);
    test_files::set_nodata(&file, test_files::NODATA);
    let holes = [(50, 50), (51, 50), (50, 51), (0, 70)];
    test_files::make_holes(&file, &holes);
    for terrain in ALL {
        // Five units of height for each pixel of one unit, downwards to the top left.
        let expected = match terrain {
            Terrain::Slope { in_percent: true } => 500.0,
            Terrain::Slope { in_percent: false } => 5_f64.atan().to_degrees(),
            Terrain::Aspect => 360.0 - 3_f64.atan2(4.0).to_degrees(),
            Terrain::Hillshade(_) => {
                // The light lies 7 of 25 parts of a right angle off, and the slope faces it.
                let facing = (3.0 + 4.0) / 2_f64.sqrt() / 2_f64.sqrt();
                1.0 + 254.0 * (2_f64.sqrt().recip() + facing) / 26_f64.sqrt()
            }
            Terrain::Ruggedness => (2.0 * (9.0 + 16.0 + 49.0 + 1.0_f64)).sqrt(),
            Terrain::Roughness => 14.0,
            // A plane bends nowhere.
            Terrain::Position
            | Terrain::ProfileCurvature
            | Terrain::PlanCurvature
            | Terrain::MeanCurvature => 0.0,
        };
        let tolerance = match terrain {
            Terrain::Hillshade(_) => 0.5,
            _ => 1e-4,
        };
        for (index, value) in find(terrain, &file).into_iter().enumerate() {
            let place = (index % WIDTH, index / WIDTH);
            if holes.contains(&place) {
                assert!(value.is_nan(), "{terrain:?} {place:?}");
            } else {
                let away = (value - expected).abs();
                assert!(
                    away <= tolerance,
                    "{terrain:?} {place:?}: {value} {expected}"
                );
            }
        }
    }
}

/// Reference: GDAL, told how many metres a degree has there (pyproj 3.7.2, `Geod(ellps="WGS84")`, at 60.05 degrees).
#[test]
fn slopes_in_degrees_of_longitude_are_those_on_the_ground() {
    let (_folder, at) = folder();
    let file = at("hills.tif");
    test_files::write_hills(&file, 4326, (7.0, 60.06), (0.0002, -0.0001));
    let scales = ["-xscale", "55715.780190866", "-yscale", "111413.136797878"];
    let reference = test_files::gdaldem(&file, "slope", &scales);
    let own = find(Terrain::Slope { in_percent: false }, &file);
    for row in 1..HEIGHT - 1 {
        for column in 1..WIDTH - 1 {
            let index = row * WIDTH + column;
            let away = (own[index] - reference[index]).abs();
            assert!(away <= 0.02, "{column}, {row}: {away}");
        }
    }
}

#[test]
fn heights_count_as_what_the_file_measures_them_in() {
    let (_folder, at) = folder();
    let file = at("hills.tif");
    write_hills(&file);
    let slope = Terrain::Slope { in_percent: true };
    let before = find(slope, &file);
    test_files::measure_in_feet(&file);
    for (metres, feet) in before.iter().zip(find(slope, &file)) {
        assert!((metres * 0.3048 - feet).abs() < 1e-3, "{metres} {feet}");
    }
    // An unknown unit could be any length, which matters for a slope and not for the rest.
    let strange = at("strange.tif");
    write_hills(&strange);
    test_files::measure_in(&strange, "cubits");
    for terrain in ALL {
        let outcome = attempt(
            &Task::Terrain {
                band: 1,
                terrain,
                over: None,
            },
            &strange,
            &Default::default(),
        );
        let needs_length = !matches!(
            terrain,
            Terrain::Aspect | Terrain::Ruggedness | Terrain::Roughness | Terrain::Position
        );
        match outcome {
            Ok(_) => assert!(!needs_length, "{terrain:?}"),
            Err(error) => assert!(needs_length && error.contains("cubits"), "{error}"),
        }
    }
    // The others are measured in what the heights are.
    let units: Vec<_> = (ALL.iter())
        .map(|&terrain| {
            let (_folder, made) = make(terrain, &file, &Default::default());
            made.info().bands[0].unit.clone().unwrap_or_default()
        })
        .collect();
    assert_eq!(
        units,
        ["°", "%", "°", "", "ft", "ft", "ft", "1/m", "1/m", "1/m"]
    );
}

#[test]
fn level_ground_falls_in_no_direction() {
    let (_folder, at) = folder();
    let file = at("step.tif");
    // Level, then a step down to the north, then level again.
    let heights: Vec<f32> = (0..12)
        .flat_map(|y| [if y < 6 { 10.0 } else { 20.0 }; 8])
        .collect();
    test_files::write_numbers(&file, (8, 12), &heights);
    for (index, value) in find(Terrain::Aspect, &file).into_iter().enumerate() {
        match index / 8 {
            5 | 6 => assert_eq!(value, 0.0),
            row => assert!(value.is_nan(), "{row}: {value}"),
        }
    }
}

/// North is 0 and not 360, also where the ground falls ever so little to the west of it.
#[test]
fn no_direction_is_a_full_turn() {
    let (_folder, at) = folder();
    let file = at("north.tif");
    let heights: Vec<f64> = (0..64)
        .map(|it| f64::from(it / 8) + f64::from(it % 8) * 1e-9)
        .collect();
    test_files::write_numbers(&file, (8, 8), &heights);
    assert_eq!(find(Terrain::Aspect, &file), [0.0; 64]);
}

/// What lies outside the area to keep still says how steep its edge is.
#[test]
fn part_of_a_file_is_the_same_as_in_the_whole() {
    let (_folder, at) = folder();
    let file = at("hills.tif");
    write_hills(&file);
    let (west, north) = (CORNER.0 + 400.0, CORNER.1 - 300.0);
    let options = ConvertOptions {
        cut: Some(Cut {
            shape: Shape::Area(Area {
                west,
                north,
                east: west + 600.0,
                south: north - 500.0,
            }),
            crs: None,
        }),
        ..Default::default()
    };
    for terrain in ALL {
        let whole = find(terrain, &file);
        let (_folder, part) = make(terrain, &file, &options);
        assert_eq!((part.info().width, part.info().height), (60, 50));
        for (index, value) in values(&part).into_iter().enumerate() {
            let (x, y) = (40 + index % 60, 30 + index / 60);
            assert_eq!(value, whole[y * WIDTH + x], "{terrain:?} {x}, {y}");
        }
    }
}

/// In one step as in two: the ground is measured under the pixels of the result.
#[test]
fn a_slope_in_another_coordinate_system_is_that_of_the_converted_file() {
    let (_folder, at) = folder();
    let (file, converted) = (at("hills.tif"), at("converted.tif"));
    write_hills(&file);
    let options = ConvertOptions {
        crs: Some(Crs::from_epsg(3857).unwrap()),
        resampling: Some(Resampling::Bilinear),
        ..Default::default()
    };
    let source = Raster::open(&file).unwrap();
    convert(&source, &converted, &options, &mut go_on).unwrap();
    let slope = Terrain::Slope { in_percent: true };
    let (_result, made) = make(slope, &file, &options);
    let (one, two) = (values(&made), find(slope, &converted));
    assert_eq!(one.len(), two.len());
    let mut compared = 0;
    for (one, two) in one.into_iter().zip(two) {
        assert_eq!(one.is_nan(), two.is_nan());
        if !one.is_nan() {
            assert!((one - two).abs() < 0.01, "{one} {two}");
            compared += 1;
        }
    }
    assert!(compared > WIDTH * HEIGHT);
}

#[test]
fn a_hillshade_says_with_zero_where_it_has_no_data() {
    let (_folder, at) = folder();
    let file = at("hills.tif");
    write_hills(&file);
    let shade = Terrain::Hillshade(Light::USUAL);
    test_files::make_holes(&file, &[(5, 5)]);
    let (_result, made) = make(shade, &file, &Default::default());
    let band = &made.info().bands[0];
    assert_eq!((band.data_type.as_str(), band.nodata), ("Byte", Some(0.0)));
    let stored = stored(&made, 1);
    let zeros: Vec<_> = (0..stored.len()).filter(|&it| stored[it] == 0.0).collect();
    assert_eq!(zeros, [5 * WIDTH + 5]);
    // JPEG would blur the zeros, so a mask says it.
    let options = ConvertOptions {
        compression: Compression::Jpeg { quality: 90 },
        ..Default::default()
    };
    let (_result, made) = make(shade, &file, &options);
    assert!(made.info().has_mask && made.info().bands[0].nodata.is_none());
    assert!(values(&made)[5 * WIDTH + 5].is_nan());
}

#[test]
fn what_cannot_be_is_refused() {
    let (_folder, at) = folder();
    let file = at("hills.tif");
    write_hills(&file);
    let refusal = |task: &Task, options: &ConvertOptions| match attempt(task, &file, options) {
        Ok(_) => panic!("it is not refused"),
        Err(error) => error,
    };
    let usual = ConvertOptions::default();
    let below = Terrain::Hillshade(Light {
        height: -5.0,
        ..Light::USUAL
    });
    let (band, terrain) = (2, Terrain::Roughness);
    assert!(
        refusal(
            &Task::Terrain {
                band,
                terrain,
                over: None
            },
            &usual
        )
        .contains("band 2")
    );
    let (band, terrain) = (1, below);
    assert!(
        refusal(
            &Task::Terrain {
                band,
                terrain,
                over: None
            },
            &usual
        )
        .contains("light")
    );
    let grey = |band| Task::Colour(Box::new(Style::grey(Channel::new(band, Rule::Extremes))));
    assert!(refusal(&grey(3), &usual).contains("band 3"));
    for options in [
        ConvertOptions {
            numbers: Some(Numbers::Float32),
            ..Default::default()
        },
        ConvertOptions {
            fit: Fit::Stretch(None),
            ..Default::default()
        },
    ] {
        assert!(refusal(&grey(1), &options).contains("8 bits"));
    }
}

fn shown(colours: Colours, file: &Path) -> Style {
    let raster = Raster::open(file).unwrap();
    raster.find_ranges(&colours.into()).unwrap()
}

fn ramp(band: usize, light: Option<Light>) -> Colours {
    Colours::Ramp {
        channel: Channel::new(band, Rule::Extremes),
        ramp: Ramp::Batlow,
        is_reversed: false,
        light,
    }
}

/// The file holds what the drawing shows, pixel by pixel. One that cannot be seen has no colour.
fn assert_as_drawn(style: &Style, file: &Path, has_opacity: bool) {
    let (_result, made) = attempt(
        &Task::Colour(Box::new(style.clone())),
        file,
        &Default::default(),
    )
    .unwrap();
    let info = made.info();
    let roles: Vec<_> = (info.bands.iter())
        .map(|band| band.role.clone().unwrap())
        .collect();
    let all = ["Red", "Green", "Blue", "Alpha"];
    assert_eq!(roles, all[..if has_opacity { 4 } else { 3 }]);
    let placed = PlacedRaster::new(Raster::open(file).unwrap(), None).unwrap();
    let drawing = (placed.draw(style, placed.extent(), info.width, info.height)).unwrap();
    let bands: Vec<_> = (1..=roles.len()).map(|band| stored(&made, band)).collect();
    for (index, drawn) in drawing.picture.rgba.as_chunks::<4>().0.iter().enumerate() {
        let expected = match drawn[3] {
            0 => [0; 4],
            _ => *drawn,
        };
        let part = |band: usize| bands.get(band).map_or(255, |band| band[index] as u8);
        let place = (index % info.width, index / info.width);
        assert_eq!([0, 1, 2, 3].map(part), expected, "{place:?}");
    }
}

#[test]
fn the_colours_of_a_file_are_those_on_the_map() {
    let (_folder, at) = folder();
    let file = at("hills.tif");
    write_hills(&file);
    test_files::make_holes(&file, &[(100, 100), (0, 0)]);
    let light = Light {
        direction: 200.0,
        ..Light::USUAL
    };
    for colours in [
        ramp(1, None),
        ramp(1, Some(light)),
        Colours::Relief { band: 1, light },
    ] {
        assert_as_drawn(&shown(colours, &file), &file, true);
    }
    let mut finished = shown(ramp(1, Some(light)), &file);
    finished.finish = Finish {
        brightness: 20.0,
        saturation: -40.0,
        hidden: vec![Range::new(0.0, 10.0).unwrap()],
        ..Finish::default()
    };
    assert_as_drawn(&finished, &file, true);
}

/// The rows are shared out among several processors, and the shading looks at neighbours.
#[test]
fn the_colours_of_a_large_file_show_no_seams() {
    let (_folder, at) = folder();
    let file = at("large.tif");
    let (width, height) = (2500, 300);
    let numbers: Vec<f32> = (0..width * height)
        .map(|it| (it * 7919 % 1009) as f32 / 100.0)
        .collect();
    test_files::write_numbers(&file, (width, height), &numbers);
    let style = shown(ramp(1, Some(Light::USUAL)), &file);
    assert_as_drawn(&style, &file, true);
}

#[test]
fn colours_need_no_opacity_where_nothing_is_hidden() {
    let (_folder, at) = folder();
    let file = at("numbers.tif");
    let numbers: Vec<u8> = (0..200).collect();
    test_files::write_numbers(&file, (20, 10), &numbers);
    let mut style = shown(ramp(1, None), &file);
    assert_as_drawn(&style, &file, false);
    style.finish.hidden = vec![Range::new(50.0, 60.0).unwrap()];
    assert_as_drawn(&style, &file, true);
}

#[test]
fn palettes_and_classes_keep_their_colours() {
    let (_folder, at) = folder();
    let file = at("classes.tif");
    test_files::write_classes(&file);
    let raster = Raster::open(&file).unwrap();
    assert_as_drawn(&raster.first_style().unwrap(), &file, true);
    let channel = Channel::new(1, Rule::Extremes);
    let mut classes = Classes::new(channel, Split::EqualSteps, 4, Ramp::Batlow);
    classes.classes_mut()[0].colour[3] = 100;
    assert_as_drawn(&shown(Colours::Classes(classes), &file), &file, true);
}

#[test]
fn what_is_half_see_through_stays_so() {
    let (_folder, at) = folder();
    for hiding in [Hiding::Opacity, Hiding::Mask] {
        let file = at("half.tif");
        test_files::write_half_hidden(&file, hiding);
        let style = Raster::open(&file).unwrap().first_style().unwrap();
        assert_as_drawn(&style, &file, true);
    }
    let file = at("five.tif");
    test_files::write_multispectral(&file);
    let style = Raster::open(&file).unwrap().first_style().unwrap();
    assert_as_drawn(&style, &file, true);
}

#[test]
fn colours_can_be_stored_in_any_way() {
    let (_folder, at) = folder();
    let file = at("hills.tif");
    write_hills(&file);
    test_files::make_holes(&file, &[(100, 100)]);
    let task = Task::Colour(Box::new(shown(ramp(1, None), &file)));
    let jpeg = ConvertOptions {
        compression: Compression::Jpeg { quality: 90 },
        ..Default::default()
    };
    let (_result, made) = attempt(&task, &file, &jpeg).unwrap();
    assert_eq!(made.info().bands.len(), 3);
    assert!(made.info().has_mask);
    assert!(values(&made)[100 * WIDTH + 100].is_nan());
    let cloud = ConvertOptions {
        layout: Layout::CloudOptimized,
        ..Default::default()
    };
    let plain = attempt(&task, &file, &Default::default()).unwrap().1;
    let (_result, made) = attempt(&task, &file, &cloud).unwrap();
    for band in 1..=4 {
        assert_eq!(stored(&made, band), stored(&plain, band));
    }
}

/// A sphere bends as much in every direction, by 1 over its radius, and its contour lines are circles around its top.
#[test]
fn a_sphere_has_the_slope_and_the_curvatures_of_a_sphere() {
    let (_folder, at) = folder();
    let file = at("sphere.tif");
    let (radius, pixel, side) = (5000.0_f64, 10.0, 201);
    let middle = (side / 2) as f64;
    let from_top = |column: usize, row: usize| {
        let (east, south) = (
            (column as f64 - middle) * pixel,
            (row as f64 - middle) * pixel,
        );
        east.hypot(south)
    };
    // Less a height, so that 32 bits keep the heights fine enough.
    test_files::write_surface(&file, (side, side), pixel, |column, row| {
        ((radius * radius - from_top(column, row).powi(2)).sqrt() - 4000.0) as f32
    });
    for over in [None, Some(100.0)] {
        let tolerance = match over {
            None => 0.02,
            Some(_) => 0.005,
        };
        let slope = find_over(Terrain::Slope { in_percent: false }, over, &file);
        let aspect = find_over(Terrain::Aspect, over, &file);
        let profile = find_over(Terrain::ProfileCurvature, over, &file);
        let plan = find_over(Terrain::PlanCurvature, over, &file);
        let mean = find_over(Terrain::MeanCurvature, over, &file);
        let mut checked = 0;
        for row in 0..side {
            for column in 0..side {
                let away = from_top(column, row);
                if !(200.0..=800.0).contains(&away) {
                    continue;
                }
                let index = row * side + column;
                let close = |found: f64, expected: f64, what: &str| {
                    let off = (found - expected).abs() / expected;
                    assert!(
                        off <= tolerance,
                        "{what} over {over:?} at {column}, {row}: {found}, {expected}"
                    );
                };
                close(slope[index], (away / radius).asin().to_degrees(), "slope");
                close(profile[index], radius.recip(), "profile");
                close(plan[index], away.recip(), "plan");
                close(mean[index], radius.recip(), "mean");
                checked += 1;
            }
        }
        assert!(checked > 10_000, "{checked}");
        // The ground falls away from the top: east of it to the east, north of it to the north.
        let east_of_top = (side / 2) * side + side / 2 + 40;
        let north_of_top = (side / 2 - 40) * side + side / 2;
        assert!(turn_between(aspect[east_of_top], 90.0) < 0.01, "{over:?}");
        assert!(turn_between(aspect[north_of_top], 0.0) < 0.01, "{over:?}");
    }
}

/// Pixels that are longer than wide, and turned from north, bend the same sphere: the curvatures are those of the ground,
/// whichever way the rows run.
#[test]
fn a_sphere_on_turned_oblong_pixels_has_the_curvatures_of_a_sphere() {
    let (_folder, at) = folder();
    let file = at("turned-sphere.tif");
    let (radius, (width, height)) = (5000.0_f64, (161, 241));
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    // Each column 8 m on, each row 5 m on, both turned 30 degrees anticlockwise.
    let transform = [
        500_000.0,
        8.0 * cos,
        5.0 * sin,
        4_000_000.0,
        8.0 * sin,
        -5.0 * cos,
    ];
    let place = |column: usize, row: usize| {
        let (column, row) = (column as f64 + 0.5, row as f64 + 0.5);
        (
            transform[0] + column * transform[1] + row * transform[2],
            transform[3] + column * transform[4] + row * transform[5],
        )
    };
    let top = place(width / 2, height / 2);
    let from_top = |column: usize, row: usize| {
        let (east, north) = place(column, row);
        (east - top.0, north - top.1)
    };
    test_files::write_surface(&file, (width, height), 1.0, |column, row| {
        let (east, north) = from_top(column, row);
        ((radius * radius - east * east - north * north).sqrt() - 4900.0) as f32
    });
    let mut dataset = gdal::Dataset::open_ex(
        &file,
        gdal::DatasetOptions {
            open_flags: gdal::GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    dataset.set_geo_transform(&transform).unwrap();
    dataset.close().unwrap();
    for over in [None, Some(100.0)] {
        let aspect = find_over(Terrain::Aspect, over, &file);
        let profile = find_over(Terrain::ProfileCurvature, over, &file);
        let plan = find_over(Terrain::PlanCurvature, over, &file);
        let mean = find_over(Terrain::MeanCurvature, over, &file);
        let mut checked = 0;
        for row in 0..height {
            for column in 0..width {
                let (east, north) = from_top(column, row);
                let away = east.hypot(north);
                if !(150.0..=450.0).contains(&away) {
                    continue;
                }
                let index = row * width + column;
                let close = |found: f64, expected: f64, what: &str| {
                    let off = (found - expected).abs() / expected;
                    assert!(
                        off <= 0.02,
                        "{what} over {over:?} at {column}, {row}: {found}, {expected}"
                    );
                };
                close(profile[index], radius.recip(), "profile");
                close(plan[index], away.recip(), "plan");
                close(mean[index], radius.recip(), "mean");
                // The ground falls away from the top.
                let downhill = east.atan2(north).to_degrees();
                assert!(
                    turn_between(aspect[index], downhill) < 0.5,
                    "aspect over {over:?} at {column}, {row}: {}, {downhill}",
                    aspect[index]
                );
                checked += 1;
            }
        }
        assert!(checked > 10_000, "{checked}");
    }
}

/// A hollow is a sphere turned over, and bends the other way.
#[test]
fn a_hollow_bends_below_zero_and_a_plane_not_at_all() {
    let (_folder, at) = folder();
    let file = at("hollow.tif");
    let (radius, side) = (2000.0_f64, 101);
    let middle = (side / 2) as f64;
    test_files::write_surface(&file, (side, side), 5.0, |column, row| {
        let away = ((column as f64 - middle) * 5.0).hypot((row as f64 - middle) * 5.0);
        (radius - (radius * radius - away * away).sqrt()) as f32
    });
    let away_from_bottom = (side / 2) * side + side / 2 + 20;
    for terrain in [
        Terrain::ProfileCurvature,
        Terrain::PlanCurvature,
        Terrain::MeanCurvature,
    ] {
        let found = find_over(terrain, Some(25.0), &file)[away_from_bottom];
        assert!(found < 0.0, "{terrain:?}: {found}");
    }
}

/// Over a distance, each pixel has the slope of the plane that fits the heights of its window best, which for a whole window
/// comes from the sums of the heights times how far they lie to the right and down. A file worked out in pieces shows no seams.
#[test]
fn a_slope_over_a_distance_is_that_of_the_plane_that_fits_best_also_in_a_large_file() {
    let (_folder, at) = folder();
    let file = at("large.tif");
    let (width, height, reach) = (2500, 700, 3);
    let surface = |column: usize, row: usize| {
        let (x, y) = (column as f64, row as f64);
        // Bumps of their own at every pixel, so that a window that misses some shows.
        let bump = ((column * 7919 + row * 104_729) % 1009) as f64 / 1009.0;
        (100.0 + 30.0 * (x / 37.0).sin() + 20.0 * (y / 53.0).cos() + bump) as f32
    };
    test_files::write_surface(&file, (width, height), 2.0, surface);
    let found = find_over(Terrain::Slope { in_percent: true }, Some(6.0), &file);
    let side = (2 * reach + 1) as f64;
    let squares: f64 = (1..=reach).map(|step| 2.0 * (step * step) as f64).sum();
    let expected = |column: usize, row: usize| {
        let (mut right, mut down) = (0.0, 0.0);
        for v in 0..=2 * reach {
            for u in 0..=2 * reach {
                let height = f64::from(surface(column + u - reach, row + v - reach));
                right += height * (u as f64 - reach as f64);
                down += height * (v as f64 - reach as f64);
            }
        }
        // At the middle of a zone of UTM, a metre of the map is 0.9996 on the ground.
        let rise = |sum: f64| sum / (side * squares) / (2.0 / 0.9996);
        rise(right).hypot(rise(down)) * 100.0
    };
    let check = |column: usize, row: usize| {
        let (value, expected) = (found[row * width + column], expected(column, row));
        let off = (value - expected).abs() / expected;
        assert!(off <= 1e-5, "{column}, {row}: {value}, {expected}");
    };
    for row in reach..height - reach {
        for column in [reach, 1023, 1024, 1025, width / 2, width - reach - 1] {
            check(column, row);
        }
    }
    for row in (reach..height - reach).step_by(37) {
        for column in reach..width - reach {
            check(column, row);
        }
    }
}

/// A pixel without data has none, and those around it have a slope from the others. At the edge of the file there are fewer.
#[test]
fn a_slope_over_a_distance_leaves_out_what_has_no_data() {
    let (_folder, at) = folder();
    let file = at("tilted.tif");
    let (width, height) = (60, 40);
    test_files::write_surface(&file, (width, height), 1.0, |column, row| {
        match (column, row) {
            (20..=22, 15..=17) => f32::NAN,
            _ => 0.5 * column as f32,
        }
    });
    let found = find_over(Terrain::Slope { in_percent: true }, Some(4.0), &file);
    for (index, &value) in found.iter().enumerate() {
        let (column, row) = (index % width, index / width);
        match (column, row) {
            (20..=22, 15..=17) => assert!(value.is_nan(), "{column}, {row}"),
            _ => assert!(
                (value - 50.0 * 0.9996).abs() < 1e-3,
                "{column}, {row}: {value}"
            ),
        }
    }
}

#[test]
fn a_distance_that_cannot_be_fitted_is_refused() {
    let (_folder, at) = folder();
    let file = at("tilted.tif");
    test_files::write_surface(&file, (50, 50), 2.0, |column, _| column as f32);
    let refusal = |terrain: Terrain, over: f64| {
        let task = Task::Terrain {
            band: 1,
            terrain,
            over: Some(over),
        };
        match attempt(&task, &file, &Default::default()) {
            Ok(_) => panic!("over {over} m is not refused"),
            Err(error) => error,
        }
    };
    let slope = Terrain::Slope { in_percent: false };
    let small = refusal(slope, 1.5);
    assert!(
        small.contains("less than the side of a pixel, 2 m"),
        "{small}"
    );
    assert!(refusal(slope, 0.0).contains("above 0"));
    let far = refusal(slope, 250.0);
    assert!(
        far.contains("125 pixels") && far.contains("at most 200 m"),
        "{far}"
    );
    assert!(refusal(Terrain::Roughness, 10.0).contains("only slope"));
}
