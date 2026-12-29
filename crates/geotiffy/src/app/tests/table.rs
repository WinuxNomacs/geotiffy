//! The panel "Table", and selecting features in it and on the map.

use super::*;
use crate::app::table::{Combine, PickBy, Picking};

/// Four fields and a well, in the panel "Table". In the order of the file: south, north, east, South, well.
pub(super) fn open_fields() -> (TempDir, PathBuf, Window) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("fields.geojson");
    write_fields(
        &path,
        &[
            ("south", 0.0, 10.0, 5.0),
            ("north", 0.0, 0.0, 5.0),
            ("east", 10.0, 0.0, 5.0),
            ("South", 10.0, 10.0, 5.0),
        ],
    );
    let mut window = open(&[&path]);
    open_panel(&mut window, "fields", "Table");
    wait(&mut window, "the rows", is_quiet);
    // The map has become lower.
    click(&mut window, "Zoom to all");
    (folder, path, window)
}

fn rows(window: &mut Window) -> Vec<usize> {
    app(window).table.rows().unwrap().to_vec()
}

fn selected(window: &mut Window) -> Vec<usize> {
    let app = app(window);
    let layer = app.table.layer.unwrap();
    app.vectors[&layer]
        .selected
        .rows()
        .iter()
        .copied()
        .collect()
}

/// Clicks with Ctrl held, once the row is in sight.
fn ctrl_click(window: &mut Window, label: &str) {
    window.get_by_label(label).scroll_to_me();
    window.run_steps(4);
    window
        .get_by_label(label)
        .click_modifiers(Modifiers::COMMAND);
    window.run_steps(4);
}

/// Clicks on the map at a place of it.
fn click_at(window: &mut Window, place: (f64, f64)) {
    window.run_steps(30);
    let app_now = app(window);
    let at = app_now
        .here
        .view
        .unwrap()
        .to_window(app_now.here.canvas, place);
    window.hover_at(at);
    window.step();
    window.drag_at(at);
    window.step();
    window.drop_at(at);
    window.run_steps(2);
}

/// The middle of the square of `write_fields` at a column and a row, of a side of 5 pixels.
fn middle(column: f64, row: f64) -> (f64, f64) {
    (
        500_000.0 + (column + 2.5) * 10.0,
        4_983_000.0 - (row + 2.5) * 10.0,
    )
}

#[test]
fn the_table_sorts_the_features_by_a_column_and_sums_it_up() {
    let (_folder, _path, mut window) = open_fields();
    assert_eq!(rows(&mut window), [0, 1, 2, 3, 4]);
    click(&mut window, "Sort by field");
    wait(&mut window, "the sorted rows", is_quiet);
    // Whatever their case, and "South" before "south" when that is all that differs.
    assert_eq!(rows(&mut window), [2, 1, 3, 0, 4]);
    let summary = app(&mut window).table.summary().unwrap().clone();
    assert_eq!(
        (summary.filled, summary.empty, summary.different),
        (5, 0, 5)
    );
    click(&mut window, "Sort by field");
    wait(&mut window, "the sorted rows", is_quiet);
    assert_eq!(rows(&mut window), [4, 0, 3, 1, 2]);
}

#[test]
fn a_click_on_a_row_selects_it_and_ctrl_adds_or_takes_out() {
    let (_folder, _path, mut window) = open_fields();
    click(&mut window, "Feature 2");
    assert_eq!(selected(&mut window), [1]);
    click(&mut window, "Feature 4");
    assert_eq!(selected(&mut window), [3]);
    ctrl_click(&mut window, "Feature 1");
    assert_eq!(selected(&mut window), [0, 3]);
    ctrl_click(&mut window, "Feature 4");
    assert_eq!(selected(&mut window), [0]);
    click(&mut window, "Invert");
    assert_eq!(selected(&mut window), [1, 2, 3, 4]);
    click(&mut window, "Only the selected");
    wait(&mut window, "the selected rows", is_quiet);
    assert_eq!(rows(&mut window), [1, 2, 3, 4]);
    click(&mut window, "Clear");
    wait(&mut window, "the selected rows", is_quiet);
    assert_eq!(rows(&mut window), [0_usize; 0]);
}

