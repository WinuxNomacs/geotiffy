use eframe::egui::{Event, Key, MouseWheelSource, MouseWheelUnit, PointerButton, TouchPhase};
use egui_kittest::wgpu::WgpuTestRenderer;

use test_files::tile_server::TileServer;

use super::guide::{TO_PRINT, back_to_the_job, is_all_of_the_hills, map_of, page_in_layouts};
use super::*;
use geotiffy_core::MapPlace;

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

/// The hills in 3D, in a window drawn on a graphics card, once their tiles are in.
pub(super) fn hills_in_3d() -> (TempDir, Window) {
    let (folder, path) = hills();
    (
        folder,
        in_3d(&[&path], crate::app::scene3d::card(), [1000.0, 733.0]),
    )
}

/// Files in 3D, in a window of a size, drawn with a renderer.
pub(super) fn in_3d(
    paths: &[&Path],
    state: eframe::egui_wgpu::RenderState,
    size: [f32; 2],
) -> Window {
    let on_card = crate::app::scene3d::install(&state);
    let mut window = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(state))
        .build_ui_state(
            |ui, app: &mut Option<App>| {
                let context = ui.ctx().clone();
                stop_at_id_clashes(&context);
                app.get_or_insert_with(|| App::new(&context)).show(ui, None);
            },
            None,
        );
    window.step();
    app(&mut window).scene_card = Some(on_card);
    let paths = paths.iter().map(|path| path.to_path_buf());
    app(&mut window).waiting.extend(paths);
    wait(&mut window, "the files", is_quiet);
    click(&mut window, "3D");
    wait(&mut window, "tiles with heights", |app| {
        app.here
            .scene
            .as_ref()
            .is_some_and(|scene| scene.has_tiles())
            && is_quiet(app)
    });
    window
}

fn camera(window: &mut Window) -> geotiffy_core::Camera {
    app(window).here.scene.as_ref().unwrap().camera
}

/// Drags from the middle of the map by `by`, in steps, with a button.
fn drag(window: &mut Window, button: PointerButton, by: egui::Vec2) {
    let middle = app(window).here.canvas.center();
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    window.hover_at(middle);
    window.event(press(middle, true));
    window.step();
    for step in 1..=4 {
        window.hover_at(middle + by * step as f32 / 4.0);
        window.step();
    }
    window.event(press(middle + by, false));
    window.step();
}

#[test]
fn the_3d_button_needs_a_graphics_card_and_a_raster_of_heights() {
    let is_possible = |window: &Window| !window.get_by_label("3D").accesskit_node().is_disabled();
    let mut empty = window();
    empty.run_steps(2);
    app(&mut empty).scene_card = Some(Default::default());
    empty.run_steps(2);
    assert!(!is_possible(&empty));
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    assert!(!is_possible(&window), "drawn without a graphics card");
    app(&mut window).scene_card = Some(Default::default());
    window.run_steps(2);
    assert!(is_possible(&window));
}

#[test]
fn the_scene_shows_the_heights_under_a_sky_and_says_how_high_the_pointer_is() {
    let (_folder, mut window) = hills_in_3d();
    let canvas = app(&mut window).here.canvas;
    let beyond = canvas.left_top() + vec2(20.0, 150.0);
    let pixel = |window: &mut Window, at: egui::Pos2| {
        let picture = window.render().unwrap();
        let scale = picture.width() as f32 / 1000.0;
        *picture.get_pixel((at.x * scale) as u32, (at.y * scale) as u32)
    };
    // Below the horizon, beyond the hills: the dark floor of the grid, which is the background at first.
    let floor = pixel(&mut window, beyond);
    assert!(floor.0.iter().take(3).all(|part| *part < 110), "{floor:?}");
    // Under the sky, grey.
    choose_background(&mut window, "Sky");
    let sky = pixel(&mut window, beyond);
    assert!(
        sky.0[0].abs_diff(133) < 4 && sky.0[2].abs_diff(148) < 4,
        "{sky:?}"
    );
    assert!(pixel(&mut window, canvas.center()) != sky);
    // Plain is as dark as the window, and a colour of one's own is that colour.
    choose_background(&mut window, "Plain");
    assert_eq!(pixel(&mut window, beyond).0, [22, 24, 29, 255]);
    window.ctx.set_theme(egui::Theme::Light);
    window.run_steps(2);
    assert_eq!(pixel(&mut window, beyond).0, [236, 239, 243, 255]);
    choose_background(&mut window, "Colour");
    app(&mut window).background.colour = egui::Color32::from_rgb(120, 40, 40);
    window.run_steps(2);
    assert_eq!(pixel(&mut window, beyond).0, [120, 40, 40, 255]);
    window.hover_at(canvas.center());
    window.run_steps(2);
    let ((x, y), height) = app(&mut window)
        .here
        .scene
        .as_ref()
        .unwrap()
        .pointed
        .unwrap();
    // The ground under the middle of the window is where the camera looks, near its height.
    let target = camera(&mut window).target;
    assert!(
        (x - target.0).abs() < 1.0 && (y - target.1).abs() < 300.0,
        "{x}, {y}"
    );
    let (low, high) = (-56.6, 134.3);
    assert!((low..=high).contains(&height), "{height}");
    window.get_by_label(&format!("height {height:.2}"));
}

#[test]
fn the_scene_follows_drags_the_wheel_and_the_keys_and_ends_with_its_layer() {
    let (_folder, mut window) = hills_in_3d();
    let before = camera(&mut window);
    // The ground follows the pointer: dragged to the east, what was west of the middle comes to it.
    drag(&mut window, PointerButton::Primary, vec2(100.0, 0.0));
    let moved = camera(&mut window);
    assert!(moved.target.0 < before.target.0 - 100.0, "{moved:?}");
    assert!((moved.target.1 - before.target.1).abs() < 1.0, "{moved:?}");
    drag(&mut window, PointerButton::Secondary, vec2(100.0, -50.0));
    let turned = camera(&mut window);
    assert!(
        turned.heading != moved.heading && turned.tilt > moved.tilt,
        "{turned:?}"
    );
    let middle = app(&mut window).here.canvas.center();
    window.hover_at(middle);
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, 200.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    // The wheel scrolls smoothly, over several frames.
    let mut nearer = camera(&mut window);
    for _ in 0..200 {
        window.step();
        if camera(&mut window) == nearer {
            break;
        }
        nearer = camera(&mut window);
    }
    assert!(nearer.distance < turned.distance * 0.7, "{nearer:?}");

    // The keys, once the map has them back from the button.
    window.remove_cursor();
    window.get_by_label("Map").click();
    window.run_steps(2);
    let key = |window: &mut Window, key: Key| {
        window.key_press(key);
        window.run_steps(2);
        camera(window)
    };
    let zoomed = key(&mut window, Key::Plus);
    assert!(
        (zoomed.distance / nearer.distance - 0.5).abs() < 1e-9,
        "{zoomed:?}"
    );
    let ahead = key(&mut window, Key::ArrowUp);
    assert!(ahead.target != zoomed.target, "{ahead:?}");
    let left = key(&mut window, Key::Q);
    assert!((left.heading - ahead.heading - 0.2).rem_euclid(std::f64::consts::TAU) < 1e-9);
    let tilted = key(&mut window, Key::PageDown);
    assert!((left.tilt - tilted.tilt - 0.1).abs() < 1e-9, "{tilted:?}");
    let home = key(&mut window, Key::Home);
    assert_eq!(
        (home.target, home.heading, home.tilt),
        (before.target, before.heading, before.tilt)
    );

    // Hidden, the layer still gives the heights; the button ends 3D, and the map shows it again.
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).map.layer_mut(layer).unwrap().is_visible = false;
    window.run_steps(2);
    assert!(app(&mut window).here.scene.is_some());
    app(&mut window).map.layer_mut(layer).unwrap().is_visible = true;
    click(&mut window, "3D");
    assert!(app(&mut window).here.scene.is_none());
    click(&mut window, "3D");
    assert!(app(&mut window).here.scene.is_some());
}

/// Clicks on the map at a point of the window, as a person does: the pointer comes there first. Long enough after the last
/// click that the two are not a double click.
fn click_at(window: &mut Window, at: egui::Pos2) {
    window.run_steps(30);
    window.hover_at(at);
    window.step();
    window.drag_at(at);
    window.step();
    window.drop_at(at);
    window.run_steps(2);
}

