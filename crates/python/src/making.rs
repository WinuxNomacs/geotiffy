//! The tools that make a new file. Each returns a sentence when places in the result can be off, after a change of coordinate
//! system that is not exact.

use std::path::{Path, PathBuf};

use geotiffy_core::{
    BareGround, ConvertOptions, FillGaps, Formula, GroundFilter, Index, Joining, Levels, Light,
    Live, Named, Outlook, Part, Patches, Recipe, Reclassification, Row, Standing, Statistic, Task,
    Terrain, Tiling, Under, convert_split, index_formula as formula_of_index, join_split,
    write_bare_ground, write_soft_ground,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use crate::looks::Look;
use crate::measuring::{CutAndFilled, Shifted};
use crate::options::{Options, Stored, unknown};
use crate::raster::{self, Named as Given, Opened, Raster, Source};
use crate::{Error, PolygonFile, failed, job, read_polygons};

type Progress = Option<Py<PyAny>>;

/// The side of the tiles that a result is cut into, and what their names begin with.
type Split = (usize, Option<String>);

fn tiling((side, name): Split) -> Tiling {
    Tiling { side, name }
}

fn note(outlook: geotiffy_core::Result<Outlook>) -> Option<String> {
    let accuracy = outlook.ok()?.accuracy?;
    (!accuracy.is_exact()).then(|| accuracy.to_string())
}

/// `fill` is how far data may lie from the gaps to fill, and the radius within which those are smoothed.
#[pyfunction]
pub fn convert(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    options: Options,
    fill: Option<(usize, Option<usize>)>,
    split: Option<Split>,
    progress: Progress,
) -> PyResult<Option<String>> {
    raster.open.with(py, |open| {
        let options = ConvertOptions {
            fill_gaps: fill.map(|(distance, smoothing)| FillGaps {
                distance,
                smoothing,
            }),
            ..options.read()?
        };
        job::run(progress, |on_progress| {
            let source = &open.raster;
            match split.map(tiling) {
                None => geotiffy_core::convert(source, &result, &options, on_progress),
                Some(tiling) => {
                    convert_split(source, &result, &tiling, &options, on_progress).map(|_| ())
                }
            }
        })?;
        Ok((options.crs.as_ref())
            .and_then(|_| note(geotiffy_core::preview(&open.raster, &options))))
    })?
}

#[pyfunction]
pub fn join(
    py: Python,
    sources: Vec<raster::Named>,
    as_bands: bool,
    result: PathBuf,
    options: Options,
    split: Option<Split>,
    progress: Progress,
) -> PyResult<Option<String>> {
    let joining = match as_bands {
        true => Joining::AsBands,
        false => Joining::OnTop,
    };
    let sources = found(py, &sources)?;
    py.detach(|| {
        let options = options.read()?;
        let sources = opened(&sources)?;
        job::run(progress, |on_progress| match split.map(tiling) {
            None => geotiffy_core::join(&sources, joining, &result, &options, on_progress),
            Some(tiling) => {
                join_split(&sources, joining, &result, &tiling, &options, on_progress).map(|_| ())
            }
        })?;
        let outlook = geotiffy_core::preview_joined(&sources, joining, &options);
        Ok(note(outlook))
    })
}

fn found(py: Python, sources: &[raster::Named]) -> PyResult<Vec<Source>> {
    (sources.iter()).map(|source| source.source(py)).collect()
}

fn opened(sources: &[Source]) -> PyResult<Vec<geotiffy_core::Raster>> {
    (sources.iter())
        .map(|source| source.open().map_err(failed))
        .collect()
}

/// `files` are the names that the formula knows them by, and where they are.
#[pyfunction]
pub fn calculate(
    py: Python,
    formula: &str,
    files: Vec<(String, raster::Named)>,
    result: PathBuf,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    let (names, files): (Vec<_>, Vec<_>) = files.into_iter().unzip();
    let files = found(py, &files)?;
    py.detach(|| {
        let formula = Formula::parse(formula).map_err(|mistake| failed(mistake.into()))?;
        let rasters = opened(&files)?;
        let named: Vec<Named> = (names.iter().zip(&rasters))
            .map(|(name, raster)| Named { name, raster })
            .collect();
        compute(
            &Task::Calculate(formula),
            &named,
            &result,
            options,
            progress,
        )
    })
}

/// The word of a part of the light, and the file and band that play it.
pub type Played = (String, usize, usize);

/// The formula of an index over `files`, which it names by their letters, and the file and band of each part.
#[pyfunction]
pub fn index_formula(
    py: Python,
    index: &str,
    files: Vec<(String, raster::Named)>,
    bands: Vec<(String, String)>,
    reflectance: f64,
) -> PyResult<(String, Vec<Played>)> {
    let index = Index::of_word(index).ok_or_else(|| {
        let words: Vec<&str> = Index::ALL.iter().map(|index| index.word()).collect();
        PyValueError::new_err(format!("an index is one of {}", words.join(", ")))
    })?;
    let given = (bands.iter())
        .map(|(part, band)| match Part::of_word(part) {
            Some(part) => Ok((part, band.as_str())),
            None => {
                let words: Vec<&str> = Part::ALL.iter().map(|part| part.word()).collect();
                Err(PyValueError::new_err(format!(
                    "a part of the light is one of {}, and not {part:?}",
                    words.join(", ")
                )))
            }
        })
        .collect::<PyResult<Vec<_>>>()?;
    let (names, files): (Vec<_>, Vec<_>) = files.into_iter().unzip();
    let files = found(py, &files)?;
    py.detach(|| {
        let rasters = opened(&files)?;
        let named: Vec<Named> = (names.iter().zip(&rasters))
            .map(|(name, raster)| Named { name, raster })
            .collect();
        let made = formula_of_index(index, &named, &given, reflectance).map_err(failed)?;
        let bands = (made.bands.into_iter())
            .map(|(part, file, band)| (part.word().to_owned(), file, band))
            .collect();
        Ok((made.text, bands))
    })
}

fn compute(
    task: &Task,
    files: &[Named],
    result: &Path,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    let options = options.read()?;
    job::run(progress, |on_progress| {
        geotiffy_core::compute(task, files, result, &options, on_progress)
    })?;
    Ok(note(geotiffy_core::preview_computed(task, files, &options)))
}

/// Computes something from one file. `task` can look at it first.
fn compute_one(
    py: Python,
    raster: &Raster,
    task: impl FnOnce(&Opened) -> PyResult<Task> + Send,
    result: &Path,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    raster.open.with(py, |open| {
        let files = [Named {
            name: "",
            raster: &open.raster,
        }];
        compute(&task(open)?, &files, result, options, progress)
    })?
}

/// The old values, each a range or one value, and the new one; or the file that holds them.
#[derive(FromPyObject)]
pub enum Rows {
    File(PathBuf),
    Listed(Vec<(Option<f64>, Option<f64>, Option<f64>)>),
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn reclassify(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    rows: Rows,
    keeps_others: bool,
    band: usize,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    let task = |_: &Opened| {
        let rows = match rows {
            Rows::File(file) => Reclassification::load(&file).map_err(failed)?,
            Rows::Listed(rows) => (rows.into_iter())
                .map(|(from, to, new)| Row { from, to, new })
                .collect(),
        };
        let table = Reclassification::new(rows, keeps_others).map_err(failed)?;
        Ok(Task::Reclassify { band, table })
    };
    compute_one(py, raster, task, &result, options, progress)
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn sieve(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    smallest: usize,
    with_corners: bool,
    band: usize,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    let patches = Patches {
        smallest,
        with_corners,
    };
    let task = |_: &Opened| Ok(Task::RemovePatches { band, patches });
    compute_one(py, raster, task, &result, options, progress)
}

/// A raster worked out while it is read, from the sources by the names that the recipe calls them. A terrain is given as
/// [`terrain`] takes it.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn live(
    py: Python,
    formula: Option<String>,
    terrain: Option<String>,
    band: usize,
    in_percent: bool,
    light: Lighting,
    over: Option<f64>,
    around: Option<(String, f64)>,
    sources: Vec<(String, raster::Named)>,
) -> PyResult<raster::Raster> {
    let recipe = match (formula, terrain, around) {
        (Some(text), None, None) => {
            Recipe::Formula(Formula::parse(&text).map_err(|mistake| failed(mistake.into()))?)
        }
        (None, Some(what), None) => Recipe::Terrain {
            band,
            terrain: terrain_of(&what, in_percent, light)?,
            over,
        },
        (None, None, Some((what, within))) => Recipe::Around {
            band,
            statistic: statistic_of(&what)?,
            within,
        },
        _ => {
            let text = "a live raster is worked out by a formula, as a terrain or as a statistic around each pixel";
            return Err(Error::new_err(text));
        }
    };
    let (names, files): (Vec<_>, Vec<_>) = sources.into_iter().unzip();
    let sources = found(py, &files)?;
    py.detach(|| {
        let rasters = opened(&sources)?;
        let named: Vec<Named> = (names.iter().zip(&rasters))
            .map(|(name, raster)| Named { name, raster })
            .collect();
        let live = Live::new(&recipe, &named).map_err(failed)?;
        drop(rasters);
        raster::Raster::of_live(raster::Kept { live, sources }).map_err(failed)
    })
}

/// `light` is its direction, its height, the exaggeration of the ground, and whether it comes from several sides instead.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn terrain(
    py: Python,
    raster: &Raster,
    what: &str,
    result: PathBuf,
    in_percent: bool,
    light: Lighting,
    over: Option<f64>,
    band: usize,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    let terrain = terrain_of(what, in_percent, light)?;
    let task = |_: &Opened| {
        Ok(Task::Terrain {
            band,
            terrain,
            over,
        })
    };
    compute_one(py, raster, task, &result, options, progress)
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn around(
    py: Python,
    raster: &Raster,
    what: &str,
    result: PathBuf,
    within: f64,
    band: usize,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    let statistic = statistic_of(what)?;
    let task = |_: &Opened| {
        Ok(Task::Around {
            band,
            statistic,
            within,
        })
    };
    compute_one(py, raster, task, &result, options, progress)
}

/// `slope` is in percent.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn not_ground(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    window: f64,
    slope: f64,
    threshold: f64,
    scalar: f64,
    cell: f64,
    kinds: bool,
    band: usize,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    let filter = GroundFilter {
        window,
        slope: slope / 100.0,
        threshold,
        scalar,
        cell,
    };
    let task = |_: &Opened| {
        Ok(match kinds {
            true => Task::Standing { band, filter },
            false => Task::NotGround { band, filter },
        })
    };
    compute_one(py, raster, task, &result, options, progress)
}

/// Marks soft ground by its colour.
#[pyfunction]
pub fn soft_ground(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    green: f64,
    overwrite: bool,
    progress: Progress,
) -> PyResult<()> {
    raster.open.with(py, |open| {
        job::run(progress, |on_progress| {
            write_soft_ground(&open.raster, green, &result, overwrite, on_progress)
        })
    })?
}

/// What was taken off a surface: the pixels, those of them without data now, and those of buildings that were kept.
type TakenOff = (u64, u64, u64);

/// `marks` says what stands on the ground. Without it, that is found with `filter`: the window, the slope in percent, the threshold,
/// the scalar and the cell. `smoothing` is that of what is filled, and nothing is filled without `fills`.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn bare_ground(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    marks: Option<Given>,
    filter: (f64, f64, f64, f64, f64),
    fills: bool,
    smoothing: Option<usize>,
    keeps_buildings: bool,
    band: usize,
    overwrite: bool,
    record: bool,
    progress: Progress,
) -> PyResult<TakenOff> {
    let marks = marks.map(|marks| marks.source(py)).transpose()?;
    let (window, slope, threshold, scalar, cell) = filter;
    raster.open.with(py, |open| {
        let marks = (marks.as_ref())
            .map(|marks| marks.open().map_err(failed))
            .transpose()?;
        let standing = match &marks {
            Some(marks) => Standing::Marked(marks),
            None => Standing::Found(GroundFilter {
                window,
                slope: slope / 100.0,
                threshold,
                scalar,
                cell,
            }),
        };
        let how = BareGround {
            band,
            under: match fills {
                true => Under::Filled { smoothing },
                false => Under::NoData,
            },
            keeps_buildings,
            overwrite,
            record,
        };
        let taken_off = job::run(progress, |on_progress| {
            write_bare_ground(&open.raster, standing, &how, &result, on_progress)
        })?;
        Ok((taken_off.pixels, taken_off.empty, taken_off.kept))
    })?
}

