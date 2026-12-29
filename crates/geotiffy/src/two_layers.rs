//! The commands that work on the features of a file with those of another: overlay (clip, difference, intersection,
//! symmetrical difference, union), lines (crossings, split) and location (joins, counts in polygons, the nearest). Each
//! reads both layers, takes the features that `--where` and `--with-where` pick, and saves what it makes as a new file.

use std::error::Error;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use geotiffy_core::{
    ColumnJoin, Crs, Expression, Features, LocationJoin, Matches, Nearest, Overlay, Relation,
};
use serde_json::{Value, json};

use crate::convert::epsg;
use crate::progress::Progress;
use crate::shapes::{self, Shaping, Taken};
use crate::table::HowToRead;

/// The other file of a command that takes two.
#[derive(Args)]
pub struct WithOther {
    /// The other file of points, lines or polygons, which may be the same file. It is only read
    #[arg(long = "with", value_name = "FILE")]
    pub with: PathBuf,
    /// The layer of the other file, when it holds several
    #[arg(long, value_name = "NAME")]
    pub with_layer: Option<String>,
    /// Which of the other's features to take, such as "kind = 'road'". Without it, all of them
    #[arg(long, value_name = "EXPRESSION")]
    pub with_where: Option<String>,
    #[command(flatten)]
    pub systems: Systems,
}

/// The coordinate systems of files that name none, as a table of points does.
#[derive(Args)]
pub struct Systems {
    /// The EPSG code of the coordinate system of the file, when it names none, as a table of points does
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    pub crs: Option<u32>,
    /// The EPSG code of the coordinate system of the other file, when it names none
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    pub with_crs: Option<u32>,
}

impl Systems {
    /// Before anything is read, since a mistake in them is quick to find.
    fn check(&self) -> Result<(Option<Crs>, Option<Crs>), Box<dyn Error>> {
        Ok((
            self.crs.map(Crs::from_epsg).transpose()?,
            self.with_crs.map(Crs::from_epsg).transpose()?,
        ))
    }
}

pub use crate::shapes::assuming;

/// The same, for the commands that may take the file with itself.
#[derive(Args)]
pub struct MaybeWithOther {
    /// The other file of lines. Without it, the lines of the file are taken with each other
    #[arg(long = "with", value_name = "FILE")]
    with: Option<PathBuf>,
    /// The layer of the other file, when it holds several
    #[arg(long, value_name = "NAME", requires = "with")]
    with_layer: Option<String>,
    /// Which of the other's features to take, such as "kind = 'road'". Without it, all of them
    #[arg(long, value_name = "EXPRESSION", requires = "with")]
    with_where: Option<String>,
    #[command(flatten)]
    systems: Systems,
}

#[derive(Args)]
pub struct Paired {
    #[command(flatten)]
    shaping: Shaping,
    #[command(flatten)]
    other: WithOther,
}

#[derive(Args)]
pub struct Crossed {
    #[command(flatten)]
    shaping: Shaping,
    #[command(flatten)]
    other: MaybeWithOther,
}

