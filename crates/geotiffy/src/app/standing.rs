//! What the job "Find standing water" works out, in a thread of its own, and how the map and the 3D view draw it. The surface that rain
//! runs over and where its water goes are kept, so that another amount of rain takes no time.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, pos2, vec2};
use geotiffy_core::{
    AfterRain, Area, Crs, Features, GREEN, GroundFilter, LayerId, Measure, Measures, PlacedRaster,
    Pond, PondCheck, PondPicture, PondPlace, PondReport, PondState, Rain, RainSurface, RainedPond,
    Runoff, Shapes3d, SmallPonds, Soft, StandingWater, Window, convert_points, read_pond_checks,
};

use super::jobs::{Job, Progress};
use super::overlay::{self, Grid, Overlay};
use super::saving::Reporting;
use super::sizes;
use super::sources::Source;
use super::view::{Placing, View};
use super::water;

/// The most cells of the picture over the map along a side, and of the water in 3D.
const PICTURE: usize = 2048;
const SURFACE: usize = 512;
/// How much more than what is seen the sharper picture has on each side, so that the map can be moved a little.
const AROUND: f64 = 0.25;
/// How much the water hides of what lies below it.
const ON_MAP: u8 = 190;
/// Water is darkest from this depth on, in metres, so that a deep pond is told from a shallow one on every survey.
pub const DARKEST: f64 = 0.3;
/// Lines over water where nobody has seen the ground: so many cells from one to the next, and so many wide.
const HATCHED: (usize, usize) = (8, 3);
const HATCH: Color32 = Color32::from_rgb(235, 235, 235);
/// So many of the ponds that hold the most have their number and depth on the map.
const MOST_WRITTEN: usize = 12;
/// So near to water a click is meant for it, and so near to a drain for that, in points of the window.
const NEAR: f64 = 6.0;
const NEAR_DRAIN: f32 = 10.0;
/// A pond that is mostly not seen has more than this of its area under trees or at the edge of the survey.
const MOSTLY: f64 = 0.5;
/// Water that somebody looked for on site and did not find: how much it hides, and its shore.
const GONE: Color32 = Color32::from_rgba_premultiplied(20, 26, 34, 42);
const GONE_SHORE: Color32 = Color32::from_rgba_premultiplied(70, 76, 84, 110);
/// Around a pond that was confirmed on site, and the sign of one where people walk.
const CONFIRMED: Color32 = Color32::WHITE;
const ON_PATH: Color32 = Color32::from_rgb(250, 200, 40);

/// The report of the ponds, which is made when it is saved.
pub struct Reported {
    work: Arc<Mutex<Work>>,
    asked: Asked,
    after: Option<Arc<AfterRain>>,
    checks: Vec<Option<PondCheck>>,
    lost: usize,
    picture: Option<Source>,
    name: String,
}

impl Reporting for Reported {
    fn name(&self) -> &str {
        &self.name
    }

    fn write(&self, file: &Path, measures: Measures, overwrite: bool) -> Result<(), String> {
        let work = self.work.lock().unwrap_or_else(PoisonError::into_inner);
        let ponds = (work.ponds.as_ref()).filter(|it| it.asked.has_ponds_of(&self.asked));
        let (Some(ground), Some(ponds)) = (&work.ground, ponds) else {
            return Err("The ponds have changed meanwhile. Save the report again".into());
        };
        let _in_use = self.asked.source.file.in_use();
        // Without its picture the map shows the surface, which is better than no report.
        let picture = self.picture.as_ref().and_then(|it| it.file.open().ok());
        let report = ground.surface.pond_report(
            &ponds.water,
            &ponds.runoff,
            &PondReport {
                after: self.after.as_deref(),
                checks: &self.checks,
                lost: self.lost,
                drains: self.asked.drains.len(),
                picture: picture.as_ref().map(|(_, raster)| raster),
                units: Some(measures),
            },
            &mut |_| std::ops::ControlFlow::Continue(()),
        );
        let report = report.map_err(|error| error.to_string())?;
        let picture = self.picture.as_ref().map(|it| it.file.path());
        let sources: Vec<&Path> = (Some(self.asked.source.file.path()).into_iter())
            .chain(picture)
            .collect();
        (report.save(file, &sources, overwrite)).map_err(|error| error.to_string())
    }
}

/// Where the ground is said to be soft.
#[derive(Clone, PartialEq)]
pub enum SoftFrom {
    /// Where this picture is green.
    Picture(Source),
    Marks(Source),
}

/// What the ponds are found from.
#[derive(Clone, PartialEq)]
pub struct Asked {
    pub source: Source,
    pub band: usize,
    pub map: Option<Crs>,
    /// What stands on the ground, when the user has corrected it.
    pub kinds: Option<Source>,
    /// Where water leaves, on the map.
    pub drains: Vec<(f64, f64)>,
    pub small: SmallPonds,
    /// `None` for as much as fills every hollow.
    pub rain: Option<Rain>,
    pub soft: Option<SoftFrom>,
    /// Where somebody looked on site, in the coordinates of the survey, and whether there was no water.
    pub checked: Vec<((f64, f64), bool)>,
}

impl Asked {
    /// Whether both are about the same surface, so that the ponds of one stay until those of the other are found.
    fn is_of(&self, other: &Asked) -> bool {
        (&self.source, self.band, &self.kinds, &self.map)
            == (&other.source, other.band, &other.kinds, &other.map)
    }

    /// Whether nothing but the rain is different, which takes no time.
    fn has_ponds_of(&self, other: &Asked) -> bool {
        self.is_of(other) && self.drains == other.drains && self.small == other.small
    }

    fn is_about(&self, layer: LayerId) -> bool {
        let soft = match &self.soft {
            Some(SoftFrom::Picture(source) | SoftFrom::Marks(source)) => Some(source.layer),
            None => None,
        };
        self.source.layer == layer
            || self.kinds.as_ref().map(|it| it.layer) == Some(layer)
            || soft == Some(layer)
    }
}

/// Pieces of lines on the map.
type Edges = Vec<[(f64, f64); 2]>;

/// Why nothing was found.
enum Trouble {
    Stopped,
    Other(String),
}

impl From<geotiffy_core::Error> for Trouble {
    fn from(error: geotiffy_core::Error) -> Self {
        match error.is_cancelled() {
            true => Trouble::Stopped,
            false => Trouble::Other(error.to_string()),
        }
    }
}

