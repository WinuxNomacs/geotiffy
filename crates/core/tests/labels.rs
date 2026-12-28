//! Labels of vector layers in the pictures of maps and projects.

use std::fs;
use std::sync::Arc;

use geotiffy_core::{
    Area, Drawn, Features, Label, LayerContent, PlacedFeatures, Project, ProjectLayer, Quantity,
    VectorStyle, draw_map,
};

/// Points with a name, a number and a height each, without a coordinate system.
fn wells(folder: &std::path::Path, places: &[(f64, f64)]) -> std::path::PathBuf {
    let feature = |(index, (x, y)): (usize, &(f64, f64))| {
        format!(
            r#"{{"type": "Feature", "properties": {{"name": "Well {index}", "depth": {}}}, "geometry":
            {{"type": "Point", "coordinates": [{x}, {y}, {}]}}}}"#,
            index as f64 + 0.5,
            100 + index
        )
    };
    let features: Vec<String> = places.iter().enumerate().map(feature).collect();
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        features.join(",")
    );
    let file = folder.join("wells.geojson");
    fs::write(&file, text).unwrap();
    file
}

fn labelled(by: Quantity) -> VectorStyle {
    VectorStyle {
        label: Some(Label {
            size: 20.0,
            ..Label::new(by)
        }),
        ..VectorStyle::nth(0)
    }
}

fn go_on(_: f64) -> std::ops::ControlFlow<()> {
    std::ops::ControlFlow::Continue(())
}

#[test]
fn a_map_picture_has_the_labels_of_a_layer_whole_where_its_strips_meet() {
    let folder = tempfile::tempdir().unwrap();
    // A picture of 2100 pixels each way is drawn in two strips, which meet at row 1997: one well lies there.
    let file = wells(folder.path(), &[(300.0, 103.0), (1000.0, 1500.0)]);
    let features = Arc::new(Features::open(&file, &mut go_on).unwrap());
    let placed = PlacedFeatures::new(features.clone(), None, None).unwrap();
    let area = Area {
        west: 0.0,
        south: 0.0,
        east: 2100.0,
        north: 2100.0,
    };
    let style = labelled(Quantity::Column("name".into()));
    let layer = |opacity: f32| Drawn::Vector {
        features: &placed,
        style: &style,
        opacity,
        left_out: &[],
    };
    let map = draw_map(&[layer(1.0)], area, 2100, 2100).unwrap().picture;

    // The same as the layer drawn at once with its labels over it.
    let labels = placed.labels(&style, area, 2100, 2100).unwrap();
    let texts: Vec<&str> = (labels.placed.iter().map(|label| label.text.as_str())).collect();
    assert_eq!(texts, ["Well 0", "Well 1"]);
    let mut whole = placed.draw(&style, area, 2100, 2100).unwrap();
    let without = whole.rgba.clone();
    labels.print(&mut whole.rgba, 0, 2100);
    // But for the last digit of a pixel here and there: far down a picture, a letter is placed less exactly than at
    // the top of a strip.
    let furthest = (map.rgba.iter().zip(&whole.rgba)).map(|(one, other)| one.abs_diff(*other));
    assert!(furthest.max() <= Some(1));
    // The letters of the first lie on both sides of the row where the strips meet.
    let lettered = |row: usize| {
        let pixels = (0..2100).map(move |x| (row * 2100 + x) * 4);
        pixels
            .filter(|&at| whole.rgba[at..at + 4] != without[at..at + 4])
            .count()
    };
    assert!(lettered(1993) > 10 && lettered(2001) > 10);
    assert_eq!(lettered(1970), 0);

    // Of a layer that is shown in part, as when two are compared, the labels are shown in that part.
    let north = Area {
        south: 1000.0,
        ..area
    };
    let all = layer(1.0);
    let part = Drawn::Part {
        of: &all,
        within: north,
    };
    let half = draw_map(&[part], area, 2100, 2100).unwrap().picture;
    let rows = 1100 * 2100 * 4;
    assert!(half.rgba[..rows] == map.rgba[..rows]);
    assert!(half.rgba[..rows] != without[..rows]);
    assert!(half.rgba[rows..].iter().all(|&channel| channel == 0));

    // Labels are as see-through as their layer.
    let faint = draw_map(&[layer(0.5)], area, 2100, 2100).unwrap().picture;
    let strongest = |picture: &geotiffy_core::Picture| {
        picture.rgba.chunks(4).map(|pixel| pixel[3]).max().unwrap()
    };
    assert_eq!((strongest(&map), strongest(&faint)), (255, 128));

    // By the heights of the file, and by a number of it.
    let by_height = labelled(Quantity::Height);
    let labels = placed.labels(&by_height, area, 2100, 2100).unwrap();
    assert_eq!(labels.placed[1].text, "101");
    assert_eq!(labels.placed[1].height, Some(101.0));
    let label = by_height.label.as_ref().unwrap();
    assert!(label.is_in(&features));
    let by_depth = labelled(Quantity::Column("depth".into()));
    assert_eq!(
        by_depth.label.as_ref().unwrap().text(&features, 1),
        Some("1.5".into())
    );
    // What the file lacks gives no labels, and says so when asked.
    let by_nothing = labelled(Quantity::Column("owner".into()));
    assert!(!by_nothing.label.as_ref().unwrap().is_in(&features));
    let plain = Drawn::Vector {
        features: &placed,
        style: &by_nothing,
        opacity: 1.0,
        left_out: &[],
    };
    assert!(draw_map(&[plain], area, 2100, 2100).unwrap().picture.rgba == without);
}

