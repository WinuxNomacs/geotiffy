use std::cell::OnceCell;
use std::ffi::{CStr, c_int};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gdal::errors::GdalError;
use gdal::raster::{RasterBand, ResampleAlg};
use gdal::{Dataset, DatasetOptions, GdalOpenFlags, Metadata};

use crate::accuracy::{Accuracy, accuracy};
use crate::crs::{self, Crs};
use crate::decoded;
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::features::{Markup, is_database, is_tiled};
use crate::ground_pictures;
use crate::identify::short;
use crate::mbtiles;
use crate::overlay::EditedView;
use crate::overviews::TemporaryOverviews;
use crate::package::{self, FileRaster};
use crate::placed::Affine;
use crate::relief::Ground;
use crate::tiled::TiledRaster;

/// The most pixels one read returns. Larger areas are read in parts, or at a lower resolution.
pub const MAX_PIXELS_PER_READ: usize = 64 * 1024 * 1024;

/// The largest block (a tile or a strip) the engine decodes. The size comes from the file's header, so it is checked
/// before any memory is reserved for it.
pub(crate) const MAX_BLOCK_BYTES: usize = 1024 * 1024 * 1024;

/// The kinds of file that can be opened: GDAL's name for each, ours, and what their names end in. GDAL tries no other, and
/// `crates/gdal-src` builds no other.
const FORMATS: [(&str, &str, &[&str]); 6] = [
    ("GTiff", "GeoTIFF", &["tif", "tiff"]),
    ("PNG", "PNG", &["png"]),
    ("JPEG", "JPEG", &["jpg", "jpeg"]),
    ("WEBP", "WebP", &["webp"]),
    ("HFA", "ERDAS Imagine", &["img"]),
    ("AAIGrid", "ASCII grid", &["asc"]),
];

/// The kinds that are decoded here, as `decoded.rs` names them.
const DECODED: [(&str, &[&str]); 4] = [
    ("JPEG 2000", &["jp2", "j2k", "jpx", "j2c", "jpc"]),
    ("JPEG XL", &["jxl"]),
    ("SRTM heights", &["hgt"]),
    ("XYZ text", &["xyz"]),
];

const MBTILES: (&str, &[&str]) = ("MBTiles", &["mbtiles"]);

/// An open raster file, for reading.
pub struct Raster {
    dataset: Dataset,
    info: RasterInfo,
    ground: OnceCell<Ground>,
    /// The file that stands for the raster, when the program wrote one.
    tie: Option<PathBuf>,
    /// What `dataset` reads from, when it has to be kept open as long as it: the picture of a KML or KMZ. Closed after it.
    _beneath: Option<Dataset>,
    /// It is computed from the pixels around each, so it is read reduced only from a level of its own, one to one.
    reads_by_level: bool,
    /// The files it is made of, when it is a folder of tiles.
    tiled: Option<TiledRaster>,
}

/// What a raster file says about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct RasterInfo {
    pub path: PathBuf,
    /// The name of the raster in a file that can hold several, which a GeoPackage is.
    pub layer: Option<String>,
    /// The kind of file, such as `GeoTIFF` or `PNG`.
    pub format: &'static str,
    pub file_size: u64,
    /// In pixels.
    pub width: usize,
    /// In pixels.
    pub height: usize,
    pub bands: Vec<BandInfo>,
    /// The band, counted from 1, that says how opaque each pixel is.
    pub opacity_band: Option<usize>,
    /// Whether a mask that is not one of the bands marks pixels without data.
    pub has_mask: bool,
    /// Such as `DEFLATE`; `None` when the pixels are stored as they are.
    pub compression: Option<String>,
    pub crs: Option<Crs>,
    pub placement: Option<Placement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BandInfo {
    /// Such as `Byte` or `Float32`.
    pub data_type: String,
    /// What the file calls the band.
    pub name: Option<String>,
    /// What the file says it shows, such as `Red` or `NIR`.
    pub role: Option<String>,
    /// The middle of the light that it measures, in micrometres, when the file says it.
    pub wavelength: Option<f64>,
    /// Red, green, blue and opacity for each value, counted from 0.
    pub palette: Option<Arc<[[u8; 4]]>>,
    /// The value that marks a pixel without data.
    pub nodata: Option<f64>,
    /// The size in pixels of the tiles or strips the band is stored in.
    pub block_size: (usize, usize),
    /// The number of smaller copies stored for display.
    pub overviews: usize,
    /// What the values are measured in, when the file says it.
    pub unit: Option<String>,
    /// What heights without a unit count in, when the coordinate system is in feet.
    pub(crate) unit_of_crs: Option<&'static str>,
    /// A value stands for itself times the first number plus the second one.
    pub conversion: (f64, f64),
}

