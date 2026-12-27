//! The panel "Job": the steps of each job, and that they give what the tools give that they are made of.

use super::analysing::{click_place, hills, save_sums, use_tool, write_surveyed};
use super::*;
use geotiffy_core::{ItemContent, MapPlace, Paper, PrintLayout};

/// GeoJSON of two piles on the hills, with their names in the column "Name".
fn write_piles(path: &Path) {
    let squares = [("north", 10.0, 10.0, 20.0), ("south", 100.0, 60.0, 40.0)];
    write_fields(path, &squares);
    let text = fs::read_to_string(path).unwrap();
    fs::write(path, text.replace("\"field\"", "\"Name\"")).unwrap();
}

fn measure_stockpiles(window: &mut Window) {
    from_menu(window, "Jobs", "Measure stockpiles");
}

fn step(number: usize) -> String {
    let titles = [
        "The surface",
        "The piles",
        "How to measure them",
        "The report",
    ];
    format!("Step {number}: {}", titles[number - 1])
}

/// The step that is open.
pub(super) fn open_step(window: &Window) -> usize {
    let steps = window.query_all_by_role(egui::Role::Button);
    let steps =
        steps.filter(|it| it.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True));
    let number = |label: String| label.strip_prefix("Step ")?.split(':').next()?.parse().ok();
    let open: Vec<usize> = steps
        .filter_map(|it| number(it.accesskit_node().label()?))
        .collect();
    assert_eq!(open.len(), 1, "{open:?}");
    open[0]
}

/// All piles of the file together, as the engine finds them.
fn above(raster: &Path, piles: &Path) -> f64 {
    let raster = geotiffy_core::Raster::open(raster).unwrap();
    let outlines = geotiffy_core::Outlines::load(piles, None, None).unwrap();
    let base = geotiffy_core::Base::Rim(geotiffy_core::Rim::Plane);
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let found = raster.volumes(1, Some(&outlines), &base, &mut go_on);
    found.unwrap().volumes.iter().map(|it| it.above).sum()
}

#[test]
fn stockpiles_on_the_map_are_measured_with_a_density_alone_and_as_by_the_tool() {
    let (folder, path) = hills();
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let mut window = open(&[&path, &piles]);
    measure_stockpiles(&mut window);
    wait(&mut window, "the polygons", is_quiet);
    // There is one surface and one layer of polygons, so nothing is asked about them.
    assert_eq!(open_step(&window), 3);
    window.get_by_label("piles, 2 polygons. 1 feature without polygons is left out");
    write_in(&mut window, "Density:", "1.6");
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    assert_eq!(open_step(&window), 4);
    let all = above(&path, &piles);
    let cubic = crate::app::sizes::volume_text(Measures::Metric, all, true);
    let tonnes = crate::app::sizes::weight_text(Measures::Metric, all * 1.6);
    window.get_by_label(&format!("2 piles: {cubic}, {tonnes}"));
    window.get_by_label("Plane through the outline, 1.6 t/m³");
    // Named by their column, and not numbered.
    window.get_by_label("north");
    let by_job = save_sums(&mut window, &folder.path().join("job.csv"));

    let report = app(&mut window).analysing.summing.report().unwrap();
    let context = window.ctx.clone();
    let chosen = folder.path().join("result");
    app(&mut window).write_report(report, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the report", is_quiet);
    let html = fs::read_to_string(folder.path().join("result.html")).unwrap();
    assert!(html.contains("north") && html.contains("Tonnes at 1.6 t/m³"));

    // Only one of the two panels is open, and the tool has what the job had.
    use_tool(&mut window, "map", "Volume");
    assert!(!app(&mut window).panels[JOB].is_open);
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    let by_tool = save_sums(&mut window, &folder.path().join("tool.csv"));
    assert_eq!(by_job, by_tool);
    measure_stockpiles(&mut window);
    assert!(app(&mut window).panels[JOB].is_open && !app(&mut window).panels[ANALYSE].is_open);
    assert_eq!(open_step(&window), 4);
}

#[test]
fn a_job_asks_which_surface_and_measures_again_when_another_is_chosen() {
    let (folder, path) = hills();
    let lower = folder.path().join("lower.tif");
    fs::copy(&path, &lower).unwrap();
    let photo = folder.path().join("photo.tif");
    test_files::write_photograph(&photo, false);
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let mut window = open(&[&path, &lower, &photo, &piles]);
    measure_stockpiles(&mut window);
    wait(&mut window, "the polygons", is_quiet);
    assert_eq!(open_step(&window), 1);
    // A photo has no heights.
    assert!(window.query_by_label("Surface photo").is_none());
    assert!(!is_enabled(&window, &step(3)));
    click(&mut window, "Surface map");
    assert_eq!(open_step(&window), 3);
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    assert_eq!(open_step(&window), 4);

    // Going back changes nothing by itself.
    click(&mut window, &step(1));
    assert_eq!(open_step(&window), 1);
    click(&mut window, "Surface map");
    assert_eq!(open_step(&window), 4);
    // The numbers are not those of another surface.
    click(&mut window, &step(1));
    click(&mut window, "Surface lower");
    assert_eq!(open_step(&window), 3);
    assert!(!is_enabled(&window, &step(4)));
    // Nor those of another density.
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    window.get_by_label("Volume of lower");
    click(&mut window, &step(3));
    write_in(&mut window, "Density:", "2");
    assert!(!is_enabled(&window, &step(4)));
    write_in(&mut window, "Density:", "heavy");
    window.get_by_label_contains("Type the density as a number more than 0");
    assert!(!is_enabled(&window, "Measure"));
}

#[test]
fn a_job_asks_again_for_a_layer_that_is_gone() {
    let (folder, path) = hills();
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let mut window = open(&[&path, &piles]);
    measure_stockpiles(&mut window);
    wait(&mut window, "the polygons", is_quiet);
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    assert_eq!(open_step(&window), 4);
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).remove(layer);
    window.run_steps(4);
    assert_eq!(open_step(&window), 2);
    assert!(!is_enabled(&window, &step(3)));
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).remove(layer);
    window.run_steps(4);
    assert_eq!(open_step(&window), 1);
    assert!(!is_enabled(&window, &step(2)));
}

#[test]
fn a_job_starts_on_an_empty_map_and_takes_the_files_opened_for_its_steps() {
    let (folder, path) = hills();
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let others = folder.path().join("others.geojson");
    write_piles(&others);
    let mut window = window();
    click(&mut window, "Measure stockpiles");
    assert_eq!(open_step(&window), 1);
    app(&mut window).waiting.push_back(path);
    wait(&mut window, "the surface", is_quiet);
    assert_eq!(open_step(&window), 2);
    app(&mut window).waiting.extend([piles, others]);
    wait(&mut window, "the piles", is_quiet);
    // Two layers could be the piles.
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Piles piles");
    wait(&mut window, "the polygons", is_quiet);
    assert_eq!(open_step(&window), 3);

    // As after "Open a file" in the step, whose dialog no test can answer.
    click(&mut window, &step(2));
    app(&mut window).guide.ask_for_file();
    let third = folder.path().join("third.geojson");
    write_piles(&third);
    app(&mut window).waiting.push_back(third);
    wait(&mut window, "the piles", is_quiet);
    wait(&mut window, "the polygons", is_quiet);
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    let names = app(&mut window).analysing.summing.polygons().of_layer();
    assert_eq!(names.unwrap().name(), "third");
}

