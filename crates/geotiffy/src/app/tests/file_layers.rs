//! GeoPackages in the window: the dialog that asks which layers to add, projects, reloading and styles.

use geotiffy_core::{LayerContent, VectorStyle};
use test_files::OGRwkbGeometryType::{wkbPoint, wkbPolygon};
use test_files::{PackageLayer, write_geopackage};

use super::*;

const WEST: PackageLayer = PackageLayer {
    name: "west",
    epsg: Some(4326),
    shapes: wkbPolygon,
    features: &[(
        "POLYGON ((3 45, 3.01 45, 3.01 45.02, 3 45.02, 3 45))",
        "west",
        1,
    )],
};
const EAST: PackageLayer = PackageLayer {
    name: "east",
    epsg: Some(4326),
    shapes: wkbPolygon,
    features: &[(
        "POLYGON ((3.01 45, 3.02 45, 3.02 45.02, 3.01 45.02, 3.01 45))",
        "east",
        2,
    )],
};
const WELLS: PackageLayer = PackageLayer {
    name: "wells",
    epsg: Some(4326),
    shapes: wkbPoint,
    features: &[("POINT (3 45)", "old", 7), ("POINT (3.02 45.02)", "new", 2)],
};

/// Which layer of its file each layer of the map is.
fn named(window: &mut Window) -> Vec<Option<String>> {
    let layers = app(window).map.layers().iter();
    layers
        .map(|layer| match &layer.data {
            LayerData::Vector(vector) => vector.info.layer.clone(),
            _ => panic!("not a vector"),
        })
        .collect()
}

#[test]
fn a_geopackage_with_several_layers_asks_which_to_add_and_one_with_a_single_layer_opens_at_once() {
    let folder = tempfile::tempdir().unwrap();
    let site = folder.path().join("site.gpkg");
    write_geopackage(&site, &[WEST, EAST, WELLS]);
    let before = fs::read(&site).unwrap();

    let mut window = open(&[&site]);
    window.run_steps(2);
    window.get_by_label("Layers of a GeoPackage");
    window.get_by_label("site.gpkg");
    window.get_by_label("It holds 3 layers. Each ticked one becomes a layer of the map.");
    assert_eq!(
        window
            .get_all_by_label("polygons, 1 feature, WGS 84")
            .count(),
        2
    );
    window.get_by_label("points, 2 features, WGS 84");
    // Nothing is read until layers are chosen.
    assert!(layers(&mut window).is_empty());
    assert!(is_enabled(&window, "Add 3 layers"));
    click(&mut window, "west");
    assert!(is_enabled(&window, "Add 2 layers"));
    click(&mut window, "Tick none");
    assert!(!is_enabled(&window, "Add 0 layers"));
    click(&mut window, "Tick all");
    click(&mut window, "east");
    click(&mut window, "Add 2 layers");
    wait(&mut window, "the layers", is_quiet);
    window.run_steps(2);
    // Each has the name of its layer, and the later one lies on top.
    assert_eq!(layers(&mut window), ["wells", "west"]);
    assert_eq!(
        named(&mut window),
        [Some("wells".to_owned()), Some("west".to_owned())]
    );
    window.get_by_label("GeoPackage, 2 features, points, WGS 84");
    assert!(app(&mut window).messages.is_empty());
    assert!(app(&mut window).layers_dialog.is_none());

    // The file again, and left this time.
    app(&mut window).waiting.push_back(site.clone());
    wait(&mut window, "the dialog", |app| app.layers_dialog.is_some());
    window.run_steps(2);
    click(&mut window, "Cancel");
    wait(&mut window, "the map", is_quiet);
    assert!(app(&mut window).layers_dialog.is_none());
    assert_eq!(layers(&mut window).len(), 2);

    // One layer needs no question, and a file that holds none says so.
    let alone = folder.path().join("alone.gpkg");
    write_geopackage(&alone, &[EAST]);
    let mut window = open(&[&alone]);
    assert!(app(&mut window).layers_dialog.is_none());
    assert_eq!(layers(&mut window), ["east"]);
    let bare = folder.path().join("bare.gpkg");
    write_geopackage(&bare, &[]);
    let mut window = open(&[&bare]);
    assert!(layers(&mut window).is_empty());
    let messages = &app(&mut window).messages;
    assert!(
        messages.len() == 1 && messages[0].contains("it holds no points, lines or polygons"),
        "{messages:?}"
    );
    let tables = folder.path().join("tables.gpkg");
    let owners = PackageLayer {
        name: "owners",
        epsg: None,
        shapes: test_files::OGRwkbGeometryType::wkbNone,
        features: &[("", "Smith", 1)],
    };
    write_geopackage(&tables, &[owners]);
    let mut window = open(&[&tables]);
    window.run_steps(2);
    assert!(app(&mut window).layers_dialog.is_none());
    let messages = &app(&mut window).messages;
    assert!(
        messages.len() == 1 && messages[0].contains("it holds no points, lines or polygons"),
        "{messages:?}"
    );

    // One at a time: a second file waits for the answer about the first, and a new map forgets what was chosen.
    let mut window = super::window();
    let both = [site.clone(), alone.clone()];
    app(&mut window).waiting.extend(both);
    wait(&mut window, "the dialog", |app| app.layers_dialog.is_some());
    window.run_steps(5);
    assert!(app(&mut window).layers_dialog.is_some());
    assert_eq!(app(&mut window).waiting.len(), 1);
    assert!(layers(&mut window).is_empty());
    click(&mut window, "Cancel");
    wait(&mut window, "the other file", is_quiet);
    assert_eq!(layers(&mut window), ["east"]);
    let context = window.ctx.clone();
    let chosen = (site.clone(), "west".to_owned());
    app(&mut window).layers_waiting.push_back(chosen);
    app(&mut window).new_map(&context);
    wait(&mut window, "the new map", is_quiet);
    assert!(layers(&mut window).is_empty());

    assert!(fs::read(&site).unwrap() == before);
    assert_eq!(
        names(&folder),
        ["alone.gpkg", "bare.gpkg", "site.gpkg", "tables.gpkg"]
    );
}

