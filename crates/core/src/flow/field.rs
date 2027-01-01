//! What becomes of the water of one place: where it runs from there, and what drains to there. Both come from the directions
//! of flow over the whole layer, worked out once as for `geotiffy flow` and kept with the area that drains through each cell
//! and the depth that filling adds to it: a tile at a time, in memory while they fit and beyond that in files.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use gdal::DriverManager;
use gdal::raster::{Buffer, RasterCreationOptions};
use gdal::vector::{Geometry, OGRFieldType, OGRwkbGeometryType};

use super::drained::{Graph, Target, order, target};
use super::fill::NONE;
use super::in_turn;
use super::layout::{AROUND, Layout, ring_index, ring_length};
use super::rain::{MOST_PITS, Pool, RainTree};
use super::store::{self, Store};
use super::{
    FLOWS_OUT, Flow, Heights, MOST_STREAMS, Measures, NO_DIRECTION, Sink, Source, Spread, TILE,
    Wanted, run,
};
use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result};
use crate::features::refuse_unwritten_changes;
use crate::job::{OnProgress, report};
use crate::lines::{Field, LineFile};
use crate::new_file::NewFile;
use crate::placed::Affine;
use crate::polygonize::{copy_polygons, draw};
use crate::raster::{Raster, Window};
use crate::water::Outlet;

/// The most bytes of the kept tiles that stay in memory. The others wait in files.
const MOST_KEPT: usize = 128 * 1024 * 1024;
/// The most tiles that a question keeps read at once.
const READ_AT_ONCE: usize = 16;
/// The most cells of hollows that measuring the way of water reaches, all together. Past it, a hollow is at least as deep and
/// as large as found.
const MOST_MEASURED: usize = 40_000_000;
/// From so many cells on, a hollow that was measured is kept, and the most bytes that those kept take.
const LARGE: usize = 50_000;
const MOST_KNOWN: usize = 64 * 1024 * 1024;
/// The farthest that a place is moved onto a stream, in pixels.
pub const MOST_SNAP: usize = 1000;

/// What each tile keeps, as the number of its part.
const DIRECTIONS: usize = 0;
const DRAINED: usize = 1;
const DEPTHS: usize = 2;
const PARTS: usize = 3;

/// The directions of flow over a whole layer, with the area that drains through each cell and how much filling raises it, to
/// ask where water runs from a place and what drains to one. Its files are deleted with it.
pub struct FlowField {
    pub(super) layout: Layout,
    kept: Store,
    /// How water runs between the cells along the edges of the tiles, as in [`Graph`].
    onwards: Vec<usize>,
    starts: Vec<usize>,
    order: Vec<usize>,
    pub(super) measures: Measures,
    pub(super) transform: Affine,
    pub(super) crs: Option<Crs>,
    flow: Flow,
    /// The cells where water leaves besides, such as drains.
    holes: Vec<(usize, usize)>,
    /// The large hollows measured so far, the oldest first.
    known: Mutex<VecDeque<Known>>,
    /// From so many cells on, a hollow is kept.
    pub(super) large: usize,
}

/// The way that water takes from a place, to where it leaves the layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Downhill {
    /// The middles of the cells it runs through, from the place given on, in the coordinates of the raster, or of the map for
    /// [`crate::PlacedRaster::downhill`].
    pub line: Vec<(f64, f64)>,
    /// How far along the line each point lies, on the ground: in metres, or in units of the raster when `in_metres` is false.
    pub along: Vec<f64>,
    pub length: f64,
    /// The height of the ground where it starts and where it ends, in the unit of the heights.
    pub start_height: f64,
    pub end_height: f64,
    /// Off the edge of the layer, or into ground without heights.
    pub end: Outlet,
    /// The hollows on the way that are at least as deep as asked, in the order the water reaches them. Water gathers in the
    /// first, and runs on over it once it is full.
    pub hollows: Vec<Hollow>,
    pub in_metres: bool,
}

impl Downhill {
    /// How much lower it ends than it starts.
    pub fn drop(&self) -> f64 {
        self.start_height - self.end_height
    }

    pub(crate) fn convert_places(&mut self, convert: impl Fn(&mut [(f64, f64)])) {
        convert(&mut self.line);
        for hollow in &mut self.hollows {
            let mut place = [hollow.deepest];
            convert(&mut place);
            hollow.deepest = place[0];
        }
    }

    /// Writes the line, with its length and its drop, to GeoJSON, a Shapefile or a GeoPackage, by the ending. `sources` are
    /// the files it is made from, which it can never replace.
    pub fn write(
        &self,
        result: &Path,
        crs: Option<&Crs>,
        sources: &[&Path],
        overwrite: bool,
    ) -> Result<()> {
        let write = || {
            let (file, new) = new_shapes(result, sources, overwrite)?;
            let columns = [
                ("length", OGRFieldType::OFTReal),
                ("drop", OGRFieldType::OFTReal),
            ];
            let kind = OGRwkbGeometryType::wkbLineString;
            file.write_features(
                new.path(),
                "downhill",
                kind,
                crs,
                &columns,
                &|| Ok(()),
                |fill| {
                    let mut line = Geometry::empty(kind)?;
                    for (index, &point) in self.line.iter().enumerate().rev() {
                        line.set_point_2d(index, point);
                    }
                    let fields = [Field::Number(self.length), Field::Number(self.drop())];
                    fill(&fields, line)
                },
            )?;
            new.finish()
        };
        write().map_err(|error| error.context(format_args!("cannot write {}", result.display())))
    }
}

