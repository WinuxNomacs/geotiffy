//! Changing the values and the columns of features step by step, and taking the steps back. A file is only written when they
//! are saved.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use super::{Column, Entries, Features, Holds, MOST_COLUMNS, MOST_MEMORY, MOST_SHARED, Shared};
use crate::error::{Error, Result, printable};
use crate::expression::{Expression, Kind, Value};

mod shaping;

pub(crate) use shaping::{Added, MadeFeature, PairedFeature};
pub use shaping::{FeatureCorner, NewFeature, ShapeCorners};

/// How long the name of a column may be, in bytes. GeoPackages hold longer ones, but no one types them.
const LONGEST_NAME: usize = 255;

/// A change to the values or the columns of features.
#[derive(Debug, Clone, PartialEq)]
pub enum VectorEdit {
    /// Gives features, those `among` (counted from 0) or all, what an expression gives for each, in the column of that name.
    /// A column is added when none has the name, of the kind the expression gives.
    Calculate {
        column: String,
        expression: String,
        among: Option<Vec<usize>>,
    },
    /// Puts a value, written as the table shows it, in a column of one feature. An empty text leaves it empty.
    Set {
        feature: usize,
        column: usize,
        value: String,
    },
    AddColumn {
        name: String,
        holds: Holds,
    },
    RemoveColumn {
        column: usize,
    },
    RenameColumn {
        column: usize,
        name: String,
    },
    /// Gives features, counted from 0, other shapes: all of each, in the coordinates of the file.
    Reshape {
        features: Vec<(usize, Vec<ShapeCorners>)>,
    },
    /// Moves features by so much east and north, in the units of the file.
    Move {
        features: Vec<usize>,
        by: (f64, f64),
    },
    /// Adds features after the others.
    Add {
        features: Vec<NewFeature>,
    },
    Remove {
        features: Vec<usize>,
    },
    /// Makes features one, with the shapes of all and the values of the first, which keeps its place.
    Merge {
        features: Vec<usize>,
    },
}

/// What an edit did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VectorEdited {
    /// The features whose values changed.
    pub changed: usize,
    /// Numbers with a fraction put in a column of whole numbers, which were rounded.
    pub rounded: usize,
    /// Whether anything is different now. If not, there is no step to undo.
    pub is_different: bool,
}

/// The edits to the features of one layer, until they are given up.
pub struct VectorEditing {
    /// As they were read.
    first: Features,
    now: Features,
    steps: Vec<Step>,
    /// How many of the steps count. The others were undone.
    at: usize,
    /// How many of the steps the file holds. `None` when it holds steps that were undone and then replaced.
    saved_at: Option<usize>,
    /// What each column is called while it is edited, whatever its name and place. They are never given again.
    ids: Vec<u32>,
    /// Those of the columns of `first`.
    first_ids: Vec<u32>,
    /// The one a new column gets.
    next_id: u32,
    /// What each feature is called while it is edited, whatever its place. They are never given again.
    features: Vec<u32>,
    /// Those of the features of `first`.
    first_features: Vec<u32>,
    /// The one a new feature gets.
    next_feature: u32,
    /// When the file was last changed, as it was when editing began or it was last saved.
    pub(super) modified: Option<SystemTime>,
}

enum Step {
    /// Values put in a column: the features, and what each had before and has after.
    Values {
        column: usize,
        rows: Vec<u32>,
        old: Entries,
        new: Entries,
    },
    /// Columns added, removed or renamed.
    Columns { before: Layout, after: Layout },
    /// Whole features taken out at their rows before, and others put in at their rows after.
    Rows {
        out: Vec<(u32, shaping::Piece)>,
        put: Vec<(u32, shaping::Piece)>,
    },
}

/// The columns, with what the features have in each.
#[derive(Clone)]
struct Layout {
    columns: Vec<Column>,
    entries: Vec<Shared<Entries>>,
    ids: Vec<u32>,
}

impl VectorEditing {
    /// Starts to edit features. They stay as they are: the edits change a copy.
    pub fn new(features: &Features) -> Self {
        // There are at most MOST_COLUMNS.
        let columns = features.info.columns.len() as u32;
        // There are at most so many, by the memory they take.
        let count = features.len() as u32;
        VectorEditing {
            first: features.clone(),
            now: features.clone(),
            steps: Vec::new(),
            at: 0,
            saved_at: Some(0),
            ids: (0..columns).collect(),
            first_ids: (0..columns).collect(),
            next_id: columns,
            features: (0..count).collect(),
            first_features: (0..count).collect(),
            next_feature: count,
            modified: modified(&features.info.path),
        }
    }

