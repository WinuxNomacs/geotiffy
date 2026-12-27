//! A map as tiles for web maps and phones: a folder of pictures, or one MBTiles file. Every level is drawn from the layers, and
//! not shrunk from a finer one, so that lines and letters have their size at each.
//!
//! Tiles are numbered as in [`crate::basemap`]. Those in which the map shows nothing are not written.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::RangeInclusive;
use std::path::Path;
use std::thread;

use serde_json::json;

use crate::basemap::{FINEST_LEVEL, HALF, TileNumber};
use crate::compute::join_all;
use crate::crs::Crs;
use crate::database::{Database, Given};
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};
use crate::labels::Labels;
use crate::map_picture::{Drawn, STRIP, draw_part, labels_of};
use crate::new_file::{NewFile, NewFolder};
use crate::picture::{Picture, lossy};
use crate::placed::Area;
use crate::placed_features::VectorStyle;
use crate::project::{LayerContent, OpenedProject, Project, Shown};
use crate::raster::Raster;
use crate::ruler::Ruler;
use crate::style::Style;

/// The most tiles that are made at once.
pub const MOST_MAP_TILES: u64 = 1_000_000;

/// The ending of a file with all tiles in it.
pub const MBTILES_ENDING: &str = "mbtiles";

/// The finest level of a map without a raster, unless another is asked for: a pixel is about half a metre wide.
const FINEST_OF_SHAPES: u8 = 18;

/// How well JPEG and WebP keep the tiles when nobody says.
pub const USUAL_TILE_QUALITY: u8 = 85;

/// How many tiles along each side of a net over the finest level are drawn to estimate the size of all.
const SAMPLED: u32 = 3;

/// The part of the work that drawing and writing is. The rest is reading back.
const WRITING: f64 = 0.95;

/// The kind of picture each tile is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TileFormat {
    /// See-through where the map shows nothing, and loses no detail.
    #[default]
    Png,
    /// White where the map shows nothing. Small, and loses detail.
    Jpeg,
    /// See-through where the map shows nothing. Smaller still, and loses detail. Older programs cannot show it.
    WebP,
}

impl TileFormat {
    pub const ALL: [TileFormat; 3] = [TileFormat::Png, TileFormat::Jpeg, TileFormat::WebP];

    pub fn name(self) -> &'static str {
        match self {
            TileFormat::Png => "PNG",
            TileFormat::Jpeg => "JPEG",
            TileFormat::WebP => "WebP",
        }
    }

    /// The format that a word names, as commands and Python take it.
    pub fn named(name: &str) -> Option<TileFormat> {
        (TileFormat::ALL.into_iter()).find(|format| format.name().eq_ignore_ascii_case(name))
    }

    /// What the names of its files end in, which is also what an MBTiles file calls it.
    fn ending(self) -> &'static str {
        match self {
            TileFormat::Png => "png",
            TileFormat::Jpeg => "jpg",
            TileFormat::WebP => "webp",
        }
    }

    /// Whether a quality can be chosen.
    pub fn has_quality(self) -> bool {
        self != TileFormat::Png
    }
}

/// How map tiles are made.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TileOptions {
    /// The coarsest and the finest level, at most [`FINEST_LEVEL`]. Without them, from the one where the map is no larger than
    /// a tile to the one that shows its finest raster as it is.
    pub levels: Option<RangeInclusive<u8>>,
    pub format: TileFormat,
    /// Twice as many pixels along each side of a tile, 512, for screens with small ones: lines and letters have twice as many
    /// too.
    pub is_double: bool,
    /// From 1 to 100, for JPEG and WebP. Without it, [`USUAL_TILE_QUALITY`].
    pub quality: Option<u8>,
    /// What the tiles call the map. Without it, the name of the result.
    pub name: Option<String>,
}

impl TileOptions {
    fn side(&self) -> usize {
        match self.is_double {
            true => 512,
            false => 256,
        }
    }

    /// The side of a pixel of a level, in metres of Web Mercator.
    fn pixel(&self, level: u8) -> f64 {
        2.0 * HALF / f64::from(1_u32 << level) / self.side() as f64
    }

