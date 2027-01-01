mod about;
mod about_file;
mod analysing;
mod areas;
mod background;
mod basemaps;
mod bookmarks;
mod canvas;
mod chart;
mod clearing;
mod comparing;
mod computing;
mod decorating;
mod designer;
mod downloads;
mod editing;
mod exporting;
mod feature_copying;
mod feature_editing;
mod file_layers;
mod files;
mod findings;
mod flowing;
mod ground;
mod guide;
mod handles;
mod heights;
#[cfg(windows)]
mod helper_window;
mod identify;
mod interpolating;
mod jobs;
mod keyboard;
mod labels;
mod layers;
mod legend;
mod limits;
mod look;
#[cfg(target_os = "macos")]
mod macos;
mod making;
mod map_tiles;
mod measuring;
mod new_layer;
mod on_pixels;
mod open_dialog;
mod overlay;
mod packing;
mod panels;
mod polygon_choice;
mod projects;
mod reader;
mod saving;
mod scene3d;
mod sectioning;
mod selection;
mod settings;
mod settings_page;
mod shaping;
#[cfg(any(windows, target_os = "macos"))]
mod shutdown;
mod sizes;
mod sources;
mod standing;
mod status;
mod styling;
mod summing;
mod surveying;
mod table;
mod tables;
#[cfg(test)]
mod tests;
mod tile_folders;
mod tiles;
mod tool_list;
mod vector_styling;
mod vectors;
mod view;
mod views;
mod viewshed;
mod waiting;
mod water;
mod whole_map;

use std::collections::{HashMap, VecDeque};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use eframe::egui::{self, Key, Rect, Ui};
use geotiffy_core::{
    Area, Channel, ColourBy, Crs, Features, Key as FeatureKey, Label, Layer, LayerData, LayerId,
    LineFile, LiveOf, Map, Measures, PROJECT_ENDING, Part, PointTable, Project, Quantity,
    RasterLayer, Reclassification, Row, Ruler, STYLE_SUFFIX, Shade, Sighting, Style, Table,
    VectorStyle, Within, convert_points,
};

use crate::region::Region;

use about::About;
use analysing::Analysing;
use basemaps::Basemaps;
use comparing::Comparing;
use editing::Editor;
use exporting::Exporting;
use files::LayerFile;
use identify::{Asked, AskedFeatures, Identified};
use jobs::{Build, Built, Closing, Job, Opened, Position, Progress};
use layers::{Action, CrsChoice, PolygonsFor};
use making::{Around, Made, Maker, Making};
use measuring::{Measured, Measuring};
use panels::Panel;
use polygon_choice::{
    LayerKey, PolygonChoice, Polygons, line_layers, point_layers, polygon_layers,
};
use reader::{Look, Reader, Shading, Source, Version, What};
use sources::candidates;
use styling::Styling;
use tiles::{Division, Tiles};
use view::{History, View};

/// Opens the window, with a file or empty, and ends the program when it is closed.
pub fn run(file: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    crate::console::close_if_ours();
    let settings_file = geotiffy_core::settings_file();
    let problem = settings_file.as_deref().and_then(settings::problem_with);
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Geotiffy")
            .with_icon(icon())
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([480.0, 320.0]),
        persistence_path: settings_file,
        ..Default::default()
    };
    choose_graphics(&mut options);
    #[cfg(target_os = "macos")]
    macos::prepare();
    eframe::run_native(
        "geotiffy",
        options,
        Box::new(|context| {
            #[cfg(windows)]
            {
                use eframe::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
                helper_window::protect(helper_window::HELPER);
                if let Ok(handle) = context.window_handle()
                    && let RawWindowHandle::Win32(handle) = handle.as_raw()
                {
                    shutdown::watch(handle.hwnd.get() as _, &context.egui_ctx);
                }
            }
            #[cfg(target_os = "macos")]
            {
                shutdown::watch(&context.egui_ctx);
                macos::files::watch(&context.egui_ctx);
                macos::menu::set();
            }
            let mut app = App::new(&context.egui_ctx);
            if let Some(state) = &context.wgpu_render_state {
                app.scene_card = Some(scene3d::install(state));
                app.print_card = Some(Arc::new(geotiffy_scene::Card {
                    device: state.device.clone(),
                    queue: state.queue.clone(),
                    info: state.adapter.get_info(),
                }));
            }
            let settings =
                (context.storage).and_then(|storage| eframe::get_value(storage, settings::KEY));
            app.use_settings(settings.unwrap_or_default());
            app.messages.extend(problem);
            app.waiting.extend(file);
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| format!("cannot open a window: {error}"))?;
    // All that writes has ended, but a thread may still be reading. An ordinary exit takes away the global data of GDAL and
    // PROJ while it uses them, which can crash.
    // SAFETY: ends the program at once.
    unsafe { libc::_exit(0) }
}

/// On Windows the taskbar, on Linux without Wayland the title bar. Wayland takes it from the menu entry instead.
fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../../assets/icon.png"))
        .expect("a picture of our own")
}

/// By default every graphics system is started, to pick the best. On Windows that can crash inside a graphics driver (seen
/// with AMD's OpenGL driver on a laptop with two graphics cards), so only DirectX 12 is: every supported version of
/// Windows has it, with a software version for machines without a suitable card. WGPU_BACKEND overrides this.
///
/// WGPU_ADAPTER_NAME chooses the adapter whose name has it, as in wgpu's own tools: "Microsoft Basic Render Driver" is the
/// software version on Windows.
fn choose_graphics(options: &mut eframe::NativeOptions) {
    use eframe::{egui_wgpu::WgpuSetup, wgpu::Backends};

    let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup else {
        return;
    };
    if cfg!(windows) {
        setup.instance_descriptor.backends = Backends::DX12.with_env();
    }
    if let Some(name) = std::env::var_os("WGPU_ADAPTER_NAME") {
        let name = name.to_string_lossy().to_lowercase();
        setup.native_adapter_selector = Some(Arc::new(move |adapters, _surface| {
            let has_name = |adapter: &&eframe::wgpu::Adapter| {
                adapter.get_info().name.to_lowercase().contains(&name)
            };
            let found = adapters.iter().find(has_name).cloned();
            found.ok_or_else(|| format!("no graphics adapter is named {name}"))
        }));
    }
}

/// A scale, with the place and the length of a point in units of the map that it is for.
#[derive(Clone, Copy)]
struct KnownScale((f64, f64), f64, Option<f64>);

/// How many views of the map the window shows at most.
const VIEWS: usize = 2;

impl App {
    /// The scenes of the views in 3D.
    fn scenes(&self) -> impl Iterator<Item = &scene3d::Scene> {
        let other = self
            .second
            .iter()
            .filter_map(|second| second.other.scene.as_ref());
        self.here.scene.iter().chain(other)
    }
}

/// What the views want, one at a time from each in turn: the first of each, then the second of each... What two want is
/// taken once, where it comes first.
fn in_turn<T: Clone, K: std::hash::Hash + Eq>(lists: &[Vec<T>], key: impl Fn(&T) -> K) -> Vec<T> {
    let mut taken = std::collections::HashSet::new();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    let mut all = Vec::new();
    for place in 0..longest {
        for list in lists {
            if let Some(item) = list.get(place)
                && taken.insert(key(item))
            {
                all.push(item.clone());
            }
        }
    }
    all
}

/// What a view of the map has of its own: where it looks, its place in the window, and the tools in use in it.
struct MapView {
    /// Which of the views it is, from 0, which what is shared by the views keeps their wishes by.
    number: usize,
    /// `None` until there is something to show.
    view: Option<View>,
    history: History,
    /// The place of the view in the window, in the last frame.
    canvas: Rect,
    /// The scale last worked out: working it out reprojects.
    scale: std::cell::Cell<Option<KnownScale>>,
    /// The place on the map under the pointer, in the last frame.
    pointer: Option<(f64, f64)>,
    measuring: Option<Measuring>,
    measured: Option<Measured>,
    /// The labels of the vector layers, as they are drawn in this view.
    labels: labels::MapLabels,
    /// Two layers that are beside each other on the map.
    comparing: Option<Comparing>,
    /// The 3D view, in place of the map.
    scene: Option<scene3d::Scene>,
    /// The map theme it is drawn with, by its name: `None` for the map as it is.
    theme: Option<String>,
    /// The layers that its theme gives styles of their own.
    styled: HashMap<LayerId, views::ViewStyle>,
    /// Where the decorations go in it, as last placed.
    decorated: Option<decorating::Decorated>,
}

impl Default for MapView {
    fn default() -> Self {
        MapView {
            number: 0,
            view: None,
            history: History::default(),
            canvas: Rect::ZERO,
            scale: std::cell::Cell::new(None),
            pointer: None,
            measuring: None,
            measured: None,
            labels: labels::MapLabels::default(),
            comparing: None,
            scene: None,
            theme: None,
            styled: HashMap::new(),
            decorated: None,
        }
    }
}

/// A live layer being worked out: what of, the versions of the files that it is worked out from, and its name.
type MakingLive = (LiveOf, Vec<Option<u64>>, String, Job<Opening>);

struct App {
    map: Map,
    /// The layer the user works on: its row in the panel "Layers" has buttons, and the panel "Style" shows it.
    chosen: Option<LayerId>,
    /// What the window knows about each raster layer of the map.
    shown: HashMap<LayerId, Shown>,
    /// And about each layer of points, lines and polygons.
    vectors: HashMap<LayerId, vectors::VectorShown>,
    /// Vector layers that are being read again, or placed again on the map.
    vector_jobs: Vec<vectors::VectorJob>,
    /// Files that tools wrote without a word of their coordinate system in them, such as contours in DXF.
    written_in: Vec<(PathBuf, Crs)>,
    /// Whether the tiles are laid out for vector layers alone.
    division_is_of_vectors: bool,
    /// Of the screen, as when the vector layers were last drawn.
    pixels_per_point: f32,
    reader: Reader,
    tiles: Tiles,
    basemaps: Basemaps,
    division: Option<Division>,
    /// The view in use: the one drawn or clicked now, else the one clicked last.
    here: MapView,
    /// The second view of the map, while the window shows two.
    second: Option<views::Second>,
    /// While the view that is not in use is drawn, which takes no keys.
    drawing_other: bool,
    /// Where the bar over the map was in the last frame, which the bars of the views keep clear of. It is there in 3D, and while
    /// two layers are compared.
    map_bar: Rect,
    last_number: u64,

    waiting: VecDeque<PathBuf>,
    /// Files that were opened together, those that are looked at for parts of one map, and the dialog that asks about them.
    together: VecDeque<Vec<PathBuf>>,
    fitting: Option<tile_folders::Fitting>,
    tiles_dialog: Option<tile_folders::TilesDialog>,
    /// The styles that files written by a tool open with, in place of their first one.
    looks_waiting: HashMap<PathBuf, Style>,
    /// The same for vector files.
    vector_looks_waiting: HashMap<PathBuf, VectorStyle>,
    opening: Option<(PathBuf, Job<Result<Opened, String>>)>,
    /// A vector file that is being opened, in the place of `opening`.
    opening_vector: Option<vectors::Opening>,
    /// A table of points that is being read, and the dialog that asks how it is read. What waits, waits for both.
    reading_table: Option<tables::ReadingTable>,
    table_dialog: Option<tables::TableDialog>,
    /// A file whose layers are being listed, the dialog that asks which of them are wanted, and those that were chosen
    /// and are opened next, each with its file.
    listing_layers: Option<file_layers::ListingLayers>,
    layers_dialog: Option<file_layers::LayersDialog>,
    layers_waiting: VecDeque<(PathBuf, file_layers::Part)>,
    /// Layers of a file were added to a map that showed nothing of its own: once all are open, the map shows them whole, and not
    /// only the first one.
    is_whole_view_waiting: bool,
    /// The layers of a project that are opened next, before what waits.
    project_layers: VecDeque<projects::Queued>,
    /// The layer of a project that is being opened.
    opening_layer: Option<projects::Queued>,
    /// Live layers of a project that wait for layers they read, which lie above them.
    waiting_live: Vec<projects::Queued>,
    /// The layers of the project that was opened last, by their places in it.
    project_places: HashMap<usize, LayerId>,
    /// The groups of the project being opened, by their places in it.
    project_groups: Vec<geotiffy_core::GroupId>,
    /// Layers of the project being opened that are shaded by the heights of a layer still to come, at that place.
    waiting_shades: Vec<(LayerId, usize, Shade)>,
    ground: ground::Ground,
    /// The ground of the project that is being opened, by its place in it, until it is on the map.
    waiting_ground: Option<usize>,
    /// The 3D view of the project that is being opened, until the layer of its heights is on the map.
    waiting_scene: Option<geotiffy_core::ProjectScene>,
    /// The same for the second view.
    waiting_other_scene: Option<geotiffy_core::ProjectScene>,
    loading_project: Option<(PathBuf, Job<Result<Project, String>>)>,
    /// A project that replaces the map once the user agrees.
    next_project: Option<projects::Next>,
    /// The project that the map was opened from or saved as.
    project: Option<projects::Current>,
    /// Raised when the map is emptied, so that what was begun for an older one is known.
    map_number: u64,
    /// What the user is asked about, since it would lose changes to the project.
    project_question: Option<Leaving>,
    saving_project: Option<projects::Saving>,
    /// A layer whose file is missing, and the file the user chose for it.
    finding_file: Option<(LayerId, Job<Chosen>)>,
    /// The files and projects opened last, the last one first.
    recent: Vec<PathBuf>,
    /// The folder that each file dialog was last left in.
    folders: open_dialog::Folders,
    /// What shows behind the layers, on the map and in 3D.
    background: background::Background,
    reloading: Vec<(LayerId, Job<Result<Opened, String>>)>,
    /// Live layers being worked out, with their names.
    making_live: Vec<MakingLive>,
    asking: Option<Job<Result<Vec<PathBuf>, String>>>,
    /// Layers, and whether overviews that they have already are to be replaced.
    to_build: VecDeque<(LayerId, bool)>,
    building: Option<Build>,
    moving: Option<(Crs, Job<Vec<Moved>>)>,

