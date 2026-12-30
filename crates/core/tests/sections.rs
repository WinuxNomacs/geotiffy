//! Sections across a line: where they lie, the cut and fill between two surfaces in them, and their drawing.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::Dataset;
use gdal::vector::LayerAccess;
use geotiffy_core::{Crs, PlacedRaster, Raster, Ruler, Sections};
use tempfile::TempDir;
use test_files::GROUND_CORNER;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn utm() -> Crs {
    Crs::from_epsg(32631).unwrap()
}

/// A place `east` and `south` metres from the corner of the ground.
fn at(east: f64, south: f64) -> (f64, f64) {
    (GROUND_CORNER.0 + east, GROUND_CORNER.1 - south)
}

/// The ground of the test files, 300 by 300 pixels of 1 m, plus `change`, which takes metres east and north of the corner.
fn ground(folder: &TempDir, name: &str, change: impl Fn(f64, f64) -> f64) -> PathBuf {
    let path = folder.path().join(name);
    test_files::write_ground(&path, GROUND_CORNER, 1.0, (300, 300), (0.0, 0.0), change);
    path
}

fn placed(path: &Path) -> PlacedRaster {
    PlacedRaster::new(Raster::open(path).unwrap(), Some(&utm())).unwrap()
}

fn close(one: f64, other: f64, within: f64) -> bool {
    (one - other).abs() <= within
}

#[test]
fn sections_lie_square_to_a_straight_line_at_even_distances_and_one_at_its_end() {
    // Without a coordinate system distances are those of the map, so they come out exactly.
    let ruler = Ruler::new(None).unwrap();
    let sections = Sections::across(&[(0.0, 0.0), (210.0, 0.0)], &ruler, 50.0, 30.0, 1.0).unwrap();
    let along: Vec<f64> = sections.list.iter().map(|it| it.along).collect();
    assert_eq!(along, [0.0, 50.0, 100.0, 150.0, 200.0, 210.0]);
    assert!(!sections.in_metres);
    assert_eq!(sections.length, 210.0);
    assert!(sections.crossing.is_empty());
    for section in &sections.list {
        assert_eq!(section.centre, (section.along, 0.0));
        // Looking east, the left lies to the north.
        let [left, right] = section.ends();
        assert!(
            close(left.0, section.along, 1e-9) && close(left.1, 15.0, 1e-9),
            "{left:?}"
        );
        assert!(
            close(right.0, section.along, 1e-9) && close(right.1, -15.0, 1e-9),
            "{right:?}"
        );
        let last = section.across.points.len() - 1;
        assert_eq!((section.offset(0), section.offset(last)), (-15.0, 15.0));
        assert_eq!(section.across.points.len(), 31);
        let middle = section
            .across
            .points
            .iter()
            .position(|it| it.place == section.centre);
        assert_eq!(section.offset(middle.unwrap()), 0.0);
    }
    // A line exactly as long as the distances: no second section at its end.
    let sections = Sections::across(&[(0.0, 0.0), (0.0, 200.0)], &ruler, 50.0, 10.0, 1.0).unwrap();
    assert_eq!(sections.list.len(), 5);
    // Looking north, the left lies to the west.
    assert_eq!(sections.list[0].ends(), [(-5.0, 0.0), (5.0, 0.0)]);
}

#[test]
fn a_section_on_a_corner_of_the_line_is_square_to_both_of_its_sides() {
    let ruler = Ruler::new(None).unwrap();
    let line = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)];
    let sections = Sections::across(&line, &ruler, 100.0, 20.0, 1.0).unwrap();
    assert_eq!(sections.list.len(), 3);
    let corner = &sections.list[1];
    assert_eq!((corner.along, corner.centre), (100.0, (100.0, 0.0)));
    let [left, right] = corner.ends();
    let reach = 10.0 / 2f64.sqrt();
    assert!(
        close(left.0, 100.0 - reach, 1e-9) && close(left.1, reach, 1e-9),
        "{left:?}"
    );
    assert!(
        close(right.0, 100.0 + reach, 1e-9) && close(right.1, -reach, 1e-9),
        "{right:?}"
    );
    // On the second side, square to it alone.
    assert_eq!(sections.list[2].ends(), [(90.0, 100.0), (110.0, 100.0)]);
}

