//! Photos of findings: what a photo says about where and how it was taken, and the copies that are kept in a folder beside
//! the file of findings. The original of a photo is never changed, and a copy is never written over.

use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use gdal::Metadata;

use crate::crs::{Crs, convert_points};
use crate::distance::EARTH_RADIUS;
use crate::error::{Error, Result};
use crate::findings::{Findings, plain_name};
use crate::new_file::NewFile;
use crate::picture::Picture;
use crate::raster::{Raster, Window};

/// The largest photo that is copied, in bytes.
pub const LARGEST_PHOTO: u64 = 512 * 1024 * 1024;

/// How much of what a camera says in XMP is read, in bytes.
const MOST_XMP: usize = 4 * 1024 * 1024;

/// A photo has no more pixels than this. The largest that phones take have 200 million.
const MOST_PIXELS: usize = 400_000_000;

/// How many copies of one name with different pictures a folder can hold.
const MOST_OF_A_NAME: usize = 1000;

/// What a photo says about itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PhotoFacts {
    /// Where it was taken, as longitude and latitude in degrees of WGS 84.
    pub place: Option<(f64, f64)>,
    /// How high, in metres, as the camera counts it.
    pub height: Option<f64>,
    /// Where the camera looked, in degrees from north over east, from 0 up to 360.
    pub direction: Option<f64>,
    /// When, as `2027-01-31 12:00:00` in the time of the camera, or nothing.
    pub taken: String,
    /// The maker and the model of the camera, or nothing.
    pub camera: String,
    /// In pixels, as stored.
    pub width: usize,
    pub height_in_pixels: usize,
    /// How the stored picture is to be turned to be seen upright: the orientation of EXIF, from 1 to 8, with 1 for as it is.
    pub orientation: u8,
}

/// Numbers as GDAL gives those of EXIF: `(10) (30) (0)`.
fn numbers(text: &str) -> Option<Vec<f64>> {
    let parts = text.split_whitespace();
    let numbers: Option<Vec<f64>> = parts
        .map(|part| {
            let number: f64 = part
                .trim_matches(|it| it == '(' || it == ')')
                .parse()
                .ok()?;
            number.is_finite().then_some(number)
        })
        .collect();
    numbers.filter(|numbers| !numbers.is_empty())
}

/// Degrees, minutes and seconds as degrees, to the side that a letter names.
fn degrees(text: Option<&str>, side: Option<&str>, most: f64, negative: char) -> Option<f64> {
    let parts = numbers(text?)?;
    if parts.len() > 3 || parts.iter().any(|part| *part < 0.0) {
        return None;
    }
    let sum: f64 = (parts.iter().zip([1.0, 60.0, 3600.0]))
        .map(|(part, per)| part / per)
        .sum();
    let side = side?.trim().chars().next()?.to_ascii_uppercase();
    let degrees = if side == negative { -sum } else { sum };
    (sum <= most).then_some(degrees)
}

/// A direction from 0 up to 360.
fn around(degrees: f64) -> Option<f64> {
    degrees.is_finite().then(|| degrees.rem_euclid(360.0))
}

/// The value of an attribute or an element of XMP, whichever way the camera wrote it.
fn of_xmp(xmp: &str, name: &str) -> Option<f64> {
    let at = xmp.find(name)? + name.len();
    let rest = xmp[at..].trim_start();
    let value = match rest.strip_prefix('=') {
        Some(value) => {
            let value = value.trim_start();
            let quote = value.chars().next().filter(|it| matches!(it, '"' | '\''))?;
            value[1..].split(quote).next()?
        }
        None => rest.strip_prefix('>')?.split('<').next()?,
    };
    value.trim().parse().ok()
}

/// Reads what a photo says about itself. It has to be a JPEG or a PNG picture.
pub fn photo_facts(photo: &Path) -> Result<PhotoFacts> {
    Ok(open_photo(photo)?.1)
}

/// The longest side of a picture of a photo, in pixels, at most.
pub const LONGEST_PHOTO_PICTURE: usize = 4096;

