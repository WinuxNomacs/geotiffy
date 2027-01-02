//! Synthetic GeoTIFF files for the tests, with a value in each pixel that can be worked out from its position.

use std::path::Path;

pub mod tile_server;

use gdal::raster::{
    Buffer, ColorEntry, ColorTable, GdalType, PaletteInterpretation, RasterBand,
    RasterCreationOptions,
};
use gdal::spatial_ref::SpatialRef;
pub use gdal::vector::OGRwkbGeometryType;
use gdal::vector::{FieldDefn, LayerAccess, LayerOptions};
use gdal::{Dataset, DatasetOptions, DriverManager, GdalOpenFlags, Metadata};

pub const WIDTH: usize = 300;
pub const HEIGHT: usize = 200;
pub const NODATA: f64 = -9999.0;

/// The value of a pixel. Exact in a 32-bit float.
pub fn value(x: usize, y: usize) -> f32 {
    (3 * x + 7 * y) as f32 * 0.25
}

/// Writes a tiled GeoTIFF in UTM zone 31N with 10 m pixels, whose top left corner is at (500000, 4983000).
pub fn write(path: &Path, compression: &str) {
    let options = RasterCreationOptions::from_iter([
        "TILED=YES",
        "BLOCKXSIZE=128",
        "BLOCKYSIZE=128",
        &format!("COMPRESS={compression}"),
    ]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type_with_options::<f32, _>(path, WIDTH, HEIGHT, 1, &options)
        .unwrap();
    place(&mut dataset, 10.0, -10.0);
    let values = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| value(x, y)))
        .collect();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(NODATA)).unwrap();
    band.write(
        (0, 0),
        (WIDTH, HEIGHT),
        &mut Buffer::new((WIDTH, HEIGHT), values),
    )
    .unwrap();
    dataset.close().unwrap();
}

/// How a file says that a pixel is not to be seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hiding {
    /// A last band with the opacity of each pixel.
    Opacity,
    /// A mask stored inside the file, which is not one of its bands.
    Mask,
}

/// Writes a one-band 16-bit GeoTIFF whose left half is hidden and holds 60000. The right half holds 100 in its first
/// column and 200 in the others. With an opacity band, the last column is half see-through. No position.
pub fn write_half_hidden(path: &Path, hiding: Hiding) {
    let opacity = hiding == Hiding::Opacity;
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut options = RasterCreationOptions::new();
    if opacity {
        options.set_name_value("ALPHA", "YES").unwrap();
    }
    let dataset = driver
        .create_with_band_type_with_options::<u16, _>(
            path,
            WIDTH,
            HEIGHT,
            if opacity { 2 } else { 1 },
            &options,
        )
        .unwrap();
    let rows = |value: fn(usize) -> u16| {
        let values = (0..HEIGHT).flat_map(|_| (0..WIDTH).map(value)).collect();
        Buffer::new((WIDTH, HEIGHT), values)
    };
    let size = (WIDTH, HEIGHT);
    let mut grey = rows(|x| match x {
        _ if x < WIDTH / 2 => 60_000,
        _ if x == WIDTH / 2 => 100,
        _ => 200,
    });
    let mut band = dataset.rasterband(1).unwrap();
    band.write((0, 0), size, &mut grey).unwrap();
    if opacity {
        let mut opacity = rows(|x| match x {
            _ if x < WIDTH / 2 => 0,
            _ if x == WIDTH - 1 => 32_768,
            _ => 65_535,
        });
        let mut band = dataset.rasterband(2).unwrap();
        band.write((0, 0), size, &mut opacity).unwrap();
    } else {
        band.create_mask_band(true).unwrap();
        let mut mask = rows(|x| if x < WIDTH / 2 { 0 } else { 255 });
        let mut band = band.open_mask_band().unwrap();
        band.write((0, 0), size, &mut mask).unwrap();
    }
    dataset.close().unwrap();
}

/// The colour of a pixel of [`write_photograph`].
pub fn colour(band: usize, x: usize, y: usize) -> u8 {
    match band {
        1 => (x * 255 / WIDTH) as u8,
        2 => (y * 255 / HEIGHT) as u8,
        _ => 128,
    }
}

/// Writes a picture in red, green and blue of 8 bits, which lies as the raster of [`write`] does. With `is_hidden`, a mask
/// inside the file hides its left half.
pub fn write_photograph(path: &Path, is_hidden: bool) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let options = RasterCreationOptions::from_iter(["PHOTOMETRIC=RGB", "TILED=YES"]);
    let mut dataset = driver
        .create_with_band_type_with_options::<u8, _>(path, WIDTH, HEIGHT, 3, &options)
        .unwrap();
    place(&mut dataset, 10.0, -10.0);
    let size = (WIDTH, HEIGHT);
    let rows = |value: &dyn Fn(usize, usize) -> u8| {
        let values = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| value(x, y)));
        Buffer::new(size, values.collect())
    };
    for number in 1..=3 {
        let mut values = rows(&|x, y| colour(number, x, y));
        let mut band = dataset.rasterband(number).unwrap();
        band.write((0, 0), size, &mut values).unwrap();
    }
    if is_hidden {
        let mut mask = rows(&|x, _| if x < WIDTH / 2 { 0 } else { 255 });
        let mut band = dataset.rasterband(1).unwrap();
        band.create_mask_band(true).unwrap();
        let mut band = band.open_mask_band().unwrap();
        band.write((0, 0), size, &mut mask).unwrap();
    }
    dataset.close().unwrap();
}

/// Writes five 8-bit bands as a multispectral camera does: red, green, blue, near infrared and opacity. Each band holds
/// its own number in every pixel, and the opacity is 0 in the left half and 255 in the right.
pub fn write_multispectral(path: &Path) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let dataset = driver
        .create_with_band_type_with_options::<u8, _>(
            path,
            WIDTH,
            HEIGHT,
            5,
            &RasterCreationOptions::from_iter(["PHOTOMETRIC=RGB"]),
        )
        .unwrap();
    // The `gdal` crate has no name for near infrared.
    const NEAR_INFRARED: i32 = 20;
    const OPACITY: i32 = 6;
    for (number, role) in [(4, NEAR_INFRARED), (5, OPACITY)] {
        let band = dataset.rasterband(number).unwrap();
        // SAFETY: the handle belongs to `band`, which outlives the call.
        let outcome =
            unsafe { gdal_sys::GDALSetRasterColorInterpretation(band.c_rasterband(), role as _) };
        assert_eq!(outcome, gdal_sys::CPLErr::CE_None);
    }
    for number in 1..=5 {
        let pixel = |x: usize| match number {
            5 if x < WIDTH / 2 => 0,
            5 => 255,
            _ => number as u8,
        };
        let values = (0..HEIGHT).flat_map(|_| (0..WIDTH).map(pixel)).collect();
        let mut band = dataset.rasterband(number).unwrap();
        band.write(
            (0, 0),
            (WIDTH, HEIGHT),
            &mut Buffer::new((WIDTH, HEIGHT), values),
        )
        .unwrap();
    }
    dataset.close().unwrap();
}

/// What a band of [`write_spectral`] says about itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct Spectral {
    /// GDAL's colour interpretation, such as 3 for red or 20 for near infrared.
    pub role: Option<i32>,
    /// In micrometres, in the domain `IMAGERY`.
    pub wavelength: Option<f64>,
    pub name: Option<&'static str>,
}

/// The value of a pixel in a band of [`write_spectral`], counted from 1: from 0.02 to 0.9, as reflectance, and different in
/// each band.
pub fn reflectance(band: usize, x: usize, y: usize) -> f32 {
    0.02 + 0.01 * ((37 * band + 3 * x + 7 * y) % 89) as f32
}

/// Writes 32-bit bands of reflectance in UTM zone 31N with 10 m pixels, which say what they show as `bands` give it.
pub fn write_spectral(path: &Path, bands: &[Spectral]) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type::<f32, _>(path, WIDTH, HEIGHT, bands.len())
        .unwrap();
    place(&mut dataset, 10.0, -10.0);
    for (index, about) in bands.iter().enumerate() {
        let number = index + 1;
        let mut band = dataset.rasterband(number).unwrap();
        if let Some(role) = about.role {
            // SAFETY: the handle belongs to `band`, which outlives the call.
            let outcome = unsafe {
                gdal_sys::GDALSetRasterColorInterpretation(band.c_rasterband(), role as _)
            };
            assert_eq!(outcome, gdal_sys::CPLErr::CE_None);
        }
        if let Some(wavelength) = about.wavelength {
            band.set_metadata_item("CENTRAL_WAVELENGTH_UM", &wavelength.to_string(), "IMAGERY")
                .unwrap();
        }
        if let Some(name) = about.name {
            band.set_description(name).unwrap();
        }
        let values = (0..HEIGHT)
            .flat_map(|y| (0..WIDTH).map(move |x| reflectance(number, x, y)))
            .collect();
        band.write(
            (0, 0),
            (WIDTH, HEIGHT),
            &mut Buffer::new((WIDTH, HEIGHT), values),
        )
        .unwrap();
    }
    dataset.close().unwrap();
}

