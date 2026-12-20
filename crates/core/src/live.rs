//! Layers that are computed while they are read: virtual rasters of GDAL whose bands a function of ours works out.
//!
//! Each is a VRT file in a folder of its own, with one for each level of overviews: a level is read one to one when the map
//! is drawn, so that a function that looks at the pixels around one knows how far apart they are. What it reads, it reads
//! through files of that folder too, which name the rasters with all that is needed to open them again.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_int, c_void};
use std::fmt::Write as _;
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError};

use gdal::Metadata;
use gdal_sys::{CPLErr, CSLConstList, GDALDataType};
use tempfile::TempDir;

use crate::convert::choose_resampling;
use crate::crs::Conversion;
use crate::error::{Error, Result};
use crate::formula::{Formula, Named, Program};
use crate::placed::Affine;
use crate::raster::{Raster, open_computed};
use crate::sheets::same_pixels;
use crate::translate::{translate, warp_into};

/// Levels are made until both sides are at most this long.
const SMALLEST_LEVEL: usize = 256;

/// What a live layer works out.
#[derive(Debug, Clone, PartialEq)]
pub enum Recipe {
    /// Over bands of any number of rasters, on the pixels of the first one that it names. A pixel without data in one of
    /// them has none, as in `calculate`.
    Formula(Formula),
}

/// A raster that is computed while it is read, from rasters that stay as they are. Its files, and what computes it, last as
/// long as it does: every [`Raster`] opened from it has to be closed first.
pub struct Live {
    path: PathBuf,
    /// Dropped in this order: the files only after nothing can compute them any more.
    _work: Registered,
    _folder: TempDir,
}

impl Live {
    /// Reads nothing but what the rasters say about themselves.
    pub fn new(recipe: &Recipe, files: &[Named]) -> Result<Live> {
        let Recipe::Formula(formula) = recipe;
        let program = formula.bind(files)?;
        let mut used: Vec<usize> = Vec::new();
        for &(file, _) in &program.inputs {
            if !used.contains(&file) {
                used.push(file);
            }
        }
        let first = files[used[0]].raster;
        let folder = tempfile::Builder::new()
            .prefix("geotiffy-live-")
            .tempdir()
            .map_err(written)?;
        let grid = Grid::of(first);
        let levels = grid.levels();
        // Each raster as a VRT that names it, with its mask and what it needs to be opened.
        let mut kept = HashMap::new();
        for &file in &used {
            let raster = files[file].raster;
            let path = folder.path().join(format!("source-{file}.vrt"));
            keep(raster, &path).map_err(|error| error.context(files[file].name))?;
            let is_same = same_pixels(first.transform(), raster.transform(), grid.size)
                && (raster.info().width, raster.info().height) == grid.size
                && match (&raster.info().crs, &first.info().crs) {
                    (Some(own), Some(wanted)) => Conversion::between(own, wanted)?.is_none(),
                    (own, wanted) => own.is_none() && wanted.is_none(),
                };
            kept.insert(file, (path, is_same));
        }
        let work = Registered::new(program);
        let program = work.program();
        let numbers = match (program.inputs.iter()).any(|&(file, band)| {
            let about = &files[file].raster.info().bands[band - 1];
            ["UInt32", "Int32", "UInt64", "Int64", "Float64"].contains(&about.data_type.as_str())
        }) {
            true => "Float64",
            false => "Float32",
        };
        let srs = first.dataset().projection();
        let mut overviews = Vec::new();
        for (level, size) in levels.iter().enumerate().rev() {
            let mut sources = String::new();
            for &(file, band) in &program.inputs {
                let raster = files[file].raster;
                let (kept, is_same) = &kept[&file];
                let read = match is_same {
                    // GDAL reads it reduced, from its overviews.
                    true => kept.clone(),
                    false => {
                        let warped = folder.path().join(format!("warped-{file}-{level}.vrt"));
                        if !warped.exists() {
                            warp_level(raster, band, kept, &warped, &grid, *size, &srs)
                                .map_err(|error| error.context(files[file].name))?;
                        }
                        warped
                    }
                };
                let (width, height) = match is_same {
                    true => grid.size,
                    false => *size,
                };
                let (scale, offset) = raster.info().bands[band - 1].conversion;
                write!(
                    sources,
                    "<ComplexSource><SourceFilename relativeToVRT='0'>{}</SourceFilename>\
                     <SourceBand>{band}</SourceBand>\
                     <SrcRect xOff='0' yOff='0' xSize='{width}' ySize='{height}'/>\
                     <DstRect xOff='0' yOff='0' xSize='{}' ySize='{}'/>\
                     <UseMaskBand>true</UseMaskBand><ScaleOffset>{offset}</ScaleOffset>\
                     <ScaleRatio>{scale}</ScaleRatio></ComplexSource>",
                    escaped(&text_of(&read)?),
                    size.0,
                    size.1,
                )
                .expect("writing to a string");
            }
            let path = match level {
                0 => folder.path().join("live.vrt"),
                _ => folder.path().join(format!("level-{level}.vrt")),
            };
            let band = format!(
                "<VRTRasterBand dataType='{numbers}' band='1' subClass='VRTDerivedRasterBand'>\
                 <NoDataValue>nan</NoDataValue><PixelFunctionType>{FORMULA}</PixelFunctionType>\
                 <PixelFunctionArguments work='{}'/><SourceTransferType>Float64</SourceTransferType>\
                 {sources}{}</VRTRasterBand>",
                work.0,
                match level {
                    0 => overviews.iter().rev().cloned().collect::<String>(),
                    _ => String::new(),
                }
            );
            std::fs::write(&path, grid.dataset(*size, &srs, &band)).map_err(written)?;
            if level > 0 {
                overviews.push(format!(
                    "<Overview><SourceFilename relativeToVRT='0'>{}</SourceFilename>\
                     <SourceBand>1</SourceBand></Overview>",
                    escaped(&text_of(&path)?)
                ));
                continue;
            }
            return Ok(Live {
                path,
                _work: work,
                _folder: folder,
            });
        }
        unreachable!("there is always the level of the raster itself")
    }

