//! Filling from around, raising, multiplying, smoothing, levelling, copying from another file, and the strokes of a brush.

use std::collections::HashSet;

use super::*;

const SIDE: (usize, usize) = (1100, 700);

/// Varied heights over several pieces, with nodata -9999 and no position.
fn write_ground(path: &Path) {
    let values: Vec<f32> = (0..SIDE.0 * SIDE.1)
        .map(|index| {
            let (x, y) = (index % SIDE.0, index / SIDE.0);
            ((x * 7 + y * 13) % 251) as f32 + x as f32 * 0.01
        })
        .collect();
    test_files::write_numbers(path, SIDE, &values);
    test_files::set_nodata(path, NODATA);
}

type Drawn = fn(&[(f64, f64)]) -> Spot;

/// Pixels from `west` to `east` and from `north` to `south`, without the last ones, drawn as [`outline`] or [`placed`] does.
fn rectangle(
    draw: Drawn,
    (west, north): (usize, usize),
    (east, south): (usize, usize),
) -> (Spot, Vec<(usize, usize)>) {
    let (west, north, east, south) = (west as f64, north as f64, east as f64, south as f64);
    let spot = draw(&[(west, north), (east, north), (east, south), (west, south)]);
    let pixels = (north as usize..south as usize)
        .flat_map(|y| (west as usize..east as usize).map(move |x| (x, y)))
        .collect();
    (spot, pixels)
}

fn change(spot: Spot, change: Change) -> Edit {
    Edit {
        spot,
        bands: Vec::new(),
        change,
    }
}

fn fill(spot: Spot, distance: Option<usize>, only_gaps: bool) -> Edit {
    change(
        spot,
        Change::Fill {
            distance,
            only_gaps,
            smoothing: None,
        },
    )
}

#[test]
fn filled_pixels_get_what_gdal_fills_them_with_also_across_pieces() {
    let (folder, path) = folder_with(write_ground);
    let before = saved(&path, 1);
    // Across the edges of pieces, which are at least 512 pixels wide.
    let (spot, pixels) = rectangle(outline, (480, 300), (600, 540));
    let mut editing = start(&path);
    let edited = edit(&mut editing, &fill(spot, Some(70), false));
    assert_eq!(
        (edited.pixels, edited.out_of_reach),
        (pixels.len() as u64, 0)
    );
    let now = unsaved(&editing, 1);

    let holed = folder.path().join("holed.tif");
    fs::copy(&path, &holed).unwrap();
    test_files::make_holes(&holed, &pixels);
    let expected = test_files::gdal_fill(&holed, 70.0);
    let filled: HashSet<_> = pixels.into_iter().collect();
    for (index, (&now, &before)) in now.iter().zip(&before).enumerate() {
        let (x, y) = (index % SIDE.0, index / SIDE.0);
        match filled.contains(&(x, y)) {
            // Float32 holds about 7 digits.
            true => assert!(
                (now - expected[index]).abs() < 1e-3,
                "{x}, {y}: {now} {}",
                expected[index]
            ),
            false => assert_eq!(now, before, "{x}, {y}"),
        }
    }
}

#[test]
fn smoothing_what_is_filled_changes_only_that_also_across_pieces() {
    let (_folder, path) = folder_with(write_ground);
    let before = saved(&path, 1);
    let (spot, chosen) = rectangle(outline, (480, 460), (560, 540));
    let mut editing = start(&path);
    let mut filled = |smoothing| {
        let asked = Change::Fill {
            // Just far enough, so that the margin for smoothing is needed too.
            distance: Some(46),
            only_gaps: false,
            smoothing,
        };
        let edited = edit(&mut editing, &change(spot.clone(), asked));
        assert_eq!(edited.pixels, chosen.len() as u64);
        let now = unsaved(&editing, 1);
        editing.undo();
        now
    };
    let radius = 5;
    let (plain, smooth) = (filled(None), filled(Some(radius)));
    let sigma = radius as f64 / 2.0;
    let mut changed = 0;
    for (index, &value) in smooth.iter().enumerate() {
        let (x, y) = (index % SIDE.0, index / SIDE.0);
        if !((480..560).contains(&x) && (460..540).contains(&y)) {
            assert_eq!(value, before[index], "{x}, {y}");
            continue;
        }
        let (mut sum, mut total) = (0.0, 0.0);
        for row in y - radius..=y + radius {
            for column in x - radius..=x + radius {
                let distance = column.abs_diff(x).pow(2) + row.abs_diff(y).pow(2);
                let weight = (-(distance as f64) / (2.0 * sigma * sigma)).exp();
                sum += plain[row * SIDE.0 + column] * weight;
                total += weight;
            }
        }
        assert!((value - sum / total).abs() < 1e-3, "{x}, {y}: {value}");
        changed += usize::from(value != plain[index]);
    }
    assert!(changed > chosen.len() / 2, "{changed}");
}

#[test]
fn filling_only_gaps_leaves_the_data_and_everything_can_only_have_its_gaps_filled() {
    let (folder, path) = folder_with(|path| test_files::write(path, "DEFLATE"));
    let holes = [(10, 10), (11, 10), (150, 100), (299, 199), (0, 0)];
    test_files::make_holes(&path, &holes);
    let before = saved(&path, 1);
    let reference = folder.path().join("reference.tif");
    fs::copy(&path, &reference).unwrap();
    let expected = test_files::gdal_fill(&reference, 100.0);

    let mut editing = start(&path);
    // Without only_gaps, which "Everywhere" cannot do without.
    let edited = edit(&mut editing, &fill(Spot::Everywhere, None, false));
    assert_eq!(edited.out_of_reach, 0);
    let now = unsaved(&editing, 1);
    for (index, (&now, &before)) in now.iter().zip(&before).enumerate() {
        match before == NODATA {
            true => assert!((now - expected[index]).abs() < 1e-3, "{index}"),
            false => assert_eq!(now, before, "{index}"),
        }
    }

    // In a drawn outline, only its gaps.
    editing.undo();
    let (spot, _) = rectangle(placed, (5, 5), (20, 20));
    let edited = edit(&mut editing, &fill(spot, None, true));
    // Two gaps lie inside.
    assert_eq!(edited.pixels, 2);
    let now = unsaved(&editing, 1);
    assert!((now[10 * WIDTH + 10] - expected[10 * WIDTH + 10]).abs() < 1e-3);
    assert_eq!(now[100 * WIDTH + 150], NODATA);
    assert_eq!(now[9 * WIDTH + 10], before[9 * WIDTH + 10]);
}

