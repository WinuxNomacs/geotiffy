//! The panel "Job": the steps of each job, and that they give what the tools give that they are made of.

use super::analysing::{hills, save_sums, use_tool, write_surveyed};
use super::*;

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
fn open_step(window: &Window) -> usize {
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
    let cubic = summing::volume_text(all, true);
    let tonnes = summing::tonnes_text(all * 1.6);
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
fn save_report(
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
fn write_checkpoints(path: &Path, points: &[(&str, usize, usize, f64)]) {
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
fn write_surveys(folder: &Path, wrong: (f64, f64)) -> (PathBuf, PathBuf) {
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
    let cubic = |volume: f64| summing::volume_text(volume, true);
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
