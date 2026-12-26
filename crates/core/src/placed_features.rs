//! Points, lines and polygons on a map, drawn into tiles as rasters are.

use std::sync::Arc;

use crate::crs::{Conversion, Crs};
use crate::error::{Error, Result};
use crate::feature_colours::{ColourBy, Painter};
use crate::features::{Features, ShapeKind, between, is_a_place};
use crate::features_3d::In3d;
use crate::ink::Ink;
use crate::labels::Label;
use crate::picture::Picture;
use crate::placed::{Area, MAX_DRAWING};

/// How a layer of features looks. Sizes are in pixels of what is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorStyle {
    /// Of all features, or of those that `colours` says nothing about.
    pub colour: [u8; 3],
    /// Of lines and outlines.
    pub width: f32,
    /// Across a point.
    pub size: f32,
    /// How much of what lies below a fill hides, from 0 to 1.
    pub fill: f32,
    pub shape: PointShape,
    /// What the colour of each feature follows from.
    pub colours: ColourBy,
    /// What is written at each feature. [`PlacedFeatures::draw`] leaves it out: labels are placed for a whole picture,
    /// with [`PlacedFeatures::labels`].
    pub label: Option<Label>,
    /// How many pixels of the picture stand for a pixel that a file names, as a KML does for the width of its lines: as
    /// many as stand for one of `width`. It belongs to the picture, so style files do not keep it.
    pub look_scale: f32,
    /// Where the 3D view draws the features.
    pub in_3d: In3d,
}

/// What a point is drawn as. Each is as wide and as high as the size of points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PointShape {
    #[default]
    Circle,
    Square,
    Triangle,
    Diamond,
    Cross,
}

impl PointShape {
    pub const ALL: [PointShape; 5] = [
        PointShape::Circle,
        PointShape::Square,
        PointShape::Triangle,
        PointShape::Diamond,
        PointShape::Cross,
    ];

    /// As files name it.
    pub fn name(self) -> &'static str {
        match self {
            PointShape::Circle => "circle",
            PointShape::Square => "square",
            PointShape::Triangle => "triangle",
            PointShape::Diamond => "diamond",
            PointShape::Cross => "cross",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shape| shape.name() == name)
    }
}

/// Colours that are told apart easily, also by most of those who see colours differently, and on photos and heights alike.
const COLOURS: [[u8; 3]; 6] = [
    [230, 25, 75],
    [0, 130, 200],
    [255, 225, 25],
    [245, 130, 48],
    [145, 30, 180],
    [60, 180, 75],
];

impl VectorStyle {
    /// The style a layer gets when it is added: each in another colour, from the first counted from 0.
    pub fn nth(index: usize) -> Self {
        VectorStyle {
            colour: COLOURS[index % COLOURS.len()],
            width: 1.5,
            size: 6.0,
            fill: 0.25,
            shape: PointShape::Circle,
            colours: ColourBy::One,
            label: None,
            look_scale: 1.0,
            in_3d: In3d::AtHeights,
        }
    }

    /// As [`VectorStyle::nth`], for a layer of this file: a KML or KMZ starts as its file says each feature looks, since it
    /// can give its places styles. Its places without one have the colour of the layer, so the file need not be read first.
    pub fn nth_for(index: usize, file: &std::path::Path) -> Self {
        use crate::features::Markup;
        let colours = match Markup::of(file) {
            Some(Markup::Kml | Markup::Kmz) => ColourBy::File,
            _ => ColourBy::One,
        };
        VectorStyle {
            colours,
            ..Self::nth(index)
        }
    }

    /// The same in a picture whose points are `pixels_per_point` pixels: its widths, sizes and labels made as many times
    /// larger.
    pub fn in_pixels(self, pixels_per_point: f32) -> VectorStyle {
        let label = self.label.map(|label| crate::labels::Label {
            size: label.size * pixels_per_point,
            ..label
        });
        VectorStyle {
            width: self.width * pixels_per_point,
            size: self.size * pixels_per_point,
            label,
            look_scale: self.look_scale * pixels_per_point,
            ..self
        }
    }

    /// How far a line or a point reaches beyond its place, in pixels: half its width, or as far as the corner of a square.
    pub fn reach(&self) -> f64 {
        let corner = match self.shape {
            PointShape::Square => std::f64::consts::SQRT_2,
            _ => 1.0,
        };
        f64::from(self.width.max(0.0) / 2.0).max(f64::from(self.size.max(0.0)) / 2.0 * corner)
    }

    /// The widest line and the largest point, in pixels.
    pub const WIDEST: f32 = 100.0;

    /// Whether it can be drawn, and kept in a project: sizes from 0 to [`Self::WIDEST`] and a fill from 0 to 1. Numbers
    /// that are none do not pass.
    pub fn is_possible(&self) -> bool {
        (0.0..=Self::WIDEST).contains(&self.width)
            && (0.0..=Self::WIDEST).contains(&self.size)
            && (0.0..=1.0).contains(&self.fill)
            && self.colours.is_possible()
            && self.label.as_ref().is_none_or(Label::is_possible)
            && self.in_3d.is_possible()
    }

    /// A colour written as `#rrggbb`.
    pub fn colour_from(text: &str) -> Option<[u8; 3]> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        let part = |index: usize| u8::from_str_radix(&digits[index * 2..index * 2 + 2], 16).ok();
        Some([part(0)?, part(1)?, part(2)?])
    }

    /// Its colour as `#rrggbb`.
    pub fn colour_text(&self) -> String {
        let [red, green, blue] = self.colour;
        format!("#{red:02x}{green:02x}{blue:02x}")
    }
}

/// Of each box, as many below it.
const NODE: usize = 16;

/// Rings with more corners than this are cut into runs, so that a tile reads only the runs that lie in it.
const LONG: usize = 256;

/// Corners in a run, with the last one also the first of the next run.
const RUN: usize = 16;

/// Smaller than this, in pixels, a run of corners is drawn as one straight piece.
const TINY: f64 = 0.5;

/// Features placed on a map, which may have another coordinate system than their file.
pub struct PlacedFeatures {
    features: Arc<Features>,
    /// The corners in the coordinates of the map. `None` when they are those of the file.
    corners: Option<Vec<(f64, f64)>>,
    /// The shapes that can be shown, by where they lie.
    shapes: Boxes,
    /// The shapes in the order of `shapes`.
    order: Vec<u32>,
    /// For each long ring, in order, the boxes around runs of its corners.
    chains: Vec<(u32, Boxes)>,
    extent: Option<Area>,
    missing: usize,
}

/// How far from a place something may lie to be found there, in the units of the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    pub points: f64,
    /// Lines, and the outlines of polygons.
    pub lines: f64,
}

impl Reach {
    /// As far for everything.
    pub fn all(reach: f64) -> Self {
        Reach {
            points: reach,
            lines: reach,
        }
    }
}

/// The features at a place, as [`PlacedFeatures::find`] gives them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Found {
    /// Counted from 0, as in the file. The one on top first.
    pub features: Vec<usize>,
    /// How many more lie there than were asked for.
    pub more: usize,
}

/// A place on a feature, as [`PlacedFeatures::nearest`] finds it: a corner, or a place on the edge after a corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnFeature {
    /// Counted from 0, as in the file.
    pub feature: usize,
    /// The shape, ring and corner, counted in the feature as [`Features::shape_corners`] gives them. On an edge, the corner
    /// it starts from.
    pub shape: usize,
    pub ring: usize,
    pub corner: usize,
    /// On an edge, how far along it, from 0 at its corner to 1 at the next. `None` at a corner.
    pub along: Option<f64>,
    /// Where it lies on the map.
    pub place: (f64, f64),
    /// How far from the place asked about, in the units of the map.
    pub distance: f64,
}

/// Boxes in levels, each of which holds up to [`NODE`] of the level below. The first level holds the boxes it was made of.
struct Boxes {
    levels: Vec<Vec<Area>>,
}

impl Boxes {
    fn new(boxes: Vec<Area>) -> Self {
        let mut levels = vec![boxes];
        while let Some(last) = levels.last()
            && last.len() > NODE
        {
            let above = (last.chunks(NODE))
                .map(|boxes| {
                    boxes
                        .iter()
                        .copied()
                        .reduce(|all, it| all.with(&it))
                        .unwrap()
                })
                .collect();
            levels.push(above);
        }
        Boxes { levels }
    }

    /// Calls `enter` from the top level down with each box, its level and its place in that level. Where it answers yes, it goes
    /// on with the boxes below.
    fn visit(&self, enter: &mut impl FnMut(usize, usize, &Area) -> bool) {
        let top = self.levels.len() - 1;
        for index in 0..self.levels[top].len() {
            self.enter(top, index, enter);
        }
    }

    fn enter(
        &self,
        level: usize,
        index: usize,
        enter: &mut impl FnMut(usize, usize, &Area) -> bool,
    ) {
        if enter(level, index, &self.levels[level][index]) && level > 0 {
            let below = self.levels[level - 1].len();
            for child in index * NODE..((index + 1) * NODE).min(below) {
                self.enter(level - 1, child, enter);
            }
        }
    }
}

fn overlaps(one: &Area, other: &Area) -> bool {
    one.west <= other.east
        && other.west <= one.east
        && one.south <= other.north
        && other.south <= one.north
}

/// How many points are converted at once, so that the copies made for it stay small.
const CONVERTED_AT_ONCE: usize = 65_536;

