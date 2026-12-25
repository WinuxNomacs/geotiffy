//! Map themes in the panel "Layers".

use super::groups::{new_group, open_three, rows};
use super::*;
use geotiffy_core::ContourLines;

fn open_themes(window: &mut Window) {
    click(window, "More for the panel Layers");
    click(window, "Themes");
}

/// Keeps the map as it looks now as a new theme, and types its name, which can be typed at once.
fn new_theme(window: &mut Window, name: &str) {
    click(window, "New theme");
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.event(egui::Event::Text(name.into()));
    window.step();
    window.key_press(Key::Enter);
    window.run_steps(2);
}

fn themes(window: &mut Window) -> Vec<String> {
    let themes = app(window).map.themes().iter();
    themes.map(|theme| theme.name.clone()).collect()
}

fn in_use(window: &mut Window) -> Option<String> {
    app(window).map.theme_in_use().map(str::to_owned)
}

fn layer<'a>(window: &'a mut Window, name: &str) -> &'a mut geotiffy_core::Layer {
    let map = &mut app(window).map;
    let id = (map.layers().iter())
        .find(|layer| layer.name == name)
        .unwrap()
        .id();
    map.layer_mut(id).unwrap()
}

fn has_contours(window: &mut Window, name: &str) -> bool {
    let id = layer(window, name).id();
    app(window).style(id).unwrap().contours.is_some()
}

#[test]
fn a_theme_brings_back_what_was_shown_with_opacities_and_styles_and_hides_a_layer_opened_after_it()
{
    let (folder, mut window) = open_three();
    open_themes(&mut window);
    window.get_by_label_contains("None yet.");
    new_theme(&mut window, "All");
    assert_eq!(themes(&mut window), ["All"]);
    assert_eq!(in_use(&mut window).as_deref(), Some("All"));
    // Another look: high hidden, and low half see-through with contour lines.
    click(&mut window, "Show high");
    let low = layer(&mut window, "low").id();
    let mut lined = app(&mut window).style(low).unwrap().clone();
    lined.contours = Some(ContourLines::new());
    app(&mut window).change_style(low, lined);
    layer(&mut window, "low").opacity = 0.5;
    wait(&mut window, "the contours", is_quiet);
    assert_eq!(in_use(&mut window), None);
    new_theme(&mut window, "Lines");
    let later = folder.path().join("later.tif");
    test_files::write(&later, "ZSTD");
    app(&mut window).waiting.push_back(later);
    wait(&mut window, "the later layer", is_quiet);
    assert_eq!(
        in_use(&mut window),
        None,
        "a layer that no theme knows is shown"
    );

    click(&mut window, "Theme All");
    wait(&mut window, "the style", is_quiet);
    assert!(layer(&mut window, "high").is_visible);
    assert_eq!(layer(&mut window, "low").opacity, 1.0);
    assert!(!has_contours(&mut window, "low"));
    assert!(!layer(&mut window, "later").is_visible);
    assert_eq!(in_use(&mut window).as_deref(), Some("All"));
    click(&mut window, "Theme Lines");
    wait(&mut window, "the style", is_quiet);
    assert!(!layer(&mut window, "high").is_visible);
    assert_eq!(layer(&mut window, "low").opacity, 0.5);
    assert!(has_contours(&mut window, "low"));
    assert_eq!(in_use(&mut window).as_deref(), Some("Lines"));

    // Updated, renamed and deleted.
    click(&mut window, "Show later");
    assert_eq!(in_use(&mut window), None);
    click(&mut window, "More for the theme Lines");
    click(&mut window, "Update");
    assert_eq!(in_use(&mut window).as_deref(), Some("Lines"));
    click(&mut window, "More for the theme Lines");
    click(&mut window, "Rename");
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.event(egui::Event::Text("Contours".into()));
    window.step();
    window.key_press(Key::Enter);
    window.run_steps(2);
    click(&mut window, "More for the theme All");
    click(&mut window, "Delete");
    assert_eq!(themes(&mut window), ["Contours"]);
    click(&mut window, "Done");
    assert!(window.query_by_label("New theme").is_none());
}

#[test]
fn themes_and_groups_are_kept_in_the_project_and_come_back_with_it() {
    let (folder, mut window) = open_three();
    new_group(&mut window, "Hills");
    click(&mut window, "More for high");
    click(&mut window, "Move up");
    open_themes(&mut window);
    new_theme(&mut window, "Shown");
    click(&mut window, "Show Hills");
    new_theme(&mut window, "Hidden");
    let context = window.ctx.clone();
    let file = folder.path().join("hills.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    assert!(!app(&mut window).project_has_changes());
    let saved = Project::load(&file).unwrap();
    assert_eq!(saved.arranged.themes.len(), 2);

    app(&mut window).leave(Leaving::New, &context);
    window.run_steps(2);
    assert!(themes(&mut window).is_empty());
    app(&mut window).waiting.push_back(file.clone());
    wait(&mut window, "the project", is_quiet);
    assert_eq!(rows(&mut window), "[Hills] .high middle low");
    assert_eq!(themes(&mut window), ["Shown", "Hidden"]);
    assert_eq!(in_use(&mut window).as_deref(), Some("Hidden"));
    assert!(!app(&mut window).project_has_changes());
    click(&mut window, "Theme Shown");
    wait(&mut window, "the theme", is_quiet);
    let hills = app(&mut window).map.groups().next().unwrap().is_visible();
    assert!(hills);
    assert!(app(&mut window).project_has_changes());
    // A new theme is a change too.
    click(&mut window, "Theme Hidden");
    assert!(!app(&mut window).project_has_changes());
    new_theme(&mut window, "Third");
    assert!(app(&mut window).project_has_changes());
}
