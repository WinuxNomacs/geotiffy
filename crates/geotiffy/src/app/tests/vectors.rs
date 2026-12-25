//! Layers of points, lines and polygons: opening them, their place on the map, projects and pictures.

use geotiffy_core::{
    ColourBy, Key as ValueKey, Label, LayerContent, MissingLook, PointShape, Project, ProjectLayer,
    Quantity, Ramp, Split, VectorStyle,
};

use super::*;

/// A square inside the raster that `test_files::write` makes, in degrees.
const SQUARE: &str = r#"{"type": "Polygon", "coordinates": [[[3.005, 44.985], [3.02, 44.985], [3.02, 44.995], [3.005, 44.995], [3.005, 44.985]]]}"#;
const LINE: &str = r#"{"type": "LineString", "coordinates": [[3.006, 44.986], [3.019, 44.994]]}"#;
const POINT: &str = r#"{"type": "Point", "coordinates": [3.01, 44.99]}"#;

fn write_geojson(path: &Path, geometries: &[&str]) {
    let features: Vec<String> = (geometries.iter())
        .map(|it| format!(r#"{{"type": "Feature", "properties": {{}}, "geometry": {it}}}"#))
        .collect();
    let all = features.join(", ");
    let text = format!(r#"{{"type": "FeatureCollection", "features": [{all}]}}"#);
    fs::write(path, text).unwrap();
}

fn vector(window: &mut Window, place: usize) -> LayerId {
    let layer = &app(window).map.layers()[place];
    assert!(matches!(layer.data, LayerData::Vector(_)), "not a vector");
    layer.id()
}

fn extent(window: &mut Window, place: usize) -> Area {
    let layer = vector(window, place);
    app(window).vector_extent(layer).expect("it has a place")
}

fn is_within(inner: &Area, outer: &Area) -> bool {
    inner.west >= outer.west
        && inner.east <= outer.east
        && inner.south >= outer.south
        && inner.north <= outer.north
}

#[test]
fn a_vector_file_alone_is_shown_whole_with_its_description() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("areas.geojson");
    write_geojson(&file, &[SQUARE, LINE, POINT]);
    let mut window = open(&[&file]);
    assert_eq!(layers(&mut window), ["areas"]);
    window
        .get_by_label("GeoJSON, 3 features, 1 with points, 1 with lines, 1 with polygons, WGS 84");
    let layer = vector(&mut window, 0);
    let app = app(&mut window);
    assert_eq!(app.map.crs().unwrap().epsg, Some(4326));
    // Drawn, and not only asked for.
    assert!(app.tiles.pictures(layer) > 0);
    assert!(app.vectors[&layer].problem.is_none());
    let view = app.here.view.unwrap().area(app.here.canvas);
    let all = app.everything().unwrap();
    assert!((all.west, all.north) == (3.005, 44.995), "{all:?}");
    assert!(is_within(&all, &view), "{view:?}");

    // Nothing that works on pixels is offered, and "Analyse" has the shape tools. "Edit" opens the tools for the features in the
    // panel "Edit".
    click(&mut window, "More for areas");
    assert!(window.query_by_label("Export").is_none());
    window.get_by_label("Zoom to layer");
    window.get_by_label("Analyse");
    click(&mut window, "Edit");
    let app = super::app(&mut window);
    assert!(app.vectors[&layer].edits.is_some());
    assert!(app.panels[crate::app::EDIT].is_open);
    assert_eq!(app.editing.features(), Some(layer));
}

#[test]
fn a_single_point_gets_a_view_and_is_drawn() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("spot.geojson");
    write_geojson(&file, &[POINT]);
    let mut window = open(&[&file]);
    let app = app(&mut window);
    let view = app.here.view.unwrap();
    assert!(view.scale.is_finite() && view.scale > 0.0, "{view:?}");
    // Far closer than the whole earth, which a point without a size would give.
    assert!(view.area(app.here.canvas).width() < 0.01);
    let layer = app.map.layers()[0].id();
    assert!(app.tiles.pictures(layer) > 0);
}

#[test]
fn a_raster_gives_the_map_its_system_and_the_vector_layer_follows() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_geojson(&at("areas.geojson"), &[SQUARE]);
    test_files::write(&at("heights.tif"), "ZSTD");
    let mut window = open(&[&at("areas.geojson")]);
    assert_eq!(extent(&mut window, 0).west, 3.005);
    app(&mut window).waiting.push_back(at("heights.tif"));
    wait(&mut window, "the raster", is_quiet);

    assert_eq!(layers(&mut window), ["heights", "areas"]);
    assert_eq!(app(&mut window).map.crs().unwrap().epsg, Some(32631));
    // The square lies on the raster, in metres now.
    let square = extent(&mut window, 1);
    let raster = Area {
        west: 500_000.0,
        south: 4_981_000.0,
        east: 503_000.0,
        north: 4_983_000.0,
    };
    assert!(is_within(&square, &raster), "{square:?}");
    assert!(square.width() > 1000.0);
    let app = app(&mut window);
    // The view shows the same place as before, and the tiles follow the pixels of the raster.
    let view = app.here.view.unwrap().area(app.here.canvas);
    assert!(is_within(&square, &view), "{view:?}");
    let division = app.division.unwrap();
    assert_eq!(division.corner, (500_000.0, 4_983_000.0));
    assert_eq!(division.unit, 10.0);
    assert!(app.tiles.count() > 0);
}

#[test]
fn a_chosen_coordinate_system_moves_vector_layers_and_stays_when_a_raster_comes_with_its_tiles() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_geojson(&at("areas.geojson"), &[SQUARE]);
    test_files::write(&at("heights.tif"), "ZSTD");
    let mut window = open(&[&at("areas.geojson")]);
    let context = window.ctx.clone();
    let mercator = Crs::from_epsg(3857).unwrap();
    app(&mut window).change_crs(mercator.clone(), &context);
    wait(&mut window, "the places", is_quiet);
    let square = extent(&mut window, 0);
    // Three degrees east are some 334 kilometres there.
    assert!((square.west - 334_500.0).abs() < 1000.0, "{square:?}");
    assert!(app(&mut window).tiles.count() > 0);

    app(&mut window).waiting.push_back(at("heights.tif"));
    wait(&mut window, "the raster", is_quiet);
    assert_eq!(app(&mut window).map.crs(), Some(&mercator));
    assert_eq!(extent(&mut window, 1), square);
    // The tiles were laid out for the square alone. Now they begin where the raster does, to show its pixels as they are.
    let app = app(&mut window);
    let raster = app.position(app.map.layers()[0].id()).unwrap();
    let division = app.division.unwrap();
    assert_eq!(division.corner, (raster.extent.west, raster.extent.north));
    assert_eq!(division.unit, raster.pixel_size);
}

#[test]
fn a_vector_layer_is_zoomed_to_reloaded_and_removed() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_geojson(&at("areas.geojson"), &[SQUARE]);
    test_files::write(&at("heights.tif"), "ZSTD");
    let mut window = open(&[&at("heights.tif"), &at("areas.geojson")]);
    assert_eq!(layers(&mut window), ["areas", "heights"]);
    window.get_by_label("GeoJSON, 1 feature, polygons, WGS 84");

    click(&mut window, "More for areas");
    click(&mut window, "Zoom to layer");
    let square = extent(&mut window, 0);
    let state = app(&mut window);
    let view = state.here.view.unwrap().area(state.here.canvas);
    assert!(is_within(&square, &view), "{view:?}");
    assert!(view.width() < 2.0 * square.width().max(square.height()) * 1000.0 / 700.0);
    assert!(view.width() < 3000.0);

    write_geojson(&at("areas.geojson"), &[SQUARE, POINT]);
    click(&mut window, "More for areas");
    click(&mut window, "Reload");
    wait(&mut window, "the file", is_quiet);
    window.get_by_label("GeoJSON, 2 features, 1 with points, 1 with polygons, WGS 84");
    // A file that can no longer be read leaves what was shown, with the reason.
    fs::write(at("areas.geojson"), "{").unwrap();
    click(&mut window, "More for areas");
    click(&mut window, "Reload");
    wait(&mut window, "the file", is_quiet);
    let layer = vector(&mut window, 0);
    assert!(app(&mut window).vectors[&layer].problem.is_some());
    assert_eq!(extent(&mut window, 0), square);

    click(&mut window, "More for areas");
    click(&mut window, "Remove from the map");
    window.run_steps(2);
    assert_eq!(layers(&mut window), ["heights"]);
    assert!(app(&mut window).vectors.is_empty());
}

