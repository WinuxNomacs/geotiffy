//! GeoPackages in the window: the dialog that asks which layers to add, projects, reloading and styles.

use geotiffy_core::{ColourBy, LayerContent, Style, VectorStyle};
use test_files::OGRwkbGeometryType::{wkbPoint, wkbPolygon};
use test_files::{PackageLayer, add_to_geopackage, add_to_layers, write_geopackage};

use super::*;
use crate::app::file_layers::Part;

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

const GATE: PackageLayer = PackageLayer {
    name: "gate",
    epsg: Some(4326),
    shapes: wkbPoint,
    features: &[("POINT (3.01 45.01)", "gate", 1)],
};
const FAR: PackageLayer = PackageLayer {
    name: "far",
    epsg: Some(4326),
    shapes: wkbPoint,
    features: &[
        ("POINT (3.5 45.5)", "far", 1),
        ("POINT (3.6 45.6)", "farther", 2),
    ],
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
    let chosen = (site.clone(), Part::Layer("west".to_owned()));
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

/// A field, and two wells in a folder of a folder.
const SITE_KML: &str = r#"<kml><Document><name>Site</name>
    <Folder><name>Fields</name><Placemark><name>oats</name><Polygon><outerBoundaryIs><LinearRing>
        <coordinates>3,45 3.01,45 3.01,45.02 3,45.02 3,45</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark>
    </Folder>
    <Folder><name>Survey</name><Folder><name>Wells</name>
        <Placemark><name>old</name><Point><coordinates>3,45</coordinates></Point></Placemark>
        <Placemark><name>new</name><Point><coordinates>3.02,45.02</coordinates></Point></Placemark>
    </Folder></Folder>
</Document></kml>"#;

#[test]
fn the_folders_of_a_kml_and_the_kinds_of_a_gpx_are_asked_for_as_layers() {
    let folder = tempfile::tempdir().unwrap();
    let site = folder.path().join("site.kml");
    fs::write(&site, SITE_KML).unwrap();
    let before = fs::read(&site).unwrap();

    let mut window = open(&[&site]);
    window.run_steps(2);
    window.get_by_label("Layers of a KML file");
    window.get_by_label("It holds 2 layers. Each ticked one becomes a layer of the map.");
    window.get_by_label("polygons, 1 feature, WGS 84");
    window.get_by_label("points, 2 features, WGS 84");
    click(&mut window, "Add 2 layers");
    wait(&mut window, "the layers", is_quiet);
    window.run_steps(2);
    assert_eq!(layers(&mut window), ["Survey - Wells", "Fields"]);
    window.get_by_label("KML, 2 features, points, WGS 84");
    assert!(app(&mut window).messages.is_empty());

    // Its style is kept beside it under the name of the layer.
    click(&mut window, "More for Fields");
    click(&mut window, "Style");
    click(&mut window, "Save");
    wait(&mut window, "the file", is_quiet);
    assert!(folder.path().join("site.kml.Fields.style.json").exists());

    // A project opens them without asking.
    let project = app(&mut window).current_project();
    let saved = folder.path().join("site.geotiffy");
    project.save(&saved, false).unwrap();
    let mut window = open(&[&saved]);
    assert!(app(&mut window).layers_dialog.is_none());
    assert_eq!(layers(&mut window), ["Survey - Wells", "Fields"]);
    assert_eq!(app(&mut window).current_project().layers, project.layers);
    assert_eq!(fs::read(&site).unwrap(), before);

    // A folder gone from the file: the project keeps its layer in its place, and it says why.
    fs::write(
        &site,
        SITE_KML.replace("<name>Wells</name>", "<name>Pumps</name>"),
    )
    .unwrap();
    let mut window = open(&[&saved]);
    assert_eq!(layers(&mut window), ["Survey - Wells", "Fields"]);
    let LayerData::Missing(missing) = &app(&mut window).map.layers()[0].data else {
        panic!("not missing");
    };
    assert!(
        missing
            .reason
            .contains("it has no layer Survey - Wells: it has Fields, Survey - Pumps"),
        "{}",
        missing.reason
    );
    assert_eq!(app(&mut window).current_project().layers, project.layers);

    // A GPX file: its tracks, without the points of the tracks.
    let trail = folder.path().join("trail.gpx");
    let track = r#"<gpx><trk><name>Morning</name><trkseg><trkpt lat="45" lon="3"/><trkpt lat="45.01" lon="3.01"/></trkseg></trk></gpx>"#;
    fs::write(&trail, track).unwrap();
    let mut window = open(&[&trail]);
    window.run_steps(2);
    window.get_by_label("Layers of a GPX file");
    click(&mut window, "track_points");
    click(&mut window, "Add 1 layer");
    wait(&mut window, "the layer", is_quiet);
    assert_eq!(layers(&mut window), ["tracks"]);

    // A KMZ with one folder opens at once.
    let alone = folder.path().join("alone.kmz");
    let one = r#"<kml><Folder><name>Wells</name><Placemark><Point><coordinates>3,45</coordinates></Point></Placemark></Folder></kml>"#;
    test_files::write_zip(&alone, &[("doc.kml", one.as_bytes())]);
    let mut window = open(&[&alone]);
    assert!(
        app(&mut window).layers_dialog.is_none(),
        "{:?}",
        app(&mut window).messages
    );
    assert_eq!(named(&mut window), [Some("Wells".to_owned())]);
}

/// Which raster of its file each layer of the map is.
fn rasters(window: &mut Window) -> Vec<Option<String>> {
    let layers = app(window).map.layers().iter();
    layers
        .map(|layer| match &layer.data {
            LayerData::Raster(raster) => raster.info.layer.clone(),
            _ => None,
        })
        .collect()
}

#[test]
fn the_rasters_of_a_geopackage_are_asked_for_with_its_layers_and_are_layers_as_any_raster() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let (ground, photo, site) = (at("ground.tif"), at("photo.tif"), at("site.gpkg"));
    let corner = (500_000.0, 4_983_000.0);
    test_files::write_hills(&ground, 32631, corner, (10.0, -10.0));
    let greys: Vec<u8> = (0..60 * 100).map(|index| (index % 251) as u8).collect();
    test_files::write_numbers(&photo, (100, 60), &greys);
    test_files::lie_at(&photo, 32631, &[corner.0, 30.0, 0.0, corner.1, 0.0, -30.0]);
    add_to_geopackage(&site, "ground", "TIFF", &ground);
    add_to_geopackage(&site, "photo", "PNG", &photo);
    add_to_layers(&site, &[WELLS]);
    let before = fs::read(&site).unwrap();

    let mut window = open(&[&site]);
    window.run_steps(2);
    window.get_by_label("Layers of a GeoPackage");
    window.get_by_label("It holds 3 layers. Each ticked one becomes a layer of the map.");
    window.get_by_label("points, 2 features, WGS 84");
    window.get_by_label("raster, 300 x 200 pixels, 1 band, WGS 84 / UTM zone 31N");
    window.get_by_label("raster, 100 x 60 pixels, 1 band, WGS 84 / UTM zone 31N");
    assert!(layers(&mut window).is_empty());
    click(&mut window, "Add 3 layers");
    wait(&mut window, "the layers", is_quiet);
    window.run_steps(2);
    // Each has its name in the file. The rasters lie in their order, and the points on top of them.
    assert_eq!(layers(&mut window), ["wells", "photo", "ground"]);
    let both = [Some("photo".to_owned()), Some("ground".to_owned())];
    assert_eq!(rasters(&mut window)[1..], both);
    assert!(app(&mut window).messages.is_empty());
    // Their overviews are inside the file, so none are asked for.
    let lowest = app(&mut window).map.layers()[2].id();
    assert!(matches!(
        app(&mut window).shown[&lowest].overviews,
        Overviews::Fine
    ));
    app(&mut window).to_build.push_back((lowest, true));
    wait(&mut window, "the answer", is_quiet);
    let Overviews::Missing(reason) = &app(&mut window).shown[&lowest].overviews else {
        panic!("it has no reason");
    };
    assert!(
        reason.contains("a GeoPackage is only read, and its overviews are inside it"),
        "{reason}"
    );

    // A tool reads the one that its layer shows, of the two that the file holds.
    click(&mut window, "More for ground");
    click(&mut window, "Export");
    wait(&mut window, "what will be made", is_quiet);
    export(&mut window, &at("copy.tif"));
    assert_eq!(layers(&mut window), ["copy", "wells", "photo", "ground"]);
    assert_eq!(stored(&at("copy.tif")), stored(&ground));

    // The style is kept under the name of the raster.
    click(&mut window, "More for photo");
    click(&mut window, "Style");
    // The panel grows while it measures the raster, and a click lands where the button was.
    wait(&mut window, "the panel", is_quiet);
    click(&mut window, "Save");
    wait(&mut window, "the file", is_quiet);
    let kept = at("site.gpkg.photo.style.json");
    assert_eq!(Style::load(&kept).unwrap(), style(&mut window, 2));
    assert!(!Style::beside(&site).exists());

    // It is only read, and the panel "Edit" says what to do instead.
    super::editing::edit(&mut window, "ground");
    window.get_by_label_contains(
        "a raster of a GeoPackage is only read: convert it to a GeoTIFF file, and edit that",
    );

    // A project names each, opens them without asking, and keeps one that the file no longer has.
    let project = app(&mut window).current_project();
    let saved = at("site.geotiffy");
    project.save(&saved, false).unwrap();
    let mut window = open(&[&saved]);
    assert!(app(&mut window).layers_dialog.is_none());
    assert_eq!(layers(&mut window), ["copy", "wells", "photo", "ground"]);
    assert_eq!(rasters(&mut window)[2..], both);
    assert_eq!(app(&mut window).current_project().layers, project.layers);
    let text = fs::read_to_string(&saved).unwrap();
    assert_eq!(text.matches("\"layer\": \"photo\"").count(), 1);
    let lost = at("lost.geotiffy");
    fs::write(
        &lost,
        text.replace("\"layer\": \"photo\"", "\"layer\": \"gone\""),
    )
    .unwrap();
    let mut window = open(&[&lost]);
    assert_eq!(layers(&mut window), ["copy", "wells", "photo", "ground"]);
    let LayerData::Missing(missing) = &app(&mut window).map.layers()[2].data else {
        panic!("not missing");
    };
    assert!(
        missing
            .reason
            .contains("it has no raster gone: it has ground, photo"),
        "{}",
        missing.reason
    );
    let kept_so = app(&mut window).current_project();
    let LayerContent::File { layer, .. } = &kept_so.layers[2].content else {
        panic!("not a raster");
    };
    assert_eq!(layer.as_deref(), Some("gone"));

    // The only thing in a file needs no question, and goes by its name too.
    let alone = at("alone.gpkg");
    add_to_geopackage(&alone, "photo", "PNG", &photo);
    let mut window = open(&[&alone]);
    assert!(app(&mut window).layers_dialog.is_none());
    assert_eq!(layers(&mut window), ["photo"]);
    assert_eq!(rasters(&mut window), [Some("photo".to_owned())]);
    click(&mut window, "More for photo");
    click(&mut window, "Style");
    // The panel grows while it measures the raster, and a click lands where the button was.
    wait(&mut window, "the panel", is_quiet);
    click(&mut window, "Save");
    wait(&mut window, "the file", is_quiet);
    let kept = at("alone.gpkg.photo.style.json");
    assert_eq!(Style::load(&kept).unwrap(), style(&mut window, 0));
    assert!(!Style::beside(&alone).exists());

    // One that cannot be read says why, and the others are added.
    let mixed = at("mixed.gpkg");
    add_to_geopackage(&mixed, "old", "PNG", &photo);
    add_to_geopackage(&mixed, "photo", "PNG", &photo);
    let webp = "UPDATE old SET tile_data = x'524946461a000000574542505650384c0d0000002f00000010071011118888fe07'";
    test_files::change_database(&mixed, &[webp], false);
    let mut window = open(&[&mixed]);
    window.run_steps(2);
    window.get_by_label("It holds 2 layers. Each ticked one becomes a layer of the map.");
    click(&mut window, "Add 2 layers");
    wait(&mut window, "the layers", is_quiet);
    assert_eq!(layers(&mut window), ["photo"]);
    let messages = &app(&mut window).messages;
    assert!(
        messages.len() == 1
            && messages[0].contains("its tiles are WebP pictures, which are not read"),
        "{messages:?}"
    );

    assert!(fs::read(&site).unwrap() == before);
    assert_eq!(
        names(&folder),
        [
            "alone.gpkg",
            "alone.gpkg.photo.style.json",
            "copy.tif",
            "ground.tif",
            "lost.geotiffy",
            "mixed.gpkg",
            "photo.tif",
            "site.geotiffy",
            "site.gpkg",
            "site.gpkg.photo.style.json"
        ]
    );
}

