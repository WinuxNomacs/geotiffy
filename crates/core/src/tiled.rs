//! A folder of rasters that lie side by side, as one raster.
//!
//! It is a virtual raster of GDAL that this program writes into a temporary folder, over files that it has checked. Those of
//! others are never opened: one of them could name any other file. Its overviews are one file for all tiles, in their folder.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::SystemTime;
use std::{fs, thread};

use gdal::raster::ColorInterpretation;
use gdal::{Dataset, DatasetOptions, GdalOpenFlags, Metadata};
use tempfile::TempDir;

use crate::compute::join_all;
use crate::convert::{check_can_be_computed, check_is_one_image};
use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result};
use crate::new_file::with_suffix;
use crate::overviews::{TemporaryOverviews, reductions};
use crate::placed::Affine;
use crate::raster::{BandInfo, Raster, RasterInfo, Window, check_block_size, open_tiled};
use crate::style::Style;

/// The overviews of all tiles of a folder.
const OVERVIEWS: &str = "geotiffy-tiles.ovr";

/// How far apart two tiles can be and still count as neighbours, as a part of their size: one may be missing between them.
const REACH: usize = 1;

/// Added to the name of the overviews for those of what hides the pixels. GDAL gives a mask of a file this name.
pub(crate) const MASK_OVERVIEWS: &str = ".msk";

/// What says which tiles the overviews are of.
const MADE_FOR: &str = "GEOTIFFY_TILES";

/// Every tile is opened once to see what it is, and named in the file that GDAL reads.
pub(crate) const MOST_TILES: usize = 20_000;

const BAND_END: &str = "</VRTRasterBand>";
const END: &str = "</VRTDataset>\n";

/// How far a pixel may lie from the grid of the others, in pixels.
const ALIGNED: f64 = 0.01;

/// Rasters that lie side by side, or over each other, and have the same pixels, bands and coordinate system: one raster.
/// Where two overlap, the later one by name is seen, and the other where that has no data. They stay as they are. Copies share
/// everything.
#[derive(Debug, Clone)]
pub struct TiledRaster(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    /// The folder that all of them lie in, or in folders of it.
    folder: PathBuf,
    /// Whether they are all that fit of that folder, and not files that were named.
    is_whole_folder: bool,
    /// Every file looked at, as it was then.
    seen: Vec<Seen>,
    tiles: Vec<PathBuf>,
    left_out: Vec<LeftOut>,
    file_size: u64,
    compression: Option<String>,
    /// Where the tiles lie in the raster that they make.
    places: Vec<Window>,
    /// Which tiles they are and where they lie, as overviews made for them say it.
    mark: String,
    /// The file for their overviews.
    overviews: PathBuf,
    /// What GDAL opens for them, without overviews.
    plain: PathBuf,
    /// The same, with the overviews in the folder of the tiles.
    levelled: PathBuf,
    /// What hides their pixels, as a band of numbers, where that is no band or value of theirs.
    mask: Option<PathBuf>,
    levels: Levels,
    /// That of the first tile, word for word.
    crs: Option<Crs>,
    _files: TempDir,
}

/// A file that does not fit the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    path: PathBuf,
    size: u64,
    changed: Option<SystemTime>,
}

/// Folders that are in use, so that opening one again does not read what every tile says.
static IN_USE: Mutex<Vec<Weak<Inner>>> = Mutex::new(Vec::new());

impl TiledRaster {
    /// The rasters in a folder, without those in folders inside it. Those that do not fit the largest number that belong
    /// together are left out.
    pub fn of_folder(folder: impl AsRef<Path>) -> Result<Self> {
        let folder = folder.as_ref();
        let opened = || {
            engine::start();
            let folder = std::path::absolute(folder).map_err(told)?;
            let seen = look(files_in(&folder)?)?;
            let mut known = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
            known.retain(|inner| inner.strong_count() > 0);
            let is_same = |inner: &Arc<Inner>| {
                inner.is_whole_folder && inner.folder == folder && inner.seen == seen
            };
            if let Some(inner) = known.iter().filter_map(Weak::upgrade).find(is_same) {
                return Ok(TiledRaster(inner));
            }
            drop(known);
            let inner = Arc::new(make(folder, true, seen)?);
            let mut known = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
            known.push(Arc::downgrade(&inner));
            Ok(TiledRaster(inner))
        };
        opened().map_err(|error: Error| {
            error.context(format_args!("cannot open the folder {}", folder.display()))
        })
    }

