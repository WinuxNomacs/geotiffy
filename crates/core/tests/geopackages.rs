//! GeoPackages: databases that hold several layers of points, lines and polygons.

use std::collections::BTreeMap;
use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::OGRwkbGeometryType::{wkbNone, wkbPoint, wkbPolygon, wkbUnknown};
use geotiffy_core::{
    Contents, ConvertOptions, DecimalMark, Editing, Entry, Error, Features, Holds, LayerContent,
    Levels, Project, ProjectLayer, Raster, Separator, ShapeKind, TableColumn, TableReading,
    VectorStyle, Web, Window, convert, write_contours,
};
use test_files::{
    PackageLayer, add_to_geopackage, add_to_layers, change_database, write_database,
    write_geopackage,
};

fn read(path: &Path, layer: Option<&str>) -> Result<Features, Error> {
    Features::open_layer(path, layer, &mut |_| ControlFlow::Continue(()))
}

const WELLS: PackageLayer = PackageLayer {
    name: "wells",
    epsg: Some(4326),
    shapes: wkbPoint,
    features: &[("POINT (3 45)", "north", 7), ("POINT (3.5 44)", "south", 2)],
};

const FIELDS: PackageLayer = PackageLayer {
    name: "fields",
    epsg: Some(32633),
    shapes: wkbPolygon,
    features: &[("POLYGON ((0 0, 10 0, 10 10, 0 0))", "oats", 40)],
};

const UNFINISHED: &str = "another program has not finished writing its changes to it";
const NOTHING: &str = "it holds no points, lines or polygons";

/// The names of the files of a folder, with what each holds.
fn folder_as_it_is(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let files = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    files
        .map(|file| {
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read(&file).unwrap())
        })
        .collect()
}

#[test]
fn a_geopackage_lists_its_layers_and_gives_each_by_its_name() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.gpkg");
    // A table without shapes is no layer.
    let owners = PackageLayer {
        name: "owners",
        epsg: None,
        shapes: wkbNone,
        features: &[("", "Smith", 1)],
    };
    write_geopackage(&path, &[WELLS, owners, FIELDS]);

    let layers = Features::layers(&path).unwrap();
    let told: Vec<_> = layers
        .iter()
        .map(|layer| {
            (
                layer.name.as_str(),
                layer.shapes,
                layer.features,
                layer.crs.as_ref().and_then(|crs| crs.epsg),
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            ("wells", "points", Some(2), Some(4326)),
            ("fields", "polygons", Some(1), Some(32633))
        ]
    );

    let wells = read(&path, Some("wells")).unwrap();
    let info = wells.info();
    assert_eq!(
        (info.format, info.layer.as_deref()),
        ("GeoPackage", Some("wells"))
    );
    assert_eq!((info.features, info.points, info.polygons), (2, 2, 0));
    assert_eq!(info.crs.as_ref().unwrap().epsg, Some(4326));
    let columns: Vec<_> = info
        .columns
        .iter()
        .map(|column| (column.name.as_str(), column.holds))
        .collect();
    assert_eq!(columns, [("name", Holds::Text), ("count", Holds::Whole)]);
    assert_eq!(wells.entry(1, 0), Some(Entry::Text("south")));
    assert_eq!(wells.entry(1, 1), Some(Entry::Whole(2)));
    let fields = read(&path, Some("fields")).unwrap();
    assert_eq!(
        (
            fields.info().polygons,
            fields.info().crs.as_ref().unwrap().epsg
        ),
        (1, Some(32633))
    );

    // Without a name it is not known which is meant, and a name that is not there is said with those that are.
    let unnamed = read(&path, None).unwrap_err().to_string();
    assert!(
        unnamed.ends_with("it has 2 layers, of which one has to be named: wells, fields"),
        "{unnamed}"
    );
    let wrong = read(&path, Some("Wells")).unwrap_err().to_string();
    assert!(
        wrong.ends_with("it has no layer Wells: it has wells, fields"),
        "{wrong}"
    );
    // The table without shapes is not one of them.
    assert!(read(&path, Some("owners")).is_err());

    // A file with one layer needs no name, and takes the right one.
    let alone = folder.path().join("wells.gpkg");
    write_geopackage(&alone, &[WELLS]);
    assert_eq!(
        read(&alone, None).unwrap().info().layer.as_deref(),
        Some("wells")
    );
    assert_eq!(read(&alone, Some("wells")).unwrap().len(), 2);
    assert!(read(&alone, Some("fields")).is_err());
    // One that holds nothing to draw says so.
    let bare = folder.path().join("bare.gpkg");
    write_geopackage(&bare, &[]);
    let nothing = read(&bare, None).unwrap_err().to_string();
    assert!(nothing.ends_with(NOTHING), "{nothing}");
    let nothing = Features::layers(&bare).unwrap_err().to_string();
    assert!(nothing.ends_with(NOTHING), "{nothing}");
    // Nor does one whose only table has no shapes.
    let tables = folder.path().join("tables.gpkg");
    write_geopackage(&tables, &[owners]);
    assert_eq!(Features::layers(&tables).unwrap(), []);
    let nothing = read(&tables, None).unwrap_err().to_string();
    assert!(nothing.ends_with(NOTHING), "{nothing}");
}

