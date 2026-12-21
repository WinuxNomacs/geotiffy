//! Where water runs over a whole layer: the heights with their hollows filled, the direction of flow from each cell, and the
//! area that drains through it. Worked out at full detail on a layer of any size, a tile at a time: the tiles pass only what
//! lies along their edges to each other, and wait between the steps in memory or, past a bound, in files.

mod directions;
mod drained;
mod fill;
mod layout;
mod store;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::ffi::CString;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::thread;

use gdal::raster::{Buffer, GdalType, RasterCreationOptions};
use gdal::{Dataset, DriverManager};

use crate::areas::PixelAreas;
use crate::compute::{join_all, succeeded};
use crate::engine;
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};
use crate::new_file::NewFile;
use crate::raster::{BandInfo, Raster, Window};
use crate::relief::Ground;
use directions::{Framed, NO_DATA};
use drained::DrainEdge;
use fill::Edge;
use layout::{Layout, ring_index, ring_length};
use store::Store;

/// The direction of flow of a cell that water leaves the layer from, or runs into ground without heights from.
pub const FLOWS_OUT: u8 = directions::OUT;

/// The side of the tiles, in cells. Each takes some tens of megabytes while it is worked on.
const TILE: usize = 1024;
/// The most bytes of tiles that wait in memory between the steps. The others wait in files.
const MOST_KEPT: usize = 512 * 1024 * 1024;
/// The most tiles worked on at once, each in a thread of its own.
const MOST_THREADS: usize = 8;

/// The direction of flow of a cell without data, in the file of directions.
pub const NO_DIRECTION: u8 = NO_DATA;

/// The files to make. At least one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlowFiles {
    /// The heights with their hollows filled.
    pub filled: Option<PathBuf>,
    /// The direction of flow from each cell: 1 to the east, 2 to the south-east, 4 to the south, and so on clockwise to 128 to
    /// the north-east; [`FLOWS_OUT`] where water leaves the layer or runs into ground without heights; [`NO_DIRECTION`]
    /// without data.
    pub directions: Option<PathBuf>,
    /// The area that drains through each cell, its own included.
    pub drained: Option<PathBuf>,
}

impl FlowFiles {
    fn all(&self) -> impl Iterator<Item = &Path> {
        [&self.filled, &self.directions, &self.drained]
            .into_iter()
            .filter_map(|it| it.as_deref())
    }
}

/// What was found on the way.
#[derive(Debug, Clone, PartialEq)]
pub struct Flow {
    /// How many cells filling raised.
    pub raised: u64,
    /// The most that a cell was raised, in the unit of the heights.
    pub deepest: f64,
    /// The largest area that drains through one cell, when the drained area was asked for. In square metres, or in square
    /// units of the raster when `in_metres` is false.
    pub largest_drained: Option<f64>,
    pub in_metres: bool,
    /// How many tiles the layer was worked out in.
    pub tiles: usize,
}

/// What is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Wanted {
    filled: bool,
    directions: bool,
    drained: bool,
}

/// Reads the heights of a window: not a number without data.
trait Source {
    fn read(&mut self, window: Window) -> Result<Vec<f64>>;
}

/// Takes the results, a window at a time.
trait Sink {
    fn filled(&mut self, window: Window, values: &[f64]) -> Result<()>;
    fn directions(&mut self, window: Window, values: &[u8]) -> Result<()>;
    fn drained(&mut self, window: Window, values: &[f64]) -> Result<()>;
}

/// How long the steps between cells are, and how large the cells are.
struct Measures {
    /// For each row, the length of a step to the next column and to the next row.
    lengths: Vec<(f64, f64)>,
    areas: PixelAreas,
}

