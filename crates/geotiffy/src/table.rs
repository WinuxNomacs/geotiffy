//! How the commands read points from a table of text: a CSV or TXT file.

use std::error::Error;
use std::path::Path;

use clap::{Args, ValueEnum};
use geotiffy_core::{DecimalMark, Features, PointTable, Separator, TableLayout};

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
    fn is_given(&self) -> bool {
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
        let guess = table.guess(separator, decimal);
        let cannot = |why: String| format!("cannot read {} as points: {why}", file.display());
        let layout = match self.columns.as_slice() {
            [] => guess.layout().ok_or_else(|| {
                cannot(format!(
                    "{}. Name them with --columns EAST,NORTH, by their names or counted from 1. It has: {}",
                    match guess.has_header {
                        true => "its header does not say which columns hold the easting and the northing",
                        false => "it has no header to say which columns hold the easting and the northing",
                    },
                    guess.names.join(", ")
                ))
            })?,
            [east, north] => guess.with_columns(east, north, None).map_err(|it| cannot(it.to_string()))?,
            [east, north, height] => (guess.with_columns(east, north, Some(height)))
                .map_err(|it| cannot(it.to_string()))?,
            _ => return Err("--columns takes two or three columns: EAST,NORTH or EAST,NORTH,HEIGHT".into()),
        };
        let mut progress = Progress::new("Reading");
        let features = table.features(&layout, &mut |done| progress.update(done))?;
        Ok((features, layout))
    }
}
