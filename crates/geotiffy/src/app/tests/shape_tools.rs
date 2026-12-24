//! The shape tools of the panel "Analyse": shapes made from the features of a layer, saved as a new layer, and the check of
//! their shapes.

use super::*;
use crate::app::shaping::Recipe;
use geotiffy_core::{Buffering, Corners, Ends, Grouping, Hull};

/// Two fields and a well, with the panel "Analyse" on them. In the order of the file: north, east, well.
fn open_fields_to_analyse() -> (TempDir, Window, LayerId) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("fields.geojson");
    write_fields(&path, &[("north", 0.0, 0.0, 5.0), ("east", 10.0, 0.0, 5.0)]);
    let mut window = open(&[&path]);
    analyse(&mut window, "fields");
    let layer = app(&mut window).map.layers()[0].id();
    (folder, window, layer)
}

/// What the button "Make a new file" would make, made without a dialog into `result`.
fn make_shapes(window: &mut Window, result: &Path) {
    window.get_by_label("Make a new file");
    let offered = app(window).analysing.shaping.offered.clone();
    let (layer, recipe, only_selected) = offered.expect("nothing to make");
    let context = window.ctx.clone();
    let chosen = result.to_owned();
    app(window).make_shapes(layer, recipe, only_selected, &context, move || {
        Ok(Some(chosen))
    });
    wait(window, "the new layer", is_quiet);
}

fn offered(window: &mut Window) -> Option<(LayerId, Recipe, bool)> {
    window.run_steps(2);
    app(window).analysing.shaping.offered.clone()
}

fn select(window: &mut Window, layer: LayerId, rows: &[usize]) {
    let shown = app(window).vectors.get_mut(&layer).unwrap();
    let count = shown.features.len();
    shown.selected.set(rows.iter().copied(), count);
    window.run_steps(2);
}