#[test]
fn filled_pixels_that_were_hidden_are_shown_and_those_out_of_reach_stay_hidden() {
    for hiding in [Hiding::Mask, Hiding::Opacity] {
        let (_folder, path) = folder_with(|path| test_files::write_half_hidden(path, hiding));
        let mut editing = start(&path);
        let edited = edit(&mut editing, &fill(Spot::Everywhere, Some(5), true));
        // The hidden half is 150 columns wide, and the data begins at its edge.
        let half = (WIDTH / 2) as u64;
        assert_eq!(
            edited.out_of_reach,
            (half - 5) * HEIGHT as u64,
            "{hiding:?}"
        );
        save(&mut editing);
        let visible = test_files::visible(&path);
        let values = saved(&path, 1);
        for x in [0, 144, 145, 149] {
            assert_eq!(visible[x], x >= 145, "{hiding:?} {x}");
        }
        // The nearest data in each quarter lies in the first column with data, which holds 100.
        assert_eq!(values[149], 100.0, "{hiding:?}");
        assert_eq!(values[144], 60_000.0, "{hiding:?}");
    }
}

#[test]
fn raising_and_multiplying_change_what_pixels_mean_and_cut_off_what_does_not_fit() {
    let (_folder, path) = folder_with(|path| {
        test_files::write_numbers(path, (20, 10), &[1_i16; 200]);
        test_files::describe_band(path);
    });
    let (scale, offset) = test_files::meaning(&path, 1);
    let mut editing = start(&path);
    // One pixel is far up already.
    edit(
        &mut editing,
        &set(
            Spot::Pixel { column: 0, row: 0 },
            &[32_000.0 * scale + offset],
        ),
    );
    let edited = edit(
        &mut editing,
        &change(Spot::Everywhere, Change::Add(vec![1000.0 * scale])),
    );
    assert_eq!(edited.cut_off, 1);
    let now = unsaved(&editing, 1);
    assert_eq!((now[0], now[1]), (32_767.0, 1001.0));

    // What the pixels mean is multiplied, not what the file stores: (1001 * 0.1 - 20) * 2 = 160.2, stored as 1802.
    let (spot, _) = rectangle(outline, (1, 0), (2, 1));
    let edited = edit(&mut editing, &change(spot, Change::Multiply(vec![2.0])));
    assert_eq!(edited.cut_off, 0);
    let now = unsaved(&editing, 1);
    assert_eq!((now[1], now[2]), (1802.0, 1001.0));
}

#[test]
fn raising_leaves_pixels_without_data_and_steps_over_the_nodata_value() {
    let (_folder, path) = heights();
    test_files::make_holes(&path, &[(1, 0)]);
    let before = saved(&path, 1);
    let mut editing = start(&path);
    // The first pixel holds 0. Lowered by 9999 it would be the nodata value.
    let edited = edit(
        &mut editing,
        &change(Spot::Everywhere, Change::Add(vec![NODATA])),
    );
    assert_eq!(edited.cut_off, 0);
    let now = unsaved(&editing, 1);
    assert_eq!(now[1], NODATA);
    assert!(
        now[0] != NODATA && (now[0] - NODATA).abs() < 1e-3,
        "{}",
        now[0]
    );
    assert_eq!(now[2], before[2] + NODATA);
}

/// Each pixel of `part` worked out by itself, as smoothing is described.
fn smoothed_by_hand(values: &[f64], width: usize, radius: usize, (x, y): (usize, usize)) -> f64 {
    let height = values.len() / width;
    let sigma = radius as f64 / 2.0;
    let (mut sum, mut total) = (0.0, 0.0);
    for other_y in y.saturating_sub(radius)..(y + radius + 1).min(height) {
        for other_x in x.saturating_sub(radius)..(x + radius + 1).min(width) {
            let value = values[other_y * width + other_x];
            if value == NODATA {
                continue;
            }
            let (dx, dy) = (other_x.abs_diff(x), other_y.abs_diff(y));
            let weight = (-((dx * dx + dy * dy) as f64) / (2.0 * sigma * sigma)).exp();
            sum += value * weight;
            total += weight;
        }
    }
    sum / total
}

#[test]
fn smoothing_gives_each_pixel_the_weighted_mean_of_those_around_it_also_across_pieces() {
    let (_folder, path) = folder_with(write_ground);
    let (spot, pixels) = rectangle(outline, (500, 330), (560, 380));
    test_files::make_holes(&path, &[(520, 350), (600, 360)]);
    let before = saved(&path, 1);
    let mut editing = start(&path);
    edit(&mut editing, &change(spot, Change::Smooth { radius: 6 }));
    let now = unsaved(&editing, 1);
    let all = before.clone();
    for (index, (&now, &before)) in now.iter().zip(&before).enumerate() {
        let (x, y) = (index % SIDE.0, index / SIDE.0);
        match pixels.contains(&(x, y)) && before != NODATA {
            true => {
                let expected = smoothed_by_hand(&all, SIDE.0, 6, (x, y));
                assert!((now - expected).abs() < 1e-3, "{x}, {y}: {now} {expected}");
            }
            false => assert_eq!(now, before, "{x}, {y}"),
        }
    }
}

