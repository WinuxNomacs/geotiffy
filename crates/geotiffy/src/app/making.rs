//! Making a new file from layers: what the panels for that have in common. Both let the user choose the area, the pixels and
//! the storage, say what the file will be like, and write it while the user goes on.

mod form;

use std::path::{Path, PathBuf};

use crate::lineup::{describe, heights_text};
use crate::not_ground::taken_off_text;

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Area, BareGround, ChangedAreas, Changing, ColourBy, ContourOptions, Contours, ConvertHeights,
    ConvertOptions, Crs, DistanceToCells, Flow, FlowFiles, Joining, LayerId, Levels, Like,
    LineFile, LineUp, LinedUp, Measures, Named, Numbers, Outlook, Polygonize, Polygonized,
    Quantity, Ramp, Raster, RasterFormat, RasterInfo, Shape, Shift, Standing, Style, Task, Terrain,
    TilesMade, Tiling, Under, VectorStyle, compute, convert, convert_split, height_ratio, join,
    join_split, line_up, preview, preview_computed, preview_contours, preview_joined,
    preview_polygons, write_bare_ground, write_change_areas, write_contours, write_polygons,
};

use super::files::{InUse, LayerFile};
use super::heights;
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::measuring::Measuring;
use super::on_pixels::{FromFeatures, distance_text};
use super::polygon_choice::{PolygonChoice, PolygonLayer};
use super::saving;
use super::sizes::{self, Differences, plain_text};
use super::sources::{Candidate, Source};
use super::status::number_text;
use super::summing::{AreasWritten, Shapes, Surveys};
use form::{Form, Keep};
pub use form::{
    USUAL_SMOOTHING, field, length_drag, numbers_of, radius_of_smoothing, sized_field,
    smoothing_of_filled,
};

/// The panel that a new file is described in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Maker {
    Export,
    Analysis,
}

impl Maker {
    pub const ALL: [Maker; 2] = [Maker::Export, Maker::Analysis];
}

/// What becomes of the layers.
#[derive(Debug, Clone, PartialEq)]
pub enum Recipe {
    Convert,
    Join(Joining),
    Compute {
        task: Box<Task>,
        /// What a formula can call the layers, and the place of each among the sources. For those that it does not use, that
        /// of any.
        names: Vec<(String, usize)>,
    },
    /// Lines and not a raster.
    Contours {
        band: usize,
        levels: Levels,
        marking: ContourOptions,
        kind: LineFile,
    },
    /// Polygons and not a raster.
    Polygons {
        band: usize,
        how: Polygonize,
        kind: LineFile,
    },
    /// The first source moved onto the second.
    LineUp {
        band: usize,
        other_band: usize,
        farthest: Option<f64>,
        /// The ground that did not change, whose heights the copy is brought onto.
        unchanged: Option<Shapes>,
    },
    /// The areas of cut and fill between two surveys, the later one first, and not a raster.
    ChangeAreas {
        surveys: Box<Surveys>,
        smallest: usize,
        kind: LineFile,
    },
    /// A raster made from features: values between their corners, a heatmap, and so on. It has no sources.
    FromFeatures(Box<FromFeatures>),
    /// How far each pixel lies from the cells of a band with a value, or with one of `values`, at the pixels of the layer.
    Distance {
        band: usize,
        values: Vec<f64>,
        within: Option<f64>,
    },
    /// Where water runs over the whole layer, at its own pixels.
    Flow {
        band: usize,
        made: FlowMade,
        /// The least area that streams drain, in square metres, or that of about 1000 pixels.
        stream_area: Option<f64>,
    },
    /// The first source without what the second one marks, at its own pixels.
    BareGround {
        band: usize,
        under: Under,
    },
    /// The heights of a band counted from something else, at the pixels of the layer.
    Heights {
        band: usize,
        way: heights::Way,
        /// The user was told that models are downloaded for it.
        downloads: bool,
    },
}

/// The file of "Water flow".
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum FlowMade {
    #[default]
    Drained,
    Directions,
    Filled,
    Streams,
    Basins,
    BasinOutlines,
}

impl FlowMade {
    pub const ALL: [FlowMade; 6] = [
        FlowMade::Drained,
        FlowMade::Directions,
        FlowMade::Filled,
        FlowMade::Streams,
        FlowMade::Basins,
        FlowMade::BasinOutlines,
    ];

    /// Whether it follows streams, which drain at least an area.
    pub fn follows_streams(self) -> bool {
        matches!(
            self,
            FlowMade::Streams | FlowMade::Basins | FlowMade::BasinOutlines
        )
    }

    /// Whether it is a vector file, a GeoPackage.
    fn is_drawn(self) -> bool {
        matches!(self, FlowMade::Streams | FlowMade::BasinOutlines)
    }
}

impl Recipe {
    /// Whether it makes a raster of the kind that is chosen. Others are lines, or always a GeoTIFF.
    pub fn writes_pixels(&self) -> bool {
        !matches!(
            self,
            Recipe::Contours { .. }
                | Recipe::Polygons { .. }
                | Recipe::ChangeAreas { .. }
                | Recipe::Flow { .. }
                | Recipe::BareGround { .. }
        )
    }