impl PlacedFeatures {
    /// Places features on a map. Those of a file that names no coordinate system are taken to be in the `assumed` one. Without
    /// a system on either side, they lie at the coordinates of their file.
    pub fn new(features: Arc<Features>, assumed: Option<&Crs>, map: Option<&Crs>) -> Result<Self> {
        let own = features.info().crs.as_ref().or(assumed);
        let conversion = match (own, map) {
            (Some(own), Some(map)) => Conversion::between(own, map)?,
            _ => None,
        };
        let corners = conversion.map(|conversion| {
            let mut all = features.corners.to_vec();
            for part in all.chunks_mut(CONVERTED_AT_ONCE) {
                conversion.convert(part);
            }
            all
        });
        let on_map = corners.as_deref().unwrap_or(&features.corners[..]);

        let mut boxes = Vec::new();
        let mut order = Vec::new();
        let mut chains = Vec::new();
        let mut missing = 0;
        for feature in 0..features.ends.len() {
            let (first, end) = between(&features.ends, feature, |&end| end);
            let mut is_missing = false;
            for shape in first..end {
                let (first, end) = between(&features.shapes, shape, |shape| shape.1);
                let rings = || (first..end).map(|ring| between(&features.rings, ring, |&end| end));
                let corners = rings().flat_map(|(first, end)| &on_map[first..end]);
                let is_whole = corners.clone().all(|&point| is_a_place(point));
                let around = Area::around(corners.copied());
                let (true, Some(around)) = (is_whole, around) else {
                    is_missing = true;
                    continue;
                };
                boxes.push(around);
                order.push(shape as u32);
                for (ring, (first, end)) in (first..end).zip(rings()) {
                    if end - first > LONG {
                        chains.push((ring as u32, Boxes::new(runs(&on_map[first..end]))));
                    }
                }
            }
            missing += usize::from(is_missing);
        }
        let extent = boxes.iter().copied().reduce(|all, it| all.with(&it));
        let (boxes, order) = sorted_by_place(boxes, order);
        Ok(PlacedFeatures {
            features,
            corners,
            shapes: Boxes::new(boxes),
            order,
            chains,
            extent,
            missing,
        })
    }

    pub fn features(&self) -> &Arc<Features> {
        &self.features
    }

    /// The part of the map that holds the features. `None` when there is nothing to show.
    pub fn extent(&self) -> Option<Area> {
        self.extent
    }

    /// How many features have a part that the coordinate system of the map cannot show. The rest of them is drawn all the same.
    pub fn missing(&self) -> usize {
        self.missing
    }

    pub(crate) fn corners(&self) -> &[(f64, f64)] {
        self.corners.as_deref().unwrap_or(&self.features.corners)
    }

    /// The shapes that can be shown and whose boxes reach into an area, lower numbers first, so that a picture does not
    /// depend on how the shapes were sorted.
    pub(crate) fn found(&self, reach: &Area) -> Vec<usize> {
        let mut found = Vec::new();
        self.shapes.visit(&mut |level, index, around| {
            let is_in = overlaps(around, reach);
            if is_in && level == 0 {
                found.push(self.order[index] as usize);
            }
            is_in
        });
        found.sort_unstable();
        found
    }

    /// The rings of a shape as they lie on the map.
    pub(crate) fn rings_of(&self, shape: usize) -> impl Iterator<Item = &[(f64, f64)]> + Clone {
        let features = &*self.features;
        let (first, end) = between(&features.shapes, shape, |shape| shape.1);
        (first..end).map(move |ring| {
            let (first, end) = between(&features.rings, ring, |&end| end);
            &self.corners()[first..end]
        })
    }

    /// The features at a place on the map: those with a point or a line within `reach` of it, and those with a polygon
    /// around it. The one that is drawn on top comes first, and at most `most` are named.
    pub fn find(&self, at: (f64, f64), reach: Reach, most: usize) -> Found {
        let reach = Reach {
            points: reach.points.max(0.0),
            lines: reach.lines.max(0.0),
        };
        let widest = reach.points.max(reach.lines);
        let near = Area {
            west: at.0 - widest,
            south: at.1 - widest,
            east: at.0 + widest,
            north: at.1 + widest,
        };
        let mut shapes = Vec::new();
        if is_a_place(at) && widest.is_finite() {
            self.shapes.visit(&mut |level, index, around| {
                let is_in = overlaps(around, &near);
                if is_in && level == 0 {
                    shapes.push(self.order[index] as usize);
                }
                is_in
            });
        }
        let features = &*self.features;
        // As they are drawn: points over lines and outlines over fills, and later ones over earlier ones.
        let hit = |&shape: &usize| Some((self.touches(shape, at, reach)?, shape));
        let mut hits: Vec<(u8, usize)> = shapes.iter().filter_map(hit).collect();
        hits.sort_unstable_by_key(|&hit| std::cmp::Reverse(hit));
        let (mut found, mut more) = (Vec::new(), 0);
        let mut seen = std::collections::HashSet::new();
        for (_, shape) in hits {
            let feature = features.ends.partition_point(|&end| end as usize <= shape);
            if !seen.insert(feature) {
                continue;
            }
            match found.len() < most {
                true => found.push(feature),
                false => more += 1,
            }
        }
        Found {
            features: found,
            more,
        }
    }

    /// The features with a part inside an outline drawn on the map, or crossing it, as a rectangle or a polygon drawn over them
    /// picks them. In their order in the file. An outline of fewer than three corners, or one with a corner that is no place,
    /// picks nothing.
    pub fn touching(&self, outline: &[(f64, f64)]) -> Vec<usize> {
        let is_whole = outline.iter().all(|&corner| is_a_place(corner));
        let (true, Some(around)) = (is_whole, Area::around(outline.iter().copied())) else {
            return Vec::new();
        };
        let mut outline = outline.to_vec();
        if outline.first() != outline.last() {
            outline.push(outline[0]);
        }
        if outline.len() < 4 {
            return Vec::new();
        }
        let features = &*self.features;
        // The shapes come in their order, so a feature's come together.
        let mut picked: Vec<usize> = (self.found(&around).into_iter())
            .filter(|&shape| self.meets(shape, &outline))
            .map(|shape| features.ends.partition_point(|&end| end as usize <= shape))
            .collect();
        picked.dedup();
        picked
    }

    /// Whether a shape has a part inside a closed outline, crosses it, or holds it.
    fn meets(&self, shape: usize, outline: &[(f64, f64)]) -> bool {
        let kind = self.features.shapes[shape].0;
        for ring in self.rings_of(shape) {
            if ring.iter().any(|&corner| is_inside(outline, corner)) {
                return true;
            }
            let crosses = |pair: &[(f64, f64)]| {
                (outline.windows(2))
                    .any(|side| segments_meet((pair[0], pair[1]), (side[0], side[1])))
            };
            if kind != ShapeKind::Points && ring.windows(2).any(crosses) {
                return true;
            }
        }
        kind == ShapeKind::Polygon && self.touches(shape, outline[0], Reach::all(0.0)) == Some(0)
    }

