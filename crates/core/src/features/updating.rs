//! Saving edited features into the file they were read from, in its own format. A copy of the file is changed, read back and
//! compared, and only then takes its place.

use std::ffi::{CString, c_int};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use gdal::vector::{Feature, FieldDefn, LayerAccess, OGRFieldType, geometry_type_has_z};
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};

use super::editing::{modified, places};
use super::markup::Measured;
use super::mission;
use super::writing::{Naming, SHAPEFILE_NAME, SHAPEFILE_TEXT, layer_kind_of, written_names};
use super::{
    DecimalMark, Entry, Features, GeometryKind, Holds, Markup, PointTable, TableLayout,
    VectorEditing, markup, refuse_unwritten_changes, size_with_others, table_writing,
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

/// The size of a file and when it was last changed.
type Stamp = (u64, Option<SystemTime>);

/// That a layer of a file was saved, and what the file was like before and after. The other layers of it are still as they
/// were read, so their edits can be saved too.
struct LayerSaved {
    path: PathBuf,
    layer: String,
    before: Stamp,
    after: Stamp,
}

/// The layers saved while the program runs, the last ones only. It is held while a saved file takes its place, so that two
/// that are saved at once do not lose the edits of one.
static SAVED: Mutex<Vec<LayerSaved>> = Mutex::new(Vec::new());

const MOST_SAVED: usize = 1000;

fn stamp(path: &Path) -> Stamp {
    (size_with_others(path), modified(path))
}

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
            let others: Vec<String> = (now.info.columns.iter().zip(self.names_in(file)))
                .filter(|(column, written)| column.name != *written)
                .map(|(column, written)| {
                    format!(
                        "\"{}\" becomes \"{}\"",
                        printable(&column.name),
                        printable(&written)
                    )
                })
                .collect();
            if !others.is_empty() {
                lost.push(format!(
                    "a Shapefile names columns with at most {SHAPEFILE_NAME} letters, which differ in more than their case: {}",
                    others.join(", ")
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
            // Such a file with nothing in it is not one that can be read.
            "KML" | "KMZ" | "GPX" | "CSV" if self.features().is_empty() => {
                Err(Error::new(format!(
                    "{} holds no layer without features, so not all can be removed from it: {instead}",
                    match first.info.format {
                        "CSV" => "a table of points",
                        "GPX" => "a GPX file",
                        _ => "a KML file",
                    }
                )))
            }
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
        let before = self.check_unchanged(&SAVED.lock().unwrap_or_else(PoisonError::into_inner))?;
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
                self.finish(new, before)?;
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
                self.finish(new, before)?;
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
        self.finish(new, before)?;
        Ok(Written {
            table: None,
            numbers: Some(fids),
        })
    }

    /// Fails when the file is not as it was when the features were read, but for other layers of it that were saved here since.
    /// Returns what it is like.
    fn check_unchanged(&self, saved: &[LayerSaved]) -> Result<Stamp> {
        let info = &self.first().info;
        let now = stamp(&info.path);
        let mut known = (info.file_size, self.modified);
        for one in saved {
            let is_other = info.layer.as_ref().is_some_and(|own| *own != one.layer);
            if known != now && is_other && one.path == info.path && one.before == known {
                known = one.after;
            }
        }
        match known == now {
            true => Ok(now),
            false => Err(Error::new(
                "something else changed it since it was read: open it again, and edit that",
            )),
        }
    }

    /// Puts the new file in the place of the old one, unless that is no longer as it was `before`.
    fn finish(&self, new: NewFile, before: Stamp) -> Result<()> {
        let info = &self.first().info;
        let mut saved = SAVED.lock().unwrap_or_else(PoisonError::into_inner);
        if stamp(&info.path) != before {
            return Err(Error::new(
                "something else changed it while it was saved: save it again",
            ));
        }
        new.finish()?;
        if let Some(layer) = &info.layer {
            if saved.len() >= MOST_SAVED {
                saved.remove(0);
            }
            saved.push(LayerSaved {
                path: info.path.clone(),
                layer: layer.clone(),
                before,
                after: stamp(&info.path),
            });
        }
        Ok(())
    }

    /// Reads the copy of a table back as it is read now, and checks that it holds the features as they are, with their
    /// names when it has a header.
    fn compare_table(&self, copy: &Path, layout: &TableLayout) -> Result<()> {
        let now = self.features();
        let back = PointTable::read(copy)
            .and_then(|table| table.features(layout, &mut |_| ControlFlow::Continue(())))
            .map_err(|error| error.context("the saved file cannot be read back"))?;
        let places = places(&self.origins());
        let named = |column: usize| &back.info.columns[places[column]].name;
        let same_columns = back.info.columns.len() == now.info.columns.len()
            && (!layout.has_header
                || (now.info.columns.iter().enumerate())
                    .all(|(column, about)| *named(column) == about.name));
        let same_count = back.len() == now.len();
        if same_count && same_columns {
            for row in 0..now.len() {
                for (column, &place) in places.iter().enumerate() {
                    let held = |features: &Features, column: usize| {
                        let entry = features.entry(row, column).map(markup_text);
                        entry.filter(|text| !text.is_empty())
                    };
                    let (ours, theirs) = (held(now, column), held(&back, place));
                    if !same_text(ours.as_deref(), theirs.as_deref(), layout.decimal) {
                        return Err(not_the_same(now, (row, column), ours, theirs));
                    }
                }
            }
        }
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
        match same_places && same_columns {
            true => Ok(()),
            false => Err(Error::new(NOT_AS_THEY_ARE)),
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
        let same_corners = back.len() == now.len()
            && (0..now.len()).all(|row| back.shape_corners(row) == now.shape_corners(row));
        let (ours, theirs) = (with_values(now, true), with_values(&back, false));
        let same_names = ours
            .iter()
            .map(|it| &it.0)
            .eq(theirs.iter().map(|it| &it.0));
        if !(same_corners && same_names) {
            return Err(Error::new(NOT_AS_THEY_ARE));
        }
        for ((name, ours), (_, theirs)) in ours.iter().zip(&theirs) {
            for (row, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
                if !same_text(ours.as_deref(), theirs.as_deref(), DecimalMark::Point) {
                    return Err(not_held(name, row, ours.clone(), theirs.clone()));
                }
            }
        }
        Ok(())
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
        let places = places(origins);
        let names = self.names_in(file);
        for (index, (column, origin)) in now.info.columns.iter().zip(origins).enumerate() {
            let is_renamed = |original: &usize| first.info.columns[*original].name != column.name;
            if is_package && origin.as_ref().is_none_or(is_renamed) {
                refuse_own_name(&layer, &column.name)?;
            }
            match origin {
                Some(original) if is_renamed(original) => {
                    rename(&layer, places[index], &names[index], column.holds)?;
                }
                Some(_) => {}
                None => {
                    FieldDefn::new(&names[index], field_type(column.holds))?.add_to_layer(&layer)?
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
                    let entry = now.entry(row, column);
                    set_entry(&mut feature, places[column], entry, is_geojson)?;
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
                set_entry(&mut feature, places[column], now.entry(row, column), true)?;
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

    /// What the file calls each column, as they are now.
    fn names_in(&self, file: LineFile) -> Vec<String> {
        let (first, now) = (self.first(), self.features());
        let is_kept = |(name, origin): (&str, &Option<usize>)| {
            origin.is_some_and(|original| first.info.columns[original].name == name)
        };
        let names = now.info.columns.iter().map(|it| it.name.as_str());
        let kept: Vec<bool> = names.clone().zip(&self.origins()).map(is_kept).collect();
        written_names(Naming::of(file), &names.collect::<Vec<_>>(), &kept)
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
        if back.len() != order.len() {
            return Err(Error::new(NOT_AS_THEY_ARE));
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
        let (origins, names) = (self.origins(), self.names_in(file));
        let places = places(&origins);
        // One that the file had already may have been cut short when it was made.
        let is_named = |column: usize| {
            let name = &back.info.columns[places[column]].name;
            *name == names[column] || (is_shapefile && origins[column].is_some())
        };
        let same_columns =
            back.info.columns.len() == now.info.columns.len() && (0..names.len()).all(is_named);
        if !(same_corners && same_columns) {
            return Err(Error::new(NOT_AS_THEY_ARE));
        }
        for (at, &row) in order.iter().enumerate() {
            for (column, &place) in places.iter().enumerate() {
                let (theirs, ours) = (back.entry(at, place), now.entry(row, column));
                let is_same = match (theirs, ours) {
                    (None, None) => true,
                    // A Shapefile fills its texts up with spaces.
                    (Some(Entry::Text(back)), Some(Entry::Text(now))) if is_shapefile => {
                        let now = now.trim_end();
                        back.trim_end() == now
                            || (now.len() > SHAPEFILE_TEXT && now.starts_with(back))
                    }
                    (None, Some(Entry::Text(now))) => is_shapefile && now.trim_end().is_empty(),
                    (Some(Entry::Text(back)), Some(Entry::Text(now))) => back == now,
                    (Some(back), Some(now)) => match (number(back), number(now)) {
                        (Some(back), Some(now)) => close(back, now),
                        _ => false,
                    },
                    _ => false,
                };
                if !is_same {
                    let (ours, theirs) = (ours.map(markup_text), theirs.map(markup_text));
                    return Err(not_the_same(now, (row, column), ours, theirs));
                }
            }
        }
        let mut fids = vec![-1; now.len()];
        for (at, &row) in order.iter().enumerate() {
            fids[row] = back.fid(at).unwrap_or(-1);
        }
        Ok(fids)
    }
}

const NOT_AS_THEY_ARE: &str =
    "the saved file does not hold the features as they are: it is not kept";

/// Says which value the saved file does not hold as it is.
fn not_the_same(
    now: &Features,
    (row, column): (usize, usize),
    ours: Option<String>,
    theirs: Option<String>,
) -> Error {
    not_held(&now.info.columns[column].name, row, ours, theirs)
}

fn not_held(name: &str, row: usize, ours: Option<String>, theirs: Option<String>) -> Error {
    let quoted =
        |it: Option<String>| it.map_or("nothing".into(), |it| format!("\"{}\"", printable(&it)));
    Error::new(format!(
        "feature {} has {} in the column \"{}\", which the file would hold as {}: it is not saved",
        row + 1,
        quoted(ours),
        printable(name),
        quoted(theirs)
    ))
}

/// Whether two texts of a file of text say the same: "1.50" is read as the number 1.5, and the file has what was typed.
fn same_text(one: Option<&str>, other: Option<&str>, decimal: DecimalMark) -> bool {
    let value = |text: &str| -> Option<f64> {
        match decimal {
            DecimalMark::Point => text.parse().ok(),
            DecimalMark::Comma => text.replace(',', ".").parse().ok(),
        }
    };
    match (one, other) {
        (Some(one), Some(other)) => {
            one == other || value(one).is_some_and(|it| Some(it) == value(other))
        }
        (one, other) => one == other,
    }
}

/// Fails when a GeoPackage has a column of its own of this name, for the numbers of the features or for their shapes.
fn refuse_own_name(layer: &gdal::vector::Layer, name: &str) -> Result<()> {
    // SAFETY: the handle belongs to the layer, which outlives the calls, and so do the texts, which end with a zero.
    let own = unsafe {
        [
            gdal_sys::OGR_L_GetFIDColumn(layer.c_layer()),
            gdal_sys::OGR_L_GetGeometryColumn(layer.c_layer()),
        ]
        .map(|text| match text.is_null() {
            true => String::new(),
            false => std::ffi::CStr::from_ptr(text)
                .to_string_lossy()
                .into_owned(),
        })
    };
    match own.iter().any(|own| own.eq_ignore_ascii_case(name)) {
        true => Err(Error::new(format!(
            "the file has a column \"{}\" of its own, for the {}: give yours another name",
            printable(name),
            match own[0].eq_ignore_ascii_case(name) {
                true => "numbers of the features",
                false => "shapes",
            }
        ))),
        false => Ok(()),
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
