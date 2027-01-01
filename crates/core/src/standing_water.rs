//! Where water stands after rain: the surface that rain runs over, which is that of a survey without its trees and with its
//! buildings, and every hollow of it once full.

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::bare_ground::{BareGround, Standing, Under, write_bare_ground};
use crate::edit::runs_of_marks;
use crate::error::{Error, Result};
use crate::flow::{FlowField, Least, NEAR_BUILDING, Pond, Ponds, ROOF, Surroundings, UNSEEN};
use crate::ground::{BUILDING_MARK, Cells, Disk, spread};
use crate::job::OnProgress;
use crate::new_file::NewFile;
use crate::pond_checks::PondCheck;
use crate::raster::{Raster, RasterInfo};
use crate::relief::metres_of;
use crate::task::{Task, compute};
use crate::{ConvertOptions, Named};

/// How wide the cells are on which it is kept what stands around, in metres.
const CELL: f64 = 0.25;
/// How wide the cells of marks are where nothing was found, in metres, unless the pixels are larger.
const MARKED: f64 = 0.1;
const KINDS: &str = "kinds.tif";
/// So near to the edge of a survey its heights are weak, in metres.
const EDGE: f64 = 2.0;
/// Water so near to a building stands against it, in metres.
const AGAINST: f64 = 0.5;
/// A drain is the lowest place so near to where it was pointed at, in metres.
const DRAIN: f64 = 0.3;

/// Which hollows are left out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmallPonds {
    /// Those less deep than this, in metres.
    pub depth: f64,
    /// Those with less area than this, in square metres.
    pub area: f64,
}

impl Default for SmallPonds {
    /// What a drone survey tells from its own noise.
    fn default() -> Self {
        SmallPonds {
            depth: 0.02,
            area: 0.25,
        }
    }
}

/// The surface that rain runs over, and what stands around on it. Its files are deleted with it.
pub struct RainSurface {
    // Closed before its folder goes. `None` when it is the survey itself, which is opened when it is read: others may have to
    // replace it meanwhile.
    surface: Option<Raster>,
    pub(crate) info: RasterInfo,
    pub(crate) band: usize,
    /// From the unit of the heights to metres.
    pub(crate) unit: f64,
    pub(crate) around: Surroundings,
    pub(crate) cells: Cells,
    _folder: Option<TempDir>,
}

/// The heights of a [`RainSurface`], for as long as they are read.
pub(crate) enum Opened<'a> {
    Kept(&'a Raster),
    Again(Box<Raster>),
}

impl Deref for Opened<'_> {
    type Target = Raster;

    fn deref(&self) -> &Raster {
        match self {
            Opened::Kept(raster) => raster,
            Opened::Again(raster) => raster,
        }
    }
}

/// Every place where water stands.
pub struct StandingWater {
    pub(crate) field: FlowField,
    ponds: Ponds,
    pub(crate) source: PathBuf,
    /// Which were left out, with the depth in the unit of the heights.
    pub(crate) least: Least,
    /// Of the heights, as their file names it.
    pub unit: Option<String>,
}

impl RainSurface {
    /// Takes off what stands on the surface in `band`, counted from 1, except buildings. With [`Standing::Marked`], the marks
    /// are those that [`Task::Standing`] makes. `None` when the heights are those of the ground already.
    /// Edits of the surface that are not saved are not in it.
    pub fn new(
        surface: &Raster,
        band: usize,
        standing: Option<Standing>,
        on_progress: OnProgress,
    ) -> Result<RainSurface> {
        let unit = metres_of(surface.number_band(band)?.height_unit())?;
        let cells = Cells::at_most(surface, CELL)?;
        let info = surface.info();
        let as_it_is = |around| {
            Ok(RainSurface {
                surface: match surface.is_plain() {
                    true => None,
                    false => Some(surface.again()?),
                },
                info: info.clone(),
                band,
                unit,
                around,
                cells,
                _folder: None,
            })
        };
        let Some(standing) = standing else {
            let (around, _) = surroundings(surface, band, None, cells, on_progress)?;
            return as_it_is(around);
        };
        let folder = tempfile::Builder::new()
            .prefix("geotiffy-rain-")
            .tempdir()
            .map_err(|error| Error::new(format!("cannot write temporary files: {error}")))?;
        let found;
        let marks = match standing {
            Standing::Marked(marks) => marks,
            Standing::Found(filter) => {
                let kinds = folder.path().join(KINDS);
                let named = [Named {
                    name: "surface",
                    raster: surface,
                }];
                let task = Task::Standing { band, filter };
                let plain = &ConvertOptions::default();
                let marked = compute(&task, &named, &kinds, plain, &mut |done| {
                    on_progress(done * 0.35)
                });
                match marked {
                    // Bare ground, such as a field.
                    Err(error) if error.has_nothing_found() => {
                        let (around, _) = surroundings(surface, band, None, cells, on_progress)?;
                        return as_it_is(around);
                    }
                    marked => marked?,
                };
                found = Raster::open(&kinds)?;
                &found
            }
        };
        let around = surroundings(surface, band, Some(marks), cells, &mut |done| {
            on_progress(0.35 + done * 0.15)
        });
        let (around, stands) = around?;
        if !stands {
            return as_it_is(around);
        }
        let bare = folder.path().join("surface.tif");
        let how = BareGround {
            band,
            under: Under::Filled { smoothing: None },
            keeps_buildings: true,
            overwrite: false,
            record: false,
        };
        let marks = Standing::Marked(marks);
        write_bare_ground(surface, marks, &how, &bare, &mut |done| {
            on_progress(0.5 + done * 0.5)
        })?;
        Ok(RainSurface {
            surface: Some(Raster::open(&bare)?),
            info: info.clone(),
            band,
            unit,
            around,
            cells,
            _folder: Some(folder),
        })
    }

