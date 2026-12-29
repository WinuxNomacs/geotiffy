//! Points from a table of text: CSV and TXT files, read by ourselves, since GDAL knows no decimal commas.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::{
    Column, Entries, Features, Holds, MOST_BYTES, MOST_COLUMNS, MOST_SHARED, Reading, ShapeKind,
    Shared, VectorInfo, is_a_place,
};
use crate::error::{Error, Result, printable};
use crate::job::{OnProgress, report};

/// What the names of such files end in, in small letters.
const ENDINGS: [&str; 2] = ["csv", "txt"];

/// What a guess looks at: the first rows of a file.
const ROWS_TO_GUESS_FROM: usize = 200;

/// After so many rows the caller hears of the progress, and can stop.
const ROWS_AT_ONCE: usize = 4096;

/// What stands between the fields of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Separator {
    Comma,
    Semicolon,
    Tab,
    /// One or more spaces or tabs.
    Spaces,
}

impl Separator {
    pub const ALL: [Separator; 4] = [
        Separator::Comma,
        Separator::Semicolon,
        Separator::Tab,
        Separator::Spaces,
    ];

    /// As projects and the command line call it.
    pub fn word(self) -> &'static str {
        match self {
            Separator::Comma => "comma",
            Separator::Semicolon => "semicolon",
            Separator::Tab => "tab",
            Separator::Spaces => "spaces",
        }
    }

    pub fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.word() == word)
    }
}

impl DecimalMark {
    pub const ALL: [DecimalMark; 2] = [DecimalMark::Point, DecimalMark::Comma];

    /// As projects and the command line call it.
    pub fn word(self) -> &'static str {
        match self {
            DecimalMark::Point => "point",
            DecimalMark::Comma => "comma",
        }
    }

    pub fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.word() == word)
    }
}

/// What stands before the decimals of a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecimalMark {
    Point,
    Comma,
}

/// How a table is read as points. Columns are counted from 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableLayout {
    pub separator: Separator,
    pub decimal: DecimalMark,
    /// Whether the first row names the columns.
    pub has_header: bool,
    pub east: usize,
    pub north: usize,
    pub height: Option<usize>,
}

/// A column as somebody names it, or as a project keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TableColumn {
    /// By its name in the header, whatever the case of its letters.
    Named(String),
    /// Counted from 1.
    Numbered(usize),
}

/// How a table is read as points, in a way that holds when the table gets more columns or another order of them: with
/// the names of its header, where it has one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableReading {
    pub separator: Separator,
    pub decimal: DecimalMark,
    pub has_header: bool,
    pub east: TableColumn,
    pub north: TableColumn,
    pub height: Option<TableColumn>,
}

/// The first rows of a table as points.
#[derive(Debug, Clone, PartialEq)]
pub struct TableSample {
    /// How many rows were looked at, a header not counted.
    pub rows: usize,
    /// Those of them that have a place.
    pub places: Vec<(f64, f64)>,
    /// Whether the table has no more rows than these.
    pub is_whole: bool,
}

/// What a table seems to be. The columns of a place are `None` where its header does not say, or it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableGuess {
    pub separator: Separator,
    pub decimal: DecimalMark,
    pub has_header: bool,
    /// Of every column: from the header, or `column 1` and so on.
    pub names: Vec<String>,
    /// The columns that hold numbers in every row that was looked at.
    pub numbers: Vec<usize>,
    pub east: Option<usize>,
    pub north: Option<usize>,
    pub height: Option<usize>,
}

impl TableGuess {
    /// How to read the table, when the guess knows where the places are.
    pub fn layout(&self) -> Option<TableLayout> {
        Some(TableLayout {
            separator: self.separator,
            decimal: self.decimal,
            has_header: self.has_header,
            east: self.east?,
            north: self.north?,
            height: self.height,
        })
    }

    /// The column that somebody names: by its name in the header, whatever the case of its letters, or else by its
    /// number, counted from 1.
    pub fn column(&self, named: &str) -> Option<usize> {
        let named = named.trim();
        let by_name = (self.names.iter())
            .position(|name| self.has_header && name.eq_ignore_ascii_case(named));
        by_name.or_else(|| {
            let number: usize = named.parse().ok()?;
            (1..=self.names.len()).contains(&number).then(|| number - 1)
        })
    }
}

/// A table of text, held whole.
#[derive(Debug)]
pub struct PointTable {
    path: PathBuf,
    file_size: u64,
    pub(super) text: String,
    /// What the file is written in, when it is not UTF-8.
    pub(super) written_in: Option<&'static str>,
}