impl BandInfo {
    /// Whether a pixel with this value holds no data: the band's nodata value, NaN or an infinity.
    pub fn is_missing(&self, value: f64) -> bool {
        !value.is_finite()
            || self.nodata.is_some_and(|nodata| {
                // Files write the nodata value as text, often with fewer digits than the pixels have.
                value == nodata || self.data_type == "Float32" && value as f32 == nodata as f32
            })
    }

    /// What the values are measured in if they are heights: what the file says, or else feet where its coordinate system is in
    /// feet. `None` counts as metres.
    pub fn height_unit(&self) -> Option<&str> {
        let said = self.unit.as_deref().filter(|unit| !unit.is_empty());
        said.or(self.unit_of_crs)
    }

    /// Tells that the heights count in feet though the file does not say so. Everything worked out from them depends on it.
    pub fn about_heights(&self) -> Option<String> {
        let is_said = self.unit.as_ref().is_some_and(|unit| !unit.is_empty());
        let feet = match self.unit_of_crs.filter(|_| !is_said)? {
            US_FOOT => "US survey feet",
            _ => "feet",
        };
        Some(format!(
            "The file does not say what its heights are measured in. They count as {feet}, the unit of its coordinate system."
        ))
    }

    /// Each pixel is a number with an imaginary part, as in some radar images.
    pub fn is_complex(&self) -> bool {
        self.data_type.starts_with('C')
    }
}

impl RasterInfo {
    /// Longitude and latitude of its centre, in degrees. `None` when the file does not say where it lies.
    pub fn middle(&self) -> Option<(f64, f64)> {
        self.placement?.centre
    }

    /// How accurate the longitude and latitude of its centre are. `None` when it has none.
    pub fn accuracy_of_centre(&self) -> Option<Accuracy> {
        let place = self.placement?;
        place.centre?;
        let centre = (
            f64::midpoint(place.west, place.east),
            f64::midpoint(place.south, place.north),
        );
        accuracy(self.crs.as_ref()?, &Crs::from_epsg(4326).ok()?, centre).ok()
    }
}

/// Where a raster lies, in the units of its coordinate system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
    pub pixel_width: f64,
    pub pixel_height: f64,
    /// Longitude and latitude in WGS 84, when the coordinate system can be converted.
    pub centre: Option<(f64, f64)>,
}

