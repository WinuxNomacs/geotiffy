use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::{Instant, SystemTime};

use eframe::egui::{Modifiers, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use tempfile::TempDir;

use geotiffy_core::Colours;

use super::file_layers::ChosenFile;
use super::panels::Place;
use super::*;

mod analysing;
mod basemaps;
mod bookmarks;
mod choosing;
mod clearing;
mod comparing;
mod contours;
mod decorations;
mod densities;
mod designer;
mod editing;
mod every_stop;
mod exporting;
mod file_layers;
mod finding_photos;
mod findings;
mod ground;
mod groups;
mod guide;
mod heights;
mod indices;
mod interpolating;
mod keyboard;
mod layouts;
mod live;
mod map;
mod map_tiles;
mod packing;
mod projects;
mod scene3d;
mod settings;
mod shading;
mod shape_tools;
mod shapes;
mod standing;
mod styling;
mod table;
mod tables;
mod themes;
mod tile_folders;
mod tool_list;
mod units;
mod vectors;
mod views;
mod whole_map;

/// The app is made in the first frame, since its threads need the context of the window.
type Window = Harness<'static, Option<App>>;

/// Two widgets with one ID share their state, such as whether a list is open. egui warns of it on the window, by itself only in
/// debug builds, with a symbol that its font lacks, and the harness panics at that: "No glyph for" U+1F525 is an ID clash.
fn stop_at_id_clashes(context: &egui::Context) {
    context.options_mut(|options| options.warn_on_id_clash = true);
}

fn window() -> Window {
    let mut window = Harness::builder()
        .with_size([1000.0, 733.0])
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, app: &mut Option<App>| {
                let context = ui.ctx().clone();
                stop_at_id_clashes(&context);
                app.get_or_insert_with(|| App::new(&context)).show(ui, None);
            },
            None,
        );
    window.step();
    // No test reaches a real service, also when it forgets to name one of its own.
    for service in &mut app(&mut window).basemaps.listed {
        service.url = "http://127.0.0.1:9/{z}/{x}/{y}.png".into();
    }
    window
}

fn app(window: &mut Window) -> &mut App {
    window.state_mut().as_mut().unwrap()
}

/// Runs the window until something has come about.
fn wait(window: &mut Window, what: &str, is_done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        window.step();
        if is_done(window.state().as_ref().unwrap()) {
            window.step();
            return;
        }
        assert!(Instant::now() < deadline, "still waiting for {what}");
        thread::sleep(Duration::from_millis(15));
    }
}

/// Waits until overviews are being built, which then goes on until it is stopped.
fn hold_overviews(window: &mut Window) {
    wait(window, "the first overviews", |app| app.building.is_some());
    app(window).building.as_ref().unwrap().progress.hold();
}

fn is_quiet(app: &App) -> bool {
    app.opening.is_none()
        && app.opening_vector.is_none()
        // The dialog of a table waits for an answer.
        && app.reading_table.is_none()
        && app.listing_layers.is_none()
        && app.layers_waiting.is_empty()
        && app.vector_jobs.is_empty()
        && app.waiting.is_empty()
        && app.together.is_empty()
        // The question about tiles waits for an answer.
        && app.fitting.is_none()
        && app.reloading.is_empty()
        && app.making_live.is_empty()
        && app.follows_sources()
        && app.moving.is_none()
        && app.building.is_none()
        && app.to_build.is_empty()
        && app.reader.is_idle()
        && app.here.labels.is_idle()
        && app.saving.is_none()
        && app.picturing.is_none()
        && app.finding.is_none()
        && app.asking_findings.is_none()
        && !app.findings.is_busy_with_photos()
        && app.findings.has_read_photos()
        && app.to_find.is_empty()
        && !app.styling.histograms.is_counting()
        && !app.styling.limits.is_measuring()
        && app.saving_files.is_empty()
        && app.writing_depths.is_empty()
        && app.fetching_styles.is_empty()
        && app.fetching_looks.is_empty()
        && app.choosing_polygons.is_none()
        && app.reading_polygons.is_empty()
        && app.loading_table.is_none()
        && app.editing.is_idle()
        && app.exporting.making.is_idle()
        && app.analysing.is_idle()
        && app.guide.is_idle()
        && app.table.is_idle()
        && !(app.vectors.values()).any(|shown| shown.edits.as_ref().is_some_and(|edits| edits.is_working()))
        // A question about what a file does not keep waits for an answer.
        && app.making_layer.is_none()
        && app.saving_outlines.is_none()
        && app.saving_features.as_ref().is_none_or(|saving| saving.is_asking_user())
        && !app.identified.as_ref().is_some_and(Identified::is_waiting)
        && app.loading_project.is_none()
        && app.project_layers.is_empty()
        && app.waiting_live.is_empty()
        && app.saving_project.is_none()
        && app.finding_file.is_none()
        && app.basemaps.is_idle()
        && app.whole_map.is_idle()
        && app.map_tiles.is_quiet()
        && app.packing.is_quiet()
        && app.designer.is_idle()
        && !app.here.scene.as_ref().is_some_and(|scene| scene.is_lifting())
        && app.second.as_ref().is_none_or(|second| {
            second.other.labels.is_idle() && !second.other.scene.as_ref().is_some_and(|scene| scene.is_lifting())
        })
        // A project waits for an answer, or for nothing.
        && (app.next_project.is_none() || app.question.is_some() || app.project_question.is_some()
            || app.next_project.as_ref().is_some_and(|next| next.is_asking))
}

