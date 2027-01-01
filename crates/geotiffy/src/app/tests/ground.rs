//! The ground of the map: the layer whose heights count for the 3D view, the tools and a click, whatever lies on top of it.

use super::analysing::use_tool;
use super::scene3d::in_3d;
use super::*;
use crate::app::ground::Likeness;
use crate::app::layers::Action;

const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);

/// The hills, and a photo of the same place.
fn survey() -> (TempDir, PathBuf, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let (surface, photo) = (
        folder.path().join("surface.tif"),
        folder.path().join("photo.tif"),
    );
    test_files::write_hills(&surface, 32631, CORNER, (10.0, -10.0));
    test_files::write_photograph(&photo, false);
    test_files::lie_at(&photo, 32631, &[CORNER.0, 10.0, 0.0, CORNER.1, 0.0, -10.0]);
    (folder, surface, photo)
}

pub(super) fn open_more(window: &mut Window, file: &Path) {
    app(window).waiting.push_back(file.to_owned());
    wait(window, "one more file", is_quiet);
    window.run_steps(2);
}

fn name_of(window: &mut Window, layer: Option<LayerId>) -> Option<String> {
    Some(app(window).map.layer(layer?)?.name.clone())
}

fn ground(window: &mut Window) -> Option<String> {
    let ground = app(window).ground.layer();
    name_of(window, ground)
}

/// The layer whose heights the 3D view shows.
fn in_scene(window: &mut Window) -> Option<String> {
    let scene = app(window).here.scene.as_ref().map(|scene| scene.layer());
    name_of(window, scene)
}

fn act(window: &mut Window, action: Action) {
    let context = window.ctx.clone();
    app(window).act(action, &context, None);
    window.run_steps(2);
    wait(window, "what was asked", is_quiet);
}

fn hide(window: &mut Window, layer: &str) {
    let layers = app(window).map.layers();
    let id = layers.iter().find(|it| it.name == layer).unwrap().id();
    app(window).map.layer_mut(id).unwrap().is_visible = false;
    window.run_steps(2);
}

#[test]
fn a_photo_is_never_the_ground_and_a_surface_is_in_whichever_order_they_open() {
    let (_folder, surface, photo) = survey();
    for files in [[&surface, &photo], [&photo, &surface]] {
        let mut window = open(&[files[0]]);
        let alone = (files[0] == &surface).then(|| "surface".to_owned());
        assert_eq!(ground(&mut window), alone);
        open_more(&mut window, files[1]);
        assert_eq!(ground(&mut window).as_deref(), Some("surface"));
        // A hidden surface is still the shape of the ground.
        hide(&mut window, "surface");
        assert_eq!(ground(&mut window).as_deref(), Some("surface"));
    }
}

#[test]
fn a_tool_for_heights_starts_with_the_surface_under_a_photo_and_one_for_values_with_the_photo() {
    let (_folder, surface, photo) = survey();
    let mut window = open(&[&surface, &photo]);
    use_tool(&mut window, "photo", "Fill with water");
    let chosen = |window: &Window, list: &str| {
        let list = window.get_by_role_and_label(egui::Role::ComboBox, list);
        list.accesskit_node().value().unwrap()
    };
    assert_eq!(chosen(&window, "Heights:"), "surface");
    assert!(
        window
            .query_by_label_contains("probably no heights")
            .is_none()
    );
    // What is picked there is not what the tools about values look at.
    choose(&mut window, "Heights:", "photo");
    window.get_by_label_contains("probably no heights");
    choose(&mut window, "Heights:", "surface");
    choose(&mut window, "Tool:", "Histogram");
    assert_eq!(chosen(&window, "Layer:"), "photo");
}

#[test]
fn the_second_surface_of_a_comparison_is_the_other_surface_and_not_the_photo_on_top() {
    let (folder, surface, photo) = survey();
    let later = folder.path().join("later.tif");
    test_files::write_hills(&later, 32631, CORNER, (10.0, -10.0));
    let mut window = open(&[&surface, &later, &photo]);
    use_tool(&mut window, "later", "Cut and fill");
    let before = window.get_by_role_and_label(egui::Role::ComboBox, "Before:");
    assert_eq!(before.accesskit_node().value().unwrap(), "surface");
}

#[test]
fn the_ground_in_use_stays_when_more_heights_come_and_gives_way_when_it_was_none() {
    let (folder, surface, _) = survey();
    let more = folder.path().join("more.tif");
    test_files::write_hills(&more, 32631, CORNER, (10.0, -10.0));
    // Before anything uses it, it is the uppermost.
    let mut window = open(&[&surface, &more]);
    assert_eq!(
        ground(&mut window).as_deref(),
        Some("surface"),
        "its name says so"
    );
    let plain = folder.path().join("plain.tif");
    test_files::write_hills(&plain, 32631, CORNER, (10.0, -10.0));
    let mut window = open(&[&plain, &more]);
    assert_eq!(ground(&mut window).as_deref(), Some("more"));
    // A result that is laid on top, and has a better name, is not the ground of what is being looked at.
    use_tool(&mut window, "more", "Fill with water");
    open_more(&mut window, &surface);
    assert_eq!(ground(&mut window).as_deref(), Some("more"));

    let bytes = folder.path().join("shades.tif");
    test_files::write_rows(&bytes, (300, 200), 16);
    let mut window = open(&[&bytes]);
    assert_eq!(ground(&mut window).as_deref(), Some("shades"));
    use_tool(&mut window, "shades", "Fill with water");
    open_more(&mut window, &more);
    assert_eq!(ground(&mut window).as_deref(), Some("more"));
}

