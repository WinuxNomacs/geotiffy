use std::collections::{BTreeMap, HashMap};

use super::super::background::{self, Background};
use super::super::basemaps::KeptService;
use super::super::open_dialog::Folders;
use super::super::settings::{KEY, MOST_RECENT, Settings, Side, problem_with};
use super::*;

/// Keeps settings as eframe does, without a file.
#[derive(Default)]
struct Memory(HashMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.into(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

fn restart(storage: &Memory) -> Window {
    let mut window = window();
    let settings = eframe::get_value(storage, KEY).unwrap_or_default();
    app(&mut window).use_settings(settings);
    window.step();
    window
}

#[test]
fn settings_are_kept_between_runs_and_what_makes_no_sense_in_them_is_left_out() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = window();
    let app_now = app(&mut window);
    app_now.panels[1].place = Place::Right;
    app_now.panels[0].place = Place::Floating(pos2(40.0, 60.0));
    let chosen = folder.path().join("maps").join("hills.tif");
    app_now.folders = Folders::new(BTreeMap::from([(
        "Open files".into(),
        folder.path().to_owned(),
    )]));
    app_now.opened(&chosen);
    let mut storage = Memory::default();
    eframe::App::save(app(&mut window), &mut storage);

    let mut window = restart(&storage);
    let settings = app(&mut window).settings();
    assert_eq!(settings.panels["Layers"], Side::Floating(40.0, 60.0));
    assert_eq!(settings.panels["Results"], Side::Right);
    assert_eq!(settings.panels["Style"], Side::Right);
    assert_eq!(settings.recent, [std::path::absolute(&chosen).unwrap()]);
    assert_eq!(settings.folders["Open files"], folder.path());

    let nonsense = Settings {
        panels: BTreeMap::from([
            ("Layers".into(), Side::Floating(f32::NAN, 0.0)),
            ("Results".into(), Side::Floating(-5e9, 5e9)),
            ("Unknown".into(), Side::Left),
        ]),
        recent: [PathBuf::from("relative.tif")]
            .into_iter()
            .chain((0..20).map(|number| folder.path().join(format!("{number}.tif"))))
            .collect(),
        folders: BTreeMap::from([("Open files".into(), PathBuf::from("relative"))]),
        basemaps: vec!["openstreetmap".into(), "unknown".into()],
        services: ["https://a.org/{z}/{x}/{y}.png", "file:///{z}/{x}/{y}.png"]
            .map(|address| KeptService {
                name: "Mine".into(),
                address: address.into(),
                finest_level: 19,
                credit: String::new(),
            })
            .to_vec(),
        background: "aurora".into(),
        background_colour: "#123456".into(),
        record: true,
        units: "furlongs".into(),
    };
    eframe::set_value(&mut storage, KEY, &nonsense);
    let mut window = restart(&storage);
    let settings = app(&mut window).settings();
    assert_eq!(settings.panels["Layers"], Side::Left);
    assert_eq!(settings.panels["Results"], Side::Floating(0.0, 10_000.0));
    assert!(!settings.panels.contains_key("Unknown"));
    assert_eq!(settings.recent.len(), MOST_RECENT);
    assert_eq!(settings.recent[0], folder.path().join("0.tif"));
    assert!(settings.folders.is_empty());
    assert_eq!(settings.basemaps, ["openstreetmap"]);
    assert_eq!(settings.services, nonsense.services[..1]);
    assert_eq!(settings.background, "grid");
    assert_eq!(settings.background_colour, "#123456");
    assert_eq!(settings.units, "");

    // A damaged file of settings is as if there were none.
    eframe::Storage::set_string(&mut storage, KEY, "(panels: {".into());
    let mut window = restart(&storage);
    assert_eq!(app(&mut window).settings(), window_settings());
}

#[test]
fn the_background_chosen_on_the_toolbar_is_kept_between_runs() {
    let mut window = window();
    assert_eq!(app(&mut window).background, Background::default());
    choose_background(&mut window, "Deep space");
    assert_eq!(app(&mut window).background.kind, background::Kind::Space);
    assert!(window.query_by_label("Colour of the background").is_none());
    choose_background(&mut window, "Colour");
    window.get_by_label("Colour of the background");
    app(&mut window).background.colour = egui::Color32::from_rgb(200, 30, 60);
    let mut storage = Memory::default();
    eframe::App::save(app(&mut window), &mut storage);

    let mut window = restart(&storage);
    let kept = app(&mut window).background;
    assert_eq!(kept.kind, background::Kind::Colour);
    assert_eq!(kept.colour, egui::Color32::from_rgb(200, 30, 60));
    // "Settings" has the same choice.
    from_menu(&mut window, "File", "Settings");
    choose(&mut window, "Background:", "Sky");
    assert_eq!(app(&mut window).background.kind, background::Kind::Sky);
    // The settings of a version before backgrounds.
    eframe::Storage::set_string(&mut storage, KEY, "(recent: [])".into());
    let mut window = restart(&storage);
    assert_eq!(app(&mut window).background, Background::default());
}

/// Those of a window that has never run before.
fn window_settings() -> Settings {
    let mut window = window();
    app(&mut window).settings()
}

#[test]
fn recent_files_come_first_and_one_that_cannot_be_opened_is_forgotten() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| std::path::absolute(folder.path().join(name)).unwrap();
    test_files::write_world(&at("one.tif"));
    test_files::write_world(&at("two.tif"));
    let mut window = open(&[&at("one.tif"), &at("two.tif"), &at("one.tif")]);
    assert_eq!(app(&mut window).recent, [at("one.tif"), at("two.tif")]);

    let context = window.ctx.clone();
    let project = at("both.geotiffy");
    let chosen = project.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    app(&mut window).leave(Leaving::New, &context);
    window.run_steps(2);
    assert!(layers(&mut window).is_empty());
    window.get_by_label("Opened last:");

    // A saved project comes first, and one that is opened does too.
    assert_eq!(app(&mut window).recent[0], project);
    app(&mut window).recent = vec![at("one.tif"), project.clone(), at("two.tif")];
    window.run_steps(2);
    click(&mut window, "both.geotiffy");
    wait(&mut window, "the project", |app| {
        !app.map.layers().is_empty() && is_quiet(app)
    });
    assert_eq!(layers(&mut window).len(), 3);
    assert_eq!(app(&mut window).recent[0], project);

    app(&mut window).recent.push(at("gone.tif"));
    click(&mut window, "File");
    click(&mut window, "Recent");
    click(&mut window, "gone.tif");
    wait(&mut window, "the file", is_quiet);
    let recent = [project, at("one.tif"), at("two.tif")];
    assert_eq!(app(&mut window).recent, recent);
}