#[test]
fn a_saved_picture_holds_the_vector_layers_and_never_replaces_their_files() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_geojson(&at("areas.geojson"), &[SQUARE]);
    test_files::write(&at("heights.tif"), "ZSTD");
    let mut window = open(&[&at("heights.tif"), &at("areas.geojson")]);
    let order = app(&mut window).order(1.0).unwrap();
    assert_eq!(order.layers.len(), 2);
    assert!(matches!(
        order.layers[1].content,
        saving::Content::Vector(..)
    ));
    saving::save(&order, &at("map.png"), false).unwrap();
    let with_it = fs::read(at("map.png")).unwrap();
    // A screen with two pixels to a point has lines of twice as many pixels.
    let width = |order: &saving::Order| match &order.layers[1].content {
        saving::Content::Vector(_, style) => (style.width, style.size),
        _ => panic!("not a vector"),
    };
    let fine = app(&mut window).order(2.0).unwrap();
    assert_eq!(width(&fine), (2.0 * width(&order).0, 2.0 * width(&order).1));

    click(&mut window, "Show areas");
    let order = app(&mut window).order(1.0).unwrap();
    assert_eq!(order.layers.len(), 1);
    saving::save(&order, &at("map.png"), true).unwrap();
    assert!(fs::read(at("map.png")).unwrap() != with_it);
}

/// A project of hills and, on top, a Shapefile that names no coordinate system.
fn project(folder: &Path) -> (PathBuf, Project, VectorStyle) {
    const UTM: u32 = 32617;
    let (hills, areas) = (folder.join("hills.tif"), folder.join("areas.shp"));
    test_files::write_hills(&hills, UTM, (500_000.0, 4_500_000.0), (2.0, -2.0));
    let outline = [
        (500_100.0, 4_499_700.0),
        (500_300.0, 4_499_700.0),
        (500_300.0, 4_499_900.0),
    ];
    test_files::write_shapefile(&areas, &[&outline], None);
    let style = VectorStyle {
        colour: [10, 200, 30],
        width: 3.0,
        size: 9.0,
        fill: 0.5,
        label: Some(Label {
            size: 17.0,
            colour: [200, 0, 90],
            ..Label::new(Quantity::Column("name".into()))
        }),
        ..VectorStyle::nth(0)
    };
    let crs = Crs::from_epsg(UTM).unwrap();
    let layers = vec![
        ProjectLayer {
            scales: Default::default(),
            shade: None,
            content: LayerContent::Vector {
                file: areas,
                style: style.clone(),
                assumed: Some(crs.clone()),
                table: None,
                layer: None,
            },
            name: "Fields".into(),
            is_visible: true,
            opacity: 0.75,
        },
        ProjectLayer {
            scales: Default::default(),
            shade: None,
            content: LayerContent::File {
                style: geotiffy_core::Raster::open(&hills)
                    .unwrap()
                    .first_style()
                    .unwrap(),
                file: hills,
                layer: None,
            },
            name: "Hills".into(),
            is_visible: true,
            opacity: 1.0,
        },
    ];
    let project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: Some(crs),
        view: None,
        layers,
    };
    let file = folder.join("fields.geotiffy");
    project.save(&file, false).unwrap();
    (file, project, style)
}

#[test]
fn a_project_brings_its_vector_layers_back_as_they_looked() {
    let folder = tempfile::tempdir().unwrap();
    let (file, project, style) = project(folder.path());
    let mut window = window();
    app(&mut window).waiting.push_back(file);
    wait(&mut window, "the project", is_quiet);
    assert_eq!(layers(&mut window), ["Fields", "Hills"]);
    let layer = &app(&mut window).map.layers()[0];
    assert_eq!(layer.opacity, 0.75);
    let LayerData::Vector(data) = &layer.data else {
        panic!("not a vector")
    };
    assert_eq!(data.style, style);
    assert_eq!(data.assumed.as_ref().unwrap().epsg, Some(32617));
    // Placed by the system that the project says its numbers are in.
    assert_eq!(extent(&mut window, 0).west, 500_100.0);
    assert!(app(&mut window).messages.is_empty());
    assert!(!app(&mut window).project_has_changes());
    assert_eq!(app(&mut window).current_project().layers, project.layers);

    let id = vector(&mut window, 0);
    let state = app(&mut window);
    let Some(LayerData::Vector(data)) = state.map.layer_mut(id).map(|it| &mut it.data) else {
        panic!("not a vector")
    };
    data.style.width = 1.0;
    assert!(state.project_has_changes());
}

#[test]
fn a_vector_layer_whose_file_is_missing_keeps_its_look_until_the_file_is_found() {
    let folder = tempfile::tempdir().unwrap();
    let (file, project, style) = project(folder.path());
    let at = |name: &str| folder.path().join(name);
    for ending in ["shp", "shx", "dbf"] {
        let _ = fs::rename(
            at(&format!("areas.{ending}")),
            at(&format!("moved.{ending}")),
        );
    }
    let mut window = window();
    app(&mut window).waiting.push_back(file);
    wait(&mut window, "the project", is_quiet);
    assert_eq!(layers(&mut window), ["Fields", "Hills"]);
    let missing = app(&mut window).map.layers()[0].id();
    let LayerData::Missing(data) = &app(&mut window).map.layers()[0].data else {
        panic!("not missing");
    };
    assert_eq!(data.file, at("areas.shp"));
    let MissingLook::Vector { style: kept, .. } = &data.look else {
        panic!("not the look of a vector layer")
    };
    assert_eq!(*kept, style);
    // Saved again, the project names the file and its look as before.
    assert!(!app(&mut window).project_has_changes());
    assert_eq!(app(&mut window).current_project().layers, project.layers);

    let context = window.ctx.clone();
    let found = at("moved.shp");
    app(&mut window).find_file_with(missing, &context, move || Ok(Some(found)));
    wait(&mut window, "the file", is_quiet);
    assert_eq!(layers(&mut window), ["Fields", "Hills"]);
    let layer = &app(&mut window).map.layers()[0];
    let LayerData::Vector(data) = &layer.data else {
        panic!("still missing");
    };
    assert_eq!(
        (data.info.path.clone(), data.style.clone()),
        (at("moved.shp"), style)
    );
    assert_eq!(layer.opacity, 0.75);
    assert_eq!(extent(&mut window, 0).west, 500_100.0);
}

#[test]
fn a_tile_is_drawn_with_lines_as_wide_as_asked_in_the_middle_of_its_sizes() {
    let style = VectorStyle::nth(0);
    let drawn = crate::app::vectors::for_tiles(style.clone(), 2.0);
    // A tile is shown at between half its size and all of it.
    let (narrowest, widest) = (drawn.width * 0.5, drawn.width);
    let asked = style.width * 2.0;
    assert!((narrowest * widest - asked * asked).abs() < 1e-3);
    assert!((drawn.size / drawn.width - style.size / style.width).abs() < 1e-6);
    // The widths a file gives its features grow alike.
    assert!((drawn.look_scale / drawn.width - style.look_scale / style.width).abs() < 1e-6);
    assert_eq!((drawn.colour, drawn.fill), (style.colour, style.fill));
}

#[test]
fn a_vector_file_that_cannot_be_read_is_a_message_and_no_layer() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("broken.geojson");
    fs::write(&file, "{").unwrap();
    let mut window = open(&[&file]);
    assert!(layers(&mut window).is_empty());
    window.get_by_label_contains("broken.geojson");
    let app = app(&mut window);
    assert_eq!(app.messages.len(), 1);
    assert!(app.recent.is_empty() && app.vectors.is_empty());
}

