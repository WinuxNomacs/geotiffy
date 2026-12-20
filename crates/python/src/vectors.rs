//! The looks of points, lines and polygons, and what lies at a place. The Python code in `_looks.py` and `_vector.py`
//! gives them their shape.

use std::path::PathBuf;
use std::sync::Arc;

use geotiffy_core::{
    Contents, Entry, Features, PlacedFeatures, Raster, Reach, ShapeKind, VectorStyle,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::crs::{Described, describe};
use crate::projects::GivenTable;
use crate::{failed, job};

/// Checks a look, given as the text of a style file, and returns it as such a file would hold it.
#[pyfunction]
pub fn vector_style(text: &str) -> PyResult<String> {
    let wrong = |error: geotiffy_core::Error| PyValueError::new_err(error.to_string());
    VectorStyle::from_json(text)
        .map_err(wrong)?
        .to_json()
        .map_err(wrong)
}

#[pyfunction]
pub fn load_vector_style(py: Python, file: PathBuf) -> PyResult<String> {
    py.detach(|| VectorStyle::load(&file)?.to_json())
        .map_err(failed)
}

#[pyfunction]
pub fn save_vector_style(py: Python, text: &str, file: PathBuf, overwrite: bool) -> PyResult<()> {
    py.detach(|| VectorStyle::from_json(text)?.save(&file, &[], overwrite))
        .map_err(failed)
}

/// The look kept beside a file of points, lines and polygons, when there is one.
#[pyfunction]
#[pyo3(signature = (file, layer=None))]
pub fn kept_vector_style(
    py: Python,
    file: PathBuf,
    layer: Option<String>,
) -> PyResult<Option<String>> {
    py.detach(
        || match VectorStyle::kept_beside_layer(&file, layer.as_deref()) {
            Some(kept) => kept?.to_json().map(Some),
            None => Ok(None),
        },
    )
    .map_err(failed)
}

/// The layers of points, lines and polygons of a file: the name of each, what its shapes are said to be, how many features
/// it has when the file tells, and its coordinate system. None of them is read.
#[pyfunction]
pub fn vector_layers(py: Python, file: PathBuf) -> PyResult<Vec<ToldLayer>> {
    // A GeoPackage that holds rasters only has none, which is no error.
    let listed = || match Features::can_hold_several(&file) {
        true => Contents::of(&file).map(|contents| contents.layers),
        false => Features::layers(&file),
    };
    let layers = py.detach(listed).map_err(failed)?;
    let told = layers.into_iter().map(|layer| {
        let crs = layer.crs.as_ref().map(describe);
        (layer.name, layer.shapes, layer.features, crs)
    });
    Ok(told.collect())
}

/// The rasters of a file that holds several, as a GeoPackage, KML or KMZ does: the name of each, its width and height in pixels when it
/// can be opened, how many bands it has, and its coordinate system. No pixel is read.
#[pyfunction]
pub fn raster_layers(py: Python, file: PathBuf) -> PyResult<Vec<ToldRaster>> {
    let rasters = py.detach(|| Raster::layers(&file)).map_err(failed)?;
    let told = rasters.into_iter().map(|raster| {
        let crs = raster.crs.as_ref().map(describe);
        (raster.name, raster.size, raster.bands, crs)
    });
    Ok(told.collect())
}

type ToldRaster = (String, Option<(usize, usize)>, usize, Option<Described>);

type ToldLayer = (String, &'static str, Option<u64>, Option<Described>);

/// The features of a file, kept to be asked what lies at a place.
#[pyclass(frozen, module = "geotiffy._engine")]
pub struct Placed(PlacedFeatures);

/// Reads a file of points, lines and polygons whole, and keeps it.
#[pyfunction]
#[pyo3(signature = (file, table=None, layer=None))]
pub fn place_vector(
    py: Python,
    file: PathBuf,
    table: Option<GivenTable>,
    layer: Option<String>,
) -> PyResult<Placed> {
    py.detach(|| {
        let reading = table.map(|table| table.reading(&file)).transpose()?;
        let features = job::run(None, |on_progress| {
            Features::open_as(&file, layer.as_deref(), reading.as_ref(), on_progress)
        })?;
        (PlacedFeatures::new(Arc::new(features), None, None).map(Placed)).map_err(failed)
    })
}

#[pymethods]
impl Placed {
    /// The features at a place in the coordinates of the file, the one drawn on top first: of each its number, counted
    /// from 0, which kinds of shapes it has, what its columns hold, and its lowest and highest corner.
    fn at<'py>(&self, py: Python<'py>, x: f64, y: f64, reach: f64) -> PyResult<Vec<Told<'py>>> {
        let found = py.detach(|| self.0.find((x, y), Reach::all(reach), usize::MAX));
        let features = self.0.features();
        let told = found.features.into_iter().map(|feature| {
            let has = |kind| features.shapes(feature).any(|shape| shape.kind == kind);
            let kinds = [
                (ShapeKind::Points, "points"),
                (ShapeKind::Line, "lines"),
                (ShapeKind::Polygon, "polygons"),
            ];
            let shapes = (kinds.into_iter())
                .filter_map(|(kind, name)| has(kind).then_some(name))
                .collect();
            let values = PyDict::new(py);
            for (column, about) in features.info().columns.iter().enumerate() {
                match features.entry(feature, column) {
                    Some(Entry::Text(text)) => values.set_item(&about.name, text)?,
                    Some(Entry::Whole(number)) => values.set_item(&about.name, number)?,
                    Some(Entry::Number(number)) => values.set_item(&about.name, number)?,
                    None => values.set_item(&about.name, py.None())?,
                }
            }
            Ok((feature, shapes, values, features.heights(feature)))
        });
        told.collect()
    }
}

type Told<'py> = (
    usize,
    Vec<&'static str>,
    Bound<'py, PyDict>,
    Option<(f64, f64)>,
);