    /// What the file will be like, and what the user is told besides.
    fn preview(&self, sources: &[Raster], options: &ConvertOptions) -> Foretold {
        let outlook = match self {
            Recipe::Convert => preview(&sources[0], options),
            Recipe::Join(joining) => preview_joined(sources, *joining, options),
            Recipe::Compute { task, names } => {
                preview_computed(task, &named(names, sources), options)
            }
            Recipe::Contours { band, .. } => preview_contours(&sources[0], *band, options),
            Recipe::Polygons { band, .. } => preview_polygons(&sources[0], *band, options),
            Recipe::FromFeatures(from) => from.outlook(options),
            Recipe::ChangeAreas { surveys, .. } => {
                preview_polygons(&sources[0], surveys.band, options)
            }
            // The form does not apply: the whole layer, as it is.
            Recipe::Flow { band, .. } | Recipe::BareGround { band, .. } => {
                let one = ConvertOptions {
                    bands: vec![*band],
                    ..ConvertOptions::default()
                };
                preview(&sources[0], &one)
            }
            Recipe::Distance { band, .. } | Recipe::Heights { band, .. } => {
                let one = ConvertOptions {
                    bands: vec![*band],
                    numbers: Some(Numbers::Float32),
                    ..ConvertOptions::default()
                };
                preview(&sources[0], &one)
            }
            Recipe::LineUp {
                band,
                other_band,
                farthest,
                ..
            } => {
                let one = ConvertOptions {
                    bands: vec![*band],
                    ..options.clone()
                };
                let outlook = preview(&sources[0], &one).map_err(|error| error.to_string())?;
                let found = (sources[0]).find_shift(
                    *band,
                    &sources[1],
                    *other_band,
                    *farthest,
                    &mut |_| std::ops::ControlFlow::Continue(()),
                );
                let shift = found.map_err(|error| error.to_string())?;
                return Ok((outlook, Some(describe(&shift, false))));
            }
        };
        outlook
            .map(|outlook| (outlook, None))
            .map_err(|error| error.to_string())
    }
}

fn named<'a>(names: &'a [(String, usize)], sources: &'a [Raster]) -> Vec<Named<'a>> {
    let named = names.iter().map(|(name, source)| Named {
        name,
        raster: &sources[*source],
    });
    named.collect()
}

/// Everything that the new file depends on.
#[derive(Clone, PartialEq)]
struct Request {
    recipe: Recipe,
    sources: Vec<Source>,
    form: Form,
    /// What the map shows, or what is drawn on it.
    seen: Option<Shape>,
    /// That of the map, which `seen` has the coordinates of.
    map: Option<Crs>,
}

/// A file being written.
pub struct Writing {
    /// What the user is told that it is.
    doing: String,
    /// Whether it shows what several layers show already.
    pub is_joined: bool,
    /// Whether it has the heights of a layer, counted from something else.
    pub is_conversion: bool,
    pub progress: Progress,
    pub job: Job<Made>,
    /// The style that the new layer is drawn in, if not its first one.
    pub look: Option<Style>,
}

pub enum Made {
    /// No file was chosen, or the user stopped it.
    Nothing,
    /// A raster, with what the user is told about it when there is more to say than its name.
    Done(PathBuf, Option<String>),
    /// Lines or polygons, which become a vector layer, with what the user is told about them, the coordinate system they
    /// are in, and how the layer looks when it has a look of its own.
    Drawn(PathBuf, String, Option<Crs>, Option<VectorStyle>),
    /// Areas of cut and fill, which become a vector layer and are listed, with what the user is told about them.
    Areas(Box<AreasWritten>, String),
    Failed(String),
}

/// What to write, from the moment the user asked for it.
pub struct Order {
    recipe: Recipe,
    sources: Vec<LayerFile>,
    options: ConvertOptions,
    /// How the result is cut into tiles, when it is a folder of them.
    tiling: Option<Tiling>,
    /// The layer whose pixels the result is to have.
    like: Option<LayerFile>,
    /// The names of the layers, with their files.
    pub layers: Vec<(String, PathBuf)>,
    /// Whether the files say how they were made.
    pub record: bool,
    /// What the user is told sizes in.
    pub measures: Measures,
}

impl Order {
    fn is_joined(&self) -> bool {
        matches!(self.recipe, Recipe::Join(_))
    }

    /// What the user is told while it is being written.
    fn doing(&self) -> String {
        let from = match &self.sources[..] {
            [source] => source.file_name(),
            several => format!("{} layers", several.len()),
        };
        match &self.recipe {
            Recipe::Convert | Recipe::Join(_) => format!("Exporting from {from}"),
            Recipe::Compute { task, .. } => match **task {
                Task::Calculate(_) => format!("Calculating from {from}"),
                Task::Reclassify { .. } => format!("Reclassifying {from}"),
                Task::RemovePatches { .. } => format!("Removing small patches from {from}"),
                Task::Terrain { .. } => format!("Working out the terrain of {from}"),
                Task::Colour(_) => format!("Colouring {from}"),
                Task::Around { .. } => format!("Working out what lies around each pixel of {from}"),
                Task::NotGround { .. } | Task::Standing { .. } => {
                    format!("Finding what is not ground in {from}")
                }
            },
            Recipe::Contours { .. } => format!("Drawing contours of {from}"),
            Recipe::Polygons { .. } => format!("Drawing polygons of {from}"),
            Recipe::LineUp { .. } => format!("Lining up {}", self.sources[0].file_name()),
            Recipe::ChangeAreas { .. } => {
                format!(
                    "Numbering the cut and fill of {}",
                    self.sources[0].file_name()
                )
            }
            Recipe::Flow { .. } => format!("Following the water over {from}"),
            Recipe::BareGround { .. } => format!(
                "Taking off what stands on the ground in {}",
                self.sources[0].file_name()
            ),
            Recipe::FromFeatures(from) => from.doing(),
            Recipe::Distance { .. } => format!("Measuring the distance to the cells of {from}"),
            Recipe::Heights { .. } => format!("Converting the heights of {from}"),
        }
    }

