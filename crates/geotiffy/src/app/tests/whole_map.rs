//! The panel "Whole map".

use super::*;

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

/// Opens or closes the panel with the button of the toolbar, which has the name of the panel's title.
fn toggle_panel(window: &mut Window) {
    let is_button = |node: &egui_kittest::Node<'_>| {
        node.accesskit_node().role() == egui::accesskit::Role::Button
    };
    window
        .get_all_by_label("Whole map")
        .find(is_button)
        .unwrap()
        .click();
    window.run_steps(4);
}

/// The place of the map at a part of the picture, from its top left corner, and the point of the window there.
fn place_on_picture(window: &mut Window, across: f32, down: f32) -> ((f64, f64), egui::Pos2) {
    let rect = window.get_by_label("The whole map").rect();
    let (area, _) = app(window).whole_map.shown().unwrap();
    let point = rect.min + vec2(across * rect.width(), down * rect.height());
    let place = (
        area.west + f64::from(across) * area.width(),
        area.north - f64::from(down) * area.height(),
    );
    (place, point)
}

fn press_and_let_go(window: &mut Window, from: egui::Pos2, to: egui::Pos2) {
    window.hover_at(from);
    window.step();
    window.drag_at(from);
    window.step();
    for step in 1..=4 {
        window.hover_at(from + (to - from) * step as f32 / 4.0);
        window.step();
    }
    window.drop_at(to);
    window.run_steps(2);
}

/// Whether two places are within a pixel of the picture of each other.
fn close(one: (f64, f64), other: (f64, f64), pixel: f64) -> bool {
    (one.0 - other.0).abs() <= pixel && (one.1 - other.1).abs() <= pixel
}

#[test]
fn the_whole_map_draws_every_layer_shown_over_all_of_them_and_again_when_one_is_hidden() {
    let (folder, path) = hills();
    let other = folder.path().join("other.tif");
    test_files::write_hills(&other, 32631, (502_000.0, 4_985_000.0), (10.0, -10.0));
    let mut window = open(&[&path, &other]);
    let all = app(&mut window).everything().unwrap();
    toggle_panel(&mut window);
    wait(&mut window, "the whole map", |app| {
        is_quiet(app) && app.whole_map.shown().is_some()
    });
    let (area, [width, height]) = app(&mut window).whole_map.shown().unwrap();
    assert_eq!(area, all);
    // The shape of the extent, as wide as the panel lets it be.
    let shape = all.width() / all.height();
    assert!(
        (width as f64 / height as f64 - shape).abs() < 0.05 * shape,
        "{width} x {height}"
    );
    let rect = window.get_by_label("The whole map").rect();
    assert!((rect.width() - width as f32).abs() <= 1.0, "{rect:?}");
    let layers: Vec<LayerId> = app(&mut window)
        .map
        .layers()
        .iter()
        .rev()
        .map(|it| it.id())
        .collect();
    assert_eq!(app(&mut window).whole_map.drawn_layers(), layers);

    // Hidden, a layer is left out, and the picture is drawn again.
    click(&mut window, "Show other");
    window.run_steps(40);
    wait(&mut window, "the whole map", is_quiet);
    assert_eq!(app(&mut window).whole_map.drawn_layers(), [layers[0]]);
    toggle_panel(&mut window);
    assert!(app(&mut window).whole_map.shown().is_none());
}

#[test]
fn a_click_or_a_drag_on_the_whole_map_moves_the_middle_of_the_view_in_use_there_keeping_its_scale()
{
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    let view = &mut app(&mut window).here.view;
    view.as_mut().unwrap().scale /= 4.0;
    let scale = view.unwrap().scale;
    toggle_panel(&mut window);
    wait(&mut window, "the whole map", |app| {
        is_quiet(app) && app.whole_map.shown().is_some()
    });
    let (area, [width, _]) = app(&mut window).whole_map.shown().unwrap();
    let pixel = area.width() / width as f64 * 1.5;
    let (place, point) = place_on_picture(&mut window, 0.25, 0.75);
    press_and_let_go(&mut window, point, point);
    let view = app(&mut window).here.view.unwrap();
    assert!(
        close(view.centre, place, pixel),
        "{:?} against {place:?}",
        view.centre
    );
    assert_eq!(view.scale, scale);
    let (to, end) = place_on_picture(&mut window, 0.8, 0.3);
    press_and_let_go(&mut window, point, end);
    let view = app(&mut window).here.view.unwrap();
    assert!(
        close(view.centre, to, pixel),
        "{:?} against {to:?}",
        view.centre
    );
    assert_eq!(view.scale, scale);
}

#[test]
fn in_3d_a_click_on_the_whole_map_moves_what_the_camera_looks_at() {
    let (_folder, mut window) = super::scene3d::hills_in_3d();
    toggle_panel(&mut window);
    wait(&mut window, "the whole map", |app| {
        is_quiet(app) && app.whole_map.shown().is_some()
    });
    let before = app(&mut window).here.scene.as_ref().unwrap().camera;
    let (area, [width, _]) = app(&mut window).whole_map.shown().unwrap();
    let (place, point) = place_on_picture(&mut window, 0.3, 0.6);
    press_and_let_go(&mut window, point, point);
    let camera = app(&mut window).here.scene.as_ref().unwrap().camera;
    assert!(
        close(camera.target, place, area.width() / width as f64 * 1.5),
        "{camera:?}"
    );
    assert_eq!(
        (camera.distance, camera.heading, camera.tilt),
        (before.distance, before.heading, before.tilt)
    );
}

#[test]
fn the_whole_map_of_an_empty_map_says_that_it_has_no_layers() {
    let mut window = window();
    toggle_panel(&mut window);
    window.get_by_label("The map has no layers yet.");
    assert!(window.query_by_label("The whole map").is_none());
}
