//! Sections across a line, as for a road, a channel or a bank: the heights of surfaces across it at even distances along it,
//! and with two surfaces the area of cut and of fill in each section and the volume between them.

use std::path::Path;

use crate::crs::Crs;
use crate::cut::Outlines;
use crate::error::{Error, Result};
use crate::job::{OnProgress, report};
use crate::lines::{Drawn, write_drawing};
use crate::new_file::NewFile;
use crate::placed::PlacedRaster;
use crate::profile::{Profile, ProfileValues};
use crate::raster::Raster;
use crate::relief::metres_of;
use crate::ruler::Ruler;
use crate::table::{Cell, Table};
use crate::volumes::Base;

/// The most sections along one line.
pub const MOST_SECTIONS: usize = 10_000;

/// The most places of all sections together, for each raster.
const MOST_PLACES: usize = 10_000_000;

/// What a drawing of sections calls its parts that are not surfaces: the frames and the names.
const FRAME_LAYER: &str = "SECTIONS";

/// Sections across a line, each straight and as wide on the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct Sections {
    /// From the start of the line on.
    pub list: Vec<Section>,
    /// Whether distances are in metres. If not, they are in the units of the map.
    pub in_metres: bool,
    /// The length of the line.
    pub length: f64,
    /// Pairs of sections, by their place in the list, that cross each other, where the line bends sharply for their width.
    pub crossing: Vec<(usize, usize)>,
}

/// A section across a line.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// How far along the line it lies.
    pub along: f64,
    /// Where it crosses the line, on the map.
    pub centre: (f64, f64),
    /// From its left end to its right one, looking along the line. A place lies [`Section::offset`] to the right of the line.
    pub across: Profile,
    /// The distance from the left end to the line, as `across` measures it.
    pub half: f64,
}

impl Section {
    /// How far to the right of the line a place of `across` lies, or to the left when it is negative. To a micrometre: what
    /// measuring on the earth adds below that is noise.
    pub fn offset(&self, index: usize) -> f64 {
        let offset = self.across.points[index].distance - self.half;
        (offset * 1e6).round() / 1e6
    }

    /// Its left and its right end, on the map.
    pub fn ends(&self) -> [(f64, f64); 2] {
        let points = &self.across.points;
        [points[0].place, points[points.len() - 1].place]
    }
}

/// How much was taken away and how much was added. Not negative.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CutFill {
    pub cut: f64,
    pub fill: f64,
}

/// Where a later surface lies below an earlier one, and where above it, in each section.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SectionArea {
    /// Areas of the section, as drawn: the distance across times the height.
    pub cut: f64,
    pub fill: f64,
    /// How much of its width one of the surfaces has no data on.
    pub without_data: f64,
}

/// The cut and fill of two surfaces along the sections.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionsCompared {
    /// One for each section.
    pub areas: Vec<SectionArea>,
    /// Between each section and the next, from the mean of their areas times the distance between them.
    pub between: Vec<CutFill>,
    /// All of `between` together.
    pub total: CutFill,
    /// Whether areas are in square metres and volumes in cubic metres. If not, distances and heights count as they are.
    pub in_metres: bool,
}

