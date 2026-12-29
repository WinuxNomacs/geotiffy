//! Shapes made from the shapes of features: buffers, dissolving, hulls, centroids, simplifying and the other tools. The
//! Python code in `_vector.py` gives them their shape.

use std::path::PathBuf;
use std::sync::Arc;

use geotiffy_core::{
    Buffering, ColumnJoin, Corners, Density, DistanceToFeatures, Draping, Ends, FeatureValues,
    Features, Grouping, Hull, Interpolating, Interpolation, LineFile, LocationJoin, Matches,
    Nearest, Overlap, Overlay, PointValues, PolygonStatistic, Rasterizing, Relation, ShapeProblem,
    ShapesMade, StatisticsIn, ValuesAt,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use crate::options::{Options, unknown};
use crate::raster::Raster;
use crate::vectors::{Placed, checked, select};
use crate::{crs, job};

/// A tool and its options, as `_vector.py` gives them: its name, a number, words and a flag.
///
/// - `("buffer", distance, [ends, corners], dissolve)`
/// - `("dissolve", None, columns, False)`
/// - `("hull", concavity or None, columns, each)`
/// - `("centroids", None, [], inside)`
/// - `("simplify", tolerance, [], False)` and `("densify", longest, [], False)`
/// - `("reproject", None, [PROJJSON], False)`
/// - `("fix" | "outlines" | "parts", None, [], False)`
/// - `("polygons", None, [], enclosed)`
/// - `("delaunay", None, [], False)` and `("voronoi", margin, [], False)`, whose `left_out` counts the corners made one with
///   another feature's
type Tool = (String, Option<f64>, Vec<String>, bool);

/// What a tool made: how many features were saved, how many gave no shape, what "fix" could not mend, each feature
/// counted from 0 with its problem, and what the new file does not keep.
type Made = (usize, usize, Vec<(usize, String)>, Vec<String>);

fn wrong(text: String) -> PyErr {
    PyValueError::new_err(text)
}

/// The features of a layer, said to be in `assumed` when they say no coordinate system, as for a table of points.
pub fn features_of(placed: &Placed, assumed: Option<String>) -> PyResult<Arc<Features>> {
    let features = placed.0.features();
    match crs::read(assumed)? {
        Some(crs) if features.info().crs.is_none() => {
            Ok(Arc::new((**features).clone().assuming(crs)))
        }
        _ => Ok(Arc::clone(features)),
    }
}

/// The columns named, counted from 0.
fn columns(features: &Features, names: &[String]) -> PyResult<Vec<usize>> {
    (names.iter())
        .map(|name| {
            (features.column_named(name))
                .ok_or_else(|| wrong(format!("there is no column \"{name}\"")))
        })
        .collect()
}

/// Makes new features of the features, or of those of `rows`, with a tool, and writes them into a new file.
#[pyfunction]
#[pyo3(signature = (placed, tool, file, rows=None, layer=None, overwrite=false, progress=None, assumed=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn make_shapes(
    py: Python,
    placed: PyRef<Placed>,
    tool: Tool,
    file: PathBuf,
    rows: Option<Vec<usize>>,
    layer: Option<String>,
    overwrite: bool,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
) -> PyResult<Made> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    let (name, given, words, flag) = tool;
    let tools = [
        "buffer",
        "dissolve",
        "hull",
        "centroids",
        "simplify",
        "densify",
        "reproject",
        "fix",
        "outlines",
        "parts",
        "polygons",
        "delaunay",
        "voronoi",
    ];
    if !tools.contains(&name.as_str()) {
        return Err(wrong(format!("there is no tool {name:?}")));
    }
    let needed = || given.ok_or_else(|| wrong(format!("{name} needs a number")));
    let word = |index: usize| words.get(index).map_or("", String::as_str);
    let to = match name.as_str() {
        "reproject" => Some(
            crs::read(words.first().cloned())?
                .ok_or_else(|| wrong("reproject needs a coordinate system".to_owned()))?,
        ),
        _ => None,
    };
    let grouping = match (name.as_str(), flag) {
        ("hull", true) => Grouping::Each,
        ("hull", false) if words.is_empty() => Grouping::All,
        ("hull", false) => Grouping::By(columns(&features, &words)?),
        _ => Grouping::All,
    };
    let by = match name.as_str() {
        "dissolve" => columns(&features, &words)?,
        _ => Vec::new(),
    };
    let buffering = match name.as_str() {
        "buffer" => Some(Buffering {
            distance: needed()?,
            ends: match word(0) {
                "round" => Ends::Round,
                "square" => Ends::Square,
                "flat" => Ends::Flat,
                other => {
                    return Err(wrong(format!(
                        "ends are round, square or flat, and not {other:?}"
                    )));
                }
            },
            corners: match word(1) {
                "round" => Corners::Round,
                "mitred" => Corners::Mitred,
                "bevelled" => Corners::Bevelled,
                other => {
                    return Err(wrong(format!(
                        "corners are round, mitred or bevelled, and not {other:?}"
                    )));
                }
            },
            dissolve: flag,
        }),
        _ => None,
    };
    let number = match name.as_str() {
        "simplify" | "densify" | "voronoi" => needed()?,
        _ => f64::NAN,
    };
    let hull = match given {
        Some(concavity) if name == "hull" => Hull::Concave(concavity),
        _ => Hull::Convex,
    };
    let among = rows.as_deref();
    py.detach(|| {
        job::run(progress, |on_progress| {
            let mut left = Vec::new();
            let made = match name.as_str() {
                "buffer" => features.buffer(
                    buffering.as_ref().expect("made for a buffer"),
                    among,
                    on_progress,
                )?,
                "dissolve" => features.dissolve(&by, among, on_progress)?,
                "hull" => features.hulls(hull, &grouping, among, on_progress)?,
                "centroids" => features.centroids(flag, among, on_progress)?,
                "simplify" => features.simplify(number, among, on_progress)?,
                "densify" => features.densify(number, among, on_progress)?,
                "reproject" => {
                    let to = to.as_ref().expect("made for reprojecting");
                    features.reproject(to, among, on_progress)?
                }
                "fix" => {
                    let (made, problems) = features.fix_shapes(among, on_progress)?;
                    left = problems;
                    made
                }
                "outlines" => features.outlines(among, on_progress)?,
                "parts" => features.parts(among, on_progress)?,
                "delaunay" => features.delaunay(among, on_progress)?,
                "voronoi" => features.voronoi(number, among, on_progress)?,
                _ if flag => features.enclosed(among, on_progress)?,
                _ => features.lines_to_polygons(among, on_progress)?,
            };
            let ShapesMade { features, left_out } = made;
            let notes = features.not_kept(LineFile::named(&file)?, None)?;
            let saved = features.save(&file, layer.as_deref(), None, overwrite, on_progress)?;
            Ok((saved, left_out, told(left), notes))
        })
    })
}

