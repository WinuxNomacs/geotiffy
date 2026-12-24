//! Rasters into features: the values of a raster at points, by hand from the pixels and on a plane, and the heights of a
//! raster on the corners of features, along their edges too.

use std::path::{Path, PathBuf};

use gdal::DriverManager;
use gdal::raster::GdalType;
use gdal::spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef};
use gdal::vector::{Feature, Geometry, LayerAccess, LayerOptions, OGRwkbGeometryType};
use geotiffy_core::{Draping, Entry, Features, Raster, ValuesAt};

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