#[test]
fn a_geopackage_with_many_layers_lists_them_all_and_a_message_names_the_first() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("many.gpkg");
    let names: Vec<String> = (1..=60).map(|number| format!("layer{number}")).collect();
    let layers: Vec<_> = names
        .iter()
        .map(|name| PackageLayer { name, ..WELLS })
        .collect();
    write_geopackage(&path, &layers);

    let listed = Features::layers(&path).unwrap();
    assert_eq!(listed.len(), 60);
    assert!(listed.iter().all(|layer| layer.features == Some(2)));
    assert_eq!(read(&path, Some("layer60")).unwrap().len(), 2);
    let unnamed = read(&path, None).unwrap_err().to_string();
    assert!(unnamed.contains("it has 60 layers"), "{unnamed}");
    assert!(
        unnamed.ends_with("layer19, layer20, and 40 more"),
        "{unnamed}"
    );
    assert!(!unnamed.contains("layer21"), "{unnamed}");
    let wrong = read(&path, Some("layer0")).unwrap_err().to_string();
    assert!(wrong.ends_with("layer20, and 40 more"), "{wrong}");
}

#[test]
fn other_files_have_one_layer_and_tables_of_text_none() {
    let folder = tempfile::tempdir().unwrap();
    let shapes = folder.path().join("areas.shp");
    test_files::write_shapefile(
        &shapes,
        &[&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)]],
        Some(4326),
    );
    let layers = Features::layers(&shapes).unwrap();
    assert_eq!(
        (layers.len(), layers[0].name.as_str(), layers[0].shapes),
        (1, "areas", "polygons")
    );
    // It says no name, since the file cannot hold another.
    assert_eq!(read(&shapes, Some("areas")).unwrap().info().layer, None);
    assert!(read(&shapes, Some("other")).is_err());

    let table = folder.path().join("points.csv");
    fs::write(&table, "x,y\n1,2\n").unwrap();
    let go_on = &mut |_| ControlFlow::Continue(());
    let refused = Features::open_as(&table, Some("points"), None, go_on).unwrap_err();
    assert!(
        refused
            .to_string()
            .ends_with("a table of text has no layers to name")
    );
    let reading = TableReading {
        separator: Separator::Comma,
        decimal: DecimalMark::Point,
        has_header: true,
        east: TableColumn::Numbered(1),
        north: TableColumn::Numbered(2),
        height: None,
    };
    assert!(Features::open_as(&shapes, Some("areas"), Some(&reading), go_on).is_err());
    assert_eq!(
        Features::open_as(&shapes, Some("areas"), None, go_on)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn opening_a_geopackage_writes_nothing_beside_it_also_in_write_ahead_mode() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.gpkg");
    write_geopackage(&path, &[WELLS, FIELDS]);
    // As programs leave it that keep it open for long: the mode stays in the file.
    change_database(&path, &["PRAGMA journal_mode = WAL"], false);
    let before = folder_as_it_is(folder.path());
    assert_eq!(before.len(), 1);

    assert_eq!(Features::layers(&path).unwrap().len(), 2);
    // Nor is there anything beside it for a while: a file made and taken away again is one that cannot be made in a
    // folder that only lets read.
    let mut most_files = 0;
    let wells = Features::open_layer(&path, Some("wells"), &mut |_| {
        most_files = most_files.max(fs::read_dir(folder.path()).unwrap().count());
        ControlFlow::Continue(())
    });
    assert_eq!((wells.unwrap().len(), most_files), (2, 1));
    assert!(read(&path, None).is_err());
    assert!(folder_as_it_is(folder.path()) == before);
}

#[test]
fn a_geopackage_with_changes_that_another_program_has_not_written_yet_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.gpkg");
    write_geopackage(&path, &[WELLS]);
    let statements = [
        "PRAGMA journal_mode = WAL",
        "INSERT INTO wells (geom, name, count) SELECT geom, 'new', 9 FROM wells LIMIT 1",
    ];
    let open = change_database(&path, &statements, true);
    assert!(
        fs::metadata(folder.path().join("site.gpkg-wal"))
            .unwrap()
            .len()
            > 0
    );
    let before = folder_as_it_is(folder.path());

    for refused in [
        read(&path, None).map(|_| ()),
        Features::layers(&path).map(|_| ()),
    ] {
        let message = refused.unwrap_err().to_string();
        assert!(message.contains(UNFINISHED), "{message}");
    }
    assert!(folder_as_it_is(folder.path()) == before);
    // Once the other program has closed it, it holds them.
    open.unwrap().close().unwrap();
    assert_eq!(read(&path, None).unwrap().len(), 3);

    // In the other modes a file beside it tells how to undo a change that is not finished. Some programs leave it there
    // when the change is done, without its first bytes.
    let kept = folder.path().join("kept.gpkg");
    write_geopackage(&kept, &[WELLS]);
    let statements = ["PRAGMA journal_mode = PERSIST", statements[1]];
    change_database(&kept, &statements, false);
    let journal = folder.path().join("kept.gpkg-journal");
    let mut left = fs::read(&journal).unwrap();
    assert!(left.len() > 8 && left[..8] == [0; 8]);
    assert_eq!(read(&kept, None).unwrap().len(), 3);
    left[..8].copy_from_slice(&[0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]);
    fs::write(&journal, left).unwrap();
    let message = read(&kept, None).unwrap_err().to_string();
    assert!(message.contains(UNFINISHED), "{message}");
}

