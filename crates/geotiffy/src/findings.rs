//! The command for a file of findings: what was found on a site, each with its place, how serious it is and what to do.

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{
    Crs, Finding, FindingState, Findings, FindingsReport, LimitIs, MeasuredBy, PerPage,
    SurveyFacts, convert_points, photo_facts, photo_folder,
};
use serde_json::{Value, json};

use crate::convert::{epsg, wrong};
use crate::info::shown;
use crate::output::{note, number, print, print_json};
use crate::water::place;

#[derive(Args)]
pub struct Arguments {
    /// The file of findings, a GeoPackage. Without anything else, its findings are listed
    file: PathBuf,
    /// Make the file, with no finding yet
    #[arg(long, conflicts_with_all = ["change", "remove", "drop_others"])]
    new: bool,
    /// For --new: the EPSG code of the coordinate system that the places of the findings are in
    #[arg(long, value_name = "EPSG", value_parser = epsg, requires = "new")]
    crs: Option<u32>,
    /// For --new, --report and --csv: take the place of a file that is there already
    #[arg(long)]
    overwrite: bool,
    /// Add a finding, at --at or --at-photo and with --title
    #[arg(long, requires = "title", conflicts_with_all = ["change", "remove"])]
    add: bool,
    /// Change a finding, by its number in the list: what is given takes the place of what it has
    #[arg(long, value_name = "NUMBER", conflicts_with = "remove")]
    change: Option<usize>,
    /// Take a finding away, by its number in the list. Those after it move up
    #[arg(long, value_name = "NUMBER")]
    remove: Option<usize>,
    /// Where the finding is, as easting and northing, or longitude and latitude
    #[arg(long, value_name = "X,Y", value_parser = place, allow_hyphen_values = true)]
    at: Option<(f64, f64)>,
    /// The EPSG code of the coordinate system that --at is given in, if it is another than that of the file
    #[arg(long, value_name = "EPSG", value_parser = epsg, requires = "at")]
    at_crs: Option<u32>,
    /// Where the finding is, as a photo that says where it was taken. The finding gets the photo, as with --photo, and
    /// with --add the day of the photo unless --found says another
    #[arg(long, value_name = "PHOTO", conflicts_with = "at")]
    at_photo: Option<PathBuf>,
    /// A photo of the finding, a JPEG or PNG picture: it is copied into the folder beside the file, and the original
    /// stays as it is. Can be given several times
    #[arg(long, value_name = "PHOTO")]
    photo: Vec<PathBuf>,
    /// Take a photo from the finding, by its name in the list. Its copy stays in the folder. Can be given several times
    #[arg(long, value_name = "NAME", requires = "change")]
    remove_photo: Vec<String>,
    #[arg(long, value_name = "TEXT")]
    title: Option<String>,
    /// What kind of thing it is, such as water or thermal, in your own words
    #[arg(long, value_name = "WORD")]
    kind: Option<String>,
    /// How serious it is: one of the levels of the file, or "none"
    #[arg(long, value_name = "LEVEL")]
    level: Option<String>,
    /// What has become of it: open, fixed or "checked again"
    #[arg(long, value_name = "STATE", value_parser = state)]
    state: Option<FindingState>,
    /// What is to be done about it
    #[arg(long, value_name = "TEXT")]
    to_do: Option<String>,
    /// Who does it
    #[arg(long, value_name = "TEXT")]
    who: Option<String>,
    /// What was measured, in --unit, or "none"
    #[arg(long, value_name = "NUMBER", value_parser = measure, allow_hyphen_values = true)]
    measured: Option<Measure>,
    /// The unit of the measurement and of its limit, such as in, mm or %
    #[arg(long, value_name = "UNIT")]
    unit: Option<String>,
    /// Where the measurement is from: the survey, or the site, with a tape
    #[arg(long, value_name = "survey|site", value_parser = measured_by)]
    measured_by: Option<MeasuredBy>,
    /// The limit for the measurement, in --unit, or "none"
    #[arg(long, value_name = "NUMBER", value_parser = measure, allow_hyphen_values = true)]
    limit: Option<Measure>,
    /// On which side of the limit the measurement passes: "at most" or "at least"
    #[arg(long, value_name = "SIDE", value_parser = limit_is)]
    limit_is: Option<LimitIs>,
    /// The rule or the document that the limit is from. Which rule holds at a place is yours to say
    #[arg(long, value_name = "TEXT")]
    limit_from: Option<String>,
    /// The day it was found, as 2027-01-31
    #[arg(long, value_name = "DAY")]
    found: Option<String>,
    #[arg(long, value_name = "TEXT")]
    note: Option<String>,
    /// Whether it begins a page of its own in a report
    #[arg(long, value_name = "yes|no", value_parser = yes_or_no)]
    new_page: Option<bool>,
    /// The levels of the file in your own words, from the least serious to the most, with commas between them. A level
    /// that findings have must stay: see --rename-level
    #[arg(long, value_name = "LEVELS", value_delimiter = ',')]
    levels: Option<Vec<String>>,
    /// Give a level another word, in the list and in every finding that has it, as in "Urgent=At once". Can be given
    /// several times
    #[arg(long, value_name = "OLD=NEW", value_parser = renaming)]
    rename_level: Vec<(String, String)>,
    /// The day of the survey that the findings are from, as 2027-01-31
    #[arg(long, value_name = "DAY")]
    surveyed: Option<String>,
    /// The drone, the camera and what else was used
    #[arg(long, value_name = "TEXT")]
    equipment: Option<String>,
    /// The weather and the like on the day of the survey
    #[arg(long, value_name = "TEXT")]
    conditions: Option<String>,
    /// Write the report of the findings, with their photos, as a page for a browser: a file whose name ends in .html
    #[arg(long, value_name = "FILE")]
    report: Option<PathBuf>,
    /// For --report: what stands at its top, in place of "Findings"
    #[arg(long, value_name = "TEXT", requires = "report")]
    report_title: Option<String>,
    /// For --report: how many findings a printed page holds: 1, 2, or as many as fit
    #[arg(long, value_name = "1|2|fit", value_parser = per_page, requires = "report")]
    per_page: Option<PerPage>,
    /// For --report: a raster that its map shows under the numbers, such as the orthophoto
    #[arg(long, value_name = "RASTER", requires = "report")]
    under: Option<PathBuf>,
    /// Write the findings as a table of text for a spreadsheet: a file whose name ends in .csv
    #[arg(long, value_name = "FILE")]
    csv: Option<PathBuf>,
    /// Go on though the file has columns that are not of findings, which a change does not keep
    #[arg(long)]
    drop_others: bool,
    /// Print JSON, for scripts
    #[arg(long)]
    json: bool,
}

