//! Live layers: worked out from other layers while the map is drawn, and again when those change.

use geotiffy_core::Project;

use super::editing::{edit, held};
use super::*;

/// Chooses a live layer as the result of the tool in the panel, and adds it to the map.
fn add_live(window: &mut Window) {
    choose(window, "Result:", "A layer on the map");
    click(window, "Add to the map");
    wait(window, "the live layer", is_quiet);
}

/// The values of the first band of a layer of the map, as the map and the tools read them.
fn values_of(window: &mut Window, place: usize) -> Vec<f64> {
    let app = app(window);
    let layer = app.map.layers()[place].id();
    let (_in_use, raster) = app.shown[&layer].file.open().unwrap();
    let (width, height) = (raster.info().width, raster.info().height);
    let whole = geotiffy_core::Window {
        x: 0,
        y: 0,
        width,
        height,
    };
    raster.read(1, whole, width, height).unwrap()
}

/// Opens the panel "Analyse" for a layer, also when it is open already.
fn look_into(window: &mut Window, layer: &str) {
    open_panel(window, layer, "Analyse");
    wait(window, "the panel", is_quiet);
}

fn same(one: &[f64], other: &[f64]) -> bool {
    one.len() == other.len()
        && (one.iter().zip(other)).all(|(one, other)| {
            (one.is_nan() && other.is_nan()) || (one - other).abs() <= 1e-4 * one.abs().max(1.0)
        })
}

fn hills() -> (TempDir, PathBuf) {
    let corner = (500_000.0, 4_983_000.0);
    file(|path| test_files::write_hills(path, 32631, corner, (10.0, -10.0)))
}

/// Gives the pixel in the middle of the map a value, in the panel "Edit".
fn change_middle(window: &mut Window, value: &str) -> (usize, usize) {
    let (x, y) = click_map(window, 0.0, 0.0);
    wait(window, "the values", is_quiet);
    write_in(window, "Value:", value);
    click(window, "Change the pixels");
    wait(window, "the edit", is_quiet);
    let column = (x - 500_000.0) / 10.0;
    (column as usize, ((4_983_000.0 - y) / 10.0) as usize)
}

#[test]
fn a_formula_becomes_a_live_layer_that_its_file_agrees_with() {
    // 20 above with a hole in the fourth column, 10 below.
    let (folder, mut window) = open_two_for_export();
    look_into(&mut window, "above");
    choose(&mut window, "Tool:", "Calculate");
    choose(&mut window, "Result:", "A layer on the map");
    window.get_by_label_contains("Type a formula, such as");
    assert!(!is_enabled(&window, "Add to the map"));
    let formula = "\"above@1\" * 2 - \"below@1\"";
    let field = window.get_by_role(egui::Role::MultilineTextInput);
    field.focus();
    window.step();
    (window.get_by_role(egui::Role::MultilineTextInput)).type_text(formula);
    window.run_steps(2);
    window.get_by_label_contains("Worked out while the map is drawn, on the pixels of above");
    click(&mut window, "Add to the map");
    wait(&mut window, "the live layer", is_quiet);
    assert_eq!(layers(&mut window), [formula, "above", "below"]);
    window.get_by_label("Worked out from above, below");
    let live = values_of(&mut window, 0);
    assert_eq!((live.len(), live[2], live[4]), (600, 30.0, 30.0));
    assert!(live[3].is_nan(), "where above has no data");

    // "Make a file" writes what the map shows, and so does "Write to a file".
    open_panel(&mut window, formula, "Make a file");
    wait(&mut window, "what will be made", is_quiet);
    let made = folder.path().join("made.tif");
    export(&mut window, &made);
    assert!(same(&stored(&made), &live));
    look_into(&mut window, "above");
    choose(&mut window, "Result:", "A file");
    let written = folder.path().join("written.tif");
    make(&mut window, Maker::Analysis, &written);
    assert!(same(&stored(&written), &live));
}

