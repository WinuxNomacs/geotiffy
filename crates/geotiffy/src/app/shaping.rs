//! The tools of the panel "Analyse" for a layer of points, lines or polygons: each makes shapes from its shapes, a buffer, hulls
//! and the rest, or gives them the values of a raster, and saves them as a new file, which becomes a layer (through
//! `selection.rs`). And the check of its shapes, whose problems lead to their features.

use crate::app::keyboard::Following;
use std::collections::{BTreeSet, HashMap};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Buffering, ColumnJoin, Corners, Crs, Draping, Ends, Features, Grouping, HeightsIn, Holds, Hull,
    LayerData, LayerId, LocationJoin, Map, Matches, Nearest, Numbers, OnProgress, Overlay,
    PolygonStatistic, Raster, Relation, ShapeProblem, ShapesMade, StatisticsIn, VORONOI_MARGIN,
    ValuesAt,
};

use super::heights;
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::making::{field, sized_field};
use super::sizes::{self, Grid, Typed};
use super::sources::{Candidate, Pick};
use super::styling::choice;
use super::tool_list::{Entry, ToolList};
use super::vectors::VectorShown;

/// Of the problems found, so many are listed.
const MOST_LISTED: usize = 200;

/// A layer of points, lines or polygons, as the panel offers it.
pub struct FeatureLayer<'a> {
    pub layer: LayerId,
    pub name: String,
    pub features: Arc<Features>,
    /// How many of its features are selected.
    pub selected: usize,
    pub selection: &'a BTreeSet<usize>,
    /// The system the tools take its features in, as [`system_of`] says.
    pub system: Option<Crs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Tool {
    #[default]
    Buffer,
    Dissolve,
    Hull,
    Centroids,
    Delaunay,
    Voronoi,
    Simplify,
    Densify,
    Outlines,
    Polygons,
    Parts,
    Check,
    Fix,
    Overlay(Overlay),
    Crossings,
    Split,
    JoinLocation,
    JoinColumn,
    CountIn,
    LengthsIn,
    Nearest,
    /// For the tools below, of a raster.
    ValuesAt,
    StatisticsIn,
    Drape,
}

impl Tool {
    pub const ALL: [Tool; 28] = [
        Tool::Buffer,
        Tool::Dissolve,
        Tool::Hull,
        Tool::Centroids,
        Tool::Delaunay,
        Tool::Voronoi,
        Tool::Simplify,
        Tool::Densify,
        Tool::Outlines,
        Tool::Polygons,
        Tool::Parts,
        Tool::Check,
        Tool::Fix,
        Tool::Overlay(Overlay::Clip),
        Tool::Overlay(Overlay::Difference),
        Tool::Overlay(Overlay::Intersection),
        Tool::Overlay(Overlay::SymmetricalDifference),
        Tool::Overlay(Overlay::Union),
        Tool::Crossings,
        Tool::Split,
        Tool::JoinLocation,
        Tool::JoinColumn,
        Tool::CountIn,
        Tool::LengthsIn,
        Tool::Nearest,
        Tool::ValuesAt,
        Tool::StatisticsIn,
        Tool::Drape,
    ];

    /// Whether it takes the values of a raster.
    fn takes_raster(self) -> bool {
        matches!(self, Tool::ValuesAt | Tool::StatisticsIn | Tool::Drape)
    }

    /// Whether it takes the features of another layer too.
    fn takes_other(self) -> bool {
        matches!(
            self,
            Tool::Overlay(_)
                | Tool::Crossings
                | Tool::Split
                | Tool::JoinLocation
                | Tool::JoinColumn
                | Tool::CountIn
                | Tool::LengthsIn
                | Tool::Nearest
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Tool::Buffer => "Buffer",
            Tool::Dissolve => "Dissolve",
            Tool::Hull => "Hull",
            Tool::Centroids => "Centroids",
            Tool::Delaunay => "Delaunay triangles",
            Tool::Voronoi => "Voronoi polygons",
            Tool::Simplify => "Simplify",
            Tool::Densify => "Densify",
            Tool::Outlines => "Polygons to lines",
            Tool::Polygons => "Lines to polygons",
            Tool::Parts => "Parts",
            Tool::Check => "Check shapes",
            Tool::Fix => "Fix shapes",
            Tool::Overlay(Overlay::Clip) => "Clip",
            Tool::Overlay(Overlay::Difference) => "Difference",
            Tool::Overlay(Overlay::Intersection) => "Intersection",
            Tool::Overlay(Overlay::SymmetricalDifference) => "Symmetrical difference",
            Tool::Overlay(Overlay::Union) => "Union",
            Tool::Crossings => "Points where lines cross",
            Tool::Split => "Split with lines",
            Tool::JoinLocation => "Join by location",
            Tool::JoinColumn => "Join by a column",
            Tool::CountIn => "Count points in polygons",
            Tool::LengthsIn => "Lengths of lines in polygons",
            Tool::Nearest => "Nearest",
            Tool::ValuesAt => "Values at points",
            Tool::StatisticsIn => "Statistics in polygons",
            Tool::Drape => "Heights from a raster",
        }
    }

