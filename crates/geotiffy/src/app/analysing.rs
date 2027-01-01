//! The panel to look into the values of layers, and its charts: histograms and profiles. The tools that make a new file are
//! in `computing.rs`, and those that sum up values in `summing.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Crs, EYE_HEIGHT, Finish, Histogram, LayerId, LineOfSight, Measures, PlacedRaster, Profile,
    ProfileValues, Ruler,
};

use super::areas::Areas;
use super::chart::{self, Line, MOST_LINES};
use super::clearing::Clearing;
use super::computing::{Chosen, Computing};
use super::files::InUse;
use super::flowing::Flowing;
use super::heights::{Counting, LEAVE, Matching};
use super::interpolating::Interpolating;
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::making::Around;
use super::measuring::{Kind, Measuring};
use super::on_pixels::Pixeling;
use super::sectioning::Sectioning;
use super::selection::is_same_file;
use super::shaping::{self, FeatureLayer, Shaping};
use super::sizes::{self, length_text, metres_of};
use super::sources::{Candidate, Pick, Source, conversion};
use super::standing::Standing;
use super::styling::band_name;
use super::summing::{self, Subject, Summing};
use super::surveying::Surveying;
use super::tool_list::{Entry, ToolList};
use super::viewshed::{self, Viewing};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Tool {
    #[default]
    Histogram,
    Profile,
    Sections,
    Survey,
    Clearance,
    Count,
    Zones,
    Volume,
    Water,
    Viewshed,
    Flow,
    Compare,
    Calculate,
    Reclassify,
    RemovePatches,
    Terrain,
    Around,
    NotGround,
    Colours,
    Contours,
    Polygons,
    LineUp,
    CutAndFill,
    /// For rasters, and for layers of points, lines and polygons, as "Distance".
    Heights,
    /// For layers of points, lines and polygons, as those below.
    Interpolate,
    Heatmap,
    LineDensity,
    Rasterize,
    Distance,
    Shapes,
}

impl Tool {
    /// As the list shows them.
    const ALL: [Tool; 30] = [
        Tool::Volume,
        Tool::CutAndFill,
        Tool::Survey,
        Tool::Clearance,
        Tool::Profile,
        Tool::Sections,
        Tool::Compare,
        Tool::LineUp,
        Tool::Heights,
        Tool::Contours,
        Tool::Terrain,
        Tool::NotGround,
        Tool::Around,
        Tool::Water,
        Tool::Flow,
        Tool::Viewshed,
        Tool::Histogram,
        Tool::Count,
        Tool::Zones,
        Tool::Calculate,
        Tool::Reclassify,
        Tool::RemovePatches,
        Tool::Polygons,
        Tool::Colours,
        Tool::Interpolate,
        Tool::Heatmap,
        Tool::LineDensity,
        Tool::Rasterize,
        Tool::Distance,
        Tool::Shapes,
    ];

    /// The heading it is listed under.
    fn heading(self) -> &'static str {
        match self {
            Tool::Volume
            | Tool::CutAndFill
            | Tool::Survey
            | Tool::Clearance
            | Tool::Profile
            | Tool::Sections
            | Tool::Compare
            | Tool::LineUp
            | Tool::Heights => "Measure and check",
            Tool::Contours | Tool::Terrain | Tool::NotGround | Tool::Around => "Ground",
            Tool::Water | Tool::Flow | Tool::Viewshed => "Water and sight",
            Tool::Histogram
            | Tool::Count
            | Tool::Zones
            | Tool::Calculate
            | Tool::Reclassify
            | Tool::RemovePatches
            | Tool::Polygons
            | Tool::Colours => "Values and classes",
            Tool::Interpolate
            | Tool::Heatmap
            | Tool::LineDensity
            | Tool::Rasterize
            | Tool::Distance
            | Tool::Shapes => "From points and shapes",
        }
    }

    /// What else people call it, or look for when it is what they need.
    fn words(self) -> &'static str {
        match self {
            Tool::Volume => "stockpile pile heap tonnes tons weight earthworks cubic amount",
            Tool::CutAndFill => {
                "change difference dod dem of earthworks excavation progress two surveys before after volume"
            }
            Tool::Clearance => {
                "drone uav flight mission waypoints height above ground agl altitude terrain collision obstacle kmz dji"
            }
            Tool::Survey => "accuracy control checkpoints gcp rmse error quality",
            Tool::Profile => "cross section elevation heights graph line of sight",
            Tool::Sections => "cross corridor road alignment cad dxf",
            Tool::Compare => "same different difference changed two files",
            Tool::LineUp => "align register coregister shift move match offset two surveys",
            Tool::Heights => {
                "geoid ellipsoid ellipsoidal orthometric vertical datum sea level msl undulation egm2008 navd88"
            }
            Tool::Contours => "isolines lines heights levels elevation cad dxf",
            Tool::Terrain => {
                "slope steep aspect hillshade shade relief roughness ruggedness curvature"
            }
            Tool::NotGround => {
                "bare earth dtm dsm dem filter buildings trees vegetation remove clean smrf"
            }
            Tool::Around => "focal neighbours window moving filter smooth mean median",
            Tool::Water => "flood pond lake reservoir level capacity volume",
            Tool::Flow => "watershed catchment basin streams drainage runoff hydrology downhill",
            Tool::Viewshed => "visibility visible see seen sight view",
            Tool::Histogram => "distribution chart graph spread",
            Tool::Count => "area classes pixels statistics how much",
            Tool::Zones => "zonal statistics mean average polygons fields area",
            Tool::Calculate => {
                "formula calculator algebra math ndvi index vegetation bands add subtract"
            }
            Tool::Reclassify => "classes ranges new recode table threshold",
            Tool::RemovePatches => "sieve speckle noise clean majority",
            Tool::Polygons => "vectorize vectorise outlines shapes convert",
            Tool::Colours => "rgb render image picture relief",
            Tool::Interpolate => "grid idw tin triangles surface points heights",
            Tool::Heatmap => "density kernel hotspots points",
            Tool::LineDensity => "roads streams kernel",
            Tool::Rasterize => "burn convert shapes polygons pixels",
            Tool::Distance => "proximity near far away",
            Tool::Shapes => "vector geometry geoprocessing features",
        }
    }

    /// Whether it is for layers of points, lines and polygons.
    fn takes_features(self) -> bool {
        matches!(
            self,
            Tool::Interpolate
                | Tool::Heatmap
                | Tool::LineDensity
                | Tool::Rasterize
                | Tool::Distance
                | Tool::Heights
                | Tool::Shapes
        )
    }

    /// Whether it is for rasters.
    fn takes_rasters(self) -> bool {
        !self.takes_features() || matches!(self, Tool::Distance | Tool::Heights)
    }

    /// Whether it works on the heights of one layer.
    fn takes_heights(self) -> bool {
        matches!(
            self,
            Tool::Volume
                | Tool::CutAndFill
                | Tool::Survey
                | Tool::Clearance
                | Tool::LineUp
                | Tool::Contours
                | Tool::Terrain
                | Tool::NotGround
                | Tool::Water
                | Tool::Flow
                | Tool::Viewshed
        )
    }

    fn makes_file(self) -> bool {
        match self {
            Tool::Histogram
            | Tool::Profile
            | Tool::Sections
            | Tool::Survey
            | Tool::Clearance
            | Tool::Count
            | Tool::Zones
            | Tool::Volume
            | Tool::Water
            | Tool::Viewshed
            | Tool::Compare
            | Tool::CutAndFill
            | Tool::Shapes => false,
            Tool::Calculate
            | Tool::Reclassify
            | Tool::RemovePatches
            | Tool::Terrain
            | Tool::Around
            | Tool::NotGround
            | Tool::Colours
            | Tool::Contours
            | Tool::Polygons
            | Tool::LineUp
            | Tool::Heights
            | Tool::Interpolate
            | Tool::Heatmap
            | Tool::LineDensity
            | Tool::Rasterize
            | Tool::Distance
            | Tool::Flow => true,
        }
    }

    /// What it sums up.
    fn sums(self) -> Option<summing::Kind> {
        match self {
            Tool::Count => Some(summing::Kind::Values),
            Tool::Zones => Some(summing::Kind::Zones),
            Tool::Volume => Some(summing::Kind::Volume),
            Tool::Compare => Some(summing::Kind::Comparison),
            Tool::CutAndFill => Some(summing::Kind::CutAndFill),
            Tool::Water => Some(summing::Kind::Water),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Tool::Histogram => "Histogram",
            Tool::Profile => "Profile along a line",
            Tool::Sections => "Sections across a line",
            Tool::Survey => "Check against points",
            Tool::Clearance => "Clearance of routes",
            Tool::Count => "Count values",
            Tool::Zones => "Zones",
            Tool::Volume => "Volume",
            Tool::Water => "Fill with water",
            Tool::Viewshed => "Viewshed",
            Tool::Flow => "Water flow",
            Tool::Compare => "Compare",
            Tool::Calculate => "Calculate",
            Tool::Reclassify => "Reclassify",
            Tool::RemovePatches => "Remove small patches",
            Tool::Terrain => "Terrain",
            Tool::Around => "Around each pixel",
            Tool::NotGround => "What is not ground",
            Tool::Colours => "Colours of the style",
            Tool::Contours => "Contours",
            Tool::Polygons => "Polygons",
            Tool::LineUp => "Line up",
            Tool::Heights => "Convert heights",
            Tool::CutAndFill => "Cut and fill",
            Tool::Interpolate => "Interpolate",
            Tool::Heatmap => "Heatmap",
            Tool::LineDensity => "Line density",
            Tool::Rasterize => "Rasterize",
            Tool::Distance => "Distance",
            Tool::Shapes => SHAPE_TOOLS,
        }
    }
}