    /// These files, as those of a folder. Any that cannot be read is left out, as one that is gone.
    pub fn of_files(files: &[PathBuf]) -> Result<Self> {
        engine::start();
        let mut files: Vec<PathBuf> = (files.iter())
            .map(|file| std::path::absolute(file).map_err(told))
            .collect::<Result<_>>()?;
        files.sort();
        files.dedup();
        let parent = files.first().and_then(|file| file.parent());
        let Some(folder) = parent.and_then(|parent| {
            (parent.ancestors()).find(|folder| files.iter().all(|file| file.starts_with(folder)))
        }) else {
            return Err(Error::new("the files lie on different disks"));
        };
        let folder = folder.to_owned();
        Ok(TiledRaster(Arc::new(make(folder, false, look(files)?)?)))
    }

    /// The folder that the tiles lie in.
    pub fn folder(&self) -> &Path {
        &self.0.folder
    }

    /// Whether they are all that fit of that folder, and not files that were named.
    pub fn is_whole_folder(&self) -> bool {
        self.0.is_whole_folder
    }

    /// The files it is made of, by name.
    pub fn tiles(&self) -> &[PathBuf] {
        &self.0.tiles
    }

    /// The files that do not fit, and why.
    pub fn left_out(&self) -> &[LeftOut] {
        &self.0.left_out
    }

    /// Tells which tiles they are and where they lie, short. The same for the same ones, whichever way they were named.
    pub fn mark(&self) -> &str {
        &self.0.mark
    }

    /// Where its style is kept: beside the folder, as that of a file is beside the file. Some of the tiles of a folder have
    /// no such place.
    pub fn style_file(&self) -> Result<PathBuf> {
        match self.is_whole_folder() {
            true => Ok(Style::beside(self.folder())),
            false => Err(Error::new(
                "a style cannot be kept beside some of the tiles of a folder",
            )),
        }
    }

    /// Whether they are parts of one map: next to each other, or over each other at their edges, and not several maps of the same
    /// place.
    pub fn lie_side_by_side(&self) -> bool {
        let places = &self.0.places;
        let middle_in = |one: &Window, other: &Window| {
            let (x, y) = (one.x + one.width / 2, one.y + one.height / 2);
            (other.x..other.x + other.width).contains(&x)
                && (other.y..other.y + other.height).contains(&y)
        };
        // Grown by its own size to every side, twice from the middle.
        let near = |one: &Window, other: &Window| {
            let is_near = |at: usize, length: usize, other_at: usize, other_length: usize| {
                let reach = REACH * length.max(other_length);
                at <= other_at + other_length + reach && other_at <= at + length + reach
            };
            is_near(one.x, one.width, other.x, other.width)
                && is_near(one.y, one.height, other.y, other.height)
        };
        places.len() > 1
            && places.iter().enumerate().all(|(index, one)| {
                let others = || {
                    let others = places.iter().enumerate();
                    others.filter(move |(other, _)| *other != index)
                };
                others().all(|(_, other)| !middle_in(one, other))
                    && others().any(|(_, other)| near(one, other))
            })
    }

    /// Each thread that reads it opens it for itself. Its [`RasterInfo::path`] is the folder.
    pub fn open(&self) -> Result<Raster> {
        let path = match self.has_overviews() {
            true => &self.0.levelled,
            false => &self.0.plain,
        };
        self.open_at(path)
    }

    /// Opens it together with overviews that could not be kept in the folder.
    pub fn open_with(&self, overviews: &TemporaryOverviews) -> Result<Raster> {
        self.open_at(&overviews.tie)
    }

    pub(crate) fn open_at(&self, path: &Path) -> Result<Raster> {
        open_tiled(path, self).map_err(|error| {
            let folder = self.folder().display();
            error.context(format_args!("cannot open the tiles in {folder}"))
        })
    }

    pub(crate) fn file_size(&self) -> u64 {
        self.0.file_size
    }

    /// What a virtual raster does not say, or not whole.
    pub(crate) fn complete(&self, info: &mut RasterInfo) {
        info.compression.clone_from(&self.0.compression);
        info.crs.clone_from(&self.0.crs);
    }

    /// What GDAL opens for it, without overviews.
    pub(crate) fn plain(&self) -> &Path {
        &self.0.plain
    }

