//! Triangles and Voronoi polygons over the corners of features, worked out by hand on squares, or checked by what holds for
//! any points: the triangles cover the area within the points, each polygon holds its point and only it. Rasters of the values
//! between points, compared with GDAL's `gdal_grid` and with planes and contours worked out by hand.

use std::ffi::{CString, c_char};
use std::ops::ControlFlow;
use std::path::Path;
use std::ptr::null_mut;

use gdal::Dataset;
use geotiffy_core::{
    Area, ConvertOptions, Cut, Entry, Features, Holds, Interpolating, Interpolation, Like,
    PointValues, Raster, Shape,
};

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

/// The size of the pixels, where they lie, and their values from the row of the north on, NaN for none.
fn pixels_of(path: &Path) -> ((usize, usize), [f64; 6], Vec<f64>) {
    let dataset = Dataset::open(path).unwrap();
    let band = dataset.rasterband(1).unwrap();
    let size = dataset.raster_size();
    let nodata = band.no_data_value();
    let values = band.read_as::<f64>((0, 0), size, size, None).unwrap();
    let mut values: Vec<f64> = (values.data().iter())
        .map(|&value| match Some(value) == nodata {
            true => f64::NAN,
            false => value,
        })
        .collect();
    let mut transform = dataset.geo_transform().unwrap();
    // gdal_grid puts the row of the south first.
    if transform[5] > 0.0 {
        let rows: Vec<Vec<f64>> = values.chunks(size.0).rev().map(<[f64]>::to_vec).collect();
        values = rows.concat();
        transform[3] += transform[5] * size.1 as f64;
        transform[5] = -transform[5];
    }
    (size, transform, values)
}

/// GDAL's own grid of the points of a file, made by `gdal_grid` with these arguments.
fn gdal_grid(source: &Path, result: &Path, arguments: &[&str]) {
    let source = Dataset::open(source).unwrap();
    let owned: Vec<CString> = (arguments.iter())
        .map(|it| CString::new(*it).unwrap())
        .collect();
    let mut pointers: Vec<*mut c_char> = (owned.iter())
        .map(|it| it.as_ptr().cast_mut())
        .chain([null_mut()])
        .collect();
    let destination = CString::new(result.to_str().unwrap()).unwrap();
    // SAFETY: the arguments end in a null and outlive the options, which are freed once the grid is made.
    unsafe {
        let options = gdal_sys::GDALGridOptionsNew(pointers.as_mut_ptr(), null_mut());
        assert!(!options.is_null());
        let mut usage = 0;
        let made = gdal_sys::GDALGrid(
            destination.as_ptr(),
            source.c_dataset(),
            options,
            &mut usage,
        );
        gdal_sys::GDALGridOptionsFree(options);
        assert!(!made.is_null() && usage == 0);
        gdal_sys::GDALClose(made);
    }
}

/// A layer of points with heights, in UTM.
fn high_points(folder: &Path, name: &str, points: &[(f64, f64, f64)]) -> std::path::PathBuf {
    let features: Vec<String> = points.iter().copied().map(high_point).collect();
    let geometries: Vec<(&str, &str)> = features.iter().map(|it| (it.as_str(), "{}")).collect();
    layer(folder, name, Some(32633), &geometries)
}

fn on_pixels(by: Interpolation, size: f64) -> Interpolating {
    Interpolating {
        by,
        values: PointValues::Heights,
        options: ConvertOptions {
            pixel_size: Some(size),
            ..Default::default()
        },
    }
}

fn plane((x, y): (f64, f64)) -> f64 {
    3.0 + 0.5 * x - 0.25 * y
}

