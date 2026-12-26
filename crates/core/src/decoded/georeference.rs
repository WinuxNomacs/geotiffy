//! Where a JPEG 2000 or JPEG XL file says that it lies: in a small GeoTIFF inside it (GeoJP2), or in GML (GMLJP2).

use std::sync::atomic::{AtomicU64, Ordering};

use gdal::spatial_ref::SpatialRef;
use quick_xml::Reader;
use quick_xml::events::Event;

use crate::engine;
use crate::error::Result;

use super::boxes::Part;
use super::picture::Place;
use super::tiff::{Order, ReadAt, place_of};

/// What a box starts with that holds a GeoTIFF.
const GEOTIFF: [u8; 16] = [
    0xB1, 0x4B, 0xF8, 0xBD, 0x08, 0x3D, 0x4B, 0x43, 0xA5, 0xAE, 0x8C, 0xD7, 0xD5, 0xA6, 0xCE, 0x03,
];
const MOST_BYTES: u64 = 16 * 1024 * 1024;

/// The first of them that makes sense. A file whose place cannot be read still has its pixels.
pub(super) fn of(read: ReadAt<'_>, parts: &[Part]) -> Result<Option<Place>> {
    let small = |kinds: &'static [&'static [u8; 4]]| {
        (parts.iter()).filter(move |part| kinds.contains(&&part.kind) && part.length <= MOST_BYTES)
    };
    for part in small(&[b"uuid"]) {
        let contents = part.contents(read, MOST_BYTES)?;
        if let Some(file) = contents.strip_prefix(&GEOTIFF)
            && let Ok(place) = place_of(file, Order::Little)
            && !place.is_empty()
        {
            return Ok(Some(place));
        }
    }
    for part in small(&[b"xml "]) {
        let contents = part.contents(read, MOST_BYTES)?;
        if let Some(place) = grid_of(&contents).and_then(|grid| grid.place()) {
            return Ok(Some(place));
        }
    }
    Ok(None)
}

/// The grid of a GML document: the middle of the first pixel, and the way to the next one in each direction.
#[derive(Debug, Default, PartialEq)]
struct Grid {
    system: String,
    origin: Vec<f64>,
    steps: Vec<Vec<f64>>,
}