impl Raster {
    /// Fills the hollows of the heights in `band`, counted from 1, finds the direction of flow from each cell and the area
    /// that drains through it, and writes the files asked for. `overwrite` allows them to replace files that are there.
    pub fn flow(
        &self,
        band: usize,
        files: &FlowFiles,
        overwrite: bool,
        on_progress: OnProgress,
    ) -> Result<Flow> {
        let about = self.number_band(band)?;
        let wanted = Wanted {
            filled: files.filled.is_some(),
            directions: files.directions.is_some(),
            drained: files.drained.is_some(),
        };
        let paths: Vec<&Path> = files.all().collect();
        let Some(first) = paths.first() else {
            return Err(Error::new("give at least one file to make"));
        };
        for (index, path) in paths.iter().enumerate() {
            let same = paths[index + 1..]
                .iter()
                .any(|other| std::path::absolute(other).ok() == std::path::absolute(path).ok());
            if same {
                return Err(Error::new(format!(
                    "{} is given for two of the files",
                    path.display()
                )));
            }
        }
        let info = self.info();
        let layout = Layout::new(info.width, info.height, (TILE, TILE));
        let measures = Measures::of(self);
        let mut sink = Files::create(self, about, files, overwrite)?;
        let beside = std::path::absolute(first)
            .ok()
            .and_then(|it| it.parent().map(Path::to_owned))
            .unwrap_or_default();
        let mut store = Store::new(&beside, MOST_KEPT);
        let mut source = Heights {
            raster: self,
            band,
            about,
        };
        let mut flow = run(
            &layout,
            &mut source,
            &measures,
            wanted,
            &mut sink,
            &mut store,
            on_progress,
        )?;
        sink.finish()?;
        flow.in_metres = measures.areas.in_metres();
        Ok(flow)
    }
}

impl Measures {
    fn of(raster: &Raster) -> Self {
        let ground = Ground::of(raster);
        let height = raster.info().height;
        let lengths = (0..height)
            .map(|row| ground.steps(row as f64 + 0.5, (1.0, 1.0)).lengths())
            .collect();
        Measures {
            lengths,
            areas: PixelAreas::of(raster),
        }
    }

    fn areas(&self, window: Window) -> Vec<f64> {
        let mut areas = Vec::with_capacity(window.width * window.height);
        let mut row = Vec::new();
        for y in window.y..window.y + window.height {
            self.areas.row(y, window.x, window.width, &mut row);
            areas.extend_from_slice(&row);
        }
        areas
    }
}

struct Heights<'a> {
    raster: &'a Raster,
    band: usize,
    about: &'a BandInfo,
}

impl Source for Heights<'_> {
    fn read(&mut self, window: Window) -> Result<Vec<f64>> {
        let info = self.raster.info();
        let (across, down) = (window.width, window.height);
        let values = self.raster.read(self.band, window, across, down)?;
        let opacity = match info.opacity_band == Some(self.band) {
            true => None,
            false => self.raster.opacity(window, across, down)?,
        };
        let (times, plus) = self.about.conversion;
        let heights = (values.iter().enumerate()).map(|(index, &value)| {
            let is_hidden = (opacity.as_ref()).is_some_and(|opacity| opacity[index] == 0.0);
            match is_hidden || self.about.is_missing(value) {
                true => f64::NAN,
                false => value * times + plus,
            }
        });
        Ok(heights.collect())
    }
}

/// Works on tiles in threads of their own, a few at a time: `read` and `done` in this one, in the order of the tiles.
fn in_turn<I: Send, O: Send>(
    count: usize,
    mut read: impl FnMut(usize) -> Result<I>,
    work: impl Fn(usize, I) -> Result<O> + Sync,
    mut done: impl FnMut(usize, O) -> Result<()>,
) -> Result<()> {
    let threads = thread::available_parallelism()
        .map_or(1, NonZero::get)
        .clamp(1, MOST_THREADS);
    let mut tile = 0;
    while tile < count {
        let end = (tile + threads).min(count);
        let mut inputs = Vec::with_capacity(end - tile);
        for index in tile..end {
            inputs.push((index, read(index)?));
        }
        let work = &work;
        let outputs = match inputs.len() {
            1 => {
                let (index, input) = inputs.pop().expect("there is one");
                vec![(index, work(index, input))]
            }
            _ => thread::scope(|scope| {
                let threads = (inputs.into_iter())
                    .map(|(index, input)| scope.spawn(move || (index, work(index, input))))
                    .collect();
                join_all(threads)
            }),
        };
        for (index, output) in outputs {
            done(index, output?)?;
        }
        tile = end;
    }
    Ok(())
}

/// The height of a cell along the edge of a tile once the hollows are filled.
fn filled_edge(
    edge: &Edge,
    labels: &fill::Labels,
    levels: &[f64],
    tile: usize,
    index: usize,
) -> f64 {
    let height = edge.heights[index];
    match height.is_nan() {
        true => f64::NAN,
        false => height.max(levels[labels.of(tile, edge.labels[index])]),
    }
}