fn draw(window: &mut Window, corners: &[(f32, f32)]) {
    for &(x, y) in corners {
        click_map(window, x, y);
    }
    window.key_press(Key::Enter);
    window.run_steps(4);
}

const UPPER: [(f32, f32); 4] = [(-60.0, -70.0), (60.0, -70.0), (60.0, -30.0), (-60.0, -30.0)];
const LOWER: [(f32, f32); 4] = [(-60.0, 10.0), (60.0, 10.0), (60.0, 50.0), (-60.0, 50.0)];

/// The names of the piles that were measured.
fn measured(window: &mut Window) -> Vec<String> {
    let report = app(window).analysing.summing.report().unwrap();
    let outlines = report.shapes.clone().outlines().unwrap();
    outlines.list.into_iter().map(|it| it.name).collect()
}

#[test]
fn a_job_measures_several_piles_drawn_one_after_another() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    measure_stockpiles(&mut window);
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Draw on the map");
    assert!(app(&mut window).analysing.is_drawing());
    assert!(!is_enabled(&window, "Done"));
    draw(&mut window, &UPPER);
    // The next one can be drawn at once.
    assert_eq!(open_step(&window), 2);
    assert!(app(&mut window).analysing.is_drawing());
    // An outline that crosses itself is none, and takes nothing from the others.
    draw(
        &mut window,
        &[(-60.0, 10.0), (60.0, 50.0), (60.0, 10.0), (-60.0, 50.0)],
    );
    window.get_by_label("The outline crosses itself. Draw it again.");
    draw(&mut window, &[(-60.0, 10.0), (60.0, 50.0)]);
    window.get_by_label("An outline takes three corners or more. Draw it again.");
    draw(&mut window, &LOWER);
    write_in(&mut window, "Name of Pile 2", "Gravel");
    click(&mut window, "Done");
    window.run_steps(2);
    assert_eq!(open_step(&window), 3);
    window.get_by_label("2, drawn on the map");
    assert!(!app(&mut window).analysing.is_drawing());
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    window.get_by_label_contains("2 piles: ");
    assert_eq!(measured(&mut window), ["Pile 1", "Gravel"]);

    // One more, and one less.
    click(&mut window, &step(2));
    click(&mut window, "Draw more");
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Remove Pile 1");
    draw(&mut window, &[(-60.0, 60.0), (60.0, 60.0), (0.0, 90.0)]);
    assert!(!is_enabled(&window, &step(4)));
    // Going on is as good as "Done".
    click(&mut window, &step(3));
    window.run_steps(2);
    assert_eq!(open_step(&window), 3);
    assert!(!app(&mut window).analysing.is_drawing());
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    // The number of one that is gone is not given again.
    assert_eq!(measured(&mut window), ["Gravel", "Pile 3"]);
    // Going back while drawing is no "Done".
    click(&mut window, &step(2));
    click(&mut window, "Draw more");
    click(&mut window, &step(1));
    window.run_steps(2);
    assert_eq!(open_step(&window), 1);
}

#[test]
fn piles_drawn_in_a_job_are_saved_as_a_layer_that_takes_their_place() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    measure_stockpiles(&mut window);
    click(&mut window, "Draw on the map");
    draw(&mut window, &UPPER);
    draw(&mut window, &LOWER);
    write_in(&mut window, "Name of Pile 2", "Gravel");
    click(&mut window, "Done");
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    let drawn = save_sums(&mut window, &folder.path().join("drawn.csv"));
    window.get_by_label("Save the outlines as a layer");
    let context = window.ctx.clone();
    let save = |window: &mut Window, file: &Path| {
        let chosen = file.to_owned();
        app(window).save_outlines(&context, move || Ok(Some(chosen)));
        wait(window, "the layer", is_quiet);
    };
    let file = folder.path().join("piles.gpkg");
    save(&mut window, &file);
    wait(&mut window, "the polygons", is_quiet);
    assert!(app(&mut window).analysing.summing.areas.is_empty());
    assert_eq!(open_step(&window), 3);
    window.get_by_label("piles, 2 polygons");
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    assert_eq!(measured(&mut window), ["Pile 1", "Gravel"]);
    let saved = save_sums(&mut window, &folder.path().join("saved.csv"));
    assert_eq!(drawn, saved);

    // Others are not written over a file of the map, and stay.
    click(&mut window, &step(2));
    click(&mut window, "Draw on the map");
    draw(&mut window, &UPPER);
    save(&mut window, &file);
    window.get_by_label_contains("the map shows this file. Choose another name.");
    assert_eq!(app(&mut window).analysing.summing.areas.len(), 1);
}

/// Saves the report that `reported` makes, and returns its text.
pub(super) fn save_report(
    window: &mut Window,
    reported: std::sync::Arc<dyn saving::Reporting>,
    file: &Path,
) -> String {
    let context = window.ctx.clone();
    let chosen = file.to_owned();
    app(window).write_report(reported, &context, move || Ok(Some(chosen)));
    wait(window, "the report", is_quiet);
    fs::read_to_string(file).unwrap()
}

/// Points on the hills, each lower than the surface by its number.
pub(super) fn write_checkpoints(path: &Path, points: &[(&str, usize, usize, f64)]) {
    let survey: Vec<(&str, f64, f64, f64)> = (points.iter())
        .map(|&(name, column, row, lower)| {
            let (x, y) = (
                500_005.0 + 10.0 * column as f64,
                4_982_995.0 - 10.0 * row as f64,
            );
            let height = f64::from(test_files::hill(column, row)) - lower;
            (name, x, y, height)
        })
        .collect();
    write_surveyed(path, &survey);
}

