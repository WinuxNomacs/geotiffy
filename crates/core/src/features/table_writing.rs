//! Edits written into a table of text. Rows that did not change are copied as they are, and so is everything between them;
//! the others are written anew with the separator, quotes and decimal mark of the file.

use std::path::Path;

use super::points::{PointTable, Rows, number};
use super::{DecimalMark, Entry, Features, Separator, TableLayout, is_a_place};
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

/// What saving the edits into the file would not keep, each said in a sentence. An error when they cannot be saved into it.
pub(super) fn not_kept(
    first: &Features,
    now: &Features,
    origins: &[Option<usize>],
) -> Result<Vec<String>> {
    let layout = layout_of(first)?;
    let table = PointTable::read(&first.info.path)?;
    plan(&table, layout, first, now, origins)?;
    let mut lost = Vec::new();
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
/// columns of the place move when columns before them go.
pub(super) fn rewrite(
    first: &Features,
    now: &Features,
    origins: &[Option<usize>],
    result: &Path,
) -> Result<TableLayout> {
    let layout = layout_of(first)?;
    let table = PointTable::read(&first.info.path)?;
    let plan = plan(&table, layout, first, now, origins)?;
    let places = [Some(layout.east), Some(layout.north), layout.height];
    let mut rows = Rows::new(&table.text, layout.separator);
    let mark = &table.text[..table.text.len() - rows.text.len()];
    let mut written = String::with_capacity(table.text.len());
    written.push_str(mark);
    let mut copied = 0;
    let mut fields = Vec::new();
    let mut is_first = true;
    let mut feature = 0;
    while rows.next(&mut fields).is_some() {
        let mut fields: Vec<String> = fields.iter().map(|field| field.to_string()).collect();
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
            let place = read(places[0])
                .zip(read(places[1]))
                .filter(|it| is_a_place(*it));
            match place {
                // A row without a place is no feature, and changes only with the columns.
                None => plan.is_reshaped.then(|| {
                    let empty = vec![String::new(); plan.new.len()];
                    reshaped(&plan, fields, empty)
                }),
                Some(_) => {
                    let row = feature;
                    feature += 1;
                    if row >= first.len() {
                        return Err(Error::new("it changed while it was read"));
                    }
                    let mut is_changed = plan.is_reshaped;
                    for (column, origin) in origins.iter().enumerate() {
                        let Some(original) = *origin else {
                            continue;
                        };
                        let value = now.entry(row, column);
                        if value != first.entry(row, original) {
                            put(
                                &mut fields,
                                plan.kept[original],
                                text_of(value, layout.decimal),
                            );
                            is_changed = true;
                        }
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
        };
        if let Some(fields) = anew {
            written.push_str(&rows.text[copied..rows.row.start]);
            written.push_str(&joined(&fields, layout.separator));
            copied = rows.row.end;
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
