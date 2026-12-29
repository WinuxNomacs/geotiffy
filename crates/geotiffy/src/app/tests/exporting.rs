//! The panel "Export": parts, coordinate systems, bands, merging, and what an export must not replace.

use super::*;

/// Opens the panel to export the top layer.
fn open_export(path: &Path) -> Window {
    let mut window = open(&[path]);
    open_panel(&mut window, "map", "Export");
    wait(&mut window, "what will be made", is_quiet);
    window
}

#[test]
fn an_export_is_foretold_and_becomes_a_layer() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    window.get_by_label("300 x 200 pixels of 10, 1 band. 240.0 KB before compression.");
    // The dialog can give a name without an ending.
    export(&mut window, &folder.path().join("result"));
    assert_eq!(names(&folder), ["map.tif", "result.tif"]);
    assert_eq!(layers(&mut window), ["result", "map"]);
    window.get_by_label_contains("Exported ");
    let (before, after) = (info(&path), info(&folder.path().join("result.tif")));
    assert_eq!(before.placement, after.placement);
}

#[test]
fn the_export_panel_says_how_accurate_another_coordinate_system_is() {
    // NAD27, near New York.
    let (_folder, path) = file(|path| {
        test_files::write_hills(path, 4267, (-74.0, 40.7), (0.0001, -0.0001));
    });
    let mut window = open_export(&path);
    assert!(window.query_by_label_contains("can be off").is_none());
    choose(&mut window, "System:", "WGS 84");
    window.get_by_label("Places can be off by about 1.9 m.");
    super::guide::choose_units(&mut window, "United States");
    window.get_by_label("Places can be off by about 6.2 ft.");
}

#[test]
fn a_rectangle_drawn_on_the_map_is_exported() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    choose(&mut window, "Keep:", "A drawn rectangle");
    window.get_by_label("Draw it on the map first");
    assert!(
        (window.get_by_label("Export to a file"))
            .accesskit_node()
            .is_disabled()
    );
    let one = click_map(&mut window, 60.0, 50.0);
    let other = click_map(&mut window, -40.0, -30.0);
    wait(&mut window, "what will be made", is_quiet);
    assert!(app(&mut window).identified.is_none());
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    let place = info(&result).placement.unwrap();
    for (edge, drawn) in [
        (place.west, other.0),
        (place.east, one.0),
        (place.south, one.1),
        (place.north, other.1),
    ] {
        assert!((edge - drawn).abs() <= 10.0, "{edge} for {drawn}");
    }

    // Clicks ask for values again, until another one is drawn.
    click_map(&mut window, 0.0, 0.0);
    assert!(app(&mut window).identified.is_some());
    click(&mut window, "Draw again");
    assert!(app(&mut window).exporting.making.is_drawing());
    from_menu(&mut window, "Measure on the map", "Measure length");
    assert!(!app(&mut window).exporting.making.is_drawing());
    wait(&mut window, "what will be made", is_quiet);
}

#[test]
fn what_lies_outside_an_outline_is_left_out() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    choose(&mut window, "Keep:", "A drawn outline");
    for (x, y) in [(-60.0, 50.0), (60.0, 50.0), (60.0, -50.0)] {
        click_map(&mut window, x, y);
    }
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(&mut window, "what will be made", is_quiet);
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    let raster = geotiffy_core::Raster::open(&result).unwrap();
    let (width, height) = (raster.info().width, raster.info().height);
    let statistics = raster.statistics(1, &mut |_| std::ops::ControlFlow::Continue(()));
    let share = statistics.unwrap().pixels_with_data as f64 / (width * height) as f64;
    assert!((share - 0.5).abs() < 0.05, "{share}");
    // The outline goes along the bottom and up the right side.
    let corner = |x: usize, y: usize| {
        let pixel = geotiffy_core::Window {
            x,
            y,
            width: 1,
            height: 1,
        };
        raster.read(1, pixel, 1, 1).unwrap()[0]
    };
    let is_missing = |value| raster.info().bands[0].is_missing(value);
    assert!(is_missing(corner(1, 1)) && !is_missing(corner(width - 2, height - 2)));
}

