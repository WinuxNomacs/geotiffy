//! Reads the two texts of a mission. Elements are known by their names without the namespace, which has a version in it and is
//! another one in missions of DJI Fly.

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

use crate::{
    Camera, Drone, Error, HeightsFrom, Interval, Mission, Plan, Result, Route, Takeoff, Waypoint,
};

/// How deep elements may be nested. DJI nests ten.
const MOST_DEPTH: usize = 64;
/// Settings for photos of one route: more are not told apart.
const MOST_INTERVALS: usize = 16;

/// The names of the elements that a text is in, the innermost last.
type Path = Vec<String>;

/// Goes through the elements of a text: `start` hears of each that begins, and `end` of each that ends, with its text.
fn walk<T>(
    what: &str,
    bytes: &[u8],
    state: &mut T,
    start: impl Fn(&mut T, &Path),
    end: impl Fn(&mut T, &Path, &str) -> Result<()>,
) -> Result<()> {
    let wrong =
        |why: &dyn std::fmt::Display| Error::Damaged(format!("{what} in it is damaged: {why}"));
    let text = std::str::from_utf8(bytes).map_err(|_| wrong(&"it is not text in UTF-8"))?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut path = Path::new();
    let mut inside = String::new();
    loop {
        match reader.read_event().map_err(|error| wrong(&error))? {
            Event::Start(element) => {
                if path.len() >= MOST_DEPTH {
                    return Err(wrong(&"its elements are nested too deep"));
                }
                path.push(String::from_utf8_lossy(element.local_name().as_ref()).into_owned());
                inside.clear();
                start(state, &path);
            }
            Event::Text(part) => {
                inside.push_str(
                    &part
                        .xml_content(XmlVersion::Implicit1_0)
                        .map_err(|error| wrong(&error))?,
                );
            }
            Event::CData(part) => {
                inside.push_str(
                    &part
                        .xml_content(XmlVersion::Implicit1_0)
                        .map_err(|error| wrong(&error))?,
                );
            }
            Event::GeneralRef(part) => {
                let letter = part.resolve_char_ref().map_err(|error| wrong(&error))?;
                let name = part.decode().map_err(|error| wrong(&error))?;
                match (letter, resolve_predefined_entity(&name)) {
                    (Some(letter), _) => inside.push(letter),
                    (None, Some(letters)) => inside.push_str(letters),
                    (None, None) => return Err(wrong(&"it has an entity that is not known")),
                }
            }
            Event::End(_) => {
                end(state, &path, inside.trim())?;
                path.pop();
                inside.clear();
            }
            Event::DocType(_) => {
                return Err(wrong(&"it has a document type, which no mission has"));
            }
            Event::Eof if path.is_empty() => return Ok(()),
            Event::Eof => return Err(wrong(&"it is cut short")),
            _ => {}
        }
    }
}

fn number(text: &str) -> Option<f64> {
    text.parse().ok().filter(|number: &f64| number.is_finite())
}

/// A number above zero, as speeds, lengths and times are. DJI writes 0 or -1 where it has none.
fn positive(text: &str) -> Option<f64> {
    number(text).filter(|number| *number > 0.0)
}

fn is_place(longitude: f64, latitude: f64) -> bool {
    longitude.abs() <= 180.0 && latitude.abs() <= 90.0
}

/// The corners of `coordinates`: a longitude and a latitude, and what may follow, between commas.
fn corners(text: &str) -> Option<Vec<(f64, f64)>> {
    let corner = |text: &str| {
        let mut numbers = text.split(',').map(number);
        let (longitude, latitude) = (numbers.next()??, numbers.next()??);
        is_place(longitude, latitude).then_some((longitude, latitude))
    };
    text.split_whitespace().map(corner).collect()
}

/// What both texts say of the drone and where it takes off.
#[derive(Default)]
struct Config {
    drone: Option<u32>,
    variant: Option<u32>,
    camera: Option<u32>,
    takeoff: Option<Takeoff>,
    has_ground: bool,
}

