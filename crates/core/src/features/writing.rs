//! Writing features to a GeoPackage, GeoJSON or Shapefile: all of them or some, with their columns and heights.

use std::path::Path;

use gdal::DriverManager;
use gdal::vector::{
    Feature, FieldDefn, Geometry, LayerAccess, LayerOptions, OGRFieldType, OGRwkbGeometryType,
};

use super::{Entries, Features, Foreign, Holds, ShapeKind, between, refuse_unwritten_changes};
use crate::crs::Crs;
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::job::{OnProgress, report};
use crate::lines::{LineFile, in_transaction};
use crate::new_file::NewFile;

/// How long the name of a column of a Shapefile can be, in bytes.
pub(super) const SHAPEFILE_NAME: usize = 10;

/// How long a text of a Shapefile can be, in bytes.
pub(super) const SHAPEFILE_TEXT: usize = 254;

/// How a Shapefile stores numbers unless one needs more: as text of so many letters, so many of them after the point.
const SHAPEFILE_NUMBER: (usize, usize) = (24, 15);

/// How long the text of a number in a Shapefile can be, and how many digits it is given after the point at most.
const LONGEST_NUMBER: (usize, usize) = (254, 30);

/// How a kind of file names columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Naming {
    /// Any names, as long as they differ.
    Any,
    /// Names that differ in more than their case.
    AnyCase,
    /// The same, and with so few bytes.
    Short(usize),
}

impl Naming {
    pub(super) fn of(file: LineFile) -> Naming {
        match file {
            LineFile::Shapefile => Naming::Short(SHAPEFILE_NAME),
            LineFile::GeoPackage => Naming::AnyCase,
            LineFile::GeoJson | LineFile::Dxf => Naming::Any,
        }
    }
}

/// What a file calls columns of these names: as they are, or else cut short, or with a number after them, so that no two are
/// called the same. Those that are `kept` come first. A name cut at a space ends before it, as a Shapefile gives it back.
pub(super) fn written_names(naming: Naming, names: &[&str], kept: &[bool]) -> Vec<String> {
    let key = |name: &str| match naming {
        Naming::Any => name.to_owned(),
        Naming::AnyCase | Naming::Short(_) => name.to_lowercase(),
    };
    let cut = |name: &str, less: usize| match naming {
        Naming::Short(most) => {
            let cut = &name[..name.floor_char_boundary(most - less)];
            match cut.trim_end_matches(' ') {
                "" => cut.to_owned(),
                cut => cut.to_owned(),
            }
        }
        Naming::Any | Naming::AnyCase => name.to_owned(),
    };
    let mut taken = std::collections::HashSet::new();
    let mut written = vec![String::new(); names.len()];
    let first = (0..names.len()).filter(|&it| kept[it]);
    for index in first.chain((0..names.len()).filter(|&it| !kept[it])) {
        let numbered = (2..).map(|number| {
            let end = format!("_{number}");
            cut(names[index], end.len()) + &end
        });
        written[index] = (std::iter::once(cut(names[index], 0)).chain(numbered))
            .find(|name| taken.insert(key(name)))
            .expect("there are endless names");
    }
    written
}

/// How many digits a number has before the point, with its sign, and after it.
fn digits(value: f64) -> (usize, usize) {
    let text = value.to_string();
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    (whole.len(), part.len())
}

/// How a column of numbers is stored in a Shapefile, which holds them as text: how long it is and how many digits are after
/// the point, and how many of the numbers it does not hold as they are.
fn number_field(values: impl Iterator<Item = f64> + Clone) -> ((usize, usize), usize) {
    let fits = |(whole, part): (usize, usize), (width, after): (usize, usize)| {
        part <= after && whole + 1 + after <= width
    };
    let all = values.map(digits);
    if all.clone().all(|it| fits(it, SHAPEFILE_NUMBER)) {
        return (SHAPEFILE_NUMBER, 0);
    }
    let (longest, most) = LONGEST_NUMBER;
    let after = (all.clone().map(|it| it.1).max()).map_or(1, |it| it.clamp(1, most));
    let before = (all.clone().map(|it| it.0))
        .filter(|before| before + 1 + after <= longest)
        .max();
    let width = (before.unwrap_or(1) + 1 + after).max(SHAPEFILE_NUMBER.0);
    let lost = all.filter(|&it| !fits(it, (width, after))).count();
    ((width, after), lost)
}

