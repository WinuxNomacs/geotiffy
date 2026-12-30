//! Shapes made from the shapes of features, with `geo`. The shapes of a feature become those of `geo` here and come back
//! here, so that nothing else in the engine uses it. Each call into it is guarded: it panics on some shapes (its issues #1663
//! and #1578), and a panic is a message that names the feature, never a crash.

use std::collections::HashMap;
use std::num::NonZero;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::{ptr, thread};

use gdal::spatial_ref::{AxisMappingStrategy, SpatialRef};
use geo::orient::Direction;
use geo::{Coord, LineString, MultiLineString, MultiPoint, MultiPolygon, Orient, Point, Polygon};

use crate::compute::join_all;
use crate::crs::{Conversion, Crs};
use crate::error::{Error, Result};
use crate::features::{FeatureCorner, Features, ShapeCorners, ShapeKind};
use crate::job::{OnProgress, report};

mod buffer;
mod checking;
mod conversions;
mod densities;
mod distances;
mod from_raster;
mod groups;
mod interpolation;
mod joins;
mod lines;
mod location;
mod noding;
mod on_pixels;
mod overlay;
mod pairing;
mod polygon_statistics;
mod rasterize;
mod simplify;
mod triangulated;

pub use buffer::{Buffering, Corners, Ends};
pub use checking::ShapeProblem;
pub use densities::{Density, MadeDensity};
pub use distances::DistanceToFeatures;
pub use from_raster::{Draped, Draping, PointsValued, ValuesAt};
pub use groups::{Grouping, Hull};
pub use interpolation::{Interpolated, Interpolating, Interpolation, MOST_NEAREST, PointValues};
pub use joins::{ColumnJoin, LocationJoin, Matches, Nearest};
pub use location::Relation;
pub use overlay::Overlay;
pub use polygon_statistics::{
    MOST_FOR_MEDIANS, MOST_SHARES, PolygonStatistic, PolygonsSummed, StatisticsIn,
};
pub use rasterize::{FeatureValues, Overlap, Rasterized, Rasterizing};
pub use triangulated::VORONOI_MARGIN;

/// How many features a thread takes at a time. Progress is said, and a stop is heard, after each round of them.
const SHARE: usize = 256;

/// What a tool made: a new layer, and how many of the features it worked on gave nothing, such as a polygon that a negative
/// buffer made vanish.
#[derive(Debug, Clone)]
pub struct ShapesMade {
    pub features: Features,
    pub left_out: usize,
}

/// The rows to work on: those of `among` in their order, or all.
fn rows_of(features: &Features, among: Option<&[usize]>) -> Result<Vec<usize>> {
    match among {
        Some(among) => match among.iter().find(|&&row| row >= features.len()) {
            Some(beyond) => Err(Error::new(format!(
                "there is no feature {beyond}: there are {}",
                features.len()
            ))),
            None => Ok(among.to_vec()),
        },
        None => Ok((0..features.len()).collect()),
    }
}

/// The new layer of features made, and how many of `wanted` gave none.
fn finished(
    features: &Features,
    made: Vec<crate::features::MadeFeature>,
    wanted: usize,
) -> Result<ShapesMade> {
    let features = features.made(made)?;
    Ok(ShapesMade {
        left_out: wanted.saturating_sub(features.len()),
        features,
    })
}

/// A distance a tool is given: a number other than 0.
fn check_distance(distance: f64, what: &str) -> Result<()> {
    match distance.is_finite() && distance != 0.0 {
        true => Ok(()),
        false => Err(Error::new(format!("{what} must be a number other than 0"))),
    }
}

/// The shapes of one feature, by kind, as `geo` takes them.
#[derive(Debug, Clone)]
pub(crate) struct Parts {
    pub(crate) points: MultiPoint,
    pub(crate) lines: MultiLineString,
    pub(crate) polygons: MultiPolygon,
}

impl Parts {
    /// Heights are left behind: `geo` is flat. The outlines of polygons turn counter-clockwise and their holes clockwise,
    /// whichever way a file has them, since a union in `geo` takes the way the first one turns for all of them. A polygon whose
    /// rings cross themselves or each other, or with a hole that is not inside it, is taken as those that it covers, since `geo` would lose parts of it.
    pub(crate) fn of(shapes: &[ShapeCorners]) -> Parts {
        let mut parts = Parts::as_they_are(shapes);
        if parts.polygons.0.iter().any(checking::is_tangled) {
            parts.polygons = MultiPolygon(
                (parts.polygons.0.into_iter())
                    .flat_map(|polygon| match checking::is_tangled(&polygon) {
                        true => checking::mended(&polygon).0,
                        false => vec![polygon],
                    })
                    .collect(),
            );
        }
        parts
    }

