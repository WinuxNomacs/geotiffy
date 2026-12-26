//! The kinds of file that a raster can be written as besides GeoTIFF. Every tool finishes its pixels first, and here they are
//! given to a file of another kind, which is read back and compared.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read as _, Write};
use std::path::Path;

use gdal::Dataset;
use gdal::raster::RasterBand;
use gdal::{DatasetOptions, GdalOpenFlags};

use crate::convert::{Compression, ConvertOptions, Layout, check_blocks, read_values, same_place};
use crate::crs::Conversion;
use crate::error::{Error, Result};
use crate::features::Separator;
use crate::job::{OnProgress, report};
use crate::made_by::Recording;
use crate::new_file::NewFile;
use crate::numbers::Numbers;
use crate::parts::Parts;
use crate::placed::Affine;
use crate::raster::{Raster, Window};
use crate::translate::{pick, translate};

/// The part of the work that writing is. The rest is reading back.
const WRITING: f64 = 0.6;

/// How well JPEG keeps a picture when nobody says, as in a GeoTIFF.
const USUAL_QUALITY: u8 = 90;

/// A kind of file that a raster can be written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RasterFormat {
    #[default]
    GeoTiff,
    Png,
    /// Loses detail.
    Jpeg,
    /// Loses no detail, unless the compression says how much.
    WebP,
    Imagine,
    AsciiGrid,
    GeoPackage,
    Xyz,
}

impl RasterFormat {
    pub const ALL: [RasterFormat; 8] = [
        RasterFormat::GeoTiff,
        RasterFormat::Png,
        RasterFormat::Jpeg,
        RasterFormat::WebP,
        RasterFormat::Imagine,
        RasterFormat::AsciiGrid,
        RasterFormat::GeoPackage,
        RasterFormat::Xyz,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RasterFormat::GeoTiff => "GeoTIFF",
            RasterFormat::Png => "PNG",
            RasterFormat::Jpeg => "JPEG",
            RasterFormat::WebP => "WebP",
            RasterFormat::Imagine => "ERDAS Imagine",
            RasterFormat::AsciiGrid => "ASCII grid",
            RasterFormat::GeoPackage => "GeoPackage",
            RasterFormat::Xyz => "XYZ text",
        }
    }

    /// What the names of such files end in, in small letters. The first one is the usual one.
    pub fn endings(self) -> &'static [&'static str] {
        match self {
            RasterFormat::GeoTiff => &["tif", "tiff"],
            RasterFormat::Png => &["png"],
            RasterFormat::Jpeg => &["jpg", "jpeg"],
            RasterFormat::WebP => &["webp"],
            RasterFormat::Imagine => &["img"],
            RasterFormat::AsciiGrid => &["asc"],
            RasterFormat::GeoPackage => &["gpkg"],
            RasterFormat::Xyz => &["xyz"],
        }
    }

    /// The kind that a file is to be, by the ending of its name.
    pub fn of(file: &Path) -> Result<RasterFormat> {
        let ending = file.extension().unwrap_or_default().to_ascii_lowercase();
        (RasterFormat::ALL.into_iter())
            .find(|format| format.endings().iter().any(|known| ending == *known))
            .ok_or_else(|| {
                let others: Vec<String> = (RasterFormat::ALL[1..].iter())
                    .map(|format| format!(".{}", format.endings()[0]))
                    .collect();
                Error::new(format!(
                    "its name must end in .tif or .tiff, or for another kind of file in {}",
                    others.join(", ")
                ))
            })
    }

    /// The files written beside it, by what they have in place of its ending: where it lies, or the rest of what is too large.
    pub(crate) fn others(self) -> &'static [&'static str] {
        match self {
            RasterFormat::Png => &["pgw"],
            RasterFormat::Jpeg => &["jgw"],
            RasterFormat::WebP => &["wpw"],
            RasterFormat::Imagine => &["ige"],
            RasterFormat::AsciiGrid | RasterFormat::Xyz => &["prj"],
            RasterFormat::GeoTiff | RasterFormat::GeoPackage => &[],
        }
    }

    /// Whether such a file can hold the record of how it was made.
    pub fn can_say_how_it_was_made(self) -> bool {
        !self.is_text()
    }

    fn is_text(self) -> bool {
        matches!(self, RasterFormat::AsciiGrid | RasterFormat::Xyz)
    }

    /// Whether no value can stand for no data in such a file: it hides pixels in another way.
    pub(crate) fn takes_no_nodata(self, numbers: Option<Numbers>) -> bool {
        match self {
            RasterFormat::WebP => true,
            RasterFormat::GeoPackage => numbers == Some(Numbers::UInt8),
            _ => false,
        }
    }

    /// Whether only a value can stand for no data in it.
    pub(crate) fn needs_nodata(self, numbers: Option<Numbers>) -> bool {
        self == RasterFormat::GeoPackage && numbers != Some(Numbers::UInt8)
    }

    /// Whether it can hold bands of this kind.
    fn check(self, numbers: Option<Numbers>, colours: usize, has_palette: bool) -> Result<()> {
        use Numbers::{Float32, Int16, Int64, UInt8, UInt16, UInt64};
        let refused = |what: &str| Err(Error::new(format!("{} {what}", self.name())));
        let is_large = matches!(numbers, None | Some(Int64 | UInt64));
        match self {
            RasterFormat::GeoTiff => Ok(()),
            RasterFormat::Png if !matches!(numbers, Some(UInt8 | UInt16)) => refused(
                "holds whole numbers of 8 or 16 bits from 0 on: choose such numbers too, or another format",
            ),
            RasterFormat::Png if ![1, 3].contains(&colours) => {
                refused("holds one or three bands: choose some of them, or another format")
            }
            // As the compression of the same name in a GeoTIFF.
            RasterFormat::Png | RasterFormat::Jpeg | RasterFormat::WebP => Ok(()),
            _ if is_large => refused(
                "does not hold this kind of number: choose another kind too, or another format",
            ),
            RasterFormat::Imagine => Ok(()),
            RasterFormat::AsciiGrid | RasterFormat::Xyz if colours != 1 => {
                refused("holds one band: choose one, or another format")
            }
            RasterFormat::AsciiGrid | RasterFormat::Xyz => Ok(()),
            RasterFormat::GeoPackage if has_palette => {
                refused("holds no palette: choose another format")
            }
            RasterFormat::GeoPackage => match (numbers, colours) {
                (Some(UInt8), 1 | 3) | (Some(Int16 | UInt16 | Float32), 1) => Ok(()),
                _ => refused(
                    "holds one or three bands of whole numbers of 8 bits from 0 on, or one of whole numbers of 16 bits or of fractions of 32 bits: choose such, or another format",
                ),
            },
        }
    }
}

