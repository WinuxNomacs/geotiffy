//! KML, KMZ and GPX: files of XML whose folders, or kinds of features, are layers.

use std::collections::BTreeMap;
use std::fs;
use std::ops::ControlFlow;
use std::path::Path;
use std::time::{Duration, Instant};

use geotiffy_core::{
    Contents, Editing, Entry, Error, Features, FileLook, Holds, Number, PlacedRaster, Raster,
    ShapeKind,
};
use test_files::write_zip;

fn read(path: &Path, layer: Option<&str>) -> Result<Features, Error> {
    Features::open_layer(path, layer, &mut |_| ControlFlow::Continue(()))
}

/// What a file lists: the name, kind, number of features and EPSG code of each layer.
fn listed(path: &Path) -> Vec<(String, &'static str, Option<u64>, Option<i32>)> {
    let layers = Features::layers(path).unwrap();
    let told = layers.into_iter().map(|layer| {
        let epsg = layer.crs.and_then(|crs| crs.epsg);
        (layer.name, layer.shapes, layer.features, epsg)
    });
    told.collect()
}

/// The names of the columns, with what they hold.
fn columns(features: &Features) -> Vec<(&str, Holds)> {
    let columns = features.info().columns.iter();
    columns
        .map(|column| (column.name.as_str(), column.holds))
        .collect()
}

/// What a feature has in the column of this name.
fn entry<'a>(features: &'a Features, feature: usize, name: &str) -> Option<Entry<'a>> {
    let columns = &features.info().columns;
    let column = columns
        .iter()
        .position(|column| column.name == name)
        .unwrap();
    features.entry(feature, column)
}

/// A shape with its rings, each corner with its height.
type Shape = (ShapeKind, Vec<Vec<(f64, f64, f64)>>);

/// The shapes of a feature, each with its rings of corners and their heights.
fn shapes(features: &Features, feature: usize) -> Vec<Shape> {
    let shapes = features.shapes(feature).map(|shape| {
        let rings = shape.rings().map(|(corners, heights)| {
            let height = |index: usize| heights.get(index).copied().unwrap_or(f64::NAN);
            let corners = corners.iter().enumerate();
            corners
                .map(|(index, &(x, y))| (x, y, height(index)))
                .collect()
        });
        (shape.kind, rings.collect())
    });
    shapes.collect()
}

/// The same, with NaN as a number that equals itself.
fn same(one: &[Shape], other: &[Shape]) -> bool {
    type Bits = (ShapeKind, Vec<Vec<[u64; 3]>>);
    let bits = |shapes: &[Shape]| -> Vec<Bits> {
        let shapes = shapes.iter().map(|(kind, rings)| {
            let rings = rings.iter().map(|ring| {
                ring.iter()
                    .map(|&(x, y, z)| [x.to_bits(), y.to_bits(), z.to_bits()])
                    .collect()
            });
            (*kind, rings.collect())
        });
        shapes.collect()
    };
    bits(one) == bits(other)
}

const NONE: f64 = f64::NAN;

/// A site with places outside of any folder, folders in folders, two folders of the same name, a link to the web, and a
/// folder of folders that is no layer.
const SITE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2">
<Document>
  <name>Site</name>
  <Schema name="survey" id="survey"><SimpleField name="code" type="int"/></Schema>
  <Placemark>
    <name>Office</name>
    <description><![CDATA[<b>Open</b> on weekdays & Saturdays]]></description>
    <Point><coordinates>3.5,45.25</coordinates></Point>
  </Placemark>
  <NetworkLink><name>Live</name><Link><href>http://example.com/live.kml</href></Link></NetworkLink>
  <Folder>
    <name>Survey</name>
    <Folder>
      <name>Control points</name>
      <Placemark>
        <name>CP1</name>
        <TimeStamp><when>2026-05-01T10:00:00Z</when></TimeStamp>
        <ExtendedData>
          <Data name="depth"><value>2.5</value></Data>
          <SchemaData schemaUrl="#survey"><SimpleData name="code">7</SimpleData></SchemaData>
        </ExtendedData>
        <Point><altitudeMode>absolute</altitudeMode><coordinates>3.0,45.0,120.5</coordinates></Point>
      </Placemark>
      <Placemark>
        <name>CP2 &amp; &#233;</name>
        <ExtendedData>
          <Data name="depth"><value>3</value></Data>
          <Data name="note"><value>  by the gate </value></Data>
        </ExtendedData>
        <Point><coordinates>3.1, 45.1, 99</coordinates></Point>
      </Placemark>
    </Folder>
  </Folder>
  <Folder>
    <name>Roads</name>
    <Placemark>
      <name>Main</name>
      <LineString><tessellate>1</tessellate><coordinates>
        3,45,1 3.2,45.1,2
        3.4,45.3,3
      </coordinates></LineString>
    </Placemark>
  </Folder>
  <Folder>
    <name>Roads</name>
    <Placemark>
      <name>Yard</name>
      <Polygon>
        <altitudeMode>relativeToGround</altitudeMode>
        <outerBoundaryIs><LinearRing><coordinates>0,0,5 4,0,5 4,4,5 0,4,5</coordinates></LinearRing></outerBoundaryIs>
        <innerBoundaryIs><LinearRing><coordinates>1,1 2,1 2,2 1,1</coordinates></LinearRing></innerBoundaryIs>
      </Polygon>
    </Placemark>
    <Placemark>
      <name>Walk</name>
      <gx:Track><when>2026-05-01T10:00:00Z</when><when>2026-05-01T10:01:00Z</when>
        <gx:coord>3 45 10</gx:coord><gx:coord>3.01 45.01 11</gx:coord></gx:Track>
    </Placemark>
  </Folder>
