//! Findings: what was found on a site, read from their file and written to it.

use std::path::PathBuf;

use geotiffy_core::{
    Finding, FindingState, Findings, LimitIs, MeasuredBy, PhotoFacts, SurveyFacts,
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
    py.detach(|| findings.save(&file, overwrite))
        .map_err(failed)?;
    read_findings(py, file)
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