#[test]
fn curves_are_read_as_lines_and_a_table_is_drawn_as_what_it_holds() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("curves.gpkg");
    let curves = PackageLayer {
        name: "curves",
        epsg: None,
        shapes: wkbUnknown,
        features: &[
            ("CIRCULARSTRING (0 0, 1 1, 2 0)", "arc", 1),
            ("CURVEPOLYGON (CIRCULARSTRING (0 0, 2 0, 0 0))", "disc", 2),
            (
                "COMPOUNDCURVE ((0 0, 0 5), CIRCULARSTRING (0 5, 1 6, 2 5))",
                "hook",
                3,
            ),
            ("LINESTRING (0 0, 5 5)", "straight", 4),
        ],
    };
    // Its table says points, and it holds a polygon too.
    let mixed = PackageLayer {
        name: "mixed",
        epsg: None,
        shapes: wkbPoint,
        features: &[
            ("POINT (1 1)", "well", 1),
            ("POLYGON ((0 0, 4 0, 4 4, 0 0))", "field", 2),
        ],
    };
    write_geopackage(&path, &[curves, mixed]);
    assert_eq!(Features::layers(&path).unwrap()[0].shapes, "shapes");

    let curves = read(&path, Some("curves")).unwrap();
    let info = curves.info();
    assert_eq!(
        (info.features, info.lines, info.polygons, info.without_place),
        (4, 3, 1, 0)
    );
    let corners = |feature: usize| -> Vec<(f64, f64)> {
        curves
            .shapes(feature)
            .flat_map(|shape| {
                shape
                    .rings()
                    .flat_map(|ring| ring.0.to_vec())
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    // Half a circle around (1, 0), in many short pieces that all lie on it.
    let arc = corners(0);
    assert!(arc.len() > 20, "{}", arc.len());
    assert!(
        arc.iter()
            .all(|(x, y)| ((x - 1.0).hypot(*y) - 1.0).abs() < 1e-9 && *y >= 0.0)
    );
    assert_eq!((arc[0], arc[arc.len() - 1]), ((0.0, 0.0), (2.0, 0.0)));
    assert_eq!(curves.shapes(1).next().unwrap().kind, ShapeKind::Polygon);
    assert!(corners(1).len() > 40);
    assert!(corners(2).len() > 20 && corners(2)[1] == (0.0, 5.0));
    assert_eq!(corners(3), [(0.0, 0.0), (5.0, 5.0)]);

    let mixed = read(&path, Some("mixed")).unwrap();
    assert_eq!((mixed.info().points, mixed.info().polygons), (1, 1));
}

#[test]
fn a_database_that_is_no_geopackage_or_is_broken_is_a_message() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    // A database of another kind, whatever its name.
    write_database(&at("other.gpkg"), "SQLite", &[WELLS]);
    assert!(read(&at("other.gpkg"), None).is_err());
    assert!(Features::layers(at("other.gpkg")).is_err());

    write_geopackage(&at("whole.gpkg"), &[WELLS, FIELDS]);
    let whole = fs::read(at("whole.gpkg")).unwrap();
    // Cut off, filled with something else from some place on, and only its first bytes.
    let mut scribbled = whole.clone();
    scribbled[whole.len() / 3..].fill(0xA5);
    for (name, bytes) in [
        ("short.gpkg", &whole[..whole.len() / 2]),
        ("scribbled.gpkg", &scribbled[..]),
        ("start.gpkg", &whole[..16]),
        ("header.gpkg", &whole[..100]),
    ] {
        fs::write(at(name), bytes).unwrap();
        // An answer or a message, and never a crash.
        let _ = Features::layers(at(name));
        for layer in [None, Some("wells"), Some("fields")] {
            if let Ok(features) = read(&at(name), layer) {
                assert!(features.len() <= 2, "{name}");
            }
        }
    }
    assert!(read(&at("start.gpkg"), None).is_err() && read(&at("header.gpkg"), None).is_err());
    // A GeoPackage under the name of another kind of file is read as what it is.
    fs::write(at("named.geojson"), &whole).unwrap();
    assert_eq!(
        read(&at("named.geojson"), Some("wells"))
            .unwrap()
            .info()
            .format,
        "GeoPackage"
    );
}

#[test]
fn a_layer_has_any_name_and_a_view_or_a_trigger_runs_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("odd.gpkg");
    let long = "n".repeat(3000);
    let odd = "\u{dc}berw\u{e4}lder \u{68ee}";
    let named = |name| PackageLayer { name, ..WELLS };
    write_geopackage(
        &path,
        &[named("../up: \"and\" 'down'"), named(&long), named(odd)],
    );
    let names: Vec<String> = Features::layers(&path)
        .unwrap()
        .into_iter()
        .map(|layer| layer.name)
        .collect();
    assert_eq!(names, ["../up: \"and\" 'down'", long.as_str(), odd]);
    for name in &names {
        assert_eq!(
            read(&path, Some(name)).unwrap().info().layer.as_deref(),
            Some(name.as_str())
        );
    }
    assert!(!folder.path().parent().unwrap().join("up").exists());

    // A view that is registered as a layer is read as a table is.
    let view = |name: &str, count: &str| {
        [
            format!(
                "CREATE VIEW {name} AS SELECT fid, geom, name, {count} AS count FROM \"{odd}\""
            ),
            format!(
                "INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id) \
                 VALUES ('{name}', 'features', '{name}', 4326)"
            ),
            format!(
                "INSERT INTO gpkg_geometry_columns VALUES ('{name}', 'geom', 'POINT', 4326, 0, 0)"
            ),
        ]
    };
    let run = |statements: [String; 3]| {
        let statements = statements.each_ref().map(|it| it.as_str());
        change_database(&path, &statements, false);
    };
    run(view("watched", "count"));
    let before = fs::read(&path).unwrap();
    let watched = read(&path, Some("watched")).unwrap();
    assert_eq!(watched.len(), 2);
    assert!(fs::read(&path).unwrap() == before);

    // One that calls a function of GDAL which writes into the database writes nothing.
    run(view("busy", "ImportFromEPSG(3857)"));
    let before = fs::read(&path).unwrap();
    let busy = read(&path, Some("busy")).map(|features| features.len());
    let refused = busy.unwrap_err().to_string();
    assert!(
        refused.ends_with("attempt to write a readonly database"),
        "{refused}"
    );
    assert!(fs::read(&path).unwrap() == before);
    // It is listed with the others, which open as before.
    assert_eq!(Features::layers(&path).unwrap().len(), 5);
    assert_eq!(read(&path, Some("watched")).unwrap().len(), 2);
}

