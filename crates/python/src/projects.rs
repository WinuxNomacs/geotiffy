//! Projects. The Python code in `_projects.py` gives them their shape.

use std::path::{Path, PathBuf};

use geotiffy_core::{
    Arranged, Bookmark, Camera, Channel, Contents, DecimalMark, Decorations, Features, Formula,
    HeightsFrom, LEAST_SHARE, LayerContent, MapPicture, OnProgress, PackReport, Packing, PerPage,
    PointTable, Printing, Project, ProjectGroup, ProjectLayer, ProjectLayout, ProjectRow,
    ProjectScene, ProjectSplit, ProjectTheme, ProjectViews, Recipe, Rule, Scales, SecondView,
    Separator, Shade, Style, Styled, TableColumn, TableReading, ThemeLayer, TileFormat,
    TileOptions, VectorStyle,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::crs::{Described, describe, read};
use crate::looks::{Look, Service, Shown, web};
use crate::making::{Lighting, light_of, lighting_of, statistic_of, terrain_of, words_of};
use crate::raster::{Corners, Size, area_of};
use crate::{Error, failed, job};

/// A map, as Python gives it.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub struct Given {
    crs: Option<String>,
    view: Option<Corners>,
    layers: Vec<GivenLayer>,
    scene: Option<SceneOf>,
    /// Each with its name, whether it is shown, and whether it is open.
    groups: Vec<GroupOf>,
    rows: Vec<RowOf>,
    themes: Vec<GivenTheme>,
    views: ViewsOf,
    bookmarks: Vec<BookmarkOf>,
    /// As the text that a project file holds, or `None` for none.
    decorations: Option<String>,
    /// The place of the layer that is the ground, when the user of the window has said it.
    ground: Option<usize>,
    /// The file of findings.
    findings: Option<PathBuf>,
    /// Each as [`ProjectLayout::to_json`] writes it.
    layouts: Vec<String>,
}

/// The views of a project that the window saved, which Python keeps as they are: the map theme of the first, and the second
/// view, if any: "beside" or "below", the share of the window of the first, whether they follow each other, and its place, 3D
/// view and map theme.
type ViewsOf = (Option<String>, Option<SecondOf>);
type SecondOf = (
    String,
    f32,
    bool,
    Option<Corners>,
    Option<SceneOf>,
    Option<String>,
);

fn views_of(views: &ProjectViews) -> ViewsOf {
    let second = views.second.as_ref().map(|second| {
        let split = match second.split {
            ProjectSplit::Beside => "beside",
            ProjectSplit::Below => "below",
        };
        (
            split.to_owned(),
            second.share,
            second.follows,
            (second.view).map(|it| (it.west, it.south, it.east, it.north)),
            second.scene.as_ref().map(scene_of),
            second.theme.clone(),
        )
    });
    (views.theme.clone(), second)
}

/// A bookmark: its name, the west, south, east and north of its place, the coordinate system of those, and the camera of a 3D
/// view that the window kept, as `SceneOf` gives it.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct BookmarkOf {
    name: String,
    view: Corners,
    crs: Option<String>,
    camera: Option<CameraOf>,
}

/// The target's easting and northing, its height, the heading, the tilt and the distance.
type CameraOf = (f64, f64, f64, f64, f64, f64);

impl BookmarkOf {
    fn bookmark(self) -> PyResult<Bookmark> {
        Ok(Bookmark {
            name: self.name,
            area: area_of(self.view),
            crs: read(self.crs)?,
            camera: self.camera.map(camera_of),
        })
    }
}

/// A bookmark, as it is read.
#[derive(IntoPyObject)]
struct LoadedBookmark {
    name: String,
    view: Corners,
    crs: Option<Described>,
    camera: Option<CameraOf>,
}

impl LoadedBookmark {
    fn of(bookmark: &Bookmark) -> LoadedBookmark {
        let area = bookmark.area;
        LoadedBookmark {
            name: bookmark.name.clone(),
            view: (area.west, area.south, area.east, area.north),
            crs: bookmark.crs.as_ref().map(describe),
            camera: bookmark.camera.as_ref().map(camera_tuple),
        }
    }
}

fn camera_tuple(camera: &Camera) -> CameraOf {
    let Camera {
        target,
        height,
        heading,
        tilt,
        distance,
    } = *camera;
    (target.0, target.1, height, heading, tilt, distance)
}

fn camera_of((east, north, height, heading, tilt, distance): CameraOf) -> Camera {
    Camera {
        target: (east, north),
        height,
        heading,
        tilt,
        distance,
    }
}

/// A group: its name, whether it is shown, and whether it is open.
type GroupOf = (String, bool, bool);

/// A row of the list of layers: whether it is a group, its place among the groups or among the layers, and how many groups it
/// is in.
type RowOf = (bool, usize, usize);