#[test]
fn a_brush_stroke_changes_the_pixels_near_its_line() {
    let (_folder, path) = heights();
    let mut editing = start(&path);
    // In columns and rows, where pixels are 10 metres wide and the top left corner lies at (500000, 4983000).
    let stroke = |line: &[(f64, f64)], radius| Spot::Stroke {
        line: (line.iter())
            .map(|(x, y)| (500_000.0 + 10.0 * x, 4_983_000.0 - 10.0 * y))
            .collect(),
        crs: None,
        radius,
    };
    // A click: the middles at most 3 pixels from that of pixel 10, 10.
    let edited = edit(&mut editing, &set(stroke(&[(10.5, 10.5)], 3.0), &[1.0]));
    assert_eq!(edited.pixels, 29);
    let edited = edit(
        &mut editing,
        &set(stroke(&[(50.5, 20.5), (80.5, 20.5)], 2.0), &[2.0]),
    );
    // Rows at 0 and 2 from the line, then 1 from it: 31, 31 + 4 and 31 + 2 pixels.
    assert_eq!(edited.pixels, 2 * 31 + 35 + 2 * 33);
    let now = unsaved(&editing, 1);
    assert_eq!(now[20 * WIDTH + 60], 2.0);
    assert_eq!(now[22 * WIDTH + 60], 2.0);
    assert!(now[23 * WIDTH + 60] != 2.0);
    // The same line drawn on a map in degrees.
    let (utm, degrees) = (
        Crs::from_epsg(32631).unwrap(),
        Crs::from_epsg(4326).unwrap(),
    );
    let ends = [(500_505.0, 4_982_795.0), (500_805.0, 4_982_795.0)];
    let ends = geotiffy_core::convert_points(&utm, &degrees, &ends).unwrap();
    let drawn = Spot::Stroke {
        line: ends.into_iter().map(Option::unwrap).collect(),
        crs: Some(degrees),
        // Not 2, since converting moves the line by a little, and whole rows lie 2 pixels from it.
        radius: 2.5,
    };
    let edited = edit(&mut editing, &set(drawn, &[4.0]));
    // Rows at 0, 1 and 2 from the line: 31 + 4, 31 + 4 and 31 + 2 pixels.
    assert_eq!(edited.pixels, 35 + 2 * 35 + 2 * 33);
    assert_eq!(unsaved(&editing, 1)[22 * WIDTH + 60], 4.0);
    // Partly outside the file, and wholly.
    let edited = edit(
        &mut editing,
        &set(stroke(&[(-1.5, 0.5), (1.5, 0.5)], 1.0), &[3.0]),
    );
    assert_eq!(edited.pixels, 3 + 2);
    let error = failure(&mut editing, &set(stroke(&[(-10.0, -10.0)], 2.0), &[3.0]));
    assert!(error.contains("outside the file"), "{error}");
    let error = failure(&mut editing, &set(stroke(&[(5.0, 5.0)], 0.0), &[3.0]));
    assert!(error.contains("radius above 0"), "{error}");
}

#[test]
fn edits_that_cannot_work_out_new_values_are_errors_and_change_nothing() {
    let (_folder, path) = heights();
    test_files::make_holes(&path, &[(0, 0), (1, 0), (0, 1), (1, 1)]);
    let mut editing = start(&path);
    let (holes, _) = rectangle(placed, (0, 0), (2, 2));
    for (asked, part) in [
        (Change::Smooth { radius: 1 }, "hold no data"),
        (Change::Add(vec![1.0]), "hold no data"),
        (Change::Smooth { radius: 0 }, "from 1 to 50"),
        (Change::Smooth { radius: 51 }, "from 1 to 50"),
        (
            Change::Fill {
                distance: None,
                only_gaps: true,
                smoothing: Some(51),
            },
            "from 1 to 50",
        ),
        (
            Change::Add(vec![1.0, 2.0]),
            "2 values are given for 1 bands",
        ),
        (Change::Multiply(vec![f64::NAN]), "not a number"),
        (
            Change::Fill {
                distance: Some(0),
                only_gaps: false,
                smoothing: None,
            },
            "from 1 to 1000",
        ),
        (
            Change::Fill {
                distance: Some(1001),
                only_gaps: false,
                smoothing: None,
            },
            "from 1 to 1000",
        ),
    ] {
        let error = failure(&mut editing, &change(holes.clone(), asked));
        assert!(error.contains(part), "{error}");
    }
    let (wide, _) = rectangle(placed, (100, 50), (200, 150));
    let error = failure(&mut editing, &fill(wide.clone(), None, true));
    assert!(error.contains("no gaps to fill"), "{error}");
    assert!(!editing.can_undo());
    edit(&mut editing, &remove(wide));
    let before = unsaved(&editing, 1);
    let (inner, _) = rectangle(placed, (120, 70), (180, 130));
    let error = failure(&mut editing, &fill(inner, Some(1), true));
    assert!(error.contains("no data lies near enough"), "{error}");
    assert_eq!(unsaved(&editing, 1), before);

    let (_folder, path) = folder_with(test_files::write_classes);
    let mut editing = start(&path);
    let error = failure(
        &mut editing,
        &change(Spot::Everywhere, Change::Smooth { radius: 2 }),
    );
    assert!(error.contains("classes"), "{error}");
    let smoothly = Change::Fill {
        distance: None,
        only_gaps: true,
        smoothing: Some(2),
    };
    let error = failure(&mut editing, &change(Spot::Everywhere, smoothly));
    assert!(error.contains("classes"), "{error}");
    // Classes are filled with the nearest value, never one between.
    let (spot, _) = rectangle(outline, (10, 10), (15, 11));
    edit(&mut editing, &fill(spot, None, false));
    let now = unsaved(&editing, 1);
    assert!(now.iter().all(|&value| value == 10.0 || value == 90.0));

    let (_folder, path) = folder_with(|path| test_files::write_half_hidden(path, Hiding::Opacity));
    let mut editing = start(&path);
    let opacity = Edit {
        spot: Spot::Everywhere,
        bands: vec![2],
        change: Change::Add(vec![1.0]),
    };
    let error = failure(&mut editing, &opacity);
    assert!(error.contains("how opaque"), "{error}");
}

