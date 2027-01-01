//! Files that hold lines, each at one height, or polygons, each with a value.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use gdal::raster::RasterCreationOptions;
use gdal::spatial_ref::SpatialRef;
use gdal::vector::{
    Feature, FieldDefn, Geometry, LayerAccess, LayerOptions, OGRFieldType, OGRwkbGeometryType,
};
use gdal::{Dataset, DatasetOptions, DriverManager, GdalOpenFlags, Metadata};

use crate::crs::{Conversion, Crs};
use crate::engine;
use crate::error::{Error, Result};
use crate::new_file::SHAPEFILE;

/// What the height of a line is called, as GDAL's own contours have it.
const HEIGHT: &str = "ELEV";

/// What the value of a polygon is called, as GDAL's own polygons have it.
pub(crate) const VALUE: &str = "DN";

/// The layer of the lines in a drawing.
const DXF_LAYER: &str = "CONTOURS";
/// The layer of its index lines, when they are marked.
const DXF_INDEX_LAYER: &str = "INDEX";
/// The column that says whether a line is an index line, when they are marked: 1 or 0.
const INDEX: &str = "index";

/// The number of the first line in a drawing. GDAL gives out those from 0x20000 on to what else a drawing consists of.
const FIRST_HANDLE: u32 = 0x100000;

/// The kinds of file that can hold lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineFile {
    GeoJson,
    Shapefile,
    GeoPackage,
    Dxf,
}

/// Takes the height of a line and its points. A line that ends where it begins has that point twice.
pub(crate) type Draw<'a> = &'a mut dyn FnMut(f64, &[(f64, f64)]) -> Result<()>;

/// The same, and whether the line is an index line.
pub(crate) type DrawMarked<'a> = &'a mut dyn FnMut(f64, bool, &[(f64, f64)]) -> Result<()>;

/// Takes what a polygon holds in each column, and the polygon.
pub(crate) type Fill<'a> = &'a mut dyn FnMut(&[Field], Geometry) -> Result<()>;

/// A part of a drawing that is not a map, on a layer of the drawing.
pub(crate) enum Drawn<'a> {
    /// At a height, as contours are. A line that ends where it begins has that point twice.
    Line {
        layer: &'a str,
        height: f64,
        points: &'a [(f64, f64)],
    },
    /// Its line starts at `at`, and its capitals are `size` high. Of the letters and signs of ASCII.
    Text {
        layer: &'a str,
        at: (f64, f64),
        size: f64,
        text: &'a str,
    },
}

/// What a polygon holds in a column.
pub(crate) enum Field {
    Whole(i32),
    Number(f64),
    Text(&'static str),
    /// A text of the user.
    Words(String),
    /// Nothing is known.
    Empty,
}

/// The columns of polygons that hold their value alone.
pub(crate) const VALUE_COLUMNS: [(&str, OGRFieldType::Type); 1] =
    [(VALUE, OGRFieldType::OFTInteger)];

impl LineFile {
    pub const ALL: [LineFile; 4] = [
        LineFile::GeoJson,
        LineFile::Shapefile,
        LineFile::GeoPackage,
        LineFile::Dxf,
    ];

    /// What the name of such a file ends in, in small letters and without the dot. The usual one comes first.
    pub fn endings(self) -> &'static [&'static str] {
        match self {
            LineFile::GeoJson => &["geojson", "json"],
            LineFile::Shapefile => &["shp"],
            LineFile::GeoPackage => &["gpkg"],
            LineFile::Dxf => &["dxf"],
        }
    }

    /// By the ending of its name.
    pub fn named(result: &Path) -> Result<Self> {
        let ending = result.extension().unwrap_or_default().to_ascii_lowercase();
        let mut all = LineFile::ALL.into_iter();
        all.find(|file| file.endings().iter().any(|known| ending == *known))
            .ok_or_else(|| Error::new("its name must end in .geojson, .shp, .gpkg or .dxf"))
    }

