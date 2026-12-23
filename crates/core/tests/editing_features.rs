//! Saving edited features into the file they were read from.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::{Feature, FieldDefn, Geometry, LayerAccess, LayerOptions, OGRFieldType};
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};
use geotiffy_core::{Entry, Features, Holds, VectorEdit, VectorEditing};

fn go_on() -> impl FnMut(f64) -> ControlFlow<()> {
    |_| ControlFlow::Continue(())
}

fn read(path: &Path) -> Features {
    Features::open(path, &mut go_on()).unwrap()
}

fn read_layer(path: &Path, layer: &str) -> Features {
    Features::open_layer(path, Some(layer), &mut go_on()).unwrap()
}

fn collection(features: &[String]) -> String {
    let all = features.join(",\n");
    format!(r#"{{"type": "FeatureCollection", "features": [{all}]}}"#)
}

fn point(x: f64, y: f64, properties: &str) -> String {
    format!(
        r#"{{"type": "Feature", "geometry": {{"type": "Point", "coordinates": [{x}, {y}]}}, "properties": {properties}}}"#
    )
}

/// Three points with a text to remove, a text, a whole number and a number.
fn sites() -> String {
    collection(&[
        point(
            1.0,
            2.0,
            r#"{"gone": "x", "name": "a", "count": 1, "depth": 1.5}"#,
        ),
        point(
            3.0,
            4.0,
            r#"{"gone": "y", "name": "b", "count": 2, "depth": 2.5}"#,
        ),
        point(
            5.0,
            6.0,
            r#"{"gone": "z", "name": "c", "count": 3, "depth": null}"#,
        ),
    ])
}

/// The names of the columns, and the values of each feature as the table shows them.
fn table(features: &Features) -> (Vec<String>, Vec<Vec<Option<String>>>) {
    let columns = &features.info().columns;
    let entry = |feature: usize, column: usize| {
        features.entry(feature, column).map(|entry| match entry {
            Entry::Text(text) => text.to_owned(),
            Entry::Whole(value) => format!("{value}"),
            Entry::Number(value) => format!("{value}"),
        })
    };
    let row = |feature: usize| {
        (0..columns.len())
            .map(|column| entry(feature, column))
            .collect()
    };
    let names = columns.iter().map(|column| column.name.clone()).collect();
    (names, (0..features.len()).map(row).collect())
}

fn texts(rows: &[&[Option<&str>]]) -> Vec<Vec<Option<String>>> {
    let row = |row: &&[Option<&str>]| row.iter().map(|it| it.map(str::to_owned)).collect();
    rows.iter().map(row).collect()
}

fn names(all: &[&str]) -> Vec<String> {
    all.iter().map(|name| name.to_string()).collect()
}

fn calculate(column: &str, expression: &str, among: Option<Vec<usize>>) -> VectorEdit {
    VectorEdit::Calculate {
        column: column.to_owned(),
        expression: expression.to_owned(),
        among,
    }
}

fn set(feature: usize, column: usize, value: &str) -> VectorEdit {
    VectorEdit::Set {
        feature,
        column,
        value: value.to_owned(),
    }
}

/// The usual edits: depths doubled, a name changed, the first column removed, one renamed, and one added with a value in it.
fn edit(editing: &mut VectorEditing) {
    let edits = [
        calculate("depth", "depth * 2", None),
        set(1, 1, "B"),
        VectorEdit::RemoveColumn { column: 0 },
        VectorEdit::RenameColumn {
            column: 1,
            name: "total".into(),
        },
        VectorEdit::AddColumn {
            name: "note".into(),
            holds: Holds::Text,
        },
        calculate("note", "name || '-' || total", Some(vec![2])),
    ];
    for edit in &edits {
        editing.edit(edit).unwrap();
    }
}

fn edited() -> (Vec<String>, Vec<Vec<Option<String>>>) {
    (
        names(&["name", "total", "depth", "note"]),
        texts(&[
            &[Some("a"), Some("1"), Some("3"), None],
            &[Some("B"), Some("2"), Some("5"), None],
            &[Some("c"), Some("3"), None, Some("c-3")],
        ]),
    )
}

/// Adds a layer of one point, with a text, to a GeoPackage.
fn add_layer(path: &Path, name: &str) {
    let options = DatasetOptions {
        open_flags: GdalOpenFlags::GDAL_OF_UPDATE | GdalOpenFlags::GDAL_OF_VECTOR,
        ..Default::default()
    };
    let mut dataset = Dataset::open_ex(path, options).unwrap();
    let layer = dataset
        .create_layer(LayerOptions {
            name,
            ty: gdal::vector::OGRwkbGeometryType::wkbPoint,
            ..Default::default()
        })
        .unwrap();
    FieldDefn::new("label", OGRFieldType::OFTString)
        .unwrap()
        .add_to_layer(&layer)
        .unwrap();
    let mut feature = Feature::new(layer.defn()).unwrap();
    feature
        .set_geometry(Geometry::from_wkt("POINT (7 8)").unwrap())
        .unwrap();
    feature.set_field_string(0, "kept").unwrap();
    feature.create(&layer).unwrap();
}

fn corners(features: &Features) -> Vec<(f64, f64)> {
    (0..features.len())
        .flat_map(|feature| features.shapes(feature).collect::<Vec<_>>())
        .flat_map(|shape| {
            shape
                .rings()
                .flat_map(|ring| ring.0.to_vec())
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn a_layer_of_a_geopackage_is_saved_with_its_values_and_columns_and_the_other_layers_stay() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("sites.geojson");
    fs::write(&source, sites()).unwrap();
    let path = folder.path().join("both.gpkg");
    (read(&source).save(&path, Some("sites"), None, false, &mut go_on())).unwrap();
    add_layer(&path, "other");
    let mut editing = VectorEditing::new(&read_layer(&path, "sites"));

    edit(&mut editing);
    assert!(editing.not_kept().unwrap().is_empty());
    editing.save(&mut go_on()).unwrap();

    assert!(!editing.has_unsaved());
    assert_eq!(table(&read_layer(&path, "sites")), edited());
    let other = read_layer(&path, "other");
    assert_eq!(
        table(&other),
        (names(&["label"]), texts(&[&[Some("kept")]]))
    );
    assert_eq!(corners(&other), [(7.0, 8.0)]);
    // Taken back after saving, and saved again: a value, then the column it was in.
    assert!(editing.undo() && editing.has_unsaved());
    editing.save(&mut go_on()).unwrap();
    assert_eq!(table(&read_layer(&path, "sites")).1[2][3], None);
    assert!(editing.undo());
    editing.save(&mut go_on()).unwrap();
    let (columns, _) = table(&read_layer(&path, "sites"));
    assert_eq!(columns, names(&["name", "total", "depth"]));
    // And made again, with the column the file no longer has.
    assert!(editing.redo() && editing.redo());
    editing.save(&mut go_on()).unwrap();
    assert_eq!(table(&read_layer(&path, "sites")), edited());
}

#[test]
fn geojson_in_another_system_keeps_its_system_and_its_corners() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("utm.geojson");
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32633"}}"#;
    let features = [
        point(500000.125, 4649776.25, r#"{"name": "a", "count": 1}"#),
        point(500010.5, 4649786.75, r#"{"name": "b", "count": 2}"#),
    ];
    let text = collection(&features).replacen('{', &format!("{{{crs}, "), 1);
    fs::write(&path, text).unwrap();
    let mut editing = VectorEditing::new(&read(&path));

    editing.edit(&set(1, 0, "B")).unwrap();
    editing.save(&mut go_on()).unwrap();

    let back = read(&path);
    assert_eq!(
        back.info().crs.as_ref().and_then(|crs| crs.epsg),
        Some(32633)
    );
    assert_eq!(
        corners(&back),
        [(500000.125, 4649776.25), (500010.5, 4649786.75)]
    );
    let rows = texts(&[&[Some("a"), Some("1")], &[Some("B"), Some("2")]]);
    assert_eq!(table(&back), (names(&["name", "count"]), rows));
}

#[test]
fn a_shapefile_keeps_the_files_beside_it_and_says_what_it_cuts_short() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("sites.geojson");
    fs::write(&source, sites()).unwrap();
    let path = folder.path().join("sites.shp");
    (read(&source).save(&path, None, None, false, &mut go_on())).unwrap();
    let notes = path.with_extension("shp.xml");
    fs::write(&notes, "<metadata/>").unwrap();
    let files = || {
        let mut names: Vec<_> = (fs::read_dir(folder.path()).unwrap())
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let before = files();
    let mut editing = VectorEditing::new(&read(&path));

    edit(&mut editing);
    editing.save(&mut go_on()).unwrap();

    assert_eq!(table(&read(&path)), edited());
    assert_eq!(files(), before);
    assert!(before.len() >= 5, "{before:?}");
    assert_eq!(fs::read(&notes).unwrap(), b"<metadata/>");
    editing
        .edit(&VectorEdit::RenameColumn {
            column: 0,
            name: "a much longer name".into(),
        })
        .unwrap();
    assert_eq!(
        editing.not_kept().unwrap(),
        ["a Shapefile names columns with at most 10 letters: \"a much longer name\" are cut short"]
    );
}

#[test]
fn a_file_changed_by_something_else_is_not_saved_into() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("sites.geojson");
    fs::write(&path, sites()).unwrap();
    let mut editing = VectorEditing::new(&read(&path));
    editing.edit(&set(0, 0, "A")).unwrap();
    let changed = sites().replace("\"a\"", "\"z\"");
    fs::write(&path, &changed).unwrap();

    let refused = editing.save(&mut go_on()).unwrap_err().to_string();

    assert!(
        refused
            .ends_with("something else changed it since it was read: open it again, and edit that"),
        "{refused}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), changed);
    assert!(editing.has_unsaved());
}

#[test]
fn a_drawing_is_only_read() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("point.dxf");
    let pairs = [
        "0 SECTION",
        "2 ENTITIES",
        "0 POINT",
        "8 0",
        "10 1.0",
        "20 2.0",
        "0 ENDSEC",
        "0 EOF",
    ];
    let lines: String = pairs
        .iter()
        .map(|pair| pair.replacen(' ', "\n", 1) + "\n")
        .collect();
    fs::write(&path, &lines).unwrap();
    let mut editing = VectorEditing::new(&read(&path));
    editing
        .edit(&VectorEdit::AddColumn {
            name: "note".into(),
            holds: Holds::Text,
        })
        .unwrap();

    let refused = editing.save(&mut go_on()).unwrap_err().to_string();

    assert!(
        refused.ends_with(
            "a DXF file is only read: save the features as a GeoPackage, GeoJSON or Shapefile"
        ),
        "{refused}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), lines);
}

#[test]
fn saving_stopped_halfway_leaves_the_file_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("many.geojson");
    let many: Vec<String> = (0..5000)
        .map(|index| point(index as f64, 1.0, &format!(r#"{{"count": {index}}}"#)))
        .collect();
    fs::write(&source, collection(&many)).unwrap();
    let path = folder.path().join("many.gpkg");
    (read(&source).save(&path, None, None, false, &mut go_on())).unwrap();
    let before = fs::read(&path).unwrap();
    let mut editing = VectorEditing::new(&read(&path));
    editing
        .edit(&calculate("count", "count + 1", None))
        .unwrap();
    let mut reports = 0;

    let stopped = editing.save(&mut |_| {
        reports += 1;
        match reports {
            1 => ControlFlow::Continue(()),
            _ => ControlFlow::Break(()),
        }
    });

    assert!(stopped.unwrap_err().is_cancelled());
    assert_eq!(fs::read(&path).unwrap(), before);
    let mut left: Vec<_> = fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["many.geojson", "many.gpkg"]);
    assert!(editing.has_unsaved());
    editing.save(&mut go_on()).unwrap();
    assert_eq!(table(&read(&path)).1[4999], texts(&[&[Some("5000")]])[0]);
}