/// Reads the first grid with everything it needs.
fn grid_of(document: &[u8]) -> Option<Grid> {
    let text = String::from_utf8_lossy(document);
    let mut reader = Reader::from_str(text.trim_end_matches('\0'));
    let mut grid = Grid::default();
    let mut around = None;
    // Whether it is inside a grid, and which numbers come next.
    let (mut is_inside, mut is_origin, mut is_step) = (false, false, false);
    let mut numbers = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(start) => {
                let system = (start.attributes().flatten())
                    .find(|attribute| attribute.key.local_name().as_ref() == b"srsName")
                    .map(|attribute| String::from_utf8_lossy(&attribute.value).into_owned());
                match start.local_name().as_ref() {
                    b"Envelope" if around.is_none() => around = system.clone(),
                    b"RectifiedGrid" => is_inside = true,
                    b"origin" => is_origin = is_inside,
                    b"offsetVector" => is_step = is_inside,
                    _ => {}
                }
                if is_inside && grid.system.is_empty() {
                    grid.system = system.unwrap_or_default();
                }
                numbers.clear();
            }
            Event::Text(text) => numbers.push_str(&String::from_utf8_lossy(&text)),
            Event::End(end) => {
                let read = || {
                    (numbers.split([' ', ',', '\n', '\r', '\t']))
                        .filter(|part| !part.is_empty())
                        .map(|part| part.parse().ok().filter(|it: &f64| it.is_finite()))
                        .collect::<Option<Vec<f64>>>()
                };
                match end.local_name().as_ref() {
                    b"pos" | b"coordinates" if is_origin => grid.origin = read()?,
                    b"offsetVector" if is_step => {
                        grid.steps.push(read()?);
                        is_step = false;
                    }
                    b"origin" => is_origin = false,
                    b"RectifiedGrid" => {
                        if grid.system.is_empty() {
                            grid.system = around.unwrap_or_default();
                        }
                        return Some(grid);
                    }
                    _ => {}
                }
                numbers.clear();
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

impl Grid {
    fn place(&self) -> Option<Place> {
        let (&[x, y], [across, down]) = (self.origin.as_slice(), self.steps.as_slice()) else {
            return None;
        };
        let (&[across_x, across_y], &[down_x, down_y]) = (across.as_slice(), down.as_slice())
        else {
            return None;
        };
        let code: String = (self.system.chars().rev())
            .take_while(char::is_ascii_digit)
            .collect();
        let code: u32 = code.chars().rev().collect::<String>().parse().ok()?;
        let system = SpatialRef::from_epsg(code).ok()?;
        // The names made of "urn" take the order of the axes from the system, which can start with the north.
        // SAFETY: only reads the system, which outlives the calls.
        let starts_north = self.system.starts_with("urn:")
            && unsafe {
                gdal_sys::OSREPSGTreatsAsLatLong(system.to_c_hsrs()) != 0
                    || gdal_sys::OSREPSGTreatsAsNorthingEasting(system.to_c_hsrs()) != 0
            };
        let turned = |(one, other): (f64, f64)| {
            if starts_north {
                (other, one)
            } else {
                (one, other)
            }
        };
        let ((x, y), across, down) = (
            turned((x, y)),
            turned((across_x, across_y)),
            turned((down_x, down_y)),
        );
        if across.0 * down.1 == across.1 * down.0 {
            return None;
        }
        // From the middle of the first pixel to its corner.
        tags(
            Some(&system),
            [
                x - (across.0 + down.0) / 2.0,
                across.0,
                down.0,
                y - (across.1 + down.1) / 2.0,
                across.1,
                down.1,
            ],
        )
    }
}

/// The tags that GDAL writes for this place.
pub(super) fn tags(system: Option<&SpatialRef>, transform: [f64; 6]) -> Option<Place> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = format!(
        "/vsimem/geotiffy-place-{}.tif",
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let written = || {
        let driver = gdal::DriverManager::get_driver_by_name("GTiff").ok()?;
        let mut file = driver.create_with_band_type::<u8, _>(&path, 1, 1, 1).ok()?;
        if let Some(system) = system {
            file.set_spatial_ref(system).ok()?;
        }
        file.set_geo_transform(&transform).ok()?;
        file.close().ok()
    };
    let bytes = written().and_then(|()| gdal::vsi::get_vsi_mem_file_bytes_owned(&path).ok());
    if bytes.is_none() {
        let _ = gdal::vsi::unlink_mem_file(&path);
        engine::forget_error();
    }
    place_of(&bytes?, Order::Little).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_is_read_with_the_system_of_what_holds_it() {
        let grid = grid_of(
            b"<gml:FeatureCollection xmlns:gml='http://www.opengis.net/gml'><gml:boundedBy>\
              <gml:Envelope srsName='urn:ogc:def:crs:EPSG::32631'/><gml:Envelope srsName='urn:ogc:def:crs:EPSG::32631'>\
              <gml:lowerCorner>1 2</gml:lowerCorner></gml:Envelope></gml:boundedBy><gml:RectifiedGrid dimension='2'>\
              <gml:origin><gml:Point><gml:pos>500005 4982995</gml:pos></gml:Point></gml:origin>\
              <gml:offsetVector>10 0</gml:offsetVector><gml:offsetVector>0 -10</gml:offsetVector>\
              </gml:RectifiedGrid></gml:FeatureCollection>",
        );
        let grid = grid.unwrap();
        assert_eq!(grid.system, "urn:ogc:def:crs:EPSG::32631");
        assert_eq!(grid.origin, [500_005.0, 4_982_995.0]);
        assert_eq!(grid.steps, [[10.0, 0.0], [0.0, -10.0]]);
    }

    #[test]
    fn a_document_without_a_whole_grid_gives_no_place() {
        assert_eq!(
            grid_of(b"<a><RectifiedGrid><origin><pos>1 x</pos></origin></RectifiedGrid></a>"),
            None
        );
        assert_eq!(grid_of(b"<a><RectifiedGrid><origin>"), None);
        let grid = grid_of(b"<a><RectifiedGrid srsName='EPSG:32631'></RectifiedGrid></a>").unwrap();
        assert!(grid.place().is_none());
    }
}