#[test]
fn a_surface_is_checked_and_the_report_says_whether_what_is_allowed_is_met() {
    let (folder, path) = hills();
    let points = folder.path().join("survey.geojson");
    write_checkpoints(&points, &[("P1", 10, 10, 2.0), ("P2", 100, 50, 2.0)]);
    let mut window = open(&[&path, &points]);
    from_menu(&mut window, "Jobs", "Check accuracy");
    wait(&mut window, "the check", is_quiet);
    // One surface and one layer of points, so only what is allowed is asked.
    assert_eq!(open_step(&window), 3);
    window.get_by_label("survey, 2 points");
    assert!(app(&mut window).survey_shown().is_some());
    write_in(&mut window, "Largest RMSE allowed:", "a little");
    assert!(!is_enabled(&window, "Check"));
    window.get_by_label("The largest RMSE allowed has to be a number more than 0, or empty.");
    write_in(&mut window, "Largest RMSE allowed:", "1.5");
    click(&mut window, "Check");
    window.run_steps(2);
    assert_eq!(open_step(&window), 4);
    window.get_by_label_contains("The RMSE is more than the 1.5");

    click(&mut window, "Step 3: What is allowed");
    write_in(&mut window, "Largest RMSE allowed:", "2.5");
    click(&mut window, "Check");
    window.run_steps(2);
    window.get_by_label_contains("The RMSE is within the 2.5");
    let report = app(&mut window).analysing.surveying.report().unwrap();
    assert_eq!(saving::Reporting::name(&*report), "map-accuracy.html");
    let html = save_report(&mut window, report, &folder.path().join("job.html"));
    assert!(
        html.contains("survey.geojson") && html.contains("within the 2.5"),
        "{html}"
    );

    // The tool has the same fields, and makes the same report.
    use_tool(&mut window, "map", "Check against points");
    wait(&mut window, "the check", is_quiet);
    window.get_by_label_contains("The RMSE is within the 2.5");
    let report = app(&mut window).analysing.surveying.report().unwrap();
    let by_tool = save_report(&mut window, report, &folder.path().join("tool.html"));
    assert_eq!(html, by_tool);
}