    fn check(&self) -> Result<()> {
        if let Some(levels) = &self.levels {
            if levels.is_empty() {
                return Err(Error::new(
                    "the coarsest level has to come before the finest",
                ));
            }
            if *levels.end() > FINEST_LEVEL {
                return Err(Error::new(format!(
                    "the finest level is at most {FINEST_LEVEL}"
                )));
            }
        }
        match self.quality {
            Some(_) if !self.format.has_quality() => {
                Err(Error::new("PNG keeps every detail, so it takes no quality"))
            }
            Some(quality) if !(1..=100).contains(&quality) => {
                Err(Error::new("the quality goes from 1 to 100"))
            }
            _ => Ok(()),
        }
    }
}

/// A level of map tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileLevel {
    pub level: u8,
    pub tiles: u64,
}

/// What making tiles of a map would take.
#[derive(Debug, Clone, PartialEq)]
pub struct TilePlan {
    /// From the coarsest on, each with the tiles that its layers lie in. Those that show nothing are not written, and labels
    /// that reach beyond the layers take more.
    pub levels: Vec<TileLevel>,
    /// About how many bytes the tiles take together, as a few of them that were drawn have it.
    pub estimated_bytes: u64,
    /// What is left out.
    pub notes: Vec<String>,
}

impl TilePlan {
    pub fn tiles(&self) -> u64 {
        self.levels.iter().map(|level| level.tiles).sum()
    }
}

/// The map tiles that were made.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedTiles {
    /// From the coarsest on, those that hold a tile.
    pub levels: Vec<TileLevel>,
    /// Of the tiles together.
    pub bytes: u64,
    /// Where they lie, in degrees: west, south, east and north.
    pub bounds: [f64; 4],
    /// What was left out.
    pub notes: Vec<String>,
    /// Some of them were drawn from samples, since a file is large and has no overviews.
    pub is_rough: bool,
}

impl SavedTiles {
    pub fn tiles(&self) -> u64 {
        self.levels.iter().map(|level| level.tiles).sum()
    }
}

/// Whether a result of this name is one file, and not a folder.
pub fn is_one_file(result: &Path) -> bool {
    (result.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case(MBTILES_ENDING))
}

impl Project {
    /// What it would take to make tiles of the map: how many there are at each level, and about how large they are.
    pub fn plan_tiles(&self, options: &TileOptions, on_progress: OnProgress) -> Result<TilePlan> {
        let mut made = || {
            let map = TiledMap::open(self, options, on_progress)?;
            let levels: Vec<TileLevel> = (map.levels.clone())
                .map(|level| TileLevel {
                    level,
                    tiles: map.span(level, None).count(),
                })
                .collect();
            let estimated_bytes = map.estimate(&levels, on_progress)?;
            Ok(TilePlan {
                levels,
                estimated_bytes,
                notes: map.notes,
            })
        };
        made().map_err(|error: Error| error.context("cannot make map tiles"))
    }

    /// Makes tiles of the map as it is shown, in Web Mercator: its visible layers with their styles and labels, over all that
    /// they cover. Basemaps, whose tiles belong to others, and decorations, which every tile would cut or repeat, are left
    /// out. A `result` that ends in `.mbtiles` is one file. Any other is a folder with a picture for each tile, as
    /// `{level}/{column}/{row}.png` with rows counted from the north, and with `tiles.json`, which describes them: a folder
    /// that holds anything is never replaced, also not with `overwrite`.
    pub fn save_tiles(
        &self,
        options: &TileOptions,
        result: &Path,
        overwrite: bool,
        on_progress: OnProgress,
    ) -> Result<SavedTiles> {
        let mut made = || {
            options.check()?;
            let sources: Vec<&Path> = self.files().collect();
            // Before the long work of reading and drawing.
            let mut store = Store::create(result, &sources, overwrite)?;
            let map = TiledMap::open(self, options, on_progress)?;
            let mut made = map.write(&mut store, &mut |done| on_progress(done * WRITING))?;
            made.levels.retain(|level| level.tiles > 0);
            if made.levels.is_empty() {
                return Err(Error::new("the map shows nothing at these levels"));
            }
            let stem = result.file_stem().unwrap_or_default().to_string_lossy();
            let name = options.name.as_deref().unwrap_or(&stem);
            store.finish(name, options, &made, &mut |done| {
                on_progress(WRITING + done * (1.0 - WRITING))
            })?;
            Ok(SavedTiles {
                levels: made.levels,
                bytes: made.bytes,
                bounds: made.bounds,
                notes: map.notes,
                is_rough: made.is_rough,
            })
        };
        made().map_err(|error: Error| {
            error.context(format_args!("cannot write {}", result.display()))
        })
    }
}