    /// Whether a shape lies at a place, and in which of the passes of [`Self::draw`] what lies there is drawn: 0 for
    /// the inside of a polygon, 1 for a line or an outline, 2 for a point.
    fn touches(&self, shape: usize, at: (f64, f64), reach: Reach) -> Option<u8> {
        let features = &*self.features;
        let kind = features.shapes[shape].0;
        let (first, end) = between(&features.shapes, shape, |shape| shape.1);
        let far = |point: (f64, f64)| (point.0 - at.0).hypot(point.1 - at.1);
        let mut is_inside = false;
        for ring in first..end {
            let (first, end) = between(&features.rings, ring, |&end| end);
            let corners = &self.corners()[first..end];
            if kind == ShapeKind::Points {
                if corners.iter().any(|&point| far(point) <= reach.points) {
                    return Some(2);
                }
                continue;
            }
            if let [alone] = corners {
                if far(*alone) <= reach.lines {
                    return Some(1);
                }
                continue;
            }
            for pair in corners.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                // How far along the piece the nearest place of it lies.
                let (along, up) = (to.0 - from.0, to.1 - from.1);
                let length = along * along + up * up;
                let part = match length > 0.0 {
                    true => {
                        (((at.0 - from.0) * along + (at.1 - from.1) * up) / length).clamp(0.0, 1.0)
                    }
                    false => 0.0,
                };
                if far((from.0 + part * along, from.1 + part * up)) <= reach.lines {
                    return Some(1);
                }
                // A line from the place to the east crosses the outline once more for each time it enters or leaves.
                if (from.1 > at.1) != (to.1 > at.1) && at.0 < from.0 + (at.1 - from.1) / up * along
                {
                    is_inside = !is_inside;
                }
            }
        }
        (kind == ShapeKind::Polygon && is_inside).then_some(0)
    }

    /// The parts of a feature as they lie on the map: its points, its lines, and the outlines and holes of its polygons.
    /// A shape that the map cannot show whole is left out, as it is when the map is drawn.
    pub fn rings(&self, feature: usize) -> impl Iterator<Item = (ShapeKind, &[(f64, f64)])> {
        let features = &*self.features;
        let (first, end) = match feature < features.ends.len() {
            true => between(&features.ends, feature, |&end| end),
            false => (0, 0),
        };
        (first..end).flat_map(move |shape| {
            let kind = features.shapes[shape].0;
            let (first, end) = between(&features.shapes, shape, |shape| shape.1);
            let corners = move |ring: usize| {
                let (first, end) = between(&features.rings, ring, |&end| end);
                &self.corners()[first..end]
            };
            let is_whole = (first..end).all(|ring| corners(ring).iter().all(|&it| is_a_place(it)));
            (first..end)
                .filter(move |_| is_whole)
                .map(move |ring| (kind, corners(ring)))
        })
    }

    /// A ring of a feature as it lies on the map, by its shape and ring as [`OnFeature`] counts them.
    pub fn ring(&self, feature: usize, shape: usize, ring: usize) -> Option<&[(f64, f64)]> {
        let features = &*self.features;
        if feature >= features.ends.len() {
            return None;
        }
        let (first, end) = between(&features.ends, feature, |&end| end);
        if shape >= end - first {
            return None;
        }
        self.rings_of(first + shape).nth(ring)
    }

    /// The corner nearest to a place on the map within `reach`, or else, with `edges`, the nearest place on an edge, of the
    /// features that `keep` says yes to (by feature, shape, ring and corner, as [`OnFeature`] counts them). A shape that the
    /// map cannot show whole is left out.
    pub fn nearest(
        &self,
        at: (f64, f64),
        reach: f64,
        edges: bool,
        keep: impl Fn(usize, usize, usize, usize) -> bool,
    ) -> Option<OnFeature> {
        if !is_a_place(at) || !reach.is_finite() || reach < 0.0 {
            return None;
        }
        let near = Area {
            west: at.0 - reach,
            south: at.1 - reach,
            east: at.0 + reach,
            north: at.1 + reach,
        };
        let features = &*self.features;
        let far = |point: (f64, f64)| (point.0 - at.0).hypot(point.1 - at.1);
        let (mut corner, mut edge): (Option<OnFeature>, Option<OnFeature>) = (None, None);
        let closer = |best: &Option<OnFeature>, distance: f64| {
            distance <= reach && best.is_none_or(|best| distance < best.distance)
        };
        for shape in self.found(&near) {
            let feature = features.ends.partition_point(|&end| end as usize <= shape);
            let first_shape = between(&features.ends, feature, |&end| end).0;
            let kind = features.shapes[shape].0;
            for (ring, corners) in self.rings_of(shape).enumerate() {
                let on = |corner: usize, along: Option<f64>, place: (f64, f64)| OnFeature {
                    feature,
                    shape: shape - first_shape,
                    ring,
                    corner,
                    along,
                    place,
                    distance: far(place),
                };
                for (index, &place) in corners.iter().enumerate() {
                    let distance = far(place);
                    if closer(&corner, distance) && keep(feature, shape - first_shape, ring, index)
                    {
                        corner = Some(on(index, None, place));
                    }
                }
                if !edges || kind == ShapeKind::Points || corner.is_some() {
                    continue;
                }
                for (index, pair) in corners.windows(2).enumerate() {
                    let (from, to) = (pair[0], pair[1]);
                    let (along, up) = (to.0 - from.0, to.1 - from.1);
                    let length = along * along + up * up;
                    if length <= 0.0 {
                        continue;
                    }
                    let part =
                        (((at.0 - from.0) * along + (at.1 - from.1) * up) / length).clamp(0.0, 1.0);
                    let place = (from.0 + part * along, from.1 + part * up);
                    let keeps = keep(feature, shape - first_shape, ring, index)
                        && keep(feature, shape - first_shape, ring, index + 1);
                    if closer(&edge, far(place)) && keeps {
                        edge = Some(on(index, Some(part), place));
                    }
                }
            }
        }
        corner.or(edge)
    }

    /// Draws part of the map in `width` by `height` pixels. Where there is nothing, the picture is see-through.
    pub fn draw(
        &self,
        style: &VectorStyle,
        area: Area,
        width: usize,
        height: usize,
    ) -> Result<Picture> {
        self.draw_leaving_out(style, area, width, height, &[])
    }

    /// As [`Self::draw`], without the features that `left_out` says yes to, by their number: those that the 3D view
    /// draws at their heights. Those past its end are drawn.
    pub fn draw_leaving_out(
        &self,
        style: &VectorStyle,
        area: Area,
        width: usize,
        height: usize,
        left_out: &[bool],
    ) -> Result<Picture> {
        let pixels = width
            .checked_mul(height)
            .filter(|&pixels| pixels > 0 && pixels <= MAX_DRAWING);
        if pixels.is_none() || !(area.width() > 0.0 && area.height() > 0.0) {
            return Err(Error::new(format!(
                "cannot draw {width} x {height} pixels at once"
            )));
        }
        let mut picture = Picture {
            width,
            height,
            rgba: vec![0; width * height * 4],
        };
        let features = &*self.features;
        let painter = style.colours.painter(features);
        let widest = f64::from(painter.widest() * style.look_scale) / 2.0;
        let tile = Tile::new(area, width, height, style.reach().max(widest) + 1.5);
        let reach = tile.reach();
        let mut found = self.found(&reach);
        if left_out.contains(&true) {
            found.retain(|&shape| {
                let feature = features.ends.partition_point(|&end| end as usize <= shape);
                !left_out.get(feature).copied().unwrap_or(false)
            });
        }

        let mut ink = Ink::new(width, height);
        let kind = |shape: usize| features.shapes[shape].0;
        let rings = |shape: usize| {
            let (first, end) = between(&features.shapes, shape, |shape| shape.1);
            first..end
        };
        // In one colour, all shapes of a pass are laid over the picture together, so that they do not darken each other
        // where they meet. With a colour for each feature, each feature is laid on its own: whether two of them are
        // laid together must not depend on what else a tile holds, or tiles would differ where they meet.
        let plain = Paint::plain(style);
        let paint = |shape: usize, pass: Pass| {
            let feature = features.ends.partition_point(|&end| end as usize <= shape);
            Paint::of(style, &painter, feature, kind(shape), pass)
        };
        // What the ink holds is drawn in, and of which feature in which pass.
        let last = std::cell::Cell::new((plain, usize::MAX));
        // Lays the ink of the feature before over the picture when a shape of another one comes, and says how to draw the shape.
        let inked = |ink: &mut Ink, rgba: &mut [u8], shape: usize, pass: Pass| {
            if painter.is_plain() {
                return Some(plain);
            }
            let feature = features.ends.partition_point(|&end| end as usize <= shape);
            let key = feature * 3 + pass as usize;
            let (before, was) = last.get();
            let now = paint(shape, pass);
            if key != was {
                ink.print_faded(rgba, before.colour, before.alpha);
                last.set((now.unwrap_or(plain), key));
            }
            now
        };
        // Between passes, all that was drawn is laid over the picture.
        let flush = |ink: &mut Ink, rgba: &mut [u8]| {
            let (before, _) = last.get();
            ink.print_faded(rgba, before.colour, before.alpha);
            last.set((plain, usize::MAX));
        };
        for &shape in found
            .iter()
            .filter(|&&shape| kind(shape) == ShapeKind::Polygon)
        {
            let Some(paint) = inked(&mut ink, &mut picture.rgba, shape, Pass::Fill) else {
                continue;
            };
            for ring in rings(shape) {
                self.pieces(ring, &tile, &reach, true, &mut |from, to| {
                    tile.side(&mut ink, from, to);
                });
            }
            ink.fill(paint.fill);
        }
        // The lines lie over all fills.
        flush(&mut ink, &mut picture.rgba);

        for &shape in found
            .iter()
            .filter(|&&shape| kind(shape) != ShapeKind::Points)
        {
            let Some(paint) = inked(&mut ink, &mut picture.rgba, shape, Pass::Lines) else {
                continue;
            };
            for ring in rings(shape) {
                self.pieces(ring, &tile, &reach, false, &mut |from, to| {
                    tile.line(&mut ink, from, to, paint.width);
                });
            }
        }
        // With a colour for each feature, the points lie over all lines, as the lines lie over all fills: whether the points
        // of a feature share the ink of its lines must not depend on what else the tile holds.
        if !painter.is_plain() {
            flush(&mut ink, &mut picture.rgba);
        }
        for &shape in found
            .iter()
            .filter(|&&shape| kind(shape) == ShapeKind::Points)
        {
            if inked(&mut ink, &mut picture.rgba, shape, Pass::Points).is_none() {
                continue;
            }
            for ring in rings(shape) {
                let (first, end) = between(&features.rings, ring, |&end| end);
                for &point in &self.corners()[first..end] {
                    tile.point(&mut ink, point, style.size, style.shape);
                }
            }
        }
        flush(&mut ink, &mut picture.rgba);
        Ok(picture)
    }

    /// Gives the pieces of a ring that a tile needs, as pairs of corners on the map. For a fill, a run of corners that lies
    /// outside the tile becomes one piece from its first corner to its last, which adds as much to every row of the tile.
    /// For a line it is left out.
    fn pieces(
        &self,
        ring: usize,
        tile: &Tile,
        reach: &Area,
        is_fill: bool,
        piece: &mut impl FnMut((f64, f64), (f64, f64)),
    ) {
        let (first, end) = between(&self.features.rings, ring, |&end| end);
        let corners = &self.corners()[first..end];
        let chain = (self.chains)
            .binary_search_by_key(&(ring as u32), |chain| chain.0)
            .ok()
            .map(|index| &self.chains[index].1);
        let Some(chain) = chain else {
            tile.follow(corners, is_fill, piece);
            return;
        };
        let runs = chain.levels[0].len();
        chain.visit(&mut |level, index, around| {
            let per_box = RUN * NODE.pow(level as u32);
            let first = index * per_box;
            let last = ((index + 1) * per_box)
                .min(runs * RUN)
                .min(corners.len() - 1);
            let is_in = overlaps(around, reach);
            let is_tiny =
                around.width() * tile.scale.0 < TINY && around.height() * tile.scale.1 < TINY;
            if (is_in && is_tiny) || (!is_in && is_fill) {
                piece(corners[first], corners[last]);
                return false;
            }
            if is_in && level == 0 {
                tile.follow(&corners[first..=last], is_fill, piece);
            }
            is_in
        });
    }
}

/// The boxes around runs of [`RUN`] corners, each with the first corner of the next.
fn runs(corners: &[(f64, f64)]) -> Vec<Area> {
    let pieces = (corners.len() - 1).div_ceil(RUN).max(1);
    (0..pieces)
        .map(|run| {
            let end = ((run + 1) * RUN + 1).min(corners.len());
            Area::around(corners[run * RUN..end].iter().copied()).unwrap()
        })
        .collect()
}

