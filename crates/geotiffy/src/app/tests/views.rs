use eframe::egui::{Event, Key, MouseWheelUnit, PointerButton, Pos2};

use super::*;
use crate::app::views::Split;

fn hills() -> (TempDir, Window) {
    let (folder, path) =
        file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)));
    (folder, open(&[&path]))
}

fn split(window: &mut Window, how: &str) {
    click(window, "Split");
    click(window, how);
    window.run_steps(4);
}

/// The places of the views, the first one first.
fn places(window: &mut Window) -> [Rect; 2] {
    let app = app(window);
    let second = app.second.as_ref().unwrap();
    match app.here.number == second.first {
        true => [app.here.canvas, second.other.canvas],
        false => [second.other.canvas, app.here.canvas],
    }
}

/// The views by their numbers.
fn view_of(window: &mut Window, number: usize) -> View {
    let app = app(window);
    let second = app.second.as_ref().unwrap();
    match app.here.number == number {
        true => app.here.view.unwrap(),
        false => second.other.view.unwrap(),
    }
}

/// Drags from a place of the window by `by`, in steps, with a button.
fn drag_from(window: &mut Window, from: Pos2, button: PointerButton, by: egui::Vec2) {
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    window.hover_at(from);
    window.step();
    window.event(press(from, true));
    window.step();
    for step in 1..=4 {
        window.hover_at(from + by * step as f32 / 4.0);
        window.step();
    }
    window.event(press(from + by, false));
    window.run_steps(2);
}

fn scroll_at(window: &mut Window, at: Pos2, points: f32) {
    window.hover_at(at);
    window.step();
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, points),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(10);
}

#[test]
fn a_split_shows_a_second_view_beside_or_below_as_a_copy_of_the_one_in_use_and_either_closes() {
    let (_folder, mut window) = hills();
    assert!(app(&mut window).second.is_none());
    let before = app(&mut window).here.view.unwrap();
    split(&mut window, "Beside");
    assert_eq!(window.get_all_by_label("Map").count(), 2);
    assert_eq!(window.get_all_by_label("Close this view").count(), 2);
    let [first, second] = places(&mut window);
    assert!(first.right() < second.left(), "{first:?} {second:?}");
    assert!(
        (first.width() - second.width()).abs() < 2.0,
        "{first:?} {second:?}"
    );
    assert_eq!(first.top(), second.top());
    // A copy of the view in use, which stays in use.
    assert_eq!(app(&mut window).here.number, 0);
    assert_eq!(view_of(&mut window, 1).centre, before.centre);
    assert_eq!(view_of(&mut window, 1).scale, before.scale);

    split(&mut window, "Below");
    assert_eq!(
        app(&mut window).second.as_ref().unwrap().split,
        Split::Below
    );
    let [first, second] = places(&mut window);
    assert!(first.bottom() < second.top(), "{first:?} {second:?}");
    assert_eq!(first.left(), second.left());

    // The line between them gives one more of the window.
    let line = window
        .get_by_label("Line between the views")
        .rect()
        .center();
    drag_from(&mut window, line, PointerButton::Primary, vec2(0.0, 100.0));
    let [first, second] = places(&mut window);
    assert!(
        first.height() > second.height() + 150.0,
        "{first:?} {second:?}"
    );

    // The bar of the first view closes it, and the second takes the window.
    window
        .get_all_by_label("Close this view")
        .next()
        .unwrap()
        .click();
    window.run_steps(4);
    let app = app(&mut window);
    assert!(app.second.is_none());
    assert_eq!(app.here.number, 1);
    window.run_steps(4);
    assert_eq!(window.get_all_by_label("Map").count(), 1);
    assert!(window.query_by_label("Close this view").is_none());
}

