//! Findings: what was found on a site, kept in a GeoPackage as a layer of points.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Crs, Entry, FINDING_COLUMNS, FINDINGS_LAYER, Features, Finding, FindingState, Findings,
    LimitIs, MeasuredBy, ShapeKind, SurveyFacts, USUAL_LEVELS,
};
use tempfile::TempDir;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn folder() -> (TempDir, impl Fn(&str) -> PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    (folder, move |name: &str| path.join(name))
}

fn metres() -> Option<Crs> {
    Some(Crs::from_epsg(32633).unwrap())
}

fn finding(title: &str, place: (f64, f64)) -> Finding {
    Finding {
        place,
        title: title.to_owned(),
        ..Finding::default()
    }
}

/// A step at a joint, measured with a tape against a limit.
fn step() -> Finding {
    Finding {
        kind: "  trip hazard ".into(),
        level: Some("urgent".into()),
        state: FindingState::Fixed,
        to_do: "Grind the edge of the slab".into(),
        who: " The contractor ".into(),
        measured: Some(1.25),
        unit: "in".into(),
        measured_by: MeasuredBy::Site,
        limit: Some(0.5),
        limit_is: LimitIs::AtMost,
        limit_from: "The client's own rule for paths".into(),
        found: "2027-01-01".into(),
        note: "by the <b>door</b>\nwhere water stands too".into(),
        new_page: true,
        photos: vec![
            "step 1.jpg".into(),
            "step-2.JPG".into(),
            "step 1.jpg".into(),
        ],
        ..finding(" A step at the joint ", (500_010.5, 4_000_020.25))
    }
}

/// A file as another program would write it: GeoJSON, saved as the layer of a GeoPackage.
fn typed(at: &dyn Fn(&str) -> PathBuf, layer: &str, features: &[&str]) -> PathBuf {
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        features.join(",\n")
    );
    fs::write(at("typed.geojson"), text).unwrap();
    let read = Features::open(at("typed.geojson"), &mut go_on).unwrap();
    let result = at("typed.gpkg");
    (read.save(&result, Some(layer), None, true, &mut go_on)).unwrap();
    result
}

fn point(properties: &str) -> String {
    format!(
        r#"{{"type": "Feature", "geometry": {{"type": "Point", "coordinates": [10.5, 20.25]}}, "properties": {properties}}}"#
    )
}

fn error_of(file: &Path) -> String {
    Findings::open(file).unwrap_err().to_string()
}

#[test]
fn findings_are_written_and_read_back_with_their_levels_and_the_survey() {
    let (_folder, at) = folder();
    let mut findings = Findings::new(metres());
    let levels = ["Note", "Urgent", "Danger"].map(str::to_owned);
    findings.set_levels(&levels).unwrap();
    let survey = SurveyFacts {
        surveyed: "2026-12-31".into(),
        equipment: " A drone with RTK ".into(),
        conditions: "Dry, after a night of rain".into(),
    };
    findings.set_survey(survey).unwrap();
    assert_eq!(findings.add(step()).unwrap(), 0);
    assert_eq!(
        findings
            .add(finding("A pond", (500_000.0, 4_000_000.0)))
            .unwrap(),
        1
    );
    // As they are kept: without spaces around the texts, the level as the list spells it, and each photo once.
    let kept = &findings.all()[0];
    assert_eq!(kept.title, "A step at the joint");
    assert_eq!(kept.kind, "trip hazard");
    assert_eq!(kept.level.as_deref(), Some("Urgent"));
    assert_eq!(kept.who, "The contractor");
    assert_eq!(kept.photos, ["step 1.jpg", "step-2.JPG"]);
    assert_eq!(findings.survey().equipment, "A drone with RTK");

    let file = at("site.gpkg");
    findings.save(&file, false).unwrap();
    let back = Findings::open(&file).unwrap();
    assert_eq!(back, findings);
    assert_eq!(back.levels(), levels);
    assert_eq!(
        back.all()[0].note,
        "by the <b>door</b>\nwhere water stands too"
    );
    assert_eq!(back.all()[1].state, FindingState::Open);
    assert!(back.not_kept().is_empty());

    // It is a layer of points like any other, with the columns in their order.
    let layer = Features::open(&file, &mut go_on).unwrap();
    let info = layer.info();
    assert_eq!(info.layer.as_deref(), Some(FINDINGS_LAYER));
    assert_eq!(info.crs, metres());
    assert_eq!((info.features, info.points), (2, 2));
    let names: Vec<&str> = info.columns.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, FINDING_COLUMNS);
    let kinds: Vec<ShapeKind> = layer.shapes(0).map(|shape| shape.kind).collect();
    assert_eq!(kinds, [ShapeKind::Points]);
    let column = |name: &str| names.iter().position(|it| *it == name).unwrap();
    // 1.25 against at most 0.5 does not pass, and a finding without a limit says nothing.
    assert_eq!(layer.entry(0, column("passes")), Some(Entry::Whole(0)));
    assert_eq!(layer.entry(1, column("passes")), None);
    assert_eq!(layer.entry(0, column("state")), Some(Entry::Text("fixed")));
    assert_eq!(
        layer.entry(0, column("measured_by")),
        Some(Entry::Text("site"))
    );
    assert_eq!(layer.entry(1, column("measured_by")), None);
    assert_eq!(
        layer.entry(0, column("photos")),
        Some(Entry::Text("step 1.jpg\nstep-2.JPG"))
    );
}