fn state(text: &str) -> Result<FindingState, String> {
    FindingState::named(text)
        .ok_or_else(|| "it is one of open, fixed and \"checked again\"".to_owned())
}

fn per_page(text: &str) -> Result<PerPage, String> {
    PerPage::named(text).ok_or_else(|| "a printed page holds 1, 2 or fit".to_owned())
}

fn measured_by(text: &str) -> Result<MeasuredBy, String> {
    MeasuredBy::named(text).ok_or_else(|| "it is survey or site".to_owned())
}

fn limit_is(text: &str) -> Result<LimitIs, String> {
    LimitIs::named(text).ok_or_else(|| "it is \"at most\" or \"at least\"".to_owned())
}

fn yes_or_no(text: &str) -> Result<bool, String> {
    match text.trim() {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err("it is yes or no".to_owned()),
    }
}

/// A number, or "none", which takes the one that is there away.
#[derive(Clone, Copy)]
struct Measure(Option<f64>);

fn measure(text: &str) -> Result<Measure, String> {
    match text.trim() {
        "none" => Ok(Measure(None)),
        text => (text.parse().ok())
            .filter(|value: &f64| value.is_finite())
            .map(|value| Measure(Some(value)))
            .ok_or_else(|| "it is a number, or none".to_owned()),
    }
}

fn renaming(text: &str) -> Result<(String, String), String> {
    (text.split_once('='))
        .map(|(old, new)| (old.trim().to_owned(), new.trim().to_owned()))
        .filter(|(old, new)| !old.is_empty() && !new.is_empty())
        .ok_or_else(|| {
            "it takes the old word, '=' and the new one, such as Urgent=At once".to_owned()
        })
}

impl Arguments {
    /// Whether anything is given that a finding has.
    fn has_fields(&self) -> bool {
        self.at.is_some()
            || self.at_photo.is_some()
            || !self.photo.is_empty()
            || self.title.is_some()
            || self.kind.is_some()
            || self.level.is_some()
            || self.state.is_some()
            || self.to_do.is_some()
            || self.who.is_some()
            || self.measured.is_some()
            || self.unit.is_some()
            || self.measured_by.is_some()
            || self.limit.is_some()
            || self.limit_is.is_some()
            || self.limit_from.is_some()
            || self.found.is_some()
            || self.note.is_some()
            || self.new_page.is_some()
    }