impl PointTable {
    /// Whether the name of a file ends as those of tables do.
    pub fn is_named_so(path: &Path) -> bool {
        let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
        ENDINGS.iter().any(|known| ending == *known)
    }

    /// What the names of such files end in, in small letters and without the dot.
    pub fn endings() -> impl Iterator<Item = &'static str> {
        ENDINGS.into_iter()
    }

    /// Reads the file into memory. Text that is not UTF-8 is taken for UTF-16 when it begins as that does, and else for
    /// Windows-1252, as spreadsheets write it.
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        read(path).map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Text that is no file, to guess what it holds.
    pub(crate) fn of_text(text: String) -> Self {
        PointTable {
            path: PathBuf::new(),
            file_size: text.len() as u64,
            text,
            written_in: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A layout as it can be kept: each column by its name, when the header has one for it that no other column has.
    pub fn reading(&self, layout: &TableLayout) -> TableReading {
        let header = self.header(layout.separator, layout.has_header);
        let keep = |column: usize| {
            let name = header.get(column).map(|name| name.trim());
            let is_it =
                |other: &&String| name.is_some_and(|name| other.trim().eq_ignore_ascii_case(name));
            match name {
                Some(name) if !name.is_empty() && header.iter().filter(is_it).count() == 1 => {
                    TableColumn::Named(name.to_owned())
                }
                _ => TableColumn::Numbered(column + 1),
            }
        };
        TableReading {
            separator: layout.separator,
            decimal: layout.decimal,
            has_header: layout.has_header,
            east: keep(layout.east),
            north: keep(layout.north),
            height: layout.height.map(keep),
        }
    }

    /// Where the columns of a kept reading are in the table as it is now.
    pub fn layout(&self, reading: &TableReading) -> Result<TableLayout> {
        let header = self.header(reading.separator, reading.has_header);
        let find = |column: &TableColumn| match column {
            TableColumn::Numbered(0) => Err(Error::new("its columns are counted from 1")),
            TableColumn::Numbered(number) => Ok(number - 1),
            TableColumn::Named(name) => (header.iter())
                .position(|other| other.trim().eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| {
                    let has = match header.is_empty() {
                        true => "It has no header".to_owned(),
                        false => format!("It has: {}", header.join(", ")),
                    };
                    Error::new(format!(
                        "it has no column {}. {has}",
                        printable(name.trim())
                    ))
                }),
        };
        let found = (|| {
            Ok(TableLayout {
                separator: reading.separator,
                decimal: reading.decimal,
                has_header: reading.has_header,
                east: find(&reading.east)?,
                north: find(&reading.north)?,
                height: reading.height.as_ref().map(find).transpose()?,
            })
        })();
        found.map_err(|error: Error| {
            error.context(format_args!(
                "cannot read {} as points",
                self.path.display()
            ))
        })
    }

    /// How to read the table with what somebody knows of it, the rest being guessed: `columns` are those of easting and
    /// northing, and of the height if there is one. Without them the header has to say, and the error names
    /// `how_to_name`, which is how the caller is given columns.
    pub fn layout_with(
        &self,
        separator: Option<Separator>,
        decimal: Option<DecimalMark>,
        has_header: Option<bool>,
        columns: &[TableColumn],
        how_to_name: &str,
    ) -> Result<TableLayout> {
        let guess = self.guess_as(separator, decimal, has_header);
        let has = || format!("It has: {}", guess.names.join(", "));
        let find = |column: &TableColumn| {
            let found = match column {
                TableColumn::Named(name) => (guess.names.iter())
                    .position(|other| guess.has_header && other.eq_ignore_ascii_case(name.trim())),
                TableColumn::Numbered(number) => {
                    (1..=guess.names.len()).contains(number).then(|| number - 1)
                }
            };
            found.ok_or_else(|| {
                let named = match column {
                    TableColumn::Named(name) => printable(name.trim()),
                    TableColumn::Numbered(number) => number.to_string(),
                };
                Error::new(format!("it has no column {named}. {}", has()))
            })
        };
        let found = match columns {
            [] => guess.layout().ok_or_else(|| {
                let why = match guess.has_header {
                    true => "its header does not say",
                    false => "it has no header to say",
                };
                Error::new(format!(
                    "{why} which columns hold the easting and the northing. Name them with {how_to_name}, by their \
                     names or counted from 1. {}",
                    has()
                ))
            }),
            [east, north] | [east, north, _] => (|| {
                Ok(TableLayout {
                    separator: guess.separator,
                    decimal: guess.decimal,
                    has_header: guess.has_header,
                    east: find(east)?,
                    north: find(north)?,
                    height: columns.get(2).map(find).transpose()?,
                })
            })(),
            _ => Err(Error::new(
                "two or three columns hold a place: easting and northing, or easting, northing and height",
            )),
        };
        found.map_err(|error: Error| {
            error.context(format_args!(
                "cannot read {} as points",
                self.path.display()
            ))
        })
    }

    /// The first rows as points, for somebody to see where they fall before all of them are read.
    pub fn sample(&self, layout: &TableLayout) -> TableSample {
        let mut rows = Rows::new(&self.text, layout.separator);
        let mut fields = Vec::new();
        let mut sample = TableSample {
            rows: 0,
            places: Vec::new(),
            is_whole: true,
        };
        let mut is_first = true;
        while rows.next(&mut fields).is_some() {
            if std::mem::take(&mut is_first) && layout.has_header {
                continue;
            }
            if sample.rows == ROWS_TO_GUESS_FROM {
                sample.is_whole = false;
                break;
            }
            sample.rows += 1;
            let read = |column: usize| number(fields.get(column)?, layout.decimal);
            let place = read(layout.east).zip(read(layout.north));
            sample.places.extend(place.filter(|it| is_a_place(*it)));
        }
        sample
    }

    /// The points of a table: read as it was before, or else as it seems to be, which is an error when nothing in it
    /// says where its places are.
    pub fn open(
        path: impl AsRef<Path>,
        reading: Option<&TableReading>,
        on_progress: OnProgress,
    ) -> Result<Features> {
        let table = Self::read(path)?;
        let layout = match reading {
            Some(reading) => table.layout(reading)?,
            None => {
                let guess = table.guess(None, None);
                guess.layout().ok_or_else(|| {
                    Error::new(format!(
                        "cannot read {} as points: nothing in it says which columns hold the easting and the northing. \
                         It has: {}",
                        table.path.display(),
                        guess.names.join(", ")
                    ))
                })?
            }
        };
        table.features(&layout, on_progress)
    }

    /// The names in the first row, when it is a header.
    fn header(&self, separator: Separator, has_header: bool) -> Vec<String> {
        match has_header {
            true => self
                .rows(separator, 1)
                .into_iter()
                .next()
                .unwrap_or_default(),
            false => Vec::new(),
        }
    }

    /// The first rows as they are split by a separator, for somebody to look at.
    pub fn rows(&self, separator: Separator, most: usize) -> Vec<Vec<String>> {
        let mut rows = Rows::new(&self.text, separator);
        let mut fields = Vec::new();
        let mut all = Vec::new();
        while all.len() < most && rows.next(&mut fields).is_some() {
            all.push(fields.iter().map(|field| printable(field)).collect());
        }
        all
    }

    /// What the table seems to be, with what is known of it already.
    pub fn guess(&self, separator: Option<Separator>, decimal: Option<DecimalMark>) -> TableGuess {
        self.guess_as(separator, decimal, None)
    }

    /// As [`PointTable::guess`], also for somebody who knows whether the first row is a header.
    pub fn guess_as(
        &self,
        separator: Option<Separator>,
        decimal: Option<DecimalMark>,
        has_header: Option<bool>,
    ) -> TableGuess {
        let candidates = match separator {
            Some(separator) => vec![separator],
            None => vec![
                Separator::Tab,
                Separator::Semicolon,
                Separator::Comma,
                Separator::Spaces,
            ],
        };
        let looked: Vec<Looked> = (candidates.iter())
            .map(|&separator| self.look(separator, decimal, has_header))
            .collect();
        // Two columns of numbers are what a table of points has. Without them, the one that splits the rows at all.
        let best = (looked.iter().position(|it| it.numbers.len() >= 2))
            .or_else(|| looked.iter().position(|it| it.columns >= 2))
            .unwrap_or(0);
        let Looked {
            separator,
            decimal,
            columns,
            numbers,
            header,
        } = looked.into_iter().nth(best).expect("there is one at least");
        let name = |column: usize| {
            let given = header.as_ref().and_then(|names| names.get(column));
            match given.map(|name| printable(name.trim())) {
                Some(name) if !name.is_empty() => name,
                _ => format!("column {}", column + 1),
            }
        };
        let names: Vec<String> = (0..columns).map(name).collect();
        let named = |known: &[&str]| {
            header.as_ref()?;
            let is_known = |name: &&String| known.iter().any(|it| name.eq_ignore_ascii_case(it));
            let mut found = names.iter().enumerate().filter(|(_, name)| is_known(name));
            // Two that could be it are no answer.
            match (found.next(), found.next()) {
                (Some((column, _)), None) => Some(column),
                _ => None,
            }
        };
        TableGuess {
            separator,
            decimal,
            has_header: header.is_some(),
            east: named(&EAST),
            north: named(&NORTH),
            height: named(&HEIGHT),
            names,
            numbers,
        }
    }

    /// What the first rows are like when split by a separator.
    fn look(
        &self,
        separator: Separator,
        decimal: Option<DecimalMark>,
        known_header: Option<bool>,
    ) -> Looked {
        let mut rows = Rows::new(&self.text, separator);
        let mut fields = Vec::new();
        let mut sample: Vec<Vec<String>> = Vec::new();
        while sample.len() < ROWS_TO_GUESS_FROM && rows.next(&mut fields).is_some() {
            sample.push(fields.iter().map(|field| field.to_string()).collect());
        }
        // As many columns as most rows have.
        let mut counts: Vec<usize> = sample.iter().map(Vec::len).collect();
        counts.sort_unstable();
        let columns = (counts.get(counts.len() / 2).copied().unwrap_or(0)).min(MOST_COLUMNS);
        let decimal = decimal.unwrap_or_else(|| match separator {
            Separator::Comma => DecimalMark::Point,
            _ => {
                let with = |mark: DecimalMark, sign: char| {
                    let fields = sample.iter().flatten();
                    let has = |it: &&String| it.contains(sign) && number(it, mark).is_some();
                    fields.filter(has).count()
                };
                match with(DecimalMark::Comma, ',') > with(DecimalMark::Point, '.') {
                    true => DecimalMark::Comma,
                    false => DecimalMark::Point,
                }
            }
        });
        let is_number = |row: &Vec<String>, column: usize| {
            (row.get(column)).is_some_and(|field| number(field, decimal).is_some())
        };
        let numbers_in = |rows: &[Vec<String>]| -> Vec<usize> {
            (0..columns)
                .filter(|&column| !rows.is_empty() && rows.iter().all(|row| is_number(row, column)))
                .collect()
        };
        // A header has words where the rows below it have numbers. A table of one row, or of text alone, has one when
        // its first row holds no number at all.
        let below = numbers_in(sample.get(1..).unwrap_or_default());
        let has_header = match sample.first() {
            None => false,
            Some(first) if below.is_empty() => !(0..columns).any(|column| is_number(first, column)),
            Some(first) => !below.iter().any(|&column| is_number(first, column)),
        };
        let has_header = known_header.unwrap_or(has_header) && !sample.is_empty();
        let (header, numbers) = match has_header {
            true => (Some(sample[0].clone()), below),
            false => (None, numbers_in(&sample)),
        };
        Looked {
            separator,
            decimal,
            columns,
            numbers,
            header,
        }
    }

    /// The rows as points, with the other columns as what each point holds. Rows that cannot be read as a point are left
    /// out and counted.
    pub fn features(&self, layout: &TableLayout, on_progress: OnProgress) -> Result<Features> {
        (self.points(layout, on_progress)).map_err(|error| {
            error.context(format_args!(
                "cannot read {} as points",
                self.path.display()
            ))
        })
    }

    /// The names in its header when it has one, as the layout says, how many columns it has, and which of them are the
    /// columns of its features: all but those of the place.
    pub(super) fn shape(
        &self,
        layout: &TableLayout,
    ) -> Result<(Option<Vec<String>>, usize, Vec<usize>)> {
        let guess = self.guess(Some(layout.separator), Some(layout.decimal));
        // The names are those of the first row when the layout says so, whatever the guess makes of it.
        let header = match layout.has_header {
            true => self.rows(layout.separator, 1).into_iter().next(),
            false => None,
        };
        let places = [Some(layout.east), Some(layout.north), layout.height];
        let widest = places.iter().flatten().max().copied().unwrap_or(0);
        // A table without a header has as many columns as its rows, which may be more than those that were looked at.
        let named = header.as_ref().map_or(0, Vec::len);
        let count = guess.names.len().max(named).max(widest + 1);
        if count > MOST_COLUMNS {
            return Err(Error::new(format!(
                "it has {count} columns, and {MOST_COLUMNS} is the most"
            )));
        }
        if layout.east == layout.north
            || layout
                .height
                .is_some_and(|it| places[..2].contains(&Some(it)))
        {
            return Err(Error::new(
                "a column can be only one of easting, northing and height",
            ));
        }
        let kept: Vec<usize> = (0..count)
            .filter(|it| !places.contains(&Some(*it)))
            .collect();
        Ok((header, count, kept))
    }

    /// The rows of a table as features without shapes, each with the values of all its columns, as a join by a column takes
    /// them: separator, decimal mark and header as they seem to be.
    pub fn open_values(path: impl AsRef<Path>, on_progress: OnProgress) -> Result<Features> {
        let table = Self::read(path)?;
        let guess = table.guess(None, None);
        let layout = TableLayout {
            separator: guess.separator,
            decimal: guess.decimal,
            has_header: guess.has_header,
            east: 0,
            north: 0,
            height: None,
        };
        (table.rows_read(&layout, false, on_progress))
            .map_err(|error| error.context(format_args!("cannot read {}", table.path.display())))
    }

    fn points(&self, layout: &TableLayout, on_progress: OnProgress) -> Result<Features> {
        self.rows_read(layout, true, on_progress)
    }

    /// The rows as features: points at the places of the layout, or with `places` false, without shapes and with every
    /// column as values.
    fn rows_read(
        &self,
        layout: &TableLayout,
        places: bool,
        on_progress: OnProgress,
    ) -> Result<Features> {
        let (header, _, kept) = match places {
            true => self.shape(layout)?,
            false => {
                let guess = self.guess(Some(layout.separator), Some(layout.decimal));
                let count = guess.names.len();
                if count > MOST_COLUMNS {
                    return Err(Error::new(format!(
                        "it has {count} columns, and {MOST_COLUMNS} is the most"
                    )));
                }
                let header = match layout.has_header {
                    true => self.rows(layout.separator, 1).into_iter().next(),
                    false => None,
                };
                (header, count, (0..count).collect())
            }
        };
        let total = self.text.len();
        report(on_progress, 0, 1)?;

        // What each column holds, which only all of its rows say.
        let mut holds = vec![None; kept.len()];
        let mut rows = Rows::new(&self.text, layout.separator);
        let mut fields = Vec::new();
        let mut is_first = true;
        let mut seen = 0_usize;
        while rows.next(&mut fields).is_some() {
            if std::mem::take(&mut is_first) && layout.has_header {
                continue;
            }
            seen += 1;
            if seen.is_multiple_of(ROWS_AT_ONCE) {
                report(on_progress, rows.at / 2, total)?;
            }
            for (holds, &column) in holds.iter_mut().zip(&kept) {
                let Some(field) = fields.get(column).filter(|field| !field.is_empty()) else {
                    continue;
                };
                let this = kind(field, layout.decimal);
                *holds = Some(match (*holds, this) {
                    (None, this) => this,
                    (Some(Holds::Text), _) | (_, Holds::Text) => Holds::Text,
                    (Some(Holds::Whole), Holds::Whole) => Holds::Whole,
                    _ => Holds::Number,
                });
            }
        }
        if seen == 0 {
            return Err(Error::new(match layout.has_header {
                true => "it has a header and no rows",
                false => "it holds nothing",
            }));
        }
        let name = |column: usize| {
            let given = header.as_ref().and_then(|names| names.get(column));
            match given.map(|name| name.trim()) {
                Some(name) if !name.is_empty() => name.to_owned(),
                _ => format!("column {}", column + 1),
            }
        };
        let columns: Vec<Column> = (kept.iter().zip(&holds))
            .map(|(&column, holds)| Column {
                name: name(column),
                holds: holds.unwrap_or(Holds::Text),
            })
            .collect();

        let mut reading = Reading {
            shared: vec![HashSet::new(); columns.len()],
            memory: 0,
            kinds: [0; 3],
            without_place: 0,
            found: Features {
                entries: (columns.iter())
                    .map(|it| Entries::new(it.holds).into())
                    .collect(),
                info: VectorInfo {
                    path: self.path.clone(),
                    layer: None,
                    format: "CSV",
                    file_size: self.file_size,
                    crs: None,
                    extent: None,
                    features: 0,
                    points: 0,
                    lines: 0,
                    polygons: 0,
                    // A table holds only points, or nothing but values.
                    declared: places.then_some(ShapeKind::Points),
                    without_place: 0,
                    left_out: 0,
                    first_left_out: None,
                    links: 0,
                    styled: 0,
                    corners: 0,
                    heights: None,
                    columns,
                    table: places.then(|| layout.clone()),
                },
                corners: Shared::default(),
                heights: Shared::default(),
                above_ground: Shared::default(),
                rings: Shared::default(),
                shapes: Shared::default(),
                ends: Shared::default(),
                fids: Shared::default(),
                memory: 0,
                feature_heights: OnceLock::new(),
                looks: Vec::new(),
                look_of: Shared::default(),
                made_from: Shared::default(),
                foreign: Shared::default(),
            },
        };
        let (mut left_out, mut first_left_out) = (0, None);
        let mut rows = Rows::new(&self.text, layout.separator);
        let mut is_first = true;
        let mut seen = 0_usize;
        while let Some(line) = rows.next(&mut fields) {
            if std::mem::take(&mut is_first) && layout.has_header {
                continue;
            }
            seen += 1;
            if seen.is_multiple_of(ROWS_AT_ONCE) {
                report(on_progress, (total + rows.at) / 2, total)?;
            }
            if places {
                let read = |column: usize| number(fields.get(column)?, layout.decimal);
                let place =
                    (read(layout.east).zip(read(layout.north))).filter(|it| is_a_place(*it));
                let Some(place) = place else {
                    left_out += 1;
                    first_left_out.get_or_insert(line);
                    continue;
                };
                let found = &mut reading.found;
                found.corners.push(place);
                let mut bytes = size_of::<(f64, f64)>() + 2 * size_of::<u32>();
                if let Some(height) = layout.height {
                    found.heights.push(read(height).unwrap_or(f64::NAN));
                    bytes += size_of::<f64>();
                }
                found.rings.push(found.corners.len() as u32);
                reading.use_memory(bytes)?;
                reading.end_shape(ShapeKind::Points)?;
                reading.kinds[ShapeKind::Points as usize] += 1;
            } else {
                reading.without_place += 1;
                reading.use_memory(size_of::<u32>())?;
            }
            reading.found.ends.push(reading.found.shapes.len() as u32);
            for (index, &column) in kept.iter().enumerate() {
                let field = fields.get(column).filter(|field| !field.is_empty());
                let mut text_size = 0;
                match &mut *reading.found.entries[index] {
                    Entries::Whole(all) => all.push(field.and_then(|it| it.parse().ok())),
                    Entries::Number(all) => {
                        all.push(field.and_then(|it| number(it, layout.decimal)))
                    }
                    Entries::Text(all) => all.push(field.map(|text| {
                        let shared = &mut reading.shared[index];
                        if let Some(known) = shared.get(&**text) {
                            return known.clone();
                        }
                        let text: Arc<str> = Arc::from(&**text);
                        // With the two counters in front of the letters.
                        text_size = text.len() + 2 * size_of::<usize>();
                        if shared.len() < MOST_SHARED {
                            shared.insert(text.clone());
                        }
                        text
                    })),
                }
                reading.use_memory(size_of::<Option<i64>>() + text_size)?;
            }
        }
        if reading.found.ends.is_empty() {
            let row = first_left_out.unwrap_or(0);
            return Err(Error::new(format!(
                "none of its {left_out} rows has numbers in the columns of easting and northing, beginning with row {row}"
            )));
        }
        report(on_progress, 1, 1)?;
        let mut features = reading.finish();
        features.info.left_out = left_out;
        features.info.first_left_out = first_left_out;
        Ok(features)
    }
}

/// What the first rows are like when split by a separator.
struct Looked {
    separator: Separator,
    decimal: DecimalMark,
    columns: usize,
    /// The columns that hold numbers in every row but a header.
    numbers: Vec<usize>,
    header: Option<Vec<String>>,
}

/// What the columns of a place are called in headers.
const EAST: [&str; 9] = [
    "x",
    "e",
    "east",
    "easting",
    "eastings",
    "lon",
    "long",
    "lng",
    "longitude",
];
const NORTH: [&str; 7] = [
    "y",
    "n",
    "north",
    "northing",
    "northings",
    "lat",
    "latitude",
];
const HEIGHT: [&str; 9] = [
    "z",
    "h",
    "height",
    "elev",
    "elevation",
    "ele",
    "alt",
    "altitude",
    "level",
];

fn read(path: &Path) -> Result<PointTable> {
    let cannot = |error: std::io::Error| Error::new(error.to_string());
    // As a raster does: what is drawn later is this file, wherever the program is then.
    let path = std::path::absolute(path).map_err(cannot)?;
    let about = fs::metadata(&path).map_err(cannot)?;
    if !about.is_file() {
        return Err(Error::new("not a file"));
    }
    let file_size = about.len();
    if file_size > MOST_BYTES {
        return Err(Error::new(format!(
            "it is too large: {file_size} bytes, and {MOST_BYTES} is the most"
        )));
    }
    let bytes = fs::read(&path).map_err(cannot)?;
    let (text, written_in) = match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => (utf16(rest, u16::from_le_bytes), Some("UTF-16")),
        [0xFE, 0xFF, rest @ ..] => (utf16(rest, u16::from_be_bytes), Some("UTF-16")),
        _ => match String::from_utf8(bytes) {
            Ok(text) => (text, None),
            Err(not) => (
                not.into_bytes().into_iter().map(windows_1252).collect(),
                Some("Windows-1252"),
            ),
        },
    };
    if text.contains('\0') {
        return Err(Error::new("it is not a table of text"));
    }
    Ok(PointTable {
        path,
        file_size,
        text,
        written_in,
    })
}