#[test]
fn the_pictures_of_a_kmz_are_asked_for_with_its_folders_and_are_only_read() {
    let folder = tempfile::tempdir().unwrap();
    let site = folder.path().join("site.kmz");
    let picture = |name: &str, href: &str| {
        format!(
            "<GroundOverlay><name>{name}</name><Icon><href>{href}</href></Icon><LatLonBox><north>45.02</north>\
             <south>45</south><east>3.02</east><west>3</west></LatLonBox></GroundOverlay>"
        )
    };
    let kml = format!(
        "<kml><Document><Folder><name>Wells</name><Placemark><Point><coordinates>3.01,45.01</coordinates></Point>\
         </Placemark></Folder>{}{}</Document></kml>",
        picture("Photo", "files/photo.png"),
        picture("Web", "https://example.com/photo.png")
    );
    let photo = test_files::png(4, 2, |x, _| [60 * x as u8, 0, 0]);
    test_files::write_zip(
        &site,
        &[("doc.kml", kml.as_bytes()), ("files/photo.png", &photo)],
    );
    let before = fs::read(&site).unwrap();

    let mut window = open(&[&site]);
    window.run_steps(2);
    window.get_by_label("Layers of a KMZ file");
    window.get_by_label("It holds 3 layers. Each ticked one becomes a layer of the map.");
    window.get_by_label("raster, 4 x 2 pixels, 3 bands, WGS 84");
    window.get_by_label("raster, which cannot be opened");
    click(&mut window, "Add 3 layers");
    wait(&mut window, "the layers", is_quiet);
    window.run_steps(2);
    // The picture lies under the points, and the one on the web is never fetched.
    assert_eq!(layers(&mut window), ["Wells", "Photo"]);
    assert_eq!(rasters(&mut window), [None, Some("Photo".to_owned())]);
    let messages = &app(&mut window).messages;
    assert!(
        messages.len() == 1
            && messages[0].contains(
                "it is at an address, https://example.com/photo.png, and nothing is fetched"
            ),
        "{messages:?}"
    );

    // It is only read.
    let picture = app(&mut window).map.layers()[1].id();
    app(&mut window).to_build.push_back((picture, true));
    wait(&mut window, "the answer", is_quiet);
    let Overviews::Missing(reason) = &app(&mut window).shown[&picture].overviews else {
        panic!("it has no reason");
    };
    assert!(
        reason.contains("a picture of a KML or KMZ is only read"),
        "{reason}"
    );
    super::editing::edit(&mut window, "Photo");
    window.get_by_label_contains(
        "a raster of a KMZ is only read: convert it to a GeoTIFF file, and edit that",
    );

    // A project names it, and opens it without asking.
    let project = app(&mut window).current_project();
    let saved = folder.path().join("site.geotiffy");
    project.save(&saved, false).unwrap();
    let mut window = open(&[&saved]);
    assert!(app(&mut window).layers_dialog.is_none());
    assert_eq!(rasters(&mut window), [None, Some("Photo".to_owned())]);
    assert!(fs::read(&site).unwrap() == before);
}