/// The heights of the cells next to a tile, from the edges of the tiles around it.
fn frame<'a>(
    layout: &'a Layout,
    tile: usize,
    height_at: impl Fn(usize, usize) -> f64 + 'a,
) -> impl Fn(isize, isize) -> f64 + 'a {
    let window = layout.window(tile);
    move |x, y| {
        let cell = (
            window.x.checked_add_signed(x),
            window.y.checked_add_signed(y),
        );
        let (Some(x), Some(y)) = cell else {
            return f64::NAN;
        };
        if x >= layout.width || y >= layout.height {
            return f64::NAN;
        }
        let (other, x, y) = layout.find((x, y));
        let size = layout.window(other);
        let index = ring_index((x, y), size.width, size.height)
            .expect("a cell next to a tile lies along the edge of its own");
        height_at(other, index)
    }
}

/// How far the work has come.
struct Steps {
    done: usize,
    all: usize,
}

impl Steps {
    fn next(&mut self, on_progress: OnProgress) -> Result<()> {
        self.done += 1;
        report(on_progress, self.done, self.all)
    }
}

fn run(
    layout: &Layout,
    source: &mut dyn Source,
    measures: &Measures,
    wanted: Wanted,
    sink: &mut dyn Sink,
    store: &mut Store,
    on_progress: OnProgress,
) -> Result<Flow> {
    let count = layout.count();
    let flows = wanted.directions || wanted.drained;
    let mut steps = Steps {
        done: 0,
        all: count * (2 + usize::from(flows) + usize::from(wanted.drained)),
    };
    let store = RefCell::new(store);

    // Each tile filled from its own edge.
    let mut edges = Vec::with_capacity(count);
    let mut counts = Vec::with_capacity(count);
    let mut passes = Vec::with_capacity(count);
    in_turn(
        count,
        |tile| source.read(layout.window(tile)),
        |tile, heights| {
            let window = layout.window(tile);
            let flooded = fill::flood(&heights, window.width, window.height);
            let edge = flooded.edge(&heights, window.width, window.height);
            let mut bytes = Vec::new();
            store::from_heights(&flooded.fill, &mut bytes);
            store::from_labels(&flooded.labels, &mut bytes);
            Ok((edge, flooded.count, flooded.passes, bytes))
        },
        |tile, (edge, count, within, bytes)| {
            edges.push(edge);
            counts.push(count);
            passes.push(within);
            store.borrow_mut().put(tile, bytes)?;
            steps.next(&mut *on_progress)
        },
    )?;
    let (labels, levels) = fill::levels(layout, &edges, &counts, passes);

    // The filled heights, and the level ground along the edges of the tiles.
    let mut flow = Flow {
        raised: 0,
        deepest: 0.0,
        largest_drained: None,
        in_metres: false,
        tiles: count,
    };
    let mut flat_edges = Vec::with_capacity(count);
    in_turn(
        count,
        |tile| {
            let window = layout.window(tile);
            let heights = source.read(window)?;
            let bytes = store.borrow_mut().take(tile)?;
            Ok((heights, bytes))
        },
        |tile, (heights, bytes)| {
            let window = layout.window(tile);
            let cells = window.width * window.height;
            let fill = store::heights(&bytes[..cells * 8]);
            let own = store::labels(&bytes[cells * 8..]);
            let mut raised = 0u64;
            let mut deepest = 0.0f64;
            let filled: Vec<f64> = (0..cells)
                .map(|cell| {
                    let height = heights[cell];
                    if height.is_nan() {
                        return f64::NAN;
                    }
                    let filled = fill[cell].max(levels[labels.of(tile, own[cell])]);
                    if filled > height {
                        raised += 1;
                        deepest = deepest.max(filled - height);
                    }
                    filled
                })
                .collect();
            let flat_edge = flows.then(|| {
                let around = frame(layout, tile, |other, index| {
                    filled_edge(&edges[other], &labels, &levels, other, index)
                });
                let framed = Framed::new(&filled, window.width, window.height, around);
                let flats = directions::flats(&framed);
                directions::flat_edge(&framed, &flats).0
            });
            Ok((filled, raised, deepest, flat_edge))
        },
        |tile, (filled, raised, deepest, flat_edge)| {
            flow.raised += raised;
            flow.deepest = flow.deepest.max(deepest);
            if wanted.filled {
                sink.filled(layout.window(tile), &filled)?;
            }
            if let Some(flat_edge) = flat_edge {
                flat_edges.push(flat_edge);
                let mut bytes = Vec::new();
                store::from_heights(&filled, &mut bytes);
                store.borrow_mut().put(tile, bytes)?;
            }
            steps.next(&mut *on_progress)
        },
    )?;
    if !flows {
        return Ok(flow);
    }
    drop(edges);
    let crossings = directions::crossings(layout, &flat_edges);

    // The directions, and what each tile gathers by itself.
    let mut drain_edges: Vec<DrainEdge> = Vec::with_capacity(count);
    in_turn(
        count,
        |tile| store.borrow_mut().take(tile),
        |tile, bytes| {
            let window = layout.window(tile);
            let filled = store::heights(&bytes);
            let around = frame(layout, tile, |other, index| {
                flat_edges[other].heights[index]
            });
            let framed = Framed::new(&filled, window.width, window.height, around);
            let flats = directions::flats(&framed);
            let exits = directions::exits(layout, &flat_edges, (&crossings.0, &crossings.1), tile);
            let lengths = &measures.lengths[window.y..window.y + window.height];
            let found = directions::directions(&framed, &flats, lengths, &exits);
            let drain_edge = match wanted.drained {
                true => {
                    let mut gathered = measures.areas(window);
                    let order =
                        drained::gather(&found, window.width, window.height, &mut gathered)?;
                    Some(drained::drain_edge(
                        &found,
                        &gathered,
                        &order,
                        window.width,
                        window.height,
                    ))
                }
                false => None,
            };
            Ok((found, drain_edge))
        },
        |tile, (found, drain_edge)| {
            if wanted.directions {
                sink.directions(layout.window(tile), &found)?;
            }
            if let Some(drain_edge) = drain_edge {
                drain_edges.push(drain_edge);
                store.borrow_mut().put(tile, found)?;
            }
            steps.next(&mut *on_progress)
        },
    )?;
    if !wanted.drained {
        return Ok(flow);
    }
    drop(flat_edges);
    let inflows = drained::inflows(layout, &drain_edges)?;
    drop(drain_edges);

    // The area that drains through each cell, with what flows into the tile.
    let mut largest = 0.0f64;
    in_turn(
        count,
        |tile| store.borrow_mut().take(tile),
        |tile, found| {
            let window = layout.window(tile);
            let mut gathered = measures.areas(window);
            for (index, &inflow) in inflows[tile].iter().enumerate() {
                let (x, y) = layout::ring_cell(index, window.width, window.height);
                gathered[y * window.width + x] += inflow;
            }
            drained::gather(&found, window.width, window.height, &mut gathered)?;
            Ok(gathered)
        },
        |tile, gathered| {
            largest = gathered
                .iter()
                .copied()
                .filter(|it| !it.is_nan())
                .fold(largest, f64::max);
            sink.drained(layout.window(tile), &gathered)?;
            steps.next(&mut *on_progress)
        },
    )?;
    debug_assert!(inflows.iter().zip(0..).all(|(it, tile)| {
        let window = layout.window(tile);
        it.len() == ring_length(window.width, window.height)
    }));
    flow.largest_drained = Some(largest);
    Ok(flow)
}

