//! The missions of DJI's drones as layers. How their texts are read is tested in the package `dji-mission`.

use std::ops::ControlFlow;
use std::path::Path;

use geotiffy_core::{Contents, Entry, Error, Features, ShapeKind, VectorEditing};
use test_files::write_zip;

const HEAD: &str = "<kml xmlns=\"http://www.opengis.net/kml/2.2\" \
     xmlns:wpml=\"http://www.dji.com/wpmz/1.0.6\"><Document>";

/// A route of made-up waypoints: longitude, latitude and height.
fn route(number: usize, mode: &str, waypoints: &[(f64, f64, f64)]) -> String {
    let places = waypoints.iter().enumerate().map(|(index, (x, y, height))| {
        format!(
            "<Placemark><Point><coordinates>{x},{y}</coordinates></Point><wpml:index>{index}</wpml:index>\
             <wpml:executeHeight>{height}</wpml:executeHeight></Placemark>"
        )
    });
    format!(
        "<Folder><wpml:waylineId>{number}</wpml:waylineId><wpml:executeHeightMode>{mode}</wpml:executeHeightMode>\
         <wpml:autoFlightSpeed>5.1</wpml:autoFlightSpeed>{}</Folder>",
        places.collect::<String>()
    )
}

const LINE: [(f64, f64, f64); 3] = [
    (11.5, 47.25, 640.4999921875),
    (11.501, 47.25, 645.0),
    (11.501, 47.251, 650.0),
];

const PLAN: &str = "<wpml:missionConfig><wpml:takeOffRefPoint>47.249,11.499,598.5</wpml:takeOffRefPoint>\
     <wpml:takeOffRefPointAGLHeight>0</wpml:takeOffRefPointAGLHeight><wpml:droneInfo>\
     <wpml:droneEnumValue>99</wpml:droneEnumValue><wpml:droneSubEnumValue>1</wpml:droneSubEnumValue></wpml:droneInfo>\
     </wpml:missionConfig><Folder><wpml:templateType>mapping2d</wpml:templateType><Placemark>\
     <wpml:overlap><wpml:orthoCameraOverlapH>80</wpml:orthoCameraOverlapH></wpml:overlap><Polygon><outerBoundaryIs>\
     <LinearRing><coordinates>11.5,47.25,0 11.501,47.25,0 11.501,47.251,0</coordinates></LinearRing></outerBoundaryIs>\
     </Polygon></Placemark></Folder>";

fn write(path: &Path, routes: &str, plan: &str) {
    let whole = |inside: &str| format!("{HEAD}{inside}</Document></kml>");
    write_zip(
        path,
        &[
            ("wpmz/template.kml", whole(plan).as_bytes()),
            ("wpmz/waylines.wpml", whole(routes).as_bytes()),
        ],
    );
}

fn read(path: &Path, layer: &str) -> Result<Features, Error> {
    Features::open_layer(path, Some(layer), &mut |_| ControlFlow::Continue(()))
}

/// What a feature has in the column of this name, as text.
fn entry(features: &Features, feature: usize, name: &str) -> Option<String> {
    let mut columns = features.info().columns.iter();
    let column = columns.position(|column| column.name == name)?;
    features.entry(feature, column).map(|entry| match entry {
        Entry::Text(text) => text.to_string(),
        Entry::Whole(number) => number.to_string(),
        Entry::Number(number) => number.to_string(),
    })
}

fn heights(features: &Features, feature: usize) -> Vec<f64> {
    let shapes = features.shapes(feature);
    let rings = shapes.flat_map(|shape| {
        shape
            .rings()
            .flat_map(|ring| ring.1.to_vec())
            .collect::<Vec<_>>()
    });
    rings.collect()
}

#[test]
fn a_mission_has_its_routes_waypoints_area_and_takeoff_point_as_layers() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    write(
        &path,
        &(route(0, "WGS84", &LINE) + &route(1, "WGS84", &LINE[..2])),
        PLAN,
    );
    let contents = Contents::of(&path).unwrap();
    assert_eq!(contents.format, "DJI mission");
    assert!(contents.rasters.is_empty());
    let layers: Vec<_> = (contents.layers.iter())
        .map(|it| {
            (
                it.name.as_str(),
                it.shapes,
                it.features,
                it.crs.as_ref().unwrap().epsg,
            )
        })
        .collect();
    assert_eq!(
        layers,
        [
            ("Survey area", "polygons", Some(1), Some(4326)),
            ("Routes", "lines", Some(2), Some(4979)),
            ("Waypoints", "points", Some(5), Some(4979)),
            ("Takeoff point", "points", Some(1), Some(4979)),
        ]
    );
    for (name, _, count, _) in layers {
        assert_eq!(
            read(&path, name).unwrap().info().features as u64,
            count.unwrap()
        );
    }
}

