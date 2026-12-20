//! Contour lines drawn over the colours of a raster on a map.

use std::path::{Path, PathBuf};

use geotiffy_core::{
    Area, Channel, Colours, ContourLines, Crs, Drawn, Picture, PlacedRaster, Ramp, Raster, Rule,
    Style, draw_map,
};
use tempfile::TempDir;
use test_files::{HEIGHT, Line, WIDTH};

const UTM: u32 = 32631;
const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);
const PIXEL: f64 = 10.0;

fn hills(folder: &TempDir) -> PathBuf {
    let path = folder.path().join("hills.tif");
    test_files::write_hills(&path, UTM, CORNER, (PIXEL, -PIXEL));
    path
}

/// Values that rise by 1 from each column to the next, from 0.5 in the middle of the first one: a line of a height lies that
/// far from the left edge.
fn slope(folder: &TempDir) -> PathBuf {
    let path = folder.path().join("slope.tif");
    let values: Vec<f32> = (0..WIDTH * HEIGHT)
        .map(|index| (index % WIDTH) as f32 + 0.5)
        .collect();
    test_files::write_numbers(&path, (WIDTH, HEIGHT), &values);
    test_files::lie_at(&path, UTM, &[CORNER.0, PIXEL, 0.0, CORNER.1, 0.0, -PIXEL]);
    path
}

fn placed(path: &Path, map: u32) -> PlacedRaster {
    let map = Crs::from_epsg(map).unwrap();
    PlacedRaster::new(Raster::open(path).unwrap(), Some(&map)).unwrap()
}

/// A ramp with contour lines.
fn lined(raster: &PlacedRaster, lines: ContourLines) -> Style {
    let style = Style {
        contours: Some(lines),
        ..Style::from(Colours::Ramp {
            channel: Channel::new(1, Rule::USUAL),
            ramp: Ramp::Batlow,
            is_reversed: false,
            light: None,
        })
    };
    raster.find_ranges(&style, raster.extent()).unwrap()
}

fn alone(every: Option<f64>) -> ContourLines {
    ContourLines {
        every,
        colour: [0, 0, 0],
        has_labels: false,
        is_alone: true,
        ..ContourLines::new()
    }
}

fn draw(
    raster: &PlacedRaster,
    style: &Style,
    area: Area,
    (width, height): (usize, usize),
) -> Picture {
    let layer = Drawn::Raster {
        raster,
        style,
        opacity: 1.0,
        shade: None,
    };
    draw_map(&[layer], area, width, height).unwrap().picture
}

/// What a tile shows as the window draws it: its colours, then its lines.
fn tile(
    raster: &PlacedRaster,
    style: &Style,
    area: Area,
    (width, height): (usize, usize),
) -> Picture {
    let mut picture = raster.draw(style, area, width, height).unwrap().picture;
    raster.draw_contours(&mut picture, style, area).unwrap();
    picture
}

fn opacity(picture: &Picture, (column, row): (usize, usize)) -> u8 {
    picture.rgba[(row * picture.width + column) * 4 + 3]
}