/// A hollow on the way of water, which holds water once it is full.
#[derive(Debug, Clone, PartialEq)]
pub struct Hollow {
    /// The first and the last point of the line in it.
    pub points: (usize, usize),
    /// Its deepest place, in the coordinates of the line.
    pub deepest: (f64, f64),
    /// How deep it is there, and the height of the water when it is full, in the unit of the heights.
    pub depth: f64,
    pub level: f64,
    /// Under its water, as the area drained.
    pub area: f64,
    /// Whether all of it was measured. When not, it is at least as deep and as large.
    pub is_whole: bool,
}

/// The land that drains to one place.
#[derive(Debug, Clone, PartialEq)]
pub struct Watershed {
    /// The middle of the cell it drains to, in the coordinates of the raster, or of the map for
    /// [`crate::PlacedRaster::drains_to`]. The place given may have been moved onto a stream.
    pub outlet: (f64, f64),
    /// How far the place given was moved, in pixels.
    pub moved: f64,
    /// Its area, as the area drained.
    pub area: f64,
    /// How many pixels it covers.
    pub cells: u64,
    pub in_metres: bool,
    /// Row by row, the cells of each row in it: from one column up to another.
    runs: Vec<(usize, usize, usize)>,
    window: Window,
    transform: Affine,
    crs: Option<Crs>,
}

/// Which cells of a grid lie in a watershed, to draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct MaskGrid {
    pub width: usize,
    pub height: usize,
    /// Of its cells, as GDAL gives one.
    pub transform: [f64; 6],
    /// That of the raster.
    pub crs: Option<Crs>,
    /// Row by row.
    pub cells: Vec<bool>,
}

impl Watershed {
    pub(crate) fn convert_places(&mut self, convert: impl Fn(&mut [(f64, f64)])) {
        let mut place = [self.outlet];
        convert(&mut place);
        self.outlet = place[0];
    }

    /// On a grid of at most `most` cells along each side: a cell lies in it when one of the pixels it covers does.
    pub fn grid(&self, most: usize) -> MaskGrid {
        let window = self.window;
        let reduction = window.width.max(window.height).div_ceil(most.max(1)).max(1);
        let (width, height) = (
            window.width.div_ceil(reduction),
            window.height.div_ceil(reduction),
        );
        let mut cells = vec![false; width * height];
        for &(row, from, to) in &self.runs {
            let y = (row - window.y) / reduction;
            let (first, last) = (
                (from - window.x) / reduction,
                (to - 1 - window.x) / reduction,
            );
            cells[y * width + first..=y * width + last].fill(true);
        }
        let (x, y) = self.transform.apply((window.x as f64, window.y as f64));
        let [_, across, x_down, _, y_across, down] = self.transform.0;
        let times = reduction as f64;
        MaskGrid {
            width,
            height,
            transform: [
                x,
                across * times,
                x_down * times,
                y,
                y_across * times,
                down * times,
            ],
            crs: self.crs.clone(),
            cells,
        }
    }

    /// Writes the polygon around it, with its area, to GeoJSON, a Shapefile or a GeoPackage, by the ending. `sources` are the
    /// files it is made from, which it can never replace.
    pub fn write(&self, result: &Path, sources: &[&Path], overwrite: bool) -> Result<()> {
        let write = || {
            let (file, new) = new_shapes(result, sources, overwrite)?;
            // Beside the result, and gone with its folder.
            let folder = new.path().parent().expect("it lies in a folder");
            let (values, drawn) = (
                folder.join("~watershed.tif"),
                folder.join("~watershed.gpkg"),
            );
            self.write_cells(&values)?;
            let crs = self.crs.as_ref();
            draw(&values, &drawn, crs, true, &mut |_| {
                std::ops::ControlFlow::Continue(())
            })?;
            let columns = [("area", OGRFieldType::OFTReal)];
            let note = |_| std::ops::ControlFlow::Continue(());
            file.write_areas(new.path(), "watershed", crs, &columns, &|| Ok(()), |fill| {
                copy_polygons(&drawn, 1, &note, &mut |_, polygon| {
                    fill(&[Field::Number(self.area)], polygon)
                })
            })?;
            new.finish()
        };
        write().map_err(|error| error.context(format_args!("cannot write {}", result.display())))
    }

    /// Its cells as 1 in a GeoTIFF file around it, with 0 for no data.
    fn write_cells(&self, path: &Path) -> Result<()> {
        engine::forget_error();
        let window = self.window;
        let options = RasterCreationOptions::from_iter([
            "TILED=YES",
            "COMPRESS=ZSTD",
            "ZSTD_LEVEL=1",
            "BIGTIFF=IF_SAFER",
        ]);
        let mut dataset = DriverManager::get_driver_by_name("GTiff")?
            .create_with_band_type_with_options::<u8, _>(
                path,
                window.width,
                window.height,
                1,
                &options,
            )
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        let (x, y) = self.transform.apply((window.x as f64, window.y as f64));
        let [_, across, x_down, _, y_across, down] = self.transform.0;
        dataset.set_geo_transform(&[x, across, x_down, y, y_across, down])?;
        if let Some(crs) = &self.crs {
            dataset.set_spatial_ref(&crs.reference()?)?;
        }
        let mut band = dataset.rasterband(1)?;
        band.set_no_data_value(Some(0.0))?;
        const ROWS: usize = 256;
        let mut runs = self.runs.iter().peekable();
        for first in (0..window.height).step_by(ROWS) {
            let count = ROWS.min(window.height - first);
            let mut cells = vec![0u8; window.width * count];
            while let Some(&&(row, from, to)) = runs.peek() {
                let y = row - window.y;
                if y >= first + count {
                    break;
                }
                let start = (y - first) * window.width;
                cells[start + from - window.x..start + to - window.x].fill(1);
                runs.next();
            }
            let size = (window.width, count);
            band.write((0, first as isize), size, &mut Buffer::new(size, cells))?;
        }
        dataset.close()?;
        engine::failure().map_or(Ok(()), Err)
    }
}

