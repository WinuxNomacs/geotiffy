//! Saving edited features into the file they were read from, in its own format. A copy of the file is changed, read back and
//! compared, and only then takes its place.

use std::ffi::{CString, c_int};
use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::{FieldDefn, LayerAccess, OGRFieldType};
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};

use super::editing::modified;
use super::writing::{SHAPEFILE_NAME, SHAPEFILE_TEXT};
use super::{Entry, Features, Holds, VectorEditing, refuse_unwritten_changes, size_with_others};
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

impl VectorEditing {
    /// What saving into the file would not keep, each said in a sentence. An error when the file cannot be saved into.
    pub fn not_kept(&self) -> Result<Vec<String>> {
        let file = self.saved_as()?;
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

    /// Writes the edits into the file the features were read from. When it fails or is stopped, the file is as it was.
    pub fn save(&mut self, on_progress: OnProgress) -> Result<()> {
        let path = self.first().info.path.clone();
        self.write(on_progress)
            .map_err(|error| error.context(format_args!("cannot save {}", path.display())))?;
        self.saved();
        Ok(())
    }

    /// The kind of file that the edits are saved into.
    fn saved_as(&self) -> Result<LineFile> {
        let instead = "save the features as a GeoPackage, GeoJSON or Shapefile";
        match self.first().info.format {
            "GeoPackage" => Ok(LineFile::GeoPackage),
            "GeoJSON" => Ok(LineFile::GeoJson),
            "Shapefile" => Ok(LineFile::Shapefile),
            "DXF" => Err(Error::new(format!("a DXF file is only read: {instead}"))),
            "memory" => Err(Error::new(format!(
                "the features were not read from a file: {instead}"
            ))),
            format => Err(Error::new(format!(
                "edits cannot be saved into {format} yet: {instead}"
            ))),
        }
    }

    fn write(&self, on_progress: OnProgress) -> Result<()> {
        let file = self.saved_as()?;
        let first = self.first();
        let path = first.info.path.as_path();
        if size_with_others(path) != first.info.file_size || modified(path) != self.modified {
            return Err(Error::new(
                "something else changed it since it was read: open it again, and edit that",
            ));
        }
        if file == LineFile::GeoPackage {
            refuse_unwritten_changes(path)?;
        }
        let new = NewFile::create_with(path, file.others(), &[], true)?;
        new.copy_from(path)?;
        self.update(file, new.path(), on_progress)?;
        self.compare(file, new.path())?;
        new.finish()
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
        let changed: Vec<usize> = (0..now.len())
            .filter(|&row| self.differs(origins, row, None))
            .collect();
        for (count, &row) in changed.iter().enumerate() {
            if count % BETWEEN_REPORTS == 0 {
                report(on_progress, count, changed.len())?;
            }
            let fid = (first.fid(row)).filter(|fid| *fid >= 0);
            let found = fid.and_then(|fid| layer.feature(fid as u64));
            let Some(mut feature) = found else {
                return Err(Error::new(format!(
                    "the file has no feature {row} any more"
                )));
            };
            // A value not changed is left as the file has it: a date or a list is read as a text.
            for column in (0..now.info.columns.len())
                .filter(|&column| self.differs(origins, row, Some(column)))
            {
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