/// Writes 48 MB of pixels that do not compress, so that converting them takes long enough to interrupt.
pub fn write_large(path: &Path) {
    let (width, height) = (6000, 4000);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let dataset = driver
        .create_with_band_type::<u16, _>(path, width, height, 1)
        .unwrap();
    // A small random number generator (xorshift), the same on every run.
    let mut state = 1_u32;
    let values = std::iter::repeat_with(|| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as u16
    })
    .take(width * height)
    .collect();
    let mut band = dataset.rasterband(1).unwrap();
    band.write(
        (0, 0),
        (width, height),
        &mut Buffer::new((width, height), values),
    )
    .unwrap();
    dataset.close().unwrap();
}

/// What [`write_rows`] writes in a pixel.
pub fn value_in_rows(x: usize, y: usize) -> u8 {
    ((x / 3 + y * 5) % 256) as u8
}

/// Writes 8-bit pixels in blocks of this many whole rows, as many large images on the web are stored.
pub fn write_rows(path: &Path, (width, height): (usize, usize), rows_in_block: usize) {
    let block = format!("BLOCKYSIZE={rows_in_block}");
    let options = RasterCreationOptions::from_iter([&block, "COMPRESS=DEFLATE", "ZLEVEL=1"]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let dataset = driver
        .create_with_band_type_with_options::<u8, _>(path, width, height, 1, &options)
        .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    for y in 0..height {
        let row = (0..width).map(|x| value_in_rows(x, y)).collect();
        let size = (width, 1);
        band.write((0, y as isize), size, &mut Buffer::new(size, row))
            .unwrap();
    }
    dataset.close().unwrap();
}

/// The side of the raster that [`write_survey`] writes.
pub const SURVEY_SIDE: usize = 8192;

/// Writes a raster of 67 million 8-bit pixels without overviews, too many to read all of them for one picture. In the
/// left half every pixel is 40, in the right half 200, and the top left 2048 x 2048 pixels hold no data.
pub fn write_survey(path: &Path) {
    let options =
        RasterCreationOptions::from_iter(["TILED=YES", "COMPRESS=DEFLATE", "NUM_THREADS=ALL_CPUS"]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type_with_options::<u8, _>(path, SURVEY_SIDE, SURVEY_SIDE, 1, &options)
        .unwrap();
    place(&mut dataset, 0.05, -0.05);
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(0.0)).unwrap();
    let rows = 256;
    for top in (0..SURVEY_SIDE).step_by(rows) {
        let row: Vec<u8> = (0..SURVEY_SIDE)
            .map(|x| match x {
                _ if x < 2048 && top < 2048 => 0,
                _ if x < SURVEY_SIDE / 2 => 40,
                _ => 200,
            })
            .collect();
        let size = (SURVEY_SIDE, rows);
        let mut values = Buffer::new(size, row.repeat(rows));
        band.write((0, top as isize), size, &mut values).unwrap();
    }
    dataset.close().unwrap();
}

/// Writes a raster that claims a million million pixels and holds none of them.
pub fn write_empty_giant(path: &Path) {
    write_empty(path, (1_000_000, 1_000_000));
}

/// Writes a small file that claims this size and holds no pixels.
pub fn write_empty(path: &Path, (width, height): (usize, usize)) {
    let options = RasterCreationOptions::from_iter([
        "TILED=YES",
        "BLOCKXSIZE=8192",
        "BLOCKYSIZE=8192",
        "SPARSE_OK=TRUE",
        "BIGTIFF=YES",
    ]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    driver
        .create_with_band_type_with_options::<u8, _>(path, width, height, 1, &options)
        .unwrap()
        .close()
        .unwrap();
}

fn class_colours() -> ColorTable<'static> {
    let mut colours = ColorTable::new(PaletteInterpretation::Rgba);
    for (class, [r, g, b, a]) in [(10, [0, 90, 200, 255]), (90, [60, 160, 60, 255])] {
        colours.set_color_entry(class, &ColorEntry::rgba(r, g, b, a));
    }
    colours
}

/// Writes classes with a colour table: 10 in the columns with an even number, 90 in the others.
pub fn write_classes(path: &Path) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let dataset = driver
        .create_with_band_type::<u8, _>(path, WIDTH, HEIGHT, 1)
        .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_color_table(&class_colours());
    let values = (0..HEIGHT)
        .flat_map(|_| (0..WIDTH).map(|x| if x % 2 == 0 { 10 } else { 90 }))
        .collect();
    let mut values: Buffer<u8> = Buffer::new((WIDTH, HEIGHT), values);
    band.write((0, 0), (WIDTH, HEIGHT), &mut values).unwrap();
    dataset.close().unwrap();
}

/// Writes 8-bit pixels that are all 100, one degree each, from pole to pole. The coordinate system is WGS 84.
pub fn write_world(path: &Path) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type::<u8, _>(path, 360, 180, 1)
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(4326).unwrap())
        .unwrap();
    dataset
        .set_geo_transform(&[-180.0, 1.0, 0.0, 90.0, 0.0, -1.0])
        .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    let mut values: Buffer<u8> = Buffer::new((360, 180), vec![100; 360 * 180]);
    band.write((0, 0), (360, 180), &mut values).unwrap();
    dataset.close().unwrap();
}

/// Gives a raster the place of the one that [`write`] makes.
pub fn place_in_utm(path: &Path) {
    let mut dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    place(&mut dataset, 10.0, -10.0);
    dataset.close().unwrap();
}

/// Turns the raster that [`write`] wrote by 30 degrees around its top left corner.
pub fn turn(path: &Path) {
    let mut dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    dataset
        .set_geo_transform(&[
            500_000.0,
            10.0 * cos,
            10.0 * sin,
            4_983_000.0,
            10.0 * sin,
            -10.0 * cos,
        ])
        .unwrap();
    dataset.close().unwrap();
}

/// What GDAL's own warping makes of the first band, for part of a map in another coordinate system: values between those
/// of the pixels, and [`NODATA`] outside the raster. `corner` is the top left one, and `pixel` the side of a pixel.
pub fn warped(
    path: &Path,
    epsg: u32,
    corner: (f64, f64),
    pixel: f64,
    size: (usize, usize),
) -> Vec<f64> {
    let source = Dataset::open(path).unwrap();
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let folder = tempfile::tempdir().unwrap();
    let mut result = driver
        .create_with_band_type::<f64, _>(folder.path().join("warped.tif"), size.0, size.1, 1)
        .unwrap();
    result
        .set_spatial_ref(&SpatialRef::from_epsg(epsg).unwrap())
        .unwrap();
    result
        .set_geo_transform(&[corner.0, pixel, 0.0, corner.1, 0.0, -pixel])
        .unwrap();
    let mut band = result.rasterband(1).unwrap();
    band.set_no_data_value(Some(NODATA)).unwrap();
    band.fill(NODATA, None).unwrap();
    gdal::raster::reproject(&source, &result).unwrap();
    band.read_as::<f64>((0, 0), size, size, None)
        .unwrap()
        .data()
        .to_vec()
}

fn place(dataset: &mut Dataset, pixel_width: f64, pixel_height: f64) {
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(32631).unwrap())
        .unwrap();
    dataset
        .set_geo_transform(&[500_000.0, pixel_width, 0.0, 4_983_000.0, 0.0, pixel_height])
        .unwrap();
}

/// Spoils some bytes in the middle of the pixels, leaving the description of the file whole.
pub fn damage_pixels(path: &Path) {
    let mut bytes = std::fs::read(path).unwrap();
    let middle = bytes.len() * 3 / 4;
    bytes[middle..middle + 64].fill(0xff);
    std::fs::write(path, bytes).unwrap();
}

/// Moves a raster to coordinates that lie on no map.
pub fn move_to_nowhere(path: &Path) {
    let mut dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    dataset
        .set_geo_transform(&[1e30, 10.0, 0.0, 1e30, 0.0, -10.0])
        .unwrap();
    dataset.close().unwrap();
}

/// Writes one pixel with `bands` bands of the type of `value`, which is in each of them.
pub fn write_pixel<T: GdalType + Copy>(path: &Path, bands: usize, value: T) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let dataset = driver
        .create_with_band_type::<T, _>(path, 1, 1, bands)
        .unwrap();
    for number in 1..=bands {
        let mut band = dataset.rasterband(number).unwrap();
        band.write((0, 0), (1, 1), &mut Buffer::new((1, 1), vec![value]))
            .unwrap();
    }
    dataset.close().unwrap();
}

