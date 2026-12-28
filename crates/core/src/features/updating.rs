//! Saving edited features into the file they were read from, in its own format. A copy of the file is changed, read back and
//! compared, and only then takes its place.

use std::ffi::{CString, c_int};
use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::{Feature, FieldDefn, LayerAccess, OGRFieldType, geometry_type_has_z};
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};

use super::editing::modified;
use super::markup::Measured;
use super::mission;
use super::writing::{SHAPEFILE_NAME, SHAPEFILE_TEXT, layer_kind_of};
use super::{
    Entry, Features, GeometryKind, Holds, Markup, PointTable, TableLayout, VectorEditing, markup,
    refuse_unwritten_changes, size_with_others, table_writing,
};
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::job::{OnProgress, report};
use crate::lines::{LineFile, in_transaction};
use crate::new_file::NewFile;

/// GDAL's flag for a new name of a field.
const ALTER_NAME_FLAG: c_int = 0x1;

/// How many features are written between two reports of progress.
const BETWEEN_REPORTS: usize = 1024;

/// How far a number or a corner read back may be from what was written, as a part of it. Files of text write numbers with
/// fewer digits than they have.
const CLOSE: f64 = 1e-9;

/// What saving changed beside the file.
struct Written {
    /// How a table is read now.
    table: Option<TableLayout>,
    /// The numbers GDAL gives the features now, one for each.
    numbers: Option<Vec<i64>>,
}

/// How the edits are saved into a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Saving {
    /// Through GDAL.
    Gdal(LineFile),
    /// By a writer of our own, which changes only the values in the text.
    Markup(Markup),
    /// By a writer of our own, which changes only the rows that change.
    Table,
}

impl VectorEditing {
    /// What saving into the file would not keep, each said in a sentence. An error when the file cannot be saved into.
    pub fn not_kept(&self) -> Result<Vec<String>> {
        let file = match self.saved_as()? {
            Saving::Gdal(file) => file,
            Saving::Markup(_) => {
                return markup::not_kept(
                    self.first(),
                    self.features(),
                    &self.origins(),
                    &self.feature_origins(),
                );
            }
            Saving::Table => {
                return table_writing::not_kept(
                    self.first(),
                    self.features(),
                    &self.origins(),
                    &self.feature_origins(),
                );
            }
        };
        let now = self.features();
        let mut lost = Vec::new();
        if file == LineFile::Shapefile {
            let long: Vec<String> = (now.info.columns.iter())
                .filter(|column| column.name.len() > SHAPEFILE_NAME)
                .map(|column| format!("\"{}\"", printable(&column.name)))
                .collect();
            if !long.is_empty() {
                lost.push(format!(
                    "a Shapefile names columns with at most {SHAPEFILE_NAME} letters: {} are cut short",
                    long.join(", ")
                ));
            }
            let columns = 0..now.info.columns.len();
            let cut = (0..now.len())
                .flat_map(|row| columns.clone().map(move |column| (row, column)))
                .filter(|&(row, column)| {
                    matches!(now.entry(row, column), Some(Entry::Text(text)) if text.len() > SHAPEFILE_TEXT)
                })
                .count();
            if cut > 0 {
                lost.push(format!(
                    "a Shapefile holds texts of at most {SHAPEFILE_TEXT} bytes: {cut} are cut short"
                ));
            }
            if self.first().heights.is_empty() && !now.heights.is_empty() {
                lost.push(
                    "this Shapefile has no heights: those given to corners are not kept".to_owned(),
                );
            }
        }
        Ok(lost)
    }

    /// Whether the edits can be saved into the file, and if not, why.
    pub fn can_save(&self) -> Result<()> {
        self.saved_as().map(drop)
    }

    /// Writes the edits into the file the features were read from. When it fails or is stopped, the file is as it was.
    pub fn save(&mut self, on_progress: OnProgress) -> Result<()> {
        let path = self.first().info.path.clone();
        let written = (self.write(on_progress))
            .map_err(|error| error.context(format_args!("cannot save {}", path.display())))?;
        if let Some(table) = written.table {
            self.read_as(table);
        }
        match written.numbers {
            Some(fids) => self.saved_with_numbers(fids),
            None => self.saved(),
        }
        Ok(())
    }