/// A rectangle of pixels, from the top left corner of the raster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Window {
    /// Whether it holds pixels, and all of them are in a raster of this size.
    pub(crate) fn lies_in(self, width: usize, height: usize) -> bool {
        let fits = |start: usize, length: usize, whole: usize| {
            length > 0 && start.checked_add(length).is_some_and(|end| end <= whole)
        };
        fits(self.x, self.width, width) && fits(self.y, self.height, height)
    }

    /// The pixels that lie in both.
    pub(crate) fn overlap(self, other: Window) -> Option<Window> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        (right > x && bottom > y).then(|| Window {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }

    /// The smallest one that holds both.
    pub(crate) fn around(self, other: Window) -> Window {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Window {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }
}

impl Raster {
    fn new(dataset: Dataset, info: RasterInfo) -> Self {
        Raster {
            dataset,
            info,
            ground: OnceCell::new(),
            tie: None,
            _beneath: None,
            reads_by_level: false,
            tiled: None,
        }
    }

    /// What the names of files that can be opened usually end in, without the dot.
    pub fn endings() -> impl Iterator<Item = &'static str> {
        let decoded = DECODED.iter().flat_map(|format| format.1);
        (FORMATS.iter().flat_map(|format| format.2))
            .chain(decoded)
            .chain(MBTILES.1)
            .copied()
    }

    /// Opens a GeoTIFF, PNG, JPEG, WebP, JPEG 2000, JPEG XL, ERDAS Imagine or ASCII grid file, whatever its name is,
    /// SRTM heights (`.hgt`), XYZ text whose points lie on a grid (`.xyz`), map tiles in an MBTiles file (`.mbtiles`), or the only raster of a GeoPackage. Reads its
    /// description, not its pixels, but for the text, which is read through to find its grid.
    ///
    /// A folder is opened as one raster made of those in it, as [`TiledRaster::of_folder`] says.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Raster::open_layer(path, None)
    }

    /// The files it is made of, when it is a folder of tiles that count as one raster.
    pub fn tiled(&self) -> Option<&TiledRaster> {
        self.tiled.as_ref()
    }

    /// Whether its path and its name are all that it takes to open it again.
    pub(crate) fn is_plain(&self) -> bool {
        self.tiled.is_none() && self.tie.is_none() && self.info.format != COMPUTED
    }

    /// Opens the same raster once more, as each thread that reads one needs its own.
    pub(crate) fn again(&self) -> Result<Raster> {
        match (&self.tiled, &self.tie) {
            (Some(tiled), None) => tiled.open(),
            (Some(tiled), Some(tie)) => open_tiled(tie, tiled),
            (None, tie @ Some(_)) => Raster::open_at(&self.info.path, tie.as_deref()),
            (None, None) if self.info.format == COMPUTED => {
                open_computed(&self.info.path, self.reads_by_level)
            }
            (None, None) => Raster::open_layer(&self.info.path, self.info.layer.as_deref()),
        }
    }

    /// Opens one raster of a file by its name, or without a name the only one it has. Only a GeoPackage holds several,
    /// and is only read.
    pub fn open_layer(path: impl AsRef<Path>, layer: Option<&str>) -> Result<Self> {
        let path = path.as_ref();
        if layer.is_none() && path.is_dir() {
            return TiledRaster::of_folder(path)?.open();
        }
        open(path, layer)
            .map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// The rasters of a file that can hold several, each with its name, without reading their pixels. Other files have
    /// none to name.
    pub fn layers(path: impl AsRef<Path>) -> Result<Vec<FileRaster>> {
        let path = path.as_ref();
        let listed = || {
            engine::start();
            match Markup::of(path).filter(|markup| markup.has_pictures()) {
                Some(markup) => ground_pictures::rasters(&absolute(path)?, markup),
                None if is_database(path) => package::rasters(&absolute(path)?),
                None => Ok(Vec::new()),
            }
        };
        listed().map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Opens a file together with overviews that could not be kept beside it.
    pub fn open_with(path: impl AsRef<Path>, overviews: &TemporaryOverviews) -> Result<Self> {
        Raster::open_at(path.as_ref(), Some(&overviews.tie))
    }

    /// Opens a file with edits that are not saved yet.
    pub fn open_edited(view: &EditedView) -> Result<Self> {
        Raster::open_at(&view.path, Some(&view.tie))
    }

    pub(crate) fn open_at(path: &Path, tie: Option<&Path>) -> Result<Self> {
        let Some(tie) = tie else {
            return Raster::open(path);
        };
        if path.is_dir() {
            return TiledRaster::of_folder(path)?.open_at(tie);
        }
        open_tied(path, tie)
            .map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Opens a GeoTIFF file that this program has made, to write to it.
    pub(crate) fn open_to_change(path: &Path) -> Result<Self> {
        let dataset = Dataset::open_ex(
            path,
            DatasetOptions {
                open_flags: GdalOpenFlags::GDAL_OF_UPDATE | GdalOpenFlags::GDAL_OF_RASTER,
                allowed_drivers: Some(&["GTiff"]),
                // Only those files get here that cannot keep it.
                open_options: Some(&["IGNORE_COG_LAYOUT_BREAK=YES"]),
                ..Default::default()
            },
        )?;
        // Before anything else is asked of the file, since GDAL then passes it on to the part that writes.
        // SAFETY: the dataset is one of the GTiff driver, and outlives the call.
        unsafe { set_allowed_error(dataset.c_dataset(), 0.0) };
        let info = describe(&dataset, path.to_owned(), "GeoTIFF", 0)?;
        Ok(Raster::new(dataset, info))
    }

    pub(crate) fn dataset_mut(&mut self) -> &mut Dataset {
        &mut self.dataset
    }

    /// A full disk may show only here.
    pub(crate) fn close(self) -> Result<()> {
        Ok(self.dataset.close()?)
    }

    pub(crate) fn tie(&self) -> Option<&Path> {
        self.tie.as_deref()
    }

    /// How many bits the numbers of a band have in the file, when that is fewer than in memory.
    pub(crate) fn bits(&self, band: usize) -> Result<Option<u32>> {
        let bits = self.band(band)?.metadata_item("NBITS", "IMAGE_STRUCTURE");
        Ok(bits.and_then(|bits| bits.parse().ok()))
    }

    pub fn info(&self) -> &RasterInfo {
        &self.info
    }

    /// How the file was made, when the tool that made it recorded it.
    pub fn made_by(&self) -> Option<crate::MadeBy> {
        crate::MadeBy::of(self.dataset())
    }

    /// Reads part of a band, counted from 1, resized to `width` by `height` pixels with the nearest value.
    ///
    /// When the result is smaller than the window, GDAL reads from an overview if the file has one.
    pub fn read(
        &self,
        band: usize,
        window: Window,
        width: usize,
        height: usize,
    ) -> Result<Vec<f64>> {
        if band == 0 || band > self.info.bands.len() {
            return Err(Error::new(format!("there is no band {band}")));
        }
        self.read_from(&self.dataset.rasterband(band)?, window, width, height)
    }

    /// How opaque each pixel is, from 0 to 1, by the file's opacity band and its mask. `None` when it has neither.
    pub(crate) fn opacity(
        &self,
        window: Window,
        width: usize,
        height: usize,
    ) -> Result<Option<Vec<f64>>> {
        let mut opacity = None;
        if let Some(band) = self.info.opacity_band {
            let highest = self.opaque();
            let mut values = self.read(band, window, width, height)?;
            for value in &mut values {
                *value = (*value / highest).clamp(0.0, 1.0);
            }
            opacity = Some(values);
        }
        if self.info.has_mask {
            let band = self.dataset.rasterband(1)?;
            let mask = self.read_from(&band.open_mask_band()?, window, width, height)?;
            let values = opacity.get_or_insert_with(|| vec![1.0; mask.len()]);
            for (value, shown) in values.iter_mut().zip(mask) {
                *value *= shown / 255.0;
            }
        }
        Ok(opacity)
    }

    /// What its opacity band holds where nothing shines through.
    pub(crate) fn opaque(&self) -> f64 {
        let band = self
            .info
            .opacity_band
            .map(|band| &self.info.bands[band - 1]);
        match band.map(|band| band.data_type.as_str()) {
            Some("Byte") => 255.0,
            Some("UInt16") => 65_535.0,
            _ => 1.0,
        }
    }

    /// The band that says how opaque pixels are, unless there is no other.
    pub(crate) fn hiding_band(&self) -> Option<usize> {
        self.info.opacity_band.filter(|_| self.info.bands.len() > 1)
    }

    /// The other bands.
    pub(crate) fn colours(&self) -> Vec<usize> {
        let hiding = self.hiding_band();
        (1..=self.info.bands.len())
            .filter(|band| Some(*band) != hiding)
            .collect()
    }

    /// Where its pixels lie, unless the file does not say or they have no size.
    pub(crate) fn transform(&self) -> Option<[f64; 6]> {
        (self.dataset.geo_transform().ok())
            .filter(|transform| Affine(*transform).inverse().is_some())
    }

    pub(crate) fn ground(&self) -> &Ground {
        self.ground.get_or_init(|| Ground::of(self))
    }

    /// GDAL's own band, counted from 1.
    pub(crate) fn band(&self, number: usize) -> Result<RasterBand<'_>> {
        Ok(self.dataset.rasterband(number)?)
    }

    pub(crate) fn dataset(&self) -> &Dataset {
        &self.dataset
    }

    fn read_from(
        &self,
        band: &RasterBand,
        window: Window,
        width: usize,
        height: usize,
    ) -> Result<Vec<f64>> {
        let pixels = width
            .checked_mul(height)
            .filter(|&pixels| pixels > 0 && pixels <= MAX_PIXELS_PER_READ);
        if pixels.is_none() {
            return Err(Error::new(format!(
                "cannot read {width} x {height} pixels at once"
            )));
        }
        if !window.lies_in(self.info.width, self.info.height) {
            return Err(Error::new("the area to read is not inside the raster"));
        }
        check_block_size(band.block_size())?;
        if self.reads_by_level && (width, height) != (window.width, window.height) {
            return self.read_levelled(band, window, width, height);
        }
        engine::forget_error();
        let buffer = band.read_as::<f64>(
            (window.x as isize, window.y as isize),
            (window.width, window.height),
            (width, height),
            Some(ResampleAlg::NearestNeighbour),
        )?;
        engine::read_outcome(gdal_sys::CPLErr::CE_None)?;
        Ok(buffer.into_shape_and_vec().1)
    }
}

impl Raster {
    /// Reads a computed raster from the level that is as fine as needed or a little finer, one to one, and takes the nearest of
    /// its pixels: a function that looks at the pixels around one is only told how far apart they are on a level.
    fn read_levelled(
        &self,
        band: &RasterBand,
        window: Window,
        width: usize,
        height: usize,
    ) -> Result<Vec<f64>> {
        let reduction =
            (window.width as f64 / width as f64).min(window.height as f64 / height as f64);
        let mut level = None;
        for index in 0..band.overview_count()? {
            let overview = band.overview(index as usize)?;
            let across = self.info.width as f64 / overview.x_size() as f64;
            if across <= reduction * (1.0 + 1e-9)
                && level.as_ref().is_none_or(|(_, known)| across > *known)
            {
                level = Some((overview, across));
            }
        }
        let (scales, chosen) = match &level {
            Some((overview, across)) => {
                let down = self.info.height as f64 / overview.y_size() as f64;
                ((*across, down), overview)
            }
            None => ((1.0, 1.0), band),
        };
        let (level_width, level_height) = chosen.size();
        // The pixels of the level that the window touches.
        let along = |start: usize, length: usize, scale: f64, whole: usize| {
            let from = ((start as f64 / scale).floor() as usize).min(whole.saturating_sub(1));
            let to =
                (((start + length) as f64 / scale).ceil() as usize).clamp(from + 1, whole.max(1));
            (from, to - from)
        };
        let (x, read_width) = along(window.x, window.width, scales.0, level_width);
        let (y, read_height) = along(window.y, window.height, scales.1, level_height);
        let read = Window {
            x,
            y,
            width: read_width,
            height: read_height,
        };
        let values = self.read_from(chosen, read, read.width, read.height)?;
        let mut taken = Vec::with_capacity(width * height);
        for row in 0..height {
            let middle =
                window.y as f64 + (row as f64 + 0.5) * window.height as f64 / height as f64;
            let row = ((middle / scales.1).floor() as usize).clamp(y, y + read.height - 1) - y;
            for column in 0..width {
                let middle =
                    window.x as f64 + (column as f64 + 0.5) * window.width as f64 / width as f64;
                let column =
                    ((middle / scales.0).floor() as usize).clamp(x, x + read.width - 1) - x;
                taken.push(values[row * read.width + column]);
            }
        }
        Ok(taken)
    }
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).map_err(|error| Error::new(error.to_string()))
}