/// Writes a photo as a camera does: a JPEG of one colour, but for its top left quarter, which is nearly white, that says these things about itself, each by its name in EXIF
/// as GDAL spells it, such as `EXIF_GPSLatitude` with `(10) (30) (0)`. `xmp` is what a drone writes beside them, if anything.
pub fn write_photo(path: &Path, size: (usize, usize), exif: &[(&str, &str)], xmp: Option<&str>) {
    let memory = DriverManager::get_driver_by_name("MEM").unwrap();
    let mut dataset = memory
        .create_with_band_type::<u8, _>("", size.0, size.1, 3)
        .unwrap();
    for number in 1..=3 {
        let values = (0..size.1)
            .flat_map(|y| (0..size.0).map(move |x| (x, y)))
            .map(|(x, y)| match x < size.0 / 2 && y < size.1 / 2 {
                true => 250,
                false => (60 * number) as u8,
            })
            .collect();
        let mut band = dataset.rasterband(number).unwrap();
        band.write((0, 0), size, &mut Buffer::new(size, values))
            .unwrap();
    }
    for (name, value) in exif {
        dataset.set_metadata_item(name, value, "").unwrap();
    }
    if let Some(xmp) = xmp {
        dataset.set_metadata_item("", xmp, "xml:XMP").ok();
    }
    let driver = DriverManager::get_driver_by_name("JPEG").unwrap();
    dataset
        .create_copy(&driver, path, &Default::default())
        .unwrap()
        .close()
        .unwrap();
}

/// The bytes of a PNG picture with no place of its own, as a KMZ holds one: red, green and blue, each pixel as `colour`
/// says.
pub fn png(width: usize, height: usize, colour: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
    let memory = DriverManager::get_driver_by_name("MEM").unwrap();
    let dataset = memory
        .create_with_band_type::<u8, _>("", width, height, 3)
        .unwrap();
    for number in 1..=3 {
        let values = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .map(|(x, y)| colour(x, y)[number - 1])
            .collect();
        let mut band = dataset.rasterband(number).unwrap();
        band.write(
            (0, 0),
            (width, height),
            &mut Buffer::new((width, height), values),
        )
        .unwrap();
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("picture.png");
    let driver = DriverManager::get_driver_by_name("PNG").unwrap();
    dataset
        .create_copy(&driver, &path, &Default::default())
        .unwrap()
        .close()
        .unwrap();
    std::fs::read(&path).unwrap()
}

/// Writes a PNG of one band, 8 by 8, whose left half is one value and whose right half another: numbers of a list of
/// colours, red and blue, or sixteen bits of grey, dark and bright.
pub fn write_plain_png(path: &Path, has_palette: bool) {
    let memory = DriverManager::get_driver_by_name("MEM").unwrap();
    let size = (8, 8);
    let halves = |left: u16, right: u16| -> Vec<u16> {
        (0..64)
            .map(|at| if at % 8 < 4 { left } else { right })
            .collect()
    };
    let dataset = match has_palette {
        true => {
            let dataset = memory.create_with_band_type::<u8, _>("", 8, 8, 1).unwrap();
            let mut band = dataset.rasterband(1).unwrap();
            let mut colours = ColorTable::new(PaletteInterpretation::Rgba);
            colours.set_color_entry(0, &ColorEntry::rgba(200, 10, 20, 255));
            colours.set_color_entry(1, &ColorEntry::rgba(10, 20, 200, 255));
            band.set_color_table(&colours);
            let values = halves(0, 1).into_iter().map(|it| it as u8).collect();
            band.write((0, 0), size, &mut Buffer::<u8>::new(size, values))
                .unwrap();
            dataset
        }
        false => {
            let dataset = memory.create_with_band_type::<u16, _>("", 8, 8, 1).unwrap();
            let mut band = dataset.rasterband(1).unwrap();
            band.write((0, 0), size, &mut Buffer::new(size, halves(12_850, 51_400)))
                .unwrap();
            dataset
        }
    };
    let driver = DriverManager::get_driver_by_name("PNG").unwrap();
    dataset
        .create_copy(&driver, path, &Default::default())
        .unwrap()
        .close()
        .unwrap();
}

/// Has a PNG say that it is so many pixels wide and high, whatever it holds: only its first lines are changed.
pub fn claim_size(path: &Path, width: u32, height: u32) {
    let mut bytes = std::fs::read(path).unwrap();
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    // The check of the first part, over its name and what it holds.
    let mut check = u32::MAX;
    for byte in &bytes[12..29] {
        check ^= u32::from(*byte);
        for _ in 0..8 {
            check = (check >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(check & 1));
        }
    }
    bytes[29..33].copy_from_slice(&(!check).to_be_bytes());
    std::fs::write(path, bytes).unwrap();
}

/// Has the first band say that its values are tenths of degrees above -20.
pub fn describe_band(path: &Path) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_scale(0.1).unwrap();
    band.set_offset(-20.0).unwrap();
    band.set_description("warmth").unwrap();
    dataset.close().unwrap();
}

/// Writes four 16-bit bands in the order of many satellites: blue, green, red and near infrared. A pixel holds 1000 times the
/// number of its band, and its column.
pub fn write_satellite(path: &Path) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let dataset = driver
        .create_with_band_type::<u16, _>(path, WIDTH, HEIGHT, 4)
        .unwrap();
    for (number, role) in [(1, 5), (2, 4), (3, 3), (4, 20)] {
        let mut band = dataset.rasterband(number).unwrap();
        // SAFETY: the handle belongs to `band`, which outlives the call.
        unsafe { gdal_sys::GDALSetRasterColorInterpretation(band.c_rasterband(), role) };
        let values = (0..HEIGHT)
            .flat_map(|_| (0..WIDTH).map(|x| (1000 * number + x) as u16))
            .collect();
        let mut values = Buffer::new((WIDTH, HEIGHT), values);
        band.write((0, 0), (WIDTH, HEIGHT), &mut values).unwrap();
    }
    dataset.close().unwrap();
}

/// Writes the pixels of [`write_classes`] in a raster too large to read whole for one picture, without overviews.
pub fn write_large_classes(path: &Path) {
    let options =
        RasterCreationOptions::from_iter(["TILED=YES", "COMPRESS=DEFLATE", "NUM_THREADS=ALL_CPUS"]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let dataset = driver
        .create_with_band_type_with_options::<u8, _>(path, SURVEY_SIDE, SURVEY_SIDE, 1, &options)
        .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_color_table(&class_colours());
    let rows = 256;
    for top in (0..SURVEY_SIDE).step_by(rows) {
        let size = (SURVEY_SIDE, rows);
        let mut values = Buffer::new(size, [10_u8, 90].repeat(SURVEY_SIDE / 2 * rows));
        band.write((0, top as isize), size, &mut values).unwrap();
    }
    dataset.close().unwrap();
}

/// Writes a raster in which every pixel holds [`NODATA`].
pub fn write_nothing(path: &Path) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type::<f32, _>(path, WIDTH, HEIGHT, 1)
        .unwrap();
    place(&mut dataset, 10.0, -10.0);
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(NODATA)).unwrap();
    band.fill(NODATA, None).unwrap();
    dataset.close().unwrap();
}

/// Writes two pixels of complex numbers, as radar images have them: 3 + 100i and 5 - 100i.
pub fn write_complex(path: &Path) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    let mut values = [3.0_f64, 100.0, 5.0, -100.0];
    // The `gdal` crate knows no complex numbers.
    // SAFETY: the name and the values outlive the calls, and the values are two pixels of two 64-bit numbers.
    unsafe {
        let dataset = gdal_sys::GDALCreate(
            driver.c_driver(),
            name.as_ptr(),
            2,
            1,
            1,
            gdal_sys::GDALDataType::GDT_CFloat32,
            std::ptr::null_mut(),
        );
        assert!(!dataset.is_null());
        let written = gdal_sys::GDALRasterIO(
            gdal_sys::GDALGetRasterBand(dataset, 1),
            gdal_sys::GDALRWFlag::GF_Write,
            0,
            0,
            2,
            1,
            values.as_mut_ptr().cast(),
            2,
            1,
            gdal_sys::GDALDataType::GDT_CFloat64,
            0,
            0,
        );
        assert_eq!(written, gdal_sys::CPLErr::CE_None);
        gdal_sys::GDALClose(dataset);
    }
}

