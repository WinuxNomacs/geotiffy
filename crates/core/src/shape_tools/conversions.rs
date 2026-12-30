//! Tools that turn each feature into others: points at its middle, its outlines, its parts, more corners, another
//! coordinate system.

use geo::{
    Centroid, Distance, Geodesic, Geometry, GeometryCollection, InteriorPoint, Intersects, Point,
};

use super::{Local, Parts, ShapesMade, each_row, finished, point_shapes, rows_of};
use crate::crs::{Conversion, Crs};
use crate::error::{Error, Result};
use crate::features::{FeatureCorner, Features, MadeFeature, ShapeCorners, ShapeKind};
use crate::job::OnProgress;

/// The longest edge that densify can be given is so many times shorter than the edge: more corners would be more than a layer
/// holds.
const MOST_PIECES: f64 = 1_000_000.0;

impl Features {
    /// A point for each feature of `among`, or of all: its centroid, which can lie outside a polygon that bends, or, `inside`,
    /// a point that always lies on it. Of a feature in degrees, it is found in metres around it.
    pub fn centroids(
        &self,
        inside: bool,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        let crs = self.info().crs.as_ref();
        let made = each_row(
            &rows,
            on_progress,
            || Local::of(crs),
            |local, row| {
                let mut shapes = self.shape_corners(row);
                let degree = match local {
                    Some(local) => Some(local.in_metres(&mut shapes)?),
                    None => None,
                };
                let parts = Parts::of(&shapes);
                let all = GeometryCollection(vec![
                    Geometry::MultiPolygon(parts.polygons),
                    Geometry::MultiLineString(parts.lines),
                    Geometry::MultiPoint(parts.points),
                ]);
                let point: Option<Point> = match inside {
                    true => all.interior_point(),
                    false => all.centroid(),
                };
                let mut shapes = point_shapes(point.as_slice());
                if let (Some(local), Some(degree)) = (local, degree) {
                    local.back_to_degrees(degree, &mut shapes)?;
                }
                Ok(MadeFeature { from: row, shapes })
            },
        )?;
        finished(self, made, rows.len())
    }

    /// The rings of the polygons of each feature as lines, with their heights. A feature without polygons is left out.
    pub fn outlines(&self, among: Option<&[usize]>, on_progress: OnProgress) -> Result<ShapesMade> {
        self.each_shape(among, on_progress, |shape| match shape.kind {
            ShapeKind::Polygon => (shape.rings.into_iter())
                .map(|ring| ShapeCorners {
                    kind: ShapeKind::Line,
                    rings: vec![ring],
                })
                .collect(),
            ShapeKind::Line | ShapeKind::Points => Vec::new(),
        })
    }

    /// Each line of each feature as a polygon, closed by joining its ends, with its heights. A line of fewer than three
    /// corners in different places makes none, and a feature without lines is left out.
    pub fn lines_to_polygons(
        &self,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        self.each_shape(among, on_progress, |shape| match shape.kind {
            ShapeKind::Line => (shape.rings.into_iter())
                .map(|ring| ShapeCorners {
                    kind: ShapeKind::Polygon,
                    rings: vec![ring],
                })
                .collect(),
            ShapeKind::Polygon | ShapeKind::Points => Vec::new(),
        })
    }