impl From<String> for Trouble {
    fn from(problem: String) -> Self {
        Trouble::Other(problem)
    }
}

/// The surface that rain runs over.
struct Ground {
    asked: Asked,
    surface: RainSurface,
}

/// The ponds of it, and where its water goes.
struct Ponds {
    asked: Asked,
    water: StandingWater,
    runoff: Runoff,
    picture: Arc<PondPicture>,
    /// The corners of the cells of the water in 3D, on the map.
    corners: Vec<Option<(f64, f64)>>,
    /// The same as in `water`, with their places on the map.
    ponds: Arc<Vec<Pond>>,
    /// The pond that a place in the survey lies in, for those that were asked for.
    homes: HashMap<(u64, u64), Option<usize>>,
}

/// What is kept from one question to the next.
#[derive(Default)]
struct Work {
    ground: Option<Ground>,
    ponds: Option<Ponds>,
}

/// The ponds after some rain, or when they are full, and what is drawn of them.
pub struct Found {
    pub asked: Asked,
    /// In the order of their numbers, with their places on the map.
    pub ponds: Arc<Vec<Pond>>,
    /// How many hollows are smaller than asked.
    pub smaller: usize,
    pub in_metres: bool,
    /// From the unit of the heights to metres.
    pub metres: f64,
    /// As the file names it.
    pub unit: Option<String>,
    pub after: Option<Arc<AfterRain>>,
    /// The deepest place of each pond, in the coordinates of the survey.
    pub places: Arc<Vec<(f64, f64)>>,
    /// The pond that each of `asked.checked` belongs to. Of two in one pond, the first has it.
    homes: Vec<Option<usize>>,
    /// Whether somebody found no water, for each pond.
    gone: Arc<Vec<bool>>,
    picture: Overlay,
    cells: Arc<PondPicture>,
    depths: Vec<f32>,
    parts: Parts,
    pub surface: Arc<Shapes3d>,
    /// The edges of the ponds that were drawn with them, on the map, by their places in the list.
    outlines: RefCell<HashMap<usize, Edges>>,
}

impl Work {
    fn find(&mut self, asked: Asked, progress: &Progress) -> Result<Found, Trouble> {
        // The surface can be read again at any time.
        let _in_use = asked.source.file.in_use();
        if self
            .ground
            .as_ref()
            .is_none_or(|it| !it.asked.is_of(&asked))
        {
            (self.ground, self.ponds) = (None, None);
        }
        let has_ponds = |it: &Ponds| it.asked.has_ponds_of(&asked);
        if !self.ponds.as_ref().is_some_and(has_ponds) {
            self.ponds = None;
        }
        // What is there already takes no time.
        let known = match (&self.ground, &self.ponds) {
            (None, _) => 0.0,
            (Some(_), None) => 0.75,
            _ => 0.95,
        };
        let part = |from: f64, to: f64, done: f64| {
            progress.report((from + (to - from) * done - known) / (1.0 - known))
        };
        let ground = match &mut self.ground {
            Some(ground) => ground,
            empty => {
                let (_in_use, raster) = asked.source.file.open()?;
                let marks = asked.kinds.as_ref().map(|it| it.file.open()).transpose()?;
                let standing = match &marks {
                    Some((_, marks)) => geotiffy_core::Standing::Marked(marks),
                    None => geotiffy_core::Standing::Found(GroundFilter::default()),
                };
                let on_progress = &mut |done| part(0.0, 0.75, done);
                let surface = RainSurface::new(&raster, asked.band, Some(standing), on_progress)?;
                empty.insert(Ground {
                    asked: asked.clone(),
                    surface,
                })
            }
        };
        let surface = &ground.surface;
        let ponds = match &mut self.ponds {
            Some(ponds) => ponds,
            empty => {
                let drains = match asked.drains.is_empty() {
                    true => Vec::new(),
                    false => {
                        let (_in_use, raster) = asked.source.file.open()?;
                        PlacedRaster::new(raster, asked.map.as_ref())?.pixels_at(&asked.drains)
                    }
                };
                let on_progress = &mut |done| part(0.75, 0.87, done);
                let water = surface.standing_water(&drains, asked.small, on_progress)?;
                let runoff = surface.runoff(&water, &mut |done| part(0.87, 0.93, done))?;
                let on_progress = &mut |done| part(0.93, 0.95, done);
                let picture = surface.picture(&water, &runoff, None, PICTURE, on_progress)?;
                let map = asked.map.as_ref();
                let corners = coarse(&picture).0.corners_on_map(map)?;
                let ponds = on_map(water.ponds(), picture.crs.as_ref(), map)?;
                empty.insert(Ponds {
                    asked: Asked {
                        soft: None,
                        ..asked.clone()
                    },
                    water,
                    runoff,
                    picture: Arc::new(picture),
                    corners,
                    ponds: Arc::new(ponds),
                    homes: HashMap::new(),
                })
            }
        };
        if let Some(soft) = asked.soft.as_ref().filter(|_| asked.rain.is_some())
            && ponds.asked.soft.as_ref() != Some(soft)
        {
            // What was said before is half gone when this is stopped.
            ponds.asked.soft = None;
            let (SoftFrom::Picture(source) | SoftFrom::Marks(source)) = soft;
            let (_in_use, raster) = source.file.open()?;
            let soft_ground = match soft {
                SoftFrom::Picture(_) => Soft::Green(&raster, GREEN),
                SoftFrom::Marks(_) => Soft::Marked(&raster),
            };
            let on_progress = &mut |done| part(0.95, 1.0, done);
            surface.soften(&ponds.water, &mut ponds.runoff, soft_ground, on_progress)?;
            ponds.asked.soft = Some(soft.clone());
        }
        let after = asked
            .rain
            .map(|rain| ponds.runoff.after(rain).map(Arc::new))
            .transpose()?;
        let bits = |(x, y): (f64, f64)| (x.to_bits(), y.to_bits());
        let new: Vec<(f64, f64)> = (asked.checked.iter())
            .map(|(place, _)| *place)
            .filter(|place| !ponds.homes.contains_key(&bits(*place)))
            .collect();
        if !new.is_empty() {
            let found = surface.ponds_at(&ponds.water, &ponds.runoff, &new)?;
            ponds.homes.extend(new.into_iter().map(bits).zip(found));
        }
        let mut gone = vec![false; ponds.ponds.len()];
        let mut taken = vec![false; ponds.ponds.len()];
        let homes = asked.checked.iter().map(|(place, is_gone)| {
            let pond = ponds.homes[&bits(*place)].filter(|&pond| !taken[pond])?;
            (taken[pond], gone[pond]) = (true, *is_gone);
            Some(pond)
        });
        let homes = homes.collect();
        draw(asked, ponds, after, (homes, gone))
    }

