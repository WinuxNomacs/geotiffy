//! Pixels that stand out from those around them, such as birds, a crane or noise in a surface: found by how far each lies from
//! the median of the pixels within a distance, and filled from the data around as gaps are.

use std::num::NonZero;
use std::thread;

use crate::around::{Neighbourhood, Statistic};
use crate::compute::join_all;
use crate::edit::{Change, Edit, Editing, Spot};
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};
use crate::pieces::{Layer, Reader};
use crate::placed::Affine;
use crate::raster::Window;
use crate::relief::Ground;
use crate::repaint::is_missing;
use crate::retouch::{Chosen, Retouch};

/// The most pixels that can stand out. More are not spikes: the height or the distance does not suit the surface.
pub const MOST_SPIKES: usize = 1_000_000;

/// The pixels that stand out, as [`Editing::spikes`] finds them.
#[derive(Debug, Clone, PartialEq)]
pub struct Spikes {
    /// Their columns and rows, counted from 0 at the top left corner, row by row.
    pub places: Vec<(usize, usize)>,
    /// Their middles, in the coordinates of the file. A file without a position has its rows go down from 0.
    pub points: Vec<(f64, f64)>,
}

impl Editing {
    /// The pixels that [`Change::Spikes`] would fill, without changing any.
    pub fn spikes(
        &self,
        spot: &Spot,
        bands: &[usize],
        within: f64,
        by: f64,
        on_progress: OnProgress,
    ) -> Result<Spikes> {
        let edit = Edit {
            spot: spot.clone(),
            bands: bands.to_vec(),
            change: Change::Spikes { within, by },
        };
        let reader = Reader::new(self.open()?, &self.pieces, self.over_file());
        let (window, chosen) = self.spot(&edit.spot, &reader.file)?;
        let bands = self.bands(&reader.file, &edit.bands)?;
        let retouch = self.retouch(&edit, window, &reader.file, &bands)?;
        let retouch = retouch.expect("spikes are filled from around");
        let found = self.find_spikes(
            &reader,
            window,
            chosen.as_ref(),
            &retouch,
            (within, by),
            on_progress,
        )?;
        let width = self.pieces.levels[0].0 as u64;
        let places: Vec<(usize, usize)> = (found.iter())
            .map(|&at| ((at % width) as usize, (at / width) as usize))
            .collect();
        let placed = Affine(reader.file.transform().unwrap_or(Affine::UNPLACED.0));
        let points = (places.iter())
            .map(|&(x, y)| placed.apply((x as f64 + 0.5, y as f64 + 0.5)))
            .collect();
        Ok(Spikes { places, points })
    }