fn degrees() -> [(f64, f64); 3] {
    [(3.005, 44.985), (3.02, 44.985), (3.02, 44.995)]
}

#[test]
fn a_reloaded_file_that_names_a_coordinate_system_gives_it_to_the_map() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write_shapefile(&at("areas.shp"), &[&degrees()], None);
    test_files::write(&at("heights.tif"), "ZSTD");
    let mut window = open(&[&at("areas.shp")]);
    assert!(app(&mut window).map.crs().is_none());
    window.get_by_label_contains("no coordinate system");

    for ending in ["shp", "shx", "dbf"] {
        fs::remove_file(at(&format!("areas.{ending}"))).unwrap();
    }
    test_files::write_shapefile(&at("areas.shp"), &[&degrees()], Some(4326));
    click(&mut window, "More for areas");
    click(&mut window, "Reload");
    wait(&mut window, "the file", is_quiet);
    assert_eq!(app(&mut window).map.crs().unwrap().epsg, Some(4326));
    assert_eq!(extent(&mut window, 0).west, 3.005);

    // A raster takes the map over, and the layer follows to where its degrees are in metres.
    app(&mut window).waiting.push_back(at("heights.tif"));
    wait(&mut window, "the raster", is_quiet);
    assert_eq!(app(&mut window).map.crs().unwrap().epsg, Some(32631));
    let west = extent(&mut window, 1).west;
    assert!((500_000.0..503_000.0).contains(&west), "{west}");
}

#[test]
fn reading_a_file_again_and_placing_it_do_not_lose_each_other() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("areas.geojson");
    write_geojson(&file, &[SQUARE]);
    let mut window = open(&[&file]);
    let context = window.ctx.clone();
    let layer = vector(&mut window, 0);

    // Read again while the map changes: the file is read all the same, and placed.
    write_geojson(&file, &[SQUARE, POINT]);
    app(&mut window).reload_vector(layer, &context);
    app(&mut window).place_vectors_again(&context);
    wait(&mut window, "the file", is_quiet);
    let shown = &app(&mut window).vectors[&layer];
    assert_eq!(shown.features.info().features, 2);
    assert!(shown.placed.is_ok() && shown.problem.is_none());

    // Read again in vain while it is being placed: what is in memory gets its place, and the reason stays.
    fs::write(&file, "{").unwrap();
    app(&mut window).place_vectors_again(&context);
    app(&mut window).reload_vector(layer, &context);
    wait(&mut window, "the file", is_quiet);
    let shown = &app(&mut window).vectors[&layer];
    assert!(shown.placed.is_ok(), "it is still being placed");
    assert!(shown.problem.is_some());
    assert_eq!(shown.features.info().features, 2);
}

#[test]
fn a_file_placed_while_the_map_changes_ends_where_the_map_is() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("areas.geojson");
    write_geojson(&file, &[SQUARE]);
    let other = folder.path().join("first.geojson");
    write_geojson(&other, &[POINT]);
    let mut window = open(&[&other]);
    let context = window.ctx.clone();
    app(&mut window).open_vector(file, None, None, None, &context);
    app(&mut window).change_crs(Crs::from_epsg(3857).unwrap(), &context);
    wait(&mut window, "the places", is_quiet);
    assert_eq!(layers(&mut window), ["areas", "first"]);
    let square = extent(&mut window, 0);
    assert!((square.west - 334_500.0).abs() < 1000.0, "{square:?}");
}

#[test]
fn a_raster_without_a_coordinate_system_takes_the_tiles_over_too() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let outline = [(1.0, -1.0), (3.0, -1.0), (3.0, -3.0)];
    test_files::write_shapefile(&at("areas.shp"), &[&outline], None);
    test_files::write_numbers(&at("scan.tif"), (4, 4), &[7_u8; 16]);
    let mut window = open(&[&at("areas.shp")]);
    assert_eq!(app(&mut window).division.unwrap().corner, (1.0, -1.0));
    app(&mut window).waiting.push_back(at("scan.tif"));
    wait(&mut window, "the raster", is_quiet);
    let app = app(&mut window);
    assert!(app.map.crs().is_none());
    let division = app.division.unwrap();
    assert_eq!((division.corner, division.unit), ((0.0, 0.0), 1.0));
    let layer = app.map.layers()[1].id();
    assert!(app.tiles.pictures(layer) > 0);
}

#[test]
fn a_small_layer_far_from_another_can_be_seen_large() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let near = [
        (500_000.0, 4_000_000.0),
        (500_100.0, 4_000_000.0),
        (500_100.0, 4_000_100.0),
    ];
    let far = [
        (1_500_000.0, 4_000_000.0),
        (1_500_100.0, 4_000_000.0),
        (1_500_100.0, 4_000_100.0),
    ];
    test_files::write_shapefile(&at("near.shp"), &[&near], Some(32631));
    test_files::write_shapefile(&at("far.shp"), &[&far], Some(32631));
    let mut window = open(&[&at("near.shp"), &at("far.shp")]);
    let app = app(&mut window);
    let (finest, coarsest) = app.scales(app.here.canvas).unwrap();
    // A centimetre in a point, where a hundred metres are all there is to one of them.
    assert!(finest < 0.01, "{finest}");
    assert!(coarsest > 1000.0, "{coarsest}");
}

#[test]
fn a_project_without_a_coordinate_system_is_unchanged_once_a_raster_has_set_it() {
    let folder = tempfile::tempdir().unwrap();
    let (file, mut project, _) = project(folder.path());
    // The raster on top, so that the vector layer below is opened first and sets the system for a moment.
    project.layers.reverse();
    project.crs = None;
    let LayerContent::Vector {
        file: areas,
        assumed,
        ..
    } = &mut project.layers[1].content
    else {
        panic!("not a vector")
    };
    *assumed = None;
    test_files::write_shapefile(areas, &[&degrees()], Some(4326));
    project.save(&file, true).unwrap();
    let mut window = window();
    app(&mut window).waiting.push_back(file);
    wait(&mut window, "the project", is_quiet);
    assert_eq!(layers(&mut window), ["Hills", "Fields"]);
    assert_eq!(app(&mut window).map.crs().unwrap().epsg, Some(32617));
    assert!(!app(&mut window).project_has_changes());
}

#[test]
fn a_file_of_the_wrong_kind_leaves_a_missing_layer_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let (file, _, style) = project(folder.path());
    let at = |name: &str| folder.path().join(name);
    fs::remove_file(at("areas.shp")).unwrap();
    let mut window = window();
    app(&mut window).waiting.push_back(file);
    wait(&mut window, "the project", is_quiet);
    let missing = app(&mut window).map.layers()[0].id();
    let context = window.ctx.clone();
    // A raster, under a name that vector files have.
    fs::copy(at("hills.tif"), at("wrong.geojson")).unwrap();
    let found = at("wrong.geojson");
    app(&mut window).find_file_with(missing, &context, move || Ok(Some(found)));
    wait(&mut window, "the file", is_quiet);
    assert_eq!(layers(&mut window), ["Fields", "Hills"]);
    let LayerData::Missing(data) = &app(&mut window).map.layers()[0].data else {
        panic!("not missing");
    };
    assert_eq!(data.file, at("areas.shp"));
    let MissingLook::Vector {
        style: kept,
        assumed,
        ..
    } = &data.look
    else {
        panic!("not the look of a vector layer")
    };
    assert_eq!(
        (kept.clone(), assumed.as_ref().unwrap().epsg),
        (style, Some(32617))
    );
    window.get_by_label_contains("wrong.geojson");
    assert!(!app(&mut window).project_has_changes());
}

