//! The looks of points, lines and polygons, and what lies at a place. The Python code in `_looks.py` and `_vector.py`
//! gives them their shape.

use std::path::PathBuf;
use std::sync::Arc;

use geotiffy_core::{
    Contents, Entry, Expression, Features, GeometryKind, LineFile, PlacedFeatures, Raster, Reach,
    ShapeKind, VectorStyle,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};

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
pub struct Placed(pub PlacedFeatures);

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
    /// The features at a place in the coordinates of the file, the one drawn on top first, each told as `features`
    /// tells it.
    fn at<'py>(&self, py: Python<'py>, x: f64, y: f64, reach: f64) -> PyResult<Vec<Told<'py>>> {
        let found = py.detach(|| self.0.find((x, y), Reach::all(reach), usize::MAX));
        (found.features.into_iter())
            .map(|feature| told(py, self.0.features(), feature))
            .collect()
    }

    /// Of each feature, or of those of `rows`: its number, counted from 0, which kinds of shapes it has, what its columns hold,
    /// its lowest and highest corner, and its shapes as GeoJSON has them.
    #[pyo3(signature = (rows=None))]
    fn features<'py>(&self, py: Python<'py>, rows: Option<Vec<usize>>) -> PyResult<Vec<Told<'py>>> {
        told_all(py, self.0.features(), rows)
    }

    /// The features for which an expression is true, in their order.
    fn select(&self, py: Python, expression: &str) -> PyResult<Vec<usize>> {
        select(py, self.0.features(), expression)
    }

    /// What a file of the kind that `file` ends in would not keep of the features, or of those of `rows`.
    #[pyo3(signature = (file, rows=None))]
    fn not_kept(
        &self,
        py: Python,
        file: PathBuf,
        rows: Option<Vec<usize>>,
    ) -> PyResult<Vec<String>> {
        not_kept(py, self.0.features(), file, rows)
    }

    /// Writes the features, or those of `rows` in that order, into a new file, and returns how many there are.
    #[pyo3(signature = (file, layer=None, rows=None, overwrite=false, progress=None))]
    fn save(
        &self,
        py: Python,
        file: PathBuf,
        layer: Option<String>,
        rows: Option<Vec<usize>>,
        overwrite: bool,
        progress: Option<Py<PyAny>>,
    ) -> PyResult<usize> {
        save(
            py,
            self.0.features(),
            file,
            layer,
            rows,
            overwrite,
            progress,
        )
    }
}

pub fn told_all<'py>(
    py: Python<'py>,
    features: &Features,
    rows: Option<Vec<usize>>,
) -> PyResult<Vec<Told<'py>>> {
    let rows = checked(features, rows)?;
    let rows: Box<dyn Iterator<Item = usize>> = match rows {
        Some(rows) => Box::new(rows.into_iter()),
        None => Box::new(0..features.len()),
    };
    rows.map(|feature| told(py, features, feature)).collect()
}

pub fn select(py: Python, features: &Features, expression: &str) -> PyResult<Vec<usize>> {
    let wrong = |error: String| PyValueError::new_err(error);
    let expression = Expression::parse(expression)
        .map_err(|mistake| wrong(format!("the expression is wrong {mistake}")))?;
    py.detach(|| {
        features.select(&expression, None, &mut |_| {
            std::ops::ControlFlow::Continue(())
        })
    })
    .map_err(|error| wrong(error.to_string()))
}

pub fn not_kept(
    py: Python,
    features: &Features,
    file: PathBuf,
    rows: Option<Vec<usize>>,
) -> PyResult<Vec<String>> {
    let rows = checked(features, rows)?;
    py.detach(|| features.not_kept(LineFile::named(&file)?, rows.as_deref()))
        .map_err(failed)
}

pub fn save(
    py: Python,
    features: &Features,
    file: PathBuf,
    layer: Option<String>,
    rows: Option<Vec<usize>>,
    overwrite: bool,
    progress: Option<Py<PyAny>>,
) -> PyResult<usize> {
    let rows = checked(features, rows)?;
    py.detach(|| {
        job::run(progress, |on_progress| {
            features.save(
                &file,
                layer.as_deref(),
                rows.as_deref(),
                overwrite,
                on_progress,
            )
        })
    })
}