    /// Whether it makes a folder of tiles, and not a file.
    pub fn makes_tiles(&self) -> bool {
        self.tiling.is_some()
    }

    /// What the names of the tiles, and that of their folder, begin with.
    fn stem_of_tiles(&self) -> String {
        match self.recipe {
            Recipe::Join(Joining::OnTop) => "merged".into(),
            Recipe::Join(Joining::AsBands) => "stacked".into(),
            _ => saving::possible_name(&self.sources[0].stem()),
        }
    }

    pub fn suggested_name(&self) -> String {
        if self.makes_tiles() {
            return format!("{} tiles", self.stem_of_tiles());
        }
        let name = self.suggested_tiff();
        match (self.options.format, name.strip_suffix(".tif")) {
            (format, Some(stem)) => format!("{stem}.{}", format.endings()[0]),
            (_, None) => name,
        }
    }

    /// The same as if it were a GeoTIFF.
    fn suggested_tiff(&self) -> String {
        let stem = match &self.recipe {
            Recipe::FromFeatures(from) => from.stem.clone(),
            _ => self.sources[0].stem(),
        };
        let after = |ending: &str| format!("{stem}-{ending}.tif");
        match &self.recipe {
            Recipe::Convert => after("export"),
            Recipe::Join(Joining::OnTop) => "merged.tif".into(),
            Recipe::Join(Joining::AsBands) => "stacked.tif".into(),
            Recipe::Compute { task, .. } => match **task {
                Task::Calculate(_) => "calculated.tif".into(),
                Task::Reclassify { .. } => after("classes"),
                Task::RemovePatches { .. } => after("cleaned"),
                Task::Terrain { terrain, .. } => after(match terrain {
                    Terrain::Slope { .. } => "slope",
                    Terrain::Aspect => "aspect",
                    Terrain::Hillshade(_) => "hillshade",
                    Terrain::Ruggedness => "ruggedness",
                    Terrain::Roughness => "roughness",
                    Terrain::Position => "position",
                    Terrain::ProfileCurvature => "profile-curvature",
                    Terrain::PlanCurvature => "plan-curvature",
                    Terrain::MeanCurvature => "mean-curvature",
                }),
                Task::Colour(_) => after("colours"),
                Task::Around { statistic, .. } => after(statistic.name()),
                Task::NotGround { .. } | Task::Standing { .. } => after("not-ground"),
            },
            Recipe::Contours { kind, .. } => {
                format!("{stem}-contours.{}", kind.endings()[0])
            }
            Recipe::Polygons { kind, .. } => {
                format!("{stem}-polygons.{}", kind.endings()[0])
            }
            Recipe::LineUp { .. } => after("lined-up"),
            Recipe::ChangeAreas { kind, .. } => {
                format!("{stem}-changes.{}", kind.endings()[0])
            }
            Recipe::FromFeatures(from) => after(from.ending()),
            Recipe::Distance { .. } => after("distance"),
            Recipe::Heights { .. } => after("heights"),
            Recipe::BareGround { .. } => after("ground"),
            Recipe::Flow { made, .. } => match made {
                FlowMade::Drained => after("drained"),
                FlowMade::Directions => after("directions"),
                FlowMade::Filled => after("filled"),
                FlowMade::Basins => after("basins"),
                FlowMade::Streams => format!("{stem}-streams.gpkg"),
                FlowMade::BasinOutlines => format!("{stem}-basins.gpkg"),
            },
        }
    }

