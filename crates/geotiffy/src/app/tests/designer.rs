//! The page "Layouts", which makes pages to print in the place of the map.

use super::*;
use geotiffy_core::{ItemContent, MapPlace, Page, Paper};

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

fn button(window: &mut Window, label: &str) {
    window
        .get_by_role_and_label(egui::Role::Button, label)
        .click();
    window.run_steps(4);
}

#[test]
fn in_a_narrow_window_with_a_panel_on_each_side_the_bar_of_layouts_goes_on_in_another_row() {
    let (_folder, mut window) = designing();
    // "Layouts" needs more room than the map, so the layers are folded beside it already.
    click(&mut window, "Open the panels on the left");
    open_panel(&mut window, "map", "Edit");
    click(&mut window, "Fold the panels on the left");
    window.set_size(vec2(800.0, 700.0));
    window.run_steps(4);
    wait(&mut window, "the panel", is_quiet);
    // "Layers" and "Results" are folded beside it.
    let strip = window.get_by_label("Open the panels on the left").rect();
    let canvas = strip.right();
    let right = window.get_by_label("Keep the old file").rect().left();
    let buttons = ["Back to the map", "Map", "Fit", "Export"];
    let places = buttons.map(|button| {
        let place = window.get_by_role_and_label(egui::Role::Button, button);
        (button, place.rect())
    });
    for (button, place) in &places {
        assert!(
            canvas <= place.left() && place.right() <= right,
            "{button}: {place}"
        );
    }
    let tops = places.map(|(_, place)| place.top());
    assert!(tops[3] > tops[0] + 20.0, "{tops:?}");
    // What is below makes room for it.
    let page = window.get_by_label("The page").rect();
    let lowest = places.iter().map(|(_, place)| place.bottom());
    assert!(lowest.fold(0.0, f32::max) <= page.top(), "{page}");
}

/// The hills, and the page "Layouts" with a new layout on it, its items printed.
fn designing() -> (TempDir, Window) {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    button(&mut window, "Layouts");
    button(&mut window, "Add");
    wait(&mut window, "the previews", is_quiet);
    (folder, window)
}

#[test]
fn the_hint_on_items_names_the_keys_of_the_system() {
    let (_folder, mut window) = designing();
    // The window has the symbol of the key, from a font of the system, which tests leave out.
    for (system, keys) in [
        (egui::os::OperatingSystem::Windows, "Ctrl+D copies it"),
        (egui::os::OperatingSystem::Mac, "Cmd+D copies it"),
    ] {
        window.ctx.set_os(system);
        window.run_steps(2);
        window.get_by_label_contains(keys);
    }
}

fn layout(window: &mut Window) -> geotiffy_core::PrintLayout {
    let app = app(window);
    app.layouts[app.designer.chosen].clone()
}

fn rectangle(item: &geotiffy_core::PageItem) -> [f64; 4] {
    [item.x, item.y, item.width, item.height]
}

fn is_near(one: [f64; 4], other: [f64; 4], within: f64) -> bool {
    one.iter()
        .zip(other)
        .all(|(one, other)| (one - other).abs() <= within)
}

/// Where a place of the page is in the window, in millimetres from its top left.
fn on_page(window: &mut Window, at: (f64, f64)) -> egui::Pos2 {
    app(window).designer.page.on_screen(at)
}

/// Drags on the page with the left button, in steps, with these keys held.
fn drag_on_page(window: &mut Window, from: (f64, f64), to: (f64, f64), modifiers: Modifiers) {
    let (from, to) = (on_page(window, from), on_page(window, to));
    window.event(egui::Event::ModifiersChanged(modifiers));
    window.hover_at(from);
    window.step();
    let press = |window: &mut Window, place, pressed| {
        window.event(egui::Event::PointerButton {
            pos: place,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        });
        window.step();
    };
    press(window, from, true);
    for step in 1..=10 {
        window.hover_at(from + (to - from) * step as f32 / 10.0);
        window.step();
    }
    press(window, to, false);
    window.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    window.run_steps(2);
}

fn click_on_page(window: &mut Window, at: (f64, f64)) {
    let at = on_page(window, at);
    window.hover_at(at);
    window.step();
    window.drag_at(at);
    window.step();
    window.drop_at(at);
    window.run_steps(30);
}