    /// The kind of file that the edits are saved into.
    fn saved_as(&self) -> Result<Saving> {
        let instead = "save the features as a GeoPackage, GeoJSON or Shapefile";
        let first = self.first();
        match first.info.format {
            "GeoPackage" => Ok(Saving::Gdal(LineFile::GeoPackage)),
            "GeoJSON" => Ok(Saving::Gdal(LineFile::GeoJson)),
            "Shapefile" => Ok(Saving::Gdal(LineFile::Shapefile)),
            "KML" | "KMZ" | "GPX" => (Markup::of(&first.info.path))
                .map(Saving::Markup)
                .ok_or_else(|| Error::new("its name does not end in .kml, .kmz or .gpx")),
            "CSV" => Ok(Saving::Table),
            mission::FORMAT => Err(Error::new(format!(
                "a mission is only read, since a drone flies what is in it: {instead}"
            ))),
            "DXF" => Err(Error::new(format!("a DXF file is only read: {instead}"))),
            "memory" => Err(Error::new(format!(
                "the features were not read from a file: {instead}"
            ))),
            format => Err(Error::new(format!(
                "edits cannot be saved into {format} yet: {instead}"
            ))),
        }
    }

    /// Writes the edits, and says how a table is read now.
    fn write(&self, on_progress: OnProgress) -> Result<Written> {
        let saving = self.saved_as()?;
        let first = self.first();
        let path = first.info.path.as_path();
        if size_with_others(path) != first.info.file_size || modified(path) != self.modified {
            return Err(Error::new(
                "something else changed it since it was read: open it again, and edit that",
            ));
        }
        let file = match saving {
            Saving::Gdal(file) => file,
            Saving::Markup(_) => {
                report(on_progress, 0, 1)?;
                let new = NewFile::create_with(path, &[], &[], true)?;
                new.copy_from(path)?;
                let origins = self.origins();
                let rows = self.feature_origins();
                markup::rewrite(first, self.features(), &origins, &rows, new.path())?;
                report(on_progress, 1, 2)?;
                self.compare_by_name(new.path())?;
                new.finish()?;
                return Ok(Written {
                    table: None,
                    numbers: None,
                });
            }
            Saving::Table => {
                report(on_progress, 0, 1)?;
                let new = NewFile::create_with(path, &[], &[], true)?;
                new.copy_from(path)?;
                let origins = self.origins();
                let rows = self.feature_origins();
                let table =
                    table_writing::rewrite(first, self.features(), &origins, &rows, new.path())?;
                report(on_progress, 1, 2)?;
                self.compare_table(new.path(), &table)?;
                new.finish()?;
                return Ok(Written {
                    table: Some(table),
                    numbers: None,
                });
            }
        };
        if file == LineFile::GeoPackage {
            refuse_unwritten_changes(path)?;
        }
        let new = NewFile::create_with(path, file.others(), &[], true)?;
        new.copy_from(path)?;
        let numbers = self.update(file, new.path(), on_progress)?;
        // A file read through GDAL has its features in the order of their numbers.
        let mut order: Vec<usize> = (0..numbers.len()).collect();
        order.sort_by_key(|&row| numbers[row]);
        let fids = self.compare(file, new.path(), &order)?;
        new.finish()?;
        Ok(Written {
            table: None,
            numbers: Some(fids),
        })
    }