    /// What hides its pixels as a raster of its own, which needs overviews too. They belong into a file with
    /// [`MASK_OVERVIEWS`] added to the name of the others.
    pub(crate) fn mask(&self) -> Option<&Path> {
        self.0.mask.as_deref()
    }

    /// Writes what GDAL opens for it with these overviews, into a folder.
    pub(crate) fn with_levels(&self, overviews: &Path, folder: &Path) -> Result<PathBuf> {
        let plain = fs::read_to_string(&self.0.plain).map_err(written)?;
        self.0.levels.write(&plain, overviews, folder)
    }

    pub(crate) fn overviews(&self) -> PathBuf {
        self.0.overviews.clone()
    }

    /// Whether the overviews in the folder are those of these tiles.
    fn has_overviews(&self) -> bool {
        let path = self.overviews();
        // GDAL reports a file that is not there as an error.
        path.is_file()
            && (self.0.mask.is_none() || with_suffix(&path, MASK_OVERVIEWS).is_file())
            && is_made_for(&path, &self.0.mark)
    }

    /// Whether one of the tiles is newer than this.
    pub(crate) fn is_newer_than(&self, time: SystemTime) -> bool {
        let changed = |tile: &PathBuf| fs::metadata(tile).and_then(|about| about.modified());
        (self.0.tiles.iter()).any(|tile| changed(tile).is_ok_and(|changed| changed > time))
    }

    /// Makes a file of overviews say which tiles it is of.
    pub(crate) fn sign(&self, overviews: &Path) -> Result<()> {
        let mut file = open_overviews(overviews, GdalOpenFlags::GDAL_OF_UPDATE)?;
        file.set_metadata_item(MADE_FOR, &self.0.mark, "")?;
        Ok(file.close()?)
    }
}

fn is_made_for(overviews: &Path, mark: &str) -> bool {
    open_overviews(overviews, GdalOpenFlags::GDAL_OF_READONLY)
        .is_ok_and(|file| file.metadata_item(MADE_FOR, "").as_deref() == Some(mark))
}

fn open_overviews(path: &Path, access: GdalOpenFlags) -> Result<Dataset> {
    let options = DatasetOptions {
        open_flags: access | GdalOpenFlags::GDAL_OF_RASTER,
        allowed_drivers: Some(&["GTiff"]),
        ..Default::default()
    };
    Ok(Dataset::open_ex(path, options)?)
}

fn told(error: std::io::Error) -> Error {
    Error::new(error.to_string())
}

/// The files of a folder whose names are those of rasters, sorted.
fn files_in(folder: &Path) -> Result<Vec<PathBuf>> {
    // These hold several, or are tiles themselves.
    let endings: Vec<&str> = Raster::endings()
        .filter(|ending| *ending != "mbtiles")
        .collect();
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(told)? {
        let path = entry.map_err(told)?.path();
        let is_raster = (path.extension())
            .and_then(|ending| ending.to_str())
            .is_some_and(|ending| {
                endings
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(ending))
            });
        if is_raster && path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn look(files: Vec<PathBuf>) -> Result<Vec<Seen>> {
    if files.len() > MOST_TILES {
        return Err(Error::new(format!(
            "it holds {} rasters, and at most {MOST_TILES} can be one",
            files.len()
        )));
    }
    Ok((files.into_iter())
        .map(|path| {
            let about = fs::metadata(&path).ok();
            Seen {
                size: about.as_ref().map_or(0, fs::Metadata::len),
                changed: about.and_then(|about| about.modified().ok()),
                path,
            }
        })
        .collect())
}

/// What one tile says about itself.
struct Tile {
    path: PathBuf,
    /// What GDAL opens for it.
    name: String,
    info: RasterInfo,
    transform: [f64; 6],
    srs: String,
    roles: Vec<ColorInterpretation>,
    /// The bands that are not its opacity.
    colours: Vec<usize>,
    hides: Hides,
}

/// How a tile says that a pixel holds no data.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hides {
    Nothing,
    Value(f64),
    Opacity(usize),
    /// In any other way, which GDAL makes a mask of.
    Otherwise,
}