    /// Whether anything is given that changes what the file says beside its findings.
    fn changes_file(&self) -> bool {
        self.levels.is_some()
            || !self.rename_level.is_empty()
            || self.surveyed.is_some()
            || self.equipment.is_some()
            || self.conditions.is_some()
    }

    /// A finding with what is given in place of what it has.
    fn over(&self, finding: Finding, place: Option<(f64, f64)>) -> Finding {
        let text = |given: &Option<String>, had: String| given.clone().unwrap_or(had);
        Finding {
            place: place.unwrap_or(finding.place),
            title: text(&self.title, finding.title),
            kind: text(&self.kind, finding.kind),
            level: match self.level.as_deref().map(str::trim) {
                Some("none") => None,
                Some(level) => Some(level.to_owned()),
                None => finding.level,
            },
            state: self.state.unwrap_or(finding.state),
            to_do: text(&self.to_do, finding.to_do),
            who: text(&self.who, finding.who),
            measured: self.measured.map_or(finding.measured, |given| given.0),
            unit: text(&self.unit, finding.unit),
            measured_by: self.measured_by.unwrap_or(finding.measured_by),
            limit: self.limit.map_or(finding.limit, |given| given.0),
            limit_is: self.limit_is.unwrap_or(finding.limit_is),
            limit_from: text(&self.limit_from, finding.limit_from),
            found: text(&self.found, finding.found),
            note: text(&self.note, finding.note),
            new_page: self.new_page.unwrap_or(finding.new_page),
            photos: finding.photos,
        }
    }
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let changes_one = arguments.add || arguments.change.is_some();
    if arguments.has_fields() && !changes_one {
        wrong("say which finding that is for: --add for a new one, or --change with its number");
    }
    let writes = arguments.report.is_some() || arguments.csv.is_some();
    if arguments.overwrite && !arguments.new && !writes {
        wrong("--overwrite is for --new, --report and --csv, and none of them is given");
    }
    if arguments.new && arguments.file.exists() && !arguments.overwrite {
        return Err(format!(
            "{} exists already: --overwrite replaces it",
            arguments.file.display()
        )
        .into());
    }
    // Before anything is changed: a script that tries again would make the change twice.
    for file in arguments.report.iter().chain(&arguments.csv) {
        if !arguments.overwrite && file.exists() {
            return Err(format!("cannot write {}: it exists already", file.display()).into());
        }
    }
    let changes =
        arguments.new || changes_one || arguments.remove.is_some() || arguments.changes_file();
    let mut findings = match arguments.new {
        true => Findings::new(arguments.crs.map(Crs::from_epsg).transpose()?),
        false => Findings::open(&arguments.file)?,
    };
    if changes && !findings.not_kept().is_empty() && !arguments.drop_others {
        let names: Vec<String> = (findings.not_kept().iter())
            .map(|name| format!("\"{}\"", shown(name)))
            .collect();
        return Err(format!(
            "{} holds what is not of findings, which a change does not keep: {}. --drop-others goes on without it",
            arguments.file.display(),
            names.join(", ")
        )
        .into());
    }
    for (old, new) in &arguments.rename_level {
        findings.rename_level(old, new)?;
    }
    if let Some(levels) = &arguments.levels {
        findings.set_levels(levels)?;
    }
    if arguments.surveyed.is_some()
        || arguments.equipment.is_some()
        || arguments.conditions.is_some()
    {
        let had = findings.survey().clone();
        findings.set_survey(SurveyFacts {
            surveyed: arguments.surveyed.clone().unwrap_or(had.surveyed),
            equipment: arguments.equipment.clone().unwrap_or(had.equipment),
            conditions: arguments.conditions.clone().unwrap_or(had.conditions),
        })?;
    }
    let place = match (arguments.at, arguments.at_crs) {
        (Some(at), Some(code)) => {
            let Some(own) = findings.crs() else {
                return Err(
                    "the file names no coordinate system, so --at cannot be converted to it".into(),
                );
            };
            let converted = convert_points(&Crs::from_epsg(code)?, own, &[at])?;
            Some(converted[0].ok_or("--at has no place in the coordinate system of the file")?)
        }
        (at, _) => at,
    };
    let mut taken = None;
    let place = match &arguments.at_photo {
        Some(photo) => {
            let facts = photo_facts(photo)?;
            let Some(at) = facts.place else {
                return Err(format!("{} does not say where it was taken", photo.display()).into());
            };
            taken = facts.taken.split(' ').next().map(str::to_owned);
            let converted = match findings.crs() {
                Some(own) => convert_points(&Crs::from_epsg(4326)?, own, &[at])?[0],
                None => Some(at),
            };
            Some(converted.ok_or("the photo has no place in the coordinate system of the file")?)
        }
        None => place,
    };
    if arguments.add && place.is_none() {
        wrong("--add needs the place of the finding: --at, or --at-photo");
    }
    let mut done = None;
    let mut changed = None;
    if arguments.add {
        let mut new = arguments.over(Finding::default(), place);
        if arguments.found.is_none() {
            new.found = taken.filter(|day| !day.is_empty()).unwrap_or_default();
        }
        let number = findings.add(new)?;
        changed = Some(number);
        done = Some(format!("Added finding {}", number + 1));
    }
    if let Some(number) = arguments.change {
        let index = number.checked_sub(1).ok_or("findings are counted from 1")?;
        // The engine says how many there are.
        let had = findings.all().get(index).cloned().unwrap_or_default();
        findings.change(index, arguments.over(had, place))?;
        changed = Some(index);
        done = Some(format!("Changed finding {number}"));
    }
    if let Some(index) = changed {
        for name in &arguments.remove_photo {
            findings.remove_photo(index, name)?;
        }
        for photo in arguments.at_photo.iter().chain(&arguments.photo) {
            findings.add_photo(index, &arguments.file, photo)?;
        }
    }
    if let Some(number) = arguments.remove {
        let index = number.checked_sub(1).ok_or("findings are counted from 1")?;
        let removed = findings.remove(index)?;
        done = Some(format!(
            "Removed finding {number}, \"{}\"",
            shown(&removed.title)
        ));
    }
    if changes {
        findings.save(&arguments.file, !arguments.new || arguments.overwrite)?;
        // As the file is now: without the columns that were not kept.
        findings = Findings::open(&arguments.file)?;
    }
    if let Some(file) = &arguments.report {
        let under = (arguments.under.as_ref()).map(crate::sources::open);
        let under = under.transpose()?;
        let report = findings.report(&FindingsReport {
            title: arguments.report_title.as_deref().unwrap_or_default(),
            file: Some(&arguments.file),
            under: under.as_ref(),
            per_page: arguments.per_page.unwrap_or_default(),
        })?;
        let mut sources = vec![arguments.file.as_path()];
        sources.extend(arguments.under.as_deref());
        report.save(file, &sources, arguments.overwrite)?;
    }
    if let Some(file) = &arguments.csv {
        findings.save_csv(file, &[&arguments.file], arguments.overwrite)?;
    }
    if arguments.json {
        return print_json(&as_json(arguments, &findings));
    }
    for file in arguments.report.iter().chain(&arguments.csv) {
        note(format_args!("Wrote {}", file.display()));
    }
    let changes = changes || writes;
    match (changes, done) {
        (true, Some(done)) => note_done(&done, arguments),
        (true, None) if arguments.new => note_done("Made", arguments),
        (true, None) if !writes || arguments.changes_file() => note_done("Changed", arguments),
        (true, None) => {}
        (false, _) => {}
    }
    match changes {
        true => Ok(()),
        false => print(&as_text(arguments, &findings)),
    }
}