/// How many features are written between two reports of progress.
const BETWEEN_REPORTS: usize = 4096;

/// How the shapes of a feature go together, as GeoJSON and GDAL name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryKind {
    None,
    Point,
    MultiPoint,
    Line,
    MultiLine,
    Polygon,
    MultiPolygon,
    /// Of several kinds.
    Collection,
}

impl Features {
    /// What a file of this kind would not keep of the features, `among` or all, each said in a sentence. An error when it
    /// cannot hold them at all.
    pub fn not_kept(&self, file: LineFile, among: Option<&[usize]>) -> Result<Vec<String>> {
        let rows = || rows(self, among);
        let mut lost = Vec::new();
        let format = match file {
            // Its heights count from the ellipsoid by its own rules.
            LineFile::GeoJson => (self.info.crs.as_ref())
                .and_then(Crs::vertical_datum)
                .map(|_| "GeoJSON"),
            LineFile::Shapefile => Some("a Shapefile"),
            LineFile::GeoPackage | LineFile::Dxf => None,
        };
        let heights = self.info.crs.as_ref().and_then(Crs::heights);
        if let (true, Some(format), Some(heights)) = (self.has_heights().0, format, heights) {
            lost.push(format!(
                "{format} has no place for what heights count from: they stay {heights}, and the file does not say so"
            ));
        }
        match file {
            LineFile::Dxf => {
                return Err(Error::new(
                    "a DXF keeps no columns: choose a GeoPackage, GeoJSON or a Shapefile",
                ));
            }
            LineFile::GeoJson => match &self.info.crs {
                None => {
                    return Err(Error::new(
                        "GeoJSON holds longitudes and latitudes, and the features do not say which coordinate system they have: choose a GeoPackage or a Shapefile",
                    ));
                }
                Some(crs) => {
                    let places = crs.without_heights().unwrap_or_else(|_| crs.clone());
                    if places.epsg != Some(4326) {
                        lost.push(format!(
                            "GeoJSON holds longitudes and latitudes of WGS 84: the corners are turned into them from {}",
                            places.name
                        ));
                    }
                }
            },
            LineFile::Shapefile => {
                let kinds = (rows().map(|feature| self.geometry_kind(feature)))
                    .filter(|written| *written != GeometryKind::None)
                    .map(base_kind)
                    .fold(Vec::new(), |mut kinds, kind| {
                        if !kinds.contains(&kind) {
                            kinds.push(kind);
                        }
                        kinds
                    });
                if kinds.len() > 1 || kinds.contains(&GeometryKind::Collection) {
                    return Err(Error::new(
                        "a Shapefile holds one kind of shape, and these features have points, lines or polygons together: save each kind on its own, or choose a GeoPackage",
                    ));
                }
                let long = self.renamed(file, |name| name.len() > SHAPEFILE_NAME);
                if !long.is_empty() {
                    lost.push(format!(
                        "a Shapefile names columns with at most {SHAPEFILE_NAME} letters: {}",
                        long.join(", ")
                    ));
                }
                let mut unfit = 0;
                for entries in &self.entries {
                    if let Entries::Number(all) = &**entries {
                        unfit += number_field(numbers(all, among)).1;
                    }
                }
                if unfit > 0 {
                    lost.push(format!(
                        "a Shapefile holds numbers as text of limited length: {unfit} of them, very large or very small, are rounded or left out"
                    ));
                }
                let mut cut = 0;
                for entries in &self.entries {
                    if let Entries::Text(all) = &**entries {
                        cut += rows()
                            .filter(|&feature| {
                                all[feature]
                                    .as_ref()
                                    .is_some_and(|text| text.len() > SHAPEFILE_TEXT)
                            })
                            .count();
                    }
                }
                if cut > 0 {
                    lost.push(format!(
                        "a Shapefile holds texts of at most {SHAPEFILE_TEXT} bytes: {cut} are cut short"
                    ));
                }
            }
            LineFile::GeoPackage => {}
        }
        let alike = self.renamed(file, |name| {
            file != LineFile::Shapefile || name.len() <= SHAPEFILE_NAME
        });
        if !alike.is_empty() {
            lost.push(format!(
                "names of columns have to differ in more than their case there: {}",
                alike.join(", ")
            ));
        }
        for (what, change) in [
            (Foreign::Date, "dates and times become texts"),
            (Foreign::Truth, "true and false become 1 and 0"),
            (Foreign::Other, "lists and other values become texts"),
        ] {
            let named: Vec<String> = (self.info.columns.iter())
                .filter(|column| column.foreign == Some(what))
                .map(|column| format!("\"{}\"", printable(&column.name)))
                .collect();
            if !named.is_empty() {
                lost.push(format!("in {}, {change}", named.join(", ")));
            }
        }
        if !self.heights.is_empty() {
            let missing = rows()
                .filter(|&feature| self.has_height(feature))
                .map(|feature| self.corners_of(feature))
                .map(|(first, end)| {
                    (first..end)
                        .filter(|&corner| self.heights[corner].is_nan())
                        .count()
                })
                .sum::<usize>();
            if missing > 0 {
                lost.push(format!(
                    "{missing} corners have no height, beside others of their features that have one: they are written at height 0"
                ));
            }
            let flat = rows()
                .filter(|&feature| {
                    self.geometry_kind(feature) != GeometryKind::None && !self.has_height(feature)
                })
                .count();
            if file == LineFile::Shapefile
                && flat > 0
                && rows().any(|feature| self.has_height(feature))
            {
                lost.push(format!(
                    "a Shapefile gives all features heights or none: {flat} features without one are written at height 0"
                ));
            }
        }
        if !self.above_ground.is_empty() {
            let above = rows()
                .map(|feature| self.corners_of(feature))
                .any(|(first, end)| {
                    self.above_ground[first..end]
                        .iter()
                        .any(|height| !height.is_nan())
                });
            if above {
                lost.push(
                    "heights above the ground (KML's relativeToGround) are not kept".to_owned(),
                );
            }
        }
        if !self.look_of.is_empty() && rows().any(|feature| self.look(feature).is_some()) {
            lost.push(
                "the colours and widths that the file gives its features are not kept".to_owned(),
            );
        }
        Ok(lost)
    }

