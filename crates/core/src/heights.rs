//! What heights are counted from: the ellipsoid, as a satellite receiver gives them, or the sea as a geoid model has it, and the
//! way from one to the other. The world's models, EGM96 and EGM2008, are inside the program. A country's own is a file that
//! PROJ's server has, which is downloaded when the user asks for it (`models.txt` lists them) and is read here rather than by
//! PROJ, whose build takes no grid from a disk, so that a file cannot name one.
//!
//! A model counts from the ellipsoid of its own system, and a surface from that of the system it is in. Between two systems of
//! satellite positioning PROJ says how far these are apart. One made before satellites, such as OSGB36, has an ellipsoid that
//! no receiver ever measured from: heights in it that are "above the ellipsoid" are above that of the model's system.

mod grid;
#[allow(dead_code)] // `cargo xtask` packs.
mod packed;

use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use sha2::{Digest, Sha256};

use crate::convert::ConvertOptions;
use crate::crs::{Crs, ToEllipsoid};
use crate::description::{BandDescription, Description};
use crate::error::{Error, Result, printable};
use crate::job::OnProgress;
use crate::made_by::{MadeBy, Recording};
use crate::numbers::Numbers;
use crate::pixels::{Blank, NewRaster};
use crate::raster::{Raster, Window};
use crate::relief::metres_of;
use crate::web::Web;
use grid::Grid;

static EGM96: &[u8] = include_bytes!("../../../third_party/heights/egm96.heights");
static EGM2008: &[u8] = include_bytes!("../../../third_party/heights/egm2008.heights");

/// Between places this many pixels apart, longitude and latitude are taken to change evenly.
const STEP: usize = 32;

/// A model of how high the sea lies above an ellipsoid, or would lie under the land.
#[derive(Debug, PartialEq)]
pub struct HeightModel {
    /// Such as `us_noaa_g2018u0.tif`, or `EGM2008` for one inside the program. No two have the same.
    pub file: String,
    pub name: String,
    /// The EPSG code of the system whose ellipsoid it counts from.
    pub from: u32,
    /// The EPSG code of the heights that it leads to.
    pub to: u32,
    /// How good its owner says the heights are, in metres.
    pub accuracy: Option<f64>,
    /// West, south, east and north of where it is meant for, in degrees. The east is less than the west across the date line.
    pub bounds: [f64; 4],
    pub area: String,
    pub owner: String,
    pub licence: String,
    download: Option<Download>,
}

#[derive(Debug, PartialEq)]
struct Download {
    bytes: u64,
    sha256: String,
}