    /// What kind of file it is, and the endings it can have.
    pub fn kind(&self) -> (&'static str, &'static [&'static str]) {
        match &self.recipe {
            Recipe::Contours { kind, .. }
            | Recipe::Polygons { kind, .. }
            | Recipe::ChangeAreas { kind, .. } => (lines_text(*kind), kind.endings()),
            Recipe::Flow { made, .. } if made.is_drawn() => {
                let kind = LineFile::GeoPackage;
                (lines_text(kind), kind.endings())
            }
            _ => (self.options.format.name(), self.options.format.endings()),
        }
    }

    /// The name to write to, and whether it may replace a file: the user was asked about the one that was chosen, which can
    /// lack its ending.
    pub fn name(&self, chosen: PathBuf) -> (PathBuf, bool) {
        if self.makes_tiles() {
            // A folder is never replaced, and its name is not to look like that of a file.
            let folder = match RasterFormat::of(&chosen) {
                Ok(_) => chosen.with_extension(""),
                Err(_) => chosen,
            };
            return (folder, false);
        }
        match &self.recipe {
            Recipe::Contours { kind, .. }
            | Recipe::Polygons { kind, .. }
            | Recipe::ChangeAreas { kind, .. } => {
                let (file, was_asked) = saving::lines_name(chosen, *kind);
                // A Shapefile is several files, and the user was asked about one of them.
                let is_there = file.exists();
                (file, was_asked && is_there)
            }
            Recipe::Flow { made, .. } if made.is_drawn() => {
                let (file, was_asked) = saving::lines_name(chosen, LineFile::GeoPackage);
                let is_there = file.exists();
                (file, was_asked && is_there)
            }
            _ => saving::raster_name(chosen, self.options.format),
        }
    }

    pub fn run(mut self, result: &Path, overwrite: bool, progress: &Progress) -> Made {
        if let Some(problem) = is_shown(result, &self.layers) {
            return Made::Failed(problem);
        }
        self.options.overwrite = overwrite;
        self.options.record = self.record && self.options.format.can_say_how_it_was_made();
        if let Some(file) = &self.like {
            match like_of(file) {
                Ok(like) => self.options.like = Some(like),
                Err(message) => return Made::Failed(message),
            }
        }
        let options = &self.options;
        let on_progress = &mut |done| progress.report(done);
        let outcome = open_all(&self.sources);
        let (_in_use, sources) = match outcome {
            Ok(opened) => opened,
            Err(message) => return Made::Failed(message),
        };
        let tiling = self.tiling.clone().map(|tiling| Tiling {
            name: Some(self.stem_of_tiles()),
            ..tiling
        });
        let outcome = (|| {
            if let Some(tiling) = &tiling {
                let made = match &self.recipe {
                    Recipe::Join(joining) => {
                        join_split(&sources, *joining, result, tiling, options, on_progress)
                    }
                    _ => convert_split(&sources[0], result, tiling, options, on_progress),
                }?;
                return Ok(Made::Done(
                    result.to_owned(),
                    Some(tiles_text(result, made)),
                ));
            }
            match &self.recipe {
                Recipe::Convert => convert(&sources[0], result, options, on_progress),
                Recipe::Join(joining) => join(&sources, *joining, result, options, on_progress),
                Recipe::Compute { task, names } => {
                    let files = named(names, &sources);
                    compute(task, &files, result, options, on_progress)
                }
                Recipe::Contours {
                    band,
                    levels,
                    marking,
                    ..
                } => {
                    let source = &sources[0];
                    // As the engine draws them: in the system asked for, or else in that of the raster.
                    let crs = (options.crs.clone()).or_else(|| source.info().crs.clone());
                    return write_contours(
                        source,
                        *band,
                        levels,
                        marking,
                        result,
                        options,
                        on_progress,
                    )
                    .map(|contours| {
                        let told = drawn_text(result, &contours);
                        Made::Drawn(result.to_owned(), told, crs, None)
                    });
                }
                Recipe::Polygons { band, how, .. } => {
                    let source = &sources[0];
                    let crs = (options.crs.clone()).or_else(|| source.info().crs.clone());
                    return write_polygons(source, *band, how, result, options, on_progress).map(
                        |made| {
                            let told = polygons_text(result, &made, how.smallest);
                            Made::Drawn(result.to_owned(), told, crs, None)
                        },
                    );
                }
                Recipe::LineUp {
                    band,
                    other_band,
                    farthest,
                    unchanged,
                } => {
                    let options = ConvertOptions {
                        made_from: unchanged
                            .iter()
                            .filter_map(Shapes::file)
                            .map(Path::to_owned)
                            .collect(),
                        ..options.clone()
                    };
                    let unchanged = match unchanged.clone().map(Shapes::outlines).transpose() {
                        Ok(unchanged) => unchanged,
                        Err(message) => return Ok(Made::Failed(message)),
                    };
                    let how = LineUp {
                        farthest: *farthest,
                        unchanged,
                    };
                    let (source, other) = (&sources[0], &sources[1]);
                    let made = line_up(
                        source,
                        *band,
                        other,
                        *other_band,
                        &how,
                        result,
                        &options,
                        on_progress,
                    )?;
                    let unit = source.info().bands[band - 1].unit.as_deref();
                    let told = lined_up_text(self.measures, result, &made, unit);
                    return Ok(Made::Done(result.to_owned(), Some(told)));
                }
                Recipe::ChangeAreas {
                    surveys, smallest, ..
                } => {
                    let (after, before) = (&sources[0], &sources[1]);
                    let (band, before_band) = (surveys.band, surveys.before_band);
                    let ratio = height_ratio(after, band, before, before_band)?;
                    let how = Changing {
                        ignore_below: surveys.ignore_below,
                        smallest: *smallest,
                        ..Changing::default()
                    };
                    let areas = write_change_areas(
                        after,
                        band,
                        before,
                        before_band,
                        &how,
                        result,
                        options.overwrite,
                        on_progress,
                    )?;
                    let told = areas_text(result, &areas, *smallest);
                    let written = AreasWritten {
                        areas,
                        file: result.to_owned(),
                        ratio,
                        surveys: (**surveys).clone(),
                        crs: after.info().crs.clone(),
                    };
                    return Ok(Made::Areas(Box::new(written), told));
                }
                Recipe::FromFeatures(from) => {
                    let told = from.write(result, options, on_progress)?;
                    return Ok(Made::Done(result.to_owned(), Some(told)));
                }
                Recipe::Distance {
                    band,
                    values,
                    within,
                } => {
                    let how = DistanceToCells {
                        band: *band,
                        values: values.clone(),
                        within: *within,
                        options: options.clone(),
                    };
                    let made = sources[0].distance(&how, result, on_progress)?;
                    let told = distance_text(result, &made, true);
                    return Ok(Made::Done(result.to_owned(), Some(told)));
                }
                Recipe::Flow {
                    band,
                    made,
                    stream_area,
                } => {
                    let file = Some(result.to_owned());
                    let mut files = FlowFiles {
                        stream_area: *stream_area,
                        record: self.record,
                        ..FlowFiles::default()
                    };
                    match made {
                        FlowMade::Drained => files.drained = file,
                        FlowMade::Directions => files.directions = file,
                        FlowMade::Filled => files.filled = file,
                        FlowMade::Streams => files.streams = file,
                        FlowMade::Basins => files.basins = file,
                        FlowMade::BasinOutlines => files.basin_outlines = file,
                    }
                    let source = &sources[0];
                    let flow = source.flow(*band, &files, options.overwrite, on_progress)?;
                    let unit = source.info().bands[band - 1].unit.as_deref();
                    let told = flow_text(self.measures, result, &flow, *made, unit);
                    if made.is_drawn() {
                        let crs = source.info().crs.clone();
                        let look = look_of_drawn_flow(*made, &flow);
                        return Ok(Made::Drawn(result.to_owned(), told, crs, Some(look)));
                    }
                    return Ok(Made::Done(result.to_owned(), Some(told)));
                }
                Recipe::Heights {
                    band,
                    way,
                    downloads,
                } => {
                    let models = heights::models();
                    models.complete(
                        *way,
                        *downloads,
                        "The tool \"Convert heights\"",
                        on_progress,
                    )?;
                    let how = ConvertHeights {
                        band: *band,
                        from: way.0,
                        to: way.1,
                        options: options.clone(),
                    };
                    let made = sources[0].convert_heights(&how, &models, result, on_progress)?;
                    let told = format!(
                        "Wrote {}. {}",
                        result.display(),
                        heights::converted_text(*way, &made, "pixel")
                    );
                    return Ok(Made::Done(result.to_owned(), Some(told)));
                }
                Recipe::BareGround { band, under } => {
                    let how = BareGround {
                        band: *band,
                        under: *under,
                        keeps_buildings: false,
                        overwrite: options.overwrite,
                        record: options.record,
                    };
                    let standing = Standing::Marked(&sources[1]);
                    let taken_off =
                        write_bare_ground(&sources[0], standing, &how, result, on_progress)?;
                    let told =
                        format!("Wrote {}. {}", result.display(), taken_off_text(&taken_off));
                    return Ok(Made::Done(result.to_owned(), Some(told)));
                }
            }
            .map(|()| Made::Done(result.to_owned(), None))
        })();
        match outcome {
            Ok(made) => made,
            Err(error) if error.is_cancelled() => Made::Nothing,
            Err(error) => Made::Failed(error.to_string()),
        }
    }
}

/// Says why a file cannot be written, when one of these layers shows it. Windows would refuse at the very end, and elsewhere
/// the map would show a mix of both files.
pub fn is_shown(result: &Path, layers: &[(String, PathBuf)]) -> Option<String> {
    let result_file = result.canonicalize().ok()?;
    let same = |file: &Path| file.canonicalize().is_ok_and(|file| file == result_file);
    let (layer, _) = layers.iter().find(|(_, file)| same(file))?;
    Some(format!(
        "{} is shown as the layer {layer}. Choose another name, or remove that layer first.",
        result.display()
    ))
}

/// The pixels of the file of a layer.
fn like_of(file: &LayerFile) -> Result<Like, String> {
    let (_in_use, raster) = file.open()?;
    Like::of(&raster).map_err(|error| format!("{}: {error}", file.file_name()))
}

/// What says that they are in use comes first, so that it is dropped last.
fn open_all(files: &[LayerFile]) -> Result<(Vec<InUse>, Vec<Raster>), String> {
    files.iter().map(LayerFile::open).collect()
}

type Foretold = Result<(Outlook, Option<String>), String>;

/// What a form is about: what is done, and to which layer where there is only one.
pub type Subject = (&'static str, Option<LayerId>);

/// What the panels need to know about the map.
#[derive(Clone, Copy)]
pub struct Around<'a> {
    pub map: Option<&'a Crs>,
    /// The part of the map that is seen.
    pub view: Option<Area>,
    /// The layers of the map with polygons.
    pub polygons: &'a [PolygonLayer],
    /// Those with points, for the panel "Analyse".
    pub points: &'a [PolygonLayer],
    /// Those with lines, for the same.
    pub lines: &'a [PolygonLayer],
    /// Those with pixels.
    pub rasters: &'a [Candidate<'a>],
}

