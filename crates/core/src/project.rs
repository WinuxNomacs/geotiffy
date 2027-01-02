//! Projects: the layers of a map with their order and styles, its coordinate system and its view, as one file.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::ops::ControlFlow;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::around::Statistic;
use crate::basemap::{Basemap, Service, Tiles};
use crate::bookmark::Bookmark;
use crate::crs::Crs;
use crate::decorations::Decorations;
use crate::error::{Error, Result, printable};
use crate::features::{
    DecimalMark, Features, MOST_MEMORY, PointTable, Separator, TableColumn, TableReading,
};
use crate::features_3d::In3d;
use crate::formula::{Formula, Named};
use crate::heights::HeightsFrom;
use crate::job::OnProgress;
use crate::layout::{ItemContent, MOST_LAYOUTS, Others, ProjectLayout};
use crate::legend::{LegendKey, VectorKey, raster_key, vector_key};
use crate::live::{Live, Recipe};
use crate::look_file::{ColourDocument, In3dDocument, LabelDocument, LookDocument};
use crate::map::Scales;
use crate::map_pdf::write_map;
use crate::map_picture::{Drawn, draw_map};
use crate::new_file::NewFile;
use crate::pdf::{Ops, PdfFile};
use crate::picture::Picture;
use crate::placed::{Area, Drawing, PlacedRaster};
use crate::placed_features::{PlacedFeatures, VectorStyle};
use crate::raster::Raster;
use crate::relief::Shade;
use crate::ruler::{PAPER_POINTS_PER_METRE, POINTS_PER_METRE, Ruler};
use crate::scene::{Camera, EXAGGERATION, MOST_TILT};
use crate::style::Style;
use crate::style_file::{Document, Lamp};
use crate::terrain::Terrain;
use crate::theme::{Styled, Theme, ThemeLayer};
use crate::tiled::TiledRaster;
use crate::web::Web;

/// The ending of a project's name, without the dot.
pub const PROJECT_ENDING: &str = "geotiffy";

/// The most layers in a project.
pub const MOST_LAYERS: usize = 1000;

/// Raised when an older program could not read the file any more. A project is written as the lowest version that can
/// hold it, which the programs before the later ones read: 1 without basemaps, 2 without vector layers, 3 without live
/// layers, 4 without a 3D view, 5 without curvature, terrain over a distance or statistics around each pixel, 6
/// without the scales of layers, groups, map themes, a second view and bookmarks, 7 without decorations, 8 without
/// layouts to print, 9 without what the heights of a raster count from, 10 without folders of tiles, 11 without the
/// ground of the map, and 12 without a file of findings.
const VERSION: u32 = 13;
const VERSION_WITHOUT_FINDINGS: u32 = 12;
const VERSION_WITHOUT_GROUND: u32 = 11;
const VERSION_WITHOUT_TILES: u32 = 10;
const VERSION_WITHOUT_SAID_HEIGHTS: u32 = 9;
const VERSION_WITHOUT_LAYOUTS: u32 = 8;
const VERSION_WITHOUT_DECORATIONS: u32 = 7;
const VERSION_WITHOUT_ARRANGING: u32 = 6;
const VERSION_WITHOUT_FITS: u32 = 5;
const VERSION_WITHOUT_SCENE: u32 = 4;
const VERSION_WITHOUT_LIVE: u32 = 3;
const VERSION_WITHOUT_VECTORS: u32 = 2;
const VERSION_WITHOUT_BASEMAPS: u32 = 1;

/// The most live layers that one is worked out through, itself included.
const DEEPEST_LIVE: usize = 16;

/// The most ways from a live layer down to the files, one for each time that a source is read: a chain of formulas that each read
/// the one below several times takes many times longer with every step.
const MOST_WAYS: usize = 1000;

/// Far more than the largest project that can be made: a thousand layers with large styles.
const MOST_BYTES: u64 = 64 * 1024 * 1024;

/// The most characters in the name of a layer.
const LONGEST_NAME: usize = 1000;

/// The most map themes in a project.
const MOST_THEMES: usize = 1000;

/// The most bookmarks in a project.
const MOST_BOOKMARKS: usize = 1000;

/// The most bytes in the name of a file.
const LONGEST_PATH: usize = 4096;

/// What a map consists of.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    /// `None` until a layer sets it.
    pub crs: Option<Crs>,
    /// The part of the map in view, in its coordinate system. `None` when nothing is shown yet.
    pub view: Option<Area>,
    /// From the top down.
    pub layers: Vec<ProjectLayer>,
    /// When the map is seen in 3D, how.
    pub scene: Option<ProjectScene>,
    /// Its groups and map themes.
    pub arranged: Arranged,
    /// How the window shows it: in one view, or in two.
    pub views: ProjectViews,
}

/// How the window shows the map: in one view, or in two beside or below each other, each perhaps drawn with a map theme.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectViews {
    /// The map theme that the first view is drawn with, by its name: the view on the left or at the top, whose place and 3D
    /// view are those of the project.
    pub theme: Option<String>,
    pub second: Option<SecondView>,
}

/// How two views share the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectSplit {
    Beside,
    Below,
}

/// Neither of two views takes less of the window than this.
pub const LEAST_SHARE: f32 = 0.15;

/// The second view of a map, on the right or at the bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct SecondView {
    pub split: ProjectSplit,
    /// What the first view takes of the window: from [`LEAST_SHARE`] to 1 less it.
    pub share: f32,
    /// Whether each view follows the other.
    pub follows: bool,
    /// The part of the map in view. `None` when nothing is shown yet.
    pub view: Option<Area>,
    /// When it shows the map in 3D, how.
    pub scene: Option<ProjectScene>,
    /// The map theme that it is drawn with, by its name.
    pub theme: Option<String>,
}

/// How the layers of a project are grouped, and the map themes that it keeps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arranged {
    pub groups: Vec<ProjectGroup>,
    /// The rows of the list of layers, from the top down, as [`Map::rows`](crate::Map::rows) has them, the layers in their
    /// order in the list. None: each layer is a row of its own, in no group.
    pub rows: Vec<ProjectRow>,
    /// In the order they were made.
    pub themes: Vec<ProjectTheme>,
    /// In the order they were made.
    pub bookmarks: Vec<Bookmark>,
    /// What lies over the map to read it by.
    pub decorations: Decorations,
    /// Pages to print, in the order they were made.
    pub layouts: Vec<ProjectLayout>,
    /// The raster whose heights the 3D view and the tools of the window use, by its place among the layers, when the user has
    /// said it.
    pub ground: Option<usize>,
    /// The file of the findings of the site, which the panel "Findings" of the window keeps.
    pub findings: Option<PathBuf>,
}

/// A map theme of a project: its layers by their places in the list, and its groups by their places among the groups, each
/// counted from 0.
pub type ProjectTheme = Theme<usize, usize>;

impl Arranged {
    /// What is wrong with the groups of a project of this many layers, if anything.
    fn mistake(&self, layers: usize) -> Option<String> {
        if self.groups.len() > MOST_LAYERS {
            return Some(format!("it has more than {MOST_LAYERS} groups"));
        }
        if let Some(place) =
            (self.groups.iter()).position(|group| group.name.chars().count() > LONGEST_NAME)
        {
            return Some(format!("group {} has too long a name", place + 1));
        }
        if self.rows.is_empty() {
            return (!self.groups.is_empty())
                .then(|| "its groups are in no row of its list of layers".to_owned());
        }
        let places = |is_group: bool| {
            (self.rows.iter())
                .filter(move |row| row.is_group == is_group)
                .map(|row| row.place)
        };
        if !places(false).eq(0..layers) || !places(true).eq(0..self.groups.len()) {
            return Some(
                "its list of layers does not hold each layer and each group once, in order"
                    .to_owned(),
            );
        }
        let mut deepest = 0;
        for row in &self.rows {
            if row.depth > deepest {
                return Some(
                    "its list of layers has a row inside something that is not a group".to_owned(),
                );
            }
            deepest = row.depth + usize::from(row.is_group);
            if deepest > DEEPEST_GROUPS {
                return Some(format!(
                    "its groups lie more than {DEEPEST_GROUPS} deep inside each other"
                ));
            }
        }
        None
    }

    /// What is wrong with the bookmarks of a project, if anything.
    fn bookmark_mistake(&self) -> Option<String> {
        if self.bookmarks.len() > MOST_BOOKMARKS {
            return Some(format!("it has more than {MOST_BOOKMARKS} bookmarks"));
        }
        for (place, bookmark) in self.bookmarks.iter().enumerate() {
            let wrong = |what: &str| Some(format!("bookmark {} {what}", place + 1));
            if bookmark.name.trim().is_empty() || bookmark.name.chars().count() > LONGEST_NAME {
                return wrong("has no name, or too long a one");
            }
            if (self.bookmarks[..place].iter()).any(|other| other.name == bookmark.name) {
                return wrong("has the name of another one");
            }
            let area = bookmark.area;
            let is_real = [area.west, area.south, area.east, area.north]
                .iter()
                .all(|it| it.is_finite());
            if !is_real || area.west >= area.east || area.south >= area.north {
                return wrong("has a rectangle that makes no sense");
            }
            if bookmark
                .camera
                .is_some_and(|camera| camera_of(CameraEntry::of(&camera)).is_err())
            {
                return wrong("has a camera that makes no sense");
            }
        }
        None
    }

    /// What is wrong with the layouts of a project of this many layers, if anything.
    fn layout_mistake(&self, layers: usize) -> Option<String> {
        if self.layouts.len() > MOST_LAYOUTS {
            return Some(format!("it has more than {MOST_LAYOUTS} layouts"));
        }
        for (place, layout) in self.layouts.iter().enumerate() {
            let wrong = |what: &str| Some(format!("layout {} {what}", place + 1));
            if let Some(mistake) = layout.mistake(layers) {
                return wrong(&mistake);
            }
            if (self.layouts[..place].iter()).any(|other| other.name == layout.name) {
                return wrong("has the name of another one");
            }
        }
        None
    }

    /// What is wrong with the map themes of a project with these layers, if anything.
    fn theme_mistake(&self, layers: &[ProjectLayer]) -> Option<String> {
        if self.themes.len() > MOST_THEMES {
            return Some(format!("it has more than {MOST_THEMES} map themes"));
        }
        for (place, theme) in self.themes.iter().enumerate() {
            let wrong = |what: &str| Some(format!("map theme {} {what}", place + 1));
            if theme.name.trim().is_empty() || theme.name.chars().count() > LONGEST_NAME {
                return wrong("has no name, or too long a one");
            }
            if self.themes[..place]
                .iter()
                .any(|other| other.name == theme.name)
            {
                return wrong("has the name of another one");
            }
            let mut seen = vec![false; layers.len()];
            for kept in &theme.layers {
                let Some(is_seen) = seen.get_mut(kept.layer).filter(|is_seen| !**is_seen) else {
                    return wrong("names a layer that the project does not have, or one twice");
                };
                *is_seen = true;
                let is_kind = match (&layers[kept.layer].content, &kept.style) {
                    (_, None) => true,
                    (
                        LayerContent::File { .. } | LayerContent::Live { .. },
                        Some(Styled::Raster(_)),
                    ) => true,
                    (LayerContent::Vector { .. }, Some(Styled::Vector(style))) => {
                        style.is_possible()
                    }
                    _ => false,
                };
                if !is_kind || !(0.0..=1.0).contains(&kept.opacity) {
                    return wrong(&format!(
                        "gives layer {} an opacity or a style that does not suit it",
                        kept.layer + 1
                    ));
                }
            }
            let mut seen = vec![false; self.groups.len()];
            for (group, _) in &theme.groups {
                let Some(is_seen) = seen.get_mut(*group).filter(|is_seen| !**is_seen) else {
                    return wrong("names a group that the project does not have, or one twice");
                };
                *is_seen = true;
            }
        }
        None
    }

    /// Whether each layer of a project of this many is inside a hidden group.
    pub(crate) fn hidden(&self, layers: usize) -> Vec<bool> {
        let mut hidden = vec![false; layers];
        let mut above: Vec<bool> = Vec::new();
        for row in &self.rows {
            above.truncate(row.depth);
            let is_hidden = above.last().copied().unwrap_or(false);
            match row.is_group {
                true => {
                    let group = self.groups.get(row.place);
                    above.push(is_hidden || group.is_some_and(|group| !group.is_visible));
                }
                false => {
                    if let Some(layer) = hidden.get_mut(row.place) {
                        *layer = is_hidden;
                    }
                }
            }
        }
        hidden
    }

    /// The entries of a project file, the layers' as they are given, in groups as the rows have them.
    fn nested(&self, layers: Vec<serde_json::Value>) -> Result<Vec<serde_json::Value>> {
        if self.rows.is_empty() {
            return Ok(layers);
        }
        fn nest(
            rows: &[ProjectRow],
            groups: &[ProjectGroup],
            layers: &mut std::vec::IntoIter<serde_json::Value>,
        ) -> Result<Vec<serde_json::Value>> {
            let mut entries = Vec::new();
            let mut place = 0;
            while let Some(row) = rows.get(place) {
                let inside = rows[place + 1..]
                    .iter()
                    .take_while(|other| other.depth > row.depth)
                    .count();
                let end = place + 1 + inside;
                let entry = match row.is_group {
                    true => {
                        let group = &groups[row.place];
                        let entry = GroupRow {
                            group: GroupEntry {
                                name: group.name.clone(),
                                shown: group.is_visible,
                                open: group.is_open,
                                layers: nest(&rows[place + 1..end], groups, layers)?,
                            },
                        };
                        serde_json::to_value(entry)
                            .map_err(|error| Error::new(error.to_string()))?
                    }
                    false => layers
                        .next()
                        .ok_or_else(|| Error::new("its list of layers is not whole"))?,
                };
                entries.push(entry);
                place = end;
            }
            Ok(entries)
        }
        nest(&self.rows, &self.groups, &mut layers.into_iter())
    }
}

/// A group of layers, as in the window.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectGroup {
    pub name: String,
    pub is_visible: bool,
    /// Whether its rows are listed under it.
    pub is_open: bool,
}

/// A row of the list of layers: a layer or a group, by its place in its list counted from 0, and how many groups it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectRow {
    pub is_group: bool,
    pub place: usize,
    pub depth: usize,
}