/// Reference: GDAL 3.13.4, at full detail, where the middle of each pixel of the picture is that of one of the raster.
#[test]
fn at_full_detail_the_lines_lie_where_those_of_gdal_do() {
    let folder = tempfile::tempdir().unwrap();
    let file = hills(&folder);
    let raster = placed(&file, UTM);
    let style = lined(&raster, alone(Some(10.0)));
    let picture = draw(&raster, &style, raster.extent(), (WIDTH, HEIGHT));
    let in_pixels = |line: Line| {
        let points = line.points.into_iter();
        points.map(|(x, y, _)| ((x - CORNER.0) / PIXEL, (CORNER.1 - y) / PIXEL))
    };
    let reference: Vec<(f64, f64)> = test_files::gdal_contours(&file, &["LEVEL_INTERVAL=10"])
        .into_iter()
        .flat_map(in_pixels)
        // GDAL goes on to the edge of the raster, and the lines on the map to the middles of the outermost pixels.
        .filter(|&(x, y)| {
            (0.6..WIDTH as f64 - 0.6).contains(&x) && (0.6..HEIGHT as f64 - 0.6).contains(&y)
        })
        .collect();
    assert!(reference.len() > 2000, "{}", reference.len());
    for &(x, y) in &reference {
        assert!(opacity(&picture, (x as usize, y as usize)) > 0, "{x}, {y}");
    }
    // Nothing else: every pixel with ink is near a point of GDAL's lines, the heavier ones a pixel wide on each side.
    let mut inked = 0;
    for row in 0..HEIGHT {
        for column in 0..WIDTH {
            if opacity(&picture, (column, row)) == 0 {
                continue;
            }
            inked += 1;
            let middle = (column as f64 + 0.5, row as f64 + 0.5);
            let near = (reference.iter())
                .any(|point| (point.0 - middle.0).hypot(point.1 - middle.1) < 2.5);
            assert!(near, "{column}, {row}");
        }
    }
    assert!(inked > 2000 && inked < WIDTH * HEIGHT * 2 / 3, "{inked}");
}

/// The window draws a tile at a time, and a saved picture strips of it.
#[test]
fn lines_meet_at_the_edges_of_tiles_also_on_a_map_in_another_coordinate_system() {
    let folder = tempfile::tempdir().unwrap();
    let file = hills(&folder);
    for map in [UTM, 3857] {
        let raster = placed(&file, map);
        let style = lined(
            &raster,
            ContourLines {
                every: Some(5.0),
                ..alone(None)
            },
        );
        let whole = raster.extent();
        let (width, height) = (WIDTH, HEIGHT);
        let picture = draw(&raster, &style, whole, (width, height));
        // In four tiles, of odd sizes, so that the net of points converted exactly differs.
        let (left, top) = (137, 91);
        let x = whole.west + whole.width() * left as f64 / width as f64;
        let y = whole.north - whole.height() * top as f64 / height as f64;
        let mut composed = vec![0; width * height * 4];
        for (area, from, size) in [
            (
                Area {
                    east: x,
                    south: y,
                    ..whole
                },
                (0, 0),
                (left, top),
            ),
            (
                Area {
                    west: x,
                    south: y,
                    ..whole
                },
                (left, 0),
                (width - left, top),
            ),
            (
                Area {
                    east: x,
                    north: y,
                    ..whole
                },
                (0, top),
                (left, height - top),
            ),
            (
                Area {
                    west: x,
                    north: y,
                    ..whole
                },
                (left, top),
                (width - left, height - top),
            ),
        ] {
            let part = tile(&raster, &style, area, size);
            for row in 0..size.1 {
                let start = ((from.1 + row) * width + from.0) * 4;
                composed[start..start + size.0 * 4]
                    .copy_from_slice(&part.rgba[row * size.0 * 4..][..size.0 * 4]);
            }
        }
        let inked = picture.rgba.chunks(4).filter(|pixel| pixel[3] > 0).count();
        assert!(inked > 2000, "{inked}");
        let apart = (picture.rgba.iter().zip(&composed))
            .filter(|(one, other)| one.abs_diff(**other) > 2)
            .count();
        assert!(apart < 10, "{map}: {apart} of {inked}");
    }
}