#[test]
fn a_vector_layer_of_a_project_whose_reading_is_stopped_keeps_its_place() {
    let folder = tempfile::tempdir().unwrap();
    let (file, project, _) = project(folder.path());
    let mut window = window();
    let context = window.ctx.clone();
    app(&mut window).waiting.push_back(file);
    // Not `wait`, whose last step would take the file in.
    for _ in 0..2000 {
        if app(&mut window).opening_vector.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
        window.step();
    }
    assert!(app(&mut window).opening_vector.is_some());
    app(&mut window).act(Action::GiveUpOpening, &context, None);
    wait(&mut window, "the project", is_quiet);
    assert_eq!(layers(&mut window), ["Fields", "Hills"]);
    let LayerData::Missing(data) = &app(&mut window).map.layers()[0].data else {
        panic!("not missing");
    };
    assert_eq!(data.reason, "Its opening was stopped.");
    assert_eq!(app(&mut window).current_project().layers, project.layers);
}

/// While the layers of such a project open, the map has the system of each in turn, which is no change. What the user
/// chooses meanwhile is one.
#[test]
fn a_coordinate_system_chosen_while_a_project_without_one_opens_is_a_change() {
    let folder = tempfile::tempdir().unwrap();
    let (file, mut project, _) = project(folder.path());
    project.crs = None;
    project.save(&file, true).unwrap();
    let mut window = window();
    app(&mut window).waiting.push_back(file);
    wait(&mut window, "the project to begin", |app| {
        app.project.is_some()
    });
    let context = window.ctx.clone();
    app(&mut window).change_crs(Crs::from_epsg(3857).unwrap(), &context);
    wait(&mut window, "the project", is_quiet);
    assert_eq!(app(&mut window).map.crs().unwrap().epsg, Some(3857));
    assert!(app(&mut window).project_has_changes());
}

#[test]
fn the_tiles_follow_the_vector_layers_once_the_last_raster_has_gone() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_geojson(&at("areas.geojson"), &[SQUARE]);
    test_files::write(&at("heights.tif"), "ZSTD");
    let mut window = open(&[&at("heights.tif"), &at("areas.geojson")]);
    assert_eq!(layers(&mut window), ["areas", "heights"]);
    assert!(!app(&mut window).division_is_of_vectors);
    let of_raster = app(&mut window).division.unwrap().corner;
    let raster = app(&mut window).map.layers()[1].id();
    app(&mut window).remove(raster);
    wait(&mut window, "the tiles", is_quiet);
    let square = extent(&mut window, 0);
    let app = app(&mut window);
    assert!(app.division_is_of_vectors);
    let corner = app.division.unwrap().corner;
    assert_ne!(corner, of_raster);
    assert_eq!(corner, (square.west, square.north));
    assert!(app.tiles.pictures(app.map.layers()[0].id()) > 0);
}

/// Where a place on the map lies in the window, from the middle of the map.
fn from_middle(window: &mut Window, place: (f64, f64)) -> (f32, f32) {
    let app = app(window);
    let at = app.here.view.unwrap().to_window(app.here.canvas, place) - app.here.canvas.center();
    (at.x, at.y)
}

fn click_at(window: &mut Window, place: (f64, f64)) {
    let (x, y) = from_middle(window, place);
    click_map(window, x, y);
    wait(window, "what lies there", is_quiet);
}

#[test]
fn a_click_tells_what_each_feature_there_holds_from_the_top_down() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let square = |west: f64, south: f64, side: f64| {
        let (east, north) = (west + side, south + side);
        format!(
            r#"{{"type": "Polygon", "coordinates": [[[{west}, {south}], [{east}, {south}], [{east}, {north}], [{west}, {north}], [{west}, {south}]]]}}"#
        )
    };
    let feature = |geometry: &str, properties: &str| {
        format!(r#"{{"type": "Feature", "properties": {properties}, "geometry": {geometry}}}"#)
    };
    let fields = [
        feature(
            &square(3.0, 45.0, 0.02),
            r#"{"name": "North", "trees": 12, "yield": 3.5}"#,
        ),
        feature(
            &square(3.005, 45.005, 0.01),
            r#"{"name": "Garden", "trees": null, "yield": 0.25}"#,
        ),
    ];
    let text = |features: &[String]| {
        format!(
            r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
            features.join(", ")
        )
    };
    fs::write(at("fields.geojson"), text(&fields)).unwrap();
    let well = feature(
        r#"{"type": "Point", "coordinates": [3.01, 45.01, 12.5]}"#,
        r#"{"depth": 8}"#,
    );
    fs::write(at("wells.geojson"), text(&[well])).unwrap();
    let mut window = open(&[&at("fields.geojson"), &at("wells.geojson")]);
    assert_eq!(layers(&mut window), ["wells", "fields"]);

    // On the well, which lies in the garden, which lies in the field.
    click_at(&mut window, (3.01, 45.01));
    let told = |window: &mut Window| -> Vec<(String, Vec<String>)> {
        let app = app(window);
        let found = app.identified.as_ref().unwrap().features().iter();
        found
            .map(|found| {
                let name = app.map.layer(found.layer).unwrap().name.clone();
                let features = found.features.iter();
                let features = features.map(|feature| {
                    let entries = feature.entries.iter();
                    let entries: Vec<String> = entries
                        .map(|(name, entry)| format!("{name}={}", entry.as_deref().unwrap_or("-")))
                        .collect();
                    let height = feature.height.as_ref();
                    let height = height
                        .map(|(name, text)| format!(" {name} {text}"))
                        .unwrap_or_default();
                    format!("{}: {}{height}", feature.kind, entries.join(" "))
                });
                (name, features.collect())
            })
            .collect()
    };
    assert_eq!(
        told(&mut window),
        [
            (
                "wells".to_owned(),
                vec!["Points: depth=8 Height 12.5".to_owned()]
            ),
            (
                "fields".to_owned(),
                vec![
                    "Polygon: name=Garden trees=- yield=0.25".to_owned(),
                    "Polygon: name=North trees=12 yield=3.5".to_owned()
                ]
            ),
        ]
    );
    for shown in [
        "wells", "Points", "depth", "Height", "12.5", "Garden", "North", "nothing",
    ] {
        assert!(window.query_all_by_label(shown).next().is_some(), "{shown}");
    }

    // Near the well, but not within a few points of it: the fields alone. Beside all of it: nothing.
    click_at(&mut window, (3.0115, 45.0115));
    assert_eq!(told(&mut window)[0].1.len(), 0);
    assert_eq!(told(&mut window)[1].1.len(), 2);
    click_at(&mut window, (3.002, 45.002));
    assert_eq!(
        told(&mut window)[1].1,
        ["Polygon: name=North trees=12 yield=3.5"]
    );
    click_at(&mut window, (2.9995, 45.01));
    assert!(
        told(&mut window)
            .iter()
            .all(|(_, features)| features.is_empty())
    );
    window.get_by_label("No layer here.");

    // A hidden layer is not asked.
    let fields = vector(&mut window, 1);
    app(&mut window).map.layer_mut(fields).unwrap().is_visible = false;
    click_at(&mut window, (3.01, 45.01));
    assert_eq!(told(&mut window).len(), 1);
}

#[test]
fn of_many_features_at_a_place_ten_are_told_and_the_others_counted() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("stack.geojson");
    write_geojson(&file, &[SQUARE; 13]);
    let mut window = open(&[&file]);
    click_at(&mut window, (3.012, 44.99));
    let found = app(&mut window).identified.as_ref().unwrap().features()[0]
        .features
        .len();
    assert_eq!(found, 10);
    window.get_by_label("And 3 more features here.");
}

fn found_at_the_click(window: &mut Window) -> Vec<usize> {
    let identified = app(window).identified.as_ref().unwrap();
    let found = identified.features().iter();
    found.map(|found| found.features.len()).collect()
}