/// A tilted plane with a building on it, across the edges of pieces, a gap in the building and one beside it.
fn write_building(path: &Path) {
    let values: Vec<f32> = (0..SIDE.0 * SIDE.1)
        .map(|index| {
            let (x, y) = (index % SIDE.0, index / SIDE.0);
            let ground = 100.0 + 0.2 * x as f64 - 0.1 * y as f64;
            match (x, y) {
                (520, 400) | (479, 400) => NODATA as f32,
                (480..600, 300..540) => (ground + 30.0) as f32,
                _ => ground as f32,
            }
        })
        .collect();
    test_files::write_numbers(path, SIDE, &values);
    test_files::set_nodata(path, NODATA);
}

#[test]
fn levelling_gives_the_chosen_pixels_the_plane_or_the_lowest_of_the_ground_around() {
    let (_folder, path) = folder_with(write_building);
    let before = saved(&path, 1);
    let ground = |x: usize, y: usize| 100.0 + 0.2 * x as f64 - 0.1 * y as f64;
    let (spot, pixels) = rectangle(outline, (480, 300), (600, 540));
    let building: HashSet<_> = pixels.into_iter().collect();
    for (level, expected) in [
        (Level::Plane, &ground as &dyn Fn(usize, usize) -> f64),
        // The lowest pixel around is beside the corner at the bottom left.
        (Level::Lowest, &|_, _| ground(479, 540)),
    ] {
        let mut editing = start(&path);
        let edited = edit(&mut editing, &change(spot.clone(), Change::Level(level)));
        assert_eq!(edited.pixels, building.len() as u64);
        let now = unsaved(&editing, 1);
        for (index, (&now, &before)) in now.iter().zip(&before).enumerate() {
            let (x, y) = (index % SIDE.0, index / SIDE.0);
            if (x, y) == (520, 400) {
                assert_eq!(now, NODATA, "the gap stays");
            } else if building.contains(&(x, y)) {
                assert!(
                    (now - expected(x, y)).abs() < 1e-3,
                    "{level:?} at {x}, {y}: {now}"
                );
            } else {
                assert_eq!(now.to_bits(), before.to_bits(), "{level:?} at {x}, {y}");
            }
        }
    }

    // One pixel takes the eight around it.
    let mut editing = start(&path);
    let pixel = Spot::Pixel {
        column: 700,
        row: 100,
    };
    edit(&mut editing, &set(pixel.clone(), &[500.0]));
    edit(&mut editing, &change(pixel, Change::Level(Level::Plane)));
    let now = unsaved(&editing, 1)[100 * SIDE.0 + 700];
    assert!((now - ground(700, 100)).abs() < 1e-3, "{now}");

    // The first row has only the second around it, which says nothing of how the ground tilts down.
    let (row, _) = rectangle(outline, (0, 0), (SIDE.0, 1));
    for (spot, level, message) in [
        (row.clone(), Level::Plane, "lie on one line"),
        (Spot::Everywhere, Level::Lowest, "every pixel is chosen"),
    ] {
        let refused = failure(&mut editing, &change(spot, Change::Level(level)));
        assert!(refused.contains(message), "{refused}");
    }
    edit(&mut editing, &change(row, Change::Level(Level::Lowest)));
}

/// Where [`placed`] puts the pixels, in UTM zone 31 north.
const PLACED: [f64; 6] = [500_000.0, 10.0, 0.0, 4_983_000.0, 0.0, -10.0];

/// How much higher than 5 m below the ground [`write_survey_in_feet`] lies, so that the differences around the building have
/// a median that only the right pixels give.
fn wobble(x: usize, y: usize) -> f64 {
    [-1.0, 0.0, 1.0][(x + y) % 3]
}

/// The ground of [`write_building`] 5 m lower and wobbling, in feet, as another survey of part of it: it starts 10 pixels left
/// of the building and 10 above it, ends 10 pixels short of its right side and 10 below it, and has a gap of its own.
fn write_survey_in_feet(path: &Path) {
    let (corner, size) = ((470, 290), (120, 260));
    let values: Vec<f32> = (0..size.0 * size.1)
        .map(|index| {
            let (x, y) = (corner.0 + index % size.0, corner.1 + index / size.0);
            match (x, y) {
                (500, 350) => NODATA as f32,
                _ => {
                    ((100.0 + 0.2 * x as f64 - 0.1 * y as f64 - 5.0 + wobble(x, y)) / 0.3048) as f32
                }
            }
        })
        .collect();
    test_files::write_numbers(path, size, &values);
    test_files::set_nodata(path, NODATA);
    let [x, across, _, y, _, down] = PLACED;
    let moved = [
        x + across * corner.0 as f64,
        across,
        0.0,
        y + down * corner.1 as f64,
        0.0,
        down,
    ];
    test_files::lie_at(path, 32631, &moved);
    test_files::measure_in(path, "ft");
}

