use std::error::Error;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use clap::error::ErrorKind;
use clap::{Args, CommandFactory as _, ValueEnum};
use geotiffy_core::{
    Area, Compression, ConvertOptions, Crs, Cut, FillGaps, Fit, Joining, Layout, Like, Numbers,
    Outlines, Outlook, Range, Raster, RasterFormat, Resampling, Separator, Shape, TilesMade,
    Tiling, XyzText, convert, convert_split, join, join_split, preview, preview_joined,
};

use crate::output::note;
use crate::progress::Progress;
use crate::shapes::{self, ForFeatures};
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    /// The file to convert. It is only read
    source: PathBuf,
    /// The file to write, of the kind that its ending says: a GeoTIFF (.tif), PNG, JPEG (.jpg), WebP, ERDAS Imagine (.img), ASCII grid
    /// (.asc), GeoPackage (.gpkg) or XYZ text (.xyz); or for a file of points, lines or polygons, in .gpkg, .geojson or .shp
    result: PathBuf,
    /// The raster or the layer to take of a GeoPackage, KML or KMZ that holds several, by its name
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    #[command(flatten)]
    bands: Bands,
    #[command(flatten)]
    splitting: Splitting,
    #[command(flatten)]
    changes: Changes,
    #[command(flatten)]
    features: ForFeatures,
}

/// `merge`, which also takes files of points, lines or polygons.
#[derive(Args)]
pub struct Merging {
    #[command(flatten)]
    joined: Joined,
    #[command(flatten)]
    features: ForFeatures,
}

/// Several files that become one.
#[derive(Args)]
pub struct Joined {
    /// The files, two or more. They are only read
    #[arg(required = true, num_args = 2..)]
    sources: Vec<PathBuf>,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes; for merged files of points, lines or polygons, in .gpkg, .geojson or .shp
    result: PathBuf,
    #[command(flatten)]
    bands: Bands,
    #[command(flatten)]
    splitting: Splitting,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Args)]
pub struct Filled {
    /// The file with gaps. It is only read
    source: PathBuf,
    /// The file to write, ending in .tif or .tiff, or as another kind of file that convert writes
    result: PathBuf,
    /// How far data may lie from a gap, in pixels of the result
    #[arg(long, value_name = "PIXELS", default_value_t = geotiffy_core::USUAL_REACH)]
    distance: usize,
    /// Smooth what is filled, and nothing else: each filled pixel gets the mean of those at most this many pixels away, from 1 to
    /// 50, the nearer counting more. It evens out the seams in large gaps
    #[arg(long, value_name = "PIXELS")]
    smooth: Option<usize>,
    #[command(flatten)]
    bands: Bands,
    #[command(flatten)]
    changes: Changes,
}

#[derive(Args)]
struct Bands {
    /// The bands to keep, counted from 1, in their new order
    #[arg(long, value_name = "3,2,1", value_delimiter = ',')]
    bands: Vec<usize>,
}

/// Whether the result is a folder of tiles.
#[derive(Args)]
struct Splitting {
    /// Write a new folder of GeoTIFF tiles instead of one file, each with sides of this many pixels, such as 5000. They are named
    /// by their column and row from the top left, as site_c02_r11.tif, and the folder opens again as one raster. Tiles without
    /// any data are left out
    #[arg(long, value_name = "PIXELS", conflicts_with = "overwrite")]
    split: Option<usize>,
    /// What the names of the tiles begin with. By default the name of the first file
    #[arg(long, value_name = "NAME", requires = "split")]
    tile_name: Option<String>,
}

impl Splitting {
    fn tiling(&self) -> Option<Tiling> {
        refuse_loose(&[(
            self.tile_name.is_some(),
            "--tile-name",
            self.split.is_some(),
            "--split",
        )]);
        self.split.map(|side| Tiling {
            side,
            name: self.tile_name.clone(),
        })
    }
}

fn note_tiles(made: TilesMade, folder: &Path) {
    let count = |count: usize| match count {
        1 => "1 tile".to_owned(),
        count => format!("{count} tiles"),
    };
    let left_out = match made.empty {
        0 => String::new(),
        empty => format!(", and {} without data left out", count(empty)),
    };
    note(format_args!(
        "{} written to {}{left_out}",
        count(made.tiles),
        folder.display()
    ));
}