/// A file being written. The dataset is closed before the unfinished file is deleted.
struct Made {
    dataset: Dataset,
    new: NewFile,
}

/// The files being written.
struct Files {
    /// With whether it holds 64-bit numbers.
    filled: Option<(Made, bool)>,
    directions: Option<Made>,
    drained: Option<Made>,
}

fn options(predictor: &str) -> RasterCreationOptions {
    RasterCreationOptions::from_iter([
        "TILED=YES",
        "COMPRESS=DEFLATE",
        predictor,
        "BIGTIFF=IF_SAFER",
    ])
}

impl Files {
    fn create(
        raster: &Raster,
        about: &BandInfo,
        files: &FlowFiles,
        overwrite: bool,
    ) -> Result<Self> {
        let sources = [raster.info().path.as_path()];
        let made = |path: &Path, kind: Kind| -> Result<Made> {
            let new = NewFile::create(path, &sources, overwrite)
                .map_err(|error| error.context(format_args!("cannot write {}", path.display())))?;
            let dataset = create(raster, &new, kind)?;
            Ok(Made { dataset, new })
        };
        let precise = matches!(
            about.data_type.as_str(),
            "Float64" | "Int32" | "UInt32" | "Int64" | "UInt64"
        );
        let filled = match &files.filled {
            Some(path) => {
                let made = made(path, if precise { Kind::F64 } else { Kind::F32 })?;
                let band = made.dataset.rasterband(1)?;
                if let Some(unit) = about.unit.as_deref().filter(|it| !it.is_empty()) {
                    let unit = CString::new(unit)
                        .map_err(|_| Error::new("the unit of the heights has no name"))?;
                    // SAFETY: the handle belongs to the band, and GDAL copies the text.
                    succeeded(unsafe {
                        gdal_sys::GDALSetRasterUnitType(band.c_rasterband(), unit.as_ptr())
                    })?;
                }
                Some((made, precise))
            }
            None => None,
        };
        let directions = files
            .directions
            .as_deref()
            .map(|path| made(path, Kind::U8))
            .transpose()?;
        let drained = files
            .drained
            .as_deref()
            .map(|path| made(path, Kind::F32))
            .transpose()?;
        Ok(Files {
            filled,
            directions,
            drained,
        })
    }

