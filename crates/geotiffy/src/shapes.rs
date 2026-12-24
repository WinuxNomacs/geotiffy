//! The commands that make shapes from the shapes of a file of points, lines or polygons: buffers, dissolving, hulls,
//! centroids, simplifying, densifying, fixing, outlines and parts. Each reads a layer, takes the features that `--where`
//! picks, and saves what it makes as a new file.

use std::error::Error;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use geotiffy_core::{
    Buffering, Contents, Corners, Crs, Ends, Expression, Features, Grouping, Hull, LineFile,
    PointTable, ShapeProblem, ShapesMade,
};
use serde_json::{Value, json};

use crate::output::{self, note};
use crate::progress::Progress;
use crate::table::HowToRead;

/// What every command that writes features from features takes, besides its files.
#[derive(Args)]
pub struct ForFeatures {
    /// For a file of points, lines or polygons: which features to take, such as "height > 10 and kind = 'roof'". Without
    /// it, all of them
    #[arg(long = "where", value_name = "EXPRESSION")]
    expression: Option<String>,
    /// For a file of points, lines or polygons: the name of the layer in the file written, when it is not to be that of
    /// the layer read
    #[arg(long, value_name = "NAME")]
    pub(crate) as_layer: Option<String>,
    #[command(flatten)]
    table: HowToRead,
    /// Print JSON, for scripts
    #[arg(long)]
    pub(crate) json: bool,
}

/// The files of a command that makes shapes from shapes.
#[derive(Args)]
pub struct Shaping {
    /// The file of points, lines or polygons, such as a GeoPackage, GeoJSON, a Shapefile, KML, GPX or a table of points
    /// (.csv, .txt). It is only read
    source: PathBuf,
    /// The file to write, ending in .gpkg, .geojson or .shp
    result: PathBuf,
    /// The layer of a GeoPackage, KML, KMZ or GPX file that holds several
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    /// Replace the file to write if it is there
    #[arg(long)]
    overwrite: bool,
    #[command(flatten)]
    features: ForFeatures,
}

#[derive(Args)]
pub struct Buffered {
    #[command(flatten)]
    shaping: Shaping,
    /// How far from the shapes, in metres for a layer in longitudes and latitudes, otherwise in the units of its
    /// coordinate system. A negative distance shrinks polygons
    #[arg(long, allow_hyphen_values = true)]
    distance: f64,
    /// The shape of the ends of lines, and of the polygons around points
    #[arg(long, value_enum, default_value_t = EndsOf::Round)]
    ends: EndsOf,
    /// The shape of the corners of lines and polygons
    #[arg(long, value_enum, default_value_t = CornersOf::Round)]
    corners: CornersOf,
    /// Make one feature of all the polygons, with the values of the first feature
    #[arg(long)]
    dissolve: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum EndsOf {
    Round,
    Square,
    /// At the end of the line. Points have none
    Flat,
}

#[derive(Clone, Copy, ValueEnum)]
enum CornersOf {
    Round,
    /// Sharp, unless the edges meet at less than 60 degrees: then cut off
    Mitred,
    Bevelled,
}

#[derive(Args)]
pub struct Dissolved {
    #[command(flatten)]
    shaping: Shaping,
    /// Make one feature for each value of this column, rather than one of all. Can be given several times, for each set of
    /// values
    #[arg(long, value_name = "COLUMN")]
    by: Vec<String>,
}

#[derive(Args)]
pub struct Hulled {
    #[command(flatten)]
    shaping: Shaping,
    /// A concave hull rather than a convex one: 2 when no number is given, a smaller one is tighter, and a larger one nearer
    /// to the convex hull
    #[arg(long, value_name = "CONCAVITY", num_args = 0..=1, default_missing_value = "2")]
    concave: Option<f64>,
    /// A hull around each feature, rather than one around all
    #[arg(long, conflicts_with = "by")]
    each: bool,
    /// A hull around the features of each value of this column, rather than one around all. Can be given several times
    #[arg(long, value_name = "COLUMN")]
    by: Vec<String>,
}

#[derive(Args)]
pub struct Centred {
    #[command(flatten)]
    shaping: Shaping,
    /// A point on the surface of each feature, which always lies inside a polygon, rather than its centroid, which can lie
    /// outside
    #[arg(long)]
    inside: bool,
}

#[derive(Args)]
pub struct Simplified {
    #[command(flatten)]
    shaping: Shaping,
    /// How far a line may move, in metres for a layer in longitudes and latitudes, otherwise in the units of its
    /// coordinate system
    #[arg(long, value_name = "DISTANCE")]
    tolerance: f64,
}

#[derive(Args)]
pub struct Densified {
    #[command(flatten)]
    shaping: Shaping,
    /// The longest an edge may be: longer ones get corners between their ends, in metres for a layer in longitudes and
    /// latitudes, otherwise in the units of its coordinate system
    #[arg(long, value_name = "DISTANCE")]
    longest: f64,
}

#[derive(Args)]
pub struct Plain {
    #[command(flatten)]
    shaping: Shaping,
}

#[derive(Args)]
pub struct Cells {
    #[command(flatten)]
    shaping: Shaping,
    /// How far the polygons around the outside reach beyond the points, in percent of the width and of the height of
    /// their bounds
    #[arg(long, value_name = "PERCENT", default_value_t = geotiffy_core::VORONOI_MARGIN)]
    margin: f64,
}

/// Whether the file, or its layer, holds points, lines or polygons rather than a raster.
pub fn holds_features(file: &Path, layer: Option<&str>) -> Result<bool, Box<dyn Error>> {
    Ok(Features::is_vector_file(file) && !Contents::names_raster(file, layer)?)
}

impl ForFeatures {
    /// Whether any of these options was given, which a raster has no use for.
    pub fn are_given(&self) -> bool {
        self.picks() || self.json
    }

