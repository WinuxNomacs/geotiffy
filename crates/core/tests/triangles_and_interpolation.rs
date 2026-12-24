//! Triangles and Voronoi polygons over the corners of features, worked out by hand on squares, or checked by what holds for
//! any points: the triangles cover the area within the points, each polygon holds its point and only it.

use geotiffy_core::{Entry, Features};

use crate::shape_tools::{area, go_on, layer, read};

fn point((x, y): (f64, f64)) -> String {
    format!(r#"{{"type": "Point", "coordinates": [{x}, {y}]}}"#)
}

fn high_point((x, y, z): (f64, f64, f64)) -> String {
    format!(r#"{{"type": "Point", "coordinates": [{x}, {y}, {z}]}}"#)
}

/// Points that are random, but the same each time, in a square of this side.
fn scattered(count: usize, side: f64) -> Vec<(f64, f64)> {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..count).map(|_| (side * next(), side * next())).collect()
}

/// The places of the corners of the first ring of the feature.
fn ring(features: &Features, row: usize) -> Vec<(f64, f64)> {
    let shapes = features.shape_corners(row);
    shapes[0].rings[0].iter().map(|it| (it.x, it.y)).collect()
}

/// Whether the place lies inside the ring, by counting the edges a line to the east crosses.
fn is_inside(ring: &[(f64, f64)], (x, y): (f64, f64)) -> bool {
    let mut inside = false;
    for pair in ring.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if (y0 > y) != (y1 > y) && x < x0 + (y - y0) / (y1 - y0) * (x1 - x0) {
            inside = !inside;
        }
    }
    inside
}

fn name(features: &Features, row: usize) -> String {
    match features.entry(row, 0) {
        Some(Entry::Text(text)) => text.to_owned(),
        other => panic!("no name but {other:?}"),
    }
}