/// How a map is seen in 3D.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectScene {
    /// The layer that gives the heights of the ground, by its place in the list counted from 0: a raster or a live layer.
    pub heights: usize,
    pub camera: Camera,
    /// How many times the heights are raised: within [`EXAGGERATION`].
    pub exaggeration: f64,
    /// Whether the ground is lit, as a relief is.
    pub is_lit: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectLayer {
    pub name: String,
    pub is_visible: bool,
    /// From 0, which is see-through, to 1.
    pub opacity: f32,
    pub content: LayerContent,
    /// The layer whose heights light and darken its colours, by its place in the list counted from 0, and how. Only a
    /// raster or a live layer has one.
    pub shade: Option<(usize, Shade)>,
    /// The scales it is drawn at.
    pub scales: Scales,
    /// What the heights of a raster or a live layer count from, as the user said for one that does not say it.
    pub heights_from: Option<HeightsFrom>,
}

/// What a layer of a project shows.
#[derive(Debug, Clone, PartialEq)]
pub enum LayerContent {
    /// A raster. The file is absolute: a project names it relative to its own folder when it can. `layer` names the
    /// raster in a file that holds several, as a GeoPackage does. The file can be a folder of tiles that are one raster: those in
    /// `tiles`, which lie in the folder or below it, or else all that fit.
    File {
        file: PathBuf,
        style: Style,
        layer: Option<String>,
        tiles: Option<Vec<PathBuf>>,
    },
    /// A basemap. Of a service that a user added, a project keeps the address without what follows `?`, which can hold
    /// a key, so such a service is not drawn from a project alone.
    Basemap(Service),
    /// Points, lines and polygons of a file, which is named as that of a raster is. `assumed` is the coordinate system its
    /// numbers are taken to be in when the file names none, and `None` stands for that of the map.
    Vector {
        file: PathBuf,
        style: VectorStyle,
        assumed: Option<Crs>,
        /// How a table of text is read as points. Other files have none.
        table: Option<TableReading>,
        /// Which layer of a file that holds several, by its name. Without it, the only one the file has.
        layer: Option<String>,
    },
    /// A raster worked out while it is drawn, as by [`Live`], from other layers of the project: rasters, or live layers
    /// themselves. Each source is the place of one in the list, counted from 0, with the name that a formula calls it by. A
    /// formula reads all of them, and a terrain its one.
    Live {
        recipe: Recipe,
        sources: Vec<(String, usize)>,
        style: Style,
    },
}

/// How many pixels a picture of a map has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureSize {
    /// The longer side has at most this many, and they are no finer than those of the finest raster.
    Longest(usize),
    /// Width and height.
    Exactly(usize, usize),
}

impl From<usize> for PictureSize {
    fn from(longest_side: usize) -> Self {
        PictureSize::Longest(longest_side)
    }
}

/// A picture of a map, with the credits of the services it shows, and what was left out of it.
#[derive(Debug)]
pub struct MapPicture {
    pub drawing: Drawing,
    pub credits: Vec<String>,
    pub notes: Vec<String>,
}

impl ProjectLayer {
    /// The file it shows, if it shows one.
    pub fn file(&self) -> Option<&Path> {
        match &self.content {
            LayerContent::File { file, .. } | LayerContent::Vector { file, .. } => Some(file),
            LayerContent::Basemap(_) | LayerContent::Live { .. } => None,
        }
    }

    /// The style of its raster, if it shows one.
    pub fn style(&self) -> Option<&Style> {
        match &self.content {
            LayerContent::File { style, .. } | LayerContent::Live { style, .. } => Some(style),
            LayerContent::Basemap(_) | LayerContent::Vector { .. } => None,
        }
    }

    /// The computer other than this one that its file lies on, if it does.
    pub fn computer(&self) -> Option<String> {
        computer(self.file()?)
    }
}

impl Project {
    /// Whether a file is a project, as the ending of its name says.
    pub fn is_project(file: &Path) -> bool {
        (file.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case(PROJECT_ENDING))
    }

    /// Writes the project as a file. A failure leaves an existing one as it was, and the files of its layers are never
    /// replaced.
    pub fn save(&self, file: &Path, overwrite: bool) -> Result<()> {
        let save = || {
            if !Project::is_project(file) {
                let text = format!("its name must end in .{PROJECT_ENDING}");
                return Err(Error::new(text));
            }
            let file = std::path::absolute(file).map_err(|error| Error::new(error.to_string()))?;
            let folder = file.parent().unwrap_or(Path::new(""));
            let text = self.text(folder)?;
            let new = NewFile::create(&file, &self.near_files(&file), overwrite)?;
            File::create_new(new.path())
                .and_then(|mut file| file.write_all(text.as_bytes()))
                .map_err(|error| Error::new(error.to_string()))?;
            new.finish()
        };
        save().map_err(|error: Error| {
            error.context(format_args!("cannot save the project {}", file.display()))
        })
    }

    /// What a file of the project in this folder holds: the files in the folder are named from it.
    pub(crate) fn text(&self, folder: &Path) -> Result<String> {
        let mut text = serde_json::to_string_pretty(&self.document(folder)?)
            .map_err(|error| Error::new(error.to_string()))?;
        text.push('\n');
        Ok(text)
    }

    /// The files of the layers that the project could replace. To look at one on another computer would connect to that
    /// computer, which the user may just have refused.
    fn near_files(&self, project: &Path) -> Vec<&Path> {
        let name = |file: &Path| computer(file).map(|name| name.to_lowercase());
        let own = name(project);
        (self.files())
            .filter(|file| name(file).is_none_or(|name| Some(name) == own))
            .collect()
    }

