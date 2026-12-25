//! Places on the map kept under a name, to go back to.

use crate::crs::convert_points;
use crate::error::{Error, Result};
use crate::scene::Camera;
use crate::{Area, Crs};

/// A place that a view showed, kept under a name.
#[derive(Debug, Clone, PartialEq)]
pub struct Bookmark {
    pub name: String,
    /// What the view showed, in [`Bookmark::crs`].
    pub area: Area,
    /// The coordinate system of the map when it was kept. `None` for a map without one.
    pub crs: Option<Crs>,
    /// The camera of a view in 3D, its target in [`Bookmark::crs`].
    pub camera: Option<Camera>,
}

/// The points of each edge that are converted, the corners among them: enough for the bounds of a rectangle that curves in
/// another system.
const ALONG: usize = 8;

impl Bookmark {
    /// The rectangle in the coordinate system of a map: its edges converted at several points each, and their bounds. A
    /// bookmark or a map without a coordinate system takes the numbers as they are.
    pub fn area_in(&self, map: Option<&Crs>) -> Result<Area> {
        let (Some(from), Some(to)) = (&self.crs, map) else {
            return Ok(self.area);
        };
        let Area {
            west,
            south,
            east,
            north,
        } = self.area;
        let between =
            |from: f64, to: f64, step: usize| from + (to - from) * step as f64 / ALONG as f64;
        let edges = (0..=ALONG).flat_map(|step| {
            let (x, y) = (between(west, east, step), between(south, north, step));
            [(x, south), (x, north), (west, y), (east, y)]
        });
        let points: Vec<(f64, f64)> = edges.collect();
        let placed = convert_points(from, to, &points)?;
        (placed.into_iter().flatten())
            .map(|(x, y)| Area {
                west: x,
                south: y,
                east: x,
                north: y,
            })
            .reduce(|all, point| all.with(&point))
            .filter(|all| all.width() > 0.0 && all.height() > 0.0)
            .ok_or_else(|| self.outside())
    }

    /// The camera in the coordinate system of a map: its target converted, the rest as it was.
    pub fn camera_in(&self, map: Option<&Crs>) -> Result<Option<Camera>> {
        let Some(camera) = self.camera else {
            return Ok(None);
        };
        let (Some(from), Some(to)) = (&self.crs, map) else {
            return Ok(Some(camera));
        };
        let [target] = convert_points(from, to, &[camera.target])?[..] else {
            return Err(self.outside());
        };
        let target = target.ok_or_else(|| self.outside())?;
        Ok(Some(Camera { target, ..camera }))
    }

    fn outside(&self) -> Error {
        Error::new(format!(
            "the bookmark {} lies where the coordinate system of the map does not reach",
            self.name
        ))
    }
}