    /// What a layer of ponds says was seen on site, each at the deepest place of its pond where it lies in one, and the first of
    /// those in one pond only.
    fn checks_of(&self, asked: &Asked, layer: &Features) -> Result<Vec<PondCheck>, String> {
        let ponds = (self.ponds.as_ref()).filter(|it| it.asked.has_ponds_of(asked));
        let (Some(ground), Some(ponds)) = (&self.ground, ponds) else {
            return Err("The ponds have changed meanwhile. Take them again".into());
        };
        let problem = |error: geotiffy_core::Error| format!("This layer cannot be taken: {error}");
        let _in_use = asked.source.file.in_use();
        let mut checks = read_pond_checks(layer, ponds.picture.crs.as_ref()).map_err(problem)?;
        let places: Vec<(f64, f64)> = checks.iter().map(|check| check.place).collect();
        let homes = (ground.surface)
            .ponds_at(&ponds.water, &ponds.runoff, &places)
            .map_err(problem)?;
        let mut taken = vec![false; ponds.ponds.len()];
        let mut homes = homes.into_iter();
        checks.retain_mut(|check| match homes.next().flatten() {
            Some(pond) => {
                check.place = ponds.water.ponds()[pond].deepest;
                !std::mem::replace(&mut taken[pond], true)
            }
            None => true,
        });
        Ok(checks)
    }
}

fn on_map(ponds: &[Pond], own: Option<&Crs>, map: Option<&Crs>) -> Result<Vec<Pond>, Trouble> {
    let mut ponds = ponds.to_vec();
    if let (Some(own), Some(map)) = (own, map)
        && own != map
    {
        let places: Vec<(f64, f64)> = (ponds.iter())
            .flat_map(|pond| [pond.deepest, pond.spill])
            .collect();
        let nowhere = (f64::NAN, f64::NAN);
        for (pond, places) in ponds
            .iter_mut()
            .zip(convert_points(own, map, &places)?.chunks(2))
        {
            pond.deepest = places[0].unwrap_or(nowhere);
            pond.spill = places[1].unwrap_or(nowhere);
        }
    }
    Ok(ponds)
}

fn grid(picture: &PondPicture) -> Grid<'_> {
    Grid {
        width: picture.width,
        height: picture.height,
        transform: picture.transform,
        crs: picture.crs.as_ref(),
    }
}

/// The cells of the water in 3D, and how many of the picture each is along a side.
fn coarse(picture: &PondPicture) -> (Grid<'_>, usize) {
    let times = picture.width.max(picture.height).div_ceil(SURFACE).max(1);
    let [x, across, x_down, y, y_across, down] = picture.transform;
    let [across, x_down, y_across, down] =
        [across, x_down, y_across, down].map(|it| it * times as f64);
    let cells = Grid {
        width: picture.width.div_ceil(times),
        height: picture.height.div_ceil(times),
        transform: [x, across, x_down, y, y_across, down],
        crs: picture.crs.as_ref(),
    };
    (cells, times)
}

fn draw(
    asked: Asked,
    ponds: &Ponds,
    after: Option<Arc<AfterRain>>,
    (homes, gone): (Vec<Option<usize>>, Vec<bool>),
) -> Result<Found, Trouble> {
    let cells = &ponds.picture;
    let metres = sizes::metres_of(ponds.water.unit.as_deref());
    let depths = match &after {
        Some(after) => cells.after(after),
        None => cells.when_full(&ponds.runoff),
    };
    let (pixels, parts) = paint(cells, &depths, metres, &gone);
    let picture = Overlay::new("standing water", &grid(cells), pixels, asked.map.as_ref())?;
    let surface = surface(ponds, &depths, metres, &gone);
    Ok(Found {
        picture,
        surface: Arc::new(surface),
        ponds: ponds.ponds.clone(),
        smaller: ponds.water.smaller(),
        in_metres: ponds.water.in_metres(),
        metres,
        unit: ponds.water.unit.clone(),
        after,
        places: Arc::new(ponds.water.ponds().iter().map(|it| it.deepest).collect()),
        homes,
        gone: Arc::new(gone),
        cells: cells.clone(),
        depths,
        parts,
        outlines: RefCell::default(),
        asked,
    })
}

/// The cells that each pond covers: the first and the last column, and the first and the last row. `None` for one that is dry.
type Parts = Vec<Option<[usize; 4]>>;

/// The water in blues by its depth, faint where `gone` says of a pond that it is not there, and which cells each of the ponds covers.
fn paint(cells: &PondPicture, depths: &[f32], metres: f64, gone: &[bool]) -> (Vec<Color32>, Parts) {
    let width = cells.width;
    let mut parts: Parts = vec![None; gone.len()];
    let is_wet = |index: usize| !depths[index].is_nan();
    let pixels = (0..depths.len()).map(|index| {
        if !is_wet(index) {
            return Color32::TRANSPARENT;
        }
        let (column, row) = (index % width, index / width);
        let pond = cells.ponds[index] as usize - 1;
        let is_gone = gone[pond];
        let pond = &mut parts[pond];
        let [left, right, top, bottom] = pond.get_or_insert([column, column, row, row]);
        (*left, *right) = ((*left).min(column), (*right).max(column));
        (*top, *bottom) = ((*top).min(row), (*bottom).max(row));
        let is_at_shore = column == 0
            || row == 0
            || column == width - 1
            || row == cells.height - 1
            || ![index - 1, index + 1, index - width, index + width]
                .into_iter()
                .all(is_wet);
        if is_gone {
            return if is_at_shore { GONE_SHORE } else { GONE };
        }
        if is_at_shore {
            return water::SHORE;
        }
        if cells.unseen[index] && (column + row) % HATCHED.0 < HATCHED.1 {
            return HATCH;
        }
        let [red, green, blue] = colour(f64::from(depths[index]) * metres);
        Color32::from_rgba_unmultiplied(red, green, blue, ON_MAP)
    });
    (pixels.collect(), parts)
}