    /// The files it names: those of its layers, the pictures of its layouts, and its file of findings.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        let pictures = (self
            .arranged
            .layouts
            .iter()
            .flat_map(|layout| &layout.items))
        .filter_map(|item| match &item.content {
            ItemContent::Picture(picture) => Some(picture.file.as_path()),
            _ => None,
        });
        (self.layers.iter().filter_map(ProjectLayer::file))
            .chain(pictures)
            .chain(self.arranged.findings.as_deref())
    }

    /// Reads a project. Its layers' files are not looked at: one that is missing is for the caller to show.
    pub fn load(file: &Path) -> Result<Project> {
        read(file).map_err(|error| {
            error.context(format_args!("cannot open the project {}", file.display()))
        })
    }

    /// The computers other than this one that the files of the layers and of the layouts' pictures lie on, and that opening
    /// them would connect to.
    /// Windows offers them the user's login when it does. Files beside the project lie where it does, and are not
    /// counted.
    pub fn other_computers(&self, project: &Path) -> Vec<String> {
        let own = computer(project).map(|name| name.to_lowercase());
        let mut names: Vec<String> = (self.files())
            .filter_map(computer)
            .filter(|name| Some(name.to_lowercase()) != own)
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup_by_key(|name| name.to_lowercase());
        names
    }

    /// Draws the shown layers over each other, with their styles, over the view or else everything. Basemaps are downloaded
    /// through `web`; tiles that cannot be are left out, and said so in the notes. A service that a user added is drawn only
    /// when it is among `own`, the services this computer knows by the same name and address: a project alone never makes
    /// the program connect to an address it names. Without a coordinate system, the map has that of its lowest raster that
    /// has one, or else of its lowest vector layer. The progress is that of the tiles: for each basemap it goes from 0 to 1.
    /// Vector files are read whole before, which stops when the progress says so. Live layers are worked out from the files of
    /// their sources as they are on the disk, also from those of hidden layers.
    pub fn draw(
        &self,
        size: impl Into<PictureSize>,
        web: &Web,
        own: &[Service],
        on_progress: OnProgress,
    ) -> Result<MapPicture> {
        let opened = self.open_shown(&[], own, on_progress)?;
        let mut notes = opened.notes.clone();
        let crs = opened.crs.clone();
        let cannot = |file: &Path, error: Error| {
            error.context(format_args!("cannot draw {}", file.display()))
        };
        let placed: Vec<Placed> = (opened.layers.iter())
            .map(|layer| match &layer.content {
                Shown::Raster(style, raster, shading) => {
                    let shade = (shading.as_ref()).map(|(heights, shade)| (&**heights, *shade));
                    Placed::Raster(raster, style, layer.opacity, shade)
                }
                Shown::Basemap(basemap) => Placed::Basemap(basemap, layer.opacity),
                Shown::Vector(style, features) => {
                    Placed::Vector(features, style, layer.opacity, &[])
                }
            })
            .collect();
        let scales: Vec<Scales> = opened.layers.iter().map(|layer| layer.scales).collect();
        let empty = opened
            .empty
            .as_ref()
            .map(|(file, missing)| (file.as_path(), *missing));
        // Without a view, the picture shows all that the layers cover: say which file covers nothing.
        let covers = |placed: &Placed| match placed {
            Placed::Raster(..) => true,
            Placed::Vector(features, ..) => features.extent().is_some(),
            Placed::Basemap(..) => false,
        };
        if let (None, Some((file, missing))) = (self.view, empty)
            && !placed.iter().any(covers)
        {
            return Err(cannot(
                file,
                Error::new(match missing {
                    0 => "it holds no points, lines or polygons",
                    _ => "the coordinate system of the map can show none of its features",
                }),
            ));
        }
        // Without one, every layer is drawn.
        let ruler = Ruler::new(crs.as_ref()).ok();
        let at = ruler.as_ref().map(|ruler| (&scales[..], ruler));
        let (mut drawn, area) = draw_placed(
            &placed,
            at,
            self.view,
            size.into(),
            Points::WINDOW,
            web,
            on_progress,
        )?;
        notes.append(&mut drawn.notes);
        let picture = &mut drawn.drawing.picture;
        // A pixel of the picture counts as a point of the window.
        let size = (picture.width as f32, picture.height as f32);
        let sketch = self.arranged.decorations.sketch(area, crs.as_ref(), size);
        sketch.print_over(picture, 1.0);
        notes.extend(sketch.notes);
        Ok(MapPicture { notes, ..drawn })
    }

    /// Draws the shown layers for a map item of a printed page, as [`Project::draw`] does but for its decorations, in a
    /// picture whose points are `pixels_per_point` pixels: lines, points, labels and contour lines are as many points wide
    /// as in the window. `frame` gives, from the place to show (the view, or else all that the layers cover) and the
    /// coordinate system of the map, the area of the whole item, and the part of it to draw with its pixels. With `with_keys`,
    /// it says what the colours of the layers stand for, with the ranges of rasters found as they are for the picture. With
    /// `pdf`, the layers are written into it instead of a picture, and the operators that lay them down are given. With
    /// `focus`, the features of one layer but one are drawn as it says.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_on_page(
        &self,
        frame: &mut dyn FnMut(Area, Option<&Crs>) -> Result<ItemFrame>,
        with_keys: bool,
        pixels_per_point: f32,
        web: &Web,
        own: &[Service],
        focus: Option<Focus>,
        pdf: Option<&mut PdfFile>,
        on_progress: OnProgress,
    ) -> Result<OnPage> {
        let opened = self.open_shown(&[], own, on_progress)?;
        let mut notes = opened.notes.clone();
        let rasters: Vec<Option<Style>> = (opened.layers.iter())
            .map(|layer| match &layer.content {
                Shown::Raster(style, ..) => {
                    let mut style = style.clone();
                    if let Some(lines) = &mut style.contours {
                        lines.scale = pixels_per_point;
                    }
                    Some(style)
                }
                _ => None,
            })
            .collect();
        let vectors: Vec<Option<VectorStyle>> = (opened.layers.iter())
            .map(|layer| match &layer.content {
                Shown::Vector(style, _) => Some(style.clone().in_pixels(pixels_per_point)),
                _ => None,
            })
            .collect();
        // Of the focused layer: the features but the one, and the one alone.
        let masks = focus.and_then(|focus| {
            let layer = (opened.layers.iter()).find(|layer| layer.place == focus.layer)?;
            let Shown::Vector(_, features) = &layer.content else {
                return None;
            };
            let count = features.features().len();
            let (mut but_one, mut alone) = (vec![false; count], vec![true; count]);
            if focus.feature < count {
                but_one[focus.feature] = true;
                alone[focus.feature] = false;
            }
            Some((but_one, alone))
        });
        // A layer may be drawn twice: its other features faded, then the one.
        let mut placed: Vec<Placed> = Vec::new();
        let mut scales: Vec<Scales> = Vec::new();
        for (layer, (raster_style, vector_style)) in
            (opened.layers.iter()).zip(rasters.iter().zip(&vectors))
        {
            macro_rules! take {
                ($one:expr) => {{
                    placed.push($one);
                    scales.push(layer.scales);
                }};
            }
            match &layer.content {
                Shown::Raster(_, raster, shading) => {
                    let Some(style) = raster_style else {
                        continue;
                    };
                    let shade = (shading.as_ref()).map(|(heights, shade)| (&**heights, *shade));
                    take!(Placed::Raster(raster, style, layer.opacity, shade));
                }
                Shown::Basemap(basemap) => take!(Placed::Basemap(basemap, layer.opacity)),
                Shown::Vector(_, features) => {
                    let Some(style) = vector_style else {
                        continue;
                    };
                    let opacity = layer.opacity;
                    match (focus, &masks) {
                        (Some(focus), Some((but_one, alone))) if layer.place == focus.layer => {
                            match focus.others {
                                Others::Styled => {
                                    take!(Placed::Vector(features, style, opacity, &[]))
                                }
                                Others::Hidden => {
                                    take!(Placed::Vector(features, style, opacity, alone))
                                }
                                Others::Faded => {
                                    take!(Placed::Vector(
                                        features,
                                        style,
                                        opacity * FADED,
                                        but_one
                                    ));
                                    take!(Placed::Vector(features, style, opacity, alone));
                                }
                            }
                        }
                        _ => take!(Placed::Vector(features, style, opacity, &[])),
                    }
                }
            }
        }
        let everything = (placed.iter())
            .filter_map(|placed| match placed {
                Placed::Raster(raster, ..) => Some(raster.extent()),
                Placed::Vector(features, ..) => features.extent(),
                Placed::Basemap(..) => None,
            })
            .reduce(|all, extent| all.with(&extent))
            .map(Area::with_a_size);
        let Some(place) = self.view.or(everything) else {
            return Err(Error::new("the project shows nothing to draw"));
        };
        let crs = opened.crs.clone();
        let item = frame(place, crs.as_ref())?;
        let keys = match with_keys {
            true => Some(shown_keys(&opened, Some(item.drawn))?),
            false => None,
        };
        let ruler = Ruler::new(crs.as_ref()).ok();
        let at = ruler.as_ref().map(|ruler| (&scales[..], ruler));
        let size = PictureSize::Exactly(item.width, item.height);
        let points = Points {
            pixels_per_point: f64::from(pixels_per_point),
            on_paper: true,
        };
        let (mut drawn, ops) = match pdf {
            None => {
                let (drawn, _) = draw_placed(
                    &placed,
                    at,
                    Some(item.drawn),
                    size,
                    points,
                    web,
                    on_progress,
                )?;
                (drawn, None)
            }
            Some(pdf) => {
                let write = |layers: &[Drawn], area, width, height| {
                    write_map(pdf, layers, area, width, height)
                };
                let (((ops, is_rough), credits, notes), _) = draw_placed_with(
                    &placed,
                    at,
                    Some(item.drawn),
                    size,
                    points,
                    web,
                    on_progress,
                    write,
                )?;
                let picture = Picture {
                    width: 0,
                    height: 0,
                    rgba: Vec::new(),
                };
                let drawn = MapPicture {
                    drawing: Drawing { picture, is_rough },
                    credits,
                    notes,
                };
                (drawn, Some(ops))
            }
        };
        notes.append(&mut drawn.notes);
        Ok(OnPage {
            picture: MapPicture { notes, ..drawn },
            ops,
            area: item.whole,
            crs,
            keys,
        })
    }

    /// What the shown layers say of their colours, from the top down, as a legend lists them: basemaps say nothing.
    pub(crate) fn keys(&self, own: &[Service], on_progress: OnProgress) -> Result<Vec<ShownKey>> {
        shown_keys(&self.open_shown(&[], own, on_progress)?, None)
    }

    /// Opens the shown layers to draw them, from the bottom up, with the coordinate system of the map, as
    /// [`Project::draw`] does, and the rasters at the places in `also`, which may be hidden.
    pub fn open_shown(
        &self,
        also: &[usize],
        own: &[Service],
        on_progress: OnProgress,
    ) -> Result<OpenedProject> {
        self.open_onto(also, own, None, on_progress)
    }

    /// The same for a picture in another coordinate system than the map has. What names none of its own lies where the map
    /// has it.
    pub(crate) fn open_onto(
        &self,
        also: &[usize],
        own: &[Service],
        onto: Option<&Crs>,
        on_progress: OnProgress,
    ) -> Result<OpenedProject> {
        let mut notes = Vec::new();
        if let Some(mistake) = self.arranged.mistake(self.layers.len()) {
            return Err(Error::new(mistake));
        }
        let hidden = self.arranged.hidden(self.layers.len());
        let layers = self.layers.iter().enumerate().rev();
        let layers: Vec<(usize, &ProjectLayer)> = layers
            .filter(|(place, layer)| layer.is_visible && !hidden[*place] && layer.opacity > 0.0)
            .collect();
        let cannot = |file: &Path, error: Error| {
            error.context(format_args!("cannot draw {}", file.display()))
        };
        let cannot_live = |layer: &ProjectLayer, error: Error| {
            error.context(format_args!("cannot draw {}", layer.name))
        };
        // Before the rasters opened from them, which have to be closed first.
        let shown_places = layers.iter().map(|(place, _)| *place);
        let shading = layers.iter().filter_map(|(_, layer)| Some(layer.shade?.0));
        let wanted: Vec<usize> = shown_places
            .chain(shading)
            .chain(also.iter().copied())
            .collect();
        let lives = self.lives(&wanted, &mut notes)?;
        let mut rasters = Vec::new();
        let mut vectors = Vec::new();
        // Each file is read once, however many layers show it, and all of them together may hold as much as one alone:
        // a project is a small file that only has to name large ones.
        // A file, how it is read if it is a table, and which of its layers.
        type ReadAs<'a> = (&'a Path, Option<&'a TableReading>, Option<&'a str>);
        let mut read: HashMap<ReadAs, Arc<Features>> = HashMap::new();
        let too_much = || {
            Error::new(format!(
                "the layers of points, lines and polygons hold too much together: more than {} MB of memory",
                MOST_MEMORY / (1024 * 1024)
            ))
        };
        let mut memory = 0;
        for (place, layer) in &layers {
            match &layer.content {
                LayerContent::File {
                    file,
                    style,
                    layer,
                    tiles,
                } => {
                    let raster = open_file(file, layer, tiles).and_then(|raster| {
                        style.check(raster.info())?;
                        Ok(raster)
                    });
                    let raster = raster.map_err(|error| cannot(file, error))?;
                    note_left_out(&raster, &mut notes);
                    rasters.push(raster);
                }
                LayerContent::Live { style, .. } => {
                    let raster = lives[place].open().and_then(|raster| {
                        style.check(raster.info())?;
                        Ok(raster)
                    });
                    rasters.push(raster.map_err(|error| cannot_live(layer, error))?);
                }
                LayerContent::Vector {
                    file,
                    assumed,
                    style,
                    table,
                    layer: named,
                } => {
                    if !style.is_possible() {
                        let wrong = match style.colours.is_possible() {
                            true => "its lines, points or fill have a size that makes no sense",
                            false => "the rule for its colours makes no sense",
                        };
                        return Err(Error::new(format!(
                            "cannot draw {}: {wrong}",
                            file.display()
                        )));
                    }
                    // Only whether to stop is passed on: the progress is that of the tiles.
                    let mut stop = |_| match on_progress(0.0) {
                        ControlFlow::Continue(()) => ControlFlow::Continue(()),
                        ControlFlow::Break(()) => ControlFlow::Break(()),
                    };
                    // The same table read in two ways is two sets of points.
                    let read_as = (file.as_path(), table.as_ref(), named.as_deref());
                    let features = match read.get(&read_as) {
                        Some(features) => features.clone(),
                        None => {
                            let features = Features::open_as(
                                file,
                                named.as_deref(),
                                table.as_ref(),
                                &mut stop,
                            )?;
                            let features = Arc::new(features);
                            memory += features.memory();
                            if memory > MOST_MEMORY {
                                return Err(too_much());
                            }
                            read.insert(read_as, features.clone());
                            features
                        }
                    };
                    // A file that names its coordinate system has no use for an assumed one.
                    let assumed = match features.info().crs {
                        Some(_) => None,
                        None => assumed.as_ref(),
                    };
                    vectors.push((features, assumed));
                }
                LayerContent::Basemap(_) => {}
            }
        }
        let of_vector = |(features, assumed): &(Arc<Features>, Option<&Crs>)| {
            features.info().crs.as_ref().or(*assumed).cloned()
        };
        let crs = (self.crs.clone())
            .or_else(|| rasters.iter().find_map(|raster| raster.info().crs.clone()))
            .or_else(|| vectors.iter().find_map(of_vector));
        let is_empty = rasters.is_empty() && vectors.is_empty();
        if onto.is_some() && crs.is_none() && !is_empty {
            return Err(Error::new(
                "the map has no coordinate system, so nobody knows where on the earth it lies",
            ));
        }
        // What is without a coordinate system is in that of the map. When it is drawn in that too, there is nothing to convert.
        let of_map = onto.and(crs.as_ref());
        let drawn_in = onto.or(crs.as_ref());
        let place_raster = |raster: Raster| PlacedRaster::assuming(raster, of_map, drawn_in);
        let mut rasters = rasters.into_iter();
        let mut vectors = vectors.into_iter();
        // Placed once too, when layers show the same file in the same way.
        let mut placed_before: Vec<(Arc<Features>, Option<&Crs>, Arc<PlacedFeatures>)> = Vec::new();
        let mut shown = Vec::new();
        let mut empty = None;
        // A raster, which may be hidden.
        let open_at = |source: usize| -> Result<PlacedRaster> {
            let heights = &self.layers[source];
            let raster = match &heights.content {
                LayerContent::File {
                    file, layer, tiles, ..
                } => open_file(file, layer, tiles).map_err(|error| cannot(file, error))?,
                _ => lives[&source]
                    .open()
                    .map_err(|error| cannot_live(heights, error))?,
            };
            place_raster(raster).map_err(|error| cannot_live(heights, error))
        };
        // The heights that shade a layer.
        let shading = |layer: &ProjectLayer| -> Result<Shading> {
            let Some((source, shade)) = layer.shade else {
                return Ok(None);
            };
            Ok(Some((open_at(source)?.into(), shade)))
        };
        for (place, layer) in layers {
            let mut show = |content: Shown| {
                shown.push(ShownLayer {
                    place,
                    opacity: layer.opacity,
                    scales: layer.scales,
                    content,
                });
            };
            match &layer.content {
                LayerContent::File { file, style, .. } => {
                    let raster = rasters.next().expect("each has been opened above");
                    let placed = place_raster(raster).map_err(|error| cannot(file, error))?;
                    let shading = shading(layer)?;
                    show(Shown::Raster(style.clone(), placed.into(), shading));
                }
                LayerContent::Live { style, .. } => {
                    let raster = rasters.next().expect("each has been opened above");
                    let placed = place_raster(raster).map_err(|error| cannot_live(layer, error))?;
                    let shading = shading(layer)?;
                    show(Shown::Raster(style.clone(), placed.into(), shading));
                }
                LayerContent::Vector { file, style, .. } => {
                    let (features, assumed) = vectors.next().expect("each has been opened above");
                    let before = placed_before.iter().find(|(other, other_assumed, _)| {
                        Arc::ptr_eq(other, &features) && *other_assumed == assumed
                    });
                    let placed = match before {
                        Some((.., placed)) => placed.clone(),
                        None => {
                            // Each further placement of a file holds its corners once more.
                            if placed_before
                                .iter()
                                .any(|(other, ..)| Arc::ptr_eq(other, &features))
                            {
                                memory += features.memory();
                            }
                            if memory > MOST_MEMORY {
                                return Err(too_much());
                            }
                            let placed =
                                PlacedFeatures::new(features.clone(), assumed.or(of_map), drawn_in)
                                    .map_err(|error| cannot(file, error))?;
                            let placed = Arc::new(placed);
                            placed_before.push((features, assumed, placed.clone()));
                            placed
                        }
                    };
                    if placed.extent().is_none() {
                        empty.get_or_insert((file.clone(), placed.missing()));
                    }
                    if placed.missing() > 0 {
                        notes.push(format!(
                            "{} features of {} are left out: the coordinate system of the map cannot show them",
                            placed.missing(),
                            file.display()
                        ));
                    }
                    show(Shown::Vector(style.clone(), placed));
                }
                LayerContent::Basemap(kept) => {
                    let known = own.iter().find(|known| known.is_same(kept));
                    let service = match (&kept.key, known) {
                        (Some(_), _) => kept,
                        (None, Some(known)) => known,
                        (None, None) => {
                            notes.push(format!(
                                "the basemap {} is left out: it is a service that a user added, and this computer \
                                 does not know it",
                                kept.name
                            ));
                            continue;
                        }
                    };
                    let crs = crs.as_ref().ok_or_else(|| {
                        Error::new(format!(
                            "cannot draw the basemap {}: the map has no coordinate system",
                            service.name
                        ))
                    })?;
                    show(Shown::Basemap(Basemap::new(service.clone(), crs)?));
                }
            }
        }
        let also = (also.iter())
            .map(|&place| Ok((place, open_at(place)?)))
            .collect::<Result<_>>()?;
        Ok(OpenedProject {
            crs,
            layers: shown,
            notes,
            empty,
            also,
            _lives: lives,
        })
    }

    /// Works out the live layers at these places, after those that they are worked out from, each once.
    fn lives(&self, wanted: &[usize], notes: &mut Vec<String>) -> Result<HashMap<usize, Live>> {
        if let Some((place, mistake)) = mistake(&self.layers) {
            return Err(Error::new(format!("layer {} {mistake}", place + 1)));
        }
        let mut needed: Vec<usize> = Vec::new();
        let mut next = wanted.to_vec();
        while let Some(place) = next.pop() {
            if let LayerContent::Live { sources, .. } = &self.layers[place].content
                && !needed.contains(&place)
            {
                needed.push(place);
                next.extend(sources.iter().map(|(_, source)| *source));
            }
        }
        // Each lies more steps from the files than those it is worked out from.
        let steps = steps(&self.layers);
        needed.sort_by_key(|&place| steps[place]);
        let mut made: HashMap<usize, Live> = HashMap::new();
        for place in needed {
            let layer = &self.layers[place];
            let LayerContent::Live {
                recipe, sources, ..
            } = &layer.content
            else {
                continue;
            };
            let mut rasters = Vec::new();
            for (_, source) in sources {
                let raster = match &self.layers[*source].content {
                    LayerContent::File {
                        file, layer, tiles, ..
                    } => open_file(file, layer, tiles).map_err(|error| {
                        error.context(format_args!("cannot open {}", file.display()))
                    })?,
                    _ => made[source].open()?,
                };
                note_left_out(&raster, notes);
                rasters.push(raster);
            }
            let named: Vec<Named> = (sources.iter().zip(&rasters))
                .map(|((name, _), raster)| Named { name, raster })
                .collect();
            let live = Live::new(recipe, &named)
                .map_err(|error| error.context(format_args!("cannot work out {}", layer.name)))?;
            made.insert(place, live);
        }
        Ok(made)
    }

    fn document(&self, folder: &Path) -> Result<ProjectFile> {
        // What could not be opened again.
        if self.layers.len() > MOST_LAYERS {
            return Err(Error::new(format!("it has more than {MOST_LAYERS} layers")));
        }
        if let Some((place, mistake)) = mistake(&self.layers) {
            return Err(Error::new(format!("layer {} {mistake}", place + 1)));
        }
        if let Some(mistake) = self.arranged.mistake(self.layers.len()) {
            return Err(Error::new(mistake));
        }
        if let Some(mistake) = self.arranged.theme_mistake(&self.layers) {
            return Err(Error::new(mistake));
        }
        if let Some(mistake) = self.arranged.bookmark_mistake() {
            return Err(Error::new(mistake));
        }
        if let Some(mistake) = self.arranged.decorations.mistake() {
            return Err(Error::new(mistake));
        }
        if let Some(mistake) = self.arranged.layout_mistake(self.layers.len()) {
            return Err(Error::new(mistake));
        }
        if let Some(view) = self.view
            && !([view.west, view.south, view.east, view.north].iter()).all(|it| it.is_finite())
        {
            return Err(Error::new("its view has no end"));
        }
        let is_impossible = |layer: &ProjectLayer| {
            let is_look_possible = match &layer.content {
                LayerContent::Vector { style, .. } => style.is_possible(),
                _ => true,
            };
            !((0.0..=1.0).contains(&layer.opacity) && is_look_possible)
        };
        if let Some(place) = self.layers.iter().position(is_impossible) {
            return Err(Error::new(format!(
                "layer {} has an opacity, a width or a size that makes no sense",
                place + 1
            )));
        }
        let is_too_long = |layer: &ProjectLayer| layer.name.chars().count() > LONGEST_NAME;
        if let Some(place) = self.layers.iter().position(is_too_long) {
            return Err(Error::new(format!(
                "layer {} has too long a name",
                place + 1
            )));
        }
        let layers = self.layers.iter().map(|layer| {
            let mut entry = LayerEntry {
                file: None,
                name: layer.name.clone(),
                shown: layer.is_visible,
                opacity: layer.opacity,
                style: None,
                layer: None,
                tiles: None,
                basemap: None,
                vector: None,
                live: None,
                shade: layer.shade.as_ref().map(ShadeEntry::of),
                scales: (!layer.scales.is_open()).then_some(ScalesEntry {
                    closest: layer.scales.closest,
                    farthest: layer.scales.farthest,
                }),
                heights_from: layer.heights_from.map(HeightsFrom::word),
            };
            let name = |file: &Path| match relative(file, folder) {
                Some(name) => Ok(name),
                None => (file.to_str())
                    .map(str::to_owned)
                    .ok_or_else(|| Error::new(format!("the name {} is not text", file.display()))),
            };
            match &layer.content {
                LayerContent::File {
                    file,
                    style,
                    layer,
                    tiles,
                } => {
                    let in_folder = |tile: &PathBuf| {
                        relative(tile, file)
                            .filter(|name| name != ".")
                            .ok_or_else(|| {
                                let (tile, folder) = (tile.display(), file.display());
                                Error::new(format!(
                                    "the tile {tile} does not lie in the folder {folder}"
                                ))
                            })
                    };
                    let tiles = tiles
                        .as_ref()
                        .map(|tiles| tiles.iter().map(in_folder).collect());
                    entry.tiles = tiles.transpose()?;
                    entry.file = Some(name(file)?);
                    entry.style = Some(Document::of(style));
                    entry.layer = layer.clone();
                }
                LayerContent::Vector {
                    file,
                    style,
                    assumed,
                    table,
                    layer,
                } => {
                    entry.file = Some(name(file)?);
                    let look = LookDocument::of(style);
                    entry.vector = Some(VectorEntry {
                        colour: look.colour,
                        line_width: look.line_width,
                        point_size: look.point_size,
                        fill: look.fill,
                        shape: look.shape,
                        colour_by: look.colour_by,
                        label: look.label,
                        in_3d: look.in_3d,
                        // One that cannot be written down whole is left out, as that of the map is.
                        crs: assumed.as_ref().and_then(System::of),
                        table: table.as_ref().map(TableEntry::of),
                        layer: layer.clone(),
                    });
                }
                LayerContent::Basemap(service) => entry.basemap = Some(BasemapEntry::of(service)),
                LayerContent::Live {
                    recipe,
                    sources,
                    style,
                } => {
                    entry.style = Some(Document::of(style));
                    entry.live = Some(LiveEntry::of(recipe, sources));
                }
            }
            Ok(entry)
        });
        let has = |is_one: fn(&LayerContent) -> bool| {
            self.layers.iter().any(|layer| is_one(&layer.content))
        };
        let scene = self.scene.as_ref().map(SceneEntry::of);
        let views = self.views.second.as_ref().map(|second| ViewsEntry {
            split: second.split,
            share: second.share,
            follows: second.follows,
            other: OtherViewEntry {
                view: second.view.map(View::of),
                scene: second.scene.as_ref().map(SceneEntry::of),
                theme: second.theme.clone(),
            },
        });
        Ok(ProjectFile {
            // Where the 3D view draws features is said in the version that has the 3D view.
            geotiffy_project: if self.arranged.findings.is_some() {
                VERSION
            } else if self.arranged.ground.is_some() {
                VERSION_WITHOUT_FINDINGS
            } else if has(|content| match content {
                LayerContent::File { file, tiles, .. } => tiles.is_some() || file.is_dir(),
                _ => false,
            }) {
                VERSION_WITHOUT_GROUND
            } else if self.layers.iter().any(|layer| layer.heights_from.is_some()) {
                VERSION_WITHOUT_TILES
            } else if !self.arranged.layouts.is_empty() {
                VERSION_WITHOUT_SAID_HEIGHTS
            } else if !self.arranged.decorations.is_empty() {
                VERSION_WITHOUT_LAYOUTS
            } else if self.layers.iter().any(|layer| !layer.scales.is_open())
                || !self.arranged.groups.is_empty()
                || !self.arranged.themes.is_empty()
                || !self.arranged.bookmarks.is_empty()
                || self.views != ProjectViews::default()
            {
                VERSION_WITHOUT_DECORATIONS
            } else if self.layers.iter().any(|layer| {
                match &layer.content {
                    LayerContent::Live { recipe: Recipe::Terrain { terrain, over, .. }, .. } => {
                        over.is_some() || !terrain.can_be_drawn_by_version_5()
                    }
                    LayerContent::Live { recipe: Recipe::Around { .. }, .. } => true,
                    _ => false,
                }
            }) {
                VERSION_WITHOUT_ARRANGING
            } else if scene.is_some()
                || self.layers.iter().any(|layer| {
                    matches!(&layer.content, LayerContent::Vector { style, .. } if style.in_3d != In3d::AtHeights)
                }) {
                VERSION_WITHOUT_FITS
            } else if has(|content| matches!(content, LayerContent::Live { .. }))
                || self.layers.iter().any(|layer| layer.shade.is_some())
            {
                VERSION_WITHOUT_SCENE
            } else if has(|content| matches!(content, LayerContent::Vector { .. })) {
                VERSION_WITHOUT_LIVE
            } else if has(|content| matches!(content, LayerContent::Basemap(_))) {
                VERSION_WITHOUT_VECTORS
            } else {
                VERSION_WITHOUT_BASEMAPS
            },
            // A system that cannot be written down whole is left out: the first layer sets it again.
            crs: self.crs.as_ref().and_then(System::of),
            view: self.view.map(View::of),
            layers: {
                let layers: Vec<LayerEntry> = layers.collect::<Result<_>>()?;
                let layers = (layers.into_iter())
                    .map(|entry| serde_json::to_value(entry).map_err(|error| Error::new(error.to_string())))
                    .collect::<Result<_>>()?;
                self.arranged.nested(layers)?
            },
            scene,
            themes: self.arranged.themes.iter().map(ThemeEntry::of).collect(),
            theme: self.views.theme.clone(),
            views,
            bookmarks: (self.arranged.bookmarks.iter())
                .map(|bookmark| BookmarkEntry {
                    name: bookmark.name.clone(),
                    view: View::of(bookmark.area),
                    crs: bookmark.crs.as_ref().and_then(System::of),
                    camera: bookmark.camera.as_ref().map(CameraEntry::of),
                })
                .collect(),
            ground: self.arranged.ground.map(|place| place + 1),
            findings: (self.arranged.findings.as_ref())
                .map(|file| match relative(file, folder) {
                    Some(name) => Ok(name),
                    None => (file.to_str()).map(str::to_owned).ok_or_else(|| {
                        Error::new(format!("the name {} is not text", file.display()))
                    }),
                })
                .transpose()?,
            decorations: (!self.arranged.decorations.is_empty())
                .then(|| self.arranged.decorations.clone()),
            layouts: (self.arranged.layouts.iter())
                .map(|layout| {
                    // Layers count from the top, from 1, as everywhere in the file.
                    let mut layout = layout.clone().with_layers(|place| Some(place + 1));
                    for item in &mut layout.items {
                        if let ItemContent::Picture(picture) = &mut item.content {
                            let name = match relative(&picture.file, folder) {
                                Some(name) => name,
                                None => (picture.file.to_str()).map(str::to_owned).ok_or_else(|| {
                                    Error::new(format!("the name {} is not text", picture.file.display()))
                                })?,
                            };
                            picture.file = PathBuf::from(name);
                        }
                    }
                    Ok(layout)
                })
                .collect::<Result<_>>()?,
        })
    }

    /// Adds a layer under all the others, in no group.
    pub fn add_below(&mut self, layer: ProjectLayer) {
        if !self.arranged.rows.is_empty() {
            self.arranged.rows.push(ProjectRow {
                is_group: false,
                place: self.layers.len(),
                depth: 0,
            });
        }
        self.layers.push(layer);
    }

    /// The project with its view at one of its bookmarks, seen from above. A map without a coordinate system takes that of the
    /// bookmark.
    pub fn at_bookmark(&self, name: &str) -> Result<Project> {
        let Some(bookmark) =
            (self.arranged.bookmarks.iter()).find(|bookmark| bookmark.name == name)
        else {
            let names: Vec<&str> = (self.arranged.bookmarks.iter())
                .map(|bookmark| bookmark.name.as_str())
                .collect();
            let known = match &names[..] {
                [] => "it has none".to_owned(),
                names => format!("it has {}", names.join(", ")),
            };
            return Err(Error::new(format!(
                "the project has no bookmark called {name}: {known}"
            )));
        };
        let mut project = self.clone();
        if project.crs.is_none() {
            project.crs.clone_from(&bookmark.crs);
        }
        project.view = Some(bookmark.area_in(project.crs.as_ref())?);
        Ok(project)
    }

    /// The project as one of its map themes shows it: which layers and groups are shown, with which opacities and styles. A
    /// layer that the theme does not name, added after it, is hidden.
    pub fn with_theme(&self, name: &str) -> Result<Project> {
        if let Some(mistake) = self.arranged.theme_mistake(&self.layers) {
            return Err(Error::new(mistake));
        }
        let Some(theme) = self.arranged.themes.iter().find(|theme| theme.name == name) else {
            let names: Vec<&str> = (self.arranged.themes.iter())
                .map(|theme| theme.name.as_str())
                .collect();
            let known = match &names[..] {
                [] => "it has none".to_owned(),
                names => format!("it has {}", names.join(", ")),
            };
            return Err(Error::new(format!(
                "the project has no map theme called {name}: {known}"
            )));
        };
        let mut project = self.clone();
        for (place, layer) in project.layers.iter_mut().enumerate() {
            let Some(kept) = theme.layers.iter().find(|kept| kept.layer == place) else {
                layer.is_visible = false;
                continue;
            };
            layer.is_visible = kept.is_visible;
            layer.opacity = kept.opacity;
            match (&mut layer.content, &kept.style) {
                (
                    LayerContent::File { style, .. } | LayerContent::Live { style, .. },
                    Some(Styled::Raster(kept)),
                ) => style.clone_from(kept),
                (LayerContent::Vector { style, .. }, Some(Styled::Vector(kept))) => {
                    style.clone_from(kept);
                }
                _ => {}
            }
        }
        for (group, is_visible) in &theme.groups {
            if let Some(group) = project.arranged.groups.get_mut(*group) {
                group.is_visible = *is_visible;
            }
        }
        Ok(project)
    }

    /// The project as a picture draws it, with its 3D view when it is seen in 3D. Without a `view`, as it is from above; with
    /// one, 1 or 2, as that view of the window was kept, from above or in 3D, with its map theme. A `theme` takes the place
    /// of that of the view. At a `bookmark`, the place it keeps from above, or its camera when it was kept in 3D, over the
    /// heights of the view's 3D view, or else of the ground of the project or its top raster layer.
    pub fn as_drawn(
        &self,
        view: Option<usize>,
        theme: Option<&str>,
        bookmark: Option<&str>,
    ) -> Result<(Project, Option<ProjectScene>)> {
        let mut project = self.clone();
        let (scene, kept_theme) = match view {
            None => (None, None),
            Some(1) => (self.scene, self.views.theme.clone()),
            Some(2) => {
                let Some(second) = &self.views.second else {
                    return Err(Error::new("the project has one view, and no view 2"));
                };
                project.view = second.view;
                (second.scene, second.theme.clone())
            }
            Some(view) => {
                return Err(Error::new(format!(
                    "a project has views 1 and 2, and no view {view}"
                )));
            }
        };
        if let Some(theme) = theme.or(kept_theme.as_deref()) {
            project = project.with_theme(theme)?;
        }
        let Some(name) = bookmark else {
            return Ok((project, scene));
        };
        let at = project.at_bookmark(name)?;
        let kept = (self.arranged.bookmarks.iter()).find(|bookmark| bookmark.name == name);
        let camera = match kept {
            Some(kept) => kept.camera_in(at.crs.as_ref())?,
            None => None,
        };
        let Some(camera) = camera else {
            return Ok((at, None));
        };
        let scene = match scene {
            Some(scene) => ProjectScene { camera, ..scene },
            None => {
                let top = || at.layers.iter().position(gives_heights);
                let Some(heights) = at.arranged.ground.or_else(top) else {
                    return Err(Error::new(format!(
                        "the bookmark {name} was kept in 3D, and the project has no raster layer for its heights"
                    )));
                };
                ProjectScene {
                    heights,
                    camera,
                    exaggeration: 1.0,
                    is_lit: true,
                }
            }
        };
        Ok((at, Some(scene)))
    }
}

