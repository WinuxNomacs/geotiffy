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
use gdal_sys::{CPLErr, CSLConstList, GDALDataType, GDALDerivedPixelFuncWithArgs};
use tempfile::TempDir;

use crate::around::{Neighbourhood, Statistic};
use crate::convert::choose_resampling;
use crate::crs::Conversion;
use crate::error::{Error, Result};
use crate::formula::{Formula, Named, Program};
use crate::placed::Affine;
use crate::raster::{Raster, open_computed};
use crate::relief::{Ground, metres_of};
use crate::sheets::same_pixels;
use crate::terrain::{Survey, Terrain};
use crate::translate::{translate, warp_into};

/// Levels are made until both sides are at most this long.
const SMALLEST_LEVEL: usize = 256;

/// What a live layer works out.
#[derive(Debug, Clone, PartialEq)]
pub enum Recipe {
    /// Over bands of any number of rasters, on the pixels of the first one that it names. A pixel without data in one of
    /// them has none, as in `calculate`.
    Formula(Formula),
    /// What the heights in a band of the first raster, counted from 1, say about the shape of the ground, as in `terrain`,
    /// with a surface fitted `over` so many metres on each side of a pixel or from the eight around it. Zoomed out, it is
    /// worked out on the pixels of the level read: from the eight around them, slopes look gentler; over a distance, they
    /// look the same until the pixels are larger than the distance.
    Terrain {
        band: usize,
        terrain: Terrain,
        over: Option<f64>,
    },
    /// A statistic of the values in a band of the first raster, counted from 1, within so many metres of each pixel, as in
    /// `around`. Zoomed out, it is worked out on the pixels of the level read, within the same distance.
    Around {
        band: usize,
        statistic: Statistic,
        within: f64,
    },
}

/// A raster that is computed while it is read, from rasters that stay as they are. Its files, and what computes it, last as
/// long as it does: every [`Raster`] opened from it has to be closed first.
pub struct Live {
    path: PathBuf,
    /// Each pixel is worked out from those around it.
    reads_by_level: bool,
    /// Dropped in this order: the files only after nothing can compute them any more.
    _works: Vec<Registered>,
    _folder: TempDir,
}

/// What each level of a live layer is made of.
struct Levels {
    grid: Grid,
    /// The coordinate system of its pixels, as GDAL writes it.
    srs: String,
    /// The kind of number of its band, as GDAL names it.
    numbers: &'static str,
    function: &'static str,
    /// From the raster itself on: its size, its sources as a VRT names them, and what the function works out there.
    levels: Vec<((usize, usize), String, Arc<Registered>)>,
}

impl Live {
    /// Reads nothing but what the rasters say about themselves.
    pub fn new(recipe: &Recipe, files: &[Named]) -> Result<Live> {
        let folder = tempfile::Builder::new()
            .prefix("geotiffy-live-")
            .tempdir()
            .map_err(written)?;
        let Levels {
            grid,
            srs,
            numbers,
            function,
            levels,
        } = match recipe {
            Recipe::Formula(formula) => formula_levels(formula, files, folder.path())?,
            &Recipe::Terrain {
                band,
                terrain,
                over,
            } => {
                let [file, ..] = files else {
                    return Err(Error::new("it takes one raster"));
                };
                terrain_levels(file, band, terrain, over, folder.path())?
            }
            &Recipe::Around {
                band,
                statistic,
                within,
            } => {
                let [file, ..] = files else {
                    return Err(Error::new("it takes one raster"));
                };
                around_levels(file, band, statistic, within, folder.path())?
            }
        };
        let mut overviews = String::new();
        for (level, (size, sources, work)) in levels.iter().enumerate().skip(1) {
            let path = folder.path().join(format!("level-{level}.vrt"));
            let band = derived(numbers, function, work.0, sources, "");
            std::fs::write(&path, grid.dataset(*size, &srs, &band)).map_err(written)?;
            write!(
                overviews,
                "<Overview><SourceFilename relativeToVRT='0'>{}</SourceFilename>\
                 <SourceBand>1</SourceBand></Overview>",
                escaped(&text_of(&path)?)
            )
            .expect("writing to a string");
        }
        let (size, sources, work) = &levels[0];
        let path = folder.path().join("live.vrt");
        let band = derived(numbers, function, work.0, sources, &overviews);
        std::fs::write(&path, grid.dataset(*size, &srs, &band)).map_err(written)?;
        let mut works: Vec<Registered> = Vec::new();
        for (_, _, work) in levels {
            if let Ok(work) = Arc::try_unwrap(work) {
                works.push(work);
            }
        }
        Ok(Live {
            path,
            reads_by_level: matches!(recipe, Recipe::Terrain { .. } | Recipe::Around { .. }),
            _works: works,
            _folder: folder,
        })
    }