const SHAPE_TOOLS: &str = "Shape tools";

/// What the list "Tool:" offers: the tools of the panel, and those of "Shape tools" to a search.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Offered {
    Tool(Tool),
    Shape(shaping::Tool),
}

fn offered(has_rasters: bool, has_features: bool) -> Vec<Entry<Offered>> {
    let tools = Tool::ALL.into_iter().map(|tool| {
        let is_here =
            (tool.takes_features() && has_features) || (tool.takes_rasters() && has_rasters);
        let needs = match tool.takes_features() {
            _ if tool == Tool::Heights => "Needs a layer with heights on the map.",
            true => "Needs a layer of points, lines or polygons on the map.",
            false => "Needs a raster on the map.",
        };
        Entry {
            tool: Offered::Tool(tool),
            name: tool.name(),
            heading: tool.heading(),
            words: tool.words(),
            inside: None,
            needs: (!is_here).then_some(needs),
        }
    });
    let shapes = shaping::Tool::ALL.into_iter().map(|tool| Entry {
        tool: Offered::Shape(tool),
        name: tool.name(),
        heading: tool.heading(),
        words: tool.words(),
        inside: Some(SHAPE_TOOLS),
        needs: (!has_features).then_some("Needs a layer of points, lines or polygons on the map."),
    });
    tools.chain(shapes).collect()
}

/// What a chart is to show.
#[derive(Clone, PartialEq)]
enum Question {
    Histogram {
        source: Box<Source>,
        band: usize,
        finish: Finish,
    },
    Profile {
        line: Vec<(f64, f64)>,
        map: Option<Crs>,
        /// With their bands.
        sources: Vec<(Source, usize)>,
    },
}

enum Answer {
    /// `None` when there is no data.
    Histogram(Option<Histogram>),
    Profile(Profile, Vec<(LayerId, Result<ProfileValues, String>)>),
}

impl Question {
    fn answer(self) -> Result<Answer, String> {
        match self {
            Question::Histogram {
                source,
                band,
                finish,
            } => {
                let (_in_use, raster) = source.file.open()?;
                let conversion = conversion(raster.info(), band);
                (raster.quick_histogram(band, &finish))
                    .map(|it| Answer::Histogram(it.map(|it| it.converted(conversion))))
                    .map_err(|error| format!("It cannot be read: {error}"))
            }
            Question::Profile { line, map, sources } => {
                let open = |source: &Source| {
                    let (in_use, raster) = source.file.open()?;
                    let raster = PlacedRaster::new(raster, map.as_ref());
                    Ok((raster.map_err(|error| error.to_string())?, in_use))
                };
                let rasters: Vec<_> = (sources.iter())
                    .map(|(source, band)| (source.layer, *band, open(source)))
                    .collect();
                let sizes = (rasters.iter())
                    .filter_map(|(_, _, raster)| raster.as_ref().ok())
                    .map(|(raster, _)| raster.shorter_side());
                let finest = sizes.fold(f64::INFINITY, f64::min);
                // When none can be opened, each says why.
                let step = if finest.is_finite() { finest } else { f64::MAX };
                // As in the window, a map with an incomplete system is flat.
                let profile = Ruler::new(map.as_ref())
                    .or_else(|_| Ruler::new(None))
                    .and_then(|ruler| Profile::along(&line, &ruler, step))
                    .map_err(|error| error.to_string())?;
                let read =
                    |(layer, band, raster): (_, _, Result<(PlacedRaster, InUse), String>)| {
                        let values = raster.and_then(|opened| {
                            let values = opened.0.values_along(&profile, band);
                            values.map_err(|error| error.to_string())
                        });
                        (layer, values)
                    };
                let values = rasters.into_iter().map(read).collect();
                Ok(Answer::Profile(profile, values))
            }
        }
    }
}

