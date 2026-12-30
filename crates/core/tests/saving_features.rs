//! Saving features to a GeoPackage, GeoJSON or Shapefile, all of them or some.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use gdal::Dataset;
use gdal::vector::{LayerAccess, OGRwkbGeometryType};
use geotiffy_core::{Entry, Features, Holds, LineFile, ShapeKind, VectorEdit, VectorEditing};

fn go_on() -> impl FnMut(f64) -> ControlFlow<()> {
    |_| ControlFlow::Continue(())
}

fn read(path: &Path) -> Features {
    Features::open(path, &mut go_on()).unwrap()
}

fn read_layer(path: &Path, layer: &str) -> Features {
    Features::open_layer(path, Some(layer), &mut go_on()).unwrap()
}

fn write(folder: &Path, name: &str, text: &str) -> Features {
    let path = folder.join(name);
    fs::write(&path, text).unwrap();
    read(&path)
}

fn collection(features: &[String]) -> String {
    let all = features.join(",\n");
    format!(r#"{{"type": "FeatureCollection", "features": [{all}]}}"#)
}

fn feature(geometry: &str, properties: &str) -> String {
    format!(r#"{{"type": "Feature", "geometry": {geometry}, "properties": {properties}}}"#)
}

/// A point with a height, a line, a polygon with a hole, points and a line together, and a feature without a place.
fn all_kinds() -> String {
    collection(&[
        feature(
            r#"{"type": "Point", "coordinates": [3, 45, 12.5]}"#,
            r#"{"name": "P1", "count": 7, "depth": 1.5}"#,
        ),
        feature(
            r#"{"type": "LineString", "coordinates": [[0, 1], [2, 3]]}"#,
            r#"{"name": null, "depth": 2.5}"#,
        ),
        feature(
            r#"{"type": "Polygon", "coordinates": [[[0, 0], [4, 0], [4, 4], [0, 0]], [[1, 1], [2, 1], [2, 2], [1, 1]]]}"#,
            r#"{"name": "field", "count": 9000000000}"#,
        ),
        feature(
            r#"{"type": "GeometryCollection", "geometries": [
                {"type": "MultiPoint", "coordinates": [[5, 5], [6, 6]]},
                {"type": "LineString", "coordinates": [[5, 5], [9, -6]]}]}"#,
            "{}",
        ),
        feature("null", r#"{"name": "nowhere"}"#),
    ])
}

/// Every shape of each feature, with its kind and the corners and heights of its rings.
type Described = Vec<Vec<(ShapeKind, Vec<(Vec<(f64, f64)>, Vec<Option<f64>>)>)>>;

fn described(features: &Features, rows: &[usize]) -> Described {
    let shapes = |feature: usize| {
        let rings = |shape: geotiffy_core::FeatureShape| {
            let none = |height: &f64| Some(*height).filter(|height| !height.is_nan());
            let rings = (shape.rings())
                .map(|(corners, heights)| (corners.to_vec(), heights.iter().map(none).collect()));
            (shape.kind, rings.collect())
        };
        features.shapes(feature).map(rings).collect()
    };
    rows.iter().map(|&feature| shapes(feature)).collect()
}

/// The same shapes, where rings may go round the other way, as GeoJSON (RFC 7946) and Shapefiles have them.
fn either_way(mut described: Described) -> Described {
    for shapes in &mut described {
        for (kind, rings) in shapes {
            if *kind == ShapeKind::Polygon {
                for (corners, heights) in rings {
                    // Each ring starts at the same corner either way, and ends there too.
                    let reversed: Vec<_> = corners.iter().rev().copied().collect();
                    if reversed < *corners {
                        *corners = reversed;
                        heights.reverse();
                    }
                }
            }
        }
    }
    described
}

fn entries(features: &Features, rows: &[usize]) -> Vec<Vec<Option<String>>> {
    let entry = |feature: usize, column: usize| {
        features.entry(feature, column).map(|entry| match entry {
            Entry::Text(text) => text.to_owned(),
            Entry::Whole(value) => format!("{value}"),
            Entry::Number(value) => format!("{value}"),
        })
    };
    let columns = features.info().columns.len();
    let row = |feature: usize| (0..columns).map(|column| entry(feature, column)).collect();
    rows.iter().map(|&feature| row(feature)).collect()
}

#[test]
fn a_geopackage_keeps_every_kind_of_shape_with_its_heights_and_columns() {
    let folder = tempfile::tempdir().unwrap();
    let features = write(folder.path(), "all.geojson", &all_kinds());
    let result = folder.path().join("saved.gpkg");
    assert_eq!(
        features.not_kept(LineFile::GeoPackage, None).unwrap(),
        Vec::<String>::new()
    );

    let count = features
        .save(&result, Some("kept"), None, false, &mut go_on())
        .unwrap();

    assert_eq!(count, 5);
    let back = read_layer(&result, "kept");
    let all = [0, 1, 2, 3, 4];
    assert_eq!(back.info().columns, features.info().columns);
    assert_eq!(entries(&back, &all), entries(&features, &all));
    assert_eq!(described(&back, &all), described(&features, &all));
    // As GDAL sees it: one layer of any kind of shape, with heights.
    let dataset = Dataset::open(&result).unwrap();
    let layer = dataset.layer_by_name("kept").unwrap();
    assert_eq!(
        layer.defn().geometry_type(),
        OGRwkbGeometryType::wkbUnknown | 0x8000_0000
    );
    assert_eq!(layer.feature_count(), 5);
}

#[test]
fn some_of_the_features_are_saved_in_the_order_given() {
    let folder = tempfile::tempdir().unwrap();
    let features = write(folder.path(), "all.geojson", &all_kinds());
    let result = folder.path().join("two.geojson");

    features
        .save(&result, None, Some(&[2, 0]), false, &mut go_on())
        .unwrap();

    let back = read(&result);
    assert_eq!(back.len(), 2);
    assert_eq!(entries(&back, &[0, 1]), entries(&features, &[2, 0]));
    assert_eq!(
        either_way(described(&back, &[0, 1])),
        either_way(described(&features, &[2, 0]))
    );
    let beyond = features.save(
        &folder.path().join("none.gpkg"),
        None,
        Some(&[5]),
        false,
        &mut go_on(),
    );
    assert_eq!(
        beyond.unwrap_err().to_string(),
        format!(
            "cannot save {}: there is no feature 5: there are 5",
            folder.path().join("none.gpkg").display()
        )
    );
}

#[test]
fn geojson_keeps_every_kind_of_shape_too() {
    let folder = tempfile::tempdir().unwrap();
    let features = write(folder.path(), "all.geojson", &all_kinds());
    let result = folder.path().join("again.geojson");

    let count = features
        .save(&result, None, None, false, &mut go_on())
        .unwrap();

    assert_eq!(count, 5);
    let back = read(&result);
    let all = [0, 1, 2, 3, 4];
    assert_eq!(entries(&back, &all), entries(&features, &all));
    assert_eq!(
        either_way(described(&back, &all)),
        either_way(described(&features, &all))
    );
}

#[test]
fn a_shapefile_takes_one_kind_of_shape_and_says_what_it_cuts_short() {
    let folder = tempfile::tempdir().unwrap();
    let long = "x".repeat(300);
    let polygons = collection(&[
        feature(
            r#"{"type": "Polygon", "coordinates": [[[0, 0], [4, 0], [4, 4], [0, 0]]]}"#,
            &format!(r#"{{"a_very_long_name": "{long}", "short": 1}}"#),
        ),
        feature(
            r#"{"type": "MultiPolygon", "coordinates": [[[[10, 0], [14, 0], [14, 4], [10, 0]]], [[[20, 0], [24, 0], [24, 4], [20, 0]]]]}"#,
            r#"{"a_very_long_name": "short", "short": 2}"#,
        ),
    ]);
    let features = write(folder.path(), "polygons.geojson", &polygons);
    let mixed = write(folder.path(), "mixed.geojson", &all_kinds());

    let refused = mixed.not_kept(LineFile::Shapefile, None).unwrap_err();
    assert!(
        refused
            .to_string()
            .starts_with("a Shapefile holds one kind of shape"),
        "{refused}"
    );
    assert_eq!(
        mixed
            .not_kept(LineFile::Shapefile, Some(&[2]))
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        features.not_kept(LineFile::Shapefile, None).unwrap(),
        [
            "a Shapefile names columns with at most 10 letters: \"a_very_long_name\" becomes \"a_very_lon\"",
            "a Shapefile holds texts of at most 254 bytes: 1 are cut short",
        ]
    );
    let result = folder.path().join("polygons.shp");
    features
        .save(&result, None, None, false, &mut go_on())
        .unwrap();

    let back = read(&result);
    assert_eq!(back.len(), 2);
    assert_eq!(
        either_way(described(&back, &[0, 1])),
        either_way(described(&features, &[0, 1]))
    );
    let names: Vec<_> = back
        .info()
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    assert_eq!(names, ["a_very_lon", "short"]);
    let Some(Entry::Text(cut)) = back.entry(0, 0) else {
        panic!("no text")
    };
    assert_eq!(cut.len(), 254);
}

#[test]
fn geojson_turns_other_systems_into_longitudes_and_latitudes() {
    let folder = tempfile::tempdir().unwrap();
    let utm = r#"{"type": "FeatureCollection",
        "crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32633"}},
        "features": [{"type": "Feature", "geometry": {"type": "Point", "coordinates": [500000, 5000000]}, "properties": {}}]}"#;
    let features = write(folder.path(), "utm.json", utm);
    assert_eq!(features.info().crs.as_ref().unwrap().epsg, Some(32633));
    let notes = features.not_kept(LineFile::GeoJson, None).unwrap();
    assert_eq!(
        notes,
        [
            "GeoJSON holds longitudes and latitudes of WGS 84: the corners are turned into them from WGS 84 / UTM zone 33N"
        ]
    );
    let result = folder.path().join("degrees.geojson");

    features
        .save(&result, None, None, false, &mut go_on())
        .unwrap();

    let back = read(&result);
    let shape = back.shapes(0).next().unwrap();
    let (corners, _) = shape.rings().next().unwrap();
    let expected = geotiffy_core::transform_point(32633, 4326, 500_000.0, 5_000_000.0).unwrap();
    assert!(
        (corners[0].0 - expected.0).abs() < 1e-9 && (corners[0].1 - expected.1).abs() < 1e-9,
        "{:?}",
        corners[0]
    );
    // On the middle of the zone, 15 degrees east; by hand, 5000 km / 0.9996 along the meridian is 17 057 m north of 45
    // degrees, whose arc is 4 984 944 m, and a degree there is 111 132 m long: 45.1535.
    assert!((corners[0].0 - 15.0).abs() < 1e-9, "{:?}", corners[0]);
    assert!((corners[0].1 - 45.1535).abs() < 1e-3, "{:?}", corners[0]);
}