</Document>
</kml>
"##;

#[test]
fn a_kml_gives_each_folder_with_places_as_a_layer() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.kml");
    fs::write(&path, SITE).unwrap();

    let layer =
        |name: &str, shapes, features| (name.to_owned(), shapes, Some(features), Some(4326));
    assert_eq!(
        listed(&path),
        [
            layer("Site", "points", 1),
            layer("Survey - Control points", "points", 2),
            layer("Roads", "lines", 1),
            layer("Roads (2)", "shapes", 2),
        ]
    );
    let contents = Contents::of(&path).unwrap();
    assert_eq!(contents.layers.len(), 4);
    assert!(contents.rasters.is_empty());
    assert!(Features::can_hold_several(&path));
    assert!(Features::is_named_so(&path));

    let error = read(&path, None).unwrap_err().to_string();
    assert!(
        error.ends_with("it has 4 layers, of which one has to be named: Site, Survey - Control points, Roads, Roads (2)"),
        "{error}"
    );
    let error = read(&path, Some("Survey")).unwrap_err().to_string();
    assert!(
        error.contains("it has no layer Survey: it has Site,"),
        "{error}"
    );

    let site = read(&path, Some("Site")).unwrap();
    let info = site.info();
    assert_eq!(
        (info.format, info.layer.as_deref(), info.links),
        ("KML", Some("Site"), 1)
    );
    assert_eq!(info.crs.as_ref().and_then(|crs| crs.epsg), Some(4326));
    assert_eq!(
        columns(&site),
        [("name", Holds::Text), ("description", Holds::Text)]
    );
    assert_eq!(
        entry(&site, 0, "description"),
        Some(Entry::Text("<b>Open</b> on weekdays & Saturdays"))
    );
    assert!(same(
        &shapes(&site, 0),
        &[(ShapeKind::Points, vec![vec![(3.5, 45.25, NONE)]])]
    ));

    // Values of `ExtendedData` are columns, numbers where all of them are; heights count only when they are absolute.
    let points = read(&path, Some("Survey - Control points")).unwrap();
    assert_eq!(
        columns(&points),
        [
            ("name", Holds::Text),
            ("time", Holds::Text),
            ("depth", Holds::Number),
            ("code", Holds::Whole),
            ("altitudeMode", Holds::Text),
            ("note", Holds::Text),
        ]
    );
    assert_eq!(entry(&points, 1, "name"), Some(Entry::Text("CP2 & \u{e9}")));
    assert_eq!(entry(&points, 0, "depth"), Some(Entry::Number(2.5)));
    assert_eq!(entry(&points, 1, "depth"), Some(Entry::Number(3.0)));
    assert_eq!(entry(&points, 0, "code"), Some(Entry::Whole(7)));
    assert_eq!(entry(&points, 1, "code"), None);
    assert_eq!(entry(&points, 1, "note"), Some(Entry::Text("by the gate")));
    assert_eq!(
        entry(&points, 0, "altitudeMode"),
        Some(Entry::Text("absolute"))
    );
    assert!(same(
        &shapes(&points, 0),
        &[(ShapeKind::Points, vec![vec![(3.0, 45.0, 120.5)]])]
    ));
    // White space after the commas, and a height that is measured from the ground: no height.
    assert!(same(
        &shapes(&points, 1),
        &[(ShapeKind::Points, vec![vec![(3.1, 45.1, NONE)]])]
    ));
    assert_eq!(points.info().heights, Some((120.5, 120.5)));

    let roads = read(&path, Some("Roads")).unwrap();
    let line = vec![(3.0, 45.0, NONE), (3.2, 45.1, NONE), (3.4, 45.3, NONE)];
    assert!(same(&shapes(&roads, 0), &[(ShapeKind::Line, vec![line])]));

    // An outline that does not close is closed; Google's tracks are lines.
    let others = read(&path, Some("Roads (2)")).unwrap();
    assert_eq!(
        entry(&others, 0, "altitudeMode"),
        Some(Entry::Text("relativeToGround"))
    );
    let outline = vec![
        (0.0, 0.0, NONE),
        (4.0, 0.0, NONE),
        (4.0, 4.0, NONE),
        (0.0, 4.0, NONE),
        (0.0, 0.0, NONE),
    ];
    let hole = vec![
        (1.0, 1.0, NONE),
        (2.0, 1.0, NONE),
        (2.0, 2.0, NONE),
        (1.0, 1.0, NONE),
    ];
    assert!(same(
        &shapes(&others, 0),
        &[(ShapeKind::Polygon, vec![outline, hole])]
    ));
    let walk = vec![(3.0, 45.0, NONE), (3.01, 45.01, NONE)];
    assert!(same(&shapes(&others, 1), &[(ShapeKind::Line, vec![walk])]));
    assert_eq!((others.info().polygons, others.info().lines), (1, 1));
    assert_eq!(others.info().heights, None);
}

