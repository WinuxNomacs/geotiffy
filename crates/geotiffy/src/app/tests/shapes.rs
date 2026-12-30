//! The tools of the panel "Edit" for the shapes of features: adding, corners, moving, deleting and merging.

use super::*;
use crate::app::editing::shapes::Tool;
use crate::app::feature_editing::FeatureStep;
use geotiffy_core::{
    FeatureCorner, Features, Holds, NewFeature, ShapeCorners, ShapeKind, VectorEdit,
};

/// Four fields and a well, with the panel "Edit" on their features. In the order of the file: south, north, east, South, well.
fn open_fields_to_edit() -> (TempDir, PathBuf, Window) {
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
    open_panel(&mut window, "fields", "Edit");
    wait(&mut window, "the panel", is_quiet);
    click(&mut window, "Zoom to all");
    (folder, path, window)
}

/// A place on the map at a column and a row of `write_fields`.
fn at(column: f64, row: f64) -> (f64, f64) {
    (500_000.0 + column * 10.0, 4_983_000.0 - row * 10.0)
}

fn features(window: &mut Window) -> Arc<Features> {
    let app = app(window);
    let layer = app.editing.features().unwrap();
    app.vectors[&layer].features.clone()
}

fn selected(window: &mut Window) -> Vec<usize> {
    let app = app(window);
    let layer = app.editing.features().unwrap();
    app.vectors[&layer].selected.in_order()
}

fn corners(features: &Features, feature: usize) -> Vec<(f64, f64)> {
    let shapes = features.shape_corners(feature);
    let corners = shapes.iter().flat_map(|shape| &shape.rings).flatten();
    corners
        .map(|corner: &FeatureCorner| (corner.x, corner.y))
        .collect()
}

fn pointer_at(window: &mut Window, place: (f64, f64)) -> egui::Pos2 {
    let app = app(window);
    app.here.view.unwrap().to_window(app.here.canvas, place)
}

/// Clicks on the map at a place, with keys held. A pause first keeps it from being a double-click.
fn click_at(window: &mut Window, place: (f64, f64), modifiers: Modifiers) {
    window.run_steps(30);
    let at = pointer_at(window, place);
    window.hover_at(at);
    window.step();
    window.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers,
    });
    window.step();
    window.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers,
    });
    window.run_steps(2);
}

/// Drags on the map from one place to another, in a few steps.
fn drag(window: &mut Window, from: (f64, f64), to: (f64, f64)) {
    window.run_steps(30);
    let (start, end) = (pointer_at(window, from), pointer_at(window, to));
    window.hover_at(start);
    window.step();
    window.drag_at(start);
    window.step();
    for step in 1..=5 {
        window.hover_at(start + (end - start) * (step as f32 / 5.0));
        window.step();
    }
    window.drop_at(end);
    window.run_steps(2);
}

fn is_near(one: (f64, f64), other: (f64, f64), within: f64) -> bool {
    (one.0 - other.0).hypot(one.1 - other.1) <= within
}

#[test]
fn a_polygon_is_drawn_on_the_map_snapped_to_a_corner_and_saved_into_its_file() {
    let (_folder, path, mut window) = open_fields_to_edit();
    assert_eq!(features(&mut window).len(), 5);
    click(&mut window, "Add");
    // The layer holds polygons and a point: most of them are polygons.
    assert_eq!(app(&mut window).editing.shapes.tool, Some(Tool::Add));
    window.get_by_label("Shape:");

    // Near the corner of "east" at the bottom left, which it snaps to.
    click_at(
        &mut window,
        (at(10.0, 5.0).0 + 0.6, at(10.0, 5.0).1 - 0.4),
        Modifiers::NONE,
    );
    click_at(&mut window, at(7.5, 6.5), Modifiers::NONE);
    click_at(&mut window, at(7.5, 9.0), Modifiers::NONE);
    window.key_press(Key::Enter);
    wait(&mut window, "the new feature", is_quiet);
    let now = features(&mut window);
    assert_eq!(now.len(), 6);
    assert_eq!(now.shape_corners(5)[0].kind, ShapeKind::Polygon);
    let corners = corners(&now, 5);
    assert_eq!(corners.len(), 4);
    assert_eq!(corners[0], corners[3]);
    assert!(is_near(corners[0], at(10.0, 5.0), 1e-6), "{corners:?}");
    assert!(is_near(corners[1], at(7.5, 6.5), 1.0), "{corners:?}");
    assert_eq!(selected(&mut window), [5]);

    // Ctrl+Z takes it back, and the selection with it.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    wait(&mut window, "the feature gone", is_quiet);
    assert_eq!(features(&mut window).len(), 5);
    assert!(selected(&mut window).is_empty());
    window.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    wait(&mut window, "the feature back", is_quiet);
    click(&mut window, "Save");
    wait(&mut window, "the saved file", is_quiet);
    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let saved = saved["features"].as_array().unwrap();
    assert_eq!(saved.len(), 6);
    assert_eq!(saved[5]["geometry"]["type"], "Polygon");
    let first = &saved[5]["geometry"]["coordinates"][0][0];
    let first = (first[0].as_f64().unwrap(), first[1].as_f64().unwrap());
    assert!(is_near(first, at(10.0, 5.0), 1e-6), "{first:?}");
}