static MODELS: LazyLock<Vec<HeightModel>> = LazyLock::new(|| {
    let national = include_str!("heights/models.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| HeightModel::listed(line).expect("the list of models is whole"));
    let of_world = |name: &str, to, accuracy| HeightModel {
        file: name.to_owned(),
        name: name.to_owned(),
        from: 4979,
        to,
        accuracy: Some(accuracy),
        bounds: [-180.0, -90.0, 180.0, 90.0],
        area: "World".to_owned(),
        owner: "National Geospatial-Intelligence Agency".to_owned(),
        licence: "public domain".to_owned(),
        download: None,
    };
    // As good as PROJ's database says, rounded.
    national
        .chain([of_world("EGM2008", 3855, 0.1), of_world("EGM96", 5773, 1.0)])
        .collect()
});

impl HeightModel {
    fn listed(line: &str) -> Option<HeightModel> {
        let mut parts = line.split('\t');
        let mut next = || parts.next();
        Some(HeightModel {
            file: next()?.to_owned(),
            name: next()?.to_owned(),
            from: next()?.parse().ok()?,
            to: next()?.parse().ok()?,
            accuracy: next()?.parse().ok(),
            bounds: [
                next()?.parse().ok()?,
                next()?.parse().ok()?,
                next()?.parse().ok()?,
                next()?.parse().ok()?,
            ],
            area: next()?.to_owned(),
            download: Some(Download {
                bytes: next()?.parse().ok()?,
                sha256: next()?.to_owned(),
            }),
            owner: next()?.to_owned(),
            licence: next()?.to_owned(),
        })
    }

    /// All of them: the countries' own first, then EGM2008 and EGM96.
    pub fn all() -> &'static [HeightModel] {
        &MODELS
    }

    /// Those meant for a place, given in degrees, in the same order.
    pub fn at(longitude: f64, latitude: f64) -> impl Iterator<Item = &'static HeightModel> {
        MODELS
            .iter()
            .filter(move |it| it.covers(longitude, latitude))
    }

    /// The one that leads to the heights with this EPSG code, best for a place, given in degrees.
    pub fn leading_to(code: u32, longitude: f64, latitude: f64) -> Option<&'static HeightModel> {
        HeightModel::at(longitude, latitude).find(|it| it.to == code)
    }

    fn covers(&self, longitude: f64, latitude: f64) -> bool {
        let [west, south, east, north] = self.bounds;
        let across = (east - west).rem_euclid(360.0);
        let is_round = across == 0.0;
        (south..=north).contains(&latitude)
            && (is_round || (longitude - west).rem_euclid(360.0) <= across)
    }

    /// Whether it is in the program itself.
    pub fn is_inside(&self) -> bool {
        self.download.is_none()
    }

    /// How large the file to download is. 0 for one inside the program.
    pub fn bytes(&self) -> u64 {
        self.download.as_ref().map_or(0, |it| it.bytes)
    }

    /// What the heights that it leads to are called, such as `NAVD88 height`.
    pub fn heights(&self) -> String {
        Crs::from_epsg(self.to).map_or_else(|_| format!("EPSG:{}", self.to), |crs| crs.name)
    }

    /// What the heights that it leads to are counted from.
    fn datum(&self) -> Option<String> {
        Crs::from_epsg(self.to).ok()?.vertical_datum()
    }

    fn grid(&self, models: &ModelFolder) -> Result<Grid> {
        let grid = match self.to {
            _ if !self.is_inside() => Grid::file(&models.whole(self)?),
            5773 => Grid::packed(EGM96),
            _ => Grid::packed(EGM2008),
        };
        grid.map_err(|error| error.context(format_args!("cannot read the model {}", self.name)))
    }
}

/// PROJ's server, which has the grids of the survey agencies for everyone.
const SERVER: &str = "https://cdn.proj.org";

/// The folder that downloaded models are kept in, and where they come from.
#[derive(Debug, Clone)]
pub struct ModelFolder {
    /// `None` when the system names no place for one: only the models inside the program can be used then.
    folder: Option<PathBuf>,
    server: String,
}

/// No folder at all, so only with the models inside the program.
impl Default for ModelFolder {
    fn default() -> Self {
        ModelFolder {
            folder: None,
            server: SERVER.to_owned(),
        }
    }
}

impl ModelFolder {
    pub fn new(folder: PathBuf) -> ModelFolder {
        ModelFolder {
            folder: Some(folder),
            ..ModelFolder::default()
        }
    }

    /// Beside the settings when the user chose a place for those, or else in the system's folder for a program's data.
    pub fn usual() -> ModelFolder {
        ModelFolder {
            folder: crate::settings_place::data_folder().map(|it| it.join("height-models")),
            ..ModelFolder::default()
        }
    }

    /// The same with its models from another server, for tests.
    #[doc(hidden)]
    pub fn from_server(self, server: String) -> ModelFolder {
        ModelFolder { server, ..self }
    }

    /// Where a model comes from: what the user is told before it is downloaded.
    pub fn server(&self) -> &str {
        self.server
            .split_once("://")
            .map_or(&self.server, |it| it.1)
    }

