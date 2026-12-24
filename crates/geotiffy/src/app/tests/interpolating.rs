//! The tool "Interpolate" of the panel "Analyse": a raster of the values between the points of a layer, which becomes a layer.

use super::*;

/// The height of the plane that the points of `write_points` lie on, from 500 000 and 4 982 000.
fn plane(x: f64, y: f64) -> f64 {
    100.0 + 0.01 * x + 0.02 * y
}

/// GeoJSON of points at their heights from 500 000 and 4 982 000, each with a depth, in this order.
fn write_points(path: &Path, points: &[(f64, f64, f64)]) {
    let features: Vec<String> = (points.iter())
        .map(|&(x, y, depth)| {
            format!(
                r#"{{"type": "Feature", "properties": {{"depth": {depth}}}, "geometry": {{"type": "Point", "coordinates": [{}, {}, {}]}}}}"#,
                500_000.0 + x,
                4_982_000.0 + y,
                plane(x, y)
            )
        })
        .collect();
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [{}]}}"#,
        features.join(", ")
    );
    fs::write(path, text).unwrap();
}

/// The corners of a square kilometre and its middle, each 0.5 deep and the middle 4.5.
const SURVEY: [(f64, f64, f64); 5] = [
    (0.0, 0.0, 0.5),
    (1000.0, 0.0, 0.5),
    (1000.0, 1000.0, 0.5),
    (0.0, 1000.0, 0.5),
    (500.0, 500.0, 4.5),
];

fn open_survey() -> (TempDir, Window) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("survey.geojson");
    write_points(&path, &SURVEY);
    let mut window = open(&[&path]);
    analyse(&mut window, "survey");
    choose(&mut window, "Tool:", "Interpolate");
    wait(&mut window, "what will be made", is_quiet);
    (folder, window)
}

fn field_text(window: &Window, label: &str) -> Option<String> {
    let field = window.get_by_role_and_label(egui::Role::TextInput, label);
    field.accesskit_node().value().map(|it| it.to_string())
}

fn empty(window: &mut Window, label: &str) {
    (window.get_by_role_and_label(egui::Role::TextInput, label)).focus();
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.key_press(Key::Backspace);
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(window, "what will be made", is_quiet);
}

#[test]
fn points_on_triangles_become_a_raster_layer_with_the_heights_of_their_plane() {
    let (folder, mut window) = open_survey();
    // Without rasters, the panel offers the tools for features only.
    let tools = window.get_by_role_and_label(egui::Role::ComboBox, "Tool:");
    assert_eq!(
        tools.accesskit_node().value().as_deref(),
        Some("Interpolate")
    );
    // About a thousand pixels across the longer side, of a size easy to read.
    assert_eq!(field_text(&window, "Pixel size:").as_deref(), Some("1"));
    window.get_by_label("1000 x 1000 pixels of 1, 1 band. 4.0 MB before compression.");

    write_in(&mut window, "Pixel size:", "10");
    window.get_by_label("100 x 100 pixels of 10, 1 band. 40.0 KB before compression.");
    let result = folder.path().join("surface.tif");
    make(&mut window, Maker::Analysis, &result);
    let told = format!(
        "Wrote {}: 100 x 100 pixels made from 5 points.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    assert_eq!(layers(&mut window), ["surface", "survey"]);

    let info = info(&result);
    assert_eq!((info.width, info.height, info.bands.len()), (100, 100, 1));
    assert_eq!(info.bands[0].name.as_deref(), Some("height"));
    let values = stored(&result);
    for (at, value) in values.iter().enumerate() {
        let (column, row) = ((at % 100) as f64, (at / 100) as f64);
        let (x, y) = (5.0 + 10.0 * column, 1000.0 - 5.0 - 10.0 * row);
        assert!((value - plane(x, y)).abs() < 1e-3, "{x}, {y}: {value}");
    }
}

#[test]
fn the_selected_points_by_distance_give_the_values_of_a_column_on_the_pixels_of_a_raster() {
    let (folder, mut window) = open_survey();
    // The pixels of a raster of 9 x 10 pixels of 100, from 500 025 and 4 983 000 down, none of them as far from the two
    // points below.
    let hills = folder.path().join("hills.tif");
    test_files::write_bytes(
        &hills,
        (9, 10, 1),
        (500_025.0, 4_983_000.0),
        100.0,
        |_, _, _| 1,
    );
    app(&mut window).waiting.push_back(hills);
    wait(&mut window, "the raster", is_quiet);
    choose(&mut window, "Grid:", "That of hills");

    choose(&mut window, "Values:", "The column depth");
    choose(&mut window, "By:", "Distance");
    write_in(&mut window, "Power:", "-1");
    window.get_by_label("The power has to be a number of 0 or more.");
    assert!(!is_enabled(&window, "Write to a file"));
    write_in(&mut window, "Power:", "2");
    write_in(&mut window, "Points:", "1");
    write_in(&mut window, "Within:", "nowhere");
    window.get_by_label("The distance has to be a number more than 0.");
    empty(&mut window, "Within:");

    // The corner at 0, 0 and the middle.
    let layer = (app(&mut window).map.layers().iter())
        .find(|layer| layer.name == "survey")
        .map(|layer| layer.id())
        .unwrap();
    let shown = app(&mut window).vectors.get_mut(&layer).unwrap();
    shown.selected.set([0, 4], SURVEY.len());
    window.run_steps(2);
    click(&mut window, "Only the 2 selected features");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("9 x 10 pixels of 100, 1 band. 0.4 KB before compression.");

    let result = folder.path().join("depths.tif");
    make(&mut window, Maker::Analysis, &result);
    assert_eq!(info(&result).bands[0].name.as_deref(), Some("depth"));
    let values = stored(&result);
    for (at, value) in values.iter().enumerate() {
        let (column, row) = ((at % 9) as f64, (at / 9) as f64);
        let (x, y) = (75.0 + 100.0 * column, 950.0 - 100.0 * row);
        // Each takes the depth of the nearer of the two.
        let to_middle = (x - 500.0).hypot(y - 500.0);
        let depth = if x.hypot(y) < to_middle { 0.5 } else { 4.5 };
        assert_eq!(*value, depth, "{x}, {y}");
    }
    assert!(values.contains(&0.5) && values.contains(&4.5));
}