pub(super) fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|pair| unit(*pair));
    char::decode_utf16(units)
        .map(|it| it.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// A byte of Windows-1252 as a character. Latin-1 but for the places from 0x80 to 0x9F.
pub(super) fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}',
        '\u{8F}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}',
        '\u{2014}', '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}',
        '\u{178}',
    ];
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// A field as a number: digits with a sign, one decimal mark and an exponent, and nothing else. Words that Rust would
/// read as numbers, such as `inf`, are none.
pub(super) fn number(field: &str, decimal: DecimalMark) -> Option<f64> {
    let field = field.trim();
    let mark = match decimal {
        DecimalMark::Point => b'.',
        DecimalMark::Comma => b',',
    };
    let is_of_a_number = |byte: u8| {
        byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'e' | b'E') || byte == mark
    };
    if !field.bytes().all(is_of_a_number) || !field.bytes().any(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let read: Option<f64> = match decimal {
        DecimalMark::Point => field.parse().ok(),
        DecimalMark::Comma => field.replacen(',', ".", 1).parse().ok(),
    };
    read.filter(|it| it.is_finite())
}

/// What a field is. Digits that begin with a zero, as the names of points do, are text: as a number they would lose it.
pub(super) fn kind(field: &str, decimal: DecimalMark) -> Holds {
    let digits = field.trim_start_matches(['+', '-']);
    let is_a_name =
        digits.len() > 1 && digits.starts_with('0') && digits.as_bytes()[1].is_ascii_digit();
    if is_a_name {
        Holds::Text
    } else if field.parse::<i64>().is_ok() {
        Holds::Whole
    } else if number(field, decimal).is_some() {
        Holds::Number
    } else {
        Holds::Text
    }
}