    /// Whether any of these options was given but `--json`.
    pub fn picks(&self) -> bool {
        self.expression.is_some() || self.as_layer.is_some() || self.table.is_given()
    }

    /// Before anything is read, since a mistake in them is quick to find.
    fn expression(&self) -> Result<Option<Expression>, Box<dyn Error>> {
        Ok((self
            .expression
            .as_deref()
            .map(Expression::parse)
            .transpose())
        .map_err(|mistake| format!("--where is wrong {mistake}"))?)
    }

    /// Refuses a result that cannot hold features with columns, before anything is read.
    fn read_into(&self, result: &Path) -> Result<(), Box<dyn Error>> {
        LineFile::named(result)
            .ok()
            .filter(|file| *file != LineFile::Dxf)
            .ok_or_else(|| {
                format!(
                    "{}: its name must end in .gpkg, .geojson or .shp",
                    result.display()
                )
            })?;
        Ok(())
    }

    /// The features of a file, and those of them that `--where` picks.
    pub fn read(
        &self,
        source: &Path,
        layer: Option<&str>,
        result: &Path,
    ) -> Result<Taken, Box<dyn Error>> {
        self.read_as(source, layer, result, None)
    }

    /// The same, said to be in the system `crs` (of `--crs`) when their file names none.
    pub fn read_as(
        &self,
        source: &Path,
        layer: Option<&str>,
        result: &Path,
        crs: Option<Crs>,
    ) -> Result<Taken, Box<dyn Error>> {
        self.read_into(result)?;
        self.taken_from(source, layer, crs)
    }

    /// The features of a file that `--where` picks, for a result that is not a file of features.
    pub fn taken_from(
        &self,
        source: &Path,
        layer: Option<&str>,
        crs: Option<Crs>,
    ) -> Result<Taken, Box<dyn Error>> {
        let expression = self.expression()?;
        let features = assuming(read(source, layer, &self.table)?, crs, "--crs");
        let among = match &expression {
            Some(expression) => {
                let mut progress = Progress::new("Selecting");
                Some(features.select(expression, None, &mut |done| progress.update(done))?)
            }
            None => None,
        };
        Ok(Taken { features, among })
    }