/// A map theme, with the layers and groups by their places.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct GivenTheme {
    name: String,
    layers: Vec<GivenThemeLayer>,
    groups: Vec<(usize, bool)>,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct GivenThemeLayer {
    layer: usize,
    visible: bool,
    opacity: f32,
    /// Of a raster. Without it and `vector`, the layer keeps its own.
    style: Look,
    /// Of points, lines and polygons, as the text of a style file.
    vector: Option<String>,
}

impl GivenTheme {
    fn theme(self) -> PyResult<ProjectTheme> {
        let layers = self.layers.into_iter().map(|kept| {
            let style = match (kept.style.given()?, kept.vector) {
                (Some(_), Some(_)) => {
                    return Err(Error::new_err(
                        "a theme gives a layer either a Style or a VectorStyle",
                    ));
                }
                (Some(style), None) => Some(Styled::Raster(Box::new(style))),
                (None, Some(text)) => Some(Styled::Vector(Box::new(
                    VectorStyle::from_json(&text).map_err(failed)?,
                ))),
                (None, None) => None,
            };
            Ok(ThemeLayer {
                layer: kept.layer,
                is_visible: kept.visible,
                opacity: kept.opacity,
                style,
            })
        });
        Ok(ProjectTheme {
            name: self.name,
            layers: layers.collect::<PyResult<_>>()?,
            groups: self.groups,
        })
    }
}

/// A map theme of a project, as it is read.
#[derive(IntoPyObject)]
struct LoadedTheme {
    name: String,
    layers: Vec<LoadedThemeLayer>,
    groups: Vec<(usize, bool)>,
}

#[derive(IntoPyObject)]
struct LoadedThemeLayer {
    layer: usize,
    visible: bool,
    opacity: f32,
    /// As the text of a style file.
    style: Option<String>,
    /// As the text of a style file for points, lines and polygons.
    vector: Option<String>,
}

impl LoadedTheme {
    fn of(theme: &ProjectTheme) -> PyResult<LoadedTheme> {
        let layers = theme.layers.iter().map(|kept| {
            let (style, vector) = match &kept.style {
                Some(Styled::Raster(style)) => (Some(style.to_json().map_err(failed)?), None),
                Some(Styled::Vector(style)) => (None, Some(style.to_json().map_err(failed)?)),
                None => (None, None),
            };
            Ok(LoadedThemeLayer {
                layer: kept.layer,
                visible: kept.is_visible,
                opacity: kept.opacity,
                style,
                vector,
            })
        });
        Ok(LoadedTheme {
            name: theme.name.clone(),
            layers: layers.collect::<PyResult<_>>()?,
            groups: theme.groups.clone(),
        })
    }
}

/// The 3D view of a project that the window saved, which Python keeps as it is: the place of the layer of its heights, the
/// camera (its target's easting and northing, its height, heading, tilt and distance), the exaggeration and the light.
type SceneOf = (usize, CameraOf, f64, bool);

fn scene_of(scene: &ProjectScene) -> SceneOf {
    (
        scene.heights,
        camera_tuple(&scene.camera),
        scene.exaggeration,
        scene.is_lit,
    )
}