/// How to find the values of pixels, as `_vector.py` gives it: "triangles" or "distance", the power, how many points and
/// how near they must be.
type By = (String, f64, usize, Option<f64>);

/// What `interpolate` made: from how many points, and how many corners were made one with another, had no value, or lay
/// outside the coordinate system of the result.
type Interpolated = (usize, usize, usize, usize);

/// Makes a raster of the values of the features, or of those of `rows`, between their points and corners: of their heights,
/// or of the column of `values`.
#[pyfunction]
#[pyo3(signature = (placed, file, by, values, options, rows=None, progress=None, assumed=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn interpolate(
    py: Python,
    placed: PyRef<Placed>,
    file: PathBuf,
    by: By,
    values: Option<String>,
    options: Options,
    rows: Option<Vec<usize>>,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
) -> PyResult<Interpolated> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    let (name, power, points, within) = by;
    let by = match name.as_str() {
        "triangles" => Interpolation::Triangles,
        "distance" => Interpolation::Distance {
            power,
            points,
            within,
        },
        other => {
            return Err(unknown(
                "way to interpolate",
                other,
                "triangles or distance",
            ));
        }
    };
    let values = match values {
        Some(name) => PointValues::Column(columns(&features, &[name])?[0]),
        None => PointValues::Heights,
    };
    py.detach(|| {
        let how = Interpolating {
            by,
            values,
            options: options.read()?,
        };
        let made = job::run(progress, |on_progress| {
            features.interpolate(&how, rows.as_deref(), &file, on_progress)
        })?;
        Ok((made.points, made.merged, made.without_value, made.outside))
    })
}