    /// Downloads a model, unless it is here. Only the file that was published is kept.
    pub fn download(&self, model: &HeightModel, web: &Web, on_progress: OnProgress) -> Result<()> {
        if self.has(model) {
            return Ok(());
        }
        let about = |error: Error| {
            error.context(format_args!(
                "cannot download the model {} from {}",
                model.name,
                self.server()
            ))
        };
        let (Some(folder), Some(download)) = (&self.folder, &model.download) else {
            return Err(about(Error::new(
                "this computer names no folder to keep it in",
            )));
        };
        let url = format!("{}/{}", self.server, model.file);
        let bytes = (web.file(&url, download.bytes, on_progress)).map_err(about)?;
        if bytes.len() as u64 != download.bytes || !is_genuine(&bytes[..], &download.sha256) {
            return Err(about(Error::new(
                "what arrived is not the file that was published",
            )));
        }
        let cannot = |error: std::io::Error| {
            about(Error::new(format!(
                "cannot write in {}: {error}",
                folder.display()
            )))
        };
        std::fs::create_dir_all(folder).map_err(cannot)?;
        // Whole under another name first, so that half a model never has the name of one.
        let mut file = tempfile::NamedTempFile::new_in(folder).map_err(cannot)?;
        file.write_all(&bytes).map_err(cannot)?;
        file.as_file().sync_all().map_err(cannot)?;
        file.persist(folder.join(&model.file))
            .map_err(|error| cannot(error.error))?;
        Ok(())
    }

    /// Downloads what is missing of the models that a conversion needs when the user agreed to it. Otherwise it is an error that
    /// says what `agreeing`, such as an option of a command, would do.
    pub fn complete(
        &self,
        (from, to): (HeightsFrom, HeightsFrom),
        agreed: bool,
        agreeing: &str,
        on_progress: OnProgress,
    ) -> Result<()> {
        for model in [from, to].iter().filter_map(|it| it.missing(self)) {
            if !agreed {
                return Err(Error::new(format!(
                    "the model {} is not on this computer yet. {agreeing} gets it from {} ({:.1} MB) and keeps it",
                    model.name,
                    self.server(),
                    model.bytes() as f64 / 1e6
                )));
            }
            self.download(model, &Web::new(None), on_progress)?;
        }
        Ok(())
    }

    fn path(&self, model: &HeightModel) -> Option<PathBuf> {
        Some(self.folder.as_ref()?.join(&model.file))
    }

    /// Whether the model can be used without a download.
    pub fn has(&self, model: &HeightModel) -> bool {
        model.is_inside() || self.whole(model).is_ok()
    }

    /// The file of a model, once it is known to be the one that was published.
    fn whole(&self, model: &HeightModel) -> Result<PathBuf> {
        let missing = || {
            Error::new(format!(
                "the model {} for {} is not on this computer yet: download it first",
                model.name, model.area
            ))
        };
        let path = self.path(model).ok_or_else(missing)?;
        let download = model.download.as_ref().ok_or_else(missing)?;
        let is_whole = std::fs::metadata(&path).is_ok_and(|it| it.len() == download.bytes)
            && std::fs::File::open(&path).is_ok_and(|file| is_genuine(file, &download.sha256));
        is_whole.then_some(path).ok_or_else(missing)
    }
}

