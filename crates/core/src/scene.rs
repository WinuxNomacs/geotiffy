//! A surface seen in 3D: the camera that looks at it, which of its tiles a view needs, and what lies under a point of the
//! window. Nothing here needs a graphics card.
//!
//! Around the camera, places are in metres from the place it looks at: east, north and up. Map units become metres
//! there, and heights are raised by the exaggeration. Being near nothing large, the numbers stay exact enough for the f32
//! of the graphics card, however far the map lies from the origin of its coordinate system.

use crate::placed::Area;

/// How much the camera takes in from top to bottom, in radians.
pub const FIELD_OF_VIEW: f64 = std::f64::consts::FRAC_PI_4;

/// Further, and the camera would look along the ground or under it.
pub const MOST_TILT: f64 = 1.45;

/// How many times heights can be raised, or lowered.
pub const EXAGGERATION: std::ops::RangeInclusive<f64> = 0.1..=20.0;

/// Tiles finer than the pixels of the raster by this many levels: a tile of this level has a height for each pixel.
pub const FINEST_3D_LEVEL: i32 = -3;

/// The cells of the heights of a tile, along each side.
pub const CELLS: usize = 64;

/// A 4 x 4 matrix, column after column, as the graphics card takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix(pub [f64; 16]);

impl Matrix {
    fn at(&self, row: usize, column: usize) -> f64 {
        self.0[column * 4 + row]
    }

    pub fn times(&self, other: &Matrix) -> Matrix {
        let mut product = [0.0; 16];
        for column in 0..4 {
            for row in 0..4 {
                product[column * 4 + row] =
                    (0..4).map(|k| self.at(row, k) * other.at(k, column)).sum();
            }
        }
        Matrix(product)
    }

    /// The point, with a fourth coordinate of 1, carried through: x, y, z and w.
    pub fn apply(&self, [x, y, z]: [f64; 3]) -> [f64; 4] {
        std::array::from_fn(|row| {
            self.at(row, 0) * x + self.at(row, 1) * y + self.at(row, 2) * z + self.at(row, 3)
        })
    }

    pub fn to_f32(&self) -> [f32; 16] {
        self.0.map(|value| value as f32)
    }
}

/// How the units of the map become metres around the camera, and how much the heights are raised.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ground {
    /// Along the x and y of the map. 1 for a map in metres; for one in degrees, as many metres as a degree is long there.
    pub metres_per_unit: (f64, f64),
    pub exaggeration: f64,
}

/// A camera that turns around a place on the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// The place it looks at, in the units of the map, and its height in those of the heights.
    pub target: (f64, f64),
    pub height: f64,
    /// Where it looks, clockwise from north, in radians.
    pub heading: f64,
    /// From straight down, in radians: at most [`MOST_TILT`].
    pub tilt: f64,
    /// From the place it looks at, in metres.
    pub distance: f64,
}

/// What the camera sees, in metres around the place it looks at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sight {
    pub eye: [f64; 3],
    pub forward: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    /// Width over height of the window.
    pub aspect: f64,
    /// Nearer than this, nothing is drawn.
    pub near: f64,
    /// To the graphics card: depth 1 at `near`, falling towards 0 without end, which keeps depth exact far away.
    pub view_projection: Matrix,
}

/// A half line from the eye, in metres around the place the camera looks at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: [f64; 3],
    pub direction: [f64; 3],
}

impl Ray {
    fn at(&self, t: f64) -> [f64; 3] {
        std::array::from_fn(|axis| self.origin[axis] + t * self.direction[axis])
    }
}

impl Camera {
    /// Sees the whole area from the south, tilted, with its middle at `height`.
    pub fn of(area: &Area, height: f64, ground: &Ground) -> Camera {
        let across = area.width() * ground.metres_per_unit.0;
        let down = area.height() * ground.metres_per_unit.1;
        Camera {
            target: area.centre(),
            height,
            heading: 0.0,
            tilt: 0.9,
            // Near enough that the area fills most of a window wider than high.
            distance: (across.max(down) * 1.3).max(1.0),
        }
    }

    /// Where a place of the map, at a height, lies around the camera.
    pub fn local(&self, ground: &Ground, (x, y): (f64, f64), height: f64) -> [f64; 3] {
        [
            (x - self.target.0) * ground.metres_per_unit.0,
            (y - self.target.1) * ground.metres_per_unit.1,
            (height - self.height) * ground.exaggeration,
        ]
    }