fn project_scene((heights, camera, exaggeration, is_lit): SceneOf) -> ProjectScene {
    ProjectScene {
        heights,
        camera: camera_of(camera),
        exaggeration,
        is_lit,
    }
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct GivenLayer {
    name: String,
    visible: bool,
    opacity: f32,
    /// Without one, it is a basemap.
    file: Option<PathBuf>,
    style: Look,
    basemap: Option<Service>,
    /// How points, lines and polygons look, as the text of a style file. Without it, as the style kept beside the file says, or
    /// else in the next of the usual colours.
    vector: Option<String>,
    /// What the numbers of a vector file that names no coordinate system are in.
    assumed: Option<String>,
    /// What is known of how a table of text is read as points.
    table: Option<GivenTable>,
    /// Which layer of a file that holds several.
    layer: Option<String>,
    /// Of a folder of tiles: those that make the raster, or else all that fit.
    tiles: Option<Vec<PathBuf>>,
    /// What a live layer is worked out from, and how.
    live: Option<Live>,
    shade: Option<ShadeOf>,
    /// The closest and the farthest scale it is drawn at.
    scales: (Option<f64>, Option<f64>),
    /// What the heights of a raster count from, as a project writes it.
    heights_from: Option<String>,
}

/// The heights of another layer of the project, by its place, that light and darken the colours of a raster.
#[derive(FromPyObject, IntoPyObject)]
#[pyo3(from_item_all)]
struct ShadeOf {
    layer: usize,
    band: usize,
    strength: f64,
    light: Lighting,
}

impl ShadeOf {
    fn shade(&self) -> (usize, Shade) {
        let light = light_of(self.light);
        let shade = Shade {
            strength: self.strength,
            ..Shade::new(self.band, light)
        };
        (self.layer, shade)
    }

    fn of((layer, shade): (usize, Shade)) -> ShadeOf {
        ShadeOf {
            layer,
            band: shade.band,
            strength: shade.strength,
            light: lighting_of(shade.light),
        }
    }
}

/// A formula or a terrain, with what it is worked out from: the layers by their places, each with the name that a formula
/// calls it.
#[derive(FromPyObject, IntoPyObject)]
#[pyo3(from_item_all)]
struct Live {
    formula: Option<String>,
    terrain: Option<String>,
    band: usize,
    percent: bool,
    /// Of a hillshade, as `terrain` takes it.
    light: Option<Lighting>,
    /// The distance in metres over which a surface is fitted to the heights, on each side of a pixel.
    over: Option<f64>,
    /// A statistic of the pixels around each one, as `around` names it, and the distance within which they count.
    around: Option<String>,
    within: Option<f64>,
    sources: Vec<(String, usize)>,
}

impl Live {
    fn recipe(&self) -> PyResult<Recipe> {
        match (&self.formula, &self.terrain, &self.around) {
            (None, None, Some(what)) => Ok(Recipe::Around {
                band: self.band,
                statistic: statistic_of(what)?,
                within: (self.within).ok_or_else(|| Error::new_err("a statistic needs within"))?,
            }),
            (Some(text), None, None) => {
                let formula = Formula::parse(text).map_err(|mistake| failed(mistake.into()))?;
                Ok(Recipe::Formula(formula))
            }
            (None, Some(what), None) => {
                let light = self.light.unwrap_or((315.0, 45.0, 1.0, false));
                let terrain = terrain_of(what, self.percent, light)?;
                Ok(Recipe::Terrain {
                    band: self.band,
                    terrain,
                    over: self.over,
                })
            }
            _ => Err(Error::new_err(
                "a live layer is worked out by a formula, as a terrain or as a statistic around each pixel",
            )),
        }
    }

    fn of(recipe: &Recipe, sources: &[(String, usize)]) -> Live {
        let mut live = Live {
            formula: None,
            terrain: None,
            band: 1,
            percent: false,
            light: None,
            over: None,
            around: None,
            within: None,
            sources: sources.to_vec(),
        };
        match recipe {
            Recipe::Formula(formula) => live.formula = Some(formula.text().to_owned()),
            Recipe::Terrain {
                band,
                terrain,
                over,
            } => {
                let (what, percent, light) = words_of(*terrain);
                (live.terrain, live.band, live.percent) = (Some(what.to_owned()), *band, percent);
                (live.light, live.over) = (light, *over);
            }
            Recipe::Around {
                band,
                statistic,
                within,
            } => {
                (live.around, live.band) = (Some(statistic.name().to_owned()), *band);
                live.within = Some(*within);
            }
        }
        live
    }
}

/// What Python knows of how a table is read. The rest is guessed from the table.
#[derive(FromPyObject, Default)]
#[pyo3(from_item_all)]
pub struct GivenTable {
    /// Of easting and northing, and of the height if there is one: none, two or three.
    columns: Vec<GivenColumn>,
    separator: Option<String>,
    decimal: Option<String>,
    header: Option<bool>,
}

/// A number counts from 1, and a text is a name of the header.
#[derive(FromPyObject)]
enum GivenColumn {
    Number(usize),
    Name(String),
}

impl GivenTable {
    /// How the table is read, as a layer keeps it. The table is read for it, and let go.
    pub fn reading(&self, file: &Path) -> PyResult<TableReading> {
        let word = |what: &str, word: &str, known: Vec<&str>| {
            Error::new_err(format!(
                "a {what} is one of {}, and not {word:?}",
                known.join(", ")
            ))
        };
        let separator = (self.separator.as_deref())
            .map(|it| {
                let known = Separator::ALL.map(Separator::word).to_vec();
                Separator::of_word(it).ok_or_else(|| word("separator", it, known))
            })
            .transpose()?;
        let decimal = (self.decimal.as_deref())
            .map(|it| {
                let known = DecimalMark::ALL.map(DecimalMark::word).to_vec();
                DecimalMark::of_word(it).ok_or_else(|| word("decimal mark", it, known))
            })
            .transpose()?;
        let columns = self.columns.iter().map(|column| match column {
            GivenColumn::Number(number) => TableColumn::Numbered(*number),
            GivenColumn::Name(name) => TableColumn::Named(name.clone()),
        });
        let columns: Vec<TableColumn> = columns.collect();
        let table = PointTable::read(file).map_err(failed)?;
        let layout = table
            .layout_with(
                separator,
                decimal,
                self.header,
                &columns,
                "columns=(east, north)",
            )
            .map_err(failed)?;
        Ok(table.reading(&layout))
    }
}

/// How a table is read, for Python: the words of its separator and decimal mark, whether it has a header, and each
/// column by its name or its number.
pub type ToldTable = (
    &'static str,
    &'static str,
    bool,
    Vec<(Option<String>, Option<usize>)>,
);

pub fn tell_table(reading: &TableReading) -> ToldTable {
    let column = |column: &TableColumn| match column {
        TableColumn::Named(name) => (Some(name.clone()), None),
        TableColumn::Numbered(number) => (None, Some(*number)),
    };
    let places = [
        Some(&reading.east),
        Some(&reading.north),
        reading.height.as_ref(),
    ];
    (
        reading.separator.word(),
        reading.decimal.word(),
        reading.has_header,
        places.into_iter().flatten().map(column).collect(),
    )
}

/// A map, as a file holds it.
#[derive(IntoPyObject)]
pub struct Loaded {
    crs: Option<Described>,
    view: Option<Corners>,
    layers: Vec<LoadedLayer>,
    scene: Option<SceneOf>,
    groups: Vec<GroupOf>,
    rows: Vec<RowOf>,
    themes: Vec<LoadedTheme>,
    views: ViewsOf,
    bookmarks: Vec<LoadedBookmark>,
    decorations: Option<String>,
    /// The place of the layer that is the ground, when the user of the window has said it.
    ground: Option<usize>,
    findings: Option<PathBuf>,
    layouts: Vec<String>,
}

#[derive(IntoPyObject)]
struct LoadedLayer {
    name: String,
    visible: bool,
    opacity: f32,
    file: Option<PathBuf>,
    /// As the text of a style file.
    style: Option<String>,
    basemap: Option<Service>,
    /// As the text of a style file for points, lines and polygons.
    vector: Option<String>,
    assumed: Option<Described>,
    table: Option<ToldTable>,
    layer: Option<String>,
    tiles: Option<Vec<PathBuf>>,
    live: Option<Live>,
    shade: Option<ShadeOf>,
    scales: (Option<f64>, Option<f64>),
    heights_from: Option<String>,
}

impl Given {
    /// The project, and the services that tiles may be downloaded from.
    fn project(self) -> PyResult<(Project, Vec<geotiffy_core::Service>)> {
        let mut known = Vec::new();
        let mut layers = Vec::new();
        let mut vectors = 0;
        for layer in self.layers {
            let shade = layer.shade.as_ref().map(ShadeOf::shade);
            let (closest, farthest) = layer.scales;
            let scales = Scales { closest, farthest };
            let heights_from = match &layer.heights_from {
                Some(word) => Some(HeightsFrom::of_word(word).ok_or_else(|| {
                    PyValueError::new_err(format!(
                        "heights count from \"ellipsoid\", \"EGM2008\", \"EGM96\" or the file of a model, and not from {word:?}"
                    ))
                })?),
                None => None,
            };
            if let Some(live) = &layer.live {
                // Its ranges are found where it is drawn.
                let usual = || Style::grey(Channel::new(1, Rule::USUAL));
                layers.push(ProjectLayer {
                    scales,
                    heights_from,
                    shade,
                    content: LayerContent::Live {
                        recipe: live.recipe()?,
                        sources: live.sources.clone(),
                        style: layer.style.given()?.unwrap_or_else(usual),
                    },
                    name: layer.name,
                    is_visible: layer.visible,
                    opacity: layer.opacity,
                });
                continue;
            }
            // A GeoPackage, KML or KMZ holds rasters too: what the name stands for says which this is.
            let is_raster = match &layer.file {
                Some(file) => {
                    Contents::names_raster(file, layer.layer.as_deref()).map_err(failed)?
                }
                None => false,
            };
            let content = match (layer.file, layer.basemap) {
                (Some(file), None) if Features::is_vector_file(&file) && !is_raster => {
                    if layer.style.is_given() {
                        return Err(Error::new_err(format!(
                            "{} holds points, lines and polygons, which a VectorStyle gives a look, and not the style \
                             of a raster",
                            file.display()
                        )));
                    }
                    if layer.layer.is_some() && PointTable::is_named_so(&file) {
                        return Err(Error::new_err(format!(
                            "a layer is named for a file that holds several, as a GeoPackage, KML or GPX file does, and {} is a table of points",
                            file.display()
                        )));
                    }
                    // The style of a layer is kept under its name, also when the file has only that one. A file that
                    // is not there yet, or has several, says so when it is drawn.
                    let only = || Features::only_layer(&file).ok().flatten();
                    let named = layer.layer.clone().or_else(only);
                    let style = match &layer.vector {
                        Some(text) => VectorStyle::from_json(text).map_err(failed)?,
                        // As a raster opens with the style kept beside it.
                        None => match VectorStyle::kept_beside_layer(&file, named.as_deref()) {
                            Some(kept) => kept.map_err(failed)?,
                            None => VectorStyle::nth_for(vectors, &file),
                        },
                    };
                    vectors += 1;
                    let table = match (PointTable::is_named_so(&file), &layer.table) {
                        (true, table) => {
                            let guessed = GivenTable::default();
                            Some(table.as_ref().unwrap_or(&guessed).reading(&file)?)
                        }
                        (false, None) => None,
                        (false, Some(_)) => return Err(not_a_table(&file)),
                    };
                    LayerContent::Vector {
                        file,
                        style,
                        assumed: read(layer.assumed)?,
                        table,
                        layer: layer.layer,
                    }
                }
                (Some(file), None) if layer.table.is_some() => return Err(not_a_table(&file)),
                (Some(file), None) if layer.vector.is_some() || layer.assumed.is_some() => {
                    return Err(Error::new_err(format!(
                        "a VectorStyle and a coordinate system are for a file of points, lines and polygons, and {} is \
                         not named as one",
                        file.display()
                    )));
                }
                (Some(file), None) => LayerContent::File {
                    style: layer.style.style_of(
                        &file,
                        layer.layer.as_deref(),
                        layer.tiles.as_deref(),
                    )?,
                    tiles: layer.tiles,
                    layer: layer.layer.clone(),
                    file,
                },
                (None, Some(basemap)) => {
                    let is_known = basemap.is_known();
                    let service = basemap.service()?;
                    if is_known {
                        known.push(service.clone());
                    }
                    LayerContent::Basemap(service)
                }
                _ => return Err(Error::new_err("a layer is either a file or a basemap")),
            };
            layers.push(ProjectLayer {
                scales,
                heights_from,
                shade,
                name: layer.name,
                is_visible: layer.visible,
                opacity: layer.opacity,
                content,
            });
        }
        // Kept only while its heights are those of a raster, as they were, so that the window can open it.
        let gives_heights = |heights: usize| {
            layers.get(heights).is_some_and(|layer: &ProjectLayer| {
                matches!(
                    layer.content,
                    LayerContent::File { .. } | LayerContent::Live { .. }
                )
            })
        };
        let ground = self.ground.filter(|place| gives_heights(*place));
        let scene = (self.scene)
            .filter(|scene| gives_heights(scene.0))
            .map(project_scene);
        // A view keeps a map theme that the project still has.
        let names: Vec<String> = self.themes.iter().map(|theme| theme.name.clone()).collect();
        let has_theme = |theme: &String| names.contains(theme);
        let (first_theme, second) = self.views;
        let second = second.map(|(split, share, follows, view, scene, theme)| SecondView {
            split: match split.as_str() {
                "below" => ProjectSplit::Below,
                _ => ProjectSplit::Beside,
            },
            share: share.clamp(LEAST_SHARE, 1.0 - LEAST_SHARE),
            follows,
            view: view.map(area_of),
            scene: scene
                .filter(|scene| gives_heights(scene.0))
                .map(project_scene),
            theme: theme.filter(has_theme),
        });
        let views = ProjectViews {
            theme: first_theme.filter(has_theme),
            second,
        };
        let groups = self
            .groups
            .into_iter()
            .map(|(name, is_visible, is_open)| ProjectGroup {
                name,
                is_visible,
                is_open,
            });
        let rows = (self.rows.into_iter()).map(|(is_group, place, depth)| ProjectRow {
            is_group,
            place,
            depth,
        });
        let themes = self.themes.into_iter().map(GivenTheme::theme);
        let layouts = (self.layouts.iter())
            .map(|text| ProjectLayout::from_json(text, layers.len()))
            .collect::<geotiffy_core::Result<_>>()
            .map_err(failed)?;
        let project = Project {
            arranged: Arranged {
                groups: groups.collect(),
                rows: rows.collect(),
                themes: themes.collect::<PyResult<_>>()?,
                bookmarks: (self.bookmarks.into_iter())
                    .map(BookmarkOf::bookmark)
                    .collect::<PyResult<_>>()?,
                decorations: match &self.decorations {
                    Some(text) => Decorations::from_json(text).map_err(failed)?,
                    None => Decorations::default(),
                },
                layouts,
                ground,
                findings: self.findings,
            },
            scene,
            crs: read(self.crs)?,
            view: self.view.map(area_of),
            layers,
            views,
        };
        Ok((project, known))
    }

    /// As [`Project::as_drawn`] says: a view as it was kept, from above or in 3D, as a map theme shows it, and at the place
    /// of a bookmark, when they are named. In 3D, a longest side is the width, and the height two thirds of it.
    fn draw(
        self,
        size: Size,
        view: Option<usize>,
        theme: Option<&str>,
        bookmark: Option<&str>,
    ) -> PyResult<(Project, MapPicture)> {
        let (project, known) = self.project()?;
        let (project, scene) = project.as_drawn(view, theme, bookmark).map_err(failed)?;
        let Some(scene) = scene else {
            let drawn = job::run(None, |on_progress| {
                project.draw(size, &web(), &known, on_progress)
            })?;
            return Ok((project, drawn));
        };
        let size = match size {
            Size::LongestSide(longest) => (longest, (longest * 2 / 3).max(1)),
            Size::Exactly(width, height) => (width, height),
        };
        let card = geotiffy_scene::card(false).map_err(Error::new_err)?;
        let drawn = job::run(None, |on_progress| {
            Ok(geotiffy_scene::picture_on(
                &card,
                &project,
                &scene,
                size,
                &web(),
                &known,
                on_progress,
            ))
        })?;
        Ok((project, drawn.map_err(Error::new_err)?))
    }
}

/// Reads a project, and which other computers its files lie on.
#[pyfunction]
pub fn load_project(py: Python, file: PathBuf) -> PyResult<(Loaded, Vec<String>)> {
    let project = py.detach(|| Project::load(&file)).map_err(failed)?;
    let computers = project.other_computers(&std::path::absolute(&file)?);
    let arranged = &project.arranged;
    let groups = (arranged.groups.iter())
        .map(|group| (group.name.clone(), group.is_visible, group.is_open))
        .collect();
    let rows = (arranged.rows.iter())
        .map(|row| (row.is_group, row.place, row.depth))
        .collect();
    let themes = arranged.themes.iter().map(LoadedTheme::of);
    let themes = themes.collect::<PyResult<_>>()?;
    let bookmarks = arranged.bookmarks.iter().map(LoadedBookmark::of).collect();
    let layers = project.layers.into_iter().map(|layer| {
        let (mut vector, mut assumed, mut table, mut named, mut live, mut some_tiles) =
            (None, None, None, None, None, None);
        let (file, style, basemap) = match layer.content {
            LayerContent::Live {
                recipe,
                sources,
                style,
            } => {
                live = Some(Live::of(&recipe, &sources));
                (None, Some(style.to_json().map_err(failed)?), None)
            }
            LayerContent::File {
                file,
                style,
                layer,
                tiles,
            } => {
                named = layer;
                some_tiles = tiles;
                (Some(file), Some(style.to_json().map_err(failed)?), None)
            }
            LayerContent::Basemap(service) => (None, None, Some(Service::of(service, true))),
            LayerContent::Vector {
                file,
                style,
                assumed: crs,
                table: reading,
                layer,
            } => {
                named = layer;
                table = reading.as_ref().map(tell_table);
                vector = Some(style.to_json().map_err(failed)?);
                assumed = crs.as_ref().map(describe);
                (Some(file), None, None)
            }
        };
        Ok(LoadedLayer {
            name: layer.name,
            visible: layer.is_visible,
            opacity: layer.opacity,
            file,
            style,
            basemap,
            vector,
            assumed,
            table,
            layer: named,
            tiles: some_tiles,
            live,
            shade: layer.shade.map(ShadeOf::of),
            scales: (layer.scales.closest, layer.scales.farthest),
            heights_from: layer.heights_from.map(HeightsFrom::word),
        })
    });
    let loaded = Loaded {
        crs: project.crs.as_ref().map(describe),
        view: (project.view).map(|it| (it.west, it.south, it.east, it.north)),
        layers: layers.collect::<PyResult<_>>()?,
        scene: project.scene.as_ref().map(scene_of),
        groups,
        rows,
        themes,
        views: views_of(&project.views),
        bookmarks,
        ground: arranged.ground,
        findings: arranged.findings.clone(),
        decorations: (!arranged.decorations.is_empty()).then(|| arranged.decorations.to_json()),
        layouts: arranged
            .layouts
            .iter()
            .map(ProjectLayout::to_json)
            .collect(),
    };
    Ok((loaded, computers))
}

#[pyfunction]
pub fn save_project(py: Python, project: Given, file: PathBuf, overwrite: bool) -> PyResult<()> {
    py.detach(|| {
        let (project, _) = project.project()?;
        project.save(&file, overwrite).map_err(failed)
    })
}

#[pyfunction]
#[pyo3(signature = (project, size, theme=None, bookmark=None, view=None))]
pub fn draw_project<'py>(
    py: Python<'py>,
    project: Given,
    size: Size,
    theme: Option<String>,
    bookmark: Option<String>,
    view: Option<usize>,
) -> PyResult<Shown<'py>> {
    let (theme, bookmark) = (theme.as_deref(), bookmark.as_deref());
    let (_, drawn) = py.detach(|| project.draw(size, view, theme, bookmark))?;
    Ok(Shown::of(py, &drawn))
}