    /// The columns that a file of this kind calls something else, of those whose names are such.
    fn renamed(&self, file: LineFile, is_such: impl Fn(&str) -> bool) -> Vec<String> {
        (self.info.columns.iter().zip(self.names_in(file)))
            .filter(|(column, written)| column.name != *written && is_such(&column.name))
            .map(|(column, written)| {
                format!(
                    "\"{}\" becomes \"{}\"",
                    printable(&column.name),
                    printable(&written)
                )
            })
            .collect()
    }

    /// What a new file of this kind calls the columns.
    fn names_in(&self, file: LineFile) -> Vec<String> {
        let names: Vec<&str> = (self.info.columns.iter())
            .map(|column| column.name.as_str())
            .collect();
        written_names(Naming::of(file), &names, &vec![false; names.len()])
    }

    /// Writes the features, `among` or all in that order, as a new file of the kind its name ends in, with all columns and
    /// heights, as a layer of this name or of the features' own, and reads it back. Returns how many there are. What the
    /// file does not keep is as [`Features::not_kept`] says.
    pub fn save(
        &self,
        result: &Path,
        layer: Option<&str>,
        among: Option<&[usize]>,
        overwrite: bool,
        on_progress: OnProgress,
    ) -> Result<usize> {
        let mut save =
            || {
                if let Some(&beyond) =
                    among.and_then(|among| among.iter().find(|&&row| row >= self.len()))
                {
                    return Err(Error::new(format!(
                        "there is no feature {beyond}: there are {}",
                        self.len()
                    )));
                }
                let file = LineFile::named(result)?;
                self.not_kept(file, among)?;
                let sources: Vec<&Path> = (std::iter::once(&self.info.path)
                    .chain(self.made_from.iter()))
                .map(|source| source.as_path())
                .filter(|source| !source.as_os_str().is_empty())
                .collect();
                let new = NewFile::create_with(result, file.others(), &sources, overwrite)?;
                if file == LineFile::GeoPackage {
                    refuse_unwritten_changes(result)?;
                }
                let name = match (layer, self.info.layer.as_deref()) {
                    (Some(name), _) | (None, Some(name)) => name.to_owned(),
                    (None, None) => (result.file_stem()).map_or("features".to_owned(), |stem| {
                        stem.to_string_lossy().into_owned()
                    }),
                };
                let written = file.written(new.path());
                let cut = match file {
                    LineFile::GeoJson => self.cut_at_180(among)?,
                    _ => None,
                };
                let (features, among) = match &cut {
                    Some(cut) => (cut, None),
                    None => (self, among),
                };
                let count = features.write(file, &written, &name, among, &mut *on_progress)?;
                // The layer of a Shapefile has the name of the file, whatever it was to be called.
                let named = (file != LineFile::Shapefile).then_some(name.as_str());
                let back = Features::open_layer(&written, named, &mut |_| {
                    std::ops::ControlFlow::Continue(())
                })
                .map_err(|error| error.context("the new file cannot be read back"))?;
                let corners = |features: &Features| features.corners.len();
                let wanted: usize = rows(features, among)
                    .map(|feature| features.corners_of(feature))
                    .map(|(first, end)| end - first)
                    .sum();
                if back.len() != count || corners(&back) != wanted {
                    return Err(Error::new(
                        "the new file does not hold all of the features: it is not kept",
                    ));
                }
                drop(back);
                if written != new.path() {
                    std::fs::rename(&written, new.path())
                        .map_err(|error| Error::new(error.to_string()))?;
                }
                new.finish()?;
                Ok(count)
            };
        save().map_err(|error| error.context(format_args!("cannot save {}", result.display())))
    }

