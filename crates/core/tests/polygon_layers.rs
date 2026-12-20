//! Polygons for the tools ("Export", "Edit", "Zones" and "Volume"), from every kind of file that the map opens, and from
//! features that have been read for the map.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::OGRwkbGeometryType::{wkbLineString, wkbPolygon};
use geotiffy_core::{Crs, Features, Outlines, Raster, Zones};
use test_files::{PackageLayer, write_geopackage, write_zip};

const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);
const PIXEL: f64 = 10.0;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn load(file: &Path, layer: Option<&str>, field: Option<&str>) -> Result<Outlines, String> {
    Outlines::load(file, layer, field).map_err(|error| error.to_string())
}

/// A square in UTM zone 31N, from the column and row of its top left corner on the hills, and its side in pixels.
fn square(column: f64, row: f64, side: f64) -> Vec<(f64, f64)> {
    let at = |column: f64, row: f64| (CORNER.0 + column * PIXEL, CORNER.1 - row * PIXEL);
    let (west, east) = (column, column + side);
    let (north, south) = (row, row + side);
    vec![
        at(west, north),
        at(east, north),
        at(east, south),
        at(west, south),
        at(west, north),
    ]
}

fn wkt(corners: &[(f64, f64)]) -> String {
    let corners: Vec<String> = corners.iter().map(|(x, y)| format!("{x} {y}")).collect();
    format!("POLYGON (({}))", corners.join(", "))
}

fn json_corners(corners: &[(f64, f64)]) -> String {
    let corners: Vec<String> = corners.iter().map(|(x, y)| format!("[{x}, {y}]")).collect();
    format!("[{}]", corners.join(", "))
}

/// GeoJSON with a name for each feature and its geometry as GeoJSON text. `epsg` names its coordinate system; without it, it
/// is in degrees.
fn write_geojson(path: &Path, epsg: Option<u32>, features: &[(&str, String)]) {
    let features: Vec<String> = (features.iter())
        .map(|(name, geometry)| {
            format!(r#"{{"type": "Feature", "properties": {{"name": "{name}"}}, "geometry": {geometry}}}"#)
        })
        .collect();
    let crs = epsg.map_or(String::new(), |code| {
        format!(r#""crs": {{"type": "name", "properties": {{"name": "urn:ogc:def:crs:EPSG::{code}"}}}}, "#)
    });
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}"features": [{}]}}"#,
        features.join(", ")
    );
    fs::write(path, text).unwrap();
}

fn polygon(corners: &[(f64, f64)]) -> String {
    format!(
        r#"{{"type": "Polygon", "coordinates": [{}]}}"#,
        json_corners(corners)
    )
}

/// The names of the outlines, and how many polygons each has.
fn named(outlines: &Outlines) -> Vec<(&str, usize)> {
    let list = outlines.list.iter();
    list.map(|it| (it.name.as_str(), it.polygons.len()))
        .collect()
}

