//! The panel "Analyse": charts, counts, formulas, tables of new values, terrain, contours, zones and volumes.

use super::saving::Reporting;
use super::*;

#[test]
fn a_histogram_shows_below_the_map_and_follows_what_is_chosen() {
    let (folder, path) = file(test_files::write_satellite);
    let mut window = open(&[&path]);
    let before = app(&mut window).here.canvas;
    analyse(&mut window, "map");
    // A satellite image opens with its red band first, which is the third.
    window.get_by_label("Histogram of map, band 3: Red");
    let chart = window.get_by_label("Histogram of map, band 3: Red").rect();
    let after = app(&mut window).here.canvas;
    assert!(after.height() < before.height() && chart.top() >= after.bottom());
    assert!(chart.height() > 100.0 && chart.bottom() < 733.0, "{chart}");

    choose(&mut window, "Band:", "4: NIR");
    let csv = save_chart(&mut window, &folder.path().join("counts.csv"));
    let mut rows = csv.lines();
    assert_eq!(rows.next(), Some("\u{feff}from,to,pixels"));
    // 300 columns in steps of two whole numbers.
    assert_eq!(rows.next(), Some("3999.5,4001.5,400"));
    assert_eq!(rows.count(), 149);

    // The pointer says what a step holds.
    let chart = window.get_by_label("Histogram of map, band 4: NIR").rect();
    window.hover_at(chart.center());
    window.run_steps(4);
    window.get_by_label("400 pixels, 0.67 %");

    click(&mut window, "Close the panel Chart");
    assert!((window.query_by_label_contains("Histogram of")).is_none());
    assert!(app(&mut window).here.canvas.height() > after.height());
    click(&mut window, "Close the panel Analyse");
    analyse(&mut window, "map");
    window.get_by_label("Histogram of map, band 4: NIR");
}

#[test]
fn a_profile_shows_the_layers_with_heights_along_a_drawn_line() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write(&at("ground.tif"), "ZSTD");
    test_files::write(&at("surface.tif"), "ZSTD");
    test_files::write_classes(&at("classes.tif"));
    let mut window = open(&[&at("ground.tif"), &at("classes.tif"), &at("surface.tif")]);
    analyse(&mut window, "surface");
    choose(&mut window, "Tool:", "Profile along a line");
    window.get_by_label("Draw a line on the map to see the values along it.");
    let start = click_map(&mut window, -60.0, 0.0);
    click_map(&mut window, 20.0, 0.0);
    // It shows while the line is still being drawn.
    wait(&mut window, "the first part", is_quiet);
    window.get_by_label("Profile of surface, ground");
    click_map(&mut window, 60.0, 40.0);
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "the profile", is_quiet);
    assert!(app(&mut window).identified.is_none());

    let csv = save_chart(&mut window, &at("line.csv"));
    let mut rows = csv.lines();
    assert_eq!(rows.next(), Some("\u{feff}distance,x,y,surface,ground"));
    let first: Vec<f64> = (rows.next().unwrap().split(','))
        .map(|number| number.parse().unwrap())
        .collect();
    let (column, row) = ((start.0 - 5e5) / 10.0, (4_983_000.0 - start.1) / 10.0);
    let value = f64::from(test_files::value(column as usize, row as usize));
    assert_eq!(first, [0.0, start.0, start.1, value, value]);

    // The place under the pointer is marked on the map: here the end of the line.
    let chart = window.get_by_label("Profile of surface, ground").rect();
    window.hover_at(pos2(chart.right() - 10.0, chart.center().y));
    window.run_steps(4);
    let marked = app(&mut window).analysing.marked.unwrap();
    assert!(marked.0 > start.0 && marked.1 < start.1);
    let middle = app(&mut window).here.canvas.center();
    window.hover_at(middle);
    window.run_steps(2);
    assert_eq!(app(&mut window).analysing.marked, None);

    click(&mut window, "Profile of ground");
    click(&mut window, "Profile of classes");
    wait(&mut window, "the profile", is_quiet);
    window.get_by_label("Profile of surface, classes");

    let context = window.ctx.clone();
    app(&mut window).change_crs(Crs::from_epsg(3857).unwrap(), &context);
    wait(&mut window, "the new system", is_quiet);
    let moved = save_chart(&mut window, &at("moved.csv"));
    let length = |csv: &str| -> f64 {
        let last = csv.lines().last().unwrap().split(',').next().unwrap();
        last.parse().unwrap()
    };
    let (before, after) = (length(&csv), length(&moved));
    assert!((before - after).abs() < 0.01, "{before} {after}");
}

#[test]
fn one_tool_at_a_time_takes_the_clicks_on_the_map() {
    let (_folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    from_menu(&mut window, "Measure on the map", "Measure length");
    analyse(&mut window, "map");
    choose(&mut window, "Tool:", "Profile along a line");
    assert!(app(&mut window).here.measuring.is_none());
    assert!(app(&mut window).analysing.is_drawing());
    from_menu(&mut window, "Measure on the map", "Measure length");
    assert!(!app(&mut window).analysing.is_drawing());
    click(&mut window, "Draw a line");
    open_panel(&mut window, "map", "Export");
    choose(&mut window, "Keep:", "A drawn rectangle");
    assert!(app(&mut window).exporting.making.is_drawing());
    assert!(!app(&mut window).analysing.is_drawing());
    click(&mut window, "Draw a line");
    assert!(!app(&mut window).exporting.making.is_drawing());
    // With its panels closed the line is given up, and clicks ask for values again.
    for panel in ["Analyse", "Chart", "Export"] {
        click(&mut window, &format!("Close the panel {panel}"));
    }
    click_map(&mut window, 0.0, 0.0);
    assert!(app(&mut window).identified.is_some());
    wait(&mut window, "the values", is_quiet);
}

#[test]
fn values_are_counted_with_the_ground_that_they_cover() {
    let (folder, path) = file(|path| test_files::write_codes(path, 300, 200));
    let mut window = open(&[&path]);
    analyse(&mut window, "map");
    choose(&mut window, "Tool:", "Count values");
    click(&mut window, "Count");
    wait(&mut window, "the numbers", is_quiet);
    // 151 of 300 columns of 200 pixels, but for the one at the top left, of 100 square metres on the map.
    window.get_by_label("30199");
    window.get_by_label("50.33 %");
    window.get_by_label("3.0223 km²");
    click(&mut window, "More for map");
    click(&mut window, "Reload");
    wait(&mut window, "the file", is_quiet);
    assert!(window.query_by_label("30199").is_none());
    assert_eq!(names(&folder), ["map.tif"]);
}

#[test]
fn charts_and_counts_are_in_what_the_values_stand_for() {
    let (folder, path) = file(|path| {
        test_files::write_codes(path, 300, 200);
        test_files::describe_band(path);
    });
    let mut window = open(&[&path]);
    analyse(&mut window, "map");
    // 10 to 77 stand for tenths above -20.
    let csv = save_chart(&mut window, &folder.path().join("counts.csv"));
    let first = csv.lines().nth(1).unwrap();
    assert_eq!(first, "-19.05,-18.95,30199");
    choose(&mut window, "Tool:", "Count values");
    click(&mut window, "Count");
    wait(&mut window, "the numbers", is_quiet);
    window.get_by_label("-12.3");
}

#[test]
fn values_that_cannot_be_counted_say_why() {
    let (_folder, path) = file(|path| test_files::write(path, "DEFLATE"));
    test_files::damage_pixels(&path);
    let mut window = open(&[&path]);
    analyse(&mut window, "map");
    choose(&mut window, "Tool:", "Count values");
    click(&mut window, "Count");
    wait(&mut window, "the answer", is_quiet);
    assert!(
        window
            .query_by_label("The numbers are in the panel Results.")
            .is_none()
    );
    // Once more at the layer, whose picture cannot be drawn either.
    assert_eq!(window.query_all_by_label_contains("IReadBlock").count(), 2);
}

#[test]
fn a_chart_can_float_and_dock_anywhere() {
    let (_folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    analyse(&mut window, "map");
    let chart = |window: &Window| window.get_by_label("Histogram of map").rect();
    // The window is 1000 x 700, and the panels Layers and Results are on the left at first.
    let is_left = |rect: egui::Rect| rect.max.x < 300.0;
    let is_right = |rect: egui::Rect| rect.min.x > 700.0;
    // Between the panels on either side.
    let is_below =
        |rect: egui::Rect| rect.min.y > 450.0 && rect.min.x > 280.0 && rect.max.x < 720.0;
    // Over the map, where it was before it was docked.
    let is_floating = |rect: egui::Rect| rect.max.y < 450.0 && rect.min.x > 280.0;
    for (place, is_there) in [
        ("Dock on the left", &is_left as &dyn Fn(egui::Rect) -> bool),
        ("Dock on the right", &is_right),
        ("Dock at the bottom", &is_below),
        ("Float", &is_floating),
    ] {
        click(&mut window, "Move the panel Chart");
        click(&mut window, place);
        // Its size stays the same from one frame to the next.
        let before = chart(&window);
        window.run_steps(5);
        assert_eq!(chart(&window), before, "{place}");
        assert!(
            before.width() > 150.0 && before.height() > 60.0 && is_there(before),
            "{place}: {before}"
        );
    }
}

/// Opens the panel with one of the tools that make a new file.
pub(super) fn use_tool(window: &mut Window, layer: &str, tool: &str) {
    analyse(window, layer);
    choose(window, "Tool:", tool);
}

/// Types at the cursor of the formula, which is at its end at first.
fn type_formula(window: &mut Window, text: &str) {
    let field = window.get_by_role(egui::Role::MultilineTextInput);
    field.focus();
    window.step();
    window
        .get_by_role(egui::Role::MultilineTextInput)
        .type_text(text);
    window.run_steps(2);
    wait(window, "what will be made", is_quiet);
}

fn can_write(window: &Window) -> bool {
    let button = window.get_by_label("Write to a file");
    !button.accesskit_node().is_disabled()
}

#[test]
fn a_formula_over_two_layers_becomes_a_layer() {
    // 20 above with a hole in the fourth column, 10 below.
    let (folder, mut window) = open_two_for_export();
    use_tool(&mut window, "above", "Calculate");
    window.get_by_label_contains("Type a formula, such as");
    assert!(!can_write(&window));
    click(&mut window, "Use the values of above");
    type_formula(&mut window, " * 2 - ");
    click(&mut window, "Use the values of below");
    wait(&mut window, "what will be made", is_quiet);
    let text = "\"above@1\" * 2 - \"below@1\"";
    assert_eq!(app(&mut window).analysing.computing.formula(), text);
    window.get_by_label("30 x 20 pixels of 10, 1 band. 2.4 KB before compression.");
    let result = folder.path().join("twice.tif");
    make(&mut window, Maker::Analysis, &result);
    assert_eq!(layers(&mut window), ["twice", "above", "below"]);
    window.get_by_label_contains("Wrote ");
    let values = three_pixels(&result, 1);
    assert_eq!((values[0], values[2]), (30.0, 30.0));
    assert!(values[1].is_nan(), "{values:?}");
    // The new layer comes first, and the formula still means the same ones.
    let again = folder.path().join("again.tif");
    make(&mut window, Maker::Analysis, &again);
    assert_eq!(three_pixels(&again, 1)[0], 30.0);
}

#[test]
fn a_mistake_in_a_formula_is_explained_and_nothing_can_be_written() {
    let (_folder, mut window) = open_two_for_export();
    use_tool(&mut window, "above", "Calculate");
    type_formula(&mut window, "above + 2");
    assert!(can_write(&window));
    type_formula(&mut window, " +");
    window.get_by_label_contains("The formula is wrong at character");
    assert!(!can_write(&window));
    type_formula(&mut window, " higher");
    window.get_by_label("The formula is wrong at character 13: no file is called higher.");
    assert!(!can_write(&window));
    type_formula(&mut window, "@1 * 0");
    assert!(!can_write(&window));
}

#[test]
fn a_band_that_is_not_there_is_pointed_out() {
    let (_folder, mut window) = open_two_for_export();
    use_tool(&mut window, "above", "Calculate");
    type_formula(&mut window, "above@3");
    window.get_by_label("the formula is wrong at character 1: above has no band 3");
    assert!(!can_write(&window));
}

#[test]
fn buttons_put_functions_around_the_cursor() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("photo.tif");
    test_files::write_multispectral(&path);
    let mut window = open(&[&path]);
    use_tool(&mut window, "photo", "Calculate");
    click(&mut window, "Functions");
    click(&mut window, "max(a, b, ...)");
    click(&mut window, "Use the values of photo");
    window.get_by_label_contains("Band 4").click();
    window.run_steps(4);
    type_formula(&mut window, ", 2");
    wait(&mut window, "what will be made", is_quiet);
    let text = "max(\"photo@4\", 2)";
    assert_eq!(app(&mut window).analysing.computing.formula(), text);
    assert!(can_write(&window));
}

#[test]
fn layers_with_the_same_name_can_be_told_apart_in_a_formula() {
    let folder = tempfile::tempdir().unwrap();
    let mut files = Vec::new();
    for (index, value) in [7_u8, 5].into_iter().enumerate() {
        let place = folder.path().join(index.to_string());
        fs::create_dir(&place).unwrap();
        files.push(place.join("dem.tif"));
        test_files::write_numbers(&files[index], (3, 1), &[value; 3]);
    }
    let mut window = open(&[&files[0], &files[1]]);
    // The second file is on top.
    app(&mut window).panels[ANALYSE].is_open = true;
    window.run_steps(2);
    choose(&mut window, "Tool:", "Calculate");
    click(&mut window, "Use the values of dem (2)");
    type_formula(&mut window, " - ");
    click(&mut window, "Use the values of dem");
    wait(&mut window, "what will be made", is_quiet);
    let result = folder.path().join("difference.tif");
    make(&mut window, Maker::Analysis, &result);
    assert_eq!(stored(&result), [2.0; 3]);
}

#[test]
fn a_layer_that_cannot_be_read_does_not_spoil_a_formula_without_it() {
    let (folder, mut window) = open_two_for_export();
    use_tool(&mut window, "above", "Calculate");
    let above = app(&mut window).map.layers()[0].id();
    app(&mut window).reader.set_source(above, None);
    wait(&mut window, "the file to be closed", |app| {
        app.reader.closer().close(above, Duration::ZERO)
    });
    fs::remove_file(folder.path().join("above.tif")).unwrap();
    type_formula(&mut window, "below * 3");
    let result = folder.path().join("thrice.tif");
    make(&mut window, Maker::Analysis, &result);
    assert_eq!(three_pixels(&result, 1), [30.0; 3]);
    // And one that needs it says why it cannot be done.
    type_formula(&mut window, " + above");
    window.get_by_label_contains("above.tif");
    assert!(!can_write(&window));
}

#[test]
fn typed_rows_give_values_new_ones() {
    let (folder, path) = file(|path| test_files::write_numbers(path, (4, 1), &[5_i16, 10, 15, 99]));
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Reclassify");
    window.get_by_label("Row 1 is empty.");
    assert!(!can_write(&window));
    write_in(&mut window, "Up to in row 1", "10");
    write_in(&mut window, "New value in row 1", "1");
    click(&mut window, "Add a row");
    // It begins where the last one ends.
    write_in(&mut window, "Up to in row 2", "2O");
    window.get_by_label("\"2O\" in row 2 is not a number.");
    assert!(!can_write(&window));
    write_in(&mut window, "Up to in row 2", "20");
    write_in(&mut window, "New value in row 2", "2");
    let result = folder.path().join("others.tif");
    make(&mut window, Maker::Analysis, &result);
    assert_eq!(stored(&result), [1.0, 2.0, 2.0, 99.0]);

    choose(&mut window, "Others:", "Become no data");
    click(&mut window, "Remove row 2");
    wait(&mut window, "what will be made", is_quiet);
    // The result is on top now, and the layer stays chosen.
    let result = folder.path().join("classes.tif");
    make(&mut window, Maker::Analysis, &result);
    assert_eq!(stored(&result)[0], 1.0);
    assert!(info(&result).has_mask);
}

#[test]
fn the_rows_of_a_file_or_of_the_classes_of_a_layer_fill_the_table() {
    let (folder, path) = file(|path| {
        test_files::write(path, "ZSTD");
        test_files::describe_band(path);
    });
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Reclassify");
    let table = folder.path().join("table.csv");
    fs::write(&table, "from,to,new\n-20,0,1\n0,,2\n").unwrap();
    let context = window.ctx.clone();
    let chosen = table.clone();
    app(&mut window).read_table(&context, move || Ok(vec![chosen]));
    wait(&mut window, "the table", is_quiet);
    let rows = app(&mut window).analysing.computing.rows().to_vec();
    assert_eq!(rows, [["-20", "0", "1"], ["0", "", "2"]]);
    assert!(can_write(&window));

    // One that makes no sense leaves the table as it is.
    fs::write(&table, "from,to,new\n-20,zero,1\n").unwrap();
    let context = window.ctx.clone();
    app(&mut window).read_table(&context, move || Ok(vec![table]));
    wait(&mut window, "the answer", is_quiet);
    window.get_by_label_contains("cannot use the table in");
    assert_eq!(app(&mut window).analysing.computing.rows(), rows);

    let button = window.get_by_label("Take the classes of the layer");
    assert!(button.accesskit_node().is_disabled());
    open_panel(&mut window, "map", "Style");
    choose(&mut window, "Show as:", "Classes");
    type_number(&mut window, "Classes:", "2");
    click(&mut window, "Take the classes of the layer");
    wait(&mut window, "what will be made", is_quiet);
    // The middle of 0 to 572.5, in tenths above -20.
    let rows = app(&mut window).analysing.computing.rows().to_vec();
    assert_eq!(rows, [["", "8.625", "1"], ["8.625", "", "2"]]);
}

#[test]
fn small_patches_are_removed_from_a_layer() {
    let mut codes = [3_u8; 36];
    // A patch of two pixels, and one that touches it by a corner.
    (codes[7], codes[8], codes[15]) = (9, 9, 9);
    let (folder, path) = file(|path| test_files::write_numbers(path, (6, 6), &codes));
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Remove small patches");
    write_in(&mut window, "Keep from:", "two");
    window.get_by_label("The size from which on patches stay has to be a whole number.");
    assert!(!can_write(&window));
    write_in(&mut window, "Keep from:", "3");
    click(&mut window, "Corners connect pixels too");
    wait(&mut window, "what will be made", is_quiet);
    let result = folder.path().join("connected.tif");
    make(&mut window, Maker::Analysis, &result);
    assert_eq!(stored(&result), codes.map(f64::from));
    click(&mut window, "Corners connect pixels too");
    wait(&mut window, "what will be made", is_quiet);
    let result = folder.path().join("cleaned.tif");
    make(&mut window, Maker::Analysis, &result);
    assert_eq!(stored(&result), [3.0; 36]);
}

#[test]
fn a_drawn_area_is_kept_of_what_is_calculated() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Calculate");
    type_formula(&mut window, "map * 2");
    click(&mut window, "Area, pixels and storage");
    choose(&mut window, "Keep:", "A drawn rectangle");
    assert!(app(&mut window).analysing.area().is_some());
    window.get_by_label("Draw it on the map first");
    let one = click_map(&mut window, 60.0, 50.0);
    let other = click_map(&mut window, -40.0, -30.0);
    wait(&mut window, "what will be made", is_quiet);
    let result = folder.path().join("result.tif");
    make(&mut window, Maker::Analysis, &result);
    let place = info(&result).placement.unwrap();
    assert!((place.west - other.0).abs() <= 10.0 && (place.east - one.0).abs() <= 10.0);
    assert!((place.south - one.1).abs() <= 10.0 && (place.north - other.1).abs() <= 10.0);

    // Clicks belong to one drawing at a time, and to none once another tool is chosen.
    click(&mut window, "Draw again");
    assert!(app(&mut window).analysing.computing.making.is_drawing());
    open_panel(&mut window, "map", "Export");
    let is_drawing = |window: &mut Window| {
        let app = app(window);
        let makings = [&app.exporting.making, &app.analysing.computing.making];
        makings.map(Making::is_drawing)
    };
    // The panel that opened moves what lies beside it until it is filled in.
    wait(&mut window, "the panel", is_quiet);
    // Both panels have such a list now.
    click(&mut window, "Close the panel Analyse");
    assert_eq!(is_drawing(&mut window), [false, false]);
    choose(&mut window, "Keep:", "A drawn rectangle");
    open_panel(&mut window, "map", "Analyse");
    assert_eq!(is_drawing(&mut window), [true, false]);
    click(&mut window, "Draw again");
    assert_eq!(is_drawing(&mut window), [false, true]);
    click(&mut window, "Close the panel Export");
    from_menu(&mut window, "Measure on the map", "Measure length");
    assert_eq!(is_drawing(&mut window), [false, false]);
    click(&mut window, "Draw again");
    choose(&mut window, "Tool:", "Histogram");
    assert!(!app(&mut window).analysing.computing.making.is_drawing());
}