fn open(files: &[&Path]) -> Window {
    let mut window = window();
    let files = files.iter().map(|file| file.to_path_buf());
    app(&mut window).waiting.extend(files);
    wait(&mut window, "the files", is_quiet);
    window
}

/// GeoJSON of squares on the hills in their coordinate system, each named in the column "field", from the column and row of its
/// top left corner and its side in pixels, and a point, which has no inside.
fn write_fields(path: &Path, squares: &[(&str, f64, f64, f64)]) {
    let at = |column: f64, row: f64| {
        format!(
            "[{}, {}]",
            500_000.0 + column * 10.0,
            4_983_000.0 - row * 10.0
        )
    };
    let mut features: Vec<String> = (squares.iter())
        .map(|(name, column, row, side)| {
            let (west, east, north, south) = (*column, column + side, *row, row + side);
            let corners = [at(west, north), at(east, north), at(east, south), at(west, south), at(west, north)];
            format!(
                r#"{{"type": "Feature", "properties": {{"field": "{name}"}}, "geometry": {{"type": "Polygon", "coordinates": [[{}]]}}}}"#,
                corners.join(", ")
            )
        })
        .collect();
    let well = at(5.0, 5.0);
    features.push(format!(
        r#"{{"type": "Feature", "properties": {{"field": "well"}}, "geometry": {{"type": "Point", "coordinates": {well}}}}}"#
    ));
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [{}]}}"#,
        features.join(", ")
    );
    fs::write(path, text).unwrap();
}

fn file(write: impl FnOnce(&Path)) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("map.tif");
    write(&path);
    (folder, path)
}

fn names(folder: &TempDir) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn layers(window: &mut Window) -> Vec<String> {
    let layers = app(window).map.layers().iter();
    layers.map(|layer| layer.name.clone()).collect()
}

fn click(window: &mut Window, label: &str) {
    // A button below the bottom of a panel that scrolls takes no click until it is scrolled to,
    // as for a person, and the scroll takes a few frames.
    window.get_by_label(label).scroll_to_me();
    window.run_steps(4);
    window.get_by_label(label).click();
    // A menu shows only in the frame after the one it is measured in.
    window.run_steps(4);
}

/// Opens a panel for a layer by its button in the panel "Layers": "Style", "Analyse", "Edit", "Export", "Make a file" or "Table".
fn open_panel(window: &mut Window, layer: &str, panel: &str) {
    click(window, &format!("Layer {layer}"));
    click(window, &format!("{panel} of {layer}"));
}

/// Presses an entry in a menu of the toolbar. The title of a panel can say the same.
fn from_menu(window: &mut Window, menu: &str, entry: &str) {
    click(window, menu);
    let entries = window.query_all_by_role_and_label(egui::Role::Button, entry);
    entries.last().unwrap().click();
    window.run_steps(4);
}

fn choose_background(window: &mut Window, background: &str) {
    from_menu(window, "View", "Background");
    click(window, background);
    // The menu stays open, to try others.
    window.key_press(egui::Key::Escape);
    window.run_steps(4);
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("the app reads files by their path".into())
    }
}

/// Clicks on the map, so many points to the right of its middle and below it. A pause keeps it from being a double-click.
fn click_map(window: &mut Window, x: f32, y: f32) -> (f64, f64) {
    window.run_steps(30);
    let place = app(window).here.canvas.center() + vec2(x, y);
    window.hover_at(place);
    window.step();
    window.drag_at(place);
    window.step();
    window.drop_at(place);
    window.run_steps(2);
    let app = app(window);
    app.here.view.unwrap().to_map(app.here.canvas, place)
}

fn style(window: &mut Window, place: usize) -> Style {
    let app = app(window);
    let layer = app.map.layers()[place].id();
    app.style(layer).unwrap().clone()
}

fn range(window: &mut Window, channel: usize) -> (f64, f64) {
    let range = style(window, 0).channels()[channel].range.unwrap();
    (range.low(), range.high())
}

/// Opens the list behind a label and chooses from it.
fn choose(window: &mut Window, list: &str, entry: &str) {
    let list = window.get_by_role_and_label(egui::Role::ComboBox, list);
    list.click();
    window.run_steps(4);
    // A long list scrolls.
    window
        .get_by_role_and_label(egui::Role::Button, entry)
        .scroll_to_me();
    window.run_steps(4);
    window
        .get_by_role_and_label(egui::Role::Button, entry)
        .click();
    window.run_steps(2);
    wait(window, "the style", is_quiet);
}