impl Tile {
    fn of(path: &Path) -> Result<Self> {
        let raster = Raster::open(path)?;
        check_is_one_image(&raster)?;
        check_can_be_computed(&raster)?;
        let info = raster.info().clone();
        for band in &info.bands {
            check_block_size(band.block_size)?;
        }
        if info.layer.is_some() {
            return Err(Error::new("it is a file that can hold several"));
        }
        let Some(transform) = raster.transform() else {
            return Err(Error::new("it does not say where it lies"));
        };
        let name = raster.dataset().description()?;
        if name.is_empty() {
            return Err(Error::new("it cannot be read as a part of another"));
        }
        let colours = raster.colours();
        let missing = info.bands.first().and_then(|band| band.nodata);
        let is_same = |band: &BandInfo| match (band.nodata, missing) {
            (Some(one), Some(other)) => one == other || one.is_nan() && other.is_nan(),
            (one, other) => one.is_none() && other.is_none(),
        };
        let hides = match (info.has_mask, raster.hiding_band(), missing) {
            (false, None, None) if info.bands.iter().all(is_same) => Hides::Nothing,
            (false, None, Some(value)) if info.bands.iter().all(is_same) => Hides::Value(value),
            (false, Some(band), None) if info.bands.iter().all(is_same) => Hides::Opacity(band),
            _ => Hides::Otherwise,
        };
        Ok(Tile {
            path: path.to_owned(),
            name,
            transform,
            // As text of an older kind it would lose what its heights count from.
            srs: match &info.crs {
                Some(crs) => crs.definition()?.to_owned(),
                None => String::new(),
            },
            roles: (1..=info.bands.len())
                .map(|band| Ok(raster.band(band)?.color_interpretation()))
                .collect::<Result<_>>()?,
            colours,
            hides,
            info,
        })
    }

    /// Where its first pixel lies on the pixels of another, if on whole ones.
    fn place_on(&self, first: &Tile) -> Option<(i64, i64)> {
        let to_pixels = Affine(first.transform).inverse()?;
        let place = |corner: (f64, f64)| to_pixels.apply(Affine(self.transform).apply(corner));
        let (width, height) = (self.info.width as f64, self.info.height as f64);
        let (column, row) = place((0.0, 0.0));
        let start = (column.round(), row.round());
        let is_there = |corner: (f64, f64)| {
            let (column, row) = place(corner);
            (column - corner.0 - start.0).abs() <= ALIGNED
                && (row - corner.1 - start.1).abs() <= ALIGNED
        };
        let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)];
        let is_near = start.0.abs() < f64::from(i32::MAX) && start.1.abs() < f64::from(i32::MAX);
        (is_near && corners.into_iter().all(is_there)).then_some((start.0 as i64, start.1 as i64))
    }

    /// Why it does not go together with this one.
    fn differs(&self, first: &Tile) -> Option<String> {
        let is_same = match (&self.info.crs, &first.info.crs) {
            (Some(own), Some(other)) => own.is_same(other),
            (own, other) => own.is_none() && other.is_none(),
        };
        if !is_same {
            let name = |tile: &Tile| match &tile.info.crs {
                Some(crs) => crs.text(true),
                None => "none".to_owned(),
            };
            return Some(format!(
                "its coordinate system is {}, and that of the others {}",
                name(self),
                name(first)
            ));
        }
        if self.colours.len() != first.colours.len() {
            return Some(format!(
                "it has {} bands, and the others {}",
                self.colours.len(),
                first.colours.len()
            ));
        }
        for (&own, &other) in self.colours.iter().zip(&first.colours) {
            let (own, other) = (&self.info.bands[own - 1], &first.info.bands[other - 1]);
            if own.data_type != other.data_type {
                return Some(format!(
                    "its numbers are {}, and those of the others {}",
                    own.data_type, other.data_type
                ));
            }
            if own.palette != other.palette {
                return Some("it has other colours for its values than the others".into());
            }
            if (own.conversion, &own.unit) != (other.conversion, &other.unit) {
                return Some(
                    "the meaning of its values differs from the others: it has another scale, offset or unit"
                        .into(),
                );
            }
        }
        if self.place_on(first).is_none() {
            let size = |tile: &Tile| {
                let [_, a, b, _, c, d] = tile.transform;
                (a.hypot(c), b.hypot(d))
            };
            let (own, others) = (size(self), size(first));
            // Over the whole tile it must not come to more than what is allowed.
            let least = ALIGNED / self.info.width.max(self.info.height) as f64;
            let is_same =
                (own.0 / others.0 - 1.0).abs() <= least && (own.1 / others.1 - 1.0).abs() <= least;
            return Some(match is_same {
                true => "its pixels do not lie on those of the others, but between them".into(),
                false => format!(
                    "its pixels are {} x {}, and those of the others {} x {}",
                    own.0, own.1, others.0, others.1
                ),
            });
        }
        None
    }
}