/// Sorts boxes so that those that lie near each other come together: in strips from west to east, each from south to north.
/// Only their numbers are moved while sorting, since there can be tens of millions.
fn sorted_by_place(boxes: Vec<Area>, order: Vec<u32>) -> (Vec<Area>, Vec<u32>) {
    let mut places: Vec<u32> = (0..boxes.len() as u32).collect();
    let centre = |place: &u32| boxes[*place as usize].centre();
    places.sort_unstable_by(|one, other| centre(one).0.total_cmp(&centre(other).0));
    let nodes = places.len().div_ceil(NODE);
    let strip = (nodes as f64).sqrt().ceil().max(1.0) as usize * NODE;
    for strip in places.chunks_mut(strip) {
        strip.sort_unstable_by(|one, other| centre(one).1.total_cmp(&centre(other).1));
    }
    let sorted = places.iter().map(|&place| boxes[place as usize]).collect();
    for place in &mut places {
        *place = order[*place as usize];
    }
    (sorted, places)
}

/// The passes of a drawing, each over all that the one before drew.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Pass {
    Fill,
    Lines,
    Points,
}

/// How a shape is drawn in a pass.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Paint {
    pub(crate) colour: [u8; 3],
    /// How much of what lies below its lines and points hides, from 0 to 1.
    pub(crate) alpha: f32,
    pub(crate) width: f32,
    /// How much of what lies below its fill hides.
    pub(crate) fill: f32,
}

impl Paint {
    /// As the layer has it.
    fn plain(style: &VectorStyle) -> Self {
        Paint {
            colour: style.colour,
            alpha: 1.0,
            width: style.width,
            fill: style.fill,
        }
    }

    /// How a shape of a feature is drawn in a pass. `None` when it is not drawn in it, as a fill that the file says is
    /// not filled.
    pub(crate) fn of(
        style: &VectorStyle,
        painter: &Painter<'_>,
        feature: usize,
        kind: ShapeKind,
        pass: Pass,
    ) -> Option<Paint> {
        let plain = Paint::plain(style);
        let colour = painter.colour(feature).unwrap_or(style.colour);
        let Some(look) = painter.look(feature) else {
            return Some(Paint { colour, ..plain });
        };
        let split = |it: Option<[u8; 4]>, alpha: f32| {
            it.map_or((style.colour, alpha), |[red, green, blue, alpha]| {
                ([red, green, blue], f32::from(alpha) / 255.0)
            })
        };
        match pass {
            Pass::Fill if !look.is_filled => None,
            Pass::Fill => {
                let (colour, fill) = split(look.fill, style.fill);
                Some(Paint {
                    colour,
                    fill,
                    ..plain
                })
            }
            Pass::Lines if !look.is_outlined && kind == ShapeKind::Polygon => None,
            Pass::Lines => {
                let (colour, alpha) = split(look.line, 1.0);
                let width = look
                    .width
                    .map_or(style.width, |width| width * style.look_scale);
                Some(Paint {
                    colour,
                    alpha,
                    width,
                    ..plain
                })
            }
            Pass::Points => {
                let (colour, alpha) = split(look.icon, 1.0);
                Some(Paint {
                    colour,
                    alpha,
                    ..plain
                })
            }
        }
    }
}

/// Part of a map that is drawn.
pub(crate) struct Tile {
    pub(crate) area: Area,
    /// Pixels for each unit of the map, across and down.
    scale: (f64, f64),
    /// In pixels.
    pub(crate) size: (f64, f64),
    /// How far beyond the edge something can lie and still be seen, in pixels.
    margin: f64,
}

impl Tile {
    /// A picture of an area in so many pixels, in which things are seen that lie up to `margin` pixels beyond its edge.
    pub(crate) fn new(area: Area, width: usize, height: usize, margin: f64) -> Self {
        Tile {
            area,
            scale: (width as f64 / area.width(), height as f64 / area.height()),
            size: (width as f64, height as f64),
            margin,
        }
    }

    /// The area with what is near enough to be seen in it.
    pub(crate) fn reach(&self) -> Area {
        let (across, down) = (self.margin / self.scale.0, self.margin / self.scale.1);
        Area {
            west: self.area.west - across,
            south: self.area.south - down,
            east: self.area.east + across,
            north: self.area.north + down,
        }
    }

    pub(crate) fn pixel(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            (x - self.area.west) * self.scale.0,
            (self.area.north - y) * self.scale.1,
        )
    }

    /// The place on the map of a pixel.
    pub(crate) fn place(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            self.area.west + x / self.scale.0,
            self.area.north - y / self.scale.1,
        )
    }

    /// Gives one piece for each two corners that follow each other. For a line, corners closer than [`TINY`] pixels to the last
    /// one given are left out, since they would not be seen.
    fn follow(
        &self,
        corners: &[(f64, f64)],
        is_fill: bool,
        piece: &mut impl FnMut((f64, f64), (f64, f64)),
    ) {
        let Some((&start, rest)) = corners.split_first() else {
            return;
        };
        if rest.is_empty() {
            piece(start, start);
            return;
        }
        let mut last = start;
        for (index, &corner) in rest.iter().enumerate() {
            let is_end = index + 1 == rest.len();
            let (one, other) = (self.pixel(last), self.pixel(corner));
            let is_near = (one.0 - other.0).hypot(one.1 - other.1) < TINY;
            if is_near && !is_fill && !is_end {
                continue;
            }
            piece(last, corner);
            last = corner;
        }
    }

    /// Draws a point of the map, as wide and as high as `size`.
    fn point(&self, ink: &mut Ink, at: (f64, f64), size: f32, shape: PointShape) {
        if shape == PointShape::Circle {
            self.line(ink, at, at, size);
            return;
        }
        let (x, y) = self.pixel(at);
        let half = f64::from(size) / 2.0;
        // Far outside, nothing of it is seen, and nearer the numbers stay small enough to be exact.
        let edge = half + 2.0;
        if !(-edge..=self.size.0 + edge).contains(&x) || !(-edge..=self.size.1 + edge).contains(&y)
        {
            return;
        }
        let on_map = |(across, down): (f64, f64)| {
            (
                at.0 + across * half / self.scale.0,
                at.1 - down * half / self.scale.1,
            )
        };
        let corners: &[(f64, f64)] = match shape {
            PointShape::Square => &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)],
            PointShape::Triangle => &[(0.0, -1.0), (1.0, 1.0), (-1.0, 1.0)],
            PointShape::Diamond => &[(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)],
            PointShape::Cross => {
                let width = (size / 4.0).max(1.0).min(size);
                // The round ends of the lines stay within the size.
                let arm = (1.0 - f64::from(width) / f64::from(size)).max(0.0);
                self.line(ink, on_map((-arm, 0.0)), on_map((arm, 0.0)), width);
                self.line(ink, on_map((0.0, -arm)), on_map((0.0, arm)), width);
                return;
            }
            PointShape::Circle => return,
        };
        for (index, &from) in corners.iter().enumerate() {
            let to = corners[(index + 1) % corners.len()];
            self.side(ink, on_map(from), on_map(to));
        }
        ink.fill(1.0);
    }

    /// Draws a line from one place on the map to another, with what lies far outside the tile cut off first.
    fn line(&self, ink: &mut Ink, from: (f64, f64), to: (f64, f64), width: f32) {
        let (from, to) = (self.pixel(from), self.pixel(to));
        let edge = f64::from(width) / 2.0 + 2.0;
        let Some((from, to)) = cut(
            from,
            to,
            [-edge, -edge, self.size.0 + edge, self.size.1 + edge],
        ) else {
            return;
        };
        ink.line(narrow(from), narrow(to), width);
    }

    /// Adds a side of an outline. What lies above or below the tile adds nothing, and what lies left of it adds as much as a side
    /// straight down its left edge. Cutting it so, before the numbers are made shorter, keeps them exact.
    fn side(&self, ink: &mut Ink, from: (f64, f64), to: (f64, f64)) {
        let (from, to) = (self.pixel(from), self.pixel(to));
        let (width, height) = self.size;
        let Some((from, to)) = cut(from, to, [f64::NEG_INFINITY, 0.0, f64::INFINITY, height])
        else {
            return;
        };
        // Where it crosses the left and the right edge, in order.
        let along = |x: f64| (x - from.0) / (to.0 - from.0);
        let mut parts = [0.0, along(0.0), along(width), 1.0];
        for part in &mut parts[1..3] {
            if !part.is_finite() {
                *part = 0.0;
            }
            *part = part.clamp(0.0, 1.0);
        }
        parts.sort_unstable_by(f64::total_cmp);
        let at = |part: f64| {
            (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            )
        };
        for pair in parts.windows(2) {
            let (one, other) = (at(pair[0]), at(pair[1]));
            if one == other {
                continue;
            }
            // What lies beside the tile is laid on its edge. On the left it fills the rows; on the right it fills nothing,
            // but the fill adds up only as far as sides reach, and without it would stop short of the right edge.
            match (one.0 + other.0) / 2.0 {
                middle if middle < 0.0 => ink.side((0.0, narrow(one).1), (0.0, narrow(other).1)),
                middle if middle > width => {
                    ink.side(
                        (width as f32, narrow(one).1),
                        (width as f32, narrow(other).1),
                    );
                }
                _ => ink.side(narrow(one), narrow(other)),
            }
        }
    }
}

fn narrow((x, y): (f64, f64)) -> (f32, f32) {
    (x as f32, y as f32)
}

