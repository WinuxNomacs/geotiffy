//! How the commands read points from a table of text: a CSV or TXT file.

use std::error::Error;
use std::path::Path;

use clap::{Args, ValueEnum};
use geotiffy_core::{
    DecimalMark, Features, PointTable, Separator, TableColumn, TableLayout, TableReading,
};

use crate::progress::Progress;

/// What a table does not say of itself, or says wrong.
#[derive(Args, Default)]
pub struct HowToRead {
    /// For a CSV or TXT file: the columns of easting and northing, and of the height if there is one, by their names in
    /// the header or counted from 1, as in "x,y,z" or "3,2"
    #[arg(long, value_name = "EAST,NORTH[,HEIGHT]", value_delimiter = ',')]
    columns: Vec<String>,
    /// For a CSV or TXT file: what stands between its fields, when the guess is wrong
    #[arg(long, value_enum)]
    separator: Option<Between>,
    /// For a CSV or TXT file: what stands before the decimals of its numbers, when the guess is wrong
    #[arg(long, value_enum)]
    decimal: Option<Mark>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Between {
    Comma,
    Semicolon,
    Tab,
    Spaces,
}

#[derive(Clone, Copy, ValueEnum)]
enum Mark {
    Point,
    Comma,
}

impl HowToRead {
    pub fn is_given(&self) -> bool {
        !self.columns.is_empty() || self.separator.is_some() || self.decimal.is_some()
    }

    /// Other files say all of this themselves.
    pub fn refuse_for(&self, file: &Path) -> Result<(), Box<dyn Error>> {
        match self.is_given() {
            true => Err(format!(
                "--columns, --separator and --decimal are for CSV and TXT files, and {} is none",
                file.display()
            )
            .into()),
            false => Ok(()),
        }
    }

    /// The points of a table, and how it was read.
    pub fn read(&self, file: &Path) -> Result<(Features, TableLayout), Box<dyn Error>> {
        let table = PointTable::read(file)?;
        let layout = self.layout(&table)?;
        let mut progress = Progress::new("Reading");
        let features = table.features(&layout, &mut |done| progress.update(done))?;
        Ok((features, layout))
    }

    /// How a table is read, as a layer keeps it. The table is read for it, and let go.
    pub fn reading(&self, file: &Path) -> Result<TableReading, Box<dyn Error>> {
        let table = PointTable::read(file)?;
        Ok(table.reading(&self.layout(&table)?))
    }

    fn layout(&self, table: &PointTable) -> Result<TableLayout, Box<dyn Error>> {
        let separator = self.separator.map(|it| match it {
            Between::Comma => Separator::Comma,
            Between::Semicolon => Separator::Semicolon,
            Between::Tab => Separator::Tab,
            Between::Spaces => Separator::Spaces,
        });
        let decimal = self.decimal.map(|it| match it {
            Mark::Point => DecimalMark::Point,
            Mark::Comma => DecimalMark::Comma,
        });
        // A number is a column counted from 1, and anything else a name of the header.
        let columns = self
            .columns
            .iter()
            .map(|column| match column.trim().parse() {
                Ok(number) => TableColumn::Numbered(number),
                Err(_) => TableColumn::Named(column.clone()),
            });
        let columns: Vec<TableColumn> = columns.collect();
        Ok(table.layout_with(separator, decimal, None, &columns, "--columns EAST,NORTH")?)
    }
}