fn is_genuine(mut file: impl Read, sha256: &str) -> bool {
    let mut digest = Sha256::new();
    let mut part = vec![0; 1 << 16];
    loop {
        match file.read(&mut part) {
            Ok(0) => break,
            Ok(read) => digest.update(&part[..read]),
            Err(_) => return false,
        }
    }
    let digest: String = (digest.finalize().iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    digest == sha256
}

/// What heights are counted from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeightsFrom {
    Ellipsoid,
    /// The sea, as this model has it.
    Model(&'static HeightModel),
}

impl HeightsFrom {
    /// What a file names, at a place given in degrees. An error says why what it names is of no use here. `None` when it
    /// names nothing.
    pub fn named(crs: &Crs, (longitude, latitude): (f64, f64)) -> Option<Result<HeightsFrom>> {
        let name = crs.heights()?;
        let Some(datum) = crs.vertical_datum() else {
            return Some(Ok(HeightsFrom::Ellipsoid));
        };
        let found =
            HeightModel::at(longitude, latitude).find(|it| it.datum().as_ref() == Some(&datum));
        Some(found.map(HeightsFrom::Model).ok_or_else(|| {
            Error::new(format!(
                "no model is known that leads to its heights, {name}, at this place"
            ))
        }))
    }

    /// What someone names for heights at a place given in degrees: `ellipsoid`, a model such as `EGM2008`, or the EPSG code of
    /// heights such as `5703`, for the best model that leads to them there.
    pub fn asked(name: &str, (longitude, latitude): (f64, f64)) -> Result<HeightsFrom> {
        let name = name.trim();
        if name.eq_ignore_ascii_case("ellipsoid") {
            return Ok(HeightsFrom::Ellipsoid);
        }
        let there = || HeightModel::at(longitude, latitude);
        if let Some(model) = there().find(|it| it.name.eq_ignore_ascii_case(name)) {
            return Ok(HeightsFrom::Model(model));
        }
        let choices = || {
            let names: Vec<&str> = there().map(|it| it.name.as_str()).collect();
            format!(
                "for this place there are {} and ellipsoid",
                names.join(", ")
            )
        };
        let code = match name.split_once(':') {
            Some((register, code)) if register.eq_ignore_ascii_case("EPSG") => code,
            _ => name,
        };
        if let Ok(code) = code.parse() {
            let heights = Crs::from_epsg(code)?;
            let datum = heights.vertical_datum().ok_or_else(|| {
                Error::new(format!(
                    "EPSG:{code}, {}, is no system of heights",
                    heights.name
                ))
            })?;
            return there()
                .find(|it| it.datum().as_ref() == Some(&datum))
                .map(HeightsFrom::Model)
                .ok_or_else(|| {
                    Error::new(format!(
                        "no model is known that leads to {} here: {}",
                        heights.name,
                        choices()
                    ))
                });
        }
        let elsewhere = MODELS
            .iter()
            .filter(|it| it.name.eq_ignore_ascii_case(name));
        let areas: Vec<&str> = elsewhere.map(|it| it.area.as_str()).collect();
        Err(Error::new(match areas.is_empty() {
            true => format!(
                "\"{}\" is no model of heights: {}",
                printable(name),
                choices()
            ),
            false => format!(
                "the model {name} is for {}, and these heights lie elsewhere: {}",
                areas.join(" and "),
                choices()
            ),
        }))
    }

    /// What the heights of a file count from, and what they are to count from, as [`HeightsFrom::asked`] takes them. Without
    /// `from`, what the file names.
    pub fn way(
        crs: Option<&Crs>,
        place: Option<(f64, f64)>,
        from: Option<&str>,
        to: &str,
    ) -> Result<(HeightsFrom, HeightsFrom)> {
        let crs = crs.ok_or_else(no_crs)?;
        let place = place.ok_or_else(|| Error::new("it does not say where it lies"))?;
        let from = match from {
            Some(from) => HeightsFrom::asked(from, place)?,
            None => HeightsFrom::named(crs, place).ok_or_else(|| {
                Error::new(
                    "it does not say what its heights count from: say so, such as ellipsoid for heights straight from a receiver",
                )
            })??,
        };
        Ok((from, HeightsFrom::asked(to, place)?))
    }

    /// As projects write it: `ellipsoid`, or the file of a model, such as `EGM2008`. A file that leads to several heights is
    /// followed by the EPSG code of those meant, as in `us_noaa_g2018p0.tif:6641`.
    pub fn word(self) -> String {
        match self {
            HeightsFrom::Ellipsoid => "ellipsoid".to_owned(),
            HeightsFrom::Model(model) => {
                let same = HeightModel::all().iter().filter(|it| it.file == model.file);
                match same.count() {
                    1 => model.file.clone(),
                    _ => format!("{}:{}", model.file, model.to),
                }
            }
        }
    }

    /// What [`HeightsFrom::word`] stands for.
    pub fn of_word(word: &str) -> Option<HeightsFrom> {
        if word == "ellipsoid" {
            return Some(HeightsFrom::Ellipsoid);
        }
        let all = HeightModel::all().iter().map(HeightsFrom::Model);
        all.into_iter().find(|it| it.word() == word)
    }

    /// The model it needs that is not on this computer yet.
    pub fn missing(self, models: &ModelFolder) -> Option<&'static HeightModel> {
        match self {
            HeightsFrom::Model(model) if !models.has(model) => Some(model),
            _ => None,
        }
    }
}

impl fmt::Display for HeightsFrom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HeightsFrom::Ellipsoid => f.write_str("above the ellipsoid"),
            HeightsFrom::Model(model) => write!(f, "{} ({})", model.heights(), model.name),
        }
    }
}