#[test]
fn the_delaunay_triangles_join_every_corner_and_keep_the_heights_of_the_points() {
    let folder = tempfile::tempdir().unwrap();
    let mut features: Vec<String> = [
        (0.0, 0.0, 1.0),
        (10.0, 0.0, 2.0),
        (10.0, 10.0, 3.0),
        (0.0, 10.0, 4.0),
    ]
    .into_iter()
    .map(high_point)
    .collect();
    // Two points of two features at one place become one, with the mean of their heights.
    features.push(high_point((5.0, 5.0, 10.0)));
    features.push(high_point((5.0, 5.0, 20.0)));
    // The corners of a line are points too.
    features.push(r#"{"type": "LineString", "coordinates": [[20, 0, 7], [20, 10, 8]]}"#.to_owned());
    let geometries: Vec<(&str, &str)> = features.iter().map(|it| (it.as_str(), "{}")).collect();
    let points = read(&layer(
        folder.path(),
        "points.geojson",
        Some(32632),
        &geometries,
    ));

    let made = points.delaunay(None, &mut go_on()).unwrap();
    let triangles = made.features;
    assert_eq!(made.left_out, 1);
    // 7 places, 6 of them around the outside: 2 * 7 - 2 - 6 triangles, which cover the rectangle around them.
    assert_eq!((triangles.len(), triangles.info().polygons), (6, 6));
    assert!(triangles.info().columns.is_empty());
    let covered: f64 = (0..triangles.len()).map(|row| area(&triangles, row)).sum();
    assert_eq!(covered, 200.0);
    let mut heights = std::collections::BTreeMap::new();
    for row in 0..triangles.len() {
        let shapes = triangles.shape_corners(row);
        assert_eq!(shapes[0].rings[0].len(), 4);
        for corner in &shapes[0].rings[0] {
            heights.insert((corner.x as i64, corner.y as i64), corner.height);
        }
    }
    let expected = [
        ((0, 0), 1.0),
        ((0, 10), 4.0),
        ((5, 5), 15.0),
        ((10, 0), 2.0),
        ((10, 10), 3.0),
        ((20, 0), 7.0),
        ((20, 10), 8.0),
    ];
    assert_eq!(heights.into_iter().collect::<Vec<_>>(), expected);

    // Only some of the features. The middle lies on the edge from the first to the third, around the outside.
    let made = points.delaunay(Some(&[0, 1, 2, 4]), &mut go_on()).unwrap();
    assert_eq!((made.features.len(), made.left_out), (2, 0));

    let refused = |among: &[usize]| {
        points
            .delaunay(Some(among), &mut go_on())
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        refused(&[0, 2, 4]),
        "the points all lie on one line, which makes no triangles"
    );
    assert_eq!(
        refused(&[4, 5]),
        "it takes at least 3 points in different places to make triangles, and there is 1"
    );
}

#[test]
fn each_voronoi_polygon_holds_its_point_and_no_other_and_together_they_cover_the_bounds() {
    let folder = tempfile::tempdir().unwrap();
    // The four corners of a square lie on one circle: each polygon is a quarter of it.
    let square: Vec<(String, String)> = [(0.0, 0.0), (10.0, 0.0), (0.0, 10.0), (10.0, 10.0)]
        .iter()
        .enumerate()
        .map(|(at, &place)| (point(place), format!(r#"{{"name": "corner {at}"}}"#)))
        .collect();
    let features: Vec<(&str, &str)> = square
        .iter()
        .map(|(g, p)| (g.as_str(), p.as_str()))
        .collect();
    let corners = read(&layer(
        folder.path(),
        "corners.geojson",
        Some(32632),
        &features,
    ));
    let made = corners.voronoi(0.0, None, &mut go_on()).unwrap();
    let cells = made.features;
    assert_eq!(cells.len(), 4);
    for row in 0..4 {
        assert_eq!(area(&cells, row), 25.0);
        assert_eq!(name(&cells, row), format!("corner {row}"));
    }

    let places = scattered(60, 1000.0);
    let mut named: Vec<(String, String)> = (places.iter().enumerate())
        .map(|(at, &place)| (point(place), format!(r#"{{"name": "p{at}"}}"#)))
        .collect();
    // A point of another feature at the place of the first is one with it, and its polygon is that of the first.
    named.push((point(places[0]), r#"{"name": "twin"}"#.to_owned()));
    let features: Vec<(&str, &str)> = named
        .iter()
        .map(|(g, p)| (g.as_str(), p.as_str()))
        .collect();
    let points = read(&layer(
        folder.path(),
        "points.geojson",
        Some(32632),
        &features,
    ));
    let made = points.voronoi(10.0, None, &mut go_on()).unwrap();
    let cells = made.features;
    assert_eq!((cells.len(), made.left_out), (60, 1));
    let (mut west, mut east, mut south, mut north) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(x, y) in &places {
        (west, east, south, north) = (west.min(x), east.max(x), south.min(y), north.max(y));
    }
    let bounds = (east - west) * 1.2 * (north - south) * 1.2;
    let covered: f64 = (0..cells.len()).map(|row| area(&cells, row)).sum();
    assert!(
        (covered - bounds).abs() < bounds * 1e-12,
        "{covered} against {bounds}"
    );
    for row in 0..cells.len() {
        let ring = ring(&cells, row);
        let own: usize = name(&cells, row)[1..].parse().unwrap();
        assert!(is_inside(&ring, places[own]), "p{own}");
        let others = (places.iter().enumerate())
            .filter(|&(at, &place)| at != own && is_inside(&ring, place));
        assert_eq!(others.count(), 0, "p{own}");
    }

    assert_eq!(
        points
            .voronoi(-1.0, None, &mut go_on())
            .unwrap_err()
            .to_string(),
        "the margin must be a number of 0 or more"
    );
}

/// Whether two segments cross at a place inside both.
fn cross(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let apart = |one: f64, other: f64| one * other < 0.0;
    apart(side(a, b, c), side(a, b, d)) && apart(side(c, d, a), side(c, d, b))
}

#[test]
fn lines_are_edges_of_the_delaunay_triangles_cut_where_they_cross_with_the_height_of_the_first() {
    let folder = tempfile::tempdir().unwrap();
    let lines = [
        // Without it as an edge, the two points beside its middle would be joined across it.
        [(0.0, 0.0, 0.0), (100.0, 0.0, 0.0)],
        [(20.0, 20.0, 10.0), (40.0, 40.0, 30.0)],
        [(20.0, 40.0, 100.0), (40.0, 20.0, 100.0)],
    ];
    let mut features: Vec<String> = (lines.iter())
        .map(|[(x0, y0, z0), (x1, y1, z1)]| {
            format!(r#"{{"type": "LineString", "coordinates": [[{x0}, {y0}, {z0}], [{x1}, {y1}, {z1}]]}}"#)
        })
        .collect();
    features.push(high_point((50.0, 3.0, 5.0)));
    features.push(high_point((50.0, -3.0, -5.0)));
    let geometries: Vec<(&str, &str)> = features.iter().map(|it| (it.as_str(), "{}")).collect();
    let drawn = read(&layer(
        folder.path(),
        "lines.geojson",
        Some(32632),
        &geometries,
    ));

    // As points, without the line, the two beside its middle are joined across it.
    let corners: Vec<String> = [(0.0, 0.0), (100.0, 0.0), (50.0, 3.0), (50.0, -3.0)]
        .into_iter()
        .map(point)
        .collect();
    let corners: Vec<(&str, &str)> = corners.iter().map(|it| (it.as_str(), "{}")).collect();
    let corners = read(&layer(
        folder.path(),
        "corners.geojson",
        Some(32632),
        &corners,
    ));
    let points = corners.delaunay(None, &mut go_on()).unwrap().features;
    let joined = |triangles: &Features, a: (f64, f64), b: (f64, f64)| {
        (0..triangles.len()).any(|row| {
            let ring = ring(triangles, row);
            ring.windows(2)
                .any(|pair| (pair[0] == a && pair[1] == b) || (pair[0] == b && pair[1] == a))
        })
    };
    let ends = ((0.0, 0.0), (100.0, 0.0));
    let across = ((50.0, 3.0), (50.0, -3.0));
    assert!(joined(&points, across.0, across.1) && !joined(&points, ends.0, ends.1));

    let triangles = drawn.delaunay(None, &mut go_on()).unwrap().features;
    assert!(joined(&triangles, ends.0, ends.1) && !joined(&triangles, across.0, across.1));
    let mut crossing = None;
    for row in 0..triangles.len() {
        let shapes = triangles.shape_corners(row);
        let ring = &shapes[0].rings[0];
        for pair in ring.windows(2) {
            let (a, b) = ((pair[0].x, pair[0].y), (pair[1].x, pair[1].y));
            for [(x0, y0, _), (x1, y1, _)] in lines {
                assert!(!cross(a, b, (x0, y0), (x1, y1)), "{a:?} to {b:?}");
            }
        }
        if let Some(corner) = ring.iter().find(|it| (it.x, it.y) == (30.0, 30.0)) {
            crossing = Some(corner.height);
        }
    }
    // Halfway along the edge of the second feature, from 10 to 30.
    assert_eq!(crossing, Some(20.0));
    // 9 places with the one where the lines cross, 5 of them around the outside: (0, 0), (50, -3), (100, 0), (40, 40) and
    // (20, 40).
    assert_eq!(triangles.len(), 2 * 9 - 2 - 5);
}