#[test]
fn a_corner_is_dragged_added_on_an_edge_and_removed_and_features_are_moved_merged_and_deleted() {
    let (_folder, _path, mut window) = open_fields_to_edit();
    click(&mut window, "Corners");
    click_at(&mut window, at(2.5, 2.5), Modifiers::NONE);
    assert_eq!(selected(&mut window), [1]);

    // The corner of "north" at the top right goes up and to the right, and snaps to nothing there.
    drag(&mut window, at(5.0, 0.0), at(6.0, -1.0));
    wait(&mut window, "the corner moved", is_quiet);
    let moved = corners(&features(&mut window), 1);
    assert_eq!(moved.len(), 5);
    assert!(is_near(moved[1], at(6.0, -1.0), 1.0), "{moved:?}");
    assert_eq!(moved[0], moved[4]);

    // A click on its left edge adds a corner there, and Delete over it takes it out again.
    click_at(&mut window, at(0.0, 2.5), Modifiers::NONE);
    wait(&mut window, "the corner added", is_quiet);
    let added = corners(&features(&mut window), 1);
    assert_eq!(added.len(), 6);
    assert!(is_near(added[4], at(0.0, 2.5), 1.0), "{added:?}");
    assert_eq!(added[4].0, at(0.0, 2.5).0);
    let corner = pointer_at(&mut window, at(0.0, 2.5));
    window.hover_at(corner);
    window.step();
    window.key_press(Key::Delete);
    wait(&mut window, "the corner removed", is_quiet);
    assert_eq!(corners(&features(&mut window), 1), moved);

    // Moved: "north" goes 3 columns to the right.
    click(&mut window, "Move");
    let before = corners(&features(&mut window), 1);
    drag(&mut window, at(2.0, 2.0), at(5.0, 2.0));
    wait(&mut window, "the feature moved", is_quiet);
    let after = corners(&features(&mut window), 1);
    for (before, after) in before.iter().zip(&after) {
        assert!(
            is_near((before.0 + 30.0, before.1), *after, 1.0),
            "{after:?}"
        );
    }

    // "South" first, then "south": the merged one has the values of "South", in its place.
    click_at(&mut window, at(12.5, 12.5), Modifiers::NONE);
    click_at(&mut window, at(2.5, 12.5), Modifiers::COMMAND);
    assert_eq!(selected(&mut window), [3, 0]);
    click(&mut window, "Merge");
    wait(&mut window, "the merged feature", is_quiet);
    let merged = features(&mut window);
    assert_eq!(merged.len(), 4);
    assert_eq!(
        merged.entry(2, 0),
        Some(geotiffy_core::Entry::Text("South"))
    );
    assert_eq!(merged.shape_corners(2).len(), 2);
    assert_eq!(selected(&mut window), [2]);

    window.key_press(Key::Delete);
    wait(&mut window, "the feature deleted", is_quiet);
    assert_eq!(features(&mut window).len(), 3);
    assert!(selected(&mut window).is_empty());
    click(&mut window, "Undo");
    wait(&mut window, "the feature back", is_quiet);
    assert_eq!(features(&mut window).len(), 4);
}