/// Shallow water differs the most, since most of it is shallow.
fn colour(metres: f64) -> [u8; 3] {
    water::blue((metres / DARKEST).clamp(0.0, 1.0).sqrt(), 1.0)
}

/// Each pond flat at its own level, but those that are not there.
fn surface(ponds: &Ponds, depths: &[f32], metres: f64, gone: &[bool]) -> Shapes3d {
    let cells = &ponds.picture;
    let (grid, times) = coarse(cells);
    let middle = |at: usize, count: usize| (at * times + times / 2).min(count - 1);
    let wet = (0..grid.width * grid.height).filter_map(|index| {
        let (column, row) = (index % grid.width, index / grid.width);
        let cell = middle(row, cells.height) * cells.width + middle(column, cells.width);
        let depth = f64::from(depths[cell]);
        let level = cells.heights[cell] + depth;
        let is_there = !depth.is_nan() && !gone[cells.ponds[cell] as usize - 1];
        is_there.then(|| (index, level, colour(depth * metres)))
    });
    water::surface(&grid, &ponds.corners, wet)
}

impl Found {
    /// What stands in a pond now, by its place in the list.
    pub fn now(&self, index: usize) -> RainedPond {
        match &self.after {
            Some(after) => after.ponds[index],
            None => {
                let pond = &self.ponds[index];
                RainedPond {
                    volume: pond.volume,
                    share: 1.0,
                    depth: pond.depth,
                    area: pond.area,
                }
            }
        }
    }

    pub fn is_mostly_unseen(&self, index: usize) -> bool {
        self.ponds[index].unseen > MOSTLY
    }

    /// Whether somebody looked for a pond on site and found no water, as it is drawn.
    pub fn is_gone(&self, index: usize) -> bool {
        self.gone[index]
    }

    /// The ponds of a kind, those that were seen first, and of these the one that holds the most. Those that are not there come last.
    pub fn group(&self, place: PondPlace) -> Vec<usize> {
        let mut group: Vec<usize> = (0..self.ponds.len())
            .filter(|&index| self.ponds[index].place == place)
            .collect();
        group.sort_by_key(|&index| (self.gone[index], self.is_mostly_unseen(index)));
        group
    }

    /// All of them as the list has them.
    pub fn in_order(&self) -> Vec<usize> {
        let places = [
            PondPlace::Ground,
            PondPlace::AgainstBuilding,
            PondPlace::Roof,
        ];
        places.into_iter().flat_map(|it| self.group(it)).collect()
    }

    /// How deep the water of a pond is now.
    pub fn depth_text(&self, measures: Measures, index: usize) -> String {
        depth_text(measures, self.now(index).depth * self.metres)
    }

    /// Around a pond on the map.
    pub fn area_of(&self, index: usize) -> Option<Area> {
        let pond = &self.ponds[index];
        let corners = match self.parts[index] {
            Some([left, right, top, bottom]) => {
                let corners = [
                    (left, top),
                    (right + 1, top),
                    (left, bottom + 1),
                    (right + 1, bottom + 1),
                ];
                let corners = corners.map(|(x, y)| (x as f64, y as f64)).to_vec();
                let placed = grid(&self.cells).on_map(corners, self.asked.map.as_ref());
                placed.ok()?.into_iter().flatten().collect()
            }
            None => vec![pond.deepest, pond.spill],
        };
        Area::around(corners.into_iter())
    }

    /// Places on the map, in columns and rows of the picture.
    fn to_cells(&self, places: &[(f64, f64)]) -> Option<Vec<(f64, f64)>> {
        let (map, own) = (self.asked.map.as_ref(), self.cells.crs.as_ref());
        let places = match (map, own) {
            (Some(map), Some(own)) if map != own => convert_points(map, own, places)
                .ok()?
                .into_iter()
                .collect::<Option<_>>()?,
            _ => places.to_vec(),
        };
        let [x, across, x_down, y, y_across, down] = self.cells.transform;
        let turned = across * down - x_down * y_across;
        let cells = places.into_iter().map(|(at_x, at_y)| {
            let (from_x, from_y) = (at_x - x, at_y - y);
            (
                (from_x * down - from_y * x_down) / turned,
                (from_y * across - from_x * y_across) / turned,
            )
        });
        Some(cells.collect())
    }

    /// The pond whose water is at a place on the map or close to it. `scale` is how much of the map a point of the window shows there.
    pub fn pond_at(&self, place: (f64, f64), scale: f64) -> Option<usize> {
        let beside = (place.0 + NEAR * scale, place.1);
        let cells = self.to_cells(&[place, beside])?;
        let (column, row) = cells[0];
        let near = (cells[1].0 - column).hypot(cells[1].1 - row);
        if !(column.is_finite() && row.is_finite() && near.is_finite()) {
            return None;
        }
        let near = near.min(50.0);
        let range = |middle: f64, count: usize| {
            let first = (middle - near).floor().max(0.0) as usize;
            let last = (middle + near).floor().max(-1.0) + 1.0;
            first..(last as usize).min(count)
        };
        let mut nearest: Option<(f64, u32)> = None;
        for y in range(row, self.cells.height) {
            for x in range(column, self.cells.width) {
                let index = y * self.cells.width + x;
                // From the nearest place in the cell.
                let away =
                    |at: f64, cell: usize| (cell as f64 - at).max(at - cell as f64 - 1.0).max(0.0);
                let away = away(column, x).hypot(away(row, y));
                if !self.depths[index].is_nan()
                    && away <= near
                    && nearest.is_none_or(|(nearest, _)| away < nearest)
                {
                    nearest = Some((away, self.cells.ponds[index]));
                }
            }
        }
        nearest.map(|(_, number)| number as usize - 1)
    }

    /// What the picture of all of the survey has at a place on the map.
    #[cfg(test)]
    pub fn colour_at(&self, place: (f64, f64)) -> Option<Color32> {
        let (column, row) = self.to_cells(&[place])?[0];
        Some(self.picture.pixel(column as usize, row as usize))
    }

    /// Whether the survey has a height at a place on the map.
    pub fn has_ground(&self, place: (f64, f64)) -> bool {
        let Some((column, row)) = self.to_cells(&[place]).map(|cells| cells[0]) else {
            return false;
        };
        let (width, height) = (self.cells.width as f64, self.cells.height as f64);
        (0.0..width).contains(&column)
            && (0.0..height).contains(&row)
            && !self.cells.heights[row as usize * self.cells.width + column as usize].is_nan()
    }