fn open(path: &Path, layer: Option<&str>) -> Result<Raster> {
    engine::start();
    // GDAL gives names such as "/vsizip/..." or "GTIFF_DIR:1:..." a meaning of their own. An absolute path to a file
    // that exists is only ever that file.
    let metadata = fs::metadata(path).map_err(|error| Error::new(error.to_string()))?;
    if !metadata.is_file() {
        return Err(Error::new("not a file"));
    }
    // GDAL does not say when the system refuses, such as without permission or with too many files open.
    fs::File::open(path).map_err(|error| Error::new(error.to_string()))?;
    let path = absolute(path)?;
    if is_tiled(&path) && layer.is_none() {
        let (dataset, compression) = mbtiles::open(&path)?;
        let mut info = describe(&dataset, path, MBTILES.0, metadata.len())?;
        info.compression = compression.map(str::to_owned);
        return Ok(Raster::new(dataset, info));
    }
    if is_database(&path) {
        let (dataset, name) = package::open(&path, layer)?;
        let mut info = describe(&dataset, path, "GeoPackage", metadata.len())?;
        info.layer = Some(name);
        return Ok(Raster::new(dataset, info));
    }
    if let Some(markup) = Markup::of(&path).filter(|markup| markup.has_pictures()) {
        let (placed, name) = ground_pictures::open(&path, markup, layer)?;
        let mut info = describe(&placed.dataset, path, markup.format(), metadata.len())?;
        info.layer = Some(name);
        return Ok(Raster {
            _beneath: Some(placed.picture),
            ..Raster::new(placed.dataset, info)
        });
    }
    if layer.is_some() {
        return Err(Error::new(
            "only the rasters of a GeoPackage, KML or KMZ have names: this file is one raster",
        ));
    }
    if decoded::is_picture(&path) {
        return open_decoded(&path, metadata.len())?
            .ok_or_else(|| Error::new("the file has changed while it was opened"));
    }
    let opened = Dataset::open_ex(
        &path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_READONLY | GdalOpenFlags::GDAL_OF_RASTER,
            allowed_drivers: Some(&FORMATS.map(|format| format.0)),
            ..Default::default()
        },
    );
    if matches!(&opened, Err(GdalError::NullPointer { msg, .. }) if msg.contains("missing codec")) {
        engine::forget_error();
        if let Some(raster) = open_decoded(&path, metadata.len())? {
            return Ok(raster);
        }
    }
    let dataset = opened.map_err(|error| match error {
        // No message: none of the drivers recognised the file.
        GdalError::NullPointer { msg, .. } if msg.is_empty() => {
            let decoded = DECODED.iter().map(|format| format.0);
            let names: Vec<&str> = (FORMATS.iter().map(|format| format.1))
                .chain(decoded)
                .chain([MBTILES.0])
                .collect();
            let names = names.join(", ");
            Error::new(format!("not one of the kinds that can be opened: {names}"))
        }
        error => Error::from(error).about_opening(&path),
    })?;
    let driver = dataset.driver().short_name();
    let format = (FORMATS.iter().find(|format| format.0 == driver))
        .ok_or_else(|| Error::new(format!("GDAL opened it as {driver}")))?;
    let info = describe(&dataset, path, format.1, metadata.len())?;
    Ok(Raster::new(dataset, info))
}