#[test]
fn sections_that_cross_where_the_line_bends_sharply_are_said() {
    let ruler = Ruler::new(None).unwrap();
    // A hairpin: up 100, and down again 10 to the east.
    let line = [(0.0, 0.0), (0.0, 100.0), (10.0, 100.0), (10.0, 0.0)];
    let narrow = Sections::across(&line, &ruler, 20.0, 8.0, 1.0).unwrap();
    assert!(narrow.crossing.is_empty(), "{:?}", narrow.crossing);
    let wide = Sections::across(&line, &ruler, 20.0, 40.0, 1.0).unwrap();
    assert!(!wide.crossing.is_empty());
    // The section on the first corner reaches across to the leg that comes back, where the next one lies.
    let at = |along: f64| wide.list.iter().position(|it| it.along == along).unwrap();
    assert!(
        wide.crossing.contains(&(at(100.0), at(120.0))),
        "{:?}",
        wide.crossing
    );
    for &(one, other) in &wide.crossing {
        assert!(one < other);
    }
}

#[test]
fn wrong_distances_and_too_many_sections_are_refused() {
    let ruler = Ruler::new(None).unwrap();
    let line = [(0.0, 0.0), (100.0, 0.0)];
    let error = |every: f64, width: f64| {
        Sections::across(&line, &ruler, every, width, 1.0)
            .unwrap_err()
            .to_string()
    };
    assert!(
        error(0.0, 10.0).contains("distance between sections"),
        "{}",
        error(0.0, 10.0)
    );
    assert!(error(f64::NAN, 10.0).contains("distance between sections"));
    assert!(error(10.0, -1.0).contains("width of the sections"));
    assert!(
        error(0.001, 10.0).contains("more than 10000 sections"),
        "{}",
        error(0.001, 10.0)
    );
    let error = Sections::across(&[(0.0, 0.0)], &ruler, 10.0, 10.0, 1.0).unwrap_err();
    assert!(error.to_string().contains("two places"), "{error}");
}

#[test]
fn cut_and_fill_in_each_section_and_between_them_come_close_to_those_of_the_grid() {
    let folder = TempDir::new().unwrap();
    let before = ground(&folder, "before.tif", |_, _| 0.0);
    // Lowered in the west of the line and raised in its east, evenly, from 1.6 m down to 2.4 m up: between sections the change
    // is even, as the mean of their areas takes it to be.
    let after = ground(&folder, "after.tif", |x, _| (x - 130.0) / 50.0);
    let (before, after) = (placed(&before), placed(&after));
    let ruler = Ruler::new(Some(&utm())).unwrap();
    let line = [at(50.0, 150.0), at(250.0, 150.0)];
    let sections = Sections::across(&line, &ruler, 20.0, 60.0, 1.0).unwrap();
    assert!(sections.in_metres);
    // UTM draws the ground a little smaller near its middle, so the line is longer on the ground than on the map, and the last
    // section lies a little beyond 200 m.
    assert!(
        close(sections.length, 200.0 / 0.9996, 0.01),
        "{}",
        sections.length
    );
    assert_eq!(sections.list.len(), 12);
    let values = sections
        .values(&[(&before, 1), (&after, 1)], &mut go_on)
        .unwrap();
    assert_eq!(values.len(), 12);
    let compared = sections.compare(&values, 0, 1).unwrap();
    for (section, area) in sections.list.iter().zip(&compared.areas) {
        // 60 m across, by the change at the nearest pixel, within half a pixel of the middle.
        let change = (section.centre.0 - GROUND_CORNER.0 - 130.0) / 50.0;
        let (cut, fill) = (60.0 * (-change).max(0.0), 60.0 * change.max(0.0));
        assert!(
            close(area.cut, cut, 0.7) && close(area.fill, fill, 0.7),
            "{section:?} {area:?}"
        );
        assert_eq!(area.without_data, 0.0);
    }
    assert_eq!(compared.between.len(), 11);
    let total = compared.total;
    // 60 m across times the triangles of the change, west and east of 130 m, on the ground.
    let (cut, fill) = (
        60.0 * 80.0 * 1.6 / 2.0 / 0.9996,
        60.0 * 120.0 * 2.4 / 2.0 / 0.9996,
    );
    assert!(
        close(total.cut, cut, cut * 0.015) && close(total.fill, fill, fill * 0.015),
        "{total:?}"
    );
    let grid = (sections.volumes_in_strip(
        (before.raster(), 1),
        (after.raster(), 1),
        Some(&utm()),
        &mut go_on,
    ))
    .unwrap();
    assert!(
        close(grid.fill, total.fill, total.fill * 0.015),
        "{grid:?} {total:?}"
    );
    assert!(
        close(grid.cut, total.cut, total.cut * 0.015),
        "{grid:?} {total:?}"
    );
    // Each section in the table, and the volume from it to the next.
    let csv = compared.table(&sections).csv();
    assert!(
        csv.starts_with("section,along,cut_area,fill_area,without_data,cut_to_next,fill_to_next\n"),
        "{csv}"
    );
    assert_eq!(csv.lines().count(), 13);
    assert!(csv.lines().nth(1).unwrap().starts_with("1,0,"), "{csv}");
}

