//! Points from tables of text: the dialog that asks how a table is read, and the layer it makes.

use geotiffy_core::{DecimalMark, LayerContent, Separator, TableColumn, TableReading};

use super::*;

const UTM: u32 = 32617;

/// Hills from 500000 to 500600 east and from 4499600 to 4500000 north.
fn hills(folder: &Path) -> PathBuf {
    let hills = folder.join("hills.tif");
    test_files::write_hills(&hills, UTM, (500_000.0, 4_500_000.0), (2.0, -2.0));
    hills
}

fn drop_table(window: &mut Window, file: &Path) {
    app(window).waiting.push_back(file.to_owned());
    wait(window, "the table", is_quiet);
}

fn vector_layer(window: &mut Window, place: usize) -> geotiffy_core::VectorLayer {
    match &app(window).map.layers()[place].data {
        LayerData::Vector(vector) => vector.as_ref().clone(),
        _ => panic!("not a vector"),
    }
}

/// Chooses from a list of the dialog, also while another table waits for its turn.
fn pick(window: &mut Window, list: &str, entry: &str) {
    (window.get_by_role_and_label(egui::Role::ComboBox, list)).click();
    window.run_steps(4);
    (window.get_by_role_and_label(egui::Role::Button, entry)).click();
    window.run_steps(4);
}

fn add(window: &mut Window) {
    click(window, "Add as a layer");
    wait(window, "the layer", is_quiet);
}

#[test]
fn a_table_becomes_a_layer_of_points_when_the_dialog_is_answered() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("survey.csv");
    let text =
        "nr;x;y;z;what\n1;500100,5;4499700;120,5;oak\n2;500300;4499800;;ash\n3;;4499900;1;gone\n";
    fs::write(&file, text).unwrap();
    let mut window = window();
    drop_table(&mut window, &file);
    // Nothing is a layer before the user has seen how the table is read.
    assert!(layers(&mut window).is_empty());
    window.get_by_label("Points from a table");
    window.get_by_label("survey.csv");
    window.get_by_label("2 of its 3 rows are points. The others are left out.");
    window.get_by_label("Eastings from 500100.5 to 500300, northings from 4499700 to 4499800.");
    assert!(is_enabled(&window, "Add as a layer"));
    add(&mut window);
    assert_eq!(layers(&mut window), ["survey"]);
    assert!(app(&mut window).table_dialog.is_none());
    let layer = vector_layer(&mut window, 0);
    assert_eq!(
        (layer.info.format, layer.info.features, layer.info.left_out),
        ("CSV", 2, 1)
    );
    assert_eq!(layer.info.heights, Some((120.5, 120.5)));
    assert_eq!(layer.assumed, None);
    let named = |name: &str| TableColumn::Named(name.to_owned());
    let reading = TableReading {
        separator: Separator::Semicolon,
        decimal: DecimalMark::Comma,
        has_header: true,
        east: named("x"),
        north: named("y"),
        height: Some(named("z")),
    };
    assert_eq!(layer.table, Some(reading.clone()));
    window.get_by_label("CSV, 2 features, points, no coordinate system");
    window.get_by_label("1 row of the table is no point, the first in line 4.");
    let id = app(&mut window).map.layers()[0].id();
    assert!(app(&mut window).tiles.pictures(id) > 0);

    // A project keeps how it was read, and "Reload" reads it so again.
    let project = app(&mut window).current_project();
    let LayerContent::Vector { table, .. } = &project.layers[0].content else {
        panic!("not a vector")
    };
    assert_eq!(table.as_ref(), Some(&reading));
    fs::write(&file, format!("{text}4;500500;4499900;99;elm\n")).unwrap();
    click(&mut window, "More for survey");
    click(&mut window, "Reload");
    wait(&mut window, "the file", is_quiet);
    assert!(app(&mut window).table_dialog.is_none());
    let layer = vector_layer(&mut window, 0);
    assert_eq!((layer.info.features, layer.table), (3, Some(reading)));
}