    /// The endings of the files that belong to it.
    pub(crate) fn others(self) -> &'static [&'static str] {
        match self {
            LineFile::Shapefile => &SHAPEFILE,
            LineFile::GeoJson | LineFile::GeoPackage | LineFile::Dxf => &[],
        }
    }

    pub(crate) fn driver(self) -> &'static str {
        match self {
            LineFile::GeoJson => "GeoJSON",
            LineFile::Shapefile => "ESRI Shapefile",
            LineFile::GeoPackage => "GPKG",
            LineFile::Dxf => "DXF",
        }
    }

    /// Writes the lines that `draw_all` draws, whose points have coordinates of `crs`, and reads them back. Returns how many
    /// there are. Without any, the file is not complete. `look` fails when the work is to stop. With `marks`, index lines go
    /// on a layer of their own in a drawing, and the other files get a column that says which they are.
    pub(crate) fn write(
        self,
        file: &Path,
        crs: Option<&Crs>,
        marks: bool,
        look: &dyn Fn() -> Result<()>,
        draw_all: impl FnOnce(DrawMarked) -> Result<()>,
    ) -> Result<usize> {
        let (reference, conversion) = self.systems(crs)?;
        let written = self.written(file);
        let count = match self {
            LineFile::Dxf => {
                let crs = reference.as_ref();
                // A micrometre, or less than a tenth of a millimetre where the units can be degrees.
                let decimals = match crs.is_some_and(|crs| !crs.is_geographic()) {
                    true => 6,
                    false => 9,
                };
                let units = drawing_units(crs);
                let layers: &[&str] = match marks {
                    true => &[DXF_LAYER, DXF_INDEX_LAYER],
                    false => &[DXF_LAYER],
                };
                draw_dxf(file, crs, units, decimals, layers, |drawn| {
                    draw_all(&mut |height, is_index, points| {
                        drawn(Drawn::Line {
                            layer: if is_index { DXF_INDEX_LAYER } else { DXF_LAYER },
                            height,
                            points,
                        })
                    })
                })?
            }
            _ => self.draw(
                &written,
                reference.as_ref(),
                conversion.as_ref(),
                marks,
                draw_all,
            )?,
        };
        self.read_back(file, &written, count, look)
    }

    /// Writes the polygons that `fill_all` gives, with these columns, as [`LineFile::write`] writes lines, as a layer of this
    /// name where the file has one. Not to a drawing.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_areas(
        self,
        file: &Path,
        name: &str,
        crs: Option<&Crs>,
        columns: &[(&str, OGRFieldType::Type)],
        look: &dyn Fn() -> Result<()>,
        fill_all: impl FnOnce(Fill) -> Result<()>,
    ) -> Result<usize> {
        let kind = OGRwkbGeometryType::wkbPolygon;
        self.write_features(file, name, kind, crs, columns, look, fill_all)
    }

    /// Writes features of one kind of shape, such as lines, with these columns, as [`LineFile::write_areas`] writes
    /// polygons.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_features(
        self,
        file: &Path,
        name: &str,
        kind: OGRwkbGeometryType::Type,
        crs: Option<&Crs>,
        columns: &[(&str, OGRFieldType::Type)],
        look: &dyn Fn() -> Result<()>,
        fill_all: impl FnOnce(Fill) -> Result<()>,
    ) -> Result<usize> {
        assert!(self != LineFile::Dxf, "features with columns are not drawn");
        let (reference, conversion) = self.systems(crs)?;
        let written = self.written(file);
        let systems = (reference.as_ref(), conversion.as_ref());
        let count = self.fill(&written, name, kind, systems, columns, &[], fill_all)?;
        self.read_back(file, &written, count, look)
    }

    /// Writes points with these columns to a GeoPackage, as [`LineFile::write_areas`] writes polygons, and `about` with
    /// the layer: names with what they stand for, which the file keeps beside its features. A layer without any point is
    /// a file all the same.
    pub(crate) fn write_points(
        file: &Path,
        name: &str,
        crs: Option<&Crs>,
        columns: &[(&str, OGRFieldType::Type)],
        about: &[(&str, &str)],
        fill_all: impl FnOnce(Fill) -> Result<()>,
    ) -> Result<usize> {
        let package = LineFile::GeoPackage;
        let (reference, conversion) = package.systems(crs)?;
        let systems = (reference.as_ref(), conversion.as_ref());
        let kind = OGRwkbGeometryType::wkbPoint;
        package.fill(file, name, kind, systems, columns, about, fill_all)
    }

    /// The system of the file, and how to get there from `crs`.
    pub(crate) fn systems(
        self,
        crs: Option<&Crs>,
    ) -> Result<(Option<SpatialRef>, Option<Conversion>)> {
        Ok(match (self, crs) {
            // The standard allows no other system (RFC 7946).
            (LineFile::GeoJson, Some(crs)) => {
                let degrees = Crs::from_epsg(4326)?;
                let conversion = Conversion::between(crs, &degrees)?;
                (Some(degrees.reference()?), conversion)
            }
            (LineFile::GeoJson, None) => {
                return Err(Error::new(
                    "GeoJSON holds longitudes and latitudes, and the file does not say which coordinate system it has: choose a Shapefile, a GeoPackage or DXF",
                ));
            }
            (_, crs) => (crs.map(Crs::reference).transpose()?, None),
        })
    }

    /// GDAL gives a Shapefile this ending in small letters, whatever was asked for.
    pub(crate) fn written(self, file: &Path) -> std::path::PathBuf {
        match self {
            LineFile::Shapefile => file.with_extension("shp"),
            _ => file.to_owned(),
        }
    }

    /// Checks that the file holds all `count`, and gives it its name.
    fn read_back(
        self,
        file: &Path,
        written: &Path,
        count: usize,
        look: &dyn Fn() -> Result<()>,
    ) -> Result<usize> {
        if count == 0 {
            // GDAL does not open a drawing without any.
            return Ok(0);
        }
        if self.count(written, look)? != count {
            return Err(Error::new(
                "the new file does not hold all of what was drawn",
            ));
        }
        if written != file {
            fs::rename(written, file).map_err(|error| Error::new(error.to_string()))?;
        }
        Ok(count)
    }

    #[allow(clippy::too_many_arguments)]
    fn fill(
        self,
        file: &Path,
        name: &str,
        kind: OGRwkbGeometryType::Type,
        (crs, conversion): (Option<&SpatialRef>, Option<&Conversion>),
        columns: &[(&str, OGRFieldType::Type)],
        about: &[(&str, &str)],
        fill_all: impl FnOnce(Fill) -> Result<()>,
    ) -> Result<usize> {
        engine::forget_error();
        let mut dataset = DriverManager::get_driver_by_name(self.driver())?
            .create_with_band_type::<u8, _>(file, 0, 0, 0)
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        let precise = ["RFC7946=YES", "COORDINATE_PRECISION=9"];
        let mut layer = dataset.create_layer(LayerOptions {
            name,
            srs: crs,
            ty: kind,
            options: (self == LineFile::GeoJson).then_some(&precise),
        })?;
        for (name, value) in about {
            layer.set_metadata_item(name, value, "")?;
        }
        for (name, kind) in columns {
            FieldDefn::new(name, *kind)?.add_to_layer(&layer)?;
        }
        let is_package = self == LineFile::GeoPackage;
        // Otherwise each polygon is a transaction of its own.
        if is_package {
            in_transaction(&layer, gdal_sys::OGR_L_StartTransaction)?;
        }
        let mut count = 0;
        fill_all(&mut |fields, mut polygon| {
            if let Some(conversion) = conversion {
                conversion.geometry(&mut polygon).map_err(|_| {
                    Error::new(
                        "some of it has no longitude and latitude: choose a Shapefile or a GeoPackage",
                    )
                })?;
            }
            let mut feature = Feature::new(layer.defn())?;
            for (index, field) in fields.iter().enumerate() {
                match field {
                    Field::Whole(value) => feature.set_field_integer(index, *value)?,
                    Field::Number(value) => feature.set_field_double(index, *value)?,
                    Field::Text(value) => feature.set_field_string(index, value)?,
                    Field::Words(value) => feature.set_field_string(index, value)?,
                    Field::Empty => feature.set_field_null(index)?,
                }
            }
            feature.set_geometry(polygon)?;
            let written = feature.create(&layer);
            written.map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
            count += 1;
            Ok(())
        })?;
        if is_package {
            in_transaction(&layer, gdal_sys::OGR_L_CommitTransaction)?;
        }
        dataset.close()?;
        // Not every driver reports that the disk is full.
        engine::failure().map_or(Ok(count), Err)
    }

    fn draw(
        self,
        file: &Path,
        crs: Option<&SpatialRef>,
        conversion: Option<&Conversion>,
        marks: bool,
        draw_all: impl FnOnce(DrawMarked) -> Result<()>,
    ) -> Result<usize> {
        engine::forget_error();
        let mut dataset = DriverManager::get_driver_by_name(self.driver())?
            .create_with_band_type::<u8, _>(file, 0, 0, 0)
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        // A tenth of a millimetre on the ground.
        let precise = ["RFC7946=YES", "COORDINATE_PRECISION=9"];
        let layer = dataset.create_layer(LayerOptions {
            name: "contours",
            srs: crs,
            ty: OGRwkbGeometryType::wkbLineString25D,
            options: (self == LineFile::GeoJson).then_some(&precise),
        })?;
        FieldDefn::new(HEIGHT, OGRFieldType::OFTReal)?.add_to_layer(&layer)?;
        let field = layer.defn().field_index(HEIGHT)?;
        let index = match marks {
            true => {
                FieldDefn::new(INDEX, OGRFieldType::OFTInteger)?.add_to_layer(&layer)?;
                Some(layer.defn().field_index(INDEX)?)
            }
            false => None,
        };
        let mut count = 0;
        let mut converted = Vec::new();
        draw_all(&mut |height, is_index, points| {
            converted.clear();
            converted.extend_from_slice(points);
            if let Some(conversion) = conversion {
                conversion.convert(&mut converted);
                let is_real = |point: &(f64, f64)| point.0.is_finite() && point.1.is_finite();
                if !converted.iter().all(is_real) {
                    return Err(Error::new(
                        "some lines have no longitude and latitude: choose a Shapefile, a GeoPackage or DXF",
                    ));
                }
            }
            let mut line = Geometry::empty(OGRwkbGeometryType::wkbLineString25D)?;
            // From the last one on, so that the memory for all of them is there at once.
            for (index, &(x, y)) in converted.iter().enumerate().rev() {
                line.set_point(index, (x, y, height));
            }
            let mut feature = Feature::new(layer.defn())?;
            feature.set_field_double(field, height)?;
            if let Some(index) = index {
                feature.set_field_integer(index, i32::from(is_index))?;
            }
            feature.set_geometry(line)?;
            let written = feature.create(&layer);
            written.map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
            count += 1;
            Ok(())
        })?;
        dataset.close()?;
        // Not every driver reports that the disk is full.
        engine::failure().map_or(Ok(count), Err)
    }

    /// Reads every line.
    fn count(self, file: &Path, look: &dyn Fn() -> Result<()>) -> Result<usize> {
        engine::forget_error();
        let options = DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_READONLY | GdalOpenFlags::GDAL_OF_VECTOR,
            allowed_drivers: Some(&[self.driver()]),
            ..Default::default()
        };
        let count = Dataset::open_ex(file, options).map(|dataset| {
            let mut count = 0;
            if let Ok(mut layer) = dataset.layer(0) {
                for _ in layer.features() {
                    count += 1;
                    if count % 1000 == 0 {
                        look()?;
                    }
                }
            }
            Ok(count)
        });
        match (count, engine::failure()) {
            (Ok(Err(stopped)), _) => Err(stopped),
            (_, Some(error)) => Err(error.context("the new file cannot be read back")),
            (count, None) => count?,
        }
    }
}