#[test]
fn a_file_without_any_finding_is_a_file_of_findings_with_the_usual_levels() {
    let (_folder, at) = folder();
    let file = at("none.gpkg");
    Findings::new(metres()).save(&file, false).unwrap();
    let back = Findings::open(&file).unwrap();
    assert!(back.all().is_empty());
    assert_eq!(back.levels(), USUAL_LEVELS);
    assert_eq!(back.crs(), metres().as_ref());
    assert_eq!(back.survey(), &SurveyFacts::default());
}

#[test]
fn a_measurement_passes_on_the_side_of_its_limit() {
    let with = |measured, limit, limit_is| Finding {
        measured,
        limit,
        limit_is,
        ..finding("A step", (0.0, 0.0))
    };
    assert_eq!(
        with(Some(0.5), Some(0.5), LimitIs::AtMost).passes(),
        Some(true)
    );
    assert_eq!(
        with(Some(0.6), Some(0.5), LimitIs::AtMost).passes(),
        Some(false)
    );
    assert_eq!(
        with(Some(0.6), Some(0.5), LimitIs::AtLeast).passes(),
        Some(true)
    );
    assert_eq!(
        with(Some(0.4), Some(0.5), LimitIs::AtLeast).passes(),
        Some(false)
    );
    assert_eq!(with(None, Some(0.5), LimitIs::AtMost).passes(), None);
    assert_eq!(with(Some(0.4), None, LimitIs::AtMost).passes(), None);
}

#[test]
fn how_it_was_measured_and_the_side_of_the_limit_go_with_their_numbers() {
    let (_folder, at) = folder();
    let mut findings = Findings::new(metres());
    // Said before the numbers are there, as someone filling in a form does.
    let early = Finding {
        measured: None,
        measured_by: MeasuredBy::Site,
        limit: None,
        limit_is: LimitIs::AtLeast,
        ..finding("A rail", (1.0, 2.0))
    };
    findings.add(early.clone()).unwrap();
    let held = &findings.all()[0];
    assert_eq!(
        (held.measured_by, held.limit_is),
        (MeasuredBy::Survey, LimitIs::AtMost)
    );
    // A limit alone, as after the measurement was taken away.
    let only_limit = Finding {
        limit: Some(0.9),
        ..early
    };
    findings.change(0, only_limit).unwrap();
    assert_eq!(findings.all()[0].limit_is, LimitIs::AtLeast);
    assert_eq!(findings.all()[0].measured_by, MeasuredBy::Survey);
    findings.save(&at("rail.gpkg"), false).unwrap();
    let back = Findings::open(at("rail.gpkg")).unwrap();
    assert_eq!(back.all(), findings.all());
}