#[test]
fn a_calculation_that_is_stopped_or_cut_off_by_closing_leaves_no_trace() {
    let (folder, path) = file(test_files::write_survey);
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Calculate");
    type_formula(&mut window, "map + 1");
    let before = names(&folder);
    for is_closing in [false, true] {
        let context = window.ctx.clone();
        let order = app(&mut window).order_for(Maker::Analysis).unwrap();
        let result = folder.path().join("result.tif");
        app(&mut window).write(Maker::Analysis, order, &context, move || Ok(Some(result)));
        wait(&mut window, "the first pixels", |app| {
            (app.analysing.computing.making.writing.as_ref())
                .is_some_and(|writing| writing.progress.done() > 0.0)
        });
        match is_closing {
            true => app(&mut window).close(),
            false => {
                window.get_by_label("Calculating from map.tif");
                click(&mut window, "Stop writing");
                wait(&mut window, "the end", is_quiet);
                assert!(app(&mut window).messages.is_empty());
            }
        }
        assert_eq!(names(&folder), before);
    }
}

#[test]
fn the_panel_for_charts_is_open_while_a_tool_has_one() {
    let (_folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    let has_chart = |window: &Window| {
        let close = window.query_by_label("Close the panel Chart");
        close.is_some()
    };
    analyse(&mut window, "map");
    assert!(has_chart(&window));
    choose(&mut window, "Tool:", "Calculate");
    assert!(!has_chart(&window));
    choose(&mut window, "Tool:", "Profile along a line");
    assert!(has_chart(&window));
}

pub(super) fn hills() -> (TempDir, PathBuf) {
    let corner = (500_000.0, 4_983_000.0);
    file(|path| test_files::write_hills(path, 32631, corner, (10.0, -10.0)))
}

#[test]
fn the_terrain_of_a_layer_becomes_a_layer() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Terrain");
    let mut results = Vec::new();
    let mut write = |window: &mut Window, name: &str| {
        wait(window, "what will be made", is_quiet);
        let result = folder.path().join(format!("{name}.tif"));
        make(window, Maker::Analysis, &result);
        results.push(stored(&result));
        assert_eq!(layers(window)[0], name);
    };
    write(&mut window, "degrees");
    click(&mut window, "In percent");
    write(&mut window, "percent");
    choose(&mut window, "Find:", "Hillshade");
    write(&mut window, "usual light");
    type_number(&mut window, "At height:", "90");
    type_number(&mut window, "Heights:", "0");
    // What is chosen for the light stays when something else is looked at.
    choose(&mut window, "Find:", "Roughness");
    choose(&mut window, "Find:", "Hillshade");
    write(&mut window, "from above");
    let [degrees, percent, usual, above] = &results[..] else {
        unreachable!()
    };
    for (degrees, percent) in degrees.iter().zip(percent) {
        let expected = degrees.to_radians().tan() * 100.0;
        assert!((percent - expected).abs() < 0.001 * expected.max(1.0));
    }
    assert!(usual.iter().any(|it| *it < 200.0));
    assert!(above.iter().all(|it| *it == 255.0));
}

#[test]
fn a_layer_is_written_in_the_colours_it_has_on_the_map() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Colours of the style");
    window.get_by_label("300 x 200 pixels of 10, 4 bands. 240.0 KB before compression.");
    let result = folder.path().join("grey.tif");
    make(&mut window, Maker::Analysis, &result);
    let is_grey = |pixel: &[f64]| pixel[0] == pixel[1];
    let pixels = |path: &Path| {
        let raster = geotiffy_core::Raster::open(path).unwrap();
        [(0, 0), (150, 90), (299, 199)].map(|(x, y)| {
            let window = geotiffy_core::Window {
                x,
                y,
                width: 1,
                height: 1,
            };
            [1, 2].map(|band| raster.read(band, window, 1, 1).unwrap()[0])
        })
    };
    assert!(pixels(&result).iter().all(|pixel| is_grey(pixel)));

    let layer = app(&mut window).map.layers()[1].id();
    let mut style = app(&mut window).style(layer).unwrap().clone();
    let Colours::Ramp { ramp, .. } = &mut style.colours else {
        panic!("{style:?}");
    };
    *ramp = geotiffy_core::Ramp::named("viridis").unwrap();
    app(&mut window).change_style(layer, style);
    wait(&mut window, "the style", is_quiet);
    let result = folder.path().join("colours.tif");
    make(&mut window, Maker::Analysis, &result);
    assert!(!pixels(&result).iter().any(|pixel| is_grey(pixel)));
}

#[test]
fn contours_are_written_to_a_file_of_lines_and_counted() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Contours");
    // The values go over some 250 metres, so a line every 10 or 20 suits.
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("Lines over 300 x 200 pixels of 10.");
    assert!(can_write(&window));
    write_in(&mut window, "Every:", "0");
    window.get_by_label("The height from one line to the next has to be more than 0.");
    assert!(!can_write(&window));
    write_in(&mut window, "Every:", "50");
    write_in(&mut window, "From:", "-10");
    choose(&mut window, "File:", "Shapefile");
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "map-contours.shp");
    // The ending is added to a name without one.
    make(&mut window, Maker::Analysis, &folder.path().join("lines"));
    let lines = folder.path().join("lines.shp");
    let (found, _) = test_files::read_lines(&lines);
    let heights: Vec<f64> = found.iter().map(|line| line.height.unwrap()).collect();
    assert!(heights.iter().all(|height| (height + 10.0) % 50.0 == 0.0));
    let text = format!(
        "Wrote {} lines from -60 to 140 to {}.",
        found.len(),
        lines.display()
    );
    window.get_by_label(&text);
    // The lines are a layer of the map now.
    wait(&mut window, "the lines", is_quiet);
    assert_eq!(layers(&mut window), ["lines", "map"]);
    // So their file is not written over.
    make(&mut window, Maker::Analysis, &lines);
    window.get_by_label_contains("is shown as the layer lines");

    choose(&mut window, "Lines:", "At typed heights");
    window.get_by_label("Type the heights of the lines.");
    write_in(&mut window, "Heights:", "20; x");
    window.get_by_label("\"x\" is not a number.");
    assert!(!can_write(&window));
    write_in(&mut window, "Heights:", "20; 30.5 -10");
    choose(&mut window, "File:", "DXF, for CAD");
    let drawing = folder.path().join("lines.dxf");
    make(&mut window, Maker::Analysis, &drawing);
    let mut heights: Vec<f64> = (test_files::read_lines(&drawing).0.iter())
        .map(|line| line.points[0].2)
        .collect();
    heights.sort_by(f64::total_cmp);
    heights.dedup();
    assert_eq!(heights, [-10.0, 20.0, 30.5]);

    // A GeoPackage holds the lines as its only layer, which is on the map without a question.
    wait(&mut window, "the drawing", is_quiet);
    choose(&mut window, "File:", "GeoPackage");
    window.get_by_label_contains("with the lines as its layer \"contours\"");
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "map-contours.gpkg");
    make(&mut window, Maker::Analysis, &folder.path().join("packed"));
    let packed = folder.path().join("packed.gpkg");
    let drawn = test_files::read_lines(&drawing).0.len();
    assert_eq!(test_files::read_lines(&packed).0.len(), drawn);
    wait(&mut window, "the layer", is_quiet);
    assert!(app(&mut window).layers_dialog.is_none());
    assert_eq!(layers(&mut window), ["contours", "lines", "lines", "map"]);
}