/// What the panel says of the line of sight.
fn sight_text(measures: Measures, sight: &LineOfSight, in_metres: bool) -> String {
    if sight.is_seen() {
        return "The eye sees the top of what it looks at.".into();
    }
    let length =
        |value: f64| length_text(measures, Some(geotiffy_core::Measure { value, in_metres }));
    let mut stretches: Vec<String> = (sight.hidden.iter().take(4))
        .map(|&(from, to)| format!("from {} to {}", length(from), length(to)))
        .collect();
    if sight.hidden.len() > 4 {
        stretches.push(format!("and {} more places", sight.hidden.len() - 4));
    }
    format!(
        "The eye does not see the top of what it looks at. The ground hides it along the line {}.",
        stretches.join(", ")
    )
}

/// The line of sight along the profile, from an eye above its first corner to the top of what stands above its last, over the
/// uppermost layer in it.
struct Sight {
    is_shown: bool,
    eye_height: f64,
    target_height: f64,
    /// For these heights, over the profile that is answered.
    found: Option<((f64, f64), Result<LineOfSight, String>)>,
}

pub struct Analysing {
    tool: Tool,
    tools: ToolList,
    /// For the tools about the values of one layer.
    pick: Pick,
    /// For the tools about its heights, which start with the ground of the map.
    pub heights: Pick,
    /// Whether a layer has a place in the profile. Those that the map shows in colours for heights do until the user says
    /// otherwise.
    wanted: HashMap<LayerId, bool>,
    /// The colours of the lines. A layer keeps its own when others come and go.
    colours: HashMap<LayerId, usize>,
    /// The line of the profile.
    pub drawing: Option<Measuring>,
    question: Option<Question>,
    answer: Option<(Question, Result<Answer, String>)>,
    asking: Option<(Question, Job<Result<Answer, String>>)>,
    sight: Sight,
    pub summing: Summing,
    pub sectioning: Sectioning,
    pub viewing: Viewing,
    pub flowing: Flowing,
    pub surveying: Surveying,
    pub clearing: Clearing,
    /// Of the job "Find standing water", which is no tool of the panel.
    pub standing: Standing,
    /// How often models of the sea have been downloaded, and whether that is going on.
    pub downloads: (u64, bool),
    pub computing: Computing,
    pub interpolating: Interpolating,
    pub pixeling: Pixeling,
    pub shaping: Shaping,
    pub counting: Counting,
    /// Whether the two surveys of "Cut and fill" count heights from the same.
    matching: Matching,
    /// Those that the user goes on with though they do not.
    left_as_they_are: Option<(Source, Source)>,
    /// A copy of the later one that counts as the earlier one does, until it is a layer.
    converted: Option<PathBuf>,
    /// The place on the map that the pointer is at in the chart.
    pub marked: Option<(f64, f64)>,
}

impl Analysing {
    pub fn new() -> Self {
        Analysing {
            tool: Tool::default(),
            tools: ToolList::default(),
            pick: Pick::default(),
            heights: Pick::default(),
            wanted: HashMap::new(),
            colours: HashMap::new(),
            drawing: None,
            question: None,
            answer: None,
            asking: None,
            sight: Sight {
                is_shown: false,
                eye_height: EYE_HEIGHT,
                target_height: 0.0,
                found: None,
            },
            summing: Summing::new(),
            sectioning: Sectioning::new(),
            viewing: Viewing::new(),
            flowing: Flowing::new(),
            surveying: Surveying::new(),
            clearing: Clearing::default(),
            standing: Standing::default(),
            downloads: (0, false),
            computing: Computing::new(),
            interpolating: Interpolating::new(),
            pixeling: Pixeling::new(),
            shaping: Shaping::new(),
            counting: Counting::default(),
            matching: Matching::default(),
            left_as_they_are: None,
            converted: None,
            marked: None,
        }
    }

    /// The tools about heights go on with the ground when it is a picture.
    pub fn choose(&mut self, layer: LayerId, is_picture: bool) {
        self.pick.layer = Some(layer);
        self.heights.layer = (!is_picture).then_some(layer);
        self.pixeling.distance_layer = Some(layer);
        self.counting.layer = Some(layer);
        if !self.tool.takes_rasters() {
            self.tool = Tool::default();
        }
    }

    /// A copy of a layer with other heights has been written. For "Cut and fill" it takes the place of the later survey.
    pub fn converted(&mut self, file: &Path) {
        self.converted = (self.tool == Tool::CutAndFill).then(|| file.to_owned());
    }

    pub fn opened(&mut self, layer: LayerId, file: &Path) {
        if (self.converted.take_if(|it| is_same_file(it, file))).is_some() {
            self.heights.layer = Some(layer);
        }
    }

    /// Takes the tool that a job is made of.
    fn take(&mut self, tool: Tool) {
        if self.tool != tool {
            self.stop_drawing();
            self.computing.making.rest();
            self.viewing.rest();
            self.flowing.rest();
            self.tool = tool;
        }
    }

    pub fn measure_volumes(&mut self) {
        self.take(Tool::Volume);
    }

    pub fn check_against_points(&mut self) {
        self.take(Tool::Survey);
    }

    pub fn measure_change(&mut self) {
        self.take(Tool::CutAndFill);
    }

    pub fn find_ground(&mut self) {
        self.take(Tool::NotGround);
    }

    pub fn draw_contours(&mut self) {
        self.take(Tool::Contours);
    }

    pub fn draw_sections(&mut self) {
        self.take(Tool::Sections);
    }