    /// Each thread that reads it opens it for itself.
    pub fn open(&self) -> Result<Raster> {
        open_computed(&self.path)
    }
}

/// The pixels of a raster.
struct Grid {
    transform: [f64; 6],
    size: (usize, usize),
}

impl Grid {
    fn of(raster: &Raster) -> Grid {
        Grid {
            transform: raster.transform().unwrap_or(Affine::UNPLACED.0),
            size: (raster.info().width, raster.info().height),
        }
    }

    /// The size of each level, from the raster itself on, each half as large as the one before, as overviews are.
    fn levels(&self) -> Vec<(usize, usize)> {
        let mut levels = vec![self.size];
        let mut reduction = 1;
        while levels
            .last()
            .is_some_and(|&(width, height)| width.max(height) > SMALLEST_LEVEL)
        {
            reduction *= 2;
            levels.push((
                self.size.0.div_ceil(reduction),
                self.size.1.div_ceil(reduction),
            ));
        }
        levels
    }

    /// Where the pixels of a level lie: as large as they have to be to cover the raster, as GDAL makes those of overviews.
    fn transform_of(&self, (width, height): (usize, usize)) -> [f64; 6] {
        let across = self.size.0 as f64 / width as f64;
        let down = self.size.1 as f64 / height as f64;
        let [x, a, b, y, c, d] = self.transform;
        [x, a * across, b * down, y, c * across, d * down]
    }

    /// A VRT of a level with one band.
    fn dataset(&self, size: (usize, usize), srs: &str, band: &str) -> String {
        let [x, a, b, y, c, d] = self.transform_of(size);
        let srs = match srs {
            "" => String::new(),
            srs => format!("<SRS>{}</SRS>", escaped(srs)),
        };
        format!(
            "<VRTDataset rasterXSize='{}' rasterYSize='{}'>{srs}\
             <GeoTransform>{x:e}, {a:e}, {b:e}, {y:e}, {c:e}, {d:e}</GeoTransform>{band}</VRTDataset>",
            size.0, size.1
        )
    }

    /// West, south, east and north.
    fn bounds(&self) -> [f64; 4] {
        let corner =
            |column: usize, row: usize| Affine(self.transform).apply((column as f64, row as f64));
        let (west, north) = corner(0, 0);
        let (east, south) = corner(self.size.0, self.size.1);
        [west, south.min(north), east, north.max(south)]
    }
}

/// Writes a VRT that names a raster, as GDAL opens it, with its mask.
fn keep(raster: &Raster, path: &Path) -> Result<()> {
    if raster.dataset().description()?.is_empty() {
        return Err(Error::new(
            "it is not a file of its own, such as a picture in a KML file: make a file of it first",
        ));
    }
    let arguments = ["-of", "VRT"].map(String::from);
    translate(raster.dataset(), path, &arguments, &mut |_| {
        ControlFlow::Continue(())
    })
}