/// Writes a drawing that is not a map, such as sections, in metres or in no unit, of the parts that `draw_all` gives, each on one
/// of `layers`. Returns how many there are.
pub(crate) fn write_drawing(
    file: &Path,
    in_metres: bool,
    layers: &[&str],
    draw_all: impl FnOnce(&mut dyn FnMut(Drawn) -> Result<()>) -> Result<()>,
) -> Result<usize> {
    let units = match in_metres {
        true => ("METERS", "METRIC"),
        false => ("UNITLESS", "METRIC"),
    };
    draw_dxf(file, None, units, 6, layers, draw_all)
}

/// Writes a drawing with numbers of `decimals` digits after the point, in `units` as GDAL names them. GDAL makes everything in
/// it but the lines and texts: on Windows it would hand each of their numbers to the system on its own, which takes minutes for
/// a large surface, and it would write a space in a text in a way that not every program reads. Each part goes on one of
/// `layers`.
fn draw_dxf(
    file: &Path,
    crs: Option<&SpatialRef>,
    units: (&str, &str),
    decimals: usize,
    layers: &[&str],
    draw_all: impl FnOnce(&mut dyn FnMut(Drawn) -> Result<()>) -> Result<()>,
) -> Result<usize> {
    let failed = |error: io::Error| Error::new(error.to_string());
    // Beside the new file, in a folder that goes when it is finished.
    let aside = file.with_file_name("LINES");
    let mut lines = BufWriter::new(File::create(&aside).map_err(failed)?);
    let mut count: u32 = 0;
    let mut west_south = (f64::INFINITY, f64::INFINITY);
    let mut east_north = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut reach = |(x, y): (f64, f64)| {
        west_south = (west_south.0.min(x), west_south.1.min(y));
        east_north = (east_north.0.max(x), east_north.1.max(y));
    };
    draw_all(&mut |drawn| {
        let handle = FIRST_HANDLE + count;
        count += 1;
        let written = match drawn {
            Drawn::Line {
                layer,
                height,
                points,
            } => {
                debug_assert!(layers.contains(&layer));
                points.iter().copied().for_each(&mut reach);
                // A ring is closed by what is said about it, and not by a point that is there twice.
                let is_ring = points.len() > 2 && points.first() == points.last();
                let points = &points[..points.len() - usize::from(is_ring)];
                let mut write = || {
                    write!(
                        lines,
                        "  0\nLWPOLYLINE\n  5\n{handle:X}\n100\nAcDbEntity\n  8\n{layer}\n100\nAcDbPolyline\n 70\n{}\n 90\n{}\n 38\n{}\n",
                        u8::from(is_ring),
                        points.len(),
                        plain(height),
                    )?;
                    for (x, y) in points {
                        write!(lines, " 10\n{x:.decimals$}\n 20\n{y:.decimals$}\n")?;
                    }
                    Ok(())
                };
                write()
            }
            Drawn::Text {
                layer,
                at: (x, y),
                size,
                text,
            } => {
                debug_assert!(layers.contains(&layer));
                reach((x, y));
                reach((x, y + size));
                debug_assert!(
                    text.chars()
                        .all(|it| it.is_ascii() && !it.is_ascii_control())
                );
                write!(
                    lines,
                    "  0\nTEXT\n  5\n{handle:X}\n100\nAcDbEntity\n  8\n{layer}\n100\nAcDbText\n 10\n{x:.decimals$}\n 20\n{y:.decimals$}\n 30\n0.0\n 40\n{size:.decimals$}\n  1\n{text}\n100\nAcDbText\n",
                )
            }
        };
        written.map_err(failed)
    })?;
    lines.flush().map_err(failed)?;
    drop(lines);
    if count == 0 {
        File::create(file).map_err(failed)?;
        return Ok(0);
    }
    let around = [west_south, east_north];
    let frame = frame_of_dxf(
        &file.with_file_name("FRAME.dxf"),
        crs,
        units,
        layers,
        around,
        count,
    )?;
    let start = "  0\nLWPOLYLINE\n";
    let end = "  0\nENDSEC\n";
    let parts = frame.split_once(start).and_then(|(before, rest)| {
        let (_, after) = rest.split_once(end)?;
        Some((before, after))
    });
    let (before, after) =
        parts.ok_or_else(|| Error::new("GDAL makes drawings in another way now"))?;
    let write = || {
        let mut drawing = File::create(file)?;
        drawing.write_all(before.as_bytes())?;
        io::copy(&mut File::open(&aside)?, &mut drawing)?;
        drawing.write_all(end.as_bytes())?;
        drawing.write_all(after.as_bytes())?;
        fs::remove_file(&aside)
    };
    write().map_err(failed)?;
    Ok(count as usize)
}