/// As Python names it.
pub fn statistic_of(what: &str) -> PyResult<Statistic> {
    Statistic::named(what).ok_or_else(|| {
        let choices = Statistic::ALL.map(Statistic::name).join(", ");
        unknown("statistic", what, &choices)
    })
}

/// As Python names it. `light` is as for [`terrain`].
pub fn terrain_of(what: &str, in_percent: bool, light: Lighting) -> PyResult<Terrain> {
    Ok(match what {
        "slope" => Terrain::Slope { in_percent },
        "aspect" => Terrain::Aspect,
        "hillshade" => Terrain::Hillshade(light_of(light)),
        "ruggedness" => Terrain::Ruggedness,
        "roughness" => Terrain::Roughness,
        "position" => Terrain::Position,
        "profile-curvature" => Terrain::ProfileCurvature,
        "plan-curvature" => Terrain::PlanCurvature,
        "mean-curvature" => Terrain::MeanCurvature,
        _ => {
            let choices = "slope, aspect, hillshade, ruggedness, roughness, position, profile-curvature, \
                           plan-curvature or mean-curvature";
            return Err(unknown("terrain", what, choices));
        }
    })
}

/// Where the light of a hillshade comes from, how high, how much the heights are raised, and whether from several sides.
pub type Lighting = (f64, f64, f64, bool);

