//! How the features of one layer lie against those of another: the tests of select and join by location, by `geo`'s DE-9IM.

use geo::{BoundingRect, PreparedGeometry, Relate, relate::IntersectionMatrix};

use super::pairing::{Other, geometry};
use super::{Parts, each_row, placed, rows_of};
use crate::crs::Crs;
use crate::error::{Error, Result};
use crate::features::Features;
use crate::job::OnProgress;

/// How a feature lies against a feature of another layer, as GEOS and QGIS name the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Relation {
    /// They have at least one point in common.
    Intersects,
    /// They meet, but only on their outlines or the ends of lines.
    Touches,
    /// The feature lies inside the other's: a point on its outline does not.
    Within,
    /// The other's feature lies inside this one.
    Contains,
    /// A line crosses the other's line, or runs from the inside of a polygon to its outside.
    Crosses,
    /// Of the same kind, they share part of their inside, and each has a part the other has not.
    Overlaps,
    /// They cover the same place, whatever their corners.
    Equals,
    /// No point in common with any of the other's features.
    Apart,
}

impl Relation {
    pub const ALL: [Relation; 8] = [
        Relation::Intersects,
        Relation::Touches,
        Relation::Within,
        Relation::Contains,
        Relation::Crosses,
        Relation::Overlaps,
        Relation::Equals,
        Relation::Apart,
    ];

    /// Whether two features of this matrix pass the test. [`Relation::Apart`] is about all of the other's features, so it
    /// is never passed by one.
    pub(super) fn passed(self, matrix: &IntersectionMatrix) -> bool {
        match self {
            Relation::Intersects => matrix.is_intersects(),
            Relation::Touches => matrix.is_touches(),
            Relation::Within => matrix.is_within(),
            Relation::Contains => matrix.is_contains(),
            Relation::Crosses => matrix.is_crosses(),
            Relation::Overlaps => matrix.is_overlaps(),
            Relation::Equals => matrix.is_equal_topo(),
            Relation::Apart => false,
        }
    }
}

impl Features {
    /// The rows of `among`, or all, in their order, whose features pass one of the tests against a feature of `other` (those of
    /// `other_among`, or all), which is taken into the coordinate system of this layer first.
    pub fn related(
        &self,
        tests: &[Relation],
        other: &Features,
        among: Option<&[usize]>,
        other_among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<Vec<usize>> {
        if tests.is_empty() {
            return Err(Error::new(
                "say how the features must lie against the other's",
            ));
        }
        let rows = rows_of(self, among)?;
        // Taking the other into this system is about as much work as testing.
        let other = Other::of(self, other, other_among, &mut |done| {
            on_progress(done / 2.0)
        })?;
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        let is_apart = tests.contains(&Relation::Apart);
        let tests: Vec<Relation> = (tests.iter().copied())
            .filter(|&test| test != Relation::Apart)
            .collect();
        let passed = each_row(
            &rows,
            &mut |done| on_progress(0.5 + done / 2.0),
            || Ok(()),
            |(), row| {
                let shape = geometry(Parts::of(&placed(self, row, in_degrees)));
                let Some(bounds) = shape.bounding_rect() else {
                    return Ok(is_apart);
                };
                let prepared = PreparedGeometry::from(&shape);
                let mut meets_one = false;
                for place in other.near(bounds) {
                    let matrix = prepared.relate(other.shape(place));
                    meets_one |= matrix.is_intersects();
                    if tests.iter().any(|test| test.passed(&matrix)) {
                        return Ok(true);
                    }
                    if meets_one && tests.is_empty() {
                        return Ok(false);
                    }
                }
                Ok(is_apart && !meets_one)
            },
        )?;
        Ok((rows.into_iter().zip(passed))
            .filter_map(|(row, passed)| passed.then_some(row))
            .collect())
    }
}
