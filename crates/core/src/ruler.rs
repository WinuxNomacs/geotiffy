use gdal::spatial_ref::SpatialRef;
use gdal::vector::{Geometry, OGRwkbGeometryType};
use geographiclib_rs::{Geodesic, InverseGeodesic};

use crate::crs::{Conversion, Crs};
use crate::engine;
use crate::error::Result;

/// Measures on a map. With a coordinate system it measures on the ellipsoid of the earth, so that the result does not
/// depend on how the map is bent.
pub struct Ruler {
    map: Option<SpatialRef>,
    to_degrees: Option<ToDegrees>,
}

enum ToDegrees {
    /// The map is in longitude and latitude itself.
    Same,
    Convert(Conversion),
}

/// A length or an area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
    pub value: f64,
    /// Metres, or square metres. If not, it is in the units of the map, which has no known place on the earth.
    pub in_metres: bool,
}

/// Points of a window to the metre. Screens differ: this is what map programs agree on, 96 points to an inch.
pub const POINTS_PER_METRE: f64 = 96.0 / 0.0254;

/// Points of paper to the metre: 72 to an inch.
pub const PAPER_POINTS_PER_METRE: f64 = 72.0 / 0.0254;

/// A direction, in degrees clockwise from north, from 0 up to 360.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bearing {
    pub degrees: f64,
    /// From true north, on the ellipsoid of WGS 84. If not, from the top of a map that has no known place on the earth.
    pub from_true_north: bool,
}

impl Bearing {
    /// The nearest of the eight directions of the compass, such as "north-east".
    pub fn compass(&self) -> &'static str {
        compass(self.degrees)
    }
}

impl Ruler {
    pub fn new(map: Option<&Crs>) -> Result<Self> {
        engine::start();
        let Some(map) = map else {
            return Ok(Ruler {
                map: None,
                to_degrees: None,
            });
        };
        let reference = map.reference()?;
        // SAFETY: the handle outlives the call. What it returns is ours to destroy, or null.
        let is_on_earth = unsafe {
            let geographic = gdal_sys::OSRCloneGeogCS(reference.to_c_hsrs());
            if !geographic.is_null() {
                gdal_sys::OSRDestroySpatialReference(geographic);
            }
            !geographic.is_null()
        };
        let to_degrees = Conversion::between(map, &Crs::from_epsg(4326)?)
            .ok()
            .map(|conversion| conversion.map_or(ToDegrees::Same, ToDegrees::Convert));
        Ok(Ruler {
            map: is_on_earth.then_some(reference),
            to_degrees: is_on_earth.then_some(to_degrees).flatten(),
        })
    }

    /// Longitude and latitude in WGS 84, in degrees. `None` when the place has none.
    pub fn longitude_latitude(&self, place: (f64, f64)) -> Option<(f64, f64)> {
        let mut place = [place];
        if let ToDegrees::Convert(conversion) = self.to_degrees.as_ref()? {
            conversion.convert(&mut place);
        }
        let [(longitude, latitude)] = place;
        (longitude.abs() <= 180.0 && latitude.abs() <= 90.0).then_some((longitude, latitude))
    }

    /// The length of a line through these places. `None` when one of them is nowhere on the earth.
    pub fn length(&self, places: &[(f64, f64)]) -> Option<Measure> {
        let Some(map) = &self.map else {
            let length = places
                .windows(2)
                .map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1))
                .sum();
            return in_map_units(length);
        };
        if places.len() < 2 {
            return in_metres(0.0);
        }
        let line = line(map, places.iter().copied())?;
        // SAFETY: the line outlives the call.
        in_metres(unsafe { gdal_sys::OGR_G_GeodesicLength(line.c_geometry()) })
    }

    /// How many times smaller than the earth a map is, at a place where a point of the window is this long in units of
    /// the map: by the length on the ellipsoid of 100 points across. `None` without a known place on the earth.
    pub fn scale(&self, place: (f64, f64), units_per_point: f64) -> Option<f64> {
        const HALF: f64 = 50.0;
        let (x, y) = place;
        let ends = [
            (x - HALF * units_per_point, y),
            (x + HALF * units_per_point, y),
        ];
        let length = self.length(&ends).filter(|length| length.in_metres)?;
        (length.value > 0.0).then(|| length.value / (2.0 * HALF) * POINTS_PER_METRE)
    }

    /// Which way the shortest line from one place to another sets off. `None` when they are the same place, or one of
    /// them is nowhere on the earth.
    pub fn bearing(&self, from: (f64, f64), to: (f64, f64)) -> Option<Bearing> {
        if from == to {
            return None;
        }
        let degrees = match &self.map {
            None => (to.0 - from.0).atan2(to.1 - from.1).to_degrees(),
            Some(_) => {
                let (from, to) = (self.longitude_latitude(from)?, self.longitude_latitude(to)?);
                let (azimuth, _, _): (f64, f64, f64) =
                    Geodesic::wgs84().inverse(from.1, from.0, to.1, to.0);
                azimuth
            }
        };
        // A little below 0 would be 360 once turned.
        let degrees = Some(degrees.rem_euclid(360.0))
            .filter(|degrees| degrees.is_finite())
            .map(|degrees| if degrees >= 360.0 { 0.0 } else { degrees })?;
        Some(Bearing {
            degrees,
            from_true_north: self.map.is_some(),
        })
    }

    /// The angle between the lines from a corner to the places before and after it, in degrees from 0 to 180: 180 where
    /// the line goes straight on.
    pub fn angle(&self, before: (f64, f64), corner: (f64, f64), after: (f64, f64)) -> Option<f64> {
        let (back, on) = (self.bearing(corner, before)?, self.bearing(corner, after)?);
        let between = (on.degrees - back.degrees).abs();
        Some(between.min(360.0 - between))
    }

    /// The size of the area inside these corners. Parts of an outline that crosses itself count against each other, see
    /// [`crosses_itself`].
    pub fn area(&self, corners: &[(f64, f64)]) -> Option<Measure> {
        let Some(map) = &self.map else {
            return in_map_units(plane_area(corners));
        };
        if corners.len() < 3 {
            return in_metres(0.0);
        }
        let outline = line(map, corners.iter().chain(&corners[..1]).copied())?;
        // SAFETY: the outline outlives the call.
        in_metres(unsafe { gdal_sys::OGR_G_GeodesicArea(outline.c_geometry()) })
    }
}

