use egui_kittest::kittest::By;

use super::*;

/// The name of what has the focus, or nothing.
fn focused(window: &Window) -> String {
    let nodes = window.query_all(By::new().predicate(|node| node.is_focused()));
    let name = nodes.last().and_then(|node| {
        let node = node.accesskit_node();
        node.label().or(node.value())
    });
    name.unwrap_or_default()
}

fn press(window: &mut Window, key: Key) {
    window.key_press(key);
    window.run_steps(5);
}

/// Goes on with Tab until this has the focus.
fn tab_to(window: &mut Window, name: &str) {
    let mut passed = Vec::new();
    while focused(window) != name {
        assert!(passed.len() < 150, "{name} is not among {passed:?}");
        passed.push(focused(window));
        press(window, Key::Tab);
    }
}

fn one_map() -> (TempDir, Window) {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let window = open(&[&path]);
    (folder, window)
}

#[test]
fn a_panel_opened_by_a_key_gets_the_focus_and_gives_it_back_when_it_is_closed() {
    let (_folder, mut window) = one_map();
    tab_to(&mut window, "Style of map");
    press(&mut window, Key::Enter);
    wait(&mut window, "the panel", is_quiet);
    assert_eq!(focused(&window), "The panel Style");
    // Tab goes on from there, into the panel.
    press(&mut window, Key::Tab);
    assert_eq!(focused(&window), "Close the panel Style");
    press(&mut window, Key::Enter);
    assert!(!app(&mut window).panels_open[STYLE]);
    assert_eq!(focused(&window), "Style of map");

    // A click leaves the keys to the map.
    press(&mut window, Key::Escape);
    open_panel(&mut window, "map", "Style");
    wait(&mut window, "the panel", is_quiet);
    assert!(app(&mut window).panels_open[STYLE]);
    assert_eq!(focused(&window), "");
}

#[test]
fn the_titles_of_panels_are_no_stop_of_tab() {
    let (_folder, mut window) = one_map();
    open_panel(&mut window, "map", "Style");
    wait(&mut window, "the panel", is_quiet);
    let mut names = Vec::new();
    for _ in 0..60 {
        press(&mut window, Key::Tab);
        names.push(focused(&window));
    }
    assert!(names.iter().any(|name| name == "Close the panel Style"));
    let titles = names.iter().filter(|name| name.starts_with("The panel"));
    assert_eq!(titles.count(), 0, "{names:?}");
}

#[test]
fn escape_gives_the_focus_back_to_the_button_of_a_menu_and_of_what_a_menu_opened() {
    let (_folder, mut window) = one_map();
    tab_to(&mut window, "File");
    press(&mut window, Key::Enter);
    press(&mut window, Key::Tab);
    assert_eq!(focused(&window), "Open");
    press(&mut window, Key::Escape);
    assert!(window.query_by_label("About Geotiffy").is_none());
    assert_eq!(focused(&window), "File");

    press(&mut window, Key::Enter);
    tab_to(&mut window, "Settings");
    press(&mut window, Key::Enter);
    assert!(app(&mut window).settings_page);
    // The page is above everything else, so Tab stays in it.
    press(&mut window, Key::Tab);
    assert_eq!(focused(&window), "Units:");
    press(&mut window, Key::Escape);
    assert!(!app(&mut window).settings_page);
    assert_eq!(focused(&window), "File");
}

#[test]
fn a_click_that_closes_a_menu_leaves_the_keys_to_the_map() {
    let (_folder, mut window) = one_map();
    tab_to(&mut window, "File");
    press(&mut window, Key::Enter);
    click_map(&mut window, 0.0, 0.0);
    window.run_steps(5);
    assert!(window.query_by_label("About Geotiffy").is_none());
    assert_eq!(focused(&window), "");
}