/// A picture that is decoded here, or `None` for any other file.
fn open_decoded(path: &Path, file_size: u64) -> Result<Option<Raster>> {
    let Some((name, format, compression)) = decoded::stand_in(path)? else {
        return Ok(None);
    };
    let dataset = Dataset::open_ex(
        &name,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_READONLY | GdalOpenFlags::GDAL_OF_RASTER,
            allowed_drivers: Some(&["GTiff"]),
            ..Default::default()
        },
    )?;
    let mut info = describe(&dataset, path.to_owned(), format, file_size)?;
    info.compression = compression.map(str::to_owned);
    Ok(Some(Raster::new(dataset, info)))
}

/// What [`RasterInfo::format`] says of a raster that a file of GDAL computes.
pub(crate) const COMPUTED: &str = "computed";

/// What [`RasterInfo::format`] says of a folder of tiles.
const TILES: &str = "tiles";

/// A raster that a file of GDAL computes, which this program wrote. `reads_by_level` when each of its pixels is worked out from
/// those around it.
pub(crate) fn open_computed(path: &Path, reads_by_level: bool) -> Result<Raster> {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_READONLY | GdalOpenFlags::GDAL_OF_RASTER,
            allowed_drivers: Some(&["VRT"]),
            ..Default::default()
        },
    )?;
    let info = describe(&dataset, path.to_owned(), COMPUTED, 0)?;
    Ok(Raster {
        reads_by_level,
        ..Raster::new(dataset, info)
    })
}