/// Rows that are features, or an error that says which is not.
pub fn checked(features: &Features, rows: Option<Vec<usize>>) -> PyResult<Option<Vec<usize>>> {
    if let Some(beyond) = rows.iter().flatten().find(|&&row| row >= features.len()) {
        return Err(PyValueError::new_err(format!(
            "there is no feature {beyond}: there are {}",
            features.len()
        )));
    }
    Ok(rows)
}

fn told<'py>(py: Python<'py>, features: &Features, feature: usize) -> PyResult<Told<'py>> {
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
    let geometry = geometry(py, features, feature)?;
    Ok((feature, shapes, values, features.heights(feature), geometry))
}

/// The shapes of a feature as GeoJSON has them: a dict with a type and coordinates, each corner with its height when it has
/// one. `None` for a feature without a place.
fn geometry<'py>(
    py: Python<'py>,
    features: &Features,
    feature: usize,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let kind = features.geometry_kind(feature);
    let position =
        |(x, y): (f64, f64), height: Option<&f64>| match height.filter(|height| !height.is_nan()) {
            Some(&height) => PyTuple::new(py, [x, y, height]),
            None => PyTuple::new(py, [x, y]),
        };
    let positions = |corners: &[(f64, f64)], heights: &[f64]| -> PyResult<Bound<'py, PyList>> {
        let all = (corners.iter().enumerate())
            .map(|(index, &corner)| position(corner, heights.get(index)))
            .collect::<PyResult<Vec<_>>>()?;
        PyList::new(py, all)
    };
    let dict = |kind: &str, coordinates: Bound<'py, PyAny>| -> PyResult<Bound<'py, PyDict>> {
        let geometry = PyDict::new(py);
        geometry.set_item("type", kind)?;
        geometry.set_item("coordinates", coordinates)?;
        Ok(geometry)
    };
    // Each shape as a geometry of its own, and the coordinates of each shape as a part of a geometry of several.
    let mut alone = Vec::new();
    let mut parts = Vec::new();
    for shape in features.shapes(feature) {
        match shape.kind {
            ShapeKind::Points => {
                let points = (shape.rings())
                    .flat_map(|(corners, heights)| {
                        (0..corners.len()).map(move |index| (corners[index], heights.get(index)))
                    })
                    .map(|(corner, height)| position(corner, height))
                    .collect::<PyResult<Vec<_>>>()?;
                let several = points.len() > 1;
                let list = PyList::new(py, &points)?;
                alone.push(match several {
                    true => dict("MultiPoint", list.into_any())?,
                    false => dict("Point", points[0].clone().into_any())?,
                });
                parts.extend(points.into_iter().map(Bound::into_any));
            }
            ShapeKind::Line => {
                for (corners, heights) in shape.rings() {
                    let line = positions(corners, heights)?;
                    alone.push(dict("LineString", line.clone().into_any())?);
                    parts.push(line.into_any());
                }
            }
            ShapeKind::Polygon => {
                let rings = (shape.rings())
                    .map(|(corners, heights)| positions(corners, heights))
                    .collect::<PyResult<Vec<_>>>()?;
                let rings = PyList::new(py, rings)?;
                alone.push(dict("Polygon", rings.clone().into_any())?);
                parts.push(rings.into_any());
            }
        }
    }
    Ok(match kind {
        GeometryKind::None => None,
        GeometryKind::Point | GeometryKind::Line | GeometryKind::Polygon => alone.pop(),
        GeometryKind::MultiPoint => match alone.len() {
            // Points of one shape are one MultiPoint already.
            1 => alone.pop(),
            _ => Some(dict("MultiPoint", PyList::new(py, parts)?.into_any())?),
        },
        GeometryKind::MultiLine => {
            Some(dict("MultiLineString", PyList::new(py, parts)?.into_any())?)
        }
        GeometryKind::MultiPolygon => {
            Some(dict("MultiPolygon", PyList::new(py, parts)?.into_any())?)
        }
        GeometryKind::Collection => {
            let collection = PyDict::new(py);
            collection.set_item("type", "GeometryCollection")?;
            collection.set_item("geometries", PyList::new(py, alone)?)?;
            Some(collection)
        }
    })
}

pub type Told<'py> = (
    usize,
    Vec<&'static str>,
    Bound<'py, PyDict>,
    Option<(f64, f64)>,
    Option<Bound<'py, PyDict>>,
);