#[test]
fn the_corners_of_a_new_line_in_a_layer_with_heights_take_those_of_the_raster_under_them() {
    let folder = tempfile::tempdir().unwrap();
    let ground = folder.path().join("ground.tif");
    // Each column of pixels 100 m higher than the one before, from 100.
    test_files::write_bytes(&ground, (30, 20, 1), at(0.0, 0.0), 10.0, |x, _, _| {
        x as u8 + 100
    });
    let path = folder.path().join("paths.geojson");
    let (west, east) = (at(2.0, 2.0), at(8.0, 2.0));
    let text = format!(
        r#"{{"type": "FeatureCollection", "crs": {{"type": "name", "properties": {{"name": "urn:ogc:def:crs:EPSG::32631"}}}},
        "features": [{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "LineString", "coordinates": [[{}, {}, 7.5], [{}, {}, 9.5]]}}}}]}}"#,
        west.0, west.1, east.0, east.1
    );
    fs::write(&path, text).unwrap();
    let mut window = open(&[&ground, &path]);
    open_panel(&mut window, "paths", "Edit");
    wait(&mut window, "the panel", is_quiet);
    click(&mut window, "Zoom to all");
    click(&mut window, "Add");
    // Lines only: no question which shape.
    assert!(window.query_by_label("Shape:").is_none());

    click_at(&mut window, at(12.5, 10.5), Modifiers::NONE);
    click_at(&mut window, at(16.5, 12.5), Modifiers::NONE);
    window.key_press(Key::Enter);
    wait(&mut window, "the new line", is_quiet);
    let now = features(&mut window);
    assert_eq!(now.len(), 2);
    let line = &now.shape_corners(1)[0];
    assert_eq!(line.kind, ShapeKind::Line);
    let heights: Vec<f64> = line.rings[0].iter().map(|corner| corner.height).collect();
    assert_eq!(heights, [112.0, 116.0]);
    assert!(
        line.rings[0]
            .iter()
            .all(|corner| corner.above_ground.is_nan())
    );
}

#[test]
fn features_copied_are_pasted_into_a_layer_in_degrees_with_the_values_of_the_columns_of_the_same_name()
 {
    let (folder, _path, mut window) = open_fields_to_edit();
    let areas = folder.path().join("areas.geojson");
    let text = r#"{"type": "FeatureCollection", "features": [{"type": "Feature", "properties": {"size": 2.5, "field": "old"},
        "geometry": {"type": "Point", "coordinates": [3.0, 45.0]}}]}"#;
    fs::write(&areas, text).unwrap();
    app(&mut window).waiting.push_back(areas);
    wait(&mut window, "the layer in degrees", is_quiet);
    click(&mut window, "Corners");
    click_at(&mut window, at(2.5, 2.5), Modifiers::NONE);
    window.event(egui::Event::Copy);
    window.run_steps(2);
    let copied = app(&mut window)
        .copied_features
        .as_ref()
        .map(|it| it.text.clone());
    assert_eq!(
        copied.as_deref(),
        Some("1 feature of fields, copied in Geotiffy")
    );
    let north = corners(&features(&mut window), 1);

    // The panel lists the layers to edit.
    choose(&mut window, "Layer:", "areas");
    wait(&mut window, "the panel", is_quiet);
    // Another text on the clipboard puts nothing in.
    window.event(egui::Event::Paste("something else".into()));
    window.run_steps(2);
    wait(&mut window, "nothing pasted", is_quiet);
    assert_eq!(features(&mut window).len(), 1);
    window.event(egui::Event::Paste(copied.unwrap()));
    wait(&mut window, "the pasted feature", is_quiet);
    let now = features(&mut window);
    assert_eq!(now.len(), 2);
    let columns: Vec<&str> = (now.info().columns.iter())
        .map(|it| it.name.as_str())
        .collect();
    let field = columns.iter().position(|it| *it == "field").unwrap();
    let size = columns.iter().position(|it| *it == "size").unwrap();
    assert_eq!(
        now.entry(1, field),
        Some(geotiffy_core::Entry::Text("north"))
    );
    assert_eq!(now.entry(1, size), None);
    for (pasted, (x, y)) in corners(&now, 1).iter().zip(north) {
        let expected = geotiffy_core::transform_point(32631, 4326, x, y).unwrap();
        assert!(is_near(*pasted, expected, 1e-9), "{pasted:?} {expected:?}");
    }
    assert_eq!(selected(&mut window), [1]);
}