/// Tiles that count as one raster. `path` is a file this program wrote over them.
pub(crate) fn open_tiled(path: &Path, tiled: &TiledRaster) -> Result<Raster> {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_READONLY | GdalOpenFlags::GDAL_OF_RASTER,
            allowed_drivers: Some(&["VRT"]),
            ..Default::default()
        },
    )?;
    let folder = tiled.folder().to_owned();
    let mut info = describe(&dataset, folder, TILES, tiled.file_size())?;
    tiled.complete(&mut info);
    Ok(Raster {
        tiled: Some(tiled.clone()),
        ..Raster::new(dataset, info)
    })
}

/// `tie` is a file this program wrote, which points to the raster and has the overviews beside it.
fn open_tied(path: &Path, tie: &Path) -> Result<Raster> {
    let own = open(path, None)?.info;
    let dataset = Dataset::open_ex(
        tie,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_READONLY | GdalOpenFlags::GDAL_OF_RASTER,
            allowed_drivers: Some(&["VRT"]),
            ..Default::default()
        },
    )?;
    let mut info = describe(&dataset, own.path, own.format, own.file_size)?;
    info.compression = own.compression;
    Ok(Raster {
        tie: Some(tie.to_owned()),
        ..Raster::new(dataset, info)
    })
}

const US_FOOT: &str = "US survey foot";

/// The foot that a coordinate system is in, if it is in one: that of its heights where it has them, or else that of its grid.
pub(crate) fn foot_of(crs: &gdal::spatial_ref::SpatialRef) -> Option<&'static str> {
    if crs.is_geographic() && !crs.is_compound() {
        return None;
    }
    let metres = match crs.is_compound() {
        // SAFETY: the handle and the name outlive the call, which takes no name of the unit when there is no place for it.
        true => unsafe {
            gdal_sys::OSRGetTargetLinearUnits(
                crs.to_c_hsrs(),
                c"VERT_CS".as_ptr(),
                std::ptr::null_mut(),
            )
        },
        false => crs.linear_units(),
    };
    // The two are 2 parts in a million apart. Older feet are within 4 parts in 100,000 of the international one.
    match metres {
        metres if (metres * 3937.0 / 1200.0 - 1.0).abs() < 1e-7 => Some(US_FOOT),
        metres if (metres / 0.3048 - 1.0).abs() < 1e-4 => Some("ft"),
        _ => None,
    }
}

