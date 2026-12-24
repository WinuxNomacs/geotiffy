//! Saving edited features into the file they were read from, in its own format. A copy of the file is changed, read back and
//! compared, and only then takes its place.

use std::ffi::{CString, c_int};
use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::{FieldDefn, LayerAccess, OGRFieldType};
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};

use super::editing::modified;
use super::writing::{SHAPEFILE_NAME, SHAPEFILE_TEXT};
use super::{
    Entry, Features, Holds, Markup, PointTable, TableLayout, VectorEditing, markup,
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
                return markup::not_kept(self.first(), self.features(), &self.origins());
            }
            Saving::Table => {
                return table_writing::not_kept(self.first(), self.features(), &self.origins());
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
        let table = (self.write(on_progress))
            .map_err(|error| error.context(format_args!("cannot save {}", path.display())))?;
        if let Some(table) = table {
            self.read_as(table);
        }
        self.saved();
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
    fn write(&self, on_progress: OnProgress) -> Result<Option<TableLayout>> {
        let saving = self.saved_as()?;
        if self.has_new_shapes() {
            return Err(Error::new(
                "changed shapes cannot be saved into the file yet: save the features as a new file",
            ));
        }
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
                markup::rewrite(first, self.features(), &origins, new.path())?;
                report(on_progress, 1, 2)?;
                self.compare_by_name(new.path())?;
                return new.finish().map(|_| None);
            }
            Saving::Table => {
                report(on_progress, 0, 1)?;
                let new = NewFile::create_with(path, &[], &[], true)?;
                new.copy_from(path)?;
                let origins = self.origins();
                let table = table_writing::rewrite(first, self.features(), &origins, new.path())?;
                report(on_progress, 1, 2)?;
                self.compare_table(new.path(), &table)?;
                return new.finish().map(|_| Some(table));
            }
        };
        if file == LineFile::GeoPackage {
            refuse_unwritten_changes(path)?;
        }
        let new = NewFile::create_with(path, file.others(), &[], true)?;
        new.copy_from(path)?;
        self.update(file, new.path(), on_progress)?;
        self.compare(file, new.path())?;
        new.finish().map(|_| None)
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
        let same_values = same_columns
            && (0..now.len()).all(|row| {
                columns.clone().all(|column| {
                    back.entry(row, column).map(markup_text)
                        == now.entry(row, column).map(markup_text)
                })
            });
        let same_places = back.len() == now.len()
            && *back.corners == *now.corners
            && back.heights.len() == now.heights.len()
            && (back.heights.iter().zip(now.heights.iter()))
                .all(|(one, other)| one == other || (one.is_nan() && other.is_nan()))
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
        let shown = |features: &Features, row: usize, column: usize| {
            let entry = features.entry(row, column).map(markup_text);
            entry.filter(|text| !text.is_empty())
        };
        let with_values = |features: &Features| -> Vec<(String, usize)> {
            (0..features.info.columns.len())
                .filter(|&column| {
                    (0..features.len()).any(|row| shown(features, row, column).is_some())
                })
                .map(|column| (features.info.columns[column].name.clone(), column))
                .collect()
        };
        let mut ours = with_values(now);
        let mut theirs = with_values(&back);
        ours.sort();
        theirs.sort();
        let same_columns = ours.len() == theirs.len()
            && ours
                .iter()
                .zip(&theirs)
                .all(|(one, other)| one.0 == other.0);
        let same_values = same_columns
            && (ours.iter().zip(&theirs)).all(|(&(_, one), &(_, other))| {
                (0..now.len()).all(|row| shown(now, row, one) == shown(&back, row, other))
            });
        let same_corners =
            back.len() == now.len() && *back.ends == *now.ends && *back.corners == *now.corners;
        match same_corners && same_values {
            true => Ok(()),
            false => Err(Error::new(
                "the saved file does not hold the features as they are: it is not kept",
            )),
        }
    }

    /// Changes the columns and the features of a copy of the file.
    fn update(&self, file: LineFile, copy: &Path, on_progress: OnProgress) -> Result<()> {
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
        // GeoJSON leaves out what a feature has never been given, so a new column without values would be gone: it is
        // given empty values.
        let is_geojson = file == LineFile::GeoJson;
        let writes = |row: usize, column: usize| {
            self.differs(origins, row, Some(column))
                || (is_geojson && origins[column].is_none() && now.entry(row, column).is_none())
        };
        let columns = 0..now.info.columns.len();
        let changed: Vec<usize> = (0..now.len())
            .filter(|&row| columns.clone().any(|column| writes(row, column)))
            .collect();
        for (count, &row) in changed.iter().enumerate() {
            if count % BETWEEN_REPORTS == 0 {
                report(on_progress, count, changed.len())?;
            }
            let fid = (first.fid(row)).filter(|fid| *fid >= 0);
            let found = fid.and_then(|fid| layer.feature(fid as u64));
            let Some(mut feature) = found else {
                return Err(Error::new(format!(
                    "the file has no feature {} any more",
                    row + 1
                )));
            };
            // A value not changed is left as the file has it: a date or a list is read as a text.
            for column in columns.clone().filter(|&column| writes(row, column)) {
                match now.entry(row, column) {
                    None => feature.set_field_null(column)?,
                    Some(Entry::Text(text)) => feature.set_field_string(column, text)?,
                    Some(Entry::Whole(value)) => feature.set_field_integer64(column, value)?,
                    Some(Entry::Number(value)) => feature.set_field_double(column, value)?,
                }
            }
            layer.set_feature(feature).map_err(failed)?;
        }
        if is_package {
            in_transaction(&layer, gdal_sys::OGR_L_CommitTransaction)?;
        }
        dataset.close().map_err(failed)?;
        // Not every driver reports that the disk is full.
        engine::failure().map_or(Ok(()), Err)
    }

    /// Whether a feature has other values now than when it was read, in one column or in any.
    fn differs(&self, origins: &[Option<usize>], row: usize, column: Option<usize>) -> bool {
        let (first, now) = (self.first(), self.features());
        let mut columns = origins.iter().enumerate();
        columns.any(|(index, origin)| {
            column.is_none_or(|column| column == index)
                && match origin {
                    Some(original) => now.entry(row, index) != first.entry(row, *original),
                    None => now.entry(row, index).is_some(),
                }
        })
    }

    /// Reads the copy back, and checks that it holds the features as they are now.
    fn compare(&self, file: LineFile, copy: &Path) -> Result<()> {
        let now = self.features();
        let back = Features::open_layer(copy, now.info.layer.as_deref(), &mut |_| {
            ControlFlow::Continue(())
        })
        .map_err(|error| error.context("the saved file cannot be read back"))?;
        let is_shapefile = file == LineFile::Shapefile;
        let close = |one: f64, other: f64| (one - other).abs() <= CLOSE * one.abs().max(1.0);
        let same_corners = back.len() == now.len()
            && *back.ends == *now.ends
            && back.corners.len() == now.corners.len()
            && (back.corners.iter().zip(now.corners.iter()))
                .all(|(one, other)| close(one.0, other.0) && close(one.1, other.1));
        let same_columns = back.info.columns.len() == now.info.columns.len()
            && (back.info.columns.iter().zip(&now.info.columns)).all(|(back, now)| {
                back.name == now.name || (is_shapefile && now.name.starts_with(&back.name))
            });
        let columns = 0..now.info.columns.len();
        let same_values = same_columns
            && (0..now.len()).all(|row| {
                columns.clone().all(|column| {
                    match (back.entry(row, column), now.entry(row, column)) {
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
        match same_corners && same_values {
            true => Ok(()),
            false => Err(Error::new(
                "the saved file does not hold the features as they are: it is not kept",
            )),
        }
    }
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
