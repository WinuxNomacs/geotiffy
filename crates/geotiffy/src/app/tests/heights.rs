//! Heights that count from the ellipsoid or from the sea: the tool that converts them, and what the tools and jobs that compare
//! heights say of two files that do not match.

use super::analysing::{hills, save_sums, use_tool};
use super::guide::{open_step, save_report, write_checkpoints, write_surveys};
use super::*;
use geotiffy_core::{
    ConvertHeights, ConvertOptions, Features, HeightModel, HeightsFrom, HeightsIn, LineFile,
    ModelFolder, Raster,
};

const SEA: &str = "EGM2008 height (EGM2008): World";
const ELLIPSOID: &str = "Above the ellipsoid";
const NOT_THE_SAME: &str = "The heights do not count from the same";

fn sea() -> HeightsFrom {
    let model = HeightModel::all().iter().find(|it| it.name == "EGM2008");
    HeightsFrom::Model(model.unwrap())
}

fn convert(from: &Path, way: (HeightsFrom, HeightsFrom), to: &Path) {
    let how = ConvertHeights {
        band: 1,
        from: way.0,
        to: way.1,
        options: ConvertOptions::default(),
    };
    let raster = Raster::open(from).unwrap();
    let go_on = &mut |_| std::ops::ControlFlow::Continue(());
    (raster.convert_heights(&how, &ModelFolder::default(), to, go_on)).unwrap();
}

/// The same heights in a file that names them: above the sea.
fn say_sea(file: &Path, result: &Path) {
    let folder = tempfile::tempdir().unwrap();
    let between = folder.path().join("between.tif");
    convert(file, (sea(), HeightsFrom::Ellipsoid), &between);
    convert(&between, (HeightsFrom::Ellipsoid, sea()), result);
}

/// "may" above the ellipsoid and "june" above the sea, of the ground of `write_surveys`.
fn mixed_surveys(folder: &Path) -> (PathBuf, PathBuf) {
    let raw = folder.join("raw");
    fs::create_dir(&raw).unwrap();
    let (may, june) = write_surveys(&raw, (0.0, 0.0));
    let (new_may, new_june) = (folder.join("may.tif"), folder.join("june.tif"));
    convert(&may, (sea(), HeightsFrom::Ellipsoid), &new_may);
    say_sea(&june, &new_june);
    (new_may, new_june)
}

/// The hills above the sea, and points 2 metres below them whose heights are above the ellipsoid.
fn mixed_check(folder: &Path, raw: &Path) -> (PathBuf, PathBuf) {
    let surface = folder.join("dsm.tif");
    say_sea(raw, &surface);
    let points = folder.join("raw.geojson");
    write_checkpoints(&points, &[("P1", 10, 10, 2.0), ("P2", 100, 50, 2.0)]);
    let go_on = &mut |_| std::ops::ControlFlow::Continue(());
    let points = Features::open(&points, go_on).unwrap();
    let way = (sea(), HeightsFrom::Ellipsoid);
    let models = ModelFolder::default();
    let (points, _) = (points.convert_heights(HeightsIn::Shapes, way, None, &models)).unwrap();
    let file = folder.join("survey.gpkg");
    assert_eq!(LineFile::named(&file).unwrap(), LineFile::GeoPackage);
    points.save(&file, None, None, false, go_on).unwrap();
    (surface, file)
}

/// What the button that writes would do, done without a dialog.
fn write(window: &mut Window, button: &str, name: &str, result: &Path) {
    assert!(is_enabled(window, button));
    let context = window.ctx.clone();
    let order = app(window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), name);
    let chosen = result.to_owned();
    app(window).write(Maker::Analysis, order, &context, move || Ok(Some(chosen)));
    wait(window, "the file", is_quiet);
    wait(window, "the layer", is_quiet);
}

fn mean_difference(window: &mut Window) -> f64 {
    let checked = app(window).analysing.surveying.checked().unwrap();
    checked.check.summary.unwrap().mean
}

#[test]
fn a_surface_is_converted_once_it_is_known_what_its_heights_count_from() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Convert heights");
    window.get_by_label_contains("Nothing says what these heights count from");
    assert!(!is_enabled(&window, "Write to a file"));
    choose(&mut window, "Convert to:", SEA);
    assert!(!is_enabled(&window, "Write to a file"));
    choose(&mut window, "They count from:", SEA);
    window.get_by_label("The heights count from that already.");
    choose(&mut window, "They count from:", ELLIPSOID);
    let result = folder.path().join("sea.tif");
    write(&mut window, "Write to a file", "map-heights.tif", &result);
    let told = app(&mut window).messages.last().unwrap().clone();
    let expected = "converted from above the ellipsoid to EGM2008 height (EGM2008): -";
    assert!(told.contains(expected), "{told}");
    assert_eq!(layers(&mut window)[0], "sea");
    let crs = Raster::open(&result).unwrap().info().crs.clone().unwrap();
    assert_eq!(crs.heights().as_deref(), Some("EGM2008 height"));

    // The new file says it, so only the other end is asked.
    choose(&mut window, "Layer:", "sea");
    window.get_by_label("The file names its heights: EGM2008 height.");
    choose(&mut window, "Convert to:", ELLIPSOID);
    assert!(is_enabled(&window, "Write to a file"));
}