    /// Writes a new file of the kind its name ends in, with one layer of no features and no columns (a Shapefile has "id"), named as the file, for
    /// shapes of one kind or, in a GeoPackage or GeoJSON, of any. Its corners are in a coordinate system, or a GeoJSON's in
    /// longitudes and latitudes.
    pub fn create(
        result: &Path,
        kind: Option<ShapeKind>,
        crs: Option<&crate::Crs>,
        overwrite: bool,
    ) -> Result<()> {
        let create = || {
            let file = LineFile::named(result)?;
            let declared = match (file, kind) {
                (LineFile::Dxf, _) => {
                    return Err(Error::new(
                        "a DXF keeps no columns: choose a GeoPackage, GeoJSON or a Shapefile",
                    ));
                }
                (LineFile::Shapefile, None) => {
                    return Err(Error::new(
                        "a Shapefile holds one kind of shape: choose points, lines or polygons, or a GeoPackage",
                    ));
                }
                (LineFile::Shapefile, Some(kind)) => base_of(kind),
                // A feature of one shape and one of several go into the same layer.
                (LineFile::GeoPackage, Some(kind)) => multi(base_of(kind)),
                (_, _) => GeometryKind::Collection,
            };
            let new = NewFile::create_with(result, file.others(), &[], overwrite)?;
            if file == LineFile::GeoPackage {
                refuse_unwritten_changes(result)?;
            }
            let name = (result.file_stem()).map_or("features".to_owned(), |stem| {
                stem.to_string_lossy().into_owned()
            });
            let written = file.written(new.path());
            let (reference, _) = file.systems(crs)?;
            engine::forget_error();
            let mut dataset = DriverManager::get_driver_by_name(file.driver())?
                .create_with_band_type::<u8, _>(&written, 0, 0, 0)
                .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
            let precise = ["RFC7946=YES", "COORDINATE_PRECISION=9"];
            {
                let layer = dataset.create_layer(LayerOptions {
                    name: &name,
                    srs: reference.as_ref(),
                    ty: ogr_kind(declared, false),
                    options: (file == LineFile::GeoJson).then_some(&precise),
                })?;
                // The table of a Shapefile needs a column: without one, GDAL adds "FID" with the first feature.
                if file == LineFile::Shapefile {
                    FieldDefn::new("id", OGRFieldType::OFTInteger64)?.add_to_layer(&layer)?;
                }
            }
            dataset.close()?;
            engine::failure().map_or(Ok(()), Err)?;
            let back = Features::open_layer(&written, Some(&name), &mut |_| {
                std::ops::ControlFlow::Continue(())
            })
            .map_err(|error| error.context("the new file cannot be read back"))?;
            if !back.is_empty() {
                return Err(Error::new("the new file is not empty: it is not kept"));
            }
            drop(back);
            if written != new.path() {
                std::fs::rename(&written, new.path())
                    .map_err(|error| Error::new(error.to_string()))?;
            }
            new.finish()
        };
        create().map_err(|error| error.context(format_args!("cannot make {}", result.display())))
    }