    /// The place of the map and the height of a point around the camera.
    pub fn on_map(&self, ground: &Ground, [x, y, z]: [f64; 3]) -> ((f64, f64), f64) {
        (
            (
                self.target.0 + x / ground.metres_per_unit.0,
                self.target.1 + y / ground.metres_per_unit.1,
            ),
            self.height + z / ground.exaggeration,
        )
    }

    pub fn sight(&self, aspect: f64) -> Sight {
        let (sin_tilt, cos_tilt) = self.tilt.clamp(0.0, MOST_TILT).sin_cos();
        let (sin_heading, cos_heading) = self.heading.sin_cos();
        let forward = [sin_tilt * sin_heading, sin_tilt * cos_heading, -cos_tilt];
        let up = [cos_tilt * sin_heading, cos_tilt * cos_heading, sin_tilt];
        let right = cross(forward, up);
        let eye = forward.map(|axis| -axis * self.distance);
        let near = (self.distance * 0.005).max(0.01);
        let focal = 1.0 / (FIELD_OF_VIEW / 2.0).tan();
        // Rows of what the camera sees: right, up and backwards.
        let row = |axis: [f64; 3]| (axis, -dot(axis, eye));
        let (r, u, b) = (row(right), row(up), row(forward.map(|value| -value)));
        #[rustfmt::skip]
        let view = Matrix([
            r.0[0], u.0[0], b.0[0], 0.0,
            r.0[1], u.0[1], b.0[1], 0.0,
            r.0[2], u.0[2], b.0[2], 0.0,
            r.1, u.1, b.1, 1.0,
        ]);
        #[rustfmt::skip]
        let projection = Matrix([
            focal / aspect, 0.0, 0.0, 0.0,
            0.0, focal, 0.0, 0.0,
            0.0, 0.0, 0.0, -1.0,
            0.0, 0.0, near, 0.0,
        ]);
        Sight {
            eye,
            forward,
            right,
            up,
            aspect,
            near,
            view_projection: projection.times(&view),
        }
    }

    /// From the eye through a point of the window, given from -1 at the left and the bottom to 1 at the right and the top.
    pub fn ray(sight: &Sight, (x, y): (f64, f64)) -> Ray {
        let half = (FIELD_OF_VIEW / 2.0).tan();
        let direction: [f64; 3] = std::array::from_fn(|axis| {
            sight.forward[axis]
                + x * half * sight.aspect * sight.right[axis]
                + y * half * sight.up[axis]
        });
        let length = dot(direction, direction).sqrt();
        Ray {
            origin: sight.eye,
            direction: direction.map(|axis| axis / length),
        }
    }
}

fn dot(one: [f64; 3], other: [f64; 3]) -> f64 {
    one[0] * other[0] + one[1] * other[1] + one[2] * other[2]
}

fn cross(one: [f64; 3], other: [f64; 3]) -> [f64; 3] {
    [
        one[1] * other[2] - one[2] * other[1],
        one[2] * other[0] - one[0] * other[2],
        one[0] * other[1] - one[1] * other[0],
    ]
}

/// The tiles of the 2D map: a tile of level 0 has `pixels` pixels along each side, each `unit` wide, and the next
/// level's are twice as wide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileGrid {
    /// The top left corner of tile 0, 0 on every level.
    pub corner: (f64, f64),
    pub unit: f64,
    pub pixels: usize,
}

/// A tile of a [`TileGrid`], counted to the east and to the south.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TilePlace {
    pub level: i32,
    pub x: i64,
    pub y: i64,
}

impl TileGrid {
    pub fn side(&self, level: i32) -> f64 {
        self.unit * self.pixels as f64 * 2_f64.powi(level)
    }

    pub fn area(&self, tile: TilePlace) -> Area {
        let side = self.side(tile.level);
        Area {
            west: self.corner.0 + tile.x as f64 * side,
            east: self.corner.0 + (tile.x + 1) as f64 * side,
            north: self.corner.1 - tile.y as f64 * side,
            south: self.corner.1 - (tile.y + 1) as f64 * side,
        }
    }