#[test]
fn a_buffer_of_the_selected_feature_becomes_a_new_layer_and_says_what_it_made() {
    let (folder, mut window, layer) = open_fields_to_analyse();
    // A map of features alone offers only the shape tools.
    assert!(!app(&mut window).panels[CHART].is_open);
    window.get_by_role_and_label(egui::Role::ComboBox, "Make:");
    assert!(window.query_by_label("Make a new file").is_none());
    window.get_by_label("The distance is needed.");

    write_in(&mut window, "Distance:", "5");
    select(&mut window, layer, &[1]);
    click(&mut window, "Only the selected feature");
    let buffer = Buffering {
        distance: 5.0,
        ends: Ends::Round,
        corners: Corners::Round,
        dissolve: false,
    };
    assert_eq!(
        offered(&mut window),
        Some((layer, Recipe::Buffer(buffer), true))
    );

    let result = folder.path().join("east-buffer.gpkg");
    make_shapes(&mut window, &result);
    assert_eq!(layers(&mut window).len(), 2);
    let app_now = app(&mut window);
    let made = (app_now.vectors.values()).find(|shown| shown.features.info().path == result);
    let info = made.unwrap().features.info();
    assert_eq!((info.features, info.polygons), (1, 1));
    // The east field, from 500 100 to 500 150 and from 4 982 950 to 4 983 000, 5 m wider on each side.
    let area = info.extent.unwrap();
    let edges = [area.west, area.south, area.east, area.north].map(|it| (it * 1e6).round() / 1e6);
    assert_eq!(edges, [500_095.0, 4_982_945.0, 500_155.0, 4_983_005.0]);
    let told = format!("Made 1 feature from 1, saved in {}.", result.display());
    assert_eq!(app_now.messages, [told]);

    // Shrunk by 20 m, the fields of 50 m stay, and the well is left out.
    app(&mut window).messages.clear();
    click(&mut window, "Only the selected feature");
    write_in(&mut window, "Distance:", "-20");
    let result = folder.path().join("smaller.gpkg");
    make_shapes(&mut window, &result);
    let told = format!(
        "Made 2 features from 3, saved in {}. 1 gave no shape, and is left out.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
}

#[test]
fn the_options_of_the_panel_make_the_recipe_of_each_tool() {
    let (_folder, mut window, layer) = open_fields_to_analyse();
    choose(&mut window, "Make:", "Hull");
    let hull = |hull, grouping| Some((layer, Recipe::Hull(hull, grouping), false));
    assert_eq!(offered(&mut window), hull(Hull::Convex, Grouping::All));
    click(&mut window, "Around each feature");
    assert_eq!(offered(&mut window), hull(Hull::Convex, Grouping::Each));
    click(&mut window, "Around each feature");
    click(&mut window, "field");
    let by_field = Grouping::By(vec![0]);
    assert_eq!(offered(&mut window), hull(Hull::Convex, by_field.clone()));
    click(&mut window, "Concave, closer to the features");
    assert_eq!(offered(&mut window), hull(Hull::Concave(2.0), by_field));

    // The columns chosen for hulls group features to dissolve too.
    choose(&mut window, "Make:", "Dissolve");
    let dissolve = Some((layer, Recipe::Dissolve(vec![0]), false));
    assert_eq!(offered(&mut window), dissolve);

    choose(&mut window, "Make:", "Centroids");
    click(&mut window, "Inside each shape");
    let points = Recipe::Centroids { inside: true };
    assert_eq!(offered(&mut window), Some((layer, points, false)));

    choose(&mut window, "Make:", "Simplify");
    write_in(&mut window, "Tolerance:", "a metre");
    assert_eq!(offered(&mut window), None);
    window.get_by_label("The tolerance has to be a number.");
    write_in(&mut window, "Tolerance:", "0");
    window.get_by_label("The tolerance has to be more than 0.");
    write_in(&mut window, "Tolerance:", "0.5");
    let simplify = Some((layer, Recipe::Simplify(0.5), false));
    assert_eq!(offered(&mut window), simplify);

    // With nothing selected, all the features are used.
    choose(&mut window, "Make:", "Polygons to lines");
    let selected = window.get_by_label("Only the selected features");
    assert!(selected.accesskit_node().is_disabled());
    assert_eq!(offered(&mut window), Some((layer, Recipe::Outlines, false)));
}

/// GeoJSON of a square and a polygon whose outline crosses itself, in this order.
fn write_crossing(path: &Path) {
    let ring = |corners: &[(f64, f64)]| {
        let corners: Vec<String> = (corners.iter())
            .map(|(x, y)| format!("[{}, {}]", 500_000.0 + x, 4_983_000.0 + y))
            .collect();
        format!(
            r#"{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Polygon", "coordinates": [[{}]]}}}}"#,
            corners.join(", ")
        )
    };
    let square = ring(&[
        (0.0, 0.0),
        (50.0, 0.0),
        (50.0, 50.0),
        (0.0, 50.0),
        (0.0, 0.0),
    ]);
    let crossing = [
        (100.0, 0.0),
        (150.0, 50.0),
        (150.0, 0.0),
        (100.0, 50.0),
        (100.0, 0.0),
    ];
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [{square}, {}]}}"#,
        ring(&crossing)
    );
    fs::write(path, text).unwrap();
}

#[test]
fn the_check_lists_the_features_with_problems_and_a_click_shows_one() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("crossing.geojson");
    write_crossing(&path);
    let mut window = open(&[&path]);
    analyse(&mut window, "crossing");
    choose(&mut window, "Make:", "Check shapes");
    let layer = app(&mut window).map.layers()[0].id();
    select(&mut window, layer, &[0]);
    click(&mut window, "Only the selected feature");
    click(&mut window, "Check");
    wait(&mut window, "the check", is_quiet);
    window.get_by_label("No problems found.");
    click(&mut window, "Only the selected feature");
    click(&mut window, "Check");
    wait(&mut window, "the check", is_quiet);
    window.get_by_label("1 feature has a problem. A click selects the feature and shows it.");
    click(
        &mut window,
        "Feature 1: polygon 1: the outline crosses itself",
    );

    let selected: Vec<usize> = app(&mut window).vectors[&layer]
        .selected
        .rows()
        .iter()
        .copied()
        .collect();
    assert_eq!(selected, [1]);
    let (x, y) = app(&mut window).view.unwrap().centre;
    assert!(
        (x - 500_125.0).abs() < 1.0 && (y - 4_983_025.0).abs() < 1.0,
        "{x} {y}"
    );

    // Fixed, the shapes have none.
    choose(&mut window, "Make:", "Fix shapes");
    let result = folder.path().join("fixed.gpkg");
    make_shapes(&mut window, &result);
    let app_now = app(&mut window);
    let told = format!("Made 2 features from 2, saved in {}.", result.display());
    assert_eq!(app_now.messages, [told]);
    let fixed = (app_now.vectors.values()).find(|shown| shown.features.info().path == result);
    let fixed = &fixed.unwrap().features;
    assert_eq!(fixed.info().polygons, 2);
    let problems = fixed.check_shapes(None, &mut |_| std::ops::ControlFlow::Continue(()));
    assert_eq!(problems.unwrap(), []);
}

