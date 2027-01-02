//! The job "Find standing water": the ponds on the map and in the list, for any rain.

use super::analysing::use_tool;
use super::guide::{choose_units, open_step};
use super::*;
use geotiffy_core::PondPlace;

const SIZE: (usize, usize) = (500, 400);
const PIXEL: f64 = 0.1;
/// Dishes in ground that rises to the east: their middles in pixels, and how wide and deep they are in metres.
const LARGE: (usize, usize, f64, f64) = (120, 280, 2.0, 0.2);
const SMALL: (usize, usize, f64, f64) = (320, 300, 1.5, 0.12);
/// At the edge of the survey, where little is known about the ground.
const AT_EDGE: (usize, usize, f64, f64) = (10, 180, 1.2, 0.3);
/// A building with a rim around its flat roof.
const ROOF: (usize, usize) = (310, 110);
const DRY: (usize, usize) = (220, 220);

pub(super) fn write_site(path: &Path) {
    test_files::write_surface(path, SIZE, PIXEL, |x, y| {
        let dish = |(column, row, wide, deep): (usize, usize, f64, f64)| {
            let away = (x as f64 - column as f64).hypot(y as f64 - row as f64) * PIXEL;
            deep * (1.0 - away / wide).max(0.0)
        };
        let is_in =
            |rim: usize| (250 + rim..370 - rim).contains(&x) && (60 + rim..160 - rim).contains(&y);
        let building = match (is_in(0), is_in(4)) {
            (true, true) => 4.0,
            (true, false) => 4.3,
            _ => 0.0,
        };
        let dishes = dish(LARGE) + dish(SMALL) + dish(AT_EDGE);
        (20.0 + 0.001 * x as f64 + building - dishes) as f32
    });
}

/// A picture of the site, of which the western part is grass.
fn write_picture(path: &Path) {
    let (west, north) = test_files::GROUND_CORNER;
    let transform = [west, PIXEL, 0.0, north, 0.0, -PIXEL];
    test_files::write_rgba(path, SIZE, transform, 32631, |x, _| match x < 240 {
        true => [60, 110, 40, 255],
        false => [150, 150, 145, 255],
    });
}

