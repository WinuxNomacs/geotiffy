//! Where water runs over a whole layer: the heights with their hollows filled, the direction of flow from each cell, and the
//! area that drains through it. Worked out at full detail on a layer of any size, a tile at a time: the tiles pass only what
//! lies along their edges to each other, and wait between the steps in memory or, past a bound, in files.

mod basins;
mod directions;
mod drained;
mod field;
mod fill;
mod layout;
mod ponds;
mod rain;
mod store;
mod streams;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::ffi::CString;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::thread;

use gdal::raster::{Buffer, GdalType, RasterCreationOptions};
use gdal::vector::{Geometry, OGRFieldType, OGRwkbGeometryType};
use gdal::{Dataset, DriverManager};

use crate::areas::PixelAreas;
use crate::compute::{join_all, succeeded};
use crate::convert::ConvertOptions;
use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result};
use crate::features::refuse_unwritten_changes;
use crate::formats::RasterFormat;
use crate::job::{OnProgress, report};
use crate::lines::{Field, LineFile};
use crate::made_by::Recording;
use crate::new_file::{NewFile, given_twice};
use crate::placed::Affine;
use crate::polygonize::{MOST_POLYGONS, Polygonize, write_named_polygons};
use crate::raster::{BandInfo, Raster, Window};
use crate::relief::Ground;
use directions::{Framed, NO_DATA};
use drained::{DrainEdge, Graph};
use fill::Edge;
use layout::{Layout, ring_index, ring_length, ring_of};
use store::{Spread, Store};
use streams::{Link, Piece};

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

/// More lines of streams than this are refused unless more are allowed, as polygons are.
pub const MOST_STREAMS: usize = 1_000_000;

/// The columns of the lines of streams.
pub const STREAM_COLUMNS: [&str; 3] = ["strahler", "drains", "length"];

pub use ponds::{Holding, POND_COLUMNS, Pond, PondPlace};
pub(crate) use ponds::{Least, NEAR_BUILDING, Ponds, ROOF, Surroundings, UNSEEN, kind_of};
pub(crate) use rain::{Pool, RainTree};

pub(crate) use field::check_shapes;
pub use field::{Downhill, FlowField, Hollow, MOST_SNAP, MaskGrid, Watershed};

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
    /// Lines along the cells that drain at least `stream_area`, from one join to the next, with their order (Strahler, 1957),
    /// what drains through their last cell and their length: to GeoJSON, a Shapefile or a GeoPackage, by the ending.
    pub streams: Option<PathBuf>,
    /// The number of the basin of each cell, from 1: the land that drains to an outlet that drains at least `stream_area`.
    /// 0 elsewhere, which is no data.
    pub basins: Option<PathBuf>,
    /// A polygon around each basin, with its number: to GeoJSON, a Shapefile or a GeoPackage.
    pub basin_outlines: Option<PathBuf>,
    /// The least area that streams drain, in square metres, or in square units of the raster when its areas are not in
    /// metres. Without it, [`Raster::stream_area`].
    pub stream_area: Option<f64>,
    /// More lines of streams are refused. Without it, [`MOST_STREAMS`].
    pub most_streams: Option<usize>,
    /// Whether the rasters record how they were made: the tool, its settings in words, the date and the file read, by name.
    pub record: bool,
}

impl FlowFiles {
    /// The files asked for.
    pub fn all(&self) -> impl Iterator<Item = &Path> {
        [
            &self.filled,
            &self.directions,
            &self.drained,
            &self.streams,
            &self.basins,
            &self.basin_outlines,
        ]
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
    /// How many lines of streams were written.
    pub streams: Option<usize>,
    /// The highest order of a stream.
    pub highest_order: Option<u32>,
    /// How many basins there are.
    pub basins: Option<usize>,
    /// How many polygons were drawn around them.
    pub outlines: Option<usize>,
    /// The least area that streams drain, when streams or basins were asked for, in the unit of `largest_drained`.
    pub stream_area: Option<f64>,
}

/// What is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Wanted {
    filled: bool,
    directions: bool,
    drained: bool,
    streams: bool,
    basins: bool,
    /// The least area that streams drain, and that the outlet of a basin drains.
    least: f64,
    /// The most lines of streams.
    most_lines: usize,
}

