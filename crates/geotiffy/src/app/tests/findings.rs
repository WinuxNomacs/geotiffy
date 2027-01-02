//! The panel "Findings": the file of findings, its list and its marks on the map.

use super::*;
use geotiffy_core::{Crs, FindingState, Findings, MeasuredBy};

use crate::app::saving::Reporting;

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

/// Gives the answer of the dialog that asks for a file of findings, and waits for the file.
fn keep_in(window: &mut Window, file: &Path) {
    let context = window.ctx.clone();
    let answer = file.to_owned();
    app(window).ask_for_findings(&context, move || Ok(Some(answer)));
    wait(window, "the file of findings", |app| {
        is_quiet(app) && app.findings.file().is_some()
    });
    window.run_steps(4);
}

/// Opens the panel, and keeps the findings in a new file of a folder. Returns the file.
pub(super) fn start(window: &mut Window, folder: &Path) -> PathBuf {
    if window.query_by_label("New file of findings").is_none() {
        from_menu(window, "View", "Findings");
    }
    window.get_by_label("New file of findings");
    // As typed in the dialog, without an ending.
    keep_in(window, &folder.join("site"));
    let file = folder.join("site.gpkg");
    assert_eq!(app(window).findings.file(), Some(file.as_path()));
    file
}

/// Adds a finding with a click on the map, and returns its place there.
pub(super) fn add_at(window: &mut Window, x: f32, y: f32) -> (f64, f64) {
    click(window, "Add a finding");
    window.get_by_label("Click the place on the map. Esc gives up.");
    let place = click_map(window, x, y);
    wait(window, "the finding", is_quiet);
    window.run_steps(4);
    place
}

fn chosen(window: &mut Window) -> Option<usize> {
    app(window).findings.chosen
}

fn count(file: &Path) -> usize {
    Findings::open(file).unwrap().all().len()
}

fn is_near(one: (f64, f64), other: (f64, f64), within: f64) -> bool {
    (one.0 - other.0).hypot(one.1 - other.1) <= within
}

#[test]
fn a_click_on_the_map_adds_a_finding_that_is_chosen_and_saved_at_once() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    window.get_by_label("None yet.");
    assert_eq!(count(&file), 0);

    let place = add_at(&mut window, 60.0, 40.0);
    assert_eq!(chosen(&mut window), Some(0));
    let kept = Findings::open(&file).unwrap();
    let [finding] = kept.all() else {
        panic!("one finding: {:?}", kept.all());
    };
    assert_eq!(finding.title, "Finding 1");
    assert_eq!(finding.place, place);
    assert_eq!(finding.found, geotiffy_core::today());
    assert_eq!(finding.state, FindingState::Open);
    assert_eq!(kept.crs(), Some(&Crs::from_epsg(32631).unwrap()));
    window.get_by_label("Finding 1: Finding 1");

    // One click for one finding: the next click is the map's again.
    click_map(&mut window, -80.0, -40.0);
    wait(&mut window, "the click", is_quiet);
    assert_eq!(count(&file), 1);
    // Esc gives up.
    click(&mut window, "Add a finding");
    window.key_press(Key::Escape);
    window.run_steps(4);
    assert!(
        window
            .query_by_label("Click the place on the map. Esc gives up.")
            .is_none()
    );
    click_map(&mut window, -80.0, -40.0);
    wait(&mut window, "the click", is_quiet);
    assert_eq!(count(&file), 1);
}

#[test]
fn a_finding_can_lie_beside_every_layer() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    // The hills begin at 500 000 m east: this is west of them, and still on the map.
    window.run_steps(30);
    let beside = {
        let app = app(&mut window);
        let canvas = app.here.canvas;
        let view = app.here.view.unwrap();
        let west = view.to_window(canvas, (500_000.0, 4_982_000.0)).x;
        egui::pos2((west + canvas.left()) / 2.0, canvas.center().y) - canvas.center()
    };
    assert!(beside.x < -20.0, "the hills fill the map: {beside:?}");
    let place = add_at(&mut window, beside.x, beside.y);
    assert!(place.0 < 500_000.0, "{place:?}");
    let kept = Findings::open(&file).unwrap();
    assert_eq!(kept.all()[0].place, place);
    assert_eq!(chosen(&mut window), Some(0));
}

