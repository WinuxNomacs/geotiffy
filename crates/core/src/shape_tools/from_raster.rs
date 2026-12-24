//! Values of a raster on features: at points, in new columns, and as the heights of the corners of any feature.

use super::{finished, rows_of, wrapped};
use crate::crs::{Conversion, Crs};
use crate::error::{Error, Result};
use crate::features::{Added, FeatureCorner, Features, MadeFeature, ShapeCorners, ShapeKind};
use crate::job::OnProgress;
use crate::numbers::Numbers;
use crate::placed::Affine;
use crate::raster::Raster;
use crate::surveyed::sample_pixels;

/// The most places read at once: the pixels that each takes are kept while they are read.
const MOST_AT_ONCE: usize = 1 << 20;

/// The most corners that one edge gets along the ground.
const MOST_ALONG: f64 = 1_000_000.0;

/// How values are read at points.
#[derive(Debug, Clone, PartialEq)]
pub struct ValuesAt {
    /// Counted from 1, a column for each.
    pub bands: Vec<usize>,
    /// From the nearest pixel, also where a band holds fractions. Whole numbers, which may be classes, always are.
    pub nearest: bool,
    /// Of the column, or with several bands the start of the name of each, which `_` and the band follow. Without it, the
    /// name of the raster's file.
    pub name: Option<String>,
}

/// Points with the values of a raster.
#[derive(Debug, Clone)]
pub struct PointsValued {
    pub features: Features,
    /// Points beside the raster or on a pixel without data in the first band, and features without a place.
    pub without_value: usize,
    /// Features of several points, which get no value.
    pub several: usize,
}

/// How the corners of features take their heights from a raster.
#[derive(Debug, Clone, PartialEq)]
pub struct Draping {
    /// Counted from 1.
    pub band: usize,
    /// From the nearest pixel, also where the band holds fractions.
    pub nearest: bool,
    /// Added to each height, in the unit of the band, as for a flight over the ground.
    pub above: f64,
    /// Corners are put along each edge first, a pixel of the raster apart, so that lines follow the ground.
    pub along_edges: bool,
}

/// Features with the heights of a raster.
#[derive(Debug, Clone)]
pub struct Draped {
    pub features: Features,
    /// Features with a corner that kept its own height: the raster has no value there, nor anywhere along its line or ring.
    pub kept: usize,
    /// Corners where the raster has no value, which took the height between the nearest corners of their line or ring that
    /// have one.
    pub between: usize,
}