/// Makes a heatmap of the points of the features, or of those of `rows`, or with `of_points` false the density of their
/// lines, within `radius`, each weighted by the column `weight`. How many points or lines counted, and how many features
/// had no weight or lay outside the coordinate system of the result.
#[pyfunction]
#[pyo3(signature = (placed, file, of_points, radius, weight, options, rows=None, progress=None, assumed=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn density(
    py: Python,
    placed: PyRef<Placed>,
    file: PathBuf,
    of_points: bool,
    radius: f64,
    weight: Option<String>,
    options: Options,
    rows: Option<Vec<usize>>,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
) -> PyResult<(usize, usize, usize)> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    let weight = match weight {
        Some(name) => Some(columns(&features, &[name])?[0]),
        None => None,
    };
    py.detach(|| {
        let how = Density {
            radius,
            weight,
            options: options.read()?,
        };
        let made = job::run(progress, |on_progress| match of_points {
            true => features.heatmap(&how, rows.as_deref(), &file, on_progress),
            false => features.line_density(&how, rows.as_deref(), &file, on_progress),
        })?;
        Ok((made.used, made.without_value, made.outside))
    })
}

/// A radius for a heatmap of the points of the features, or of those of `rows`, each weighted by the column `weight`: in
/// the units of the layer, and in metres where those are degrees.
#[pyfunction]
#[pyo3(signature = (placed, weight, rows=None))]
pub fn suggested_radius(
    py: Python,
    placed: PyRef<Placed>,
    weight: Option<String>,
    rows: Option<Vec<usize>>,
) -> PyResult<Option<f64>> {
    let features = Arc::clone(placed.0.features());
    drop(placed);
    let rows = checked(&features, rows)?;
    let weight = match weight {
        Some(name) => Some(columns(&features, &[name])?[0]),
        None => None,
    };
    py.detach(|| {
        (features.suggested_radius(weight, rows.as_deref()))
            .map_err(|error| wrong(error.to_string()))
    })
}

/// Puts the features, or those of `rows`, on pixels: 1, the values of the column `values`, or with `heights` their heights,
/// where several cover a pixel by `overlap`, "last", "sum", "lowest" or "highest". How many features gave a value, how many
/// had none or lay outside the coordinate system of the result, and the kind of numbers of the result.
#[pyfunction]
#[pyo3(signature = (placed, file, values, heights, overlap, all_touched, elsewhere, options, rows=None, progress=None, assumed=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn rasterize(
    py: Python,
    placed: PyRef<Placed>,
    file: PathBuf,
    values: Option<String>,
    heights: bool,
    overlap: String,
    all_touched: bool,
    elsewhere: Option<f64>,
    options: Options,
    rows: Option<Vec<usize>>,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
) -> PyResult<(usize, usize, usize, &'static str)> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    let values = match (values, heights) {
        (Some(name), _) => FeatureValues::Column(columns(&features, &[name])?[0]),
        (None, true) => FeatureValues::Heights,
        (None, false) => FeatureValues::One,
    };
    let overlap = match overlap.as_str() {
        "last" => Overlap::Last,
        "sum" => Overlap::Sum,
        "lowest" => Overlap::Lowest,
        "highest" => Overlap::Highest,
        other => {
            return Err(unknown("overlap", other, "last, sum, lowest or highest"));
        }
    };
    py.detach(|| {
        let how = Rasterizing {
            values,
            overlap,
            all_touched,
            elsewhere,
            options: options.read()?,
        };
        let made = job::run(progress, |on_progress| {
            features.rasterize(&how, rows.as_deref(), &file, on_progress)
        })?;
        Ok((
            made.features,
            made.without_value,
            made.outside,
            made.numbers.name(),
        ))
    })
}

/// How far each pixel lies from the nearest of the features, or of those of `rows`, within `within`: how many were measured
/// to.
#[pyfunction]
#[pyo3(signature = (placed, file, within, options, rows=None, progress=None, assumed=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn distance_to_features(
    py: Python,
    placed: PyRef<Placed>,
    file: PathBuf,
    within: Option<f64>,
    options: Options,
    rows: Option<Vec<usize>>,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
) -> PyResult<u64> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    py.detach(|| {
        let how = DistanceToFeatures {
            within,
            options: options.read()?,
        };
        let made = job::run(progress, |on_progress| {
            features.distance(&how, rows.as_deref(), &file, on_progress)
        })?;
        Ok(made.found)
    })
}

fn told(problems: Vec<ShapeProblem>) -> Vec<(usize, String)> {
    (problems.into_iter())
        .map(|problem| (problem.feature, problem.problem))
        .collect()
}