#[test]
fn copying_brings_the_values_of_another_file_onto_the_chosen_pixels_and_can_meet_the_heights_at_the_edge()
 {
    let (folder, path) = folder_with(|path| {
        write_building(path);
        test_files::lie_at(path, 32631, &PLACED);
        test_files::measure_in(path, "m");
    });
    let survey = folder.path().join("survey.tif");
    write_survey_in_feet(&survey);
    let before = saved(&path, 1);
    let ground = |x: usize, y: usize| 100.0 + 0.2 * x as f64 - 0.1 * y as f64;
    let (spot, pixels) = rectangle(placed, (480, 300), (600, 540));
    let building: HashSet<_> = pixels.into_iter().collect();
    let copy = |meets_edge| Change::CopyFrom {
        file: survey.clone(),
        bands: Vec::new(),
        meets_edge,
    };
    // Its last ten columns, and the gap of the survey.
    let uncovered = 10 * 240 + 1;
    for (meets_edge, lower) in [(false, 5.0), (true, 0.0)] {
        let mut editing = start(&path);
        let edited = edit(&mut editing, &change(spot.clone(), copy(meets_edge)));
        assert_eq!(edited.pixels, building.len() as u64);
        assert_eq!(edited.out_of_reach, uncovered);
        match meets_edge {
            // Only the pixels around the building that the survey covers count, and the gap beside it does not.
            true => assert!(
                (edited.shifted[0] - 5.0).abs() < 1e-3,
                "{:?}",
                edited.shifted
            ),
            false => assert!(edited.shifted.is_empty(), "{:?}", edited.shifted),
        }
        let now = unsaved(&editing, 1);
        for (index, (&now, &before)) in now.iter().zip(&before).enumerate() {
            let (x, y) = (index % SIDE.0, index / SIDE.0);
            if building.contains(&(x, y)) && x < 590 && (x, y) != (500, 350) {
                // The gap of the building gets data too.
                let expected = ground(x, y) - lower + wobble(x, y);
                assert!(
                    (now - expected).abs() < 1e-3,
                    "{meets_edge} at {x}, {y}: {now}"
                );
            } else {
                assert_eq!(now.to_bits(), before.to_bits(), "{meets_edge} at {x}, {y}");
            }
        }
    }

    let mut editing = start(&path);
    let far = Spot::Pixel {
        column: 1000,
        row: 650,
    };
    for (edit, message) in [
        (
            change(Spot::Everywhere, copy(true)),
            "every pixel is chosen",
        ),
        (
            change(far.clone(), copy(false)),
            "the other file has no data where the pixels are",
        ),
        (
            change(far, copy(true)),
            "no pixel around the chosen ones has data in both files",
        ),
        (
            change(
                spot.clone(),
                Change::CopyFrom {
                    file: survey.clone(),
                    bands: vec![2],
                    meets_edge: false,
                },
            ),
            "has 1 band, and no band 2",
        ),
    ] {
        let refused = failure(&mut editing, &edit);
        assert!(refused.contains(message), "{refused}");
    }
    test_files::measure_in(&survey, "%");
    let refused = failure(&mut editing, &change(spot, copy(false)));
    assert!(refused.contains("give them the same unit"), "{refused}");
    assert!(!editing.can_undo());
}

/// The ground of [`write_building`], placed, with a spike, a pit, four spikes together across the edges of pieces, a bump too low
/// to stand out, a gap beside the spike, a wall that ends where the engine works out the first 1024 columns, and a spike beyond.
fn write_spiky(path: &Path) {
    let values: Vec<f32> = (0..SIDE.0 * SIDE.1)
        .map(|index| {
            let (x, y) = (index % SIDE.0, index / SIDE.0);
            let ground = 100.0 + 0.2 * x as f64 - 0.1 * y as f64;
            match (x, y) {
                (520, 400) | (479, 400) | (301, 200) => NODATA as f32,
                (480..600, 300..540) => (ground + 30.0) as f32,
                (300, 200) => (ground + 20.0) as f32,
                (800, 500) => (ground - 15.0) as f32,
                (511..513, 600..602) => (ground + 25.0) as f32,
                (100, 100) => (ground + 3.0) as f32,
                (1014..1024, 380..420) => (ground + 30.0) as f32,
                (1050, 100) => (ground + 20.0) as f32,
                _ => ground as f32,
            }
        })
        .collect();
    test_files::write_numbers(path, SIDE, &values);
    test_files::set_nodata(path, NODATA);
    test_files::lie_at(path, 32631, &PLACED);
}

/// The pixels with data whose value lies more than `by` from the median of those with data within 2.5 pixels, by hand.
fn spikes_by_hand(values: &[f64], by: f64) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for y in 0..SIDE.1 {
        for x in 0..SIDE.0 {
            let value = values[y * SIDE.0 + x];
            if value == NODATA {
                continue;
            }
            let mut seen = Vec::new();
            for dy in -2_isize..=2 {
                for dx in -2_isize..=2 {
                    let (column, row) = (x as isize + dx, y as isize + dy);
                    if dx * dx + dy * dy > 6
                        || !(0..SIDE.0 as isize).contains(&column)
                        || !(0..SIDE.1 as isize).contains(&row)
                    {
                        continue;
                    }
                    let value = values[row as usize * SIDE.0 + column as usize];
                    if value != NODATA {
                        seen.push(value);
                    }
                }
            }
            seen.sort_by(f64::total_cmp);
            let half = seen.len() / 2;
            let median = match seen.len() % 2 {
                1 => seen[half],
                _ => (seen[half - 1] + seen[half]) / 2.0,
            };
            if (value - median).abs() > by {
                found.push((x, y));
            }
        }
    }
    found
}

