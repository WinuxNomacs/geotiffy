//! GeoPackages: databases that hold several layers of points, lines and polygons.

use std::collections::BTreeMap;
use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::OGRwkbGeometryType::{wkbNone, wkbPoint, wkbPolygon, wkbUnknown};
use geotiffy_core::{
    DecimalMark, Entry, Error, Features, Holds, Separator, ShapeKind, TableColumn, TableReading,
};
use test_files::{PackageLayer, change_database, write_database, write_geopackage};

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
