//! Findings: what was found on a site, read from their file and written to it.

use std::path::{Path, PathBuf};

use geotiffy_core::{
    Finding, FindingState, Findings, FindingsReport, LimitIs, MarkColour, MarkKind, MeasuredBy,
    PerPage, PhotoFacts, PhotoMark, Raster, SurveyFacts,
};
use pyo3::prelude::*;

use crate::crs::{Described, describe, read};
use crate::{Error, failed};

/// A finding: its place; its title, kind, level and state; what to do and who does it; the measurement, the unit and where it is
/// from; the limit, its side and where it is from; the day, the note and whether it begins a page; and its photos.
type Told = (
    (f64, f64),
    (String, String, Option<String>, String),
    (String, String),
    (Option<f64>, String, String),
    (Option<f64>, String, String),
    (String, String, bool),
    Vec<String>,
);

/// The day of the survey, the equipment and the conditions.
type ToldSurvey = (String, String, String);

/// The coordinate system, the levels, the survey, the findings, and the columns that are not of findings.
type ToldFindings = (
    Option<Described>,
    Vec<String>,
    ToldSurvey,
    Vec<Told>,
    Vec<String>,
);

fn told(finding: &Finding) -> Told {
    let finding = finding.clone();
    (
        finding.place,
        (
            finding.title,
            finding.kind,
            finding.level,
            finding.state.name().to_owned(),
        ),
        (finding.to_do, finding.who),
        (
            finding.measured,
            finding.unit,
            finding.measured_by.name().to_owned(),
        ),
        (
            finding.limit,
            finding.limit_is.name().to_owned(),
            finding.limit_from,
        ),
        (finding.found, finding.note, finding.new_page),
        finding.photos,
    )
}

/// One of a few words.
fn one_of<T>(word: &str, named: fn(&str) -> Option<T>, what: &str, all: &str) -> PyResult<T> {
    named(word).ok_or_else(|| Error::new_err(format!("{what} \"{word}\" is none of {all}")))
}

fn limit_is(word: &str) -> PyResult<LimitIs> {
    one_of(
        word,
        LimitIs::named,
        "the side of the limit",
        "\"at most\" and \"at least\"",
    )
}

fn finding(told: Told) -> PyResult<Finding> {
    let (place, (title, kind, level, state), (to_do, who), measured, limit, last, photos) = told;
    let (measured, unit, measured_by) = measured;
    let (limit, side, limit_from) = limit;
    let (found, note, new_page) = last;
    Ok(Finding {
        place,
        title,
        kind,
        level,
        state: one_of(
            &state,
            FindingState::named,
            "the state",
            "\"open\", \"fixed\" and \"checked again\"",
        )?,
        to_do,
        who,
        measured,
        unit,
        measured_by: one_of(
            &measured_by,
            MeasuredBy::named,
            "where the measurement is from,",
            "\"survey\" and \"site\"",
        )?,
        limit,
        limit_is: limit_is(&side)?,
        limit_from,
        found,
        note,
        new_page,
        photos,
    })
}

/// Reads a file of findings.
#[pyfunction]
pub fn read_findings(py: Python, file: PathBuf) -> PyResult<ToldFindings> {
    let findings = py.detach(|| Findings::open(&file)).map_err(failed)?;
    let survey = findings.survey().clone();
    Ok((
        findings.crs().map(describe),
        findings.levels().to_vec(),
        (survey.surveyed, survey.equipment, survey.conditions),
        findings.all().iter().map(told).collect(),
        findings.not_kept().to_vec(),
    ))
}

/// Writes findings to a file, which takes the place of one that is there only when `overwrite` says so. Returns them as the file
/// keeps them.
#[pyfunction]
pub fn write_findings(
    py: Python,
    file: PathBuf,
    crs: Option<String>,
    levels: Vec<String>,
    survey: ToldSurvey,
    all: Vec<Told>,
    overwrite: bool,
) -> PyResult<ToldFindings> {
    let findings = built(py, crs, levels, survey, all)?;
    py.detach(|| findings.save(&file, overwrite))
        .map_err(failed)?;
    read_findings(py, file)
}

/// Findings as the engine holds them, which says what it cannot hold.
fn built(
    py: Python,
    crs: Option<String>,
    levels: Vec<String>,
    survey: ToldSurvey,
    all: Vec<Told>,
) -> PyResult<Findings> {
    let mut findings = Findings::new(read(crs)?);
    findings.set_levels(&levels).map_err(failed)?;
    let (surveyed, equipment, conditions) = survey;
    let survey = SurveyFacts {
        surveyed,
        equipment,
        conditions,
    };
    findings.set_survey(survey).map_err(failed)?;
    for (index, told) in all.into_iter().enumerate() {
        let added = finding(told).and_then(|finding| findings.add(finding).map_err(failed));
        added.map_err(|error| {
            Error::new_err(format!("finding {}: {}", index + 1, error.value(py)))
        })?;
    }
    Ok(findings)
}

/// The findings themselves: their coordinate system, levels, survey and all of them.
type Whole = (Option<String>, Vec<String>, ToldSurvey, Vec<Told>);