#[test]
fn the_part_that_the_map_shows_follows_the_map() {
    let (_folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    choose(&mut window, "Keep:", "What the map shows");
    window.get_by_label_contains("300 x 200 pixels");
    let view = app(&mut window).here.view.unwrap();
    app(&mut window).here.view = Some(View {
        scale: view.scale / 10.0,
        ..view
    });
    wait(&mut window, "what will be made", is_quiet);
    assert!(
        window
            .query_by_label_contains("300 x 200 pixels of")
            .is_none()
    );
    window.get_by_label_contains(" pixels of 10, 1 band");
}

#[test]
fn typed_limits_count_once_they_make_sense() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    choose(&mut window, "Keep:", "Typed limits");
    write_in(&mut window, "East:", "half");
    window.get_by_label("Every limit has to be a number");
    write_in(&mut window, "East:", "500100");
    window.get_by_label_contains("10 x 200 pixels of 10");
    write_in(&mut window, "East:", "499000");
    window.get_by_label_contains("the area is empty");
    write_in(&mut window, "East:", "500200");
    write_in(&mut window, "Pixel size:", "20");
    window.get_by_label_contains("10 x 100 pixels of 20");
    window.get_by_role_and_label(egui::Role::ComboBox, "New pixels:");
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    assert_eq!((info(&result).width, info(&result).height), (10, 100));
}

#[test]
fn the_polygons_of_a_file_are_exported() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    choose(&mut window, "Keep:", "The polygons of a file");
    window.get_by_label("Choose a file with polygons");
    let areas = folder.path().join("areas.geojson");
    assert!(ChosenFile::of(&areas).is_err());
    let corners = "[[[3.0, 44.99], [3.01, 44.99], [3.01, 45.0], [3.0, 45.0], [3.0, 44.99]]]";
    let text = format!(r#"{{"type": "Polygon", "coordinates": {corners}}}"#);
    fs::write(&areas, text).unwrap();
    let context = window.ctx.clone();
    let job = Job::start(&context, move || ChosenFile::of(&areas).map(Some));
    app(&mut window).choosing_polygons = Some((PolygonsFor::File(Maker::Export), job));
    wait(&mut window, "the polygons", is_quiet);
    window.get_by_label("areas.geojson");
    window.get_by_label_contains(" pixels of 10, 1 band");
    assert!(
        window
            .query_by_label_contains("300 x 200 pixels of")
            .is_none()
    );
}

#[test]
fn the_polygons_of_a_layer_are_exported_and_a_map_without_one_says_so() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    // Points have no inside.
    let wells = folder.path().join("wells.geojson");
    let point = r#"{"type": "Feature", "properties": {}, "geometry": {"type": "Point", "coordinates": [3.01, 44.99]}}"#;
    fs::write(
        &wells,
        format!(r#"{{"type": "FeatureCollection", "features": [{point}]}}"#),
    )
    .unwrap();
    let mut window = open(&[&path, &wells]);
    open_panel(&mut window, "map", "Export");
    choose(&mut window, "Keep:", "The polygons of a layer");
    window.get_by_label("There is no layer with polygons on the map");

    let fields = folder.path().join("fields.geojson");
    write_fields(&fields, &[("field", 10.0, 10.0, 20.0)]);
    app(&mut window).waiting.push_back(fields);
    wait(&mut window, "the layer", is_quiet);
    // The panel stays with the raster.
    window.get_by_label("20 x 20 pixels of 10, 1 band. 1.6 KB before compression.");
    window.get_by_label("1 feature without polygons is left out.");
    let result = folder.path().join("field.tif");
    export(&mut window, &result);
    assert_eq!((info(&result).width, info(&result).height), (20, 20));
    let (before, after) = (
        info(&path).placement.unwrap(),
        info(&result).placement.unwrap(),
    );
    assert_eq!(
        (after.west, after.north),
        (before.west + 100.0, before.north - 100.0)
    );
}