#[test]
fn what_tab_reaches_is_scrolled_to() {
    let (_folder, mut window) = one_map();
    open_panel(&mut window, "map", "Style");
    wait(&mut window, "the panel", is_quiet);
    window.set_size(vec2(683.0, 384.0));
    window.run_steps(5);
    assert!(window.get_by_label("First look").rect().bottom() > 384.0);
    let context = window.ctx.clone();
    for key in ["First look", "Close the panel Style"] {
        let mut passed = Vec::new();
        while focused(&window) != key {
            assert!(passed.len() < 100, "{key} is not among {passed:?}");
            press(&mut window, Key::Tab);
            let id = context.memory(|memory| memory.focused());
            let Some(place) = id.and_then(|id| context.read_response(id)) else {
                continue;
            };
            let name = focused(&window);
            // What is left of it after its area has cut it off.
            let (seen, whole) = (place.interact_rect, place.rect);
            assert!(
                seen.height() > whole.height().min(60.0) - 2.0 && seen.width() > 4.0,
                "{name}: {seen:?} of {whole:?}"
            );
            passed.push(name);
        }
    }
}

#[test]
fn ctrl_and_plus_make_the_text_larger_and_leave_the_map_as_it_is() {
    let (_folder, mut window) = one_map();
    let scale = |window: &mut Window| app(window).here.view.unwrap().scale;
    let before = scale(&mut window);
    window.key_press_modifiers(Modifiers::COMMAND, Key::Plus);
    window.step();
    assert!(window.ctx.zoom_factor() > 1.0);
    let after = scale(&mut window);
    assert!((after / before - 1.0).abs() < 0.2, "{before} {after}");
    window.key_press_modifiers(Modifiers::COMMAND, Key::Minus);
    window.run_steps(3);
    assert!((window.ctx.zoom_factor() - 1.0).abs() < 1e-3);

    // Alone it is for the map.
    let before = scale(&mut window);
    window.key_press(Key::Plus);
    window.run_steps(3);
    let by = scale(&mut window) / before;
    assert!((by - 2.0).abs() < 1e-6 || (by - 0.5).abs() < 1e-6, "{by}");
}

#[test]
fn ctrl_and_s_save_the_project_unless_a_page_waits_for_an_answer() {
    let (folder, mut window) = one_map();
    let project = folder.path().join("site.geotiffy");
    let (context, chosen) = (window.ctx.clone(), project.clone());
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    click(&mut window, "Show map");
    assert!(app(&mut window).project_has_changes());

    app(&mut window).settings_page = true;
    window.run_steps(3);
    window.key_press_modifiers(Modifiers::COMMAND, Key::S);
    wait(&mut window, "nothing", is_quiet);
    assert!(app(&mut window).project_has_changes());
    press(&mut window, Key::Escape);

    window.key_press_modifiers(Modifiers::COMMAND, Key::S);
    wait(&mut window, "the project", |app| !app.project_has_changes());
}

#[test]
fn a_panel_that_opens_among_those_folded_on_the_left_is_seen() {
    let (_folder, mut window) = one_map();
    app(&mut window).panels[EXPORT].place = Place::Left;
    open_panel(&mut window, "map", "Style");
    window.set_size(vec2(800.0, 600.0));
    wait(&mut window, "the panel", is_quiet);
    window.run_steps(4);
    assert!(window.query_by_label("Show map").is_none());
    app(&mut window).panels[EXPORT].is_open = true;
    window.run_steps(4);
    assert!(window.query_by_label("Close the panel Export").is_some());
}

#[test]
fn tab_goes_through_a_long_list_of_points_to_what_is_after_it() {
    let (folder, path) = file(|path| {
        test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
    });
    let points = folder.path().join("survey.geojson");
    let names: Vec<String> = (1..=30).map(|number| format!("P{number}")).collect();
    let survey: Vec<_> = (names.iter().enumerate())
        .map(|(index, name)| {
            let x = 500_105.0 + 10.0 * index as f64;
            (&name[..], x, 4_982_795.0, 100.0)
        })
        .collect();
    super::analysing::write_surveyed(&points, &survey);
    let mut window = open(&[&path, &points]);
    super::analysing::use_tool(&mut window, "map", "Check against points");
    wait(&mut window, "the check", is_quiet);
    window.set_size(vec2(1000.0, 500.0));
    tab_to(&mut window, "Close the panel Analyse");
    let mut passed = Vec::new();
    while focused(&window) != "File" {
        press(&mut window, Key::Tab);
        assert_ne!(focused(&window), "", "after {passed:?}");
        passed.push(focused(&window));
    }
    let count = passed.iter().filter(|name| names.contains(name)).count();
    assert_eq!(count, 30, "{passed:?}");
}