#[test]
fn corners_without_a_height_beside_others_with_one_are_said_to_be_written_at_zero() {
    let folder = tempfile::tempdir().unwrap();
    let kml = r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2"><Document>
  <Placemark><LineString><altitudeMode>absolute</altitudeMode><coordinates>0,0,5 1,1</coordinates></LineString></Placemark>
</Document></kml>"#;
    let features = write(folder.path(), "line.kml", kml);
    let heights = features
        .shapes(0)
        .next()
        .unwrap()
        .rings()
        .next()
        .unwrap()
        .1
        .to_vec();
    assert!(
        heights[1].is_nan(),
        "the second corner has none: {heights:?}"
    );
    let lost = features.not_kept(LineFile::GeoPackage, None).unwrap();
    assert_eq!(
        lost,
        [
            "1 corners have no height, beside others of their features that have one: they are written at height 0"
        ]
    );
}

#[test]
fn a_drawing_keeps_no_columns_and_the_file_read_is_never_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let features = write(folder.path(), "all.geojson", &all_kinds());
    let drawing = features.not_kept(LineFile::Dxf, None).unwrap_err();
    assert!(
        drawing.to_string().starts_with("a DXF keeps no columns"),
        "{drawing}"
    );
    let own = folder.path().join("all.geojson");
    let before = fs::read(&own).unwrap();

    let refused = features.save(&own, None, None, true, &mut go_on());

    let refused = refused.unwrap_err().to_string();
    assert!(refused.ends_with("it is the file being read"), "{refused}");

    assert_eq!(fs::read(&own).unwrap(), before);
}