/// The height at a pixel of [`write_hills`], in metres: round hills on a slope. Exact in a 32-bit float.
pub fn hill(x: usize, y: usize) -> f32 {
    let (x, y) = (x as f64, y as f64);
    let hills = (x / 17.0).sin() * (y / 23.0).cos() * 60.0;
    ((hills + x * 0.4 - y * 0.25) * 64.0).round() as f32 / 64.0
}

/// Writes [`hill`] with pixels of this width and height, in the coordinate system with this EPSG code.
pub fn write_hills(path: &Path, epsg: u32, corner: (f64, f64), pixel: (f64, f64)) {
    let options = RasterCreationOptions::from_iter(["TILED=YES", "COMPRESS=DEFLATE"]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type_with_options::<f32, _>(path, WIDTH, HEIGHT, 1, &options)
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(epsg).unwrap())
        .unwrap();
    dataset
        .set_geo_transform(&[corner.0, pixel.0, 0.0, corner.1, 0.0, pixel.1])
        .unwrap();
    let values = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| hill(x, y)))
        .collect();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(NODATA)).unwrap();
    let size = (WIDTH, HEIGHT);
    let mut values = Buffer::new(size, values);
    band.write((0, 0), size, &mut values).unwrap();
    dataset.close().unwrap();
}

/// The mounds of [`ground`]: where each lies, its width and its height, in metres.
fn mounds() -> &'static [(f64, f64, f64, f64)] {
    static MOUNDS: std::sync::OnceLock<Vec<(f64, f64, f64, f64)>> = std::sync::OnceLock::new();
    MOUNDS.get_or_init(|| {
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            seed = (seed.wrapping_mul(6_364_136_223_846_793_005))
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 11) as f64 / (1_u64 << 53) as f64
        };
        (0..600)
            .map(|_| {
                (
                    next() * 400.0 - 50.0,
                    next() * 400.0 - 50.0,
                    3.0 + next() * 12.0,
                    next() * 8.0 - 3.0,
                )
            })
            .collect()
    })
}

/// Rolling ground with mounds of many sizes, in metres from a corner, so that a surface can be sampled at any place and no stretch
/// of it looks like another. It covers 300 by 300 metres.
pub fn ground(x: f64, y: f64) -> f64 {
    let mut height = 100.0 + x * 0.05 - y * 0.03;
    for &(east, north, width, high) in mounds() {
        let distance = ((x - east).powi(2) + (y - north).powi(2)) / (width * width);
        if distance < 25.0 {
            height += high * (-distance).exp();
        }
    }
    height
}

/// Where [`write_ground`] puts the corner of [`ground`], in UTM zone 31 north.
pub const GROUND_CORNER: (f64, f64) = (500_000.0, 4_000_000.0);

/// Writes [`ground`], plus `change`, in the middle of each pixel, as 32-bit floats in UTM zone 31 north. `corner` is where the file
/// says its top left corner lies, and `wrong` how far that is from where the pixels were taken: a survey placed wrongly.
pub fn write_ground(
    path: &Path,
    corner: (f64, f64),
    pixel: f64,
    (width, height): (usize, usize),
    wrong: (f64, f64),
    change: impl Fn(f64, f64) -> f64,
) {
    let options = RasterCreationOptions::from_iter(["TILED=YES", "COMPRESS=DEFLATE"]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type_with_options::<f32, _>(path, width, height, 1, &options)
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(32631).unwrap())
        .unwrap();
    dataset
        .set_geo_transform(&[corner.0, pixel, 0.0, corner.1, 0.0, -pixel])
        .unwrap();
    let values = (0..height)
        .flat_map(|row| (0..width).map(move |column| (column, row)))
        .map(|(column, row)| {
            let x = corner.0 - wrong.0 + (column as f64 + 0.5) * pixel - GROUND_CORNER.0;
            let y = corner.1 - wrong.1 - (row as f64 + 0.5) * pixel - GROUND_CORNER.1;
            (ground(x, y) + change(x, y)) as f32
        })
        .collect();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(NODATA)).unwrap();
    let size = (width, height);
    let mut values = Buffer::new(size, values);
    band.write((0, 0), size, &mut values).unwrap();
    dataset.close().unwrap();
}

/// Writes heights given for each column and row as 32-bit floats in UTM zone 31 north, with pixels of `pixel` metres and the
/// top left corner at [`GROUND_CORNER`]. A height that is not a number becomes [`NODATA`].
pub fn write_surface(
    path: &Path,
    (width, height): (usize, usize),
    pixel: f64,
    heights: impl Fn(usize, usize) -> f32,
) {
    let options = RasterCreationOptions::from_iter(["TILED=YES", "COMPRESS=DEFLATE"]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type_with_options::<f32, _>(path, width, height, 1, &options)
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(32631).unwrap())
        .unwrap();
    let corner = GROUND_CORNER;
    dataset
        .set_geo_transform(&[corner.0, pixel, 0.0, corner.1, 0.0, -pixel])
        .unwrap();
    let values = (0..height)
        .flat_map(|row| (0..width).map(move |column| (column, row)))
        .map(|(column, row)| match heights(column, row) {
            value if value.is_nan() => NODATA as f32,
            value => value,
        })
        .collect();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(NODATA)).unwrap();
    let size = (width, height);
    band.write((0, 0), size, &mut Buffer::new(size, values))
        .unwrap();
    dataset.close().unwrap();
}

/// Has the first band say that its values are feet.
pub fn measure_in_feet(path: &Path) {
    measure_in(path, "ft");
}

/// Says that the values of the first band are in this unit.
pub fn measure_in(path: &Path, unit: &str) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let band = dataset.rasterband(1).unwrap();
    let unit = std::ffi::CString::new(unit).unwrap();
    // SAFETY: the handle belongs to `band`, and the name is copied.
    unsafe { gdal_sys::GDALSetRasterUnitType(band.c_rasterband(), unit.as_ptr()) };
    dataset.close().unwrap();
}

/// What `gdaldem` makes of the first band, such as a `hillshade` or a `slope`, with its own options. By default it leaves out
/// the outermost pixels.
pub fn gdaldem(path: &Path, what: &str, options: &[&str]) -> Vec<f64> {
    let source = Dataset::open(path).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("result.tif");
    let name = std::ffi::CString::new(file.to_str().unwrap()).unwrap();
    let what = std::ffi::CString::new(what).unwrap();
    let options = gdal::cpl::CslStringList::from_iter(options.iter().copied());
    // SAFETY: everything passed outlives the calls, and what they return is freed once.
    unsafe {
        let options = gdal_sys::GDALDEMProcessingOptionsNew(options.as_ptr(), std::ptr::null_mut());
        assert!(!options.is_null());
        let result = gdal_sys::GDALDEMProcessing(
            name.as_ptr(),
            source.c_dataset(),
            what.as_ptr(),
            std::ptr::null(),
            options,
            std::ptr::null_mut(),
        );
        gdal_sys::GDALDEMProcessingOptionsFree(options);
        assert!(!result.is_null());
        gdal_sys::GDALClose(result);
    }
    let result = Dataset::open(&file).unwrap();
    let size = result.raster_size();
    let band = result.rasterband(1).unwrap();
    let pixels = band.read_as::<f64>((0, 0), size, size, None).unwrap();
    pixels.data().to_vec()
}

/// What GDAL's viewshed makes of the first band of a file, run on the file itself: how high a thing must be above the ground at
/// each pixel to be seen from an eye `eye_height` above the ground at a place, with GDAL's curvature of the earth. Not a number
/// beyond `as_far_as` (0 for no limit). It covers the pixels GDAL looks over, from the column and row it gives with them.
pub fn gdal_viewshed(
    path: &Path,
    place: (f64, f64),
    eye_height: f64,
    as_far_as: f64,
) -> ((usize, usize), (usize, usize), Vec<f64>) {
    let source = Dataset::open(path).unwrap();
    let band = source.rasterband(1).unwrap();
    // SAFETY: everything passed outlives the call, and what it returns is taken over once.
    let result = unsafe {
        let result = gdal_sys::GDALViewshedGenerate(
            band.c_rasterband(),
            c"MEM".as_ptr(),
            c"".as_ptr(),
            std::ptr::null_mut(),
            place.0,
            place.1,
            eye_height,
            0.0,
            255.0,
            0.0,
            f64::NAN,
            -1.0,
            0.85714,
            gdal_sys::GDALViewshedMode::GVM_Edge,
            as_far_as,
            None,
            std::ptr::null_mut(),
            gdal_sys::GDALViewshedOutputType::GVOT_MIN_TARGET_HEIGHT_FROM_GROUND,
            std::ptr::null_mut(),
        );
        assert!(!result.is_null());
        Dataset::from_c_dataset(result)
    };
    let own = source.geo_transform().unwrap();
    let found = result.geo_transform().unwrap();
    let corner = (
        ((found[0] - own[0]) / own[1]).round() as usize,
        ((found[3] - own[3]) / own[5]).round() as usize,
    );
    let size = result.raster_size();
    let band = result.rasterband(1).unwrap();
    let values = band.read_as::<f64>((0, 0), size, size, None).unwrap();
    (corner, size, values.data().to_vec())
}