    /// The file that GDAL opens. It lies in a folder that goes with this.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Each thread that reads it opens it for itself.
    pub fn open(&self) -> Result<Raster> {
        open_computed(&self.path, self.reads_by_level)
    }
}

/// A band computed by a function of ours, which GDAL starts with no data where no source has any.
fn derived(numbers: &str, function: &str, work: u64, sources: &str, overviews: &str) -> String {
    format!(
        "<VRTRasterBand dataType='{numbers}' band='1' subClass='VRTDerivedRasterBand'>\
         <NoDataValue>nan</NoDataValue><PixelFunctionType>{function}</PixelFunctionType>\
         <PixelFunctionArguments work='{work}'/><SourceTransferType>Float64</SourceTransferType>\
         {sources}{overviews}</VRTRasterBand>"
    )
}

/// A band of a file as a source of a VRT, in the values it stands for, with no data where its mask says so. `from` is the part of
/// the file read, which may be finer, and `to` where it lies in the level.
fn source(
    file: &Path,
    band: usize,
    conversion: (f64, f64),
    from: [f64; 4],
    to: [f64; 4],
) -> Result<String> {
    let (scale, offset) = conversion;
    let [x, y, width, height] = from;
    let [to_x, to_y, to_width, to_height] = to;
    Ok(format!(
        "<ComplexSource><SourceFilename relativeToVRT='0'>{}</SourceFilename>\
         <SourceBand>{band}</SourceBand>\
         <SrcRect xOff='{x:e}' yOff='{y:e}' xSize='{width:e}' ySize='{height:e}'/>\
         <DstRect xOff='{to_x:e}' yOff='{to_y:e}' xSize='{to_width:e}' ySize='{to_height:e}'/>\
         <UseMaskBand>true</UseMaskBand><ScaleOffset>{offset:e}</ScaleOffset>\
         <ScaleRatio>{scale:e}</ScaleRatio></ComplexSource>",
        escaped(&text_of(file)?)
    ))
}

fn formula_levels(formula: &Formula, files: &[Named], folder: &Path) -> Result<Levels> {
    let program = formula.bind(files)?;
    let mut used: Vec<usize> = Vec::new();
    for &(file, _) in &program.inputs {
        if !used.contains(&file) {
            used.push(file);
        }
    }
    let first = files[used[0]].raster;
    let grid = Grid::of(first);
    // Each raster as a VRT that names it, with its mask and what it needs to be opened.
    let mut kept = HashMap::new();
    for &file in &used {
        let raster = files[file].raster;
        let path = folder.join(format!("source-{file}.vrt"));
        keep(raster, &path).map_err(|error| error.context(files[file].name))?;
        let is_same = same_pixels(first.transform(), raster.transform(), grid.size)
            && (raster.info().width, raster.info().height) == grid.size
            && match (&raster.info().crs, &first.info().crs) {
                (Some(own), Some(wanted)) => Conversion::between(own, wanted)?.is_none(),
                (own, wanted) => own.is_none() && wanted.is_none(),
            };
        kept.insert(file, (path, is_same));
    }
    let numbers = match (program.inputs.iter()).any(|&(file, band)| {
        holding(&files[file].raster.info().bands[band - 1].data_type) == "Float64"
    }) {
        true => "Float64",
        false => "Float32",
    };
    let srs = first.dataset().projection();
    let inputs = program.inputs.clone();
    let work = Arc::new(Registered::new(Work::Formula(program)));
    let mut levels = Vec::new();
    for (level, size) in grid.levels().into_iter().enumerate() {
        let mut sources = String::new();
        for &(file, band) in &inputs {
            let raster = files[file].raster;
            let (kept, is_same) = &kept[&file];
            let (read, (width, height)) = match is_same {
                // GDAL reads it reduced, from its overviews.
                true => (kept.clone(), grid.size),
                false => {
                    let warped = folder.join(format!("warped-{file}-{level}.vrt"));
                    if !warped.exists() {
                        warp_level(raster, band, kept, &warped, &grid, size, &srs)
                            .map_err(|error| error.context(files[file].name))?;
                    }
                    (warped, size)
                }
            };
            let from = [0.0, 0.0, width as f64, height as f64];
            let to = [0.0, 0.0, size.0 as f64, size.1 as f64];
            let conversion = raster.info().bands[band - 1].conversion;
            sources += &source(&read, band, conversion, from, to)?;
        }
        levels.push((size, sources, work.clone()));
    }
    Ok(Levels {
        grid,
        srs,
        numbers,
        function: FORMULA,
        levels,
    })
}