impl PlacedRaster {
    /// Draws a part of a map with a basemap under this raster, whose tiles are downloaded as by [`Project::draw`]. `map` is
    /// what the raster was placed on.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_over(
        &self,
        service: &Service,
        map: Option<&Crs>,
        style: &Style,
        area: Area,
        (width, height): (usize, usize),
        web: &Web,
        on_progress: OnProgress,
    ) -> Result<MapPicture> {
        let info = self.raster().info();
        let own = info.crs.as_ref().ok_or_else(|| {
            Error::new(format!(
                "cannot draw a basemap under {}: it has no coordinate system",
                info.path.display()
            ))
        })?;
        let basemap = Basemap::new(service.clone(), map.unwrap_or(own))?;
        let layers = [
            Placed::Basemap(&basemap, 1.0),
            Placed::Raster(self, style, 1.0, None),
        ];
        let (picture, _) = draw_placed(
            &layers,
            None,
            Some(area),
            PictureSize::Exactly(width, height),
            Points::WINDOW,
            web,
            on_progress,
        )?;
        Ok(picture)
    }
}

/// Heights whose light falls on a raster.
pub type Shading = Option<(Box<PlacedRaster>, Shade)>;

/// What a shown layer of a project is, opened to be drawn.
pub enum Shown {
    /// With the heights that shade it.
    Raster(Style, Box<PlacedRaster>, Shading),
    Basemap(Basemap),
    Vector(VectorStyle, Arc<PlacedFeatures>),
}

/// A shown layer of a project, opened to be drawn.
pub struct ShownLayer {
    /// In the list of layers, counted from 0.
    pub place: usize,
    /// From 0 to 1.
    pub opacity: f32,
    pub scales: Scales,
    pub content: Shown,
}