    /// For a job that needs no tool: one that draws nothing on the map.
    pub fn use_none(&mut self) {
        self.take(Tool::Contours);
        self.computing.making.rest();
    }

    /// Opens the shape tools on a layer of points, lines or polygons.
    pub fn choose_features(&mut self, layer: LayerId) {
        self.shaping.layer = Some(layer);
        self.interpolating.pick.layer = Some(layer);
        self.pixeling.pick.layer = Some(layer);
        self.pixeling.distance_layer = Some(layer);
        self.counting.layer = Some(layer);
        if !self.tool.takes_features() {
            self.computing.making.rest();
            self.viewing.rest();
            self.flowing.rest();
            self.tool = Tool::Shapes;
        }
    }

    pub fn has_chart(&self) -> bool {
        matches!(
            self.tool,
            Tool::Histogram | Tool::Profile | Tool::Sections | Tool::Water
        )
    }

    /// Whether a click on the map gives the tool in use its place: that of the water.
    pub fn takes_place(&self) -> bool {
        self.tool == Tool::Water
    }

    /// Whether the tool in use follows the pointer over the map: that of the viewshed.
    pub fn follows_pointer(&self) -> bool {
        self.tool == Tool::Viewshed
    }

    /// Whether the tool in use draws sections across a line.
    pub fn shows_sections(&self) -> bool {
        self.tool == Tool::Sections
    }

    /// Whether the tool in use checks a surface against points.
    pub fn checks_points(&self) -> bool {
        self.tool == Tool::Survey
    }

    /// Whether the tool in use measures how far routes are above a surface.
    pub fn checks_routes(&self) -> bool {
        self.tool == Tool::Clearance
    }

    /// Whether the tool in use asks where water from a place goes, or what drains to one.
    pub fn asks_flow(&self) -> bool {
        self.tool == Tool::Flow && self.flowing.asks()
    }

    /// Whether the tool in use makes a new file, with what it is made of on the map.
    fn makes_file(&self) -> bool {
        self.tool.makes_file() && !self.asks_flow()
    }

    /// Whether the tool in use takes the line of the profile, which the sections share.
    fn takes_profile_line(&self) -> bool {
        matches!(self.tool, Tool::Profile | Tool::Sections)
    }

    /// What is drawn for the tool in use: the line of the profile, or the outline of what is summed up.
    pub fn drawn(&self) -> Option<&Measuring> {
        match self.tool.sums() {
            _ if self.takes_line() && !self.takes_profile_line() => {
                self.summing.areas.drawing.as_ref()
            }
            _ => (self.drawing.as_ref()).filter(|_| self.takes_profile_line()),
        }
    }

    /// Whether the tool in use takes a line or an outline drawn on the map.
    fn takes_line(&self) -> bool {
        match self.tool.sums() {
            Some(kind) => self.summing.takes_outline(kind),
            None if self.tool == Tool::LineUp => self.summing.takes_unchanged_outline(),
            None => self.takes_profile_line(),
        }
    }

    /// The same to be changed.
    pub fn drawing(&mut self) -> &mut Option<Measuring> {
        match self.tool {
            Tool::Profile | Tool::Sections => &mut self.drawing,
            _ => &mut self.summing.areas.drawing,
        }
    }

    /// The finished outlines of the tool in use, when it takes any.
    pub fn areas(&self) -> Option<&Areas> {
        let takes_outlines = self.takes_line() && !self.takes_profile_line();
        takes_outlines.then_some(&self.summing.areas)
    }

    /// What is drawn of the area to keep in a new file, while a tool that makes one is in use.
    pub fn area(&self) -> Option<&Measuring> {
        (self.computing.making.drawing.as_ref()).filter(|_| self.makes_file())
    }

    /// Whether clicks on the map belong to what is drawn.
    pub fn is_drawing(&self) -> bool {
        self.drawn().is_some_and(|drawn| !drawn.is_finished())
    }

    pub fn draw(&mut self) {
        match self.tool {
            Tool::Profile | Tool::Sections => self.drawing = Some(Measuring::new(Kind::Length)),
            Tool::Volume => self.summing.areas.start("Pile"),
            _ => self.summing.areas.start("Area"),
        }
    }

    /// Another tool is used on the map.
    pub fn stop_drawing(&mut self) {
        if self.is_drawing() {
            *self.drawing() = None;
        }
        self.computing.making.stop_drawing();
    }

    /// No panel of it is open.
    pub fn rest(&mut self) {
        self.question = None;
        self.marked = None;
        self.viewing.rest();
        self.flowing.rest();
        self.stop_drawing();
    }

    /// The file of a layer has changed, or the layer is gone.
    pub fn forget(&mut self, layer: LayerId) {
        self.summing.forget(layer);
        self.sectioning.forget(layer);
        self.viewing.forget(layer);
        self.flowing.forget(layer);
        self.surveying.forget(layer);
        self.clearing.forget(layer);
        self.standing.forget(layer);
        self.shaping.forget(layer);
    }

    pub fn stop(&self) {
        self.summing.stop();
        self.sectioning.stop();
        self.viewing.stop();
        self.flowing.stop();
        self.surveying.stop();
        self.clearing.stop();
        self.standing.stop();
        self.computing.making.stop();
        self.shaping.stop();
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.asking.is_none()
            && self.summing.is_idle()
            && self.sectioning.is_idle()
            && self.viewing.is_idle()
            && self.flowing.is_idle()
            && self.surveying.is_idle()
            && self.clearing.is_idle()
            && self.standing.is_idle()
            && self.is_answered()
            && self.computing.making.is_idle()
            && self.pixeling.is_idle()
            && self.shaping.is_idle()
    }

    fn is_answered(&self) -> bool {
        self.question.as_ref() == self.answer.as_ref().map(|(question, _)| question)
    }

