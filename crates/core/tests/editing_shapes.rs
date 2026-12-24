//! Saving features whose shapes changed, that were added, removed or merged, into the file they were read from.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use geotiffy_core::{
    Entry, FeatureCorner, Features, NewFeature, ShapeCorners, ShapeKind, VectorEdit, VectorEditing,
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