#[test]
fn the_rows_are_seen_first_in_a_small_window_and_while_they_are_edited() {
    let (_folder, _, mut window) = open_fields();
    let shows_selecting = |window: &Window| window.query_by_label("Expression").is_some();
    let is_seen = |window: &mut Window, row: &str| {
        let place = window.get_by_label(row).rect();
        // The bar with the scale is below the panel.
        place.bottom() <= window.ctx.content_rect().bottom() - crate::app::status::HEIGHT
    };
    assert!(shows_selecting(&window) && is_seen(&mut window, "Feature 1"));
    click(&mut window, "Edit");
    assert!(!shows_selecting(&window) && is_seen(&mut window, "Feature 1"));
    click(&mut window, "Done");
    assert!(shows_selecting(&window));

    window.set_size(vec2(683.0, 384.0));
    window.run_steps(6);
    assert!(!shows_selecting(&window) && is_seen(&mut window, "Feature 1"));
    // They are a press away, and stay as they were chosen.
    click(&mut window, "Select features");
    assert!(shows_selecting(&window));
    window.set_size(vec2(1000.0, 733.0));
    window.run_steps(6);
    assert!(shows_selecting(&window));
}

#[test]
fn an_expression_selects_features_and_filters_the_rows() {
    let (_folder, _path, mut window) = open_fields();
    // Enter selects.
    write_in(&mut window, "Expression", "field ilike 'south'");
    assert_eq!(selected(&mut window), [0, 3]);
    app(&mut window).table.combine = Combine::Add;
    write_in(&mut window, "Expression", "field = 'well'");
    assert_eq!(selected(&mut window), [0, 3, 4]);
    app(&mut window).table.combine = Combine::Remove;
    write_in(&mut window, "Expression", "$area > 0");
    assert_eq!(selected(&mut window), [4]);

    app(&mut window).table.expression = "field in ('north', 'east')".into();
    click(&mut window, "Filter");
    wait(&mut window, "the filtered rows", is_quiet);
    assert_eq!(rows(&mut window), [1, 2]);
    click(&mut window, "Show all");
    wait(&mut window, "all the rows", is_quiet);
    assert_eq!(rows(&mut window), [0, 1, 2, 3, 4]);

    // A column that is not there is told, and nothing changes.
    write_in(&mut window, "Expression", "fields = 'north'");
    assert_eq!(selected(&mut window), [4]);
    let problem = app(&mut window).table.problem().unwrap().to_owned();
    assert!(
        problem.starts_with("There is no column \"fields\""),
        "{problem}"
    );
}

#[test]
fn features_are_selected_by_how_they_lie_against_those_of_another_layer() {
    let (folder, path, mut window) = open_fields();
    // A lake from 500 030 to 500 080 and from 4 982 940 to 4 983 000, over a part of the north field and around the well,
    // and a spring at the south-west corner of the north field.
    let lake = folder.path().join("lake.geojson");
    let lake_feature = r#"{"type": "Feature", "properties": {"name": "lake"}, "geometry": {"type": "Polygon", "coordinates": [[[500030, 4982940], [500080, 4982940], [500080, 4983000], [500030, 4983000], [500030, 4982940]]]}}"#;
    let spring = r#"{"type": "Feature", "properties": {"name": "spring"}, "geometry": {"type": "Point", "coordinates": [500000, 4982950]}}"#;
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [{lake_feature}, {spring}]}}"#
    );
    fs::write(&lake, text).unwrap();
    app(&mut window).waiting.push_back(lake);
    wait(&mut window, "the lake", is_quiet);
    let layer_named = |window: &mut Window, name: &str| {
        let layers = app(window).map.layers().iter();
        layers
            .clone()
            .find(|layer| layer.name == name)
            .unwrap()
            .id()
    };
    let (fields, lake) = (
        layer_named(&mut window, "fields"),
        layer_named(&mut window, "lake"),
    );
    app(&mut window).table.choose(fields);
    window.run_steps(4);
    assert_eq!(app(&mut window).vectors[&fields].features.info().path, path);

    let located = |window: &mut Window| {
        click(window, "Select by location");
        wait(window, "the selection", is_quiet);
        selected(window)
    };
    // The other layer is another than the one shown.
    assert_eq!(located(&mut window), [1, 4]);
    choose(&mut window, "Those that", "are within");
    assert_eq!(located(&mut window), [4]);
    choose(&mut window, "Those that", "are apart from");
    assert_eq!(located(&mut window), [0, 2, 3]);

    // Only the spring, which the north field touches at a corner.
    choose(&mut window, "Those that", "intersect");
    let selected_ones = window.get_by_label("its selected ones");
    assert!(selected_ones.accesskit_node().is_disabled());
    let shown = app(&mut window).vectors.get_mut(&lake).unwrap();
    shown.selected.set([1], 2);
    window.run_steps(2);
    click(&mut window, "its selected one");
    assert_eq!(located(&mut window), [1]);

    // Combined as features picked on the map are.
    choose(&mut window, "Picked features", "are added to it");
    click(&mut window, "its selected one");
    choose(&mut window, "Those that", "are apart from");
    assert_eq!(located(&mut window), [0, 1, 2, 3]);

    // A layer that comes on top, as a new file does, leaves the lake the other layer.
    // A pond far from the fields.
    let pond = folder.path().join("pond.geojson");
    let pond_feature = r#"{"type": "Feature", "properties": {"name": "pond"}, "geometry": {"type": "Point", "coordinates": [501000, 4982000]}}"#;
    let text = format!(r#"{{"type": "FeatureCollection", {crs}, "features": [{pond_feature}]}}"#);
    fs::write(&pond, text).unwrap();
    app(&mut window).waiting.push_back(pond);
    wait(&mut window, "the pond", is_quiet);
    app(&mut window).table.choose(fields);
    choose(&mut window, "Picked features", "replace the selection");
    choose(&mut window, "Those that", "intersect");
    assert_eq!(located(&mut window), [1, 4]);
}