/// Where the pixels of the result lie.
#[derive(Args)]
pub struct Place {
    /// Keep only this area: west, south, east and north, in the coordinate system of the file
    #[arg(
        long,
        value_name = "W,S,E,N",
        allow_hyphen_values = true,
        conflicts_with = "polygons"
    )]
    area: Option<Numeric<4>>,
    /// The EPSG code of the coordinate system that the area is given in, if it is another than that of the file
    #[arg(
        long,
        value_name = "EPSG",
        value_parser = epsg,
        requires = "area",
        conflicts_with = "polygons"
    )]
    area_crs: Option<u32>,
    /// Keep only what lies inside the polygons of this file: GeoJSON, a Shapefile, a GeoPackage, KML or KMZ
    #[arg(long, value_name = "FILE")]
    polygons: Option<PathBuf>,
    /// The layer of that file whose polygons are used, when it holds several, such as a GeoPackage
    #[arg(long, value_name = "NAME", requires = "polygons")]
    polygons_layer: Option<String>,
    /// The EPSG code of the coordinate system to convert to
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    crs: Option<u32>,
    /// The side of a pixel, in units of the coordinate system of the result
    #[arg(long, value_name = "SIZE")]
    pixel_size: Option<f64>,
    /// How to find new pixels. By default nearest for classes and palettes, average when pixels become much larger, and
    /// bilinear otherwise
    #[arg(long, value_enum)]
    resampling: Option<Resample>,
}

/// What the result is to be, for all commands that make a raster.
#[derive(Args)]
pub struct Changes {
    #[command(flatten)]
    place: Place,
    /// Give the result the pixels of this file: its coordinate system, the size of its pixels and where they lie. Where the
    /// sources do not reach, the result has no data
    #[arg(long, value_name = "FILE", conflicts_with_all = ["crs", "pixel_size"])]
    like: Option<PathBuf>,
    /// The kind of number to store
    #[arg(long, value_enum)]
    numbers: Option<Kind>,
    /// What to do with values that the kind of number cannot hold
    #[arg(long, value_enum, default_value_t = Fitting::Refuse)]
    fit: Fitting,
    /// The values to stretch. By default from the lowest to the highest
    #[arg(long, value_name = "LOW,HIGH", allow_hyphen_values = true)]
    range: Option<Numeric<2>>,
    #[command(flatten)]
    storing: Storing,
}