/// Two files whose heights count from different things, so that they cannot be compared as they are.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightMismatch {
    /// What the heights of the one and of the other are called.
    pub names: (String, String),
    /// From the heights of the one to those of the other, or why these cannot be converted.
    pub way: std::result::Result<(HeightsFrom, HeightsFrom), String>,
}

impl HeightMismatch {
    /// `None` when they count from the same, and when one of them does not say. `place` is where they lie, in degrees.
    pub fn between(one: &Crs, other: &Crs, place: Option<(f64, f64)>) -> Option<HeightMismatch> {
        let names = (one.heights()?, other.heights()?);
        if one.vertical_datum() == other.vertical_datum() {
            return None;
        }
        let way = (|| {
            let place = place.ok_or_else(|| Error::new("nobody can tell where they lie"))?;
            let from = |crs| HeightsFrom::named(crs, place).expect("it names its heights");
            Ok::<_, Error>((from(one)?, from(other)?))
        })();
        Some(HeightMismatch {
            names,
            way: way.map_err(|error| error.to_string()),
        })
    }

    /// The models that the conversion needs and that are not on this computer yet.
    pub fn missing(&self, models: &ModelFolder) -> Vec<&'static HeightModel> {
        let way = self
            .way
            .as_ref()
            .map_or(vec![], |&(from, to)| vec![from, to]);
        way.into_iter()
            .filter_map(|it| it.missing(models))
            .collect()
    }

    /// In plain words, for what the two are called.
    pub fn text(&self, one: &str, other: &str) -> String {
        format!(
            "The heights do not count from the same: those of {one} are named {}, and those of {other} {}. Differences between \
             them hold that of the two height systems too.",
            self.names.0, self.names.1
        )
    }
}

/// What is said of a file or layer that names no coordinate system.
pub(crate) fn no_crs() -> Error {
    Error::new("it names no coordinate system, so nobody can tell where it is: give it one first")
}

/// How far the sea lies above the ellipsoid of WGS 84 by the world's model EGM2008, at a longitude and latitude, in metres: what
/// a height above the sea becomes, less what it was, as a height above the ellipsoid. `None` when it cannot be found.
pub fn geoid_height(longitude: f64, latitude: f64) -> Option<f64> {
    let height = Grid::packed(EGM2008).ok()?.height(longitude, latitude);
    height.ok().filter(|it| it.is_finite())
}

/// How much is added to heights at a place to count them from something else.
pub(crate) struct HeightChange {
    from: Option<Zero>,
    to: Option<Zero>,
}

/// The surface that heights count from, seen from the ellipsoid of the raster's system.
struct Zero {
    grid: Grid,
    way: ToEllipsoid,
}

/// A place in the system of a model, and how far the ellipsoid of the raster's system lies above that of the model there.
type Placed = (f64, f64, f64);

impl HeightChange {
    pub(crate) fn new(
        crs: &Crs,
        from: HeightsFrom,
        to: HeightsFrom,
        models: &ModelFolder,
    ) -> Result<HeightChange> {
        if from == to {
            return Err(Error::new(format!("the heights are {to} already")));
        }
        let zero = |it: HeightsFrom| match it {
            HeightsFrom::Ellipsoid => Ok(None),
            HeightsFrom::Model(model) => Ok::<_, Error>(Some(Zero {
                grid: model.grid(models)?,
                way: ToEllipsoid::new(crs, model.from)?,
            })),
        };
        Ok(HeightChange {
            from: zero(from)?,
            to: zero(to)?,
        })
    }

    /// In metres, for places in the raster's system. NaN where a model has nothing.
    pub(crate) fn at(&mut self, places: &[(f64, f64)]) -> Result<Vec<f64>> {
        let mut change = vec![0.0; places.len()];
        for (zero, sign) in [(&mut self.from, 1.0), (&mut self.to, -1.0)] {
            if let Some(zero) = zero {
                for (change, placed) in change.iter_mut().zip(zero.way.convert(places)) {
                    *change += sign * zero.height(placed)?;
                }
            }
        }
        Ok(change)
    }

