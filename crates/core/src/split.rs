//! Writing a raster as a folder of GeoTIFF tiles, which open again as one: see [`crate::TiledRaster`].

use std::fs::OpenOptions;
use std::path::Path;

use crate::convert::{
    ConvertOptions, Outlook, Plan, STRICT_JPEG, about_making, as_they_are, check_can_be_computed,
    several,
};
use crate::engine::Setting;
use crate::error::{Error, Result};
use crate::formats::RasterFormat;
use crate::job::OnProgress;
use crate::made_by::Setting as Said;
use crate::new_file::NewFolder;
use crate::parts::Parts;
use crate::raster::{Raster, Window};
use crate::sheets::{Joining, Sheet};
use crate::tiled::MOST_TILES;

/// The side of a tile that suits most uses, in pixels.
pub const USUAL_TILE: usize = 5000;

/// Smaller ones are of no use to anyone.
pub const SMALLEST_TILE: usize = 16;

/// How a result is cut into tiles. They are counted from the top left corner, so those at the right and at the bottom can be
/// smaller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tiling {
    /// The side of a tile, in pixels of the result.
    pub side: usize,
    /// What the names of the files begin with. The name of the source without one.
    pub name: Option<String>,
}

/// What was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilesMade {
    pub tiles: usize,
    /// Tiles in which no pixel holds data, for which no file is written.
    pub empty: usize,
}

impl Tiling {
    /// Tiles with sides of so many pixels.
    pub fn of(side: usize) -> Tiling {
        Tiling { side, name: None }
    }

    /// How many tiles across and down a result has, those without data included. Fails when they are too many or too small.
    pub fn count(&self, result: &Outlook) -> Result<(usize, usize)> {
        self.count_of((result.width, result.height))
    }

    fn count_of(&self, (width, height): (usize, usize)) -> Result<(usize, usize)> {
        if self.side < SMALLEST_TILE {
            return Err(Error::new(format!(
                "the side of a tile must be {SMALLEST_TILE} pixels or more"
            )));
        }
        let count = (width.div_ceil(self.side), height.div_ceil(self.side));
        match count.0.saturating_mul(count.1) {
            ..=MOST_TILES => Ok(count),
            tiles => Err(Error::new(format!(
                "these would be {tiles} tiles, and at most {MOST_TILES} can be opened as one: choose larger ones"
            ))),
        }
    }
}

