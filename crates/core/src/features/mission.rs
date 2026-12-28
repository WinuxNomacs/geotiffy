//! The missions of DJI's drones, which are KMZ files without a KML at their top. The package `dji-mission` reads them, and
//! their routes, waypoints, survey area and planned takeoff point become layers here.

use std::path::Path;

use dji_mission::{HeightsFrom, Interval, Mission, Plan, Route};
use geographiclib_rs::{Geodesic, InverseGeodesic};

use super::markup::{Building, Listed, Markup, Place, Ring, main_of_zip, named_layer};
use super::{Entry, Features, FileLayer, FileLook, ShapeKind, VectorInfo};
use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::feature_colours::DISTINCT;

/// As `info` names such a file.
pub(super) const FORMAT: &str = "DJI mission";

/// The column that says what the heights of the shapes take for granted.
const ASSUMES: &str = "assumes";
/// The column that says what the heights of a mission count from, which those of the shapes may not.
const FROM: &str = "height from";
const TAKEOFF_AS_PLANNED: &str = "takeoff at the planned point";

const ROUTES: &str = "Routes";

/// A layer of a mission.
struct Layer {
    name: &'static str,
    shapes: &'static str,
    /// Whether some of its corners have heights, which are above the ellipsoid.
    has_heights: bool,
    places: Vec<Place>,
}

/// The mission in a KMZ. `None` for any other file, one with a KML at its top among them, and for one that is no zip.
fn read(path: &Path, markup: Markup) -> Result<Option<Mission>> {
    if markup != Markup::Kmz || main_of_zip(path).is_ok() {
        return Ok(None);
    }
    match Mission::open(path) {
        Ok(mission) => Ok(Some(mission)),
        Err(dji_mission::Error::NotAMission) => Ok(None),
        Err(error) => Err(Error::new(error.to_string())),
    }
}

/// The layers of a mission. `None` for a file that is none.
pub(super) fn listed(path: &Path, markup: Markup) -> Result<Option<Listed>> {
    let Some(mission) = read(path, markup)? else {
        return Ok(None);
    };
    let layers = layers(&mission).into_iter().map(|layer| {
        Ok(FileLayer {
            name: layer.name.to_owned(),
            shapes: layer.shapes,
            features: Some(layer.places.len() as u64),
            crs: Some(layer.crs()?),
        })
    });
    Ok(Some((FORMAT, layers.collect::<Result<_>>()?, Vec::new())))
}

/// Reads a layer of a mission by its name, or without a name the only one. `None` for a file that is none.
pub(super) fn open(path: &Path, markup: Markup, named: Option<&str>) -> Result<Option<Features>> {
    let Some(mission) = read(path, markup)? else {
        return Ok(None);
    };
    let file_size = std::fs::metadata(path).map_or(0, |about| about.len());
    let mut layers = layers(&mission);
    let names: Vec<_> = layers.iter().map(|layer| layer.name).enumerate().collect();
    let (index, name) = named_layer(&names, named)?;
    let layer = layers.swap_remove(index);
    let crs = layer.crs()?;
    let mut building = Building::new();
    for place in layer.places {
        building.add(place)?;
    }
    let info = VectorInfo::of_markup(path, name, FORMAT, file_size, crs);
    building.finish(info).map(Some)
}

impl Layer {
    /// WGS 84, with heights above the ellipsoid where the layer has some.
    fn crs(&self) -> Result<Crs> {
        Crs::from_epsg(if self.has_heights { 4979 } else { 4326 })
    }
}

/// A number as a column has it: to the millimetre, since DJI writes the noise of single precision.
fn rounded(number: f64) -> String {
    ((number * 1000.0).round() / 1000.0).to_string()
}

/// What is added to the heights of a route so that they count from what the engine knows, the ellipsoid or the ground, and
/// whether that takes for granted where the drone takes off. `None` when nobody can tell.
fn added(mission: &Mission, route: &Route) -> Option<(f64, bool)> {
    match route.heights {
        HeightsFrom::Ellipsoid | HeightsFrom::Ground => Some((0.0, false)),
        HeightsFrom::Takeoff => Some((mission.takeoff?.height?, true)),
        _ => None,
    }
}

