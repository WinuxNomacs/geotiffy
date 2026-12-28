//! What the 3D view draws of points, lines and polygons: at the heights of their corners, or polygons raised from the
//! ground into walls and a roof. What it does not draw of them lies on the ground, in the pictures of the 2D map.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::features::{Entry, Features, ShapeKind, between, is_a_place};
use crate::over_surface::HeightsOver;
use crate::placed_features::{Paint, Pass, PlacedFeatures, PointShape, VectorStyle};
use crate::triangles::triangles;

/// The most corners of triangles, pieces of lines and points that the 3D view is given of one layer.
pub const MOST_IN_3D: usize = 4_000_000;

/// How far apart, in metres, a route that follows the ground is given its heights between two waypoints, at the least.
const FOLLOWED_EVERY: f64 = 2.0;

/// The most places between waypoints that the routes of a layer are given heights at.
const MOST_FOLLOWED: f64 = 100_000.0;

/// The highest that a polygon is raised, in the units of the heights.
pub const HIGHEST_RAISE: f64 = 100_000.0;

/// Where the 3D view draws the features of a layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum In3d {
    /// At the heights of their corners. Those without lie on the ground.
    #[default]
    AtHeights,
    /// On the ground, as the 2D map draws them.
    OnGround,
    /// Polygons as walls from the ground up to a flat roof; points and lines at their heights.
    Raised(Raise),
}

/// How far polygons are raised, in the units of the heights.
#[derive(Debug, Clone, PartialEq)]
pub enum Raise {
    /// By what each has in a column of the file.
    Column(String),
    By(f64),
}

impl In3d {
    /// Whether it can be drawn, and kept in a project: a raise from 0 to [`HIGHEST_RAISE`], or by a column with a name.
    pub fn is_possible(&self) -> bool {
        match self {
            In3d::Raised(Raise::By(height)) => (0.0..=HIGHEST_RAISE).contains(height),
            In3d::Raised(Raise::Column(name)) => !name.is_empty(),
            In3d::AtHeights | In3d::OnGround => true,
        }
    }
}

/// A corner of a triangle: east and north of the origin of the shapes it belongs to, in the units of the map, and at its
/// height. Red, green, blue and how much it hides of what lies behind, from 0 to 255.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner3d {
    pub at: [f32; 3],
    pub colour: [u8; 4],
}

/// A straight piece of a line, `width` pixels wide on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece3d {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub colour: [u8; 4],
    pub width: f32,
}

/// A point, drawn as the symbol of its layer facing the camera, `size` pixels across.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point3d {
    pub at: [f32; 3],
    pub colour: [u8; 4],
    pub size: f32,
}

/// Where the label of a feature drawn in 3D belongs: at its point, the middle corner of its line, or the middle of its
/// polygon, at the top of one that is raised.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor3d {
    pub feature: usize,
    pub at: [f32; 3],
    /// What its first shape is: the label of a point goes beside it, others over their place.
    pub kind: ShapeKind,
}

/// What the 3D view draws of a layer of features.
#[derive(Debug, Clone, PartialEq)]
pub struct Shapes3d {
    /// On the map, which all places count from.
    pub origin: (f64, f64),
    /// Their corners three by three: first those that hide what lies behind them, then those that let it show through.
    pub triangles: Vec<Corner3d>,
    /// How many corners of `triangles` hide what lies behind.
    pub opaque: usize,
    pub pieces: Vec<Piece3d>,
    pub points: Vec<Point3d>,
    pub shape: PointShape,
    /// For each feature, whether it is drawn here. The others lie on the ground.
    pub lifted: Vec<bool>,
    /// One for each feature drawn here, in their order.
    pub anchors: Vec<Anchor3d>,
    /// The lowest and the highest of the heights.
    pub heights: Option<(f64, f64)>,
}

impl Shapes3d {
    /// How much there is to draw, as [`MOST_IN_3D`] counts it.
    pub fn size(&self) -> usize {
        self.triangles.len() + self.pieces.len() + self.points.len()
    }
}

/// The heights of the ground at places on the map: one for each, `None` where it has none.
pub type GroundAt<'a> = dyn FnMut(&[(f64, f64)]) -> Result<Vec<Option<f64>>> + 'a;

/// Places with their heights, by the corner of a route that they come after.
type Followed = HashMap<usize, Vec<((f64, f64), f64)>>;

impl PlacedFeatures {
    /// What the 3D view draws of the features in a style whose sizes are pixels of the screen. A feature is drawn at its
    /// heights only when each of its corners has one. `ground` gives the heights under raised polygons, which stand on the
    /// lowest of them, and under corners whose heights are above the ground, as a KML says with `relativeToGround`. `metres_per_unit` is that of the map, which tells the planes of polygons apart. When there is more
    /// to draw than [`MOST_IN_3D`], it says so.
    pub fn shapes_3d(
        &self,
        style: &VectorStyle,
        metres_per_unit: (f64, f64),
        ground: &mut GroundAt<'_>,
    ) -> Result<Shapes3d> {
        self.shapes_3d_within(
            style,
            metres_per_unit,
            &HeightsOver::default(),
            ground,
            MOST_IN_3D,
        )
    }