#[test]
fn the_shape_tools_are_offered_for_layers_of_features_and_only_for_them() {
    let folder = tempfile::tempdir().unwrap();
    let raster = folder.path().join("map.tif");
    test_files::write(&raster, "ZSTD");
    let fields = folder.path().join("fields.geojson");
    write_fields(&fields, &[("north", 0.0, 0.0, 5.0)]);
    let mut window = open(&[&raster, &fields]);
    analyse(&mut window, "map");
    assert!(app(&mut window).panels[CHART].is_open);
    assert!(window.query_by_label("Make:").is_none());
    // The histogram of the raster closes for the features, which have no chart. The panel's title is "Analyse" too.
    click(&mut window, "More for fields");
    window
        .get_by_role_and_label(egui::Role::Button, "Analyse")
        .click();
    window.run_steps(4);
    window.get_by_role_and_label(egui::Role::ComboBox, "Make:");
    assert!(!app(&mut window).panels[CHART].is_open);
    click(&mut window, "More for map");
    window
        .get_by_role_and_label(egui::Role::Button, "Analyse")
        .click();
    window.run_steps(4);
    assert!(window.query_by_label("Make:").is_none());

    // Without rasters, the panel opens on the shape tools, and offers no other.
    let mut window = open(&[&fields]);
    app(&mut window).panels[ANALYSE].is_open = true;
    window.run_steps(4);
    window.get_by_role_and_label(egui::Role::ComboBox, "Make:");
    window
        .get_by_role_and_label(egui::Role::ComboBox, "Tool:")
        .click();
    window.run_steps(4);
    window.get_by_role_and_label(egui::Role::Button, "Shape tools");
    assert!(window.query_by_label("Histogram").is_none());
}

#[test]
fn the_points_of_a_table_are_worked_on_in_the_system_they_were_read_in() {
    let folder = tempfile::tempdir().unwrap();
    let hills = folder.path().join("hills.tif");
    test_files::write_hills(&hills, 32617, (500_000.0, 4_500_000.0), (2.0, -2.0));
    // Longitudes and latitudes on the hills, which the dialog takes them for.
    let table = folder.path().join("trees.csv");
    fs::write(&table, "Lat,Lon,tree\n40.6487,-80.998,oak\n").unwrap();
    let mut window = open(&[&hills]);
    app(&mut window).waiting.push_back(table);
    wait(&mut window, "the table", is_quiet);
    click(&mut window, "Add as a layer");
    wait(&mut window, "the layer", is_quiet);
    let layer = app(&mut window).map.layers()[0].id();
    assert_eq!(app(&mut window).vectors[&layer].features.info().crs, None);

    let context = window.ctx.clone();
    let result = folder.path().join("around.gpkg");
    let chosen = result.clone();
    let buffer = Buffering {
        distance: 10.0,
        ends: Ends::Round,
        corners: Corners::Round,
        dissolve: false,
    };
    app(&mut window).make_shapes(layer, Recipe::Buffer(buffer), false, &context, move || {
        Ok(Some(chosen))
    });
    wait(&mut window, "the new layer", is_quiet);
    let app_now = app(&mut window);
    let made = (app_now.vectors.values()).find(|shown| shown.features.info().path == result);
    let info = made.unwrap().features.info();
    assert_eq!(info.crs.as_ref().and_then(|crs| crs.epsg), Some(4326));
    // 10 m, not 10 degrees: 20 m across is about 0.00018 degrees of latitude.
    let area = info.extent.unwrap();
    let across = area.north - area.south;
    assert!((across - 20.0 / 111_030.0).abs() < 2e-6, "{across}");
}