/// Reads what each file says about itself, a few at the same time.
fn read(seen: &[Seen]) -> Vec<Result<Tile>> {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, |count| count.get().min(8));
    let mut read: Vec<(usize, Result<Tile>)> = thread::scope(|scope| {
        let threads = (0..threads.min(seen.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut own = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(file) = seen.get(index) else {
                            return own;
                        };
                        own.push((index, Tile::of(&file.path)));
                    }
                })
            })
            .collect();
        join_all(threads).into_iter().flatten().collect()
    });
    read.sort_by_key(|(index, _)| *index);
    read.into_iter().map(|(_, tile)| tile).collect()
}

fn make(folder: PathBuf, is_whole_folder: bool, seen: Vec<Seen>) -> Result<Inner> {
    if seen.is_empty() {
        return Err(Error::new("there is no raster in it"));
    }
    let mut left_out = Vec::new();
    let mut groups: Vec<Vec<Tile>> = Vec::new();
    for (file, tile) in seen.iter().zip(read(&seen)) {
        match tile {
            Ok(tile) => match groups.iter_mut().find(|it| tile.differs(&it[0]).is_none()) {
                Some(group) => group.push(tile),
                None => groups.push(vec![tile]),
            },
            Err(error) => left_out.push(LeftOut {
                path: file.path.clone(),
                reason: error.to_string(),
            }),
        }
    }
    // The first of the largest ones.
    let largest = groups.iter().map(Vec::len).max().unwrap_or(0);
    let Some(chosen) = groups.iter().position(|group| group.len() == largest) else {
        let why = left_out.first().map(|file| {
            let name = file.path.file_name().unwrap_or_default();
            format!(": {}: {}", name.display(), file.reason)
        });
        return Err(Error::new(format!(
            "none of its {} rasters can be opened{}",
            seen.len(),
            why.unwrap_or_default()
        )));
    };
    let tiles = groups.swap_remove(chosen);
    for other in groups.into_iter().flatten() {
        let reason = other.differs(&tiles[0]).unwrap_or_default();
        left_out.push(LeftOut {
            path: other.path,
            reason,
        });
    }
    left_out.sort_by(|one, other| one.path.cmp(&other.path));

    let laid = Laid::out(&tiles)?;
    let files = tempfile::Builder::new()
        .prefix("geotiffy-tiles-")
        .tempdir()
        .map_err(written)?;
    let plain = files.path().join("tiles.vrt");
    let text = laid.text(&tiles);
    fs::write(&plain, &text).map_err(written)?;
    let levels = laid.levels(&tiles[0]);
    let mark = laid.mark(&tiles, &folder);
    // Tiles that were named have a file of their own, so that it takes the place of that of no others in the folder.
    let mut overviews = folder.join(OVERVIEWS);
    if !is_whole_folder && !(overviews.is_file() && is_made_for(&overviews, &mark)) {
        overviews =
            folder.join(OVERVIEWS.replace(".ovr", &format!("-{}.ovr", mark.replace(' ', "-"))));
    }
    let levelled = levels.write(&text, &overviews, files.path())?;
    let mask = match laid.hides {
        Hides::Otherwise => {
            let path = files.path().join("mask.vrt");
            fs::write(&path, laid.mask_text(&tiles)).map_err(written)?;
            Some(path)
        }
        _ => None,
    };

    let compression = tiles[0].info.compression.clone();
    let is_same = |tile: &Tile| tile.info.compression == compression;
    Ok(Inner {
        file_size: tiles.iter().map(|tile| tile.info.file_size).sum(),
        compression: compression.clone().filter(|_| tiles.iter().all(is_same)),
        mark,
        overviews,
        places: laid.places,
        crs: tiles[0].info.crs.clone(),
        tiles: tiles.into_iter().map(|tile| tile.path).collect(),
        folder,
        is_whole_folder,
        seen,
        left_out,
        plain,
        levelled,
        mask,
        levels,
        _files: files,
    })
}

fn written(error: std::io::Error) -> Error {
    Error::new(format!("cannot write temporary files: {error}"))
}

fn text_of(path: &Path) -> Result<String> {
    (path.to_str().map(str::to_owned))
        .ok_or_else(|| Error::new("the name of its folder cannot be written as text"))
}

/// Where the tiles lie in the raster that they make.
struct Laid {
    size: (usize, usize),
    transform: [f64; 6],
    places: Vec<Window>,
    overlaps: bool,
    hides: Hides,
}