    /// Saves the features made, says what the file does not keep, and what was made.
    pub fn save(
        &self,
        taken: &Taken,
        made: &ShapesMade,
        result: &Path,
        overwrite: bool,
        more: Value,
    ) -> Result<(), Box<dyn Error>> {
        let not_kept = self.write(&made.features, None, result, overwrite)?;
        let count = made.features.len();
        self.tell(taken, count, made.left_out, not_kept, result, more)
    }

    /// Writes the features, `among` or all, and gives the notes on what the file does not keep, which are said unless
    /// JSON is printed.
    pub fn write(
        &self,
        features: &Features,
        among: Option<&[usize]>,
        result: &Path,
        overwrite: bool,
    ) -> Result<Vec<String>, Box<dyn Error>> {
        let file = LineFile::named(result)?;
        let not_kept = features.not_kept(file, among)?;
        if !self.json {
            for note in &not_kept {
                output::note(note);
            }
        }
        let mut progress = Progress::new("Saving");
        let layer = self.as_layer.as_deref();
        features.save(result, layer, among, overwrite, &mut |done| {
            progress.update(done)
        })?;
        Ok(not_kept)
    }

    /// Says what was made.
    fn tell(
        &self,
        taken: &Taken,
        count: usize,
        left_out: usize,
        not_kept: Vec<String>,
        result: &Path,
        more: Value,
    ) -> Result<(), Box<dyn Error>> {
        let (all, used) = (taken.features.len(), taken.used());
        if self.json {
            // The names are documented in docs/command-line.md: scripts depend on them.
            let mut value = json!({
                "file": taken.features.info().path.display().to_string(),
                "features": all,
                "used": used,
                "made": count,
                "left_out": left_out,
                "result": result.display().to_string(),
                "not_kept": not_kept,
            });
            if let (Some(value), Value::Object(more)) = (value.as_object_mut(), more) {
                value.extend(more);
            }
            return output::print_json(&value);
        }
        match left_out {
            0 => {}
            1 => note("1 gave no shape, and is left out"),
            many => note(format_args!("{many} gave no shape, and are left out")),
        }
        let of = match taken.among {
            Some(_) => format!(" of {all}"),
            None => String::new(),
        };
        output::print(&format!(
            "{} made from {used}{of}, saved in {}\n",
            features(count),
            result.display()
        ))
    }
}

/// "1 feature", "2 features".
fn features(count: usize) -> String {
    match count {
        1 => "1 feature".to_owned(),
        _ => format!("{count} features"),
    }
}

/// A layer, or a table of points, as the commands read them.
pub fn read(
    source: &Path,
    layer: Option<&str>,
    table: &HowToRead,
) -> Result<Features, Box<dyn Error>> {
    if PointTable::is_named_so(source) {
        if layer.is_some() {
            return Err(
                "--layer is for a file that holds several layers, which a table never does".into(),
            );
        }
        return Ok(table.read(source)?.0);
    }
    table.refuse_for(source)?;
    let mut progress = Progress::new("Reading");
    Ok(Features::open_layer(source, layer, &mut |done| {
        progress.update(done)
    })?)
}

/// The features said to be in the system given, unless their file names one, which counts instead, as `sample` does.
pub fn assuming(features: Features, given: Option<Crs>, option: &str) -> Features {
    let Some(given) = given else {
        return features;
    };
    if let Some(own) = &features.info().crs {
        note(format_args!(
            "{} names its coordinate system, {}, which counts instead of {option}",
            features.info().path.display(),
            own.name
        ));
    }
    features.assuming(given)
}

/// The features read, and those that `--where` picked.
pub struct Taken {
    pub features: Features,
    pub among: Option<Vec<usize>>,
}

impl Taken {
    pub fn among(&self) -> Option<&[usize]> {
        self.among.as_deref()
    }

    pub fn used(&self) -> usize {
        self.among.as_ref().map_or(self.features.len(), Vec::len)
    }