#[test]
fn a_model_that_is_not_there_is_named_with_its_size_and_server_before_it_is_downloaded() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Convert heights");
    choose(&mut window, "They count from:", ELLIPSOID);
    let models = HeightModel::at(3.0, 45.0);
    let model = models.into_iter().find(|it| !it.is_inside()).unwrap();
    let entry = format!("{}: {}", HeightsFrom::Model(model), model.area);
    choose(&mut window, "Convert to:", &entry);
    let text = format!("{} (", model.name);
    window.get_by_label_contains(&text);
    window.get_by_label_contains("downloads it once from cdn.proj.org");
    assert!(is_enabled(&window, "Download and write to a file"));
}

#[test]
fn points_are_converted_in_their_shapes_or_in_a_column() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("points.geojson");
    let point = r#"{"type": "Feature", "geometry": {"type": "Point", "coordinates": [3.0, 48.0, 150]},
        "properties": {"name": "a", "h": 200}}"#;
    let text = format!(r#"{{"type": "FeatureCollection", "features": [{point}]}}"#);
    fs::write(&path, text).unwrap();
    let mut window = open(&[&path]);
    use_tool(&mut window, "points", "Convert heights");
    let make = |window: &mut Window, result: &Path| {
        window.run_steps(2);
        window.get_by_label("Make a new file");
        let (layer, recipe) = app(window).analysing.counting.offered.clone().unwrap();
        let (context, chosen) = (window.ctx.clone(), result.to_owned());
        app(window).make_shapes(layer, recipe, false, &context, move || Ok(Some(chosen)));
        wait(window, "the new layer", is_quiet);
        let go_on = &mut |_| std::ops::ControlFlow::Continue(());
        Features::open(result, go_on).unwrap()
    };
    choose(&mut window, "Convert to:", SEA);
    let made = make(&mut window, &folder.path().join("shapes.gpkg"));
    // The sea lies 45.9428 m above the ellipsoid there: PROJ 9.5.1, as in the tests of the engine.
    let height = made.heights(0).unwrap().0;
    assert!((height - (150.0 - 45.9428)).abs() < 0.003, "{height}");

    choose(&mut window, "Layer:", "points");
    choose(&mut window, "Heights in:", "The column h");
    // Nothing says what a column counts from.
    window.get_by_label_contains("Nothing says what these heights count from");
    choose(&mut window, "They count from:", ELLIPSOID);
    choose(&mut window, "Convert to:", SEA);
    choose(&mut window, "Measured in:", "feet");
    let made = make(&mut window, &folder.path().join("column.gpkg"));
    let column = (made.info().columns.iter()).position(|it| it.name == "h");
    let Some(geotiffy_core::Entry::Number(height)) = made.entry(0, column.unwrap()) else {
        panic!("{:?}", made.info().columns);
    };
    assert!(
        (height - (200.0 - 45.9428 / 0.3048)).abs() < 0.01,
        "{height}"
    );
    assert_eq!(made.heights(0).unwrap().0, 150.0);
}

#[test]
fn a_check_warns_of_other_heights_and_converts_those_of_the_points_on_demand() {
    let (folder, raw) = hills();
    let (surface, points) = mixed_check(folder.path(), &raw);
    let mut window = open(&[&surface, &points]);
    from_menu(&mut window, "Jobs", "Check accuracy");
    wait(&mut window, "the check", is_quiet);
    // It is not gone past.
    assert_eq!(open_step(&window), 2);
    window.get_by_label_contains(NOT_THE_SAME);
    assert!(mean_difference(&mut window) < -40.0);
    click(&mut window, "Leave them as they are");
    window.run_steps(2);
    assert_eq!(open_step(&window), 3);
    window.get_by_label("survey, 2 points, with their heights as they are");

    click(&mut window, "Step 2: The surveyed points");
    click(&mut window, "Convert the heights");
    wait(&mut window, "the check", is_quiet);
    assert_eq!(open_step(&window), 3);
    window.get_by_label("survey, 2 points");
    let mean = mean_difference(&mut window);
    assert!((mean - 2.0).abs() < 0.01, "{mean}");
    let report = app(&mut window).analysing.surveying.report().unwrap();
    let html = save_report(&mut window, report, &folder.path().join("report.html"));
    assert!(html.contains("converted before the check: from above the ellipsoid"));

    // The tool says the same, and goes back.
    use_tool(&mut window, "dsm", "Check against points");
    wait(&mut window, "the check", is_quiet);
    window
        .get_by_label_contains("The heights of the points were converted from above the ellipsoid");
    assert!(window.query_by_label_contains(NOT_THE_SAME).is_none());
    click(&mut window, "Use them as they were");
    wait(&mut window, "the check", is_quiet);
    window.get_by_label_contains(NOT_THE_SAME);
    assert!(mean_difference(&mut window) < -40.0);
}

