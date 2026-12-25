//! Threads that draw tiles, so that the window never waits for a disk.

use std::collections::HashSet;
use std::collections::hash_map::{Entry, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui;
use geotiffy_core::{
    Area, CELLS, Crs, HeightGrid, LayerId, Picture, PlacedFeatures, PlacedRaster, Shade, Style,
    VectorStyle,
};

use super::files::LayerFile;
use super::{VIEWS, in_turn};

/// The side of a tile, in pixels.
pub const TILE: usize = 512;

/// More threads than this mostly wait for the same disk.
const MOST_THREADS: usize = 6;

/// Tiles of one row that are drawn together at most, when the file is stored in wide blocks.
const MOST_TOGETHER: usize = 32;

/// Which picture of a layer a tile is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Look {
    /// As the map shows the layer, which every 2D view that shows it so shares.
    #[default]
    Map,
    /// For one view alone, by its number: a 3D view, which leaves out of the pictures over the ground what it shows at its
    /// heights, and takes its tiles itself.
    View(usize),
}

/// Names a tile. Those of the next higher level are twice as wide and high.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub layer: LayerId,
    pub look: Look,
    pub level: i32,
    /// Counted to the east and to the south.
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct Wanted {
    pub key: TileKey,
    pub area: Area,
    /// The band whose heights the 3D view wants with the picture, of [`CELLS`] cells.
    pub heights: Option<usize>,
}

/// Tells what was drawn before a change from what was drawn after it. Each change gets a higher number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Version {
    /// The file is opened again when this changes.
    pub file: u64,
    /// The file stays open when only this changes, with what has been read of it.
    pub style: u64,
}

/// How to draw a layer.
pub struct Source {
    pub version: Version,
    pub what: What,
}

/// What a layer is drawn from.
pub enum What {
    /// A file, which each thread opens for itself.
    Raster {
        file: LayerFile,
        /// In a box, since it is far larger than what a vector layer needs.
        style: Box<Style>,
        map: Option<Crs>,
        /// The file is stored in wide blocks, such as whole rows. Each is decoded whole, so neighbours are drawn together.
        has_wide_blocks: bool,
        /// The heights that light and darken its colours.
        shading: Option<Box<Shading>>,
    },
    /// Points, lines and polygons that are in memory, with their place on the map. No file is open while they are drawn.
    Vector {
        features: Arc<PlacedFeatures>,
        style: VectorStyle,
        /// The features that are not drawn, by their number: those that the 3D view shows at their heights.
        left_out: Option<Arc<Vec<bool>>>,
    },
}

/// Another layer whose heights shade a raster, which each thread opens beside it.
pub struct Shading {
    pub file: LayerFile,
    /// The [`Version::file`] of the layer of the heights: they are opened again when it changes.
    pub version: u64,
    pub shade: Shade,
}

impl Source {
    /// Lines and edges that were smoothed stay so when a tile is shown larger. The pixels of a raster stay sharp.
    fn is_smooth(&self) -> bool {
        matches!(self.what, What::Vector { .. })
    }
}

pub struct Drawn {
    pub key: TileKey,
    /// Of the [`Source`] it was drawn from.
    pub version: Version,
    pub result: Result<Picture, String>,
    /// When they were wanted and the picture could be drawn.
    pub heights: Option<HeightGrid>,
    /// Whether it is shown smoothed when it is enlarged.
    pub is_smooth: bool,
}

pub struct Reader {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
    drawn: Receiver<Drawn>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// How the map shows each layer. Its file is open while it is here.
    sources: HashMap<LayerId, Arc<Source>>,
    /// How a view shows a layer otherwise, for the tiles of its look. A tile of a look without one is drawn as the map
    /// shows the layer.
    looks: HashMap<(LayerId, Look), Arc<Source>>,
    /// The most urgent first. Replaced whenever a view changes, so what is no longer seen is never drawn.
    wanted: Vec<Wanted>,
    /// What each view of the map wants, which `wanted` takes in turn.
    wanted_by: [Vec<Wanted>; VIEWS],
    in_work: HashSet<TileKey>,
    /// How many threads have the file of a layer open.
    open: HashMap<LayerId, usize>,
    stop: bool,
}

