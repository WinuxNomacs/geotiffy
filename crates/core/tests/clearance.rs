//! How far the routes of a mission, and other lines with heights, are above a surface.

use std::ops::ControlFlow;
use std::path::Path;

use geotiffy_core::{
    AboveSurface, Clearance, ClearanceProblem, Crs, Features, HeightsFrom, HeightsProblem,
    ModelFolder, PlacedRaster, Raster, geoid_height,
};

use crate::missions::{PLAN, read, route, write, write_surface};

/// The clearance of a layer over a surface, on a map of this system or on that of the surface.
fn clearance(
    lines: &Features,
    surface: &Path,
    said: Option<HeightsFrom>,
    map: Option<u32>,
) -> Result<Clearance, ClearanceProblem> {
    let raster = Raster::open(surface).unwrap();
    let map = match map {
        Some(code) => Some(Crs::from_epsg(code).unwrap()),
        None => raster.info().crs.clone(),
    };
    let raster = PlacedRaster::new(raster, map.as_ref()).unwrap();
    raster.clearance(
        &AboveSurface {
            band: 1,
            map: map.as_ref(),
            lines,
            lines_crs: None,
            said,
            models: &ModelFolder::default(),
        },
        &mut |_| ControlFlow::Continue(()),
    )
}

/// A route of 20 half pixels to the east, which climbs from 650 to 660.
const CLIMB: [(f64, f64, f64); 2] = [(11.50022, 47.25055, 650.0), (11.5012, 47.25055, 660.0)];

fn routes(folder: &Path, mode: &str, waypoints: &[(f64, f64, f64)]) -> Features {
    let path = folder.join("flight.kmz");
    write(&path, &route(0, mode, waypoints), PLAN);
    read(&path, "Routes").unwrap()
}

/// Flat at 600, with a wall of 630 one pixel wide, from 11.5007 to 11.5008.
fn wall(column: usize, _: usize) -> f32 {
    if column == 17 { 630.0 } else { 600.0 }
}

fn assert_near(found: f64, expected: f64, within: f64) {
    assert!(
        (found - expected).abs() <= within,
        "{found}, not {expected}"
    );
}

#[test]
fn the_lowest_clearance_is_found_between_waypoints_with_its_place() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("wall.tif");
    write_surface(&surface, "EPSG:4979", "", wall);
    let routes = routes(folder.path(), "WGS84", &CLIMB);
    let found = clearance(&routes, &surface, None, None).unwrap();
    assert!(found.in_metres && found.notes.is_empty(), "{found:?}");
    let [route] = &found.routes[..] else {
        panic!("{found:?}");
    };
    // The first place over the wall is halfway, where the route is at 655. At its ends it is 50 and 60 above the ground.
    let lowest = route.lowest.unwrap();
    assert_eq!(&*route.name, "Route 1");
    assert_near(lowest.clearance, 25.0, 1e-6);
    assert_near(lowest.height, 655.0, 1e-6);
    assert_near(lowest.ground, 630.0, 1e-6);
    assert_near(lowest.place.0, 11.50071, 1e-9);
    assert_near(lowest.place.1, 47.25055, 1e-9);
    assert_near(lowest.along, route.length / 2.0, 1e-6);
    // 0.00098 degrees at this latitude, of which 0.001 are 75.7 m.
    assert_near(route.length, 74.186, 0.01);
    assert_eq!((route.without_ground, route.without_height), (0.0, 0.0));
}

#[test]
fn a_map_of_another_system_gives_the_same_clearance() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("wall.tif");
    write_surface(&surface, "EPSG:4979", "", wall);
    let routes = routes(folder.path(), "WGS84", &CLIMB);
    let found = clearance(&routes, &surface, None, Some(32632)).unwrap();
    let lowest = found.routes[0].lowest.unwrap();
    // It is looked at every half pixel, over which the route climbs half a metre.
    assert_near(lowest.clearance, 25.0, 0.5);
    let place = [lowest.place];
    let (utm, degrees) = (
        Crs::from_epsg(32632).unwrap(),
        Crs::from_epsg(4326).unwrap(),
    );
    let place = geotiffy_core::convert_points(&utm, &degrees, &place).unwrap()[0].unwrap();
    assert_near(place.0, 11.50071, 0.00005);
    assert_near(place.1, 47.25055, 1e-6);
}

#[test]
fn a_route_below_the_ground_has_a_clearance_below_zero() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("wall.tif");
    write_surface(&surface, "EPSG:4979", "", |column, row| {
        wall(column, row) + 40.0
    });
    let routes = routes(folder.path(), "WGS84", &CLIMB);
    let found = clearance(&routes, &surface, None, None).unwrap();
    assert_near(found.routes[0].lowest.unwrap().clearance, -15.0, 1e-6);
}