/// Whether [`new_shapes`] could make a file there, without writing anything.
pub(crate) fn check_shapes(result: &Path, sources: &[&Path], overwrite: bool) -> Result<()> {
    let file = shapes_file(result)?;
    NewFile::check(result, file.others(), sources, overwrite)?;
    Ok(())
}

/// The kind of file of lines or polygons with columns that a name asks for.
fn shapes_file(result: &Path) -> Result<LineFile> {
    match LineFile::named(result)? {
        LineFile::Dxf => Err(Error::new(
            "it is written to GeoJSON, a Shapefile or a GeoPackage, which keep its numbers",
        )),
        file => Ok(file),
    }
}

/// A file of lines or polygons with columns, made ready to be written.
pub(super) fn new_shapes(
    result: &Path,
    sources: &[&Path],
    overwrite: bool,
) -> Result<(LineFile, NewFile)> {
    let file = shapes_file(result)?;
    let new = NewFile::create_with(result, file.others(), sources, overwrite)?;
    if file == LineFile::GeoPackage {
        refuse_unwritten_changes(result)?;
    }
    Ok((file, new))
}

impl Raster {
    /// Works out where water runs over the heights in `band`, counted from 1, as [`Raster::flow`] does, and keeps it to ask
    /// about places. Its files lie in the folder for temporary files.
    pub fn flow_field(&self, band: usize, on_progress: OnProgress) -> Result<FlowField> {
        self.flow_field_with_drains(band, &[], 0.0, on_progress)
    }

    /// The same where water also leaves at `drains`, in columns and rows: each is the lowest cell within `reach` of the place.
    pub(crate) fn flow_field_with_drains(
        &self,
        band: usize,
        drains: &[(f64, f64)],
        reach: f64,
        on_progress: OnProgress,
    ) -> Result<FlowField> {
        let about = self.number_band(band)?;
        let info = self.info();
        let layout = Layout::new(info.width, info.height, (TILE, TILE));
        let mut heights = Heights {
            raster: self,
            band,
            about,
        };
        let measures = Measures::of(self);
        let mut holes = Vec::with_capacity(drains.len());
        for &drain in drains {
            let hole = lowest_near(&mut heights, &layout, &measures, drain, reach)?;
            holes.push(hole);
        }
        let mut source = Drained { heights, holes };
        let place = (
            Affine(self.transform().unwrap_or(Affine::UNPLACED.0)),
            info.crs.clone(),
        );
        let folder = std::env::temp_dir();
        let most = (super::MOST_KEPT, MOST_KEPT);
        let mut field = FlowField::build(
            layout,
            &mut source,
            measures,
            place,
            (&folder, most),
            on_progress,
        )?;
        field.holes = source.holes;
        Ok(field)
    }
}

/// Heights with cells where water leaves, which count as ground without data.
struct Drained<'a> {
    heights: Heights<'a>,
    holes: Vec<(usize, usize)>,
}

impl Source for Drained<'_> {
    fn read(&mut self, window: Window) -> Result<Vec<f64>> {
        let mut values = self.heights.read(window)?;
        for &(x, y) in &self.holes {
            let (Some(x), Some(y)) = (x.checked_sub(window.x), y.checked_sub(window.y)) else {
                continue;
            };
            if x < window.width && y < window.height {
                values[y * window.width + x] = f64::NAN;
            }
        }
        Ok(values)
    }
}

/// The lowest cell with data whose middle lies within `reach` of a place, or the cell of the place itself.
fn lowest_near(
    heights: &mut Heights,
    layout: &Layout,
    measures: &Measures,
    (x, y): (f64, f64),
    reach: f64,
) -> Result<(usize, usize)> {
    // Not a number is not inside either.
    if !(x >= 0.0 && y >= 0.0 && x < layout.width as f64 && y < layout.height as f64) {
        return Err(Error::new("a drain lies outside the layer"));
    }
    let cell = (x as usize, y as usize);
    let (across, down) = measures.lengths[cell.1];
    // Cells so small that more would lie within reach are finer than any survey.
    let cells = |length: f64| ((reach / length).ceil().max(0.0) as usize).min(500);
    let (wide, high) = (cells(across), cells(down));
    let (left, top) = (cell.0.saturating_sub(wide), cell.1.saturating_sub(high));
    let window = Window {
        x: left,
        y: top,
        width: (cell.0 + wide + 1).min(layout.width) - left,
        height: (cell.1 + high + 1).min(layout.height) - top,
    };
    let values = heights.read(window)?;
    let mut lowest: Option<(f64, (usize, usize))> = None;
    for (index, &height) in values.iter().enumerate() {
        let at = (left + index % window.width, top + index / window.width);
        let away = ((at.0 as f64 + 0.5 - x) * across).hypot((at.1 as f64 + 0.5 - y) * down);
        let counts = height.is_finite() && (away <= reach || at == cell);
        if counts && lowest.is_none_or(|(least, _)| height < least) {
            lowest = Some((height, at));
        }
    }
    let (_, at) = lowest.ok_or_else(|| Error::new("a drain lies where there are no heights"))?;
    Ok(at)
}