/// How XYZ text is written. An ASCII grid takes none of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XyzText {
    pub separator: Separator,
    /// Whether the first line names the columns.
    pub has_header: bool,
    /// Written for pixels without data, which have no line otherwise.
    pub missing: Option<f64>,
}

impl Default for XyzText {
    fn default() -> Self {
        XyzText {
            separator: Separator::Spaces,
            has_header: false,
            missing: None,
        }
    }
}

impl ConvertOptions {
    /// These options for a file of this name, which says what kind of file it is.
    pub fn for_file(&self, file: &Path) -> Result<ConvertOptions> {
        self.for_format(RasterFormat::of(file)?)
    }

    /// Fails when the compression or the layout is one that such files do not have.
    pub fn for_format(&self, format: RasterFormat) -> Result<ConvertOptions> {
        let usual = ConvertOptions::default();
        let compression = match (format, self.compression) {
            (RasterFormat::GeoTiff, asked) => asked,
            (RasterFormat::Jpeg, asked) if asked == usual.compression => Compression::Jpeg {
                quality: USUAL_QUALITY,
            },
            (RasterFormat::WebP, asked) if asked == usual.compression => {
                Compression::Webp { quality: None }
            }
            (_, asked) if asked == usual.compression => asked,
            (RasterFormat::Jpeg | RasterFormat::GeoPackage, asked @ Compression::Jpeg { .. })
            | (RasterFormat::WebP, asked @ Compression::Webp { .. })
            | (RasterFormat::GeoPackage, asked @ Compression::Webp { quality: Some(_) })
            | (RasterFormat::Imagine, asked @ Compression::None) => asked,
            (_, asked) => {
                return Err(Error::new(format!(
                    "the compression {} is not one of {} files",
                    asked.words(),
                    format.name()
                )));
            }
        };
        if format != RasterFormat::GeoTiff && self.layout != Layout::Tiles {
            return Err(Error::new(format!(
                "only a GeoTIFF file has a layout, and this is to be {}",
                format.name()
            )));
        }
        if format != RasterFormat::Xyz && self.xyz != XyzText::default() {
            return Err(Error::new(format!(
                "only XYZ text has a separator, a header and a value for missing points, and this is to be {}",
                format.name()
            )));
        }
        if self.xyz.missing.is_some_and(|value| !value.is_finite()) {
            return Err(Error::new(
                "the value for missing points has to be a number",
            ));
        }
        if !format.can_say_how_it_was_made() && self.record {
            return Err(Error::new(format!(
                "{} cannot say how it was made",
                format.name()
            )));
        }
        Ok(ConvertOptions {
            format,
            compression,
            ..self.clone()
        })
    }