#[test]
fn a_press_in_a_view_makes_it_the_one_in_use_which_alone_takes_the_keys_and_the_toolbar() {
    let (_folder, mut window) = hills();
    split(&mut window, "Beside");
    let [_, second] = places(&mut window);
    click_at(&mut window, second.center());
    assert_eq!(app(&mut window).here.number, 1);
    let (first_before, second_before) = (view_of(&mut window, 0), view_of(&mut window, 1));
    window.key_press(Key::ArrowLeft);
    window.key_press(Key::Plus);
    window.run_steps(4);
    let (first, second) = (view_of(&mut window, 0), view_of(&mut window, 1));
    assert_eq!(first.centre, first_before.centre);
    assert_eq!(first.scale, first_before.scale);
    assert_ne!(second.centre, second_before.centre);
    assert!(
        second.scale < second_before.scale * 0.6,
        "{} {}",
        second.scale,
        second_before.scale
    );
    // A press on the toolbar, over the first view, leaves the second in use: "Zoom to all" is for it.
    click(&mut window, "Zoom to all");
    assert_eq!(app(&mut window).here.number, 1);
    assert_eq!(view_of(&mut window, 0).scale, first_before.scale);
    assert!(view_of(&mut window, 1).scale > second.scale * 1.5);
}

/// Presses and lets go in one place, after a pause that keeps it from being a double-click.
fn click_at(window: &mut Window, place: Pos2) {
    window.run_steps(30);
    window.hover_at(place);
    window.step();
    window.drag_at(place);
    window.step();
    window.drop_at(place);
    window.run_steps(4);
}

#[test]
fn views_that_follow_each_other_keep_the_same_middle_and_scale_whichever_leads() {
    let (_folder, mut window) = hills();
    split(&mut window, "Beside");
    // Apart, a drag moves one view.
    let [first, second] = places(&mut window);
    drag_from(
        &mut window,
        second.center(),
        PointerButton::Primary,
        vec2(60.0, 0.0),
    );
    assert_ne!(
        view_of(&mut window, 0).centre,
        view_of(&mut window, 1).centre
    );
    window
        .get_all_by_label("Follow the other view")
        .next()
        .unwrap()
        .click();
    window.run_steps(4);
    assert!(app(&mut window).second.as_ref().unwrap().follows);
    // The view in use leads.
    assert_eq!(
        view_of(&mut window, 0).centre,
        view_of(&mut window, 1).centre
    );
    drag_from(
        &mut window,
        first.center(),
        PointerButton::Primary,
        vec2(-40.0, 30.0),
    );
    assert_eq!(app(&mut window).here.number, 0);
    let (led, followed) = (view_of(&mut window, 0), view_of(&mut window, 1));
    assert_eq!(led.centre, followed.centre);
    let before = view_of(&mut window, 1).scale;
    scroll_at(&mut window, second.center(), 200.0);
    assert_eq!(app(&mut window).here.number, 1);
    let (followed, led) = (view_of(&mut window, 0), view_of(&mut window, 1));
    assert!(led.scale < before * 0.9, "{} {before}", led.scale);
    assert_eq!(followed.centre, led.centre);
    assert_eq!(followed.scale, led.scale);
    // Unfollowed, each goes its own way again.
    window
        .get_all_by_label("Follow the other view")
        .next()
        .unwrap()
        .click();
    window.run_steps(4);
    drag_from(
        &mut window,
        second.center(),
        PointerButton::Primary,
        vec2(50.0, 0.0),
    );
    assert_ne!(
        view_of(&mut window, 0).centre,
        view_of(&mut window, 1).centre
    );
}

#[test]
fn a_measurement_goes_on_in_its_view_while_the_other_moves() {
    let (_folder, mut window) = hills();
    split(&mut window, "Beside");
    let [first, second] = places(&mut window);
    from_menu(&mut window, "Measure on the map", "Measure length");
    click_at(&mut window, first.center());
    click_at(&mut window, first.center() + vec2(40.0, 0.0));
    let corners = |app: &App| (app.here.measuring.as_ref()).map_or(0, |it| it.places().len());
    assert_eq!(corners(app(&mut window)), 2);
    // The other view moves, and measures nothing.
    drag_from(
        &mut window,
        second.center(),
        PointerButton::Primary,
        vec2(50.0, 0.0),
    );
    assert_eq!(app(&mut window).here.number, 1);
    assert_eq!(corners(app(&mut window)), 0);
    let other = &app(&mut window).second.as_ref().unwrap().other;
    assert_eq!(
        other.measuring.as_ref().map(|it| it.places().len()),
        Some(2)
    );
    // Back in the first view, it goes on.
    click_at(&mut window, first.center() + vec2(40.0, 40.0));
    assert_eq!(app(&mut window).here.number, 0);
    assert_eq!(corners(app(&mut window)), 3);
}