/// Writes a VRT of a raster on the pixels of a level of another one, from its overviews where they suit.
fn warp_level(
    raster: &Raster,
    band: usize,
    kept: &Path,
    warped: &Path,
    grid: &Grid,
    size: (usize, usize),
    srs: &str,
) -> Result<()> {
    let about = &raster.info().bands[band - 1];
    let has_classes = about.palette.is_some() || raster.seems_classified();
    let method = choose_resampling(None, has_classes, about, || Ok(1.0))?;
    let [west, south, east, north] = grid.bounds();
    let mut arguments: Vec<String> = ["-r", method.name(), "-ovr", "AUTO", "-dstalpha"]
        .map(String::from)
        .into();
    if raster.hiding_band().is_some() {
        arguments.push("-srcalpha".into());
    }
    if !srs.is_empty() {
        arguments.extend(["-t_srs".to_owned(), srs.to_owned()]);
    }
    arguments.push("-te".into());
    arguments.extend([west, south, east, north].map(|it| format!("{it:e}")));
    arguments.push("-ts".into());
    arguments.extend([size.0, size.1].map(|it| it.to_string()));
    let source = gdal::Dataset::open(kept)?;
    warp_into(&source, Some(warped), &arguments).map(drop)
}

fn written(error: std::io::Error) -> Error {
    Error::new(format!("cannot write its files: {error}"))
}

fn text_of(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::new("its name cannot be written as text"))
}