/// The place on the ground under a point of the window, as the last frame showed it.
fn ground_at(window: &mut Window, at: egui::Pos2) -> (f64, f64) {
    let app = app(window);
    let ground = app.here.scene.as_ref().unwrap().in_sight.clone().unwrap();
    ground.place(app.here.canvas, at).unwrap().0
}

/// Whether the window is white at a point, as the marks of the tools are in their middle.
fn is_white(window: &mut Window, at: egui::Pos2) -> bool {
    let picture = window.render().unwrap();
    let scale = picture.width() as f32 / 1000.0;
    let pixel = picture
        .get_pixel((at.x * scale) as u32, (at.y * scale) as u32)
        .0;
    pixel[..3].iter().all(|&channel| channel > 235)
}

#[test]
fn a_click_on_the_ground_asks_for_the_values_there_and_one_on_the_sky_for_none() {
    let (_folder, mut window) = hills_in_3d();
    let canvas = app(&mut window).here.canvas;
    // Below the middle, on the hills.
    let at = canvas.center() + vec2(-60.0, 90.0);
    window.hover_at(at);
    window.run_steps(2);
    assert!(!is_white(&mut window, at));
    click_at(&mut window, at);
    wait(&mut window, "the values", is_quiet);
    let place = ground_at(&mut window, at);
    let layer = app(&mut window).map.layers()[0].id();
    let identified = app(&mut window).identified.as_ref().unwrap();
    assert!(
        (identified.place().0 - place.0).abs() < 1e-6
            && (identified.place().1 - place.1).abs() < 1e-6
    );
    let (pixel, scale) = (
        identified.answer(layer).unwrap().clone(),
        identified.scale(),
    );
    // The height that the file holds there, put at the place, shows where the click was.
    let height = match pixel.bands[0].value {
        geotiffy_core::Number::Real(value) => value,
        other => panic!("{other:?}"),
    };
    let ground = app(&mut window)
        .here
        .scene
        .as_ref()
        .unwrap()
        .in_sight
        .clone()
        .unwrap();
    let shown = ground.to_window(canvas, place, height).unwrap();
    assert!(shown.distance(at) < 6.0, "{shown:?} {at:?}");
    // What a point of the window is there: a few metres, as the hills are kilometres across in a window of 1000 points.
    assert!((0.5..50.0).contains(&scale), "{scale}");
    // The mark lies over the ground where it was clicked.
    assert!(is_white(&mut window, at));

    // The sky has no place, so the values stay those of the last one.
    let sky = canvas.left_top() + vec2(20.0, 150.0);
    assert!(
        app(&mut window)
            .here
            .scene
            .as_ref()
            .unwrap()
            .in_sight
            .as_ref()
            .unwrap()
            .place(canvas, sky)
            .is_none()
    );
    click_at(&mut window, sky);
    wait(&mut window, "the values", is_quiet);
    assert_eq!(app(&mut window).identified.as_ref().unwrap().place(), place);
    // On the flat map, the mark is at the same place.
    click(&mut window, "3D");
    let view = app(&mut window).here.view.unwrap();
    let flat = view.to_window(canvas, place);
    assert!(is_white(&mut window, flat));
}

#[test]
fn measuring_on_the_ground_gives_what_the_flat_map_gives_for_the_same_places() {
    let (_folder, mut window) = hills_in_3d();
    let canvas = app(&mut window).here.canvas;
    let measure = |window: &mut Window, tool: &str| {
        from_menu(window, "Measure on the map", tool);
        let corners = [vec2(-120.0, 60.0), vec2(30.0, 130.0), vec2(150.0, 40.0)];
        let corners = corners.map(|by| canvas.center() + by);
        for at in corners {
            click_at(window, at);
        }
        window.key_press(Key::Enter);
        window.run_steps(2);
        let places = app(window)
            .here
            .measuring
            .as_ref()
            .unwrap()
            .line()
            .unwrap()
            .to_vec();
        assert_eq!(places.len(), 3);
        for (place, at) in places.iter().zip(corners) {
            let ground = ground_at(window, at);
            assert!((place.0 - ground.0).abs() < 1e-6 && (place.1 - ground.1).abs() < 1e-6);
        }
        (corners, places)
    };
    let whole = |window: &mut Window| app(window).here.measured.as_ref().unwrap().whole.unwrap();
    let (corners, places) = measure(&mut window, "Measure length");
    let length = whole(&mut window);
    assert_eq!(
        Some(length),
        app(&mut window).ruler.as_ref().unwrap().1.length(&places)
    );
    assert!(length.in_metres && length.value > 100.0, "{length:?}");
    let (bearing, angle) = {
        let app = app(&mut window);
        let measured = app.here.measured.as_ref().unwrap();
        let ruler = &app.ruler.as_ref().unwrap().1;
        assert_eq!(measured.bearing, ruler.bearing(places[1], places[2]));
        assert_eq!(measured.angle, ruler.angle(places[0], places[1], places[2]));
        (measured.bearing, measured.angle)
    };
    assert!(bearing.is_some() && angle.is_some());
    // It is drawn over the ground, through the places that were clicked.
    assert!(is_white(&mut window, corners[0]));
    // On the flat map, it goes on as it was.
    click(&mut window, "3D");
    assert!(app(&mut window).here.scene.is_none());
    assert_eq!(whole(&mut window), length);
    let view = app(&mut window).here.view.unwrap();
    assert!(is_white(&mut window, view.to_window(canvas, places[0])));

    // And back in 3D, so does an area.
    click(&mut window, "3D");
    wait(&mut window, "tiles with heights", |app| {
        app.here
            .scene
            .as_ref()
            .is_some_and(|scene| scene.has_tiles())
            && is_quiet(app)
    });
    assert_eq!(whole(&mut window), length);
    let (_, places) = measure(&mut window, "Measure area");
    let area = whole(&mut window);
    assert_eq!(
        Some(area),
        app(&mut window).ruler.as_ref().unwrap().1.area(&places)
    );
    assert!(area.in_metres && area.value > 1000.0, "{area:?}");
}

