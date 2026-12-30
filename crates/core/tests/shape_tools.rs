//! Shapes made from the shapes of features: buffers, dissolving, hulls, points in the middle, outlines, parts, more corners,
//! another coordinate system, and checking and fixing shapes. Each is checked against a formula, or against geographiclib
//! (through `geo`'s Geodesic) and PROJ, with the tolerance written beside it.

use std::f64::consts::PI;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geo::{Contains, Distance, Geodesic, LineString, Point, Polygon};
use geotiffy_core::{
    Buffering, Corners, Crs, Ends, Entry, Features, Grouping, Hull, ShapeKind, ShapesMade,
    transform_point,
};

pub(crate) fn go_on() -> impl FnMut(f64) -> ControlFlow<()> {
    |_| ControlFlow::Continue(())
}

/// A GeoJSON file of these features, each `(geometry, properties)` as JSON, in a system of the EPSG register or in degrees.
pub(crate) fn layer(
    folder: &Path,
    name: &str,
    epsg: Option<u32>,
    features: &[(&str, &str)],
) -> PathBuf {
    let features: Vec<String> = (features.iter())
        .map(|(geometry, properties)| {
            format!(r#"{{"type": "Feature", "geometry": {geometry}, "properties": {properties}}}"#)
        })
        .collect();
    let crs = match epsg {
        Some(code) => format!(
            r#""crs": {{"type": "name", "properties": {{"name": "urn:ogc:def:crs:EPSG::{code}"}}}},"#
        ),
        None => String::new(),
    };
    let path = folder.join(name);
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs} "features": [{}]}}"#,
        features.join(",")
    );
    fs::write(&path, text).unwrap();
    path
}

pub(crate) fn read(path: &Path) -> Features {
    Features::open(path, &mut go_on()).unwrap()
}

/// The area of the polygons of a feature, by the shoelace formula, less their holes.
pub(crate) fn area(features: &Features, row: usize) -> f64 {
    let ring = |corners: &[(f64, f64)]| {
        let twice: f64 = corners
            .windows(2)
            .map(|it| it[0].0 * it[1].1 - it[1].0 * it[0].1)
            .sum();
        (twice / 2.0).abs()
    };
    (features.shape_corners(row).iter())
        .filter(|shape| shape.kind == ShapeKind::Polygon)
        .map(|shape| {
            let rings: Vec<Vec<(f64, f64)>> = (shape.rings.iter())
                .map(|it| it.iter().map(|corner| (corner.x, corner.y)).collect())
                .collect();
            ring(&rings[0]) - rings[1..].iter().map(|it| ring(it)).sum::<f64>()
        })
        .sum()
}

fn corners(features: &Features, row: usize) -> Vec<(f64, f64)> {
    (features.shape_corners(row).iter())
        .flat_map(|shape| shape.rings.iter().flatten())
        .map(|corner| (corner.x, corner.y))
        .collect()
}

fn text(features: &Features, row: usize, column: usize) -> Option<String> {
    match features.entry(row, column) {
        Some(Entry::Text(text)) => Some(text.to_owned()),
        _ => None,
    }
}

fn buffering(distance: f64, ends: Ends, corners: Corners) -> Buffering {
    Buffering {
        distance,
        ends,
        corners,
        dissolve: false,
    }
}

const SQUARE: &str =
    r#"{"type": "Polygon", "coordinates": [[[0, 0], [100, 0], [100, 100], [0, 100], [0, 0]]]}"#;

#[test]
fn a_buffer_around_a_point_is_a_circle_and_around_a_line_a_band_of_its_length() {
    let folder = tempfile::tempdir().unwrap();
    let path = layer(
        folder.path(),
        "shapes.geojson",
        Some(32632),
        &[
            (
                r#"{"type": "Point", "coordinates": [500000, 5000000]}"#,
                r#"{"name": "well"}"#,
            ),
            (
                r#"{"type": "LineString", "coordinates": [[0, 0], [100, 0]]}"#,
                r#"{"name": "path"}"#,
            ),
        ],
    );
    let features = read(&path);
    let round = features
        .buffer(
            &buffering(10.0, Ends::Round, Corners::Round),
            None,
            &mut go_on(),
        )
        .unwrap();
    // 32 pieces to a circle: (32 / 2) r² sin(2π / 32) is 0.64% less than π r².
    let circle = PI * 100.0;
    assert!(
        (0.99 * circle..circle).contains(&area(&round.features, 0)),
        "{}",
        area(&round.features, 0)
    );
    let band = 100.0 * 20.0 + circle;
    assert!(
        (0.995 * band..band).contains(&area(&round.features, 1)),
        "{}",
        area(&round.features, 1)
    );
    assert_eq!(text(&round.features, 1, 0).as_deref(), Some("path"));
    assert_eq!(
        round.features.info().crs.as_ref().and_then(|it| it.epsg),
        Some(32632)
    );

    let square = features
        .buffer(
            &buffering(10.0, Ends::Square, Corners::Mitred),
            None,
            &mut go_on(),
        )
        .unwrap();
    assert!((area(&square.features, 0) - 400.0).abs() < 1e-6);
    assert!((area(&square.features, 1) - 120.0 * 20.0).abs() < 1e-6);

    let flat = features.buffer(
        &buffering(10.0, Ends::Flat, Corners::Round),
        Some(&[1]),
        &mut go_on(),
    );
    assert!((area(&flat.unwrap().features, 0) - 100.0 * 20.0).abs() < 1e-6);
    let refused = features.buffer(
        &buffering(10.0, Ends::Flat, Corners::Round),
        None,
        &mut go_on(),
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        "points have no flat ends: choose round or square ones"
    );
    let nothing = features.buffer(
        &buffering(0.0, Ends::Round, Corners::Round),
        None,
        &mut go_on(),
    );
    assert_eq!(
        nothing.unwrap_err().to_string(),
        "the distance must be a number other than 0"
    );
}