#[test]
fn a_check_asks_which_points_and_does_not_go_on_with_points_that_say_nothing() {
    let (folder, path) = hills();
    let points = folder.path().join("survey.geojson");
    write_checkpoints(&points, &[("P1", 10, 10, 2.0)]);
    let flat = folder.path().join("flat.geojson");
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let point = r#"{"type": "Feature", "properties": {}, "geometry": {"type": "Point", "coordinates": [500105, 4982895]}}"#;
    let text = format!(r#"{{"type": "FeatureCollection", {crs}, "features": [{point}]}}"#);
    fs::write(&flat, text).unwrap();
    let mut window = open(&[&path, &points, &flat]);
    from_menu(&mut window, "Jobs", "Check accuracy");
    wait(&mut window, "the layers", is_quiet);
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Points flat");
    wait(&mut window, "the check", is_quiet);
    assert_eq!(open_step(&window), 2);
    window.get_by_label("None of these points has a height.");
    assert!(!is_enabled(&window, "Step 3: What is allowed"));
    click(&mut window, "Points survey");
    wait(&mut window, "the check", is_quiet);
    assert_eq!(open_step(&window), 3);

    // As after "Open a file" in the step, whose dialog no test can answer.
    click(&mut window, "Step 2: The surveyed points");
    app(&mut window).guide.ask_for_file();
    let more = folder.path().join("more.geojson");
    write_checkpoints(&more, &[("Q1", 20, 20, 0.0), ("Q2", 30, 20, 0.0)]);
    app(&mut window).waiting.push_back(more);
    wait(&mut window, "the check", is_quiet);
    assert_eq!(open_step(&window), 3);
    window.get_by_label("more, 2 points");
}

/// Two surveys of the same ground, "may" and "june". The later one has a heap of 2 metres in the north and a pit of 1 metre in
/// the south, and says that it lies `wrong` from where its pixels were taken.
pub(super) fn write_surveys(folder: &Path, wrong: (f64, f64)) -> (PathBuf, PathBuf) {
    let (east, north) = test_files::GROUND_CORNER;
    let corner = (east + 30.0, north + 270.0);
    let (may, june) = (folder.join("may.tif"), folder.join("june.tif"));
    test_files::write_ground(&may, corner, 1.0, (240, 240), (0.0, 0.0), |_, _| 0.0);
    let change = |x: f64, y: f64| match (x, y) {
        _ if (100.0..140.0).contains(&x) && (200.0..240.0).contains(&y) => 2.0,
        _ if (60.0..80.0).contains(&x) && (60.0..80.0).contains(&y) => -1.0,
        _ => 0.0,
    };
    let corner = (east + 40.0, north + 260.0);
    test_files::write_ground(&june, corner, 1.0, (220, 220), wrong, change);
    (may, june)
}

/// The north and the south half of that ground, named in the column "Name".
fn write_halves(path: &Path) {
    let (east, north) = test_files::GROUND_CORNER;
    let half = |name: &str, from: f64, to: f64| {
        let at = |x: f64, y: f64| format!("[{}, {}]", east + x, north + y);
        let corners = [
            at(45.0, from),
            at(255.0, from),
            at(255.0, to),
            at(45.0, to),
            at(45.0, from),
        ];
        format!(
            r#"{{"type": "Feature", "properties": {{"Name": "{name}"}}, "geometry": {{"type": "Polygon", "coordinates": [[{}]]}}}}"#,
            corners.join(", ")
        )
    };
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let halves = [half("Quarry", 150.0, 250.0), half("Yard", 45.0, 150.0)].join(", ");
    let text = format!(r#"{{"type": "FeatureCollection", {crs}, "features": [{halves}]}}"#);
    fs::write(path, text).unwrap();
}

#[test]
fn two_surveys_that_line_up_are_compared_in_parts_and_as_by_the_tool() {
    let folder = tempfile::tempdir().unwrap();
    let (may, june) = write_surveys(folder.path(), (0.0, 0.0));
    let halves = folder.path().join("halves.geojson");
    write_halves(&halves);
    let mut window = open(&[&may, &june, &halves]);
    from_menu(&mut window, "Jobs", "Compare two surveys");
    wait(&mut window, "the layers", is_quiet);
    // Nobody can tell which one is the later.
    assert_eq!(open_step(&window), 1);
    click(&mut window, "Later june");
    wait(&mut window, "the shift", is_quiet);
    // The other one is the earlier, and they line up, so nothing is asked about that.
    assert_eq!(open_step(&window), 4);
    window.get_by_label("Yes");
    write_in(&mut window, "Ignore changes smaller than:", "0.01");
    click(&mut window, "Areas halves");
    wait(&mut window, "the polygons", is_quiet);
    click(&mut window, "Measure");
    wait(&mut window, "the change", is_quiet);
    assert_eq!(open_step(&window), 5);

    let raster = |path: &Path| geotiffy_core::Raster::open(path).unwrap();
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let outlines = geotiffy_core::Outlines::load(&halves, None, Some("Name")).unwrap();
    let (later, earlier) = (raster(&june), raster(&may));
    let whole = later
        .cut_and_fill(1, &earlier, 1, 0.01, &mut go_on)
        .unwrap();
    let within = later
        .cut_and_fill_within(1, &earlier, 1, 0.01, &outlines, &mut go_on)
        .unwrap();
    assert!((whole.fill / 3200.0 - 1.0).abs() < 0.01, "{whole:?}");
    assert!((within[0].fill - whole.fill).abs() < 1e-6 && within[0].cut == 0.0);
    assert!((within[1].cut - whole.cut).abs() < 1e-6 && within[1].fill == 0.0);
    let cubic = |volume: f64| crate::app::sizes::volume_text(Measures::Metric, volume, true);
    window.get_by_label(&format!(
        "Cut {}, fill {}, net {}",
        cubic(whole.cut),
        cubic(whole.fill),
        cubic(whole.net())
    ));
    window.get_by_label("Quarry");
    window.get_by_label("Yard");
    let by_job = save_sums(&mut window, &folder.path().join("job.csv"));
    let names = ["Quarry".to_owned(), "Yard".to_owned()];
    let within: Vec<_> = names.into_iter().zip(within).collect();
    assert_eq!(
        by_job.trim_start_matches('\u{feff}'),
        whole.table_with(&within).csv()
    );
    let report = app(&mut window).analysing.summing.compared().unwrap();
    assert_eq!(saving::Reporting::name(&*report), "june-change.html");
    let html = save_report(&mut window, report, &folder.path().join("change.html"));
    assert!(html.contains("Quarry") && html.contains("may.tif"));

    // One more layer that shows heights is no reason to ask again.
    // In the panel "Job", and also in "Results".
    let first = |window: &Window, act: &dyn Fn(&egui_kittest::Node)| {
        let mut buttons = window.query_all_by_label("Show the change on the map");
        act(&buttons.next().unwrap());
    };
    first(&window, &|button| button.scroll_to_me());
    window.run_steps(4);
    first(&window, &|button| button.click());
    window.run_steps(2);
    wait(&mut window, "the live layer", is_quiet);
    assert_eq!(layers(&mut window)[0], "Change since may");
    assert_eq!(open_step(&window), 5);

    use_tool(&mut window, "june", "Cut and fill");
    wait(&mut window, "the polygons", is_quiet);
    let areas = window.get_by_role_and_label(egui::Role::ComboBox, "Areas:");
    let areas = areas.accesskit_node().value();
    assert_eq!(areas.as_deref(), Some("The polygons of a layer"));
    click(&mut window, "Measure");
    wait(&mut window, "the change", is_quiet);
    let by_tool = save_sums(&mut window, &folder.path().join("tool.csv"));
    assert_eq!(by_job, by_tool);
}

#[test]
fn a_shifted_survey_is_lined_up_in_a_job_and_the_copy_is_compared() {
    let folder = tempfile::tempdir().unwrap();
    let (may, june) = write_surveys(folder.path(), (3.0, -2.0));
    let mut window = open(&[&may, &june]);
    from_menu(&mut window, "Jobs", "Compare two surveys");
    click(&mut window, "Later june");
    wait(&mut window, "the shift", is_quiet);
    assert_eq!(open_step(&window), 3);
    window.get_by_label("The surveys look shifted.");
    window.get_by_label_contains("To be moved 3.0");
    assert!(!is_enabled(&window, "Step 4: What to ignore"));
    // As they are, on demand.
    click(&mut window, "Leave them as they are");
    window.run_steps(2);
    assert_eq!(open_step(&window), 4);
    window.get_by_label_contains("No, and left as they are. ");

    click(&mut window, "Step 3: Do they line up?");
    wait(&mut window, "the shift", is_quiet);
    assert!(is_enabled(&window, "Line them up"));
    let context = window.ctx.clone();
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "june-lined-up.tif");
    let moved = folder.path().join("moved.tif");
    let chosen = moved.clone();
    app(&mut window).write(Maker::Analysis, order, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the copy", is_quiet);
    wait(&mut window, "its shift", is_quiet);
    assert_eq!(layers(&mut window)[0], "moved");
    // There are three now, and it is known which two are meant.
    assert_eq!(open_step(&window), 4);
    window.get_by_label("moved");
    write_in(&mut window, "Ignore changes smaller than:", "0.5");
    click(&mut window, "Measure");
    wait(&mut window, "the change", is_quiet);
    assert_eq!(open_step(&window), 5);
    window.get_by_label("Cut and fill of moved since may");
}

#[test]
fn a_comparison_asks_for_the_earlier_survey_and_again_for_one_that_is_gone() {
    let folder = tempfile::tempdir().unwrap();
    let (may, june) = write_surveys(folder.path(), (0.0, 0.0));
    let mut window = open(&[&june]);
    from_menu(&mut window, "Jobs", "Compare two surveys");
    window.run_steps(2);
    assert_eq!(open_step(&window), 2);
    app(&mut window).guide.ask_for_file();
    app(&mut window).waiting.push_back(may);
    wait(&mut window, "the earlier survey", is_quiet);
    wait(&mut window, "the shift", is_quiet);
    assert_eq!(open_step(&window), 4);
    window.get_by_label("june");

    // Areas drawn on the map get numbers of their own.
    click(&mut window, "Draw on the map");
    draw(&mut window, &UPPER);
    draw(&mut window, &LOWER);
    write_in(&mut window, "Name of Area 2", "Yard");
    click(&mut window, "Done");
    click(&mut window, "Measure");
    wait(&mut window, "the change", is_quiet);
    assert_eq!(open_step(&window), 5);
    window.get_by_label("Area 1");
    window.get_by_label("Yard");
    // None of them is wanted any more.
    click(&mut window, "Step 4: What to ignore");
    click(&mut window, "None");
    assert!(!is_enabled(&window, "Step 5: The report"));

    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).remove(layer);
    window.run_steps(4);
    assert_eq!(open_step(&window), 2);
}

/// What stands on the level ground of a site, in pixels of a metre: left, top, right, bottom and height. The last one is too low
/// to be found.
const HOUSE: (usize, usize, usize, usize, f32) = (20, 20, 36, 36, 6.0);
const BANK: (usize, usize, usize, usize, f32) = (80, 60, 92, 72, 4.0);
const SLAB: (usize, usize, usize, usize, f32) = (90, 16, 98, 24, 0.3);

fn write_site(path: &Path) {
    test_files::write_surface(path, (120, 100), 1.0, |x, y| {
        let is_in = |(left, top, right, bottom, _): &(usize, usize, usize, usize, f32)| {
            (*left..*right).contains(&x) && (*top..*bottom).contains(&y)
        };
        let standing = [HOUSE, BANK, SLAB].into_iter().find(is_in);
        10.0 + standing.map_or(0.0, |it| it.4)
    });
}

/// The middle of something, in pixels of the site.
fn middle((left, top, right, bottom, _): (usize, usize, usize, usize, f32)) -> (usize, usize) {
    ((left + right) / 2, (top + bottom) / 2)
}

/// Where a pixel of the site is seen, from the middle of the map.
fn on_map(window: &mut Window, (x, y): (usize, usize)) -> egui::Vec2 {
    window.run_steps(30);
    let app = app(window);
    let (west, north) = test_files::GROUND_CORNER;
    let place = (west + x as f64 + 0.5, north - y as f64 - 0.5);
    let canvas = app.here.canvas;
    app.here.view.unwrap().to_window(canvas, place) - canvas.center()
}

/// Clicks on a pixel of the site.
fn click_site(window: &mut Window, pixel: (usize, usize)) {
    let place = on_map(window, pixel);
    click_map(window, place.x, place.y);
    wait(window, "the stroke", is_quiet);
}

/// Drags from one pixel of the site to another.
fn drag_site(window: &mut Window, from: (usize, usize), to: (usize, usize)) {
    let [from, to] = [from, to].map(|pixel| on_map(window, pixel));
    super::editing::drag_on_map(window, egui::PointerButton::Primary, from, to);
    wait(window, "the stroke", is_quiet);
}

const CORRECT: &str = "Step 3: Correct it";

/// Opens a site, and has the job find what stands on it.
fn find_what_stands(path: &Path) -> Window {
    let mut window = open(&[path]);
    from_menu(&mut window, "Jobs", "Clean to bare ground");
    wait(&mut window, "what the marks will be like", is_quiet);
    assert_eq!(open_step(&window), 2);
    find_it(&mut window);
    window
}

fn find_it(window: &mut Window) {
    click(window, "Find it");
    wait(window, "the marks", is_quiet);
    wait(window, "the marks to be looked at", is_quiet);
    assert_eq!(open_step(window), 3);
}

/// Presses "Write the ground", with the file that the user would choose in the dialog.
fn write_the_ground(window: &mut Window, result: &Path) {
    wait(window, "what the ground will be like", is_quiet);
    assert!(is_enabled(window, "Write the ground"));
    let context = window.ctx.clone();
    let order = app(window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "site-ground.tif");
    let chosen = result.to_owned();
    app(window).write(Maker::Analysis, order, &context, move || Ok(Some(chosen)));
    wait(window, "the ground", is_quiet);
}

fn is_visible(window: &mut Window, layer: &str) -> bool {
    let mut layers = app(window).map.layers().iter();
    layers.find(|it| it.name == layer).unwrap().is_visible
}

#[test]
fn a_surface_is_cleaned_to_bare_ground_with_marks_that_are_corrected_by_hand() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.tif");
    write_site(&path);
    let mut window = find_what_stands(&path);
    // The marks are a layer, and a file that the user hears nothing of.
    assert_eq!(layers(&mut window), ["site-not-ground", "site"]);
    assert_eq!(names(&folder), ["site.tif"]);
    let recent = app(&mut window).recent.clone();
    assert_eq!(recent.len(), 1);
    assert!(app(&mut window).messages.is_empty());
    let marks = app(&mut window).map.layers()[0].id();
    let file = app(&mut window).shown[&marks].file.path().to_owned();
    assert!(file.exists());
    let Colours::Values(values) = &style(&mut window, 0).colours else {
        panic!("the marks have a colour of their own");
    };
    let colours: Vec<_> = values.values().iter().map(|it| it.colour).collect();
    assert_eq!(colours, [[230, 30, 30, 150]]);

    // The bank is ground, and the slab is not.
    click(&mut window, "Unmark");
    type_number(&mut window, "Width of the brush:", "24");
    click_site(&mut window, middle(BANK));
    click(&mut window, "Mark more");
    type_number(&mut window, "Width of the brush:", "10");
    drag_site(&mut window, (90, 20), (98, 20));
    // The keys take back what was painted, and make it again.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    wait(&mut window, "the undo", is_quiet);
    assert!(is_enabled(&window, "Redo"));
    window.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    wait(&mut window, "the redo", is_quiet);
    assert!(!is_enabled(&window, "Redo"));
    assert!(app(&mut window).brush().is_some());

    click(&mut window, "Go on");
    assert_eq!(open_step(&window), 4);
    assert!(app(&mut window).brush().is_none());
    window.get_by_label("Corrected by hand");
    let ground = folder.path().join("ground.tif");
    write_the_ground(&mut window, &ground);
    assert_eq!(layers(&mut window)[0], "ground");
    assert!(!is_visible(&mut window, "site-not-ground") && is_visible(&mut window, "ground"));
    window.get_by_label_contains("The ground is on the map now");
    assert_eq!(app(&mut window).recent.len(), 2);
    let held = |place| super::editing::held(&ground, middle(place));
    assert!((held(HOUSE) - 10.0).abs() < 0.01, "{}", held(HOUSE));
    assert!((held(SLAB) - 10.0).abs() < 0.01, "{}", held(SLAB));
    assert_eq!(held(BANK), 14.0);

    // What is left can be corrected, and the marks are seen again for that. Then nothing is filled.
    click(&mut window, CORRECT);
    window.run_steps(2);
    assert!(is_visible(&mut window, "site-not-ground"));
    click(&mut window, "Go on");
    click(&mut window, "Left without data");
    let empty = folder.path().join("empty.tif");
    write_the_ground(&mut window, &empty);
    let nodata = test_files::NODATA;
    assert_eq!(super::editing::held(&empty, middle(HOUSE)), nodata);
    assert_eq!(super::editing::held(&empty, middle(BANK)), 14.0);

    // The program ends without dropping anything.
    app(&mut window).close();
    assert!(!file.parent().unwrap().exists());
}

