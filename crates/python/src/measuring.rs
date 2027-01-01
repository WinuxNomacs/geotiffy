//! The tools that find numbers. Values are what those in the file stand for, unless raw ones are asked for.

use std::path::PathBuf;

use std::collections::HashMap;

use geotiffy_core::{
    AboveSurface, AccuracyReport, Base, ChangeReport, ClearanceProblem, CutAndFill, Features,
    Filling, FlowFiles, GREEN, GroundFilter, HeightsFrom, HeightsProblem, Hint, Measures,
    ModelFolder, Outlet, Outlines, PlacedRaster, PondCheck, PondReport, Profile, ProfileValues,
    Rain, RainSurface, Range, Rim, Ruler, Sections, Seeing, Shift, Sighting, SmallPonds, Soft,
    Standing, StandingWater, StockpileReport, SurveyedPoints, Values, Web, ZoneName, Zones,
    layer_of_routes, read_pond_checks,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use crate::crs::read;
use crate::options::{range_of, unknown};
use crate::projects::GivenTable;
use crate::raster::{Named, Opened, Raster, Source};
use crate::{Error, PolygonFile, failed, job, read_polygons};

type Progress = Option<Py<PyAny>>;

/// The file of a report, whether it may replace one, and the name of what it shows sizes in.
type ReportAsked = (PathBuf, bool, Option<String>);

fn asked_report(
    (file, overwrite, units): ReportAsked,
) -> PyResult<(PathBuf, bool, Option<Measures>)> {
    let units = (units.as_deref())
        .map(|name| Measures::of_name(name).ok_or_else(|| unknown("units", name, "metric or us")))
        .transpose()?;
    Ok((file, overwrite, units))
}

/// What a surface is moved by to lie on another.
#[derive(IntoPyObject)]
pub struct Shifted {
    east: f64,
    north: f64,
    unit: Option<String>,
    across: f64,
    down: f64,
    samples: usize,
    agreeing: usize,
    spread: f64,
}

impl From<Shift> for Shifted {
    fn from(shift: Shift) -> Self {
        Shifted {
            east: shift.distance.0,
            north: shift.distance.1,
            unit: shift.unit,
            across: shift.pixels.0,
            down: shift.pixels.1,
            samples: shift.samples,
            agreeing: shift.agreeing,
            spread: shift.spread,
        }
    }
}

#[pyfunction]
pub fn find_shift(
    py: Python,
    raster: &Raster,
    other: Named,
    band: usize,
    other_band: usize,
    farthest: Option<f64>,
    progress: Progress,
) -> PyResult<Shifted> {
    let other = other.source(py)?;
    raster.open.with(py, |open| {
        let other = other.open().map_err(failed)?;
        let shift = job::run(progress, |on_progress| {
            (open.raster).find_shift(band, &other, other_band, farthest, on_progress)
        })?;
        Ok(Shifted::from(shift))
    })?
}

/// How much was taken away and added between two surveys.
#[derive(IntoPyObject)]
pub struct CutAndFilled {
    cut: f64,
    fill: f64,
    cut_area: f64,
    fill_area: f64,
    largest_cut: Option<f64>,
    largest_fill: Option<f64>,
    ignored_cut: f64,
    ignored_fill: f64,
    ignored_area: f64,
    area_without_data: f64,
    in_metres: bool,
}

impl From<CutAndFill> for CutAndFilled {
    fn from(found: CutAndFill) -> Self {
        CutAndFilled {
            cut: found.cut,
            fill: found.fill,
            cut_area: found.cut_area,
            fill_area: found.fill_area,
            largest_cut: found.largest_cut,
            largest_fill: found.largest_fill,
            ignored_cut: found.ignored_cut,
            ignored_fill: found.ignored_fill,
            ignored_area: found.ignored_area,
            area_without_data: found.area_without_data,
            in_metres: found.in_metres,
        }
    }
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn cut_and_fill(
    py: Python,
    raster: &Raster,
    before: Named,
    band: usize,
    before_band: usize,
    ignore_below: f64,
    polygons: Option<(PathBuf, Option<String>, Option<String>)>,
    report: Option<ReportAsked>,
    progress: Progress,
) -> PyResult<(CutAndFilled, Vec<(String, CutAndFilled)>)> {
    let report = report.map(asked_report).transpose()?;
    let before = before.source(py)?;
    let polygon_file = polygons.as_ref().map(|(file, ..)| file.clone());
    raster.open.with(py, |open| {
        let outlines = polygons
            .map(|(file, layer, column)| read_polygons(&(file, layer), column.as_deref()))
            .transpose()?;
        let before = before.open().map_err(failed)?;
        let after = &open.raster;
        let steps = 1 + usize::from(outlines.is_some()) + usize::from(report.is_some());
        let share = 1.0 / steps as f64;
        let (whole, within) = job::run(progress, |on_progress| {
            let whole =
                after.cut_and_fill(band, &before, before_band, ignore_below, &mut |done| {
                    on_progress(done * share)
                })?;
            let within = match &outlines {
                Some(outlines) => after.cut_and_fill_within(
                    band,
                    &before,
                    before_band,
                    ignore_below,
                    outlines,
                    &mut |done| on_progress((1.0 + done) * share),
                )?,
                None => Vec::new(),
            };
            if let Some((file, overwrite, units)) = &report {
                let asked = ChangeReport {
                    units: *units,
                    band,
                    before: &before,
                    before_band,
                    ignore_below,
                    outlines: outlines.as_ref(),
                };
                let report = after
                    .change_report(&asked, &mut |done| on_progress(1.0 - share + done * share))?;
                let mut sources = vec![&*before.info().path, &*after.info().path];
                sources.extend(polygon_file.as_deref());
                report.save(file, &sources, *overwrite)?;
            }
            Ok((whole, within))
        })?;
        let names = outlines.into_iter().flat_map(|outlines| outlines.list);
        let within = names.zip(within);
        let within = within.map(|(outline, change)| (outline.name, change.into()));
        Ok((whole.into(), within.collect()))
    })?
}

#[derive(IntoPyObject)]
pub struct Statistics {
    pixels: u64,
    pixels_with_data: u64,
    lowest: Option<f64>,
    highest: Option<f64>,
    mean: Option<f64>,
    standard_deviation: Option<f64>,
}

/// What a stored value of a band, counted from 1, stands for: itself times the first number plus the second.
fn conversion(open: &Opened, band: usize, raw: bool) -> PyResult<(f64, f64)> {
    let about = band
        .checked_sub(1)
        .and_then(|it| open.raster.info().bands.get(it));
    let about = about.ok_or_else(|| Error::new_err(format!("there is no band {band}")))?;
    let (scale, offset) = about.conversion;
    // One that makes no sense would make all values the same.
    let is_possible = scale.is_finite() && offset.is_finite() && scale != 0.0;
    Ok(match is_possible && !raw {
        true => (scale, offset),
        false => (1.0, 0.0),
    })
}

#[pyfunction]
pub fn stats(
    py: Python,
    raster: &Raster,
    band: usize,
    raw: bool,
    progress: Progress,
) -> PyResult<Statistics> {
    raster.open.with(py, |open| {
        let conversion = conversion(open, band, raw)?;
        let found = job::run(progress, |on_progress| {
            open.raster.statistics(band, on_progress)
        })?;
        let found = found.converted(conversion);
        let value = |pick: fn(&Values) -> f64| found.values.as_ref().map(pick);
        Ok(Statistics {
            pixels: found.pixels,
            pixels_with_data: found.pixels_with_data,
            lowest: value(|it| it.lowest),
            highest: value(|it| it.highest),
            mean: value(|it| it.mean),
            standard_deviation: value(|it| it.standard_deviation),
        })
    })?
}

/// The edges of the steps and the number of pixels in each. Without a range, from the lowest value to the highest. `None` when
/// there is no data to find them from.
#[pyfunction]
pub fn histogram(
    py: Python,
    raster: &Raster,
    band: usize,
    steps: usize,
    range: Option<(f64, f64)>,
    raw: bool,
    progress: Progress,
) -> PyResult<Option<(Vec<f64>, Vec<u64>)>> {
    let range = range.map(range_of).transpose()?;
    raster.open.with(py, |open| {
        let (scale, offset) = conversion(open, band, raw)?;
        let found = job::run(progress, |on_progress| {
            let stored = match range {
                // The engine counts what the file holds.
                Some(range) => {
                    let ends = [range.low(), range.high()].map(|end| (end - offset) / scale);
                    Range::new(ends[0].min(ends[1]), ends[0].max(ends[1]))
                }
                None => {
                    let found = open
                        .raster
                        .statistics(band, &mut |done| on_progress(done / 2.0))?;
                    (found.values).and_then(|it| Range::new(it.lowest, it.highest))
                }
            };
            let first = if range.is_some() { 0.0 } else { 0.5 };
            let mut rest = |done: f64| on_progress(first + done * (1.0 - first));
            (stored.map(|range| open.raster.histogram(band, range, steps, &mut rest))).transpose()
        })?;
        Ok(found.map(|histogram| {
            let histogram = histogram.converted((scale, offset));
            let edges = (0..=histogram.counts.len()).map(|step| histogram.edge(step));
            (edges.collect(), histogram.counts)
        }))
    })?
}

/// Each value that occurs, with its number of pixels and the ground they cover.
#[derive(IntoPyObject)]
pub struct Counted {
    values: Vec<f64>,
    pixels: Vec<u64>,
    areas: Vec<f64>,
    in_metres: bool,
}

#[pyfunction]
pub fn count_values(
    py: Python,
    raster: &Raster,
    band: usize,
    raw: bool,
    progress: Progress,
) -> PyResult<Counted> {
    raster.open.with(py, |open| {
        let conversion = conversion(open, band, raw)?;
        let counted = job::run(progress, |on_progress| {
            open.raster.count_values(band, on_progress)
        })?
        .converted(conversion);
        Ok(Counted {
            values: counted.values.iter().map(|it| it.value).collect(),
            pixels: counted.values.iter().map(|it| it.pixels).collect(),
            areas: counted.values.iter().map(|it| it.area).collect(),
            in_metres: counted.in_metres,
        })
    })?
}

/// Places along a line, and the value at each.
#[derive(IntoPyObject)]
pub struct Along {
    distances: Vec<f64>,
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// Not a number where there is no data.
    values: Vec<f64>,
    unit: Option<String>,
    in_metres: bool,
}

#[pyfunction]
pub fn profile(
    py: Python,
    raster: &Raster,
    line: Corners,
    crs: Option<String>,
    band: usize,
) -> PyResult<Along> {
    let (profile, found) = values_along(py, raster, line, crs, band)?;
    Ok(along(profile, found))
}

/// The line of sight along a line: the profile, and the line from an eye above its first corner to the top of what stands
/// above its last.
#[derive(IntoPyObject)]
pub struct Sight {
    profile: Along,
    line: Vec<f64>,
    eye: f64,
    target: f64,
    hidden: Vec<(f64, f64)>,
}

#[pyfunction]
pub fn line_of_sight(
    py: Python,
    raster: &Raster,
    line: Corners,
    crs: Option<String>,
    band: usize,
    eye_height: f64,
    target_height: f64,
) -> PyResult<Sight> {
    let (profile, found) = values_along(py, raster, line, crs, band)?;
    let sight = (profile.line_of_sight(&found, eye_height, target_height)).map_err(failed)?;
    Ok(Sight {
        profile: along(profile, found),
        line: sight.line,
        eye: sight.eye,
        target: sight.target,
        hidden: sight.hidden,
    })
}

/// The values at points, and with heights in the points, the surface checked against them. Not a number where there is
/// none.
#[derive(IntoPyObject)]
pub struct Sampled {
    names: Vec<Option<String>>,
    xs: Vec<f64>,
    ys: Vec<f64>,
    heights: Vec<f64>,
    values: Vec<f64>,
    differences: Vec<f64>,
    unit: Option<String>,
    outside: usize,
    on_no_data: usize,
    without_height: usize,
    summary: Option<SampledSummary>,
    hints: Vec<SampledHint>,
}

#[derive(IntoPyObject)]
pub struct SampledSummary {
    count: usize,
    mean: f64,
    standard_deviation: f64,
    rmse: f64,
    mean_absolute: f64,
    largest: usize,
}

#[derive(IntoPyObject)]
pub struct SampledHint {
    kind: &'static str,
    text: String,
    numbers: HashMap<&'static str, f64>,
}

/// Points from a file, with how a table is read and the layer of a file that holds several, or else given by their places.
#[pyfunction]
#[pyo3(signature = (raster, band, file=None, table=None, layer=None, places=None, crs=None, report=None, allowed=None, progress=None))]
#[allow(clippy::too_many_arguments)]
pub fn sample(
    py: Python,
    raster: &Raster,
    band: usize,
    file: Option<PathBuf>,
    table: Option<GivenTable>,
    layer: Option<String>,
    places: Option<Vec<(f64, f64, Option<f64>)>>,
    crs: Option<String>,
    report: Option<ReportAsked>,
    allowed: Option<f64>,
    progress: Progress,
) -> PyResult<Sampled> {
    let report = report.map(asked_report).transpose()?;
    let crs = read(crs)?;
    let features = match &file {
        None => None,
        Some(file) => Some(py.detach(|| {
            let reading = table.map(|table| table.reading(file)).transpose()?;
            job::run(None, |on_progress| {
                Features::open_as(file, layer.as_deref(), reading.as_ref(), on_progress)
            })
        })?),
    };
    let check = raster.open.with(py, |open| {
        let map = open.raster.info().crs.clone();
        let points = match (&features, &places) {
            (Some(features), _) => SurveyedPoints::of(features, crs.as_ref(), map.as_ref()),
            (None, Some(places)) => SurveyedPoints::of_places(places, crs.as_ref(), map.as_ref()),
            (None, None) => return Err(PyValueError::new_err("there are no points")),
        }
        .map_err(failed)?;
        let placed = open.on_map(None).map_err(failed)?;
        job::run(progress, |on_progress| {
            let check = placed.check(band, &points, on_progress)?;
            if let Some((written, overwrite, units)) = &report {
                let name = file.as_ref().and_then(|file| file.file_name());
                let name = name.map(|name| name.to_string_lossy().into_owned());
                let own = features.as_ref().and_then(|it| it.info().crs.as_ref());
                let report = placed.accuracy_report(&AccuracyReport {
                    units: *units,
                    check: &check,
                    band,
                    points: name.as_deref().unwrap_or("points given by a script"),
                    points_crs: own.or(crs.as_ref()),
                    allowed,
                })?;
                let mut sources = vec![placed.raster().info().path.as_path()];
                sources.extend(file.as_deref());
                report.save(written, &sources, *overwrite)?;
            }
            Ok(check)
        })
    })??;
    let number = |value: Option<f64>| value.unwrap_or(f64::NAN);
    let unit = check.unit.as_deref();
    let hints = check.hints.iter().map(|hint| {
        let (kind, numbers): (&'static str, Vec<(&'static str, f64)>) = match *hint {
            Hint::Shift { offset } => ("shift", vec![("offset", offset)]),
            Hint::Geoid { offset, geoid } => ("geoid", vec![("offset", offset), ("geoid", geoid)]),
            // Below 1 when the points are in feet, which the ratio says.
            Hint::Feet { ratio, .. } => ("feet", vec![("ratio", ratio)]),
            Hint::Outside { outside, of } => (
                "outside",
                vec![("outside", outside as f64), ("of", of as f64)],
            ),
            Hint::Tilt { change, bearing } => {
                ("tilt", vec![("change", change), ("bearing", bearing)])
            }
        };
        SampledHint {
            kind,
            text: hint.text(unit),
            numbers: numbers.into_iter().collect(),
        }
    });
    Ok(Sampled {
        names: (check.points.iter())
            .map(|point| point.name.as_deref().map(str::to_owned))
            .collect(),
        xs: check.points.iter().map(|point| point.place.0).collect(),
        ys: check.points.iter().map(|point| point.place.1).collect(),
        heights: check
            .points
            .iter()
            .map(|point| number(point.height))
            .collect(),
        values: check
            .points
            .iter()
            .map(|point| number(point.surface))
            .collect(),
        differences: check
            .points
            .iter()
            .map(|point| number(point.difference()))
            .collect(),
        hints: hints.collect(),
        unit: check.unit,
        outside: check.outside,
        on_no_data: check.on_no_data,
        without_height: check.without_height,
        summary: check.summary.map(|summary| SampledSummary {
            count: summary.count,
            mean: summary.mean,
            standard_deviation: summary.spread,
            rmse: summary.rmse,
            mean_absolute: summary.mean_absolute,
            largest: summary.largest,
        }),
    })
}

/// How far lines are above a surface.
#[derive(IntoPyObject)]
pub struct Clear {
    routes: Vec<ClearRoute>,
    in_metres: bool,
    every: f64,
    notes: Vec<&'static str>,
}

#[derive(IntoPyObject)]
pub struct ClearRoute {
    name: String,
    clearance: Option<f64>,
    place: Option<(f64, f64)>,
    along: Option<f64>,
    height: Option<f64>,
    ground: Option<f64>,
    length: f64,
    without_ground: f64,
    without_height: f64,
    follows_ground: bool,
}

/// The lines come from a file, by default the routes of a mission.
#[pyfunction]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn clearance(
    py: Python,
    raster: &Raster,
    band: usize,
    file: PathBuf,
    layer: Option<String>,
    crs: Option<String>,
    heights_from: Option<String>,
    download: bool,
    progress: Progress,
) -> PyResult<Clear> {
    let crs = read(crs)?;
    let lines = py.detach(|| {
        let layer = match layer {
            Some(layer) => Some(layer),
            None => (layer_of_routes(&file).map_err(failed)?).map(str::to_owned),
        };
        job::run(None, |on_progress| {
            Features::open_layer(&file, layer.as_deref(), on_progress)
        })
    })?;
    let found = raster.open.with(py, |open| {
        let own = &open.raster;
        let said = (heights_from.as_deref())
            .map(|said| {
                let place = own.middle_in_degrees().ok_or_else(|| {
                    PyValueError::new_err(
                        "the surface does not say where it lies, so heights_from cannot be used",
                    )
                })?;
                HeightsFrom::asked(said, place).map_err(failed)
            })
            .transpose()?;
        let map = own.info().crs.clone();
        let placed = open.on_map(None).map_err(failed)?;
        let models = ModelFolder::usual();
        let asked = AboveSurface {
            band,
            map: map.as_ref(),
            lines: &lines,
            lines_crs: crs.as_ref(),
            said,
            models: &models,
        };
        job::run(progress, |on_progress| {
            let mut found = placed.clearance(&asked, on_progress);
            if let Err(ClearanceProblem::Heights(HeightsProblem::Missing(missing))) = &found
                && download
            {
                let web = Web::new(None);
                for model in missing {
                    models.download(model, &web, on_progress)?;
                }
                found = placed.clearance(&asked, on_progress);
            }
            match found {
                Err(ClearanceProblem::Other(error)) => Err(error),
                Err(ClearanceProblem::Heights(problem)) => Ok(Err(problem)),
                Ok(found) => Ok(Ok(found)),
            }
        })
    })??;
    let found = found.map_err(|problem| {
        let more = match problem {
            HeightsProblem::NotSaid => ". Say it with heights_from",
            HeightsProblem::Missing(_) => ". download=True gets it",
            HeightsProblem::NoWay(_) => "",
        };
        Error::new_err(format!("{}{more}", ClearanceProblem::Heights(problem)))
    })?;
    let routes = found.routes.iter().map(|route| ClearRoute {
        name: route.name.to_string(),
        clearance: route.lowest.map(|it| it.clearance),
        place: route.lowest.map(|it| it.place),
        along: route.lowest.map(|it| it.along),
        height: route.lowest.map(|it| it.height),
        ground: route.lowest.map(|it| it.ground),
        length: route.length,
        without_ground: route.without_ground,
        without_height: route.without_height,
        follows_ground: route.follows_ground,
    });
    Ok(Clear {
        routes: routes.collect(),
        in_metres: found.in_metres,
        every: found.every,
        notes: found.notes,
    })
}

