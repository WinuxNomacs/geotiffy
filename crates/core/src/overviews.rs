use std::ffi::{CStr, c_int};
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::ptr;
use std::thread;

use gdal::cpl::CslStringList;
use gdal::{Dataset, DatasetOptions, DriverManager, GdalOpenFlags};
use tempfile::TempDir;

use crate::convert::{Predictor, predictor};
use crate::engine::{self, Setting};
use crate::error::{Error, Result};
use crate::job::{OnProgress, Watcher, watch};
use crate::new_file::{NewFile, with_suffix};
use crate::raster::Raster;
use crate::tiled::MASK_OVERVIEWS;

/// From this many pixels on, showing a whole raster without overviews takes a second or more.
const MANY_PIXELS: usize = 50_000_000;

/// The longer side of the smallest overview.
const SMALLEST: usize = 256;

/// Overviews may grow to the size of the file itself, and for small files to this.
const ALWAYS_ALLOWED: u64 = 64 * 1024 * 1024;

/// No compression makes pixels this many times smaller, so a file that claims more is empty or made to fill the disk.
const MOST_COMPRESSED: u64 = 10_000;

/// Overviews that have been built, but are not in use yet.
pub struct NewOverviews(Place);

enum Place {
    Beside(NewFile),
    Temporary(TemporaryOverviews),
}

/// Overviews in the system's folder for temporary files. They are deleted when this is dropped, which needs every
/// [`Raster`] that uses them to be closed.
#[derive(Debug)]
pub struct TemporaryOverviews {
    /// Holds the overviews, and a small file that ties them to the raster.
    _folder: TempDir,
    pub(crate) tie: PathBuf,
    /// Why they could not be kept beside the raster.
    pub reason: Error,
}

impl NewOverviews {
    /// Gives overviews their place beside the raster. `None` means that they are there, and every [`Raster`] opened from
    /// now on uses them. Those that replace others need every open [`Raster`] of the file to be closed first.
    pub fn install(self) -> Result<Option<TemporaryOverviews>> {
        match self.0 {
            Place::Beside(new) => new
                .finish()
                .map(|()| None)
                .map_err(|error| error.context("cannot keep the overviews")),
            Place::Temporary(overviews) => Ok(Some(overviews)),
        }
    }
}

impl Raster {
    /// Whether the raster is so large that showing all of it needs overviews, and it has none.
    pub fn needs_overviews(&self) -> bool {
        let info = self.info();
        // Those of a GeoPackage are in it, or it has none: nothing is written beside it.
        info.layer.is_none()
            && info.width.saturating_mul(info.height) >= MANY_PIXELS
            && info.bands.iter().any(|band| band.overviews == 0)
    }

    /// Whether the overviews beside the file are older than the file, so that they may show what it held before.
    pub fn has_old_overviews(&self) -> bool {
        let changed = |path: &Path| fs::metadata(path).and_then(|about| about.modified()).ok();
        let path = &self.info().path;
        if let Some(tiled) = self.tiled() {
            // Those of other tiles are not used at all.
            return !self.needs_overviews()
                && changed(&tiled.overviews()).is_some_and(|time| tiled.is_newer_than(time));
        }
        match (changed(&with_suffix(path, ".ovr")), changed(path)) {
            // Those of a GeoPackage are inside it.
            _ if self.info().layer.is_some() => false,
            (Some(overviews), Some(file)) => overviews < file,
            _ => false,
        }
    }