    /// Whether a file of this kind can hold the bands.
    pub(crate) fn check_format(
        &self,
        numbers: Option<Numbers>,
        colours: usize,
        has_palette: bool,
    ) -> Result<()> {
        (self.format).check(numbers, colours, has_palette)
    }
}

/// Fails when a file of this kind cannot have so many pixels.
pub(crate) fn check_size(format: RasterFormat, (width, height): (usize, usize)) -> Result<()> {
    let most = match format {
        RasterFormat::Jpeg => 65_500,
        RasterFormat::WebP => 16_383,
        _ => return Ok(()),
    };
    if width.max(height) <= most {
        return Ok(());
    }
    Err(Error::new(format!(
        "{} holds at most {most} x {most} pixels, and the result would have {width} x {height}: choose larger pixels, a smaller area \
         or another format",
        format.name()
    )))
}

/// Gives pixels that are complete to a new file of another kind than GeoTIFF, and compares it with them.
pub(crate) fn export(
    pixels: &Raster,
    new: &NewFile,
    options: &ConvertOptions,
    recording: Option<&Recording>,
    on_progress: OnProgress,
) -> Result<()> {
    let format = options.format;
    check_size(format, (pixels.info().width, pixels.info().height))?;
    check_place(format, pixels)?;
    if format.is_text() {
        return export_text(pixels, new, options, on_progress);
    }
    let held = prepared(pixels, format)?;
    let prepared = &held.dataset;
    let arguments = arguments(options, new.path(), prepared.raster_count());
    translate(prepared, new.path(), &arguments, &mut |done| {
        on_progress(done * WRITING)
    })?;
    if let (Some(transform), Some(ending)) = (pixels.transform(), world_file(format)) {
        write_place(&new.path().with_extension(ending), transform)?;
    }
    if let Some(recording) = recording {
        // Most keep it in a file beside them, which GDAL writes as it closes the dataset.
        let access = match format {
            RasterFormat::GeoPackage => GdalOpenFlags::GDAL_OF_UPDATE,
            _ => GdalOpenFlags::GDAL_OF_READONLY,
        };
        let mut dataset = Dataset::open_ex(
            new.path(),
            DatasetOptions {
                open_flags: access | GdalOpenFlags::GDAL_OF_RASTER,
                ..Default::default()
            },
        )?;
        recording.write(&mut dataset)?;
        dataset.close()?;
    }
    let copy = Raster::open(new.path())
        .map_err(|error| error.context("the new file cannot be read back"))?;
    compare(pixels, prepared, &copy, options, &mut |done| {
        on_progress(WRITING + done * (1.0 - WRITING))
    })
}

fn world_file(format: RasterFormat) -> Option<&'static str> {
    match format {
        RasterFormat::Png | RasterFormat::Jpeg | RasterFormat::WebP => {
            format.others().first().copied()
        }
        _ => None,
    }
}

