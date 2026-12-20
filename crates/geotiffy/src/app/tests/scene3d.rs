use eframe::egui::{Event, Key, MouseWheelSource, MouseWheelUnit, PointerButton, TouchPhase};
use egui_kittest::wgpu::WgpuTestRenderer;

use super::*;

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

/// The hills, offered in 3D, in a window drawn on a graphics card, and shown in 3D once their tiles are in.
fn hills_in_3d() -> (TempDir, Window) {
    let (folder, path) = hills();
    let state = crate::app::scene3d::card();
    let on_card = crate::app::scene3d::install(&state);
    let mut window = Harness::builder()
        .with_size([1000.0, 700.0])
        .with_step_dt(1.0 / 60.0)
        .renderer(WgpuTestRenderer::from_render_state(state))
        .build_ui_state(
            |ui, app: &mut Option<App>| {
                let context = ui.ctx().clone();
                app.get_or_insert_with(|| App::new(&context)).show(ui, None);
            },
            None,
        );
    window.step();
    app(&mut window).offers_3d = true;
    app(&mut window).scene_card = Some(on_card);
    app(&mut window).waiting.push_back(path);
    wait(&mut window, "the file", is_quiet);
    click(&mut window, "3D");
    wait(&mut window, "tiles with heights", |app| {
        app.scene.as_ref().is_some_and(|scene| scene.has_tiles()) && is_quiet(app)
    });
    (folder, window)
}

fn camera(window: &mut Window) -> geotiffy_core::Camera {
    app(window).scene.as_ref().unwrap().camera
}

/// Drags from the middle of the map by `by`, in steps, with a button.
fn drag(window: &mut Window, button: PointerButton, by: egui::Vec2) {
    let middle = app(window).canvas.center();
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
fn the_3d_button_is_there_only_when_offered() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    assert!(window.query_by_label("3D").is_none());
    app(&mut window).offers_3d = true;
    window.run_steps(2);
    assert!(!window.get_by_label("3D").accesskit_node().is_disabled());
}

#[test]
fn the_scene_shows_the_heights_under_a_sky_and_says_how_high_the_pointer_is() {
    let (_folder, mut window) = hills_in_3d();
    let canvas = app(&mut window).canvas;
    let picture = window.render().unwrap();
    let scale = picture.width() as f32 / 1000.0;
    let pixel = |at: egui::Pos2| *picture.get_pixel((at.x * scale) as u32, (at.y * scale) as u32);
    // Below the horizon, beyond the hills: the grey of the sky shader.
    let sky = pixel(canvas.left_top() + vec2(20.0, 80.0));
    assert!(
        sky.0[0].abs_diff(133) < 4 && sky.0[2].abs_diff(148) < 4,
        "{sky:?}"
    );
    assert!(pixel(canvas.center()) != sky);
    window.hover_at(canvas.center());
    window.run_steps(2);
    let ((x, y), height) = app(&mut window).scene.as_ref().unwrap().pointed.unwrap();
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
    let middle = app(&mut window).canvas.center();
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

    // Hidden, the layer leaves 3D, and the map shows it again.
    let layer = app(&mut window).map.layers()[0].id();
    app(&mut window).map.layer_mut(layer).unwrap().is_visible = false;
    window.run_steps(2);
    assert!(app(&mut window).scene.is_none());
    app(&mut window).map.layer_mut(layer).unwrap().is_visible = true;
    click(&mut window, "3D");
    assert!(app(&mut window).scene.is_some());
    click(&mut window, "3D");
    assert!(app(&mut window).scene.is_none());
}