fn describe(
    dataset: &Dataset,
    path: PathBuf,
    format: &'static str,
    file_size: u64,
) -> Result<RasterInfo> {
    let (width, height) = dataset.raster_size();
    let srs = dataset.spatial_ref().ok();
    let unit_of_crs = srs.as_ref().and_then(foot_of);
    let mut bands = Vec::new();
    let mut opacity_band = None;
    for (index, band) in dataset.rasterbands().enumerate() {
        let band = band?;
        if holds_opacity(&band) {
            opacity_band = Some(index + 1);
        }
        bands.push(BandInfo {
            data_type: type_name(&band),
            name: band.description().ok().and_then(|name| short(&name)),
            role: role(&band),
            wavelength: wavelength(&band),
            palette: palette(&band),
            nodata: band.no_data_value(),
            block_size: band.block_size(),
            overviews: band.overview_count()?.try_into().unwrap_or(0),
            unit: short(&band.unit()),
            unit_of_crs,
            conversion: (band.scale().unwrap_or(1.0), band.offset().unwrap_or(0.0)),
        });
    }
    let has_mask = match dataset.rasterband(1) {
        Ok(band) => {
            let flags = band.mask_flags()?;
            // A nodata value of the band itself, and an opacity band, are known already.
            let nodata = flags.is_nodata() && !flags.is_per_dataset();
            !(flags.is_all_valid() || flags.is_alpha() || nodata)
        }
        Err(_) => false,
    };
    let crs = srs.as_ref().map(Crs::of);
    let placement = dataset.geo_transform().ok().map(|transform| {
        let corner = |x: f64, y: f64| {
            (
                transform[0] + x * transform[1] + y * transform[2],
                transform[3] + x * transform[4] + y * transform[5],
            )
        };
        let (w, h) = (width as f64, height as f64);
        let corners = [
            corner(0.0, 0.0),
            corner(w, 0.0),
            corner(0.0, h),
            corner(w, h),
        ];
        let (x, y) = corner(w / 2.0, h / 2.0);
        Placement {
            west: corners.iter().map(|c| c.0).fold(f64::INFINITY, f64::min),
            south: corners.iter().map(|c| c.1).fold(f64::INFINITY, f64::min),
            east: corners
                .iter()
                .map(|c| c.0)
                .fold(f64::NEG_INFINITY, f64::max),
            north: corners
                .iter()
                .map(|c| c.1)
                .fold(f64::NEG_INFINITY, f64::max),
            pixel_width: transform[1].hypot(transform[4]),
            pixel_height: transform[2].hypot(transform[5]),
            centre: srs.and_then(|mut srs| crs::transform(&mut srs, 4326, x, y).ok()),
        }
    });
    Ok(RasterInfo {
        path,
        layer: None,
        format,
        file_size,
        width,
        height,
        bands,
        opacity_band,
        has_mask,
        compression: dataset
            .metadata_item("COMPRESSION", "IMAGE_STRUCTURE")
            .map(|name| printable(&name)),
        crs,
        placement,
    })
}

unsafe extern "C" {
    /// `GTIFFSetMaxZError`, by the name that C++ compilers give it. A file with LERC compression can allow its values to be a
    /// little off. Without this, each time a block is written again they would move by that much once more.
    #[cfg_attr(windows, link_name = "?GTIFFSetMaxZError@@YAXPEAXN@Z")]
    #[cfg_attr(not(windows), link_name = "_Z17GTIFFSetMaxZErrorPvd")]
    fn set_allowed_error(dataset: gdal_sys::GDALDatasetH, most: std::ffi::c_double);
}

/// How many bytes one value of the band takes.
pub(crate) fn value_bytes(band: &RasterBand) -> usize {
    // SAFETY: the handle belongs to `band`, which outlives the call. The second call only looks up the size of a type.
    unsafe {
        let value_type = gdal_sys::GDALGetRasterDataType(band.c_rasterband());
        gdal_sys::GDALGetDataTypeSizeBytes(value_type) as usize
    }
}

/// Reads pixels as the file stores them, into `pixels`, which is resized to fit.
pub(crate) fn read_raw(band: &RasterBand, window: Window, pixels: &mut Vec<u8>) -> Result<()> {
    read_raw_resized(band, window, (window.width, window.height), pixels)
}

/// The same for a result of another size, which gets the nearest pixels, from an overview if there is one.
pub(crate) fn read_raw_resized(
    band: &RasterBand,
    window: Window,
    (width, height): (usize, usize),
    pixels: &mut Vec<u8>,
) -> Result<()> {
    let number = |value: usize| {
        c_int::try_from(value).map_err(|_| Error::new("the area to read is too large"))
    };
    // SAFETY: the handle belongs to `band`, which outlives the call.
    let pixel_type = unsafe { gdal_sys::GDALGetRasterDataType(band.c_rasterband()) };
    let bytes = width * height * value_bytes(band);
    // What an earlier read left is overwritten, so it needs no clearing: that takes long for large blocks.
    pixels
        .try_reserve_exact(bytes.saturating_sub(pixels.len()))
        .map_err(|_| Error::new("not enough memory"))?;
    pixels.resize(bytes, 0);
    engine::forget_error();
    // SAFETY: the buffer holds exactly the pixels asked for, packed without gaps. GDAL checks the window.
    let outcome = unsafe {
        gdal_sys::GDALRasterIO(
            band.c_rasterband(),
            gdal_sys::GDALRWFlag::GF_Read,
            number(window.x)?,
            number(window.y)?,
            number(window.width)?,
            number(window.height)?,
            pixels.as_mut_ptr().cast(),
            number(width)?,
            number(height)?,
            pixel_type,
            0,
            0,
        )
    };
    engine::read_outcome(outcome)
}