#[test]
fn the_polygons_of_a_geopackage_or_kml_are_those_of_the_same_geojson() {
    let folder = tempfile::tempdir().unwrap();
    let (north, south) = (square(20.0, 20.0, 30.0), square(60.0, 70.0, 40.0));
    let geojson = folder.path().join("fields.geojson");
    write_geojson(
        &geojson,
        Some(32631),
        &[("north", polygon(&north)), ("south", polygon(&south))],
    );
    let package = folder.path().join("site.gpkg");
    let (north_wkt, south_wkt) = (wkt(&north), wkt(&south));
    let roads = "LINESTRING (500000 4983000, 500500 4982500)";
    write_geopackage(
        &package,
        &[
            PackageLayer {
                name: "fields",
                epsg: Some(32631),
                shapes: wkbPolygon,
                features: &[(&north_wkt, "north", 1), (&south_wkt, "south", 2)],
            },
            PackageLayer {
                name: "roads",
                epsg: Some(32631),
                shapes: wkbLineString,
                features: &[(roads, "main", 1)],
            },
        ],
    );
    let expected = load(&geojson, None, Some("name")).unwrap();
    let found = load(&package, Some("fields"), Some("name")).unwrap();
    assert_eq!(named(&found), [("north", 1), ("south", 1)]);
    assert_eq!(found.list, expected.list);
    let epsg = |outlines: &Outlines| outlines.crs.as_ref().and_then(|crs| crs.epsg);
    assert_eq!((epsg(&found), found.left_out), (Some(32631), 0));
    assert_eq!(found.fields, ["name", "count"]);

    // The same pixels in each zone.
    let hills = folder.path().join("hills.tif");
    test_files::write_hills(&hills, 32631, CORNER, (PIXEL, -PIXEL));
    let raster = Raster::open(&hills).unwrap();
    let zones = |outlines: &Outlines| raster.zones(1, &Zones::Outlines(outlines), &mut go_on);
    assert_eq!(zones(&found).unwrap(), zones(&expected).unwrap());

    // A KML is in degrees, and a folder is a layer.
    let degrees = [(3.0, 45.0), (3.1, 45.0), (3.1, 45.1), (3.0, 45.0)];
    let corners: Vec<String> = degrees.iter().map(|(x, y)| format!("{x},{y}")).collect();
    let kml = format!(
        r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document>
<Folder><name>Wells</name><Placemark><name>well</name><Point><coordinates>3,45</coordinates></Point></Placemark></Folder>
<Folder><name>Fields</name><Placemark><name>meadow</name><Polygon><outerBoundaryIs><LinearRing>
<coordinates>{}</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark></Folder>
</Document></kml>"#,
        corners.join(" ")
    );
    let site = folder.path().join("site.kml");
    fs::write(&site, &kml).unwrap();
    let in_degrees = folder.path().join("meadow.geojson");
    write_geojson(&in_degrees, None, &[("meadow", polygon(&degrees))]);
    let found = load(&site, Some("Fields"), Some("name")).unwrap();
    assert_eq!(named(&found), [("meadow", 1)]);
    assert_eq!(
        found.list,
        load(&in_degrees, None, Some("name")).unwrap().list
    );
    assert_eq!(epsg(&found), Some(4326));
    // And a KMZ holds one.
    let kmz = folder.path().join("site.kmz");
    write_zip(&kmz, &[("doc.kml", kml.as_bytes())]);
    assert_eq!(load(&kmz, Some("Fields"), None).unwrap().list, {
        let mut numbered = found.list.clone();
        numbered[0].name = "1".into();
        numbered
    });
}

#[test]
fn points_and_lines_beside_polygons_are_left_out_and_counted() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("mixed.geojson");
    let (one, other) = (square(0.0, 0.0, 10.0), square(50.0, 50.0, 10.0));
    let collection = format!(
        r#"{{"type": "GeometryCollection", "geometries": [{{"type": "Point", "coordinates": [1, 2]}}, {}]}}"#,
        polygon(&other)
    );
    write_geojson(
        &path,
        Some(32631),
        &[
            ("field", polygon(&one)),
            (
                "well",
                r#"{"type": "Point", "coordinates": [500000, 4983000]}"#.into(),
            ),
            (
                "road",
                r#"{"type": "LineString", "coordinates": [[1, 2], [3, 4]]}"#.into(),
            ),
            ("nothing", "null".into()),
            ("pond", collection),
        ],
    );
    let outlines = load(&path, None, None).unwrap();
    // Numbered among all features, as in the file.
    assert_eq!(named(&outlines), [("1", 1), ("5", 1)]);
    assert_eq!(outlines.left_out, 3);
    assert_eq!(outlines.list[1].polygons[0][0], other);
    let outlines = load(&path, None, Some("name")).unwrap();
    assert_eq!(named(&outlines), [("field", 1), ("pond", 1)]);

    // Only the corners of polygons count against the limit. A feature of GeoJSON with so many corners is too large for
    // GDAL, a single shape is not.
    let long: Vec<String> = (0..2_000_001).map(|x| format!("[{x},{}]", x % 2)).collect();
    let shapes = format!(
        r#"{{"type": "GeometryCollection", "geometries": [{{"type": "LineString", "coordinates": [{}]}}, {}]}}"#,
        long.join(","),
        polygon(&one)
    );
    fs::write(&path, shapes).unwrap();
    let outlines = load(&path, None, None).unwrap();
    assert_eq!((named(&outlines), outlines.left_out), (vec![("1", 1)], 0));
    assert_eq!(outlines.list[0].polygons[0][0], one);
}