impl Laid {
    fn out(tiles: &[Tile]) -> Result<Self> {
        let first = &tiles[0];
        let places: Vec<(i64, i64)> = (tiles.iter())
            .map(|tile| tile.place_on(first).unwrap_or_default())
            .collect();
        let ends = tiles.iter().zip(&places).map(|(tile, place)| {
            (
                place.0 + tile.info.width as i64,
                place.1 + tile.info.height as i64,
            )
        });
        let left = places.iter().map(|place| place.0).min().unwrap_or(0);
        let top = places.iter().map(|place| place.1).min().unwrap_or(0);
        let (right, bottom) = ends.fold((left, top), |most, end| {
            (most.0.max(end.0), most.1.max(end.1))
        });
        let side = |length: i64| {
            i32::try_from(length)
                .map(|length| length as usize)
                .map_err(|_| Error::new("its rasters lie too far apart to be one"))
        };
        let size = (side(right - left)?, side(bottom - top)?);
        let corner = Affine(first.transform).apply((left as f64, top as f64));
        let [_, a, b, _, c, d] = first.transform;
        let places: Vec<Window> = (tiles.iter().zip(places))
            .map(|(tile, (column, row))| Window {
                x: (column - left) as usize,
                y: (row - top) as usize,
                width: tile.info.width,
                height: tile.info.height,
            })
            .collect();
        let overlaps = overlap(&places);
        let covered: usize = (places.iter())
            .map(|place| place.width.saturating_mul(place.height))
            .fold(0, usize::saturating_add);
        let is_covered = !overlaps && covered == size.0 * size.1;
        let same = |hides: Hides| match (hides, first.hides) {
            (Hides::Value(one), Hides::Value(other)) => {
                one == other || one.is_nan() && other.is_nan()
            }
            (one, other) => one == other,
        };
        let is_real = first.info.bands[0].data_type.starts_with("Float");
        let hides = match first.hides {
            _ if !tiles.iter().all(|tile| same(tile.hides)) => Hides::Otherwise,
            Hides::Nothing if is_covered => Hides::Nothing,
            Hides::Nothing if is_real => Hides::Value(f64::NAN),
            Hides::Nothing => Hides::Otherwise,
            hides => hides,
        };
        Ok(Laid {
            size,
            transform: [corner.0, a, b, corner.1, c, d],
            places,
            overlaps,
            hides,
        })
    }

    /// Which tiles they are and where they lie, short.
    fn mark(&self, tiles: &[Tile], folder: &Path) -> String {
        // FNV-1a, which stays the same from one version of the program to the next.
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut take = |text: &str| {
            for byte in text.bytes().chain([0]) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        };
        for (tile, place) in tiles.iter().zip(&self.places) {
            let name = tile.path.strip_prefix(folder).unwrap_or(&tile.path);
            take(&name.to_string_lossy());
            take(&format!("{place:?} {}", tile.info.file_size));
        }
        format!("{} {hash:016x}", tiles.len())
    }

    /// The virtual raster over the tiles.
    fn text(&self, tiles: &[Tile]) -> String {
        let first = &tiles[0];
        let mut text = self.start(first);
        for index in 0..first.colours.len() {
            let about = self.about(first, first.colours[index]);
            let hides = match self.hides {
                Hides::Nothing => String::new(),
                Hides::Value(value) => format!("<NODATA>{value}</NODATA>"),
                Hides::Opacity(_) | Hides::Otherwise => "<UseMaskBand>true</UseMaskBand>".into(),
            };
            let band = |tile: &Tile| tile.colours[index].to_string();
            self.add_band(&mut text, tiles, &about, &hides, band);
        }
        match self.hides {
            Hides::Opacity(number) => {
                let about = self.about(first, number);
                let band = |_: &Tile| number.to_string();
                self.add_band(&mut text, tiles, &about, "<NODATA>0</NODATA>", band);
            }
            Hides::Otherwise => {
                text.push_str("<MaskBand>");
                self.add_mask(&mut text, tiles);
                text.push_str("</MaskBand>\n");
            }
            _ => {}
        }
        text.push_str(END);
        text
    }

    /// What hides pixels, as the only band.
    fn mask_text(&self, tiles: &[Tile]) -> String {
        let mut text = self.start(&tiles[0]);
        self.add_mask(&mut text, tiles);
        text.push_str(END);
        text
    }