pub fn light_of(light: Lighting) -> Light {
    Light {
        direction: light.0,
        height: light.1,
        exaggeration: light.2,
        from_several_sides: light.3,
    }
}

pub fn lighting_of(light: Light) -> Lighting {
    (
        light.direction,
        light.height,
        light.exaggeration,
        light.from_several_sides,
    )
}

/// The name of a terrain as Python gives it, whether in percent, and its light.
pub fn words_of(terrain: Terrain) -> (&'static str, bool, Option<Lighting>) {
    match terrain {
        Terrain::Slope { in_percent } => ("slope", in_percent, None),
        Terrain::Aspect => ("aspect", false, None),
        Terrain::Hillshade(light) => ("hillshade", false, Some(lighting_of(light))),
        Terrain::Ruggedness => ("ruggedness", false, None),
        Terrain::Roughness => ("roughness", false, None),
        Terrain::Position => ("position", false, None),
        Terrain::ProfileCurvature => ("profile-curvature", false, None),
        Terrain::PlanCurvature => ("plan-curvature", false, None),
        Terrain::MeanCurvature => ("mean-curvature", false, None),
    }
}

#[pyfunction]
pub fn colours(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    look: Look,
    options: Options,
    progress: Progress,
) -> PyResult<Option<String>> {
    let task = |open: &Opened| Ok(Task::Colour(Box::new(look.style(&open.raster)?)));
    compute_one(py, raster, task, &result, options, progress)
}