#[test]
fn a_level_that_findings_have_stays_until_they_have_another_and_can_be_renamed() {
    let mut findings = Findings::new(None);
    for title in ["One", "Two"] {
        let urgent = Finding {
            level: Some("Urgent".into()),
            ..finding(title, (1.0, 2.0))
        };
        findings.add(urgent).unwrap();
    }
    let levels =
        |words: &[&str]| -> Vec<String> { words.iter().map(|it| (*it).to_owned()).collect() };
    let error = findings.set_levels(&levels(&["Low", "High"])).unwrap_err();
    assert_eq!(
        error.to_string(),
        "2 findings still have the level \"Urgent\": give them another level first"
    );
    assert_eq!(findings.levels(), USUAL_LEVELS);
    // Another order and another spelling keep it.
    findings.set_levels(&levels(&["URGENT", "Watch"])).unwrap();
    assert_eq!(findings.levels(), ["URGENT", "Watch"]);
    assert_eq!(findings.all()[1].level.as_deref(), Some("URGENT"));

    findings.rename_level("urgent", " At once ").unwrap();
    assert_eq!(findings.levels(), ["At once", "Watch"]);
    assert_eq!(findings.all()[0].level.as_deref(), Some("At once"));
    let error = findings.rename_level("Watch", "at once").unwrap_err();
    assert_eq!(error.to_string(), "the level \"at once\" is there twice");
    let error = findings.rename_level("Urgent", "Soon").unwrap_err();
    assert_eq!(
        error.to_string(),
        "there is no level \"Urgent\": the levels are \"At once\", \"Watch\""
    );
    let error = findings.set_levels(&[]).unwrap_err();
    assert_eq!(error.to_string(), "findings need at least one level");
    let many: Vec<String> = (0..13).map(|level| format!("Level {level}")).collect();
    let error = findings.set_levels(&many).unwrap_err();
    assert_eq!(error.to_string(), "there are 13 levels, and 12 is the most");
}

#[test]
fn what_a_finding_cannot_hold_is_refused_with_its_reason() {
    let mut findings = Findings::new(None);
    let mut refused = |finding: Finding| findings.add(finding).unwrap_err().to_string();
    let base = || finding("A step", (1.0, 2.0));
    assert_eq!(
        refused(finding("  ", (1.0, 2.0))),
        "a finding needs a title"
    );
    assert_eq!(
        refused(finding("A step", (f64::NAN, 2.0))),
        "a finding needs a place"
    );
    assert_eq!(
        refused(Finding {
            level: Some("Bad".into()),
            ..base()
        }),
        "there is no level \"Bad\": the levels are \"Watch\", \"Repair\", \"Urgent\", \"Safety hazard\""
    );
    assert_eq!(
        refused(Finding {
            found: "01/02/2027".into(),
            ..base()
        }),
        "the day it was found is \"01/02/2027\": a day is written as 2027-01-31"
    );
    assert_eq!(
        refused(Finding {
            found: "2027-02-29".into(),
            ..base()
        }),
        "the day it was found is \"2027-02-29\": a day is written as 2027-01-31"
    );
    assert_eq!(
        refused(Finding {
            measured: Some(f64::INFINITY),
            ..base()
        }),
        "the measurement is not a number"
    );
    assert_eq!(
        refused(Finding {
            unit: "m".repeat(61),
            ..base()
        }),
        "the unit is longer than 60 letters"
    );
    // A name that leads out of the folder of photos.
    for name in ["..\\..\\secret.jpg", "../secret.jpg", "C:secret.jpg", ".."] {
        assert_eq!(
            refused(Finding {
                photos: vec![name.into()],
                ..base()
            }),
            format!("the photo \"{name}\" is not the plain name of a file")
        );
    }
    assert!(findings.all().is_empty());
    // A day of a leap year is one.
    let leap = Finding {
        found: "2028-02-29".into(),
        ..base()
    };
    findings.add(leap).unwrap();
    let error = findings.change(1, base()).unwrap_err();
    assert_eq!(error.to_string(), "there is no finding 2: there is 1");
    assert_eq!(findings.remove(0).unwrap().found, "2028-02-29");
    let error = findings.remove(0).unwrap_err();
    assert_eq!(error.to_string(), "there is no finding 1: there is none");
}

