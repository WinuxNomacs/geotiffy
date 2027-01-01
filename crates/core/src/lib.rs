//! The raster engine behind the Geotiffy app, command line and SDK.
//!
//! GDAL is an implementation detail: none of its types appear in this crate's public API.

mod accuracy;
mod areas;
mod around;
mod atlas;
mod bare_ground;
mod basemap;
mod bookmark;
mod buildings;
mod canvas;
mod change;
mod change_report;
mod classes;
mod clearance;
mod colouring;
mod comparing;
mod compute;
mod contours;
mod convert;
mod counting;
mod crs;
mod cut;
mod damage;
mod database;
mod decoded;
mod decorations;
mod description;
mod distance;
mod edges;
mod edit;
mod engine;
mod error;
mod expression;
mod feature_colours;
mod features;
mod features_3d;
mod findings;
mod findings_report;
mod finish;
mod fitted;
mod flow;
mod formats;
mod formula;
mod gaps;
mod ground;
mod ground_pictures;
mod heights;
mod identify;
mod indices;
mod ink;
mod job;
mod labels;
mod layout;
mod legend;
mod licences;
mod lines;
mod lineup;
mod live;
mod look_file;
mod made_by;
mod map;
mod map_contours;
mod map_pdf;
mod map_picture;
mod map_tiles;
mod mbtiles;
mod measures;
mod new_file;
mod numbers;
mod over_surface;
mod overlay;
mod overviews;
mod pack;
mod package;
mod page;
mod parts;
mod patches;
mod pdf;
mod photo_marks;
mod photos;
mod picture;
mod pieces;
mod pixels;
mod placed;
mod placed_features;
mod polygonize;
mod pond_checks;
mod pond_picture;
mod pond_report;
mod print_files;
mod profile;
mod project;
mod rainfall;
mod ramps;
mod ranges;
mod raster;
mod ready_page;
mod reclassify;
mod relief;
mod repaint;
mod report;
mod retouch;
mod ruler;
mod saving;
mod scene;
mod sections;
mod settings_place;
mod shape_tools;
mod sheets;
mod shrink;
mod smooth;
mod soft_ground;
mod spikes;
mod split;
mod standing_water;
mod statistics;
mod stockpiles;
mod style;
mod style_file;
mod survey_report;
mod surveyed;
mod table;
mod task;
mod terrain;
mod text;
mod theme;
mod tile_cache;
mod tiled;
mod translate;
mod triangles;
mod triangulation;
mod viewshed;
mod volumes;
mod water;
mod web;
mod within;
mod zip_out;
mod zones;