#[test]
fn features_that_are_not_told_are_counted_only_for_layers_that_are_still_there() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_geojson(&at("stack.geojson"), &[SQUARE; 13]);
    write_geojson(&at("pile.geojson"), &[SQUARE; 2]);
    let mut window = open(&[&at("stack.geojson"), &at("pile.geojson")]);
    assert_eq!(layers(&mut window), ["pile", "stack"]);
    click_at(&mut window, (3.012, 44.99));
    assert_eq!(found_at_the_click(&mut window), [2, 8]);
    window.get_by_label("And 5 more features here.");

    click(&mut window, "More for stack");
    click(&mut window, "Remove from the map");
    window.run_steps(2);
    assert!(window.query_by_label("And 5 more features here.").is_none());
}

#[test]
fn what_lies_near_enough_to_a_click_follows_from_the_map_as_it_was_clicked() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("spots.geojson");
    let other = r#"{"type": "Point", "coordinates": [3.012, 44.99]}"#;
    write_geojson(&file, &[POINT, other]);
    let mut window = open(&[&file]);
    click_at(&mut window, (3.01, 44.99));
    assert_eq!(found_at_the_click(&mut window), [1]);

    // Seen from far away, the other point is a few points of the window from the place. It was not when the click was made.
    let state = app(&mut window);
    let mut view = state.here.view.unwrap();
    view.scale *= 300.0;
    state.here.view = Some(view);
    click(&mut window, "More for spots");
    click(&mut window, "Reload");
    wait(&mut window, "the file", is_quiet);
    assert_eq!(found_at_the_click(&mut window), [1]);
}

#[test]
fn a_point_is_hit_by_its_size_and_not_by_the_width_of_lines_and_long_names_are_cut() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("spot.geojson");
    let name = "n".repeat(400);
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{{"type": "Feature", "properties": {{"{name}": "a\tb"}}, "geometry": {POINT}}}]}}"#
    );
    fs::write(&file, text).unwrap();
    let mut window = open(&[&file]);
    let layer = vector(&mut window, 0);
    let wide_lines = VectorStyle {
        width: 80.0,
        size: 2.0,
        ..look(&mut window)
    };
    let context = window.ctx.clone();
    app(&mut window).change_vector_style(layer, wide_lines, &context);
    wait(&mut window, "the tiles", is_quiet);
    let (x, y) = from_middle(&mut window, (3.01, 44.99));
    click_map(&mut window, x + 20.0, y);
    wait(&mut window, "what lies there", is_quiet);
    assert_eq!(found_at_the_click(&mut window), [0]);

    click_map(&mut window, x + 3.0, y);
    wait(&mut window, "what lies there", is_quiet);
    assert_eq!(found_at_the_click(&mut window), [1]);
    // The name of a column up to 300 characters, and a text without what is not printed.
    window.get_by_label(&format!("{}...", "n".repeat(300)));
    window.get_by_label("a b");
}

#[test]
fn a_rule_from_elsewhere_for_a_column_that_is_missing_or_holds_text_is_kept_and_explained() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = open_fields(folder.path());
    let (layer, context) = (vector(&mut window, 0), window.ctx.clone());
    let ramp = |column: &str| ColourBy::Ramp {
        of: Quantity::Column(column.into()),
        ramp: Ramp::Magma,
        is_reversed: false,
        low: 0.0,
        high: 1.0,
    };
    let give = |window: &mut Window, colours: ColourBy| {
        let style = VectorStyle {
            colours,
            ..look(window)
        };
        app(window).change_vector_style(layer, style, &context);
        wait(window, "the tiles", is_quiet);
    };
    let offered = |window: &mut Window, entry: &str| {
        let list = window.get_by_role_and_label(egui::Role::ComboBox, "Show as:");
        list.click();
        window.run_steps(4);
        let is_there = window
            .query_by_role_and_label(egui::Role::Button, entry)
            .is_some();
        window.key_press(Key::Escape);
        window.run_steps(2);
        is_there
    };

    give(&mut window, ramp("gone"));
    window.get_by_label_contains("The file has no such column");
    // Nothing that would need its values, which would lose the rule.
    assert!(!offered(&mut window, "A colour for each value"));
    choose(&mut window, "Show as:", "Classes");
    assert!(matches!(
        look(&mut window).colours,
        ColourBy::Classes { of: Quantity::Column(name), .. } if name == "gone"
    ));

    give(&mut window, ramp("kind"));
    window.get_by_label_contains("The column holds text");
    assert!(offered(&mut window, "A colour for each value"));
    choose(&mut window, "Show as:", "A colour for each value");
    assert!(matches!(
        look(&mut window).colours,
        ColourBy::Values { column, values, .. } if column == "kind" && values.len() == 2
    ));
    assert!(
        window
            .query_by_label_contains("The column holds text")
            .is_none()
    );
}

#[test]
fn what_is_told_at_a_click_follows_the_layers_and_their_sizes_as_they_change() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_geojson(&at("pile.geojson"), &[SQUARE; 2]);
    write_geojson(&at("stack.geojson"), &[SQUARE; 13]);
    write_geojson(&at("spot.geojson"), &[POINT]);
    let mut window = open(&[
        &at("spot.geojson"),
        &at("pile.geojson"),
        &at("stack.geojson"),
    ]);
    assert_eq!(layers(&mut window), ["stack", "pile", "spot"]);
    // Twelve points beside the point, inside the squares: the top layer uses up what is told.
    let (x, y) = from_middle(&mut window, (3.01, 44.99));
    click_map(&mut window, x + 12.0, y);
    wait(&mut window, "what lies there", is_quiet);
    assert_eq!(found_at_the_click(&mut window), [10, 0, 0]);
    window.get_by_label("And 5 more features here.");

    click(&mut window, "More for stack");
    click(&mut window, "Remove from the map");
    wait(&mut window, "what lies there", is_quiet);
    assert_eq!(found_at_the_click(&mut window), [2, 0]);

    // A point that grows comes within reach of the place.
    let (spot, context) = (vector(&mut window, 1), window.ctx.clone());
    let large = VectorStyle {
        size: 30.0,
        ..VectorStyle::nth(0)
    };
    app(&mut window).change_vector_style(spot, large, &context);
    wait(&mut window, "what lies there", is_quiet);
    assert_eq!(found_at_the_click(&mut window), [2, 1]);
}

/// Three squares side by side, with a text, a whole number and a number with decimals each.
fn write_fields(path: &Path) {
    let field = |west: f64, kind: &str, trees: u32, share: f64| {
        let east = west + 0.004;
        format!(
            r#"{{"type": "Feature", "properties": {{"kind": "{kind}", "trees": {trees}, "share": {share}}}, "geometry": {{"type": "Polygon", "coordinates": [[[{west}, 44.985], [{east}, 44.985], [{east}, 44.995], [{west}, 44.995], [{west}, 44.985]]]}}}}"#
        )
    };
    let all = [
        field(3.005, "wood", 10, 0.25),
        field(3.010, "field", 20, 0.5),
        field(3.015, "wood", 40, 1.0),
    ];
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        all.join(", ")
    );
    fs::write(path, text).unwrap();
}

fn look(window: &mut Window) -> VectorStyle {
    match &app(window).map.layers()[0].data {
        LayerData::Vector(vector) => vector.style.clone(),
        _ => panic!("not a vector"),
    }
}

fn open_fields(folder: &Path) -> Window {
    let file = folder.join("fields.geojson");
    write_fields(&file);
    let mut window = open(&[&file]);
    click(&mut window, "More for fields");
    click(&mut window, "Style");
    window
}

#[test]
fn the_panel_gives_a_vector_layer_its_width_size_shape_and_fill_and_draws_it_anew() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = open_fields(folder.path());
    let layer = vector(&mut window, 0);
    let drawn = |window: &mut Window| app(window).vectors[&layer].version.style;
    let (before, first) = (drawn(&mut window), look(&mut window));
    assert_eq!(first.shape, PointShape::Circle);

    choose(&mut window, "Points as:", "Squares");
    type_number(&mut window, "Line width:", "3");
    type_number(&mut window, "Point size:", "9");
    type_number(&mut window, "Fill:", "60");
    let chosen = look(&mut window);
    assert_eq!(chosen.shape, PointShape::Square);
    assert_eq!((chosen.width, chosen.size, chosen.fill), (3.0, 9.0, 0.6));
    assert_eq!(chosen.colour, first.colour);
    assert!(drawn(&mut window) > before);
    assert!(app(&mut window).tiles.pictures(layer) > 0);

    // More than can be drawn is not taken.
    type_number(&mut window, "Line width:", "500");
    assert_eq!(look(&mut window).width, VectorStyle::WIDEST);
    // Looking at the panel changes nothing.
    let settled = drawn(&mut window);
    window.run_steps(5);
    assert_eq!(drawn(&mut window), settled);
}