#[test]
fn a_tool_that_works_on_the_flat_map_ends_the_3d_view_and_the_3d_view_ends_it() {
    let (folder, path) = hills();
    let lower = folder.path().join("lower.tif");
    test_files::write_hills(&lower, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
    let mut window = in_3d(
        &[&lower, &path],
        crate::app::scene3d::card(),
        [1000.0, 733.0],
    );
    let is_3d = |window: &mut Window| app(window).here.scene.is_some();
    // The rectangle of Export, drawn first and drawn again.
    open_panel(&mut window, "map", "Export");
    wait(&mut window, "what will be made", is_quiet);
    assert!(is_3d(&mut window));
    choose(&mut window, "Keep:", "A drawn rectangle");
    assert!(!is_3d(&mut window));
    click(&mut window, "3D");
    window.run_steps(4);
    assert!(is_3d(&mut window), "the rectangle is no longer drawn");
    click(&mut window, "Draw again");
    assert!(!is_3d(&mut window));
    // The brush of Edit.
    click(&mut window, "3D");
    super::editing::edit(&mut window, "map");
    write_in(&mut window, "Value:", "7");
    assert!(is_3d(&mut window));
    choose(&mut window, "Change:", "A brush");
    assert!(!is_3d(&mut window));
    click(&mut window, "3D");
    window.run_steps(4);
    assert!(is_3d(&mut window) && app(&mut window).brush().is_none());
    // The line between two layers compared.
    super::comparing::start(&mut window, "map", "lower");
    assert!(!is_3d(&mut window));
    click(&mut window, "3D");
    window.run_steps(4);
    assert!(is_3d(&mut window) && app(&mut window).here.comparing.is_none());
}

/// The colour in the middle of the map, as it is drawn now.
fn middle(window: &mut Window) -> [u8; 4] {
    wait(window, "the tiles", is_quiet);
    window.run_steps(2);
    let canvas = app(window).here.canvas;
    let picture = window.render().unwrap();
    if let Some(folder) = std::env::var_os("GEOTIFFY_TEST_PICTURES") {
        let count = std::fs::read_dir(&folder).unwrap().count();
        picture
            .save(std::path::Path::new(&folder).join(format!("middle-{count}.png")))
            .unwrap();
    }
    let scale = picture.width() as f32 / 1000.0;
    let at = canvas.center() + vec2(0.0, 40.0);
    picture
        .get_pixel((at.x * scale) as u32, (at.y * scale) as u32)
        .0
}

#[test]
fn every_layer_shown_lies_over_the_ground_and_another_layer_can_give_the_heights() {
    let (folder, path) = hills();
    let fields = folder.path().join("fields.geojson");
    // A square over the middle of the hills.
    write_fields(&fields, &[("middle", 60.0, 30.0, 140.0)]);
    let lower = folder.path().join("lower.tif");
    test_files::write_hills(&lower, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
    let mut window = in_3d(
        &[&lower, &path, &fields],
        crate::app::scene3d::card(),
        [1000.0, 733.0],
    );
    // The top raster gives the heights, of one band; the square lies over them.
    let names = |window: &mut Window, layer| app(window).map.layer(layer).unwrap().name.clone();
    let scene = |window: &mut Window| app(window).here.scene.as_ref().unwrap().layer;
    let heights = scene(&mut window);
    assert_eq!(names(&mut window, heights), "map");
    let fields_layer = app(&mut window).map.layers()[0].id();
    let covered = middle(&mut window);
    app(&mut window)
        .map
        .layer_mut(fields_layer)
        .unwrap()
        .is_visible = false;
    let bare = middle(&mut window);
    assert!(covered != bare, "{covered:?}");
    // Unlit, the ground shows the colours of the layers as they are.
    app(&mut window).here.scene.as_mut().unwrap().is_lit = false;
    let unlit = middle(&mut window);
    assert!(unlit != bare, "{unlit:?}");
    // Another layer gives them, from the same place.
    let before = camera(&mut window);
    choose(&mut window, "Heights from:", "lower");
    let other = scene(&mut window);
    assert_eq!(names(&mut window, other), "lower");
    let after = camera(&mut window);
    assert_eq!(
        (after.target, after.heading, after.tilt),
        (before.target, before.heading, before.tilt)
    );
    assert!(!app(&mut window).here.scene.as_ref().unwrap().is_lit);
    // Without it, the one left gives them; without any, the map is flat again.
    let context = window.ctx.clone();
    app(&mut window).act(crate::app::layers::Action::Remove(other), &context, None);
    wait(&mut window, "the layer gone", is_quiet);
    window.run_steps(2);
    assert_eq!(scene(&mut window), heights);
    app(&mut window).act(crate::app::layers::Action::Remove(heights), &context, None);
    wait(&mut window, "the layer gone", is_quiet);
    window.run_steps(2);
    assert!(app(&mut window).here.scene.is_none());
}

/// Saves the 3D view as the menu does, without the dialog. Gives its pixels, size and credits, and what the window says.
fn save_3d(window: &mut Window, file: &Path) -> (Vec<u8>, (u32, u32), Vec<String>, String) {
    let context = window.ctx.clone();
    let chosen = file.to_path_buf();
    app(window).save_picture_as(&context, move || Ok(Some(chosen)));
    // The window draws a frame on the graphics card only when it is rendered.
    window.step();
    window.render().unwrap();
    wait(window, "the picture", is_quiet);
    let message = app(window).messages.pop().unwrap_or_default();
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(file).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let credits = (reader.info().utf8_text.iter())
        .map(|chunk| chunk.get_text().unwrap())
        .collect();
    (pixels, (info.width, info.height), credits, message)
}

#[test]
fn a_picture_of_the_3d_view_is_what_the_window_shows() {
    let (folder, mut window) = hills_in_3d();
    let canvas = app(&mut window).here.canvas;
    let shown = window.render().unwrap();
    let scale = shown.width() as f32 / 1000.0;
    let file = folder.path().join("view.png");
    let (pixels, (width, height), credits, message) = save_3d(&mut window, &file);
    assert!(
        message.starts_with("Saved") && message.contains(&format!("{width} x {height}")),
        "{message}"
    );
    assert_eq!(
        (width, height),
        (
            (canvas.width() * scale).round() as u32,
            (canvas.height() * scale).round() as u32
        )
    );
    assert!(credits.is_empty());
    // Pixel for pixel, the ground under the middle and the sky above the hills.
    for at in [canvas.center(), canvas.left_top() + vec2(20.0, 150.0)] {
        let inside = (at - canvas.left_top()) * scale;
        let start = ((inside.y as u32 * width + inside.x as u32) * 4) as usize;
        let saved = &pixels[start..start + 4];
        let seen = shown
            .get_pixel((at.x * scale) as u32, (at.y * scale) as u32)
            .0;
        let is_near = (0..3).all(|channel| saved[channel].abs_diff(seen[channel]) <= 2);
        assert!(is_near && saved[3] == 255, "{saved:?} {seen:?}");
    }
}

#[test]
fn a_picture_drawn_in_3d_without_a_window_shows_the_ground_as_the_window_saves_it() {
    let (folder, mut window) = hills_in_3d();
    let file = folder.path().join("view.png");
    let (pixels, (width, height), _, _) = save_3d(&mut window, &file);
    let project = app(&mut window).current_project();
    let scene = project.scene.unwrap();
    let card = geotiffy_scene::card(true).unwrap();
    let size = (width as usize, height as usize);
    let web = geotiffy_core::Web::new(None);
    let mut on_progress = |_| std::ops::ControlFlow::Continue(());
    let made =
        geotiffy_scene::picture_on(&card, &project, &scene, size, &web, &[], &mut on_progress)
            .unwrap();
    let drawn = made.drawing.picture.rgba;
    // Where the ground is, the colours the window saved; around it, see-through.
    let (mut ground, mut far) = (0, 0);
    for (saved, drawn) in pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(drawn.as_chunks::<4>().0)
    {
        if drawn[3] == 255 {
            ground += 1;
            far += usize::from((0..3).any(|channel| saved[channel].abs_diff(drawn[channel]) > 2));
        } else {
            assert_eq!(*drawn, [0, 0, 0, 0]);
        }
    }
    assert!(ground > pixels.len() / 4 / 4, "{ground}");
    assert!(far == 0, "{far} of {ground} differ");
}

#[test]
fn a_project_keeps_the_3d_view_and_opens_in_it_where_it_can() {
    let (folder, path) = hills();
    let lower = folder.path().join("lower.tif");
    test_files::write_hills(&lower, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
    let mut window = in_3d(
        &[&lower, &path],
        crate::app::scene3d::card(),
        [1000.0, 733.0],
    );
    choose(&mut window, "Heights from:", "lower");
    window.get_by_label("Map").click();
    for key in [Key::Q, Key::Q, Key::PageUp, Key::Plus] {
        window.key_press(key);
    }
    wait(&mut window, "the tiles", is_quiet);
    let scene = app(&mut window).here.scene.as_mut().unwrap();
    scene.ground.exaggeration = 3.0;
    scene.is_lit = false;
    let camera = scene.camera;
    let context = window.ctx.clone();
    let file = folder.path().join("3d.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    // The heights of the lower layer, which lies below the other.
    let saved = Project::load(&file).unwrap().scene.unwrap();
    assert_eq!(
        (saved.heights, saved.exaggeration, saved.is_lit),
        (1, 3.0, false)
    );
    // Seeing it in 2D or in 3D is no change to the project.
    assert!(!app(&mut window).project_has_changes());
    app(&mut window).here.scene = None;
    assert!(!app(&mut window).project_has_changes());

    app(&mut window).new_map(&context);
    app(&mut window).waiting.push_back(file.clone());
    wait(&mut window, "the project", |app| {
        is_quiet(app) && app.here.scene.is_some()
    });
    wait(&mut window, "tiles with heights", |app| {
        app.here
            .scene
            .as_ref()
            .is_some_and(|scene| scene.has_tiles())
            && is_quiet(app)
    });
    window.run_steps(2);
    let scene = app(&mut window).here.scene.as_ref().unwrap();
    let opened = scene.camera;
    assert_eq!((scene.ground.exaggeration, scene.is_lit), (3.0, false));
    let heights = scene.layer;
    assert_eq!(app(&mut window).map.layer(heights).unwrap().name, "lower");
    // As it was, at the height it was: the first heights do not move it.
    let near = |one: f64, other: f64| (one - other).abs() < 1e-9;
    assert!(
        near(opened.target.0, camera.target.0)
            && near(opened.target.1, camera.target.1)
            && near(opened.height, camera.height)
            && near(opened.heading, camera.heading)
            && near(opened.tilt, camera.tilt)
            && near(opened.distance, camera.distance),
        "{opened:?} {camera:?}"
    );

    // Without a graphics card, it opens flat, and says why.
    let mut flat = open(&[&file]);
    flat.run_steps(4);
    assert!(app(&mut flat).here.scene.is_none());
    assert_eq!(app(&mut flat).map.layers().len(), 2);
    assert!(app(&mut flat).waiting_scene.is_none());
    let says = |window: &mut Window, why: &str| {
        let wanted = format!("The project opens in 2D: its 3D view {why}.");
        assert!(
            app(window).messages.contains(&wanted),
            "{:?}",
            app(window).messages
        );
    };
    says(&mut flat, "needs a graphics card that Geotiffy draws with");

    // Nor without the layer of its heights: a copy beside the other file only.
    let moved = folder.path().join("moved");
    std::fs::create_dir(&moved).unwrap();
    std::fs::copy(&path, moved.join(path.file_name().unwrap())).unwrap();
    std::fs::copy(&file, moved.join("3d.geotiffy")).unwrap();
    app(&mut window).new_map(&context);
    app(&mut window)
        .waiting
        .push_back(moved.join("3d.geotiffy"));
    wait(&mut window, "the project", |app| {
        is_quiet(app) && app.waiting_scene.is_none() && !app.map.layers().is_empty()
    });
    assert!(app(&mut window).here.scene.is_none());
    says(
        &mut window,
        "takes its heights from a layer that cannot be shown",
    );
}

#[test]
fn a_project_keeps_two_views_with_their_split_themes_and_places_and_the_second_opens_in_3d() {
    let (folder, mut window) = hills_in_3d();
    super::themes::open_themes(&mut window);
    super::themes::new_theme(&mut window, "All");
    // A copy below, in 3D; the first, still in use, goes flat.
    click(&mut window, "Split");
    click(&mut window, "Below");
    window.run_steps(4);
    click(&mut window, "3D");
    window
        .get_all_by_label("Follow the other view")
        .next()
        .unwrap()
        .click();
    let state = app(&mut window);
    state.here.theme = Some("All".into());
    let second = state.second.as_mut().unwrap();
    second.share = 0.3;
    second.other.theme = Some("All".into());
    wait(&mut window, "the views", |app| {
        is_quiet(app) && app.here.scene.is_none()
    });
    let context = window.ctx.clone();
    let file = folder.path().join("views.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    let saved = Project::load(&file).unwrap();
    assert!(saved.scene.is_none());
    assert_eq!(saved.views.theme.as_deref(), Some("All"));
    let second = saved.views.second.clone().unwrap();
    assert_eq!(
        (second.split, second.share, second.follows),
        (geotiffy_core::ProjectSplit::Below, 0.3, true)
    );
    assert_eq!(second.theme.as_deref(), Some("All"));
    let camera = second.scene.unwrap().camera;
    assert_eq!(second.scene.unwrap().heights, 0);
    // How the window is shared is no change to the project.
    assert!(!app(&mut window).project_has_changes());
    app(&mut window).second.as_mut().unwrap().share = 0.6;
    assert!(!app(&mut window).project_has_changes());

    app(&mut window).new_map(&context);
    assert!(app(&mut window).second.is_none());
    // From one view, which takes a window of another shape.
    window.set_size(vec2(1000.0, 500.0));
    window.run_steps(2);
    app(&mut window).waiting.push_back(file.clone());
    wait(&mut window, "the project in two views", |app| {
        let other = app
            .second
            .as_ref()
            .and_then(|second| second.other.scene.as_ref());
        is_quiet(app) && other.is_some_and(|scene| scene.has_tiles())
    });
    window.run_steps(2);
    let state = app(&mut window);
    assert!(state.here.scene.is_none());
    assert_eq!(state.here.theme.as_deref(), Some("All"));
    let opened = state.second.as_ref().unwrap();
    assert_eq!(
        (opened.split, opened.share, opened.follows),
        (crate::app::views::Split::Below, 0.3, true)
    );
    assert_eq!(opened.other.theme.as_deref(), Some("All"));
    // The views follow each other, which rounds to the points of the window: less than a millimetre.
    let near = |one: f64, other: f64| (one - other).abs() < 1e-3;
    let scene = opened.other.scene.as_ref().unwrap();
    let opened_camera = scene.camera;
    assert!(
        near(opened_camera.target.0, camera.target.0)
            && near(opened_camera.target.1, camera.target.1)
            && near(opened_camera.heading, camera.heading)
            && near(opened_camera.tilt, camera.tilt)
            && near(opened_camera.distance, camera.distance),
        "{opened_camera:?} {camera:?}"
    );
    // The first view shows the whole of the place it showed, and no more than its new shape needs.
    let (seen, wanted) = (
        state.here.view.unwrap().area(state.here.canvas),
        saved.view.unwrap(),
    );
    let close = |one: f64, other: f64| (one - other).abs() < 1e-3 * other.abs();
    let fits = |seen: f64, wanted: f64| seen >= wanted * (1.0 - 1e-3);
    assert!(
        close(seen.centre().0, wanted.centre().0)
            && close(seen.centre().1, wanted.centre().1)
            && fits(seen.width(), wanted.width())
            && fits(seen.height(), wanted.height())
            && (close(seen.width(), wanted.width()) || close(seen.height(), wanted.height())),
        "{seen:?} {wanted:?}"
    );
    assert!(!state.project_has_changes());
}

#[test]
fn a_click_on_the_compass_turns_north_up() {
    let (_folder, mut window) = hills_in_3d();
    window.get_by_label("Map").click();
    window.run_steps(2);
    for _ in 0..3 {
        window.key_press(Key::Q);
    }
    window.run_steps(2);
    let turned = camera(&mut window);
    assert!(turned.heading > 0.5, "{turned:?}");
    middle(&mut window);
    click(&mut window, "Turn north up");
    let after = camera(&mut window);
    assert_eq!(after.heading, 0.0);
    assert_eq!((after.target, after.tilt), (turned.target, turned.tilt));
}

#[test]
fn the_scale_of_the_3d_view_is_that_at_the_camera_target_and_follows_its_distance() {
    let (_folder, mut window) = hills_in_3d();
    let near = app(&mut window).scale_now().expect("a scale in 3D");
    let shown = format!("1:{}", crate::app::status::three_digits(near));
    window.get_by_label(&shown);
    app(&mut window)
        .here
        .scene
        .as_mut()
        .unwrap()
        .camera
        .distance *= 2.0;
    window.run_steps(3);
    let far = app(&mut window).scale_now().unwrap();
    // The camera looks down at a slant, so twice as far is about, not exactly, twice the scale.
    assert!((far / near - 2.0).abs() < 0.1, "{near} then {far}");
    let shown = format!("1:{}", crate::app::status::three_digits(far));
    window.get_by_label(&shown);
}

#[test]
fn a_basemap_lies_over_the_ground_and_is_drawn_again_as_its_tiles_arrive() {
    let (_folder, path) = hills();
    let server = TileServer::of_tiles();
    let mut window = in_3d(&[&path], crate::app::scene3d::card(), [1000.0, 733.0]);
    for service in &mut app(&mut window).basemaps.listed {
        service.url = server.url();
    }
    // The hills give the heights but are not shown, so that the ground is bare.
    let hills = app(&mut window).here.scene.as_ref().unwrap().layer;
    app(&mut window).map.layer_mut(hills).unwrap().is_visible = false;
    let bare = middle(&mut window);
    assert!(server.requests().is_empty());

    click(&mut window, "More for the panel Layers");
    click(&mut window, "Add a basemap");
    click(&mut window, "OpenStreetMap");
    let covered = middle(&mut window);
    assert!(covered != bare, "{covered:?}");
    let asked = server.requests().len();
    assert!(asked > 0);
    // Each tile of the service once, and none again when all are in.
    let mut paths: Vec<_> = server.requests().iter().map(|it| it.path.clone()).collect();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), asked);
    window.run_steps(10);
    assert_eq!(server.requests().len(), asked);
    assert_eq!(middle(&mut window), covered);
    // Then the window rests: nothing asks for another frame.
    let output = &window.output().viewport_output[&egui::ViewportId::ROOT];
    assert_eq!(output.repaint_delay, std::time::Duration::MAX);
    // A picture of the view credits the service.
    let (_, _, credits, message) = save_3d(&mut window, &_folder.path().join("view.png"));
    assert!(message.contains("credit"), "{message}");
    assert_eq!(credits, ["© OpenStreetMap contributors"]);

    // Hidden, it is no longer drawn.
    click(&mut window, "Show OpenStreetMap");
    assert_eq!(middle(&mut window), bare);
}

/// How many pixels of the map are of a colour, give or take a little, as it is drawn now.
fn pixels_of(window: &mut Window, colour: [u8; 3]) -> usize {
    wait(window, "the tiles", is_quiet);
    window.run_steps(2);
    let canvas = app(window).here.canvas;
    let picture = window.render().unwrap();
    let scale = picture.width() as f32 / 1000.0;
    let (west, north) = (
        (canvas.left() * scale) as u32,
        (canvas.top() * scale) as u32,
    );
    let (east, south) = (
        (canvas.right() * scale) as u32,
        (canvas.bottom() * scale) as u32,
    );
    let is_it = |pixel: [u8; 4]| (0..3).all(|at| pixel[at].abs_diff(colour[at]) <= 8);
    (north..south.min(picture.height()))
        .flat_map(|y| (west..east.min(picture.width())).map(move |x| (x, y)))
        .filter(|&(x, y)| is_it(picture.get_pixel(x, y).0))
        .count()
}

/// The versions of the shapes of a layer that are on the graphics card.
fn shapes_on_card(window: &mut Window, layer: LayerId) -> Vec<u64> {
    let on_card = app(window).scene_card.clone().unwrap();
    let on_card = on_card.lock().unwrap();
    let mut versions: Vec<u64> = (on_card.iter())
        .filter_map(|held| match held {
            crate::app::scene3d::Held::Shapes((key, version)) if key.layer == layer => {
                Some(version.style)
            }
            _ => None,
        })
        .collect();
    versions.sort();
    versions
}

#[test]
fn a_layer_at_its_heights_leaves_the_ground_and_follows_its_style_and_the_flat_map_has_it_all_again()
 {
    let (folder, path) = hills();
    // A square far above the middle of the hills, out of sight, and a well on the ground, away from them.
    let above = folder.path().join("above.geojson");
    let corner = |(x, y): (f64, f64)| format!("[{x}, {y}, 20000]");
    let square = [
        (501_200.0, 4_982_300.0),
        (501_800.0, 4_982_300.0),
        (501_800.0, 4_981_700.0),
    ];
    let square = [
        square[0],
        square[1],
        square[2],
        (501_200.0, 4_981_700.0),
        square[0],
    ];
    let ring: Vec<String> = square.into_iter().map(corner).collect();
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [
            {{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Polygon", "coordinates": [[{}]]}}}},
            {{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Point", "coordinates": [499000, 4984000]}}}}
        ]}}"#,
        ring.join(", ")
    );
    fs::write(&above, text).unwrap();
    let mut window = in_3d(
        &[&path, &above],
        crate::app::scene3d::card(),
        [1000.0, 733.0],
    );
    app(&mut window).here.scene.as_mut().unwrap().is_lit = false;
    let layer = app(&mut window).map.layers()[0].id();
    let context = window.ctx.clone();
    let restyle = |window: &mut Window, change: &dyn Fn(&mut VectorStyle)| {
        let LayerData::Vector(vector) = &app(window).map.layer(layer).unwrap().data else {
            panic!("not a vector");
        };
        let mut style = vector.style.clone();
        change(&mut style);
        app(window).change_vector_style(layer, style, &context);
    };
    const MAGENTA: [u8; 3] = [255, 0, 255];
    const CYAN: [u8; 3] = [0, 255, 255];
    restyle(&mut window, &|style| {
        style.colour = MAGENTA;
        style.fill = 1.0;
    });
    // Out of sight, and left out of the ground; the well has no height and stays on it.
    assert_eq!(pixels_of(&mut window, MAGENTA), 0);
    let left_out = |window: &mut Window| {
        let shown = &app(window).vectors[&layer];
        shown.left_out[0].as_deref().cloned()
    };
    assert_eq!(left_out(&mut window), Some(vec![true, false]));
    let first = shapes_on_card(&mut window, layer);
    assert_eq!(first.len(), 1);

    // Restyled while its shapes are on the card: new ones take their place, and the old ones leave it.
    restyle(&mut window, &|style| style.colour = CYAN);
    assert_eq!(pixels_of(&mut window, CYAN), 0);
    window.run_steps(4);
    let second = shapes_on_card(&mut window, layer);
    assert!(second.len() == 1 && second != first, "{first:?} {second:?}");
    assert_eq!(left_out(&mut window), Some(vec![true, false]));

    // Raised from the ground, which the heights give, its roof stands over the hills.
    let raised = geotiffy_core::In3d::Raised(geotiffy_core::Raise::By(50.0));
    restyle(&mut window, &|style| style.in_3d = raised.clone());
    assert!(pixels_of(&mut window, CYAN) > 1000);
    assert_eq!(left_out(&mut window), Some(vec![true, false]));

    // On the ground, it lies over the hills, and nothing of it is above them.
    restyle(&mut window, &|style| {
        style.in_3d = geotiffy_core::In3d::OnGround
    });
    assert!(pixels_of(&mut window, CYAN) > 1000);
    assert_eq!(left_out(&mut window), None);
    window.run_steps(4);
    assert!(shapes_on_card(&mut window, layer).is_empty());

    // The flat map draws all of it, also after the 3D view has left it out.
    restyle(&mut window, &|style| {
        style.in_3d = geotiffy_core::In3d::AtHeights
    });
    pixels_of(&mut window, CYAN);
    assert_eq!(left_out(&mut window), Some(vec![true, false]));
    click(&mut window, "3D");
    wait(&mut window, "the flat map", is_quiet);
    assert_eq!(left_out(&mut window), None);
    assert!(pixels_of(&mut window, CYAN) > 1000);
}

#[test]
fn labels_above_the_ground_stand_where_their_features_are_unless_it_hides_them_and_a_click_on_a_roof_names_it()
 {
    let (folder, path) = hills();
    // A roof raised over the hills, a point high above them and one deep under them.
    let file = folder.path().join("named.geojson");
    let ring = [
        (501_200.0, 4_982_300.0),
        (501_800.0, 4_982_300.0),
        (501_800.0, 4_981_700.0),
        (501_200.0, 4_981_700.0),
        (501_200.0, 4_982_300.0),
    ];
    let ring: Vec<String> = (ring.iter())
        .map(|(x, y)| format!("[{x}, {y}, 0]"))
        .collect();
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let point = |name: &str, (x, y, z): (f64, f64, f64)| {
        format!(
            r#"{{"type": "Feature", "properties": {{"name": "{name}"}}, "geometry": {{"type": "Point", "coordinates": [{x}, {y}, {z}]}}}}"#
        )
    };
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [
            {{"type": "Feature", "properties": {{"name": "roof"}}, "geometry": {{"type": "Polygon", "coordinates": [[{}]]}}}},
            {}, {}
        ]}}"#,
        ring.join(", "),
        point("high", (502_400.0, 4_981_400.0, 400.0)),
        point("deep", (501_000.0, 4_982_000.0, -100.0)),
    );
    fs::write(&file, text).unwrap();
    let mut window = in_3d(
        &[&path, &file],
        crate::app::scene3d::card(),
        [1000.0, 733.0],
    );
    let layer = app(&mut window).map.layers()[0].id();
    let context = window.ctx.clone();
    let LayerData::Vector(vector) = &app(&mut window).map.layer(layer).unwrap().data else {
        panic!("not a vector");
    };
    let mut style = vector.style.clone();
    style.label = Some(geotiffy_core::Label::new(geotiffy_core::Quantity::Column(
        "name".to_string(),
    )));
    style.in_3d = geotiffy_core::In3d::Raised(geotiffy_core::Raise::By(50.0));
    app(&mut window).change_vector_style(layer, style, &context);
    wait(&mut window, "the shapes", is_quiet);
    window.run_steps(2);

    let canvas = app(&mut window).here.canvas;
    let shown = app(&mut window)
        .here
        .scene
        .as_ref()
        .unwrap()
        .labels_shown
        .clone();
    let names: Vec<&str> = shown.iter().map(|(text, _)| text.as_str()).collect();
    assert!(
        names.contains(&"roof") && names.contains(&"high"),
        "{names:?}"
    );
    // The deep point lies in the window, but the hills are in front of it.
    let ground = app(&mut window)
        .here
        .scene
        .as_ref()
        .unwrap()
        .in_sight
        .clone()
        .unwrap();
    let deep = ground.to_window(canvas, (501_000.0, 4_982_000.0), -100.0);
    assert!(deep.is_some_and(|deep| canvas.contains(deep)), "{deep:?}");
    assert!(!names.contains(&"deep"), "{names:?}");
    // Each stands where its feature is drawn.
    let high = ground
        .to_window(canvas, (502_400.0, 4_981_400.0), 400.0)
        .unwrap();
    let (_, at) = shown.iter().find(|(text, _)| text == "high").unwrap();
    assert!(at.distance(high) < 1.0, "{at:?} {high:?}");

    // A picture saved of the view has the labels too, in black letters to the right of the point, as the window shows them.
    let rendered = window.render().unwrap();
    let scale = rendered.width() as f32 / 1000.0;
    let (pixels, (width, _), _, _) = save_3d(&mut window, &folder.path().join("labels.png"));
    let beside = |is_dark: &dyn Fn(f32, f32) -> bool| {
        let (x, y) = (at.x - canvas.min.x, at.y - canvas.min.y);
        let columns = ((x + 4.0) * scale) as usize..((x + 40.0) * scale) as usize;
        let rows = ((y - 8.0) * scale) as usize..((y + 8.0) * scale) as usize;
        (rows.flat_map(|row| columns.clone().map(move |column| (column, row))))
            .filter(|&(column, row)| is_dark(column as f32, row as f32))
            .count()
    };
    let saved = beside(&|column, row| {
        let start = (row as usize * width as usize + column as usize) * 4;
        pixels[start..start + 3].iter().all(|&part| part < 60)
    });
    let seen = beside(&|column, row| {
        let left = (canvas.min.x * scale) as u32;
        let top = (canvas.min.y * scale) as u32;
        let pixel = rendered.get_pixel(left + column as u32, top + row as u32).0;
        pixel[..3].iter().all(|&part| part < 60)
    });
    assert!(saved > 10 && seen > 10, "{saved} {seen}");

    // A click on the roof names the place on the roof, not the ground behind it.
    let (_, roof) = *shown.iter().find(|(text, _)| text == "roof").unwrap();
    let behind = ground_at(&mut window, roof);
    click_at(&mut window, roof);
    wait(&mut window, "the values", is_quiet);
    let place = app(&mut window).identified.as_ref().unwrap().place();
    let from_middle = |(x, y): (f64, f64)| (x - 501_500.0).hypot(y - 4_982_000.0);
    assert!(from_middle(place) < 5.0, "{place:?}");
    assert!(from_middle(behind) > 15.0, "{behind:?}");
    let identified = app(&mut window).identified.as_ref().unwrap();
    let found: Vec<usize> = (identified.features().iter())
        .map(|found| found.features.len())
        .collect();
    assert_eq!(found, [1]);
}

#[test]
fn a_layer_with_more_than_the_3d_view_takes_lies_on_the_ground_and_says_so() {
    let (folder, path) = hills();
    // A line 300 up across the hills, in 20 pieces.
    let file = folder.path().join("long.geojson");
    let corners: Vec<String> = (0..=20)
        .map(|step| format!("[{}, 4982000, 300]", 500_500 + step * 100))
        .collect();
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [
            {{"type": "Feature", "properties": {{}}, "geometry": {{"type": "LineString", "coordinates": [{}]}}}}
        ]}}"#,
        corners.join(", ")
    );
    fs::write(&file, text).unwrap();
    let mut window = in_3d(
        &[&path, &file],
        crate::app::scene3d::card(),
        [1000.0, 733.0],
    );
    let layer = app(&mut window).map.layers()[0].id();
    let left_out = |window: &mut Window| app(window).vectors[&layer].left_out[0].clone();
    assert!(left_out(&mut window).is_some());
    assert!(
        window
            .query_by_label_contains("lies on the ground")
            .is_none()
    );

    // Drawn anew with room for fewer pieces than it has.
    app(&mut window).here.scene.as_mut().unwrap().most_lifted = 10;
    let context = window.ctx.clone();
    let LayerData::Vector(vector) = &app(&mut window).map.layer(layer).unwrap().data else {
        panic!("not a vector");
    };
    let mut style = vector.style.clone();
    style.colour = [0, 0, 255];
    app(&mut window).change_vector_style(layer, style, &context);
    wait(&mut window, "the shapes", is_quiet);
    window.run_steps(2);
    window.get_by_label_contains("long lies on the ground, since");
    window.get_by_label_contains("more corners than the 3D view takes of a layer, 10");
    assert!(left_out(&mut window).is_none());
    assert!(shapes_on_card(&mut window, layer).is_empty());
}