impl Sections {
    /// Sections `width` wide on the ground, one every `every` along `line` from its start, and one at its end. Each is straight
    /// and square to the line on the ground, and has places `step` units of the map apart. `ruler` is that of the map.
    pub fn across(
        line: &[(f64, f64)],
        ruler: &Ruler,
        every: f64,
        width: f64,
        step: f64,
    ) -> Result<Sections> {
        if !(every.is_finite() && every > 0.0) {
            return Err(Error::new(
                "the distance between sections must be a number more than 0",
            ));
        }
        if !(width.is_finite() && width > 0.0) {
            return Err(Error::new(
                "the width of the sections must be a number more than 0",
            ));
        }
        let path = Profile::along(line, ruler, step)?;
        let points = &path.points;
        let length = points[points.len() - 1].distance;
        let whole = (length / every + 1e-9).floor();
        if whole >= MOST_SECTIONS as f64 {
            return Err(Error::new(format!(
                "that makes more than {MOST_SECTIONS} sections along a line {} long: choose a larger distance between them",
                plain(length)
            )));
        }
        let mut distances: Vec<f64> = (0..=whole as usize).map(|it| it as f64 * every).collect();
        if length - whole * every > every * 1e-6 {
            distances.push(length);
        }
        let mut list = Vec::with_capacity(distances.len());
        let mut in_metres = path.in_metres;
        for along in distances {
            // The places before and after it.
            let next = points.partition_point(|point| point.distance <= along);
            let next = next.clamp(1, points.len() - 1);
            let (before, after) = (points[next - 1], points[next]);
            let share = match after.distance > before.distance {
                true => {
                    ((along - before.distance) / (after.distance - before.distance)).clamp(0.0, 1.0)
                }
                false => 0.0,
            };
            let centre = (
                before.place.0 + (after.place.0 - before.place.0) * share,
                before.place.1 + (after.place.1 - before.place.1) * share,
            );
            let scale = scale_at(centre, ruler, step)?;
            in_metres = scale.in_metres;
            let towards = |from: (f64, f64), to: (f64, f64)| {
                let (x, y) = ((to.0 - from.0) * scale.x, (to.1 - from.1) * scale.y);
                let length = x.hypot(y);
                (x / length, y / length)
            };
            let mut direction = towards(before.place, after.place);
            // On a corner of the line, square to both of its sides.
            let corner = [next - 1, next].into_iter().find(|&index| {
                points[index].place == centre && index > 0 && index < points.len() - 1
            });
            if let Some(index) = corner {
                let one = towards(points[index - 1].place, centre);
                let other = towards(centre, points[index + 1].place);
                let both = (one.0 + other.0, one.1 + other.1);
                let size = both.0.hypot(both.1);
                if size > 1e-9 {
                    direction = (both.0 / size, both.1 / size);
                }
            }
            if !(direction.0.is_finite() && direction.1.is_finite()) {
                return Err(Error::new("the line has no direction at a section"));
            }
            // To the left, on the ground, then back on the map.
            let half = width / 2.0;
            let left = (
                centre.0 - direction.1 * half / scale.x,
                centre.1 + direction.0 * half / scale.y,
            );
            let right = (2.0 * centre.0 - left.0, 2.0 * centre.1 - left.1);
            let across = Profile::along(&[left, centre, right], ruler, step)?;
            let middle = (across.points.iter())
                .find(|point| point.place == centre)
                .map_or(half, |point| point.distance);
            list.push(Section {
                along,
                centre,
                across,
                half: middle,
            });
        }
        let places: usize = list.iter().map(|section| section.across.points.len()).sum();
        if places > MOST_PLACES {
            return Err(Error::new(format!(
                "the sections would have {places} places together, more than {MOST_PLACES}: make them narrower or fewer"
            )));
        }
        let crossing = crossing(&list);
        Ok(Sections {
            list,
            in_metres,
            length,
            crossing,
        })
    }

    /// The values of a band of each raster along each section, the band counted from 1: for each section, one for each
    /// raster.
    pub fn values(
        &self,
        rasters: &[(&PlacedRaster, usize)],
        on_progress: OnProgress,
    ) -> Result<Vec<Vec<ProfileValues>>> {
        let mut all = Vec::with_capacity(self.list.len());
        for (index, section) in self.list.iter().enumerate() {
            let mut found = Vec::with_capacity(rasters.len());
            for &(raster, band) in rasters {
                found.push(raster.values_along(&section.across, band)?);
            }
            all.push(found);
            report(on_progress, index + 1, self.list.len())?;
        }
        Ok(all)
    }

