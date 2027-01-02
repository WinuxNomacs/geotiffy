//! What an amount of rain does: which hollows it fills, which stay partly empty, and how much leaves the survey or soaks into
//! soft ground. It says where water ends up, and nothing about how long that takes.

use std::path::Path;

use gdal::vector::OGRFieldType;

use crate::error::{Error, Result};
use crate::flow::{Pool, ROOF, RainTree, kind_of};
use crate::job::OnProgress;
use crate::lines::Field;
use crate::pond_checks::{CHECK_COLUMNS, PondCheck, check_fields};
use crate::raster::Raster;
use crate::soft_ground::write_soft_ground;
use crate::standing_water::{RainSurface, StandingWater, marked};

/// Some rain, all of it at once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rain {
    /// How much falls, in metres.
    pub depth: f64,
    /// How much of what falls on soft ground soaks in, from 0 to 1. This is an estimate: it depends on the soil and on how wet it is.
    pub soaks: f64,
}

impl Rain {
    /// Whether there can be such rain, to know before the work.
    pub fn check(&self) -> Result<()> {
        if !(self.depth.is_finite() && self.depth >= 0.0) {
            return Err(Error::new("how much it rains must be a number, 0 or more"));
        }
        if !(0.0..=1.0).contains(&self.soaks) {
            return Err(Error::new(
                "soft ground takes up from 0 to 100 % of the rain on it",
            ));
        }
        Ok(())
    }
}

/// Where the ground is soft, such as a lawn.
#[derive(Clone, Copy)]
pub enum Soft<'a> {
    /// Where the first band of this raster has data other than 0. It can lie on other pixels than the survey.
    Marked(&'a Raster),
    /// Where this picture is at least so green, as [`write_soft_ground`] finds it. [`GREEN`](crate::GREEN) suits most.
    Green(&'a Raster, f64),
}

/// Where the water of every place of a survey runs to, so that any amount of rain is answered at once.
pub struct Runoff {
    pub(crate) tree: RainTree,
    /// The pond that each hollow of the tree is a part of, as its number, or 0.
    pub(crate) ponds: Vec<u32>,
    /// How much each pond holds, by its number.
    holds: Vec<f64>,
    /// From area times height, in the unit of the heights, to volumes.
    volume: f64,
    unit: f64,
}

/// Where the water of some rain is, in cubic metres, or as areas times heights where areas are in units of the raster.
#[derive(Debug, Clone, PartialEq)]
pub struct AfterRain {
    pub rain: Rain,
    /// On all of the survey that has heights. It is the sum of the four below.
    pub fell: f64,
    /// Into soft ground.
    pub soaked: f64,
    /// Over the edge of the survey, into a drain, or into ground without heights.
    pub left: f64,
    /// In the ponds.
    pub stands: f64,
    /// In the hollows that are too small to be in the list of ponds.
    pub elsewhere: f64,
    /// As many as there are ponds, in the same order.
    pub ponds: Vec<RainedPond>,
    pub(crate) pools: Vec<Pool>,
    /// The number of the pond that each pool lies in, and its volume.
    of_pools: Vec<(u32, f64)>,
    pub(crate) within: Vec<Option<u32>>,
}

/// What stands in a pond after some rain.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RainedPond {
    /// Of its water, as in [`Pond::volume`](crate::Pond::volume).
    pub volume: f64,
    /// How much of what it holds that is, from 0 to 1.
    pub share: f64,
    /// How deep the water is at its deepest, in the unit of the heights. That can be another place than when the pond is full.
    pub depth: f64,
    /// Under its water. It can stand in more than one place, until these become one.
    pub area: f64,
}

/// The columns of the polygons that [`Runoff::write`] writes.
pub const RAINED_COLUMNS: [&str; 11] = [
    "number", "place", "depth", "level", "area", "volume", "share", "drains", "unseen", "held_by",
    "rise",
];

impl RainSurface {
    /// Finds where the water of every place runs to. `water` are the ponds of this surface.
    pub fn runoff(&self, water: &StandingWater, on_progress: OnProgress) -> Result<Runoff> {
        let tree =
            (water.field).rain_tree(&*self.open()?, self.band, self.unit, &mut *on_progress)?;
        let ponds = tree.ponds(water.deepest())?;
        let volume = if water.in_metres() { self.unit } else { 1.0 };
        let mut holds = vec![0.0; water.ponds().len() + 1];
        for (&pond, own) in ponds.iter().zip(tree.holds()) {
            holds[pond as usize] += own;
        }
        Ok(Runoff {
            tree,
            ponds,
            holds,
            volume,
            unit: self.unit,
        })
    }