impl Shared {
    /// A thread that panicked leaves the state usable: nothing that can panic runs under the lock.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Reader {
    pub fn new(context: &egui::Context) -> Self {
        Reader::drawing_with(context, draw)
    }

    /// The tests draw with something that fails.
    fn drawing_with(context: &egui::Context, draw: Draw) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            changed: Condvar::new(),
        });
        let (sender, drawn) = channel();
        let count = thread::available_parallelism().map_or(2, |count| count.get());
        let threads = (0..count.saturating_sub(1).clamp(1, MOST_THREADS))
            .map(|_| {
                let (shared, sender, context) = (shared.clone(), sender.clone(), context.clone());
                thread::spawn(move || work(&shared, &sender, &context, draw))
            })
            .collect();
        Reader {
            shared,
            threads,
            drawn,
        }
    }

    /// `None` when the layer is not to be read any more, in any look.
    pub fn set_source(&self, layer: LayerId, source: Option<Source>) {
        let mut state = self.shared.lock();
        match source {
            Some(source) => state.sources.insert(layer, Arc::new(source)),
            None => {
                state.looks.retain(|(of, _), _| *of != layer);
                state.sources.remove(&layer)
            }
        };
        // Those that have its file open close it.
        self.shared.changed.notify_all();
    }

    /// How a view shows a layer otherwise than the map does, for the tiles of its look. `None` when it shows it as the map
    /// does.
    pub fn set_look(&self, layer: LayerId, look: Look, source: Option<Source>) {
        let mut state = self.shared.lock();
        match source {
            Some(source) => state.looks.insert((layer, look), Arc::new(source)),
            None => state.looks.remove(&(layer, look)),
        };
        self.shared.changed.notify_all();
    }

    /// Forgets the sources of a look, which a view that has closed had.
    pub fn forget_look(&self, look: Look) {
        let mut state = self.shared.lock();
        state.looks.retain(|(_, of), _| *of != look);
    }

    /// What a view of the map wants now, in place of what it wanted before. The views take turns: the most urgent tile of
    /// each, then the next of each, and a tile that both want is asked for once.
    pub fn want(&self, view: usize, wanted: Vec<Wanted>) {
        let mut state = self.shared.lock();
        state.wanted_by[view] = wanted;
        let all = in_turn(&state.wanted_by, |wanted| wanted.key);
        let is_empty = all.is_empty();
        state.wanted = all;
        if !is_empty {
            self.shared.changed.notify_all();
        }
    }

    /// No view wants anything now: what was asked for names tiles that are gone.
    pub fn want_nothing(&self) {
        let mut state = self.shared.lock();
        state.wanted_by = Default::default();
        state.wanted.clear();
    }

    pub fn next_drawn(&self) -> Option<Drawn> {
        self.drawn.try_recv().ok()
    }

    /// Nothing is left to draw or to close.
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        let state = self.shared.lock();
        let has_source = |wanted: &Wanted| state.source_of(&wanted.key).is_some();
        let is_closed = state
            .open
            .keys()
            .all(|layer| state.sources.contains_key(layer));
        is_closed && state.in_work.is_empty() && !state.wanted.iter().any(has_source)
    }

    /// Something to close the file of a layer with, from another thread.
    pub fn closer(&self) -> Closer {
        Closer(self.shared.clone())
    }

    /// Ends the threads, and says whether all have ended in time.
    pub fn stop(&mut self, within: Duration) -> bool {
        self.shared.lock().stop = true;
        self.shared.changed.notify_all();
        let deadline = Instant::now() + within;
        while self.threads.iter().any(|thread| !thread.is_finished()) {
            if Instant::now() > deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
        true
    }
}

pub struct Closer(Arc<Shared>);