/// The shown layers of a project, opened to be drawn.
pub struct OpenedProject {
    /// That of the map.
    pub crs: Option<Crs>,
    /// From the bottom up.
    pub layers: Vec<ShownLayer>,
    /// What could not be drawn.
    pub notes: Vec<String>,
    /// A vector file that shows nothing, and how many of its features the coordinate system of the map cannot show.
    pub empty: Option<(PathBuf, usize)>,
    /// The rasters that were asked for besides, by their places.
    pub also: HashMap<usize, PlacedRaster>,
    /// Goes after the rasters opened from them.
    _lives: HashMap<usize, Live>,
}

/// How much of a layer's opacity the other features of an atlas page keep when they are faded.
pub(crate) const FADED: f32 = 0.3;

/// The feature of an atlas page in its layer, and how the other features of the layer are drawn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Focus {
    /// The layer, by its place in the list counted from 0.
    pub layer: usize,
    /// Counted from 0, as in the file.
    pub feature: usize,
    pub others: Others,
}

/// Where a map item of a page lies on the map: the area of the whole item, and the part of it to draw, in so many pixels.
pub(crate) struct ItemFrame {
    pub whole: Area,
    pub drawn: Area,
    pub width: usize,
    pub height: usize,
}

/// A map item of a page, drawn: its picture, the area of the whole item, the coordinate system of the map, and what its
/// layers say of their colours.
pub(crate) struct OnPage {
    /// Empty when it was written into a PDF.
    pub picture: MapPicture,
    /// That lay it down in a PDF, in its pixels from the top left.
    pub ops: Option<Ops>,
    pub area: Area,
    pub crs: Option<Crs>,
    /// When they were asked for.
    pub keys: Option<Vec<ShownKey>>,
}

/// What a shown layer says of its colours, with its place in the list.
pub(crate) struct ShownKey {
    pub place: usize,
    pub key: Option<LegendKey>,
    /// For a vector layer: how its swatches look, what its colours are by, and how much its fill covers.
    pub vector: Option<(VectorKey, f32)>,
}

/// With the ranges of rasters as a map of `area` finds them, or those of the whole files, as a map in 3D does.
fn shown_keys(opened: &OpenedProject, area: Option<Area>) -> Result<Vec<ShownKey>> {
    let layers = opened.layers.iter().rev();
    let keys = layers.filter_map(|layer| match &layer.content {
        Shown::Raster(style, raster, _) => {
            let found = match area {
                Some(area) => raster.find_ranges(style, area),
                None => raster.raster().find_ranges(style),
            };
            Some(found.map(|style| ShownKey {
                place: layer.place,
                key: raster_key(raster.raster().info(), &style),
                vector: None,
            }))
        }
        Shown::Vector(style, features) => {
            let info = features.features().info();
            let key = vector_key(style, [info.points, info.lines, info.polygons]);
            Some(Ok(ShownKey {
                place: layer.place,
                key: Some(key.key.clone()),
                vector: Some((key, style.fill)),
            }))
        }
        Shown::Basemap(_) => None,
    });
    keys.collect()
}

/// How many pixels of a picture a point is, and whether it is a point of paper, 72 to an inch, or of a window, 96.
#[derive(Clone, Copy)]
struct Points {
    pixels_per_point: f64,
    on_paper: bool,
}

impl Points {
    const WINDOW: Points = Points {
        pixels_per_point: 1.0,
        on_paper: false,
    };
}