/// Returns whether the picture is rough, and what it lacks.
#[pyfunction]
#[pyo3(signature = (project, file, size, overwrite, theme=None, bookmark=None, view=None))]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn save_project_picture(
    py: Python,
    project: Given,
    file: PathBuf,
    size: Size,
    overwrite: bool,
    theme: Option<String>,
    bookmark: Option<String>,
    view: Option<usize>,
) -> PyResult<(bool, Vec<String>)> {
    py.detach(|| {
        let styles: Vec<PathBuf> = (project.layers.iter())
            .filter_map(|layer| layer.style.file().map(Path::to_owned))
            .collect();
        let (project, drawn) = project.draw(size, view, theme.as_deref(), bookmark.as_deref())?;
        let files = project.layers.iter().filter_map(ProjectLayer::file);
        let sources: Vec<&Path> = files.chain(styles.iter().map(PathBuf::as_path)).collect();
        let picture = &drawn.drawing.picture;
        (picture.save_png_credited(&file, &sources, overwrite, &drawn.credits)).map_err(failed)?;
        Ok((drawn.drawing.is_rough, drawn.notes))
    })
}

/// The levels with the tiles of each, the bytes of all, where they lie in degrees, whether they are rough, and what they lack.
type MadeTiles = (Vec<(u8, u64)>, u64, [f64; 4], bool, Vec<String>);