#[test]
fn the_page_layouts_takes_the_place_of_the_map_and_a_new_layout_has_a_map_of_view_one() {
    let (_folder, mut window) = designing();
    assert!(app(&mut window).designer.is_open);
    assert!(
        !is_enabled(&window, "Measure on the map"),
        "the map's tools wait"
    );
    let layout = layout(&mut window);
    assert_eq!(layout.name, "Layout");
    assert_eq!(
        layout.page,
        Page {
            paper: Paper::A4,
            landscape: true,
            margin: 10.0
        }
    );
    assert_eq!(layout.items.len(), 1);
    assert_eq!(rectangle(&layout.items[0]), [10.0, 10.0, 277.0, 190.0]);
    let ItemContent::Map(map) = &layout.items[0].content else {
        panic!()
    };
    assert_eq!(
        (map.name.as_str(), &map.place),
        ("Map 1", &MapPlace::View(1))
    );
    // The engine printed it, and the page shows that.
    let preview = app(&mut window).designer.previews.last_of(0).unwrap();
    assert!(preview.texture.is_some() && preview.problem.is_none());
    // Another is named apart.
    button(&mut window, "Add");
    let names: Vec<String> = app(&mut window)
        .layouts
        .iter()
        .map(|it| it.name.clone())
        .collect();
    assert_eq!(names, ["Layout", "Layout 2"]);
    // Escape goes back to the map, and so does "Back to the map".
    window.key_press(Key::Escape);
    window.run_steps(2);
    assert!(!app(&mut window).designer.is_open);
    assert!(is_enabled(&window, "Measure on the map"));
    button(&mut window, "Layouts");
    assert!(app(&mut window).designer.is_open);
    button(&mut window, "Back to the map");
    assert!(!app(&mut window).designer.is_open);
}

#[test]
fn items_are_added_by_a_drag_or_a_click_and_snap_to_margins_and_items_unless_alt_is_held() {
    let (_folder, mut window) = designing();
    // A legend drawn as a rectangle, of the only map.
    button(&mut window, "Legend");
    drag_on_page(&mut window, (200.0, 140.0), (240.0, 175.0), Modifiers::NONE);
    let layout_now = layout(&mut window);
    assert_eq!(layout_now.items.len(), 2);
    let legend = &layout_now.items[1];
    assert!(
        is_near(rectangle(legend), [200.0, 140.0, 40.0, 35.0], 0.5),
        "{:?}",
        rectangle(legend)
    );
    assert!(matches!(&legend.content, ItemContent::Legend(legend) if legend.map == "Map 1"));
    assert_eq!(app(&mut window).designer.item, Some(1));
    assert!(app(&mut window).designer.adding.is_none());
    // A text by a click, at its own size.
    button(&mut window, "Text");
    click_on_page(&mut window, (40.0, 30.0));
    let text = &layout(&mut window).items[2];
    assert!(
        is_near(rectangle(text), [40.0, 30.0, 80.0, 12.0], 0.5),
        "{:?}",
        rectangle(text)
    );
    // Moved near the left margin, its left edge snaps to it.
    let reach = 6.0 / f64::from(app(&mut window).designer.page.scale());
    let near = 10.0 + reach / 2.0;
    // Grabbed a quarter along, away from the handles of its corners and edges.
    drag_on_page(
        &mut window,
        (60.0, 36.0),
        (60.0 - (40.0 - near), 36.0),
        Modifiers::NONE,
    );
    let text = &layout(&mut window).items[2];
    assert_eq!(text.x, 10.0, "snapped to the margin");
    assert_eq!(text.width, 80.0, "moved, not stretched");
    // With Alt held it goes where it is put, even next to the margin.
    drag_on_page(
        &mut window,
        (30.0, 36.0),
        (30.0 + reach / 4.0, 56.0),
        Modifiers::ALT,
    );
    let text = &layout(&mut window).items[2];
    assert!(
        is_near(rectangle(text), [10.0 + reach / 4.0, 50.0, 80.0, 12.0], 0.3),
        "{:?}",
        rectangle(text)
    );
    // The bottom right handle of the legend, near the right margin, snaps its right edge to it.
    let legend = layout(&mut window).items[1].clone();
    let corner = (legend.x + legend.width, legend.y + legend.height);
    app(&mut window).designer.item = Some(1);
    window.run_steps(2);
    drag_on_page(
        &mut window,
        corner,
        (287.0 - reach / 2.0, corner.1 + 5.0),
        Modifiers::NONE,
    );
    let legend = &layout(&mut window).items[1];
    assert_eq!(legend.x + legend.width, 287.0, "snapped to the margin");
    assert!((legend.y + legend.height - (corner.1 + 5.0)).abs() < 0.5);
    assert!((legend.x - 200.0).abs() < 0.5, "its left edge stays");
}