/// Writes whole numbers that stand for classes, without a colour table: 10 left of the middle, 30 right of it, and 77 in the
/// one pixel at the top left.
pub fn write_codes(path: &Path, width: usize, height: usize) {
    let options = RasterCreationOptions::from_iter(["TILED=YES", "COMPRESS=DEFLATE"]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type_with_options::<u8, _>(path, width, height, 1, &options)
        .unwrap();
    place(&mut dataset, 10.0, -10.0);
    let mut row = vec![10_u8; width];
    // Not at the edge of a block, so that means of neighbours would mix both.
    row[width / 2 + 1..].fill(30);
    let mut band = dataset.rasterband(1).unwrap();
    let rows = 256;
    for top in (0..height).step_by(rows) {
        let size = (width, rows.min(height - top));
        let mut values = row.repeat(size.1);
        if top == 0 {
            values[0] = 77;
        }
        let mut values = Buffer::new(size, values);
        band.write((0, top as isize), size, &mut values).unwrap();
    }
    dataset.close().unwrap();
}

/// Gives these pixels the value [`NODATA`].
pub fn make_holes(path: &Path, pixels: &[(usize, usize)]) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    for &(x, y) in pixels {
        let mut value = Buffer::new((1, 1), vec![NODATA as f32]);
        band.write((x as isize, y as isize), (1, 1), &mut value)
            .unwrap();
    }
    dataset.close().unwrap();
}

/// A raster that one of GDAL's own tools made, to compare with.
pub struct Reference {
    pub size: (usize, usize),
    pub transform: [f64; 6],
    pub bands: Vec<Vec<f64>>,
}

/// What `gdalwarp` makes of a file with these options.
pub fn gdalwarp(path: &Path, options: &[&str]) -> Reference {
    gdalwarp_all(&[path], options)
}

/// What it makes of several files, of which each lies over those before it.
pub fn gdalwarp_all(paths: &[&Path], options: &[&str]) -> Reference {
    let opened: Vec<_> = (paths.iter())
        .map(|path| Dataset::open(path).unwrap())
        .collect();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("warped.tif");
    let name = std::ffi::CString::new(file.to_str().unwrap()).unwrap();
    let options = gdal::cpl::CslStringList::from_iter(options.iter().copied());
    let mut sources: Vec<_> = opened.iter().map(Dataset::c_dataset).collect();
    // SAFETY: everything passed outlives the calls, and what they return is freed once.
    unsafe {
        let options = gdal_sys::GDALWarpAppOptionsNew(options.as_ptr(), std::ptr::null_mut());
        assert!(!options.is_null());
        let warped = gdal_sys::GDALWarp(
            name.as_ptr(),
            std::ptr::null_mut(),
            sources.len() as _,
            sources.as_mut_ptr(),
            options,
            std::ptr::null_mut(),
        );
        gdal_sys::GDALWarpAppOptionsFree(options);
        assert!(!warped.is_null());
        gdal_sys::GDALClose(warped);
    }
    let warped = Dataset::open(&file).unwrap();
    let size = warped.raster_size();
    let read = |number| {
        let band = warped.rasterband(number).unwrap();
        let pixels = band.read_as::<f64>((0, 0), size, size, None).unwrap();
        pixels.data().to_vec()
    };
    Reference {
        size,
        transform: warped.geo_transform().unwrap(),
        bands: (1..=warped.raster_count()).map(read).collect(),
    }
}

/// The first band of a file after `GDALFillNodata` has filled its gaps, from data up to this many pixels away.
pub fn gdal_fill(path: &Path, reach: f64) -> Vec<f64> {
    let folder = tempfile::tempdir().unwrap();
    let copy = folder.path().join("filled.tif");
    std::fs::copy(path, &copy).unwrap();
    let dataset = Dataset::open_ex(
        &copy,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let band = dataset.rasterband(1).unwrap();
    // On Linux its work files would be written to the current folder.
    let work = folder.path().to_str().unwrap();
    gdal::config::set_thread_local_config_option("CPL_TMPDIR", work).unwrap();
    // SAFETY: the handle belongs to `band`, which outlives the call. Without a mask, that of the band is used.
    let outcome = unsafe {
        gdal_sys::GDALFillNodata(
            band.c_rasterband(),
            std::ptr::null_mut(),
            reach,
            0,
            0,
            std::ptr::null_mut(),
            None,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(outcome, gdal_sys::CPLErr::CE_None);
    gdal::config::clear_thread_local_config_option("CPL_TMPDIR").unwrap();
    let size = band.size();
    let pixels = band.read_as::<f64>((0, 0), size, size, None).unwrap();
    pixels.data().to_vec()
}

/// Writes a Shapefile with one polygon for each of these outlines.
pub fn write_shapefile(path: &Path, outlines: &[&[(f64, f64)]], epsg: Option<u32>) {
    use gdal::vector::{Geometry, LayerAccess, LayerOptions, OGRwkbGeometryType};

    let driver = DriverManager::get_driver_by_name("ESRI Shapefile").unwrap();
    let mut dataset = driver.create_vector_only(path).unwrap();
    let srs = epsg.map(|code| SpatialRef::from_epsg(code).unwrap());
    let mut layer = dataset
        .create_layer(LayerOptions {
            name: "areas",
            srs: srs.as_ref(),
            ty: OGRwkbGeometryType::wkbPolygon,
            ..Default::default()
        })
        .unwrap();
    for outline in outlines {
        let corners = outline.iter().chain(outline.first());
        let corners: Vec<_> = corners.map(|(x, y)| format!("{x} {y}")).collect();
        let polygon = format!("POLYGON (({}))", corners.join(", "));
        let polygon = Geometry::from_wkt(&polygon).unwrap();
        layer.create_feature(polygon).unwrap();
    }
    dataset.close().unwrap();
}

/// A layer for [`write_geopackage`]: its name, the code of its coordinate system, what its table says its shapes are, and its
/// features, each as WKT (empty for one without a shape) with a name and a count.
#[derive(Clone, Copy)]
pub struct PackageLayer<'a> {
    pub name: &'a str,
    pub epsg: Option<u32>,
    pub shapes: OGRwkbGeometryType::Type,
    pub features: &'a [(&'a str, &'a str, i64)],
}

/// Writes a GeoPackage, or with `driver` "SQLite" a database that is none. A layer of the kind `wkbNone` is a table without
/// shapes.
pub fn write_database(path: &Path, driver: &str, layers: &[PackageLayer]) {
    let driver = DriverManager::get_driver_by_name(driver).unwrap();
    add_layers(driver.create_vector_only(path).unwrap(), layers);
}

/// Writes an MBTiles file of any tiles, also of those that no program would write: the level, the column, the row from the south and
/// the picture of each.
pub fn write_mbtiles(path: &Path, about: &[(&str, &str)], tiles: &[(i64, i64, i64, Vec<u8>)]) {
    let database = path.with_extension("db");
    let driver = DriverManager::get_driver_by_name("SQLite").unwrap();
    driver
        .create_vector_only(&database)
        .unwrap()
        .close()
        .unwrap();
    let mut statements = vec![
        "CREATE TABLE metadata (name TEXT, value TEXT)".to_owned(),
        "CREATE TABLE tiles (zoom_level INTEGER, tile_column INTEGER, tile_row INTEGER, tile_data BLOB)"
            .to_owned(),
    ];
    for (name, value) in about {
        statements.push(format!("INSERT INTO metadata VALUES ('{name}', '{value}')"));
    }
    for (level, column, row, picture) in tiles {
        let picture: String = picture.iter().map(|byte| format!("{byte:02x}")).collect();
        statements.push(format!(
            "INSERT INTO tiles VALUES ({level}, {column}, {row}, X'{picture}')"
        ));
    }
    let statements: Vec<&str> = statements.iter().map(String::as_str).collect();
    change_database(&database, &statements, false);
    std::fs::rename(database, path).unwrap();
}

/// Adds layers to a GeoPackage that is there.
pub fn add_to_layers(path: &Path, layers: &[PackageLayer]) {
    let options = DatasetOptions {
        open_flags: GdalOpenFlags::GDAL_OF_UPDATE | GdalOpenFlags::GDAL_OF_VECTOR,
        ..Default::default()
    };
    add_layers(Dataset::open_ex(path, options).unwrap(), layers);
}

fn add_layers(mut dataset: Dataset, layers: &[PackageLayer]) {
    use gdal::vector::{Geometry, OGRFieldType};

    // GDAL writes no name with other signs in it, and reads them: other programs write them.
    gdal::config::set_thread_local_config_option("GPKG_NAME_CHECK", "NO").unwrap();
    for about in layers {
        let srs = about.epsg.map(|code| SpatialRef::from_epsg(code).unwrap());
        let layer = dataset
            .create_layer(LayerOptions {
                name: about.name,
                srs: srs.as_ref(),
                ty: about.shapes,
                ..Default::default()
            })
            .unwrap();
        let fields = [
            ("name", OGRFieldType::OFTString),
            ("count", OGRFieldType::OFTInteger64),
        ];
        layer.create_defn_fields(&fields).unwrap();
        for (shape, name, count) in about.features {
            let mut feature = gdal::vector::Feature::new(layer.defn()).unwrap();
            feature.set_field_string(0, name).unwrap();
            feature.set_field_integer64(1, *count).unwrap();
            if !shape.is_empty() {
                feature
                    .set_geometry(Geometry::from_wkt(shape).unwrap())
                    .unwrap();
            }
            feature.create(&layer).unwrap();
        }
    }
    gdal::config::clear_thread_local_config_option("GPKG_NAME_CHECK").unwrap();
    dataset.close().unwrap();
}

/// Copies a raster into a GeoPackage under this name, which is made when it is not there. `tiles` is "PNG" or "JPEG" for
/// bytes, and "TIFF" for other numbers. GDAL adds none of other numbers to a file that has layers of shapes: add those
/// afterwards.
pub fn add_to_geopackage(path: &Path, name: &str, tiles: &str, raster: &Path) {
    let source = Dataset::open(raster).unwrap();
    let driver = DriverManager::get_driver_by_name("GPKG").unwrap();
    let mut options = RasterCreationOptions::new();
    options.set_name_value("RASTER_TABLE", name).unwrap();
    options.set_name_value("TILE_FORMAT", tiles).unwrap();
    if path.exists() {
        options.set_name_value("APPEND_SUBDATASET", "YES").unwrap();
    }
    let copy = source.create_copy(&driver, path, &options).unwrap();
    copy.close().unwrap();
}

pub fn write_geopackage(path: &Path, layers: &[PackageLayer]) {
    write_database(path, "GPKG", layers);
}

/// Runs statements on a database, as another program would: to put it in write-ahead mode, or to add what a file should not
/// have. With `leave_open`, the database is kept open and handed back, so that its latest changes stay beside it.
pub fn change_database(path: &Path, statements: &[&str], leave_open: bool) -> Option<Dataset> {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE | GdalOpenFlags::GDAL_OF_VECTOR,
            ..Default::default()
        },
    )
    .unwrap();
    for statement in statements {
        // What a statement answers is of no interest.
        drop(
            dataset
                .execute_sql(statement, None, gdal::vector::sql::Dialect::DEFAULT)
                .unwrap(),
        );
    }
    match leave_open {
        true => Some(dataset),
        false => {
            dataset.close().unwrap();
            None
        }
    }
}

