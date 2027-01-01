//! Where the ground is soft, such as a lawn, told from paving and roofs by how green it is in a picture. Tried on the orthophoto of a
//! drone survey in summer on 2026-12-31, where the two lay far apart. Grass that is dry, and bare soil, are not green.

use std::path::Path;

use crate::error::{Error, Result};
use crate::formula::Named;
use crate::ground::Cells;
use crate::indices::{Index, Part, index_formula};
use crate::job::OnProgress;
use crate::new_file::NewFile;
use crate::raster::Raster;

/// How wide the cells are that are green or not, in metres, unless the pixels are larger.
const CELL: f64 = 0.25;
/// How green soft ground is at least, as [`Index::Exg`] measures it: between paving, near 0, and grass, from about 0.1 on.
pub const GREEN: f64 = 0.05;

/// Writes a GeoTIFF file with 1 where a picture in colour is at least so green, 0 elsewhere and no data (255) where it shows
/// nothing, on cells of about 25 cm. The crown of a tree is green too, whatever lies under it.
pub fn write_soft_ground(
    picture: &Raster,
    green: f64,
    result: &Path,
    overwrite: bool,
    on_progress: OnProgress,
) -> Result<()> {
    if !green.is_finite() {
        return Err(Error::new("how green soft ground is must be a number"));
    }
    let mut write = || {
        let new = NewFile::create(result, &[&picture.info().path], overwrite)?;
        let named = [Named {
            name: "picture",
            raster: picture,
        }];
        let bands = index_formula(Index::Exg, &named, &[], 1.0)
            .map_err(|error| error.context("soft ground is told by colour"))?
            .bands;
        let cells = Cells::at_most(picture, CELL)?;
        // How much more green than red and blue, and how much there is of all.
        let (mut more, mut all) = (vec![0.0; cells.count()], vec![0.0; cells.count()]);
        let mut seen = vec![0u32; cells.count()];
        let share = 0.95 / bands.len() as f64;
        for (index, (part, _, band)) in bands.into_iter().enumerate() {
            let times = if part == Part::Green { 2.0 } else { -1.0 };
            let on_progress = &mut |done: f64| on_progress((index as f64 + done) * share);
            cells.gather(picture, band, on_progress, &mut |cell, value| {
                more[cell] += times * value;
                all[cell] += value;
                seen[cell] += 1;
            })?;
        }
        let marks = (0..cells.count()).map(|cell| match seen[cell] {
            0 => Cells::NO_MARK,
            // Black is not green.
            _ => u8::from(all[cell] > 0.0 && more[cell] / all[cell] >= green),
        });
        cells.write_marks(marks.collect(), picture, new.path())?;
        new.finish()
    };
    write().map_err(|error| error.context(format_args!("cannot write {}", result.display())))
}