#[test]
fn what_stands_on_the_ground_is_found_again_only_when_something_else_is_asked() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.tif");
    write_site(&path);
    let mut window = find_what_stands(&path);
    let marks = |window: &mut Window| app(window).map.layers()[0].id();
    let first = marks(&mut window);
    click(&mut window, "Mark more");
    click_site(&mut window, middle(SLAB));

    click(&mut window, "Step 2: What stands on it");
    assert!(window.query_by_label("Find it").is_none());
    click(&mut window, "Go on");
    assert_eq!(open_step(&window), 3);
    click(&mut window, "Step 2: What stands on it");
    // A narrower one than the house, which is taken for ground then.
    write_in(&mut window, "Widest building or tree:", "8");
    wait(&mut window, "what the marks will be like", is_quiet);
    assert!(!is_enabled(&window, CORRECT));
    window.get_by_label("What is found takes the place of the marks that you corrected.");
    find_it(&mut window);
    assert_eq!(layers(&mut window), ["site-not-ground", "site"]);
    assert!(marks(&mut window) != first);
    assert!(!is_enabled(&window, "Undo"));

    // Without the layer there are no marks.
    let layer = marks(&mut window);
    app(&mut window).remove(layer);
    window.run_steps(4);
    assert_eq!(open_step(&window), 2);
    write_in(&mut window, "Higher than the ground by:", "high");
    window.get_by_label("The height above the ground has to be a number.");
    assert!(window.query_by_label("Find it").is_none());
}

#[test]
fn a_surface_whose_file_lacks_what_is_seen_is_not_cleaned() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.tif");
    write_site(&path);
    let mut window = open(&[&path]);
    super::editing::edit(&mut window, "site");
    super::editing::change_pixel(&mut window, "11");
    from_menu(&mut window, "Jobs", "Clean to bare ground");
    window.run_steps(2);
    assert_eq!(open_step(&window), 1);
    window.get_by_label_contains("This layer has edits that are not saved.");
    assert!(!is_enabled(&window, "Step 2: What stands on it"));
    super::editing::press(&mut window, "Undo");
    window.run_steps(2);
    assert_eq!(open_step(&window), 2);
}