/// Adds a mask that hides the left half, inside the file or beside it.
pub fn hide_left_half(path: &Path, beside: bool) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: match beside {
                true => GdalOpenFlags::GDAL_OF_READONLY,
                false => GdalOpenFlags::GDAL_OF_UPDATE,
            },
            ..Default::default()
        },
    )
    .unwrap();
    let size = dataset.raster_size();
    let mut band = dataset.rasterband(1).unwrap();
    band.create_mask_band(true).unwrap();
    let mut mask = band.open_mask_band().unwrap();
    let values = (0..size.1)
        .flat_map(|_| (0..size.0).map(|x| if x < size.0 / 2 { 0_u8 } else { 255 }))
        .collect();
    mask.write((0, 0), size, &mut Buffer::new(size, values))
        .unwrap();
    dataset.close().unwrap();
}

/// Gives the first band a scale and an offset, which turn its values into what they mean.
pub fn give_meaning(path: &Path, scale: f64, offset: f64) {
    let options = DatasetOptions {
        open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
        ..Default::default()
    };
    let dataset = Dataset::open_ex(path, options).unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_scale(scale).unwrap();
    band.set_offset(offset).unwrap();
    dataset.close().unwrap();
}

/// The scale and the offset that a band names, which turn its values into what they mean.
pub fn meaning(path: &Path, band: usize) -> (f64, f64) {
    let dataset = Dataset::open(path).unwrap();
    let band = dataset.rasterband(band).unwrap();
    (band.scale().unwrap_or(1.0), band.offset().unwrap_or(0.0))
}

/// Builds overviews with GDAL, inside the file or beside it.
pub fn build_overviews(path: &Path, method: &str, factors: &[i32], beside: bool) {
    let mut dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: match beside {
                true => GdalOpenFlags::GDAL_OF_READONLY,
                false => GdalOpenFlags::GDAL_OF_UPDATE,
            },
            ..Default::default()
        },
    )
    .unwrap();
    dataset.build_overviews(method, factors, &[]).unwrap();
    dataset.close().unwrap();
}

/// Replaces what the overviews of the first band hold, which are in the file or beside it.
pub fn spoil_overviews(path: &Path, value: f64) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let count = dataset.rasterband(1).unwrap().overview_count().unwrap() as usize;
    assert!(count > 0);
    for number in 0..count {
        let band = dataset.rasterband(1).unwrap();
        band.overview(number).unwrap().fill(value, None).unwrap();
    }
    dataset.close().unwrap();
}

/// The values of the smallest overview of the first band.
pub fn smallest_overview(path: &Path) -> Vec<f64> {
    let dataset = Dataset::open(path).unwrap();
    let band = dataset.rasterband(1).unwrap();
    let last = band.overview_count().unwrap() as usize - 1;
    let overview = band.overview(last).unwrap();
    let size = overview.size();
    let pixels = overview.read_as::<f64>((0, 0), size, size, None).unwrap();
    pixels.data().to_vec()
}

/// An overview of a band, both counted from 1, or of the mask, which is band 0. Overview 0 is the raster itself.
pub fn overview(path: &Path, band: usize, number: usize) -> Vec<f64> {
    fn pixels(band: &RasterBand, number: usize) -> Vec<f64> {
        if number > 0 {
            return pixels(&band.overview(number - 1).unwrap(), 0);
        }
        let size = band.size();
        let pixels = band.read_as::<f64>((0, 0), size, size, None).unwrap();
        pixels.data().to_vec()
    }
    let dataset = Dataset::open(path).unwrap();
    let source = dataset.rasterband(band.max(1)).unwrap();
    match band {
        0 => pixels(&source.open_mask_band().unwrap(), number),
        _ => pixels(&source, number),
    }
}

/// What a file says about how it is stored, such as `LAYOUT`.
pub fn storage(path: &Path, key: &str) -> Option<String> {
    let dataset = Dataset::open(path).unwrap();
    dataset.metadata_item(key, "IMAGE_STRUCTURE")
}

/// How many images a file holds, and the first pixel of the last one.
pub fn images(path: &Path) -> (usize, f64) {
    let dataset = Dataset::open(path).unwrap();
    let names: Vec<String> = (dataset.metadata_domain("SUBDATASETS").unwrap_or_default())
        .into_iter()
        .filter_map(|entry| Some(entry.split_once("_NAME=")?.1.to_owned()))
        .collect();
    let last = Dataset::open(names.last().unwrap()).unwrap();
    let pixel = (last.rasterband(1).unwrap())
        .read_as::<f64>((0, 0), (1, 1), (1, 1), None)
        .unwrap();
    (names.len(), pixel.data()[0])
}

/// Puts an image after those that a file holds already.
pub fn append(path: &Path, image: &Path) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let options = RasterCreationOptions::from_iter(["APPEND_SUBDATASET=YES"]);
    Dataset::open(image)
        .unwrap()
        .create_copy(&driver, path, &options)
        .unwrap()
        .close()
        .unwrap();
}

/// Has GDAL count the values of the first band and keep the result with the file.
pub fn keep_statistics(path: &Path) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let band = dataset.rasterband(1).unwrap();
    band.get_statistics(true, false).unwrap();
    dataset.close().unwrap();
}

/// What a file says about the values of its first band, by the names of the entries.
pub fn kept_statistics(path: &Path) -> Vec<String> {
    let dataset = Dataset::open(path).unwrap();
    let entries = (dataset.rasterband(1).unwrap())
        .metadata_domain("")
        .unwrap_or_default();
    (entries.into_iter())
        .filter(|entry| entry.starts_with("STATISTICS_"))
        .collect()
}

