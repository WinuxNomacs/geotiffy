//! Changing the shapes of features, and adding and removing whole features. A step takes features out of the layer and puts
//! others in, and keeps only those: undoing it takes out what it put in and puts back what it took.

use std::sync::OnceLock;

use super::{Step, Texts, VectorEdited, VectorEditing};
use crate::Area;
use crate::error::{Error, Result};
use crate::features::{
    Entries, Features, Holds, MOST_MEMORY, NO_LOOK, ShapeKind, between, is_a_place,
};

/// The number of a feature that GDAL has not seen.
const NO_FID: i64 = -1;

/// A corner of a shape, in the coordinates of the file.
#[derive(Debug, Clone, Copy)]
pub struct FeatureCorner {
    pub x: f64,
    pub y: f64,
    /// NaN for none.
    pub height: f64,
    /// As a KML gives it with `relativeToGround`. NaN for none.
    pub above_ground: f64,
}

/// Two corners without a height are the same where they lie.
impl PartialEq for FeatureCorner {
    fn eq(&self, other: &Self) -> bool {
        let same = |one: f64, other: f64| one == other || (one.is_nan() && other.is_nan());
        (self.x, self.y) == (other.x, other.y)
            && same(self.height, other.height)
            && same(self.above_ground, other.above_ground)
    }
}

impl FeatureCorner {
    /// A corner without a height.
    pub fn at(x: f64, y: f64) -> Self {
        FeatureCorner {
            x,
            y,
            height: f64::NAN,
            above_ground: f64::NAN,
        }
    }
}

/// A part of a feature with its corners: its points, its line, or its outline and then its holes.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeCorners {
    pub kind: ShapeKind,
    pub rings: Vec<Vec<FeatureCorner>>,
}

impl ShapeCorners {
    /// The corners of a ring that are one place: the first and the last of a closed outline are moved and taken out together.
    fn same_corner(&self, ring: usize, corner: usize) -> Vec<usize> {
        let Some(corners) = self.rings.get(ring) else {
            return Vec::new();
        };
        let last = corners.len().saturating_sub(1);
        let is_closed = self.kind == ShapeKind::Polygon
            && last > 0
            && (corners[0].x, corners[0].y) == (corners[last].x, corners[last].y);
        if corners.is_empty() || corner > last {
            Vec::new()
        } else if is_closed && (corner == 0 || corner == last) {
            vec![0, last]
        } else {
            vec![corner]
        }
    }

    /// Moves a corner to another place in the coordinates of the file, with its heights. Whether there is such a corner.
    pub fn move_corner(&mut self, ring: usize, corner: usize, to: (f64, f64)) -> bool {
        let same = self.same_corner(ring, corner);
        for &index in &same {
            let moved = &mut self.rings[ring][index];
            (moved.x, moved.y) = to;
        }
        !same.is_empty()
    }

    /// Puts a corner on the edge after a corner, `along` it from 0 to 1, at a place in the coordinates of the file. Its heights
    /// are those between the ends of the edge. Whether there is such an edge.
    pub fn insert_corner(&mut self, ring: usize, after: usize, along: f64, at: (f64, f64)) -> bool {
        let Some(corners) = self.rings.get_mut(ring) else {
            return false;
        };
        if self.kind == ShapeKind::Points || after + 1 >= corners.len() {
            return false;
        }
        let (from, to) = (corners[after], corners[after + 1]);
        let along = along.clamp(0.0, 1.0);
        let between = |from: f64, to: f64| from + along * (to - from);
        corners.insert(
            after + 1,
            FeatureCorner {
                x: at.0,
                y: at.1,
                height: between(from.height, to.height),
                above_ground: between(from.above_ground, to.above_ground),
            },
        );
        true
    }

    /// Takes a corner out. A closed outline that loses its first corner is closed at the next one; a ring of a point that
    /// loses it goes. Whether there was such a corner. What is left may be too little for a shape, which an edit refuses.
    pub fn remove_corner(&mut self, ring: usize, corner: usize) -> bool {
        let same = self.same_corner(ring, corner);
        let Some(&first) = same.first() else {
            return false;
        };
        let corners = &mut self.rings[ring];
        match same.len() {
            2 => {
                corners.pop();
                corners.remove(0);
                if let Some(&start) = corners.first() {
                    corners.push(start);
                }
            }
            _ => {
                corners.remove(first);
            }
        }
        if self.kind == ShapeKind::Points && corners.is_empty() {
            self.rings.remove(ring);
        }
        true
    }
}

/// A feature to add: its shapes, and its values typed as the table shows them, by the number of their column.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewFeature {
    pub shapes: Vec<ShapeCorners>,
    pub values: Vec<(usize, String)>,
}

/// A feature that a tool made: its shapes, and the feature whose values it takes.
#[derive(Debug, Clone)]
pub(crate) struct MadeFeature {
    pub(crate) from: usize,
    pub(crate) shapes: Vec<ShapeCorners>,
}

/// The values of a column that a tool adds, one for each feature.
#[derive(Debug, Clone)]
pub(crate) enum Added {
    Whole(Vec<Option<i64>>),
    Number(Vec<Option<f64>>),
}

/// The name, or else the name with `_2`, or the next number, that none of the columns has, whatever its case: files compare
/// them so.
pub(crate) fn free_name(columns: &[crate::features::Column], name: &str) -> String {
    let is_free = |name: &str| {
        let name = name.to_lowercase();
        columns.iter().all(|it| it.name.to_lowercase() != name)
    };
    match is_free(name) {
        true => name.to_owned(),
        false => ((2..).map(|number| format!("{name}_{number}")))
            .find(|name| is_free(name))
            .expect("there are endless names"),
    }
}

/// A feature that a tool made from two layers: its shapes, and the features of each whose values it takes, if any.
#[derive(Debug, Clone)]
pub(crate) struct PairedFeature {
    pub(crate) first: Option<usize>,
    pub(crate) other: Option<usize>,
    pub(crate) shapes: Vec<ShapeCorners>,
}