/// How a new raster is stored.
#[derive(Args)]
pub struct Storing {
    /// How to store the pixels. Only jpeg, webp and lerc change them
    #[arg(long, value_enum, default_value_t = Compress::Deflate)]
    compression: Compress,
    /// For jpeg and webp, and for files that end in .jpg or .webp, from 1 to 100: the lower, the smaller the file and the more
    /// detail is lost. 90 by default, but a .webp file loses nothing unless this is given
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=100))]
    quality: Option<u8>,
    /// For lerc: no value changes by more than this
    #[arg(long, value_name = "CHANGE")]
    tolerance: Option<f64>,
    #[arg(long, value_enum, default_value_t = Arrange::Tiles)]
    layout: Arrange,
    /// For XYZ text: what stands between the numbers. Spaces by default
    #[arg(long, value_enum, value_name = "SEPARATOR")]
    xyz_separator: Option<Between>,
    /// For XYZ text: name the columns in the first line
    #[arg(long)]
    xyz_header: bool,
    /// For XYZ text: write this value for pixels without data, which are left out otherwise
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
    xyz_missing: Option<f64>,
    /// Replace the result if it exists
    #[arg(long)]
    overwrite: bool,
    /// Record in the file how it was made: the tool, its settings, the date and the names of the files read, without their
    /// folders. `info` shows it
    #[arg(long)]
    record: bool,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Compress {
    None,
    Lzw,
    /// Small files that every program reads
    Deflate,
    /// Like deflate but quicker. Older programs cannot read it
    Zstd,
    /// For photographs: much smaller, but loses detail
    Jpeg,
    /// For photographs of three bands: smaller than jpeg, and keeps how opaque pixels are. Older programs cannot read it
    Webp,
    /// The same without losing anything
    WebpLossless,
    /// For heights and other fractions: rounds them, within --tolerance
    Lerc,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Between {
    Space,
    Tab,
    Comma,
    Semicolon,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Arrange {
    /// Squares of pixels: quick to show any part of
    Tiles,
    /// Rows of pixels, for programs that cannot read tiles
    Strips,
    /// A cloud-optimized GeoTIFF: tiles with overviews, for reading over a network
    Cog,
}

#[derive(Clone, Copy, ValueEnum)]
enum Resample {
    /// The nearest pixel alone, which makes up no new values
    Nearest,
    Bilinear,
    Cubic,
    /// The mean of all pixels that the new one covers
    Average,
    /// The most common value of those pixels
    MostCommon,
}

#[derive(Clone, Copy, ValueEnum)]
enum Kind {
    Uint8,
    Uint16,
    Int16,
    Uint32,
    Int32,
    Float32,
    Float64,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Fitting {
    /// Fail, and say how many there are
    Refuse,
    /// Store the nearest value that fits
    CutOff,
    /// Spread the values over all that the kind of number holds. The file says how to get the old ones back
    Stretch,
}

/// Numbers with commas between them.
#[derive(Clone, Copy)]
pub struct Numeric<const COUNT: usize>(pub [f64; COUNT]);

impl<const COUNT: usize> FromStr for Numeric<COUNT> {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let numbers: Result<Vec<f64>, _> =
            text.split(',').map(|part| part.trim().parse()).collect();
        (numbers.ok())
            .and_then(|numbers| numbers.try_into().ok())
            .filter(|numbers: &[f64; COUNT]| numbers.iter().all(|number| number.is_finite()))
            .map(Numeric)
            .ok_or_else(|| format!("it takes {COUNT} numbers with commas between them"))
    }
}

pub fn epsg(text: &str) -> Result<u32, String> {
    let code = text.strip_prefix("EPSG:").unwrap_or(text);
    code.parse()
        .map_err(|_| "a code is a number, such as 25832".to_owned())
}

/// Options that make no sense together. Ends the program as `clap` does.
pub fn wrong(message: &str) -> ! {
    crate::Arguments::command()
        .error(ErrorKind::ArgumentConflict, message)
        .exit()
}

/// Ends the program when an option is given without the one that it belongs to: each with whether it is given, its name, and the
/// same of the other. `clap` lets that pass once an option is given that the other one could not stand beside.
pub fn refuse_loose(options: &[(bool, &str, bool, &str)]) {
    for &(is_given, name, has_other, other) in options {
        if is_given && !has_other {
            wrong(&format!("{name} goes with {other}"));
        }
    }
}

impl Storing {
    /// The first option given that is for rasters alone, by its name. `--overwrite` works for features too.
    pub fn raster_only(&self) -> Option<&'static str> {
        [
            (self.compression != Compress::Deflate, "--compression"),
            (self.quality.is_some(), "--quality"),
            (self.tolerance.is_some(), "--tolerance"),
            (self.layout != Arrange::Tiles, "--layout"),
            (self.xyz_separator.is_some(), "--xyz-separator"),
            (self.xyz_header, "--xyz-header"),
            (self.xyz_missing.is_some(), "--xyz-missing"),
            (self.record, "--record"),
        ]
        .into_iter()
        .find_map(|(given, name)| given.then_some(name))
    }

    /// A file that ends in .jpg or .webp needs no compression to be named.
    fn compression(&self, result: &Path) -> Compression {
        if let (Some(quality), Compress::Deflate) = (self.quality, self.compression) {
            match RasterFormat::of(result) {
                Ok(RasterFormat::Jpeg) => return Compression::Jpeg { quality },
                Ok(RasterFormat::WebP) => {
                    return Compression::Webp {
                        quality: Some(quality),
                    };
                }
                _ => {}
            }
        }
        if self.quality.is_some() && !matches!(self.compression, Compress::Jpeg | Compress::Webp) {
            wrong("--quality is for --compression jpeg and webp");
        }
        if self.tolerance.is_some() && self.compression != Compress::Lerc {
            wrong("--tolerance is for --compression lerc");
        }
        match self.compression {
            Compress::None => Compression::None,
            Compress::Lzw => Compression::Lzw,
            Compress::Deflate => Compression::Deflate,
            Compress::Zstd => Compression::Zstd,
            Compress::Jpeg => Compression::Jpeg {
                quality: self.quality.unwrap_or(90),
            },
            Compress::Webp => Compression::Webp {
                quality: Some(self.quality.unwrap_or(90)),
            },
            Compress::WebpLossless => Compression::Webp { quality: None },
            Compress::Lerc => match self.tolerance {
                Some(tolerance) => Compression::Rounded { tolerance },
                None => wrong("--compression lerc needs --tolerance: how much a value may change"),
            },
        }
    }

    pub fn overwrite(&self) -> bool {
        self.overwrite
    }

    pub fn options(&self, result: &Path) -> ConvertOptions {
        ConvertOptions {
            compression: self.compression(result),
            layout: match self.layout {
                Arrange::Tiles => Layout::Tiles,
                Arrange::Strips => Layout::Strips,
                Arrange::Cog => Layout::CloudOptimized,
            },
            xyz: XyzText {
                separator: match self.xyz_separator {
                    None | Some(Between::Space) => Separator::Spaces,
                    Some(Between::Tab) => Separator::Tab,
                    Some(Between::Comma) => Separator::Comma,
                    Some(Between::Semicolon) => Separator::Semicolon,
                },
                has_header: self.xyz_header,
                missing: self.xyz_missing,
            },
            overwrite: self.overwrite,
            record: self.record,
            ..Default::default()
        }
    }
}

impl Place {
    /// The first option given that is for rasters alone, by its name, but for `--crs` when it is let through.
    pub fn raster_only(&self, crs_too: bool) -> Option<&'static str> {
        [
            (self.area.is_some(), "--area"),
            (self.area_crs.is_some(), "--area-crs"),
            (self.polygons.is_some(), "--polygons"),
            (self.polygons_layer.is_some(), "--polygons-layer"),
            (crs_too && self.crs.is_some(), "--crs"),
            (self.pixel_size.is_some(), "--pixel-size"),
            (self.resampling.is_some(), "--resampling"),
        ]
        .into_iter()
        .find_map(|(given, name)| given.then_some(name))
    }
}