#[test]
fn contours_can_mark_every_fifth_line_and_leave_out_small_rings() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Contours");
    wait(&mut window, "what will be made", is_quiet);
    write_in(&mut window, "Every:", "10");
    write_in(&mut window, "From:", "0");
    choose(&mut window, "File:", "GeoPackage");
    let all = folder.path().join("all.gpkg");
    make(&mut window, Maker::Analysis, &all);
    let every = test_files::read_lines(&all).0;
    assert!(every.iter().all(|line| line.index.is_none()));
    wait(&mut window, "the layer", is_quiet);

    tick(&mut window, "Mark every fifth line");
    for wrong in ["x", "0"] {
        write_in(&mut window, "Leave out rings shorter than:", wrong);
        window.get_by_label("The length of the shortest ring has to be a number above 0.");
        assert!(!can_write(&window), "{wrong}");
    }
    write_in(&mut window, "Leave out rings shorter than:", "400");
    let kept = folder.path().join("kept.gpkg");
    make(&mut window, Maker::Analysis, &kept);
    let lines = test_files::read_lines(&kept).0;
    assert!(lines.len() < every.len());
    for line in &lines {
        let height = line.height.unwrap();
        assert_eq!(
            line.index,
            Some(i64::from(height % 50.0 == 0.0)),
            "{height}"
        );
    }
    assert!(lines.iter().any(|line| line.index == Some(1)));
    let heights = lines.iter().map(|line| line.height.unwrap() as i64);
    let (lowest, highest) = (heights.clone().min().unwrap(), heights.max().unwrap());
    window.get_by_label(&format!(
        "Wrote {} lines from {lowest} to {highest} to {}. {} rings were shorter than the shortest to keep, and left out.",
        lines.len(),
        kept.display(),
        every.len() - lines.len()
    ));
}

#[test]
fn polygons_are_written_around_values_and_become_a_layer() {
    let folder = tempfile::tempdir().unwrap();
    // Two halves, and a speck of one pixel.
    let path = folder.path().join("codes.tif");
    test_files::write_codes(&path, 60, 10);
    let mut window = open(&[&path]);
    use_tool(&mut window, "codes", "Polygons");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("Polygons over 60 x 10 pixels of 10.");
    window.get_by_label_contains("with the polygons as its layer \"polygons\"");
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "codes-polygons.gpkg");
    make(&mut window, Maker::Analysis, &folder.path().join("all"));
    let all = folder.path().join("all.gpkg");
    let (found, _) = test_files::read_polygons(&all);
    let mut values: Vec<i64> = found.iter().map(|polygon| polygon.value).collect();
    values.sort();
    values.dedup();
    assert_eq!(values, [10, 30, 77]);
    window.get_by_label(&format!(
        "Wrote {} polygons to {}.",
        found.len(),
        all.display()
    ));
    wait(&mut window, "the layer", is_quiet);
    assert_eq!(layers(&mut window), ["polygons", "codes"]);

    write_in(&mut window, "Leave out smaller than:", "x");
    window.get_by_label_contains("has to be a whole number of pixels");
    assert!(!can_write(&window));
    write_in(&mut window, "Leave out smaller than:", "2");
    choose(&mut window, "File:", "Shapefile");
    let large = folder.path().join("large.shp");
    make(&mut window, Maker::Analysis, &large);
    assert_eq!(test_files::read_polygons(&large).0.len(), found.len() - 1);
    window.get_by_label_contains("1 polygon of fewer than 2 pixels was left out.");
}

#[test]
fn what_is_not_ground_is_marked_in_a_new_layer_of_one_colour() {
    // Ground that rises 2 m in 100, and on it a building 20 m square and 8 m high.
    let building =
        |column: usize, row: usize| (40..60).contains(&column) && (30..50).contains(&row);
    let (folder, path) = file(|path| {
        test_files::write_surface(path, (100, 80), 1.0, |column, row| {
            0.02 * column as f32 + if building(column, row) { 8.0 } else { 0.0 }
        });
    });
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "What is not ground");
    write_in(&mut window, "Widest building or tree:", "wide");
    window.get_by_label("The widest building or tree has to be a number.");
    assert!(!can_write(&window));
    write_in(&mut window, "Widest building or tree:", "0");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("the widest thing on the ground has to be a number above 0");
    assert!(!can_write(&window));
    write_in(&mut window, "Widest building or tree:", "36");
    wait(&mut window, "what will be made", is_quiet);
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "map-not-ground.tif");
    let mask = folder.path().join("mask.tif");
    make(&mut window, Maker::Analysis, &mask);
    let marked = stored(&mask).iter().filter(|&&value| value == 1.0).count();
    assert!((380..=400).contains(&marked), "{marked} pixels marked");
    assert_eq!(layers(&mut window), ["mask", "map"]);
    assert!(matches!(style(&mut window, 0).colours, Colours::Values(_)));

    // Each setting reaches the engine, as the record of the file says.
    write_in(&mut window, "Ground slopes up to:", "30");
    write_in(&mut window, "Higher than the ground by:", "3");
    click(&mut window, "Area, cells and storage");
    write_in(&mut window, "Cells of:", "2");
    write_in(&mut window, "The slope adds:", "0.5");
    let mut order = app(&mut window).order_for(Maker::Analysis).unwrap();
    order.record = true;
    let other = folder.path().join("other.tif");
    let result = other.clone();
    let context = window.ctx.clone();
    app(&mut window).write(Maker::Analysis, order, &context, move || Ok(Some(result)));
    wait(&mut window, "the new file", is_quiet);
    let raster = geotiffy_core::Raster::open(&other).unwrap();
    let record = raster.made_by().unwrap().text();
    let said = "wider than 36 m is ground, which slopes up to 30 %, 3 m above it and 0.5 times its slope, on cells of 2 m";
    assert!(record.contains(said), "{record}");

    // Nothing is 10 m above the ground.
    write_in(&mut window, "Higher than the ground by:", "10");
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    let none = folder.path().join("none.tif");
    let result = none.clone();
    app(&mut window).write(Maker::Analysis, order, &context, move || Ok(Some(result)));
    wait(&mut window, "the new file", is_quiet);
    assert!(!none.exists());
    window.get_by_label_contains("nothing stands out from the ground: allow less height above it");
}

#[test]
fn a_survey_is_lined_up_with_another_and_its_heights_brought_onto_unchanged_ground() {
    let folder = tempfile::tempdir().unwrap();
    // From 30 to 270 metres east and north of the corner of the mounds.
    let (east, north) = test_files::GROUND_CORNER;
    let before = folder.path().join("before.tif");
    let corner = (east + 30.0, north + 270.0);
    test_files::write_ground(&before, corner, 1.0, (240, 240), (0.0, 0.0), |_, _| 0.0);
    // It says it lies 3 metres east and 2 south of where its pixels were taken, and it is 0.8 higher.
    let after = folder.path().join("after.tif");
    let corner = (east + 40.0, north + 260.0);
    test_files::write_ground(&after, corner, 1.0, (220, 220), (3.0, -2.0), |_, _| 0.8);
    let mut window = open(&[&before, &after]);
    use_tool(&mut window, "after", "Line up");
    wait(&mut window, "the shift", is_quiet);
    window.get_by_label_contains("To be moved 3.0");
    window.get_by_label_contains("m west and 2.0");
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "after-lined-up.tif");

    choose(&mut window, "Unchanged ground:", "Drawn outlines");
    assert!(app(&mut window).analysing.is_drawing());
    assert!(!can_write(&window));
    for (x, y) in [(-40.0, -40.0), (40.0, -40.0), (40.0, 40.0), (-40.0, 40.0)] {
        click_map(&mut window, x, y);
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "the shift", is_quiet);
    let result = folder.path().join("moved.tif");
    make(&mut window, Maker::Analysis, &result);
    window.get_by_label_contains(&format!("Wrote {}. Moved 3.0", result.display()));
    window.get_by_label_contains("Lowered by 0.800: it lay that much higher on");
    let raster = geotiffy_core::Raster::open(&result).unwrap();
    let placement = raster.info().placement.unwrap();
    // Where the pixels were taken.
    assert!(
        (placement.west - (corner.0 - 3.0)).abs() < 0.1,
        "{placement:?}"
    );
    assert!(
        (placement.north - (corner.1 + 2.0)).abs() < 0.1,
        "{placement:?}"
    );
    // The same pixels, 0.8 lower.
    let middle = geotiffy_core::Window {
        x: 110,
        y: 110,
        width: 1,
        height: 1,
    };
    let of = |path: &Path| {
        geotiffy_core::Raster::open(path)
            .unwrap()
            .read(1, middle, 1, 1)
            .unwrap()[0]
    };
    assert!((of(&after) - of(&result) - 0.8).abs() < 1e-4);
    wait(&mut window, "the layer", is_quiet);
    assert_eq!(layers(&mut window)[0], "moved");
}

#[test]
fn cut_and_fill_between_two_surveys_is_measured_shown_on_the_map_and_numbered() {
    let folder = tempfile::tempdir().unwrap();
    // From 30 to 270 metres east and north of the corner of the mounds, in pixels of 2 metres.
    let (east, north) = test_files::GROUND_CORNER;
    let corner = (east + 30.0, north + 270.0);
    let before = folder.path().join("may.tif");
    test_files::write_ground(&before, corner, 2.0, (120, 120), (0.0, 0.0), |_, _| 0.0);
    // A heap of 2 metres, 40 metres square, and a pit of 1, 20 metres square.
    let change = |x: f64, y: f64| match (x, y) {
        _ if (100.0..140.0).contains(&x) && (200.0..240.0).contains(&y) => 2.0,
        _ if (60.0..80.0).contains(&x) && (60.0..80.0).contains(&y) => -1.0,
        _ => 0.0,
    };
    let after = folder.path().join("june.tif");
    test_files::write_ground(&after, corner, 2.0, (120, 120), (0.0, 0.0), change);
    // Placed 3 metres east and 2 south of where its pixels were taken.
    let shifted = folder.path().join("shifted.tif");
    test_files::write_ground(&shifted, corner, 2.0, (120, 120), (3.0, -2.0), |_, _| 0.0);
    let mut window = open(&[&shifted, &before, &after]);
    use_tool(&mut window, "june", "Cut and fill");
    choose(&mut window, "Before:", "may");
    write_in(&mut window, "Ignore changes smaller than:", "0.01");
    click(&mut window, "Measure");
    wait(&mut window, "the change", is_quiet);
    window.get_by_label("Cut and fill of june since may");
    assert!(window.query_by_label_contains("look shifted").is_none());
    let open_raster = |path: &Path| geotiffy_core::Raster::open(path).unwrap();
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let found = (open_raster(&after))
        .cut_and_fill(1, &open_raster(&before), 1, 0.01, &mut go_on)
        .unwrap();
    // 400 pixels raised by 2, and 100 lowered by 1, on a little more than 4 square metres each.
    assert!((found.fill / 3200.0 - 1.0).abs() < 0.01, "{found:?}");
    assert!((found.cut / 400.0 - 1.0).abs() < 0.01, "{found:?}");
    let csv = save_sums(&mut window, &folder.path().join("change.csv"));
    assert_eq!(csv.trim_start_matches('\u{feff}'), found.table().csv());

    click(&mut window, "Show the change on the map");
    wait(&mut window, "the live layer", is_quiet);
    assert_eq!(layers(&mut window)[0], "Change since may");
    window.get_by_label("Worked out from june, may");
    let app_now = app(&mut window);
    let LayerData::Raster(raster) = &app_now.map.layers()[0].data else {
        panic!("not a raster")
    };
    let geotiffy_core::Colours::Ramp { channel, .. } = &raster.style.colours else {
        panic!("not in a ramp")
    };
    let range = channel.range.unwrap();
    assert!((range.low() + 2.0).abs() < 1e-3 && (range.high() - 2.0).abs() < 1e-3);
    let layer = app_now.map.layers()[0].id();
    let (_in_use, live) = app_now.shown[&layer].file.open().unwrap();
    let whole = geotiffy_core::Window {
        x: 0,
        y: 0,
        width: 120,
        height: 120,
    };
    let values = live.read(1, whole, 120, 120).unwrap();
    // The ignored changes have no data: on the map, they are see-through.
    let at = |column: usize, row: usize| values[row * 120 + column];
    assert!((at(45, 20) - 2.0).abs() < 1e-3, "{}", at(45, 20));
    assert!((at(20, 100) + 1.0).abs() < 1e-3, "{}", at(20, 100));
    assert!(at(5, 5).is_nan(), "{}", at(5, 5));

    write_in(&mut window, "Smallest area:", "5");
    wait(&mut window, "what will be made", is_quiet);
    assert!(is_enabled(&window, "Write the areas"));
    let context = window.ctx.clone();
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "june-changes.gpkg");
    let result = folder.path().join("changes.gpkg");
    let chosen = result.clone();
    app(&mut window).write(Maker::Analysis, order, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the areas", is_quiet);
    window.get_by_label_contains(&format!(
        "Wrote 2 areas of cut and fill to {}",
        result.display()
    ));
    window.get_by_label("Areas of cut and fill of june since may");
    assert_eq!(layers(&mut window)[0], "areas");
    let app_now = app(&mut window);
    let LayerData::Vector(areas) = &app_now.map.layers()[0].data else {
        panic!("not a vector")
    };
    assert!(
        matches!(&areas.style.colours, geotiffy_core::ColourBy::Values { column, .. } if column == "change")
    );
    assert!(areas.style.label.is_some());
    let written = test_files::read_changed_areas(&result);
    assert_eq!(written.len(), 2);
    // The heap is the first, and the map goes there.
    // The table scrolls on its own, so the panel is scrolled to what lies below it.
    window.get_by_label("Close the numbers").scroll_to_me();
    window.run_steps(4);
    (window.get_by_role_and_label(egui::Role::Link, "1")).click();
    window.run_steps(4);
    let view = app(&mut window).here.view.unwrap();
    let heap = (east + 120.0, north + 220.0);
    assert!(
        (view.centre.0 - heap.0).abs() < 1.0 && (view.centre.1 - heap.1).abs() < 1.0,
        "{:?}",
        view.centre
    );

    // The same ground, placed wrongly.
    choose(&mut window, "Before:", "shifted");
    click(&mut window, "Measure");
    wait(&mut window, "the change", is_quiet);
    window.get_by_label_contains("The surveys look shifted. ");
    window.get_by_label("The surveys look shifted: see the panel Results.");
}

#[test]
fn contours_in_a_drawing_lie_on_their_raster_also_on_a_map_in_another_system() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let context = window.ctx.clone();
    app(&mut window).change_crs(Crs::from_epsg(4326).unwrap(), &context);
    wait(&mut window, "the places", is_quiet);
    use_tool(&mut window, "map", "Contours");
    wait(&mut window, "what will be made", is_quiet);
    write_in(&mut window, "Every:", "50");
    choose(&mut window, "File:", "DXF, for CAD");
    // A drawing names no coordinate system. Its numbers are those of the raster, in metres.
    make(
        &mut window,
        Maker::Analysis,
        &folder.path().join("lines.dxf"),
    );
    wait(&mut window, "the lines", is_quiet);
    assert_eq!(layers(&mut window), ["lines", "map"]);
    let app = app(&mut window);
    let lines = app.map.layers()[0].id();
    let LayerData::Vector(vector) = &app.map.layers()[0].data else {
        panic!("not a vector")
    };
    assert_eq!(vector.assumed.as_ref().unwrap().epsg, Some(32631));
    let (lines, raster) = (app.vector_extent(lines).unwrap(), app.everything().unwrap());
    assert!(lines.west >= raster.west - 0.01 && lines.east <= raster.east + 0.01);
    assert!(lines.west < 4.0, "in degrees, as the map is: {lines:?}");
}

