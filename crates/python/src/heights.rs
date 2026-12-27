//! Heights counted from something else, and the models of the sea that lead there.

use std::path::PathBuf;

use geotiffy_core::{
    ConvertHeights, ConvertedHeights, HeightModel, HeightsFrom, HeightsIn, LineFile, ModelFolder,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use crate::options::Stored;
use crate::raster::Raster;
use crate::shapes::features_of;
use crate::vectors::{Placed, checked};
use crate::{failed, job};

/// Name, heights, EPSG code, area, accuracy in metres, whether it is on this computer, bytes, owner and licence.
type Model = (
    String,
    String,
    u32,
    String,
    Option<f64>,
    bool,
    u64,
    String,
    String,
);

/// What the heights counted from and count from now, the least, the mean and the most that was added, in which unit, how many
/// lie outside the model, and notes.
type Converted = (
    String,
    String,
    (f64, f64, f64),
    Option<String>,
    u64,
    Vec<String>,
);

#[pyfunction]
pub fn height_models(py: Python, longitude: f64, latitude: f64) -> Vec<Model> {
    py.detach(|| {
        let folder = ModelFolder::usual();
        HeightModel::at(longitude, latitude)
            .map(|it| {
                (
                    it.name.clone(),
                    it.heights(),
                    it.to,
                    it.area.clone(),
                    it.accuracy,
                    folder.has(it),
                    it.bytes(),
                    it.owner.clone(),
                    it.licence.clone(),
                )
            })
            .collect()
    })
}

type Way = (HeightsFrom, HeightsFrom);

fn converted((from, to): Way, made: ConvertedHeights) -> Converted {
    let ConvertedHeights {
        added,
        unit,
        outside,
        notes,
    } = made;
    (
        from.to_string(),
        to.to_string(),
        added,
        unit,
        outside,
        notes,
    )
}

#[pyfunction]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn convert_raster_heights(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    to: String,
    before: Option<String>,
    band: usize,
    download: bool,
    stored: Stored,
    progress: Option<Py<PyAny>>,
) -> PyResult<Converted> {
    raster.open.with(py, |open| {
        let raster = &open.raster;
        let (crs, place) = (raster.info().crs.as_ref(), raster.middle_in_degrees());
        let way = HeightsFrom::way(crs, place, before.as_deref(), &to).map_err(failed)?;
        let how = ConvertHeights {
            band,
            from: way.0,
            to: way.1,
            options: stored.read()?,
        };
        let models = ModelFolder::usual();
        let made = job::run(progress, |on_progress| {
            models.complete(way, download, "download=True", on_progress)?;
            raster.convert_heights(&how, &models, &result, on_progress)
        })?;
        Ok(converted(way, made))
    })?
}

/// Those of the shapes, or of a column, in a unit. Also gives what the new file does not keep.
#[pyfunction]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn convert_vector_heights(
    py: Python,
    placed: PyRef<Placed>,
    file: PathBuf,
    to: String,
    before: Option<String>,
    column: Option<String>,
    unit: Option<String>,
    download: bool,
    rows: Option<Vec<usize>>,
    layer: Option<String>,
    overwrite: bool,
    progress: Option<Py<PyAny>>,
    assumed: Option<String>,
) -> PyResult<(Converted, Vec<String>)> {
    let features = features_of(&placed, assumed)?;
    drop(placed);
    let rows = checked(&features, rows)?;
    let held = match column {
        None => HeightsIn::Shapes,
        Some(name) => HeightsIn::Column(
            features
                .column_named(&name)
                .ok_or_else(|| PyValueError::new_err(format!("there is no column {name:?}")))?,
        ),
    };
    py.detach(|| {
        let (crs, place) = (features.info().crs.as_ref(), features.middle_in_degrees());
        let way = HeightsFrom::way(crs, place, before.as_deref(), &to).map_err(failed)?;
        let models = ModelFolder::usual();
        job::run(progress, |on_progress| {
            models.complete(way, download, "download=True", on_progress)?;
            let (new, made) = features.convert_heights(held, way, unit.as_deref(), &models)?;
            let among = rows.as_deref();
            let not_kept = new.not_kept(LineFile::named(&file)?, among)?;
            new.save(&file, layer.as_deref(), among, overwrite, on_progress)?;
            Ok((converted(way, made), not_kept))
        })
    })
}