#[test]
fn keys_move_copy_and_delete_the_item_chosen_and_undo_takes_back_a_drag_as_one_step() {
    let (_folder, mut window) = designing();
    button(&mut window, "Text");
    click_on_page(&mut window, (40.0, 30.0));
    let start = rectangle(&layout(&mut window).items[1]);
    window.key_press(Key::ArrowRight);
    window.run_steps(2);
    window.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    window.run_steps(2);
    let moved = rectangle(&layout(&mut window).items[1]);
    assert!(
        is_near(
            moved,
            [start[0] + 1.0, start[1] + 10.0, start[2], start[3]],
            1e-9
        ),
        "{moved:?}"
    );
    window.key_press_modifiers(Modifiers::COMMAND, Key::D);
    window.run_steps(2);
    assert_eq!(layout(&mut window).items.len(), 3);
    assert_eq!(app(&mut window).designer.item, Some(2));
    window.key_press(Key::Delete);
    window.run_steps(2);
    assert_eq!(layout(&mut window).items.len(), 2);
    // A drag over many frames is one step.
    drag_on_page(&mut window, (61.0, 46.0), (131.0, 101.0), Modifiers::ALT);
    let dragged = rectangle(&layout(&mut window).items[1]);
    assert!(
        is_near(
            dragged,
            [moved[0] + 70.0, moved[1] + 55.0, moved[2], moved[3]],
            0.5
        ),
        "{dragged:?}"
    );
    window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    window.run_steps(2);
    assert_eq!(rectangle(&layout(&mut window).items[1]), moved);
    window.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    window.run_steps(2);
    assert_eq!(rectangle(&layout(&mut window).items[1]), dragged);
    // Back past the copy that was deleted, and past the keys, each a step.
    for _ in 0..5 {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.run_steps(2);
    }
    assert_eq!(layout(&mut window).items.len(), 2);
    assert_eq!(rectangle(&layout(&mut window).items[1]), start);
    // Escape lets go of the item, then goes back to the map.
    window.key_press(Key::Escape);
    window.run_steps(2);
    assert_eq!(app(&mut window).designer.item, None);
    assert!(app(&mut window).designer.is_open);
}

#[test]
fn deleting_a_map_takes_its_legend_along_and_an_item_that_cannot_be_drawn_says_why() {
    let (_folder, mut window) = designing();
    button(&mut window, "Legend");
    click_on_page(&mut window, (200.0, 140.0));
    button(&mut window, "Scale bar");
    click_on_page(&mut window, (20.0, 180.0));
    button(&mut window, "Text");
    click_on_page(&mut window, (20.0, 20.0));
    assert_eq!(layout(&mut window).items.len(), 4);
    // A bookmark that is not there.
    let place = {
        let app = app(&mut window);
        let layout = &mut app.layouts[app.designer.chosen];
        let ItemContent::Map(map) = &mut layout.items[0].content else {
            panic!()
        };
        map.place = MapPlace::Bookmark("Gone".into());
        0
    };
    wait(&mut window, "the previews", is_quiet);
    let problem = (app(&mut window).designer.previews.last_of(place))
        .and_then(|preview| preview.problem.clone())
        .unwrap_or_default();
    assert!(problem.contains("Gone"), "{problem}");
    // Its reason shows beside the page too, once it is chosen.
    app(&mut window).designer.item = Some(0);
    window.run_steps(3);
    window.get_by_label_contains("Gone");
    button(&mut window, "Delete item");
    let kinds: Vec<&str> = layout(&mut window)
        .items
        .iter()
        .map(|item| item.content.kind())
        .collect();
    assert_eq!(kinds, ["text"]);
}