    /// The heading it is listed under.
    pub fn heading(self) -> &'static str {
        match self {
            Tool::Buffer
            | Tool::Dissolve
            | Tool::Hull
            | Tool::Centroids
            | Tool::Delaunay
            | Tool::Voronoi
            | Tool::Simplify
            | Tool::Densify
            | Tool::Outlines
            | Tool::Polygons
            | Tool::Parts
            | Tool::Check
            | Tool::Fix => "Shapes",
            Tool::Overlay(_) | Tool::Crossings | Tool::Split => "Two layers",
            Tool::JoinLocation
            | Tool::JoinColumn
            | Tool::CountIn
            | Tool::LengthsIn
            | Tool::Nearest => "Joins and counts",
            Tool::ValuesAt | Tool::StatisticsIn | Tool::Drape => "Values of a raster",
        }
    }

    /// What else people call it, or look for when it is what they need.
    pub fn words(self) -> &'static str {
        match self {
            Tool::Buffer => "around distance grow shrink offset margin",
            Tool::Dissolve => "merge unite combine",
            Tool::Hull => "convex concave outline envelope around",
            Tool::Centroids => "middle centre center points",
            Tool::Delaunay => "tin mesh surface",
            Tool::Voronoi => "thiessen nearest areas",
            Tool::Simplify => "generalize generalise fewer corners reduce smooth",
            Tool::Densify => "more corners vertices",
            Tool::Outlines => "borders boundary convert",
            Tool::Polygons => "close convert areas",
            Tool::Parts => "multipart singlepart explode split",
            Tool::Check => "validity valid errors geometry topology",
            Tool::Fix => "repair mend make valid geometry",
            Tool::Overlay(Overlay::Clip) => "cut crop inside mask",
            Tool::Overlay(Overlay::Difference) => "erase subtract outside minus",
            Tool::Overlay(Overlay::Intersection) => "overlap overlay both",
            Tool::Overlay(Overlay::SymmetricalDifference) => "overlay xor either",
            Tool::Overlay(Overlay::Union) => "overlay combine merge",
            Tool::Crossings => "intersections nodes",
            Tool::Split => "cut divide",
            Tool::JoinLocation => "spatial attributes",
            Tool::JoinColumn => "attributes table csv values key",
            Tool::CountIn => "number how many",
            Tool::LengthsIn => "sum total roads",
            Tool::Nearest => "closest distance near join",
            Tool::ValuesAt => "sample extract heights raster",
            Tool::StatisticsIn => "zonal mean average raster",
            Tool::Drape => "elevation z drape 3d",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Tool::Buffer => {
                "A polygon around each feature, at the distance from it. A negative distance shrinks polygons."
            }
            Tool::Dissolve => {
                "Features with the same values become one, without the borders between them. Each keeps the values of the first."
            }
            Tool::Hull => "A polygon around the features, without inward corners.",
            Tool::Centroids => "A point at the middle of each feature.",
            Tool::Delaunay => {
                "Triangles between all corners of the features, as close to even as they can be, with the heights of the corners. The edges of lines and polygons stay edges of triangles."
            }
            Tool::Voronoi => {
                "A polygon around each corner of the features, the area nearer to it than to any other, with the values of its feature."
            }
            Tool::Simplify => {
                "Fewer corners, each line moving at most the tolerance. Borders that polygons share stay shared."
            }
            Tool::Densify => "More corners, so that no edge is longer than this.",
            Tool::Outlines => "The outlines of polygons, and of their holes, as lines.",
            Tool::Polygons => "Each closed line becomes a polygon.",
            Tool::Parts => "Each part of a feature of several becomes a feature of its own.",
            Tool::Check => {
                "Finds outlines that cross themselves, rings of fewer than 3 corners, holes outside their polygon and the like."
            }
            Tool::Fix => {
                "Mends what the check finds: an outline that crosses itself becomes polygons that do not, for one."
            }
            Tool::Overlay(Overlay::Clip) => {
                "The parts of the features inside the polygons of the other layer, with their own values."
            }
            Tool::Overlay(Overlay::Difference) => {
                "The parts of the features outside the polygons of the other layer, with their own values."
            }
            Tool::Overlay(Overlay::Intersection) => {
                "A feature for each part where a feature and a polygon of the other layer overlap, with the values of both."
            }
            Tool::Overlay(Overlay::SymmetricalDifference) => {
                "Of two layers of polygons, what only one of them covers, with the values of the one that covers it."
            }
            Tool::Overlay(Overlay::Union) => {
                "Of two layers of polygons, each place once: where they overlap with the values of both, and the rest with those of one."
            }
            Tool::Crossings => {
                "A point where the lines cross those of the other layer, or each other, with the values of both."
            }
            Tool::Split => {
                "The lines and polygons cut where the lines of the other layer cross them, each piece with its own values."
            }
            Tool::JoinLocation => {
                "Each feature gets the values of the other layer's features that pass a test against it."
            }
            Tool::JoinColumn => {
                "Each feature gets the values of the other's rows that hold the same in a column. The other may be a table."
            }
            Tool::CountIn => "Each polygon gets the number of the other layer's points inside it.",
            Tool::LengthsIn => {
                "Each polygon gets the length of the other layer's lines inside it, and how many lie in it."
            }
            Tool::Nearest => {
                "Each feature gets the values of the nearest of the other layer's features, and how far it is."
            }
            Tool::ValuesAt => {
                "Each point gets the value of a raster there, between the four nearest pixels, in a new column."
            }
            Tool::StatisticsIn => {
                "Each polygon gets numbers about the pixels of a raster whose middle lies inside it, a column each."
            }
            Tool::Drape => "Each corner gets the height of a raster under it.",
        }
    }
}

/// How a test of a join by location reads in the panel.
fn test_name(test: Relation) -> &'static str {
    match test {
        Relation::Intersects => "intersects",
        Relation::Touches => "touches",
        Relation::Within => "is within",
        Relation::Contains => "contains",
        Relation::Crosses => "crosses",
        Relation::Overlaps => "overlaps",
        Relation::Equals => "equals",
        Relation::Apart => "is apart from",
    }
}

/// What a feature gets that matches several of the other's, as the panel names it: by location, or by a column.
fn matches_name(matches: Matches, by_location: bool) -> &'static str {
    match (matches, by_location) {
        (Matches::Each, _) => "each, a feature of its own",
        (Matches::Most, true) => "the one it overlaps most",
        (Matches::Most, false) => "the first",
        (Matches::Summaries, _) => "their count, sums, means, lowest and highest",
    }
}

/// How a statistic of the pixels in polygons reads in the panel.
fn statistic_name(statistic: PolygonStatistic) -> &'static str {
    match statistic {
        PolygonStatistic::Pixels => "pixels with data",
        PolygonStatistic::Sum => "sum",
        PolygonStatistic::Mean => "mean",
        PolygonStatistic::Median => "median",
        PolygonStatistic::Lowest => "lowest",
        PolygonStatistic::Highest => "highest",
        PolygonStatistic::Range => "range",
        PolygonStatistic::Spread => "spread (the standard deviation)",
        PolygonStatistic::MostCommon => "most common value",
        PolygonStatistic::Shares => "share of each value",
    }
}

/// The other layer of a tool that takes two, as the panel offers it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Partner {
    Layer(LayerId),
    /// Its own lines, for the points where lines cross.
    Itself,
    /// The table read from a file, for a join by a column.
    Table,
}

/// The features of another layer that a tool takes.
#[derive(Debug, Clone, PartialEq)]
pub struct With {
    pub other: Other,
    /// Only those selected in the other layer.
    pub only_selected: bool,
}

#[derive(Debug, Clone)]
pub enum Other {
    Layer(LayerId),
    /// A table read from a file, which is no layer.
    Table(Arc<Features>),
}

impl PartialEq for Other {
    fn eq(&self, other: &Other) -> bool {
        match (self, other) {
            (Other::Layer(layer), Other::Layer(other)) => layer == other,
            (Other::Table(table), Other::Table(other)) => Arc::ptr_eq(table, other),
            _ => false,
        }
    }
}

/// What is made, and how.
#[derive(Debug, Clone, PartialEq)]
pub enum Recipe {
    Buffer(Buffering),
    /// By these columns, counted from 0.
    Dissolve(Vec<usize>),
    Hull(Hull, Grouping),
    Centroids {
        inside: bool,
    },
    Delaunay,
    /// With the margin around the corners, in percent of their width and height.
    Voronoi(f64),
    Simplify(f64),
    Densify(f64),
    Outlines,
    Polygons {
        /// Every area that the lines enclose, where they cross or meet too, and not only each closed line.
        enclosed: bool,
    },
    Parts,
    Fix,
    Overlay(Overlay, With),
    /// Without another layer, where its own lines cross each other.
    Crossings(Option<With>),
    Split(With),
    JoinLocation(LocationJoin, With),
    JoinColumn(ColumnJoin, With),
    /// With the column of the other that weighs each point, counted from 0.
    CountIn(Option<usize>, With),
    LengthsIn(With),
    Nearest(Nearest, With),
    /// With the raster layer whose values they take.
    ValuesAt(ValuesAt, LayerId),
    StatisticsIn(StatisticsIn, LayerId),
    Drape(Draping, LayerId),
    /// Of the tool "Convert heights", which is not in the list of these.
    Heights {
        held: HeightsIn,
        way: heights::Way,
        /// What the heights are measured in.
        unit: &'static str,
        /// The user was told that models are downloaded for it.
        downloads: bool,
    },
}