/// A layer of a picture, with its opacity.
#[derive(Clone)]
enum Placed<'a> {
    /// With the heights that shade it.
    Raster(
        &'a PlacedRaster,
        &'a Style,
        f32,
        Option<(&'a PlacedRaster, Shade)>,
    ),
    Basemap(&'a Basemap, f32),
    /// Without the features that the last says yes to, by their number.
    Vector(&'a PlacedFeatures, &'a VectorStyle, f32, &'a [bool]),
}

/// Draws layers over each other, the first one at the bottom, over an area or else all that the rasters and features cover.
/// With the scales of each layer, and what measures the scale of the picture, a layer is drawn only at its scales; the
/// area it covers counts all the same. `points` says how many pixels of the picture a point is, and what a point is: what
/// measures the scale, and how fine the tiles of basemaps are.
fn draw_placed(
    layers: &[Placed],
    scales: Option<(&[Scales], &Ruler)>,
    area: Option<Area>,
    size: PictureSize,
    points: Points,
    web: &Web,
    on_progress: OnProgress,
) -> Result<(MapPicture, Area)> {
    let ((drawing, credits, notes), area) = draw_placed_with(
        layers,
        scales,
        area,
        size,
        points,
        web,
        on_progress,
        draw_map,
    )?;
    let picture = MapPicture {
        drawing,
        credits,
        notes,
    };
    Ok((picture, area))
}

/// What was drawn, with the credits of the basemaps it shows and what could not be drawn.
type Credited<T> = (T, Vec<String>, Vec<String>);

/// Gets the layers ready to be drawn, as [`draw_placed`] does, and draws them with `draw`, which takes them from the
/// bottom up with the area and the width and height in pixels. It gives what `draw` gives, with the credits of the
/// basemaps and what could not be drawn, and the area.
#[allow(clippy::too_many_arguments)]
fn draw_placed_with<T>(
    layers: &[Placed],
    scales: Option<(&[Scales], &Ruler)>,
    area: Option<Area>,
    size: PictureSize,
    points: Points,
    web: &Web,
    on_progress: OnProgress,
    draw: impl FnOnce(&[Drawn], Area, usize, usize) -> Result<T>,
) -> Result<(Credited<T>, Area)> {
    let pixels_per_point = points.pixels_per_point;
    let rasters = || {
        layers.iter().filter_map(|layer| match layer {
            Placed::Raster(raster, ..) => Some(*raster),
            Placed::Basemap(..) | Placed::Vector(..) => None,
        })
    };
    let of_features = || {
        layers.iter().filter_map(|layer| match layer {
            Placed::Vector(features, ..) => features.extent(),
            _ => None,
        })
    };
    let everything = rasters()
        .map(|raster| raster.extent())
        .chain(of_features())
        .reduce(|all, extent| all.with(&extent))
        .map(Area::with_a_size);
    // Lines and points reach beyond their corners by half their width: a picture of everything has room for them, and
    // for their soft edge. A look without lines and points needs none.
    let reach = layers.iter().filter_map(|layer| match layer {
        Placed::Vector(features, style, ..) if features.extent().is_some() => {
            let reach = style.reach();
            Some(if reach > 0.0 { reach + 1.0 } else { 0.0 })
        }
        _ => None,
    });
    let reach = reach.reduce(f64::max).unwrap_or(0.0);
    let sides = match size {
        PictureSize::Exactly(width, height) => width.min(height),
        PictureSize::Longest(longest_side) => longest_side,
    } as f64;
    let everything = everything.map(|all| {
        let inside = sides - 2.0 * reach;
        let Some(features) = of_features().reduce(|all, extent| all.with(&extent)) else {
            return all;
        };
        if reach == 0.0 || inside < sides / 2.0 {
            return all;
        }
        // Only where the features are: rasters that reach farther keep the picture as it is.
        let margin = all.width().max(all.height()) / inside * reach;
        all.with(&Area {
            west: features.west - margin,
            south: features.south - margin,
            east: features.east + margin,
            north: features.north + margin,
        })
    });
    let Some(area) = area.or(everything) else {
        return Err(Error::new("the project shows nothing to draw"));
    };
    let (width, height) = match size {
        PictureSize::Exactly(width, height) => (width, height),
        PictureSize::Longest(longest_side) => {
            // Without a raster, nothing is too fine.
            let finest = rasters()
                .map(PlacedRaster::pixel_size)
                .reduce(f64::min)
                .unwrap_or(0.0);
            let longest = area.width().max(area.height());
            let pixel = (longest / longest_side.max(1) as f64).max(finest);
            let side =
                |length: f64| ((length / pixel).round() as usize).clamp(1, longest_side.max(1));
            (side(area.width()), side(area.height()))
        }
    };
    let layers: Vec<Placed> = match scales {
        None => layers.to_vec(),
        Some((scales, ruler)) => {
            let middle = (
                (area.west + area.east) / 2.0,
                (area.south + area.north) / 2.0,
            );
            let across = width.max(1) as f64 / pixels_per_point;
            let scale = ruler.scale(middle, area.width() / across);
            let scale = scale.map(|scale| match points.on_paper {
                true => scale * PAPER_POINTS_PER_METRE / POINTS_PER_METRE,
                false => scale,
            });
            (layers.iter().zip(scales))
                .filter(|(_, scales)| scales.contains(scale))
                .map(|(layer, _)| layer.clone())
                .collect()
        }
    };

    let (mut credits, mut notes): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let found = layers
        .iter()
        .map(|layer| match layer {
            Placed::Raster(raster, style, ..) => Ok((Some(raster.find_ranges(style, area)?), None)),
            Placed::Vector(..) => Ok((None, None)),
            Placed::Basemap(basemap, _) => {
                let service = basemap.service();
                // A pixel of a tile for a point.
                let in_points =
                    |pixels: usize| ((pixels as f64 / pixels_per_point).round() as usize).max(1);
                let (across, down) = (in_points(width), in_points(height));
                let Some(level) = basemap.level(area, across, down) else {
                    return Ok((None, None));
                };
                let needed = basemap.needed(area, across, down, level);
                let (tiles, errors) = web.tiles(service, &needed, on_progress)?;
                let is_new = !service.credit.is_empty() && !credits.contains(&service.credit);
                if is_new && !tiles.is_empty() {
                    credits.push(service.credit.clone());
                }
                if let Some(first) = errors.first() {
                    notes.push(format!(
                        "{} of the {} tiles of {} are missing: {first}",
                        errors.len(),
                        needed.len(),
                        service.name
                    ));
                }
                Ok((None, Some((level, tiles))))
            }
        })
        .collect::<Result<Vec<(Option<Style>, Option<(u8, Tiles)>)>>>()?;
    let drawn: Vec<Drawn> = (layers.iter().zip(&found))
        .filter_map(|(layer, (style, tiles))| match (layer, style, tiles) {
            (&Placed::Raster(raster, _, opacity, shade), Some(style), _) => Some(Drawn::Raster {
                raster,
                style,
                opacity,
                shade,
            }),
            (&Placed::Basemap(basemap, opacity), _, Some((level, tiles))) => Some(Drawn::Basemap {
                basemap,
                level: *level,
                tiles,
                opacity,
            }),
            (&Placed::Vector(features, style, opacity, left_out), ..) => Some(Drawn::Vector {
                features,
                style,
                opacity,
                left_out,
            }),
            _ => None,
        })
        .collect();
    let drawn = draw(&drawn, area, width, height)?;
    Ok(((drawn, credits, notes), area))
}

fn read(file: &Path) -> Result<Project> {
    let cannot = |error: std::io::Error| Error::new(error.to_string());
    let about = fs::metadata(file).map_err(cannot)?;
    if !about.is_file() {
        return Err(Error::new("it is not a file"));
    }
    let mut text = Vec::new();
    // One byte more than allowed, since the file can grow after it has been looked at.
    let reader = File::open(file).map_err(cannot)?;
    (reader.take(MOST_BYTES + 1).read_to_end(&mut text)).map_err(cannot)?;
    if text.len() as u64 > MOST_BYTES {
        return Err(Error::new("it is too large for a project"));
    }
    let file = std::path::absolute(file).map_err(cannot)?;
    parse(&text, file.parent().unwrap_or(Path::new("")))
}

fn parse(text: &[u8], folder: &Path) -> Result<Project> {
    let damaged = |error: serde_json::Error| {
        Error::new(format!("it is damaged: {}", printable(&error.to_string())))
    };
    let header: Header = serde_json::from_slice(text).map_err(damaged)?;
    match header.geotiffy_project {
        None => return Err(Error::new("it is not a project made by Geotiffy")),
        Some(version) if version > VERSION => {
            return Err(Error::new("it was made by a later version of Geotiffy"));
        }
        Some(_) => {}
    }
    let document: ProjectFile = serde_json::from_slice(text).map_err(damaged)?;
    let nonsense = || Error::new("it is damaged: some of its numbers make no sense");
    let mut entries = Vec::new();
    let mut arranged = Arranged::default();
    unnest(document.layers, 0, &mut entries, &mut arranged).map_err(damaged)?;
    if entries.len() > MOST_LAYERS {
        return Err(Error::new(format!("it has more than {MOST_LAYERS} layers")));
    }
    if arranged.groups.is_empty() {
        arranged.rows.clear();
    }
    if let Some(mistake) = arranged.mistake(entries.len()) {
        return Err(Error::new(mistake));
    }
    let crs = document.crs.map(System::crs).transpose()?;
    let view = document.view.map(View::area).transpose()?;
    let layers = entries
        .into_iter()
        .enumerate()
        .map(|(place, entry)| {
            let wrong = |what: &str| Error::new(format!("layer {} {what}", place + 1));
            if !(0.0..=1.0).contains(&entry.opacity) {
                return Err(nonsense());
            }
            if entry.name.chars().count() > LONGEST_NAME {
                return Err(wrong("has too long a name"));
            }
            let shade = match entry.shade {
                Some(shade) => Some(shade.shade().ok_or_else(|| {
                    wrong("is shaded by a layer that is not a raster of the project")
                })?),
                None => None,
            };
            let named = entry.layer;
            if named.is_some() && (entry.style.is_none() || entry.live.is_some()) {
                return Err(wrong(
                    "names a raster of its file, but has no style of a raster, or no file",
                ));
            }
            let tiles = entry.tiles;
            if tiles.is_some() && (entry.style.is_none() || entry.live.is_some() || named.is_some()) {
                return Err(wrong("names tiles, but is no raster made of them"));
            }
            let content = match (entry.file, entry.style, entry.basemap, entry.vector, entry.live) {
                (Some(file), None, None, Some(vector), None) => {
                    let look = LookDocument {
                        colour: vector.colour,
                        line_width: vector.line_width,
                        point_size: vector.point_size,
                        fill: vector.fill,
                        shape: vector.shape,
                        colour_by: vector.colour_by,
                        label: vector.label,
                        in_3d: vector.in_3d,
                    };
                    let style = look.style().map_err(wrong)?;
                    if !style.is_possible() {
                        return Err(nonsense());
                    }
                    let file = resolve(&file, folder)
                        .ok_or_else(|| wrong("names its file in a way that is not allowed"))?;
                    // The window, the commands and Python know such a file by its name, and so does a project.
                    if !Features::is_vector_file(&file) {
                        return Err(wrong(
                            "has the look of points, lines and polygons, but its file is not named as one of those",
                        ));
                    }
                    if vector.table.is_some() && !PointTable::is_named_so(&file) {
                        return Err(wrong(
                            "says how to read a table, but its file is not named as a table of text",
                        ));
                    }
                    if vector.layer.is_some() && PointTable::is_named_so(&file) {
                        return Err(wrong(
                            "names a layer of its file, but a table of text has no layers",
                        ));
                    }
                    let table = vector.table.map(TableEntry::reading).transpose();
                    LayerContent::Vector {
                        file,
                        style,
                        assumed: vector.crs.map(System::crs).transpose()?,
                        table: table.map_err(wrong)?,
                        layer: vector.layer,
                    }
                }
                (Some(file), Some(style), None, None, None) => {
                    if !style.is_known() {
                        return Err(wrong("has a style made by a later version of Geotiffy"));
                    }
                    let file = resolve(&file, folder)
                        .ok_or_else(|| wrong("names its file in a way that is not allowed"))?;
                    // Only what lies in that folder: another way out of it than its own name would go unnoticed. A `..`
                    // between backslashes, which only Windows takes for one, is still in the name here.
                    let lies_in_folder = |tile: &PathBuf| {
                        relative(tile, &file).is_some_and(|name| name != ".")
                    };
                    let tile = |name: String| {
                        resolve(&name, &file)
                            .filter(lies_in_folder)
                            .ok_or_else(|| wrong("names a tile that does not lie in its folder"))
                    };
                    let tiles = tiles.map(|tiles| tiles.into_iter().map(tile).collect::<Result<Vec<_>>>());
                    LayerContent::File {
                        layer: named,
                        style: style
                            .style()
                            .ok_or_else(|| wrong("has a style that is damaged"))?,
                        tiles: tiles.transpose()?,
                        file,
                    }
                }
                (None, None, Some(basemap), None, None) => {
                    LayerContent::Basemap(basemap.service().map_err(|error| {
                        wrong(&format!("shows a basemap that cannot be used: {error}"))
                    })?)
                }
                (None, Some(style), None, None, Some(live)) => {
                    if !style.is_known() {
                        return Err(wrong("has a style made by a later version of Geotiffy"));
                    }
                    let (recipe, sources) = live.live().map_err(|mistake| wrong(&mistake))?;
                    LayerContent::Live {
                        recipe,
                        sources,
                        style: style
                            .style()
                            .ok_or_else(|| wrong("has a style that is damaged"))?,
                    }
                }
                _ => return Err(wrong("is neither a raster with its style, nor a vector file with its look, nor a basemap, nor a live layer")),
            };
            let heights_from = match &entry.heights_from {
                Some(word) => Some(HeightsFrom::of_word(word).ok_or_else(|| {
                    wrong("counts its heights from something that this version of Geotiffy does not know")
                })?),
                None => None,
            };
            Ok(ProjectLayer {
                heights_from,
                shade,
                name: printable(&entry.name),
                is_visible: entry.shown,
                opacity: entry.opacity,
                content,
                scales: entry.scales.map_or_else(Scales::default, |scales| Scales {
                    closest: scales.closest,
                    farthest: scales.farthest,
                }),
            })
        });
    let layers: Vec<ProjectLayer> = layers.collect::<Result<_>>()?;
    if let Some((place, mistake)) = mistake(&layers) {
        return Err(Error::new(format!("layer {} {mistake}", place + 1)));
    }
    if let Some(ground) = document.ground {
        // A layer 0 becomes one that no project has.
        let place = ground.checked_sub(1).unwrap_or(usize::MAX);
        if !layers.get(place).is_some_and(gives_heights) {
            return Err(Error::new(
                "its ground is a layer that is not a raster of the project",
            ));
        }
        arranged.ground = Some(place);
    }
    if let Some(name) = &document.findings {
        let file = resolve(name, folder)
            .ok_or_else(|| Error::new("its file of findings cannot be named"))?;
        arranged.findings = Some(file);
    }
    let scene = document
        .scene
        .map(|entry| entry.scene(&layers))
        .transpose()?;
    if document.themes.len() > MOST_THEMES {
        return Err(Error::new(format!(
            "it has more than {MOST_THEMES} map themes"
        )));
    }
    arranged.themes = (document.themes.into_iter().enumerate())
        .map(|(place, entry)| entry.theme(place))
        .collect::<Result<_>>()?;
    if let Some(mistake) = arranged.theme_mistake(&layers) {
        return Err(Error::new(mistake));
    }
    let views = views_of(document.theme, document.views, &layers, &arranged)?;
    if document.bookmarks.len() > MOST_BOOKMARKS {
        return Err(Error::new(format!(
            "it has more than {MOST_BOOKMARKS} bookmarks"
        )));
    }
    arranged.bookmarks = (document.bookmarks.into_iter().enumerate())
        .map(|(place, entry)| {
            let wrong = |what: &str| Error::new(format!("bookmark {} {what}", place + 1));
            Ok(Bookmark {
                name: printable(&entry.name),
                area: entry.view.area()?,
                crs: entry.crs.map(System::crs).transpose()?,
                camera: (entry.camera)
                    .map(|camera| {
                        camera_of(camera).map_err(|()| wrong("has a camera that makes no sense"))
                    })
                    .transpose()?,
            })
        })
        .collect::<Result<_>>()?;
    if let Some(mistake) = arranged.bookmark_mistake() {
        return Err(Error::new(mistake));
    }
    if let Some(decorations) = document.decorations {
        arranged.decorations = decorations.checked().map_err(Error::new)?;
    }
    if document.layouts.len() > MOST_LAYOUTS {
        return Err(Error::new(format!(
            "it has more than {MOST_LAYOUTS} layouts"
        )));
    }
    arranged.layouts = (document.layouts.into_iter().enumerate())
        .map(|(place, layout)| {
            // A layer 0 becomes one that no project has, which the check below refuses.
            let layout =
                layout.with_layers(|layer: usize| Some(layer.checked_sub(1).unwrap_or(usize::MAX)));
            let mut layout = layout.printable();
            for item in &mut layout.items {
                if let ItemContent::Picture(picture) = &mut item.content {
                    let name = picture.file.to_str().unwrap_or("");
                    picture.file = resolve(name, folder).ok_or_else(|| {
                        Error::new(format!(
                            "layout {} has a picture whose file cannot be named",
                            place + 1
                        ))
                    })?;
                }
            }
            Ok(layout)
        })
        .collect::<Result<_>>()?;
    if let Some(mistake) = arranged.layout_mistake(layers.len()) {
        return Err(Error::new(mistake));
    }
    Ok(Project {
        arranged,
        crs,
        view,
        layers,
        scene,
        views,
    })
}

/// The views of a project file, whose themes are among those of the project.
fn views_of(
    theme: Option<String>,
    views: Option<ViewsEntry>,
    layers: &[ProjectLayer],
    arranged: &Arranged,
) -> Result<ProjectViews> {
    let theme_of = |theme: Option<String>| -> Result<Option<String>> {
        let Some(theme) = theme.map(|theme| printable(&theme)) else {
            return Ok(None);
        };
        match arranged.themes.iter().any(|it| it.name == theme) {
            true => Ok(Some(theme)),
            false => Err(Error::new(
                "a view of it is drawn with a map theme that it does not have",
            )),
        }
    };
    let second = match views {
        Some(entry) => {
            let share = LEAST_SHARE..=1.0 - LEAST_SHARE;
            if !share.contains(&entry.share) {
                return Err(Error::new(
                    "it is damaged: its views share the window in a way that makes no sense",
                ));
            }
            let other = entry.other;
            Some(SecondView {
                split: entry.split,
                share: entry.share,
                follows: entry.follows,
                view: other.view.map(View::area).transpose()?,
                scene: (other.scene.map(|scene| scene.scene(layers))).transpose()?,
                theme: theme_of(other.theme)?,
            })
        }
        None => None,
    };
    Ok(ProjectViews {
        theme: theme_of(theme)?,
        second,
    })
}

/// The deepest groups go inside each other in a project file: well within the 128 levels that its reader allows, each
/// group taking three.
pub(crate) const DEEPEST_GROUPS: usize = 32;

/// The layers of the entries of a project file, and its groups with the rows of its list of layers.
fn unnest(
    values: Vec<serde_json::Value>,
    depth: usize,
    layers: &mut Vec<LayerEntry>,
    arranged: &mut Arranged,
) -> serde_json::Result<()> {
    use serde::de::Error as _;
    if depth > DEEPEST_GROUPS {
        return Err(serde_json::Error::custom(
            "its groups lie too deep inside each other",
        ));
    }
    for value in values {
        if layers.len() + arranged.groups.len() > 2 * MOST_LAYERS {
            return Err(serde_json::Error::custom(format!(
                "it has more than {MOST_LAYERS} layers or groups"
            )));
        }
        let is_group = value
            .as_object()
            .is_some_and(|entry| entry.contains_key("group"));
        match is_group {
            true => {
                let GroupRow { group } = serde_json::from_value(value)?;
                let place = arranged.groups.len();
                arranged.rows.push(ProjectRow {
                    is_group: true,
                    place,
                    depth,
                });
                arranged.groups.push(ProjectGroup {
                    name: printable(&group.name),
                    is_visible: group.shown,
                    is_open: group.open,
                });
                unnest(group.layers, depth + 1, layers, arranged)?;
            }
            false => {
                let place = layers.len();
                arranged.rows.push(ProjectRow {
                    is_group: false,
                    place,
                    depth,
                });
                layers.push(serde_json::from_value(value)?);
            }
        }
    }
    Ok(())
}

/// The first layer that cannot be drawn as it is, by its place, and why.
fn mistake(layers: &[ProjectLayer]) -> Option<(usize, String)> {
    let scales = || {
        (layers.iter().enumerate())
            .find_map(|(place, layer)| Some((place, layer.scales.mistake()?.to_owned())))
    };
    let heights = || {
        let is_no_raster = |content: &LayerContent| {
            matches!(
                content,
                LayerContent::Vector { .. } | LayerContent::Basemap(_)
            )
        };
        (layers.iter())
            .position(|layer| layer.heights_from.is_some() && is_no_raster(&layer.content))
            .map(|place| {
                let mistake = "says what its heights count from, and is not a raster";
                (place, mistake.to_owned())
            })
    };
    live_mistake(layers)
        .or_else(|| shade_mistake(layers))
        .or_else(scales)
        .or_else(heights)
}

/// The first layer whose shading cannot be: on a layer that is not a raster, from a layer that is not in the list, not a
/// raster or the layer itself, or with a band, light or strength that makes no sense.
fn shade_mistake(layers: &[ProjectLayer]) -> Option<(usize, String)> {
    let is_raster = |content: &LayerContent| {
        matches!(
            content,
            LayerContent::File { .. } | LayerContent::Live { .. }
        )
    };
    for (place, layer) in layers.iter().enumerate() {
        let Some((source, shade)) = &layer.shade else {
            continue;
        };
        let mistake = if !is_raster(&layer.content) {
            "is shaded, but only a raster can be"
        } else if *source == place {
            "is shaded by its own heights"
        } else if !layers.get(*source).is_some_and(|it| is_raster(&it.content)) {
            "is shaded by a layer that is not a raster of the project"
        } else if !shade.is_possible() {
            "is shaded with a band, a light or a strength that makes no sense"
        } else {
            continue;
        };
        return Some((place, mistake.into()));
    }
    None
}

/// The first live layer that cannot be worked out as it is, by its place, and why: a source that is not in the list or not a
/// raster, a recipe that does not suit its sources, too many live layers that it is worked out through, or itself among
/// them.
fn live_mistake(layers: &[ProjectLayer]) -> Option<(usize, String)> {
    for (place, layer) in layers.iter().enumerate() {
        let LayerContent::Live {
            recipe, sources, ..
        } = &layer.content
        else {
            continue;
        };
        for (name, source) in sources {
            match layers.get(*source).map(|layer| &layer.content) {
                None => {
                    return Some((
                        place,
                        "is worked out from a layer that is not in the project".into(),
                    ));
                }
                Some(LayerContent::File { .. } | LayerContent::Live { .. }) => {}
                Some(_) => {
                    return Some((
                        place,
                        "is worked out from a layer that is not a raster".into(),
                    ));
                }
            }
            if name.is_empty() || name.chars().count() > LONGEST_NAME {
                return Some((
                    place,
                    "calls a layer that it is worked out from by no name, or too long a one".into(),
                ));
            }
        }
        match recipe {
            Recipe::Formula(formula) => {
                let names: Vec<&str> = sources.iter().map(|(name, _)| name.as_str()).collect();
                match formula.uses(&names) {
                    Err(mistake) => {
                        let text = format!(
                            "has a formula that does not suit the layers it is worked out from, {mistake}"
                        );
                        return Some((place, text));
                    }
                    Ok(used) if used.len() < sources.len() => {
                        return Some((
                            place,
                            "is worked out from a layer that its formula does not use".into(),
                        ));
                    }
                    Ok(_) => {}
                }
            }
            Recipe::Terrain {
                band,
                terrain,
                over,
            } => {
                if over.is_some_and(|over| !(over.is_finite() && over > 0.0)) {
                    return Some((place, "has a distance that is not above 0".into()));
                }
                if over.is_some() && !terrain.can_be_over_a_distance() {
                    return Some((place, "has a distance for a terrain that has none".into()));
                }
                if sources.len() != 1 {
                    return Some((
                        place,
                        "is a terrain, which is worked out from one layer".into(),
                    ));
                }
                if *band == 0 {
                    return Some((place, "counts the bands from 0, and not from 1".into()));
                }
                if !terrain.is_possible() {
                    return Some((place, "has a light that cannot be".into()));
                }
            }
            Recipe::Around { band, within, .. } => {
                if !(within.is_finite() && *within > 0.0) {
                    return Some((place, "has a distance that is not above 0".into()));
                }
                if sources.len() != 1 {
                    return Some((
                        place,
                        "is a statistic around each pixel, which is worked out from one layer"
                            .into(),
                    ));
                }
                if *band == 0 {
                    return Some((place, "counts the bands from 0, and not from 1".into()));
                }
            }
        }
    }
    let steps = steps(layers);
    if let Some(first) = steps.iter().position(Option::is_none) {
        // Going on through sources that are not known either comes round to one that is worked out from itself.
        let mut place = first;
        for _ in 0..layers.len() {
            let LayerContent::Live { sources, .. } = &layers[place].content else {
                break;
            };
            match sources.iter().find(|(_, source)| steps[*source].is_none()) {
                Some((_, source)) => place = *source,
                None => break,
            }
        }
        return Some((
            place,
            "is worked out from itself, directly or through other layers".into(),
        ));
    }
    let too_deep = (steps.iter()).position(|steps| steps.is_some_and(|steps| steps > DEEPEST_LIVE));
    if let Some(place) = too_deep {
        return Some((
            place,
            format!("is worked out through more than {DEEPEST_LIVE} live layers"),
        ));
    }
    let mut order: Vec<usize> = (0..layers.len()).collect();
    order.sort_by_key(|&place| steps[place]);
    let mut ways = vec![1_usize; layers.len()];
    for place in order {
        if let LayerContent::Live { sources, .. } = &layers[place].content {
            let below = sources.iter().map(|&(_, source)| ways[source]);
            ways[place] = below.fold(0, usize::saturating_add);
            if ways[place] > MOST_WAYS {
                return Some((
                    place,
                    format!(
                        "reads its files more than {MOST_WAYS} times, through other live layers"
                    ),
                ));
            }
        }
    }
    None
}

/// How many live layers each is worked out through, itself included: 0 for the others, and `None` for one that is worked out
/// from itself, directly or through others. Every source is in the list.
fn steps(layers: &[ProjectLayer]) -> Vec<Option<usize>> {
    let mut steps: Vec<Option<usize>> = (layers.iter())
        .map(|layer| match layer.content {
            LayerContent::Live { .. } => None,
            _ => Some(0),
        })
        .collect();
    loop {
        let mut is_done = true;
        for (place, layer) in layers.iter().enumerate() {
            let LayerContent::Live { sources, .. } = &layer.content else {
                continue;
            };
            if steps[place].is_some() {
                continue;
            }
            let known: Option<Vec<usize>> = (sources.iter())
                .map(|(_, source)| steps.get(*source).copied().flatten())
                .collect();
            if let Some(known) = known {
                steps[place] = Some(1 + known.into_iter().max().unwrap_or(0));
                is_done = false;
            }
        }
        if is_done {
            return steps;
        }
    }
}

/// What a layer of a project shows of a file, or of a folder of tiles.
fn open_file(file: &Path, layer: &Option<String>, tiles: &Option<Vec<PathBuf>>) -> Result<Raster> {
    match tiles {
        Some(tiles) => TiledRaster::of_files(tiles)?.open(),
        None => Raster::open_layer(file, layer.as_deref()),
    }
}

/// Says once that a folder of tiles is not shown whole.
fn note_left_out(raster: &Raster, notes: &mut Vec<String>) {
    let Some(tiled) = raster.tiled() else {
        return;
    };
    let [first, others @ ..] = tiled.left_out() else {
        return;
    };
    let more = match others.len() {
        0 => String::new(),
        others => format!(", and {others} more of its folder"),
    };
    let note = format!(
        "{} is left out: {}{more}",
        first.path.display(),
        first.reason
    );
    if !notes.contains(&note) {
        notes.push(note);
    }
}

/// The name of a file, from the folder of the project.
fn resolve(name: &str, folder: &Path) -> Option<PathBuf> {
    if name.is_empty() || name.len() > LONGEST_PATH || name.contains('\0') {
        return None;
    }
    let given = Path::new(name);
    let file = if given.is_absolute() {
        given.to_owned()
    } else {
        // Written with forward slashes on every system. `..` is taken away here, so that the name is saved the same way
        // again.
        let mut file = folder.to_owned();
        for part in name.split('/') {
            match part {
                "" | "." => {}
                ".." => _ = file.pop(),
                part => file.push(part),
            }
        }
        file
    };
    // Windows reaches devices and other computers through names such as `\\.\` and `\\?\GLOBALROOT\`.
    let is_allowed = match file.components().next() {
        Some(Component::Prefix(prefix)) => matches!(
            prefix.kind(),
            Prefix::Disk(_) | Prefix::VerbatimDisk(_) | Prefix::UNC(..) | Prefix::VerbatimUNC(..)
        ),
        _ => file.is_absolute(),
    };
    is_allowed.then_some(file)
}

/// The name of `file` from `folder`, both absolute, with forward slashes. `None` when it lies outside the folder: it is
/// named in full then, so that it is still found when the folder moves.
fn relative(file: &Path, folder: &Path) -> Option<String> {
    let file: Vec<Component> = file.components().collect();
    let folder: Vec<Component> = folder.components().collect();
    let is_same = |(one, other): (&Component, &Component)| match cfg!(windows) {
        true => one.as_os_str().eq_ignore_ascii_case(other.as_os_str()),
        false => one == other,
    };
    let common = file
        .iter()
        .zip(&folder)
        .take_while(|&pair| is_same(pair))
        .count();
    if common < folder.len() {
        return None;
    }
    let mut parts = Vec::new();
    for component in &file[common..] {
        match component {
            Component::Normal(name) => parts.push(name.to_str()?),
            _ => return None,
        }
    }
    // A folder of tiles can hold the project itself.
    if parts.is_empty() {
        parts.push(".");
    }
    Some(parts.join("/"))
}

/// The computer that a file lies on, when it is not this one.
fn computer(file: &Path) -> Option<String> {
    match file.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::UNC(server, _) | Prefix::VerbatimUNC(server, _) => {
                Some(server.to_string_lossy().into_owned())
            }
            _ => None,
        },
        _ => None,
    }
}