    panels: [Panel; PANELS],
    left_side: panels::LeftSide,
    /// Those of the last frame, for what is drawn while they are being shown.
    panels_open: [bool; PANELS],
    focus: keyboard::Focus,
    /// A panel that a button of the toolbar opens or closes, once the panels are back from being drawn.
    toggling: Option<usize>,
    styling: Styling,
    exporting: Exporting,
    map_tiles: map_tiles::MapTiles,
    packing: packing::Packing,
    analysing: Analysing,
    /// The jobs of the panel "Job".
    guide: guide::Guide,
    /// The job that the user has just chosen on the toolbar or the empty map, which are drawn without the panels at hand.
    starting: Option<guide::SurveyJob>,
    editing: Editor,
    /// What the user is asked about, since it would lose edits that are not saved.
    question: Option<Leaving>,
    /// What to do once they are saved.
    after_saving: Option<Leaving>,
    /// The features copied with Ctrl+C, to put into a layer with Ctrl+V.
    copied_features: Option<feature_copying::CopiedFeatures>,
    /// A new vector layer being made, from "New layer".
    making_layer: Option<new_layer::MakingLayer>,
    saving_outlines: Option<areas::SavingOutlines>,
    /// The file that the drawn outlines were written to, until it is a layer, and what it holds.
    outlines_saved: Option<(PathBuf, geotiffy_core::Outlines)>,
    /// The files of new layers, which open in the panel "Edit".
    edit_when_opened: Vec<PathBuf>,
    /// The user has said that the window may close.
    may_close: bool,
    /// The panel to take polygons for.
    choosing_polygons: Option<(PolygonsFor, Job<ChosenPolygons>)>,
    /// A file with several layers, one of which gives the polygons.
    polygon_layers_dialog: Option<file_layers::PolygonLayersDialog>,
    /// The polygons of layers of the map that are being read, and for which panel.
    reading_polygons: Vec<(PolygonsFor, LayerKey, Job<ReadPolygons>)>,
    loading_table: Option<Job<LoadedTable>>,
    /// The layer whose ranges are being found, and those that are next, with the part of the map that was seen.
    finding: Option<(LayerId, Job<Result<Style, String>>)>,
    to_find: VecDeque<(LayerId, Option<Area>)>,
    renaming: layers::Renaming,
    scales_typed: layers::ScalesTyped,
    /// Whether the panel "Layers" lists the map themes.
    themes_open: bool,
    theme_renaming: layers::ThemeRenaming,
    /// Places kept under names, which the project keeps.
    bookmarks: Vec<geotiffy_core::Bookmark>,
    bookmark_renaming: bookmarks::BookmarkRenaming,
    /// What was found on the site, of the panel "Findings".
    findings: findings::Listing,
    /// The file for them that the user is asked for, and whether it is one to open.
    asking_findings: Option<new_layer::MakingLayer>,
    /// Pages to print, which the project keeps.
    layouts: Vec<geotiffy_core::PrintLayout>,
    whole_map: whole_map::WholeMap,
    /// The scale bar, north arrow, grid, title and note, which the project keeps.
    decorating: decorating::Decorating,
    /// The page "Layouts", which makes them.
    designer: designer::Designer,
    crs_choice: Option<CrsChoice>,
    messages: Vec<String>,
    about: Option<About>,
    /// Whether the files that the tools write say how they were made: a switch in the settings, off unless turned on.
    pub(super) record: bool,
    /// What sizes are shown in, when the user chose it. Otherwise it follows the country of the system.
    units: Option<Measures>,
    region: Region,
    /// The page of the settings, while it is open.
    settings_page: bool,
    /// The window "About this file", while it is open.
    about_file: Option<about_file::AboutFile>,

    /// Measures in the coordinate system beside it, which is that of the map in the last frame.
    ruler: Option<(Option<Crs>, Ruler)>,
    /// What the coordinate system beside it is made for, which a basemap can show.
    world: Option<(Crs, Option<Area>)>,
    /// Whether something else than the map got the keys in the last frame.
    had_keys: bool,
    identified: Option<Identified>,
    saving: Option<Saving>,
    picturing: Option<Picturing>,
    /// Styles and tables.
    saving_files: Vec<Saving>,
    /// Depths of water, which become layers.
    writing_depths: Vec<WritingDepths>,
    /// Styles that are being loaded or looked for, with the layers they are for.
    fetching_styles: Vec<(LayerId, Job<Fetched>)>,
    /// The same for layers of points, lines and polygons.
    fetching_looks: Vec<(LayerId, Job<vectors::FetchedLook>)>,

    /// What tells which of its tiles are on the graphics card. `None` without a graphics card, as in the tests.
    scene_card: Option<scene3d::OnCard>,
    /// Models of the sea on their way, for the 3D view.
    fetching_models: Option<Job<Result<(), String>>>,
    /// How many times models have come for it.
    models_fetched: u64,
    /// The window's graphics card, which pages to print draw their maps in 3D on.
    print_card: Option<Arc<geotiffy_scene::Card>>,
    /// The panel "Table", with what is chosen in it.
    table: table::Table,
    /// Features being saved as a new file.
    saving_features: Option<selection::SavingFeatures>,
}

/// Finds out where to write, in the thread that does the work: the user chooses, or a test.
type AskWhere = Box<dyn FnOnce() -> Result<Option<PathBuf>, String> + Send>;

/// A picture of the 3D view, read from the graphics card as the next frame is drawn, and what it is saved with.
struct Picturing {
    slot: scene3d::PictureSlot,
    ask: AskWhere,
    /// The files that the map shows.
    sources: Vec<PathBuf>,
    credits: Vec<String>,
}

struct Saving {
    /// What to tell the user, or `None` when no file was chosen.
    job: Job<Result<Option<String>, String>>,
    /// The user has chosen a file, and it is being written.
    is_writing: Arc<AtomicBool>,
}

/// The depth of the water of a hollow being written to a file, which then becomes a layer.
struct WritingDepths {
    /// The file, or `None` when none was chosen.
    job: Job<Result<Option<PathBuf>, String>>,
    is_writing: Arc<AtomicBool>,
    /// What the layer of points, lines or polygons looks like.
    look: Option<VectorStyle>,
}

const PANELS: usize = 15;

/// The places of some panels among the others.
const LAYERS: usize = 0;
const RESULTS: usize = 1;
const STYLE: usize = 2;
const EXPORT: usize = 3;
const ANALYSE: usize = 4;
const CHART: usize = 5;
const EDIT: usize = 6;
const TABLE: usize = 7;
const BOOKMARKS: usize = 8;
const WHOLE_MAP: usize = 9;
const DECORATIONS: usize = 10;
const JOB: usize = 11;
const MAP_TILES: usize = 12;
const FINDINGS: usize = 13;
const PACK: usize = 14;

/// What gives up the edits of layers.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Leaving {
    Remove(LayerId),
    /// Removes a group with its layers.
    RemoveGroup(geotiffy_core::GroupId),
    Reload(LayerId),
    Close,
    /// Empties the map.
    New,
    /// Opens the project that is next in place of the map.
    OpenProject,
}

/// `None` when no file was chosen.
type ChosenPolygons = Result<Option<file_layers::ChosenFile>, String>;
type ReadPolygons = Result<Polygons, String>;

/// `None` when no file was chosen.
type Chosen = Result<Option<PathBuf>, String>;

type Opening = Result<Opened, String>;

/// `None` when no file was chosen.
type LoadedTable = Result<Option<Vec<Row>>, String>;

/// `None` when no file was chosen.
type Fetched = Result<Option<Style>, String>;

type Moved = (LayerId, Result<Position, String>);

struct Shown {
    file: LayerFile,
    overviews: Overviews,
    position: Result<Position, String>,
    has_position: bool,
    has_crs: bool,
    has_wide_blocks: bool,
    /// Of the source that the reader has now.
    version: Version,
    problem: Option<String>,
    /// Why the style kept beside the file is not used.
    style_problem: Option<String>,
    /// For a live layer: the versions of the files of its sources that it was last worked out from, `None` for one that is not
    /// on the map.
    followed: Vec<Option<u64>>,
    /// The version of the file of the heights that it was last drawn with, if any shaded it.
    shaded_with: Option<u64>,
}

enum Overviews {
    /// The file has them, or is small enough without.
    Fine,
    /// Being built, or about to be.
    Asked,
    Temporary(String),
    Missing(String),
    Old,
}

/// Why a layer has no place on the map for a moment, after the map has got another coordinate system.
const PLACING: &str = "It is being placed on the map.";

/// How far from a point or a line a click may be and still mean it, in points of the window.
const CLICK_REACH: f32 = 4.0;

/// Blocks wider than this are decoded for a whole row of tiles at once.
const WIDE: usize = 2048;

impl App {
    fn new(context: &egui::Context) -> Self {
        // A list opens as tall as `choice` lets it, where the window has room: egui first measures it within this size.
        context.all_styles_mut(|style| style.spacing.default_area_size.y = 720.0);
        look::set(context);
        App {
            map: Map::default(),
            chosen: None,
            shown: HashMap::new(),
            vectors: HashMap::new(),
            vector_jobs: Vec::new(),
            written_in: Vec::new(),
            division_is_of_vectors: false,
            pixels_per_point: 1.0,
            opening_vector: None,
            reading_table: None,
            table_dialog: None,
            listing_layers: None,
            layers_dialog: None,
            layers_waiting: VecDeque::new(),
            is_whole_view_waiting: false,
            reader: Reader::new(context),
            tiles: Tiles::default(),
            basemaps: Basemaps::new(),
            division: None,
            here: MapView::default(),
            second: None,
            drawing_other: false,
            map_bar: Rect::NOTHING,
            left_side: panels::LeftSide::default(),
            last_number: 0,
            waiting: VecDeque::new(),
            together: VecDeque::new(),
            fitting: None,
            tiles_dialog: None,
            looks_waiting: HashMap::new(),
            vector_looks_waiting: HashMap::new(),
            project_layers: VecDeque::new(),
            opening_layer: None,
            waiting_live: Vec::new(),
            project_places: HashMap::new(),
            project_groups: Vec::new(),
            waiting_shades: Vec::new(),
            ground: ground::Ground::default(),
            waiting_ground: None,
            waiting_scene: None,
            waiting_other_scene: None,
            loading_project: None,
            next_project: None,
            project: None,
            map_number: 0,
            project_question: None,
            saving_project: None,
            finding_file: None,
            recent: Vec::new(),
            folders: open_dialog::Folders::default(),
            background: background::Background::default(),
            opening: None,
            reloading: Vec::new(),
            making_live: Vec::new(),
            asking: None,
            to_build: VecDeque::new(),
            building: None,
            moving: None,
            panels: [
                Panel::with_submenus("Layers", &["Add a basemap", "New layer"])
                    .with_buttons(&["New group", "Themes"]),
                Panel::new("Results"),
                Panel::closed("Style"),
                Panel::closed("Export"),
                Panel::closed("Analyse"),
                Panel::for_chart("Chart"),
                Panel::closed("Edit"),
                Panel::for_chart("Table"),
                Panel::closed("Bookmarks"),
                Panel::closed("Whole map"),
                Panel::closed("Decorations"),
                Panel::closed("Job"),
                Panel::closed("Map tiles"),
                Panel::closed_left("Findings"),
                Panel::closed("Pack to share"),
            ],
            panels_open: [false; PANELS],
            focus: keyboard::Focus::default(),
            toggling: None,
            styling: Styling::default(),
            exporting: Exporting::new(),
            map_tiles: map_tiles::MapTiles::default(),
            packing: packing::Packing::default(),
            analysing: Analysing::new(),
            guide: guide::Guide::new(),
            starting: None,
            editing: Editor::new(),
            question: None,
            after_saving: None,
            copied_features: None,
            making_layer: None,
            saving_outlines: None,
            outlines_saved: None,
            edit_when_opened: Vec::new(),
            may_close: false,
            choosing_polygons: None,
            polygon_layers_dialog: None,
            reading_polygons: Vec::new(),
            loading_table: None,
            finding: None,
            to_find: VecDeque::new(),
            renaming: None,
            scales_typed: None,
            themes_open: false,
            theme_renaming: None,
            bookmarks: Vec::new(),
            bookmark_renaming: None,
            findings: findings::Listing::default(),
            asking_findings: None,
            layouts: Vec::new(),
            whole_map: whole_map::WholeMap::default(),
            decorating: decorating::Decorating::default(),
            designer: designer::Designer::default(),
            crs_choice: None,
            messages: Vec::new(),
            about: None,
            record: false,
            units: None,
            region: Region::of_system(),
            settings_page: false,
            about_file: None,
            ruler: None,
            world: None,
            had_keys: false,
            identified: None,
            saving: None,
            picturing: None,
            saving_files: Vec::new(),
            writing_depths: Vec::new(),
            fetching_styles: Vec::new(),
            fetching_looks: Vec::new(),
            scene_card: None,
            fetching_models: None,
            models_fetched: 0,
            print_card: None,
            table: table::Table::new(),
            saving_features: None,
        }
    }

    /// `frame` is the window itself, which the tests do not have.
    fn show(&mut self, ui: &mut Ui, frame: Option<&eframe::Frame>) {
        let context = ui.ctx().clone();
        sizes::show_in(&context, self.measures());
        let dropped = context.input(|input| {
            let files = input.raw.dropped_files.iter();
            files.map(|file| file.path().to_owned()).collect::<Vec<_>>()
        });
        self.open_together(dropped);
        #[cfg(target_os = "macos")]
        self.open_together(macos::files::take().into_iter().collect());
        self.follow_pixels(context.pixels_per_point());
        self.receive(&context);
        self.settle_chosen();
        self.prepare_ruler();

        let bar = egui::Panel::bottom("status")
            .resizable(false)
            .exact_size(status::HEIGHT)
            .show(ui, |ui| ui.max_rect())
            .inner;
        self.follow_panels(&context);
        self.show_toolbar(ui, frame);
        let window = ui.available_rect_before_wrap();
        let mut actions = Vec::new();
        let mut panels = std::mem::replace(&mut self.panels, [""; PANELS].map(Panel::new));
        if !self.panels_open[EXPORT] {
            self.exporting.making.rest();
        }
        if !self.panels_open[ANALYSE] && !self.panels_open[JOB] {
            self.analysing.computing.making.rest();
        }
        if !self.panels_open[JOB] && self.analysing.computing.making.writing.is_none() {
            self.guide.rest();
        }
        if !self.panels_open[JOB] {
            self.guide.stop_correcting();
            self.guide.settle_marks(&mut actions);
            self.editing.lend(None);
        }
        if !self.is_analysing() {
            self.analysing.rest();
        }
        if !self.panels_open[EDIT] {
            self.editing.stop_drawing();
        }
        if !self.panels_open[TABLE] {
            self.table.picking = None;
        }
        if !self.panels_open[MAP_TILES] {
            self.map_tiles.rest();
        }
        if !self.panels_open[PACK] {
            self.packing.rest();
        }
        if !self.panels_open[FINDINGS] {
            self.findings.stop_placing();
        }
        self.findings.settle(&context);
        if !self.panels_open[WHOLE_MAP] {
            self.whole_map.forget();
        }
        panels[LAYERS].submenus[0].1 = self.basemap_choices();
        panels[LAYERS].submenus[1].1 = new_layer::CHOICES.map(|(text, _)| text.to_owned()).to_vec();
        // The page "Layouts" has lists on both sides of its own.
        let least = match self.designer.is_open {
            true => designer::LEAST_WIDTH,
            false => canvas::LEAST_WIDTH,
        };
        let mut left_side = std::mem::take(&mut self.left_side);
        left_side.telling = (!self.designer.is_open && self.has_results()).then_some(RESULTS);
        left_side.make_room(ui, &panels, least, self.designer.is_open);
        panels::show_docked(ui, &mut panels, &mut left_side, &mut |index, ui| {
            self.show_panel(index, ui, &mut actions);
        });
        egui::CentralPanel::no_frame().show(ui, |ui| match self.designer.is_open {
            true => self.show_designer(ui, frame),
            false => self.show_map(ui),
        });
        self.left_side = left_side;
        panels::show_floating(&context, window, &mut panels, &mut |index, ui| {
            self.show_panel(index, ui, &mut actions);
        });
        self.panels = panels;
        if let Some(index) = self.toggling.take() {
            self.panels[index].is_open = !self.panels[index].is_open;
        }
        if let Some(job) = self.starting.take() {
            self.start_job(job);
            context.request_repaint();
        }
        match self.panels[LAYERS].chosen.take() {
            Some((0, chosen)) => {
                self.choose_basemap(chosen);
                context.request_repaint();
            }
            Some((_, chosen)) => self.ask_for_new_layer(chosen, &context, frame),
            None => {}
        }
        match self.panels[LAYERS].pressed.take() {
            Some("New group") => {
                let name = self.map.new_group_name();
                let group = self.map.add_group(name.clone());
                self.renaming = Some((geotiffy_core::Listed::Group(group), name));
            }
            Some("Themes") => self.themes_open = true,
            _ => {}
        }
        // After the map, so that it belongs to the view that is seen.
        self.show_status(
            &mut ui.new_child(egui::UiBuilder::new().max_rect(bar)),
            &mut actions,
        );

        if let Some(mut choice) = self.crs_choice.take()
            && choice.show(&context, &self.map, &mut actions)
        {
            self.crs_choice = Some(choice);
        }
        self.ask_before_leaving(&context);
        self.ask_about_project(&context);
        self.ask_about_saving_features(&context);
        self.show_table_dialog(&context);
        self.show_layers_dialog(&context);
        self.show_tiles_dialog(&context);
        self.show_polygon_layers_dialog(&context);
        self.show_about(&context);
        self.show_settings_page(&context);
        self.show_about_file(&context);
        self.show_basemap_windows(&context);
        // Before those for edits, which would take it for theirs.
        self.save_project_by_key(true, &context, frame);
        actions.extend(self.editing_key(&context));
        actions.extend(self.feature_editing_key(&context));
        self.save_project_by_key(false, &context, frame);
        self.use_clipboard(&context);
        for action in actions {
            self.act(action, &context, frame);
        }
        self.ask_for_map_tiles(&context, frame);
        self.ask_for_pack(&context, frame);
        if context.input(|input| input.modifiers.command && input.key_pressed(Key::O)) {
            self.ask_for_files(&context, frame);
        }
        self.focus.settle(&context);
        self.had_keys = context
            .memory(|memory| memory.focused().is_some() || memory.top_modal_layer().is_some())
            || egui::Popup::is_any_open(&context);
    }

