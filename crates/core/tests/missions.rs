//! The missions of DJI's drones as layers. How their texts are read is tested in the package `dji-mission`.

use std::ops::ControlFlow;
use std::path::Path;

use std::sync::Arc;

use gdal::DriverManager;
use gdal::spatial_ref::SpatialRef;
use geotiffy_core::{
    ColourBy, Contents, Entry, Error, Features, HeightsFrom, HeightsOver, HeightsProblem,
    MOST_IN_3D, ModelFolder, PlacedFeatures, PlacedRaster, Raster, ShapeKind, Shapes3d,
    VectorEditing, VectorStyle, geoid_height,
};
use test_files::write_zip;

const HEAD: &str = "<kml xmlns=\"http://www.opengis.net/kml/2.2\" \
     xmlns:wpml=\"http://www.dji.com/wpmz/1.0.6\"><Document>";

/// A route of made-up waypoints: longitude, latitude and height.
pub fn route(number: usize, mode: &str, waypoints: &[(f64, f64, f64)]) -> String {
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

pub const PLAN: &str = "<wpml:missionConfig><wpml:takeOffRefPoint>47.249,11.499,598.5</wpml:takeOffRefPoint>\
     <wpml:takeOffRefPointAGLHeight>0</wpml:takeOffRefPointAGLHeight><wpml:droneInfo>\
     <wpml:droneEnumValue>99</wpml:droneEnumValue><wpml:droneSubEnumValue>1</wpml:droneSubEnumValue></wpml:droneInfo>\
     </wpml:missionConfig><Folder><wpml:templateType>mapping2d</wpml:templateType><Placemark>\
     <wpml:overlap><wpml:orthoCameraOverlapH>80</wpml:orthoCameraOverlapH></wpml:overlap><Polygon><outerBoundaryIs>\
     <LinearRing><coordinates>11.5,47.25,0 11.501,47.25,0 11.501,47.251,0</coordinates></LinearRing></outerBoundaryIs>\
     </Polygon></Placemark></Folder>";

pub fn write(path: &Path, routes: &str, plan: &str) {
    let whole = |inside: &str| format!("{HEAD}{inside}</Document></kml>");
    write_zip(
        path,
        &[
            ("wpmz/template.kml", whole(plan).as_bytes()),
            ("wpmz/waylines.wpml", whole(routes).as_bytes()),
        ],
    );
}

pub fn read(path: &Path, layer: &str) -> Result<Features, Error> {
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

/// A surface of 40 x 40 pixels, a ten-thousandth of a degree each, whose west and north are here.
const CORNER: (f64, f64) = (11.499, 47.253);

pub fn write_surface(path: &Path, system: &str, unit: &str, at: impl Fn(usize, usize) -> f32) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type::<f32, _>(path, 40, 40, 1)
        .unwrap();
    let step = 0.0001;
    dataset
        .set_geo_transform(&[CORNER.0, step, 0.0, CORNER.1, 0.0, -step])
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_definition(system).unwrap())
        .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(-9999.0)).unwrap();
    let values = (0..1600).map(|index| at(index % 40, index / 40)).collect();
    let mut values = gdal::raster::Buffer::new((40, 40), values);
    band.write((0, 0), (40, 40), &mut values).unwrap();
    dataset.close().unwrap();
    if !unit.is_empty() {
        test_files::measure_in(path, unit);
    }
}

/// What the 3D view draws of a layer over a surface, as the file says it looks.
fn over(
    layer: Features,
    surface: &Path,
    said: Option<HeightsFrom>,
) -> Result<Shapes3d, HeightsProblem> {
    let raster = Raster::open(surface).unwrap();
    let map = raster.info().crs.clone();
    let raster = PlacedRaster::new(raster, map.as_ref()).unwrap();
    let models = ModelFolder::default();
    let heights: HeightsOver = raster.surface_heights(1, said).over(&layer, &models)?;
    let placed = PlacedFeatures::new(Arc::new(layer), None, map.as_ref()).unwrap();
    let style = VectorStyle {
        colours: ColourBy::File,
        ..VectorStyle::nth(3)
    };
    let mut ground = |places: &[(f64, f64)]| Ok(raster.values_at_places(places, 1)?.values);
    let metres = (75_700.0, 111_175.0);
    Ok(placed
        .shapes_3d_within(&style, metres, &heights, &mut ground, MOST_IN_3D)
        .unwrap())
}

fn assert_near(found: f64, expected: f64) {
    assert!((found - expected).abs() < 0.001, "{found}, not {expected}");
}

