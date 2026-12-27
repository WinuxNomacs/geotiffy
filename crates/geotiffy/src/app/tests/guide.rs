//! The panel "Job": the steps of "Measure stockpiles", and that they give what the tool "Volume" gives.

use super::analysing::{hills, save_sums, use_tool};
use super::*;

/// GeoJSON of two piles on the hills, with their names in the column "Name".
fn write_piles(path: &Path) {
    let squares = [("north", 10.0, 10.0, 20.0), ("south", 100.0, 60.0, 40.0)];
    write_fields(path, &squares);
    let text = fs::read_to_string(path).unwrap();
    fs::write(path, text.replace("\"field\"", "\"Name\"")).unwrap();
}

fn measure_stockpiles(window: &mut Window) {
    from_menu(window, "Jobs", "Measure stockpiles");
}

fn step(number: usize) -> String {
    let titles = [
        "The surface",
        "The piles",
        "How to measure them",
        "The report",
    ];
    format!("Step {number}: {}", titles[number - 1])
}

/// The step that is open.
fn open_step(window: &Window) -> usize {
    let is_open = |number: &usize| {
        let title = step(*number);
        let step = window.get_by_role_and_label(egui::Role::Button, &title);
        step.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    };
    let open: Vec<usize> = (1..=4).filter(is_open).collect();
    assert_eq!(open.len(), 1, "{open:?}");
    open[0]
}

/// All piles of the file together, as the engine finds them.
fn above(raster: &Path, piles: &Path) -> f64 {
    let raster = geotiffy_core::Raster::open(raster).unwrap();
    let outlines = geotiffy_core::Outlines::load(piles, None, None).unwrap();
    let base = geotiffy_core::Base::Rim(geotiffy_core::Rim::Plane);
    let mut go_on = |_| std::ops::ControlFlow::Continue(());
    let found = raster.volumes(1, Some(&outlines), &base, &mut go_on);
    found.unwrap().volumes.iter().map(|it| it.above).sum()
}

#[test]
fn stockpiles_on_the_map_are_measured_with_a_density_alone_and_as_by_the_tool() {
    let (folder, path) = hills();
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let mut window = open(&[&path, &piles]);
    measure_stockpiles(&mut window);
    wait(&mut window, "the polygons", is_quiet);
    // There is one surface and one layer of polygons, so nothing is asked about them.
    assert_eq!(open_step(&window), 3);
    window.get_by_label("piles, 2 polygons. 1 feature without polygons is left out");
    write_in(&mut window, "Density:", "1.6");
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    assert_eq!(open_step(&window), 4);
    let all = above(&path, &piles);
    let cubic = summing::volume_text(all, true);
    let tonnes = summing::tonnes_text(all * 1.6);
    window.get_by_label(&format!("2 piles: {cubic}, {tonnes}"));
    window.get_by_label("Plane through the outline, 1.6 t/m³");
    // Named by their column, and not numbered.
    window.get_by_label("north");
    let by_job = save_sums(&mut window, &folder.path().join("job.csv"));

    let report = app(&mut window).analysing.summing.report().unwrap();
    let context = window.ctx.clone();
    let chosen = folder.path().join("result");
    app(&mut window).write_report(report, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the report", is_quiet);
    let html = fs::read_to_string(folder.path().join("result.html")).unwrap();
    assert!(html.contains("north") && html.contains("Tonnes at 1.6 t/m³"));

    // Only one of the two panels is open, and the tool has what the job had.
    use_tool(&mut window, "map", "Volume");
    assert!(!app(&mut window).panels[JOB].is_open);
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    let by_tool = save_sums(&mut window, &folder.path().join("tool.csv"));
    assert_eq!(by_job, by_tool);
    measure_stockpiles(&mut window);
    assert!(app(&mut window).panels[JOB].is_open && !app(&mut window).panels[ANALYSE].is_open);
    assert_eq!(open_step(&window), 4);
}

#[test]
fn a_job_asks_which_surface_and_measures_again_when_another_is_chosen() {
    let (folder, path) = hills();
    let lower = folder.path().join("lower.tif");
    fs::copy(&path, &lower).unwrap();
    let photo = folder.path().join("photo.tif");
    test_files::write_photograph(&photo, false);
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let mut window = open(&[&path, &lower, &photo, &piles]);
    measure_stockpiles(&mut window);
    wait(&mut window, "the polygons", is_quiet);
    assert_eq!(open_step(&window), 1);
    // A photo has no heights.
    assert!(window.query_by_label("Surface photo").is_none());
    assert!(!is_enabled(&window, &step(3)));
    click(&mut window, "Surface map");
    assert_eq!(open_step(&window), 3);
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    assert_eq!(open_step(&window), 4);

    // Going back changes nothing by itself.
    click(&mut window, &step(1));
    assert_eq!(open_step(&window), 1);
    click(&mut window, "Surface map");
    assert_eq!(open_step(&window), 4);
    // The numbers are not those of another surface.
    click(&mut window, &step(1));
    click(&mut window, "Surface lower");
    assert_eq!(open_step(&window), 3);
    assert!(!is_enabled(&window, &step(4)));
    // Nor those of another density.
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    window.get_by_label("Volume of lower");
    click(&mut window, &step(3));
    write_in(&mut window, "Density:", "2");
    assert!(!is_enabled(&window, &step(4)));
    write_in(&mut window, "Density:", "heavy");
    window.get_by_label_contains("Type the density as a number more than 0");
    assert!(!is_enabled(&window, "Measure"));
}

#[test]
fn a_job_asks_again_for_a_layer_that_is_gone() {
    let (folder, path) = hills();
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let mut window = open(&[&path, &piles]);
    measure_stockpiles(&mut window);
    wait(&mut window, "the polygons", is_quiet);
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    assert_eq!(open_step(&window), 4);
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).remove(layer);
    window.run_steps(4);
    assert_eq!(open_step(&window), 2);
    assert!(!is_enabled(&window, &step(3)));
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).remove(layer);
    window.run_steps(4);
    assert_eq!(open_step(&window), 1);
    assert!(!is_enabled(&window, &step(2)));
}