#[test]
fn a_new_layer_opens_in_the_panel_edit_and_takes_the_line_drawn_into_its_file() {
    let (folder, fields, mut window) = open_fields_to_edit();
    let context = window.ctx.clone();
    // The map shows this file: it is not replaced.
    app(&mut window).make_layer(Some(ShapeKind::Polygon), &context, move || Ok(Some(fields)));
    wait(&mut window, "the refusal", is_quiet);
    let said = app(&mut window).messages.clone();
    assert!(
        said.iter()
            .any(|it| it.ends_with("the map shows this file. Choose another name.")),
        "{said:?}"
    );

    let path = folder.path().join("paths");
    let chosen = path.clone();
    app(&mut window).make_layer(Some(ShapeKind::Line), &context, move || Ok(Some(chosen)));
    wait(&mut window, "the new layer", is_quiet);
    let path = path.with_extension("gpkg");
    assert!(path.is_file());
    let layer = app(&mut window).editing.features().unwrap();
    assert_eq!(app(&mut window).map.layer(layer).unwrap().name, "paths");
    assert!(features(&mut window).is_empty());

    click(&mut window, "Add");
    // Lines only, though it has none yet: no question which shape.
    assert!(window.query_by_label("Shape:").is_none());
    click_at(&mut window, at(7.0, 6.0), Modifiers::NONE);
    click_at(&mut window, at(9.0, 6.0), Modifiers::NONE);
    window.key_press(Key::Enter);
    wait(&mut window, "the new feature", is_quiet);
    click(&mut window, "Save");
    wait(&mut window, "the saved file", is_quiet);
    let saved = Features::open(&path, &mut |_| std::ops::ControlFlow::Continue(())).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved.shape_corners(0)[0].kind, ShapeKind::Line);
    assert_eq!(
        saved.info().crs.as_ref().and_then(|crs| crs.epsg),
        Some(32631)
    );
    let corners = corners(&saved, 0);
    assert_eq!(corners.len(), 2);
    assert!(is_near(corners[0], at(7.0, 6.0), 1.0), "{corners:?}");
}

#[test]
fn a_new_outline_that_crosses_itself_is_said_and_added_all_the_same() {
    let (_folder, _path, mut window) = open_fields_to_edit();
    click(&mut window, "Add");
    // A bow tie in the gap between the fields.
    for place in [at(7.0, 6.0), at(9.0, 9.0), at(9.0, 6.0)] {
        click_at(&mut window, place, Modifiers::NONE);
    }
    assert!(
        window
            .query_by_label("The outline crosses itself.")
            .is_none()
    );
    click_at(&mut window, at(7.0, 9.0), Modifiers::NONE);
    window.get_by_label("The outline crosses itself.");
    window.key_press(Key::Enter);
    wait(&mut window, "the new feature", is_quiet);
    assert_eq!(features(&mut window).len(), 6);
    assert!(
        window
            .query_by_label("The outline crosses itself.")
            .is_none()
    );
}

#[test]
fn a_corner_snaps_to_one_of_a_layer_in_another_coordinate_system_where_it_is_drawn() {
    let (folder, _path, mut window) = open_fields_to_edit();
    // A well in degrees, in the gap between the fields.
    let well = at(7.5, 7.5);
    let (longitude, latitude) =
        geotiffy_core::transform_point(32631, 4326, well.0, well.1).unwrap();
    let wells = folder.path().join("wells.geojson");
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{{"type": "Feature", "properties": {{}},
        "geometry": {{"type": "Point", "coordinates": [{longitude}, {latitude}]}}}}]}}"#
    );
    fs::write(&wells, text).unwrap();
    app(&mut window).waiting.push_back(wells);
    wait(&mut window, "the wells", is_quiet);
    click(&mut window, "Add");

    click_at(&mut window, (well.0 + 0.6, well.1 - 0.4), Modifiers::NONE);
    click_at(&mut window, at(9.0, 6.0), Modifiers::NONE);
    click_at(&mut window, at(9.0, 9.0), Modifiers::NONE);
    window.key_press(Key::Enter);
    wait(&mut window, "the new feature", is_quiet);
    let first = corners(&features(&mut window), 5)[0];
    let (x, y) = geotiffy_core::transform_point(4326, 32631, longitude, latitude).unwrap();
    assert!(is_near(first, (x, y), 1e-6), "{first:?} {x} {y}");
}

