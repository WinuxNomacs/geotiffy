//! Saving features whose shapes changed, that were added, removed or merged, into the file they were read from.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use geotiffy_core::{
    DecimalMark, Entry, FeatureCorner, Features, NewFeature, PointTable, Separator, ShapeCorners,
    ShapeKind, TableLayout, VectorEdit, VectorEditing,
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

/// Four points named a to d, with a count.
fn sites() -> String {
    let point = |x: f64, name: &str, count: i64| {
        format!(
            r#"{{"type": "Feature", "geometry": {{"type": "Point", "coordinates": [{x}, 1]}}, "properties": {{"name": "{name}", "count": {count}}}}}"#
        )
    };
    let all = [
        point(1.0, "a", 1),
        point(2.0, "b", 2),
        point(3.0, "c", 3),
        point(4.0, "d", 4),
    ];
    format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        all.join(",")
    )
}

/// A feature: its name, and its corners, shape by shape.
type Listed = (Option<String>, Vec<(ShapeKind, Vec<(f64, f64)>)>);

/// Each feature: its name, and its corners, shape by shape.
fn listed(features: &Features) -> Vec<Listed> {
    (0..features.len())
        .map(|row| {
            let name = match features.entry(row, 0) {
                Some(Entry::Text(text)) => Some(text.to_owned()),
                _ => None,
            };
            let shapes = (features.shape_corners(row).into_iter())
                .map(|shape| {
                    let corners = shape
                        .rings
                        .iter()
                        .flatten()
                        .map(|corner| (corner.x, corner.y));
                    (shape.kind, corners.collect())
                })
                .collect();
            (name, shapes)
        })
        .collect()
}

fn point(name: &str, x: f64) -> Listed {
    (
        Some(name.to_owned()),
        vec![(ShapeKind::Points, vec![(x, 1.0)])],
    )
}

fn shape(kind: ShapeKind, corners: &[(f64, f64)]) -> ShapeCorners {
    ShapeCorners {
        kind,
        rings: vec![
            corners
                .iter()
                .map(|&(x, y)| FeatureCorner::at(x, y))
                .collect(),
        ],
    }
}

fn new_feature(name: &str, shape: ShapeCorners) -> VectorEdit {
    VectorEdit::Add {
        features: vec![NewFeature {
            shapes: vec![shape],
            values: vec![(0, name.to_owned())],
        }],
    }
}

fn named(editing: &mut VectorEditing, row: usize, name: &str) {
    let set = VectorEdit::Set {
        feature: row,
        column: 0,
        value: name.to_owned(),
    };
    editing.edit(&set).unwrap();
}

#[test]
fn a_geopackage_keeps_shapes_moved_added_and_removed_and_finds_its_features_again_after_undo() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("sites.geojson");
    fs::write(&source, sites()).unwrap();
    let path = folder.path().join("sites.gpkg");
    (read(&source).save(&path, Some("sites"), None, false, &mut go_on())).unwrap();
    let mut editing = VectorEditing::new(&read_layer(&path, "sites"));

    let moved = VectorEdit::Move {
        features: vec![0],
        by: (10.0, 0.0),
    };
    editing.edit(&moved).unwrap();
    editing
        .edit(&new_feature("e", shape(ShapeKind::Points, &[(5.0, 1.0)])))
        .unwrap();
    editing
        .edit(&VectorEdit::Remove { features: vec![1] })
        .unwrap();
    editing.save(&mut go_on()).unwrap();
    let saved = [
        point("a", 11.0),
        point("c", 3.0),
        point("d", 4.0),
        point("e", 5.0),
    ];
    assert_eq!(listed(&read_layer(&path, "sites")), saved);

    // A layer of single points holds neither several in one feature, nor a polygon.
    editing
        .edit(&VectorEdit::Merge {
            features: vec![0, 1],
        })
        .unwrap();
    let refused = editing.save(&mut go_on()).unwrap_err().to_string();
    assert!(
        refused.ends_with(
            "this layer of the file holds one point, and feature 1 is several points: save the features as a new file instead"
        ),
        "{refused}"
    );
    assert!(editing.undo());
    let triangle = shape(ShapeKind::Polygon, &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)]);
    editing.edit(&new_feature("f", triangle)).unwrap();
    let refused = editing.save(&mut go_on()).unwrap_err().to_string();
    assert!(refused.ends_with("this layer of the file holds one point, and feature 5 is one polygon: save the features as a new file instead"), "{refused}");
    assert!(editing.undo());
    assert_eq!(listed(&read_layer(&path, "sites")), saved);

    // The removed feature comes back after it was saved: it is new to the file, which puts it last. A value given to it
    // then is saved into it, and into no other.
    assert!(editing.undo());
    editing.save(&mut go_on()).unwrap();
    named(&mut editing, 1, "B");
    named(&mut editing, 4, "E");
    editing.save(&mut go_on()).unwrap();
    let back = [
        point("a", 11.0),
        point("c", 3.0),
        point("d", 4.0),
        point("E", 5.0),
        point("B", 2.0),
    ];
    assert_eq!(listed(&read_layer(&path, "sites")), back);
    assert!(!editing.has_unsaved());
}