#[test]
fn heights_above_the_ground_stand_on_it_in_3d_and_count_as_none_elsewhere() {
    use geotiffy_core::{In3d, PlacedFeatures, VectorStyle};
    use std::sync::Arc;

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("lines.kml");
    let line = |mode: &str, height: f64, y: f64| {
        format!(
            "<Placemark><LineString><altitudeMode>{mode}</altitudeMode>\
             <coordinates>3,{y},{height} 3.1,{y},{height}</coordinates></LineString></Placemark>"
        )
    };
    let lines = [
        line("relativeToGround", 10.0, 45.0),
        line("absolute", 50.0, 45.1),
        line("clampToGround", 20.0, 45.2),
        // Over a place without ground, it has no height.
        line("relativeToGround", 10.0, 45.3),
    ];
    let text = format!(
        r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document>{}</Document></kml>"#,
        lines.concat()
    );
    fs::write(&path, text).unwrap();
    let features = read(&path, None).unwrap();
    assert_eq!(features.info().heights, Some((50.0, 50.0)));
    assert!(same(
        &shapes(&features, 0),
        &[(
            ShapeKind::Line,
            vec![vec![(3.0, 45.0, NONE), (3.1, 45.0, NONE)]]
        )]
    ));

    let placed = PlacedFeatures::new(Arc::new(features), None, None).unwrap();
    let style = VectorStyle::nth(0);
    let mut asked = Vec::new();
    let mut ground = |places: &[(f64, f64)]| {
        asked.extend_from_slice(places);
        let under = |&(_, y): &(f64, f64)| (y < 45.25).then_some(100.0 + y);
        Ok(places.iter().map(under).collect())
    };
    let shapes = placed
        .shapes_3d(&style, (78_000.0, 111_000.0), &mut ground)
        .unwrap();
    assert_eq!(shapes.lifted, [true, true, false, false]);
    let height = |piece: usize| (shapes.pieces[piece].from[2], shapes.pieces[piece].to[2]);
    assert_eq!(shapes.pieces.len(), 2);
    assert_eq!(height(0), (155.0, 155.0));
    assert_eq!(height(1), (50.0, 50.0));
    // Only where the heights are above it, at once.
    assert_eq!(asked, [(3.0, 45.0), (3.1, 45.0), (3.0, 45.3), (3.1, 45.3)]);

    // On the ground, nothing stands on it, and it is not asked for.
    asked.clear();
    let flat = VectorStyle {
        in_3d: In3d::OnGround,
        ..style
    };
    let mut ground = |places: &[(f64, f64)]| {
        asked.extend_from_slice(places);
        Ok(vec![Some(0.0); places.len()])
    };
    let shapes = placed
        .shapes_3d(&flat, (78_000.0, 111_000.0), &mut ground)
        .unwrap();
    assert!(shapes.pieces.is_empty() && asked.is_empty());
}

#[test]
fn a_kml_without_folders_is_one_layer_named_after_its_document_or_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("walk.kml");
    let places = r#"<kml><Placemark><LineString><coordinates>1,2 3,4</coordinates></LineString></Placemark></kml>"#;
    fs::write(&path, places).unwrap();
    assert_eq!(
        listed(&path),
        [("walk".to_owned(), "lines", Some(1), Some(4326))]
    );
    let features = read(&path, None).unwrap();
    assert_eq!(
        (features.len(), features.info().layer.as_deref()),
        (1, Some("walk"))
    );
    assert_eq!(
        Features::only_layer(&path).unwrap().as_deref(),
        Some("walk")
    );

    // Folders without names, and one that holds no places, which is no layer.
    let unnamed = r#"<kml><Document><Folder><Folder/><Placemark/></Folder><Folder><Placemark/></Folder></Document></kml>"#;
    fs::write(&path, unnamed).unwrap();
    let names: Vec<String> = listed(&path).into_iter().map(|layer| layer.0).collect();
    assert_eq!(names, ["unnamed folder", "unnamed folder (2)"]);

    fs::write(&path, "<kml><Document><name>Empty</name></Document></kml>").unwrap();
    let error = read(&path, None).unwrap_err().to_string();
    assert!(
        error.ends_with("it holds no points, lines or polygons"),
        "{error}"
    );
}

#[test]
fn places_whose_shapes_cannot_be_read_are_counted_as_without_a_place() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("broken.kml");
    let places = r#"<kml><Document>
        <Placemark><name>no shape</name></Placemark>
        <Placemark><name>words</name><Point><coordinates>east,north</coordinates></Point></Placemark>
        <Placemark><name>one number</name><LineString><coordinates>1 2,3</coordinates></LineString></Placemark>
        <Placemark><name>holes only</name><Polygon><innerBoundaryIs><LinearRing>
            <coordinates>0,0 1,0 1,1 0,0</coordinates></LinearRing></innerBoundaryIs></Polygon></Placemark>
        <Placemark><name>endless</name><Point><coordinates>1e400,0</coordinates></Point></Placemark>
        <Placemark><name>too far</name><Polygon>
            <outerBoundaryIs><LinearRing><coordinates>1e16,0 1e16,1 0,1</coordinates></LinearRing></outerBoundaryIs>
            <innerBoundaryIs><LinearRing><coordinates>0,0 1,0 1,1 0,0</coordinates></LinearRing></innerBoundaryIs>
        </Polygon></Placemark>
        <Placemark><name>fine</name><MultiGeometry>
            <Point><coordinates>1,1</coordinates></Point>
            <LineString><coordinates>1,1 2,2</coordinates></LineString>
        </MultiGeometry></Placemark>
    </Document></kml>"#;
    fs::write(&path, places).unwrap();
    let features = read(&path, None).unwrap();
    let info = features.info();
    assert_eq!((info.features, info.without_place), (7, 6));
    assert_eq!((info.points, info.lines, info.polygons), (1, 1, 0));
    assert_eq!(features.shapes(6).count(), 2);
}