fn values_along(
    py: Python,
    raster: &Raster,
    line: Corners,
    crs: Option<String>,
    band: usize,
) -> PyResult<(Profile, ProfileValues)> {
    let crs = read(crs)?;
    (raster.open.with(py, |open| {
        let own = open.raster.info().crs.clone();
        let ruler = Ruler::new(crs.as_ref().or(own.as_ref()))?;
        let placed = open.on_map(crs)?;
        let profile = Profile::along(&line, &ruler, placed.shorter_side())?;
        let found = placed.values_along(&profile, band)?;
        Ok((profile, found))
    })?)
    .map_err(failed)
}

fn along(profile: Profile, found: ProfileValues) -> Along {
    Along {
        distances: profile.points.iter().map(|it| it.distance).collect(),
        xs: profile.points.iter().map(|it| it.place.0).collect(),
        ys: profile.points.iter().map(|it| it.place.1).collect(),
        values: (found.values.into_iter())
            .map(|value| value.unwrap_or(f64::NAN))
            .collect(),
        unit: found.unit,
        in_metres: profile.in_metres,
    }
}

#[derive(IntoPyObject)]
pub enum Name {
    Text(String),
    Value(f64),
}

/// How much of a zone one value covers.
#[derive(IntoPyObject)]
pub struct ZoneValue {
    value: f64,
    pixels: u64,
    area: f64,
    percent: f64,
}