/// A route across the hills, 700 up and counted as `mode` says, with a takeoff point 100 above the ellipsoid.
pub(super) fn write_mission(path: &Path, mode: &str) {
    let places = [(3.012, 44.991), (3.026, 44.991)].map(|(x, y)| {
        format!(
            "<Placemark><Point><coordinates>{x},{y}</coordinates></Point>\
             <wpml:executeHeight>700</wpml:executeHeight></Placemark>"
        )
    });
    let whole = format!(
        "<kml xmlns:wpml=\"http://www.dji.com/wpmz/1.0.6\"><Document><wpml:missionConfig>\
         <wpml:takeOffRefPoint>44.991,3.012,100</wpml:takeOffRefPoint>\
         <wpml:takeOffRefPointAGLHeight>0</wpml:takeOffRefPointAGLHeight></wpml:missionConfig><Folder>\
         <wpml:executeHeightMode>{mode}</wpml:executeHeightMode>{}</Folder></Document></kml>",
        places.concat()
    );
    test_files::write_zip(path, &[("wpmz/waylines.wpml", whole.as_bytes())]);
}

/// The hills in 3D with the routes and the waypoints of a mission.
pub(super) fn mission_in_3d(mode: &str) -> (TempDir, Window) {
    let (folder, mut window) = hills_in_3d();
    let file = folder.path().join("flight.kmz");
    write_mission(&file, mode);
    app(&mut window).waiting.push_back(file);
    wait(&mut window, "the dialog", |app| {
        app.waiting.is_empty() && is_quiet(app)
    });
    window.get_by_label("Layers of a DJI mission file");
    window.get_by_label("Takeoff point").click();
    window.run_steps(2);
    click(&mut window, "Add 2 layers");
    wait(&mut window, "the mission", is_quiet);
    window.run_steps(2);
    (folder, window)
}