impl Recipe {
    /// The other layer it takes, if any.
    pub fn with(&self) -> Option<&With> {
        match self {
            Recipe::Overlay(_, with)
            | Recipe::Crossings(Some(with))
            | Recipe::Split(with)
            | Recipe::JoinLocation(_, with)
            | Recipe::JoinColumn(_, with)
            | Recipe::CountIn(_, with)
            | Recipe::LengthsIn(with)
            | Recipe::Nearest(_, with) => Some(with),
            _ => None,
        }
    }

    /// The raster layer whose values it gives the features, if any.
    pub fn raster(&self) -> Option<LayerId> {
        match self {
            Recipe::ValuesAt(_, raster)
            | Recipe::StatisticsIn(_, raster)
            | Recipe::Drape(_, raster) => Some(*raster),
            _ => None,
        }
    }

    /// What the name of the new file ends in.
    pub fn file_name(&self) -> &'static str {
        match self {
            Recipe::Buffer(_) => "buffer",
            Recipe::Dissolve(_) => "dissolved",
            Recipe::Hull(..) => "hull",
            Recipe::Centroids { inside: false } => "centroids",
            Recipe::Centroids { inside: true } => "points",
            Recipe::Delaunay => "triangles",
            Recipe::Voronoi(_) => "voronoi",
            Recipe::Simplify(_) => "simplified",
            Recipe::Densify(_) => "densified",
            Recipe::Outlines => "outlines",
            Recipe::Polygons { .. } => "polygons",
            Recipe::Parts => "parts",
            Recipe::Fix => "fixed",
            Recipe::Overlay(Overlay::Clip, _) => "clipped",
            Recipe::Overlay(Overlay::Difference, _) => "difference",
            Recipe::Overlay(Overlay::Intersection, _) => "intersection",
            Recipe::Overlay(Overlay::SymmetricalDifference, _) => "symmetrical-difference",
            Recipe::Overlay(Overlay::Union, _) => "union",
            Recipe::Crossings(_) => "crossings",
            Recipe::Split(_) => "split",
            Recipe::JoinLocation(..) | Recipe::JoinColumn(..) => "joined",
            Recipe::CountIn(..) => "counted",
            Recipe::LengthsIn(_) => "lengths",
            Recipe::Nearest(..) => "nearest",
            Recipe::ValuesAt(..) => "values",
            Recipe::StatisticsIn(..) => "statistics",
            Recipe::Drape(..) => "draped",
            Recipe::Heights { .. } => "heights",
        }
    }

    /// What the user is told of the features left out, or of the corners that became one.
    fn left_out_text(&self, left_out: usize) -> String {
        let why = match self {
            Recipe::Delaunay | Recipe::Voronoi(_) => {
                return match left_out {
                    0 => String::new(),
                    1 => {
                        " 1 corner lies at the place of another feature's, and became one with it."
                            .into()
                    }
                    left_out => format!(
                        " {left_out} corners lie at the places of other features', and became one with them."
                    ),
                };
            }
            Recipe::JoinLocation(..) | Recipe::JoinColumn(..) | Recipe::Nearest(..) => {
                "has no match"
            }
            _ => "gave no shape",
        };
        match left_out {
            0 => String::new(),
            1 => format!(" 1 {why}, and is left out."),
            left_out => {
                let why = why.replacen("has ", "have ", 1);
                format!(" {left_out} {why}, and are left out.")
            }
        }
    }

    /// Makes shapes from those of the features, or of those among `among`, with the problems that could not be fixed and
    /// what the user is told of the values they took. `other` is the other layer of a tool that takes two, and its features
    /// to use; the others do not use it. `raster` is the raster of a tool that takes one, opened.
    pub fn make(
        &self,
        features: &Features,
        among: Option<&[usize]>,
        (other, other_among): (&Features, Option<&[usize]>),
        raster: Option<&Raster>,
        on_progress: OnProgress,
    ) -> geotiffy_core::Result<(ShapesMade, Vec<ShapeProblem>, String)> {
        let opened = || raster.expect("opened for the tools that take a raster");
        let valued = |features, told: [Option<String>; 2]| {
            let told = told.into_iter().flatten().collect::<Vec<_>>().concat();
            (
                ShapesMade {
                    features,
                    left_out: 0,
                },
                Vec::new(),
                told,
            )
        };
        let made = match self {
            Recipe::ValuesAt(how, _) => {
                let made = features.values_at(opened(), how, among, on_progress)?;
                let told = [
                    counted(
                        made.without_value,
                        "point lies beside the raster or on a pixel without data, and has no value",
                        "points lie beside the raster or on pixels without data, and have no value",
                    ),
                    counted(
                        made.several,
                        "feature has several points, and no value: \"Parts\" makes a feature of each",
                        "features have several points, and no value: \"Parts\" makes a feature of each",
                    ),
                ];
                return Ok(valued(made.features, told));
            }
            Recipe::StatisticsIn(how, _) => {
                let made = features.statistics_in(opened(), how, among, on_progress)?;
                let told = [
                    counted(
                        made.without_value,
                        "polygon holds no pixel with data, and has no values",
                        "polygons hold no pixel with data, and have no values",
                    ),
                    counted(
                        made.too_small,
                        "polygon is too small to hold the middle of a pixel, and took the pixel under it",
                        "polygons are too small to hold the middle of a pixel, and took the pixels under them",
                    ),
                ];
                return Ok(valued(made.features, told));
            }
            Recipe::Drape(how, _) => {
                let made = features.drape(opened(), how, among, on_progress)?;
                let told = [
                    counted(
                        made.kept,
                        "feature keeps its own heights where the raster has no value",
                        "features keep their own heights where the raster has no value",
                    ),
                    counted(
                        made.between,
                        "corner where the raster has no value took its height from the nearest corners that have one",
                        "corners where the raster has no value took their height from the nearest corners that have one",
                    ),
                ];
                return Ok(valued(made.features, told));
            }
            Recipe::Heights {
                held,
                way,
                unit,
                downloads,
            } => {
                let models = heights::models();
                models.complete(
                    *way,
                    *downloads,
                    "The tool \"Convert heights\"",
                    on_progress,
                )?;
                let (features, made) =
                    features.convert_heights(*held, *way, Some(unit), &models)?;
                let place = match held {
                    HeightsIn::Shapes => "corner",
                    HeightsIn::Column(_) => "feature",
                };
                let told = heights::converted_text(*way, &made, place);
                return Ok(valued(features, [Some(format!(" {told}")), None]));
            }
            Recipe::Buffer(how) => features.buffer(how, among, on_progress),
            Recipe::Dissolve(by) => features.dissolve(by, among, on_progress),
            Recipe::Hull(hull, grouping) => features.hulls(*hull, grouping, among, on_progress),
            Recipe::Centroids { inside } => features.centroids(*inside, among, on_progress),
            Recipe::Delaunay => features.delaunay(among, on_progress),
            Recipe::Voronoi(margin) => features.voronoi(*margin, among, on_progress),
            Recipe::Simplify(tolerance) => features.simplify(*tolerance, among, on_progress),
            Recipe::Densify(longest) => features.densify(*longest, among, on_progress),
            Recipe::Outlines => features.outlines(among, on_progress),
            Recipe::Polygons { enclosed: false } => features.lines_to_polygons(among, on_progress),
            Recipe::Polygons { enclosed: true } => features.enclosed(among, on_progress),
            Recipe::Parts => features.parts(among, on_progress),
            Recipe::Fix => {
                let (made, problems) = features.fix_shapes(among, on_progress)?;
                return Ok((made, problems, String::new()));
            }
            Recipe::Overlay(how, _) => {
                features.overlay(*how, other, among, other_among, on_progress)
            }
            Recipe::Crossings(None) => features.crossings(None, among, None, on_progress),
            Recipe::Crossings(Some(_)) => {
                features.crossings(Some(other), among, other_among, on_progress)
            }
            Recipe::Split(_) => features.split(other, among, other_among, on_progress),
            Recipe::JoinLocation(join, _) => {
                features.join_by_location(other, join, among, other_among, on_progress)
            }
            Recipe::JoinColumn(join, _) => {
                features.join_by_column(other, join, among, other_among, on_progress)
            }
            Recipe::CountIn(weight, _) => {
                features.count_in(other, *weight, among, other_among, on_progress)
            }
            Recipe::LengthsIn(_) => features.lengths_in(other, among, other_among, on_progress),
            Recipe::Nearest(nearest, _) => {
                features.nearest(other, nearest, among, other_among, on_progress)
            }
        };
        made.map(|made| (made, Vec::new(), String::new()))
    }
}