    /// The chosen pixels whose value lies more than `by` from the median of those with data within `within` metres, in the one
    /// band that changes, as places in the grid counted row by row, in order.
    pub(crate) fn find_spikes(
        &self,
        reader: &Reader,
        window: Window,
        chosen: Option<&Chosen>,
        retouch: &Retouch,
        (within, by): (f64, f64),
        on_progress: OnProgress,
    ) -> Result<Vec<u64>> {
        let [band] = retouch.bands.as_slice() else {
            unreachable!("spikes are looked for in one band")
        };
        if !(by.is_finite() && by > 0.0) {
            return Err(Error::new("the height has to be a number above 0"));
        }
        let neighbourhood = Neighbourhood {
            statistic: Statistic::Median,
            within,
            ground: Ground::of(&reader.file),
        };
        neighbourhood.check()?;
        let reach = neighbourhood.reach();
        let size = self.pieces.levels[0];
        let mut hiding = Vec::new();
        if let Some(band) = reader.file.hiding_band() {
            hiding.push(Layer::Band(band));
        }
        if self.about().has_mask {
            hiding.push(Layer::Mask);
        }
        let threads = thread::available_parallelism().map_or(1, NonZero::get);
        let steps: Vec<Window> = Retouch::steps(window).collect();
        let mut found = Vec::new();
        let (mut raw, mut other, mut values, mut medians) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (done, &step) in steps.iter().enumerate() {
            report(on_progress, done, steps.len())?;
            let inside = match chosen {
                Some(chosen) => chosen.inside(step),
                None => vec![true; step.width * step.height],
            };
            if !inside.contains(&true) {
                continue;
            }
            let (x, y) = (step.x.saturating_sub(reach), step.y.saturating_sub(reach));
            let around = Window {
                x,
                y,
                width: (step.x + step.width + reach).min(size.0) - x,
                height: (step.y + step.height + reach).min(size.1) - y,
            };
            let mut shown = vec![true; around.width * around.height];
            for &layer in &hiding {
                reader.values(layer, 0, around, &mut raw, &mut other)?;
                for (shown, value) in shown.iter_mut().zip(&other) {
                    *shown &= *value > 0.0;
                }
            }
            reader.values(Layer::Band(band.band), 0, around, &mut raw, &mut values)?;
            for (value, &shown) in values.iter_mut().zip(&shown) {
                if !shown || is_missing(band.numbers, retouch.nodata, *value) {
                    *value = f64::NAN;
                }
            }
            let inner = Window {
                x: step.x - around.x,
                y: step.y - around.y,
                ..step
            };
            medians.clear();
            medians.resize(step.width * step.height, f64::NAN);
            let rows = step.height.div_ceil(threads);
            let (values, neighbourhood) = (&values, &neighbourhood);
            thread::scope(|scope| {
                let mut each = Vec::new();
                for (index, part) in medians.chunks_mut(rows * step.width).enumerate() {
                    each.push(scope.spawn(move || {
                        neighbourhood.run(values, around, inner, index * rows, part);
                    }));
                }
                join_all(each);
            });
            for (index, &median) in medians.iter().enumerate() {
                let (x, y) = (index % step.width, index / step.width);
                let value = values[(inner.y + y) * around.width + inner.x + x];
                // A pixel without data, or without any around, compares as false.
                if inside[index] && (value - median).abs() * band.scale.abs() > by {
                    found.push(((step.y + y) * size.0 + step.x + x) as u64);
                }
            }
            if found.len() > MOST_SPIKES {
                return Err(Error::new(format!(
                    "more than {MOST_SPIKES} pixels stand out by more than {}, which is more than spikes: give a larger height",
                    crate::identify::number_text(by)
                )));
            }
        }
        report(on_progress, 1, 1)?;
        found.sort_unstable();
        Ok(found)
    }
}

/// The smallest window that holds the places, which are counted row by row in a grid `width` pixels wide, in order.
pub(crate) fn window_of(places: &[u64], width: usize) -> Option<Window> {
    let width = width as u64;
    let (first, last) = (places.first()? / width, places.last()? / width);
    let (left, right) = places.iter().fold((u64::MAX, 0), |(left, right), &at| {
        (left.min(at % width), right.max(at % width))
    });
    Some(Window {
        x: left as usize,
        y: first as usize,
        width: (right - left + 1) as usize,
        height: (last - first + 1) as usize,
    })
}

/// Which pixels of `window` are among the places, which are counted row by row in a grid `width` pixels wide, in order.
pub(crate) fn places_in(places: &[u64], width: usize, window: Window) -> Vec<bool> {
    let mut inside = vec![false; window.width * window.height];
    for row in 0..window.height {
        let start = ((window.y + row) * width + window.x) as u64;
        let end = start + window.width as u64;
        let first = places.partition_point(|&at| at < start);
        for &at in places[first..].iter().take_while(|&&at| at < end) {
            inside[row * window.width + (at - start) as usize] = true;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_give_their_window_and_which_pixels_of_another_they_are() {
        // In a grid 10 wide: (3, 1), (7, 1), (2, 4).
        let places = [13, 17, 42];
        let window = window_of(&places, 10).unwrap();
        assert_eq!(
            window,
            Window {
                x: 2,
                y: 1,
                width: 6,
                height: 4
            }
        );
        let inside = places_in(&places, 10, window);
        let marked: Vec<usize> = (inside.iter().enumerate())
            .filter(|(_, is)| **is)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(marked, [1, 5, 18]);
        let part = Window {
            x: 4,
            y: 0,
            width: 4,
            height: 3,
        };
        assert_eq!(
            places_in(&places, 10, part),
            [
                false, false, false, false, false, false, false, true, false, false, false, false
            ]
        );
        assert_eq!(window_of(&[], 10), None);
    }
}