    /// The same, with polygons that cross themselves as they are.
    pub(crate) fn as_they_are(shapes: &[ShapeCorners]) -> Parts {
        let line = |ring: &[FeatureCorner]| LineString::new(ring.iter().map(coord).collect());
        let mut parts = Parts {
            points: MultiPoint(Vec::new()),
            lines: MultiLineString(Vec::new()),
            polygons: MultiPolygon(Vec::new()),
        };
        for shape in shapes {
            match shape.kind {
                ShapeKind::Points => {
                    (parts.points.0).extend(shape.rings.iter().flatten().map(|it| Point(coord(it))))
                }
                ShapeKind::Line => (parts.lines.0).extend(shape.rings.iter().map(|it| line(it))),
                ShapeKind::Polygon => {
                    if let Some((outline, holes)) = shape.rings.split_first() {
                        let holes = holes.iter().map(|it| line(it)).collect();
                        let polygon = Polygon::new(line(outline), holes);
                        parts.polygons.0.push(polygon.orient(Direction::Default));
                    }
                }
            }
        }
        parts
    }
}

/// `geo` panics on -0.0 in places, which is the same place as 0.0.
fn coord(corner: &FeatureCorner) -> Coord {
    Coord {
        x: corner.x + 0.0,
        y: corner.y + 0.0,
    }
}

fn corners(line: &LineString) -> Vec<FeatureCorner> {
    (line.0.iter())
        .map(|it| FeatureCorner::at(it.x, it.y))
        .collect()
}

/// The polygons as shapes of a feature, without heights. A hole too small to be one is left out.
pub(crate) fn polygon_shapes(polygons: &MultiPolygon) -> Vec<ShapeCorners> {
    (polygons.0.iter())
        .map(|polygon| {
            let holes = (polygon.interiors().iter()).filter(|hole| hole.0.len() >= 4);
            ShapeCorners {
                kind: ShapeKind::Polygon,
                rings: (std::iter::once(polygon.exterior()).chain(holes))
                    .map(corners)
                    .collect(),
            }
        })
        .collect()
}

/// The points as one shape of a feature, without heights. None for no points.
pub(crate) fn point_shapes(points: &[Point]) -> Vec<ShapeCorners> {
    match points.is_empty() {
        true => Vec::new(),
        false => vec![ShapeCorners {
            kind: ShapeKind::Points,
            rings: points
                .iter()
                .map(|it| vec![FeatureCorner::at(it.x(), it.y())])
                .collect(),
        }],
    }
}

/// The shapes of a feature, for a comparison of where they lie with others. In degrees, all longitudes are from -180 to 180.
pub(crate) fn placed(features: &Features, row: usize, in_degrees: bool) -> Vec<ShapeCorners> {
    let shapes = features.shape_corners(row);
    match in_degrees {
        true => overlay::in_the_world(shapes),
        false => shapes,
    }
}

/// Does the work on a feature, and makes a panic in it a message that names the feature.
pub(crate) fn guarded<T>(feature: usize, work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        Err(Error::new(format!(
            "the operation failed on feature {feature}"
        )))
    })
}

/// Does the work on each of the rows, in their order, in threads of their own. Each thread starts with a state of its own
/// (a coordinate system cannot be shared between threads), and the threads are joined as the rule for waiting says.
pub(crate) fn each_row<S, T: Send>(
    rows: &[usize],
    on_progress: OnProgress,
    start: impl Fn() -> Result<S> + Sync,
    work: impl Fn(&mut S, usize) -> Result<T> + Sync,
) -> Result<Vec<T>> {
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    let (start, work) = (&start, &work);
    let mut made = Vec::with_capacity(rows.len());
    report(on_progress, 0, rows.len())?;
    for (round, rows_now) in rows.chunks(threads * SHARE).enumerate() {
        let shares = thread::scope(|scope| {
            let threads = (rows_now.chunks(SHARE))
                .map(|share| {
                    scope.spawn(move || -> Result<Vec<T>> {
                        let mut state = start()?;
                        (share.iter())
                            .map(|&row| guarded(row, || work(&mut state, row)))
                            .collect()
                    })
                })
                .collect();
            join_all(threads)
        });
        for share in shares {
            made.extend(share?);
        }
        report(
            on_progress,
            round * threads * SHARE + rows_now.len(),
            rows.len(),
        )?;
    }
    Ok(made)
}