impl Changes {
    /// The first option given that is for rasters alone, by its name. `--crs` and `--overwrite` work for features too.
    fn raster_only(&self) -> Option<&'static str> {
        let of_pixels = || {
            [
                (self.like.is_some(), "--like"),
                (self.numbers.is_some(), "--numbers"),
                (self.fit != Fitting::Refuse, "--fit"),
                (self.range.is_some(), "--range"),
            ]
            .into_iter()
            .find_map(|(given, name)| given.then_some(name))
        };
        (self.place.raster_only(false))
            .or_else(of_pixels)
            .or_else(|| self.storing.raster_only())
    }

    /// Refuses the options for rasters alone, for a file of features.
    fn refuse_for_features(
        &self,
        bands: &Bands,
        splitting: &Splitting,
        file: &Path,
    ) -> Result<(), Box<dyn Error>> {
        let given = match (bands.bands.is_empty(), splitting.split) {
            (false, _) => Some("--bands"),
            (true, Some(_)) => Some("--split"),
            (true, None) => self.raster_only(),
        };
        match given {
            Some(option) => Err(format!(
                "{option} is for rasters, and {} holds points, lines or polygons",
                file.display()
            )
            .into()),
            None => Ok(()),
        }
    }

    fn fit(&self) -> Fit {
        if self.range.is_some() && self.fit != Fitting::Stretch {
            wrong("--range is for --fit stretch");
        }
        match self.fit {
            Fitting::Refuse => Fit::Refuse,
            Fitting::CutOff => Fit::CutOff,
            Fitting::Stretch => Fit::Stretch(self.range.map(|Numeric([low, high])| {
                Range::new(low, high)
                    .unwrap_or_else(|| wrong("the first number of --range is the lower one"))
            })),
        }
    }

    pub fn options(&self, result: &Path) -> Result<ConvertOptions, Box<dyn Error>> {
        let (stored, fit) = (self.storing.options(result), self.fit());
        Ok(ConvertOptions {
            numbers: self.numbers.map(|numbers| match numbers {
                Kind::Uint8 => Numbers::UInt8,
                Kind::Uint16 => Numbers::UInt16,
                Kind::Int16 => Numbers::Int16,
                Kind::Uint32 => Numbers::UInt32,
                Kind::Int32 => Numbers::Int32,
                Kind::Float32 => Numbers::Float32,
                Kind::Float64 => Numbers::Float64,
            }),
            fit,
            compression: stored.compression,
            layout: stored.layout,
            xyz: stored.xyz,
            overwrite: stored.overwrite,
            record: stored.record,
            like: self.like.as_deref().map(like).transpose()?,
            made_from: (self.place.polygons.iter().chain(&self.like).cloned()).collect(),
            ..self.place.options()?
        })
    }
}

