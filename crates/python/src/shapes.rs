//! Shapes made from the shapes of features: buffers, dissolving, hulls, centroids, simplifying and the other tools. The
//! Python code in `_vector.py` gives them their shape.

use std::path::PathBuf;
use std::sync::Arc;

use geotiffy_core::{
    Buffering, Corners, Ends, Features, Grouping, Hull, LineFile, ShapeProblem, ShapesMade,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use crate::vectors::{Placed, checked};
use crate::{crs, job};

/// A tool and its options, as `_vector.py` gives them: its name, a number, words and a flag.
///
/// - `("buffer", distance, [ends, corners], dissolve)`
/// - `("dissolve", None, columns, False)`
/// - `("hull", concavity or None, columns, each)`
/// - `("centroids", None, [], inside)`
/// - `("simplify", tolerance, [], False)` and `("densify", longest, [], False)`
/// - `("reproject", None, [PROJJSON], False)`
/// - `("fix" | "outlines" | "parts" | "polygons", None, [], False)`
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
        "simplify" | "densify" => needed()?,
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
                _ => features.lines_to_polygons(among, on_progress)?,
            };
            let ShapesMade { features, left_out } = made;
            let notes = features.not_kept(LineFile::named(&file)?, None)?;
            let saved = features.save(&file, layer.as_deref(), None, overwrite, on_progress)?;
            Ok((saved, left_out, told(left), notes))
        })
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
