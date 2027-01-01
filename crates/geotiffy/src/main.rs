mod app;
mod around;
mod change;
mod clearance;
mod compare;
mod compute;
mod console;
mod convert;
mod drawn;
mod edit;
mod edit_features;
mod findings;
mod flow;
mod from_raster;
mod heights;
mod info;
mod interpolate;
mod interrupt;
mod lineup;
mod marks;
mod not_ground;
mod on_pixels;
mod open_files;
mod output;
mod overviews;
mod pack;
mod picture;
mod ponds;
mod print;
mod profile;
mod progress;
mod region;
mod sample;
mod sections;
mod select;
mod shapes;
mod soft_ground;
mod sources;
mod stats;
mod table;
mod terrain;
mod tiles;
mod two_layers;
mod validate;
mod viewshed;
mod water;
mod zones;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use geotiffy_core::{Joining, Raster};

/// GeoTIFFs made simple: open, fix, analyse and map them. Also reads PNG, JPEG, WebP, JPEG 2000, JPEG XL, ERDAS Imagine,
/// ASCII grid, XYZ text, SRTM and MBTiles files and the rasters of GeoPackages, and shows the points, lines and polygons of
/// GeoJSON, Shapefile, DXF, GeoPackage, KML, KMZ and GPX files.
///
/// With only a file, or nothing, opens the window.
#[derive(Parser)]
#[command(version = version(), args_conflicts_with_subcommands = true)]
struct Arguments {
    /// A file or a project to open in the window
    file: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Show what a raster, or a file with points, lines and polygons, or a table of points, contains and where it lies
    Info {
        file: PathBuf,
        /// Print JSON, for scripts
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        table: table::HowToRead,
        /// Describe this layer of a GeoPackage, KML, KMZ or GPX file, which is listed with the others without it
        #[arg(long, value_name = "NAME")]
        layer: Option<String>,
    },
    /// Show the lowest, highest and mean value of each band, and how much they vary
    Stats(stats::Arguments),
    /// Show the values along a line, for a section through a landscape
    Profile(profile::Arguments),
    /// Draw sections across a line at even distances along it, and measure the cut and fill between two surfaces in them
    Sections(sections::Arguments),
    /// Read the values at points, and check a surface against points whose heights were surveyed
    Sample(sample::Arguments),
    /// Show how far the routes of a drone mission, or other lines with heights, are above a surface at their lowest
    Clearance(clearance::Arguments),
    /// Sum up the values in zones: the polygons of a file, or the pixels with the same value in another raster
    Zones(zones::Zoning),
    /// Measure how much lies above and below a base, as for stockpiles and pits
    Volume(zones::Measuring),
    /// Fill a hollow with water from a place: how high it can rise before it spills over, and the area and the volume under it
    Water(water::Arguments),
    /// Find every place where water stands after rain on a surface of a drone survey, and say how deep, how large and what holds it
    Ponds(ponds::Arguments),
    /// Keep what was found on a site in a file of findings: list them, add one, change one, and say how serious each is in your
    /// own words
    Findings(Box<findings::Arguments>),
    /// Work out what can be seen from a place, and how high a thing must be elsewhere to be seen from there
    Viewshed(viewshed::Arguments),
    /// Fill the hollows of the heights and work out where water runs over the whole file: the direction of flow from each pixel
    /// and the area that drains through it, each as a GeoTIFF file
    Flow(flow::Arguments),
    /// Find how far a surface lies from another of the same ground, such as two flights over a site, and write a copy moved
    /// onto it
    Lineup(lineup::LiningUp),
    /// Say how two surveys of the same ground differ: how much was cut and filled, and where, with numbered areas
    Change(change::Comparing),
    /// Say whether two files hold the same, and by how much their values differ
    Compare(compare::Arguments),
    /// Read a whole file and say which parts are damaged; or, for a file of points, lines or polygons, which shapes break
    /// the rules of simple features
    Validate(validate::Arguments),
    /// Make a new GeoTIFF file from another: stored in another way, or with another area, grid, bands or numbers. Or make a
    /// new file of points, lines or polygons from another: in another format or coordinate system
    Convert(convert::Arguments),
    /// Change pixels, or what a file says about itself, in a new GeoTIFF file or in the file itself
    Edit(Box<edit::Arguments>),
    /// Merge files into one GeoTIFF file. Later ones lie over earlier ones. Or merge files of points, lines or polygons into
    /// one layer
    Merge(convert::Merging),
    /// Make the bands of several files the bands of one GeoTIFF file
    Stack(convert::Joined),
    /// Make a new GeoTIFF file in which pixels without data get a value from those around them
    Fill(convert::Filled),
    /// Count heights from something else, such as from the sea rather than the ellipsoid, in a surface or in points; or show what
    /// they count from, and which models there are for their place
    Heights(Box<heights::Arguments>),
    /// Work out a new GeoTIFF file from the values of others, with a formula such as "A - B"
    Calculate(compute::Calculation),
    /// Work out an index of plants or water, such as NDVI, into a new GeoTIFF file, from the bands that play its parts
    Index(compute::Indexing),
    /// Make a new GeoTIFF file in which ranges of values have become other values, such as classes
    Reclassify(compute::Reclassifying),
    /// Make a new GeoTIFF file in which small patches of one value have taken the value around them
    Sieve(compute::Sieving),
    /// Make a new GeoTIFF file that shows the shape of the ground, such as its slope
    Terrain(terrain::Surveying),
    /// Make a new GeoTIFF file in which each pixel holds a statistic of those around it, such as their median
    Around(around::Arguments),
    /// Make a new GeoTIFF file that marks what stands above the ground, such as buildings and trees, with 1
    NotGround(not_ground::Arguments),
    /// Make a new file with the bare ground: a surface without what stands on it, such as buildings and trees
    Ground(not_ground::TakingOff),
    /// Make a new GeoTIFF file that marks soft ground, such as lawns, with 1, from how green it is in a picture
    SoftGround(soft_ground::Arguments),
    /// Make a new GeoTIFF file in colour, as a style shows another file
    Colours(terrain::Colouring),
    /// Draw lines of equal height into a GeoJSON file, a Shapefile, a GeoPackage or a DXF drawing
    Contours(terrain::Contouring),
    /// Draw a polygon around each group of pixels of one value that touch, into a GeoJSON file, a Shapefile or a GeoPackage.
    /// Or close each line of a file of lines into a polygon
    Polygons(compute::Polygonizing),
    /// Save the features of a file that an expression picks, such as "height > 10", or all of them, into a GeoPackage, a
    /// GeoJSON file or a Shapefile; or count them
    Select(select::Arguments),
    /// Draw polygons around features, at a distance from them, into a GeoPackage, a GeoJSON file or a Shapefile
    Buffer(shapes::Buffered),
    /// Make one feature of all the features of a file, or one of those with each value of a column
    Dissolve(shapes::Dissolved),
    /// Draw the convex or concave hull around features: all of them, each one, or those with each value of a column
    Hull(shapes::Hulled),
    /// Make a point at the centroid of each feature, or on its surface
    Centroids(shapes::Centred),
    /// Make the Delaunay triangles over the points of a file and the corners of its lines and polygons, whose edges they
    /// keep, as polygons with the heights of the points
    Delaunay(shapes::Plain),
    /// Make a polygon around each point of a file and each corner of its lines and polygons: the area nearer to it than to
    /// any other, with the values of its feature
    Voronoi(shapes::Cells),
    /// Make a GeoTIFF file of the values of the points of a file, and of the corners of its lines and polygons, in between
    /// them: on triangles, or from the nearest points
    Interpolate(Box<interpolate::Arguments>),
    /// Make a GeoTIFF file of how many points lie around each pixel, per square kilometre, the nearer counting more
    Heatmap(Box<on_pixels::Densities>),
    /// Make a GeoTIFF file of the length of the lines around each pixel, in kilometres per square kilometre
    LineDensity(Box<on_pixels::Densities>),
    /// Make a GeoTIFF file in which the pixels that features cover have their value: 1, that of a column, or their heights
    Rasterize(Box<on_pixels::Rasterized>),
    /// Make a GeoTIFF file of how far each pixel lies from the nearest cell of a raster with a value, or from the nearest
    /// feature of a file
    Distance(Box<on_pixels::Distances>),
    /// Take corners out of lines and polygons, as far as a tolerance allows, keeping the borders that polygons share
    Simplify(shapes::Simplified),
    /// Put corners into the edges of lines and polygons, so that no edge is longer than a distance
    Densify(shapes::Densified),
    /// Fix the polygons that break the rules of simple features: rings that cross themselves, polygons that overlap
    Fix(shapes::Plain),
    /// Make a line of each ring of the polygons of a file
    Outlines(shapes::Plain),
    /// Make each part of a feature a feature of its own, with the values of the feature
    Parts(shapes::Plain),
    /// Keep the parts of features inside the polygons of another file, with their own values
    Clip(two_layers::Paired),
    /// Keep the parts of features outside the polygons of another file, with their own values
    Difference(two_layers::Paired),
    /// Make a feature of each place where a feature overlaps a polygon of another file, with the values of both
    Intersection(two_layers::Paired),
    /// Keep what only one of two files of polygons covers, with the values of that one
    SymmetricalDifference(two_layers::Paired),
    /// Cover the polygons of two files together, each place once, with the values of those that cover it
    Union(two_layers::Paired),
    /// Make a point where lines cross the lines of another file, or each other, with the values of both
    Crossings(two_layers::Crossed),
    /// Cut lines and polygons where the lines of another file cross them
    Split(two_layers::Paired),
    /// Give features the values of the rows of another file, or of a plain table, that hold the same in a column
    Join(two_layers::ColumnJoined),
    /// Give features the values of the features of another file that lie on them, such as those that intersect them
    JoinLocation(two_layers::LocationJoined),
    /// Count the points of another file in each polygon, or sum a column of them, or the lengths of its lines
    CountIn(two_layers::Counted),
    /// Give each feature the values of the nearest of another file's, and how far it is
    Nearest(two_layers::Nearby),
    /// Give points the values of a raster at their places, in new columns
    ValuesAt(Box<from_raster::AtPoints>),
    /// Give polygons statistics of the pixels of a raster inside them, such as the mean height or the share of each class
    StatsIn(Box<from_raster::InPolygons>),
    /// Give the corners of features the heights of a raster, such as a surface, and optionally a height above it
    Drape(Box<from_raster::Draped>),
    /// Build smaller copies of a file beside it, so that large files show quickly
    Overviews {
        file: PathBuf,
        /// Replace those that are beside the file already
        #[arg(long)]
        overwrite: bool,
    },
    /// Draw a file as a PNG picture
    Picture(picture::Arguments),
    /// Make map tiles of a file or a project, for web maps and phones: a folder of them, or one MBTiles file
    Tiles(tiles::Arguments),
    /// Print a layout of a project: its page as a PDF or as a PNG picture
    Print(print::Arguments),
    /// Pack a project with everything it is made of into one folder, or one zip file, to hand to somebody else: the files of
    /// its layers, the findings and their photos
    Pack(pack::Arguments),
    /// List, draw and take away the marks on a photo of a finding: arrows, circles, text, and boxes that hide what nobody
    /// else is to see. The photo itself is never changed
    Marks(marks::Arguments),
    /// Open a file or a project in the window
    View { file: PathBuf },
    /// Print the licences of Geotiffy and of everything built into it
    Licences,
}