#[test]
fn the_panel_says_where_the_3d_view_draws_a_layer_and_raises_polygons_by_a_height_or_a_column() {
    use geotiffy_core::{HIGHEST_RAISE, In3d, Raise};

    let folder = tempfile::tempdir().unwrap();
    let mut window = open_fields(folder.path());
    let no_heights = "The file has no heights, so that it lies on the ground.";
    assert_eq!(look(&mut window).in_3d, In3d::AtHeights);
    window.get_by_label(no_heights);

    choose(&mut window, "In 3D:", "On the ground");
    assert_eq!(look(&mut window).in_3d, In3d::OnGround);
    assert!(window.query_by_label(no_heights).is_none());

    choose(&mut window, "In 3D:", "Polygons raised");
    assert_eq!(look(&mut window).in_3d, In3d::Raised(Raise::By(10.0)));
    type_number(&mut window, "Height:", "25");
    assert_eq!(look(&mut window).in_3d, In3d::Raised(Raise::By(25.0)));
    // No higher than the 3D view raises them.
    type_number(&mut window, "Height:", "999999");
    assert_eq!(
        look(&mut window).in_3d,
        In3d::Raised(Raise::By(HIGHEST_RAISE))
    );

    choose(&mut window, "Raised by:", "trees");
    assert_eq!(
        look(&mut window).in_3d,
        In3d::Raised(Raise::Column("trees".into()))
    );
    window.get_by_label_contains("Each polygon is raised by its number there");
    assert!(window.query_by_label("Height:").is_none());
    // Choosing it again keeps the column.
    choose(&mut window, "In 3D:", "Polygons raised");
    assert_eq!(
        look(&mut window).in_3d,
        In3d::Raised(Raise::Column("trees".into()))
    );
}

#[test]
fn the_panel_gives_a_vector_layer_labels_which_the_map_draws_for_its_view() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = open_fields(folder.path());
    let layer = vector(&mut window, 0);
    let label = |window: &mut Window| look(window).label;
    let counts = |window: &mut Window| app(window).here.labels.counts(layer).cloned();
    let seen = |window: &mut Window| {
        let app = app(window);
        app.here.view.unwrap().area(app.here.canvas)
    };
    assert_eq!((label(&mut window), counts(&mut window)), (None, None));
    // Flat features have no heights to label by.
    let list = window.get_by_role_and_label(egui::Role::ComboBox, "Label by:");
    list.click();
    window.run_steps(4);
    assert!(window.query_by_label("The height").is_none());
    window.key_press(Key::Escape);
    window.run_steps(2);
    assert!(window.query_by_label("Text size:").is_none());

    choose(&mut window, "Label by:", "kind");
    let by_kind = Label::new(Quantity::Column("kind".into()));
    assert_eq!(label(&mut window), Some(by_kind.clone()));
    // Drawn for what the window shows, as a picture of its own, and each field has its label.
    let shown = |shown: usize| {
        Some(Ok(labels::Counts {
            shown,
            left_out: 0,
            with_unknown_letters: 0,
        }))
    };
    assert_eq!(counts(&mut window), shown(3));
    let drawn = app(&mut window).here.labels.drawn(layer);
    assert_eq!(drawn, Some((seen(&mut window), true)));
    assert!(window.query_by_label_contains("left out").is_none());
    // The picture lies over the map, as see-through as the layer. Until that of another view is ready, it moves with
    // the map.
    let shape = |window: &mut Window, opacity: f32, moved: f32, newer: u64| {
        let context = window.ctx.clone();
        let app = app(window);
        let (shown, canvas) = (&app.vectors[&layer], app.here.canvas);
        let mut view = app.here.view.unwrap();
        view.centre.0 += f64::from(moved) * view.scale;
        let LayerData::Vector(data) = &app.map.layer(layer).unwrap().data else {
            panic!("not a vector")
        };
        let mut version = shown.version;
        version.style += newer;
        let from = labels::From {
            of: labels::Labelled::Features {
                features: shown.placed.as_ref().unwrap(),
                style: &data.style,
            },
            version,
            opacity,
        };
        let shape = app
            .here
            .labels
            .draw(layer, from, (canvas, view), &context)?;
        let egui::Shape::Mesh(mesh) = shape else {
            panic!("not a picture")
        };
        let corners = (mesh.vertices[0].pos, mesh.vertices[3].pos);
        Some((
            corners.0 - canvas.min,
            corners.1 - canvas.max,
            mesh.vertices[0].color,
        ))
    };
    let (left, right, tint) = shape(&mut window, 1.0, 0.0, 0).unwrap();
    assert!(
        left.length() < 0.01 && right.length() < 0.01,
        "{left:?} {right:?}"
    );
    assert_eq!(tint, egui::Color32::WHITE);
    let (left, right, tint) = shape(&mut window, 0.5, 40.0, 0).unwrap();
    assert!((left.x + 40.0).abs() < 0.01 && (right.x + 40.0).abs() < 0.01 && left.y.abs() < 0.01);
    assert_eq!(tint, egui::Color32::from_white_alpha(128));
    wait(&mut window, "the labels", is_quiet);
    // Labels of what the layer was before are not shown over what it is now.
    assert!(shape(&mut window, 1.0, 0.0, 1).is_none());
    wait(&mut window, "the labels", is_quiet);

    // The size and the colour stay when the labels are of another column.
    type_number(&mut window, "Text size:", "20");
    choose(&mut window, "Label by:", "trees");
    let by_trees = Label {
        size: 20.0,
        ..Label::new(Quantity::Column("trees".into()))
    };
    assert_eq!(label(&mut window), Some(by_trees));
    // No larger than can be drawn.
    type_number(&mut window, "Text size:", "500");
    assert_eq!(label(&mut window).unwrap().size, Label::LARGEST);
    type_number(&mut window, "Text size:", "13");

    // The map is moved: the labels are drawn for where it is now.
    let before = seen(&mut window);
    app(&mut window).here.view.as_mut().unwrap().centre.0 += 0.002;
    wait(&mut window, "the labels", is_quiet);
    let now = seen(&mut window);
    assert!(now.west > before.west);
    assert_eq!(app(&mut window).here.labels.drawn(layer), Some((now, true)));
    // From far away the fields lie in one place, and one label is left of three, which the panel says.
    app(&mut window).here.view.as_mut().unwrap().scale *= 200.0;
    wait(&mut window, "the labels", is_quiet);
    let far = Some(Ok(labels::Counts {
        shown: 1,
        left_out: 2,
        with_unknown_letters: 0,
    }));
    assert_eq!(counts(&mut window), far);
    window.get_by_label_contains("2 labels are left out here");
    // Where the view shows none of the layer, there is no picture.
    app(&mut window).here.view.as_mut().unwrap().centre.0 += 50.0;
    wait(&mut window, "the labels", is_quiet);
    assert_eq!(counts(&mut window), shown(0));
    assert!(!app(&mut window).here.labels.drawn(layer).unwrap().1);

    // A picture of the map has them at the size of its pixels.
    let size = |window: &mut Window, scale: f32| {
        let order = app(window).order(scale).unwrap();
        match &order.layers[0].content {
            saving::Content::Vector(_, style) => style.label.as_ref().unwrap().size,
            _ => panic!("not a vector"),
        }
    };
    assert_eq!(
        (size(&mut window, 1.0), size(&mut window, 2.0)),
        (13.0, 26.0)
    );

    // Without labels, nothing is kept of them.
    choose(&mut window, "Label by:", "None");
    assert_eq!((label(&mut window), counts(&mut window)), (None, None));
    assert!(app(&mut window).here.labels.drawn(layer).is_none());
}

