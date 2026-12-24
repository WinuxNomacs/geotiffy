//! Edits written into a table of text. Rows that did not change are copied as they are, and so is everything between them;
//! the others are written anew with the separator, quotes and decimal mark of the file.

use std::path::Path;

use super::points::{PointTable, Rows, number};
use super::updating::described;
use super::{
    DecimalMark, Entry, FeatureCorner, Features, GeometryKind, Separator, TableLayout, is_a_place,
};
use crate::error::{Error, Result, printable};

/// What the edits do to the columns of the file.
struct Plan {
    /// The columns of the file, all of them, and the number of the first that edits add.
    count: usize,
    /// For each column of the features as they were read, which column of the file it is.
    kept: Vec<usize>,
    /// The columns of the file that go.
    gone: Vec<usize>,
    /// The columns of the edits that are new, which come last.
    new: Vec<usize>,
    /// Whether every row is written anew, since a column goes or comes.
    is_reshaped: bool,
}

fn plan(
    table: &PointTable,
    layout: &TableLayout,
    first: &Features,
    now: &Features,
    origins: &[Option<usize>],
) -> Result<Plan> {
    let (_, count, kept) = table.shape(layout)?;
    if kept.len() != first.info.columns.len() {
        return Err(Error::new("it changed while it was read"));
    }
    let gone: Vec<usize> = (0..kept.len())
        .filter(|original| !origins.contains(&Some(*original)))
        .map(|original| kept[original])
        .collect();
    let new: Vec<usize> = (0..now.info.columns.len())
        .filter(|&column| origins[column].is_none())
        .collect();
    let is_reshaped = !gone.is_empty() || !new.is_empty();
    Ok(Plan {
        count,
        kept,
        gone,
        new,
        is_reshaped,
    })
}

/// Checks that each feature whose place changed, or that is new, is a point a row can hold. Returns whether one has a
/// height.
fn check(first: &Features, now: &Features, sources: &[Option<usize>]) -> Result<bool> {
    let mut has_height = false;
    for (row, source) in sources.iter().enumerate() {
        let shapes = now.shape_corners(row);
        if source.is_some_and(|source| first.shape_corners(source) == shapes) {
            continue;
        }
        let shape = now.geometry_kind(row);
        if shape != GeometryKind::Point {
            return Err(Error::new(format!(
                "a row of a table is one point, and feature {} is {}: save the features as a new file instead",
                row + 1,
                described(shape)
            )));
        }
        let corner = point_of(&shapes);
        if corner.above_ground.is_finite() {
            return Err(Error::new(format!(
                "a table holds no heights above the ground, and feature {} has one: save the features as a new file instead",
                row + 1
            )));
        }
        has_height |= corner.height.is_finite();
    }
    Ok(has_height)
}

/// The corner of a feature that is one point.
fn point_of(shapes: &[super::ShapeCorners]) -> FeatureCorner {
    let corner = shapes
        .first()
        .and_then(|shape| shape.rings.first()?.first());
    corner
        .copied()
        .unwrap_or(FeatureCorner::at(f64::NAN, f64::NAN))
}

/// What saving the edits into the file would not keep, each said in a sentence. An error when they cannot be saved into it.
pub(super) fn not_kept(
    first: &Features,
    now: &Features,
    origins: &[Option<usize>],
    sources: &[Option<usize>],
) -> Result<Vec<String>> {
    let layout = layout_of(first)?;
    let table = PointTable::read(&first.info.path)?;
    plan(&table, layout, first, now, origins)?;
    let has_height = check(first, now, sources)?;
    let mut lost = Vec::new();
    if has_height && layout.height.is_none() {
        lost.push(
            "this table has no column of heights: those given to points are not kept".to_owned(),
        );
    }
    if let Some(encoding) = table.written_in {
        lost.push(format!(
            "it is written in {encoding}, and is saved in UTF-8"
        ));
    }
    if !layout.has_header {
        let named: Vec<String> = (origins.iter().enumerate())
            .filter(|&(column, origin)| {
                origin.is_none_or(|original| {
                    first.info.columns[original].name != now.info.columns[column].name
                })
            })
            .map(|(column, _)| format!("\"{}\"", printable(&now.info.columns[column].name)))
            .collect();
        if !named.is_empty() {
            lost.push(format!(
                "a table without a header keeps no names of columns: {} {} not kept",
                named.join(", "),
                if named.len() == 1 { "is" } else { "are" }
            ));
        }
    }
    Ok(lost)
}

fn layout_of(first: &Features) -> Result<&TableLayout> {
    (first.info.table.as_ref()).ok_or_else(|| Error::new("it was not read as a table"))
}

