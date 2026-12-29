//! The tools "Heatmap", "Line density", "Rasterize" and "Distance" of the panel "Analyse": rasters made from the features of a
//! layer, or from the cells of a raster, which become layers.

use super::*;
use crate::app::on_pixels::rounded;

enum Shape {
    Point(f64, f64),
    Line(Vec<(f64, f64)>),
    Polygon(Vec<(f64, f64)>),
}

/// GeoJSON of features in UTM zone 31N, at places from 500 000 and 4 982 000, each with the properties written.
fn write_features(path: &Path, features: &[(&str, Shape)]) {
    let at = |&(x, y): &(f64, f64)| format!("[{}, {}]", 500_000.0 + x, 4_982_000.0 + y);
    let corners = |places: &[(f64, f64)]| places.iter().map(at).collect::<Vec<_>>().join(", ");
    let features: Vec<String> = (features.iter())
        .map(|(properties, shape)| {
            let geometry = match shape {
                Shape::Point(x, y) => format!(r#""type": "Point", "coordinates": {}"#, at(&(*x, *y))),
                Shape::Line(places) => {
                    format!(r#""type": "LineString", "coordinates": [{}]"#, corners(places))
                }
                Shape::Polygon(places) => {
                    format!(r#""type": "Polygon", "coordinates": [[{}]]"#, corners(places))
                }
            };
            format!(
                r#"{{"type": "Feature", "properties": {{{properties}}}, "geometry": {{{geometry}}}}}"#
            )
        })
        .collect();
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [{}]}}"#,
        features.join(", ")
    );
    fs::write(path, text).unwrap();
}

/// The corners of a square kilometre and its middle.
const PLACES: [(f64, f64); 5] = [
    (0.0, 0.0),
    (1000.0, 0.0),
    (1000.0, 1000.0),
    (0.0, 1000.0),
    (500.0, 500.0),
];