#[test]
fn a_section_wider_than_the_surfaces_has_no_data_beyond_them_and_counts_none_there() {
    let folder = TempDir::new().unwrap();
    let before = placed(&ground(&folder, "before.tif", |_, _| 0.0));
    let after = placed(&ground(&folder, "after.tif", |_, _| 2.0));
    let ruler = Ruler::new(Some(&utm())).unwrap();
    // 10 m inside the northern edge: of 60 m across, 20 m lie beyond it.
    let line = [at(50.0, 10.0), at(150.0, 10.0)];
    let sections = Sections::across(&line, &ruler, 50.0, 60.0, 1.0).unwrap();
    let values = sections
        .values(&[(&before, 1), (&after, 1)], &mut go_on)
        .unwrap();
    let first = &values[0][0].values;
    assert!(first[0].is_none() && first[first.len() - 1].is_some());
    let compared = sections.compare(&values, 0, 1).unwrap();
    for area in &compared.areas {
        assert!(close(area.without_data, 20.0, 1.0), "{area:?}");
        assert!(close(area.fill, 80.0, 2.0) && area.cut == 0.0, "{area:?}");
    }
}

#[test]
fn the_places_of_all_sections_are_one_table_with_a_column_for_each_surface() {
    let folder = TempDir::new().unwrap();
    let before = placed(&ground(&folder, "before.tif", |_, _| 0.0));
    let after = placed(&ground(&folder, "after.tif", |_, _| 2.0));
    let ruler = Ruler::new(Some(&utm())).unwrap();
    let sections =
        Sections::across(&[at(50.0, 50.0), at(50.0, 150.0)], &ruler, 50.0, 10.0, 1.0).unwrap();
    let values = sections
        .values(&[(&before, 1), (&after, 1)], &mut go_on)
        .unwrap();
    let csv = sections.table(&values, &["before", "after"]).csv();
    assert!(
        csv.starts_with("section,along,offset,x,y,before,after\n"),
        "{csv}"
    );
    let places: usize = sections.list.iter().map(|it| it.across.points.len()).sum();
    assert_eq!(csv.lines().count(), places + 1);
    let first: Vec<f64> = (csv.lines().nth(1).unwrap().split(','))
        .map(|it| it.parse().unwrap())
        .collect();
    assert_eq!(first[..2], [1.0, 0.0]);
    assert!(close(first[2], -5.0, 1e-6), "{csv}");
    assert!(close(first[6] - first[5], 2.0, 1e-4), "{csv}");
}