#[derive(IntoPyObject)]
pub struct Zone {
    name: Name,
    pixels: u64,
    area: f64,
    area_without_data: f64,
    sum: f64,
    mean: Option<f64>,
    lowest: Option<f64>,
    highest: Option<f64>,
    standard_deviation: Option<f64>,
    most_common: Option<f64>,
    in_metres: bool,
    /// Only when asked for.
    values: Option<Vec<ZoneValue>>,
}

/// Zones are the polygons of a file, named by one of its columns, or the equal values in a band of another raster.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn zones(
    py: Python,
    raster: &Raster,
    band: usize,
    polygons: Option<PolygonFile>,
    column: Option<String>,
    values: Option<Named>,
    values_band: usize,
    with_values: bool,
    progress: Progress,
) -> PyResult<Vec<Zone>> {
    let values = values
        .as_ref()
        .map(|values| values.source(py))
        .transpose()?;
    raster.open.with(py, |open| {
        let outlines = (polygons.as_ref())
            .map(|polygons| read_polygons(polygons, column.as_deref()))
            .transpose()?;
        let other = (values.as_ref().map(|values| values.open()))
            .transpose()
            .map_err(failed)?;
        let zones = match (&outlines, &other) {
            (Some(outlines), None) => Zones::Outlines(outlines),
            (None, Some(raster)) => Zones::Values {
                raster,
                band: values_band,
            },
            _ => {
                return Err(PyValueError::new_err(
                    "zones are the polygons of a file or the values of another raster",
                ));
            }
        };
        let zoned = job::run(progress, |on_progress| {
            open.raster.zones(band, &zones, on_progress)
        })?;
        let in_metres = zoned.in_metres;
        if with_values && zoned.value_table().is_none() {
            return Err(PyValueError::new_err(
                "values=True needs a band of whole numbers, such as classes, with at most 5000000 different values in all zones together",
            ));
        }
        let found = zoned.zones.into_iter().map(|zone| {
            let value = |pick: fn(&Values) -> f64| zone.values.as_ref().map(pick);
            let covered = (zone.value_areas.as_ref()).filter(|_| with_values).map(|areas| {
                (areas.iter())
                    .map(|it| ZoneValue {
                        value: it.value,
                        pixels: it.pixels,
                        area: it.area,
                        percent: zone.percent(it.area),
                    })
                    .collect()
            });
            Zone {
                values: covered,
                pixels: zone.pixels,
                area: zone.area,
                area_without_data: zone.area_without_data,
                sum: zone.sum,
                mean: value(|it| it.mean),
                lowest: value(|it| it.lowest),
                highest: value(|it| it.highest),
                standard_deviation: value(|it| it.standard_deviation),
                most_common: zone.most_common,
                in_metres,
                name: match zone.name {
                    ZoneName::Text(name) => Name::Text(name),
                    ZoneName::Value(value) => Name::Value(value),
                },
            }
        });
        Ok(found.collect())
    })?
}