/// The points at `PLACES`, the middle one counting 3.
fn open_points() -> (TempDir, Window) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("points.geojson");
    let counts = [1, 1, 1, 1, 3];
    let properties: Vec<String> = counts
        .iter()
        .map(|it| format!(r#""count": {it}"#))
        .collect();
    let features: Vec<(&str, Shape)> = (properties.iter().zip(PLACES))
        .map(|(properties, (x, y))| (properties.as_str(), Shape::Point(x, y)))
        .collect();
    write_features(&path, &features);
    let window = open(&[&path]);
    (folder, window)
}

fn open_tool(window: &mut Window, layer: &str, tool: &str) {
    analyse(window, layer);
    choose(window, "Tool:", tool);
    wait(window, "what will be made", is_quiet);
}

fn field_text(window: &Window, label: &str) -> Option<String> {
    let field = window.get_by_role_and_label(egui::Role::TextInput, label);
    field.accesskit_node().value().map(|it| it.to_string())
}

/// The values that are not NaN, added up, each times the area of a pixel of `side` in km².
fn per_square_kilometre(values: &[f64], side: f64) -> f64 {
    let sum: f64 = values.iter().filter(|it| !it.is_nan()).sum();
    sum * side * side / 1e6
}

#[test]
fn a_heatmap_suggests_a_radius_and_counts_the_points_around_each_pixel_per_square_kilometre() {
    let (folder, mut window) = open_points();
    open_tool(&mut window, "points", "Heatmap");
    // Left empty, the radius is the one suggested, which widens the pixels over the points on each side.
    assert_eq!(field_text(&window, "Radius:").as_deref(), Some(""));
    let features = Features::open(folder.path().join("points.geojson"), &mut |_| {
        std::ops::ControlFlow::Continue(())
    })
    .unwrap();
    let suggested = features.suggested_radius(None, None).unwrap().unwrap();
    let radius: f64 = rounded(suggested).parse().unwrap();
    assert!(radius != suggested && (radius - suggested).abs() < 0.05 * suggested);
    write_in(&mut window, "Pixel size:", "10");
    let result = folder.path().join("heat.tif");
    make(&mut window, Maker::Analysis, &result);
    let made = info(&result);
    let across = made.width as f64 * 10.0;
    assert!((across - (1000.0 + 2.0 * radius)).abs() <= 20.0, "{across}");
    let told = format!(
        "Wrote {}: {} x {} pixels made from 5 points. Each holds how many points lie around it per km².",
        result.display(),
        made.width,
        made.height
    );
    assert_eq!(app(&mut window).messages, [told]);
    assert_eq!(layers(&mut window), ["heat", "points"]);
    let counted = per_square_kilometre(&stored(&result), 10.0);
    assert!((counted - 5.0).abs() < 0.1, "{counted}");

    // Weighed by a column, for which another is suggested, over a radius typed.
    let first = app(&mut window).analysing.pixeling.found_radius();
    choose(&mut window, "Weight:", "The column count");
    wait(&mut window, "what will be made", is_quiet);
    let second = app(&mut window).analysing.pixeling.found_radius();
    let weighed = features.column_named("count");
    assert_eq!(first, Some(suggested));
    assert_eq!(second, features.suggested_radius(weighed, None).unwrap());
    assert!(first != second);
    write_in(&mut window, "Radius:", "0");
    window.get_by_label("The distance has to be a number more than 0.");
    assert!(!is_enabled(&window, "Write to a file"));
    write_in(&mut window, "Radius:", "200");
    window.get_by_label("140 x 140 pixels of 10, 1 band. 78.4 KB before compression.");
    let result = folder.path().join("weighed.tif");
    make(&mut window, Maker::Analysis, &result);
    let counted = per_square_kilometre(&stored(&result), 10.0);
    assert!((counted - 7.0).abs() < 0.1, "{counted}");
}

#[test]
fn line_density_needs_a_radius_and_measures_the_kilometres_of_lines_per_square_kilometre() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("roads.geojson");
    write_features(
        &path,
        &[("", Shape::Line(vec![(0.0, 500.0), (1000.0, 500.0)]))],
    );
    let mut window = open(&[&path]);
    open_tool(&mut window, "roads", "Line density");
    window.get_by_label("Type the radius.");
    assert!(!is_enabled(&window, "Write to a file"));
    write_in(&mut window, "Radius:", "100");
    write_in(&mut window, "Pixel size:", "10");
    window.get_by_label("120 x 20 pixels of 10, 1 band. 9.6 KB before compression.");
    let result = folder.path().join("density.tif");
    make(&mut window, Maker::Analysis, &result);
    let told = format!(
        "Wrote {}: 120 x 20 pixels made from 1 line. Each holds the kilometres of lines around it per km².",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    // The middle of a pixel 5 m from the line, far from its ends: the chord of the circle, in a circle of 0.1 km.
    let values = stored(&result);
    let chord = 2.0 * (100f64.powi(2) - 5f64.powi(2)).sqrt() / 1000.0;
    let expected = chord / (std::f64::consts::PI * 0.01);
    let value = values[9 * 120 + 60];
    assert!((value - expected).abs() < 0.01 * expected, "{value}");

    // A heatmap is made of points, which have a radius to suggest.
    choose(&mut window, "Tool:", "Heatmap");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("Type the radius.");
    write_in(&mut window, "Radius:", "100");
    window.get_by_label_contains("feature 0 is a line: a heatmap is made of points");
    assert!(!is_enabled(&window, "Write to a file"));
}

#[test]
fn polygons_are_rasterized_with_the_sum_of_a_column_where_they_overlap() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("fields.geojson");
    let square = |west: f64, south: f64, side: f64| {
        let (east, north) = (west + side, south + side);
        let corners = [(west, south), (east, south), (east, north), (west, north)];
        Shape::Polygon([&corners[..], &corners[..1]].concat())
    };
    write_features(
        &path,
        &[
            (r#""class": 3"#, square(0.0, 0.0, 400.0)),
            (r#""class": 5"#, square(200.0, 200.0, 400.0)),
        ],
    );
    let mut window = open(&[&path]);
    open_tool(&mut window, "fields", "Rasterize");
    write_in(&mut window, "Pixel size:", "100");
    window.get_by_label_contains("6 x 6 pixels of 100, 1 band.");

    // Without heights, the features have none to give.
    choose(&mut window, "Values:", "The heights");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label_contains("the features have no heights");
    assert!(!is_enabled(&window, "Write to a file"));

    choose(&mut window, "Values:", "The column class");
    choose(&mut window, "Where they overlap:", "Their sum");
    write_in(&mut window, "Elsewhere:", "none");
    window.get_by_label("\"none\" is not a number.");
    write_in(&mut window, "Elsewhere:", "0");
    let result = folder.path().join("classes.tif");
    make(&mut window, Maker::Analysis, &result);
    let told = format!(
        "Wrote {}: 6 x 6 pixels of Byte made from 2 features.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    let values = stored(&result);
    for (at, value) in values.iter().enumerate() {
        let (column, row) = ((at % 6) as f64, (at / 6) as f64);
        let (x, y) = (50.0 + 100.0 * column, 550.0 - 100.0 * row);
        let first = if x < 400.0 && y < 400.0 { 3.0 } else { 0.0 };
        let second = if x > 200.0 && y > 200.0 { 5.0 } else { 0.0 };
        assert_eq!(*value, first + second, "{x}, {y}");
    }
}

#[test]
fn the_distance_to_cells_of_a_raster_is_on_its_pixels_and_within_a_distance() {
    let folder = tempfile::tempdir().unwrap();
    // 9 x 10 pixels of 100 m, 7 in two of them and 1 elsewhere.
    let hills = folder.path().join("hills.tif");
    let sevens = [(2, 3), (6, 8)];
    test_files::write_bytes(
        &hills,
        (9, 10, 1),
        (500_025.0, 4_983_000.0),
        100.0,
        |column, row, _| match sevens.contains(&(column, row)) {
            true => 7,
            false => 1,
        },
    );
    let mut window = open(&[&hills]);
    open_tool(&mut window, "hills", "Distance");
    let layer = window.get_by_role_and_label(egui::Role::ComboBox, "Layer:");
    assert_eq!(layer.accesskit_node().value().as_deref(), Some("hills"));
    choose(&mut window, "To cells with:", "One of these values");
    window.get_by_label("Type the values of the cells to measure to.");
    assert!(!is_enabled(&window, "Write to a file"));
    write_in(&mut window, "Values:", "7, x");
    window.get_by_label("\"x\" is not a number.");
    write_in(&mut window, "Values:", "7");
    window.get_by_label("9 x 10 pixels of 100, 1 band. 0.4 KB before compression.");

    let result = folder.path().join("to-sevens.tif");
    make(&mut window, Maker::Analysis, &result);
    let told = format!(
        "Wrote {}: 9 x 10 pixels measured to 2 cells.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    assert_eq!(layers(&mut window), ["to-sevens", "hills"]);
    let nearest = |at: usize| {
        let (column, row) = ((at % 9) as f64, (at / 9) as f64);
        let to = |&(x, y): &(usize, usize)| 100.0 * (column - x as f64).hypot(row - y as f64);
        sevens.iter().map(to).fold(f64::INFINITY, f64::min)
    };
    for (at, value) in stored(&result).iter().enumerate() {
        assert!((value - nearest(at)).abs() < 1e-3, "{at}: {value}");
    }

    write_in(&mut window, "Within:", "250");
    let result = folder.path().join("near-sevens.tif");
    make(&mut window, Maker::Analysis, &result);
    for (at, value) in stored(&result).iter().enumerate() {
        match nearest(at) <= 250.0 {
            true => assert!((value - nearest(at)).abs() < 1e-3, "{at}: {value}"),
            false => assert!(value.is_nan(), "{at}: {value}"),
        }
    }
}

#[test]
fn the_distance_to_the_selected_features_is_on_the_pixels_of_the_form_over_them() {
    let (folder, mut window) = open_points();
    open_tool(&mut window, "points", "Distance");
    write_in(&mut window, "Pixel size:", "100");
    window.get_by_label("10 x 10 pixels of 100, 1 band. 0.4 KB before compression.");
    // The corner at 0, 0 and the middle, which the pixels then cover.
    let layer = (app(&mut window).map.layers().iter())
        .find(|layer| layer.name == "points")
        .map(|layer| layer.id())
        .unwrap();
    let shown = app(&mut window).vectors.get_mut(&layer).unwrap();
    shown.selected.set([0, 4], PLACES.len());
    window.run_steps(2);
    click(&mut window, "Only the 2 selected features");
    wait(&mut window, "what will be made", is_quiet);
    window.get_by_label("5 x 5 pixels of 100, 1 band. 0.1 KB before compression.");

    let result = folder.path().join("to-points.tif");
    make(&mut window, Maker::Analysis, &result);
    let told = format!(
        "Wrote {}: 5 x 5 pixels measured to 2 features.",
        result.display()
    );
    assert_eq!(app(&mut window).messages, [told]);
    for (at, value) in stored(&result).iter().enumerate() {
        let (column, row) = ((at % 5) as f64, (at / 5) as f64);
        let (x, y) = (50.0 + 100.0 * column, 450.0 - 100.0 * row);
        let nearest = x.hypot(y).min((x - 500.0).hypot(y - 500.0));
        assert!((value - nearest).abs() < 1e-3, "{x}, {y}: {value}");
    }
}