/// A square of two degrees in two layers: its west half and its east half.
fn halves(path: &Path) {
    let half = |name, shape| PackageLayer {
        name,
        epsg: Some(4326),
        shapes: wkbPolygon,
        features: shape,
    };
    let west = [("POLYGON ((0 0, 1 0, 1 2, 0 2, 0 0))", "west", 1)];
    let east = [("POLYGON ((1 0, 2 0, 2 2, 1 2, 1 0))", "east", 2)];
    write_geopackage(path, &[half("west", &west), half("east", &east)]);
}

fn layer_of(file: &Path, layer: Option<&str>, colour: [u8; 3]) -> ProjectLayer {
    ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        name: layer.unwrap_or_default().into(),
        is_visible: true,
        opacity: 1.0,
        content: LayerContent::Vector {
            file: file.to_owned(),
            style: VectorStyle {
                colour,
                fill: 1.0,
                ..VectorStyle::nth(0)
            },
            assumed: None,
            table: None,
            layer: layer.map(str::to_owned),
        },
    }
}

#[test]
fn a_project_names_the_layers_of_a_geopackage_and_draws_each_as_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.gpkg");
    halves(&path);
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    let project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: None,
        view: None,
        layers: vec![
            layer_of(&path, Some("west"), red),
            layer_of(&path, Some("east"), blue),
        ],
    };
    let draw = |project: &Project| {
        let go_on = &mut |_| ControlFlow::Continue(());
        let drawn = project.draw(64, &Web::new(None), &[], go_on);
        drawn.map(|drawn| {
            let picture = drawn.drawing.picture;
            let at = |x: usize| {
                let first = (picture.height / 2 * picture.width + x) * 4;
                [
                    picture.rgba[first],
                    picture.rgba[first + 1],
                    picture.rgba[first + 2],
                ]
            };
            (at(picture.width / 4), at(picture.width * 3 / 4))
        })
    };
    assert_eq!(draw(&project).unwrap(), (red, blue));

    let file = folder.path().join("site.geotiffy");
    project.save(&file, false).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""layer": "west""#), "{text}");
    let loaded = Project::load(&file).unwrap();
    assert_eq!(loaded, project);
    assert_eq!(draw(&loaded).unwrap(), (red, blue));

    // One of them alone is the whole picture.
    let east = Project {
        scene: None,
        layers: vec![layer_of(&path, Some("east"), blue)],
        ..project.clone()
    };
    assert_eq!(draw(&east).unwrap(), (blue, blue));
    // A layer that the file does not have, and none named where there are two, say so.
    let wrong = |layer| {
        let project = Project {
            scene: None,
            layers: vec![layer_of(&path, layer, red)],
            ..project.clone()
        };
        draw(&project).unwrap_err().to_string()
    };
    let gone = wrong(Some("north"));
    assert!(
        gone.contains("it has no layer north: it has west, east"),
        "{gone}"
    );
    let unnamed = wrong(None);
    assert!(
        unnamed.contains("of which one has to be named"),
        "{unnamed}"
    );
    // A file with one layer needs no name, and a project without one has no word for it.
    let alone = folder.path().join("wells.gpkg");
    write_geopackage(&alone, &[WELLS]);
    let unnamed = Project {
        scene: None,
        layers: vec![layer_of(&alone, None, red)],
        ..project.clone()
    };
    assert!(draw(&unnamed).is_ok());
    unnamed.save(&file, true).unwrap();
    assert!(!fs::read_to_string(&file).unwrap().contains("\"layer\""));

    // A table of text has no layers.
    let table = text.replace("site.gpkg", "site.csv");
    fs::write(&file, table).unwrap();
    let refused = Project::load(&file).unwrap_err().to_string();
    assert!(
        refused.contains("names a layer of its file, but a table of text has no layers"),
        "{refused}"
    );
}