#[derive(Args)]
pub struct ColumnJoined {
    #[command(flatten)]
    shaping: Shaping,
    /// The other file: a layer, or a plain table: a CSV or TXT file, whose columns are all values, or a table of a GeoPackage
    /// without shapes
    #[arg(long = "with", value_name = "FILE")]
    with: PathBuf,
    /// The layer or table of the other file, when it holds several
    #[arg(long, value_name = "NAME")]
    with_layer: Option<String>,
    /// Which of the other's rows to take, such as "year = 2024". Without it, all of them
    #[arg(long, value_name = "EXPRESSION")]
    with_where: Option<String>,
    /// The column of this file to match
    #[arg(long, value_name = "COLUMN")]
    on: String,
    /// The column of the other to match, when it is not named as that of --on
    #[arg(long, value_name = "COLUMN")]
    with_column: Option<String>,
    /// What a feature gets that matches several rows: a feature for each, the first, or their count and the sum, mean,
    /// lowest and highest of each column of numbers
    #[arg(long, value_enum, default_value_t = ByColumn::Each)]
    matches: ByColumn,
    /// Leave out the features without a match, rather than keep them with empty values
    #[arg(long)]
    only_matched: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum ByColumn {
    Each,
    First,
    Summaries,
}

#[derive(Args)]
pub struct LocationJoined {
    #[command(flatten)]
    shaping: Shaping,
    #[command(flatten)]
    other: WithOther,
    /// How the other's features must lie against a feature to be its match. Can be given several times, or with commas:
    /// one of them is enough
    #[arg(long, value_enum, value_delimiter = ',', default_value = "intersects")]
    test: Vec<Test>,
    /// What a feature gets that matches several of the other's: a feature for each, the one it overlaps most, or their count
    /// and the sum, mean, lowest and highest of each column of numbers
    #[arg(long, value_enum, default_value_t = ByLocation::Each)]
    matches: ByLocation,
    /// Leave out the features without a match, rather than keep them with empty values
    #[arg(long)]
    only_matched: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum ByLocation {
    Each,
    Most,
    Summaries,
}

/// How a feature lies against the other's, as GEOS and QGIS name the tests.
#[derive(Clone, Copy, ValueEnum)]
pub enum Test {
    /// They have at least one point in common
    Intersects,
    /// They meet, but only on their outlines or the ends of lines
    Touches,
    /// The feature lies inside the other's: a point on its outline does not
    Within,
    /// The other's feature lies inside it
    Contains,
    /// A line crosses the other's line, or runs from the inside of a polygon to its outside
    Crosses,
    /// Of the same kind, they share part of their inside, and each has a part the other has not
    Overlaps,
    /// They cover the same place, whatever their corners
    Equals,
    /// No point in common with any of the other's features
    Apart,
}

pub fn relations(tests: &[Test]) -> Vec<Relation> {
    (tests.iter())
        .map(|test| match test {
            Test::Intersects => Relation::Intersects,
            Test::Touches => Relation::Touches,
            Test::Within => Relation::Within,
            Test::Contains => Relation::Contains,
            Test::Crosses => Relation::Crosses,
            Test::Overlaps => Relation::Overlaps,
            Test::Equals => Relation::Equals,
            Test::Apart => Relation::Apart,
        })
        .collect()
}

#[derive(Args)]
pub struct Counted {
    #[command(flatten)]
    shaping: Shaping,
    #[command(flatten)]
    other: WithOther,
    /// Sum this column of the other's points, rather than only count them
    #[arg(long, value_name = "COLUMN", conflicts_with = "lengths")]
    weight: Option<String>,
    /// Sum the lengths of the other's lines inside each polygon, rather than count points
    #[arg(long)]
    lengths: bool,
}

#[derive(Args)]
pub struct Nearby {
    #[command(flatten)]
    shaping: Shaping,
    #[command(flatten)]
    other: WithOther,
    /// How many of the nearest to take, each a feature of its own
    #[arg(long, default_value_t = 1)]
    count: usize,
    /// Only those within this distance, in metres for a layer in longitudes and latitudes, otherwise in the units of its
    /// coordinate system
    #[arg(long, value_name = "DISTANCE")]
    within: Option<f64>,
    /// Leave out the features with none of the other's near, rather than keep them with empty values
    #[arg(long)]
    only_matched: bool,
}

/// Before anything is read, since a mistake in it is quick to find.
fn parsed(expression: Option<&str>, option: &str) -> Result<Option<Expression>, Box<dyn Error>> {
    Ok((expression.map(Expression::parse).transpose())
        .map_err(|mistake| format!("{option} is wrong {mistake}"))?)
}

/// The other's features, and those of them that `--with-where` picks.
pub fn read_other(
    with: &Path,
    layer: Option<&str>,
    expression: Option<&Expression>,
    crs: Option<Crs>,
    as_table: bool,
) -> Result<Taken, Box<dyn Error>> {
    let features = match as_table {
        true => {
            let mut progress = Progress::new("Reading the other");
            Features::open_table(with, layer, &mut |done| progress.update(done))?
        }
        false => shapes::read(with, layer, &HowToRead::default())?,
    };
    let features = assuming(features, crs, "--with-crs");
    let among = match expression {
        Some(expression) => {
            let mut progress = Progress::new("Selecting the other's");
            Some(features.select(expression, None, &mut |done| progress.update(done))?)
        }
        None => None,
    };
    Ok(Taken { features, among })
}

/// What `--json` adds about the other file. The names are documented in docs/command-line.md: scripts depend on them.
fn about(other: &Taken, with: &Path) -> Value {
    json!({
        "with": with.display().to_string(),
        "with_features": other.features.len(),
        "with_used": other.among.as_ref().map_or(other.features.len(), Vec::len),
    })
}

/// Reads both files, makes new features of those taken, and saves them.
fn run(
    shaping: &Shaping,
    other: (&Path, Option<&str>, Option<&str>),
    systems: Option<&Systems>,
    as_table: bool,
    doing: &'static str,
    make: impl FnOnce(
        &Taken,
        &Taken,
        &mut dyn FnMut(f64) -> std::ops::ControlFlow<()>,
    ) -> Result<geotiffy_core::ShapesMade, Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let (with, layer, expression) = other;
    let expression = parsed(expression, "--with-where")?;
    let (crs, with_crs) = match systems {
        Some(systems) => systems.check()?,
        None => (None, None),
    };
    let taken = shaping.taken_as(crs)?;
    let theirs = read_other(with, layer, expression.as_ref(), with_crs, as_table)?;
    let made = {
        let mut progress = Progress::new(doing);
        make(&taken, &theirs, &mut |done| progress.update(done))?
    };
    let made = geotiffy_core::ShapesMade {
        features: made.features.also_from(with),
        ..made
    };
    shaping.save(&taken, &made, about(&theirs, with))
}

impl WithOther {
    fn parts(&self) -> (&Path, Option<&str>, Option<&str>) {
        (
            &self.with,
            self.with_layer.as_deref(),
            self.with_where.as_deref(),
        )
    }
}

fn overlay(arguments: &Paired, how: Overlay, doing: &'static str) -> Result<(), Box<dyn Error>> {
    let paired = &arguments.shaping;
    run(
        paired,
        arguments.other.parts(),
        Some(&arguments.other.systems),
        false,
        doing,
        |taken, theirs, on_progress| {
            Ok((taken.features).overlay(
                how,
                &theirs.features,
                taken.among(),
                theirs.among(),
                on_progress,
            )?)
        },
    )
}

pub fn clip(arguments: &Paired) -> Result<(), Box<dyn Error>> {
    overlay(arguments, Overlay::Clip, "Clipping")
}

pub fn difference(arguments: &Paired) -> Result<(), Box<dyn Error>> {
    overlay(arguments, Overlay::Difference, "Cutting out")
}

pub fn intersection(arguments: &Paired) -> Result<(), Box<dyn Error>> {
    overlay(arguments, Overlay::Intersection, "Intersecting")
}

pub fn symmetrical_difference(arguments: &Paired) -> Result<(), Box<dyn Error>> {
    overlay(
        arguments,
        Overlay::SymmetricalDifference,
        "Finding what one covers",
    )
}

pub fn union(arguments: &Paired) -> Result<(), Box<dyn Error>> {
    overlay(arguments, Overlay::Union, "Joining")
}

pub fn split(arguments: &Paired) -> Result<(), Box<dyn Error>> {
    let shaping = &arguments.shaping;
    run(
        shaping,
        arguments.other.parts(),
        Some(&arguments.other.systems),
        false,
        "Splitting",
        |taken, theirs, on_progress| {
            Ok((taken.features).split(
                &theirs.features,
                taken.among(),
                theirs.among(),
                on_progress,
            )?)
        },
    )
}

pub fn crossings(arguments: &Crossed) -> Result<(), Box<dyn Error>> {
    let (shaping, other) = (&arguments.shaping, &arguments.other);
    let Some(with) = &other.with else {
        if other.systems.with_crs.is_some() {
            return Err("--with-crs is for the file of --with".into());
        }
        return shaping.run("Finding crossings", |taken, on_progress| {
            Ok((taken.features).crossings(None, taken.among(), None, on_progress)?)
        });
    };
    let parts = (
        with.as_path(),
        other.with_layer.as_deref(),
        other.with_where.as_deref(),
    );
    run(
        shaping,
        parts,
        Some(&other.systems),
        false,
        "Finding crossings",
        |taken, theirs, on_progress| {
            Ok((taken.features).crossings(
                Some(&theirs.features),
                taken.among(),
                theirs.among(),
                on_progress,
            )?)
        },
    )
}

pub fn join(arguments: &ColumnJoined) -> Result<(), Box<dyn Error>> {
    let parts = (
        arguments.with.as_path(),
        arguments.with_layer.as_deref(),
        arguments.with_where.as_deref(),
    );
    run(
        &arguments.shaping,
        parts,
        None,
        true,
        "Joining",
        |taken, theirs, on_progress| {
            let mine = taken.columns(std::slice::from_ref(&arguments.on), "--on")?[0];
            let name = arguments.with_column.as_ref().unwrap_or(&arguments.on);
            let option = match arguments.with_column {
                Some(_) => "--with-column",
                None => "--on",
            };
            let theirs_column = theirs.columns(std::slice::from_ref(name), option)?[0];
            let how = ColumnJoin {
                columns: (mine, theirs_column),
                matches: match arguments.matches {
                    ByColumn::Each => Matches::Each,
                    ByColumn::First => Matches::Most,
                    ByColumn::Summaries => Matches::Summaries,
                },
                keep_unmatched: !arguments.only_matched,
            };
            Ok((taken.features).join_by_column(
                &theirs.features,
                &how,
                taken.among(),
                theirs.among(),
                on_progress,
            )?)
        },
    )
}

pub fn join_location(arguments: &LocationJoined) -> Result<(), Box<dyn Error>> {
    let how = LocationJoin {
        tests: relations(&arguments.test),
        matches: match arguments.matches {
            ByLocation::Each => Matches::Each,
            ByLocation::Most => Matches::Most,
            ByLocation::Summaries => Matches::Summaries,
        },
        keep_unmatched: !arguments.only_matched,
    };
    let shaping = &arguments.shaping;
    run(
        shaping,
        arguments.other.parts(),
        Some(&arguments.other.systems),
        false,
        "Joining",
        |taken, theirs, on_progress| {
            Ok((taken.features).join_by_location(
                &theirs.features,
                &how,
                taken.among(),
                theirs.among(),
                on_progress,
            )?)
        },
    )
}

pub fn count_in(arguments: &Counted) -> Result<(), Box<dyn Error>> {
    let shaping = &arguments.shaping;
    let doing = match arguments.lengths {
        true => "Measuring",
        false => "Counting",
    };
    run(
        shaping,
        arguments.other.parts(),
        Some(&arguments.other.systems),
        false,
        doing,
        |taken, theirs, on_progress| {
            let (other, among, other_among) = (&theirs.features, taken.among(), theirs.among());
            if arguments.lengths {
                return Ok((taken.features).lengths_in(other, among, other_among, on_progress)?);
            }
            let weight = match &arguments.weight {
                Some(name) => Some(theirs.columns(std::slice::from_ref(name), "--weight")?[0]),
                None => None,
            };
            Ok((taken.features).count_in(other, weight, among, other_among, on_progress)?)
        },
    )
}

pub fn nearest(arguments: &Nearby) -> Result<(), Box<dyn Error>> {
    let how = Nearest {
        count: arguments.count,
        within: arguments.within,
        keep_unmatched: !arguments.only_matched,
    };
    let shaping = &arguments.shaping;
    run(
        shaping,
        arguments.other.parts(),
        Some(&arguments.other.systems),
        false,
        "Finding the nearest",
        |taken, theirs, on_progress| {
            Ok((taken.features).nearest(
                &theirs.features,
                &how,
                taken.among(),
                theirs.among(),
                on_progress,
            )?)
        },
    )
}