/// Makes map tiles of the project as [`Project::save_tiles`] does.
#[pyfunction]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn save_project_tiles(
    py: Python,
    project: Given,
    result: PathBuf,
    levels: Option<(u8, u8)>,
    format: &str,
    quality: Option<u8>,
    is_double: bool,
    theme: Option<String>,
    overwrite: bool,
    progress: Option<Py<PyAny>>,
) -> PyResult<MadeTiles> {
    let format = TileFormat::named(format)
        .ok_or_else(|| Error::new_err(format!("tiles are png, jpeg or webp, and not {format}")))?;
    let options = TileOptions {
        levels: levels.map(|(coarsest, finest)| coarsest..=finest),
        format,
        is_double,
        quality,
        name: None,
    };
    py.detach(|| {
        let (project, _) = project.project()?;
        let (project, _) = (project.as_drawn(None, theme.as_deref(), None)).map_err(failed)?;
        let saved = job::run(progress, |on_progress| {
            project.save_tiles(&options, &result, overwrite, on_progress)
        })?;
        let levels = saved.levels.iter().map(|made| (made.level, made.tiles));
        Ok((
            levels.collect(),
            saved.bytes,
            saved.bounds,
            saved.is_rough,
            saved.notes,
        ))
    })
}

/// Prints a layout of the project, by its name, into files as `Project::print_files` does, with `page` counted from 0. Returns
/// whether a page is rough, what they lack, and the files written.
#[pyfunction]
#[expect(clippy::too_many_arguments, reason = "the keywords of a Python method")]
pub fn print_project(
    py: Python,
    project: Given,
    layout: String,
    file: PathBuf,
    dots_per_inch: u32,
    jpeg: Option<u8>,
    overwrite: bool,
    date: String,
    name: String,
    page: Option<usize>,
) -> PyResult<(bool, Vec<String>, Vec<PathBuf>)> {
    py.detach(|| {
        let styles: Vec<PathBuf> = (project.layers.iter())
            .filter_map(|layer| layer.style.file().map(Path::to_owned))
            .collect();
        let (project, known) = project.project()?;
        let web = web();
        let in_3d = |project: &Project, scene: &ProjectScene, size, on_progress: OnProgress| {
            let card = geotiffy_scene::card(false)?;
            geotiffy_scene::picture_on(&card, project, scene, size, &web, &known, on_progress)
        };
        let printing = Printing {
            dots_per_inch,
            date,
            project: name,
            web: &web,
            own: &known,
            in_3d: Some(&in_3d),
            jpeg,
            page: None,
        };
        let sources: Vec<&Path> = (project.files())
            .chain(styles.iter().map(PathBuf::as_path))
            .collect();
        let printed = job::run(None, |on_progress| {
            project.print_files(
                &layout,
                &file,
                &sources,
                overwrite,
                &printing,
                page,
                on_progress,
            )
        })?;
        Ok((printed.is_rough, printed.notes, printed.files))
    })
}

