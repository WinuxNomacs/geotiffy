//! Saving edited features into the file they were read from.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use gdal::vector::{Feature, FieldDefn, Geometry, LayerAccess, LayerOptions, OGRFieldType};
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};
use geotiffy_core::{
    DecimalMark, Entry, Features, Holds, PointTable, Separator, TableLayout, VectorEdit,
    VectorEditing,
};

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
    editing.can_save().unwrap();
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
fn geojson_keeps_a_new_column_that_has_no_values_yet() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("sites.geojson");
    let features = [
        point(1.0, 2.0, r#"{"name": "a"}"#),
        point(3.0, 4.0, r#"{"name": "b"}"#),
    ];
    fs::write(&path, collection(&features)).unwrap();
    let mut editing = VectorEditing::new(&read(&path));

    for (name, holds) in [("note", Holds::Text), ("count", Holds::Whole)] {
        let add = VectorEdit::AddColumn {
            name: name.into(),
            holds,
        };
        editing.edit(&add).unwrap();
    }
    editing.save(&mut go_on()).unwrap();

    let rows = texts(&[&[Some("a"), None, None], &[Some("b"), None, None]]);
    assert_eq!(
        table(&read(&path)),
        (names(&["name", "note", "count"]), rows)
    );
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
    let said = editing.can_save().unwrap_err().to_string();
    assert_eq!(
        said,
        "a DXF file is only read: save the features as a GeoPackage, GeoJSON or Shapefile"
    );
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

// --- KML, KMZ and GPX ---

const KML: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <name>survey</name>
    <Style id="red"><LineStyle><color>ff0000ff</color></LineStyle></Style>
    <!-- kept as it is -->
    <Folder>
      <name>sites</name>
      <Placemark id="a">
        <name>first</name>
        <description><![CDATA[<b>bold</b>]]></description>
        <styleUrl>#red</styleUrl>
        <ExtendedData>
          <Data name="count"><value>1</value></Data>
          <Data name="depth"><value>1.5</value></Data>
        </ExtendedData>
        <Point><coordinates>1,2</coordinates></Point>
      </Placemark>
      <Placemark>
        <name>second</name>
        <ExtendedData>
          <SchemaData schemaUrl="#s"><SimpleData name="count">2</SimpleData></SchemaData>
        </ExtendedData>
        <Point><coordinates>3,4</coordinates></Point>
      </Placemark>
      <Placemark>
        <Point><coordinates>5,6</coordinates></Point>
      </Placemark>
    </Folder>
  </Document>
</kml>
"##;

/// A name changed and a description cleared, a value in a `SimpleData` changed, a column removed, and a new one with a name
/// for a place that had neither.
fn edit_kml(editing: &mut VectorEditing) {
    let edits = [
        set(0, 0, "First & best"),
        set(0, 1, ""),
        set(1, 2, "20"),
        VectorEdit::RemoveColumn { column: 3 },
        VectorEdit::AddColumn {
            name: "note".into(),
            holds: Holds::Text,
        },
        set(2, 3, "new"),
        set(2, 0, "third"),
    ];
    for edit in &edits {
        editing.edit(edit).unwrap();
    }
}

fn edited_kml() -> String {
    KML.replace("<name>first</name>", "<name>First &amp; best</name>")
        .replace("\n        <description><![CDATA[<b>bold</b>]]></description>", "")
        .replace("\n          <Data name=\"depth\"><value>1.5</value></Data>", "")
        .replace(">2</SimpleData>", ">20</SimpleData>")
        .replace(
            "      <Placemark>\n        <Point><coordinates>5,6",
            "      <Placemark>\n        <name>third</name>\n        <ExtendedData><Data name=\"note\"><value>new</value></Data></ExtendedData>\n        <Point><coordinates>5,6",
        )
}

#[test]
fn a_kml_keeps_everything_but_the_values_that_changed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("survey.kml");
    fs::write(&path, KML).unwrap();
    let mut editing = VectorEditing::new(&read(&path));
    assert_eq!(
        table(editing.features()).0,
        names(&["name", "description", "count", "depth"])
    );

    edit_kml(&mut editing);
    assert_eq!(
        editing.not_kept().unwrap(),
        ["a KML keeps no column without values: \"description\" is not kept"]
    );
    editing.save(&mut go_on()).unwrap();

    assert_eq!(fs::read_to_string(&path).unwrap(), edited_kml());
    let back = read(&path);
    let rows = texts(&[
        &[Some("First & best"), Some("1"), None],
        &[Some("second"), Some("20"), None],
        &[Some("third"), None, Some("new")],
    ]);
    assert_eq!(table(&back), (names(&["name", "count", "note"]), rows));
}

#[test]
fn a_renamed_column_of_a_kml_is_written_under_its_new_name() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("survey.kml");
    fs::write(&path, KML).unwrap();
    let mut editing = VectorEditing::new(&read(&path));

    let rename = VectorEdit::RenameColumn {
        column: 2,
        name: "total".into(),
    };
    editing.edit(&rename).unwrap();
    editing.save(&mut go_on()).unwrap();

    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("\"count\""), "{text}");
    let kept = text.contains("<Data name=\"depth\"><value>1.5</value></Data>\n          <Data name=\"total\"><value>1</value></Data>");
    assert!(kept, "{text}");
    assert!(
        text.contains("<SchemaData schemaUrl=\"#s\"></SchemaData>"),
        "{text}"
    );
    let (columns, rows) = table(&read(&path));
    assert_eq!(columns, names(&["name", "description", "depth", "total"]));
    let totals: Vec<_> = rows.iter().map(|row| row[3].clone()).collect();
    assert_eq!(totals, [Some("1".into()), Some("2".into()), None]);
}

