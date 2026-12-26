//! The panel "Bookmarks", and the bookmarks of projects.

use super::*;

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

/// Types a name into the field that has the keys, and ends it.
pub(super) fn type_name(window: &mut Window, name: &str) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.event(egui::Event::Text(name.into()));
    window.step();
    window.key_press(Key::Enter);
    window.run_steps(2);
}

/// Opens or closes the panel with the button of the toolbar, which has the name of the panel's title.
pub(super) fn toggle_panel(window: &mut Window) {
    let is_button = |node: &egui_kittest::Node<'_>| {
        node.accesskit_node().role() == egui::accesskit::Role::Button
    };
    window
        .get_all_by_label("Bookmarks")
        .find(is_button)
        .unwrap()
        .click();
    window.run_steps(4);
}

fn bookmarks(window: &mut Window) -> Vec<String> {
    let bookmarks = app(window).bookmarks.iter();
    bookmarks.map(|bookmark| bookmark.name.clone()).collect()
}

fn bookmark(window: &mut Window, name: &str) -> geotiffy_core::Bookmark {
    let mut bookmarks = app(window).bookmarks.iter();
    bookmarks.find(|it| it.name == name).unwrap().clone()
}

fn area(window: &mut Window) -> Area {
    let here = &app(window).here;
    here.view.unwrap().area(here.canvas)
}

/// Moves the view in use, which the history keeps once it has settled.
fn move_view(window: &mut Window, by: f64, scale: f64) {
    let view = &mut app(window).here.view;
    let now = view.unwrap();
    *view = Some(View {
        centre: (now.centre.0 + by, now.centre.1 - by),
        scale: now.scale * scale,
    });
    window.run_steps(30);
}

/// Whether the view shows the whole of the area and no more than it needs: as wide or as high as it, to a hundredth.
fn fits(shown: Area, area: Area) -> bool {
    let margin = 1e-6 * shown.width().max(shown.height());
    let holds = shown.west <= area.west + margin
        && shown.east >= area.east - margin
        && shown.south <= area.south + margin
        && shown.north >= area.north - margin;
    let close = |one: f64, other: f64| (one - other).abs() <= other * 0.01;
    holds && (close(shown.width(), area.width()) || close(shown.height(), area.height()))
}

#[test]
fn a_bookmark_keeps_the_place_of_the_view_in_use_and_goes_back_there_and_is_updated_renamed_and_deleted()
 {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    toggle_panel(&mut window);
    window.get_by_label_contains("None yet.");
    // Kept under the name typed into the field, which has the keys at once.
    click(&mut window, "Add a bookmark");
    type_name(&mut window, "Hills");
    assert_eq!(bookmarks(&mut window), ["Hills"]);
    let kept = bookmark(&mut window, "Hills");
    assert_eq!(kept.area, area(&mut window));
    assert_eq!(kept.crs.as_ref(), app(&mut window).map.crs());
    assert_eq!(kept.camera, None);

    // Going there fits the place in the view, and Back goes to where the view was.
    move_view(&mut window, 300.0, 0.25);
    let moved = app(&mut window).here.view;
    click(&mut window, "Bookmark Hills");
    assert!(fits(area(&mut window), kept.area));
    window.run_steps(30);
    click(&mut window, "Back");
    assert_eq!(app(&mut window).here.view, moved);

    // Escape keeps the name it was given.
    click(&mut window, "Add a bookmark");
    window.key_press(Key::Escape);
    window.run_steps(2);
    assert_eq!(bookmarks(&mut window), ["Hills", "Bookmark 1"]);
    assert_eq!(bookmark(&mut window, "Bookmark 1").area, area(&mut window));

    // Updated, it keeps where the view is now.
    move_view(&mut window, -500.0, 2.0);
    click(&mut window, "More for the bookmark Hills");
    click(&mut window, "Update");
    assert_eq!(bookmark(&mut window, "Hills").area, area(&mut window));
    // A name that another one has is refused.
    click(&mut window, "More for the bookmark Bookmark 1");
    click(&mut window, "Rename");
    type_name(&mut window, "Hills");
    assert_eq!(bookmarks(&mut window), ["Hills", "Bookmark 1"]);
    click(&mut window, "More for the bookmark Bookmark 1");
    click(&mut window, "Rename");
    type_name(&mut window, "Valley");
    assert_eq!(bookmarks(&mut window), ["Hills", "Valley"]);
    click(&mut window, "More for the bookmark Hills");
    click(&mut window, "Delete");
    assert_eq!(bookmarks(&mut window), ["Valley"]);
    toggle_panel(&mut window);
    assert!(window.query_by_label("Add a bookmark").is_none());
}