    /// The same for each pixel of a part of a raster, whose places are worked out for some and lie evenly between those.
    fn of_pixels(&mut self, transform: [f64; 6], part: Window) -> Result<Vec<f64>> {
        let marks = |length: usize| -> Vec<usize> {
            let mut marks: Vec<usize> = (0..length - 1).step_by(STEP).collect();
            marks.push(length - 1);
            // A single row or column is its own neighbour.
            marks.insert(0, 0);
            marks.dedup();
            if marks.len() == 1 {
                marks.push(0);
            }
            marks
        };
        let (columns, rows) = (marks(part.width), marks(part.height));
        let [x, a, b, y, d, e] = transform;
        let places: Vec<(f64, f64)> = rows
            .iter()
            .flat_map(|row| columns.iter().map(move |column| (column, row)))
            .map(|(&column, &row)| {
                let (column, row) = ((part.x + column) as f64 + 0.5, (part.y + row) as f64 + 0.5);
                (x + column * a + row * b, y + column * d + row * e)
            })
            .collect();
        let mut change = vec![0.0; part.width * part.height];
        for (zero, sign) in [(&mut self.from, 1.0), (&mut self.to, -1.0)] {
            let Some(zero) = zero else { continue };
            let placed = zero.way.convert(&places);
            for (line, down) in rows.windows(2).enumerate() {
                for (mark, right) in columns.windows(2).enumerate() {
                    let corner = |across: usize, lower: usize| {
                        placed[(line + lower) * columns.len() + mark + across]
                    };
                    // Across the date line, longitudes go on past 180 degrees rather than start again. Each cell for itself:
                    // around a pole they never do so for all of them.
                    let first = corner(0, 0).0;
                    let near = |mut it: Placed| {
                        it.0 -= ((it.0 - first) / 360.0).round() * 360.0;
                        it
                    };
                    let corners =
                        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|it| near(corner(it.0, it.1)));
                    let at = |column: usize, row: usize| {
                        let across = share(right[0], right[1], column);
                        let upper = between(corners[0], corners[1], across);
                        let lower = between(corners[2], corners[3], across);
                        between(upper, lower, share(down[0], down[1], row))
                    };
                    // The first row and column of the next cell are those that this one ends with.
                    let whole = |ends: &[usize], is_last: bool| match is_last {
                        true => ends[0]..ends[1] + 1,
                        false => ends[0]..ends[1],
                    };
                    let (across, lines) = (
                        whole(right, mark + 2 == columns.len()),
                        whole(down, line + 2 == rows.len()),
                    );
                    let place = |column: usize, row: usize| {
                        let (column, row) =
                            ((part.x + column) as f64 + 0.5, (part.y + row) as f64 + 0.5);
                        (x + column * a + row * b, y + column * d + row * e)
                    };
                    let longitudes = corners.map(|it| it.0);
                    let spread = longitudes.iter().fold(f64::MIN, |most, &it| most.max(it))
                        - longitudes.iter().fold(f64::MAX, |least, &it| least.min(it));
                    let is_even = spread < EVEN || {
                        let (column, row) =
                            (right[0].midpoint(right[1]), down[0].midpoint(down[1]));
                        let middle = near(zero.way.convert(&[place(column, row)])[0]);
                        let found = at(column, row);
                        (middle.0 - found.0).abs().max((middle.1 - found.1).abs()) < 1e-3
                    };
                    for row in lines {
                        let exact = (!is_even).then(|| {
                            let places: Vec<_> = across.clone().map(|it| place(it, row)).collect();
                            zero.way.convert(&places)
                        });
                        for column in across.clone() {
                            let placed = match &exact {
                                Some(exact) => exact[column - across.start],
                                None => at(column, row),
                            };
                            change[row * part.width + column] += sign * zero.height(placed)?;
                        }
                    }
                }
            }
        }
        Ok(change)
    }
}

/// Corners of a cell of pixels whose longitudes are less far apart than this, in degrees, have the places between them lie
/// evenly. Others are looked at more closely, as near a pole.
const EVEN: f64 = 1.0;

fn share(from: usize, to: usize, at: usize) -> f64 {
    match to - from {
        0 => 0.0,
        length => (at - from) as f64 / length as f64,
    }
}

fn between(one: Placed, other: Placed, share: f64) -> Placed {
    let mix = |one: f64, other: f64| one + (other - one) * share;
    (
        mix(one.0, other.0),
        mix(one.1, other.1),
        mix(one.2, other.2),
    )
}