fn terrain_levels(
    file: &Named,
    band: usize,
    terrain: Terrain,
    over: Option<f64>,
    folder: &Path,
) -> Result<Levels> {
    let raster = file.raster;
    let about = raster.number_band(band)?;
    if !terrain.is_possible() {
        return Err(Error::new("no light can come from there"));
    }
    let unit = match terrain.needs_metres() {
        true => metres_of(about.height_unit())?,
        false => 1.0,
    };
    let kept = folder.join("source-0.vrt");
    keep(raster, &kept).map_err(|error| error.context(file.name))?;
    let grid = Grid::of(raster);
    let crs = raster.dataset().spatial_ref().ok();
    let srs = raster.dataset().projection();
    let mut levels = Vec::new();
    for (level, size) in grid.levels().into_iter().enumerate() {
        let across = grid.size.0 as f64 / size.0 as f64;
        let down = grid.size.1 as f64 / size.1 as f64;
        let survey = Survey {
            terrain,
            ground: Ground::under(crs.as_ref(), grid.transform_of(size), size),
            unit,
            over,
        };
        if over.is_some() {
            if level == 0 {
                // On coarser levels, a distance less than a pixel fits the eight around it.
                survey.check()?;
            }
            // The function reads the heights around what it works out from a file of their own.
            let (source, heights) = level_file(
                &kept,
                band,
                about.conversion,
                &grid,
                size,
                &srs,
                level,
                folder,
            )?;
            let work = Work::Fitted { survey, heights };
            levels.push((size, source, Arc::new(Registered::new(work))));
            continue;
        }
        let mut sources = String::new();
        // Each pixel with the one above it to the left first, row by row, by one pixel of the level.
        for shift_down in -1_i32..=1 {
            for shift_across in -1_i32..=1 {
                let along = |shift: i32, length: usize, scale: f64| {
                    let cut = f64::from(shift.unsigned_abs());
                    let kept = length as f64 - cut;
                    // Beside the only row or column there is none: a source that lies past the end of the level, since one of
                    // no size is refused.
                    if kept < 1.0 {
                        return (0.0, scale, length as f64, 1.0);
                    }
                    let (from, to) = (f64::from(shift.max(0)), f64::from((-shift).max(0)));
                    (from * scale, kept * scale, to, kept)
                };
                let (x, width, to_x, to_width) = along(shift_across, size.0, across);
                let (y, height, to_y, to_height) = along(shift_down, size.1, down);
                let from = [x, y, width, height];
                let to = [to_x, to_y, to_width, to_height];
                sources += &source(&kept, band, about.conversion, from, to)?;
            }
        }
        levels.push((
            size,
            sources,
            Arc::new(Registered::new(Work::Terrain(survey))),
        ));
    }
    Ok(Levels {
        srs,
        grid,
        numbers: "Float32",
        function: TERRAIN,
        levels,
    })
}

