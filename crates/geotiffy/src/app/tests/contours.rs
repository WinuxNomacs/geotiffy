//! Contour lines over the colours of a raster, chosen in the panel "Style", drawn in tiles and saved pictures, and kept in
//! projects.

use geotiffy_core::{ContourLines, Drawn, PlacedRaster, Project, Raster, draw_map};

use super::*;

/// The hills, alone on the map, with the panel "Style" open for them.
fn hills_in_style() -> (TempDir, Window) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("hills.tif");
    test_files::write_hills(&path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
    let mut window = open(&[&path]);
    click(&mut window, "More for hills");
    click(&mut window, "Style");
    // Its histograms are counted first, which moves what lies below them.
    wait(&mut window, "the panel", is_quiet);
    (folder, window)
}

/// Clicks a checkbox, which may lie below the bottom of the panel.
fn tick(window: &mut Window, label: &str) {
    (window.get_by_role_and_label(egui::Role::CheckBox, label)).scroll_to_me();
    window.run_steps(4);
    wait(window, "the panel", is_quiet);
    (window.get_by_role_and_label(egui::Role::CheckBox, label)).click();
    window.run_steps(2);
    wait(window, "the style", is_quiet);
}

fn lines(window: &mut Window) -> Option<ContourLines> {
    style(window, 0).contours
}

/// What "Save picture" writes, and the same drawn by the engine in the style of the layer.
fn saved_and_drawn(window: &mut Window, folder: &TempDir) -> (Vec<f64>, Vec<f64>) {
    let file = folder.path().join("map.png");
    let order = app(window).order(1.0).unwrap();
    saving::save(&order, &file, true).unwrap();
    let raster = Raster::open(folder.path().join("hills.tif")).unwrap();
    let raster = PlacedRaster::new(raster, order.map.as_ref()).unwrap();
    let style = style(window, 0);
    let layer = Drawn::Raster {
        raster: &raster,
        style: &style,
        opacity: 1.0,
        shade: None,
    };
    let drawing = draw_map(&[layer], order.area, order.width, order.height).unwrap();
    let pixels = drawing.picture.rgba.as_chunks::<4>().0.iter();
    (
        stored(&file),
        pixels.map(|pixel| f64::from(pixel[0])).collect(),
    )
}

#[test]
fn contour_lines_are_chosen_under_a_style_of_one_band_and_drawn_over_its_colours() {
    let (folder, mut window) = hills_in_style();
    let (plain, _) = saved_and_drawn(&mut window, &folder);
    assert!(window.query_by_label("Every:").is_none());
    tick(&mut window, "Contour lines");
    assert_eq!(lines(&mut window), Some(ContourLines::new()));
    let (lined, drawn) = saved_and_drawn(&mut window, &folder);
    assert!(lined == drawn && lined != plain);

    // A typed difference, then the lines alone.
    choose(&mut window, "Every:", "A typed difference");
    assert_eq!(lines(&mut window).unwrap().every, Some(10.0));
    type_number(&mut window, "Difference:", "25");
    assert_eq!(lines(&mut window).unwrap().every, Some(25.0));
    tick(&mut window, "Lines alone");
    assert!(lines(&mut window).unwrap().is_alone);
    let (alone, drawn) = saved_and_drawn(&mut window, &folder);
    assert!(alone == drawn && alone != lined);
    choose(&mut window, "Every:", "Following the zoom");
    assert_eq!(lines(&mut window).unwrap().every, None);

    // Three bands have no contour lines.
    choose(&mut window, "Show as:", "Three bands in colour");
    assert_eq!(lines(&mut window), None);
    assert!(window.query_by_label("Contour lines").is_none());
    choose(&mut window, "Show as:", "Relief (hillshade)");
    tick(&mut window, "Contour lines");
    assert!(lines(&mut window).is_some());
    tick(&mut window, "Contour lines");
    assert_eq!(lines(&mut window), None);
}

/// As the labels of vector layers: one picture for the view, and none without them.
#[test]
fn the_heavier_lines_carry_their_heights_in_a_picture_for_the_view() {
    let (_folder, mut window) = hills_in_style();
    let layer = app(&mut window).map.layers()[0].id();
    assert_eq!(app(&mut window).here.labels.drawn(layer), None);
    tick(&mut window, "Contour lines");
    let view = app(&mut window)
        .here
        .view
        .unwrap()
        .area(app(&mut window).here.canvas);
    assert_eq!(
        app(&mut window).here.labels.drawn(layer),
        Some((view, true))
    );
    tick(&mut window, "Values on the heavier lines");
    assert!(!lines(&mut window).unwrap().has_labels);
    assert_eq!(app(&mut window).here.labels.drawn(layer), None);
}

#[test]
fn a_project_keeps_the_contour_lines() {
    let (folder, mut window) = hills_in_style();
    tick(&mut window, "Contour lines");
    tick(&mut window, "Lines alone");
    let kept = lines(&mut window);
    let context = window.ctx.clone();
    let file = folder.path().join("lined.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    let project = Project::load(&file).unwrap();
    let geotiffy_core::LayerContent::File { style, .. } = &project.layers[0].content else {
        panic!("{:?}", project.layers[0].content);
    };
    assert_eq!(style.contours, kept);
    app(&mut window).new_map(&context);
    wait(&mut window, "the empty map", is_quiet);
    app(&mut window).waiting.push_back(file);
    wait(&mut window, "the project", is_quiet);
    assert_eq!(lines(&mut window), kept);
}