/// A drawing with a line on each of `layers` from the first corner of all parts to the other one, numbered above those of all
/// `count` parts, so that the drawing knows each layer and where its parts reach.
fn frame_of_dxf(
    file: &Path,
    crs: Option<&SpatialRef>,
    (unit, system): (&str, &str),
    layers: &[&str],
    around: [(f64, f64); 2],
    count: u32,
) -> Result<String> {
    engine::forget_error();
    let failed = |error: io::Error| Error::new(error.to_string());
    let mut options = RasterCreationOptions::new();
    for (name, text) in [
        ("HEADER", gdal_src::DXF_HEADER),
        ("TRAILER", gdal_src::DXF_TRAILER),
    ] {
        let part = file.with_file_name(name);
        fs::write(&part, text).map_err(failed)?;
        options.set_name_value(name, &part.to_string_lossy())?;
    }
    options.set_name_value("INSUNITS", unit)?;
    options.set_name_value("MEASUREMENT", system)?;
    let mut dataset = DriverManager::get_driver_by_name(LineFile::Dxf.driver())?
        .create_with_band_type_with_options::<u8, _>(file, 0, 0, 0, &options)
        .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
    let layer = dataset.create_layer(LayerOptions {
        name: "contours",
        srs: crs,
        ty: OGRwkbGeometryType::wkbLineString,
        options: None,
    })?;
    for (index, name) in (0..).zip(layers) {
        let mut line = Geometry::empty(OGRwkbGeometryType::wkbLineString)?;
        for (index, (x, y)) in around.into_iter().enumerate() {
            line.set_point_2d(index, (x, y));
        }
        let mut feature = Feature::new(layer.defn())?;
        feature.set_field_string(layer.defn().field_index("Layer")?, name)?;
        let number = i64::from(FIRST_HANDLE + count + index);
        // SAFETY: the handle belongs to `feature`.
        let numbered = unsafe { gdal_sys::OGR_F_SetFID(feature.c_feature(), number) };
        if numbered != gdal_sys::OGRErr::OGRERR_NONE {
            return Err(Error::new("a line of the drawing cannot be numbered"));
        }
        feature.set_geometry(line)?;
        let written = feature.create(&layer);
        written.map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
    }
    dataset.close()?;
    if let Some(error) = engine::failure() {
        return Err(error);
    }
    fs::read_to_string(file).map_err(failed)
}

