//! How far the routes of a mission are above a surface, in the panel "Analyse".

use super::analysing::{hills, use_tool};
use super::scene3d::write_mission;
use super::*;
use geotiffy_core::{PlacedRaster, Raster};

const TOOL: &str = "Clearance of routes";
const GROUND: &str = "The ground counts from:";

/// The hills with the layers of a mission that flies over them from west to east, and the tool open.
pub(super) fn mission(mode: &str) -> (TempDir, PathBuf, Window) {
    let (folder, path) = hills();
    let file = folder.path().join("flight.kmz");
    write_mission(&file, mode);
    let mut window = open(&[&path]);
    app(&mut window).waiting.push_back(file.clone());
    wait(&mut window, "the dialog", |app| {
        app.waiting.is_empty() && is_quiet(app)
    });
    click(&mut window, "Add 3 layers");
    wait(&mut window, "the mission", is_quiet);
    use_tool(&mut window, "map", TOOL);
    wait(&mut window, "the clearance", is_quiet);
    (folder, path, window)
}

/// The highest ground below the route, in the row of pixels that it flies along.
fn highest_below(surface: &Path) -> f64 {
    let raster = Raster::open(surface).unwrap();
    let map = raster.info().crs.clone();
    let degrees = Crs::from_epsg(4326).unwrap();
    let ends = [(3.012, 44.991), (3.026, 44.991)];
    let ends = geotiffy_core::convert_points(&degrees, map.as_ref().unwrap(), &ends).unwrap();
    let [Some(from), Some(to)] = ends[..] else {
        panic!("{ends:?}");
    };
    let placed = PlacedRaster::new(raster, map.as_ref()).unwrap();
    let places: Vec<(f64, f64)> = (0..=10_000)
        .map(|step| {
            let part = f64::from(step) / 10_000.0;
            (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            )
        })
        .collect();
    let values = placed.values_at_places(&places, 1).unwrap().values;
    values.into_iter().flatten().fold(f64::MIN, f64::max)
}

#[test]
fn the_clearance_of_a_mission_is_known_once_the_user_says_what_the_ground_counts_from() {
    let (_folder, path, mut window) = mission("WGS84");
    let list = window.get_by_role_and_label(egui::Role::ComboBox, "Routes:");
    assert_eq!(list.accesskit_node().value().as_deref(), Some("Routes"));
    window.get_by_label_contains("Nothing says what the heights of the ground count from");
    assert!(app(&mut window).clearance_shown().is_none());

    choose(&mut window, GROUND, "Above the ellipsoid");
    wait(&mut window, "the clearance", is_quiet);
    window.run_steps(2);
    let expected = 700.0 - highest_below(&path);
    let found = app(&mut window).clearance_shown().unwrap();
    let route = found.clearance.routes[0].clone();
    let lowest = route.lowest.unwrap();
    assert!(
        (lowest.clearance - expected).abs() < 0.01,
        "{lowest:?}, {expected}"
    );
    let shown = sizes::rounded(expected, 1);
    window.get_by_label(&format!("Lowest clearance: {shown} m, on Route 1"));
    assert!(window.query_by_label_contains("not checked,").is_none());
    assert!(window.query_by_label_contains("Nothing says").is_none());

    // A click on the name goes to the place.
    click(&mut window, "Route 1");
    let centre = app(&mut window).here.view.unwrap().centre;
    assert!((centre.0 - lowest.place.0).abs() < 1e-6 && (centre.1 - lowest.place.1).abs() < 1e-6);
    assert_eq!(app(&mut window).analysing.clearing.chosen, Some(0));
    // The table is that of the engine.
    let Some(Action::SaveTable { table, name, .. }) =
        app(&mut window).clearance_shown().map(|it| it.table())
    else {
        panic!("there is nothing to save");
    };
    assert_eq!(name, "Routes-clearance.csv");
    assert!(table.csv().contains("\nRoute 1,"));

    // The answer can be changed, and belongs to the layer.
    choose(&mut window, GROUND, "EGM2008 height (EGM2008): World");
    wait(&mut window, "the clearance", is_quiet);
    let sea = geotiffy_core::geoid_height(3.019, 44.991).unwrap();
    let found = app(&mut window).clearance_shown().unwrap();
    let lower = found.clearance.routes[0].lowest.unwrap().clearance;
    assert!((lower - (expected - sea)).abs() < 0.2, "{lower}, {sea}");
    let said = app(&mut window)
        .map
        .layers()
        .iter()
        .find_map(|it| it.heights_from);
    assert_eq!(said.unwrap().word(), "EGM2008");

    choose(&mut window, "Tool:", "Histogram");
    assert!(app(&mut window).clearance_shown().is_none());
}

#[test]
fn a_mission_above_its_takeoff_point_says_what_its_clearance_takes_for_granted() {
    let (_folder, path, mut window) = mission("relativeToStartPoint");
    choose(&mut window, GROUND, "Above the ellipsoid");
    wait(&mut window, "the clearance", is_quiet);
    window.run_steps(2);
    window.get_by_label("Assumes takeoff at the planned point.");
    let shown = sizes::rounded(800.0 - highest_below(&path), 1);
    window.get_by_label(&format!("Lowest clearance: {shown} m, on Route 1"));
}

#[test]
fn without_lines_the_tool_says_what_to_open() {
    let (_folder, path) = hills();
    let mut window = open(&[&path]);
    use_tool(&mut window, "map", TOOL);
    window.get_by_label_contains("Open a mission of a drone, or a file of lines with heights");
}