#[test]
fn a_project_opens_the_layers_of_a_geopackage_without_asking_and_keeps_one_that_is_gone() {
    let folder = tempfile::tempdir().unwrap();
    let site = folder.path().join("site.gpkg");
    write_geopackage(&site, &[WEST, EAST]);
    let mut window = open(&[&site]);
    window.run_steps(2);
    click(&mut window, "Add 2 layers");
    wait(&mut window, "the layers", is_quiet);
    let project = app(&mut window).current_project();
    let of_file = |project: &geotiffy_core::Project| -> Vec<Option<String>> {
        let layers = project.layers.iter();
        layers
            .map(|layer| match &layer.content {
                LayerContent::Vector { layer, .. } => layer.clone(),
                _ => panic!("not a vector"),
            })
            .collect()
    };
    assert_eq!(
        of_file(&project),
        [Some("east".to_owned()), Some("west".to_owned())]
    );
    let saved = folder.path().join("site.geotiffy");
    project.save(&saved, false).unwrap();

    let mut window = open(&[&saved]);
    assert!(app(&mut window).layers_dialog.is_none());
    assert_eq!(layers(&mut window), ["east", "west"]);
    assert_eq!(app(&mut window).current_project().layers, project.layers);

    // Read again, a layer is still the one it was.
    let layer = app(&mut window).map.layers()[1].id();
    let context = window.ctx.clone();
    app(&mut window).reload_vector(layer, &context);
    wait(&mut window, "the file", is_quiet);
    assert_eq!(named(&mut window)[1].as_deref(), Some("west"));
    assert!(app(&mut window).vectors[&layer].problem.is_none());

    // The file loses a layer: in the open map the layer says so and stays as it was, and the project keeps its place.
    write_geopackage(&site, &[EAST, WELLS]);
    app(&mut window).reload_vector(layer, &context);
    wait(&mut window, "the file", is_quiet);
    let problem = app(&mut window).vectors[&layer].problem.clone().unwrap();
    assert!(
        problem.contains("it has no layer west: it has east, wells"),
        "{problem}"
    );
    let mut window = open(&[&saved]);
    assert_eq!(layers(&mut window), ["east", "west"]);
    let LayerData::Missing(missing) = &app(&mut window).map.layers()[1].data else {
        panic!("not missing");
    };
    assert!(
        missing.reason.contains("it has no layer west"),
        "{}",
        missing.reason
    );
    assert_eq!(app(&mut window).current_project().layers, project.layers);
}

#[test]
fn the_style_of_a_layer_of_a_geopackage_is_saved_under_its_name_and_found_again() {
    let folder = tempfile::tempdir().unwrap();
    let site = folder.path().join("site.gpkg");
    write_geopackage(&site, &[WEST, EAST]);
    let chosen = VectorStyle {
        colour: [1, 2, 3],
        ..VectorStyle::nth(0)
    };
    let kept = folder.path().join("site.gpkg.east.style.json");
    chosen.save(&kept, &[], false).unwrap();
    let look = |window: &mut Window, place: usize| match &app(window).map.layers()[place].data {
        LayerData::Vector(vector) => vector.style.clone(),
        _ => panic!("not a vector"),
    };

    let mut window = open(&[&site]);
    window.run_steps(2);
    click(&mut window, "Add 2 layers");
    wait(&mut window, "the layers", is_quiet);
    assert_eq!(layers(&mut window), ["east", "west"]);
    assert_eq!(look(&mut window, 0), chosen);
    assert_ne!(look(&mut window, 1), chosen);

    // Saved from the window, the style of the other layer gets a file of its own.
    click(&mut window, "More for west");
    click(&mut window, "Style");
    click(&mut window, "Save");
    wait(&mut window, "the file", is_quiet);
    let other = folder.path().join("site.gpkg.west.style.json");
    assert_eq!(VectorStyle::load(&other).unwrap(), look(&mut window, 1));
    assert_eq!(VectorStyle::load(&kept).unwrap(), chosen);
    assert!(!VectorStyle::beside(&site).exists());

    // A layer whose name cannot be part of the name of a file says so, and nothing is written.
    let odd = folder.path().join("odd.gpkg");
    let slashed = PackageLayer {
        name: "a/b",
        ..WEST
    };
    write_geopackage(&odd, &[slashed]);
    let mut window = open(&[&odd]);
    assert_eq!(layers(&mut window), ["a/b"]);
    click(&mut window, "More for a/b");
    click(&mut window, "Style");
    click(&mut window, "Save");
    wait(&mut window, "the answer", is_quiet);
    window.run_steps(2);
    window.get_by_label_contains("its name cannot be part of the name of a file");
    assert_eq!(
        names(&folder),
        [
            "odd.gpkg",
            "site.gpkg",
            "site.gpkg.east.style.json",
            "site.gpkg.west.style.json"
        ]
    );
}