/// Read first, since a later version may say the rest in another way.
#[derive(Deserialize)]
struct Header {
    geotiffy_project: Option<u32>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectFile {
    geotiffy_project: u32,
    crs: Option<System>,
    view: Option<View>,
    /// Layers, and groups of them.
    layers: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scene: Option<SceneEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    themes: Vec<ThemeEntry>,
    /// The map theme that the first view is drawn with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    /// The second view, and how the two share the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    views: Option<ViewsEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bookmarks: Vec<BookmarkEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    decorations: Option<Decorations>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    layouts: Vec<ProjectLayout>,
    /// Counted from the top, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ground: Option<usize>,
    /// The file of findings, named from the folder of the project where it lies in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    findings: Option<String>,
}

/// A bookmark in a project file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BookmarkEntry {
    name: String,
    view: View,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crs: Option<System>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    camera: Option<CameraEntry>,
}

/// The camera of a bookmark, without the heights it looks at.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraEntry {
    target: [f64; 2],
    height: f64,
    heading: f64,
    tilt: f64,
    distance: f64,
}

impl CameraEntry {
    fn of(camera: &Camera) -> Self {
        CameraEntry {
            target: [camera.target.0, camera.target.1],
            height: camera.height,
            heading: camera.heading.to_degrees(),
            tilt: camera.tilt.to_degrees(),
            distance: camera.distance,
        }
    }
}

