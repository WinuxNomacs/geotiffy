//! The panel "Map tiles".

use super::*;

fn shows(window: &Window, text: &str) -> bool {
    window.query_all_by_label_contains(text).next().is_some()
}

/// Makes the tiles as the panel has them, with the answer of the file dialog.
fn make(window: &mut Window, chosen: PathBuf) -> String {
    let context = window.ctx.clone();
    app(window).messages.clear();
    app(window).make_map_tiles(&context, move || Ok(Some(chosen)));
    wait(window, "the tiles", is_quiet);
    app(window).messages.join("\n")
}

#[test]
fn map_tiles_are_foretold_and_made_as_one_file_or_a_folder() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    from_menu(&mut window, "File", "Save map tiles");
    wait(&mut window, "the plan", is_quiet);
    // Less than a tile of level 13 in size, but it lies across a corner where four of them meet.
    assert!(shows(&window, "Level 13: about 4 tiles, "));
    let made = make(&mut window, folder.path().join("map"));
    assert!(
        made.starts_with("Saved ") && made.contains("map.mbtiles, "),
        "{made}"
    );
    let raster = geotiffy_core::Raster::open(folder.path().join("map.mbtiles")).unwrap();
    assert_eq!(raster.info().compression.as_deref(), Some("PNG"));

    choose(&mut window, "Make:", "A folder of pictures");
    choose(&mut window, "Tiles:", "JPEG");
    click(&mut window, "Sharp on phones");
    wait(&mut window, "the plan", is_quiet);
    // Twice as many pixels in each tile, so that it takes one level less.
    assert!(shows(&window, "Level 12: about "));
    click(&mut window, "Levels that suit the map");
    wait(&mut window, "the plan", is_quiet);
    let options = app(&mut window).map_tiles.options();
    assert_eq!((options.is_double, options.quality), (true, Some(85)));
    // Those of the plan are what the user begins with.
    assert_eq!(options.levels, Some(12..=12));
    app(&mut window).map_tiles.set_levels(11, 13);
    window.step();
    wait(&mut window, "the plan", is_quiet);
    assert!(shows(&window, "Levels 11 to 13: about "));
    let tiles = folder.path().join("tiles");
    let made = make(&mut window, tiles.clone());
    assert!(made.starts_with("Saved "), "{made}");
    assert!(
        tiles.join("tiles.json").is_file()
            && tiles.join("11").is_dir()
            && tiles.join("13").is_dir()
    );
    let made = make(&mut window, tiles);
    assert!(made.contains("this folder holds files already"), "{made}");
    assert_eq!(names(&folder), ["map.mbtiles", "map.tif", "tiles"]);
}

#[test]
fn moving_the_map_leaves_the_plan_of_its_tiles_and_hiding_a_layer_does_not() {
    let (folder, raster) = file(|path| test_files::write(path, "ZSTD"));
    let areas = folder.path().join("areas.geojson");
    write_fields(&areas, &[("north", 10.0, 10.0, 30.0)]);
    let mut window = open(&[&raster, &areas]);
    from_menu(&mut window, "File", "Save map tiles");
    wait(&mut window, "the plan", is_quiet);
    let view = app(&mut window).here.view.as_mut().unwrap();
    view.centre.0 += 100.0;
    window.step();
    assert!(app(&mut window).map_tiles.is_quiet());

    let layer = app(&mut window).map.layers()[1].id();
    app(&mut window).map.layer_mut(layer).unwrap().is_visible = false;
    window.step();
    assert!(!app(&mut window).map_tiles.is_quiet());
    wait(&mut window, "the plan", is_quiet);
    // Without the raster, the levels are those that suit shapes.
    assert!(shows(&window, " to 18: about "));
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).map.layer_mut(layer).unwrap().is_visible = false;
    window.step();
    wait(&mut window, "the plan", is_quiet);
    assert!(shows(&window, "no layer that tiles can be made of"));
    assert!(!is_enabled(&window, "Save map tiles"));
}

#[test]
fn tiles_that_are_stopped_leave_nothing_and_say_nothing() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    from_menu(&mut window, "File", "Save map tiles");
    wait(&mut window, "the plan", is_quiet);
    let context = window.ctx.clone();
    let chosen = folder.path().join("map.mbtiles");
    app(&mut window).make_map_tiles(&context, move || Ok(Some(chosen)));
    app(&mut window).map_tiles.hold();
    window.run_steps(4);
    assert!(!is_enabled(&window, "Save map tiles"));
    click(&mut window, "Stop making tiles");
    wait(&mut window, "the end", is_quiet);
    assert!(app(&mut window).messages.is_empty());
    assert_eq!(names(&folder), ["map.tif"]);
}

fn is_enabled(window: &Window, button: &str) -> bool {
    let buttons = window.query_all_by_role_and_label(egui::Role::Button, button);
    let last = buttons.last().unwrap();
    !last.accesskit_node().is_disabled()
}