    /// As [`Self::shapes_3d`], with another limit than [`MOST_IN_3D`], and with the heights brought to those of the ground. The
    /// routes of a mission that follow the ground do so between their waypoints too, and are left out where it has no height.
    pub fn shapes_3d_within(
        &self,
        style: &VectorStyle,
        metres_per_unit: (f64, f64),
        over: &HeightsOver,
        ground: &mut GroundAt<'_>,
        most: usize,
    ) -> Result<Shapes3d> {
        let features = &**self.features();
        let origin = self.extent().map_or((0.0, 0.0), |area| area.centre());
        let raise = match &style.in_3d {
            In3d::Raised(raise) => Some(raise),
            In3d::OnGround | In3d::AtHeights => None,
        };
        let corner_heights = match style.in_3d {
            In3d::OnGround => Cow::Borrowed(&[][..]),
            _ => self.heights_in_3d(over, ground)?,
        };
        let followed = match style.in_3d {
            In3d::OnGround => HashMap::new(),
            _ => self.followed(metres_per_unit, over, ground)?,
        };
        let mut building = Building {
            placed: self,
            style,
            painter: style.colours.painter(features),
            origin,
            metres_per_unit,
            corner_heights: &corner_heights,
            followed,
            opaque: Vec::new(),
            see_through: Vec::new(),
            pieces: Vec::new(),
            points: Vec::new(),
            lifted: vec![false; features.len()],
            anchors: Vec::new(),
            heights: None,
            most,
        };
        if style.in_3d == In3d::OnGround {
            return Ok(building.finish());
        }
        // The ground under all raised polygons, asked for at once.
        let raised: Vec<(usize, f64)> = match raise {
            Some(raise) => (0..features.len())
                .filter(|&feature| self.can_raise(feature))
                .filter_map(|feature| Some((feature, raise_of(features, raise, feature)?)))
                .collect(),
            None => Vec::new(),
        };
        let mut places = Vec::new();
        for &(feature, _) in &raised {
            places.extend(
                (self.corners_of(feature))
                    .flat_map(|(_, first, end)| self.corners()[first..end].iter().copied()),
            );
        }
        let under = match places.is_empty() {
            true => Vec::new(),
            false => ground(&places)?,
        };
        if under.len() != places.len() {
            return Err(Error::new(
                "the heights of the ground were not given for every corner",
            ));
        }
        let mut under = under.into_iter();
        let mut raised = raised.into_iter().peekable();
        for feature in 0..features.len() {
            if let Some(&(next, raise)) = raised.peek()
                && next == feature
            {
                raised.next();
                let count: usize = self
                    .corners_of(feature)
                    .map(|(_, first, end)| end - first)
                    .sum();
                let base = (under.by_ref().take(count))
                    .flatten()
                    .filter(|height| height.is_finite())
                    .reduce(f64::min);
                if let Some(base) = base {
                    building.raise(feature, base, base + raise);
                    building.check()?;
                    continue;
                }
            }
            if self.has_heights(feature, &corner_heights) {
                building.at_heights(feature);
                building.check()?;
            }
        }
        Ok(building.finish())
    }

