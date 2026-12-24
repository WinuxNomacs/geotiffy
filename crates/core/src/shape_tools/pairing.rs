//! The other layer of a tool that takes two: in the coordinate system of the first, with its shapes as `geo` takes them, and
//! an index of where they lie, so that each feature of the first is tested only against those of the other near it.

use geo::{BoundingRect, Geometry, GeometryCollection, Rect};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use super::{Parts, rows_of};
use crate::crs::Conversion;
use crate::error::{Error, Result};
use crate::features::Features;
use crate::job::OnProgress;

/// The features of the other layer that a tool uses.
pub(crate) struct Other {
    /// In the coordinate system of the first layer.
    #[expect(
        dead_code,
        reason = "the overlay and joins of the next steps take the values of the other's features"
    )]
    pub(crate) features: Features,
    /// The rows of `features` that the tool uses, in their order.
    rows: Vec<usize>,
    /// The shape of each of `rows`, in their order.
    shapes: Vec<Geometry>,
    /// Where each of `rows` lies, by its place in `rows`. A feature without corners is not in it.
    index: RTree<GeomWithData<Rectangle<[f64; 2]>, usize>>,
}

impl Other {
    /// The features of `other` that `among` names, or all, taken into the coordinate system of `first`. Fails when one of the
    /// two has a coordinate system and the other has none, since where its features lie cannot be known.
    pub(crate) fn of(
        first: &Features,
        other: &Features,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<Other> {
        let rows = rows_of(other, among)?;
        let (features, rows) = match (&first.info().crs, &other.info().crs) {
            (Some(to), Some(from)) => match Conversion::between(from, to)? {
                Some(_) => {
                    let made = other.reproject(to, Some(&rows), on_progress)?.features;
                    let rows = (0..made.len()).collect();
                    (made, rows)
                }
                None => (other.clone(), rows),
            },
            (None, None) => (other.clone(), rows),
            (Some(_), None) => {
                return Err(Error::new(
                    "the other layer has no coordinate system and the first has one: say which it is in first",
                ));
            }
            (None, Some(_)) => {
                return Err(Error::new(
                    "the first layer has no coordinate system and the other has one: say which it is in first",
                ));
            }
        };
        let shapes: Vec<Geometry> = (rows.iter())
            .map(|&row| geometry(Parts::of(&features.shape_corners(row))))
            .collect();
        let boxes = (shapes.iter().enumerate())
            .filter_map(|(place, shape)| {
                let bounds = shape.bounding_rect()?;
                Some(GeomWithData::new(rectangle(bounds), place))
            })
            .collect();
        Ok(Other {
            features,
            rows,
            shapes,
            index: RTree::bulk_load(boxes),
        })
    }

    /// The places in [`Other::rows`] of the features whose bounds meet these, edges that only touch included, in no order.
    pub(crate) fn near(&self, bounds: Rect) -> impl Iterator<Item = usize> + '_ {
        let envelope = AABB::from_corners(
            [bounds.min().x, bounds.min().y],
            [bounds.max().x, bounds.max().y],
        );
        (self.index.locate_in_envelope_intersecting(envelope)).map(|found| found.data)
    }

    /// The row in [`Other::features`] of the feature at this place.
    #[expect(
        dead_code,
        reason = "the overlay and joins of the next steps take the values of the other's features"
    )]
    pub(crate) fn row(&self, place: usize) -> usize {
        self.rows[place]
    }

    /// The shape of the feature at this place.
    pub(crate) fn shape(&self, place: usize) -> &Geometry {
        &self.shapes[place]
    }
}

/// The shapes of a feature as one of `geo`: of one kind as that kind, of several as a collection of them, of none as an
/// empty collection.
pub(crate) fn geometry(parts: Parts) -> Geometry {
    let mut kinds: Vec<Geometry> = Vec::with_capacity(3);
    if !parts.points.0.is_empty() {
        kinds.push(parts.points.into());
    }
    if !parts.lines.0.is_empty() {
        kinds.push(parts.lines.into());
    }
    if !parts.polygons.0.is_empty() {
        kinds.push(parts.polygons.into());
    }
    match kinds.len() {
        1 => kinds.pop().expect("there is one"),
        _ => Geometry::GeometryCollection(GeometryCollection(kinds)),
    }
}

fn rectangle(bounds: Rect) -> Rectangle<[f64; 2]> {
    Rectangle::from_corners(
        [bounds.min().x, bounds.min().y],
        [bounds.max().x, bounds.max().y],
    )
}