    fn write(
        &self,
        file: LineFile,
        path: &Path,
        name: &str,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<usize> {
        let (reference, conversion) = file.systems(self.info.crs.as_ref())?;
        engine::forget_error();
        let mut dataset = DriverManager::get_driver_by_name(file.driver())?
            .create_with_band_type::<u8, _>(path, 0, 0, 0)
            .map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
        // The corners are already turned into longitudes and latitudes. Without GEOS, GDAL's cutting at the date line drops
        // several points among shapes of other kinds, and splits lines but not polygons.
        let precise = ["RFC7946=YES", "COORDINATE_PRECISION=9", "WRAPDATELINE=NO"];
        let names = self.names_in(file);
        // What the file calls the columns of its own.
        let free = |own: &str| {
            let is_free = |name: &String| names.iter().all(|it| !it.eq_ignore_ascii_case(name));
            (std::iter::once(own.to_owned()).chain((2..).map(|number| format!("{own}_{number}"))))
                .find(is_free)
                .expect("there are endless names")
        };
        let own = [
            format!("FID={}", free("fid")),
            format!("GEOMETRY_NAME={}", free("geom")),
        ];
        let own = own.each_ref().map(String::as_str);
        let options: &[&str] = match file {
            LineFile::GeoJson => &precise,
            LineFile::Shapefile => &["ENCODING=UTF-8"],
            LineFile::GeoPackage => &own,
            LineFile::Dxf => &[],
        };
        let has_heights = rows(self, among).any(|feature| self.has_height(feature));
        let kind = self.layer_kind(among);
        let layer = dataset.create_layer(LayerOptions {
            name,
            srs: reference.as_ref(),
            ty: ogr_kind(kind, has_heights),
            options: Some(options),
        })?;
        // The most digits before the point that a column of numbers holds.
        let mut most_digits = vec![usize::MAX; names.len()];
        for (at, ((column, entries), name)) in self
            .info
            .columns
            .iter()
            .zip(&self.entries)
            .zip(&names)
            .enumerate()
        {
            let kind = match column.holds {
                Holds::Text => OGRFieldType::OFTString,
                Holds::Whole => OGRFieldType::OFTInteger64,
                Holds::Number => OGRFieldType::OFTReal,
            };
            let field = FieldDefn::new(name, kind)?;
            if let (LineFile::Shapefile, Entries::Number(all)) = (file, &**entries) {
                let ((width, after), _) = number_field(numbers(all, among));
                most_digits[at] = width - 1 - after;
                field.set_width(width as i32);
                field.set_precision(after as i32);
            }
            field.add_to_layer(&layer)?;
        }
        let is_package = file == LineFile::GeoPackage;
        // Otherwise each feature is a transaction of its own.
        if is_package {
            in_transaction(&layer, gdal_sys::OGR_L_StartTransaction)?;
        }
        let all = among.map_or(self.len(), <[usize]>::len);
        let all_heights = has_heights && file == LineFile::Shapefile;
        let mut count = 0;
        for feature in rows(self, among) {
            if count % BETWEEN_REPORTS == 0 {
                report(on_progress, count, all)?;
            }
            let mut written = Feature::new(layer.defn())?;
            for (column, entries) in self.entries.iter().enumerate() {
                match &**entries {
                    Entries::Text(all) => {
                        if let Some(text) = &all[feature] {
                            written.set_field_string(column, text)?;
                        }
                    }
                    Entries::Whole(all) => {
                        if let Some(value) = all[feature] {
                            written.set_field_integer64(column, value)?;
                        }
                    }
                    Entries::Number(all) => {
                        if let Some(value) =
                            all[feature]
                                .filter(|value| value.is_finite())
                                .filter(|value| {
                                    most_digits[column] == usize::MAX
                                        || digits(*value).0 <= most_digits[column]
                                })
                        {
                            written.set_field_double(column, value)?;
                        }
                    }
                }
            }
            let with_heights = all_heights || self.has_height(feature);
            if let Some(mut geometry) = self.geometry(feature, kind, with_heights)? {
                if let Some(conversion) = &conversion {
                    conversion.geometry(&mut geometry).map_err(|_| {
                        Error::new(
                            "some features have no longitude and latitude: choose a GeoPackage or a Shapefile",
                        )
                    })?;
                }
                written.set_geometry(geometry)?;
            }
            let created = written.create(&layer);
            created.map_err(|error| engine::failure().unwrap_or_else(|| error.into()))?;
            count += 1;
        }
        if is_package {
            in_transaction(&layer, gdal_sys::OGR_L_CommitTransaction)?;
        }
        dataset.close()?;
        // Not every driver reports that the disk is full.
        engine::failure().map_or(Ok(count), Err)
    }

    /// The kind of shape a layer of these features has: one kind, or any ([`GeometryKind::Collection`]). When some are several
    /// of a kind, all are.
    fn layer_kind(&self, among: Option<&[usize]>) -> GeometryKind {
        let mut kinds = (rows(self, among).map(|feature| self.geometry_kind(feature)))
            .filter(|written| *written != GeometryKind::None);
        let Some(first) = kinds.next() else {
            return GeometryKind::None;
        };
        let kind = kinds.try_fold(first, |kind, next| match (kind, next) {
            (kind, next) if kind == next => Some(kind),
            (kind, next) if base_kind(kind) == base_kind(next) => Some(multi(base_kind(kind))),
            _ => None,
        });
        kind.unwrap_or(GeometryKind::Collection)
    }

    /// How the shapes of a feature go together: none, one or several of a kind, or of several kinds.
    pub fn geometry_kind(&self, feature: usize) -> GeometryKind {
        let (first, end) = between(&self.ends, feature, |&end| end);
        let mut kinds = (first..end).map(|shape| (self.shapes[shape].0, shape));
        let Some((kind, shape)) = kinds.next() else {
            return GeometryKind::None;
        };
        if kinds.any(|(other, _)| other != kind) {
            return GeometryKind::Collection;
        }
        let several = end - first > 1;
        match kind {
            ShapeKind::Points => {
                let (first_ring, end_ring) = between(&self.shapes, shape, |shape| shape.1);
                let corners = self.corners_of(feature);
                match several || end_ring - first_ring > 1 || corners.1 - corners.0 > 1 {
                    true => GeometryKind::MultiPoint,
                    false => GeometryKind::Point,
                }
            }
            ShapeKind::Line if several => GeometryKind::MultiLine,
            ShapeKind::Line => GeometryKind::Line,
            ShapeKind::Polygon if several => GeometryKind::MultiPolygon,
            ShapeKind::Polygon => GeometryKind::Polygon,
        }
    }

    /// The corners of a feature, from the first up to the second.
    fn corners_of(&self, feature: usize) -> (usize, usize) {
        let (first, end) = between(&self.ends, feature, |&end| end);
        if first == end {
            return (0, 0);
        }
        let ring = |shape: usize, last: bool| {
            let (first, end) = between(&self.shapes, shape, |shape| shape.1);
            match last {
                true => end,
                false => first,
            }
        };
        let rings = (ring(first, false), ring(end - 1, true));
        if rings.0 == rings.1 {
            return (0, 0);
        }
        let start = between(&self.rings, rings.0, |&end| end).0;
        let stop = between(&self.rings, rings.1 - 1, |&end| end).1;
        (start, stop)
    }

    /// Whether any corner of a feature has a height.
    pub(super) fn has_height(&self, feature: usize) -> bool {
        if self.heights.is_empty() {
            return false;
        }
        let (first, end) = self.corners_of(feature);
        self.heights[first..end]
            .iter()
            .any(|height| !height.is_nan())
    }

    /// The shapes of a feature as a geometry, several of a kind when its layer has them so.
    pub(super) fn geometry(
        &self,
        feature: usize,
        layer: GeometryKind,
        with_heights: bool,
    ) -> Result<Option<Geometry>> {
        let written = match self.geometry_kind(feature) {
            GeometryKind::None => return Ok(None),
            one if layer == multi(one) => layer,
            written => written,
        };
        let flat = |kind: OGRwkbGeometryType::Type| match with_heights {
            true => gdal::vector::geometry_type_set_z(kind),
            false => kind,
        };
        let ring_of = |kind, corners: &[(f64, f64)], heights: &[f64]| -> Result<Geometry> {
            let mut ring = Geometry::empty(flat(kind))?;
            for (index, &(x, y)) in corners.iter().enumerate() {
                match with_heights {
                    true => {
                        let height = heights.get(index).copied().filter(|h| !h.is_nan());
                        ring.add_point((x, y, height.unwrap_or(0.0)));
                    }
                    false => ring.add_point_2d((x, y)),
                }
            }
            Ok(ring)
        };
        let mut parts = Vec::new();
        for shape in self.shapes(feature) {
            match shape.kind {
                ShapeKind::Points => {
                    let mut points = Vec::new();
                    for (corners, heights) in shape.rings() {
                        for index in 0..corners.len() {
                            let heights = heights.get(index..=index).unwrap_or(&[]);
                            let one = &corners[index..=index];
                            points.push(ring_of(OGRwkbGeometryType::wkbPoint, one, heights)?);
                        }
                    }
                    // Among shapes of other kinds, several points stay one shape.
                    if written == GeometryKind::Collection && points.len() > 1 {
                        let mut several = Geometry::empty(flat(OGRwkbGeometryType::wkbMultiPoint))?;
                        for point in points {
                            several.add_geometry(point)?;
                        }
                        parts.push(several);
                    } else {
                        parts.extend(points);
                    }
                }
                ShapeKind::Line => {
                    for (corners, heights) in shape.rings() {
                        parts.push(ring_of(
                            OGRwkbGeometryType::wkbLineString,
                            corners,
                            heights,
                        )?);
                    }
                }
                ShapeKind::Polygon => {
                    let mut polygon = Geometry::empty(flat(OGRwkbGeometryType::wkbPolygon))?;
                    for (corners, heights) in shape.rings() {
                        let ring = ring_of(OGRwkbGeometryType::wkbLinearRing, corners, heights)?;
                        polygon.add_geometry(ring)?;
                    }
                    parts.push(polygon);
                }
            }
        }
        let holder = match written {
            GeometryKind::Point | GeometryKind::Line | GeometryKind::Polygon => {
                return Ok(parts.pop());
            }
            GeometryKind::MultiPoint => OGRwkbGeometryType::wkbMultiPoint,
            GeometryKind::MultiLine => OGRwkbGeometryType::wkbMultiLineString,
            GeometryKind::MultiPolygon => OGRwkbGeometryType::wkbMultiPolygon,
            GeometryKind::Collection | GeometryKind::None => {
                OGRwkbGeometryType::wkbGeometryCollection
            }
        };
        let mut all = Geometry::empty(flat(holder))?;
        for part in parts {
            all.add_geometry(part)?;
        }
        Ok(Some(all))
    }
}

/// The numbers that are written of those `among`, or of all.
fn numbers<'a>(
    all: &'a [Option<f64>],
    among: Option<&'a [usize]>,
) -> impl Iterator<Item = f64> + Clone + 'a {
    let count = among.map_or(all.len(), <[usize]>::len);
    (0..count)
        .filter_map(move |index| all[among.map_or(index, |among| among[index])])
        .filter(|value| value.is_finite())
}