    /// What to multiply the heights of each surface with: into metres, or, where no coordinate system says how long a unit of
    /// the map is, into the unit of the first. There, values in what is no unit of length are compared as they are.
    fn units(&self, found: &[&ProfileValues]) -> Result<Vec<f64>> {
        let unit = |it: &&ProfileValues| metres_of(it.height_unit.as_deref());
        if self.in_metres {
            return found.iter().map(unit).collect();
        }
        if (found.iter()).all(|it| it.height_unit == found[0].height_unit) {
            return Ok(vec![1.0; found.len()]);
        }
        let known: Result<Vec<f64>> = found.iter().map(unit).collect();
        Ok(match known {
            Ok(known) => known.iter().map(|it| it / known[0]).collect(),
            Err(_) => vec![1.0; found.len()],
        })
    }

    /// The cut and fill of the surface `later` against `earlier` in each section and between them, both by their place in
    /// each list of `values`, as [`Sections::values`] gives them.
    pub fn compare(
        &self,
        values: &[Vec<ProfileValues>],
        earlier: usize,
        later: usize,
    ) -> Result<SectionsCompared> {
        if values.len() != self.list.len() {
            return Err(Error::new("the values are not those of the sections"));
        }
        let mut areas = Vec::with_capacity(self.list.len());
        for (section, found) in self.list.iter().zip(values) {
            let (Some(before), Some(after)) = (found.get(earlier), found.get(later)) else {
                return Err(Error::new("there is no such surface"));
            };
            let units = self.units(&[after, before])?;
            let (after_unit, before_unit) = (units[0], units[1]);
            let difference: Vec<Option<f64>> = (before.values.iter().zip(&after.values))
                .map(|(one, other)| {
                    Some(other.as_ref()? * after_unit - one.as_ref()? * before_unit)
                })
                .collect();
            areas.push(area_of(section, &difference));
        }
        let between: Vec<CutFill> = (areas.windows(2).zip(self.list.windows(2)))
            .map(|(ends, sections)| {
                let length = sections[1].along - sections[0].along;
                CutFill {
                    cut: (ends[0].cut + ends[1].cut) / 2.0 * length,
                    fill: (ends[0].fill + ends[1].fill) / 2.0 * length,
                }
            })
            .collect();
        let total = between.iter().fold(CutFill::default(), |sum, it| CutFill {
            cut: sum.cut + it.cut,
            fill: sum.fill + it.fill,
        });
        Ok(SectionsCompared {
            areas,
            between,
            total,
            in_metres: self.in_metres,
        })
    }

    /// The strip that the sections cover, from the first to the last, as an outline on the map: their left ends, and then
    /// their right ends back to the start.
    pub fn strip(&self) -> Vec<(f64, f64)> {
        let lefts = self.list.iter().map(|section| section.ends()[0]);
        let rights = self.list.iter().rev().map(|section| section.ends()[1]);
        let mut corners: Vec<(f64, f64)> = lefts.chain(rights).collect();
        if let Some(&first) = corners.first() {
            corners.push(first);
        }
        corners
    }

    /// The cut and fill of `later` against `earlier`, each a raster and a band counted from 1, from every pixel in the strip
    /// that the sections cover, as a check on [`Sections::compare`]. `map` is the coordinate system of the line.
    pub fn volumes_in_strip(
        &self,
        earlier: (&Raster, usize),
        later: (&Raster, usize),
        map: Option<&Crs>,
        on_progress: OnProgress,
    ) -> Result<CutFill> {
        if self.list.len() < 2 {
            return Err(Error::new("a volume takes two sections or more"));
        }
        let outlines = Outlines::one(vec![self.strip()], map.cloned());
        let base = Base::Raster {
            raster: earlier.0,
            band: earlier.1,
        };
        let found = later
            .0
            .volumes(later.1, Some(&outlines), &base, on_progress)?;
        let volume = &found.volumes[0];
        Ok(CutFill {
            cut: volume.below,
            fill: volume.above,
        })
    }