impl Zero {
    /// How far it lies above the ellipsoid of the raster's system.
    fn height(&mut self, (longitude, latitude, apart): Placed) -> Result<f64> {
        Ok(self.grid.height(longitude, latitude)? - apart)
    }
}

/// What [`Raster::convert_heights`] is to do.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertHeights {
    /// The band of heights, counted from 1.
    pub band: usize,
    pub from: HeightsFrom,
    pub to: HeightsFrom,
    /// `compression`, `layout`, `overwrite`, `made_from` and `record` are as for converting; the rest is not used.
    pub options: ConvertOptions,
}

/// What [`Raster::convert_heights`] or [`crate::Features::convert_heights`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertedHeights {
    /// The least, the mean and the most that was added to a height, in the unit of the heights.
    pub added: (f64, f64, f64),
    /// `None` when nothing says it.
    pub unit: Option<String>,
    /// Pixels, corners or features with a height that have none now, since a model has nothing there.
    pub outside: u64,
    /// What to know about the result.
    pub notes: Vec<String>,
}

/// What was added to heights so far.
pub(crate) struct AddedHeights {
    least: f64,
    most: f64,
    sum: f64,
    count: u64,
    outside: u64,
}

impl Default for AddedHeights {
    fn default() -> Self {
        AddedHeights {
            least: f64::INFINITY,
            most: f64::NEG_INFINITY,
            sum: 0.0,
            count: 0,
            outside: 0,
        }
    }
}

impl AddedHeights {
    /// The height with the change added, which is not a number where there is no height or no change.
    pub(crate) fn to(&mut self, height: f64, change: f64) -> f64 {
        if height.is_finite() {
            if change.is_nan() {
                self.outside += 1;
            } else {
                self.least = self.least.min(change);
                self.most = self.most.max(change);
                self.sum += change;
                self.count += 1;
            }
        }
        height + change
    }

    /// An error when no height was changed.
    pub(crate) fn finish(self, notes: Vec<String>) -> Result<ConvertedHeights> {
        if self.count == 0 {
            return Err(Error::new(match self.outside {
                0 => "nothing in it has a height",
                _ => "the model has no heights for this place",
            }));
        }
        Ok(ConvertedHeights {
            added: (self.least, self.sum / self.count as f64, self.most),
            unit: None,
            outside: self.outside,
            notes,
        })
    }
}

/// What to know about heights that were taken from one zero to another in this system.
pub(crate) fn notes(crs: &Crs, from: HeightsFrom, to: HeightsFrom) -> Vec<String> {
    let mut notes = Vec::new();
    let counted = match from {
        HeightsFrom::Ellipsoid => None,
        HeightsFrom::Model(model) => model.datum(),
    };
    if let Some(named) = crs.heights().filter(|_| crs.vertical_datum() != counted) {
        notes.push(format!(
            "the file says that its heights are {named}, and they were taken for {from}"
        ));
    }
    notes.extend(note_on_systems(crs, from, to));
    notes
}

fn note_on_systems(crs: &Crs, from: HeightsFrom, to: HeightsFrom) -> Option<String> {
    let model = match (from, to) {
        (HeightsFrom::Ellipsoid, HeightsFrom::Model(model))
        | (HeightsFrom::Model(model), HeightsFrom::Ellipsoid) => model,
        _ => return None,
    };
    let of_model = Crs::from_epsg(model.from).ok()?;
    match (crs.datum(), of_model.datum()) {
        (Some(own), Some(other)) if own != other => Some(format!(
            "{} counts from the ellipsoid of {}, and the file is in {}. Heights above the ellipsoid are right only if the survey \
             was tied to {0}'s system or one close to it: some lie more than a metre apart",
            model.name, of_model.name, crs.name
        )),
        _ => None,
    }
}

impl Raster {
    /// The place in the middle, as longitude and latitude in degrees, to look for models with. `None` when the file does not
    /// say where it is.
    pub fn middle_in_degrees(&self) -> Option<(f64, f64)> {
        let info = self.info();
        let [x, a, b, y, d, e] = self.transform()?;
        let (column, row) = (info.width as f64 / 2.0, info.height as f64 / 2.0);
        let middle = (x + column * a + row * b, y + column * d + row * e);
        let degrees = Crs::from_epsg(4326).ok()?;
        crate::convert_points(info.crs.as_ref()?, &degrees, &[middle])
            .ok()?
            .pop()?
    }

