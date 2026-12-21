//! The tool "Fill with water": the water that a hollow holds, from a place clicked on the map. Its numbers are in the panel
//! with the results, its curve below the map, and the water is drawn over the map in blues, and in 3D as a surface at its level.

use std::sync::{Arc, OnceLock};

use eframe::egui::{self, Color32, ColorImage, Mesh, Rect, TextureHandle, TextureOptions, pos2};
use geotiffy_core::{
    Corner3d, Crs, DepthGrid, Filling, PlacedRaster, PointShape, Ramp, Raster, Shapes3d, Water,
    convert_points,
};

use super::files::InUse;
use super::jobs::Progress;
use super::sources::Source;
use super::view::View;

/// The most cells of the picture over the map along a side, and of the surface in 3D.
const PICTURE: usize = 1024;
const SURFACE: usize = 256;
/// The most pieces of the net that bends the picture onto the map along a side.
const NET: usize = 32;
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
    picture: Arc<ColorImage>,
    /// Its place on the window, once it is there.
    texture: OnceLock<TextureHandle>,
    /// The corners of the pieces of a net over the picture, on the map, row by row: `None` where one has no place there.
    net: Vec<Option<(f64, f64)>>,
    pieces: (usize, usize),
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
    let picture = ColorImage::new([fine.width, fine.height], pixels.collect());
    let pieces = (NET.min(fine.width), NET.min(fine.height));
    let corners = (0..=pieces.1).flat_map(|row| {
        (0..=pieces.0).map(move |column| {
            (
                (column * fine.width) as f64 / pieces.0 as f64,
                (row * fine.height) as f64 / pieces.1 as f64,
            )
        })
    });
    let net = on_map(&fine, corners.collect(), map)?;
    let surface = surface(&coarse, water.level, deepest, map)?;
    Ok(Some(Drawn {
        picture: Arc::new(picture),
        texture: OnceLock::new(),
        net,
        pieces,
        surface: Arc::new(surface),
    }))
}

/// Light where the water is shallow, dark where it is deep, in the blues of Davos.
fn blue(depth: f64, deepest: f64) -> [u8; 3] {
    let share = match deepest > 0.0 {
        true => (depth / deepest).clamp(0.0, 1.0),
        false => 0.0,
    };
    Ramp::Davos.colours()[(225.0 - share * 195.0).round() as usize]
}

/// Takes places in cells of a grid, across and down from its corner, onto the map.
fn on_map(
    grid: &DepthGrid,
    cells: Vec<(f64, f64)>,
    map: Option<&Crs>,
) -> Result<Vec<Option<(f64, f64)>>, String> {
    let [x, across, x_down, y, y_across, down] = grid.transform;
    let places: Vec<(f64, f64)> = (cells.into_iter())
        .map(|(column, row)| {
            (
                x + column * across + row * x_down,
                y + column * y_across + row * down,
            )
        })
        .collect();
    match (&grid.crs, map) {
        (Some(own), Some(map)) if own != map => {
            convert_points(own, map, &places).map_err(|error| error.to_string())
        }
        _ => Ok(places.into_iter().map(Some).collect()),
    }
}

/// A flat surface at the level of the water over the cells where it stands, which lets what lies below show through.
fn surface(
    grid: &DepthGrid,
    level: f64,
    deepest: f64,
    map: Option<&Crs>,
) -> Result<Shapes3d, String> {
    let (width, height) = (grid.width, grid.height);
    let corners = (0..=height).flat_map(|row| (0..=width).map(move |column| (column, row)));
    let corners = corners.map(|(column, row)| (column as f64, row as f64));
    let places = on_map(grid, corners.collect(), map)?;
    let origin = places.iter().flatten().next().copied().unwrap_or_default();
    let mut triangles = Vec::new();
    for (index, &depth) in grid.depths.iter().enumerate() {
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

impl Drawn {
    /// Over the flat map, bent onto it where its coordinate system is another.
    pub fn draw(&self, painter: &egui::Painter, window: Rect, view: View) {
        let texture = self.texture.get_or_init(|| {
            let picture = (*self.picture).clone();
            painter
                .ctx()
                .load_texture("water", picture, TextureOptions::LINEAR)
        });
        let mut mesh = Mesh::with_texture(texture.id());
        let (across, down) = self.pieces;
        for (index, place) in self.net.iter().enumerate() {
            let (column, row) = (index % (across + 1), index / (across + 1));
            let at = place.map_or(window.center(), |place| view.to_window(window, place));
            let uv = pos2(column as f32 / across as f32, row as f32 / down as f32);
            mesh.vertices.push(egui::epaint::Vertex {
                pos: at,
                uv,
                color: Color32::WHITE,
            });
        }
        for row in 0..down {
            for column in 0..across {
                let corner = |column: usize, row: usize| (row * (across + 1) + column) as u32;
                let square = [
                    corner(column, row),
                    corner(column + 1, row),
                    corner(column + 1, row + 1),
                    corner(column, row + 1),
                ];
                if square
                    .iter()
                    .all(|&index| self.net[index as usize].is_some())
                {
                    mesh.add_triangle(square[0], square[1], square[2]);
                    mesh.add_triangle(square[0], square[2], square[3]);
                }
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }
}