#[test]
fn a_job_starts_on_an_empty_map_and_takes_the_files_opened_for_its_steps() {
    let (folder, path) = hills();
    let piles = folder.path().join("piles.geojson");
    write_piles(&piles);
    let others = folder.path().join("others.geojson");
    write_piles(&others);
    let mut window = window();
    click(&mut window, "Measure stockpiles");
    assert_eq!(open_step(&window), 1);
    app(&mut window).waiting.push_back(path);
    wait(&mut window, "the surface", is_quiet);
    assert_eq!(open_step(&window), 2);
    app(&mut window).waiting.extend([piles, others]);
    wait(&mut window, "the piles", is_quiet);
    // Two layers could be the piles.
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Piles piles");
    wait(&mut window, "the polygons", is_quiet);
    assert_eq!(open_step(&window), 3);

    // As after "Open a file" in the step, whose dialog no test can answer.
    click(&mut window, &step(2));
    app(&mut window).guide.ask_for_file();
    let third = folder.path().join("third.geojson");
    write_piles(&third);
    app(&mut window).waiting.push_back(third);
    wait(&mut window, "the piles", is_quiet);
    wait(&mut window, "the polygons", is_quiet);
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    let names = app(&mut window).analysing.summing.polygons().of_layer();
    assert_eq!(names.unwrap().name(), "third");
}

fn draw(window: &mut Window, corners: &[(f32, f32)]) {
    for &(x, y) in corners {
        click_map(window, x, y);
    }
    window.key_press(Key::Enter);
    window.run_steps(4);
}

const UPPER: [(f32, f32); 4] = [(-60.0, -70.0), (60.0, -70.0), (60.0, -30.0), (-60.0, -30.0)];
const LOWER: [(f32, f32); 4] = [(-60.0, 10.0), (60.0, 10.0), (60.0, 50.0), (-60.0, 50.0)];