fn note_done(done: &str, arguments: &Arguments) {
    match done {
        "Made" | "Changed" => note(format_args!("{done} {}", arguments.file.display())),
        done => note(format_args!("{done} in {}", arguments.file.display())),
    }
}

/// The measurement against its limit, as "1.25 in, at most 0.5 in: fails".
fn measured_text(finding: &Finding) -> String {
    let with_unit = |value: f64| match finding.unit.is_empty() {
        true => format!("{value}"),
        false => format!("{value} {}", shown(&finding.unit)),
    };
    let mut text = String::new();
    if let Some(measured) = finding.measured {
        let _ = write!(
            text,
            "{} ({})",
            with_unit(measured),
            finding.measured_by.name()
        );
    }
    if let Some(limit) = finding.limit {
        let between = if text.is_empty() { "" } else { ", " };
        let _ = write!(
            text,
            "{between}{} {}",
            finding.limit_is.name(),
            with_unit(limit)
        );
    }
    match finding.passes() {
        Some(true) => text.push_str(": passes"),
        Some(false) => text.push_str(": fails"),
        None => {}
    }
    text
}

fn as_text(arguments: &Arguments, findings: &Findings) -> String {
    let all = findings.all();
    let mut text = String::new();
    let mut line = |name: &str, value: &str| {
        let _ = writeln!(text, "{name:<12}{value}");
    };
    line("File", &arguments.file.display().to_string());
    line(
        "CRS",
        &findings
            .crs()
            .map_or("none".to_owned(), |crs| crs.text(true)),
    );
    let count = |state: FindingState| all.iter().filter(|it| it.state == state).count();
    let states: Vec<String> = (FindingState::ALL.into_iter())
        .filter(|state| count(*state) > 0)
        .map(|state| format!("{} {}", count(state), state.name()))
        .collect();
    line(
        "Findings",
        &match all.len() {
            0 => "none".to_owned(),
            count => format!("{count}: {}", states.join(", ")),
        },
    );
    let levels: Vec<String> = findings.levels().iter().map(|it| shown(it)).collect();
    line("Levels", &levels.join(", "));
    let survey = findings.survey();
    for (name, value) in [
        ("Surveyed", &survey.surveyed),
        ("Equipment", &survey.equipment),
        ("Conditions", &survey.conditions),
    ] {
        if !value.is_empty() {
            line(name, &shown(value));
        }
    }
    if !findings.not_kept().is_empty() {
        let names: Vec<String> = findings.not_kept().iter().map(|it| shown(it)).collect();
        line("Not kept", &names.join(", "));
    }
    for (index, finding) in all.iter().enumerate() {
        let _ = writeln!(text);
        let level = finding
            .level
            .as_deref()
            .map_or(String::new(), |level| format!(", {}", shown(level)));
        let _ = writeln!(
            text,
            "{}  {}  ({}{level})",
            index + 1,
            shown(&finding.title),
            finding.state.name()
        );
        let mut line = |name: &str, value: &str| {
            if !value.is_empty() {
                let _ = writeln!(text, "    {name:<12}{}", shown(value));
            }
        };
        // To a millimetre, or as near to it as degrees come: what was worked out from a photo has many more decimals.
        let decimals = match findings.crs().is_some_and(Crs::is_geographic) {
            true => 8,
            false => 3,
        };
        let part = |value: f64| {
            let text = format!("{value:.decimals$}");
            match text.contains('.') {
                true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
                false => text,
            }
        };
        line(
            "At",
            &format!("{}, {}", part(finding.place.0), part(finding.place.1)),
        );
        line("Kind", &finding.kind);
        line("Measured", &measured_text(finding));
        line("Limit from", &finding.limit_from);
        line("To do", &finding.to_do);
        line("Who", &finding.who);
        line("Found", &finding.found);
        line("Note", &finding.note);
        let folder = photo_folder(&arguments.file);
        let photos: Vec<String> = (finding.photos.iter())
            .map(|name| match folder.join(name).is_file() {
                true => name.clone(),
                false => format!("{name} (gone)"),
            })
            .collect();
        line("Photos", &photos.join(", "));
    }
    text
}