    /// Each place of each section with its values: the number of the section from 1, how far along the line it lies, how far
    /// to the right of the line the place lies, where it is, and the value of each raster, by its name.
    pub fn table(&self, values: &[Vec<ProfileValues>], names: &[&str]) -> Table {
        let titles = ["section", "along", "offset", "x", "y"]
            .into_iter()
            .chain(names.iter().copied());
        let mut rows = Vec::new();
        for (number, (section, found)) in self.list.iter().zip(values).enumerate() {
            for (index, point) in section.across.points.iter().enumerate() {
                let numbers = [
                    (number + 1) as f64,
                    section.along,
                    section.offset(index),
                    point.place.0,
                    point.place.1,
                ];
                let row = numbers.into_iter().map(Cell::Number);
                let row = row.chain(found.iter().map(|it| it.values[index].into()));
                rows.push(row.collect());
            }
        }
        Table::new(titles.map(str::to_owned).collect(), rows)
    }

    /// Writes a drawing of the sections, one under the other from the first, each flat and at true scale: the distance
    /// across to the right, the height up. Each surface is drawn on a layer of its own, called by its name; each section has
    /// a line at a round height under it, which says that height, and is called by its number and how far along the line it
    /// lies. Heights are in metres where distances are. `sources` are the files the values were read from.
    pub fn write_drawing(
        &self,
        values: &[Vec<ProfileValues>],
        names: &[&str],
        result: &Path,
        sources: &[&Path],
        overwrite: bool,
    ) -> Result<()> {
        let ending = result.extension().unwrap_or_default().to_ascii_lowercase();
        if ending != "dxf" {
            return Err(Error::new(
                "a drawing of sections is a DXF file: its name must end in .dxf",
            ));
        }
        if values.len() != self.list.len() {
            return Err(Error::new("the values are not those of the sections"));
        }
        let layers: Vec<String> = names.iter().map(|name| layer_name(name)).collect();
        let new = NewFile::create(result, sources, overwrite)?;
        let width = (self.list.iter())
            .map(|section| section.across.points.last().map_or(0.0, |it| it.distance))
            .fold(0.0, f64::max);
        let size = (width / 40.0).max(f64::MIN_POSITIVE);
        let gap = width / 5.0;
        let mut all: Vec<&str> = vec![FRAME_LAYER];
        for layer in &layers {
            if !all.contains(&layer.as_str()) {
                all.push(layer);
            }
        }
        write_drawing(new.path(), self.in_metres, &all, |draw| {
            let mut top = 0.0;
            for (number, (section, found)) in self.list.iter().zip(values).enumerate() {
                let units = self.units(&found.iter().collect::<Vec<_>>())?;
                let heights = found.iter().zip(&units).flat_map(|(it, unit)| {
                    it.values.iter().flatten().map(move |value| value * unit)
                });
                let (low, high) = heights
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), it| {
                        (low.min(it), high.max(it))
                    });
                let name = format!("Section {} at {}", number + 1, plain(section.along));
                draw(Drawn::Text {
                    layer: FRAME_LAYER,
                    at: (-section.half, top - size),
                    size,
                    text: &name,
                })?;
                let ends = (
                    section.offset(0),
                    section.offset(section.across.points.len() - 1),
                );
                if low > high {
                    // Without any data, only its name.
                    top -= 2.0 * size + gap;
                    continue;
                }
                let datum = low.floor();
                // Where the datum lies in the drawing.
                let base = top - 2.0 * size - (high - datum);
                draw(Drawn::Line {
                    layer: FRAME_LAYER,
                    height: 0.0,
                    points: &[(ends.0, base), (ends.1, base)],
                })?;
                draw(Drawn::Line {
                    layer: FRAME_LAYER,
                    height: 0.0,
                    points: &[(0.0, base), (0.0, base + high - datum)],
                })?;
                let label = format!("Datum {}", plain(datum));
                draw(Drawn::Text {
                    layer: FRAME_LAYER,
                    at: (ends.0, base - 1.5 * size),
                    size,
                    text: &label,
                })?;
                for ((it, unit), layer) in found.iter().zip(&units).zip(&layers) {
                    let mut piece: Vec<(f64, f64)> = Vec::new();
                    for (index, value) in it.values.iter().enumerate() {
                        match value {
                            Some(value) => {
                                piece.push((section.offset(index), base + value * unit - datum))
                            }
                            None => {
                                if piece.len() > 1 {
                                    draw(Drawn::Line {
                                        layer,
                                        height: 0.0,
                                        points: &piece,
                                    })?;
                                }
                                piece.clear();
                            }
                        }
                    }
                    if piece.len() > 1 {
                        draw(Drawn::Line {
                            layer,
                            height: 0.0,
                            points: &piece,
                        })?;
                    }
                }
                top = base - 2.0 * size - gap;
            }
            Ok(())
        })?;
        new.finish()
    }
}