/// The colour of the top layer in the middle of the map.
fn colour(window: &mut Window) -> [u8; 4] {
    let order = app(window).order(1.0).unwrap();
    let part = order.layers.last().unwrap();
    let saving::Content::Raster(file, style, _) = &part.content else {
        panic!("not a raster")
    };
    let raster = file.open_to_draw().unwrap();
    let raster = geotiffy_core::PlacedRaster::new(raster, order.map.as_ref()).unwrap();
    let (width, height) = (order.width, order.height);
    let drawing = raster.draw(style, order.area, width, height).unwrap();
    drawing.picture.rgba.as_chunks().0[height / 2 * width + width / 2]
}

fn classes(window: &mut Window) -> geotiffy_core::Classes {
    match style(window, 0).colours {
        Colours::Classes(classes) => classes,
        other => panic!("{other:?}"),
    }
}

fn values(window: &mut Window) -> geotiffy_core::UniqueValues {
    match style(window, 0).colours {
        Colours::Values(values) => values,
        other => panic!("{other:?}"),
    }
}

/// Types into a field that shows a number until it is clicked.
fn type_number(window: &mut Window, label: &str, text: &str) {
    window
        .get_by_role_and_label(egui::Role::SpinButton, label)
        .click();
    window.run_steps(2);
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.event(egui::Event::Text(text.into()));
    window.step();
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(window, "the style", is_quiet);
}

/// Presses the button of the panel, with the file that the user would choose in the dialog.
fn export(window: &mut Window, result: &Path) {
    make(window, Maker::Export, result);
}

fn make(window: &mut Window, maker: Maker, result: &Path) {
    let button = window.get_by_label(match maker {
        Maker::Export => "Export to a file",
        Maker::Analysis => "Write to a file",
    });
    assert!(!button.accesskit_node().is_disabled());
    let context = window.ctx.clone();
    let order = app(window).order_for(maker).unwrap();
    let result = result.to_owned();
    app(window).write(maker, order, &context, move || Ok(Some(result)));
    wait(window, "the new file", is_quiet);
}

fn write_in(window: &mut Window, label: &str, text: &str) {
    let field = |window: &Window| {
        window
            .get_by_role_and_label(egui::Role::TextInput, label)
            .focus()
    };
    field(window);
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    window
        .get_by_role_and_label(egui::Role::TextInput, label)
        .type_text(text);
    window.step();
    window.key_press(Key::Enter);
    window.run_steps(2);
    wait(window, "what will be made", is_quiet);
}

fn info(path: &Path) -> geotiffy_core::RasterInfo {
    geotiffy_core::Raster::open(path).unwrap().info().clone()
}

/// Opens the panel with two layers: `below`, all 10, and `above`, all 20 but for a column of 0, which means no data.
fn open_two_for_export() -> (TempDir, Window) {
    let folder = tempfile::tempdir().unwrap();
    let files = [("below.tif", 10), ("above.tif", 20)].map(|(name, value)| {
        let path = folder.path().join(name);
        let size = (30, 20, 1);
        test_files::write_bytes(&path, size, (500_000.0, 4_983_000.0), 10.0, |x, _, _| {
            if x == 3 && value == 20 { 0 } else { value }
        });
        test_files::set_nodata(&path, 0.0);
        path
    });
    let mut window = open(&[&files[0], &files[1]]);
    assert_eq!(layers(&mut window), ["above", "below"]);
    open_panel(&mut window, "above", "Export");
    wait(&mut window, "what will be made", is_quiet);
    (folder, window)
}

/// The values of the third, fourth and fifth pixel of the first row.
fn three_pixels(path: &Path, band: usize) -> Vec<f64> {
    let place = geotiffy_core::Window {
        x: 2,
        y: 0,
        width: 3,
        height: 1,
    };
    let raster = geotiffy_core::Raster::open(path).unwrap();
    raster.read(band, place, 3, 1).unwrap()
}

/// Opens the panel to look into the values of a layer.
fn analyse(window: &mut Window, layer: &str) {
    open_panel(window, layer, "Analyse");
    wait(window, "the chart", is_quiet);
}

/// What the button of the panel would save, saved without a dialog.
fn save_chart(window: &mut Window, result: &Path) -> String {
    let button = window.get_by_label("Save as CSV");
    assert!(!button.accesskit_node().is_disabled());
    let context = window.ctx.clone();
    let app_now = app(window);
    let rasters = candidates(&app_now.map, &app_now.shown, app_now.ground.layer());
    let Some(Action::SaveTable { table, sources, .. }) = app_now.analysing.table(&rasters) else {
        panic!("there is nothing to save");
    };
    let chosen = result.to_owned();
    app(window).write_table(*table, sources, &context, move || Ok(Some(chosen)));
    wait(window, "the table", is_quiet);
    fs::read_to_string(result).unwrap()
}

/// The stored values of the first band.
fn stored(path: &Path) -> Vec<f64> {
    let raster = geotiffy_core::Raster::open(path).unwrap();
    let (width, height) = (raster.info().width, raster.info().height);
    let whole = geotiffy_core::Window {
        x: 0,
        y: 0,
        width,
        height,
    };
    raster.read(1, whole, width, height).unwrap()
}

fn is_enabled(window: &Window, button: &str) -> bool {
    let button = window.get_by_role_and_label(egui::Role::Button, button);
    !button.accesskit_node().is_disabled()
}