#[test]
fn a_live_formula_reads_the_layers_that_its_letters_name() {
    // A is above, 20 with a hole in the fourth column, and B below, 10.
    let (_folder, mut window) = open_two_for_export();
    look_into(&mut window, "above");
    choose(&mut window, "Tool:", "Calculate");
    choose(&mut window, "Result:", "A layer on the map");
    (window.get_by_role(egui::Role::MultilineTextInput)).focus();
    window.step();
    (window.get_by_role(egui::Role::MultilineTextInput)).type_text("B - A * 3");
    window.run_steps(2);
    click(&mut window, "Add to the map");
    wait(&mut window, "the live layer", is_quiet);
    assert_eq!(layers(&mut window), ["B - A * 3", "above", "below"]);
    let live = values_of(&mut window, 0);
    assert_eq!((live[2], live[4]), (-50.0, -50.0));
    assert!(live[3].is_nan(), "where above has no data");
}

#[test]
fn live_terrain_follows_the_edits_of_its_layer_also_through_another_live_layer() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    look_into(&mut window, "map");
    choose(&mut window, "Tool:", "Terrain");
    add_live(&mut window);
    assert_eq!(layers(&mut window), ["Slope of map", "map"]);
    window.get_by_label("Worked out from map");
    // As the file that "Terrain" writes.
    choose(&mut window, "Result:", "A file");
    let written = folder.path().join("slope.tif");
    make(&mut window, Maker::Analysis, &written);
    assert_eq!(layers(&mut window), ["slope", "Slope of map", "map"]);
    let slopes = values_of(&mut window, 1);
    assert!(same(&stored(&written), &slopes));

    // A formula over the live layer is live too.
    look_into(&mut window, "Slope of map");
    choose(&mut window, "Tool:", "Calculate");
    choose(&mut window, "Result:", "A layer on the map");
    click(&mut window, "Use the values of Slope of map");
    click(&mut window, "Add to the map");
    wait(&mut window, "the live layer", is_quiet);
    assert_eq!(layers(&mut window)[0], "\"Slope of map@1\"");
    assert!(same(&values_of(&mut window, 0), &slopes));

    // An edit of the heights, its undo and its redo reach both.
    edit(&mut window, "map");
    let (x, y) = change_middle(&mut window, "5000");
    let width = info(&path).width;
    let beside = y * width + x + 1;
    let steep = values_of(&mut window, 2)[beside];
    assert!(
        steep > 80.0 && slopes[beside] < 45.0,
        "{steep}, {}",
        slopes[beside]
    );
    assert_eq!(values_of(&mut window, 0)[beside], steep);
    click(&mut window, "Undo");
    wait(&mut window, "the edit", is_quiet);
    assert!(same(&values_of(&mut window, 2), &slopes));
    assert!(same(&values_of(&mut window, 0), &slopes));
    click(&mut window, "Redo");
    wait(&mut window, "the edit", is_quiet);
    assert_eq!(values_of(&mut window, 0)[beside], steep);

    // Saved, the file is replaced, which nothing that reads it keeps from being done.
    click(&mut window, "Save");
    wait(&mut window, "the file", is_quiet);
    assert_eq!(held(&path, (x, y)), 5000.0);
    assert_eq!(values_of(&mut window, 2)[beside], steep);
    assert_eq!(values_of(&mut window, 0)[beside], steep);
}

/// Over a distance, a curvature is written to a file and drawn as a live layer alike, and differs from one of the eight
/// around each pixel.
#[test]
fn a_terrain_over_a_distance_is_the_same_in_its_file_and_as_a_live_layer() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    look_into(&mut window, "map");
    choose(&mut window, "Tool:", "Terrain");
    choose(&mut window, "Find:", "Ruggedness");
    assert_eq!(window.query_all_by_label("Over a distance of:").count(), 0);
    choose(&mut window, "Find:", "Mean curvature");
    let near = folder.path().join("near.tif");
    choose(&mut window, "Result:", "A file");
    make(&mut window, Maker::Analysis, &near);
    write_in(&mut window, "Over a distance of:", "-3");
    window.get_by_label("The distance has to be a number above 0.");
    write_in(&mut window, "Over a distance of:", "40");
    wait(&mut window, "what will be made", is_quiet);
    let far = folder.path().join("far.tif");
    make(&mut window, Maker::Analysis, &far);
    add_live(&mut window);
    assert_eq!(layers(&mut window)[0], "Mean curvature of map");
    let (near, far, live) = (stored(&near), stored(&far), values_of(&mut window, 0));
    let alike = |one: f64, other: f64| {
        (one.is_nan() && other.is_nan()) || (one - other).abs() <= 1e-5 * one.abs().max(1e-6)
    };
    assert!(
        far.iter()
            .zip(&live)
            .all(|(&one, &other)| alike(one, other))
    );
    assert!(
        !far.iter()
            .zip(&near)
            .all(|(&one, &other)| alike(one, other))
    );
}