/// A whole feature, as a step keeps it.
#[derive(Debug, Clone)]
pub(super) struct Piece {
    /// What the feature is called while it is edited, whatever its place.
    pub(super) id: u32,
    shapes: Vec<ShapeCorners>,
    /// One entry in each column.
    values: Vec<Entries>,
    fid: i64,
    look: u32,
}

impl Features {
    /// The shapes of a feature, counted from 0, with their corners and heights, as an edit takes them.
    pub fn shape_corners(&self, feature: usize) -> Vec<ShapeCorners> {
        let height = |kept: &[f64], corner: usize| kept.get(corner).copied().unwrap_or(f64::NAN);
        let (first, end) = between(&self.ends, feature, |&end| end);
        (first..end)
            .map(|shape| {
                let (first, end) = between(&self.shapes, shape, |shape| shape.1);
                let rings = (first..end).map(|ring| {
                    let (first, end) = between(&self.rings, ring, |&end| end);
                    (first..end)
                        .map(|corner| FeatureCorner {
                            x: self.corners[corner].0,
                            y: self.corners[corner].1,
                            height: height(&self.heights, corner),
                            above_ground: height(&self.above_ground, corner),
                        })
                        .collect()
                });
                ShapeCorners {
                    kind: self.shapes[shape].0,
                    rings: rings.collect(),
                }
            })
            .collect()
    }

    /// A new layer of the features a tool made, in their order, each with the values and the look of the feature it came from,
    /// in the columns and the coordinate system of this one. Shapes too small to be one are left out, and so is a feature left
    /// with none. Fails when they would pass a limit of a layer.
    pub(crate) fn made(&self, made: Vec<MadeFeature>) -> Result<Features> {
        self.layer_of(made, false)
    }

    /// The same, where a feature left without shapes stays when it is to.
    pub(crate) fn layer_of(&self, made: Vec<MadeFeature>, with_empty: bool) -> Result<Features> {
        let mut put = Vec::with_capacity(made.len());
        for MadeFeature { from, shapes } in made {
            let shapes: Vec<ShapeCorners> =
                shapes.iter().filter_map(|it| checked(it).ok()).collect();
            if shapes.is_empty() && !with_empty {
                continue;
            }
            let mut piece = self.piece(from, put.len() as u32);
            piece.shapes = joined(shapes);
            piece.fid = NO_FID;
            put.push((put.len() as u32, piece));
        }
        let corners: usize = (put.iter())
            .flat_map(|(_, piece)| &piece.shapes)
            .flat_map(|shape| &shape.rings)
            .map(Vec::len)
            .sum();
        let memory: usize = put.iter().map(|(_, piece)| piece.memory()).sum();
        if corners >= u32::MAX as usize || memory > MOST_MEMORY {
            return Err(Error::new(format!(
                "the features made would take more than {} MB of memory",
                MOST_MEMORY / (1024 * 1024)
            )));
        }
        let all: Vec<u32> = (0..self.len() as u32).collect();
        let (mut new, _) = rebuilt(self, &all, &all, &put);
        new.memory = memory;
        new.info.declared = None;
        new.fids = Vec::new().into();
        Ok(new)
    }

    /// One layer of the features of all these layers, in their order, which must be in one coordinate system. Columns of the
    /// same name become one: of whole numbers and numbers, a column of numbers; of other kinds, a column of texts. A column
    /// "layer" (or another name when that one is taken) holds the name of the layer each feature came from. The looks that
    /// files give their features are not kept.
    pub(crate) fn merged(layers: &[(String, &Features)]) -> Result<Features> {
        let Some((_, first)) = layers.first() else {
            return Err(Error::new("no layers were given"));
        };
        let mut columns: Vec<crate::features::Column> = Vec::new();
        for column in layers.iter().flat_map(|(_, layer)| &layer.info.columns) {
            match columns.iter_mut().find(|it| it.name == column.name) {
                Some(found) => {
                    found.foreign = found.foreign.or(column.foreign);
                    found.holds = match (found.holds, column.holds) {
                        (one, other) if one == other => one,
                        (Holds::Whole | Holds::Number, Holds::Whole | Holds::Number) => {
                            Holds::Number
                        }
                        _ => Holds::Text,
                    }
                }
                None => columns.push(column.clone()),
            }
        }
        let named = (["layer", "source_layer"].into_iter().map(str::to_owned))
            .chain((2..).map(|it| format!("layer_{it}")))
            .find(|name| columns.iter().all(|column| &column.name != name))
            .expect("there are endless names");
        columns.push(crate::features::Column::new(named, Holds::Text));
        let mut put = Vec::new();
        for (name, layer) in layers {
            let name: std::sync::Arc<str> = name.as_str().into();
            for row in 0..layer.len() {
                let mut piece = layer.piece(row, put.len() as u32);
                let mut values: Vec<Entries> = (columns.iter())
                    .map(|column| {
                        let found =
                            (layer.info.columns.iter()).position(|it| it.name == column.name);
                        match found {
                            Some(index) => converted(&piece.values[index], column.holds),
                            None => Entries::empty(column.holds, 1),
                        }
                    })
                    .collect();
                *values.last_mut().expect("the column of layers") =
                    Entries::Text(vec![Some(name.clone())]);
                piece.values = values;
                piece.fid = NO_FID;
                piece.look = NO_LOOK;
                put.push((put.len() as u32, piece));
            }
        }
        let corners: usize = (put.iter())
            .flat_map(|(_, piece)| &piece.shapes)
            .flat_map(|shape| &shape.rings)
            .map(Vec::len)
            .sum();
        let memory: usize = put.iter().map(|(_, piece)| piece.memory()).sum();
        if corners >= u32::MAX as usize || memory > MOST_MEMORY {
            return Err(Error::new(format!(
                "the layers together would take more than {} MB of memory",
                MOST_MEMORY / (1024 * 1024)
            )));
        }
        let (mut new, _) = rebuilt(&first.blank(columns), &[], &[], &put);
        new.memory = memory;
        for (_, layer) in &layers[1..] {
            new.take_sources(layer);
        }
        Ok(new)
    }