/// The volumes of cut and of fill of a table of sums.
fn volumes(table: &str) -> (f64, f64) {
    let mut lines = table.trim_start_matches('\u{feff}').lines();
    let titles: Vec<&str> = lines.next().unwrap().split(',').collect();
    let values: Vec<&str> = lines.next().unwrap().split(',').collect();
    let value = |name: &str| {
        let column = titles.iter().position(|title| *title == name);
        values[column.unwrap_or_else(|| panic!("{titles:?}"))]
            .parse()
            .unwrap()
    };
    (value("cut"), value("fill"))
}

#[test]
fn surveys_with_other_heights_are_compared_once_a_copy_counts_from_the_same() {
    let folder = tempfile::tempdir().unwrap();
    let (may, june) = mixed_surveys(folder.path());
    let mut window = open(&[&may, &june]);
    from_menu(&mut window, "Jobs", "Compare two surveys");
    click(&mut window, "Later june");
    wait(&mut window, "the shift", is_quiet);
    assert_eq!(open_step(&window), 2);
    window.get_by_label_contains(NOT_THE_SAME);
    click(&mut window, "Leave them as they are");
    wait(&mut window, "the shift", is_quiet);
    assert_eq!(open_step(&window), 4);
    window.get_by_label("may, with other heights than the later one");

    click(&mut window, "Step 2: The earlier survey");
    wait(&mut window, "the copy", is_quiet);
    let result = folder.path().join("same.tif");
    write(
        &mut window,
        "Convert the heights",
        "june-heights.tif",
        &result,
    );
    wait(&mut window, "the shift", is_quiet);
    // The copy is the later one now.
    assert_eq!(open_step(&window), 4);
    window.get_by_label("same");
    assert!(window.query_by_label_contains(NOT_THE_SAME).is_none());
    write_in(&mut window, "Ignore changes smaller than:", "0.1");
    click(&mut window, "Measure");
    wait(&mut window, "the change", is_quiet);
    let (cut, fill) = volumes(&save_sums(&mut window, &folder.path().join("job.csv")));
    // A pit of 20 x 20 m and 1 m deep, and a heap of 40 x 40 m and 2 m high.
    assert!(
        (cut - 400.0).abs() < 5.0 && (fill - 3200.0).abs() < 20.0,
        "{cut} {fill}"
    );
}

#[test]
fn cut_and_fill_offers_the_copy_and_takes_it_as_the_later_survey() {
    let folder = tempfile::tempdir().unwrap();
    let (may, june) = mixed_surveys(folder.path());
    let mut window = open(&[&may, &june]);
    // The list of layers tells the two apart.
    window.get_by_label_contains("+ EGM2008 height");
    window.get_by_label_contains(", heights above the ellipsoid");
    use_tool(&mut window, "june", "Cut and fill");
    wait(&mut window, "the tool", is_quiet);
    window.get_by_label_contains(NOT_THE_SAME);
    let result = folder.path().join("same.tif");
    write(
        &mut window,
        "Convert the heights",
        "june-heights.tif",
        &result,
    );
    assert!(window.query_by_label_contains(NOT_THE_SAME).is_none());
    let picked = app(&mut window).analysing.heights.layer;
    let layer = app(&mut window).map.layers()[0].id();
    assert_eq!(
        (picked, layers(&mut window)[0].as_str()),
        (Some(layer), "same")
    );

    // As they are, on demand: then the areas of change can be numbered.
    choose(&mut window, "After:", "june");
    window.get_by_label_contains(NOT_THE_SAME);
    click(&mut window, "Leave them as they are");
    window.run_steps(2);
    assert!(window.query_by_label_contains(NOT_THE_SAME).is_none());
}

#[test]
fn a_check_that_is_off_by_the_height_of_the_sea_leads_to_the_tool() {
    let (folder, path) = hills();
    let points = folder.path().join("survey.geojson");
    let sea = geotiffy_core::geoid_height(3.0, 45.0).unwrap();
    let below = [
        ("P1", 10, 10, sea),
        ("P2", 100, 50, sea),
        ("P3", 50, 80, sea + 0.1),
    ];
    write_checkpoints(&points, &below);
    let mut window = open(&[&path, &points]);
    use_tool(&mut window, "map", "Check against points");
    wait(&mut window, "the check", is_quiet);
    window.get_by_label_contains("The tool \"Convert heights\"");
}