/// A corner of a route with its height, when it can be told.
fn corner(added: Option<(f64, bool)>, place: (f64, f64), height: Option<f64>) -> (f64, f64, f64) {
    let height = height.zip(added).map(|(height, (added, _))| height + added);
    (place.0, place.1, height.unwrap_or(f64::NAN))
}

/// The look of what belongs to a route, so that those that lie over each other are told apart. One alone looks as its layer.
fn look(mission: &Mission, index: usize) -> Option<FileLook> {
    let [red, green, blue] = DISTINCT[index % DISTINCT.len()];
    let colour = Some([red, green, blue, 255]);
    (mission.routes.len() > 1).then(|| FileLook {
        line: colour,
        icon: colour,
        ..FileLook::default()
    })
}

/// The layer of a file whose lines are flown: that of the routes of a mission. `None` for any other file.
pub fn layer_of_routes(path: &Path) -> Result<Option<&'static str>> {
    let Some(markup) = Markup::of(path) else {
        return Ok(None);
    };
    Ok(read(path, markup)?.map(|_| ROUTES))
}

impl Features {
    /// Whether they are a layer of a mission of a drone.
    pub fn is_mission(&self) -> bool {
        self.info.format == FORMAT
    }

    /// What to know of the heights of a mission's layer before trusting where they show it. `None` when they are as the file
    /// has them.
    pub fn about_mission_heights(&self) -> Option<&'static str> {
        if !self.is_mission() {
            return None;
        }
        let has = |column: &str, text: &str| {
            let columns = &self.info.columns;
            let column = columns.iter().position(|it| it.name == column)?;
            (0..self.len())
                .any(|it| matches!(self.entry(it, column), Some(Entry::Text(found)) if found == text))
                .then_some(())
        };
        if has(ASSUMES, TAKEOFF_AS_PLANNED).is_some() {
            return Some("Assumes takeoff at the planned point");
        }
        if has(FROM, &HeightsFrom::Takeoff.to_string()).is_some() {
            return Some(
                "On the ground, since heights count from the takeoff point and the file does not say how high that lies",
            );
        }
        None
    }
}

/// How long a route is, in metres on the ellipsoid, without its climbs.
fn length(route: &Route) -> f64 {
    let ellipsoid = Geodesic::wgs84();
    let pairs = route.waypoints.windows(2);
    pairs
        .map(|pair| -> f64 {
            let [from, to] = [pair[0], pair[1]];
            ellipsoid.inverse(from.latitude, from.longitude, to.latitude, to.longitude)
        })
        .sum()
}

fn layers(mission: &Mission) -> Vec<Layer> {
    let above_ellipsoid = |route: &Route| {
        let has_some = route.waypoints.iter().any(|it| it.height.is_some());
        let is_known = added(mission, route).is_some() && route.heights != HeightsFrom::Ground;
        is_known && has_some
    };
    let has_heights = mission.routes.iter().any(above_ellipsoid);
    // From the bottom of the map up: a filled area over the routes would hide them.
    let mut layers = Vec::from_iter(mission.plan.as_ref().and_then(survey_area));
    layers.extend([
        Layer {
            name: ROUTES,
            shapes: "lines",
            has_heights,
            places: routes(mission),
        },
        Layer {
            name: "Waypoints",
            shapes: "points",
            has_heights,
            places: waypoints(mission),
        },
    ]);
    layers.extend(mission.takeoff.map(|takeoff| {
        let mut place = Place::default();
        let height = takeoff.height.unwrap_or(f64::NAN);
        let at = (takeoff.longitude, takeoff.latitude, height);
        place.shapes.push((ShapeKind::Points, vec![vec![at]]));
        place.value("name", "Planned takeoff point");
        if let Some(height) = takeoff.height {
            place.value("height", &rounded(height));
            place.value(FROM, &HeightsFrom::Ellipsoid.to_string());
        }
        Layer {
            name: "Takeoff point",
            shapes: "points",
            has_heights: takeoff.height.is_some(),
            places: vec![place],
        }
    }));
    layers
}

fn route_name(index: usize, route: &Route) -> String {
    let number = route.number.map_or(index as u64, u64::from);
    format!("Route {}", number + 1)
}