#[test]
fn a_click_on_a_mark_chooses_its_finding_which_moves_with_another_click() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    let first = add_at(&mut window, -100.0, -50.0);
    let second = add_at(&mut window, 100.0, 50.0);
    assert_eq!(chosen(&mut window), Some(1));

    click_map(&mut window, -100.0, -50.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(0));
    // A click beside the marks chooses none of them, and leaves the choice.
    click_map(&mut window, 0.0, 120.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(0));
    assert_eq!(count(&file), 2);
    // In the list as well.
    click(&mut window, "Finding 2: Finding 2");
    wait(&mut window, "the finding", is_quiet);
    assert_eq!(chosen(&mut window), Some(1));

    click(&mut window, "Move it");
    window.get_by_label("Click its new place on the map. Esc gives up.");
    let moved = click_map(&mut window, 0.0, 80.0);
    wait(&mut window, "the move", is_quiet);
    let kept = Findings::open(&file).unwrap();
    assert_eq!(kept.all()[0].place, first);
    assert_eq!(kept.all()[1].place, moved);
    assert_ne!(moved, second);
    // Its mark is where it is now.
    click_map(&mut window, -100.0, -50.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(0));
    click_map(&mut window, 0.0, 80.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(1));
}

#[test]
fn what_is_typed_about_a_finding_is_in_its_file_and_what_is_no_day_or_number_is_not() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, 60.0, 40.0);

    write_in(&mut window, "Title", "Crack in the wall");
    choose(&mut window, "How serious:", "Urgent");
    write_in(&mut window, "Kind", "building");
    write_in(&mut window, "Who does it", "the mason");
    write_in(&mut window, "Measured", "3,5");
    write_in(&mut window, "Unit", "mm");
    assert!(window.query_by_label_contains("It fails").is_none());
    write_in(&mut window, "Limit", "2");
    window.get_by_label("It fails: the measurement is beyond the limit.");
    click(&mut window, "On site");
    click(&mut window, "Fixed");
    click(&mut window, "Starts a new page in the report");
    window.run_steps(4);

    let kept = Findings::open(&file).unwrap();
    let finding = &kept.all()[0];
    assert_eq!(finding.title, "Crack in the wall");
    assert_eq!(
        (finding.kind.as_str(), finding.who.as_str()),
        ("building", "the mason")
    );
    assert_eq!((finding.measured, finding.limit), (Some(3.5), Some(2.0)));
    assert_eq!(finding.unit, "mm");
    assert_eq!(finding.passes(), Some(false));
    assert_eq!(finding.measured_by, MeasuredBy::Site);
    assert_eq!(finding.state, FindingState::Fixed);
    assert_eq!(finding.level.as_deref(), Some("Urgent"));
    assert!(finding.new_page);
    window.get_by_label("Finding 1: Crack in the wall");

    // What is no day is said, and the file keeps the day it had.
    write_in(&mut window, "Found on", "yesterday");
    window.get_by_label_contains("Not taken yet:");
    assert_eq!(
        Findings::open(&file).unwrap().all()[0].found,
        geotiffy_core::today()
    );
    write_in(&mut window, "Found on", "2026-11-30");
    assert!(window.query_by_label_contains("Not taken yet:").is_none());
    assert_eq!(Findings::open(&file).unwrap().all()[0].found, "2026-11-30");
    // And what is no number.
    write_in(&mut window, "Measured", "wide");
    window.get_by_label("The measurement is a number, such as 1.25.");
    assert_eq!(Findings::open(&file).unwrap().all()[0].measured, Some(3.5));
    // Less than the limit passes, and nothing measured says nothing.
    write_in(&mut window, "Measured", "1.5");
    window.get_by_label("It passes.");
    assert_eq!(Findings::open(&file).unwrap().all()[0].passes(), Some(true));
    window
        .get_by_role_and_label(egui::Role::TextInput, "Measured")
        .focus();
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    window.key_press(Key::Backspace);
    window.run_steps(2);
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "the empty field", is_quiet);
    assert!(window.query_by_label("It passes.").is_none());
    assert_eq!(Findings::open(&file).unwrap().all()[0].measured, None);
}