/// The names are documented in docs/command-line.md.
fn as_json(arguments: &Arguments, findings: &Findings) -> Value {
    let folder = photo_folder(&arguments.file);
    let all = findings.all().iter().enumerate().map(|(index, finding)| {
        json!({
            "number": index + 1,
            "x": number(finding.place.0),
            "y": number(finding.place.1),
            "title": finding.title,
            "kind": finding.kind,
            "level": finding.level,
            "state": finding.state.name(),
            "to_do": finding.to_do,
            "who": finding.who,
            "measured": finding.measured,
            "unit": finding.unit,
            "measured_by": finding.measured.map(|_| finding.measured_by.name()),
            "limit": finding.limit,
            "limit_is": finding.limit.map(|_| finding.limit_is.name()),
            "limit_from": finding.limit_from,
            "passes": finding.passes(),
            "found": finding.found,
            "note": finding.note,
            "new_page": finding.new_page,
            "photos": finding.photos,
            "photos_gone": (finding.photos.iter())
                .filter(|name| !folder.join(name).is_file())
                .collect::<Vec<_>>(),
        })
    });
    let survey = findings.survey();
    json!({
        "file": arguments.file,
        "report": arguments.report,
        "csv": arguments.csv,
        "crs": findings.crs().map(|crs| json!({ "name": crs.name, "epsg": crs.epsg })),
        "levels": findings.levels(),
        "survey": {
            "surveyed": survey.surveyed,
            "equipment": survey.equipment,
            "conditions": survey.conditions,
        },
        "not_kept": findings.not_kept(),
        "photo_folder": folder,
        "findings": all.collect::<Vec<Value>>(),
    })
}