#[test]
fn a_project_keeps_the_labels_of_its_layers_and_draws_them() {
    let folder = tempfile::tempdir().unwrap();
    let file = wells(folder.path(), &[(10.0, 10.0), (90.0, 90.0)]);
    let project = |style: VectorStyle| Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: None,
        view: None,
        layers: vec![ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            content: LayerContent::Vector {
                file: file.clone(),
                style,
                assumed: None,
                table: None,
                layer: None,
            },
            name: "Wells".into(),
            is_visible: true,
            opacity: 1.0,
        }],
    };
    let style = VectorStyle {
        label: Some(Label {
            by: Quantity::Column("name".into()),
            size: 24.0,
            colour: [0, 0, 255],
        }),
        ..VectorStyle::nth(0)
    };
    let labelled = project(style);
    let saved = folder.path().join("wells.geotiffy");
    labelled.save(&saved, false).unwrap();
    assert_eq!(Project::load(&saved).unwrap(), labelled);
    let text = fs::read_to_string(&saved).unwrap();
    let document: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(document["geotiffy_project"], 3);
    assert_eq!(
        document["layers"][0]["vector"]["label"],
        serde_json::json!({"column": "name", "size": 24.0, "colour": "#0000ff"})
    );

    let draw = |project: &Project| {
        let web = geotiffy_core::Web::new(None);
        project
            .draw(400, &web, &[], &mut go_on)
            .unwrap()
            .drawing
            .picture
    };
    let (with, without) = (draw(&labelled), draw(&project(VectorStyle::nth(0))));
    assert_eq!((with.width, with.height), (without.width, without.height));
    let blue = |picture: &geotiffy_core::Picture| {
        let pixels = picture.rgba.chunks(4);
        pixels
            .filter(|pixel| pixel[2] > 200 && pixel[0] < 60 && pixel[3] == 255)
            .count()
    };
    assert!(blue(&with) > 100 && blue(&without) == 0, "{}", blue(&with));

    // A label that cannot be drawn is refused, as other sizes that make no sense are.
    let wrong = text.replace("24.0", "2400.0");
    assert_ne!(wrong, text);
    fs::write(&saved, wrong).unwrap();
    assert!(Project::load(&saved).is_err());
}