impl Config {
    fn end(&mut self, name: &str, text: &str) {
        match name {
            "droneEnumValue" => self.drone = text.parse().ok(),
            "droneSubEnumValue" => self.variant = text.parse().ok(),
            "payloadEnumValue" => self.camera = self.camera.or(text.parse().ok()),
            "takeOffRefPointAGLHeight" => self.has_ground = number(text).is_some(),
            "takeOffRefPoint" => {
                // The latitude comes first here, and only here.
                let mut numbers = text.split(',').map(|part| number(part.trim()));
                if let (Some(Some(latitude)), Some(Some(longitude))) =
                    (numbers.next(), numbers.next())
                    && is_place(longitude, latitude)
                {
                    self.takeoff = Some(Takeoff {
                        longitude,
                        latitude,
                        height: numbers.next().flatten(),
                    });
                }
            }
            _ => {}
        }
    }

    fn takeoff(&self) -> Option<Takeoff> {
        self.takeoff.map(|takeoff| Takeoff {
            height: takeoff.height.filter(|_| self.has_ground),
            ..takeoff
        })
    }
}

/// A group of actions, and what sets it off.
#[derive(Default)]
struct Actions {
    trigger: String,
    every: Option<f64>,
    shortest: Option<f64>,
    takes_photos: bool,
    is_time_lapse: bool,
}