impl Features {
    /// The points of `among`, or of all, each with the values of bands of a raster at its place, in new columns after its
    /// own: whole numbers for a band of whole numbers that stand for themselves, otherwise numbers. A point beside the
    /// raster, or on a pixel without data, has none, and so has a feature of several points. Lines and polygons are
    /// refused. A layer in another coordinate system than the raster is brought into the raster's.
    pub fn values_at(
        &self,
        raster: &Raster,
        how: &ValuesAt,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<PointsValued> {
        if how.bands.is_empty() {
            return Err(Error::new("no band was given"));
        }
        let mut whole = Vec::with_capacity(how.bands.len());
        for &band in &how.bands {
            let about = raster.number_band(band)?;
            let is_whole = Numbers::named(&about.data_type).is_some_and(Numbers::is_whole);
            whole.push(is_whole && about.conversion == (1.0, 0.0));
        }
        let rows = rows_of(self, among)?;
        let mut places = Vec::with_capacity(rows.len());
        let mut several = 0;
        for &row in &rows {
            let (mut place, mut count) = ((f64::NAN, f64::NAN), 0);
            for shape in self.shapes(row) {
                match shape.kind {
                    ShapeKind::Points => {
                        for (ring, _) in shape.rings() {
                            count += ring.len();
                            place = ring.first().copied().unwrap_or(place);
                        }
                    }
                    ShapeKind::Line => {
                        return Err(Error::new(format!(
                            "feature {row} is a line: values are read at points, which centroids make of lines"
                        )));
                    }
                    ShapeKind::Polygon => {
                        return Err(Error::new(format!(
                            "feature {row} is a polygon: values are read at points, and statistics in polygons"
                        )));
                    }
                }
            }
            several += usize::from(count > 1);
            places.push(match count {
                1 => place,
                _ => (f64::NAN, f64::NAN),
            });
        }
        OnRaster::new(self, raster)?.to_pixels(&mut places);
        let count = how.bands.len() as f64;
        let mut values = Vec::with_capacity(how.bands.len());
        for (index, &band) in how.bands.iter().enumerate() {
            let on_band = &mut |done: f64| on_progress((index as f64 + done) / count);
            values.push(read(raster, &places, band, how.nearest, on_band)?);
        }
        let without_value = values[0].iter().filter(|it| it.is_none()).count() - several;
        let name = name_of(how.name.as_deref(), raster);
        let added = (how.bands.iter().zip(values).zip(whole))
            .map(|((band, values), is_whole)| {
                let column = match how.bands.len() {
                    1 => name.clone(),
                    _ => format!("{name}_{band}"),
                };
                let values = match is_whole {
                    true => Added::Whole(values.iter().map(|it| it.map(|it| it as i64)).collect()),
                    false => Added::Number(values),
                };
                (column, values)
            })
            .collect();
        Ok(PointsValued {
            features: self.with_added(&rows, added)?,
            without_value,
            several,
        })
    }

    /// The features of `among`, or all, with the values of a band of a raster as the heights of their corners, plus `above`.
    /// A corner where the raster has no value takes the height between the nearest corners of its line or ring that have
    /// one, by the distance along it, or of the nearest one at an end of a line; a point without one, and a line or ring
    /// without any, keep their own heights. Heights above the ground that a KML file gives are replaced.
    pub fn drape(
        &self,
        raster: &Raster,
        how: &Draping,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<Draped> {
        if !how.above.is_finite() {
            return Err(Error::new("the height above the raster must be a number"));
        }
        raster.number_band(how.band)?;
        let on_raster = OnRaster::new(self, raster)?;
        let rows = rows_of(self, among)?;
        let in_degrees = self.info().crs.as_ref().is_some_and(Crs::is_geographic);
        let mut shapes: Vec<Vec<ShapeCorners>> =
            rows.iter().map(|&row| self.shape_corners(row)).collect();
        if how.along_edges {
            for (&row, feature) in rows.iter().zip(&mut shapes) {
                for shape in feature.iter_mut().filter(|it| it.kind != ShapeKind::Points) {
                    for ring in &mut shape.rings {
                        *ring = along(ring, &on_raster, in_degrees).ok_or_else(|| {
                            Error::new(format!(
                                "an edge of feature {row} would get more than {MOST_ALONG} corners along the ground"
                            ))
                        })?;
                    }
                }
            }
        }
        let mut pixels: Vec<(f64, f64)> = (shapes.iter().flatten())
            .flat_map(|shape| shape.rings.iter().flatten())
            .map(|corner| (corner.x, corner.y))
            .collect();
        on_raster.to_pixels(&mut pixels);
        let values = read(raster, &pixels, how.band, how.nearest, on_progress)?;
        let (mut at, mut kept, mut between) = (0, 0, 0);
        let mut made = Vec::with_capacity(rows.len());
        for (&row, mut feature) in rows.iter().zip(shapes) {
            let mut keeps = false;
            for shape in &mut feature {
                for ring in &mut shape.rings {
                    let part = at..at + ring.len();
                    at = part.end;
                    let heights: Vec<Option<f64>> = (values[part.clone()].iter())
                        .map(|value| value.map(|value| value + how.above))
                        .collect();
                    let heights = match shape.kind {
                        ShapeKind::Points => heights,
                        kind => {
                            let is_closed = kind == ShapeKind::Polygon
                                && ring.len() > 1
                                && (ring[0].x, ring[0].y)
                                    == (ring[ring.len() - 1].x, ring[ring.len() - 1].y);
                            let (filled, count) =
                                between_corners(&heights, &pixels[part], is_closed);
                            between += count;
                            filled
                        }
                    };
                    for (corner, height) in ring.iter_mut().zip(heights) {
                        match height {
                            Some(height) => {
                                corner.height = height;
                                corner.above_ground = f64::NAN;
                            }
                            None => keeps = true,
                        }
                    }
                }
            }
            kept += usize::from(keeps);
            made.push(MadeFeature {
                from: row,
                shapes: feature,
            });
        }
        let made = finished(self, made, rows.len())?;
        Ok(Draped {
            features: made.features,
            kept,
            between,
        })
    }
}

/// From the coordinates of a layer to columns and rows of a raster, as [`crate::PlacedRaster`] places a raster on a map: one
/// without a coordinate system lies at the layer's coordinates.
pub(super) struct OnRaster {
    conversion: Option<Conversion>,
    to_pixels: Affine,
}

impl OnRaster {
    pub(super) fn new(features: &Features, raster: &Raster) -> Result<Self> {
        let conversion = match (&features.info().crs, &raster.info().crs) {
            (Some(own), Some(theirs)) => Conversion::between(own, theirs)?,
            (None, Some(_)) => {
                return Err(Error::new(
                    "the layer does not say where it lies, so its places cannot be found on the raster",
                ));
            }
            _ => None,
        };
        let to_pixels = (raster.dataset().geo_transform().ok())
            .and_then(|transform| Affine(transform).inverse())
            .unwrap_or(Affine::UNPLACED);
        Ok(OnRaster {
            conversion,
            to_pixels,
        })
    }

    /// Places of the layer that the raster's system cannot hold become no number, and lie beside the raster.
    pub(super) fn to_pixels(&self, places: &mut [(f64, f64)]) {
        if let Some(conversion) = &self.conversion {
            conversion.convert(places);
        }
        for place in places {
            *place = self.to_pixels.apply(*place);
        }
    }
}

/// The name given, or else that of the raster's file.
pub(super) fn name_of(given: Option<&str>, raster: &Raster) -> String {
    match given.map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => (raster.info().path.file_stem())
            .and_then(|it| it.to_str())
            .filter(|it| !it.is_empty())
            .unwrap_or("value")
            .to_owned(),
    }
}

/// The values of a band, counted from 1, at places in columns and rows of the raster, read so many at a time.
pub(super) fn read(
    raster: &Raster,
    pixels: &[(f64, f64)],
    band: usize,
    nearest: bool,
    on_progress: OnProgress,
) -> Result<Vec<Option<f64>>> {
    let parts = pixels.len().div_ceil(MOST_AT_ONCE).max(1) as f64;
    let mut values = Vec::with_capacity(pixels.len());
    for (index, part) in pixels.chunks(MOST_AT_ONCE).enumerate() {
        let on_part = &mut |done: f64| on_progress((index as f64 + done) / parts);
        values.extend(sample_pixels(raster, part, band, nearest, on_part)?.values);
    }
    Ok(values)
}

/// The corners of a line or ring with more along each edge, evenly, so that none lies more than a pixel of the raster from
/// the next. They get the heights between the ends of their edge. `None` when an edge would get too many.
fn along(
    ring: &[FeatureCorner],
    on_raster: &OnRaster,
    in_degrees: bool,
) -> Option<Vec<FeatureCorner>> {
    let mut pixels: Vec<(f64, f64)> = ring.iter().map(|corner| (corner.x, corner.y)).collect();
    on_raster.to_pixels(&mut pixels);
    let mut denser = Vec::with_capacity(ring.len());
    for (pair, ends) in ring.windows(2).zip(pixels.windows(2)) {
        let (from, to) = (pair[0], pair[1]);
        denser.push(from);
        let pieces = (ends[1].0 - ends[0].0).hypot(ends[1].1 - ends[0].1).ceil();
        // An end that the raster's system cannot hold gives no length.
        if !pieces.is_finite() {
            continue;
        }
        if pieces > MOST_ALONG {
            return None;
        }
        // Across the 180th meridian, the shorter way round.
        let east = match in_degrees {
            true => wrapped(to.x - from.x),
            false => to.x - from.x,
        };
        for piece in 1..pieces as usize {
            let along = piece as f64 / pieces;
            let between = |from: f64, to: f64| from + along * (to - from);
            let x = from.x + along * east;
            denser.push(FeatureCorner {
                x: match in_degrees {
                    true => wrapped(x),
                    false => x,
                },
                y: between(from.y, to.y),
                height: between(from.height, to.height),
                above_ground: between(from.above_ground, to.above_ground),
            });
        }
    }
    denser.extend(ring.last().copied());
    Some(denser)
}

/// The heights of the corners of a line or ring, where those without one take the height between the nearest corners on
/// both sides that have one, by the distance along it between their places; at an end of a line, that of the nearest. A
/// closed ring goes round, and its last corner, which is its first, gets the same. All stay without one when none has one.
/// With how many were given one.
fn between_corners(
    heights: &[Option<f64>],
    places: &[(f64, f64)],
    is_closed: bool,
) -> (Vec<Option<f64>>, usize) {
    let mut filled = heights.to_vec();
    let corners = heights.len() - usize::from(is_closed);
    let known: Vec<usize> = (0..corners).filter(|&at| heights[at].is_some()).collect();
    let (Some(&first), Some(&last)) = (known.first(), known.last()) else {
        return (filled, 0);
    };
    let step = |from: usize, to: usize| {
        let (from, to) = (places[from], places[to]);
        (to.0 - from.0).hypot(to.1 - from.1)
    };
    let mut count = 0;
    let mut fill = |from: usize, gap: &[usize], to: usize, filled: &mut [Option<f64>]| {
        let (low, high) = (
            heights[from].unwrap_or_default(),
            heights[to].unwrap_or_default(),
        );
        let mut lengths = Vec::with_capacity(gap.len());
        let (mut length, mut before) = (0.0, from);
        for &at in gap {
            length += step(before, at);
            lengths.push(length);
            before = at;
        }
        length += step(before, to);
        for (&at, along) in gap.iter().zip(lengths) {
            filled[at] = Some(match length > 0.0 {
                true => low + (high - low) * along / length,
                false => low,
            });
        }
        count += gap.len();
    };
    match is_closed {
        true => {
            for (index, &from) in known.iter().enumerate() {
                let to = known[(index + 1) % known.len()];
                let gap: Vec<usize> = (1..corners)
                    .map(|step| (from + step) % corners)
                    .take_while(|&at| at != to)
                    .collect();
                fill(from, &gap, to, &mut filled);
            }
            filled[corners] = filled[0];
        }
        false => {
            for pair in known.windows(2) {
                let gap: Vec<usize> = (pair[0] + 1..pair[1]).collect();
                fill(pair[0], &gap, pair[1], &mut filled);
            }
            let ends: Vec<(usize, usize)> = ((0..first).map(|at| (at, first)))
                .chain((last + 1..corners).map(|at| (at, last)))
                .collect();
            for (at, nearest) in ends {
                filled[at] = heights[nearest];
                count += 1;
            }
        }
    }
    (filled, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_without_a_height_take_the_one_between_their_neighbours_by_the_distance_along() {
        let places = [(0.0, 0.0), (1.0, 0.0), (4.0, 0.0), (5.0, 0.0), (7.0, 0.0)];
        let heights = [None, Some(10.0), None, Some(20.0), None];
        let (filled, count) = between_corners(&heights, &places, false);
        assert_eq!(
            filled,
            [Some(10.0), Some(10.0), Some(17.5), Some(20.0), Some(20.0)]
        );
        assert_eq!(count, 3);

        // A closed ring goes round: from 30 at the last corner but one back to 10 at the second.
        let square = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0), (0.0, 0.0)];
        let heights = [None, Some(10.0), None, Some(30.0), None];
        let (filled, count) = between_corners(&heights, &square, true);
        assert_eq!(
            filled,
            [Some(20.0), Some(10.0), Some(20.0), Some(30.0), Some(20.0)]
        );
        assert_eq!(count, 2);

        // One height is the height of all, and none leaves all without.
        let heights = [None, None, Some(5.0), None, None];
        let (filled, count) = between_corners(&heights, &square, true);
        assert_eq!(filled, [Some(5.0); 5]);
        assert_eq!(count, 3);
        let (filled, count) = between_corners(&[None, None], &places[..2], false);
        assert_eq!((filled, count), (vec![None, None], 0));
    }
}