#[test]
fn bands_can_be_left_out_and_put_in_another_order() {
    let (folder, path) = file(test_files::write_multispectral);
    let count = info(&path).bands.len();
    let mut window = open_export(&path);
    click(&mut window, &format!("Bands: {count} of {count}"));
    window.run_steps(30);
    click(&mut window, "Move band 3 up");
    wait(&mut window, "what will be made", is_quiet);
    window
        .get_all_by_role(egui::Role::CheckBox)
        .find(|node| {
            (node.accesskit_node().label()).is_some_and(|label| label.starts_with("Band 1"))
        })
        .unwrap()
        .click();
    window.run_steps(2);
    wait(&mut window, "what will be made", is_quiet);
    let kept = count - 1;
    window.get_by_label_contains(&format!(", {kept} band"));
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    let (mut before, after) = (info(&path).bands, info(&result).bands);
    before.swap(1, 2);
    let descriptions = |bands: &[geotiffy_core::BandInfo]| -> Vec<_> {
        bands
            .iter()
            .map(|band| (band.name.clone(), band.role.clone()))
            .collect()
    };
    assert_eq!(descriptions(&after), descriptions(&before[1..]));
}

#[test]
fn a_file_that_gets_other_bands_is_exported_with_them() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    let photo = folder.path().join("photo.tif");
    test_files::write_multispectral(&photo);
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).reader.set_source(layer, None);
    wait(&mut window, "the file to be closed", |app| {
        app.reader.closer().close(layer, Duration::ZERO)
    });
    fs::rename(&photo, &path).unwrap();
    click(&mut window, "More for map");
    click(&mut window, "Reload");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("Bands: 5 of 5");
    window.get_by_label_contains(", 5 bands.");
}

#[test]
fn values_that_do_not_fit_stop_an_export_unless_they_may_change() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    choose(&mut window, "Numbers:", "whole, 0 to 255");
    window.get_by_label("Fractions are rounded to whole numbers.");
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    assert_eq!(names(&folder), ["map.tif"]);
    window.get_by_label_contains("do not fit");
    choose(&mut window, "Misfits:", "Stretch a range to fit");
    write_in(&mut window, "From:", "9");
    window.get_by_label_contains("The range has to be two numbers");
    write_in(&mut window, "To:", "300");
    export(&mut window, &result);
    assert_eq!(info(&result).bands[0].data_type, "Byte");
}

#[test]
fn an_export_can_take_another_coordinate_system() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    write_in(&mut window, "Other code:", "EPSG");
    window.get_by_label_contains("A code is a number");
    write_in(&mut window, "Other code:", "32632");
    assert!(window.query_by_label_contains("A code is").is_none());
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    assert_eq!(info(&result).crs.unwrap().epsg, Some(32632));
    click(&mut window, "Start over");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("300 x 200 pixels of 10, 1 band. 240.0 KB before compression.");
}

#[test]
fn lossy_compression_is_pointed_out() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    choose(&mut window, "Compress:", "LERC, loses detail");
    window.get_by_label("Rounding changes the values for good.");
    window.get_by_label("Say by how much rounding may change a value");
    write_in(&mut window, "At most:", "0.5");
    export(&mut window, &folder.path().join("result.tif"));
    assert_eq!(names(&folder), ["map.tif", "result.tif"]);
    choose(&mut window, "Compress:", "JPEG, loses detail");
    window.get_by_label_contains("JPEG changes the pixels for good");
    window.get_by_label_contains("JPEG holds whole numbers of 8 bits");
    choose(&mut window, "Compress:", "WebP, loses detail");
    window.get_by_label_contains("WebP changes the pixels for good");
    choose(&mut window, "Compress:", "WebP, lossless");
    window.get_by_label_contains("Older programs may not be able to open it");
    assert!(window.query_by_label("Quality:").is_none());
}