#[test]
fn the_levels_take_the_words_of_the_user_and_one_in_use_stays() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, 60.0, 40.0);
    choose(&mut window, "How serious:", "Urgent");
    let levels = |file: &Path| Findings::open(file).unwrap().levels().to_vec();
    assert_eq!(
        levels(&file),
        ["Watch", "Repair", "Urgent", "Safety hazard"]
    );

    click(&mut window, "Levels");
    window.run_steps(8);
    click(&mut window, "Remove the level Urgent");
    wait(&mut window, "the answer", is_quiet);
    window.get_by_label_contains("still has the level \"Urgent\"");
    assert_eq!(levels(&file).len(), 4);
    click(&mut window, "Remove the level Watch");
    wait(&mut window, "the levels", is_quiet);
    assert_eq!(levels(&file), ["Repair", "Urgent", "Safety hazard"]);
    assert!(
        window
            .query_by_label_contains("still has the level")
            .is_none()
    );

    // A new word for a level goes to the findings that have it.
    write_in(&mut window, "Level 2", "At once");
    let kept = Findings::open(&file).unwrap();
    assert_eq!(kept.levels(), ["Repair", "At once", "Safety hazard"]);
    assert_eq!(kept.all()[0].level.as_deref(), Some("At once"));

    click(&mut window, "Move the level At once up");
    wait(&mut window, "the levels", is_quiet);
    assert_eq!(levels(&file), ["At once", "Repair", "Safety hazard"]);
    write_in(&mut window, "Another level", "Closed off");
    click(&mut window, "Add the level");
    wait(&mut window, "the levels", is_quiet);
    assert_eq!(
        levels(&file),
        ["At once", "Repair", "Safety hazard", "Closed off"]
    );
}

#[test]
fn a_finding_is_deleted_only_after_a_second_yes() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, -100.0, -50.0);
    let second = add_at(&mut window, 100.0, 50.0);
    click_map(&mut window, -100.0, -50.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(0));

    // The question is about the finding it was asked of: choosing another one ends it.
    click(&mut window, "Delete");
    window.get_by_label("Delete it for good");
    click_map(&mut window, 100.0, 50.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(1));
    assert!(window.query_by_label("Delete it for good").is_none());
    click_map(&mut window, -100.0, -50.0);
    window.run_steps(4);

    click(&mut window, "Delete");
    click(&mut window, "Keep it");
    assert_eq!(count(&file), 2);
    assert!(window.query_by_label("Delete it for good").is_none());
    click(&mut window, "Delete");
    assert_eq!(count(&file), 2);
    click(&mut window, "Delete it for good");
    wait(&mut window, "the rest", is_quiet);
    let kept = Findings::open(&file).unwrap();
    let [left] = kept.all() else {
        panic!("one finding: {:?}", kept.all());
    };
    assert_eq!(left.place, second);
    assert_eq!(chosen(&mut window), None);
    // The one that is left has the first number now.
    window.get_by_label("Finding 1: Finding 2");
}

#[test]
fn the_survey_of_the_findings_is_kept_with_them() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    click(&mut window, "The survey");
    window.run_steps(8);
    write_in(&mut window, "Surveyed on", "2026-08-26");
    write_in(&mut window, "Equipment", "A drone with a camera");
    write_in(&mut window, "Conditions", "Dry, some wind");
    let kept = Findings::open(&file).unwrap();
    assert_eq!(kept.survey().surveyed, "2026-08-26");
    assert_eq!(kept.survey().equipment, "A drone with a camera");
    assert_eq!(kept.survey().conditions, "Dry, some wind");
    write_in(&mut window, "Surveyed on", "in summer");
    window.get_by_label_contains("Not taken yet:");
    assert_eq!(
        Findings::open(&file).unwrap().survey().surveyed,
        "2026-08-26"
    );
}