    /// What its heights counted from before and what they were converted to, in words, by the record of how it was made. A copy
    /// that was lined up after that still has them.
    pub(crate) fn converted_heights(&self) -> Option<(String, String)> {
        let mut step = MadeBy::of(self.dataset())?;
        while step.tool == "lineup" {
            step = *step.read.into_iter().next()?.made_by?;
        }
        if step.tool != "heights" {
            return None;
        }
        let setting = |name: &str| {
            let found = step.settings.iter().find(|it| it.name == name)?;
            Some(found.value.clone())
        };
        Some((setting("From")?, setting("To")?))
    }

    /// A raster of one band with the heights of this one counted from something else. The pixels stay where they are, and the
    /// heights in the unit they are in. The file names what they count from, where its system can.
    pub fn convert_heights(
        &self,
        how: &ConvertHeights,
        models: &ModelFolder,
        result: &Path,
        on_progress: OnProgress,
    ) -> Result<ConvertedHeights> {
        let info = self.info();
        let about = self.number_band(how.band)?;
        let metres = metres_of(about.height_unit())?;
        let crs = info.crs.as_ref().ok_or_else(no_crs)?;
        let transform =
            (self.transform()).ok_or_else(|| Error::new("it does not say where its pixels lie"))?;
        let mut change = HeightChange::new(crs, how.from, how.to, models)?;
        let mut notes = notes(crs, how.from, how.to);
        let named = match how.to {
            HeightsFrom::Ellipsoid => crs.above_ellipsoid(),
            HeightsFrom::Model(model) => crs.with_heights(model.to, metres).map(Some),
        }?;
        if named.is_none() {
            notes.push(crs.names_no_ellipsoid());
        }

        let options = &how.options.for_file(result)?;
        let mut sources: Vec<&Path> = vec![info.path.as_path()];
        sources.extend(options.made_from.iter().map(PathBuf::as_path));
        let numbers = match Numbers::named(&about.data_type) {
            Some(Numbers::Float64) => Numbers::Float64,
            _ => Numbers::Float32,
        };
        let unit = about.height_unit().map(str::to_owned);
        let mut new = NewRaster::create(
            result,
            Blank {
                width: info.width,
                height: info.height,
                numbers,
                position: Some(transform),
                about: Description {
                    crs: Some(match named {
                        Some(named) => named,
                        None => crs.without_heights()?,
                    }),
                    nodata: Some(f64::NAN),
                    bands: vec![BandDescription {
                        name: about.name.clone().unwrap_or_default(),
                        unit: unit.clone().unwrap_or_default(),
                        ..BandDescription::default()
                    }],
                    metadata: Vec::new(),
                },
                has_opacity: false,
                compression: options.compression,
                layout: options.layout,
                xyz: options.xyz,
                overwrite: options.overwrite,
            },
            &sources,
        )?;
        if options.record {
            let recording = (Recording::new("heights").reading(self))
                .with("Band", how.band.to_string())
                .with("From", how.from.to_string())
                .with("To", how.to.to_string());
            new.record(recording.with_all(options.settings()));
        }

        let (times, plus) = about.conversion;
        let mut added = AddedHeights::default();
        self.each_part(
            how.band,
            &mut |done| on_progress(done * 0.85),
            &mut |part, values| {
                let changes = change.of_pixels(transform, part)?;
                let mut pixels = vec![0; values.len() * numbers.bytes()];
                let stored = pixels.chunks_exact_mut(numbers.bytes());
                for ((&value, change), stored) in values.iter().zip(changes).zip(stored) {
                    numbers.store(added.to(value * times + plus, change / metres), stored);
                }
                new.write(1, part, &pixels)
            },
        )?;
        let converted = added.finish(notes)?;
        new.finish(&mut |done| on_progress(0.85 + done * 0.15))?;
        Ok(ConvertedHeights { unit, ..converted })
    }
}

#[cfg(test)]
mod tests;