/// Keeps what the steps of the flow give, for each tile.
struct Keeping<'a> {
    layout: &'a Layout,
    kept: Store,
    graph: Option<(Vec<usize>, Vec<usize>, Vec<usize>)>,
}

impl Keeping<'_> {
    fn key(&self, window: Window, part: usize) -> usize {
        self.layout.find((window.x, window.y)).0 * PARTS + part
    }
}

impl Sink for Keeping<'_> {
    fn filled(&mut self, window: Window, heights: &[f64], values: &[f64]) -> Result<()> {
        let depths = (heights.iter().zip(values)).map(|(&height, &filled)| match height.is_nan() {
            true => f32::NAN,
            false => (filled - height) as f32,
        });
        let mut bytes = Vec::new();
        store::from_floats(depths, &mut bytes);
        self.kept.put(self.key(window, DEPTHS), bytes)
    }

    fn directions(&mut self, window: Window, values: &[u8]) -> Result<()> {
        self.kept.put(self.key(window, DIRECTIONS), values.to_vec())
    }

    fn drained(&mut self, window: Window, values: &[f64]) -> Result<()> {
        let mut bytes = Vec::new();
        store::from_floats(values.iter().map(|&it| it as f32), &mut bytes);
        self.kept.put(self.key(window, DRAINED), bytes)
    }

    fn basins(&mut self, _window: Window, _values: &[u32]) -> Result<()> {
        Ok(())
    }

    fn streams(&mut self, _links: &[super::Link], _cells: &mut Spread) -> Result<usize> {
        Ok(0)
    }

    fn graph(&mut self, graph: &Graph) {
        self.graph = Some((
            graph.onwards.clone(),
            graph.starts.clone(),
            graph.order.clone(),
        ));
    }
}

/// What a tile keeps, read.
pub(super) struct Read {
    pub(super) window: Window,
    pub(super) directions: Vec<u8>,
    pub(super) drained: Vec<f32>,
    pub(super) depths: Vec<f32>,
}

/// The tiles that a question reads, a few kept at a time.
pub(super) struct Reader<'a> {
    field: &'a FlowField,
    /// Whether the area drained is read too.
    with_drained: bool,
    tiles: HashMap<usize, Read>,
    first_read: VecDeque<usize>,
}

impl<'a> Reader<'a> {
    pub(super) fn new(field: &'a FlowField, with_drained: bool) -> Self {
        Reader {
            field,
            with_drained,
            tiles: HashMap::new(),
            first_read: VecDeque::new(),
        }
    }

    fn tile(&mut self, tile: usize) -> Result<&Read> {
        if !self.tiles.contains_key(&tile) {
            if self.first_read.len() >= READ_AT_ONCE
                && let Some(oldest) = self.first_read.pop_front()
            {
                self.tiles.remove(&oldest);
            }
            let read = self.take(tile)?;
            self.tiles.insert(tile, read);
            self.first_read.push_back(tile);
        }
        Ok(&self.tiles[&tile])
    }

    /// A tile that is not kept here.
    pub(super) fn take(&self, tile: usize) -> Result<Read> {
        let kept = &self.field.kept;
        Ok(Read {
            window: self.field.layout.window(tile),
            directions: kept.read(tile * PARTS + DIRECTIONS)?,
            drained: match self.with_drained {
                true => store::floats(&kept.read(tile * PARTS + DRAINED)?),
                false => Vec::new(),
            },
            depths: store::floats(&kept.read(tile * PARTS + DEPTHS)?),
        })
    }

    /// The direction, the area drained, where it is read, and the depth that filling adds of a cell of the layer.
    pub(super) fn cell(&mut self, (x, y): (usize, usize)) -> Result<(u8, f32, f32)> {
        let (tile, x, y) = self.field.layout.find((x, y));
        let read = self.tile(tile)?;
        let index = y * read.window.width + x;
        Ok((
            read.directions[index],
            read.drained.get(index).copied().unwrap_or(f32::NAN),
            read.depths[index],
        ))
    }
}

/// A hollow as measured from where the way of water enters it.
#[derive(Clone, Copy)]
struct Measured {
    deepest: (usize, usize),
    depth: f64,
    area: f64,
    is_whole: bool,
}

/// A hollow with its cells: a bit for each cell of the tiles it reaches into.
struct Known {
    tiles: HashMap<usize, Vec<u64>>,
    cells: usize,
    measured: Measured,
}

impl Known {
    fn holds(&self, layout: &Layout, cell: (usize, usize)) -> bool {
        let (tile, x, y) = layout.find(cell);
        let index = y * layout.window(tile).width + x;
        (self.tiles.get(&tile)).is_some_and(|bits| bits[index / 64] >> (index % 64) & 1 == 1)
    }

    fn bytes(&self) -> usize {
        self.tiles.values().map(|bits| bits.len() * 8).sum()
    }
}