    /// For each column, which column of the features as they were read (or last saved) it was, if any.
    pub(super) fn origins(&self) -> Vec<Option<usize>> {
        let first = |id: &u32| self.first_ids.iter().position(|it| it == id);
        self.ids.iter().map(first).collect()
    }

    /// For each feature, which feature of those as they were read (or last saved) it was, if any.
    pub(super) fn feature_origins(&self) -> Vec<Option<usize>> {
        let mut first: Vec<(u32, usize)> = (self.first_features.iter().copied()).zip(0..).collect();
        first.sort_unstable();
        let find =
            |id: &u32| (first.binary_search_by_key(id, |it| it.0).ok()).map(|at| first[at].1);
        self.features.iter().map(find).collect()
    }

    /// The features with the edits. A copy of them costs little.
    pub fn features(&self) -> &Features {
        &self.now
    }

    /// The features as they were read.
    pub(crate) fn first(&self) -> &Features {
        &self.first
    }

    pub fn can_undo(&self) -> bool {
        self.at > 0
    }

    pub fn can_redo(&self) -> bool {
        self.at < self.steps.len()
    }

    /// Whether saving would change the file.
    pub fn has_unsaved(&self) -> bool {
        self.saved_at != Some(self.at)
    }

    /// From now on the table is read so, since columns before those of the place went.
    pub(super) fn read_as(&mut self, table: super::TableLayout) {
        self.now.info.table = Some(table);
    }

    /// From now on the file holds the features as they are, with these numbers of GDAL's, one for each feature.
    pub(super) fn saved_with_numbers(&mut self, fids: Vec<i64>) {
        self.now.fids = fids.into();
        self.saved();
    }

    /// From now on the file holds the features as they are.
    pub(super) fn saved(&mut self) {
        self.saved_at = Some(self.at);
        let places = places(&self.origins());
        self.first = self.now.clone();
        self.first_ids = self.ids.clone();
        // In the order that the file has them in, which is another when a column came back that the file had lost.
        for (column, &place) in places.iter().enumerate() {
            self.first.info.columns[place] = self.now.info.columns[column].clone();
            self.first.entries[place] = self.now.entries[column].clone();
            self.first_ids[place] = self.ids[column];
        }
        self.first_features = self.features.clone();
        self.modified = modified(&self.now.info.path);
        let file_size = super::size_with_others(&self.now.info.path);
        self.first.info.file_size = file_size;
        self.now.info.file_size = file_size;
    }

