//! `edit` for a file of points, lines or polygons: its values and columns, moving features and removing them.

use std::error::Error;
use std::path::Path;

use clap::Args;
use geotiffy_core::{Expression, Features, Holds, LineFile, PointTable, VectorEdit, VectorEditing};

use crate::convert::{Numeric, wrong};
use crate::output::{note, print};
use crate::progress::Progress;
use crate::table::HowToRead;

/// Changes to the values and columns of a file of points, lines or polygons, and to its features. They are made in this
/// order: names, columns that go, columns that come, values, features moved, then features removed.
#[derive(Args)]
pub struct ColumnEdits {
    /// For a file of points, lines or polygons: puts in a column what an expression gives for each feature, as in
    /// "depth=depth * 2" or "label=name || ' ' || id". A column that is not there is added, of the kind the expression
    /// gives. Can be given several times
    #[arg(long = "set", value_name = "COLUMN=EXPRESSION", value_parser = assignment)]
    set: Vec<(String, String)>,
    /// Which features --set and --move change, such as "kind = 'roof'". Without it, all of them
    #[arg(long = "where", value_name = "EXPRESSION")]
    expression: Option<String>,
    /// Moves features by so much east and north, in the units of the file's coordinate system (degrees in a GeoJSON), as
    /// in "10,-5"
    #[arg(long = "move", value_name = "DX,DY", allow_hyphen_values = true)]
    by: Option<Numeric<2>>,
    /// Removes the features for which an expression is true, such as "height < 2", once the values are set and the
    /// features moved
    #[arg(long, value_name = "EXPRESSION")]
    remove_where: Option<String>,
    /// Adds an empty column of texts, whole numbers or numbers, as in "note:text" or "count:whole". Can be given several
    /// times
    #[arg(long, value_name = "NAME:text|whole|number", value_parser = column_of_kind)]
    add_column: Vec<(String, Holds)>,
    /// Takes a column away. Can be given several times
    #[arg(long, value_name = "NAME")]
    remove_column: Vec<String>,
    /// Gives a column another name, as in "hgt=height". Can be given several times
    #[arg(long, value_name = "OLD=NEW", value_parser = assignment)]
    rename: Vec<(String, String)>,
    /// The layer of a GeoPackage, KML, KMZ or GPX file that holds several
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    #[command(flatten)]
    table: HowToRead,
}

fn assignment(text: &str) -> Result<(String, String), String> {
    (text.split_once('='))
        .map(|(name, text)| (name.trim().to_owned(), text.trim().to_owned()))
        .filter(|(name, _)| !name.is_empty())
        .ok_or_else(|| "it takes a name, '=' and what follows, such as depth=depth * 2".to_owned())
}

fn column_of_kind(text: &str) -> Result<(String, Holds), String> {
    let (name, kind) = (text.rsplit_once(':'))
        .ok_or_else(|| "it takes a name, ':' and a kind, such as note:text".to_owned())?;
    let holds = match kind.trim() {
        "text" => Holds::Text,
        "whole" => Holds::Whole,
        "number" => Holds::Number,
        other => return Err(format!("{other} is no kind: text, whole and number are")),
    };
    Ok((name.trim().to_owned(), holds))
}

impl ColumnEdits {
    /// Whether any of them is given, which makes the file one of features.
    pub fn are_given(&self) -> bool {
        !self.set.is_empty()
            || self.expression.is_some()
            || self.by.is_some()
            || self.remove_where.is_some()
            || !self.add_column.is_empty()
            || !self.remove_column.is_empty()
            || !self.rename.is_empty()
    }

    /// Whether any option is given that says how to read a file of features.
    pub fn say_how_to_read(&self) -> bool {
        self.layer.is_some() || self.table.is_given()
    }
}