    /// The pixels of the survey that a part of the map shows, and so much of its size more on each side. `None` when it shows none.
    fn part_of(&self, seen: Area, around: f64) -> Option<Window> {
        let corners = [
            (seen.west, seen.north),
            (seen.east, seen.north),
            (seen.west, seen.south),
            (seen.east, seen.south),
        ];
        let corners = self.to_cells(&corners)?;
        let range = |along: fn(&(f64, f64)) -> f64, count: usize| {
            let least = corners.iter().map(along).fold(f64::INFINITY, f64::min);
            let most = corners.iter().map(along).fold(f64::NEG_INFINITY, f64::max);
            let more = (most - least) * around;
            let step = self.cells.step as f64;
            let first = ((least - more) * step).floor().clamp(0.0, count as f64) as usize;
            let last = ((most + more) * step).ceil().clamp(0.0, count as f64) as usize;
            (last > first).then_some((first, last - first))
        };
        let (width, height) = self.cells.survey;
        let ((x, width), (y, height)) = (range(|it| it.0, width)?, range(|it| it.1, height)?);
        Some(Window {
            x,
            y,
            width,
            height,
        })
    }

    pub fn draw_picture(&self, painter: &Painter, window: Rect, view: View) {
        self.picture.draw(painter, window, view);
    }

    /// The edges of the chosen pond and where it runs over, and the numbers of the largest ponds with their depths. `seen` is what
    /// was seen on site at each pond: those that were confirmed have their edges too, and those where people walk a sign.
    pub fn draw(
        &self,
        painter: &Painter,
        window: Rect,
        placing: &Placing,
        chosen: Option<usize>,
        seen: &[Option<&PondCheck>],
    ) {
        let measures = sizes::measures(painter.ctx());
        let ring = Stroke::new(2.0, Color32::WHITE);
        let mark = painter.ctx().global_style().visuals.selection.stroke.color;
        let outline = |index: usize, colour: Color32| {
            let mut kept = self.outlines.borrow_mut();
            let edges = kept.entry(index).or_insert_with(|| self.edges(index));
            overlay::draw_outline(painter, window, placing, edges, colour);
        };
        let of = |index: usize| seen.get(index).copied().flatten();
        for index in 0..self.ponds.len() {
            let is_confirmed = of(index).is_some_and(|it| it.state == PondState::Confirmed);
            if is_confirmed && chosen != Some(index) {
                outline(index, CONFIRMED);
            }
        }
        if let Some(index) = chosen {
            outline(index, mark);
            if let Some(at) = placing.to_window(window, self.ponds[index].spill) {
                painter.circle(at, 5.0, Color32::from_rgb(15, 50, 110), ring);
            }
        }
        for index in 0..self.ponds.len() {
            let on_path = of(index).is_some_and(|it| it.on_path && it.state != PondState::NotThere);
            if let Some(at) =
                (placing.to_window(window, self.ponds[index].deepest)).filter(|_| on_path)
            {
                draw_on_path(painter, at + vec2(0.0, -19.0));
            }
        }
        // The largest last, over the others.
        let most = self.ponds.len().min(MOST_WRITTEN);
        let others = (0..most).rev().filter(|&index| Some(index) != chosen);
        for index in others.chain(chosen) {
            if (self.now(index).volume <= 0.0 || self.gone[index]) && chosen != Some(index) {
                continue;
            }
            let Some(at) = placing.to_window(window, self.ponds[index].deepest) else {
                continue;
            };
            let text = format!("{}: {}", index + 1, self.depth_text(measures, index));
            let text = painter.layout_no_wrap(text, FontId::proportional(13.0), Color32::WHITE);
            let place = Align2::CENTER_CENTER.anchor_size(pos2(at.x, at.y), text.size());
            painter.rect_filled(
                place.expand2(vec2(4.0, 2.0)),
                3.0,
                Color32::from_black_alpha(190),
            );
            painter.galley(place.min, text, Color32::WHITE);
        }
    }

    /// Around the water of a pond, on the map.
    fn edges(&self, index: usize) -> Edges {
        let Some([left, right, top, bottom]) = self.parts[index] else {
            return Vec::new();
        };
        let number = self.ponds[index].number;
        let whole = grid(&self.cells);
        let [x, across, x_down, y, y_across, down] = whole.transform;
        let (column, row) = (left as f64, top as f64);
        let part = Grid {
            width: right - left + 1,
            height: bottom - top + 1,
            transform: [
                x + column * across + row * x_down,
                across,
                x_down,
                y + column * y_across + row * down,
                y_across,
                down,
            ],
            crs: whole.crs,
        };
        let cells: Vec<bool> = (top..=bottom)
            .flat_map(|row| (left..=right).map(move |column| row * whole.width + column))
            .map(|cell| self.cells.ponds[cell] == number && !self.depths[cell].is_nan())
            .collect();
        overlay::outline(&part, &cells, self.asked.map.as_ref()).unwrap_or_default()
    }
}

/// The sign of a place where people walk, and ice is a danger: a triangle with a stroke in it.
fn draw_on_path(painter: &Painter, at: Pos2) {
    let corners = vec![
        at + vec2(0.0, -8.0),
        at + vec2(8.0, 6.0),
        at + vec2(-8.0, 6.0),
    ];
    let edge = Stroke::new(1.5, Color32::BLACK);
    painter.add(egui::Shape::convex_polygon(corners, ON_PATH, edge));
    painter.line_segment([at + vec2(0.0, -3.0), at + vec2(0.0, 1.5)], edge);
    painter.circle_filled(at + vec2(0.0, 3.8), 1.0, Color32::BLACK);
}

/// The places where water leaves, as gratings.
pub fn draw_drains(painter: &Painter, window: Rect, placing: &Placing, drains: &[(f64, f64)]) {
    for &drain in drains {
        let Some(at) = placing.to_window(window, drain) else {
            continue;
        };
        let place = Rect::from_center_size(at, vec2(13.0, 13.0));
        let ring = Stroke::new(2.0, Color32::WHITE);
        painter.rect(place, 2.0, Color32::BLACK, ring, egui::StrokeKind::Middle);
        for along in [-3.0, 0.0, 3.0] {
            let ends = [at + vec2(along, -4.0), at + vec2(along, 4.0)];
            painter.line_segment(ends, Stroke::new(1.5, Color32::WHITE));
        }
    }
}

