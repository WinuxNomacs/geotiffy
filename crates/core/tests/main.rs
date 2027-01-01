//! All tests of the engine from outside, in one program. Each program holds all of GDAL, so one for every file would take minutes to
//! link, and to be looked at by a virus scanner.

mod around;
mod atlas;
mod basemaps;
mod change;
mod charts;
mod classes;
mod clearance;
mod comparing;
mod computing;
mod contour_lines;
mod contours;
mod converting;
mod datums;
mod decoded;
mod decorations;
mod densities_and_distance;
mod drawing;
mod drone_survey;
mod editing;
mod editing_features;
mod editing_shapes;
mod exporting;
mod features;
mod findings;
mod findings_report;
mod finishing;
mod flow;
mod formats;
mod geopackages;
mod ground;
mod heights;
mod indices;
mod joining;
mod kml_and_gpx;
mod labels;
mod layouts;
mod legends;
mod lineup;
mod live;
mod made_by;
mod map_tiles;
mod map_tools;
mod measuring;
mod missions;
mod other_formats;
mod overlay_and_location;
mod overviews;
mod packing;
mod photo_marks;
mod photos;
mod pixels;
mod point_tables;
mod polygon_layers;
mod polygons;
mod printing_pdf;
mod projects;
mod rasters_into_features;
mod reading;
mod relief;
mod saving_features;
mod scene;
mod sections;
mod shading;
mod shape_tools;
mod split;
mod standing_water;
mod styling;
mod surveyed;
mod terrain;
mod tiled;
mod triangles_and_interpolation;
mod viewshed;
mod volumes;
mod water;
mod zones;

/// Such a file would not be built, and its tests would never run.
#[test]
fn no_file_of_tests_is_left_out() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap();
        let is_named = include_str!("main.rs").contains(&format!("\nmod {name};"));
        assert!(is_named || ["main", "data"].contains(&name), "{name}");
    }
}
