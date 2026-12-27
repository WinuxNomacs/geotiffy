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

#[test]
fn a_job_measures_a_pile_drawn_on_the_map() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    measure_stockpiles(&mut window);
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Draw one");
    assert!(app(&mut window).analysing.is_drawing());
    assert!(!is_enabled(&window, "Draw one"));
    for (x, y) in [(-60.0, -30.0), (60.0, -30.0), (60.0, 30.0), (-60.0, 30.0)] {
        click_map(&mut window, x, y);
    }
    assert_eq!(open_step(&window), 2);
    window.key_press(Key::Enter);
    window.run_steps(4);
    assert_eq!(open_step(&window), 3);
    click(&mut window, "Measure");
    wait(&mut window, "the volume", is_quiet);
    window.get_by_label_contains("1 pile: ");

    // Drawn anew, the next step is at hand again.
    click(&mut window, &step(2));
    click(&mut window, "Draw again");
    assert_eq!(open_step(&window), 2);
    for (x, y) in [(-40.0, -30.0), (40.0, -30.0), (40.0, 30.0)] {
        click_map(&mut window, x, y);
    }
    window.key_press(Key::Enter);
    window.run_steps(4);
    assert_eq!(open_step(&window), 3);

    // An outline that crosses itself is none.
    click(&mut window, &step(2));
    click(&mut window, "Draw again");
    for (x, y) in [(-60.0, -30.0), (60.0, 30.0), (60.0, -30.0), (-60.0, 30.0)] {
        click_map(&mut window, x, y);
    }
    window.key_press(Key::Enter);
    window.run_steps(4);
    assert_eq!(open_step(&window), 2);
    window.get_by_label("The outline crosses itself. Draw it again.");
}