#[test]
fn layers_added_together_to_an_empty_map_are_all_shown_whole() {
    let folder = tempfile::tempdir().unwrap();
    let site = folder.path().join("site.gpkg");
    // The first layer is a single point, which alone would be shown up close.
    write_geopackage(&site, &[GATE, WEST, EAST]);
    let mut window = open(&[&site]);
    window.run_steps(2);
    click(&mut window, "Add 3 layers");
    wait(&mut window, "the layers", is_quiet);
    window.run_steps(2);
    assert_eq!(layers(&mut window).len(), 3);
    let state = app(&mut window);
    let seen = state.here.view.unwrap().area(state.here.canvas);
    assert!(
        seen.west <= 3.0 && seen.east >= 3.02 && seen.south <= 45.0 && seen.north >= 45.02,
        "{seen:?}"
    );

    // On a map that shows something, the view stays where it is, also when they lie elsewhere.
    let view = app(&mut window).here.view;
    let other = folder.path().join("other.gpkg");
    write_geopackage(&other, &[GATE, FAR]);
    app(&mut window).waiting.push_back(other);
    wait(&mut window, "the dialog", |app| app.layers_dialog.is_some());
    click(&mut window, "Add 2 layers");
    wait(&mut window, "the layers", is_quiet);
    window.run_steps(2);
    assert_eq!(layers(&mut window).len(), 5);
    assert_eq!(app(&mut window).here.view, view);
}