/// A sentence on `count` of something, in the words for one or for several, led by a space, or none for 0.
fn counted(count: usize, one: &str, several: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!(" 1 {one}.")),
        _ => Some(format!(" {count} {several}.")),
    }
}

/// What the user is told of shapes made from `used` features by `recipe`, and saved in a file, with what `make` tells.
pub fn made_text(
    (used, recipe): (usize, &Recipe),
    (made, problems, told): (&ShapesMade, &[ShapeProblem], &str),
    file: &Path,
) -> String {
    let features = |count: usize| match count {
        1 => "1 feature".to_owned(),
        count => format!("{count} features"),
    };
    let mut text = format!(
        "Made {} from {}, saved in {}.",
        features(made.features.len()),
        used,
        file.display()
    );
    text.push_str(&recipe.left_out_text(made.left_out));
    for problem in problems {
        text.push_str(&format!(
            " Feature {} cannot be fixed ({}), and is kept as it was.",
            problem.feature, problem.problem
        ));
    }
    text.push_str(told);
    text
}

/// What has been found of the shapes of a layer, and of which of its features.
struct Checked {
    layer: LayerId,
    /// Those that were checked, the same as the layer still has.
    features: Arc<Features>,
    found: Result<Vec<ShapeProblem>, String>,
}

/// A check that goes on.
struct Checking {
    layer: LayerId,
    features: Arc<Features>,
    progress: Progress,
    job: Job<Result<Vec<ShapeProblem>, String>>,
}

/// The state of the shape tools in the panel "Analyse".
pub struct Shaping {
    pub tool: Tool,
    tools: ToolList,
    pub layer: Option<LayerId>,
    only_selected: bool,
    distance: Typed,
    ends: Ends,
    corners: Corners,
    dissolve: bool,
    /// The columns that group features, for dissolving and hulls.
    by: Vec<String>,
    /// Around each feature, for hulls, else around all those of the same values.
    each: bool,
    concave: bool,
    concavity: String,
    inside: bool,
    /// Of the rectangle that cuts Voronoi polygons, in percent.
    margin: String,
    tolerance: Typed,
    longest: Typed,
    enclosed: bool,
    /// The other layer, for the tools that take two, once one is chosen. Until then it follows the map.
    partner: Option<Partner>,
    /// Only the features selected in the other layer.
    partner_selected: bool,
    /// A feature of the other is a match when it passes one of these, for a join by location.
    tests: Vec<Relation>,
    matches: Matches,
    leave_out: bool,
    /// The columns of the layer and of the other, by their names, for a join by a column.
    column: Option<String>,
    other_column: Option<String>,
    /// The column of the other's points that weighs each, when they are counted.
    weight: Option<String>,
    count: String,
    within: Typed,
    /// The table read from a file for a join by a column, and the reading of one.
    table: Option<Arc<Features>>,
    reading_table: Option<Job<Result<Option<Features>, String>>>,
    table_problem: Option<String>,
    /// The raster, and its band, for the tools that take one.
    raster: Pick,
    all_bands: bool,
    nearest: bool,
    /// The name of the new column, or the start of those of the statistics. Empty for the name of the raster's file.
    named: String,
    statistics: Vec<PolygonStatistic>,
    above: String,
    along_edges: bool,
    checking: Option<Checking>,
    checked: Option<Checked>,
    /// What the button "Make a new file" makes, while it is shown.
    #[cfg(test)]
    pub offered: Option<(LayerId, Recipe, bool)>,
}