    /// Writes the marks of the trees and buildings that were found, as [`Task::Standing`] makes them, so that they can be corrected
    /// and given to [`RainSurface::new`]. Where none was found, all of it is marked as ground. Not for a surface that came with marks.
    pub fn write_kinds(&self, result: &Path, overwrite: bool) -> Result<()> {
        let write = || {
            let new = NewFile::create(result, &[&self.info.path], overwrite)?;
            let kinds = (self._folder.as_ref()).map(|folder| folder.path().join(KINDS));
            match kinds {
                Some(kinds) => {
                    fs::copy(&kinds, new.path())
                        .map_err(|error| Error::new(format!("cannot copy the marks: {error}")))?;
                }
                None => {
                    let surface = self.open()?;
                    let cells = Cells::at_most(&surface, MARKED)?;
                    cells.write_marks(vec![0; cells.count()], &surface, new.path())?;
                }
            }
            new.finish()
        };
        write().map_err(|error| error.context(format_args!("cannot write {}", result.display())))
    }

    /// The heights, to read them.
    pub(crate) fn open(&self) -> Result<Opened<'_>> {
        Ok(match &self.surface {
            Some(surface) => Opened::Kept(surface),
            None => Opened::Again(Box::new(Raster::open_layer(
                &self.info.path,
                self.info.layer.as_deref(),
            )?)),
        })
    }

    /// Fills every hollow. `drains` are places where water leaves, in columns and rows of the raster: each is taken for the lowest
    /// place within 30 cm. Hollows smaller than `small` are only counted.
    pub fn standing_water(
        &self,
        drains: &[(f64, f64)],
        small: SmallPonds,
        on_progress: OnProgress,
    ) -> Result<StandingWater> {
        let is_size = |size: f64| size.is_finite() && size >= 0.0;
        if !is_size(small.depth) || !is_size(small.area) {
            return Err(Error::new(
                "the least depth and the least area of a pond are 0 or more",
            ));
        }
        let surface = self.open()?;
        let field = surface.flow_field_with_drains(self.band, drains, DRAIN, &mut |done| {
            on_progress(done * 0.7)
        })?;
        let least = Least {
            depth: small.depth / self.unit,
            area: small.area,
        };
        let ponds = field.ponds(
            &surface,
            self.band,
            self.unit,
            least,
            &self.around,
            &mut |done| on_progress(0.7 + done * 0.3),
        )?;
        let unit = surface.number_band(self.band)?.height_unit();
        Ok(StandingWater {
            field,
            ponds,
            least,
            source: self.info.path.clone(),
            unit: unit.map(str::to_owned),
        })
    }
}

impl StandingWater {
    /// The one that holds the most first.
    pub fn ponds(&self) -> &[Pond] {
        &self.ponds.list
    }

    /// The deepest cell of each.
    pub(crate) fn deepest(&self) -> &[(usize, usize)] {
        &self.ponds.deepest
    }

    /// How many hollows are smaller than asked.
    pub fn smaller(&self) -> usize {
        self.ponds.smaller
    }

    /// Whether areas are in square metres. When not, they are in square units of the raster.
    pub fn in_metres(&self) -> bool {
        self.field.in_metres()
    }

    /// Whether [`StandingWater::write`] can write there, to know before the work.
    pub fn check_result(
        result: &Path,
        survey: &Path,
        sources: &[&Path],
        overwrite: bool,
    ) -> Result<()> {
        let mut all = vec![survey];
        all.extend_from_slice(sources);
        crate::flow::check_shapes(result, &all, overwrite)
            .map_err(|error| error.context(format_args!("cannot write {}", result.display())))
    }