    /// Takes the last edit back. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        if !self.can_undo() {
            return false;
        }
        self.at -= 1;
        let layout = match &self.steps[self.at] {
            Step::Values {
                column, rows, old, ..
            } => {
                put(&mut self.now.entries[*column], rows, old);
                None
            }
            Step::Columns { before, .. } => Some(before.clone()),
            Step::Rows { out, put } => {
                let (put, out) = (put.clone(), out.clone());
                self.swap(&put, &out);
                None
            }
        };
        if let Some(layout) = layout {
            self.lay_out(layout);
        }
        true
    }

    /// Makes the last edit again that was taken back. Returns whether there was one.
    pub fn redo(&mut self) -> bool {
        if !self.can_redo() {
            return false;
        }
        let layout = match &self.steps[self.at] {
            Step::Values {
                column, rows, new, ..
            } => {
                put(&mut self.now.entries[*column], rows, new);
                None
            }
            Step::Columns { after, .. } => Some(after.clone()),
            Step::Rows { out, put } => {
                let (out, put) = (out.clone(), put.clone());
                self.swap(&out, &put);
                None
            }
        };
        if let Some(layout) = layout {
            self.lay_out(layout);
        }
        self.at += 1;
        true
    }

    /// Changes values or columns. When it fails, everything is as it was.
    pub fn edit(&mut self, edit: &VectorEdit) -> Result<VectorEdited> {
        let (step, edited) = match edit {
            VectorEdit::Calculate {
                column,
                expression,
                among,
            } => self.calculate(column, expression, among.as_deref())?,
            VectorEdit::Set {
                feature,
                column,
                value,
            } => self.set(*feature, *column, value)?,
            VectorEdit::AddColumn { name, holds } => {
                self.check_name(name, None)?;
                self.check_memory(self.now.len() * Entries::per_row(*holds))?;
                let mut after = self.layout();
                (after.columns).push(Column::new(name.clone(), *holds));
                after
                    .entries
                    .push(Entries::empty(*holds, self.now.len()).into());
                after.ids.push(self.next_id);
                (Some(self.columns_step(after)), VectorEdited::default())
            }
            VectorEdit::RemoveColumn { column } => {
                self.check_column(*column)?;
                let mut after = self.layout();
                after.columns.remove(*column);
                after.entries.remove(*column);
                after.ids.remove(*column);
                (Some(self.columns_step(after)), VectorEdited::default())
            }
            VectorEdit::Reshape { features } => self.reshape(features)?,
            VectorEdit::Move { features, by } => self.shift(features, *by)?,
            VectorEdit::Add { features } => self.add(features)?,
            VectorEdit::Remove { features } => self.remove(features)?,
            VectorEdit::Merge { features } => self.merge(features)?,
            VectorEdit::RenameColumn { column, name } => {
                self.check_column(*column)?;
                let is_same = self.now.info.columns[*column].name == *name;
                self.check_name(name, Some(*column))?;
                let mut after = self.layout();
                after.columns[*column].name = name.clone();
                (
                    (!is_same).then(|| self.columns_step(after)),
                    VectorEdited::default(),
                )
            }
        };
        let Some(step) = step else {
            return Ok(edited);
        };
        match &step {
            Step::Values {
                column, rows, new, ..
            } => put(&mut self.now.entries[*column], rows, new),
            Step::Columns { after, .. } => self.lay_out(after.clone()),
            Step::Rows { out, put } => {
                let (out, put) = (out.clone(), put.clone());
                self.swap(&out, &put);
            }
        }
        self.steps.truncate(self.at);
        if self.saved_at.is_some_and(|saved| saved > self.at) {
            self.saved_at = None;
        }
        self.steps.push(step);
        self.at += 1;
        Ok(VectorEdited {
            is_different: true,
            ..edited
        })
    }

    fn calculate(
        &self,
        name: &str,
        text: &str,
        among: Option<&[usize]>,
    ) -> Result<(Option<Step>, VectorEdited)> {
        let features = &self.now;
        let expression = Expression::parse(text)
            .map_err(|mistake| Error::new(format!("the expression is wrong {mistake}")))?;
        let bound = expression.bind(features)?;
        let target = find_column(&features.info.columns, name);
        let holds = match target {
            Some(column) => features.info.columns[column].holds,
            None => {
                self.check_name(name, None)?;
                match bound.kind() {
                    Kind::Number => Holds::Number,
                    Kind::Text | Kind::Null => Holds::Text,
                    Kind::Truth => return Err(truth_into_column()),
                }
            }
        };
        match (holds, bound.kind()) {
            (_, Kind::Null) | (Holds::Text, Kind::Number | Kind::Text) => {}
            (Holds::Whole | Holds::Number, Kind::Number) => {}
            (_, Kind::Truth) => return Err(truth_into_column()),
            (_, Kind::Text) => {
                return Err(Error::new(format!(
                    "the expression gives a text, and the column \"{}\" holds numbers",
                    printable(name)
                )));
            }
        }
        if let Some(beyond) =
            among.and_then(|among| among.iter().find(|&&row| row >= features.len()))
        {
            return Err(Error::new(format!(
                "there is no feature {beyond}: there are {}",
                features.len()
            )));
        }
        let rows: Vec<usize> = match among {
            Some(among) => among.to_vec(),
            None => (0..features.len()).collect(),
        };
        let mut texts = Texts::default();
        let mut rounded = 0;
        // A new column for whole numbers so large that others would change them, as identifiers are, holds whole ones.
        let holds = match (target, holds) {
            (None, Holds::Number) => {
                let mut is_large = false;
                let is_whole = rows.iter().all(|&row| match bound.value(row) {
                    Value::Whole(_) => {
                        is_large = true;
                        true
                    }
                    Value::Number(one) => one.fract() == 0.0 && one.abs() < 9.2e18,
                    _ => true,
                });
                match is_whole && is_large {
                    true => Holds::Whole,
                    false => Holds::Number,
                }
            }
            _ => holds,
        };
        let mut values = Entries::empty(holds, 0);
        for &row in &rows {
            let value = bound.value(row);
            values.push(holds, value, &mut texts, &mut rounded)?;
        }
        let Some(column) = target else {
            // A new column: those not among get none.
            let mut entries = Entries::empty(holds, features.len());
            put(&mut entries, &as_rows(&rows), &values);
            self.check_memory(entries.memory())?;
            let mut after = self.layout();
            after.columns.push(Column::new(name.to_owned(), holds));
            after.entries.push(entries.into());
            after.ids.push(self.next_id);
            let changed = (0..features.len())
                .filter(|&row| !after.entries.last().is_some_and(|it| it.is_empty_at(row)))
                .count();
            let edited = VectorEdited {
                changed,
                rounded,
                is_different: true,
            };
            return Ok((Some(self.columns_step(after)), edited));
        };
        self.values_step(column, &rows, values, rounded)
    }

    fn set(
        &self,
        feature: usize,
        column: usize,
        value: &str,
    ) -> Result<(Option<Step>, VectorEdited)> {
        self.check_column(column)?;
        if feature >= self.now.len() {
            return Err(Error::new(format!(
                "there is no feature {feature}: there are {}",
                self.now.len()
            )));
        }
        let (values, rounded) = self.typed(column, value)?;
        self.values_step(column, &[feature], values, rounded)
    }

    /// The step that puts values in some features, only those that change.
    fn values_step(
        &self,
        column: usize,
        rows: &[usize],
        values: Entries,
        rounded: usize,
    ) -> Result<(Option<Step>, VectorEdited)> {
        let entries = &self.now.entries[column];
        let holds = self.now.info.columns[column].holds;
        let changing: Vec<usize> = (0..rows.len())
            .filter(|&index| !values.same_as(index, entries, rows[index]))
            .collect();
        if changing.is_empty() {
            return Ok((None, VectorEdited::default()));
        }
        let mut old = Entries::empty(holds, 0);
        let mut new = Entries::empty(holds, 0);
        for &index in &changing {
            old.take_from(entries, rows[index]);
            new.take_from(&values, index);
        }
        self.check_memory(new.memory().saturating_sub(old.memory()))?;
        let step = Step::Values {
            column,
            rows: changing.iter().map(|&index| rows[index] as u32).collect(),
            old,
            new,
        };
        let edited = VectorEdited {
            changed: changing.len(),
            rounded,
            is_different: true,
        };
        Ok((Some(step), edited))
    }

    fn columns_step(&self, after: Layout) -> Step {
        Step::Columns {
            before: self.layout(),
            after,
        }
    }

    fn check_column(&self, column: usize) -> Result<()> {
        let count = self.now.info.columns.len();
        match column < count {
            true => Ok(()),
            false => Err(Error::new(format!(
                "there is no column {column}: there are {count}"
            ))),
        }
    }

    /// Whether a column can have this name, beside the others than `own`.
    fn check_name(&self, name: &str, own: Option<usize>) -> Result<()> {
        let columns = &self.now.info.columns;
        if name.trim().is_empty() {
            return Err(Error::new("a column needs a name"));
        }
        if name.chars().any(char::is_control) || name.len() > LONGEST_NAME {
            return Err(Error::new(format!(
                "\"{}\" cannot name a column: a name has at most {LONGEST_NAME} bytes, and no control characters",
                printable(name)
            )));
        }
        // Files compare the names of columns whatever their case.
        let taken = (columns.iter().enumerate()).any(|(index, column)| {
            Some(index) != own && column.name.to_lowercase() == name.to_lowercase()
        });
        if taken {
            return Err(Error::new(format!(
                "there is a column \"{}\" already",
                printable(name)
            )));
        }
        if own.is_none() && columns.len() >= MOST_COLUMNS {
            return Err(Error::new(format!(
                "the features have {} columns, and {MOST_COLUMNS} is the most",
                columns.len()
            )));
        }
        Ok(())
    }

    /// Whether the features can take so many more bytes.
    fn check_memory(&self, more: usize) -> Result<()> {
        let all = self.now.memory.saturating_add(more);
        match all <= MOST_MEMORY {
            true => Ok(()),
            false => Err(Error::new(format!(
                "the features would take more than {} MB of memory",
                MOST_MEMORY / (1024 * 1024)
            ))),
        }
    }
}