/// Writes a folder of tiles made from `source` as [`crate::convert`] would make one file. Every tile is checked, and the folder
/// takes its name when all are written, which cannot be that of a file, such as `site.tif`. One that holds anything is never replaced, whatever the options say.
pub fn convert_split(
    source: &Raster,
    folder: &Path,
    split: &Tiling,
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<TilesMade> {
    make(&[source], None, folder, split, options, on_progress).map_err(|error| {
        let source = source.info().path.display();
        let doing = format_args!("cannot split {source} into tiles in {}", folder.display());
        about_making(error, doing)
    })
}

/// The same for what [`crate::join`] would make from several.
pub fn join_split(
    sources: &[Raster],
    joining: Joining,
    folder: &Path,
    split: &Tiling,
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<TilesMade> {
    (several(sources))
        .and_then(|sources| make(&sources, Some(joining), folder, split, options, on_progress))
        .map_err(|error| {
            let doing = format_args!("cannot write the files as tiles in {}", folder.display());
            about_making(error, doing)
        })
}

fn make(
    sources: &[&Raster],
    joining: Option<Joining>,
    folder: &Path,
    split: &Tiling,
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<TilesMade> {
    if RasterFormat::of(folder).is_ok() {
        return Err(Error::new(
            "tiles become a folder, and this is the name of a file",
        ));
    }
    let options = &options.for_format(RasterFormat::GeoTiff)?;
    let name = match &split.name {
        Some(name) => name.clone(),
        None => {
            let stem = sources[0].info().path.file_stem().unwrap_or_default();
            stem.to_string_lossy().into_owned()
        }
    };
    check_name(&name)?;
    let new = NewFolder::create(folder)?;
    // As for one file: damage that a picture viewer passes over must not get into the result.
    let _damage = Setting::set(STRICT_JPEG, "YES");
    let _mask = Setting::set(c"GDAL_TIFF_INTERNAL_MASK", "YES");
    let mut plan = Plan::new(sources, joining, options)?;
    let (width, height) = (plan.window.width, plan.window.height);
    let count = split.count_of((width, height))?;
    if !(plan.transform).is_some_and(|grid| grid[2] == 0.0 && grid[4] == 0.0) {
        return Err(Error::new(
            "the file does not say where it lies, or is turned, so its tiles could not be put together again",
        ));
    }
    let recording = options.record.then(|| {
        let tool = match joining {
            None => "convert",
            Some(Joining::OnTop) => "merge",
            Some(Joining::AsBands) => "stack",
        };
        let said = Said {
            name: "Split into tiles of".to_owned(),
            value: format!("{0} x {0} pixels", split.side),
        };
        options.recording(tool, sources).with_all(vec![said])
    });
    let tiles = Tiles {
        new: &new,
        name: &name,
        side: split.side,
        count,
        options,
    };
    let made = if plan.computed.is_none() {
        plan.recording = recording;
        tiles.write(&plan, on_progress)?
    } else {
        // What stands for no data, and the range that is stretched, follow from all pixels, and have to be those of every tile.
        plan.check_free(new.free_space(), options.compression)?;
        let path = new.aside("geotiffy-pixels");
        plan.write_aside_as(&path, &mut |done| on_progress(done * 0.5))?;
        let pixels = Raster::open(&path)?;
        let mut plan = Plan::new(&[&pixels], None, &as_they_are(options))?;
        plan.recording = recording;
        tiles.write(&plan, &mut |done| on_progress(0.5 + done * 0.5))?
    };
    if made.tiles == 0 {
        return Err(Error::new("no pixel of it holds data"));
    }
    new.finish()?;
    Ok(made)
}

/// Every system has to take the name, since tiles are made to be passed on.
fn check_name(name: &str) -> Result<()> {
    let is_possible = |it: char| !it.is_control() && !r#"<>:"/\|?*"#.contains(it);
    match !name.trim().is_empty() && name.chars().all(is_possible) {
        true => Ok(()),
        false => Err(Error::new(format!(
            "the names of files cannot begin with {name:?}"
        ))),
    }
}

struct Tiles<'a> {
    new: &'a NewFolder,
    name: &'a str,
    side: usize,
    /// Across and down.
    count: (usize, usize),
    options: &'a ConvertOptions,
}

impl Tiles<'_> {
    /// Its column and row, counted from 1 from the top left, with as many digits as the last ones have, so that files sort by them.
    fn file_name(&self, column: usize, row: usize) -> String {
        let digits = |count: usize| count.to_string().len();
        format!(
            "{}_c{:0across$}_r{:0down$}.tif",
            self.name,
            column + 1,
            row + 1,
            across = digits(self.count.0),
            down = digits(self.count.1),
        )
    }

    /// `plan` is one that only stores pixels in another way.
    fn write(&self, plan: &Plan, on_progress: OnProgress) -> Result<TilesMade> {
        let (width, height) = (plan.window.width, plan.window.height);
        let all = self.count.0 * self.count.1;
        let mut made = TilesMade { tiles: 0, empty: 0 };
        let hiding = Hiding::of(plan)?;
        for row in 0..self.count.1 {
            for column in 0..self.count.0 {
                let (x, y) = (column * self.side, row * self.side);
                let part = Window {
                    x,
                    y,
                    width: self.side.min(width - x),
                    height: self.side.min(height - y),
                };
                let before = made.tiles + made.empty;
                let on_part = &mut |done| on_progress((before as f64 + done) / all as f64);
                if let Some(hiding) = &hiding
                    && hiding.hides_all(plan, part)?
                {
                    made.empty += 1;
                    crate::job::report(on_part, 1, 1)?;
                    continue;
                }
                let file = self.new.path().join(self.file_name(column, row));
                plan.copy_part(part, &file, self.options, on_part)?;
                // On the disk before the folder has its name, as for one file.
                (OpenOptions::new().read(true).write(true).open(&file))
                    .and_then(|file| file.sync_all())
                    .map_err(|error| Error::new(error.to_string()))?;
                made.tiles += 1;
            }
        }
        Ok(made)
    }
}

/// What can say that a pixel holds no data.
struct Hiding<'a>(Sheet<'a>);

impl<'a> Hiding<'a> {
    /// `None` when every pixel holds data.
    fn of(plan: &Plan<'a>) -> Result<Option<Self>> {
        let source = plan.source;
        let opacity = source.hiding_band();
        let colours: Vec<usize> = (plan.picked.iter().copied())
            .filter(|&band| Some(band) != opacity)
            .collect();
        // The values of others cannot be looked at one by one.
        if colours.is_empty() || check_can_be_computed(source).is_err() {
            return Ok(None);
        }
        let slots = (0..colours.len()).collect();
        let sheet = Sheet::new(source, colours, slots, opacity);
        let can_hide = opacity.is_some()
            || source.info().has_mask
            || sheet.has_fractions()
            || sheet.bands().any(|band| band.nodata.is_some());
        Ok(can_hide.then_some(Hiding(sheet)))
    }

    fn hides_all(&self, plan: &Plan, part: Window) -> Result<bool> {
        let block = plan.source.info().bands[plan.picked[0] - 1].block_size;
        let mut values = Vec::new();
        for window in Parts::of(part.width, part.height, block).windows() {
            let window = Window {
                x: plan.window.x + part.x + window.x,
                y: plan.window.y + part.y + window.y,
                ..window
            };
            self.0.read(window, &mut values)?;
            let colours = self.0.colours.len() * window.width * window.height;
            if values[..colours].iter().any(|value| !value.is_nan()) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