#[test]
fn a_bookmark_kept_in_another_coordinate_system_shows_its_place_and_one_the_map_cannot_reach_says_so()
 {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    toggle_panel(&mut window);
    // A square of the hills in degrees: the bounds of the corners of 500100 to 500200 east and 4982800 to 4982900 north in
    // zone 31, from pyproj 3.8.0 with PROJ 9.8.1. The zone's middle meridian runs through it, so they stay a square there.
    let degrees = Crs::from_epsg(4326).unwrap();
    let in_degrees = Area {
        west: 3.001_268_759,
        south: 44.998_646_080,
        east: 3.002_537_558,
        north: 44.999_546_294,
    };
    app(&mut window).bookmarks = vec![
        geotiffy_core::Bookmark {
            name: "Middle".into(),
            area: in_degrees,
            crs: Some(degrees.clone()),
            camera: None,
        },
        geotiffy_core::Bookmark {
            name: "Beyond".into(),
            area: Area {
                west: 3.0,
                south: 91.0,
                east: 4.0,
                north: 95.0,
            },
            crs: Some(degrees),
            camera: None,
        },
    ];
    window.run_steps(2);
    click(&mut window, "Bookmark Middle");
    let shown = area(&mut window);
    let middle = shown.centre();
    assert!(
        (middle.0 - 500_150.0).abs() < 1.0 && (middle.1 - 4_982_850.0).abs() < 1.0,
        "{middle:?}"
    );
    assert!(
        (shown.width().min(shown.height()) - 100.0).abs() < 2.0,
        "{shown:?}"
    );
    let before = app(&mut window).here.view;
    click(&mut window, "Bookmark Beyond");
    assert_eq!(app(&mut window).here.view, before);
    let messages = &app(&mut window).messages;
    assert!(
        messages
            .iter()
            .any(|it| it.starts_with("Cannot go there: the bookmark Beyond lies where")),
        "{messages:?}"
    );
}

#[test]
fn the_project_keeps_its_bookmarks_which_are_a_change_and_a_new_map_has_none() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    toggle_panel(&mut window);
    click(&mut window, "Add a bookmark");
    type_name(&mut window, "Hills");
    let kept = bookmark(&mut window, "Hills");
    let context = window.ctx.clone();
    let file = folder.path().join("hills.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    assert!(!app(&mut window).project_has_changes());
    let saved = Project::load(&file).unwrap().arranged.bookmarks;
    assert_eq!(saved, std::slice::from_ref(&kept));
    click(&mut window, "Add a bookmark");
    window.key_press(Key::Escape);
    window.run_steps(2);
    assert!(app(&mut window).project_has_changes());
    click(&mut window, "More for the bookmark Bookmark 1");
    click(&mut window, "Delete");
    assert!(!app(&mut window).project_has_changes());

    app(&mut window).leave(Leaving::New, &context);
    window.run_steps(2);
    assert!(bookmarks(&mut window).is_empty());
    app(&mut window).waiting.push_back(file.clone());
    wait(&mut window, "the project", is_quiet);
    assert_eq!(app(&mut window).bookmarks, [kept]);
    assert!(!app(&mut window).project_has_changes());
}

#[test]
fn in_3d_a_bookmark_keeps_the_camera_and_one_without_looks_at_its_middle_from_the_same_direction() {
    let (_folder, mut window) = super::scene3d::hills_in_3d();
    toggle_panel(&mut window);
    click(&mut window, "Add a bookmark");
    type_name(&mut window, "Above");
    let camera = |window: &mut Window| app(window).here.scene.as_ref().unwrap().camera;
    let kept = camera(&mut window);
    assert_eq!(bookmark(&mut window, "Above").camera, Some(kept));
    let seen = bookmark(&mut window, "Above").area;
    assert_eq!(seen.centre(), kept.target);

    let scene = app(&mut window).here.scene.as_mut().unwrap();
    scene.camera.heading += 1.0;
    scene.camera.tilt /= 2.0;
    scene.camera.distance *= 3.0;
    scene.camera.target.0 += 200.0;
    let turned = scene.camera;
    window.run_steps(2);
    click(&mut window, "Bookmark Above");
    assert_eq!(camera(&mut window), kept);

    // One kept in 2D: its middle, from far enough for all of it, as the camera looked.
    app(&mut window).here.scene.as_mut().unwrap().camera = turned;
    let flat = Area {
        west: 500_050.0,
        south: 4_982_700.0,
        east: 500_250.0,
        north: 4_982_800.0,
    };
    let crs = app(&mut window).map.crs().cloned();
    app(&mut window).bookmarks.push(geotiffy_core::Bookmark {
        name: "Flat".into(),
        area: flat,
        crs,
        camera: None,
    });
    window.run_steps(2);
    click(&mut window, "Bookmark Flat");
    let now = camera(&mut window);
    assert_eq!(now.target, flat.centre());
    assert_eq!((now.heading, now.tilt), (turned.heading, turned.tilt));
    // Each unit of the map is a little more than a metre on the ground, by the scale of the zone there.
    let across = app(&mut window)
        .here
        .scene
        .as_ref()
        .unwrap()
        .ground
        .metres_per_unit
        .0;
    assert!(
        (now.distance - 200.0 * across * 1.3).abs() < 1e-6,
        "{now:?}"
    );
}