/// Edits a file of features: into a new one, or into the file itself without `result`.
pub fn run(
    source: &Path,
    result: Option<&Path>,
    overwrite: bool,
    edits: &ColumnEdits,
) -> Result<(), Box<dyn Error>> {
    if edits.expression.is_some() && edits.set.is_empty() && edits.by.is_none() {
        wrong("--where says which features --set and --move change: give one of them");
    }
    // Before anything is read, since a mistake in them is quick to find.
    let parse = |text: &Option<String>, option: &str| {
        (text.as_deref().map(Expression::parse).transpose())
            .map_err(|mistake| format!("{option} is wrong {mistake}"))
    };
    let expression = parse(&edits.expression, "--where")?;
    let remove_where = parse(&edits.remove_where, "--remove-where")?;
    let saved_as = match result {
        Some(result) => Some(
            (LineFile::named(result).ok())
                .filter(|file| *file != LineFile::Dxf)
                .ok_or_else(|| {
                    format!(
                        "{}: its name must end in .gpkg, .geojson or .shp",
                        result.display()
                    )
                })?,
        ),
        None => None,
    };
    let features = match PointTable::is_named_so(source) {
        true => {
            if edits.layer.is_some() {
                return Err(
                    "--layer is for a file that holds several layers, which a table never does"
                        .into(),
                );
            }
            edits.table.read(source)?.0
        }
        false => {
            edits.table.refuse_for(source)?;
            let mut progress = Progress::new("Reading");
            Features::open_layer(source, edits.layer.as_deref(), &mut |done| {
                progress.update(done)
            })?
        }
    };
    let mut editing = VectorEditing::new(&features);
    drop(features);
    let mut done = Vec::new();
    let column = |editing: &VectorEditing, name: &str| {
        (editing.features().column_named(name))
            .ok_or_else(|| format!("there is no column \"{name}\""))
    };
    for (old, new) in &edits.rename {
        let column = column(&editing, old)?;
        let rename = VectorEdit::RenameColumn {
            column,
            name: new.clone(),
        };
        editing
            .edit(&rename)
            .map_err(|error| format!("--rename {old}={new}: {error}"))?;
        done.push(format!("the column \"{old}\" is \"{new}\" now"));
    }
    for name in &edits.remove_column {
        let column = column(&editing, name)?;
        editing.edit(&VectorEdit::RemoveColumn { column })?;
        done.push(format!("the column \"{name}\" is gone"));
    }
    for (name, holds) in &edits.add_column {
        let add = VectorEdit::AddColumn {
            name: name.clone(),
            holds: *holds,
        };
        editing
            .edit(&add)
            .map_err(|error| format!("--add-column {name}: {error}"))?;
        done.push(format!("the column \"{name}\" is added"));
    }
    // Over the columns as they are now, so that it can name those just added or renamed.
    let among = match &expression {
        Some(expression) => {
            let mut progress = Progress::new("Selecting");
            let features = editing.features();
            Some(features.select(expression, None, &mut |done| progress.update(done))?)
        }
        None => None,
    };
    for (column, expression) in &edits.set {
        let calculate = VectorEdit::Calculate {
            column: column.clone(),
            expression: expression.clone(),
            among: among.clone(),
        };
        let edited = (editing.edit(&calculate))
            .map_err(|error| format!("--set {column}={expression}: {error}"))?;
        done.push(format!(
            "{} set in \"{column}\"",
            features_count(edited.changed)
        ));
        if edited.rounded > 0 {
            done.push(format!(
                "{} rounded to whole numbers in \"{column}\"",
                numbers_count(edited.rounded)
            ));
        }
    }
    if let Some(Numeric([east, north])) = edits.by {
        let count = editing.features().len();
        let features = among.clone().unwrap_or_else(|| (0..count).collect());
        if !features.is_empty() {
            let by = (east, north);
            editing.edit(&VectorEdit::Move {
                features: features.clone(),
                by,
            })?;
        }
        done.push(format!(
            "{} moved by {east}, {north}",
            features_count(features.len())
        ));
    }
    // Over the features as they are now, so that it can name a value just set.
    if let Some(expression) = &remove_where {
        let mut progress = Progress::new("Selecting");
        let features = editing.features();
        let features = features.select(expression, None, &mut |done| progress.update(done))?;
        let count = features.len();
        if count > 0 {
            editing.edit(&VectorEdit::Remove { features })?;
        }
        done.push(format!("{} removed", features_count(count)));
    }
    match (result, saved_as) {
        (Some(result), Some(file)) => {
            for lost in editing.features().not_kept(file, None)? {
                note(lost);
            }
            let mut progress = Progress::new("Saving");
            let on_progress = &mut |done| progress.update(done);
            editing
                .features()
                .save(result, None, None, overwrite, on_progress)?;
        }
        _ if !editing.has_unsaved() => {
            done.push("the file holds all that already, so it stays as it is".to_owned());
        }
        _ => {
            for lost in editing.not_kept()? {
                note(lost);
            }
            let mut progress = Progress::new("Saving");
            editing.save(&mut |done| progress.update(done))?;
        }
    }
    let mut text = done.join("\n");
    text.push('\n');
    print(&text)
}

fn features_count(count: usize) -> String {
    match count {
        1 => "1 feature".to_owned(),
        count => format!("{count} features"),
    }
}

fn numbers_count(count: usize) -> String {
    match count {
        1 => "1 number".to_owned(),
        count => format!("{count} numbers"),
    }
}
