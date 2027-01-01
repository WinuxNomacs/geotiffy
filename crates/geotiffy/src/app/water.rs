//! The tool "Fill with water": the water that a hollow holds, from a place clicked on the map. Its numbers are in the panel
//! with the results, its curve below the map, and the water is drawn over the map in blues, and in 3D as a surface at its level.

use std::sync::Arc;

use eframe::egui::{Color32, Painter, Pos2, Rect, Stroke};
use geotiffy_core::{
    Area, Corner3d, Crs, DepthGrid, Filling, Measures, PlacedRaster, PointShape, Raster, Shapes3d,
    Water,
};

use super::files::InUse;
use super::jobs::Progress;
use super::overlay::{self, Grid, Overlay};
use super::sizes::{Differences, decimals};
use super::sources::Source;
use super::view::Placing;

/// The most cells of the picture over the map along a side, and of the surface in 3D.
const PICTURE: usize = 1024;
const SURFACE: usize = 256;
/// How much the water hides of what lies below it: on the map, and in 3D.
const ON_MAP: u8 = 190;
const IN_3D: u8 = 150;
pub const SHORE: Color32 = Color32::from_rgb(5, 25, 90);
/// Water smaller than this in the window, in points, gets a ring around it, or nobody would find it.
const EASY_TO_SEE: f32 = 16.0;
/// The most lines that the shore is drawn of. That of water in very many small pieces is painted into the picture.
const MOST_SHORE: usize = 20_000;

/// What the water is worked out from.
#[derive(Clone, PartialEq)]
pub struct Asked {
    pub source: Source,
    pub band: usize,
    /// On the map.
    pub place: (f64, f64),
    pub map: Option<Crs>,
    pub least_depth: f64,
    /// `None` for the height at which the hollow spills over.
    pub level: Option<f64>,
}

/// The water of a hollow, and what is drawn of it.
pub struct Filled {
    pub water: Water,
    pub asked: Asked,
    pub drawn: Option<Drawn>,
}

impl Filled {
    /// Beside the place on the map: the height of the water, and how deep it is there.
    pub fn label(&self, measures: Measures) -> String {
        let water = &self.water;
        let differences = Differences::new(measures, water.unit.as_deref(), water.in_metres);
        let places = decimals(water.spill.height - water.bottom_height);
        let unit = (water.unit.as_ref())
            .map(|unit| format!(" {unit}"))
            .unwrap_or_default();
        let level = format!("Water at {:.places$}{unit}", water.level);
        let depth = water.level - water.clicked;
        match depth > 0.0 {
            true => {
                let depth = format!("{:.places$}", differences.of(depth));
                format!("{level}\n{} deep here", differences.shown.after(&depth))
            }
            false => format!("{level}\nDry here"),
        }
    }
}

/// The water as the map and the 3D view draw it.
pub struct Drawn {
    pub picture: Overlay,
    /// Where the water ends, on the map. Empty when the picture has it.
    shore: Vec<[(f64, f64); 2]>,
    /// Around all of the water, on the map.
    pub area: Option<Area>,
    pub surface: Arc<Shapes3d>,
}

impl Drawn {
    #[cfg(test)]
    pub fn shore(&self) -> &[[(f64, f64); 2]] {
        &self.shore
    }

    /// Over the map, or over the ground in 3D.
    pub fn draw_shore(&self, painter: &Painter, window: Rect, placing: &Placing) {
        overlay::draw_outline(painter, window, placing, &self.shore, SHORE);
        if let Some((middle, radius)) = self.ring(window, placing)
            && window.contains(middle)
        {
            for (width, colour) in [(5.0, Color32::WHITE), (2.5, SHORE)] {
                painter.circle_stroke(middle, radius, Stroke::new(width, colour));
            }
        }
    }

    /// The ring around water that is too small to see at the scale of the window: its middle and radius.
    pub fn ring(&self, window: Rect, placing: &Placing) -> Option<(Pos2, f32)> {
        let area = self.area.as_ref()?;
        let corners = [
            (area.west, area.south),
            (area.west, area.north),
            (area.east, area.south),
            (area.east, area.north),
        ];
        let corners: Option<Vec<Pos2>> = (corners.into_iter())
            .map(|corner| placing.to_window(window, corner))
            .collect();
        let around = Rect::from_points(&corners?);
        (around.size().max_elem() < EASY_TO_SEE).then(|| (around.center(), EASY_TO_SEE))
    }
}