#[test]
fn a_negative_buffer_shrinks_polygons_and_leaves_out_those_it_makes_vanish_and_dissolving_joins_them()
 {
    let folder = tempfile::tempdir().unwrap();
    let small = r#"{"type": "Polygon", "coordinates": [[[500, 0], [505, 0], [505, 5], [500, 5], [500, 0]]]}"#;
    let next = r#"{"type": "Polygon", "coordinates": [[[100, 0], [200, 0], [200, 100], [100, 100], [100, 0]]]}"#;
    let path = layer(
        folder.path(),
        "fields.geojson",
        Some(32632),
        &[
            (SQUARE, r#"{"name": "big"}"#),
            (small, r#"{"name": "small"}"#),
            (next, r#"{"name": "next"}"#),
        ],
    );
    let features = read(&path);
    let shrunk = features
        .buffer(
            &buffering(-10.0, Ends::Round, Corners::Mitred),
            None,
            &mut go_on(),
        )
        .unwrap();
    assert_eq!(shrunk.features.len(), 2);
    assert_eq!(shrunk.left_out, 1);
    assert!(
        (area(&shrunk.features, 0) - 80.0 * 80.0).abs() < 1e-6,
        "{}",
        area(&shrunk.features, 0)
    );
    assert_eq!(text(&shrunk.features, 1, 0).as_deref(), Some("next"));

    let mut how = buffering(1.0, Ends::Round, Corners::Mitred);
    how.dissolve = true;
    let one = features.buffer(&how, Some(&[2, 0]), &mut go_on()).unwrap();
    assert_eq!(one.features.len(), 1);
    // Two squares that touch, grown by 1 m each way with sharp corners: 202 by 102.
    assert!(
        (area(&one.features, 0) - 202.0 * 102.0).abs() < 1e-6,
        "{}",
        area(&one.features, 0)
    );
    assert_eq!(
        text(&one.features, 0, 0).as_deref(),
        Some("next"),
        "the values of the first"
    );
}

#[test]
fn a_buffer_in_degrees_is_in_metres_on_the_ground_also_near_a_pole_and_across_the_180th_meridian() {
    let folder = tempfile::tempdir().unwrap();
    let places = [(10.3, 50.2), (-45.0, 89.7), (179.9995, -16.5)];
    let points: Vec<String> = (places.iter())
        .map(|(x, y)| format!(r#"{{"type": "Point", "coordinates": [{x}, {y}]}}"#))
        .collect();
    let features: Vec<(&str, &str)> = points.iter().map(|it| (it.as_str(), "{}")).collect();
    let path = layer(folder.path(), "wells.geojson", None, &features);
    let made = read(&path)
        .buffer(
            &buffering(1000.0, Ends::Round, Corners::Round),
            None,
            &mut go_on(),
        )
        .unwrap();
    for (row, &(x, y)) in places.iter().enumerate() {
        let corners = corners(&made.features, row);
        assert!(corners.len() > 30);
        for &(east, north) in &corners {
            // geographiclib, through `geo`. The projection is true to 1e-5 within 100 km of its middle.
            let metres = Geodesic.distance(Point::new(x, y), Point::new(east, north));
            assert!((metres - 1000.0).abs() < 0.05, "{metres} m from {x}, {y}");
        }
        let west = corners.iter().map(|it| it.0).fold(f64::MAX, f64::min);
        let east = corners.iter().map(|it| it.0).fold(f64::MIN, f64::max);
        // Near the pole, 1 km is degrees of longitude; split at the 180th meridian, it would be nearly 360.
        assert!(
            east - west < 10.0,
            "in one piece around {x}, {y}: {west} to {east}"
        );
    }
}

#[test]
fn polygons_are_worked_on_alike_whichever_way_their_outlines_turn() {
    let folder = tempfile::tempdir().unwrap();
    // Counter-clockwise, and clockwise with a hole that turns counter-clockwise: files hold both.
    let clockwise = r#"{"type": "Polygon", "coordinates": [[[200, 0], [200, 100], [300, 100], [300, 0], [200, 0]],
        [[240, 40], [260, 40], [260, 60], [240, 60], [240, 40]]]}"#;
    let path = layer(
        folder.path(),
        "turns.geojson",
        Some(32632),
        &[(SQUARE, "{}"), (clockwise, "{}")],
    );
    let features = read(&path);
    let whole = 100.0 * 100.0;
    let holed = whole - 20.0 * 20.0;
    let all = features.dissolve(&[], None, &mut go_on()).unwrap();
    assert_eq!(all.features.shape_corners(0).len(), 2, "two polygons apart");
    assert!(
        (area(&all.features, 0) - (whole + holed)).abs() < 1e-6,
        "{}",
        area(&all.features, 0)
    );
    let grown = features
        .buffer(
            &buffering(1.0, Ends::Round, Corners::Mitred),
            Some(&[1]),
            &mut go_on(),
        )
        .unwrap();
    // Grown by 1 m outside, and the hole shrunk by 1 m each way.
    let expected = 102.0 * 102.0 - 18.0 * 18.0;
    assert!(
        (area(&grown.features, 0) - expected).abs() < 1e-6,
        "{}",
        area(&grown.features, 0)
    );
}

#[test]
fn dissolving_by_a_column_makes_one_feature_of_each_value_with_the_values_of_its_first() {
    let folder = tempfile::tempdir().unwrap();
    let at = |x: f64| {
        format!(
            r#"{{"type": "Polygon", "coordinates": [[[{x}, 0], [{}, 0], [{}, 10], [{x}, 10], [{x}, 0]]]}}"#,
            x + 10.0,
            x + 10.0
        )
    };
    let squares = [at(0.0), at(10.0), at(30.0), at(50.0), at(20.0)];
    let path = layer(
        folder.path(),
        "parcels.geojson",
        Some(32632),
        &[
            (&squares[0], r#"{"crop": "wheat", "n": 1}"#),
            (&squares[1], r#"{"crop": "wheat", "n": 2}"#),
            (&squares[2], r#"{"crop": "maize", "n": 3}"#),
            (&squares[3], r#"{"n": 4}"#),
            (&squares[4], r#"{"crop": "wheat", "n": 5}"#),
        ],
    );
    let features = read(&path);
    let crop = features
        .info()
        .columns
        .iter()
        .position(|it| it.name == "crop")
        .unwrap();
    let made = features.dissolve(&[crop], None, &mut go_on()).unwrap();
    assert_eq!(made.features.len(), 3);
    let crops: Vec<Option<String>> = (0..3).map(|row| text(&made.features, row, crop)).collect();
    assert_eq!(crops, [Some("wheat".into()), Some("maize".into()), None]);
    let n = 1 - crop;
    assert_eq!(made.features.entry(0, n), Some(Entry::Whole(1)));
    // Three squares side by side, from 0 to 30, as one polygon.
    assert_eq!(made.features.shape_corners(0).len(), 1);
    assert!(
        (area(&made.features, 0) - 300.0).abs() < 1e-6,
        "{}",
        area(&made.features, 0)
    );

    let all = features.dissolve(&[], Some(&[3, 2]), &mut go_on()).unwrap();
    assert_eq!(all.features.len(), 1);
    assert_eq!(all.features.entry(0, n), Some(Entry::Whole(4)));
    assert_eq!(
        all.features.shape_corners(0).len(),
        2,
        "apart, they stay two polygons"
    );
    let wrong = features.dissolve(&[7], None, &mut go_on());
    assert_eq!(
        wrong.unwrap_err().to_string(),
        "there is no column 7: there are 2"
    );
}

#[test]
fn hulls_wrap_the_corners_of_each_group_and_a_concave_one_follows_them_closer() {
    let folder = tempfile::tempdir().unwrap();
    // An L of points: the convex hull fills in its corner, a concave one does not.
    let mut points = Vec::new();
    for step in 0..=10 {
        let s = f64::from(step) * 10.0;
        points.push(format!("[{s}, 0]"));
        points.push(format!("[0, {s}]"));
        points.push(format!("[{s}, 10]"));
        points.push(format!("[10, {s}]"));
    }
    let l = format!(
        r#"{{"type": "MultiPoint", "coordinates": [{}]}}"#,
        points.join(",")
    );
    let pair = r#"{"type": "MultiPoint", "coordinates": [[500, 500], [510, 510]]}"#;
    let path = layer(
        folder.path(),
        "trees.geojson",
        Some(32632),
        &[(&l, r#"{"name": "l"}"#), (pair, r#"{"name": "pair"}"#)],
    );
    let features = read(&path);
    let convex = features
        .hulls(Hull::Convex, &Grouping::Each, None, &mut go_on())
        .unwrap();
    assert_eq!(convex.features.len(), 1);
    assert_eq!(convex.left_out, 1, "two points have no hull");
    // The triangle (0, 0), (100, 0), (0, 100), and the strip that its long side leaves out: 5000 + 100 * 10 - 50.
    assert!(
        (area(&convex.features, 0) - 5950.0).abs() < 1e-6,
        "{}",
        area(&convex.features, 0)
    );
    let concave = features
        .hulls(
            Hull::Concave(1.0),
            &Grouping::Each,
            Some(&[0]),
            &mut go_on(),
        )
        .unwrap();
    let tight = area(&concave.features, 0);
    // The L itself is 100 * 10 + 90 * 10.
    assert!((1900.0 - 1e-6..2500.0).contains(&tight), "{tight}");
    let all = features
        .hulls(Hull::Convex, &Grouping::All, None, &mut go_on())
        .unwrap();
    assert!(area(&all.features, 0) > 5950.0);
    let wrong = features.hulls(Hull::Concave(0.0), &Grouping::Each, None, &mut go_on());
    assert_eq!(
        wrong.unwrap_err().to_string(),
        "the concavity must be a number above 0"
    );
}

#[test]
fn a_centroid_can_lie_outside_a_polygon_that_bends_and_a_point_on_its_surface_never_does() {
    let folder = tempfile::tempdir().unwrap();
    let c = r#"{"type": "Polygon", "coordinates": [[[0, 0], [30, 0], [30, 10], [10, 10], [10, 20], [30, 20], [30, 30], [0, 30], [0, 0]]]}"#;
    let path = layer(
        folder.path(),
        "c.geojson",
        Some(32632),
        &[(c, "{}"), (SQUARE, "{}")],
    );
    let features = read(&path);
    let polygon = Polygon::new(
        LineString::from(vec![
            (0.0, 0.0),
            (30.0, 0.0),
            (30.0, 10.0),
            (10.0, 10.0),
            (10.0, 20.0),
            (30.0, 20.0),
            (30.0, 30.0),
            (0.0, 30.0),
        ]),
        vec![],
    );
    let middle = features.centroids(false, None, &mut go_on()).unwrap();
    let centroid = corners(&middle.features, 0)[0];
    assert!(!polygon.contains(&Point::from(centroid)), "{centroid:?}");
    assert_eq!(corners(&middle.features, 1), [(50.0, 50.0)]);
    let inside = features.centroids(true, None, &mut go_on()).unwrap();
    let on = corners(&inside.features, 0)[0];
    assert!(polygon.contains(&Point::from(on)), "{on:?}");
    assert_eq!(inside.features.info().points, 2);
}

#[test]
fn outlines_lines_and_parts_keep_the_corners_with_their_heights_and_the_values() {
    let folder = tempfile::tempdir().unwrap();
    let holed = r#"{"type": "Polygon", "coordinates": [[[0, 0, 5], [10, 0, 6], [10, 10, 7], [0, 10, 8], [0, 0, 5]], [[2, 2, 1], [4, 2, 1], [4, 4, 1], [2, 2, 1]]]}"#;
    let open = r#"{"type": "LineString", "coordinates": [[0, 0, 1], [10, 0, 2], [10, 10, 3]]}"#;
    let short = r#"{"type": "LineString", "coordinates": [[0, 0], [10, 0]]}"#;
    let many = r#"{"type": "MultiPoint", "coordinates": [[1, 1], [2, 2], [3, 3]]}"#;
    let path = layer(
        folder.path(),
        "mixed.geojson",
        Some(32632),
        &[
            (holed, r#"{"name": "holed"}"#),
            (open, r#"{"name": "open"}"#),
            (short, r#"{"name": "short"}"#),
            (many, r#"{"name": "many"}"#),
        ],
    );
    let features = read(&path);
    let outlines = features.outlines(None, &mut go_on()).unwrap();
    assert_eq!(outlines.features.len(), 1);
    assert_eq!(outlines.left_out, 3);
    let lines = outlines.features.shape_corners(0);
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|it| it.kind == ShapeKind::Line));
    let heights: Vec<f64> = lines[0].rings[0].iter().map(|it| it.height).collect();
    assert_eq!(heights, [5.0, 6.0, 7.0, 8.0, 5.0]);

    let polygons = features.lines_to_polygons(None, &mut go_on()).unwrap();
    assert_eq!(
        polygons.features.len(),
        1,
        "a line of two corners makes no polygon"
    );
    assert_eq!(text(&polygons.features, 0, 0).as_deref(), Some("open"));
    let ring = &polygons.features.shape_corners(0)[0].rings[0];
    assert_eq!(ring.len(), 4, "closed: {ring:?}");
    assert_eq!(
        ring.iter().map(|it| it.height).collect::<Vec<_>>(),
        [1.0, 2.0, 3.0, 1.0]
    );

    let parts = features.parts(None, &mut go_on()).unwrap();
    let names: Vec<String> = (0..parts.features.len())
        .map(|row| text(&parts.features, row, 0).unwrap())
        .collect();
    assert_eq!(names, ["holed", "open", "short", "many", "many", "many"]);
    assert_eq!(
        parts.features.shape_corners(0)[0].rings.len(),
        2,
        "a polygon keeps its hole"
    );
    assert_eq!(corners(&parts.features, 5), [(3.0, 3.0)]);
}

#[test]
fn densifying_puts_corners_evenly_on_each_edge_with_the_heights_between_its_ends() {
    let folder = tempfile::tempdir().unwrap();
    let line = r#"{"type": "LineString", "coordinates": [[0, 0, 0], [10, 0, 10], [10, 1, 10]]}"#;
    let path = layer(folder.path(), "line.geojson", Some(32632), &[(line, "{}")]);
    let made = read(&path).densify(3.0, None, &mut go_on()).unwrap();
    let ring = &made.features.shape_corners(0)[0].rings[0];
    let got: Vec<(f64, f64)> = ring.iter().map(|it| (it.x, it.height)).collect();
    assert_eq!(
        got,
        [
            (0.0, 0.0),
            (2.5, 2.5),
            (5.0, 5.0),
            (7.5, 7.5),
            (10.0, 10.0),
            (10.0, 10.0)
        ]
    );

    // A degree of longitude along the equator is 111.32 km (geographiclib), which needs 3 edges of at most 50 km.
    let across = r#"{"type": "LineString", "coordinates": [[179.5, 0], [-179.5, 0]]}"#;
    let path = layer(folder.path(), "across.geojson", None, &[(across, "{}")]);
    let made = read(&path).densify(50_000.0, None, &mut go_on()).unwrap();
    let corners = corners(&made.features, 0);
    assert_eq!(corners.len(), 4, "{corners:?}");
    assert!(
        (corners[1].0 - (179.5 + 1.0 / 3.0)).abs() < 1e-9,
        "the shorter way round: {corners:?}"
    );
    let wrong = read(&path).densify(-1.0, None, &mut go_on());
    assert_eq!(
        wrong.unwrap_err().to_string(),
        "the longest edge must be longer than 0"
    );
}

#[test]
fn reprojecting_moves_the_corners_as_proj_does_and_keeps_their_heights() {
    let folder = tempfile::tempdir().unwrap();
    let point = r#"{"type": "Point", "coordinates": [10.3, 50.2, 312.5]}"#;
    let path = layer(
        folder.path(),
        "well.geojson",
        None,
        &[(point, r#"{"name": "well"}"#)],
    );
    let utm = Crs::from_epsg(32632).unwrap();
    let made = read(&path).reproject(&utm, None, &mut go_on()).unwrap();
    let expected = transform_point(4326, 32632, 10.3, 50.2).unwrap();
    let corner = made.features.shape_corners(0)[0].rings[0][0];
    assert!((corner.x - expected.0).abs() < 1e-6 && (corner.y - expected.1).abs() < 1e-6);
    assert_eq!(corner.height, 312.5);
    assert_eq!(
        made.features.info().crs.as_ref().and_then(|it| it.epsg),
        Some(32632)
    );
    let back = made
        .features
        .reproject(&Crs::from_epsg(4326).unwrap(), None, &mut go_on())
        .unwrap();
    let corner = back.features.shape_corners(0)[0].rings[0][0];
    assert!((corner.x - 10.3).abs() < 1e-9 && (corner.y - 50.2).abs() < 1e-9);
}

#[test]
fn shapes_that_break_the_rules_are_named_and_a_ring_that_crosses_itself_is_fixed_into_two() {
    let folder = tempfile::tempdir().unwrap();
    let bowtie = r#"{"type": "Polygon", "coordinates": [[[0, 0, 3], [10, 10, 3], [10, 0, 3], [0, 10, 3], [0, 0, 3]]]}"#;
    let outside = r#"{"type": "Polygon", "coordinates": [[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]], [[20, 20], [30, 20], [30, 30], [20, 20]]]}"#;
    let path = layer(
        folder.path(),
        "wrong.geojson",
        Some(32632),
        &[
            (SQUARE, r#"{"name": "right"}"#),
            (bowtie, r#"{"name": "bowtie"}"#),
            (outside, r#"{"name": "outside"}"#),
        ],
    );
    let features = read(&path);
    let problems = features.check_shapes(None, &mut go_on()).unwrap();
    let listed: Vec<(usize, &str)> = problems
        .iter()
        .map(|it| (it.feature, it.problem.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            (1, "polygon 1: the outline crosses itself"),
            (2, "polygon 1: hole 1 is not inside the outline")
        ]
    );
    let (fixed, left): (ShapesMade, _) = features.fix_shapes(None, &mut go_on()).unwrap();
    assert_eq!(fixed.features.len(), 3);
    assert_eq!(
        corners(&fixed.features, 0),
        corners(&features, 0),
        "a right one is kept as it is"
    );
    let bowtie = fixed.features.shape_corners(1);
    assert_eq!(bowtie.len(), 2, "two triangles: {bowtie:?}");
    assert!(
        (area(&fixed.features, 1) - 50.0).abs() < 1e-6,
        "{}",
        area(&fixed.features, 1)
    );
    let kept_height = bowtie
        .iter()
        .flat_map(|it| it.rings.iter().flatten())
        .filter(|it| it.height == 3.0);
    assert!(
        kept_height.count() >= 4,
        "the corners that stayed keep their heights"
    );
    assert!(
        fixed
            .features
            .check_shapes(Some(&[0, 1]), &mut go_on())
            .unwrap()
            .is_empty()
    );
    // As GEOS's MakeValid by linework does: rings are counted over, so a hole outside its outline is a polygon of its own.
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(fixed.features.shape_corners(2).len(), 2);
    assert!(
        (area(&fixed.features, 2) - 150.0).abs() < 1e-6,
        "{}",
        area(&fixed.features, 2)
    );
}

#[test]
fn layers_merge_into_the_system_of_the_first_with_their_columns_joined_by_name_and_named_by_layer()
{
    let folder = tempfile::tempdir().unwrap();
    let wells = layer(
        folder.path(),
        "wells.geojson",
        None,
        &[(
            r#"{"type": "Point", "coordinates": [10.3, 50.2, 312.5]}"#,
            r#"{"name": "old well", "depth": 12, "code": 7}"#,
        )],
    );
    let ponds = layer(
        folder.path(),
        "ponds.geojson",
        Some(32632),
        &[(
            SQUARE,
            r#"{"name": "pond", "depth": 1.5, "code": "P1", "fish": "trout"}"#,
        )],
    );
    let (wells, ponds) = (read(&wells), read(&ponds));
    let merged = Features::merge(
        &[("wells".to_owned(), &wells), ("ponds".to_owned(), &ponds)],
        &mut go_on(),
    )
    .unwrap();
    let names: Vec<(&str, geotiffy_core::Holds)> = (merged.info().columns.iter())
        .map(|it| (it.name.as_str(), it.holds))
        .collect();
    use geotiffy_core::Holds::{Number, Text};
    assert_eq!(
        names,
        [
            ("name", Text),
            ("depth", Number),
            ("code", Text),
            ("fish", Text),
            ("layer", Text)
        ]
    );
    assert_eq!(merged.len(), 2);
    assert_eq!(merged.entry(0, 1), Some(Entry::Number(12.0)));
    assert_eq!(text(&merged, 0, 2).as_deref(), Some("7"));
    assert_eq!(text(&merged, 0, 3), None);
    assert_eq!(text(&merged, 1, 3).as_deref(), Some("trout"));
    let layers: Vec<Option<String>> = (0..2).map(|row| text(&merged, row, 4)).collect();
    assert_eq!(layers, [Some("wells".into()), Some("ponds".into())]);
    assert_eq!(merged.info().crs, wells.info().crs);
    assert_eq!(merged.shape_corners(0)[0].rings[0][0].height, 312.5);
    // The pond's corner at 0, 0 of UTM zone 32, as PROJ puts it in degrees.
    let (x, y) = transform_point(32632, 4326, 0.0, 0.0).unwrap();
    let corner = merged.shape_corners(1)[0].rings[0][0];
    assert!(
        (corner.x - x).abs() < 1e-9 && (corner.y - y).abs() < 1e-9,
        "{corner:?}"
    );

    let table = folder.path().join("points.csv");
    fs::write(&table, "x,y\n1,2\n").unwrap();
    let layout = geotiffy_core::TableLayout {
        separator: geotiffy_core::Separator::Comma,
        decimal: geotiffy_core::DecimalMark::Point,
        has_header: true,
        east: 0,
        north: 1,
        height: None,
    };
    let points = geotiffy_core::PointTable::read(&table).unwrap();
    let points = points.features(&layout, &mut go_on()).unwrap();
    let refused = Features::merge(
        &[("wells".to_owned(), &wells), ("points".to_owned(), &points)],
        &mut go_on(),
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        "points has no coordinate system and wells has one: say which points is in first"
    );
}

#[test]
fn simplifying_leaves_out_the_corners_that_douglas_peucker_does_and_keeps_the_heights_of_the_others()
 {
    let folder = tempfile::tempdir().unwrap();
    let line = r#"{"type": "LineString", "coordinates": [[0, 0, 1], [10, 0.5, 2], [20, 0, 3], [30, 5, 4], [40, 0, 5]]}"#;
    let path = layer(
        folder.path(),
        "line.geojson",
        Some(32632),
        &[(line, r#"{"name": "path"}"#)],
    );
    let made = read(&path).simplify(1.0, None, &mut go_on()).unwrap();
    // By hand: (30, 5) lies 5 from the line of the ends, then (20, 0) 3.29 from that of (0, 0) and (30, 5), and (10, 0.5)
    // only 0.5 from that of (0, 0) and (20, 0).
    let ring = &made.features.shape_corners(0)[0].rings[0];
    let kept: Vec<(f64, f64, f64)> = ring.iter().map(|it| (it.x, it.y, it.height)).collect();
    assert_eq!(
        kept,
        [
            (0.0, 0.0, 1.0),
            (20.0, 0.0, 3.0),
            (30.0, 5.0, 4.0),
            (40.0, 0.0, 5.0)
        ]
    );
    assert_eq!(text(&made.features, 0, 0).as_deref(), Some("path"));
    let wrong = read(&path).simplify(0.0, None, &mut go_on());
    assert_eq!(
        wrong.unwrap_err().to_string(),
        "the tolerance must be a distance above 0"
    );
}

#[test]
fn borders_that_polygons_share_stay_shared_when_they_are_simplified() {
    let folder = tempfile::tempdir().unwrap();
    // A border from (10, 0) up to (10, 30) that wiggles a little and bends out once, far.
    let border = [
        (10.0, 0.0),
        (10.3, 4.0),
        (9.8, 8.0),
        (10.2, 12.0),
        (13.0, 15.0),
        (9.9, 20.0),
        (10.1, 25.0),
        (10.0, 30.0),
    ];
    let ring = |corners: &[(f64, f64)]| {
        let listed: Vec<String> = corners.iter().map(|(x, y)| format!("[{x}, {y}]")).collect();
        format!(
            r#"{{"type": "Polygon", "coordinates": [[{}]]}}"#,
            listed.join(",")
        )
    };
    let west: Vec<(f64, f64)> = [&[(0.0, 0.0)][..], &border, &[(0.0, 30.0), (0.0, 0.0)]].concat();
    let back: Vec<(f64, f64)> = border.iter().rev().copied().collect();
    // From (10, 0) east, round to (10, 30), and down the border.
    let east: Vec<(f64, f64)> = [&[(10.0, 0.0), (20.0, 0.0), (20.0, 30.0)][..], &back].concat();
    let (west, east) = (ring(&west), ring(&east));
    let path = layer(
        folder.path(),
        "fields.geojson",
        Some(32632),
        &[(&west, "{}"), (&east, "{}")],
    );
    let features = read(&path);
    let made = features.simplify(1.0, None, &mut go_on()).unwrap();
    let on_border = |row: usize| -> Vec<(f64, f64)> {
        let mut found: Vec<(f64, f64)> = corners(&made.features, row)
            .into_iter()
            .filter(|corner| border.contains(corner))
            .collect();
        found.sort_by(|one, other| one.1.total_cmp(&other.1));
        found.dedup();
        found
    };
    // By hand: (13, 15) lies 3 from the line of the ends; then (10.2, 12) 2.16 from that of (10, 0) and (13, 15), and
    // (9.9, 20) 2.06 from that of (13, 15) and (10, 30); the others are within 1 of the lines of their neighbours kept.
    assert_eq!(
        on_border(0),
        [
            (10.0, 0.0),
            (10.2, 12.0),
            (13.0, 15.0),
            (9.9, 20.0),
            (10.0, 30.0)
        ]
    );
    assert_eq!(
        on_border(1),
        on_border(0),
        "both sides keep the same corners"
    );
    // Nothing opens between them, and nothing overlaps: together, they still cover 20 by 30.
    let together = area(&made.features, 0) + area(&made.features, 1);
    assert!((together - 600.0).abs() < 1e-9, "{together}");
    assert!(
        made.features
            .check_shapes(None, &mut go_on())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_corner_is_kept_where_leaving_it_out_would_make_edges_cross_or_a_hole_leave_its_outline() {
    let folder = tempfile::tempdir().unwrap();
    // Left alone, the bend at (50, 10) would go, and the line would cross the post at x = 50.
    let line = r#"{"type": "LineString", "coordinates": [[0, 0], [50, 10], [100, 0]]}"#;
    let post = r#"{"type": "LineString", "coordinates": [[50, -3], [50, 6]]}"#;
    // The bump at (400, 148) is 48 from the top of the outline, and the hole lies in it. No edges would cross: without the
    // bump, the hole would lie outside.
    let bump = r#"{"type": "Polygon", "coordinates": [[[200, 0], [600, 0], [600, 100], [410, 100], [400, 148], [390, 100], [200, 100], [200, 0]], [[397, 110], [403, 110], [400, 130], [397, 110]]]}"#;
    let path = layer(
        folder.path(),
        "near.geojson",
        Some(32632),
        &[(line, "{}"), (post, "{}"), (bump, "{}")],
    );
    let made = read(&path).simplify(60.0, None, &mut go_on()).unwrap();
    assert_eq!(
        corners(&made.features, 0),
        [(0.0, 0.0), (50.0, 10.0), (100.0, 0.0)]
    );
    assert!(corners(&made.features, 2).contains(&(400.0, 148.0)));
    assert!(
        made.features
            .check_shapes(None, &mut go_on())
            .unwrap()
            .is_empty()
    );
    // Without the post, the line is straight.
    let alone = read(&path)
        .simplify(60.0, Some(&[0]), &mut go_on())
        .unwrap();
    assert_eq!(corners(&alone.features, 0), [(0.0, 0.0), (100.0, 0.0)]);
}

#[test]
fn a_small_ring_keeps_enough_corners_to_stay_a_polygon_and_a_tolerance_in_degrees_is_in_metres() {
    let folder = tempfile::tempdir().unwrap();
    let island =
        r#"{"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 1], [0, 0]]]}"#;
    let path = layer(
        folder.path(),
        "island.geojson",
        Some(32632),
        &[(island, "{}")],
    );
    let made = read(&path).simplify(10.0, None, &mut go_on()).unwrap();
    assert_eq!(made.left_out, 0);
    let ring = &made.features.shape_corners(0)[0].rings[0];
    assert_eq!(ring.len(), 4, "three corners and the first again: {ring:?}");

    // 0.0004° of latitude is 44.2 m on the ground (geographiclib).
    let bend = r#"{"type": "LineString", "coordinates": [[0, 0], [0.005, 0.0004], [0.01, 0]]}"#;
    let path = layer(folder.path(), "bend.geojson", None, &[(bend, "{}")]);
    let metres = Geodesic.distance(Point::new(0.005, 0.0), Point::new(0.005, 0.0004));
    assert!((metres - 44.2).abs() < 0.1, "{metres}");
    let wide = read(&path).simplify(100.0, None, &mut go_on()).unwrap();
    assert_eq!(corners(&wide.features, 0).len(), 2);
    let narrow = read(&path).simplify(10.0, None, &mut go_on()).unwrap();
    assert_eq!(corners(&narrow.features, 0).len(), 3);
}

/// Two triangles of 25 each that meet at (5, 5), drawn as one ring that crosses itself there.
const BOWTIE: &str =
    r#"{"type": "Polygon", "coordinates": [[[0, 0], [10, 10], [10, 0], [0, 10], [0, 0]]]}"#;

/// Two squares of 100 each as one feature, which share 25.
const OVERLAPPING: &str = r#"{"type": "MultiPolygon", "coordinates": [[[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]]],
    [[[5, 5], [15, 5], [15, 15], [5, 15], [5, 5]]]]}"#;

#[test]
fn polygons_of_a_feature_that_overlap_are_fixed_into_all_that_they_cover() {
    let folder = tempfile::tempdir().unwrap();
    let path = layer(
        folder.path(),
        "wrong.geojson",
        Some(32632),
        &[(OVERLAPPING, "{}")],
    );

    let (fixed, left) = read(&path).fix_shapes(None, &mut go_on()).unwrap();

    assert!(left.is_empty(), "{left:?}");
    assert_eq!(fixed.features.shape_corners(0).len(), 1);
    let area = area(&fixed.features, 0);
    assert!((area - 175.0).abs() < 1e-6, "{area}");
}

#[test]
fn polygons_that_cross_themselves_or_overlap_lose_nothing_in_any_tool() {
    use geotiffy_core::Overlay;
    let folder = tempfile::tempdir().unwrap();
    let around = r#"{"type": "Polygon", "coordinates": [[[-50, -50], [50, -50], [50, 50], [-50, 50], [-50, -50]]]}"#;
    let left_half = r#"{"type": "Polygon", "coordinates": [[[-50, -50], [5, -50], [5, 50], [-50, 50], [-50, -50]]]}"#;
    let one =
        |name: &str, shape: &str| read(&layer(folder.path(), name, Some(32632), &[(shape, "{}")]));
    let (around, left_half) = (
        one("around.geojson", around),
        one("half.geojson", left_half),
    );
    for (name, shape, covers, in_half) in [
        ("bowtie.geojson", BOWTIE, 50.0, 25.0),
        ("overlapping.geojson", OVERLAPPING, 175.0, 50.0),
    ] {
        let wrong = one(name, shape);
        let is = |made: &ShapesMade, expected: f64, what: &str| {
            let found: f64 = (0..made.features.len())
                .map(|row| area(&made.features, row))
                .sum();
            assert!(
                (found - expected).abs() < 1e-3,
                "{what} of {name}: {found}, not {expected}"
            );
        };
        let cut = |first: &Features, how: Overlay, other: &Features| {
            first.overlay(how, other, None, None, &mut go_on()).unwrap()
        };

        is(
            &wrong.dissolve(&[], None, &mut go_on()).unwrap(),
            covers,
            "dissolve",
        );
        is(&cut(&wrong, Overlay::Clip, &around), covers, "clip");
        is(&cut(&around, Overlay::Clip, &wrong), covers, "clip by it");
        is(
            &cut(&wrong, Overlay::Intersection, &left_half),
            in_half,
            "intersection",
        );
        is(
            &cut(&wrong, Overlay::Difference, &left_half),
            covers - in_half,
            "difference",
        );
        is(
            &cut(&around, Overlay::Difference, &wrong),
            10_000.0 - covers,
            "difference with it",
        );
        // So narrow that it adds nearly nothing.
        let narrow = buffering(1e-6, Ends::Round, Corners::Round);
        is(
            &wrong.buffer(&narrow, None, &mut go_on()).unwrap(),
            covers,
            "buffer",
        );
    }
}

#[test]
fn shapes_across_the_180th_meridian_stay_whole_and_geojson_gets_them_cut_there() {
    let folder = tempfile::tempdir().unwrap();
    let across = r#"{"type": "Polygon", "coordinates": [[[179, 0], [181, 0], [181, 1], [179, 1], [179, 0]]]}"#;
    // GeoJSON of an older kind can go on past it.
    let path = layer(
        folder.path(),
        "across.geojson",
        None,
        &[(across, r#"{"name": "a"}"#)],
    );
    let features = read(&path);
    assert_eq!(features.info().extent.unwrap().east, 181.0);

    let dense = features.densify(50_000.0, None, &mut go_on()).unwrap();
    assert!(corners(&dense.features, 0).len() > 10);
    assert!(
        (area(&dense.features, 0) - 2.0).abs() < 1e-9,
        "{:?}",
        corners(&dense.features, 0)
    );

    let around = buffering(1000.0, Ends::Round, Corners::Round);
    let wider = features.buffer(&around, None, &mut go_on()).unwrap();
    let whole = area(&wider.features, 0);
    assert!(whole > 2.0 && whole < 2.1, "{whole}");
    for (made, whole, name) in [
        (&wider.features, whole, "wider.geojson"),
        // The same, from a projection around 150 degrees east.
        (
            &(features
                .reproject(&Crs::from_epsg(3832).unwrap(), None, &mut go_on())
                .unwrap())
            .features,
            2.0,
            "projected.geojson",
        ),
    ] {
        let saved = folder.path().join(name);
        made.save(&saved, None, None, false, &mut go_on()).unwrap();
        let back = read(&saved);
        let extent = back.info().extent.unwrap();
        assert_eq!((extent.west, extent.east), (-180.0, 180.0), "{name}");
        assert_eq!(back.shape_corners(0).len(), 2, "{name}");
        assert!(
            (area(&back, 0) - whole).abs() < 1e-6,
            "{name}: {}",
            area(&back, 0)
        );
        assert_eq!(text(&back, 0, 0), Some("a".to_owned()));
    }
    // And from the projection into degrees, in one piece.
    let projected = features
        .reproject(&Crs::from_epsg(3832).unwrap(), None, &mut go_on())
        .unwrap();
    let back = (projected
        .features
        .reproject(&Crs::from_epsg(4326).unwrap(), None, &mut go_on()))
    .unwrap();
    assert!(
        (area(&back.features, 0) - 2.0).abs() < 1e-6,
        "{:?}",
        corners(&back.features, 0)
    );
}

#[test]
fn a_polygon_around_the_world_is_not_taken_for_one_across_the_180th_meridian() {
    let folder = tempfile::tempdir().unwrap();
    let world = r#"{"type": "Polygon", "coordinates": [[[-179, -60], [179, -60], [179, 60], [-179, 60], [-179, -60]]]}"#;
    let path = layer(folder.path(), "world.geojson", None, &[(world, "{}")]);
    let web = Crs::from_epsg(3857).unwrap();
    let projected = read(&path).reproject(&web, None, &mut go_on()).unwrap();

    let saved = folder.path().join("back.geojson");
    projected
        .features
        .save(&saved, None, None, false, &mut go_on())
        .unwrap();

    let area = area(&read(&saved), 0);
    assert!((area - 358.0 * 120.0).abs() < 1e-3, "{area}");
}

/// The corners of each ring of each shape of a feature, with their heights.
fn with_heights(features: &Features, row: usize) -> Vec<Vec<(f64, f64, f64)>> {
    (features.shape_corners(row).iter())
        .flat_map(|shape| &shape.rings)
        .map(|ring| ring.iter().map(|it| (it.x, it.y, it.height)).collect())
        .collect()
}

/// The features after they are saved as GeoJSON and read again.
fn through_geojson(features: &Features, folder: &Path) -> Features {
    let saved = folder.join("through.geojson");
    features
        .save(&saved, None, None, true, &mut go_on())
        .unwrap();
    read(&saved)
}

#[test]
fn shapes_beyond_the_180th_meridian_keep_their_places_and_heights_in_geojson() {
    let folder = tempfile::tempdir().unwrap();
    let path = layer(
        folder.path(),
        "beyond.geojson",
        None,
        &[
            // All of it lies beyond: it only moves around the world.
            (
                r#"{"type": "Polygon", "coordinates": [[[190.123456789, 10.123456789, 5], [191, 10, 6], [191, 11, 7], [190.123456789, 10.123456789, 5]]]}"#,
                "{}",
            ),
            // Cut in the middle of two edges, where the heights are 15 and 25.
            (
                r#"{"type": "Polygon", "coordinates": [[[179.123456789, 0, 10], [180.876543211, 0, 20], [180.876543211, 1, 30], [179.123456789, 1, 20], [179.123456789, 0, 10]]]}"#,
                "{}",
            ),
            // It runs along the meridian before it goes on.
            (
                r#"{"type": "LineString", "coordinates": [[179, 0, 1], [180, 0, 2], [180, 1, 3], [181, 1, 4]]}"#,
                "{}",
            ),
            (
                r#"{"type": "LineString", "coordinates": [[180, 0, 1], [180, 1, 2], [181, 1, 3]]}"#,
                "{}",
            ),
        ],
    );

    let back = through_geojson(&read(&path), folder.path());

    // Written with 15 digits, which is 1e-12 of a degree.
    let has = |ring: &[(f64, f64, f64)], wanted: (f64, f64, f64)| {
        ring.iter().any(|it| {
            (it.0 - wanted.0).abs() < 1e-11
                && (it.1 - wanted.1).abs() < 1e-11
                && (it.2 - wanted.2).abs() < 1e-6
        })
    };
    let moved = with_heights(&back, 0);
    assert_eq!(moved.len(), 1);
    assert!(
        has(&moved[0], (-169.876543211, 10.123456789, 5.0)),
        "{moved:?}"
    );
    let cut = with_heights(&back, 1);
    assert_eq!(cut.len(), 2, "{cut:?}");
    let (west, east) = match has(&cut[0], (180.0, 0.0, 15.0)) {
        true => (&cut[0], &cut[1]),
        false => (&cut[1], &cut[0]),
    };
    for wanted in [
        (179.123456789, 0.0, 10.0),
        (179.123456789, 1.0, 20.0),
        (180.0, 0.0, 15.0),
        (180.0, 1.0, 25.0),
    ] {
        assert!(has(west, wanted), "{wanted:?} in {west:?}");
    }
    for wanted in [
        (-179.123456789, 0.0, 20.0),
        (-179.123456789, 1.0, 30.0),
        (-180.0, 0.0, 15.0),
        (-180.0, 1.0, 25.0),
    ] {
        assert!(has(east, wanted), "{wanted:?} in {east:?}");
    }
    assert_eq!(
        with_heights(&back, 2),
        [
            vec![(179.0, 0.0, 1.0), (180.0, 0.0, 2.0), (180.0, 1.0, 3.0)],
            vec![(-180.0, 1.0, 3.0), (-179.0, 1.0, 4.0)],
        ]
    );
    assert_eq!(
        with_heights(&back, 3),
        [vec![
            (-180.0, 0.0, 1.0),
            (-180.0, 1.0, 2.0),
            (-179.0, 1.0, 3.0)
        ]]
    );
}

#[test]
fn parts_of_a_feature_that_meet_around_the_world_are_joined_in_geojson() {
    let folder = tempfile::tempdir().unwrap();
    let both = r#"{"type": "MultiPolygon", "coordinates": [[[[179, 0], [181, 0], [181, 1], [179, 1], [179, 0]]], [[[-181, 0], [-179, 0], [-179, 1], [-181, 1], [-181, 0]]]]}"#;
    let path = layer(folder.path(), "both.geojson", None, &[(both, "{}")]);

    let back = through_geojson(&read(&path), folder.path());

    assert_eq!(back.shape_corners(0).len(), 2);
    assert!((area(&back, 0) - 2.0).abs() < 1e-9, "{}", area(&back, 0));
    let wrong = back.check_shapes(None, &mut go_on()).unwrap();
    assert_eq!(wrong, []);
}

#[test]
fn a_hole_stays_in_its_outline_however_far_it_is_from_the_first_corner() {
    let folder = tempfile::tempdir().unwrap();
    // From 140 degrees east to 31 degrees west, in a projection around 150 degrees east.
    let path = layer(
        folder.path(),
        "far.geojson",
        None,
        &[(
            r#"{"type": "Polygon", "coordinates": [[[140, 0], [200, 0], [260, 0], [329, 0], [329, 60], [260, 60], [200, 60], [140, 60], [140, 0]], [[322, 10], [322, 30], [326, 30], [326, 10], [322, 10]]]}"#,
            "{}",
        )],
    );
    let wide = read(&path);
    let projected = wide
        .reproject(&Crs::from_epsg(3832).unwrap(), None, &mut go_on())
        .unwrap()
        .features;

    let back = projected
        .reproject(&Crs::from_epsg(4326).unwrap(), None, &mut go_on())
        .unwrap()
        .features;

    let rings = with_heights(&back, 0);
    let west = |ring: &[(f64, f64, f64)]| ring.iter().map(|it| it.0).fold(f64::MAX, f64::min);
    assert!((west(&rings[0]) - 140.0).abs() < 1e-6, "{rings:?}");
    assert!((west(&rings[1]) - 322.0).abs() < 1e-6, "{rings:?}");
}

#[test]
fn a_split_cuts_only_where_the_lines_are_also_across_the_180th_meridian() {
    let folder = tempfile::tempdir().unwrap();
    let path = layer(
        folder.path(),
        "across.geojson",
        None,
        &[
            (
                r#"{"type": "LineString", "coordinates": [[175, 0.5], [185, 0.5]]}"#,
                "{}",
            ),
            (
                r#"{"type": "Polygon", "coordinates": [[[175, 0], [185, 0], [185, 1], [175, 1], [175, 0]]]}"#,
                "{}",
            ),
        ],
    );
    // One on each side of the meridian.
    for (longitude, name) in [(178, "west.geojson"), (-178, "east.geojson")] {
        let line = format!(
            r#"{{"type": "LineString", "coordinates": [[{longitude}, -1], [{longitude}, 2]]}}"#
        );
        let cutting = layer(folder.path(), name, None, &[(&line, "{}")]);

        let made = read(&path)
            .split(&read(&cutting), None, None, &mut go_on())
            .unwrap()
            .features;

        assert_eq!(made.len(), 4, "{name}");
        let mut areas = [area(&made, 2), area(&made, 3)];
        areas.sort_by(f64::total_cmp);
        assert!(
            (areas[0] - 3.0).abs() < 1e-6 && (areas[1] - 7.0).abs() < 1e-6,
            "{name}: {areas:?}"
        );
    }
}

#[test]
fn a_hole_that_is_not_inside_its_outline_takes_nothing_from_what_is_joined() {
    let folder = tempfile::tempdir().unwrap();
    // A hole beside the outline is taken as a polygon, as when the shape is fixed, and one in a hole as an island.
    for (polygon, covers) in [
        (
            r#"{"type": "Polygon", "coordinates": [[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]], [[20, 0], [30, 0], [30, 10], [20, 10], [20, 0]]]}"#,
            200.0,
        ),
        (
            r#"{"type": "Polygon", "coordinates": [[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]], [[1, 1], [9, 1], [9, 9], [1, 9], [1, 1]], [[2, 2], [8, 2], [8, 8], [2, 8], [2, 2]]]}"#,
            72.0,
        ),
        // A right one, whose hole touches the outline.
        (
            r#"{"type": "Polygon", "coordinates": [[[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]], [[0, 5], [5, 1], [5, 9], [0, 5]]]}"#,
            80.0,
        ),
    ] {
        let path = layer(
            folder.path(),
            "holes.geojson",
            Some(32632),
            &[(polygon, "{}")],
        );
        let joined = read(&path).dissolve(&[], None, &mut go_on());
        let area = area(&joined.unwrap().features, 0);
        assert!((area - covers).abs() < 1e-6, "{area}, not {covers}");
    }
}