/// The rows of a table, one after the other. Empty lines are no rows.
pub(super) struct Rows<'a> {
    pub(super) text: &'a str,
    separator: Separator,
    /// Where the next row begins, in bytes.
    at: usize,
    /// The line that the next row begins in, counted from 1.
    line: usize,
    /// Where the last row is in the text, without the end of its line.
    pub(super) row: std::ops::Range<usize>,
}

impl<'a> Rows<'a> {
    pub(super) fn new(text: &'a str, separator: Separator) -> Self {
        Rows {
            // A mark that some programs put in front of UTF-8.
            text: text.strip_prefix('\u{feff}').unwrap_or(text),
            separator,
            at: 0,
            line: 1,
            row: 0..0,
        }
    }

    /// Puts the fields of the next row into `fields`, without the spaces around them and without the quotes that hold
    /// them together. Says in which line the row began, or `None` at the end.
    pub(super) fn next(&mut self, fields: &mut Vec<Cow<'a, str>>) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let between = match self.separator {
            Separator::Comma => Some(b','),
            Separator::Semicolon => Some(b';'),
            Separator::Tab => Some(b'\t'),
            Separator::Spaces => None,
        };
        let is_space = |byte: u8| byte == b' ' || (byte == b'\t' && between != Some(b'\t'));
        let is_end = |byte: u8| byte == b'\n' || byte == b'\r';
        loop {
            fields.clear();
            let began = self.line;
            let mut at = self.at;
            if at >= bytes.len() {
                return None;
            }
            let mut is_empty = true;
            loop {
                while at < bytes.len() && is_space(bytes[at]) {
                    at += 1;
                }
                if at >= bytes.len() || is_end(bytes[at]) {
                    // After a separator there is one more field, which holds nothing.
                    if between.is_some() && !fields.is_empty() {
                        fields.push(Cow::Borrowed(""));
                    }
                    break;
                }
                is_empty = false;
                if bytes[at] == b'"' {
                    // Up to the quote that is not doubled. Lines may end inside.
                    let mut field = String::new();
                    let mut from = at + 1;
                    let mut end = from;
                    loop {
                        match bytes.get(end) {
                            None => break,
                            Some(b'"') if bytes.get(end + 1) == Some(&b'"') => {
                                field.push_str(&self.text[from..=end]);
                                end += 2;
                                from = end;
                            }
                            Some(b'"') => break,
                            Some(b'\n') => {
                                self.line += 1;
                                end += 1;
                            }
                            Some(_) => end += 1,
                        }
                    }
                    let last = &self.text[from..end];
                    fields.push(match field.is_empty() {
                        true => Cow::Borrowed(last),
                        false => Cow::Owned(field + last),
                    });
                    at = (end + 1).min(bytes.len());
                    // What follows the quotes up to the separator is not of the field.
                    while at < bytes.len()
                        && !is_end(bytes[at])
                        && Some(bytes[at]) != between
                        && !(between.is_none() && is_space(bytes[at]))
                    {
                        at += 1;
                    }
                } else {
                    let from = at;
                    while at < bytes.len()
                        && !is_end(bytes[at])
                        && Some(bytes[at]) != between
                        && !(between.is_none() && is_space(bytes[at]))
                    {
                        at += 1;
                    }
                    fields.push(Cow::Borrowed(
                        self.text[from..at].trim_end_matches([' ', '\t']),
                    ));
                }
                match bytes.get(at) {
                    Some(&byte) if Some(byte) == between => at += 1,
                    Some(&byte) if is_end(byte) => break,
                    None => break,
                    Some(_) => {}
                }
            }
            self.row = self.at..at;
            // The end of the line: one of the two signs, or both.
            if bytes.get(at) == Some(&b'\r') {
                at += 1;
            }
            if bytes.get(at) == Some(&b'\n') {
                at += 1;
            }
            self.line += 1;
            self.at = at;
            if !is_empty || (between.is_some() && fields.len() > 1) {
                return Some(began);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str, separator: Separator) -> Vec<(usize, Vec<String>)> {
        let mut rows = Rows::new(text, separator);
        let mut fields = Vec::new();
        let mut all = Vec::new();
        while let Some(line) = rows.next(&mut fields) {
            all.push((line, fields.iter().map(|it| it.to_string()).collect()));
        }
        all
    }

    fn row(line: usize, fields: &[&str]) -> (usize, Vec<String>) {
        (line, fields.iter().map(|it| it.to_string()).collect())
    }

    #[test]
    fn rows_are_split_at_the_separator_and_quotes_hold_a_field_together() {
        let text = "a, b ,c\r\n\r\n\"d, e\",\"say \"\"f\"\"\",\n  \n\"two\nlines\",g,h";
        assert_eq!(
            rows(text, Separator::Comma),
            [
                row(1, &["a", "b", "c"]),
                row(3, &["d, e", "say \"f\"", ""]),
                row(5, &["two\nlines", "g", "h"]),
            ]
        );
        // Empty fields count, and a line of separators alone is a row.
        assert_eq!(
            rows("1;;3\n;;\n", Separator::Semicolon),
            [row(1, &["1", "", "3"]), row(2, &["", "", ""])]
        );
        assert_eq!(
            rows("  1   2\t3  \n\"a b\" c\n", Separator::Spaces),
            [row(1, &["1", "2", "3"]), row(2, &["a b", "c"])]
        );
        // Spaces are part of a field between tabs.
        assert_eq!(
            rows("old oak\t1\t\t2", Separator::Tab),
            [row(1, &["old oak", "1", "", "2"])]
        );
        // A quote that never closes takes the rest, and ends the table.
        assert_eq!(rows("a,\"b\nc", Separator::Comma), [row(1, &["a", "b\nc"])]);
    }

    #[test]
    fn only_plain_numbers_are_numbers() {
        let point = |field| number(field, DecimalMark::Point);
        let comma = |field| number(field, DecimalMark::Comma);
        assert_eq!(point(" -12.5 "), Some(-12.5));
        assert_eq!(point("1e3"), Some(1000.0));
        assert_eq!(point("+7"), Some(7.0));
        assert_eq!(comma("12,5"), Some(12.5));
        assert_eq!(comma("12"), Some(12.0));
        for not in [
            "", "-", "e", "inf", "nan", "1,5", "1.2.3", "E12", "12 5", "0x10", "1e999",
        ] {
            assert_eq!(point(not), None, "{not}");
        }
        for not in ["1.5", "1,2,3", "1,,5"] {
            assert_eq!(comma(not), None, "{not}");
        }
    }

    #[test]
    fn a_number_that_begins_with_a_zero_is_a_name() {
        let kind = |field| kind(field, DecimalMark::Point);
        assert_eq!(kind("007"), Holds::Text);
        assert_eq!(kind("0"), Holds::Whole);
        assert_eq!(kind("-12"), Holds::Whole);
        assert_eq!(kind("0.5"), Holds::Number);
        assert_eq!(kind("oak"), Holds::Text);
    }

    #[test]
    fn bytes_of_windows_1252_become_their_characters() {
        let text: String = [0x80, 0xE9, 0x41, 0x99]
            .into_iter()
            .map(windows_1252)
            .collect();
        assert_eq!(text, "\u{20AC}\u{e9}A\u{2122}");
    }
}