/// The lowest height that the top layer is drawn at in 3D.
fn lowest_drawn(window: &mut Window) -> Option<f64> {
    let scene = app(window).here.scene.as_ref().unwrap();
    let drawn = scene.lifted_shapes().pop()?;
    drawn.heights.map(|range| range.0)
}

#[test]
fn a_mission_over_a_surface_of_unknown_heights_asks_what_they_count_from_and_keeps_the_answer() {
    let (_folder, mut window) = mission_in_3d("WGS84");
    window.get_by_label_contains("since nothing says what the heights of the ground count from");
    window.get_by_label_contains("Say it at \"The ground counts from:\"");
    assert_eq!(lowest_drawn(&mut window), None);

    choose(
        &mut window,
        "The ground counts from:",
        "Above the ellipsoid",
    );
    wait(&mut window, "the shapes", is_quiet);
    window.run_steps(2);
    assert_eq!(lowest_drawn(&mut window), Some(700.0));
    assert!(
        window
            .query_by_label_contains("since nothing says")
            .is_none()
    );
    // It can still be changed.
    choose(
        &mut window,
        "The ground counts from:",
        "EGM2008 height (EGM2008): World",
    );
    wait(&mut window, "the shapes", is_quiet);
    let sea = geotiffy_core::geoid_height(3.012, 44.991).unwrap();
    let lowest = lowest_drawn(&mut window).unwrap();
    assert!((lowest - (700.0 - sea)).abs() < 0.1, "{lowest}, {sea}");
    // The answer belongs to the layer, so that the 3D view knows it when it is opened again.
    click(&mut window, "3D");
    window.run_steps(2);
    click(&mut window, "3D");
    wait(&mut window, "the shapes", is_quiet);
    window.run_steps(2);
    assert_eq!(lowest_drawn(&mut window), Some(lowest));
}