impl Shaping {
    pub fn new() -> Self {
        Shaping {
            tool: Tool::default(),
            tools: ToolList::default(),
            layer: None,
            only_selected: false,
            distance: Typed::default(),
            ends: Ends::Round,
            corners: Corners::Round,
            dissolve: false,
            by: Vec::new(),
            each: false,
            concave: false,
            concavity: "2".into(),
            inside: false,
            margin: VORONOI_MARGIN.to_string(),
            tolerance: Typed::default(),
            longest: Typed::default(),
            enclosed: false,
            partner: None,
            partner_selected: false,
            tests: vec![Relation::Intersects],
            matches: Matches::Each,
            leave_out: false,
            column: None,
            other_column: None,
            weight: None,
            count: "1".into(),
            within: Typed::default(),
            table: None,
            reading_table: None,
            table_problem: None,
            raster: Pick::default(),
            all_bands: false,
            nearest: false,
            named: String::new(),
            statistics: vec![
                PolygonStatistic::Pixels,
                PolygonStatistic::Mean,
                PolygonStatistic::Lowest,
                PolygonStatistic::Highest,
            ],
            above: "0".into(),
            along_edges: false,
            checking: None,
            checked: None,
            #[cfg(test)]
            offered: None,
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.checking.is_none() && self.reading_table.is_none()
    }

    pub fn stop(&self) {
        if let Some(checking) = &self.checking {
            checking.progress.stop();
        }
    }

    /// Reads a table for a join by a column, from the file that `ask` finds out, in the thread that reads it.
    pub fn read_table(
        &mut self,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Vec<PathBuf>, String> + Send + 'static,
    ) {
        let job = Job::start(context, move || match ask()?.first() {
            Some(file) => {
                let table = Features::open_table(file, None, &mut |_| ControlFlow::Continue(()));
                (table.map(Some)).map_err(|error| super::table::sentence(&error.to_string()))
            }
            None => Ok(None),
        });
        self.reading_table = Some(job);
    }

    /// Takes in the problems found, and the table read, once they are.
    fn receive(&mut self) {
        if let Some(job) = self.reading_table.take() {
            match job.result() {
                None => self.reading_table = Some(job),
                Some(Some(Ok(None))) => {}
                Some(Some(Ok(Some(table)))) => {
                    self.table = Some(Arc::new(table));
                    self.partner = Some(Partner::Table);
                    self.other_column = None;
                    self.table_problem = None;
                }
                Some(Some(Err(problem))) => self.table_problem = Some(problem),
                Some(None) => {
                    self.table_problem = Some("Reading the table stopped unexpectedly.".into())
                }
            }
        }
        let Some(checking) = self.checking.take() else {
            return;
        };
        match checking.job.result() {
            None => self.checking = Some(checking),
            Some(found) => {
                let stopped = || Err("The check stopped unexpectedly.".into());
                self.checked = Some(Checked {
                    layer: checking.layer,
                    features: checking.features,
                    found: found.unwrap_or_else(stopped),
                });
            }
        }
    }

    /// `making` is how far shapes being made are, while they are. `rasters` are those whose values the features can take.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        (layers, rasters): (&[FeatureLayer], &[Candidate]),
        making: Option<&Progress>,
        actions: &mut Vec<Action>,
    ) {
        self.receive();
        #[cfg(test)]
        {
            self.offered = None;
        }
        let shown = (layers.iter()).find(|it| Some(it.layer) == self.layer);
        let Some(chosen) = shown.or(layers.first()) else {
            ui.weak("No layers of points, lines or polygons yet.");
            return;
        };
        self.layer = Some(chosen.layer);
        choice(ui, "Layer:", &chosen.name, |ui| {
            for layer in layers {
                ui.selectable_value(&mut self.layer, Some(layer.layer), &layer.name);
            }
        });
        let tools = Tool::ALL.map(|tool| Entry {
            tool,
            name: tool.name(),
            heading: tool.heading(),
            words: tool.words(),
            inside: None,
            needs: None,
        });
        if let Some(tool) = self.tools.show(ui, "Make:", self.tool, &tools) {
            self.tool = tool;
        }
        note(ui, self.tool.about());
        let selected = match chosen.selected {
            0 => "Only the selected features".to_owned(),
            1 => "Only the selected feature".to_owned(),
            count => format!("Only the {count} selected features"),
        };
        let only_selected = &mut self.only_selected;
        ui.add_enabled_ui(chosen.selected > 0, |ui| {
            ui.checkbox(only_selected, selected)
        });
        let only_selected = self.only_selected && chosen.selected > 0;
        let partner =
            (self.tool.takes_other()).then(|| self.show_with(ui, layers, chosen, actions));
        if self.tool.takes_raster() {
            self.raster.choose(ui, "Raster:", "Band:", rasters, None);
        }
        let raster = (self.raster.chosen(rasters, None))
            .ok_or_else(|| "Open a raster whose values the features are to take.".to_owned());
        let with = || {
            (partner.as_ref().and_then(|(with, _)| with.clone()))
                .ok_or_else(|| "Choose the other layer.".to_owned())
        };
        // The layer itself, for the tools that take no other.
        let other =
            (partner.as_ref()).map_or_else(|| chosen.features.clone(), |(_, it)| it.clone());
        ui.separator();
        let grid = Grid::of(chosen.system.as_ref());
        let recipe = match self.tool {
            Tool::Check => return self.show_check(ui, chosen, only_selected, actions),
            Tool::Buffer => self.show_buffer(ui, &grid),
            Tool::Dissolve => {
                self.choose_columns(ui, chosen, "Features with the same values of:");
                note(ui, "With none chosen, all become one.");
                Ok(Recipe::Dissolve(columns_of(chosen, &self.by)))
            }
            Tool::Hull => self.show_hull(ui, chosen),
            Tool::Centroids => {
                ui.checkbox(&mut self.inside, "Inside each shape")
                    .on_hover_text("The middle of a curved shape can lie outside it: this puts the point on the shape");
                Ok(Recipe::Centroids {
                    inside: self.inside,
                })
            }
            Tool::Delaunay => Ok(Recipe::Delaunay),
            Tool::Voronoi => {
                let hint = "How far the rectangle that cuts the polygons around the outside reaches beyond the corners, in percent of their width and height";
                field(ui, "Margin:", &mut self.margin, "", hint);
                match number(&self.margin, "The margin") {
                    Ok(margin) if margin >= 0.0 => Ok(Recipe::Voronoi(margin)),
                    Ok(_) => Err("The margin cannot be less than 0.".into()),
                    Err(problem) => Err(problem),
                }
            }
            Tool::Simplify => {
                let hint = "How far a line may move";
                length_field(ui, "Tolerance:", &mut self.tolerance, &grid, ("", hint));
                positive_length(&self.tolerance, &grid, "The tolerance").map(Recipe::Simplify)
            }
            Tool::Densify => {
                let hint = "Longer ones get corners between their ends";
                length_field(ui, "Longest edge:", &mut self.longest, &grid, ("", hint));
                positive_length(&self.longest, &grid, "The longest edge").map(Recipe::Densify)
            }
            Tool::Outlines => Ok(Recipe::Outlines),
            Tool::Polygons => {
                ui.checkbox(&mut self.enclosed, "Every area that the lines enclose")
                    .on_hover_text("Lines are cut where they cross or meet, and each area that they close in together becomes a polygon, not only each closed line");
                Ok(Recipe::Polygons {
                    enclosed: self.enclosed,
                })
            }
            Tool::Parts => Ok(Recipe::Parts),
            Tool::Fix => Ok(Recipe::Fix),
            Tool::Overlay(how) => with().map(|with| Recipe::Overlay(how, with)),
            Tool::Crossings => Ok(Recipe::Crossings(partner.and_then(|(with, _)| with))),
            Tool::Split => with().map(Recipe::Split),
            Tool::JoinLocation => self
                .show_location_join(ui)
                .and_then(|join| with().map(|with| Recipe::JoinLocation(join, with))),
            Tool::JoinColumn => self
                .show_column_join(ui, chosen, &other)
                .and_then(|join| with().map(|with| Recipe::JoinColumn(join, with))),
            Tool::CountIn => {
                let weight = self.choose_weight(ui, &other);
                with().map(|with| Recipe::CountIn(weight, with))
            }
            Tool::LengthsIn => with().map(Recipe::LengthsIn),
            Tool::Nearest => self
                .show_nearest(ui, &grid)
                .and_then(|nearest| with().map(|with| Recipe::Nearest(nearest, with))),
            Tool::ValuesAt | Tool::StatisticsIn | Tool::Drape => {
                raster.and_then(|raster| self.show_from_raster(ui, raster))
            }
        };
        ui.separator();
        if let Some(progress) = making {
            note(ui, "Making shapes");
            ui.horizontal(|ui| {
                let stop = egui::Button::new("Stop making shapes").small();
                if ui.add_enabled(!progress.is_stopping(), stop).clicked() {
                    progress.stop();
                }
                ui.add(egui::ProgressBar::new(progress.done()).show_percentage());
            });
            return;
        }
        match recipe {
            Ok(recipe) => {
                #[cfg(test)]
                {
                    self.offered = Some((chosen.layer, recipe.clone(), only_selected));
                }
                if ui.button("Make a new file").clicked() {
                    actions.push(Action::MakeShapes(chosen.layer, recipe, only_selected));
                }
            }
            Err(problem) => warning(ui, &problem),
        }
    }

