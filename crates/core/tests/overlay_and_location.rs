//! Tools that take two layers: how the features of one lie against those of the other. Each case is worked out by hand on
//! squares and lines whose answer can be seen.

use std::ops::ControlFlow;

use geotiffy_core::{Features, PointTable, Relation, transform_point};

use crate::shape_tools::{go_on, layer, read};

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