/// The features `among`, or all.
fn rows<'a>(
    features: &Features,
    among: Option<&'a [usize]>,
) -> Box<dyn Iterator<Item = usize> + 'a> {
    match among {
        Some(among) => Box::new(among.iter().copied()),
        None => Box::new(0..features.len()),
    }
}

fn ogr_kind(kind: GeometryKind, has_heights: bool) -> OGRwkbGeometryType::Type {
    let flat = match kind {
        GeometryKind::Point => OGRwkbGeometryType::wkbPoint,
        GeometryKind::MultiPoint => OGRwkbGeometryType::wkbMultiPoint,
        GeometryKind::Line => OGRwkbGeometryType::wkbLineString,
        GeometryKind::MultiLine => OGRwkbGeometryType::wkbMultiLineString,
        GeometryKind::Polygon => OGRwkbGeometryType::wkbPolygon,
        GeometryKind::MultiPolygon => OGRwkbGeometryType::wkbMultiPolygon,
        GeometryKind::None | GeometryKind::Collection => OGRwkbGeometryType::wkbUnknown,
    };
    match has_heights {
        true => gdal::vector::geometry_type_set_z(flat),
        false => flat,
    }
}

/// The kind of shape a layer of a file says it holds.
pub(super) fn layer_kind_of(declared: OGRwkbGeometryType::Type) -> GeometryKind {
    match gdal::vector::geometry_type_flatten(declared) {
        OGRwkbGeometryType::wkbPoint => GeometryKind::Point,
        OGRwkbGeometryType::wkbMultiPoint => GeometryKind::MultiPoint,
        OGRwkbGeometryType::wkbLineString => GeometryKind::Line,
        OGRwkbGeometryType::wkbMultiLineString => GeometryKind::MultiLine,
        OGRwkbGeometryType::wkbPolygon => GeometryKind::Polygon,
        OGRwkbGeometryType::wkbMultiPolygon => GeometryKind::MultiPolygon,
        _ => GeometryKind::Collection,
    }
}

/// A point, a line or a polygon, whether one or several.
fn base_kind(written: GeometryKind) -> GeometryKind {
    match written {
        GeometryKind::MultiPoint => GeometryKind::Point,
        GeometryKind::MultiLine => GeometryKind::Line,
        GeometryKind::MultiPolygon => GeometryKind::Polygon,
        other => other,
    }
}

/// One shape of a kind.
fn base_of(kind: ShapeKind) -> GeometryKind {
    match kind {
        ShapeKind::Points => GeometryKind::Point,
        ShapeKind::Line => GeometryKind::Line,
        ShapeKind::Polygon => GeometryKind::Polygon,
    }
}

fn multi(kind: GeometryKind) -> GeometryKind {
    match kind {
        GeometryKind::Point => GeometryKind::MultiPoint,
        GeometryKind::Line => GeometryKind::MultiLine,
        GeometryKind::Polygon => GeometryKind::MultiPolygon,
        other => other,
    }
}