#[test]
fn a_settings_file_that_cannot_be_written_is_reported_and_one_that_can_is_left_as_it_is() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("new").join("settings.ron");
    assert_eq!(problem_with(&file), None);
    std::fs::write(&file, "kept").unwrap();
    assert_eq!(problem_with(&file), None);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "kept");

    // A file stands where a folder would have to be.
    let problem = problem_with(&file.join("settings.ron")).unwrap();
    assert!(problem.contains("cannot be kept in"), "{problem}");

    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions).unwrap();
    // The administrator of a Linux system, as in a container, may write it all the same.
    if std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .is_err()
    {
        assert!(problem_with(&file).is_some());
    }
}

#[test]
fn about_names_the_versions_and_shows_the_licences_of_everything_inside() {
    let mut window = window();
    click(&mut window, "File");
    click(&mut window, "About Geotiffy");
    window.get_by_label(&format!("Geotiffy {}", env!("CARGO_PKG_VERSION")));
    let engines = format!(
        "With GDAL {} and PROJ {}",
        geotiffy_core::engine_version(),
        geotiffy_core::proj_version()
    );
    window.get_by_label(&engines);

    let line = "Permission is hereby granted, free of charge, to any person obtaining a copy";
    assert!(window.query_by_label(line).is_none());
    click(&mut window, "Licences");
    window.get_by_label(line);
    // Only what is in sight is laid out.
    assert!(window.query_by_label("SQLite").is_none());

    click(&mut window, "Close");
    assert!(window.query_by_label(&engines).is_none());
}