#[test]
fn the_panel_says_which_labels_cannot_be_written_or_have_no_column() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("woods.geojson");
    let wood = |west: f64, name: &str| {
        let east = west + 0.004;
        format!(
            r#"{{"type": "Feature", "properties": {{"name": "{name}"}}, "geometry": {{"type": "Polygon", "coordinates": [[[{west}, 44.985], [{east}, 44.985], [{east}, 44.995], [{west}, 44.995], [{west}, 44.985]]]}}}}"#
        )
    };
    let all = [wood(3.005, "Oak wood"), wood(3.010, "\u{68ee}\u{6797}")].join(", ");
    let text = format!(r#"{{"type": "FeatureCollection", "features": [{all}]}}"#);
    fs::write(&file, text).unwrap();
    let mut window = open(&[&file]);
    click(&mut window, "More for woods");
    click(&mut window, "Style");
    choose(&mut window, "Label by:", "name");
    window.get_by_label_contains("1 label has letters that the built-in font lacks");

    // A style from elsewhere names a column that this file has not.
    let (layer, context) = (vector(&mut window, 0), window.ctx.clone());
    let other = VectorStyle {
        label: Some(Label::new(Quantity::Column("owner".into()))),
        ..VectorStyle::nth(0)
    };
    app(&mut window).change_vector_style(layer, other, &context);
    wait(&mut window, "the labels", is_quiet);
    window.get_by_label_contains("The file has no such column, so that the layer has no labels.");
    assert!(window.query_by_label_contains("built-in font").is_none());
    assert!(!app(&mut window).here.labels.drawn(layer).unwrap().1);
}

#[test]
fn features_are_coloured_by_a_column_as_a_ramp_as_classes_or_one_by_one_with_a_legend() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = open_fields(folder.path());
    assert_eq!(look(&mut window).colours, ColourBy::One);
    // Flat features have no heights to go by.
    let list = window.get_by_role_and_label(egui::Role::ComboBox, "Colour by:");
    list.click();
    window.run_steps(4);
    assert!(window.query_by_label("The height").is_none());
    window.key_press(Key::Escape);
    window.run_steps(2);
    assert!(window.query_by_label("By trees").is_none());

    choose(&mut window, "Colour by:", "trees");
    let trees = || Quantity::Column("trees".into());
    let ramp = |low, high| ColourBy::Ramp {
        of: trees(),
        ramp: Ramp::Viridis,
        is_reversed: false,
        low,
        high,
    };
    assert_eq!(look(&mut window).colours, ramp(10.0, 40.0));
    // Under the layer.
    window.get_by_label("By trees");
    window.get_by_label("40");
    type_number(&mut window, "To:", "30");
    assert_eq!(look(&mut window).colours, ramp(10.0, 30.0));
    click(&mut window, "All numbers");
    assert_eq!(look(&mut window).colours, ramp(10.0, 40.0));

    choose(&mut window, "Show as:", "Classes");
    let limits = |window: &mut Window| match look(window).colours {
        ColourBy::Classes { limits, split, .. } => (limits, split),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        limits(&mut window),
        (vec![16.0, 22.0, 28.0, 34.0], Split::EqualSteps)
    );
    window.get_by_label("5 classes");
    window.get_by_label("16 to 22");
    type_number(&mut window, "Classes:", "2");
    assert_eq!(limits(&mut window).0, [25.0]);
    choose(&mut window, "Limits:", "Equal numbers of features");
    assert_eq!(limits(&mut window), (vec![20.0], Split::EqualCounts));
    // Typed limits begin as what was there, and stay between their neighbours.
    choose(&mut window, "Limits:", "Typed in");
    assert_eq!(limits(&mut window), (vec![20.0], Split::Typed));
    type_number(&mut window, "Lower limit of class 2", "33");
    assert_eq!(limits(&mut window), (vec![33.0], Split::Typed));
    // More classes go on from the typed ones, and a limit never meets the one below it.
    type_number(&mut window, "Classes:", "3");
    assert_eq!(limits(&mut window).0, [33.0, 34.0]);
    type_number(&mut window, "Lower limit of class 3", "20");
    let (typed, _) = limits(&mut window);
    assert!(typed[1] > 33.0 && typed[1] < 33.001, "{typed:?}");
    type_number(&mut window, "Classes:", "2");
    assert_eq!(limits(&mut window), (vec![33.0], Split::Typed));
    // Found anew from the numbers, also when the same was asked before the limits were typed.
    choose(&mut window, "Limits:", "Equal numbers of features");
    assert_eq!(limits(&mut window), (vec![20.0], Split::EqualCounts));
    choose(&mut window, "Limits:", "Typed in");

    choose(&mut window, "Show as:", "A colour for each value");
    let values = |window: &mut Window| match look(window).colours {
        ColourBy::Values { column, values, .. } => {
            let keys = values.into_iter().map(|(key, _)| key);
            (column, keys.collect::<Vec<_>>())
        }
        other => panic!("{other:?}"),
    };
    let whole = [10, 20, 40].map(ValueKey::Whole).to_vec();
    assert_eq!(values(&mut window), ("trees".to_owned(), whole));

    choose(&mut window, "Colour by:", "kind");
    let texts = ["field", "wood"]
        .map(|it| ValueKey::Text(it.into()))
        .to_vec();
    assert_eq!(values(&mut window), ("kind".to_owned(), texts));
    window.get_by_label("By kind");
    // Text is not a number.
    assert!(window.query_by_label("Show as:").is_none());
    window.get_by_label("Colour of wood");

    // Numbers with decimals are too many to have a colour each.
    choose(&mut window, "Colour by:", "share");
    let list = window.get_by_role_and_label(egui::Role::ComboBox, "Show as:");
    list.click();
    window.run_steps(4);
    assert!(window.query_by_label("A colour for each value").is_none());
    window.key_press(Key::Escape);
    window.run_steps(2);

    choose(&mut window, "Colour by:", "One colour");
    assert_eq!(look(&mut window).colours, ColourBy::One);
    assert!(window.query_by_label("By share").is_none());
}

#[test]
fn a_vector_style_that_is_saved_is_there_when_the_file_is_opened_again() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = open_fields(folder.path());
    let first = look(&mut window);
    choose(&mut window, "Colour by:", "trees");
    choose(&mut window, "Points as:", "Crosses");
    let chosen = look(&mut window);
    click(&mut window, "Save");
    wait(&mut window, "the file", is_quiet);
    let kept = folder.path().join("fields.geojson.style.json");
    assert_eq!(VectorStyle::load(&kept).unwrap(), chosen);
    window.get_by_label_contains("The file opens in this style from now on");

    let file = folder.path().join("fields.geojson");
    let mut window = open(&[&file]);
    assert_eq!(look(&mut window), chosen);
    click(&mut window, "More for fields");
    click(&mut window, "Style");
    click(&mut window, "First look");
    wait(&mut window, "the first look", is_quiet);
    assert_eq!(look(&mut window), first);
    // It is still the saved one that counts next time. A project says how its own layers look.
    let mut window = open(&[&file]);
    assert_eq!(look(&mut window), chosen);
}

#[test]
fn a_damaged_vector_style_is_named_and_the_file_opens_in_its_first_look() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("fields.geojson");
    write_fields(&file);
    let kept = VectorStyle::beside(&file);
    // That of a raster.
    fs::write(&kept, r#"{"geotiffy_style": 1}"#).unwrap();
    let mut window = open(&[&file]);
    window.get_by_label_contains("fields.geojson.style.json");
    window.get_by_label_contains("the style of a raster");
    assert_eq!(look(&mut window), VectorStyle::nth(0));
    assert!(app(&mut window).messages.is_empty());

    click(&mut window, "More for fields");
    click(&mut window, "Style");
    click(&mut window, "Save");
    wait(&mut window, "the file", is_quiet);
    assert_eq!(VectorStyle::load(&kept).unwrap(), VectorStyle::nth(0));
    click(&mut window, "Close");
    assert!(
        window
            .query_by_label_contains("the style of a raster")
            .is_none()
    );

    // One that cannot be written leaves the layer as it looks, and says so.
    fs::remove_file(&kept).unwrap();
    fs::create_dir(&kept).unwrap();
    choose(&mut window, "Points as:", "Squares");
    click(&mut window, "Save");
    wait(&mut window, "the message", is_quiet);
    window.get_by_label_contains("The layer keeps its style until the window closes");
    assert_eq!(look(&mut window).shape, PointShape::Square);
}