const TRAIL: &str = r#"<?xml version="1.0"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1"
     xmlns:gpxtpx="http://www.garmin.com/xmlschemas/TrackPointExtension/v1">
  <metadata><name>Trail</name><link href="http://example.com"><text>Home</text></link></metadata>
  <wpt lat="45.5" lon="3.5"><ele>812.5</ele><time>2026-05-01T09:00:00Z</time><name>Spring</name><sym>Water</sym></wpt>
  <wpt lat="north" lon="3.6"><name>Lost</name></wpt>
  <rte><name>Plan</name><number>1</number>
    <rtept lat="45" lon="3"><ele>800</ele><name>Start</name></rtept>
    <rtept lat="45.1" lon="3.1"/>
  </rte>
  <trk><name>Morning</name><link href="http://example.com/a"><text>Photos</text></link>
    <trkseg>
      <trkpt lat="45" lon="3"><ele>800</ele><time>2026-05-01T10:00:00Z</time>
        <extensions><gpxtpx:TrackPointExtension><gpxtpx:hr>120</gpxtpx:hr></gpxtpx:TrackPointExtension></extensions></trkpt>
      <trkpt lat="45.01" lon="3.01"><ele>801</ele><time>2026-05-01T10:01:00Z</time></trkpt>
    </trkseg>
    <trkseg>
      <trkpt lat="45.02" lon="3.02"><ele>805</ele></trkpt>
    </trkseg>
  </trk>
</gpx>
"#;

#[test]
fn the_look_of_a_place_comes_from_the_styles_of_its_own_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("styled.kml");
    let place = |name: &str, x: u32, inside: &str| {
        format!(
            "<Placemark><name>{name}</name>{inside}<Point><coordinates>{x},0</coordinates></Point></Placemark>"
        )
    };
    let text = [
        "<kml><Document>".to_owned(),
        r#"<Style id="red"><LineStyle><color>ff0000ff</color><width>4</width></LineStyle>
            <PolyStyle><color>7f00ff00</color><outline>0</outline></PolyStyle></Style>"#
            .to_owned(),
        r##"<StyleMap id="map"><Pair><key>highlight</key><styleUrl>#nothing</styleUrl></Pair>
            <Pair><key>normal</key><styleUrl>#red</styleUrl></Pair></StyleMap>
            <StyleMap id="loop"><Pair><key>normal</key><styleUrl>#round</styleUrl></Pair></StyleMap>
            <StyleMap id="round"><Pair><key>normal</key><styleUrl>#loop</styleUrl></Pair></StyleMap>"##
            .to_owned(),
        place("shared", 0, "<styleUrl>#red</styleUrl>"),
        place("mapped", 1, "<styleUrl> #map </styleUrl>"),
        place(
            "own",
            2,
            r##"<styleUrl>#red</styleUrl><Style><LineStyle><width>9</width></LineStyle>
                <IconStyle><color>FFFF0000</color></IconStyle></Style>"##,
        ),
        place("later", 3, "<styleUrl>#later</styleUrl>"),
        place("elsewhere", 4, "<styleUrl>other.kml#red</styleUrl>"),
        place("looping", 5, "<styleUrl>#loop</styleUrl>"),
        place("plain", 6, ""),
        r#"<Style id="later"><PolyStyle><fill>0</fill></PolyStyle><LineStyle><color>not a colour</color></LineStyle></Style>"#
            .to_owned(),
        "</Document></kml>".to_owned(),
    ]
    .concat();
    fs::write(&path, text).unwrap();
    let features = read(&path, None).unwrap();
    assert_eq!(features.info().styled, 4);
    let red = FileLook {
        line: Some([255, 0, 0, 255]),
        width: Some(4.0),
        fill: Some([0, 255, 0, 127]),
        is_outlined: false,
        ..FileLook::default()
    };
    assert_eq!(features.look(0), Some(&red));
    assert_eq!(features.look(1), Some(&red));
    let own = FileLook {
        width: Some(9.0),
        icon: Some([0, 0, 255, 255]),
        ..red
    };
    assert_eq!(features.look(2), Some(&own));
    let later = FileLook {
        is_filled: false,
        ..FileLook::default()
    };
    assert_eq!(features.look(3), Some(&later));
    // Nothing is fetched from another file, and maps that name each other end.
    assert_eq!(
        (features.look(4), features.look(5), features.look(6)),
        (None, None, None)
    );
}