/// The names of the piles that were measured.
fn measured(window: &mut Window) -> Vec<String> {
    let report = app(window).analysing.summing.report().unwrap();
    let outlines = report.shapes.clone().outlines().unwrap();
    outlines.list.into_iter().map(|it| it.name).collect()
}

#[test]
fn a_job_measures_several_piles_drawn_one_after_another() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    measure_stockpiles(&mut window);
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Draw on the map");
    assert!(app(&mut window).analysing.is_drawing());
    assert!(!is_enabled(&window, "Done"));
    draw(&mut window, &UPPER);
    // The next one can be drawn at once.
    assert_eq!(open_step(&window), 2);
    assert!(app(&mut window).analysing.is_drawing());
    // An outline that crosses itself is none, and takes nothing from the others.
    draw(
        &mut window,
        &[(-60.0, 10.0), (60.0, 50.0), (60.0, 10.0), (-60.0, 50.0)],
    );
    window.get_by_label("The outline crosses itself. Draw it again.");
    draw(&mut window, &[(-60.0, 10.0), (60.0, 50.0)]);
    window.get_by_label("An outline takes three corners or more. Draw it again.");
    draw(&mut window, &LOWER);
    write_in(&mut window, "Name of Pile 2", "Gravel");
    click(&mut window, "Done");
    window.run_steps(2);
    assert_eq!(open_step(&window), 3);
    window.get_by_label("2, drawn on the map");
    assert!(!app(&mut window).analysing.is_drawing());
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    window.get_by_label_contains("2 piles: ");
    assert_eq!(measured(&mut window), ["Pile 1", "Gravel"]);

    // One more, and one less.
    click(&mut window, &step(2));
    click(&mut window, "Draw more");
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Remove Pile 1");
    draw(&mut window, &[(-60.0, 60.0), (60.0, 60.0), (0.0, 90.0)]);
    assert!(!is_enabled(&window, &step(4)));
    // Going on is as good as "Done".
    click(&mut window, &step(3));
    window.run_steps(2);
    assert_eq!(open_step(&window), 3);
    assert!(!app(&mut window).analysing.is_drawing());
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    // The number of one that is gone is not given again.
    assert_eq!(measured(&mut window), ["Gravel", "Pile 3"]);
    // Going back while drawing is no "Done".
    click(&mut window, &step(2));
    click(&mut window, "Draw more");
    click(&mut window, &step(1));
    window.run_steps(2);
    assert_eq!(open_step(&window), 1);
}

#[test]
fn piles_drawn_in_a_job_are_saved_as_a_layer_that_takes_their_place() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    measure_stockpiles(&mut window);
    click(&mut window, "Draw on the map");
    draw(&mut window, &UPPER);
    draw(&mut window, &LOWER);
    write_in(&mut window, "Name of Pile 2", "Gravel");
    click(&mut window, "Done");
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    let drawn = save_sums(&mut window, &folder.path().join("drawn.csv"));
    window.get_by_label("Save the outlines as a layer");
    let context = window.ctx.clone();
    let save = |window: &mut Window, file: &Path| {
        let chosen = file.to_owned();
        app(window).save_outlines(&context, move || Ok(Some(chosen)));
        wait(window, "the layer", is_quiet);
    };
    let file = folder.path().join("piles.gpkg");
    save(&mut window, &file);
    wait(&mut window, "the polygons", is_quiet);
    assert!(app(&mut window).analysing.summing.areas.is_empty());
    assert_eq!(open_step(&window), 3);
    window.get_by_label("piles, 2 polygons");
    click(&mut window, "Measure");
    wait(&mut window, "the volumes", is_quiet);
    assert_eq!(measured(&mut window), ["Pile 1", "Gravel"]);
    let saved = save_sums(&mut window, &folder.path().join("saved.csv"));
    assert_eq!(drawn, saved);

    // Others are not written over a file of the map, and stay.
    click(&mut window, &step(2));
    click(&mut window, "Draw on the map");
    draw(&mut window, &UPPER);
    save(&mut window, &file);
    window.get_by_label_contains("the map shows this file. Choose another name.");
    assert_eq!(app(&mut window).analysing.summing.areas.len(), 1);
}