#[test]
fn on_triangles_pixels_have_the_values_of_the_plane_of_the_points_in_every_part_of_a_raster() {
    let folder = tempfile::tempdir().unwrap();
    let mut places = scattered(200, 1000.0);
    places.extend([(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0), (0.0, 1000.0)]);
    let points: Vec<(f64, f64, f64)> = (places.iter())
        .map(|&(x, y)| (x, y, plane((x, y))))
        .collect();
    let file = high_points(folder.path(), "plane.geojson", &points);
    let features = read(&file);
    let result = folder.path().join("plane.tif");
    let how = on_pixels(Interpolation::Triangles, 3.0);
    let made = (features)
        .interpolate(&how, None, &result, &mut go_on())
        .unwrap();
    // The bounds rounded out to whole pixels of 3: 1002 on each side, in parts of 256 pixels and 78.
    assert_eq!((made.points, made.width, made.height), (204, 334, 334));
    let (size, transform, values) = pixels_of(&result);
    assert_eq!(size, (334, 334));
    assert_eq!(transform, [0.0, 3.0, 0.0, 1002.0, 0.0, -3.0]);
    for (at, &value) in values.iter().enumerate() {
        let (column, row) = (at % 334, at / 334);
        let middle = (1.5 + 3.0 * column as f64, 1002.0 - 1.5 - 3.0 * row as f64);
        let is_within = middle.0 <= 1000.0 && middle.1 <= 1000.0;
        match is_within {
            true => assert!((value - plane(middle)).abs() < 1e-3, "{middle:?}: {value}"),
            false => assert!(value.is_nan(), "{middle:?}: {value}"),
        }
    }

    // On the same pixels, but only in the half to the west.
    let mut how = on_pixels(Interpolation::Triangles, 3.0);
    how.options.pixel_size = None;
    how.options.like = Some(Like::of(&Raster::open(&result).unwrap()).unwrap());
    how.options.cut = Some(Cut {
        shape: Shape::Area(Area {
            west: 0.0,
            south: 0.0,
            east: 501.0,
            north: 1002.0,
        }),
        crs: None,
    });
    let half = folder.path().join("half.tif");
    features
        .interpolate(&how, None, &half, &mut go_on())
        .unwrap();
    let (half_size, half_transform, halves) = pixels_of(&half);
    assert_eq!((half_size, half_transform), (size, transform));
    for (at, (&half, &whole)) in halves.iter().zip(&values).enumerate() {
        match at % 334 < 167 {
            true => assert!(half == whole || half.is_nan() && whole.is_nan()),
            false => assert!(half.is_nan(), "{at}: {half}"),
        }
    }
}

fn wavy((x, y): (f64, f64)) -> f64 {
    (x / 90.0).sin() * 20.0 + (y / 130.0).cos() * 15.0 + x * 0.01
}

#[test]
fn on_triangles_and_by_distance_pixels_have_the_values_that_gdal_grid_gives_them() {
    let folder = tempfile::tempdir().unwrap();
    let points: Vec<(f64, f64, f64)> = (scattered(300, 1000.0).into_iter())
        .map(|(x, y)| (x, y, wavy((x, y))))
        .collect();
    let file = high_points(folder.path(), "wavy.geojson", &points);
    let features = read(&file);
    let area = Cut {
        shape: Shape::Area(Area {
            west: 0.0,
            south: 0.0,
            east: 1000.0,
            north: 1000.0,
        }),
        crs: None,
    };
    let ways = [
        (Interpolation::Triangles, "linear:radius=0:nodata=-9999"),
        (
            Interpolation::Distance {
                power: 2.0,
                points: 12,
                within: Some(150.0),
            },
            "invdistnn:power=2:smoothing=0:radius=150:max_points=12:min_points=0:nodata=-9999",
        ),
    ];
    for (number, (by, algorithm)) in ways.into_iter().enumerate() {
        let ours = folder.path().join(format!("ours {number}.tif"));
        let mut how = on_pixels(by, 5.0);
        how.options.cut = Some(area.clone());
        features
            .interpolate(&how, None, &ours, &mut go_on())
            .unwrap();
        let theirs = folder.path().join(format!("theirs {number}.tif"));
        #[rustfmt::skip]
        let arguments = ["-a", algorithm, "-txe", "0", "1000", "-tye", "0", "1000", "-outsize", "200", "200", "-ot", "Float32"];
        gdal_grid(&file, &theirs, &arguments);
        let (ours, theirs) = (pixels_of(&ours), pixels_of(&theirs));
        assert_eq!((ours.0, ours.1), (theirs.0, theirs.1));
        let (mut empty, mut largest) = (0, 0.0_f64);
        for (our, their) in ours.2.iter().zip(&theirs.2) {
            assert_eq!(our.is_nan(), their.is_nan(), "{by:?}");
            empty += usize::from(our.is_nan());
            if !our.is_nan() {
                largest = largest.max((our - their).abs());
            }
        }
        // Both round the same fractions to 32 bits.
        assert!(largest < 1e-4, "{by:?}: {largest}");
        // Pixels outside the triangles have none. Every pixel has a point within 150.
        match by {
            Interpolation::Triangles => assert!(empty > 0 && empty < 40_000 / 10, "{empty}"),
            _ => assert_eq!(empty, 0),
        }
    }
}