#[test]
fn a_mission_above_its_takeoff_point_says_what_it_assumes() {
    let (_folder, mut window) = mission_in_3d("relativeToStartPoint");
    choose(
        &mut window,
        "The ground counts from:",
        "Above the ellipsoid",
    );
    wait(&mut window, "the shapes", is_quiet);
    window.run_steps(2);
    assert_eq!(lowest_drawn(&mut window), Some(800.0));
    window.get_by_label("Assumes takeoff at the planned point: Waypoints, Routes");
}

#[test]
fn a_mission_above_the_ground_needs_no_answer() {
    let (_folder, mut window) = mission_in_3d("realTimeFollowSurface");
    assert!(lowest_drawn(&mut window).unwrap() > 700.0);
    assert!(
        window
            .query_by_label_contains("The ground counts from:")
            .is_none()
    );
}

/// The time of a frame on the graphics card at 1200 x 800, turning around each file in GEOTIFFY_3D_FRAMES (separated by `;`):
/// the frame of the window, which works out the tiles in sight and picks, and the drawing, which here includes reading the
/// picture back from the card.
#[test]
#[ignore = "a measurement, run by hand"]
fn frame_times() {
    let files = std::env::var("GEOTIFFY_3D_FRAMES").expect("GEOTIFFY_3D_FRAMES names the files");
    for file in files.split(';') {
        let state = crate::app::scene3d::card_of(false);
        let adapter = state.adapter.get_info().name;
        let mut window = in_3d(&[Path::new(file)], state, [1200.0, 800.0]);
        window.get_by_label("Map").click();
        window.run_steps(2);
        let (mut frames, mut drawings) = (Vec::new(), Vec::new());
        for turn in 0..60 {
            // Turns a full circle, a little nearer each time, and lets the tiles of each view come in.
            window.key_press(if turn % 10 == 0 { Key::Plus } else { Key::Q });
            let start = Instant::now();
            window.step();
            frames.push(start.elapsed().as_secs_f64() * 1000.0);
            let start = Instant::now();
            window.render().unwrap();
            drawings.push(start.elapsed().as_secs_f64() * 1000.0);
            wait(&mut window, "tiles", is_quiet);
        }
        let middle = |times: &mut Vec<f64>| {
            times.sort_by(f64::total_cmp);
            (times[times.len() / 2], times[times.len() * 9 / 10])
        };
        let kept = app(&mut window).here.scene.as_ref().unwrap().kept_count();
        println!(
            "{file} on {adapter}: frame {:.1?} ms, drawing {:.1?} ms (median, 90%), {kept} tiles kept",
            middle(&mut frames),
            middle(&mut drawings)
        );
    }
}