/// Writes the table that the features were read from, with the edits, to `result`. Returns how it is read now, since the
/// columns of the place move when columns before them go. `sources` says which feature of the file each one is now; a new
/// one goes in a row of its own beside the feature before it (or else after it), so the file keeps the order of the edits.
pub(super) fn rewrite(
    first: &Features,
    now: &Features,
    origins: &[Option<usize>],
    sources: &[Option<usize>],
    result: &Path,
) -> Result<TableLayout> {
    let layout = layout_of(first)?;
    let table = PointTable::read(&first.info.path)?;
    let plan = plan(&table, layout, first, now, origins)?;
    check(first, now, sources)?;
    // Each feature of the file, by the one it is now.
    let mut now_of = vec![None; first.len()];
    let mut last = None;
    for (row, source) in sources.iter().enumerate() {
        let Some(source) = *source else {
            continue;
        };
        if last.is_some_and(|last| source <= last) {
            return Err(Error::new(
                "its rows would change their order, which is not written",
            ));
        }
        now_of[source] = Some(row);
        last = Some(source);
    }
    // The new features after each feature of the file, and those before the first.
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); first.len()];
    let mut before_first = Vec::new();
    for (row, source) in sources.iter().enumerate() {
        if source.is_some() {
            continue;
        }
        match sources[..row].iter().rev().find_map(|it| *it) {
            Some(earlier) => after[earlier].push(row),
            None if sources.iter().any(Option::is_some) => before_first.push(row),
            None => after[first.len() - 1].push(row),
        }
    }
    let places = [Some(layout.east), Some(layout.north), layout.height];
    let mut rows = Rows::new(&table.text, layout.separator);
    let mark = &table.text[..table.text.len() - rows.text.len()];
    let line_end = match rows.text.contains("\r\n") {
        true => "\r\n",
        false => "\n",
    };
    let new_row = |row: usize| {
        let mut fields = Vec::new();
        for (column, origin) in origins.iter().enumerate() {
            if let Some(original) = *origin {
                put(
                    &mut fields,
                    plan.kept[original],
                    text_of(now.entry(row, column), layout.decimal),
                );
            }
        }
        place(
            &mut fields,
            &places,
            &point_of(&now.shape_corners(row)),
            layout.decimal,
        );
        let new = (plan.new.iter()).map(|&column| text_of(now.entry(row, column), layout.decimal));
        joined(&reshaped(&plan, fields, new.collect()), layout.separator)
    };
    let mut written = String::with_capacity(table.text.len());
    written.push_str(mark);
    let mut copied = 0;
    let mut fields = Vec::new();
    let mut is_first = true;
    let mut feature = 0;
    while rows.next(&mut fields).is_some() {
        let mut fields: Vec<String> = fields.iter().map(|field| field.to_string()).collect();
        let mut source = None;
        let anew = if std::mem::take(&mut is_first) && layout.has_header {
            let renamed: Vec<(usize, &str)> = (origins.iter().enumerate())
                .filter_map(|(column, origin)| {
                    let name = now.info.columns[column].name.as_str();
                    let original = (*origin).filter(|&it| first.info.columns[it].name != name)?;
                    Some((plan.kept[original], name))
                })
                .collect();
            (plan.is_reshaped || !renamed.is_empty()).then(|| {
                for &(at, name) in &renamed {
                    put(&mut fields, at, name.to_owned());
                }
                let new = plan
                    .new
                    .iter()
                    .map(|&column| now.info.columns[column].name.clone());
                reshaped(&plan, fields, new.collect())
            })
        } else {
            let read = |column: Option<usize>| number(fields.get(column?)?, layout.decimal);
            let place_read = read(places[0])
                .zip(read(places[1]))
                .filter(|it| is_a_place(*it));
            match place_read {
                // A row without a place is no feature, and changes only with the columns.
                None => plan.is_reshaped.then(|| {
                    let empty = vec![String::new(); plan.new.len()];
                    reshaped(&plan, fields, empty)
                }),
                Some(_) => {
                    let origin = feature;
                    feature += 1;
                    if origin >= first.len() {
                        return Err(Error::new("it changed while it was read"));
                    }
                    source = Some(origin);
                    match now_of[origin] {
                        None => None,
                        Some(row) => {
                            let mut is_changed = plan.is_reshaped;
                            for (column, original) in origins.iter().enumerate() {
                                let Some(original) = *original else {
                                    continue;
                                };
                                let value = now.entry(row, column);
                                if value != first.entry(origin, original) {
                                    put(
                                        &mut fields,
                                        plan.kept[original],
                                        text_of(value, layout.decimal),
                                    );
                                    is_changed = true;
                                }
                            }
                            let shapes = now.shape_corners(row);
                            if shapes != first.shape_corners(origin) {
                                place(&mut fields, &places, &point_of(&shapes), layout.decimal);
                                is_changed = true;
                            }
                            is_changed.then(|| {
                                let new = plan
                                    .new
                                    .iter()
                                    .map(|&column| text_of(now.entry(row, column), layout.decimal));
                                reshaped(&plan, fields, new.collect())
                            })
                        }
                    }
                }
            }
        };
        let Some(origin) = source else {
            if let Some(fields) = anew {
                written.push_str(&rows.text[copied..rows.row.start]);
                written.push_str(&joined(&fields, layout.separator));
                copied = rows.row.end;
            }
            continue;
        };
        if origin == 0 {
            written.push_str(&rows.text[copied..rows.row.start]);
            copied = rows.row.start;
            for &row in &before_first {
                written.push_str(&new_row(row));
                written.push_str(line_end);
            }
        }
        written.push_str(&rows.text[copied..rows.row.start]);
        let added = after[origin].iter().map(|&row| new_row(row));
        match now_of[origin] {
            // It goes with the end of its line, and new rows take its place.
            None => {
                let rest = &rows.text[rows.row.end..];
                let ending = match () {
                    _ if rest.starts_with("\r\n") => 2,
                    _ if rest.starts_with(['\n', '\r']) => 1,
                    _ => 0,
                };
                for row in added {
                    written.push_str(&row);
                    written.push_str(line_end);
                }
                copied = rows.row.end + ending;
            }
            Some(_) => {
                match anew {
                    Some(fields) => written.push_str(&joined(&fields, layout.separator)),
                    None => written.push_str(&rows.text[rows.row.clone()]),
                }
                for row in added {
                    written.push_str(line_end);
                    written.push_str(&row);
                }
                copied = rows.row.end;
            }
        }
    }
    if feature != first.len() {
        return Err(Error::new("it changed while it was read"));
    }
    written.push_str(&rows.text[copied..]);
    std::fs::write(result, written).map_err(|error| Error::new(error.to_string()))?;
    let moved = |column: usize| column - plan.gone.iter().filter(|&&gone| gone < column).count();
    Ok(TableLayout {
        east: moved(layout.east),
        north: moved(layout.north),
        height: layout.height.map(moved),
        ..layout.clone()
    })
}