    /// A new layer of the features a tool made from this layer and another in the same coordinate system, in their order,
    /// each with the values of the features it came from. The columns are those of this layer, then those of the other, a
    /// name that is taken already getting `_2`, or the next number that is free, as QGIS does. A feature that came from only
    /// one of the layers has no values in the columns of the other. Shapes too small to be one are left out, and so is a
    /// feature left with none. The looks that files give their features are not kept.
    pub(crate) fn paired(&self, other: &Features, made: Vec<PairedFeature>) -> Result<Features> {
        self.pairing(other, made, false)
    }

    /// As [`Features::paired`], but a feature that came without shapes is kept without them, as a join by a column keeps
    /// the rows of a table.
    pub(crate) fn paired_keeping_unshaped(
        &self,
        other: &Features,
        made: Vec<PairedFeature>,
    ) -> Result<Features> {
        self.pairing(other, made, true)
    }

    fn pairing(
        &self,
        other: &Features,
        made: Vec<PairedFeature>,
        keep_unshaped: bool,
    ) -> Result<Features> {
        let mut columns = self.info.columns.clone();
        for column in &other.info.columns {
            columns.push(crate::features::Column {
                name: free_name(&columns, &column.name),
                ..column.clone()
            });
        }
        let values_in = |layer: &Features, row: Option<usize>| -> Vec<Entries> {
            match row {
                Some(row) => layer.piece(row, 0).values,
                None => (layer.info.columns.iter())
                    .map(|column| Entries::empty(column.holds, 1))
                    .collect(),
            }
        };
        let mut put = Vec::with_capacity(made.len());
        for PairedFeature {
            first,
            other: theirs,
            shapes,
        } in made
        {
            let came_with_shapes = !shapes.is_empty();
            let shapes: Vec<ShapeCorners> =
                shapes.iter().filter_map(|it| checked(it).ok()).collect();
            if shapes.is_empty() && (came_with_shapes || !keep_unshaped) {
                continue;
            }
            let mut values = values_in(self, first);
            values.extend(values_in(other, theirs));
            let piece = Piece {
                id: put.len() as u32,
                shapes: joined(shapes),
                values,
                fid: NO_FID,
                look: NO_LOOK,
            };
            put.push((put.len() as u32, piece));
        }
        let corners: usize = (put.iter())
            .flat_map(|(_, piece)| &piece.shapes)
            .flat_map(|shape| &shape.rings)
            .map(Vec::len)
            .sum();
        let memory: usize = put.iter().map(|(_, piece)| piece.memory()).sum();
        if corners >= u32::MAX as usize || memory > MOST_MEMORY {
            return Err(Error::new(format!(
                "the features made would take more than {} MB of memory",
                MOST_MEMORY / (1024 * 1024)
            )));
        }
        let (mut new, _) = rebuilt(&self.blank(columns), &[], &[], &put);
        new.memory = memory;
        new.take_sources(other);
        Ok(new)
    }

    /// A new layer of the features of `rows`, in their order, with their shapes, values and looks, and these columns after
    /// their own, each with a value for each of the rows. A name that is taken already gets `_2`, or the next number free.
    pub(crate) fn with_added(
        &self,
        rows: &[usize],
        added: Vec<(String, Added)>,
    ) -> Result<Features> {
        let mut columns = self.info.columns.clone();
        let mut entries = Vec::with_capacity(added.len());
        for (name, values) in added {
            let (holds, values) = match values {
                Added::Whole(values) => (Holds::Whole, Entries::Whole(values)),
                Added::Number(values) => (Holds::Number, Entries::Number(values)),
            };
            columns.push(crate::features::Column::new(
                free_name(&columns, &name),
                holds,
            ));
            entries.push(values);
        }
        let mut put = Vec::with_capacity(rows.len());
        for (index, &row) in rows.iter().enumerate() {
            let mut piece = self.piece(row, put.len() as u32);
            for values in &entries {
                let mut one = Entries::empty(values.holds(), 0);
                one.take_from(values, index);
                piece.values.push(one);
            }
            piece.fid = NO_FID;
            put.push((put.len() as u32, piece));
        }
        let memory: usize = put.iter().map(|(_, piece)| piece.memory()).sum();
        if memory > MOST_MEMORY {
            return Err(Error::new(format!(
                "the features made would take more than {} MB of memory",
                MOST_MEMORY / (1024 * 1024)
            )));
        }
        let mut blank = self.blank(columns);
        blank.looks = self.looks.clone();
        let (mut new, _) = rebuilt(&blank, &[], &[], &put);
        new.memory = memory;
        Ok(new)
    }

    /// A new layer of features a tool made, in their order, in the coordinate system of this one, without columns.
    pub(crate) fn unvalued(&self, made: Vec<Vec<ShapeCorners>>) -> Result<Features> {
        let none = self.blank(Vec::new());
        let made = (made.into_iter())
            .map(|shapes| PairedFeature {
                first: None,
                other: None,
                shapes,
            })
            .collect();
        none.paired(&none, made)
    }

    /// They are made from these features too.
    fn take_sources(&mut self, other: &Features) {
        let files = std::iter::once(&other.info.path).chain(other.made_from.iter());
        let files: Vec<_> = files.filter(|it| !it.as_os_str().is_empty()).collect();
        self.made_from.extend(files.into_iter().cloned());
    }

    /// A layer like this one, in its coordinate system, with these columns and no features.
    fn blank(&self, columns: Vec<crate::features::Column>) -> Features {
        let mut empty = self.clone();
        empty.corners = Vec::new().into();
        empty.heights = Vec::new().into();
        empty.above_ground = Vec::new().into();
        empty.rings = Vec::new().into();
        empty.shapes = Vec::new().into();
        empty.ends = Vec::new().into();
        empty.fids = Vec::new().into();
        empty.look_of = Vec::new().into();
        empty.looks = Vec::new();
        empty.entries = (columns.iter())
            .map(|column| Entries::empty(column.holds, 0).into())
            .collect();
        empty.info.columns = columns;
        empty.info.declared = None;
        empty.info.table = None;
        empty.memory = 0;
        empty
    }