    /// Reads the copy of a table back as it is read now, and checks that it holds the features as they are, with their
    /// names when it has a header.
    fn compare_table(&self, copy: &Path, layout: &TableLayout) -> Result<()> {
        let now = self.features();
        let back = PointTable::read(copy)
            .and_then(|table| table.features(layout, &mut |_| ControlFlow::Continue(())))
            .map_err(|error| error.context("the saved file cannot be read back"))?;
        let columns = 0..now.info.columns.len();
        let same_columns = back.info.columns.len() == now.info.columns.len()
            && (!layout.has_header
                || (back.info.columns.iter().zip(&now.info.columns))
                    .all(|(one, other)| one.name == other.name));
        let same_count = back.len() == now.len();
        let same_values = same_count
            && same_columns
            && (0..now.len()).all(|row| {
                columns.clone().all(|column| {
                    back.entry(row, column).map(markup_text)
                        == now.entry(row, column).map(markup_text)
                })
            });
        let height = |features: &Features, corner: usize| {
            features.heights.get(corner).copied().unwrap_or(f64::NAN)
        };
        let same_heights = (0..now.corners.len()).all(|corner| {
            let (one, other) = (height(&back, corner), height(now, corner));
            one == other || (one.is_nan() && other.is_nan())
        });
        let same_places = same_count
            && *back.corners == *now.corners
            // A table without a column of heights keeps none.
            && (layout.height.is_none() || same_heights)
            && back.info.left_out == now.info.left_out;
        match same_places && same_values {
            true => Ok(()),
            false => Err(Error::new(
                "the saved file does not hold the features as they are: it is not kept",
            )),
        }
    }

    /// Reads the copy back, and checks that it holds the features as they are now, with each value in the column of its
    /// name: a file that keeps no columns of its own puts them in the order it meets them, and of the kind their values are.
    /// Columns without values are not kept.
    fn compare_by_name(&self, copy: &Path) -> Result<()> {
        let now = self.features();
        let back = Features::open_layer(copy, now.info.layer.as_deref(), &mut |_| {
            ControlFlow::Continue(())
        })
        .map_err(|error| error.context("the saved file cannot be read back"))?;
        // A KML says what the heights of a shape are measured from, also where no value said it.
        let is_kml = now.info.format != "GPX";
        let implied = |row: usize| {
            let shapes = now.shape_corners(row);
            let measured = shapes
                .iter()
                .map(Measured::of)
                .find(|it| *it != Measured::Nothing);
            measured.and_then(Measured::mode).map(str::to_owned)
        };
        // The columns that have values, by name, with the value of each feature.
        let with_values = |features: &Features, is_ours: bool| {
            let mut all: Vec<(String, Vec<Option<String>>)> = Vec::new();
            for (column, about) in features.info.columns.iter().enumerate() {
                let values = (0..features.len()).map(|row| {
                    let entry = features.entry(row, column).map(markup_text);
                    entry.filter(|text| !text.is_empty())
                });
                all.push((about.name.clone(), values.collect()));
            }
            if is_ours && is_kml {
                let mode = match all.iter().position(|(name, _)| name == "altitudeMode") {
                    Some(at) => at,
                    None => {
                        all.push(("altitudeMode".to_owned(), vec![None; features.len()]));
                        all.len() - 1
                    }
                };
                for (row, value) in all[mode].1.iter_mut().enumerate() {
                    if value.is_none() {
                        *value = implied(row);
                    }
                }
            }
            all.retain(|(_, values)| values.iter().any(Option::is_some));
            all.sort();
            all
        };
        let same_values = with_values(now, true) == with_values(&back, false);
        let same_corners = back.len() == now.len()
            && (0..now.len()).all(|row| back.shape_corners(row) == now.shape_corners(row));
        match same_corners && same_values {
            true => Ok(()),
            false => Err(Error::new(
                "the saved file does not hold the features as they are: it is not kept",
            )),
        }
    }

