//! Findings: what was found on a site, whatever found it, each with its place, how serious it is, what to do about it and who
//! does it. They are kept in a GeoPackage as a layer of points, which any program for maps opens, with the levels and what is
//! known about the survey beside them.

use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::{Geometry, OGRFieldType, OGRwkbGeometryType};

use crate::crs::Crs;
use crate::database::{Database, Given};
use crate::error::{Error, Result};
use crate::features::{self, Entry, Features, ShapeKind, refuse_unwritten_changes};
use crate::lines::{Field, LineFile};
use crate::new_file::NewFile;

/// The layer of a file of findings.
pub const FINDINGS_LAYER: &str = "findings";

/// The columns of a file of findings, in their order.
pub const FINDING_COLUMNS: [&str; 17] = [
    "title",
    "kind",
    "level",
    "state",
    "to_do",
    "who",
    "measured",
    "unit",
    "measured_by",
    "limit",
    "limit_is",
    "limit_from",
    "passes",
    "found",
    "note",
    "new_page",
    "photos",
];

/// How serious a finding is, in a new file: the words are the user's to change.
pub const USUAL_LEVELS: [&str; 4] = ["Watch", "Repair", "Urgent", "Safety hazard"];

/// A file has no more levels than this, and no word of a level, a kind or a unit more letters than [`MOST_FINDING_LETTERS`].
pub const MOST_FINDING_LEVELS: usize = 12;
pub const MOST_FINDING_LETTERS: usize = 60;
/// The longest text of a finding, in letters.
const MOST_TEXT: usize = 4000;
/// The most photos of one finding.
const MOST_PHOTOS: usize = 200;

/// What the file keeps about the layer.
const ABOUT: [&str; 4] = ["levels", "surveyed", "equipment", "conditions"];

/// What has become of a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FindingState {
    #[default]
    Open,
    Fixed,
    /// Somebody looked again after it was fixed.
    CheckedAgain,
}

impl FindingState {
    pub const ALL: [FindingState; 3] = [
        FindingState::Open,
        FindingState::Fixed,
        FindingState::CheckedAgain,
    ];

    /// As files and scripts name it.
    pub fn name(self) -> &'static str {
        match self {
            FindingState::Open => "open",
            FindingState::Fixed => "fixed",
            FindingState::CheckedAgain => "checked again",
        }
    }

    /// From a text that somebody may have typed: capitals and spaces around it do not count.
    pub fn named(name: &str) -> Option<FindingState> {
        let name = name.trim().to_lowercase();
        FindingState::ALL
            .into_iter()
            .find(|state| state.name() == name)
    }
}

/// Where a measurement comes from. A tape reads a low step exactly, which the surface of a drone blurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MeasuredBy {
    /// Measured on the survey.
    #[default]
    Survey,
    /// Measured on site, and typed in.
    Site,
}

impl MeasuredBy {
    pub const ALL: [MeasuredBy; 2] = [MeasuredBy::Survey, MeasuredBy::Site];

    pub fn name(self) -> &'static str {
        match self {
            MeasuredBy::Survey => "survey",
            MeasuredBy::Site => "site",
        }
    }

    pub fn named(name: &str) -> Option<MeasuredBy> {
        let name = name.trim().to_lowercase();
        MeasuredBy::ALL.into_iter().find(|by| by.name() == name)
    }
}

/// On which side of its limit a measurement passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LimitIs {
    /// The measurement may be as much as the limit, and no more.
    #[default]
    AtMost,
    AtLeast,
}

impl LimitIs {
    pub const ALL: [LimitIs; 2] = [LimitIs::AtMost, LimitIs::AtLeast];

    pub fn name(self) -> &'static str {
        match self {
            LimitIs::AtMost => "at most",
            LimitIs::AtLeast => "at least",
        }
    }

    pub fn named(name: &str) -> Option<LimitIs> {
        let name = name.trim().to_lowercase();
        LimitIs::ALL.into_iter().find(|is| is.name() == name)
    }
}

