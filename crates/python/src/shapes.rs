//! Shapes made from the shapes of features: buffers, dissolving, hulls, centroids, simplifying and the other tools. The
//! Python code in `_vector.py` gives them their shape.

use std::path::PathBuf;
use std::sync::Arc;

use geotiffy_core::{
    Buffering, ColumnJoin, Corners, Ends, Features, Grouping, Hull, Interpolating, Interpolation,
    LineFile, LocationJoin, Matches, Nearest, Overlay, PointValues, Relation, ShapeProblem,
    ShapesMade,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use crate::options::{Options, unknown};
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
fn features_of(placed: &Placed, assumed: Option<String>) -> PyResult<Arc<Features>> {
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