pub(super) fn find(window: &mut Window) {
    from_menu(window, "Jobs", "Find standing water");
    window.run_steps(4);
    click(window, "Find the ponds");
    wait(window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
}

/// The site with its ponds found.
pub(super) fn ponds_of_site() -> (TempDir, Window) {
    let (folder, path) = file(write_site);
    let mut window = open(&[&path]);
    find(&mut window);
    (folder, window)
}

pub(super) fn type_rain(window: &mut Window, amount: &str) {
    // The slider of rain begins at its end.
    if window.query_by_label("Amount:").is_none() {
        window
            .get_by_role_and_label(egui::Role::Slider, "Rain:")
            .focus();
        window.step();
        window.key_press(Key::ArrowLeft);
        wait(window, "the first rain", is_quiet);
    }
    type_number(window, "Amount:", amount);
}

pub(super) fn found(window: &mut Window) -> std::rc::Rc<crate::app::standing::Found> {
    app(window).analysing.standing.found().unwrap().clone()
}

/// Where a pixel of the site is seen, from the middle of the map.
pub(super) fn on_map(window: &mut Window, (x, y): (usize, usize)) -> egui::Vec2 {
    window.run_steps(30);
    let app = app(window);
    let (west, north) = test_files::GROUND_CORNER;
    let place = (
        west + (x as f64 + 0.5) * PIXEL,
        north - (y as f64 + 0.5) * PIXEL,
    );
    let canvas = app.here.canvas;
    app.here.view.unwrap().to_window(canvas, place) - canvas.center()
}

pub(super) fn click_site(window: &mut Window, pixel: (usize, usize)) {
    let place = on_map(window, pixel);
    click_map(window, place.x, place.y);
    window.run_steps(4);
    wait(window, "the click", is_quiet);
}

/// The place in the list of the pond at a pixel of the site.
fn pond(window: &mut Window, (x, y): (usize, usize)) -> usize {
    let (west, north) = test_files::GROUND_CORNER;
    let middle = (west + x as f64 * PIXEL, north - y as f64 * PIXEL);
    let is_it = |pond: &geotiffy_core::Pond| {
        (pond.deepest.0 - middle.0).hypot(pond.deepest.1 - middle.1) < 0.5
    };
    found(window).ponds.iter().position(is_it).unwrap()
}

fn chosen(window: &mut Window) -> Option<usize> {
    app(window).analysing.standing.chosen
}

#[test]
fn a_job_finds_the_ponds_of_a_site_in_groups_with_those_that_nobody_has_seen_last() {
    let (_folder, mut window) = ponds_of_site();
    assert_eq!(open_step(&window), 2);
    let found = found(&mut window);
    assert_eq!(found.ponds.len(), 4);
    let [large, small, at_edge] =
        [LARGE, SMALL, AT_EDGE].map(|(x, y, ..)| pond(&mut window, (x, y)));
    // That at the edge holds more than the small one, and still comes after it.
    assert!(at_edge < small, "{at_edge} and {small}");
    assert_eq!(found.group(PondPlace::Ground), [large, small, at_edge]);
    assert!(found.is_mostly_unseen(at_edge) && !found.is_mostly_unseen(small));
    assert_eq!(found.group(PondPlace::Roof), [0]);
    window.get_by_label("On the ground (3)");
    window.get_by_label("On a roof (1)");
    window.get_by_label("mostly not seen");
    window.get_by_label_contains("4 places hold water: ");
    window.get_by_label("Every low spot full");
    // As one reads it: the water of the dish ends at its lower side.
    let depth = found.depth_text(Measures::Metric, large);
    let wanted = geotiffy_core::Measures::Metric.depth();
    let centimetres = wanted.of(found.ponds[large].depth);
    assert!((15.0..20.0).contains(&centimetres), "{centimetres}");
    assert_eq!(depth, format!("{centimetres:.1} cm"));
    window.get_by_label(&depth);
}

#[test]
fn a_click_on_water_chooses_its_pond_and_one_beside_it_says_what_is_there() {
    let (_folder, mut window) = ponds_of_site();
    let small = pond(&mut window, (SMALL.0, SMALL.1));
    click_site(&mut window, (SMALL.0, SMALL.1));
    assert_eq!(chosen(&mut window), Some(small));
    assert!(app(&mut window).identified.is_none());
    let depth = found(&mut window).depth_text(Measures::Metric, small);
    window.get_by_label(&format!("Pond {}: {depth} deep", small + 1));
    window.get_by_label_contains("Held by: Ground that rises gently");

    click_site(&mut window, DRY);
    assert_eq!(chosen(&mut window), Some(small));
    assert!(app(&mut window).identified.is_some());

    // The list takes the map to a pond.
    click(&mut window, "Pond 1");
    window.run_steps(30);
    assert_eq!(chosen(&mut window), Some(0));
    let roof = on_map(&mut window, ROOF);
    assert!(roof.length() < 15.0, "{roof:?}");

    // Another job has no ponds on the map.
    from_menu(&mut window, "Jobs", "Measure stockpiles");
    window.run_steps(4);
    assert!(app(&mut window).standing_shown().is_none());
}

#[test]
fn rain_fills_the_ponds_in_part_and_every_drop_of_it_is_told() {
    let (_folder, mut window) = ponds_of_site();
    let large = pond(&mut window, (LARGE.0, LARGE.1));
    let full = found(&mut window);
    type_rain(&mut window, "3");
    let wetted = found(&mut window);
    assert_eq!(wetted.asked.rain.unwrap().depth, 0.003);
    let (now, most) = (wetted.now(large), full.now(large));
    assert!(now.share > 0.0 && now.share < 1.0, "{now:?}");
    assert!(now.depth < most.depth && now.area < most.area);
    // 3 mm on 50 by 40 m are 6 m³, a little more on the ground than on the map.
    let after = wetted.after.as_ref().unwrap();
    assert!((after.fell - 6.0).abs() < 0.02, "{}", after.fell);
    let all = after.stands + after.elsewhere + after.soaked + after.left;
    assert!((all - after.fell).abs() < 1e-6);
    window.get_by_label("Fell");
    window.get_by_label("Ran off");
    assert!(window.query_by_label("Soaked in").is_none());
    window.get_by_label_contains("open a picture of the site in colour");
    let wet = |found: &crate::app::standing::Found| found.area_of(large).unwrap();
    assert!(wet(&wetted).east - wet(&wetted).west < wet(&full).east - wet(&full).west);

    click(&mut window, "Fill every low spot");
    wait(&mut window, "every low spot", is_quiet);
    assert_eq!(found(&mut window).now(large), most);
    assert!(window.query_by_label("Fell").is_none());
}

#[test]
fn rain_soaks_into_what_is_green_in_the_picture_of_the_site() {
    let (folder, path) = file(write_site);
    let picture = folder.path().join("picture.tif");
    write_picture(&picture);
    let mut window = open(&[&path, &picture]);
    find(&mut window);
    type_rain(&mut window, "10");
    window.get_by_label("All of it runs off, as on paving or on wet ground.");
    assert_eq!(found(&mut window).after.as_ref().unwrap().soaked, 0.0);
    type_number(&mut window, "Soaks into soft ground:", "50");
    let after = found(&mut window);
    let after = after.after.as_ref().unwrap();
    // Half of 10 mm on 24 by 40 m.
    assert!((after.soaked - 4.8).abs() < 0.05, "{}", after.soaked);
    window.get_by_label("Soaked in");

    // Without the picture nobody knows where the ground is soft.
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).remove(layer);
    window.run_steps(4);
    wait(&mut window, "the ponds without the picture", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
    assert_eq!(found(&mut window).after.as_ref().unwrap().soaked, 0.0);
}

#[test]
fn ponds_smaller_than_what_is_typed_are_left_out_and_words_are_refused() {
    let (_folder, mut window) = ponds_of_site();
    write_in(&mut window, "Hide less deep than", "14");
    let found = found(&mut window);
    assert_eq!((found.ponds.len(), found.smaller), (3, 1));
    window.get_by_label("1 smaller hollow is left out.");
    write_in(&mut window, "Hide less area than", "much");
    window.get_by_label("Type a depth and an area of 0 or more.");
}

#[test]
fn finding_ponds_can_be_stopped_and_gone_on_with() {
    let (_folder, path) = file(write_site);
    let mut window = open(&[&path]);
    app(&mut window).analysing.standing.is_held = true;
    from_menu(&mut window, "Jobs", "Find standing water");
    window.run_steps(4);
    click(&mut window, "Find the ponds");
    wait(&mut window, "the work", |app| {
        app.analysing.standing.progress().is_some()
    });
    thread::sleep(Duration::from_millis(350));
    window.step();
    window.get_by_label("Finding where water stands.");
    click(&mut window, "Stop");
    wait(&mut window, "the end of it", is_quiet);
    window.get_by_label("Stopped.");
    assert!(app(&mut window).analysing.standing.found().is_none());
    app(&mut window).analysing.standing.is_held = false;
    click(&mut window, "Go on finding");
    wait(&mut window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
}

#[test]
fn ponds_go_with_their_surface_and_another_asks_again() {
    let (folder, mut window) = ponds_of_site();
    let other = folder.path().join("other.tif");
    test_files::write_surface(&other, SIZE, PIXEL, |x, _| 20.0 + 0.001 * x as f32);
    app(&mut window).waiting.push_back(other);
    wait(&mut window, "the other surface", is_quiet);
    // It stays with the one that it began with.
    assert_eq!(open_step(&window), 2);
    assert_eq!(found(&mut window).ponds.len(), 4);
    let site = app(&mut window).map.layers()[1].id();
    app(&mut window).remove(site);
    window.run_steps(4);
    assert!(app(&mut window).analysing.standing.found().is_none());
    assert_eq!(open_step(&window), 1);
    click(&mut window, "Find the ponds");
    wait(&mut window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
    window.get_by_label("No place holds water");
}

#[test]
fn ponds_are_shown_in_the_units_chosen() {
    let (_folder, mut window) = ponds_of_site();
    choose_units(&mut window, "United States");
    wait(&mut window, "the units", is_quiet);
    let large = pond(&mut window, (LARGE.0, LARGE.1));
    let inches = found(&mut window).ponds[large].depth / 0.0254;
    window.get_by_label(&format!("{inches:.1} in"));
    type_rain(&mut window, "1");
    let depth = found(&mut window).asked.rain.unwrap().depth;
    assert!((depth - 0.0254).abs() < 1e-9, "{depth}");
}

#[test]
fn another_tool_has_no_ponds_on_the_map() {
    let (_folder, mut window) = ponds_of_site();
    assert!(app(&mut window).standing_shown().is_some());
    use_tool(&mut window, "map", "Fill with water");
    assert!(app(&mut window).standing_shown().is_none());
}

#[test]
fn a_click_sets_a_drain_that_empties_its_pond_and_another_takes_it_away() {
    let (_folder, mut window) = ponds_of_site();
    let all = found(&mut window).ponds.clone();
    click(&mut window, "Water can leave here");
    click_site(&mut window, (LARGE.0, LARGE.1));
    assert_eq!(app(&mut window).guide.drains().len(), 1);
    assert_eq!(found(&mut window).ponds.len(), 3);
    window.get_by_label("Water leaves at 1 place.");
    assert!(app(&mut window).identified.is_none() && chosen(&mut window).is_none());
    click_site(&mut window, (LARGE.0, LARGE.1));
    assert_eq!(app(&mut window).guide.drains(), []);
    assert_eq!(found(&mut window).ponds, all);

    // Nothing is known beside the survey.
    click_site(&mut window, (200, SIZE.1 + 40));
    assert_eq!(app(&mut window).guide.drains(), []);
    window.get_by_label("The surface has no heights there.");

    // One tool at a time has the clicks.
    from_menu(&mut window, "Measure on the map", "Measure length");
    assert!(!app(&mut window).guide.sets_drains());
    click(&mut window, "Water can leave here");
    assert!(app(&mut window).here.measuring.is_none());
    window.key_press(Key::Escape);
    window.run_steps(2);
    assert!(!app(&mut window).guide.sets_drains());
}

/// Takes a tool that shows marks, and waits until the brush can paint.
pub(super) fn take_brush(window: &mut Window, tool: &str) {
    click(window, tool);
    window.run_steps(2);
    wait(window, "the marks", |app| {
        is_quiet(app) && app.brush().is_some()
    });
}

#[test]
fn trees_and_buildings_are_corrected_with_a_brush_and_the_ponds_found_again() {
    let (_folder, mut window) = ponds_of_site();
    take_brush(&mut window, "Correct trees and buildings");
    assert_eq!(layers(&mut window), ["trees-and-buildings", "map"]);
    let marks = app(&mut window).map.layers()[0].id();
    let file = app(&mut window).shown[&marks].file.path().to_owned();
    assert!(!is_enabled(&window, "Find the ponds again"));
    assert!(app(&mut window).guide.is_marks(marks));

    // What looked like a building is ground, and there is a tree over the large pond.
    click(&mut window, "Paint Ground");
    type_number(&mut window, "Width of the brush:", "200");
    click_site(&mut window, ROOF);
    click(&mut window, "Paint Tree");
    type_number(&mut window, "Width of the brush:", "60");
    click_site(&mut window, (LARGE.0, LARGE.1));
    // Nothing is found again before the user says so.
    assert_eq!(found(&mut window).group(PondPlace::Roof), [0]);
    click(&mut window, "Find the ponds again");
    window.run_steps(2);
    wait(&mut window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
    let corrected = found(&mut window);
    assert!(corrected.group(PondPlace::Roof).is_empty());
    assert_eq!(corrected.ponds.len(), 3);
    assert!(app(&mut window).brush().is_none());
    assert!(!app(&mut window).map.layer(marks).unwrap().is_visible);

    // They are kept, seen again, and can be taken back.
    take_brush(&mut window, "Correct trees and buildings");
    assert!(app(&mut window).map.layer(marks).unwrap().is_visible);
    click(&mut window, "Undo");
    wait(&mut window, "the undo", is_quiet);
    click(&mut window, "Find the ponds again");
    window.run_steps(2);
    wait(&mut window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
    assert_eq!(found(&mut window).ponds.len(), 4);

    app(&mut window).close();
    assert!(!file.parent().unwrap().exists());
}

#[test]
fn a_site_without_trees_and_buildings_gets_empty_marks_to_paint_on() {
    let (_folder, path) = file(|path| {
        test_files::write_surface(path, (300, 200), PIXEL, |x, y| {
            let away = (x as f64 - 150.0).hypot(y as f64 - 100.0) * PIXEL;
            (20.0 + 0.001 * x as f64 - 0.2 * (1.0 - away / 2.0).max(0.0)) as f32
        });
    });
    let mut window = open(&[&path]);
    find(&mut window);
    assert_eq!(found(&mut window).group(PondPlace::Ground), [0]);
    take_brush(&mut window, "Correct trees and buildings");
    type_number(&mut window, "Width of the brush:", "100");
    click_site(&mut window, (150, 100));
    click(&mut window, "Find the ponds again");
    window.run_steps(2);
    wait(&mut window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
    assert_eq!(found(&mut window).group(PondPlace::Roof), [0]);

    // With trees all over it there is no ground, which can be taken back.
    take_brush(&mut window, "Correct trees and buildings");
    click(&mut window, "Paint Tree");
    type_number(&mut window, "Width of the brush:", "1000");
    click_site(&mut window, (150, 100));
    click(&mut window, "Find the ponds again");
    window.run_steps(2);
    wait(&mut window, "the trouble", is_quiet);
    assert!(app(&mut window).analysing.standing.found().is_none());
    take_brush(&mut window, "Correct trees and buildings");
    click(&mut window, "Undo");
    wait(&mut window, "the undo", is_quiet);
    click(&mut window, "Find the ponds again");
    window.run_steps(2);
    wait(&mut window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
}

#[test]
fn soft_ground_is_shown_and_corrected_and_the_rain_follows_at_once() {
    let (folder, path) = file(write_site);
    let picture = folder.path().join("picture.tif");
    write_picture(&picture);
    let mut window = open(&[&path, &picture]);
    find(&mut window);
    type_rain(&mut window, "10");
    type_number(&mut window, "Soaks into soft ground:", "50");
    let soaked = |window: &mut Window| found(window).after.as_ref().unwrap().soaked;
    let before = soaked(&mut window);
    take_brush(&mut window, "Show soft ground");
    assert_eq!(layers(&mut window)[0], "soft-ground");
    assert!((soaked(&mut window) - before).abs() < 0.05);
    // A paved yard 10 m wide in the lawn: half of 10 mm on 78.5 square metres no longer soak in.
    click(&mut window, "Paint Paved");
    let marks = app(&mut window).map.layers()[0].id();
    let marks = app(&mut window).shown[&marks].file.path().to_owned();
    let pixel = SIZE.0 as f64 * PIXEL / info(&marks).width as f64;
    type_number(
        &mut window,
        "Width of the brush:",
        &format!("{:.0}", 10.0 / pixel),
    );
    click_site(&mut window, (120, 200));
    let less = before - soaked(&mut window);
    let wanted = std::f64::consts::PI * 25.0 * 0.01 * 0.5;
    assert!((less - wanted).abs() < 0.03, "{less}");

    // With nothing soaking in there is nothing to paint.
    type_number(&mut window, "Soaks into soft ground:", "0");
    assert!(app(&mut window).brush().is_none());
}

#[test]
fn the_marks_of_ponds_belong_to_no_project_and_go_with_another_job() {
    let (_folder, mut window) = ponds_of_site();
    take_brush(&mut window, "Correct trees and buildings");
    click(&mut window, "Paint Tree");
    click_site(&mut window, DRY);
    assert_eq!(app(&mut window).lacking_edits("Pages"), None);
    from_menu(&mut window, "Jobs", "Measure stockpiles");
    window.run_steps(4);
    assert!(app(&mut window).brush().is_none());
    let marks = app(&mut window).map.layers()[0].id();
    assert!(!app(&mut window).map.layer(marks).unwrap().is_visible);
}

#[test]
fn a_drain_stays_on_its_place_when_the_map_is_shown_in_another_system() {
    let (_folder, mut window) = ponds_of_site();
    click(&mut window, "Water can leave here");
    click_site(&mut window, (LARGE.0, LARGE.1));
    let before = app(&mut window).guide.drains()[0];
    let context = window.ctx.clone();
    let degrees = Crs::from_epsg(4326).unwrap();
    app(&mut window).change_crs(degrees, &context);
    window.run_steps(4);
    wait(&mut window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
    let after = app(&mut window).guide.drains()[0];
    assert!(after.0.abs() < 180.0 && before.0 > 180.0, "{after:?}");
    assert_eq!(found(&mut window).ponds.len(), 3);
    // The water is found where it is in this system too.
    let small = found(&mut window).ponds[1].deepest;
    let index = found(&mut window).pond_at(small, 1e-7);
    assert_eq!(index, Some(1));
}

/// Saves the ponds, with the file that the user would choose in the dialog, and gives the number and the area of each polygon.
fn save_ponds(window: &mut Window, result: &Path) -> Vec<(f64, f64)> {
    window.get_by_label("Save the ponds as a layer");
    let context = window.ctx.clone();
    let chosen = result.to_owned();
    app(window).save_ponds(&context, move || Ok(Some(chosen)));
    wait(window, "the layer", is_quiet);
    test_files::read_sized(result, "number")
}

#[test]
fn the_ponds_are_saved_as_a_layer_full_or_with_the_rain_that_is_set() {
    let (folder, mut window) = ponds_of_site();
    assert_eq!(
        app(&mut window).name_for_ponds().as_deref(),
        Some("map-ponds.gpkg")
    );
    let full = save_ponds(&mut window, &folder.path().join("full.gpkg"));
    let mut numbers: Vec<f64> = full.iter().map(|it| it.0).collect();
    numbers.sort_by(f64::total_cmp);
    assert_eq!(numbers, [1.0, 2.0, 3.0, 4.0]);
    // Named as the layer in the file is.
    assert_eq!(layers(&mut window)[0], "ponds");

    type_rain(&mut window, "3");
    assert_eq!(
        app(&mut window).name_for_ponds().as_deref(),
        Some("map-ponds-3mm.gpkg")
    );
    let rained = save_ponds(&mut window, &folder.path().join("rained.gpkg"));
    let area = |polygons: &[(f64, f64)]| -> f64 { polygons.iter().map(|it| it.1).sum() };
    assert!(area(&rained) < area(&full) * 0.8, "{}", area(&rained));
    // As much as the list says.
    let found = found(&mut window);
    let listed: f64 = (0..found.ponds.len())
        .map(|index| found.now(index).area)
        .sum();
    assert!((area(&rained) / listed - 1.0).abs() < 0.02, "{listed}");

    // Rain that leaves no pond writes no file, and says so.
    type_rain(&mut window, "0");
    let none = folder.path().join("none.gpkg");
    let context = window.ctx.clone();
    let chosen = none.clone();
    app(&mut window).save_ponds(&context, move || Ok(Some(chosen)));
    wait(&mut window, "the answer", is_quiet);
    assert!(!none.exists());
    let said = app(&mut window).messages.last().cloned().unwrap();
    assert!(said.contains("No pond has enough water"), "{said}");
}

#[test]
fn the_water_is_drawn_sharper_where_the_map_shows_a_small_part_of_a_large_survey() {
    // 4000 pixels across, of which the picture of all has every other one, and the map shows more than a picture holds.
    let (_folder, path) = file(|path| {
        test_files::write_surface(path, (4000, 400), 0.1, |x, y| {
            let away = (x as f64 - 2000.0).hypot(y as f64 - 200.0) * 0.1;
            (20.0 + 0.0001 * x as f64 - 0.2 * (1.0 - away / 3.0).max(0.0)) as f32
        });
    });
    let mut window = open(&[&path]);
    find(&mut window);
    let seen = |window: &mut Window| {
        let app = app(window);
        app.here.view.unwrap().area(app.here.canvas)
    };
    let all = seen(&mut window);
    assert!(app(&mut window).analysing.standing.sharper(all).is_none());
    click(&mut window, "Pond 1");
    window.run_steps(30);
    wait(&mut window, "the sharper picture", is_quiet);
    let near = seen(&mut window);
    assert!(near.east - near.west < 100.0);
    let wet = |window: &mut Window| {
        let standing = &app(window).analysing.standing;
        standing.sharper(near).unwrap().filled()
    };
    let full = wet(&mut window);
    assert!(full > 1000, "{full}");
    // Not of the whole again.
    assert!(app(&mut window).analysing.standing.sharper(all).is_none());
    // Other rain has a picture of its own: so little that the pond is far from full.
    type_rain(&mut window, "0.2");
    window.run_steps(4);
    wait(&mut window, "the sharper picture", is_quiet);
    let rained = wet(&mut window);
    assert!(rained > 0 && rained < full * 2 / 3, "{rained} of {full}");
}

#[test]
fn the_water_lies_flat_in_3d_with_each_pond_at_its_own_level() {
    let (_folder, mut window) = ponds_of_site();
    let full = found(&mut window);
    let (lowest, highest) = full.surface.heights.unwrap();
    // The dishes lie in ground at 20 m. The roof holds water up to the lowest place of its rim, which is 4.3 m above the ground at its western side.
    assert!((19.9..20.1).contains(&lowest), "{lowest}");
    assert!((24.54..24.56).contains(&highest), "{highest}");
    let corners = full.surface.triangles.len();
    assert!(corners > 0 && corners.is_multiple_of(6));
    // Every corner of a pond is as high as the others.
    let roof = full.ponds[0].level;
    let on_roof = |corner: &&geotiffy_core::Corner3d| corner.at[2] > 22.0;
    let mut levels = full.surface.triangles.iter().filter(on_roof);
    assert!(levels.all(|corner| (f64::from(corner.at[2]) - roof).abs() < 1e-3));

    type_rain(&mut window, "3");
    let rained = found(&mut window);
    assert!(rained.surface.triangles.len() < corners);
}

#[test]
fn the_3d_view_shows_the_water_of_the_ponds_and_loses_it_with_the_job() {
    let (_folder, path) = file(write_site);
    let card = crate::app::scene3d::card();
    let mut window = super::scene3d::in_3d(&[&path], card, [1000.0, 733.0]);
    find(&mut window);
    window.run_steps(2);
    let surface = found(&mut window).surface.clone();
    let water = |window: &mut Window| app(window).here.scene.as_ref().unwrap().water.clone();
    assert!(std::sync::Arc::ptr_eq(
        &water(&mut window).unwrap(),
        &surface
    ));
    from_menu(&mut window, "Jobs", "Measure stockpiles");
    window.run_steps(4);
    assert!(water(&mut window).is_none());
}

/// What was seen on site at a pond, by its place in the list.
fn seen(window: &mut Window, index: usize) -> Option<geotiffy_core::PondCheck> {
    let found = found(window);
    app(window).analysing.standing.seen_at(&found)[index].cloned()
}

/// Takes away what is typed in a field.
fn empty(window: &mut Window, label: &str) {
    window
        .get_by_role_and_label(egui::Role::TextInput, label)
        .focus();
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    window.key_press(Key::Backspace);
    window.run_steps(2);
    wait(window, "the empty field", is_quiet);
}

fn choose_pond(window: &mut Window, index: usize) {
    click(window, &format!("Pond {}", index + 1));
    wait(window, "the pond", is_quiet);
    assert_eq!(chosen(window), Some(index));
}

#[test]
fn what_is_seen_on_site_is_said_for_the_chosen_pond_and_shown_in_the_list() {
    use geotiffy_core::PondState;
    let (_folder, mut window) = ponds_of_site();
    let [large, small, at_edge] =
        [LARGE, SMALL, AT_EDGE].map(|(x, y, ..)| pond(&mut window, (x, y)));
    assert!(window.query_by_label("On site").is_none());
    choose_pond(&mut window, small);
    window.get_by_label("On site");
    assert_eq!(seen(&mut window, small), None);
    click(&mut window, "Confirmed");
    write_in(&mut window, "Depth measured", "5");
    click(&mut window, "On a path");
    write_in(&mut window, "Note", "by the door");
    wait(&mut window, "the check", is_quiet);
    let check = seen(&mut window, small).unwrap();
    assert_eq!((check.state, check.on_path), (PondState::Confirmed, true));
    assert_eq!(check.note, "by the door");
    // Typed in centimetres, and kept in the metres of the survey.
    assert!((check.measured.unwrap() - 0.05).abs() < 1e-9, "{check:?}");
    assert_eq!(check.place, found(&mut window).places[small]);
    window.get_by_label("5.0 cm*");
    window.get_by_label("* measured on site");
    window.get_by_label("confirmed, path");
    window.get_by_label("On the ground (3, 1 confirmed)");
    // In inches it is the same depth.
    choose_units(&mut window, "United States");
    window.get_by_label("2.0 in*");
    choose_units(&mut window, "Metric");
    // Words are no depth, and what was there stays.
    write_in(&mut window, "Depth measured", "deep");
    window.get_by_label("Type a depth of 0 or more.");
    assert!((seen(&mut window, small).unwrap().measured.unwrap() - 0.05).abs() < 1e-9);
    empty(&mut window, "Depth measured");
    assert_eq!(seen(&mut window, small).unwrap().measured, None);
    assert!(window.query_by_label("* measured on site").is_none());

    // Through the list as it stands: the one at the edge comes after it.
    click(&mut window, "Next");
    wait(&mut window, "the next", is_quiet);
    assert_eq!(chosen(&mut window), Some(at_edge));
    click(&mut window, "Previous");
    click(&mut window, "Previous");
    wait(&mut window, "the one before", is_quiet);
    assert_eq!(chosen(&mut window), Some(large));
    // Taking all back leaves no check.
    choose_pond(&mut window, small);
    click(&mut window, "Not checked");
    click(&mut window, "On a path");
    empty(&mut window, "Note");
    assert_eq!(seen(&mut window, small), None);
    assert!(app(&mut window).analysing.standing.checked().is_empty());
}

#[test]
fn a_pond_that_is_not_there_fades_and_leaves_the_sums() {
    let (_folder, mut window) = ponds_of_site();
    let [large, small, at_edge] =
        [LARGE, SMALL, AT_EDGE].map(|(x, y, ..)| pond(&mut window, (x, y)));
    let before = found(&mut window);
    let all: f64 = before.ponds.iter().map(|pond| pond.volume).sum();
    let blue = |found: &crate::app::standing::Found| {
        let place = found.ponds[large].deepest;
        found.colour_at(place).unwrap()
    };
    assert!(blue(&before).a() > 150, "{:?}", blue(&before));
    choose_pond(&mut window, large);
    click(&mut window, "Not there");
    wait(&mut window, "the ponds without it", |app| {
        is_quiet(app) && (app.analysing.standing.found()).is_some_and(|found| found.is_gone(large))
    });
    let found = found(&mut window);
    assert!(!found.is_gone(small));
    // Nearly see-through, last in its group, and not counted.
    assert!(blue(&found).a() < 60, "{:?}", blue(&found));
    assert_eq!(found.group(PondPlace::Ground), [small, at_edge, large]);
    window.get_by_label("not there");
    window.get_by_label("1 more was looked for on site and is not there.");
    let left = all - found.ponds[large].volume;
    let text = crate::app::standing::water_text(Measures::Metric, left, true);
    window.get_by_label(&format!("3 places hold water: {text} when full"));
    // Nor has it water in 3D.
    assert!(found.surface.triangles.len() < before.surface.triangles.len());
    // After rain, what would stand there is told apart.
    type_rain(&mut window, "20");
    window.get_by_label("Where no pond is");
    // It comes back.
    click(&mut window, "Confirmed");
    wait(&mut window, "the ponds with it", |app| {
        is_quiet(app) && (app.analysing.standing.found()).is_some_and(|found| !found.is_gone(large))
    });
    assert!(window.query_by_label("Where no pond is").is_none());
}

#[test]
fn checks_are_saved_with_the_ponds_and_taken_back_from_the_layer_at_their_places() {
    use geotiffy_core::PondState;
    let (folder, mut window) = ponds_of_site();
    let [large, small] = [LARGE, SMALL].map(|(x, y, ..)| pond(&mut window, (x, y)));
    choose_pond(&mut window, small);
    click(&mut window, "Confirmed");
    write_in(&mut window, "Note", "by the door");
    choose_pond(&mut window, large);
    click(&mut window, "Not there");
    wait(&mut window, "the ponds", is_quiet);
    assert!(
        window
            .query_by_label("Take what was seen on site")
            .is_none()
    );
    let saved = folder.path().join("seen.gpkg");
    save_ponds(&mut window, &saved);
    drop(window);

    // Another day: the survey and the layer.
    let site = folder.path().join("site.tif");
    write_site(&site);
    let mut window = open(&[&site, &saved]);
    find(&mut window);
    let [large, small] = [LARGE, SMALL].map(|(x, y, ..)| pond(&mut window, (x, y)));
    assert_eq!(seen(&mut window, small), None);
    click(&mut window, "Take what was seen on site");
    wait(&mut window, "the checks", |app| {
        is_quiet(app) && !app.analysing.standing.is_taking()
    });
    window.run_steps(4);
    wait(&mut window, "the ponds", is_quiet);
    window.get_by_label("Taken for 2 ponds.");
    let check = seen(&mut window, small).unwrap();
    assert_eq!(
        (check.state, check.note.as_str()),
        (PondState::Confirmed, "by the door")
    );
    assert_eq!(check.place, found(&mut window).places[small]);
    assert_eq!(seen(&mut window, large).unwrap().state, PondState::NotThere);
    assert!(found(&mut window).is_gone(large));
    // Taken twice, they are no more.
    click(&mut window, "Take what was seen on site");
    wait(&mut window, "the checks", |app| {
        is_quiet(app) && !app.analysing.standing.is_taking()
    });
    assert_eq!(app(&mut window).analysing.standing.checked().len(), 2);

    // A drain takes the small pond away: its check is shown as left over, and goes only when asked.
    click(&mut window, "Water can leave here");
    click_site(&mut window, (SMALL.0, SMALL.1));
    assert_eq!(found(&mut window).ponds.len(), 3);
    window.get_by_label("1 pond that was looked at is no longer found:");
    window.get_by_label("Confirmed: by the door");
    assert_eq!(app(&mut window).analysing.standing.checked().len(), 2);
    // Without the drain it is the check of its pond again.
    click_site(&mut window, (SMALL.0, SMALL.1));
    assert!(window.query_by_label_contains("no longer found").is_none());
    let small = pond(&mut window, (SMALL.0, SMALL.1));
    assert_eq!(seen(&mut window, small).unwrap().note, "by the door");
    click_site(&mut window, (SMALL.0, SMALL.1));
    window.key_press(Key::Escape);
    window.run_steps(2);
    click(&mut window, "Forget them");
    assert_eq!(app(&mut window).analysing.standing.checked().len(), 1);
    assert!(window.query_by_label_contains("no longer found").is_none());
}

#[test]
fn the_report_is_a_step_of_its_own_and_tells_the_ponds_as_they_are_shown() {
    let (folder, path) = file(write_site);
    let mut window = open(&[&path]);
    find(&mut window);
    // The ponds stay open when they are found, since there is more to say about them.
    assert_eq!(open_step(&window), 2);
    let small = pond(&mut window, (SMALL.0, SMALL.1));
    choose_pond(&mut window, small);
    click(&mut window, "Confirmed");
    write_in(&mut window, "Note", "by the door");
    click(&mut window, "Go on to the report");
    window.run_steps(2);
    assert_eq!(open_step(&window), 3);
    window.get_by_label("4 ponds, 1 confirmed");
    window.get_by_label_contains("Its map shows the surface in grey.");
    window.get_by_label("Save the report");
    let report = {
        let found = found(&mut window);
        app(&mut window).analysing.standing.report(&found)
    };
    assert_eq!(saving::Reporting::name(&*report), "map-standing-water.html");
    let html = super::guide::save_report(&mut window, report, &folder.path().join("grey.html"));
    assert!(html.contains("Standing water: map.tif"), "{html}");
    assert!(html.contains("by the door") && html.contains("Every low spot"));
    // Back at the ponds, with rain and a picture of the site: the report follows both.
    click(&mut window, "Step 2: Where water stands");
    window.run_steps(2);
    assert_eq!(open_step(&window), 2);
    let picture = folder.path().join("picture.tif");
    write_picture(&picture);
    super::ground::open_more(&mut window, &picture);
    type_rain(&mut window, "10");
    assert_eq!(open_step(&window), 2);
    click(&mut window, "Step 3: The report");
    window.run_steps(2);
    window.get_by_label("Its map lies over picture.");
    let found = found(&mut window);
    let report = app(&mut window).analysing.standing.report(&found);
    let over = super::guide::save_report(&mut window, report, &folder.path().join("rain.html"));
    assert!(over.contains("by the door") && over.contains("10 mm"));
    assert!(!over.contains("Every low spot"));
    // The same without the picture has another map.
    let standing = &mut app(&mut window).analysing.standing;
    standing.over = None;
    let report = standing.report(&found);
    let grey = super::guide::save_report(&mut window, report, &folder.path().join("no.html"));
    assert!(
        map_of(&over) != map_of(&grey),
        "the picture changes nothing"
    );
}

/// The picture inside a report.
fn map_of(html: &str) -> &str {
    let from = html.find("data:image/png;base64,").unwrap();
    let length = html[from..].find('"').unwrap();
    &html[from..from + length]
}

#[test]
fn a_surface_that_is_read_anew_keeps_its_job_with_what_was_seen_on_site() {
    use geotiffy_core::PondState;
    let (_folder, mut window) = ponds_of_site();
    let small = pond(&mut window, (SMALL.0, SMALL.1));
    choose_pond(&mut window, small);
    click(&mut window, "Confirmed");
    wait(&mut window, "the check", is_quiet);
    // As when its overviews are done: the same layer, read again.
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).read_anew(layer);
    window.run_steps(4);
    wait(&mut window, "the ponds", |app| {
        is_quiet(app) && app.analysing.standing.found().is_some()
    });
    window.run_steps(4);
    assert!(window.query_by_label("Find the ponds").is_none());
    let small = pond(&mut window, (SMALL.0, SMALL.1));
    assert_eq!(
        seen(&mut window, small).unwrap().state,
        PondState::Confirmed
    );
}

#[test]
fn a_stroke_on_soft_ground_keeps_the_ponds_on_the_map_until_the_rain_is_known_again() {
    let (folder, path) = file(write_site);
    let picture = folder.path().join("picture.tif");
    write_picture(&picture);
    let mut window = open(&[&path, &picture]);
    find(&mut window);
    type_rain(&mut window, "10");
    type_number(&mut window, "Soaks into soft ground:", "50");
    take_brush(&mut window, "Show soft ground");
    click(&mut window, "Paint Paved");
    type_number(&mut window, "Width of the brush:", "40");
    let before = found(&mut window);
    let place = on_map(&mut window, (120, 200));
    click_map(&mut window, place.x, place.y);
    // The surface is the same: its ponds stay while the rain is worked out for the ground as it is painted now, and are
    // not found from the beginning, which takes as long as the first time.
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        window.step();
        let now = app(&mut window).analysing.standing.found().cloned();
        let now = now.expect("the ponds stay");
        let soaks = |found: &crate::app::standing::Found| found.after.as_ref().unwrap().soaked;
        if soaks(&now) < soaks(&before) - 0.01 {
            break;
        }
        assert!(Instant::now() < deadline, "the rain after the stroke");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn what_is_taken_from_a_layer_for_the_chosen_pond_is_not_typed_over_by_its_empty_field() {
    let (folder, mut window) = ponds_of_site();
    let small = pond(&mut window, (SMALL.0, SMALL.1));
    choose_pond(&mut window, small);
    click(&mut window, "Confirmed");
    write_in(&mut window, "Depth measured", "5");
    wait(&mut window, "the check", is_quiet);
    let saved = folder.path().join("seen.gpkg");
    save_ponds(&mut window, &saved);
    drop(window);

    let site = folder.path().join("site.tif");
    write_site(&site);
    let mut window = open(&[&site, &saved]);
    find(&mut window);
    let small = pond(&mut window, (SMALL.0, SMALL.1));
    // The pond is chosen, and its field for the depth is empty, when its depth arrives.
    choose_pond(&mut window, small);
    click(&mut window, "Take what was seen on site");
    wait(&mut window, "the checks", |app| {
        is_quiet(app) && !app.analysing.standing.is_taking()
    });
    window.run_steps(4);
    wait(&mut window, "the ponds", is_quiet);
    let check = seen(&mut window, small).unwrap();
    assert!(
        check
            .measured
            .is_some_and(|depth| (depth - 0.05).abs() < 1e-9),
        "{check:?}"
    );
    window.get_by_label("5.0 cm*");
}