impl Closer {
    /// Takes the source of a layer away and waits until no thread has its file open. Says whether that came about.
    pub fn close(&self, layer: LayerId, within: Duration) -> bool {
        let mut state = self.0.lock();
        state.sources.remove(&layer);
        state.looks.retain(|(of, _), _| *of != layer);
        self.0.changed.notify_all();
        let is_open = |state: &mut State| state.open.contains_key(&layer);
        let (state, _) = self
            .0
            .changed
            .wait_timeout_while(state, within, is_open)
            .unwrap_or_else(PoisonError::into_inner);
        !state.open.contains_key(&layer)
    }
}

struct Open {
    /// As in [`Version`].
    file: u64,
    raster: PlacedRaster,
    /// Goes after the raster, since temporary files go with it.
    _opened: LayerFile,
    /// Those of the heights that shade it, with the version of their layer.
    heights: Option<(u64, PlacedRaster, LayerFile)>,
}

type Draw =
    fn(&mut HashMap<LayerId, Open>, &Arc<Source>, &[Wanted]) -> Result<Vec<Picture>, String>;

fn work(shared: &Shared, sender: &Sender<Drawn>, context: &egui::Context, draw: Draw) {
    let mut open: HashMap<LayerId, Open> = HashMap::new();
    loop {
        let mut state = shared.lock();
        let (source, tiles) = loop {
            let is_old = |layer: &LayerId, open: &Open| {
                state
                    .sources
                    .get(layer)
                    .is_none_or(|source| source.version.file != open.file)
            };
            let old: Vec<LayerId> = open
                .iter()
                .filter(|(layer, open)| is_old(layer, open))
                .map(|(layer, _)| *layer)
                .collect();
            if state.stop || !old.is_empty() {
                // Closing can take a while, so it happens outside the lock.
                drop(state);
                let closing = if old.is_empty() {
                    open.keys().copied().collect()
                } else {
                    old
                };
                for &layer in &closing {
                    open.remove(&layer);
                }
                state = shared.lock();
                for layer in closing {
                    if let Some(count) = state.open.get_mut(&layer) {
                        *count -= 1;
                        if *count == 0 {
                            state.open.remove(&layer);
                        }
                    }
                }
                shared.changed.notify_all();
                if state.stop && open.is_empty() {
                    return;
                }
                continue;
            }
            match state.take() {
                Some(taken) => break taken,
                None => {
                    state = shared
                        .changed
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
        };
        let layer = tiles[0].key.layer;
        if !open.contains_key(&layer) {
            // Before the file is opened, so that whoever waits for it to be closed knows.
            *state.open.entry(layer).or_default() += 1;
        }
        drop(state);

        // A panic ends only this piece of work. The file is opened again for the next one.
        let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<_, String> {
            let pictures = draw(&mut open, &source, &tiles)?;
            Ok((pictures, heights_of(&open, &tiles)?))
        }))
        .unwrap_or_else(|_| Err("drawing it stopped unexpectedly".into()));
        let results: Vec<_> = match outcome {
            Ok((pictures, heights)) => pictures
                .into_iter()
                .zip(heights)
                .map(|(picture, heights)| (Ok(picture), heights))
                .collect(),
            Err(message) => {
                open.remove(&layer);
                tiles.iter().map(|_| (Err(message.clone()), None)).collect()
            }
        };
        let mut state = shared.lock();
        if !open.contains_key(&layer)
            && let Some(count) = state.open.get_mut(&layer)
        {
            *count -= 1;
            if *count == 0 {
                state.open.remove(&layer);
                shared.changed.notify_all();
            }
        }
        for tile in &tiles {
            state.in_work.remove(&tile.key);
        }
        drop(state);
        for (tile, (result, heights)) in tiles.iter().zip(results) {
            // Fails only when the window is gone.
            let _ = sender.send(Drawn {
                key: tile.key,
                version: source.version,
                result,
                heights,
                is_smooth: source.is_smooth(),
            });
        }
        context.request_repaint();
    }
}

impl State {
    /// What a tile is drawn from: the source of its look, else that of the map.
    fn source_of(&self, key: &TileKey) -> Option<&Arc<Source>> {
        let source = self.sources.get(&key.layer)?;
        Some(self.looks.get(&(key.layer, key.look)).unwrap_or(source))
    }