/// What to compare a surface with.
#[derive(FromPyObject)]
pub enum Against {
    Level(f64),
    /// Follows from the heights along each outline.
    Rim(String),
    /// Another file and its band.
    Raster(Named, usize),
}

#[derive(IntoPyObject)]
pub struct Volume {
    name: Option<String>,
    above: f64,
    below: f64,
    net: f64,
    area: f64,
    area_without_data: f64,
    base: Option<(f64, f64)>,
    outline_with_data: Option<f64>,
    in_metres: bool,
    above_tonnes: Option<f64>,
    below_tonnes: Option<f64>,
    net_tonnes: Option<f64>,
}

/// Each with its x and y.
type Corners = Vec<(f64, f64)>;

/// Measures inside each of the `polygons` of a file or one of its layers, named by a column, or inside an `outline` with its coordinate system, or
/// everywhere. With a `density`, also the tonnes; with a `report`, writes the report of the piles into that HTML file, replacing it if asked.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn volumes(
    py: Python,
    raster: &Raster,
    band: usize,
    against: Against,
    polygons: Option<(PathBuf, Option<String>, Option<String>)>,
    outline: Option<(Corners, Option<String>)>,
    density: Option<f64>,
    report: Option<ReportAsked>,
    progress: Progress,
) -> PyResult<Vec<Volume>> {
    if let Some(density) = density
        && !(density.is_finite() && density > 0.0)
    {
        return Err(PyValueError::new_err(
            "the density must be a number more than 0, in tonnes for each cubic metre",
        ));
    }
    if report.is_some() && polygons.is_none() && outline.is_none() {
        return Err(PyValueError::new_err(
            "a report is of the piles inside an outline or polygons, and there are none",
        ));
    }
    let report = report.map(asked_report).transpose()?;
    let polygon_file = polygons.as_ref().map(|(file, ..)| file.clone());
    let (other, rim) = match &against {
        Against::Raster(other, band) => (Some((other.source(py)?, *band)), None),
        Against::Rim(name) => (None, Some(rim(name)?)),
        Against::Level(_) => (None, None),
    };
    raster.open.with(py, |open| {
        let outlines = match (polygons, outline) {
            (Some((file, layer, column)), _) => {
                Some(read_polygons(&(file, layer), column.as_deref())?)
            }
            (None, Some((corners, crs))) => Some(Outlines::one(vec![corners], read(crs)?)),
            (None, None) => None,
        };
        let other = (other.as_ref())
            .map(|(source, band)| source.open().map(|raster| (raster, *band)))
            .transpose()
            .map_err(failed)?;
        let base = match (&other, rim, against) {
            (Some((raster, band)), ..) => Base::Raster {
                raster,
                band: *band,
            },
            (None, Some(rim), _) => Base::Rim(rim),
            (None, None, Against::Level(level)) => Base::Level(level),
            _ => unreachable!("the others have been looked at above"),
        };
        let found = job::run(progress, |on_progress| {
            let share = if report.is_some() { 0.2 } else { 1.0 };
            let found = (open.raster).volumes(band, outlines.as_ref(), &base, &mut |done| {
                on_progress(done * share)
            })?;
            let weighable = density.is_none() || found.in_metres;
            if let (Some((file, overwrite, units)), Some(outlines), true) =
                (&report, &outlines, weighable)
            {
                let asked = StockpileReport {
                    units: *units,
                    band,
                    chosen: Some(&base),
                    density,
                };
                let report = (open.raster).stockpile_report(outlines, &asked, &mut |done| {
                    on_progress(share + done * (1.0 - share))
                })?;
                let mut sources = vec![open.raster.info().path.as_path()];
                sources.extend(
                    other
                        .as_ref()
                        .map(|(raster, _)| raster.info().path.as_path()),
                );
                sources.extend(polygon_file.as_deref());
                report.save(file, &sources, *overwrite)?;
            }
            Ok(found)
        })?;
        if density.is_some() && !found.in_metres {
            return Err(PyValueError::new_err(
                "a density needs a surface in metres, since it is in tonnes for each cubic metre",
            ));
        }
        let in_metres = found.in_metres;
        let tonnes = |volume: f64| density.map(|density| volume * density);
        let volumes = found.volumes.into_iter().map(|volume| Volume {
            above_tonnes: tonnes(volume.above),
            below_tonnes: tonnes(volume.below),
            net_tonnes: tonnes(volume.net()),
            net: volume.net(),
            name: volume.name,
            above: volume.above,
            below: volume.below,
            area: volume.area,
            area_without_data: volume.area_without_data,
            base: volume.base,
            outline_with_data: volume.rim_with_data,
            in_metres,
        });
        Ok(volumes.collect())
    })?
}

#[derive(IntoPyObject)]
pub struct Between {
    lower: f64,
    upper: f64,
    area: f64,
    above_lower: Option<f64>,
    below_upper: Option<f64>,
    in_metres: bool,
}

/// The area between two heights, everywhere, with what lies above the lower one and what is missing below the upper one.
#[pyfunction]
pub fn between(
    py: Python,
    raster: &Raster,
    band: usize,
    lower: f64,
    upper: f64,
    progress: Progress,
) -> PyResult<Between> {
    let Some(limits) = Range::new(lower, upper) else {
        return Err(PyValueError::new_err(
            "the lower height must be a number that is not higher than the upper one",
        ));
    };
    raster.open.with(py, |open| {
        let found = job::run(progress, |on_progress| {
            (open.raster).between(band, limits, on_progress)
        })?;
        Ok(Between {
            lower,
            upper,
            area: found.area,
            above_lower: found.above,
            below_upper: found.below,
            in_metres: found.in_metres,
        })
    })?
}

