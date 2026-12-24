//! Rasters into features: the values of a raster at points, by hand from the pixels and on a plane, and the heights of a
//! raster on the corners of features, along their edges too.

use std::path::{Path, PathBuf};

use gdal::DriverManager;
use gdal::raster::GdalType;
use gdal::spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef};
use gdal::vector::{Feature, Geometry, LayerAccess, LayerOptions, OGRwkbGeometryType};
use geotiffy_core::{
    Draping, Entry, Features, Outlines, PolygonStatistic, Raster, StatisticsIn, ValuesAt, Zones,
};

use crate::shape_tools::{go_on, layer, read};

const UTM_31: u32 = 32631;
const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);
const PIXEL: f64 = 10.0;
const NODATA: f64 = -9999.0;

/// A raster in UTM zone 31N of pixels of 10 m from [`CORNER`], with a band for each of `bands`, which give the value of a
/// pixel by its column and row, or `None` for no data.
fn raster<T: GdalType + Copy>(
    path: &Path,
    (width, height): (usize, usize),
    bands: &[&dyn Fn(usize, usize) -> Option<T>],
    nodata: T,
) -> PathBuf
where
    f64: From<T>,
{
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut file =
        (driver.create_with_band_type::<T, _>(path, width, height, bands.len())).unwrap();
    file.set_spatial_ref(&SpatialRef::from_epsg(UTM_31).unwrap())
        .unwrap();
    file.set_geo_transform(&[CORNER.0, PIXEL, 0.0, CORNER.1, 0.0, -PIXEL])
        .unwrap();
    for (index, value) in bands.iter().enumerate() {
        let mut band = file.rasterband(index + 1).unwrap();
        band.set_no_data_value(Some(f64::from(nodata))).unwrap();
        let values: Vec<T> = (0..height)
            .flat_map(|row| (0..width).map(move |column| (column, row)))
            .map(|(column, row)| value(column, row).unwrap_or(nodata))
            .collect();
        let mut buffer = gdal::raster::Buffer::new((width, height), values);
        band.write((0, 0), (width, height), &mut buffer).unwrap();
    }
    path.to_owned()
}

/// The place on the map of a point in columns and rows, from the top left corner of the raster.
fn at((column, row): (f64, f64)) -> (f64, f64) {
    (CORNER.0 + column * PIXEL, CORNER.1 - row * PIXEL)
}