#[test]
fn the_marks_of_a_job_belong_to_no_project_and_their_brush_to_no_other_tool() {
    use egui::ViewportCommand::CancelClose;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.tif");
    write_site(&path);
    let mut window = find_what_stands(&path);
    click(&mut window, "Mark more");
    click_site(&mut window, middle(SLAB));
    let marks = app(&mut window).map.layers()[0].id();
    assert!(app(&mut window).editing.is_at_risk(marks));
    assert_eq!(app(&mut window).current_project().layers.len(), 1);
    assert!(!super::editing::ask_to_close(&mut window).contains(&CancelClose));

    // Measuring, another job and closing the panel put the brush down.
    from_menu(&mut window, "Measure on the map", "Measure length");
    assert!(app(&mut window).brush().is_none());
    click(&mut window, "Mark more");
    assert!(app(&mut window).brush().is_some() && app(&mut window).here.measuring.is_none());
    from_menu(&mut window, "Jobs", "Measure stockpiles");
    assert!(app(&mut window).brush().is_none());
    from_menu(&mut window, "Jobs", "Clean to bare ground");
    assert_eq!(open_step(&window), 3);
    click(&mut window, "Mark more");
    click(&mut window, "Close the panel Job");
    assert!(app(&mut window).brush().is_none());
    // Nor do the keys change marks that are not at hand.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    wait(&mut window, "nothing", is_quiet);
    assert!(app(&mut window).editing.can_undo(marks));
}

const FOR_CAD: &str = "Contours and sections for CAD";

/// Opens files, and starts the job that draws contours and sections.
fn draw_for_cad(files: &[&Path]) -> Window {
    let mut window = open(files);
    from_menu(&mut window, "Jobs", FOR_CAD);
    wait(&mut window, "what will be made", is_quiet);
    window
}

/// Presses "Write the contours", with the file that the user would choose in the dialog.
fn write_the_contours(window: &mut Window, result: &Path) {
    wait(window, "what the contours will be like", is_quiet);
    assert!(is_enabled(window, "Write the contours"));
    let context = window.ctx.clone();
    let order = app(window).order_for(Maker::Analysis).unwrap();
    let chosen = result.to_owned();
    app(window).write(Maker::Analysis, order, &context, move || Ok(Some(chosen)));
    wait(window, "the contours", is_quiet);
}

/// Draws a line across the middle of the hills, and waits for the sections across it.
fn draw_across(window: &mut Window) {
    for x in [501_200.0, 501_800.0] {
        click_place(window, (x, 4_982_000.0));
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(window, "the sections", is_quiet);
}

fn found_sections(window: &mut Window) -> std::sync::Arc<super::super::sectioning::Found> {
    let found = app(window).analysing.sectioning.found();
    found.unwrap().clone()
}

/// The drawing of the sections that are on the map now.
fn drawing_of_sections(window: &mut Window, result: &Path) -> String {
    let found = found_sections(window);
    let context = window.ctx.clone();
    let chosen = result.to_owned();
    app(window).write_sections(found, &context, move || Ok(Some(chosen)));
    wait(window, "the drawing", is_quiet);
    fs::read_to_string(result).unwrap()
}

#[test]
fn contours_and_sections_for_cad_are_those_of_the_tools() {
    let (folder, path) = hills();
    let at = |name: &str| folder.path().join(name);
    let mut window = open(&[&path]);
    // What is chosen for the tool does not go for the job.
    use_tool(&mut window, "map", "Contours");
    choose(&mut window, "Lines:", "At typed heights");
    write_in(&mut window, "Heights:", "33");
    from_menu(&mut window, "Jobs", FOR_CAD);
    wait(&mut window, "what will be made", is_quiet);
    // There is one raster, so nothing is asked about it.
    assert_eq!(open_step(&window), 2);
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "map-contours.dxf");
    write_in(&mut window, "Every:", "0");
    window.get_by_label("The height from one line to the next has to be more than 0.");
    assert!(!is_enabled(&window, "Write the contours"));
    write_in(&mut window, "Every:", "50");
    write_the_contours(&mut window, &at("job.dxf"));
    assert_eq!(open_step(&window), 3);
    window.get_by_label("job.dxf");
    assert_eq!(layers(&mut window), ["job", "map"]);
    let drawn = |name: &str| fs::read_to_string(at(name)).unwrap();

    assert!(!app(&mut window).panels[CHART].is_open);
    click(&mut window, "Draw a line");
    window.get_by_label_contains("Click along a line on the map");
    draw_across(&mut window);
    assert!(app(&mut window).panels[CHART].is_open);
    assert!(app(&mut window).sections_shown().is_some());
    type_number(&mut window, "Every:", "100");
    type_number(&mut window, "Width:", "300");
    wait(&mut window, "the sections", is_quiet);
    assert!(is_enabled(&window, "Save as DXF"));
    let sections = drawing_of_sections(&mut window, &at("job-sections.dxf"));
    assert!(sections.contains("Section 2 at 100"));

    // The same by hand.
    use_tool(&mut window, "map", "Contours");
    choose(&mut window, "Lines:", "At equal distances");
    write_in(&mut window, "Every:", "50");
    choose(&mut window, "File:", "DXF, for CAD");
    make(&mut window, Maker::Analysis, &at("tool.dxf"));
    assert!(drawn("job.dxf") == drawn("tool.dxf"));
    let of_job = found_sections(&mut window);
    use_tool(&mut window, "map", "Sections across a line");
    wait(&mut window, "the sections", is_quiet);
    let by_hand = found_sections(&mut window);
    assert!(by_hand.asked == of_job.asked);
    let by_hand = drawing_of_sections(&mut window, &at("tool-sections.dxf"));
    assert!(by_hand == sections);
}

#[test]
fn sections_for_cad_are_drawn_without_contours_and_the_chart_goes_with_them() {
    let (folder, path) = hills();
    let mut window = draw_for_cad(&[&path]);
    click(&mut window, "Go on without contours");
    assert_eq!(open_step(&window), 3);
    window.get_by_label("Left out");
    click(&mut window, "Draw a line");
    draw_across(&mut window);
    assert!(app(&mut window).panels[CHART].is_open);
    // The line is there again after another step, with its chart.
    click(&mut window, "Step 2: The contours");
    window.run_steps(2);
    assert!(!app(&mut window).panels[CHART].is_open);
    assert!(app(&mut window).sections_shown().is_none());
    // The button moves down when it is known what the contours will be like.
    wait(&mut window, "what the contours will be like", is_quiet);
    click(&mut window, "Go on");
    window.run_steps(2);
    assert!(app(&mut window).panels[CHART].is_open);
    from_menu(&mut window, "Jobs", FOR_CAD);
    window.run_steps(2);
    assert_eq!(open_step(&window), 3);
    assert!(app(&mut window).panels[CHART].is_open);

    // They can still be written.
    click(&mut window, "Step 2: The contours");
    write_the_contours(&mut window, &folder.path().join("late.dxf"));
    assert_eq!(open_step(&window), 3);
    window.get_by_label("late.dxf");
}