/// The difference follows from the size of a pixel alone, so that every tile of a level has the same.
#[test]
fn lines_that_follow_the_zoom_lie_about_as_far_apart_at_every_zoom() {
    let folder = tempfile::tempdir().unwrap();
    let raster = placed(&hills(&folder), UTM);
    let style = lined(&raster, alone(None));
    let whole = raster.extent();
    let pixel = whole.width() / WIDTH as f64;
    let interval = |pixel: f64| raster.contour_interval(&style, pixel).unwrap().unwrap();
    // Where the hills would rise as evenly as from their lowest values to their highest, across the raster.
    let mut heights: Vec<f64> = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| f64::from(test_files::hill(x, y))))
        .collect();
    heights.sort_by(f64::total_cmp);
    let span = heights[heights.len() * 98 / 100] - heights[heights.len() * 2 / 100];
    for zoom in [1.0 / 64.0, 1.0 / 8.0, 1.0, 8.0, 64.0] {
        let pixel = pixel * zoom;
        let every = interval(pixel);
        let power = 10_f64.powf(every.log10().floor());
        let steps = [1.0, 2.0, 5.0];
        assert!(
            steps.iter().any(|step| (every / power - step).abs() < 1e-9),
            "{every}"
        );
        // Rounded up to the next of those steps, which is at most two and a half times as far.
        let across = whole.width().max(whole.height()) / pixel;
        let apart = every * across / span;
        let spacing = ContourLines::SPACING;
        assert!(
            (0.95 * spacing..2.6 * spacing).contains(&apart),
            "{zoom}: {apart}"
        );
    }
    assert!(interval(pixel * 8.0) > interval(pixel));
    let picture = draw(&raster, &style, whole, (WIDTH, HEIGHT));
    assert!(picture.rgba.chunks(4).any(|pixel| pixel[3] > 0));

    // A difference that is typed is drawn as long as the lines are not too close together.
    let typed = |every| lined(&raster, alone(Some(every)));
    assert_eq!(
        raster.contour_interval(&typed(2.5), pixel).unwrap(),
        Some(2.5)
    );
    let dense = typed(0.01);
    assert_eq!(raster.contour_interval(&dense, pixel).unwrap(), None);
    let nothing = draw(&raster, &dense, whole, (WIDTH, HEIGHT));
    assert!(nothing.rgba.iter().all(|&part| part == 0));
    // Without contour lines there is none.
    let plain = Style {
        contours: None,
        ..style.clone()
    };
    assert_eq!(raster.contour_interval(&plain, pixel).unwrap(), None);
}

/// Every fifth line is twice as wide: those at 50, 100 and 150 here.
#[test]
fn every_fifth_line_is_twice_as_wide() {
    let folder = tempfile::tempdir().unwrap();
    let raster = placed(&slope(&folder), UTM);
    let style = lined(
        &raster,
        ContourLines {
            width: 1.5,
            ..alone(Some(10.0))
        },
    );
    let picture = draw(&raster, &style, raster.extent(), (WIDTH, HEIGHT));
    let row = HEIGHT / 2;
    let ink = |at: usize| -> f64 {
        (at - 3..=at + 3)
            .map(|column| f64::from(opacity(&picture, (column, row))))
            .sum()
    };
    for (heavier, lighter) in [(50, 40), (100, 110), (150, 160)] {
        let ratio = ink(heavier) / ink(lighter);
        assert!((1.8..2.2).contains(&ratio), "{heavier}: {ratio}");
    }
    // And nothing between the lines.
    assert_eq!(ink(44) + ink(105), 0.0);
}