    /// The columns named, counted from 0.
    pub(crate) fn columns(
        &self,
        names: &[String],
        option: &str,
    ) -> Result<Vec<usize>, Box<dyn Error>> {
        (names.iter())
            .map(|name| {
                self.features.column_named(name).ok_or_else(|| {
                    let columns = self.features.info().columns.iter();
                    let columns: Vec<&str> = columns.map(|column| column.name.as_str()).collect();
                    let there = match columns.is_empty() {
                        true => "it has none".to_owned(),
                        false => format!("it has {}", columns.join(", ")),
                    };
                    format!("{option} {name}: the layer has no such column, and {there}").into()
                })
            })
            .collect()
    }
}

impl Shaping {
    /// Reads the features, makes new ones of those taken, and saves them.
    pub(crate) fn run(
        &self,
        doing: &'static str,
        make: impl FnOnce(
            &Taken,
            &mut dyn FnMut(f64) -> std::ops::ControlFlow<()>,
        ) -> Result<ShapesMade, Box<dyn Error>>,
    ) -> Result<(), Box<dyn Error>> {
        let taken = self.taken()?;
        let made = {
            let mut progress = Progress::new(doing);
            make(&taken, &mut |done| progress.update(done))?
        };
        self.save(&taken, &made, json!({}))
    }

    pub(crate) fn taken(&self) -> Result<Taken, Box<dyn Error>> {
        self.taken_as(None)
    }

    /// Whether JSON is printed, so that notes are not.
    pub(crate) fn json(&self) -> bool {
        self.features.json
    }

    pub(crate) fn taken_as(&self, crs: Option<Crs>) -> Result<Taken, Box<dyn Error>> {
        (self.features).read_as(&self.source, self.layer.as_deref(), &self.result, crs)
    }