/// The pixels of a file, for a result that is to have them.
pub fn like(file: &Path) -> Result<Like, String> {
    sources::open(file)
        .and_then(|raster| Like::of(&raster))
        .map_err(|error| format!("{}: {error}", file.display()))
}

/// The polygons of a file, or of one of its layers, named from a column. Says how many features without polygons are left out.
pub fn polygons(
    file: &Path,
    layer: Option<&str>,
    names: Option<&str>,
) -> geotiffy_core::Result<Outlines> {
    let outlines = Outlines::load(file, layer, names)?;
    match outlines.left_out {
        0 => {}
        1 => note("1 feature without polygons is left out"),
        count => note(format_args!(
            "{count} features without polygons are left out"
        )),
    }
    Ok(outlines)
}

impl Place {
    fn cut(&self) -> geotiffy_core::Result<Option<Cut>> {
        if let Some(file) = &self.polygons {
            let outlines = polygons(file, self.polygons_layer.as_deref(), None)?;
            return Ok(Some(Cut::from(outlines)));
        }
        let Some(Numeric([west, south, east, north])) = self.area else {
            return Ok(None);
        };
        Ok(Some(Cut {
            shape: Shape::Area(Area {
                west,
                south,
                east,
                north,
            }),
            crs: self.area_crs.map(Crs::from_epsg).transpose()?,
        }))
    }

    /// Nothing in them is about how the result is stored.
    pub fn options(&self) -> Result<ConvertOptions, Box<dyn Error>> {
        Ok(ConvertOptions {
            cut: self.cut()?,
            crs: self.crs.map(Crs::from_epsg).transpose()?,
            made_from: self.polygons.iter().cloned().collect(),
            pixel_size: self.pixel_size,
            resampling: self.resampling.map(|resampling| match resampling {
                Resample::Nearest => Resampling::Nearest,
                Resample::Bilinear => Resampling::Bilinear,
                Resample::Cubic => Resampling::Cubic,
                Resample::Average => Resampling::Average,
                Resample::MostCommon => Resampling::MostCommon,
            }),
            ..Default::default()
        })
    }
}

/// Refuses the options for features alone, for a raster.
pub fn refuse_features_options(features: &ForFeatures, file: &Path) -> Result<(), Box<dyn Error>> {
    match features.are_given() {
        true => Err(format!(
            "--where, --as-layer, --columns, --separator, --decimal and --json are for files of points, lines or polygons, and {} is a raster",
            file.display()
        )
        .into()),
        false => Ok(()),
    }
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let (source, layer) = (&arguments.source, arguments.layer.as_deref());
    if shapes::holds_features(source, layer)? {
        let changes = &arguments.changes;
        changes.refuse_for_features(&arguments.bands, &arguments.splitting, source)?;
        let crs = changes.place.crs.map(Crs::from_epsg).transpose()?;
        let overwrite = changes.storing.overwrite;
        let result = &arguments.result;
        return shapes::convert(source, result, layer, crs, overwrite, &arguments.features);
    }
    refuse_features_options(&arguments.features, source)?;
    let options = ConvertOptions {
        bands: arguments.bands.bands.clone(),
        ..arguments.changes.options(&arguments.result)?
    };
    let source = sources::open_layer(&arguments.source, arguments.layer.as_deref())?;
    let Some(tiling) = arguments.splitting.tiling() else {
        return make(source, &arguments.result, &options, "Converting");
    };
    let folder = &arguments.result;
    let mut progress = Progress::new("Writing tiles");
    let made = convert_split(&source, folder, &tiling, &options, &mut |done| {
        progress.update(done)
    })?;
    drop(progress);
    if options.crs.is_some() || options.like.is_some() {
        warn_about(preview(&source, &options));
    }
    note_tiles(made, folder);
    Ok(())
}

