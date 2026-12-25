//! The shape tools of the panel "Analyse": shapes made from the features of a layer, saved as a new layer, and the check of
//! their shapes.

use super::*;
use crate::app::shaping::{Other, Recipe, With};
use geotiffy_core::{
    Buffering, ColumnJoin, Corners, Draping, Ends, Entry, Features, Grouping, Hull, LocationJoin,
    Matches, Nearest, Overlay, PolygonStatistic, Relation, StatisticsIn, ValuesAt,
};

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

#[test]
fn delaunay_triangles_and_voronoi_polygons_join_the_corners_and_say_which_became_one() {
    let (folder, mut window, layer) = open_fields_to_analyse();
    choose(&mut window, "Make:", "Delaunay triangles");
    assert_eq!(offered(&mut window), Some((layer, Recipe::Delaunay, false)));
    let result = folder.path().join("triangles.gpkg");
    make_shapes(&mut window, &result);
    // The 8 corners of the fields lie on two lines, and the well on a corner of the north field.
    let told = format!(
        "Made 6 features from 3, saved in {}. 1 corner lies at the place of another feature's, and became one with it.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    let made = |window: &mut Window, result: &Path| {
        let app_now = app(window);
        let made = (app_now.vectors.values()).find(|shown| shown.features.info().path == result);
        made.unwrap().features.info().clone()
    };
    assert_eq!(made(&mut window, &result).polygons, 6);

    app(&mut window).messages.clear();
    choose(&mut window, "Make:", "Voronoi polygons");
    write_in(&mut window, "Margin:", "wide");
    window.get_by_label("The margin has to be a number.");
    write_in(&mut window, "Margin:", "-1");
    window.get_by_label("The margin cannot be less than 0.");
    assert_eq!(offered(&mut window), None);
    write_in(&mut window, "Margin:", "20");
    assert_eq!(
        offered(&mut window),
        Some((layer, Recipe::Voronoi(20.0), false))
    );
    let result = folder.path().join("cells.gpkg");
    make_shapes(&mut window, &result);
    let info = made(&mut window, &result);
    assert_eq!(info.polygons, 8);
    // The corners, 150 m across and 50 m up, widened by a fifth on each side.
    let area = info.extent.unwrap();
    let edges = [area.west, area.south, area.east, area.north].map(|it| (it * 1e6).round() / 1e6);
    assert_eq!(edges, [499_970.0, 4_982_940.0, 500_180.0, 4_983_010.0]);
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

/// The fields of `open_fields_to_analyse` and a lake over a part of each, from 500 030 to 500 130 and from 4 982 900 to
/// 4 983 000, with a well of its own where that of the fields is, on the corner of the north field. The ids of the fields
/// and the lake.
fn open_fields_and_lake() -> (TempDir, Window, LayerId, LayerId) {
    let folder = tempfile::tempdir().unwrap();
    let fields = folder.path().join("fields.geojson");
    write_fields(
        &fields,
        &[("north", 0.0, 0.0, 5.0), ("east", 10.0, 0.0, 5.0)],
    );
    let lake = folder.path().join("lake.geojson");
    write_fields(&lake, &[("lake", 3.0, 0.0, 10.0)]);
    let mut window = open(&[&fields, &lake]);
    analyse(&mut window, "fields");
    let id = |window: &mut Window, name: &str| {
        let layers = app(window).map.layers().iter();
        layers
            .clone()
            .find(|layer| layer.name == name)
            .unwrap()
            .id()
    };
    let (fields, lake) = (id(&mut window, "fields"), id(&mut window, "lake"));
    (folder, window, fields, lake)
}

/// The values of a column of the features of a layer made from a file.
fn made_column(window: &mut Window, file: &Path, column: &str) -> Vec<Option<String>> {
    let app_now = app(window);
    let made = (app_now.vectors.values()).find(|shown| shown.features.info().path == file);
    let features = &made.expect("no such layer").features;
    let column = features.column_named(column).expect("no such column");
    let entry = |row| match features.entry(row, column)? {
        Entry::Text(text) => Some(text.to_owned()),
        Entry::Whole(whole) => Some(whole.to_string()),
        Entry::Number(number) => Some(number.to_string()),
    };
    (0..features.len()).map(entry).collect()
}

#[test]
fn the_tools_for_two_layers_take_the_other_layer_and_only_its_selected_features_if_asked() {
    let (folder, mut window, fields, lake) = open_fields_and_lake();
    // The other layer is another than the first, unless the map has no other.
    choose(&mut window, "Make:", "Clip");
    let with = |only_selected| With {
        other: Other::Layer(lake),
        only_selected,
    };
    let clip = |only_selected| Recipe::Overlay(Overlay::Clip, with(only_selected));
    assert_eq!(offered(&mut window), Some((fields, clip(false), false)));
    let selected = window.get_by_label("Only its selected features");
    assert!(selected.accesskit_node().is_disabled());
    select(&mut window, lake, &[0]);
    click(&mut window, "Only its selected feature");
    assert_eq!(offered(&mut window), Some((fields, clip(true), false)));

    // The lake keeps 20 m of the north field, 30 m of the east one, and the well inside it.
    let result = folder.path().join("clipped.gpkg");
    make_shapes(&mut window, &result);
    let told = format!("Made 3 features from 3, saved in {}.", result.display());
    assert_eq!(app(&mut window).messages, [told]);
    let app_now = app(&mut window);
    let made = (app_now.vectors.values()).find(|shown| shown.features.info().path == result);
    let area = made.unwrap().features.info().extent.unwrap();
    let edges = [area.west, area.east].map(|it| (it * 1e6).round() / 1e6);
    assert_eq!(edges, [500_030.0, 500_130.0]);
    assert_eq!(
        made_column(&mut window, &result, "field"),
        ["north", "east", "well"].map(|it| Some(it.to_owned()))
    );
    // Of the lake's features only the polygon, and not its well, which is on the outline of the north field. The well of
    // the fields, which is no polygon, is kept without a count.
    choose(&mut window, "Make:", "Count points in polygons");
    let result = folder.path().join("counted.gpkg");
    make_shapes(&mut window, &result);
    let counts = made_column(&mut window, &result, "count");
    assert_eq!(counts, [Some("0".to_owned()), Some("0".to_owned()), None]);
    click(&mut window, "Only its selected feature");
    let result = folder.path().join("counted-all.gpkg");
    make_shapes(&mut window, &result);
    let counts = made_column(&mut window, &result, "count");
    assert_eq!(counts, [Some("1".to_owned()), Some("0".to_owned()), None]);
    app(&mut window).messages.clear();

    // Lines cross their own, unless another layer is chosen.
    choose(&mut window, "Make:", "Points where lines cross");
    assert_eq!(
        offered(&mut window),
        Some((fields, Recipe::Crossings(None), false))
    );
    choose(&mut window, "With:", "lake");
    let crossings = Recipe::Crossings(Some(with(false)));
    assert_eq!(offered(&mut window), Some((fields, crossings, false)));

    choose(&mut window, "Make:", "Join by location");
    let join = |tests: &[Relation], matches, keep_unmatched| {
        let join = LocationJoin {
            tests: tests.to_vec(),
            matches,
            keep_unmatched,
        };
        Some((fields, Recipe::JoinLocation(join, with(false)), false))
    };
    assert_eq!(
        offered(&mut window),
        join(&[Relation::Intersects], Matches::Each, true)
    );
    click(&mut window, "intersects");
    assert_eq!(offered(&mut window), None);
    window.get_by_label("Choose a test.");
    click(&mut window, "is within");
    click(&mut window, "touches");
    choose(&mut window, "Matches:", "the one it overlaps most");
    click(&mut window, "Leave out those without a match");
    let tests = [Relation::Touches, Relation::Within];
    assert_eq!(offered(&mut window), join(&tests, Matches::Most, false));
    click(&mut window, "Leave out those without a match");

    choose(&mut window, "Make:", "Count points in polygons");
    let count = Recipe::CountIn(None, with(false));
    assert_eq!(offered(&mut window), Some((fields, count, false)));
    choose(&mut window, "Make:", "Lengths of lines in polygons");
    let lengths = Recipe::LengthsIn(with(false));
    assert_eq!(offered(&mut window), Some((fields, lengths, false)));

    choose(&mut window, "Make:", "Nearest");
    let nearest = |count, within| {
        let nearest = Nearest {
            count,
            within,
            keep_unmatched: true,
        };
        Some((fields, Recipe::Nearest(nearest, with(false)), false))
    };
    assert_eq!(offered(&mut window), nearest(1, None));
    write_in(&mut window, "How many:", "0");
    window.get_by_label("How many has to be a whole number, 1 or more.");
    write_in(&mut window, "How many:", "2");
    write_in(&mut window, "Within:", "-5");
    window.get_by_label("The distance has to be more than 0.");
    write_in(&mut window, "Within:", "5");
    assert_eq!(offered(&mut window), nearest(2, Some(5.0)));

    choose(&mut window, "Make:", "Lines to polygons");
    let polygons = |enclosed| Some((fields, Recipe::Polygons { enclosed }, false));
    assert_eq!(offered(&mut window), polygons(false));
    click(&mut window, "Every area that the lines enclose");
    assert_eq!(offered(&mut window), polygons(true));
}

#[test]
fn a_join_by_a_column_takes_a_layer_or_a_table_from_a_file() {
    let (folder, mut window, fields, lake) = open_fields_and_lake();
    choose(&mut window, "Make:", "Join by a column");
    assert_eq!(offered(&mut window), None);
    window.get_by_label("Choose a column.");
    choose(&mut window, "Column:", "field");
    // The other's column of the same name.
    let join = ColumnJoin {
        columns: (0, 0),
        matches: Matches::Each,
        keep_unmatched: true,
    };
    let with = With {
        other: Other::Layer(lake),
        only_selected: false,
    };
    let recipe = Recipe::JoinColumn(join.clone(), with);
    assert_eq!(offered(&mut window), Some((fields, recipe, false)));

    // A table without places, whose columns are all values.
    let table = folder.path().join("owners.csv");
    fs::write(
        &table,
        "owner,field
Ann,east
Bo,north
Cy,north
",
    )
    .unwrap();
    let context = window.ctx.clone();
    let chosen = table.clone();
    (app(&mut window).analysing.shaping).read_table(&context, move || Ok(vec![chosen]));
    wait(&mut window, "the table", is_quiet);
    window.run_steps(2);
    let offered_now = offered(&mut window);
    let Some((_, Recipe::JoinColumn(joined, with), _)) = &offered_now else {
        panic!("not a join by a column: {offered_now:?}");
    };
    assert_eq!(joined.columns, (0, 1));
    assert!(matches!(&with.other, Other::Table(table) if table.len() == 3));
    choose(&mut window, "Matches:", "the first");
    click(&mut window, "Leave out those without a match");

    // The north field matches Bo first, the east one Ann, and the well no one.
    let result = folder.path().join("named.gpkg");
    make_shapes(&mut window, &result);
    let told = format!(
        "Made 2 features from 3, saved in {}. 1 has no match, and is left out.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    let owners = made_column(&mut window, &result, "owner");
    assert_eq!(owners, [Some("Bo".to_owned()), Some("Ann".to_owned())]);

    // A table that cannot be read is named, and the one read before stays.
    let chosen = folder.path().join("missing.csv");
    (app(&mut window).analysing.shaping).read_table(&context, move || Ok(vec![chosen]));
    wait(&mut window, "the table", is_quiet);
    window.run_steps(2);
    let problem = window.query_by_label_contains("missing.csv");
    assert!(problem.is_some(), "no problem named");
    let offered_now = offered(&mut window);
    let Some((_, Recipe::JoinColumn(_, with), _)) = &offered_now else {
        panic!("not a join by a column: {offered_now:?}");
    };
    assert!(matches!(&with.other, Other::Table(table) if table.len() == 3));
}

#[test]
fn the_other_layer_is_worked_on_in_the_system_it_was_read_in_too() {
    let folder = tempfile::tempdir().unwrap();
    let fields = folder.path().join("fields.geojson");
    write_fields(
        &fields,
        &[("north", 0.0, 0.0, 5.0), ("east", 10.0, 0.0, 5.0)],
    );
    // A tree in the north field, in longitudes and latitudes, which the dialog takes them for.
    let table = folder.path().join("trees.csv");
    fs::write(&table, "Lat,Lon,tree\n45.0002,3.0003,oak\n").unwrap();
    let mut window = open(&[&fields]);
    app(&mut window).waiting.push_back(table);
    wait(&mut window, "the table", is_quiet);
    click(&mut window, "Add as a layer");
    wait(&mut window, "the layer", is_quiet);
    let trees = app(&mut window).map.layers()[0].id();
    assert_eq!(app(&mut window).vectors[&trees].features.info().crs, None);

    analyse(&mut window, "fields");
    choose(&mut window, "Make:", "Count points in polygons");
    let result = folder.path().join("trees-per-field.gpkg");
    make_shapes(&mut window, &result);
    let counts = made_column(&mut window, &result, "count");
    assert_eq!(counts, [Some("1".to_owned()), Some("0".to_owned()), None]);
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
    let (x, y) = app(&mut window).here.view.unwrap().centre;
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

/// The fields of `open_fields_to_analyse` on a raster of `test_files::write`, whose pixels of 10 m they cover whole: the north
/// one 5 by 5 from the top left corner, the east one 5 by 5 from column 10. And a third beside the raster, which ends at column
/// 300. The ids of the fields and the raster.
fn open_fields_on_a_raster() -> (TempDir, Window, LayerId, LayerId) {
    let folder = tempfile::tempdir().unwrap();
    let raster = folder.path().join("map.tif");
    test_files::write(&raster, "ZSTD");
    let fields = folder.path().join("fields.geojson");
    let beyond = ("beyond", 400.0, 0.0, 5.0);
    write_fields(
        &fields,
        &[("north", 0.0, 0.0, 5.0), ("east", 10.0, 0.0, 5.0), beyond],
    );
    let mut window = open(&[&raster, &fields]);
    analyse(&mut window, "fields");
    let id = |window: &mut Window, name: &str| {
        let layers = app(window).map.layers().iter();
        let mut layers = layers.clone();
        layers.find(|layer| layer.name == name).unwrap().id()
    };
    let (fields, raster) = (id(&mut window, "fields"), id(&mut window, "map"));
    (folder, window, fields, raster)
}

/// The features of the layer made from a file.
fn made_features(window: &mut Window, file: &Path) -> Arc<Features> {
    let app_now = app(window);
    let made = (app_now.vectors.values()).find(|shown| shown.features.info().path == file);
    made.expect("no such layer").features.clone()
}

#[test]
fn features_take_the_values_of_a_raster_at_points_in_polygons_and_on_their_corners() {
    let (folder, mut window, fields, raster) = open_fields_on_a_raster();
    choose(&mut window, "Make:", "Values at points");
    let values_at = |nearest, name: Option<&str>| ValuesAt {
        bands: vec![1],
        nearest,
        name: name.map(str::to_owned),
    };
    let offered_values = |how| Some((fields, Recipe::ValuesAt(how, raster), true));
    // The fields are polygons, which are refused: the well alone.
    let result = folder.path().join("refused.gpkg");
    make_shapes(&mut window, &result);
    let refused = format!(
        "Cannot save {}: feature 0 is a polygon: values are read at points, and statistics in polygons",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [refused]);
    assert!(!result.exists());
    app(&mut window).messages.clear();
    select(&mut window, fields, &[3]);
    click(&mut window, "Only the selected feature");
    assert_eq!(offered(&mut window), offered_values(values_at(false, None)));
    click(&mut window, "From the nearest pixel");
    write_in(&mut window, "Column:", "ground");
    assert_eq!(
        offered(&mut window),
        offered_values(values_at(true, Some("ground")))
    );
    click(&mut window, "From the nearest pixel");
    let result = folder.path().join("well.gpkg");
    make_shapes(&mut window, &result);
    let told = format!("Made 1 feature from 1, saved in {}.", result.display());
    assert_eq!(app(&mut window).messages, [told]);
    // On the corner of four pixels, between the middles of columns and rows 4 and 5.
    let expected = f64::from(3 * 9 + 7 * 9) / 8.0;
    assert_eq!(
        made_column(&mut window, &result, "ground"),
        [Some(expected.to_string())]
    );
    app(&mut window).messages.clear();

    // Of the three fields, the values of the pixels inside each, of which the band of fractions has no classes.
    choose(&mut window, "Make:", "Statistics in polygons");
    select(&mut window, fields, &[0, 1, 2]);
    let most_common = window.get_by_label("most common value");
    assert!(most_common.accesskit_node().is_disabled());
    click(&mut window, "median");
    write_in(&mut window, "Columns start with:", "v");
    use PolygonStatistic::{Highest, Lowest, Mean, Median, Pixels};
    let statistics = StatisticsIn {
        band: 1,
        statistics: vec![Pixels, Mean, Median, Lowest, Highest],
        prefix: Some("v".into()),
    };
    let summed = Recipe::StatisticsIn(statistics, raster);
    assert_eq!(offered(&mut window), Some((fields, summed, true)));
    let result = folder.path().join("summed.gpkg");
    make_shapes(&mut window, &result);
    let told = format!(
        "Made 3 features from 3, saved in {}. 1 polygon holds no pixel with data, and has no values.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    // The field beside the raster has none.
    let numbers = |numbers: &[f64]| {
        let numbers = numbers.iter().map(|it| Some(it.to_string()));
        numbers.chain([None]).collect::<Vec<_>>()
    };
    assert_eq!(
        made_column(&mut window, &result, "v_pixels"),
        [
            Some("25".to_owned()),
            Some("25".to_owned()),
            Some("0".to_owned())
        ]
    );
    // (3 x + 7 y) / 4 over the columns and rows of each, 0 to 4 and 10 to 14.
    // The mean is summed up as it goes, which rounds.
    let means = made_column(&mut window, &result, "v_mean");
    let means: Vec<Option<f64>> = (means.iter())
        .map(|it| it.as_deref().map(|it| it.parse().unwrap()))
        .collect();
    let close =
        |mean: Option<f64>, expected: f64| mean.is_some_and(|it| (it - expected).abs() < 1e-12);
    assert!(close(means[0], 5.0) && close(means[1], 12.5) && means[2].is_none());
    assert_eq!(
        made_column(&mut window, &result, "v_median"),
        numbers(&[5.0, 12.5])
    );
    assert_eq!(
        made_column(&mut window, &result, "v_lowest"),
        numbers(&[0.0, 7.5])
    );
    assert_eq!(
        made_column(&mut window, &result, "v_highest"),
        numbers(&[10.0, 17.5])
    );
    for statistic in ["pixels with data", "mean", "median", "lowest", "highest"] {
        click(&mut window, statistic);
    }
    window.get_by_label("Choose a statistic.");
    app(&mut window).messages.clear();

    // All of them, the well too, 10 m above the raster.
    choose(&mut window, "Make:", "Heights from a raster");
    click(&mut window, "Only the 3 selected features");
    let draping = |above, along_edges| Draping {
        band: 1,
        nearest: false,
        above,
        along_edges,
    };
    let draped = |how| Some((fields, Recipe::Drape(how, raster), false));
    assert_eq!(offered(&mut window), draped(draping(0.0, false)));
    write_in(&mut window, "Above the raster by:", "high");
    window.get_by_label("The height above the raster has to be a number.");
    write_in(&mut window, "Above the raster by:", "10");
    click(&mut window, "Along the edges, a pixel apart");
    assert_eq!(offered(&mut window), draped(draping(10.0, true)));
    let result = folder.path().join("draped.gpkg");
    make_shapes(&mut window, &result);
    let told = format!(
        "Made 4 features from 4, saved in {}. 1 feature keeps its own heights where the raster has no value.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    let made = made_features(&mut window, &result);
    assert_eq!(made.heights(3), Some((expected + 10.0, expected + 10.0)));
    // A corner a pixel apart along each side of 50 m, and the first again at the end.
    let [corners] = made
        .shapes(0)
        .flat_map(|shape| shape.rings().map(|(ring, _)| ring.len()))
        .collect::<Vec<_>>()[..]
    else {
        panic!("the north field has one ring");
    };
    assert_eq!(corners, 21);
}

#[test]
fn the_tools_of_a_raster_ask_for_one_when_the_map_has_none() {
    let (_folder, mut window, _) = open_fields_to_analyse();
    choose(&mut window, "Make:", "Statistics in polygons");
    window.get_by_label("Open a raster whose values the features are to take.");
    assert_eq!(offered(&mut window), None);
}

#[test]
fn the_tools_of_a_raster_take_the_raster_and_the_band_chosen() {
    let folder = tempfile::tempdir().unwrap();
    let map = folder.path().join("map.tif");
    test_files::write(&map, "ZSTD");
    let satellite = folder.path().join("satellite.tif");
    test_files::write_satellite(&satellite);
    let fields = folder.path().join("fields.geojson");
    write_fields(&fields, &[("north", 0.0, 0.0, 5.0)]);
    let mut window = open(&[&map, &satellite, &fields]);
    analyse(&mut window, "fields");
    let layers = app(&mut window).map.layers().to_vec();
    let id = |name: &str| layers.iter().find(|layer| layer.name == name).unwrap().id();
    choose(&mut window, "Make:", "Statistics in polygons");
    choose(&mut window, "Raster:", "satellite");
    choose(&mut window, "Band:", "4: NIR");
    // Of whole numbers, which may be classes.
    let most_common = window.get_by_label("most common value");
    assert!(!most_common.accesskit_node().is_disabled());
    use PolygonStatistic::{Highest, Lowest, Mean, Pixels};
    let statistics = StatisticsIn {
        band: 4,
        statistics: vec![Pixels, Mean, Lowest, Highest],
        prefix: None,
    };
    let summed = Recipe::StatisticsIn(statistics, id("satellite"));
    assert_eq!(offered(&mut window), Some((id("fields"), summed, false)));
    choose(&mut window, "Raster:", "map");
    let statistics = StatisticsIn {
        band: 1,
        statistics: vec![Pixels, Mean, Lowest, Highest],
        prefix: None,
    };
    let summed = Recipe::StatisticsIn(statistics, id("map"));
    assert_eq!(offered(&mut window), Some((id("fields"), summed, false)));
}