/// The table draws the rows it has while those of the features as they are now are being worked out.
#[test]
fn the_table_stays_open_while_its_last_features_and_columns_go() {
    let (_folder, _path, mut window) = open_fields_to_edit();
    open_panel(&mut window, "fields", "Table");
    wait(&mut window, "the rows", is_quiet);
    let layer = app(&mut window).editing.features().unwrap();
    let context = window.ctx.clone();
    for step in [
        VectorEdit::Remove {
            features: vec![3, 4],
        },
        VectorEdit::RemoveColumn { column: 0 },
    ] {
        app(&mut window).edit_features(layer, FeatureStep::Edit(step), &context);
        wait(&mut window, "the edit", is_quiet);
    }
    assert_eq!(features(&mut window).len(), 3);
    assert_eq!(app(&mut window).table.rows().unwrap(), [0, 1, 2]);
}

#[test]
fn delete_with_the_tool_corners_removes_no_feature_when_no_corner_is_under_the_pointer() {
    let (_folder, _path, mut window) = open_fields_to_edit();
    click(&mut window, "Corners");
    click_at(&mut window, at(2.5, 2.5), Modifiers::NONE);
    assert_eq!(selected(&mut window), [1]);
    window.key_press(Key::Delete);
    wait(&mut window, "nothing", is_quiet);
    assert_eq!(features(&mut window).len(), 5);
    // The button does.
    click(&mut window, "Delete");
    wait(&mut window, "the feature deleted", is_quiet);
    assert_eq!(features(&mut window).len(), 4);
}

#[test]
fn what_is_drawn_while_an_edit_is_still_being_made_is_added_after_it() {
    let (_folder, _path, mut window) = open_fields_to_edit();
    let layer = app(&mut window).editing.features().unwrap();
    let context = window.ctx.clone();
    for column in [20.0, 22.0, 24.0] {
        let place = vec![at(column, 2.0)];
        app(&mut window).add_feature(layer, ShapeKind::Points, place, &context);
    }
    wait(&mut window, "the new features", is_quiet);
    let now = features(&mut window);
    assert_eq!(now.len(), 8);
    assert_eq!(corners(&now, 7).len(), 1);
    assert!(is_near(corners(&now, 7)[0], at(24.0, 2.0), 0.01));
    assert_eq!(selected(&mut window), [7]);
}

/// The values of what is pasted name columns by their numbers, which others have once one is gone.
#[test]
fn what_is_pasted_while_a_column_is_removed_does_not_get_values_in_the_wrong_columns() {
    let (_folder, _path, mut window) = open_fields_to_edit();
    let layer = app(&mut window).editing.features().unwrap();
    let context = window.ctx.clone();
    let count = features(&mut window).len();
    let new = |values: Vec<(usize, String)>| {
        let shapes = vec![ShapeCorners {
            kind: ShapeKind::Points,
            rings: vec![vec![FeatureCorner::at(20.0, 2.0)]],
        }];
        FeatureStep::Shapes {
            edit: VectorEdit::Add {
                features: vec![NewFeature { shapes, values }],
            },
            select: Vec::new(),
            ground: None,
        }
    };
    for name in ["second", "third"] {
        let vectors = &mut app(&mut window).vectors;
        let edits = vectors.get_mut(&layer).unwrap().edits.as_mut().unwrap();
        let add = VectorEdit::AddColumn {
            name: name.to_owned(),
            holds: Holds::Text,
        };
        edits.start(&context, FeatureStep::Edit(add));
        wait(&mut window, "the column", is_quiet);
    }
    let vectors = &mut app(&mut window).vectors;
    let edits = vectors.get_mut(&layer).unwrap().edits.as_mut().unwrap();
    // One for the second column, which is the third by the time that it is taken.
    let remove = VectorEdit::RemoveColumn { column: 0 };
    edits.start(&context, FeatureStep::Edit(remove));
    edits.start(&context, new(vec![(1, "a".to_owned())]));
    edits.start(&context, new(Vec::new()));
    wait(&mut window, "the edits", is_quiet);

    let now = features(&mut window);
    assert_eq!(now.len(), count + 1, "only the one without values");
}