/// A map opened to be cut into tiles.
struct TiledMap {
    opened: OpenedProject,
    /// For each layer: the style of a raster with the ranges that its colours have in all of the map.
    rasters: Vec<Option<Style>>,
    vectors: Vec<Option<VectorStyle>>,
    /// All that the layers cover, in Web Mercator.
    area: Area,
    /// What the features among them cover, and how many pixels their lines and points reach beyond that.
    features: Option<(Area, f64)>,
    levels: RangeInclusive<u8>,
    ruler: Ruler,
    options: TileOptions,
    notes: Vec<String>,
}

/// The columns and rows of a level that are drawn, each up to and without the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    columns: (u32, u32),
    rows: (u32, u32),
}

impl Span {
    fn across(&self) -> u32 {
        self.columns.1 - self.columns.0
    }

    fn down(&self) -> u32 {
        self.rows.1 - self.rows.0
    }

    fn count(&self) -> u64 {
        u64::from(self.across()) * u64::from(self.down())
    }
}

/// Which tiles of a level hold any of what lies between two places counted in tiles.
fn tiles_between(from: f64, to: f64, level: u8) -> (u32, u32) {
    // Within what the numbers can be off by, what ends at an edge does not reach into the next tile.
    const HARDLY: f64 = 1e-6;
    let count = f64::from(1_u32 << level);
    let first = (from + HARDLY).floor().clamp(0.0, count - 1.0);
    let end = (to - HARDLY).ceil().clamp(first + 1.0, count);
    (first as u32, end as u32)
}

/// What the tiles that were written are.
struct Made {
    levels: Vec<TileLevel>,
    bytes: u64,
    bounds: [f64; 4],
    is_rough: bool,
}

/// A part of a level in one picture, cut into tiles.
struct Piece {
    drawing: Picture,
    level: u8,
    column: u32,
    row: u32,
}