/// The median of the pixels around each one is written to a file and drawn as a live layer alike.
#[test]
fn a_statistic_around_each_pixel_is_the_same_in_its_file_and_as_a_live_layer() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    look_into(&mut window, "map");
    choose(&mut window, "Tool:", "Around each pixel");
    choose(&mut window, "Find:", "Median");
    choose(&mut window, "Result:", "A file");
    window.get_by_label("Type how far around each pixel counts.");
    write_in(&mut window, "Within:", "0");
    window.get_by_label("The distance has to be a number above 0.");
    write_in(&mut window, "Within:", "5");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("the distance is less than the side of a pixel, 10 m");
    write_in(&mut window, "Within:", "25");
    wait(&mut window, "what will be made", is_quiet);
    let written = folder.path().join("median.tif");
    make(&mut window, Maker::Analysis, &written);
    add_live(&mut window);
    assert_eq!(layers(&mut window)[0], "Median of map");
    let (written, live) = (stored(&written), values_of(&mut window, 0));
    assert!(same(&written, &live));
    assert!(
        !same(&written, &values_of(&mut window, 2)),
        "the median differs from the heights"
    );
}

#[test]
fn a_live_layer_whose_source_is_removed_is_not_shown_and_says_why() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    look_into(&mut window, "map");
    choose(&mut window, "Tool:", "Terrain");
    choose(&mut window, "Find:", "Aspect");
    add_live(&mut window);
    look_into(&mut window, "Aspect of map");
    choose(&mut window, "Tool:", "Terrain");
    add_live(&mut window);
    assert_eq!(
        layers(&mut window),
        ["Aspect of Aspect of map", "Aspect of map", "map"]
    );
    click(&mut window, "More for map");
    click(&mut window, "Remove from the map");
    wait(&mut window, "the layers", is_quiet);
    window.get_by_label("Not shown: map, which it is worked out from, is not on the map");
    // Which leaves the one that reads it without a source too.
    window.get_by_label("Not shown: Aspect of map, which it is worked out from, is not on the map");
}

#[test]
fn a_live_layer_has_no_file_to_edit_or_to_keep_its_style_beside() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    look_into(&mut window, "map");
    choose(&mut window, "Tool:", "Terrain");
    choose(&mut window, "Find:", "Hillshade");
    add_live(&mut window);
    assert_eq!(layers(&mut window)[0], "Hillshade of map");
    edit(&mut window, "Hillshade of map");
    window.get_by_label_contains("It is worked out from other layers and has no file of its own.");
    open_panel(&mut window, "Hillshade of map", "Style");
    assert!(!is_enabled(&window, "Save"));
    assert!(is_enabled(&window, "Save as"));
    // Nothing is written beside the file of its source either.
    assert_eq!(names(&folder), ["map.tif"]);
}

/// As for the file itself: Windows refuses to replace a file that is open.
#[test]
fn a_source_is_saved_only_when_nothing_reads_a_live_layer_of_it() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    look_into(&mut window, "map");
    choose(&mut window, "Tool:", "Terrain");
    add_live(&mut window);
    edit(&mut window, "map");
    let pixel = change_middle(&mut window, "5000");
    let live = app(&mut window).map.layers()[0].id();
    let reading = app(&mut window).shown[&live].file.open().unwrap();
    click(&mut window, "Save");
    let text = "Waiting until nothing else reads the file, such as an export";
    let deadline = Instant::now() + Duration::from_secs(20);
    while window.query_by_label(text).is_none() {
        assert!(Instant::now() < deadline);
        window.step();
        thread::sleep(Duration::from_millis(5));
    }
    assert_ne!(held(&path, pixel), 5000.0);
    drop(reading);
    wait(&mut window, "the file", is_quiet);
    assert_eq!(held(&path, pixel), 5000.0);
}