#[test]
fn features_read_for_the_map_give_the_outlines_of_their_file_in_the_system_given() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("fields.geojson");
    let (one, other) = (square(0.0, 0.0, 10.0), square(50.0, 50.0, 10.0));
    write_geojson(
        &path,
        Some(32631),
        &[("north", polygon(&one)), ("south", polygon(&other))],
    );
    let features = Features::open(&path, &mut go_on).unwrap();
    let crs = features.info().crs.clone();
    let read = Outlines::of_features(&features, crs, Some("name")).unwrap();
    assert_eq!(read, load(&path, None, Some("name")).unwrap());

    // A file that names no system has the one assumed for it on the map; read alone it is refused.
    let unplaced = folder.path().join("unplaced.shp");
    test_files::write_shapefile(&unplaced, &[&one[..4], &other[..4]], None);
    let features = Features::open(&unplaced, &mut go_on).unwrap();
    assert!(features.info().crs.is_none());
    let utm = Crs::from_epsg(32631).unwrap();
    let read = Outlines::of_features(&features, Some(utm), None).unwrap();
    assert_eq!(named(&read), [("1", 1), ("2", 1)]);
    assert_eq!(read.crs.and_then(|crs| crs.epsg), Some(32631));
    assert_eq!(read.list[1].polygons[0][0], other);
    let error = load(&unplaced, None, None).unwrap_err();
    assert!(error.contains("which coordinate system"), "{error}");
}

#[test]
fn what_holds_no_polygons_is_refused_with_what_it_holds() {
    let folder = tempfile::tempdir().unwrap();
    let package = folder.path().join("site.gpkg");
    let field = wkt(&square(0.0, 0.0, 10.0));
    let roads = "LINESTRING (500000 4983000, 500500 4982500)";
    write_geopackage(
        &package,
        &[
            PackageLayer {
                name: "fields",
                epsg: Some(32631),
                shapes: wkbPolygon,
                features: &[(&field, "north", 1)],
            },
            PackageLayer {
                name: "roads",
                epsg: Some(32631),
                shapes: wkbLineString,
                features: &[(roads, "main", 1)],
            },
        ],
    );
    let kmz = folder.path().join("site.kmz");
    let kml = r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document>
<Folder><name>Wells</name><Placemark><Point><coordinates>4,45.5</coordinates></Point></Placemark></Folder>
<GroundOverlay><name>Photo</name><Icon><href>photo.png</href></Icon>
<LatLonBox><north>46</north><south>45</south><east>5</east><west>3</west></LatLonBox></GroundOverlay>
</Document></kml>"#;
    let photo = test_files::png(4, 2, |_, _| [100; 3]);
    write_zip(&kmz, &[("doc.kml", kml.as_bytes()), ("photo.png", &photo)]);
    let table = folder.path().join("wells.csv");
    fs::write(&table, "x,y\n500000,4983000\n").unwrap();

    for (file, layer, field, reason) in [
        (
            &package,
            None,
            None,
            "it has 2 layers, of which one has to be named: fields, roads",
        ),
        (
            &package,
            Some("rivers"),
            None,
            "it has no layer rivers: it has fields, roads",
        ),
        (
            &package,
            Some("roads"),
            None,
            "it holds no polygons, only lines, which have no inside",
        ),
        (
            &package,
            Some("fields"),
            Some("owner"),
            "it has no column owner, only name, count",
        ),
        (
            &kmz,
            Some("Wells"),
            None,
            "it holds no polygons, only points, which have no inside",
        ),
        (
            &kmz,
            Some("Photo"),
            None,
            "Photo is a raster, which has no polygons",
        ),
        (
            &table,
            None,
            None,
            "a table of text holds only points, which have no inside",
        ),
    ] {
        let error = load(file, layer, field).unwrap_err();
        let name = file.file_name().unwrap().to_str().unwrap();
        assert!(
            error.contains(reason) && error.contains(name),
            "{layer:?}: {error}"
        );
    }
}