#[test]
fn what_lies_beside_the_surface_or_over_pixels_without_data_is_told_and_not_checked() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("half.tif");
    // Nothing from 11.501 on. The surface ends at 11.503.
    write_surface(&surface, "EPSG:4979", "", |column, _| {
        if column < 20 { 600.0 } else { -9999.0 }
    });
    let waypoints = [
        (11.5, 47.25055, 650.0),
        (11.502, 47.25055, 650.0),
        (11.504, 47.25055, 610.0),
        (11.504, 47.26, 610.0),
    ];
    let routes = routes(folder.path(), "WGS84", &waypoints);
    let found = clearance(&routes, &surface, None, None).unwrap();
    let route = &found.routes[0];
    assert_near(route.lowest.unwrap().clearance, 50.0, 1e-6);
    // All but the first 0.001 degrees, which are 75.7 m.
    assert_near(route.length - route.without_ground, 75.7, 2.0);
    assert_eq!(route.without_height, 0.0);

    let beside: Vec<_> = waypoints.map(|(x, y, height)| (x + 1.0, y, height)).into();
    let routes = self::routes(folder.path(), "WGS84", &beside);
    let found = clearance(&routes, &surface, None, None).unwrap();
    let route = &found.routes[0];
    assert_eq!(route.lowest, None);
    assert_near(route.without_ground, route.length, 1e-6);
}

#[test]
fn heights_above_the_ellipsoid_are_compared_with_a_surface_above_the_sea() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("sea.tif");
    // WGS 84 with heights above EGM2008.
    write_surface(&surface, "EPSG:4326+3855", "", wall);
    let routes = routes(folder.path(), "WGS84", &CLIMB);
    let found = clearance(&routes, &surface, None, None).unwrap();
    let sea = geoid_height(11.50071, 47.25055).unwrap();
    assert!(sea > 40.0, "{sea}");
    let lowest = found.routes[0].lowest.unwrap();
    assert_near(lowest.clearance, 25.0 - sea, 0.02);
    assert_near(lowest.height, 655.0 - sea, 0.02);
}

#[test]
fn over_a_surface_in_feet_the_clearance_is_in_metres() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("feet.tif");
    write_surface(&surface, "EPSG:4979", "ft", |column, row| {
        wall(column, row) / 0.3048
    });
    let routes = routes(folder.path(), "WGS84", &CLIMB);
    let found = clearance(&routes, &surface, None, None).unwrap();
    let lowest = found.routes[0].lowest.unwrap();
    assert_near(lowest.clearance, 25.0, 0.001);
    assert_near(lowest.ground, 630.0, 0.001);
}

#[test]
fn over_a_surface_that_does_not_say_what_it_counts_from_the_clearance_waits_for_an_answer() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("silent.tif");
    write_surface(&surface, "EPSG:4326", "", wall);
    let routes = routes(folder.path(), "WGS84", &CLIMB);
    let asked = clearance(&routes, &surface, None, None).unwrap_err();
    assert_eq!(asked, ClearanceProblem::Heights(HeightsProblem::NotSaid));
    let found = clearance(&routes, &surface, Some(HeightsFrom::Ellipsoid), None).unwrap();
    assert_near(found.routes[0].lowest.unwrap().clearance, 25.0, 1e-6);
}

#[test]
fn a_route_that_follows_the_ground_keeps_its_height_above_it() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("silent.tif");
    // Its heights are above the ground itself, so nobody has to say what the surface counts from.
    write_surface(&surface, "EPSG:4326", "", wall);
    let heights = [
        (CLIMB[0].0, CLIMB[0].1, 40.0),
        (CLIMB[1].0, CLIMB[1].1, 60.0),
    ];
    let routes = routes(folder.path(), "realTimeFollowSurface", &heights);
    let found = clearance(&routes, &surface, None, None).unwrap();
    let route = &found.routes[0];
    assert!(route.follows_ground);
    let lowest = route.lowest.unwrap();
    assert_near(lowest.clearance, 40.0, 1e-6);
    assert_near(lowest.height, 640.0, 1e-6);
    assert_eq!(lowest.along, 0.0);
}

#[test]
fn a_route_above_the_takeoff_point_says_what_it_takes_for_granted() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("wall.tif");
    write_surface(&surface, "EPSG:4979", "", wall);
    // The planned takeoff point is at 598.5.
    let heights = [
        (CLIMB[0].0, CLIMB[0].1, 51.5),
        (CLIMB[1].0, CLIMB[1].1, 61.5),
    ];
    let above_takeoff = routes(folder.path(), "relativeToStartPoint", &heights);
    let found = clearance(&above_takeoff, &surface, None, None).unwrap();
    assert_near(found.routes[0].lowest.unwrap().clearance, 25.0, 1e-6);
    assert_eq!(found.notes, ["Assumes takeoff at the planned point"]);

    // Without that point the route has no heights to check.
    let path = folder.path().join("unknown.kmz");
    write(&path, &route(0, "relativeToStartPoint", &heights), "");
    let found = clearance(&read(&path, "Routes").unwrap(), &surface, None, None).unwrap();
    let route = &found.routes[0];
    assert_eq!(route.lowest, None);
    assert_near(route.without_height, route.length, 1e-6);
    assert_eq!(found.notes.len(), 1);
}