#[test]
fn geojson_holds_any_shape_and_finds_its_features_again_after_some_are_removed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("sites.geojson");
    fs::write(&path, sites()).unwrap();
    let mut editing = VectorEditing::new(&read(&path));

    editing
        .edit(&VectorEdit::Merge {
            features: vec![2, 3],
        })
        .unwrap();
    let line = shape(ShapeKind::Line, &[(0.0, 0.0), (2.0, 2.0), (4.0, 0.0)]);
    editing.edit(&new_feature("path", line)).unwrap();
    editing
        .edit(&VectorEdit::Remove { features: vec![0] })
        .unwrap();
    editing.save(&mut go_on()).unwrap();
    let both = (
        Some("c".to_owned()),
        vec![(ShapeKind::Points, vec![(3.0, 1.0), (4.0, 1.0)])],
    );
    let path_line = (
        Some("path".to_owned()),
        vec![(ShapeKind::Line, vec![(0.0, 0.0), (2.0, 2.0), (4.0, 0.0)])],
    );
    assert_eq!(
        listed(&read(&path)),
        [point("b", 2.0), both.clone(), path_line.clone()]
    );

    // GDAL numbers the features of a GeoJSON file again as it writes it: the second is found by its new number.
    named(&mut editing, 1, "C");
    editing.save(&mut go_on()).unwrap();
    let renamed = (Some("C".to_owned()), both.1);
    assert_eq!(listed(&read(&path)), [point("b", 2.0), renamed, path_line]);
}

#[test]
fn a_shapefile_keeps_moved_and_removed_points_and_refuses_other_kinds() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("sites.geojson");
    fs::write(&source, sites()).unwrap();
    let path = folder.path().join("sites.shp");
    (read(&source).save(&path, None, None, false, &mut go_on())).unwrap();
    let mut editing = VectorEditing::new(&read(&path));

    editing
        .edit(&VectorEdit::Remove {
            features: vec![0, 2],
        })
        .unwrap();
    let moved = VectorEdit::Move {
        features: vec![1],
        by: (0.5, 2.0),
    };
    editing.edit(&moved).unwrap();
    editing.save(&mut go_on()).unwrap();
    let moved_d = (
        Some("d".to_owned()),
        vec![(ShapeKind::Points, vec![(4.5, 3.0)])],
    );
    assert_eq!(listed(&read(&path)), [point("b", 2.0), moved_d.clone()]);
    // The file is packed as it is closed, which numbers its features again.
    named(&mut editing, 1, "D");
    editing.save(&mut go_on()).unwrap();
    assert_eq!(listed(&read(&path)).last().unwrap().0.as_deref(), Some("D"));

    let line = shape(ShapeKind::Line, &[(0.0, 0.0), (1.0, 1.0)]);
    editing.edit(&new_feature("path", line)).unwrap();
    let refused = editing.save(&mut go_on()).unwrap_err().to_string();
    assert!(refused.ends_with("this layer of the file holds one point, and feature 3 is one line: save the features as a new file instead"), "{refused}");
    assert!(editing.undo());
    let mut high = shape(ShapeKind::Points, &[(7.0, 1.0)]);
    high.rings[0][0].height = 12.5;
    editing.edit(&new_feature("high", high)).unwrap();
    assert_eq!(
        editing.not_kept().unwrap(),
        ["this Shapefile has no heights: those given to corners are not kept"]
    );
    editing.save(&mut go_on()).unwrap();
    assert_eq!(listed(&read(&path)).len(), 3);
}