#[test]
fn a_gpx_gives_its_waypoints_routes_tracks_and_the_points_of_its_tracks() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("trail.gpx");
    fs::write(&path, TRAIL).unwrap();
    let layer =
        |name: &str, shapes, features| (name.to_owned(), shapes, Some(features), Some(4326));
    assert_eq!(
        listed(&path),
        [
            layer("waypoints", "points", 2),
            layer("routes", "lines", 1),
            layer("tracks", "lines", 1),
            layer("track_points", "points", 3),
        ]
    );

    let waypoints = read(&path, Some("waypoints")).unwrap();
    assert_eq!(waypoints.info().format, "GPX");
    assert_eq!(
        columns(&waypoints),
        [
            ("time", Holds::Text),
            ("name", Holds::Text),
            ("sym", Holds::Text)
        ]
    );
    assert!(same(
        &shapes(&waypoints, 0),
        &[(ShapeKind::Points, vec![vec![(3.5, 45.5, 812.5)]])]
    ));
    assert_eq!(waypoints.info().without_place, 1);

    let routes = read(&path, Some("routes")).unwrap();
    assert_eq!(
        columns(&routes),
        [("name", Holds::Text), ("number", Holds::Whole)]
    );
    let route = vec![(3.0, 45.0, 800.0), (3.1, 45.1, NONE)];
    assert!(same(&shapes(&routes, 0), &[(ShapeKind::Line, vec![route])]));

    // Each segment is a line; what a link says is nobody's value.
    let tracks = read(&path, Some("tracks")).unwrap();
    assert_eq!(columns(&tracks), [("name", Holds::Text)]);
    let first = vec![(3.0, 45.0, 800.0), (3.01, 45.01, 801.0)];
    let second = vec![(3.02, 45.02, 805.0)];
    assert!(same(
        &shapes(&tracks, 0),
        &[
            (ShapeKind::Line, vec![first]),
            (ShapeKind::Line, vec![second])
        ]
    ));

    let points = read(&path, Some("track_points")).unwrap();
    assert_eq!(
        columns(&points),
        [
            ("track", Holds::Whole),
            ("segment", Holds::Whole),
            ("time", Holds::Text),
            ("hr", Holds::Whole)
        ]
    );
    assert_eq!(entry(&points, 2, "segment"), Some(Entry::Whole(2)));
    assert_eq!(entry(&points, 0, "hr"), Some(Entry::Whole(120)));
    assert_eq!(points.info().heights, Some((800.0, 805.0)));

    // A file with only a track lists no empty layers.
    let only = r#"<gpx><trk><trkseg><trkpt lat="1" lon="2"/></trkseg></trk></gpx>"#;
    fs::write(&path, only).unwrap();
    let names: Vec<String> = listed(&path).into_iter().map(|layer| layer.0).collect();
    assert_eq!(names, ["tracks", "track_points"]);
}

#[test]
fn a_kmz_is_read_from_the_kml_at_its_top_without_unpacking_it() {
    let folder = tempfile::tempdir().unwrap();
    // A folder whose name GDAL would take for a zip, and braces that pair.
    let inner = folder.path().join("old.zip").join("{a}");
    fs::create_dir_all(&inner).unwrap();
    let path = inner.join("site.kmz");
    let other = r#"<kml><Document><name>Other</name><Placemark><Point><coordinates>1,1</coordinates></Point></Placemark></Document></kml>"#;
    write_zip(
        &path,
        &[
            ("files/inner.kml", other.as_bytes()),
            ("a.kml", other.as_bytes()),
            ("doc.kml", SITE.as_bytes()),
        ],
    );
    let before = folder_as_it_is(&inner);
    assert_eq!(listed(&path).len(), 4);
    let site = read(&path, Some("Survey - Control points")).unwrap();
    assert_eq!((site.len(), site.info().format), (2, "KMZ"));
    assert_eq!(site.info().file_size, fs::metadata(&path).unwrap().len());
    assert_eq!(
        folder_as_it_is(&inner),
        before,
        "nothing is unpacked or written beside it"
    );

    // Without a doc.kml, the first KML at the top.
    write_zip(
        &path,
        &[
            ("files/inner.kml", SITE.as_bytes()),
            ("a.kml", other.as_bytes()),
        ],
    );
    assert_eq!(listed(&path)[0].0, "Other");

    write_zip(&path, &[("files/inner.kml", SITE.as_bytes())]);
    let error = read(&path, None).unwrap_err().to_string();
    assert!(
        error.ends_with("it holds no KML at its top, as a KMZ does"),
        "{error}"
    );

    fs::write(&path, SITE).unwrap();
    let error = read(&path, None).unwrap_err().to_string();
    assert!(
        error.ends_with("it is not a zip that holds a KML, as a KMZ is"),
        "{error}"
    );

    let odd = folder.path().join("a}b");
    fs::create_dir_all(&odd).unwrap();
    write_zip(&odd.join("site.kmz"), &[("doc.kml", SITE.as_bytes())]);
    let error = read(&odd.join("site.kmz"), None).unwrap_err().to_string();
    assert!(error.contains("braces that do not pair"), "{error}");
}

