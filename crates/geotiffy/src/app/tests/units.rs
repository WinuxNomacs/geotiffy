//! Sizes that are typed and shown in the units of the United States, and what the engine is asked for then.

use super::analysing::{click_place, hills, looked, pool, use_tool};
use super::guide::choose_units;
use super::*;

fn is_near(one: f64, other: f64) -> bool {
    (one / other - 1.0).abs() < 1e-9
}

/// An open window that shows sizes in feet.
fn open_in_feet(files: &[&Path]) -> Window {
    let mut window = open(files);
    choose_units(&mut window, "United States");
    window
}

#[test]
fn lengths_on_the_ground_are_typed_in_feet_and_converted_when_the_units_change() {
    let (folder, path) = hills();
    let mut window = open_in_feet(&[&path]);
    use_tool(&mut window, "map", "What is not ground");
    let widest = |window: &mut Window| {
        let filter = app(window).analysing.computing.ground_filter().unwrap();
        2.0 * filter.window
    };
    let usual = widest(&mut window);
    write_in(&mut window, "Widest building or tree:", "100");
    assert!(is_near(widest(&mut window), 30.48));
    write_in(&mut window, "Higher than the ground by:", "3");
    let filter = app(&mut window)
        .analysing
        .computing
        .ground_filter()
        .unwrap();
    assert!(is_near(filter.threshold, 0.9144), "{filter:?}");
    choose_units(&mut window, "Metric");
    let field = window.get_by_role_and_label(egui::Role::TextInput, "Widest building or tree:");
    assert_eq!(field.accesskit_node().value().as_deref(), Some("30.48"));
    assert!(is_near(widest(&mut window), 30.48));
    window
        .get_by_role_and_label(egui::Role::TextInput, "Widest building or tree:")
        .focus();
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.key_press(Key::Delete);
    window.run_steps(2);
    assert_eq!(widest(&mut window), usual);

    // The median of all within 82.1 ft, which are 25.02 m, is that within 25.02 m.
    let mut made = Vec::new();
    for (units, within) in [("United States", "82.1"), ("Metric", "25.02408")] {
        choose_units(&mut window, units);
        choose(&mut window, "Tool:", "Around each pixel");
        choose(&mut window, "Result:", "A file");
        write_in(&mut window, "Within:", within);
        wait(&mut window, "what will be made", is_quiet);
        let result = folder.path().join(format!("{units}.tif"));
        make(&mut window, Maker::Analysis, &result);
        made.push(stored(&result));
        click(&mut window, "Layer map");
    }
    assert!(!made[0].is_empty() && made[0] == made[1]);
}

/// A square with sides of 2000 on the grid of `epsg`.
fn write_square(path: &Path, epsg: u32, west: f64, south: f64) {
    let (east, north) = (west + 2000.0, south + 2000.0);
    let text = format!(
        r#"{{"type": "FeatureCollection", "crs": {{"type": "name", "properties": {{"name": "urn:ogc:def:crs:EPSG::{epsg}"}}}}, "features": [{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Polygon", "coordinates": [[[{west}, {south}], [{east}, {south}], [{east}, {north}], [{west}, {north}], [{west}, {south}]]]}}}}]}}"#
    );
    fs::write(path, text).unwrap();
}

