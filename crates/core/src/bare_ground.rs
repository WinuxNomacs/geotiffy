//! Bare ground: a surface without what stands on it, such as the buildings and trees that [`Task::NotGround`] finds or a corrected mask marks.

use std::path::Path;

use crate::convert::ConvertOptions;
use crate::edit::{Change, Edit, Editing, Spot};
use crate::error::{Error, Result};
use crate::formula::Named;
use crate::gaps::FARTHEST;
use crate::ground::GroundFilter;
use crate::job::OnProgress;
use crate::new_file::NewFile;
use crate::raster::Raster;
use crate::task::{Task, compute};

/// How bare ground is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BareGround {
    /// The band with the heights, counted from 1.
    pub band: usize,
    pub under: Under,
    /// Whether an existing result may be replaced.
    pub overwrite: bool,
    /// Whether the result records how it was made.
    pub record: bool,
}

/// What the ground is where something stood on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Under {
    /// The heights of the ground around, as [`Change::Fill`] fills, smoothed within so many pixels if at all. Where no ground lies
    /// within [`FARTHEST`] pixels there is no data.
    Filled {
        smoothing: Option<usize>,
    },
    NoData,
}

/// What was taken off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TakenOff {
    pub pixels: u64,
    /// Those of them that have no data now.
    pub empty: u64,
}

/// What stands on the ground.
#[derive(Clone, Copy)]
pub enum Standing<'a> {
    /// The pixels where the first band of this raster has data other than 0, brought onto those of the surface. It can have edits
    /// that are not saved.
    Marked(&'a Raster),
    /// What [`Task::NotGround`] finds.
    Found(GroundFilter),
}

/// Writes `surface` to a new file without what stands on it. Edits of the surface that are not saved are not in the result.
pub fn write_bare_ground(
    surface: &Raster,
    standing: Standing,
    how: &BareGround,
    result: &Path,
    on_progress: OnProgress,
) -> Result<TakenOff> {
    let filter = match standing {
        Standing::Marked(marks) => return take_off(surface, marks, how, result, on_progress),
        Standing::Found(filter) => filter,
    };
    check(surface, None, how, result)?;
    let folder = tempfile::Builder::new()
        .prefix("geotiffy-ground-")
        .tempdir()
        .map_err(|error| Error::new(format!("cannot write temporary files: {error}")))?;
    let mask = folder.path().join("not-ground.tif");
    let task = Task::NotGround {
        band: how.band,
        filter,
    };
    let named = [Named {
        name: "surface",
        raster: surface,
    }];
    let plain = &ConvertOptions::default();
    compute(&task, &named, &mask, plain, &mut |done| {
        on_progress(done * 0.4)
    })?;
    let marks = Raster::open(&mask)?;
    take_off(surface, &marks, how, result, &mut |done| {
        on_progress(0.4 + done * 0.6)
    })
}

/// So that a name that cannot be used is known before the work.
fn check(surface: &Raster, marks: Option<&Raster>, how: &BareGround, result: &Path) -> Result<()> {
    let sources = [Some(surface), marks].into_iter().flatten();
    let sources: Vec<&Path> = sources.map(|it| it.info().path.as_path()).collect();
    NewFile::check(result, &[], &sources, how.overwrite)
        .map_err(|error| error.context(format_args!("cannot write {}", result.display())))?;
    Ok(())
}

fn take_off(
    surface: &Raster,
    marks: &Raster,
    how: &BareGround,
    result: &Path,
    on_progress: OnProgress,
) -> Result<TakenOff> {
    check(surface, Some(marks), how, result)?;
    let mut editing = Editing::new(surface)?;
    let edit = |change| Edit {
        spot: Spot::Marked {
            file: marks.info().path.clone(),
        },
        bands: vec![how.band],
        change,
    };
    let fill = |smoothing, only_gaps: bool| Change::Fill {
        distance: only_gaps.then_some(FARTHEST),
        only_gaps,
        smoothing,
    };
    let part = &mut |from: f64, to: f64, done: f64| on_progress(from + (to - from) * done);
    let taken_off = match how.under {
        Under::Filled { smoothing } => {
            let filled = &edit(fill(smoothing, false));
            let edited = editing.edit_marked(filled, marks, &mut |done| part(0.0, 0.5, done))?;
            let mut empty = edited.out_of_reach;
            if empty > 0 {
                // The height of a wood too wide to fill is not that of the ground.
                editing.undo();
                let emptied = &edit(Change::NoData);
                editing.edit_marked(emptied, marks, &mut |done| part(0.5, 0.6, done))?;
                let filled = &edit(fill(smoothing, true));
                let again = editing.edit_marked(filled, marks, &mut |done| part(0.6, 0.8, done))?;
                empty = again.out_of_reach;
            }
            TakenOff {
                pixels: edited.pixels,
                empty,
            }
        }
        Under::NoData => {
            let edited = editing.edit_marked(&edit(Change::NoData), marks, &mut |done| {
                part(0.0, 0.8, done)
            })?;
            TakenOff {
                pixels: edited.pixels,
                empty: edited.pixels,
            }
        }
    };
    editing.save_as(result, how.overwrite, how.record, &mut |done| {
        part(0.8, 1.0, done)
    })?;
    Ok(taken_off)
}