const FIELD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <name>Field</name>
    <Style id="red"><LineStyle><color>ff0000ff</color></LineStyle></Style>
    <Placemark>
      <name>gate</name>
      <styleUrl>#red</styleUrl>
      <Point><coordinates>1,1</coordinates></Point>
    </Placemark>
    <Placemark>
      <name>fence</name>
      <LineString><tessellate>1</tessellate><coordinates>0,0 1,0 2,0</coordinates></LineString>
    </Placemark>
    <Placemark>
      <name>barn</name>
      <Polygon><altitudeMode>absolute</altitudeMode><outerBoundaryIs><LinearRing><coordinates>0,0,5 1,0,5 1,1,5 0,0,5</coordinates></LinearRing></outerBoundaryIs></Polygon>
    </Placemark>
  </Document>
</kml>
"#;

#[test]
fn a_kml_moves_corners_in_its_text_and_keeps_everything_else_to_the_byte() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("field.kml");
    fs::write(&path, FIELD).unwrap();
    let mut editing = VectorEditing::new(&read(&path));

    let moved = VectorEdit::Move {
        features: vec![0],
        by: (0.5, 0.0),
    };
    editing.edit(&moved).unwrap();
    let fence = shape(
        ShapeKind::Line,
        &[(0.0, 0.0), (1.0, 0.0), (1.5, 0.5), (2.0, 0.0)],
    );
    let reshaped = VectorEdit::Reshape {
        features: vec![(1, vec![fence])],
    };
    editing.edit(&reshaped).unwrap();
    editing.save(&mut go_on()).unwrap();
    let expected = FIELD
        .replace("<coordinates>1,1<", "<coordinates>1.5,1<")
        .replace("0,0 1,0 2,0", "0,0 1,0 1.5,0.5 2,0");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn a_kml_takes_out_removed_placemarks_and_writes_new_and_merged_ones_beside_their_neighbours() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("field.kml");
    fs::write(&path, FIELD).unwrap();
    let mut editing = VectorEditing::new(&read(&path));

    // A height that no value says what it is measured from is from the sea.
    let mut well = shape(ShapeKind::Points, &[(3.0, 3.0)]);
    well.rings[0][0].height = 2.0;
    editing.edit(&new_feature("well", well)).unwrap();
    editing
        .edit(&VectorEdit::Remove { features: vec![1] })
        .unwrap();
    editing.save(&mut go_on()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("fence"), "{text}");
    let well = "\n    <Placemark>\n      <name>well</name>\n      <Point><altitudeMode>absolute</altitudeMode><coordinates>3,3,2</coordinates></Point>\n    </Placemark>\n  </Document>";
    assert!(text.contains(well), "{text}");
    assert!(text.contains("<Style id=\"red\">"), "{text}");

    // Taken back after it was saved, the fence is new to the file, and goes where it was.
    assert!(editing.undo());
    editing.save(&mut go_on()).unwrap();
    let names: Vec<Option<String>> = listed(&read(&path)).into_iter().map(|it| it.0).collect();
    let names: Vec<Option<&str>> = names.iter().map(Option::as_deref).collect();
    assert_eq!(
        names,
        [Some("gate"), Some("fence"), Some("barn"), Some("well")]
    );

    // Points merged are several of one placemark; a polygon given another shape is written anew, with its heights.
    editing
        .edit(&VectorEdit::Merge {
            features: vec![0, 3],
        })
        .unwrap();
    let mut roof = shape(ShapeKind::Line, &[(0.0, 0.0), (1.0, 1.0)]);
    for corner in &mut roof.rings[0] {
        corner.height = 7.5;
    }
    let reshaped = VectorEdit::Reshape {
        features: vec![(2, vec![roof])],
    };
    editing.edit(&reshaped).unwrap();
    editing.save(&mut go_on()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("<MultiGeometry><Point><altitudeMode>absolute</altitudeMode><coordinates>1,1</coordinates></Point><Point><altitudeMode>absolute</altitudeMode><coordinates>3,3,2</coordinates></Point></MultiGeometry>"),
        "{text}"
    );
    assert!(
        text.contains("<LineString><altitudeMode>absolute</altitudeMode><coordinates>0,0,7.5 1,1,7.5</coordinates></LineString>"),
        "{text}"
    );
    let back = read(&path);
    let gate = (
        Some("gate".to_owned()),
        vec![(ShapeKind::Points, vec![(1.0, 1.0), (3.0, 3.0)])],
    );
    assert_eq!(listed(&back)[0], gate);
    assert_eq!(back.shape_corners(2)[0].rings[0][1].height, 7.5);

    // Heights that the altitudeMode would drop are refused.
    let mode = (back.info().columns.iter())
        .position(|column| column.name == "altitudeMode")
        .unwrap();
    let flat = VectorEdit::Set {
        feature: 2,
        column: mode,
        value: "clampToGround".to_owned(),
    };
    editing.edit(&flat).unwrap();
    let moved = VectorEdit::Move {
        features: vec![2],
        by: (1.0, 0.0),
    };
    editing.edit(&moved).unwrap();
    let refused = editing.save(&mut go_on()).unwrap_err().to_string();
    assert!(
        refused.ends_with(
            "the altitudeMode of feature 3 is \"clampToGround\", which does not fit its heights: it would be \"absolute\""
        ),
        "{refused}"
    );
}