    /// Changes the columns and the features of a copy of the file. Returns the number GDAL gives each feature in it.
    fn update(&self, file: LineFile, copy: &Path, on_progress: OnProgress) -> Result<Vec<i64>> {
        let (first, now, origins) = (self.first(), self.features(), self.origins());
        let origins = origins.as_slice();
        engine::forget_error();
        let options = DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE | GdalOpenFlags::GDAL_OF_VECTOR,
            allowed_drivers: Some(&[file.driver()]),
            ..Default::default()
        };
        let failed =
            |error: gdal::errors::GdalError| engine::failure().unwrap_or_else(|| error.into());
        let dataset = Dataset::open_ex(copy, options).map_err(failed)?;
        let layer = match &first.info.layer {
            Some(name) => dataset.layer_by_name(name)?,
            None => dataset.layer(0)?,
        };
        let is_package = file == LineFile::GeoPackage;
        // Otherwise each feature is a transaction of its own.
        if is_package {
            in_transaction(&layer, gdal_sys::OGR_L_StartTransaction)?;
        }
        // The columns kept stay in their order, and new ones come after them, as the edits have them.
        for original in (0..first.info.columns.len()).rev() {
            if !origins.contains(&Some(original)) {
                // SAFETY: the handle belongs to the layer, which outlives the call.
                let done =
                    unsafe { gdal_sys::OGR_L_DeleteField(layer.c_layer(), original as c_int) };
                succeeded(done)?;
            }
        }
        for (index, (column, origin)) in now.info.columns.iter().zip(origins).enumerate() {
            match origin {
                Some(original) if first.info.columns[*original].name != column.name => {
                    rename(&layer, index, &column.name, column.holds)?;
                }
                Some(_) => {}
                None => {
                    FieldDefn::new(&column.name, field_type(column.holds))?.add_to_layer(&layer)?
                }
            }
        }
        let rows = self.feature_origins();
        let mut numbers: Vec<i64> = (rows.iter())
            .map(|origin| origin.and_then(|origin| first.fid(origin)).unwrap_or(-1))
            .collect();
        let mut is_kept = vec![false; first.len()];
        for origin in rows.iter().flatten() {
            is_kept[*origin] = true;
        }
        let fid_of = |origin: usize| {
            (first.fid(origin).filter(|fid| *fid >= 0)).ok_or_else(|| {
                Error::new(format!("the file has no feature {} any more", origin + 1))
            })
        };
        // GeoJSON leaves out what a feature has never been given, so a new column without values would be gone: it is
        // given empty values.
        let is_geojson = file == LineFile::GeoJson;
        let writes = |row: usize, origin: usize, column: usize| {
            self.differs(origins, row, origin, Some(column))
                || (is_geojson && origins[column].is_none() && now.entry(row, column).is_none())
        };
        let declared = layer.defn().geometry_type();
        let kind = layer_kind_of(declared);
        let is_shapefile = file == LineFile::Shapefile;
        // A GeoJSON file holds any kind, whatever its features had.
        let kind = match is_geojson {
            true => GeometryKind::Collection,
            false => kind,
        };
        let shape_of = |row: usize| {
            let written = now.geometry_kind(row);
            if !fits(kind, written, is_shapefile) {
                return Err(Error::new(format!(
                    "this layer of the file holds {}, and feature {} is {}: save the features as a new file instead",
                    described(kind),
                    row + 1,
                    described(written)
                )));
            }
            let with_heights =
                geometry_type_has_z(declared) || (!is_shapefile && now.has_height(row));
            now.geometry(row, kind, with_heights)
        };
        let is_reshaped =
            |row: usize, origin: usize| now.shape_corners(row) != first.shape_corners(origin);
        let columns = 0..now.info.columns.len();
        let changed: Vec<usize> = (0..now.len())
            .filter(|&row| match rows[row] {
                Some(origin) => {
                    is_reshaped(row, origin)
                        || columns.clone().any(|column| writes(row, origin, column))
                }
                None => true,
            })
            .collect();
        for (count, &row) in changed.iter().enumerate() {
            if count % BETWEEN_REPORTS == 0 {
                report(on_progress, count, changed.len())?;
            }
            let Some(origin) = rows[row] else {
                let mut feature = Feature::new(layer.defn())?;
                for column in columns.clone() {
                    set_entry(&mut feature, column, now.entry(row, column), is_geojson)?;
                }
                if let Some(geometry) = shape_of(row)? {
                    feature.set_geometry(geometry)?;
                }
                feature.create(&layer).map_err(failed)?;
                numbers[row] = feature.fid().map_or(-1, |fid| fid as i64);
                continue;
            };
            let Some(mut feature) = layer.feature(fid_of(origin)? as u64) else {
                return Err(Error::new(format!(
                    "the file has no feature {} any more",
                    origin + 1
                )));
            };
            // A value not changed is left as the file has it: a date or a list is read as a text.
            for column in columns
                .clone()
                .filter(|&column| writes(row, origin, column))
            {
                set_entry(&mut feature, column, now.entry(row, column), true)?;
            }
            if is_reshaped(row, origin) {
                match shape_of(row)? {
                    Some(geometry) => feature.set_geometry(geometry)?,
                    // SAFETY: the feature is GDAL's and alive; it takes no geometry in place of its own.
                    None => unsafe {
                        succeeded(gdal_sys::OGR_F_SetGeometryDirectly(
                            feature.c_feature(),
                            std::ptr::null_mut(),
                        ))?;
                    },
                }
            }
            layer.set_feature(feature).map_err(failed)?;
        }
        // After the new ones, which a driver would otherwise give the numbers of those deleted, and put first.
        for origin in (0..first.len()).filter(|&origin| !is_kept[origin]) {
            // SAFETY: the handle belongs to the layer, which outlives the call.
            succeeded(unsafe { gdal_sys::OGR_L_DeleteFeature(layer.c_layer(), fid_of(origin)?) })?;
        }
        if is_package {
            in_transaction(&layer, gdal_sys::OGR_L_CommitTransaction)?;
        }
        dataset.close().map_err(failed)?;
        // Not every driver reports that the disk is full.
        engine::failure().map_or(Ok(numbers), Err)
    }

    /// Whether a feature has other values now than when it was read (as the feature `origin` of the file), in one column or
    /// in any.
    fn differs(
        &self,
        origins: &[Option<usize>],
        row: usize,
        origin: usize,
        column: Option<usize>,
    ) -> bool {
        let (first, now) = (self.first(), self.features());
        let mut columns = origins.iter().enumerate();
        columns.any(|(index, original_column)| {
            column.is_none_or(|column| column == index)
                && match original_column {
                    Some(original) => now.entry(row, index) != first.entry(origin, *original),
                    None => now.entry(row, index).is_some(),
                }
        })
    }

    /// Reads the copy back, and checks that it holds the features as they are now, in the `order` it has them. Returns the
    /// numbers it gives them, one for each feature as they are now.
    fn compare(&self, file: LineFile, copy: &Path, order: &[usize]) -> Result<Vec<i64>> {
        let now = self.features();
        let back = Features::open_layer(copy, now.info.layer.as_deref(), &mut |_| {
            ControlFlow::Continue(())
        })
        .map_err(|error| error.context("the saved file cannot be read back"))?;
        let not_kept =
            || Error::new("the saved file does not hold the features as they are: it is not kept");
        if back.len() != order.len() {
            return Err(not_kept());
        }
        let is_shapefile = file == LineFile::Shapefile;
        let close = |one: f64, other: f64| (one - other).abs() <= CLOSE * one.abs().max(1.0);
        // A height that is none is written as 0, and a Shapefile without heights keeps none.
        let same_height = |back: f64, now: f64| {
            now.is_nan() || close(back, now) || (is_shapefile && back.is_nan())
        };
        let same_corners = (order.iter().enumerate()).all(|(at, &row)| {
            let (theirs, ours) = (back.shape_corners(at), now.shape_corners(row));
            theirs.len() == ours.len()
                && theirs.iter().zip(&ours).all(|(one, other)| {
                    one.kind == other.kind
                        && one.rings.len() == other.rings.len()
                        && one.rings.iter().zip(&other.rings).all(|(one, other)| {
                            one.len() == other.len()
                                && one.iter().zip(other).all(|(one, other)| {
                                    close(one.x, other.x)
                                        && close(one.y, other.y)
                                        && same_height(one.height, other.height)
                                })
                        })
                })
        });
        let same_columns = back.info.columns.len() == now.info.columns.len()
            && (back.info.columns.iter().zip(&now.info.columns)).all(|(back, now)| {
                back.name == now.name || (is_shapefile && now.name.starts_with(&back.name))
            });
        let columns = 0..now.info.columns.len();
        let same_values = same_columns
            && (order.iter().enumerate()).all(|(at, &row)| {
                columns.clone().all(|column| {
                    match (back.entry(at, column), now.entry(row, column)) {
                        (None, None) => true,
                        (Some(Entry::Text(back)), Some(Entry::Text(now))) => {
                            back == now
                                || (is_shapefile
                                    && now.len() > SHAPEFILE_TEXT
                                    && now.starts_with(back))
                        }
                        (Some(back), Some(now)) => match (number(back), number(now)) {
                            (Some(back), Some(now)) => close(back, now),
                            _ => false,
                        },
                        _ => false,
                    }
                })
            });
        if !(same_corners && same_values) {
            return Err(not_kept());
        }
        let mut fids = vec![-1; now.len()];
        for (at, &row) in order.iter().enumerate() {
            fids[row] = back.fid(at).unwrap_or(-1);
        }
        Ok(fids)
    }
}