    fn add_mask(&self, text: &mut String, tiles: &[Tile]) {
        let about = ("Byte".to_owned(), String::new());
        let band = |_: &Tile| "mask,1".to_owned();
        self.add_band(text, tiles, &about, "<NODATA>0</NODATA>", band);
    }

    fn levels(&self, first: &Tile) -> Levels {
        let hiding = match self.hides {
            Hides::Opacity(number) => Some(number),
            _ => None,
        };
        let mut bands: Vec<(String, String)> = (first.colours.iter().copied().chain(hiding))
            .map(|number| self.about(first, number))
            .collect();
        let has_mask = self.hides == Hides::Otherwise;
        if has_mask {
            bands.push(("Byte".to_owned(), String::new()));
        }
        Levels {
            size: self.size,
            bands,
            has_mask,
        }
    }

    /// The size and the place.
    fn start(&self, first: &Tile) -> String {
        let [x, a, b, y, c, d] = self.transform;
        let mut text = format!(
            "<VRTDataset rasterXSize=\"{}\" rasterYSize=\"{}\">\n",
            self.size.0, self.size.1
        );
        if !first.srs.is_empty() {
            add(
                &mut text,
                format_args!("<SRS>{}</SRS>\n", escaped(&first.srs)),
            );
        }
        add(
            &mut text,
            format_args!("<GeoTransform>{x:e}, {a:e}, {b:e}, {y:e}, {c:e}, {d:e}</GeoTransform>\n"),
        );
        text
    }

    /// The kind of number of a band, and what the first tile says about it.
    fn about(&self, first: &Tile, number: usize) -> (String, String) {
        let info = &first.info.bands[number - 1];
        let mut about = String::new();
        if let Some(name) = &info.name {
            add(
                &mut about,
                format_args!("<Description>{}</Description>", escaped(name)),
            );
        }
        if let Some(wavelength) = info.wavelength {
            add(
                &mut about,
                format_args!(
                    "<Metadata domain=\"IMAGERY\"><MDI key=\"CENTRAL_WAVELENGTH_UM\">{wavelength}</MDI></Metadata>"
                ),
            );
        }
        if let Some(unit) = &info.unit {
            add(
                &mut about,
                format_args!("<UnitType>{}</UnitType>", escaped(unit)),
            );
        }
        if info.conversion != (1.0, 0.0) {
            let (scale, offset) = info.conversion;
            add(
                &mut about,
                format_args!("<Offset>{offset:e}</Offset><Scale>{scale:e}</Scale>"),
            );
        }
        if let Hides::Value(value) = self.hides {
            add(
                &mut about,
                format_args!("<NoDataValue>{value}</NoDataValue>"),
            );
        }
        let role = &first.roles[number - 1];
        add(
            &mut about,
            format_args!("<ColorInterp>{}</ColorInterp>", role.name()),
        );
        if let Some(palette) = &info.palette {
            about.push_str("<ColorTable>");
            for [red, green, blue, opacity] in palette.iter() {
                add(
                    &mut about,
                    format_args!(
                        "<Entry c1=\"{red}\" c2=\"{green}\" c3=\"{blue}\" c4=\"{opacity}\"/>"
                    ),
                );
            }
            about.push_str("</ColorTable>");
        }
        (info.data_type.clone(), about)
    }

    /// `hides` says which pixels of a tile let the one below show, where some overlap.
    fn add_band(
        &self,
        text: &mut String,
        tiles: &[Tile],
        (data_type, about): &(String, String),
        hides: &str,
        band: impl Fn(&Tile) -> String,
    ) {
        add(
            text,
            format_args!("<VRTRasterBand dataType=\"{data_type}\">{about}\n"),
        );
        // Only the complex kind looks at each pixel.
        let kind = match self.overlaps && !hides.is_empty() {
            true => "ComplexSource",
            false => "SimpleSource",
        };
        let hides = match kind {
            "ComplexSource" => hides,
            _ => "",
        };
        for (tile, place) in tiles.iter().zip(&self.places) {
            let own = &tile.info.bands[0];
            add(
                text,
                format_args!(
                    "<{kind}><SourceFilename relativeToVRT=\"0\">{}</SourceFilename><SourceBand>{}</SourceBand>\
                     <SourceProperties RasterXSize=\"{w}\" RasterYSize=\"{h}\" DataType=\"{data_type}\" \
                     BlockXSize=\"{}\" BlockYSize=\"{}\"/>\
                     <SrcRect xOff=\"0\" yOff=\"0\" xSize=\"{w}\" ySize=\"{h}\"/>\
                     <DstRect xOff=\"{}\" yOff=\"{}\" xSize=\"{w}\" ySize=\"{h}\"/>{hides}</{kind}>\n",
                    escaped(&tile.name),
                    band(tile),
                    own.block_size.0,
                    own.block_size.1,
                    place.x,
                    place.y,
                    w = place.width,
                    h = place.height,
                ),
            );
        }
        text.push_str(BAND_END);
        text.push('\n');
    }
}