/// What is wrong with the shapes of the features, or of those of `rows`: each feature counted from 0, with its problem.
#[pyfunction]
#[pyo3(signature = (placed, rows=None))]
pub fn check_shapes(
    py: Python,
    placed: PyRef<Placed>,
    rows: Option<Vec<usize>>,
) -> PyResult<Vec<(usize, String)>> {
    let features = Arc::clone(placed.0.features());
    drop(placed);
    let rows = checked(&features, rows)?;
    py.detach(|| {
        job::run(None, |on_progress| {
            features.check_shapes(rows.as_deref(), on_progress)
        })
    })
    .map(told)
}

/// Merges layers into one, in the coordinate system of the first, with a column that names the layer each feature came
/// from, and writes it into a new file. Returns how many features it holds, and what the new file does not keep.
#[pyfunction]
#[pyo3(signature = (layers, file, layer=None, overwrite=false, progress=None))]
pub fn merge_vectors(
    py: Python,
    layers: Vec<(String, PyRef<Placed>, Option<String>)>,
    file: PathBuf,
    layer: Option<String>,
    overwrite: bool,
    progress: Option<Py<PyAny>>,
) -> PyResult<(usize, Vec<String>)> {
    let mut all = Vec::with_capacity(layers.len());
    for (name, placed, assumed) in layers {
        all.push((name, features_of(&placed, assumed)?));
    }
    py.detach(|| {
        job::run(progress, |on_progress| {
            let named: Vec<(String, &Features)> = (all.iter())
                .map(|(name, features)| (name.clone(), &**features))
                .collect();
            let merged = Features::merge(&named, on_progress)?;
            let notes = merged.not_kept(LineFile::named(&file)?, None)?;
            let saved = merged.save(&file, layer.as_deref(), None, overwrite, on_progress)?;
            Ok((saved, notes))
        })
    })
}

/// The other layer of a tool that takes two: features that Python read, or for a join, a plain table by its file and
/// the name of its layer.
#[derive(FromPyObject)]
pub enum OtherLayer<'py> {
    Placed(PyRef<'py, Placed>),
    Table(PathBuf, Option<String>),
}

/// The tests of a join or a selection by location, by their names.
fn relations(words: &[String]) -> PyResult<Vec<Relation>> {
    (words.iter())
        .map(|word| match word.as_str() {
            "intersects" => Ok(Relation::Intersects),
            "touches" => Ok(Relation::Touches),
            "within" => Ok(Relation::Within),
            "contains" => Ok(Relation::Contains),
            "crosses" => Ok(Relation::Crosses),
            "overlaps" => Ok(Relation::Overlaps),
            "equals" => Ok(Relation::Equals),
            "apart" => Ok(Relation::Apart),
            other => Err(wrong(format!(
                "a test is intersects, touches, within, contains, crosses, overlaps, equals or apart, and not {other:?}"
            ))),
        })
        .collect()
}

/// What a feature gets that matches several, by its name: "most" for a join by location, "first" for one by a column.
fn matches(word: &str, most: &str) -> PyResult<Matches> {
    match word {
        "each" => Ok(Matches::Each),
        "summaries" => Ok(Matches::Summaries),
        _ if word == most => Ok(Matches::Most),
        other => Err(wrong(format!(
            "matches are each, {most} or summaries, and not {other:?}"
        ))),
    }
}

/// The other layer's features, and those of `rows` or that `expression` picks.
fn other_features(
    py: Python,
    other: OtherLayer,
    rows: Option<Vec<usize>>,
    expression: Option<String>,
    assumed: Option<String>,
) -> PyResult<(Arc<Features>, Option<Vec<usize>>)> {
    let features = match other {
        OtherLayer::Placed(placed) => features_of(&placed, assumed)?,
        OtherLayer::Table(file, layer) => Arc::new(py.detach(|| {
            job::run(None, |on_progress| {
                Features::open_table(&file, layer.as_deref(), on_progress)
            })
        })?),
    };
    let rows = match expression {
        Some(expression) => Some(select(py, &features, &expression)?),
        None => checked(&features, rows)?,
    };
    Ok((features, rows))
}