#[test]
fn saving_stopped_halfway_or_onto_a_file_that_is_there_leaves_everything_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let many = (0..10_000)
        .map(|index| {
            feature(
                &format!(r#"{{"type": "Point", "coordinates": [{index}, 1]}}"#),
                "{}",
            )
        })
        .collect::<Vec<_>>();
    let features = write(folder.path(), "many.geojson", &collection(&many));
    let result = folder.path().join("many.gpkg");
    let mut reports = 0;

    let stopped = features.save(&result, None, None, false, &mut |_| {
        reports += 1;
        match reports {
            1 => ControlFlow::Continue(()),
            _ => ControlFlow::Break(()),
        }
    });

    assert!(stopped.is_err());
    assert!(!result.exists());
    let leftovers = fs::read_dir(folder.path()).unwrap().count();
    assert_eq!(leftovers, 1, "only the file read");
    fs::write(&result, "there").unwrap();
    let refused = features.save(&result, None, None, false, &mut go_on());
    assert!(refused.unwrap_err().to_string().contains("exists"));
    assert_eq!(fs::read(&result).unwrap(), b"there");
    features
        .save(&result, None, None, true, &mut go_on())
        .unwrap();
    assert_eq!(read(&result).len(), 10_000);
}

#[test]
fn the_looks_of_a_kml_are_said_not_to_be_kept() {
    let folder = tempfile::tempdir().unwrap();
    let kml = r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2"><Document>
  <Style id="red"><LineStyle><color>ff0000ff</color><width>3</width></LineStyle></Style>
  <Placemark><name>road</name><styleUrl>#red</styleUrl>
    <LineString><coordinates>1,2 3,4</coordinates></LineString></Placemark>
</Document></kml>"#;
    let features = write(folder.path(), "road.kml", kml);
    assert_eq!(
        features.not_kept(LineFile::GeoPackage, None).unwrap(),
        ["the colours and widths that the file gives its features are not kept"]
    );
}