/// Which of the drains a click at a point of the window is meant for.
pub fn drain_at(
    drains: &[(f64, f64)],
    window: Rect,
    placing: &Placing,
    point: Pos2,
) -> Option<usize> {
    let away = drains.iter().enumerate().filter_map(|(index, &drain)| {
        Some((placing.to_window(window, drain)?.distance(point), index))
    });
    let nearest = away.min_by(|one, other| one.0.total_cmp(&other.0));
    nearest
        .filter(|(away, _)| *away <= NEAR_DRAIN)
        .map(|(_, index)| index)
}

/// Of water, to the millimetre or so.
pub fn depth_text(measures: Measures, metres: f64) -> String {
    let unit = measures.depth();
    format!("{:.1} {}", unit.of(metres), unit.name)
}

/// So little water as stands in a pond, or that of all of them.
pub fn water_text(measures: Measures, volume: f64, in_metres: bool) -> String {
    if !in_metres {
        return sizes::volume_text(measures, volume, false);
    }
    let unit = measures.water();
    let count = unit.of(volume);
    let decimals = usize::from(count > 0.0 && count < 10.0);
    format!("{count:.decimals$} {}", unit.name)
}

/// An area for a list: no survey tells that of a pond more closely.
pub fn short_area(measures: Measures, area: f64, in_metres: bool) -> String {
    if !in_metres {
        return sizes::area_text(
            measures,
            Some(Measure {
                value: area,
                in_metres,
            }),
        );
    }
    let unit = measures.area();
    let count = unit.of(area);
    let decimals = usize::from(count > 0.0 && count < 10.0);
    format!("{count:.decimals$} {}", unit.name)
}

struct Running {
    asked: Asked,
    progress: Progress,
    job: Job<Result<Found, Trouble>>,
}

/// A part of the survey with its water.
struct Sharp {
    asked: Asked,
    part: Window,
    picture: Overlay,
}

struct Sharpening {
    asked: Asked,
    part: Window,
    progress: Progress,
    job: Job<Result<Sharp, Trouble>>,
}

fn contains(whole: Window, part: Window) -> bool {
    whole.x <= part.x
        && whole.y <= part.y
        && whole.x + whole.width >= part.x + part.width
        && whole.y + whole.height >= part.y + part.height
}

/// The ponds of the job, and what works them out.
#[derive(Default)]
pub struct Standing {
    work: Arc<Mutex<Work>>,
    running: Option<Running>,
    found: Option<Rc<Found>>,
    /// What could not be found, so that it is not tried again and again, and why unless it was stopped.
    failed: Option<(Asked, Option<String>)>,
    /// What the map shows, sharper than in `found`, and the part that could not be made so.
    sharp: Option<Sharp>,
    sharpening: Option<Sharpening>,
    blurred: Option<(Asked, Window)>,
    /// What the map showed when it was drawn last.
    seen: Option<Area>,
    /// The chosen pond, by its place in the list.
    pub chosen: Option<usize>,
    /// What was seen on site, and the surface it was seen on.
    checks: Vec<PondCheck>,
    checks_of: Option<(LayerId, usize)>,
    taking: Option<Job<Result<Vec<PondCheck>, String>>>,
    /// How the last taking from a layer went: how many were taken, or why none.
    pub taken: Option<Result<usize, String>>,
    /// The picture of the site that the map of the report lies over, as the step "The report" says.
    pub over: Option<Source>,
    /// What is worked out waits until a test stops it.
    #[cfg(test)]
    pub is_held: bool,
}

impl Standing {
    pub fn found(&self) -> Option<&Rc<Found>> {
        self.found.as_ref()
    }

    /// What `Asked` says of the checks.
    pub fn checked(&self) -> Vec<((f64, f64), bool)> {
        let checked =
            (self.checks.iter()).map(|check| (check.place, check.state == PondState::NotThere));
        checked.collect()
    }

    /// Which check is that of a pond.
    fn check_of(&self, found: &Found, index: usize) -> Option<usize> {
        let place = found.places[index];
        let own = self.checks.iter().position(|check| check.place == place);
        own.or_else(|| {
            let asked = found.homes.iter().position(|home| *home == Some(index))?;
            let place = found.asked.checked[asked].0;
            self.checks.iter().position(|check| check.place == place)
        })
    }

    /// What was seen on site at each pond.
    pub fn seen_at(&self, found: &Found) -> Vec<Option<&PondCheck>> {
        if self.checks.is_empty() {
            return vec![None; found.ponds.len()];
        }
        let bits = |(x, y): (f64, f64)| (x.to_bits(), y.to_bits());
        let by_place: HashMap<(u64, u64), &PondCheck> = (self.checks.iter())
            .map(|check| (bits(check.place), check))
            .collect();
        let mut seen: Vec<Option<&PondCheck>> = (found.places.iter())
            .map(|place| by_place.get(&bits(*place)).copied())
            .collect();
        for (home, (place, _)) in found.homes.iter().zip(&found.asked.checked) {
            if let Some(pond) = home.filter(|&pond| seen[pond].is_none()) {
                seen[pond] = by_place.get(&bits(*place)).copied();
            }
        }
        seen
    }

    /// Says what was seen at a pond. One that says nothing is no check.
    pub fn see(&mut self, found: &Found, index: usize, mut check: PondCheck) {
        let at = self.check_of(found, index);
        match (at, check.says_nothing()) {
            (Some(at), true) => _ = self.checks.remove(at),
            (Some(at), false) => {
                check.place = self.checks[at].place;
                self.checks[at] = check;
            }
            (None, true) => {}
            (None, false) => {
                check.place = found.places[index];
                self.checks.push(check);
            }
        }
    }

    /// The checks whose pond is no longer found: another drain or another survey has taken it away, or made it a part of one
    /// that has a check of its own. Nothing is known of those that were not asked for yet.
    pub fn lost(&self, found: &Found) -> Vec<&PondCheck> {
        let asked = &found.asked.checked;
        let is_lost = |check: &&PondCheck| {
            let home = asked.iter().position(|(place, _)| *place == check.place);
            home.is_some_and(|at| found.homes[at].is_none()) && !found.places.contains(&check.place)
        };
        self.checks.iter().filter(is_lost).collect()
    }

    /// Forgets the checks whose pond is no longer found.
    pub fn forget_lost(&mut self, found: &Found) {
        let lost: Vec<(f64, f64)> = self.lost(found).iter().map(|it| it.place).collect();
        self.checks.retain(|check| !lost.contains(&check.place));
    }