/// What was chosen for one file must not cut another one without a word.
#[test]
fn contours_begin_with_the_whole_layer() {
    let (folder, path) = hills();
    let other = folder.path().join("other.tif");
    fs::copy(&path, &other).unwrap();
    let mut window = open(&[&other, &path]);
    use_tool(&mut window, "map", "Terrain");
    click(&mut window, "Area, pixels and storage");
    window.run_steps(30);
    choose(&mut window, "Keep:", "Typed limits");
    write_in(&mut window, "East:", "500100");
    choose(&mut window, "Tool:", "Contours");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("Lines over 300 x 200 pixels of 10.");
    choose(&mut window, "Keep:", "Typed limits");
    write_in(&mut window, "East:", "500100");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("Lines over 10 x 200 pixels of 10.");
    choose(&mut window, "Layer:", "other");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("Lines over 300 x 200 pixels of 10.");
}

#[test]
fn files_beside_a_new_shapefile_are_not_replaced_unasked() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let table = folder.path().join("lines.dbf");
    fs::write(&table, "another table").unwrap();
    use_tool(&mut window, "map", "Contours");
    choose(&mut window, "File:", "Shapefile");
    let lines = folder.path().join("lines.shp");
    make(&mut window, Maker::Analysis, &lines);
    window.get_by_label_contains("lines.dbf exists already");
    assert!(!lines.exists());
    assert_eq!(fs::read(&table).unwrap(), b"another table");
    // Once the dialog has asked about the Shapefile itself, its other files go with it.
    fs::write(&lines, "an old one").unwrap();
    make(&mut window, Maker::Analysis, &lines);
    window.get_by_label_contains("Wrote ");
    assert!(!test_files::read_lines(&lines).0.is_empty());
}

/// What the button in "Results" would save, saved without a dialog.
pub(super) fn save_sums(window: &mut Window, result: &Path) -> String {
    let context = window.ctx.clone();
    let app_now = app(window);
    let rasters = candidates(&app_now.map, &app_now.shown, app_now.ground.layer());
    let Some(Action::SaveTable { table, sources, .. }) = app_now.analysing.summing.table() else {
        panic!("there is nothing to save");
    };
    assert!(
        sources
            .iter()
            .all(|file| rasters.iter().any(|it| it.source.file.path() == *file))
    );
    let chosen = result.to_owned();
    app(window).write_table(*table, sources, &context, move || Ok(Some(chosen)));
    wait(window, "the table", is_quiet);
    fs::read_to_string(result).unwrap()
}

#[test]
fn zones_are_the_polygons_of_a_file_or_the_values_of_a_layer() {
    let (folder, path) = hills();
    let codes = folder.path().join("codes.tif");
    test_files::write_codes(&codes, 300, 200);
    let mut window = open(&[&codes, &path]);
    use_tool(&mut window, "map", "Zones");
    window.get_by_label("Choose a file with polygons");
    assert!(!is_enabled(&window, "Sum up"));

    let areas = folder.path().join("areas.geojson");
    let square = |name: &str, west: f64| {
        let (east, south, north) = (west + 0.002, 44.99, 44.992);
        format!(
            r#"{{"type": "Feature", "properties": {{"field": "{name}"}}, "geometry": {{"type": "Polygon",
                "coordinates": [[[{west}, {south}], [{east}, {south}], [{east}, {north}], [{west}, {north}], [{west}, {south}]]]}}}}"#
        )
    };
    let features = [square("Upper field", 3.01), square("Lower field", 3.02)].join(",");
    let text = format!(r#"{{"type": "FeatureCollection", "features": [{features}]}}"#);
    fs::write(&areas, text).unwrap();
    let context = window.ctx.clone();
    let load = areas.clone();
    let job = Job::start(&context, move || ChosenFile::of(&load).map(Some));
    app(&mut window).choosing_polygons = Some((PolygonsFor::Summing, job));
    wait(&mut window, "the polygons", is_quiet);
    window.get_by_label("areas.geojson");
    choose(&mut window, "Names:", "field");
    // Another file may not have that column.
    let other = folder.path().join("other.geojson");
    fs::write(
        &other,
        fs::read_to_string(&areas)
            .unwrap()
            .replace("field\"", "owner\""),
    )
    .unwrap();
    for (file, names) in [(&other, "Their numbers"), (&areas, "field")] {
        let polygons = Polygons::load(file, None).unwrap();
        app(&mut window).analysing.summing.polygons().file = Some(polygons);
        window.run_steps(2);
        let list = window.get_by_role_and_label(egui::Role::ComboBox, "Names:");
        assert_eq!(
            list.accesskit_node().value().as_deref(),
            Some("Their numbers"),
            "{names}"
        );
        choose(&mut window, "Names:", names);
    }
    click(&mut window, "Sum up");
    wait(&mut window, "the numbers", is_quiet);
    window.get_by_label("Zones of map");
    window.get_by_label("Upper field");
    let csv = save_sums(&mut window, &folder.path().join("zones.csv"));
    assert_eq!(csv.lines().count(), 3);
    assert!(csv.lines().nth(2).unwrap().starts_with("Lower field,"));
    window.get_by_label("Save the zones as CSV");

    choose(&mut window, "Zones:", "The values of a layer");
    // The only other layer is the one that is offered.
    window.get_by_role_and_label(egui::Role::ComboBox, "Their layer:");
    click(&mut window, "Sum up");
    wait(&mut window, "the numbers", is_quiet);
    for pixels in ["30199", "29800"] {
        window.get_by_label(pixels);
    }
    let csv = save_sums(&mut window, &folder.path().join("classes.csv"));
    let zones: Vec<_> = csv.lines().map(|row| row.split(',').next()).collect();
    assert_eq!(zones[1..], [Some("10"), Some("30"), Some("77")]);
    // They are gone when the layer with the zones is.
    click(&mut window, "More for codes");
    click(&mut window, "Remove from the map");
    window.run_steps(2);
    assert!(window.query_by_label("30199").is_none());
    window.get_by_label("There is no other layer: open the other file too");
    assert!(!is_enabled(&window, "Sum up"));
}