    fn show_buffer(&mut self, ui: &mut Ui, grid: &Grid) -> Result<Recipe, String> {
        let hint = "A negative distance shrinks polygons";
        length_field(ui, "Distance:", &mut self.distance, grid, ("", hint));
        let ends = |ends| match ends {
            Ends::Round => "round",
            Ends::Square => "square",
            Ends::Flat => "flat",
        };
        choice(ui, "Ends of lines:", ends(self.ends), |ui| {
            for kind in [Ends::Round, Ends::Square, Ends::Flat] {
                ui.selectable_value(&mut self.ends, kind, ends(kind));
            }
        });
        let corners = |corners| match corners {
            Corners::Round => "round",
            Corners::Mitred => "sharp",
            Corners::Bevelled => "cut off",
        };
        choice(ui, "Corners:", corners(self.corners), |ui| {
            for kind in [Corners::Round, Corners::Mitred, Corners::Bevelled] {
                ui.selectable_value(&mut self.corners, kind, corners(kind));
            }
        });
        ui.checkbox(&mut self.dissolve, "Join the polygons that overlap");
        let distance = length(&self.distance, grid, "The distance")?;
        if distance == 0.0 {
            return Err("The distance cannot be 0.".into());
        }
        Ok(Recipe::Buffer(Buffering {
            distance,
            ends: self.ends,
            corners: self.corners,
            dissolve: self.dissolve,
        }))
    }

    fn show_hull(&mut self, ui: &mut Ui, chosen: &FeatureLayer) -> Result<Recipe, String> {
        ui.checkbox(&mut self.concave, "Concave, closer to the features");
        if self.concave {
            let hint = "2 makes a tight hull, a smaller number a tighter one, and a larger one a hull nearer to the convex one";
            field(ui, "Concavity:", &mut self.concavity, "", hint);
        }
        ui.checkbox(&mut self.each, "Around each feature");
        if !self.each {
            self.choose_columns(ui, chosen, "Around the features with the same values of:");
            note(ui, "With none chosen, one hull goes around all.");
        }
        let hull = match self.concave {
            true => Hull::Concave(positive(&self.concavity, "The concavity")?),
            false => Hull::Convex,
        };
        let grouping = match (self.each, columns_of(chosen, &self.by)) {
            (true, _) => Grouping::Each,
            (false, by) if by.is_empty() => Grouping::All,
            (false, by) => Grouping::By(by),
        };
        Ok(Recipe::Hull(hull, grouping))
    }

    /// The choice of the other layer, and of its features: the recipe's, which is none for a layer's own lines, and the
    /// features themselves.
    fn show_with(
        &mut self,
        ui: &mut Ui,
        layers: &[FeatureLayer],
        chosen: &FeatureLayer,
        actions: &mut Vec<Action>,
    ) -> (Option<With>, Arc<Features>) {
        let itself = self.tool == Tool::Crossings;
        let table = self.table.clone().filter(|_| self.tool == Tool::JoinColumn);
        let is_offered = |partner: &Partner| match partner {
            Partner::Layer(layer) => layers.iter().any(|it| it.layer == *layer),
            Partner::Itself => itself,
            Partner::Table => table.is_some(),
        };
        let partner = match self.partner.filter(is_offered) {
            Some(partner) => partner,
            None if itself => Partner::Itself,
            // Another layer, which is what is meant most often: the lowest, which stays as new layers come on top.
            None => {
                let another = layers.iter().rev().find(|it| it.layer != chosen.layer);
                Partner::Layer(another.unwrap_or(chosen).layer)
            }
        };
        let table_name = |table: &Features| {
            let file = table.info().path.file_name().unwrap_or_default();
            format!("{} (a table)", file.to_string_lossy())
        };
        let layer_of = |partner| match partner {
            Partner::Layer(layer) => layers.iter().find(|it| it.layer == layer),
            _ => None,
        };
        let name = match (partner, layer_of(partner)) {
            (_, Some(layer)) => layer.name.clone(),
            (Partner::Table, _) => table.as_deref().map_or_else(String::new, table_name),
            _ => "Its own lines".to_owned(),
        };
        let mut picked = partner;
        choice(ui, "With:", &name, |ui| {
            if itself {
                ui.selectable_value(&mut picked, Partner::Itself, "Its own lines");
            }
            for layer in layers {
                ui.selectable_value(&mut picked, Partner::Layer(layer.layer), &layer.name);
            }
            if let Some(table) = &table {
                ui.selectable_value(&mut picked, Partner::Table, table_name(table));
            }
        });
        if picked != partner {
            (self.other_column, self.weight) = (None, None);
            self.partner = Some(picked);
        }
        if self.tool == Tool::JoinColumn {
            ui.horizontal(|ui| {
                let choose = egui::Button::new("Choose a table");
                if ui
                    .add_enabled(self.reading_table.is_none(), choose)
                    .on_hover_text(
                        "A CSV or text file, whose columns are all values, or a GeoPackage",
                    )
                    .clicked()
                {
                    actions.push(Action::ChooseTable);
                }
                if self.reading_table.is_some() {
                    ui.spinner();
                }
            });
            if let Some(problem) = &self.table_problem {
                warning(ui, problem);
            }
        }
        match (picked, layer_of(picked)) {
            (_, Some(layer)) => {
                let text = match layer.selected {
                    0 => "Only its selected features".to_owned(),
                    1 => "Only its selected feature".to_owned(),
                    count => format!("Only its {count} selected features"),
                };
                let only_selected = &mut self.partner_selected;
                ui.add_enabled_ui(layer.selected > 0, |ui| ui.checkbox(only_selected, text));
                let with = With {
                    other: Other::Layer(layer.layer),
                    only_selected: self.partner_selected && layer.selected > 0,
                };
                (Some(with), layer.features.clone())
            }
            (Partner::Table, _) if let Some(table) = table => {
                let with = With {
                    other: Other::Table(table.clone()),
                    only_selected: false,
                };
                (Some(with), table)
            }
            _ => (None, chosen.features.clone()),
        }
    }