/// Makes new features of the features, or of those of `rows`, with those of another layer, or of those of `other_rows` or
/// `other_where`, and writes them into a new file. `None` for `other` is the layer with itself, which only "crossings"
/// takes.
///
/// - `("clip" | "difference" | "intersection" | "symmetrical_difference" | "union" | "split" | "crossings", None, [],
///   False)`
/// - `("join", None, [column, the other's column, matches], keep_unmatched)`: `other` may be a table
/// - `("join_location", None, [matches, test, ...], keep_unmatched)`
/// - `("count_in", None, [] or [weight], lengths)`
/// - `("nearest", within or None, [count], keep_unmatched)`
#[pyfunction]
#[pyo3(signature = (placed, other, tool, file, rows=None, other_rows=None, other_where=None, layer=None, overwrite=false, progress=None, assumed=None, other_assumed=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn pair_shapes(
    py: Python,
    placed: PyRef<Placed>,
    other: Option<OtherLayer>,
    tool: Tool,
    file: PathBuf,
    rows: Option<Vec<usize>>,
    other_rows: Option<Vec<usize>>,
    other_where: Option<String>,
    layer: Option<String>,
    overwrite: bool,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
    other_assumed: Option<String>,
) -> PyResult<Made> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    let (name, given, words, flag) = tool;
    let tools = [
        "clip",
        "difference",
        "intersection",
        "symmetrical_difference",
        "union",
        "split",
        "crossings",
        "join",
        "join_location",
        "count_in",
        "nearest",
    ];
    if !tools.contains(&name.as_str()) {
        return Err(wrong(format!("there is no tool {name:?}")));
    }
    if matches!(other, Some(OtherLayer::Table(..))) && name != "join" {
        return Err(wrong(format!(
            "{name} takes a layer that geotiffy.open_vector read: only join takes a plain table"
        )));
    }
    let other = match other {
        Some(other) => Some(other_features(
            py,
            other,
            other_rows,
            other_where,
            other_assumed,
        )?),
        None if name == "crossings" => None,
        None => return Err(wrong(format!("{name} takes another layer"))),
    };
    let theirs = || other.as_ref().expect("given for all tools but crossings");
    let word = |index: usize| words.get(index).map_or("", String::as_str);
    let column = |layer: &Features, index: usize| columns(layer, &words[index..=index]);
    let by_column = match name.as_str() {
        "join" => Some(ColumnJoin {
            columns: (column(&features, 0)?[0], column(&theirs().0, 1)?[0]),
            matches: matches(word(2), "first")?,
            keep_unmatched: flag,
        }),
        _ => None,
    };
    let by_location = match name.as_str() {
        "join_location" => Some(LocationJoin {
            tests: relations(&words[1..])?,
            matches: matches(word(0), "most")?,
            keep_unmatched: flag,
        }),
        _ => None,
    };
    let weight = match (name.as_str(), words.is_empty()) {
        ("count_in", false) => Some(column(&theirs().0, 0)?[0]),
        _ => None,
    };
    let nearest = match name.as_str() {
        "nearest" => Some(Nearest {
            count: word(0)
                .parse()
                .map_err(|_| wrong(format!("a count is a whole number, and not {:?}", word(0))))?,
            within: given,
            keep_unmatched: flag,
        }),
        _ => None,
    };
    let among = rows.as_deref();
    py.detach(|| {
        job::run(progress, |on_progress| {
            let (other, other_among) = match &other {
                Some((other, rows)) => (Some(&**other), rows.as_deref()),
                None => (None, None),
            };
            let other_one = || other.expect("given for all tools but crossings");
            let overlay = match name.as_str() {
                "clip" => Some(Overlay::Clip),
                "difference" => Some(Overlay::Difference),
                "intersection" => Some(Overlay::Intersection),
                "symmetrical_difference" => Some(Overlay::SymmetricalDifference),
                "union" => Some(Overlay::Union),
                _ => None,
            };
            let made = match name.as_str() {
                _ if let Some(how) = overlay => {
                    features.overlay(how, other_one(), among, other_among, on_progress)?
                }
                "split" => features.split(other_one(), among, other_among, on_progress)?,
                "crossings" => features.crossings(other, among, other_among, on_progress)?,
                "join" => features.join_by_column(
                    other_one(),
                    by_column.as_ref().expect("made for a join"),
                    among,
                    other_among,
                    on_progress,
                )?,
                "join_location" => features.join_by_location(
                    other_one(),
                    by_location.as_ref().expect("made for a join"),
                    among,
                    other_among,
                    on_progress,
                )?,
                "count_in" if flag => {
                    features.lengths_in(other_one(), among, other_among, on_progress)?
                }
                "count_in" => {
                    features.count_in(other_one(), weight, among, other_among, on_progress)?
                }
                _ => features.nearest(
                    other_one(),
                    nearest.as_ref().expect("made for the nearest"),
                    among,
                    other_among,
                    on_progress,
                )?,
            };
            let ShapesMade { features, left_out } = made;
            let features = match &other {
                Some(other) => features.also_from(&other.info().path),
                None => features,
            };
            let notes = features.not_kept(LineFile::named(&file)?, None)?;
            let saved = features.save(&file, layer.as_deref(), None, overwrite, on_progress)?;
            Ok((saved, left_out, Vec::new(), notes))
        })
    })
}