/// Where distances in metres are measured for a layer in longitudes and latitudes: in an azimuthal equidistant projection
/// around the middle of the degree of longitude and latitude that a feature has its middle in. Across, its scale is c / sin c
/// at an angle c from its middle, so that it is true to 0.004% at 100 km from it, and to 0.1% at 500 km.
pub(crate) struct Local {
    geographic: SpatialRef,
    near: HashMap<(i32, i32), Near>,
}

struct Near {
    middle: (f64, f64),
    into: Conversion,
    back: Conversion,
}

/// The degree that a feature lies in, which says which projection it was taken into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Degree((i32, i32));

impl Local {
    /// `None` when the coordinates are already in a unit of length, or say nothing of what they are.
    pub(crate) fn of(crs: Option<&Crs>) -> Result<Option<Local>> {
        match crs.filter(|crs| crs.is_geographic()) {
            Some(crs) => Ok(Some(Local {
                geographic: crs.reference()?,
                near: HashMap::new(),
            })),
            None => Ok(None),
        }
    }

    /// Takes the shapes into the projection around their middle, in metres.
    pub(crate) fn in_metres(&mut self, shapes: &mut [ShapeCorners]) -> Result<Degree> {
        let mut places = places_of(shapes);
        let Some(&(first, _)) = places.first() else {
            return Ok(Degree((0, 0)));
        };
        // Across the 180th meridian, the longitudes go on past it.
        for place in &mut places {
            place.0 = first + wrapped(place.0 - first);
        }
        let (mut west, mut east, mut south, mut north) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, y) in &places {
            (west, east, south, north) = (west.min(x), east.max(x), south.min(y), north.max(y));
        }
        let middle = ((west + east) / 2.0, (south + north) / 2.0);
        let degree = Degree((
            wrapped(middle.0).floor() as i32,
            middle.1.clamp(-89.5, 89.5).floor() as i32,
        ));
        let near = self.near(degree)?;
        near.into.convert(&mut places);
        put_back(shapes, &places)
            .then_some(degree)
            .ok_or_else(|| Error::new("a corner cannot be measured in metres"))
    }

    /// Takes the shapes into the projection of a degree that [`Local::in_metres`] gave for others, so that they can be
    /// measured against those.
    pub(crate) fn in_metres_of(
        &mut self,
        degree: Degree,
        shapes: &mut [ShapeCorners],
    ) -> Result<()> {
        let near = self.near(degree)?;
        let middle = near.middle.0;
        let mut places = places_of(shapes);
        for place in &mut places {
            place.0 = middle + wrapped(place.0 - middle);
        }
        near.into.convert(&mut places);
        put_back(shapes, &places)
            .then_some(())
            .ok_or_else(|| Error::new("a corner cannot be measured in metres"))
    }

    /// Takes the shapes from the projection of a degree back into longitudes and latitudes, the longitudes as near to the
    /// middle of the degree as they lie, also when that passes the 180th meridian.
    pub(crate) fn back_to_degrees(
        &mut self,
        degree: Degree,
        shapes: &mut [ShapeCorners],
    ) -> Result<()> {
        let near = self.near(degree)?;
        let mut places = places_of(shapes);
        near.back.convert(&mut places);
        let middle = near.middle.0;
        for place in &mut places {
            place.0 = middle + wrapped(place.0 - middle);
        }
        put_back(shapes, &places)
            .then_some(())
            .ok_or_else(|| Error::new("a corner made in metres has no longitude and latitude"))
    }

    fn near(&mut self, degree: Degree) -> Result<&Near> {
        if !self.near.contains_key(&degree.0) {
            let (x, y) = degree.0;
            let middle = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let projected = equidistant(&self.geographic, middle)?;
            let near = Near {
                middle,
                into: Conversion::from_to(&self.geographic, &projected)?,
                back: Conversion::from_to(&projected, &self.geographic)?,
            };
            self.near.insert(degree.0, near);
        }
        Ok(&self.near[&degree.0])
    }
}