    /// The options of the tools that give the features the values of a raster.
    fn show_from_raster(&mut self, ui: &mut Ui, raster: &Candidate) -> Result<Recipe, String> {
        let band = self.raster.band(raster);
        let file = raster.info.path.file_stem().unwrap_or_default();
        let file = file.to_string_lossy();
        let layer = raster.layer();
        let named = |named: &str| Some(named.trim().to_owned()).filter(|it| !it.is_empty());
        let nearest = |ui: &mut Ui, nearest: &mut bool| {
            ui.checkbox(nearest, "From the nearest pixel")
                .on_hover_text("Rather than between the four nearest. Whole numbers, which may be classes, always are");
        };
        match self.tool {
            Tool::ValuesAt => {
                if raster.info.bands.len() > 1 {
                    ui.checkbox(&mut self.all_bands, "All bands, a column each");
                }
                nearest(ui, &mut self.nearest);
                let hint = "The name of the new column, which the number of the band follows for all bands. A name that a column has already gets _2";
                field(ui, "Column:", &mut self.named, &file, hint);
                let bands = match self.all_bands && raster.info.bands.len() > 1 {
                    true => (1..=raster.info.bands.len()).collect(),
                    false => vec![band],
                };
                let how = ValuesAt {
                    bands,
                    nearest: self.nearest,
                    name: named(&self.named),
                };
                Ok(Recipe::ValuesAt(how, layer))
            }
            Tool::StatisticsIn => {
                ui.label("Of the pixels whose middle lies inside:");
                let numbers = (raster.info.bands.get(band - 1))
                    .and_then(|band| Numbers::named(&band.data_type));
                let has_classes = numbers.is_some_and(Numbers::is_whole);
                for statistic in PolygonStatistic::ALL {
                    let mut is_chosen = self.statistics.contains(&statistic);
                    let offered = has_classes || !statistic.is_of_classes();
                    let shown = ui.add_enabled_ui(offered, |ui| {
                        ui.checkbox(&mut is_chosen, statistic_name(statistic))
                    });
                    if !offered {
                        shown
                            .response
                            .on_hover_text("For whole numbers, such as classes");
                    }
                    if is_chosen != self.statistics.contains(&statistic) {
                        match is_chosen {
                            true => self.statistics.push(statistic),
                            false => self.statistics.retain(|it| *it != statistic),
                        }
                    }
                }
                let hint =
                    "What the name of each column starts with, which _ and the statistic follow";
                field(ui, "Columns start with:", &mut self.named, &file, hint);
                let statistics: Vec<PolygonStatistic> = (PolygonStatistic::ALL.into_iter())
                    .filter(|it| self.statistics.contains(it))
                    .filter(|it| has_classes || !it.is_of_classes())
                    .collect();
                if statistics.is_empty() {
                    return Err("Choose a statistic.".into());
                }
                let how = StatisticsIn {
                    band,
                    statistics,
                    prefix: named(&self.named),
                };
                Ok(Recipe::StatisticsIn(how, layer))
            }
            _ => {
                let hint = "Added to each height, in the unit of the band, such as for a flight over the ground";
                field(ui, "Above the raster by:", &mut self.above, "0", hint);
                ui.checkbox(&mut self.along_edges, "Along the edges, a pixel apart")
                    .on_hover_text(
                        "Puts corners along each edge first, so that lines follow the ground",
                    );
                nearest(ui, &mut self.nearest);
                let above = match self.above.trim() {
                    "" => 0.0,
                    _ => number(&self.above, "The height above the raster")?,
                };
                let how = Draping {
                    band,
                    nearest: self.nearest,
                    above,
                    along_edges: self.along_edges,
                };
                Ok(Recipe::Drape(how, layer))
            }
        }
    }

    fn show_location_join(&mut self, ui: &mut Ui) -> Result<LocationJoin, String> {
        ui.label("A feature of the other matches when the feature:");
        ui.horizontal_wrapped(|ui| {
            for test in Relation::ALL
                .into_iter()
                .filter(|&it| it != Relation::Apart)
            {
                let mut is_chosen = self.tests.contains(&test);
                if ui.checkbox(&mut is_chosen, test_name(test)).changed() {
                    match is_chosen {
                        true => self.tests.push(test),
                        false => self.tests.retain(|it| *it != test),
                    }
                }
            }
        });
        self.choose_matches(ui, true);
        if self.tests.is_empty() {
            return Err("Choose a test.".into());
        }
        let mut tests = self.tests.clone();
        tests.sort_by_key(|test| Relation::ALL.iter().position(|it| it == test));
        Ok(LocationJoin {
            tests,
            matches: self.matches,
            keep_unmatched: !self.leave_out,
        })
    }

    /// What a feature gets that matches several, and whether those without a match are left out.
    fn choose_matches(&mut self, ui: &mut Ui, by_location: bool) {
        let name = |matches| matches_name(matches, by_location);
        choice(ui, "Matches:", name(self.matches), |ui| {
            for matches in [Matches::Each, Matches::Most, Matches::Summaries] {
                ui.selectable_value(&mut self.matches, matches, name(matches));
            }
        });
        ui.checkbox(&mut self.leave_out, "Leave out those without a match");
    }

    fn show_column_join(
        &mut self,
        ui: &mut Ui,
        chosen: &FeatureLayer,
        other: &Features,
    ) -> Result<ColumnJoin, String> {
        let names = |features: &Features| -> Vec<String> {
            (features.info().columns.iter())
                .map(|column| column.name.clone())
                .collect()
        };
        let (mine, theirs) = (names(&chosen.features), names(other));
        if !self.column.as_ref().is_some_and(|it| mine.contains(it)) {
            self.column = None;
        }
        if !self
            .other_column
            .as_ref()
            .is_some_and(|it| theirs.contains(it))
        {
            // The column of the same name, which is what is meant most often.
            self.other_column = (self.column.clone()).filter(|it| theirs.contains(it));
        }
        for (label, names, chosen) in [
            ("Column:", &mine, &mut self.column),
            ("Column of the other:", &theirs, &mut self.other_column),
        ] {
            let before = chosen.clone();
            choice(ui, label, before.as_deref().unwrap_or(""), |ui| {
                for name in names {
                    ui.selectable_value(chosen, Some(name.clone()), name);
                }
            });
        }
        self.choose_matches(ui, false);
        let column = |chosen: &Option<String>, features: &Features, what: &str| {
            let column = chosen.as_ref().and_then(|name| features.column_named(name));
            column.ok_or_else(|| format!("Choose {what}."))
        };
        let columns = (
            column(&self.column, &chosen.features, "a column")?,
            column(&self.other_column, other, "a column of the other")?,
        );
        Ok(ColumnJoin {
            columns,
            matches: self.matches,
            keep_unmatched: !self.leave_out,
        })
    }

    /// The column of numbers of the other's points that weighs each, if one is chosen.
    fn choose_weight(&mut self, ui: &mut Ui, other: &Features) -> Option<usize> {
        let numbers: Vec<&str> = (other.info().columns.iter())
            .filter(|column| column.holds != Holds::Text)
            .map(|column| &column.name[..])
            .collect();
        if !self
            .weight
            .as_deref()
            .is_some_and(|it| numbers.contains(&it))
        {
            self.weight = None;
        }
        let shown = self.weight.clone();
        choice(ui, "Weight:", shown.as_deref().unwrap_or("none"), |ui| {
            ui.selectable_value(&mut self.weight, None, "none");
            for name in numbers {
                ui.selectable_value(&mut self.weight, Some(name.to_owned()), name);
            }
        });
        note(ui, "With a weight, each polygon gets the sum of it too.");
        (self.weight.as_ref()).and_then(|name| other.column_named(name))
    }