pub use accuracy::{Accuracy, MissingGrid, accuracy};
pub use around::{FARTHEST_AROUND, Statistic};
pub use atlas::{AtlasPage, AtlasPages};
pub use bare_ground::{BareGround, Standing, TakenOff, Under, write_bare_ground};
pub use basemap::{Basemap, Corner, FINEST_LEVEL, MOST_TILES, Piece, Service, TileNumber, Tiles};
pub use bookmark::Bookmark;
pub use change::{
    ChangedArea, ChangedAreas, Changing, CutAndFill, height_ratio, write_change_areas,
};
pub use change_report::ChangeReport;
pub use classes::{Class, Classes, MOST_CLASSES, MOST_VALUES, Split, UniqueValue, UniqueValues};
pub use clearance::{AboveSurface, Clearance, ClearanceProblem, LowestClearance, RouteClearance};
pub use comparing::{BandComparison, Comparison, Differences, LargestDifference};
pub use contours::{
    ContourOptions, Contours, Levels, MOST_LEVELS, preview_contours, write_contours,
};
pub use convert::{
    Compression, ConvertOptions, Fit, Layout, Like, Outlook, Resampling, convert, join, preview,
    preview_joined,
};
pub use counting::{Counted, Histogram, MOST_COUNTED, MOST_STEPS, ValueCount};
pub use crs::{Crs, convert_points, transform_point};
pub use cut::{Cut, Outline, Outlines, Polygon, Shape};
pub use damage::{Check, Damage};
pub use decorations::{
    Caption, DEGREES, Decorations, Decorator, Degrees, Grid, LONGEST_CAPTION, Mark, North,
    NorthArrow, Place, ScaleBar, Sketch, Units,
};
pub use description::{BandDescription, Description};
pub use distance::{DistanceToCells, MadeDistance};
pub use edges::{MOST_ROUNDS, WIDEST_KEEPING_EDGES};
pub use edit::{Change, Edit, Edited, Editing, Level, NewMarking, Spot};
pub use engine::{engine_version, proj_version};
pub use error::{Error, Result};
pub use expression::{Bound, Expression, Kind, Value};
pub use feature_colours::{
    ColourBy, Key, Legend, MOST_FEATURE_CLASSES, MOST_FEATURE_VALUES, Quantity,
};
pub use features::{
    Column, ColumnSummary, DecimalMark, Entry, FeatureCorner, FeatureShape, Features, FileLayer,
    FileLook, GeometryKind, HeightsIn, Holds, MOST_COMMON, NewFeature, NumberSummary, PointTable,
    Separator, ShapeCorners, ShapeKind, TableColumn, TableGuess, TableLayout, TableReading,
    TableSample, VectorEdit, VectorEdited, VectorEditing, VectorInfo, layer_of_routes,
};
pub use features_3d::{
    Anchor3d, Corner3d, GroundAt, HIGHEST_RAISE, In3d, MOST_IN_3D, Piece3d, Point3d, Raise,
    Shapes3d,
};
pub use findings::{
    FINDING_COLUMNS, FINDINGS_LAYER, Finding, FindingState, Findings, LimitIs,
    MOST_FINDING_LETTERS, MOST_FINDING_LEVELS, MeasuredBy, SurveyFacts, USUAL_LEVELS,
};
pub use findings_report::{FindingsReport, PerPage};
pub use finish::{Finish, MOST_HIDDEN, Smoothing};
pub use fitted::FARTHEST_FIT;
pub use flow::{
    Downhill, FLOWS_OUT, Flow, FlowField, FlowFiles, Holding, Hollow, MOST_SNAP, MOST_STREAMS,
    MaskGrid, NO_DIRECTION, POND_COLUMNS, Pond, PondPlace, STREAM_COLUMNS, Watershed,
};
pub use formats::{RasterFormat, XyzText};
pub use formula::{Formula, Mistake, Named};
pub use gaps::{FARTHEST, FillGaps, USUAL_REACH};
pub use ground::{BUILDING_MARK, GroundFilter, MOST_CELLS, TREE_MARK, WIDEST_IN_CELLS};
pub use heights::{
    ConvertHeights, ConvertedHeights, HeightMismatch, HeightModel, HeightsFrom, ModelFolder,
    geoid_height,
};
pub use identify::{BandValue, Number, Pixel, number_text};
pub use indices::{
    Candidate, Choice, Index, Made, Part, Read, Sign, check_reflectance, choose, index_formula,
    part_of,
};
pub use job::OnProgress;
pub use labels::{Label, LabelAtPixel, Labels, LabelsAt, PlacedLabel};
pub use layout::{
    Align, Atlas, DOTS_PER_INCH, FRAME_WIDTHS, Frame, ItemContent, LegendItem, MARGINS,
    MOST_COLUMNS, MOST_ITEMS, MOST_LAYOUTS, MOST_PAGES, MapItem, MapPlace, Marks, NorthArrowItem,
    Others, PAGE_SIDES, POINTS_PER_MM, PREVIEW_DOTS_PER_INCH, Page, PageItem, Paper, PictureItem,
    PrintLayout, ProjectLayout, ScaleBarItem, TEXT_SIZES, TextItem, USUAL_DOTS_PER_INCH,
    USUAL_MARGIN,
};
pub use legend::{
    LegendKey, MOST_LISTED, Symbol, VectorKey, class_names, class_spread, number, range_texts,
    raster_key, value_name, vector_key,
};
pub use licences::LICENCES;
pub use lines::LineFile;
pub use lineup::{LineUp, LinedUp, MOST_FARTHEST, Shift, line_up};
pub use live::{Live, Recipe};
pub use made_by::{
    FileRead, LONGEST_RECORD, MOST_NAMES, MOST_RECORDED_STEPS, MadeBy, Setting, today,
};
pub use map::{
    BasemapLayer, Group, GroupId, Layer, LayerData, LayerId, Listed, LiveOf, Map, MissingLayer,
    MissingLook, MoveTo, RasterLayer, RowAt, Scales, VectorLayer,
};
pub use map_picture::{Drawn, draw_map};
pub use map_tiles::{
    MBTILES_ENDING, MOST_MAP_TILES, SavedTiles, TileFormat, TileLevel, TileOptions, TilePlan,
    USUAL_TILE_QUALITY, is_one_file,
};
pub use measures::{Measures, Unit, metres_in};
pub use new_file::given_twice;
pub use numbers::Numbers;
pub use over_surface::{HeightsOver, HeightsProblem, SurfaceHeights};
pub use overlay::EditedView;
pub use overviews::{NewOverviews, TemporaryOverviews};
pub use pack::{PackReport, Packed, PackedFile, Packing};
pub use package::{Contents, FileRaster};
pub use page::{DrawIn3d, PrintedItem, PrintedPdf, Printing};
pub use patches::Patches;
pub use photo_marks::{
    MARKS_SUFFIX, MOST_MARK_TEXT, MOST_MARKS, MarkColour, MarkKind, PhotoMark, Which, draw_marks,
    keep_marks, marked_picture, marks_file, photo_marks, save_marked,
};
pub use photos::{
    LARGEST_PHOTO, LONGEST_PHOTO_PICTURE, PhotoFacts, keep_photo, photo_facts, photo_folder,
    photo_picture,
};
pub use picture::Picture;
pub use pixels::{Blank, NewRaster, Stored};
pub use placed::{Area, Drawing, PlacedRaster};
pub use placed_features::{Found, OnFeature, PlacedFeatures, PointShape, Reach, VectorStyle};
pub use polygonize::{MOST_POLYGONS, Polygonize, Polygonized, preview_polygons, write_polygons};
pub use pond_checks::{CHECK_COLUMNS, PondCheck, PondState, read_pond_checks};
pub use pond_picture::PondPicture;
pub use pond_report::PondReport;
pub use print_files::{PrintedFiles, is_of_each_page};
pub use profile::{LineOfSight, Profile, ProfilePoint, ProfileValues};
pub use project::{
    Arranged, LEAST_SHARE, LayerContent, MOST_LAYERS, MapPicture, OpenedProject, PROJECT_ENDING,
    PictureSize, Project, ProjectGroup, ProjectLayer, ProjectRow, ProjectScene, ProjectSplit,
    ProjectTheme, ProjectViews, SecondView, Shading, Shown, ShownLayer,
};
pub use rainfall::{AfterRain, RAINED_COLUMNS, Rain, RainedPond, Runoff, Soft};
pub use ramps::{Purpose, Ramp};
pub use raster::{BandInfo, MAX_PIXELS_PER_READ, Placement, Raster, RasterInfo, Window};
pub use ready_page::{ReadyPage, round_scale};
pub use reclassify::{MOST_ROWS, Reclassification, Row};
pub use relief::{Light, Shade};
pub use report::{Block, Chart, ChartLine, Dot, Figure, Photo, Report, ReportTable};
pub use ruler::{Bearing, Measure, POINTS_PER_METRE, Ruler, crosses_itself};
pub use saving::{SavedCopy, Saving};
pub use scene::{
    CELLS, Camera, EXAGGERATION, FIELD_OF_VIEW, FINEST_3D_LEVEL, Ground, HeightGrid, MOST_TILT,
    Matrix, Ray, Sight, Surface, TileGrid, TilePlace, hit, tiles_in_sight,
};
pub use sections::{CutFill, MOST_SECTIONS, Section, SectionArea, Sections, SectionsCompared};
pub use settings_place::settings_file;
pub use shape_tools::{
    Buffering, ColumnJoin, Corners, Density, DistanceToFeatures, Draped, Draping, Ends,
    FeatureValues, Grouping, Hull, Interpolated, Interpolating, Interpolation, LocationJoin,
    MOST_FOR_MEDIANS, MOST_NEAREST, MOST_SHARES, MadeDensity, Matches, Nearest, Overlap, Overlay,
    PointValues, PointsValued, PolygonStatistic, PolygonsSummed, Rasterized, Rasterizing, Relation,
    ShapeProblem, ShapesMade, StatisticsIn, VORONOI_MARGIN, ValuesAt,
};
pub use sheets::Joining;
pub use smooth::SMOOTHEST;
pub use soft_ground::{GREEN, write_soft_ground};
pub use spikes::{MOST_SPIKES, Spikes};
pub use split::{SMALLEST_TILE, TilesMade, Tiling, USUAL_TILE, convert_split, join_split};
pub use standing_water::{RainSurface, SmallPonds, StandingWater};
pub use statistics::{Statistics, Values};
pub use stockpiles::{MOST_PICTURED, StockpileReport};
pub use style::{Channel, Colours, ContourLines, Range, Rule, Style, Within};
pub use style_file::STYLE_SUFFIX;
pub use survey_report::{AccuracyReport, MOST_POINTS_LISTED};
pub use surveyed::{
    Hint, MOST_SURVEYED, Summary, SurveyCheck, SurveyedPoint, SurveyedPoints, difference_colour,
};
pub use table::Table;
pub use task::{Task, compute, preview_computed};
pub use terrain::Terrain;
pub use theme::{Showing, Styled, Theme, ThemeLayer};
pub use tiled::{LeftOut, TiledRaster};
pub use viewshed::{EYE_HEIGHT, REFRACTION, Seeing, SeenGrid, Sighting, Viewshed};
pub use volumes::{Base, Between, Rim, Volume, Volumes};
pub use water::{CURVE_STEPS, DepthGrid, Filling, LEAST_DEPTH, Outlet, Spill, Stage, Water};
pub use web::Web;
pub use zones::{ValueArea, Zone, ZoneName, Zoned, Zones};

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference values from pyproj 3 with PROJ 9.8.1, `always_xy=True`.
    const REFERENCE: (f64, f64) = (500_000.000_000_000_7, 4_982_950.400_226_552);
    const MILLIMETRE: f64 = 0.001;

    #[test]
    fn converts_longitude_latitude_to_utm_like_proj_does() {
        let (x, y) = transform_point(4326, 32631, 3.0, 45.0).unwrap();
        assert!((x - REFERENCE.0).abs() < MILLIMETRE, "easting {x}");
        assert!((y - REFERENCE.1).abs() < MILLIMETRE, "northing {y}");
    }

    #[test]
    fn an_unknown_epsg_code_is_an_error() {
        assert!(transform_point(4326, 999_999, 3.0, 45.0).is_err());
    }

    #[test]
    fn the_engine_is_the_release_this_repository_builds() {
        assert_eq!(engine_version(), "3.13.4");
    }

    #[test]
    fn text_from_a_file_cannot_drive_the_terminal() {
        assert_eq!(error::printable("\u{1b}[2Jname\r\n"), "[2Jname");
    }
}
