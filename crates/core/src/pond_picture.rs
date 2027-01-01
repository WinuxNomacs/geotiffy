//! The water of a survey as a picture: for each of its cells the hollow that it lies in, and its height. The water of any rain is
//! then told for each cell without the survey, so that it can follow a slider.

use std::collections::HashMap;

use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::flow::{Pool, UNSEEN};
use crate::job::OnProgress;
use crate::placed::Affine;
use crate::rainfall::{AfterRain, Runoff};
use crate::raster::Window;
use crate::standing_water::{RainSurface, StandingWater};

/// Cells of a survey or of a part of it, each as the pixel in its middle.
#[derive(Debug, Clone, PartialEq)]
pub struct PondPicture {
    pub width: usize,
    pub height: usize,
    /// How many pixels of the survey, which is so large, each is along a side.
    pub step: usize,
    pub survey: (usize, usize),
    /// Of its cells, as GDAL gives one.
    pub transform: [f64; 6],
    /// That of the survey.
    pub crs: Option<Crs>,
    /// Row by row, the number of the pond that each cell drains to first, and 0 for none. It is under water or not.
    pub ponds: Vec<u32>,
    /// In the unit of the heights. Not a number where there is none.
    pub heights: Vec<f64>,
    /// Whether nobody has seen the ground, as in [`Pond::unseen`](crate::Pond::unseen).
    pub unseen: Vec<bool>,
    /// The hollow of the tree.
    hollows: Vec<u32>,
}

impl RainSurface {
    /// All of the survey, or `part` of it, on a grid of at most `most` cells along each side. `water` and `runoff` are those of this
    /// surface.
    pub fn picture(
        &self,
        water: &StandingWater,
        runoff: &Runoff,
        part: Option<Window>,
        most: usize,
        on_progress: OnProgress,
    ) -> Result<PondPicture> {
        let info = &self.info;
        let part = part.unwrap_or(Window {
            x: 0,
            y: 0,
            width: info.width,
            height: info.height,
        });
        if !part.lies_in(info.width, info.height) {
            return Err(Error::new("the part does not lie in the survey"));
        }
        let step = part.width.max(part.height).div_ceil(most.max(1)).max(1);
        let (width, height) = (part.width.div_ceil(step), part.height.div_ceil(step));
        let middle = |at: usize, count: usize| (at * step + step / 2).min(count - 1);
        let columns: Vec<usize> = (0..width)
            .map(|at| part.x + middle(at, part.width))
            .collect();
        let rows: Vec<usize> = (0..height)
            .map(|at| part.y + middle(at, part.height))
            .collect();
        let heights = self.open()?;
        let heights = (&*heights, self.band);
        let (hollows, heights) =
            (water.field).pick(heights, &runoff.tree, (&columns, &rows), on_progress)?;
        let ponds = (hollows.iter())
            .map(|&hollow| runoff.ponds.get(hollow as usize).copied().unwrap_or(0))
            .collect();
        let unseen = (rows.iter())
            .flat_map(|&y| columns.iter().map(move |&x| (x, y)))
            .map(|cell| self.around.at(cell) & UNSEEN != 0)
            .collect();
        let transform = water.field.transform();
        let corner = Affine(transform).apply((part.x as f64, part.y as f64));
        let [_, across, x_down, _, y_across, down] = transform.map(|it| it * step as f64);
        Ok(PondPicture {
            width,
            height,
            step,
            survey: (info.width, info.height),
            transform: [corner.0, across, x_down, corner.1, y_across, down],
            crs: info.crs.clone(),
            ponds,
            heights,
            unseen,
            hollows,
        })
    }
}

impl RainSurface {
    /// The pond that each place lies in once all are full, by its place in the list, and `None` where no water of a pond stands.
    /// The places are in the coordinates of the survey. `water` and `runoff` are those of this surface.
    pub fn ponds_at(
        &self,
        water: &StandingWater,
        runoff: &Runoff,
        places: &[(f64, f64)],
    ) -> Result<Vec<Option<usize>>> {
        let bits = |(x, y): (f64, f64)| (x.to_bits(), y.to_bits());
        // Most are the deepest place of a pond, which takes no reading.
        let deepest: HashMap<(u64, u64), usize> = (water.ponds().iter().enumerate())
            .map(|(index, pond)| (bits(pond.deepest), index))
            .collect();
        let to_pixels = Affine(water.field.transform()).inverse();
        let (width, height) = (self.info.width as f64, self.info.height as f64);
        let mut pools = None;
        let mut ponds = Vec::with_capacity(places.len());
        for &place in places {
            if let Some(&index) = deepest.get(&bits(place)) {
                ponds.push(Some(index));
                continue;
            }
            let pixel = (to_pixels.as_ref())
                .map(|to_pixels| to_pixels.apply(place))
                .filter(|&(x, y)| (0.0..width).contains(&x) && (0.0..height).contains(&y));
            let Some((x, y)) = pixel else {
                ponds.push(None);
                continue;
            };
            let part = Window {
                x: x as usize,
                y: y as usize,
                width: 1,
                height: 1,
            };
            let go_on = &mut |_| std::ops::ControlFlow::Continue(());
            let cell = self.picture(water, runoff, Some(part), 1, go_on)?;
            let (pools, within) =
                pools.get_or_insert_with(|| runoff.tree.pools(&runoff.tree.full()));
            let is_wet = !cell.depths(pools, within)[0].is_nan();
            ponds.push(is_wet.then(|| cell.ponds[0] as usize - 1));
        }
        Ok(ponds)
    }
}

impl PondPicture {
    /// How deep each cell lies under the water of the ponds once all of them are full, in the unit of the heights, and not a number
    /// where it is dry. Water in hollows that are too small to be ponds is left out.
    pub fn when_full(&self, runoff: &Runoff) -> Vec<f32> {
        let (pools, within) = runoff.tree.pools(&runoff.tree.full());
        self.depths(&pools, &within)
    }

    /// The same after some rain.
    pub fn after(&self, rain: &AfterRain) -> Vec<f32> {
        self.depths(&rain.pools, &rain.within)
    }

    fn depths(&self, pools: &[Pool], within: &[Option<u32>]) -> Vec<f32> {
        let cells = self.hollows.iter().zip(&self.ponds).zip(&self.heights);
        cells
            .map(|((&hollow, &pond), &height)| {
                let pool = within.get(hollow as usize).copied().flatten();
                match pool.filter(|_| pond > 0) {
                    Some(pool) if height < pools[pool as usize].level => {
                        (pools[pool as usize].level - height) as f32
                    }
                    _ => f32::NAN,
                }
            })
            .collect()
    }
}
