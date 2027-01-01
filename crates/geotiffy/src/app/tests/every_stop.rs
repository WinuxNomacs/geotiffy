//! Every place of the window with the keyboard alone, in the least room: text of 200% on a screen of 1366 x 768.

use egui::epaint::ClippedShape;
use egui_kittest::kittest::By;

use super::*;

/// What has the focus: its kind and name, where it is, and all that is drawn there.
struct Stop {
    id: egui::Id,
    kind: String,
    name: String,
    place: egui::Rect,
    drawn: Vec<ClippedShape>,
}

fn drawn_at(window: &Window, place: egui::Rect) -> Vec<ClippedShape> {
    let is_there = |shape: &&ClippedShape| {
        let bounds = shape.shape.visual_bounding_rect();
        bounds.intersect(shape.clip_rect).intersects(place)
    };
    let shapes = &window.output().shapes;
    shapes.iter().filter(is_there).cloned().collect()
}

fn stop(window: &Window) -> Option<Stop> {
    let id = window.ctx.memory(|memory| memory.focused())?;
    let place = window.ctx.read_response(id)?.interact_rect;
    let nodes = window.query_all(By::new().predicate(|node| node.is_focused()));
    let node = nodes.last()?.accesskit_node();
    Some(Stop {
        id,
        kind: format!("{:?}", node.role()),
        name: node.label().or(node.value()).unwrap_or_default(),
        place,
        drawn: drawn_at(window, place),
    })
}

/// Goes once around with Tab, and gives the names of the stops.
#[track_caller]
fn go_around(window: &mut Window) -> Vec<String> {
    let context = window.ctx.clone();
    let mut stops: Vec<Stop> = Vec::new();
    let mut faults = Vec::new();
    loop {
        window.key_press(Key::Tab);
        window.run_steps(6);
        let passed: Vec<&str> = stops.iter().map(|stop| stop.name.as_str()).collect();
        assert!(passed.len() < 200, "Tab does not come around: {passed:?}");
        let next = stop(window).unwrap_or_else(|| panic!("the focus is lost after {passed:?}"));
        if let Some(last) = stops.last()
            && drawn_at(window, last.place) == last.drawn
        {
            faults.push(format!("{} {:?} looks the same", last.kind, last.name));
        }
        if next.id == stops.first().map_or(next.id, |first| first.id) && !stops.is_empty() {
            break;
        }
        if next.name.trim().is_empty() {
            faults.push(format!("{} after {passed:?} has no name", next.kind));
        }
        let is_seen = next.place.width() > 3.0
            && next.place.height() > 3.0
            && context.content_rect().contains(next.place.center());
        if !is_seen {
            faults.push(format!("{} {:?} is out of sight", next.kind, next.name));
        }
        stops.push(next);
    }
    assert!(faults.is_empty(), "{faults:#?}");
    stops.into_iter().map(|stop| stop.name).collect()
}

#[test]
fn a_field_has_a_ring_when_a_key_gives_it_the_focus_and_none_when_a_click_does() {
    let (_folder, mut window) = small_window();
    from_menu(&mut window, "Jobs", "Make a page to print");
    wait(&mut window, "the job", is_quiet);
    let has_ring = |window: &Window| {
        let field = stop(window).expect("what has the focus");
        assert_eq!(field.name, "Title:");
        let colour = window.ctx.global_style().visuals.selection.stroke.color;
        // egui draws a thinner line in this colour around a field that is typed in.
        field.drawn.iter().any(|shape| match &shape.shape {
            egui::Shape::Rect(it) => {
                it.stroke.width > 1.5 && it.stroke.color == colour && it.rect == field.place
            }
            _ => false,
        })
    };
    window
        .get_by_role_and_label(egui::Role::TextInput, "Title:")
        .click();
    window.run_steps(6);
    assert!(!has_ring(&window));
    window.key_press(Key::Tab);
    window.run_steps(6);
    window.key_press_modifiers(egui::Modifiers::SHIFT, Key::Tab);
    window.run_steps(6);
    assert!(has_ring(&window));
}