#[test]
fn water_fills_the_hollow_clicked_on_the_ground_and_lies_over_it() {
    let (_folder, path) = file(|path| {
        test_files::write_surface(path, (40, 40), 1.0, |column, row| {
            let inside =
                |from: usize, to: usize| (from..to).contains(&column) && (from..to).contains(&row);
            match (column, row) {
                _ if inside(10, 30) => 0.0,
                _ if inside(9, 31) => 5.0,
                _ => 1.0,
            }
        })
    });
    let mut window = in_3d(&[&path], crate::app::scene3d::card(), [1000.0, 733.0]);
    let layer = app(&mut window).map.layers()[0].id();
    let bare = middle(&mut window);
    open_panel(&mut window, "map", "Analyse");
    choose(&mut window, "Tool:", "Fill with water");
    assert!(app(&mut window).here.scene.is_some());
    let at = app(&mut window).here.canvas.center() + vec2(0.0, 40.0);
    let place = ground_at(&mut window, at);
    click_at(&mut window, at);
    wait(&mut window, "the water", is_quiet);
    let filled = app(&mut window).analysing.summing.water().unwrap().clone();
    assert!(
        (filled.asked.place.0 - place.0).abs() < 1e-6
            && (filled.asked.place.1 - place.1).abs() < 1e-6
    );
    assert_eq!(filled.water.level, 5.0);
    // The card has the surface once it is drawn.
    assert_ne!(middle(&mut window), bare);
    let first = shapes_on_card(&mut window, layer);
    assert_eq!(first.len(), 1);

    // A new height takes the place of the old surface.
    let slider = window.get_by_role_and_label(egui::Role::Slider, "Water at:");
    slider.set_value_accesskit(2.0);
    window.run_steps(2);
    wait(&mut window, "the water", is_quiet);
    middle(&mut window);
    let second = shapes_on_card(&mut window, layer);
    assert!(second.len() == 1 && second != first, "{first:?} {second:?}");

    // Another tool takes it away.
    choose(&mut window, "Tool:", "Histogram");
    assert_eq!(middle(&mut window), bare);
    assert!(shapes_on_card(&mut window, layer).is_empty());
}

#[test]
fn what_an_eye_sees_lies_over_the_ground_where_it_is_clicked() {
    let (_folder, path) = file(|path| {
        // A wall away from the middle, where the picture is read.
        test_files::write_surface(path, (40, 40), 1.0, |column, _| match column {
            30 => 110.0,
            _ => 100.0,
        })
    });
    let mut window = in_3d(&[&path], crate::app::scene3d::card(), [1000.0, 733.0]);
    let layer = app(&mut window).map.layers()[0].id();
    let bare = middle(&mut window);
    open_panel(&mut window, "map", "Analyse");
    choose(&mut window, "Tool:", "Viewshed");
    let at = app(&mut window).here.canvas.center() + vec2(0.0, 40.0);
    let place = ground_at(&mut window, at);
    click_at(&mut window, at);
    wait(&mut window, "the viewshed", is_quiet);
    let looked = app(&mut window).analysing.viewing.looked().unwrap().clone();
    assert!(looked.is_fixed());
    assert!(
        (looked.asked.place.0 - place.0).abs() < 1e-6
            && (looked.asked.place.1 - place.1).abs() < 1e-6
    );
    // The card has the surface once it is drawn.
    assert_ne!(middle(&mut window), bare);
    let first = shapes_on_card(&mut window, layer);
    assert_eq!(first.len(), 1);

    // Another way of showing it takes the place of the old surface.
    choose(&mut window, "Show:", "How high a thing must be to be seen");
    middle(&mut window);
    let second = shapes_on_card(&mut window, layer);
    assert!(second.len() == 1 && second != first, "{first:?} {second:?}");

    // Another tool takes it away.
    choose(&mut window, "Tool:", "Histogram");
    assert_eq!(middle(&mut window), bare);
    assert!(shapes_on_card(&mut window, layer).is_empty());
}

#[test]
fn the_way_of_water_and_what_drains_to_a_place_are_asked_on_the_ground() {
    use crate::app::flowing::Answer;

    // A pool with a notch to the east, in ground that falls to the east.
    let (_folder, path) = file(|path| {
        test_files::write_surface(path, (40, 40), 1.0, |column, row| {
            let inside =
                |from: usize, to: usize| (from..to).contains(&column) && (from..to).contains(&row);
            let ground = 2.0 - column as f32 * 0.02;
            match (column, row) {
                _ if inside(10, 30) => 0.0,
                (30, 20) => 3.0,
                _ if inside(9, 31) => 5.0,
                _ => ground,
            }
        })
    });
    let mut window = in_3d(&[&path], crate::app::scene3d::card(), [1000.0, 733.0]);
    let layer = app(&mut window).map.layers()[0].id();
    open_panel(&mut window, "map", "Analyse");
    choose(&mut window, "Tool:", "Water flow");
    choose(&mut window, "Ask:", "What drains to here?");
    assert!(app(&mut window).here.scene.is_some());
    // The first click works out the flow, and finds what drains to the place under it.
    let at = app(&mut window).here.canvas.center() + vec2(0.0, 40.0);
    let place = ground_at(&mut window, at);
    click_at(&mut window, at);
    wait(&mut window, "the flow", is_quiet);
    assert!(app(&mut window).analysing.flowing.knows(layer, 1));
    let found = app(&mut window).analysing.flowing.found().unwrap().clone();
    assert!(found.asked.is_fixed());
    let Answer::DrainsTo { watershed, .. } = &found.answer else {
        panic!("not a watershed")
    };
    assert!(watershed.cells >= 1);
    assert!(app(&mut window).flow_shown().is_some());
    assert!(app(&mut window).here.scene.is_some());

    // The way of the water starts under the pointer on the ground.
    choose(&mut window, "Ask:", "Where does it flow?");
    window.hover_at(at);
    window.run_steps(3);
    wait(&mut window, "the way of the water", is_quiet);
    let found = app(&mut window).analysing.flowing.found().unwrap().clone();
    let Answer::Downhill(way) = &found.answer else {
        panic!("not the way of the water")
    };
    let start = way.line[0];
    assert!(
        (start.0 - place.0).abs() <= 0.5 && (start.1 - place.1).abs() <= 0.5,
        "{start:?} {place:?}"
    );
    assert_eq!(way.end, geotiffy_core::Outlet::Edge);
}