pub fn fill(arguments: &Filled) -> Result<(), Box<dyn Error>> {
    let options = ConvertOptions {
        fill_gaps: Some(FillGaps {
            distance: arguments.distance,
            smoothing: arguments.smooth,
        }),
        bands: arguments.bands.bands.clone(),
        ..arguments.changes.options(&arguments.result)?
    };
    let source = sources::open(&arguments.source)?;
    make(source, &arguments.result, &options, "Filling")
}

fn make(
    source: Raster,
    result: &Path,
    options: &ConvertOptions,
    doing: &'static str,
) -> Result<(), Box<dyn Error>> {
    let mut progress = Progress::new(doing);
    convert(&source, result, options, &mut |done| progress.update(done))?;
    drop(progress);
    if options.crs.is_some() || options.like.is_some() {
        warn_about(preview(&source, options));
    }
    Ok(())
}

/// Files of features become one layer, and rasters one raster.
pub fn merge(arguments: &Merging) -> Result<(), Box<dyn Error>> {
    let joined = &arguments.joined;
    let mut holds = Vec::with_capacity(joined.sources.len());
    for source in &joined.sources {
        holds.push(shapes::holds_features(source, None)?);
    }
    if holds.iter().all(|&holds| holds) {
        let changes = &joined.changes;
        let first = &joined.sources[0];
        changes.refuse_for_features(&joined.bands, &joined.splitting, first)?;
        if changes.place.crs.is_some() {
            return Err(
                "--crs is for rasters: features are merged into the coordinate system of the first file, which convert can change"
                    .into(),
            );
        }
        let overwrite = changes.storing.overwrite;
        return shapes::merge(
            &joined.sources,
            &joined.result,
            overwrite,
            &arguments.features,
        );
    }
    if let Some(at) = holds.iter().position(|&holds| holds) {
        return Err(format!(
            "{} holds points, lines or polygons, and the others are rasters: merge rasters or files of features, not both",
            joined.sources[at].display()
        )
        .into());
    }
    refuse_features_options(&arguments.features, &joined.sources[0])?;
    join_files(joined, Joining::OnTop)
}

pub fn join_files(arguments: &Joined, joining: Joining) -> Result<(), Box<dyn Error>> {
    let options = ConvertOptions {
        bands: arguments.bands.bands.clone(),
        ..arguments.changes.options(&arguments.result)?
    };
    let sources = (arguments.sources.iter())
        .map(sources::open)
        .collect::<geotiffy_core::Result<Vec<_>>>()?;
    let mut progress = Progress::new(match joining {
        Joining::OnTop => "Merging",
        Joining::AsBands => "Stacking",
    });
    let result = &arguments.result;
    let on_progress = &mut |done| progress.update(done);
    let made = match arguments.splitting.tiling() {
        None => join(&sources, joining, result, &options, on_progress).map(|()| None)?,
        Some(tiling) => {
            join_split(&sources, joining, result, &tiling, &options, on_progress).map(Some)?
        }
    };
    drop(progress);
    warn_about(preview_joined(&sources, joining, &options));
    if let Some(made) = made {
        note_tiles(made, result);
    }
    Ok(())
}

/// Says how far places can be off in a result that exists by now.
pub fn warn_about(outlook: geotiffy_core::Result<Outlook>) {
    let accuracy = outlook.ok().and_then(|outlook| outlook.accuracy);
    if let Some(accuracy) = accuracy.filter(|accuracy| !accuracy.is_exact()) {
        note(accuracy);
    }
}
