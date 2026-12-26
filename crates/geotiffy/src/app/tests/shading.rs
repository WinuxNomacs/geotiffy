//! Shading a raster with the heights of another, chosen in the panel "Style", and kept in projects.

use geotiffy_core::{Drawn, Light, PlacedRaster, Project, Raster, Shade, draw_map};

use super::*;

const UTM: u32 = 32631;

/// The same hills twice, in a folder: the layer "colours" on top of the layer "heights".
fn colours_and_heights() -> (TempDir, Window) {
    let folder = tempfile::tempdir().unwrap();
    let colours = folder.path().join("colours.tif");
    let heights = folder.path().join("heights.tif");
    for path in [&colours, &heights] {
        test_files::write_hills(path, UTM, (500_000.0, 4_983_000.0), (10.0, -10.0));
    }
    let mut window = open(&[&heights, &colours]);
    assert_eq!(layers(&mut window), ["colours", "heights"]);
    (folder, window)
}

fn id(window: &mut Window, name: &str) -> LayerId {
    let mut layers = app(window).map.layers().iter();
    layers.find(|layer| layer.name == name).unwrap().id()
}

fn shade_of(window: &mut Window, name: &str) -> Option<(LayerId, Shade)> {
    let layer = id(window, name);
    app(window).map.layer(layer).unwrap().shade
}

fn shaded_with(window: &mut Window, name: &str) -> Option<u64> {
    let layer = id(window, name);
    app(window).shown[&layer].shaded_with
}