    pub fn is_taking(&self) -> bool {
        self.taking.is_some()
    }

    /// Takes what a layer of ponds says was seen on site, in place of what is said here of the same ponds. `crs` is what the layer
    /// is taken to be in when its file does not say.
    pub fn take_checks(
        &mut self,
        context: &egui::Context,
        found: &Found,
        layer: &Arc<Features>,
        crs: Option<&Crs>,
    ) {
        let (work, asked, layer) = (self.work.clone(), found.asked.clone(), layer.clone());
        let crs = crs.cloned();
        self.taken = None;
        self.taking = Some(Job::start(context, move || {
            let work = work.lock().unwrap_or_else(PoisonError::into_inner);
            match (layer.info().crs.is_none(), crs) {
                (true, Some(crs)) => work.checks_of(&asked, &(*layer).clone().assuming(crs)),
                _ => work.checks_of(&asked, &layer),
            }
        }));
    }

    fn receive_checks(&mut self) {
        let Some(taking) = self.taking.take() else {
            return;
        };
        self.taken = Some(match taking.result() {
            None => {
                self.taking = Some(taking);
                return;
            }
            Some(None) => Err("This stopped unexpectedly".into()),
            Some(Some(Err(problem))) => Err(problem),
            Some(Some(Ok(taken))) => {
                let count = taken.len();
                for check in taken {
                    self.checks.retain(|own| own.place != check.place);
                    self.checks.push(check);
                }
                Ok(count)
            }
        });
    }

    pub fn progress(&self) -> Option<&Progress> {
        self.running.as_ref().map(|it| &it.progress)
    }

    /// Why `asked` was not found: `Some(None)` when the user stopped it.
    pub fn trouble(&self, asked: &Asked) -> Option<Option<&str>> {
        let (failed, why) = self.failed.as_ref()?;
        (failed == asked).then_some(why.as_deref())
    }

    /// Tries again what the user has stopped.
    pub fn try_again(&mut self) {
        self.failed = None;
    }

    pub fn stop(&self) {
        if let Some(running) = &self.running {
            running.progress.stop();
        }
        if let Some(sharpening) = &self.sharpening {
            sharpening.progress.stop();
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.running.is_none() && self.sharpening.is_none()
    }

    /// The file of a layer has changed, or the layer is gone.
    pub fn forget(&mut self, layer: LayerId) {
        // Only the surface: marks that were corrected are another question, which `want` answers with what is kept of
        // the old one. Letting go of all of it here found the surface again after every stroke of the brush.
        let is_of = |asked: &Asked| asked.source.layer == layer;
        let is_running = self.running.as_ref().is_some_and(|it| is_of(&it.asked));
        let is_found = self.found.as_ref().is_some_and(|it| is_of(&it.asked));
        if is_running || is_found {
            self.close();
        }
        self.failed.take_if(|(asked, _)| asked.is_about(layer));
    }

    /// Lets go of all files. Those that are still being read go with the thread that reads them.
    pub fn close(&mut self) {
        self.stop();
        self.work = Arc::default();
        (self.found, self.chosen) = (None, None);
        (self.sharp, self.blurred) = (None, None);
    }

    /// The picture of what the map shows, when it is sharper than that of all of the survey.
    pub fn sharper(&self, seen: Area) -> Option<&Overlay> {
        let (found, sharp) = (self.found.as_ref()?, self.sharp.as_ref()?);
        let is_it = sharp.asked == found.asked && contains(sharp.part, found.part_of(seen, 0.0)?);
        is_it.then_some(&sharp.picture)
    }

    /// Has it made for the part of the map that is seen, when the pixels of the survey are finer than the cells of the picture that is
    /// there. The rain comes first.
    pub fn sharpen(&mut self, context: &egui::Context, seen: Area) {
        if let Some(sharpening) = self.sharpening.take() {
            match sharpening.job.result() {
                None => self.sharpening = Some(sharpening),
                Some(Some(Ok(sharp))) => self.sharp = Some(sharp),
                // The coarse one stays, and this part is not tried again.
                // It is made again once the map lies still.
                Some(Some(Err(Trouble::Stopped))) => {}
                // The coarse one stays, and this part is not tried again.
                Some(_) => self.blurred = Some((sharpening.asked, sharpening.part)),
            }
        }
        let Some(found) = self.found.clone() else {
            (self.sharp, self.blurred) = (None, None);
            return;
        };
        let wanted = found.part_of(seen, 0.0).filter(|part| {
            let step = part.width.max(part.height).div_ceil(PICTURE).max(1);
            step < found.cells.step
        });
        let is_for = |asked: &Asked, part: Window| {
            *asked == found.asked && wanted.is_some_and(|wanted| contains(part, wanted))
        };
        if let Some(sharpening) = &self.sharpening {
            if !is_for(&sharpening.asked, sharpening.part) || self.running.is_some() {
                sharpening.progress.stop();
            }
            return;
        }
        let is_there = (self.sharp.as_ref()).is_some_and(|it| is_for(&it.asked, it.part));
        let is_blurred = (self.blurred.as_ref()).is_some_and(|(asked, part)| is_for(asked, *part));
        // Not while the map moves.
        let lies_still = self.seen.replace(seen) == Some(seen);
        if wanted.is_none() || is_there || is_blurred || self.running.is_some() {
            return;
        }
        if !lies_still {
            context.request_repaint();
            return;
        }
        let Some(part) = found.part_of(seen, AROUND) else {
            return;
        };
        let (work, asked, after) = (self.work.clone(), found.asked.clone(), found.after.clone());
        let (progress, metres) = (Progress::default(), found.metres);
        let gone = found.gone.clone();
        let reported = progress.clone();
        let wanted = asked.clone();
        let job = Job::start(context, move || {
            let work = work.lock().unwrap_or_else(PoisonError::into_inner);
            // The ponds that are shown are no longer kept, as after a finding that was stopped: nobody stopped this, so it
            // is a failure, which is not tried again with every frame.
            let not_kept = || Trouble::Other(String::new());
            let (Some(ground), Some(ponds)) = (&work.ground, &work.ponds) else {
                return Err(not_kept());
            };
            if !ponds.asked.has_ponds_of(&wanted) {
                return Err(not_kept());
            }
            let _in_use = wanted.source.file.in_use();
            let on_progress = &mut |done| reported.report(done);
            let cells = (ground.surface).picture(
                &ponds.water,
                &ponds.runoff,
                Some(part),
                PICTURE,
                on_progress,
            )?;
            let depths = match &after {
                Some(after) => cells.after(after),
                None => cells.when_full(&ponds.runoff),
            };
            let (pixels, _) = paint(&cells, &depths, metres, &gone);
            let map = wanted.map.as_ref();
            let picture = Overlay::new("standing water in view", &grid(&cells), pixels, map)?;
            Ok(Sharp {
                asked: wanted,
                part,
                picture,
            })
        });
        self.sharpening = Some(Sharpening {
            asked,
            part,
            progress,
            job,
        });
    }

    /// What writes the ponds as polygons, in another thread, once nothing else uses them: full, or after the rain that they were found with.
    pub fn ponds_writer(
        &self,
        found: &Found,
    ) -> impl FnOnce(&Path, bool) -> Result<(), String> + Send + 'static {
        let (work, asked, after) = (self.work.clone(), found.asked.clone(), found.after.clone());
        let checks: Vec<Option<PondCheck>> = (self.seen_at(found).into_iter())
            .map(|check| check.cloned())
            .collect();
        move |file, overwrite| {
            let work = work.lock().unwrap_or_else(PoisonError::into_inner);
            let ponds = (work.ponds.as_ref()).filter(|it| it.asked.has_ponds_of(&asked));
            let (Some(ground), Some(ponds)) = (&work.ground, ponds) else {
                return Err("The ponds have changed meanwhile. Save them again".into());
            };
            let _in_use = asked.source.file.in_use();
            let soft = match &asked.soft {
                Some(SoftFrom::Picture(source) | SoftFrom::Marks(source)) => Some(source),
                None => None,
            };
            let others: Vec<&Path> = (asked.kinds.iter().chain(soft))
                .map(|source| source.file.path())
                .collect();
            let go_on = &mut |_| std::ops::ControlFlow::Continue(());
            let written = match &after {
                None => (ponds.water)
                    .write_checked(file, &others, overwrite, &checks, go_on)
                    .map(|()| 1),
                Some(after) => {
                    let all = (&ground.surface, &ponds.water, &**after);
                    (ponds.runoff).write_checked(all, file, &others, overwrite, &checks, go_on)
                }
            };
            match written {
                Ok(0) => Err("No pond has enough water after this rain to be drawn".into()),
                Ok(_) => Ok(()),
                Err(error) => Err(format!("The ponds cannot be saved: {error}")),
            }
        }
    }