impl TiledMap {
    fn open(project: &Project, options: &TileOptions, on_progress: OnProgress) -> Result<TiledMap> {
        options.check()?;
        let mercator = Crs::from_epsg(3857)?;
        let mut project = project.clone();
        let hidden = project.arranged.hidden(project.layers.len());
        let mut notes = Vec::new();
        for (layer, is_hidden) in project.layers.iter_mut().zip(hidden) {
            if let LayerContent::Basemap(service) = &layer.content {
                if layer.is_visible && !is_hidden {
                    notes.push(format!(
                        "the basemap {} is left out: its tiles belong to the service",
                        service.name
                    ));
                }
                layer.is_visible = false;
            }
        }
        if !project.arranged.decorations.is_empty() {
            notes.push(
                "the decorations of the map are left out: every tile would cut or repeat them"
                    .to_owned(),
            );
        }
        let opened = project.open_onto(&[], &[], Some(&mercator), on_progress)?;
        notes.extend(opened.notes.iter().cloned());
        if opened.layers.is_empty() {
            return Err(Error::new(
                "the map shows no layer that tiles can be made of",
            ));
        }

        let scale = if options.is_double { 2.0 } else { 1.0 };
        let world = Area {
            west: -HALF,
            south: -HALF,
            east: HALF,
            north: HALF,
        };
        let within = |area: Area| {
            let cut = Area {
                west: area.west.max(world.west),
                south: area.south.max(world.south),
                east: area.east.min(world.east),
                north: area.north.min(world.north),
            };
            (cut.west <= cut.east && cut.south <= cut.north).then_some(cut)
        };
        let (mut area, mut features): (Option<Area>, Option<(Area, f64)>) = (None, None);
        let mut finest_pixel = f64::INFINITY;
        for layer in &opened.layers {
            let extent = match &layer.content {
                Shown::Raster(_, raster, _) => {
                    finest_pixel = finest_pixel.min(raster.pixel_size());
                    within(raster.extent())
                }
                Shown::Vector(style, placed) => {
                    let extent = placed.extent().and_then(within);
                    if let Some(extent) = extent {
                        let reach = match style.reach() * scale {
                            reach if reach > 0.0 => reach + 1.0,
                            _ => 0.0,
                        };
                        features = Some(match features {
                            Some((all, most)) => (all.with(&extent), reach.max(most)),
                            None => (extent, reach),
                        });
                    }
                    extent
                }
                Shown::Basemap(_) => None,
            };
            area = match (area, extent) {
                (Some(area), Some(extent)) => Some(area.with(&extent)),
                (area, extent) => area.or(extent),
            };
        }
        let area = area.ok_or_else(|| {
            Error::new("nothing of the map lies where web maps reach, which is up to 85 degrees north and south")
        })?;

        let levels = options.levels.clone().unwrap_or_else(|| {
            let level = |size: f64, round: fn(f64) -> f64| {
                let level = round((2.0 * HALF / size).log2());
                level.clamp(0.0, f64::from(FINEST_LEVEL)) as u8
            };
            let finest = match finest_pixel.is_finite() {
                true => level(finest_pixel * options.side() as f64, f64::round),
                false => FINEST_OF_SHAPES,
            };
            let coarsest = level(area.width().max(area.height()), f64::floor);
            coarsest.min(finest)..=finest
        });

        let rasters = (opened.layers.iter())
            .map(|layer| match &layer.content {
                Shown::Raster(style, raster, _) => {
                    let mut style = raster.find_ranges(style, area)?;
                    if let Some(lines) = &mut style.contours {
                        lines.scale = scale as f32;
                    }
                    Ok(Some(style))
                }
                _ => Ok(None),
            })
            .collect::<Result<_>>()?;
        let vectors = (opened.layers.iter())
            .map(|layer| match &layer.content {
                Shown::Vector(style, _) => Some(style.clone().in_pixels(scale as f32)),
                _ => None,
            })
            .collect();
        let map = TiledMap {
            opened,
            rasters,
            vectors,
            area,
            features,
            levels,
            ruler: Ruler::new(Some(&mercator))?,
            options: options.clone(),
            notes,
        };
        let count: u64 = (map.levels.clone())
            .map(|level| map.span(level, None).count())
            .sum();
        if count > MOST_MAP_TILES {
            return Err(Error::new(format!(
                "the levels {} to {} have up to {count} tiles, and {MOST_MAP_TILES} is the most: choose a coarser finest level",
                map.levels.start(),
                map.levels.end()
            )));
        }
        Ok(map)
    }

    /// The tiles of a level that can show something: those that the layers touch, and what reaches beyond them, as labels
    /// do. `beyond` is in pixels of the level, counted from the north-west of the world: left, top, right and bottom.
    fn span(&self, level: u8, beyond: Option<[f64; 4]>) -> Span {
        let [left, top, right, bottom] = self.box_of(level, beyond);
        let side = self.options.side() as f64;
        Span {
            columns: tiles_between(left / side, right / side, level),
            rows: tiles_between(top / side, bottom / side, level),
        }
    }

    /// The same in pixels.
    fn box_of(&self, level: u8, beyond: Option<[f64; 4]>) -> [f64; 4] {
        let pixel = self.options.pixel(level);
        let of = |area: &Area, margin: f64| {
            [
                (area.west + HALF) / pixel - margin,
                (HALF - area.north) / pixel - margin,
                (area.east + HALF) / pixel + margin,
                (HALF - area.south) / pixel + margin,
            ]
        };
        let around = |one: [f64; 4], other: [f64; 4]| {
            [
                one[0].min(other[0]),
                one[1].min(other[1]),
                one[2].max(other[2]),
                one[3].max(other[3]),
            ]
        };
        let features = self.features.as_ref();
        let features = features.map(|(area, reach)| of(area, *reach));
        (features.into_iter().chain(beyond)).fold(of(&self.area, 0.0), around)
    }