/// What the result is like where nothing else is chosen: a file, or a layer of features.
#[derive(Clone, Copy)]
pub struct Model<'a> {
    pub name: &'a str,
    pub crs: Option<&'a Crs>,
    /// West, south, east and north, which typed limits begin with.
    pub limits: [f64; 4],
    /// Whether it has pixels, whose size the result has when none is typed.
    pub has_pixels: bool,
}

impl<'a> Model<'a> {
    pub fn of(name: &'a str, info: &'a RasterInfo) -> Model<'a> {
        // A file without a position is counted from 0, 0, as the map does.
        let limits = match &info.placement {
            Some(place) => [place.west, place.south, place.east, place.north],
            None => [0.0, -(info.height as f64), info.width as f64, 0.0],
        };
        Model {
            name,
            crs: info.crs.as_ref(),
            limits,
            has_pixels: true,
        }
    }
}

/// A new file: what the user has chosen for it, what it will be like, and how far it is written.
pub struct Making {
    maker: Maker,
    subject: Option<Subject>,
    form: Form,
    /// The code of another coordinate system that the user is typing, and why it is of no use.
    code: String,
    code_problem: Option<String>,
    /// What is drawn on the map to be kept.
    pub drawing: Option<Measuring>,
    request: Option<Request>,
    /// What the last request will make.
    foretold: Option<(Request, Foretold)>,
    foretelling: Option<(Request, Job<Foretold>)>,
    pub writing: Option<Writing>,
    /// The style that a new file is drawn in. Set after each `begin` by the tools that have one.
    pub look: Option<Style>,
}

impl Making {
    pub fn new(maker: Maker) -> Self {
        Making {
            maker,
            subject: None,
            form: Form::new(),
            code: String::new(),
            code_problem: None,
            drawing: None,
            request: None,
            foretold: None,
            foretelling: None,
            writing: None,
            look: None,
        }
    }

