//! The chosen layer, whose row in the panel "Layers" has the buttons of the panels.

use super::*;

/// The layers whose rows have a button.
fn with_button(window: &mut Window, button: &str) -> Vec<String> {
    let names = layers(window);
    let has_it = |name: &String| {
        let label = format!("{button} of {name}");
        window.query_by_label(&label).is_some()
    };
    names.into_iter().filter(has_it).collect()
}

/// The layer that a list has chosen.
fn in_list(window: &Window, list: &str) -> Option<String> {
    let list = window.query_by_role_and_label(egui::Role::ComboBox, list)?;
    list.accesskit_node().value().map(|it| it.to_string())
}

/// Two rasters, "low" and "high", and polygons, "fields", in the order in which they are opened.
fn three_layers(folder: &TempDir) -> [PathBuf; 3] {
    let at = |name: &str| folder.path().join(name);
    let files = [at("low.tif"), at("high.tif"), at("fields.geojson")];
    test_files::write(&files[0], "ZSTD");
    test_files::write(&files[1], "ZSTD");
    write_fields(&files[2], &[("north", 0.0, 0.0, 5.0)]);
    files
}

#[test]
fn a_layer_is_chosen_when_it_is_opened_or_its_name_is_clicked_and_the_panel_style_follows() {
    let folder = tempfile::tempdir().unwrap();
    let files = three_layers(&folder);
    let mut window = open(&[&files[0], &files[1]]);
    assert_eq!(layers(&mut window), ["high", "low"]);
    assert_eq!(with_button(&mut window, "Style"), ["high"]);

    open_panel(&mut window, "low", "Style");
    open_panel(&mut window, "low", "Export");
    assert_eq!(with_button(&mut window, "Style"), ["low"]);
    let lists = |window: &Window| {
        let lists = window.query_all_by_role_and_label(egui::Role::ComboBox, "Layer:");
        lists
            .filter_map(|list| list.accesskit_node().value().map(|it| it.to_string()))
            .collect::<Vec<_>>()
    };
    assert_eq!(lists(&window), ["low", "low"]);
    // The panel "Export" may be half filled in, so it stays with its layer until its button is pressed.
    click(&mut window, "Layer high");
    assert_eq!(lists(&window), ["high", "low"]);
    click(&mut window, "Export of high");
    assert_eq!(lists(&window), ["high", "high"]);

    // A layer chosen in the panel "Style" is chosen in the list of layers too.
    click(&mut window, "Close the panel Export");
    choose(&mut window, "Layer:", "low");
    assert_eq!(with_button(&mut window, "Style"), ["low"]);

    app(&mut window).waiting.push_back(files[2].clone());
    wait(&mut window, "the polygons", is_quiet);
    assert_eq!(with_button(&mut window, "Style"), ["fields"]);
    assert_eq!(with_button(&mut window, "Table"), ["fields"]);
    assert!(with_button(&mut window, "Export").is_empty());
}

#[test]
fn when_the_chosen_layer_is_removed_the_one_in_its_place_is_chosen() {
    let folder = tempfile::tempdir().unwrap();
    let files = three_layers(&folder);
    let mut window = open(&[&files[0], &files[1], &files[2]]);
    assert_eq!(layers(&mut window), ["fields", "high", "low"]);
    click(&mut window, "Layer high");
    let mut remove = |layer: &str| {
        click(&mut window, &format!("More for {layer}"));
        click(&mut window, "Remove from the map");
        window.run_steps(2);
        with_button(&mut window, "Style")
    };
    assert_eq!(remove("high"), ["low"]);
    // Another one that is removed changes nothing.
    assert_eq!(remove("fields"), ["low"]);
    assert!(remove("low").is_empty());

    // The last one gives way to the one above it.
    let mut window = open(&[&files[0], &files[1], &files[2]]);
    click(&mut window, "Layer low");
    click(&mut window, "More for low");
    click(&mut window, "Remove from the map");
    assert_eq!(with_button(&mut window, "Style"), ["high"]);
}

#[test]
fn a_project_opens_with_its_top_layer_chosen() {
    let folder = tempfile::tempdir().unwrap();
    let files = three_layers(&folder);
    let mut window = open(&[&files[0], &files[1]]);
    let project = folder.path().join("site.geotiffy");
    let (context, at) = (window.ctx.clone(), project.clone());
    app(&mut window).save_project_with(None, &context, move || Ok(Some((at, false))));
    wait(&mut window, "the project", |app| {
        app.saving_project.is_none()
    });

    let mut window = open(&[&project]);
    assert_eq!(layers(&mut window), ["high", "low"]);
    assert_eq!(with_button(&mut window, "Style"), ["high"]);
}

#[test]
fn a_basemap_can_be_chosen_and_has_no_buttons_and_no_style() {
    let folder = tempfile::tempdir().unwrap();
    let files = three_layers(&folder);
    let mut window = open(&[&files[0]]);
    click(&mut window, "Style of low");
    click(&mut window, "More for the panel Layers");
    click(&mut window, "Add a basemap");
    click(&mut window, "OpenStreetMap");
    // It lies below what is worked on, which stays chosen.
    assert_eq!(with_button(&mut window, "Style"), ["low"]);

    click(&mut window, "Layer OpenStreetMap");
    assert!(with_button(&mut window, "Style").is_empty());
    let list = in_list(&window, "Layer:");
    assert_eq!(list.as_deref(), Some("OpenStreetMap"));
    window.get_by_label("It has no style.");
}

#[test]
fn the_menu_of_a_layer_has_only_what_can_work_for_it() {
    let folder = tempfile::tempdir().unwrap();
    let files = three_layers(&folder);
    let mut window = open(&[&files[0], &files[2]]);
    let all = [
        "Find the file",
        "Zoom to layer",
        "Actual size",
        "Style",
        "Table",
        "Analyse",
        "Edit",
        "Export",
        "Compare with",
        "About this file",
        "Save as",
        "Reload",
        "Remove from the map",
        "Rename",
        "Scales",
    ];
    let mut menu = |layer: &str| {
        // The toolbar has some of the same words.
        let count = |window: &Window| all.map(|entry| window.query_all_by_label(entry).count());
        let before = count(&window);
        click(&mut window, &format!("More for {layer}"));
        let entries = count(&window)
            .iter()
            .zip(before)
            .map(|(now, before)| *now > before)
            .collect::<Vec<_>>();
        window.key_press(egui::Key::Escape);
        window.run_steps(4);
        let shown = all.iter().zip(entries).filter(|(_, is_shown)| *is_shown);
        shown.map(|(entry, _)| *entry).collect::<Vec<_>>()
    };
    let raster = [
        "Zoom to layer",
        "Actual size",
        "Compare with",
        "About this file",
        "Reload",
        "Remove from the map",
        "Rename",
        "Scales",
    ];
    assert_eq!(menu("low"), raster);
    let features = [
        "Zoom to layer",
        "Save as",
        "Reload",
        "Remove from the map",
        "Rename",
        "Scales",
    ];
    assert_eq!(menu("fields"), features);
}

#[test]
fn a_layer_is_chosen_and_its_panel_opened_with_the_keyboard() {
    let folder = tempfile::tempdir().unwrap();
    let files = three_layers(&folder);
    let mut window = open(&[&files[0], &files[1]]);
    for label in ["Layer low", "Style of low"] {
        window.get_by_label(label).focus();
        window.step();
        window.key_press(egui::Key::Enter);
        window.run_steps(4);
    }
    assert!(app(&mut window).panels[STYLE].is_open);
    let list = in_list(&window, "Layer:");
    assert_eq!(list.as_deref(), Some("low"));
}