    /// The layers that are shown at a level, from the bottom up.
    fn layers(&self, level: u8) -> Vec<Drawn<'_>> {
        // At the middle of the map for all of a level, so that no layer ends where two tiles meet.
        let scale = if self.options.is_double { 2.0 } else { 1.0 };
        let point = self.options.pixel(level) * scale;
        let at = self.ruler.scale(self.area.centre(), point);
        let layers = self
            .opened
            .layers
            .iter()
            .zip(self.rasters.iter().zip(&self.vectors));
        let shown = layers.filter(|(layer, _)| layer.scales.contains(at));
        shown
            .filter_map(|(layer, styles)| match (&layer.content, styles) {
                (Shown::Raster(_, raster, shading), (Some(style), _)) => Some(Drawn::Raster {
                    raster,
                    style,
                    opacity: layer.opacity,
                    shade: (shading.as_ref()).map(|(heights, shade)| (&**heights, *shade)),
                }),
                (Shown::Vector(_, features), (_, Some(style))) => Some(Drawn::Vector {
                    features,
                    style,
                    opacity: layer.opacity,
                    left_out: &[],
                }),
                _ => None,
            })
            .collect()
    }

    /// Where some tiles of a level side by side lie.
    fn part(&self, level: u8, (column, row): (u32, u32), (across, down): (u32, u32)) -> Area {
        let first = TileNumber {
            level,
            x: column,
            y: row,
        };
        let last = TileNumber {
            level,
            x: column + across - 1,
            y: row + down - 1,
        };
        let (first, last) = (first.area(), last.area());
        Area {
            west: first.west,
            north: first.north,
            east: last.east,
            south: last.south,
        }
    }

    /// Labels a whole level at once, so that each is whole across tiles, and gives them with the box in pixels of the level
    /// around all of them, and the tiles that it takes to show them.
    #[allow(clippy::type_complexity)]
    fn labels(
        &self,
        level: u8,
        layers: &[Drawn],
    ) -> Result<(Vec<Option<Labels>>, Span, Option<[f64; 4]>)> {
        let span = self.span(level, None);
        let side = self.options.side();
        let corner = (span.columns.0, span.rows.0);
        let area = self.part(level, corner, (span.across(), span.down()));
        let (width, height) = (span.across() as usize * side, span.down() as usize * side);
        let labels = labels_of(layers, area, width, height)?;
        let (left, top) = (f64::from(corner.0), f64::from(corner.1));
        let beyond = (labels.iter().flatten())
            .filter_map(Labels::around)
            .reduce(|one, other| {
                [
                    one[0].min(other[0]),
                    one[1].min(other[1]),
                    one[2].max(other[2]),
                    one[3].max(other[3]),
                ]
            })
            .map(|[west, north, east, south]| {
                let side = side as f64;
                [
                    left * side + f64::from(west),
                    top * side + f64::from(north),
                    left * side + f64::from(east),
                    top * side + f64::from(south),
                ]
            });
        Ok((labels, self.span(level, beyond), beyond))
    }

    /// Draws tiles side by side. `corner` is the first tile of the picture that the labels were placed in.
    fn draw(
        &self,
        level: u8,
        (layers, labels, corner): (&[Drawn], &[Option<Labels>], (u32, u32)),
        (column, row): (u32, u32),
        across: u32,
    ) -> Result<(Piece, bool)> {
        let side = self.options.side();
        let away = |place: u32, from: u32| (i64::from(place) - i64::from(from)) * side as i64;
        let drawn = draw_part(
            layers,
            labels,
            (away(column, corner.0), away(row, corner.1)),
            self.part(level, (column, row), (across, 1)),
            across as usize * side,
            side,
        )?;
        let piece = Piece {
            drawing: drawn.picture,
            level,
            column,
            row,
        };
        Ok((piece, drawn.is_rough))
    }

    fn write(&self, store: &mut Store, on_progress: OnProgress) -> Result<Made> {
        let planned = self.levels.clone();
        let planned: u64 = planned.map(|level| self.span(level, None).count()).sum();
        let side = self.options.side();
        let at_once = (STRIP / (side * side)) as u32;
        let (mut done, mut bytes, mut is_rough) = (0_u64, 0, false);
        let mut levels = Vec::new();
        // In pixels of the finest level that holds a tile.
        let mut bounds = None;
        for level in self.levels.clone() {
            let layers = self.layers(level);
            let (labels, span, beyond) = self.labels(level, &layers)?;
            let before = self.span(level, None);
            let corner = (before.columns.0, before.rows.0);
            let mut tiles = 0;
            for row in span.rows.0..span.rows.1 {
                for column in (span.columns.0..span.columns.1).step_by(at_once as usize) {
                    report(on_progress, done.min(planned) as usize, planned as usize)?;
                    let across = at_once.min(span.columns.1 - column);
                    let from = (&layers[..], &labels[..], corner);
                    let (piece, rough) = self.draw(level, from, (column, row), across)?;
                    is_rough |= rough;
                    let packed = piece.pack(&self.options)?;
                    tiles += packed.len() as u64;
                    bytes += packed
                        .iter()
                        .map(|(_, tile)| tile.len() as u64)
                        .sum::<u64>();
                    store.put(self.options.format, packed)?;
                    done += u64::from(across);
                }
            }
            if tiles > 0 {
                bounds = Some((level, self.box_of(level, beyond)));
            }
            levels.push(TileLevel { level, tiles });
        }
        Ok(Made {
            levels,
            bytes,
            bounds: bounds.map_or([0.0; 4], |(level, edges)| self.degrees(level, edges)),
            is_rough,
        })
    }

    /// A box in pixels of a level, made larger to whole ones, in degrees: west, south, east and north. A program that
    /// places the tiles by it then has each pixel in its place.
    fn degrees(&self, level: u8, [left, top, right, bottom]: [f64; 4]) -> [f64; 4] {
        const HARDLY: f64 = 1e-3;
        let world = f64::from(1_u32 << level) * self.options.side() as f64;
        let radius = HALF / std::f64::consts::PI;
        let pixel = self.options.pixel(level);
        let longitude = |x: f64| ((x.clamp(0.0, world) * pixel - HALF) / radius).to_degrees();
        let latitude = |y: f64| {
            let north = (HALF - y.clamp(0.0, world) * pixel) / radius;
            north.sinh().atan().to_degrees()
        };
        [
            longitude((left + HARDLY).floor()),
            latitude((bottom - HARDLY).ceil()),
            longitude((right - HARDLY).ceil()),
            latitude((top + HARDLY).floor()),
        ]
    }

    /// About how large all tiles are together: a few of the finest level are drawn, spread over the map.
    fn estimate(&self, levels: &[TileLevel], on_progress: OnProgress) -> Result<u64> {
        let level = *self.levels.end();
        let layers = self.layers(level);
        let span = self.span(level, None);
        let spread = |(first, end): (u32, u32)| {
            let count = SAMPLED.min(end - first);
            (0..count).map(move |index| {
                first
                    + (u64::from(end - first) * u64::from(2 * index + 1) / u64::from(2 * count))
                        as u32
            })
        };
        let all = SAMPLED.min(span.across()) * SAMPLED.min(span.down());
        let none: Vec<Option<Labels>> = layers.iter().map(|_| None).collect();
        let (mut done, mut bytes) = (0_u64, 0_u64);
        for row in spread(span.rows) {
            for column in spread(span.columns) {
                report(on_progress, done as usize, all as usize)?;
                // Without labels, which take little of a tile and long to place.
                let from = (&layers[..], &none[..], (column, row));
                let (piece, _) = self.draw(level, from, (column, row), 1)?;
                let packed = piece.pack(&self.options)?;
                bytes += packed
                    .iter()
                    .map(|(_, tile)| tile.len() as u64)
                    .sum::<u64>();
                done += 1;
            }
        }
        let tiles: u64 = levels.iter().map(|level| level.tiles).sum();
        Ok((bytes as f64 / done.max(1) as f64 * tiles as f64) as u64)
    }
}