#[test]
fn the_heavier_lines_carry_their_heights_where_the_hills_are_that_high() {
    let folder = tempfile::tempdir().unwrap();
    let raster = placed(&hills(&folder), UTM);
    let lines = ContourLines {
        every: Some(2.0),
        ..ContourLines::new()
    };
    let style = lined(&raster, lines.clone());
    let whole = raster.extent();
    let (width, height) = (3 * WIDTH, 3 * HEIGHT);
    let interval = raster.contour_interval(&style, whole.width() / width as f64);
    assert_eq!(interval.unwrap(), Some(2.0));
    let size = ContourLines::LABEL_SIZE;
    let labels = raster
        .contour_labels(&style, 2.0, whole, (width, height), size)
        .unwrap()
        .unwrap();
    assert!(labels.placed.len() > 5, "{}", labels.placed.len());
    for label in &labels.placed {
        let at = label.height.unwrap();
        assert_eq!(at % 10.0, 0.0, "{at}");
        assert_eq!(label.text, format!("{at}"));
        // The height of the hills there, between the middles of the pixels around.
        let (x, y) = (
            (label.at.0 - CORNER.0) / PIXEL - 0.5,
            (CORNER.1 - label.at.1) / PIXEL - 0.5,
        );
        let (column, row) = (x.floor() as usize, y.floor() as usize);
        let (right, below) = (x - x.floor(), y - y.floor());
        let hill = |column, row| f64::from(test_files::hill(column, row));
        let upper = hill(column, row) * (1.0 - right) + hill(column + 1, row) * right;
        let lower = hill(column, row + 1) * (1.0 - right) + hill(column + 1, row + 1) * right;
        let there = upper * (1.0 - below) + lower * below;
        assert!(
            (there - at).abs() < 0.5,
            "{} at {:?}: {there}",
            label.text,
            label.at
        );
    }
    // Printed over the lines, in the picture.
    let without = Style {
        contours: Some(ContourLines {
            has_labels: false,
            ..lines
        }),
        ..style.clone()
    };
    assert_eq!(
        raster
            .contour_labels(&without, 2.0, whole, (width, height), size)
            .unwrap(),
        None
    );
    assert_ne!(
        draw(&raster, &style, whole, (width, height)),
        draw(&raster, &without, whole, (width, height))
    );
}

#[test]
fn lines_alone_leave_the_rest_see_through_and_lines_over_colours_cover_them() {
    let folder = tempfile::tempdir().unwrap();
    let raster = placed(&slope(&folder), UTM);
    let (whole, size) = (raster.extent(), (WIDTH, HEIGHT));
    // Wide enough to cover the pixels on both sides of a line at 40 whole.
    let wide = ContourLines {
        width: 2.0,
        ..alone(Some(10.0))
    };
    let over = lined(
        &raster,
        ContourLines {
            is_alone: false,
            ..wide.clone()
        },
    );
    let only = lined(&raster, wide.clone());
    let (over, only) = (
        draw(&raster, &over, whole, size),
        draw(&raster, &only, whole, size),
    );
    assert!(over.rgba.chunks(4).all(|pixel| pixel[3] == 255));
    let row = HEIGHT / 2;
    assert_eq!(opacity(&only, (45, row)), 0);
    assert_eq!(opacity(&only, (40, row)), 255);
    // Black where the line is, over the colours.
    assert_eq!(over.rgba[(row * WIDTH + 40) * 4..][..3], [0, 0, 0]);
    let colours = lined(
        &raster,
        ContourLines {
            is_alone: false,
            ..wide
        },
    );
    let plain = draw(
        &raster,
        &Style {
            contours: None,
            ..colours
        },
        whole,
        size,
    );
    assert_eq!(
        over.rgba[(row * WIDTH + 45) * 4..][..4],
        plain.rgba[(row * WIDTH + 45) * 4..][..4]
    );
}

#[test]
fn contour_lines_need_a_style_of_one_band_and_a_width_that_can_be_drawn() {
    let folder = tempfile::tempdir().unwrap();
    let raster = placed(&hills(&folder), UTM);
    let info = raster.raster().info();
    let bands = Style {
        contours: Some(ContourLines::new()),
        ..Style::from(Colours::Bands(
            [1, 1, 1].map(|band| Channel::new(band, Rule::USUAL)),
        ))
    };
    assert!(
        bands
            .check(info)
            .unwrap_err()
            .to_string()
            .contains("one band")
    );
    for lines in [
        ContourLines {
            width: 0.0,
            ..ContourLines::new()
        },
        ContourLines {
            every: Some(-1.0),
            ..ContourLines::new()
        },
        ContourLines {
            every: Some(f64::NAN),
            ..ContourLines::new()
        },
    ] {
        let style = Style {
            contours: Some(lines),
            ..Style::from(Colours::Relief {
                band: 1,
                light: geotiffy_core::Light::USUAL,
            })
        };
        assert!(style.check(info).is_err());
        assert!(raster.draw(&style, raster.extent(), 10, 10).is_err());
    }
}