    /// The shapes of a feature with their rings: the kind of each, and where its corners begin and end.
    fn corners_of(&self, feature: usize) -> impl Iterator<Item = (ShapeKind, usize, usize)> + '_ {
        let features = &**self.features();
        let (first, end) = between(&features.ends, feature, |&end| end);
        (first..end).flat_map(move |shape| {
            let kind = features.shapes[shape].0;
            let (first, end) = between(&features.shapes, shape, |shape| shape.1);
            (first..end).map(move |ring| {
                let (first, end) = between(&features.rings, ring, |&end| end);
                (kind, first, end)
            })
        })
    }

    /// Whether all the corners of a feature lie on the map.
    fn is_whole(&self, feature: usize) -> bool {
        let corners = self.corners();
        (self.corners_of(feature))
            .all(|(_, first, end)| corners[first..end].iter().all(|&corner| is_a_place(corner)))
    }

    /// The height of each corner in 3D, NaN where one has none: those above the ground stand on it, and have none where it
    /// has none.
    fn heights_in_3d(
        &self,
        over: &HeightsOver,
        ground: &mut GroundAt<'_>,
    ) -> Result<Cow<'_, [f64]>> {
        let features = &**self.features();
        let heights = match over.changes_none() {
            true => Cow::Borrowed(features.corner_heights()),
            false => Cow::Owned(over.heights(features)?),
        };
        let above = features.corner_heights_above_ground();
        if above.is_empty() {
            return Ok(heights);
        }
        let corners = self.corners();
        let mut all = match heights.is_empty() {
            true => vec![f64::NAN; corners.len()],
            false => heights.into_owned(),
        };
        let standing: Vec<usize> = (0..above.len())
            .filter(|&corner| above[corner].is_finite() && is_a_place(corners[corner]))
            .collect();
        if standing.is_empty() {
            return Ok(Cow::Owned(all));
        }
        let places: Vec<(f64, f64)> = standing.iter().map(|&corner| corners[corner]).collect();
        let under = ground(&places)?;
        if under.len() != places.len() {
            return Err(Error::new(
                "the heights of the ground were not given for every corner",
            ));
        }
        for (corner, under) in standing.into_iter().zip(under) {
            let under = under.filter(|height| height.is_finite());
            all[corner] = under.map_or(f64::NAN, |under| under + over.above(above[corner]));
        }
        Ok(Cow::Owned(all))
    }

    /// The places between the waypoints of a mission's routes that follow the ground, with their heights, by the corner that
    /// each comes after. NaN where the ground has none. Other features go straight from corner to corner.
    fn followed(
        &self,
        (mx, my): (f64, f64),
        over: &HeightsOver,
        ground: &mut GroundAt<'_>,
    ) -> Result<Followed> {
        let features = &**self.features();
        let above = features.corner_heights_above_ground();
        if above.is_empty() || !features.is_mission() {
            return Ok(HashMap::new());
        }
        let corners = self.corners();
        let length = |corner: usize| {
            let (from, to) = (corners[corner], corners[corner + 1]);
            ((to.0 - from.0) * mx).hypot((to.1 - from.1) * my)
        };
        let pieces: Vec<usize> = (0..features.len())
            .flat_map(|feature| self.corners_of(feature))
            .filter(|(kind, _, _)| *kind == ShapeKind::Line)
            .flat_map(|(_, first, end)| first..end.saturating_sub(1))
            .filter(|&corner| {
                [corner, corner + 1]
                    .iter()
                    .all(|&it| above[it].is_finite() && is_a_place(corners[it]))
            })
            .collect();
        let whole: f64 = pieces.iter().map(|&corner| length(corner)).sum();
        let every = FOLLOWED_EVERY.max(whole / MOST_FOLLOWED);
        let mut places = Vec::new();
        let mut about = Vec::new();
        for corner in pieces {
            let count = (length(corner) / every).ceil().max(1.0) as usize;
            let (from, to) = (corners[corner], corners[corner + 1]);
            for step in 1..count {
                let part = step as f64 / count as f64;
                places.push((
                    from.0 + (to.0 - from.0) * part,
                    from.1 + (to.1 - from.1) * part,
                ));
                about.push((
                    corner,
                    above[corner] + (above[corner + 1] - above[corner]) * part,
                ));
            }
        }
        let mut followed = Followed::new();
        if places.is_empty() {
            return Ok(followed);
        }
        let under = ground(&places)?;
        if under.len() != places.len() {
            return Err(Error::new(
                "the heights of the ground were not given for every place",
            ));
        }
        for ((place, (corner, above)), under) in places.into_iter().zip(about).zip(under) {
            let height = under.map_or(f64::NAN, |under| under + over.above(above));
            followed.entry(corner).or_default().push((place, height));
        }
        Ok(followed)
    }

    /// Whether a feature has a place and a height at every corner, of `heights`. For a route of a mission some are enough, since
    /// drones turn beyond the area that they survey, where the ground often has no heights.
    fn has_heights(&self, feature: usize, heights: &[f64]) -> bool {
        let mut corners = self.corners_of(feature).peekable();
        if self.features().is_mission() && !heights.is_empty() && self.is_whole(feature) {
            return corners
                .any(|(_, first, end)| heights[first..end].iter().any(|it| it.is_finite()));
        }
        !heights.is_empty()
            && corners.peek().is_some()
            && self.is_whole(feature)
            && corners
                .all(|(_, first, end)| heights[first..end].iter().all(|height| height.is_finite()))
    }

    /// Whether a feature is all polygons that lie on the map.
    fn can_raise(&self, feature: usize) -> bool {
        let mut corners = self.corners_of(feature).peekable();
        corners.peek().is_some()
            && self.is_whole(feature)
            && corners.all(|(kind, _, _)| kind == ShapeKind::Polygon)
    }
}

/// How far a feature is raised: what the column holds, as a number or as text that is one, when it is more than 0.
fn raise_of(features: &Features, raise: &Raise, feature: usize) -> Option<f64> {
    let raise = match raise {
        Raise::By(height) => *height,
        Raise::Column(name) => {
            let column =
                (features.info().columns.iter()).position(|column| column.name == *name)?;
            match features.entry(feature, column)? {
                Entry::Whole(number) => number as f64,
                Entry::Number(number) => number,
                Entry::Text(text) => text.trim().parse().ok()?,
            }
        }
    };
    (raise > 0.0 && raise <= HIGHEST_RAISE).then_some(raise)
}