#[test]
fn an_export_can_be_another_kind_of_file() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    // One that the heights do not fit is refused before anything is written.
    choose(&mut window, "Format:", "PNG");
    window.get_by_label_contains("PNG holds whole numbers of 8 or 16 bits");
    assert!(window.query_by_label("Layout:").is_none());
    choose(&mut window, "Format:", "XYZ text");
    choose(&mut window, "Between:", "Semicolons");
    click(&mut window, "Name the columns in the first line");
    wait(&mut window, "what will be made", is_quiet);
    // The name gets the ending of the format that was chosen.
    export(&mut window, &folder.path().join("points"));
    let text = std::fs::read_to_string(folder.path().join("points.xyz")).unwrap();
    assert!(text.starts_with("X;Y;Z\n500005;4982995;0\n"));
    assert_eq!(names(&folder), ["map.tif", "points.prj", "points.xyz"]);
}

#[test]
fn a_format_shows_the_compression_that_it_has() {
    let (folder, path) = file(|path| test_files::write_photograph(path, false));
    let has_quality = |window: &Window| window.query_all_by_label("Quality:").next().is_some();
    let mut window = open_export(&path);
    choose(&mut window, "Compress:", "LZW");
    choose(&mut window, "Format:", "JPEG");
    assert!(window.query_by_label("Compress:").is_none());
    assert!(has_quality(&window));
    let result = folder.path().join("small.jpg");
    export(&mut window, &result);
    assert_eq!(info(&result).format, "JPEG");
    choose(&mut window, "Format:", "WebP");
    assert!(!has_quality(&window));
    choose(&mut window, "Compress:", "WebP, loses detail");
    assert!(has_quality(&window));
}

#[test]
fn layers_are_merged_as_they_cover_each_other_on_the_map() {
    let (folder, mut window) = open_two_for_export();
    choose(&mut window, "Use:", "Several layers, merged");
    window.get_by_label_contains("30 x 20 pixels of 10, 1 band");
    assert!(
        window
            .query_by_label_contains("Converting the coordinates")
            .is_none()
    );
    let result = folder.path().join("one.tif");
    export(&mut window, &result);
    assert_eq!(three_pixels(&result, 1), [20.0, 10.0, 20.0]);

    // The result has become the top layer, and is not used by itself. The others change places.
    let below = app(&mut window).map.layers()[2].id();
    app(&mut window).map.move_to(below, 1);
    window.run_steps(2);
    wait(&mut window, "what will be made", is_quiet);
    let result = folder.path().join("other.tif");
    export(&mut window, &result);
    assert_eq!(three_pixels(&result, 1), [10.0, 10.0, 10.0]);

    click(&mut window, "Use above");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("Choose at least two layers");
    assert!(app(&mut window).order_for(Maker::Export).is_none());
}

#[test]
fn layers_become_bands_from_the_top_down() {
    let (folder, mut window) = open_two_for_export();
    choose(&mut window, "Use:", "Several layers, as bands");
    window.get_by_label_contains("30 x 20 pixels of 10, 2 bands");
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    assert_eq!(three_pixels(&result, 1), [20.0, 0.0, 20.0]);
    assert_eq!(three_pixels(&result, 2), [10.0, 10.0, 10.0]);
}

#[test]
fn a_layer_that_is_hidden_is_not_merged_unless_the_user_says_so() {
    let (_folder, mut window) = open_two_for_export();
    click(&mut window, "Show below");
    choose(&mut window, "Use:", "Several layers, merged");
    window.get_by_label("Choose at least two layers");
    click(&mut window, "Use below");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("30 x 20 pixels of 10, 1 band");
}