#[test]
fn the_settings_change_the_item_chosen_and_move_the_map_moves_what_it_shows() {
    let (_folder, mut window) = designing();
    app(&mut window).designer.item = Some(0);
    window.run_steps(3);
    // "Move the map": a drag inside it moves what it shows, by as much of the earth as the drag is of the item.
    window.get_by_label("Move the map").click();
    window.run_steps(3);
    let before = app(&mut window).designer.previews.area_of(0).unwrap();
    drag_on_page(&mut window, (100.0, 100.0), (127.7, 100.0), Modifiers::NONE);
    let layout_now = layout(&mut window);
    let item = &layout_now.items[0];
    assert!(
        is_near(rectangle(item), [10.0, 10.0, 277.0, 190.0], 1e-9),
        "the item stays"
    );
    let ItemContent::Map(map) = &item.content else {
        panic!()
    };
    let MapPlace::Area {
        west,
        east,
        south,
        north,
    } = map.place
    else {
        panic!("{:?}", map.place)
    };
    // 27.7 mm of 277 is a tenth of its width, to the west.
    let shift = before.width() / 10.0;
    assert!(
        (west - (before.west - shift)).abs() < before.width() * 0.003,
        "{west} {before:?}"
    );
    assert!((east - (before.east - shift)).abs() < before.width() * 0.003);
    assert!((south - before.south).abs() < before.height() * 0.003);
    assert!((north - before.north).abs() < before.height() * 0.003);
    // A scale typed.
    window.get_by_label("At a scale of 1:").click();
    window.run_steps(3);
    let ItemContent::Map(map) = &layout(&mut window).items[0].content else {
        panic!()
    };
    assert_eq!(map.scale, Some(25_000.0));
    // A legend leaves out the layer that is unticked.
    button(&mut window, "Legend");
    click_on_page(&mut window, (200.0, 140.0));
    window.get_by_label("map in the legend").click();
    window.run_steps(3);
    let id = app(&mut window).map.layers()[0].id();
    let ItemContent::Legend(legend) = &layout(&mut window).items[1].content else {
        panic!()
    };
    assert_eq!(legend.left_out, [id]);
    // A text's fields are put in by their buttons.
    button(&mut window, "Text");
    click_on_page(&mut window, (20.0, 20.0));
    button(&mut window, "{scale}");
    let ItemContent::Text(text) = &layout(&mut window).items[2].content else {
        panic!()
    };
    assert_eq!(text.text, "Text{scale}");
}