impl Piece {
    /// The tiles that show something, each as a file.
    fn pack(&self, options: &TileOptions) -> Result<Vec<(TileNumber, Vec<u8>)>> {
        let side = options.side();
        let across = self.drawing.width / side;
        let threads = thread::available_parallelism().map_or(1, usize::from);
        let at_once = across.div_ceil(threads);
        let pack = |tiles: std::ops::Range<usize>| {
            let mut packed = Vec::new();
            for index in tiles {
                let mut rgba = Vec::with_capacity(side * side * 4);
                for row in self.drawing.rgba.chunks_exact(self.drawing.width * 4) {
                    rgba.extend_from_slice(&row[index * side * 4..(index + 1) * side * 4]);
                }
                if rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
                    continue;
                }
                let tile = TileNumber {
                    level: self.level,
                    x: self.column + index as u32,
                    y: self.row,
                };
                packed.push((tile, encoded(rgba, side, options)?));
            }
            Ok(packed)
        };
        let packed = thread::scope(|scope| {
            let pack = &pack;
            let threads: Vec<_> = (0..across)
                .step_by(at_once)
                .map(|first| scope.spawn(move || pack(first..(first + at_once).min(across))))
                .collect();
            join_all(threads)
        });
        let packed: Vec<Vec<_>> = packed.into_iter().collect::<Result<_>>()?;
        Ok(packed.into_iter().flatten().collect())
    }
}