impl Wanted {
    /// Whether the area that drains through each cell is worked out.
    fn gathers(&self) -> bool {
        self.drained || self.streams || self.basins
    }

    /// Whether streams or basins are, which take one more step.
    fn follows(&self) -> bool {
        self.streams || self.basins
    }
}

/// Reads the heights of a window: not a number without data.
trait Source {
    fn read(&mut self, window: Window) -> Result<Vec<f64>>;
}

/// Takes the results, a window at a time.
trait Sink {
    /// The heights with their hollows filled, after those read.
    fn filled(&mut self, window: Window, heights: &[f64], values: &[f64]) -> Result<()>;
    fn directions(&mut self, window: Window, values: &[u8]) -> Result<()>;
    fn drained(&mut self, window: Window, values: &[f64]) -> Result<()>;
    /// The number of the basin of each cell, 0 for none.
    fn basins(&mut self, window: Window, values: &[u32]) -> Result<()>;
    /// Writes the lines of the streams, whose cells are numbered row by row in the layer, and returns how many were written.
    fn streams(&mut self, links: &[Link], cells: &mut Spread) -> Result<usize>;
    /// How water runs between the tiles, once the area drained is worked out over them.
    fn graph(&mut self, _graph: &Graph) {}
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
        let least = match files.stream_area {
            Some(area) if area.is_finite() && area > 0.0 => area,
            Some(_) => {
                return Err(Error::new(
                    "the area that streams drain must be more than 0",
                ));
            }
            None => self.stream_area(),
        };
        let most_lines = files.most_streams.unwrap_or(MOST_STREAMS);
        if most_lines == 0 {
            return Err(Error::new(
                "the most lines of streams to allow is 1 or more",
            ));
        }
        let wanted = Wanted {
            filled: files.filled.is_some(),
            directions: files.directions.is_some(),
            drained: files.drained.is_some(),
            streams: files.streams.is_some(),
            basins: files.basins.is_some() || files.basin_outlines.is_some(),
            least,
            most_lines,
        };
        let paths: Vec<&Path> = files.all().collect();
        let Some(first) = paths.first() else {
            return Err(Error::new("give at least one file to make"));
        };
        if let Some(path) = given_twice(paths.iter().copied()) {
            return Err(Error::new(format!(
                "{} is given for two of the files",
                path.display()
            )));
        }
        let info = self.info();
        let layout = Layout::new(info.width, info.height, (TILE, TILE));
        let measures = Measures::of(self);
        let beside = std::path::absolute(first)
            .ok()
            .and_then(|it| it.parent().map(Path::to_owned))
            .unwrap_or_default();
        let sources = [self.info().path.as_path()];
        let outlines =
            match &files.basin_outlines {
                // Refused now rather than once the rest is done.
                Some(path) => Some(outline_file(path, &sources, overwrite).map_err(|error| {
                    error.context(format_args!("cannot write {}", path.display()))
                })?),
                None => None,
            };
        // Basins to draw polygons around, and no file of them asked for.
        let aside = match (&files.basins, &files.basin_outlines) {
            (None, Some(_)) => Some(
                tempfile::Builder::new()
                    .prefix("geotiffy-basins-")
                    .tempdir_in(&beside)
                    .map_err(|error| {
                        Error::new(format!("cannot write in {}: {error}", beside.display()))
                    })?,
            ),
            _ => None,
        };
        let basins = (files.basins.clone())
            .or_else(|| aside.as_ref().map(|it| it.path().join("basins.tif")));
        let recording = files.record.then(|| {
            (Recording::new("flow").reading(self))
                .with("Band", band.to_string())
                .with(
                    "Least area of a stream",
                    crate::identify::number_text(least),
                )
        });
        let mut sink = Files::create(
            self,
            about,
            files,
            basins.as_deref(),
            overwrite,
            recording.as_ref(),
        )?;
        let mut store = Store::new(&beside, MOST_KEPT);
        let mut source = Heights {
            raster: self,
            band,
            about,
        };
        // The polygons take a part of the time.
        let share = if outlines.is_some() { 0.8 } else { 1.0 };
        let mut flow = run(
            &layout,
            &mut source,
            &measures,
            wanted,
            &mut sink,
            &mut store,
            &mut |done| on_progress(done * share),
        )?;
        drop(store);
        sink.finish()?;
        flow.in_metres = measures.areas.in_metres();
        if let (Some(path), Some(basins)) = (&files.basin_outlines, &basins) {
            drop(outlines);
            let raster = Raster::open(basins)?;
            let how = Polygonize {
                with_corners: true,
                smallest: 1,
                most: MOST_POLYGONS,
            };
            let options = ConvertOptions {
                overwrite,
                made_from: vec![self.info().path.clone()],
                ..ConvertOptions::default()
            };
            let into = (path.as_path(), "basins");
            let polygons = write_named_polygons(&raster, 1, &how, into, &options, &mut |done| {
                on_progress(share + done * (1.0 - share))
            })?;
            flow.outlines = Some(polygons.polygons);
        }
        Ok(flow)
    }

    /// The least area that streams drain unless another is asked for: that of about 1000 cells, rounded to 1, 2 or 5 times a
    /// power of ten hectares. In square metres, or in square units of the raster when its areas are not in metres.
    pub fn stream_area(&self) -> f64 {
        let info = self.info();
        let mut cell = Vec::new();
        let areas = PixelAreas::of(self);
        areas.row(info.height / 2, info.width / 2, 1, &mut cell);
        let hectares = cell.first().copied().unwrap_or(1.0) * 1000.0 / 10_000.0;
        if !(hectares.is_finite() && hectares > 0.0) {
            return 10_000.0;
        }
        let power = 10f64.powf(hectares.log10().floor());
        let nearest = [1.0, 2.0, 5.0, 10.0]
            .into_iter()
            .map(|it| it * power)
            .min_by(|a, b| {
                (a / hectares)
                    .ln()
                    .abs()
                    .total_cmp(&(b / hectares).ln().abs())
            })
            .expect("there are some");
        nearest * 10_000.0
    }
}