#[test]
fn a_file_of_findings_in_other_coordinates_has_its_marks_where_they_were_clicked() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = folder.path().join("elsewhere.gpkg");
    let degrees = Crs::from_epsg(4326).unwrap();
    (Findings::new(Some(degrees.clone())).save(&file, false)).unwrap();
    from_menu(&mut window, "View", "Findings");
    keep_in(&mut window, &file);

    let place = add_at(&mut window, 60.0, 40.0);
    let kept = Findings::open(&file).unwrap();
    assert_eq!(kept.crs(), Some(&degrees));
    let in_file = kept.all()[0].place;
    let metres = Crs::from_epsg(32631).unwrap();
    let back = geotiffy_core::convert_points(&degrees, &metres, &[in_file]).unwrap()[0].unwrap();
    // PROJ goes there and back within a millimetre.
    assert!(is_near(back, place, 0.001), "{back:?} for {place:?}");
    assert!(!is_near(in_file, place, 1000.0), "{in_file:?}");

    // The mark is at the click, not at the numbers of the file.
    app(&mut window).findings.chosen = None;
    click_map(&mut window, 60.0, 40.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(0));
}

#[test]
fn a_pond_becomes_a_finding_with_the_depth_measured_on_site_and_its_note() {
    use super::standing::{found, ponds_of_site};
    let (folder, mut window) = ponds_of_site();
    click(&mut window, "Pond 1");
    wait(&mut window, "the pond", is_quiet);
    let index = app(&mut window).analysing.standing.chosen.unwrap();
    // Without a file there is nowhere to put it, which the panel says.
    click(&mut window, "Add to findings");
    wait(&mut window, "the panel", is_quiet);
    window.get_by_label("Choose a file for the findings first.");
    let file = start(&mut window, folder.path());

    // As the survey has it.
    click(&mut window, "Add to findings");
    wait(&mut window, "the finding", is_quiet);
    let kept = Findings::open(&file).unwrap();
    let [finding] = kept.all() else {
        panic!("one finding: {:?}", kept.all());
    };
    let found = found(&mut window);
    assert_eq!(finding.place, found.ponds[index].deepest);
    assert_eq!(
        (finding.title.as_str(), finding.kind.as_str()),
        ("Standing water", "water")
    );
    assert_eq!(finding.measured_by, MeasuredBy::Survey);
    assert_eq!(finding.unit, "cm");
    let depth = found.now(index).depth * 100.0;
    assert!(
        (finding.measured.unwrap() - depth).abs() <= 0.005,
        "{finding:?}, {depth}"
    );
    assert_eq!(finding.note, "");
    assert_eq!(chosen(&mut window), Some(0));

    // And as it was seen on site. The fields of the finding have the same names as those of the pond.
    app(&mut window).findings.chosen = None;
    window.run_steps(4);
    click(&mut window, "Confirmed");
    write_in(&mut window, "Depth measured", "5");
    click(&mut window, "On a path");
    write_in(&mut window, "Note", "by the door");
    click(&mut window, "Add to findings");
    wait(&mut window, "the finding", is_quiet);
    let kept = Findings::open(&file).unwrap();
    assert_eq!(kept.all().len(), 2);
    let finding = &kept.all()[1];
    assert_eq!(finding.measured, Some(5.0));
    assert_eq!(finding.measured_by, MeasuredBy::Site);
    assert_eq!(finding.note, "On a path: a place for ice. by the door");
    assert_eq!(chosen(&mut window), Some(1));
}

#[test]
fn another_file_of_findings_is_opened_with_what_it_has() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, 60.0, 40.0);
    write_in(&mut window, "Title", "Loose tiles");
    let other = folder.path().join("other.gpkg");
    keep_in(&mut window, &other);
    window.get_by_label("None yet.");
    assert_eq!(chosen(&mut window), None);
    assert_eq!(count(&other), 0);
    // The first one has what was typed, and comes back with it.
    keep_in(&mut window, &file);
    window.get_by_label("Finding 1: Loose tiles");
    // A file that is no file of findings is refused, and the findings stay.
    keep_in(&mut window, &path);
    assert!(window.query_by_label_contains("map.tif").is_some());
    assert_eq!(app(&mut window).findings.file(), Some(file.as_path()));
    window.get_by_label("Finding 1: Loose tiles");
}