/// Writes the report of findings as a page for a browser. `file` is their file, beside which the photos are, `under` a raster for
/// the map, and `per_page` how many a printed page holds: "1", "2" or "fit".
#[pyfunction]
#[expect(clippy::too_many_arguments)]
pub fn write_findings_report(
    py: Python,
    whole: Whole,
    result: PathBuf,
    file: Option<PathBuf>,
    under: Option<PathBuf>,
    per_page: &str,
    title: &str,
    overwrite: bool,
) -> PyResult<()> {
    let (crs, levels, survey, all) = whole;
    let findings = built(py, crs, levels, survey, all)?;
    let per_page = one_of(
        per_page,
        PerPage::named,
        "how many findings a page holds,",
        "1, 2 and \"fit\"",
    )?;
    py.detach(|| {
        let raster = under.as_ref().map(Raster::open).transpose()?;
        let report = findings.report(&FindingsReport {
            title,
            file: file.as_deref(),
            under: raster.as_ref(),
            per_page,
        })?;
        let sources: Vec<&Path> = file.iter().chain(&under).map(PathBuf::as_path).collect();
        report.save(&result, &sources, overwrite)
    })
    .map_err(failed)
}

/// Writes findings as a table of text for a spreadsheet.
#[pyfunction]
pub fn write_findings_csv(
    py: Python,
    whole: Whole,
    result: PathBuf,
    overwrite: bool,
) -> PyResult<()> {
    let (crs, levels, survey, all) = whole;
    let findings = built(py, crs, levels, survey, all)?;
    py.detach(|| findings.save_csv(&result, &[], overwrite))
        .map_err(failed)
}

/// Whether a measurement keeps its limit, on the side that is named.
#[pyfunction]
pub fn finding_passes(measured: f64, limit: f64, side: &str) -> PyResult<bool> {
    let finding = Finding {
        measured: Some(measured),
        limit: Some(limit),
        limit_is: limit_is(side)?,
        ..Finding::default()
    };
    Ok(finding.passes().expect("it has both"))
}

/// What a photo says about itself: its place as longitude and latitude, its height, where the camera looked, when it was taken,
/// the camera, its width and height in pixels, and how it is to be turned.
type ToldPhoto = (
    Option<(f64, f64)>,
    Option<f64>,
    Option<f64>,
    String,
    String,
    (usize, usize),
    u8,
);

/// Reads what a photo says about itself.
#[pyfunction]
pub fn photo_facts(py: Python, photo: PathBuf) -> PyResult<ToldPhoto> {
    let facts: PhotoFacts = py
        .detach(|| geotiffy_core::photo_facts(&photo))
        .map_err(failed)?;
    Ok((
        facts.place,
        facts.height,
        facts.direction,
        facts.taken,
        facts.camera,
        (facts.width, facts.height_in_pixels),
        facts.orientation,
    ))
}

/// Copies a photo into the folder beside a file of findings, and returns the name of the copy.
#[pyfunction]
pub fn keep_photo(py: Python, findings: PathBuf, photo: PathBuf) -> PyResult<String> {
    py.detach(|| geotiffy_core::keep_photo(&findings, &photo))
        .map_err(failed)
}

/// A mark on a photo: its kind, its place, its other end or corner, its words and its colour.
type ToldMark = (String, (f64, f64), Option<(f64, f64)>, String, String);

/// The marks of a photo, from the file beside it.
#[pyfunction]
pub fn photo_marks(py: Python, photo: PathBuf) -> PyResult<Vec<ToldMark>> {
    let marks = py
        .detach(|| geotiffy_core::photo_marks(&photo))
        .map_err(failed)?;
    let told = marks.into_iter().map(|mark| {
        let (kind, colour) = (mark.kind.name().to_owned(), mark.colour.name().to_owned());
        (kind, mark.from, mark.to, mark.words, colour)
    });
    Ok(told.collect())
}

/// Keeps marks in the file beside a photo, in place of those it had.
#[pyfunction]
pub fn keep_marks(py: Python, photo: PathBuf, marks: Vec<ToldMark>) -> PyResult<()> {
    let marks: Vec<PhotoMark> = (marks.into_iter())
        .map(|(kind, from, to, words, colour)| {
            let unknown =
                |what: &str, name: &str| Error::new_err(format!("unknown {what}: {name}"));
            Ok(PhotoMark {
                kind: MarkKind::named(&kind).ok_or_else(|| unknown("kind of mark", &kind))?,
                from,
                to,
                words,
                colour: (MarkColour::named(&colour))
                    .ok_or_else(|| unknown("colour of a mark", &colour))?,
            })
        })
        .collect::<PyResult<_>>()?;
    py.detach(|| geotiffy_core::keep_marks(&photo, &marks))
        .map_err(failed)
}

/// Saves a photo with its marks on it as a picture of its own.
#[pyfunction]
pub fn save_marked(
    py: Python,
    photo: PathBuf,
    result: PathBuf,
    longest: usize,
    overwrite: bool,
) -> PyResult<()> {
    py.detach(|| geotiffy_core::save_marked(&photo, &result, longest, overwrite))
        .map_err(failed)
}

/// The folder of the photos of a file of findings.
#[pyfunction]
pub fn photo_folder(findings: PathBuf) -> PathBuf {
    geotiffy_core::photo_folder(&findings)
}

/// Which of these places, in a coordinate system, is nearest to a longitude and latitude, and how far in metres.
#[pyfunction]
pub fn nearest_finding(
    py: Python,
    crs: Option<String>,
    places: Vec<(f64, f64)>,
    to: (f64, f64),
) -> PyResult<Option<(usize, f64)>> {
    let mut findings = Findings::new(read(crs)?);
    for place in places {
        let finding = Finding {
            place,
            title: "one".to_owned(),
            ..Finding::default()
        };
        findings.add(finding).map_err(failed)?;
    }
    py.detach(|| findings.nearest(to)).map_err(failed)
}
