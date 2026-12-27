//! The list "Tool:" of the panel "Analyse", with its search.

use super::*;

const SEARCH: &str = "Search the tools";

/// The tool that is chosen in a list.
fn tool(window: &Window, list: &str) -> String {
    let list = window.get_by_role_and_label(egui::Role::ComboBox, list);
    list.accesskit_node().value().unwrap().to_string()
}

fn open_list(window: &mut Window, list: &str) {
    window
        .get_by_role_and_label(egui::Role::ComboBox, list)
        .click();
    window.run_steps(4);
}

fn search(window: &mut Window, text: &str) {
    window.get_by_label(SEARCH).type_text(text);
    window.run_steps(4);
}

fn press(window: &mut Window, key: egui::Key) {
    window.key_press(key);
    window.run_steps(4);
}

fn is_listed(window: &Window, name: &str) -> bool {
    let entries = window.query_all_by_role_and_label(egui::Role::Button, name);
    entries.count() > 0
}

fn analysing_hills_and_fields() -> (TempDir, Window) {
    let folder = tempfile::tempdir().unwrap();
    let (raster, fields) = (
        folder.path().join("map.tif"),
        folder.path().join("fields.geojson"),
    );
    test_files::write(&raster, "ZSTD");
    write_fields(&fields, &[("north", 0.0, 0.0, 5.0)]);
    let mut window = open(&[&raster, &fields]);
    analyse(&mut window, "map");
    (folder, window)
}

#[test]
fn a_tool_is_found_by_a_word_and_chosen_with_the_keyboard_alone() {
    let (_folder, mut window) = analysing_hills_and_fields();
    open_list(&mut window, "Tool:");
    window.get_by_label("Measure and check");
    // The field takes what is typed without a click.
    assert!(window.get_by_label(SEARCH).is_focused());
    search(&mut window, "stockpile");
    assert!(is_listed(&window, "Volume") && !is_listed(&window, "Contours"));
    assert!(window.query_by_label("Measure and check").is_none());
    press(&mut window, egui::Key::Enter);
    assert_eq!(tool(&window, "Tool:"), "Volume");
    assert!(window.query_by_label(SEARCH).is_none());

    // The next time it begins at the tool in use, with an empty field. The arrows go from there.
    open_list(&mut window, "Tool:");
    assert!(is_listed(&window, "Contours"));
    press(&mut window, egui::Key::ArrowDown);
    press(&mut window, egui::Key::ArrowDown);
    press(&mut window, egui::Key::ArrowUp);
    press(&mut window, egui::Key::Enter);
    assert_eq!(tool(&window, "Tool:"), "Cut and fill");

    open_list(&mut window, "Tool:");
    search(&mut window, "slope");
    press(&mut window, egui::Key::Escape);
    assert!(window.query_by_label(SEARCH).is_none());
    assert_eq!(tool(&window, "Tool:"), "Cut and fill");
}

#[test]
fn a_search_opens_a_shape_tool_directly_and_one_without_results_says_so() {
    let (_folder, mut window) = analysing_hills_and_fields();
    open_list(&mut window, "Tool:");
    assert!(!is_listed(&window, "Voronoi polygons"));
    search(&mut window, "thiessen");
    window
        .get_by_role_and_label(egui::Role::Button, "Voronoi polygons")
        .click();
    window.run_steps(4);
    assert_eq!(tool(&window, "Tool:"), "Shape tools");
    assert_eq!(tool(&window, "Make:"), "Voronoi polygons");

    open_list(&mut window, "Make:");
    window.get_by_label("Joins and counts");
    search(&mut window, "espresso");
    window.get_by_label_contains("No tool is found by that.");
    press(&mut window, egui::Key::Enter);
    press(&mut window, egui::Key::Escape);
    assert_eq!(tool(&window, "Make:"), "Voronoi polygons");
}

#[test]
fn a_tool_whose_layer_is_not_on_the_map_is_found_and_says_what_it_needs() {
    let (_folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    analyse(&mut window, "map");
    open_list(&mut window, "Tool:");
    assert!(!is_listed(&window, "Heatmap"));
    search(&mut window, "heatmap");
    assert!(!is_enabled(&window, "Heatmap"));
    window.get_by_label("Needs a layer of points, lines or polygons on the map.");
    press(&mut window, egui::Key::Enter);
    press(&mut window, egui::Key::Escape);
    assert_eq!(tool(&window, "Tool:"), "Histogram");
    // For several tools it is said once.
    open_list(&mut window, "Tool:");
    search(&mut window, "polygons");
    assert!(is_listed(&window, "Rasterize") && is_listed(&window, "Voronoi polygons"));
    window.get_by_label("Needs a layer of points, lines or polygons on the map.");
}