    fn chosen<'a, 'b>(&self, rasters: &'a [Candidate<'b>]) -> Option<&'a Candidate<'b>> {
        match self.tool.takes_heights() {
            true => self.heights.chosen_heights(rasters, None),
            false => self.pick.chosen(rasters, None),
        }
    }

    fn band(&self, raster: &Candidate) -> usize {
        match self.tool.takes_heights() {
            true => self.heights.band(raster),
            false => self.pick.band(raster),
        }
    }

    /// Whether the tool in use works on heights.
    pub fn uses_heights(&self) -> bool {
        self.tool.takes_heights()
    }

    fn is_wanted(&self, raster: &Candidate) -> bool {
        let wanted = self.wanted.get(&raster.layer()).copied();
        let is_seen = raster.is_visible && raster.shows_heights();
        wanted.unwrap_or(raster.is_placed && (is_seen || raster.is_ground))
    }

    /// Those that the profile shows, from the top down.
    fn in_profile<'a, 'b>(
        &self,
        rasters: &'a [Candidate<'b>],
    ) -> impl Iterator<Item = &'a Candidate<'b>> {
        let wanted = rasters.iter().filter(|it| self.is_wanted(it));
        wanted.take(MOST_LINES)
    }

    /// Finds out what the chart shows now, one question after the other: the user may be drawing.
    pub fn ask(&mut self, context: &egui::Context, rasters: &[Candidate], map: Option<&Crs>) {
        if let Some((question, job)) = self.asking.take() {
            match job.result() {
                None => self.asking = Some((question, job)),
                Some(answer) => {
                    let stopped = || Err("This stopped unexpectedly".into());
                    self.answer = Some((question, answer.unwrap_or_else(stopped)));
                    self.sight.found = None;
                }
            }
        }
        self.question = match self.tool {
            Tool::Histogram => self.chosen(rasters).map(|raster| Question::Histogram {
                source: Box::new(raster.source.clone()),
                band: self.band(raster),
                finish: Finish {
                    hidden: raster.style.finish.hidden.clone(),
                    ..Finish::default()
                },
            }),
            Tool::Profile => {
                let line = self.drawing.as_ref().and_then(Measuring::line);
                let sources: Vec<_> = self
                    .in_profile(rasters)
                    .map(|raster| (raster.source.clone(), raster.band()))
                    .collect();
                (line.filter(|_| !sources.is_empty())).map(|line| Question::Profile {
                    line: line.to_vec(),
                    map: map.cloned(),
                    sources,
                })
            }
            _ => None,
        };
        if self.asking.is_some() || self.is_answered() {
            return;
        }
        match self.question.clone() {
            None => {
                self.answer = None;
                self.sight.found = None;
            }
            Some(question) => {
                let asked = question.clone();
                let job = Job::start(context, move || asked.answer());
                self.asking = Some((question, job));
            }
        }
    }

    /// `features` are the layers of points, lines and polygons, with how far shapes being made from one are.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rasters: &[Candidate],
        (features, making): (&[FeatureLayer], Option<&Progress>),
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        if rasters.is_empty() && features.is_empty() {
            self.computing.making.rest();
            ui.weak("No layers yet.");
            return;
        }
        let before = self.tool;
        if rasters.is_empty() && !self.tool.takes_features() {
            self.tool = Tool::Shapes;
        } else if features.is_empty() && !self.tool.takes_rasters() {
            self.tool = Tool::default();
        }
        let offered = offered(!rasters.is_empty(), !features.is_empty());
        let chosen = Offered::Tool(self.tool);
        match self.tools.show(ui, "Tool:", chosen, &offered) {
            Some(Offered::Tool(tool)) => self.tool = tool,
            Some(Offered::Shape(tool)) => {
                self.tool = Tool::Shapes;
                self.shaping.tool = tool;
            }
            None => {}
        }
        if self.tool != before {
            self.computing.making.rest();
            self.viewing.rest();
            self.flowing.rest();
            actions.push(Action::ShowChart(self.has_chart()));
        }
        let has_areas = self.areas().is_some_and(|areas| !areas.is_empty());
        if self.tool != before && self.takes_line() && self.drawing().is_none() && !has_areas {
            actions.push(Action::Draw);
        }
        ui.separator();
        match self.tool {
            Tool::Histogram => {
                self.choose_source(ui, rasters);
                if self.save_button(ui).clicked() {
                    actions.extend(self.table(rasters));
                }
            }
            Tool::Profile => self.show_profile(ui, rasters, actions),
            Tool::Sections => self.show_sections(ui, rasters, around.map, actions),
            Tool::Survey => {
                self.heights
                    .choose_heights(ui, "Heights:", "Band:", rasters, None);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let subject = Subject {
                    raster,
                    band: self.band(raster),
                };
                (self.surveying).show(ui, subject, around.points, around.map, actions);
            }
            Tool::Clearance => {
                self.heights
                    .choose_heights(ui, "Heights:", "Band:", rasters, None);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let subject = Subject {
                    raster,
                    band: self.band(raster),
                };
                let (lines, downloads) = (around.lines, self.downloads);
                (self.clearing).show(ui, subject, lines, around.map, downloads, actions);
            }
            Tool::Count | Tool::Zones | Tool::Volume => {
                self.choose_source(ui, rasters);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let subject = Subject {
                    raster,
                    band: self.band(raster),
                };
                match self.tool {
                    Tool::Count => self.summing.show_count(ui, subject),
                    Tool::Zones => {
                        (self.summing).show_zones(ui, subject, rasters, around, actions);
                    }
                    _ => (self.summing).show_volume(ui, subject, rasters, around, actions),
                }
            }
            Tool::Water => {
                self.heights
                    .choose_heights(ui, "Heights:", "Band:", rasters, None);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let subject = Subject {
                    raster,
                    band: self.band(raster),
                };
                (self.summing).show_water(ui, subject, around.map, actions);
            }
            Tool::Viewshed => {
                self.heights
                    .choose_heights(ui, "Heights:", "Band:", rasters, None);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let subject = Subject {
                    raster,
                    band: self.band(raster),
                };
                (self.viewing).show(ui, subject, around.map, actions);
            }
            Tool::Flow => {
                self.heights
                    .choose_heights(ui, "Heights:", "Band:", rasters, None);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let band = self.band(raster);
                self.flowing.choose(ui);
                if self.flowing.asks() {
                    self.computing.making.rest();
                    let subject = Subject { raster, band };
                    self.flowing.show(ui, subject, around.map, actions);
                } else {
                    let chosen = Chosen { raster, band };
                    self.computing.show_flow(ui, chosen, around, actions);
                }
            }
            Tool::Compare => {
                self.pick.choose_layer(ui, "Layer:", rasters, None);
                if let Some(raster) = self.chosen(rasters) {
                    self.summing.show_comparison(ui, raster, rasters);
                }
            }
            Tool::Calculate => (self.computing).show_formula(ui, rasters, around, actions),
            Tool::Colours => {
                self.pick.choose_layer(ui, "Layer:", rasters, None);
                if let Some(raster) = self.chosen(rasters) {
                    self.computing.show_colours(ui, raster, around, actions);
                }
            }
            Tool::Reclassify
            | Tool::RemovePatches
            | Tool::Terrain
            | Tool::Around
            | Tool::NotGround
            | Tool::Contours
            | Tool::Polygons => {
                self.choose_source(ui, rasters);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let chosen = Chosen {
                    raster,
                    band: self.band(raster),
                };
                match self.tool {
                    Tool::Reclassify => {
                        (self.computing).show_table(ui, chosen, around, actions);
                    }
                    Tool::Terrain => self.computing.show_terrain(ui, chosen, around, actions),
                    Tool::Around => self.computing.show_around(ui, chosen, around, actions),
                    Tool::NotGround => {
                        (self.computing).show_not_ground(ui, chosen, around, actions);
                    }
                    Tool::Contours => {
                        (self.computing).show_contours(ui, chosen, around, actions);
                    }
                    Tool::Polygons => {
                        (self.computing).show_polygons(ui, chosen, around, actions);
                    }
                    _ => self.computing.show_patches(ui, chosen, around, actions),
                }
            }
            Tool::LineUp => {
                self.choose_source(ui, rasters);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let band = self.band(raster);
                let subject = Subject { raster, band };
                let onto = (self.summing).show_lining_up(ui, subject, rasters, around, actions);
                let onto = onto.map(|(other, unchanged)| {
                    let other = Chosen {
                        raster: other.raster,
                        band: other.band,
                    };
                    (other, unchanged)
                });
                let chosen = Chosen { raster, band };
                (self.computing).show_lineup(ui, chosen, onto, around, actions);
            }
            Tool::CutAndFill => {
                self.heights
                    .choose_heights(ui, "After:", "Band:", rasters, None);
                let Some(raster) = self.chosen(rasters) else {
                    return;
                };
                let after = Subject {
                    raster,
                    band: self.band(raster),
                };
                match (self.summing).show_cut_and_fill(ui, after, rasters, around, actions) {
                    Some((surveys, before)) => {
                        let (band, after, before) = (after.band, after.raster, before.raster);
                        let pair = (after.source.clone(), before.source.clone());
                        let mismatched = (self.matching.of(after, before))
                            .filter(|_| self.left_as_they_are.as_ref() != Some(&pair));
                        if let Some(mismatched) = mismatched {
                            ui.separator();
                            mismatched.show(ui, after.name, before.name);
                            let after = Chosen {
                                raster: after,
                                band,
                            };
                            (self.computing)
                                .show_conversion(ui, after, mismatched, around, actions);
                            if ui.button(LEAVE).clicked() {
                                self.left_as_they_are = Some(pair);
                            }
                            return;
                        }
                        (self.computing)
                            .show_change_areas(ui, surveys, after, before, around, actions);
                    }
                    None => self.computing.making.rest(),
                }
            }
            Tool::Interpolate => {
                let making = &mut self.computing.making;
                (self.interpolating).show(ui, features, making, around, actions);
            }
            Tool::Heatmap => {
                let making = &mut self.computing.making;
                (self.pixeling).show_heatmap(ui, features, making, around, actions);
            }
            Tool::LineDensity => {
                let making = &mut self.computing.making;
                (self.pixeling).show_line_density(ui, features, making, around, actions);
            }
            Tool::Rasterize => {
                let making = &mut self.computing.making;
                (self.pixeling).show_rasterize(ui, features, making, around, actions);
            }
            Tool::Distance => {
                let making = &mut self.computing.making;
                let layers = (rasters, features);
                (self.pixeling).show_distance(ui, layers, making, around, actions);
            }
            Tool::Heights => {
                let making = &mut self.computing.making;
                let layers = (rasters, features);
                (self.counting).show(ui, layers, making, around, actions);
            }
            Tool::Shapes => self.shaping.show(ui, (features, rasters), making, actions),
        }
    }

    fn choose_source(&mut self, ui: &mut Ui, rasters: &[Candidate]) {
        match self.tool.takes_heights() {
            true => (self.heights).choose_heights(ui, "Layer:", "Band:", rasters, None),
            false => self.pick.choose(ui, "Layer:", "Band:", rasters, None),
        }
    }

    /// Possible once the chart shows what has been chosen.
    fn save_button(&self, ui: &mut Ui) -> egui::Response {
        let has_table = match &self.answer {
            Some((_, Ok(Answer::Histogram(histogram)))) => histogram.is_some(),
            Some((_, Ok(Answer::Profile(..)))) => true,
            _ => false,
        };
        let button = egui::Button::new("Save as CSV");
        ui.add_enabled(has_table && self.is_answered(), button)
            .on_hover_text("A table that spreadsheets open")
    }

    /// The button to draw the line of the profile, with what it is to be followed by.
    fn draw_button(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let text = match self.drawing {
            None => "Draw a line",
            Some(_) => "Draw another line",
        };
        if ui.button(text).clicked() {
            actions.push(Action::Draw);
        }
    }

    fn drawing_note(&self, ui: &mut Ui) {
        if self.is_drawing() {
            note(
                ui,
                "Click along a line on the map, and double-click or press Enter to finish.",
            );
        }
    }

    /// The layers to choose for the profile, or for the sections, which share them.
    fn choose_surfaces(&mut self, ui: &mut Ui, rasters: &[Candidate], what: &str) {
        for raster in rasters {
            let mut is_wanted = self.is_wanted(raster);
            let text = format!("{what} of {}", raster.name);
            let checkbox = egui::Checkbox::new(&mut is_wanted, text);
            if ui.add_enabled(raster.is_placed, checkbox).changed() {
                self.wanted.insert(raster.layer(), is_wanted);
            }
        }
    }

    fn show_sections(
        &mut self,
        ui: &mut Ui,
        rasters: &[Candidate],
        map: Option<&Crs>,
        actions: &mut Vec<Action>,
    ) {
        self.draw_button(ui, actions);
        self.drawing_note(ui);
        self.choose_surfaces(ui, rasters, "Sections");
        let surfaces: Vec<&Candidate> = self.in_profile(rasters).collect();
        if surfaces.is_empty() {
            note(ui, "Choose at least one layer.");
        }
        let line = self.drawing.as_ref().and_then(Measuring::line);
        (self.sectioning).show(ui, line, &surfaces, map, actions);
    }

    /// The sections of one layer, for a job.
    pub fn show_sections_of(
        &mut self,
        ui: &mut Ui,
        surface: &Candidate,
        map: Option<&Crs>,
        actions: &mut Vec<Action>,
    ) {
        self.draw_button(ui, actions);
        self.drawing_note(ui);
        let line = self.drawing.as_ref().and_then(Measuring::line);
        (self.sectioning).show(ui, line, &[surface], map, actions);
    }

    fn show_profile(&mut self, ui: &mut Ui, rasters: &[Candidate], actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            self.draw_button(ui, actions);
            if self.save_button(ui).clicked() {
                actions.extend(self.table(rasters));
            }
        });
        self.drawing_note(ui);
        self.choose_surfaces(ui, rasters, "Profile");
        match rasters.iter().filter(|it| self.is_wanted(it)).count() {
            0 => note(ui, "Choose at least one layer."),
            count if count > MOST_LINES => {
                note(
                    ui,
                    &format!("The uppermost {MOST_LINES} of them are shown."),
                );
            }
            _ => {}
        }
        let hint = "From an eye above the first corner of the line to the top of what stands above the last, over the uppermost layer of the profile";
        ui.checkbox(&mut self.sight.is_shown, "Line of sight")
            .on_hover_text(hint);
        if self.sight.is_shown {
            let sight = &mut self.sight;
            viewshed::heights(ui, &mut sight.eye_height, &mut sight.target_height);
            let in_metres = match &self.answer {
                Some((_, Ok(Answer::Profile(profile, _)))) => profile.in_metres,
                _ => true,
            };
            match self.line_of_sight() {
                Some(Ok(sight)) => {
                    note(ui, &sight_text(sizes::measures(ui.ctx()), sight, in_metres))
                }
                Some(Err(problem)) => warning(ui, &format!("Line of sight: {problem}")),
                None => {}
            }
        }
        if let Some((_, Ok(Answer::Profile(profile, values)))) = &self.answer {
            let length = profile.points.last().map(|last| geotiffy_core::Measure {
                value: last.distance,
                in_metres: profile.in_metres,
            });
            let text = format!(
                "{}, looked at in {} places",
                length_text(sizes::measures(ui.ctx()), length),
                profile.points.len()
            );
            note(ui, &text);
            for (layer, values) in values {
                let raster = rasters.iter().find(|it| it.layer() == *layer);
                if let (Some(raster), Err(problem)) = (raster, values) {
                    warning(ui, &format!("{}: {problem}", raster.name));
                }
            }
        }
    }

    /// The line of sight over the uppermost layer of the profile, while it is shown: worked out again when its heights or the
    /// profile change.
    fn line_of_sight(&mut self) -> Option<&Result<LineOfSight, String>> {
        let Some((_, Ok(Answer::Profile(profile, values)))) = &self.answer else {
            return None;
        };
        let sight = &mut self.sight;
        if !sight.is_shown {
            return None;
        }
        let heights = (sight.eye_height, sight.target_height);
        if sight
            .found
            .as_ref()
            .is_none_or(|(asked, _)| *asked != heights)
        {
            let ground = values.iter().find_map(|(_, values)| values.as_ref().ok());
            let found = match ground {
                Some(ground) => {
                    let metres = metres_of(ground.height_unit.as_deref());
                    (profile.line_of_sight(ground, heights.0 / metres, heights.1 / metres))
                        .map_err(|error| error.to_string())
                }
                None => Err("no layer of the profile can be read".into()),
            };
            sight.found = Some((heights, found));
        }
        sight.found.as_ref().map(|(_, found)| found)
    }

    /// The same, as it was last worked out.
    fn sight_found(&self) -> Option<&LineOfSight> {
        let (_, found) = self.sight.found.as_ref().filter(|_| self.sight.is_shown)?;
        found.as_ref().ok()
    }

    /// What the chart shows, to be saved.
    pub fn table(&self, rasters: &[Candidate]) -> Option<Action> {
        let (question, answer) = self.answer.as_ref()?;
        let (table, name) = match answer.as_ref().ok()? {
            Answer::Histogram(histogram) => {
                let name = self.chosen(rasters)?.name;
                (histogram.as_ref()?.table(), format!("{name}-histogram.csv"))
            }
            Answer::Profile(profile, values) => {
                let of = |layer: LayerId| rasters.iter().find(|it| it.layer() == layer);
                let mut values: Vec<_> = (values.iter())
                    .filter_map(|(layer, values)| Some((of(*layer)?.name, values.as_ref().ok()?)))
                    .map(|(name, values)| (name, &values.values[..]))
                    .collect();
                let sight: Option<Vec<Option<f64>>> = (self.sight_found())
                    .map(|sight| sight.line.iter().copied().map(Some).collect());
                if let Some(line) = &sight {
                    values.push(("Line of sight", line));
                }
                (profile.table(&values), "profile.csv".into())
            }
        };
        let sources = match question {
            Question::Histogram { source, .. } => vec![source.file.path().to_owned()],
            Question::Profile { sources, .. } => {
                let files = sources.iter().map(|(it, _)| it.file.path().to_owned());
                files.collect()
            }
        };
        Some(Action::SaveTable {
            table: Box::new(table),
            name,
            sources,
        })
    }

    pub fn show_chart(&mut self, ui: &mut Ui, rasters: &[Candidate]) {
        self.marked = None;
        if self.tool == Tool::Profile {
            self.line_of_sight();
        }
        if self.tool == Tool::Sections {
            self.marked = self.sectioning.show_chart(ui, rasters);
            return;
        }
        if self.tool == Tool::Water {
            match self.summing.water() {
                Some(filled) => chart::show_water(ui, &filled.water),
                None => {
                    _ = ui.weak(
                        "Click a hollow on the map to see how much water it holds at each level.",
                    )
                }
            }
            return;
        }
        if !self.has_chart() {
            ui.weak(match self.tool {
                Tool::Count | Tool::Zones | Tool::Volume | Tool::Compare | Tool::CutAndFill => {
                    "The numbers of this tool are in the panel Results."
                }
                Tool::Viewshed => "What the eye sees is drawn on the map, and its numbers are in the panel Analyse.",
                Tool::Survey => "The points are drawn on the map in the colours of their differences, and their numbers are in the panel Analyse.",
                Tool::Clearance => "Where each route comes closest to the ground is drawn on the map, and the numbers are in the panel Analyse.",
                Tool::Flow if self.flowing.asks() => "The way of the water, or the land that drains to a place, is drawn on the map, and its numbers are in the panel Analyse.",
                _ => "The tool in use makes a new file, which becomes a layer.",
            });
            return;
        }
        let is_for_tool = |question: &Question| match question {
            Question::Histogram { .. } => self.tool == Tool::Histogram,
            Question::Profile { .. } => self.tool == Tool::Profile,
        };
        let (question, answer) = match &self.answer {
            Some(answer) if is_for_tool(&answer.0) => answer,
            _ if self.asking.is_some() || self.question.is_some() => {
                ui.spinner();
                return;
            }
            _ => {
                ui.weak(match self.tool {
                    _ if rasters.is_empty() => "No raster layers yet.",
                    Tool::Profile if self.drawn().and_then(Measuring::line).is_none() => {
                        "Draw a line on the map to see the values along it."
                    }
                    _ => "Choose a layer in the panel Analyse.",
                });
                return;
            }
        };
        let name_of = |layer: LayerId| rasters.iter().find(|it| it.layer() == layer);
        match (question, answer) {
            (_, Err(problem)) => warning(ui, problem),
            (Question::Histogram { source, band, .. }, Ok(Answer::Histogram(histogram))) => {
                let Some(raster) = name_of(source.layer) else {
                    return;
                };
                let Some(histogram) = histogram else {
                    ui.weak("The band holds no data.");
                    return;
                };
                let about = match raster.info.bands.len() {
                    1 => raster.name.to_owned(),
                    _ => format!("{}, band {}", raster.name, band_name(raster.info, *band)),
                };
                let estimate = match histogram.is_estimate {
                    true => ". From some of its pixels, since it has many",
                    false => "",
                };
                ui.add(egui::Label::new(format!("{about}{estimate}")).truncate());
                let info = raster.info.bands.get(*band - 1);
                let unit = info.and_then(|info| info.unit.as_deref());
                let describe = format!("Histogram of {about}");
                chart::show_histogram(ui, histogram, unit.unwrap_or_default(), &describe);
            }
            (_, Ok(Answer::Profile(profile, values))) => {
                let used: Vec<LayerId> = values.iter().map(|(layer, _)| *layer).collect();
                self.colours.retain(|layer, _| used.contains(layer));
                for layer in used {
                    if !self.colours.contains_key(&layer) {
                        let is_free = |place: &usize| !self.colours.values().any(|it| it == place);
                        let free = (0..MOST_LINES).find(is_free).unwrap_or(0);
                        self.colours.insert(layer, free);
                    }
                }
                let lines: Vec<Line> = (values.iter())
                    .filter_map(|(layer, values)| {
                        let (raster, values) = (name_of(*layer)?, values.as_ref().ok()?);
                        Some(Line {
                            name: raster.name,
                            colour: self.colours[layer],
                            unit: values.unit.as_deref(),
                            values: &values.values,
                        })
                    })
                    .collect();
                let names: Vec<&str> = lines.iter().map(|line| line.name).collect();
                let sight = self.sight_found();
                let describe = match sight {
                    Some(_) => format!("Profile of {}, with the line of sight", names.join(", ")),
                    None => format!("Profile of {}", names.join(", ")),
                };
                let marked = chart::show_profile(ui, profile, 0.0, &lines, sight, &describe);
                self.marked = marked;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tool_list::find;

    #[test]
    fn each_heading_holds_its_tools_together_and_every_tool_is_listed_once() {
        for mut headings in [
            Tool::ALL.map(Tool::heading).to_vec(),
            shaping::Tool::ALL.map(shaping::Tool::heading).to_vec(),
        ] {
            headings.dedup();
            let mut once = headings.clone();
            once.sort_unstable();
            once.dedup();
            assert_eq!(once.len(), headings.len(), "{headings:?}");
        }
        let mut names = Tool::ALL.map(Tool::name).to_vec();
        names.extend(shaping::Tool::ALL.map(shaping::Tool::name));
        names.sort_unstable();
        names.dedup();
        // "Polygons" of rasters and "Polygons to lines" of shapes differ in their names, as all do.
        assert_eq!(names.len(), Tool::ALL.len() + shaping::Tool::ALL.len());
    }

    #[test]
    fn every_tool_is_the_first_that_its_own_name_finds() {
        let offered = offered(true, true);
        for entry in &offered {
            let found = find(&offered, &entry.name.to_uppercase());
            assert_eq!(found[0].name, entry.name);
        }
    }

    #[test]
    fn the_words_of_a_surveyor_find_the_tool_for_the_job() {
        let offered = offered(true, true);
        for (text, tool) in [
            ("stockpile", Tool::Volume),
            ("two surveys", Tool::CutAndFill),
            ("gcp", Tool::Survey),
            ("drone mission", Tool::Clearance),
            ("agl", Tool::Clearance),
            ("accuracy", Tool::Survey),
            ("cross sect", Tool::Sections),
            ("slope", Tool::Terrain),
            ("bare earth", Tool::NotGround),
            ("dtm", Tool::NotGround),
            ("flood", Tool::Water),
            ("watershed", Tool::Flow),
            ("NDVI", Tool::Calculate),
            ("isolines", Tool::Contours),
            ("align", Tool::LineUp),
            ("geoid", Tool::Heights),
            ("vertical datum", Tool::Heights),
        ] {
            let found = find(&offered, text);
            let is_it = |entry: &&Entry<Offered>| entry.tool == Offered::Tool(tool);
            assert!(found.iter().take(2).any(is_it), "{text}");
        }
        let found = find(&offered, "thiessen");
        assert_eq!(found[0].tool, Offered::Shape(shaping::Tool::Voronoi));
        assert!(find(&offered, "espresso").is_empty());
    }

    #[test]
    fn what_needs_a_layer_that_is_not_there_is_found_last_and_says_so() {
        let offered = offered(true, false);
        let all = find(&offered, " ");
        assert!(all.iter().all(|entry| entry.needs.is_none()));
        assert_eq!(all.len(), 25);
        let found = find(&offered, "polygons");
        assert_eq!(found[0].tool, Offered::Tool(Tool::Polygons));
        let needs: Vec<bool> = found.iter().map(|entry| entry.needs.is_some()).collect();
        assert!(needs.is_sorted() && needs.ends_with(&[true]), "{needs:?}");
    }
}