/// One of the eight directions of the compass.
pub(crate) fn compass(bearing: f64) -> &'static str {
    const NAMES: [&str; 8] = [
        "north",
        "north-east",
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
    ];
    NAMES[((bearing.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

fn line(map: &SpatialRef, places: impl Iterator<Item = (f64, f64)>) -> Option<Geometry> {
    let mut line = Geometry::empty(OGRwkbGeometryType::wkbLineString).ok()?;
    for place in places {
        line.add_point_2d(place);
    }
    line.set_spatial_ref(map.clone());
    Some(line)
}

/// GDAL reports a failure as a negative number.
fn in_metres(value: f64) -> Option<Measure> {
    (value.is_finite() && value >= 0.0).then_some(Measure {
        value,
        in_metres: true,
    })
}

fn in_map_units(value: f64) -> Option<Measure> {
    value.is_finite().then_some(Measure {
        value,
        in_metres: false,
    })
}

pub(crate) fn plane_area(corners: &[(f64, f64)]) -> f64 {
    let Some(&origin) = corners.first() else {
        return 0.0;
    };
    // From the first corner, since the products of large coordinates lose digits.
    let from_origin = |corner: (f64, f64)| (corner.0 - origin.0, corner.1 - origin.1);
    let next = corners.iter().cycle().skip(1);
    let twice: f64 = corners
        .iter()
        .zip(next)
        .map(|(&one, &next)| cross(from_origin(one), from_origin(next)))
        .sum();
    (twice / 2.0).abs()
}

fn cross(one: (f64, f64), other: (f64, f64)) -> f64 {
    one.0 * other.1 - one.1 * other.0
}

/// Whether two sides of the outline with these corners cross each other.
pub fn crosses_itself(corners: &[(f64, f64)]) -> bool {
    let count = corners.len();
    let side = |index: usize| (corners[index], corners[(index + 1) % count]);
    (0..count).any(|one| {
        // Not the side before it and the one after it, which it touches.
        (one + 2..count)
            .filter(|&other| (other + 1) % count != one)
            .any(|other| cross_each_other(side(one), side(other)))
    })
}

type Side = ((f64, f64), (f64, f64));

fn cross_each_other(one: Side, other: Side) -> bool {
    let are_apart = |(from, to): Side, (first, second): Side| {
        let direction = (to.0 - from.0, to.1 - from.1);
        let on_side =
            |place: (f64, f64)| cross(direction, (place.0 - from.0, place.1 - from.1)).signum();
        on_side(first) * on_side(second) < 0.0
    };
    are_apart(one, other) && are_apart(other, one)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [(f64, f64); 4] = [
        (1e6, 1e6),
        (1e6 + 3.0, 1e6),
        (1e6 + 3.0, 1e6 + 2.0),
        (1e6, 1e6 + 2.0),
    ];

    #[test]
    fn without_a_coordinate_system_the_map_is_flat_and_has_its_own_units() {
        let ruler = Ruler::new(None).unwrap();
        let flat = |value| {
            Some(Measure {
                value,
                in_metres: false,
            })
        };
        assert_eq!(ruler.length(&SQUARE), flat(8.0));
        assert_eq!(ruler.area(&SQUARE), flat(6.0));
        assert_eq!(ruler.area(&SQUARE[..1]), flat(0.0));
        assert_eq!(ruler.longitude_latitude((3.0, 45.0)), None);
        let grid = |degrees| {
            Some(Bearing {
                degrees,
                from_true_north: false,
            })
        };
        let [a, b, c, d] = SQUARE;
        assert_eq!(ruler.bearing(a, b), grid(90.0));
        assert_eq!(ruler.bearing(c, b), grid(180.0));
        assert_eq!(ruler.bearing(d, a), grid(180.0));
        assert_eq!(ruler.bearing(c, d), grid(270.0));
        assert_eq!(ruler.bearing(b, c), grid(0.0));
        assert_eq!(ruler.bearing(a, a), None);
        assert_eq!(ruler.angle(a, b, c), Some(90.0));
        assert_eq!(ruler.angle(a, b, (1e6 + 9.0, 1e6)), Some(180.0));
        assert_eq!(ruler.angle(a, b, a), Some(0.0));
    }

    #[test]
    fn an_outline_that_crosses_itself_is_noticed() {
        let [a, b, c, d] = SQUARE;
        assert!(!crosses_itself(&SQUARE));
        assert!(!crosses_itself(&[a, b, c]));
        assert!(!crosses_itself(&[a, b]) && !crosses_itself(&[]));
        assert!(crosses_itself(&[a, b, d, c]));
        assert!(crosses_itself(&[a, c, b, d]));
    }
}