#[test]
fn a_kml_with_styles_starts_as_its_file_says_and_can_be_given_another_look() {
    let folder = tempfile::tempdir().unwrap();
    let styled = folder.path().join("styled.kml");
    let field = r#"<kml><Placemark><Style><PolyStyle><color>ffff0000</color></PolyStyle></Style><Polygon><outerBoundaryIs>
        <LinearRing><coordinates>3,45 3.01,45 3.01,45.02 3,45.02 3,45</coordinates></LinearRing></outerBoundaryIs></Polygon>
        </Placemark></kml>"#;
    fs::write(&styled, field).unwrap();
    let mut window = open(&[&styled]);
    let colours = |window: &mut Window| match &app(window).map.layers()[0].data {
        LayerData::Vector(vector) => vector.style.colours.clone(),
        _ => panic!("not a vector"),
    };
    assert_eq!(colours(&mut window), ColourBy::File);
    window.get_by_label("As the file says");
    click(&mut window, "More for styled");
    click(&mut window, "Style");
    window.get_by_label_contains("Each feature has the colours and width that its file gives it.");
    choose(&mut window, "Colour by:", "One colour");
    assert_eq!(colours(&mut window), ColourBy::One);
    choose(&mut window, "Colour by:", "As the file says");
    assert_eq!(colours(&mut window), ColourBy::File);

    // A file whose places have no styles starts in one colour, and does not offer them.
    let plain = folder.path().join("plain.kml");
    fs::write(
        &plain,
        field.replace(
            "<Style><PolyStyle><color>ffff0000</color></PolyStyle></Style>",
            "",
        ),
    )
    .unwrap();
    let mut window = open(&[&plain]);
    assert_eq!(colours(&mut window), ColourBy::One);
    click(&mut window, "More for plain");
    click(&mut window, "Style");
    window
        .get_by_role_and_label(egui::Role::ComboBox, "Colour by:")
        .click();
    window.run_steps(4);
    assert!(window.query_by_label("As the file says").is_none());
}