    /// Builds overviews in a file beside this one, with `.ovr` added to its name, which other programs use as well. When
    /// that folder cannot be written, they go to a temporary one. The raster itself is only read.
    ///
    /// `replace` allows replacing overviews that are beside the file already.
    pub fn build_overviews(&self, replace: bool, on_progress: OnProgress) -> Result<NewOverviews> {
        let info = self.info();
        if info.layer.is_some() {
            return Err(Error::new(match info.format {
                "GeoPackage" => {
                    "a GeoPackage is only read, and its overviews are inside it: convert the raster to a GeoTIFF \
                                 file to build some"
                }
                _ => {
                    "a picture of a KML or KMZ is only read: convert it to a GeoTIFF file to build overviews"
                }
            }));
        }
        let pixel_bytes: u64 = (1..=info.bands.len())
            .map(|number| Ok(u64::from(self.band(number)?.band_type().bits()) / 8))
            .sum::<Result<u64>>()?;
        let claimed = (info.width as u64)
            .saturating_mul(info.height as u64)
            .saturating_mul(pixel_bytes);
        if claimed / info.file_size.max(1) > MOST_COMPRESSED {
            return Err(Error::new(
                "the file is almost empty: it claims far more pixels than it holds",
            ));
        }

        let most = info.file_size.max(ALWAYS_ALLOWED);
        let place = match self.tiled() {
            Some(tiled) => tiled.overviews(),
            None => with_suffix(&info.path, ".ovr"),
        };
        // Those of tiles that have changed since are of no use to anyone.
        let replace = replace || self.tiled().is_some() && self.info().bands[0].overviews == 0;
        let sources: &[&Path] = match self.tiled() {
            Some(_) => &[],
            None => &[&info.path],
        };
        let beside = NewFile::create(&place, sources, replace);
        let reason = match beside {
            Ok(new) => {
                // Overviews are named after what they belong to, so the tie takes the name of the raster.
                let tie = new.path().with_extension("");
                match self.build(&tie, most, on_progress) {
                    Ok(()) => {
                        if let Some(tiled) = self.tiled() {
                            tiled.sign(new.path())?;
                        }
                        return Ok(NewOverviews(Place::Beside(new)));
                    }
                    // Another disk may have room.
                    Err(Failure::Writing(reason)) => reason,
                    Err(Failure::Other(error)) => return Err(error),
                }
            }
            Err(reason) => reason,
        };
        if place.exists() && !replace {
            return Err(reason.context("cannot keep the overviews"));
        }
        let folder = tempfile::Builder::new()
            .prefix("geotiffy-overviews-")
            .tempdir()
            .map_err(|error| Error::new(format!("cannot write temporary files: {error}")))?;
        let tie = folder.path().join("raster");
        match self.build(&tie, most, on_progress) {
            Ok(()) => {
                let tie = match self.tiled() {
                    Some(tiled) => tiled.with_levels(&with_suffix(&tie, ".ovr"), folder.path())?,
                    None => tie,
                };
                Ok(NewOverviews(Place::Temporary(TemporaryOverviews {
                    _folder: folder,
                    tie,
                    reason,
                })))
            }
            Err(Failure::Writing(error) | Failure::Other(error)) => Err(error),
        }
    }

    /// Writes a small file at `tie` that stands for this raster, and its overviews beside that. GDAL writes overviews
    /// only into a file or beside it under a fixed name, and this keeps both away from the raster itself.
    ///
    /// `most` is the size in bytes that they may not exceed.
    fn build(
        &self,
        tie: &Path,
        most: u64,
        on_progress: OnProgress,
    ) -> std::result::Result<(), Failure> {
        // Before the raster is opened through the tie, which is when GDAL decides how many threads decode it.
        let _threads = leave_one_processor();
        // Between two classes lies no meaning, and GDAL cannot average complex numbers of every kind.
        let info = self.info();
        let has_classes = (1..=info.bands.len()).any(|number| {
            self.band(number)
                .is_ok_and(|band| band.color_table().is_some())
        });
        let method = if has_classes
            || self.seems_classified()
            || info.bands.iter().any(|band| band.is_complex())
        {
            c"NEAREST"
        } else {
            c"AVERAGE"
        };
        let options = self.overview_options()?;
        let mut done = 0.0;
        let mask = self.tiled().and_then(|tiled| tiled.mask());
        if let Some(mask) = mask {
            /// Of the work, since it is one band that is hardly ever read from the tiles' pixels.
            const SHARE: f64 = 0.2;
            let tie_of_mask = with_suffix(tie, ".mask");
            copy_of(mask, &tie_of_mask)?;
            let mut options = CslStringList::new();
            options
                .set_name_value("BIGTIFF", "IF_SAFER")
                .map_err(Error::from)?;
            options
                .set_name_value("COMPRESS", "DEFLATE")
                .map_err(Error::from)?;
            let mut part = |of_part: f64| on_progress(of_part * SHARE);
            self.regenerate(&tie_of_mask, method, &options, most, &mut part)?;
            let overviews = with_suffix(&with_suffix(tie, ".ovr"), MASK_OVERVIEWS);
            fs::rename(with_suffix(&tie_of_mask, ".ovr"), overviews)
                .and_then(|()| fs::remove_file(&tie_of_mask))
                .map_err(|error| Failure::Writing(Error::new(error.to_string())))?;
            done = SHARE;
        }
        match self.tiled() {
            // A copy of one with overviews would name them too.
            Some(tiled) => copy_of(tiled.plain(), tie)?,
            None => {
                let driver = DriverManager::get_driver_by_name("VRT").map_err(Error::from)?;
                self.dataset()
                    .create_copy(&driver, tie, &Default::default())
                    .and_then(Dataset::close)
                    .map_err(|error| Failure::Writing(error.into()))?;
            }
        }
        let mut rest = |of_rest: f64| on_progress(done + of_rest * (1.0 - done));
        self.regenerate(tie, method, &options, most, &mut rest)
    }