/// A service that a script names, checked.
/// The files of a pack, each with its name there, where it lies and its bytes, and what who packs should know.
type Listed = (Vec<(String, PathBuf, u64)>, Vec<String>);

fn listed(packing: &Packing) -> Listed {
    let files = (packing.files().iter())
        .map(|file| (file.name.clone(), file.from.clone(), file.bytes))
        .collect();
    (files, packing.notes().to_vec())
}

/// What a pack of the project would hold, as `Project::packing` says.
#[pyfunction]
pub fn list_pack(py: Python, project: Given) -> PyResult<Listed> {
    py.detach(|| {
        let (project, _) = project.project()?;
        Ok(listed(&project.packing().map_err(failed)?))
    })
}

/// The name of the project in a pack, those of the report and the table, the bytes of all, and what it holds.
type PackedProject = (String, Option<(String, String)>, u64, Listed);

/// Packs the project as `Packing::save` does. A report is asked for with its title, what a page holds and the raster under
/// its map.
#[pyfunction]
pub fn pack_project(
    py: Python,
    project: Given,
    result: PathBuf,
    report: Option<(String, String, Option<PathBuf>)>,
    overwrite: bool,
    progress: Option<Py<PyAny>>,
) -> PyResult<PackedProject> {
    let report = report
        .map(|(title, per_page, under)| {
            let per_page = PerPage::named(&per_page).ok_or_else(|| {
                Error::new_err(format!(
                    "how many findings a page holds, \"{per_page}\" is none of 1, 2 and \"fit\""
                ))
            })?;
            PyResult::Ok((title, per_page, under))
        })
        .transpose()?;
    py.detach(|| {
        let (project, _) = project.project()?;
        let packing = project.packing().map_err(failed)?;
        let under = (report.as_ref())
            .and_then(|(_, _, under)| under.as_ref())
            .map(geotiffy_core::Raster::open)
            .transpose()
            .map_err(failed)?;
        let asked = report.as_ref().map(|(title, per_page, _)| PackReport {
            title,
            per_page: *per_page,
            under: under.as_ref(),
        });
        let packed = job::run(progress, |on_progress| {
            packing.save(&result, asked.as_ref(), overwrite, on_progress)
        })?;
        Ok((
            packed.project,
            packed.report,
            packed.bytes,
            listed(&packing),
        ))
    })
}