/// The part of a line from one point to another that lies within the edges west, north, east and south, in that direction.
pub(crate) fn cut(
    from: (f64, f64),
    to: (f64, f64),
    [left, top, right, bottom]: [f64; 4],
) -> Option<((f64, f64), (f64, f64))> {
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    let along = (to.0 - from.0, to.1 - from.1);
    for (towards, distance) in [
        (-along.0, from.0 - left),
        (along.0, right - from.0),
        (-along.1, from.1 - top),
        (along.1, bottom - from.1),
    ] {
        if towards == 0.0 {
            if distance < 0.0 {
                return None;
            }
            continue;
        }
        let part = distance / towards;
        if towards < 0.0 {
            start = start.max(part);
        } else {
            end = end.min(part);
        }
    }
    let at = |part: f64| (from.0 + along.0 * part, from.1 + along.1 * part);
    (start <= end).then(|| (at(start), at(end)))
}

/// Whether a place lies inside a closed outline: a line from it to the east crosses the outline an odd number of times.
fn is_inside(outline: &[(f64, f64)], at: (f64, f64)) -> bool {
    let mut is_inside = false;
    for side in outline.windows(2) {
        let (from, to) = (side[0], side[1]);
        if (from.1 > at.1) != (to.1 > at.1)
            && at.0 < from.0 + (at.1 - from.1) / (to.1 - from.1) * (to.0 - from.0)
        {
            is_inside = !is_inside;
        }
    }
    is_inside
}