impl SectionsCompared {
    /// One row for each section: its number from 1, how far along the line it lies, its areas of cut and of fill, the width
    /// without data, and the volumes of cut and of fill from it to the next.
    pub fn table(&self, sections: &Sections) -> Table {
        let titles = [
            "section",
            "along",
            "cut_area",
            "fill_area",
            "without_data",
            "cut_to_next",
            "fill_to_next",
        ];
        let rows = (self.areas.iter().zip(&sections.list).enumerate())
            .map(|(index, (area, section))| {
                let next = self.between.get(index);
                let numbers = [
                    (index + 1) as f64,
                    section.along,
                    area.cut,
                    area.fill,
                    area.without_data,
                ];
                let row = numbers.into_iter().map(Cell::Number);
                row.chain([next.map(|it| it.cut), next.map(|it| it.fill)].map(Cell::from))
                    .collect()
            })
            .collect();
        Table::new(titles.map(str::to_owned).to_vec(), rows)
    }
}

/// How many metres, or units of the map, a step of one unit of the map makes to the east and to the north, at a place.
struct Scale {
    x: f64,
    y: f64,
    in_metres: bool,
}

fn scale_at(place: (f64, f64), ruler: &Ruler, step: f64) -> Result<Scale> {
    let nowhere = || Error::new("a section lies nowhere on the earth");
    let east = ruler
        .length(&[place, (place.0 + step, place.1)])
        .ok_or_else(nowhere)?;
    let north = ruler
        .length(&[place, (place.0, place.1 + step)])
        .ok_or_else(nowhere)?;
    let (x, y) = (east.value / step, north.value / step);
    if !(x.is_finite() && x > 0.0 && y.is_finite() && y > 0.0) {
        return Err(nowhere());
    }
    Ok(Scale {
        x,
        y,
        in_metres: east.in_metres,
    })
}

/// The areas between two surfaces across a section, from the difference of the later less the earlier at each place, which
/// changes evenly between them.
fn area_of(section: &Section, difference: &[Option<f64>]) -> SectionArea {
    let mut area = SectionArea::default();
    for index in 1..difference.len() {
        let length = section.offset(index) - section.offset(index - 1);
        let (Some(one), Some(other)) = (difference[index - 1], difference[index]) else {
            area.without_data += length;
            continue;
        };
        let mut add = |height: f64, length: f64| match height > 0.0 {
            true => area.fill += height * length / 2.0,
            false => area.cut -= height * length / 2.0,
        };
        if one * other >= 0.0 {
            add(one, length);
            add(other, length);
        } else {
            // They cross between the places.
            let first = length * one.abs() / (one.abs() + other.abs());
            add(one, first);
            add(other, length - first);
        }
    }
    area
}