#[test]
fn a_drawing_shows_each_section_flat_one_under_the_other_with_a_layer_for_each_surface() {
    let folder = TempDir::new().unwrap();
    let before = placed(&ground(&folder, "before.tif", |_, _| 0.0));
    let after = placed(&ground(&folder, "after.tif", |_, _| 2.0));
    let ruler = Ruler::new(Some(&utm())).unwrap();
    let sections = Sections::across(
        &[at(50.0, 150.0), at(150.0, 150.0)],
        &ruler,
        50.0,
        40.0,
        1.0,
    )
    .unwrap();
    let values = sections
        .values(&[(&before, 1), (&after, 1)], &mut go_on)
        .unwrap();
    let path = folder.path().join("sections.dxf");
    sections
        .write_drawing(&values, &["before", "after: new"], &path, &[], false)
        .unwrap();
    let dataset = Dataset::open(&path).unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let (mut lines, mut texts) = (Vec::new(), Vec::new());
    for feature in layer.features() {
        let name = (feature.field_as_string(feature.field_index("Layer").unwrap()))
            .unwrap()
            .unwrap();
        let shape = feature.geometry().unwrap();
        match (feature.field_as_string(feature.field_index("Text").unwrap())).unwrap() {
            Some(text) if !text.is_empty() => texts.push(text),
            _ => {
                let mut points = Vec::new();
                shape.get_points(&mut points);
                lines.push((name, points));
            }
        }
    }
    assert_eq!(texts.len(), 8, "{texts:?}");
    assert!(texts[0].starts_with("Section 1 at 0"), "{texts:?}");
    assert!(texts.iter().any(|it| it.starts_with("Datum ")), "{texts:?}");
    // A line under each section and one through its middle, and one for each surface.
    let named = |name: &str| lines.iter().filter(|(layer, _)| layer == name).count();
    assert_eq!(named("SECTIONS"), 8);
    assert_eq!(named("before"), 4);
    assert_eq!(named("after_ new"), 4);
    // Across, at true scale: from 20 m left of the line to 20 m right of it, the later 2 m above the earlier.
    let surface = |name: &str| &lines.iter().find(|(layer, _)| layer == name).unwrap().1;
    let (one, other) = (surface("before"), surface("after_ new"));
    assert!(
        close(one[0].0, -20.0, 1e-6) && close(one[one.len() - 1].0, 20.0, 1e-6),
        "{one:?}"
    );
    assert!(close(other[0].1 - one[0].1, 2.0, 1e-4));
    // The second lies below the first.
    let lowest =
        |points: &[(f64, f64, f64)]| points.iter().map(|it| it.1).fold(f64::INFINITY, f64::min);
    let firsts: Vec<f64> = (lines.iter())
        .filter(|(layer, _)| layer == "before")
        .map(|(_, points)| lowest(points))
        .collect();
    assert!(
        firsts[0] > firsts[1] && firsts[1] > firsts[2] && firsts[2] > firsts[3],
        "{firsts:?}"
    );
    let error = sections.write_drawing(
        &values,
        &["a", "b"],
        &folder.path().join("s.png"),
        &[],
        false,
    );
    assert!(error.unwrap_err().to_string().contains(".dxf"));
}

#[test]
fn surfaces_without_a_system_are_compared_in_the_unit_of_the_later_one() {
    let folder = TempDir::new().unwrap();
    let write = |name: &str, height: f32, unit: &str| {
        let path = folder.path().join(name);
        test_files::write_numbers(&path, (100, 100), &[height; 100 * 100]);
        test_files::measure_in(&path, unit);
        PlacedRaster::new(Raster::open(&path).unwrap(), None).unwrap()
    };
    let (before, after) = (
        write("before.tif", 10.0, "m"),
        write("after.tif", 40.0, "ft"),
    );
    let ruler = Ruler::new(None).unwrap();
    let line = [(20.0, -50.0), (80.0, -50.0)];
    let sections = Sections::across(&line, &ruler, 30.0, 10.0, 1.0).unwrap();
    let values = sections
        .values(&[(&before, 1), (&after, 1)], &mut go_on)
        .unwrap();
    let compared = sections.compare(&values, 0, 1).unwrap();
    assert!(!compared.in_metres);
    for area in &compared.areas {
        let higher = 40.0 - 10.0 / 0.3048;
        assert!(close(area.fill, higher * 10.0, 1e-3), "{area:?}");
        assert_eq!(area.cut, 0.0);
    }
}

#[test]
fn surfaces_without_a_system_whose_values_are_no_lengths_are_compared_as_they_are() {
    let folder = TempDir::new().unwrap();
    let write = |name: &str, height: f32, unit: Option<&str>| {
        let path = folder.path().join(name);
        test_files::write_numbers(&path, (100, 100), &[height; 100 * 100]);
        if let Some(unit) = unit {
            test_files::measure_in(&path, unit);
        }
        PlacedRaster::new(Raster::open(&path).unwrap(), None).unwrap()
    };
    let (before, after) = (
        write("a.tif", 10.0, Some("mGal")),
        write("b.tif", 12.0, None),
    );
    let ruler = Ruler::new(None).unwrap();
    let line = [(20.0, -50.0), (80.0, -50.0)];
    let sections = Sections::across(&line, &ruler, 30.0, 10.0, 1.0).unwrap();
    let values = sections
        .values(&[(&before, 1), (&after, 1)], &mut go_on)
        .unwrap();
    let compared = sections.compare(&values, 0, 1).unwrap();
    for area in &compared.areas {
        assert!(close(area.fill, 20.0, 1e-6), "{area:?}");
    }
}