/// The values of a band of a raster as they are on a level, in a file of their own that a function reads around what it works
/// out, and as the source of a VRT that only says where the pixels lie.
#[allow(clippy::too_many_arguments)]
fn level_file(
    kept: &Path,
    band: usize,
    conversion: (f64, f64),
    grid: &Grid,
    size: (usize, usize),
    srs: &str,
    level: usize,
    folder: &Path,
) -> Result<(String, PathBuf)> {
    let whole = [0.0, 0.0, grid.size.0 as f64, grid.size.1 as f64];
    let to = [0.0, 0.0, size.0 as f64, size.1 as f64];
    let source = source(kept, band, conversion, whole, to)?;
    let band = format!(
        "<VRTRasterBand dataType='Float64' band='1'><NoDataValue>nan</NoDataValue>{source}</VRTRasterBand>"
    );
    let path = folder.join(format!("values-{level}.vrt"));
    std::fs::write(&path, grid.dataset(size, srs, &band)).map_err(written)?;
    Ok((source, path))
}

fn around_levels(
    file: &Named,
    band: usize,
    statistic: Statistic,
    within: f64,
    folder: &Path,
) -> Result<Levels> {
    let raster = file.raster;
    // Checks the band, and the distance on the pixels of the raster. On coarser levels, one less than a pixel takes the pixel.
    Neighbourhood::of(raster, band, statistic, within).map_err(|error| error.context(file.name))?;
    let about = raster.number_band(band)?;
    let kept = folder.join("source-0.vrt");
    keep(raster, &kept).map_err(|error| error.context(file.name))?;
    let grid = Grid::of(raster);
    let crs = raster.dataset().spatial_ref().ok();
    let srs = raster.dataset().projection();
    let mut levels = Vec::new();
    for (level, size) in grid.levels().into_iter().enumerate() {
        let neighbourhood = Neighbourhood {
            statistic,
            within,
            ground: Ground::under(crs.as_ref(), grid.transform_of(size), size),
        };
        let (source, values) = level_file(
            &kept,
            band,
            about.conversion,
            &grid,
            size,
            &srs,
            level,
            folder,
        )?;
        let work = Work::Around {
            neighbourhood,
            values,
        };
        levels.push((size, source, Arc::new(Registered::new(work))));
    }
    Ok(Levels {
        srs,
        grid,
        numbers: match holding(&about.data_type) {
            "Float64" => "Float64",
            _ => "Float32",
        },
        function: TERRAIN,
        levels,
    })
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
    // No data where the raster does not reach. Not an alpha band: of another type than Byte, as it would be for heights, GDAL
    // would not take it as the mask of the values, and they would read 0 there.
    let mut arguments: Vec<String> = [
        "-r",
        method.name(),
        "-ovr",
        "AUTO",
        "-ot",
        holding(&about.data_type),
        "-dstnodata",
        "nan",
    ]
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

/// The type of floating-point numbers that holds the values of a band's type, as GDAL names them.
fn holding(data_type: &str) -> &'static str {
    match data_type {
        "UInt32" | "Int32" | "UInt64" | "Int64" | "Float64" => "Float64",
        _ => "Float32",
    }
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

/// The names GDAL knows our functions by.
const FORMULA: &str = "geotiffy_formula";
const TERRAIN: &str = "geotiffy_terrain";

/// What a function works out for one level.
enum Work {
    Formula(Program),
    Terrain(Survey),
    /// Over a distance, from the heights of the level in the file named, read with as many pixels around as the fit reaches.
    Fitted {
        survey: Survey,
        heights: PathBuf,
    },
    /// From the values of the level in the file named, read with as many pixels around as the circle reaches.
    Around {
        neighbourhood: Neighbourhood,
        values: PathBuf,
    },
}

/// What the functions work out, under numbers that the VRT files name.
static WORKS: Mutex<Vec<(u64, Arc<Work>)>> = Mutex::new(Vec::new());

/// Removes what it names when it is dropped.
struct Registered(u64);

impl Registered {
    fn new(work: Work) -> Registered {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        static FUNCTIONS: Once = Once::new();
        FUNCTIONS.call_once(|| {
            let functions: [(_, GDALDerivedPixelFuncWithArgs, &CStr); 2] = [
                (FORMULA, Some(run_formula), c""),
                (
                    TERRAIN,
                    Some(run_terrain),
                    c"<PixelFunctionArgumentsList><Argument type='builtin' value='xoff'/>\
                      <Argument type='builtin' value='yoff'/></PixelFunctionArgumentsList>",
                ),
            ];
            for (name, function, wanted) in functions {
                let name = CString::new(name).expect("no nul");
                // SAFETY: GDAL copies the texts, and the functions live as long as the program.
                let done = unsafe {
                    gdal_sys::GDALAddDerivedBandPixelFuncWithArgs(
                        name.as_ptr(),
                        function,
                        wanted.as_ptr(),
                    )
                };
                assert_eq!(done, CPLErr::CE_None, "GDAL takes a pixel function");
            }
        });
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        works().push((number, Arc::new(work)));
        Registered(number)
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        works().retain(|(number, _)| *number != self.0);
    }
}

/// Nothing that can panic runs while it is held.
fn works() -> std::sync::MutexGuard<'static, Vec<(u64, Arc<Work>)>> {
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
    let call = Call {
        sources,
        count,
        out,
        size: (width, height),
        types: (source_type, out_type),
        spaces: (pixel_space, line_space),
        arguments,
    };
    // SAFETY: GDAL passes what it says it does.
    unsafe { call.answer() }
}