struct Building<'a> {
    placed: &'a PlacedFeatures,
    style: &'a VectorStyle,
    painter: crate::feature_colours::Painter<'a>,
    origin: (f64, f64),
    metres_per_unit: (f64, f64),
    /// Of each corner, as the 3D view has them.
    corner_heights: &'a [f64],
    /// As [`PlacedFeatures::followed`] gives them.
    followed: Followed,
    opaque: Vec<Corner3d>,
    see_through: Vec<Corner3d>,
    pieces: Vec<Piece3d>,
    points: Vec<Point3d>,
    lifted: Vec<bool>,
    anchors: Vec<Anchor3d>,
    heights: Option<(f64, f64)>,
    most: usize,
}

impl Building<'_> {
    fn at(&mut self, (x, y): (f64, f64), height: f64) -> [f32; 3] {
        let (low, high) = self.heights.get_or_insert((height, height));
        *low = low.min(height);
        *high = high.max(height);
        [
            (x - self.origin.0) as f32,
            (y - self.origin.1) as f32,
            height as f32,
        ]
    }

    fn paint(&self, feature: usize, kind: ShapeKind, pass: Pass) -> Option<Paint> {
        Paint::of(self.style, &self.painter, feature, kind, pass)
    }

    fn triangle(&mut self, corners: [[f32; 3]; 3], colour: [u8; 4]) {
        let all = match colour[3] {
            255 => &mut self.opaque,
            _ => &mut self.see_through,
        };
        all.extend(corners.map(|at| Corner3d { at, colour }));
    }

    /// The pieces between corners that follow each other, leaving out those of no length.
    fn line(&mut self, places: &[(f64, f64)], heights: &[f64], paint: Paint) {
        let colour = rgba(paint.colour, paint.alpha);
        for index in 1..places.len() {
            let (from, to) = (
                (places[index - 1], heights[index - 1]),
                (places[index], heights[index]),
            );
            if from != to {
                let piece = Piece3d {
                    from: self.at(from.0, from.1),
                    to: self.at(to.0, to.1),
                    colour,
                    width: paint.width,
                };
                self.pieces.push(piece);
            }
        }
    }

    /// A route of a mission, with its places between waypoints. Where one end of a piece has no height, there is none.
    fn route(&mut self, first: usize, end: usize, paint: Paint) {
        let (corners, heights) = (self.placed.corners(), self.corner_heights);
        let mut all = Vec::with_capacity(end - first);
        for corner in first..end {
            all.push((corners[corner], heights[corner]));
            all.extend(self.followed.remove(&corner).into_iter().flatten());
        }
        for part in all.split(|(_, height)| !height.is_finite()) {
            let (places, heights): (Vec<_>, Vec<_>) = part.iter().copied().unzip();
            self.line(&places, &heights, paint);
        }
    }

    fn at_heights(&mut self, feature: usize) {
        self.lifted[feature] = true;
        let placed = self.placed;
        let (corners, heights) = (placed.corners(), self.corner_heights);
        self.anchor(feature, |corner| heights[corner]);
        for (kind, rings) in placed.features().shapes_of(feature) {
            match kind {
                ShapeKind::Points => {
                    let Some(paint) = self.paint(feature, kind, Pass::Points) else {
                        continue;
                    };
                    for &(first, end) in &rings {
                        for corner in first..end {
                            let point = Point3d {
                                at: self.at(corners[corner], heights[corner]),
                                colour: rgba(paint.colour, paint.alpha),
                                size: self.style.size,
                            };
                            self.points.push(point);
                        }
                    }
                }
                ShapeKind::Line | ShapeKind::Polygon => {
                    if kind == ShapeKind::Polygon
                        && let Some(paint) = self.paint(feature, kind, Pass::Fill)
                    {
                        self.surface(&rings, rgba(paint.colour, paint.fill));
                    }
                    if let Some(paint) = self.paint(feature, kind, Pass::Lines) {
                        let is_route = placed.features().is_mission();
                        for &(first, end) in &rings {
                            match is_route {
                                true => self.route(first, end, paint),
                                false => {
                                    self.line(&corners[first..end], &heights[first..end], paint);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// A polygon with its corners at their heights, cut into triangles in its own plane, so that a wall has them too.
    fn surface(&mut self, rings: &[(usize, usize)], colour: [u8; 4]) {
        let placed = self.placed;
        let (corners, heights) = (placed.corners(), self.corner_heights);
        let Some(&(first, end)) = rings.first() else {
            return;
        };
        // From the first corner, in metres: the axis along which the plane faces most is left out.
        let (mx, my) = self.metres_per_unit;
        let start = (corners[first], heights[first]);
        let local = |corner: usize| {
            let ((x, y), z) = (corners[corner], heights[corner]);
            [(x - start.0.0) * mx, (y - start.0.1) * my, z - start.1]
        };
        let mut facing = [0.0_f64; 3];
        for corner in first..end {
            let (a, b) = (
                local(corner),
                local(if corner + 1 < end { corner + 1 } else { first }),
            );
            facing[0] += (a[1] - b[1]) * (a[2] + b[2]);
            facing[1] += (a[2] - b[2]) * (a[0] + b[0]);
            facing[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let most = (0..3).max_by(|&one, &other| facing[one].abs().total_cmp(&facing[other].abs()));
        let kept = match most {
            Some(0) => [1, 2],
            Some(1) => [0, 2],
            _ => [0, 1],
        };
        let flat: Vec<Vec<(f64, f64)>> = (rings.iter())
            .map(|&(first, end)| {
                (first..end)
                    .map(&local)
                    .map(|at| (at[kept[0]], at[kept[1]]))
                    .collect()
            })
            .collect();
        let flat: Vec<&[(f64, f64)]> = flat.iter().map(Vec::as_slice).collect();
        let Some(cut) = triangles(&flat) else {
            return;
        };
        let all: Vec<usize> = rings.iter().flat_map(|&(first, end)| first..end).collect();
        for triangle in cut {
            let corners = triangle.map(|index| {
                let corner = all[index as usize];
                self.at(corners[corner], heights[corner])
            });
            self.triangle(corners, colour);
        }
    }

    fn raise(&mut self, feature: usize, base: f64, top: f64) {
        self.lifted[feature] = true;
        self.anchor(feature, |_| top);
        let placed = self.placed;
        let corners = placed.corners();
        let fill = self.paint(feature, ShapeKind::Polygon, Pass::Fill);
        let outline = self.paint(feature, ShapeKind::Polygon, Pass::Lines);
        for (_, rings) in placed.features().shapes_of(feature) {
            if let Some(paint) = fill {
                let colour = rgba(paint.colour, paint.fill);
                let flat: Vec<&[(f64, f64)]> = rings
                    .iter()
                    .map(|&(first, end)| &corners[first..end])
                    .collect();
                let all: Vec<usize> = rings.iter().flat_map(|&(first, end)| first..end).collect();
                for triangle in triangles(&flat).unwrap_or_default() {
                    let roof = triangle.map(|index| self.at(corners[all[index as usize]], top));
                    self.triangle(roof, colour);
                }
                for &(first, end) in &rings {
                    for corner in first + 1..end {
                        let (from, to) = (corners[corner - 1], corners[corner]);
                        if from == to {
                            continue;
                        }
                        let [low_from, low_to] = [from, to].map(|place| self.at(place, base));
                        let [high_from, high_to] = [from, to].map(|place| self.at(place, top));
                        self.triangle([low_from, low_to, high_to], colour);
                        self.triangle([low_from, high_to, high_from], colour);
                    }
                }
            }
            if let Some(paint) = outline {
                for &(first, end) in &rings {
                    let tops = vec![top; end - first];
                    self.line(&corners[first..end], &tops, paint);
                }
            }
        }
    }

    fn size(&self) -> usize {
        self.opaque.len() + self.see_through.len() + self.pieces.len() + self.points.len()
    }

    fn check(&self) -> Result<()> {
        match self.size() > self.most {
            true => Err(Error::new(format!(
                "it has more corners than the 3D view takes of a layer, {}",
                self.most
            ))),
            false => Ok(()),
        }
    }

    fn finish(self) -> Shapes3d {
        let opaque = self.opaque.len();
        let mut triangles = self.opaque;
        triangles.extend(self.see_through);
        Shapes3d {
            origin: self.origin,
            triangles,
            opaque,
            pieces: self.pieces,
            points: self.points,
            shape: self.style.shape,
            lifted: self.lifted,
            anchors: self.anchors,
            heights: self.heights,
        }
    }

    /// The anchor of a feature, from the corners of its first shape at their heights: the first of a point, the middle one
    /// of a line, and the middle of all of an outline, without the corner that closes it.
    fn anchor(&mut self, feature: usize, height: impl Fn(usize) -> f64) {
        let placed = self.placed;
        let Some((kind, rings)) = placed.features().shapes_of(feature).next() else {
            return;
        };
        let Some(&(first, end)) = rings.first().filter(|ring| ring.1 > ring.0) else {
            return;
        };
        let corners = placed.corners();
        let taken = match kind {
            ShapeKind::Points => first..first + 1,
            ShapeKind::Line => {
                let middle = first + (end - first) / 2;
                // A route can have heights on a part of its way only.
                let nearest = (first..end)
                    .filter(|&corner| height(corner).is_finite())
                    .min_by_key(|corner| corner.abs_diff(middle));
                let middle = nearest.unwrap_or(middle);
                middle..middle + 1
            }
            ShapeKind::Polygon => first..(end - 1).max(first + 1),
        };
        let count = taken.len() as f64;
        let mut sum = [0.0; 3];
        for corner in taken {
            let (x, y) = corners[corner];
            for (total, value) in sum.iter_mut().zip([x, y, height(corner)]) {
                *total += value;
            }
        }
        let [x, y, z] = sum.map(|total| total / count);
        if [x, y, z].iter().all(|value| value.is_finite()) {
            let at = [
                (x - self.origin.0) as f32,
                (y - self.origin.1) as f32,
                z as f32,
            ];
            self.anchors.push(Anchor3d { feature, at, kind });
        }
    }
}

fn rgba([red, green, blue]: [u8; 3], alpha: f32) -> [u8; 4] {
    [
        red,
        green,
        blue,
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::crs::Crs;
    use crate::features::Shapes;

    fn placed(features: Features) -> PlacedFeatures {
        PlacedFeatures::new(Arc::new(features), None, None).unwrap()
    }

    fn style(in_3d: In3d) -> VectorStyle {
        VectorStyle {
            colour: [200, 10, 20],
            in_3d,
            ..VectorStyle::nth(0)
        }
    }

    fn square(west: f64, south: f64, side: f64) -> Vec<(f64, f64)> {
        vec![
            (west, south),
            (west + side, south),
            (west + side, south + side),
            (west, south + side),
        ]
    }

    fn polygon(ring: Vec<(f64, f64)>) -> Shapes {
        vec![(ShapeKind::Polygon, vec![ring])]
    }

    /// The place on the map and the height of a corner.
    fn on_map(shapes: &Shapes3d, at: [f32; 3]) -> (f64, f64, f64) {
        (
            shapes.origin.0 + f64::from(at[0]),
            shapes.origin.1 + f64::from(at[1]),
            f64::from(at[2]),
        )
    }

    /// Where the labels go: the feature, its place on the map and height, and its kind.
    fn anchors(shapes: &Shapes3d) -> Vec<(usize, (f64, f64, f64), ShapeKind)> {
        let anchors = shapes.anchors.iter();
        anchors
            .map(|anchor| (anchor.feature, on_map(shapes, anchor.at), anchor.kind))
            .collect()
    }

    fn no_ground(_: &[(f64, f64)]) -> Result<Vec<Option<f64>>> {
        panic!("the ground is not asked for")
    }

    /// The area of triangles seen from above, or from the south when `from_south`.
    fn area(shapes: &Shapes3d, from_south: bool) -> f64 {
        (shapes.triangles.chunks(3))
            .map(|corners| {
                let [a, b, c] = [0, 1, 2].map(|index| {
                    let at = corners[index].at.map(f64::from);
                    if from_south {
                        (at[0], at[2])
                    } else {
                        (at[0], at[1])
                    }
                });
                ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / 2.0
            })
            .sum()
    }

    #[test]
    fn features_with_a_height_at_every_corner_are_drawn_at_them_and_the_others_lie_on_the_ground() {
        let mut features = Features::from_shapes(
            None,
            &[
                vec![(ShapeKind::Points, vec![vec![(10.0, 20.0)]])],
                vec![(
                    ShapeKind::Line,
                    vec![vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]],
                )],
                polygon(square(20.0, 20.0, 10.0)),
                // A height at one corner, but not at the other.
                vec![(ShapeKind::Line, vec![vec![(0.0, 5.0), (5.0, 5.0)]])],
                vec![(ShapeKind::Points, vec![vec![(3.0, 3.0)]])],
            ],
        );
        features.set_heights_for_tests(|corner| match corner {
            0 => 100.0,
            1..4 => 100.0 + corner as f64,
            4..9 => 50.0,
            9 => 7.0,
            _ => f64::NAN,
        });
        let shapes = placed(features)
            .shapes_3d(&style(In3d::AtHeights), (1.0, 1.0), &mut no_ground)
            .unwrap();
        assert_eq!(shapes.lifted, [true, true, true, false, false]);
        assert_eq!(shapes.points.len(), 1);
        assert_eq!(on_map(&shapes, shapes.points[0].at), (10.0, 20.0, 100.0));
        assert_eq!(
            (shapes.points[0].size, shapes.points[0].colour),
            (6.0, [200, 10, 20, 255])
        );
        // Two pieces of the line, and four of the outline.
        assert_eq!(shapes.pieces.len(), 6);
        let first = shapes.pieces[0];
        assert_eq!(
            (on_map(&shapes, first.from), on_map(&shapes, first.to)),
            ((0.0, 0.0, 101.0), (10.0, 0.0, 102.0))
        );
        assert_eq!((first.colour, first.width), ([200, 10, 20, 255], 1.5));
        // The fill lets three quarters of what lies behind show through.
        assert_eq!((shapes.triangles.len(), shapes.opaque), (6, 0));
        assert!(
            shapes
                .triangles
                .iter()
                .all(|corner| corner.at[2] == 50.0 && corner.colour == [200, 10, 20, 64])
        );
        assert!((area(&shapes, false) - 100.0).abs() < 1e-3);
        assert_eq!(shapes.heights, Some((50.0, 103.0)));
        assert_eq!(shapes.size(), 13);
        // Labels go at the point, the middle corner of the line, and the middle of the polygon.
        assert_eq!(
            anchors(&shapes),
            [
                (0, (10.0, 20.0, 100.0), ShapeKind::Points),
                (1, (10.0, 0.0, 102.0), ShapeKind::Line),
                (2, (25.0, 25.0, 50.0), ShapeKind::Polygon)
            ]
        );

        // On the ground, nothing is.
        let mut features = Features::from_shapes(None, &[polygon(square(0.0, 0.0, 1.0))]);
        features.set_heights_for_tests(|_| 3.0);
        let shapes = placed(features)
            .shapes_3d(&style(In3d::OnGround), (1.0, 1.0), &mut no_ground)
            .unwrap();
        assert_eq!(
            (shapes.size(), shapes.heights, shapes.lifted),
            (0, None, vec![false])
        );
    }

    #[test]
    fn a_polygon_at_its_heights_is_cut_in_its_own_plane_so_that_a_wall_has_triangles_too() {
        // Standing up from the ground: from above it has no area.
        let mut features = Features::from_shapes(
            None,
            &[polygon(vec![
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 0.0),
                (0.0, 0.0),
            ])],
        );
        features.set_heights_for_tests(|corner| [0.0, 0.0, 5.0, 5.0, 0.0][corner]);
        let shapes = placed(features)
            .shapes_3d(&style(In3d::AtHeights), (1.0, 1.0), &mut no_ground)
            .unwrap();
        assert_eq!(shapes.triangles.len(), 6);
        assert!((area(&shapes, true) - 50.0).abs() < 1e-3);
        // Nearly level, in degrees: a hundredth of a metre up is steep in degrees, but not in metres. Seen from the side,
        // which it would be cut from in degrees, its corners go back and forth.
        let star: Vec<(f64, f64)> = (0..16)
            .map(|index| {
                let angle = f64::from(index) * std::f64::consts::PI / 8.0;
                let radius = if index % 2 == 0 { 1e-3 } else { 0.4e-3 };
                (13.0 + radius * angle.cos(), 52.0 + radius * angle.sin())
            })
            .collect();
        let mut features = Features::from_shapes(None, &[polygon(star)]);
        // A hundredth of a metre higher in the east, and the points five hundredths higher than the corners between.
        features.set_heights_for_tests(|corner| {
            let east = (f64::from(corner as u32 % 16) * std::f64::consts::PI / 8.0).cos();
            100.0 + 0.01 * east + if corner % 2 == 0 { 0.05 } else { -0.05 }
        });
        let shapes = placed(features)
            .shapes_3d(
                &style(In3d::AtHeights),
                (68_000.0, 111_000.0),
                &mut no_ground,
            )
            .unwrap();
        assert_eq!(shapes.triangles.len(), 14 * 3);
        let star = 8.0 * 1e-3 * 0.4e-3 * (std::f64::consts::PI / 8.0).sin();
        assert!(
            (area(&shapes, false) - star).abs() < 1e-11,
            "{}",
            area(&shapes, false)
        );
        // One that crosses itself is drawn as far as it can be.
        let mut features = Features::from_shapes(
            None,
            &[polygon(vec![
                (0.0, 0.0),
                (4.0, 4.0),
                (4.0, 0.0),
                (0.0, 4.0),
            ])],
        );
        features.set_heights_for_tests(|_| 1.0);
        let shapes = placed(features)
            .shapes_3d(&style(In3d::AtHeights), (1.0, 1.0), &mut no_ground)
            .unwrap();
        assert_eq!((shapes.lifted, shapes.pieces.len()), (vec![true], 4));
    }

    #[test]
    fn raised_polygons_stand_on_the_lowest_ground_under_their_corners_with_walls_and_a_roof() {
        let mut features = Features::from_shapes(
            None,
            &[
                polygon(square(0.0, 0.0, 10.0)),
                polygon(square(100.0, 0.0, 10.0)),
                // Where there is no ground.
                polygon(square(200.0, 0.0, 10.0)),
                vec![(ShapeKind::Points, vec![vec![(5.0, 5.0)]])],
            ],
        );
        features.set_columns_for_tests(&[
            (Some("x"), None, Some(20.0)),
            (Some(" 12.5 "), None, None),
            (None, None, Some(5.0)),
            (None, None, Some(9.0)),
        ]);
        features.set_heights_for_tests(|corner| if corner == 15 { 33.0 } else { f64::NAN });
        let placed = placed(features);
        let asked = std::cell::RefCell::new(Vec::new());
        let mut ground = |places: &[(f64, f64)]| -> Result<Vec<Option<f64>>> {
            asked.borrow_mut().push(places.len());
            Ok(places
                .iter()
                .map(|&(x, _)| (x < 150.0).then_some(100.0 + x))
                .collect())
        };
        let raised = |column: &str| VectorStyle {
            fill: 1.0,
            ..style(In3d::Raised(Raise::Column(column.into())))
        };
        let shapes = placed
            .shapes_3d(&raised("size"), (1.0, 1.0), &mut ground)
            .unwrap();
        // The second has nothing in the column, the third no ground; the point is at its height.
        assert_eq!(shapes.lifted, [true, false, false, true]);
        assert_eq!(*asked.borrow(), [10]);
        // Two triangles of the roof, two of each wall, none see-through.
        assert_eq!((shapes.triangles.len(), shapes.opaque), (30, 30));
        let at = |height: f32| {
            shapes
                .triangles
                .iter()
                .filter(|corner| corner.at[2] == height)
                .count()
        };
        assert_eq!((at(120.0), at(100.0)), (18, 12));
        assert!((area(&shapes, false) - 100.0).abs() < 1e-3);
        assert_eq!(shapes.pieces.len(), 4);
        assert!(
            shapes
                .pieces
                .iter()
                .all(|piece| piece.from[2] == 120.0 && piece.to[2] == 120.0)
        );
        assert_eq!(on_map(&shapes, shapes.points[0].at), (5.0, 5.0, 33.0));
        assert_eq!(shapes.heights, Some((33.0, 120.0)));
        // The label of a raised polygon is on its roof.
        assert_eq!(
            anchors(&shapes),
            [
                (0, (5.0, 5.0, 120.0), ShapeKind::Polygon),
                (3, (5.0, 5.0, 33.0), ShapeKind::Points)
            ]
        );
        // Text that is a number raises too, by a height of its own.
        let shapes = placed
            .shapes_3d(&raised("name"), (1.0, 1.0), &mut ground)
            .unwrap();
        assert_eq!(shapes.lifted, [false, true, false, true]);
        assert!(
            shapes
                .triangles
                .iter()
                .all(|corner| [200.0, 212.5].contains(&corner.at[2]))
        );
        // A column that is not there raises nothing, and so does a height of 0.
        for in_3d in [
            In3d::Raised(Raise::Column("depth".into())),
            In3d::Raised(Raise::By(0.0)),
        ] {
            let shapes = placed
                .shapes_3d(&style(in_3d), (1.0, 1.0), &mut no_ground)
                .unwrap();
            assert_eq!(shapes.lifted, [false, false, false, true]);
        }
        let shapes = placed
            .shapes_3d(
                &style(In3d::Raised(Raise::By(4.0))),
                (1.0, 1.0),
                &mut ground,
            )
            .unwrap();
        assert_eq!(shapes.lifted, [true, true, false, true]);
    }

    #[test]
    fn features_in_another_coordinate_system_are_drawn_where_the_map_has_them() {
        let degrees = Crs::from_epsg(4326).unwrap();
        let mut features = Features::from_shapes(
            Some(degrees),
            &[vec![(ShapeKind::Points, vec![vec![(13.4, 52.5)]])]],
        );
        features.set_heights_for_tests(|_| 34.0);
        let map = Crs::from_epsg(32633).unwrap();
        let placed = PlacedFeatures::new(Arc::new(features), None, Some(&map)).unwrap();
        let (_, corners) = placed.rings(0).next().unwrap();
        let expected = corners[0];
        assert!(expected.0 > 300_000.0, "{expected:?}");
        let shapes = placed
            .shapes_3d(&style(In3d::AtHeights), (1.0, 1.0), &mut no_ground)
            .unwrap();
        let (x, y, height) = on_map(&shapes, shapes.points[0].at);
        assert!(
            (x - expected.0).abs() < 0.01 && (y - expected.1).abs() < 0.01,
            "{x} {y}"
        );
        assert_eq!(height, 34.0);
    }

    #[test]
    fn more_than_the_3d_view_takes_says_so() {
        let line: Vec<(f64, f64)> = (0..20).map(|index| (f64::from(index), 0.0)).collect();
        let mut features = Features::from_shapes(None, &[vec![(ShapeKind::Line, vec![line])]]);
        features.set_heights_for_tests(|_| 1.0);
        let placed = placed(features);
        let said = (placed.shapes_3d_within(
            &style(In3d::AtHeights),
            (1.0, 1.0),
            &HeightsOver::default(),
            &mut no_ground,
            10,
        ))
        .unwrap_err()
        .to_string();
        assert!(
            said.contains("more corners than the 3D view takes of a layer, 10"),
            "{said}"
        );
        assert!(
            placed
                .shapes_3d_within(
                    &style(In3d::AtHeights),
                    (1.0, 1.0),
                    &HeightsOver::default(),
                    &mut no_ground,
                    19
                )
                .is_ok()
        );
    }
}