    /// The report of the ponds as they are shown, whose map lies over `over` when there is one.
    pub fn report(&self, found: &Found) -> Arc<Reported> {
        let stem = found.asked.source.file.path().file_stem();
        let name = stem.unwrap_or_default().to_string_lossy();
        let checks = self.seen_at(found).into_iter();
        Arc::new(Reported {
            work: self.work.clone(),
            asked: found.asked.clone(),
            after: found.after.clone(),
            checks: checks.map(|check| check.cloned()).collect(),
            lost: self.lost(found).len(),
            picture: self.over.clone(),
            name: format!("{name}-standing-water.html"),
        })
    }

    /// What writes the trees and buildings that were found to a file, in another thread, once nothing else uses them.
    pub fn kinds_writer(&self) -> impl FnOnce(&Path) -> Result<(), String> + Send + 'static {
        let work = self.work.clone();
        move |file| {
            let work = work.lock().unwrap_or_else(PoisonError::into_inner);
            let ground = (work.ground.as_ref()).ok_or("The ponds are not found yet")?;
            let written = ground.surface.write_kinds(file, false);
            written.map_err(|error| error.to_string())
        }
    }

    fn receive(&mut self) {
        let Some(running) = self.running.take() else {
            return;
        };
        let trouble = match running.job.result() {
            None => {
                self.running = Some(running);
                return;
            }
            Some(Some(Ok(found))) => {
                // Other drains give the ponds other numbers.
                let place = (self.found.as_ref().zip(self.chosen))
                    .map(|(before, chosen)| before.ponds[chosen].deepest);
                let is_it = |pond: &Pond| Some(pond.deepest) == place;
                self.chosen = found.ponds.iter().position(is_it);
                self.found = Some(Rc::new(found));
                // A part that could not be made sharper can be now.
                self.blurred = None;
                self.failed = None;
                return;
            }
            Some(Some(Err(Trouble::Stopped))) => None,
            Some(Some(Err(Trouble::Other(problem)))) => Some(problem),
            Some(None) => Some("This stopped unexpectedly".into()),
        };
        self.failed = Some((running.asked, trouble));
    }

    /// Finds what is asked, unless it is known, once what runs is done. Another amount of rain waits for the one before, so that the
    /// water follows the slider.
    pub fn want(&mut self, context: &egui::Context, asked: &Asked) {
        self.receive();
        self.receive_checks();
        // What was seen on one surface says nothing of another.
        // By the layer: one that is read anew is the same surface.
        let surface = (asked.source.layer, asked.band);
        if self.checks_of.as_ref() != Some(&surface) {
            self.checks.clear();
            (self.checks_of, self.taken) = (Some(surface), None);
        }
        let is_gone = |found: &mut Rc<Found>| !found.asked.is_of(asked);
        if self.found.take_if(is_gone).is_some() {
            self.chosen = None;
        }
        if (self.found.as_ref()).is_some_and(|found| found.asked == *asked)
            || self.trouble(asked).is_some()
        {
            // The one that runs is no longer asked for.
            if let Some(running) = &self.running {
                running.progress.stop();
            }
            return;
        }
        if let Some(running) = &self.running {
            if running.asked != *asked {
                if !running.asked.has_ponds_of(asked) {
                    running.progress.stop();
                }
                context.request_repaint_after(Duration::from_millis(50));
            }
            return;
        }
        let progress = Progress::default();
        #[cfg(test)]
        if self.is_held {
            progress.hold();
        }
        let (reported, work, wanted) = (progress.clone(), self.work.clone(), asked.clone());
        self.running = Some(Running {
            asked: asked.clone(),
            progress,
            job: Job::start(context, move || {
                let mut work = work.lock().unwrap_or_else(|poisoned| {
                    // Nobody knows how far it got.
                    let mut work = PoisonError::into_inner(poisoned);
                    *work = Work::default();
                    work
                });
                work.find(wanted, &reported)
            }),
        });
    }
}