#[test]
fn the_style_of_a_layer_is_kept_beside_the_file_under_the_name_of_the_layer() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.gpkg");
    halves(&path);
    let beside = |layer| VectorStyle::beside_layer(&path, layer);
    assert_eq!(
        beside(Some("west")).unwrap(),
        folder.path().join("site.gpkg.west.style.json")
    );
    assert_eq!(beside(None).unwrap(), VectorStyle::beside(&path));
    let odd = "\u{dc}ber w\u{e4}lder.2 \u{68ee}";
    assert_eq!(
        beside(Some(odd)).unwrap(),
        folder.path().join(format!("site.gpkg.{odd}.style.json"))
    );

    let style = VectorStyle {
        colour: [1, 2, 3],
        ..VectorStyle::nth(0)
    };
    let west = beside(Some("west")).unwrap();
    style.save(&west, &[&path], false).unwrap();
    let kept = |layer| VectorStyle::kept_beside_layer(&path, layer).map(Result::unwrap);
    assert_eq!(kept(Some("west")), Some(style.clone()));
    // It is that of this layer, and of no other.
    assert_eq!((kept(Some("east")), kept(None)), (None, None));
    assert_eq!(
        VectorStyle::of_layer(&path, Some("west"), None).unwrap(),
        style
    );
    assert_eq!(
        VectorStyle::of_layer(&path, Some("east"), None).unwrap(),
        VectorStyle::nth(0)
    );
    assert_eq!(
        VectorStyle::of_layer(&path, Some("east"), Some(&west)).unwrap(),
        style
    );

    // A name that would lead out of the folder, or that no file can have, gets no style file at all.
    let long = "n".repeat(101);
    for name in [
        "../up", "a/b", "a\\b", "c:d", "", "a\nb", "what?", "a*", "<a>", "a|b", "\"a\"", &long,
    ] {
        let refused = beside(Some(name)).unwrap_err().to_string();
        assert!(
            refused.ends_with("its name cannot be part of the name of a file"),
            "{name}: {refused}"
        );
        assert!(kept(Some(name)).is_none());
        assert_eq!(
            VectorStyle::of_layer(&path, Some(name), None).unwrap(),
            VectorStyle::nth(0)
        );
    }
    assert!(beside(Some(&"n".repeat(100))).is_ok());
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);

    // The only layer of a file is known without reading it, and where there are more or none, the message says so.
    assert!(
        Features::only_layer(&path)
            .unwrap_err()
            .to_string()
            .contains("it has 2 layers")
    );
    let alone = folder.path().join("wells.gpkg");
    write_geopackage(&alone, &[WELLS]);
    assert_eq!(
        Features::only_layer(&alone).unwrap().as_deref(),
        Some("wells")
    );
    let other = folder.path().join("areas.shp");
    test_files::write_shapefile(&other, &[&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)]], None);
    assert_eq!(Features::only_layer(&other).unwrap(), None);
}

#[test]
fn contours_become_the_only_layer_of_a_new_geopackage_which_replaces_an_old_one_whole() {
    let folder = tempfile::tempdir().unwrap();
    let hills = folder.path().join("hills.tif");
    test_files::write_hills(&hills, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
    let source = Raster::open(&hills).unwrap();
    let result = folder.path().join("lines.gpkg");
    let levels = Levels::Every {
        interval: 20.0,
        base: 5.0,
    };
    let draw = |overwrite: bool| {
        let options = ConvertOptions {
            overwrite,
            ..Default::default()
        };
        let mut go_on = |_| ControlFlow::Continue(());
        write_contours(
            &source,
            1,
            &levels,
            &Default::default(),
            &result,
            &options,
            &mut go_on,
        )
    };
    let names = |layers: Vec<geotiffy_core::FileLayer>| -> Vec<String> {
        layers.into_iter().map(|layer| layer.name).collect()
    };

    let contours = draw(false).unwrap();
    assert!(contours.lines > 3);
    let files: Vec<String> = folder_as_it_is(folder.path()).into_keys().collect();
    assert_eq!(files, ["hills.tif", "lines.gpkg"]);
    let layers = Features::layers(&result).unwrap();
    assert_eq!(layers.len(), 1);
    assert_eq!(
        (layers[0].name.as_str(), layers[0].shapes),
        ("contours", "lines")
    );
    assert_eq!(layers[0].features, Some(contours.lines as u64));
    assert_eq!(layers[0].crs.as_ref().unwrap().epsg, Some(32631));
    let lines = read(&result, None).unwrap();
    assert_eq!(lines.len(), contours.lines);
    assert_eq!(lines.info().layer.as_deref(), Some("contours"));

    // An old one is replaced only when that is asked for, and then nothing of it stays.
    fs::remove_file(&result).unwrap();
    write_geopackage(&result, &[WELLS, FIELDS]);
    let before = folder_as_it_is(folder.path());
    let message = draw(false).unwrap_err().to_string();
    assert!(message.contains("it exists already"), "{message}");
    assert!(folder_as_it_is(folder.path()) == before);
    // What another program has not written into the old one yet would be taken for changes to the new one.
    let statements = [
        "PRAGMA journal_mode = WAL",
        "INSERT INTO wells (geom, name, count) SELECT geom, 'new', 9 FROM wells LIMIT 1",
    ];
    let open = change_database(&result, &statements, true);
    let before = folder_as_it_is(folder.path());
    let message = draw(true).unwrap_err().to_string();
    assert!(message.contains(UNFINISHED), "{message}");
    assert!(folder_as_it_is(folder.path()) == before);
    open.unwrap().close().unwrap();
    assert_eq!(
        names(Features::layers(&result).unwrap()),
        ["wells", "fields"]
    );
    draw(true).unwrap();
    assert_eq!(names(Features::layers(&result).unwrap()), ["contours"]);
    let files: Vec<String> = folder_as_it_is(folder.path()).into_keys().collect();
    assert_eq!(files, ["hills.tif", "lines.gpkg"]);
}

const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);

/// Hills as numbers with a fraction, and a picture of whole numbers up to 255 that is a third as wide and as high.
fn write_ground_and_photo(folder: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let (ground, photo) = (folder.join("ground.tif"), folder.join("photo.tif"));
    test_files::write_hills(&ground, 32631, CORNER, (10.0, -10.0));
    let greys: Vec<u8> = (0..60 * 100).map(|index| (index % 251) as u8).collect();
    test_files::write_numbers(&photo, (100, 60), &greys);
    test_files::lie_at(&photo, 32631, &[CORNER.0, 30.0, 0.0, CORNER.1, 0.0, -30.0]);
    (ground, photo)
}