#[test]
fn a_click_tells_the_height_of_a_hidden_ground_under_a_photo() {
    let (_folder, surface, photo) = survey();
    let mut window = open(&[&surface, &photo]);
    click_map(&mut window, 0.0, 0.0);
    wait(&mut window, "the values", is_quiet);
    assert!(window.query_by_label_contains("which is hidden").is_none());
    let layer = app(&mut window).ground.layer().unwrap();
    let height = |window: &mut Window| {
        let identified = app(window).identified.as_ref().unwrap();
        format!("{:?}", identified.answer(layer).unwrap().bands[0].value)
    };
    let shown = height(&mut window);
    hide(&mut window, "surface");
    click_map(&mut window, 0.0, 0.0);
    wait(&mut window, "the values", is_quiet);
    window.get_by_label("The ground of the map, which is hidden");
    assert_eq!(height(&mut window), shown);
}

#[test]
fn what_the_user_says_is_the_ground_stays_and_is_kept_in_the_project() {
    let (folder, surface, photo) = survey();
    let other = folder.path().join("other.tif");
    test_files::write_hills(&other, 32631, CORNER, (10.0, -10.0));
    let mut window = open(&[&surface, &other, &photo]);
    assert_eq!(ground(&mut window).as_deref(), Some("surface"));
    click(&mut window, "More for other");
    click(&mut window, "Use as the ground");
    window.run_steps(2);
    assert_eq!(ground(&mut window).as_deref(), Some("other"));

    let project = app(&mut window).current_project();
    assert_eq!(project.arranged.ground, Some(1));
    let file = folder.path().join("site.geotiffy");
    project.save(&file, false).unwrap();
    let mut again = open(&[&file]);
    assert_eq!(ground(&mut again).as_deref(), Some("other"));
    assert!(!app(&mut again).project_has_changes());

    // Taken back, Geotiffy finds it, and the project has changed.
    click(&mut again, "More for other");
    click(&mut again, "Find the ground again");
    again.run_steps(2);
    assert_eq!(app(&mut again).current_project().arranged.ground, None);
    assert!(app(&mut again).project_has_changes());
}

#[test]
fn with_a_photo_only_the_3d_button_says_that_heights_are_missing() {
    let (_folder, _, photo) = survey();
    let mut window = open(&[&photo]);
    app(&mut window).scene_card = Some(Default::default());
    window.run_steps(2);
    click(&mut window, "3D");
    assert!(app(&mut window).here.scene.is_none());
    window.get_by_label_contains("The 3D view needs a layer with heights");
}

#[test]
fn a_3d_view_over_shades_moves_to_the_surface_that_is_added_and_keeps_its_camera() {
    let (folder, surface, photo) = survey();
    let shades = folder.path().join("shades.tif");
    let bytes: Vec<u8> = vec![90; 300 * 200];
    test_files::write_numbers(&shades, (300, 200), &bytes);
    test_files::lie_at(&shades, 32631, &[CORNER.0, 10.0, 0.0, CORNER.1, 0.0, -10.0]);
    let mut window = in_3d(&[&shades], crate::app::scene3d::card(), [1000.0, 733.0]);
    assert_eq!(in_scene(&mut window).as_deref(), Some("shades"));
    let camera = |window: &mut Window| {
        let camera = app(window).here.scene.as_ref().unwrap().camera;
        (camera.target, camera.heading, camera.tilt)
    };
    let before = camera(&mut window);
    open_more(&mut window, &surface);
    assert_eq!(in_scene(&mut window).as_deref(), Some("surface"));
    assert_eq!(camera(&mut window), before);
    // A photo laid on top changes nothing, and the surface can be hidden under it.
    open_more(&mut window, &photo);
    hide(&mut window, "surface");
    assert_eq!(in_scene(&mut window).as_deref(), Some("surface"));
    // "Heights from:" says it for the tools too, and the menu of a layer for the 3D view.
    choose(&mut window, "Heights from:", "shades");
    window.run_steps(2);
    assert_eq!(ground(&mut window).as_deref(), Some("shades"));
    let layer = app(&mut window).map.layers().iter();
    let layer = layer.clone().find(|it| it.name == "surface").unwrap().id();
    act(&mut window, Action::SayGround(Some(layer)));
    assert_eq!(in_scene(&mut window).as_deref(), Some("surface"));
}

#[test]
fn heights_are_told_from_pictures_shades_and_slopes_by_bands_type_unit_and_name() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("map.tif");
    test_files::write_hills(&path, 32631, CORNER, (10.0, -10.0));
    let of = |path: &Path, name: &str| Likeness::of(name, &info(path), None);
    assert_eq!(of(&path, "map"), Likeness::Heights(0));
    assert_eq!(of(&path, "Site_DSM-2"), Likeness::Heights(1));
    assert_eq!(
        of(&path, "demolition"),
        Likeness::Heights(0),
        "a word, not a part of one"
    );
    test_files::measure_in(&path, "metre");
    assert_eq!(of(&path, "Site_DSM-2"), Likeness::Heights(2));
    test_files::measure_in(&path, "degree");
    assert_eq!(of(&path, "dsm-slope"), Likeness::Unlikely);

    test_files::write_rows(&path, (30, 20), 16);
    assert_eq!(of(&path, "dsm-hillshade"), Likeness::Unlikely);
    test_files::write_multispectral(&path);
    assert_eq!(of(&path, "dsm"), Likeness::Picture);
    test_files::write_classes(&path);
    assert_eq!(of(&path, "map"), Likeness::Picture, "colours of its own");
}