impl Actions {
    fn interval(&self) -> Option<Interval> {
        match self.trigger.as_str() {
            _ if self.is_time_lapse => self.shortest.map(Interval::Seconds),
            "multipleDistance" if self.takes_photos => self.every.map(Interval::Metres),
            "multipleTiming" if self.takes_photos => self.every.map(Interval::Seconds),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Routes {
    config: Config,
    routes: Vec<Route>,
    place: Option<(f64, f64)>,
    /// The waypoint being read, whose place is not known yet.
    waypoint: Option<(Option<u32>, Option<f64>, Option<f64>)>,
    actions: Actions,
}

fn routes_start(state: &mut Routes, path: &Path) {
    match path.last().map(String::as_str) {
        Some("Folder") => state.routes.push(Route {
            number: None,
            heights: HeightsFrom::Unknown(String::new()),
            speed: None,
            stated_length: None,
            stated_duration: None,
            photos: Vec::new(),
            waypoints: Vec::new(),
        }),
        Some("Placemark") => {
            state.waypoint = Some((None, None, None));
            state.place = None;
        }
        Some("actionGroup") => state.actions = Actions::default(),
        _ => {}
    }
}

fn routes_end(state: &mut Routes, path: &Path, text: &str) -> Result<()> {
    let name = path.last().map_or("", String::as_str);
    let parent = path.iter().rev().nth(1).map_or("", String::as_str);
    let Some(route) = state.routes.last_mut() else {
        state.config.end(name, text);
        return Ok(());
    };
    match (parent, name) {
        ("Folder", "waylineId") => route.number = text.parse().ok(),
        ("Folder", "executeHeightMode") => {
            route.heights = match text {
                "WGS84" => HeightsFrom::Ellipsoid,
                "relativeToStartPoint" => HeightsFrom::Takeoff,
                "realTimeFollowSurface" => HeightsFrom::Ground,
                other => HeightsFrom::Unknown(other.chars().take(100).collect()),
            }
        }
        ("Folder", "autoFlightSpeed") => route.speed = positive(text),
        ("Folder", "distance") => route.stated_length = positive(text),
        ("Folder", "duration") => route.stated_duration = positive(text),
        ("Point", "coordinates") => {
            state.place = corners(text).and_then(|corners| corners.first().copied());
        }
        ("Placemark", "index") => {
            if let Some(waypoint) = &mut state.waypoint {
                waypoint.0 = text.parse().ok();
            }
        }
        ("Placemark", "executeHeight") => {
            if let Some(waypoint) = &mut state.waypoint {
                waypoint.1 = number(text);
            }
        }
        ("Placemark", "waypointSpeed") => {
            if let Some(waypoint) = &mut state.waypoint {
                waypoint.2 = positive(text);
            }
        }
        (_, "actionTriggerType") => state.actions.trigger = text.chars().take(100).collect(),
        (_, "actionTriggerParam") => state.actions.every = positive(text),
        (_, "minShootInterval") => state.actions.shortest = positive(text),
        (_, "actionActuatorFunc") => match text {
            "takePhoto" | "startContinuousShooting" => state.actions.takes_photos = true,
            "startTimeLapse" => state.actions.is_time_lapse = true,
            _ => {}
        },
        (_, "actionGroup") => {
            if let Some(interval) = state.actions.interval()
                && !route.photos.contains(&interval)
                && route.photos.len() < MOST_INTERVALS
            {
                route.photos.push(interval);
            }
        }
        (_, "Placemark") => {
            let (number, height, speed) = state.waypoint.take().unwrap_or_default();
            // A route without one of its places would be another route.
            let (longitude, latitude) = state.place.take().ok_or_else(|| {
                Error::Damaged(format!(
                    "waypoint {} of route {} has no place that can be read",
                    route.waypoints.len() + 1,
                    state_number(route),
                ))
            })?;
            route.waypoints.push(Waypoint {
                number,
                longitude,
                latitude,
                height,
                speed,
            });
        }
        _ => {}
    }
    Ok(())
}

fn state_number(route: &Route) -> u32 {
    route.number.unwrap_or(0).saturating_add(1)
}

#[derive(Default)]
struct Planned {
    config: Config,
    plan: Option<Plan>,
}

fn plan_start(state: &mut Planned, path: &Path) {
    if path.last().is_some_and(|name| name == "Folder") && state.plan.is_none() {
        state.plan = Some(Plan::default());
    }
}

fn plan_end(state: &mut Planned, path: &Path, text: &str) -> Result<()> {
    let name = path.last().map_or("", String::as_str);
    let is_in = |wanted: &str| path.iter().any(|name| name == wanted);
    let Some(plan) = &mut state.plan else {
        state.config.end(name, text);
        return Ok(());
    };
    match name {
        "templateType" => plan.kind = text.chars().take(100).collect(),
        "coordinates" if is_in("outerBoundaryIs") && plan.area.is_empty() => {
            plan.area = corners(text)
                .ok_or_else(|| Error::Damaged("the area to survey cannot be read".to_owned()))?;
        }
        "coordinates" if is_in("LineString") && plan.line.is_empty() => {
            plan.line = corners(text)
                .ok_or_else(|| Error::Damaged("the line to follow cannot be read".to_owned()))?;
        }
        "orthoCameraOverlapH" => plan.overlap_along = positive(text),
        "orthoCameraOverlapW" => plan.overlap_across = positive(text),
        _ => {}
    }
    Ok(())
}

/// The mission of the two texts.
pub(crate) fn mission(routes: &[u8], plan: Option<&[u8]>) -> Result<Mission> {
    let mut flown = Routes::default();
    walk(crate::ROUTES, routes, &mut flown, routes_start, routes_end)?;
    let mut planned = Planned::default();
    if let Some(plan) = plan {
        walk(crate::PLAN, plan, &mut planned, plan_start, plan_end)?;
    }
    if flown.routes.iter().all(|route| route.waypoints.is_empty()) {
        return Err(Error::Damaged("the mission has no waypoints".to_owned()));
    }
    let (first, second) = (&flown.config, &planned.config);
    let from = if first.drone.is_some() { first } else { second };
    Ok(Mission {
        drone: from.drone.map(|number| Drone {
            number,
            variant: from.variant.unwrap_or(0),
        }),
        camera: first
            .camera
            .or(second.camera)
            .map(|number| Camera { number }),
        takeoff: second.takeoff().or(first.takeoff()),
        plan: planned.plan,
        routes: flown.routes,
    })
}