#[test]
fn spikes_are_the_pixels_far_from_the_median_around_them_and_are_filled_as_gdal_fills_them() {
    let (folder, path) = folder_with(write_spiky);
    let mut editing = start(&path);
    // One more, made by an edit, which is found as well.
    let pixel = Spot::Pixel {
        column: 700,
        row: 100,
    };
    edit(&mut editing, &set(pixel, &[500.0]));
    let before = unsaved(&editing, 1);
    // The pixels are 10 m wide, so within 25 m lie those up to 2.5 pixels away.
    let spikes = |editing: &Editing, spot: &Spot| {
        let found = editing.spikes(spot, &[], 25.0, 5.0, &mut go_on).unwrap();
        found.places
    };
    let expected = spikes_by_hand(&before, 5.0);
    assert_eq!(spikes(&editing, &Spot::Everywhere), expected);
    // A corner of the wall needs the pixels beyond those columns to stand out.
    for place in [
        (300, 200),
        (800, 500),
        (511, 600),
        (512, 601),
        (700, 100),
        (480, 300),
        (1023, 380),
        (1050, 100),
    ] {
        assert!(expected.contains(&place), "{place:?}");
    }
    // The bump, the gap beside the spike, the edges of the building and its gap are not spikes.
    for place in [
        (100, 100),
        (301, 200),
        (480, 400),
        (540, 300),
        (520, 400),
        (479, 400),
    ] {
        assert!(!expected.contains(&place), "{place:?}");
    }
    let (around, pixels) = rectangle(placed, (250, 150), (350, 250));
    assert_eq!(spikes(&editing, &around), [(300, 200)]);
    // Its window holds the spike, which lies outside the triangle.
    let triangle = placed(&[(250.0, 150.0), (350.0, 150.0), (250.0, 250.0)]);
    assert!(spikes(&editing, &triangle).is_empty());
    assert!(pixels.contains(&(300, 200)));
    // Their middles, where the file lies.
    let found = editing
        .spikes(&around, &[1], 25.0, 5.0, &mut go_on)
        .unwrap();
    let [x, across, _, y, _, down] = PLACED;
    assert_eq!(found.points, [(x + across * 300.5, y + down * 200.5)]);

    let spiky = Change::Spikes {
        within: 25.0,
        by: 5.0,
    };
    let edited = edit(&mut editing, &change(Spot::Everywhere, spiky.clone()));
    assert_eq!(
        (edited.pixels, edited.out_of_reach),
        (expected.len() as u64, 0)
    );
    let now = unsaved(&editing, 1);
    let holed = folder.path().join("holed.tif");
    test_files::write_numbers(
        &holed,
        SIDE,
        &before.iter().map(|&value| value as f32).collect::<Vec<_>>(),
    );
    test_files::set_nodata(&holed, NODATA);
    test_files::make_holes(&holed, &expected);
    let filled = test_files::gdal_fill(&holed, 100.0);
    let spiked: HashSet<_> = expected.iter().copied().collect();
    for (index, (&now, &before)) in now.iter().zip(&before).enumerate() {
        let (x, y) = (index % SIDE.0, index / SIDE.0);
        match spiked.contains(&(x, y)) {
            true => assert!(
                (now - filled[index]).abs() < 1e-3,
                "{x}, {y}: {now} {}",
                filled[index]
            ),
            false => assert_eq!(now.to_bits(), before.to_bits(), "{x}, {y}"),
        }
    }
    assert!(editing.undo());

    for (spot, change, message) in [
        (
            Spot::Everywhere,
            Change::Spikes {
                within: 25.0,
                by: 0.0,
            },
            "the height has to be a number above 0",
        ),
        (
            Spot::Everywhere,
            Change::Spikes {
                within: 5.0,
                by: 5.0,
            },
            "less than the side of a pixel",
        ),
        (
            Spot::Pixel {
                column: 10,
                row: 10,
            },
            spiky.clone(),
            "no pixel stands out by more than 5 from the median within 25 m (82.02 ft)",
        ),
    ] {
        let refused = failure(&mut editing, &self::change(spot, change));
        assert!(refused.contains(message), "{refused}");
    }
    assert!(editing.can_undo(), "only the value set by hand");
    editing.undo();
    assert!(!editing.can_undo());

    let (_folder, classes) = folder_with(test_files::write_classes);
    let refused = failure(
        &mut start(&classes),
        &change(Spot::Everywhere, spiky.clone()),
    );
    assert!(refused.contains("classes"), "{refused}");
    let (_folder, wide) = folder_with(|path| write_wide(path, &[], 2));
    let refused = failure(&mut start(&wide), &change(Spot::Everywhere, spiky));
    assert!(refused.contains("one band at a time"), "{refused}");

    // Hidden pixels are not spikes, and do not count around others.
    let masked = folder.path().join("masked.tif");
    write_spiky(&masked);
    test_files::hide_left_half(&masked, false);
    let mut shown = saved(&masked, 1);
    for (index, value) in shown.iter_mut().enumerate() {
        if index % SIDE.0 < SIDE.0 / 2 {
            *value = NODATA;
        }
    }
    let expected = spikes_by_hand(&shown, 5.0);
    assert!(!expected.contains(&(300, 200)) && expected.contains(&(800, 500)));
    assert_eq!(spikes(&start(&masked), &Spot::Everywhere), expected);
}

/// Up to half a unit up or down, as noise in a surface.
fn noise(x: usize, y: usize) -> f64 {
    ((x * 7919 + y * 104_729) % 1000) as f64 / 1000.0 - 0.5
}

/// A sloping ground with noise and a roof 3 high, which ends where the engine works out the first 1024 columns and crosses
/// pieces, with a gap on it and one beside it. Pixels of 1 m, no position.
fn write_roof(path: &Path) {
    let values: Vec<f32> = (0..SIDE.0 * SIDE.1)
        .map(|index| {
            let (x, y) = (index % SIDE.0, index / SIDE.0);
            let ground = 0.05 * x as f64 + 0.03 * y as f64 + 0.1 * noise(x, y);
            match (x, y) {
                (1000, 250) | (1080, 260) => NODATA as f32,
                (990..1024, 230..300) => (ground + 3.0) as f32,
                _ => ground as f32,
            }
        })
        .collect();
    test_files::write_numbers(path, SIDE, &values);
    test_files::set_nodata(path, NODATA);
}