/// Writes pixels as the file stores them. What goes wrong with the disk can show only when the file is closed.
pub(crate) fn write_raw(band: &RasterBand, window: Window, pixels: &[u8]) -> Result<()> {
    let number = |value: usize| {
        c_int::try_from(value).map_err(|_| Error::new("the area to write is too large"))
    };
    assert_eq!(
        pixels.len(),
        window.width * window.height * value_bytes(band)
    );
    engine::forget_error();
    // SAFETY: the handle belongs to `band`, which outlives the calls. The buffer holds exactly the pixels of the window,
    // packed without gaps, and GDAL only reads it when it writes. GDAL checks the window.
    let outcome = unsafe {
        gdal_sys::GDALRasterIO(
            band.c_rasterband(),
            gdal_sys::GDALRWFlag::GF_Write,
            number(window.x)?,
            number(window.y)?,
            number(window.width)?,
            number(window.height)?,
            pixels.as_ptr().cast_mut().cast(),
            number(window.width)?,
            number(window.height)?,
            gdal_sys::GDALGetRasterDataType(band.c_rasterband()),
            0,
            0,
        )
    };
    match engine::system_error() {
        Some(error) => Err(error),
        None if outcome == gdal_sys::CPLErr::CE_None => Ok(()),
        None => Err(engine::last_error()),
    }
}

/// Not `band.band_type()`, which knows no complex numbers.
fn type_name(band: &RasterBand) -> String {
    // SAFETY: the handle belongs to `band`, which outlives the call. The name is a constant inside GDAL, or null.
    let name = unsafe {
        let name =
            gdal_sys::GDALGetDataTypeName(gdal_sys::GDALGetRasterDataType(band.c_rasterband()));
        (!name.is_null()).then(|| CStr::from_ptr(name).to_string_lossy().into_owned())
    };
    name.unwrap_or_else(|| "Unknown".into())
}

/// The same as [`BandInfo::role`].
fn role(band: &RasterBand) -> Option<String> {
    // SAFETY: the handle belongs to `band`, which outlives the call. The name is a constant inside GDAL, or null.
    unsafe {
        let role = gdal_sys::GDALGetRasterColorInterpretation(band.c_rasterband());
        let name = gdal_sys::GDALGetColorInterpretationName(role);
        (role != gdal_sys::GDALColorInterp::GCI_Undefined && !name.is_null())
            .then(|| CStr::from_ptr(name).to_string_lossy().into_owned())
    }
}

/// The same as [`BandInfo::wavelength`], as GDAL keeps it since 3.10.
fn wavelength(band: &RasterBand) -> Option<f64> {
    let text = band.metadata_item("CENTRAL_WAVELENGTH_UM", "IMAGERY")?;
    let wavelength: f64 = text.trim().parse().ok()?;
    (wavelength.is_finite() && wavelength > 0.0 && wavelength < 1000.0).then_some(wavelength)
}

/// The same as [`BandInfo::palette`].
fn palette(band: &RasterBand) -> Option<Arc<[[u8; 4]]>> {
    /// As many as a TIFF file can have: one for each value of 16 bits.
    const MOST: usize = 65_536;
    let table = band.color_table()?;
    let level = |part: i16| part.clamp(0, 255) as u8;
    (0..table.entry_count().min(MOST))
        .map(|value| {
            let entry = table.entry_as_rgb(value)?;
            Some([entry.r, entry.g, entry.b, entry.a].map(level))
        })
        .collect()
}

fn holds_opacity(band: &RasterBand) -> bool {
    // Not `band.color_interpretation()`, which panics on the roles GDAL 3.10 added, such as near infrared.
    // SAFETY: the handle belongs to `band`, which outlives the call.
    let role = unsafe { gdal_sys::GDALGetRasterColorInterpretation(band.c_rasterband()) };
    role == gdal_sys::GDALColorInterp::GCI_AlphaBand
}

/// Counts 8 bytes a pixel, the most a band of real numbers uses.
pub(crate) fn check_block_size((width, height): (usize, usize)) -> Result<()> {
    match width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(8))
    {
        Some(bytes) if bytes > 0 && bytes <= MAX_BLOCK_BYTES => Ok(()),
        _ => Err(Error::new(format!(
            "the file stores its pixels in blocks of {width} x {height}, which is too large"
        ))),
    }
}