#[test]
fn the_job_for_cad_keeps_its_ground_when_a_layer_is_added_and_asks_again_for_another() {
    let (folder, path) = hills();
    let site = folder.path().join("site.tif");
    write_site(&site);
    let mut window = draw_for_cad(&[&path]);
    write_the_contours(&mut window, &folder.path().join("lines.dxf"));
    app(&mut window).waiting.push_back(site);
    wait(&mut window, "the site", is_quiet);
    assert_eq!(open_step(&window), 3);
    window.get_by_label("lines.dxf");
    click(&mut window, "Step 1: The ground");
    click(&mut window, "Ground site");
    // The contours are not of this one.
    assert_eq!(open_step(&window), 2);
    wait(&mut window, "what will be made", is_quiet);
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "site-contours.dxf");
    // Those that another job has written are not its answer.
    from_menu(&mut window, "Jobs", "Clean to bare ground");
    window.run_steps(2);
    app(&mut window).guide.made(Some(Path::new("other.tif")));
    from_menu(&mut window, "Jobs", FOR_CAD);
    window.run_steps(2);
    assert_eq!(open_step(&window), 2);
}

pub(super) const TO_PRINT: &str = "Make a page to print";

/// Opens the page of the job in "Layouts", and returns it.
pub(super) fn page_in_layouts(window: &mut Window) -> PrintLayout {
    click(window, "Open in Layouts");
    window.run_steps(2);
    assert!(app(window).designer.is_open);
    wait(window, "the previews", is_quiet);
    app(window).layouts.last().unwrap().clone()
}

/// Leaves "Layouts", and goes on with the job.
pub(super) fn back_to_the_job(window: &mut Window) {
    assert!(!app(window).panels[JOB].is_open);
    app(window).designer.is_open = false;
    window.run_steps(2);
    from_menu(window, "Jobs", TO_PRINT);
    // What was done of it is still done.
    assert_eq!(open_step(window), 4);
}

pub(super) fn map_of(layout: &PrintLayout) -> geotiffy_core::MapItem {
    let map = (layout.items.iter()).find_map(|item| match &item.content {
        ItemContent::Map(map) => Some(map.clone()),
        _ => None,
    });
    map.unwrap()
}

fn texts(layout: &PrintLayout) -> Vec<&str> {
    let texts = layout.items.iter().filter_map(|item| match &item.content {
        ItemContent::Text(text) => Some(text.text.as_str()),
        _ => None,
    });
    texts.collect()
}

/// Whether what a map item shows is the area of the hills.
pub(super) fn is_all_of_the_hills(map: &geotiffy_core::MapItem) -> bool {
    let MapPlace::Area {
        west,
        south,
        east,
        north,
    } = map.place
    else {
        return false;
    };
    let hills = [500_000.0, 4_981_000.0, 503_000.0, 4_983_000.0];
    let found = [west, south, east, north];
    found
        .iter()
        .zip(hills)
        .all(|(one, other)| (one - other).abs() < 0.01)
}

#[test]
fn a_page_to_print_shows_what_is_seen_at_a_round_scale_and_is_saved_as_its_layout_prints() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    from_menu(&mut window, "Jobs", TO_PRINT);
    // What it shows needs no answer, and what it says has one to begin with.
    assert_eq!(open_step(&window), 2);
    window.get_by_label("The map as it is seen now");
    write_in(&mut window, "Below it:", "For the client");
    click(&mut window, "Go on");
    assert_eq!(open_step(&window), 4);
    window.get_by_label("map, For the client");
    let context = window.ctx.clone();
    let view = &app(&mut window).here;
    let seen = view.view.unwrap().area(view.canvas);
    let layout = page_in_layouts(&mut window);
    assert_eq!(layout.name, "map");
    assert_eq!(layout.page.paper, Paper::A4);
    let map = map_of(&layout);
    let MapPlace::Area { west, east, .. } = map.place else {
        panic!("{:?}", map.place);
    };
    assert_eq!((west, east), (seen.west, seen.east));
    // All that is seen fits, at the next scale that people use.
    let scale = map.scale.unwrap();
    assert!(
        [10_000.0, 20_000.0, 25_000.0, 50_000.0].contains(&scale),
        "{scale}"
    );
    let item = &layout.items[0];
    assert!(seen.width() <= item.width / 1000.0 * scale * 1.001);
    let texts = texts(&layout);
    assert_eq!(
        texts,
        ["map", "For the client", "Scale {scale}\n{crs}\n{date}"]
    );
    wait(&mut window, "the previews", is_quiet);
    assert!(app(&mut window).messages.is_empty());

    // The page is saved without being a layout of the map, and is the one that "Layouts" exports.
    let export = |window: &mut Window, is_page: bool| {
        let file = folder.path().join(format!("{is_page}.pdf"));
        let chosen = file.clone();
        let ask = move || Ok(Some(chosen));
        match is_page {
            true => app(window).export_page(layout.clone(), &context, ask),
            false => app(window).export_layout_as(&context, (300, None), (None, false), ask),
        }
        wait(window, "the page", is_quiet);
        let told = app(window).messages.pop().unwrap();
        assert!(
            told.starts_with("Saved ") && !told.contains("Left out"),
            "{told}"
        );
        fs::read(file).unwrap()
    };
    let by_layouts = export(&mut window, false);
    app(&mut window).layouts.clear();
    let by_job = export(&mut window, true);
    assert!(by_job == by_layouts);
    assert!(app(&mut window).layouts.is_empty());
}

#[test]
fn a_page_to_print_shows_a_whole_layer_on_the_paper_and_at_the_scale_that_are_chosen() {
    let (folder, path) = hills();
    let site = folder.path().join("site.tif");
    write_site(&site);
    let mut window = open(&[&path, &site]);
    from_menu(&mut window, "Jobs", TO_PRINT);
    click(&mut window, "Step 1: What it shows");
    click(&mut window, "All of map");
    assert_eq!(open_step(&window), 2);
    write_in(&mut window, "Title:", "The hills");
    click(&mut window, "Go on");
    // The way round that they fill better.
    window.get_by_label("A4 across, 1:20000");
    click(&mut window, "Step 3: The paper");
    // 3 km by 2 km: across they are 1:15000 on 200 mm.
    window.get_by_value("Round, 1:20000");
    choose(&mut window, "Paper:", "A3");
    click(&mut window, "Upright");
    choose(&mut window, "Scale:", "Of my own");
    type_number(&mut window, "Scale 1:", "5000");
    window.get_by_label_contains("Not all of it fits at this scale");
    type_number(&mut window, "Scale 1:", "30000");
    assert!(
        window
            .query_by_label_contains("Not all of it fits")
            .is_none()
    );
    click(&mut window, "Go on");
    window.get_by_label("A3 upright, 1:30000");
    let layout = page_in_layouts(&mut window);
    assert_eq!(
        (layout.page.paper, layout.page.landscape),
        (Paper::A3, false)
    );
    assert_eq!(layout.name, "The hills");
    let map = map_of(&layout);
    assert!(is_all_of_the_hills(&map), "{map:?}");
    assert_eq!(map.scale, Some(30_000.0));

    // As large as it fits needs no number. A second page of the same name gets one of its own.
    back_to_the_job(&mut window);
    click(&mut window, "Step 3: The paper");
    choose(&mut window, "Scale:", "As large as it fits");
    click(&mut window, "Go on");
    let layout = page_in_layouts(&mut window);
    assert_eq!(
        (map_of(&layout).scale, layout.name.as_str()),
        (None, "The hills 2")
    );

    // Without the layer, it is what is seen again.
    back_to_the_job(&mut window);
    let layer = (app(&mut window).map.layers().iter())
        .find(|it| it.name == "map")
        .unwrap()
        .id();
    app(&mut window).remove(layer);
    window.run_steps(2);
    window.get_by_label("The map as it is seen now");
}