impl VectorEditing {
    fn layout(&self) -> Layout {
        Layout {
            columns: self.now.info.columns.clone(),
            entries: self.now.entries.clone(),
            ids: self.ids.clone(),
        }
    }

    fn lay_out(&mut self, layout: Layout) {
        let now = &mut self.now;
        let before: usize = now.entries.iter().map(|it| it.memory()).sum();
        let after: usize = layout.entries.iter().map(|it| it.memory()).sum();
        now.memory = (now.memory + after).saturating_sub(before);
        now.info.columns = layout.columns;
        now.entries = layout.entries;
        let last = layout.ids.iter().max().map_or(0, |id| id + 1);
        self.next_id = self.next_id.max(last);
        self.ids = layout.ids;
    }
}

/// Where a file that the edits are saved into has each column, by the column that each was in the file: those that it had
/// stay in their order, and new ones come after them.
pub(super) fn places(origins: &[Option<usize>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..origins.len()).collect();
    order.sort_by_key(|&column| origins[column].unwrap_or(usize::MAX));
    let mut places = vec![0; origins.len()];
    for (place, column) in order.into_iter().enumerate() {
        places[column] = place;
    }
    places
}

/// When a file was last changed, if the system says.
pub(super) fn modified(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|about| about.modified())
        .ok()
}