/// Why a raster is not opened.
fn refusal(path: &Path, layer: Option<&str>) -> String {
    match Raster::open_layer(path, layer) {
        Ok(_) => panic!("it is opened"),
        Err(error) => error.to_string(),
    }
}

fn whole(raster: &Raster, band: usize) -> Vec<f64> {
    let (width, height) = (raster.info().width, raster.info().height);
    let window = Window {
        x: 0,
        y: 0,
        width,
        height,
    };
    raster.read(band, window, width, height).unwrap()
}

#[test]
fn a_geopackage_gives_each_of_its_rasters_by_its_name() {
    let folder = tempfile::tempdir().unwrap();
    let (ground, photo) = write_ground_and_photo(folder.path());
    let site = folder.path().join("site.gpkg");
    add_to_geopackage(&site, "ground", "TIFF", &ground);
    add_to_geopackage(&site, "photo", "PNG", &photo);
    add_to_layers(&site, &[WELLS]);
    let before = folder_as_it_is(folder.path());

    let rasters = Raster::layers(&site).unwrap();
    let listed: Vec<_> = (rasters.iter())
        .map(|raster| (raster.name.as_str(), raster.size, raster.bands))
        .collect();
    assert_eq!(
        listed,
        [
            ("ground", Some((test_files::WIDTH, test_files::HEIGHT)), 1),
            ("photo", Some((100, 60)), 1)
        ]
    );
    assert!(
        rasters
            .iter()
            .all(|raster| raster.crs.as_ref().unwrap().epsg == Some(32631))
    );
    // The layers of points, lines and polygons are listed as before, and without the rasters.
    let layers = Features::layers(&site).unwrap();
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].name, "wells");
    assert_eq!(read(&site, None).unwrap().len(), 2);

    let message = refusal(&site, None);
    assert!(
        message.contains("it has 2 rasters, of which one has to be named: ground, photo"),
        "{message}"
    );
    let message = refusal(&site, Some("wells"));
    assert!(
        message.contains("it has no raster wells: it has ground, photo"),
        "{message}"
    );

    let (source, packed) = (
        Raster::open(&ground).unwrap(),
        Raster::open_layer(&site, Some("ground")).unwrap(),
    );
    let (own, info) = (source.info(), packed.info());
    assert_eq!(
        (info.layer.as_deref(), info.format),
        (Some("ground"), "GeoPackage")
    );
    assert_eq!(info.path, site);
    assert_eq!((info.width, info.height), (own.width, own.height));
    assert_eq!(info.placement, own.placement);
    assert_eq!(info.crs.as_ref().unwrap().epsg, Some(32631));
    assert_eq!(info.bands[0].data_type, own.bands[0].data_type);
    assert_eq!(info.bands[0].nodata, own.bands[0].nodata);
    assert!(whole(&packed, 1) == whole(&source, 1));
    let (source, packed) = (
        Raster::open(&photo).unwrap(),
        Raster::open_layer(&site, Some("photo")).unwrap(),
    );
    assert!(whole(&packed, 1) == whole(&source, 1));
    assert!(folder_as_it_is(folder.path()) == before);

    // The only raster of a file needs no name, and other files have none to give.
    let alone = folder.path().join("alone.gpkg");
    add_to_geopackage(&alone, "heights", "TIFF", &ground);
    let only = Raster::open(&alone).unwrap();
    assert_eq!(only.info().layer.as_deref(), Some("heights"));
    assert!(
        Features::layers(&alone)
            .unwrap_err()
            .to_string()
            .contains(NOTHING)
    );
    let message = refusal(&ground, Some("heights"));
    assert!(
        message.contains("only the rasters of a GeoPackage, KML or KMZ have names"),
        "{message}"
    );
    assert_eq!(Raster::layers(&ground).unwrap(), []);
    let wells = folder.path().join("wells.gpkg");
    write_geopackage(&wells, &[WELLS]);
    assert_eq!(Raster::layers(&wells).unwrap(), []);
    let message = refusal(&wells, None);
    assert!(message.contains("it holds no raster"), "{message}");
}

#[test]
fn a_raster_of_a_geopackage_is_a_source_as_any_other_and_is_never_changed() {
    let folder = tempfile::tempdir().unwrap();
    let (ground, _) = write_ground_and_photo(folder.path());
    let site = folder.path().join("site.gpkg");
    add_to_geopackage(&site, "ground", "TIFF", &ground);
    let before = fs::read(&site).unwrap();
    let packed = Raster::open(&site).unwrap();

    let copy = folder.path().join("copy.tif");
    let options = ConvertOptions::default();
    convert(&packed, &copy, &options, &mut |_| ControlFlow::Continue(())).unwrap();
    let (copy, source) = (Raster::open(&copy).unwrap(), Raster::open(&ground).unwrap());
    assert_eq!(copy.info().placement, source.info().placement);
    assert!(whole(&copy, 1) == whole(&source, 1));
    // Lines drawn from it never take the place of the file that they are read from.
    let options = ConvertOptions {
        overwrite: true,
        ..Default::default()
    };
    let levels = Levels::At(vec![20.0]);
    let refused = write_contours(
        &packed,
        1,
        &levels,
        &Default::default(),
        &site,
        &options,
        &mut |_| ControlFlow::Continue(()),
    );
    let message = refused.unwrap_err().to_string();
    assert!(message.contains("it is the file being read"), "{message}");

    let message = Editing::new(&packed).err().unwrap().to_string();
    assert!(
        message.contains("a raster of a GeoPackage is only read"),
        "{message}"
    );
    assert!(!packed.needs_overviews());
    let built = packed.build_overviews(true, &mut |_| ControlFlow::Continue(()));
    let message = built.err().unwrap().to_string();
    assert!(message.contains("a GeoPackage is only read"), "{message}");
    drop(packed);
    let files: Vec<String> = folder_as_it_is(folder.path()).into_keys().collect();
    assert_eq!(files, ["copy.tif", "ground.tif", "photo.tif", "site.gpkg"]);
    assert!(fs::read(&site).unwrap() == before);
}