#[pyfunction]
pub fn basemap(name: &str, url: &str, finest_level: u8, credit: &str) -> PyResult<Service> {
    let service = geotiffy_core::Service::own(name, url, finest_level, credit).map_err(failed)?;
    Ok(Service::of(service, false))
}

/// Those that Geotiffy knows.
#[pyfunction]
pub fn basemaps() -> Vec<Service> {
    let listed = geotiffy_core::Service::listed().into_iter();
    listed.map(|service| Service::of(service, false)).collect()
}

/// What a file of points, lines and polygons holds. It is read whole, and then let go.
#[pyfunction]
#[pyo3(signature = (file, table=None, layer=None))]
pub fn describe_vector<'py>(
    py: Python<'py>,
    file: PathBuf,
    table: Option<GivenTable>,
    layer: Option<String>,
) -> PyResult<Bound<'py, PyDict>> {
    // Known by its name, as a layer of a project is: what opens here can be drawn too.
    let endings = |endings: &mut dyn Iterator<Item = &str>| {
        let endings: Vec<String> = endings.map(|ending| format!(".{ending}")).collect();
        endings.join(", ")
    };
    if table.is_none() && !Features::is_named_so(&file) {
        let points = match PointTable::is_named_so(&file) {
            true => ". A table of points is opened with open_points",
            false => "",
        };
        return Err(Error::new_err(format!(
            "cannot open {}: a file of points, lines and polygons is known by its name, which ends in {}{points}",
            file.display(),
            endings(&mut Features::endings())
        )));
    }
    if table.is_some() && !PointTable::is_named_so(&file) {
        return Err(Error::new_err(format!(
            "cannot open {}: a table of points is known by its name, which ends in {}",
            file.display(),
            endings(&mut PointTable::endings())
        )));
    }
    let (features, reading) = py.detach(|| {
        let reading = table.map(|table| table.reading(&file)).transpose()?;
        let features = job::run(None, |on_progress| {
            Features::open_as(&file, layer.as_deref(), reading.as_ref(), on_progress)
        })?;
        PyResult::Ok((features, reading))
    })?;
    let info = features.info();
    let about = PyDict::new(py);
    about.set_item("path", &info.path)?;
    about.set_item("format", info.format)?;
    about.set_item("layer", &info.layer)?;
    about.set_item("file_size", info.file_size)?;
    about.set_item("crs", info.crs.as_ref().map(describe))?;
    let bounds: Option<Corners> = (info.extent).map(|it| (it.west, it.south, it.east, it.north));
    about.set_item("bounds", bounds)?;
    about.set_item("features", info.features)?;
    about.set_item("points", info.points)?;
    about.set_item("lines", info.lines)?;
    about.set_item("polygons", info.polygons)?;
    about.set_item("without_place", info.without_place)?;
    about.set_item("left_out", info.left_out)?;
    about.set_item("first_left_out", info.first_left_out)?;
    about.set_item("links", info.links)?;
    about.set_item("styled", info.styled)?;
    about.set_item("table", reading.as_ref().map(tell_table))?;
    about.set_item("corners", info.corners)?;
    about.set_item("heights", info.heights)?;
    let columns: Vec<(&str, &str)> = (info.columns.iter())
        .map(|column| {
            let holds = match column.holds {
                geotiffy_core::Holds::Text => "text",
                geotiffy_core::Holds::Whole => "whole number",
                geotiffy_core::Holds::Number => "number",
            };
            (column.name.as_str(), holds)
        })
        .collect();
    about.set_item("columns", columns)?;
    Ok(about)
}

fn not_a_table(file: &Path) -> PyErr {
    Error::new_err(format!(
        "columns, a separator, a decimal mark and a header are for a table of points (.csv, .txt), and {} is not named \
         as one",
        file.display()
    ))
}