#[test]
fn a_project_comes_back_with_its_file_of_findings_and_says_when_that_is_gone() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    assert_eq!(app(&mut window).current_project().arranged.findings, None);
    let file = start(&mut window, folder.path());
    add_at(&mut window, 60.0, 40.0);
    let project = app(&mut window).current_project();
    assert_eq!(project.arranged.findings.as_deref(), Some(file.as_path()));
    let kept = folder.path().join("site.geotiffy");
    project.save(&kept, false).unwrap();
    drop(window);

    // The panel is open with it, as it was left.
    let mut again = open(&[&kept]);
    wait(&mut again, "the project", is_quiet);
    again.run_steps(4);
    assert_eq!(app(&mut again).findings.file(), Some(file.as_path()));
    again.get_by_label("Finding 1: Finding 1");
    assert!(!app(&mut again).project_has_changes());
    // A new map has no findings, and the file stays as it is.
    let context = again.ctx.clone();
    app(&mut again).new_map(&context);
    again.run_steps(4);
    assert_eq!(app(&mut again).findings.file(), None);
    assert_eq!(count(&file), 1);
    drop(again);

    // Gone: said, and not made anew, since the findings may lie elsewhere.
    std::fs::remove_file(&file).unwrap();
    let mut gone = open(&[&kept]);
    wait(&mut gone, "the project", is_quiet);
    gone.run_steps(4);
    gone.get_by_label_contains("The file of findings of the project is not there");
    assert_eq!(app(&mut gone).findings.file(), None);
    assert!(!file.exists());
}

#[test]
fn the_report_and_the_table_of_findings_are_saved_as_the_panel_says() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    click(&mut window, "Report");
    window.run_steps(4);
    // Nothing to report yet.
    for button in ["Save the report", "Save as CSV"] {
        assert!(
            (window.get_by_label(button).accesskit_node()).is_disabled(),
            "{button}"
        );
    }
    add_at(&mut window, 60.0, 40.0);
    write_in(&mut window, "Title", "Crack in the wall");
    add_at(&mut window, 20.0, 10.0);
    write_in(&mut window, "Title", "=loose, and \"open\"");
    window.run_steps(4);
    for button in ["Save the report", "Save as CSV"] {
        assert!(
            !(window.get_by_label(button).accesskit_node()).is_disabled(),
            "{button}"
        );
    }

    // As many as fit, under the title that the engine gives, with the hills under the map.
    let context = window.ctx.clone();
    let write = |window: &mut Window, name: &str, with_picture: bool| {
        let under = app(window).picture_under_findings();
        assert!(under.is_some());
        let report = app(window)
            .findings
            .reported(under.filter(|_| with_picture))
            .unwrap();
        assert_eq!(Reporting::name(&*report), "site-report.html");
        let chosen = folder.path().join(name);
        app(window).write_report(report, &context, move || Ok(Some(chosen)));
        wait(window, "the report", is_quiet);
        fs::read_to_string(folder.path().join(name).with_extension("html")).unwrap()
    };
    let breaks = |html: &str| html.matches("new-page").count() - html.matches(".new-page").count();
    let fit = write(&mut window, "fit", true);
    assert!(fit.contains("<title>Findings</title>") && fit.contains("2 findings: 2 open"));
    assert!(
        fit.contains("1. Crack in the wall") && fit.contains("2. =loose, and &quot;open&quot;")
    );
    assert_eq!(breaks(&fit), 1);
    assert_ne!(write(&mut window, "bare", false), fit);

    write_in(&mut window, "Title of the report", "The yard");
    // The section is below the finding, out of sight.
    window
        .get_by_role_and_label(egui::Role::ComboBox, "On each page:")
        .scroll_to_me();
    window.run_steps(4);
    choose(&mut window, "On each page:", "One finding");
    let one = write(&mut window, "one", true);
    assert!(one.contains("<title>The yard</title>"));
    assert_eq!(breaks(&one), 2);

    let (findings, source) = {
        let app = app(&mut window);
        (app.findings.findings().unwrap().clone(), file.clone())
    };
    let chosen = folder.path().join("list");
    app(&mut window).write_findings_table(findings, source, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the table", is_quiet);
    let written = folder.path().join("list.csv");
    let table = fs::read_to_string(&written).unwrap();
    let rows: Vec<&str> = table.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert!(rows[0].starts_with("number,title,kind,"), "{}", rows[0]);
    assert!(rows[1].starts_with("1,Crack in the wall,"), "{}", rows[1]);
    assert!(
        rows[2].starts_with("2,\"'=loose, and \"\"open\"\"\","),
        "{}",
        rows[2]
    );
    assert!(
        app(&mut window)
            .messages
            .contains(&format!("Saved {}.", written.display()))
    );
}

