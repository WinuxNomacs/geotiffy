//! Tools that take two layers: how the features of one lie against those of the other. Each case is worked out by hand on
//! squares and lines whose answer can be seen.

use std::ops::ControlFlow;

use geotiffy_core::{Entry, Features, Overlay, PointTable, Relation, ShapeKind, transform_point};

use crate::shape_tools::{area, go_on, layer, read};

fn point((x, y): (f64, f64)) -> String {
    format!(r#"{{"type": "Point", "coordinates": [{x}, {y}]}}"#)
}

fn line(corners: &[(f64, f64)]) -> String {
    let corners: Vec<String> = corners.iter().map(|(x, y)| format!("[{x}, {y}]")).collect();
    format!(
        r#"{{"type": "LineString", "coordinates": [{}]}}"#,
        corners.join(", ")
    )
}

fn polygon(corners: &[(f64, f64)]) -> String {
    let corners: Vec<String> = corners.iter().map(|(x, y)| format!("[{x}, {y}]")).collect();
    format!(
        r#"{{"type": "Polygon", "coordinates": [[{}]]}}"#,
        corners.join(", ")
    )
}

fn square(west: f64, south: f64, east: f64, north: f64) -> String {
    polygon(&[
        (west, south),
        (east, south),
        (east, north),
        (west, north),
        (west, south),
    ])
}

/// A layer in UTM 32N of these shapes, without values.
fn shapes(folder: &tempfile::TempDir, name: &str, shapes: &[String]) -> Features {
    let features: Vec<(&str, &str)> = shapes.iter().map(|it| (it.as_str(), "{}")).collect();
    read(&layer(folder.path(), name, Some(32632), &features))
}

#[test]
fn select_by_location_takes_the_features_that_pass_one_of_the_tests() {
    let folder = tempfile::tempdir().unwrap();
    let other = shapes(&folder, "other.geojson", &[square(0.0, 0.0, 10.0, 10.0)]);
    let features = shapes(
        &folder,
        "features.geojson",
        &[
            point((5.0, 5.0)),
            point((10.0, 5.0)),
            point((20.0, 20.0)),
            line(&[(-5.0, 5.0), (15.0, 5.0)]),
            square(5.0, 5.0, 15.0, 15.0),
            // The same square, from another corner and the other way round.
            polygon(&[
                (0.0, 10.0),
                (10.0, 10.0),
                (10.0, 0.0),
                (0.0, 0.0),
                (0.0, 10.0),
            ]),
            line(&[(10.0, 10.0), (20.0, 20.0)]),
            square(2.0, 2.0, 4.0, 4.0),
        ],
    );
    let related =
        |tests: &[Relation]| (features.related(tests, &other, None, None, &mut go_on())).unwrap();
    assert_eq!(related(&[Relation::Intersects]), [0, 1, 3, 4, 5, 6, 7]);
    assert_eq!(related(&[Relation::Touches]), [1, 6]);
    assert_eq!(related(&[Relation::Within]), [0, 5, 7]);
    assert_eq!(related(&[Relation::Contains]), [5]);
    assert_eq!(related(&[Relation::Crosses]), [3]);
    assert_eq!(related(&[Relation::Overlaps]), [4]);
    assert_eq!(related(&[Relation::Equals]), [5]);
    assert_eq!(related(&[Relation::Apart]), [2]);
    assert_eq!(related(&[Relation::Touches, Relation::Apart]), [1, 2, 6]);

    // Only some of each.
    let some = features.related(
        &[Relation::Intersects],
        &other,
        Some(&[2, 0]),
        None,
        &mut go_on(),
    );
    assert_eq!(some.unwrap(), [0]);
    let against_none = features.related(&[Relation::Apart], &other, None, Some(&[]), &mut go_on());
    assert_eq!(against_none.unwrap(), [0, 1, 2, 3, 4, 5, 6, 7]);
    let beyond = features.related(
        &[Relation::Intersects],
        &other,
        None,
        Some(&[1]),
        &mut go_on(),
    );
    assert_eq!(
        beyond.unwrap_err().to_string(),
        "there is no feature 1: there are 1"
    );
    let untested = features.related(&[], &other, None, None, &mut go_on());
    assert_eq!(
        untested.unwrap_err().to_string(),
        "say how the features must lie against the other's"
    );
}

#[test]
fn the_other_layer_is_taken_into_the_coordinate_system_of_the_first() {
    let folder = tempfile::tempdir().unwrap();
    let other = shapes(
        &folder,
        "other.geojson",
        &[square(500_000.0, 5_000_000.0, 500_100.0, 5_000_100.0)],
    );
    let inside = transform_point(32632, 4326, 500_050.0, 5_000_050.0).unwrap();
    let outside = transform_point(32632, 4326, 500_150.0, 5_000_050.0).unwrap();
    let points = [(point(inside), "{}"), (point(outside), "{}")];
    let points: Vec<(&str, &str)> = points
        .iter()
        .map(|(it, values)| (it.as_str(), *values))
        .collect();
    let in_degrees = read(&layer(
        folder.path(),
        "degrees.geojson",
        Some(4326),
        &points,
    ));
    let within = in_degrees.related(&[Relation::Within], &other, None, None, &mut go_on());
    assert_eq!(within.unwrap(), [0]);
    let contains = other.related(&[Relation::Contains], &in_degrees, None, None, &mut go_on());
    assert_eq!(contains.unwrap(), [0]);

    // A table of points says nothing of its system (GeoJSON is in degrees when it says nothing).
    let table = folder.path().join("unplaced.csv");
    std::fs::write(&table, "x,y\n500050,5000050\n").unwrap();
    let unplaced = PointTable::open(&table, None, &mut go_on()).unwrap();
    assert_eq!(unplaced.info().crs, None);
    let without = unplaced.related(&[Relation::Within], &other, None, None, &mut go_on());
    assert_eq!(
        without.unwrap_err().to_string(),
        "the first layer has no coordinate system and the other has one: say which it is in first"
    );
    let against_without = other.related(&[Relation::Within], &unplaced, None, None, &mut go_on());
    assert_eq!(
        against_without.unwrap_err().to_string(),
        "the other layer has no coordinate system and the first has one: say which it is in first"
    );
}

#[test]
fn many_features_are_each_tested_against_the_others_near_them_and_a_stop_is_heard() {
    let folder = tempfile::tempdir().unwrap();
    let other = shapes(
        &folder,
        "other.geojson",
        &[
            square(10.0, 10.0, 20.0, 20.0),
            square(100.0, 100.0, 110.0, 110.0),
        ],
    );
    let grid: Vec<String> = (0..51)
        .flat_map(|y| (0..51).map(move |x| point((f64::from(x), f64::from(y)))))
        .collect();
    let points = shapes(&folder, "points.geojson", &grid);
    let count = |tests: &[Relation]| {
        let related = points.related(tests, &other, None, None, &mut go_on());
        related.unwrap().len()
    };
    // Inside, from 11 to 19 each way; on the outline, the 11 of each side, corners once.
    assert_eq!(count(&[Relation::Within]), 81);
    assert_eq!(count(&[Relation::Touches]), 40);
    assert_eq!(count(&[Relation::Apart]), 51 * 51 - 121);
    let within = points.related(&[Relation::Within], &other, None, None, &mut go_on());
    let is_inside = |row: usize| (11..=19).contains(&(row % 51)) && (11..=19).contains(&(row / 51));
    assert!(within.unwrap().into_iter().all(is_inside));

    let mut asked = 0;
    let mut stop = |_: f64| {
        asked += 1;
        match asked {
            1 => ControlFlow::Continue(()),
            _ => ControlFlow::Break(()),
        }
    };
    let stopped = points.related(&[Relation::Within], &other, None, None, &mut stop);
    assert!(stopped.unwrap_err().is_cancelled());
}

/// A line in three dimensions.
fn line_with_heights(corners: &[(f64, f64, f64)]) -> String {
    let corners: Vec<String> = (corners.iter())
        .map(|(x, y, z)| format!("[{x}, {y}, {z}]"))
        .collect();
    format!(
        r#"{{"type": "LineString", "coordinates": [{}]}}"#,
        corners.join(", ")
    )
}

/// A layer in UTM 32N of these shapes, each with its values as JSON.
fn with_values(folder: &tempfile::TempDir, name: &str, shapes: &[(String, &str)]) -> Features {
    let features: Vec<(&str, &str)> = shapes
        .iter()
        .map(|(it, values)| (it.as_str(), *values))
        .collect();
    read(&layer(folder.path(), name, Some(32632), &features))
}

/// The lines of a feature, each from west to east, as places and heights.
fn lines(features: &Features, row: usize) -> Vec<Vec<(f64, f64, f64)>> {
    let mut lines: Vec<Vec<(f64, f64, f64)>> = (features.shape_corners(row).iter())
        .filter(|shape| shape.kind == ShapeKind::Line)
        .flat_map(|shape| shape.rings.iter())
        .map(|ring| {
            let mut line: Vec<(f64, f64, f64)> =
                ring.iter().map(|it| (it.x, it.y, it.height)).collect();
            if line[0].0 > line[line.len() - 1].0 {
                line.reverse();
            }
            line
        })
        .collect();
    lines.sort_by(|a, b| a[0].0.total_cmp(&b[0].0));
    lines
}

/// The ends of each line of a feature, as places and heights.
fn ends(features: &Features, row: usize) -> Vec<[(f64, f64, f64); 2]> {
    (lines(features, row).into_iter())
        .map(|line| [line[0], line[line.len() - 1]])
        .collect()
}

fn points(features: &Features, row: usize) -> Vec<(f64, f64)> {
    (features.shape_corners(row).iter())
        .filter(|shape| shape.kind == ShapeKind::Points)
        .flat_map(|shape| shape.rings.iter().flatten())
        .map(|it| (it.x, it.y))
        .collect()
}

fn text(features: &Features, row: usize, column: &str) -> Option<String> {
    let column = (features.info().columns.iter()).position(|it| it.name == column)?;
    match features.entry(row, column) {
        Some(Entry::Text(text)) => Some(text.to_owned()),
        Some(Entry::Whole(whole)) => Some(whole.to_string()),
        Some(Entry::Number(number)) => Some(number.to_string()),
        None => None,
    }
}

fn is_near(found: f64, expected: f64) -> bool {
    (found - expected).abs() < 1e-6
}

/// Two squares side by side, from 0 to 20 and 0 to 10.
fn two_squares(folder: &tempfile::TempDir) -> Features {
    with_values(
        folder,
        "cutter.geojson",
        &[
            (square(0.0, 0.0, 10.0, 10.0), r#"{"name": "west", "n": 1}"#),
            (square(10.0, 0.0, 20.0, 10.0), r#"{"name": "east", "n": 2}"#),
        ],
    )
}

#[test]
fn clip_and_difference_cut_each_kind_of_shape_and_keep_its_own_values_and_heights() {
    let folder = tempfile::tempdir().unwrap();
    let other = two_squares(&folder);
    let features = with_values(
        &folder,
        "features.geojson",
        &[
            (square(5.0, 5.0, 25.0, 15.0), r#"{"name": "field"}"#),
            (
                line_with_heights(&[(-5.0, 5.0, 0.0), (25.0, 5.0, 30.0)]),
                r#"{"name": "road"}"#,
            ),
            (point((5.0, 5.0)), r#"{"name": "inside"}"#),
            (point((30.0, 30.0)), r#"{"name": "outside"}"#),
            (point((10.0, 10.0)), r#"{"name": "on the outline"}"#),
        ],
    );
    let clipped = (features.overlay(Overlay::Clip, &other, None, None, &mut go_on())).unwrap();
    assert_eq!(clipped.features.len(), 4);
    assert_eq!(clipped.left_out, 1);
    let names: Vec<Option<String>> = (0..4)
        .map(|row| text(&clipped.features, row, "name"))
        .collect();
    assert_eq!(
        names,
        [
            Some("field".into()),
            Some("road".into()),
            Some("inside".into()),
            Some("on the outline".into())
        ]
    );
    assert!(
        is_near(area(&clipped.features, 0), 15.0 * 5.0),
        "{}",
        area(&clipped.features, 0)
    );
    // Cut at 0 and 20 of a line that rises by 1 m a metre from -5.
    assert_eq!(
        ends(&clipped.features, 1),
        [[(0.0, 5.0, 5.0), (20.0, 5.0, 25.0)]]
    );
    assert_eq!(points(&clipped.features, 3), [(10.0, 10.0)]);
    assert_eq!(
        clipped.features.info().columns.len(),
        1,
        "its own columns only"
    );

    let outside =
        (features.overlay(Overlay::Difference, &other, None, None, &mut go_on())).unwrap();
    assert_eq!(outside.features.len(), 3);
    assert_eq!(outside.left_out, 2);
    assert!(
        is_near(area(&outside.features, 0), 20.0 * 10.0 - 15.0 * 5.0),
        "{}",
        area(&outside.features, 0)
    );
    assert_eq!(
        ends(&outside.features, 1),
        [
            [(-5.0, 5.0, 0.0), (0.0, 5.0, 5.0)],
            [(20.0, 5.0, 25.0), (25.0, 5.0, 30.0)]
        ]
    );
    assert_eq!(
        text(&outside.features, 2, "name").as_deref(),
        Some("outside")
    );

    // Polygons of the other that overlap each other cut as the place they cover together.
    let overlapping = shapes(
        &folder,
        "overlapping.geojson",
        &[square(0.0, 0.0, 10.0, 10.0), square(5.0, 0.0, 15.0, 10.0)],
    );
    let wide = shapes(&folder, "wide.geojson", &[square(0.0, 0.0, 15.0, 10.0)]);
    let covered = (wide.overlay(Overlay::Clip, &overlapping, None, None, &mut go_on())).unwrap();
    assert!(
        is_near(area(&covered.features, 0), 150.0),
        "{}",
        area(&covered.features, 0)
    );

    // Only the western square, and only some features.
    let west = features.overlay(
        Overlay::Clip,
        &other,
        Some(&[1, 0]),
        Some(&[0]),
        &mut go_on(),
    );
    let west = west.unwrap();
    assert_eq!(text(&west.features, 0, "name").as_deref(), Some("road"));
    assert_eq!(
        ends(&west.features, 0),
        [[(0.0, 5.0, 5.0), (10.0, 5.0, 15.0)]]
    );
    assert!(
        is_near(area(&west.features, 1), 5.0 * 5.0),
        "{}",
        area(&west.features, 1)
    );
}

#[test]
fn an_intersection_is_a_feature_for_each_pair_that_overlaps_with_the_values_of_both() {
    let folder = tempfile::tempdir().unwrap();
    let other = two_squares(&folder);
    let features = with_values(
        &folder,
        "features.geojson",
        &[
            (
                square(5.0, 5.0, 25.0, 15.0),
                r#"{"name": "field", "crop": "wheat"}"#,
            ),
            (
                line_with_heights(&[(-5.0, 5.0, 0.0), (25.0, 5.0, 30.0)]),
                r#"{"name": "road"}"#,
            ),
            // Only touches the eastern square.
            (square(20.0, 0.0, 30.0, 10.0), r#"{"name": "beside"}"#),
        ],
    );
    let made = (features.overlay(Overlay::Intersection, &other, None, None, &mut go_on())).unwrap();
    let columns: Vec<&str> = made
        .features
        .info()
        .columns
        .iter()
        .map(|it| it.name.as_str())
        .collect();
    assert_eq!(columns, ["name", "crop", "name_2", "n"]);
    assert_eq!(made.features.len(), 4);
    assert_eq!(made.left_out, 1);
    let pairs: Vec<(Option<String>, Option<String>)> = (0..4)
        .map(|row| {
            (
                text(&made.features, row, "name"),
                text(&made.features, row, "name_2"),
            )
        })
        .collect();
    let pair = |first: &str, other: &str| (Some(first.to_owned()), Some(other.to_owned()));
    assert_eq!(
        pairs,
        [
            pair("field", "west"),
            pair("field", "east"),
            pair("road", "west"),
            pair("road", "east")
        ]
    );
    assert_eq!(text(&made.features, 0, "crop").as_deref(), Some("wheat"));
    assert_eq!(text(&made.features, 1, "n").as_deref(), Some("2"));
    assert!(
        is_near(area(&made.features, 0), 25.0),
        "{}",
        area(&made.features, 0)
    );
    assert!(
        is_near(area(&made.features, 1), 50.0),
        "{}",
        area(&made.features, 1)
    );
    assert_eq!(
        ends(&made.features, 2),
        [[(0.0, 5.0, 5.0), (10.0, 5.0, 15.0)]]
    );
    assert_eq!(
        ends(&made.features, 3),
        [[(10.0, 5.0, 15.0), (20.0, 5.0, 25.0)]]
    );
}

#[test]
fn a_symmetrical_difference_and_a_union_cover_each_place_once() {
    let folder = tempfile::tempdir().unwrap();
    let first = with_values(
        &folder,
        "first.geojson",
        &[(square(0.0, 0.0, 10.0, 10.0), r#"{"a": 1}"#)],
    );
    let other = with_values(
        &folder,
        "other.geojson",
        &[(square(5.0, 0.0, 15.0, 10.0), r#"{"b": 2}"#)],
    );
    let values = |features: &Features| -> Vec<(Option<String>, Option<String>, f64)> {
        (0..features.len())
            .map(|row| {
                (
                    text(features, row, "a"),
                    text(features, row, "b"),
                    area(features, row),
                )
            })
            .collect()
    };
    let one = Some("1".to_owned());
    let two = Some("2".to_owned());
    let only = (first.overlay(
        Overlay::SymmetricalDifference,
        &other,
        None,
        None,
        &mut go_on(),
    ))
    .unwrap();
    assert_eq!(
        values(&only.features),
        [(one.clone(), None, 50.0), (None, two.clone(), 50.0)]
    );
    let all = (first.overlay(Overlay::Union, &other, None, None, &mut go_on())).unwrap();
    assert_eq!(
        values(&all.features),
        [
            (one.clone(), two.clone(), 50.0),
            (one.clone(), None, 50.0),
            (None, two.clone(), 50.0)
        ]
    );
    assert_eq!(all.left_out, 0);

    // What two equal squares cover only one of is nothing (i_overlay's issue #110).
    let same = with_values(
        &folder,
        "same.geojson",
        &[(square(0.0, 0.0, 10.0, 10.0), r#"{"b": 3}"#)],
    );
    let nothing = (first.overlay(
        Overlay::SymmetricalDifference,
        &same,
        None,
        None,
        &mut go_on(),
    ))
    .unwrap();
    assert_eq!(nothing.features.len(), 0);
    assert_eq!(nothing.left_out, 2);

    let road = shapes(&folder, "road.geojson", &[line(&[(0.0, 0.0), (5.0, 5.0)])]);
    let refused = road.overlay(Overlay::Union, &other, None, None, &mut go_on());
    assert_eq!(
        refused.unwrap_err().to_string(),
        "a union takes two layers of polygons, and the first has points or lines"
    );
    let no_polygons = other.overlay(Overlay::Clip, &road, None, None, &mut go_on());
    assert_eq!(
        no_polygons.unwrap_err().to_string(),
        "the other layer has no polygons to cut with"
    );
}

/// The points of a feature, and the names of the two lines that cross there.
type Crossing = (Vec<(f64, f64)>, Option<String>, Option<String>);

#[test]
fn lines_cross_at_points_with_the_values_of_both_and_the_height_between_the_ends_of_the_first() {
    let folder = tempfile::tempdir().unwrap();
    let rivers = with_values(
        &folder,
        "rivers.geojson",
        &[
            (line(&[(0.0, 5.0), (10.0, 5.0)]), r#"{"name": "river"}"#),
            (line(&[(20.0, 0.0), (20.0, 10.0)]), r#"{"name": "far"}"#),
        ],
    );
    let roads = with_values(
        &folder,
        "roads.geojson",
        &[
            (
                line_with_heights(&[(0.0, 0.0, 0.0), (10.0, 10.0, 10.0)]),
                r#"{"name": "rising"}"#,
            ),
            // Down to the river and back, from one corner on it: one point, not two.
            (
                line(&[(2.0, 3.0), (5.0, 5.0), (8.0, 3.0)]),
                r#"{"name": "dipping"}"#,
            ),
            (line(&[(0.0, 20.0), (10.0, 20.0)]), r#"{"name": "apart"}"#),
        ],
    );
    let made = (roads.crossings(Some(&rivers), None, None, &mut go_on())).unwrap();
    let found: Vec<Crossing> = (0..made.features.len())
        .map(|row| {
            (
                points(&made.features, row),
                text(&made.features, row, "name"),
                text(&made.features, row, "name_2"),
            )
        })
        .collect();
    let at = |x: f64, y: f64, first: &str| {
        (
            vec![(x, y)],
            Some(first.to_owned()),
            Some("river".to_owned()),
        )
    };
    assert_eq!(found, [at(5.0, 5.0, "rising"), at(5.0, 5.0, "dipping")]);
    let height = made.features.shape_corners(0)[0].rings[0][0].height;
    assert!(is_near(height, 5.0), "{height}");

    // The lines of one layer against one another: each pair once.
    let star = with_values(
        &folder,
        "star.geojson",
        &[
            (line(&[(0.0, 0.0), (10.0, 10.0)]), r#"{"name": "a"}"#),
            (line(&[(0.0, 10.0), (10.0, 0.0)]), r#"{"name": "b"}"#),
            (line(&[(0.0, 5.0), (10.0, 5.0)]), r#"{"name": "c"}"#),
        ],
    );
    let made = (star.crossings(None, None, None, &mut go_on())).unwrap();
    let pairs: Vec<(Option<String>, Option<String>)> = (0..made.features.len())
        .map(|row| {
            (
                text(&made.features, row, "name"),
                text(&made.features, row, "name_2"),
            )
        })
        .collect();
    let pair = |a: &str, b: &str| (Some(a.to_owned()), Some(b.to_owned()));
    assert_eq!(pairs, [pair("a", "b"), pair("a", "c"), pair("b", "c")]);
    let some = (star.crossings(None, Some(&[2, 0]), None, &mut go_on())).unwrap();
    assert_eq!(some.features.len(), 1, "only between the two chosen");

    let fields = shapes(&folder, "fields.geojson", &[square(0.0, 0.0, 10.0, 10.0)]);
    let refused = fields.crossings(Some(&rivers), None, None, &mut go_on());
    assert_eq!(
        refused.unwrap_err().to_string(),
        "the first layer has no lines"
    );
}

#[test]
fn split_cuts_lines_and_polygons_where_the_others_lines_cross_them_and_leaves_the_rest_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let blade = shapes(
        &folder,
        "blade.geojson",
        &[line(&[(5.0, -5.0), (5.0, 15.0)])],
    );
    let holed = r#"{"type": "Polygon", "coordinates": [[[0, 20], [10, 20], [10, 30], [0, 30], [0, 20]],
        [[4, 24], [6, 24], [6, 26], [4, 26], [4, 24]]]}"#;
    let features = with_values(
        &folder,
        "features.geojson",
        &[
            (square(0.0, 0.0, 10.0, 10.0), r#"{"name": "field"}"#),
            (
                line_with_heights(&[(0.0, 2.0, 0.0), (10.0, 2.0, 10.0)]),
                r#"{"name": "road"}"#,
            ),
            (
                line(&[(0.0, 8.0), (5.0, 9.0), (10.0, 8.0)]),
                r#"{"name": "bent"}"#,
            ),
            (line(&[(20.0, 0.0), (30.0, 0.0)]), r#"{"name": "far"}"#),
            (point((1.0, 1.0)), r#"{"name": "well"}"#),
        ],
    );
    let made = (features.split(&blade, None, None, &mut go_on())).unwrap();
    let names: Vec<Option<String>> = (0..made.features.len())
        .map(|row| text(&made.features, row, "name"))
        .collect();
    let named = |name: &str| Some(name.to_owned());
    assert_eq!(
        names,
        [
            named("field"),
            named("field"),
            named("road"),
            named("road"),
            named("bent"),
            named("bent"),
            named("far"),
            named("well")
        ]
    );
    assert!(is_near(area(&made.features, 0), 50.0) && is_near(area(&made.features, 1), 50.0));
    assert_eq!(
        ends(&made.features, 2),
        [[(0.0, 2.0, 0.0), (5.0, 2.0, 5.0)]]
    );
    assert_eq!(
        ends(&made.features, 3),
        [[(5.0, 2.0, 5.0), (10.0, 2.0, 10.0)]]
    );
    // Cut at its own corner.
    let bent: Vec<usize> = lines(&made.features, 4)
        .iter()
        .chain(&lines(&made.features, 5))
        .map(Vec::len)
        .collect();
    assert_eq!(bent, [2, 2]);
    assert_eq!(made.features.shape_corners(6), features.shape_corners(3));

    let long_blade = shapes(
        &folder,
        "long.geojson",
        &[line(&[(5.0, 15.0), (5.0, 35.0)])],
    );
    let with_hole = with_values(&folder, "holed.geojson", &[(holed.to_owned(), "{}")]);
    let halves = (with_hole.split(&long_blade, None, None, &mut go_on())).unwrap();
    assert_eq!(halves.features.len(), 2);
    for row in 0..2 {
        assert!(
            is_near(area(&halves.features, row), 50.0 - 2.0),
            "{}",
            area(&halves.features, row)
        );
    }
    let refused = features.split(&with_hole, None, None, &mut go_on());
    assert_eq!(
        refused.unwrap_err().to_string(),
        "the other layer has no lines to split with"
    );
}

#[test]
fn lines_that_enclose_areas_together_become_polygons_without_values() {
    let folder = tempfile::tempdir().unwrap();
    let network = with_values(
        &folder,
        "network.geojson",
        &[
            (line(&[(0.0, 3.0), (10.0, 3.0)]), r#"{"name": "a"}"#),
            (line(&[(0.0, 7.0), (10.0, 7.0)]), r#"{"name": "b"}"#),
            (line(&[(3.0, 0.0), (3.0, 10.0)]), r#"{"name": "c"}"#),
            (line(&[(7.0, 0.0), (7.0, 10.0)]), r#"{"name": "d"}"#),
            (
                line(&[
                    (20.0, 0.0),
                    (30.0, 0.0),
                    (30.0, 10.0),
                    (20.0, 10.0),
                    (20.0, 0.0),
                ]),
                r#"{"name": "ring"}"#,
            ),
        ],
    );
    let made = (network.enclosed(None, &mut go_on())).unwrap();
    let mut areas: Vec<f64> = (0..made.features.len())
        .map(|row| area(&made.features, row))
        .collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas, [16.0, 100.0]);
    assert!(made.features.info().columns.is_empty());
    assert_eq!(made.features.info().crs, network.info().crs);
    let only_some = (network.enclosed(Some(&[0, 1, 2]), &mut go_on())).unwrap();
    assert_eq!(only_some.features.len(), 0, "three lines enclose nothing");

    let points = shapes(&folder, "points.geojson", &[point((1.0, 1.0))]);
    let refused = points.enclosed(None, &mut go_on());
    assert_eq!(
        refused.unwrap_err().to_string(),
        "there are no lines to make polygons of"
    );
}