/// One thing that was found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Finding {
    /// Where it is, in the coordinates of its file.
    pub place: (f64, f64),
    pub title: String,
    /// What kind of thing it is, such as "water" or "thermal", in the words of who found it.
    pub kind: String,
    /// How serious it is: one of the levels of its file.
    pub level: Option<String>,
    pub state: FindingState,
    /// What is to be done about it.
    pub to_do: String,
    /// Who does it.
    pub who: String,
    pub measured: Option<f64>,
    /// The unit of the measurement, and of the limit.
    pub unit: String,
    pub measured_by: MeasuredBy,
    pub limit: Option<f64>,
    pub limit_is: LimitIs,
    /// The rule or the document that the limit is from. Which rule holds at a place is for the user to say.
    pub limit_from: String,
    /// The day it was found, as `2027-01-01`, or nothing.
    pub found: String,
    pub note: String,
    /// It begins a page of its own in a report.
    pub new_page: bool,
    /// The names of its photos, in the folder of photos beside the file.
    pub photos: Vec<String>,
}

impl Finding {
    /// Whether the measurement keeps the limit. `None` without one of the two.
    pub fn passes(&self) -> Option<bool> {
        let (measured, limit) = (self.measured?, self.limit?);
        Some(match self.limit_is {
            LimitIs::AtMost => measured <= limit,
            LimitIs::AtLeast => measured >= limit,
        })
    }
}

/// What is known about the survey that the findings are from: the evidence that goes with them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SurveyFacts {
    /// The day of the survey, as `2027-01-01`, or nothing.
    pub surveyed: String,
    /// The drone, the camera, and what else was used.
    pub equipment: String,
    /// The weather and the like.
    pub conditions: String,
}

/// The findings of a site.
#[derive(Debug, Clone, PartialEq)]
pub struct Findings {
    crs: Option<Crs>,
    levels: Vec<String>,
    survey: SurveyFacts,
    all: Vec<Finding>,
    /// Columns of the file that it was read from which are not of findings.
    not_kept: Vec<String>,
}

impl Findings {
    /// None yet, with the usual levels. Their places will be in the coordinates of `crs`.
    pub fn new(crs: Option<Crs>) -> Findings {
        Findings {
            crs,
            levels: USUAL_LEVELS.map(str::to_owned).to_vec(),
            survey: SurveyFacts::default(),
            all: Vec::new(),
            not_kept: Vec::new(),
        }
    }

    pub fn crs(&self) -> Option<&Crs> {
        self.crs.as_ref()
    }

    /// From the least serious to the most.
    pub fn levels(&self) -> &[String] {
        &self.levels
    }

    pub fn survey(&self) -> &SurveyFacts {
        &self.survey
    }

    pub fn all(&self) -> &[Finding] {
        &self.all
    }

    /// What the file it was read from holds that [`Findings::save`] does not write, since it is not of findings: columns by
    /// their names, and other tables and layers as "table" and the name.
    pub fn not_kept(&self) -> &[String] {
        &self.not_kept
    }

    /// Says what is known about the survey. A day is written as `2027-01-01`.
    pub fn set_survey(&mut self, survey: SurveyFacts) -> Result<()> {
        let survey = SurveyFacts {
            surveyed: date(&survey.surveyed, "the day of the survey")?,
            equipment: text(&survey.equipment, "the equipment")?,
            conditions: text(&survey.conditions, "the conditions")?,
        };
        self.survey = survey;
        Ok(())
    }

    /// Gives the levels other words, or another order, from the least serious to the most. A level that a finding has must
    /// stay: give those findings another first, or use [`Findings::rename_level`].
    pub fn set_levels(&mut self, levels: &[String]) -> Result<()> {
        let levels = checked_levels(levels)?;
        for old in &self.levels {
            let count = self.with_level(old);
            if count > 0 && !levels.iter().any(|new| same(new, old)) {
                return Err(Error::new(format!(
                    "{} still {} the level \"{old}\": give {} another level first",
                    counted(count),
                    if count == 1 { "has" } else { "have" },
                    if count == 1 { "it" } else { "them" },
                )));
            }
        }
        for finding in &mut self.all {
            if let Some(level) = &mut finding.level {
                // The spelling is that of the list.
                let new = levels.iter().find(|new| same(new, level));
                *level = new.expect("it stayed").clone();
            }
        }
        self.levels = levels;
        Ok(())
    }

    /// Gives one level another word, in the list and in every finding that has it.
    pub fn rename_level(&mut self, from: &str, to: &str) -> Result<()> {
        let Some(index) = self.levels.iter().position(|level| same(level, from)) else {
            return Err(self.no_level(from));
        };
        let mut levels = self.levels.clone();
        levels[index] = to.to_owned();
        let levels = checked_levels(&levels)?;
        for finding in &mut self.all {
            if finding.level.as_deref().is_some_and(|it| same(it, from)) {
                finding.level = Some(levels[index].clone());
            }
        }
        self.levels = levels;
        Ok(())
    }