/// Text as it can stand in XML, between quotes too: a file name or a coordinate system can hold anything.
fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '\'' => escaped.push_str("&apos;"),
            '"' => escaped.push_str("&quot;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// The name GDAL knows the function of formulas by.
const FORMULA: &str = "geotiffy_formula";

/// What the functions work out, under numbers that the VRT files name.
static WORKS: Mutex<Vec<(u64, Arc<Program>)>> = Mutex::new(Vec::new());

/// Removes what it names when it is dropped.
struct Registered(u64);

impl Registered {
    fn new(program: Program) -> Registered {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        static FUNCTIONS: Once = Once::new();
        FUNCTIONS.call_once(|| {
            let name = CString::new(FORMULA).expect("no nul");
            // SAFETY: the name is copied by GDAL, and the function lives as long as the program.
            let done = unsafe {
                gdal_sys::GDALAddDerivedBandPixelFuncWithArgs(
                    name.as_ptr(),
                    Some(run_formula),
                    c"".as_ptr(),
                )
            };
            assert_eq!(done, CPLErr::CE_None, "GDAL takes a pixel function");
        });
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        works().push((number, Arc::new(program)));
        Registered(number)
    }

    fn program(&self) -> Arc<Program> {
        let works = works();
        let found = works.iter().find(|(number, _)| *number == self.0);
        found.expect("registered").1.clone()
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        works().retain(|(number, _)| *number != self.0);
    }
}

/// Nothing that can panic runs while it is held.
fn works() -> std::sync::MutexGuard<'static, Vec<(u64, Arc<Program>)>> {
    WORKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What GDAL calls to compute a formula. The sources come as the values they stand for, not a number where they have no data.
unsafe extern "C" fn run_formula(
    sources: *mut *mut c_void,
    count: c_int,
    out: *mut c_void,
    width: c_int,
    height: c_int,
    source_type: GDALDataType::Type,
    out_type: GDALDataType::Type,
    pixel_space: c_int,
    line_space: c_int,
    arguments: CSLConstList,
) -> CPLErr::Type {
    let outcome = catch_unwind(AssertUnwindSafe(|| -> std::result::Result<(), String> {
        let mut number = None;
        let mut at = arguments;
        // SAFETY: GDAL gives a list of strings that ends with a null pointer, or none.
        while !at.is_null() && !unsafe { *at }.is_null() {
            let item = unsafe { CStr::from_ptr(*at) }.to_str().unwrap_or_default();
            if let Some(found) = item.strip_prefix("work=") {
                number = found.parse::<u64>().ok();
            }
            at = unsafe { at.add(1) };
        }
        let number = number.ok_or("the file names no formula")?;
        let program = (works().iter().find(|(known, _)| *known == number))
            .map(|(_, program)| program.clone())
            .ok_or("the formula of this layer is no longer there")?;
        let (width, height) = (width as usize, height as usize);
        let pixels = width * height;
        if count as usize != program.inputs.len() || source_type != GDALDataType::GDT_Float64 {
            return Err("the file does not match its formula".into());
        }
        let mut inputs = Vec::with_capacity(pixels * program.inputs.len());
        for index in 0..program.inputs.len() {
            // SAFETY: GDAL gives as many sources as it says, each of `pixels` numbers of the type it says.
            let source =
                unsafe { std::slice::from_raw_parts(*sources.add(index) as *const f64, pixels) };
            inputs.extend_from_slice(source);
        }
        let mut result = vec![f64::NAN; pixels];
        program.run(&inputs, 0, &mut result);
        for row in 0..height {
            // SAFETY: GDAL's buffer holds `height` rows of `width` values of its type, spaced as it says.
            unsafe {
                gdal_sys::GDALCopyWords64(
                    result[row * width..].as_ptr().cast(),
                    GDALDataType::GDT_Float64,
                    8,
                    out.cast::<u8>().add(row * line_space as usize).cast(),
                    out_type,
                    pixel_space,
                    width as i64,
                );
            }
        }
        Ok(())
    }));
    let problem = match outcome {
        Ok(Ok(())) => return CPLErr::CE_None,
        Ok(Err(problem)) => problem,
        Err(_) => "computing it stopped unexpectedly".to_owned(),
    };
    let message = CString::new(problem).unwrap_or_default();
    // SAFETY: the format takes one string, which outlives the call.
    unsafe {
        gdal_sys::CPLError(
            CPLErr::CE_Failure,
            // CPLE_AppDefined
            1,
            c"%s".as_ptr(),
            message.as_ptr(),
        );
    }
    CPLErr::CE_Failure
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::path::Path;
    use std::sync::{Mutex, Once};

    use gdal::{Dataset, DriverManager};
    use gdal_sys::{CPLErr, CSLConstList, GDALDataType};

    /// What the probe was given, call by call: the size asked for, and its arguments.
    static SEEN: Mutex<Vec<(usize, usize, Vec<String>)>> = Mutex::new(Vec::new());

    /// The sum of each pixel and the eight around it, which come as nine sources.
    unsafe extern "C" fn probe(
        sources: *mut *mut c_void,
        count: c_int,
        out: *mut c_void,
        width: c_int,
        height: c_int,
        source_type: GDALDataType::Type,
        out_type: GDALDataType::Type,
        pixel_space: c_int,
        line_space: c_int,
        arguments: CSLConstList,
    ) -> CPLErr::Type {
        let (width, height) = (width as usize, height as usize);
        let mut list = Vec::new();
        let mut at = arguments;
        while !at.is_null() && !unsafe { *at }.is_null() {
            list.push(
                unsafe { CStr::from_ptr(*at) }
                    .to_string_lossy()
                    .into_owned(),
            );
            at = unsafe { at.add(1) };
        }
        SEEN.lock().unwrap().push((width, height, list));
        if count != 9
            || source_type != GDALDataType::GDT_Float64
            || out_type != GDALDataType::GDT_Float64
        {
            return CPLErr::CE_Failure;
        }
        let sources = unsafe { std::slice::from_raw_parts(sources, 9) };
        for row in 0..height {
            for column in 0..width {
                let index = row * width + column;
                let sum: f64 = (sources.iter())
                    .map(|&source| unsafe { *(source as *const f64).add(index) })
                    .sum();
                let place = row * line_space as usize + column * pixel_space as usize;
                unsafe { *(out as *mut u8).add(place).cast::<f64>() = sum };
            }
        }
        CPLErr::CE_None
    }

    fn register() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let name = CString::new("geotiffy_probe").unwrap();
            let wanted = CString::new(
                "<PixelFunctionArgumentsList><Argument type='builtin' value='xoff'/>\
                 <Argument type='builtin' value='yoff'/><Argument type='builtin' value='geotransform'/>\
                 </PixelFunctionArgumentsList>",
            )
            .unwrap();
            let done = unsafe {
                gdal_sys::GDALAddDerivedBandPixelFuncWithArgs(
                    name.as_ptr(),
                    Some(probe),
                    wanted.as_ptr() as *const c_char,
                )
            };
            assert_eq!(done, CPLErr::CE_None);
        });
    }

    /// The band shifted by one pixel each way, as nine sources, of the raster or of one of its overviews.
    fn nine(
        path: &Path,
        (width, height): (usize, usize),
        level: Option<usize>,
        transform: [f64; 6],
        overview: &str,
    ) -> String {
        let opening = level.map_or(String::new(), |level| {
            format!("<OpenOptions><OOI key='OVERVIEW_LEVEL'>{level}</OOI></OpenOptions>")
        });
        let mut sources = String::new();
        for down in -1_isize..=1 {
            for across in -1_isize..=1 {
                let (from_x, to_x) = (across.max(0), (-across).max(0));
                let (from_y, to_y) = (down.max(0), (-down).max(0));
                let (w, h) = (width - across.unsigned_abs(), height - down.unsigned_abs());
                sources += &format!(
                    "<SimpleSource><SourceFilename>{}</SourceFilename>{opening}<SourceBand>1</SourceBand>\
                     <SrcRect xOff='{from_x}' yOff='{from_y}' xSize='{w}' ySize='{h}'/>\
                     <DstRect xOff='{to_x}' yOff='{to_y}' xSize='{w}' ySize='{h}'/></SimpleSource>",
                    path.display()
                );
            }
        }
        let [x, a, b, y, c, d] = transform;
        format!(
            "<VRTDataset rasterXSize='{width}' rasterYSize='{height}'>\
             <GeoTransform>{x}, {a}, {b}, {y}, {c}, {d}</GeoTransform>\
             <VRTRasterBand dataType='Float64' band='1' subClass='VRTDerivedRasterBand'>\
             <PixelFunctionType>geotiffy_probe</PixelFunctionType>\
             <NoDataValue>nan</NoDataValue>\
             <SourceTransferType>Float64</SourceTransferType>{sources}{overview}\
             </VRTRasterBand></VRTDataset>"
        )
    }

    #[test]
    fn a_pixel_function_is_given_a_border_and_where_its_request_begins() {
        register();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("heights.tif");
        let (width, height) = (16, 12);
        {
            let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
            let mut file = driver
                .create_with_band_type::<f64, _>(&path, width, height, 1)
                .unwrap();
            file.set_geo_transform(&[1000.0, 2.0, 0.0, 5000.0, 0.0, -2.0])
                .unwrap();
            let values: Vec<f64> = (0..width * height)
                .map(|index| (1 + index % width + 100 * (index / width)) as f64)
                .collect();
            let mut buffer = gdal::raster::Buffer::new((width, height), values);
            file.rasterband(1)
                .unwrap()
                .write((0, 0), (width, height), &mut buffer)
                .unwrap();
            file.build_overviews("NEAREST", &[2], &[]).unwrap();
        }
        let level = folder.path().join("level.vrt");
        std::fs::write(
            &level,
            nine(
                &path,
                (8, 6),
                Some(0),
                [1000.0, 4.0, 0.0, 5000.0, 0.0, -4.0],
                "",
            ),
        )
        .unwrap();
        let overview = format!(
            "<Overview><SourceFilename>{}</SourceFilename><SourceBand>1</SourceBand></Overview>",
            level.display()
        );
        let vrt = nine(
            &path,
            (width, height),
            None,
            [1000.0, 2.0, 0.0, 5000.0, 0.0, -2.0],
            &overview,
        );
        let live = Dataset::open(&vrt).unwrap();
        let band = live.rasterband(1).unwrap();
        let read = |window: (isize, isize), size: (usize, usize), into: (usize, usize)| {
            SEEN.lock().unwrap().clear();
            let values = band.read_as::<f64>(window, size, into, None).unwrap();
            let seen = SEEN.lock().unwrap().clone();
            (values.data().to_vec(), seen)
        };
        // Each value is 1 + its column + 100 times its row, so nine around a pixel make nine times its own.
        let around = |column: usize, row: usize| 9.0 * (1 + column + 100 * row) as f64;
        let arguments = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();

        let (whole, seen) = read((0, 0), (16, 12), (16, 12));
        assert_eq!(whole[2 * 16 + 1], around(1, 2));
        // Beyond the edge a source has nothing, which comes as no data.
        assert!(whole[2 * 16].is_nan());
        let expected = ["xoff=0", "yoff=0", "geotransform=1000, 2, 0, 5000, 0, -2"];
        assert_eq!(seen, [(16, 12, arguments(&expected))]);

        // The pixels around a part are there, also across its edges.
        let (part, seen) = read((4, 2), (4, 4), (4, 4));
        assert_eq!(part[0], around(4, 2));
        assert_eq!(seen[0].2[..2], arguments(&["xoff=4", "yoff=2"]));

        // Halved, it is read from the level with the pixels of an overview, one to one, which says how large they are.
        let (halved, seen) = read((0, 0), (16, 12), (8, 6));
        assert_eq!(halved[8 + 1], around(2, 2));
        let expected = ["xoff=0", "yoff=0", "geotransform=1000, 4, 0, 5000, 0, -4"];
        assert_eq!(seen, [(8, 6, arguments(&expected))]);

        // Reduced by less than half, the function is given pixels further apart than it is told: such reads go through a
        // level one to one.
        let (_, seen) = read((0, 0), (16, 12), (11, 7));
        assert_eq!(seen[0].0, 11);
        assert_eq!(seen[0].2[2], "geotransform=1000, 2, 0, 5000, 0, -2");
    }
}