#[test]
fn features_are_picked_on_the_map_by_a_click_a_rectangle_and_a_polygon() {
    let (_folder, _path, mut window) = open_fields();
    click(&mut window, "Pick on the map: Click");
    assert!(app(&mut window).table.is_picking());
    click_at(&mut window, middle(10.0, 0.0));
    assert_eq!(selected(&mut window), [2]);
    // A click between the features clears the selection, as it replaces it.
    click_at(&mut window, middle(5.0, 5.0));
    assert_eq!(selected(&mut window), [0_usize; 0]);
    // Nothing is told about the place while features are picked.
    assert!(app(&mut window).identified.is_none());

    click(&mut window, "Pick on the map: Rectangle");
    // Across north and east, above the well.
    click_at(&mut window, (500_020.0, 4_982_955.0));
    // Below the buttons over the top of the map.
    click_at(&mut window, (500_120.0, 4_982_975.0));
    assert_eq!(selected(&mut window), [1, 2]);

    app(&mut window).table.combine = Combine::Add;
    click(&mut window, "Pick on the map: Polygon");
    // Over the two southern fields, within sight.
    for corner in [
        (500_010.0, 4_982_860.0),
        (500_140.0, 4_982_860.0),
        (500_075.0, 4_982_890.0),
    ] {
        click_at(&mut window, corner);
    }
    window.key_press(Key::Enter);
    window.run_steps(4);
    assert_eq!(selected(&mut window), [0, 1, 2, 3]);

    // Measuring ends picking.
    from_menu(&mut window, "Measure on the map", "Measure length");
    assert!(!app(&mut window).table.is_picking());
}

#[test]
fn zooming_to_the_selected_features_shows_them_whole() {
    let (_folder, _path, mut window) = open_fields();
    write_in(&mut window, "Expression", "field = 'east'");
    click(&mut window, "Zoom to them");
    let app = app(&mut window);
    let view = app.here.view.unwrap();
    let (x, y) = view.centre;
    let (east, north) = middle(10.0, 0.0);
    assert!((x - east).abs() < 1.0 && (y - north).abs() < 1.0, "{x} {y}");
    // The square of 50 m fills most of the map.
    assert!(view.scale * f64::from(app.here.canvas.width().min(app.here.canvas.height())) < 100.0);
}