    /// The most urgent tile, with others of its row if they are best drawn together.
    fn take(&mut self) -> Option<(Arc<Source>, Vec<Wanted>)> {
        let is_free = |state: &State, wanted: &Wanted| {
            state.source_of(&wanted.key).is_some() && !state.in_work.contains(&wanted.key)
        };
        let first = self
            .wanted
            .iter()
            .position(|wanted| is_free(self, wanted))?;
        let first = self.wanted[first];
        let source = self.source_of(&first.key)?.clone();
        let mut tiles = vec![first];
        if matches!(
            source.what,
            What::Raster {
                has_wide_blocks: true,
                ..
            }
        ) {
            let TileKey {
                layer,
                look,
                level,
                y,
                ..
            } = first.key;
            let mut row: Vec<Wanted> = self
                .wanted
                .iter()
                .filter(|wanted| {
                    let key = wanted.key;
                    let is_of_row =
                        (key.layer, key.look, key.level, key.y) == (layer, look, level, y);
                    is_of_row && is_free(self, wanted)
                })
                .copied()
                .collect();
            row.sort_by_key(|wanted| wanted.key.x);
            row.dedup_by_key(|wanted| wanted.key.x);
            // Only those next to each other.
            let runs = row.chunk_by(|one, next| next.key.x == one.key.x + 1);
            for run in runs.flat_map(|run| run.chunks(MOST_TOGETHER)) {
                if run.iter().any(|wanted| wanted.key == first.key) {
                    tiles = run.to_vec();
                }
            }
        }
        for tile in &tiles {
            self.in_work.insert(tile.key);
        }
        self.wanted
            .retain(|wanted| !self.in_work.contains(&wanted.key));
        Some((source, tiles))
    }
}

/// The heights that the tiles want, from the raster that drew them.
fn heights_of(
    open: &HashMap<LayerId, Open>,
    tiles: &[Wanted],
) -> Result<Vec<Option<HeightGrid>>, String> {
    let raster = open.get(&tiles[0].key.layer).map(|open| &open.raster);
    let heights = |tile: &Wanted| match (tile.heights, raster) {
        (Some(band), Some(raster)) => raster
            .heights(band, tile.area, CELLS)
            .map(Some)
            .map_err(|error| format!("its heights cannot be read: {error}")),
        _ => Ok(None),
    };
    tiles.iter().map(heights).collect()
}

/// Draws tiles that lie next to each other from west to east.
fn draw(
    open: &mut HashMap<LayerId, Open>,
    source: &Arc<Source>,
    tiles: &[Wanted],
) -> Result<Vec<Picture>, String> {
    let layer = tiles[0].key.layer;
    let (file, style, map, shading) = match &source.what {
        What::Raster {
            file,
            style,
            map,
            shading,
            ..
        } => (file, style, map, shading),
        // Never several at once, and nothing to open.
        What::Vector {
            features,
            style,
            left_out,
        } => {
            let left_out = left_out.as_deref().map_or(&[][..], Vec::as_slice);
            let draw =
                |tile: &Wanted| features.draw_leaving_out(style, tile.area, TILE, TILE, left_out);
            let pictures: Result<Vec<Picture>, _> = tiles.iter().map(draw).collect();
            return pictures.map_err(|error| error.to_string());
        }
    };
    if let Entry::Vacant(place) = open.entry(layer) {
        let raster = file.open_to_draw()?;
        let raster = PlacedRaster::new(raster, map.as_ref()).map_err(|error| error.to_string())?;
        place.insert(Open {
            file: source.version.file,
            raster,
            _opened: file.clone(),
            heights: None,
        });
    }
    let opened = open.get_mut(&layer).expect("it was opened");
    if shading.is_none() {
        // So that their file can be replaced.
        opened.heights = None;
    }
    if let Some(shading) = shading
        && opened
            .heights
            .as_ref()
            .is_none_or(|(version, ..)| *version != shading.version)
    {
        // The old ones are closed first.
        opened.heights = None;
        let heights = shading.file.open_to_draw()?;
        let heights =
            PlacedRaster::new(heights, map.as_ref()).map_err(|error| error.to_string())?;
        opened.heights = Some((shading.version, heights, shading.file.clone()));
    }
    let raster = &opened.raster;
    let area = tiles
        .iter()
        .map(|tile| tile.area)
        .reduce(|all, area| all.with(&area))
        .expect("there is a tile");
    let mut drawing = raster
        .draw(style, area, TILE * tiles.len(), TILE)
        .map_err(|error| error.to_string())?;
    if let (Some(shading), Some((_, heights, _))) = (shading, &opened.heights) {
        let shaded = heights.shade(&mut drawing.picture, &shading.shade, area);
        shaded.map_err(|error| format!("its heights cannot shade it: {error}"))?;
    }
    (raster.draw_contours(&mut drawing.picture, style, area))
        .map_err(|error| format!("its contour lines cannot be drawn: {error}"))?;
    if tiles.len() == 1 {
        return Ok(vec![drawing.picture]);
    }
    let row = drawing.picture.width * 4;
    let cut = |index: usize| {
        let rgba = drawing
            .picture
            .rgba
            .chunks_exact(row)
            .flat_map(|pixels| &pixels[index * TILE * 4..(index + 1) * TILE * 4])
            .copied()
            .collect();
        Picture {
            width: TILE,
            height: TILE,
            rgba,
        }
    };
    Ok((0..tiles.len()).map(cut).collect())
}