#[test]
fn the_settings_page_turns_on_recording_how_files_are_made_and_it_is_kept_between_runs() {
    let mut window = window();
    assert!(!app(&mut window).record);
    click(&mut window, "File");
    click(&mut window, "Settings");
    window.get_by_label_contains("The files that the tools write say how they were made");
    click(&mut window, "Record how files are made");
    let app_now = app(&mut window);
    assert!(app_now.record && app_now.editing.record);
    click(&mut window, "Close");
    assert!(window.query_by_label("Record how files are made").is_none());

    let mut storage = Memory::default();
    eframe::App::save(app(&mut window), &mut storage);
    let mut window = restart(&storage);
    let app_now = app(&mut window);
    assert!(app_now.record && app_now.editing.record);
}

#[test]
fn about_this_file_shows_what_info_says_and_how_the_file_was_made() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("hills.tif");
    test_files::write_world(&source);
    let made = folder.path().join("made.tif");
    let options = geotiffy_core::ConvertOptions {
        compression: geotiffy_core::Compression::Lzw,
        record: true,
        ..Default::default()
    };
    let raster = geotiffy_core::Raster::open(&source).unwrap();
    geotiffy_core::convert(&raster, &made, &options, &mut |_| {
        std::ops::ControlFlow::Continue(())
    })
    .unwrap();
    let mut window = open(&[&source, &made]);

    click(&mut window, "More for made");
    click(&mut window, "About this file");
    window.get_by_label("About made");
    window.get_by_label_contains(", convert, on ");
    // Once for the file, and once among the settings of the tool that made it.
    assert_eq!(window.query_all_by_label("Compression").count(), 2);
    assert_eq!(window.query_all_by_label("LZW").count(), 2);
    window.get_by_label("Read hills.tif");
    click(&mut window, "Close");
    assert!(window.query_by_label("About made").is_none());

    click(&mut window, "More for hills");
    click(&mut window, "About this file");
    window.get_by_label_contains("The file does not say.");
    click(&mut window, "Close");
}

#[test]
fn units_follow_the_country_until_they_are_chosen_and_are_then_kept() {
    let mut window = window();
    assert_eq!(app(&mut window).settings().units, "");
    app(&mut window).region = Region::of("US");
    assert_eq!(app(&mut window).measures(), Measures::Us);
    app(&mut window).region = Region::of("DE");
    assert_eq!(app(&mut window).measures(), Measures::Metric);
    from_menu(&mut window, "File", "Settings");
    window.get_by_label_contains("cubic metres and tonnes");
    // Those of the country can be chosen too.
    choose(&mut window, "Units:", "Metric");
    assert_eq!(app(&mut window).settings().units, "metric");
    choose(&mut window, "Units:", "United States");
    window.get_by_label_contains("A foot is the international one, 0.3048 m");
    let mut storage = Memory::default();
    eframe::App::save(app(&mut window), &mut storage);
    let mut window = restart(&storage);
    assert_eq!(app(&mut window).settings().units, "us");
    assert_eq!(app(&mut window).measures(), Measures::Us);
}

#[test]
fn the_look_is_chosen_in_settings_and_the_page_fits_a_small_window_at_any_size() {
    let mut window = window();
    window.set_size(vec2(683.0, 384.0));
    from_menu(&mut window, "File", "Settings");
    choose(&mut window, "Theme:", "Light");
    assert_eq!(window.ctx.theme(), egui::Theme::Light);
    choose(&mut window, "Theme:", "Dark");
    assert_eq!(window.ctx.theme(), egui::Theme::Dark);

    choose(&mut window, "Size:", "150 %");
    window.run_steps(3);
    assert!((window.ctx.zoom_factor() - 1.5).abs() < 1e-6);
    // The keys change the same size, and the page shows it.
    window.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    window.run_steps(3);
    let size = window.get_by_role_and_label(egui::Role::ComboBox, "Size:");
    assert_eq!(size.accesskit_node().value().as_deref(), Some("100 %"));

    let page = window.ctx.content_rect();
    for text in ["Settings", "Size:"] {
        let place = window.get_by_label(text).rect();
        assert!(page.contains_rect(place), "{text}: {place:?} in {page:?}");
    }
    // It scrolls to what is further down.
    window.get_by_label("Close").scroll_to_me();
    window.run_steps(20);
    let place = window.get_by_label("Close").rect();
    assert!(page.contains_rect(place), "{place:?} in {page:?}");
    click(&mut window, "Close");
    assert!(!app(&mut window).settings_page);
}