    fn piece(&self, row: usize, id: u32) -> Piece {
        let values = (self.entries.iter().zip(&self.info.columns))
            .map(|(entries, column)| {
                let mut one = Entries::empty(column.holds, 0);
                one.take_from(entries, row);
                one
            })
            .collect();
        Piece {
            id,
            shapes: self.shape_corners(row),
            values,
            fid: self.fids.get(row).copied().unwrap_or(NO_FID),
            look: self.look_of.get(row).copied().unwrap_or(NO_LOOK),
        }
    }
}

impl Piece {
    /// About what it takes in memory, as the reader counts it.
    fn memory(&self) -> usize {
        let corners: usize = (self.shapes.iter())
            .flat_map(|shape| &shape.rings)
            .map(|ring| {
                ring.len() * (size_of::<(f64, f64)>() + 2 * size_of::<f64>()) + size_of::<u32>()
            })
            .sum();
        let values: usize = self.values.iter().map(Entries::memory).sum();
        corners
            + values
            + self.shapes.len() * size_of::<(ShapeKind, u32)>()
            + size_of::<u32>()
            + size_of::<i64>()
    }

    fn has_heights(&self) -> (bool, bool) {
        let corners = || self.shapes.iter().flat_map(|shape| &shape.rings).flatten();
        (
            corners().any(|corner| !corner.height.is_nan()),
            corners().any(|corner| !corner.above_ground.is_nan()),
        )
    }
}