/// From -180 to 180.
fn wrapped(degrees: f64) -> f64 {
    degrees - 360.0 * (degrees / 360.0).round()
}

fn places_of(shapes: &[ShapeCorners]) -> Vec<(f64, f64)> {
    (shapes.iter())
        .flat_map(|shape| shape.rings.iter().flatten())
        .map(|corner| (corner.x, corner.y))
        .collect()
}

/// Whether every place is a real one.
fn put_back(shapes: &mut [ShapeCorners], places: &[(f64, f64)]) -> bool {
    let corners = shapes
        .iter_mut()
        .flat_map(|shape| shape.rings.iter_mut().flatten());
    for (corner, &(x, y)) in corners.zip(places) {
        (corner.x, corner.y) = (x, y);
    }
    places.iter().all(|(x, y)| x.is_finite() && y.is_finite())
}

/// The azimuthal equidistant projection around a longitude and latitude, on the datum of the geographic system.
fn equidistant(geographic: &SpatialRef, (longitude, latitude): (f64, f64)) -> Result<SpatialRef> {
    let wrong = || Error::new("cannot measure in metres around a feature");
    // SAFETY: the handle is released below, after `from_c_obj` has made a copy of it, and `geographic` outlives the call.
    let made = unsafe {
        let handle = gdal_sys::OSRNewSpatialReference(ptr::null());
        if handle.is_null() {
            return Err(wrong());
        }
        let none = gdal_sys::OGRErr::OGRERR_NONE;
        let is_made = gdal_sys::OSRCopyGeogCSFrom(handle, geographic.to_c_hsrs()) == none
            && gdal_sys::OSRSetAE(handle, latitude, longitude, 0.0, 0.0) == none;
        let made = is_made.then(|| SpatialRef::from_c_obj(handle));
        gdal_sys::OSRRelease(handle);
        made
    };
    let mut made = made.ok_or_else(wrong)?.map_err(|_| wrong())?;
    made.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    Ok(made)
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;

    use geo::{Distance, Geodesic};

    use super::*;

    fn shape(kind: ShapeKind, rings: &[&[(f64, f64)]]) -> ShapeCorners {
        ShapeCorners {
            kind,
            rings: (rings.iter())
                .map(|ring| ring.iter().map(|&(x, y)| FeatureCorner::at(x, y)).collect())
                .collect(),
        }
    }

    fn line_shapes(lines: &MultiLineString) -> Vec<ShapeCorners> {
        (lines.0.iter())
            .map(|line| ShapeCorners {
                kind: ShapeKind::Line,
                rings: vec![corners(line)],
            })
            .collect()
    }

    fn go_on(_: f64) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    #[test]
    fn shapes_go_into_geo_and_come_back_the_same_without_minus_zero() {
        let outline: &[(f64, f64)] = &[
            (-0.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (-0.0, 0.0),
        ];
        // Turning as they come out of `geo`: the outline counter-clockwise, the hole clockwise.
        let hole: &[(f64, f64)] = &[(2.0, 2.0), (4.0, 4.0), (4.0, 2.0), (2.0, 2.0)];
        let shapes = [
            shape(ShapeKind::Polygon, &[outline, hole]),
            shape(ShapeKind::Line, &[&[(0.0, -0.0), (5.0, 5.0)]]),
            shape(ShapeKind::Points, &[&[(1.0, 1.0)], &[(2.0, 2.0)]]),
        ];
        let parts = Parts::of(&shapes);
        let polygons = polygon_shapes(&parts.polygons);
        let lines = line_shapes(&parts.lines);
        let points = point_shapes(&parts.points.0);
        assert_eq!([polygons.as_slice(), &lines, &points].concat(), shapes);
        let all = [polygons, lines].concat();
        let signs = all.iter().flat_map(|it| it.rings.iter().flatten());
        assert!(
            signs.clone().all(|corner| !corner.x.is_sign_negative()),
            "{all:?}"
        );
        assert!(
            signs.clone().all(|corner| !corner.y.is_sign_negative()),
            "{all:?}"
        );
    }

    #[test]
    fn a_hole_too_small_to_be_one_is_left_out_of_a_polygon_made() {
        let outline = LineString::from(vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 0.0)]);
        let hole = LineString::from(vec![(1.0, 1.0), (2.0, 1.0), (1.0, 1.0)]);
        let made = polygon_shapes(&MultiPolygon(vec![Polygon::new(outline, vec![hole])]));
        assert_eq!(made[0].rings.len(), 1, "{made:?}");
    }

    #[test]
    fn a_panic_in_the_work_on_a_feature_is_a_message_that_names_it() {
        let rows: Vec<usize> = (0..1000).collect();
        let failed = each_row(
            &rows,
            &mut go_on,
            || Ok(()),
            |(), row| match row {
                700 => panic!("as geo does"),
                _ => Ok(row),
            },
        );
        let error = failed.expect_err("a panic is an error");
        assert_eq!(error.to_string(), "the operation failed on feature 700");
    }

    #[test]
    fn the_work_on_each_row_comes_back_in_the_order_of_the_rows_and_stops_when_asked() {
        let rows: Vec<usize> = (0..5000).rev().collect();
        let made = each_row(
            &rows,
            &mut go_on,
            || Ok(0),
            |seen, row| {
                *seen += 1;
                Ok((row, *seen))
            },
        );
        let made = made.unwrap();
        assert_eq!(made.iter().map(|it| it.0).collect::<Vec<_>>(), rows);
        assert!(
            made.iter().all(|&(_, seen)| seen <= SHARE),
            "each share starts afresh"
        );
        let mut asked = 0;
        let mut stop = |_: f64| {
            asked += 1;
            match asked {
                1 => ControlFlow::Continue(()),
                _ => ControlFlow::Break(()),
            }
        };
        let stopped = each_row(&rows, &mut stop, || Ok(()), |(), row| Ok(row));
        assert_eq!(
            stopped.expect_err("stopped").to_string(),
            Error::cancelled().to_string()
        );
    }

    #[test]
    fn metres_around_a_feature_in_degrees_are_metres_on_the_ground() {
        crate::engine::start();
        let degrees = Crs::from_epsg(4326).unwrap();
        let mut local = Local::of(Some(&degrees)).unwrap().expect("in degrees");
        for (longitude, latitude) in [(10.3, 50.2), (-70.1, -33.4), (25.0, 78.9)] {
            let mut shapes = [shape(ShapeKind::Points, &[&[(longitude, latitude)]])];
            let degree = local.in_metres(&mut shapes).unwrap();
            let corner = &mut shapes[0].rings[0][0];
            // 1 km to the north-east, in the projection.
            let (east, north) = (
                corner.x + 1000.0 / 2f64.sqrt(),
                corner.y + 1000.0 / 2f64.sqrt(),
            );
            let mut moved = [shape(ShapeKind::Points, &[&[(east, north)]])];
            local.back_to_degrees(degree, &mut moved).unwrap();
            let to = moved[0].rings[0][0];
            let metres = Geodesic.distance(Point::new(longitude, latitude), Point::new(to.x, to.y));
            assert!(
                (metres - 1000.0).abs() < 0.05,
                "{metres} m at {longitude}, {latitude}"
            );
        }
        let projected = Crs::from_epsg(32632).unwrap();
        assert!(Local::of(Some(&projected)).unwrap().is_none());
        assert!(Local::of(None).unwrap().is_none());
    }

    #[test]
    fn a_feature_across_the_180th_meridian_comes_back_in_one_piece() {
        crate::engine::start();
        let degrees = Crs::from_epsg(4326).unwrap();
        let mut local = Local::of(Some(&degrees)).unwrap().unwrap();
        let mut shapes = [shape(
            ShapeKind::Line,
            &[&[(179.9, -16.0), (-179.9, -16.1)]],
        )];
        let degree = local.in_metres(&mut shapes).unwrap();
        let ring = &shapes[0].rings[0];
        let across = ring[1].x - ring[0].x;
        assert!((20_000.0..23_000.0).contains(&across), "{across} m");
        local.back_to_degrees(degree, &mut shapes).unwrap();
        let ring = &shapes[0].rings[0];
        assert!((ring[1].x - ring[0].x - 0.2).abs() < 1e-9, "{ring:?}");
        assert!(
            ring.iter()
                .all(|corner| wrapped(corner.x + 179.9).abs() < 0.3),
            "{ring:?}"
        );
    }
}