#[test]
fn distances_on_a_map_are_typed_in_feet_whatever_unit_its_grid_has() {
    // 100 ft in the unit of each grid: metres, and US survey feet.
    let grids = [
        (32631, 500_000.0, 4_983_000.0, 30.48),
        (2229, 6_500_000.0, 2_000_000.0, 30.48 * 3937.0 / 1200.0),
    ];
    for (epsg, west, south, wanted) in grids {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fields.geojson");
        write_square(&path, epsg, west, south);
        let mut window = open_in_feet(&[&path]);
        analyse(&mut window, "fields");
        write_in(&mut window, "Distance:", "100");
        window.run_steps(2);
        let distance = match &app(&mut window).analysing.shaping.offered {
            Some((_, super::super::shaping::Recipe::Buffer(buffer), _)) => buffer.distance,
            _ => panic!("no buffer is offered"),
        };
        assert!(is_near(distance, wanted), "{epsg}: {distance}");

        choose(&mut window, "Tool:", "Distance");
        write_in(&mut window, "Within:", "100");
        write_in(&mut window, "Pixel size:", "5");
        let result = folder.path().join("distance.tif");
        make(&mut window, Maker::Analysis, &result);
        let far = stored(&result).into_iter().filter(|it| it.is_finite());
        let far = far.fold(0.0, f64::max);
        assert!(far <= wanted && far > wanted - 8.0, "{epsg}: {far}");
    }
}

#[test]
fn an_eye_is_as_high_over_a_surface_in_feet_as_over_one_in_metres() {
    let (_folder, path) = file(|path| {
        test_files::write_hills(path, 2229, (6_500_000.0, 2_000_000.0), (10.0, -10.0));
    });
    let mut window = open_in_feet(&[&path]);
    use_tool(&mut window, "map", "Viewshed");
    let eye_height = |window: &mut Window| {
        click_map(window, 0.0, 0.0);
        wait(window, "the viewshed", is_quiet);
        looked(window).unwrap().viewshed.seeing.eye_height
    };
    // That of a person: 1.6 m, in US survey feet.
    assert!(is_near(eye_height(&mut window), 1.6 * 3937.0 / 1200.0));
    let field = window.get_by_role_and_label(egui::Role::SpinButton, "Eye height:");
    field.set_value_accesskit(100.0);
    window.run_steps(2);
    let typed = eye_height(&mut window);
    assert!(is_near(typed, 30.48 * 3937.0 / 1200.0), "{typed}");
}

#[test]
fn sections_and_streams_take_and_tell_units_of_the_united_states() {
    let (folder, path) = pool();
    let mut window = open_in_feet(&[&path]);
    use_tool(&mut window, "map", "Water flow");
    choose(&mut window, "Ask:", "Make files");
    choose(&mut window, "Make:", "Streams");
    write_in(&mut window, "Streams drain at least:", "0.1");
    let streams = folder.path().join("streams.gpkg");
    make(&mut window, Maker::Analysis, &streams);
    window.get_by_label_contains("of streams that drain at least 0.1 acres");

    let (_folder, path) = hills();
    let mut window = open_in_feet(&[&path]);
    analyse(&mut window, "map");
    choose(&mut window, "Tool:", "Sections across a line");
    let centre = app(&mut window).here.view.unwrap().centre;
    for east in [-300.0, 300.0] {
        click_place(&mut window, (centre.0 + east, centre.1));
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "the sections", is_quiet);
    // A tenth of the line, rounded down in feet.
    window.get_by_label_contains("sections 100 ft apart and 200 ft wide, along a line 19");
    type_number(&mut window, "Every:", "150");
    type_number(&mut window, "Width:", "80");
    wait(&mut window, "the sections", is_quiet);
    window.get_by_label_contains("sections 150 ft apart and 80 ft wide, along a line 19");
    let found = app(&mut window)
        .analysing
        .sectioning
        .found()
        .unwrap()
        .clone();
    let along: Vec<f64> = found.sections.list.iter().map(|it| it.along).collect();
    assert!((along[2] - along[1] - 45.72).abs() < 1e-6, "{along:?}");
}

#[test]
fn a_new_scale_bar_is_in_the_units_chosen() {
    let (_folder, path) = hills();
    let mut window = open_in_feet(&[&path]);
    from_menu(&mut window, "View", "Decorations");
    click(&mut window, "Scale bar");
    window.run_steps(2);
    let bar = super::decorations::decorations(&mut window).scale_bar;
    assert_eq!(bar.unwrap().units, geotiffy_core::Units::Imperial);
}