/// Smoothing that keeps edges, worked out for the whole of a grid of pixels of 1 m at once, for the pixels that `moving` says:
/// the squares between four pixels, the ways they face mixed, and each pixel moved towards the planes of its four.
fn kept_by_hand(
    values: &[f64],
    moving: &dyn Fn(usize, usize) -> bool,
    (edges, within, rounds, at_most): (f64, usize, usize, f64),
) -> Vec<f64> {
    let (width, height) = SIDE;
    let (columns, rows) = (width - 1, height - 1);
    let values: Vec<f64> = (values.iter())
        .map(|&value| if value == NODATA { f64::NAN } else { value })
        .collect();
    let dot =
        |one: [f64; 3], other: [f64; 3]| (0..3).map(|axis| one[axis] * other[axis]).sum::<f64>();
    let least = edges.to_radians().cos();
    let corners = |heights: &[f64], square: usize| {
        let (x, y) = (square % columns, square / columns);
        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| heights[(y + dy) * width + x + dx])
    };
    let facing: Vec<Option<[f64; 3]>> = (0..columns * rows)
        .map(|square| {
            let [a, b, c, d] = corners(&values, square);
            if [a, b, c, d].iter().any(|value| value.is_nan()) {
                return None;
            }
            let (across, along) = ((b - a + d - c) / 2.0, (c - a + d - b) / 2.0);
            let length = (across * across + along * along + 1.0).sqrt();
            Some([-across / length, -along / length, 1.0 / length])
        })
        .collect();
    let smooth: Vec<Option<[f64; 3]>> = (0..columns * rows)
        .map(|square| {
            let (x, y) = (square % columns, square / columns);
            let faces = facing[square]?;
            let mut sum = [0.0; 3];
            for other_y in y.saturating_sub(within)..(y + within + 1).min(rows) {
                for other_x in x.saturating_sub(within)..(x + within + 1).min(columns) {
                    let Some(way) = facing[other_y * columns + other_x] else {
                        continue;
                    };
                    let cosine = dot(faces, way);
                    if cosine > least {
                        for axis in 0..3 {
                            sum[axis] += way[axis] * (cosine - least).powi(2);
                        }
                    }
                }
            }
            let length = dot(sum, sum).sqrt();
            Some(sum.map(|it| it / length))
        })
        .collect();
    let mut heights = values.clone();
    for _ in 0..rounds {
        let before = heights.clone();
        for (index, height) in heights.iter_mut().enumerate() {
            let (x, y) = (index % width, index / width);
            if values[index].is_nan() || !moving(x, y) {
                continue;
            }
            let (mut sum, mut count) = (0.0, 0.0);
            for (dx, dy) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
                let (column, row) = (x as isize + dx, y as isize + dy);
                if !(0..columns as isize).contains(&column) || !(0..rows as isize).contains(&row) {
                    continue;
                }
                let square = row as usize * columns + column as usize;
                let Some(way) = smooth[square] else { continue };
                let middle = corners(&before, square).iter().sum::<f64>() / 4.0;
                let to_middle = [
                    column as f64 + 0.5 - x as f64,
                    row as f64 + 0.5 - y as f64,
                    middle - before[index],
                ];
                sum += way[2] * dot(way, to_middle);
                count += 1.0;
            }
            if count > 0.0 {
                let first = values[index];
                *height = (before[index] + sum / count).clamp(first - at_most, first + at_most);
            }
        }
    }
    heights
}

fn keeping_edges(edges: f64, within: usize, rounds: usize, at_most: Option<f64>) -> Change {
    Change::SmoothKeepingEdges {
        edges,
        within,
        rounds,
        at_most,
    }
}

#[test]
fn smoothing_that_keeps_edges_is_the_same_as_working_out_the_whole_file_at_once() {
    let (_folder, path) = folder_with(write_roof);
    let before = saved(&path, 1);
    let mut editing = start(&path);
    // A triangle, so that pixels in its window are not chosen, and stay, also where the chosen ones depend on them.
    let spot = outline(&[(960.0, 200.0), (1070.0, 200.0), (960.0, 320.0)]);
    let pixels: HashSet<(usize, usize)> = (200..320)
        .flat_map(|y| (960..1070).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            (x as f64 + 0.5 - 960.0) * 120.0 + (y as f64 + 0.5 - 200.0) * 110.0 <= 13_200.0
        })
        .collect();
    edit(&mut editing, &change(spot, keeping_edges(20.0, 3, 4, None)));
    let now = unsaved(&editing, 1);
    let moving = |x, y| pixels.contains(&(x, y));
    let expected = kept_by_hand(&before, &moving, (20.0, 3, 4, f64::INFINITY));
    let mut changed = 0;
    for (index, (&now, &before)) in now.iter().zip(&before).enumerate() {
        let (x, y) = (index % SIDE.0, index / SIDE.0);
        match moving(x, y) && before != NODATA {
            true => {
                let wanted = expected[index];
                assert!((now - wanted).abs() < 1e-3, "{x}, {y}: {now} {wanted}");
                changed += usize::from((now - before).abs() > 1e-3);
            }
            false => assert_eq!(now.to_bits(), before.to_bits(), "{x}, {y}"),
        }
    }
    assert!(changed > pixels.len() / 2, "{changed}");
    assert!(editing.undo());

    // Everything, each height kept within 0.02 of what it was.
    edit(
        &mut editing,
        &change(Spot::Everywhere, keeping_edges(15.0, 2, 3, Some(0.02))),
    );
    let now = unsaved(&editing, 1);
    let expected = kept_by_hand(&before, &|_, _| true, (15.0, 2, 3, 0.02));
    for (index, (&now, &before)) in now.iter().zip(&before).enumerate() {
        let (x, y) = (index % SIDE.0, index / SIDE.0);
        match before == NODATA {
            true => assert_eq!(now, NODATA, "{x}, {y}"),
            false => {
                let wanted = expected[index];
                assert!((now - wanted).abs() < 1e-4, "{x}, {y}: {now} {wanted}");
                assert!(
                    (now - before).abs() <= 0.02 + 1e-4,
                    "{x}, {y}: {now} {before}"
                );
            }
        }
    }
}

/// A drone survey of 0.5 m pixels: a sloping ground with 5 cm of noise, and a roof 3 m higher from column 100 and row 50 to
/// column 200 and row 150.
fn write_noisy_roof(path: &Path) {
    test_files::write_heights(path, (300, 200), (500_000.0, 4_983_000.0), 0.5, |x, y| {
        let roof = if (100..200).contains(&x) && (50..150).contains(&y) {
            3.0
        } else {
            0.0
        };
        (10.0 + 0.02 * x as f64 + 0.01 * y as f64 + roof + 0.1 * noise(x, y)) as f32
    });
}