/// Checks that polygons can be written there.
fn outline_file(path: &Path, sources: &[&Path], overwrite: bool) -> Result<NewFile> {
    let file = LineFile::named(path)?;
    if file == LineFile::Dxf {
        return Err(Error::new(
            "polygons are written to GeoJSON, a Shapefile or a GeoPackage",
        ));
    }
    NewFile::create_with(path, file.others(), sources, overwrite)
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
    let flows = wanted.directions || wanted.gathers();
    let mut steps = Steps {
        done: 0,
        all: count
            * (2 + usize::from(flows)
                + usize::from(wanted.gathers())
                + usize::from(wanted.follows())),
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
        streams: None,
        highest_order: None,
        basins: None,
        outlines: None,
        stream_area: None,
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
            Ok((heights, filled, raised, deepest, flat_edge))
        },
        |tile, (heights, filled, raised, deepest, flat_edge)| {
            flow.raised += raised;
            flow.deepest = flow.deepest.max(deepest);
            if wanted.filled {
                sink.filled(layout.window(tile), &heights, &filled)?;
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
            let drain_edge = match wanted.gathers() {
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
    if !wanted.gathers() {
        return Ok(flow);
    }
    drop(flat_edges);
    let graph = drained::inflows(layout, &drain_edges)?;
    sink.graph(&graph);
    let ends: Vec<Vec<u32>> = drain_edges.into_iter().map(|edge| edge.ends).collect();
    let inflows = &graph.inflows;

    // The area that drains through each cell, with what flows into the tile.
    let mut largest = 0.0f64;
    let least = wanted.least;
    // For each tile, whether a stream runs from each cell along its edge, and the outlets of basins.
    let mut edge_streams = Vec::with_capacity(count);
    let mut outlets = Vec::new();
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
            let followed = wanted.follows().then(|| {
                let streams: Vec<bool> = ring_of(&gathered, window.width, window.height)
                    .into_iter()
                    .map(|it| it >= least)
                    .collect();
                let outlets: Vec<u64> = (0..found.len())
                    .filter(|&cell| found[cell] == FLOWS_OUT && gathered[cell] >= least)
                    .map(|cell| basins::in_layer(layout, tile, cell))
                    .collect();
                let mut bytes = found.clone();
                store::from_heights(&gathered, &mut bytes);
                (streams, outlets, bytes)
            });
            Ok((gathered, followed))
        },
        |tile, (gathered, followed)| {
            largest = gathered
                .iter()
                .copied()
                .filter(|it| !it.is_nan())
                .fold(largest, f64::max);
            if wanted.drained {
                sink.drained(layout.window(tile), &gathered)?;
            }
            if let Some((streams, found, bytes)) = followed {
                edge_streams.push(streams);
                outlets.extend(found);
                store.borrow_mut().put(tile, bytes)?;
            }
            steps.next(&mut *on_progress)
        },
    )?;
    debug_assert!(inflows.iter().zip(0..).all(|(it, tile)| {
        let window = layout.window(tile);
        it.len() == ring_length(window.width, window.height)
    }));
    flow.largest_drained = Some(largest);
    if !wanted.follows() {
        return Ok(flow);
    }
    if largest < least {
        return Err(Error::new(format!(
            "streams are to drain at least {}, and no place drains that much: the most is {}",
            hectares(least),
            hectares(largest)
        )));
    }
    flow.stream_area = Some(least);

    // How many streams run into each cell along the edge of a tile from other tiles.
    let mut from_outside: Vec<Vec<u8>> =
        (graph.inflows.iter()).map(|it| vec![0; it.len()]).collect();
    for (tile, streams) in edge_streams.iter().enumerate() {
        for (index, _) in streams.iter().enumerate().filter(|(_, it)| **it) {
            let next = graph.onwards[graph.starts[tile] + index];
            if next == fill::NONE as usize {
                continue;
            }
            let other = graph.tile_of(next);
            if other != tile {
                from_outside[other][next - graph.starts[other]] += 1;
            }
        }
    }
    drop(edge_streams);
    let edge_outlets = match wanted.basins {
        true => basins::edge_outlets(layout, &graph, &ends),
        false => Vec::new(),
    };
    drop(ends);
    outlets.sort_unstable();
    if outlets.len() >= u32::MAX as usize {
        return Err(Error::new("there are too many basins to number"));
    }
    let outlets = basins::Outlets(outlets);

    // The basins, and the pieces of streams in each tile.
    let mut pieces: Vec<Piece> = Vec::new();
    let mut lines = 0usize;
    let mut kept_cells = vec![false; count];
    in_turn(
        count,
        |tile| store.borrow_mut().take(tile),
        |tile, bytes| {
            let window = layout.window(tile);
            let cells = window.width * window.height;
            let (found, gathered) = bytes.split_at(cells);
            let gathered = store::heights(gathered);
            let order = drained::order(found, window.width, window.height)?;
            let labels = wanted.basins.then(|| {
                let start = graph.starts[tile];
                let edge = &edge_outlets[start..start + graph.inflows[tile].len()];
                basins::label(
                    found,
                    (window.width, window.height),
                    &order,
                    edge,
                    &outlets,
                    |cell| basins::in_layer(layout, tile, cell),
                )
            });
            let traced = wanted.streams.then(|| {
                let lengths = &measures.lengths[window.y..window.y + window.height];
                streams::pieces(
                    found,
                    &gathered,
                    window,
                    layout.width,
                    tile,
                    least,
                    &from_outside[tile],
                    lengths,
                )
            });
            Ok((labels, traced))
        },
        |tile, (labels, traced)| {
            if let Some(labels) = labels {
                sink.basins(layout.window(tile), &labels)?;
            }
            if let Some((found, cells)) = traced {
                lines += found.iter().filter(|it| !it.continues).count();
                if lines > wanted.most_lines {
                    return Err(Error::new(format!(
                        "it would make more than {} lines of streams: let streams drain more, or allow more lines",
                        wanted.most_lines
                    )));
                }
                pieces.extend(found);
                if !cells.is_empty() {
                    let mut bytes = Vec::new();
                    store::from_labels(&cells, &mut bytes);
                    store.borrow_mut().put(tile, bytes)?;
                    kept_cells[tile] = true;
                }
            }
            steps.next(&mut *on_progress)
        },
    )?;
    if wanted.basins {
        flow.basins = Some(outlets.0.len());
    }
    if !wanted.streams {
        return Ok(flow);
    }

    // The lines, put together from their pieces.
    let network = streams::network(&pieces)?;
    let mut cells = store.borrow_mut().spread(network.cells)?;
    let mut by_tile: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (at, piece) in pieces.iter().enumerate() {
        by_tile[piece.tile as usize].push(at);
    }
    for tile in (0..count).filter(|&tile| kept_cells[tile]) {
        let kept = store::labels(&store.borrow_mut().take(tile)?);
        for &at in &by_tile[tile] {
            let piece = &pieces[at];
            let range = piece.first as usize..(piece.first + piece.count) as usize;
            let in_layer: Vec<u64> = (kept[range].iter())
                .map(|&cell| basins::in_layer(layout, tile, cell as usize))
                .collect();
            cells.write(network.places[at], &in_layer)?;
        }
    }
    for &(place, cell) in &network.joins {
        cells.write(place, &[cell])?;
    }
    drop(pieces);
    flow.streams = Some(sink.streams(&network.links, &mut cells)?);
    flow.highest_order = network.links.iter().map(|link| link.order).max();
    Ok(flow)
}

/// An area in hectares, as people read it.
fn hectares(area: f64) -> String {
    let hectares = area / 10_000.0;
    let digits = match hectares.abs() {
        it if it >= 100.0 || it == 0.0 => 0,
        it if it >= 1.0 => 2,
        it => (-it.log10().floor()) as usize + 1,
    };
    format!("{hectares:.digits$} ha")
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
    basins: Option<Made>,
    streams: Option<Lines>,
}

/// A file of lines being written.
struct Lines {
    new: NewFile,
    file: LineFile,
    crs: Option<Crs>,
    transform: [f64; 6],
    width: u64,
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
        basins: Option<&Path>,
        overwrite: bool,
        recording: Option<&Recording>,
    ) -> Result<Self> {
        let sources = [raster.info().path.as_path()];
        let made = |path: &Path, kind: Kind| -> Result<Made> {
            let is_tiff = RasterFormat::of(path).is_ok_and(|it| it == RasterFormat::GeoTiff);
            if !is_tiff {
                return Err(Error::new(format!(
                    "{} must end in .tif or .tiff: what water does is only written to GeoTIFF files",
                    path.display()
                )));
            }
            let new = NewFile::create(path, &sources, overwrite)
                .map_err(|error| error.context(format_args!("cannot write {}", path.display())))?;
            let mut dataset = create(raster, &new, kind)?;
            if let Some(recording) = recording {
                let holds = match kind {
                    Kind::U8 => "the direction of flow",
                    Kind::U32 => "the number of each basin",
                    Kind::F32 if Some(path) == files.drained.as_deref() => "the area that drains",
                    Kind::F32 | Kind::F64 => "the heights with their hollows filled",
                };
                recording
                    .clone()
                    .with("Holds", holds.to_owned())
                    .write(&mut dataset)?;
            }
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
        let basins = basins.map(|path| made(path, Kind::U32)).transpose()?;
        let streams = match &files.streams {
            Some(path) => {
                let lines = || {
                    let file = LineFile::named(path)?;
                    if file == LineFile::Dxf {
                        return Err(Error::new(
                            "streams are written to GeoJSON, a Shapefile or a GeoPackage, which keep their order",
                        ));
                    }
                    let new = NewFile::create_with(path, file.others(), &sources, overwrite)?;
                    if file == LineFile::GeoPackage {
                        refuse_unwritten_changes(path)?;
                    }
                    Ok(Lines {
                        new,
                        file,
                        crs: raster.info().crs.clone(),
                        transform: raster.transform().unwrap_or(Affine::UNPLACED.0),
                        width: raster.info().width as u64,
                    })
                };
                Some(lines().map_err(|error: Error| {
                    error.context(format_args!("cannot write {}", path.display()))
                })?)
            }
            None => None,
        };
        Ok(Files {
            filled,
            directions,
            drained,
            basins,
            streams,
        })
    }

    fn finish(self) -> Result<()> {
        let mut closed = Vec::new();
        let all = [
            self.filled.map(|(made, _)| made),
            self.directions,
            self.drained,
            self.basins,
        ];
        for Made { dataset, new } in all.into_iter().flatten() {
            dataset.close()?;
            if let Some(error) = engine::failure() {
                return Err(error);
            }
            closed.push(new);
        }
        closed.extend(self.streams.map(|lines| lines.new));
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
    U32,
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
        Kind::U32 => driver.create_with_band_type_with_options::<u32, _>(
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
        Kind::U32 => 0.0,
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
    fn filled(&mut self, window: Window, _heights: &[f64], values: &[f64]) -> Result<()> {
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

    fn basins(&mut self, window: Window, values: &[u32]) -> Result<()> {
        match &self.basins {
            Some(made) => write(&made.dataset, window, values.to_vec()),
            None => Ok(()),
        }
    }

    fn streams(&mut self, links: &[Link], cells: &mut Spread) -> Result<usize> {
        let Some(lines) = &self.streams else {
            return Ok(0);
        };
        let columns = [
            (STREAM_COLUMNS[0], OGRFieldType::OFTInteger),
            (STREAM_COLUMNS[1], OGRFieldType::OFTReal),
            (STREAM_COLUMNS[2], OGRFieldType::OFTReal),
        ];
        let place = Affine(lines.transform);
        let written = lines.file.write_features(
            lines.new.path(),
            "streams",
            OGRwkbGeometryType::wkbLineString,
            lines.crs.as_ref(),
            &columns,
            &|| Ok(()),
            |fill| {
                for link in links {
                    // A stream of one cell that leaves the layer at once has no line.
                    if link.count < 2 {
                        continue;
                    }
                    let mut line = Geometry::empty(OGRwkbGeometryType::wkbLineString)?;
                    let found = cells.read(link.first, link.count)?;
                    // From the last one on, so that the memory for all of them is there at once.
                    for (index, &cell) in found.iter().enumerate().rev() {
                        let (x, y) = ((cell % lines.width) as f64, (cell / lines.width) as f64);
                        line.set_point_2d(index, place.apply((x + 0.5, y + 0.5)));
                    }
                    let fields = [
                        Field::Whole(link.order as i32),
                        Field::Number(link.drains),
                        Field::Number(link.length),
                    ];
                    fill(&fields, line)?;
                }
                Ok(())
            },
        )?;
        match written {
            0 => Err(Error::new(
                "no stream is longer than one cell: let streams drain less",
            )),
            written => Ok(written),
        }
    }
}