    /// Adds a finding after the others, and returns which it is, counted from 0.
    pub fn add(&mut self, finding: Finding) -> Result<usize> {
        let finding = self.checked(finding)?;
        self.all.push(finding);
        Ok(self.all.len() - 1)
    }

    /// Puts another in the place of a finding, counted from 0.
    pub fn change(&mut self, index: usize, finding: Finding) -> Result<()> {
        self.there_is(index)?;
        self.all[index] = self.checked(finding)?;
        Ok(())
    }

    /// Takes a finding away, counted from 0. Those after it move up.
    pub fn remove(&mut self, index: usize) -> Result<Finding> {
        self.there_is(index)?;
        Ok(self.all.remove(index))
    }

    /// A finding, counted from 0.
    pub(crate) fn finding(&self, index: usize) -> Result<&Finding> {
        self.there_is(index)?;
        Ok(&self.all[index])
    }

    fn there_is(&self, index: usize) -> Result<()> {
        match index < self.all.len() {
            true => Ok(()),
            false => Err(Error::new(format!(
                "there is no finding {}: there {}",
                index + 1,
                match self.all.len() {
                    0 => "is none".to_owned(),
                    1 => "is 1".to_owned(),
                    count => format!("are {count}"),
                }
            ))),
        }
    }

    fn with_level(&self, level: &str) -> usize {
        let has = |finding: &&Finding| finding.level.as_deref().is_some_and(|it| same(it, level));
        self.all.iter().filter(has).count()
    }

    fn no_level(&self, level: &str) -> Error {
        let levels: Vec<String> = (self.levels.iter())
            .map(|level| format!("\"{level}\""))
            .collect();
        Error::new(format!(
            "there is no level \"{}\": the levels are {}",
            level.trim(),
            levels.join(", ")
        ))
    }

    /// A finding as it is kept: its texts without spaces around them, and its level as the list spells it.
    fn checked(&self, finding: Finding) -> Result<Finding> {
        let (x, y) = finding.place;
        if !x.is_finite() || !y.is_finite() {
            return Err(Error::new("a finding needs a place"));
        }
        let title = text(&finding.title, "the title")?;
        if title.is_empty() {
            return Err(Error::new("a finding needs a title"));
        }
        let level = match finding.level.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(level) => {
                let known = self.levels.iter().find(|known| same(known, level));
                Some(known.ok_or_else(|| self.no_level(level))?.clone())
            }
        };
        let number = |value: Option<f64>, what: &str| match value {
            Some(value) if !value.is_finite() => Err(Error::new(format!("{what} is not a number"))),
            value => Ok(value),
        };
        if finding.photos.len() > MOST_PHOTOS {
            return Err(Error::new(format!(
                "a finding has at most {MOST_PHOTOS} photos"
            )));
        }
        let mut photos: Vec<String> = Vec::new();
        for photo in &finding.photos {
            let photo = plain_name(photo)?;
            if !photos.contains(&photo) {
                photos.push(photo);
            }
        }
        Ok(Finding {
            place: finding.place,
            title,
            kind: word(&finding.kind, "the kind")?,
            level,
            state: finding.state,
            to_do: text(&finding.to_do, "what to do")?,
            who: text(&finding.who, "who does it")?,
            measured: number(finding.measured, "the measurement")?,
            unit: word(&finding.unit, "the unit")?,
            // How it was measured belongs to a measurement, and the side to a limit: the file has neither without its number.
            measured_by: match finding.measured {
                Some(_) => finding.measured_by,
                None => MeasuredBy::default(),
            },
            limit: number(finding.limit, "the limit")?,
            limit_is: match finding.limit {
                Some(_) => finding.limit_is,
                None => LimitIs::default(),
            },
            limit_from: text(&finding.limit_from, "where the limit is from")?,
            found: date(&finding.found, "the day it was found")?,
            note: text(&finding.note, "the note")?,
            new_page: finding.new_page,
            photos,
        })
    }

    /// Reads a file of findings: a GeoPackage with a layer "findings" of points. Columns that it lacks say nothing, but a
    /// finding needs a title and a place. A level that the list of the file lacks joins it.
    pub fn open(path: impl AsRef<Path>) -> Result<Findings> {
        let path = path.as_ref();
        read(path).map_err(|error| error.context(format_args!("cannot open {}", path.display())))
    }

    /// Writes them to a GeoPackage, reads it back, and only then lets it take the place of the file that was there.
    pub fn save(&self, result: &Path, overwrite: bool) -> Result<()> {
        self.write(result, overwrite)
            .map_err(|error| error.context(format_args!("cannot save {}", result.display())))
    }

    fn write(&self, result: &Path, overwrite: bool) -> Result<()> {
        if LineFile::named(result)? != LineFile::GeoPackage {
            return Err(Error::new(
                "findings are kept in a GeoPackage: give it a name that ends in .gpkg",
            ));
        }
        let new = NewFile::create_with(result, LineFile::GeoPackage.others(), &[], overwrite)?;
        refuse_unwritten_changes(result)?;
        let string = OGRFieldType::OFTString;
        let kinds = FINDING_COLUMNS.map(|name| match name {
            "measured" | "limit" => (name, OGRFieldType::OFTReal),
            "passes" | "new_page" => (name, OGRFieldType::OFTInteger),
            _ => (name, string),
        });
        let levels = self.levels.join("\n");
        let about = [
            levels.as_str(),
            self.survey.surveyed.as_str(),
            self.survey.equipment.as_str(),
            self.survey.conditions.as_str(),
        ];
        let about: Vec<(&str, &str)> = ABOUT.into_iter().zip(about).collect();
        let crs = self.crs.as_ref();
        LineFile::write_points(new.path(), FINDINGS_LAYER, crs, &kinds, &about, |fill| {
            for finding in &self.all {
                let mut point = Geometry::empty(OGRwkbGeometryType::wkbPoint)?;
                point.set_point_2d(0, finding.place);
                fill(&fields(finding), point)?;
            }
            Ok(())
        })?;
        let back =
            read(new.path()).map_err(|error| error.context("the new file cannot be read back"))?;
        let same = back.all == self.all && back.levels == self.levels && back.survey == self.survey;
        if !same {
            return Err(Error::new(
                "the new file does not hold all of the findings: it is not kept",
            ));
        }
        new.finish()
    }
}