/// Texts made while calculating, each kept once while there are not too many.
#[derive(Default)]
struct Texts(HashMap<String, Arc<str>>);

impl Texts {
    fn get(&mut self, text: &str) -> Arc<str> {
        if let Some(shared) = self.0.get(text) {
            return Arc::clone(shared);
        }
        let shared: Arc<str> = Arc::from(text);
        if self.0.len() < MOST_SHARED {
            self.0.insert(text.to_owned(), Arc::clone(&shared));
        }
        shared
    }
}

impl Entries {
    /// What a feature takes in a column of this kind, beside its text.
    fn per_row(holds: Holds) -> usize {
        match holds {
            Holds::Text => size_of::<Option<Arc<str>>>(),
            Holds::Whole => size_of::<Option<i64>>(),
            Holds::Number => size_of::<Option<f64>>(),
        }
    }

    fn holds(&self) -> Holds {
        match self {
            Entries::Text(_) => Holds::Text,
            Entries::Whole(_) => Holds::Whole,
            Entries::Number(_) => Holds::Number,
        }
    }

    /// For `count` features, none with an entry.
    fn empty(holds: Holds, count: usize) -> Self {
        match holds {
            Holds::Text => Entries::Text(vec![None; count]),
            Holds::Whole => Entries::Whole(vec![None; count]),
            Holds::Number => Entries::Number(vec![None; count]),
        }
    }

    fn memory(&self) -> usize {
        match self {
            Entries::Text(all) => {
                let texts: usize = all.iter().flatten().map(|text| text.len()).sum();
                texts + all.len() * Entries::per_row(Holds::Text)
            }
            Entries::Whole(all) => all.len() * Entries::per_row(Holds::Whole),
            Entries::Number(all) => all.len() * Entries::per_row(Holds::Number),
        }
    }

    fn is_empty_at(&self, row: usize) -> bool {
        match self {
            Entries::Text(all) => all[row].is_none(),
            Entries::Whole(all) => all[row].is_none(),
            Entries::Number(all) => all[row].is_none(),
        }
    }