#[test]
fn a_vector_style_is_copied_to_another_layer_saved_elsewhere_and_loaded() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_fields(&at("fields.geojson"));
    write_geojson(&at("areas.geojson"), &[SQUARE]);
    let mut window = open(&[&at("areas.geojson"), &at("fields.geojson")]);
    assert_eq!(layers(&mut window), ["fields", "areas"]);
    let of = |window: &mut Window, place: usize| match &app(window).map.layers()[place].data {
        LayerData::Vector(vector) => vector.style.clone(),
        _ => panic!("not a vector"),
    };
    assert_ne!(of(&mut window, 0).colour, of(&mut window, 1).colour);
    click(&mut window, "More for fields");
    click(&mut window, "Style");
    choose(&mut window, "Points as:", "Diamonds");
    let chosen = of(&mut window, 0);
    click(&mut window, "Copy to");
    window
        .get_by_role_and_label(egui::Role::Button, "areas")
        .click();
    window.run_steps(4);
    wait(&mut window, "the style", is_quiet);
    assert_eq!(of(&mut window, 1), chosen);

    // Where the user says, with the ending of a style.
    let context = window.ctx.clone();
    let [fields, areas] = [0, 1].map(|place| vector(&mut window, place));
    let source = at("fields.geojson");
    let chosen_name = at("mine");
    let write = |window: &mut Window, to: PathBuf| {
        let style = chosen.clone();
        let save = move |file: &Path, sources: &[&Path], overwrite| {
            let saved = style.save(file, sources, overwrite);
            saved.map_err(|it| it.to_string())
        };
        app(window).write_style(save, &context, move || Ok(Some(to)));
    };
    write(&mut window, chosen_name);
    wait(&mut window, "the file", is_quiet);
    assert_eq!(VectorStyle::load(&at("mine.style.json")).unwrap(), chosen);
    // The name of the file itself gets the ending too, so that the file stays what it is.
    let before = fs::read(&source).unwrap();
    write(&mut window, source.clone());
    wait(&mut window, "the file", is_quiet);
    assert_eq!(fs::read(&source).unwrap(), before);
    assert_eq!(
        VectorStyle::load(&VectorStyle::beside(&source)).unwrap(),
        chosen
    );

    let other = VectorStyle {
        fill: 1.0,
        ..VectorStyle::nth(4)
    };
    other.save(&at("other.style.json"), &[], false).unwrap();
    let loaded = at("other.style.json");
    app(&mut window).fetch_look(areas, &context, move || Ok(Some(loaded)));
    wait(&mut window, "the style", is_quiet);
    assert_eq!(of(&mut window, 1), other);
    assert_eq!(of(&mut window, 0), chosen);
    // A file that holds no such style leaves the layer as it is, with the reason.
    app(&mut window).fetch_look(fields, &context, move || Ok(Some(source)));
    wait(&mut window, "the message", is_quiet);
    assert_eq!(of(&mut window, 0), chosen);
    window.get_by_label_contains("cannot use the style");
}

#[test]
fn a_style_saved_elsewhere_never_replaces_the_file_of_a_layer() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    write_fields(&at("fields.geojson"));
    // A GeoJSON file may be called as a style may.
    write_geojson(&at("areas.json"), &[SQUARE]);
    test_files::write(&at("heights.tif"), "ZSTD");
    let mut window = open(&[&at("areas.json"), &at("fields.geojson")]);
    app(&mut window).waiting.push_back(at("heights.tif"));
    wait(&mut window, "the raster", is_quiet);
    assert_eq!(layers(&mut window), ["heights", "fields", "areas"]);
    let before = fs::read(at("areas.json")).unwrap();
    let context = window.ctx.clone();

    // That of a vector layer, over the file of another one.
    let fields = vector(&mut window, 1);
    let style = match &app(&mut window).map.layer(fields).unwrap().data {
        LayerData::Vector(vector) => vector.style.clone(),
        _ => panic!("not a vector"),
    };
    let save = move |file: &Path, sources: &[&Path], overwrite| {
        let saved = style.save(file, sources, overwrite);
        saved.map_err(|it| it.to_string())
    };
    let chosen = at("areas.json");
    app(&mut window).write_style(save, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the message", is_quiet);
    assert_eq!(fs::read(at("areas.json")).unwrap(), before);
    assert_eq!(app(&mut window).messages.len(), 1);

    // And that of a raster.
    let heights = app(&mut window).map.layers()[0].id();
    let style = app(&mut window).style(heights).unwrap().clone();
    let chosen = at("areas.json");
    app(&mut window).write_raster_style(style, &context, move || Ok(Some(chosen)));
    wait(&mut window, "the message", is_quiet);
    assert_eq!(fs::read(at("areas.json")).unwrap(), before);
    assert_eq!(app(&mut window).messages.len(), 2);
}

#[test]
fn a_style_that_could_not_be_used_is_no_longer_named_once_the_layer_looks_otherwise() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("fields.geojson");
    write_fields(&file);
    fs::write(VectorStyle::beside(&file), r#"{"geotiffy_style": 1}"#).unwrap();
    let mut window = open(&[&file]);
    window.get_by_label_contains("Shown in its first look");
    click(&mut window, "More for fields");
    click(&mut window, "Style");
    choose(&mut window, "Points as:", "Squares");
    assert!(
        window
            .query_by_label_contains("Shown in its first look")
            .is_none()
    );
}

#[test]
fn classes_are_found_anew_when_their_limits_came_from_elsewhere_since_they_were_asked_for() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = open_fields(folder.path());
    choose(&mut window, "Colour by:", "trees");
    choose(&mut window, "Show as:", "Classes");
    let limits = |window: &mut Window| match look(window).colours {
        ColourBy::Classes { limits, split, .. } => (limits, split),
        other => panic!("{other:?}"),
    };
    let steps = limits(&mut window);
    choose(&mut window, "Limits:", "Equal numbers of features");
    let counts = limits(&mut window);
    assert_eq!(counts.1, Split::EqualCounts);
    assert_ne!(counts.0, steps.0);
    // The same again, with a ramp in between, which begins the classes in equal steps.
    choose(&mut window, "Show as:", "A ramp of colours");
    choose(&mut window, "Show as:", "Classes");
    assert_eq!(limits(&mut window), steps);
    choose(&mut window, "Limits:", "Equal numbers of features");
    assert_eq!(limits(&mut window), counts);
}

#[test]
fn the_values_without_a_colour_are_counted_anew_for_a_rule_that_lists_as_many_others() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = open_fields(folder.path());
    let (layer, context) = (vector(&mut window, 0), window.ctx.clone());
    choose(&mut window, "Colour by:", "kind");
    assert!(window.query_by_label_contains("more value").is_none());
    // From elsewhere: as many values, of which the file holds one.
    let text = |it: &str| ValueKey::Text(it.into());
    let colours = ColourBy::Values {
        column: "kind".into(),
        values: vec![(text("field"), [1, 2, 3]), (text("meadow"), [4, 5, 6])],
        others: [7, 8, 9],
    };
    let style = VectorStyle {
        colours,
        ..look(&mut window)
    };
    app(&mut window).change_vector_style(layer, style, &context);
    wait(&mut window, "the tiles", is_quiet);
    window.run_steps(3);
    window.get_by_label("1 more value has the colour of the others.");
}