/// The pairs of sections that cross each other or touch.
fn crossing(list: &[Section]) -> Vec<(usize, usize)> {
    let lines: Vec<[(f64, f64); 2]> = list.iter().map(Section::ends).collect();
    let bounds: Vec<[f64; 4]> = (lines.iter())
        .map(|[a, b]| [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)])
        .collect();
    let mut found = Vec::new();
    for one in 0..lines.len() {
        for other in one + 1..lines.len() {
            let (a, b) = (bounds[one], bounds[other]);
            if a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3] {
                continue;
            }
            if meet(lines[one], lines[other]) {
                found.push((one, other));
            }
        }
    }
    found
}

/// Whether two straight lines cross or touch.
fn meet([a, b]: [(f64, f64); 2], [c, d]: [(f64, f64); 2]) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        let turn = (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        turn.partial_cmp(&0.0).map_or(0, |order| order as i8)
    };
    let (one, two) = (side(a, b, c), side(a, b, d));
    let (three, four) = (side(c, d, a), side(c, d, b));
    one * two <= 0 && three * four <= 0
}

/// A name that a drawing takes for a layer: without the signs it does not allow, and not empty.
fn layer_name(name: &str) -> String {
    let kept: String = (name.chars())
        .map(|it| match it {
            '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | ',' | '=' | '`' => '_',
            // A drawing names its layers in its own code page: those of ASCII are the same in all.
            it if it.is_control() || !it.is_ascii() => '_',
            it => it,
        })
        .collect();
    let kept = kept.trim();
    match kept.is_empty() {
        true => "SURFACE".to_owned(),
        false => kept.chars().take(250).collect(),
    }
}

/// A number without what calculating has added in its last digits, as people read it.
fn plain(number: f64) -> String {
    let rounded = (number * 1000.0).round() / 1000.0;
    let text = format!("{rounded:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ProfilePoint;

    /// A section across places 1 apart, from 1 left of the line to `count - 2` right of it.
    fn section(count: usize) -> Section {
        let points = (0..count)
            .map(|index| ProfilePoint {
                distance: index as f64,
                place: (index as f64, 0.0),
            })
            .collect();
        Section {
            along: 0.0,
            centre: (1.0, 0.0),
            across: Profile {
                points,
                in_metres: false,
            },
            half: 1.0,
        }
    }

    #[test]
    fn where_the_surfaces_cross_between_two_places_the_area_is_split_where_they_meet() {
        // From 1 below to 1 above: a triangle of each, half a place wide.
        let area = area_of(&section(4), &[Some(-1.0), Some(1.0), Some(1.0), None]);
        assert_eq!(
            area,
            SectionArea {
                cut: 0.25,
                fill: 1.25,
                without_data: 1.0
            }
        );
        // Off the middle: 3 below and 1 above meet three quarters of the way.
        let area = area_of(&section(2), &[Some(-3.0), Some(1.0)]);
        assert_eq!(
            area,
            SectionArea {
                cut: 1.125,
                fill: 0.125,
                without_data: 0.0
            }
        );
    }

    #[test]
    fn lines_that_cross_or_touch_meet_and_others_do_not() {
        assert!(meet([(0.0, 0.0), (2.0, 2.0)], [(0.0, 2.0), (2.0, 0.0)]));
        assert!(meet([(0.0, 0.0), (2.0, 0.0)], [(1.0, 0.0), (1.0, 5.0)]));
        assert!(!meet([(0.0, 0.0), (2.0, 0.0)], [(0.0, 1.0), (2.0, 1.0)]));
        assert!(!meet([(0.0, 0.0), (1.0, 1.0)], [(3.0, 0.0), (2.0, 1.0)]));
    }

    #[test]
    fn layers_are_named_with_signs_a_drawing_takes() {
        assert_eq!(layer_name("after: new"), "after_ new");
        assert_eq!(layer_name("Höhe<1>"), "H_he_1_");
        assert_eq!(layer_name("  "), "SURFACE");
    }
}