#[test]
fn a_route_above_the_ellipsoid_has_its_heights_and_says_what_they_count_from() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    write(&path, &route(0, "WGS84", &LINE), PLAN);
    let routes = read(&path, "Routes").unwrap();
    assert_eq!(routes.info().format, "DJI mission");
    assert_eq!(routes.has_heights(), (true, false));
    assert_eq!(heights(&routes, 0), LINE.map(|it| it.2));
    let told = |name: &str| entry(&routes, 0, name).unwrap();
    assert_eq!(told("name"), "Route 1");
    assert_eq!(told("height from"), "the ellipsoid");
    assert_eq!(
        (told("lowest height"), told("highest height")),
        ("640.5".to_owned(), "650".to_owned())
    );
    assert_eq!(
        (told("speed"), told("drone")),
        ("5.1".to_owned(), "Matrice 4T".to_owned())
    );
    // From PROJ 9.8.1, `pyproj.Geod(ellps="WGS84").inv`: 75.7005 and 111.1757 m.
    let length: f64 = told("length").parse().unwrap();
    assert!((length - 186.8762).abs() < 0.001, "{length}");
}

#[test]
fn heights_above_the_takeoff_point_are_told_but_are_not_taken_for_others() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    write(&path, &route(0, "relativeToStartPoint", &LINE), PLAN);
    let waypoints = read(&path, "Waypoints").unwrap();
    assert_eq!(waypoints.has_heights(), (false, false));
    assert_eq!(waypoints.info().crs.as_ref().unwrap().epsg, Some(4326));
    assert_eq!(entry(&waypoints, 2, "number").unwrap(), "3");
    assert_eq!(entry(&waypoints, 2, "height").unwrap(), "650");
    assert_eq!(
        entry(&waypoints, 2, "height from").unwrap(),
        "the takeoff point"
    );
}

#[test]
fn heights_above_the_ground_are_kept_as_such() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    write(&path, &route(0, "realTimeFollowSurface", &LINE), PLAN);
    for layer in ["Routes", "Waypoints"] {
        assert_eq!(
            read(&path, layer).unwrap().has_heights(),
            (false, true),
            "{layer}"
        );
    }
}

#[test]
fn an_outline_of_the_survey_area_is_closed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    write(&path, &route(0, "WGS84", &LINE), PLAN);
    let area = read(&path, "Survey area").unwrap();
    let shape = area.shapes(0).next().unwrap();
    let corners = shape.rings().next().unwrap().0.to_vec();
    assert_eq!((shape.kind, corners.len()), (ShapeKind::Polygon, 4));
    assert_eq!(corners.first(), corners.last());
    assert_eq!(entry(&area, 0, "overlap along").unwrap(), "80");
}

#[test]
fn a_kmz_with_a_kml_at_its_top_is_read_as_one_though_a_mission_is_in_it() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("both.kmz");
    let place =
        "<Placemark><name>a</name><Point><coordinates>11.5,47.25</coordinates></Point></Placemark>";
    let kml = format!("{HEAD}{place}</Document></kml>");
    let routes = format!("{HEAD}{}</Document></kml>", route(0, "WGS84", &LINE));
    write_zip(
        &path,
        &[
            ("doc.kml", kml.as_bytes()),
            ("wpmz/waylines.wpml", routes.as_bytes()),
        ],
    );
    let contents = Contents::of(&path).unwrap();
    assert_eq!((contents.format, contents.layers.len()), ("KMZ", 1));
}

#[test]
fn a_mission_that_is_damaged_says_so_and_another_zip_is_no_kmz_as_before() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    write(&path, "", PLAN);
    let error = Features::layers(&path).unwrap_err().to_string();
    assert!(error.ends_with("the mission has no waypoints"), "{error}");
    write_zip(&path, &[("wpmz/template.kml", b"<kml/>")]);
    let error = Features::layers(&path).unwrap_err().to_string();
    assert!(
        error.ends_with("it holds no KML at its top, as a KMZ does"),
        "{error}"
    );
}

#[test]
fn a_mission_is_never_written() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    write(&path, &route(0, "WGS84", &LINE), PLAN);
    let editing = VectorEditing::new(&read(&path, "Routes").unwrap());
    let error = editing.can_save().unwrap_err().to_string();
    assert!(
        error.starts_with("a mission is only read, since a drone flies what is in it"),
        "{error}"
    );
}