impl FlowField {
    pub(super) fn build(
        layout: Layout,
        source: &mut dyn Source,
        measures: Measures,
        (transform, crs): (Affine, Option<Crs>),
        (folder, (working, kept)): (&Path, (usize, usize)),
        on_progress: OnProgress,
    ) -> Result<FlowField> {
        let wanted = Wanted {
            filled: true,
            directions: true,
            drained: true,
            streams: false,
            basins: false,
            least: f64::INFINITY,
            most_lines: MOST_STREAMS,
        };
        let mut store = Store::new(folder, working);
        let mut keeping = Keeping {
            layout: &layout,
            kept: Store::new(folder, kept),
            graph: None,
        };
        let flow = run(
            &layout,
            source,
            &measures,
            wanted,
            &mut keeping,
            &mut store,
            on_progress,
        )?;
        drop(store);
        let measures_in_metres = measures.areas.in_metres();
        let Keeping { kept, graph, .. } = keeping;
        let (onwards, starts, order) =
            graph.expect("the area drained is worked out over the graph");
        Ok(FlowField {
            layout,
            kept,
            onwards,
            starts,
            order,
            measures,
            transform,
            crs,
            flow: Flow {
                in_metres: measures_in_metres,
                ..flow
            },
            holes: Vec::new(),
            known: Mutex::default(),
            large: LARGE,
        })
    }

    /// The tree of the hollows of the heights in `band` of `raster`, which the flow was worked out from, to let rain fall on them.
    /// `unit` takes them to metres.
    pub(crate) fn rain_tree(
        &self,
        raster: &Raster,
        band: usize,
        unit: f64,
        on_progress: OnProgress,
    ) -> Result<RainTree> {
        self.check(raster)?;
        RainTree::build(
            self.layout,
            &mut self.drained_heights(raster, band)?,
            &self.measures,
            unit,
            (&std::env::temp_dir(), MOST_KEPT),
            MOST_PITS,
            on_progress,
        )
    }

    /// Says which cells, in columns and rows, are soft ground.
    pub(crate) fn soften(
        &self,
        tree: &mut RainTree,
        is_soft: &(dyn Fn((usize, usize)) -> bool + Sync),
        on_progress: OnProgress,
    ) -> Result<()> {
        tree.soften(&self.measures, is_soft, on_progress)
    }