#[test]
fn contours_become_a_surface_that_has_the_height_of_each_contour_along_it_and_lies_between_them() {
    let folder = tempfile::tempdir().unwrap();
    let square = |half: f64, height: f64| {
        let corners: Vec<String> = [
            (-1.0, -1.0),
            (1.0, -1.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (-1.0, -1.0),
        ]
        .iter()
        .map(|(x, y)| format!("[{}, {}, {height}]", 50.0 + x * half, 50.0 + y * half))
        .collect();
        format!(
            r#"{{"type": "LineString", "coordinates": [{}]}}"#,
            corners.join(", ")
        )
    };
    // Each on the middles of a column and a row of pixels of 1.
    let contours = [(40.5, 10.0), (30.5, 20.0), (20.5, 30.0)];
    let mut features: Vec<String> = (contours.iter())
        .map(|&(half, height)| square(half, height))
        .collect();
    features.push(high_point((50.0, 50.0, 40.0)));
    let geometries: Vec<(&str, &str)> = features.iter().map(|it| (it.as_str(), "{}")).collect();
    let file = layer(folder.path(), "contours.geojson", Some(32633), &geometries);
    let result = folder.path().join("surface.tif");
    let how = on_pixels(Interpolation::Triangles, 1.0);
    let made = (read(&file))
        .interpolate(&how, None, &result, &mut go_on())
        .unwrap();
    assert_eq!((made.points, made.width, made.height), (13, 82, 82));
    let (_, transform, values) = pixels_of(&result);
    assert_eq!(transform, [9.0, 1.0, 0.0, 91.0, 0.0, -1.0]);
    let mut along = [0; 3];
    for (at, &value) in values.iter().enumerate() {
        let middle = (9.5 + (at % 82) as f64, 90.5 - (at / 82) as f64);
        // How far out from the middle, in the way the squares are.
        let out = (middle.0 - 50.0).abs().max((middle.1 - 50.0).abs());
        if let Some(on) = contours.iter().position(|&(half, _)| half == out) {
            assert!((value - contours[on].1).abs() < 1e-4, "{middle:?}: {value}");
            along[on] += 1;
            continue;
        }
        let (low, high) = match contours.iter().position(|&(half, _)| half < out) {
            Some(0) => panic!("{middle:?} is outside"),
            Some(inner) => (contours[inner - 1].1, contours[inner].1),
            None => (30.0, 40.0),
        };
        assert!(low <= value && value <= high, "{middle:?}: {value}");
    }
    // Every pixel around each square.
    assert_eq!(along, [4 * 81, 4 * 61, 4 * 41]);

    // Two points on either side of a contour, which as points alone would be joined across it, at a quarter of the way.
    let geometries = [
        (
            r#"{"type": "LineString", "coordinates": [[0, 0.5, 20], [100, 0.5, 20]]}"#,
            "{}",
        ),
        (&high_point((50.0, 3.5, 30.0)), "{}"),
        (&high_point((50.0, -0.5, 10.0)), "{}"),
    ];
    let file = layer(folder.path(), "between.geojson", Some(32633), &geometries);
    let result = folder.path().join("between.tif");
    (read(&file))
        .interpolate(&how, None, &result, &mut go_on())
        .unwrap();
    let ((width, _), transform, values) = pixels_of(&result);
    assert_eq!(transform, [0.0, 1.0, 0.0, 4.0, 0.0, -1.0]);
    // The row of the middles at 0.5, on the contour.
    for (column, &value) in values[3 * width..4 * width].iter().enumerate() {
        assert!((value - 20.0).abs() < 1e-4, "{column}: {value}");
    }
}

#[test]
fn values_come_from_a_column_with_those_at_one_place_made_one_and_those_without_left_out() {
    let folder = tempfile::tempdir().unwrap();
    let file = layer(
        folder.path(),
        "levels.geojson",
        Some(32633),
        &[
            (&point((0.0, 0.0)), r#"{"level": 1, "depth": 1.5}"#),
            (&point((10.0, 0.0)), r#"{"level": 2, "depth": 2.5}"#),
            (&point((10.0, 10.0)), r#"{"level": null, "depth": null}"#),
            (&point((0.0, 10.0)), r#"{"level": 4, "depth": 4.5}"#),
            (&point((5.0, 5.0)), r#"{"level": 7, "depth": 7.5}"#),
            (&point((5.0, 5.0)), r#"{"level": 9, "depth": 9.5}"#),
        ],
    );
    let features = read(&file);
    let level = features.column_named("level").unwrap();
    let triangle = vec![vec![vec![(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)]]];
    let how = Interpolating {
        by: Interpolation::Distance {
            power: 2.0,
            points: 1,
            within: None,
        },
        values: PointValues::Column(level),
        options: ConvertOptions {
            pixel_size: Some(1.0),
            cut: Some(Cut {
                shape: Shape::Polygons(triangle),
                crs: None,
            }),
            record: true,
            ..Default::default()
        },
    };
    let result = folder.path().join("levels.tif");
    let made = features
        .interpolate(&how, None, &result, &mut go_on())
        .unwrap();
    assert_eq!(
        (made.points, made.merged, made.without_value, made.outside),
        (4, 1, 1, 0)
    );
    let (size, transform, values) = pixels_of(&result);
    assert_eq!(
        (size, transform),
        ((10, 10), [0.0, 1.0, 0.0, 10.0, 0.0, -1.0])
    );
    let at = |x: f64, y: f64| values[(9.5 - y) as usize * 10 + (x - 0.5) as usize];
    // The nearest of each, (5, 5) with the mean of its two.
    assert_eq!((at(0.5, 0.5), at(8.5, 0.5), at(4.5, 4.5)), (1.0, 2.0, 8.0));
    // Outside the triangle of the cut, though inside its bounds.
    assert!(at(8.5, 8.5).is_nan());
    // A column of whole numbers, and one of fractions.
    let kinds = (features.info().columns.iter()).map(|it| it.holds);
    assert_eq!(kinds.collect::<Vec<_>>(), [Holds::Whole, Holds::Number]);
    let mut fractions = how.clone();
    fractions.values = PointValues::Column(features.column_named("depth").unwrap());
    let depths = folder.path().join("depths.tif");
    features
        .interpolate(&fractions, None, &depths, &mut go_on())
        .unwrap();
    // At (0.5, 0.5).
    assert_eq!(pixels_of(&depths).2[90], 1.5);

    let made_by = Raster::open(&result).unwrap().made_by().unwrap();
    let setting = |name: &str| {
        let found = made_by.settings.iter().find(|it| it.name == name);
        found.map(|it| it.value.as_str())
    };
    assert_eq!(made_by.tool, "interpolate");
    assert_eq!(
        setting("Interpolation"),
        Some("by distance, to the power 2, from the nearest point")
    );
    assert_eq!(setting("Values"), Some("the column level"));
    assert_eq!(made_by.read[0].name, "levels.geojson");
}

#[test]
fn distances_on_pixels_in_degrees_are_in_metres_shorter_across_than_up_away_from_the_equator() {
    let folder = tempfile::tempdir().unwrap();
    let file = layer(
        folder.path(),
        "one.geojson",
        None,
        &[(&high_point((10.005, 60.005, 5.0)), "{}")],
    );
    let mut how = on_pixels(
        Interpolation::Distance {
            power: 2.0,
            points: 12,
            within: Some(800.0),
        },
        0.01,
    );
    how.options.cut = Some(Cut {
        shape: Shape::Area(Area {
            west: 9.97,
            south: 59.98,
            east: 10.04,
            north: 60.03,
        }),
        crs: None,
    });
    let result = folder.path().join("degrees.tif");
    (read(&file))
        .interpolate(&how, None, &result, &mut go_on())
        .unwrap();
    let ((width, _), transform, values) = pixels_of(&result);
    let column = ((10.005 - transform[0]) / transform[1]).floor() as usize;
    let row = ((60.005 - transform[3]) / transform[5]).floor() as usize;
    let at = |column: usize, row: usize| values[row * width + column];
    assert_eq!(at(column, row), 5.0);
    // 0.01 degrees is 556 m across at 60 degrees north, and 1112 m up.
    assert_eq!(at(column + 1, row), 5.0);
    assert!(at(column, row - 1).is_nan());
}

#[test]
fn the_outlook_of_an_interpolation_has_the_pixels_of_the_raster_it_makes_and_writes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let places = [(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0), (10.0, 990.0)];
    let points: Vec<(f64, f64, f64)> = (places.iter())
        .map(|&(x, y)| (x, y, plane((x, y))))
        .collect();
    let features = read(&high_points(folder.path(), "plane.geojson", &points));
    let how = on_pixels(Interpolation::Triangles, 3.0);
    let outlook = features.interpolation_outlook(&how, None).unwrap();
    let result = folder.path().join("plane.tif");
    let made = (features.interpolate(&how, None, &result, &mut go_on())).unwrap();
    assert_eq!((outlook.width, outlook.height), (made.width, made.height));
    assert_eq!(
        (
            outlook.bands,
            outlook.pixel_width,
            outlook.pixel_height,
            outlook.bytes
        ),
        (1, 3.0, 3.0, 334 * 334 * 4)
    );
    // Only the first two points, on one row.
    let outlook = features.interpolation_outlook(&how, Some(&[0, 1])).unwrap();
    assert_eq!((outlook.width, outlook.height), (334, 1));
    // By distance, over an area of 5000 x 5000 pixels.
    let mut many = on_pixels(Interpolation::distance(), 0.002);
    many.options.cut = Some(Cut {
        shape: Shape::Area(Area {
            west: 0.0,
            south: 0.0,
            east: 10.0,
            north: 10.0,
        }),
        crs: None,
    });
    let outlook = features.interpolation_outlook(&many, None).unwrap();
    assert_eq!((outlook.width, outlook.height), (5000, 5000));
    assert_eq!(outlook.bytes, 100_000_000);
    // On the pixels of another file.
    let mut like = on_pixels(Interpolation::Triangles, 3.0);
    like.options.pixel_size = None;
    like.options.like = Some(Like::of(&Raster::open(&result).unwrap()).unwrap());
    let outlook = features.interpolation_outlook(&like, None).unwrap();
    assert_eq!((outlook.width, outlook.height), (334, 334));
    let mut no_size = on_pixels(Interpolation::Triangles, 3.0);
    no_size.options.pixel_size = None;
    let error = features.interpolation_outlook(&no_size, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the pixels need a size, or to be those of another file"
    );
    let mut left: Vec<String> = (std::fs::read_dir(folder.path()).unwrap())
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["plane.geojson", "plane.tif"]);
}

#[test]
fn interpolating_is_refused_without_what_it_needs_and_a_stop_leaves_no_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = layer(
        folder.path(),
        "few.geojson",
        Some(32633),
        &[
            (&high_point((0.0, 0.0, 1.0)), r#"{"name": "a"}"#),
            (&high_point((10.0, 0.0, 2.0)), r#"{"name": "b"}"#),
        ],
    );
    let features = read(&file);
    let result = folder.path().join("few.tif");
    let refused = |how: &Interpolating| {
        let error = features.interpolate(how, None, &result, &mut go_on());
        error.unwrap_err().to_string()
    };
    let distance = |power: f64, points: usize, within: Option<f64>| {
        on_pixels(
            Interpolation::Distance {
                power,
                points,
                within,
            },
            1.0,
        )
    };
    assert_eq!(
        refused(&on_pixels(Interpolation::Triangles, 1.0)),
        "it takes at least 3 points in different places to make triangles, and there are 2"
    );
    let mut no_size = on_pixels(Interpolation::Triangles, 1.0);
    no_size.options.pixel_size = None;
    assert_eq!(
        refused(&no_size),
        "the pixels need a size, or to be those of another file"
    );
    assert_eq!(
        refused(&distance(-1.0, 12, None)),
        "the power must be a number of 0 or more"
    );
    assert_eq!(
        refused(&distance(2.0, 0, None)),
        "a pixel can take its value from 1 to 1000 points"
    );
    assert_eq!(
        refused(&distance(2.0, 12, Some(0.0))),
        "the distance to points must be more than 0"
    );
    let mut text = distance(2.0, 12, None);
    text.values = PointValues::Column(features.column_named("name").unwrap());
    assert_eq!(refused(&text), "the column name does not hold numbers");
    let flat = read(&layer(
        folder.path(),
        "flat.geojson",
        Some(32633),
        &[(&point((0.0, 0.0)), "{}")],
    ));
    let error = flat.interpolate(&distance(2.0, 12, None), None, &result, &mut go_on());
    assert_eq!(
        error.unwrap_err().to_string(),
        "no corner of the features has a value"
    );

    // 5000 x 5000 pixels, in 400 parts, of which a round takes one for each thread.
    let mut many = distance(2.0, 12, None);
    many.options.pixel_size = Some(0.002);
    many.options.cut = Some(Cut {
        shape: Shape::Area(Area {
            west: 0.0,
            south: 0.0,
            east: 10.0,
            north: 10.0,
        }),
        crs: None,
    });
    let mut stopped_at = None;
    let mut stop = |done: f64| match done > 0.3 {
        true => {
            stopped_at.get_or_insert(done);
            ControlFlow::Break(())
        }
        false => ControlFlow::Continue(()),
    };
    let error = (features.interpolate(&many, None, &result, &mut stop)).unwrap_err();
    assert!(error.is_cancelled());
    // While the pixels were being worked out, before they were stored.
    assert!(stopped_at.unwrap() < 0.7);
    let mut left: Vec<String> = (std::fs::read_dir(folder.path()).unwrap())
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["few.geojson", "flat.geojson"]);
}