    /// The features with the shapes that `change` makes of each of theirs. The layer checks each shape made.
    fn each_shape(
        &self,
        among: Option<&[usize]>,
        on_progress: OnProgress,
        change: impl Fn(ShapeCorners) -> Vec<ShapeCorners> + Sync,
    ) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        let made = each_row(
            &rows,
            on_progress,
            || Ok(()),
            |(), row| {
                let shapes = self
                    .shape_corners(row)
                    .into_iter()
                    .flat_map(&change)
                    .collect();
                Ok(MadeFeature { from: row, shapes })
            },
        )?;
        finished(self, made, rows.len())
    }

    /// Each part of each feature as a feature of its own, with the values of the feature: each line, each polygon with its
    /// holes, and each point.
    pub fn parts(&self, among: Option<&[usize]>, on_progress: OnProgress) -> Result<ShapesMade> {
        let rows = rows_of(self, among)?;
        let made = each_row(
            &rows,
            on_progress,
            || Ok(()),
            |(), row| {
                let mut parts = Vec::new();
                for shape in self.shape_corners(row) {
                    match shape.kind {
                        ShapeKind::Points => parts.extend(shape.rings.into_iter().map(|ring| {
                            vec![ShapeCorners {
                                kind: ShapeKind::Points,
                                rings: vec![ring],
                            }]
                        })),
                        ShapeKind::Line | ShapeKind::Polygon => parts.push(vec![shape]),
                    }
                }
                Ok(parts)
            },
        )?;
        let mut features = Vec::new();
        for (&row, parts) in rows.iter().zip(made) {
            features.extend(
                parts
                    .into_iter()
                    .map(|shapes| MadeFeature { from: row, shapes }),
            );
        }
        let none = rows
            .iter()
            .filter(|&&row| self.shapes(row).next().is_none())
            .count();
        let made = self.made(features)?;
        Ok(ShapesMade {
            features: made,
            left_out: none,
        })
    }

    /// Corners put on each edge of lines and polygons, evenly, so that none is longer than `longest`: in metres for a layer
    /// in degrees, along the ground, otherwise in the units of its coordinate system. The corners of the feature stay where
    /// they are, and the new ones get the heights between the ends of their edge.
    pub fn densify(
        &self,
        longest: f64,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        if !(longest.is_finite() && longest > 0.0) {
            return Err(Error::new("the longest edge must be longer than 0"));
        }
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        let length = |from: &FeatureCorner, to: &FeatureCorner| match in_degrees {
            true => Geodesic.distance(Point::new(from.x, from.y), Point::new(to.x, to.y)),
            false => (to.x - from.x).hypot(to.y - from.y),
        };
        let rows = rows_of(self, among)?;
        let made = each_row(
            &rows,
            on_progress,
            || Ok(()),
            |(), row| {
                let mut shapes = self.shape_corners(row);
                for shape in &mut shapes {
                    if shape.kind == ShapeKind::Points {
                        continue;
                    }
                    for ring in &mut shape.rings {
                        let mut denser = Vec::with_capacity(ring.len());
                        for pair in ring.windows(2) {
                            let (from, to) = (pair[0], pair[1]);
                            denser.push(from);
                            let pieces = (length(&from, &to) / longest).ceil();
                            if pieces > MOST_PIECES {
                                return Err(Error::new(format!(
                                    "an edge of feature {row} would get more than {MOST_PIECES} corners"
                                )));
                            }
                            // Across the 180th meridian, the shorter way round. A shape that goes on past it stays in one.
                            let jumps = in_degrees && (to.x - from.x).abs() > 180.0;
                            let east = match jumps {
                                true => super::wrapped(to.x - from.x),
                                false => to.x - from.x,
                            };
                            for piece in 1..pieces as usize {
                                let along = piece as f64 / pieces;
                                let between = |from: f64, to: f64| from + along * (to - from);
                                let x = from.x + along * east;
                                denser.push(FeatureCorner {
                                    x: match jumps {
                                        true => super::wrapped(x),
                                        false => x,
                                    },
                                    y: between(from.y, to.y),
                                    height: between(from.height, to.height),
                                    above_ground: between(from.above_ground, to.above_ground),
                                });
                            }
                        }
                        denser.extend(ring.last().copied());
                        *ring = denser;
                    }
                }
                Ok(MadeFeature { from: row, shapes })
            },
        )?;
        finished(self, made, rows.len())
    }

    /// One layer of the features of several, each named, in the coordinate system of the first, into which the others are
    /// converted. Columns of the same name become one, and a column "layer" names the layer of each feature, as
    /// [`Features::merged`] says.
    pub fn merge(layers: &[(String, &Features)], on_progress: OnProgress) -> Result<Features> {
        let Some((first_name, first)) = layers.first() else {
            return Err(Error::new("no layers were given"));
        };
        let crs = first.info().crs.as_ref();
        let count = layers.len() as f64;
        let mut converted: Vec<(String, Features)> = Vec::with_capacity(layers.len());
        for (index, (name, layer)) in layers.iter().enumerate() {
            let in_place = match (crs, layer.info().crs.as_ref()) {
                (Some(crs), Some(_)) => {
                    let on_layer = &mut |done: f64| on_progress((index as f64 + done) / count);
                    layer.reproject(crs, None, on_layer)?.features
                }
                (None, None) => (*layer).clone(),
                (Some(_), None) | (None, Some(_)) => {
                    let (with, without) = match crs {
                        Some(_) => (first_name, name),
                        None => (name, first_name),
                    };
                    return Err(Error::new(format!(
                        "{without} has no coordinate system and {with} has one: say which {without} is in first"
                    )));
                }
            };
            converted.push((name.clone(), in_place));
        }
        let named: Vec<(String, &Features)> = converted
            .iter()
            .map(|(name, layer)| (name.clone(), layer))
            .collect();
        Features::merged(&named)
    }

    /// The features in another coordinate system, with their heights. In degrees, a shape across the 180th meridian goes on
    /// past it, as the tools here take it. Fails when a corner cannot be placed in it.
    pub fn reproject(
        &self,
        to: &Crs,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<ShapesMade> {
        let Some(from) = &self.info().crs else {
            return Err(Error::new(
                "the layer has no coordinate system to convert from",
            ));
        };
        let rows = rows_of(self, among)?;
        let (from_degrees, to_degrees) = (from.is_geographic(), to.is_geographic());
        let start = || Conversion::between(from, to);
        let made = each_row(&rows, on_progress, start, |conversion, row| {
            let mut shapes = self.shape_corners(row);
            if let Some(conversion) = conversion {
                let how = (conversion as &Conversion, from_degrees, to_degrees);
                if !converted(&mut shapes, how) {
                    return Err(Error::new(format!(
                        "feature {row} has a corner that {} cannot hold",
                        to.name
                    )));
                }
            }
            Ok(MadeFeature { from: row, shapes })
        })?;
        let mut made = finished(self, made, rows.len())?;
        made.features = made.features.with_crs(Some(to.clone()));
        Ok(made)
    }

    /// The features `among`, or all, for a file whose longitudes are from -180 to 180, as GeoJSON's are: with lines and polygons
    /// across the 180th meridian cut there, in longitudes and latitudes. `None` when none can lie across it.
    pub(crate) fn cut_at_180(&self, among: Option<&[usize]>) -> Result<Option<Features>> {
        let (Some(from), Some(extent)) = (&self.info().crs, &self.info().extent) else {
            return Ok(None);
        };
        let from_degrees = from.is_geographic();
        let world = Crs::from_epsg(4326)?;
        let start = || match from_degrees {
            true => Ok(None),
            false => Conversion::between(from, &world),
        };
        let is_across = match start()? {
            None => from_degrees && (extent.west < -180.0 || extent.east > 180.0),
            // The meridian goes through the extent when longitudes in it are on both sides of the world.
            Some(conversion) => {
                let steps = |from: f64, to: f64| {
                    (0..=8).map(move |step| from + (to - from) * f64::from(step) / 8.0)
                };
                let mut places: Vec<(f64, f64)> = steps(extent.west, extent.east)
                    .flat_map(|x| steps(extent.south, extent.north).map(move |y| (x, y)))
                    .collect();
                conversion.convert(&mut places);
                let longitudes = || places.iter().map(|it| it.0).filter(|it| it.is_finite());
                longitudes().fold(f64::MIN, f64::max) - longitudes().fold(f64::MAX, f64::min)
                    > 180.0
            }
        };
        if !is_across {
            return Ok(None);
        }
        let rows = rows_of(self, among)?;
        let go_on = &mut |_| std::ops::ControlFlow::Continue(());
        let made = each_row(&rows, go_on, start, |conversion, row| {
            let mut shapes = self.shape_corners(row);
            if let Some(conversion) = conversion
                && !converted(&mut shapes, (conversion as &Conversion, false, true))
            {
                return Err(Error::new(
                    "some features have no longitude and latitude: choose a GeoPackage or a Shapefile",
                ));
            }
            Ok(MadeFeature {
                from: row,
                shapes: super::overlay::in_the_world(shapes),
            })
        })?;
        let features = self.layer_of(made, true)?;
        Ok(Some(match from_degrees {
            true => features,
            false => features.with_crs(Some(world)),
        }))
    }
}