#[test]
fn zones_of_whole_numbers_give_the_area_of_each_value_in_each() {
    let folder = tempfile::tempdir().unwrap();
    let codes = folder.path().join("codes.tif");
    // 10 in the left half and 30 in the right, from column 151.
    test_files::write_codes(&codes, 300, 200);
    let fields = folder.path().join("fields.geojson");
    write_fields(
        &fields,
        &[
            ("Upper field", 10.0, 10.0, 20.0),
            ("Across", 140.0, 100.0, 20.0),
        ],
    );
    let mut window = open(&[&codes, &fields]);
    use_tool(&mut window, "codes", "Zones");
    choose(&mut window, "Zones:", "The polygons of a layer");
    wait(&mut window, "the polygons", is_quiet);
    choose(&mut window, "Names:", "field");
    click(&mut window, "Sum up");
    wait(&mut window, "the numbers", is_quiet);
    window.get_by_label("Area of each value");
    window.get_by_label("45.00 %");

    let context = window.ctx.clone();
    let Some(Action::SaveTable { table, sources, .. }) =
        app(&mut window).analysing.summing.value_table()
    else {
        panic!("there is nothing to save");
    };
    let csv = folder.path().join("values.csv");
    let chosen = csv.clone();
    app(&mut window).write_table(*table, sources, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the table", is_quiet);
    let saved = fs::read_to_string(&csv).unwrap();
    let mut rows = saved.trim_start_matches('\u{feff}').lines();
    assert_eq!(rows.next(), Some("zone,value,pixels,area,percent"));
    // Areas are on the ground, where UTM stretches the map a little this far from its middle.
    let expected = [
        ("Upper field", "10", "400", 100.0),
        ("Across", "10", "220", 55.0),
        ("Across", "30", "180", 45.0),
    ];
    let rows: Vec<Vec<&str>> = rows.map(|row| row.split(',').collect()).collect();
    assert_eq!(rows.len(), 3);
    for (row, (zone, value, pixels, percent)) in rows.iter().zip(expected) {
        assert_eq!(row[..3], [zone, value, pixels]);
        let area: f64 = row[3].parse().unwrap();
        let square_metres = pixels.parse::<f64>().unwrap() * 100.0;
        assert!((area / square_metres - 1.0).abs() < 2e-3, "{row:?}");
        assert!(
            (row[4].parse::<f64>().unwrap() - percent).abs() < 1e-4,
            "{row:?}"
        );
    }
}

#[test]
fn zones_are_the_polygons_of_a_layer_and_stop_when_it_is_read_again() {
    let (folder, path) = hills();
    let fields = folder.path().join("fields.geojson");
    write_fields(
        &fields,
        &[
            ("Upper field", 10.0, 10.0, 20.0),
            ("Lower field", 10.0, 100.0, 20.0),
        ],
    );
    let mut window = open(&[&path, &fields]);
    assert_eq!(layers(&mut window), ["fields", "map"]);
    use_tool(&mut window, "map", "Zones");
    choose(&mut window, "Zones:", "The polygons of a layer");
    wait(&mut window, "the polygons", is_quiet);
    let list = window.get_by_role_and_label(egui::Role::ComboBox, "Layer:");
    assert_eq!(list.accesskit_node().value().as_deref(), Some("fields"));
    window.get_by_label("1 feature without polygons is left out.");
    choose(&mut window, "Names:", "field");
    click(&mut window, "Sum up");
    wait(&mut window, "the numbers", is_quiet);
    window.get_by_label("Zones of map");
    window.get_by_label("Lower field");
    // Heights have fractions: no value has an area of its own.
    assert!(window.query_by_label("Area of each value").is_none());
    let csv = save_sums(&mut window, &folder.path().join("zones.csv"));
    // As many pixels as each square holds.
    assert_eq!(csv.lines().count(), 3);
    assert!(
        csv.lines().nth(1).unwrap().starts_with("Upper field,400,"),
        "{csv}"
    );

    // A layer read again changes the zones, as a raster read again changes the values.
    write_fields(&fields, &[("Upper field", 10.0, 10.0, 10.0)]);
    click(&mut window, "More for fields");
    click(&mut window, "Reload");
    wait(&mut window, "the file", is_quiet);
    window.get_by_label(
        "The zones cannot be summed up: fields has changed, or is gone. Start again.",
    );
    assert!(window.query_by_label("Zones of map").is_none());
    click(&mut window, "Sum up");
    wait(&mut window, "the numbers", is_quiet);
    let csv = save_sums(&mut window, &folder.path().join("again.csv"));
    assert_eq!(csv.lines().count(), 2);
    assert!(
        csv.lines().nth(1).unwrap().starts_with("Upper field,100,"),
        "{csv}"
    );
}

#[test]
fn a_volume_is_measured_inside_the_polygons_of_a_layer_as_inside_those_of_its_file() {
    let (folder, path) = hills();
    let fields = folder.path().join("fields.geojson");
    write_fields(
        &fields,
        &[
            ("Upper field", 10.0, 10.0, 20.0),
            ("Lower field", 100.0, 60.0, 40.0),
        ],
    );
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Volume");
    choose(&mut window, "Within:", "The polygons of a layer");
    window.get_by_label("There is no layer with polygons on the map");
    assert!(!is_enabled(&window, "Measure"));

    app(&mut window).waiting.push_back(fields.clone());
    wait(&mut window, "the layer", is_quiet);
    window.get_by_label("1 feature without polygons is left out.");
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label("Volume of map");
    let csv = save_sums(&mut window, &folder.path().join("volume.csv"));
    let raster = geotiffy_core::Raster::open(&path).unwrap();
    let outlines = geotiffy_core::Outlines::load(&fields, None, None).unwrap();
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let base = geotiffy_core::Base::Rim(geotiffy_core::Rim::Plane);
    let found = raster
        .volumes(1, Some(&outlines), &base, &mut go_on)
        .unwrap();
    assert_eq!(csv.trim_start_matches('\u{feff}'), found.table().csv());
    assert_eq!(csv.lines().count(), 3, "{csv}");
}

#[test]
fn a_volume_gives_tonnes_from_a_density_and_saves_a_report_of_the_piles() {
    let (folder, path) = hills();
    let fields = folder.path().join("fields.geojson");
    write_fields(
        &fields,
        &[
            ("Upper field", 10.0, 10.0, 20.0),
            ("<b>Lower</b>", 100.0, 60.0, 40.0),
        ],
    );
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Volume");
    choose(&mut window, "Within:", "The polygons of a layer");
    app(&mut window).waiting.push_back(fields.clone());
    wait(&mut window, "the layer", is_quiet);
    choose(&mut window, "Names:", "field");
    write_in(&mut window, "Density:", "heavy");
    window.get_by_label_contains("Type the density as a number more than 0");
    assert!(!is_enabled(&window, "Measure"));
    write_in(&mut window, "Density:", "0");
    assert!(!is_enabled(&window, "Measure"));
    write_in(&mut window, "Density:", "1.6");
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label("Above, t");
    // As the engine finds them.
    let raster = geotiffy_core::Raster::open(&path).unwrap();
    let outlines = geotiffy_core::Outlines::load(&fields, None, Some("field")).unwrap();
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let base = geotiffy_core::Base::Rim(geotiffy_core::Rim::Plane);
    let found = raster
        .volumes(1, Some(&outlines), &base, &mut go_on)
        .unwrap();
    assert_eq!(found.volumes.len(), 2);
    for volume in &found.volumes {
        assert!(volume.above > 0.0);
        window.get_by_label(&crate::app::sizes::weight_text(
            Measures::Metric,
            volume.above * 1.6,
        ));
    }

    window.get_by_label("Save report");
    let report = app(&mut window).analysing.summing.report().unwrap();
    assert_eq!(Reporting::name(&*report), "map-report.html");
    let context = window.ctx.clone();
    let chosen = folder.path().join("piles");
    app(&mut window).write_report(report.clone(), &context, move || Ok(Some(chosen)));
    wait(&mut window, "the report", is_quiet);
    let written = folder.path().join("piles.html");
    let html = fs::read_to_string(&written).unwrap();
    for part in [
        "Upper field",
        "&lt;b&gt;Lower&lt;/b&gt;",
        "Tonnes at 1.6 t/m³",
        "The base chosen is &quot;Plane of the rim&quot;",
    ] {
        assert!(html.contains(part), "{part}");
    }
    assert!(!html.contains("<b>Lower"));
    assert_eq!(html.matches("data:image/png;base64,").count(), 2);
    let said = format!("Saved {}.", written.display());
    assert!(app(&mut window).messages.contains(&said));
    // Saved again under the name the dialog was given, which it asked about replacing.
    fs::write(&written, "kept").unwrap();
    let chosen = written.clone();
    app(&mut window).write_report(report, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the report", is_quiet);
    assert!(
        fs::read_to_string(&written)
            .unwrap()
            .starts_with("<!DOCTYPE html>")
    );

    // Against a typed height, which is a base of its own in the report.
    choose(&mut window, "Base:", "Typed height");
    write_in(&mut window, "Height:", "-5");
    write_in(&mut window, "Density:", " ");
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    assert!(window.query_by_label("Above, t").is_none());
    let report = app(&mut window).analysing.summing.report().unwrap();
    let chosen = folder.path().join("level.htm");
    app(&mut window).write_report(report, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the report", is_quiet);
    let html = fs::read_to_string(folder.path().join("level.htm")).unwrap();
    assert!(html.contains("Level -5") && !html.contains("Tonnes at"));

    // Everything is no pile.
    choose(&mut window, "Within:", "Everything");
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label("Volume of map");
    assert!(window.query_by_label("Save report").is_none());
    assert!(app(&mut window).analysing.summing.report().is_none());
}

#[test]
fn a_volume_is_measured_inside_a_drawn_outline() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    from_menu(&mut window, "Measure on the map", "Measure length");
    use_tool(&mut window, "map", "Volume");
    // The outline can be drawn at once.
    assert!(app(&mut window).here.measuring.is_none());
    assert!(app(&mut window).analysing.is_drawing());
    assert!(!is_enabled(&window, "Measure"));
    let corners = [(-60.0, -30.0), (60.0, -30.0), (60.0, 30.0), (-60.0, 30.0)];
    let places = corners.map(|(x, y)| click_map(&mut window, x, y));
    window.key_press(Key::Enter);
    window.run_steps(2);
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label("Volume of map");
    for label in ["Above the base", "Below the base", "Net", "Base"] {
        window.get_by_label(label);
    }
    // As the engine finds it for the same outline.
    let raster = geotiffy_core::Raster::open(&path).unwrap();
    let crs = raster.info().crs.clone();
    let mut outlines = geotiffy_core::Outlines::one(vec![places.to_vec()], crs);
    outlines.list[0].name = "Pile 1".into();
    let measure = |base: geotiffy_core::Base| {
        let mut go_on = |_| std::ops::ControlFlow::Continue(());
        let found = raster
            .volumes(1, Some(&outlines), &base, &mut go_on)
            .unwrap();
        found.table().csv()
    };
    let saved = |window: &mut Window, name: &str| {
        let csv = save_sums(window, &folder.path().join(name));
        csv.trim_start_matches('\u{feff}').to_owned()
    };
    let plane = geotiffy_core::Base::Rim(geotiffy_core::Rim::Plane);
    assert_eq!(saved(&mut window, "plane.csv"), measure(plane));

    // The same outline can be a zone.
    choose(&mut window, "Tool:", "Zones");
    choose(&mut window, "Zones:", "Drawn outlines");
    assert!(!app(&mut window).analysing.is_drawing());
    click(&mut window, "Sum up");
    wait(&mut window, "the numbers", is_quiet);
    for label in ["Pixels", "Mean", "Standard deviation", "Sum"] {
        window.get_by_label(label);
    }
    choose(&mut window, "Tool:", "Volume");

    choose(&mut window, "Base:", "Typed height");
    window.get_by_label("Type the height of the base");
    assert!(!is_enabled(&window, "Measure"));
    write_in(&mut window, "Height:", "42.5");
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label_contains("42.50");
    let level = geotiffy_core::Base::Level(42.5);
    assert_eq!(saved(&mut window, "level.csv"), measure(level));

    // Everything has no outline, so no base follows from one.
    let areas = |window: &mut Window| app(window).analysing.areas().map(|it| it.len());
    choose(&mut window, "Within:", "Everything");
    assert_eq!(areas(&mut window), None);
    choose(&mut window, "Base:", "Lowest of the outline");
    assert_eq!(areas(&mut window), Some(1));
    choose(&mut window, "Base:", "Another layer");
    window.get_by_label("There is no other layer: open the other file too");
    // The outline goes with the tool.
    choose(&mut window, "Tool:", "Histogram");
    assert_eq!(areas(&mut window), None);
}

#[test]
fn a_volume_that_cannot_be_measured_says_why() {
    let (_folder, path) = hills();
    let holes: Vec<_> = (0..200)
        .flat_map(|y| (0..300).map(move |x| (x, y)))
        .collect();
    test_files::make_holes(&path, &holes);
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Volume");
    for (x, y) in [(-60.0, -30.0), (60.0, -30.0), (0.0, 30.0)] {
        click_map(&mut window, x, y);
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    click(&mut window, "Measure");
    wait(&mut window, "the answer", is_quiet);
    window.get_by_label_contains("The volume cannot be measured: ");
    window.get_by_label_contains("there are no heights along the outline");
    assert!(
        window
            .query_by_label("The numbers are in the panel Results.")
            .is_none()
    );
}

#[test]
fn a_volume_says_when_its_outline_crosses_a_gap() {
    let (folder, path) = hills();
    let ground = folder.path().join("ground.tif");
    fs::copy(&path, &ground).unwrap();
    // The upper half has no data.
    let holes: Vec<_> = (0..100)
        .flat_map(|y| (0..300).map(move |x| (x, y)))
        .collect();
    test_files::make_holes(&path, &holes);
    let mut window = open(&[&ground, &path]);
    use_tool(&mut window, "map", "Volume");
    for (x, y) in [(-60.0, -60.0), (60.0, -60.0), (60.0, 60.0), (-60.0, 60.0)] {
        click_map(&mut window, x, y);
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label("Without data");
    window.get_by_label_contains(" % of the outline has heights, so the base is uncertain.");

    // Against another layer, whose loss makes the numbers worthless.
    choose(&mut window, "Base:", "Another layer");
    window.get_by_role_and_label(egui::Role::ComboBox, "Base layer:");
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    assert!(window.query_by_label_contains("is uncertain").is_none());
    assert!(window.query_all_by_label("0.00 m³").count() >= 3);
    click(&mut window, "More for ground");
    click(&mut window, "Remove from the map");
    window.run_steps(2);
    assert!(window.query_by_label("Volume of map").is_none());
}

#[test]
fn counted_values_stay_when_overviews_are_built_and_can_be_closed() {
    let (_folder, path) = file(|path| test_files::write_codes(path, 300, 200));
    let mut window = open(&[&path]);
    click_map(&mut window, -50.0, 0.0);
    wait(&mut window, "the values", is_quiet);
    analyse(&mut window, "map");
    choose(&mut window, "Tool:", "Count values");
    click(&mut window, "Count");
    wait(&mut window, "the numbers", is_quiet);
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).to_build.push_back((layer, false));
    wait(&mut window, "the overviews", is_quiet);
    window.get_by_label("30199");
    window.get_by_label_contains("Column ");
    // A file that may hold something else by now says why its numbers are gone, and is asked again at the clicked place.
    click(&mut window, "More for map");
    click(&mut window, "Reload");
    wait(&mut window, "the file", is_quiet);
    window.get_by_label("It cannot be counted: map has changed, or is gone. Start again.");
    window.get_by_label_contains("Column ");

    click(&mut window, "Count");
    wait(&mut window, "the numbers", is_quiet);
    click(&mut window, "Close the numbers");
    assert!(window.query_by_label("30199").is_none());
}

#[test]
fn counted_values_have_names_only_from_a_style_of_their_band() {
    let (_folder, path) = file(|path| {
        let place = (500_000.0, 4_983_000.0);
        test_files::write_bytes(path, (40, 30, 2), place, 10.0, |x, _, band| match band {
            0 => 1 + (x % 2) as u8,
            _ => 1 + (x % 3) as u8,
        });
    });
    let mut window = open(&[&path]);
    let state = app(&mut window);
    let layer = state.map.layers()[0].id();
    let mut values = geotiffy_core::UniqueValues::new(1);
    values.add(1.0, None);
    values.values_mut()[0].name = "Forest".into();
    let mut style = state.style(layer).unwrap().clone();
    style.colours = Colours::Values(values);
    state.change_style(layer, style);
    wait(&mut window, "the style", is_quiet);
    analyse(&mut window, "map");
    choose(&mut window, "Tool:", "Count values");
    // Besides the legend, which names them always.
    let named = |window: &Window| window.query_all_by_label_contains("Forest").count() > 1;
    for (band, is_named) in [("1", true), ("2", false)] {
        choose(&mut window, "Band:", band);
        click(&mut window, "Count");
        wait(&mut window, "the numbers", is_quiet);
        assert_eq!(named(&window), is_named, "{band}");
    }
}

#[test]
fn one_more_outline_takes_the_numbers_of_the_others_away() {
    let (_folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Volume");
    let draw = |window: &mut Window| {
        for (x, y) in [(-50.0, -50.0), (50.0, -50.0), (0.0, 50.0)] {
            click_map(window, x, y);
        }
        window.key_press(Key::Enter);
        window.run_steps(3);
    };
    draw(&mut window);
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label("Volume of map");
    click(&mut window, "Draw more");
    window.get_by_label("Volume of map");
    draw(&mut window);
    assert!(window.query_by_label("Volume of map").is_none());
    // Half an outline cannot be measured.
    click_map(&mut window, 20.0, 20.0);
    assert!(!is_enabled(&window, "Measure"));
    window.key_press(Key::Escape);
    window.run_steps(2);
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label("Volume of map");
    click(&mut window, "Remove Pile 1");
    assert!(window.query_by_label("Volume of map").is_none());
}

/// Flat ground at 100 m with a wall 10 m high across it at column 50, on pixels of 1 m.
fn wall() -> (TempDir, PathBuf) {
    file(|path| {
        test_files::write_surface(path, (120, 80), 1.0, |column, _| {
            if column == 50 { 110.0 } else { 100.0 }
        })
    })
}

pub(super) fn looked(
    window: &mut Window,
) -> Option<std::sync::Arc<super::super::viewshed::Looked>> {
    app(window).analysing.viewing.looked().cloned()
}

/// Where a pixel of the wall is on the window.
fn on_window(window: &mut Window, (column, row): (f64, f64)) -> egui::Pos2 {
    let (west, north) = test_files::GROUND_CORNER;
    let app = app(window);
    let place = (west + column + 0.5, north - row - 0.5);
    app.here.view.unwrap().to_window(app.here.canvas, place)
}

#[test]
fn a_viewshed_follows_the_pointer_and_stays_where_it_is_clicked() {
    use super::super::viewshed::Show;
    use geotiffy_core::{Seeing, Sighting};

    let (folder, path) = wall();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Viewshed");
    window.get_by_label_contains("move the pointer over the map");
    let raster = geotiffy_core::Raster::open(&path).unwrap();
    let map = app(&mut window).map.crs().cloned();
    let placed = geotiffy_core::PlacedRaster::new(raster, map.as_ref()).unwrap();
    let engine = |place: (f64, f64), seeing: Seeing| {
        let mut go_on = |_| std::ops::ControlFlow::Continue(());
        placed.viewshed(1, place, &seeing, &mut go_on).unwrap()
    };
    let share = |viewshed: &geotiffy_core::Viewshed| {
        viewshed.seen_area / (viewshed.seen_area + viewshed.unseen_area)
    };

    // It follows the pointer, on cells as large as the pixels of the window are on the map.
    // 15 m west of the wall.
    let eye = on_window(&mut window, (35.0, 40.0));
    window.hover_at(eye);
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    let followed = looked(&mut window).unwrap();
    let scale = app(&mut window).here.view.unwrap().scale;
    assert!(!followed.is_fixed());
    assert_eq!(followed.asked.scale, Some(scale));
    assert_eq!(followed.viewshed.reduction, (scale as usize).max(1));
    // Up to the wall, of 120 columns.
    let seen = share(&followed.viewshed);
    assert!((seen - 51.0 / 120.0).abs() < 0.05, "{seen}");
    assert!(app(&mut window).viewshed_shown().is_some());
    // Beyond the wall, it sees everything.
    let beyond = on_window(&mut window, (80.0, 40.0));
    window.hover_at(beyond);
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    let place = looked(&mut window).unwrap().asked.place;
    assert!(place.0 > followed.asked.place.0 + 40.0, "{place:?}");

    // A click keeps the eye there, at full detail, as the engine finds it.
    let from_middle = eye - app(&mut window).here.canvas.center();
    let clicked = click_map(&mut window, from_middle.x, from_middle.y);
    wait(&mut window, "the viewshed", is_quiet);
    let fixed = looked(&mut window).unwrap();
    assert!(fixed.is_fixed());
    assert_eq!(fixed.asked.place, clicked);
    assert_eq!(fixed.viewshed.reduction, 1);
    let expected = engine(clicked, Seeing::default());
    assert_eq!(
        (fixed.viewshed.seen_area, fixed.viewshed.unseen_area),
        (expected.seen_area, expected.unseen_area)
    );
    window.get_by_label_contains("Not seen");
    window.hover_at(beyond);
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    assert_eq!(looked(&mut window).unwrap().asked.place, clicked);

    // What stands 50 m high is seen over the wall, at most 85 m beyond the eye: 84 / 15 x 8.4 m.
    let target = |window: &mut Window, height: f64| {
        let field = window.get_by_role_and_label(egui::Role::SpinButton, "Target height:");
        field.set_value_accesskit(height);
    };
    target(&mut window, 50.0);
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    let high = looked(&mut window).unwrap();
    assert_eq!(high.viewshed.seeing.target_height, 50.0);
    assert_eq!(high.viewshed.unseen_area, 0.0);
    target(&mut window, 0.0);
    // An eye 20 m high sees the ground again from 30 m beyond it, 15 m beyond the wall.
    let eye_height = |window: &mut Window, height: f64| {
        let field = window.get_by_role_and_label(egui::Role::SpinButton, "Eye height:");
        field.set_value_accesskit(height);
    };
    eye_height(&mut window, 20.0);
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    let tall = looked(&mut window).unwrap();
    assert_eq!(tall.viewshed.seeing.eye_height, 20.0);
    let expected = engine(
        clicked,
        Seeing {
            eye_height: 20.0,
            ..Seeing::default()
        },
    );
    assert_eq!(tall.viewshed.unseen_area, expected.unseen_area);
    assert!(tall.viewshed.unseen_area < fixed.viewshed.unseen_area / 2.0);
    eye_height(&mut window, geotiffy_core::EYE_HEIGHT);
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);

    // Only as far as a distance: a circle of 10 m around the eye.
    choose(&mut window, "As far as:", "A distance");
    let field = window.get_by_role_and_label(egui::Role::SpinButton, "Distance:");
    field.set_value_accesskit(10.0);
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    let near = looked(&mut window).unwrap();
    assert_eq!(near.viewshed.seeing.as_far_as, Some(10.0));
    let looked_over = near.viewshed.seen_area + near.viewshed.unseen_area;
    assert!(
        (looked_over - std::f64::consts::PI * 100.0).abs() < 20.0,
        "{looked_over}"
    );
    choose(&mut window, "As far as:", "The whole layer");
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    assert_eq!(looked(&mut window).unwrap().viewshed.seeing.as_far_as, None);

    // It becomes a layer, as it is shown.
    choose(&mut window, "Show:", "How high a thing must be to be seen");
    assert_eq!(app(&mut window).analysing.viewing.show, Show::HeightNeeded);
    assert!(is_enabled(&window, "Make a file"));
    let context = window.ctx.clone();
    for (name, sighting) in [("seen", Sighting::Seen), ("needed", Sighting::HeightNeeded)] {
        let file = folder.path().join(format!("{name}.tif"));
        let chosen = file.clone();
        let looked = looked(&mut window).unwrap();
        app(&mut window).write_seen(looked, sighting, &context, move || Ok(Some(chosen)));
        wait(&mut window, "the file", is_quiet);
        assert_eq!(layers(&mut window)[0], name);
        let values = stored(&file);
        let row = &values[40 * 120..41 * 120];
        match sighting {
            Sighting::Seen => assert!(
                row[..=50].iter().all(|&it| it == 1.0) && row[51..].iter().all(|&it| it == 0.0)
            ),
            // Over the top of the wall, 30 m beyond it.
            Sighting::HeightNeeded => assert!((row[80] - 26.8).abs() < 0.05, "{}", row[80]),
        }
        choose(&mut window, "Heights:", "map");
    }

    // It follows the pointer again when asked, on cells of 3 x 3 pixels when a pixel of the window shows 3 m.
    click(&mut window, "Follow the pointer");
    app(&mut window).here.view.as_mut().unwrap().scale = 3.0;
    let middle = app(&mut window).here.canvas.center();
    window.hover_at(middle);
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    let coarse = looked(&mut window).unwrap();
    assert!(!coarse.is_fixed());
    assert_eq!(coarse.viewshed.reduction, 3);
    window.get_by_label_contains("Worked out on cells of 3 x 3 pixels");

    // A click beside the layer says why nothing is seen.
    let (west, north) = test_files::GROUND_CORNER;
    app(&mut window).analysing.viewing.clicked = Some((west - 20.0, north - 40.0));
    window.run_steps(3);
    wait(&mut window, "the viewshed", is_quiet);
    window.get_by_label_contains("the eye lies outside the layer");

    // Another tool leaves the map as it was.
    choose(&mut window, "Tool:", "Histogram");
    assert!(app(&mut window).viewshed_shown().is_none());
}

#[test]
fn a_line_of_sight_along_a_profile_says_where_the_ground_hides_what_is_looked_at() {
    let (folder, path) = wall();
    let mut window = open(&[&path]);
    analyse(&mut window, "map");
    choose(&mut window, "Tool:", "Profile along a line");
    // 25 m west of the wall to 25 m east of it, once the chart below the map is open.
    window.run_steps(30);
    let middle = app(&mut window).here.canvas.center();
    for column in [25.0, 75.0] {
        let at = on_window(&mut window, (column, 40.0)) - middle;
        click_map(&mut window, at.x, at.y);
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "the profile", is_quiet);
    let checkbox = |window: &mut Window| {
        let checkbox = window.get_by_role_and_label(egui::Role::CheckBox, "Line of sight");
        checkbox.click();
        window.run_steps(2);
    };
    checkbox(&mut window);
    window.get_by_label("Profile of map, with the line of sight");
    window.get_by_label_contains(
        "The eye does not see the top of what it looks at. The ground hides it along the line from",
    );

    // The table has it, from the eye 1.6 m above the ground to the ground at the end.
    let csv = save_chart(&mut window, &folder.path().join("sight.csv"));
    let rows: Vec<Vec<&str>> = csv.lines().map(|row| row.split(',').collect()).collect();
    assert_eq!(rows[0].last(), Some(&"Line of sight"));
    let number = |text: &str| text.parse::<f64>().unwrap();
    let (first, last) = (&rows[1], &rows[rows.len() - 1]);
    assert!((number(first[4]) - 101.6).abs() < 1e-9, "{first:?}");
    assert!((number(last[4]) - 100.0).abs() < 1e-9, "{last:?}");
    // The ground is above it only at the wall, 25 m along.
    let hidden: Vec<f64> = (rows[1..].iter())
        .filter(|row| number(row[3]) > number(row[4]))
        .map(|row| number(row[0]))
        .collect();
    assert!(
        !hidden.is_empty() && hidden.iter().all(|it| (24.0..=26.0).contains(it)),
        "{hidden:?}"
    );

    // The pointer over the wall says so.
    let chart = window
        .get_by_label("Profile of map, with the line of sight")
        .rect();
    // The wall is 1 m of the 50: somewhere near the middle, the axis on the left being in the way.
    let over_wall = (-40..=40).step_by(2).any(|offset| {
        window.hover_at(chart.center() + vec2(offset as f32, 0.0));
        window.run_steps(2);
        window.query_by_label_contains(", hidden").is_some()
    });
    assert!(over_wall);

    // What stands 50 m high is seen over the wall, and so is everything from an eye 30 m high.
    let height = |window: &mut Window, label: &str, height: f64| {
        let field = window.get_by_role_and_label(egui::Role::SpinButton, label);
        field.set_value_accesskit(height);
        window.run_steps(3);
    };
    height(&mut window, "Target height:", 50.0);
    window.get_by_label("The eye sees the top of what it looks at.");
    height(&mut window, "Target height:", 0.0);
    window.get_by_label_contains("The ground hides it");
    height(&mut window, "Eye height:", 30.0);
    window.get_by_label("The eye sees the top of what it looks at.");

    // A new line has its own, from 5 m west of the wall, also while it is drawn.
    height(&mut window, "Eye height:", geotiffy_core::EYE_HEIGHT);
    click(&mut window, "Draw another line");
    window.run_steps(30);
    let middle = app(&mut window).here.canvas.center();
    for column in [45.0, 60.0, 75.0] {
        let at = on_window(&mut window, (column, 40.0)) - middle;
        click_map(&mut window, at.x, at.y);
        wait(&mut window, "the profile", is_quiet);
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "the profile", is_quiet);
    let csv = save_chart(&mut window, &folder.path().join("again.csv"));
    let rows: Vec<Vec<&str>> = csv.lines().map(|row| row.split(',').collect()).collect();
    let last = &rows[rows.len() - 1];
    assert!((number(last[4]) - 100.0).abs() < 1e-9, "{last:?}");
    let hidden: Vec<f64> = (rows[1..].iter())
        .filter(|row| number(row[3]) > number(row[4]))
        .map(|row| number(row[0]))
        .collect();
    assert!(
        !hidden.is_empty() && hidden.iter().all(|it| (4.0..=6.0).contains(it)),
        "{hidden:?}"
    );

    // Without it, the chart and the table are as before.
    checkbox(&mut window);
    assert!((window.query_by_label("Profile of map, with the line of sight")).is_none());
    let csv = save_chart(&mut window, &folder.path().join("plain.csv"));
    assert!(!csv.lines().next().unwrap().contains("Line of sight"));
}

/// A pool of 20 x 20 pixels of 1 m, 0 deep, in a wall 5 high with a notch 3 high on the right, in ground 1 high.
pub(super) fn pool() -> (TempDir, PathBuf) {
    file(|path| {
        test_files::write_surface(path, (40, 40), 1.0, |column, row| {
            let inside =
                |from: usize, to: usize| (from..to).contains(&column) && (from..to).contains(&row);
            match (column, row) {
                _ if inside(10, 30) => 0.0,
                (30, 20) => 3.0,
                _ if inside(9, 31) => 5.0,
                _ => 1.0,
            }
        })
    })
}

fn water(window: &mut Window) -> Option<geotiffy_core::Water> {
    let filled = app(window).analysing.summing.water()?;
    Some(filled.water.clone())
}

#[test]
fn water_fills_the_hollow_clicked_on_the_map_up_to_where_it_spills_over_or_to_a_chosen_height() {
    let (folder, path) = pool();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Fill with water");
    window.get_by_label("Click a hollow on the map to see how much water it holds at each level.");
    let place = click_map(&mut window, 0.0, 0.0);
    wait(&mut window, "the water", is_quiet);
    let found = water(&mut window).unwrap();
    assert_eq!(
        app(&mut window)
            .analysing
            .summing
            .water()
            .unwrap()
            .asked
            .place,
        place
    );
    // The ground that a pixel covers is a little more than a square metre this far from the middle of the zone.
    let (level, area) = (found.level, found.area);
    assert!(
        found.holds_water && level == 3.0 && (area - 400.0).abs() < 1.0,
        "{level} {area}"
    );
    window.get_by_label("Water in map");
    window.get_by_label_contains("over a pass");
    window.get_by_label("Area under the water");
    window.get_by_label("Volume under the water");
    let filled = app(&mut window).analysing.summing.water().unwrap().clone();
    assert_eq!(
        filled.label(Measures::Metric),
        "Water at 3.00\n3.00 m deep here"
    );
    // A line around the pool, 20 pixels of about a metre along each side.
    let shore = filled.drawn.as_ref().unwrap().shore();
    let length = |[from, to]: &[(f64, f64); 2]| (to.0 - from.0).hypot(to.1 - from.1);
    let around: f64 = shore.iter().map(length).sum();
    assert!(shore.len() == 4 && (around - 80.0).abs() < 0.5, "{around}");
    // As the engine finds it at the same place.
    let raster = geotiffy_core::Raster::open(&path).unwrap();
    let map = app(&mut window)
        .analysing
        .summing
        .water()
        .unwrap()
        .asked
        .map
        .clone();
    let placed = geotiffy_core::PlacedRaster::new(raster, map.as_ref()).unwrap();
    let fill = |level: Option<f64>, least_depth: f64| {
        let filling = geotiffy_core::Filling { level, least_depth };
        let mut go_on = |_| std::ops::ControlFlow::Continue(());
        placed.water(1, place, &filling, &mut go_on).unwrap()
    };
    let saved = save_sums(&mut window, &folder.path().join("water.csv"));
    let expected = fill(None, geotiffy_core::LEAST_DEPTH);
    assert_eq!(saved.trim_start_matches('\u{feff}'), expected.table().csv());

    // Higher, it spreads over the notch to the ground around, as in a bathtub.
    let slider = window.get_by_role_and_label(egui::Role::Slider, "Water at:");
    slider.set_value_accesskit(4.0);
    window.run_steps(2);
    wait(&mut window, "the water", is_quiet);
    let higher = water(&mut window).unwrap();
    assert_eq!(higher.level, 4.0);
    assert_eq!(
        higher.area,
        fill(Some(4.0), geotiffy_core::LEAST_DEPTH).area
    );
    window.get_by_label_contains("real water would run out there");

    // Its depths become a layer.
    assert!(is_enabled(&window, "Make a file"));
    let depths = folder.path().join("depths.tif");
    let filled = app(&mut window).analysing.summing.water().unwrap().clone();
    let context = window.ctx.clone();
    let chosen = depths.clone();
    app(&mut window).write_depths(filled, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the depths", is_quiet);
    assert_eq!(layers(&mut window)[0], "depths");
    let written = stored(&depths);
    let deepest = written.iter().copied().fold(f64::MIN, f64::max);
    assert!((deepest - 4.0).abs() < 1e-6, "{deepest}");
    choose(&mut window, "Heights:", "map");

    // A hollow less deep than asked is passed over, and the water runs on.
    write_in(&mut window, "Pass over hollows less deep than:", "3.5");
    click_map(&mut window, 0.0, 0.0);
    wait(&mut window, "the water", is_quiet);
    assert!(!water(&mut window).unwrap().holds_water);
    window.get_by_label_contains("Water from the place runs on");

    // Another tool leaves the map as it was.
    choose(&mut window, "Tool:", "Histogram");
    assert!(app(&mut window).water_shown().is_none());
}

#[test]
fn water_too_small_to_see_has_a_ring_around_it_and_a_button_that_shows_it() {
    let (_folder, path) = pool();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Fill with water");
    let place = click_map(&mut window, 0.0, 0.0);
    wait(&mut window, "the water", is_quiet);
    let ring = |window: &mut Window| {
        let app = app(window);
        let view = app.here.view.unwrap();
        let filled = app.analysing.summing.water().unwrap();
        let drawn = filled.drawn.as_ref().unwrap();
        drawn.ring(app.here.canvas, &view::Placing::Flat(view))
    };
    assert_eq!(ring(&mut window), None);
    // The pool is 20 metres wide, which are 2 points of the window.
    app(&mut window).here.view.as_mut().unwrap().scale = 10.0;
    window.run_steps(2);
    let (middle, radius) = ring(&mut window).unwrap();
    let state = app(&mut window);
    let at = (state.here.view.unwrap()).to_window(state.here.canvas, place);
    assert!(middle.distance(at) < 3.0 && radius > 10.0, "{middle} {at}");

    window.get_by_label("Zoom to the water").click();
    window.run_steps(3);
    assert_eq!(ring(&mut window), None);
    let state = app(&mut window);
    let shown = state.here.view.unwrap().area(state.here.canvas);
    let height = shown.north - shown.south;
    assert!((20.0..25.0).contains(&height), "{height}");
}

#[test]
fn shallow_water_shows_its_heights_as_finely_as_it_is_deep() {
    // The pool, a thousand times as low.
    let (_folder, path) = file(|path| {
        test_files::write_surface(path, (40, 40), 1.0, |column, row| {
            let inside =
                |from: usize, to: usize| (from..to).contains(&column) && (from..to).contains(&row);
            match (column, row) {
                _ if inside(10, 30) => 0.0,
                (30, 20) => 0.003,
                _ if inside(9, 31) => 0.005,
                _ => 0.001,
            }
        })
    });
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Fill with water");
    write_in(&mut window, "Pass over hollows less deep than:", "0");
    click_map(&mut window, 0.0, 0.0);
    wait(&mut window, "the water", is_quiet);
    let filled = app(&mut window).analysing.summing.water().unwrap().clone();
    assert_eq!(
        filled.label(Measures::Metric),
        "Water at 0.0030\n0.0030 m deep here"
    );
    window.get_by_label("0.0030, over a pass");
    // The slider ends as far above the spill as the hollow is deep, and not metres above it.
    let slider = window.get_by_role_and_label(egui::Role::Slider, "Water at:");
    let most = slider.accesskit_node().max_numeric_value().unwrap();
    assert!((most - 0.006).abs() < 1e-6, "{most}");
}

#[test]
fn a_layer_with_as_many_bands_as_a_picture_is_said_to_hold_no_heights() {
    let (_folder, path) = file(test_files::write_multispectral);
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Fill with water");
    window.get_by_label_contains("its values are probably no heights");
    choose(&mut window, "Tool:", "Water flow");
    let ask = "Ask:";
    choose(&mut window, ask, "Where does it flow?");
    window.get_by_label_contains("its values are probably no heights");

    let (_folder, path) = pool();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Fill with water");
    assert!(
        window
            .query_by_label_contains("its values are probably no heights")
            .is_none()
    );
}

#[test]
fn a_ring_turns_at_the_pointer_while_the_way_of_the_water_is_late() {
    let (_folder, path) = pool();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Water flow");
    let late = |window: &mut Window| {
        let context = window.ctx.clone();
        (app(window).waiting_shown(&context))
            .map(|waiting| (waiting.about, waiting.place.is_some()))
    };
    let turns_after_a_while = |window: &mut Window| {
        assert_eq!(late(window), None);
        std::thread::sleep(std::time::Duration::from_millis(250));
        window.run_steps(1);
        late(window)
    };
    // First the flow of the layer, which says how far it is.
    app(&mut window).analysing.flowing.is_held = true;
    let inside = in_pool(&mut window, (15.0, 15.0));
    click_map(&mut window, inside.x, inside.y);
    assert_eq!(
        turns_after_a_while(&mut window),
        Some((Some("Working out the flow"), true))
    );
    app(&mut window).analysing.flowing.stop();
    app(&mut window).analysing.flowing.is_held = false;
    wait(&mut window, "the end", is_quiet);
    click_map(&mut window, inside.x, inside.y);
    wait(&mut window, "the flow", is_quiet);

    // Then the way from a place, under the pointer and where it was clicked.
    app(&mut window).analysing.flowing.is_held = true;
    let beside = in_pool(&mut window, (22.0, 36.0));
    hover_map(&mut window, beside);
    window.run_steps(3);
    assert_eq!(turns_after_a_while(&mut window), Some((None, false)));
    app(&mut window).analysing.flowing.stop();
    app(&mut window).analysing.flowing.is_held = false;
    wait(&mut window, "the way of the water", is_quiet);
    assert_eq!(late(&mut window), None);
}

#[test]
fn water_flow_writes_what_drains_through_each_pixel_where_it_goes_and_the_filled_heights() {
    let (folder, path) = pool();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Water flow");
    choose(&mut window, "Ask:", "Make files");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("The whole layer, 40 x 40 pixels of 1.");
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "map-drained.tif");
    let drained = folder.path().join("drained.tif");
    make(&mut window, Maker::Analysis, &drained);
    assert_eq!(layers(&mut window)[0], "drained");
    window.get_by_label_contains("The most is");
    // All the water of the hollow leaves over its pass, which drains it and itself.
    let areas = stored(&drained);
    let pixel = areas.iter().copied().fold(f64::INFINITY, f64::min);
    let pass = areas[20 * 40 + 30];
    assert!(pass / pixel > 400.5, "{pass} {pixel}");
    let Colours::Ramp { channel, .. } = style(&mut window, 0).colours else {
        panic!("not a ramp")
    };
    let rule = geotiffy_core::Rule::Percentiles {
        low: 0.0,
        high: 99.0,
    };
    assert_eq!(channel.rule, rule);

    choose(&mut window, "Make:", "Direction of flow");
    wait(&mut window, "what will be made", is_quiet);
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "map-directions.tif");
    let directions = folder.path().join("directions.tif");
    make(&mut window, Maker::Analysis, &directions);
    let ways = stored(&directions);
    let codes = [0.0, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0];
    assert!(ways.iter().all(|way| codes.contains(way)));
    // The pass sends the water of the hollow east, down to the lower ground outside.
    assert_eq!(ways[20 * 40 + 30], 1.0);
    values(&mut window);

    choose(&mut window, "Make:", "Filled heights");
    wait(&mut window, "what will be made", is_quiet);
    let filled = folder.path().join("filled.tif");
    make(&mut window, Maker::Analysis, &filled);
    window.get_by_label_contains("400 pixels were raised, by at most 3");
    let heights = stored(&filled);
    assert_eq!(heights[20 * 40 + 20], 3.0);
    assert_eq!(heights[0], 1.0);
}

#[test]
fn water_flow_draws_streams_darker_as_their_order_rises_and_the_basins_they_drain() {
    let (folder, path) = pool();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Water flow");
    choose(&mut window, "Ask:", "Make files");
    wait(&mut window, "what will be made", is_quiet);
    choose(&mut window, "Make:", "Streams");
    wait(&mut window, "what will be made", is_quiet);
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "map-streams.gpkg");
    // What drains through no more than the pass of the hollow, of a little more than 400 pixels.
    write_in(&mut window, "Streams drain at least:", "x");
    window.get_by_label_contains("has to be a number more than 0");
    write_in(&mut window, "Streams drain at least:", "0.03");
    let streams = folder.path().join("streams.gpkg");
    make(&mut window, Maker::Analysis, &streams);
    window.get_by_label_contains("of streams that drain at least 0.03 ha");
    assert_eq!(layers(&mut window)[0], "streams");
    let app_now = app(&mut window);
    let LayerData::Vector(lines) = &app_now.map.layers()[0].data else {
        panic!("not a vector")
    };
    let geotiffy_core::ColourBy::Ramp { of, low, high, .. } = &lines.style.colours else {
        panic!("not a ramp: {:?}", lines.style.colours)
    };
    assert_eq!(of, &geotiffy_core::Quantity::Column("strahler".into()));
    assert!(*low == 0.0 && *high >= 1.0, "{low} {high}");

    choose(&mut window, "Make:", "Basins");
    wait(&mut window, "what will be made", is_quiet);
    let basins = folder.path().join("basins.tif");
    make(&mut window, Maker::Analysis, &basins);
    window.get_by_label_contains(
        "the land that drains to each outlet of a stream that drains at least 0.03 ha",
    );
    values(&mut window);
    let numbers = stored(&basins);
    // The hollow drains over its pass to the east, and is one basin with it.
    let pass = numbers[20 * 40 + 30];
    assert!(pass >= 1.0, "{pass}");
    assert_eq!(numbers[20 * 40 + 20], pass);

    choose(&mut window, "Make:", "Basin outlines");
    wait(&mut window, "what will be made", is_quiet);
    let order = app(&mut window).order_for(Maker::Analysis).unwrap();
    assert_eq!(order.suggested_name(), "map-basins.gpkg");
    let outlines = folder.path().join("outlines.gpkg");
    make(&mut window, Maker::Analysis, &outlines);
    assert_eq!(layers(&mut window)[0], "basins");
    let app_now = app(&mut window);
    let LayerData::Vector(polygons) = &app_now.map.layers()[0].data else {
        panic!("not a vector")
    };
    assert_eq!(polygons.style.fill, 0.0);
    // Without streams the field is gone.
    choose(&mut window, "Make:", "Drained area");
    wait(&mut window, "what will be made", is_quiet);
    assert!(window.query_by_label("Streams drain at least:").is_none());
}

fn flow_found(window: &mut Window) -> Option<std::sync::Arc<super::super::flowing::Found>> {
    app(window).analysing.flowing.found().cloned()
}

fn hover_map(window: &mut Window, from_middle: egui::Vec2) {
    let at = app(window).here.canvas.center() + from_middle;
    window.hover_at(at);
}

/// Where the middle of a pixel of the pool is on the window, from the middle of the map.
fn in_pool(window: &mut Window, pixel: (f64, f64)) -> egui::Vec2 {
    on_window(window, pixel) - app(window).here.canvas.center()
}

#[test]
fn water_flow_follows_the_way_of_water_from_the_pointer_and_finds_what_drains_to_a_click() {
    use super::super::flowing::Answer;
    use geotiffy_core::{LEAST_DEPTH, Outlet, PlacedRaster, Raster};

    let (folder, path) = pool();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Water flow");
    let ask = app(&mut window).analysing.flowing.ask;
    assert_eq!(ask, super::super::flowing::Ask::Downhill);
    window.get_by_label_contains("the flow of the layer is worked out first");
    let layer = app(&mut window).map.layers()[0].id();
    // Nothing follows the pointer before the flow is known.
    let inside = in_pool(&mut window, (15.0, 15.0));
    hover_map(&mut window, inside);
    window.run_steps(3);
    assert!(
        flow_found(&mut window).is_none() && !app(&mut window).analysing.flowing.knows(layer, 1)
    );

    // The first click works it out, and then the way of the water starts under the pointer.
    let place = click_map(&mut window, inside.x, inside.y);
    wait(&mut window, "the flow", is_quiet);
    assert!(app(&mut window).analysing.flowing.knows(layer, 1));
    hover_map(&mut window, inside);
    window.run_steps(3);
    wait(&mut window, "the way of the water", is_quiet);
    let map = app(&mut window).map.crs().cloned();
    let raster = Raster::open(&path).unwrap();
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let field = raster.flow_field(1, &mut go_on).unwrap();
    let placed = PlacedRaster::new(raster, map.as_ref()).unwrap();
    let downhill = |place: (f64, f64), least_depth: f64| {
        let mut go_on = |_| std::ops::ControlFlow::Continue(());
        placed
            .downhill(&field, 1, place, least_depth, &mut go_on)
            .unwrap()
    };
    let found = flow_found(&mut window).unwrap();
    assert!(!found.asked.is_fixed());
    let Answer::Downhill(way) = &found.answer else {
        panic!("not the way of the water")
    };
    // It fills the pool, runs out over its notch and off the edge to the east.
    assert_eq!(way, &downhill(place, LEAST_DEPTH));
    assert_eq!(way.end, Outlet::Edge);
    assert_eq!((way.hollows.len(), way.hollows[0].depth), (1, 3.0));
    assert!(app(&mut window).flow_shown().is_some());
    window.get_by_label("First gathers");
    window.get_by_label("3.00 m deep");

    // Below the pool, the pointer leads it straight off the edge. Above it, the toolbar covers the map.
    let beside = in_pool(&mut window, (22.0, 36.0));
    hover_map(&mut window, beside);
    window.run_steps(3);
    wait(&mut window, "the way of the water", is_quiet);
    let found = flow_found(&mut window).unwrap();
    let Answer::Downhill(way) = &found.answer else {
        panic!("not the way of the water")
    };
    assert!(
        way.hollows.is_empty() && way.line.len() == 4 && way.line[0].0 > place.0 + 5.0,
        "{:?}",
        way.line[0]
    );
    window.get_by_label("nowhere on the way");

    // A click keeps it there, and it becomes a layer.
    let clicked = click_map(&mut window, inside.x, inside.y);
    wait(&mut window, "the way of the water", is_quiet);
    hover_map(&mut window, beside);
    window.run_steps(3);
    wait(&mut window, "the way of the water", is_quiet);
    let found = flow_found(&mut window).unwrap();
    assert!(found.asked.is_fixed());
    let Answer::Downhill(way) = &found.answer else {
        panic!("not the way of the water")
    };
    assert_eq!(way, &downhill(clicked, LEAST_DEPTH));
    assert!(is_enabled(&window, "Make a file"));
    let file = folder.path().join("way.gpkg");
    let context = window.ctx.clone();
    let chosen = file.clone();
    app(&mut window).write_flow_found(found, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the file", is_quiet);
    assert_eq!(layers(&mut window)[0], "downhill");
    let app_now = app(&mut window);
    let LayerData::Vector(line) = &app_now.map.layers()[0].data else {
        panic!("not a vector")
    };
    assert_eq!(line.style.colour, [20, 90, 200]);

    // A pool less deep than asked is passed over.
    write_in(&mut window, "Pass over hollows less deep than:", "3.5");
    window.run_steps(3);
    wait(&mut window, "the way of the water", is_quiet);
    let found = flow_found(&mut window).unwrap();
    let Answer::Downhill(way) = &found.answer else {
        panic!("not the way of the water")
    };
    assert!(way.hollows.is_empty());
    assert_eq!(way, &downhill(clicked, 3.5));

    // What drains to the notch is the pool and the notch, or more when the place is moved onto the pixel beyond, which
    // drains them too.
    choose(&mut window, "Ask:", "What drains to here?");
    assert!(flow_found(&mut window).is_none());
    let notch = in_pool(&mut window, (30.0, 20.0));
    let at_notch = click_map(&mut window, notch.x, notch.y);
    wait(&mut window, "what drains there", is_quiet);
    let found = flow_found(&mut window).unwrap();
    let Answer::DrainsTo { watershed, .. } = &found.answer else {
        panic!("not a watershed")
    };
    let scale = app(&mut window).here.view.unwrap().scale;
    let snap = (10.0 * scale / placed.shorter_side()).round() as usize;
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let expected = placed
        .drains_to(&field, at_notch, snap, &mut go_on)
        .unwrap();
    assert_eq!(
        (watershed.outlet, watershed.cells, watershed.area),
        (expected.outlet, expected.cells, expected.area)
    );
    assert!(watershed.cells >= 401, "{}", watershed.cells);
    window.get_by_label("Drains here");
    assert!(is_enabled(&window, "Make a file"));
    let file = folder.path().join("shed.gpkg");
    let chosen = file.clone();
    app(&mut window).write_flow_found(found, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the file", is_quiet);
    assert_eq!(layers(&mut window)[0], "watershed");
    let app_now = app(&mut window);
    let LayerData::Vector(outline) = &app_now.map.layers()[0].data else {
        panic!("not a vector")
    };
    assert_eq!(outline.style.fill, 0.0);

    // Making files leaves the map as it was, and so does another tool.
    choose(&mut window, "Ask:", "Make files");
    assert!(app(&mut window).flow_shown().is_none());
    window.get_by_label("Make:");
    choose(&mut window, "Ask:", "What drains to here?");
    assert!(app(&mut window).flow_shown().is_some());
    choose(&mut window, "Tool:", "Histogram");
    assert!(app(&mut window).flow_shown().is_none());
}

/// Points with names and heights, in UTM zone 31 north.
pub(super) fn write_surveyed(path: &Path, points: &[(&str, f64, f64, f64)]) {
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let features: Vec<String> = (points.iter())
        .map(|(name, x, y, z)| {
            format!(
                r#"{{"type": "Feature", "properties": {{"name": "{name}"}}, "geometry": {{"type": "Point", "coordinates": [{x}, {y}, {z}]}}}}"#
            )
        })
        .collect();
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [{}]}}"#,
        features.join(", ")
    );
    fs::write(path, text).unwrap();
}

