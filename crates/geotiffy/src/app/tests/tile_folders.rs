//! Tiles that become one layer: a folder of them, and files opened together that lie side by side.

use geotiffy_core::LayerContent;

use super::*;

/// Tiles of 100 pixels of 1 m, by their column.
fn write_tile(path: &Path, column: usize) {
    let corner = (500_000.0 + column as f64 * 100.0, 5_000_000.0);
    test_files::write_bytes(path, (100, 100, 1), corner, 1.0, |x, y, _| {
        (column * 60 + (x + y) / 4) as u8
    });
}

/// A folder "tiles" with these columns, and what else a test writes beside it.
fn tiles(columns: &[usize]) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let tiles = folder.path().join("tiles");
    fs::create_dir(&tiles).unwrap();
    for column in columns {
        write_tile(&tiles.join(format!("{column}.tif")), *column);
    }
    (folder, tiles)
}

fn drop_together(window: &mut Window, files: &[PathBuf]) {
    for file in files {
        let file = Arc::new(Dropped(file.clone()));
        window.input_mut().dropped_files.push(file);
    }
    wait(window, "the dropped files", is_quiet);
    window.run_steps(2);
}

/// A window that asks about two tiles.
pub(super) fn question() -> (TempDir, Window) {
    let (folder, tiles) = tiles(&[0, 1]);
    let mut window = window();
    drop_together(&mut window, &[tiles.join("0.tif"), tiles.join("1.tif")]);
    window.get_by_label("One layer or several?");
    (folder, window)
}

/// Wide and high, in pixels.
fn size(window: &mut Window, place: usize) -> (usize, usize) {
    match &app(window).map.layers()[place].data {
        LayerData::Raster(raster) => (raster.info.width, raster.info.height),
        _ => panic!("no raster"),
    }
}

#[test]
fn a_dropped_folder_of_tiles_becomes_one_layer_that_names_what_is_left_out_and_is_only_read() {
    let (_folder, tiles) = tiles(&[0, 1]);
    test_files::write(&tiles.join("heights.tif"), "ZSTD");
    let mut window = window();
    drop_together(&mut window, std::slice::from_ref(&tiles));
    assert_eq!(layers(&mut window), ["tiles"]);
    assert_eq!(size(&mut window, 0), (200, 100));
    window.get_by_label_contains("2 tiles, 200 x 100 pixels");
    window.get_by_label_contains("1 file of the folder is left out.");

    click(&mut window, "More for tiles");
    click(&mut window, "About this file");
    window.get_by_label(&tiles.display().to_string());
    window.get_by_label_contains("heights.tif: ");
    click(&mut window, "Its tiles");
    window.run_steps(5);
    window.get_by_label("0.tif");
    window.get_by_label("1.tif");
    click(&mut window, "Close");

    let layer = app(&mut window).map.layers()[0].id();
    let why = app(&mut window).why_not_to_edit(layer).unwrap();
    assert!(
        why.contains("It is a folder of tiles, which are only read."),
        "{why}"
    );
    let file = app(&mut window).shown[&layer].file.clone();
    assert_eq!(file.stem(), "tiles");

    // A tile that comes later is there after "Reload".
    write_tile(&tiles.join("2.tif"), 2);
    let context = window.ctx.clone();
    app(&mut window).reload(layer, &context);
    wait(&mut window, "the layer", is_quiet);
    assert_eq!(size(&mut window, 0), (300, 100));
}

#[test]
fn a_project_opens_the_tiles_it_was_saved_with_and_finds_their_folder_again() {
    let (folder, tiles) = tiles(&[0, 1]);
    let mut window = open(&[&tiles]);
    let file = folder.path().join("site.geotiffy");
    let (context, chosen) = (window.ctx.clone(), file.clone());
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", |app| app.project.is_some());
    assert!(!app(&mut window).project_has_changes());

    write_tile(&tiles.join("2.tif"), 2);
    drop(window);
    let mut window = open(&[&file]);
    assert_eq!(size(&mut window, 0), (200, 100));
    assert!(!app(&mut window).project_has_changes());

    drop(window);

    // One is gone: it is named, the other stays, and the project keeps the name for when it is back.
    let aside = folder.path().join("1.tif");
    fs::rename(tiles.join("1.tif"), &aside).unwrap();
    let mut window = open(&[&file]);
    assert_eq!(size(&mut window, 0), (100, 100));
    window.get_by_label_contains("1 file of the folder is left out.");
    let project = app(&mut window).current_project();
    let LayerContent::File { tiles: named, .. } = &project.layers[0].content else {
        panic!("no file")
    };
    let both = [0, 1].map(|column| tiles.join(format!("{column}.tif")));
    assert_eq!(named.as_deref(), Some(&both[..]));
    drop(window);
    fs::rename(&aside, tiles.join("1.tif")).unwrap();

    // The whole folder has moved.
    let moved = folder.path().join("moved");
    fs::rename(&tiles, &moved).unwrap();
    let mut window = open(&[&file]);
    window.get_by_label("Find the folder");
    let layer = app(&mut window).map.layers()[0].id();
    let context = window.ctx.clone();
    let found = moved.clone();
    app(&mut window).find_file_with(layer, &context, move || Ok(Some(found)));
    wait(&mut window, "the folder", is_quiet);
    assert_eq!(size(&mut window, 0), (200, 100));
    let project = app(&mut window).current_project();
    assert_eq!(project.layers[0].file(), Some(moved.as_path()));
}

#[test]
fn files_opened_together_that_lie_side_by_side_can_become_one_layer() {
    let (_folder, tiles) = tiles(&[0, 1, 2]);
    let other = tiles.join("heights.tif");
    test_files::write(&other, "ZSTD");
    let at = |column: usize| tiles.join(format!("{column}.tif"));
    let files = [at(0), other, at(1)];
    let ask = |answer: &str| {
        let mut window = window();
        drop_together(&mut window, &files);
        window.get_by_label("One layer or several?");
        window.get_by_label_contains("2 of these 3 files lie side by side");
        assert!(layers(&mut window).is_empty());
        click(&mut window, answer);
        wait(&mut window, "the files", |app| {
            is_quiet(app) && !app.is_fitting()
        });
        window
    };
    let mut one = ask("One layer");
    assert_eq!(layers(&mut one), ["heights", "tiles"]);
    // Not the third one, which lies in the same folder and was not asked for.
    assert_eq!(size(&mut one, 1), (200, 100));
    assert_eq!(layers(&mut ask("One layer each")), ["1", "heights", "0"]);
    assert!(layers(&mut ask("Cancel")).is_empty());
}

#[test]
fn two_surveys_of_one_place_open_as_two_layers_without_a_question() {
    let (folder, tiles) = tiles(&[0]);
    let later = folder.path().join("later.tif");
    write_tile(&later, 0);
    let mut window = window();
    drop_together(&mut window, &[tiles.join("0.tif"), later]);
    assert!(window.query_by_label("One layer or several?").is_none());
    assert_eq!(layers(&mut window), ["later", "0"]);
}