/// Exit codes: 0 for success, 1 when the work failed, 2 (from clap) when the command line is wrong, 3 when compared files
/// differ, 130 when Ctrl+C stopped it.
fn main() -> ExitCode {
    let arguments = Arguments::parse();
    open_files::allow_many();
    let outcome = match arguments.command {
        Some(Command::Info {
            file,
            json,
            table,
            layer,
        }) => info::run(&file, json, &table, layer.as_deref()),
        Some(Command::Stats(arguments)) => stats::run(&arguments),
        Some(Command::Profile(arguments)) => profile::run(&arguments),
        Some(Command::Sections(arguments)) => sections::run(&arguments),
        Some(Command::Sample(arguments)) => sample::run(&arguments),
        Some(Command::Clearance(arguments)) => clearance::run(&arguments),
        Some(Command::Zones(arguments)) => zones::zones(&arguments),
        Some(Command::Volume(arguments)) => zones::volume(&arguments),
        Some(Command::Water(arguments)) => water::run(&arguments),
        Some(Command::Ponds(arguments)) => ponds::run(&arguments),
        Some(Command::Findings(arguments)) => findings::run(&arguments),
        Some(Command::Viewshed(arguments)) => viewshed::run(&arguments),
        Some(Command::Flow(arguments)) => flow::run(&arguments),
        Some(Command::Lineup(arguments)) => lineup::run(&arguments),
        Some(Command::Change(arguments)) => change::run(&arguments),
        Some(Command::Compare(arguments)) => compare::run(&arguments),
        Some(Command::Validate(arguments)) => validate::run(&arguments),
        Some(Command::Convert(arguments)) => convert::run(&arguments),
        Some(Command::Edit(arguments)) => edit::run(&arguments),
        Some(Command::Merge(arguments)) => convert::merge(&arguments),
        Some(Command::Stack(arguments)) => convert::join_files(&arguments, Joining::AsBands),
        Some(Command::Fill(arguments)) => convert::fill(&arguments),
        Some(Command::Heights(arguments)) => heights::run(&arguments),
        Some(Command::Calculate(arguments)) => compute::calculate(&arguments),
        Some(Command::Index(arguments)) => compute::index(&arguments),
        Some(Command::Reclassify(arguments)) => compute::reclassify(&arguments),
        Some(Command::Sieve(arguments)) => compute::sieve(&arguments),
        Some(Command::Terrain(arguments)) => terrain::survey(&arguments),
        Some(Command::Around(arguments)) => around::run_around(&arguments),
        Some(Command::NotGround(arguments)) => not_ground::run_not_ground(&arguments),
        Some(Command::SoftGround(arguments)) => soft_ground::run(&arguments),
        Some(Command::Ground(arguments)) => not_ground::run_ground(&arguments),
        Some(Command::Colours(arguments)) => terrain::colour(&arguments),
        Some(Command::Contours(arguments)) => terrain::contour(&arguments),
        Some(Command::Polygons(arguments)) => compute::polygonize(&arguments),
        Some(Command::Select(arguments)) => select::run(&arguments),
        Some(Command::Buffer(arguments)) => shapes::buffer(&arguments),
        Some(Command::Dissolve(arguments)) => shapes::dissolve(&arguments),
        Some(Command::Hull(arguments)) => shapes::hull(&arguments),
        Some(Command::Centroids(arguments)) => shapes::centroids(&arguments),
        Some(Command::Simplify(arguments)) => shapes::simplify(&arguments),
        Some(Command::Densify(arguments)) => shapes::densify(&arguments),
        Some(Command::Fix(arguments)) => shapes::fix(&arguments),
        Some(Command::Outlines(arguments)) => shapes::outlines(&arguments),
        Some(Command::Delaunay(arguments)) => shapes::delaunay(&arguments),
        Some(Command::Voronoi(arguments)) => shapes::voronoi(&arguments),
        Some(Command::Interpolate(arguments)) => interpolate::run(&arguments),
        Some(Command::Heatmap(arguments)) => on_pixels::heatmap(&arguments),
        Some(Command::LineDensity(arguments)) => on_pixels::line_density(&arguments),
        Some(Command::Rasterize(arguments)) => on_pixels::rasterize(&arguments),
        Some(Command::Distance(arguments)) => on_pixels::distance(&arguments),
        Some(Command::Parts(arguments)) => shapes::parts(&arguments),
        Some(Command::Clip(arguments)) => two_layers::clip(&arguments),
        Some(Command::Difference(arguments)) => two_layers::difference(&arguments),
        Some(Command::Intersection(arguments)) => two_layers::intersection(&arguments),
        Some(Command::SymmetricalDifference(arguments)) => {
            two_layers::symmetrical_difference(&arguments)
        }
        Some(Command::Union(arguments)) => two_layers::union(&arguments),
        Some(Command::Crossings(arguments)) => two_layers::crossings(&arguments),
        Some(Command::Split(arguments)) => two_layers::split(&arguments),
        Some(Command::Join(arguments)) => two_layers::join(&arguments),
        Some(Command::JoinLocation(arguments)) => two_layers::join_location(&arguments),
        Some(Command::CountIn(arguments)) => two_layers::count_in(&arguments),
        Some(Command::Nearest(arguments)) => two_layers::nearest(&arguments),
        Some(Command::ValuesAt(arguments)) => from_raster::values_at(&arguments),
        Some(Command::StatsIn(arguments)) => from_raster::stats_in(&arguments),
        Some(Command::Drape(arguments)) => from_raster::drape(&arguments),
        Some(Command::Overviews { file, overwrite }) => overviews::run(&file, overwrite),
        Some(Command::Picture(arguments)) => picture::run(&arguments),
        Some(Command::Tiles(arguments)) => tiles::run(&arguments),
        Some(Command::Print(arguments)) => print::run(&arguments),
        Some(Command::Pack(arguments)) => pack::run(&arguments),
        Some(Command::Marks(arguments)) => marks::run(&arguments),
        Some(Command::View { file }) => view(file),
        Some(Command::Licences) => output::print(geotiffy_core::LICENCES),
        None => match arguments.file {
            // As a double-click does. The window itself says when the file cannot be opened.
            Some(file) if console::is_hidden() => app::run(Some(file)),
            Some(file) => view(file),
            None => app::run(None),
        },
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        // What was printed says it already.
        Err(error) if error.is::<compare::FilesDiffer>() => {
            ExitCode::from(compare::FilesDiffer::EXIT_CODE)
        }
        Err(error)
            if error
                .downcast_ref::<geotiffy_core::Error>()
                .is_some_and(|error| error.is_cancelled()) =>
        {
            output::say("stopped");
            ExitCode::from(interrupt::EXIT_CODE)
        }
        Err(error) => {
            output::say(format_args!("error: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// Opens the window, unless the file is no good: that is reported in the terminal.
fn view(file: PathBuf) -> Result<(), Box<dyn Error>> {
    if geotiffy_core::Project::is_project(&file) {
        geotiffy_core::Project::load(&file)?;
    } else if geotiffy_core::Features::is_vector_file(&file) {
        // Its features are read whole, which the window does once and can be stopped at. Here only: is there such a file.
        let found = std::fs::File::open(&file);
        found.map_err(|error| format!("cannot open {}: {error}", file.display()))?;
    } else {
        Raster::open(&file)?;
    }
    app::run(Some(file))
}

fn version() -> String {
    format!(
        "{} (GDAL {}, PROJ {})",
        env!("CARGO_PKG_VERSION"),
        geotiffy_core::engine_version(),
        geotiffy_core::proj_version()
    )
}

#[cfg(test)]
mod file_types;

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Arguments, clap::Error> {
        Arguments::try_parse_from(["geotiffy"].iter().chain(arguments))
    }

    #[test]
    fn a_file_alone_is_accepted_as_the_desktop_passes_it() {
        let arguments = parse(&["C:/maps/my map.tif"]).unwrap();
        assert_eq!(arguments.file, Some("C:/maps/my map.tif".into()));
        assert!(arguments.command.is_none());
    }

    #[test]
    fn commands_still_work_and_a_mistyped_one_is_refused() {
        assert!(parse(&["info", "a.tif"]).unwrap().file.is_none());
        assert!(parse(&["inof", "a.tif"]).is_err());
        assert!(parse(&["a.tif", "info", "b.tif"]).is_err());
    }
}