const WALK: &str = r#"<?xml version="1.0"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <wpt lat="45.5" lon="3.5"><ele>812.5</ele><name>Spring</name></wpt>
  <wpt lat="45.6" lon="3.6"><name>Hut</name></wpt>
  <rte><name>Plan</name>
    <rtept lat="45" lon="3"><ele>800</ele><name>Start</name></rtept>
    <rtept lat="45.5" lon="3.5"/>
  </rte>
  <trk><name>Morning</name>
    <trkseg>
      <trkpt lat="45" lon="3"><ele>800</ele><time>2026-05-01T10:00:00Z</time></trkpt>
      <trkpt lat="45.25" lon="3.25"><ele>801</ele></trkpt>
    </trkseg>
  </trk>
</gpx>
"#;

#[test]
fn a_gpx_file_moves_points_in_place_and_adds_waypoints_route_points_and_segments() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("walk.gpx");
    fs::write(&path, WALK).unwrap();

    let mut waypoints = VectorEditing::new(&read_layer(&path, "waypoints"));
    let moved = VectorEdit::Move {
        features: vec![0],
        by: (0.25, 0.25),
    };
    waypoints.edit(&moved).unwrap();
    let mut hut = shape(ShapeKind::Points, &[(3.6, 45.6)]);
    hut.rings[0][0].height = 900.0;
    let raised = VectorEdit::Reshape {
        features: vec![(1, vec![hut])],
    };
    waypoints.edit(&raised).unwrap();
    waypoints
        .edit(&new_feature(
            "Well",
            shape(ShapeKind::Points, &[(3.75, 45.75)]),
        ))
        .unwrap();
    waypoints.save(&mut go_on()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let expected = "  <wpt lat=\"45.75\" lon=\"3.75\"><ele>812.5</ele><name>Spring</name></wpt>\n  <wpt lat=\"45.6\" lon=\"3.6\"><ele>900</ele><name>Hut</name></wpt>\n  <wpt lat=\"45.75\" lon=\"3.75\">\n    <name>Well</name>\n  </wpt>\n  <rte>";
    assert!(text.contains(expected), "{text}");

    let mut routes = VectorEditing::new(&read_layer(&path, "routes"));
    let plan = shape(ShapeKind::Line, &[(3.0, 45.0), (3.25, 45.25), (3.5, 45.5)]);
    let reshaped = VectorEdit::Reshape {
        features: vec![(0, vec![plan])],
    };
    routes.edit(&reshaped).unwrap();
    routes.save(&mut go_on()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let expected = "<name>Start</name></rtept>\n    <rtept lat=\"45.25\" lon=\"3.25\"/>\n    <rtept lat=\"45.5\" lon=\"3.5\"/>";
    assert!(text.contains(expected), "{text}");
    let shorter = shape(ShapeKind::Line, &[(3.25, 45.25), (3.5, 45.5)]);
    let reshaped = VectorEdit::Reshape {
        features: vec![(0, vec![shorter])],
    };
    routes.edit(&reshaped).unwrap();
    routes.save(&mut go_on()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let expected = "<rte><name>Plan</name>\n    <rtept lat=\"45.25\" lon=\"3.25\"/>\n    <rtept lat=\"45.5\" lon=\"3.5\"/>\n  </rte>";
    assert!(text.contains(expected), "{text}");

    // Moved points keep what else they hold; a line merged into the track is a segment of its own.
    let mut tracks = VectorEditing::new(&read_layer(&path, "tracks"));
    let moved = VectorEdit::Move {
        features: vec![0],
        by: (0.5, 0.5),
    };
    tracks.edit(&moved).unwrap();
    tracks
        .edit(&new_feature(
            "Evening",
            shape(ShapeKind::Line, &[(4.0, 46.0), (4.5, 46.5)]),
        ))
        .unwrap();
    tracks
        .edit(&VectorEdit::Merge {
            features: vec![0, 1],
        })
        .unwrap();
    tracks.save(&mut go_on()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let expected = "<ele>801</ele></trkpt>\n    </trkseg>\n    <trkseg>\n      <trkpt lat=\"46\" lon=\"4\"/>\n      <trkpt lat=\"46.5\" lon=\"4.5\"/>\n    </trkseg>\n  </trk>";
    assert!(text.contains(expected), "{text}");
    assert!(
        text.contains("<ele>800</ele><time>2026-05-01T10:00:00Z</time>"),
        "{text}"
    );
    let back = read_layer(&path, "tracks");
    assert_eq!(listed(&back), listed(tracks.features()));
    assert_eq!(back.shape_corners(0)[0].rings[0][1].height, 801.0);

    // A point of a track moves, and goes.
    let mut points = VectorEditing::new(&read_layer(&path, "track_points"));
    points
        .edit(&VectorEdit::Remove { features: vec![0] })
        .unwrap();
    points.save(&mut go_on()).unwrap();
    assert_eq!(read_layer(&path, "track_points").len(), 3);
    assert!(!fs::read_to_string(&path).unwrap().contains("<time>"));
}

#[test]
fn a_gpx_file_refuses_shapes_that_its_layers_cannot_hold() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("walk.gpx");
    fs::write(&path, WALK).unwrap();
    let refused = |layer: &str, edit: VectorEdit| {
        let mut editing = VectorEditing::new(&read_layer(&path, layer));
        editing.edit(&edit).unwrap();
        editing.save(&mut go_on()).unwrap_err().to_string()
    };
    let merged = refused(
        "waypoints",
        VectorEdit::Merge {
            features: vec![0, 1],
        },
    );
    assert!(merged.ends_with("a waypoint of a GPX file is one point, and feature 1 is several points: save the features as a new file instead"), "{merged}");
    let field = shape(ShapeKind::Polygon, &[(3.0, 45.0), (3.5, 45.0), (3.5, 45.5)]);
    let polygon = refused("routes", new_feature("Field", field));
    assert!(polygon.ends_with("a route of a GPX file is one line, and feature 2 is one polygon: save the features as a new file instead"), "{polygon}");
    let more = NewFeature {
        shapes: vec![shape(ShapeKind::Points, &[(3.0, 45.0)])],
        values: Vec::new(),
    };
    let added = refused(
        "track_points",
        VectorEdit::Add {
            features: vec![more],
        },
    );
    assert!(added.ends_with("a point of a track cannot be added among the track points: it belongs to a track, in the layer \"tracks\""), "{added}");
    let mut above = shape(ShapeKind::Points, &[(3.0, 45.0)]);
    above.rings[0][0].above_ground = 2.0;
    let above = refused("waypoints", new_feature("Mast", above));
    assert!(above.ends_with("a GPX file holds heights above the sea only, and feature 3 has heights above the ground: save the features as a new file instead"), "{above}");
    assert_eq!(fs::read_to_string(&path).unwrap(), WALK);
}

const HEIGHTS: &str = "id;x;y;h;name\r\n1;6,25;45,5;100;hut\r\n2;6,5;45,75;;spring\r\nno place;;;;lost\r\n3;6,75;46;120;lake\r\n";

fn read_table(path: &Path, layout: &TableLayout) -> Features {
    let table = PointTable::read(path).unwrap();
    table.features(layout, &mut go_on()).unwrap()
}

#[test]
fn a_table_moves_adds_and_removes_rows_and_leaves_the_others_as_they_were() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("points.csv");
    fs::write(&path, HEIGHTS).unwrap();
    let layout = TableLayout {
        separator: Separator::Semicolon,
        decimal: DecimalMark::Comma,
        has_header: true,
        east: 1,
        north: 2,
        height: Some(3),
    };
    let mut editing = VectorEditing::new(&read_table(&path, &layout));

    let moved = VectorEdit::Move {
        features: vec![0],
        by: (0.25, 0.0),
    };
    editing.edit(&moved).unwrap();
    editing
        .edit(&VectorEdit::Remove { features: vec![1] })
        .unwrap();
    let mut well = shape(ShapeKind::Points, &[(7.0, 46.25)]);
    well.rings[0][0].height = 5.5;
    let well = NewFeature {
        shapes: vec![well],
        values: vec![(1, "well".to_owned())],
    };
    editing
        .edit(&VectorEdit::Add {
            features: vec![well],
        })
        .unwrap();
    editing.save(&mut go_on()).unwrap();
    let expected = "id;x;y;h;name\r\n1;6,5;45,5;100;hut\r\nno place;;;;lost\r\n3;6,75;46;120;lake\r\n;7;46,25;5,5;well\r\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);

    // Taken back after it was saved, the spring is new to the file, and goes where it was.
    assert!(editing.undo());
    assert!(editing.undo());
    editing.save(&mut go_on()).unwrap();
    let expected = HEIGHTS.replace("1;6,25;", "1;6,5;");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);

    let line = shape(ShapeKind::Line, &[(6.0, 45.0), (7.0, 46.0)]);
    editing.edit(&new_feature("path", line)).unwrap();
    let refused = editing.save(&mut go_on()).unwrap_err().to_string();
    assert!(refused.ends_with("a row of a table is one point, and feature 4 is one line: save the features as a new file instead"), "{refused}");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn a_table_without_a_column_of_heights_says_that_it_keeps_none() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("points.txt");
    fs::write(&path, "x,y,name\n1,1,a\n").unwrap();
    let layout = TableLayout {
        separator: Separator::Comma,
        decimal: DecimalMark::Point,
        has_header: true,
        east: 0,
        north: 1,
        height: None,
    };
    let mut editing = VectorEditing::new(&read_table(&path, &layout));
    let mut high = shape(ShapeKind::Points, &[(2.0, 2.0)]);
    high.rings[0][0].height = 12.5;
    editing.edit(&new_feature("b", high)).unwrap();
    assert_eq!(
        editing.not_kept().unwrap(),
        ["this table has no column of heights: those given to points are not kept"]
    );
    editing.save(&mut go_on()).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "x,y,name\n1,1,a\n2,2,b\n"
    );

    // The first row, taken out and back, goes before the others again.
    editing
        .edit(&VectorEdit::Remove { features: vec![0] })
        .unwrap();
    editing.save(&mut go_on()).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "x,y,name\n2,2,b\n");
    assert!(editing.undo());
    editing.save(&mut go_on()).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "x,y,name\n1,1,a\n2,2,b\n"
    );
}

