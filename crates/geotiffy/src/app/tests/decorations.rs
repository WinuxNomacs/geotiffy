//! The panel "Decorations", and the decorations of projects and saved pictures.

use geotiffy_core::{Decorations, Decorator, Mark, Sketch, Units};

use super::*;

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

/// Opens or closes the panel with the button of the toolbar, which has the name of the panel's title.
fn toggle_panel(window: &mut Window) {
    let is_button = |node: &egui_kittest::Node<'_>| {
        node.accesskit_node().role() == egui::accesskit::Role::Button
    };
    window
        .get_all_by_label("Decorations")
        .find(is_button)
        .unwrap()
        .click();
    window.run_steps(4);
}

fn decorations(window: &mut Window) -> Decorations {
    app(window).decorating.decorations.clone()
}

/// What the view in use shows, and what the engine places over it.
fn placed(window: &mut Window) -> (Option<Sketch>, Sketch) {
    window.run_steps(2);
    let app = app(window);
    let area = app.here.view.unwrap().area(app.here.canvas);
    let size = app.here.canvas.size();
    let room = (app.here.decorated.as_ref()).map_or([0.0, 0.0, size.x, size.y], |it| it.room);
    let mut decorator = Decorator::new(app.shown_crs());
    let made = decorator.sketch_in(&app.decorating.decorations, area, (size.x, size.y), room);
    let shown = app.here.decorated.as_ref().map(|it| it.sketch.clone());
    (shown, made)
}

/// The texts drawn in the last frame, each with its place.
fn drawn_texts(window: &mut Window) -> Vec<(String, Rect)> {
    let shapes = window.output().shapes.iter();
    let texts = shapes.filter_map(|clipped| match &clipped.shape {
        egui::Shape::Text(text) => {
            Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
        }
        _ => None,
    });
    texts.collect()
}

#[test]
fn decorations_chosen_in_the_panel_are_drawn_over_the_view_as_the_engine_places_them_each_text_on_its_box()
 {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    assert!(decorations(&mut window).is_empty());
    toggle_panel(&mut window);
    for item in ["Title", "North arrow", "Scale bar", "Grid", "Note"] {
        click(&mut window, item);
    }
    click(&mut window, "Text of the title");
    window.event(egui::Event::Text("Hills".into()));
    window.run_steps(2);
    let shown = decorations(&mut window);
    assert_eq!(shown.title.as_ref().unwrap().text, "Hills");
    assert!(shown.north_arrow.is_some() && shown.scale_bar.is_some() && shown.grid.is_some());

    let (drawn, made) = placed(&mut window);
    assert_eq!(drawn.as_ref(), Some(&made));
    let texts: Vec<&str> = (made.marks.iter())
        .filter_map(|mark| match mark {
            Mark::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"Hills") && texts.contains(&"N") && texts.contains(&"0"));
    // The texts of the grid and the scale bar, along with the panel's.
    let window_min = app(&mut window).here.canvas.min;
    window.step();
    let on_screen = drawn_texts(&mut window);
    let boxes: Vec<Rect> = (made.marks.iter())
        .filter_map(|mark| match mark {
            Mark::Fill { corners, colour } if colour[3] == 210 => Some(Rect::from_two_pos(
                window_min + vec2(corners[0].0, corners[0].1),
                window_min + vec2(corners[2].0, corners[2].1),
            )),
            _ => None,
        })
        .collect();
    for mark in &made.marks {
        let Mark::Text { text, from, .. } = mark else {
            continue;
        };
        let (_, rect) = (on_screen.iter())
            .find(|(drawn, rect)| {
                *drawn == *text && (rect.left() - (window_min.x + from.0)).abs() < 1.5
            })
            .unwrap_or_else(|| panic!("{text} is not drawn where it was placed"));
        // Clear of the toolbar of the map, which lies over the top of the view.
        if text == "Hills" || text == "N" {
            assert!(
                rect.top() > app(&mut window).toolbar.bottom(),
                "{text} at {rect:?} is under the toolbar"
            );
        }
        // The north arrow's letter stands on the arrow, every other text on a box of its own.
        if text != "N" {
            assert!(
                boxes.iter().any(|it| it.expand(0.5).contains_rect(*rect)),
                "{text} at {rect:?} leaves its box"
            );
        }
    }
}