    /// The tiles of a level that lie over the area.
    fn over(&self, level: i32, area: &Area) -> Vec<TilePlace> {
        let side = self.side(level);
        let index = |distance: f64| (distance / side).floor() as i64;
        // An east or south edge on the line between two tiles belongs to the first.
        let last = |distance: f64| (distance / side).ceil() as i64 - 1;
        let (west, east) = (
            index(area.west - self.corner.0),
            last(area.east - self.corner.0),
        );
        let (north, south) = (
            index(self.corner.1 - area.north),
            last(self.corner.1 - area.south),
        );
        (north..=south.max(north))
            .flat_map(|y| (west..=east.max(west)).map(move |x| TilePlace { level, x, y }))
            .collect()
    }

    /// The level at which a few tiles hold the whole area.
    pub fn coarsest(&self, area: &Area) -> i32 {
        let longest = area.width().max(area.height()) / (self.unit * self.pixels as f64);
        (longest.log2().ceil() as i32).max(FINEST_3D_LEVEL)
    }
}

/// What [`tiles_in_sight`] looks at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub grid: TileGrid,
    /// Where the raster lies.
    pub extent: Area,
    /// Its lowest and highest heights, as far as they are known.
    pub heights: (f64, f64),
}

/// The tiles that the camera sees, each about as fine as the pixels of the window where it lies: finer near the camera,
/// coarser far off. At most `most`; when more would be needed, all are coarser.
pub fn tiles_in_sight(
    camera: &Camera,
    ground: &Ground,
    surface: &Surface,
    window: (f64, f64),
    most: usize,
) -> Vec<TilePlace> {
    let sight = camera.sight(window.0 / window.1.max(1.0));
    let first = surface.grid.coarsest(&surface.extent);
    let roots = surface.grid.over(first, &surface.extent);
    let mut largest = 1.0;
    loop {
        let mut chosen = Vec::new();
        let mut waiting = roots.clone();
        let mut is_over = false;
        while let Some(tile) = waiting.pop() {
            let area = surface.grid.area(tile);
            let corners = box_corners(camera, ground, &area, surface.heights);
            if !is_seen(&sight, &corners) {
                continue;
            }
            let texel = surface.grid.side(tile.level) / surface.grid.pixels as f64
                * ground.metres_per_unit.0.max(ground.metres_per_unit.1);
            let distance = nearest(&sight, &corners).max(sight.near);
            let on_window = texel * window.1 / (2.0 * distance * (FIELD_OF_VIEW / 2.0).tan());
            if on_window > largest && tile.level > FINEST_3D_LEVEL {
                let finer = |x: i64, y: i64| TilePlace {
                    level: tile.level - 1,
                    x: tile.x * 2 + x,
                    y: tile.y * 2 + y,
                };
                let children = [finer(0, 0), finer(1, 0), finer(0, 1), finer(1, 1)];
                waiting.extend(
                    children
                        .into_iter()
                        .filter(|child| overlaps(&surface.grid.area(*child), &surface.extent)),
                );
            } else {
                chosen.push(tile);
            }
            if chosen.len() + waiting.len() > most {
                is_over = true;
                break;
            }
        }
        if !is_over || largest > 1e6 {
            chosen.sort_by_key(|tile| (tile.level, tile.y, tile.x));
            chosen.truncate(most);
            return chosen;
        }
        largest *= 1.5;
    }
}

fn overlaps(one: &Area, other: &Area) -> bool {
    one.west < other.east
        && other.west < one.east
        && one.south < other.north
        && other.south < one.north
}

fn box_corners(
    camera: &Camera,
    ground: &Ground,
    area: &Area,
    heights: (f64, f64),
) -> [[f64; 3]; 8] {
    std::array::from_fn(|index| {
        let x = if index & 1 == 0 { area.west } else { area.east };
        let y = if index & 2 == 0 {
            area.south
        } else {
            area.north
        };
        let z = if index & 4 == 0 { heights.0 } else { heights.1 };
        camera.local(ground, (x, y), z)
    })
}

/// Whether any of the box can lie within the window: not when all its corners lie beyond one of its sides, or behind.
fn is_seen(sight: &Sight, corners: &[[f64; 3]; 8]) -> bool {
    let clipped = corners.map(|corner| sight.view_projection.apply(corner));
    let all = |beyond: fn(&[f64; 4]) -> bool| clipped.iter().all(beyond);
    !(all(|c| c[0] < -c[3])
        || all(|c| c[0] > c[3])
        || all(|c| c[1] < -c[3])
        || all(|c| c[1] > c[3])
        || all(|c| c[3] <= 0.0))
}