    /// Begins with a new form when it is about something else than the last one, and says whether it did. `bands` is how many
    /// there are to choose from.
    pub fn begin(&mut self, subject: Subject, bands: usize) -> bool {
        self.look = None;
        let is_new = self.subject != Some(subject);
        if is_new {
            self.subject = Some(subject);
            self.form = Form::new();
            self.drawing = None;
        }
        // A file that was replaced can have other bands.
        if self.form.bands.len() != bands {
            self.form.bands = (1..=bands).map(|band| (band, true)).collect();
        }
        is_new
    }

    /// Puts a size in the field of the pixel size.
    pub fn suggest_pixel_size(&mut self, size: String) {
        self.form.pixel_size = size;
    }

    pub fn start_over(&mut self) {
        self.subject = None;
    }

    /// The bands in their new order, and whether they are kept.
    pub fn bands(&mut self) -> &mut [(usize, bool)] {
        &mut self.form.bands
    }

    /// Whether clicks on the map belong to the drawing.
    pub fn is_drawing(&self) -> bool {
        (self.drawing.as_ref()).is_some_and(|drawing| !drawing.is_finished())
    }

    /// Another tool is used on the map.
    pub fn stop_drawing(&mut self) {
        if self.is_drawing() {
            self.drawing = None;
        }
    }

    /// The polygons that it keeps what lies inside of.
    pub fn polygons(&mut self) -> &mut PolygonChoice {
        &mut self.form.polygons
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.foretelling.is_none() && self.writing.is_none() && self.is_foretold()
    }

    fn is_foretold(&self) -> bool {
        self.request.as_ref() == self.foretold.as_ref().map(|(request, _)| request)
    }

    /// Finds out what the current choices will make, one request after the other: the user may be moving the map.
    pub fn foretell(&mut self, context: &egui::Context) {
        if let Some((request, job)) = self.foretelling.take() {
            match job.result() {
                None => self.foretelling = Some((request, job)),
                Some(outcome) => {
                    let stopped = || Err("This stopped unexpectedly".into());
                    self.foretold = Some((request, outcome.unwrap_or_else(stopped)));
                }
            }
        }
        if self.foretelling.is_some() || self.is_foretold() {
            return;
        }
        let Some(request) = self.request.clone() else {
            self.foretold = None;
            return;
        };
        let (asked, tiling) = (request.clone(), request.tiling());
        let job = Job::start(context, move || {
            let mut options = asked.options()?;
            if let Some(source) = &asked.form.like {
                options.like = Some(like_of(&source.file)?);
            }
            let files: Vec<LayerFile> = asked.sources.into_iter().map(|it| it.file).collect();
            let (_in_use, sources) = open_all(&files)?;
            let foretold = asked.recipe.preview(&sources, &options)?;
            if let Some(tiling) = &tiling {
                tiling
                    .count(&foretold.0)
                    .map_err(|error| error.to_string())?;
            }
            Ok(foretold)
        });
        self.foretelling = Some((request, job));
    }

    /// What to write now. `None` while something does not fit together.
    pub fn order(&self) -> Option<Order> {
        let request = self.request.as_ref()?;
        Some(Order {
            recipe: request.recipe.clone(),
            sources: request.sources.iter().map(|it| it.file.clone()).collect(),
            options: request.options().ok()?,
            tiling: request.tiling(),
            like: request.form.like.as_ref().map(|source| source.file.clone()),
            layers: Vec::new(),
            record: false,
            measures: Measures::default(),
        })
    }

    /// `work` writes the file, in a thread of its own.
    pub fn write(
        &mut self,
        order: Order,
        context: &egui::Context,
        work: impl FnOnce(Order, &Progress) -> Made + Send + 'static,
    ) {
        let (doing, is_joined, look) = (order.doing(), order.is_joined(), self.look.clone());
        let is_conversion = matches!(order.recipe, Recipe::Heights { .. });
        let progress = Progress::default();
        let reported = progress.clone();
        let job = Job::start(context, move || work(order, &reported));
        self.writing = Some(Writing {
            doing,
            is_joined,
            is_conversion,
            progress,
            job,
            look,
        });
    }

    pub fn stop(&self) {
        if let Some(writing) = &self.writing {
            writing.progress.stop();
        }
    }

    /// The panel is closed, or describes nothing, so nothing has to be known any more.
    pub fn rest(&mut self) {
        self.request = None;
        self.stop_drawing();
    }

    /// What the form describes now is to be foretold, and written when the user says so.
    pub fn ask(&mut self, recipe: Recipe, sources: Vec<Source>, around: Around) {
        let seen = match self.form.keep {
            Keep::View => around.view.map(Shape::Area),
            Keep::Rectangle | Keep::Outline => self.drawing.as_ref().and_then(Measuring::shape),
            _ => None,
        };
        self.request = Some(Request {
            recipe,
            sources,
            form: self.form.clone(),
            seen,
            map: around.map.cloned(),
        });
    }

    /// Whether the form asks for a folder of tiles.
    pub fn makes_tiles(&self) -> bool {
        (self.request.as_ref()).is_some_and(|request| request.tiling().is_some())
    }

    /// What the file will be like, and the button that writes it.
    pub fn show_end(&mut self, ui: &mut Ui, button: &str, hint: &str, actions: &mut Vec<Action>) {
        self.show_outlook(ui);
        if self.show_button(ui, button, hint) {
            actions.push(Action::Write(self.maker));
        }
    }