#[test]
fn a_surface_is_checked_against_surveyed_points_which_are_drawn_on_the_map_and_listed() {
    let (folder, path) = hills();
    let points = folder.path().join("survey.geojson");
    // In the middles of pixels, 2 below the surface but for one, and one beside it.
    let at = |column: usize, row: usize, off: f64| {
        let (x, y) = (
            500_005.0 + 10.0 * column as f64,
            4_982_995.0 - 10.0 * row as f64,
        );
        (x, y, f64::from(test_files::hill(column, row)) - 2.0 + off)
    };
    let survey: Vec<(&str, f64, f64, f64)> = [
        ("P1", at(10, 10, 0.0)),
        ("P2", at(100, 50, -0.5)),
        ("P3", at(50, 120, 0.0)),
        ("P4", at(60, 30, 0.0)),
        ("P5", (499_000.0, 4_984_000.0, 10.0)),
    ]
    .into_iter()
    .map(|(name, (x, y, z))| (name, x, y, z))
    .collect();
    write_surveyed(&points, &survey);
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", "Check against points");
    window.get_by_label_contains("Open a file of points, or a table of them, as a layer");
    assert!(app(&mut window).survey_shown().is_none());

    // A layer of points is checked as soon as it is there.
    app(&mut window).waiting.push_back(points.clone());
    wait(&mut window, "the check", is_quiet);
    let list = window.get_by_role_and_label(egui::Role::ComboBox, "Points:");
    assert_eq!(list.accesskit_node().value().as_deref(), Some("survey"));
    window.get_by_label("5 points in survey, of which 1 beside the surface.");
    let checked = app(&mut window)
        .survey_shown()
        .map(|it| it.check.clone())
        .unwrap();
    let summary = checked.summary.unwrap();
    assert_eq!(summary.count, 4);
    assert!((summary.mean - 2.125).abs() < 1e-9, "{summary:?}");
    window.get_by_label("2.5 m at P2");
    window.get_by_label_contains("The surface lies 2.125 m above the points nearly everywhere");
    // Two in three lie within 2 of the surface: the colours are strongest from three times that.
    window.get_by_label_contains("red where it lies above, the strongest from 6 m on");

    // The table goes to each point, the largest difference first.
    let names: Vec<String> = (window.query_all_by_role(egui::Role::Button))
        .filter_map(|node| node.accesskit_node().label())
        .filter(|label| label.starts_with('P'))
        .collect();
    assert_eq!(names, ["P2", "P1", "P3", "P4", "P5"]);
    click(&mut window, "P3");
    let centre = app(&mut window).here.view.unwrap().centre;
    let (x, y) = (survey[2].1, survey[2].2);
    assert!(
        (centre.0 - x).abs() < 1e-6 && (centre.1 - y).abs() < 1e-6,
        "{centre:?}"
    );
    assert_eq!(app(&mut window).analysing.surveying.chosen, Some(2));

    // Saved, it is the table of the check.
    let context = window.ctx.clone();
    let Some(Action::SaveTable { table, sources, .. }) =
        app(&mut window).survey_shown().map(|it| it.table())
    else {
        panic!("there is nothing to save");
    };
    assert_eq!(sources, [path.clone(), points.clone()]);
    let csv = folder.path().join("checked.csv");
    let chosen = csv.clone();
    app(&mut window).write_table(*table, sources, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the table", is_quiet);
    let saved = fs::read_to_string(&csv).unwrap();
    assert_eq!(saved.trim_start_matches('\u{feff}'), checked.table().csv());

    // Another tool hides the points.
    choose(&mut window, "Tool:", "Histogram");
    assert!(app(&mut window).survey_shown().is_none());
    choose(&mut window, "Tool:", "Check against points");
    wait(&mut window, "the check", is_quiet);
    assert!(app(&mut window).survey_shown().is_some());
}

/// Clicks on the map at a place on it.
pub(super) fn click_place(window: &mut Window, place: (f64, f64)) {
    window.run_steps(30);
    let app = app(window);
    let at = app.here.view.unwrap().to_window(app.here.canvas, place);
    window.hover_at(at);
    window.step();
    window.drag_at(at);
    window.step();
    window.drop_at(at);
    window.run_steps(2);
}

/// Ticks a box, if it is not ticked yet.
fn tick(window: &mut Window, label: &str) {
    let checkbox = window.get_by_role_and_label(egui::Role::CheckBox, label);
    if checkbox.accesskit_node().toggled() != Some(egui::accesskit::Toggled::True) {
        click(window, label);
    }
}

#[test]
fn sections_across_a_drawn_line_give_the_cut_and_fill_between_two_layers_and_are_saved() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    // The later surface is 10 higher in the three rows north of the middle.
    let surface = |name: &str, raised: u8| {
        let path = at(name);
        test_files::write_bytes(
            &path,
            (30, 20, 1),
            (500_000.0, 4_983_000.0),
            10.0,
            |_, y, _| {
                if (7..10).contains(&y) {
                    10 + raised
                } else {
                    10
                }
            },
        );
        path
    };
    let (before, after) = (surface("before.tif", 0), surface("after.tif", 10));
    let mut window = open(&[&before, &after]);
    analyse(&mut window, "after");
    choose(&mut window, "Tool:", "Sections across a line");
    window.get_by_label("Draw a line on the map to see sections across it.");
    tick(&mut window, "Sections of after");
    tick(&mut window, "Sections of before");
    type_number(&mut window, "Every:", "20");
    type_number(&mut window, "Width:", "100");
    // 15 metres south of where it rises, so that the sections cover the three rows, in the part of the layer that the map shows beside the panels.
    let y = 4_982_885.0;
    click_place(&mut window, (500_070.0, y));
    click_place(&mut window, (500_230.0, y));
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "the sections", is_quiet);

    // Stopped, they are not cut again until that is asked for.
    let sectioning = &mut app(&mut window).analysing.sectioning;
    (sectioning.is_held, sectioning.every) = (true, Some(25.0));
    window.run_steps(2);
    click(&mut window, "Stop");
    wait(&mut window, "the end", is_quiet);
    app(&mut window).analysing.sectioning.is_held = false;
    window.run_steps(4);
    assert!(app(&mut window).analysing.sectioning.is_idle());
    click(&mut window, "Cut again");
    wait(&mut window, "the sections", is_quiet);
    let every = |window: &mut Window| app(window).analysing.sectioning.found().unwrap().every;
    assert_eq!(every(&mut window), 25.0);
    type_number(&mut window, "Every:", "20");
    wait(&mut window, "the sections", is_quiet);

    let found = app(&mut window)
        .analysing
        .sectioning
        .found()
        .unwrap()
        .clone();
    // On the ground, the line is a little longer than on a map of UTM.
    let length = found.sections.length;
    assert!((length - 160.0 / 0.9996).abs() < 1.0, "{length}");
    let count = found.sections.list.len();
    assert!(count == 9 || count == 10, "{count}");
    assert_eq!(found.names, ["after", "before"]);
    let (compared, grid) = found.compared.as_ref().unwrap();
    // 30 metres of each section are 10 higher.
    for area in &compared.areas {
        assert!(
            (area.fill - 300.0).abs() < 1.0 && area.cut == 0.0,
            "{area:?}"
        );
    }
    let fill = 300.0 * length;
    assert!(
        (compared.total.fill - fill).abs() < fill * 0.02,
        "{:?}",
        compared.total
    );
    assert!(
        (grid.fill - fill).abs() < fill * 0.02 && grid.cut < 1.0,
        "{grid:?}"
    );
    window.get_by_label_contains("sections 20 m apart and 100 m wide");
    window.get_by_label("From every pixel");
    assert!(app(&mut window).sections_shown().is_some());

    // The chart shows one section at a time, and the place under the pointer on the map.
    window.get_by_label("Section 1 of after, before");
    click(&mut window, "Next");
    window.get_by_label_contains(&format!("Section 2 of {count}, 20"));
    let chart = window.get_by_label("Section 2 of after, before").rect();
    // Past the numbers of the axis.
    window.hover_at(pos2(chart.left() + chart.width() * 0.15, chart.center().y));
    window.run_steps(4);
    let marked = app(&mut window).analysing.marked.unwrap();
    // Distances across are from the line, to the right.
    let left = ["-40.00 m", "-30.00 m"];
    assert!(left.iter().any(|it| window.query_by_label(it).is_some()));
    let second = found.sections.list[1].centre;
    assert!((marked.0 - second.0).abs() < 1.0, "{marked:?} {second:?}");
    // The left of the section is to the north, where the line goes east.
    assert!(marked.1 > y + 30.0, "{marked:?}");
    assert_eq!(app(&mut window).sections_shown().unwrap().1, 1);

    let context = window.ctx.clone();
    let save = |window: &mut Window, action: Action, name: &str| {
        let Action::SaveTable { table, sources, .. } = action else {
            panic!("not a table");
        };
        let chosen = at(name);
        app(window).write_table(*table, sources, &context, move || Ok(Some(chosen)));
        wait(window, "the table", is_quiet);
        fs::read_to_string(at(name)).unwrap()
    };
    assert!(is_enabled(&window, "Save as CSV") && is_enabled(&window, "Save as DXF"));
    let csv = save(&mut window, found.table(), "places.csv");
    let mut rows = csv.lines();
    assert_eq!(
        rows.next(),
        Some("\u{feff}section,along,offset,x,y,after,before")
    );
    let first: Vec<f64> = (rows.next().unwrap().split(','))
        .map(|number| number.parse().unwrap())
        .collect();
    let expected = [1.0, 0.0, -50.0, 500_070.0, y + 50.0 * 0.9996, 10.0, 10.0];
    let away = first
        .iter()
        .zip(expected)
        .map(|(one, other)| (one - other).abs());
    assert!(away.fold(0.0, f64::max) < 0.01, "{first:?}");
    let csv = save(&mut window, found.areas().unwrap(), "areas.csv");
    assert!(
        csv.starts_with("\u{feff}section,along,cut_area,fill_area"),
        "{csv}"
    );
    assert_eq!(csv.lines().count(), count + 1);
    let chosen = at("drawn");
    app(&mut window).write_sections(found.clone(), &context, move || Ok(Some(chosen)));
    wait(&mut window, "the drawing", is_quiet);
    let drawing = fs::read_to_string(at("drawn.dxf")).unwrap();
    assert!(drawing.contains("Section 1 at 0") && drawing.contains("\nafter\n"));

    // Against the other, the change is cut.
    choose(&mut window, "Earlier:", "after");
    wait(&mut window, "the sections", is_quiet);
    let found = app(&mut window)
        .analysing
        .sectioning
        .found()
        .unwrap()
        .clone();
    let (compared, grid) = found.compared.as_ref().unwrap();
    assert!((compared.total.cut - fill).abs() < fill * 0.02 && compared.total.fill == 0.0);
    assert!((grid.cut - fill).abs() < fill * 0.02, "{grid:?}");

    // One surface has nothing to compare.
    click(&mut window, "Sections of before");
    wait(&mut window, "the sections", is_quiet);
    let found = app(&mut window)
        .analysing
        .sectioning
        .found()
        .unwrap()
        .clone();
    assert!(found.compared.is_none() && found.names == ["after"]);
    assert!(window.query_by_label("Save the areas as CSV").is_none());
    assert!(window.query_by_label("Earlier:").is_none());

    // The sections are drawn on the map only while their tool is in use.
    choose(&mut window, "Tool:", "Profile along a line");
    assert!(app(&mut window).sections_shown().is_none());
    // Which shares the line and the layers: its box, and its chart.
    wait(&mut window, "the profile", is_quiet);
    assert_eq!(window.query_all_by_label("Profile of after").count(), 2);
}

