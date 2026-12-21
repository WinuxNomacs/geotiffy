//! The tool "Fill with water": the water that a hollow holds, from a place clicked on the map. Its numbers are in the panel
//! with the results, its curve below the map, and the water is drawn over the map in blues, and in 3D as a surface at its level.

use std::sync::Arc;

use eframe::egui::Color32;
use geotiffy_core::{
    Corner3d, Crs, DepthGrid, Filling, PlacedRaster, PointShape, Ramp, Raster, Shapes3d, Water,
};

use super::files::InUse;
use super::jobs::Progress;
use super::overlay::{Grid, Overlay};
use super::sources::Source;

/// The most cells of the picture over the map along a side, and of the surface in 3D.
const PICTURE: usize = 1024;
const SURFACE: usize = 256;
/// How much the water hides of what lies below it: on the map, and in 3D.
const ON_MAP: u8 = 190;
const IN_3D: u8 = 150;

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

/// The water as the map and the 3D view draw it.
pub struct Drawn {
    pub picture: Overlay,
    pub surface: Arc<Shapes3d>,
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
    let pixels = fine.depths.iter().map(|&depth| match depth.is_nan() {
        true => Color32::TRANSPARENT,
        false => {
            let [red, green, blue] = blue(f64::from(depth), deepest);
            Color32::from_rgba_unmultiplied(red, green, blue, ON_MAP)
        }
    });
    let picture = Overlay::new("water", &grid(&fine), pixels.collect(), map)?;
    let surface = surface(&coarse, water.level, deepest, map)?;
    Ok(Some(Drawn {
        picture,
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

/// Light where the water is shallow, dark where it is deep, in the blues of Davos.
fn blue(depth: f64, deepest: f64) -> [u8; 3] {
    let share = match deepest > 0.0 {
        true => (depth / deepest).clamp(0.0, 1.0),
        false => 0.0,
    };
    Ramp::Davos.colours()[(225.0 - share * 195.0).round() as usize]
}

/// A flat surface at the level of the water over the cells where it stands, which lets what lies below show through.
fn surface(
    depths: &DepthGrid,
    level: f64,
    deepest: f64,
    map: Option<&Crs>,
) -> Result<Shapes3d, String> {
    let width = depths.width;
    let places = grid(depths).corners_on_map(map)?;
    let origin = places.iter().flatten().next().copied().unwrap_or_default();
    let mut triangles = Vec::new();
    for (index, &depth) in depths.depths.iter().enumerate() {
        if depth.is_nan() {
            continue;
        }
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
        let [red, green, blue] = blue(f64::from(depth), deepest);
        let corner = |(x, y): (f64, f64)| Corner3d {
            at: [(x - origin.0) as f32, (y - origin.1) as f32, level as f32],
            colour: [red, green, blue, IN_3D],
        };
        for index in [0, 1, 2, 0, 2, 3] {
            triangles.push(corner(square[index]));
        }
    }
    Ok(Shapes3d {
        origin,
        triangles,
        opaque: 0,
        pieces: Vec::new(),
        points: Vec::new(),
        shape: PointShape::default(),
        lifted: Vec::new(),
        anchors: Vec::new(),
        heights: Some((level, level)),
    })
}