#[cfg(test)]
mod tests {
    use geotiffy_core::{
        ContourLines, Drawn, LayerData, Light, Map, Raster, RasterLayer, draw_map,
    };

    use super::*;

    fn layer(raster: &Raster) -> LayerId {
        let (info, style) = (raster.info().clone(), raster.first_style().unwrap());
        let data = LayerData::Raster(Box::new(RasterLayer {
            info,
            style,
            live: None,
        }));
        Map::default().add("map", data)
    }

    #[test]
    fn a_panic_while_drawing_is_reported_and_the_next_tile_is_drawn() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("map.tif");
        test_files::write(&file, "ZSTD");
        let raster = Raster::open(&file).unwrap();
        let mut reader = Reader::drawing_with(&egui::Context::default(), |open, source, tiles| {
            let pictures = draw(open, source, tiles);
            assert!(tiles[0].key.x != 0, "on purpose");
            pictures
        });
        let layer = layer(&raster);
        let source = Source {
            version: Version { file: 1, style: 1 },
            what: What::Raster {
                style: Box::new(raster.first_style().unwrap()),
                file: LayerFile::new(file),
                map: None,
                has_wide_blocks: false,
                shading: None,
            },
        };
        reader.set_source(layer, Some(source));
        let area = Area {
            west: 500_000.0,
            south: 4_981_000.0,
            east: 502_000.0,
            north: 4_983_000.0,
        };
        // More panics than there are threads, so that none can be left if a panic ends one.
        for x in [0; MOST_THREADS + 2].into_iter().chain([1]) {
            let (level, y) = (0, 0);
            let key = TileKey {
                layer,
                look: Look::Map,
                level,
                x,
                y,
            };
            reader.want(
                0,
                vec![Wanted {
                    key,
                    area,
                    heights: None,
                }],
            );
            let drawn = reader.drawn.recv_timeout(Duration::from_secs(20)).unwrap();
            assert_eq!(drawn.key, key);
            match drawn.result {
                Ok(picture) => assert!(x == 1 && picture.width == TILE),
                Err(message) => assert!(x == 0 && message.contains("stopped unexpectedly")),
            }
        }
        assert!(reader.closer().close(layer, Duration::from_secs(20)));
        assert!(reader.stop(Duration::from_secs(20)));
    }

    #[test]
    fn a_tile_wanted_with_heights_comes_with_those_of_its_area_and_a_missing_band_is_a_problem() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("hills.tif");
        test_files::write_hills(&file, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
        let raster = Raster::open(&file).unwrap();
        let layer = layer(&raster);
        let mut reader = Reader::new(&egui::Context::default());
        let source = Source {
            version: Version { file: 1, style: 1 },
            what: What::Raster {
                style: Box::new(raster.first_style().unwrap()),
                file: LayerFile::new(file.clone()),
                map: None,
                has_wide_blocks: false,
                shading: None,
            },
        };
        reader.set_source(layer, Some(source));
        let placed = PlacedRaster::new(Raster::open(&file).unwrap(), None).unwrap();
        let extent = placed.extent();
        let area = Area {
            east: extent.west + extent.width() / 2.0,
            south: extent.north - extent.height() / 2.0,
            ..extent
        };
        let wanted = |x: i64, heights: Option<usize>| Wanted {
            key: TileKey {
                layer,
                look: Look::Map,
                level: 0,
                x,
                y: 0,
            },
            area,
            heights,
        };
        let drawn = |wanted: Wanted| {
            reader.want(0, vec![wanted]);
            let drawn = reader.drawn.recv_timeout(Duration::from_secs(20)).unwrap();
            assert_eq!(drawn.key, wanted.key);
            drawn
        };
        let with = drawn(wanted(0, Some(1)));
        assert!(with.result.is_ok());
        let heights = with.heights.unwrap();
        let read = placed.heights(1, area, CELLS).unwrap();
        assert_eq!((heights.area, heights.cells), (read.area, read.cells));
        let bits = |grid: &HeightGrid| grid.heights.iter().map(|h| h.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&heights), bits(&read));
        assert!(heights.range().unwrap().1 > heights.range().unwrap().0);
        let without = drawn(wanted(1, None));
        assert!(without.result.is_ok() && without.heights.is_none());
        let wrong = drawn(wanted(2, Some(2)));
        let problem = wrong.result.err().unwrap();
        assert!(
            problem.contains("heights") && problem.contains("band 2"),
            "{problem}"
        );
        assert!(wrong.heights.is_none());
        assert!(reader.closer().close(layer, Duration::from_secs(20)));
        assert!(reader.stop(Duration::from_secs(20)));
    }

    #[test]
    fn a_shaded_tile_is_drawn_as_the_map_draws_it_and_lets_go_of_the_heights_once_unshaded() {
        let folder = tempfile::tempdir().unwrap();
        let colours = folder.path().join("colours.tif");
        let heights = folder.path().join("heights.tif");
        for path in [&colours, &heights] {
            test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
        }
        let raster = Raster::open(&colours).unwrap();
        let style = raster.first_style().unwrap();
        let map = Crs::from_epsg(32631).unwrap();
        let shade = Shade::new(1, Light::USUAL);
        let source = |shading: Option<Box<Shading>>| {
            Arc::new(Source {
                version: Version { file: 1, style: 1 },
                what: What::Raster {
                    file: LayerFile::new(colours.clone()),
                    style: Box::new(style.clone()),
                    map: Some(map.clone()),
                    has_wide_blocks: false,
                    shading,
                },
            })
        };
        let shading = |version| {
            Some(Box::new(Shading {
                file: LayerFile::new(heights.clone()),
                version,
                shade,
            }))
        };
        let placed =
            |path: &std::path::Path| PlacedRaster::new(Raster::open(path).unwrap(), Some(&map));
        let (plain, lit) = (placed(&colours).unwrap(), placed(&heights).unwrap());
        let area = plain.extent();
        let layer = layer(&raster);
        let key = TileKey {
            layer,
            look: Look::Map,
            level: 0,
            x: 0,
            y: 0,
        };
        let tile = [Wanted {
            key,
            area,
            heights: None,
        }];
        let mut open = HashMap::new();
        let shaded = draw(&mut open, &source(shading(1)), &tile).unwrap();
        let drawn = Drawn::Raster {
            raster: &plain,
            style: &style,
            opacity: 1.0,
            shade: Some((&lit, shade)),
        };
        let wanted = draw_map(&[drawn], area, TILE, TILE).unwrap().picture;
        assert!(shaded == [wanted]);
        // Opened again for heights that have changed.
        draw(&mut open, &source(shading(2)), &tile).unwrap();
        assert_eq!(open[&layer].heights.as_ref().unwrap().0, 2);
        let unshaded = draw(&mut open, &source(None), &tile).unwrap();
        assert!(unshaded != shaded);
        assert!(open[&layer].heights.is_none());
    }

    /// Their labels are drawn for the whole view, and not in tiles.
    #[test]
    fn a_tile_has_the_contour_lines_of_its_style_over_its_shading_as_the_map_draws_them() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("hills.tif");
        test_files::write_hills(&path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
        let raster = Raster::open(&path).unwrap();
        let map = Crs::from_epsg(32631).unwrap();
        let lines = ContourLines {
            has_labels: false,
            ..ContourLines::new()
        };
        let style = Style {
            contours: Some(lines.clone()),
            ..raster.first_style().unwrap()
        };
        let shade = Shade::new(1, Light::USUAL);
        let source = |style: &Style| {
            Arc::new(Source {
                version: Version { file: 1, style: 1 },
                what: What::Raster {
                    file: LayerFile::new(path.clone()),
                    style: Box::new(style.clone()),
                    map: Some(map.clone()),
                    has_wide_blocks: false,
                    shading: Some(Box::new(Shading {
                        file: LayerFile::new(path.clone()),
                        version: 1,
                        shade,
                    })),
                },
            })
        };
        let placed = PlacedRaster::new(Raster::open(&path).unwrap(), Some(&map)).unwrap();
        let area = placed.extent();
        let key = TileKey {
            layer: layer(&raster),
            look: Look::Map,
            level: 0,
            x: 0,
            y: 0,
        };
        let tile = [Wanted {
            key,
            area,
            heights: None,
        }];
        let mut open = HashMap::new();
        let lined = draw(&mut open, &source(&style), &tile).unwrap();
        let drawn = Drawn::Raster {
            raster: &placed,
            style: &style,
            opacity: 1.0,
            shade: Some((&placed, shade)),
        };
        let wanted = draw_map(&[drawn], area, TILE, TILE).unwrap().picture;
        assert!(lined == [wanted]);
        let plain = Style {
            contours: None,
            ..style.clone()
        };
        assert!(draw(&mut open, &source(&plain), &tile).unwrap() != lined);
        let labelled = Style {
            contours: Some(ContourLines {
                has_labels: true,
                ..lines
            }),
            ..style
        };
        assert!(draw(&mut open, &source(&labelled), &tile).unwrap() == lined);
    }

    #[test]
    fn tiles_drawn_together_are_the_same_as_one_by_one() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("large.tif");
        test_files::write_large(&file);
        let raster = Raster::open(&file).unwrap();
        let source = Arc::new(Source {
            version: Version { file: 1, style: 1 },
            what: What::Raster {
                style: Box::new(raster.first_style().unwrap()),
                file: LayerFile::new(file),
                map: None,
                has_wide_blocks: true,
                shading: None,
            },
        });
        let layer = layer(&raster);
        let side = TILE as f64;
        let tile = |x: i64| Wanted {
            key: TileKey {
                layer,
                look: Look::Map,
                level: 0,
                x,
                y: 1,
            },
            area: Area {
                west: x as f64 * side,
                east: (x + 1) as f64 * side,
                north: -side,
                south: -2.0 * side,
            },
            heights: None,
        };
        let mut open = HashMap::new();
        let together = draw(&mut open, &source, &[tile(2), tile(3), tile(4)]).unwrap();
        assert_eq!(together.len(), 3);
        for (x, picture) in (2..).zip(together) {
            assert!(
                draw(&mut open, &source, &[tile(x)]).unwrap() == [picture],
                "{x}"
            );
        }

        let mut state = State {
            sources: HashMap::from([(layer, source)]),
            wanted: [7, 4, 2, 3, 9].map(tile).to_vec(),
            ..State::default()
        };
        let mut taken = || -> Vec<i64> {
            let (_, tiles) = state.take().unwrap();
            tiles.iter().map(|tile| tile.key.x).collect()
        };
        assert_eq!(
            [taken(), taken(), taken()],
            [vec![7], vec![2, 3, 4], vec![9]]
        );
        assert!(state.take().is_none());
    }

    #[test]
    fn the_views_take_turns_with_their_tiles_and_one_that_both_want_is_asked_for_once() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("small.tif");
        test_files::write(&file, "ZSTD");
        let layer = layer(&Raster::open(&file).unwrap());
        let tile = |x: i64| Wanted {
            key: TileKey {
                layer,
                look: Look::Map,
                level: 0,
                x,
                y: 0,
            },
            area: Area {
                west: 0.0,
                east: 1.0,
                north: 1.0,
                south: 0.0,
            },
            heights: None,
        };
        // Without a source for the layer nothing is taken, so what is wanted stays as it is.
        let mut reader = Reader::new(&egui::Context::default());
        let wanted = |reader: &Reader| -> Vec<i64> {
            let state = reader.shared.lock();
            state.wanted.iter().map(|wanted| wanted.key.x).collect()
        };
        reader.want(0, [1, 2, 3].map(tile).to_vec());
        reader.want(1, [7, 2, 8, 9].map(tile).to_vec());
        assert_eq!(wanted(&reader), [1, 7, 2, 3, 8, 9]);
        reader.want(0, Vec::new());
        assert_eq!(wanted(&reader), [7, 2, 8, 9]);
        reader.want(0, vec![tile(4)]);
        reader.want_nothing();
        assert!(wanted(&reader).is_empty());
        reader.want(1, vec![tile(5)]);
        assert_eq!(wanted(&reader), [5]);
        assert!(reader.stop(Duration::from_secs(20)));
    }
    #[test]
    fn a_tile_is_drawn_as_its_view_shows_the_layer_or_else_as_the_map_does() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("small.tif");
        test_files::write(&file, "ZSTD");
        let raster = Raster::open(&file).unwrap();
        let layer = layer(&raster);
        let source = |style: u64| Source {
            version: Version { file: 1, style },
            what: What::Raster {
                style: Box::new(raster.first_style().unwrap()),
                file: LayerFile::new(file.clone()),
                map: None,
                has_wide_blocks: false,
                shading: None,
            },
        };
        let tile = |look: Look| Wanted {
            key: TileKey {
                layer,
                look,
                level: 0,
                x: 0,
                y: 0,
            },
            area: Area {
                west: 0.0,
                east: 1.0,
                north: 1.0,
                south: 0.0,
            },
            heights: None,
        };
        let looks = [Look::View(1), Look::View(0), Look::Map];
        let mut state = State {
            sources: HashMap::from([(layer, Arc::new(source(1)))]),
            looks: HashMap::from([((layer, Look::View(1)), Arc::new(source(2)))]),
            wanted: looks.map(tile).to_vec(),
            ..State::default()
        };
        let mut taken = || {
            let (source, tiles) = state.take().unwrap();
            (tiles[0].key.look, source.version.style)
        };
        assert_eq!(
            [taken(), taken(), taken()],
            [(Look::View(1), 2), (Look::View(0), 1), (Look::Map, 1)]
        );

        // Nothing of a layer that the map no longer shows is drawn, in any look.
        let reader = Reader::new(&egui::Context::default());
        reader.set_source(layer, Some(source(1)));
        reader.set_look(layer, Look::View(1), Some(source(2)));
        reader.set_source(layer, None);
        let state = reader.shared.lock();
        assert!(state.looks.is_empty() && state.source_of(&tile(Look::View(1)).key).is_none());
        drop(state);

        // A view that closes forgets its looks, and the other keeps its own.
        reader.set_source(layer, Some(source(1)));
        reader.set_look(layer, Look::View(0), Some(source(3)));
        reader.set_look(layer, Look::View(1), Some(source(2)));
        reader.forget_look(Look::View(1));
        let state = reader.shared.lock();
        let style = |look| (state.source_of(&tile(look).key)).map(|source| source.version.style);
        assert_eq!(
            [style(Look::View(1)), style(Look::View(0))],
            [Some(1), Some(3)]
        );
        drop(state);
        let mut reader = reader;
        assert!(reader.stop(Duration::from_secs(20)));
    }
}