/// A tile as a file.
fn encoded(rgba: Vec<u8>, side: usize, options: &TileOptions) -> Result<Vec<u8>> {
    let quality = options.quality.unwrap_or(USUAL_TILE_QUALITY);
    match options.format {
        TileFormat::Png => {
            let mut file = Vec::new();
            let picture = Picture {
                width: side,
                height: side,
                rgba,
            };
            (picture.write_small_png(&mut file)).map_err(|error| Error::new(error.to_string()))?;
            Ok(file)
        }
        TileFormat::Jpeg => {
            let on_white = rgba.as_chunks::<4>().0.iter().flat_map(|pixel| {
                let [red, green, blue, opacity] = pixel.map(u32::from);
                [red, green, blue]
                    .map(|colour| ((colour * opacity + 255 * (255 - opacity) + 127) / 255) as u8)
            });
            let colours: Vec<u8> = on_white.collect();
            lossy("JPEG", &colours, 3, (side, side), quality)
        }
        TileFormat::WebP => lossy("WEBP", &rgba, 4, (side, side), quality),
    }
}

/// Where tiles are written, with what each has to hold when it is read back.
struct Store {
    place: Place,
    written: BTreeMap<TileNumber, u64>,
}

enum Place {
    Folder(NewFolder),
    /// Without the database once it is closed. It goes before the file, which cannot be deleted on Windows while it is open.
    File(Option<Database>, NewFile),
}