/// One value, as a column of another kind holds it: a whole number as a number, a number as its shortest text.
fn converted(value: &Entries, holds: Holds) -> Entries {
    match (value, holds) {
        (Entries::Whole(all), Holds::Number) => {
            Entries::Number(all.iter().map(|it| it.map(|whole| whole as f64)).collect())
        }
        (Entries::Whole(all), Holds::Text) => Entries::Text(
            (all.iter())
                .map(|it| it.map(|whole| whole.to_string().into()))
                .collect(),
        ),
        (Entries::Number(all), Holds::Text) => Entries::Text(
            (all.iter())
                .map(|it| it.map(|number| number.to_string().into()))
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// The shape as the layer keeps it: outlines end where they begin. Refused when it has too few corners, or one that is no place.
fn checked(shape: &ShapeCorners) -> Result<ShapeCorners> {
    let mut shape = shape.clone();
    if shape.rings.is_empty() {
        return Err(Error::new("a shape needs corners"));
    }
    for ring in &mut shape.rings {
        for corner in ring.iter() {
            let is_height = |height: f64| height.is_nan() || height.is_finite();
            if !(corner.x.is_finite() && corner.y.is_finite() && is_a_place((corner.x, corner.y))) {
                return Err(Error::new(format!(
                    "a corner at {}, {} is not a place",
                    corner.x, corner.y
                )));
            }
            if !is_height(corner.height) || !is_height(corner.above_ground) {
                return Err(Error::new("a corner has an endless height"));
            }
        }
        let mut places: Vec<(u64, u64)> = (ring.iter())
            .map(|corner| (corner.x.to_bits(), corner.y.to_bits()))
            .collect();
        places.sort_unstable();
        places.dedup();
        let (fewest, what) = match shape.kind {
            ShapeKind::Points => (1, "a point needs a place"),
            ShapeKind::Line => (2, "a line needs at least 2 corners in different places"),
            ShapeKind::Polygon => (3, "a polygon needs at least 3 corners in different places"),
        };
        if places.len() < fewest {
            return Err(Error::new(what));
        }
        if shape.kind == ShapeKind::Polygon
            && let (Some(first), Some(last)) = (ring.first().copied(), ring.last())
            && (first.x, first.y) != (last.x, last.y)
        {
            ring.push(first);
        }
    }
    Ok(shape)
}

/// Points that are several shapes are one, of several points, as files keep them.
fn joined(shapes: Vec<ShapeCorners>) -> Vec<ShapeCorners> {
    match shapes.len() > 1 && shapes.iter().all(|shape| shape.kind == ShapeKind::Points) {
        true => vec![ShapeCorners {
            kind: ShapeKind::Points,
            rings: shapes.into_iter().flat_map(|shape| shape.rings).collect(),
        }],
        false => shapes,
    }
}

/// Where each feature of the layer after a step comes from.
enum Source<'a> {
    Old(usize),
    New(&'a Piece),
}

/// The features without those at the rows `out` (rising), and with the pieces put in at their rows (rising, as they are
/// afterwards), with the ids of their features.
fn rebuilt(old: &Features, ids: &[u32], out: &[u32], put: &[(u32, Piece)]) -> (Features, Vec<u32>) {
    let pieces = || put.iter().map(|(_, piece)| piece);
    let mut order = Vec::with_capacity(old.len() - out.len() + put.len());
    let mut kept = (0..old.len()).filter(|row| out.binary_search(&(*row as u32)).is_err());
    let mut coming = put.iter().peekable();
    for row in 0..old.len() - out.len() + put.len() {
        match coming.next_if(|(at, _)| *at as usize == row) {
            Some((_, piece)) => order.push(Source::New(piece)),
            None => order.push(Source::Old(kept.next().expect("as many as counted"))),
        }
    }
    let has_heights = !old.heights.is_empty() || pieces().any(|piece| piece.has_heights().0);
    let has_above = !old.above_ground.is_empty() || pieces().any(|piece| piece.has_heights().1);
    let has_fids = !old.fids.is_empty() || pieces().any(|piece| piece.fid != NO_FID);
    let has_looks = !old.look_of.is_empty() || pieces().any(|piece| piece.look != NO_LOOK);

    let mut new = old.clone();
    let (mut corners, mut heights, mut above) = (Vec::new(), Vec::new(), Vec::new());
    let (mut rings, mut shapes, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    let (mut fids, mut looks, mut new_ids) = (Vec::new(), Vec::new(), Vec::new());
    let mut entries: Vec<Entries> = (old.info.columns.iter())
        .map(|column| Entries::empty(column.holds, 0))
        .collect();
    let mut kinds = [0; 3];
    let mut without_place = 0;
    for source in &order {
        let first_shape = shapes.len();
        match source {
            Source::Old(row) => {
                let (first, end) = between(&old.ends, *row, |&end| end);
                for shape in first..end {
                    let (first, end) = between(&old.shapes, shape, |shape| shape.1);
                    for ring in first..end {
                        let (first, end) = between(&old.rings, ring, |&end| end);
                        corners.extend_from_slice(&old.corners[first..end]);
                        for (has, kept, all) in [
                            (has_heights, &mut heights, &old.heights),
                            (has_above, &mut above, &old.above_ground),
                        ] {
                            match (has, all.is_empty()) {
                                (false, _) => {}
                                (true, true) => kept.resize(corners.len(), f64::NAN),
                                (true, false) => kept.extend_from_slice(&all[first..end]),
                            }
                        }
                        rings.push(corners.len() as u32);
                    }
                    shapes.push((old.shapes[shape].0, rings.len() as u32));
                }
                for (column, all) in entries.iter_mut().enumerate() {
                    all.take_from(&old.entries[column], *row);
                }
                fids.push(old.fids.get(*row).copied().unwrap_or(NO_FID));
                looks.push(old.look_of.get(*row).copied().unwrap_or(NO_LOOK));
                new_ids.push(ids[*row]);
            }
            Source::New(piece) => {
                for shape in &piece.shapes {
                    for ring in &shape.rings {
                        corners.extend(ring.iter().map(|corner| (corner.x, corner.y)));
                        if has_heights {
                            heights.extend(ring.iter().map(|corner| corner.height));
                        }
                        if has_above {
                            above.extend(ring.iter().map(|corner| corner.above_ground));
                        }
                        rings.push(corners.len() as u32);
                    }
                    shapes.push((shape.kind, rings.len() as u32));
                }
                for (all, value) in entries.iter_mut().zip(&piece.values) {
                    all.take_from(value, 0);
                }
                fids.push(piece.fid);
                looks.push(piece.look);
                new_ids.push(piece.id);
            }
        }
        let added = &shapes[first_shape..];
        without_place += usize::from(added.is_empty());
        for kind in [ShapeKind::Points, ShapeKind::Line, ShapeKind::Polygon] {
            kinds[kind as usize] += usize::from(added.iter().any(|shape| shape.0 == kind));
        }
        ends.push(shapes.len() as u32);
    }
    // Heights that are all gone, after a step that gave some is undone, are none.
    for kept in [&mut heights, &mut above] {
        if kept.iter().all(|height| height.is_nan()) {
            kept.clear();
        }
    }
    let removed: usize = (out.iter())
        .map(|&row| old.piece(row as usize, 0).memory())
        .sum();
    let added: usize = pieces().map(Piece::memory).sum();
    new.memory = (old.memory + added).saturating_sub(removed);
    let info = &mut new.info;
    info.features = ends.len();
    info.corners = corners.len();
    info.extent = Area::around(corners.iter().copied());
    info.heights = (heights.iter().copied().filter(|it: &f64| it.is_finite())).fold(
        None,
        |all: Option<(f64, f64)>, height| {
            let (lowest, highest) = all.unwrap_or((height, height));
            Some((lowest.min(height), highest.max(height)))
        },
    );
    [info.points, info.lines, info.polygons] = kinds;
    info.without_place = without_place;
    info.styled = looks.iter().filter(|&&look| look != NO_LOOK).count();
    new.corners = corners.into();
    new.heights = heights.into();
    new.above_ground = above.into();
    new.rings = rings.into();
    new.shapes = shapes.into();
    new.ends = ends.into();
    new.fids = match has_fids {
        true => fids,
        false => Vec::new(),
    }
    .into();
    new.look_of = match has_looks {
        true => looks,
        false => Vec::new(),
    }
    .into();
    new.entries = entries.into_iter().map(Into::into).collect();
    new.feature_heights = OnceLock::new();
    (new, new_ids)
}

impl VectorEditing {
    /// Takes the features at the rows of `out` out, and puts those of `put` in.
    pub(super) fn swap(&mut self, out: &[(u32, Piece)], put: &[(u32, Piece)]) {
        let rows: Vec<u32> = out.iter().map(|(row, _)| *row).collect();
        let (now, ids) = rebuilt(&self.now, &self.features, &rows, put);
        self.now = now;
        self.features = ids;
        let last = put.iter().map(|(_, piece)| piece.id + 1).max().unwrap_or(0);
        self.next_feature = self.next_feature.max(last);
    }

    /// The pieces of features as they are now, at their rows.
    fn pieces(&self, rows: &[usize]) -> Vec<(u32, Piece)> {
        let piece = |row: usize| (row as u32, self.now.piece(row, self.features[row]));
        rows.iter().map(|&row| piece(row)).collect()
    }

    /// The rows, each in the layer once, in rising order.
    fn check_rows(&self, rows: &[usize], fewest: usize) -> Result<Vec<usize>> {
        let count = self.now.len();
        if let Some(beyond) = rows.iter().find(|&&row| row >= count) {
            return Err(Error::new(format!(
                "there is no feature {beyond}: there are {count}"
            )));
        }
        let mut sorted = rows.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.len() < fewest {
            return Err(Error::new(match fewest {
                1 => "no features were given".to_owned(),
                _ => format!("at least {fewest} different features are needed"),
            }));
        }
        Ok(sorted)
    }

    /// Whether the features can take the pieces in place of those they replace.
    fn check_pieces(&self, out: &[(u32, Piece)], put: &[(u32, Piece)]) -> Result<()> {
        let removed: usize = out.iter().map(|(_, piece)| piece.memory()).sum();
        let added: usize = put.iter().map(|(_, piece)| piece.memory()).sum();
        let corners: usize = (put.iter())
            .flat_map(|(_, piece)| &piece.shapes)
            .flat_map(|shape| &shape.rings)
            .map(Vec::len)
            .sum();
        if self.now.corners.len() + corners >= u32::MAX as usize
            || self.now.memory() + added > MOST_MEMORY + removed
        {
            return Err(Error::new(format!(
                "the features would take more than {} MB of memory",
                MOST_MEMORY / (1024 * 1024)
            )));
        }
        Ok(())
    }

    /// Gives features other shapes, in the coordinates of the file.
    pub(super) fn reshape(
        &self,
        features: &[(usize, Vec<ShapeCorners>)],
    ) -> Result<(Option<Step>, VectorEdited)> {
        let rows: Vec<usize> = features.iter().map(|(row, _)| *row).collect();
        let sorted = self.check_rows(&rows, 1)?;
        if sorted.len() != rows.len() {
            return Err(Error::new("a feature was given its shapes twice"));
        }
        let mut out = self.pieces(&sorted);
        let mut put = out.clone();
        let mut changed = 0;
        for (row, shapes) in features {
            let shapes = joined(shapes.iter().map(checked).collect::<Result<_>>()?);
            let at = sorted.binary_search(row).expect("one of them");
            changed += usize::from(put[at].1.shapes != shapes);
            put[at].1.shapes = shapes;
        }
        // Those that stay as they are are no part of the step.
        let same: Vec<bool> = (out.iter().zip(&put))
            .map(|(old, new)| old.1.shapes == new.1.shapes)
            .collect();
        let mut index = 0;
        out.retain(|_| {
            index += 1;
            !same[index - 1]
        });
        let mut index = 0;
        put.retain(|_| {
            index += 1;
            !same[index - 1]
        });
        self.rows_step(out, put, changed)
    }

    /// Moves features by so much, in the units of the file.
    pub(super) fn shift(
        &self,
        features: &[usize],
        (east, north): (f64, f64),
    ) -> Result<(Option<Step>, VectorEdited)> {
        if !(east.is_finite() && north.is_finite()) {
            return Err(Error::new("features are moved by numbers"));
        }
        let sorted = self.check_rows(features, 1)?;
        let moved: Vec<(usize, Vec<ShapeCorners>)> = (sorted.iter())
            .map(|&row| {
                let mut shapes = self.now.shape_corners(row);
                for corner in shapes
                    .iter_mut()
                    .flat_map(|shape| &mut shape.rings)
                    .flatten()
                {
                    corner.x += east;
                    corner.y += north;
                }
                (row, shapes)
            })
            .collect();
        self.reshape(&moved)
    }

    /// Adds features at the end.
    pub(super) fn add(
        &self,
        features: &[super::NewFeature],
    ) -> Result<(Option<Step>, VectorEdited)> {
        if features.is_empty() {
            return Err(Error::new("no features were given"));
        }
        let columns = &self.now.info.columns;
        let mut rounded = 0;
        let mut put = Vec::with_capacity(features.len());
        for (index, feature) in features.iter().enumerate() {
            let shapes = joined(feature.shapes.iter().map(checked).collect::<Result<_>>()?);
            let mut values: Vec<Entries> = (columns.iter())
                .map(|column| Entries::empty(column.holds, 1))
                .collect();
            for (column, text) in &feature.values {
                self.check_column(*column)?;
                let (value, more) = self.typed(*column, text)?;
                rounded += more;
                values[*column] = value;
            }
            let piece = Piece {
                id: self.next_feature + index as u32,
                shapes,
                values,
                fid: NO_FID,
                look: NO_LOOK,
            };
            put.push(((self.now.len() + index) as u32, piece));
        }
        let (step, edited) = self.rows_step(Vec::new(), put, features.len())?;
        Ok((step, VectorEdited { rounded, ..edited }))
    }

    pub(super) fn remove(&self, features: &[usize]) -> Result<(Option<Step>, VectorEdited)> {
        let sorted = self.check_rows(features, 1)?;
        let count = sorted.len();
        self.rows_step(self.pieces(&sorted), Vec::new(), count)
    }

    /// Makes features one, with the shapes of all, in their order, and the values of the first, in whose place it is.
    pub(super) fn merge(&self, features: &[usize]) -> Result<(Option<Step>, VectorEdited)> {
        let sorted = self.check_rows(features, 2)?;
        let first = features[0];
        let out = self.pieces(&sorted);
        let mut merged = self.now.piece(first, self.features[first]);
        let mut seen = Vec::new();
        merged.shapes = joined(
            (features.iter())
                .filter(|row| {
                    let is_new = !seen.contains(*row);
                    seen.push(**row);
                    is_new
                })
                .flat_map(|&row| self.now.shape_corners(row))
                .collect(),
        );
        // Where the first is once the others are gone.
        let at = first - sorted.iter().filter(|&&row| row < first).count();
        let count = sorted.len();
        self.rows_step(out, vec![(at as u32, merged)], count)
    }

    fn rows_step(
        &self,
        out: Vec<(u32, Piece)>,
        put: Vec<(u32, Piece)>,
        changed: usize,
    ) -> Result<(Option<Step>, VectorEdited)> {
        if out.is_empty() && put.is_empty() {
            return Ok((None, VectorEdited::default()));
        }
        self.check_pieces(&out, &put)?;
        let edited = VectorEdited {
            changed,
            rounded: 0,
            is_different: true,
        };
        Ok((Some(Step::Rows { out, put }), edited))
    }

    /// What is typed in a column, as one entry of it, and whether it was rounded.
    pub(super) fn typed(&self, column: usize, value: &str) -> Result<(Entries, usize)> {
        let super::Column { name, holds, .. } = &self.now.info.columns[column];
        let typed = value.trim();
        let parsed = match holds {
            _ if value.is_empty() => crate::Value::Null,
            Holds::Text => crate::Value::Text(value.into()),
            Holds::Whole => match typed.parse::<i64>() {
                Ok(whole) => crate::Value::whole(whole),
                Err(_) => {
                    return Err(Error::new(format!(
                        "\"{}\" is not a whole number, which the column \"{}\" holds",
                        crate::error::printable(value),
                        crate::error::printable(name)
                    )));
                }
            },
            Holds::Number => match typed.parse::<f64>() {
                Ok(number) if number.is_finite() => crate::Value::Number(number),
                _ => {
                    return Err(Error::new(format!(
                        "\"{}\" is not a number, which the column \"{}\" holds",
                        crate::error::printable(value),
                        crate::error::printable(name)
                    )));
                }
            },
        };
        let mut values = Entries::empty(*holds, 0);
        let mut rounded = 0;
        values.push(*holds, parsed, &mut Texts::default(), &mut rounded)?;
        // A whole number typed is written as it is, not through a number with a fraction.
        if let (Holds::Whole, Ok(whole), Entries::Whole(all)) =
            (holds, typed.parse::<i64>(), &mut values)
        {
            all[0] = Some(whole);
        }
        Ok((values, rounded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Entry;
    use crate::features::{Shapes, VectorEdit};

    fn features() -> Features {
        let point = |x: f64| -> Shapes { vec![(ShapeKind::Points, vec![vec![(x, 0.0)]])] };
        let mut features =
            Features::from_shapes(None, &[point(0.0), point(1.0), point(2.0), point(3.0)]);
        features.set_columns_for_tests(&[
            (Some("roof"), Some(3), Some(2.5)),
            (Some("road"), Some(-7), None),
            (None, Some(12), Some(10.0)),
            (Some("well"), None, Some(0.5)),
        ]);
        features
    }

    fn names(features: &Features) -> Vec<Option<String>> {
        (0..features.len())
            .map(|row| match features.entry(row, 0) {
                Some(Entry::Text(text)) => Some(text.to_owned()),
                _ => None,
            })
            .collect()
    }

    fn named(all: &[Option<&str>]) -> Vec<Option<String>> {
        all.iter().map(|it| it.map(str::to_owned)).collect()
    }

    fn ring(corners: &[(f64, f64)]) -> Vec<FeatureCorner> {
        corners
            .iter()
            .map(|&(x, y)| FeatureCorner::at(x, y))
            .collect()
    }

    fn polygon(corners: &[(f64, f64)]) -> ShapeCorners {
        ShapeCorners {
            kind: ShapeKind::Polygon,
            rings: vec![ring(corners)],
        }
    }

    /// Everything the features hold, to compare them whole.
    fn whole(features: &Features) -> String {
        let rows = (0..features.len()).map(|row| {
            let values: Vec<_> = (0..features.info().columns.len())
                .map(|column| features.entry(row, column))
                .collect();
            format!("{:?} {values:?}", features.shape_corners(row))
        });
        let info = features.info();
        format!(
            "{} {} {:?} {:?} {:?}",
            rows.collect::<Vec<_>>().join("\n"),
            features.corner_heights().len(),
            (
                info.features,
                info.points,
                info.lines,
                info.polygons,
                info.corners,
                info.without_place
            ),
            info.extent,
            info.heights
        )
    }

    #[test]
    fn features_are_added_removed_and_merged_and_each_step_is_taken_back() {
        let start = features();
        let mut editing = VectorEditing::new(&start);
        let lake = NewFeature {
            shapes: vec![polygon(&[(10.0, 10.0), (12.0, 10.0), (12.0, 13.0)])],
            values: vec![(0, "lake".to_owned()), (1, "5".to_owned())],
        };
        let edited = editing
            .edit(&VectorEdit::Add {
                features: vec![lake],
            })
            .unwrap();
        assert_eq!((edited.changed, edited.is_different), (1, true));
        let now = editing.features();
        assert_eq!(
            (now.len(), now.info().points, now.info().polygons),
            (5, 4, 1)
        );
        assert_eq!(now.entry(4, 1), Some(Entry::Whole(5)));
        assert_eq!(now.entry(4, 2), None);
        // The outline is closed, as the reader closes them.
        assert_eq!(now.shape_corners(4)[0].rings[0].len(), 4);
        assert_eq!(
            editing.feature_origins(),
            [Some(0), Some(1), Some(2), Some(3), None]
        );
        let added = whole(editing.features());

        editing
            .edit(&VectorEdit::Remove {
                features: vec![3, 1],
            })
            .unwrap();
        assert_eq!(
            names(editing.features()),
            named(&[Some("roof"), None, Some("lake")])
        );
        assert_eq!(editing.feature_origins(), [Some(0), Some(2), None]);
        let removed = whole(editing.features());

        // The lake first: the merged feature has its values and its place, and the shapes of both.
        let edited = editing
            .edit(&VectorEdit::Merge {
                features: vec![2, 0],
            })
            .unwrap();
        assert_eq!(edited.changed, 2);
        let now = editing.features();
        assert_eq!(names(now), named(&[None, Some("lake")]));
        let kinds: Vec<ShapeKind> = now
            .shape_corners(1)
            .iter()
            .map(|shape| shape.kind)
            .collect();
        assert_eq!(kinds, [ShapeKind::Polygon, ShapeKind::Points]);
        assert_eq!((now.info().points, now.info().polygons), (2, 1));
        assert_eq!(editing.feature_origins(), [Some(2), None]);
        let merged = whole(editing.features());

        assert!(editing.undo());
        assert_eq!(whole(editing.features()), removed);
        assert!(editing.undo());
        assert_eq!(whole(editing.features()), added);
        assert!(editing.undo() && !editing.undo());
        assert_eq!(whole(editing.features()), whole(&start));
        assert!(editing.redo() && editing.redo() && editing.redo() && !editing.redo());
        assert_eq!(whole(editing.features()), merged);
        assert_eq!(editing.feature_origins(), [Some(2), None]);
    }

    #[test]
    fn shapes_are_given_and_moved_and_what_is_no_shape_is_refused_before_anything_changes() {
        let mut editing = VectorEditing::new(&features());
        let line = ShapeCorners {
            kind: ShapeKind::Line,
            rings: vec![ring(&[(0.0, 0.0), (4.0, 3.0)])],
        };
        let edited = (editing.edit(&VectorEdit::Reshape {
            features: vec![(0, vec![line.clone()])],
        }))
        .unwrap();
        assert_eq!(edited.changed, 1);
        assert_eq!(
            editing.features().shape_corners(0),
            std::slice::from_ref(&line)
        );
        assert_eq!(editing.features().info().lines, 1);
        // Its id stays: it is the feature read, with another shape.
        assert_eq!(
            editing.feature_origins(),
            [Some(0), Some(1), Some(2), Some(3)]
        );

        editing
            .edit(&VectorEdit::Move {
                features: vec![2, 1],
                by: (10.0, -5.0),
            })
            .unwrap();
        let corner = |row: usize| editing.features().shape_corners(row)[0].rings[0][0];
        assert_eq!(
            (corner(1).x, corner(1).y, corner(2).x, corner(3).x),
            (11.0, -5.0, 12.0, 3.0)
        );
        let before = whole(editing.features());

        let refused = |editing: &mut VectorEditing, edit: VectorEdit| {
            editing.edit(&edit).unwrap_err().to_string()
        };
        let thin = polygon(&[(0.0, 0.0), (1.0, 1.0), (0.0, 0.0), (1.0, 1.0)]);
        assert_eq!(
            refused(
                &mut editing,
                VectorEdit::Reshape {
                    features: vec![(1, vec![thin])]
                }
            ),
            "a polygon needs at least 3 corners in different places"
        );
        let short = ShapeCorners {
            kind: ShapeKind::Line,
            rings: vec![ring(&[(2.0, 2.0), (2.0, 2.0)])],
        };
        assert_eq!(
            refused(
                &mut editing,
                VectorEdit::Reshape {
                    features: vec![(1, vec![short])]
                }
            ),
            "a line needs at least 2 corners in different places"
        );
        let nowhere = ShapeCorners {
            kind: ShapeKind::Points,
            rings: vec![ring(&[(f64::NAN, 1.0)])],
        };
        assert_eq!(
            refused(
                &mut editing,
                VectorEdit::Add {
                    features: vec![NewFeature {
                        shapes: vec![nowhere],
                        values: vec![]
                    }]
                }
            ),
            "a corner at NaN, 1 is not a place"
        );
        assert_eq!(
            refused(
                &mut editing,
                VectorEdit::Remove {
                    features: vec![1, 4]
                }
            ),
            "there is no feature 4: there are 4"
        );
        assert_eq!(
            refused(
                &mut editing,
                VectorEdit::Merge {
                    features: vec![2, 2]
                }
            ),
            "at least 2 different features are needed"
        );
        let typed = NewFeature {
            shapes: vec![],
            values: vec![(1, "many".to_owned())],
        };
        assert_eq!(
            refused(
                &mut editing,
                VectorEdit::Add {
                    features: vec![typed]
                }
            ),
            "\"many\" is not a whole number, which the column \"count\" holds"
        );
        assert_eq!(
            refused(
                &mut editing,
                VectorEdit::Move {
                    features: vec![0],
                    by: (f64::INFINITY, 0.0)
                }
            ),
            "features are moved by numbers"
        );
        assert_eq!(whole(editing.features()), before);

        // Giving a feature the shapes it has is no step.
        let same = editing.features().shape_corners(0);
        let edited = editing
            .edit(&VectorEdit::Reshape {
                features: vec![(0, same)],
            })
            .unwrap();
        assert!(!edited.is_different);
        assert!(editing.undo() && editing.undo() && !editing.undo());
    }

    #[test]
    fn a_corner_is_moved_put_on_an_edge_with_the_height_between_and_taken_out_keeping_outlines_closed()
     {
        let high = |x: f64, y: f64, height: f64| FeatureCorner {
            height,
            ..FeatureCorner::at(x, y)
        };
        let mut field = ShapeCorners {
            kind: ShapeKind::Polygon,
            rings: vec![vec![
                high(0.0, 0.0, 10.0),
                high(4.0, 0.0, 20.0),
                high(4.0, 4.0, 30.0),
                high(0.0, 0.0, 10.0),
            ]],
        };
        let places = |shape: &ShapeCorners| -> Vec<(f64, f64)> {
            shape.rings[0].iter().map(|it| (it.x, it.y)).collect()
        };
        // The first corner of an outline is also its last.
        assert!(field.move_corner(0, 3, (-1.0, 0.0)));
        assert_eq!(
            places(&field),
            [(-1.0, 0.0), (4.0, 0.0), (4.0, 4.0), (-1.0, 0.0)]
        );
        assert_eq!(field.rings[0][0].height, 10.0);
        assert!(field.insert_corner(0, 1, 0.25, (4.0, 1.0)));
        assert_eq!(field.rings[0][2].height, 22.5);
        assert!(field.rings[0][2].above_ground.is_nan());
        assert!(!field.insert_corner(0, 4, 0.5, (9.0, 9.0)));
        assert!(field.remove_corner(0, 0));
        assert_eq!(
            places(&field),
            [(4.0, 0.0), (4.0, 1.0), (4.0, 4.0), (4.0, 0.0)]
        );
        assert!(
            field.remove_corner(0, 1)
                && !field.remove_corner(0, 9)
                && !field.move_corner(1, 0, (0.0, 0.0))
        );
        let edited = VectorEditing::new(&features()).edit(&VectorEdit::Reshape {
            features: vec![(0, vec![field])],
        });
        assert_eq!(
            edited.unwrap_err().to_string(),
            "a polygon needs at least 3 corners in different places"
        );

        let mut wells = ShapeCorners {
            kind: ShapeKind::Points,
            rings: vec![ring(&[(1.0, 1.0)]), ring(&[(2.0, 2.0)])],
        };
        assert!(!wells.insert_corner(0, 0, 0.5, (1.5, 1.5)));
        assert!(wells.remove_corner(0, 0));
        assert_eq!(wells.rings, [ring(&[(2.0, 2.0)])]);
    }

    #[test]
    fn heights_given_to_new_corners_go_with_them_and_go_when_the_step_is_undone() {
        let mut editing = VectorEditing::new(&features());
        assert!(editing.features().corner_heights().is_empty());
        let mut high = ring(&[(5.0, 5.0)]);
        high[0].height = 312.5;
        let point = ShapeCorners {
            kind: ShapeKind::Points,
            rings: vec![high],
        };
        editing
            .edit(&VectorEdit::Reshape {
                features: vec![(2, vec![point])],
            })
            .unwrap();
        let now = editing.features();
        assert_eq!(now.info().heights, Some((312.5, 312.5)));
        assert_eq!(now.heights(2), Some((312.5, 312.5)));
        assert_eq!(now.heights(1), None);
        assert_eq!(now.corner_heights().len(), now.info().corners);
        assert!(editing.undo());
        assert!(editing.features().corner_heights().is_empty());
        assert_eq!(editing.features().info().heights, None);
    }
}