#[test]
fn a_file_with_several_layers_of_polygons_asks_which_one_a_tool_takes() {
    let (folder, path) = file(|path| test_files::write(path, "ZSTD"));
    let mut window = open(&[&path]);
    click(&mut window, "More for map");
    click(&mut window, "Export");
    choose(&mut window, "Keep:", "The polygons of a file");
    let chosen = |window: &mut Window, file: &Path| {
        let (context, file) = (window.ctx.clone(), file.to_owned());
        let job = Job::start(&context, move || ChosenFile::of(&file).map(Some));
        app(window).choosing_polygons = Some((PolygonsFor::File(Maker::Export), job));
        wait(window, "the polygons", |app| {
            is_quiet(app) || app.polygon_layers_dialog.is_some()
        });
    };
    let name = |window: &mut Window| {
        let form = app(window).making(Maker::Export).polygons();
        form.file.as_ref().map(|polygons| polygons.name())
    };

    // Only the layers that can hold polygons are listed.
    let fields = folder.path().join("fields.gpkg");
    write_geopackage(&fields, &[WEST, WELLS, EAST]);
    chosen(&mut window, &fields);
    window.get_by_label("Layers of a GeoPackage");
    window
        .get_by_label("2 of its layers can hold polygons. Choose the one whose polygons are used.");
    assert!(window.query_by_label("wells").is_none());
    click(&mut window, "east");
    click(&mut window, "Use it");
    wait(&mut window, "the polygons", is_quiet);
    assert!(app(&mut window).polygon_layers_dialog.is_none());
    assert_eq!(
        name(&mut window).as_deref(),
        Some("fields.gpkg, layer east")
    );
    window.get_by_label("fields.gpkg, layer east");
    // Leaving the dialog leaves the polygons as they were.
    chosen(&mut window, &fields);
    click(&mut window, "Cancel");
    wait(&mut window, "the polygons", is_quiet);
    assert!(app(&mut window).polygon_layers_dialog.is_none());
    assert_eq!(
        name(&mut window).as_deref(),
        Some("fields.gpkg, layer east")
    );

    // One layer of polygons among others needs no question.
    let west = folder.path().join("west.gpkg");
    write_geopackage(&west, &[WELLS, WEST]);
    chosen(&mut window, &west);
    assert!(app(&mut window).polygon_layers_dialog.is_none());
    assert_eq!(name(&mut window).as_deref(), Some("west.gpkg, layer west"));
    // Without any, it says so.
    let wells = folder.path().join("wells.gpkg");
    write_geopackage(&wells, &[WELLS, GATE]);
    chosen(&mut window, &wells);
    let message = app(&mut window)
        .messages
        .last()
        .cloned()
        .unwrap_or_default();
    assert!(
        message.ends_with("wells.gpkg: none of its layers holds polygons"),
        "{message}"
    );
    assert_eq!(name(&mut window).as_deref(), Some("west.gpkg, layer west"));
}