#[test]
fn hostile_or_broken_xml_is_a_message() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("bad.kml");
    let refused = |text: &[u8]| {
        fs::write(&path, text).unwrap();
        let error = read(&path, None).unwrap_err().to_string();
        assert!(
            error.starts_with(&format!("cannot open {}: ", path.display())),
            "{error}"
        );
        Features::layers(&path).unwrap_err();
        error
    };
    let laughs = r#"<?xml version="1.0"?>
<!DOCTYPE kml [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;">]>
<kml><Placemark><name>&c;</name></Placemark></kml>"#;
    assert!(
        refused(laughs.as_bytes())
            .ends_with("it declares entities of its own in its DOCTYPE, which are not read")
    );
    let secret = r#"<!DOCTYPE kml [<!ENTITY secret SYSTEM "file:///etc/passwd">]><kml><Placemark><name>&secret;</name></Placemark></kml>"#;
    assert!(refused(secret.as_bytes()).contains("declares entities"));
    let undeclared = "<kml><Placemark><name>&secret;</name></Placemark></kml>";
    assert!(
        refused(undeclared.as_bytes())
            .ends_with("it uses the entity &secret;, which is not one of those of XML")
    );

    let deep = format!(
        "<kml>{}{}</kml>",
        "<Folder>".repeat(100_000),
        "</Folder>".repeat(100_000)
    );
    assert!(refused(deep.as_bytes()).ends_with("its elements are nested more than 100 deep"));
    assert!(refused(b"<kml><Placemark></Folder></kml>").contains("it is not well-formed XML"));
    assert!(
        refused(b"<kml><Placemark><name>cut")
            .ends_with("it ends inside an element: it is cut short")
    );
    assert!(refused(b"<html><body/></html>").ends_with("it is not KML: it begins with <html>"));
    assert!(refused(b"").ends_with("it is not KML: it holds no elements"));
    assert!(refused(b"<?xml version=\"1.0\" encoding=\"Shift_JIS\"?><kml/>").ends_with(
        "it is written in shift_jis, which is not read: UTF-8, UTF-16, ISO-8859-1 and Windows-1252 are"
    ));
    assert!(
        refused(b"<kml><Placemark><name>caf\xe9</name></Placemark></kml>")
            .contains("it is not UTF-8 text")
    );

    // Other encodings that are read.
    let places = |name: &str| {
        format!(
            "<kml><Placemark><name>{name}</name><Point><coordinates>1,2</coordinates></Point></Placemark></kml>"
        )
    };
    let mut latin = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>".to_vec();
    latin.extend(places("caf\u{e9}").chars().map(|letter| letter as u8));
    fs::write(&path, latin).unwrap();
    assert_eq!(
        entry(&read(&path, None).unwrap(), 0, "name"),
        Some(Entry::Text("caf\u{e9}"))
    );
    let mut wide = vec![0xFF, 0xFE];
    wide.extend(places("\u{65e5}").encode_utf16().flat_map(u16::to_le_bytes));
    fs::write(&path, wide).unwrap();
    assert_eq!(
        entry(&read(&path, None).unwrap(), 0, "name"),
        Some(Entry::Text("\u{65e5}"))
    );
}

#[test]
fn a_kml_is_never_changed_and_nothing_is_written_beside_it() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.kml");
    fs::write(&path, SITE).unwrap();
    let before = folder_as_it_is(folder.path());
    for name in ["Site", "Roads"] {
        read(&path, Some(name)).unwrap();
    }
    Contents::of(&path).unwrap();
    assert_eq!(folder_as_it_is(folder.path()), before);
}

/// A picture of 4 by 2 pixels, red at its top left and grey elsewhere.
fn photo() -> Vec<u8> {
    test_files::png(4, 2, |x, y| match (x, y) {
        (0, 0) => [255, 0, 0],
        _ => [100, 100, 100],
    })
}

/// A box of 2 degrees from west to east and 1 from south to north.
const BOX: &str = "<LatLonBox><north>46</north><south>45</south><east>5</east><west>3</west>";

/// The colour of the pixel at a place of a picture, if any.
fn colour_at(path: &Path, picture: &str, place: (f64, f64)) -> Option<Vec<i128>> {
    let raster = Raster::open_layer(path, Some(picture)).unwrap();
    let placed = PlacedRaster::new(raster, None).unwrap();
    let pixel = placed.identify(place).unwrap()?;
    let values = pixel.bands.iter().map(|band| match band.value {
        Number::Integer(value) => value,
        _ => panic!("{:?}", band.value),
    });
    Some(values.collect())
}

const RED: [i128; 3] = [255, 0, 0];
const GREY: [i128; 3] = [100; 3];

