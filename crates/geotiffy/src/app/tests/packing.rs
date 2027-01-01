//! The panel "Pack to share".

use super::*;
use geotiffy_core::{Findings, Project};

fn shows(window: &Window, text: &str) -> bool {
    window.query_all_by_label_contains(text).next().is_some()
}

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

/// Packs the map as the panel has it, with the answer of the file dialog.
fn pack(window: &mut Window, chosen: PathBuf) -> String {
    let context = window.ctx.clone();
    app(window).messages.clear();
    app(window).pack(&context, move || Ok(Some(chosen)));
    wait(window, "the pack", is_quiet);
    app(window).messages.join("\n")
}

fn is_ticked(window: &Window, label: &str) -> bool {
    let tick = window.get_by_role_and_label(egui::Role::CheckBox, label);
    tick.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

fn is_disabled(window: &Window, role: egui::Role, label: &str) -> bool {
    let all = window.query_all_by_role_and_label(role, label);
    all.last().unwrap().accesskit_node().is_disabled()
}

#[test]
fn a_map_is_packed_with_its_files_and_findings_into_a_folder_or_a_zip() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    // First, while nothing else in the window is called "File".
    from_menu(&mut window, "File", "Pack to share");
    super::findings::start(&mut window, folder.path());
    super::findings::add_at(&mut window, 60.0, 40.0);
    wait(&mut window, "the files", is_quiet);
    window.run_steps(4);
    assert!(shows(&window, "2 files and the project, "));
    // Where they come from is said without asking.
    let from = format!("From {}: 2 files", folder.path().display());
    assert!(shows(&window, &from), "{from}");
    // What is typed last is in the pack too, though the file of findings is written only once nobody types.
    let title = |window: &Window| {
        window
            .get_by_role_and_label(egui::Role::TextInput, "Title")
            .focus()
    };
    title(&window);
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    window
        .get_by_role_and_label(egui::Role::TextInput, "Title")
        .type_text("By the gate");
    window.step();
    let file = folder.path().join("site.gpkg");
    assert_eq!(Findings::open(&file).unwrap().all()[0].title, "Finding 1");
    assert!(is_ticked(&window, "With the report"));

    let out = folder.path().join("out");
    let said = pack(&mut window, out.clone());
    assert!(
        said.starts_with("Packed 5 files, ")
            && said.ends_with("Open out.geotiffy there to see the map."),
        "{said}"
    );
    for name in [
        "out.geotiffy",
        "out-report.html",
        "out-findings.csv",
        "files/map.tif",
        "findings/site.gpkg",
    ] {
        assert!(out.join(name).is_file(), "{name}");
    }
    let packed = Project::load(&out.join("out.geotiffy")).unwrap();
    assert_eq!(
        packed.layers[0].file(),
        Some(out.join("files").join("map.tif").as_path())
    );
    let findings = packed.arranged.findings.clone().unwrap();
    assert_eq!(findings, out.join("findings").join("site.gpkg"));
    let kept = Findings::open(&findings).unwrap();
    assert_eq!(kept.all()[0].title, "By the gate");
    // The view of the map is that of the window.
    assert!(packed.view.is_some());
    let html = fs::read_to_string(out.join("out-report.html")).unwrap();
    assert!(html.contains("1. By the gate") && html.contains("data:image/png;base64,"));

    // A folder that holds anything is never written into.
    let said = pack(&mut window, out.clone());
    assert!(said.contains("this folder holds files already"), "{said}");

    // One zip file, without the report, under the name that was typed without an ending.
    click(&mut window, "As one zip file");
    click(&mut window, "With the report");
    assert!(!is_ticked(&window, "With the report"));
    let said = pack(&mut window, folder.path().join("share"));
    assert!(said.starts_with("Packed 3 files, "), "{said}");
    let bytes = fs::read(folder.path().join("share.zip")).unwrap();
    let has = |name: &str| {
        bytes
            .windows(name.len())
            .any(|part| part == name.as_bytes())
    };
    assert!(bytes.starts_with(b"PK\x03\x04"));
    assert!(has("share/share.geotiffy") && has("share/files/map.tif"));
    assert!(!has("share-report.html"));
    // The dialog did not ask about this name, so it replaces nothing.
    let said = pack(&mut window, folder.path().join("share"));
    assert!(said.ends_with("share.zip: it exists already."), "{said}");
    // It asked about this one.
    let said = pack(&mut window, folder.path().join("share.zip"));
    assert!(said.starts_with("Packed 3 files, "), "{said}");
    // The name of a zip file makes no folder of that name.
    click(&mut window, "As one zip file");
    let said = pack(&mut window, folder.path().join("other.zip"));
    assert!(said.starts_with("Packed 3 files, "), "{said}");
    assert!(folder.path().join("other").join("other.geotiffy").is_file());
    assert!(!folder.path().join("other.zip").exists());
}

#[test]
fn a_map_without_findings_has_no_report_to_take_along_and_what_is_not_packed_is_said() {
    let (folder, path) = hills();
    // The tiles of the basemap come from a server of synthetic tiles on this computer.
    let server = test_files::tile_server::TileServer::of_tiles();
    let mut window = open(&[&path]);
    for service in &mut app(&mut window).basemaps.listed {
        service.url = server.url();
    }
    click(&mut window, "More for the panel Layers");
    click(&mut window, "Add a basemap");
    click(&mut window, "OpenStreetMap");
    wait(&mut window, "the basemap", is_quiet);
    from_menu(&mut window, "File", "Pack to share");
    wait(&mut window, "the files", is_quiet);
    window.run_steps(4);
    assert!(shows(&window, "1 file and the project, "));
    assert!(shows(
        &window,
        "OpenStreetMap is drawn from the internet, also where the pack is opened."
    ));
    assert!(is_disabled(
        &window,
        egui::Role::CheckBox,
        "With the report"
    ));
    assert!(!is_ticked(&window, "With the report"));
    let said = pack(&mut window, folder.path().join("out"));
    assert!(said.starts_with("Packed 2 files, "), "{said}");
    assert_eq!(names(&folder), ["map.tif", "out"]);
    drop(server);
}

#[test]
fn a_pack_that_is_stopped_leaves_nothing_and_says_nothing() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    from_menu(&mut window, "File", "Pack to share");
    wait(&mut window, "the files", is_quiet);
    for name in ["out", "out.zip"] {
        let context = window.ctx.clone();
        let chosen = folder.path().join(name);
        app(&mut window).packing.set_zip(name.ends_with(".zip"));
        app(&mut window).pack(&context, move || Ok(Some(chosen)));
        app(&mut window).packing.hold();
        window.run_steps(4);
        assert!(is_disabled(
            &window,
            egui::Role::Button,
            "Pack the map to share"
        ));
        click(&mut window, "Stop packing");
        wait(&mut window, "the end", is_quiet);
        assert!(app(&mut window).messages.is_empty());
        assert_eq!(names(&folder), ["map.tif"]);
    }
}