    /// What was opened or closed in the last frame.
    fn follow_panels(&mut self, context: &egui::Context) {
        let were_open = self.panels_open;
        // At the start those that are always open are no news.
        let is_first = !were_open[LAYERS];
        self.panels_open = self.panels.each_ref().map(|panel| panel.is_open);
        let opener = self.focus.opener(context);
        for (panel, was_open) in self.panels.iter_mut().zip(were_open) {
            match (was_open, panel.is_open) {
                (false, true) if !is_first => {
                    panel.opened(opener);
                    if panel.place == panels::Place::Left {
                        self.left_side.open();
                    }
                }
                (true, false) => panel.closed_again(context),
                _ => {}
            }
        }
    }

    /// Whether Escape, Enter and Backspace are for the map. A field that they end, or a list that they close, has let go of them
    /// by the time the map is drawn, so it counts who had them in the last frame too.
    fn map_has_keys(&self, context: &egui::Context) -> bool {
        !self.drawing_other && !self.had_keys && context.memory(|memory| memory.focused().is_none())
    }

    /// The panels "Analyse" and "Job" use the same tools, so only one of them is open.
    fn open_analysis(&mut self) {
        self.panels[ANALYSE].is_open = true;
        self.panels[JOB].is_open = false;
    }

    fn start_job(&mut self, job: guide::SurveyJob) {
        self.guide.start(job);
        self.panels[JOB].is_open = true;
        for panel in [ANALYSE, CHART] {
            self.panels[panel].is_open = false;
        }
        // Jobs work on the map.
        self.designer.is_open = false;
    }

    /// Chooses a layer that the user opened. Those of a project come one by one, and none of them is meant.
    fn choose_opened(&mut self, layer: LayerId, file: &Path) {
        if self.opening_layer.is_none() {
            self.chosen = Some(layer);
            let mut layers = self.map.layers().iter();
            let is_raster =
                layers.any(|it| it.id() == layer && matches!(it.data, LayerData::Raster(_)));
            self.analysing.opened(layer, file);
            self.guide.opened(layer, is_raster, file);
            while let Some(replaced) = self.guide.take_replaced() {
                if self.map.layer(replaced).is_some() {
                    self.remove_chosen(replaced);
                }
            }
        }
    }

    /// Chooses the topmost layer with a style when none is, as after opening a project, so that its buttons are seen.
    fn settle_chosen(&mut self) {
        if self.chosen.is_none() && !self.is_opening_project() {
            let has_style =
                |layer: &&Layer| matches!(layer.data, LayerData::Raster(_) | LayerData::Vector(_));
            let layer = self.map.layers().iter().find(has_style);
            self.chosen = layer.map(|layer| layer.id());
        }
    }

