#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

use std::fmt;
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

mod drones;
mod reading;
mod zip;

/// Where DJI keeps what the drone flies.
const ROUTES: &str = "wpmz/waylines.wpml";
/// Where DJI keeps what the routes were made from.
const PLAN: &str = "wpmz/template.kml";
/// The most that either of them may unpack to. A mission of 679 waypoints takes 1 MB.
const MOST_TEXT: u64 = 128 * 1024 * 1024;

/// Why a mission could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The file is no zip, or a zip without the routes of a mission.
    NotAMission,
    /// It is a mission, or the file cannot be read, and this is what is wrong.
    Damaged(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotAMission => write!(f, "it is not a mission of DJI: it holds no {ROUTES}"),
            Error::Damaged(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// A mission: what the drone flies, and what that was made from.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct Mission {
    /// In the order they are flown. An oblique survey has five.
    pub routes: Vec<Route>,
    pub drone: Option<Drone>,
    pub camera: Option<Camera>,
    /// The planned takeoff point, which is only for reference.
    pub takeoff: Option<Takeoff>,
    /// What was surveyed or followed, when the file says so. A mission of single waypoints has none.
    pub plan: Option<Plan>,
}

/// The drone that a mission was made for, by DJI's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drone {
    pub number: u32,
    pub variant: u32,
}

/// The camera or other payload that a mission was made for, by DJI's number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Camera {
    pub number: u32,
}

/// What heights count from.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HeightsFrom {
    /// The ellipsoid WGS 84, not the sea.
    Ellipsoid,
    /// The place where the drone really takes off, wherever that was planned.
    Takeoff,
    /// The ground under the drone, which it measures while it flies.
    Ground,
    /// Something this package does not know, by DJI's name for it. Empty when the file does not say.
    Unknown(String),
}

impl fmt::Display for HeightsFrom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HeightsFrom::Ellipsoid => f.write_str("the ellipsoid"),
            HeightsFrom::Takeoff => f.write_str("the takeoff point"),
            HeightsFrom::Ground => f.write_str("the ground"),
            HeightsFrom::Unknown(name) if name.is_empty() => f.write_str("not said"),
            HeightsFrom::Unknown(name) => write!(f, "unknown: {}", name.escape_debug()),
        }
    }
}

/// A route, flown in one go.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Route {
    /// DJI's number for it, from 0.
    pub number: Option<u32>,
    pub heights: HeightsFrom,
    /// In metres per second.
    pub speed: Option<f64>,
    /// How long it is in metres, as the app that wrote the file worked it out.
    pub stated_length: Option<f64>,
    /// How long it takes in seconds, as the app that wrote the file worked it out.
    pub stated_duration: Option<f64>,
    /// How often photos are taken on the way, each setting once. The file does not list the places.
    pub photos: Vec<Interval>,
    pub waypoints: Vec<Waypoint>,
}

/// How often photos are taken.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Interval {
    Metres(f64),
    Seconds(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Waypoint {
    /// DJI's number for it, from 0.
    pub number: Option<u32>,
    /// In degrees, of WGS 84.
    pub longitude: f64,
    pub latitude: f64,
    /// In metres, from what [`Route::heights`] says.
    pub height: Option<f64>,
    /// In metres per second.
    pub speed: Option<f64>,
}

/// The planned takeoff point.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Takeoff {
    pub longitude: f64,
    pub latitude: f64,
    /// In metres above the ellipsoid. `None` as well where the file has a number but not the field that comes with a real one
    /// (`takeOffRefPointAGLHeight`): such numbers were found to be 0 or a few metres where the ground lies at 200.
    pub height: Option<f64>,
}

/// What the routes were made from.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct Plan {
    /// DJI's name for the kind of mission, such as `mapping2d`, `mapping3d`, `mappingStrip` or `waypoint`.
    pub kind: String,
    /// The outline of the area to survey, as longitudes and latitudes, or that of the first of several.
    pub area: Vec<(f64, f64)>,
    /// The line to follow, for a strip.
    pub line: Vec<(f64, f64)>,
    /// How much photos cover of the one before along a line, in percent.
    pub overlap_along: Option<f64>,
    /// How much photos cover of those of the line beside, in percent.
    pub overlap_across: Option<f64>,
}

impl Mission {
    /// Reads the mission in a KMZ file.
    pub fn open(path: impl AsRef<Path>) -> Result<Mission> {
        let file = File::open(path).map_err(|error| Error::Damaged(error.to_string()))?;
        Mission::read(BufReader::new(file))
    }

    /// Reads the mission in the bytes of a KMZ file.
    pub fn read(kmz: impl Read + Seek) -> Result<Mission> {
        let mut zip = zip::Zip::open(kmz)?;
        let routes = zip.read(ROUTES, MOST_TEXT)?.ok_or(Error::NotAMission)?;
        let plan = zip.read(PLAN, MOST_TEXT)?;
        reading::mission(&routes, plan.as_deref())
    }
}

impl Drone {
    /// Its name, such as `Matrice 4T`. `None` for a number that is not known, or that several drones share.
    pub fn name(self) -> Option<&'static str> {
        drones::drone(self.number, self.variant)
    }
}

impl Camera {
    /// Its name, such as `Zenmuse H20T`, or that of the drone it is part of. `None` for a number that is not known.
    pub fn name(self) -> Option<&'static str> {
        drones::camera(self.number)
    }
}
