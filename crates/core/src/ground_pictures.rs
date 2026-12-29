//! The pictures that a KML or KMZ lays on the ground (`GroundOverlay`), read as rasters. A picture is a PNG, JPEG or TIFF
//! file inside the KMZ, or in the folder of the KML or below it. It is never fetched from elsewhere, and only read.

use std::fs;
use std::path::Path;

use gdal::{Dataset, DatasetOptions, DriverManager, GdalOpenFlags};

use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::features::{LAYERS_NAMED, Markup, Overlay, inside_zip, markup_contents};
use crate::package::FileRaster;

/// The kinds of picture that are read, as GDAL names their drivers.
const DRIVERS: [&str; 3] = ["PNG", "JPEG", "GTiff"];

/// A picture laid where its box says: a raster that reads from it, and the picture, which has to stay open as long as
/// the raster is. The raster is closed first.
pub(crate) struct Placed {
    pub(crate) dataset: Dataset,
    pub(crate) picture: Dataset,
}

/// The pictures of a file, each opened for what it says about itself.
pub(crate) fn rasters(path: &Path, markup: Markup) -> Result<Vec<FileRaster>> {
    let (_, _, overlays) = markup_contents(path, markup)?;
    Ok(listed(path, markup, overlays))
}

/// The pictures that a pass found, each opened for what it says about itself. One that cannot be opened has no size, and
/// says why when it is opened.
pub(crate) fn listed(
    path: &Path,
    markup: Markup,
    overlays: Vec<(String, Overlay)>,
) -> Vec<FileRaster> {
    let crs = Crs::from_epsg(4326).ok();
    let rasters = overlays.into_iter().map(|(name, overlay)| {
        let placed = placed(path, markup, &overlay).ok();
        // What one has wrong with it does not keep the others from being listed.
        engine::forget_error();
        let dataset = placed.as_ref().map(|placed| &placed.dataset);
        FileRaster {
            name,
            size: dataset.map(Dataset::raster_size),
            bands: dataset.map_or(0, Dataset::raster_count),
            crs: dataset.and(crs.clone()),
        }
    });
    rasters.collect()
}

/// Opens one picture of a file: the one named, or the only one. Returns its name with it.
pub(crate) fn open(path: &Path, markup: Markup, named: Option<&str>) -> Result<(Placed, String)> {
    let (_, _, mut overlays) = markup_contents(path, markup)?;
    let count = overlays.len();
    let listed = |overlays: &[(String, Overlay)]| {
        let mut listed: Vec<String> = (overlays.iter().take(LAYERS_NAMED))
            .map(|(name, _)| printable(name))
            .collect();
        if count > LAYERS_NAMED {
            listed.push(format!("and {} more", count - LAYERS_NAMED));
        }
        listed.join(", ")
    };
    let (name, overlay) = match named {
        _ if count == 0 => return Err(Error::new("it lays no picture on the ground")),
        Some(name) => match overlays.iter().position(|(it, _)| it == name) {
            Some(index) => overlays.swap_remove(index),
            None => {
                return Err(Error::new(format!(
                    "it has no picture {}: it has {}",
                    printable(name),
                    listed(&overlays)
                )));
            }
        },
        None if count > 1 => {
            return Err(Error::new(format!(
                "it has {count} pictures, of which one has to be named: {}",
                listed(&overlays)
            )));
        }
        None => overlays.swap_remove(0),
    };
    let placed = placed(path, markup, &overlay)
        .map_err(|error| error.context(format_args!("its picture {}", printable(&name))))?;
    Ok((placed, name))
}

/// The picture of an overlay, laid where its box says.
fn placed(path: &Path, markup: Markup, overlay: &Overlay) -> Result<Placed> {
    if overlay.is_quad {
        return Err(Error::new(
            "it lies on four corners of its own (gx:LatLonQuad), which is not read: only a LatLonBox is",
        ));
    }
    let mut transform = transform(overlay)?;
    let href = overlay.href.as_deref();
    // Some programs write a name as an address has it, with %20 for a space, and others as it is.
    let picture = open_picture(path, markup, href).or_else(|error| {
        let plain = href.and_then(decoded).ok_or_else(|| error.clone())?;
        open_picture(path, markup, Some(&plain)).map_err(|_| error)
    })?;
    let (width, height) = picture.raster_size();
    if width == 0 || height == 0 {
        return Err(Error::new("it has no pixels"));
    }
    for step in [1, 4] {
        transform[step] /= width as f64;
    }
    for step in [2, 5] {
        transform[step] /= height as f64;
    }
    // A raster in memory that reads from the picture, so that its place can be given without writing anything.
    let driver = DriverManager::get_driver_by_name("VRT")?;
    let mut dataset = picture.create_copy(&driver, "", &Default::default())?;
    dataset.set_geo_transform(&transform)?;
    dataset.set_spatial_ref(&Crs::from_epsg(4326)?.reference()?)?;
    Ok(Placed { dataset, picture })
}