#[test]
fn a_raster_whose_tiles_are_webp_pictures_is_read() {
    let folder = tempfile::tempdir().unwrap();
    let [photo, site] = ["photo.tif", "site.gpkg"].map(|name| folder.path().join(name));
    // More than one tile, in colours that change slowly.
    test_files::write_bytes(&photo, (600, 400, 3), CORNER, 30.0, |x, y, band| {
        (20 + x / 5 + y / 8 + band * 20) as u8
    });
    add_to_geopackage(&site, "photo", "WEBP", &photo);
    let (stored, source) = (Raster::open(&site).unwrap(), Raster::open(&photo).unwrap());
    assert_eq!(stored.info().bands.len(), 3);
    for band in 1..=3 {
        let pairs = whole(&stored, band).into_iter().zip(whole(&source, band));
        let off: Vec<f64> = pairs.map(|(new, old)| (new - old).abs()).collect();
        let mean = off.iter().sum::<f64>() / off.len() as f64;
        let farthest = off.into_iter().fold(0.0, f64::max);
        assert!(mean < 3.0 && farthest <= 20.0, "{band}: {mean} {farthest}");
    }
    let bytes = fs::read(&site).unwrap();
    assert!(bytes.windows(7).any(|bytes| bytes == b"WEBPVP8"));
}

#[test]
fn a_raster_that_cannot_be_read_is_a_message_and_the_others_open() {
    let folder = tempfile::tempdir().unwrap();
    let (ground, photo) = write_ground_and_photo(folder.path());
    let site = folder.path().join("site.gpkg");
    add_to_geopackage(&site, "ground", "TIFF", &ground);
    for name in ["broken", "endless", "it's \"odd\"; DROP TABLE broken --"] {
        add_to_geopackage(&site, name, "PNG", &photo);
    }
    let statements = [
        "UPDATE broken SET tile_data = x'89504e470d0a1a0a00000000'",
        "UPDATE gpkg_tile_matrix_set SET max_x = min_x + 3e10, min_y = max_y - 3e10 WHERE table_name = 'endless'",
        "UPDATE gpkg_contents SET max_x = min_x + 3e10, min_y = max_y - 3e10 WHERE table_name = 'endless'",
        "UPDATE gpkg_tile_matrix SET matrix_width = 4000000, matrix_height = 4000000 WHERE table_name = 'endless'",
    ];
    change_database(&site, &statements, false);

    // All are listed.
    let names: Vec<String> = (Raster::layers(&site).unwrap().into_iter())
        .map(|raster| raster.name)
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
    let window = Window {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    let broken = Raster::open_layer(&site, Some("broken")).unwrap();
    let message = broken.read(1, window, 10, 10).unwrap_err().to_string();
    assert!(message.contains("Cannot parse tile data"), "{message}");
    // One that claims to be endless opens, and what is read of it takes the memory of what is read.
    let endless = Raster::open_layer(&site, Some("endless")).unwrap();
    assert_eq!(endless.info().width, 1_000_000_000);
    // Nothing is written beside a GeoPackage, so it is never said to need overviews.
    assert!(!endless.needs_overviews());
    let far = Window {
        x: 999_000_000,
        y: 999_000_000,
        ..window
    };
    assert_eq!(endless.read(1, far, 10, 10).unwrap().len(), 100);
    drop(endless);
    // A name is only ever a name.
    let odd = Raster::open_layer(&site, Some("it's \"odd\"; DROP TABLE broken --")).unwrap();
    let source = Raster::open(&photo).unwrap();
    assert!(whole(&odd, 1) == whole(&source, 1));
    let ground_again = Raster::open_layer(&site, Some("ground")).unwrap();
    assert_eq!(ground_again.info().width, test_files::WIDTH);

    // What another program has not written yet would not be seen.
    let wal = [
        "PRAGMA journal_mode = WAL",
        "UPDATE gpkg_contents SET description = 'new' WHERE table_name = 'ground'",
    ];
    let open = change_database(&site, &wal, true);
    let message = refusal(&site, Some("ground"));
    assert!(message.contains(UNFINISHED), "{message}");
    let message = Raster::layers(&site).unwrap_err().to_string();
    assert!(message.contains(UNFINISHED), "{message}");
    open.unwrap().close().unwrap();
    Raster::open_layer(&site, Some("ground")).unwrap();
}

#[test]
fn a_raster_of_a_geopackage_keeps_its_style_under_its_name_and_its_place_in_a_project() {
    let folder = tempfile::tempdir().unwrap();
    let (ground, photo) = write_ground_and_photo(folder.path());
    let site = folder.path().join("site.gpkg");
    add_to_geopackage(&site, "ground", "TIFF", &ground);
    add_to_geopackage(&site, "photo", "PNG", &photo);
    add_to_geopackage(&site, "a/b", "PNG", &photo);

    let packed = Raster::open_layer(&site, Some("ground")).unwrap();
    let beside = folder.path().join("site.gpkg.ground.style.json");
    assert_eq!(packed.style_file().unwrap(), beside);
    assert!(packed.saved_style().is_none());
    let style = packed.first_style().unwrap();
    style.save(&beside, &[&site], false).unwrap();
    assert!(packed.saved_style().unwrap().unwrap() == style);
    let other = Raster::open_layer(&site, Some("photo")).unwrap();
    assert!(other.saved_style().is_none());
    // A name that cannot be part of the name of a file keeps no style, and nothing is written elsewhere.
    let odd = Raster::open_layer(&site, Some("a/b")).unwrap();
    let message = odd.style_file().unwrap_err().to_string();
    assert!(
        message.contains("its name cannot be part of the name of a file"),
        "{message}"
    );
    assert!(odd.saved_style().is_none());
    drop((other, odd));

    let layer = |file: &Path, layer: Option<&str>| {
        let raster = Raster::open_layer(file, layer).unwrap();
        ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            name: String::new(),
            is_visible: true,
            opacity: 1.0,
            content: LayerContent::File {
                tiles: None,
                file: file.to_owned(),
                style: raster.first_style().unwrap(),
                layer: layer.map(str::to_owned),
            },
        }
    };
    let draw = |layers: Vec<ProjectLayer>| {
        let project = Project {
            arranged: Default::default(),
            views: Default::default(),
            scene: None,
            crs: None,
            view: None,
            layers,
        };
        let go_on = &mut |_| ControlFlow::Continue(());
        let drawn = project.draw(64, &Web::new(None), &[], go_on);
        drawn.map(|drawn| drawn.drawing.picture.rgba)
    };
    // As the file that it was made from looks.
    let own = draw(vec![layer(&ground, None)]).unwrap();
    assert!(own.iter().any(|&part| part != own[0]));
    assert!(draw(vec![layer(&site, Some("ground"))]).unwrap() == own);

    let project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: None,
        view: None,
        layers: vec![layer(&site, Some("ground")), layer(&site, Some("photo"))],
    };
    let file = folder.path().join("site.geotiffy");
    project.save(&file, false).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""layer": "ground""#), "{text}");
    assert_eq!(Project::load(&file).unwrap(), project);
    // A raster that the file does not have says so.
    let mut gone = layer(&site, Some("ground"));
    if let LayerContent::File { layer, .. } = &mut gone.content {
        *layer = Some("roads".into());
    }
    let message = draw(vec![gone]).unwrap_err().to_string();
    assert!(
        message.contains("it has no raster roads: it has ground, photo"),
        "{message}"
    );
    // The name of a raster on what has no style of a raster is refused.
    let mut wrong: serde_json::Value = serde_json::from_str(&text).unwrap();
    let first = wrong["layers"][0].as_object_mut().unwrap();
    assert!(first.remove("style").is_some() && first.contains_key("layer"));
    fs::write(&file, wrong.to_string()).unwrap();
    let message = Project::load(&file).unwrap_err().to_string();
    assert!(
        message.contains("names a raster of its file, but has no style of a raster"),
        "{message}"
    );
}