/// From the eye to the nearest point of the box.
fn nearest(sight: &Sight, corners: &[[f64; 3]; 8]) -> f64 {
    let least = |axis: usize| {
        corners
            .iter()
            .map(|c| c[axis])
            .fold(f64::INFINITY, f64::min)
    };
    let most = |axis: usize| {
        corners
            .iter()
            .map(|c| c[axis])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let gap: [f64; 3] = std::array::from_fn(|axis| {
        sight.eye[axis].clamp(least(axis), most(axis)) - sight.eye[axis]
    });
    dot(gap, gap).sqrt()
}

/// The heights of a tile: `cells` + 1 along each side, from its west edge to its east and from its north edge to its
/// south, with one more beyond each side for the slope at the edges. Not a number where there is none.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightGrid {
    pub area: Area,
    pub cells: usize,
    /// Row after row from the north, `cells` + 3 in each.
    pub heights: Vec<f32>,
}

impl HeightGrid {
    /// The area whose pixels, `cells` + 3 along each side, have their middles where the heights of `area` are.
    pub fn sampled_area(area: &Area, cells: usize) -> Area {
        let (across, down) = (area.width() / cells as f64, area.height() / cells as f64);
        Area {
            west: area.west - 1.5 * across,
            east: area.east + 1.5 * across,
            north: area.north + 1.5 * down,
            south: area.south - 1.5 * down,
        }
    }

    fn sample(&self, column: usize, row: usize) -> f64 {
        f64::from(self.heights[(row + 1) * (self.cells + 3) + column + 1])
    }

    /// Between the four heights around a place of the tile. `None` outside it, or where one of those it lies between is
    /// missing: on the line between two heights, only those two count.
    pub fn height_at(&self, (x, y): (f64, f64)) -> Option<f64> {
        let cells = self.cells as f64;
        // A place on a side or a line between heights, a little off by rounding, is on it.
        let onto = |at: f64| {
            if (at - at.round()).abs() < 1e-9 * cells {
                at.round()
            } else {
                at
            }
        };
        let column = onto((x - self.area.west) / self.area.width() * cells);
        let row = onto((self.area.north - y) / self.area.height() * cells);
        if !(0.0..=cells).contains(&column) || !(0.0..=cells).contains(&row) {
            return None;
        }
        let (left, top) = (
            (column.floor() as usize).min(self.cells - 1),
            (row.floor() as usize).min(self.cells - 1),
        );
        let (a, b) = (column - left as f64, row - top as f64);
        let around = [
            (left, top, (1.0 - a) * (1.0 - b)),
            (left + 1, top, a * (1.0 - b)),
            (left, top + 1, (1.0 - a) * b),
            (left + 1, top + 1, a * b),
        ];
        let height: f64 = (around.into_iter())
            .filter(|(_, _, weight)| *weight > 0.0)
            .map(|(column, row, weight)| self.sample(column, row) * weight)
            .sum();
        height.is_finite().then_some(height)
    }

    /// Its lowest and highest heights, those beyond its sides left out.
    pub fn range(&self) -> Option<(f64, f64)> {
        let mut range: Option<(f64, f64)> = None;
        for row in 0..=self.cells {
            for column in 0..=self.cells {
                let height = self.sample(column, row);
                if height.is_finite() {
                    let (low, high) = range.get_or_insert((height, height));
                    *low = low.min(height);
                    *high = high.max(height);
                }
            }
        }
        range
    }
}