#[test]
fn heights_above_the_ellipsoid_come_down_to_a_surface_that_counts_from_the_sea() {
    let folder = tempfile::tempdir().unwrap();
    let (path, surface) = (
        folder.path().join("flight.kmz"),
        folder.path().join("a.tif"),
    );
    write(&path, &route(0, "WGS84", &LINE), PLAN);
    write_surface(&surface, "EPSG:4326+3855", "", |_, _| 550.0);
    let points = over(read(&path, "Waypoints").unwrap(), &surface, None).unwrap();
    assert_eq!(points.points.len(), 3);
    for (point, (x, y, height)) in points.points.iter().zip(LINE) {
        let sea = geoid_height(x, y).unwrap();
        assert!(sea > 40.0, "{sea}");
        assert_near(f64::from(point.at[2]), height - sea);
    }
    // One that counts from the ellipsoid as well needs no change.
    write_surface(&surface, "EPSG:4979", "", |_, _| 600.0);
    let points = over(read(&path, "Waypoints").unwrap(), &surface, None).unwrap();
    assert_near(f64::from(points.points[1].at[2]), 645.0);
}

#[test]
fn over_a_surface_that_does_not_say_what_it_counts_from_a_mission_waits_for_an_answer() {
    let folder = tempfile::tempdir().unwrap();
    let (path, surface) = (
        folder.path().join("flight.kmz"),
        folder.path().join("a.tif"),
    );
    write(&path, &route(0, "WGS84", &LINE), PLAN);
    write_surface(&surface, "EPSG:4326", "", |_, _| 550.0);
    let routes = || read(&path, "Routes").unwrap();
    assert_eq!(over(routes(), &surface, None), Err(HeightsProblem::NotSaid));
    let lowest = |said: &str| {
        let said = HeightsFrom::asked(said, (11.5, 47.25)).unwrap();
        assert_eq!(HeightsFrom::of_word(&said.word()), Some(said));
        let drawn = over(routes(), &surface, Some(said)).unwrap();
        drawn.heights.unwrap().0
    };
    assert_near(lowest("ellipsoid"), 640.5);
    let sea = geoid_height(11.5, 47.25).unwrap();
    assert_near(lowest("EGM2008"), 640.5 - sea);
    // What the file says counts more than what someone said.
    write_surface(&surface, "EPSG:4326+3855", "", |_, _| 550.0);
    assert_near(lowest("ellipsoid"), 640.5 - sea);
}

#[test]
fn a_model_that_is_not_on_this_computer_is_named() {
    let folder = tempfile::tempdir().unwrap();
    let (path, surface) = (
        folder.path().join("flight.kmz"),
        folder.path().join("a.tif"),
    );
    let line = [(-100.0, 40.0, 700.0), (-100.001, 40.0, 700.0)];
    write(&path, &route(0, "WGS84", &line), PLAN);
    write_surface(&surface, "EPSG:4326+5703", "", |_, _| 550.0);
    let problem = over(read(&path, "Routes").unwrap(), &surface, None).unwrap_err();
    let HeightsProblem::Missing(models) = &problem else {
        panic!("{problem}");
    };
    assert_eq!(models.len(), 1);
    let said = format!("the model {} is not on this computer", models[0].name);
    assert!(problem.to_string().ends_with(&said), "{problem}");
}

#[test]
fn over_a_surface_in_feet_the_heights_are_in_feet() {
    let folder = tempfile::tempdir().unwrap();
    let (path, surface) = (
        folder.path().join("flight.kmz"),
        folder.path().join("a.tif"),
    );
    write_surface(&surface, "EPSG:4979", "ft", |_, _| 2000.0);
    let second = |mode: &str| {
        write(&path, &route(0, mode, &LINE), PLAN);
        let points = over(read(&path, "Waypoints").unwrap(), &surface, None).unwrap();
        f64::from(points.points[1].at[2])
    };
    assert_near(second("WGS84"), 645.0 / 0.3048);
    assert_near(second("realTimeFollowSurface"), 2000.0 + 645.0 / 0.3048);
}