/// Puts the place of a point in the columns of the place: east, north, and the height when the table has a column for it.
fn place(
    fields: &mut Vec<String>,
    places: &[Option<usize>; 3],
    corner: &FeatureCorner,
    decimal: DecimalMark,
) {
    let values = [corner.x, corner.y, corner.height];
    for (column, value) in places.iter().zip(values) {
        if let Some(column) = *column {
            let field = (value.is_finite()).then(|| text_of(Some(Entry::Number(value)), decimal));
            put(fields, column, field.unwrap_or_default());
        }
    }
}

/// Puts a field in its place, with empty ones before it when the row is shorter.
fn put(fields: &mut Vec<String>, at: usize, field: String) {
    if fields.len() <= at {
        fields.resize(at + 1, String::new());
    }
    fields[at] = field;
}

/// The fields of a row without the columns that go, and with the new ones after the others.
fn reshaped(plan: &Plan, mut fields: Vec<String>, new: Vec<String>) -> Vec<String> {
    if new.is_empty() && plan.gone.is_empty() {
        return fields;
    }
    if !new.is_empty() && fields.len() < plan.count {
        fields.resize(plan.count, String::new());
    }
    // Fields beyond those of the table stay after the new ones, where no column reads them.
    let beyond = fields.split_off(plan.count.min(fields.len()));
    let mut kept: Vec<String> = (fields.into_iter().enumerate())
        .filter(|(at, _)| !plan.gone.contains(at))
        .map(|(_, field)| field)
        .collect();
    kept.extend(new);
    kept.extend(beyond);
    // A row ends with its last field that holds something.
    while kept.last().is_some_and(String::is_empty) {
        kept.pop();
    }
    kept
}

/// A value as a field, with the decimal mark of the file.
fn text_of(entry: Option<Entry>, decimal: DecimalMark) -> String {
    match entry {
        None => String::new(),
        Some(Entry::Text(text)) => text.to_owned(),
        Some(Entry::Whole(value)) => value.to_string(),
        Some(Entry::Number(value)) => match decimal {
            DecimalMark::Point => value.to_string(),
            DecimalMark::Comma => value.to_string().replace('.', ","),
        },
    }
}

/// The fields of a row as a line, each in quotes that needs them.
fn joined(fields: &[String], separator: Separator) -> String {
    let between = match separator {
        Separator::Comma => ",",
        Separator::Semicolon => ";",
        Separator::Tab => "\t",
        Separator::Spaces => " ",
    };
    let field = |field: &String| {
        let needs_quotes = field.contains(['"', '\n', '\r'])
            || field.starts_with([' ', '\t'])
            || field.ends_with([' ', '\t'])
            || match separator {
                Separator::Spaces => field.is_empty() || field.contains([' ', '\t']),
                _ => field.contains(between),
            };
        match needs_quotes {
            true => format!("\"{}\"", field.replace('"', "\"\"")),
            false => field.clone(),
        }
    };
    let fields: Vec<String> = fields.iter().map(field).collect();
    fields.join(between)
}