/// A raster "map" with outlines "areas" over it.
fn small_window() -> (TempDir, Window) {
    let (folder, raster) = file(|path| test_files::write(path, "ZSTD"));
    let areas = folder.path().join("areas.geojson");
    write_fields(
        &areas,
        &[("north", 0.1, 0.1, 0.3), ("south", 0.5, 0.5, 0.3)],
    );
    let mut window = open(&[&raster, &areas]);
    window.set_size(vec2(683.0, 384.0));
    window.run_steps(8);
    (folder, window)
}

macro_rules! places {
    ($($name:ident: $reached:literal, $go:expr;)*) => {$(
        #[test]
        fn $name() {
            let (_folder, mut window) = small_window();
            let go: fn(&mut Window) = $go;
            go(&mut window);
            wait(&mut window, "the place", is_quiet);
            window.run_steps(8);
            let names = go_around(&mut window);
            assert!(names.iter().any(|name| name == $reached), "{names:?}");
        }
    )*};
}

places! {
    tab_goes_around_the_map: "Layer map", |_| ();
    tab_goes_around_the_page_settings: "Close", |window| from_menu(window, "File", "Settings");
    tab_goes_around_the_style_of_a_raster: "Close the panel Style", |window| open_panel(window, "map", "Style");
    tab_goes_around_the_style_of_outlines: "Close the panel Style", |window| open_panel(window, "areas", "Style");
    tab_goes_around_the_tools: "Tool:", |window| open_panel(window, "map", "Analyse");
    tab_goes_around_the_conversion_of_heights: "Convert to:", |window| {
        open_panel(window, "map", "Analyse");
        choose(window, "Tool:", "Convert heights");
    };
    tab_goes_around_the_export: "Close the panel Export", |window| open_panel(window, "map", "Export");
    tab_goes_around_the_export_as_tiles: "Tile size:", |window| {
        open_panel(window, "map", "Export");
        choose(window, "Make:", "A folder of tiles");
    };
    tab_goes_around_the_edits_of_a_raster: "Close the panel Edit", |window| open_panel(window, "map", "Edit");
    tab_goes_around_the_edits_of_outlines: "Close the panel Edit", |window| open_panel(window, "areas", "Edit");
    tab_goes_around_a_table_that_is_edited: "Feature 2", |window| {
        open_panel(window, "areas", "Table");
        wait(window, "the table", is_quiet);
        click(window, "Edit");
    };
    tab_goes_around_the_job_of_stockpiles: "Measure", |window| from_menu(window, "Jobs", "Measure stockpiles");
    tab_goes_around_the_job_of_a_page: "Title:", |window| from_menu(window, "Jobs", "Make a page to print");
    tab_goes_around_no_layouts: "Add", |window| click(window, "Layouts");
    tab_goes_around_a_layout: "Paper", |window| {
        click(window, "Layouts");
        click(window, "Add");
    };
    tab_goes_around_two_maps: "Split", |window| from_menu(window, "Split", "Beside");
    tab_goes_around_the_findings: "New file of findings", |window| from_menu(window, "View", "Findings");
    tab_goes_around_a_finding: "Starts a new page in the report", |window| {
        let folder = tempfile::tempdir().unwrap();
        super::findings::start(window, folder.path());
        super::findings::add_at(window, 20.0, 10.0);
    };
    tab_goes_around_the_report_of_findings: "Save the report", |window| {
        let folder = tempfile::tempdir().unwrap();
        super::findings::start(window, folder.path());
        super::findings::add_at(window, 20.0, 10.0);
        click(window, "Report");
    };
    tab_goes_around_a_photo_to_draw_on: "Words on the photo", |window| {
        let folder = tempfile::tempdir().unwrap();
        super::findings::start(window, folder.path());
        super::findings::add_at(window, 20.0, 10.0);
        let photo = folder.path().join("crack.jpg");
        test_files::write_photo(&photo, (640, 480), &[], None);
        super::finding_photos::give(window, false, &[&photo]);
        click(window, "Photo crack.jpg");
        wait(window, "the large photo", is_quiet);
        click(window, "Text");
    };
    tab_goes_around_the_bookmarks: "Close the panel Bookmarks", |window| from_menu(window, "View", "Bookmarks");
    tab_goes_around_the_map_tiles: "Close the panel Map tiles", |window| from_menu(window, "File", "Save map tiles");
    tab_goes_around_the_pack_to_share: "Close the panel Pack to share", |window| from_menu(window, "File", "Pack to share");
    tab_goes_around_the_decorations: "Close the panel Decorations", |window| from_menu(window, "View", "Decorations");
}