#[test]
fn a_tool_says_that_heights_without_a_unit_count_in_feet() {
    let (_folder, path) = file(|path| {
        test_files::write_hills(path, 2229, (6_500_000.0, 2_000_000.0), (10.0, -10.0));
    });
    let mut window = open(&[&path]);
    let said = "They count as US survey feet, the unit of its coordinate system.";
    for tool in [
        "Volume",
        "Fill with water",
        "Viewshed",
        "Water flow",
        "What is not ground",
        "Terrain",
    ] {
        use_tool(&mut window, "map", tool);
        window.get_by_label_contains(said);
        assert!(
            window
                .query_by_label_contains("They count as metres")
                .is_none(),
            "{tool}"
        );
    }
    choose(&mut window, "Find:", "Aspect");
    assert!(window.query_by_label_contains(said).is_none());

    use_tool(&mut window, "map", "Volume");
    choose(&mut window, "Base:", "Typed height");
    choose(&mut window, "Within:", "Everything");
    write_in(&mut window, "Height:", "100");
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label("100.00 US survey foot");
    // In the tool and with the result.
    assert_eq!(window.get_all_by_label_contains(said).count(), 2);
}

#[test]
fn cut_and_fill_names_each_survey_whose_heights_count_in_feet() {
    let folder = tempfile::tempdir().unwrap();
    let (before, after) = (
        folder.path().join("may.tif"),
        folder.path().join("june.tif"),
    );
    for path in [&before, &after] {
        test_files::write_hills(path, 2229, (6_500_000.0, 2_000_000.0), (10.0, -10.0));
    }
    test_files::measure_in(&after, "ft");
    let mut window = open(&[&before, &after]);
    use_tool(&mut window, "june", "Cut and fill");
    click(&mut window, "Measure");
    wait(&mut window, "cut and fill", is_quiet);
    window.get_by_label("may: The file does not say what its heights are measured in. They count as US survey feet, the unit of its coordinate system.");
    assert!(
        window
            .query_by_label_contains("june: The file does not say")
            .is_none()
    );
}