/// The overviews as GDAL reads them. A virtual raster names each one of its own, since GDAL as it is built here takes no name of
/// a file with overviews from another file.
#[derive(Debug)]
struct Levels {
    /// Of the raster itself.
    size: (usize, usize),
    /// The kind of number of each band, and what is said about it. The last one is the mask, when there is one.
    bands: Vec<(String, String)>,
    has_mask: bool,
}

impl Levels {
    /// Writes the levels, and the raster that has them. `plain` is the raster without.
    fn write(&self, plain: &str, overviews: &Path, folder: &Path) -> Result<PathBuf> {
        let mut levels = Vec::new();
        for (level, reduction) in reductions(self.size).into_iter().enumerate() {
            let path = folder.join(format!("level-{}.vrt", level + 1));
            let text = self.level(level, reduction as usize, overviews)?;
            fs::write(&path, text).map_err(written)?;
            levels.push(escaped(&text_of(&path)?));
        }
        let mut parts = plain.split(BAND_END);
        let mut text = parts.next().unwrap_or_default().to_owned();
        for (index, part) in parts.enumerate() {
            for level in &levels {
                add(
                    &mut text,
                    format_args!(
                        "<Overview><SourceFilename relativeToVRT=\"0\">{level}</SourceFilename>\
                         <SourceBand>{}</SourceBand></Overview>\n",
                        index + 1
                    ),
                );
            }
            text.push_str(BAND_END);
            text.push_str(part);
        }
        let path = folder.join("tiles-with-overviews.vrt");
        fs::write(&path, text).map_err(written)?;
        Ok(path)
    }

    /// The first one is the image of the file with the overviews, and the others are its own overviews.
    fn level(&self, level: usize, reduction: usize, overviews: &Path) -> Result<String> {
        let (width, height) = (
            self.size.0.div_ceil(reduction),
            self.size.1.div_ceil(reduction),
        );
        let options = match level {
            0 => String::new(),
            _ => format!(
                "<OpenOptions><OOI key=\"OVERVIEW_LEVEL\">{}only</OOI></OpenOptions>",
                level - 1
            ),
        };
        let mut text = format!("<VRTDataset rasterXSize=\"{width}\" rasterYSize=\"{height}\">\n");
        for (index, (data_type, about)) in self.bands.iter().enumerate() {
            let is_mask = self.has_mask && index + 1 == self.bands.len();
            let (file, band) = match is_mask {
                true => (with_suffix(overviews, MASK_OVERVIEWS), 1),
                false => (overviews.to_owned(), index + 1),
            };
            add(
                &mut text,
                format_args!(
                    "<VRTRasterBand dataType=\"{data_type}\" band=\"{}\">{about}\
                     <SimpleSource><SourceFilename relativeToVRT=\"0\">{}</SourceFilename>{options}\
                     <SourceBand>{band}</SourceBand>\
                     <SrcRect xOff=\"0\" yOff=\"0\" xSize=\"{width}\" ySize=\"{height}\"/>\
                     <DstRect xOff=\"0\" yOff=\"0\" xSize=\"{width}\" ySize=\"{height}\"/>\
                     </SimpleSource>{BAND_END}\n",
                    index + 1,
                    escaped(&text_of(&file)?)
                ),
            );
        }
        text.push_str(END);
        Ok(text)
    }
}

/// Whether any two lie over each other.
fn overlap(places: &[Window]) -> bool {
    let mut sorted: Vec<&Window> = places.iter().collect();
    sorted.sort_unstable_by_key(|place| (place.x, place.y));
    sorted.iter().enumerate().any(|(index, one)| {
        (sorted[index + 1..].iter())
            .take_while(|other| other.x < one.x + one.width)
            .any(|other| one.overlap(**other).is_some())
    })
}

fn add(text: &mut String, more: std::fmt::Arguments) {
    text.write_fmt(more).expect("writing to memory succeeds");
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