#[test]
fn gaps_are_filled_in_an_export() {
    let (folder, mut window) = open_two_for_export();
    assert!(window.query_by_label("Smooth what is filled").is_none());
    write_in(&mut window, "Fill gaps:", "far");
    window.get_by_label("The distance to fill gaps from has to be a whole number");
    write_in(&mut window, "Fill gaps:", "5");
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    assert_eq!(three_pixels(&result, 1), [20.0, 20.0, 20.0]);
}

#[test]
fn what_an_export_fills_is_smoothed_only_when_the_user_says_so() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let (hole, beside) = ((52, 41), (49, 41));
    let holes: Vec<_> = (50..56)
        .flat_map(|x| (38..44).map(move |y| (x, y)))
        .collect();
    test_files::make_holes(&path, &holes);
    let mut window = open_export(&path);
    write_in(&mut window, "Fill gaps:", "20");
    let exported = |name: &str, window: &mut Window| {
        wait(window, "what will be made", is_quiet);
        let result = folder.path().join(name);
        export(window, &result);
        [hole, beside].map(|pixel| editing::held(&result, pixel))
    };
    let plain = exported("plain.tif", &mut window);
    click(&mut window, "Smooth what is filled");
    type_number(&mut window, "Radius:", "7");
    let smooth = exported("smooth.tif", &mut window);
    assert_ne!(plain[0], smooth[0]);
    assert_eq!(plain[1], smooth[1]);
    click(&mut window, "Smooth what is filled");
    assert_eq!(exported("again.tif", &mut window), plain);
}

/// Windows would refuse only once everything is written, and other systems would mix the old file with the new one.
#[test]
fn an_export_does_not_replace_a_file_that_a_layer_shows() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let before = fs::read(&path).unwrap();
    let mut window = open_export(&path);
    let inside = folder.path().file_name().unwrap();
    let again = folder.path().join("..").join(inside).join("map.tif");
    export(&mut window, &again);
    window.get_by_label_contains("is shown as the layer map");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(names(&folder), ["map.tif"]);
}

#[test]
fn an_export_that_is_stopped_or_cut_off_by_closing_leaves_no_trace() {
    let (folder, path) = file(test_files::write_survey);
    let mut window = open_export(&path);
    let before = names(&folder);
    for is_closing in [false, true] {
        let context = window.ctx.clone();
        let order = app(&mut window).order_for(Maker::Export).unwrap();
        let result = folder.path().join("result.tif");
        app(&mut window).write(Maker::Export, order, &context, move || Ok(Some(result)));
        wait(&mut window, "the first pixels", |app| {
            (app.exporting.making.writing.as_ref())
                .is_some_and(|writing| writing.progress.done() > 0.0)
        });
        match is_closing {
            true => app(&mut window).close(),
            false => {
                click(&mut window, "Stop the export");
                wait(&mut window, "the end", is_quiet);
                assert!(app(&mut window).messages.is_empty());
            }
        }
        assert_eq!(names(&folder), before);
    }
}