    fn finish(self) -> Result<()> {
        let mut closed = Vec::new();
        let all = [
            self.filled.map(|(made, _)| made),
            self.directions,
            self.drained,
        ];
        for Made { dataset, new } in all.into_iter().flatten() {
            dataset.close()?;
            if let Some(error) = engine::failure() {
                return Err(error);
            }
            closed.push(new);
        }
        for new in closed {
            new.finish()?;
        }
        Ok(())
    }
}

/// The kind of number a file holds.
#[derive(Clone, Copy)]
enum Kind {
    U8,
    F32,
    F64,
}

fn create(raster: &Raster, new: &NewFile, kind: Kind) -> Result<Dataset> {
    engine::forget_error();
    let info = raster.info();
    let driver = DriverManager::get_driver_by_name("GTiff")?;
    let (width, height) = (info.width, info.height);
    let created = match kind {
        Kind::U8 => driver.create_with_band_type_with_options::<u8, _>(
            new.path(),
            width,
            height,
            1,
            &options("PREDICTOR=2"),
        ),
        Kind::F32 => driver.create_with_band_type_with_options::<f32, _>(
            new.path(),
            width,
            height,
            1,
            &options("PREDICTOR=3"),
        ),
        Kind::F64 => driver.create_with_band_type_with_options::<f64, _>(
            new.path(),
            width,
            height,
            1,
            &options("PREDICTOR=3"),
        ),
    };
    let mut dataset = created.map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
    if let Some(transform) = raster.transform() {
        dataset.set_geo_transform(&transform)?;
    }
    if let Some(crs) = &info.crs {
        dataset.set_spatial_ref(&crs.reference()?)?;
    }
    let mut band = dataset.rasterband(1)?;
    band.set_no_data_value(Some(match kind {
        Kind::U8 => f64::from(NO_DATA),
        Kind::F32 | Kind::F64 => f64::NAN,
    }))?;
    Ok(dataset)
}

fn write<T: GdalType + Copy>(dataset: &Dataset, window: Window, values: Vec<T>) -> Result<()> {
    let mut band = dataset.rasterband(1)?;
    let size = (window.width, window.height);
    band.write(
        (window.x as isize, window.y as isize),
        size,
        &mut Buffer::new(size, values),
    )?;
    Ok(())
}

impl Sink for Files {
    fn filled(&mut self, window: Window, values: &[f64]) -> Result<()> {
        let Some((made, precise)) = &self.filled else {
            return Ok(());
        };
        match precise {
            true => write(&made.dataset, window, values.to_vec()),
            false => write(
                &made.dataset,
                window,
                values.iter().map(|&it| it as f32).collect(),
            ),
        }
    }

    fn directions(&mut self, window: Window, values: &[u8]) -> Result<()> {
        match &self.directions {
            Some(made) => write(&made.dataset, window, values.to_vec()),
            None => Ok(()),
        }
    }

    fn drained(&mut self, window: Window, values: &[f64]) -> Result<()> {
        match &self.drained {
            Some(made) => write(
                &made.dataset,
                window,
                values.iter().map(|&it| it as f32).collect(),
            ),
            None => Ok(()),
        }
    }
}
