//! Edits to the values, columns and shapes of features, with undo. The Python code in `_vector_editing.py` gives them their shape.

use std::path::PathBuf;

use geotiffy_core::{
    FeatureCorner, Features, Holds, NewFeature, PointTable, ShapeCorners, ShapeKind, VectorEdit,
    VectorEdited, VectorEditing,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use crate::projects::{ToldTable, tell_table};
use crate::vectors::{self, Placed, Told};
use crate::{Open, failed, job};

/// The edits to the features of a layer, until they are given up.
#[pyclass(frozen, module = "geotiffy._engine")]
pub struct VectorEdits {
    open: Open<VectorEditing>,
}

/// What an edit did: how many features changed, how many numbers were rounded, and whether anything is different.
type Changed = (usize, usize, bool);

fn changed(edited: VectorEdited) -> Changed {
    (edited.changed, edited.rounded, edited.is_different)
}

/// A shape as the Python code gives it: "points", "line" or "polygon", and its rings of corners, each east, north and height
/// (NaN for none), in the coordinates of the file.
type Shape = (String, Vec<Vec<(f64, f64, f64)>>);

fn shapes_of(shapes: Vec<Shape>) -> PyResult<Vec<ShapeCorners>> {
    let shape = |(kind, rings): Shape| {
        let kind = match kind.as_str() {
            "points" => ShapeKind::Points,
            "line" => ShapeKind::Line,
            "polygon" => ShapeKind::Polygon,
            _ => {
                return Err(PyValueError::new_err(format!(
                    "{kind:?} is no kind of shape"
                )));
            }
        };
        let corner = |(x, y, height)| FeatureCorner {
            height,
            ..FeatureCorner::at(x, y)
        };
        let rings = (rings.into_iter())
            .map(|ring: Vec<(f64, f64, f64)>| ring.into_iter().map(corner).collect())
            .collect();
        Ok(ShapeCorners { kind, rings })
    };
    shapes.into_iter().map(shape).collect()
}

#[pymethods]
impl VectorEdits {
    /// Starts from the features as they were read.
    #[new]
    fn start(placed: &Placed) -> Self {
        VectorEdits {
            open: Open::new(VectorEditing::new(placed.0.features())),
        }
    }

    /// Puts what an expression gives in a column, for the features of `among` or for all.
    #[pyo3(signature = (column, expression, among=None))]
    fn calculate(
        &self,
        py: Python,
        column: String,
        expression: String,
        among: Option<Vec<usize>>,
    ) -> PyResult<Changed> {
        let edit = VectorEdit::Calculate {
            column,
            expression,
            among,
        };
        self.edit(py, |_| Ok(edit))
    }

    /// Puts a value, as a text, in a column of one feature. An empty text leaves it empty.
    fn set(&self, py: Python, feature: usize, column: String, value: String) -> PyResult<Changed> {
        self.edit(py, |features| {
            Ok(VectorEdit::Set {
                feature,
                column: named(features, &column)?,
                value,
            })
        })
    }

    fn add_column(&self, py: Python, name: String, kind: String) -> PyResult<Changed> {
        let holds = match kind.as_str() {
            "text" => Holds::Text,
            "whole number" => Holds::Whole,
            "number" => Holds::Number,
            _ => {
                return Err(PyValueError::new_err(format!(
                    "a column holds \"text\", \"whole number\" or \"number\", and not {kind:?}"
                )));
            }
        };
        self.edit(py, |_| Ok(VectorEdit::AddColumn { name, holds }))
    }

    fn remove_column(&self, py: Python, name: String) -> PyResult<Changed> {
        self.edit(py, |features| {
            Ok(VectorEdit::RemoveColumn {
                column: named(features, &name)?,
            })
        })
    }

    fn rename_column(&self, py: Python, name: String, new: String) -> PyResult<Changed> {
        self.edit(py, |features| {
            Ok(VectorEdit::RenameColumn {
                column: named(features, &name)?,
                name: new,
            })
        })
    }

    /// Adds a feature after the others, with values typed as `set` takes them, by the names of their columns.
    fn add(
        &self,
        py: Python,
        shapes: Vec<Shape>,
        values: Vec<(String, String)>,
    ) -> PyResult<Changed> {
        let shapes = shapes_of(shapes)?;
        self.edit(py, |features| {
            let values = (values.into_iter())
                .map(|(name, value)| Ok((named(features, &name)?, value)))
                .collect::<PyResult<_>>()?;
            Ok(VectorEdit::Add {
                features: vec![NewFeature { shapes, values }],
            })
        })
    }

    /// Gives a feature other shapes.
    fn reshape(&self, py: Python, feature: usize, shapes: Vec<Shape>) -> PyResult<Changed> {
        let shapes = shapes_of(shapes)?;
        self.edit(py, |_| {
            Ok(VectorEdit::Reshape {
                features: vec![(feature, shapes)],
            })
        })
    }

    /// Moves features, or all, by so much east and north, in the units of the file.
    fn move_by(
        &self,
        py: Python,
        features: Option<Vec<usize>>,
        east: f64,
        north: f64,
    ) -> PyResult<Changed> {
        self.edit(py, |now| {
            Ok(VectorEdit::Move {
                features: features.unwrap_or_else(|| (0..now.len()).collect()),
                by: (east, north),
            })
        })
    }

    fn remove(&self, py: Python, features: Vec<usize>) -> PyResult<Changed> {
        self.edit(py, |_| Ok(VectorEdit::Remove { features }))
    }

    /// Makes features one, with the values of the first, in its place.
    fn merge(&self, py: Python, features: Vec<usize>) -> PyResult<Changed> {
        self.edit(py, |_| Ok(VectorEdit::Merge { features }))
    }

    fn undo(&self, py: Python) -> PyResult<bool> {
        self.open.with(py, VectorEditing::undo)
    }

    fn redo(&self, py: Python) -> PyResult<bool> {
        self.open.with(py, VectorEditing::redo)
    }

    /// Whether there is something to undo, to redo, and to save.
    fn state(&self, py: Python) -> PyResult<(bool, bool, bool)> {
        self.open.with(py, |editing| {
            (
                editing.can_undo(),
                editing.can_redo(),
                editing.has_unsaved(),
            )
        })
    }

    /// The name and the kind of each column, as `describe_vector` tells them.
    fn columns(&self, py: Python) -> PyResult<Vec<(String, &'static str)>> {
        let features = self.now(py)?;
        let columns = features.info().columns.iter().map(|column| {
            let kind = match column.holds {
                Holds::Text => "text",
                Holds::Whole => "whole number",
                Holds::Number => "number",
            };
            (column.name.clone(), kind)
        });
        Ok(columns.collect())
    }

    /// As `Placed.features`, with the edits.
    #[pyo3(signature = (rows=None))]
    fn features<'py>(&self, py: Python<'py>, rows: Option<Vec<usize>>) -> PyResult<Vec<Told<'py>>> {
        vectors::told_all(py, &self.now(py)?, rows)
    }

    fn select(&self, py: Python, expression: &str) -> PyResult<Vec<usize>> {
        vectors::select(py, &self.now(py)?, expression)
    }

    /// What the file itself would not keep of the features as they are.
    fn not_kept(&self, py: Python) -> PyResult<Vec<String>> {
        self.open
            .with(py, |editing| editing.not_kept())?
            .map_err(failed)
    }

    /// What a new file of the kind that `file` ends in would not keep.
    fn not_kept_in(&self, py: Python, file: PathBuf) -> PyResult<Vec<String>> {
        vectors::not_kept(py, &self.now(py)?, file, None)
    }

    /// Writes the edits into the file. For a table, returns how it is read from now on.
    #[pyo3(signature = (progress=None))]
    fn save(&self, py: Python, progress: Option<Py<PyAny>>) -> PyResult<Option<ToldTable>> {
        self.open.with(py, |editing| {
            job::run(progress, |on_progress| editing.save(on_progress))?;
            let features = editing.features();
            let Some(layout) = &features.info().table else {
                return Ok(None);
            };
            let table = PointTable::read(&features.info().path).map_err(failed)?;
            Ok(Some(tell_table(&table.reading(layout))))
        })?
    }

    /// Writes the features with the edits into a new file, as `Placed.save` does.
    #[pyo3(signature = (file, layer=None, overwrite=false, progress=None))]
    fn save_as(
        &self,
        py: Python,
        file: PathBuf,
        layer: Option<String>,
        overwrite: bool,
        progress: Option<Py<PyAny>>,
    ) -> PyResult<usize> {
        let features = self.now(py)?;
        vectors::save(py, &features, file, layer, None, overwrite, progress)
    }

    /// Gives up what is not saved.
    fn close(&self, py: Python) -> PyResult<()> {
        self.open.close(py)
    }
}

impl VectorEdits {
    /// Makes an edit from the features as they are, and makes it.
    fn edit(
        &self,
        py: Python,
        make: impl FnOnce(&Features) -> PyResult<VectorEdit> + Send,
    ) -> PyResult<Changed> {
        self.open.with(py, |editing| {
            let edit = make(editing.features())?;
            editing.edit(&edit).map(changed).map_err(failed)
        })?
    }

    /// The features as they are now. A copy of them costs little.
    fn now(&self, py: Python) -> PyResult<Features> {
        self.open.with(py, |editing| editing.features().clone())
    }
}

fn named(features: &Features, name: &str) -> PyResult<usize> {
    (features.column_named(name))
        .ok_or_else(|| PyValueError::new_err(format!("there is no column {name:?}")))
}