/// Whether a layer of a file that says it holds this kind of shape can hold that of a feature. One that is several of its
/// kind is made so, and a Shapefile of lines or polygons holds several in a feature.
fn fits(layer: GeometryKind, feature: GeometryKind, is_shapefile: bool) -> bool {
    let several = |kind| match kind {
        GeometryKind::Point => GeometryKind::MultiPoint,
        GeometryKind::Line => GeometryKind::MultiLine,
        GeometryKind::Polygon => GeometryKind::MultiPolygon,
        other => other,
    };
    feature == GeometryKind::None
        || layer == GeometryKind::Collection
        || layer == feature
        || layer == several(feature)
        || (is_shapefile
            && matches!(layer, GeometryKind::Line | GeometryKind::Polygon)
            && feature == several(layer))
}

/// A kind of shape, as a message says it.
pub(super) fn described(kind: GeometryKind) -> &'static str {
    match kind {
        GeometryKind::None => "no shape",
        GeometryKind::Point => "one point",
        GeometryKind::MultiPoint => "several points",
        GeometryKind::Line => "one line",
        GeometryKind::MultiLine => "several lines",
        GeometryKind::Polygon => "one polygon",
        GeometryKind::MultiPolygon => "several polygons",
        GeometryKind::Collection => "shapes of several kinds",
    }
}