#[test]
fn a_decoration_turned_off_and_on_again_keeps_its_settings_and_the_panel_says_what_could_not_be_drawn()
 {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    toggle_panel(&mut window);
    click(&mut window, "Scale bar");
    click(&mut window, "Units of the scale bar");
    click(&mut window, "Imperial");
    assert_eq!(
        decorations(&mut window).scale_bar.unwrap().units,
        Units::Imperial
    );
    click(&mut window, "Scale bar");
    assert!(decorations(&mut window).scale_bar.is_none());
    assert!(app(&mut window).here.decorated.is_none());
    click(&mut window, "Scale bar");
    assert_eq!(
        decorations(&mut window).scale_bar.unwrap().units,
        Units::Imperial
    );

    click(&mut window, "Grid");
    window.run_steps(2);
    let (drawn, _) = placed(&mut window);
    let (across, _) = drawn.unwrap().spacing.unwrap();
    click(&mut window, "Spacing:");
    assert_eq!(decorations(&mut window).grid.unwrap().spacing, Some(across));
    app(&mut window)
        .decorating
        .decorations
        .grid
        .as_mut()
        .unwrap()
        .spacing = Some(across / 1000.0);
    window.run_steps(4);
    window.get_by_label_contains("The grid is drawn every");
    // In degrees, from a code typed.
    click(&mut window, "System of the grid");
    click(&mut window, "Another system");
    click(&mut window, "EPSG code of the grid");
    window.event(egui::Event::Text("4326".into()));
    window.run_steps(4);
    let grid = decorations(&mut window).grid.unwrap();
    // The spacing typed was in metres.
    assert_eq!((grid.epsg, grid.spacing), (Some(4326), None));
    window.get_by_label("Degrees of the grid");
    let (drawn, _) = placed(&mut window);
    let texts = drawn
        .unwrap()
        .marks
        .into_iter()
        .filter_map(|mark| match mark {
            Mark::Text { text, .. } => Some(text),
            _ => None,
        });
    let texts: Vec<String> = texts.collect();
    assert!(texts.iter().any(|text| text.ends_with("°E")), "{texts:?}");
}

#[test]
fn the_project_keeps_its_decorations_which_are_a_change_and_a_saved_picture_shows_them() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let context = window.ctx.clone();
    let file = folder.path().join("hills.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);

    toggle_panel(&mut window);
    click(&mut window, "Scale bar");
    click(&mut window, "Grid");
    assert!(app(&mut window).project_has_changes());
    let spacing = placed(&mut window).0.unwrap().spacing.unwrap().0;
    app(&mut window)
        .decorating
        .decorations
        .grid
        .as_mut()
        .unwrap()
        .spacing = Some(spacing / 1000.0);
    window.run_steps(2);
    let mut order = app(&mut window).order(1.0).unwrap();
    let message = saving::save(&order, &folder.path().join("map.png"), true).unwrap();
    assert!(message.contains(" The grid is drawn every "), "{message}");
    // As the engine draws them over the map without them.
    let decorated = saving::draw(&order).unwrap().picture;
    let asked = std::mem::take(&mut order.decorations);
    let mut expected = saving::draw(&order).unwrap().picture;
    assert_ne!(decorated.rgba, expected.rgba);
    let size = (order.width as f32, order.height as f32);
    let sketch = asked.sketch(order.area, order.map.as_ref(), size);
    assert!(!sketch.marks.is_empty());
    sketch.print_over(&mut expected, 1.0);
    assert!(decorated.rgba == expected.rgba);

    let kept = decorations(&mut window);
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, true))));
    wait(&mut window, "the project", is_quiet);
    assert!(!app(&mut window).project_has_changes());
    assert_eq!(Project::load(&file).unwrap().arranged.decorations, kept);
    app(&mut window).leave(Leaving::New, &context);
    window.run_steps(2);
    assert!(decorations(&mut window).is_empty());
    app(&mut window).waiting.push_back(file.clone());
    wait(&mut window, "the project", is_quiet);
    assert_eq!(decorations(&mut window), kept);
    assert!(!app(&mut window).project_has_changes());
}