#[test]
fn a_table_without_a_header_is_read_so_that_its_points_fall_on_the_map() {
    let folder = tempfile::tempdir().unwrap();
    let hills = hills(folder.path());
    // The number of the point, the northing, the easting.
    let file = folder.path().join("bare.txt");
    fs::write(
        &file,
        "1 4499700 500100\n2 4499800 500300\n3 4499900 500500\n",
    )
    .unwrap();
    let mut window = open(&[&hills]);
    drop_table(&mut window, &file);
    window.get_by_label("All of its 3 rows are points.");
    window.get_by_label("They lie where the layers of the map are.");
    add(&mut window);
    assert_eq!(layers(&mut window), ["bare", "hills"]);
    let layer = vector_layer(&mut window, 0);
    let extent = layer.info.extent.unwrap();
    assert_eq!((extent.west, extent.north), (500_100.0, 4_499_900.0));
    let reading = layer.table.unwrap();
    assert_eq!(
        (reading.east, reading.north),
        (TableColumn::Numbered(3), TableColumn::Numbered(2))
    );
    assert!(!reading.has_header && reading.separator == Separator::Spaces);

    // Without a map nothing says which columns they are, so the user has to.
    let mut window = super::window();
    drop_table(&mut window, &file);
    window.get_by_label(
        "Choose the columns of easting and northing: nothing in the table says which they are.",
    );
    assert!(!is_enabled(&window, "Add as a layer"));
    choose(&mut window, "Easting", "column 3");
    assert!(!is_enabled(&window, "Add as a layer"));
    choose(&mut window, "Northing", "column 3");
    window.get_by_label("A column can be only one of easting, northing and height.");
    assert!(!is_enabled(&window, "Add as a layer"));
    choose(&mut window, "Northing", "column 2");
    window.get_by_label("Eastings from 500100 to 500500, northings from 4499700 to 4499900.");
    choose(&mut window, "Height", "column 1");
    add(&mut window);
    assert_eq!(vector_layer(&mut window, 0).info.heights, Some((1.0, 3.0)));
    let extent = vector_layer(&mut window, 0).info.extent.unwrap();
    assert_eq!((extent.west, extent.north), (500_100.0, 4_499_900.0));
}

#[test]
fn longitudes_and_latitudes_lie_on_a_map_in_metres() {
    let folder = tempfile::tempdir().unwrap();
    let hills = hills(folder.path());
    // Zone 17 has its middle at 81 degrees west: these are a few hundred metres east of it, 40.64 degrees north.
    let file = folder.path().join("trees.csv");
    fs::write(
        &file,
        "Lat,Lon,tree\n40.6487,-80.998,oak\n40.6490,-80.996,ash\n",
    )
    .unwrap();
    let mut window = open(&[&hills]);
    drop_table(&mut window, &file);
    window.get_by_label("They lie where the layers of the map are.");
    add(&mut window);
    let layer = vector_layer(&mut window, 0);
    assert_eq!(layer.assumed.as_ref().unwrap().epsg, Some(4326));
    let id = app(&mut window).map.layers()[0].id();
    let placed = app(&mut window).vector_extent(id).unwrap();
    let below = app(&mut window).map.layers()[1].id();
    let all = app(&mut window).position(below).unwrap().extent;
    assert!(
        (all.west..all.east).contains(&placed.west)
            && (all.south..all.north).contains(&placed.north),
        "{placed:?}"
    );

    // Taken to be in the system of the map, they are nowhere near, and the dialog says so before the layer is made.
    drop_table(&mut window, &file);
    click(
        &mut window,
        "The coordinate system of the map: WGS 84 / UTM zone 17N",
    );
    window.get_by_label(
        "None of them lies where the layers of the map are. Check the columns and the coordinate system.",
    );
    // Another system, by its code.
    let other = "Another, with the EPSG code:";
    (window.get_by_role_and_label(egui::Role::RadioButton, other)).click();
    window.run_steps(2);
    assert!(!is_enabled(&window, "Add as a layer"));
    write_in(&mut window, "Another, with the EPSG code:", "nothing");
    window.get_by_label("A code is a number, such as 25832");
    assert!(!is_enabled(&window, "Add as a layer"));
    write_in(&mut window, "Another, with the EPSG code:", "4326");
    window.get_by_label("They lie where the layers of the map are.");
    add(&mut window);
    assert_eq!(layers(&mut window), ["trees", "trees", "hills"]);
    assert_eq!(
        vector_layer(&mut window, 0).assumed.unwrap().epsg,
        Some(4326)
    );
}