/// How far the heights of the ground lie from the plane under them, as a standard deviation, away from the roof.
fn noise_left(heights: &[f64]) -> f64 {
    let mut squares = Vec::new();
    for y in 10..190 {
        for x in (10..290).filter(|&x| !(90..210).contains(&x)) {
            let plane = 10.0 + 0.02 * x as f64 + 0.01 * y as f64;
            squares.push((heights[y * 300 + x] - plane).powi(2));
        }
    }
    (squares.iter().sum::<f64>() / squares.len() as f64).sqrt()
}

#[test]
fn smoothing_that_keeps_edges_takes_the_noise_away_and_leaves_the_edge_of_a_roof_sharp() {
    let (_folder, path) = folder_with(write_noisy_roof);
    let before = saved(&path, 1);
    let mut editing = start(&path);
    edit(
        &mut editing,
        &change(Spot::Everywhere, keeping_edges(20.0, 5, 5, None)),
    );
    let kept = unsaved(&editing, 1);
    assert!(editing.undo());
    edit(
        &mut editing,
        &change(Spot::Everywhere, Change::Smooth { radius: 5 }),
    );
    let smoothed = unsaved(&editing, 1);
    let (noisy, quiet) = (noise_left(&before), noise_left(&kept));
    assert!(quiet < noisy / 3.0, "{noisy} {quiet}");
    // On each side of the edge of the roof, the height is that of the ground or of the roof. Plain smoothing blurs them.
    for (x, roof) in [(98, 0.0), (99, 0.0), (100, 3.0), (101, 3.0)] {
        let index = 100 * 300 + x;
        let plane = 10.0 + 0.02 * x as f64 + 0.01 * 100.0 + roof;
        assert!(
            (kept[index] - plane).abs() < 0.1,
            "{x}: {} {plane}",
            kept[index]
        );
        assert!(
            (smoothed[index] - plane).abs() > 0.5,
            "{x}: {} {plane}",
            smoothed[index]
        );
    }
}

#[test]
fn smoothing_that_keeps_edges_works_in_the_unit_of_the_band_and_refuses_what_it_cannot_do() {
    let (folder, path) = folder_with(write_roof);
    let in_metres = {
        let mut editing = start(&path);
        edit(
            &mut editing,
            &change(Spot::Everywhere, keeping_edges(20.0, 3, 3, Some(0.04))),
        );
        unsaved(&editing, 1)
    };
    // The same ground in feet, and the limit too.
    let feet = folder.path().join("feet.tif");
    let values: Vec<f32> = (saved(&path, 1).iter())
        .map(|&value| {
            if value == NODATA {
                NODATA as f32
            } else {
                (value / 0.3048) as f32
            }
        })
        .collect();
    test_files::write_numbers(&feet, SIDE, &values);
    test_files::set_nodata(&feet, NODATA);
    test_files::measure_in_feet(&feet);
    let mut editing = start(&feet);
    edit(
        &mut editing,
        &change(
            Spot::Everywhere,
            keeping_edges(20.0, 3, 3, Some(0.04 / 0.3048)),
        ),
    );
    let in_feet = unsaved(&editing, 1);
    for (index, (&metres, &feet)) in in_metres.iter().zip(&in_feet).enumerate() {
        if metres != NODATA {
            assert!(
                (feet * 0.3048 - metres).abs() < 1e-3,
                "{index}: {feet} {metres}"
            );
        }
    }
    assert!(editing.undo());

    for (change, message) in [
        (
            keeping_edges(0.0, 3, 3, None),
            "from more than 0 to 90 degrees",
        ),
        (
            keeping_edges(91.0, 3, 3, None),
            "from more than 0 to 90 degrees",
        ),
        (
            keeping_edges(f64::NAN, 3, 3, None),
            "from more than 0 to 90 degrees",
        ),
        (keeping_edges(20.0, 0, 3, None), "goes from 1 to 10 pixels"),
        (keeping_edges(20.0, 11, 3, None), "goes from 1 to 10 pixels"),
        (
            keeping_edges(20.0, 3, 0, None),
            "the rounds go from 1 to 100",
        ),
        (
            keeping_edges(20.0, 3, 101, None),
            "the rounds go from 1 to 100",
        ),
        (keeping_edges(20.0, 3, 3, Some(0.0)), "a number above 0"),
        (
            keeping_edges(20.0, 3, 3, Some(f64::INFINITY)),
            "a number above 0",
        ),
    ] {
        let refused = failure(&mut editing, &self::change(Spot::Everywhere, change));
        assert!(refused.contains(message), "{refused}");
    }
    test_files::measure_in(&feet, "%");
    let refused = failure(
        &mut start(&feet),
        &change(Spot::Everywhere, keeping_edges(20.0, 3, 3, None)),
    );
    assert!(
        refused.contains("band 1: its values are in \"%\""),
        "{refused}"
    );
    let (_folder, classes) = folder_with(test_files::write_classes);
    let refused = failure(
        &mut start(&classes),
        &change(Spot::Everywhere, keeping_edges(20.0, 3, 3, None)),
    );
    assert!(refused.contains("classes"), "{refused}");
    assert!(!editing.can_undo());
}

#[test]
fn a_file_whose_pixels_were_copied_is_only_replaced_once_the_copy_is_taken_back() {
    let (folder, path) = folder_with(|path| {
        write_building(path);
        test_files::lie_at(path, 32631, &PLACED);
    });
    let survey = folder.path().join("survey.tif");
    fs::copy(&path, &survey).unwrap();
    let copy = Change::CopyFrom {
        file: survey.clone(),
        bands: Vec::new(),
        meets_edge: false,
    };
    let mut editing = start(&path);
    edit(
        &mut editing,
        &change(Spot::Pixel { column: 5, row: 5 }, Change::Values(vec![7.0])),
    );
    edit(&mut editing, &change(Spot::Everywhere, copy));
    let save = |editing: &Editing| editing.save_as(&survey, true, false, &mut go_on);

    let refused = save(&editing).unwrap_err().to_string();
    assert!(refused.contains("it is the file being read"), "{refused}");
    assert!(editing.undo());
    save(&editing).unwrap();
}