/// Names the value that marks pixels without data.
pub fn set_nodata(path: &Path, nodata: f64) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(nodata)).unwrap();
    dataset.close().unwrap();
}

/// Writes a raster of 8-bit bands in UTM zone 31N, whose top left corner is at `corner` and whose pixels have this side.
pub fn write_bytes(
    path: &Path,
    (width, height, bands): (usize, usize, usize),
    corner: (f64, f64),
    side: f64,
    value: impl Fn(usize, usize, usize) -> u8,
) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type::<u8, _>(path, width, height, bands)
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(32631).unwrap())
        .unwrap();
    dataset
        .set_geo_transform(&[corner.0, side, 0.0, corner.1, 0.0, -side])
        .unwrap();
    for number in 1..=bands {
        let values = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .map(|(x, y)| value(x, y, number))
            .collect();
        let mut band = dataset.rasterband(number).unwrap();
        let size = (width, height);
        band.write((0, 0), size, &mut Buffer::new(size, values))
            .unwrap();
    }
    dataset.close().unwrap();
}

/// Writes heights in metres as 32-bit numbers, placed as [`write_bytes`] places its pixels. Not a number is no data.
pub fn write_heights(
    path: &Path,
    (width, height): (usize, usize),
    corner: (f64, f64),
    side: f64,
    value: impl Fn(usize, usize) -> f32,
) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type::<f32, _>(path, width, height, 1)
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(32631).unwrap())
        .unwrap();
    dataset
        .set_geo_transform(&[corner.0, side, 0.0, corner.1, 0.0, -side])
        .unwrap();
    let values = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| match value(x, y) {
            height if height.is_nan() => NODATA as f32,
            height => height,
        })
        .collect();
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(NODATA)).unwrap();
    let size = (width, height);
    band.write((0, 0), size, &mut Buffer::new(size, values))
        .unwrap();
    dataset.close().unwrap();
}

/// Writes one band of these numbers, row after row. No position.
pub fn write_numbers<T: GdalType + Copy>(path: &Path, size: (usize, usize), values: &[T]) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let dataset = driver
        .create_with_band_type::<T, _>(path, size.0, size.1, 1)
        .unwrap();
    let mut band = dataset.rasterband(1).unwrap();
    let mut values = Buffer::new(size, values.to_vec());
    band.write((0, 0), size, &mut values).unwrap();
    dataset.close().unwrap();
}

/// Writes these entries into the description of a raster.
pub fn describe(path: &Path, entries: &[(&str, &str)]) {
    let mut dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    for (key, value) in entries {
        dataset.set_metadata_item(key, value, "").unwrap();
    }
    dataset.close().unwrap();
}

/// Has a GeoTIFF file say that its overviews are in some other file.
pub fn name_overviews(path: &Path, other: &Path) {
    let mut dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let other = other.to_str().unwrap();
    (dataset.set_metadata_item("OVERVIEW_FILE", other, "OVERVIEWS")).unwrap();
    dataset.close().unwrap();
}

/// An entry in the description of a raster.
pub fn description(path: &Path, key: &str) -> Option<String> {
    Dataset::open(path).unwrap().metadata_item(key, "")
}

/// Says where a raster without a position lies: in UTM zone 31N, with pixels of 10 metres.
pub fn give_position(path: &Path) {
    let mut dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    place(&mut dataset, 10.0, -10.0);
    dataset.close().unwrap();
}

/// Has a raster lie somewhere else. `transform` holds GDAL's six numbers.
pub fn lie_at(path: &Path, epsg: u32, transform: &[f64; 6]) {
    let mut dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(epsg).unwrap())
        .unwrap();
    dataset.set_geo_transform(transform).unwrap();
    dataset.close().unwrap();
}

/// Writes a copy of a raster as another kind of file, by GDAL's name for it.
pub fn write_as(source: &Path, kind: &str, options: &[&str], path: &Path) {
    let driver = DriverManager::get_driver_by_name(kind).unwrap();
    let options = RasterCreationOptions::from_iter(options.iter().copied());
    Dataset::open(source)
        .unwrap()
        .create_copy(&driver, path, &options)
        .unwrap()
        .close()
        .unwrap();
}

/// Writes a copy of a raster that four points on the ground place, rather than a position.
pub fn tie_to_points(source: &Path, path: &Path) {
    let points = [
        "0 0 500000 4983000",
        "100 0 501000 4983010",
        "0 100 500010 4982000",
        "100 100 501000 4982000",
    ];
    let mut options = vec!["-a_srs", "EPSG:32631"];
    for point in points {
        options.push("-gcp");
        options.extend(point.split(' '));
    }
    let options = gdal::cpl::CslStringList::from_iter(options);
    let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    let source = Dataset::open(source).unwrap();
    // SAFETY: everything passed outlives the calls, and what they return is freed once.
    unsafe {
        let options = gdal_sys::GDALTranslateOptionsNew(options.as_ptr(), std::ptr::null_mut());
        assert!(!options.is_null());
        let result = gdal_sys::GDALTranslate(
            name.as_ptr(),
            source.c_dataset(),
            options,
            std::ptr::null_mut(),
        );
        gdal_sys::GDALTranslateOptionsFree(options);
        assert!(!result.is_null());
        gdal_sys::GDALClose(result);
    }
}

/// Whether each pixel of the first band is seen, by its nodata value, a mask or an opacity band.
pub fn visible(path: &Path) -> Vec<bool> {
    let dataset = Dataset::open(path).unwrap();
    let band = dataset.rasterband(1).unwrap();
    let mask = band.open_mask_band().unwrap();
    let size = mask.size();
    let pixels = mask.read_as::<f64>((0, 0), size, size, None).unwrap();
    pixels.data().iter().map(|&value| value > 0.0).collect()
}

/// A line in a file, with what the file says about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// In the field `ELEV`, if there is one.
    pub height: Option<f64>,
    /// In the field `Layer`, which drawings have.
    pub layer: Option<String>,
    /// In the field `index`: 1 for an index line, 0 for another, when lines are marked.
    pub index: Option<i64>,
    pub points: Vec<(f64, f64, f64)>,
}

/// The lines of a file, and the EPSG code of its coordinate system.
pub fn read_lines(path: &Path) -> (Vec<Line>, Option<i32>) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_VECTOR,
            ..Default::default()
        },
    )
    .unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let epsg = layer.spatial_ref().and_then(|mut crs| {
        let _ = crs.auto_identify_epsg();
        crs.auth_code().ok()
    });
    let lines = layer.features().map(|feature| {
        let text = |name: &str| {
            let field = feature.field_index(name).ok()?;
            feature.field_as_string(field).unwrap()
        };
        let mut points = Vec::new();
        feature.geometry().unwrap().get_points(&mut points);
        Line {
            height: text("ELEV").map(|height| height.parse().unwrap()),
            layer: text("Layer"),
            index: text("index").map(|index| index.parse().unwrap()),
            points,
        }
    });
    (lines.collect(), epsg)
}

/// A polygon in a file, with its value.
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    /// In the field `DN`.
    pub value: i64,
    /// Without its holes.
    pub area: f64,
    pub holes: usize,
    /// West, south, east and north.
    pub bounds: (f64, f64, f64, f64),
}

/// The polygons of a file, and the EPSG code of its coordinate system.
pub fn read_polygons(path: &Path) -> (Vec<Polygon>, Option<i32>) {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_VECTOR,
            ..Default::default()
        },
    )
    .unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let epsg = layer.spatial_ref().and_then(|mut crs| {
        let _ = crs.auto_identify_epsg();
        crs.auth_code().ok()
    });
    let polygons = layer.features().map(|feature| {
        let field = feature.field_index("DN").unwrap();
        let geometry = feature.geometry().unwrap();
        let envelope = geometry.envelope();
        Polygon {
            value: feature.field_as_integer64(field).unwrap().unwrap(),
            area: geometry.area(),
            holes: geometry.geometry_count() - 1,
            bounds: (envelope.MinX, envelope.MinY, envelope.MaxX, envelope.MaxY),
        }
    });
    (polygons.collect(), epsg)
}

/// The number in a column of each feature of a file, and the area of its shape.
pub fn read_sized(path: &Path, column: &str) -> Vec<(f64, f64)> {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_VECTOR,
            ..Default::default()
        },
    )
    .unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let sized = layer.features().map(|feature| {
        let field = feature.field_index(column).unwrap();
        let number = feature.field_as_double(field).unwrap().unwrap();
        (number, feature.geometry().unwrap().area())
    });
    sized.collect()
}

/// An area of cut or fill, as a file of them holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangedArea {
    pub number: i64,
    pub change: String,
    pub area: f64,
    pub volume: f64,
    pub largest: f64,
    /// That of its polygon, without its holes.
    pub drawn_area: f64,
    /// West, south, east and north.
    pub bounds: (f64, f64, f64, f64),
}