#[test]
fn a_route_above_the_ground_follows_it_between_waypoints_as_far_as_it_is_known() {
    let folder = tempfile::tempdir().unwrap();
    let (path, surface) = (
        folder.path().join("flight.kmz"),
        folder.path().join("a.tif"),
    );
    let line = [(11.4995, 47.25105, 30.0), (11.5025, 47.25105, 30.0)];
    write(&path, &route(0, "realTimeFollowSurface", &line), PLAN);
    // A wall of 80 m across the way, between the two.
    let wall = |x: usize, _: usize| if (18..22).contains(&x) { 180.0 } else { 100.0 };
    write_surface(&surface, "EPSG:4326", "", wall);
    let drawn = over(read(&path, "Routes").unwrap(), &surface, None).unwrap();
    let (low, high) = drawn.heights.unwrap();
    assert_near(low, 130.0);
    assert_near(high, 210.0);
    assert!(drawn.pieces.len() > 100, "{}", drawn.pieces.len());
    // Without heights in the eastern half, where the route ends, it is drawn up to there.
    write_surface(&surface, "EPSG:4326", "", |x, y| {
        if x < 25 { wall(x, y) } else { -9999.0 }
    });
    let part = over(read(&path, "Routes").unwrap(), &surface, None).unwrap();
    assert_eq!(part.lifted, [true]);
    let east = |drawn: &Shapes3d| {
        let ends = drawn.pieces.iter().map(|piece| piece.to[0]);
        drawn.origin.0 + f64::from(ends.fold(f32::MIN, f32::max))
    };
    assert!((east(&drawn) - 11.5025).abs() < 1e-6);
    let edge = CORNER.0 + 25.0 * 0.0001;
    assert!((east(&part) - edge).abs() < 0.0001, "{}", east(&part));
    // A label stays where the route is.
    assert_eq!(part.anchors.len(), 1);
}

#[test]
fn routes_and_their_waypoints_start_in_a_colour_of_their_own_and_one_alone_does_not() {
    let folder = tempfile::tempdir().unwrap();
    let (path, surface) = (
        folder.path().join("flight.kmz"),
        folder.path().join("a.tif"),
    );
    write_surface(&surface, "EPSG:4979", "", |_, _| 600.0);
    let routes: String = (0..5).map(|it| route(it, "WGS84", &LINE[..2])).collect();
    write(&path, &routes, PLAN);
    let lines = over(read(&path, "Routes").unwrap(), &surface, None).unwrap();
    let points = over(read(&path, "Waypoints").unwrap(), &surface, None).unwrap();
    let mut colours: Vec<_> = lines.pieces.iter().map(|it| it.colour).collect();
    let of_points: Vec<_> = points
        .points
        .iter()
        .step_by(2)
        .map(|it| it.colour)
        .collect();
    assert_eq!(colours, of_points);
    colours.sort_unstable();
    colours.dedup();
    assert_eq!(colours.len(), 5);
    write(&path, &route(0, "WGS84", &LINE), PLAN);
    assert_eq!(read(&path, "Routes").unwrap().info().styled, 0);
}

#[test]
fn heights_above_the_takeoff_point_are_put_at_the_planned_one_and_say_so() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    write(&path, &route(0, "relativeToStartPoint", &LINE), PLAN);
    for layer in ["Routes", "Waypoints"] {
        let layer = read(&path, layer).unwrap();
        assert_eq!(layer.info().crs.as_ref().unwrap().epsg, Some(4979));
        assert_near(heights(&layer, 0)[0], 598.5 + 640.5);
        let assumed = "takeoff at the planned point";
        assert_eq!(entry(&layer, 0, "assumes").unwrap(), assumed);
        assert_eq!(
            entry(&layer, 0, "height from").unwrap(),
            "the takeoff point"
        );
        let about = layer.about_mission_heights().unwrap();
        assert_eq!(about, "Assumes takeoff at the planned point");
    }
    // A route that needs no such thing says nothing of it.
    write(&path, &route(0, "WGS84", &LINE), PLAN);
    let routes = read(&path, "Routes").unwrap();
    assert_eq!(entry(&routes, 0, "assumes"), None);
    assert_eq!(routes.about_mission_heights(), None);
}

#[test]
fn heights_above_a_takeoff_point_of_unknown_height_are_told_but_are_not_taken_for_others() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("flight.kmz");
    let field = "<wpml:takeOffRefPointAGLHeight>0</wpml:takeOffRefPointAGLHeight>";
    let plan = PLAN.replace(field, "");
    write(&path, &route(0, "relativeToStartPoint", &LINE), &plan);
    let waypoints = read(&path, "Waypoints").unwrap();
    assert_eq!(waypoints.has_heights(), (false, false));
    assert_eq!(entry(&waypoints, 0, "assumes"), None);
    let about = waypoints.about_mission_heights().unwrap();
    assert!(about.starts_with("On the ground, since heights count from the takeoff point"));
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