#[test]
fn a_layout_made_on_the_page_is_exported_as_print_prints_it_and_kept_with_the_project() {
    let (folder, mut window) = designing();
    button(&mut window, "Text");
    click_on_page(&mut window, (20.0, 180.0));
    let context = window.ctx.clone();
    let file = folder.path().join("site.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    assert!(!app(&mut window).project_has_changes());
    let made = layout(&mut window);
    let picture = folder.path().join("page.png");
    let chosen = picture.clone();
    app(&mut window).export_layout_as(&context, (72, None), (None, false), move || {
        Ok(Some(chosen))
    });
    wait(&mut window, "the page", is_quiet);
    let message = app(&mut window).messages.pop().unwrap_or_default();
    assert!(message.starts_with("Saved "), "{message}");
    // The project keeps it, and prints the same page.
    let project = Project::load(&file).unwrap();
    assert_eq!(project.arranged.layouts.len(), 1);
    let kept = &project.arranged.layouts[0];
    assert_eq!(kept.items.len(), made.items.len());
    let web = geotiffy_core::Web::new(None);
    let printing = geotiffy_core::Printing {
        dots_per_inch: 72,
        date: crate::print::local_date(),
        project: "site".into(),
        web: &web,
        own: &[],
        in_3d: None,
        jpeg: None,
        page: None,
    };
    let printed = project
        .print_layout(
            kept,
            &printing,
            &mut |_| std::ops::ControlFlow::Continue(()),
        )
        .unwrap();
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(&picture).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let page = &printed.drawing.picture;
    assert_eq!(
        (info.width as usize, info.height as usize),
        (page.width, page.height)
    );
    assert_eq!(pixels, page.rgba);
    // A name ending in .pdf makes a PDF, the same as print makes, with JPEG pictures when they are asked for.
    let pdf = folder.path().join("page.pdf");
    let chosen = pdf.clone();
    app(&mut window).export_layout_as(&context, (72, Some(60)), (None, false), move || {
        Ok(Some(chosen))
    });
    wait(&mut window, "the PDF", is_quiet);
    let message = app(&mut window).messages.pop().unwrap_or_default();
    assert!(
        message.starts_with("Saved ") && message.contains("page.pdf"),
        "{message}"
    );
    let printing = geotiffy_core::Printing {
        jpeg: Some(60),
        ..printing
    };
    let printed = folder.path().join("printed.pdf");
    project
        .print_layout_pdf(kept, &printed, &[], false, &printing, &mut |_| {
            std::ops::ControlFlow::Continue(())
        })
        .unwrap();
    let exported = fs::read(&pdf).unwrap();
    assert!(exported.windows(9).any(|it| it == b"DCTDecode"));
    assert!(exported == fs::read(&printed).unwrap());
    // A change to the page is a change of the project.
    window.key_press(Key::ArrowRight);
    window.run_steps(2);
    assert!(app(&mut window).project_has_changes());
}

/// The texture of the first item of the layout, as it was printed last.
fn printed(window: &mut Window) -> egui::TextureId {
    let preview = app(window).designer.previews.last_of(0).unwrap();
    preview.texture.as_ref().unwrap().id()
}

#[test]
fn layouts_name_the_layers_whose_edits_they_lack_and_print_them_once_they_are_saved() {
    const LACKS: &str =
        "Pages show the files as they are saved. Not in them yet: the edits of map.";
    let (_folder, path) = hills();
    let mut window = editing::open_to_edit(&path);
    // Room for the whole bar beside the panels.
    window.set_size(vec2(1600.0, 900.0));
    window.run_steps(4);
    button(&mut window, "Layouts");
    button(&mut window, "Add");
    wait(&mut window, "the previews", is_quiet);
    assert!(window.query_by_label(LACKS).is_none());
    let before = printed(&mut window);
    button(&mut window, "Back to the map");
    editing::change_pixel(&mut window, "1000");
    button(&mut window, "Layouts");
    wait(&mut window, "the previews", is_quiet);
    window.get_by_label(LACKS);
    let edited = printed(&mut window);
    // The dialog says so too.
    button(&mut window, "Export");
    assert_eq!(window.query_all_by_label(LACKS).count(), 2);
    button(&mut window, "Cancel");
    button(&mut window, "Back to the map");
    editing::press(&mut window, "Save");
    button(&mut window, "Layouts");
    wait(&mut window, "the previews", is_quiet);
    assert!(window.query_by_label(LACKS).is_none());
    let saved = printed(&mut window);
    assert!(
        saved != before && saved != edited,
        "the page shows the old file"
    );
}

#[test]
fn layouts_name_vector_layers_with_edits_and_print_them_once_they_are_saved() {
    const LACKS: &str =
        "Pages show the files as they are saved. Not in them yet: the edits of fields.";
    let (_folder, _path, mut window) = table::open_fields();
    // Room for the whole bar beside the panels.
    window.set_size(vec2(1600.0, 900.0));
    window.run_steps(4);
    button(&mut window, "Layouts");
    button(&mut window, "Add");
    wait(&mut window, "the previews", is_quiet);
    let before = printed(&mut window);
    button(&mut window, "Back to the map");
    click(&mut window, "Edit");
    write_in(&mut window, "Column to calculate", "field");
    write_in(&mut window, "Expression to calculate", "upper(field)");
    click(&mut window, "Calculate");
    wait(&mut window, "the calculated column", is_quiet);
    button(&mut window, "Layouts");
    wait(&mut window, "the previews", is_quiet);
    window.get_by_label(LACKS);
    let edited = printed(&mut window);
    button(&mut window, "Back to the map");
    click(&mut window, "Save");
    wait(&mut window, "the saved file", is_quiet);
    button(&mut window, "Layouts");
    wait(&mut window, "the previews", is_quiet);
    assert!(window.query_by_label(LACKS).is_none());
    let saved = printed(&mut window);
    assert!(
        saved != before && saved != edited,
        "the page shows the old file"
    );
}

/// How many pages a PDF of maps has: each has the viewports of its maps.
fn pages_in(pdf: &Path) -> usize {
    let bytes = fs::read(pdf).unwrap();
    bytes.windows(4).filter(|it| it == b"/VP[").count()
}

#[test]
fn an_atlas_turns_its_pages_on_the_page_and_exports_them_into_one_pdf_or_a_file_of_each() {
    let (folder, path) = hills();
    let fields = folder.path().join("fields.geojson");
    write_fields(
        &fields,
        &[("Upper", 10.0, 10.0, 20.0), ("Lower", 60.0, 60.0, 20.0)],
    );
    let mut window = open(&[&path, &fields]);
    button(&mut window, "Layouts");
    button(&mut window, "Add");
    wait(&mut window, "the previews", is_quiet);
    // The settings of the page have the atlas, of the only layer of features.
    click(&mut window, "One page for each feature of:");
    wait(&mut window, "the pages", is_quiet);
    let atlas = layout(&mut window).atlas.expect("an atlas");
    let id = (app(&mut window).map.layers().iter())
        .find(|layer| layer.name.contains("fields"))
        .map(|layer| layer.id());
    assert_eq!(Some(atlas.layer), id);
    // Two squares and a point.
    window.get_by_label("3 pages.");
    window.get_by_label_contains("No map follows");
    window.get_by_label("Page 1 of 3");
    // The map follows the feature of each page.
    app(&mut window).designer.item = Some(0);
    window.run_steps(3);
    click(&mut window, "Follows the feature");
    wait(&mut window, "the previews", is_quiet);
    let ItemContent::Map(map) = &layout(&mut window).items[0].content else {
        panic!()
    };
    assert_eq!(map.follows, Some(geotiffy_core::USUAL_MARGIN));
    let first = app(&mut window).designer.previews.area_of(0).unwrap();
    assert!(!is_enabled(&window, "Previous"));
    button(&mut window, "Next");
    wait(&mut window, "the previews", is_quiet);
    window.get_by_label("Page 2 of 3");
    let second = app(&mut window).designer.previews.area_of(0).unwrap();
    // The lower square is 50 pixels of 10 m to the east of the upper one.
    let moved = (second.west + second.east - first.west - first.east) / 2.0;
    assert!((moved - 500.0).abs() < 1.0, "{first:?} {second:?}");
    // A text gives what a column of the page's feature holds.
    button(&mut window, "Text");
    click_on_page(&mut window, (20.0, 180.0));
    button(&mut window, "{feature.field}");
    let ItemContent::Text(text) = &layout(&mut window).items[1].content else {
        panic!()
    };
    assert_eq!(text.text, "Text{feature.field}");
    // A second map marks where the first lies.
    button(&mut window, "Map");
    drag_on_page(&mut window, (200.0, 130.0), (280.0, 190.0), Modifiers::ALT);
    wait(&mut window, "the previews", is_quiet);
    click(&mut window, "Marks where");
    wait(&mut window, "the previews", is_quiet);
    let ItemContent::Map(locator) = &layout(&mut window).items[2].content else {
        panic!()
    };
    let marks = locator.marks.as_ref().expect("marks");
    assert_eq!(marks.map, "Map 1");
    assert!(
        app(&mut window)
            .designer
            .previews
            .last_of(2)
            .unwrap()
            .problem
            .is_none()
    );

    // A file of each page, named by its field.
    let context = window.ctx.clone();
    let named = folder.path().join("{feature.field}.png");
    app(&mut window).export_layout_as(&context, (72, None), (None, false), move || Ok(Some(named)));
    wait(&mut window, "the files", is_quiet);
    let message = app(&mut window).messages.pop().unwrap_or_default();
    assert!(message.starts_with("Saved 3 files"), "{message}");
    for name in ["Upper.png", "Lower.png", "well.png"] {
        assert!(folder.path().join(name).is_file(), "{name}");
    }
    // Again, they are there already and stop it, unless they may be replaced.
    let named = folder.path().join("{feature.field}.png");
    app(&mut window).export_layout_as(&context, (72, None), (None, false), move || Ok(Some(named)));
    wait(&mut window, "the files", is_quiet);
    let message = app(&mut window).messages.pop().unwrap_or_default();
    assert!(message.contains("exists already"), "{message}");
    let named = folder.path().join("{feature.field}.png");
    app(&mut window).export_layout_as(&context, (72, None), (None, true), move || Ok(Some(named)));
    wait(&mut window, "the files", is_quiet);
    let message = app(&mut window).messages.pop().unwrap_or_default();
    assert!(message.starts_with("Saved 3 files"), "{message}");
    // All in one PDF, and only the page shown.
    let all = folder.path().join("all.pdf");
    let chosen = all.clone();
    app(&mut window).export_layout_as(&context, (72, None), (None, false), move || {
        Ok(Some(chosen))
    });
    wait(&mut window, "the PDF", is_quiet);
    let message = app(&mut window).messages.pop().unwrap_or_default();
    assert!(message.starts_with("Saved "), "{message}");
    assert_eq!(pages_in(&all), 3);
    let page = app(&mut window).designer.atlas.page();
    assert_eq!(page.as_ref().map(|(_, page)| *page), Some(1));
    let one = folder.path().join("one.pdf");
    let chosen = one.clone();
    app(&mut window).export_layout_as(&context, (72, None), (page, false), move || {
        Ok(Some(chosen))
    });
    wait(&mut window, "the PDF", is_quiet);
    let message = app(&mut window).messages.pop().unwrap_or_default();
    assert!(message.starts_with("Saved "), "{message}");
    assert_eq!(pages_in(&one), 1);
    // The page shown as a picture is the one of its file.
    let page = app(&mut window).designer.atlas.page();
    let one = folder.path().join("one.png");
    let chosen = one.clone();
    app(&mut window).export_layout_as(&context, (72, None), (page, false), move || {
        Ok(Some(chosen))
    });
    wait(&mut window, "the picture", is_quiet);
    let message = app(&mut window).messages.pop().unwrap_or_default();
    assert!(message.starts_with("Saved "), "{message}");
    let pixels = |name: &str| {
        let file = fs::File::open(folder.path().join(name)).unwrap();
        let mut reader = png::Decoder::new(std::io::BufReader::new(file))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        pixels
    };
    assert!(pixels("one.png") == pixels("Lower.png"));
    assert!(pixels("one.png") != pixels("Upper.png"));
}

#[test]
fn a_wrong_expression_of_an_atlas_stays_as_typed_says_so_and_is_not_kept_with_the_project() {
    let (folder, path) = hills();
    let fields = folder.path().join("fields.geojson");
    write_fields(
        &fields,
        &[("Upper", 10.0, 10.0, 20.0), ("Lower", 60.0, 60.0, 20.0)],
    );
    let mut window = open(&[&path, &fields]);
    button(&mut window, "Layouts");
    button(&mut window, "Add");
    click(&mut window, "One page for each feature of:");
    wait(&mut window, "the pages", is_quiet);
    let give = |window: &mut Window, text: &str| {
        window
            .get_by_role_and_label(egui::Role::TextInput, "Expression of the atlas")
            .click();
        window.run_steps(2);
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        window.event(egui::Event::Text(text.into()));
        window.step();
        window.key_press(Key::Enter);
        window.run_steps(3);
        wait(window, "the pages", is_quiet);
    };
    let only = |window: &mut Window| layout(window).atlas.unwrap().only;
    give(&mut window, "field = 'Upper'");
    assert_eq!(only(&mut window).as_deref(), Some("field = 'Upper'"));
    window.get_by_label("1 page.");
    give(&mut window, "field = ");
    assert_eq!(only(&mut window).as_deref(), Some("field = 'Upper'"));
    window.get_by_label_contains("The expression is not used");
    let typed = window.get_by_role_and_label(egui::Role::TextInput, "Expression of the atlas");
    assert_eq!(typed.value().as_deref(), Some("field = "));
    let file = folder.path().join("map.geotiffy");
    app(&mut window)
        .current_project()
        .save(&file, false)
        .unwrap();
    give(&mut window, "field = 'Lower'");
    assert_eq!(only(&mut window).as_deref(), Some("field = 'Lower'"));
    assert!(
        window
            .query_by_label_contains("The expression is not used")
            .is_none()
    );
    give(&mut window, " ");
    assert_eq!(only(&mut window), None);
}

#[test]
fn a_page_of_its_own_size_is_as_wide_and_high_as_it_says() {
    let (_folder, mut window) = designing();
    app(&mut window).designer.item = None;
    window.run_steps(3);
    let widen = |window: &mut Window, width: &str| {
        window.get_by_label("Width").click();
        window.run_steps(2);
        window.key_press_modifiers(Modifiers::COMMAND, Key::A);
        window.event(egui::Event::Text(width.into()));
        window.step();
        window.key_press(Key::Enter);
        window.run_steps(3);
    };
    // A4 across.
    assert_eq!(layout(&mut window).page.size(), (297.0, 210.0));
    choose(&mut window, "Paper", "Of its own size");
    assert!(matches!(
        layout(&mut window).page.paper,
        geotiffy_core::Paper::Own { .. }
    ));
    assert_eq!(layout(&mut window).page.size(), (297.0, 210.0));
    widen(&mut window, "100");
    assert_eq!(layout(&mut window).page.size(), (100.0, 210.0));
    // Another paper stays as the page lies.
    widen(&mut window, "400");
    choose(&mut window, "Paper", "A3");
    assert_eq!(layout(&mut window).page.size(), (420.0, 297.0));
}