#[test]
fn a_field_that_is_refused_does_not_hold_back_what_is_typed_in_the_others() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, 60.0, 40.0);
    write_in(&mut window, "Found on", "yesterday");
    window.get_by_label_contains("Not taken yet:");
    // The day is still wrong, and the rest is kept all the same: it would be lost with the next finding that is chosen.
    write_in(&mut window, "Title", "Crack in the wall");
    write_in(&mut window, "Measured", "wide");
    write_in(&mut window, "Unit", "mm");
    window.get_by_label_contains("Not taken yet:");
    window.get_by_label("The measurement is a number, such as 1.25.");
    let kept = Findings::open(&file).unwrap();
    let finding = &kept.all()[0];
    assert_eq!(
        (finding.title.as_str(), finding.unit.as_str()),
        ("Crack in the wall", "mm")
    );
    assert_eq!(finding.found, geotiffy_core::today());
    write_in(&mut window, "Found on", "2026-11-30");
    assert!(window.query_by_label_contains("Not taken yet:").is_none());
    assert_eq!(Findings::open(&file).unwrap().all()[0].found, "2026-11-30");
}

#[test]
fn what_ctrl_z_brings_back_in_a_field_is_of_the_finding_that_is_chosen() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, -100.0, -50.0);
    add_at(&mut window, 100.0, 50.0);
    click_map(&mut window, -100.0, -50.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(0));
    write_in(&mut window, "Title", "A step");
    write_in(&mut window, "Title", "A step at the door");
    click_map(&mut window, 100.0, 50.0);
    window.run_steps(4);
    assert_eq!(chosen(&mut window), Some(1));

    // The field of the second finding knows nothing of what was typed for the first.
    for _ in 0..3 {
        window
            .get_by_role_and_label(egui::Role::TextInput, "Title")
            .focus();
        window.run_steps(2);
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.run_steps(2);
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "the findings", is_quiet);
    let kept = Findings::open(&file).unwrap();
    let titles: Vec<&str> = kept.all().iter().map(|it| it.title.as_str()).collect();
    assert_eq!(titles, ["A step at the door", "Finding 2"]);
}

#[test]
fn findings_that_could_not_be_written_are_written_when_the_window_closes() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let job = folder.path().join("job");
    fs::create_dir(&job).unwrap();
    let file = start(&mut window, &job);
    add_at(&mut window, 60.0, 40.0);
    // The drive of the file is gone for a while, as one on a network is.
    fs::remove_dir_all(&job).unwrap();
    write_in(&mut window, "Title", "Crack in the wall");
    window.run_steps(4);
    window.get_by_label_contains("The findings are not saved:");
    assert!(!file.exists());
    // It is not tried with every frame, and not given up either.
    fs::create_dir(&job).unwrap();
    window.run_steps(10);
    assert!(!file.exists());
    app(&mut window).close();
    let kept = Findings::open(&file).unwrap();
    assert_eq!(kept.all()[0].title, "Crack in the wall");
}