#[test]
fn a_page_to_print_starts_on_an_empty_map_and_shows_the_file_that_is_opened_for_it() {
    let (folder, path) = hills();
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let mut window = window();
    click(&mut window, TO_PRINT);
    assert_eq!(open_step(&window), 1);
    window.get_by_label("The map is empty.");
    app(&mut window).guide.ask_for_file();
    app(&mut window).waiting.push_back(piles);
    wait(&mut window, "the piles", is_quiet);
    assert_eq!(open_step(&window), 2);
    window.get_by_label("All of piles");
    // What is opened later is not asked for.
    app(&mut window).waiting.push_back(path);
    wait(&mut window, "the hills", is_quiet);
    window.get_by_label("All of piles");
}

/// As the user does it, in "Settings".
pub(super) fn choose_units(window: &mut Window, units: &str) {
    from_menu(window, "File", "Settings");
    choose(window, "Units:", units);
    window.key_press(egui::Key::Escape);
    window.run_steps(2);
}

/// Every text on the window with `part` in it.
fn texts_with(window: &Window, part: &str) -> Vec<String> {
    let found = window.query_all_by_label_contains(part);
    found
        .filter_map(|it| it.accesskit_node().label().or(it.accesskit_node().value()))
        .collect()
}

#[test]
fn a_job_shows_the_piles_in_the_units_chosen_and_keeps_what_was_measured() {
    let (folder, path) = hills();
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let mut window = open(&[&path, &piles]);
    measure_stockpiles(&mut window);
    wait(&mut window, "the polygons", is_quiet);
    write_in(&mut window, "Density:", "1.6");
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    let metric = save_sums(&mut window, &folder.path().join("metric.csv"));

    choose_units(&mut window, "United States");
    // Measured already, and only shown in other units: 1.6 t/m³ are 1.3484 tons in a cubic yard.
    assert_eq!(open_step(&window), 4);
    let all = above(&path, &piles);
    let (yards, tons) = (all / 0.764_554_857_984, all * 1.6 / 0.907_184_74);
    let decimals = |size: f64| if size < 1e5 { 2 } else { 0 };
    window.get_by_label(&format!(
        "2 piles: {yards:.*} yd³, {tons:.*} tons",
        decimals(yards),
        decimals(tons)
    ));
    window.get_by_label("Above, tons");
    let from = texts_with(&window, "Plane through the outline, 1.348");
    assert!(from[0].ends_with(" tons/yd³"), "{from:?}");
    assert_eq!(texts_with(&window, " m³"), [""; 0]);
    let report = app(&mut window).analysing.summing.report().unwrap();
    let html = save_report(&mut window, report, &folder.path().join("us.html"));
    assert!(html.contains("yd³") && html.contains("Tons at 1.348"));
    // Tables for other programs stay in metres.
    let us = save_sums(&mut window, &folder.path().join("us.csv"));
    assert_eq!(metric, us);

    choose_units(&mut window, "Metric");
    window.get_by_label("Plane through the outline, 1.6 t/m³");
}

#[test]
fn a_job_checks_a_surface_in_the_units_chosen_with_what_is_allowed_converted() {
    let (folder, path) = hills();
    let points = folder.path().join("survey.geojson");
    write_checkpoints(&points, &[("P1", 10, 10, 2.0), ("P2", 100, 50, 2.0)]);
    let mut window = open(&[&path, &points]);
    from_menu(&mut window, "Jobs", "Check accuracy");
    wait(&mut window, "the check", is_quiet);
    write_in(&mut window, "Largest RMSE allowed:", "2.5");
    click(&mut window, "Check");
    window.run_steps(2);
    choose_units(&mut window, "United States");
    assert_eq!(open_step(&window), 4);
    window.get_by_label("An RMSE of 8.2021 ft");
    window.get_by_label("The RMSE is within the 8.202 ft allowed.");
    // 2 metres.
    window.get_by_label_contains("6.562 ft at P");
    let report = app(&mut window).analysing.surveying.report().unwrap();
    let html = save_report(&mut window, report, &folder.path().join("us.html"));
    assert!(html.contains("within the 8.202 ft"), "{html}");

    // In feet now, and compared with the difference in feet.
    click(&mut window, "Step 3: What is allowed");
    write_in(&mut window, "Largest RMSE allowed:", "6");
    click(&mut window, "Check");
    window.run_steps(2);
    window.get_by_label("The RMSE is more than the 6 ft allowed.");
}

#[test]
fn a_job_compares_surveys_in_the_units_chosen_and_ignores_the_same() {
    let folder = tempfile::tempdir().unwrap();
    let (may, june) = write_surveys(folder.path(), (0.0, 0.0));
    let mut window = open(&[&may, &june]);
    choose_units(&mut window, "United States");
    from_menu(&mut window, "Jobs", "Compare two surveys");
    wait(&mut window, "the layers", is_quiet);
    click(&mut window, "Later june");
    wait(&mut window, "the shift", is_quiet);
    // The pit of 1 metre is smaller than 4 feet, and the heap of 2 metres is not.
    write_in(&mut window, "Ignore changes smaller than:", "4");
    click(&mut window, "Measure");
    wait(&mut window, "the change", is_quiet);
    window.get_by_label("Changes smaller than 4 ft");
    let found = texts_with(&window, "Cut 0.00 yd³, fill ");
    assert_eq!(found.len(), 1, "{:?}", texts_with(&window, "Cut "));
    window.get_by_label("Highest fill");
    window.get_by_label("Smaller than 4 ft");
    window.get_by_label_contains("6.56");
    choose_units(&mut window, "Metric");
    // The same result, and not to be measured again.
    window.get_by_label("Changes smaller than 1.2192 m");
    let found = texts_with(&window, "Cut 0.00 m³, fill ");
    assert_eq!(
        found.len(),
        1,
        "{:?} {:?}",
        open_step(&window),
        texts_with(&window, "")
    );
}