/// Drags with the first button from one point of the window to another, in a few steps.
fn drag_between(window: &mut Window, from: egui::Pos2, to: egui::Pos2) {
    window.run_steps(30);
    window.hover_at(from);
    window.step();
    window.drag_at(from);
    window.step();
    for step in 1..=5 {
        window.hover_at(from + (to - from) * (step as f32 / 5.0));
        window.step();
    }
    window.drop_at(to);
    window.run_steps(2);
}

/// The height of the hills at a place, as the file holds it.
fn height_of_hills(path: &Path, place: (f64, f64)) -> f64 {
    let raster = geotiffy_core::Raster::open(path).unwrap();
    let placed = geotiffy_core::PlacedRaster::new(raster, None).unwrap();
    placed.values_at_places(&[place], 1).unwrap().values[0].unwrap()
}

#[test]
fn a_corner_dragged_over_the_ground_of_the_3d_view_takes_its_height_there_and_new_corners_do_too() {
    let (folder, hills) = hills();
    let mut window = in_3d(&[&hills], crate::app::scene3d::card(), [1000.0, 733.0]);
    let first = app(&mut window).here.canvas.center();
    // A line on the hills below the middle and to the left, with heights of its own, where the map stays once the panel
    // "Edit" narrows it.
    let ends = [first + vec2(-200.0, 100.0), first + vec2(-100.0, 100.0)];
    let (west, east) = (
        ground_at(&mut window, ends[0]),
        ground_at(&mut window, ends[1]),
    );
    let path = folder.path().join("paths.geojson");
    let text = format!(
        r#"{{"type": "FeatureCollection", "crs": {{"type": "name", "properties": {{"name": "urn:ogc:def:crs:EPSG::32631"}}}},
        "features": [{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "LineString", "coordinates": [[{}, {}, 5.0], [{}, {}, 6.0]]}}}}]}}"#,
        west.0, west.1, east.0, east.1
    );
    fs::write(&path, text).unwrap();
    app(&mut window).waiting.push_back(path);
    wait(&mut window, "the line", is_quiet);
    let layer = app(&mut window).map.layers()[0].id();
    let context = window.ctx.clone();
    let LayerData::Vector(vector) = &app(&mut window).map.layer(layer).unwrap().data else {
        panic!("not a vector");
    };
    let mut style = vector.style.clone();
    style.in_3d = geotiffy_core::In3d::OnGround;
    app(&mut window).change_vector_style(layer, style, &context);
    open_panel(&mut window, "paths", "Edit");
    wait(&mut window, "the panel", is_quiet);
    click(&mut window, "Corners");
    window.run_steps(4);
    assert!(app(&mut window).here.scene.is_some(), "the 3D view ended");
    let canvas = app(&mut window).here.canvas;
    let at = |by: egui::Vec2| canvas.center() + by;

    // Selected with a click on the middle of the line, and its east end dragged down.
    let ground = app(&mut window)
        .here
        .scene
        .as_ref()
        .unwrap()
        .in_sight
        .clone()
        .unwrap();
    let on_ground = |place: (f64, f64)| {
        let height = ground.height_at(place).unwrap();
        ground.to_window(canvas, place, height).unwrap()
    };
    let middle = ((west.0 + east.0) / 2.0, (west.1 + east.1) / 2.0);
    click_at(&mut window, on_ground(middle));
    let selected = app(&mut window).vectors[&layer].selected.in_order();
    assert_eq!(selected, [0]);
    let target = camera(&mut window).target;
    let to = at(vec2(-30.0, 160.0));
    drag_between(&mut window, on_ground(east), to);
    wait(&mut window, "the corner moved", is_quiet);
    assert_eq!(camera(&mut window).target, target, "the camera moved");
    let line = &app(&mut window).vectors[&layer].features.shape_corners(0)[0].rings[0];
    let (moved, kept) = (line[1], line[0]);
    let dropped = ground_at(&mut window, to);
    assert!(
        (moved.x - dropped.0).hypot(moved.y - dropped.1) < 20.0,
        "{moved:?} {dropped:?}"
    );
    assert_eq!(moved.height, height_of_hills(&hills, (moved.x, moved.y)));
    assert_eq!(kept.height, 5.0);

    // A new line on the ground takes its heights.
    click(&mut window, "Add");
    for by in [vec2(80.0, 60.0), vec2(160.0, 120.0)] {
        click_at(&mut window, at(by));
    }
    window.key_press(Key::Enter);
    wait(&mut window, "the new line", is_quiet);
    let features = app(&mut window).vectors[&layer].features.clone();
    assert_eq!(features.len(), 2);
    for corner in &features.shape_corners(1)[0].rings[0] {
        assert_eq!(corner.height, height_of_hills(&hills, (corner.x, corner.y)));
    }
    // The tool stays chosen from the flat map into the 3D view.
    click(&mut window, "3D");
    assert!(app(&mut window).here.scene.is_none());
    click(&mut window, "3D");
    window.run_steps(4);
    let tool = app(&mut window).editing.shapes.tool;
    assert_eq!(tool, Some(crate::app::editing::shapes::Tool::Add));
}

#[test]
fn a_map_beside_a_3d_view_follows_it_both_ways_and_marks_its_camera() {
    let (_folder, mut window) = hills_in_3d();
    click(&mut window, "Split");
    click(&mut window, "Beside");
    window.run_steps(4);
    // The copy is in 3D too, with the same camera. Its height follows the ground as each view has read it.
    let copied = (app(&mut window).second.as_ref())
        .and_then(|second| Some(second.other.scene.as_ref()?.camera));
    let without_height = |camera: geotiffy_core::Camera| geotiffy_core::Camera {
        height: 0.0,
        ..camera
    };
    assert_eq!(
        copied.map(without_height),
        Some(without_height(camera(&mut window)))
    );
    // The view in use becomes a map, and the views follow each other.
    click(&mut window, "3D");
    assert!(app(&mut window).here.scene.is_none());
    window
        .get_all_by_label("Follow the other view")
        .next()
        .unwrap()
        .click();
    window.run_steps(4);
    let other_place = |window: &mut Window| app(window).second.as_ref().unwrap().other.canvas;
    let map_place = app(&mut window).here.canvas;

    // A drag in the 3D view moves where it looks, and the map has its middle there.
    let before = copied.unwrap().target;
    let from = other_place(&mut window).center();
    drag_at(&mut window, from, PointerButton::Primary, vec2(80.0, 40.0));
    let app_now = app(&mut window);
    assert_eq!(app_now.here.number, 1);
    let target = app_now.here.scene.as_ref().unwrap().camera.target;
    assert_ne!(target, before);
    let map = app_now.second.as_ref().unwrap().other.view.unwrap();
    assert_eq!(map.centre, target);

    // A drag on the map moves where the 3D view looks, and the map marks its camera, behind the place it looks at.
    drag_at(
        &mut window,
        map_place.center(),
        PointerButton::Primary,
        vec2(-50.0, 0.0),
    );
    let app_now = app(&mut window);
    assert_eq!(app_now.here.number, 0);
    let centre = app_now.here.view.unwrap().centre;
    let scene = app_now
        .second
        .as_ref()
        .unwrap()
        .other
        .scene
        .as_ref()
        .unwrap();
    assert_eq!(scene.camera.target, centre);
    let (eye, looked_at) = app_now.camera_of_other().unwrap();
    assert_eq!(looked_at, centre);
    // Seen from the south, tilted: the eye is south of the place.
    assert!(eye.1 < centre.1 - 1.0, "{eye:?} {centre:?}");
}

/// Drags from a place of the window by `by`, in steps, with a button.
fn drag_at(window: &mut Window, from: egui::Pos2, button: PointerButton, by: egui::Vec2) {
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

#[test]
fn a_page_to_print_of_a_map_in_3d_has_no_scale_and_one_of_a_layer_has() {
    let (_folder, mut window) = hills_in_3d();
    from_menu(&mut window, "Jobs", TO_PRINT);
    click(&mut window, "Go on");
    click(&mut window, "Step 3: The paper");
    window.get_by_label("The map is seen in 3D, which has no scale.");
    click(&mut window, "Go on");
    let layout = page_in_layouts(&mut window);
    assert_eq!(map_of(&layout).place, MapPlace::View(1));
    assert!(
        !layout
            .items
            .iter()
            .any(|it| it.content.kind() == "scale bar")
    );
    back_to_the_job(&mut window);
    click(&mut window, "Step 1: What it shows");
    click(&mut window, "All of map");
    let layout = page_in_layouts(&mut window);
    assert!(is_all_of_the_hills(&map_of(&layout)));
    assert!(map_of(&layout).scale.is_some());
}