    /// Those heights, with the places where water leaves as ground without data.
    fn drained_heights<'a>(&self, raster: &'a Raster, band: usize) -> Result<Drained<'a>> {
        Ok(Drained {
            heights: Heights {
                raster,
                band,
                about: raster.number_band(band)?,
            },
            holes: self.holes.clone(),
        })
    }

    /// Writes the number of the pool that covers each cell, from 1 on, and 0 for none, in a GeoTIFF file. `within` is the pool of each
    /// hollow of the tree, as [`RainTree::pools`] gives it.
    pub(crate) fn write_pools(
        &self,
        (raster, band): (&Raster, usize),
        (tree, pools, within): (&RainTree, &[Pool], &[Option<u32>]),
        path: &Path,
        on_progress: OnProgress,
    ) -> Result<()> {
        let mut heights = self.drained_heights(raster, band)?;
        self.write_whole_numbers(path, on_progress, &mut |tile| {
            let heights = heights.read(self.layout.window(tile))?;
            tree.covered(tile, &heights, pools, within)
        })
    }

    /// The lowest hollow that the water of some cells runs to, as [`RainTree::lowest`], and their heights, row by row. The columns and the
    /// rows of the cells go up.
    pub(crate) fn pick(
        &self,
        (raster, band): (&Raster, usize),
        tree: &RainTree,
        (columns, rows): (&[usize], &[usize]),
        on_progress: OnProgress,
    ) -> Result<(Vec<u32>, Vec<f64>)> {
        let mut heights = self.drained_heights(raster, band)?;
        let count = columns.len() * rows.len();
        let (mut hollows, mut picked) = (vec![0; count], vec![f64::NAN; count]);
        let within = |cells: &[usize], from: usize, length: usize| {
            cells.partition_point(|&it| it < from)..cells.partition_point(|&it| it < from + length)
        };
        // Of each tile with cells, which of them lie in it.
        let parts: Vec<_> = (0..self.layout.count())
            .map(|tile| {
                let window = self.layout.window(tile);
                let across = within(columns, window.x, window.width);
                (tile, window, across, within(rows, window.y, window.height))
            })
            .filter(|(_, _, across, down)| !across.is_empty() && !down.is_empty())
            .collect();
        in_turn(
            parts.len(),
            |part| heights.read(parts[part].1),
            |part, heights| {
                let (tile, window, across, down) = &parts[part];
                let cells: Vec<usize> = (rows[down.clone()].iter())
                    .flat_map(|y| {
                        let first = (y - window.y) * window.width;
                        (columns[across.clone()].iter()).map(move |x| first + x - window.x)
                    })
                    .collect();
                let heights: Vec<f64> = cells.iter().map(|&cell| heights[cell]).collect();
                Ok((tree.lowest(*tile, &cells)?, heights))
            },
            |part, (found, heights)| {
                let (_, _, across, down) = &parts[part];
                let wide = across.len();
                for (index, row) in down.clone().enumerate() {
                    let (from, to) = (index * wide, row * columns.len() + across.start);
                    hollows[to..to + wide].copy_from_slice(&found[from..from + wide]);
                    picked[to..to + wide].copy_from_slice(&heights[from..from + wide]);
                }
                report(on_progress, part + 1, parts.len())
            },
        )?;
        Ok((hollows, picked))
    }

    /// Of its cells, as GDAL gives one.
    pub(crate) fn transform(&self) -> [f64; 6] {
        self.transform.0
    }

    /// What was found on the way, as [`Raster::flow`] finds it.
    pub fn flow(&self) -> &Flow {
        &self.flow
    }

    /// The largest area that drains through one cell, in square metres, or in square units of the raster when its areas are
    /// not in metres.
    pub fn largest_drained(&self) -> f64 {
        self.flow.largest_drained.unwrap_or(0.0)
    }

    pub fn in_metres(&self) -> bool {
        self.measures.areas.in_metres()
    }

    /// Whether it was worked out for a raster of this size.
    pub(super) fn check(&self, raster: &Raster) -> Result<()> {
        let info = raster.info();
        match (info.width, info.height) == (self.layout.width, self.layout.height) {
            true => Ok(()),
            false => Err(Error::new("the flow was worked out for another layer")),
        }
    }

    /// The cell at a place, in columns and rows.
    fn cell_at(&self, (x, y): (f64, f64)) -> Result<(usize, usize)> {
        let (width, height) = (self.layout.width as f64, self.layout.height as f64);
        match x >= 0.0 && y >= 0.0 && x < width && y < height {
            true => Ok((x as usize, y as usize)),
            false => Err(Error::new("the place lies outside the layer")),
        }
    }

    pub(super) fn middle(&self, (x, y): (usize, usize)) -> (f64, f64) {
        self.transform.apply((x as f64 + 0.5, y as f64 + 0.5))
    }

    /// The way that water takes from a place, in columns and rows, over the heights of `band` of `raster`, which the flow
    /// was worked out from. Hollows less deep than `least_depth`, in the unit of the heights, are passed over.
    pub fn downhill(
        &self,
        raster: &Raster,
        band: usize,
        at: (f64, f64),
        least_depth: f64,
        on_progress: OnProgress,
    ) -> Result<Downhill> {
        self.check(raster)?;
        let about = raster.number_band(band)?;
        let mut heights = Heights {
            raster,
            band,
            about,
        };
        let mut height_at = |(x, y): (usize, usize)| -> Result<f64> {
            let values = heights.read(Window {
                x,
                y,
                width: 1,
                height: 1,
            })?;
            Ok(values[0])
        };
        let start = self.cell_at(at)?;
        self.downhill_from(
            start,
            least_depth,
            &mut height_at,
            MOST_MEASURED,
            on_progress,
        )
    }

    pub(super) fn downhill_from(
        &self,
        start: (usize, usize),
        least_depth: f64,
        height_at: &mut dyn FnMut((usize, usize)) -> Result<f64>,
        most_measured: usize,
        on_progress: OnProgress,
    ) -> Result<Downhill> {
        if !(least_depth.is_finite() && least_depth >= 0.0) {
            return Err(Error::new(
                "the least depth of a hollow must be a number, 0 or more",
            ));
        }
        let mut reader = Reader::new(self, false);
        let (width, height) = (self.layout.width, self.layout.height);
        let mut cells = Vec::new();
        let mut depths = Vec::new();
        let mut along = Vec::new();
        let mut length = 0.0;
        let mut cell = start;
        let end = loop {
            let (direction, _, depth) = reader.cell(cell)?;
            if direction == NO_DIRECTION {
                return Err(match cells.is_empty() {
                    true => Error::new("there is no data there"),
                    false => Error::new(
                        "water runs into ground without data from a cell that should keep it",
                    ),
                });
            }
            cells.push(cell);
            depths.push(depth);
            along.push(length);
            if direction == FLOWS_OUT {
                let (x, y) = cell;
                let on_edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
                break if on_edge {
                    Outlet::Edge
                } else {
                    Outlet::NoData
                };
            }
            if cells.len() > width * height {
                return Err(Error::new("the directions of flow run in a circle"));
            }
            let way = direction.trailing_zeros() as usize;
            let (across, down) = self.measures.lengths[cell.1];
            length += match AROUND[way] {
                (_, 0) => across,
                (0, _) => down,
                _ => across.hypot(down),
            };
            cell = (self.layout.beside(cell, AROUND[way])).ok_or_else(|| {
                Error::new("water runs out of the layer from a cell that should keep it")
            })?;
        };

        // The stretches over ground that filling raised, and how deep the hollows there are.
        let mut hollows = Vec::new();
        let mut left = most_measured;
        let mut index = 0;
        while index < cells.len() {
            // Not a number without data, which is not raised either.
            if depths[index].is_nan() || depths[index] <= 0.0 {
                index += 1;
                continue;
            }
            let first = index;
            while index + 1 < cells.len() && depths[index + 1] > 0.0 {
                index += 1;
            }
            let last = index;
            index += 1;
            let measured = self.measure(&mut reader, cells[first], &mut left, &mut *on_progress)?;
            if measured.depth < least_depth && measured.is_whole {
                continue;
            }
            let level = height_at(measured.deepest)? + measured.depth;
            hollows.push(Hollow {
                points: (first, last),
                deepest: self.middle(measured.deepest),
                depth: measured.depth,
                level,
                area: measured.area,
                is_whole: measured.is_whole,
            });
        }
        report(on_progress, 1, 1)?;
        let start_height = height_at(start)?;
        let end_height = height_at(*cells.last().expect("there is one at least"))?;
        Ok(Downhill {
            line: cells.iter().map(|&cell| self.middle(cell)).collect(),
            along,
            length,
            start_height,
            end_height,
            end,
            hollows,
            in_metres: self.in_metres(),
        })
    }

    /// The hollow that a cell raised by filling lies in: all such cells next to each other, corners included. `left` is how
    /// many more cells may be reached. Large ones are measured once and kept, since the ways from many places meet in them.
    fn measure(
        &self,
        reader: &mut Reader,
        from: (usize, usize),
        left: &mut usize,
        on_progress: OnProgress,
    ) -> Result<Measured> {
        let known = |known: &Known| known.cells <= *left && known.holds(&self.layout, from);
        {
            let kept = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(known) = kept.iter().find(|it| known(it)) {
                *left -= known.cells;
                return Ok(known.measured);
            }
        }
        let found = self.reach(reader, from, left, on_progress)?;
        let measured = found.measured;
        if measured.is_whole && found.cells >= self.large {
            let mut kept = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            kept.push_back(found);
            while kept.iter().map(Known::bytes).sum::<usize>() > MOST_KNOWN && kept.len() > 1 {
                kept.pop_front();
            }
        }
        Ok(measured)
    }

    /// Measures the hollow around a cell, tile by tile: what it reaches in the others waits until it is their turn.
    fn reach(
        &self,
        reader: &mut Reader,
        from: (usize, usize),
        left: &mut usize,
        on_progress: OnProgress,
    ) -> Result<Known> {
        let mut measured = Measured {
            deepest: from,
            depth: 0.0,
            area: 0.0,
            is_whole: true,
        };
        let mut cells = 0usize;
        let mut tiles: HashMap<usize, Vec<u64>> = HashMap::new();
        let (first, x, y) = self.layout.find(from);
        let mut waiting: HashMap<usize, Vec<(usize, usize)>> =
            HashMap::from([(first, vec![(x, y)])]);
        while let Some(tile) = waiting.keys().next().copied() {
            let arrived = waiting.remove(&tile).unwrap_or_default();
            let read = reader.tile(tile)?;
            let (width, height) = (read.window.width, read.window.height);
            let bits = tiles
                .entry(tile)
                .or_insert_with(|| vec![0; (width * height).div_ceil(64)]);
            // Whether water stands on a cell that was not reached before, which it then is.
            let is_new = |bits: &mut [u64], index: usize| {
                let (word, bit) = (index / 64, 1u64 << (index % 64));
                let is_new = read.depths[index] > 0.0 && bits[word] & bit == 0;
                if is_new {
                    bits[word] |= bit;
                }
                is_new
            };
            let mut inside: Vec<usize> = (arrived.into_iter())
                .map(|(x, y)| y * width + x)
                .filter(|&index| is_new(bits, index))
                .collect();
            while let Some(index) = inside.pop() {
                if *left == 0 {
                    // Only what was looked at counts.
                    inside.push(index);
                    for index in inside.drain(..) {
                        bits[index / 64] &= !(1 << (index % 64));
                    }
                    measured.is_whole = false;
                    break;
                }
                *left -= 1;
                cells += 1;
                if cells.is_multiple_of(1 << 20) {
                    let done = cells.min(MOST_MEASURED - 1);
                    report(&mut *on_progress, done, MOST_MEASURED)?;
                }
                let (x, y) = (index % width, index / width);
                let depth = f64::from(read.depths[index]);
                let cell = (read.window.x + x, read.window.y + y);
                // Of places as deep, always the same one, wherever the way comes in.
                let is_before = (cell.1, cell.0) < (measured.deepest.1, measured.deepest.0);
                if depth > measured.depth || depth == measured.depth && is_before {
                    (measured.deepest, measured.depth) = (cell, depth);
                }
                for (right, down) in AROUND {
                    let next = (x.wrapping_add_signed(right), y.wrapping_add_signed(down));
                    if next.0 < width && next.1 < height {
                        let next = next.1 * width + next.0;
                        if is_new(bits, next) {
                            inside.push(next);
                        }
                    } else if let Some(next) = self.layout.beside(cell, (right, down)) {
                        let (tile, x, y) = self.layout.find(next);
                        waiting.entry(tile).or_default().push((x, y));
                    }
                }
            }
            if !measured.is_whole {
                break;
            }
        }
        let mut found = Known {
            tiles,
            cells,
            measured,
        };
        found.measured.area = self.area_of(&found.tiles);
        Ok(found)
    }

    /// The area of the cells that are marked, by tile.
    fn area_of(&self, tiles: &HashMap<usize, Vec<u64>>) -> f64 {
        let mut order: Vec<&usize> = tiles.keys().collect();
        order.sort_unstable();
        let mut areas = Vec::new();
        let mut total = 0.0;
        for tile in order {
            let window = self.layout.window(*tile);
            let bits = &tiles[tile];
            let mut row = usize::MAX;
            for (word, &marked) in bits.iter().enumerate() {
                let mut marked = marked;
                while marked != 0 {
                    let index = word * 64 + marked.trailing_zeros() as usize;
                    marked &= marked - 1;
                    if index / window.width != row {
                        row = index / window.width;
                        let areas = &mut areas;
                        (self.measures.areas).row(window.y + row, window.x, window.width, areas);
                    }
                    total += areas[index % window.width];
                }
            }
        }
        total
    }

    /// The land that drains to a place, in columns and rows, moved first onto the cell within `snap` pixels that most drains
    /// to.
    pub fn drains_to(
        &self,
        at: (f64, f64),
        snap: usize,
        on_progress: OnProgress,
    ) -> Result<Watershed> {
        if snap > MOST_SNAP {
            return Err(Error::new(format!(
                "a place is moved at most {MOST_SNAP} pixels onto a stream"
            )));
        }
        let given = self.cell_at(at)?;
        let mut reader = Reader::new(self, true);
        let outlet = self.onto_stream(&mut reader, given, snap)?;
        let moved = (outlet.0 as f64 - given.0 as f64).hypot(outlet.1 as f64 - given.1 as f64);
        let (own, x, y) = self.layout.find(outlet);
        let own_window = self.layout.window(own);
        let in_own = y * own_window.width + x;

        // Within its tile, the cells whose water reaches it before it leaves the tile.
        let directions = &reader.tile(own)?.directions.clone();
        let size = (own_window.width, own_window.height);
        let within = label(directions, size, Some(in_own), |_| false)?;
        // Then, along the edges of all tiles, whether the water of each passes through it.
        let mut passes = vec![false; self.onwards.len()];
        for &node in self.order.iter().rev() {
            let next = self.onwards[node];
            let is_own =
                node >= self.starts[own] && node < self.starts[own] + ring_length(size.0, size.1);
            let here = is_own && {
                let (x, y) = super::layout::ring_cell(node - self.starts[own], size.0, size.1);
                within[y * size.0 + x]
            };
            passes[node] = here || (next != NONE as usize && passes[next]);
        }
        let count = self.layout.count();
        let wanted: Vec<usize> = (0..count)
            .filter(|&tile| {
                let window = self.layout.window(tile);
                let ring =
                    self.starts[tile]..self.starts[tile] + ring_length(window.width, window.height);
                tile == own || passes[ring].iter().any(|&it| it)
            })
            .collect();

        let mut runs = Vec::new();
        let mut area = 0.0;
        let mut cells = 0u64;
        let mut areas = Vec::new();
        for (done, &tile) in wanted.iter().enumerate() {
            let read = reader.tile(tile)?;
            let window = read.window;
            let directions = read.directions.clone();
            let start = self.starts[tile];
            let size = (window.width, window.height);
            let labels = label(
                &directions,
                size,
                (tile == own).then_some(in_own),
                |index| passes[start + index],
            )?;
            for y in 0..window.height {
                let row = &labels[y * window.width..(y + 1) * window.width];
                let mut x = 0;
                while x < window.width {
                    if !row[x] {
                        x += 1;
                        continue;
                    }
                    let from = x;
                    while x < window.width && row[x] {
                        x += 1;
                    }
                    let (row, from, to) = (window.y + y, window.x + from, window.x + x);
                    self.measures.areas.row(row, from, to - from, &mut areas);
                    area += areas.iter().sum::<f64>();
                    cells += (to - from) as u64;
                    runs.push((row, from, to));
                }
            }
            report(&mut *on_progress, done + 1, wanted.len())?;
        }
        runs.sort_unstable();
        // Those that meet across the edge of a tile are one.
        let mut joined: Vec<(usize, usize, usize)> = Vec::with_capacity(runs.len());
        for run in runs {
            match joined.last_mut() {
                Some(last) if last.0 == run.0 && last.2 == run.1 => last.2 = run.2,
                _ => joined.push(run),
            }
        }
        let window = (joined.iter())
            .map(|&(row, from, to)| Window {
                x: from,
                y: row,
                width: to - from,
                height: 1,
            })
            .reduce(Window::around)
            .expect("the place itself drains to it");
        Ok(Watershed {
            outlet: self.middle(outlet),
            moved,
            area,
            cells,
            in_metres: self.in_metres(),
            runs: joined,
            window,
            transform: self.transform,
            crs: self.crs.clone(),
        })
    }

    /// The cell within `snap` pixels of one that most drains to, and of those the nearest.
    fn onto_stream(
        &self,
        reader: &mut Reader,
        (x, y): (usize, usize),
        snap: usize,
    ) -> Result<(usize, usize)> {
        let mut best: Option<((usize, usize), f32, usize)> = None;
        let rows = y.saturating_sub(snap)..(y + snap + 1).min(self.layout.height);
        for row in rows {
            let columns = x.saturating_sub(snap)..(x + snap + 1).min(self.layout.width);
            for column in columns {
                let far = column.abs_diff(x).pow(2) + row.abs_diff(y).pow(2);
                if far > snap * snap {
                    continue;
                }
                let (direction, drained, _) = reader.cell((column, row))?;
                if direction == NO_DIRECTION || drained.is_nan() {
                    continue;
                }
                let better = match best {
                    None => true,
                    Some((_, most, nearest)) => drained > most || drained == most && far < nearest,
                };
                if better {
                    best = Some(((column, row), drained, far));
                }
            }
        }
        best.map(|(cell, _, _)| cell)
            .ok_or_else(|| Error::new("there is no data there"))
    }
}

/// Which cells of a tile drain to `outlet` in it, or to a cell along its edge for which `beyond` says so, from where its
/// water leaves the tile.
fn label(
    directions: &[u8],
    (width, height): (usize, usize),
    outlet: Option<usize>,
    beyond: impl Fn(usize) -> bool,
) -> Result<Vec<bool>> {
    let order = order(directions, width, height)?;
    let mut labels = vec![false; width * height];
    for &cell in order.iter().rev() {
        let cell = cell as usize;
        labels[cell] = outlet == Some(cell)
            || match target(cell, directions[cell], width, height) {
                Target::Inside(next) => labels[next],
                Target::Beyond => {
                    let index = ring_index((cell % width, cell / width), width, height)
                        .expect("only a cell along the edge runs out of the tile");
                    beyond(index)
                }
                Target::Nowhere => false,
            };
    }
    Ok(labels)
}