/// Works the water out. `None` when it was stopped.
pub fn fill(
    asked: Asked,
    open: impl FnOnce() -> Result<(InUse, Raster), String>,
    progress: &Progress,
) -> Result<Option<Filled>, String> {
    let (_in_use, raster) = open()?;
    let placed =
        PlacedRaster::new(raster, asked.map.as_ref()).map_err(|error| error.to_string())?;
    let filling = Filling {
        level: asked.level,
        least_depth: asked.least_depth,
    };
    let found = placed.water(asked.band, asked.place, &filling, &mut |done| {
        progress.report(done)
    });
    let water = match found {
        Ok(water) => water,
        Err(error) if error.is_cancelled() => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let drawn = draw(&water, asked.map.as_ref())?;
    Ok(Some(Filled {
        water,
        asked,
        drawn,
    }))
}

/// What is drawn of the water. `None` without water.
fn draw(water: &Water, map: Option<&Crs>) -> Result<Option<Drawn>, String> {
    let (Some(fine), Some(coarse)) = (water.depth_grid(PICTURE), water.depth_grid(SURFACE)) else {
        return Ok(None);
    };
    let deepest = water.deepest;
    let wet: Vec<bool> = fine.depths.iter().map(|depth| !depth.is_nan()).collect();
    let mut shore = overlay::outline(&grid(&fine), &wet, map)?;
    let area = Area::around(shore.iter().flatten().copied());
    let is_painted = shore.len() > MOST_SHORE;
    if is_painted {
        shore.clear();
    }
    let pixels = fine
        .depths
        .iter()
        .enumerate()
        .map(|(index, &depth)| match depth.is_nan() {
            true => Color32::TRANSPARENT,
            false if is_painted && is_at_shore(&wet, fine.width, index) => SHORE,
            false => {
                let [red, green, blue] = blue(f64::from(depth), deepest);
                Color32::from_rgba_unmultiplied(red, green, blue, ON_MAP)
            }
        });
    let picture = Overlay::new("water", &grid(&fine), pixels.collect(), map)?;
    let cells = grid(&coarse);
    let wet = (coarse.depths.iter().enumerate())
        .filter(|(_, depth)| !depth.is_nan())
        .map(|(index, &depth)| (index, water.level, blue(f64::from(depth), deepest)));
    let surface = surface(&cells, &cells.corners_on_map(map)?, wet);
    Ok(Some(Drawn {
        picture,
        shore,
        area,
        surface: Arc::new(surface),
    }))
}

fn grid(depths: &DepthGrid) -> Grid<'_> {
    Grid {
        width: depths.width,
        height: depths.height,
        transform: depths.transform,
        crs: depths.crs.as_ref(),
    }
}

/// Whether a cell with water lies beside one without, or at the edge of the picture.
fn is_at_shore(wet: &[bool], width: usize, index: usize) -> bool {
    let (column, row) = (index % width, index / width);
    column == 0
        || row == 0
        || column == width - 1
        || index + width >= wet.len()
        || [index - 1, index + 1, index - width, index + width]
            .iter()
            .any(|&beside| !wet[beside])
}

/// Light where the water is shallow, dark where it is deep, and blue everywhere, so that it stands out from grey and pale maps.
pub fn blue(depth: f64, deepest: f64) -> [u8; 3] {
    let share = match deepest > 0.0 {
        true => (depth / deepest).clamp(0.0, 1.0),
        false => 0.0,
    };
    let (shallow, deep) = ([80.0, 190.0, 255.0], [10.0, 50.0, 150.0]);
    std::array::from_fn(|part| {
        let (from, to): (f64, f64) = (shallow[part], deep[part]);
        (from + (to - from) * share).round() as u8
    })
}

/// A flat piece over each cell where water stands, which lets what lies below show through. `wet` are these cells of `grid`, whose
/// corners lie at `places` on the map, with the level of the water and its colour.
pub fn surface(
    grid: &Grid,
    places: &[Option<(f64, f64)>],
    wet: impl Iterator<Item = (usize, f64, [u8; 3])>,
) -> Shapes3d {
    let width = grid.width;
    let origin = places.iter().flatten().next().copied().unwrap_or_default();
    let mut triangles = Vec::new();
    let mut heights: Option<(f64, f64)> = None;
    for (index, level, [red, green, blue]) in wet {
        let (lowest, highest) = heights.unwrap_or((level, level));
        heights = Some((lowest.min(level), highest.max(level)));
        let (column, row) = (index % width, index / width);
        let at = |column: usize, row: usize| places[row * (width + 1) + column];
        let square = [
            at(column, row),
            at(column + 1, row),
            at(column + 1, row + 1),
            at(column, row + 1),
        ];
        let Some(square) = square.into_iter().collect::<Option<Vec<_>>>() else {
            continue;
        };
        let corner = |(x, y): (f64, f64)| Corner3d {
            at: [(x - origin.0) as f32, (y - origin.1) as f32, level as f32],
            colour: [red, green, blue, IN_3D],
        };
        for index in [0, 1, 2, 0, 2, 3] {
            triangles.push(corner(square[index]));
        }
    }
    Shapes3d {
        origin,
        triangles,
        opaque: 0,
        pieces: Vec::new(),
        points: Vec::new(),
        shape: PointShape::default(),
        lifted: Vec::new(),
        anchors: Vec::new(),
        heights,
    }
}