/// What [`contours`] has written.
#[derive(IntoPyObject)]
pub struct Drawn {
    lines: usize,
    lowest: f64,
    highest: f64,
    /// The drawing is in degrees, and nothing in it says so.
    has_lost_degrees: bool,
    left_out: usize,
    note: Option<String>,
}

/// With an `interval`, lines are counted from `base`. Otherwise they are `at` some heights.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn contours(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    band: usize,
    interval: Option<f64>,
    base: f64,
    at: Vec<f64>,
    index_every: Option<usize>,
    shortest_ring: Option<f64>,
    options: Options,
    progress: Progress,
) -> PyResult<Drawn> {
    let levels = match interval {
        Some(interval) => Levels::Every { interval, base },
        None => Levels::At(at),
    };
    let marking = geotiffy_core::ContourOptions {
        index_every,
        shortest_ring,
    };
    raster.open.with(py, |open| {
        let options = options.read()?;
        let drawn = job::run(progress, |on_progress| {
            let source = &open.raster;
            geotiffy_core::write_contours(
                source,
                band,
                &levels,
                &marking,
                &result,
                &options,
                on_progress,
            )
        })?;
        let outlook = (options.crs.as_ref())
            .map(|_| geotiffy_core::preview_contours(&open.raster, band, &options));
        Ok(Drawn {
            lines: drawn.lines,
            lowest: drawn.lowest,
            highest: drawn.highest,
            has_lost_degrees: drawn.has_lost_degrees,
            left_out: drawn.left_out,
            note: outlook.and_then(note),
        })
    })?
}