/// The first place where the ray meets the heights of any of the tiles, with its height. Exact to a ten-thousandth of
/// a cell.
pub fn hit<'a>(
    camera: &Camera,
    ground: &Ground,
    ray: &Ray,
    tiles: impl IntoIterator<Item = &'a HeightGrid>,
) -> Option<((f64, f64), f64)> {
    let mut first: Option<f64> = None;
    for tile in tiles {
        let Some((low, high)) = tile.range() else {
            continue;
        };
        // A level tile is a box with room in it all the same.
        let room = 1e-3 * (1.0 + low.abs().max(high.abs()));
        let corners = box_corners(camera, ground, &tile.area, (low - room, high + room));
        let Some((enters, leaves)) = through_box(ray, &corners) else {
            continue;
        };
        let leaves = first.map_or(leaves, |first| leaves.min(first));
        if leaves <= enters {
            continue;
        }
        let above = |t: f64| -> Option<f64> {
            let point = ray.at(t);
            let (place, _) = camera.on_map(ground, point);
            let height = tile.height_at(place)?;
            Some(point[2] - (height - camera.height) * ground.exaggeration)
        };
        let cell = tile.area.width() / tile.cells as f64 * ground.metres_per_unit.0;
        let steps = ((leaves - enters) / (cell / 4.0))
            .ceil()
            .clamp(8.0, 100_000.0);
        let step = (leaves - enters) / steps;
        let mut before: Option<(f64, f64)> = None;
        for index in 0..=steps as usize {
            let t = enters + index as f64 * step;
            let Some(now) = above(t) else {
                before = None;
                continue;
            };
            if now <= 0.0 {
                let (mut over, mut under) = match before {
                    Some((t_before, _)) => (t_before, t),
                    // Already under at the edge of the tile: the ray enters through its side.
                    None => (t, t),
                };
                for _ in 0..60 {
                    let middle = (over + under) / 2.0;
                    match above(middle) {
                        Some(value) if value > 0.0 => over = middle,
                        _ => under = middle,
                    }
                }
                first = Some(first.map_or(under, |first| first.min(under)));
                break;
            }
            before = Some((t, now));
        }
    }
    let t = first?;
    Some(camera.on_map(ground, ray.at(t)))
}