    /// Adds what an expression gave, as a column of this kind holds it.
    fn push(
        &mut self,
        holds: Holds,
        value: Value,
        texts: &mut Texts,
        rounded: &mut usize,
    ) -> Result<()> {
        match (self, value) {
            (Entries::Text(all), Value::Null) => all.push(None),
            (Entries::Whole(all), Value::Null) => all.push(None),
            (Entries::Number(all), Value::Null) => all.push(None),
            (Entries::Text(all), value) => all.push(Some(texts.get(&value.text()))),
            (Entries::Number(all), Value::Number(number)) => all.push(Some(number)),
            (Entries::Number(all), Value::Whole(whole)) => all.push(Some(whole as f64)),
            (Entries::Whole(all), Value::Whole(whole)) => all.push(Some(whole)),
            (Entries::Whole(all), Value::Number(number)) => {
                let whole = number.round();
                // The largest that is exactly a whole number of 64 bits either way.
                if whole.abs() >= 9.2e18 {
                    return Err(Error::new(format!(
                        "{number} is too large for a column of whole numbers"
                    )));
                }
                *rounded += usize::from(whole != number);
                all.push(Some(whole as i64));
            }
            (_, value) => {
                // The kinds were checked before.
                return Err(Error::new(format!(
                    "\"{}\" does not fit a column of {holds:?}",
                    printable(&value.text())
                )));
            }
        }
        Ok(())
    }

    /// Whether `index` of these has what `row` of the others has.
    fn same_as(&self, index: usize, others: &Entries, row: usize) -> bool {
        match (self, others) {
            (Entries::Text(one), Entries::Text(other)) => one[index] == other[row],
            (Entries::Whole(one), Entries::Whole(other)) => one[index] == other[row],
            // So that a value is not changed into itself: NaN is never kept.
            (Entries::Number(one), Entries::Number(other)) => one[index] == other[row],
            _ => false,
        }
    }

    /// Adds what `row` of the others has.
    fn take_from(&mut self, others: &Entries, row: usize) {
        match (self, others) {
            (Entries::Text(all), Entries::Text(other)) => all.push(other[row].clone()),
            (Entries::Whole(all), Entries::Whole(other)) => all.push(other[row]),
            (Entries::Number(all), Entries::Number(other)) => all.push(other[row]),
            _ => unreachable!("a column holds one kind"),
        }
    }
}

/// Puts `values`, in order, in the `rows` of a column.
fn put(entries: &mut Entries, rows: &[u32], values: &Entries) {
    match (entries, values) {
        (Entries::Text(all), Entries::Text(values)) => {
            for (&row, value) in rows.iter().zip(values) {
                all[row as usize] = value.clone();
            }
        }
        (Entries::Whole(all), Entries::Whole(values)) => {
            for (&row, value) in rows.iter().zip(values) {
                all[row as usize] = *value;
            }
        }
        (Entries::Number(all), Entries::Number(values)) => {
            for (&row, value) in rows.iter().zip(values) {
                all[row as usize] = *value;
            }
        }
        _ => unreachable!("a column holds one kind"),
    }
}

fn as_rows(rows: &[usize]) -> Vec<u32> {
    rows.iter().map(|&row| row as u32).collect()
}

impl Features {
    /// The column of this name, or else the only one whose name differs from it only by case.
    pub fn column_named(&self, name: &str) -> Option<usize> {
        find_column(&self.info.columns, name)
    }
}

/// The column of this name, or else the only one whose name differs from it only by case.
fn find_column(columns: &[Column], name: &str) -> Option<usize> {
    let exact = columns.iter().position(|column| column.name == name);
    exact.or_else(|| {
        let mut alike = (columns.iter().enumerate())
            .filter(|(_, column)| column.name.to_lowercase() == name.to_lowercase());
        match (alike.next(), alike.next()) {
            (Some((index, _)), None) => Some(index),
            _ => None,
        }
    })
}