/// Files that the window has just let go of may still be open for a moment.
fn rename(from: &Path, to: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while let Err(error) = fs::rename(from, to) {
        assert!(Instant::now() < deadline, "{error}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// Empties the map.
fn empty(window: &mut Window) {
    let context = window.ctx.clone();
    app(window).new_map(&context);
    wait(window, "the empty map", is_quiet);
}

/// Shades the layer "colours" with the layer "heights" in the panel "Style".
fn shade(window: &mut Window) {
    open_style(window);
    shade_with(window, "heights");
}

/// Chooses in the list "Shade with:", which may lie below the bottom of the panel.
fn shade_with(window: &mut Window, entry: &str) {
    (window.get_by_role_and_label(egui::Role::ComboBox, "Shade with:")).scroll_to_me();
    window.run_steps(4);
    wait(window, "the panel", is_quiet);
    choose(window, "Shade with:", entry);
}

/// For the layer "colours". The map is smaller beside it.
fn open_style(window: &mut Window) {
    click(window, "More for colours");
    click(window, "Style");
    // Its histograms are counted first, which moves what lies below them.
    wait(window, "the panel", is_quiet);
}

/// The red of each pixel of what "Save picture" writes.
fn saved(window: &mut Window, folder: &TempDir) -> Vec<f64> {
    let file = folder.path().join("map.png");
    let order = app(window).order(1.0).unwrap();
    saving::save(&order, &file, true).unwrap();
    stored(&file)
}

/// The red of each pixel of the layer "colours" alone as the map would draw it, with the heights of the layer "heights".
fn drawn(window: &mut Window, folder: &TempDir, shade: Option<Shade>) -> Vec<f64> {
    let order = app(window).order(1.0).unwrap();
    let placed = |name: &str| {
        let raster = Raster::open(folder.path().join(name)).unwrap();
        PlacedRaster::new(raster, order.map.as_ref()).unwrap()
    };
    let (colours, heights) = (placed("colours.tif"), placed("heights.tif"));
    let style = style(window, 0);
    let layer = Drawn::Raster {
        raster: &colours,
        style: &style,
        opacity: 1.0,
        shade: shade.map(|shade| (&heights, shade)),
    };
    let drawing = draw_map(&[layer], order.area, order.width, order.height).unwrap();
    let pixels = drawing.picture.rgba.as_chunks::<4>().0.iter();
    pixels.map(|pixel| f64::from(pixel[0])).collect()
}

#[test]
fn a_raster_is_shaded_by_the_heights_chosen_in_its_style_also_when_they_are_hidden() {
    let (folder, mut window) = colours_and_heights();
    let heights = id(&mut window, "heights");
    app(&mut window).map.layer_mut(heights).unwrap().is_visible = false;
    open_style(&mut window);
    let plain = saved(&mut window, &folder);
    assert!(plain == drawn(&mut window, &folder, None));

    shade_with(&mut window, "heights");
    let usual = Shade::new(1, Light::USUAL);
    assert_eq!(shade_of(&mut window, "colours"), Some((heights, usual)));
    assert_eq!(usual.strength, 0.6);
    // The light and the strength can be changed. The heights have only one band, which is not asked for.
    window.get_by_role_and_label(egui::Role::Label, "Light:");
    window.get_by_role_and_label(egui::Role::Label, "Strength:");
    assert!(window.query_by_label("Its band:").is_none());
    let shaded = saved(&mut window, &folder);
    assert!(shaded == drawn(&mut window, &folder, Some(usual)) && shaded != plain);
    // The list holds the other rasters, not the layer itself.
    let list = window.get_by_role_and_label(egui::Role::ComboBox, "Shade with:");
    list.scroll_to_me();
    window.run_steps(4);
    (window.get_by_role_and_label(egui::Role::ComboBox, "Shade with:")).click();
    window.run_steps(4);
    assert!(
        window
            .query_by_role_and_label(egui::Role::Button, "colours")
            .is_none()
    );
    (window.get_by_role_and_label(egui::Role::Button, "Nothing")).click();
    window.run_steps(2);
    wait(&mut window, "the style", is_quiet);
    assert_eq!(shade_of(&mut window, "colours"), None);
    assert!(
        window
            .query_by_role_and_label(egui::Role::Label, "Strength:")
            .is_none()
    );
    assert!(saved(&mut window, &folder) == plain);
}

#[test]
fn a_shaded_layer_is_drawn_again_when_its_heights_change_and_closes_with_their_file() {
    let (_folder, mut window) = colours_and_heights();
    shade(&mut window);
    let (colours, heights) = (id(&mut window, "colours"), id(&mut window, "heights"));
    let version = |window: &mut Window| app(window).shown[&heights].version.file;
    let before = version(&mut window);
    assert_eq!(shaded_with(&mut window, "colours"), Some(before));
    // Replacing the file of the heights, as saving edits does, closes the layer that they shade.
    assert!(app(&mut window).closed_with(heights).contains(&colours));

    app(&mut window).read_anew(heights);
    wait(&mut window, "the heights", is_quiet);
    let after = version(&mut window);
    assert!(after != before);
    assert_eq!(shaded_with(&mut window, "colours"), Some(after));
}

#[test]
fn removing_the_heights_leaves_the_layer_unshaded_and_says_so() {
    let (_folder, mut window) = colours_and_heights();
    shade(&mut window);
    click(&mut window, "More for heights");
    click(&mut window, "Remove from the map");
    wait(&mut window, "the removal", is_quiet);
    assert_eq!(layers(&mut window), ["colours"]);
    assert_eq!(shade_of(&mut window, "colours"), None);
    assert_eq!(shaded_with(&mut window, "colours"), None);
    let messages = &app(&mut window).messages;
    let said = "colours is no longer shaded: heights was removed.";
    assert!(messages.iter().any(|it| it == said), "{messages:?}");
}

#[test]
fn a_project_keeps_which_layer_shades_another_also_while_a_file_of_them_is_missing() {
    let (folder, mut window) = colours_and_heights();
    shade(&mut window);
    let (colours, heights) = (id(&mut window, "colours"), id(&mut window, "heights"));
    let context = window.ctx.clone();
    let softer = Shade {
        strength: 0.3,
        ..Shade::new(1, Light::USUAL)
    };
    let drawn = |window: &mut Window| app(window).shown[&colours].version.style;
    let before = drawn(&mut window);
    app(&mut window).act(
        Action::Shade(colours, Some((heights, softer))),
        &context,
        None,
    );
    // Drawn again, although its heights are the same.
    assert!(drawn(&mut window) > before);
    let file = folder.path().join("shaded.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    assert_eq!(
        Project::load(&file).unwrap().layers[0].shade,
        Some((1, softer))
    );
    assert!(!app(&mut window).project_has_changes());
    let usual = Some((heights, Shade::new(1, Light::USUAL)));
    app(&mut window).act(Action::Shade(colours, usual), &context, None);
    assert!(app(&mut window).project_has_changes());

    // Each file in turn is missing when the project opens, and found afterwards.
    for missing in ["heights", "colours"] {
        let place = folder.path().join(format!("{missing}.tif"));
        let moved = folder.path().join(format!("{missing} moved.tif"));
        empty(&mut window);
        rename(&place, &moved);
        app(&mut window).waiting.push_back(file.clone());
        wait(&mut window, "the project", is_quiet);
        assert_eq!(layers(&mut window), ["colours", "heights"]);
        let heights = id(&mut window, "heights");
        assert_eq!(shade_of(&mut window, "colours"), Some((heights, softer)));
        assert!(!app(&mut window).project_has_changes());

        let gone = id(&mut window, missing);
        let found = moved.clone();
        app(&mut window).find_file_with(gone, &context, move || Ok(Some(found)));
        wait(&mut window, "the file", is_quiet);
        let heights = id(&mut window, "heights");
        assert!(heights != gone || missing == "colours");
        assert_eq!(shade_of(&mut window, "colours"), Some((heights, softer)));
        let version = app(&mut window).shown[&heights].version.file;
        assert_eq!(shaded_with(&mut window, "colours"), Some(version));
        empty(&mut window);
        rename(&moved, &place);
    }
}

/// Its own light and that of the other layer have the same names in the panel.
#[test]
fn a_relief_shaded_by_another_layer_has_a_light_of_its_own() {
    let (_folder, mut window) = colours_and_heights();
    open_style(&mut window);
    choose(&mut window, "Show as:", "Relief (hillshade)");
    shade_with(&mut window, "heights");
    let lists = |window: &Window| {
        (window.get_all_by_role_and_label(egui::Role::ComboBox, "Light:")).count()
    };
    assert_eq!(lists(&window), 2);
    let last = window.get_all_by_role_and_label(egui::Role::ComboBox, "Light:");
    last.last().unwrap().scroll_to_me();
    window.run_steps(4);
    let last = window.get_all_by_role_and_label(egui::Role::ComboBox, "Light:");
    last.last().unwrap().click();
    window.run_steps(4);
    // One list is open, so its entries are there once.
    (window.get_by_role_and_label(egui::Role::Button, "From several sides")).click();
    window.run_steps(2);
    wait(&mut window, "the style", is_quiet);

    let (_, shade) = shade_of(&mut window, "colours").unwrap();
    assert!(shade.light.from_several_sides);
    let Colours::Relief { light, .. } = style(&mut window, 0).colours else {
        panic!("not a relief");
    };
    assert!(!light.from_several_sides);
}