/// What [`polygons`] has written.
#[derive(IntoPyObject)]
pub struct Polygonized {
    polygons: usize,
    left_out: usize,
    note: Option<String>,
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn polygons(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    band: usize,
    corners: bool,
    smallest: usize,
    most: usize,
    options: Options,
    progress: Progress,
) -> PyResult<Polygonized> {
    let how = geotiffy_core::Polygonize {
        with_corners: corners,
        smallest,
        most,
    };
    raster.open.with(py, |open| {
        let options = options.read()?;
        let made = job::run(progress, |on_progress| {
            let source = &open.raster;
            geotiffy_core::write_polygons(source, band, &how, &result, &options, on_progress)
        })?;
        let outlook = (options.crs.as_ref())
            .map(|_| geotiffy_core::preview_polygons(&open.raster, band, &options));
        Ok(Polygonized {
            polygons: made.polygons,
            left_out: made.left_out,
            note: outlook.and_then(note),
        })
    })?
}

/// A patch of cut or of fill.
#[derive(IntoPyObject)]
pub struct ChangedArea {
    number: usize,
    change: &'static str,
    pixels: u64,
    area: f64,
    volume: f64,
    largest: f64,
    bounds: (f64, f64, f64, f64),
}

/// What [`change_areas`] has found and written.
#[derive(IntoPyObject)]
pub struct ChangedAreas {
    totals: CutAndFilled,
    areas: Vec<ChangedArea>,
    left_out: usize,
    left_out_cut: f64,
    left_out_fill: f64,
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn change_areas(
    py: Python,
    raster: &Raster,
    before: Given,
    result: PathBuf,
    band: usize,
    before_band: usize,
    ignore_below: f64,
    smallest: usize,
    most: usize,
    overwrite: bool,
    progress: Progress,
) -> PyResult<ChangedAreas> {
    let before = before.source(py)?;
    raster.open.with(py, |open| {
        let before = before.open().map_err(failed)?;
        let how = geotiffy_core::Changing {
            ignore_below,
            smallest,
            most,
            ..Default::default()
        };
        let made = job::run(progress, |on_progress| {
            geotiffy_core::write_change_areas(
                &open.raster,
                band,
                &before,
                before_band,
                &how,
                &result,
                overwrite,
                on_progress,
            )
        })?;
        let areas = (made.areas.into_iter())
            .map(|area| ChangedArea {
                number: area.number,
                change: if area.is_cut { "cut" } else { "fill" },
                pixels: area.pixels,
                area: area.area,
                volume: area.volume,
                largest: area.largest,
                bounds: (
                    area.bounds.west,
                    area.bounds.south,
                    area.bounds.east,
                    area.bounds.north,
                ),
            })
            .collect();
        Ok(ChangedAreas {
            totals: CutAndFilled::from(made.totals),
            areas,
            left_out: made.left_out,
            left_out_cut: made.left_out_cut,
            left_out_fill: made.left_out_fill,
        })
    })?
}

/// What [`line_up`] has written.
#[derive(IntoPyObject)]
pub struct LinedUp {
    shift: Shifted,
    higher_by: Option<f64>,
    unchanged_pixels: Option<usize>,
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn line_up(
    py: Python,
    raster: &Raster,
    other: Given,
    result: PathBuf,
    band: usize,
    other_band: usize,
    farthest: Option<f64>,
    unchanged: Option<PolygonFile>,
    stored: Stored,
    progress: Progress,
) -> PyResult<LinedUp> {
    let other = other.source(py)?;
    raster.open.with(py, |open| {
        let other = other.open().map_err(failed)?;
        let how = geotiffy_core::LineUp {
            farthest,
            unchanged: (unchanged.as_ref())
                .map(|polygons| read_polygons(polygons, None))
                .transpose()?,
        };
        let options = ConvertOptions {
            made_from: unchanged.iter().map(|(file, _)| file.clone()).collect(),
            ..stored.read()?
        };
        let made = job::run(progress, |on_progress| {
            let source = &open.raster;
            geotiffy_core::line_up(
                source,
                band,
                &other,
                other_band,
                &how,
                &result,
                &options,
                on_progress,
            )
        })?;
        Ok(LinedUp {
            higher_by: made.height,
            unchanged_pixels: made.height.map(|_| made.unchanged_pixels),
            shift: Shifted::from(made.shift),
        })
    })?
}

/// How far each pixel lies from the nearest cell of `band` with a value, or one of `values`, within `within`: how many
/// cells were measured to.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn distance_to_cells(
    py: Python,
    raster: &Raster,
    result: PathBuf,
    band: usize,
    values: Vec<f64>,
    within: Option<f64>,
    stored: Stored,
    progress: Progress,
) -> PyResult<u64> {
    raster.open.with(py, |open| {
        let how = geotiffy_core::DistanceToCells {
            band,
            values,
            within,
            options: stored.read()?,
        };
        let made = job::run(progress, |on_progress| {
            open.raster.distance(&how, &result, on_progress)
        })?;
        Ok(made.found)
    })?
}

/// The raster then uses its new overviews.
#[pyfunction]
pub fn build_overviews(
    py: Python,
    raster: &Raster,
    overwrite: bool,
    progress: Progress,
) -> PyResult<()> {
    raster.open.reach(py, |slot| {
        let open = slot.as_ref()?;
        let path = open.raster.info().path.clone();
        let built = job::run(progress, |on_progress| {
            open.raster.build_overviews(overwrite, on_progress)
        });
        Some(built.and_then(|overviews| {
            // Those that are there can only be replaced once nothing reads them.
            *slot = None;
            let installed = overviews.install();
            *slot = Some(Opened::open(Source::File(path.clone(), None)).map_err(failed)?);
            match installed.map_err(failed)? {
                None => Ok(()),
                // They would be gone with this script.
                Some(temporary) => Err(crate::Error::new_err(format!(
                    "cannot keep the overviews of {}: {}",
                    path.display(),
                    temporary.reason
                ))),
            }
        }))
    })?
}