#[test]
fn tab_reaches_the_question_of_what_the_ground_of_a_mission_counts_from() {
    let (_folder, mut window) = super::scene3d::mission_in_3d("WGS84");
    let stops = go_around(&mut window);
    for name in ["Heights from:", "The ground counts from:"] {
        assert!(stops.iter().any(|it| it == name), "{name}: {stops:?}");
    }
}

#[test]
fn tab_reaches_everything_about_standing_water() {
    let (_folder, mut window) = super::standing::ponds_of_site();
    super::standing::type_rain(&mut window, "20");
    // One in the middle of the list, which has one before it and one after it.
    click(&mut window, "Pond 4");
    wait(&mut window, "the pond", is_quiet);
    let stops = go_around(&mut window);
    for name in [
        "Rain:",
        "Amount:",
        "Fill every low spot",
        "Hide less deep than",
        "Hide less area than",
        "Pond 1",
        "Not checked",
        "Confirmed",
        "Not there",
        "Depth measured",
        "On a path",
        "Note",
        "Previous",
        "Next",
        "Save the ponds as a layer",
        "Go on to the report",
        "Step 3: The report",
    ] {
        assert!(stops.iter().any(|it| it == name), "{name}: {stops:?}");
    }
    click(&mut window, "Go on to the report");
    window.run_steps(2);
    let stops = go_around(&mut window);
    for name in ["Step 2: Where water stands", "Save the report"] {
        assert!(stops.iter().any(|it| it == name), "{name}: {stops:?}");
    }
}

#[test]
fn tab_reaches_the_brushes_for_trees_and_buildings() {
    let (_folder, mut window) = super::standing::ponds_of_site();
    super::standing::take_brush(&mut window, "Correct trees and buildings");
    let stops = go_around(&mut window);
    for name in [
        "Water can leave here",
        "Correct trees and buildings",
        "Paint Building",
        "Paint Tree",
        "Paint Ground",
        "Width of the brush:",
    ] {
        assert!(stops.iter().any(|it| it == name), "{name}: {stops:?}");
    }
}

#[test]
fn tab_reaches_every_answer_to_whether_tiles_become_one_layer() {
    let (_folder, mut window) = super::tile_folders::question();
    let stops = go_around(&mut window);
    for name in ["One layer", "One layer each", "Cancel"] {
        assert!(stops.iter().any(|it| it == name), "{name}: {stops:?}");
    }
}

#[test]
fn tab_reaches_everything_about_the_clearance_of_routes() {
    let (_folder, _path, mut window) = super::clearing::mission("WGS84");
    choose(
        &mut window,
        "The ground counts from:",
        "Above the ellipsoid",
    );
    wait(&mut window, "the clearance", is_quiet);
    let stops = go_around(&mut window);
    for name in [
        "Routes:",
        "The ground counts from:",
        "Save as CSV",
        "Route 1",
    ] {
        assert!(stops.iter().any(|it| it == name), "{name}: {stops:?}");
    }
}