fn open_picture(path: &Path, markup: Markup, href: Option<&str>) -> Result<Dataset> {
    let name = source(path, markup, href)?;
    engine::forget_error();
    Dataset::open_ex(
        &name,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_READONLY | GdalOpenFlags::GDAL_OF_RASTER,
            allowed_drivers: Some(&DRIVERS),
            ..Default::default()
        },
    )
    .map_err(|_| {
        engine::failure().unwrap_or_else(|| {
            Error::new("it is not a PNG, JPEG or TIFF picture, which are the kinds that are read")
        })
    })
}

/// A name with its signs in place of their codes, as in `%20`. `None` when it has none, or one that is no code of a text.
fn decoded(href: &str) -> Option<String> {
    let mut parts = href.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    let mut has_codes = false;
    for part in parts {
        let (code, rest) = part.split_at_checked(2)?;
        let is_code = code.bytes().all(|digit| digit.is_ascii_hexdigit());
        bytes.push(u8::from_str_radix(code, 16).ok().filter(|_| is_code)?);
        bytes.extend_from_slice(rest.as_bytes());
        has_codes = true;
    }
    let text = String::from_utf8(bytes).ok()?;
    (has_codes && !text.contains(char::is_control)).then_some(text)
}

/// Where GDAL reads the picture that `href` names: inside the KMZ, or in the folder of the KML or below it.
fn source(path: &Path, markup: Markup, href: Option<&str>) -> Result<String> {
    let href = href.map(str::trim).filter(|it| !it.is_empty());
    let href = href.ok_or_else(|| Error::new("it names no picture"))?;
    let scheme = href.split_once(':').map(|(scheme, _)| scheme);
    let is_address = scheme.is_some_and(|scheme| {
        scheme.len() > 1
            && scheme.starts_with(|letter: char| letter.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || "+-.".contains(letter))
    });
    if is_address {
        return Err(Error::new(format!(
            "it is at an address, {}, and nothing is fetched",
            printable(href)
        )));
    }
    let outside = || {
        Error::new(format!(
            "{} is outside the {}, and only one inside is read",
            printable(href),
            match markup {
                Markup::Kmz => "KMZ",
                _ => "folder of the file",
            }
        ))
    };
    if href.starts_with(['/', '\\']) || href.contains(':') {
        return Err(outside());
    }
    let mut parts = Vec::new();
    for part in href.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return Err(outside()),
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Err(Error::new("it names no picture"));
    }
    if markup == Markup::Kmz {
        return Ok(format!("{}/{}", inside_zip(path)?, parts.join("/")));
    }
    let cannot = |error: std::io::Error| Error::new(format!("{}: {error}", printable(href)));
    let folder = std::path::absolute(path)
        .map_err(cannot)?
        .parent()
        .ok_or_else(outside)?
        .to_owned();
    let picture = parts
        .iter()
        .fold(folder.clone(), |path, part| path.join(part));
    // A link in the folder can lead elsewhere.
    let (real_folder, real) = (
        fs::canonicalize(&folder).map_err(cannot)?,
        fs::canonicalize(&picture).map_err(cannot)?,
    );
    if !real.starts_with(&real_folder) {
        return Err(outside());
    }
    (picture.to_str())
        .map(str::to_owned)
        .ok_or_else(|| Error::new("its name is not text that GDAL reads"))
}

/// How the pixels of the picture lie: its box, turned about its middle against the clock. A box that reaches across 180
/// degrees has its east side less than its west side.
fn transform(overlay: &Overlay) -> Result<[f64; 6]> {
    let (Some(north), Some(south), Some(mut east), Some(west)) =
        (overlay.north, overlay.south, overlay.east, overlay.west)
    else {
        return Err(Error::new(
            "it does not say where it lies: its LatLonBox needs a north, south, east and west",
        ));
    };
    let wrong = || {
        Error::new(format!(
            "its LatLonBox is no place on the earth: north {north}, south {south}, east {east}, west {west}"
        ))
    };
    let in_degrees = |value: f64, most: f64| value.is_finite() && value.abs() <= most;
    if !(in_degrees(north, 90.0)
        && in_degrees(south, 90.0)
        && in_degrees(east, 180.0)
        && in_degrees(west, 180.0))
        || north <= south
        || east == west
    {
        return Err(wrong());
    }
    if east < west {
        east += 360.0;
    }
    let rotation = overlay.rotation.unwrap_or(0.0);
    if !rotation.is_finite() {
        return Err(Error::new("its rotation is not a number"));
    }
    Ok(turned(north, south, east, west, rotation))
}

/// The transform of a box of these sides, turned by `rotation` degrees about its middle, as GDAL writes it for a picture
/// of one pixel by one: the corner where the picture begins, and the steps along a row and down a column. The steps are
/// divided by the size of the picture later.
fn turned(north: f64, south: f64, east: f64, west: f64, rotation: f64) -> [f64; 6] {
    let (sin, cos) = rotation.to_radians().sin_cos();
    let (middle_x, middle_y) = ((east + west) / 2.0, (north + south) / 2.0);
    let (across, down) = (east - west, south - north);
    let (from_x, from_y) = (west - middle_x, north - middle_y);
    [
        middle_x + from_x * cos - from_y * sin,
        across * cos,
        -down * sin,
        middle_y + from_x * sin + from_y * cos,
        across * sin,
        down * cos,
    ]
}