/// What a file says about a finding, in [`FINDING_COLUMNS`].
fn fields(finding: &Finding) -> [Field; 17] {
    let words = |text: &str| match text.is_empty() {
        true => Field::Empty,
        false => Field::Words(text.to_owned()),
    };
    let number = |value: Option<f64>| value.map_or(Field::Empty, Field::Number);
    [
        words(&finding.title),
        words(&finding.kind),
        words(finding.level.as_deref().unwrap_or("")),
        Field::Text(finding.state.name()),
        words(&finding.to_do),
        words(&finding.who),
        number(finding.measured),
        words(&finding.unit),
        match finding.measured {
            Some(_) => Field::Text(finding.measured_by.name()),
            None => Field::Empty,
        },
        number(finding.limit),
        match finding.limit {
            Some(_) => Field::Text(finding.limit_is.name()),
            None => Field::Empty,
        },
        words(&finding.limit_from),
        (finding.passes()).map_or(Field::Empty, |passes| Field::Whole(i32::from(passes))),
        words(&finding.found),
        words(&finding.note),
        Field::Whole(i32::from(finding.new_page)),
        words(&finding.photos.join("\n")),
    ]
}

fn read(path: &Path) -> Result<Findings> {
    let layer = features::open(path, Some(FINDINGS_LAYER), &mut |_| {
        ControlFlow::Continue(())
    })?;
    let info = layer.info();
    let column = |name: &str| info.columns.iter().position(|column| column.name == name);
    let columns = FINDING_COLUMNS.map(column);
    if columns[0].is_none() {
        return Err(Error::new(
            "it is no file of findings: its layer has no column \"title\"",
        ));
    }
    let about = features::about_layer(path, FINDINGS_LAYER, &ABOUT)?;
    let [levels, surveyed, equipment, conditions] = <[Option<String>; 4]>::try_from(about)
        .expect("one for each name")
        .map(Option::unwrap_or_default);
    let levels: Vec<String> = (levels.lines())
        .map(|level| level.trim().to_owned())
        .filter(|level| !level.is_empty())
        .collect();
    let mut not_kept: Vec<String> = (info.columns.iter())
        .filter(|column| !FINDING_COLUMNS.contains(&column.name.as_str()))
        .map(|column| column.name.clone())
        .collect();
    not_kept.extend(other_tables(path)?);
    let mut findings = Findings {
        crs: info.crs.clone(),
        levels: match levels.is_empty() {
            true => USUAL_LEVELS.map(str::to_owned).to_vec(),
            false => checked_levels(&levels)?,
        },
        survey: SurveyFacts::default(),
        all: Vec::with_capacity(layer.len().min(1 << 16)),
        not_kept,
    };
    findings.set_survey(SurveyFacts {
        surveyed,
        equipment,
        conditions,
    })?;
    for feature in 0..layer.len() {
        let finding = finding_of(&layer, feature, &columns, &mut findings.levels)
            .and_then(|finding| findings.checked(finding))
            .map_err(|error| error.context(format_args!("finding {}", feature + 1)))?;
        findings.all.push(finding);
    }
    Ok(findings)
}