#[test]
fn a_kmz_keeps_every_other_file_in_it() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("survey.kmz");
    let picture: Vec<u8> = (0..=255).collect();
    let mission = b"<?xml version=\"1.0\"?>\n<wpml:mission/>\n";
    test_files::write_zip(
        &path,
        &[
            ("doc.kml", KML.as_bytes()),
            ("files/icon.png", &picture),
            ("wpmz/waylines.wpml", mission),
        ],
    );
    let mut editing = VectorEditing::new(&read(&path));

    edit_kml(&mut editing);
    editing.save(&mut go_on()).unwrap();

    let files = test_files::read_zip(&path);
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["doc.kml", "files/icon.png", "wpmz/waylines.wpml"]);
    assert_eq!(String::from_utf8(files[0].1.clone()).unwrap(), edited_kml());
    assert_eq!(files[1].1, picture);
    assert_eq!(files[2].1, mission);
    assert_eq!(table(&read(&path)).1[2][0].as_deref(), Some("third"));
}

#[test]
fn a_kml_in_another_encoding_is_saved_in_utf8_and_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("old.kml");
    let text = KML
        .replace("UTF-8", "windows-1252")
        .replace("<name>second</name>", "<name>caf\u{e9}</name>");
    let bytes: Vec<u8> = text.chars().map(|letter| letter as u8).collect();
    fs::write(&path, bytes).unwrap();
    let mut editing = VectorEditing::new(&read(&path));

    editing.edit(&set(0, 0, "na\u{ef}ve")).unwrap();
    assert_eq!(
        editing.not_kept().unwrap(),
        ["it is written in windows-1252, and is saved in UTF-8"]
    );
    editing.save(&mut go_on()).unwrap();

    let written = fs::read_to_string(&path).unwrap();
    let expected = text
        .replace("windows-1252", "UTF-8")
        .replace("first", "na\u{ef}ve");
    assert_eq!(written, expected);
}

const GPX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <metadata><name>trip</name></metadata>
  <wpt lat="45.5" lon="6.25">
    <ele>1200</ele>
    <name>hut</name>
    <sym>Lodge</sym>
  </wpt>
  <wpt lat="45.75" lon="6.5"/>
  <trk><name>walk</name><trkseg><trkpt lat="45.5" lon="6.25"/><trkpt lat="45.6" lon="6.3"/></trkseg></trk>
</gpx>
"#;

#[test]
fn a_gpx_file_gets_each_value_where_its_schema_puts_it() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("trip.gpx");
    fs::write(&path, GPX).unwrap();
    let mut editing = VectorEditing::new(&read_layer(&path, "waypoints"));
    let add = |name: &str| VectorEdit::AddColumn {
        name: name.into(),
        holds: Holds::Text,
    };

    for edit in [
        set(1, 0, "spring"),
        add("cmt"),
        set(0, 2, "warm"),
        add("guide"),
        set(0, 3, "Ann"),
    ] {
        editing.edit(&edit).unwrap();
    }
    editing.save(&mut go_on()).unwrap();

    let expected = GPX
        .replace(
            "    <sym>Lodge</sym>\n",
            "    <cmt>warm</cmt>\n    <sym>Lodge</sym>\n    <extensions><guide>Ann</guide></extensions>\n",
        )
        .replace(
            r#"<wpt lat="45.75" lon="6.5"/>"#,
            r#"<wpt lat="45.75" lon="6.5"><name>spring</name></wpt>"#,
        );
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let back = read_layer(&path, "waypoints");
    assert_eq!(corners(&back), [(6.25, 45.5), (6.5, 45.75)]);
    for name in ["my note", "ele"] {
        editing.edit(&add(name)).unwrap();
        editing.edit(&set(0, 4, "x")).unwrap();
        let refused = editing.not_kept().unwrap_err().to_string();
        assert!(
            refused.starts_with(&format!("a GPX file cannot have a column \"{name}\"")),
            "{refused}"
        );
        assert!(editing.undo() && editing.undo());
    }
}