#[test]
fn a_new_layer_is_made_empty_in_its_system_and_takes_the_features_added_to_it() {
    let folder = tempfile::tempdir().unwrap();
    let utm = geotiffy_core::Crs::from_epsg(32631).unwrap();
    let at = |x: f64, y: f64| FeatureCorner::at(x, y);
    let line = ShapeCorners {
        kind: ShapeKind::Line,
        rings: vec![vec![at(500_000.0, 4_983_000.0), at(500_100.0, 4_983_050.0)]],
    };
    let point = |x: f64, y: f64| ShapeCorners {
        kind: ShapeKind::Points,
        rings: vec![vec![at(x, y)]],
    };
    for (name, kind, shapes) in [
        ("roads.gpkg", Some(ShapeKind::Line), vec![line.clone()]),
        (
            "any.gpkg",
            None,
            vec![line.clone(), point(500_000.0, 4_983_000.0)],
        ),
        (
            "wells.shp",
            Some(ShapeKind::Points),
            vec![point(500_010.0, 4_983_020.0)],
        ),
        // In degrees, whatever the map has.
        ("any.geojson", None, vec![point(3.0, 45.0)]),
    ] {
        let path = folder.path().join(name);
        Features::create(&path, kind, Some(&utm), false).unwrap();
        let made = read(&path);
        // The table of a Shapefile needs a column.
        let columns: Vec<&str> = (made.info().columns.iter())
            .map(|it| it.name.as_str())
            .collect();
        let expected: &[&str] = match name.ends_with(".shp") {
            true => &["id"],
            false => &[],
        };
        assert!(
            made.is_empty() && columns == expected,
            "{name}: {columns:?}"
        );
        let epsg = made.info().crs.as_ref().and_then(|crs| crs.epsg);
        let expected = match name.ends_with(".geojson") {
            true => 4326,
            false => 32631,
        };
        assert_eq!(epsg, Some(expected), "{name}");
        // A file made for one kind says so, and takes only that kind.
        let declared = match name {
            "any.gpkg" | "any.geojson" => None,
            _ => kind,
        };
        assert_eq!(made.info().declared, declared, "{name}");

        let mut editing = VectorEditing::new(&made);
        let added = NewFeature {
            shapes: shapes.clone(),
            values: Vec::new(),
        };
        editing
            .edit(&VectorEdit::Add {
                features: vec![added],
            })
            .unwrap();
        editing.save(&mut go_on()).unwrap();
        let back = read(&path);
        assert_eq!(back.len(), 1, "{name}");
        assert_eq!(back.shape_corners(0), shapes, "{name}");
    }

    let refused = |name: &str, kind: Option<ShapeKind>| {
        let path = folder.path().join(name);
        Features::create(&path, kind, Some(&utm), false)
            .unwrap_err()
            .to_string()
    };
    assert!(
        refused("any.shp", None).ends_with(
            "a Shapefile holds one kind of shape: choose points, lines or polygons, or a GeoPackage"
        ),
        "{}",
        refused("any.shp", None)
    );
    assert!(!folder.path().join("any.shp").exists());
    let again = refused("roads.gpkg", Some(ShapeKind::Line));
    assert!(again.starts_with("cannot make "), "{again}");
    assert_eq!(read(&folder.path().join("roads.gpkg")).len(), 1);
}