/// What else the GeoPackage holds, as "table" and its name: other layers, tables, and styles that another program has kept
/// in it. Saving writes the file anew with the findings alone, so they belong to what is not kept.
fn other_tables(path: &Path) -> Result<Vec<String>> {
    // More than these are not named one by one.
    const MOST: usize = 20;
    let database = Database::read(path)?;
    // The list can be a view of a file from elsewhere, which can go on for ever.
    database.give_up_after(1_000_000);
    let mut tables = database.prepare(
        "SELECT table_name FROM gpkg_contents WHERE table_name <> ? ORDER BY table_name LIMIT 21",
    )?;
    let mut names = Vec::new();
    let mut row = tables.first(&[Given::Text(FINDINGS_LAYER)])?;
    while let Some(found) = row {
        names.extend(found.text(0).map(|name| format!("table {name}")));
        row = tables.next()?;
    }
    if names.len() > MOST {
        names.truncate(MOST);
        names.push("more tables".to_owned());
    }
    Ok(names)
}

/// What a layer says about one of its features. A level that `levels` lacks joins them.
fn finding_of(
    layer: &Features,
    feature: usize,
    columns: &[Option<usize>; 17],
    levels: &mut Vec<String>,
) -> Result<Finding> {
    let entry = |name: &str| {
        let index = FINDING_COLUMNS.iter().position(|column| *column == name);
        layer.entry(feature, columns[index.expect("a column of findings")]?)
    };
    let words = |name: &str| match entry(name) {
        Some(Entry::Text(text)) => text.trim().to_owned(),
        Some(Entry::Whole(value)) => value.to_string(),
        Some(Entry::Number(value)) => value.to_string(),
        None => String::new(),
    };
    let number = |name: &str| match entry(name) {
        Some(Entry::Number(value)) => Ok(Some(value)),
        Some(Entry::Whole(value)) => Ok(Some(value as f64)),
        Some(Entry::Text(text)) if text.trim().is_empty() => Ok(None),
        Some(Entry::Text(text)) => match text.trim().parse::<f64>() {
            Ok(value) => Ok(Some(value)),
            Err(_) => Err(Error::new(format!(
                "\"{}\" in the column \"{name}\" is not a number",
                text.trim()
            ))),
        },
        None => Ok(None),
    };
    // One of a few words, or nothing, which is the first of them.
    fn one_of<T: Default>(
        text: String,
        named: impl Fn(&str) -> Option<T>,
        column: &str,
        all: &str,
    ) -> Result<T> {
        match text.is_empty() {
            true => Ok(T::default()),
            false => named(&text).ok_or_else(|| {
                Error::new(format!(
                    "\"{text}\" in the column \"{column}\" is none of {all}"
                ))
            }),
        }
    }
    let place = (layer.shapes(feature))
        .filter(|shape| shape.kind == ShapeKind::Points)
        .find_map(|shape| {
            shape
                .rings()
                .find_map(|(points, _)| points.first().copied())
        })
        .ok_or_else(|| Error::new("it has no place: a finding is a point"))?;
    let level = words("level");
    if !level.is_empty() && !levels.iter().any(|known| same(known, &level)) {
        let mut more = levels.clone();
        more.push(level.clone());
        *levels = checked_levels(&more)?;
    }
    Ok(Finding {
        place,
        title: words("title"),
        kind: words("kind"),
        level: (!level.is_empty()).then_some(level),
        state: one_of(
            words("state"),
            FindingState::named,
            "state",
            "\"open\", \"fixed\" and \"checked again\"",
        )?,
        to_do: words("to_do"),
        who: words("who"),
        measured: number("measured")?,
        unit: words("unit"),
        measured_by: one_of(
            words("measured_by"),
            MeasuredBy::named,
            "measured_by",
            "\"survey\" and \"site\"",
        )?,
        limit: number("limit")?,
        limit_is: one_of(
            words("limit_is"),
            LimitIs::named,
            "limit_is",
            "\"at most\" and \"at least\"",
        )?,
        limit_from: words("limit_from"),
        // A column of days, as other programs make it, is read with strokes between the numbers.
        found: match words("found") {
            day if day.len() == 10 && day.is_ascii() && &day[4..5] == "/" && &day[7..8] == "/" => {
                day.replace('/', "-")
            }
            day => day,
        },
        note: words("note"),
        new_page: number("new_page")?.is_some_and(|it| it != 0.0),
        photos: (words("photos").lines())
            .map(|photo| photo.trim().to_owned())
            .filter(|photo| !photo.is_empty())
            .collect(),
    })
}