fn routes(mission: &Mission) -> Vec<Place> {
    let drone = mission.drone.map(|drone| match drone.name() {
        Some(name) => name.to_owned(),
        None => format!("number {}", drone.number),
    });
    let places = mission.routes.iter().enumerate().map(|(index, route)| {
        let mut place = Place {
            look: look(mission, index),
            ..Place::default()
        };
        let added = added(mission, route);
        let corners: Ring = (route.waypoints.iter())
            .map(|it| corner(added, (it.longitude, it.latitude), it.height))
            .collect();
        // One place alone is no line: its waypoint shows it.
        if corners.len() > 1 {
            place.shapes.push((ShapeKind::Line, vec![corners]));
            place
                .above_ground
                .push(route.heights == HeightsFrom::Ground);
        }
        place.value("name", &route_name(index, route));
        place.value("waypoints", &route.waypoints.len().to_string());
        place.value("length", &rounded(length(route)));
        let heights = route.waypoints.iter().filter_map(|it| it.height);
        let range = heights.fold(None, |range: Option<(f64, f64)>, height| {
            let (low, high) = range.unwrap_or((height, height));
            Some((low.min(height), high.max(height)))
        });
        if let Some((low, high)) = range {
            place.value("lowest height", &rounded(low));
            place.value("highest height", &rounded(high));
        }
        place.value(FROM, &route.heights.to_string());
        if range.is_some() && added.is_some_and(|it| it.1) {
            place.value(ASSUMES, TAKEOFF_AS_PLANNED);
        }
        if let Some(speed) = route.speed {
            place.value("speed", &rounded(speed));
        }
        let photos: Vec<String> = (route.photos.iter())
            .map(|interval| match interval {
                Interval::Metres(metres) => format!("every {} m", rounded(*metres)),
                Interval::Seconds(seconds) => format!("every {} s", rounded(*seconds)),
            })
            .collect();
        place.value("photos", &photos.join(", "));
        place.value("drone", drone.as_deref().unwrap_or_default());
        place
    });
    places.collect()
}

fn waypoints(mission: &Mission) -> Vec<Place> {
    let mut places = Vec::new();
    for (index, route) in mission.routes.iter().enumerate() {
        let name = route_name(index, route);
        let added = added(mission, route);
        for (order, waypoint) in route.waypoints.iter().enumerate() {
            let mut place = Place {
                look: look(mission, index),
                ..Place::default()
            };
            let at = (waypoint.longitude, waypoint.latitude);
            let corner = corner(added, at, waypoint.height);
            place.shapes.push((ShapeKind::Points, vec![vec![corner]]));
            place
                .above_ground
                .push(route.heights == HeightsFrom::Ground);
            place.value("route", &name);
            let number = waypoint.number.map_or(order as u64, u64::from);
            place.value("number", &(number + 1).to_string());
            if let Some(height) = waypoint.height {
                place.value("height", &rounded(height));
            }
            place.value(FROM, &route.heights.to_string());
            if waypoint.height.is_some() && added.is_some_and(|it| it.1) {
                place.value(ASSUMES, TAKEOFF_AS_PLANNED);
            }
            if let Some(speed) = waypoint.speed {
                place.value("speed", &rounded(speed));
            }
            places.push(place);
        }
    }
    places
}

/// What was surveyed: an area, or the line that a strip follows. `None` for a mission of single waypoints.
fn survey_area(plan: &Plan) -> Option<Layer> {
    let ring = |corners: &[(f64, f64)]| -> Ring {
        corners.iter().map(|&(x, y)| (x, y, f64::NAN)).collect()
    };
    let (shapes, kind, corners) = match (plan.area.len(), plan.line.len()) {
        (3.., _) => ("polygons", ShapeKind::Polygon, ring(&plan.area)),
        (_, 2..) => ("lines", ShapeKind::Line, ring(&plan.line)),
        _ => return None,
    };
    let mut place = Place::default();
    place.shapes.push((kind, vec![corners]));
    place.value("name", "Survey area");
    place.value("kind", &plan.kind);
    if let Some(percent) = plan.overlap_along {
        place.value("overlap along", &rounded(percent));
    }
    if let Some(percent) = plan.overlap_across {
        place.value("overlap across", &rounded(percent));
    }
    Some(Layer {
        name: "Survey area",
        shapes,
        has_heights: false,
        places: vec![place],
    })
}