/// Without what calculating has added in the last digits: 0.3 and not 0.30000000000000004.
fn plain(height: f64) -> f64 {
    format!("{height:.14e}").parse().unwrap_or(height)
}

/// What a drawing calls the units of these coordinates, and the system that they belong to. GDAL knows only those of
/// projected systems, and would call all others inches.
fn drawing_units(crs: Option<&SpatialRef>) -> (&'static str, &'static str) {
    let Some(crs) = crs.filter(|crs| !crs.is_geographic()) else {
        return ("UNITLESS", "METRIC");
    };
    let metres = crs.linear_units();
    [
        (1.0, ("METERS", "METRIC")),
        (0.01, ("CENTIMETERS", "METRIC")),
        (0.001, ("MILLIMETERS", "METRIC")),
        (0.3048, ("FEET", "IMPERIAL")),
        (1200.0 / 3937.0, ("US_SURVEY_FEET", "IMPERIAL")),
    ]
    .into_iter()
    .find(|(known, _)| (known - metres).abs() < 1e-9)
    .map_or(("UNITLESS", "METRIC"), |(_, names)| names)
}

/// Starts or ends a transaction of a layer.
pub(crate) fn in_transaction(
    layer: &gdal::vector::Layer,
    step: unsafe extern "C" fn(gdal_sys::OGRLayerH) -> gdal_sys::OGRErr::Type,
) -> Result<()> {
    // SAFETY: the handle belongs to the layer, which outlives the call.
    let done = unsafe { step(layer.c_layer()) };
    match done == gdal_sys::OGRErr::OGRERR_NONE {
        true => Ok(()),
        false => Err(engine::failure().unwrap_or_else(|| Error::new("the file cannot be written"))),
    }
}