fn truth_into_column() -> Error {
    Error::new(
        "the expression gives true or false, and a column holds texts or numbers: choose with if(), such as \
         if(height > 10, 'tall', 'low')",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Entry;
    use crate::features::{ShapeKind, Shapes};

    fn features() -> Features {
        let point = |x: f64| -> Shapes { vec![(ShapeKind::Points, vec![vec![(x, 0.0)]])] };
        let mut features =
            Features::from_shapes(None, &[point(0.0), point(1.0), point(2.0), point(3.0)]);
        features.set_columns_for_tests(&[
            (Some("roof"), Some(3), Some(2.5)),
            (Some("road"), Some(-7), None),
            (None, Some(12), Some(10.0)),
            (Some("roof"), None, Some(0.5)),
        ]);
        features
    }

    fn column(features: &Features, name: &str) -> Vec<Option<String>> {
        let column = find_column(&features.info().columns, name).expect("the column");
        (0..features.len())
            .map(|row| {
                features.entry(row, column).map(|entry| match entry {
                    Entry::Text(text) => text.to_owned(),
                    Entry::Whole(value) => value.to_string(),
                    Entry::Number(value) => value.to_string(),
                })
            })
            .collect()
    }

    fn texts(all: &[Option<&str>]) -> Vec<Option<String>> {
        all.iter().map(|it| it.map(str::to_owned)).collect()
    }

    fn calculate(column: &str, expression: &str, among: Option<Vec<usize>>) -> VectorEdit {
        VectorEdit::Calculate {
            column: column.to_owned(),
            expression: expression.to_owned(),
            among,
        }
    }

    #[test]
    fn a_column_is_calculated_for_some_features_or_all_and_the_steps_are_taken_back() {
        let mut editing = VectorEditing::new(&features());

        let edited = editing.edit(&calculate("size", "size * 2", None)).unwrap();
        assert_eq!((edited.changed, edited.is_different), (3, true));
        assert_eq!(
            column(editing.features(), "size"),
            texts(&[Some("5"), None, Some("20"), Some("1")])
        );
        // Into a new column, for some of them: the others have none.
        let edited = (editing.edit(&calculate(
            "label",
            "name || '-' || count",
            Some(vec![1, 0]),
        )))
        .unwrap();
        assert_eq!(edited.changed, 2);
        assert_eq!(
            column(editing.features(), "label"),
            texts(&[Some("roof-3"), Some("road--7"), None, None])
        );
        assert_eq!(editing.features().info().columns[3].holds, Holds::Text);

        assert!(editing.undo());
        assert_eq!(editing.features().info().columns.len(), 3);
        assert!(editing.undo());
        assert_eq!(
            column(editing.features(), "size"),
            texts(&[Some("2.5"), None, Some("10"), Some("0.5")])
        );
        assert!(!editing.undo());
        assert!(editing.redo() && editing.redo() && !editing.redo());
        assert_eq!(
            column(editing.features(), "label")[0].as_deref(),
            Some("roof-3")
        );
    }

    #[test]
    fn numbers_put_in_a_column_of_whole_numbers_are_rounded_and_counted() {
        let mut editing = VectorEditing::new(&features());

        let edited = editing
            .edit(&calculate("COUNT", "count / 2", None))
            .unwrap();

        assert_eq!((edited.changed, edited.rounded), (3, 2));
        assert_eq!(
            column(editing.features(), "count"),
            texts(&[Some("2"), Some("-4"), Some("6"), None])
        );
        let huge = editing.edit(&calculate("count", "1e19", None)).unwrap_err();
        assert_eq!(
            huge.to_string(),
            "10000000000000000000 is too large for a column of whole numbers"
        );
    }

    #[test]
    fn what_a_column_cannot_hold_is_refused_and_nothing_changes() {
        let mut editing = VectorEditing::new(&features());
        let refused = |editing: &mut VectorEditing, edit: VectorEdit| {
            editing.edit(&edit).unwrap_err().to_string()
        };

        assert_eq!(
            refused(&mut editing, calculate("size", "name", None)),
            "the expression gives a text, and the column \"size\" holds numbers"
        );
        assert!(
            refused(&mut editing, calculate("tall", "size > 5", None))
                .starts_with("the expression gives true or false")
        );
        assert_eq!(
            refused(&mut editing, calculate("size", "size +", None)),
            "the expression is wrong at character 7: expected a value, not the end"
        );
        assert_eq!(
            refused(&mut editing, calculate("size", "1", Some(vec![4]))),
            "there is no feature 4: there are 4"
        );
        let set = |column: usize, value: &str| VectorEdit::Set {
            feature: 0,
            column,
            value: value.to_owned(),
        };
        assert_eq!(
            refused(&mut editing, set(1, "2.5")),
            "\"2.5\" is not a whole number, which the column \"count\" holds"
        );
        assert_eq!(
            refused(&mut editing, set(2, "big")),
            "\"big\" is not a number, which the column \"size\" holds"
        );
        assert!(!editing.can_undo());
        assert_eq!(column(editing.features(), "count")[0].as_deref(), Some("3"));
    }

    #[test]
    fn a_value_typed_in_a_cell_is_read_as_its_column_holds_it() {
        let mut editing = VectorEditing::new(&features());
        let set = |column: usize, value: &str| VectorEdit::Set {
            feature: 1,
            column,
            value: value.to_owned(),
        };

        assert!(editing.edit(&set(0, "Road 'A'")).unwrap().is_different);
        assert!(
            editing
                .edit(&set(1, " 9007199254740993 "))
                .unwrap()
                .is_different
        );
        assert!(editing.edit(&set(2, "-1.25e2")).unwrap().is_different);
        assert!(editing.edit(&set(0, "")).unwrap().is_different);
        // The same again is no step.
        assert!(!editing.edit(&set(0, "")).unwrap().is_different);

        let features = editing.features();
        assert_eq!(features.entry(1, 0), None);
        assert_eq!(
            features.entry(1, 1),
            Some(Entry::Whole(9_007_199_254_740_993))
        );
        assert_eq!(features.entry(1, 2), Some(Entry::Number(-125.0)));
        assert!(editing.undo());
        assert_eq!(
            editing.features().entry(1, 0),
            Some(Entry::Text("Road 'A'"))
        );
    }

    #[test]
    fn columns_are_added_renamed_and_removed_with_names_that_files_can_tell_apart() {
        let mut editing = VectorEditing::new(&features());
        let add = |name: &str| VectorEdit::AddColumn {
            name: name.to_owned(),
            holds: Holds::Whole,
        };

        editing.edit(&add("floors")).unwrap();
        assert_eq!(
            column(editing.features(), "floors"),
            [None, None, None, None]
        );
        assert_eq!(
            editing.edit(&add("FLOORS")).unwrap_err().to_string(),
            "there is a column \"FLOORS\" already"
        );
        assert_eq!(
            editing.edit(&add(" ")).unwrap_err().to_string(),
            "a column needs a name"
        );
        let rename = |column: usize, name: &str| VectorEdit::RenameColumn {
            column,
            name: name.to_owned(),
        };
        assert!(editing.edit(&rename(0, "Name")).unwrap().is_different);
        assert!(!editing.edit(&rename(0, "Name")).unwrap().is_different);
        assert!(editing.edit(&rename(1, "name")).is_err());
        editing
            .edit(&VectorEdit::RemoveColumn { column: 0 })
            .unwrap();
        assert_eq!(
            (editing.features().info().columns.iter())
                .map(|column| column.name.as_str())
                .collect::<Vec<_>>(),
            ["count", "size", "floors"]
        );

        assert!(editing.undo() && editing.undo());
        assert_eq!(
            column(editing.features(), "name")[3].as_deref(),
            Some("roof")
        );
        assert_eq!(editing.features().info().columns[0].name, "name");
    }

    #[test]
    fn copies_taken_before_an_edit_keep_what_they_had_and_share_the_rest() {
        let read = features();
        let mut editing = VectorEditing::new(&read);
        let shown = editing.features().clone();

        editing
            .edit(&calculate("name", "upper(name)", None))
            .unwrap();

        assert_eq!(shown.entry(0, 0), Some(Entry::Text("roof")));
        assert_eq!(read.entry(0, 0), Some(Entry::Text("roof")));
        assert_eq!(editing.features().entry(0, 0), Some(Entry::Text("ROOF")));
        assert_eq!(editing.first().entry(0, 0), Some(Entry::Text("roof")));
        // Only the column that changed was copied.
        assert!(Arc::ptr_eq(&read.corners.0, &editing.features().corners.0));
        assert!(Arc::ptr_eq(
            &read.entries[1].0,
            &editing.features().entries[1].0
        ));
        assert!(!Arc::ptr_eq(
            &read.entries[0].0,
            &editing.features().entries[0].0
        ));
    }

    #[test]
    fn an_edit_after_undoing_past_the_save_leaves_something_to_save() {
        let mut editing = VectorEditing::new(&features());
        assert!(!editing.has_unsaved());
        editing.edit(&calculate("count", "1", None)).unwrap();
        editing.edit(&calculate("count", "2", None)).unwrap();
        editing.saved();
        assert!(!editing.has_unsaved());

        editing.undo();
        assert!(editing.has_unsaved());
        editing.redo();
        assert!(!editing.has_unsaved());
        editing.undo();
        editing.edit(&calculate("count", "3", None)).unwrap();

        assert!(editing.has_unsaved());
    }
}