fn column_names(features: &Features) -> Vec<&str> {
    (features.info().columns.iter())
        .map(|column| column.name.as_str())
        .collect()
}

const POINT: &str = r#"{"type": "Point", "coordinates": [3, 45]}"#;

#[test]
fn a_shapefile_keeps_letters_of_any_alphabet_and_numbers_of_any_size() {
    let folder = tempfile::tempdir().unwrap();
    let numbers = ["1e20", "0.00000000000000000012345", "-123456.789", "1.5"];
    let rows = numbers.map(|number| {
        feature(
            POINT,
            &format!(r#"{{"name": "Žluťoučký Ωκεανός 測量", "value": {number}, "whole": -1234567890123456789}}"#),
        )
    });
    let features = write(folder.path(), "points.geojson", &collection(&rows));
    assert!(
        (features.not_kept(LineFile::Shapefile, None).unwrap()).is_empty(),
        "{:?}",
        features.not_kept(LineFile::Shapefile, None)
    );
    let result = folder.path().join("points.shp");

    // The name of a layer is only for a GeoPackage: a Shapefile has that of the file.
    (features.save(&result, Some("other"), None, false, &mut go_on())).unwrap();

    let back = read(&result);
    let all = [0, 1, 2, 3];
    assert_eq!(entries(&back, &all), entries(&features, &all));
}

#[test]
fn a_number_no_shapefile_can_hold_is_said_to_be_left_out() {
    let folder = tempfile::tempdir().unwrap();
    let rows = ["1e300", "2.5"].map(|it| feature(POINT, &format!(r#"{{"value": {it}}}"#)));
    let features = write(folder.path(), "points.geojson", &collection(&rows));

    let lost = features.not_kept(LineFile::Shapefile, None).unwrap();

    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(lost[0].contains("limited length: 1 of them"), "{lost:?}");
    let result = folder.path().join("points.shp");
    (features.save(&result, None, None, false, &mut go_on())).unwrap();
    assert_eq!(
        entries(&read(&result), &[0, 1]),
        [[None], [Some("2.5".to_owned())]]
    );
}

#[test]
fn columns_whose_names_clash_in_the_file_get_others_and_keep_their_values() {
    let folder = tempfile::tempdir().unwrap();
    let properties = r#"{"depth_of_water": 1, "depth_of_snow": 2, "Name": "a", "name": "b", "fid": 7, "geom": "g"}"#;
    let one = collection(&[feature(POINT, properties)]);
    let features = write(folder.path(), "points.geojson", &one);

    let short = features.not_kept(LineFile::Shapefile, None).unwrap();
    let package = features.not_kept(LineFile::GeoPackage, None).unwrap();
    let shp = folder.path().join("points.shp");
    let gpkg = folder.path().join("points.gpkg");
    (features.save(&shp, None, None, false, &mut go_on())).unwrap();
    (features.save(&gpkg, None, None, false, &mut go_on())).unwrap();

    assert_eq!(
        short,
        [
            "a Shapefile names columns with at most 10 letters: \"depth_of_water\" becomes \"depth_of_w\", \"depth_of_snow\" becomes \"depth_of_s\"",
            "names of columns have to differ in more than their case there: \"name\" becomes \"name_2\"",
        ]
    );
    assert_eq!(package, short[1..]);
    let expected = entries(&features, &[0]);
    let (shp, gpkg) = (read(&shp), read(&gpkg));
    assert_eq!(entries(&shp, &[0]), expected);
    assert_eq!(entries(&gpkg, &[0]), expected);
    assert_eq!(
        column_names(&gpkg),
        [
            "depth_of_water",
            "depth_of_snow",
            "Name",
            "name_2",
            "fid",
            "geom"
        ]
    );
}

#[test]
fn dates_truths_and_lists_of_a_file_are_said_to_become_texts_and_numbers() {
    let folder = tempfile::tempdir().unwrap();
    let properties = r#"{"flown": "2026-05-04", "is_wet": true, "tags": ["a", "b"], "name": "x"}"#;
    let one = collection(&[feature(POINT, properties)]);
    let features = write(folder.path(), "points.geojson", &one);

    let lost = features.not_kept(LineFile::GeoPackage, None).unwrap();

    assert_eq!(
        lost,
        [
            "in \"flown\", dates and times become texts",
            "in \"is_wet\", true and false become 1 and 0",
            "in \"tags\", lists and other values become texts",
        ]
    );
}

/// Files that a result is made from beside the first one, which is all that `save` is told of.
#[test]
fn no_file_that_the_features_were_made_from_is_ever_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let one = collection(&[feature(POINT, r#"{"name": "a"}"#)]);
    let first = write(folder.path(), "first.geojson", &one);
    let second = write(folder.path(), "second.geojson", &one);
    let path = folder.path().join("second.geojson");
    let layers = [("first".to_owned(), &first), ("second".to_owned(), &second)];
    let merged = Features::merge(&layers, &mut go_on()).unwrap();

    let refused = (merged.save(&path, None, None, true, &mut go_on())).unwrap_err();

    assert!(refused.to_string().contains("read"), "{refused}");
    assert_eq!(fs::read_to_string(&path).unwrap(), one);
}

#[test]
fn a_name_cut_at_a_space_can_be_added_to_a_shapefile_and_never_clashes() {
    let folder = tempfile::tempdir().unwrap();
    let one = collection(&[feature(POINT, r#"{"Height of tower": 3, "Height of": 5}"#)]);
    let features = write(folder.path(), "towers.geojson", &one);
    let shp = folder.path().join("towers.shp");

    let said = features.not_kept(LineFile::Shapefile, None).unwrap();
    (features.save(&shp, None, None, false, &mut go_on())).unwrap();
    let mut editing = VectorEditing::new(&read(&shp));
    let add = VectorEdit::AddColumn {
        name: "Height of mast".to_owned(),
        holds: Holds::Number,
    };
    editing.edit(&add).unwrap();
    editing.save(&mut go_on()).unwrap();

    assert!(
        said[0].contains(r#""Height of tower" becomes "Height of""#),
        "{said:?}"
    );
    assert!(
        said[1].contains(r#""Height of" becomes "Height_2""#)
            || said[1].contains(r#""Height of" becomes "Height o_2""#),
        "{said:?}"
    );
    assert_eq!(
        column_names(&read(&shp)),
        ["Height of", "Height o_2", "Height o_3"]
    );
}

#[test]
fn what_dates_become_is_said_of_every_layer_and_follows_the_name_of_the_column() {
    let folder = tempfile::tempdir().unwrap();
    let plain = collection(&[feature(POINT, r#"{"a": 1}"#)]);
    let dated = collection(&[feature(POINT, r#"{"flown": "2026-05-01"}"#)]);
    let plain = write(folder.path(), "plain.geojson", &plain);
    let dated = write(folder.path(), "dated.geojson", &dated);
    let said = |features: &Features| features.not_kept(LineFile::GeoPackage, None).unwrap();
    let of = |name: &str| vec![format!(r#"in "{name}", dates and times become texts"#)];

    let layers = [("plain".to_owned(), &plain), ("dated".to_owned(), &dated)];
    let merged = Features::merge(&layers, &mut go_on()).unwrap();
    assert_eq!(said(&merged), of("flown"));

    let mut editing = VectorEditing::new(&dated);
    let rename = VectorEdit::RenameColumn {
        column: 0,
        name: "day".to_owned(),
    };
    editing.edit(&rename).unwrap();
    assert_eq!(said(editing.features()), of("day"));
    editing
        .edit(&VectorEdit::RemoveColumn { column: 0 })
        .unwrap();
    let add = VectorEdit::AddColumn {
        name: "day".to_owned(),
        holds: Holds::Text,
    };
    editing.edit(&add).unwrap();
    assert_eq!(said(editing.features()), Vec::<String>::new());
}

#[test]
fn a_new_column_of_long_identifiers_keeps_all_of_their_digits() {
    let folder = tempfile::tempdir().unwrap();
    let package = |id: i64| {
        let path = folder.path().join(format!("{id}.gpkg"));
        let one = collection(&[feature(POINT, r#"{"id": 1}"#)]);
        let features = write(folder.path(), "one.geojson", &one);
        let mut editing = VectorEditing::new(&features);
        for text in [id.to_string(), "id + 0".to_owned()] {
            let calculate = VectorEdit::Calculate {
                column: match text.contains('+') {
                    true => "sum".to_owned(),
                    false => "long".to_owned(),
                },
                expression: text,
                among: None,
            };
            editing.edit(&calculate).unwrap();
        }
        let made = editing.features();
        made.save(&path, None, None, false, &mut go_on()).unwrap();
        read(&path)
    };
    let long = package(9_007_199_254_740_993);
    assert_eq!(long.entry(0, 1), Some(Entry::Whole(9_007_199_254_740_993)));
    // Others stay numbers, which can get a fraction later.
    assert_eq!(long.info().columns[2].holds, Holds::Number);
    assert_eq!(package(12).info().columns[1].holds, Holds::Number);
}