/// A photo as a picture to look at, upright, and no longer or higher than `longest` pixels. Only so much of a large photo is read.
pub fn photo_picture(photo: &Path, longest: usize) -> Result<Picture> {
    let (raster, facts) = open_photo(photo)?;
    let longest = longest.clamp(1, LONGEST_PHOTO_PICTURE) as f64;
    let (stored_width, stored_height) = (facts.width, facts.height_in_pixels);
    let smaller = (longest / stored_width.max(stored_height) as f64).min(1.0);
    let size = |stored: usize| ((stored as f64 * smaller).round() as usize).max(1);
    let (width, height) = (size(stored_width), size(stored_height));
    let whole = Window {
        x: 0,
        y: 0,
        width: stored_width,
        height: stored_height,
    };
    let count = raster.info().bands.len();
    // Grey, grey with opacity, colours, or colours with opacity.
    let (colours, opacity): (&[usize], Option<usize>) = match count {
        1 => (&[1, 1, 1], None),
        2 => (&[1, 1, 1], Some(2)),
        3 => (&[1, 2, 3], None),
        _ => (&[1, 2, 3], Some(4)),
    };
    let mut stored = vec![255_u8; width * height * 4];
    // A PNG can hold sixteen bits a sample, and one of few colours holds their numbers in a list.
    let bands = &raster.info().bands;
    let brightest = match bands[0].data_type.as_str() {
        "UInt16" => 65_535.0,
        _ => 255.0,
    };
    let palette = bands[0].palette.clone().filter(|_| count == 1);
    if let Some(palette) = &palette {
        let values = raster.read(1, whole, width, height)?;
        for (pixel, value) in stored.as_chunks_mut::<4>().0.iter_mut().zip(values) {
            let colour = (value >= 0.0)
                .then(|| palette.get(value as usize))
                .flatten();
            *pixel = colour.copied().unwrap_or([0, 0, 0, 255]);
        }
    }
    for (part, band) in colours
        .iter()
        .copied()
        .map(Some)
        .chain([opacity])
        .enumerate()
    {
        let Some(band) = band.filter(|_| palette.is_none()) else {
            continue;
        };
        let values = raster.read(band, whole, width, height)?;
        for (pixel, value) in stored.as_chunks_mut::<4>().0.iter_mut().zip(values) {
            pixel[part] = (value / brightest * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    // Where the pixel of the upright picture is in the stored one.
    let turned = facts.orientation >= 5;
    let (shown_width, shown_height) = match turned {
        true => (height, width),
        false => (width, height),
    };
    let (last_x, last_y) = (width - 1, height - 1);
    let from = |x: usize, y: usize| match facts.orientation {
        2 => (last_x - x, y),
        3 => (last_x - x, last_y - y),
        4 => (x, last_y - y),
        5 => (y, x),
        6 => (y, last_y - x),
        7 => (last_x - y, last_y - x),
        8 => (last_x - y, x),
        _ => (x, y),
    };
    let mut rgba = Vec::with_capacity(stored.len());
    for y in 0..shown_height {
        for x in 0..shown_width {
            let (stored_x, stored_y) = from(x, y);
            let at = (stored_y * width + stored_x) * 4;
            rgba.extend_from_slice(&stored[at..at + 4]);
        }
    }
    Ok(Picture {
        width: shown_width,
        height: shown_height,
        rgba,
    })
}

fn open_photo(photo: &Path) -> Result<(Raster, PhotoFacts)> {
    let name = photo.display();
    let ending = photo.extension().and_then(|it| it.to_str()).unwrap_or("");
    if ["heic", "heif"]
        .iter()
        .any(|it| ending.eq_ignore_ascii_case(it))
    {
        return Err(Error::new(format!(
            "{name} is a HEIC picture, which Geotiffy does not read: save it as a JPEG first"
        )));
    }
    let raster = Raster::open(photo)?;
    let info = raster.info();
    if !matches!(info.format, "JPEG" | "PNG") {
        return Err(Error::new(format!(
            "{name} is no photo: it is a {} file, and photos are JPEG or PNG pictures",
            info.format
        )));
    }
    // The size is what the file says, and reading goes by it: one that says more than any camera takes costs minutes.
    if info.width.saturating_mul(info.height) > MOST_PIXELS {
        return Err(Error::new(format!(
            "{name} says that it has {} x {} pixels, and a photo has {} million at most",
            info.width,
            info.height,
            MOST_PIXELS / 1_000_000
        )));
    }
    let items: Vec<(String, String)> = [
        "GPSLatitude",
        "GPSLatitudeRef",
        "GPSLongitude",
        "GPSLongitudeRef",
        "GPSAltitude",
        "GPSAltitudeRef",
        "GPSImgDirection",
        "DateTimeOriginal",
        "DateTime",
        "Make",
        "Model",
        "Orientation",
    ]
    .into_iter()
    .filter_map(|name| {
        let key = format!("EXIF_{name}");
        let value = raster.dataset().metadata_item(&key, "")?;
        Some((key, value))
    })
    .collect();
    let said = |key: &str| {
        let found = items.iter().find(|(name, _)| name == key);
        found
            .map(|(_, value)| value.trim())
            .filter(|it| !it.is_empty())
    };
    let latitude = degrees(
        said("EXIF_GPSLatitude"),
        said("EXIF_GPSLatitudeRef"),
        90.0,
        'S',
    );
    let longitude = degrees(
        said("EXIF_GPSLongitude"),
        said("EXIF_GPSLongitudeRef"),
        180.0,
        'W',
    );
    // A camera without a fix writes zeros.
    let place = (longitude.zip(latitude)).filter(|place| *place != (0.0, 0.0));
    let below = said("EXIF_GPSAltitudeRef").is_some_and(|it| it.ends_with('1'));
    let height = said("EXIF_GPSAltitude")
        .and_then(numbers)
        .map(|it| if below { -it[0] } else { it[0] });
    let mut direction = said("EXIF_GPSImgDirection")
        .and_then(numbers)
        .and_then(|it| around(it[0]));
    if direction.is_none() {
        // Drones say where the camera looked beside the picture, and not in it.
        let xmp = raster.dataset().metadata_domain("xml:XMP");
        let xmp = xmp.as_ref().and_then(|lines| lines.first());
        direction = xmp
            .filter(|xmp| xmp.len() <= MOST_XMP)
            .and_then(|xmp| of_xmp(xmp, "GimbalYawDegree"))
            .and_then(around);
    }
    let taken = said("EXIF_DateTimeOriginal")
        .or(said("EXIF_DateTime"))
        .and_then(|text| {
            let (day, time) = text.split_once(' ')?;
            let is_day = day.len() == 10
                && day.chars().enumerate().all(|(at, it)| match at {
                    4 | 7 => it == ':',
                    _ => it.is_ascii_digit(),
                });
            is_day.then(|| format!("{} {}", day.replace(':', "-"), time.trim()))
        })
        .unwrap_or_default();
    let camera = [said("EXIF_Make"), said("EXIF_Model")];
    let camera: Vec<&str> = camera.into_iter().flatten().collect();
    let orientation = said("EXIF_Orientation")
        .and_then(|it| it.parse::<u8>().ok())
        .filter(|it| (1..=8).contains(it))
        .unwrap_or(1);
    let facts = PhotoFacts {
        place,
        height,
        direction,
        taken: taken.chars().take(40).collect(),
        camera: camera.join(" ").chars().take(120).collect(),
        width: info.width,
        height_in_pixels: info.height,
        orientation,
    };
    Ok((raster, facts))
}

/// The folder of the photos of a file of findings, beside it: `site-photos` for `site.gpkg`.
pub fn photo_folder(findings: &Path) -> PathBuf {
    let stem = findings.file_stem().unwrap_or_default().to_string_lossy();
    findings.with_file_name(format!("{stem}-photos"))
}

fn cannot_read(file: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
    move |error| Error::new(format!("cannot read {}: {error}", file.display()))
}

/// Whether two files hold the same bytes.
fn are_same(one: &Path, other: &Path) -> Result<bool> {
    let size = |file: &Path| {
        fs::metadata(file)
            .map(|it| it.len())
            .map_err(cannot_read(file))
    };
    if size(one)? != size(other)? {
        return Ok(false);
    }
    let open = |file: &Path| {
        File::open(file)
            .map(BufReader::new)
            .map_err(cannot_read(file))
    };
    let (mut one_file, mut other_file) = (open(one)?, open(other)?);
    let (mut first, mut second) = (vec![0_u8; 64 * 1024], vec![0_u8; 64 * 1024]);
    loop {
        let count = one_file.read(&mut first).map_err(cannot_read(one))?;
        if count == 0 {
            return Ok(true);
        }
        (other_file.read_exact(&mut second[..count])).map_err(cannot_read(other))?;
        if first[..count] != second[..count] {
            return Ok(false);
        }
    }
}

/// Copies a photo into the folder beside a file of findings, and returns the name of the copy there. A photo that the folder
/// has already is not copied again, and one with the name of another picture there gets a number behind its name.
pub fn keep_photo(findings: &Path, photo: &Path) -> Result<String> {
    photo_facts(photo)?;
    let size = fs::metadata(photo).map_err(cannot_read(photo))?.len();
    if size > LARGEST_PHOTO {
        return Err(Error::new(format!(
            "{} is larger than a photo can be here, {} MB",
            photo.display(),
            LARGEST_PHOTO / (1024 * 1024)
        )));
    }
    let name = photo.file_name().and_then(|it| it.to_str());
    let name =
        name.ok_or_else(|| Error::new(format!("the name of {} is not text", photo.display())))?;
    let name = plain_name(name)?;
    if name.to_lowercase().ends_with(".marks") {
        // What is drawn on a photo is kept under the photo's name with this ending, and would be written over it.
        return Err(Error::new(format!(
            "{} has a name that ends in .marks, which is for what is drawn on a photo: give it another name",
            photo.display()
        )));
    }
    let folder = photo_folder(findings);
    fs::create_dir_all(&folder).map_err(|error| {
        Error::new(format!(
            "cannot make the folder {}: {error}",
            folder.display()
        ))
    })?;
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => (stem, format!(".{ending}")),
        _ => (name.as_str(), String::new()),
    };
    for number in 1..=MOST_OF_A_NAME {
        let name = match number {
            1 => name.clone(),
            number => format!("{stem}-{number}{ending}"),
        };
        let copy = folder.join(&name);
        if copy.exists() {
            if are_same(photo, &copy)? {
                return Ok(name);
            }
            continue;
        }
        let new = NewFile::create(&copy, &[photo], false)?;
        fs::copy(photo, new.path())
            .map_err(|error| Error::new(format!("cannot copy {}: {error}", photo.display())))?;
        new.finish()?;
        return Ok(name);
    }
    Err(Error::new(format!(
        "{} holds too many pictures named {name}",
        folder.display()
    )))
}

impl Findings {
    /// Copies a photo into the folder beside the file of these findings, and gives it to a finding, counted from 0. Returns
    /// the name of the copy. The findings are still to be saved.
    pub fn add_photo(&mut self, index: usize, file: &Path, photo: &Path) -> Result<String> {
        let mut finding = self.finding(index)?.clone();
        let name = keep_photo(file, photo)?;
        if !finding.photos.contains(&name) {
            finding.photos.push(name.clone());
            self.change(index, finding)?;
        }
        Ok(name)
    }

    /// Takes a photo from a finding, counted from 0. Its copy stays in the folder.
    pub fn remove_photo(&mut self, index: usize, name: &str) -> Result<()> {
        let mut finding = self.finding(index)?.clone();
        let before = finding.photos.len();
        finding.photos.retain(|it| it != name.trim());
        if finding.photos.len() == before {
            return Err(Error::new(format!(
                "finding {} has no photo \"{}\"",
                index + 1,
                name.trim().chars().take(80).collect::<String>()
            )));
        }
        self.change(index, finding)
    }

    /// The finding that is nearest to a place, given as longitude and latitude of WGS 84, and how far it is in metres.
    /// `None` without findings, or when their places have no coordinate system.
    pub fn nearest(&self, (longitude, latitude): (f64, f64)) -> Result<Option<(usize, f64)>> {
        let Some(own) = self.crs() else {
            return Ok(None);
        };
        let places: Vec<(f64, f64)> = self.all().iter().map(|it| it.place).collect();
        let degrees = convert_points(own, &Crs::from_epsg(4326)?, &places)?;
        let away = |(x, y): (f64, f64)| {
            // The haversine formula, which is exact enough over the metres that matter here.
            let (from, to) = (latitude.to_radians(), y.to_radians());
            let half = |angle: f64| (angle / 2.0).sin().powi(2);
            let inner =
                half(to - from) + from.cos() * to.cos() * half((x - longitude).to_radians());
            2.0 * EARTH_RADIUS * inner.sqrt().min(1.0).asin()
        };
        let all = degrees.into_iter().enumerate();
        let near = all.filter_map(|(index, place)| Some((index, away(place?))));
        Ok(near.min_by(|one, other| one.1.total_cmp(&other.1)))
    }
}