#[test]
fn the_track_and_segment_of_a_track_point_cannot_change() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("trip.gpx");
    fs::write(&path, GPX).unwrap();
    let mut editing = VectorEditing::new(&read_layer(&path, "track_points"));
    assert_eq!(table(editing.features()).0, names(&["track", "segment"]));

    editing.edit(&set(1, 1, "2")).unwrap();
    let refused = editing.save(&mut go_on()).unwrap_err().to_string();

    assert!(
        refused.ends_with("the column \"segment\" of track points says where each is in its track, and the file does not hold it: it cannot change"),
        "{refused}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), GPX);
}

// --- Tables ---

const TABLE: &str = "id;x;y;name;depth\r\n1;6,25;45,5;hut;1,5\r\n\r\n2;6,5;45,75;\"spring; cold\";2\r\nno place;;;lost;\r\n3; 6,75 ;46;\"lake\";3,25\r\n";

fn table_layout() -> TableLayout {
    TableLayout {
        separator: Separator::Semicolon,
        decimal: DecimalMark::Comma,
        has_header: true,
        east: 1,
        north: 2,
        height: None,
    }
}

fn read_table(path: &Path, layout: &TableLayout) -> Features {
    let table = PointTable::read(path).unwrap();
    table.features(layout, &mut go_on()).unwrap()
}

#[test]
fn a_table_keeps_every_row_that_did_not_change_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("points.csv");
    fs::write(&path, TABLE).unwrap();
    let mut editing = VectorEditing::new(&read_table(&path, &table_layout()));
    assert_eq!(table(editing.features()).0, names(&["id", "name", "depth"]));

    editing.edit(&set(1, 1, "spring, warm")).unwrap();
    editing
        .edit(&calculate("depth", "depth * 2", Some(vec![0])))
        .unwrap();
    assert!(editing.not_kept().unwrap().is_empty());
    editing.save(&mut go_on()).unwrap();

    let expected = TABLE
        .replace(
            "2;6,5;45,75;\"spring; cold\";2",
            "2;6,5;45,75;spring, warm;2",
        )
        .replace("hut;1,5", "hut;3");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn columns_that_go_or_come_change_every_row_and_move_the_place() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("points.csv");
    fs::write(&path, TABLE).unwrap();
    let mut editing = VectorEditing::new(&read_table(&path, &table_layout()));

    for edit in [
        VectorEdit::RemoveColumn { column: 0 },
        VectorEdit::RenameColumn {
            column: 0,
            name: "label".into(),
        },
        VectorEdit::AddColumn {
            name: "note".into(),
            holds: Holds::Text,
        },
        set(2, 2, "new; and \"quoted\""),
    ] {
        editing.edit(&edit).unwrap();
    }
    editing.save(&mut go_on()).unwrap();

    let expected = "x;y;label;depth;note\r\n6,25;45,5;hut;1,5\r\n\r\n6,5;45,75;\"spring; cold\";2\r\n;;lost\r\n6,75;46;lake;3,25;\"new; and \"\"quoted\"\"\"\r\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let moved = TableLayout {
        east: 0,
        north: 1,
        ..table_layout()
    };
    assert_eq!(editing.features().info().table, Some(moved.clone()));
    // Saved again, as it is read now.
    editing.edit(&set(0, 0, "Hut")).unwrap();
    editing.save(&mut go_on()).unwrap();
    let back = read_table(&path, &moved);
    assert_eq!(
        table(&back).1[0],
        texts(&[&[Some("Hut"), Some("1.5"), None]])[0]
    );
    assert_eq!(corners(&back), [(6.25, 45.5), (6.5, 45.75), (6.75, 46.0)]);
}

#[test]
fn a_table_without_a_header_or_in_another_encoding_says_what_it_does_not_keep() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("old.txt");
    let text = "6.25,45.5,caf\u{e9}\n6.5,45.75,lake\n";
    let bytes: Vec<u8> = text.chars().map(|letter| letter as u8).collect();
    fs::write(&path, bytes).unwrap();
    let layout = TableLayout {
        separator: Separator::Comma,
        decimal: DecimalMark::Point,
        has_header: false,
        east: 0,
        north: 1,
        height: None,
    };
    let mut editing = VectorEditing::new(&read_table(&path, &layout));

    let rename = VectorEdit::RenameColumn {
        column: 0,
        name: "place".into(),
    };
    editing.edit(&rename).unwrap();
    editing.edit(&set(1, 0, "lac")).unwrap();
    assert_eq!(
        editing.not_kept().unwrap(),
        [
            "it is written in Windows-1252, and is saved in UTF-8",
            "a table without a header keeps no names of columns: \"place\" is not kept"
        ]
    );
    editing.save(&mut go_on()).unwrap();

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "6.25,45.5,caf\u{e9}\n6.5,45.75,lac\n"
    );
}