/// The water of a hollow, with its places on the map that was asked for.
#[derive(IntoPyObject)]
pub struct Filled {
    ground: f64,
    bottom: (f64, f64),
    bottom_height: f64,
    spill: (f64, f64),
    spill_height: f64,
    outlet: &'static str,
    holds_water: bool,
    level: f64,
    area: f64,
    volume: f64,
    deepest: f64,
    mean_depth: Option<f64>,
    unit: Option<String>,
    in_metres: bool,
    reduction: usize,
    levels: Vec<f64>,
    areas: Vec<f64>,
    volumes: Vec<f64>,
}

/// Fills the hollow that water from a place runs down to, and writes the depth of the water into `depths` if it is given.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn water(
    py: Python,
    raster: &Raster,
    at: (f64, f64),
    crs: Option<String>,
    band: usize,
    level: Option<f64>,
    least_depth: f64,
    depths: Option<(PathBuf, bool, bool)>,
    progress: Progress,
) -> PyResult<Filled> {
    let crs = read(crs)?;
    raster.open.with(py, |open| {
        if crs.is_some() && open.raster.info().crs.is_none() {
            return Err(Error::new_err(
                "the file names no coordinate system, so the place cannot be converted to it",
            ));
        }
        let path = open.raster.info().path.clone();
        let placed = open.on_map(crs).map_err(failed)?;
        let filling = Filling { level, least_depth };
        let water = job::run(progress, |on_progress| {
            placed.water(band, at, &filling, on_progress)
        })?;
        if let Some((result, overwrite, record)) = depths {
            (water.write_depths(&result, &[&path], overwrite, record)).map_err(failed)?;
        }
        Ok(Filled {
            ground: water.clicked,
            bottom: water.bottom,
            bottom_height: water.bottom_height,
            spill: water.spill.place,
            spill_height: water.spill.height,
            outlet: water.spill.outlet.name(),
            holds_water: water.holds_water,
            level: water.level,
            area: water.area,
            volume: water.volume,
            deepest: water.deepest,
            mean_depth: water.mean_depth(),
            in_metres: water.in_metres,
            reduction: water.reduction,
            levels: water.curve.iter().map(|it| it.level).collect(),
            areas: water.curve.iter().map(|it| it.area).collect(),
            volumes: water.curve.iter().map(|it| it.volume).collect(),
            unit: water.unit,
        })
    })?
}

/// A place where water stands, with its places in the coordinates of the raster.
#[derive(IntoPyObject)]
pub struct FoundPond {
    number: u32,
    place: &'static str,
    deepest: (f64, f64),
    depth: f64,
    level: f64,
    area: f64,
    volume: f64,
    drains: f64,
    spill: (f64, f64),
    unseen: f64,
    held_by: Option<&'static str>,
    rise: Option<f64>,
    after_rain: Option<FoundAfterRain>,
    seen: Option<FoundSeen>,
}

/// What was seen on site at a pond.
#[derive(IntoPyObject)]
pub struct FoundSeen {
    state: Option<&'static str>,
    measured: Option<f64>,
    on_path: bool,
    note: String,
}

/// What stands in a pond after some rain.
#[derive(IntoPyObject)]
pub struct FoundAfterRain {
    volume: f64,
    share: f64,
    depth: f64,
    area: f64,
}

/// What became of some rain.
#[derive(IntoPyObject)]
pub struct FoundRain {
    millimetres: f64,
    soaks: f64,
    fell: f64,
    soaked: f64,
    left: f64,
    stands: f64,
    elsewhere: f64,
}

#[derive(IntoPyObject)]
pub struct FoundPonds {
    ponds: Vec<FoundPond>,
    smaller: usize,
    unit: Option<String>,
    in_metres: bool,
    rain: Option<FoundRain>,
    not_found: usize,
}