#[test]
fn a_file_typed_elsewhere_is_read_with_what_it_has() {
    let (_folder, at) = folder();
    let file = typed(
        &at,
        "findings",
        &[
            &point(
                r#"{"title": " A pond ", "state": " Fixed ", "level": "Critical", "crew": "north", "measured": "2.5", "limit": 2}"#,
            ),
            &point(
                r#"{"title": "A step", "state": null, "level": "critical", "crew": null, "measured": null, "limit": null}"#,
            ),
        ],
    );
    let findings = Findings::open(&file).unwrap();
    let [pond, step] = findings.all() else {
        panic!("two findings");
    };
    assert_eq!(
        (pond.title.as_str(), pond.state),
        ("A pond", FindingState::Fixed)
    );
    assert_eq!(pond.place, (10.5, 20.25));
    assert_eq!(
        (pond.measured, pond.limit, pond.passes()),
        (Some(2.5), Some(2.0), Some(false))
    );
    assert_eq!(step.state, FindingState::Open);
    // A level that the file does not list joins the usual ones, and both findings have it in one spelling.
    assert_eq!(findings.levels().len(), USUAL_LEVELS.len() + 1);
    assert_eq!(
        findings.levels().last().map(String::as_str),
        Some("Critical")
    );
    assert_eq!(step.level.as_deref(), Some("Critical"));
    // What is not of findings is named, since saving does not keep it.
    assert_eq!(findings.not_kept(), ["crew"]);
    findings.save(&at("kept.gpkg"), false).unwrap();
    let kept = Findings::open(at("kept.gpkg")).unwrap();
    assert_eq!(kept.all(), findings.all());
    assert!(kept.not_kept().is_empty());
}

#[test]
fn a_file_that_is_wrong_is_refused_with_what_is_wrong() {
    let (_folder, at) = folder();
    let wrong = |layer: &str, properties: &str| error_of(&typed(&at, layer, &[&point(properties)]));
    let error = wrong("findings", r#"{"title": "A pond", "state": "done"}"#);
    assert!(
        error.ends_with("finding 1: \"done\" in the column \"state\" is none of \"open\", \"fixed\" and \"checked again\""),
        "{error}"
    );
    let error = wrong(
        "findings",
        r#"{"title": "A pond", "photos": "..\\secret.jpg"}"#,
    );
    assert!(
        error.ends_with("finding 1: the photo \"..\\secret.jpg\" is not the plain name of a file"),
        "{error}"
    );
    let error = wrong("findings", r#"{"title": "A pond", "measured": "deep"}"#);
    assert!(
        error.ends_with("finding 1: \"deep\" in the column \"measured\" is not a number"),
        "{error}"
    );
    let error = wrong("findings", r#"{"title": null, "note": "nothing"}"#);
    assert!(
        error.ends_with("finding 1: a finding needs a title"),
        "{error}"
    );
    let error = wrong("findings", r#"{"name": "A pond"}"#);
    assert!(
        error.ends_with("it is no file of findings: its layer has no column \"title\""),
        "{error}"
    );
    let error = wrong("ponds", r#"{"title": "A pond"}"#);
    assert!(
        error.ends_with("typed.gpkg: it has no layer findings: it has ponds"),
        "{error}"
    );
    // The file is named once.
    assert_eq!(error.matches("cannot open").count(), 1, "{error}");
}

#[test]
fn saving_takes_a_geopackage_and_replaces_a_file_only_when_asked() {
    let (_folder, at) = folder();
    let mut findings = Findings::new(metres());
    findings.add(finding("A pond", (1.0, 2.0))).unwrap();
    let error = findings.save(&at("site.geojson"), false).unwrap_err();
    assert!(
        error
            .to_string()
            .ends_with("findings are kept in a GeoPackage: give it a name that ends in .gpkg"),
        "{error}"
    );
    assert!(!at("site.geojson").exists());
    let file = at("site.gpkg");
    findings.save(&file, false).unwrap();
    findings.add(finding("A step", (3.0, 4.0))).unwrap();
    let error = findings.save(&file, false).unwrap_err().to_string();
    assert!(error.contains("exists"), "{error}");
    assert_eq!(Findings::open(&file).unwrap().all().len(), 1);
    findings.save(&file, true).unwrap();
    assert_eq!(Findings::open(&file).unwrap(), findings);
    // Nothing is left beside it.
    let left: Vec<_> = fs::read_dir(file.parent().unwrap()).unwrap().collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn a_photo_whose_name_ends_in_a_dot_is_refused() {
    let (_folder, at) = folder();
    // Windows opens "crack.jpg." as "crack.jpg", and would look for its marks, which can hide something, under another name.
    let file = typed(
        &at,
        "findings",
        &[&point(r#"{"title": "A crack", "photos": "crack.jpg."}"#)],
    );
    let error = error_of(&file);
    assert!(
        error.ends_with("finding 1: the photo \"crack.jpg.\" is not the plain name of a file"),
        "{error}"
    );
}