/// Where the ray enters and leaves the box, if it meets it.
fn through_box(ray: &Ray, corners: &[[f64; 3]; 8]) -> Option<(f64, f64)> {
    let (mut enters, mut leaves) = (0.0_f64, f64::INFINITY);
    for axis in 0..3 {
        let low = corners
            .iter()
            .map(|c| c[axis])
            .fold(f64::INFINITY, f64::min);
        let high = corners
            .iter()
            .map(|c| c[axis])
            .fold(f64::NEG_INFINITY, f64::max);
        let (origin, direction) = (ray.origin[axis], ray.direction[axis]);
        if direction.abs() < 1e-12 {
            if origin < low || origin > high {
                return None;
            }
            continue;
        }
        let (one, other) = ((low - origin) / direction, (high - origin) / direction);
        enters = enters.max(one.min(other));
        leaves = leaves.min(one.max(other));
    }
    (enters <= leaves).then_some((enters, leaves))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUND: Ground = Ground {
        metres_per_unit: (1.0, 1.0),
        exaggeration: 1.0,
    };

    fn camera() -> Camera {
        Camera {
            target: (500_000.0, 4_982_000.0),
            height: 100.0,
            heading: 0.6,
            tilt: 0.8,
            distance: 2_000.0,
        }
    }

    fn close(one: [f64; 3], other: [f64; 3]) -> bool {
        (0..3).all(|axis| (one[axis] - other[axis]).abs() < 1e-9)
    }

    #[test]
    fn the_camera_looks_at_its_target_from_its_distance_with_the_window_upright() {
        let sight = camera().sight(1.5);
        let length = |v: [f64; 3]| dot(v, v).sqrt();
        assert!((length(sight.eye) - 2_000.0).abs() < 1e-9);
        for axis in [sight.forward, sight.right, sight.up] {
            assert!((length(axis) - 1.0).abs() < 1e-12);
        }
        assert!(dot(sight.forward, sight.up).abs() < 1e-12);
        assert!(dot(sight.forward, sight.right).abs() < 1e-12);
        // Right lies level, and up leans upwards.
        assert!(sight.right[2].abs() < 1e-12 && sight.up[2] > 0.0);
        // The target is in the middle of the window, at the depth that its distance gives.
        let [x, y, z, w] = sight.view_projection.apply([0.0; 3]);
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
        assert!((z / w - sight.near / 2_000.0).abs() < 1e-12);
    }

    #[test]
    fn straight_down_with_no_heading_shows_north_at_the_top_and_east_at_the_right() {
        let camera = Camera {
            tilt: 0.0,
            heading: 0.0,
            ..camera()
        };
        let sight = camera.sight(1.0);
        assert!(close(sight.forward, [0.0, 0.0, -1.0]));
        assert!(close(sight.up, [0.0, 1.0, 0.0]));
        assert!(close(sight.right, [1.0, 0.0, 0.0]));
        let north = sight.view_projection.apply([0.0, 100.0, 0.0]);
        let east = sight.view_projection.apply([100.0, 0.0, 0.0]);
        assert!(north[1] / north[3] > 0.0 && (north[0] / north[3]).abs() < 1e-12);
        assert!(east[0] / east[3] > 0.0 && (east[1] / east[3]).abs() < 1e-12);
    }

    #[test]
    fn a_ray_through_a_point_of_the_window_lands_where_the_projection_puts_that_point() {
        let sight = camera().sight(1.6);
        let ray = Camera::ray(&sight, (0.4, -0.3));
        let point = ray.at(1_234.0);
        let [x, y, _, w] = sight.view_projection.apply(point);
        assert!((x / w - 0.4).abs() < 1e-9 && (y / w + 0.3).abs() < 1e-9);
        let middle = Camera::ray(&sight, (0.0, 0.0));
        assert!(close(middle.direction, sight.forward));
    }

    #[test]
    fn places_around_the_camera_go_back_to_the_map_exactly_far_from_the_origin() {
        let ground = Ground {
            metres_per_unit: (78_000.0, 111_000.0),
            exaggeration: 3.0,
        };
        let camera = Camera {
            target: (12.345_678_9, 45.678_901_2),
            ..camera()
        };
        let local = camera.local(&ground, (12.345_7, 45.678_8), 130.0);
        assert!((local[2] - 90.0).abs() < 1e-9);
        let (place, height) = camera.on_map(&ground, local);
        assert!((place.0 - 12.345_7).abs() < 1e-12 && (place.1 - 45.678_8).abs() < 1e-12);
        assert!((height - 130.0).abs() < 1e-9);
        // What the graphics card gets stays exact to a centimetre in f32, as it would not in coordinates of the map.
        let utm = super::tests::camera();
        let near = utm.local(&GROUND, (500_123.456, 4_982_234.567), 100.0);
        let in_f32 = near.map(|value| f64::from(value as f32));
        assert!(close(
            near.map(|v| (v * 100.0).round()),
            in_f32.map(|v| (v * 100.0).round())
        ));
        let northing: f64 = 4_982_234.567;
        assert!((f64::from(northing as f32) - northing).abs() > 0.01);
    }

    fn grid() -> TileGrid {
        TileGrid {
            corner: (0.0, 5_120.0),
            unit: 1.0,
            pixels: 512,
        }
    }

    fn surface() -> Surface {
        Surface {
            grid: grid(),
            extent: Area {
                west: 0.0,
                south: 0.0,
                east: 5_120.0,
                north: 5_120.0,
            },
            heights: (0.0, 100.0),
        }
    }

    #[test]
    fn tiles_near_the_camera_are_finer_than_those_far_off_and_cover_what_it_sees() {
        let camera = Camera {
            target: (2_560.0, 1_000.0),
            height: 0.0,
            heading: 0.0,
            tilt: 1.2,
            distance: 800.0,
        };
        let tiles = tiles_in_sight(&camera, &GROUND, &surface(), (1200.0, 800.0), 400);
        assert!(!tiles.is_empty());
        let area = |tile: &TilePlace| grid().area(*tile);
        let level_at = |x: f64, y: f64| {
            let holding = tiles.iter().find(|tile| {
                let area = area(tile);
                area.west <= x && x < area.east && area.south <= y && y < area.north
            });
            holding.map(|tile| tile.level)
        };
        let (near, far) = (
            level_at(2_560.0, 1_000.0).unwrap(),
            level_at(2_560.0, 4_800.0).unwrap(),
        );
        assert!(near < far, "{near} {far}");
        // None lies over another.
        for (index, one) in tiles.iter().enumerate() {
            for other in &tiles[index + 1..] {
                assert!(!overlaps(&area(one), &area(other)), "{one:?} {other:?}");
            }
        }
        // Far to the side of what the camera sees there are none.
        assert!(level_at(5_000.0, 1_000.0).is_none());
    }

    #[test]
    fn too_many_tiles_make_all_of_them_coarser() {
        let camera = Camera {
            target: (2_560.0, 2_560.0),
            height: 0.0,
            heading: 0.0,
            tilt: 0.0,
            distance: 300.0,
        };
        let all = tiles_in_sight(&camera, &GROUND, &surface(), (1200.0, 800.0), 400);
        let few = tiles_in_sight(&camera, &GROUND, &surface(), (1200.0, 800.0), 4);
        assert!(few.len() <= 4 && !few.is_empty());
        let finest = |tiles: &[TilePlace]| tiles.iter().map(|tile| tile.level).min().unwrap();
        assert!(finest(&few) > finest(&all));
        assert_eq!(finest(&all), FINEST_3D_LEVEL);
    }

    /// Heights of a slope that rises 0.1 to the east, from 50 at its west edge.
    fn slope(area: Area, cells: usize) -> HeightGrid {
        let at = |column: usize, _: usize| {
            let x = (column as f64 - 1.0) * area.width() / cells as f64;
            (50.0 + 0.1 * x) as f32
        };
        let side = cells + 3;
        HeightGrid {
            area,
            cells,
            heights: (0..side * side)
                .map(|index| at(index % side, index / side))
                .collect(),
        }
    }

    #[test]
    fn a_grid_gives_heights_between_its_samples_and_none_outside() {
        let area = Area {
            west: 1_000.0,
            south: 0.0,
            east: 1_640.0,
            north: 640.0,
        };
        let grid = slope(area, 64);
        assert!((grid.height_at((1_000.0, 0.0)).unwrap() - 50.0).abs() < 1e-3);
        assert!((grid.height_at((1_333.3, 321.0)).unwrap() - 83.33).abs() < 1e-3);
        assert!((grid.height_at((1_640.0, 640.0)).unwrap() - 114.0).abs() < 1e-3);
        assert_eq!(grid.height_at((999.0, 10.0)), None);
        let (low, high) = grid.range().unwrap();
        assert!((low - 50.0).abs() < 1e-3 && (high - 114.0).abs() < 1e-3);
        let mut holed = grid.clone();
        holed.heights[(5 + 1) * 67 + 5 + 1] = f32::NAN;
        assert_eq!(holed.height_at((1_050.5, 640.0 - 50.5)), None);
        assert!(holed.height_at((1_600.0, 100.0)).is_some());
        // On the line between two heights beside the hole, and on the side of the tile.
        assert!((holed.height_at((1_045.0, 600.0)).unwrap() - 54.5).abs() < 1e-3);
        assert!((grid.height_at((1_640.0 + 1e-10, 300.0)).unwrap() - 114.0).abs() < 1e-3);
    }

    #[test]
    fn a_ray_meets_the_surface_where_it_is_and_misses_where_it_is_not() {
        let camera = camera();
        let area = Area {
            west: 499_000.0,
            south: 4_981_000.0,
            east: 501_000.0,
            north: 4_983_000.0,
        };
        let tile = slope(area, 64);
        let sight = camera.sight(1.5);
        for point in [(0.0, 0.0), (0.3, -0.2), (-0.5, 0.4)] {
            let ray = Camera::ray(&sight, point);
            let (place, height) = hit(&camera, &GROUND, &ray, [&tile]).unwrap();
            let expected = 50.0 + 0.1 * (place.0 - area.west);
            assert!((height - expected).abs() < 1e-3, "{height} {expected}");
            // On the ray.
            let local = camera.local(&GROUND, place, height);
            let [x, y, _, w] = sight.view_projection.apply(local);
            assert!((x / w - point.0).abs() < 1e-6 && (y / w - point.1).abs() < 1e-6);
        }
        let upwards = Camera::ray(&sight, (0.0, 0.99));
        let away = Ray {
            direction: upwards.direction.map(|axis| -axis),
            ..upwards
        };
        assert!(hit(&camera, &GROUND, &away, [&tile]).is_none());
        // Raised heights are met where they are raised to.
        let raised = Ground {
            exaggeration: 4.0,
            ..GROUND
        };
        let ray = Camera::ray(&sight, (0.1, 0.1));
        let (place, height) = hit(&camera, &raised, &ray, [&tile]).unwrap();
        assert!((height - (50.0 + 0.1 * (place.0 - area.west))).abs() < 1e-3);
    }

    #[test]
    fn of_two_tiles_on_the_ray_the_nearer_is_met() {
        let camera = Camera {
            target: (0.0, 0.0),
            height: 0.0,
            heading: 0.0,
            tilt: 1.3,
            distance: 1_000.0,
        };
        let flat = |south: f64, height: f32| HeightGrid {
            area: Area {
                west: -500.0,
                south,
                east: 500.0,
                north: south + 1_000.0,
            },
            cells: 4,
            heights: vec![height; 49],
        };
        let (near, far) = (flat(-500.0, 0.0), flat(500.0, 0.0));
        let ray = Camera::ray(&camera.sight(1.0), (0.0, 0.0));
        let (place, _) = hit(&camera, &GROUND, &ray, [&far, &near]).unwrap();
        assert!(place.0.abs() < 1e-6 && place.1.abs() < 1e-3, "{place:?}");
    }
}