#[test]
fn the_pictures_of_a_kmz_are_rasters_that_lie_where_their_boxes_say() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.kmz");
    let kml = format!(
        r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document>
<Folder><name>Wells</name><Placemark><Point><coordinates>4,45.5</coordinates></Point></Placemark></Folder>
<GroundOverlay><name>Photo</name><Icon><href>files/photo.png</href></Icon>{BOX}</LatLonBox></GroundOverlay>
<GroundOverlay><Icon><href>files\photo.png</href></Icon>{BOX}<rotation>90</rotation></LatLonBox></GroundOverlay>
<GroundOverlay><name>Wells</name><Icon><href>./files/photo.png</href></Icon>{BOX}</LatLonBox></GroundOverlay>
</Document></kml>"#
    );
    write_zip(
        &path,
        &[("doc.kml", kml.as_bytes()), ("files/photo.png", &photo())],
    );
    let contents = Contents::of(&path).unwrap();
    let layers: Vec<&str> = contents.layers.iter().map(|it| it.name.as_str()).collect();
    assert_eq!((contents.format, layers), ("KMZ", vec!["Wells"]));
    let rasters = contents.rasters.iter();
    let rasters: Vec<_> = rasters
        .map(|it| {
            (
                it.name.as_str(),
                it.size,
                it.bands,
                it.crs.as_ref().and_then(|crs| crs.epsg),
            )
        })
        .collect();
    // Unnamed, it takes the name of its picture; one named as a layer is told apart.
    assert_eq!(
        rasters,
        [
            ("Photo", Some((4, 2)), 3, Some(4326)),
            ("photo", Some((4, 2)), 3, Some(4326)),
            ("Wells (2)", Some((4, 2)), 3, Some(4326)),
        ]
    );
    let names: Vec<String> = Raster::layers(&path)
        .unwrap()
        .into_iter()
        .map(|it| it.name)
        .collect();
    assert_eq!(names, ["Photo", "photo", "Wells (2)"]);
    assert!(Contents::names_raster(&path, Some("Photo")).unwrap());
    assert!(!Contents::names_raster(&path, Some("Wells")).unwrap());
    let message = Contents::names_raster(&path, None).unwrap_err().to_string();
    assert!(
        message.contains("Wells, Photo (a raster), photo (a raster)"),
        "{message}"
    );

    let raster = Raster::open_layer(&path, Some("Photo")).unwrap();
    let info = raster.info();
    assert_eq!(
        (
            info.format,
            info.layer.as_deref(),
            info.width,
            info.height,
            info.bands.len()
        ),
        ("KMZ", Some("Photo"), 4, 2, 3)
    );
    let placement = info.placement.unwrap();
    assert_eq!(
        (
            placement.west,
            placement.south,
            placement.east,
            placement.north
        ),
        (3.0, 45.0, 5.0, 46.0)
    );
    assert_eq!(colour_at(&path, "Photo", (3.1, 45.9)), Some(RED.to_vec()));
    assert_eq!(colour_at(&path, "Photo", (4.9, 45.1)), Some(GREY.to_vec()));

    // Turned a quarter against the clock about its middle: its top left corner is now at the bottom left.
    let turned = Raster::open_layer(&path, Some("photo")).unwrap();
    let placement = turned.info().placement.unwrap();
    let sides = [
        placement.west,
        placement.south,
        placement.east,
        placement.north,
    ];
    let expected = [3.5, 44.5, 4.5, 46.5];
    assert!(
        sides
            .iter()
            .zip(expected)
            .all(|(side, it)| (side - it).abs() < 1e-9),
        "{sides:?}"
    );
    assert_eq!(colour_at(&path, "photo", (3.75, 44.75)), Some(RED.to_vec()));
    assert_eq!(
        colour_at(&path, "photo", (4.25, 46.25)),
        Some(GREY.to_vec())
    );

    let message = Raster::open_layer(&path, Some("Roads"))
        .err()
        .unwrap()
        .to_string();
    assert!(
        message.ends_with("it has no picture Roads: it has Photo, photo, Wells (2)"),
        "{message}"
    );
    // It is only read.
    let message = Editing::new(&raster).err().unwrap().to_string();
    assert!(
        message.contains("a raster of a KMZ is only read"),
        "{message}"
    );
    let built = raster.build_overviews(true, &mut |_| ControlFlow::Continue(()));
    let message = built.err().unwrap().to_string();
    assert!(
        message.contains("a picture of a KML or KMZ is only read"),
        "{message}"
    );
}

#[test]
fn thousands_of_folders_of_one_name_open_without_waiting() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("many.kml");
    let one = "<Folder><name>Site</name><Placemark><Point><coordinates>4,45</coordinates></Point></Placemark></Folder>";
    let kml = format!(
        r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document>{}</Document></kml>"#,
        one.repeat(9000)
    );
    fs::write(&path, kml).unwrap();
    let started = Instant::now();
    let contents = Contents::of(&path).unwrap();
    assert!(started.elapsed() < Duration::from_secs(4));
    let names = [0, 1, 8999].map(|index| contents.layers[index].name.as_str());
    assert_eq!(names, ["Site", "Site (2)", "Site (9000)"]);
}