/// Fails when the file could not say where the pixels lie.
fn check_place(format: RasterFormat, pixels: &Raster) -> Result<()> {
    let needs_north_up = format.is_text() || format == RasterFormat::GeoPackage;
    let transform = pixels.transform();
    if format == RasterFormat::GeoPackage && transform.is_none() {
        return Err(Error::new(
            "a GeoPackage needs to know where it lies, which the file does not say",
        ));
    }
    match transform {
        Some([_, across, turned, _, other, down]) if needs_north_up => {
            let is_turned = turned != 0.0 || other != 0.0 || across <= 0.0;
            if is_turned || format == RasterFormat::GeoPackage && down > 0.0 {
                return Err(Error::new(format!(
                    "{} only holds pixels in rows from west to east, from the north on, and those of this file are turned: name a \
                     coordinate system to convert to, or choose another format",
                    format.name()
                )));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Bands read from others, which are closed after them.
struct Prepared {
    dataset: Dataset,
    _first: Option<Dataset>,
}

/// The bands as the new file has them: what a mask hides, a band of opacity hides.
fn prepared(pixels: &Raster, format: RasterFormat) -> Result<Prepared> {
    let info = pixels.info();
    let count = info.bands.len();
    let mut arguments = Vec::new();
    let mut first = None;
    let is_photograph = pixels.colours().len() == 3 && info.bands[0].data_type == "Byte";
    let takes_opacity = matches!(
        format,
        RasterFormat::Png | RasterFormat::WebP | RasterFormat::GeoPackage
    );
    let mut colours = Vec::new();
    if is_photograph {
        colours.extend(["red", "green", "blue"]);
    }
    if info.has_mask && takes_opacity {
        for band in 1..=count {
            arguments.extend(["-b".to_owned(), band.to_string()]);
        }
        arguments.extend(["-b", "mask", "-mask", "none"].map(String::from));
        if info.bands[0].data_type == "UInt16" {
            // As opaque as a band of 16 bits says it. GDAL only does it to a band that is not a mask any more.
            arguments.extend(["-ot", "UInt16"].map(String::from));
            first = Some(pick(pixels.dataset(), &arguments)?);
            arguments = vec![format!("-scale_{}", count + 1)];
            arguments.extend(["0", "255", "0", "65535"].map(String::from));
        }
        if !is_photograph {
            colours.push("gray");
        }
        colours.push("alpha");
    } else if is_photograph && pixels.hiding_band().is_some() {
        colours.push("alpha");
    }
    if !colours.is_empty() && colours.len() == count + usize::from(info.has_mask && takes_opacity) {
        arguments.extend(["-colorinterp".to_owned(), colours.join(",")]);
    }
    Ok(Prepared {
        dataset: pick(first.as_ref().unwrap_or(pixels.dataset()), &arguments)?,
        _first: first,
    })
}

/// For `translate`.
fn arguments(options: &ConvertOptions, result: &Path, bands: usize) -> Vec<String> {
    let mut settings = Vec::new();
    let driver = match options.format {
        RasterFormat::Png => "PNG",
        RasterFormat::Jpeg => "JPEG",
        RasterFormat::WebP => "WEBP",
        RasterFormat::Imagine => "HFA",
        RasterFormat::GeoPackage => "GPKG",
        RasterFormat::GeoTiff | RasterFormat::AsciiGrid | RasterFormat::Xyz => {
            unreachable!("written in another way")
        }
    };
    let quality = match options.compression {
        Compression::Jpeg { quality } => Some(quality),
        Compression::Webp { quality } => quality,
        _ => None,
    };
    match options.format {
        RasterFormat::Imagine => settings.push(
            match options.compression {
                Compression::None => "COMPRESSED=NO",
                _ => "COMPRESSED=YES",
            }
            .to_owned(),
        ),
        RasterFormat::WebP if quality.is_none() => {
            // The colours of hidden pixels stay too.
            settings.extend(["LOSSLESS=YES", "EXACT=1"].map(String::from));
        }
        RasterFormat::GeoPackage => {
            let name = result.file_stem().unwrap_or_default().to_string_lossy();
            settings.push(format!("RASTER_TABLE={name}"));
            let tiles = match options.compression {
                Compression::Jpeg { .. } if bands.is_multiple_of(2) => Some("PNG_JPEG"),
                Compression::Jpeg { .. } => Some("JPEG"),
                Compression::Webp { .. } => Some("WEBP"),
                // By itself GDAL takes JPEG for some.
                _ if bands > 1 => Some("PNG"),
                _ => None,
            };
            settings.extend(tiles.map(|tiles| format!("TILE_FORMAT={tiles}")));
        }
        _ => {}
    }
    settings.extend(quality.map(|quality| format!("QUALITY={quality}")));
    let mut arguments = vec!["-of".to_owned(), driver.to_owned()];
    for setting in settings {
        arguments.extend(["-co".to_owned(), setting]);
    }
    arguments
}

/// A world file: the size of a pixel and the middle of the first one, a number in each line.
fn write_place(file: &Path, transform: [f64; 6]) -> Result<()> {
    let [_, across, down_x, _, across_y, down] = transform;
    let (x, y) = Affine(transform).apply((0.5, 0.5));
    let lines = [across, across_y, down_x, down, x, y].map(|number| format!("{number}\n"));
    std::fs::write(file, lines.concat()).map_err(cannot)
}

fn cannot(error: std::io::Error) -> Error {
    Error::new(error.to_string())
}

/// Fails unless the copy means the same as the pixels, and holds the same values where it can.
fn compare(
    pixels: &Raster,
    prepared: &Dataset,
    copy: &Raster,
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<()> {
    let format = options.format;
    let (old, new) = (pixels.info(), copy.info());
    let lost = |what: &str| {
        Err(Error::new(format!(
            "{} does not keep its {what}",
            format.name()
        )))
    };
    if (old.width, old.height) != (new.width, new.height) {
        return lost("size");
    }
    if !same_place(pixels.transform(), copy.dataset()) {
        return lost("position");
    }
    match (&old.crs, &new.crs) {
        (None, _) => {}
        (Some(old), Some(new)) if Conversion::between(old, new)?.is_none() => {}
        _ => return lost("coordinate system"),
    }
    let count = prepared.raster_count();
    if new.bands.len() < count {
        return lost("bands");
    }
    for (old, new) in old.bands.iter().zip(&new.bands) {
        if old.data_type != new.data_type {
            return lost("kind of number");
        }
        if old.conversion != new.conversion {
            return lost(
                "scale of the values, which are stored as other numbers than they stand for",
            );
        }
        let holds_nodata = !format.takes_no_nodata(Numbers::named(&old.data_type))
            && !options.compression.loses_detail();
        // It can be another value, as in a GeoPackage of 16 bits. What is not a number needs nobody to say that it is no data,
        // which a GeoPackage cannot.
        let is_needed = old.nodata.is_some_and(|value| !value.is_nan());
        if holds_nodata && is_needed && new.nodata.is_none() {
            return lost("value for no data");
        }
    }
    let hides = |raster: &Raster| raster.info().has_mask || raster.hiding_band().is_some();
    if hides(pixels) && !hides(copy) {
        return lost("transparency");
    }
    if options.compression.loses_detail() {
        return check_blocks(copy, on_progress);
    }

    let numbers = Numbers::named(&old.bands[0].data_type);
    let block = new.bands[0].block_size;
    let parts = Parts::smaller(new.width, new.height, block, 1024 * 1024);
    let opacity = pixels
        .hiding_band()
        .or((count > old.bands.len()).then_some(count));
    let all = parts.count();
    for (done, window) in parts.windows().enumerate() {
        report(on_progress, done, all)?;
        let shown = match opacity {
            Some(band) => Some(read_values(&prepared.rasterband(band)?, window)?),
            None => None,
        };
        for number in 1..=count {
            let old = read_values(&prepared.rasterband(number)?, window)?;
            let new = read_values(&copy.band(number)?, window)
                .map_err(|error| error.context("the new file cannot be read back"))?;
            // Those of opacity have no value for it.
            let about = (
                pixels.info().bands.get(number - 1),
                &copy.info().bands[number - 1],
            );
            let is_same = (old.iter().zip(&new).enumerate()).all(|(index, (&old, &new))| {
                let is_hidden = shown.as_ref().is_some_and(|shown| shown[index] == 0.0);
                let is_missing = old.is_nan() || about.0.is_some_and(|it| it.is_missing(old));
                match is_missing {
                    true if format.takes_no_nodata(numbers) => is_hidden || old == new,
                    true => new.is_nan() || about.1.is_missing(new),
                    false if about.1.is_missing(new) => false,
                    false => old == new || is_hidden && Some(number) != opacity,
                }
            });
            if !is_same {
                return Err(Error::new(format!(
                    "the new file differs in its pixels, in the {} x {} from {}, {}",
                    window.width, window.height, window.x, window.y
                )));
            }
        }
        if old.has_mask && opacity.is_none() {
            let (old, new) = (prepared.rasterband(1)?, copy.band(1)?);
            let (old, new) = (old.open_mask_band()?, new.open_mask_band()?);
            if read_values(&old, window)? != read_values(&new, window)? {
                return lost("mask");
            }
        }
    }
    report(on_progress, 1, 1)
}

/// The lines of a file of text, which are made twice: to be written, and to be compared with what was.
struct Lines<'a> {
    pixels: &'a Raster,
    band: RasterBand<'a>,
    mask: Option<RasterBand<'a>>,
    transform: [f64; 6],
    options: &'a ConvertOptions,
    /// What an ASCII grid has for no data.
    missing: f64,
}

fn export_text(
    pixels: &Raster,
    new: &NewFile,
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<()> {
    let info = pixels.info();
    let height = info.height as f64;
    let band = pixels.band(1)?;
    let mut lines = Lines {
        pixels,
        band: pixels.band(1)?,
        mask: match info.has_mask || pixels.hiding_band().is_some() {
            true => Some(band.open_mask_band()?),
            false => None,
        },
        // A file that does not say where it lies has its corner in the south and west at 0, 0.
        transform: (pixels.transform()).unwrap_or([0.0, 1.0, 0.0, height, 0.0, -1.0]),
        options,
        missing: 0.0,
    };
    let mut share = 1.0 / 3.0;
    if options.format == RasterFormat::AsciiGrid {
        lines.missing = lines.unused(&mut |done| on_progress(done * share))?;
    } else {
        share = 0.0;
    }
    let half = (1.0 - share) / 2.0;
    let file = File::create_new(new.path()).map_err(cannot)?;
    let mut writer = BufWriter::with_capacity(1024 * 1024, file);
    let points = lines.give(&mut writer, &mut |done| on_progress(share + done * half))?;
    writer.flush().map_err(cannot)?;
    drop(writer);
    if points == 0 {
        return Err(Error::new("none of its pixels holds data"));
    }
    if let Ok(system) = pixels.dataset().spatial_ref() {
        // As other programs read it.
        system.morph_to_esri()?;
        std::fs::write(new.path().with_extension("prj"), system.to_wkt()?).map_err(cannot)?;
    }
    let mut same = Same {
        file: BufReader::with_capacity(1024 * 1024, File::open(new.path()).map_err(cannot)?),
        read: Vec::new(),
    };
    let comparing = &mut |done| on_progress(share + half + done * half);
    lines
        .give(&mut same, comparing)
        .map_err(|error| error.context("the new file does not hold what was written"))?;
    report(on_progress, 1, 1)
}

/// Takes what a file should hold, and fails where it does not.
struct Same {
    file: BufReader<File>,
    read: Vec<u8>,
}

impl Write for Same {
    fn write(&mut self, wanted: &[u8]) -> std::io::Result<usize> {
        self.read.resize(wanted.len(), 0);
        self.file.read_exact(&mut self.read)?;
        match self.read == wanted {
            true => Ok(wanted.len()),
            false => Err(std::io::Error::other("it differs")),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Lines<'_> {
    /// Goes through the rows from the north on, with the values they stand for. What is missing is not a number.
    fn rows(
        &self,
        on_progress: OnProgress,
        mut take: impl FnMut(usize, &[f64]) -> Result<()>,
    ) -> Result<()> {
        let info = self.pixels.info();
        let about = &info.bands[0];
        let (scale, offset) = about.conversion;
        let is_small = about.data_type == "Float32";
        let (width, height) = (info.width, info.height);
        let at_once = (1024 * 1024 / width).clamp(1, height);
        // Some files start in the south.
        let is_upwards = self.transform[5] > 0.0;
        for first in (0..height).step_by(at_once) {
            report(on_progress, first, height)?;
            let rows = at_once.min(height - first);
            let window = Window {
                x: 0,
                y: match is_upwards {
                    true => height - first - rows,
                    false => first,
                },
                width,
                height: rows,
            };
            let mut values = read_values(&self.band, window)?;
            let mask = match &self.mask {
                Some(mask) => Some(read_values(mask, window)?),
                None => None,
            };
            for (index, value) in values.iter_mut().enumerate() {
                let is_hidden = mask.as_ref().is_some_and(|mask| mask[index] == 0.0);
                if is_hidden || about.is_missing(*value) || !value.is_finite() {
                    *value = f64::NAN;
                } else {
                    if is_small {
                        // 0.1 in 32 bits, and not 0.10000000149011612.
                        *value = crate::identify::shortest(*value);
                    }
                    if (scale, offset) != (1.0, 0.0) {
                        *value = *value * scale + offset;
                    }
                }
            }
            for row in 0..rows {
                let from = if is_upwards { rows - 1 - row } else { row };
                take(first + row, &values[from * width..(from + 1) * width])?;
            }
        }
        Ok(())
    }

    /// A value for no data that no pixel holds.
    fn unused(&self, on_progress: OnProgress) -> Result<f64> {
        let mut lowest = f64::INFINITY;
        self.rows(on_progress, |_, values| {
            lowest = values.iter().copied().fold(lowest, f64::min);
            Ok(())
        })?;
        let about = &self.pixels.info().bands[0];
        // It is in the numbers of the file, and not in what they stand for.
        let is_plain = about.conversion == (1.0, 0.0);
        let own = (about.nodata).filter(|own| is_plain && own.is_finite() && *own < lowest);
        let usual = [-9999.0, -99999.0, -9_999_999.0, -1e30, -1e300];
        (own.into_iter().chain(usual))
            .find(|value| *value < lowest)
            .ok_or_else(|| Error::new("no value is left to stand for no data"))
    }

    /// Hands over the text, and says how many pixels hold data.
    fn give(&self, to: &mut dyn Write, on_progress: OnProgress) -> Result<u64> {
        let info = self.pixels.info();
        let [west, across, _, corner, _, down] = self.transform;
        let height = down.abs();
        let north = corner.max(corner + down * info.height as f64);
        let mut points = 0;
        let mut line = String::new();
        let is_grid = self.options.format == RasterFormat::AsciiGrid;
        let text = self.options.xyz;
        let separator = match text.separator {
            Separator::Comma => ',',
            Separator::Semicolon => ';',
            Separator::Tab => '\t',
            Separator::Spaces => ' ',
        };
        use std::fmt::Write as _;
        if is_grid {
            let south = north - height * info.height as f64;
            let size = match (across - height).abs() <= across * 1e-9 {
                true => format!("cellsize     {across}\n"),
                false => format!("dx           {across}\ndy           {height}\n"),
            };
            line = format!(
                "ncols        {}\nnrows        {}\nxllcorner    {west}\nyllcorner    {south}\n{size}NODATA_value  {}\n",
                info.width, info.height, self.missing
            );
            to.write_all(line.as_bytes()).map_err(cannot)?;
        } else if text.has_header {
            line = format!("X{separator}Y{separator}Z\n");
            to.write_all(line.as_bytes()).map_err(cannot)?;
        }
        self.rows(on_progress, |row, values| {
            line.clear();
            let y = tidy(north - height * (row as f64 + 0.5), height);
            for (column, &value) in values.iter().enumerate() {
                points += u64::from(!value.is_nan());
                if is_grid {
                    let value = if value.is_nan() { self.missing } else { value };
                    let before = if column == 0 { "" } else { " " };
                    write!(line, "{before}{value}").expect("writing to memory succeeds");
                    continue;
                }
                let Some(value) = Some(value).filter(|it| !it.is_nan()).or(text.missing) else {
                    continue;
                };
                let x = tidy(west + across * (column as f64 + 0.5), across);
                writeln!(line, "{x}{separator}{y}{separator}{value}")
                    .expect("writing to memory succeeds");
            }
            if is_grid {
                line.push('\n');
            }
            to.write_all(line.as_bytes()).map_err(cannot)
        })?;
        Ok(points)
    }
}

/// Without the digits that computing adds: to within a millionth of a pixel.
fn tidy(place: f64, pixel: f64) -> f64 {
    let digits = (6.0 - pixel.log10().floor()).clamp(0.0, 15.0) as usize;
    format!("{place:.digits$}").parse().unwrap_or(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_says_the_kind_of_file() {
        for (name, format) in [
            ("a.TIF", RasterFormat::GeoTiff),
            ("a.jpeg", RasterFormat::Jpeg),
            ("a.b.xyz", RasterFormat::Xyz),
        ] {
            assert_eq!(RasterFormat::of(Path::new(name)).unwrap(), format);
        }
        for name in ["a", "a.jp2", "png"] {
            let error = RasterFormat::of(Path::new(name)).unwrap_err().to_string();
            assert!(
                error.contains("must end in .tif or .tiff") && error.contains(".png, .jpg, .webp"),
                "{error}"
            );
        }
    }

    #[test]
    fn a_place_is_written_without_what_computing_adds() {
        assert_eq!(tidy(500_000.1 + 0.2, 0.1).to_string(), "500000.3");
        assert_eq!(
            tidy(6.0 + 0.5 / 3600.0, 1.0 / 3600.0).to_string(),
            "6.0001388889"
        );
        assert_eq!(tidy(500_000.0, 1000.0).to_string(), "500000");
    }
}