    fn show_nearest(&mut self, ui: &mut Ui, grid: &Grid) -> Result<Nearest, String> {
        field(
            ui,
            "How many:",
            &mut self.count,
            "",
            "The nearest of them, each a feature of its own, the nearest first",
        );
        let texts = ("any distance", "Only those within this distance");
        length_field(ui, "Within:", &mut self.within, grid, texts);
        ui.checkbox(&mut self.leave_out, "Leave out those without a match");
        let count = match self.count.trim().parse::<usize>() {
            Ok(count) if count > 0 => count,
            _ => return Err("How many has to be a whole number, 1 or more.".into()),
        };
        let within = match self.within.is_empty() {
            true => None,
            false => Some(positive_length(&self.within, grid, "The distance")?),
        };
        Ok(Nearest {
            count,
            within,
            keep_unmatched: !self.leave_out,
        })
    }

    /// A box for each column of the layer.
    fn choose_columns(&mut self, ui: &mut Ui, chosen: &FeatureLayer, label: &str) {
        let columns = &chosen.features.info().columns;
        if columns.is_empty() {
            return;
        }
        ui.label(label);
        for column in columns {
            let mut is_chosen = self.by.contains(&column.name);
            if ui.checkbox(&mut is_chosen, &column.name).changed() {
                match is_chosen {
                    true => self.by.push(column.name.clone()),
                    false => self.by.retain(|name| *name != column.name),
                }
            }
        }
    }

    fn show_check(
        &mut self,
        ui: &mut Ui,
        chosen: &FeatureLayer,
        only_selected: bool,
        actions: &mut Vec<Action>,
    ) {
        if let Some(Checking { progress, .. }) = &self.checking {
            ui.horizontal(|ui| {
                let stop = egui::Button::new("Stop the check").small();
                if ui.add_enabled(!progress.is_stopping(), stop).clicked() {
                    progress.stop();
                }
                ui.add(egui::ProgressBar::new(progress.done()).show_percentage());
            });
            return;
        }
        if ui.button("Check").clicked() {
            actions.push(Action::CheckShapes(chosen.layer, only_selected));
        }
        let Some(checked) = &self.checked else {
            return;
        };
        if checked.layer != chosen.layer || !Arc::ptr_eq(&checked.features, &chosen.features) {
            return;
        }
        match &checked.found {
            Err(problem) => warning(ui, problem),
            Ok(found) if found.is_empty() => note(ui, "No problems found."),
            Ok(found) => {
                let count = match found.len() {
                    1 => "1 feature has a problem".to_owned(),
                    count => format!("{count} features have problems"),
                };
                note(
                    ui,
                    &format!("{count}. A click selects the feature and shows it."),
                );
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show_following(ui, |ui| {
                        for problem in found.iter().take(MOST_LISTED) {
                            let text = format!("Feature {}: {}", problem.feature, problem.problem);
                            if ui.link(text).clicked() {
                                actions.push(Action::ShowFeature(chosen.layer, problem.feature));
                            }
                        }
                        if found.len() > MOST_LISTED {
                            note(ui, &format!("And {} more.", found.len() - MOST_LISTED));
                        }
                    });
            }
        }
    }

    /// Checks the shapes of a layer, or of those of its features among `rows`, in the background.
    pub fn check(
        &mut self,
        context: &egui::Context,
        layer: LayerId,
        features: Arc<Features>,
        rows: Option<Vec<usize>>,
    ) {
        self.stop();
        let progress = Progress::default();
        let reporting = progress.clone();
        let checked = features.clone();
        let job = Job::start(context, move || {
            let found = checked.check_shapes(rows.as_deref(), &mut |done| reporting.report(done));
            found.map_err(|error| super::table::sentence(&error.to_string()))
        });
        self.checking = Some(Checking {
            layer,
            features,
            progress,
            job,
        });
    }

    /// The layer is gone, or its features have changed.
    pub fn forget(&mut self, layer: LayerId) {
        if self.checked.as_ref().is_some_and(|it| it.layer == layer) {
            self.checked = None;
        }
    }
}

/// The layers of the map with features, from the top down, hidden or not.
pub fn feature_layers<'a>(
    map: &Map,
    vectors: &'a HashMap<LayerId, VectorShown>,
) -> Vec<FeatureLayer<'a>> {
    let layers = map.layers().iter().filter_map(|layer| {
        let LayerData::Vector(_) = &layer.data else {
            return None;
        };
        let shown = vectors.get(&layer.id())?;
        Some(FeatureLayer {
            layer: layer.id(),
            name: layer.name.clone(),
            features: shown.features.clone(),
            selected: shown.selected.len(),
            selection: shown.selected.rows(),
            system: system_of(map, layer.id()),
        })
    });
    layers.collect()
}

/// The system that the tools take the features of a layer in: that of the layer, or of the map for one that names none.
pub fn system_of(map: &Map, layer: LayerId) -> Option<Crs> {
    let vector = match map.layer(layer).map(|layer| &layer.data) {
        Some(LayerData::Vector(vector)) => vector.crs(),
        _ => None,
    };
    vector.or(map.crs()).cloned()
}

/// The features, in the system given when they name none.
pub fn assuming(features: Arc<Features>, crs: Option<Crs>) -> Arc<Features> {
    match crs {
        Some(crs) if features.info().crs.is_none() => Arc::new((*features).clone().assuming(crs)),
        _ => features,
    }
}

/// The columns named, counted from 0, in the order of the layer.
fn columns_of(chosen: &FeatureLayer, names: &[String]) -> Vec<usize> {
    let features = &chosen.features;
    let mut columns: Vec<usize> = (names.iter())
        .filter_map(|name| features.column_named(name))
        .collect();
    columns.sort_unstable();
    columns
}

fn number(text: &str, what: &str) -> Result<f64, String> {
    match text.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => Ok(number),
        _ if text.trim().is_empty() => Err(format!("{what} is needed.")),
        _ => Err(format!("{what} has to be a number.")),
    }
}

fn positive(text: &str, what: &str) -> Result<f64, String> {
    above_none(number(text, what)?, what)
}

fn above_none(number: f64, what: &str) -> Result<f64, String> {
    match number > 0.0 {
        true => Ok(number),
        false => Err(format!("{what} has to be more than 0.")),
    }
}

/// A field for a distance on the grid of a layer.
fn length_field(ui: &mut Ui, label: &str, typed: &mut Typed, grid: &Grid, texts: (&str, &str)) {
    typed.show_in(grid.shown(sizes::measures(ui.ctx())));
    sized_field(ui, label, typed, texts.0, texts.1);
}

/// What is typed in it, in the unit of the grid.
fn length(typed: &Typed, grid: &Grid, what: &str) -> Result<f64, String> {
    match typed.of_grid(grid) {
        Some(length) => Ok(length),
        None => number(&typed.text, what),
    }
}

fn positive_length(typed: &Typed, grid: &Grid, what: &str) -> Result<f64, String> {
    above_none(length(typed, grid, what)?, what)
}