#[test]
fn the_selected_features_are_saved_as_a_new_layer_once_what_is_lost_is_agreed_to() {
    let (folder, path, mut window) = open_fields();
    write_in(&mut window, "Expression", "field ilike 'south'");
    let context = window.ctx.clone();
    let layer = app(&mut window).table.layer.unwrap();

    // GeoJSON holds degrees, which is asked about.
    let result = folder.path().join("south.geojson");
    let chosen = result.clone();
    app(&mut window).save_features(layer, true, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the question", is_quiet);
    click(&mut window, "Cancel");
    wait(&mut window, "nothing", is_quiet);
    assert!(!result.exists());

    let chosen = result.clone();
    app(&mut window).save_features(layer, true, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the question", is_quiet);
    click(&mut window, "Save all the same");
    wait(&mut window, "the new layer", is_quiet);
    assert_eq!(layers(&mut window).len(), 2);
    let app_now = app(&mut window);
    let saved = (app_now.vectors.values()).find(|shown| shown.features.info().path == result);
    assert_eq!(saved.unwrap().features.len(), 2);
    assert!(app_now.messages.is_empty(), "{:?}", app_now.messages);

    // A Shapefile holds one kind of shape, and the file of a layer is never replaced.
    let chosen = folder.path().join("all.shp");
    app(&mut window).save_features(layer, false, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the refusal", is_quiet);
    let chosen = path.clone();
    app(&mut window).save_features(layer, false, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the refusal", is_quiet);
    let messages = app(&mut window).messages.clone();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages[0].contains("a Shapefile holds one kind of shape"),
        "{messages:?}"
    );
    assert!(
        messages[1].contains("the map shows this file"),
        "{messages:?}"
    );
    assert!(!folder.path().join("all.shp").exists());

    // A GeoPackage keeps it all, so nothing is asked.
    let result = folder.path().join("all.gpkg");
    let chosen = result.clone();
    app(&mut window).save_features(layer, false, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the new layer", is_quiet);
    assert_eq!(layers(&mut window).len(), 3);
    assert!(result.exists());
}

#[test]
fn picking_ends_when_the_panel_closes() {
    let (_folder, _path, mut window) = open_fields();
    app(&mut window).table.picking = Some(Picking::new(PickBy::Rectangle));
    click(&mut window, "Close the panel Table");
    assert!(!app(&mut window).table.is_picking());
}

/// The names of the columns of the layer of the table, as the window shows them now.
fn column_names(window: &mut Window) -> Vec<String> {
    let app = app(window);
    let layer = app.table.layer.unwrap();
    let columns = &app.vectors[&layer].features.info().columns;
    columns.iter().map(|column| column.name.clone()).collect()
}

fn entries(window: &mut Window, column: usize) -> Vec<Option<String>> {
    let app = app(window);
    let features = &app.vectors[&app.table.layer.unwrap()].features;
    (0..features.len())
        .map(|row| {
            features.entry(row, column).map(|entry| match entry {
                geotiffy_core::Entry::Text(text) => text.to_owned(),
                geotiffy_core::Entry::Whole(number) => number.to_string(),
                geotiffy_core::Entry::Number(number) => number.to_string(),
            })
        })
        .collect()
}

fn said(window: &mut Window) -> Option<Result<String, String>> {
    let app = app(window);
    let layer = app.table.layer.unwrap();
    app.vectors[&layer].edits.as_ref()?.said.clone()
}

/// A double-click on the first cell of a row, after a pause that keeps it from joining an earlier click.
fn double_click_first_cell(window: &mut Window, row: &str) {
    window.get_by_label(row).scroll_to_me();
    window.run_steps(30);
    let place = window.get_by_label(row).rect();
    let at = pos2(place.left() + 60.0, place.center().y);
    window.hover_at(at);
    window.step();
    for _ in 0..2 {
        window.drag_at(at);
        window.drop_at(at);
        window.step();
    }
    window.run_steps(2);
}

#[test]
fn the_features_are_edited_in_the_table_and_saved_into_their_file() {
    let (_folder, path, mut window) = open_fields();
    click(&mut window, "Edit");
    assert!(!is_enabled(&window, "Undo") && !is_enabled(&window, "Save"));

    write_in(&mut window, "Name of the new column", "note");
    click(&mut window, "Add column");
    wait(&mut window, "the new column", is_quiet);
    assert_eq!(column_names(&mut window), ["field", "note"]);
    write_in(&mut window, "Column to calculate", "letters");
    write_in(&mut window, "Expression to calculate", "length(field)");
    click(&mut window, "Calculate");
    wait(&mut window, "the calculated column", is_quiet);
    assert_eq!(column_names(&mut window), ["field", "note", "letters"]);
    let letters = ["5", "5", "4", "5", "4"].map(|it| Some(it.to_owned()));
    assert_eq!(entries(&mut window, 2), letters);
    assert_eq!(
        said(&mut window),
        Some(Ok("5 features set in \"letters\".".into()))
    );

    double_click_first_cell(&mut window, "Feature 2");
    write_in(&mut window, "Value of the cell", "west");
    assert_eq!(entries(&mut window, 0)[1].as_deref(), Some("west"));
    window.get_by_label("Sort by note").click_secondary();
    window.run_steps(4);
    write_in(&mut window, "New name of the column", "remark");
    assert_eq!(column_names(&mut window), ["field", "remark", "letters"]);
    // The button beside the title has the same menu.
    window.get_by_label("Change the column letters").click();
    window.run_steps(4);
    click(&mut window, "Remove");
    wait(&mut window, "the column gone", is_quiet);
    assert_eq!(column_names(&mut window), ["field", "remark"]);

    // Ctrl+Z takes it back, and "Redo" makes it again.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    wait(&mut window, "the column back", is_quiet);
    assert_eq!(column_names(&mut window), ["field", "remark", "letters"]);
    click(&mut window, "Redo");
    wait(&mut window, "the column gone again", is_quiet);
    assert_eq!(column_names(&mut window), ["field", "remark"]);
    window.get_by_label("Edited, and not saved yet.");
    assert!(!is_enabled(&window, "Done"));

    click(&mut window, "Save");
    wait(&mut window, "the saved file", is_quiet);
    let text = fs::read_to_string(&path).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
    let properties: Vec<&serde_json::Value> = (saved["features"].as_array().unwrap().iter())
        .map(|feature| &feature["properties"])
        .collect();
    assert_eq!(properties[1]["field"], "west");
    assert!(
        properties
            .iter()
            .all(|it| it["remark"].is_null() && it.get("letters").is_none())
    );
    let message = said(&mut window).unwrap().unwrap();
    assert!(
        message.starts_with("Saved ") && message.ends_with("fields.geojson."),
        "{message}"
    );
    assert!(
        window
            .query_by_label("Edited, and not saved yet.")
            .is_none()
    );
    // The edits can still be taken back, and saved again.
    assert!(is_enabled(&window, "Undo") && !is_enabled(&window, "Save"));
    click(&mut window, "Done");
    assert!(
        app(&mut window)
            .vectors
            .values()
            .all(|shown| shown.edits.is_none())
    );
}

#[test]
fn removing_a_layer_with_edits_of_its_features_asks_to_save_them_first() {
    let (_folder, path, mut window) = open_fields();
    let before = fs::read_to_string(&path).unwrap();
    click(&mut window, "Edit");
    write_in(&mut window, "Column to calculate", "field");
    write_in(&mut window, "Expression to calculate", "upper(field)");
    click(&mut window, "Calculate");
    wait(&mut window, "the calculated column", is_quiet);
    assert_eq!(fs::read_to_string(&path).unwrap(), before);

    click(&mut window, "More for fields");
    click(&mut window, "Remove from the map");
    window.get_by_label("The layer fields has edits that are not saved.");
    click(&mut window, "Save the edits");
    wait(&mut window, "the saved file", is_quiet);
    window.run_steps(4);

    assert!(layers(&mut window).is_empty());
    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["features"][1]["properties"]["field"], "NORTH");
}

#[test]
fn the_button_of_a_column_stays_beside_its_title() {
    let (_folder, _path, mut window) = open_fields();
    click(&mut window, "Edit");
    let title = window.get_by_label("Sort by field").rect();
    let button = window.get_by_label("Change the column field").rect();
    assert!(title.contains_rect(button), "{button} in {title}");
    let row = window.get_by_label("Feature 1").rect();
    assert!(button.bottom() <= row.top(), "{button} over {row}");
}

/// As for an edit made while the features were looked for: their numbers may be those of others.
#[test]
fn features_found_among_those_before_an_edit_are_not_selected() {
    let (_folder, _path, mut window) = open_fields();
    let context = window.ctx.clone();
    let app_now = app(&mut window);
    let layer = app_now.table.layer.unwrap();
    let before = Arc::new((*app_now.vectors[&layer].features).clone());
    app_now.table.expression = "true".into();
    app_now.table.select(layer, before, &context);
    wait(&mut window, "the answer", is_quiet);
    assert!(selected(&mut window).is_empty());
    let problem = app(&mut window).table.problem().unwrap().to_owned();
    assert!(problem.contains("changed meanwhile"), "{problem}");
}

#[test]
fn a_second_file_of_features_waits_for_the_first_to_be_saved() {
    let (folder, _path, mut window) = open_fields();
    let context = window.ctx.clone();
    let layer = app(&mut window).table.layer.unwrap();
    let (first, second) = (
        folder.path().join("first.gpkg"),
        folder.path().join("second.gpkg"),
    );
    let (go_on, held) = std::sync::mpsc::channel::<()>();
    let chosen = first.clone();
    app(&mut window).save_features(layer, false, &context, move || {
        held.recv().unwrap();
        Ok(Some(chosen))
    });
    let chosen = second.clone();
    app(&mut window).save_features(layer, false, &context, move || Ok(Some(chosen)));
    let messages = app(&mut window).messages.join(" ");
    assert!(messages.contains("Try again when it is done"), "{messages}");
    go_on.send(()).unwrap();
    wait(&mut window, "the first file", is_quiet);
    assert!(first.exists() && !second.exists());
    assert_eq!(layers(&mut window).len(), 2);
}