/// Finds every place where water stands. `kinds` says what stands on the ground. Without it, that is found with `filter`: the window,
/// the slope in percent, the threshold, the scalar and the cell. Nothing stands there when it is `None` too. `small` is the least depth
/// and the least area, and `result` the file for the polygons and whether it may replace one. `rain` is how much falls, in millimetres, and how
/// much of it soaks into soft ground, in percent: where `soft` has marks, or a picture is green when its second part says so.
/// `checked` is a file of ponds that says what was seen on site, and its layer, and `report` the HTML file of the report, which shows
/// that picture under its map.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn ponds(
    py: Python,
    raster: &Raster,
    band: usize,
    kinds: Option<Named>,
    filter: Option<(f64, f64, f64, f64, f64)>,
    drains: Vec<(f64, f64)>,
    crs: Option<String>,
    small: (f64, f64),
    rain: Option<(f64, f64)>,
    soft: Option<(Named, bool)>,
    result: Option<(PathBuf, bool)>,
    checked: Option<(PathBuf, Option<String>)>,
    report: Option<ReportAsked>,
    progress: Progress,
) -> PyResult<FoundPonds> {
    let crs = read(crs)?;
    let report = report.map(asked_report).transpose()?;
    let kinds = kinds.map(|kinds| kinds.source(py)).transpose()?;
    let soft = soft
        .map(|(soft, is_picture)| PyResult::Ok((soft.source(py)?, is_picture)))
        .transpose()?;
    raster.open.with(py, |open| {
        if crs.is_some() && open.raster.info().crs.is_none() {
            return Err(Error::new_err(
                "the file names no coordinate system, so the drains cannot be converted to it",
            ));
        }
        let drains = open.on_map(crs).map_err(failed)?.pixels_at(&drains);
        let marks = (kinds.as_ref())
            .map(|kinds| kinds.open().map_err(failed))
            .transpose()?;
        let survey = open.raster.info().path.clone();
        let soft = (soft.as_ref())
            .map(|(soft, is_picture)| PyResult::Ok((soft.open().map_err(failed)?, *is_picture)))
            .transpose()?;
        let mut sources: Vec<&std::path::Path> = (marks.iter())
            .chain(soft.as_ref().map(|(soft, _)| soft))
            .map(|marks| marks.info().path.as_path())
            .collect();
        sources.extend(checked.as_ref().map(|(file, _)| file.as_path()));
        let rain = rain.map(|(depth, soaks)| Rain {
            depth: depth / 1000.0,
            soaks: soaks / 100.0,
        });
        // Known before the work.
        rain.as_ref().map(Rain::check).transpose().map_err(failed)?;
        if let Some((path, overwrite)) = &result {
            StandingWater::check_result(path, &survey, &sources, *overwrite).map_err(failed)?;
        }
        let standing = match (&marks, filter) {
            (Some(marks), _) => Some(Standing::Marked(marks)),
            (None, Some((window, slope, threshold, scalar, cell))) => {
                Some(Standing::Found(GroundFilter {
                    window,
                    slope: slope / 100.0,
                    threshold,
                    scalar,
                    cell,
                }))
            }
            (None, None) => None,
        };
        let small = SmallPonds {
            depth: small.0,
            area: small.1,
        };
        let needs_runoff = rain.is_some() || report.is_some() || checked.is_some();
        let drained = drains.len();
        let (water, after, checks, lost) = job::run(progress, |on_progress| {
            let checked = match &checked {
                Some((file, layer)) => {
                    let layer = Features::open_layer(file, layer.as_deref(), &mut |done| {
                        on_progress(done * 0.05)
                    })?;
                    Some(read_pond_checks(&layer, open.raster.info().crs.as_ref())?)
                }
                None => None,
            };
            let surface = RainSurface::new(&open.raster, band, standing, &mut |done| {
                on_progress(0.05 + done * 0.55)
            })?;
            let water = surface
                .standing_water(&drains, small, &mut |done| on_progress(0.6 + done * 0.2))?;
            let mut runoff = match needs_runoff {
                true => Some(surface.runoff(&water, &mut |done| on_progress(0.8 + done * 0.05))?),
                false => None,
            };
            let after = match (rain, &mut runoff) {
                (Some(rain), Some(runoff)) => {
                    if let Some((soft, is_picture)) = (soft.as_ref()).filter(|_| rain.soaks > 0.0) {
                        let soft = match is_picture {
                            true => Soft::Green(soft, GREEN),
                            false => Soft::Marked(soft),
                        };
                        surface.soften(&water, runoff, soft, &mut |done| {
                            on_progress(0.85 + done * 0.05)
                        })?;
                    }
                    Some(runoff.after(rain)?)
                }
                _ => None,
            };
            // Each pond has what the first polygon at its place says.
            let mut checks: Vec<Option<PondCheck>> = vec![None; water.ponds().len()];
            let mut lost = 0;
            if let (Some(checked), Some(runoff)) = (checked, &runoff) {
                let places: Vec<(f64, f64)> = checked.iter().map(|check| check.place).collect();
                let ponds = surface.ponds_at(&water, runoff, &places)?;
                for (check, pond) in checked.into_iter().zip(ponds) {
                    match pond {
                        Some(pond) if checks[pond].is_none() => checks[pond] = Some(check),
                        Some(_) => {}
                        None => lost += 1,
                    }
                }
            }
            if let Some((path, overwrite)) = &result
                && !water.ponds().is_empty()
            {
                let on_progress = &mut |done: f64| on_progress(0.9 + done * 0.05);
                match (&runoff, &after) {
                    (Some(runoff), Some(after)) => {
                        let of = (&surface, &water, after);
                        runoff.write_checked(
                            of,
                            path,
                            &sources,
                            *overwrite,
                            &checks,
                            on_progress,
                        )?;
                    }
                    _ => water.write_checked(path, &sources, *overwrite, &checks, on_progress)?,
                }
            }
            if let (Some((file, overwrite, units)), Some(runoff)) = (&report, &runoff) {
                let asked = PondReport {
                    after: after.as_ref(),
                    checks: &checks,
                    lost,
                    drains: drained,
                    picture: soft
                        .as_ref()
                        .filter(|(_, is_picture)| *is_picture)
                        .map(|(it, _)| it),
                    units: *units,
                };
                let made = surface.pond_report(&water, runoff, &asked, &mut |done| {
                    on_progress(0.95 + done * 0.05)
                })?;
                let mut all = vec![survey.as_path()];
                all.extend(&sources);
                all.extend(result.as_ref().map(|(path, _)| path.as_path()));
                made.save(file, &all, *overwrite)?;
            }
            Ok((water, after, checks, lost))
        })?;
        let ponds = water
            .ponds()
            .iter()
            .enumerate()
            .map(|(index, pond)| FoundPond {
                number: pond.number,
                place: pond.place.name(),
                deepest: pond.deepest,
                depth: pond.depth,
                level: pond.level,
                area: pond.area,
                volume: pond.volume,
                drains: pond.drains,
                spill: pond.spill,
                unseen: pond.unseen,
                held_by: pond.held_by.map(|it| it.name()),
                rise: pond.held_by.map(|it| it.height()),
                after_rain: after.as_ref().map(|after| {
                    let pond = after.ponds[index];
                    FoundAfterRain {
                        volume: pond.volume,
                        share: pond.share,
                        depth: pond.depth,
                        area: pond.area,
                    }
                }),
                seen: checks[index].as_ref().map(|check| FoundSeen {
                    state: check.state.name(),
                    measured: check.measured,
                    on_path: check.on_path,
                    note: check.note.clone(),
                }),
            });
        Ok(FoundPonds {
            ponds: ponds.collect(),
            smaller: water.smaller(),
            in_metres: water.in_metres(),
            unit: water.unit.clone(),
            rain: after.as_ref().map(|after| FoundRain {
                millimetres: after.rain.depth * 1000.0,
                soaks: after.rain.soaks * 100.0,
                fell: after.fell,
                soaked: after.soaked,
                left: after.left,
                stands: after.stands,
                elsewhere: after.elsewhere,
            }),
            not_found: lost,
        })
    })?
}

/// What can be seen from an eye, with its place on the map that was asked for.
#[derive(IntoPyObject)]
pub struct Seen {
    eye: (f64, f64),
    ground: f64,
    eye_height: f64,
    target_height: f64,
    as_far_as: Option<f64>,
    seen_area: f64,
    unseen_area: f64,
    unit: Option<String>,
    in_metres: bool,
    reduction: usize,
}

/// Works out what can be seen from a place, and writes what is seen into `seen` and how high a thing must be to be seen
/// into `heights_needed` if they are given.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn viewshed(
    py: Python,
    raster: &Raster,
    at: (f64, f64),
    crs: Option<String>,
    band: usize,
    eye_height: f64,
    target_height: f64,
    as_far_as: Option<f64>,
    seen: Option<PathBuf>,
    heights_needed: Option<PathBuf>,
    overwrite: bool,
    record: bool,
    progress: Progress,
) -> PyResult<Seen> {
    let crs = read(crs)?;
    raster.open.with(py, |open| {
        if crs.is_some() && open.raster.info().crs.is_none() {
            return Err(Error::new_err(
                "the file names no coordinate system, so the place cannot be converted to it",
            ));
        }
        let path = open.raster.info().path.clone();
        let placed = open.on_map(crs).map_err(failed)?;
        let seeing = Seeing {
            eye_height,
            target_height,
            as_far_as,
            pixels_per_cell: 1,
        };
        let viewshed = job::run(progress, |on_progress| {
            placed.viewshed(band, at, &seeing, on_progress)
        })?;
        for (file, sighting) in [
            (seen, Sighting::Seen),
            (heights_needed, Sighting::HeightNeeded),
        ] {
            if let Some(file) = file {
                (viewshed.write(&file, &[&path], overwrite, sighting, record)).map_err(failed)?;
            }
        }
        Ok(Seen {
            eye: viewshed.eye,
            ground: viewshed.ground,
            eye_height,
            target_height,
            as_far_as,
            seen_area: viewshed.seen_area,
            unseen_area: viewshed.unseen_area,
            unit: viewshed.unit,
            in_metres: viewshed.in_metres,
            reduction: viewshed.reduction,
        })
    })?
}

/// What filling the hollows of a layer and following its water found.
#[derive(IntoPyObject)]
pub struct Flowed {
    raised: u64,
    deepest: f64,
    largest_drained: Option<f64>,
    unit: Option<String>,
    in_metres: bool,
    tiles: usize,
    /// In hectares.
    stream_area: Option<f64>,
    stream_lines: Option<usize>,
    highest_order: Option<u32>,
    basin_count: Option<usize>,
    outline_count: Option<usize>,
}

/// The files that `flow` writes: the filled heights, the directions, the drained area, the streams, the basins and their
/// outlines.
#[derive(FromPyObject)]
pub struct FlowTo(
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
);