    /// The button alone, for what does not ask where to write. Returns whether it is pressed.
    pub fn show_button(&mut self, ui: &mut Ui, button: &str, hint: &str) -> bool {
        let mut is_pressed = false;
        ui.horizontal(|ui| {
            let is_possible = self.is_foretold()
                && matches!(&self.foretold, Some((_, Ok(_))))
                && self.writing.is_none();
            let button = ui.add_enabled(is_possible, egui::Button::new(button));
            is_pressed = button.on_hover_text(hint).clicked();
            if self.maker == Maker::Export && ui.button("Start over").clicked() {
                self.start_over();
            }
        });
        self.show_progress(ui);
        is_pressed
    }

    /// Why the file cannot be made, when it cannot.
    pub fn problem(&self) -> Option<&str> {
        self.foretold.as_ref()?.1.as_ref().err().map(String::as_str)
    }

    fn show_outlook(&self, ui: &mut Ui) {
        match &self.foretold {
            Some((request, Ok((outlook, told)))) => {
                note(ui, &outlook_text(outlook, &request.recipe));
                if let Some(told) = told {
                    note(ui, told);
                }
                if let Some(accuracy) = &outlook.accuracy {
                    let text = accuracy.text(sizes::measures(ui.ctx()));
                    match accuracy.metres {
                        Some(_) => note(ui, &text),
                        None => warning(ui, &text),
                    }
                }
            }
            Some((_, Err(problem))) => warning(ui, problem),
            None => {}
        }
    }

    pub fn show_progress(&self, ui: &mut Ui) {
        let Some(writing) = &self.writing else {
            return;
        };
        note(ui, &writing.doing);
        ui.horizontal(|ui| {
            let stop = match self.maker {
                Maker::Export => "Stop the export",
                Maker::Analysis => "Stop writing",
            };
            let stop = egui::Button::new(stop).small();
            let is_running = !writing.progress.is_stopping();
            if ui.add_enabled(is_running, stop).clicked() {
                writing.progress.stop();
            }
            ui.add(egui::ProgressBar::new(writing.progress.done()).show_percentage());
        });
    }
}

pub fn lines_text(kind: LineFile) -> &'static str {
    match kind {
        LineFile::GeoJson => "GeoJSON",
        LineFile::Shapefile => "Shapefile",
        LineFile::GeoPackage => "GeoPackage",
        LineFile::Dxf => "DXF, for CAD",
    }
}

/// What the user is told about a folder of tiles that has been written.
fn tiles_text(folder: &Path, made: TilesMade) -> String {
    let count = match made.tiles {
        1 => "1 tile".to_owned(),
        count => format!("{count} tiles"),
    };
    let left_out = match made.empty {
        0 => String::new(),
        1 => " 1 tile without any data was left out.".to_owned(),
        empty => format!(" {empty} tiles without any data were left out."),
    };
    format!("Exported {count} to {}.{left_out}", folder.display())
}

/// What the user is told about polygons that have been written.
fn polygons_text(file: &Path, made: &Polygonized, smallest: usize) -> String {
    let count = |count: usize| match count {
        1 => "1 polygon".to_owned(),
        count => format!("{count} polygons"),
    };
    let left_out = match made.left_out {
        0 => String::new(),
        1 => format!(" 1 polygon of fewer than {smallest} pixels was left out."),
        left_out => format!(" {left_out} polygons of fewer than {smallest} pixels were left out."),
    };
    format!(
        "Wrote {} to {}.{left_out}",
        count(made.polygons),
        file.display()
    )
}

/// What the user is told about areas of cut and fill that have been written.
fn areas_text(file: &Path, made: &ChangedAreas, smallest: usize) -> String {
    let count = match made.areas.len() {
        1 => "1 area".to_owned(),
        count => format!("{count} areas"),
    };
    let left_out = match made.left_out {
        0 => String::new(),
        1 => format!(" 1 area of fewer than {smallest} pixels is not numbered."),
        left_out => format!(" {left_out} areas of fewer than {smallest} pixels are not numbered."),
    };
    format!(
        "Wrote {count} of cut and fill to {}.{left_out}",
        file.display()
    )
}

/// What the user is told about a lined up copy that has been written.
fn lined_up_text(measures: Measures, file: &Path, made: &LinedUp, unit: Option<&str>) -> String {
    let shift = shift_in(measures, &made.shift);
    let mut told = format!("Wrote {}. {}", file.display(), describe(&shift, true));
    if let Some(higher) = made.height {
        let differences = Differences::new(measures, unit, false);
        let unit = Some(&*differences.shown.name).filter(|unit| !unit.is_empty());
        let higher = differences.of(higher);
        told += &format!(" {}", heights_text(higher, made.unchanged_pixels, unit));
    }
    told
}

/// A shift with its distance as it is shown. That of a map in degrees stays in them.
pub fn shift_in(measures: Measures, shift: &Shift) -> Shift {
    let (factor, unit) = measures.differences(shift.unit.as_deref(), false);
    Shift {
        distance: (shift.distance.0 * factor, shift.distance.1 * factor),
        unit,
        ..shift.clone()
    }
}