fn mark(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn name_of(tile: TileNumber, format: TileFormat) -> String {
    format!("{}/{}/{}.{}", tile.level, tile.x, tile.y, format.ending())
}

fn cannot(error: std::io::Error) -> Error {
    Error::new(error.to_string())
}

/// Rows are counted from the south in an MBTiles file.
fn from_south(tile: TileNumber) -> i64 {
    (1_i64 << tile.level) - 1 - i64::from(tile.y)
}

impl Store {
    fn create(result: &Path, sources: &[&Path], overwrite: bool) -> Result<Store> {
        let place = match is_one_file(result) {
            false => Place::Folder(NewFolder::create(result)?),
            true => {
                let new = NewFile::create(result, sources, overwrite)?;
                let database = Database::create(new.path())?;
                // The number says what the file is to programs that look for it: "MPBX". The rest is as the specification has it.
                database.run(
                    "PRAGMA application_id = 0x4d504258;
                     BEGIN;
                     CREATE TABLE metadata (name text, value text);
                     CREATE TABLE tiles (zoom_level integer, tile_column integer, tile_row integer, tile_data blob);
                     CREATE UNIQUE INDEX tile_index on tiles (zoom_level, tile_column, tile_row);",
                )?;
                Place::File(Some(database), new)
            }
        };
        Ok(Store {
            place,
            written: BTreeMap::new(),
        })
    }

    fn put(&mut self, format: TileFormat, tiles: Vec<(TileNumber, Vec<u8>)>) -> Result<()> {
        match &self.place {
            Place::Folder(folder) => {
                for (tile, bytes) in &tiles {
                    let file = folder.path().join(name_of(*tile, format));
                    let write = || {
                        std::fs::create_dir_all(file.parent().expect("a tile lies in a folder"))?;
                        std::fs::write(&file, bytes)
                    };
                    write().map_err(cannot)?;
                }
            }
            Place::File(database, _) => {
                let database = database.as_ref().expect("it is open while tiles are made");
                let mut insert = database.prepare("INSERT INTO tiles VALUES (?, ?, ?, ?)")?;
                for (tile, bytes) in &tiles {
                    insert.first(&[
                        Given::Whole(tile.level.into()),
                        Given::Whole(tile.x.into()),
                        Given::Whole(from_south(*tile)),
                        Given::Bytes(bytes),
                    ])?;
                }
            }
        }
        let marks = tiles.iter().map(|(tile, bytes)| (*tile, mark(bytes)));
        self.written.extend(marks);
        Ok(())
    }

    /// Describes the tiles, reads all of them back and gives the result its name.
    fn finish(
        mut self,
        name: &str,
        options: &TileOptions,
        made: &Made,
        on_progress: OnProgress,
    ) -> Result<()> {
        let [west, south, east, north] = made.bounds;
        let first = made.levels.first().expect("a level holds tiles").level;
        let last = made.levels.last().expect("a level holds tiles").level;
        let centre = [
            f64::midpoint(west, east),
            f64::midpoint(south, north),
            f64::from(first),
        ];
        match &mut self.place {
            Place::Folder(folder) => {
                let about = json!({
                    "tilejson": "2.2.0",
                    "name": name,
                    "scheme": "xyz",
                    "tiles": [format!("{{z}}/{{x}}/{{y}}.{}", options.format.ending())],
                    "tileSize": options.side(),
                    "minzoom": first,
                    "maxzoom": last,
                    "bounds": made.bounds,
                    "center": [centre[0], centre[1], first],
                });
                let text = serde_json::to_string_pretty(&about)
                    .map_err(|error| Error::new(error.to_string()))?;
                std::fs::write(folder.path().join("tiles.json"), text + "\n").map_err(cannot)?;
            }
            Place::File(database, _) => {
                let database = database.take().expect("it is open while tiles are made");
                let numbers = |numbers: &[f64]| {
                    let texts: Vec<String> = numbers.iter().map(f64::to_string).collect();
                    texts.join(",")
                };
                let mut insert = database.prepare("INSERT INTO metadata VALUES (?, ?)")?;
                for (key, value) in [
                    ("name", name.to_owned()),
                    ("format", options.format.ending().to_owned()),
                    ("bounds", numbers(&made.bounds)),
                    ("center", numbers(&centre)),
                    ("minzoom", first.to_string()),
                    ("maxzoom", last.to_string()),
                    ("type", "overlay".to_owned()),
                    ("version", "1".to_owned()),
                    ("description", "Made with Geotiffy".to_owned()),
                ] {
                    insert.first(&[Given::Text(key), Given::Text(&value)])?;
                }
                drop(insert);
                database.run("COMMIT")?;
                database.close()?;
            }
        }
        self.read_back(options, on_progress)
            .map_err(|error| match error.is_cancelled() {
                true => error,
                false => error.context("the tiles cannot be read back"),
            })?;
        match self.place {
            Place::Folder(folder) => folder.finish(),
            Place::File(_, new) => new.finish(),
        }
    }

    fn read_back(&self, options: &TileOptions, on_progress: OnProgress) -> Result<()> {
        let differs = |tile: TileNumber| {
            Error::new(format!(
                "the tile {} is not as it was written",
                name_of(tile, options.format)
            ))
        };
        let all = self.written.len();
        match &self.place {
            Place::Folder(folder) => {
                for (done, (&tile, &written)) in self.written.iter().enumerate() {
                    report(on_progress, done, all)?;
                    let file = folder.path().join(name_of(tile, options.format));
                    if mark(&std::fs::read(file).map_err(cannot)?) != written {
                        return Err(differs(tile));
                    }
                }
            }
            Place::File(_, new) => {
                let database = Database::read(new.path())?;
                let mut find = database.prepare(
                    "SELECT tile_data FROM tiles WHERE zoom_level = ? AND tile_column = ? AND tile_row = ?",
                )?;
                for (done, (&tile, &written)) in self.written.iter().enumerate() {
                    report(on_progress, done, all)?;
                    let given = [
                        Given::Whole(tile.level.into()),
                        Given::Whole(tile.x.into()),
                        Given::Whole(from_south(tile)),
                    ];
                    let row = find.first(&given)?;
                    let bytes = row.as_ref().and_then(|row| row.bytes(0));
                    if bytes.map(mark) != Some(written) {
                        return Err(differs(tile));
                    }
                }
                drop(find);
                drop(database);
                // As a raster too, as this program and others open it.
                let info = Raster::open(new.path())?;
                if info.info().bands[0].block_size != (options.side(), options.side()) {
                    return Err(Error::new("its tiles have another size"));
                }
            }
        }
        Ok(())
    }
}