/// What GDAL calls to compute terrain: the nine sources are the heights shifted by one pixel each way, or over a distance one
/// source of them, which only says where the pixels lie.
unsafe extern "C" fn run_terrain(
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
    let call = Call {
        sources,
        count,
        out,
        size: (width, height),
        types: (source_type, out_type),
        spaces: (pixel_space, line_space),
        arguments,
    };
    // SAFETY: GDAL passes what it says it does.
    unsafe { call.answer() }
}

/// A call of GDAL to one of our functions, with what it passes.
struct Call {
    sources: *mut *mut c_void,
    count: c_int,
    out: *mut c_void,
    size: (c_int, c_int),
    /// Of the sources, and of `out`.
    types: (GDALDataType::Type, GDALDataType::Type),
    /// Between the pixels and between the rows of `out`, in bytes.
    spaces: (c_int, c_int),
    arguments: CSLConstList,
}

impl Call {
    /// Works out the pixels, and tells GDAL why when it cannot.
    ///
    /// # Safety
    ///
    /// What it holds is as GDAL passes it: `count` sources of `size` numbers of their type each, an `out` of `size` numbers
    /// of its type spaced as it says, and a list of arguments that ends with a null pointer.
    unsafe fn answer(&self) -> CPLErr::Type {
        // SAFETY: as the caller promises.
        let outcome = catch_unwind(AssertUnwindSafe(|| unsafe { self.work_out() }));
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

    /// # Safety
    ///
    /// As for [`Call::answer`].
    unsafe fn work_out(&self) -> std::result::Result<(), String> {
        let (mut number, mut left, mut top) = (None, 0.0, 0.0);
        let mut at = self.arguments;
        // SAFETY: GDAL gives a list of strings that ends with a null pointer, or none.
        while !at.is_null() && !unsafe { *at }.is_null() {
            let item = unsafe { CStr::from_ptr(*at) }.to_str().unwrap_or_default();
            if let Some(found) = item.strip_prefix("work=") {
                number = found.parse::<u64>().ok();
            } else if let Some(found) = item.strip_prefix("xoff=") {
                left = found.parse::<f64>().unwrap_or_default();
            } else if let Some(found) = item.strip_prefix("yoff=") {
                top = found.parse::<f64>().unwrap_or_default();
            }
            at = unsafe { at.add(1) };
        }
        let number = number.ok_or("the file names nothing to work out")?;
        let work = (works().iter().find(|(known, _)| *known == number))
            .map(|(_, work)| work.clone())
            .ok_or("what this layer works out is no longer there")?;
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        let pixels = width * height;
        let wanted = match &*work {
            Work::Formula(program) => program.inputs.len(),
            Work::Terrain(_) => 9,
            Work::Fitted { .. } | Work::Around { .. } => 1,
        };
        if self.count as usize != wanted || self.types.0 != GDALDataType::GDT_Float64 {
            return Err("the file does not match what it works out".into());
        }
        // SAFETY: GDAL gives as many sources as it says, each of `pixels` numbers of the type it says.
        let sources: Vec<&[f64]> = (0..wanted)
            .map(|index| unsafe {
                std::slice::from_raw_parts(*self.sources.add(index) as *const f64, pixels)
            })
            .collect();
        let mut result = vec![f64::NAN; pixels];
        match &*work {
            Work::Formula(program) => program.run(&sources.concat(), 0, &mut result),
            Work::Terrain(survey) => {
                // The heights with a border of one pixel, which comes from the sources that are shifted.
                let wide = width + 2;
                let mut around = vec![f64::NAN; wide * (height + 2)];
                for (index, source) in sources.iter().enumerate() {
                    let (down, across) = (index / 3, index % 3);
                    for row in 0..height {
                        let from = &source[row * width..(row + 1) * width];
                        let start = (row + down) * wide + across;
                        around[start..start + width].copy_from_slice(from);
                    }
                }
                let inner = crate::raster::Window {
                    x: 1,
                    y: 1,
                    width,
                    height,
                };
                survey.run_from(
                    &around,
                    (wide, height + 2),
                    top - 1.0,
                    inner,
                    0,
                    &mut result,
                );
            }
            Work::Fitted { survey, heights } => {
                let place = (left as usize, top as usize);
                let read = read_around(heights, place, (width, height), survey.reach())?;
                let (top, inner) = (read.top as f64, read.inner);
                survey.run_from(&read.values, read.size, top, inner, 0, &mut result);
            }
            Work::Around {
                neighbourhood,
                values,
            } => {
                let place = (left as usize, top as usize);
                let read = read_around(values, place, (width, height), neighbourhood.reach())?;
                let (top, inner) = (read.top as f64, read.inner);
                neighbourhood.run_from(&read.values, read.size, top, inner, 0, &mut result);
            }
        }
        let (out_type, (pixel_space, line_space)) = (self.types.1, self.spaces);
        for row in 0..height {
            // SAFETY: GDAL's buffer holds `height` rows of `width` values of its type, spaced as it says.
            unsafe {
                gdal_sys::GDALCopyWords64(
                    result[row * width..].as_ptr().cast(),
                    GDALDataType::GDT_Float64,
                    8,
                    self.out.cast::<u8>().add(row * line_space as usize).cast(),
                    out_type,
                    pixel_space,
                    width as i64,
                );
            }
        }
        Ok(())
    }
}

/// Values read around a window.
struct Read {
    values: Vec<f64>,
    size: (usize, usize),
    /// The row of the file that the first one is.
    top: usize,
    /// Where the window lies in them.
    inner: crate::raster::Window,
}

/// The values of a file around a window of `size` at `place`, with `reach` more pixels on each side where the file has them.
fn read_around(
    path: &Path,
    (left, top): (usize, usize),
    (width, height): (usize, usize),
    reach: usize,
) -> std::result::Result<Read, String> {
    let dataset = gdal::Dataset::open(path).map_err(|error| error.to_string())?;
    let (all_across, all_down) = dataset.raster_size();
    let (x, y) = (left.saturating_sub(reach), top.saturating_sub(reach));
    let read = (
        (left + width + reach).min(all_across) - x,
        (top + height + reach).min(all_down) - y,
    );
    let band = dataset.rasterband(1).map_err(|error| error.to_string())?;
    let around = band
        .read_as::<f64>((x as isize, y as isize), read, read, None)
        .map_err(|error| error.to_string())?;
    let inner = crate::raster::Window {
        x: left - x,
        y: top - y,
        width,
        height,
    };
    Ok(Read {
        values: around.data().to_vec(),
        size: read,
        top: y,
        inner,
    })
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