/// Fills the hollows of the heights, works out the direction of flow, the area that drains through each pixel, the streams and
/// the basins, and writes the files that are given. The area that streams drain is in hectares.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn flow(
    py: Python,
    raster: &Raster,
    band: usize,
    to: FlowTo,
    stream_area: Option<f64>,
    most_streams: Option<usize>,
    overwrite: bool,
    record: bool,
    progress: Progress,
) -> PyResult<Flowed> {
    raster.open.with(py, |open| {
        let files = FlowFiles {
            filled: to.0,
            directions: to.1,
            drained: to.2,
            streams: to.3,
            basins: to.4,
            basin_outlines: to.5,
            stream_area: stream_area.map(|hectares| hectares * 10_000.0),
            most_streams,
            record,
        };
        let flow = job::run(progress, |on_progress| {
            open.raster.flow(band, &files, overwrite, on_progress)
        })?;
        let bands = &open.raster.info().bands;
        let unit = (band.checked_sub(1).and_then(|index| bands.get(index)))
            .and_then(|band| band.height_unit())
            .map(str::to_owned);
        Ok(Flowed {
            raised: flow.raised,
            deepest: flow.deepest,
            largest_drained: flow.largest_drained,
            unit,
            in_metres: flow.in_metres,
            tiles: flow.tiles,
            stream_area: flow.stream_area.map(|area| area / 10_000.0),
            stream_lines: flow.streams,
            highest_order: flow.highest_order,
            basin_count: flow.basins,
            outline_count: flow.outlines,
        })
    })?
}

/// The flow of a whole layer, kept to ask about places. Its files go with it, but not from a forked process, whose copy
/// shares them with the one that worked it out.
#[pyclass(frozen, module = "geotiffy._engine")]
pub struct FlowField {
    process: u32,
    field: Option<geotiffy_core::FlowField>,
}

impl Drop for FlowField {
    fn drop(&mut self) {
        if self.process != std::process::id() {
            std::mem::forget(self.field.take());
        }
    }
}

impl FlowField {
    fn field(&self) -> PyResult<&geotiffy_core::FlowField> {
        match self.process == std::process::id() {
            true => self
                .field
                .as_ref()
                .ok_or_else(|| Error::new_err("the flow is gone")),
            false => Err(Error::new_err(
                "the flow was worked out before this process was forked: work it out again in this one",
            )),
        }
    }
}

/// Works out where water runs over the whole layer, and keeps it to ask about places.
#[pyfunction]
pub fn flow_field(
    py: Python,
    raster: &Raster,
    band: usize,
    progress: Progress,
) -> PyResult<(FlowField, Flowed)> {
    raster.open.with(py, |open| {
        let field = job::run(progress, |on_progress| {
            open.raster.flow_field(band, on_progress)
        })?;
        let flow = field.flow();
        let bands = &open.raster.info().bands;
        let unit = (band.checked_sub(1).and_then(|index| bands.get(index)))
            .and_then(|band| band.height_unit())
            .map(str::to_owned);
        let flowed = Flowed {
            raised: flow.raised,
            deepest: flow.deepest,
            largest_drained: flow.largest_drained,
            unit,
            in_metres: flow.in_metres,
            tiles: flow.tiles,
            stream_area: None,
            stream_lines: None,
            highest_order: None,
            basin_count: None,
            outline_count: None,
        };
        let field = FlowField {
            process: std::process::id(),
            field: Some(field),
        };
        Ok((field, flowed))
    })?
}

/// A hollow on the way of water.
#[derive(IntoPyObject)]
pub struct HollowOnTheWay {
    deepest: (f64, f64),
    depth: f64,
    level: f64,
    area: f64,
    along: f64,
    whole: bool,
}

/// The way of water from a place.
#[derive(IntoPyObject)]
pub struct WayOfWater {
    line: Vec<(f64, f64)>,
    along: Vec<f64>,
    length: f64,
    start_height: f64,
    end_height: f64,
    drop: f64,
    outlet: &'static str,
    hollows: Vec<HollowOnTheWay>,
    in_metres: bool,
}

/// Follows the water from a place to where it leaves the layer, and writes its line into `path` if it is given.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn downhill(
    py: Python,
    raster: &Raster,
    field: &FlowField,
    at: (f64, f64),
    crs: Option<String>,
    band: usize,
    least_depth: f64,
    path: Option<(PathBuf, bool)>,
    progress: Progress,
) -> PyResult<WayOfWater> {
    let crs = read(crs)?;
    let field = field.field()?;
    raster.open.with(py, |open| {
        if crs.is_some() && open.raster.info().crs.is_none() {
            return Err(Error::new_err(
                "the file names no coordinate system, so the place cannot be converted to it",
            ));
        }
        let source = open.raster.info().path.clone();
        let map = crs.clone().or_else(|| open.raster.info().crs.clone());
        let placed = open.on_map(crs).map_err(failed)?;
        let downhill = job::run(progress, |on_progress| {
            placed.downhill(field, band, at, least_depth, on_progress)
        })?;
        if let Some((result, overwrite)) = path {
            (downhill.write(&result, map.as_ref(), &[&source], overwrite)).map_err(failed)?;
        }
        let hollows = (downhill.hollows.iter())
            .map(|hollow| HollowOnTheWay {
                deepest: hollow.deepest,
                depth: hollow.depth,
                level: hollow.level,
                area: hollow.area,
                along: downhill.along[hollow.points.0],
                whole: hollow.is_whole,
            })
            .collect();
        Ok(WayOfWater {
            length: downhill.length,
            start_height: downhill.start_height,
            end_height: downhill.end_height,
            drop: downhill.drop(),
            outlet: match downhill.end {
                Outlet::NoData => "no data",
                _ => "edge",
            },
            hollows,
            in_metres: downhill.in_metres,
            line: downhill.line,
            along: downhill.along,
        })
    })?
}

/// The land that drains to a place.
#[derive(IntoPyObject)]
pub struct DrainedTo {
    outlet: (f64, f64),
    moved: f64,
    area: f64,
    pixels: u64,
    in_metres: bool,
}

/// Finds the land that drains to a place, and writes a polygon around it into `watershed` if it is given.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn drains_to(
    py: Python,
    raster: &Raster,
    field: &FlowField,
    at: (f64, f64),
    crs: Option<String>,
    snap: usize,
    watershed: Option<(PathBuf, bool)>,
    progress: Progress,
) -> PyResult<DrainedTo> {
    let crs = read(crs)?;
    let field = field.field()?;
    raster.open.with(py, |open| {
        if crs.is_some() && open.raster.info().crs.is_none() {
            return Err(Error::new_err(
                "the file names no coordinate system, so the place cannot be converted to it",
            ));
        }
        let source = open.raster.info().path.clone();
        let placed = open.on_map(crs).map_err(failed)?;
        let found = job::run(progress, |on_progress| {
            placed.drains_to(field, at, snap, on_progress)
        })?;
        if let Some((result, overwrite)) = watershed {
            (found.write(&result, &[&source], overwrite)).map_err(failed)?;
        }
        Ok(DrainedTo {
            outlet: found.outlet,
            moved: found.moved,
            area: found.area,
            pixels: found.cells,
            in_metres: found.in_metres,
        })
    })?
}

fn rim(name: &str) -> PyResult<Rim> {
    Ok(match name {
        "plane" => Rim::Plane,
        "lowest" => Rim::Lowest,
        "mean" => Rim::Mean,
        _ => return Err(unknown("base", name, "plane, lowest or mean")),
    })
}

#[derive(IntoPyObject)]
pub struct Difference {
    difference: f64,
    column: usize,
    row: usize,
    x: Option<f64>,
    y: Option<f64>,
}

#[derive(IntoPyObject)]
pub struct ComparedBand {
    same: bool,
    pixels: u64,
    different: u64,
    only_first: u64,
    only_second: u64,
    mean: Option<f64>,
    root_mean_square: Option<f64>,
    largest: Option<Difference>,
}

