//! Tools that make one feature of several: dissolving them, and the hulls around them.

use std::collections::HashMap;

use geo::algorithm::concave_hull::ConcaveHullOptions;
use geo::{ConcaveHull, ConvexHull, MultiPoint, MultiPolygon, Point, unary_union};

use super::{Parts, ShapesMade, each_row, finished, guarded, polygon_shapes, rows_of};
use crate::error::{Error, Result};
use crate::features::{Entry, Features, MadeFeature, ShapeCorners, ShapeKind};
use crate::job::OnProgress;

/// Which features go together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grouping {
    /// Each one on its own.
    Each,
    /// All of them as one.
    All,
    /// Those with the same values in these columns, counted from 0. Features without a value are a group of their own.
    By(Vec<usize>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hull {
    Convex,
    /// The concavity of `geo`, which goes with the hull's edges against the shortest of them: 2 makes a tight hull, a smaller
    /// one a tighter one, and a larger one a hull nearer to the convex one.
    Concave(f64),
}

/// A value as it goes into the key of a group: numbers by their bits, so that they can be compared.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    None,
    Text(String),
    Whole(i64),
    Number(u64),
}

impl Features {
    /// The features of `among`, or all, in groups as they first come, each in the order they come in.
    fn grouped(&self, rows: &[usize], grouping: &Grouping) -> Result<Vec<Vec<usize>>> {
        let columns = match grouping {
            Grouping::Each => return Ok(rows.iter().map(|&row| vec![row]).collect()),
            Grouping::All => &[][..],
            Grouping::By(columns) => columns.as_slice(),
        };
        let count = self.info().columns.len();
        if let Some(beyond) = columns.iter().find(|&&column| column >= count) {
            return Err(Error::new(format!(
                "there is no column {beyond}: there are {count}"
            )));
        }
        let key = |row: usize| -> Vec<Key> {
            (columns.iter())
                .map(|&column| match self.entry(row, column) {
                    None => Key::None,
                    Some(Entry::Text(text)) => Key::Text(text.to_owned()),
                    Some(Entry::Whole(whole)) => Key::Whole(whole),
                    // 0.0 and -0.0 are the same value.
                    Some(Entry::Number(number)) => Key::Number((number + 0.0).to_bits()),
                })
                .collect()
        };
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut found: HashMap<Vec<Key>, usize> = HashMap::new();
        for &row in rows {
            let next = groups.len();
            let group = *found.entry(key(row)).or_insert(next);
            match group == next {
                true => groups.push(vec![row]),
                false => groups[group].push(row),
            }
        }
        Ok(groups)
    }

    /// One feature for each value of the columns, or one of all when there are none, with the values of the first feature of
    /// each. Polygons are joined where they touch or overlap, and lose their heights; lines and points are gathered as they
    /// are, with theirs.
    pub fn dissolve(
        &self,
        columns: &[usize],
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        let grouping = match columns.is_empty() {
            true => Grouping::All,
            false => Grouping::By(columns.to_vec()),
        };
        let groups = self.grouped(&rows, &grouping)?;
        let indices: Vec<usize> = (0..groups.len()).collect();
        let made = each_row(
            &indices,
            on_progress,
            || Ok(()),
            |(), index| {
                let group = &groups[index];
                guarded(group[0], || self.dissolved(group))
            },
        )?;
        finished(self, made, groups.len())
    }

    fn dissolved(&self, group: &[usize]) -> Result<MadeFeature> {
        let mut polygons = Vec::new();
        let mut others: Vec<ShapeCorners> = Vec::new();
        for &row in group {
            for shape in self.shape_corners(row) {
                match shape.kind {
                    ShapeKind::Polygon => polygons.push(shape),
                    ShapeKind::Line | ShapeKind::Points => others.push(shape),
                }
            }
        }
        let mut shapes = match polygons.is_empty() {
            true => Vec::new(),
            false => {
                let each: Vec<MultiPolygon> = (polygons.iter())
                    .map(|shape| Parts::of(std::slice::from_ref(shape)).polygons)
                    .collect();
                polygon_shapes(&unary_union(&each))
            }
        };
        shapes.extend(others);
        Ok(MadeFeature {
            from: group[0],
            shapes,
        })
    }

    /// The hull around the corners of each group of features, as a polygon with the values of the first feature of the group.
    /// A group whose corners lie on one line, or are fewer than three, has none: it is left out and counted.
    pub fn hulls(
        &self,
        hull: Hull,
        grouping: &Grouping,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        if let Hull::Concave(concavity) = hull
            && !(concavity.is_finite() && concavity > 0.0)
        {
            return Err(Error::new("the concavity must be a number above 0"));
        }
        let rows = rows_of(self, among)?;
        let groups = self.grouped(&rows, grouping)?;
        let indices: Vec<usize> = (0..groups.len()).collect();
        let made = each_row(
            &indices,
            on_progress,
            || Ok(()),
            |(), index| {
                let group = &groups[index];
                guarded(group[0], || Ok(self.hull_of(group, hull)))
            },
        )?;
        finished(self, made, groups.len())
    }

    fn hull_of(&self, group: &[usize], hull: Hull) -> MadeFeature {
        let corners: Vec<Point> = (group.iter())
            .flat_map(|&row| self.shape_corners(row))
            .flat_map(|shape| shape.rings.into_iter().flatten())
            .map(|corner| Point::new(corner.x + 0.0, corner.y + 0.0))
            .collect();
        let corners = MultiPoint(corners);
        let polygon = match hull {
            Hull::Convex => corners.convex_hull(),
            Hull::Concave(concavity) => corners
                .concave_hull_with_options(ConcaveHullOptions::default().concavity(concavity)),
        };
        MadeFeature {
            from: group[0],
            shapes: polygon_shapes(&MultiPolygon(vec![polygon])),
        }
    }
}