#[test]
fn an_export_can_take_the_pixels_of_another_layer() {
    let folder = tempfile::tempdir().unwrap();
    let coarse = folder.path().join("coarse.tif");
    test_files::write_bytes(
        &coarse,
        (30, 20, 1),
        (500_000.0, 4_983_000.0),
        10.0,
        |_, _, _| 10,
    );
    // Smaller pixels, half a pixel off those of the other, and lying partly beyond it.
    let fine = folder.path().join("fine.tif");
    test_files::write_bytes(
        &fine,
        (80, 10, 1),
        (500_052.5, 4_982_947.5),
        5.0,
        |_, _, _| 20,
    );
    let mut window = open(&[&coarse, &fine]);
    open_panel(&mut window, "coarse", "Export");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("30 x 20 pixels of 10, 1 band");
    choose(&mut window, "Grid:", "That of fine");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("80 x 10 pixels of 5, 1 band");
    window.get_by_label_contains("The coordinate system, pixels and place of fine.");
    assert!(window.query_by_label("System:").is_none());
    assert!(window.query_by_label("Pixel size:").is_none());
    let result = folder.path().join("result.tif");
    export(&mut window, &result);
    assert_eq!(info(&result).placement, info(&fine).placement);
    // The coarse file ends at 500 300, in the 50th column: the pixels beyond it have no data.
    let raster = geotiffy_core::Raster::open(&result).unwrap();
    let statistics = raster.statistics(1, &mut |_| std::ops::ControlFlow::Continue(()));
    let statistics = statistics.unwrap();
    assert!(
        (490..=500).contains(&statistics.pixels_with_data),
        "{statistics:?}"
    );
    let values = statistics.values.unwrap();
    assert_eq!((values.lowest, values.highest), (10.0, 10.0));

    choose(&mut window, "Grid:", "Its own");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("30 x 20 pixels of 10, 1 band");
    window.get_by_label("System:");
}

#[test]
fn an_export_as_tiles_makes_a_folder_that_becomes_one_layer() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open_export(&path);
    choose(&mut window, "Make:", "A folder of tiles");
    wait(&mut window, "what will be made", is_quiet);
    // The usual side is more than the whole file.
    window.get_by_label_contains("1 tile, each up to 50000 m wide.");
    assert!(window.query_by_label("Format:").is_none());
    app(&mut window).exporting.making.set_tile_size(128);
    window.run_steps(2);
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("6 tiles, 3 across and 2 down, each up to 1280 m wide.");
    let button = window.get_by_label("Export as tiles");
    assert!(!button.accesskit_node().is_disabled());
    let order = app(&mut window).order_for(Maker::Export).unwrap();
    assert_eq!(order.suggested_name(), "map tiles");
    let context = window.ctx.clone();
    // Someone who is used to files may type the ending of one.
    let chosen = folder.path().join("delivery.tif");
    app(&mut window).write(Maker::Export, order, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the tiles", is_quiet);
    assert_eq!(names(&folder), ["delivery", "map.tif"]);
    assert!(folder.path().join("delivery/map_c3_r2.tif").is_file());
    window.get_by_label_contains("Exported 6 tiles to ");
    assert_eq!(layers(&mut window), ["delivery", "map"]);
    let (before, after) = (info(&path), info(&folder.path().join("delivery")));
    assert_eq!(before.placement, after.placement);

    // Too many are said before anything is written.
    choose(&mut window, "Layer:", "map");
    choose(&mut window, "Make:", "A folder of tiles");
    write_in(&mut window, "Pixel size:", "0.05");
    app(&mut window).exporting.making.set_tile_size(16);
    window.run_steps(2);
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("choose larger ones");
    let button = window.get_by_label("Export as tiles");
    assert!(button.accesskit_node().is_disabled());
}

#[test]
fn merged_layers_are_exported_as_tiles_too() {
    let (folder, first) = file(|path| test_files::write(path, "ZSTD"));
    let second = folder.path().join("again.tif");
    fs::copy(&first, &second).unwrap();
    let mut window = open(&[&first, &second]);
    open_panel(&mut window, "map", "Export");
    choose(&mut window, "Use:", "Several layers, merged");
    choose(&mut window, "Make:", "A folder of tiles");
    app(&mut window).exporting.making.set_tile_size(200);
    window.run_steps(2);
    wait(&mut window, "what will be made", is_quiet);
    let order = app(&mut window).order_for(Maker::Export).unwrap();
    assert_eq!(order.suggested_name(), "merged tiles");
    let context = window.ctx.clone();
    let chosen = folder.path().join("both");
    app(&mut window).write(Maker::Export, order, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the tiles", is_quiet);
    assert!(folder.path().join("both/merged_c2_r1.tif").is_file());
    window.get_by_label_contains("Exported 2 tiles to ");
}