/// The camera of a file's numbers, as long as they make sense.
fn camera_of(entry: CameraEntry) -> std::result::Result<Camera, ()> {
    let CameraEntry {
        target,
        height,
        heading,
        tilt,
        distance,
    } = entry;
    let tilt = tilt.to_radians();
    let numbers = [target[0], target[1], height, heading, tilt, distance];
    // A little more than the most, which degrees written out round to.
    if !numbers.iter().all(|it| it.is_finite())
        || !(0.0..=MOST_TILT + 1e-9).contains(&tilt)
        || distance <= 0.0
    {
        return Err(());
    }
    Ok(Camera {
        target: (target[0], target[1]),
        height,
        heading: heading.to_radians().rem_euclid(std::f64::consts::TAU),
        tilt: tilt.min(MOST_TILT),
        distance,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewsEntry {
    split: ProjectSplit,
    /// What the first view takes of the window.
    share: f32,
    follows: bool,
    other: OtherViewEntry,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OtherViewEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    view: Option<View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scene: Option<SceneEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
}

/// A map theme in a project file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeEntry {
    name: String,
    layers: Vec<ThemeLayerEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groups: Vec<ThemeGroupEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeLayerEntry {
    /// Its place in the list, counted from 1, inside groups too.
    layer: usize,
    shown: bool,
    opacity: f32,
    /// Of a raster, as in a style file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<Document>,
    /// Of points, lines and polygons, as in a look file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    look: Option<LookDocument>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeGroupEntry {
    /// Its place among the groups, from the top, counted from 1.
    group: usize,
    shown: bool,
}

impl ThemeEntry {
    fn of(theme: &ProjectTheme) -> ThemeEntry {
        let layers = theme.layers.iter().map(|kept| ThemeLayerEntry {
            layer: kept.layer + 1,
            shown: kept.is_visible,
            opacity: kept.opacity,
            style: match &kept.style {
                Some(Styled::Raster(style)) => Some(Document::of(style)),
                _ => None,
            },
            look: match &kept.style {
                Some(Styled::Vector(style)) => Some(LookDocument::of(style)),
                _ => None,
            },
        });
        let groups = theme.groups.iter().map(|(group, shown)| ThemeGroupEntry {
            group: group + 1,
            shown: *shown,
        });
        ThemeEntry {
            name: theme.name.clone(),
            layers: layers.collect(),
            groups: groups.collect(),
        }
    }

    /// The theme, the `place` of all in the file, counted from 0. A place before the first is past every layer or group.
    fn theme(self, place: usize) -> Result<ProjectTheme> {
        let wrong = |what: &str| Error::new(format!("map theme {} {what}", place + 1));
        let layers = self.layers.into_iter().map(|entry| {
            let style = match (entry.style, entry.look) {
                (Some(_), Some(_)) => return Err(wrong("gives a layer both a style and a look")),
                (Some(style), None) => {
                    if !style.is_known() {
                        return Err(wrong("has a style made by a later version of Geotiffy"));
                    }
                    let style = style
                        .style()
                        .ok_or_else(|| wrong("has a style that is damaged"))?;
                    Some(Styled::Raster(Box::new(style)))
                }
                (None, Some(look)) => Some(Styled::Vector(Box::new(look.style().map_err(wrong)?))),
                (None, None) => None,
            };
            Ok(ThemeLayer {
                layer: entry.layer.checked_sub(1).unwrap_or(usize::MAX),
                is_visible: entry.shown,
                opacity: entry.opacity,
                style,
            })
        });
        let groups = (self.groups.into_iter()).map(|entry| {
            (
                entry.group.checked_sub(1).unwrap_or(usize::MAX),
                entry.shown,
            )
        });
        Ok(Theme {
            name: printable(&self.name),
            layers: layers.collect::<Result<_>>()?,
            groups: groups.collect(),
        })
    }
}

/// A group in the list of layers of a project file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupRow {
    group: GroupEntry,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupEntry {
    name: String,
    shown: bool,
    open: bool,
    /// Layers, and groups of them.
    layers: Vec<serde_json::Value>,
}

/// Whether a layer is a raster, which can give the heights of the 3D view.
fn gives_heights(layer: &ProjectLayer) -> bool {
    matches!(
        layer.content,
        LayerContent::File { .. } | LayerContent::Live { .. }
    )
}

/// The 3D view, with its angles in degrees.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneEntry {
    /// The layer of the heights, counted from the top, from 1.
    layer: usize,
    target: [f64; 2],
    height: f64,
    heading: f64,
    tilt: f64,
    distance: f64,
    exaggeration: f64,
    light: bool,
}

impl SceneEntry {
    fn of(scene: &ProjectScene) -> Self {
        SceneEntry {
            layer: scene.heights + 1,
            target: [scene.camera.target.0, scene.camera.target.1],
            height: scene.camera.height,
            heading: scene.camera.heading.to_degrees(),
            tilt: scene.camera.tilt.to_degrees(),
            distance: scene.camera.distance,
            exaggeration: scene.exaggeration,
            light: scene.is_lit,
        }
    }

    fn scene(self, layers: &[ProjectLayer]) -> Result<ProjectScene> {
        let heights = self.layer.checked_sub(1).unwrap_or(usize::MAX);
        if !layers.get(heights).is_some_and(gives_heights) {
            return Err(Error::new(
                "its 3D view takes its heights from a layer that is not a raster of the project",
            ));
        }
        let camera = camera_of(CameraEntry {
            target: self.target,
            height: self.height,
            heading: self.heading,
            tilt: self.tilt,
            distance: self.distance,
        });
        let nonsense = || Error::new("it is damaged: some numbers of its 3D view make no sense");
        if !EXAGGERATION.contains(&self.exaggeration) {
            return Err(nonsense());
        }
        Ok(ProjectScene {
            heights,
            camera: camera.map_err(|()| nonsense())?,
            exaggeration: self.exaggeration,
            is_lit: self.light,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct System {
    /// For people who read the file.
    name: String,
    epsg: Option<i32>,
    /// PROJJSON.
    definition: Option<serde_json::Value>,
}

impl System {
    fn of(crs: &Crs) -> Option<System> {
        let definition = (crs.definition().ok()).and_then(|text| serde_json::from_str(text).ok());
        (definition.is_some() || crs.epsg.is_some()).then(|| System {
            name: crs.name.clone(),
            epsg: crs.epsg,
            definition,
        })
    }

    fn crs(self) -> Result<Crs> {
        match (self.definition, self.epsg) {
            (Some(definition @ serde_json::Value::Object(_)), _) => {
                Crs::from_projjson(&definition.to_string())
            }
            (None, Some(code)) => {
                let code = u32::try_from(code)
                    .map_err(|_| Error::new("its coordinate system is not one that can be read"))?;
                Crs::from_epsg(code)
            }
            _ => Err(Error::new(
                "its coordinate system is not one that can be read",
            )),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    west: f64,
    south: f64,
    east: f64,
    north: f64,
}

impl View {
    fn of(area: Area) -> Self {
        View {
            west: area.west,
            south: area.south,
            east: area.east,
            north: area.north,
        }
    }

    fn area(self) -> Result<Area> {
        let View {
            west,
            south,
            east,
            north,
        } = self;
        let is_real = [west, south, east, north].iter().all(|it| it.is_finite());
        if !is_real || west >= east || south >= north {
            return Err(Error::new(
                "it is damaged: some of its numbers make no sense",
            ));
        }
        Ok(Area {
            west,
            south,
            east,
            north,
        })
    }
}

/// A raster file with its style, a vector file with how it looks, or a basemap.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerEntry {
    /// Relative to the project, with forward slashes, or absolute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    name: String,
    shown: bool,
    opacity: f32,
    /// As in a style file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<Document>,
    /// The name of the raster, in a file that holds several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layer: Option<String>,
    /// Of a folder of tiles: the files of it that make the raster, by their names from there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tiles: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    basemap: Option<BasemapEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vector: Option<VectorEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    live: Option<LiveEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shade: Option<ShadeEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scales: Option<ScalesEntry>,
    /// What the heights of a raster count from: `ellipsoid`, or the file of a model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    heights_from: Option<String>,
}

/// The scales a layer is drawn at, by how many times smaller than the earth the map is. An end left out is open.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScalesEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    closest: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    farthest: Option<f64>,
}

/// The layer whose heights light and darken the colours of a raster, and how.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShadeEntry {
    /// Its place in the list, counted from 1.
    layer: usize,
    /// Of the heights, counted from 1.
    band: usize,
    /// From 0 to 1.
    strength: f64,
    /// As in a style file.
    light: Lamp,
}

impl ShadeEntry {
    fn of((source, shade): &(usize, Shade)) -> ShadeEntry {
        ShadeEntry {
            layer: source + 1,
            band: shade.band,
            strength: shade.strength,
            light: Lamp::of(&shade.light),
        }
    }

    /// `None` for a place before the first.
    fn shade(self) -> Option<(usize, Shade)> {
        let shade = Shade {
            band: self.band,
            light: self.light.light(),
            strength: self.strength,
        };
        Some((self.layer.checked_sub(1)?, shade))
    }
}

/// What a live layer works out, and from which layers: a formula, or a terrain with its band and settings.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LiveEntry {
    /// As the command `calculate` takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    formula: Option<String>,
    /// As the command `terrain` names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    terrain: Option<String>,
    /// Of the heights, counted from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    band: Option<usize>,
    /// A slope in percent, and not in degrees.
    #[serde(default, skip_serializing_if = "is_false")]
    percent: bool,
    /// Of a hillshade, as in a style file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    light: Option<Lamp>,
    /// The distance in metres over which a surface is fitted to the heights, on each side of a pixel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    over: Option<f64>,
    /// As the command `around` names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    around: Option<String>,
    /// The distance in metres within which the pixels around one count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    within: Option<f64>,
    sources: Vec<SourceEntry>,
}

/// A layer that a live layer is worked out from.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceEntry {
    /// Its place in the list, counted from 1.
    layer: usize,
    /// What a formula calls it.
    name: String,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl LiveEntry {
    fn of(recipe: &Recipe, sources: &[(String, usize)]) -> LiveEntry {
        let mut entry = LiveEntry {
            formula: None,
            terrain: None,
            band: None,
            percent: false,
            light: None,
            over: None,
            around: None,
            within: None,
            sources: (sources.iter())
                .map(|(name, place)| SourceEntry {
                    layer: place + 1,
                    name: name.clone(),
                })
                .collect(),
        };
        match recipe {
            Recipe::Formula(formula) => entry.formula = Some(formula.text().to_owned()),
            Recipe::Terrain {
                band,
                terrain,
                over,
            } => {
                entry.band = Some(*band);
                entry.over = *over;
                let word = match terrain {
                    Terrain::Slope { in_percent } => {
                        entry.percent = *in_percent;
                        "slope"
                    }
                    Terrain::Aspect => "aspect",
                    Terrain::Hillshade(light) => {
                        entry.light = Some(Lamp::of(light));
                        "hillshade"
                    }
                    Terrain::Ruggedness => "ruggedness",
                    Terrain::Roughness => "roughness",
                    Terrain::Position => "position",
                    Terrain::ProfileCurvature => "profile-curvature",
                    Terrain::PlanCurvature => "plan-curvature",
                    Terrain::MeanCurvature => "mean-curvature",
                };
                entry.terrain = Some(word.to_owned());
            }
            Recipe::Around {
                band,
                statistic,
                within,
            } => {
                entry.band = Some(*band);
                entry.around = Some(statistic.name().to_owned());
                entry.within = Some(*within);
            }
        }
        entry
    }

    /// What it works out and from where, or what is wrong with it. The sources are checked with the other layers.
    fn live(self) -> std::result::Result<(Recipe, Vec<(String, usize)>), String> {
        let sources = (self.sources.into_iter())
            .map(|source| {
                (
                    source.name,
                    source.layer.checked_sub(1).unwrap_or(usize::MAX),
                )
            })
            .collect();
        if self.around.is_none() && self.within.is_some() {
            return Err("has a distance for a statistic, and no statistic".into());
        }
        let recipe = match (self.formula, self.terrain, self.around) {
            (None, None, Some(word)) => {
                if self.percent || self.light.is_some() || self.over.is_some() {
                    return Err("has a statistic with the settings of a terrain".into());
                }
                let statistic = Statistic::named(&word)
                    .ok_or("has a statistic that this version of Geotiffy does not know")?;
                Recipe::Around {
                    band: self
                        .band
                        .ok_or("has a statistic without the band it is of")?,
                    statistic,
                    within: self.within.ok_or("has a statistic without its distance")?,
                }
            }
            (Some(text), None, None) => {
                if self.band.is_some()
                    || self.percent
                    || self.light.is_some()
                    || self.over.is_some()
                {
                    return Err("has a formula with the settings of a terrain".into());
                }
                let formula = Formula::parse(&text)
                    .map_err(|mistake| format!("has a formula that cannot be read, {mistake}"))?;
                Recipe::Formula(formula)
            }
            (None, Some(word), None) => {
                let band = self
                    .band
                    .ok_or("has a terrain without the band of its heights")?;
                let terrain = match (word.as_str(), self.percent, self.light) {
                    ("slope", in_percent, None) => Terrain::Slope { in_percent },
                    ("aspect", false, None) => Terrain::Aspect,
                    ("hillshade", false, Some(lamp)) => Terrain::Hillshade(lamp.light()),
                    ("ruggedness", false, None) => Terrain::Ruggedness,
                    ("roughness", false, None) => Terrain::Roughness,
                    ("position", false, None) => Terrain::Position,
                    ("profile-curvature", false, None) => Terrain::ProfileCurvature,
                    ("plan-curvature", false, None) => Terrain::PlanCurvature,
                    ("mean-curvature", false, None) => Terrain::MeanCurvature,
                    (
                        "slope" | "aspect" | "hillshade" | "ruggedness" | "roughness" | "position"
                        | "profile-curvature" | "plan-curvature" | "mean-curvature",
                        ..,
                    ) => {
                        return Err("has a terrain with settings that do not belong to it".into());
                    }
                    _ => {
                        return Err(
                            "has a terrain that this version of Geotiffy does not know".into()
                        );
                    }
                };
                Recipe::Terrain {
                    band,
                    terrain,
                    over: self.over,
                }
            }
            _ => return Err("is worked out neither by a formula nor as a terrain".into()),
        };
        Ok((recipe, sources))
    }
}

/// How the points, lines and polygons of a file look. Sizes are in pixels.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct VectorEntry {
    /// As `#rrggbb`.
    colour: String,
    line_width: f32,
    point_size: f32,
    /// How much of what lies below a fill hides, from 0 to 1.
    fill: f32,
    /// What points are drawn as. A circle without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shape: Option<String>,
    /// What the colour of each feature follows from. Without it, all have `colour`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    colour_by: Option<ColourDocument>,
    /// What is written at each feature. Nothing without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<LabelDocument>,
    /// Where the 3D view draws the features. At their heights without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    in_3d: Option<In3dDocument>,
    /// What the numbers of a file that names no coordinate system are taken to be in. Without it, that of the map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crs: Option<System>,
    /// How a table of text is read as points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    table: Option<TableEntry>,
    /// Which layer of a file that holds several, as a GeoPackage does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layer: Option<String>,
}

/// How a table of text is read as points: the words are those of the command line.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TableEntry {
    separator: String,
    decimal: String,
    header: bool,
    east: ColumnEntry,
    north: ColumnEntry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<ColumnEntry>,
}

/// A column by its name in the header, or by its number, counted from 1.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum ColumnEntry {
    Number(usize),
    Name(String),
}

impl TableEntry {
    fn of(reading: &TableReading) -> Self {
        let column = |column: &TableColumn| match column {
            TableColumn::Named(name) => ColumnEntry::Name(name.clone()),
            TableColumn::Numbered(number) => ColumnEntry::Number(*number),
        };
        TableEntry {
            separator: reading.separator.word().into(),
            decimal: reading.decimal.word().into(),
            header: reading.has_header,
            east: column(&reading.east),
            north: column(&reading.north),
            height: reading.height.as_ref().map(column),
        }
    }

    /// The reading, or what is wrong with the entry.
    fn reading(self) -> std::result::Result<TableReading, &'static str> {
        let column = |column: ColumnEntry| match column {
            ColumnEntry::Name(name) if name.chars().count() > LONGEST_NAME => {
                Err("names a column of its table with too long a name")
            }
            ColumnEntry::Name(_) if !self.header => {
                Err("names a column of its table, which has no header")
            }
            ColumnEntry::Name(name) => Ok(TableColumn::Named(name)),
            ColumnEntry::Number(0) => Err("counts the columns of its table from 0, and not from 1"),
            ColumnEntry::Number(number) => Ok(TableColumn::Numbered(number)),
        };
        Ok(TableReading {
            separator: Separator::of_word(&self.separator)
                .ok_or("has a table with a separator that is not known")?,
            decimal: DecimalMark::of_word(&self.decimal)
                .ok_or("has a table with a decimal mark that is not known")?,
            has_header: self.header,
            east: column(self.east)?,
            north: column(self.north)?,
            height: self.height.map(column).transpose()?,
        })
    }
}

/// A listed service by its word, or one a user added by its address without what follows `?`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BasemapEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    service: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    finest_level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credit: Option<String>,
}

impl BasemapEntry {
    fn of(service: &Service) -> BasemapEntry {
        match &service.key {
            Some(key) => BasemapEntry {
                service: Some(key.clone()),
                name: None,
                address: None,
                finest_level: None,
                credit: None,
            },
            None => BasemapEntry {
                service: None,
                name: Some(service.name.clone()),
                address: Some(service.address().to_owned()),
                finest_level: Some(service.finest_level),
                credit: Some(service.credit.clone()),
            },
        }
    }

    fn service(self) -> Result<Service> {
        match self {
            BasemapEntry {
                service: Some(key),
                name: None,
                address: None,
                finest_level: None,
                credit: None,
            } => Service::find(&key)
                .ok_or_else(|| Error::new("this version of Geotiffy does not know its service")),
            BasemapEntry {
                service: None,
                name: Some(name),
                address: Some(address),
                finest_level,
                credit,
            } => Service::kept(
                &name,
                &address,
                finest_level.unwrap_or(19),
                credit.as_deref().unwrap_or_default(),
            ),
            _ => Err(Error::new(
                "it names its service in a way that is not allowed",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn saving_a_project_does_not_connect_to_the_computers_of_its_layers() {
        let layer = |file: &str| ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            content: LayerContent::File {
                tiles: None,
                file: file.into(),
                style: Style::grey(crate::style::Channel::new(1, crate::style::Rule::USUAL)),
                layer: None,
            },
            name: String::new(),
            is_visible: true,
            opacity: 1.0,
        };
        let [near, server, other] = [r"C:\maps\a.tif", r"\\Server\maps\b.tif", r"\\other\c\d.tif"];
        let project = Project {
            arranged: Default::default(),
            views: Default::default(),
            scene: None,
            crs: None,
            view: None,
            layers: [near, server, other].map(layer).to_vec(),
        };
        let files = |project_file: &str| project.near_files(Path::new(project_file));
        assert_eq!(files(r"C:\maps\survey.geotiffy"), [Path::new(near)]);
        let there = files(r"\\server\maps\survey.geotiffy");
        assert_eq!(there, [near, server].map(Path::new));
    }

    #[test]
    fn files_inside_the_folder_of_the_project_are_named_from_it() {
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        let path = |parts: &[&str]| {
            let mut path = PathBuf::from(root);
            path.extend(parts);
            path
        };
        let folder = path(&["maps", "survey"]);
        let name = |parts: &[&str]| relative(&path(parts), &folder);
        assert_eq!(
            name(&["maps", "survey", "hills.tif"]).as_deref(),
            Some("hills.tif")
        );
        assert_eq!(
            name(&["maps", "survey", "a", "b.tif"]).as_deref(),
            Some("a/b.tif")
        );
        assert_eq!(name(&["maps", "other", "b.tif"]), None);
        assert_eq!(name(&["b.tif"]), None);
        for written in ["hills.tif", "a/b.tif"] {
            let file = resolve(written, &folder).unwrap();
            assert_eq!(relative(&file, &folder).as_deref(), Some(written));
        }
        // As someone may write them by hand.
        assert_eq!(
            resolve("../other/./b.tif", &folder),
            Some(path(&["maps", "other", "b.tif"]))
        );
        if cfg!(windows) {
            assert_eq!(relative(Path::new("D:\\maps\\b.tif"), &folder), None);
            assert_eq!(
                relative(Path::new("c:\\MAPS\\survey\\b.tif"), &folder).as_deref(),
                Some("b.tif")
            );
            let shared = Path::new("\\\\server\\maps\\b.tif");
            assert_eq!(relative(shared, &folder), None);
            assert_eq!(resolve("\\\\.\\pipe\\x", &folder), None);
            assert_eq!(resolve("\\\\?\\GLOBALROOT\\Device\\x", &folder), None);
            assert_eq!(
                resolve("//server/maps/b.tif", &folder),
                Some(PathBuf::from("//server/maps/b.tif"))
            );
        }
        assert_eq!(resolve("", &folder), None);
        assert_eq!(resolve("a\0b", &folder), None);
    }

    #[test]
    fn other_computers_are_those_the_project_does_not_lie_on() {
        let layer = |file: &str| ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            name: String::new(),
            is_visible: true,
            opacity: 1.0,
            content: LayerContent::File {
                tiles: None,
                file: file.into(),
                style: Style::grey(crate::style::Channel::new(1, crate::style::Rule::AsStored)),
                layer: None,
            },
        };
        let project = Project {
            arranged: Default::default(),
            views: Default::default(),
            scene: None,
            crs: None,
            view: None,
            layers: [
                "\\\\Far\\maps\\a.tif",
                "\\\\near\\maps\\b.tif",
                "\\\\far\\x\\c.tif",
                "C:\\d.tif",
            ]
            .into_iter()
            .map(layer)
            .collect(),
        };
        let other = project.other_computers(Path::new("\\\\NEAR\\maps\\map.geotiffy"));
        let expected: &[&str] = if cfg!(windows) { &["Far"] } else { &[] };
        assert_eq!(other, expected);
    }
}