/// Puts a value in a column of a feature; with `nulls`, also a value that is none.
fn set_entry(
    feature: &mut Feature,
    column: usize,
    entry: Option<Entry>,
    nulls: bool,
) -> Result<()> {
    match entry {
        None if nulls => feature.set_field_null(column)?,
        None => {}
        Some(Entry::Text(text)) => feature.set_field_string(column, text)?,
        Some(Entry::Whole(value)) => feature.set_field_integer64(column, value)?,
        Some(Entry::Number(value)) => feature.set_field_double(column, value)?,
    }
    Ok(())
}

/// A value as a file of text holds it, and reads it back: without white space around it.
fn markup_text(entry: Entry) -> String {
    match entry {
        Entry::Text(text) => text.trim().to_owned(),
        Entry::Whole(value) => value.to_string(),
        Entry::Number(value) => value.to_string(),
    }
}

fn number(entry: Entry) -> Option<f64> {
    match entry {
        Entry::Whole(value) => Some(value as f64),
        Entry::Number(value) => Some(value),
        Entry::Text(_) => None,
    }
}

fn field_type(holds: Holds) -> OGRFieldType::Type {
    match holds {
        Holds::Text => OGRFieldType::OFTString,
        Holds::Whole => OGRFieldType::OFTInteger64,
        Holds::Number => OGRFieldType::OFTReal,
    }
}

/// Gives a field of a layer a new name.
fn rename(layer: &gdal::vector::Layer, index: usize, name: &str, holds: Holds) -> Result<()> {
    let name = CString::new(name).map_err(|_| Error::new("a name cannot hold a zero byte"))?;
    // SAFETY: the name ends with a zero and outlives the calls, the field is made and destroyed here, and the handle belongs
    // to the layer, which outlives the call.
    let done = unsafe {
        let field = gdal_sys::OGR_Fld_Create(name.as_ptr(), field_type(holds));
        let done =
            gdal_sys::OGR_L_AlterFieldDefn(layer.c_layer(), index as c_int, field, ALTER_NAME_FLAG);
        gdal_sys::OGR_Fld_Destroy(field);
        done
    };
    succeeded(done)
}

fn succeeded(done: gdal_sys::OGRErr::Type) -> Result<()> {
    match done == gdal_sys::OGRErr::OGRERR_NONE {
        true => Ok(()),
        false => Err(engine::failure().unwrap_or_else(|| Error::new("the file cannot be changed"))),
    }
}