/// What the user is told about a file of "Water flow" that has been written.
fn flow_text(
    measures: Measures,
    file: &Path,
    flow: &Flow,
    made: FlowMade,
    unit: Option<&str>,
) -> String {
    let wrote = format!("Wrote {}.", file.display());
    match made {
        FlowMade::Filled => {
            let differences = Differences::new(measures, unit, flow.in_metres);
            let deepest = plain_text(differences.of(flow.deepest));
            let deepest = differences.shown.after(&deepest);
            match flow.raised {
                0 => format!("{wrote} There were no hollows to fill."),
                1 => format!("{wrote} 1 pixel was raised, by {deepest}."),
                raised => format!("{wrote} {raised} pixels were raised, by at most {deepest}."),
            }
        }
        FlowMade::Directions => format!(
            "{wrote} Each pixel says where its water goes: 1 to the east, 2 to the south-east, and so on clockwise to 128 to the north-east, and 0 where it leaves the layer."
        ),
        FlowMade::Drained => {
            let square = match flow.in_metres {
                true => "m²",
                false => "square units",
            };
            match flow.largest_drained {
                Some(largest) => format!(
                    "{wrote} Each pixel holds the area whose water runs through it, its own included, in {square}. The most is {} {square}.",
                    number_text(largest)
                ),
                None => wrote,
            }
        }
        FlowMade::Streams => {
            let lines = match flow.streams.unwrap_or(0) {
                1 => "1 line".to_owned(),
                count => format!("{count} lines"),
            };
            let orders = match flow.highest_order {
                Some(highest) if highest > 1 => format!(", of orders 1 to {highest}"),
                _ => String::new(),
            };
            format!(
                "Wrote {lines} of streams that drain at least {}{orders} to {}.",
                drained_text(measures, flow),
                file.display()
            )
        }
        FlowMade::Basins | FlowMade::BasinOutlines => {
            let basins = match flow.basins.unwrap_or(0) {
                1 => "1 basin".to_owned(),
                count => format!("{count} basins"),
            };
            format!(
                "{wrote} It holds {basins}, the land that drains to each outlet of a stream that drains at least {}.",
                drained_text(measures, flow)
            )
        }
    }
}

/// The least area that streams drain, in hectares or acres.
fn drained_text(measures: Measures, flow: &Flow) -> String {
    let land = measures.land();
    let area = land.of(flow.stream_area.unwrap_or(0.0));
    format!("{} {}", plain_text(area), land.name)
}

/// How the lines of streams or the outlines of basins look: streams darker as their order rises, and basins outlined only.
fn look_of_drawn_flow(made: FlowMade, flow: &Flow) -> VectorStyle {
    let mut look = VectorStyle::nth(1);
    match made {
        FlowMade::Streams => {
            look.width = 2.0;
            look.colours = ColourBy::Ramp {
                of: Quantity::Column("strahler".into()),
                ramp: Ramp::Davos,
                is_reversed: true,
                // So that streams of the first order are not white.
                low: 0.0,
                high: f64::from(flow.highest_order.unwrap_or(1).max(1)),
            };
        }
        _ => look.fill = 0.0,
    }
    look
}

/// What the user is told about lines that have been written.
fn drawn_text(file: &Path, contours: &Contours) -> String {
    let lines = match contours.lines {
        1 => "1 line".into(),
        count => format!("{count} lines"),
    };
    let heights = match contours.lowest == contours.highest {
        true => format!("at {}", number_text(contours.lowest)),
        false => format!(
            "from {} to {}",
            number_text(contours.lowest),
            number_text(contours.highest)
        ),
    };
    let lost = match contours.has_lost_degrees {
        true => " The drawing is in degrees, which nothing in a DXF file says.",
        false => "",
    };
    let left_out = match contours.left_out {
        0 => String::new(),
        1 => " 1 ring was shorter than the shortest to keep, and left out.".to_owned(),
        count => format!(" {count} rings were shorter than the shortest to keep, and left out."),
    };
    format!(
        "Wrote {lines} {heights} to {}.{lost}{left_out}",
        file.display()
    )
}

fn outlook_text(outlook: &Outlook, recipe: &Recipe) -> String {
    let digits = |size: f64| {
        let text = format!("{size:.6}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let (across, down) = (digits(outlook.pixel_width), digits(outlook.pixel_height));
    let size = match across == down {
        true => across,
        false => format!("{across} x {down}"),
    };
    let (width, height) = (outlook.width, outlook.height);
    match recipe {
        Recipe::Contours { .. } => {
            return format!("Lines over {width} x {height} pixels of {size}.");
        }
        Recipe::Polygons { .. } => {
            return format!("Polygons over {width} x {height} pixels of {size}.");
        }
        Recipe::ChangeAreas { .. } => {
            return format!("Areas over {width} x {height} pixels of {size}.");
        }
        Recipe::Flow { .. } | Recipe::BareGround { .. } => {
            return format!("The whole layer, {width} x {height} pixels of {size}.");
        }
        _ => {}
    }
    let bands = match outlook.bands {
        1 => "1 band".into(),
        count => format!("{count} bands"),
    };
    format!(
        "{width} x {height} pixels of {size}, {bands}. {} before compression.",
        crate::output::bytes_text(outlook.bytes)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outlook_names_sizes_that_can_be_read() {
        let mut outlook = Outlook {
            width: 1200,
            height: 800,
            bands: 3,
            pixel_width: 0.05,
            pixel_height: 0.05,
            bytes: 2_880_000,
            resampling: None,
            accuracy: None,
        };
        assert_eq!(
            outlook_text(&outlook, &Recipe::Convert),
            "1200 x 800 pixels of 0.05, 3 bands. 2.9 MB before compression."
        );
        (outlook.pixel_height, outlook.bands) = (10.0, 1);
        outlook.bytes = 7_400_000_000_000_000;
        assert_eq!(
            outlook_text(&outlook, &Recipe::Convert),
            "1200 x 800 pixels of 0.05 x 10, 1 band. 7400.0 TB before compression."
        );
    }
}