    pub(crate) fn save(
        &self,
        taken: &Taken,
        made: &ShapesMade,
        more: Value,
    ) -> Result<(), Box<dyn Error>> {
        (self.features).save(taken, made, &self.result, self.overwrite, more)
    }
}

pub fn buffer(arguments: &Buffered) -> Result<(), Box<dyn Error>> {
    let how = Buffering {
        distance: arguments.distance,
        ends: match arguments.ends {
            EndsOf::Round => Ends::Round,
            EndsOf::Square => Ends::Square,
            EndsOf::Flat => Ends::Flat,
        },
        corners: match arguments.corners {
            CornersOf::Round => Corners::Round,
            CornersOf::Mitred => Corners::Mitred,
            CornersOf::Bevelled => Corners::Bevelled,
        },
        dissolve: arguments.dissolve,
    };
    (arguments.shaping).run("Buffering", |taken, on_progress| {
        Ok((taken.features).buffer(&how, taken.among(), on_progress)?)
    })
}

pub fn dissolve(arguments: &Dissolved) -> Result<(), Box<dyn Error>> {
    (arguments.shaping).run("Dissolving", |taken, on_progress| {
        let columns = taken.columns(&arguments.by, "--by")?;
        Ok((taken.features).dissolve(&columns, taken.among(), on_progress)?)
    })
}

pub fn hull(arguments: &Hulled) -> Result<(), Box<dyn Error>> {
    let hull = match arguments.concave {
        Some(concavity) => Hull::Concave(concavity),
        None => Hull::Convex,
    };
    (arguments.shaping).run("Drawing hulls", |taken, on_progress| {
        let grouping = match (arguments.each, arguments.by.is_empty()) {
            (true, _) => Grouping::Each,
            (false, true) => Grouping::All,
            (false, false) => Grouping::By(taken.columns(&arguments.by, "--by")?),
        };
        Ok((taken.features).hulls(hull, &grouping, taken.among(), on_progress)?)
    })
}

pub fn centroids(arguments: &Centred) -> Result<(), Box<dyn Error>> {
    (arguments.shaping).run("Finding centroids", |taken, on_progress| {
        Ok((taken.features).centroids(arguments.inside, taken.among(), on_progress)?)
    })
}

pub fn simplify(arguments: &Simplified) -> Result<(), Box<dyn Error>> {
    (arguments.shaping).run("Simplifying", |taken, on_progress| {
        Ok((taken.features).simplify(arguments.tolerance, taken.among(), on_progress)?)
    })
}

pub fn densify(arguments: &Densified) -> Result<(), Box<dyn Error>> {
    (arguments.shaping).run("Densifying", |taken, on_progress| {
        Ok((taken.features).densify(arguments.longest, taken.among(), on_progress)?)
    })
}

pub fn outlines(arguments: &Plain) -> Result<(), Box<dyn Error>> {
    (arguments.shaping).run("Drawing outlines", |taken, on_progress| {
        Ok((taken.features).outlines(taken.among(), on_progress)?)
    })
}

pub fn parts(arguments: &Plain) -> Result<(), Box<dyn Error>> {
    (arguments.shaping).run("Taking parts apart", |taken, on_progress| {
        Ok((taken.features).parts(taken.among(), on_progress)?)
    })
}

pub fn delaunay(arguments: &Plain) -> Result<(), Box<dyn Error>> {
    of_corners(
        &arguments.shaping,
        "Making triangles",
        |taken, on_progress| Ok((taken.features).delaunay(taken.among(), on_progress)?),
    )
}

pub fn voronoi(arguments: &Cells) -> Result<(), Box<dyn Error>> {
    of_corners(
        &arguments.shaping,
        "Making polygons",
        |taken, on_progress| {
            Ok((taken.features).voronoi(arguments.margin, taken.among(), on_progress)?)
        },
    )
}

/// Shapes made over the corners of features, where `left_out` counts the corners that became one with another's.
fn of_corners(
    shaping: &Shaping,
    doing: &'static str,
    make: impl FnOnce(
        &Taken,
        &mut dyn FnMut(f64) -> std::ops::ControlFlow<()>,
    ) -> Result<ShapesMade, Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let taken = shaping.taken()?;
    let made = {
        let mut progress = Progress::new(doing);
        make(&taken, &mut |done| progress.update(done))?
    };
    if !shaping.features.json {
        match made.left_out {
            0 => {}
            1 => note("1 corner lies at the place of another feature's, and became one with it"),
            many => note(format_args!(
                "{many} corners lie at the places of other features', and became one with them"
            )),
        }
    }
    let merged = made.left_out;
    let made = ShapesMade {
        features: made.features,
        left_out: 0,
    };
    shaping.save(&taken, &made, json!({ "merged": merged }))
}

/// A feature it cannot fix is kept as it was, and said.
pub fn fix(arguments: &Plain) -> Result<(), Box<dyn Error>> {
    let shaping = &arguments.shaping;
    let taken = shaping.taken()?;
    let (made, left) = {
        let mut progress = Progress::new("Fixing");
        let on_progress = &mut |done| progress.update(done);
        (taken.features).fix_shapes(taken.among(), on_progress)?
    };
    if !shaping.features.json {
        for problem in &left {
            note(format_args!(
                "feature {}: {}, which cannot be fixed: it is kept as it was",
                problem.feature, problem.problem
            ));
        }
    }
    shaping.save(&taken, &made, json!({ "problems": problems(&left) }))
}

/// The names are documented in docs/command-line.md: scripts depend on them.
pub fn problems(problems: &[ShapeProblem]) -> Value {
    (problems.iter())
        .map(|problem| json!({ "feature": problem.feature, "problem": problem.problem }))
        .collect()
}

/// `polygons` for a file of lines: each line closed into a polygon, or with `enclosed`, each area that the lines enclose
/// together.
pub fn lines_to_polygons(
    source: &Path,
    result: &Path,
    layer: Option<&str>,
    overwrite: bool,
    enclosed: bool,
    features: &ForFeatures,
) -> Result<(), Box<dyn Error>> {
    let taken = features.read(source, layer, result)?;
    let made = {
        let mut progress = Progress::new("Drawing polygons");
        let on_progress = &mut |done| progress.update(done);
        match enclosed {
            true => (taken.features).enclosed(taken.among(), on_progress)?,
            false => (taken.features).lines_to_polygons(taken.among(), on_progress)?,
        }
    };
    features.save(&taken, &made, result, overwrite, json!({}))
}

/// `convert` for a file of points, lines or polygons: into another format, and into another coordinate system with one.
pub fn convert(
    source: &Path,
    result: &Path,
    layer: Option<&str>,
    crs: Option<Crs>,
    overwrite: bool,
    features: &ForFeatures,
) -> Result<(), Box<dyn Error>> {
    let taken = features.read(source, layer, result)?;
    let Some(crs) = &crs else {
        let not_kept = features.write(&taken.features, taken.among(), result, overwrite)?;
        let count = taken.used();
        return features.tell(&taken, count, 0, not_kept, result, json!({}));
    };
    let made = {
        let mut progress = Progress::new("Converting");
        let on_progress = &mut |done| progress.update(done);
        (taken.features).reproject(crs, taken.among(), on_progress)?
    };
    features.save(&taken, &made, result, overwrite, json!({}))
}

/// `merge` for files of points, lines or polygons: one layer of all their features, in the coordinate system of the first,
/// with a column naming the layer that each came from.
pub fn merge(
    sources: &[PathBuf],
    result: &Path,
    overwrite: bool,
    features: &ForFeatures,
) -> Result<(), Box<dyn Error>> {
    if features.expression.is_some() {
        return Err("--where is not for merging: select the features of each file first".into());
    }
    features.read_into(result)?;
    let layers = (sources.iter())
        .map(|source| read(source, None, &features.table))
        .collect::<Result<Vec<Features>, _>>()?;
    let named: Vec<(String, &Features)> = (sources.iter().zip(&layers))
        .map(|(source, layer)| {
            let name = (layer.info().layer.clone()).unwrap_or_else(|| {
                (source.file_stem()).map_or(String::new(), |stem| stem.to_string_lossy().into())
            });
            (name, layer)
        })
        .collect();
    let merged = {
        let mut progress = Progress::new("Merging");
        Features::merge(&named, &mut |done| progress.update(done))?
    };
    let not_kept = features.write(&merged, None, result, overwrite)?;
    let all: usize = layers.iter().map(Features::len).sum();
    if features.json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        let files: Vec<String> = (sources.iter())
            .map(|source| source.display().to_string())
            .collect();
        return output::print_json(&json!({
            "files": files,
            "features": all,
            "result": result.display().to_string(),
            "not_kept": not_kept,
        }));
    }
    output::print(&format!(
        "{} of {} files, saved in {}\n",
        self::features(all),
        sources.len(),
        result.display()
    ))
}