/// Whether two words are the same level: capitals do not count.
fn same(one: &str, other: &str) -> bool {
    one.trim().to_lowercase() == other.trim().to_lowercase()
}

fn counted(findings: usize) -> String {
    match findings {
        1 => "1 finding".to_owned(),
        count => format!("{count} findings"),
    }
}

/// Levels as they are kept: each a word of its own, and not too many of them.
fn checked_levels(levels: &[String]) -> Result<Vec<String>> {
    let mut checked: Vec<String> = Vec::new();
    for level in levels {
        let level = word(level, "a level")?;
        if level.is_empty() {
            return Err(Error::new("a level needs a word"));
        }
        if checked.iter().any(|other| same(other, &level)) {
            return Err(Error::new(format!("the level \"{level}\" is there twice")));
        }
        checked.push(level);
    }
    match checked.len() {
        0 => Err(Error::new("findings need at least one level")),
        count if count > MOST_FINDING_LEVELS => Err(Error::new(format!(
            "there are {count} levels, and {MOST_FINDING_LEVELS} is the most"
        ))),
        _ => Ok(checked),
    }
}

/// A text without the spaces around it, which is not longer than a file keeps.
fn text(text: &str, what: &str) -> Result<String> {
    let text = text.trim();
    match text.chars().count() > MOST_TEXT {
        true => Err(Error::new(format!(
            "{what} is longer than {MOST_TEXT} letters"
        ))),
        false => Ok(text.to_owned()),
    }
}

/// A short text on one line.
fn word(word: &str, what: &str) -> Result<String> {
    let word = word.trim();
    if word.chars().count() > MOST_FINDING_LETTERS {
        return Err(Error::new(format!(
            "{what} is longer than {MOST_FINDING_LETTERS} letters"
        )));
    }
    match word.chars().any(char::is_control) {
        true => Err(Error::new(format!("{what} is more than one line"))),
        false => Ok(word.to_owned()),
    }
}

/// A day as `2027-01-01`, or nothing.
fn date(text: &str, what: &str) -> Result<String> {
    let text = text.trim();
    let is_day = || {
        let bytes = text.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return false;
        }
        let part = |from: usize, to: usize| {
            let digits = &text[from..to];
            match digits.bytes().all(|digit| digit.is_ascii_digit()) {
                true => digits.parse::<u32>().ok(),
                false => None,
            }
        };
        let (Some(year), Some(month), Some(day)) = (part(0, 4), part(5, 7), part(8, 10)) else {
            return false;
        };
        let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap => 29,
            2 => 28,
            _ => return false,
        };
        (1..=days).contains(&day)
    };
    match text.is_empty() || (text.is_ascii() && is_day()) {
        true => Ok(text.to_owned()),
        false => Err(Error::new(format!(
            "{what} is \"{text}\": a day is written as 2027-01-31"
        ))),
    }
}

/// The name of a photo, which lies in the folder of photos and nowhere else: a name from a file could otherwise lead out of it.
pub(crate) fn plain_name(name: &str) -> Result<String> {
    let name = name.trim();
    let is_plain = !name.is_empty()
        && name.chars().count() <= 255
        && name != "."
        && name != ".."
        // Windows opens "a.jpg." as "a.jpg", whose marks would then be looked for under another name.
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|it| it.is_control() || matches!(it, '/' | '\\' | ':'));
    match is_plain {
        true => Ok(name.to_owned()),
        false => Err(Error::new(format!(
            "the photo \"{}\" is not the plain name of a file",
            name.chars().take(80).collect::<String>()
        ))),
    }
}