    /// Says where the ground is soft, in place of what was said before. Roofs never are.
    pub fn soften(
        &self,
        water: &StandingWater,
        runoff: &mut Runoff,
        soft: Soft,
        on_progress: OnProgress,
    ) -> Result<()> {
        let (folder, found);
        let marks = match soft {
            Soft::Marked(marks) => marks,
            Soft::Green(picture, green) => {
                folder = tempfile::Builder::new()
                    .prefix("geotiffy-soft-")
                    .tempdir()
                    .map_err(|error| {
                        Error::new(format!("cannot write temporary files: {error}"))
                    })?;
                // Said here, since what goes wrong below names a temporary file that nobody asked for.
                if picture.info().bands.len() < 3 {
                    return Err(Error::new(
                        "soft ground is told by colour, and the picture has fewer than three bands: give one with red, \
                         green and blue, such as the orthophoto",
                    ));
                }
                let file = folder.path().join("soft.tif");
                write_soft_ground(picture, green, &file, false, &mut |done| {
                    on_progress(done * 0.6)
                })?;
                found = Raster::open(&file)?;
                &found
            }
        };
        let soft = marked(&*self.open()?, marks, &self.cells, &|_| true)?;
        let (wide, high) = self.cells.pixels;
        let columns = self.cells.size.0;
        let (width, height) = (self.info.width, self.info.height);
        let around = &self.around;
        let is_soft = |(x, y): (usize, usize)| {
            let (column, row) = (x / wide, y / high);
            let pixels = wide.min(width - column * wide) * high.min(height - row * high);
            soft[row * columns + column] as usize * 2 >= pixels && around.at((x, y)) & ROOF == 0
        };
        water.field.soften(&mut runoff.tree, &is_soft, &mut |done| {
            on_progress(0.6 + done * 0.4)
        })
    }
}

impl Runoff {
    /// Lets rain fall on it.
    pub fn after(&self, rain: Rain) -> Result<AfterRain> {
        rain.check()?;
        let fallen = self.tree.fall(rain.depth / self.unit, rain.soaks);
        let (pools, within) = self.tree.pools(&fallen);
        let mut ponds = vec![RainedPond::default(); self.holds.len()];
        for (&pond, &water) in self.ponds.iter().zip(&fallen.water) {
            ponds[pond as usize].volume += water * self.volume;
        }
        for (pond, &holds) in ponds.iter_mut().zip(&self.holds) {
            if holds > 0.0 {
                pond.share = (pond.volume / (holds * self.volume)).min(1.0);
            }
        }
        let volumes = self.tree.sums(&fallen.water);
        let of_pools = (pools.iter())
            .map(|pool| {
                let number = self.ponds[pool.hollow as usize];
                let pond = &mut ponds[number as usize];
                pond.depth = pond.depth.max(pool.depth);
                pond.area += pool.area;
                (number, volumes[pool.hollow as usize] * self.volume)
            })
            .collect();
        let elsewhere = ponds.remove(0).volume;
        Ok(AfterRain {
            rain,
            fell: fallen.fell * self.volume,
            soaked: fallen.soaked * self.volume,
            left: fallen.left * self.volume,
            stands: ponds.iter().map(|pond| pond.volume).sum(),
            elsewhere,
            ponds,
            pools,
            of_pools,
            within,
        })
    }

    /// Writes a polygon around each body of water that stands after some rain, with [`RAINED_COLUMNS`], to GeoJSON, a Shapefile or a
    /// GeoPackage, by the ending. `number` is that of its pond, which can have more than one until it is full. Those smaller than a
    /// pond has to be are left out. `surface` and `water` are those this was made from. Gives how many there are, and writes no file for none.
    pub fn write(
        &self,
        of: (&RainSurface, &StandingWater, &AfterRain),
        result: &Path,
        sources: &[&Path],
        overwrite: bool,
        on_progress: OnProgress,
    ) -> Result<usize> {
        self.write_checked(of, result, sources, overwrite, &[], on_progress)
    }

    /// The same, with what was seen on site at each pond in [`CHECK_COLUMNS`]: `checks` has one for each pond, in their order, or fewer.
    pub fn write_checked(
        &self,
        (surface, water, after): (&RainSurface, &StandingWater, &AfterRain),
        result: &Path,
        sources: &[&Path],
        overwrite: bool,
        checks: &[Option<PondCheck>],
        on_progress: OnProgress,
    ) -> Result<usize> {
        let least = water.least;
        let mut kept = Vec::new();
        let mut places = vec![None; after.pools.len()];
        for (index, (pool, &(number, volume))) in
            (after.pools.iter().zip(&after.of_pools)).enumerate()
        {
            if number > 0 && pool.depth >= least.depth && pool.area >= least.area {
                places[index] = Some(kept.len() as u32);
                kept.push((*pool, number, volume));
            }
        }
        if kept.is_empty() {
            return Ok(0);
        }
        let pools: Vec<Pool> = kept.iter().map(|it| it.0).collect();
        let within: Vec<Option<u32>> = (after.within.iter())
            .map(|pool| pool.and_then(|pool| places[pool as usize]))
            .collect();
        let mut all = vec![water.source.as_path()];
        all.extend_from_slice(sources);
        let columns: Vec<(&str, OGRFieldType::Type)> =
            (RAINED_COLUMNS.iter().chain(&CHECK_COLUMNS))
                .map(|&name| (name, kind_of(name)))
                .collect();
        let heights = surface.open()?;
        let heights = (&*heights, surface.band);
        (water.field)
            .write_outlines(
                (result, &all, overwrite),
                &columns,
                kept.len(),
                &mut |path, on_progress| {
                    let tree = (&self.tree, pools.as_slice(), within.as_slice());
                    water.field.write_pools(heights, tree, path, on_progress)
                },
                &|index| {
                    let (pool, number, volume) = &kept[index];
                    let share = after.ponds[*number as usize - 1].share;
                    let size = [pool.depth, pool.level, pool.area, *volume, share];
                    let pond = *number as usize - 1;
                    let mut fields = water.ponds()[pond].fields(size.map(Field::Number).into());
                    fields.extend(check_fields(checks.get(pond).and_then(Option::as_ref)));
                    fields
                },
                on_progress,
            )
            .map_err(|error| error.context(format_args!("cannot write {}", result.display())))?;
        Ok(kept.len())
    }
}