/// `validate` for a file of points, lines or polygons: what is wrong with the shapes of its features. A problem is a
/// failure, so that a script can tell from the exit code.
pub fn validate(
    file: &Path,
    layer: Option<&str>,
    expression: Option<&str>,
    table: &HowToRead,
    json: bool,
) -> Result<(), Box<dyn Error>> {
    let expression = (expression.map(Expression::parse).transpose())
        .map_err(|mistake| format!("--where is wrong {mistake}"))?;
    let features = read(file, layer, table)?;
    let among = match &expression {
        Some(expression) => {
            let mut progress = Progress::new("Selecting");
            Some(features.select(expression, None, &mut |done| progress.update(done))?)
        }
        None => None,
    };
    let found = {
        let mut progress = Progress::new("Checking");
        features.check_shapes(among.as_deref(), &mut |done| progress.update(done))?
    };
    let checked = among.as_ref().map_or(features.len(), Vec::len);
    let mut wrong: Vec<usize> = found.iter().map(|problem| problem.feature).collect();
    wrong.dedup();
    if json {
        // The names are documented in docs/command-line.md: scripts depend on them.
        output::print_json(&json!({
            "file": file.display().to_string(),
            "features": features.len(),
            "checked": checked,
            "wrong": wrong.len(),
            "problems": problems(&found),
        }))?;
    } else {
        let mut text = String::new();
        if found.is_empty() {
            text.push_str(&format!(
                "No problems found in {}\n",
                self::features(checked)
            ));
        }
        for problem in &found {
            text.push_str(&format!(
                "Feature {}: {}\n",
                problem.feature, problem.problem
            ));
        }
        output::print(&text)?;
    }
    match wrong.len() {
        0 => Ok(()),
        count => Err(format!("features with problems: {count} of {checked}").into()),
    }
}
