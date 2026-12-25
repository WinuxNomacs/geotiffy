//! Groups in the panel "Layers".

use super::editing::{change_pixel, open_to_edit, press};
use super::*;
use geotiffy_core::Listed;

/// Three rasters, high on top, then middle and low.
pub(super) fn open_three() -> (TempDir, Window) {
    let folder = tempfile::tempdir().unwrap();
    let files = ["low", "middle", "high"].map(|name| {
        let path = folder.path().join(format!("{name}.tif"));
        test_files::write(&path, "ZSTD");
        path
    });
    let mut window = open(&[&files[0], &files[1], &files[2]]);
    assert_eq!(layers(&mut window), ["high", "middle", "low"]);
    (folder, window)
}

/// The rows of the list of layers, each with a dot for each group it is in, and groups in brackets.
pub(super) fn rows(window: &mut Window) -> String {
    let map = &app(window).map;
    let rows = map.rows().iter().map(|at| {
        let name = match at.row {
            Listed::Layer(id) => map.layer(id).unwrap().name.clone(),
            Listed::Group(id) => format!("[{}]", map.group(id).unwrap().name),
        };
        format!("{}{name}", ".".repeat(at.depth))
    });
    rows.collect::<Vec<_>>().join(" ")
}

/// Makes a group with the panel's menu, and types its name, which can be typed at once.
pub(super) fn new_group(window: &mut Window, name: &str) {
    click(window, "More for the panel Layers");
    click(window, "New group");
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.event(egui::Event::Text(name.into()));
    window.step();
    window.key_press(Key::Enter);
    window.run_steps(2);
}

/// Drags by a handle to a place that is found once the drag has begun.
fn drag_to(window: &mut Window, handle: &str, to: impl Fn(&Window) -> egui::Pos2) {
    let from = window.get_by_label(handle).rect().center();
    window.hover_at(from);
    window.step();
    window.drag_at(from);
    window.step();
    window.hover_at(from + vec2(0.0, 12.0));
    window.run_steps(2);
    let to = to(window);
    window.hover_at(to);
    window.run_steps(2);
    window.drop_at(to);
    window.run_steps(2);
}

#[test]
fn a_new_group_is_named_at_once_and_a_layer_moved_up_goes_into_it_and_is_hidden_with_it() {
    let (_folder, mut window) = open_three();
    new_group(&mut window, "Hills");
    assert_eq!(rows(&mut window), "[Hills] high middle low");
    window.get_by_label("No layers yet: drag them here");
    click(&mut window, "More for high");
    click(&mut window, "Move up");
    assert_eq!(rows(&mut window), "[Hills] .high middle low");
    click(&mut window, "Show Hills");
    assert!(app(&mut window).map.layers()[0].is_in_hidden_group());
    window.get_by_label("Not drawn: its group is hidden");
    assert_eq!(app(&mut window).order(1.0).unwrap().layers.len(), 2);
    // Folded, its layers are not listed.
    click(&mut window, "Fold Hills");
    assert!(window.query_by_label("Show high").is_none());
    window.get_by_label("1 layer");
    click(&mut window, "Open Hills");
    click(&mut window, "Show Hills");
    assert!(!app(&mut window).map.layers()[0].is_in_hidden_group());
    assert_eq!(app(&mut window).order(1.0).unwrap().layers.len(), 3);
    // Out of the top of the group, and back to where it was.
    click(&mut window, "More for high");
    click(&mut window, "Move up");
    assert_eq!(rows(&mut window), "high [Hills] middle low");
}

#[test]
fn a_layer_dropped_on_an_open_group_goes_into_it_and_one_dropped_below_the_list_leaves_every_group()
{
    let (_folder, mut window) = open_three();
    new_group(&mut window, "Hills");
    drag_to(&mut window, "Drag low", |window| {
        // The lower half of the row of the group.
        let empty = window.get_by_label("No layers yet: drag them here");
        empty.rect().center()
    });
    assert_eq!(rows(&mut window), "[Hills] .low high middle");
    drag_to(&mut window, "Drag middle", |window| {
        window.get_by_label("Show low").rect().center()
    });
    assert_eq!(rows(&mut window), "[Hills] .middle .low high");
    drag_to(&mut window, "Drag middle", |window| {
        window
            .get_by_label("The bottom of the list")
            .rect()
            .center()
    });
    assert_eq!(rows(&mut window), "[Hills] .low high middle");
    // A group never goes inside itself.
    drag_to(&mut window, "Drag Hills", |window| {
        window.get_by_label("Show low").rect().center()
    });
    assert_eq!(rows(&mut window), "[Hills] .low high middle");
    assert_eq!(layers(&mut window), ["low", "high", "middle"]);
}

#[test]
fn a_group_ungrouped_leaves_its_layers_and_one_removed_takes_them() {
    let (_folder, mut window) = open_three();
    new_group(&mut window, "Hills");
    click(&mut window, "More for high");
    click(&mut window, "Move up");
    click(&mut window, "More for Hills");
    click(&mut window, "Ungroup");
    assert_eq!(rows(&mut window), "high middle low");
    new_group(&mut window, "Hills");
    click(&mut window, "More for high");
    click(&mut window, "Move up");
    click(&mut window, "More for Hills");
    click(&mut window, "Remove with its layers");
    wait(&mut window, "the layers", is_quiet);
    assert_eq!(rows(&mut window), "middle low");
}

#[test]
fn removing_a_group_asks_first_about_the_edits_of_its_layers() {
    let (_folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_to_edit(&path);
    change_pixel(&mut window, "5");
    new_group(&mut window, "Hills");
    click(&mut window, "More for map");
    click(&mut window, "Move up");
    assert_eq!(rows(&mut window), "[Hills] .map");
    click(&mut window, "More for Hills");
    click(&mut window, "Remove with its layers");
    window.get_by_label("The layer map has edits that are not saved.");
    assert_eq!(rows(&mut window), "[Hills] .map");
    press(&mut window, "Remove without saving");
    assert_eq!(rows(&mut window), "");
}