/// Takes the shapes into another coordinate system, and says whether it can hold all of their corners. With the conversion
/// comes whether each of the two systems is in degrees.
fn converted(
    shapes: &mut [ShapeCorners],
    (conversion, from_degrees, to_degrees): (&Conversion, bool, bool),
) -> bool {
    let before: Vec<(f64, f64)> = super::places_of(shapes);
    let mut places = before.clone();
    conversion.convert(&mut places);
    match (from_degrees, to_degrees) {
        // Not brought back to where the longitudes start again: they stay in one with their neighbours.
        (true, true) => {
            for ((x, _), (old, _)) in places.iter_mut().zip(&before) {
                if (*x - old).abs() > 300.0 {
                    *x -= 360.0 * ((*x - old) / 360.0).round();
                }
            }
        }
        (false, true) => go_on_past_180(shapes, &before, &mut places, conversion),
        (_, false) => {}
    }
    super::put_back(shapes, &places)
}

/// Lets the lines and polygons that cross the 180th meridian go on past it, where the conversion of `before` into the longitudes
/// and latitudes of `places` jumps to the other side of the world. Whether an edge crosses it or goes around the world
/// is seen from its middle. A ring around a pole cannot go on, and stays as it was converted.
fn go_on_past_180(
    shapes: &[ShapeCorners],
    before: &[(f64, f64)],
    places: &mut [(f64, f64)],
    conversion: &Conversion,
) {
    // How many times 360 degrees are added to what follows this edge.
    let turn = |from: usize, to: usize, places: &[(f64, f64)]| {
        let east = places[to].0 - places[from].0;
        if !east.is_finite() || east.abs() <= 180.0 {
            return 0.0;
        }
        let mut middle = [(
            (before[from].0 + before[to].0) / 2.0,
            (before[from].1 + before[to].1) / 2.0,
        )];
        conversion.convert(&mut middle);
        let expected = places[from].0 + super::wrapped(east) / 2.0;
        match super::wrapped(middle[0].0 - expected).abs() < 90.0 {
            true => -360.0 * east.signum(),
            false => 0.0,
        }
    };
    let mut first = 0;
    for shape in shapes {
        let mut outline = 0..0;
        for ring in &shape.rings {
            let corners = first..first + ring.len();
            first = corners.end;
            if shape.kind == ShapeKind::Points || corners.is_empty() {
                continue;
            }
            let mut shift = 0.0;
            let mut shifts = vec![shift];
            for corner in corners.clone().skip(1) {
                shift += turn(corner - 1, corner, places);
                shifts.push(shift);
            }
            let is_polygon = shape.kind == ShapeKind::Polygon;
            if !is_polygon || shift == 0.0 {
                for (corner, shift) in corners.clone().zip(shifts) {
                    places[corner].0 += shift;
                }
            }
            if is_polygon && outline.is_empty() {
                outline = corners;
            } else if is_polygon {
                let shift = turn_inside(&places[outline.clone()], &places[corners.clone()]);
                for place in &mut places[corners] {
                    place.0 += shift;
                }
            }
        }
    }
}

/// The degrees that bring a hole into its outline, a number of whole turns around the world.
fn turn_inside(outline: &[(f64, f64)], hole: &[(f64, f64)]) -> f64 {
    let sides = |places: &[(f64, f64)]| {
        (places.iter()).fold((f64::MAX, f64::MIN), |(west, east), it| {
            (west.min(it.0), east.max(it.0))
        })
    };
    let ((west, east), (hole_west, hole_east)) = (sides(outline), sides(hole));
    let nearest = 360.0 * ((west + east - hole_west - hole_east) / 720.0).round();
    let fits: Vec<f64> = [nearest, nearest - 360.0, nearest + 360.0]
        .into_iter()
        .filter(|turn| hole_west + turn >= west - 1e-9 && hole_east + turn <= east + 1e-9)
        .collect();
    if fits.len() > 1 {
        let outline = geo::Polygon::new(geo::LineString::from(outline.to_vec()), Vec::new());
        let (x, y) = hole[0];
        let inside = |turn: &&f64| outline.intersects(&geo::Point::new(x + **turn, y));
        if let Some(turn) = fits.iter().find(inside) {
            return *turn;
        }
    }
    fits.first().copied().unwrap_or(nearest)
}