/// The areas of cut and fill in a file, by their numbers.
pub fn read_changed_areas(path: &Path) -> Vec<ChangedArea> {
    let dataset = Dataset::open_ex(
        path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_VECTOR,
            ..Default::default()
        },
    )
    .unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let mut areas: Vec<ChangedArea> = layer
        .features()
        .map(|feature| {
            let number = |name: &str| {
                let field = feature.field_index(name).unwrap();
                feature.field_as_double(field).unwrap().unwrap()
            };
            let change = feature.field_index("change").unwrap();
            let geometry = feature.geometry().unwrap();
            let envelope = geometry.envelope();
            ChangedArea {
                number: number("number") as i64,
                change: feature.field_as_string(change).unwrap().unwrap(),
                area: number("area"),
                volume: number("volume"),
                largest: number("largest"),
                drawn_area: geometry.area(),
                bounds: (envelope.MinX, envelope.MinY, envelope.MaxX, envelope.MaxY),
            }
        })
        .collect();
    areas.sort_by_key(|area| area.number);
    areas
}

/// The lines that GDAL draws where the first band has one of these heights. They go half a pixel beyond the middle of the
/// outermost pixels.
pub fn gdal_contours(path: &Path, options: &[&str]) -> Vec<Line> {
    let source = Dataset::open(path).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("lines.shp");
    let driver = DriverManager::get_driver_by_name("ESRI Shapefile").unwrap();
    let mut lines = driver.create_vector_only(&file).unwrap();
    let layer = lines
        .create_layer(LayerOptions {
            name: "lines",
            ty: OGRwkbGeometryType::wkbLineString25D,
            ..Default::default()
        })
        .unwrap();
    let field = FieldDefn::new("ELEV", gdal::vector::OGRFieldType::OFTReal).unwrap();
    field.add_to_layer(&layer).unwrap();
    let mut options = gdal::cpl::CslStringList::from_iter(options.iter().copied());
    options.add_string("ELEV_FIELD=0").unwrap();
    let band = source.rasterband(1).unwrap();
    // SAFETY: all that is passed outlives the call.
    let outcome = unsafe {
        gdal_sys::GDALContourGenerateEx(
            band.c_rasterband(),
            layer.c_layer().cast(),
            options.as_ptr(),
            None,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(outcome, gdal_sys::CPLErr::CE_None);
    lines.close().unwrap();
    read_lines(&file).0
}

/// More threads than this are no quicker, since those that open small files wait for each other, and take processors from the other
/// tests while they do.
const MOST_THREADS: usize = 6;

/// Runs `check` for each case, in several threads. It gets the number of its thread too, for names of
/// files that no other thread uses. The cases must not depend on each other.
pub fn in_parallel<T: Sync>(cases: &[T], check: impl Fn(usize, &T) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = threads.min(MOST_THREADS);
    std::thread::scope(|scope| {
        for thread in 0..threads.min(cases.len()) {
            let (next, check) = (&next, &check);
            scope.spawn(move || {
                let take = || next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                while let Some(case) = cases.get(take()) {
                    check(thread, case);
                }
            });
        }
    });
}

/// Writes red, green, blue and opacity, as `colour` gives them for each column and row.
pub fn write_rgba(
    path: &Path,
    size: (usize, usize),
    transform: [f64; 6],
    epsg: u32,
    colour: impl Fn(usize, usize) -> [u8; 4],
) {
    let options = RasterCreationOptions::from_iter(["TILED=YES", "COMPRESS=DEFLATE", "ALPHA=YES"]);
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut dataset = driver
        .create_with_band_type_with_options::<u8, _>(path, size.0, size.1, 4, &options)
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(epsg).unwrap())
        .unwrap();
    dataset.set_geo_transform(&transform).unwrap();
    for band in 0..4 {
        let values = (0..size.1)
            .flat_map(|row| (0..size.0).map(move |column| (column, row)))
            .map(|(column, row)| colour(column, row)[band])
            .collect();
        let mut values = Buffer::new(size, values);
        let mut written = dataset.rasterband(band + 1).unwrap();
        written.write((0, 0), size, &mut values).unwrap();
    }
    dataset.close().unwrap();
}

/// Writes a zip, as a KMZ is: each file by its name, packed with deflate.
pub fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
    let files: Vec<_> = files
        .iter()
        .map(|&(name, bytes)| (name, bytes, None))
        .collect();
    write_zip_saying(path, &files);
}

/// The files of a zip, each by its name and with its bytes, in the order of its directory. Reads only what zips without
/// zip64 hold, stored or packed with deflate, as a test needs.
pub fn read_zip(path: &Path) -> Vec<(String, Vec<u8>)> {
    use std::io::Read;
    let zip = std::fs::read(path).unwrap();
    let number = |at: usize, bytes: usize| {
        (0..bytes).fold(0_usize, |value, index| {
            value | (zip[at + index] as usize) << (8 * index)
        })
    };
    let end = (0..=zip.len() - 22)
        .rev()
        .find(|&at| number(at, 4) == 0x0605_4b50)
        .expect("the end of the directory of a zip");
    let (count, mut at) = (number(end + 10, 2), number(end + 16, 4));
    let mut files = Vec::new();
    for _ in 0..count {
        assert_eq!(number(at, 4), 0x0201_4b50, "a file in the directory");
        let (method, packed, size) = (number(at + 10, 2), number(at + 20, 4), number(at + 24, 4));
        let (name_length, extra, comment) =
            (number(at + 28, 2), number(at + 30, 2), number(at + 32, 2));
        let header = number(at + 42, 4);
        let name = String::from_utf8(zip[at + 46..at + 46 + name_length].to_vec()).unwrap();
        at += 46 + name_length + extra + comment;
        assert_eq!(number(header, 4), 0x0403_4b50, "the header of {name}");
        let data = header + 30 + number(header + 26, 2) + number(header + 28, 2);
        let data = &zip[data..data + packed];
        let bytes = match method {
            0 => data.to_vec(),
            8 => {
                let mut bytes = Vec::new();
                flate2::read::DeflateDecoder::new(data)
                    .read_to_end(&mut bytes)
                    .unwrap();
                bytes
            }
            other => panic!("{name} is packed by method {other}"),
        };
        assert_eq!(bytes.len(), size, "the size of {name}");
        files.push((name, bytes));
    }
    files
}

/// Writes a zip whose files can say that they unpack to another size than they do: `Some` is the size each says.
pub fn write_zip_saying(path: &Path, files: &[(&str, &[u8], Option<u32>)]) {
    use std::io::Write;
    let number = |all: &mut Vec<u8>, value: u32, bytes: usize| {
        all.extend_from_slice(&value.to_le_bytes()[..bytes]);
    };
    let mut zip = Vec::new();
    let mut directory = Vec::new();
    for &(name, bytes, said) in files {
        let mut packer =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        packer.write_all(bytes).unwrap();
        let packed = packer.finish().unwrap();
        let mut sum = flate2::Crc::new();
        sum.update(bytes);
        let offset = zip.len() as u32;
        // Version 2.0, no flags, deflate, 1 January 1980, the sum, the sizes, the name and no extra field.
        let fields = |all: &mut Vec<u8>| {
            number(all, 20, 2);
            number(all, 0, 2);
            number(all, 8, 2);
            number(all, 0, 2);
            number(all, 0x21, 2);
            number(all, sum.sum(), 4);
            number(all, packed.len() as u32, 4);
            number(all, said.unwrap_or(bytes.len() as u32), 4);
            number(all, name.len() as u32, 2);
            number(all, 0, 2);
        };
        number(&mut zip, 0x0403_4b50, 4);
        fields(&mut zip);
        zip.extend_from_slice(name.as_bytes());
        zip.extend_from_slice(&packed);

        number(&mut directory, 0x0201_4b50, 4);
        number(&mut directory, 20, 2);
        fields(&mut directory);
        // No comment, the first disk, no attributes, and where its header is.
        for _ in 0..3 {
            number(&mut directory, 0, 2);
        }
        number(&mut directory, 0, 4);
        number(&mut directory, offset, 4);
        directory.extend_from_slice(name.as_bytes());
    }
    let start = zip.len() as u32;
    zip.extend_from_slice(&directory);
    number(&mut zip, 0x0605_4b50, 4);
    number(&mut zip, 0, 2);
    number(&mut zip, 0, 2);
    number(&mut zip, files.len() as u32, 2);
    number(&mut zip, files.len() as u32, 2);
    number(&mut zip, directory.len() as u32, 4);
    number(&mut zip, start, 4);
    number(&mut zip, 0, 2);
    std::fs::write(path, zip).unwrap();
}