#[test]
fn what_the_guess_gets_wrong_can_be_corrected_and_a_table_can_be_left() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    // A first row of numbers, which is a point and no header, though the names below it are no numbers.
    fs::write(at("mixed.csv"), "x,y,name\n1,2,a\n3,4,b\n").unwrap();
    fs::write(at("other.csv"), "x,y\n5,6\n").unwrap();
    let mut window = window();
    app(&mut window)
        .waiting
        .extend([at("mixed.csv"), at("other.csv")]);
    wait(&mut window, "the dialog", |app| app.table_dialog.is_some());
    window.run_steps(2);
    // One at a time: the second waits for the answer to the first.
    window.get_by_label("mixed.csv");
    window.get_by_label("All of its 2 rows are points.");
    click(&mut window, "The first row names the columns");
    window.get_by_label(
        "Choose the columns of easting and northing: nothing in the table says which they are.",
    );
    pick(&mut window, "Easting", "column 1");
    pick(&mut window, "Northing", "column 2");
    window.get_by_label("2 of its 3 rows are points. The others are left out.");
    // Read with semicolons it is one column, and no table of points.
    pick(&mut window, "Separator", "Semicolons");
    window.get_by_label(
        "Read like this, the table has fewer than two columns. Try another separator.",
    );
    assert!(!is_enabled(&window, "Add as a layer"));
    click(&mut window, "Cancel");
    wait(&mut window, "the next table", is_quiet);
    assert!(layers(&mut window).is_empty());
    window.get_by_label("other.csv");
    add(&mut window);
    assert_eq!(layers(&mut window), ["other"]);
    assert!(app(&mut window).messages.is_empty());
    // A table that could become a layer is left too.
    drop_table(&mut window, &at("other.csv"));
    assert!(is_enabled(&window, "Add as a layer"));
    click(&mut window, "Cancel");
    wait(&mut window, "the map", is_quiet);
    assert!(app(&mut window).table_dialog.is_none());
    assert_eq!(layers(&mut window), ["other"]);

    // What is no table of text is a message, and no dialog.
    fs::write(at("picture.csv"), b"x,y\n1,\x002\n").unwrap();
    drop_table(&mut window, &at("picture.csv"));
    assert!(app(&mut window).table_dialog.is_none());
    let messages = &app(&mut window).messages;
    assert!(
        messages.len() == 1 && messages[0].contains("not a table of text"),
        "{messages:?}"
    );
}

#[test]
fn a_project_opens_its_tables_without_asking_and_keeps_one_whose_columns_are_gone() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("survey.csv");
    fs::write(&file, "x,y\n500100,4499700\n500300,4499800\n").unwrap();
    let mut window = window();
    drop_table(&mut window, &file);
    add(&mut window);
    let project = app(&mut window).current_project();
    let saved = folder.path().join("site.geotiffy");
    project.save(&saved, false).unwrap();

    let mut window = open(&[&saved]);
    assert!(app(&mut window).table_dialog.is_none());
    assert_eq!(layers(&mut window), ["survey"]);
    assert_eq!(vector_layer(&mut window, 0).info.features, 2);
    assert_eq!(app(&mut window).current_project().layers, project.layers);

    // The table has other columns now: the layer keeps its place and says what it cannot find.
    fs::write(&file, "east,north\n500100,4499700\n").unwrap();
    let mut window = open(&[&saved]);
    assert_eq!(layers(&mut window), ["survey"]);
    let LayerData::Missing(missing) = &app(&mut window).map.layers()[0].data else {
        panic!("it was opened")
    };
    assert!(
        missing.reason.contains("it has no column x"),
        "{}",
        missing.reason
    );
    assert_eq!(app(&mut window).current_project().layers, project.layers);
}