/// A slope of the hills, and a formula over it at the bottom, so that each lies below what it reads. The map is saved as a
/// project.
fn save_two_lives(window: &mut Window, folder: &TempDir) -> PathBuf {
    look_into(window, "map");
    choose(window, "Tool:", "Terrain");
    add_live(window);
    look_into(window, "Slope of map");
    choose(window, "Tool:", "Calculate");
    choose(window, "Result:", "A layer on the map");
    click(window, "Use the values of Slope of map");
    click(window, "Add to the map");
    wait(window, "the live layer", is_quiet);
    let formula = app(window).map.layers()[0].id();
    app(window).map.move_to(formula, 2);
    assert_eq!(
        layers(window),
        ["Slope of map", "map", "\"Slope of map@1\""]
    );
    let file = folder.path().join("lives.geotiffy");
    let (context, chosen) = (window.ctx.clone(), file.clone());
    app(window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(window, "the project", is_quiet);
    file
}

#[test]
fn live_layers_are_kept_in_a_project_and_worked_out_again_when_it_opens() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = save_two_lives(&mut window, &folder);
    let saved = Project::load(&file).unwrap();
    let sources = |place: usize| match &saved.layers[place].content {
        geotiffy_core::LayerContent::Live { sources, .. } => sources.clone(),
        content => panic!("{content:?}"),
    };
    assert_eq!(sources(0), [("map".to_owned(), 1)]);
    assert_eq!(sources(2), [("Slope of map".to_owned(), 0)]);
    let (slopes, copied) = (values_of(&mut window, 0), values_of(&mut window, 2));

    // While it opens, what is still to come belongs to the map in its place.
    let mut window = super::window();
    app(&mut window).waiting.push_back(file.clone());
    let deadline = Instant::now() + Duration::from_secs(20);
    while !is_quiet(app(&mut window)) {
        assert!(
            !app(&mut window).project_has_changes(),
            "{:?}",
            layers(&mut window)
        );
        assert!(Instant::now() < deadline);
        window.step();
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        layers(&mut window),
        ["Slope of map", "map", "\"Slope of map@1\""]
    );
    assert!(same(&values_of(&mut window, 0), &slopes));
    assert!(same(&values_of(&mut window, 2), &copied));
    window.get_by_label("Worked out from map");
    assert!(!app(&mut window).project_has_changes());
    assert_eq!(app(&mut window).current_project().layers.len(), 3);

    // They follow edits as those made in the window do.
    edit(&mut window, "map");
    change_middle(&mut window, "5000");
    assert!(!same(&values_of(&mut window, 2), &copied));
}

#[test]
fn a_live_layer_of_a_project_whose_source_is_missing_keeps_its_place_until_the_file_is_found() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = save_two_lives(&mut window, &folder);
    let slopes = values_of(&mut window, 0);
    drop(window);
    let moved = folder.path().join("moved.tif");
    fs::rename(&path, &moved).unwrap();

    let mut window = super::window();
    app(&mut window).waiting.push_back(file.clone());
    wait(&mut window, "the project", is_quiet);
    assert_eq!(
        layers(&mut window),
        ["Slope of map", "map", "\"Slope of map@1\""]
    );
    window.get_by_label("Not shown: map, which it is worked out from, cannot be shown");
    window.get_by_label("Not shown: Slope of map, which it is worked out from, cannot be shown");
    assert_eq!(window.query_all_by_label("Find the file").count(), 1);
    // Saved again, the project is as it was.
    assert!(!app(&mut window).project_has_changes());
    let saved = Project::load(&file).unwrap();
    assert_eq!(app(&mut window).current_project().layers, saved.layers);

    let missing = app(&mut window).map.layers()[1].id();
    let context = window.ctx.clone();
    app(&mut window).find_file_with(missing, &context, move || Ok(Some(moved)));
    wait(&mut window, "the file", is_quiet);
    assert_eq!(
        layers(&mut window),
        ["Slope of map", "map", "\"Slope of map@1\""]
    );
    assert!(same(&values_of(&mut window, 0), &slopes));
    assert!(same(&values_of(&mut window, 2), &slopes));
    window.get_by_label("Worked out from Slope of map");
}

#[test]
fn a_live_layer_still_being_worked_out_does_not_come_into_the_next_project() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    look_into(&mut window, "map");
    choose(&mut window, "Tool:", "Terrain");
    choose(&mut window, "Result:", "A layer on the map");
    let context = window.ctx.clone();
    click(&mut window, "Add to the map");
    app(&mut window).new_map(&context);
    wait(&mut window, "the empty map", is_quiet);
    window.run_steps(20);
    assert_eq!(layers(&mut window), [""; 0]);
}
