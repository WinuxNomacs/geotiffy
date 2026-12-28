//! The scale bar, north arrow, grid, title and note over a map. Places on the earth are checked against PROJ 9.8.1, through
//! pyproj 3.8.0.

use std::ops::ControlFlow;

use geotiffy_core::{
    Area, Caption, Crs, DEGREES, Decorations, Decorator, Degrees, Grid, LayerContent, Mark, North,
    NorthArrow, Place, Project, ProjectLayer, Raster, ScaleBar, Sketch, Units, Web, convert_points,
};

/// UTM zone 31 north, whose middle is at 3 degrees east.
const ZONE: u32 = 32631;

/// Where 3 degrees east and 45 north lie in that zone.
const MIDDLE: (f64, f64) = (500_000.0, 4_982_950.400_226_552);

fn around(middle: (f64, f64), units_per_point: f64, size: (f32, f32)) -> Area {
    let (half_width, half_height) = (
        f64::from(size.0) / 2.0 * units_per_point,
        f64::from(size.1) / 2.0 * units_per_point,
    );
    Area {
        west: middle.0 - half_width,
        south: middle.1 - half_height,
        east: middle.0 + half_width,
        north: middle.1 + half_height,
    }
}

fn texts(sketch: &Sketch) -> Vec<&str> {
    let texts = sketch.marks.iter().filter_map(|mark| match mark {
        Mark::Text { text, .. } => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

fn lines(sketch: &Sketch) -> Vec<&Vec<(f32, f32)>> {
    let lines = sketch.marks.iter().filter_map(|mark| match mark {
        Mark::Line { points, .. } => Some(points),
        _ => None,
    });
    lines.collect()
}

fn scale_bar(units: Units) -> Decorations {
    Decorations {
        scale_bar: Some(ScaleBar {
            units,
            place: Place::BottomLeft,
        }),
        ..Default::default()
    }
}

/// The length of the bar in points: its outline is the only line of five points.
fn bar_length(sketch: &Sketch) -> f32 {
    let outline = lines(sketch).into_iter().find(|points| points.len() == 5);
    let outline = outline.expect("a scale bar");
    outline[1].0 - outline[0].0
}

#[test]
fn a_scale_bar_is_as_long_on_the_ground_as_its_words_say() {
    let crs = Crs::from_epsg(ZONE).unwrap();
    let size = (1000.0, 600.0);
    // On the middle of the zone, 1000 metres of the map are 1000.4002 metres on the ground.
    let ground = 1.000_400_159;
    let cases = [
        (Units::Metric, 1.0, "200 m", 200.0),
        (Units::Metric, 10.0, "2 km", 2000.0),
        (Units::Imperial, 10.0, "1 mi", 1609.344),
        (Units::Imperial, 1.0, "500 ft", 152.4),
        (Units::Nautical, 10.0, "1 nmi", 1852.0),
    ];
    for (units, per_point, words, metres) in cases {
        let area = around(MIDDLE, per_point, size);
        let sketch = scale_bar(units).sketch(area, Some(&crs), size);
        assert!(
            texts(&sketch).contains(&words),
            "{units:?}: {:?}",
            texts(&sketch)
        );
        let expected = metres / (per_point * ground);
        let found = f64::from(bar_length(&sketch));
        assert!(
            (found - expected).abs() < 0.02,
            "{words}: {found} {expected}"
        );
        // At most a fifth of the view.
        assert!(found <= f64::from(size.0) / 5.0 + 0.01, "{words}");
        assert!(sketch.notes.is_empty(), "{:?}", sketch.notes);
    }
}

#[test]
fn without_a_coordinate_system_the_bar_is_in_map_units_and_the_arrow_points_up() {
    let size = (1000.0, 600.0);
    let area = around((0.0, 0.0), 2.0, size);
    let decorations = Decorations {
        north_arrow: Some(NorthArrow::default()),
        ..scale_bar(Units::Metric)
    };
    let sketch = decorations.sketch(area, None, size);
    assert!(
        texts(&sketch).contains(&"200 units"),
        "{:?}",
        texts(&sketch)
    );
    assert!((bar_length(&sketch) - 100.0).abs() < 1e-3);
    assert!(arrow_turn(&sketch).abs() < 1e-4);
    assert_eq!(
        sketch.notes,
        [
            "the north arrow points up: the map has no coordinate system",
            "the scale bar is in map units: the map has no coordinate system"
        ]
    );
}

/// How far the north arrow is turned clockwise from up, in degrees: from the middle of its circle to its tip.
fn arrow_turn(sketch: &Sketch) -> f64 {
    let fills: Vec<&Vec<(f32, f32)>> = (sketch.marks.iter())
        .filter_map(|mark| match mark {
            Mark::Fill { corners, .. } => Some(corners),
            _ => None,
        })
        .collect();
    let circle = fills
        .iter()
        .find(|corners| corners.len() == 32)
        .expect("its circle");
    let count = circle.len() as f64;
    let middle = circle.iter().fold((0.0, 0.0), |(x, y), corner| {
        (
            x + f64::from(corner.0) / count,
            y + f64::from(corner.1) / count,
        )
    });
    let half = fills
        .iter()
        .find(|corners| corners.len() == 3)
        .expect("its dark half");
    let tip = (f64::from(half[0].0), f64::from(half[0].1));
    (tip.0 - middle.0).atan2(middle.1 - tip.1).to_degrees()
}

#[test]
fn the_north_arrow_points_to_true_north_and_to_grid_north_when_asked() {
    let crs = Crs::from_epsg(ZONE).unwrap();
    let size = (800.0, 800.0);
    // 6 degrees east, 45 north: 3 degrees east of the middle of the zone, where up is 2.1223 degrees east of true north.
    let east = (736_446.026_101_208_6, 4_987_329.504_698_914);
    let area = around(east, 5.0, size);
    let arrow = |north| Decorations {
        north_arrow: Some(NorthArrow {
            north,
            place: Place::TopRight,
        }),
        ..Default::default()
    };
    let sketch = arrow(North::True).sketch(area, Some(&crs), size);
    let turn = arrow_turn(&sketch);
    assert!((turn + 2.122_316).abs() < 0.001, "{turn}");
    assert!(texts(&sketch).contains(&"N"));
    let sketch = arrow(North::Grid).sketch(area, Some(&crs), size);
    assert!(arrow_turn(&sketch).abs() < 1e-4);
    // On the middle of the zone, true north is up.
    let sketch = arrow(North::True).sketch(around(MIDDLE, 5.0, size), Some(&crs), size);
    assert!(arrow_turn(&sketch).abs() < 1e-3);
}

#[test]
fn the_letter_n_stays_on_the_disc_of_the_arrow_however_it_turns() {
    // Antarctic polar stereographic: north points away from the pole in the middle of the map, here up and to the right.
    let crs = Crs::from_epsg(3031).unwrap();
    let size = (800.0, 800.0);
    let decorations = Decorations {
        north_arrow: Some(NorthArrow::default()),
        ..Default::default()
    };
    for (middle, turn) in [
        ((0.0, 1_000_000.0), 0.0),
        ((1_000_000.0, 1_000_000.0), 45.0),
    ] {
        let sketch = decorations.sketch(around(middle, 5.0, size), Some(&crs), size);
        assert!(
            (arrow_turn(&sketch) - turn).abs() < 0.01,
            "{}",
            arrow_turn(&sketch)
        );
        let circle = (sketch.marks.iter())
            .find_map(|mark| match mark {
                Mark::Fill { corners, .. } if corners.len() == 32 => Some(corners),
                _ => None,
            })
            .unwrap();
        let count = circle.len() as f32;
        let centre = circle.iter().fold((0.0, 0.0), |(x, y), it| {
            (x + it.0 / count, y + it.1 / count)
        });
        let radius = ((circle[0].0 - centre.0).hypot(circle[0].1 - centre.1)) * 0.98;
        let (from, size) = (sketch.marks.iter())
            .find_map(|mark| match mark {
                Mark::Text {
                    text, from, size, ..
                } if text == "N" => Some((*from, *size)),
                _ => None,
            })
            .unwrap();
        // A capital of this font lies within three quarters of its size, across and above the line.
        let (left, top, right) = (from.0, from.1 - 0.75 * size, from.0 + 0.75 * size);
        for corner in [(left, top), (right, top), (left, from.1), (right, from.1)] {
            let away = (corner.0 - centre.0).hypot(corner.1 - centre.1);
            assert!(
                away < radius,
                "turned {turn}: {corner:?} is {away} from the middle, past {radius}"
            );
        }
    }
}

fn grid(grid: Grid) -> Decorations {
    Decorations {
        grid: Some(grid),
        ..Default::default()
    }
}

#[test]
fn the_lines_of_the_map_s_own_grid_lie_at_multiples_of_their_spacing() {
    let crs = Crs::from_epsg(ZONE).unwrap();
    let size = (1000.0, 500.0);
    let area = Area {
        west: 500_000.0,
        south: 4_982_000.0,
        east: 501_000.0,
        north: 4_982_500.0,
    };
    let sketch = grid(Grid::default()).sketch(area, Some(&crs), size);
    let (mut across, mut down) = (Vec::new(), Vec::new());
    for points in lines(&sketch) {
        let (first, last) = (points[0], points[points.len() - 1]);
        if first.0 == last.0 {
            across.push(first.0.round());
            assert_eq!(first.1.min(last.1), 0.0, "a line from top to bottom");
            assert_eq!(first.1.max(last.1), 500.0, "a line from top to bottom");
        } else {
            assert_eq!(first.1, last.1);
            down.push(first.1.round());
        }
    }
    across.sort_by(f32::total_cmp);
    down.sort_by(f32::total_cmp);
    let steps = |count: usize| {
        (0..count)
            .map(|step| step as f32 * 100.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(across, steps(11));
    assert_eq!(down, steps(6));
    let texts = texts(&sketch);
    for words in ["500100", "500900", "4982100", "4982400"] {
        assert!(texts.contains(&words), "{words}: {texts:?}");
    }
    assert!(sketch.notes.is_empty());
    // Crosses where the lines meet, in their place: two short lines at each of the 66.
    let crosses = grid(Grid {
        crosses: true,
        ..Grid::default()
    });
    let sketch = crosses.sketch(area, Some(&crs), size);
    let lines = lines(&sketch);
    assert_eq!(lines.len(), 66 * 2);
    assert!(lines.iter().all(|points| {
        let length = (points[1].0 - points[0].0).hypot(points[1].1 - points[0].1);
        (length - 10.0).abs() < 1e-3
    }));
}

#[test]
fn a_spacing_too_fine_for_the_view_is_made_coarser_and_says_so() {
    let crs = Crs::from_epsg(ZONE).unwrap();
    let size = (1000.0, 500.0);
    let area = around(MIDDLE, 1.0, size);
    let fine = grid(Grid {
        spacing: Some(1.0),
        coordinates: false,
        ..Grid::default()
    });
    let sketch = fine.sketch(area, Some(&crs), size);
    assert_eq!(
        sketch.notes,
        ["the grid is drawn every 10 here: lines every 1 would be closer than 6 points"]
    );
    // From 499 500 to 500 500 across, 101 lines, and from 4 982 710 to 4 983 200 down, 50: never the million that a step of a
    // millimetre would be.
    assert_eq!(lines(&sketch).len(), 101 + 50);
    assert_eq!(sketch.spacing, Some((10.0, 10.0)));
    let typed = grid(Grid {
        spacing: Some(250.0),
        ..Grid::default()
    });
    let sketch = typed.sketch(area, Some(&crs), size);
    assert!(sketch.notes.is_empty());
    // 499 500 to 500 500, and 4 982 750 and 4 983 000.
    assert_eq!(lines(&sketch).len(), 5 + 2);
    assert_eq!(sketch.spacing, Some((250.0, 250.0)));
    assert_eq!(
        scale_bar(Units::Metric)
            .sketch(area, Some(&crs), size)
            .spacing,
        None
    );
}

/// The longitudes and latitudes of the points of every line of a sketch of `area`, in a map of `crs`.
fn in_degrees(sketch: &Sketch, area: Area, size: (f32, f32), crs: &Crs) -> Vec<Vec<(f64, f64)>> {
    let degrees = Crs::from_epsg(DEGREES).unwrap();
    let on_map = |(x, y): (f32, f32)| {
        (
            area.west + f64::from(x) / f64::from(size.0) * area.width(),
            area.north - f64::from(y) / f64::from(size.1) * area.height(),
        )
    };
    let lines = lines(sketch).into_iter().map(|points| {
        let points: Vec<(f64, f64)> = points.iter().copied().map(on_map).collect();
        let converted = convert_points(crs, &degrees, &points).unwrap();
        converted.into_iter().map(Option::unwrap).collect()
    });
    lines.collect()
}

#[test]
fn a_grid_in_degrees_follows_the_meridians_and_parallels_over_the_map() {
    let crs = Crs::from_epsg(ZONE).unwrap();
    let size = (1000.0, 800.0);
    // 6 degrees east, where the meridians lean by 2 degrees on the map: 20 metres a point.
    let east = (736_446.026_101_208_6, 4_987_329.504_698_914);
    let area = around(east, 20.0, size);
    let sketch = grid(Grid {
        epsg: Some(DEGREES),
        ..Grid::default()
    })
    .sketch(area, Some(&crs), size);
    // The view is about 0.25 degrees across, a meridian every 0.05, and 0.14 high, a parallel every 0.02.
    let (across, down) = (0.05, 0.02);
    // Half a point on the ground, which a line may leave its straight pieces by, in degrees.
    let (along_longitude, along_latitude) = (10.0 / 78_850.0, 10.0 / 111_130.0);
    let is_on = |value: f64, spacing: f64, tolerance: f64| {
        let off = value / spacing - (value / spacing).round();
        (off * spacing).abs() < tolerance
    };
    let (mut meridians, mut parallels) = (0, 0);
    for line in in_degrees(&sketch, area, size, &crs) {
        if line
            .iter()
            .all(|place| is_on(place.0, across, along_longitude))
        {
            meridians += 1;
        } else {
            assert!(
                line.iter()
                    .all(|place| is_on(place.1, down, along_latitude)),
                "{line:?}"
            );
            parallels += 1;
        }
    }
    assert!(meridians >= 4 && parallels >= 3, "{meridians} {parallels}");
    let texts = texts(&sketch);
    assert!(
        texts.contains(&"6.05°E") && texts.contains(&"45°N"),
        "{texts:?}"
    );
    // In degrees and minutes, the steps are minutes: 2 of them here.
    let sketch = grid(Grid {
        epsg: Some(DEGREES),
        degrees: Degrees::Minutes,
        ..Grid::default()
    })
    .sketch(area, Some(&crs), size);
    let texts = self::texts(&sketch);
    assert!(
        texts.contains(&"6°02'E") && texts.contains(&"45°04'N"),
        "{texts:?}"
    );
}

#[test]
fn across_the_date_line_the_longitudes_go_on_from_east_to_west() {
    // A Mercator map whose middle is at 150 degrees east, which the date line crosses.
    let crs = Crs::from_epsg(3832).unwrap();
    let degrees = Crs::from_epsg(DEGREES).unwrap();
    let corners = convert_points(&degrees, &crs, &[(175.0, -5.0), (-175.0, 5.0)]).unwrap();
    let [Some(south_west), Some(north_east)] = corners[..] else {
        panic!("{corners:?}")
    };
    let area = Area {
        west: south_west.0,
        south: south_west.1,
        east: north_east.0,
        north: north_east.1,
    };
    let size = (1000.0, 1000.0);
    let sketch = grid(Grid {
        epsg: Some(DEGREES),
        ..Grid::default()
    })
    .sketch(area, Some(&crs), size);
    let texts = texts(&sketch);
    for words in ["179°E", "180°", "179°W", "0°", "4°N", "4°S"] {
        assert!(texts.contains(&words), "{words}: {texts:?}");
    }
    // No line jumps across the map, as one going round the other way would.
    for points in lines(&sketch) {
        for pair in points.windows(2) {
            let step = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            assert!(step < 200.0, "{pair:?}");
        }
    }
}

#[test]
fn around_a_pole_the_meridians_meet_in_its_middle() {
    // The north polar stereographic map of the NSIDC, whose middle, the pole, is a little off the middle of the view.
    let crs = Crs::from_epsg(3413).unwrap();
    let size = (1000.0, 1000.0);
    let area = around((7_000.0, 13_000.0), 2000.0, size);
    let sketch = grid(Grid {
        epsg: Some(DEGREES),
        ..Grid::default()
    })
    .sketch(area, Some(&crs), size);
    // Every meridian reaches the pole: 3.5 points left of the middle and 6.5 below it.
    let pole = (496.5, 506.5);
    for points in self::lines(&sketch) {
        let nearest = (points.iter())
            .map(|point| (point.0 - pole.0).hypot(point.1 - pole.1))
            .fold(f32::MAX, f32::min);
        let is_meridian = nearest < 50.0;
        assert!(!is_meridian || nearest < 0.01, "{nearest}");
    }
    let lines = in_degrees(&sketch, area, size, &crs);
    // Meridians every 50 degrees, all round; parallels every 2 degrees, the 13 degrees from the corners up to the pole being
    // 1000 points high, and none at the pole itself.
    // At the pole itself, every longitude is the same place.
    let away: Vec<Vec<(f64, f64)>> = (lines.iter())
        .map(|line| {
            line.iter()
                .copied()
                .filter(|place| place.1 < 89.99)
                .collect()
        })
        .collect();
    let meridians: Vec<f64> = (away.iter())
        .filter(|line| !line.is_empty())
        // Points of a sketch are within a ten-thousandth of a point, a few millionths of a degree here.
        .filter(|line| line.iter().all(|place| (place.0 - line[0].0).abs() < 1e-4))
        .map(|line| line[0].0.round())
        .collect();
    let mut meridians = meridians;
    // Each in one piece from the edge to the pole: where one piece ends, the next began, and they are one line.
    assert_eq!(meridians.len(), 7, "{meridians:?}");
    meridians.sort_by(f64::total_cmp);
    meridians.dedup();
    assert_eq!(meridians, [-150.0, -100.0, -50.0, 0.0, 50.0, 100.0, 150.0]);
    let mut parallels: Vec<f64> = (lines.iter())
        // Within half a point of the parallel, 1000 metres here.
        .filter(|line| line.iter().all(|place| (place.1 - line[0].1).abs() < 0.01))
        .map(|line| line[0].1.round())
        .collect();
    parallels.sort_by(f64::total_cmp);
    parallels.dedup();
    assert_eq!(parallels, [78.0, 80.0, 82.0, 84.0, 86.0, 88.0]);
}

#[test]
fn where_the_grid_s_system_does_not_reach_there_is_no_grid_and_it_says_so() {
    let crs = Crs::from_epsg(DEGREES).unwrap();
    let size = (500.0, 500.0);
    // A hundred degrees east is far from zone 31 of UTM, which is used from 0 to 6 degrees east. PROJ still gives numbers for
    // some places there, which mean nothing.
    let area = around((100.0, 0.0), 0.02, size);
    let sketch = grid(Grid {
        epsg: Some(ZONE),
        ..Grid::default()
    })
    .sketch(area, Some(&crs), size);
    assert!(sketch.marks.is_empty());
    assert_eq!(
        sketch.notes,
        ["there is no grid: its coordinate system does not reach this part of the map"]
    );
    let sketch = grid(Grid {
        epsg: Some(ZONE),
        ..Grid::default()
    })
    .sketch(area, None, size);
    assert_eq!(
        sketch.notes,
        ["there is no grid in another coordinate system: the map has none"]
    );
}

#[test]
fn decorations_in_one_place_are_stacked_and_all_stay_inside_the_view() {
    let crs = Crs::from_epsg(ZONE).unwrap();
    let size = (600.0, 400.0);
    let caption = |text: &str, place| {
        Some(Caption {
            text: text.to_owned(),
            place,
        })
    };
    let decorations = Decorations {
        scale_bar: Some(ScaleBar::default()),
        north_arrow: Some(NorthArrow::default()),
        grid: Some(Grid::default()),
        title: caption("Survey of the hills", Place::Top),
        note: caption("Made with Geotiffy", Place::BottomLeft),
    };
    let sketch = decorations.sketch(around(MIDDLE, 1.0, size), Some(&crs), size);
    let mut points = Vec::new();
    for mark in &sketch.marks {
        match mark {
            Mark::Line { points: line, .. } => points.extend(line),
            Mark::Fill { corners, .. } => points.extend(corners),
            Mark::Text { from, .. } => points.push(from),
        }
    }
    assert!(
        points
            .iter()
            .all(|point| (0.0..=size.0).contains(&point.0) && (0.0..=size.1).contains(&point.1))
    );
    // The boxes of the note and the bar, at the bottom left: the bar below, the note above it, apart.
    let boxes: Vec<[f32; 4]> = (sketch.marks.iter())
        .filter_map(|mark| match mark {
            Mark::Fill { corners, .. }
                if corners.len() == 4 && corners[0] == (10.0, corners[0].1) =>
            {
                Some([corners[0].0, corners[0].1, corners[2].0, corners[2].1])
            }
            _ => None,
        })
        .collect();
    let (bar, note) = (boxes[boxes.len() - 2], boxes[boxes.len() - 1]);
    assert!((bar[3] - (size.1 - 10.0)).abs() < 1e-3, "{bar:?}");
    assert!((note[3] - (bar[1] - 10.0)).abs() < 1e-3, "{note:?} {bar:?}");
    let texts = texts(&sketch);
    assert!(texts.contains(&"Survey of the hills") && texts.contains(&"Made with Geotiffy"));
}

/// The boxes that texts stand on, as left, top, right and bottom.
fn text_boxes(sketch: &Sketch) -> Vec<[f32; 4]> {
    let boxes = sketch.marks.iter().filter_map(|mark| match mark {
        Mark::Fill { corners, colour } if colour[3] == 210 => {
            Some([corners[0].0, corners[0].1, corners[2].0, corners[2].1])
        }
        _ => None,
    });
    boxes.collect()
}

#[test]
fn the_grid_leaves_out_labels_under_other_decorations_which_keep_to_the_room_they_are_given() {
    let crs = Crs::from_epsg(ZONE).unwrap();
    let size = (600.0, 400.0);
    let decorations = Decorations {
        scale_bar: Some(ScaleBar::default()),
        grid: Some(Grid::default()),
        title: Some(Caption {
            text: "Hills".to_owned(),
            place: Place::Top,
        }),
        ..Default::default()
    };
    let area = around(MIDDLE, 1.0, size);
    // Something covers the top 60 points, as the toolbar of the window does.
    let room = [0.0, 60.0, 600.0, 400.0];
    let sketch = Decorator::new(Some(&crs)).sketch_in(&decorations, area, size, room);
    let boxes = text_boxes(&sketch);
    // The labels of the grid at the bottom, the bar's box at the bottom left, the title's at the top.
    assert!(boxes.len() > 3, "{boxes:?}");
    for (place, one) in boxes.iter().enumerate() {
        for other in &boxes[place + 1..] {
            let overlap =
                one[0] < other[2] && other[0] < one[2] && one[1] < other[3] && other[1] < one[3];
            assert!(!overlap, "{one:?} covers {other:?}");
        }
    }
    let title = boxes
        .iter()
        .find(|it| it[1] < 100.0 && it[0] > 200.0)
        .unwrap();
    assert!((title[1] - 70.0).abs() < 1e-3, "{title:?}");
    // No label of the grid under what covers the top, though a parallel lies there.
    assert!(boxes.iter().all(|it| it[1] >= 60.0), "{boxes:?}");
    // The grid still covers the whole view.
    assert!(
        lines(&sketch)
            .iter()
            .any(|line| line.iter().any(|point| point.1 < 1.0))
    );
    // Without the room, the title is at the top of the view.
    let whole = decorations.sketch(area, Some(&crs), size);
    let title = text_boxes(&whole)
        .into_iter()
        .find(|it| it[1] < 100.0 && it[0] > 200.0)
        .unwrap();
    assert!((title[1] - 10.0).abs() < 1e-3, "{title:?}");
}

#[test]
fn a_picture_of_a_project_shows_its_decorations_and_says_what_could_not_be_drawn() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_hills(&file, ZONE, (500_000.0, 4_983_000.0), (2.0, -2.0));
    let style = Raster::open(&file).unwrap().first_style().unwrap();
    let mut project = Project {
        crs: None,
        view: None,
        layers: vec![ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            name: "hills".to_owned(),
            is_visible: true,
            opacity: 1.0,
            content: LayerContent::File {
                tiles: None,
                file: file.clone(),
                style,
                layer: None,
            },
        }],
        scene: None,
        arranged: Default::default(),
        views: Default::default(),
    };
    let draw = |project: &Project| {
        let go_on = &mut |_| ControlFlow::Continue(());
        project.draw(400, &Web::new(None), &[], go_on).unwrap()
    };
    let plain = draw(&project);
    project.arranged.decorations = Decorations {
        scale_bar: Some(ScaleBar::default()),
        grid: Some(Grid {
            epsg: Some(DEGREES),
            spacing: Some(1e-7),
            ..Grid::default()
        }),
        ..Default::default()
    };
    let decorated = draw(&project);
    let changed = |rows: std::ops::Range<usize>| {
        let picture = &decorated.drawing.picture;
        let row = picture.width * 4;
        let (one, other) = (&plain.drawing.picture.rgba, &picture.rgba);
        rows.flat_map(|row_at| (row_at * row)..((row_at + 1) * row))
            .filter(|&at| one[at] != other[at])
            .count()
    };
    let height = plain.drawing.picture.height;
    // The bar at the bottom changed the pixels there.
    assert!(changed(height - 30..height) > 500);
    assert!(
        decorated
            .notes
            .iter()
            .any(|note| note.starts_with("the grid is drawn every")),
        "{:?}",
        decorated.notes
    );
    assert_ne!(plain.drawing.picture.rgba, decorated.drawing.picture.rgba);
}

#[test]
fn a_project_keeps_its_decorations_and_only_then_is_of_version_8() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("map.geotiffy");
    let mut project = Project {
        crs: Some(Crs::from_epsg(ZONE).unwrap()),
        view: Some(around(MIDDLE, 1.0, (100.0, 100.0))),
        layers: Vec::new(),
        scene: None,
        arranged: Default::default(),
        views: Default::default(),
    };
    let saved = |project: &Project| -> serde_json::Value {
        project.save(&file, true).unwrap();
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap()
    };
    let document = saved(&project);
    assert_eq!(document["geotiffy_project"], 1);
    assert!(document.get("decorations").is_none());
    project.arranged.decorations = Decorations {
        scale_bar: Some(ScaleBar {
            units: Units::Imperial,
            place: Place::BottomRight,
        }),
        north_arrow: Some(NorthArrow {
            north: North::Grid,
            place: Place::TopLeft,
        }),
        grid: Some(Grid {
            epsg: Some(DEGREES),
            spacing: Some(0.25),
            crosses: true,
            degrees: Degrees::Minutes,
            coordinates: false,
        }),
        // A control character, as a file changed by hand might hold, is left out.
        title: Some(Caption {
            text: "Hills\u{1b}".to_owned(),
            place: Place::Top,
        }),
        note: Some(Caption {
            text: "2026".to_owned(),
            place: Place::Bottom,
        }),
    };
    let document = saved(&project);
    assert_eq!(document["geotiffy_project"], 8);
    let kept = &document["decorations"];
    assert_eq!(
        kept["scale_bar"],
        serde_json::json!({"units": "imperial", "place": "bottom-right"})
    );
    assert_eq!(
        kept["grid"],
        serde_json::json!({"epsg": 4326, "spacing": 0.25, "crosses": true, "degrees": "minutes", "coordinates": false})
    );
    let opened = Project::load(&file).unwrap();
    let mut expected = project.arranged.decorations.clone();
    expected.title.as_mut().unwrap().text = "Hills".to_owned();
    assert_eq!(opened.arranged.decorations, expected);
}

#[test]
fn a_decorator_kept_for_many_views_draws_what_a_new_one_would() {
    let crs = Crs::from_epsg(ZONE).unwrap();
    let size = (800.0, 600.0);
    let mut decorator = Decorator::new(Some(&crs));
    assert!(decorator.is_for(Some(&crs)));
    assert!(!decorator.is_for(None));
    let everything = |epsg| Decorations {
        grid: Some(Grid {
            epsg,
            ..Default::default()
        }),
        ..scale_bar(Units::Metric)
    };
    // The grid's system changes between views, and changes back.
    for (epsg, units_per_point) in [
        (None, 2.0),
        (Some(DEGREES), 5.0),
        (Some(DEGREES), 3.0),
        (None, 4.0),
    ] {
        let decorations = everything(epsg);
        let area = around(MIDDLE, units_per_point, size);
        let kept = decorator.sketch(&decorations, area, size);
        assert_eq!(kept, decorations.sketch(area, Some(&crs), size));
        assert!(
            texts(&kept)
                .iter()
                .any(|text| text.ends_with('°') || text.ends_with("°E"))
                == epsg.is_some()
        );
    }
}