/// Whether two pieces of line cross or touch.
fn segments_meet(one: ((f64, f64), (f64, f64)), other: ((f64, f64), (f64, f64))) -> bool {
    // Which side of a piece a place is on: positive to the left.
    let side = |(from, to): ((f64, f64), (f64, f64)), at: (f64, f64)| {
        (to.0 - from.0) * (at.1 - from.1) - (to.1 - from.1) * (at.0 - from.0)
    };
    let (a, b) = (side(other, one.0), side(other, one.1));
    let (c, d) = (side(one, other.0), side(one, other.1));
    if a * b < 0.0 && c * d < 0.0 {
        return true;
    }
    // A place on the line of the other piece touches it when it lies between its ends.
    let on = |(from, to): ((f64, f64), (f64, f64)), at: (f64, f64)| {
        (from.0.min(to.0)..=from.0.max(to.0)).contains(&at.0)
            && (from.1.min(to.1)..=from.1.max(to.1)).contains(&at.1)
    };
    (a == 0.0 && on(other, one.0))
        || (b == 0.0 && on(other, one.1))
        || (c == 0.0 && on(one, other.0))
        || (d == 0.0 && on(one, other.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::FileLook;

    fn placed(features: &[crate::features::Shapes]) -> PlacedFeatures {
        PlacedFeatures::new(Arc::new(Features::from_shapes(None, features)), None, None).unwrap()
    }

    fn style() -> VectorStyle {
        VectorStyle {
            colour: [255, 0, 0],
            width: 2.0,
            size: 6.0,
            fill: 1.0,
            ..VectorStyle::nth(0)
        }
    }

    fn area(west: f64, south: f64, east: f64, north: f64) -> Area {
        Area {
            west,
            south,
            east,
            north,
        }
    }

    /// How much of the picture is covered, in pixels.
    fn covered(picture: &Picture) -> f64 {
        let alpha = picture
            .rgba
            .chunks(4)
            .map(|pixel| f64::from(pixel[3]) / 255.0);
        alpha.sum()
    }

    /// A circle of many corners around a place.
    fn circle(centre: (f64, f64), radius: f64, corners: usize) -> Vec<(f64, f64)> {
        (0..=corners)
            .map(|index| {
                let angle = std::f64::consts::TAU * (index % corners) as f64 / corners as f64;
                (
                    centre.0 + radius * angle.cos(),
                    centre.1 + radius * angle.sin(),
                )
            })
            .collect()
    }

    #[test]
    fn the_nearest_corner_comes_before_an_edge_and_what_is_left_out_is_not_found() {
        let features = placed(&[
            vec![(ShapeKind::Points, vec![vec![(50.0, 50.0)]])],
            vec![
                (ShapeKind::Line, vec![vec![(0.0, 0.0), (10.0, 0.0)]]),
                (
                    ShapeKind::Polygon,
                    vec![
                        vec![(20.0, 0.0), (30.0, 0.0), (30.0, 10.0), (20.0, 0.0)],
                        vec![(24.0, 1.0), (28.0, 1.0), (28.0, 5.0), (24.0, 1.0)],
                    ],
                ),
            ],
        ]);
        let all = |_, _, _, _| true;
        let corner = features.nearest((29.0, 9.0), 2.0, true, all).unwrap();
        assert_eq!(
            (corner.feature, corner.shape, corner.ring, corner.corner),
            (1, 1, 0, 2)
        );
        assert_eq!((corner.along, corner.place), (None, (30.0, 10.0)));
        assert!((corner.distance - 2_f64.sqrt()).abs() < 1e-12);

        // The hole's edge at the bottom, half way along it.
        let edge = features.nearest((26.0, 1.4), 0.8, true, all).unwrap();
        assert_eq!(
            (edge.feature, edge.shape, edge.ring, edge.corner),
            (1, 1, 1, 0)
        );
        assert_eq!((edge.along, edge.place), (Some(0.5), (26.0, 1.0)));
        assert_eq!(features.nearest((26.0, 1.4), 0.8, false, all), None);

        let point = features.nearest((51.0, 50.0), 1.5, true, all).unwrap();
        assert_eq!(
            (point.feature, point.corner, point.place),
            (0, 0, (50.0, 50.0))
        );
        assert_eq!(
            features.nearest((51.0, 50.0), 1.5, true, |feature, _, _, _| feature != 0),
            None
        );
        // An edge is left out when either of its ends is.
        let edge = features.nearest((5.0, 0.5), 1.0, true, |_, _, _, corner| corner != 1);
        assert_eq!(edge, None);
        assert_eq!(features.nearest((5.0, 3.0), 1.0, true, all), None);
        assert_eq!(features.ring(1, 1, 1).unwrap()[1], (28.0, 1.0));
        assert_eq!(features.ring(1, 2, 0), None);
        assert_eq!(features.ring(2, 0, 0), None);
    }

    #[test]
    fn a_long_outline_is_filled_as_a_short_one_is() {
        let fill_only = VectorStyle {
            width: 0.0,
            ..style()
        };
        for corners in [64, 100_000] {
            let features = placed(&[vec![(
                ShapeKind::Polygon,
                vec![circle((50.0, 50.0), 40.0, corners)],
            )]]);
            let picture = features
                .draw(&fill_only, area(0.0, 0.0, 100.0, 100.0), 100, 100)
                .unwrap();
            let expected = std::f64::consts::PI * 40.0 * 40.0;
            // Lines of no width still leave a faint trace.
            assert!(
                (covered(&picture) - expected).abs() < expected * 0.01,
                "{corners}: {}",
                covered(&picture)
            );
        }
    }

    /// Tiles are drawn one by one, and together make one picture, also where most of an outline lies outside a tile.
    #[test]
    fn tiles_side_by_side_make_the_whole_picture() {
        let features = placed(&[
            vec![(
                ShapeKind::Polygon,
                vec![
                    circle((40.0, 55.0), 70.0, 5_000),
                    circle((45.0, 50.0), 10.0, 300),
                ],
            )],
            vec![(ShapeKind::Line, vec![circle((60.0, 30.0), 25.0, 2_000)])],
            vec![(
                ShapeKind::Points,
                vec![vec![(49.5, 50.5)], vec![(10.0, 90.0)]],
            )],
        ]);
        let style = VectorStyle {
            fill: 0.5,
            ..style()
        };
        let whole = features
            .draw(&style, area(0.0, 0.0, 100.0, 100.0), 100, 100)
            .unwrap();
        for (left, top) in [(0, 0), (50, 0), (0, 50), (50, 50)] {
            let (west, north) = (left as f64, 100.0 - top as f64);
            let part = features
                .draw(&style, area(west, north - 50.0, west + 50.0, north), 50, 50)
                .unwrap();
            for (index, pixel) in part.rgba.chunks(4).enumerate() {
                let (column, row) = (left + index % 50, top + index / 50);
                let expected = &whole.rgba[(row * 100 + column) * 4..][..4];
                for (found, expected) in pixel.iter().zip(expected) {
                    assert!(
                        found.abs_diff(*expected) <= 1,
                        "at {column}, {row}: {pixel:?} and {expected:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn what_lies_far_beyond_the_tile_is_cut_off_exactly() {
        // A field much larger than the tile, with one side across it: at 50 on the left edge, and at 51 on the right.
        let field = vec![
            (-1e9, -1e9),
            (1e9, -1e9),
            (1e9, 50.0 + 1e7),
            (-1e9, 50.0 - 1e7),
            (-1e9, -1e9),
        ];
        let features = placed(&[vec![(ShapeKind::Polygon, vec![field])]]);
        let fill_only = VectorStyle {
            width: 0.0,
            ..style()
        };
        let picture = features
            .draw(&fill_only, area(0.0, 0.0, 100.0, 100.0), 100, 100)
            .unwrap();
        let alpha = |column: usize, row: usize| picture.rgba[(row * 100 + column) * 4 + 3];
        assert_eq!((alpha(10, 90), alpha(90, 90)), (255, 255));
        assert_eq!((alpha(10, 10), alpha(90, 10)), (0, 0));
        // The side passes through the middle of this pixel.
        assert!(alpha(50, 49).abs_diff(128) <= 2, "{}", alpha(50, 49));
    }

    /// A tile that lies inside a polygon, with none of its outline in it, is filled whole: what lies to its left and to its right
    /// both count. With few corners every side is read, and with many the runs of corners far away stand for them.
    #[test]
    fn a_tile_wholly_inside_a_polygon_is_filled_whole() {
        let fill_only = VectorStyle {
            width: 0.0,
            ..style()
        };
        for corners in [64, 5_000] {
            let ring = circle((0.0, 0.0), 1_000.0, corners);
            let features = placed(&[vec![(ShapeKind::Polygon, vec![ring])]]);
            for (west, south) in [(-5.0, -5.0), (-600.0, 100.0), (500.0, -300.0)] {
                let picture = features
                    .draw(
                        &fill_only,
                        area(west, south, west + 10.0, south + 10.0),
                        10,
                        10,
                    )
                    .unwrap();
                let alphas: Vec<u8> = picture.rgba.chunks(4).map(|pixel| pixel[3]).collect();
                assert!(
                    alphas.iter().all(|&alpha| alpha == 255),
                    "{corners} corners, at {west}, {south}: {alphas:?}"
                );
            }
        }
    }

    /// With the rule of the file, each feature is drawn as its file says: its fill, its outline and its points each in their
    /// own colour and cover, its lines as wide as it says, and what it leaves out as the layer has it.
    #[test]
    fn each_feature_is_drawn_as_its_file_says() {
        let square = |west: f64| {
            vec![(
                ShapeKind::Polygon,
                vec![vec![
                    (west, 10.0),
                    (west + 15.0, 10.0),
                    (west + 15.0, 40.0),
                    (west, 40.0),
                    (west, 10.0),
                ]],
            )]
        };
        let line = vec![(ShapeKind::Line, vec![vec![(5.0, 70.0), (95.0, 70.0)]])];
        let point = vec![(ShapeKind::Points, vec![vec![(50.0, 90.0)]])];
        let mut features = Features::from_shapes(
            None,
            &[square(5.0), square(40.0), line, point, square(70.0)],
        );
        let blue_half = FileLook {
            fill: Some([0, 0, 255, 128]),
            line: Some([0, 255, 0, 255]),
            width: Some(8.0),
            ..FileLook::default()
        };
        let neither = FileLook {
            is_filled: false,
            is_outlined: false,
            ..FileLook::default()
        };
        let thick = FileLook {
            line: Some([255, 255, 0, 128]),
            width: Some(10.0),
            ..FileLook::default()
        };
        let icon = FileLook {
            icon: Some([0, 255, 255, 255]),
            ..FileLook::default()
        };
        features.set_looks_for_tests(&[
            Some(blue_half),
            Some(neither),
            Some(thick),
            Some(icon),
            None,
        ]);
        let features = PlacedFeatures::new(Arc::new(features), None, None).unwrap();
        let from_file = VectorStyle {
            colours: ColourBy::File,
            fill: 1.0,
            ..style()
        };
        let picture = features
            .draw(&from_file, area(0.0, 0.0, 100.0, 100.0), 100, 100)
            .unwrap();
        let pixel = |column: usize, row: usize| {
            let at = (row * 100 + column) * 4;
            <[u8; 4]>::try_from(&picture.rgba[at..at + 4]).unwrap()
        };
        // The first square: half-covering blue inside, and its outline green and 8 pixels wide.
        assert_eq!(pixel(12, 75), [0, 0, 255, 128]);
        assert_eq!(pixel(5, 75), [0, 255, 0, 255]);
        assert_eq!(pixel(8, 75), [0, 255, 0, 255]);
        // The second neither filled nor outlined; the last has no look and is as the layer: red, filled whole.
        assert_eq!(pixel(47, 75)[3], 0);
        assert_eq!(pixel(40, 75)[3], 0);
        assert_eq!(pixel(77, 75), [255, 0, 0, 255]);
        // The line yellow, half covering and 10 wide, the point cyan.
        assert_eq!(pixel(80, 34), [255, 255, 0, 128]);
        assert_eq!(pixel(80, 26), [255, 255, 0, 128]);
        assert_eq!(pixel(50, 10), [0, 255, 255, 255]);
        // A tile reaches as far as the widest line of the file, beyond the width of the layer.
        let tile = features
            .draw(&from_file, area(40.0, 74.7, 50.0, 84.7), 10, 10)
            .unwrap();
        assert!(tile.rgba[9 * 40 + 3] > 0, "{:?}", &tile.rgba[9 * 40..]);
        // The window draws at a scale of its own, and the widths of the file grow with it.
        let doubled = VectorStyle {
            look_scale: 2.0,
            ..from_file.clone()
        };
        let wider = features
            .draw(&doubled, area(0.0, 0.0, 100.0, 100.0), 100, 100)
            .unwrap();
        assert_eq!(&wider.rgba[(22 * 100 + 80) * 4..][..4], [255, 255, 0, 128]);
        assert_eq!(pixel(80, 22)[3], 0);

        // Another rule draws as the layer has it.
        let one = features
            .draw(&style(), area(0.0, 0.0, 100.0, 100.0), 100, 100)
            .unwrap();
        assert_eq!(&one.rgba[(75 * 100 + 47) * 4..][..4], [255, 0, 0, 255]);
    }

    /// An outline left open would be filled to the right edge of every tile that its box reaches.
    #[test]
    fn an_outline_given_open_is_filled_as_a_closed_one() {
        let triangle = vec![(10.0, 10.0), (20.0, 10.0), (20.0, 20.0)];
        let wide = vec![(ShapeKind::Line, vec![vec![(0.0, 50.0), (100.0, 50.0)]])];
        let features = placed(&[vec![(ShapeKind::Polygon, vec![triangle])], wide]);
        let fill_only = VectorStyle {
            width: 0.0,
            ..style()
        };
        let picture = features
            .draw(&fill_only, area(0.0, 0.0, 100.0, 100.0), 100, 100)
            .unwrap();
        let alpha = |column: usize, row: usize| picture.rgba[(row * 100 + column) * 4 + 3];
        assert_eq!((alpha(17, 87), alpha(13, 83), alpha(60, 85)), (255, 0, 0));
    }

    #[test]
    fn features_of_a_file_without_a_system_are_placed_by_the_assumed_one() {
        let points = [vec![(ShapeKind::Points, vec![vec![(3.0, 45.0)]])]];
        let (degrees, mercator) = (Crs::from_epsg(4326).unwrap(), Crs::from_epsg(3857).unwrap());
        let place = |assumed: Option<&Crs>| {
            let features = Arc::new(Features::from_shapes(None, &points));
            let placed = PlacedFeatures::new(features, assumed, Some(&mercator)).unwrap();
            placed.extent().unwrap().west
        };
        assert_eq!(place(None), 3.0);
        assert!((place(Some(&degrees)) - 333_958.47).abs() < 1.0);
    }

    #[test]
    fn a_single_point_and_a_level_line_are_drawn_and_have_an_extent() {
        let features = placed(&[
            vec![(ShapeKind::Points, vec![vec![(5.0, 5.0)]])],
            vec![(ShapeKind::Line, vec![vec![(2.0, 7.0), (8.0, 7.0)]])],
        ]);
        assert_eq!(features.extent(), Some(area(2.0, 5.0, 8.0, 7.0)));
        let picture = features
            .draw(&style(), area(0.0, 0.0, 10.0, 10.0), 100, 100)
            .unwrap();
        let alpha = |column: usize, row: usize| picture.rgba[(row * 100 + column) * 4 + 3];
        assert_eq!(
            (alpha(50, 50), alpha(50, 30), alpha(20, 30)),
            (255, 255, 255)
        );
        assert_eq!(alpha(50, 80), 0);
    }

    #[test]
    fn features_the_map_cannot_show_are_counted_and_the_others_drawn() {
        let features = Features::from_shapes(
            Some(Crs::from_epsg(4326).unwrap()),
            &[
                vec![(ShapeKind::Points, vec![vec![(3.0, -45.0)]])],
                // Beyond the pole, as a damaged file can have it. PROJ gives even the poles a place.
                vec![(ShapeKind::Points, vec![vec![(0.0, 100.0)]])],
            ],
        );
        let map = Crs::from_epsg(3857).unwrap();
        let placed = PlacedFeatures::new(Arc::new(features), None, Some(&map)).unwrap();
        assert_eq!(placed.missing(), 1);
        let extent = placed.extent().unwrap();
        assert!(
            extent.west.is_finite() && extent.west == extent.east,
            "{extent:?}"
        );
        let around = area(
            extent.west - 50.0,
            extent.south - 50.0,
            extent.west + 50.0,
            extent.south + 50.0,
        );
        let picture = placed.draw(&style(), around, 100, 100).unwrap();
        assert_eq!(picture.rgba[(50 * 100 + 50) * 4 + 3], 255);
    }

    #[test]
    fn many_shapes_are_found_by_where_they_lie() {
        // A grid of short lines, in an order that has nothing to do with where they lie.
        let mut lines: Vec<_> = (0..10_000)
            .map(|index| {
                let (x, y) = (
                    (index * 7919 % 100) as f64,
                    (index * 7919 / 100 % 100) as f64,
                );
                vec![(
                    ShapeKind::Line,
                    vec![vec![(x + 0.2, y + 0.5), (x + 0.8, y + 0.5)]],
                )]
            })
            .collect();
        lines.rotate_left(3);
        let features = placed(&lines);
        let thin = VectorStyle {
            width: 1.0,
            ..style()
        };
        let picture = features
            .draw(&thin, area(10.0, 10.0, 20.0, 20.0), 100, 100)
            .unwrap();
        // Each of the 100 lines in view covers 6 pixels by 1, and its round ends another one.
        let found = covered(&picture);
        assert!((690.0..730.0).contains(&found), "{found}");
    }

    #[test]
    fn the_features_at_a_place_are_found_with_the_one_on_top_first() {
        let square = |west: f64, south: f64, side: f64| {
            let (east, north) = (west + side, south + side);
            vec![
                (west, south),
                (east, south),
                (east, north),
                (west, north),
                (west, south),
            ]
        };
        let features = placed(&[
            // A field with a hole in it, and a second part far away.
            vec![
                (
                    ShapeKind::Polygon,
                    vec![square(0.0, 0.0, 10.0), square(4.0, 4.0, 2.0)],
                ),
                (ShapeKind::Polygon, vec![square(100.0, 0.0, 10.0)]),
            ],
            vec![(ShapeKind::Polygon, vec![square(1.0, 1.0, 2.0)])],
            vec![(
                ShapeKind::Line,
                vec![vec![(0.0, 2.0), (10.0, 2.0), (10.0, 20.0)]],
            )],
            vec![(
                ShapeKind::Points,
                vec![vec![(2.0, 2.0)], vec![(50.0, 50.0)]],
            )],
        ]);
        let at = |x: f64, y: f64, reach: f64| features.find((x, y), Reach::all(reach), 10).features;
        // Point over line over the later polygon over the earlier one.
        assert_eq!(at(2.0, 2.1, 0.5), [3, 2, 1, 0]);
        assert_eq!(at(2.0, 2.1, 0.05), [1, 0]);
        // In the field, in its hole, on the edge of the hole, in its other part, and beside it.
        assert_eq!(at(7.0, 7.0, 0.1), [0]);
        assert_eq!(at(5.0, 5.0, 0.1), [0_usize; 0]);
        assert_eq!(at(5.0, 5.95, 0.1), [0]);
        assert_eq!(at(105.0, 5.0, 0.0), [0]);
        assert_eq!(at(11.0, 5.0, 0.5), [0_usize; 0]);
        // The end of a line, the second point of a feature, and nothing at all.
        assert_eq!(at(10.2, 20.2, 0.5), [2]);
        assert_eq!(at(50.0, 50.3, 0.5), [3]);
        assert_eq!(at(f64::NAN, 2.0, 0.5), [0_usize; 0]);
        assert_eq!(at(2.0, 2.0, f64::INFINITY), [0_usize; 0]);

        let few = features.find((2.0, 2.1), Reach::all(0.5), 3);
        assert_eq!((few.features, few.more), (vec![3, 2, 1], 1));
        let kinds: Vec<_> = features
            .rings(0)
            .map(|(kind, ring)| (kind, ring.len()))
            .collect();
        assert_eq!(kinds, [(ShapeKind::Polygon, 5); 3]);
        assert_eq!(features.rings(9).count(), 0);
    }

    #[test]
    fn an_outline_picks_the_features_inside_it_across_it_and_around_it() {
        let square = |west: f64, south: f64, side: f64| {
            let (east, north) = (west + side, south + side);
            vec![
                (west, south),
                (east, south),
                (east, north),
                (west, north),
                (west, south),
            ]
        };
        let features = placed(&[
            // A large field around the outline, with no corner inside it.
            vec![(ShapeKind::Polygon, vec![square(0.0, 0.0, 100.0)])],
            // A line straight across it, with its ends outside.
            vec![(ShapeKind::Line, vec![vec![(10.0, 50.0), (90.0, 50.0)]])],
            // A point inside, and a point far away.
            vec![(ShapeKind::Points, vec![vec![(45.0, 45.0)]])],
            vec![(ShapeKind::Points, vec![vec![(5.0, 5.0)]])],
            // A field beside it, and a line that ends on its edge.
            vec![(ShapeKind::Polygon, vec![square(70.0, 70.0, 5.0)])],
            vec![(ShapeKind::Line, vec![vec![(40.0, 20.0), (40.0, 40.0)]])],
        ]);
        // Open: the first corner closes it.
        let outline = [(40.0, 40.0), (60.0, 40.0), (60.0, 60.0), (40.0, 60.0)];
        assert_eq!(features.touching(&outline), [0, 1, 2, 5]);
        // Only the large field holds this one.
        assert_eq!(features.touching(&square(20.0, 20.0, 2.0)), [0]);
        assert_eq!(features.touching(&square(4.0, 4.0, 2.0)), [0, 3]);
        assert_eq!(features.touching(&square(200.0, 200.0, 2.0)), [0_usize; 0]);
        assert_eq!(features.touching(&[(0.0, 0.0), (1.0, 1.0)]), [0_usize; 0]);
        assert_eq!(
            features.touching(&[(f64::NAN, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            [0_usize; 0]
        );
    }

    #[test]
    fn an_outline_lies_over_an_earlier_line_and_points_have_a_reach_of_their_own() {
        let square = vec![
            (4.0, 0.0),
            (14.0, 0.0),
            (14.0, 10.0),
            (4.0, 10.0),
            (4.0, 0.0),
        ];
        let features = placed(&[
            vec![(ShapeKind::Line, vec![vec![(0.0, 5.0), (20.0, 5.0)]])],
            vec![(ShapeKind::Polygon, vec![square])],
            vec![(ShapeKind::Points, vec![vec![(9.0, 7.0)]])],
        ]);
        let at = |x: f64, y: f64, reach: Reach| features.find((x, y), reach, 10).features;
        // Where the outline crosses the line it is drawn later, and so on top. Inside, the line lies over the fill.
        assert_eq!(at(4.0, 5.0, Reach::all(0.2)), [1, 0]);
        assert_eq!(at(9.0, 5.0, Reach::all(0.2)), [0, 1]);
        // A large point is hit further away than a thin line, and the other way round.
        let (wide, thin) = (1.5, 0.2);
        let points = Reach {
            points: wide,
            lines: thin,
        };
        assert_eq!(at(9.0, 6.0, points), [2, 1]);
        let lines = Reach {
            points: thin,
            lines: wide,
        };
        assert_eq!(at(9.0, 6.0, lines), [0, 1]);
    }

    #[test]
    fn of_many_features_at_one_place_each_is_counted_once() {
        // Two shapes each, so that every feature is hit twice.
        let point = || (ShapeKind::Points, vec![vec![(1.0, 1.0)]]);
        let spot = vec![point(), point()];
        let features = placed(&vec![spot; 5000]);
        let found = features.find((1.0, 1.0), Reach::all(0.1), 3);
        assert_eq!(found.features, [4999, 4998, 4997]);
        assert_eq!(found.more, 4997);
        assert_eq!(features.find((1.0, 1.0), Reach::all(0.1), 0).more, 5000);
    }

    #[test]
    fn a_shape_that_the_map_cannot_show_whole_has_no_rings_to_draw_around() {
        let square = |west: f64| {
            let east = west + 2.0;
            vec![
                (west, 0.0),
                (east, 0.0),
                (east, 2.0),
                (west, 2.0),
                (west, 0.0),
            ]
        };
        let hole = vec![(0.5, 0.5), (1.5, 0.5), (1.5, 1.5), (0.5, 0.5)];
        let mut features = placed(&[vec![
            (ShapeKind::Polygon, vec![square(0.0), hole]),
            (ShapeKind::Polygon, vec![square(10.0)]),
        ]]);
        assert_eq!(features.rings(0).count(), 3);
        // A corner of the hole has no place on another map: the map is drawn without the whole polygon then.
        let mut corners = features.corners().to_vec();
        corners[6] = (f64::NAN, f64::NAN);
        features.corners = Some(corners);
        let left: Vec<_> = features.rings(0).map(|(_, ring)| ring[0]).collect();
        assert_eq!(left, [(10.0, 0.0)]);
    }

    #[test]
    fn a_tile_shows_coloured_features_as_the_whole_picture_does() {
        let square = |west: f64, south: f64, side: f64| {
            let (east, north) = (west + side, south + side);
            vec![
                (west, south),
                (east, south),
                (east, north),
                (west, north),
                (west, south),
            ]
        };
        // Two of one colour that overlap in the east, and one of another colour between them in the file, in the west.
        // Then a feature whose point lies on its own thin line in the east, and a line after it in the west.
        let shapes: Vec<crate::features::Shapes> = vec![
            vec![(ShapeKind::Polygon, vec![square(12.0, 2.0, 5.0)])],
            vec![(ShapeKind::Polygon, vec![square(1.0, 1.0, 3.0)])],
            vec![(ShapeKind::Polygon, vec![square(14.0, 4.0, 5.0)])],
            vec![
                (ShapeKind::Line, vec![vec![(11.0, 8.0), (19.0, 8.0)]]),
                (ShapeKind::Points, vec![vec![(15.0, 8.0)]]),
            ],
            vec![(ShapeKind::Line, vec![vec![(1.0, 8.0), (5.0, 8.0)]])],
        ];
        let mut features = Features::from_shapes(None, &shapes);
        features.set_columns_for_tests(&[
            (Some("oak"), None, None),
            (Some("ash"), None, None),
            (Some("oak"), None, None),
            (Some("elm"), None, None),
            (Some("ash"), None, None),
        ]);
        let features = Arc::new(features);
        let (colours, _) = ColourBy::values(&features, "name").unwrap();
        let placed = PlacedFeatures::new(features, None, None).unwrap();
        let style = VectorStyle {
            fill: 0.5,
            width: 0.4,
            size: 9.0,
            colours,
            ..style()
        };
        let whole = placed
            .draw(&style, area(0.0, 0.0, 20.0, 10.0), 200, 100)
            .unwrap();
        let east = placed
            .draw(&style, area(10.0, 0.0, 20.0, 10.0), 100, 100)
            .unwrap();
        for row in 0..100 {
            let of_whole = &whole.rgba[(row * 200 + 100) * 4..(row + 1) * 200 * 4];
            let of_tile = &east.rgba[row * 100 * 4..(row + 1) * 100 * 4];
            assert_eq!(of_whole, of_tile, "row {row}");
        }
    }

    #[test]
    fn each_feature_is_drawn_in_the_colour_that_the_rule_gives_it() {
        let square = |west: f64| {
            let east = west + 2.0;
            vec![
                (west, 4.0),
                (east, 4.0),
                (east, 6.0),
                (west, 6.0),
                (west, 4.0),
            ]
        };
        let shapes: Vec<crate::features::Shapes> = vec![
            vec![(ShapeKind::Polygon, vec![square(1.0)])],
            vec![(ShapeKind::Polygon, vec![square(4.0)])],
            vec![(ShapeKind::Polygon, vec![square(7.0)])],
            vec![(ShapeKind::Line, vec![vec![(0.0, 2.0), (10.0, 2.0)]])],
            vec![(ShapeKind::Points, vec![vec![(5.0, 8.0)]])],
        ];
        let mut features = Features::from_shapes(None, &shapes);
        features.set_columns_for_tests(&[
            (Some("oak"), None, Some(0.0)),
            (Some("ash"), None, Some(10.0)),
            (None, None, None),
            (Some("oak"), None, Some(10.0)),
            (Some("elm"), None, Some(0.0)),
        ]);
        let features = Arc::new(features);
        let placed = PlacedFeatures::new(features.clone(), None, None).unwrap();
        let draw = |colours: ColourBy| {
            let style = VectorStyle { colours, ..style() };
            placed
                .draw(&style, area(0.0, 0.0, 10.0, 10.0), 100, 100)
                .unwrap()
        };
        let pixel = |picture: &Picture, x: usize, y: usize| {
            let at = (y * 100 + x) * 4;
            [
                picture.rgba[at],
                picture.rgba[at + 1],
                picture.rgba[at + 2],
                picture.rgba[at + 3],
            ]
        };
        let solid = |[red, green, blue]: [u8; 3]| [red, green, blue, 255];

        let by_size = ColourBy::ramp(
            &features,
            crate::Quantity::Column("size".into()),
            crate::Ramp::Grey,
        );
        let picture = draw(by_size);
        // The squares, the middle of the line and the point; a feature without a number has the colour of the layer.
        assert_eq!(pixel(&picture, 20, 50), solid([0; 3]));
        assert_eq!(pixel(&picture, 50, 50), solid([255; 3]));
        assert_eq!(pixel(&picture, 80, 50), solid([255, 0, 0]));
        assert_eq!(pixel(&picture, 50, 80), solid([255; 3]));
        assert_eq!(pixel(&picture, 50, 20), solid([0; 3]));

        let (by_name, _) = ColourBy::values(&features, "name").unwrap();
        let ColourBy::Values { values, .. } = &by_name else {
            panic!()
        };
        let (ash, elm, oak) = (values[0].1, values[1].1, values[2].1);
        let picture = draw(by_name.clone());
        assert_eq!(pixel(&picture, 20, 50), solid(oak));
        assert_eq!(pixel(&picture, 50, 50), solid(ash));
        assert_eq!(pixel(&picture, 80, 50), solid([255, 0, 0]));
        assert_eq!(pixel(&picture, 50, 80), solid(oak));
        assert_eq!(pixel(&picture, 50, 20), solid(elm));

        // In one colour it is as it was before there were rules.
        let plain = draw(ColourBy::One);
        assert_eq!(pixel(&plain, 20, 50), solid([255, 0, 0]));
        assert_eq!(
            plain.rgba,
            placed
                .draw(&style(), area(0.0, 0.0, 10.0, 10.0), 100, 100)
                .unwrap()
                .rgba
        );
    }

    #[test]
    fn points_are_drawn_in_the_shape_that_is_asked_for() {
        let features = placed(&[vec![(ShapeKind::Points, vec![vec![(5.0, 5.0)]])]]);
        let draw = |shape: PointShape| {
            let style = VectorStyle {
                size: 40.0,
                shape,
                ..style()
            };
            features
                .draw(&style, area(0.0, 0.0, 10.0, 10.0), 100, 100)
                .unwrap()
        };
        let is_drawn =
            |picture: &Picture, x: usize, y: usize| picture.rgba[(y * 100 + x) * 4 + 3] > 127;
        // The middle, the top left corner of the square around it, the middle of its top, and a place between both.
        let seen = |shape: PointShape| {
            let picture = draw(shape);
            let at =
                [(50, 50), (32, 32), (50, 32), (38, 38)].map(|(x, y)| is_drawn(&picture, x, y));
            (at, covered(&picture))
        };
        let (circle, area_of_circle) = seen(PointShape::Circle);
        assert_eq!(circle, [true, false, true, true]);
        assert!((area_of_circle - 1257.0).abs() < 15.0, "{area_of_circle}");
        let (square, area_of_square) = seen(PointShape::Square);
        assert_eq!(square, [true, true, true, true]);
        assert!((area_of_square - 1600.0).abs() < 1.0, "{area_of_square}");
        let (triangle, area_of_triangle) = seen(PointShape::Triangle);
        assert_eq!(triangle, [true, false, true, false]);
        assert!((area_of_triangle - 800.0).abs() < 1.0, "{area_of_triangle}");
        let (diamond, area_of_diamond) = seen(PointShape::Diamond);
        assert_eq!(diamond, [true, false, true, false]);
        assert!((area_of_diamond - 800.0).abs() < 1.0, "{area_of_diamond}");
        let (cross, area_of_cross) = seen(PointShape::Cross);
        assert_eq!(cross, [true, false, true, false]);
        assert!(
            area_of_cross > 500.0 && area_of_cross < 760.0,
            "{area_of_cross}"
        );
        // No shape reaches beyond the size of the point.
        for shape in PointShape::ALL {
            let picture = draw(shape);
            let beyond = (0..100).filter(|&at| {
                picture.rgba[(at * 100 + 28) * 4 + 3] > 0
                    || picture.rgba[(28 * 100 + at) * 4 + 3] > 0
            });
            assert_eq!(beyond.count(), 0, "{shape:?}");
            assert_eq!(PointShape::named(shape.name()), Some(shape));
        }
        // A point at the edge of a tile is cut there, and one far away adds nothing.
        let edge = placed(&[vec![(
            ShapeKind::Points,
            vec![vec![(0.0, 5.0)], vec![(-50.0, 5.0)]],
        )]]);
        let style = VectorStyle {
            size: 40.0,
            shape: PointShape::Square,
            ..style()
        };
        let half = edge
            .draw(&style, area(0.0, 0.0, 10.0, 10.0), 100, 100)
            .unwrap();
        assert!((covered(&half) - 800.0).abs() < 1.0);
    }

    #[test]
    fn a_piece_is_cut_to_the_edges() {
        let edges = [0.0, 0.0, 10.0, 10.0];
        assert_eq!(
            cut((-10.0, 5.0), (20.0, 5.0), edges),
            Some(((0.0, 5.0), (10.0, 5.0)))
        );
        assert_eq!(
            cut((5.0, 20.0), (5.0, 5.0), edges),
            Some(((5.0, 10.0), (5.0, 5.0)))
        );
        assert_eq!(cut((-1.0, -1.0), (-1.0, 20.0), edges), None);
        assert_eq!(
            cut((3.0, 3.0), (3.0, 3.0), edges),
            Some(((3.0, 3.0), (3.0, 3.0)))
        );
    }

    /// Not a test: how long a tile with a million corners takes. `cargo nextest run --release -E 'test(time_)' --run-ignored only --no-capture`
    #[test]
    #[ignore]
    fn time_a_million_corners() {
        // Contours: many long rings near each other.
        let rings: Vec<_> = (0..100)
            .map(|index| {
                vec![(
                    ShapeKind::Line,
                    vec![circle((500.0, 500.0), 5.0 + 4.9 * index as f64, 10_000)],
                )]
            })
            .collect();
        let fields: Vec<_> = (0..100)
            .map(|index| {
                vec![(
                    ShapeKind::Polygon,
                    vec![circle((500.0, 500.0), 5.0 + 4.9 * index as f64, 10_000)],
                )]
            })
            .collect();
        for (name, shapes) in [("lines", rings), ("polygons", fields)] {
            let start = std::time::Instant::now();
            let features = placed(&shapes);
            println!("{name}: placed in {:?}", start.elapsed());
            for (view, side) in [("all", 1000.0), ("a tenth", 100.0), ("a hundredth", 10.0)] {
                let start = std::time::Instant::now();
                let tile = area(450.0, 450.0, 450.0 + side, 450.0 + side);
                let tile = if side == 1000.0 {
                    area(0.0, 0.0, 1000.0, 1000.0)
                } else {
                    tile
                };
                for _ in 0..10 {
                    features.draw(&style(), tile, 256, 256).unwrap();
                }
                println!(
                    "{name}, {view} in a tile of 256 pixels: {:?}",
                    start.elapsed() / 10
                );
            }
        }
    }

    #[test]
    fn features_left_out_of_a_drawing_leave_nothing_of_themselves_in_it() {
        let features = placed(&[
            vec![(
                ShapeKind::Polygon,
                vec![vec![(0.0, 0.0), (4.0, 0.0), (4.0, 10.0), (0.0, 10.0)]],
            )],
            vec![(
                ShapeKind::Polygon,
                vec![vec![(6.0, 0.0), (10.0, 0.0), (10.0, 10.0), (6.0, 10.0)]],
            )],
        ]);
        let whole = area(0.0, 0.0, 10.0, 10.0);
        let all = features.draw(&style(), whole, 10, 10).unwrap();
        let without = (features.draw_leaving_out(&style(), whole, 10, 10, &[true, false])).unwrap();
        let alpha = |picture: &Picture, column: usize| picture.rgba[(5 * 10 + column) * 4 + 3];
        assert_eq!((alpha(&all, 2), alpha(&all, 8)), (255, 255));
        assert_eq!((alpha(&without, 2), alpha(&without, 8)), (0, 255));
        // A list too short says nothing of those past its end.
        let short = (features.draw_leaving_out(&style(), whole, 10, 10, &[false])).unwrap();
        assert_eq!(short, all);
    }
}