/// A point as GeoJSON, at a place in columns and rows.
fn point(place: (f64, f64)) -> String {
    let (x, y) = at(place);
    format!(r#"{{"type": "Point", "coordinates": [{x}, {y}]}}"#)
}

/// A plane in the middles of the pixels, 100 + 2 per column - 3 per row, with no data in the pixel at column 4, row 4.
fn plane(column: usize, row: usize) -> Option<f32> {
    ((column, row) != (4, 4)).then_some(100.0 + 2.0 * column as f32 - 3.0 * row as f32)
}

/// The plane between the middles of the pixels, at a place in columns and rows.
fn on_plane((column, row): (f64, f64)) -> f64 {
    100.0 + 2.0 * (column - 0.5) - 3.0 * (row - 0.5)
}

fn number(features: &Features, row: usize, column: usize) -> Option<f64> {
    match features.entry(row, column) {
        Some(Entry::Number(number)) => Some(number),
        None => None,
        other => panic!("{other:?} is not a number"),
    }
}

/// Whether the numbers are the same, but for what rounding leaves.
fn close(found: &[f64], expected: &[f64]) -> bool {
    found.len() == expected.len()
        && (found.iter().zip(expected)).all(|(found, expected)| (found - expected).abs() < 1e-9)
}

fn column_names(features: &Features) -> Vec<String> {
    (features.info().columns.iter())
        .map(|it| it.name.clone())
        .collect()
}

#[test]
fn values_at_points_are_those_between_the_four_nearest_pixels_or_of_the_nearest_and_classes_stay_whole()
 {
    let folder = tempfile::tempdir().unwrap();
    let ten_per_column = |column: usize, _: usize| Some(10.0 * column as f32);
    let heights = raster::<f32>(
        &folder.path().join("heights.tif"),
        (20, 20),
        &[&plane, &ten_per_column],
        NODATA as f32,
    );
    let classes = raster::<u8>(
        &folder.path().join("classes.tif"),
        (20, 20),
        &[&|column, _| Some((column % 3 + 1) as u8)],
        0,
    );
    let places = [
        (7.3, 5.6),
        (4.5, 4.5),
        (25.0, 3.0),
        (12.5, 15.5),
        (5.2, 4.5),
    ];
    let mut features: Vec<(String, &str)> = (places.iter())
        .map(|&place| (point(place), r#"{"name": "a well"}"#))
        .collect();
    let (one, other) = (at((2.5, 2.5)), at((3.5, 2.5)));
    let several = format!(
        r#"{{"type": "MultiPoint", "coordinates": [[{}, {}], [{}, {}]]}}"#,
        one.0, one.1, other.0, other.1
    );
    features.push((several, r#"{"name": "two wells"}"#));
    let features: Vec<(&str, &str)> = features.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    let wells = read(&layer(
        folder.path(),
        "wells.geojson",
        Some(UTM_31),
        &features,
    ));

    let first = ValuesAt {
        bands: vec![1],
        nearest: false,
        name: None,
    };
    let opened = Raster::open(&heights).unwrap();
    let made = wells
        .values_at(&opened, &first, None, &mut go_on())
        .unwrap();
    assert_eq!(column_names(&made.features), ["name", "heights"]);
    assert_eq!((made.without_value, made.several), (2, 1));
    let found: Vec<Option<f64>> = (0..6).map(|row| number(&made.features, row, 1)).collect();
    let expected = [
        Some(on_plane(places[0])),
        None,
        None,
        Some(on_plane(places[3])),
        // Its neighbour to the west has no data, so it takes its own pixel alone.
        Some(f64::from(plane(5, 4).unwrap())),
        None,
    ];
    for (found, expected) in found.iter().zip(expected) {
        match (found, expected) {
            (Some(found), Some(expected)) => {
                assert!((found - expected).abs() < 1e-4, "{found} {expected}")
            }
            _ => assert_eq!(*found, expected),
        }
    }

    // The nearest pixel, as gdallocationinfo finds it, in both bands, named after a name given.
    let both = ValuesAt {
        bands: vec![1, 2],
        nearest: true,
        name: Some("h".into()),
    };
    let made = wells
        .values_at(&opened, &both, Some(&[3, 0]), &mut go_on())
        .unwrap();
    assert_eq!(column_names(&made.features), ["name", "h_1", "h_2"]);
    assert_eq!(made.features.len(), 2);
    let pixel = |(column, row): (f64, f64)| (column.floor() as usize, row.floor() as usize);
    for (row, place) in [(0, places[3]), (1, places[0])] {
        let (column, line) = pixel(place);
        assert_eq!(
            number(&made.features, row, 1),
            plane(column, line).map(f64::from)
        );
        assert_eq!(number(&made.features, row, 2), Some(10.0 * column as f64));
    }

    // Classes are whole numbers from the nearest pixel, whatever is asked.
    let classes = Raster::open(&classes).unwrap();
    let made = wells
        .values_at(&classes, &first, None, &mut go_on())
        .unwrap();
    assert_eq!(made.features.entry(0, 1), Some(Entry::Whole(2)));
    assert_eq!(made.features.entry(3, 1), Some(Entry::Whole(1)));
    assert_eq!(made.features.entry(1, 1), Some(Entry::Whole(2)));
    // A column of that name is there already.
    let again = made
        .features
        .values_at(&classes, &first, None, &mut go_on())
        .unwrap();
    assert_eq!(
        column_names(&again.features),
        ["name", "classes", "classes_2"]
    );
}

#[test]
fn points_in_degrees_are_found_on_a_raster_in_metres_and_what_cannot_be_read_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let heights = raster::<f32>(
        &folder.path().join("heights.tif"),
        (20, 20),
        &[&plane],
        NODATA as f32,
    );
    let heights = Raster::open(&heights).unwrap();
    let utm = SpatialRef::from_epsg(UTM_31).unwrap();
    let mut wgs84 = SpatialRef::from_epsg(4326).unwrap();
    wgs84.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let to_degrees = CoordTransform::new(&utm, &wgs84).unwrap();
    let (mut x, mut y) = ([at((12.5, 15.5)).0], [at((12.5, 15.5)).1]);
    to_degrees
        .transform_coords(&mut x, &mut y, &mut [])
        .unwrap();
    let geometry = format!(
        r#"{{"type": "Point", "coordinates": [{}, {}]}}"#,
        x[0], y[0]
    );
    let wells = read(&layer(
        folder.path(),
        "wells.geojson",
        None,
        &[(&geometry, "{}")],
    ));
    let how = ValuesAt {
        bands: vec![1],
        nearest: false,
        name: None,
    };
    let made = wells.values_at(&heights, &how, None, &mut go_on()).unwrap();
    let found = (number(&made.features, 0, 0)).expect("the point is found on the raster");
    assert!((found - on_plane((12.5, 15.5))).abs() < 1e-3, "{found}");

    let refused = |features: &Features, how: &ValuesAt| {
        (features.values_at(&heights, how, None, &mut go_on()))
            .unwrap_err()
            .to_string()
    };
    let shapes = read(&layer(
        folder.path(),
        "shapes.geojson",
        Some(UTM_31),
        &[
            (&point((1.5, 1.5)), "{}"),
            (
                r#"{"type": "LineString", "coordinates": [[500010, 4982990], [500050, 4982950]]}"#,
                "{}",
            ),
        ],
    ));
    assert_eq!(
        refused(&shapes, &how),
        "feature 1 is a line: values are read at points, which centroids make of lines"
    );
    let no_band = ValuesAt {
        bands: vec![2],
        ..how.clone()
    };
    assert_eq!(refused(&wells, &no_band), "there is no band 2");
    let none = ValuesAt {
        bands: vec![],
        ..how.clone()
    };
    assert_eq!(refused(&wells, &none), "no band was given");

    // A Shapefile without a .prj says nothing of where it lies.
    let unplaced = folder.path().join("unplaced.shp");
    {
        let driver = DriverManager::get_driver_by_name("ESRI Shapefile").unwrap();
        let mut file = driver.create_vector_only(&unplaced).unwrap();
        let layer = file
            .create_layer(LayerOptions {
                name: "unplaced",
                ty: OGRwkbGeometryType::wkbPoint,
                ..Default::default()
            })
            .unwrap();
        let place = at((1.5, 1.5));
        let mut feature = Feature::new(layer.defn()).unwrap();
        (feature.set_geometry(
            Geometry::from_wkt(&format!("POINT ({} {})", place.0, place.1)).unwrap(),
        ))
        .unwrap();
        feature.create(&layer).unwrap();
    }
    assert_eq!(
        refused(&read(&unplaced), &how),
        "the layer does not say where it lies, so its places cannot be found on the raster"
    );

    let mut stop = |_: f64| std::ops::ControlFlow::Break(());
    let stopped = wells
        .values_at(&heights, &how, None, &mut stop)
        .unwrap_err();
    assert!(stopped.is_cancelled());
}

#[test]
fn heights_of_a_raster_go_onto_every_corner_and_along_the_edges_a_line_follows_the_ground() {
    let folder = tempfile::tempdir().unwrap();
    // A ridge along column 10.
    let ridge = |column: usize, _: usize| Some(100.0 - 5.0 * (column as f32 - 10.0).abs());
    let ridge = raster::<f32>(
        &folder.path().join("ridge.tif"),
        (20, 20),
        &[&ridge],
        NODATA as f32,
    );
    let heights = raster::<f32>(
        &folder.path().join("heights.tif"),
        (20, 20),
        &[&plane],
        NODATA as f32,
    );
    let corners = |places: &[(f64, f64)]| -> String {
        let corners: Vec<String> = (places.iter())
            .map(|&place| {
                let (x, y) = at(place);
                format!("[{x}, {y}]")
            })
            .collect();
        corners.join(", ")
    };
    let across = format!(
        r#"{{"type": "LineString", "coordinates": [{}]}}"#,
        corners(&[(2.5, 5.5), (17.5, 5.5)])
    );
    // A triangle with one corner beside the raster.
    let triangle = [(2.5, 2.5), (30.5, 2.5), (2.5, 12.5), (2.5, 2.5)];
    let triangle = format!(
        r#"{{"type": "Polygon", "coordinates": [[{}]]}}"#,
        corners(&triangle)
    );
    let (x, y) = at((40.5, 3.5));
    let beside = format!(r#"{{"type": "Point", "coordinates": [{x}, {y}, 7.0]}}"#);
    let (x, y) = at((6.5, 3.5));
    let inside = format!(r#"{{"type": "Point", "coordinates": [{x}, {y}, 7.0]}}"#);
    let path = layer(
        folder.path(),
        "shapes.geojson",
        Some(UTM_31),
        &[
            (&across, r#"{"name": "road"}"#),
            (&triangle, r#"{"name": "field"}"#),
            (&beside, r#"{"name": "far well"}"#),
            (&inside, r#"{"name": "well"}"#),
        ],
    );
    let shapes = read(&path);
    let heights_of = |features: &Features, row: usize| -> Vec<f64> {
        (features.shape_corners(row).iter())
            .flat_map(|shape| shape.rings.iter().flatten())
            .map(|corner| corner.height)
            .collect()
    };

    let flat = Draping {
        band: 1,
        nearest: false,
        above: 0.0,
        along_edges: false,
    };
    let ridge = Raster::open(&ridge).unwrap();
    let draped = shapes
        .drape(&ridge, &flat, Some(&[0]), &mut go_on())
        .unwrap();
    assert_eq!(heights_of(&draped.features, 0), [60.0, 65.0]);
    // Along the edges, a corner in the middle of each pixel crossed, so the road goes over the ridge.
    let along = Draping {
        along_edges: true,
        above: 50.0,
        ..flat.clone()
    };
    let draped = shapes
        .drape(&ridge, &along, Some(&[0]), &mut go_on())
        .unwrap();
    let expected: Vec<f64> = (2..=17)
        .map(|column| 150.0 - 5.0 * (column as f64 - 10.0).abs())
        .collect();
    let found = heights_of(&draped.features, 0);
    assert!(close(&found, &expected), "{found:?}");
    assert_eq!(found.len(), 16);
    assert_eq!(column_names(&draped.features), ["name"]);

    // The corner beside the raster takes the height between its neighbours, by the distance along the outline; the
    // point beside it keeps its own, and the one inside takes the plane's.
    let heights = Raster::open(&heights).unwrap();
    let draped = shapes.drape(&heights, &flat, None, &mut go_on()).unwrap();
    assert_eq!((draped.kept, draped.between), (1, 1));
    let (first, last) = (on_plane((2.5, 2.5)), on_plane((2.5, 12.5)));
    let (to_it, from_it) = (28.0, 28.0_f64.hypot(10.0));
    let between = first + (last - first) * to_it / (to_it + from_it);
    let found = heights_of(&draped.features, 1);
    assert!(close(&found, &[first, between, last, first]), "{found:?}");
    assert_eq!(heights_of(&draped.features, 2), [7.0]);
    assert_eq!(heights_of(&draped.features, 3), [on_plane((6.5, 3.5))]);
    assert_eq!(
        draped.features.info().heights,
        Some((7.0, on_plane((17.5, 5.5))))
    );

    let refused = (shapes.drape(
        &heights,
        &Draping {
            above: f64::NAN,
            ..flat.clone()
        },
        None,
        &mut go_on(),
    ))
    .unwrap_err()
    .to_string();
    assert_eq!(refused, "the height above the raster must be a number");
    let mut stop = |_: f64| std::ops::ControlFlow::Break(());
    assert!(
        shapes
            .drape(&heights, &flat, None, &mut stop)
            .unwrap_err()
            .is_cancelled()
    );
}

/// A polygon as GeoJSON, of rings given by their corners in columns and rows.
fn polygon(rings: &[&[(f64, f64)]]) -> String {
    format!(
        r#"{{"type": "Polygon", "coordinates": [{}]}}"#,
        rings_of(rings)
    )
}

fn rings_of(rings: &[&[(f64, f64)]]) -> String {
    let rings: Vec<String> = (rings.iter())
        .map(|ring| {
            let corners: Vec<String> = (ring.iter().chain(ring.first()))
                .map(|&place| {
                    let (x, y) = at(place);
                    format!("[{x}, {y}]")
                })
                .collect();
            format!("[{}]", corners.join(", "))
        })
        .collect();
    rings.join(", ")
}

/// The corners of a rectangle from one corner to the other, in columns and rows.
fn square((west, north): (f64, f64), (east, south): (f64, f64)) -> [(f64, f64); 4] {
    [(west, north), (east, north), (east, south), (west, south)]
}

/// The values of the plane at the middles of the pixels of these columns and rows that have data.
fn plane_values(
    columns: std::ops::Range<usize>,
    rows: std::ops::Range<usize>,
    without: &[(usize, usize)],
) -> Vec<f64> {
    (rows.flat_map(|row| columns.clone().map(move |column| (column, row))))
        .filter(|place| !without.contains(place))
        .filter_map(|(column, row)| plane(column, row).map(f64::from))
        .collect()
}

#[test]
fn statistics_in_polygons_are_of_the_pixels_whose_middle_lies_inside_as_zones_counts_them() {
    let folder = tempfile::tempdir().unwrap();
    let heights = raster::<f32>(
        &folder.path().join("heights.tif"),
        (20, 20),
        &[&plane],
        NODATA as f32,
    );
    let heights = Raster::open(&heights).unwrap();
    let a = square((2.0, 2.0), (6.0, 6.0));
    let (outer, hole) = (
        square((8.0, 2.0), (14.0, 8.0)),
        square((10.0, 4.0), (12.0, 6.0)),
    );
    let tiny = square((15.2, 15.2), (15.4, 15.4));
    let beside = square((30.0, 30.0), (32.0, 32.0));
    let overlapping = square((4.0, 2.0), (8.0, 6.0));
    let (left, right) = (
        square((0.0, 10.0), (2.0, 12.0)),
        square((16.0, 10.0), (18.0, 12.0)),
    );
    let parts = format!(
        r#"{{"type": "MultiPolygon", "coordinates": [[{}], [{}]]}}"#,
        rings_of(&[&left]),
        rings_of(&[&right])
    );
    let shapes = [
        polygon(&[&a]),
        polygon(&[&outer, &hole]),
        polygon(&[&tiny]),
        polygon(&[&beside]),
        polygon(&[&overlapping]),
        parts,
    ];
    let features: Vec<(&str, &str)> = shapes.iter().map(|it| (it.as_str(), "{}")).collect();
    let fields = read(&layer(
        folder.path(),
        "fields.geojson",
        Some(UTM_31),
        &features,
    ));
    let all = [
        PolygonStatistic::Pixels,
        PolygonStatistic::Sum,
        PolygonStatistic::Mean,
        PolygonStatistic::Median,
        PolygonStatistic::Lowest,
        PolygonStatistic::Highest,
        PolygonStatistic::Range,
        PolygonStatistic::Spread,
    ];
    let how = StatisticsIn {
        band: 1,
        statistics: all.to_vec(),
        prefix: None,
    };
    let summed = fields
        .statistics_in(&heights, &how, None, &mut go_on())
        .unwrap();
    assert_eq!(
        column_names(&summed.features),
        [
            "heights_pixels",
            "heights_sum",
            "heights_mean",
            "heights_median",
            "heights_lowest",
            "heights_highest",
            "heights_range",
            "heights_spread"
        ]
    );
    assert_eq!((summed.without_value, summed.too_small), (1, 1));

    let mut halves = plane_values(0..2, 10..12, &[]);
    halves.extend(plane_values(16..18, 10..12, &[]));
    let expected: [Vec<f64>; 6] = [
        plane_values(2..6, 2..6, &[]),
        plane_values(8..14, 2..8, &[(10, 4), (11, 4), (10, 5), (11, 5)]),
        vec![f64::from(plane(15, 15).unwrap())],
        Vec::new(),
        plane_values(4..8, 2..6, &[]),
        halves,
    ];
    let features = &summed.features;
    for (row, values) in expected.iter().enumerate() {
        assert_eq!(
            features.entry(row, 0),
            Some(Entry::Whole(values.len() as i64)),
            "pixels of {row}"
        );
        if values.is_empty() {
            assert!((1..8).all(|column| features.entry(row, column).is_none()));
            continue;
        }
        let mut sorted = values.clone();
        sorted.sort_by(f64::total_cmp);
        let count = values.len() as f64;
        let mean = values.iter().sum::<f64>() / count;
        let spread = (values.iter().map(|it| (it - mean).powi(2)).sum::<f64>() / count).sqrt();
        let middle = sorted.len() / 2;
        let median = match sorted.len() % 2 {
            1 => sorted[middle],
            _ => (sorted[middle - 1] + sorted[middle]) / 2.0,
        };
        let (lowest, highest) = (sorted[0], sorted[sorted.len() - 1]);
        let wanted = [
            values.iter().sum(),
            mean,
            median,
            lowest,
            highest,
            highest - lowest,
            spread,
        ];
        for (column, wanted) in (1..8).zip(wanted) {
            let found = number(features, row, column).unwrap();
            assert!(
                (found - wanted).abs() < 1e-9,
                "{row} {column}: {found} {wanted}"
            );
        }
    }

    // The same numbers as the zones of the raster.
    let outlines = Outlines::of_features(&fields, fields.info().crs.clone(), None).unwrap();
    let zoned = heights
        .zones(1, &Zones::Outlines(&outlines), &mut go_on())
        .unwrap();
    for row in [0, 1, 4, 5] {
        let zone = &zoned.zones[row];
        let values = zone.values.unwrap();
        assert_eq!(
            features.entry(row, 0),
            Some(Entry::Whole(zone.pixels as i64))
        );
        let found = [1, 2, 4, 5, 7].map(|column| number(features, row, column).unwrap());
        let theirs = [
            zone.sum,
            values.mean,
            values.lowest,
            values.highest,
            values.standard_deviation,
        ];
        for (found, theirs) in found.iter().zip(theirs) {
            assert!((found - theirs).abs() < 1e-9, "{row}: {found} {theirs}");
        }
    }

    let refused = |features: &Features, how: &StatisticsIn| {
        (features.statistics_in(&heights, how, None, &mut go_on()))
            .unwrap_err()
            .to_string()
    };
    let common = StatisticsIn {
        statistics: vec![PolygonStatistic::Mean, PolygonStatistic::MostCommon],
        ..how.clone()
    };
    assert_eq!(
        refused(&fields, &common),
        "band 1 holds fractions: the most common value and the share of each are for whole numbers, such as classes"
    );
    let none = StatisticsIn {
        statistics: Vec::new(),
        ..how.clone()
    };
    assert_eq!(refused(&fields, &none), "no statistic was asked for");
    let wells = read(&layer(
        folder.path(),
        "wells.geojson",
        Some(UTM_31),
        &[(&point((3.5, 3.5)), "{}")],
    ));
    assert_eq!(
        refused(&wells, &how),
        "feature 0 is a point: statistics are taken in polygons, and values read at points"
    );
    let mut stop = |_: f64| std::ops::ControlFlow::Break(());
    assert!(
        (fields.statistics_in(&heights, &how, None, &mut stop))
            .unwrap_err()
            .is_cancelled()
    );
}

#[test]
fn classes_in_polygons_give_the_most_common_and_the_share_of_each_in_a_column_of_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let classes = raster::<u8>(
        &folder.path().join("classes.tif"),
        (20, 20),
        &[&|column, _| Some((column % 3 + 1) as u8)],
        0,
    );
    let classes = Raster::open(&classes).unwrap();
    let shapes = [
        polygon(&[&square((0.0, 0.0), (6.0, 2.0))]),
        polygon(&[&square((0.0, 0.0), (4.0, 1.0))]),
        polygon(&[&square((1.0, 0.0), (3.0, 1.0))]),
    ];
    let features: Vec<(&str, &str)> = shapes.iter().map(|it| (it.as_str(), "{}")).collect();
    let fields = read(&layer(
        folder.path(),
        "fields.geojson",
        Some(UTM_31),
        &features,
    ));
    let how = StatisticsIn {
        band: 1,
        statistics: vec![
            PolygonStatistic::MostCommon,
            PolygonStatistic::Shares,
            PolygonStatistic::Lowest,
        ],
        prefix: Some("land".into()),
    };
    let summed = fields
        .statistics_in(&classes, &how, Some(&[2, 0, 1]), &mut go_on())
        .unwrap();
    let features = &summed.features;
    assert_eq!(
        column_names(features),
        [
            "land_most_common",
            "land_1",
            "land_2",
            "land_3",
            "land_lowest"
        ]
    );
    let third = 100.0 / 3.0;
    let expected = [
        (2, [0.0, 50.0, 50.0], 2),
        (1, [third, third, third], 1),
        (1, [50.0, 25.0, 25.0], 1),
    ];
    for (row, (most, shares, lowest)) in expected.into_iter().enumerate() {
        assert_eq!(
            features.entry(row, 0),
            Some(Entry::Whole(most)),
            "most common of {row}"
        );
        for (column, share) in (1..4).zip(shares) {
            let found = number(features, row, column).unwrap();
            // Of the area on the ground, which differs a little from pixel to pixel.
            assert!((found - share).abs() < 1e-5, "{row} {column}: {found}");
        }
        assert_eq!(features.entry(row, 4), Some(Entry::Whole(lowest)));
    }
}