    /// Writes a polygon around each pond, with [`POND_COLUMNS`](crate::POND_COLUMNS), to GeoJSON, a Shapefile or a GeoPackage, by the ending.
    /// The survey it is made from, and `sources`, are never replaced.
    pub fn write(
        &self,
        result: &Path,
        sources: &[&Path],
        overwrite: bool,
        on_progress: OnProgress,
    ) -> Result<()> {
        self.write_checked(result, sources, overwrite, &[], on_progress)
    }

    /// The same, with what was seen on site at each pond in [`CHECK_COLUMNS`](crate::CHECK_COLUMNS): `checks` has one for each pond,
    /// in their order, or fewer.
    pub fn write_checked(
        &self,
        result: &Path,
        sources: &[&Path],
        overwrite: bool,
        checks: &[Option<PondCheck>],
        on_progress: OnProgress,
    ) -> Result<()> {
        let mut all = vec![self.source.as_path()];
        all.extend_from_slice(sources);
        (self.ponds)
            .write(&self.field, result, &all, overwrite, checks, on_progress)
            .map_err(|error| error.context(format_args!("cannot write {}", result.display())))
    }
}

/// How many pixels of each cell are marked. Marks can lie on other pixels than those of the survey.
pub(crate) fn marked(
    surface: &Raster,
    marks: &Raster,
    cells: &Cells,
    takes: &dyn Fn(f64) -> bool,
) -> Result<Vec<u32>> {
    let mut marked = vec![0u32; cells.count()];
    for (y, from, to) in runs_of_marks(surface, marks, takes)? {
        let first = (y / cells.pixels.1) * cells.size.0;
        for x in from..to {
            marked[first + x / cells.pixels.0] += 1;
        }
    }
    Ok(marked)
}

/// What each cell has around it, from the survey itself and the marks of what stands on it, and whether anything does.
fn surroundings(
    surface: &Raster,
    band: usize,
    marks: Option<&Raster>,
    cells: Cells,
    on_progress: OnProgress,
) -> Result<(Surroundings, bool)> {
    let info = surface.info();
    let count = cells.count();
    let (width, height) = cells.size;
    let mut seen = vec![0u32; count];
    cells.gather(surface, band, on_progress, &mut |cell, _| {
        seen[cell] += 1;
    })?;
    let pixels = |cell: usize| {
        let (x, y) = (cell % width, cell / width);
        let (wide, high) = cells.pixels;
        let wide = wide.min(info.width - x * wide);
        (wide * high.min(info.height - y * high)) as u32
    };
    // Around the layer there is nothing either.
    let padded = (width + 2, height + 2);
    let mut missing = vec![1.0; padded.0 * padded.1];
    for (cell, &seen) in seen.iter().enumerate() {
        if seen * 2 >= pixels(cell) {
            missing[(cell / width + 1) * padded.0 + cell % width + 1] = 0.0;
        }
    }
    let near_edge = spread(&missing, padded, &Disk::new(EDGE, cells.lengths), true);
    let mut flags = vec![0u8; count];
    for (cell, flag) in flags.iter_mut().enumerate() {
        if near_edge[(cell / width + 1) * padded.0 + cell % width + 1] > 0.0 {
            *flag |= UNSEEN;
        }
    }
    let around = |flags| Surroundings {
        pixels: cells.pixels,
        columns: width,
        flags,
    };
    let Some(marks) = marks else {
        return Ok((around(flags), false));
    };
    let buildings = marked(surface, marks, &cells, &|mark| mark == BUILDING_MARK)?;
    let trees = marked(surface, marks, &cells, &|mark| mark != BUILDING_MARK)?;
    let stands = buildings.iter().chain(&trees).any(|&count| count > 0);
    let is_building: Vec<f64> = (buildings.iter().enumerate())
        .map(|(cell, &count)| f64::from(u8::from(count * 2 >= pixels(cell))))
        .collect();
    // Between the middles of two cells whose sides lie so far apart.
    let against = AGAINST + cells.width();
    let against = spread(
        &is_building,
        cells.size,
        &Disk::new(against, cells.lengths),
        true,
    );
    for (cell, flag) in flags.iter_mut().enumerate() {
        if trees[cell] * 2 >= pixels(cell) {
            *flag |= UNSEEN;
        }
        if is_building[cell] > 0.0 {
            *flag |= ROOF;
        }
        if against[cell] > 0.0 {
            *flag |= NEAR_BUILDING;
        }
    }
    Ok((around(flags), stands))
}