#[derive(IntoPyObject)]
pub struct Comparison {
    same: bool,
    same_size: bool,
    same_place: bool,
    same_crs: bool,
    same_number_of_bands: bool,
    obstacle: Option<String>,
    resampled: bool,
    bands: Vec<ComparedBand>,
}

#[pyfunction]
pub fn compare(
    py: Python,
    raster: &Raster,
    other: Named,
    tolerance: f64,
    progress: Progress,
) -> PyResult<Comparison> {
    let other = other.source(py)?;
    raster.open.with(py, |open| {
        let other = other.open().map_err(failed)?;
        let found = job::run(progress, |on_progress| {
            open.raster.compare(&other, tolerance, on_progress)
        })?;
        let same = found.is_same();
        let bands = found.bands.into_iter().map(|band| ComparedBand {
            same: band.is_same(),
            pixels: band.pixels,
            different: band.different,
            only_first: band.only_first,
            only_second: band.only_second,
            mean: band.differences.as_ref().map(|it| it.mean),
            root_mean_square: band.differences.as_ref().map(|it| it.root_mean_square),
            largest: (band.differences.and_then(|it| it.largest)).map(|it| Difference {
                difference: it.difference,
                column: it.column,
                row: it.row,
                x: it.place.map(|place| place.0),
                y: it.place.map(|place| place.1),
            }),
        });
        Ok(Comparison {
            same,
            same_size: found.same_size,
            same_place: found.same_place,
            same_crs: found.same_crs,
            same_number_of_bands: found.same_number_of_bands,
            obstacle: found.obstacle,
            resampled: found.is_resampled,
            bands: bands.collect(),
        })
    })?
}

#[derive(IntoPyObject)]
pub struct Damage {
    band: Option<usize>,
    overview: usize,
    in_mask: bool,
    window: (usize, usize, usize, usize),
    message: String,
}

/// The number of blocks, how many of them are damaged, and what the first of those are.
#[pyfunction]
pub fn validate(
    py: Python,
    raster: &Raster,
    progress: Progress,
) -> PyResult<(usize, usize, Vec<Damage>)> {
    raster.open.with(py, |open| {
        let check = job::run(progress, |on_progress| open.raster.check(on_progress))?;
        let damage = check.damage.into_iter().map(|it| Damage {
            band: it.band,
            overview: it.overview,
            in_mask: it.mask,
            window: (it.window.x, it.window.y, it.window.width, it.window.height),
            message: it.message,
        });
        Ok((check.blocks, check.damaged, damage.collect()))
    })?
}

/// Sections across a line. Not a number where there is no data.
#[derive(IntoPyObject)]
pub struct SectionsFound {
    length: f64,
    in_metres: bool,
    units: Vec<Option<String>>,
    crossing: Vec<(usize, usize)>,
    sections: Vec<SectionFound>,
    volumes: Option<SectionVolumes>,
}

#[derive(IntoPyObject)]
pub struct SectionFound {
    along: f64,
    x: f64,
    y: f64,
    left: (f64, f64),
    right: (f64, f64),
    offsets: Vec<f64>,
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// For each surface, at each place.
    values: Vec<Vec<f64>>,
    cut_area: Option<f64>,
    fill_area: Option<f64>,
    without_data: Option<f64>,
    cut_to_next: Option<f64>,
    fill_to_next: Option<f64>,
}

#[derive(IntoPyObject)]
pub struct SectionVolumes {
    cut: f64,
    fill: f64,
    grid_cut: f64,
    grid_fill: f64,
}

/// Sections across a line over surfaces that are opened anew, with the cut and fill of the second against the first when there
/// are two, and a drawing of them when one is asked for, whose layers have `names`.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn sections(
    py: Python,
    sources: Vec<Named>,
    names: Vec<String>,
    line: Corners,
    every: f64,
    width: f64,
    crs: Option<String>,
    band: usize,
    drawing: Option<PathBuf>,
    overwrite: bool,
    progress: Progress,
) -> PyResult<SectionsFound> {
    let crs = read(crs)?;
    let sources: Vec<Source> = (sources.iter())
        .map(|source| source.source(py))
        .collect::<PyResult<_>>()?;
    if sources.is_empty() {
        return Err(PyValueError::new_err("sections take one surface or more"));
    }
    py.detach(|| {
        let rasters: Vec<geotiffy_core::Raster> = (sources.iter())
            .map(|source| source.open().map_err(failed))
            .collect::<PyResult<_>>()?;
        let map = crs.or_else(|| rasters[0].info().crs.clone());
        let placed: Vec<PlacedRaster> = (rasters.into_iter())
            .map(|raster| PlacedRaster::new(raster, map.as_ref()))
            .collect::<geotiffy_core::Result<_>>()
            .map_err(failed)?;
        let step = (placed.iter())
            .map(PlacedRaster::shorter_side)
            .fold(f64::INFINITY, f64::min);
        let ruler = Ruler::new(map.as_ref()).map_err(failed)?;
        let sections = Sections::across(&line, &ruler, every, width, step).map_err(failed)?;
        let bands: Vec<(&PlacedRaster, usize)> = placed.iter().map(|it| (it, band)).collect();
        let two = placed.len() == 2;
        let (values, compared) = job::run(progress, |on_progress| {
            let share = if two { 0.5 } else { 1.0 };
            let values = sections.values(&bands, &mut |done| on_progress(done * share))?;
            let compared = match two {
                true => {
                    let compared = sections.compare(&values, 0, 1)?;
                    let grid = sections.volumes_in_strip(
                        (placed[0].raster(), band),
                        (placed[1].raster(), band),
                        map.as_ref(),
                        &mut |done| on_progress(0.5 + done * 0.5),
                    )?;
                    Some((compared, grid))
                }
                false => None,
            };
            if let Some(drawing) = &drawing {
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let files: Vec<&std::path::Path> = (placed.iter())
                    .map(|it| it.raster().info().path.as_path())
                    .collect();
                sections.write_drawing(&values, &names, drawing, &files, overwrite)?;
            }
            Ok((values, compared))
        })?;
        let number = |value: &Option<f64>| value.unwrap_or(f64::NAN);
        let list = (sections.list.iter().zip(&values).enumerate())
            .map(|(index, (section, found))| {
                let [left, right] = section.ends();
                let points = &section.across.points;
                let area = compared.as_ref().map(|(it, _)| it.areas[index]);
                let next = compared.as_ref().and_then(|(it, _)| it.between.get(index));
                SectionFound {
                    along: section.along,
                    x: section.centre.0,
                    y: section.centre.1,
                    left,
                    right,
                    offsets: (0..points.len()).map(|it| section.offset(it)).collect(),
                    xs: points.iter().map(|it| it.place.0).collect(),
                    ys: points.iter().map(|it| it.place.1).collect(),
                    values: (found.iter())
                        .map(|it| it.values.iter().map(number).collect())
                        .collect(),
                    cut_area: area.map(|it| it.cut),
                    fill_area: area.map(|it| it.fill),
                    without_data: area.map(|it| it.without_data),
                    cut_to_next: next.map(|it| it.cut),
                    fill_to_next: next.map(|it| it.fill),
                }
            })
            .collect();
        Ok(SectionsFound {
            length: sections.length,
            in_metres: sections.in_metres,
            units: (values.first().into_iter().flatten())
                .map(|it| it.unit.clone())
                .collect(),
            crossing: sections.crossing.clone(),
            sections: list,
            volumes: compared.map(|(compared, grid)| SectionVolumes {
                cut: compared.total.cut,
                fill: compared.total.fill,
                grid_cut: grid.cut,
                grid_fill: grid.fill,
            }),
        })
    })
}