#[test]
fn a_picture_is_read_only_from_inside_its_file_and_never_fetched() {
    let top = tempfile::tempdir().unwrap();
    fs::write(top.path().join("outside.png"), photo()).unwrap();
    let folder = top.path().join("site");
    fs::create_dir_all(folder.join("files")).unwrap();
    fs::write(folder.join("files").join("photo.png"), photo()).unwrap();
    fs::write(folder.join("files").join("notes.txt"), "not a picture").unwrap();
    // A name can have codes in place of signs, or be as the file is called.
    for name in ["my photo.png", "100%25.png", "50%.png"] {
        fs::write(folder.join("files").join(name), photo()).unwrap();
    }
    let outside = top.path().join("outside.png");
    let overlay = |name: &str, href: &str, place: &str| {
        format!(
            "<GroundOverlay><name>{name}</name><Icon><href>{href}</href></Icon>{place}</GroundOverlay>"
        )
    };
    let boxed = format!("{BOX}</LatLonBox>");
    let quad = "<gx:LatLonQuad><coordinates>3,45 5,45 5,46 3,46</coordinates></gx:LatLonQuad>";
    let overlays = [
        overlay("Near", "files/photo.png", &boxed),
        overlay("Up", "../outside.png", &boxed),
        overlay("Deep", "files/../../outside.png", &boxed),
        overlay("Rooted", &outside.display().to_string(), &boxed),
        overlay("Web", "https://example.com/photo.png", &boxed),
        overlay("Quad", "files/photo.png", quad),
        overlay("Boxless", "files/photo.png", ""),
        overlay(
            "Upside down",
            "files/photo.png",
            "<LatLonBox><north>45</north><south>46</south><east>5</east><west>3</west></LatLonBox>",
        ),
        overlay("Text", "files/notes.txt", &boxed),
        overlay("Gone", "files/gone.png", &boxed),
        overlay("Nothing", "", &boxed),
        overlay("Encoded", "files/my%20photo.png", &boxed),
        overlay("Percent", "files/100%25.png", &boxed),
        overlay("Up encoded", "%2E%2E/outside.png", &boxed),
        overlay("No code", "files/50%.png", &boxed),
        overlay(
            "Across",
            "files/photo.png",
            "<LatLonBox><north>1</north><south>0</south><east>-179</east><west>179</west></LatLonBox>",
        ),
    ];
    let kml = format!(
        r#"<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2"><Document>{}</Document></kml>"#,
        overlays.concat()
    );
    let path = folder.join("site.kml");
    fs::write(&path, &kml).unwrap();
    let before = folder_as_it_is(&folder);

    let contents = Contents::of(&path).unwrap();
    assert!(contents.layers.is_empty());
    let sizes: Vec<(&str, Option<(usize, usize)>)> = contents
        .rasters
        .iter()
        .map(|it| (it.name.as_str(), it.size))
        .collect();
    let opened = sizes.iter().filter(|(_, size)| size.is_some());
    let opened: Vec<&str> = opened.map(|(name, _)| *name).collect();
    assert_eq!(
        (opened, sizes.len(), sizes[0].1),
        (
            vec!["Near", "Encoded", "Percent", "No code", "Across"],
            16,
            Some((4, 2))
        )
    );
    assert_eq!(colour_at(&path, "Near", (3.1, 45.9)), Some(RED.to_vec()));
    // Across 180 degrees, its east side is less than its west side.
    let across = Raster::open_layer(&path, Some("Across")).unwrap();
    let placement = across.info().placement.unwrap();
    assert_eq!((placement.west, placement.east), (179.0, 181.0));

    let refused = |name: &str| {
        Raster::open_layer(&path, Some(name))
            .err()
            .unwrap()
            .to_string()
    };
    for name in ["Up", "Deep", "Rooted"] {
        let message = refused(name);
        assert!(
            message.contains("is outside the folder of the file, and only one inside is read"),
            "{message}"
        );
    }
    let message = refused("Web");
    assert!(
        message.ends_with(
            "its picture Web: it is at an address, https://example.com/photo.png, and nothing is fetched"
        ),
        "{message}"
    );
    assert!(refused("Quad").contains("(gx:LatLonQuad), which is not read: only a LatLonBox is"));
    assert!(refused("Boxless").contains("its LatLonBox needs a north, south, east and west"));
    assert!(refused("Upside down").contains("its LatLonBox is no place on the earth"));
    assert!(refused("Text").contains("not a PNG, JPEG or TIFF picture"));
    let message = refused("Gone");
    assert!(
        message.starts_with(&format!(
            "cannot open {}: its picture Gone: files/gone.png: ",
            path.display()
        )),
        "{message}"
    );
    assert!(refused("Nothing").ends_with("it names no picture"));
    assert_eq!(folder_as_it_is(&folder), before);

    // A link in the folder that leads out of it. Windows lets only some users make one.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, folder.join("files").join("link.png")).unwrap();
        let kml = format!(
            "<kml><Document>{}</Document></kml>",
            overlay("Linked", "files/link.png", &boxed)
        );
        let linked = folder.join("linked.kml");
        fs::write(&linked, kml).unwrap();
        let message = Raster::open_layer(&linked, None).err().unwrap().to_string();
        assert!(
            message.contains("files/link.png is outside the folder of the file"),
            "{message}"
        );
    }

    // In a KMZ, nothing outside it either.
    let zipped = folder.join("site.kmz");
    let kml = format!(
        "<kml><Document>{}</Document></kml>",
        overlay("Up", "../outside.png", &boxed)
    );
    write_zip(&zipped, &[("doc.kml", kml.as_bytes())]);
    let message = Raster::open_layer(&zipped, None).err().unwrap().to_string();
    assert!(
        message.contains("is outside the KMZ, and only one inside is read"),
        "{message}"
    );
}

/// The names of the files of a folder, with what each holds.
fn folder_as_it_is(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let files = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let files = files.filter(|file| file.is_file());
    files
        .map(|file| {
            (
                file.file_name().unwrap().to_string_lossy().into_owned(),
                fs::read(&file).unwrap(),
            )
        })
        .collect()
}