#[test]
fn lines_of_a_kml_above_the_ground_go_straight_between_corners_that_stand_on_it() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("wall.tif");
    write_surface(&surface, "EPSG:4979", "", wall);
    let path = folder.path().join("wire.kml");
    let wire = "<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Placemark><name>Wire</name><LineString>\
         <altitudeMode>relativeToGround</altitudeMode><coordinates>11.50022,47.25055,50 11.5012,47.25055,60\
         </coordinates></LineString></Placemark></kml>";
    std::fs::write(&path, wire).unwrap();
    let mut go_on = |_: f64| ControlFlow::Continue(());
    let wire = Features::open(&path, &mut go_on).unwrap();
    let found = clearance(&wire, &surface, None, None).unwrap();
    let route = &found.routes[0];
    assert_eq!((&*route.name, route.follows_ground), ("Wire", false));
    assert_near(route.lowest.unwrap().clearance, 25.0, 1e-6);
}

#[test]
fn other_lines_wait_for_an_answer_too_when_they_name_their_heights_and_else_say_what_is_taken_for_granted()
 {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("silent.tif");
    write_surface(&surface, "EPSG:4326", "", wall);
    let mut go_on = |_: f64| ControlFlow::Continue(());
    let path = folder.path().join("wire.gpkg");
    let driver = gdal::DriverManager::get_driver_by_name("GPKG").unwrap();
    use gdal::vector::LayerAccess;
    let mut dataset = driver.create_vector_only(&path).unwrap();
    let degrees = gdal::spatial_ref::SpatialRef::from_epsg(4979).unwrap();
    {
        let layer = dataset
            .create_layer(gdal::vector::LayerOptions {
                name: "wires",
                srs: Some(&degrees),
                ty: gdal::vector::OGRwkbGeometryType::wkbLineString25D,
                options: None,
            })
            .unwrap();
        let line = "LINESTRING Z (11.50022 47.25055 650, 11.5012 47.25055 660)";
        let line = gdal::vector::Geometry::from_wkt(line).unwrap();
        let mut feature = gdal::vector::Feature::new(layer.defn()).unwrap();
        feature.set_geometry(line).unwrap();
        feature.create(&layer).unwrap();
    }
    dataset.close().unwrap();
    let named = Features::open(&path, &mut go_on).unwrap();
    let asked = clearance(&named, &surface, None, None).unwrap_err();
    assert_eq!(asked, ClearanceProblem::Heights(HeightsProblem::NotSaid));

    let path = folder.path().join("wire.kml");
    let wire = "<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Placemark><LineString><altitudeMode>absolute</altitudeMode>\
         <coordinates>11.50022,47.25055,650 11.5012,47.25055,660</coordinates></LineString></Placemark></kml>";
    std::fs::write(&path, wire).unwrap();
    let silent = Features::open(&path, &mut go_on).unwrap();
    let found = clearance(&silent, &surface, None, None).unwrap();
    assert_eq!(&*found.routes[0].name, "Line 1");
    assert_near(found.routes[0].lowest.unwrap().clearance, 25.0, 1e-6);
    assert!(found.notes[0].contains("taken as the same"), "{found:?}");
}

#[test]
fn a_layer_without_lines_and_work_that_is_stopped_are_errors_that_say_so() {
    let folder = tempfile::tempdir().unwrap();
    let surface = folder.path().join("wall.tif");
    write_surface(&surface, "EPSG:4979", "", wall);
    let path = folder.path().join("flight.kmz");
    write(&path, &route(0, "WGS84", &CLIMB), PLAN);
    let points = read(&path, "Waypoints").unwrap();
    let problem = clearance(&points, &surface, None, None).unwrap_err();
    assert_eq!(problem.to_string(), "it has no lines");

    let raster = Raster::open(&surface).unwrap();
    let map = raster.info().crs.clone();
    let asked = AboveSurface {
        band: 1,
        map: map.as_ref(),
        lines: &read(&path, "Routes").unwrap(),
        lines_crs: None,
        said: None,
        models: &ModelFolder::default(),
    };
    let raster = PlacedRaster::new(raster, map.as_ref()).unwrap();
    let stopped = raster.clearance(&asked, &mut |_| ControlFlow::Break(()));
    let Err(ClearanceProblem::Other(error)) = stopped else {
        panic!("{stopped:?}");
    };
    assert!(error.is_cancelled());
}
