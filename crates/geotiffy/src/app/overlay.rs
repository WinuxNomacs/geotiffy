//! Pictures that tools draw over the map, such as the water of a hollow or what an eye sees: bent onto the map where their
//! coordinate system is another.

use std::sync::{Arc, OnceLock};

use eframe::egui::{self, Color32, ColorImage, Mesh, Rect, TextureHandle, TextureOptions, pos2};
use geotiffy_core::{Crs, convert_points};

use super::view::View;

/// The most pieces of the net that bends a picture onto the map along a side.
const NET: usize = 32;

/// Where the cells of a grid lie.
pub struct Grid<'a> {
    pub width: usize,
    pub height: usize,
    /// Of its cells, as GDAL gives one.
    pub transform: [f64; 6],
    pub crs: Option<&'a Crs>,
}

impl Grid<'_> {
    /// Takes places in its cells, across and down from its corner, onto the map: `None` where one has no place there.
    pub fn on_map(
        &self,
        cells: Vec<(f64, f64)>,
        map: Option<&Crs>,
    ) -> Result<Vec<Option<(f64, f64)>>, String> {
        let [x, across, x_down, y, y_across, down] = self.transform;
        let places: Vec<(f64, f64)> = (cells.into_iter())
            .map(|(column, row)| {
                (
                    x + column * across + row * x_down,
                    y + column * y_across + row * down,
                )
            })
            .collect();
        match (self.crs, map) {
            (Some(own), Some(map)) if own != map => {
                convert_points(own, map, &places).map_err(|error| error.to_string())
            }
            _ => Ok(places.into_iter().map(Some).collect()),
        }
    }

    /// The corners of all its cells, row by row, on the map.
    pub fn corners_on_map(&self, map: Option<&Crs>) -> Result<Vec<Option<(f64, f64)>>, String> {
        let (width, height) = (self.width, self.height);
        let corners = (0..=height).flat_map(|row| (0..=width).map(move |column| (column, row)));
        self.on_map(
            corners
                .map(|(column, row)| (column as f64, row as f64))
                .collect(),
            map,
        )
    }
}

/// A picture over the flat map, one pixel for each cell of a grid.
pub struct Overlay {
    /// What the window knows its texture by.
    name: &'static str,
    picture: Arc<ColorImage>,
    /// Its place on the window, once it is there.
    texture: OnceLock<TextureHandle>,
    /// The corners of the pieces of a net over the picture, on the map, row by row: `None` where one has no place there.
    net: Vec<Option<(f64, f64)>>,
    pieces: (usize, usize),
}

impl Overlay {
    /// `pixels` are those of the cells of `grid`, row by row.
    pub fn new(
        name: &'static str,
        grid: &Grid,
        pixels: Vec<Color32>,
        map: Option<&Crs>,
    ) -> Result<Overlay, String> {
        let (width, height) = (grid.width, grid.height);
        let pieces = (NET.min(width), NET.min(height));
        let corners = (0..=pieces.1).flat_map(|row| {
            (0..=pieces.0).map(move |column| {
                (
                    (column * width) as f64 / pieces.0 as f64,
                    (row * height) as f64 / pieces.1 as f64,
                )
            })
        });
        Ok(Overlay {
            name,
            picture: Arc::new(ColorImage::new([width, height], pixels)),
            texture: OnceLock::new(),
            net: grid.on_map(corners.collect(), map)?,
            pieces,
        })
    }

    /// Over the flat map, bent onto it where its coordinate system is another.
    pub fn draw(&self, painter: &egui::Painter, window: Rect, view: View) {
        let texture = self.texture.get_or_init(|| {
            let picture = (*self.picture).clone();
            painter
                .ctx()
                .load_texture(self.name, picture, TextureOptions::LINEAR)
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