#[test]
fn a_geopackage_that_holds_one_raster_and_nothing_else_is_read_without_a_name() {
    let folder = tempfile::tempdir().unwrap();
    let (_, photo) = write_ground_and_photo(folder.path());
    let site = folder.path().join("photo.gpkg");
    add_to_geopackage(&site, "photo", "PNG", &photo);

    let contents = Contents::of(&site).unwrap();
    assert!(contents.layers.is_empty());
    assert_eq!(contents.rasters.len(), 1);
    assert!(contents.is_raster(None).unwrap());
    assert!(Contents::names_raster(&site, None).unwrap());
    assert!(Contents::is_raster_in(&site, Some("photo")));
    let message = Contents::names_raster(&site, Some("ground")).unwrap_err();
    let message = message.to_string();
    assert!(
        message.contains("it has no layer ground: it has photo (a raster)"),
        "{message}"
    );
    assert!(
        Features::layers(&site)
            .unwrap_err()
            .to_string()
            .contains(NOTHING)
    );
    let (packed, source) = (Raster::open(&site).unwrap(), Raster::open(&photo).unwrap());
    assert_eq!(packed.info().layer.as_deref(), Some("photo"));
    assert_eq!(whole(&packed, 1), whole(&source, 1));
    // Overviews of another program beside it are not its own, however old they are.
    let beside = folder.path().join("photo.gpkg.ovr");
    fs::write(&beside, "").unwrap();
    let long_ago =
        std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let file = fs::File::options().write(true).open(&beside).unwrap();
    file.set_modified(long_ago).unwrap();
    drop(file);
    assert!(!packed.has_old_overviews());
    drop((packed, source));
    fs::remove_file(&beside).unwrap();

    // One with a single layer of points is no raster, and a file that is no database holds no raster to name.
    let wells = folder.path().join("wells.gpkg");
    write_geopackage(&wells, &[WELLS]);
    assert!(!Contents::names_raster(&wells, None).unwrap());
    assert!(!Contents::names_raster(&photo, None).unwrap());
    add_to_layers(&site, &[WELLS]);
    let message = Contents::names_raster(&site, None).unwrap_err().to_string();
    assert!(
        message.contains("it has 2 layers, of which one has to be named: wells, photo (a raster)"),
        "{message}"
    );
}