/// The features, or those of `rows`, that pass one of the tests against the features of another layer, or those of
/// `other_rows` or `other_where`, counted from 0.
#[pyfunction]
#[pyo3(signature = (placed, other, tests, rows=None, other_rows=None, other_where=None, progress=None, assumed=None, other_assumed=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn select_by_location(
    py: Python,
    placed: PyRef<Placed>,
    other: PyRef<Placed>,
    tests: Vec<String>,
    rows: Option<Vec<usize>>,
    other_rows: Option<Vec<usize>>,
    other_where: Option<String>,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
    other_assumed: Option<String>,
) -> PyResult<Vec<usize>> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    let tests = relations(&tests)?;
    let (other, other_rows) = other_features(
        py,
        OtherLayer::Placed(other),
        other_rows,
        other_where,
        other_assumed,
    )?;
    py.detach(|| {
        job::run(progress, |on_progress| {
            features.related(
                &tests,
                &other,
                rows.as_deref(),
                other_rows.as_deref(),
                on_progress,
            )
        })
    })
}

/// What a tool that takes a raster asks for, as `_vector.py` gives it: the bands, whether to take the nearest pixel, a
/// number (the height above, for "drape"), the statistics (for "stats_in"), the name of the column or its start, and a flag
/// (corners along the edges, for "drape").
type FromRaster = (Vec<usize>, bool, f64, Vec<String>, Option<String>, bool);

/// Gives the features, or those of `rows`, the values of a raster with a tool, "values_at", "stats_in" or "drape", and
/// writes them into a new file: how many were saved, the two counts of the tool, and what the new file does not keep.
#[pyfunction]
#[pyo3(signature = (placed, raster, tool, how, file, rows=None, layer=None, overwrite=false, progress=None, assumed=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn from_raster(
    py: Python,
    placed: PyRef<Placed>,
    raster: &Raster,
    tool: String,
    how: FromRaster,
    file: PathBuf,
    rows: Option<Vec<usize>>,
    layer: Option<String>,
    overwrite: bool,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
) -> PyResult<(usize, (usize, usize), Vec<String>)> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    if !["values_at", "stats_in", "drape"].contains(&tool.as_str()) {
        return Err(wrong(format!("there is no tool {tool:?}")));
    }
    let (bands, nearest, number, words, name, flag) = how;
    let band = match bands[..] {
        [band] => band,
        _ if tool == "values_at" => 0,
        _ => return Err(wrong(format!("{tool} takes one band"))),
    };
    let statistics = (words.iter())
        .map(|word| {
            PolygonStatistic::named(word).ok_or_else(|| {
                let all: Vec<&str> = PolygonStatistic::ALL.iter().map(|it| it.name()).collect();
                wrong(format!("{word:?} is none of {}", all.join(", ")))
            })
        })
        .collect::<PyResult<Vec<_>>>()?;
    let among = rows.as_deref();
    raster.open.with(py, |open| {
        job::run(progress, |on_progress| {
            let raster = &open.raster;
            let (made, counts) = match tool.as_str() {
                "values_at" => {
                    let how = ValuesAt {
                        bands,
                        nearest,
                        name,
                    };
                    let made = features.values_at(raster, &how, among, on_progress)?;
                    (made.features, (made.without_value, made.several))
                }
                "stats_in" => {
                    let how = StatisticsIn {
                        band,
                        statistics,
                        prefix: name,
                    };
                    let made = features.statistics_in(raster, &how, among, on_progress)?;
                    (made.features, (made.without_value, made.too_small))
                }
                _ => {
                    let how = Draping {
                        band,
                        nearest,
                        above: number,
                        along_edges: flag,
                    };
                    let made = features.drape(raster, &how, among, on_progress)?;
                    (made.features, (made.kept, made.between))
                }
            };
            let made = made.also_from(&raster.info().path);
            let notes = made.not_kept(LineFile::named(&file)?, None)?;
            let saved = made.save(&file, layer.as_deref(), None, overwrite, on_progress)?;
            Ok((saved, counts, notes))
        })
    })?
}
