//! What a frame of the 3D view shows: where a place shows in the picture, the ground under a pixel, and the labels written
//! over it.

use std::collections::HashMap;
use std::sync::Arc;

use geotiffy_core::{Camera, Ground, HeightGrid, Label, LabelsAt, Sight, TilePlace, hit};

use crate::scene::{Frame, LabelAt, Scene};

/// The most labels in a picture of the 3D view, the nearest first.
pub const MOST_LABELS: usize = 200;

/// The ground of a frame as it was drawn. Pixels are counted from the top left of the picture, which is `size` pixels wide
/// and high.
pub struct Seen {
    pub camera: Camera,
    pub ground: Ground,
    pub sight: Sight,
    /// The heights of the tiles that were drawn.
    pub tiles: HashMap<TilePlace, Arc<HeightGrid>>,
}

impl Seen {
    /// The place on the ground under a pixel, with its height. `None` over the sky.
    pub fn ground_at(&self, size: (f64, f64), (x, y): (f64, f64)) -> Option<((f64, f64), f64)> {
        let ndc = (x / (size.0 / 2.0) - 1.0, 1.0 - y / (size.1 / 2.0));
        let ray = Camera::ray(&self.sight, ndc);
        hit(
            &self.camera,
            &self.ground,
            &ray,
            self.tiles.values().map(|heights| &**heights),
        )
    }

    /// Where a place at a height shows. `None` behind the camera, or too near it to be drawn.
    pub fn to_pixel(&self, size: (f64, f64), place: (f64, f64), height: f64) -> Option<(f64, f64)> {
        let local = self.camera.local(&self.ground, place, height);
        let [x, y, _, w] = self.sight.view_projection.apply(local);
        // Not a number too.
        if w.is_nan() || w < self.sight.near {
            return None;
        }
        Some(((1.0 + x / w) * size.0 / 2.0, (1.0 - y / w) * size.1 / 2.0))
    }

    /// How far a place at a height is from the eye, in metres as the view has them.
    pub fn distance(&self, place: (f64, f64), height: f64) -> f64 {
        let local = self.camera.local(&self.ground, place, height);
        let squares = (0..3).map(|axis| (local[axis] - self.sight.eye[axis]).powi(2));
        squares.sum::<f64>().sqrt()
    }
}

impl Scene {
    /// The ground of a frame of it.
    pub fn seen(&self, frame: &Frame) -> Seen {
        Seen {
            camera: self.camera,
            ground: self.ground,
            sight: frame.sight,
            tiles: frame.ground.iter().cloned().collect(),
        }
    }
}

/// Places labels in a picture of `size` pixels, the nearest first: each where nothing nearer hides it and no label placed
/// before lies, [`MOST_LABELS`] at most. Letters and points are `scale` times as large as their layers say, as for a window
/// of more pixels than points. Of two labels as near, the one that comes first wins.
pub fn place_labels(
    labels: Vec<LabelAt>,
    seen: &Seen,
    size: (usize, usize),
    scale: f32,
) -> LabelsAt {
    let whole = (size.0 as f64, size.1 as f64);
    let mut near: Vec<(f64, (f64, f64), LabelAt)> = (labels.into_iter())
        .filter_map(|label| {
            let at = seen.to_pixel(whole, label.place, label.height)?;
            let is_inside = (0.0..whole.0).contains(&at.0) && (0.0..whole.1).contains(&at.1);
            is_inside.then(|| (seen.distance(label.place, label.height), at, label))
        })
        .collect();
    near.sort_by(|one, other| one.0.total_cmp(&other.0));
    let mut placed = LabelsAt::new(size.0, size.1);
    for (distance, at, label) in near {
        if placed.placed.len() >= MOST_LABELS {
            break;
        }
        // Hidden behind the ground.
        let ground = seen.ground_at(whole, at);
        if ground.is_some_and(|(place, height)| seen.distance(place, height) < distance * 0.99) {
            continue;
        }
        let look = Label {
            size: label.label.size * scale,
            ..label.label.clone()
        };
        let point = label.text.is_point.then_some(label.point_size * scale);
        placed.add(&label.text.text, &look, (at.0 as f32, at.1 as f32), point);
    }
    placed
}