    fn show_panel(&mut self, index: usize, ui: &mut Ui, actions: &mut Vec<Action>) {
        match index {
            RESULTS => return self.show_results(ui, actions),
            STYLE => {
                let finding = self.finding.iter().map(|(layer, _)| layer);
                let finding: Vec<_> = finding
                    .chain(self.to_find.iter().map(|(it, _)| it))
                    .collect();
                let shown = &self.shown;
                let file = |layer| {
                    shown
                        .get(&layer)
                        .map(|it| (it.file.clone(), it.version.file))
                };
                return self.styling.show(
                    ui,
                    (&self.map, &mut self.chosen),
                    (&self.vectors, &self.here.labels),
                    (&finding, &file),
                    actions,
                );
            }
            EXPORT => {
                let rasters = candidates(&self.map, &self.shown, self.ground.layer());
                let polygons = polygon_layers(&self.map, &self.vectors);
                let around = Around {
                    map: self.map.crs(),
                    view: self.here.view.map(|view| view.area(self.here.canvas)),
                    polygons: &polygons,
                    points: &[],
                    lines: &[],
                    rasters: &rasters,
                };
                let was_drawing = self.exporting.making.is_drawing();
                self.exporting.show(ui, &rasters, around, actions);
                if !was_drawing && self.exporting.making.is_drawing() {
                    self.stop_drawing_but(Some(EXPORT));
                }
                return;
            }
            ANALYSE => {
                let rasters = candidates(&self.map, &self.shown, self.ground.layer());
                let polygons = polygon_layers(&self.map, &self.vectors);
                let points = point_layers(&self.map, &self.vectors);
                let lines = line_layers(&self.map, &self.vectors);
                let around = Around {
                    map: self.map.crs(),
                    view: self.here.view.map(|view| view.area(self.here.canvas)),
                    polygons: &polygons,
                    points: &points,
                    lines: &lines,
                    rasters: &rasters,
                };
                self.analysing.downloads = (self.models_fetched, self.fetching_models.is_some());
                let features = shaping::feature_layers(&self.map, &self.vectors);
                let making = (self.saving_features.as_ref()).and_then(|saving| saving.making());
                let was_drawing = self.analysing.computing.making.is_drawing();
                (self.analysing).show(ui, &rasters, (&features, making), around, actions);
                if !was_drawing && self.analysing.computing.making.is_drawing() {
                    self.stop_drawing_but(Some(ANALYSE));
                }
                return;
            }
            JOB => {
                let rasters = candidates(&self.map, &self.shown, self.ground.layer());
                let polygons = polygon_layers(&self.map, &self.vectors);
                let points = point_layers(&self.map, &self.vectors);
                let around = Around {
                    map: self.map.crs(),
                    view: self.here.view.map(|view| view.area(self.here.canvas)),
                    polygons: &polygons,
                    points: &points,
                    lines: &[],
                    rasters: &rasters,
                };
                let marks = self.guide.correcting();
                let blocked = marks.and_then(|marks| self.why_not_to_edit(marks));
                let on_map = self.guide.is_page().then(|| self.on_map());
                let took_map = self.editing.has_lent() || self.guide.sets_drains();
                let tools = (&mut self.analysing, &mut self.editing);
                let job = (blocked.as_deref(), on_map.as_ref());
                (self.guide).show(ui, tools, job, around, actions);
                if !took_map && (self.editing.has_lent() || self.guide.sets_drains()) {
                    self.stop_drawing_but(Some(JOB));
                }
                return;
            }
            EDIT => return self.show_editor(ui, actions),
            BOOKMARKS => return self.show_bookmarks(ui),
            WHOLE_MAP => return self.show_whole_map(ui),
            DECORATIONS => return self.show_decorations(ui),
            MAP_TILES => return self.show_map_tiles(ui),
            PACK => return self.show_packing(ui),
            FINDINGS => {
                let crs = self.shown_crs().cloned();
                let has_map = self.here.view.is_some() || self.here.scene.is_some();
                let took_map = self.findings.takes_click();
                (self.findings).show(ui, crs.as_ref(), has_map, actions);
                if !took_map && self.findings.takes_click() {
                    self.stop_drawing_but(Some(FINDINGS));
                }
                return;
            }
            TABLE => {
                let was_picking = self.table.is_picking();
                (self.table).show(ui, &self.map, &mut self.vectors, actions);
                if !was_picking && self.table.is_picking() {
                    self.stop_drawing_but(Some(TABLE));
                }
                return;
            }
            CHART => {
                let rasters = candidates(&self.map, &self.shown, self.ground.layer());
                return self.analysing.show_chart(ui, &rasters);
            }
            _ => {}
        }
        let name = |file: &Path| {
            let name = file.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        let opening = self.opening.iter().map(|(file, _)| file.as_path());
        let opening = opening.chain(self.opening_vector.iter().map(|it| it.file.as_path()));
        let of_project = (self.project_layers.iter()).filter_map(|queued| queued.layer.file());
        let lent = self.lent_styles();
        let scale = self.scale_now();
        layers::Panel {
            lent,
            scale,
            scales_typed: &mut self.scales_typed,
            themes_open: &mut self.themes_open,
            theme_renaming: &mut self.theme_renaming,
            layouts: &mut self.layouts,
            view_themes: std::iter::once(&mut self.here.theme)
                .chain(self.second.as_mut().map(|second| &mut second.other.theme))
                .collect(),
            opening: opening
                .chain(of_project)
                .chain(self.waiting.iter().map(PathBuf::as_path))
                .map(name)
                .collect(),
            map: &mut self.map,
            chosen: &mut self.chosen,
            shown: &self.shown,
            ground: &self.ground,
            vectors: &self.vectors,
            basemaps: &self.basemaps,
            building: self.building.as_ref(),
            editing: &self.editing,
            renaming: &mut self.renaming,
            actions,
        }
        .show(ui);
    }

    /// Whether a panel is open that shows what the analysis finds.
    fn is_analysing(&self) -> bool {
        self.panels_open[ANALYSE] || self.panels_open[JOB] || self.panels_open[CHART]
    }

    /// Whether the panel "Results" has more to show than how to get one.
    fn has_results(&self) -> bool {
        self.analysing.summing.has_results()
            || (self.here.measuring.is_some() && self.here.measured.is_some())
            || self.identified.is_some()
    }

    fn show_results(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        if self.analysing.summing.has_results() {
            let rasters = candidates(&self.map, &self.shown, self.ground.layer());
            (self.analysing.summing).show_results(ui, &rasters, actions);
            ui.separator();
        }
        let measured = self
            .here
            .measuring
            .as_ref()
            .zip(self.here.measured.as_ref());
        if let Some((measuring, measured)) = measured {
            measuring::show(ui, measuring, measured);
        }
        if let Some(identified) = &self.identified {
            if measured.is_some() {
                ui.separator();
            }
            let compared = (self.here.comparing.as_ref()).map(|it| [it.left, it.right]);
            identified.show(ui, &self.map, compared);
        } else if measured.is_none() {
            let hint = match self.map.layers().is_empty() {
                true => "Nothing to show yet.",
                false => "Click on the map to see the values there.",
            };
            ui.weak(hint);
        }
    }

    /// How many times smaller than the earth the map is shown now: in the middle of the flat map, or where the camera of
    /// the 3D view looks. `None` on a map without a place on the earth.
    pub(super) fn scale_now(&self) -> Option<f64> {
        let ruler = &self.ruler.as_ref()?.1;
        let (place, units) = match &self.here.scene {
            Some(scene) => {
                let camera = scene.camera;
                let units = (scene.in_sight.as_ref())?.scale_at(
                    self.here.canvas,
                    camera.target,
                    camera.height,
                );
                (camera.target, units)
            }
            None => (self.here.view?.centre, self.here.view?.scale),
        };
        if let Some(KnownScale(known_place, known_units, scale)) = self.here.scale.get()
            && (known_place, known_units) == (place, units)
        {
            return scale;
        }
        let scale = ruler.scale(place, units);
        self.here.scale.set(Some(KnownScale(place, units, scale)));
        scale
    }

    fn show_status(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let ruler = self.ruler.as_ref().map(|(_, ruler)| ruler);
        // The view under the pointer.
        let pointed = match &self.second {
            Some(second) if self.here.pointer.is_none() && second.other.pointer.is_some() => {
                &second.other
            }
            _ => &self.here,
        };
        let status = status::Status {
            pointer: pointed.pointer,
            height: (pointed.scene.as_ref())
                .and_then(|scene| scene.pointed.map(|(_, height)| height)),
            view: pointed.view,
            crs: self.shown_crs(),
            ruler,
            scale: self.scale_now(),
        };
        status.show(ui, actions);
    }

    fn prepare_ruler(&mut self) {
        let is_ready =
            (self.ruler.as_ref()).is_some_and(|(crs, _)| crs.as_ref() == self.shown_crs());
        if !is_ready {
            let crs = self.shown_crs().cloned();
            // A system that is incomplete has no place on the earth: then the map is flat.
            let ruler = Ruler::new(crs.as_ref()).or_else(|_| Ruler::new(None));
            self.ruler = ruler.ok().map(|ruler| (crs, ruler));
            self.here.scale.set(None);
            if let Some(second) = &self.second {
                second.other.scale.set(None);
            }
        }
        let has_basemap =
            |layer: &geotiffy_core::Layer| matches!(layer.data, LayerData::Basemap(_));
        let crs = self.shown_crs().cloned();
        if self.map.layers().iter().any(has_basemap)
            && self.world.as_ref().map(|(known, _)| known) != crs.as_ref()
        {
            self.world = crs.map(|crs| {
                let extent = crs.extent();
                (crs, extent)
            });
        }
    }

    /// Takes in what the threads have finished, and starts what is next.
    fn receive(&mut self, context: &egui::Context) {
        let reader = &self.reader;
        let other = (self.second.iter_mut()).filter_map(|second| second.other.scene.as_mut());
        let mut scenes: Vec<&mut scene3d::Scene> =
            self.here.scene.iter_mut().chain(other).collect();
        // Those of a 3D view go to its scene, which takes those of the layers it shows.
        let next = || loop {
            let drawn = reader.next_drawn()?;
            let look = drawn.key.look;
            match scenes
                .iter_mut()
                .find(|scene| look == Look::View(scene.number))
            {
                Some(scene) => {
                    if scene.uses(drawn.key.layer) {
                        scene.take(drawn);
                    }
                }
                _ => return Some(drawn),
            }
        };
        let news = self.tiles.take(context, next, |layer| {
            let raster = self.shown.get(&layer).map(|shown| shown.version);
            raster.or_else(|| self.vectors.get(&layer).map(|shown| shown.version))
        });
        for (layer, problem) in news.problems {
            if let Some(shown) = self.shown.get_mut(&layer) {
                let problem = || format!("Part of it cannot be read: {problem}");
                shown.problem.get_or_insert_with(problem);
            } else if let Some(shown) = self.vectors.get_mut(&layer) {
                let problem = || format!("Part of it cannot be drawn: {problem}");
                shown.problem.get_or_insert_with(problem);
            }
        }
        if news.has_more {
            context.request_repaint();
        }
        self.basemaps.receive(context);
        self.receive_map_tiles();
        self.receive_pack();
        self.receive_moved(context);
        self.receive_reloaded(context);
        self.receive_live(context);
        self.receive_vector_jobs(context);
        self.receive_saved_features(context);
        self.receive_new_layer();
        self.receive_outlines();
        self.receive_overviews(context);
        self.receive_edits(context);
        self.receive_feature_edits(context);
        self.receive_styles(context);
        self.receive_findings();
        self.findings.receive_photos(context);
        self.receive_ranges(context);
        self.receive_made(context);
        self.receive_projects(context);
        self.give_up_unwanted_project();
        self.take_waiting_ground();
        self.start_waiting_scene();
        self.receive_found_file();
        // After all that can change a file.
        self.follow_sources(context);
        self.follow_shades();
        self.follow_ground();
        self.analysing.summing.receive(context);
        if self.is_analysing() {
            let rasters = candidates(&self.map, &self.shown, self.ground.layer());
            (self.analysing).ask(context, &rasters, self.map.crs());
        }
        if let Some(identified) = &mut self.identified {
            identified.receive();
        }
        self.receive_picture(context);
        if let Some(saving) = self.saving.take() {
            match saving.job.result() {
                None => self.saving = Some(saving),
                Some(Some(Ok(message))) => self.messages.extend(message),
                Some(Some(Err(message))) => self.messages.push(message),
                Some(None) => self
                    .messages
                    .push("Saving the picture stopped unexpectedly".into()),
            }
        }

        if let Some(job) = self.asking.take() {
            match job.result() {
                None => self.asking = Some(job),
                Some(Some(Ok(files))) => self.open_together(files),
                Some(Some(Err(message))) => self.messages.push(message),
                Some(None) => self
                    .messages
                    .push("The file dialog stopped unexpectedly".into()),
            }
        }
        if let Some((file, job)) = self.opening.take() {
            let failed = match job.result() {
                None => {
                    self.opening = Some((file.clone(), job));
                    None
                }
                Some(Some(Ok(opened))) => {
                    let added = self.add(opened, context);
                    match self.opening_layer.take() {
                        Some(queued) => self.opened_queued(queued, Some(added)),
                        None if self.guide.is_own_file(&file) => {}
                        None => self.opened(&file),
                    }
                    None
                }
                Some(Some(Err(message))) => Some(message),
                Some(None) => Some(format!("Opening {} stopped unexpectedly", file.display())),
            };
            match (failed, self.opening_layer.take()) {
                // A layer of a project keeps its place.
                (Some(message), Some(queued)) => self.not_opened(queued, message),
                (Some(message), None) => {
                    self.forget(&file);
                    self.messages.push(message);
                }
                (None, queued) => self.opening_layer = queued,
            }
        }
        self.receive_opened_vector(context);
        self.receive_table();
        self.receive_layers(context);
        self.receive_fitting();
        // While the map moves to another coordinate system, a new layer would be placed in the old one. A project replaces
        // the map, so what comes after it waits.
        let is_free = self.opening.is_none()
            && self.opening_vector.is_none()
            && self.reading_table.is_none()
            && self.table_dialog.is_none()
            && self.listing_layers.is_none()
            && self.layers_dialog.is_none()
            && !self.is_fitting()
            && self.moving.is_none()
            && self.loading_project.is_none()
            && self.next_project.is_none();
        if !is_free {
            return;
        }
        if self.layers_waiting.is_empty() && std::mem::take(&mut self.is_whole_view_waiting) {
            self.each_view(|app| app.here.view = None);
        }
        if let Some(queued) = self.project_layers.pop_front() {
            self.open_queued(queued, context);
        } else if !self.waiting_live.is_empty() {
            self.give_up_waiting_live();
        } else if let Some((file, part)) = self.layers_waiting.pop_front() {
            match part {
                file_layers::Part::Layer(layer) => {
                    self.open_vector(file, None, None, Some(layer), context);
                }
                file_layers::Part::Raster(raster) => self.open_raster(file, Some(raster), context),
            }
        } else if let Some(file) = self.waiting.pop_front() {
            if Project::is_project(&file) {
                return self.load_project(file, context);
            }
            if PointTable::is_named_so(&file) {
                return self.ask_about_table(file, context);
            }
            if Features::is_named_so(&file) {
                return self.list_layers(file, context);
            }
            self.open_raster(file, None, context);
        } else if let Some(files) = self.together.pop_front() {
            self.start_fitting(files, context);
        }
    }

    /// Starts opening a raster: the one of this name, in a file that holds several.
    fn open_raster(&mut self, file: PathBuf, layer: Option<String>, context: &egui::Context) {
        let (path, map) = (file.clone(), self.crs_for_a_raster());
        let look = self.looks_waiting.remove(&file);
        let job = Job::start(context, move || {
            jobs::open(&LayerFile::of(path, layer), map.as_ref(), look.as_ref())
        });
        self.opening = Some((file, job));
    }

    fn receive_reloaded(&mut self, context: &egui::Context) {
        let mut finished = Vec::new();
        self.reloading.retain(|(layer, job)| match job.result() {
            None => true,
            Some(result) => {
                finished.push((*layer, result));
                false
            }
        });
        for (layer, result) in finished {
            match result.unwrap_or_else(|| Err("Opening it stopped unexpectedly".into())) {
                Ok(opened) => {
                    self.analysing.forget(layer);
                    self.refresh(layer, opened, context);
                }
                Err(message) => {
                    if let Some(shown) = self.shown.get_mut(&layer) {
                        shown.problem = Some(message);
                    }
                }
            }
        }
    }

    /// What a live layer is worked out from. `None` for any other layer.
    fn live_of(&self, layer: LayerId) -> Option<LiveOf> {
        match &self.map.layer(layer)?.data {
            LayerData::Raster(raster) => raster.live.clone(),
            _ => None,
        }
    }

    /// The versions of the files of the sources of a live layer, as they are now. One that stops being shown gets a new one
    /// too.
    fn versions_of(&self, live: &LiveOf) -> Vec<Option<u64>> {
        let version = |(_, source): &(String, LayerId)| Some(self.shown.get(source)?.version.file);
        live.sources.iter().map(version).collect()
    }

    /// Starts working out a new live layer, which is added to the map once it is ready.
    fn add_live(
        &mut self,
        live: LiveOf,
        name: String,
        style: Option<Style>,
        context: &egui::Context,
    ) {
        let files = live
            .sources
            .iter()
            .map(|(_, source)| self.shown.get(source));
        let Some(files) = files
            .map(|it| Some(it?.file.clone()))
            .collect::<Option<Vec<_>>>()
        else {
            return self.messages.push(format!(
                "{name} cannot be worked out: a layer that it reads has been removed."
            ));
        };
        let map = self.crs_for_a_raster();
        let (asked, called) = (live.clone(), name.clone());
        let job = Job::start(context, move || {
            jobs::open_live(&asked, &called, files, map.as_ref(), style.as_ref())
        });
        let followed = self.versions_of(&live);
        self.making_live.push((live, followed, name, job));
    }

    fn receive_live(&mut self, context: &egui::Context) {
        let mut finished = Vec::new();
        self.making_live
            .retain_mut(|(live, followed, name, job)| match job.result() {
                None => true,
                Some(result) => {
                    let followed = std::mem::take(followed);
                    finished.push((live.clone(), followed, std::mem::take(name), result));
                    false
                }
            });
        for (live, followed, name, result) in finished {
            match result.unwrap_or_else(|| Err("working it out stopped unexpectedly".into())) {
                Ok(opened) => {
                    let layer = self.add(opened, context);
                    if let Some(added) = self.map.layer_mut(layer) {
                        added.name = name;
                        if let LayerData::Raster(raster) = &mut added.data {
                            raster.live = Some(live);
                        }
                    }
                    if let Some(shown) = self.shown.get_mut(&layer) {
                        shown.followed = followed;
                    }
                }
                Err(message) => self
                    .messages
                    .push(format!("{name} cannot be shown: {message}")),
            }
        }
    }

    /// Works out a live layer again when a file that it reads has changed, as by an edit, or is gone.
    fn follow_sources(&mut self, context: &egui::Context) {
        let lives = self
            .map
            .layers()
            .iter()
            .filter_map(|layer| match &layer.data {
                LayerData::Raster(raster) => Some((layer.id(), raster.live.clone()?)),
                _ => None,
            });
        let lives: Vec<(LayerId, LiveOf)> = lives.collect();
        for (layer, live) in lives {
            let now = self.versions_of(&live);
            if let Some(shown) = self.shown.get_mut(&layer)
                && shown.followed != now
            {
                shown.followed = now;
                self.work_out_again(layer, live, context);
            }
        }
    }

    /// Every live layer is worked out from its sources as they are now, or is being so.
    #[cfg(test)]
    fn follows_sources(&self) -> bool {
        (self.map.layers().iter()).all(|layer| match (&layer.data, self.shown.get(&layer.id())) {
            (LayerData::Raster(raster), Some(shown)) => {
                (raster.live.as_ref()).is_none_or(|live| shown.followed == self.versions_of(live))
            }
            _ => true,
        })
    }

    /// From the files of its sources as they are now. A live layer that one is missing from is not shown, and says why.
    fn work_out_again(&mut self, layer: LayerId, live: LiveOf, context: &egui::Context) {
        let files = live.sources.iter().map(|(name, source)| {
            let shown = self
                .shown
                .get(source)
                .filter(|shown| shown.position.is_ok());
            shown.map(|shown| shown.file.clone()).ok_or(name)
        });
        let files: Result<Vec<LayerFile>, &String> = files.collect();
        let files = match files {
            Ok(files) => files,
            Err(name) => {
                let why = format!("{name}, which it is worked out from, is not on the map");
                self.reloading.retain(|(other, _)| *other != layer);
                if let Some(shown) = self.shown.get_mut(&layer) {
                    shown.position = Err(why);
                }
                // Those that read this one follow.
                return self.read_anew(layer);
            }
        };
        let (map, style) = (self.map.crs().cloned(), self.style(layer).cloned());
        let name = (self.map.layer(layer)).map_or_else(String::new, |it| it.name.clone());
        let job = Job::start(context, move || {
            jobs::open_live(&live, &name, files, map.as_ref(), style.as_ref())
        });
        self.reloading.retain(|(other, _)| *other != layer);
        self.reloading.push((layer, job));
    }

    fn receive_overviews(&mut self, context: &egui::Context) {
        if let Some(build) = self.building.take() {
            match build.job.result() {
                None => self.building = Some(build),
                Some(Some(Built::Done(opened))) => {
                    for layer in self.with_same_file(build.layer) {
                        self.editing.forget_unedited(layer);
                    }
                    self.refresh(build.layer, *opened, context);
                }
                Some(Some(Built::Stopped)) => {
                    self.go_without(build.layer, "building them was stopped".into());
                }
                Some(Some(Built::Failed(message))) => self.go_without(build.layer, message),
                Some(None) => {
                    self.go_without(build.layer, "building them stopped unexpectedly".into());
                }
            }
        }
        while self.building.is_none()
            && let Some((layer, replace)) = self.to_build.pop_front()
        {
            if let Some(shown) = self.shown.get(&layer) {
                let (file, map) = (shown.file.clone(), self.map.crs().cloned());
                let style = self.style(layer).cloned();
                let closing = Closing {
                    closer: self.reader.closer(),
                    layers: self.closed_with(layer),
                };
                let build = Build::start(context, layer, file, replace, map, style, closing);
                self.building = Some(build);
            }
        }
    }

    fn go_without(&mut self, layer: LayerId, reason: String) {
        if let Some(shown) = self.shown.get_mut(&layer) {
            shown.overviews = Overviews::Missing(reason);
            // The layer may have been taken from the reader, to replace what is beside the file.
            self.read_anew(layer);
        }
    }

    fn receive_moved(&mut self, context: &egui::Context) {
        let Some((crs, job)) = self.moving.take() else {
            return;
        };
        match job.result() {
            None => self.moving = Some((crs, job)),
            Some(None) => self
                .messages
                .push("Changing the coordinate system stopped unexpectedly".into()),
            Some(Some(positions)) => {
                let old = self.shown_crs().cloned();
                self.map.set_crs(Some(crs.clone()));
                self.tiles.clear();
                self.division = None;
                let mut others: Vec<LayerId> = self.shown.keys().copied().collect();
                for (layer, position) in positions {
                    if let Some(shown) = self.shown.get_mut(&layer) {
                        shown.position = position;
                        self.read_anew(layer);
                        others.retain(|other| *other != layer);
                    }
                }
                // Those that were added meanwhile.
                for layer in others {
                    if let Some(shown) = self.shown.get_mut(&layer) {
                        shown.position = Err(PLACING.into());
                        self.read_anew(layer);
                    }
                    self.reload(layer, context);
                }
                self.place_vectors_again(context);
                self.follow_crs(old, &crs, context);
            }
        }
    }

    /// Takes the view, and what was drawn or clicked on the map, from the coordinate system that the map was shown in to
    /// the one it has now.
    fn follow_crs(&mut self, old: Option<Crs>, crs: &Crs, context: &egui::Context) {
        self.each_view(|app| {
            if let (Some(old), Some(measuring)) = (&old, &mut app.here.measuring) {
                measuring.move_to(old, crs);
            }
            app.here.view = app
                .here
                .view
                .and_then(|view| view.moved(old.as_ref()?, crs));
            app.here.history = History::default();
        });
        if let Some(old) = &old {
            for maker in Maker::ALL {
                if let Some(drawing) = &mut self.making(maker).drawing {
                    drawing.move_to(old, crs);
                }
            }
            if let Some(drawing) = &mut self.editing.drawing {
                drawing.move_to(old, crs);
            }
            if let Some(drawing) = &mut self.analysing.drawing {
                drawing.move_to(old, crs);
            }
            self.analysing.summing.areas.move_to(old, crs);
            let identified = self.identified.take();
            self.identified = identified.and_then(|it| it.moved(old, crs));
        }
        // Without a view, the scale at which the place was clicked has no meaning in the new system.
        if self.here.view.is_none() {
            self.identified = None;
        }
        if let Some((identified, view)) = self.identified.as_mut().zip(self.here.view) {
            identified.name_place(view.scale);
        }
        context.request_repaint();
    }

    /// The coordinate system to place a raster in that is about to be opened. `None` while a vector layer set that of the
    /// map: a raster that has one replaces it, and so lies at its own coordinates.
    fn crs_for_a_raster(&self) -> Option<Crs> {
        match self.map.will_follow_a_raster() {
            true => None,
            false => self.map.crs().cloned(),
        }
    }

    /// Adds a file that has been opened as a layer.
    fn add(&mut self, opened: Opened, context: &egui::Context) -> LayerId {
        let (info, style) = (opened.info.clone(), opened.style.clone());
        let mut file = opened.file.clone();
        if let Some(other) = (self.shown.values()).find(|it| it.file.is_same_file(&file)) {
            file.share_gate(&other.file);
        }
        // A raster of a file that holds several goes by its own name, as the layers of such a file do.
        let name = match &info.layer {
            Some(layer) => layer.clone(),
            // The name of a folder has no ending.
            None if file.tiled().is_some() => file.file_name(),
            None => (info.path.file_stem().unwrap_or_default())
                .to_string_lossy()
                .into_owned(),
        };
        // The raster sets the system of a map that held only basemaps, so what was seen before has no meaning in it. A
        // project brings its own view.
        if self.map.crs().is_none() && basemaps::is_bare(&self.map) && self.opening_layer.is_none()
        {
            self.start_over();
        }
        let data = LayerData::Raster(Box::new(RasterLayer {
            info,
            style,
            live: None,
        }));
        let before = self.map.crs().cloned();
        let shown_before = self.shown_crs().cloned();
        let layer = self.map.add(name, data);
        self.choose_opened(layer, file.path());
        let mut opened = Opened { file, ..opened };
        if let (Some(_), Some(now)) = (&before, self.map.crs().cloned())
            && before.as_ref() != Some(&now)
        {
            // This raster replaced what a vector layer had set. It was placed at its own coordinates, which are those of
            // the map now, and everything else follows.
            opened.map = Some(now.clone());
            self.tiles.clear();
            self.division = None;
            self.place_vectors_again(context);
            self.follow_crs(shown_before, &now, context);
        }
        if opened.info.crs.is_none() {
            // Without a coordinate system it lies at its own numbers on any map, so it is placed as the map is now.
            opened.map = self.map.crs().cloned();
        }
        let shown = Shown {
            file: opened.file.clone(),
            overviews: Overviews::Fine,
            position: opened.position.clone(),
            has_position: true,
            has_crs: true,
            has_wide_blocks: false,
            version: Version { file: 0, style: 0 },
            problem: None,
            style_problem: opened.style_problem.clone(),
            followed: Vec::new(),
            shaded_with: None,
        };
        self.shown.insert(layer, shown);
        if opened.needs_overviews {
            self.to_build.push_back((layer, false));
        }
        self.refresh(layer, opened, context);
        layer
    }

    /// Shows a layer as its file has just been found to be.
    fn refresh(&mut self, layer: LayerId, opened: Opened, context: &egui::Context) {
        // What was asked for before knows less.
        self.reloading.retain(|(other, _)| *other != layer);
        let is_asked = (self.building.as_ref()).is_some_and(|build| build.layer == layer)
            || self.to_build.iter().any(|(next, _)| *next == layer);
        // A layer that has been removed meanwhile.
        let Some(shown) = self.shown.get_mut(&layer) else {
            return;
        };
        shown.position = opened.position;
        shown.has_position = opened.has_position;
        shown.has_crs = opened.info.crs.is_some();
        let blocks = opened
            .info
            .bands
            .first()
            .map_or(0, |band| band.block_size.0);
        shown.has_wide_blocks = blocks > WIDE;
        shown.problem = None;
        shown.overviews = match (opened.file.overviews(), &shown.overviews) {
            _ if is_asked => Overviews::Asked,
            (Some(temporary), _) => Overviews::Temporary(temporary.reason.to_string()),
            _ if opened.has_old_overviews => Overviews::Old,
            _ if !opened.needs_overviews => Overviews::Fine,
            (None, Overviews::Missing(reason)) => Overviews::Missing(reason.clone()),
            _ => Overviews::Missing("the file has none".into()),
        };
        shown.file = opened.file;
        // As with a first layer. The others have no system either, so they stay where they are.
        if self.map.crs().is_none() {
            self.map.set_crs(opened.info.crs.clone());
        }
        if let Some(LayerData::Raster(raster)) = self.map.layer_mut(layer).map(|it| &mut it.data) {
            raster.info = opened.info;
            if let Err(error) = raster.style.check(&raster.info) {
                let file = raster.info.path.display();
                (self.messages).push(format!("{file} is shown in its first style again: {error}"));
                raster.style = opened.style;
            } else if !raster.style.take_ranges(&opened.style) {
                // It has changed since the file was asked.
                self.to_find.push_back((layer, None));
            }
        }
        if opened.map.as_ref() != self.map.crs() {
            // The map has got another system while the file was being opened.
            if let Some(shown) = self.shown.get_mut(&layer) {
                shown.position = Err(PLACING.into());
            }
            self.reload(layer, context);
        }
        self.read_anew(layer);
        // What was found out at the clicked place may be different now.
        if let Some(identified) = &self.identified {
            self.identify(identified.place(), identified.scale(), context);
        }
        context.request_repaint();
    }

    /// Has the reader open the file of a layer again and draw it, from what is known about it now.
    fn read_anew(&mut self, layer: LayerId) {
        self.last_number += 1;
        if let Some(shown) = self.shown.get_mut(&layer) {
            shown.version.file = self.last_number;
        }
        self.draw_anew(layer);
    }

    /// Has the reader draw a layer again in the style it has now.
    fn draw_anew(&mut self, layer: LayerId) {
        self.draw_alone_anew(layer);
        if let Some(other) = self.coloured_with(layer) {
            self.draw_alone_anew(other);
        }
    }

    fn draw_alone_anew(&mut self, layer: LayerId) {
        let Some(style) = self.drawn_style(layer) else {
            return;
        };
        let shading = self.shading_of(layer);
        let Some(shown) = self.shown.get_mut(&layer) else {
            return;
        };
        self.last_number += 1;
        shown.version.style = self.last_number;
        shown.shaded_with = shading.as_ref().map(|shading| shading.version);
        let heights_gate = (shading.as_ref()).map(|shading| shading.file.gate().clone());
        let source = shown.position.is_ok().then(|| Source {
            version: shown.version,
            what: What::Raster {
                file: shown.file.clone(),
                style: Box::new(style),
                map: self.map.crs().cloned(),
                has_wide_blocks: shown.has_wide_blocks,
                shading: shading.map(Box::new),
            },
        });
        // While the file, or that of the heights, is being replaced it stays closed. Then the layer is read anew.
        let gate = shown.file.gate().clone();
        let set = || gate.unless_shut(|| self.reader.set_source(layer, source));
        match heights_gate.filter(|heights| !Arc::ptr_eq(heights, &gate)) {
            Some(heights) => heights.unless_shut(set),
            None => set(),
        }
    }

    /// The heights that shade a layer, when they are on the map and placed.
    fn shading_of(&self, layer: LayerId) -> Option<Shading> {
        let (heights, shade) = self.map.layer(layer)?.shade?;
        let shown = (self.shown.get(&heights)).filter(|shown| shown.position.is_ok())?;
        Some(Shading {
            file: shown.file.clone(),
            version: shown.version.file,
            shade,
        })
    }

    /// Draws a shaded layer again when its heights have changed, as by an edit, or are gone.
    fn follow_shades(&mut self) {
        let layers: Vec<LayerId> = self.shown.keys().copied().collect();
        for layer in layers {
            let now = self.shading_of(layer).map(|shading| shading.version);
            if (self.shown.get(&layer)).is_some_and(|shown| shown.shaded_with != now) {
                self.draw_alone_anew(layer);
            }
        }
    }

    /// Removes a layer that the user chose, and says which layers its heights shaded.
    fn remove_chosen(&mut self, layer: LayerId) {
        let heights = (self.map.layer(layer)).map_or_else(String::new, |it| it.name.clone());
        let is_shaded = |it: &&Layer| it.shade.is_some_and(|(shading, _)| shading == layer);
        let shaded: Vec<String> = (self.map.layers().iter().filter(is_shaded))
            .map(|it| it.name.clone())
            .collect();
        self.remove(layer);
        for name in shaded {
            (self.messages).push(format!(
                "{name} is no longer shaded: {heights} was removed."
            ));
        }
    }

    fn act(&mut self, action: Action, context: &egui::Context, frame: Option<&eframe::Frame>) {
        match action {
            Action::ZoomTo(layer) => {
                if let Some(extent) = self.extent(layer) {
                    self.here.view = Some(View::of(&extent, self.here.canvas.size()));
                }
            }
            Action::ShowPlace(area, crs) => self.show_place(area, crs.as_ref()),
            Action::GoTo(place) => self.go_to(place),
            Action::AddFinding(finding, crs) => {
                if !self.panels[FINDINGS].is_open {
                    self.panels[FINDINGS].is_open = true;
                }
                self.findings.add(*finding, crs.as_ref());
            }
            Action::NewFindings | Action::OpenFindings => {
                let opens = matches!(action, Action::OpenFindings);
                let mut dialog = rfd::FileDialog::new().add_filter("GeoPackage", &["gpkg"]);
                if !opens {
                    dialog = dialog.set_file_name("findings.gpkg");
                }
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.ask_for_findings(context, move || match opens {
                    true => open_dialog::ask(dialog, "Open findings", &folders)
                        .map(|files| files.into_iter().next()),
                    false => {
                        open_dialog::ask_where_to_save(dialog, "Keep the findings in", &folders)
                    }
                });
            }
            Action::AddPhotos(by_place) => {
                let mut dialog =
                    rfd::FileDialog::new().add_filter("Photos", &["jpg", "jpeg", "png"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                let ask = move || open_dialog::ask(dialog, "Add photos", &folders);
                self.findings.ask_for_photos(context, by_place, ask);
            }
            Action::SaveFindingsReport => {
                let under = self.picture_under_findings();
                if let Some(reported) = self.findings.reported(under) {
                    self.act(Action::SaveReport(reported), context, frame);
                }
            }
            Action::SaveMarkedPhoto(photo) => {
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(saving::possible_name(&findings::marked_name(&photo)))
                    .add_filter("JPEG pictures", &["jpg", "jpeg"])
                    .add_filter("PNG pictures", &["png"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.findings.save_marked_photo(context, photo, move || {
                    open_dialog::ask_where_to_save(dialog, "Save a copy with the marks", &folders)
                });
            }
            Action::SaveFindingsTable => {
                let Some((findings, file)) = (self.findings.findings().cloned())
                    .zip(self.findings.file().map(Path::to_owned))
                else {
                    return;
                };
                let name = file.file_stem().unwrap_or_default().to_string_lossy();
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(saving::possible_name(&format!("{name}.csv")))
                    .add_filter("CSV tables", &["csv"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.write_findings_table(findings, file, context, move || {
                    open_dialog::ask_where_to_save(dialog, "Save as CSV", &folders)
                });
            }
            Action::ActualSize(layer) => self.show_actual_size(layer, context),
            Action::AboutFile(layer) => self.open_about_file(layer),
            Action::MoveRow(row, to) => {
                self.map.move_row(row, to);
            }
            Action::Ungroup(group) => self.map.ungroup(group),
            Action::SayHeights(layer, heights) => {
                if let Some(layer) = self.map.layer_mut(layer) {
                    layer.heights_from = Some(heights);
                }
            }
            Action::DownloadModels(models) => self.fetch_models(models, context),
            Action::UseTheme(theme) => {
                for (layer, style) in self.map.use_theme(&theme) {
                    match style {
                        geotiffy_core::Styled::Raster(style) => self.change_style(layer, *style),
                        geotiffy_core::Styled::Vector(style) => {
                            self.change_vector_style(layer, *style, context);
                        }
                    }
                }
            }
            Action::RemoveGroup(group) => {
                let layers = self.map.layers_in(group);
                self.leave(Leaving::RemoveGroup(group), context);
                if layers.iter().any(|layer| self.map.layer(*layer).is_none()) {
                    self.identify_again(context);
                }
            }
            Action::Remove(layer) => {
                self.leave(Leaving::Remove(layer), context);
                // What the layers that are left hold at the clicked place, of which fewer may have been told.
                if self.map.layer(layer).is_none() {
                    self.identify_again(context);
                }
            }
            Action::Reload(layer) => self.leave(Leaving::Reload(layer), context),
            Action::AddLive(live, name, style) => {
                self.add_live(*live, name, style.map(|it| *it), context);
            }
            Action::KeepPart(layer, part, band) => self.keep_part(layer, part, band),
            Action::Shade(layer, shade) => {
                if let Some(shaded) = self.map.layer_mut(layer) {
                    shaded.shade = shade;
                }
                self.draw_alone_anew(layer);
            }
            Action::BuildAgain(layer) => {
                if let Some(shown) = self.shown.get_mut(&layer) {
                    let replace = matches!(shown.overviews, Overviews::Old);
                    shown.overviews = Overviews::Asked;
                    self.to_build.push_back((layer, replace));
                }
            }
            Action::StopBuilding => {
                if let Some(build) = &self.building {
                    build.progress.stop();
                }
            }
            Action::GiveUpOpening => {
                self.opening = None;
                self.give_up_vector();
                if let Some(queued) = self.opening_layer.take() {
                    self.not_opened(queued, "Its opening was stopped.".into());
                }
            }
            Action::FindFile(layer) => self.find_file(layer, context, frame),
            Action::AgreeToBasemap(key) => {
                self.basemaps.agreed.insert(key);
            }
            Action::AddService(layer) => self.add_service_of(layer),
            Action::TryBasemapAgain(layer) => self.basemaps.try_again(layer),
            Action::ChooseCrs => self.crs_choice = Some(CrsChoice::new(&self.map)),
            Action::UseCrs(crs) => self.change_crs(crs, context),
            Action::ShowStyle(layer) => {
                self.chosen = Some(layer);
                self.panels[STYLE].is_open = true;
            }
            Action::ShowTable(layer) => {
                self.table.choose(layer);
                self.panels[TABLE].is_open = true;
            }
            Action::ZoomToSelected(layer) => self.zoom_to_selected(layer),
            Action::ZoomToWater => self.zoom_to_water(),
            Action::SaveFeatures(layer, only_selected) => {
                self.ask_where_to_save_features(layer, only_selected, context, frame);
            }
            Action::ChooseTable => {
                let mut dialog = rfd::FileDialog::new()
                    .add_filter("Tables", &["csv", "tsv", "txt", "gpkg"])
                    .add_filter("All files", &["*"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                (self.analysing.shaping).read_table(context, move || {
                    open_dialog::ask(dialog, "Choose a table", &folders)
                });
            }
            Action::ShowExport(layer) => {
                self.exporting.choose(layer);
                self.panels[EXPORT].is_open = true;
            }
            Action::ShowEditor(layer) => {
                self.show_editor_of(layer);
            }
            Action::StartEditingFeatures(layer) => self.start_editing_features(layer),
            Action::StopEditingFeatures(layer) => self.stop_editing_features(layer),
            Action::EditFeatures(layer, step) => self.edit_features(layer, step, context),
            Action::Edit(layer, step) => self.edit(layer, step, context),
            Action::SaveEditsAs(layer) => self.ask_where_to_save_edits(layer, context, frame),
            Action::Write(maker) => self.ask_where_to_write(maker, context, frame),
            Action::FindNotGround => self.find_not_ground(context),
            Action::OpenMarks(file, look) => {
                self.looks_waiting.insert(file.clone(), *look);
                self.waiting.push_back(file);
            }
            Action::SetVisible(layer, is_visible) => {
                if let Some(layer) = self.map.layer_mut(layer) {
                    layer.is_visible = is_visible;
                }
            }
            Action::ShowAnalysis(layer) if self.vectors.contains_key(&layer) => {
                self.analysing.choose_features(layer);
                self.open_analysis();
                self.panels[CHART].is_open = false;
            }
            Action::MakeShapes(layer, recipe, only_selected) => {
                self.ask_where_to_make_shapes((layer, recipe, only_selected), context, frame);
            }
            Action::CheckShapes(layer, only_selected) => {
                if let Some(shown) = self.vectors.get(&layer) {
                    let rows =
                        only_selected.then(|| shown.selected.rows().iter().copied().collect());
                    let features = shown.features.clone();
                    (self.analysing.shaping).check(context, layer, features, rows);
                }
            }
            Action::ShowFeature(layer, row) => {
                if let Some(shown) = self.vectors.get_mut(&layer) {
                    let count = shown.features.len();
                    shown.selected.set([row], count);
                }
                self.zoom_to_selected(layer);
            }
            Action::ShowAnalysis(layer) => {
                let rasters = candidates(&self.map, &self.shown, None);
                let raster = rasters.iter().find(|it| it.layer() == layer);
                let is_picture = raster.is_some_and(|it| it.likeness == ground::Likeness::Picture);
                self.analysing.choose(layer, is_picture);
                self.open_analysis();
                self.panels[CHART].is_open |= self.analysing.has_chart();
            }
            Action::OpenFiles => self.ask_for_files(context, frame),
            Action::StartJob(job) => self.start_job(job),
            Action::SayGround(layer) => self.ground.say(layer),
            Action::Compare(left, right) => self.compare(left, right),
            Action::ShowChart(is_open) => self.panels[CHART].is_open = is_open,
            Action::Draw => {
                self.stop_drawing_but(Some(ANALYSE));
                self.analysing.draw();
            }
            Action::CloseNumbers => self.analysing.summing.close(),
            Action::SaveTable {
                table,
                name,
                sources,
            } => self.save_table(*table, &name, sources, context, frame),
            Action::ChoosePolygons(purpose) => self.choose_polygons(purpose, context, frame),
            Action::ReadPolygons(purpose, layer) => {
                let key = layer.key();
                let job = Job::start(context, move || Polygons::of_layer(layer));
                self.reading_polygons.push((purpose, key, job));
            }
            Action::LoadTable => self.load_table(context, frame),
            Action::SaveSections(found) => {
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name("sections.dxf")
                    .add_filter("DXF drawings", &["dxf"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.write_sections(found, context, move || {
                    open_dialog::ask_where_to_save(dialog, "Save as DXF", &folders)
                });
            }
            Action::SaveOutlines => self.ask_where_to_save_outlines(context, frame),
            Action::SavePage(layout) => {
                let name = format!("{}.pdf", guide::file_name(&layout));
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(saving::possible_name(&name))
                    .add_filter("PDF files", &["pdf"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.export_page(*layout, context, move || {
                    open_dialog::ask_where_to_save(dialog, "Save as PDF", &folders)
                });
            }
            Action::OpenPage(layout) => self.open_page(*layout),
            Action::SaveReport(reported) => {
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(saving::possible_name(reported.name()))
                    .add_filter("Web pages", &["html", "htm"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.write_report(reported, context, move || {
                    open_dialog::ask_where_to_save(dialog, "Save report", &folders)
                });
            }
            Action::WriteDepths(filled) => {
                let source = filled.asked.source.file.path();
                let name = source.file_stem().unwrap_or_default().to_string_lossy();
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(saving::possible_name(&format!("{name}-water.tif")))
                    .add_filter("GeoTIFF files", &["tif", "tiff"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.write_depths(filled, context, move || {
                    open_dialog::ask_where_to_save(dialog, "Make a file", &folders)
                });
            }
            Action::WriteSeen(looked, sighting) => {
                let source = looked.asked.source.file.path();
                let name = source.file_stem().unwrap_or_default().to_string_lossy();
                let ending = match sighting {
                    Sighting::Seen => "seen",
                    Sighting::HeightNeeded => "height-needed",
                };
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(saving::possible_name(&format!("{name}-{ending}.tif")))
                    .add_filter("GeoTIFF files", &["tif", "tiff"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.write_seen(looked, sighting, context, move || {
                    open_dialog::ask_where_to_save(dialog, "Make a file", &folders)
                });
            }
            Action::WriteFlowFound(found) => {
                let source = found.asked.source.file.path();
                let name = source.file_stem().unwrap_or_default().to_string_lossy();
                let (ending, _) = found.file();
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(saving::possible_name(&format!("{name}-{ending}.gpkg")))
                    .add_filter("GeoPackage", &["gpkg"])
                    .add_filter("GeoJSON", &["geojson", "json"])
                    .add_filter("Shapefile", &["shp"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.write_flow_found(found, context, move || {
                    open_dialog::ask_where_to_save(dialog, "Make a file", &folders)
                });
            }
            Action::SavePonds => {
                let Some(name) = self.name_for_ponds() else {
                    return;
                };
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(name)
                    .add_filter("GeoPackage", &["gpkg"])
                    .add_filter("GeoJSON", &["geojson", "json"])
                    .add_filter("Shapefile", &["shp"]);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                let folders = self.folders.clone();
                self.save_ponds(context, move || {
                    open_dialog::ask_where_to_save(dialog, "Save the ponds", &folders)
                });
            }
            Action::ChangeStyle(layer, style) => self.change_style(layer, *style),
            Action::ChangeVectorStyle(layer, style) => {
                self.change_vector_style(layer, *style, context);
            }
            Action::LookAgain(layer) => self.find_ranges(layer),
            Action::UseStyle(layer, style) => self.use_style(layer, *style),
            Action::SaveStyle(layer) => {
                if !self.save_look(layer, context) {
                    self.save_style(layer, context);
                }
            }
            Action::SaveStyleAs(layer) => {
                if !self.save_look_as(layer, context, frame) {
                    self.save_style_as(layer, context, frame);
                }
            }
            Action::LoadStyle(layer) => {
                if !self.load_look(layer, context, frame) {
                    self.load_style(layer, context, frame);
                }
            }
            Action::FirstStyle(layer) => {
                if !self.first_look(layer, context)
                    && let Some(shown) = self.shown.get(&layer)
                {
                    let file = shown.file.clone();
                    let find = move || jobs::first_style(&file).map(Some);
                    self.fetching_styles
                        .push((layer, Job::start(context, find)));
                }
            }
        }
        context.request_repaint();
    }

    fn reload(&mut self, layer: LayerId, context: &egui::Context) {
        let Some(shown) = self.shown.get(&layer) else {
            return self.reload_vector(layer, context);
        };
        if let Some(live) = self.live_of(layer) {
            return self.work_out_again(layer, live, context);
        }
        let file = shown.file.clone();
        let (map, style) = (self.map.crs().cloned(), self.style(layer).cloned());
        let job = Job::start(context, move || {
            jobs::open(&file.looked_at_again()?, map.as_ref(), style.as_ref())
        });
        self.reloading.retain(|(other, _)| *other != layer);
        self.reloading.push((layer, job));
    }

    fn remove(&mut self, layer: LayerId) {
        self.editing.forget(layer);
        let old = self.shown_crs().cloned();
        let place = (self.map.layers().iter()).position(|other| other.id() == layer);
        self.map.remove(layer);
        if self.chosen == Some(layer) {
            // The one that takes its place in the list, or the last one.
            let layers = self.map.layers();
            let next = place.and_then(|place| layers.get(place).or(layers.last()));
            self.chosen = next.map(|layer| layer.id());
        }
        self.basemaps.forget(layer);
        self.shown.remove(&layer);
        self.forget_vector(layer);
        self.analysing.forget(layer);
        self.reader.set_source(layer, None);
        self.tiles.remove(layer);
        self.to_build.retain(|(other, _)| *other != layer);
        self.reloading.retain(|(other, _)| *other != layer);
        self.to_find.retain(|(other, _)| *other != layer);
        self.fetching_styles.retain(|(other, _)| *other != layer);
        self.fetching_looks.retain(|(other, _)| *other != layer);
        if self
            .finding
            .as_ref()
            .is_some_and(|(other, _)| *other == layer)
        {
            self.finding = None;
        }
        if let Some(build) = self.building.as_ref().filter(|build| build.layer == layer) {
            build.progress.stop();
        }
        if self.map.layers().is_empty() {
            self.start_over();
        } else if basemaps::is_bare(&self.map) && self.shown_crs() != old.as_ref() {
            // The basemap goes on showing the same place, in each view.
            let mut views = Vec::new();
            self.each_view(|app| {
                let view = app.here.view.zip(old.as_ref()).zip(app.shown_crs());
                views.push(view.and_then(|((view, old), new)| view.moved(old, new)));
            });
            self.start_over();
            let mut views = views.into_iter();
            self.each_view(|app| app.here.view = views.next().flatten());
        } else if !self.division_is_of_vectors
            && !self.vectors.is_empty()
            && !(self.map.layers().iter()).any(|layer| self.position(layer.id()).is_some())
        {
            // The last raster has gone and vector layers stay: the tiles no longer follow its pixels, and those of the
            // next raster are shown as they are.
            self.lay_tiles_anew();
        }
    }

    /// Forgets what belongs to the places of a map whose coordinate system is gone.
    fn start_over(&mut self) {
        self.each_view(|app| {
            app.here.view = None;
            app.here.history = History::default();
            app.here.measuring = None;
        });
        self.division = None;
        self.editing.drawing = None;
        self.analysing.drawing = None;
        self.analysing.summing.areas.clear();
        self.identified = None;
    }

    /// Gives the map another coordinate system, once every layer has found its place in it.
    fn change_crs(&mut self, crs: Crs, context: &egui::Context) {
        // The user's choice is a change to a project, also while its layers still open and would set the system.
        if let Some(current) = &mut self.project {
            current.follows_layers = false;
        }
        if self.map.crs() == Some(&crs) {
            // Chosen all the same: no raster replaces it now, and the map does not go on to another.
            self.moving = None;
            self.map.set_crs(Some(crs));
            return;
        }
        let layers: Vec<_> = (self.shown.iter())
            .map(|(layer, shown)| (*layer, shown.file.clone()))
            .collect();
        let map = crs.clone();
        let place =
            move |(layer, file): (LayerId, LayerFile)| (layer, jobs::place(&file, Some(&map)));
        let job = Job::start(context, move || layers.into_iter().map(place).collect());
        self.moving = Some((crs, job));
    }

    fn style(&self, layer: LayerId) -> Option<&Style> {
        match &self.map.layer(layer)?.data {
            LayerData::Raster(raster) => Some(&raster.style),
            _ => None,
        }
    }

    fn set_style(&mut self, layer: LayerId, style: Style) {
        if let Some(LayerData::Raster(raster)) = self.map.layer_mut(layer).map(|it| &mut it.data) {
            raster.style = style;
        }
    }

    /// Draws a layer in another style, once the ranges that it asks for have been found.
    fn change_style(&mut self, layer: LayerId, mut style: Style) {
        let Some(before) = self.style(layer) else {
            return;
        };
        // The parts of the light that its bands play belong to its file.
        if style.parts.is_empty() {
            style.parts.clone_from(&before.parts);
        }
        let has_ranges = style.take_ranges(before);
        let is_drawn = style.looks_like(before);
        self.set_style(layer, style);
        match has_ranges {
            // Only a name is different.
            true if is_drawn => {}
            true => self.draw_anew(layer),
            false => self.find_ranges(layer),
        }
    }

    /// One band of a layer plays a part of the light, and no other band of any layer plays it then. It does not change the drawing.
    fn keep_part(&mut self, layer: LayerId, part: Part, band: usize) {
        let layers: Vec<LayerId> = self.map.layers().iter().map(|it| it.id()).collect();
        for other in layers {
            if let Some(LayerData::Raster(raster)) =
                self.map.layer_mut(other).map(|it| &mut it.data)
            {
                let parts = &mut raster.style.parts;
                parts.retain(|it, number| *it != part && (other != layer || *number != band));
                if other == layer {
                    parts.insert(part, band);
                }
            }
        }
    }

    /// Gives a layer a style from elsewhere, if it suits the file.
    fn use_style(&mut self, layer: LayerId, style: Style) {
        let Some(LayerData::Raster(raster)) = self.map.layer(layer).map(|it| &it.data) else {
            return;
        };
        match style.check(&raster.info) {
            Ok(()) => self.change_style(layer, style),
            Err(error) => {
                let file = raster.info.path.display();
                self.messages
                    .push(format!("{file} keeps its style: {error}"));
            }
        }
    }

    fn receive_styles(&mut self, context: &egui::Context) {
        let mut written = Vec::new();
        self.writing_depths
            .retain_mut(|writing| match writing.job.result() {
                None => true,
                Some(result) => {
                    let stopped = || Err("Writing the file stopped unexpectedly".into());
                    written.push((result.unwrap_or_else(stopped), writing.look.take()));
                    false
                }
            });
        for (result, look) in written {
            match result {
                Ok(file) => {
                    if let (Some(file), Some(look)) = (&file, look) {
                        self.vector_looks_waiting.insert(file.clone(), look);
                    }
                    self.waiting.extend(file);
                }
                Err(problem) => self.messages.push(problem),
            }
        }
        let mut finished = Vec::new();
        self.saving_files
            .retain(|saving| match saving.job.result() {
                None => true,
                Some(result) => {
                    let stopped = || Err("Saving the file stopped unexpectedly".into());
                    finished.push(result.unwrap_or_else(stopped));
                    false
                }
            });
        for result in finished {
            self.messages.extend(result.unwrap_or_else(Some));
        }
        let mut fetched = Vec::new();
        self.fetching_styles
            .retain(|(layer, job)| match job.result() {
                None => true,
                Some(result) => {
                    let stopped = || Err("Loading the style stopped unexpectedly".into());
                    fetched.push((*layer, result.unwrap_or_else(stopped)));
                    false
                }
            });
        for (layer, result) in fetched {
            match result {
                Ok(Some(style)) => self.use_style(layer, style),
                Ok(None) => {}
                Err(message) => self.messages.push(message),
            }
        }
        self.receive_looks(context);
    }

    /// Writes the style beside the file. It is ours to replace there.
    fn save_style(&mut self, layer: LayerId, context: &egui::Context) {
        let Some(style) = self.style(layer).cloned() else {
            return;
        };
        let Some(shown) = self.shown.get_mut(&layer) else {
            return;
        };
        shown.style_problem = None;
        let (raster, beside) = (shown.file.path().to_owned(), shown.file.style_file());
        let job = Job::start(context, move || {
            let saved = beside.and_then(|file| {
                style.save(&file, &[&raster], true)?;
                Ok(file)
            });
            match saved {
                Ok(file) => Ok(Some(format!(
                    "Saved {}. The file opens in this style from now on.",
                    file.display()
                ))),
                Err(error) => Err(format!(
                    "{error}. The layer keeps its style until the window closes. To keep it, choose \"Save as\" and another folder."
                )),
            }
        });
        let is_writing = Arc::new(AtomicBool::new(true));
        self.saving_files.push(Saving { job, is_writing });
    }

    fn save_style_as(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let (Some(style), Some(shown)) = (self.style(layer).cloned(), self.shown.get(&layer))
        else {
            return;
        };
        let name = shown.file.path().file_stem().unwrap_or_default();
        let name = name.to_string_lossy();
        let dialog = style_dialog(frame).set_file_name(format!("{name}{STYLE_SUFFIX}"));
        let folders = self.folders.clone();
        let ask = move || open_dialog::ask_where_to_save(dialog, "Save the style", &folders);
        self.write_raster_style(style, context, ask);
    }

    /// `ask` finds out where to write, in the thread that does the work.
    fn write_raster_style(
        &mut self,
        style: Style,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let save = move |file: &Path, sources: &[&Path], overwrite| {
            style
                .save(file, sources, overwrite)
                .map_err(|it| it.to_string())
        };
        self.write_style(save, context, ask);
    }

    fn save_table(
        &mut self,
        table: Table,
        name: &str,
        sources: Vec<PathBuf>,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(saving::possible_name(name))
            .add_filter("CSV tables", &["csv"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.write_table(table, sources, context, move || {
            open_dialog::ask_where_to_save(dialog, "Save as CSV", &folders)
        });
    }

    /// Writes the depth of the water of a hollow, which then becomes a layer. `ask` finds out where, in the thread that does the
    /// work.
    fn write_depths(
        &mut self,
        filled: Arc<water::Filled>,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let record = self.record;
        self.write_found(
            context,
            ask,
            saving::tif_name,
            None,
            move |file, overwrite| {
                let source = filled.asked.source.file.path();
                let written = filled
                    .water
                    .write_depths(file, &[source], overwrite, record);
                written
                    .map_err(|error| format!("The depth of the water cannot be written: {error}"))
            },
        );
    }

    /// Writes what an eye sees, which then becomes a layer, as `write_depths` does.
    fn write_seen(
        &mut self,
        looked: Arc<viewshed::Looked>,
        sighting: Sighting,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let record = self.record;
        self.write_found(
            context,
            ask,
            saving::tif_name,
            None,
            move |file, overwrite| {
                let source = looked.asked.source.file.path();
                let written = (looked.viewshed).write(file, &[source], overwrite, sighting, record);
                written.map_err(|error| format!("What the eye sees cannot be written: {error}"))
            },
        );
    }

    /// Writes the way of the water from a place, or what drains to one, which then becomes a layer.
    fn write_flow_found(
        &mut self,
        found: Arc<flowing::Found>,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let (_, look) = found.file();
        let name = |chosen| saving::lines_name(chosen, LineFile::GeoPackage);
        self.write_found(context, ask, name, Some(look), move |file, overwrite| {
            found.write(file, overwrite)
        });
    }

    /// With the rain that they were found with, in the unit shown.
    fn name_for_ponds(&self) -> Option<String> {
        let found = self.analysing.standing.found()?;
        let source = found.asked.source.file.path();
        let name = source.file_stem().unwrap_or_default().to_string_lossy();
        let unit = self.measures().rain();
        let rain = found.asked.rain.map(|rain| {
            let amount = (unit.of(rain.depth) * 100.0).round() / 100.0;
            format!("-{amount}{}", unit.name)
        });
        let rain = rain.unwrap_or_default();
        Some(saving::possible_name(&format!("{name}-ponds{rain}.gpkg")))
    }

    /// Writes the ponds as polygons, which then become a layer.
    fn save_ponds(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let Some(found) = self.analysing.standing.found() else {
            return;
        };
        let write = self.analysing.standing.ponds_writer(found);
        let mut look = VectorStyle::nth(0);
        look.colour = [30, 90, 200];
        look.width = 2.0;
        let name = |chosen| saving::lines_name(chosen, LineFile::GeoPackage);
        self.write_found(context, ask, name, Some(look), write);
    }

    /// Writes what a tool found into a file named by `name`, which then becomes a layer, looking like `look` when it holds
    /// points, lines or polygons.
    fn write_found(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
        name: impl FnOnce(PathBuf) -> (PathBuf, bool) + Send + 'static,
        look: Option<VectorStyle>,
        write: impl FnOnce(&Path, bool) -> Result<(), String> + Send + 'static,
    ) {
        let is_writing = Arc::new(AtomicBool::new(false));
        let writing = is_writing.clone();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            writing.store(true, Ordering::Relaxed);
            let (file, overwrite) = name(chosen);
            write(&file, overwrite)?;
            Ok(Some(file))
        });
        self.writing_depths.push(WritingDepths {
            job,
            is_writing,
            look,
        });
    }

    /// Writes a drawing of the sections. `ask` finds out where, in the thread that does the work.
    fn write_sections(
        &mut self,
        found: Arc<sectioning::Found>,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let is_writing = Arc::new(AtomicBool::new(false));
        let writing = is_writing.clone();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            writing.store(true, Ordering::Relaxed);
            let (file, overwrite) = saving::dxf_name(chosen);
            let sources: Vec<PathBuf> = (found.asked.sources.iter())
                .map(|(source, _)| source.file.path().to_owned())
                .collect();
            let sources: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();
            let names: Vec<&str> = found.names.iter().map(String::as_str).collect();
            let written =
                (found.sections).write_drawing(&found.values, &names, &file, &sources, overwrite);
            match written {
                Ok(()) => Ok(Some(format!("Saved {}.", file.display()))),
                Err(error) => Err(format!("The sections cannot be written: {error}")),
            }
        });
        self.saving_files.push(Saving { job, is_writing });
    }

    /// Writes a report. `ask` finds out where, in the thread that does the work.
    fn write_report(
        &mut self,
        reported: Arc<dyn saving::Reporting>,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let is_writing = Arc::new(AtomicBool::new(false));
        let writing = is_writing.clone();
        let measures = sizes::measures(context);
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            writing.store(true, Ordering::Relaxed);
            let (file, overwrite) = saving::html_name(chosen);
            match reported.write(&file, measures, overwrite) {
                Ok(()) => Ok(Some(format!("Saved {}.", file.display()))),
                Err(error) => Err(format!("The report cannot be written: {error}")),
            }
        });
        self.saving_files.push(Saving { job, is_writing });
    }

    /// The topmost raster that the map shows, which lies under the findings on the map of their report.
    fn picture_under_findings(&self) -> Option<LayerFile> {
        let rasters = candidates(&self.map, &self.shown, self.ground.layer());
        let mut shown = rasters
            .into_iter()
            .filter(|it| it.is_visible && it.is_placed);
        shown.next().map(|it| it.source.file)
    }

    /// Writes the findings as a table of text. `ask` finds out where, in the thread that does the work.
    fn write_findings_table(
        &mut self,
        findings: geotiffy_core::Findings,
        source: PathBuf,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let is_writing = Arc::new(AtomicBool::new(false));
        let writing = is_writing.clone();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            writing.store(true, Ordering::Relaxed);
            let (file, overwrite) = saving::csv_name(chosen);
            match findings.save_csv(&file, &[&source], overwrite) {
                Ok(()) => Ok(Some(format!("Saved {}.", file.display()))),
                Err(error) => Err(error.to_string()),
            }
        });
        self.saving_files.push(Saving { job, is_writing });
    }

    /// `ask` finds out where to write, in the thread that does the work.
    fn write_table(
        &mut self,
        table: Table,
        sources: Vec<PathBuf>,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let is_writing = Arc::new(AtomicBool::new(false));
        let writing = is_writing.clone();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            writing.store(true, Ordering::Relaxed);
            let (file, overwrite) = saving::csv_name(chosen);
            let sources: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();
            match table.save(&file, &sources, overwrite) {
                Ok(()) => Ok(Some(format!("Saved {}.", file.display()))),
                Err(error) => Err(error.to_string()),
            }
        });
        self.saving_files.push(Saving { job, is_writing });
    }

    fn load_style(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let dialog = style_dialog(frame);
        let folders = self.folders.clone();
        let job = Job::start(context, move || {
            match open_dialog::ask(dialog, "Load a style", &folders)?.first() {
                Some(file) => Style::load(file)
                    .map(Some)
                    .map_err(|error| error.to_string()),
                None => Ok(None),
            }
        });
        self.fetching_styles.push((layer, job));
    }

    fn find_ranges(&mut self, layer: LayerId) {
        self.to_find.retain(|(other, _)| *other != layer);
        let view = self.here.view.map(|view| view.area(self.here.canvas));
        self.to_find.push_back((layer, view));
    }

    /// One layer after the other, and each in the style it has by then: the user may be dragging a slider.
    fn receive_ranges(&mut self, context: &egui::Context) {
        if let Some((layer, job)) = self.finding.take() {
            match job.result() {
                None => self.finding = Some((layer, job)),
                Some(result) => {
                    let result = result
                        .unwrap_or_else(|| Err("Finding the range stopped unexpectedly".into()));
                    match (result, self.style(layer).cloned()) {
                        (Ok(found), Some(mut style)) => {
                            let is_next = self.to_find.iter().any(|(next, _)| *next == layer);
                            if !style.take_ranges(&found) && !is_next {
                                self.find_ranges(layer);
                            }
                            self.set_style(layer, style);
                        }
                        (Err(problem), _) => {
                            if let Some(shown) = self.shown.get_mut(&layer) {
                                shown.problem = Some(problem);
                            }
                        }
                        _ => {}
                    }
                    self.draw_anew(layer);
                    context.request_repaint();
                }
            }
        }
        while self.finding.is_none()
            && let Some((layer, view)) = self.to_find.pop_front()
        {
            let (Some(shown), Some(style)) = (self.shown.get(&layer), self.style(layer).cloned())
            else {
                continue;
            };
            let (file, map) = (shown.file.clone(), self.map.crs().cloned());
            // Without its place on the map, which not every layer has, when that does not matter.
            let is_seen = |channel: &Channel| channel.within == Within::View;
            let view = view.filter(|_| style.channels().iter().any(is_seen));
            let job = Job::start(context, move || {
                jobs::find_ranges(&file, map.as_ref(), &style, view)
            });
            self.finding = Some((layer, job));
        }
    }

    /// Where a raster layer lies on the map, and how large its pixels are there.
    /// What the job "Make a page to print" knows of the map. The marks of another job are on no page.
    fn on_map(&self) -> guide::OnMap {
        let layers = self.map.layers().iter();
        let layers = layers.filter(|layer| layer.is_visible && !self.guide.is_marks(layer.id()));
        let placed = layers.filter_map(|layer| {
            let id = layer.id();
            let raster = self.position(id).map(|position| position.extent);
            let area = raster.or_else(|| self.vector_extent(id))?;
            Some((id, layer.name.clone(), area))
        });
        let project = self.project.as_ref().and_then(|it| it.file.file_stem());
        guide::OnMap {
            is_empty: self.map.layers().is_empty(),
            layers: placed.collect(),
            view: self.here.view.map(|view| view.area(self.here.canvas)),
            is_in_3d: self.here.scene.is_some(),
            crs: self.map.crs().cloned(),
            project: project.map(|stem| stem.to_string_lossy().into_owned()),
            lacking: self.lacking_edits("Pages"),
            is_saving: self.saving.is_some(),
        }
    }

    fn position(&self, layer: LayerId) -> Option<Position> {
        self.shown.get(&layer)?.position.as_ref().ok().copied()
    }

    /// The part of the map that a layer of a file covers, whatever kind of file it is.
    /// Moves the flat map so that a place of it is in sight, as near as it is now. One that is in sight stays where it is.
    fn go_to(&mut self, place: (f64, f64)) {
        let canvas = self.here.canvas;
        if let Some(view) = &mut self.here.view
            && !canvas.shrink(20.0).contains(view.to_window(canvas, place))
        {
            view.centre = place;
        }
    }

    /// Asks for the file of the findings, in a thread of its own: one to open, or the name of a new one.
    fn ask_for_findings(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        if self.asking_findings.is_none() {
            self.asking_findings = Some(Job::start(context, ask));
        }
    }

    fn receive_findings(&mut self) {
        let Some(result) = (self.asking_findings.as_ref()).and_then(|job| job.result()) else {
            return;
        };
        self.asking_findings = None;
        match result {
            Some(Ok(Some(file))) => {
                let crs = self.shown_crs().cloned();
                self.findings.keep_in(&file, crs.as_ref());
            }
            Some(Ok(None)) | None => {}
            Some(Err(problem)) => self.messages.push(problem),
        }
    }

    /// Shows an area of `crs`, and some of what lies around it.
    fn show_place(&mut self, area: Area, crs: Option<&Crs>) {
        let corners = [
            (area.west, area.south),
            (area.east, area.south),
            (area.east, area.north),
            (area.west, area.north),
        ];
        let on_map = match (crs, self.shown_crs()) {
            (Some(from), Some(to)) if from != to => match convert_points(from, to, &corners) {
                Ok(points) => points.into_iter().flatten().collect(),
                Err(error) => {
                    return self
                        .messages
                        .push(format!("The area cannot be shown: {error}"));
                }
            },
            _ => corners.to_vec(),
        };
        let Some(area) = (on_map.iter())
            .map(|&(x, y)| Area {
                west: x,
                south: y,
                east: x,
                north: y,
            })
            .reduce(|all, corner| all.with(&corner))
        else {
            return self
                .messages
                .push("The area cannot be shown on this map.".into());
        };
        let margin = area.width().max(area.height());
        let around = Area {
            west: area.west - margin,
            south: area.south - margin,
            east: area.east + margin,
            north: area.north + margin,
        };
        self.here.view = Some(View::of(&around.with_a_size(), self.here.canvas.size()));
    }

    fn extent(&self, layer: LayerId) -> Option<Area> {
        let raster = self.position(layer).map(|position| position.extent);
        raster.or_else(|| self.vector_extent(layer))
    }

    /// The part of the map that holds every layer.
    fn everything(&self) -> Option<Area> {
        (self.map.layers().iter())
            .filter_map(|layer| self.extent(layer.id()))
            .reduce(|all, extent| all.with(&extent))
            .or_else(|| basemaps::is_bare(&self.map).then(|| self.world())?)
    }

    /// What the coordinate system of the map is made for. `None` without a basemap that could show it.
    fn world(&self) -> Option<Area> {
        let (crs, extent) = self.world.as_ref()?;
        let has_basemap =
            |layer: &geotiffy_core::Layer| matches!(layer.data, LayerData::Basemap(_));
        let is_shown = Some(crs) == self.shown_crs() && self.map.layers().iter().any(has_basemap);
        extent.filter(|_| is_shown)
    }

    /// The layers that can be seen, from the top down.
    fn visible(&self) -> impl Iterator<Item = (&geotiffy_core::Layer, &Shown)> {
        let scale = self.scale_now();
        (self.map.layers().iter())
            .filter(move |layer| layer.is_seen_at(scale))
            .filter_map(|layer| Some((layer, self.shown.get(&layer.id())?)))
            .filter(|(_, shown)| shown.position.is_ok())
    }

    /// Looks up what the files hold at a place on the map.
    /// Asks again what lies at the clicked place, after the layers or their looks have changed.
    fn identify_again(&mut self, context: &egui::Context) {
        if let Some(identified) = &self.identified {
            self.identify(identified.place(), identified.scale(), context);
        }
    }

    /// `scale` is what a point of the window is on the map, which says how near to the place counts as there.
    fn identify(&mut self, place: (f64, f64), scale: f64, context: &egui::Context) {
        let layers = self.visible().map(|(layer, shown)| Asked {
            layer: layer.id(),
            file: shown.file.clone(),
        });
        let mut layers: Vec<Asked> = layers.collect();
        // The heights of the ground count though its layer is hidden, such as under a photo.
        let ground =
            (self.ground.layer()).filter(|ground| layers.iter().all(|it| it.layer != *ground));
        layers.extend(ground.and_then(|layer| {
            let file = self.shown.get(&layer)?.file.clone();
            Some(Asked { layer, file })
        }));
        // A point is hit within a few points of it and of its own size, a line within a few points and its own width.
        let asked = |layer: &geotiffy_core::Layer| {
            let LayerData::Vector(vector) = &layer.data else {
                return None;
            };
            let placed = self.vectors.get(&layer.id())?.placed.as_ref().ok()?;
            let reach = |across: f32| f64::from(CLICK_REACH + across / 2.0) * scale;
            Some(AskedFeatures {
                layer: layer.id(),
                placed: placed.clone(),
                reach: geotiffy_core::Reach {
                    points: reach(vector.style.size),
                    lines: reach(vector.style.width),
                },
            })
        };
        let shown_at = self.scale_now();
        let is_seen = |layer: &&geotiffy_core::Layer| layer.is_seen_at(shown_at);
        let vectors = (self.map.layers().iter().filter(is_seen)).filter_map(asked);
        let vectors = vectors.collect();
        let degrees = (self.ruler.as_ref()).and_then(|(_, ruler)| ruler.longitude_latitude(place));
        let map = self.map.crs().cloned();
        self.identified = Some(Identified::start(
            context, place, scale, degrees, layers, ground, vectors, map,
        ));
    }

    /// What the map shows now, to be drawn again for a picture.
    fn order(&mut self, pixels_per_point: f32) -> Option<saving::Order> {
        self.in_view_theme(|app| app.order_now(pixels_per_point))
    }

    fn order_now(&self, pixels_per_point: f32) -> Option<saving::Order> {
        let view = self.here.view?;
        let (area, width, height) = saving::frame(view, self.here.canvas.size(), pixels_per_point);
        let line = (self.here.comparing.as_ref()).and_then(|it| it.line(self.here.canvas));
        let line = line.map(|ends| ends.map(|end| view.to_map(self.here.canvas, end)));
        let part = |layer: &geotiffy_core::Layer| {
            let within = match &self.here.comparing {
                Some(comparing) => Some(comparing.part_of(layer.id(), self.here.canvas, &area)?),
                None => None,
            };
            Some(saving::Part {
                content: self.picture_content(layer, true, pixels_per_point)?,
                opacity: layer.opacity,
                within,
            })
        };
        let layers = self.map.layers().iter().rev();
        let scale = self.scale_now();
        let layers = layers.filter(|layer| layer.is_seen_at(scale));
        Some(saving::Order {
            layers: layers.filter_map(part).collect(),
            web: self.basemaps.web.clone(),
            map: self.shown_crs().cloned(),
            area,
            width,
            height,
            line,
            scale: pixels_per_point,
            decorations: self.decorating.decorations.clone(),
        })
    }

    /// How a picture draws a layer: as the view in use shows it, or else as the map does, with basemaps at the level that suits
    /// the picture.
    fn picture_content(
        &self,
        layer: &geotiffy_core::Layer,
        as_view: bool,
        pixels_per_point: f32,
    ) -> Option<saving::Content> {
        let in_view = || as_view.then(|| self.style_in_view(layer.id())).flatten();
        let content = match &layer.data {
            LayerData::Raster(_) => {
                let shown = self.shown.get(&layer.id())?;
                shown.position.as_ref().ok()?;
                let style = match in_view() {
                    Some(geotiffy_core::Styled::Raster(style)) => (**style).clone(),
                    _ => self.drawn_style(layer.id())?,
                };
                let shading = self.shading_of(layer.id());
                let shading = shading.map(|shading| Box::new((shading.file, shading.shade)));
                saving::Content::Raster(shown.file.clone(), Box::new(style), shading)
            }
            LayerData::Basemap(basemap) => {
                let hidden = (self.basemaps).hidden(layer.id(), &basemap.service, self.shown_crs());
                let (service, level) = match as_view {
                    true => {
                        let (service, level) =
                            self.basemaps.in_view(self.here.number, layer.id())?;
                        (service, Some(level))
                    }
                    false => (self.basemaps.service_of(layer.id())?, None),
                };
                hidden
                    .is_none()
                    .then_some(saving::Content::Basemap(service, level))?
            }
            LayerData::Vector(vector) => {
                let placed = self.vectors.get(&layer.id())?.placed.as_ref().ok()?;
                let style = match in_view() {
                    Some(geotiffy_core::Styled::Vector(style)) => (**style).clone(),
                    _ => vector.style.clone(),
                };
                let style = vectors::in_pixels(style, pixels_per_point);
                saving::Content::Vector(placed.clone(), style)
            }
            _ => return None,
        };
        Some(content)
    }

    fn save_picture(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        let mut dialog = rfd::FileDialog::new()
            .set_file_name("map.png")
            .add_filter("PNG pictures", &["png"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.save_picture_as(context, move || {
            let title = "Save the map as a picture";
            open_dialog::ask_where_to_save(dialog, title, &folders)
        });
    }

    /// Saves what the map shows as it is now, in 2D or in 3D. `ask` finds out where to write, in the thread that does the
    /// work.
    fn save_picture_as(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        if self.here.scene.is_some() {
            let sources = (self.shown.values())
                .map(|shown| shown.file.path().to_owned())
                .chain(self.vector_files().map(|(_, path)| path))
                .collect();
            let mut credits: Vec<String> = Vec::new();
            let scale = self.scale_now();
            for layer in self.map.layers() {
                let LayerData::Basemap(basemap) = &layer.data else {
                    continue;
                };
                let credit = &basemap.service.credit;
                let is_seen = layer.is_seen_at(scale)
                    && (self.basemaps)
                        .hidden(layer.id(), &basemap.service, self.shown_crs())
                        .is_none();
                if is_seen && !credit.is_empty() && !credits.contains(credit) {
                    credits.push(credit.clone());
                }
            }
            let Some(scene) = &mut self.here.scene else {
                return;
            };
            self.picturing = Some(Picturing {
                slot: scene.read_picture(),
                ask: Box::new(ask),
                sources,
                credits,
            });
            context.request_repaint();
            return;
        }
        let Some(order) = self.order(context.pixels_per_point()) else {
            return;
        };
        self.start_saving(
            context,
            Box::new(ask),
            saving::png_name,
            move |file, overwrite| saving::save(&order, &file, overwrite),
        );
    }

    /// Saves the picture of the 3D view once the graphics card has given it.
    fn receive_picture(&mut self, context: &egui::Context) {
        let Some(picturing) = self.picturing.take() else {
            return;
        };
        let read = (picturing.slot.lock())
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        match read {
            // Unless the map is flat again.
            None if self.here.scene.is_some() => {
                self.picturing = Some(picturing);
                context.request_repaint();
            }
            None => {}
            Some(Err(problem)) => self.messages.push(format!(
                "The 3D view cannot be read from the graphics card: {problem}"
            )),
            Some(Ok(mut picture)) => {
                // The labels, which the window writes over the frame.
                let labels = (self.here.scene.as_mut()).and_then(|scene| scene.labels_read.take());
                if let Some(labels) = labels {
                    labels.print(&mut picture.rgba);
                }
                let Picturing {
                    ask,
                    sources,
                    credits,
                    ..
                } = picturing;
                self.start_saving(context, ask, saving::png_name, move |file, overwrite| {
                    saving::save_view(&picture, &file, &sources, &credits, overwrite)
                });
            }
        }
    }

    /// Asks where to save a picture, in a thread, and saves it there with `save`, under the name that `name` makes of the
    /// one chosen.
    fn start_saving(
        &mut self,
        context: &egui::Context,
        ask: AskWhere,
        name: fn(PathBuf) -> (PathBuf, bool),
        save: impl FnOnce(PathBuf, bool) -> Result<String, String> + Send + 'static,
    ) {
        let is_writing = Arc::new(AtomicBool::new(false));
        let writing = is_writing.clone();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            writing.store(true, Ordering::Relaxed);
            let (file, overwrite) = name(chosen);
            save(file, overwrite).map(Some)
        });
        self.saving = Some(Saving { job, is_writing });
    }

    fn making(&mut self, maker: Maker) -> &mut Making {
        match maker {
            Maker::Export => &mut self.exporting.making,
            Maker::Analysis => &mut self.analysing.computing.making,
        }
    }

    fn ask_where_to_write(
        &mut self,
        maker: Maker,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(order) = self.order_for(maker) else {
            return;
        };
        let (kind, endings) = order.kind();
        let makes_tiles = order.makes_tiles();
        let title = match maker {
            Maker::Export if makes_tiles => "Name a new folder for the tiles",
            Maker::Export => "Export to a file",
            Maker::Analysis => "Write to a file",
        };
        let mut dialog = rfd::FileDialog::new().set_file_name(order.suggested_name());
        if !makes_tiles {
            dialog = dialog.add_filter(kind, endings);
        }
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        let ask = move || open_dialog::ask_where_to_save(dialog, title, &folders);
        self.write(maker, order, context, ask);
    }

    fn find_not_ground(&mut self, context: &egui::Context) {
        let Some(order) = self.order_for(Maker::Analysis) else {
            return;
        };
        match self.guide.place_for_marks(&order.suggested_name()) {
            Ok(file) => self.write(Maker::Analysis, order, context, move || Ok(Some(file))),
            Err(problem) => self.messages.push(problem),
        }
    }

    /// What the panel describes. `None` while something in it does not fit together.
    fn order_for(&mut self, maker: Maker) -> Option<making::Order> {
        let mut order = self.making(maker).order()?;
        let layers = self.map.layers().iter().filter_map(|layer| {
            let shown = self.shown.get(&layer.id())?;
            Some((layer.name.clone(), shown.file.path().to_owned()))
        });
        // Those of vector layers too: contours are written as such a file, and must not replace one that the map shows.
        order.layers = layers.chain(self.vector_files()).collect();
        order.record = self.record;
        order.measures = self.measures();
        Some(order)
    }

    /// `ask` finds out where to write, in the thread that does the work.
    fn write(
        &mut self,
        maker: Maker,
        order: making::Order,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let work = move |order: making::Order, progress: &Progress| match ask() {
            Ok(Some(chosen)) => {
                let (file, overwrite) = order.name(chosen);
                order.run(&file, overwrite, progress)
            }
            Ok(None) => Made::Nothing,
            Err(message) => Made::Failed(message),
        };
        self.making(maker).write(order, context, work);
    }

    /// The polygons that a panel takes.
    fn polygon_choice(&mut self, purpose: PolygonsFor) -> &mut PolygonChoice {
        match purpose {
            PolygonsFor::File(maker) => self.making(maker).polygons(),
            PolygonsFor::Summing => self.analysing.summing.polygons(),
            PolygonsFor::Editing => self.editing.polygons(),
        }
    }

    fn choose_polygons(
        &mut self,
        purpose: PolygonsFor,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        if self.choosing_polygons.is_some() {
            return;
        }
        // A DXF never says which coordinate system it has.
        let endings = ["geojson", "json", "shp", "gpkg", "kml", "kmz"];
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Files with polygons", &endings)
            .add_filter("All files", &["*"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        let job = Job::start(context, move || {
            match open_dialog::ask(dialog, "Choose polygons", &folders)?.first() {
                Some(file) => file_layers::ChosenFile::of(file).map(Some),
                None => Ok(None),
            }
        });
        self.choosing_polygons = Some((purpose, job));
    }

    fn load_table(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        if self.loading_table.is_some() {
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Tables", &["csv", "tsv", "txt"])
            .add_filter("All files", &["*"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.read_table(context, move || {
            open_dialog::ask(dialog, "Load a table of new values", &folders)
        });
    }

    /// `ask` finds out which file, in the thread that reads it.
    fn read_table(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Vec<PathBuf>, String> + Send + 'static,
    ) {
        let job = Job::start(context, move || match ask()?.first() {
            Some(file) => Reclassification::load(file)
                .map(Some)
                .map_err(|error| error.to_string()),
            None => Ok(None),
        });
        self.loading_table = Some(job);
    }

    fn receive_made(&mut self, context: &egui::Context) {
        self.take_models();
        if let Some((purpose, job)) = self.choosing_polygons.take() {
            match job.result() {
                None => self.choosing_polygons = Some((purpose, job)),
                Some(Some(Ok(None))) => {}
                Some(Some(Ok(Some(file_layers::ChosenFile::Polygons(polygons))))) => {
                    self.polygon_choice(purpose).file = Some(polygons);
                }
                Some(Some(Ok(Some(file_layers::ChosenFile::Layers(dialog))))) => {
                    self.polygon_layers_dialog = Some(dialog.for_panel(purpose));
                }
                Some(Some(Err(message))) => self.messages.push(message),
                Some(None) => (self.messages).push("Reading polygons stopped unexpectedly".into()),
            }
        }
        let mut read = Vec::new();
        self.reading_polygons
            .retain(|(purpose, key, job)| match job.result() {
                None => true,
                Some(result) => {
                    let result =
                        result.unwrap_or_else(|| Err("Reading them stopped unexpectedly".into()));
                    read.push((*purpose, key.clone(), result));
                    false
                }
            });
        for (purpose, key, result) in read {
            self.polygon_choice(purpose).receive(key, result);
        }
        if let Some(job) = self.loading_table.take() {
            match job.result() {
                None => self.loading_table = Some(job),
                Some(Some(Ok(rows))) => {
                    if let Some(rows) = rows {
                        self.analysing.computing.use_rows(&rows);
                    }
                }
                Some(Some(Err(message))) => self.messages.push(message),
                Some(None) => (self.messages).push("Reading a table stopped unexpectedly".into()),
            }
        }
        for maker in Maker::ALL {
            self.making(maker).foretell(context);
            let Some(writing) = self.making(maker).writing.take() else {
                continue;
            };
            let (wrote, the_work) = match maker {
                Maker::Export => ("Exported", "The export"),
                Maker::Analysis => ("Wrote", "Writing the file"),
            };
            let made = writing.job.result();
            if let (true, Some(Some(Made::Done(file, _)))) = (writing.is_conversion, &made) {
                self.analysing.converted(file);
            }
            let mut is_for_job = false;
            if maker == Maker::Analysis
                && let Some(made) = &made
            {
                is_for_job = self.guide.made(match made {
                    Some(Made::Done(file, _) | Made::Drawn(file, ..)) => Some(file.as_path()),
                    _ => None,
                });
            }
            match made {
                None => {
                    // So that the bar moves.
                    context.request_repaint_after(Duration::from_millis(100));
                    self.making(maker).writing = Some(writing);
                }
                Some(Some(Made::Done(file, told))) => {
                    if writing.is_joined {
                        self.exporting.remember_joined(file.clone());
                    }
                    let told = told.unwrap_or_else(|| format!("{wrote} {}.", file.display()));
                    if !is_for_job {
                        self.messages.push(told);
                    }
                    if let Some(look) = writing.look {
                        self.looks_waiting.insert(file.clone(), look);
                    }
                    self.waiting.push_back(file);
                }
                Some(Some(Made::Drawn(file, told, crs, look))) => {
                    self.messages.push(told);
                    self.written_in.retain(|(written, _)| *written != file);
                    self.written_in.extend(crs.map(|crs| (file.clone(), crs)));
                    if let Some(look) = look {
                        self.vector_looks_waiting.insert(file.clone(), look);
                    }
                    self.waiting.push_back(file);
                }
                Some(Some(Made::Areas(written, told))) => {
                    self.messages.push(told);
                    let file = written.file.clone();
                    self.written_in.retain(|(written, _)| *written != file);
                    self.written_in
                        .extend(written.crs.clone().map(|crs| (file.clone(), crs)));
                    self.vector_looks_waiting.insert(file.clone(), areas_look());
                    self.waiting.push_back(file);
                    self.analysing.summing.areas_written(*written);
                }
                Some(Some(Made::Nothing)) => {}
                Some(Some(Made::Failed(message))) => self.messages.push(message),
                Some(None) => (self.messages).push(format!("{the_work} stopped unexpectedly")),
            }
        }
    }

    fn ask_for_files(&mut self, context: &egui::Context, frame: Option<&eframe::Frame>) {
        if self.asking.is_some() {
            return;
        }
        let mut endings = projects::raster_endings();
        endings.extend(projects::vector_endings());
        endings.extend([PROJECT_ENDING.to_owned(), PROJECT_ENDING.to_uppercase()]);
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Rasters, vector files and projects", &endings)
            .add_filter("All files", &["*"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.asking = Some(Job::start(context, move || {
            open_dialog::ask(dialog, "Open files", &folders)
        }));
    }

    /// Half-built overviews and exports are deleted by the thread that makes them, so it gets the time to do that. Temporary ones are
    /// deleted once no thread has them open.
    fn close(&mut self) {
        if let Some(build) = &self.building {
            build.progress.stop();
        }
        self.exporting.making.stop();
        self.analysing.stop();
        self.guide.stop();
        self.map_tiles.stop();
        self.packing.stop();
        self.editing.close();
        self.reader.stop(Duration::from_secs(3));
        for saving in self
            .saving
            .take()
            .into_iter()
            .chain(self.saving_files.drain(..))
        {
            if saving.is_writing.load(Ordering::Relaxed) {
                saving.job.wait(Duration::from_secs(5));
            }
        }
        if let Some(saving) = self.saving_project.take()
            && saving.is_writing.load(Ordering::Relaxed)
        {
            saving.job.wait(Duration::from_secs(5));
        }
        for writing in self.writing_depths.drain(..) {
            if writing.is_writing.load(Ordering::Relaxed) {
                writing.job.wait(Duration::from_secs(5));
            }
        }
        if let Some(saving) = self.saving_features.take() {
            saving.finish();
        }
        if let Some(build) = self.building.take() {
            build.job.wait(Duration::from_secs(5));
        }
        self.map_tiles.close();
        self.packing.close();
        // One that still asks where to write has nothing to delete.
        for maker in Maker::ALL {
            if let Some(writing) = self.making(maker).writing.take()
                && writing.progress.done() > 0.0
            {
                writing.job.wait(Duration::from_secs(5));
            }
        }
        self.reloading.clear();
        self.shown.clear();
        self.analysing.standing.close();
        self.findings.save_now();
        self.guide.delete_files();
        // Nothing of these writes, so there is nothing to wait for.
        self.give_up_vector();
        self.vector_jobs.clear();
        self.vectors.clear();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.show(ui, Some(frame));
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, settings::KEY, &self.settings());
    }

    fn on_exit(&mut self) {
        self.close();
    }
}

/// The program ends in `run`, with threads that may still read. A test ends in the ordinary way, which crashes now and then while a
/// thread uses GDAL, and leaves the temporary files of edits behind.
#[cfg(test)]
impl Drop for App {
    fn drop(&mut self) {
        self.close();
        jobs::Running::wait_for_all(Duration::from_secs(2));
    }
}

fn style_dialog(frame: Option<&eframe::Frame>) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new().add_filter("Styles", &["json"]);
    match frame {
        Some(frame) => dialog.set_parent(frame),
        None => dialog,
    }
}

/// How a layer of areas of cut and fill looks: cut red and fill blue, with their numbers.
fn areas_look() -> VectorStyle {
    let mut look = VectorStyle::nth(0);
    look.fill = 0.35;
    look.colours = ColourBy::Values {
        column: "change".into(),
        values: vec![
            (FeatureKey::Text("cut".into()), [202, 0, 32]),
            (FeatureKey::Text("fill".into()), [5, 113, 176]),
        ],
        others: [128, 128, 128],
    };
    look.label = Some(Label::new(Quantity::Column("number".into())));
    look
}