    /// Has GDAL write the overviews of the file at `tie` beside it.
    fn regenerate(
        &self,
        tie: &Path,
        method: &CStr,
        options: &CslStringList,
        most: u64,
        on_progress: OnProgress,
    ) -> std::result::Result<(), Failure> {
        let dataset = Dataset::open_ex(
            tie,
            DatasetOptions {
                open_flags: GdalOpenFlags::GDAL_OF_UPDATE | GdalOpenFlags::GDAL_OF_RASTER,
                allowed_drivers: Some(&["VRT"]),
                ..Default::default()
            },
        )
        .map_err(Error::from)?;

        let levels = reductions((self.info().width, self.info().height));
        let overviews = with_suffix(tie, ".ovr");
        let mut is_too_large = false;
        let mut check = |done: f64| {
            is_too_large = fs::metadata(&overviews).is_ok_and(|about| about.len() > most);
            if is_too_large {
                return ControlFlow::Break(());
            }
            on_progress(done)
        };
        let mut watcher = Watcher::new(&mut check);
        engine::forget_error();
        // SAFETY: the dataset, the levels, the options and the watcher outlive the call. GDAL checks the numbers.
        let built = unsafe {
            gdal_sys::GDALBuildOverviewsEx(
                dataset.c_dataset(),
                method.as_ptr(),
                levels.len() as c_int,
                levels.as_ptr(),
                0,
                ptr::null(),
                Some(watch),
                watcher.pointer(),
                options.as_ptr(),
            ) == gdal_sys::CPLErr::CE_None
        };
        // What went wrong is read before closing, which can fail in other ways as a result.
        let disk = engine::system_error();
        let outcome = watcher.outcome(built);
        let closed = dataset.close().map_err(Error::from);
        if is_too_large {
            return Err(Failure::Other(Error::new(
                "the overviews grew larger than the file itself",
            )));
        }
        if outcome.as_ref().is_err_and(Error::is_cancelled) {
            return outcome.map_err(Failure::Other);
        }
        if let Some(error) = disk.or_else(engine::system_error) {
            return Err(Failure::Writing(error));
        }
        outcome?;
        closed.map_err(Failure::Writing)
    }

    fn overview_options(&self) -> Result<CslStringList> {
        let info = self.info();
        // Photographs stored as JPEG or WebP would need several times the space in any other way.
        let is_stored_as = |kind: &str, bands: [usize; 2]| {
            (info.compression.as_ref())
                .is_some_and(|name| name.contains(kind) && !name.contains("JPEG2000"))
                && bands.contains(&info.bands.len())
                && info.bands.iter().all(|band| band.data_type == "Byte")
        };
        let mut options = CslStringList::new();
        options.set_name_value("BIGTIFF", "IF_SAFER")?;
        options.set_name_value("INTERLEAVE", "PIXEL")?;
        if is_stored_as("WEBP", [3, 4]) {
            options.set_name_value("COMPRESS", "WEBP")?;
            options.set_name_value("WEBP_LEVEL", "85")?;
        } else if is_stored_as("JPEG", [1, 3]) {
            options.set_name_value("COMPRESS", "JPEG")?;
            options.set_name_value("JPEG_QUALITY", "85")?;
            if info.bands.len() == 3 {
                options.set_name_value("PHOTOMETRIC", "YCBCR")?;
            }
        } else {
            options.set_name_value("COMPRESS", "DEFLATE")?;
            let number = match predictor(self) {
                Predictor::None => "1",
                Predictor::Whole => "2",
                Predictor::Real => "3",
            };
            options.set_name_value("PREDICTOR", number)?;
        }
        Ok(options)
    }
}

/// How many times smaller each overview is.
pub(crate) fn reductions((width, height): (usize, usize)) -> Vec<c_int> {
    let longest = width.max(height);
    (1..30)
        .map(|power| 1 << power)
        .take_while(|&reduction| reduction == 2 || longest / reduction as usize >= SMALLEST)
        .collect()
}

fn copy_of(file: &Path, copy: &Path) -> std::result::Result<(), Failure> {
    (fs::copy(file, copy).map(drop))
        .map_err(|error| Failure::Writing(Error::new(error.to_string())))
}

/// Whether trying again on another disk can help.
enum Failure {
    Writing(Error),
    Other(Error),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure::Other(error)
    }
}

/// Lets GDAL use every processor but one on this thread, so that the window keeps responding.
pub(crate) fn leave_one_processor() -> Setting {
    let count = thread::available_parallelism().map_or(1, |count| count.get());
    Setting::set(c"GDAL_NUM_THREADS", &(count - 1).max(1).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overviews_that_grow_too_large_are_given_up() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("large.tif");
        test_files::write_large(&file);
        let raster = Raster::open(&file).unwrap();
        let tie = folder.path().join("tie");
        let mut go_on = |_| ControlFlow::Continue(());
        match raster.build(&tie, 100_000, &mut go_on) {
            Err(Failure::Other(error)) => assert!(error.to_string().contains("larger than")),
            Err(Failure::Writing(error)) => panic!("{error}"),
            Ok(()) => panic!("the limit was ignored"),
        }
        assert!(raster.build(&tie, u64::MAX, &mut go_on).is_ok());
    }
}
