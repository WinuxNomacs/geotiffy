use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;
use test_files::Hiding;

fn geotiffy() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_geotiffy"));
    command.env_remove("PROJ_DATA").env_remove("PROJ_LIB");
    command
}

fn sample(name: &str) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    test_files::write(&path, "ZSTD");
    (folder, path)
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

/// Needs the coordinate database: without it there is no CRS name and no centre. The centre is as pyproj gives it.
fn assert_describes_the_sample(output: &Output) {
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!((output.status.code(), errors.as_ref()), (Some(0), ""));
    let text = stdout(output);
    for expected in [
        "300 x 200 pixels",
        "Compression   ZSTD",
        "WGS 84 / UTM zone 31N (EPSG:32631)",
        "West, east    500000, 503000",
        "South, north  4981000, 4983000",
        "Float32, blocks of 128 x 128, nodata -9999",
        "longitude 3.019029, latitude 44.991443",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
}

#[test]
fn info_describes_a_file() {
    let (_folder, path) = sample("sample.tif");
    assert_describes_the_sample(&geotiffy().arg("info").arg(&path).output().unwrap());
}

#[test]
fn info_gives_scripts_the_same_facts_as_json() {
    let (_folder, path) = sample("sample.tif");
    let output = geotiffy()
        .args(["info", "--json"])
        .arg(&path)
        .output()
        .unwrap();
    let mut found: Value = serde_json::from_slice(&output.stdout).unwrap();
    let centre = found["placement"]["centre"].take();
    assert!((centre["longitude"].as_f64().unwrap() - 3.019_029).abs() < 1e-6);
    assert!((centre["latitude"].as_f64().unwrap() - 44.991_443).abs() < 1e-6);
    assert_eq!(
        (&centre["accuracy"], &centre["missing_grid"]),
        (&json!(0.0), &json!(null))
    );
    let expected = json!({
        "file": path.display().to_string(),
        "format": "GeoTIFF",
        "layer": null,
        "file_size": fs::metadata(&path).unwrap().len(),
        "width": 300,
        "height": 200,
        "compression": "ZSTD",
        "crs": { "name": "WGS 84 / UTM zone 31N", "epsg": 32631 },
        "placement": {
            "west": 500000.0,
            "south": 4981000.0,
            "east": 503000.0,
            "north": 4983000.0,
            "pixel_width": 10.0,
            "pixel_height": 10.0,
            "centre": null,
        },
        "bands": [{
            "type": "Float32",
            "name": null,
            "role": "Gray",
            "wavelength": null,
            "unit": null,
            "scale": 1.0,
            "offset": 0.0,
            "nodata": -9999.0,
            "block_width": 128,
            "block_height": 128,
            "overviews": 0,
            "opacity": false,
        }],
        "mask": false,
        "metadata": {},
        "made_by": null,
        "tiles": null,
    });
    assert_eq!(found, expected);
}

#[test]
fn info_describes_points_lines_and_polygons() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Points.GeoJSON");
    let text = r#"{"type": "FeatureCollection", "features": [
        {"type": "Feature", "properties": {"code": "GCP", "number": 1},
         "geometry": {"type": "Point", "coordinates": [3, 45, 12.5]}},
        {"type": "Feature", "properties": {"code": "GCP", "number": 2},
         "geometry": {"type": "Point", "coordinates": [4, 46, 10]}},
        {"type": "Feature", "properties": {"code": null, "number": 3}, "geometry": null}]}"#;
    fs::write(&path, text).unwrap();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).arg(&path).output().unwrap();
        assert!(output.status.success());
        stdout(&output)
    };
    let mut found: Value = serde_json::from_str(&run(&["info", "--json"])).unwrap();
    assert!(
        found["crs"].take()["name"]
            .as_str()
            .unwrap()
            .starts_with("WGS 84")
    );
    let expected = json!({
        "file": path.display().to_string(),
        "format": "GeoJSON",
        "layer": null,
        "file_size": text.len(),
        "crs": null,
        "extent": { "west": 3.0, "south": 45.0, "east": 4.0, "north": 46.0 },
        "features": 3,
        "points": 2,
        "lines": 0,
        "polygons": 0,
        "without_place": 1,
        "left_out": 0,
        "first_left_out": null,
        "links": 0,
        "styled": 0,
        "table": null,
        "corners": 2,
        "heights": { "lowest": 10.0, "highest": 12.5 },
        "columns": [
            { "name": "code", "type": "text" },
            { "name": "number", "type": "whole number" },
        ],
    });
    assert_eq!(found, expected);
    let text = run(&["info"]);
    for line in [
        "Features      3",
        "  Points      2",
        "  Nowhere     1",
        "Heights       10 to 12.5",
        "Column 2      number, whole numbers",
    ] {
        assert!(text.lines().any(|it| it == line), "{text}");
    }
    assert!(!text.contains("Polygons"), "{text}");
}

#[test]
fn info_lists_the_folders_of_a_kml_and_the_kinds_of_a_gpx_as_layers() {
    let folder = tempfile::tempdir().unwrap();
    let kml = folder.path().join("site.kml");
    fs::write(
        &kml,
        r#"<kml><Document><name>Site</name>
            <NetworkLink><Link><href>http://example.com/live.kml</href></Link></NetworkLink>
            <Folder><name>Wells</name>
                <Placemark><name>north</name><Point><coordinates>3,45</coordinates></Point></Placemark>
                <Placemark><name>south</name><Point><coordinates>3.5,44</coordinates></Point></Placemark>
            </Folder>
            <Placemark><LineString><coordinates>3,45 3.5,44</coordinates></LineString></Placemark>
        </Document></kml>"#,
    )
    .unwrap();
    let run = |arguments: &[&str], file: &Path| {
        let output = geotiffy().args(arguments).arg(file).output().unwrap();
        (output.status.code(), stdout(&output))
    };
    let (code, printed) = run(&["info", "--json"], &kml);
    assert_eq!(code, Some(0));
    let found: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(
        (
            &found["format"],
            &found["layers"][0]["name"],
            &found["layers"][1]["name"]
        ),
        (&json!("KML"), &json!("Wells"), &json!("Site"))
    );
    assert_eq!(found["layers"][0]["crs"]["epsg"], json!(4326));

    let (code, printed) = run(&["info", "--json", "--layer", "Wells"], &kml);
    assert_eq!(code, Some(0));
    let found: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(
        (
            &found["layer"],
            &found["points"],
            &found["links"],
            &found["columns"][0]["name"]
        ),
        (&json!("Wells"), &json!(2), &json!(1), &json!("name"))
    );
    let (_, text) = run(&["info", "--layer", "Wells"], &kml);
    assert!(
        text.lines()
            .any(|it| it == "Links         1, which are not followed"),
        "{text}"
    );
    assert!(text.lines().any(|it| it == "Kind          KML"), "{text}");

    let gpx = folder.path().join("trail.gpx");
    let trail = r#"<gpx><trk><name>Morning</name><trkseg><trkpt lat="45" lon="3"><ele>800</ele></trkpt>
        <trkpt lat="45.1" lon="3.1"><ele>810</ele></trkpt></trkseg></trk></gpx>"#;
    fs::write(&gpx, trail).unwrap();
    let (_, text) = run(&["info"], &gpx);
    for line in [
        "Kind          GPX",
        "Layer 1       tracks: lines, 1 feature, WGS 84 (EPSG:4326)",
        "Layer 2       track_points: points, 2 features, WGS 84 (EPSG:4326)",
    ] {
        assert!(text.lines().any(|it| it == line), "{text}");
    }
    let (_, text) = run(&["info", "--layer", "tracks"], &gpx);
    assert!(
        text.lines().any(|it| it == "Heights       800 to 810"),
        "{text}"
    );
}

#[test]
fn info_lists_the_layers_of_a_geopackage_and_describes_the_one_that_is_named() {
    use test_files::OGRwkbGeometryType::{wkbLineString, wkbPoint};
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("site.gpkg");
    let wells = test_files::PackageLayer {
        name: "wells",
        epsg: Some(4326),
        shapes: wkbPoint,
        features: &[("POINT (3 45)", "north", 7), ("POINT (3.5 44)", "south", 2)],
    };
    let paths = test_files::PackageLayer {
        name: "paths\u{1b}[2J",
        epsg: None,
        shapes: wkbLineString,
        features: &[("LINESTRING (0 0, 5 5)", "long", 1)],
    };
    test_files::write_geopackage(&path, &[wells, paths]);
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).arg(&path).output().unwrap();
        let errors = String::from_utf8(output.stderr.clone()).unwrap();
        (output.status.code(), stdout(&output), errors)
    };

    let (code, printed, _) = run(&["info", "--json"]);
    assert_eq!(code, Some(0));
    let mut found: Value = serde_json::from_str(&printed).unwrap();
    assert!(
        found["layers"][0]["crs"]["name"]
            .take()
            .as_str()
            .unwrap()
            .starts_with("WGS 84")
    );
    let expected = json!({
        "file": path.display().to_string(),
        "format": "GeoPackage",
        "file_size": fs::metadata(&path).unwrap().len(),
        "layers": [
            { "name": "wells", "shapes": "points", "features": 2, "crs": { "name": null, "epsg": 4326 } },
            { "name": "paths\u{1b}[2J", "shapes": "lines", "features": 1, "crs": null },
        ],
        "rasters": [],
    });
    assert_eq!(found, expected);
    // A name from a file does not drive the terminal.
    let (_, text, _) = run(&["info"]);
    for line in [
        "Kind          GeoPackage",
        "Layers        2",
        "Layer 2       paths [2J: lines, 1 feature, no CRS",
    ] {
        assert!(text.lines().any(|it| it == line), "{text}");
    }
    assert!(
        text.contains("Layer 1       wells: points, 2 features, WGS 84"),
        "{text}"
    );

    let (code, printed, _) = run(&["info", "--json", "--layer", "wells"]);
    assert_eq!(code, Some(0));
    let found: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(
        (
            &found["format"],
            &found["layer"],
            &found["points"],
            &found["columns"][1]["name"]
        ),
        (
            &json!("GeoPackage"),
            &json!("wells"),
            &json!(2),
            &json!("count")
        )
    );
    let (_, text, _) = run(&["info", "--layer", "wells"]);
    assert!(text.lines().any(|it| it == "Layer         wells"), "{text}");

    let (code, printed, errors) = run(&["info", "--layer", "roads"]);
    assert_eq!((code, printed.as_str()), (Some(1), ""));
    assert!(
        errors.contains("it has no layer roads: it has wells, paths [2J"),
        "{errors}"
    );
    // Other files have no layers to name.
    for (name, holds) in [("points.csv", "x,y\n1,2\n"), ("points.tif", "")] {
        let other = folder.path().join(name);
        fs::write(&other, holds).unwrap();
        let output = geotiffy()
            .args(["info", "--layer", "wells"])
            .arg(&other)
            .output()
            .unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(
            errors.contains("--layer is for files that hold layers"),
            "{errors}"
        );
    }
}

#[test]
fn info_reads_a_table_of_points_and_says_how() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("points.csv");
    let text = "nr;x;y;z;what\n1;500010,5;4980020,25;120,5;oak\n2;500020;;121;ash\n3;500030;4980040;;ash\n";
    fs::write(&path, text).unwrap();
    let run = |arguments: &[&str], path: &Path| {
        let output = geotiffy().args(arguments).arg(path).output().unwrap();
        (
            output.status.code(),
            stdout(&output),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    let (code, printed, _) = run(&["info", "--json"], &path);
    assert_eq!(code, Some(0));
    let expected = json!({
        "file": path.display().to_string(),
        "format": "CSV",
        "layer": null,
        "file_size": text.len(),
        "crs": null,
        "extent": { "west": 500010.5, "south": 4980020.25, "east": 500030.0, "north": 4980040.0 },
        "features": 2,
        "points": 2,
        "lines": 0,
        "polygons": 0,
        "without_place": 0,
        "left_out": 1,
        "first_left_out": 3,
        "links": 0,
        "styled": 0,
        "table": { "separator": "semicolon", "decimal": "comma", "header": true, "east": 2, "north": 3, "height": 4 },
        "corners": 2,
        "heights": { "lowest": 120.5, "highest": 120.5 },
        "columns": [
            { "name": "nr", "type": "whole number" },
            { "name": "what", "type": "text" },
        ],
    });
    assert_eq!(serde_json::from_str::<Value>(&printed).unwrap(), expected);
    let (_, printed, _) = run(&["info"], &path);
    for line in [
        "Kind          CSV",
        "Left out      1 row is no point, the first in line 3",
        "Read with     semicolons, decimal commas, a header",
        "              easting in column 2, northing in column 3, height in column 4",
        "Column 2      what, text",
    ] {
        assert!(printed.lines().any(|it| it == line), "{printed}");
    }

    // Without a header nothing says where the places are, and the columns can be named.
    let bare = folder.path().join("bare.txt");
    fs::write(&bare, "1 4980020.25 500010.5 oak\n2 4980030 500020 ash\n").unwrap();
    let (code, printed, errors) = run(&["info"], &bare);
    assert_eq!((code, printed.as_str()), (Some(1), ""));
    assert!(
        errors.contains("bare.txt") && errors.contains("it has no header"),
        "{errors}"
    );
    assert!(
        errors.contains("--columns EAST,NORTH")
            && errors.contains("column 1, column 2, column 3, column 4"),
        "{errors}"
    );
    let (code, printed, _) = run(&["info", "--json", "--columns", "3,2"], &bare);
    assert_eq!(code, Some(0));
    let found: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(found["extent"]["west"], 500010.5);
    assert_eq!(found["extent"]["north"], 4980030.0);
    assert_eq!(
        found["table"],
        json!({ "separator": "spaces", "decimal": "point", "header": false, "east": 3, "north": 2, "height": null })
    );
    assert_eq!(found["columns"][1]["name"], "column 4");
    // What is given is not guessed: with commas between the fields, this table has one column.
    let (code, _, errors) = run(&["info", "--separator", "comma", "--columns", "3,2"], &bare);
    assert_eq!(code, Some(1));
    assert!(errors.contains("it has no column 3. It has: "), "{errors}");
    let (code, _, errors) = run(&["info", "--columns", "x,y"], &path);
    assert_eq!(code, Some(0), "{errors}");
    let (code, _, errors) = run(&["info", "--columns", "x"], &path);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("two or three columns hold a place"),
        "{errors}"
    );
    let (code, _, errors) = run(&["info", "--columns", "x,y,z,nr"], &path);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("two or three columns hold a place"),
        "{errors}"
    );
    let (code, printed, _) = run(&["info", "--json", "--decimal", "point"], &path);
    assert_eq!(code, Some(0));
    let found: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(
        (&found["features"], &found["left_out"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(found["table"]["decimal"], "point");

    // Other files say these things themselves.
    let other = folder.path().join("points.geojson");
    fs::write(&other, r#"{"type": "FeatureCollection", "features": []}"#).unwrap();
    let (code, _, errors) = run(&["info", "--columns", "1,2"], &other);
    assert_eq!(code, Some(1));
    assert!(errors.contains("are for CSV and TXT files"), "{errors}");
}

#[test]
fn picture_draws_a_table_of_points_as_it_is_told_to_read_it() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    // Two points in the south and one halfway up in the east, when the second column is the easting.
    fs::write(at("bare.csv"), "0,0\n0,10\n5,10\n").unwrap();
    fs::write(at("named.csv"), "y;x\n0;0\n0;10,0\n5,0;10,0\n").unwrap();
    let draw = |arguments: &[&str]| {
        let mut command = geotiffy();
        command
            .arg("picture")
            .args(arguments)
            .current_dir(folder.path());
        let output = command.output().unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    // The engine's own tests look at where the points are drawn. Here: the same points give the same picture.
    let read = |name: &str| fs::read(at(name)).unwrap();
    let (code, errors) = draw(&["bare.csv", "no.png", "--size", "64"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--columns EAST,NORTH") && !at("no.png").exists(),
        "{errors}"
    );
    assert_eq!(
        draw(&["bare.csv", "bare.png", "--size", "64", "--columns", "2,1"]),
        (Some(0), String::new())
    );
    assert_eq!(
        draw(&["bare.csv", "turned.png", "--size", "64", "--columns", "1,2"]).0,
        Some(0)
    );
    assert!(read("turned.png") != read("bare.png"));
    // The header and the rows say all of it.
    assert_eq!(
        draw(&["named.csv", "named.png", "--size", "64"]),
        (Some(0), String::new())
    );
    assert!(read("named.png") == read("bare.png"));
    assert_eq!(
        draw(&["named.csv", "in.png", "--size", "64", "--crs", "EPSG:32631"]).0,
        Some(0)
    );
    assert!(read("in.png") == read("bare.png"));

    // The options of a table are for tables, and a coordinate system is for files that may name none.
    fs::write(
        at("point.geojson"),
        r#"{"type": "Point", "coordinates": [3.5, 45.25]}"#,
    )
    .unwrap();
    let (code, errors) = draw(&["point.geojson", "no.png", "--separator", "tab"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("are for CSV and TXT files"), "{errors}");
    let (_folder, raster) = sample("sample.tif");
    let (code, errors) = draw(&[raster.to_str().unwrap(), "no.png", "--crs", "4326"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--crs is for a table"), "{errors}");
    let (code, errors) = draw(&["named.csv", "no.png", "--crs", "1"]);
    assert_eq!(code, Some(1));
    assert!(!errors.is_empty() && !at("no.png").exists());
}

#[test]
fn info_says_what_makes_pixels_see_through() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("hidden.tif");
    for (hiding, expected) in [
        (
            Hiding::Opacity,
            "Band 2        UInt16, blocks of 300 x 6, opacity",
        ),
        (Hiding::Mask, "Mask          marks pixels without data"),
    ] {
        test_files::write_half_hidden(&path, hiding);
        let output = geotiffy().arg("info").arg(&path).output().unwrap();
        let text = stdout(&output);
        assert!(text.lines().any(|line| line == expected), "{text}");
    }
}

#[test]
fn file_names_may_hold_spaces_and_any_alphabet() {
    let (_folder, path) = sample("Größe 高程 карта.tif");
    let output = geotiffy().arg("info").arg(&path).output().unwrap();
    assert_describes_the_sample(&output);
    assert!(stdout(&output).contains("Größe 高程 карта.tif"));
}

#[test]
fn a_broken_proj_database_named_by_the_environment_is_ignored() {
    let (_folder, path) = sample("sample.tif");
    let other_software = tempfile::tempdir().unwrap();
    fs::write(other_software.path().join("proj.db"), "not a database").unwrap();
    let output = geotiffy()
        .env("PROJ_DATA", other_software.path())
        .env("PROJ_LIB", other_software.path())
        .arg("info")
        .arg(&path)
        .output()
        .unwrap();
    assert_describes_the_sample(&output);
}

#[test]
fn a_broken_proj_database_in_the_current_folder_is_ignored() {
    let (folder, _path) = sample("sample.tif");
    fs::write(folder.path().join("proj.db"), "not a database").unwrap();
    let output = geotiffy()
        .current_dir(&folder)
        .args(["info", "sample.tif"])
        .output()
        .unwrap();
    assert_describes_the_sample(&output);
}

#[test]
fn a_file_that_cannot_be_read_gives_one_error_line_and_exit_code_1() {
    let folder = tempfile::tempdir().unwrap();
    let text_file = folder.path().join("notes.tif");
    fs::write(&text_file, "just some text").unwrap();
    for path in [text_file.as_path(), Path::new("does-not-exist.tif")] {
        let output = geotiffy().arg("info").arg(path).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(stdout(&output), "");
        assert!(
            errors.starts_with("error: cannot open") && errors.lines().count() == 1,
            "{errors}"
        );
    }
}

#[test]
fn a_wrong_command_line_gives_exit_code_2() {
    for arguments in [
        &["info"][..],
        &["nonsense", "a.tif"],
        &["info", "a.tif", "--nonsense"],
    ] {
        assert_eq!(
            geotiffy().args(arguments).output().unwrap().status.code(),
            Some(2)
        );
    }
}

fn run(arguments: &[&str], file: &Path) -> Output {
    geotiffy().args(arguments).arg(file).output().unwrap()
}

#[test]
fn stats_describes_each_band_and_gives_the_same_as_json() {
    let (_folder, path) = sample("sample.tif");
    // Each pixel is (3x + 7y) / 4, so the last one is the highest and the mean lies halfway.
    let text = stdout(&run(&["stats"], &path));
    for expected in [
        "Band 1\n",
        "  Pixels with data    60000 of 60000 (100.00%)\n",
        "  Lowest              0\n",
        "  Highest             572.5\n",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    let found: Value = serde_json::from_slice(&run(&["stats", "--json"], &path).stdout).unwrap();
    let band = &found["bands"][0];
    assert_eq!(band["pixels"], 60_000);
    assert_eq!(band["pixels_with_data"], 60_000);
    assert_eq!(band["highest"], 572.5);
    assert!((band["mean"].as_f64().unwrap() - 286.25).abs() < 1e-9);
    assert!(band["standard_deviation"].as_f64().unwrap() > 0.0);
}

#[test]
fn stats_counts_pixels_in_steps_and_by_value() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("codes.tif");
    test_files::write_codes(&path, 300, 200);
    let options = ["stats", "--histogram", "2", "--values"];
    let text = stdout(&run(&options, &path));
    for expected in [
        "  10                  59999\n",
        "  43.5                1\n",
        "  77                  1               100.080\n",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    let output = run(&["stats", "--histogram=2", "--values", "--json"], &path);
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    let band = &found["bands"][0];
    assert_eq!(band["histogram"]["edges"], json!([10.0, 43.5, 77.0]));
    assert_eq!(band["histogram"]["pixels"], json!([59_999, 1]));
    assert_eq!(band["values"][1]["value"], 30.0);
    assert_eq!(band["values"][1]["pixels"], 29_800);
    assert_eq!(band["area_in_square_metres"], true);
    let area = band["values"][1]["area"].as_f64().unwrap();
    assert!((area / 2_980_000.0 - 1.0).abs() < 1e-3, "{area}");

    test_files::write_nothing(&path);
    let output = run(&["stats", "--histogram=2", "--json"], &path);
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(found["bands"][0]["histogram"], Value::Null);
    let wrong = run(&["stats", "--histogram=0"], &path);
    assert_eq!(wrong.status.code(), Some(2));
}

#[test]
fn profile_gives_the_values_along_a_line() {
    let (_folder, path) = sample("sample.tif");
    // Along the first row, from a pixel to the left of it.
    let line = "--line=499995,4982995,500025,4982995";
    let text = stdout(&run(&["profile", line], &path));
    let expected = "Metres          Value\n\
                    0.000           no data\n\
                    10.004          0\n\
                    20.008          0.75\n\
                    30.012          1.5\n";
    assert_eq!(text, expected);
    let csv = stdout(&run(&["profile", line, "--csv"], &path));
    assert!(
        csv.starts_with("distance,x,y,value\n0,499995,4982995,\n"),
        "{csv}"
    );
    let output = run(&["profile", line, "--json"], &path);
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(found["distance_in_metres"], true);
    assert_eq!(found["points"][0]["value"], Value::Null);
    assert_eq!(found["points"][3]["value"], 1.5);
    assert_eq!(found["points"][3]["x"], 500_025.0);

    // 3 degrees east lies on the left edge.
    let degrees = [
        "profile",
        "--line",
        "3.0005,44.999,3.001,44.999",
        "--line-crs=4326",
    ];
    let csv = stdout(&run(&[&degrees[..], &["--csv"]].concat(), &path));
    assert!(
        csv.lines().count() > 3 && !csv.lines().any(|row| row.ends_with(',')),
        "{csv}"
    );

    assert_eq!(
        run(&["profile", "--line=1,2,3"], &path).status.code(),
        Some(2)
    );
    let wrong = run(&["profile", line, "--band=2"], &path);
    assert_eq!(wrong.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&wrong.stderr).trim_end(),
        "error: there is no band 2"
    );
}

#[test]
fn clearance_says_how_far_the_routes_of_a_mission_are_above_a_surface() {
    let (folder, path) = sample("sample.tif");
    // The sample holds (3x + 7y) / 4 in pixel x, y. The route goes from pixel 5, 4 to 25, 4, 100 m above the ellipsoid.
    let ends = [(500055.0, 4982955.0), (500255.0, 4982955.0)];
    let map = geotiffy_core::Raster::open(&path).unwrap();
    let map = map.info().crs.clone().unwrap();
    let degrees = geotiffy_core::Crs::from_epsg(4326).unwrap();
    let places = geotiffy_core::convert_points(&map, &degrees, &ends).unwrap();
    let waypoints: String = (places.iter().flatten())
        .map(|(x, y)| {
            format!(
                "<Placemark><Point><coordinates>{x},{y}</coordinates></Point>\
                 <wpml:executeHeight>100</wpml:executeHeight></Placemark>"
            )
        })
        .collect();
    let mission = folder.path().join("flight.kmz");
    let routes = format!(
        "<kml xmlns=\"http://www.opengis.net/kml/2.2\" xmlns:wpml=\"http://www.dji.com/wpmz/1.0.6\"><Document><Folder>\
         <wpml:waylineId>0</wpml:waylineId><wpml:executeHeightMode>WGS84</wpml:executeHeightMode>{waypoints}</Folder>\
         </Document></kml>"
    );
    test_files::write_zip(&mission, &[("wpmz/waylines.wpml", routes.as_bytes())]);
    let ask = |more: &[&str]| {
        let mut command = geotiffy();
        command.arg("clearance").arg(&path).arg(&mission).args(more);
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let (code, _, errors) = ask(&[]);
    assert_eq!(code, Some(1));
    assert_eq!(
        errors.trim_end(),
        "error: the clearance is not known: nothing says what the heights of the ground count from. Say it with \
         --surface-heights"
    );
    let said = "--surface-heights=ellipsoid";
    let (code, text, errors) = ask(&[said]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(text.contains("Route 1             74.25 m"), "{text}");
    assert!(!text.contains("not checked"), "{text}");
    let (_, csv, _) = ask(&[said, "--csv"]);
    assert!(
        csv.starts_with(
            "name,lowest clearance,x,y,along,height,ground,length,without ground,without height\nRoute 1,74.25,"
        ),
        "{csv}"
    );
    let found: Value = serde_json::from_str(&ask(&[said, "--json"]).1).unwrap();
    assert_eq!(found["layer"], "Routes");
    assert_eq!(
        (&found["in_metres"], &found["notes"]),
        (&json!(true), &json!([]))
    );
    let route = &found["routes"][0];
    let near = |value: &Value, expected: f64| {
        let found = value.as_f64().unwrap();
        assert!((found - expected).abs() < 0.01, "{found}, not {expected}");
    };
    near(&route["lowest"]["clearance"], 74.25);
    near(&route["lowest"]["ground"], 25.75);
    near(&route["lowest"]["height"], 100.0);
    near(&route["lowest"]["y"], 4982955.0);
    // The first place in pixel 25, which begins at 500250.
    assert!((500250.0..500255.0).contains(&route["lowest"]["x"].as_f64().unwrap()));
    assert_eq!(route["without_ground"], 0.0);
    let (code, _, errors) = ask(&["--layer=Waypoints", said]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("it has no lines"), "{errors}");
}

#[test]
fn sample_checks_a_surface_against_surveyed_points() {
    let (folder, path) = sample("sample.tif");
    // The sample holds (3x + 7y) / 4 at the middle of pixel x, y, so between middles it is exact.
    let points = folder.path().join("points.csv");
    let table = "id,x,y,z\n\
                 P1,500055,4982955,10.5\n\
                 P2,500100,4982900,23.75\n\
                 P3,400000,4982900,1\n\
                 P4,500200,4982800,49\n";
    fs::write(&points, table).unwrap();
    let points = points.to_str().unwrap();
    let output = run(&["sample"], &path);
    assert_eq!(output.status.code(), Some(2), "it takes the points");

    let output = geotiffy()
        .args(["sample"])
        .arg(&path)
        .arg(points)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = stdout(&output);
    for expected in [
        "4 points, of which 1 beside the raster.\n",
        "Compared            3\n",
        "Mean difference     0\n",
        "RMSE                0.204\n",
        "Largest             0.25 at P1\n",
        "Name            X               Y               Height        Surface       Difference\n",
        "P1              500055.000      4982955.000     10.5          10.75         0.25\n",
        "P3              400000.000      4982900.000     1             -             -\n",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    let csv = stdout(
        &geotiffy()
            .args(["sample", "--csv"])
            .arg(&path)
            .arg(points)
            .output()
            .unwrap(),
    );
    assert!(
        csv.starts_with("name,x,y,height,surface,difference\nP1,500055,4982955,10.5,10.75,0.25\n"),
        "{csv}"
    );
    let output = geotiffy()
        .args(["sample", "--json"])
        .arg(&path)
        .arg(points)
        .output()
        .unwrap();
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(found["summary"]["count"], 3);
    assert_eq!(found["summary"]["largest"], 0);
    assert_eq!(found["outside"], 1);
    assert_eq!(found["points"][3]["difference"], -0.25);
    assert_eq!(found["points"][2]["surface"], Value::Null);
    assert_eq!(found["hints"], json!([]));

    let report = folder.path().join("check.html");
    let reported = |more: &[&str]| {
        let mut command = geotiffy();
        command.arg("sample").arg(&path).arg(points).args(more);
        let output = command.output().unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let file = report.to_str().unwrap();
    assert_eq!(
        reported(&["--report", file, "--allowed", "0.21"]),
        (Some(0), String::new())
    );
    let html = fs::read_to_string(&report).unwrap();
    assert!(
        html.contains("The RMSE is 0.204, within the 0.21 allowed."),
        "{html}"
    );
    assert!(html.contains("points.csv") && html.contains("Largest, at P1"));
    let (code, errors) = reported(&["--report", file]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");
    assert_eq!(reported(&["--report", file, "--overwrite"]).0, Some(0));
    assert!(!fs::read_to_string(&report).unwrap().contains("allowed"));
    let us = ["--report", file, "--overwrite", "--units", "us"];
    assert_eq!(
        reported(&[&us[..], &["--allowed", "0.21"]].concat()).0,
        Some(0)
    );
    let html = fs::read_to_string(&report).unwrap();
    // 0.204 and 0.21 metres.
    assert!(
        html.contains("The RMSE is 0.67 ft, within the 0.689 ft allowed."),
        "{html}"
    );
    let (code, errors) = reported(&["--units", "us"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--report"), "{errors}");
    let (code, errors) = reported(&["--allowed", "0.21"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--report"), "{errors}");

    // In degrees: beside the raster unless they are said to be in degrees.
    let degrees = folder.path().join("degrees.csv");
    fs::write(&degrees, "lon,lat\n3.01,44.99\n3.02,44.99\n").unwrap();
    let output = geotiffy()
        .args(["sample", "--json"])
        .arg(&path)
        .arg(&degrees)
        .output()
        .unwrap();
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(found["outside"], 2);
    assert_eq!(found["hints"][0]["kind"], "outside");
    let output = (geotiffy()
        .args(["sample", "--json", "--crs=4326"])
        .arg(&path)
        .arg(&degrees))
    .output()
    .unwrap();
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(found["outside"], 0);
    assert!(found["points"][0]["surface"].as_f64().unwrap() > 0.0);
    assert_eq!(found["summary"], Value::Null);

    let output = (geotiffy()
        .args(["sample", "--points-layer=x"])
        .arg(&path)
        .arg(points))
    .output()
    .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let output = (geotiffy()
        .args(["sample", "--band=2"])
        .arg(&path)
        .arg(points))
    .output()
    .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).trim_end(),
        "error: there is no band 2"
    );
}

#[test]
fn validate_tells_a_script_about_damage_by_its_exit_code() {
    let (_folder, path) = sample("sample.tif");
    let output = run(&["validate"], &path);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output), "No damage found in 6 blocks\n");

    test_files::damage_pixels(&path);
    let output = run(&["validate"], &path);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).starts_with("Damaged: band 1, "));
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(errors.trim_end(), "error: 1 of 6 blocks are damaged");

    let output = run(&["validate", "--json"], &path);
    assert_eq!(output.status.code(), Some(1));
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        (&found["blocks"], &found["damaged"]),
        (&json!(6), &json!(1))
    );
    assert_eq!(found["damage"][0]["band"], 1);
}

#[test]
fn convert_writes_what_was_asked_for_and_replaces_nothing_unasked() {
    let (folder, path) = sample("sample.tif");
    let result = folder.path().join("result.tif");
    let convert = |extra: &[&str]| {
        let mut command = geotiffy();
        command.arg("convert").args([&path, &result]).args(extra);
        command.output().unwrap()
    };
    let output = convert(&["--compression", "lzw", "--layout", "cog"]);
    let errors = String::from_utf8_lossy(&output.stderr);
    // Nothing is printed: progress only appears in a terminal.
    assert_eq!((output.status.code(), errors.as_ref()), (Some(0), ""));
    assert_eq!(stdout(&output), "");
    assert!(stdout(&run(&["info"], &result)).contains("Compression   LZW"));

    assert_eq!(convert(&[]).status.code(), Some(1));
    assert!(stdout(&run(&["info"], &result)).contains("Compression   LZW"));
    assert_eq!(convert(&["--overwrite"]).status.code(), Some(0));
    assert!(stdout(&run(&["info"], &result)).contains("Compression   DEFLATE"));
}

#[test]
fn record_says_in_the_file_how_it_was_made_and_info_shows_it() {
    let (folder, path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name).display().to_string();
    let source = path.display().to_string();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let done = |arguments: &[&str]| {
        let (code, _, errors) = run(arguments);
        assert_eq!((code, errors.as_str()), (Some(0), ""), "{arguments:?}");
    };
    let made_by = |file: &str| {
        let (_, text, _) = run(&["info", "--json", file]);
        serde_json::from_str::<Value>(&text).unwrap()["made_by"].take()
    };

    let converted = at("converted.tif");
    done(&[
        "convert",
        &source,
        &converted,
        "--compression",
        "lzw",
        "--record",
    ]);
    let doubled = at("doubled.tif");
    done(&["calculate", "A * 2", &converted, &doubled, "--record"]);

    let record = made_by(&doubled);
    assert_eq!(record["tool"], "calculate");
    assert_eq!(record["read"][0]["name"], "converted.tif");
    let before = &record["read"][0]["made_by"];
    assert_eq!(before["tool"], "convert");
    assert_eq!(before["read"][0]["name"], "sample.tif");
    let settings = before["settings"].as_array().unwrap();
    assert!(
        settings.contains(&json!({"name": "Compression", "value": "LZW"})),
        "{settings:?}"
    );
    // Only names: the folders the files were in stay on this computer.
    let folder_name = folder.path().file_name().unwrap().to_string_lossy();
    assert!(
        !record.to_string().contains(folder_name.as_ref()),
        "{record}"
    );

    let (_, text, _) = run(&["info", &doubled]);
    for expected in [
        "Made by       Geotiffy ",
        ", calculate, ",
        "              Formula: A * 2",
        "              Read converted.tif",
        "                made by Geotiffy ",
        "                  Compression: LZW",
        "                  Read sample.tif",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }

    // Unless asked, nothing is recorded, and the record of the file read is not carried over.
    let plain = at("plain.tif");
    done(&["calculate", "A * 2", &converted, &plain]);
    assert_eq!(made_by(&plain), Value::Null);
    assert!(!run(&["info", &plain]).1.contains("Made by"));

    // The tools that write a file only when asked take --record only with it.
    let (code, _, errors) = run(&["water", &source, "--at", "501000,4982000", "--record"]);
    assert_eq!(code, Some(2), "{errors}");
}

#[test]
fn convert_changes_the_area_grid_bands_and_numbers() {
    let (folder, path) = sample("sample.tif");
    let result = folder.path().join("result.tif");
    let convert = |source: &Path, options: &str| {
        let mut command = geotiffy();
        command.arg("convert").args([source, &result]);
        command.arg("--overwrite").args(options.split_whitespace());
        command.output().unwrap()
    };
    let info = |source: &Path, options: &str| {
        let output = convert(source, options);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!((output.status.code(), errors.as_ref()), (Some(0), ""));
        let output = run(&["info", "--json"], &result);
        serde_json::from_str::<serde_json::Value>(&stdout(&output)).unwrap()
    };

    let about = info(
        &path,
        "--area 500200,4981000,501200,4982500 --numbers uint8 --fit stretch --range 0,400 --compression jpeg --quality 75",
    );
    assert_eq!(
        (&about["width"], &about["height"]),
        (&100.into(), &150.into())
    );
    assert_eq!(about["bands"][0]["type"], "Byte");
    assert!(about["compression"].as_str().unwrap().contains("JPEG"));

    let about = info(
        &path,
        "--area 3,44.99,3.01,45 --area-crs 4326 --crs EPSG:3857 --pixel-size 50 --resampling cubic --layout cog --compression lerc --tolerance 0.1",
    );
    assert_eq!(about["crs"]["epsg"], 3857);
    assert_eq!(about["placement"]["pixel_width"], 50.0);
    // A hundredth of a degree at the equator is 1113 m.
    assert_eq!(about["width"], 23);

    let photo = folder.path().join("photo.tif");
    test_files::write_bytes(
        &photo,
        (300, 200, 3),
        (500_000.0, 4_983_000.0),
        10.0,
        |x, y, band| (x / 3 + y / 4 + (x * 7 + y * 5) % 23 + band * 9) as u8,
    );
    let mut sizes = Vec::new();
    // The exit code of `compare` is 3 when pixels differ.
    for (options, code) in [
        ("--compression webp --quality 30", 3),
        ("--compression webp", 3),
        ("--compression webp-lossless", 0),
    ] {
        assert_eq!(info(&photo, options)["compression"], "WEBP");
        sizes.push(fs::metadata(&result).unwrap().len());
        let compared = geotiffy().arg("compare").args([&photo, &result]).output();
        assert_eq!(compared.unwrap().status.code(), Some(code), "{options}");
    }
    assert!(sizes[0] < sizes[1], "{sizes:?}");

    let bands = folder.path().join("bands.tif");
    test_files::write_satellite(&bands);
    let about = info(&bands, "--bands 4,2");
    assert_eq!(about["bands"].as_array().unwrap().len(), 2);
    // Band n holds 1000 n plus the column.
    let stats = run(&["stats", "--json"], &result);
    let stats: serde_json::Value = serde_json::from_str(&stdout(&stats)).unwrap();
    assert_eq!(
        (&stats["bands"][0]["lowest"], &stats["bands"][1]["lowest"]),
        (&4000.0.into(), &2000.0.into())
    );

    let square =
        r#"{"type": "Polygon", "coordinates": [[[3, 45], [3.01, 45], [3.01, 44.99], [3, 45]]]}"#;
    let file = folder.path().join("square.json");
    fs::write(&file, square).unwrap();
    let about = info(&path, &format!("--polygons {}", file.display()));
    // A hundredth of a degree of longitude at 45 degrees north is 787 m, in pixels of 10 m.
    let width = about["width"].as_u64().unwrap();
    assert!((75..=85).contains(&width), "{width}");

    for (options, code, reason) in [
        ("--quality 50", 2, "--compression jpeg"),
        ("--tolerance 1", 2, "--compression lerc"),
        ("--compression lerc", 2, "--tolerance"),
        ("--range 1,2", 2, "--fit stretch"),
        ("--fit stretch --numbers uint8 --range 2,1", 2, "lower one"),
        ("--area 1,2,3", 2, "4 numbers"),
        ("--crs wgs84", 2, "a code is a number"),
        ("--crs 999999", 1, "EPSG:999999"),
        ("--numbers uint8", 1, "do not fit"),
        ("--polygons missing.json", 1, "missing.json"),
    ] {
        let output = convert(&path, options);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{options}: {errors}");
        assert!(errors.contains(reason), "{options}: {errors}");
    }
}

#[test]
fn info_and_convert_say_how_accurate_a_change_of_datum_is() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("brazil.tif");
    // SAD69, whose grid is not built in. The figures are those of the EPSG register.
    test_files::write_hills(&path, 4618, (-50.0, -20.0), (0.0001, -0.0001));
    let about: Value = serde_json::from_str(&stdout(&run(&["info", "--json"], &path))).unwrap();
    let centre = &about["placement"]["centre"];
    let grid = json!({ "name": "br_ibge_SAD69_003.tif", "accuracy": 2.0 });
    assert_eq!(
        (&centre["accuracy"], &centre["missing_grid"]),
        (&json!(5.0), &grid)
    );
    let said = "Places can be off by about 5 m. With the correction grid br_ibge_SAD69_003.tif, which this program does not have, it would be about 2 m.";
    assert!(stdout(&run(&["info"], &path)).contains(said));

    let result = folder.path().join("result.tif");
    let convert = |crs: &str| {
        let mut command = geotiffy();
        command.arg("convert").args([&path, &result]);
        let output = command
            .args(["--overwrite", "--crs", crs])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        String::from_utf8(output.stderr)
            .unwrap()
            .trim_end()
            .to_owned()
    };
    assert_eq!(convert("4326"), format!("note: {said}"));
    // Within the same datum.
    assert_eq!(convert("29192"), "");
}

fn unfinished(folder: &Path) -> Option<PathBuf> {
    let mut entries = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    entries.find(|path| path.to_string_lossy().contains("geotiffy-unfinished-"))
}

/// Starts converting a large file over an old result, and returns once the writing has begun.
fn converting(folder: &Path, prepare: fn(&mut Command)) -> Child {
    let (source, result) = (folder.join("large.tif"), folder.join("result.tif"));
    test_files::write_large(&source);
    fs::write(&result, "old").unwrap();
    let mut command = geotiffy();
    command
        .arg("convert")
        .args([&source, &result])
        .arg("--overwrite");
    prepare(&mut command);
    let mut child = command.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while unfinished(folder).is_none() {
        assert!(Instant::now() < deadline, "nothing was written");
        assert_eq!(child.try_wait().unwrap(), None, "ended before writing");
        std::thread::sleep(Duration::from_millis(1));
    }
    child
}

#[test]
fn a_killed_program_leaves_the_old_result_and_the_next_run_works() {
    let folder = tempfile::tempdir().unwrap();
    let mut child = converting(folder.path(), |_| ());
    child.kill().unwrap();
    child.wait().unwrap();
    let result = folder.path().join("result.tif");
    assert_eq!(fs::read(&result).unwrap(), b"old");
    assert!(unfinished(folder.path()).is_some(), "it ended by itself");
    let output = geotiffy()
        .arg("convert")
        .args([&folder.path().join("large.tif"), &result])
        .arg("--overwrite")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn ctrl_c_removes_the_unfinished_file_and_gives_exit_code_130() {
    let folder = tempfile::tempdir().unwrap();
    let child = converting(folder.path(), in_own_group);
    interrupt(&child);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(130));
    assert_eq!(unfinished(folder.path()), None);
    let result = folder.path().join("result.tif");
    assert_eq!(fs::read(result).unwrap(), b"old");
}

#[cfg(unix)]
fn in_own_group(_: &mut Command) {}

#[cfg(unix)]
fn interrupt(child: &Child) {
    // SAFETY: only sends a signal, to the child this test started and has not yet waited for.
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGINT) }, 0);
}

/// Windows sends console events to a group, which must not be the one the tests run in.
#[cfg(windows)]
fn in_own_group(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    command.creation_flags(CREATE_NEW_PROCESS_GROUP);
}

/// Ctrl+Break, which the program treats as Ctrl+C: Windows does not pass Ctrl+C to a single group.
#[cfg(windows)]
fn interrupt(child: &Child) {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
    // SAFETY: only sends an event, to the group of the child this test started and has not yet waited for.
    let sent = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) };
    assert_ne!(sent, 0, "{}", std::io::Error::last_os_error());
}

/// Stands in for a full disk: the system refuses to let any file grow beyond 1 MB.
#[cfg(unix)]
#[test]
fn a_full_disk_is_one_error_line_and_leaves_no_trace() {
    let folder = tempfile::tempdir().unwrap();
    let (source, result) = (
        folder.path().join("large.tif"),
        folder.path().join("result.tif"),
    );
    test_files::write_large(&source);
    fs::write(&result, "old").unwrap();
    let output = Command::new("bash")
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f 1024; exec \"$0\" convert \"$1\" \"$2\" --overwrite",
        ])
        .arg(env!("CARGO_BIN_EXE_geotiffy"))
        .args([&source, &result])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(
        errors.starts_with("error: ") && errors.lines().count() == 1,
        "{errors}"
    );
    assert!(errors.contains("File too large"), "{errors}");
    assert_eq!(unfinished(folder.path()), None);
    assert_eq!(fs::read(&result).unwrap(), b"old");
}

fn size_of_png(file: &Path) -> (u32, u32) {
    let bytes = fs::read(file).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    (number(16), number(20))
}

#[test]
fn picture_draws_a_file_in_the_style_it_is_given_or_that_is_kept_beside_it() {
    let (folder, path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let draw = |result: &str, more: &[&str]| {
        let mut command = geotiffy();
        command.arg("picture").arg(&path).arg(at(result)).args(more);
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    assert_eq!(draw("first.png", &[]), (Some(0), String::new()));
    assert_eq!(size_of_png(&at("first.png")), (300, 200));
    assert_eq!(draw("small.png", &["--size", "30"]).0, Some(0));
    assert_eq!(size_of_png(&at("small.png")), (30, 20));

    let relief = r#"{"geotiffy_style": 1, "show": {"relief": {"band": 1, "light": {"direction": 315, "height": 45, "exaggeration": 1}}}}"#;
    let style = at("relief.style.json");
    fs::write(&style, relief).unwrap();
    let style = style.to_str().unwrap();
    assert_eq!(draw("given.png", &["--style", style]).0, Some(0));
    fs::write(at("sample.tif.style.json"), relief).unwrap();
    assert_eq!(draw("beside.png", &[]).0, Some(0));
    let read = |name: &str| fs::read(at(name)).unwrap();
    assert_ne!(read("given.png"), read("first.png"));
    assert_eq!(read("given.png"), read("beside.png"));

    let (code, errors) = draw("given.png", &[]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists already"), "{errors}");
    assert_eq!(draw("given.png", &["--overwrite"]).0, Some(0));
    assert_eq!(draw("no.png", &["--size", "0"]).0, Some(2));

    fs::write(at("sample.tif.style.json"), "{").unwrap();
    let (code, errors) = draw("no.png", &[]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("sample.tif.style.json"), "{errors}");
    let (code, errors) = draw("no.png", &["--style", "nowhere.json"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("nowhere.json"), "{errors}");
    let other = relief.replace("\"band\": 1", "\"band\": 2");
    fs::write(style, other).unwrap();
    let (code, errors) = draw("no.png", &["--style", style]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("band 2"), "{errors}");
    assert!(!at("no.png").exists());
}

#[test]
fn picture_draws_a_folder_of_a_kml_or_a_kmz_in_the_style_kept_for_it() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let square = |name: &str, west: f64, look: &str| {
        let corners = format!(
            "{west},0 {},0 {},2 {west},2 {west},0",
            west + 1.0,
            west + 1.0
        );
        format!(
            "<Folder><name>{name}</name><Placemark>{look}<Polygon><outerBoundaryIs><LinearRing>\
             <coordinates>{corners}</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark></Folder>"
        )
    };
    let kml = format!(
        "<kml><Document>{}{}</Document></kml>",
        // Green, without an outline, as the file says.
        square(
            "West",
            0.0,
            "<Style><PolyStyle><color>ff00ff00</color><outline>0</outline></PolyStyle></Style>"
        ),
        square("East", 1.0, "")
    );
    fs::write(at("site.kml"), &kml).unwrap();
    test_files::write_zip(&at("site.kmz"), &[("doc.kml", kml.as_bytes())]);
    let style = r##"{"geotiffy_vector_style": 1, "vector": {"colour": "#0000ff", "line_width": 0, "point_size": 0, "fill": 1}}"##;
    for file in ["site.kml", "site.kmz"] {
        fs::write(at(&format!("{file}.East.style.json")), style).unwrap();
    }
    let draw = |arguments: &[&str]| {
        let output = geotiffy()
            .arg("picture")
            .args(arguments)
            .current_dir(folder.path())
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let middle = |name: &str| {
        let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(at(name)).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        let first = ((info.height / 2 * info.width + info.width / 2) * 4) as usize;
        pixels[first..first + 4].to_vec()
    };
    for file in ["site.kml", "site.kmz"] {
        let picture = format!("{file}.png");
        assert_eq!(
            draw(&[file, &picture, "--layer", "East", "--size", "40"]),
            (Some(0), String::new())
        );
        assert_eq!(size_of_png(&at(&picture)), (20, 40));
        assert_eq!(middle(&picture), [0, 0, 255, 255]);
    }
    // Without a style kept for it, a folder is drawn as the file says.
    assert_eq!(
        draw(&["site.kmz", "west.png", "--layer", "West", "--size", "40"]),
        (Some(0), String::new())
    );
    assert_eq!(middle("west.png"), [0, 255, 0, 255]);
    let output = geotiffy()
        .args(["info", "site.kml", "--layer", "West"])
        .current_dir(folder.path())
        .output()
        .unwrap();
    let told = String::from_utf8_lossy(&output.stdout);
    assert!(
        told.contains("Styled        1 with a look of their own"),
        "{told}"
    );
    let (code, errors) = draw(&["site.kml", "no.png"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("it has 2 layers, of which one has to be named: West, East"),
        "{errors}"
    );
}

#[test]
fn picture_draws_the_named_layer_of_a_geopackage_in_the_style_kept_for_it() {
    use test_files::OGRwkbGeometryType::wkbPolygon;
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let half = |name, shape| test_files::PackageLayer {
        name,
        epsg: Some(4326),
        shapes: wkbPolygon,
        features: shape,
    };
    let west = [("POLYGON ((0 0, 1 0, 1 2, 0 2, 0 0))", "west", 1)];
    let east = [("POLYGON ((1 0, 2 0, 2 2, 1 2, 1 0))", "east", 2)];
    test_files::write_geopackage(
        &at("site.gpkg"),
        &[half("west", &west), half("east", &east)],
    );
    test_files::write_geopackage(&at("alone.gpkg"), &[half("west", &west)]);
    let draw = |arguments: &[&str]| {
        let mut command = geotiffy();
        command
            .arg("picture")
            .args(arguments)
            .current_dir(folder.path());
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let style = |colour: &str| {
        format!(
            r##"{{"geotiffy_vector_style": 1, "vector": {{"colour": "{colour}", "line_width": 0, "point_size": 0, "fill": 1}}}}"##
        )
    };
    fs::write(at("site.gpkg.east.style.json"), style("#0000ff")).unwrap();
    fs::write(at("alone.gpkg.west.style.json"), style("#00ff00")).unwrap();
    let middle = |name: &str| {
        let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(at(name)).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        let first = ((info.height / 2 * info.width + info.width / 2) * 4) as usize;
        [
            pixels[first],
            pixels[first + 1],
            pixels[first + 2],
            pixels[first + 3],
        ]
    };

    assert_eq!(
        draw(&["site.gpkg", "east.png", "--layer", "east", "--size", "40"]),
        (Some(0), String::new())
    );
    assert_eq!(size_of_png(&at("east.png")), (20, 40));
    assert_eq!(middle("east.png"), [0, 0, 255, 255]);
    // The other layer has no style of its own, and a file with one layer needs no name.
    assert_eq!(
        draw(&["site.gpkg", "west.png", "--layer", "west", "--size", "40"]).0,
        Some(0)
    );
    assert_ne!(middle("west.png"), [0, 0, 255, 255]);
    assert_eq!(
        draw(&["alone.gpkg", "alone.png", "--size", "40"]),
        (Some(0), String::new())
    );
    assert_eq!(middle("alone.png"), [0, 255, 0, 255]);

    let (code, errors) = draw(&["site.gpkg", "no.png"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("it has 2 layers, of which one has to be named: west, east"),
        "{errors}"
    );
    let (code, errors) = draw(&["site.gpkg", "no.png", "--layer", "north"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("it has no layer north"), "{errors}");
    fs::write(at("points.csv"), "x,y\n1,2\n3,4\n").unwrap();
    let (code, errors) = draw(&["points.csv", "no.png", "--layer", "west"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--layer is for files that hold layers"),
        "{errors}"
    );
    assert!(!at("no.png").exists());
}

#[test]
fn picture_draws_a_vector_file_whole_in_its_own_coordinate_system() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let square = r#"{"type": "FeatureCollection", "features": [{"type": "Feature", "properties": {}, "geometry":
        {"type": "Polygon", "coordinates": [[[3.0, 45.0], [3.03, 45.0], [3.03, 45.02], [3.0, 45.02], [3.0, 45.0]]]}}]}"#;
    fs::write(at("square.geojson"), square).unwrap();
    let outline = [(500.0, 100.0), (700.0, 100.0), (700.0, 200.0)];
    test_files::write_shapefile(&at("nowhere.shp"), &[&outline], None);
    let draw = |arguments: &[&str]| {
        let mut command = geotiffy();
        command
            .arg("picture")
            .args(arguments)
            .current_dir(folder.path());
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    assert_eq!(
        draw(&["square.geojson", "square.png", "--size", "300"]),
        (Some(0), String::new())
    );
    // Three to two, in a margin of 4 pixels that holds the outer half of the outline, and would hold that of points.
    assert_eq!(size_of_png(&at("square.png")), (300, 203));
    // A fill that lets what is below show through, inside an outline that hides more.
    let (width, _, rgba) = pixels(&at("square.png"));
    let opacity = |x: usize, y: usize| rgba[(y * width + x) * 4 + 3];
    let outline = (0..width).map(|x| opacity(x, 100)).max().unwrap();
    assert!(opacity(150, 100) > 0 && outline > opacity(150, 100));
    // The outline is whole: nothing of it lies on the edge of the picture, and it is as strong at the left as anywhere.
    assert_eq!((opacity(0, 100), opacity(299, 100)), (0, 0));
    assert_eq!((2..7).map(|x| opacity(x, 100)).max(), Some(outline));
    assert!(outline > 190, "{outline}");
    // A file that names no coordinate system is drawn by its numbers.
    assert_eq!(
        draw(&["nowhere.shp", "nowhere.png", "--size", "100"]).0,
        Some(0)
    );
    assert_eq!(size_of_png(&at("nowhere.png")), (100, 54));

    // A style that is named, or else the one kept beside the file, says how it looks.
    let look = |colour: &str| {
        format!(
            r#"{{"geotiffy_vector_style": 1, "vector": {{"colour": "{colour}", "line_width": 0, "point_size": 6, "fill": 1}}}}"#
        )
    };
    fs::write(at("blue.style.json"), look("#0000ff")).unwrap();
    let middle = |name: &str| {
        let (width, height, rgba) = pixels(&at(name));
        rgba[(height / 2 * width + width / 2) * 4..][..4].to_vec()
    };
    let styled = ["square.geojson", "blue.png", "--style", "blue.style.json"];
    assert_eq!(draw(&styled), (Some(0), String::new()));
    assert_eq!(middle("blue.png"), [0, 0, 255, 255]);
    fs::write(at("square.geojson.style.json"), look("#00ff00")).unwrap();
    assert_eq!(draw(&["square.geojson", "green.png"]).0, Some(0));
    assert_eq!(middle("green.png"), [0, 255, 0, 255]);
    assert_eq!(
        draw(&[&styled[..1], &["bluer.png"], &styled[2..]].concat()).0,
        Some(0)
    );
    assert_eq!(middle("bluer.png"), [0, 0, 255, 255]);
    // A style can say what is written at each feature: here its height, which a file without heights has none of,
    // and then a column.
    let labelled = |label: &str| {
        look("#0000ff").replace(r#""fill": 1"#, &format!(r#""fill": 1, "label": {label}"#))
    };
    fs::write(
        at("high.style.json"),
        labelled(r##"{"size": 30, "colour": "#ff0000"}"##),
    )
    .unwrap();
    let high = [&styled[..1], &["high.png", "--style", "high.style.json"]].concat();
    assert_eq!(draw(&high), (Some(0), String::new()));
    assert!(pixels(&at("high.png")) == pixels(&at("blue.png")));
    let named = square.replace(r#""properties": {}"#, r#""properties": {"crop": "Rye"}"#);
    fs::write(at("named.geojson"), named).unwrap();
    let by_crop = labelled(r##"{"column": "crop", "size": 30, "colour": "#ff0000"}"##);
    fs::write(at("crop.style.json"), by_crop).unwrap();
    let crop = ["named.geojson", "crop.png", "--style", "crop.style.json"];
    assert_eq!(draw(&crop), (Some(0), String::new()));
    let (width, height, rgba) = pixels(&at("crop.png"));
    let is_red = |pixel: &[u8]| pixel[0] > 200 && pixel[2] < 60 && pixel[3] == 255;
    let red: Vec<usize> = (0..width * height)
        .filter(|at| is_red(&rgba[at * 4..][..4]))
        .collect();
    // The letters are in the middle of the square, and nowhere else.
    assert!(red.len() > 100, "{}", red.len());
    let far = |at: &&usize| {
        (*at % width).abs_diff(width / 2) > 40 || (*at / width).abs_diff(height / 2) > 25
    };
    assert_eq!(red.iter().filter(far).count(), 0);
    // The style is never written over, also under a name that a picture may have, and one that cannot be used is an
    // error that names it.
    fs::write(at("look.png"), look("#0000ff")).unwrap();
    let (code, errors) = draw(&[
        "square.geojson",
        "look.png",
        "--style",
        "look.png",
        "--overwrite",
    ]);
    assert_eq!(code, Some(1), "{errors}");
    assert_eq!(fs::read_to_string(at("look.png")).unwrap(), look("#0000ff"));
    fs::write(at("square.geojson.style.json"), r#"{"geotiffy_style": 1}"#).unwrap();
    let (code, errors) = draw(&["square.geojson", "no.png"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("square.geojson.style.json") && errors.contains("the style of a raster"),
        "{errors}"
    );
    fs::remove_file(at("square.geojson.style.json")).unwrap();
    let (code, errors) = draw(&["square.geojson", "no.png", "--style", "gone.json"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("gone.json"), "{errors}");
    let (code, errors) = draw(&["square.geojson", "square.geojson", "--overwrite"]);
    assert_eq!(code, Some(1), "{errors}");
    assert!(fs::read_to_string(at("square.geojson")).unwrap() == square);
    let (code, errors) = draw(&["gone.geojson", "no.png"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("gone.geojson"), "{errors}");
    let (code, errors) = draw(&["nowhere.shp", "no.png", "--basemap", "openstreetmap"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("coordinate system"), "{errors}");
    assert!(!at("no.png").exists());
}

#[test]
fn picture_of_a_large_file_names_the_command_that_makes_it_sharp() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("survey.tif");
    test_files::write_survey(&path);
    let run = |arguments: &[&str]| {
        let mut command = geotiffy();
        command.args(arguments).current_dir(folder.path());
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(0), "{errors}");
        errors
    };
    let errors = run(&["picture", "survey.tif", "rough.png"]);
    assert!(
        errors.contains("`geotiffy overviews` builds them"),
        "{errors}"
    );
    run(&["overviews", "survey.tif"]);
    assert_eq!(run(&["picture", "survey.tif", "sharp.png"]), "");
}

#[test]
fn picture_draws_a_project_with_the_styles_of_its_layers() {
    let (folder, path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let draw = |source: &Path, result: &str, more: &[&str]| {
        let mut command = geotiffy();
        command
            .arg("picture")
            .arg(source)
            .arg(at(result))
            .args(more);
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let relief = json!({"geotiffy_style": 1, "show": {"relief": {"band": 1, "light": {"direction": 315, "height": 45, "exaggeration": 1}}}});
    fs::write(at("relief.style.json"), relief.to_string()).unwrap();
    let style = at("relief.style.json");
    assert_eq!(
        draw(&path, "file.png", &["--style", style.to_str().unwrap()]).0,
        Some(0)
    );
    let project = json!({
        "geotiffy_project": 1,
        "crs": null,
        "view": null,
        "layers": [{"file": "sample.tif", "name": "Sample", "shown": true, "opacity": 1.0, "style": relief}],
    });
    let file = at("map.GEOTIFFY");
    fs::write(&file, project.to_string()).unwrap();
    assert_eq!(draw(&file, "project.png", &[]), (Some(0), String::new()));
    let read = |name: &str| fs::read(at(name)).unwrap();
    assert_eq!(read("project.png"), read("file.png"));
    // A live layer is worked out from the file of a hidden one.
    let live = json!({
        "geotiffy_project": 4,
        "crs": null,
        "view": null,
        "layers": [
            {"name": "Same", "shown": true, "opacity": 1.0, "style": relief, "live": {"formula": "A", "sources": [{"layer": 2, "name": "Sample"}]}},
            {"file": "sample.tif", "name": "Sample", "shown": false, "opacity": 1.0, "style": relief},
        ],
    });
    let lives = at("live.geotiffy");
    fs::write(&lives, live.to_string()).unwrap();
    assert_eq!(draw(&lives, "live.png", &[]), (Some(0), String::new()));
    assert_eq!(read("live.png"), read("file.png"));
    fs::write(&lives, live.to_string().replace("sample.tif", "gone.tif")).unwrap();
    let (code, errors) = draw(&lives, "no.png", &[]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("gone.tif"), "{errors}");
    let (code, errors) = draw(&file, "sample.tif", &["--overwrite"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("sample.tif"), "{errors}");

    let (code, errors) = draw(&file, "no.png", &["--style", style.to_str().unwrap()]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--style is for a file only"), "{errors}");
    fs::write(&file, "{").unwrap();
    let (code, errors) = draw(&file, "no.png", &[]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("cannot open the project"), "{errors}");
    fs::write(&file, project.to_string().replace("sample.tif", "gone.tif")).unwrap();
    let (code, errors) = draw(&file, "no.png", &[]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("cannot draw") && errors.contains("gone.tif"),
        "{errors}"
    );
    assert!(!at("no.png").exists());
}

#[test]
fn tiles_makes_map_tiles_of_a_file_or_a_project_as_a_folder_or_one_file() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write_hills(
        &at("hills.tif"),
        32617,
        (500_000.0, 4_500_000.0),
        (2.0, -2.0),
    );
    let run = |arguments: &[&str]| {
        let mut command = geotiffy();
        command
            .args(["tiles"])
            .args(arguments)
            .current_dir(folder.path());
        let output = command.output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let (code, text, errors) = run(&["hills.tif", "web", "--levels", "14-16"]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    let last = text.lines().last().unwrap();
    assert!(
        text.starts_with("Level 14: ") && last.contains(" tiles, "),
        "{text}"
    );
    assert!(at("web/14").is_dir() && at("web/16").is_dir() && !at("web/17").exists());

    let (code, text, _) = run(&[
        "hills.tif",
        "web.mbtiles",
        "--levels",
        "15",
        "--format",
        "jpeg",
        "--quality",
        "60",
        "--tile-size",
        "512",
        "--json",
    ]);
    assert_eq!(code, Some(0));
    let made: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (&made["is_folder"], &made["levels"][0]["level"]),
        (&json!(false), &json!(15))
    );
    assert_eq!(made["tiles"], made["levels"][0]["tiles"]);
    assert_eq!(made["bytes"].as_u64().map(|bytes| bytes > 1000), Some(true));
    let bounds = &made["bounds"];
    assert!(
        bounds["west"].as_f64() < Some(-80.99) && bounds["north"].as_f64() > Some(40.64),
        "{made}"
    );
    let info =
        serde_json::from_str::<Value>(&stdout(&self::run(&["info", "--json"], &at("web.mbtiles"))))
            .unwrap();
    assert_eq!(
        (&info["format"], &info["compression"]),
        (&json!("MBTiles"), &json!("JPEG"))
    );
    assert_eq!(info["bands"][0]["block_width"], 512);

    // Of a project, those layers that a theme shows.
    let relief = json!({"geotiffy_style": 1, "show": {"relief": {"band": 1, "light": {"direction": 315, "height": 45, "exaggeration": 1}}}});
    let project = json!({
        "geotiffy_project": 7,
        "crs": null,
        "view": null,
        "layers": [{"file": "hills.tif", "name": "Hills", "shown": false, "opacity": 1.0, "style": relief}],
        "themes": [{"name": "Whole", "layers": [{"layer": 1, "shown": true, "opacity": 1.0}], "groups": []}],
    });
    fs::write(at("map.geotiffy"), project.to_string()).unwrap();
    let (code, _, errors) = run(&["map.geotiffy", "no"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("no layer that tiles can be made of"),
        "{errors}"
    );
    let (code, _, errors) = run(&[
        "map.geotiffy",
        "themed",
        "--theme",
        "Whole",
        "--levels",
        "14-16",
    ]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));

    // A table has to be told where it lies.
    fs::write(at("points.csv"), "x,y\n500100,4499900\n500300,4499700\n").unwrap();
    let (code, _, errors) = run(&["points.csv", "points"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("the map has no coordinate system"),
        "{errors}"
    );
    let (code, _, errors) = run(&["points.csv", "points", "--crs", "32617", "--levels", "16"]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));

    let (code, _, errors) = run(&["hills.tif", "web"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("this folder holds files already"),
        "{errors}"
    );
    for wrong in [
        ["--levels", "a-b"],
        ["--tile-size", "300"],
        ["--quality", "0"],
    ] {
        assert_eq!(
            run(&["hills.tif", "new", wrong[0], wrong[1]]).0,
            Some(2),
            "{wrong:?}"
        );
    }
    assert!(!at("new").exists() && !at("no").exists());
}

#[test]
fn picture_draws_a_map_theme_of_a_project_by_its_name() {
    let (folder, path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let draw = |source: &Path, result: &str, more: &[&str]| {
        let output = (geotiffy()
            .arg("picture")
            .arg(source)
            .arg(at(result))
            .args(more))
        .output()
        .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let relief = json!({"geotiffy_style": 1, "show": {"relief": {"band": 1, "light": {"direction": 315, "height": 45, "exaggeration": 1}}}});
    fs::write(at("relief.style.json"), relief.to_string()).unwrap();
    let style = at("relief.style.json");
    assert_eq!(
        draw(&path, "file.png", &["--style", style.to_str().unwrap()]).0,
        Some(0)
    );
    // Half see-through in the project, and whole in its theme, in a group that the theme shows.
    let project = json!({
        "geotiffy_project": 7,
        "crs": null,
        "view": null,
        "layers": [{"group": {"name": "Ground", "shown": false, "open": true, "layers": [
            {"file": "sample.tif", "name": "Sample", "shown": true, "opacity": 0.5, "style": relief},
        ]}}],
        "themes": [{"name": "Whole", "layers": [{"layer": 1, "shown": true, "opacity": 1.0}], "groups": [{"group": 1, "shown": true}]}],
    });
    let file = at("map.geotiffy");
    fs::write(&file, project.to_string()).unwrap();
    assert_eq!(
        draw(&file, "whole.png", &["--theme", "Whole"]),
        (Some(0), String::new())
    );
    let read = |name: &str| fs::read(at(name)).unwrap();
    assert_eq!(read("whole.png"), read("file.png"));
    let (code, errors) = draw(&file, "no.png", &["--theme", "Sky"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("the project has no map theme called Sky: it has Whole"),
        "{errors}"
    );
    let (code, errors) = draw(&path, "no.png", &["--theme", "Whole"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--theme is for a project only"), "{errors}");
    assert!(!at("no.png").exists());
}

#[test]
fn picture_draws_the_place_of_a_bookmark_of_a_project_by_its_name() {
    let (folder, path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let draw = |source: &Path, result: &str, more: &[&str]| {
        let output = (geotiffy()
            .arg("picture")
            .arg(source)
            .arg(at(result))
            .args(more))
        .output()
        .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let place =
        json!({"west": 500_100.0, "south": 4_982_500.0, "east": 500_400.0, "north": 4_982_700.0});
    let layers = json!([{"file": "sample.tif", "name": "Sample", "shown": true, "opacity": 1.0, "style": {"geotiffy_style": 1, "show": {"ramp": {"band": {"number": 1, "range": "extremes", "within": "file"}, "colours": "viridis"}}}}]);
    let at_place = json!({"geotiffy_project": 1, "crs": null, "view": place, "layers": layers});
    let whole = json!({
        "geotiffy_project": 7,
        "crs": null,
        "view": null,
        "layers": layers,
        "bookmarks": [{"name": "Corner", "view": place}],
    });
    fs::write(at("place.geotiffy"), at_place.to_string()).unwrap();
    fs::write(at("whole.geotiffy"), whole.to_string()).unwrap();
    assert_eq!(
        draw(&at("place.geotiffy"), "place.png", &[]),
        (Some(0), String::new())
    );
    assert_eq!(
        draw(
            &at("whole.geotiffy"),
            "corner.png",
            &["--bookmark", "Corner"]
        ),
        (Some(0), String::new())
    );
    assert_eq!(draw(&at("whole.geotiffy"), "whole.png", &[]).0, Some(0));
    let read = |name: &str| fs::read(at(name)).unwrap();
    assert_eq!(read("corner.png"), read("place.png"));
    assert_ne!(read("corner.png"), read("whole.png"));
    let (code, errors) = draw(&at("whole.geotiffy"), "no.png", &["--bookmark", "Sky"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("the project has no bookmark called Sky: it has Corner"),
        "{errors}"
    );
    let (code, errors) = draw(&path, "no.png", &["--bookmark", "Corner"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--bookmark is for a project only"),
        "{errors}"
    );
    assert!(!at("no.png").exists());
}

#[test]
fn print_writes_the_page_of_a_layout_of_a_project_and_names_what_it_cannot_print() {
    let (folder, _path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let print = |project: &str, result: &str, more: &[&str]| {
        let output = (geotiffy()
            .arg("print")
            .arg(at(project))
            .arg(at(result))
            .args(more))
        .output()
        .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let style = json!({"geotiffy_style": 1, "show": {"ramp": {"band": {"number": 1, "range": "extremes", "within": "file"}, "colours": "viridis"}}});
    let layers = json!([{"file": "sample.tif", "name": "Sample", "shown": true, "opacity": 1.0, "style": style}]);
    let place =
        json!({"west": 500_100.0, "south": 4_982_500.0, "east": 500_400.0, "north": 4_982_700.0});
    // An A5 page with the map at the top and the name of the project's file under it.
    let layout = |name: &str| {
        json!({"name": name, "page": {"paper": "a5"}, "items": [
            {"x": 10.0, "y": 10.0, "width": 128.0, "height": 128.0, "map": {"name": "Map 1", "place": {"area": place}}},
            {"x": 10.0, "y": 150.0, "width": 128.0, "height": 20.0, "text": {"text": "{project}", "size": 20.0}},
        ]})
    };
    let project = |layouts: Vec<Value>| {
        json!({"geotiffy_project": 9, "crs": null, "view": null, "layers": layers, "layouts": layouts})
            .to_string()
    };
    fs::write(at("map.geotiffy"), project(vec![layout("Page")])).unwrap();
    assert_eq!(
        print("map.geotiffy", "page.png", &["--dpi", "72"]),
        (Some(0), String::new())
    );
    assert_eq!(size_of_png(&at("page.png")), (420, 595));
    assert_eq!(print("map.geotiffy", "usual.png", &[]).0, Some(0));
    assert_eq!(size_of_png(&at("usual.png")), (1748, 2480));
    // {project} is the name of the file: the same in another folder, and another for another name.
    fs::create_dir(at("elsewhere")).unwrap();
    fs::copy(at("map.geotiffy"), at("elsewhere/map.geotiffy")).unwrap();
    fs::copy(at("map.geotiffy"), at("other.geotiffy")).unwrap();
    // The layer's file is named from the project's folder.
    fs::copy(at("sample.tif"), at("elsewhere/sample.tif")).unwrap();
    assert_eq!(
        print("elsewhere/map.geotiffy", "moved.png", &["--dpi", "72"]).0,
        Some(0)
    );
    assert_eq!(
        print("other.geotiffy", "other.png", &["--dpi", "72"]).0,
        Some(0)
    );
    let read = |name: &str| fs::read(at(name)).unwrap();
    assert_eq!(read("moved.png"), read("page.png"));
    assert_ne!(read("other.png"), read("page.png"));

    // With several layouts, one is chosen by its name.
    fs::write(
        at("two.geotiffy"),
        project(vec![layout("Page"), layout("Other")]),
    )
    .unwrap();
    let (code, errors) = print("two.geotiffy", "no.png", &[]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("has several layouts: choose one with --layout: Page, Other"),
        "{errors}"
    );
    let (code, errors) = print("two.geotiffy", "no.png", &["--layout", "Sky"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("the project has no layout Sky: it has Page, Other"),
        "{errors}"
    );
    assert_eq!(
        print(
            "two.geotiffy",
            "chosen.png",
            &["--layout", "Other", "--dpi", "72"]
        )
        .0,
        Some(0)
    );
    fs::write(at("none.geotiffy"), project(Vec::new())).unwrap();
    let (code, errors) = print("none.geotiffy", "no.png", &[]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("has no layouts"), "{errors}");
    // A name ending in .pdf makes a PDF, whose map is placed on the earth, with lossless pictures unless JPEG is asked.
    assert_eq!(
        print("map.geotiffy", "page.pdf", &["--dpi", "72"]),
        (Some(0), String::new())
    );
    assert_eq!(
        print(
            "map.geotiffy",
            "small.PDF",
            &["--dpi", "72", "--jpeg", "80"]
        ),
        (Some(0), String::new())
    );
    let contains =
        |bytes: &[u8], what: &str| bytes.windows(what.len()).any(|it| it == what.as_bytes());
    let (lossless, small) = (read("page.pdf"), read("small.PDF"));
    assert!(lossless.starts_with(b"%PDF-") && small.starts_with(b"%PDF-"));
    assert!(contains(&lossless, "/Subtype /GEO") && contains(&small, "/Subtype /GEO"));
    assert!(!contains(&lossless, "DCTDecode") && contains(&small, "DCTDecode"));
    let (code, errors) = print("map.geotiffy", "page.pdf", &["--dpi", "72"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");
    let (code, errors) = print("map.geotiffy", "no.png", &["--jpeg", "80"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--jpeg is only for a PDF"), "{errors}");
    let (code, errors) = print("map.geotiffy", "no.pdf", &["--jpeg", "0"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("0 is not in 1..=100"), "{errors}");
    let (code, errors) = print("map.geotiffy", "no.png", &["--dpi", "601"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("601 is not in 72..=600"), "{errors}");
    // What exists is replaced only when asked.
    let (code, errors) = print("map.geotiffy", "page.png", &["--dpi", "72"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");
    assert_eq!(
        print("map.geotiffy", "page.png", &["--dpi", "72", "--overwrite"]).0,
        Some(0)
    );
    assert!(!at("no.png").exists() && !at("no.pdf").exists());
}

#[test]
fn print_writes_an_atlas_as_one_pdf_or_a_file_of_each_page_and_says_which_files() {
    let (folder, _path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let print = |result: &str, more: &[&str]| {
        let output = (geotiffy()
            .arg("print")
            .arg(at("atlas.geotiffy"))
            .arg(at(result)))
        .args(["--dpi", "72"])
        .args(more)
        .output()
        .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let square = |name: &str, west: f64, south: f64, east: f64, north: f64| {
        json!({"type": "Feature", "properties": {"name": name}, "geometry": {"type": "Polygon", "coordinates": [[
            [west, south], [east, south], [east, north], [west, north], [west, south]
        ]]}})
    };
    let sites = json!({"type": "FeatureCollection",
    "crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}},
    "features": [
        square("South", 500_300.0, 4_982_520.0, 500_380.0, 4_982_580.0),
        square("North", 500_150.0, 4_982_600.0, 500_250.0, 4_982_680.0),
    ]});
    fs::write(at("sites.geojson"), sites.to_string()).unwrap();
    let style = json!({"geotiffy_style": 1, "show": {"ramp": {"band": {"number": 1, "range": "extremes", "within": "file"}, "colours": "viridis"}}});
    let layers = json!([
        {"file": "sample.tif", "name": "Sample", "shown": true, "opacity": 1.0, "style": style},
        {"file": "sites.geojson", "name": "Sites", "shown": true, "opacity": 1.0,
            "vector": {"colour": "#0000ff", "line_width": 1, "point_size": 6, "fill": 0.5}},
    ]);
    let place =
        json!({"west": 500_100.0, "south": 4_982_500.0, "east": 500_400.0, "north": 4_982_700.0});
    let layout = json!({"name": "Sites", "page": {"paper": "a5"}, "atlas": {"layer": 2, "order": "name"}, "items": [
        {"x": 10.0, "y": 10.0, "width": 128.0, "height": 128.0, "map": {"name": "Map 1", "place": {"area": place}, "follows": 10.0}},
        {"x": 10.0, "y": 150.0, "width": 128.0, "height": 20.0, "text": {"text": "{feature.name}", "size": 20.0}},
    ]});
    let project = json!({"geotiffy_project": 9, "crs": null, "view": null, "layers": layers, "layouts": [layout]});
    fs::write(at("atlas.geotiffy"), project.to_string()).unwrap();
    // One PDF of all the pages says nothing.
    let (code, out, errors) = print("atlas.pdf", &[]);
    assert_eq!((code, out.as_str()), (Some(0), ""), "{errors}");
    let pdf = fs::read(at("atlas.pdf")).unwrap();
    assert!(pdf.windows(8).any(|it| it == b"/Count 2"));
    // A file of each page, in the order of the pages, says which.
    let lines = |out: &str| -> Vec<String> { out.lines().map(str::to_owned).collect() };
    let (code, out, errors) = print("{feature.name}.png", &[]);
    assert_eq!(code, Some(0), "{errors}");
    let named = |name: &str| at(name).display().to_string();
    assert_eq!(lines(&out), [named("North.png"), named("South.png")]);
    assert_eq!(size_of_png(&at("North.png")), (420, 595));
    let (code, out, errors) = print("{page} of {pages}.pdf", &["--page", "2"]);
    assert_eq!(code, Some(0), "{errors}");
    assert_eq!(lines(&out), [named("2 of 2.pdf")]);
    // That nobody reads which is no failure.
    let mut child = (geotiffy().arg("print").arg(at("atlas.geotiffy")))
        .arg(at("{page}.png"))
        .args(["--dpi", "72"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    assert_eq!(child.wait().unwrap().code(), Some(0));
    assert!(at("2.png").exists());
    let (code, _, errors) = print("no.png", &[]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains(
            "its atlas has 2 pages, and a PNG picture holds one: put {page} in the name of the file"
        ),
        "{errors}"
    );
    let (code, _, errors) = print("no.pdf", &["--page", "3"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("its atlas has 2 pages, and no page 3"),
        "{errors}"
    );
    let (code, _, errors) = print("no.pdf", &["--page", "0"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("0 is not in 1.."), "{errors}");
    assert!(!at("no.png").exists() && !at("no.pdf").exists());
}

#[test]
fn picture_and_print_draw_a_view_of_a_project_in_3d_as_it_was_kept_and_a_bookmark_kept_in_3d_with_its_camera()
 {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write_hills(
        &at("hills.tif"),
        32631,
        (500_000.0, 4_983_000.0),
        (10.0, -10.0),
    );
    let draw = |source: &Path, result: &str, more: &[&str]| {
        let output = (geotiffy().arg("picture").arg(source).arg(at(result)))
            .args(["--size", "300"])
            .args(more)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let camera = |heading: f64| json!({"target": [501_500.0, 4_982_000.0], "height": 0.0, "heading": heading, "tilt": 60.0, "distance": 4000.0});
    let mut scene = camera(0.0);
    scene["layer"] = 1.into();
    scene["exaggeration"] = 1.0.into();
    scene["light"] = true.into();
    let project = json!({
        "geotiffy_project": 7,
        "crs": null,
        "view": {"west": 500_000.0, "south": 4_981_000.0, "east": 503_000.0, "north": 4_983_000.0},
        "layers": [{"file": "hills.tif", "name": "Hills", "shown": true, "opacity": 1.0, "style": {"geotiffy_style": 1, "show": {"ramp": {"band": {"number": 1, "range": "extremes", "within": "file"}, "colours": "viridis"}}}}],
        "scene": scene,
        "bookmarks": [{"name": "East", "view": {"west": 501_000.0, "south": 4_981_500.0, "east": 502_000.0, "north": 4_982_500.0},
            "camera": camera(90.0)}],
    });
    let file = at("hills.geotiffy");
    fs::write(&file, project.to_string()).unwrap();
    // Three wide for two high, the hills in the middle and around them see-through.
    assert_eq!(
        draw(&file, "view.png", &["--view", "1"]),
        (Some(0), String::new())
    );
    let (width, height, rgba) = pixels(&at("view.png"));
    assert_eq!((width, height), (300, 200));
    let pixel = |x: usize, y: usize| &rgba[(y * width + x) * 4..][..4];
    assert_eq!(pixel(150, 100)[3], 255);
    assert_eq!(pixel(2, 2), [0, 0, 0, 0]);
    // From above without the view, and from the east at the bookmark, over the heights of the view.
    assert_eq!(draw(&file, "above.png", &[]).0, Some(0));
    let (_, _, above) = pixels(&at("above.png"));
    assert_eq!(above[3], 255, "the raster reaches the corner");
    assert_eq!(
        draw(&file, "east.png", &["--bookmark", "East"]),
        (Some(0), String::new())
    );
    assert_eq!(
        draw(
            &file,
            "east-view.png",
            &["--view", "1", "--bookmark", "East"]
        )
        .0,
        Some(0)
    );
    let read = |name: &str| fs::read(at(name)).unwrap();
    assert_ne!(read("east.png"), read("view.png"));
    assert_eq!(read("east.png"), read("east-view.png"));
    let (_, _, east) = pixels(&at("east.png"));
    assert_eq!(east[..4], [0, 0, 0, 0], "in 3D, with the sky see-through");
    // Decorations are for maps from above.
    let (code, errors) = draw(&file, "titled.png", &["--view", "1", "--title", "Hills"]);
    assert_eq!(code, Some(0));
    assert!(
        errors.contains("decorations are drawn on maps seen from above, and not in 3D"),
        "{errors}"
    );
    // What it does not have.
    let (code, errors) = draw(&file, "no.png", &["--view", "2"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("the project has one view, and no view 2"),
        "{errors}"
    );
    let (code, errors) = draw(&at("hills.tif"), "no.png", &["--view", "1"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--view is for a project only"), "{errors}");
    let (code, _) = draw(&file, "no.png", &["--view", "3"]);
    assert_eq!(code, Some(2));
    assert!(!at("no.png").exists());

    // Printed on a page that the map of the view fills, 300 by 200 pixels at 72 dots per inch: the same, on white paper.
    let (width_mm, height_mm) = (300.0 * 25.4 / 72.0, 200.0 * 25.4 / 72.0);
    let mut with_layout = project.clone();
    with_layout["geotiffy_project"] = 9.into();
    with_layout["layouts"] = json!([{"name": "Page", "page": {"paper": {"own": {"width": width_mm, "height": height_mm}}},
        "items": [{"x": 0.0, "y": 0.0, "width": width_mm, "height": height_mm, "map": {"name": "Map 1", "place": {"view": 1}}}]}]);
    fs::write(&file, with_layout.to_string()).unwrap();
    let output = (geotiffy().arg("print").arg(&file).arg(at("page.png")))
        .args(["--dpi", "72"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let (_, _, printed) = pixels(&at("page.png"));
    let (_, _, view) = pixels(&at("view.png"));
    let differing = (printed.chunks(4).zip(view.chunks(4)))
        .filter(|(page, view)| {
            view[3] == 255 && page.iter().zip(*view).any(|(a, b)| a.abs_diff(*b) > 2)
        })
        .count();
    assert_eq!(differing, 0);
    assert_eq!(
        printed[..4],
        [255, 255, 255, 255],
        "the paper where the sky is"
    );
}

#[test]
fn picture_draws_decorations_asked_for_or_kept_in_a_project_and_refuses_ones_that_make_no_sense() {
    let (folder, path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let draw = |source: &Path, result: &str, more: &[&str]| {
        let output = (geotiffy()
            .arg("picture")
            .arg(source)
            .arg(at(result))
            .args(more))
        .output()
        .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let asked = [
        "--scale-bar=imperial",
        "--north-arrow",
        "--grid=degrees",
        "--title",
        "Sample",
        "--note",
        "Made by a test",
    ];
    assert_eq!(draw(&path, "plain.png", &[]), (Some(0), String::new()));
    assert_eq!(draw(&path, "asked.png", &asked), (Some(0), String::new()));
    let read = |name: &str| fs::read(at(name)).unwrap();
    assert_ne!(read("plain.png"), read("asked.png"));
    // The same, kept in a project: the options add to what it keeps, or take the place of it.
    let layers = json!([{"file": "sample.tif", "name": "Sample", "shown": true, "opacity": 1.0, "style": {"geotiffy_style": 1, "show": {"ramp": {"band": {"number": 1, "range": "extremes", "within": "file"}, "colours": "viridis"}}}}]);
    let project = |decorations: Value| json!({"geotiffy_project": 8, "crs": null, "view": null, "layers": layers, "decorations": decorations});
    let kept = json!({
        "scale_bar": {"units": "imperial", "place": "bottom-left"},
        "north_arrow": {"north": "true", "place": "top-right"},
        "grid": {"epsg": 4326},
        "title": {"text": "Sample", "place": "top"},
        "note": {"text": "Made by a test", "place": "bottom-left"},
    });
    fs::write(at("kept.geotiffy"), project(kept).to_string()).unwrap();
    fs::write(at("bare.geotiffy"), project(json!({})).to_string()).unwrap();
    let other = json!({"scale_bar": {"units": "nautical", "place": "top-left"}});
    fs::write(at("other.geotiffy"), project(other).to_string()).unwrap();
    assert_eq!(
        draw(&at("kept.geotiffy"), "kept.png", &[]),
        (Some(0), String::new())
    );
    assert_eq!(
        draw(&at("bare.geotiffy"), "bare.png", &asked),
        (Some(0), String::new())
    );
    assert_eq!(
        draw(&at("other.geotiffy"), "other.png", &asked),
        (Some(0), String::new())
    );
    assert_eq!(read("kept.png"), read("bare.png"));
    assert_eq!(read("kept.png"), read("other.png"));
    // What could not be drawn as asked is said.
    let (code, errors) = draw(
        &path,
        "fine.png",
        &["--grid=32631", "--grid-spacing", "0.001"],
    );
    assert_eq!(code, Some(0));
    assert!(errors.contains("note: the grid is drawn every"), "{errors}");
    for (more, expected) in [
        (
            &["--scale-bar=furlongs"][..],
            "--scale-bar takes metric, imperial or nautical, and not furlongs",
        ),
        (
            &["--north-arrow=magnetic"],
            "--north-arrow takes true or grid, and not magnetic",
        ),
        (
            &["--grid=elsewhere"],
            "--grid takes map, degrees or an EPSG code, and not elsewhere",
        ),
        (
            &["--grid", "--grid-spacing", "0"],
            "--grid-spacing must be a number above 0",
        ),
        (&["--grid-spacing", "5"], "--grid"),
        (
            &["--title", &"a".repeat(501)],
            "the title is longer than 500 characters",
        ),
    ] {
        let (code, errors) = draw(&path, "no.png", more);
        assert_eq!(
            code,
            Some(if more == ["--grid-spacing", "5"] {
                2
            } else {
                1
            }),
            "{more:?}"
        );
        assert!(errors.contains(expected), "{more:?}: {errors}");
    }
    assert!(!at("no.png").exists());
}

#[test]
fn merge_stack_fill_and_overviews_make_what_they_say() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let info = |name: &str| -> Value {
        let mut command = geotiffy();
        let output = command
            .args(["info", &at(name), "--json"])
            .output()
            .unwrap();
        serde_json::from_str(&stdout(&output)).unwrap()
    };
    let (left, right) = (at("left.tif"), at("right.tif"));
    test_files::write_hills(
        Path::new(&left),
        32631,
        (500_000.0, 4_983_000.0),
        (10.0, -10.0),
    );
    test_files::write_hills(
        Path::new(&right),
        32631,
        (503_050.0, 4_983_000.0),
        (10.0, -10.0),
    );

    let (merged, stacked, filled) = (at("merged.tif"), at("stacked.tif"), at("filled.tif"));
    assert_eq!(
        run(&["merge", &left, &right, &merged]),
        (Some(0), String::new())
    );
    assert_eq!(
        (&info("merged.tif")["width"], &info("merged.tif")["height"]),
        (&json!(605), &json!(200))
    );
    let stack = ["stack", &left, &right, &stacked, "--compression", "zstd"];
    assert_eq!(run(&stack), (Some(0), String::new()));
    assert_eq!(info("stacked.tif")["bands"].as_array().unwrap().len(), 2);
    assert_eq!(info("stacked.tif")["compression"], "ZSTD");

    // Between the two lies a gap of 5 pixels.
    let pixels_with_data = |name: &str| {
        let mut command = geotiffy();
        let output = command
            .args(["stats", &at(name), "--json"])
            .output()
            .unwrap();
        let stats: Value = serde_json::from_str(&stdout(&output)).unwrap();
        stats["bands"][0]["pixels_with_data"].as_u64().unwrap()
    };
    assert_eq!(pixels_with_data("merged.tif"), 600 * 200);
    assert_eq!(
        run(&["fill", &merged, &filled, "--distance", "1"]),
        (Some(0), String::new())
    );
    assert_eq!(pixels_with_data("filled.tif"), 602 * 200);
    assert_eq!(run(&["fill", &merged, &filled, "--overwrite"]).0, Some(0));
    assert_eq!(pixels_with_data("filled.tif"), 605 * 200);
    let plain = fs::read(&filled).unwrap();
    let smooth = run(&["fill", &merged, &filled, "--overwrite", "--smooth", "3"]);
    assert_eq!(smooth, (Some(0), String::new()));
    assert_eq!(pixels_with_data("filled.tif"), 605 * 200);
    assert!(fs::read(&filled).unwrap() != plain);
    let (code, errors) = run(&["fill", &merged, &filled, "--overwrite", "--smooth", "0"]);
    assert!(
        code == Some(1) && errors.contains("from 1 to 50"),
        "{errors}"
    );

    assert_eq!(run(&["overviews", &merged]), (Some(0), String::new()));
    assert_eq!(info("merged.tif")["bands"][0]["overviews"], 1);
    let (code, errors) = run(&["overviews", &merged]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists already"), "{errors}");
    assert_eq!(run(&["overviews", &merged, "--overwrite"]).0, Some(0));

    // Without a name for the result, the last source would be taken for it.
    let (code, errors) = run(&["merge", &left, &right, &merged]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists already"), "{errors}");
    assert_eq!(run(&["merge", &left, &at("new.tif")]).0, Some(2));
    let (code, errors) = run(&["stack", &left, &at("nowhere.tif"), &at("new.tif")]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("nowhere.tif"), "{errors}");
    assert!(!Path::new(&at("new.tif")).exists());
}

#[test]
fn index_works_out_the_formula_of_the_bands_it_finds_or_is_given() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let read = |name: &str| {
        let mut command = geotiffy();
        let output = command
            .args(["stats", &at(name), "--json"])
            .output()
            .unwrap();
        let stats: Value = serde_json::from_slice(&output.stdout).unwrap();
        stats["bands"][0].clone()
    };
    // Red and near infrared say what they are by their role, and the others by nothing.
    let spectral = |role| test_files::Spectral {
        role,
        ..Default::default()
    };
    let bands = [
        spectral(None),
        spectral(Some(3)),
        test_files::Spectral {
            wavelength: Some(0.842),
            ..spectral(Some(20))
        },
    ];
    test_files::write_spectral(Path::new(&at("drone.tif")), &bands);
    let drone = at("drone.tif");

    let output = geotiffy()
        .args(["info", "--json", &drone])
        .output()
        .unwrap();
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    let said = |band: usize| {
        (
            found["bands"][band]["role"].clone(),
            found["bands"][band]["wavelength"].clone(),
        )
    };
    assert_eq!(said(1), (json!("Red"), json!(null)));
    assert_eq!(said(2), (json!("NIR"), json!(0.842)));

    let (code, errors) = run(&["index", "NDVI", &drone, &at("ndvi.tif")]);
    assert_eq!(code, Some(0), "{errors}");
    assert_eq!(
        errors,
        "NDVI: near infrared from band 3 of drone, red from band 2 of drone\n"
    );
    let formula = "(A@3 - A@2) / (A@3 + A@2)";
    assert_eq!(
        run(&["calculate", formula, &drone, &at("same.tif")]).0,
        Some(0)
    );
    assert_eq!(read("ndvi.tif"), read("same.tif"));
    assert!(read("ndvi.tif")["mean"].as_f64().is_some());

    // A band that says nothing is given, in either way.
    for given in ["green=1", "green=A@1"] {
        let arguments = [
            "index",
            "ndwi",
            &drone,
            &at("ndwi.tif"),
            "--band",
            given,
            "--overwrite",
        ];
        assert_eq!(run(&arguments).0, Some(0), "{given}");
    }
    let (code, errors) = run(&["index", "ndwi", &drone, &at("no.tif")]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("no band says that it is green: say which one is, with --band"),
        "{errors}"
    );

    // Whole numbers are no reflectance for SAVI, until a factor makes them so.
    test_files::write_satellite(Path::new(&at("satellite.tif")));
    let savi = [
        "index",
        "savi",
        &at("satellite.tif"),
        &at("savi.tif"),
        "--band",
        "nir=4",
        "--band",
        "red=3",
    ];
    let (code, errors) = run(&savi);
    assert_eq!(code, Some(1));
    assert!(errors.contains("SAVI supposes reflectance"), "{errors}");
    assert_eq!(
        run(&[&savi[..], &["--reflectance", "0.0001"]].concat()).0,
        Some(0)
    );
    assert!(!Path::new(&at("no.tif")).exists());

    for wrong in [
        &["index", "ndxi", &drone, &at("no.tif")][..],
        &[
            "index",
            "ndvi",
            &drone,
            &at("no.tif"),
            "--band",
            "infrared=3",
        ],
        &["index", "ndvi", &drone, &at("no.tif"), "--band", "nir"],
        &["index", "ndvi", &at("no.tif")],
    ] {
        assert_eq!(run(wrong).0, Some(2), "{wrong:?}");
    }
}

#[test]
fn calculate_reclassify_and_sieve_make_what_they_say() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let done = (Some(0), String::new());
    // The values of a file and how many pixels have them.
    let counted = |name: &str| {
        let mut command = geotiffy();
        let output = command
            .args(["stats", &at(name), "--values", "--json"])
            .output()
            .unwrap();
        let stats: Value = serde_json::from_slice(&output.stdout).unwrap();
        let values = stats["bands"][0]["values"].as_array().unwrap().clone();
        let pair = |it: &Value| {
            (
                it["value"].as_f64().unwrap(),
                it["pixels"].as_u64().unwrap(),
            )
        };
        values.iter().map(pair).collect::<Vec<_>>()
    };
    let (a, b) = (at("dsm.tif"), at("dtm.tif"));
    test_files::write_numbers(Path::new(&a), (4, 1), &[5.0_f32, 6.0, 7.0, 8.0]);
    test_files::write_numbers(Path::new(&b), (4, 1), &[1.0_f32, 1.0, 1.0, 9.0]);

    for (formula, expected) in [
        ("A - B", [(-1.0, 1), (4.0, 1), (5.0, 1), (6.0, 1)]),
        (
            "-dsm + \"dtm@1\"",
            [(-6.0, 1), (-5.0, 1), (-4.0, 1), (1.0, 1)],
        ),
    ] {
        let arguments = ["calculate", formula, &a, &b, &at("new.tif"), "--overwrite"];
        assert_eq!(run(&arguments), done);
        assert_eq!(counted("new.tif"), expected);
    }
    let arguments = ["calculate", "A > B", &a, &b, &at("mask.tif")];
    assert_eq!(run(&arguments), done);
    assert_eq!(counted("mask.tif"), [(0.0, 1), (1.0, 3)]);
    let (code, errors) = run(&["calculate", "A + ", &a, &at("no.tif")]);
    let expected =
        "error: the formula is wrong at character 5: a value is missing before the end\n";
    assert_eq!((code, errors.as_str()), (Some(1), expected));
    let (code, errors) = run(&["calculate", "A - B", &a, &at("no.tif")]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("no file is called B"), "{errors}");

    let new = at("classes.tif");
    let reclassify = ["reclassify", &a, &new, "--overwrite"];
    let with = |more: &[&str]| run(&[&reclassify[..], more].concat());
    assert_eq!(with(&["--row", ",6,-1", "--row", "6,7,2"]), done);
    assert_eq!(
        counted("classes.tif"),
        [(-1.0, 1), (2.0, 1), (7.0, 1), (8.0, 1)]
    );
    let rows = ["--row", "7,,nodata", "--row", "5,5,1", "--others", "nodata"];
    assert_eq!(with(&rows), done);
    assert_eq!(counted("classes.tif"), [(1.0, 1)]);
    let table = at("table.csv");
    fs::write(&table, "from,to,new\n0,7,1\n7,9,2\n").unwrap();
    assert_eq!(with(&["--table", &table]), done);
    assert_eq!(counted("classes.tif"), [(1.0, 2), (2.0, 2)]);
    // One way to say it, and only one.
    for wrong in [
        &[][..],
        &["--row", "1,2,3", "--table", &table],
        &["--row", "a,b,c"],
    ] {
        assert_eq!(with(wrong).0, Some(2), "{wrong:?}");
    }
    let (code, errors) = with(&["--row", "0,9,1", "--row", "5,6,2"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("rows 1 and 2"), "{errors}");

    let codes = at("codes.tif");
    test_files::write_codes(Path::new(&codes), 60, 10);
    let sieved = at("sieved.tif");
    assert_eq!(run(&["sieve", &codes, &sieved, "--smallest", "5"]), done);
    assert_eq!(counted("codes.tif"), [(10.0, 309), (30.0, 290), (77.0, 1)]);
    assert_eq!(counted("sieved.tif"), [(10.0, 310), (30.0, 290)]);
    assert_eq!(run(&["sieve", &codes, &at("no.tif")]).0, Some(2));
    assert!(!Path::new(&at("no.tif")).exists());
}

#[test]
fn calculate_puts_statistics_on_the_pixels_of_another_file() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let corner = (500_000.0, 4_983_000.0);
    let (survey, grid) = (at("survey.tif"), at("grid.tif"));
    test_files::write_bytes(Path::new(&survey), (4, 2, 1), corner, 10.0, |_, _, _| 10);
    // Half the size, and reaching 10 m beyond the survey on the east.
    test_files::write_bytes(Path::new(&grid), (10, 4, 1), corner, 5.0, |_, _, _| 0);

    let calculate = ["calculate", "mean(A, A * 3)", &survey, &at("mean.tif")];
    let (code, errors) = run(&[&calculate[..], &["--like", &grid]].concat());
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    let output = run_json(&["info", "--json", &at("mean.tif")]);
    assert_eq!(
        (&output["width"], &output["height"]),
        (&10.into(), &4.into())
    );
    let output = run_json(&["stats", "--values", "--json", &at("mean.tif")]);
    // The pixels beyond the survey have no data.
    let values = output["bands"][0]["values"].as_array().unwrap();
    let pair = |it: &Value| (it["value"].as_f64(), it["pixels"].as_u64());
    let values: Vec<_> = values.iter().map(pair).collect();
    assert_eq!(values, [(Some(20.0), Some(32))], "{output}");

    // Another grid or none.
    let (code, _) = run(&[&calculate[..], &["--like", &grid, "--pixel-size", "5"]].concat());
    assert_eq!(code, Some(2));
    let (code, errors) = run(&[&calculate[..], &["--like", &at("missing.tif")]].concat());
    assert_eq!(code, Some(1));
    assert!(errors.contains("missing.tif"), "{errors}");
}

#[test]
fn polygons_are_drawn_around_values_and_small_ones_left_out() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    // Two halves, and a speck of one pixel.
    let codes = at("codes.tif");
    test_files::write_codes(Path::new(&codes), 60, 10);
    let count = |name: &str| run_json(&["info", "--json", &at(name)])["polygons"].clone();

    assert_eq!(
        run(&["polygons", &codes, &at("all.shp")]),
        (Some(0), String::new())
    );
    let all = count("all.shp").as_u64().unwrap();
    assert!(all >= 3, "{all}");
    let (code, errors) = run(&["polygons", &codes, &at("large.shp"), "--smallest", "2"]);
    assert_eq!(
        (code, errors.as_str()),
        (Some(0), "note: 1 polygon of fewer than 2 pixels left out\n")
    );
    assert_eq!(count("large.shp"), all - 1);

    let (code, errors) = run(&["polygons", &codes, &at("no.gpkg"), "--most", "2"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains(&format!("it would make {all} polygons, and at most 2")),
        "{errors}"
    );
    let (code, errors) = run(&["polygons", &codes, &at("no.dxf")]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("GeoJSON, a Shapefile or a GeoPackage"),
        "{errors}"
    );
    assert_eq!(
        run(&["polygons", &codes, &at("no.gpkg"), "--like", &codes]).0,
        Some(2)
    );
    assert!(!Path::new(&at("no.gpkg")).exists());
}

#[test]
fn lineup_finds_how_a_survey_is_shifted_and_writes_a_copy_moved_back() {
    use test_files::{GROUND_CORNER as CORNER, write_ground};
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let (before, after) = (at("before.tif"), at("after.tif"));
    let corner = (CORNER.0 + 30.0, CORNER.1 + 270.0);
    write_ground(
        Path::new(&before),
        corner,
        1.0,
        (240, 240),
        (0.0, 0.0),
        |_, _| 0.0,
    );
    // Taken 2 m further west and 1 m further north than it says, and 0.8 m too high.
    write_ground(
        Path::new(&after),
        corner,
        1.0,
        (240, 240),
        (-2.0, 1.0),
        |_, _| 0.8,
    );
    let near = |value: &Value, wanted: f64| (value.as_f64().unwrap() - wanted).abs() < 0.05;

    let found = run_json(&["lineup", &after, &before, "--json"]);
    let moved = &found["moved"];
    assert!(
        near(&moved["east"], 2.0) && near(&moved["north"], -1.0),
        "{found}"
    );
    assert!(
        near(&moved["across"], 2.0) && near(&moved["down"], 1.0),
        "{found}"
    );
    assert_eq!(moved["unit"], "metre");
    assert!(found["agreeing"].as_u64().unwrap() >= 3, "{found}");
    assert!(found["agreeing"].as_u64() <= found["samples"].as_u64());
    assert!(found["result"].is_null() && found["higher_by"].is_null());
    let output = geotiffy()
        .args(["lineup", &after, &before])
        .output()
        .unwrap();
    let text = stdout(&output);
    assert!(
        text.starts_with("To be moved 2.0") && text.contains(" m east and 1.0"),
        "{text}"
    );
    assert!(
        text.contains(" m south: 2.00 pixels across and 1.00 down, on which "),
        "{text}"
    );

    let road = [
        (CORNER.0 + 50.0, CORNER.1 + 60.0),
        (CORNER.0 + 110.0, CORNER.1 + 60.0),
        (CORNER.0 + 110.0, CORNER.1 + 80.0),
        (CORNER.0 + 50.0, CORNER.1 + 80.0),
    ];
    let roads = at("roads.shp");
    test_files::write_shapefile(Path::new(&roads), &[&road], Some(32631));
    let copy = at("copy.tif");
    let written = run_json(&[
        "lineup",
        &after,
        &before,
        &copy,
        "--unchanged",
        &roads,
        "--json",
        "--compression",
        "zstd",
    ]);
    assert!(near(&written["higher_by"], 0.8), "{written}");
    assert!(
        written["unchanged_pixels"].as_u64().unwrap() > 1000,
        "{written}"
    );
    let info = run_json(&["info", "--json", &copy]);
    assert_eq!(info["compression"], "ZSTD", "{info}");
    let output = geotiffy()
        .args([
            "lineup",
            &after,
            &before,
            &copy,
            "--unchanged",
            &roads,
            "--overwrite",
        ])
        .output()
        .unwrap();
    let text = stdout(&output);
    assert!(
        text.starts_with("Moved ") && text.contains("\nLowered by 0.8"),
        "{text}"
    );
    assert!(text.ends_with(" pixels of unchanged ground.\n"), "{text}");

    let code = |arguments: &[&str]| geotiffy().args(arguments).output().unwrap().status.code();
    assert_eq!(
        code(&["lineup", &after, &before, "--unchanged", &roads]),
        Some(2)
    );
    assert_eq!(
        code(&["lineup", &after, &before, &at("no.tif"), "--crs", "4326"]),
        Some(2)
    );
    let output = geotiffy()
        .args(["lineup", &after, &before, "--farthest", "1000"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        errors.contains("it can look at most 256 pixels far"),
        "{errors}"
    );
    assert!(!Path::new(&at("no.tif")).exists());
}

#[test]
fn change_sums_cut_and_fill_numbers_its_areas_and_warns_when_the_surveys_are_shifted() {
    use test_files::{GROUND_CORNER as CORNER, write_ground};
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let (before, after, shifted) = (at("before.tif"), at("after.tif"), at("shifted.tif"));
    let corner = (CORNER.0 + 30.0, CORNER.1 + 270.0);
    write_ground(
        Path::new(&before),
        corner,
        1.0,
        (200, 200),
        (0.0, 0.0),
        |_, _| 0.0,
    );
    // A heap of 2 m on 20 by 20 m, and a pit of 1 m on 10 by 10.
    let change = |x: f64, y: f64| match (x, y) {
        (100.0..120.0, 150.0..170.0) => 2.0,
        (60.0..70.0, 200.0..210.0) => -1.0,
        _ => 0.0,
    };
    write_ground(
        Path::new(&after),
        corner,
        1.0,
        (200, 200),
        (0.0, 0.0),
        change,
    );
    write_ground(
        Path::new(&shifted),
        corner,
        1.0,
        (200, 200),
        (1.5, 0.0),
        change,
    );
    let near = |value: &Value, wanted: f64, within: f64| {
        (value.as_f64().unwrap() - wanted).abs() <= within
    };

    let output = geotiffy()
        .args(["change", &before, &after, "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    // Areas on the ground differ from those on the map by a little.
    assert!(
        near(&found["fill"], 800.0, 2.0) && near(&found["cut"], 100.0, 0.5),
        "{found}"
    );
    assert!(near(&found["fill_area"], 400.0, 1.0) && near(&found["largest_cut"], 1.0, 1e-4));
    assert!(near(&found["net"], 700.0, 2.0), "{found}");
    assert_eq!(found["unit"], Value::Null);
    assert!(found["in_metres"].as_bool().unwrap());
    assert!(
        found["shift"].is_null() && found["areas"].is_null(),
        "{found}"
    );

    let areas = at("areas.gpkg");
    let found = run_json(&[
        "change",
        &before,
        &after,
        "--areas",
        &areas,
        "--ignore-below",
        "0.1",
        "--json",
    ]);
    let list = found["areas"]["list"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{found}");
    assert_eq!(
        (&list[0]["number"], &list[0]["change"]),
        (&json!(1), &json!("fill"))
    );
    assert_eq!(
        (&list[1]["change"], &list[1]["pixels"]),
        (&json!("cut"), &json!(100))
    );
    assert!(near(&list[0]["west"], CORNER.0 + 100.0, 1e-6), "{found}");
    let written = test_files::read_changed_areas(Path::new(&areas));
    assert_eq!(written.len(), 2);
    assert!(near(&list[1]["volume"], written[1].volume, 1e-9));
    let output = geotiffy()
        .args([
            "change",
            &before,
            &after,
            "--areas",
            &areas,
            "--smallest",
            "200",
            "--overwrite",
        ])
        .output()
        .unwrap();
    let text = stdout(&output);
    assert!(text.starts_with("Cut                   100.0"), "{text}");
    assert!(text.contains("\nFill                  80"), "{text}");
    assert!(
        text.contains(&format!("1 area of cut and fill in {areas}, without 1 area of fewer than 200 pixels, which hold 100.0")),
        "{text}"
    );

    let output = geotiffy()
        .args(["change", &before, &shifted, "--json"])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        errors.starts_with("note: the surveys look shifted. To be moved 1."),
        "{errors}"
    );
    assert!(
        errors.contains("line them up first, with geotiffy lineup"),
        "{errors}"
    );
    let found: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(near(&found["shift"]["east"], -1.5, 0.1), "{found}");
    assert!(near(&found["shift"]["across"], -1.5, 0.1), "{found}");

    // Inside areas, and as a report.
    let (parts, report) = (at("parts.geojson"), at("change.html"));
    let square = |name: &str, x: f64, y: f64| {
        let (x, y) = (CORNER.0 + x, CORNER.1 + y);
        json!({"type": "Feature", "properties": {"part": name}, "geometry": {"type": "Polygon", "coordinates":
            [[[x, y], [x + 40.0, y], [x + 40.0, y + 40.0], [x, y + 40.0], [x, y]]]}})
    };
    let collection = json!({
        "type": "FeatureCollection",
        "crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}},
        "features": [square("heap", 90.0, 140.0), square("pit", 45.0, 185.0)],
    });
    fs::write(&parts, collection.to_string()).unwrap();
    let with_parts = [
        "change",
        &before,
        &after,
        "--polygons",
        &parts,
        "--name",
        "part",
        "--report",
        &report,
        "--ignore-below",
        "0.1",
        "--json",
    ];
    let found = run_json(&with_parts);
    let within = found["within"].as_array().unwrap();
    assert_eq!(
        (&within[0]["name"], &within[1]["name"]),
        (&json!("heap"), &json!("pit"))
    );
    assert!(
        near(&within[0]["fill"], 800.0, 2.0) && near(&within[0]["cut"], 0.0, 0.0),
        "{found}"
    );
    assert!(near(&within[1]["cut"], 100.0, 0.5) && near(&within[1]["net"], -100.0, 0.5));
    assert_eq!(found["left_out"], 0);
    let html = fs::read_to_string(&report).unwrap();
    assert!(html.contains("Change from before.tif to after.tif") && html.contains("In each area"));
    let output = geotiffy().args(with_parts).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("exists"));
    assert!(html.contains("m³") && !html.contains("yd³"));
    let output = geotiffy()
        .args(with_parts)
        .args(["--overwrite", "--units", "us"])
        .output()
        .unwrap();
    // The report is in other units, and what is printed is not.
    let printed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(printed, found);
    let html = fs::read_to_string(&report).unwrap();
    assert!(html.contains("yd³") && !html.contains("m³"), "{html}");
    let output = geotiffy()
        .args(&with_parts[..with_parts.len() - 1])
        .arg("--overwrite")
        .output()
        .unwrap();
    let text = stdout(&output);
    assert!(
        text.contains("\nInside pit\nCut                   100.0"),
        "{text}"
    );

    let code = |arguments: &[&str]| geotiffy().args(arguments).output().unwrap().status.code();
    assert_eq!(code(&["change", &before, &after, "--overwrite"]), Some(2));
    assert_eq!(
        code(&["change", &before, &after, "--smallest", "2"]),
        Some(2)
    );
    assert_eq!(
        code(&["change", &before, &after, "--ignore-below=-1"]),
        Some(1)
    );
}

fn run_json(arguments: &[&str]) -> Value {
    let output = geotiffy().args(arguments).output().unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn terrain_colours_and_contours_make_what_they_say() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let done = (Some(0), String::new());
    let stats = |name: &str| -> Value {
        let mut command = geotiffy();
        let output = command
            .args(["stats", &at(name), "--json"])
            .output()
            .unwrap();
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let highest = |name: &str| stats(name)["bands"][0]["highest"].as_f64().unwrap();
    let hills = at("hills.tif");
    let corner = (500_000.0, 4_983_000.0);
    test_files::write_hills(Path::new(&hills), 32631, corner, (10.0, -10.0));

    for what in [
        "slope",
        "aspect",
        "hillshade",
        "ruggedness",
        "roughness",
        "position",
    ] {
        let new = at(&format!("{what}.tif"));
        assert_eq!(run(&["terrain", what, &hills, &new]), done, "{what}");
    }
    let percent = ["terrain", "slope", &hills, &at("percent.tif"), "--percent"];
    assert_eq!(run(&percent), done);
    let steepest = highest("slope.tif").to_radians().tan() * 100.0;
    assert!((highest("percent.tif") - steepest).abs() < 0.001);
    let light = [
        "--direction",
        "-45",
        "--height",
        "90",
        "--exaggeration",
        "0",
    ];
    let shade = ["terrain", "hillshade", &hills, &at("level.tif")];
    assert_eq!(run(&[&shade[..], &light].concat()), done);
    assert_eq!(stats("level.tif")["bands"][0]["lowest"], 255.0);
    let mean = |name: &str| stats(name)["bands"][0]["mean"].as_f64().unwrap();
    let several = [
        "terrain",
        "hillshade",
        &hills,
        &at("several.tif"),
        "--several-sides",
    ];
    assert_eq!(run(&several), done);
    assert!((mean("several.tif") - mean("hillshade.tif")).abs() > 1.0);
    // GDAL's light from several sides has no direction either.
    let both = [&several[..], &["--direction", "30", "--overwrite"]].concat();
    assert_eq!(run(&both).0, Some(2));
    // What belongs to another tool is a mistake, and not passed over.
    let wrong = ["terrain", "aspect", &hills, &at("no.tif")];
    for option in [
        &["--percent"][..],
        &["--height", "20"],
        &["--several-sides"],
    ] {
        assert_eq!(run(&[&wrong[..], option].concat()).0, Some(2), "{option:?}");
    }

    assert_eq!(run(&["colours", &hills, &at("colours.tif")]), done);
    let bands = stats("colours.tif")["bands"].as_array().unwrap().len();
    // The last one holds the opacity, since the file can have pixels without data.
    assert_eq!(bands, 4);
    let style = ["--style", &at("nowhere.json")];
    let (code, errors) = run(&[&["colours", &hills, &at("no.tif")][..], &style].concat());
    assert_eq!(code, Some(1));
    assert!(errors.contains("nowhere.json"), "{errors}");

    let heights = |name: &str| {
        let (lines, epsg) = test_files::read_lines(Path::new(&at(name)));
        let mut heights: Vec<f64> = (lines.iter())
            .map(|line| line.height.unwrap_or(line.points[0].2))
            .collect();
        heights.sort_by(f64::total_cmp);
        heights.dedup();
        (heights, epsg)
    };
    let contours = |name: &str, more: &[&str]| {
        let new = at(name);
        run(&[&["contours", &hills, &new][..], more].concat())
    };
    let steps = ["--interval", "50", "--base", "-10"];
    assert_eq!(contours("lines.shp", &steps), done);
    assert_eq!(
        heights("lines.shp"),
        (vec![-60.0, -10.0, 40.0, 90.0, 140.0], Some(32631))
    );
    assert_eq!(contours("lines.gpkg", &steps), done);
    assert_eq!(heights("lines.gpkg"), heights("lines.shp"));
    assert_eq!(contours("lines.dxf", &["--at", "-20,30.5"]), done);
    assert_eq!(heights("lines.dxf"), (vec![-20.0, 30.5], None));
    assert_eq!(contours("lines.geojson", &["--at", "20"]), done);
    assert_eq!(heights("lines.geojson").0, [20.0]);
    let (code, errors) = contours("degrees.dxf", &["--at", "20", "--crs", "4326"]);
    assert_eq!(code, Some(0));
    assert!(errors.contains("the drawing is in degrees"), "{errors}");
    let (code, errors) = contours("lines.shp", &steps);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists already"), "{errors}");
    assert_eq!(
        contours("lines.shp", &["--at", "20", "--overwrite"]).0,
        Some(0)
    );
    assert_eq!(heights("lines.shp").0, [20.0]);
    // Every second line from the base, which is -10, is an index line.
    let marked = [&steps[..], &["--index-every", "2"]].concat();
    assert_eq!(contours("index.gpkg", &marked), done);
    let (lines, _) = test_files::read_lines(Path::new(&at("index.gpkg")));
    let mut index: Vec<(i64, i64)> = (lines.iter())
        .map(|line| (line.height.unwrap() as i64, line.index.unwrap()))
        .collect();
    index.sort();
    index.dedup();
    let every_second = [(-60, 0), (-10, 1), (40, 0), (90, 1), (140, 0)];
    assert_eq!(index, every_second);
    assert!(
        test_files::read_lines(Path::new(&at("lines.gpkg"))).0[0]
            .index
            .is_none()
    );
    let dense = ["--interval", "2"];
    assert_eq!(contours("dense.shp", &dense), done);
    let all = test_files::read_lines(Path::new(&at("dense.shp"))).0.len();
    let (code, errors) = contours(
        "kept.shp",
        &[&dense[..], &["--shortest-ring", "400"]].concat(),
    );
    assert_eq!(code, Some(0), "{errors}");
    let kept = test_files::read_lines(Path::new(&at("kept.shp"))).0.len();
    let left_out = format!(
        "{} rings shorter than --shortest-ring were left out",
        all - kept
    );
    assert!(kept < all && errors.contains(&left_out), "{errors}");
    for wrong in [&["--index-every", "0"][..], &["--shortest-ring", "0"]] {
        let (code, errors) = contours("no.shp", &[&steps[..], wrong].concat());
        assert_eq!(code, Some(1), "{wrong:?}: {errors}");
    }
    // One way to say it, and only one.
    for wrong in [&[][..], &["--interval", "5", "--at", "20"]] {
        assert_eq!(contours("no.dxf", wrong).0, Some(2), "{wrong:?}");
    }
    assert_eq!(contours("no.kml", &["--at", "20"]).0, Some(1));
    for name in ["no.tif", "no.dxf", "no.kml", "no.shp"] {
        assert!(!Path::new(&at(name)).exists());
    }
}

#[test]
fn zones_and_volumes_are_printed_in_three_ways() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let (hills, codes, areas) = (at("hills.tif"), at("codes.tif"), at("areas.shp"));
    let (west, north) = (500_000.0, 4_983_000.0);
    test_files::write_hills(Path::new(&hills), 32631, (west, north), (10.0, -10.0));
    test_files::write_codes(Path::new(&codes), 300, 200);
    let square = |from: f64| {
        let (west, east) = (west + from, west + from + 400.0);
        [
            (west, north),
            (east, north),
            (east, north - 300.0),
            (west, north - 300.0),
        ]
    };
    let squares = [square(0.0), square(1000.0)];
    test_files::write_shapefile(
        Path::new(&areas),
        &[&squares[0][..], &squares[1][..]],
        Some(32631),
    );

    let by_file = ["zones", &hills, "--polygons", &areas];
    let (code, text, errors) = run(&by_file);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    let mut lines = text.lines();
    let titles: Vec<&str> = lines
        .next()
        .unwrap()
        .split("  ")
        .filter(|it| !it.is_empty())
        .collect();
    let titles: Vec<&str> = titles.iter().map(|it| it.trim()).collect();
    assert_eq!(
        titles,
        [
            "Zone",
            "Pixels",
            "Square metres",
            "Mean",
            "Lowest",
            "Highest"
        ]
    );
    assert_eq!(lines.count(), 2);
    let (_, text, _) = run(&[&by_file[..], &["--json"]].concat());
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (&json["band"], &json["area_in_square_metres"]),
        (&json!(1), &json!(true))
    );
    let zone = &json["zones"][1];
    assert_eq!(
        (&zone["zone"], &zone["pixels"]),
        (&json!("2"), &json!(1200))
    );
    let mean = zone["sum"].as_f64().unwrap() / 1200.0;
    assert!((zone["mean"].as_f64().unwrap() - mean).abs() < 1e-9);
    let (_, text, _) = run(&["zones", &hills, "--zones", &codes, "--csv"]);
    let names: Vec<&str> = text
        .lines()
        .map(|line| line.split(',').next().unwrap())
        .collect();
    assert_eq!(names, ["zone", "10", "30", "77"]);
    let (code, _, errors) = run(&[&by_file[..], &["--name", "owner"]].concat());
    assert_eq!(code, Some(1));
    assert!(errors.contains("no column owner"), "{errors}");

    // The area of each value in each zone, of whole numbers: the codes have 77 in their first pixel.
    let by_values = ["zones", &codes, "--polygons", &areas, "--values"];
    let (code, text, errors) = run(&by_values);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    let rows: Vec<Vec<&str>> = (text.lines())
        .skip_while(|line| *line != "The area of each value in each zone:")
        .skip(1)
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert_eq!(rows[0].join(" "), "Zone Value Pixels Square metres Percent");
    // Areas are on the ground, where UTM stretches the map a little this far from its middle.
    let expected = [
        ["1", "10", "1199", "119900", "99.92"],
        ["1", "77", "1", "100", "0.08"],
        ["2", "10", "1200", "120000", "100.00"],
    ];
    assert_eq!(rows.len(), 4);
    // The unit is that of the zones above: square metres.
    for (row, expected) in rows[1..].iter().zip(expected) {
        let area: f64 = row[3].parse().unwrap();
        let roughly: f64 = expected[3].parse().unwrap();
        assert!((area / roughly - 1.0).abs() < 2e-3, "{row:?}");
        let [zone, value, pixels, _, percent] = expected;
        assert_eq!(
            [row[0], row[1], row[2], row[4]],
            [zone, value, pixels, percent]
        );
    }
    let (_, text, _) = run(&[&by_values[..], &["--json"]].concat());
    let json: Value = serde_json::from_str(&text).unwrap();
    let zone = &json["zones"][0];
    let value = &zone["values"][1];
    assert_eq!(
        (&value["value"], &value["pixels"]),
        (&json!(77.0), &json!(1))
    );
    let (area, all) = (
        value["area"].as_f64().unwrap(),
        zone["area"].as_f64().unwrap(),
    );
    assert!((area - 100.0).abs() < 0.2, "{value}");
    assert!((value["percent"].as_f64().unwrap() - area * 100.0 / all).abs() < 1e-12);
    assert_eq!(json["zones"][1]["values"].as_array().unwrap().len(), 1);
    let (_, text, _) = run(&[&by_file[..], &["--json"]].concat());
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["zones"][0].get("values"), None);
    let (_, text, _) = run(&[&by_values[..], &["--csv"]].concat());
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("zone,value,pixels,area,percent"));
    assert!(lines.next().unwrap().starts_with("1,10,1199,"), "{text}");
    assert_eq!(lines.count(), 2);
    let (code, _, errors) = run(&[&by_file[..], &["--values"]].concat());
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--values needs a band of whole numbers"),
        "{errors}"
    );

    let corners = squares[0].map(|(x, y)| format!("{x},{y}")).join(",");
    let within = ["volume", &hills, "--outline", &corners];
    let volume = |more: &[&str]| -> Value {
        let (code, text, errors) = run(&[&within[..], more, &["--json"]].concat());
        assert_eq!((code, errors.as_str()), (Some(0), ""), "{more:?}");
        serde_json::from_str(&text).unwrap()
    };
    let found = volume(&["--level", "-1000"]);
    assert_eq!(found["in_metres"], true);
    let one = &found["volumes"][0];
    assert_eq!(
        (&one["below"], &one["base_lowest"]),
        (&json!(0.0), &json!(-1000.0))
    );
    assert_eq!(one["outline_with_data"], Value::Null);
    for base in ["plane", "lowest", "mean"] {
        assert_eq!(
            volume(&["--base", base])["volumes"][0]["outline_with_data"],
            1.0
        );
    }
    let found = volume(&["--against", &hills]);
    let one = &found["volumes"][0];
    assert_eq!((&one["above"], &one["net"]), (&json!(0.0), &json!(0.0)));
    // Each band of this one holds its own number, where the fifth one shows it.
    let bands = at("bands.tif");
    test_files::write_multispectral(Path::new(&bands));
    let (_, text, _) = run(&[
        "zones",
        &bands,
        "--zones",
        &bands,
        "--zones-band",
        "3",
        "--band",
        "2",
        "--csv",
    ]);
    assert!(
        text.lines()
            .nth(1)
            .unwrap()
            .starts_with("3,30000,30000,0,60000,2,"),
        "{text}"
    );
    let (_, text, _) = run(&[
        "volume",
        &bands,
        "--against",
        &bands,
        "--against-band",
        "3",
        "--csv",
    ]);
    assert!(
        text.lines()
            .nth(1)
            .unwrap()
            .starts_with(",0,60000,-60000,30000,30000,3,3"),
        "{text}"
    );
    let (code, text, _) = run(&["volume", &hills, "--level", "0", "--polygons", &areas]);
    assert_eq!(code, Some(0));
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("Outline "))
            .count(),
        2
    );
    assert!(text.contains(" m³"), "{text}");
    let (code, text, _) = run(&["volume", &hills, "--level", "0", "--csv"]);
    assert_eq!((code, text.lines().count()), (Some(0), 2));
    // Between two heights: the area there, and what lies above and below them as --level finds it.
    let whole = |more: &[&str]| -> Value {
        let (code, text, errors) = run(&[&["volume", &hills][..], more, &["--json"]].concat());
        assert_eq!((code, errors.as_str()), (Some(0), ""), "{more:?}");
        serde_json::from_str(&text).unwrap()
    };
    let between = whole(&["--between", "5,15"]);
    assert_eq!(
        (&between["lower"], &between["upper"], &between["in_metres"]),
        (&json!(5.0), &json!(15.0), &json!(true))
    );
    let everywhere = whole(&["--level", "0"])["volumes"][0]["area"]
        .as_f64()
        .unwrap();
    let area = between["area"].as_f64().unwrap();
    assert!(area > 0.0 && area < everywhere, "{between}");
    let level = |height: &str, side: &str| whole(&["--level", height])["volumes"][0][side].clone();
    assert_eq!(between["above_lower"], level("5", "above"));
    assert_eq!(between["below_upper"], level("15", "below"));
    let (code, text, _) = run(&["volume", &hills, "--between", "5,15", "--csv"]);
    assert_eq!(code, Some(0));
    assert_eq!(
        text.lines().next(),
        Some("lower,upper,area,above_lower,below_upper")
    );
    let (_, text, _) = run(&["volume", &hills, "--between", "-5,15"]);
    assert!(text.contains("Above -5 ") && text.contains(" m³"), "{text}");

    for wrong in [
        &["volume", &hills, "--between", "15,5"][..],
        &["volume", &hills, "--between", "5"],
        &["volume", &hills, "--between", "5,15", "--level", "0"],
        &["volume", &hills, "--between", "5,15", "--outline", &corners],
        &["zones", &hills][..],
        &["zones", &hills, "--polygons", &areas, "--zones", &codes],
        &["volume", &hills],
        &["volume", &hills, "--base", "plane"],
        &["volume", &hills, "--level", "0", "--base", "plane"],
        &["volume", &hills, "--level", "0", "--outline", "1,2,3,4"],
        &["volume", &hills, "--level", "0", "--name", "owner"],
    ] {
        assert_eq!(run(wrong).0, Some(2), "{wrong:?}");
    }
}

#[test]
fn a_report_bears_the_date_where_the_computer_is() {
    let (folder, path) = sample("sample.tif");
    let points = folder.path().join("points.csv");
    fs::write(&points, "name,x,y,z\nP1,500055,4982955,10.5\n").unwrap();
    let date_in = |zone: &str| {
        let report = folder.path().join("report.html");
        let output = geotiffy()
            .env("TZ", zone)
            .arg("sample")
            .arg(&path)
            .arg(&points)
            .arg("--report")
            .arg(&report)
            .arg("--overwrite")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{errors}");
        let html = fs::read_to_string(&report).unwrap();
        let after = html.split(" on ").find(|it| it.starts_with("20")).unwrap();
        after[..10].to_owned()
    };
    // 26 hours apart, so that it is never the same day in both.
    let (east, west) = (date_in("AAA-14"), date_in("BBB12"));
    assert!(east > west, "{east} and {west}");
}

#[test]
fn a_volume_gives_tonnes_from_a_density_and_writes_a_report_of_the_piles() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let (hills, areas) = (at("hills.tif"), at("areas.shp"));
    let (west, north) = (500_000.0, 4_983_000.0);
    test_files::write_hills(Path::new(&hills), 32631, (west, north), (10.0, -10.0));
    let square = |from: f64| {
        let (west, east) = (west + from, west + from + 400.0);
        [
            (west, north - 10.0),
            (east, north - 10.0),
            (east, north - 300.0),
            (west, north - 300.0),
        ]
    };
    let squares = [square(10.0), square(1000.0)];
    test_files::write_shapefile(
        Path::new(&areas),
        &[&squares[0][..], &squares[1][..]],
        Some(32631),
    );
    let piles = ["volume", &hills, "--polygons", &areas, "--base", "plane"];
    let json = |more: &[&str]| -> Value {
        let (code, text, errors) = run(&[&piles[..], more, &["--json"]].concat());
        assert_eq!((code, errors.as_str()), (Some(0), ""), "{more:?}");
        serde_json::from_str(&text).unwrap()
    };
    let plain = json(&[]);
    assert_eq!(plain["density"], Value::Null);
    assert_eq!(plain["volumes"][0]["above_tonnes"], Value::Null);
    let weighed = json(&["--density", "1.6"]);
    assert_eq!(weighed["density"], 1.6);
    for (index, volume) in plain["volumes"].as_array().unwrap().iter().enumerate() {
        let tonnes = &weighed["volumes"][index];
        for side in ["above", "below", "net"] {
            let cubic = volume[side].as_f64().unwrap();
            let found = tonnes[format!("{side}_tonnes")].as_f64().unwrap();
            assert!(
                (found - cubic * 1.6).abs() <= 1e-9 * cubic.abs().max(1.0),
                "{side}: {tonnes}"
            );
        }
    }
    assert!(
        plain["volumes"][0]["above"].as_f64().unwrap() > 0.0,
        "{plain}"
    );
    let (_, text, _) = run(&[&piles[..], &["--density", "1.6"]].concat());
    assert_eq!(text.matches("Above, in tonnes").count(), 2, "{text}");
    let first = weighed["volumes"][0]["above_tonnes"].as_f64().unwrap();
    assert!(
        text.contains(&format!("{first:.3} t\n")),
        "{first} in {text}"
    );
    let (_, text, _) = run(&piles);
    assert!(!text.contains("tonnes"), "{text}");

    let report = at("piles.html");
    let with_report = [&piles[..], &["--density", "1.6", "--report", &report]].concat();
    let (code, _, errors) = run(&with_report);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    let html = std::fs::read_to_string(&report).unwrap();
    assert!(html.starts_with("<!DOCTYPE html>"), "{html:.200}");
    for title in [
        "Plane of the rim",
        "Lowest of the rim",
        "Mean of the rim",
        "Tonnes at 1.6 t/m³",
    ] {
        assert!(html.contains(title), "{title}");
    }
    assert_eq!(html.matches("data:image/png;base64,").count(), 2);
    // The base asked for is named as the one chosen; a level is a base of its own beside those of the rim.
    assert!(html.contains("The base chosen is &quot;Plane of the rim&quot;"));
    let (code, _, errors) = run(&with_report);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");
    let in_yards = [&with_report[..], &["--overwrite", "--units", "us"]].concat();
    assert_eq!(run(&in_yards).0, Some(0));
    let html = std::fs::read_to_string(&report).unwrap();
    // 1.6 tonnes in a cubic metre.
    assert!(
        html.contains("Tons at 1.348") && !html.contains("m³"),
        "{html}"
    );
    let level = at("level.html");
    let by_level = [
        "volume",
        &hills,
        "--polygons",
        &areas,
        "--level",
        "-5",
        "--report",
        &level,
    ];
    assert_eq!(run(&by_level).0, Some(0));
    let html = std::fs::read_to_string(&level).unwrap();
    assert!(html.contains("Level -5") && !html.contains("Tonnes at"));
    std::fs::write(&level, "kept").unwrap();
    assert_eq!(run(&by_level).0, Some(1));
    assert_eq!(std::fs::read_to_string(&level).unwrap(), "kept");
    assert_eq!(run(&[&by_level[..], &["--overwrite"]].concat()).0, Some(0));
    assert!(
        std::fs::read_to_string(&level)
            .unwrap()
            .starts_with("<!DOCTYPE html>")
    );
    let (code, _, errors) = run(&[&piles[..], &["--report", &at("piles.txt")]].concat());
    assert_eq!(code, Some(1));
    assert!(errors.contains(".html"), "{errors}");

    // A surface with no place on the earth has no metres, so no tonnes.
    let numbers = at("numbers.tif");
    test_files::write_numbers(Path::new(&numbers), (4, 4), &[3.0f32; 16]);
    let (code, _, errors) = run(&["volume", &numbers, "--level", "0", "--density", "2"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--density needs a surface in metres"),
        "{errors}"
    );
    for wrong in [
        &["volume", &hills, "--level", "0", "--report", &report][..],
        &["volume", &hills, "--between", "5,15", "--density", "2"],
        &["volume", &hills, "--between", "5,15", "--report", &report],
        &[&piles[..], &["--density", "0"]].concat(),
        &[&piles[..], &["--overwrite"]].concat(),
    ] {
        assert_eq!(run(wrong).0, Some(2), "{wrong:?}");
    }
}

#[test]
fn water_fills_a_hollow_from_a_place_and_says_where_it_spills_over() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // A pool of 20 x 20 pixels of 1 m, 0 deep, in a wall 5 high with a notch 3 high on the right, in ground 1 high.
    let pool = at("pool.tif");
    test_files::write_surface(Path::new(&pool), (40, 40), 1.0, |column, row| {
        let inside =
            |from: usize, to: usize| (from..to).contains(&column) && (from..to).contains(&row);
        match (column, row) {
            _ if inside(10, 30) => 0.0,
            (30, 20) => 3.0,
            _ if inside(9, 31) => 5.0,
            _ => 1.0,
        }
    });
    let (west, north) = test_files::GROUND_CORNER;
    let place = |(column, row): (f64, f64)| (west + column + 0.5, north - row - 0.5);
    let middle = place((20.0, 20.0));
    let middle = format!("{},{}", middle.0, middle.1);
    let near = |found: &Value, expected: f64, within: f64| {
        (found.as_f64().unwrap() - expected).abs() <= within
    };
    let filled = |more: &[&str]| -> (Value, String) {
        let (code, text, errors) =
            run(&[&["water", &pool, "--at", &middle][..], more, &["--json"]].concat());
        assert_eq!(code, Some(0), "{more:?}: {errors}");
        (serde_json::from_str(&text).unwrap(), errors)
    };

    let (found, errors) = filled(&[]);
    assert_eq!(errors, "");
    let notch = place((30.0, 20.0));
    assert_eq!(
        (
            &found["spill"]["outlet"],
            &found["spill"]["x"],
            &found["spill"]["y"]
        ),
        (&json!("pass"), &json!(notch.0), &json!(notch.1))
    );
    assert_eq!(
        (
            &found["level"],
            &found["ground"],
            &found["bottom"]["height"],
            &found["deepest"]
        ),
        (&json!(3.0), &json!(0.0), &json!(0.0), &json!(3.0))
    );
    assert_eq!(
        (
            &found["holds_water"],
            &found["in_metres"],
            &found["reduction"],
            &found["unit"]
        ),
        (&json!(true), &json!(true), &json!(1), &json!(null))
    );
    // Ground in UTM is a little larger than its pixels.
    assert!(near(&found["area"], 400.0, 1.0), "{found}");
    assert!(near(&found["volume"], 1200.0, 3.0), "{found}");
    assert!(near(&found["mean_depth"], 3.0, 1e-9), "{found}");
    let curve = found["curve"].as_array().unwrap();
    let last = curve.last().unwrap();
    // Evenly spaced from the bottom, which holds nothing, up to the level.
    assert_eq!(curve.len(), geotiffy_core::CURVE_STEPS);
    assert!(near(&curve[0]["level"], 3.0 / 200.0, 1e-12), "{found}");
    assert_eq!(last["level"], 3.0);
    for name in ["area", "volume"] {
        let total = found[name].as_f64().unwrap();
        assert!(near(&last[name], total, total * 1e-12), "{name}: {found}");
    }

    // Above the notch, the water spreads over the ground around, and a note says that real water would run out.
    let (higher, errors) = filled(&["--level", "4"]);
    assert_eq!(higher["level"], 4.0);
    assert!(near(&higher["area"], 1600.0 - 83.0, 3.0), "{higher}");
    assert!(
        errors.contains("above the height at which the hollow spills over, 3"),
        "{errors}"
    );
    // A hollow less deep than asked is passed over: the water runs on, over the notch.
    let (passed, _) = filled(&["--least-depth", "3.5"]);
    assert_eq!(passed["holds_water"], false);

    let (code, text, _) = run(&["water", &pool, "--at", &middle]);
    assert_eq!(code, Some(0));
    for expected in [
        "Ground here           0.000\n",
        &format!(
            "Spills over           at 3.000, over a pass at {}, {}\n",
            notch.0, notch.1
        ),
        "Holds water           yes",
        "Water at              3.000\n",
        " m²\n",
        " m³\n",
        "Mean depth            3.000\n",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    let (code, text, _) = run(&["water", &pool, "--at", &middle, "--csv"]);
    assert_eq!(code, Some(0));
    assert_eq!(text.lines().next(), Some("level,area,volume"));
    assert_eq!(text.lines().count(), curve.len() + 1);

    // The place in another coordinate system, with the places of the answer in it too.
    let (x, y) = middle.split_once(',').unwrap();
    let (x, y) = (x.parse().unwrap(), y.parse().unwrap());
    let degrees = geotiffy_core::transform_point(32631, 4326, x, y).unwrap();
    let (code, text, errors) = run(&[
        "water",
        &pool,
        "--at",
        &format!("{},{}", degrees.0, degrees.1),
        "--at-crs",
        "4326",
        "--json",
    ]);
    assert_eq!(code, Some(0), "{errors}");
    let found: Value = serde_json::from_str(&text).unwrap();
    let notch = geotiffy_core::transform_point(32631, 4326, notch.0, notch.1).unwrap();
    assert!(
        near(&found["spill"]["x"], notch.0, 1e-9) && near(&found["spill"]["y"], notch.1, 1e-9),
        "{found}"
    );
    assert_eq!(found["level"], 3.0);

    // The depths, in a file that is only replaced when asked.
    let depths = at("depths.tif");
    let with_depths = ["water", &pool, "--at", &middle, "--depths", &depths];
    assert_eq!(run(&with_depths).0, Some(0));
    let (code, text, _) = run(&["stats", &depths, "--json"]);
    assert_eq!(code, Some(0));
    let stats: Value = serde_json::from_str(&text).unwrap();
    let band = &stats["bands"][0];
    assert_eq!(
        (&band["lowest"], &band["highest"]),
        (&json!(3.0), &json!(3.0))
    );
    let (code, _, errors) = run(&with_depths);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");
    assert_eq!(
        run(&[&with_depths[..], &["--overwrite"]].concat()).0,
        Some(0)
    );

    let (code, _, errors) = run(&["water", &pool, "--at", "0,0"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("outside the layer"), "{errors}");
    for wrong in [
        &["water", &pool][..],
        &["water", &pool, "--at", "1"],
        &["water", &pool, "--at", "1,2,3"],
        &["water", &pool, "--at", &middle, "--overwrite"],
        &["water", &pool, "--at", &middle, "--json", "--csv"],
        &["water", &pool, "--at", &middle, "--at-crs", "x"],
    ] {
        assert_eq!(run(wrong).0, Some(2), "{wrong:?}");
    }
}

#[test]
fn viewshed_says_what_an_eye_sees_and_writes_it() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // Flat ground at 100 m with a wall 10 m high across it, 30 m east of the eye, on pixels of 1 m.
    let wall = at("wall.tif");
    test_files::write_surface(Path::new(&wall), (120, 80), 1.0, |column, _| {
        if column == 50 { 110.0 } else { 100.0 }
    });
    let (west, north) = test_files::GROUND_CORNER;
    let place = |(column, row): (f64, f64)| (west + column + 0.5, north - row - 0.5);
    let eye = place((20.0, 40.0));
    let eye = format!("{},{}", eye.0, eye.1);
    let near = |found: &Value, expected: f64| {
        (found.as_f64().unwrap() - expected).abs() <= expected * 0.002
    };
    let looked = |more: &[&str]| -> Value {
        let (code, text, errors) =
            run(&[&["viewshed", &wall, "--at", &eye][..], more, &["--json"]].concat());
        assert_eq!(code, Some(0), "{more:?}: {errors}");
        assert_eq!(errors, "");
        serde_json::from_str(&text).unwrap()
    };

    // The eye sees up to the wall and its top, and nothing on the ground behind it.
    let found = looked(&[]);
    assert_eq!(
        (&found["eye"]["ground"], &found["eye"]["height"]),
        (&json!(100.0), &json!(1.6))
    );
    assert_eq!(
        (
            &found["target_height"],
            &found["as_far_as"],
            &found["reduction"],
            &found["in_metres"]
        ),
        (&json!(0.0), &json!(null), &json!(1), &json!(true))
    );
    // Ground in UTM is a little larger than its pixels.
    assert!(near(&found["seen_area"], 51.0 * 80.0), "{found}");
    assert!(near(&found["unseen_area"], 69.0 * 80.0), "{found}");
    // What stands 30 m high is seen everywhere, over the wall.
    assert_eq!(looked(&["--target-height", "30"])["unseen_area"], 0.0);
    // Within 10 m, only the ground around the eye.
    let close = looked(&["--as-far-as", "10"]);
    assert_eq!(close["unseen_area"], 0.0);
    let circle = std::f64::consts::PI * 100.0;
    assert!(
        (close["seen_area"].as_f64().unwrap() - circle).abs() < 0.1 * circle,
        "{close}"
    );

    let (code, text, _) = run(&["viewshed", &wall, "--at", &eye]);
    assert_eq!(code, Some(0));
    for expected in [
        "Eye                   1.600 above the ground at ",
        "Ground there          100.000\n",
        "Looking at            0.000 above the ground\n",
        "As far as             the whole file\n",
        "(42.5%)\n",
        "(57.5%)\n",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }

    // The files, which are only replaced when asked.
    let (seen, needed) = (at("seen.tif"), at("needed.tif"));
    let writing = [
        "viewshed",
        &wall,
        "--at",
        &eye,
        "--seen",
        &seen,
        "--heights-needed",
        &needed,
    ];
    assert_eq!(run(&writing).0, Some(0));
    let band = |file: &str| {
        let (code, text, errors) = run(&["stats", file, "--json"]);
        assert_eq!(code, Some(0), "{errors}");
        let stats: Value = serde_json::from_str(&text).unwrap();
        stats["bands"][0].clone()
    };
    let seen_band = band(&seen);
    assert_eq!(
        (&seen_band["lowest"], &seen_band["highest"]),
        (&json!(0.0), &json!(1.0))
    );
    assert!(near(&seen_band["mean"], 51.0 / 120.0), "{seen_band}");
    let needed_band = band(&needed);
    assert_eq!(needed_band["lowest"], 0.0);
    // Behind the wall, more the further: 26.8 m 90 m from the eye.
    let highest = needed_band["highest"].as_f64().unwrap();
    assert!((26.8..30.0).contains(&highest), "{needed_band}");
    let (code, _, errors) = run(&writing);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");
    assert_eq!(run(&[&writing[..], &["--overwrite"]].concat()).0, Some(0));

    let (code, _, errors) = run(&["viewshed", &wall, "--at", "0,0"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("outside the layer"), "{errors}");
    let (code, _, errors) = run(&["viewshed", &wall, "--at", &eye, "--as-far-as", "0"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("more than 0"), "{errors}");
    let (code, _, errors) = run(&[
        "viewshed",
        &wall,
        "--at",
        &eye,
        "--seen",
        &seen,
        "--heights-needed",
        &seen,
    ]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("the same file"), "{errors}");
    for wrong in [
        &["viewshed", &wall][..],
        &["viewshed", &wall, "--at", "1"],
        &["viewshed", &wall, "--at", &eye, "--overwrite"],
        &["viewshed", &wall, "--at", &eye, "--eye-height", "x"],
    ] {
        assert_eq!(run(wrong).0, Some(2), "{wrong:?}");
    }

    // Along a profile over the wall, the line from the eye to the ground behind it is hidden where the wall stands.
    let end = place((80.0, 40.0));
    let line = format!("--line={eye},{},{}", end.0, end.1);
    let (code, text, errors) = run(&["profile", &wall, &line, "--line-of-sight", "--json"]);
    assert_eq!(code, Some(0), "{errors}");
    let found: Value = serde_json::from_str(&text).unwrap();
    let sight = &found["line_of_sight"];
    assert!(
        near(&sight["eye"], 101.6) && near(&sight["target"], 100.0),
        "{sight}"
    );
    assert_eq!(sight["seen"], false);
    let hidden = sight["hidden"].as_array().unwrap();
    assert_eq!(hidden.len(), 1, "{sight}");
    let (from, to) = (
        hidden[0]["from"].as_f64().unwrap(),
        hidden[0]["to"].as_f64().unwrap(),
    );
    assert!(
        (29.0..30.0).contains(&from) && (30.0..31.0).contains(&to),
        "{sight}"
    );
    let points = found["points"].as_array().unwrap();
    assert!(near(&points[0]["sight"], 101.6), "{found}");
    assert!(near(&points.last().unwrap()["sight"], 100.0), "{found}");
    let (code, text, _) = run(&[
        "profile",
        &wall,
        &line,
        "--line-of-sight",
        "--target-height=30",
    ]);
    assert_eq!(code, Some(0));
    assert!(text.contains("The eye at 101.6 sees the top"), "{text}");
    let (code, text, _) = run(&["profile", &wall, &line, "--line-of-sight"]);
    assert_eq!(code, Some(0));
    assert!(
        text.contains("does not see the top") && text.contains("  from 29."),
        "{text}"
    );
    let (code, text, _) = run(&["profile", &wall, &line, "--line-of-sight", "--csv"]);
    assert_eq!(code, Some(0));
    assert!(text.starts_with("distance,x,y,value,sight\n"), "{text}");
    // Without the line of sight, its heights mean nothing.
    assert_eq!(run(&["profile", &wall, &line, "--eye-height=2"]).0, Some(2));
    assert!(
        !stdout(
            &geotiffy()
                .args(["profile", &wall, &line, "--json"])
                .output()
                .unwrap()
        )
        .contains("sight")
    );
}

#[test]
fn split_writes_a_folder_of_tiles_that_opens_as_the_same_raster() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let (site, tiles) = (at("site.tif"), at("tiles"));
    test_files::write_surface(Path::new(&site), (70, 40), 1.0, |x, y| (x * y) as f32);
    let split = ["convert", &site, &tiles, "--split", "32"];
    let (code, text, errors) = run(&split);
    assert_eq!((code, &*text), (Some(0), ""), "{errors}");
    assert!(errors.contains("note: 6 tiles written to "), "{errors}");
    assert!(Path::new(&tiles).join("site_c3_r2.tif").is_file());
    let (code, _, errors) = run(&["compare", &site, &tiles]);
    assert_eq!(code, Some(0), "{errors}");

    // Never over what is there, and `--overwrite` promises nothing else.
    let (code, _, errors) = run(&split);
    assert_eq!(code, Some(1));
    assert!(errors.contains("holds files already"), "{errors}");
    assert_eq!(run(&[&split[..], &["--overwrite"]].concat()).0, Some(2));
    let (code, _, errors) = run(&["convert", &site, &at("b.tif"), "--tile-name", "b"]);
    assert_eq!(code, Some(2), "{errors}");

    let merged = ["merge", &site, &site, &at("merged"), "--split=50"];
    let (code, _, errors) = run(&[&merged[..], &["--tile-name", "both"]].concat());
    assert_eq!(code, Some(0), "{errors}");
    assert!(errors.contains("2 tiles written to "), "{errors}");
    assert!(folder.path().join("merged/both_c2_r1.tif").is_file());

    let points = at("points.geojson");
    let text = r#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{},"geometry":{"type":"Point","coordinates":[9,45]}}]}"#;
    fs::write(&points, text).unwrap();
    let (code, _, errors) = run(&["convert", &points, &at("no"), "--split", "32"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--split is for rasters"), "{errors}");
}

#[test]
fn flow_fills_hollows_and_writes_where_water_runs_and_what_drains_through_each_pixel() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // A valley along the eleventh row that falls to the east, with a hollow 3 m deep in its side, on pixels of 1 m.
    let valley = at("valley.tif");
    test_files::write_surface(Path::new(&valley), (30, 20), 1.0, |x, y| {
        let height = 100.0 - 0.1 * x as f32 + 0.5 * (y as f32 - 10.0).abs();
        if (x, y) == (5, 5) {
            height - 3.0
        } else {
            height
        }
    });
    test_files::measure_in(Path::new(&valley), "m");
    let (filled, directions, drained) = (at("filled.tif"), at("directions.tif"), at("drained.tif"));
    let writing = [
        "flow",
        &valley,
        "--filled",
        &filled,
        "--directions",
        &directions,
        "--drained",
        &drained,
    ];
    let (code, text, errors) = run(&[&writing[..], &["--json"]].concat());
    assert_eq!(code, Some(0), "{errors}");
    let found: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (
            &found["raised"],
            &found["unit"],
            &found["in_metres"],
            &found["tiles"]
        ),
        (&json!(1), &json!("m"), &json!(true), &json!(1))
    );
    assert_eq!(
        (&found["filled"], &found["drained"]),
        (&json!(filled), &json!(drained))
    );
    assert!(
        (found["deepest"].as_f64().unwrap() - 2.4).abs() < 1e-4,
        "{found}"
    );
    // All the water leaves at the end of the valley; a pixel of UTM is a little larger on the ground.
    let all = 600.0 / 0.9996f64.powi(2);
    let largest = found["largest_drained"].as_f64().unwrap();
    assert!((largest / all - 1.0).abs() < 1e-6, "{found}");
    let band = |file: &str| {
        let (code, text, errors) = run(&["stats", file, "--json"]);
        assert_eq!(code, Some(0), "{errors}");
        let stats: Value = serde_json::from_str(&text).unwrap();
        stats["bands"][0].clone()
    };
    // From 0 where water leaves to 64, north, where the side below the valley falls to it more steeply than to the north-east.
    let ways = band(&directions);
    assert_eq!(
        (&ways["lowest"], &ways["highest"]),
        (&json!(0.0), &json!(64.0))
    );
    assert!((band(&drained)["highest"].as_f64().unwrap() / all - 1.0).abs() < 1e-6);

    let (code, _, errors) = run(&writing);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");
    let (code, text, _) = run(&[&writing[..], &["--overwrite"]].concat());
    assert_eq!(code, Some(0));
    for expected in [
        "Filled                1 pixel raised, by 2.400 m\n",
        "Most drained          ",
        " m² through one pixel\n",
        &format!("Drained area          {drained}\n"),
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    let (code, _, errors) = run(&[
        "flow",
        &valley,
        "--filled",
        &filled,
        "--drained",
        &filled,
        "--overwrite",
    ]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("two of the files"), "{errors}");
    let (code, _, errors) = run(&["flow", &valley, "--drained", &valley, "--overwrite"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("being read"), "{errors}");
    for wrong in [
        &["flow", &valley][..],
        &["flow", &valley, "--band", "x", "--filled", &filled],
    ] {
        assert_eq!(run(wrong).0, Some(2), "{wrong:?}");
    }
}

#[test]
fn flow_writes_streams_with_their_order_and_the_basins_they_drain() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // Two valleys that fall to the east and meet, on pixels of 1 m: the streams of the valleys join into one of order 2.
    let ground = at("ground.tif");
    test_files::write_surface(Path::new(&ground), (60, 40), 1.0, |x, y| {
        let valley = (y as f32 - 10.0).abs().min((y as f32 - 30.0).abs());
        let joined = (y as f32 - 20.0).abs();
        let side = if x < 30 { valley } else { joined };
        100.0 - 0.2 * x as f32 + 0.5 * side
    });
    let (streams, basins, outlines) = (at("streams.gpkg"), at("basins.tif"), at("outlines.shp"));
    let writing = [
        "flow",
        &ground,
        "--streams",
        &streams,
        "--stream-area",
        "0.02",
        "--basins",
        &basins,
        "--basin-outlines",
        &outlines,
    ];
    let (code, text, errors) = run(&[&writing[..], &["--json"]].concat());
    assert_eq!(code, Some(0), "{errors}");
    let found: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (
            &found["streams"],
            &found["basins"],
            &found["basin_outlines"]
        ),
        (&json!(streams), &json!(basins), &json!(outlines))
    );
    assert_eq!(found["stream_area"], json!(200.0));
    assert_eq!(found["basin_count"], found["outline_count"]);
    assert!(found["stream_lines"].as_u64().unwrap() >= 3, "{found}");
    assert_eq!(found["highest_order"], json!(2));
    let (code, text, errors) = run(&["info", &streams, "--json"]);
    assert_eq!(code, Some(0), "{errors}");
    let info: Value = serde_json::from_str(&text).unwrap();
    let layer = &info["layers"][0];
    assert_eq!(
        (&layer["name"], &layer["shapes"], &layer["features"]),
        (&json!("streams"), &json!("lines"), &found["stream_lines"])
    );
    let (code, text, _) = run(&[&writing[..], &["--overwrite"]].concat());
    assert_eq!(code, Some(0));
    for expected in [
        "Streams drain         at least 0.02 ha\n",
        "Streams               ",
        " lines, of orders 1 to 2\n",
        "Basins                ",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    let mut too_much = writing.to_vec();
    too_much[5] = "1000";
    let (code, _, errors) = run(&[&too_much[..], &["--overwrite"]].concat());
    assert_eq!(code, Some(1));
    assert!(errors.contains("no place drains that much"), "{errors}");
    let (code, _, errors) = run(&[&writing[..], &["--overwrite", "--most-streams", "1"]].concat());
    assert_eq!(code, Some(1));
    assert!(errors.contains("more than 1 lines"), "{errors}");
}

#[test]
fn flow_follows_the_water_from_a_place_and_finds_what_drains_to_another() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // A valley that falls to the east along row 20, on pixels of 1 m, with a pit in it at column 20.
    let ground = at("ground.tif");
    test_files::write_surface(Path::new(&ground), (60, 40), 1.0, |x, y| {
        let pit = if (19..=21).contains(&x) && (19..=21).contains(&y) {
            2.0
        } else {
            0.0
        };
        100.0 - 0.2 * x as f32 + 0.5 * (y as f32 - 20.0).abs() - pit
    });
    let (west, north) = test_files::GROUND_CORNER;
    let place = |column: f64, row: f64| format!("{},{}", west + column, north - row);
    let (from, to) = (place(5.5, 20.5), place(40.5, 20.5));
    let (path, watershed) = (at("path.gpkg"), at("watershed.geojson"));
    let asking = [
        "flow",
        &ground,
        "--path-from",
        &from,
        "--path",
        &path,
        "--drains-to",
        &to,
        "--watershed",
        &watershed,
    ];
    let (code, text, errors) = run(&[&asking[..], &["--json"]].concat());
    assert_eq!(code, Some(0), "{errors}");
    let found: Value = serde_json::from_str(&text).unwrap();
    let downhill = &found["downhill"];
    assert_eq!(downhill["file"], json!(path));
    assert_eq!(
        (&downhill["start"]["x"], &downhill["start"]["y"]),
        (&json!(west + 5.5), &json!(north - 20.5))
    );
    let end = &downhill["end"];
    assert_eq!(
        (&end["x"], &end["y"], &end["outlet"]),
        (&json!(west + 59.5), &json!(north - 20.5), &json!("edge"))
    );
    // The lengths are on the ground, which UTM draws 0.9996 times as long at its middle.
    let length = downhill["length"].as_f64().unwrap();
    assert!((length - 54.0 / 0.9996).abs() < 1e-3, "{downhill}");
    assert_eq!(downhill["points"], json!(55));
    let drop = downhill["drop"].as_f64().unwrap();
    assert!((drop - 0.2 * 54.0).abs() < 1e-4, "{downhill}");
    let hollows = downhill["hollows"].as_array().unwrap();
    assert_eq!(hollows.len(), 1, "{downhill}");
    let hollow = &hollows[0];
    let on_ground = |pixels: f64| pixels / 0.9996 / 0.9996;
    assert_eq!(hollow["whole"], json!(true));
    assert!(
        (hollow["area"].as_f64().unwrap() - on_ground(9.0)).abs() < 1e-3,
        "{hollow}"
    );
    let depth = hollow["depth"].as_f64().unwrap();
    assert!((1.5..=2.0).contains(&depth), "{hollow}");
    let shed = &found["watershed"];
    assert_eq!(shed["file"], json!(watershed));
    assert_eq!(
        (&shed["x"], &shed["y"], &shed["moved"]),
        (&json!(west + 40.5), &json!(north - 20.5), &json!(0.0))
    );
    let pixels = shed["pixels"].as_u64().unwrap();
    assert!((40 * 40..=41 * 40).contains(&pixels), "{shed}");
    let area = shed["area"].as_f64().unwrap();
    assert!((area - on_ground(pixels as f64)).abs() < 1e-2, "{shed}");
    let (code, text, errors) = run(&["info", &path, "--json"]);
    assert_eq!(code, Some(0), "{errors}");
    let info: Value = serde_json::from_str(&text).unwrap();
    let layer = &info["layers"][0];
    assert_eq!(
        (&layer["name"], &layer["shapes"], &layer["features"]),
        (&json!("downhill"), &json!("lines"), &json!(1))
    );
    let (code, text, errors) = run(&["info", &watershed, "--json"]);
    assert_eq!(code, Some(0), "{errors}");
    let info: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (
            &info["polygons"],
            &info["features"],
            &info["columns"][0]["name"]
        ),
        (&json!(1), &json!(1), &json!("area")),
        "{info}"
    );
    // Without files, and with the place moved onto the stream nearby.
    let moved = place(40.5, 23.5);
    let (code, text, errors) = run(&[
        "flow",
        &ground,
        "--path-from",
        &from,
        "--drains-to",
        &moved,
        "--snap",
        "3",
    ]);
    assert_eq!(code, Some(0), "{errors}");
    for expected in [
        "Water runs            54.0 m off the edge, 10.800 lower\n",
        "First gathers         after 14.0 m, in a hollow 1.800 deep at 500021.5, 3999979.5\n",
        "Drains to             500040.5, 3999979.5, moved 3.0 pixels onto a stream\n",
        "Watershed             0.1641 ha, 1640 pixels\n",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    assert!(!text.contains("Way of the water"), "{text}");
    let (code, _, errors) = run(&["flow", &ground, "--drains-to", &to, "--snap", "1001"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("at most 1000 pixels"), "{errors}");
    let (code, _, errors) = run(&["flow", &ground, "--path-from", &place(-5.0, 20.5)]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("outside the layer"), "{errors}");
    let (code, _, _) = run(&["flow", &ground, "--path", &path]);
    assert_eq!(code, Some(2));
}

#[test]
fn polygons_come_from_a_named_layer_and_features_without_them_are_counted() {
    use test_files::OGRwkbGeometryType::{wkbPoint, wkbPolygon};

    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let (hills, package, mixed) = (at("hills.tif"), at("fields.gpkg"), at("mixed.geojson"));
    test_files::write_hills(
        Path::new(&hills),
        32631,
        (500_000.0, 4_983_000.0),
        (10.0, -10.0),
    );
    // Squares of 20 by 10 pixels, and a well.
    let square = |west: f64| {
        let (east, north, south) = (west + 200.0, 4_982_900.0, 4_982_800.0);
        format!(
            "POLYGON (({west} {north}, {east} {north}, {east} {south}, {west} {south}, {west} {north}))"
        )
    };
    let (north, south) = (square(500_100.0), square(500_500.0));
    test_files::write_geopackage(
        Path::new(&package),
        &[
            test_files::PackageLayer {
                name: "fields",
                epsg: Some(32631),
                shapes: wkbPolygon,
                features: &[(&north, "north", 1), (&south, "south", 2)],
            },
            test_files::PackageLayer {
                name: "wells",
                epsg: Some(32631),
                shapes: wkbPoint,
                features: &[("POINT (500150 4982850)", "old", 7)],
            },
        ],
    );
    let crs = r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
    let corners = "[[500100, 4982900], [500300, 4982900], [500300, 4982800], [500100, 4982800], [500100, 4982900]]";
    let features = [
        format!(r#"{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Polygon", "coordinates": [{corners}]}}}}"#),
        r#"{"type": "Feature", "properties": {}, "geometry": {"type": "Point", "coordinates": [500150, 4982850]}}"#.to_owned(),
        r#"{"type": "Feature", "properties": {}, "geometry": {"type": "LineString", "coordinates": [[500100, 4982900], [500300, 4982800]]}}"#.to_owned(),
    ];
    let text = format!(
        r#"{{"type": "FeatureCollection", {crs}, "features": [{}]}}"#,
        features.join(", ")
    );
    fs::write(&mixed, text).unwrap();

    let named = [
        "zones",
        &hills,
        "--polygons",
        &package,
        "--polygons-layer",
        "fields",
    ];
    let (code, text, errors) = run(&[&named[..], &["--name", "name", "--json"]].concat());
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["left_out"], 0);
    let zones: Vec<_> = (json["zones"].as_array().unwrap().iter())
        .map(|zone| (zone["zone"].clone(), zone["pixels"].clone()))
        .collect();
    assert_eq!(
        zones,
        [(json!("north"), json!(200)), (json!("south"), json!(200))]
    );
    // A file with several layers needs the name of one, and one that has no polygons is refused.
    let (code, _, errors) = run(&["zones", &hills, "--polygons", &package]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("fields") && errors.contains("wells"),
        "{errors}"
    );
    let (code, _, errors) = run(&[
        "zones",
        &hills,
        "--polygons",
        &package,
        "--polygons-layer",
        "wells",
    ]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("only points"), "{errors}");

    // What has no inside is left out, and said to be.
    let (code, text, errors) = run(&["zones", &hills, "--polygons", &mixed, "--json"]);
    assert_eq!(code, Some(0));
    assert_eq!(errors, "note: 2 features without polygons are left out\n");
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (&json["left_out"], &json["zones"][0]["pixels"]),
        (&json!(2), &json!(200))
    );
    let (code, text, errors) = run(&[
        "volume",
        &hills,
        "--level",
        "0",
        "--polygons",
        &mixed,
        "--json",
    ]);
    assert_eq!(
        (code, errors.as_str()),
        (Some(0), "note: 2 features without polygons are left out\n")
    );
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["left_out"], 2);
    let (_, text, _) = run(&["volume", &hills, "--level", "0", "--json"]);
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["left_out"], Value::Null);

    // Convert keeps the layer's polygons, and edit changes the pixels inside them.
    let (cut, edited) = (at("cut.tif"), at("edited.tif"));
    let layer = ["--polygons", &package, "--polygons-layer", "fields"];
    let (code, _, errors) = run(&[&["convert", &hills, &cut][..], &layer].concat());
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    let (_, text, _) = run(&["info", &cut, "--json"]);
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((&json["width"], &json["height"]), (&json!(60), &json!(10)));
    let (code, text, errors) =
        run(&[&["edit", &hills, &edited][..], &layer, &["--no-data"]].concat());
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert_eq!(text, "400 pixels without data\n");
    // The layer belongs to the polygons.
    let (code, _, _) = run(&[
        "convert",
        &hills,
        &at("other.tif"),
        "--polygons-layer",
        "fields",
    ]);
    assert_eq!(code, Some(2));
}

#[test]
fn edit_changes_pixels_and_what_a_file_says_about_itself() {
    let (folder, path) = sample("sample.tif");
    let original = fs::read(&path).unwrap();
    let new = folder.path().join("new.tif");
    let edit = |arguments: &[&str]| -> Output {
        (geotiffy().arg("edit").args(arguments).current_dir(&folder))
            .output()
            .unwrap()
    };
    let works = |arguments: &[&str]| -> String {
        let output = edit(arguments);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!((output.status.code(), errors.as_ref()), (Some(0), ""));
        stdout(&output)
    };
    let pixel = |file: &Path, x: usize, y: usize| test_files::overview(file, 1, 0)[y * 300 + x];

    // A new file, in which an area of 3 by 2 pixels has a value.
    let area = "--area=500100,4982900,500130,4982920";
    let printed = works(&["sample.tif", "new.tif", area, "--value", "-2.5"]);
    assert_eq!(printed, "6 pixels set to -2.5\n");
    assert!(fs::read(&path).unwrap() == original);
    assert_eq!(pixel(&new, 10, 8), -2.5);
    assert_eq!(pixel(&new, 13, 8), f64::from(test_files::value(13, 8)));
    let refused = edit(&["sample.tif", "new.tif", area, "--no-data"]);
    let errors = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert_eq!(refused.status.code(), Some(1));
    assert!(errors.contains("exists already"), "{errors}");

    // The polygons of a file, over the new one.
    let west_half = [
        (500_000.0, 4_983_000.0),
        (501_500.0, 4_983_000.0),
        (501_500.0, 4_981_000.0),
        (500_000.0, 4_981_000.0),
    ];
    test_files::write_shapefile(&folder.path().join("zone.shp"), &[&west_half], Some(32631));
    let printed = works(&[
        "sample.tif",
        "new.tif",
        "--polygons",
        "zone.shp",
        "--no-data",
        "--overwrite",
    ]);
    assert_eq!(printed, "30000 pixels without data\n");
    let hidden = |file: &Path| {
        let visible = test_files::visible(file);
        visible.into_iter().filter(|seen| !seen).count()
    };
    assert_eq!(hidden(&new), 30_000);

    // The description comes first, so that the value has its new meaning.
    let printed = works(&[
        "new.tif",
        "--in-place",
        "--keep-old",
        "--nodata=-1",
        "--replace-nodata",
        "--scale",
        "0.5",
        "--offset=1=-10",
        "--unit",
        "ft",
        "--name",
        "ground",
        "--metadata",
        "pilot=Kim = K",
        "--assign-crs",
        "32632",
        "--pixel",
        "299,0",
        "--value",
        "20",
    ]);
    let old = folder.path().join("new.old.tif");
    assert!(printed.contains("new.old.tif") && printed.ends_with("1 pixel set to 20\n"));
    assert_eq!((hidden(&old), hidden(&new)), (30_000, 30_000));
    assert_eq!((pixel(&old, 0, 0), pixel(&new, 0, 0)), (-9999.0, -1.0));
    assert_eq!(pixel(&new, 299, 0), 60.0);
    assert_eq!(test_files::meaning(&new, 1), (0.5, -10.0));
    let about: Value = serde_json::from_slice(&run(&["info", "--json"], &new).stdout).unwrap();
    assert_eq!(about["metadata"]["pilot"], "Kim = K");
    let text = stdout(&run(&["info"], &new));
    let band =
        "Float32, blocks of 512 x 512, nodata -1, scale 0.5, offset -10, in ft, named ground";
    assert!(text.contains(band), "{text}");
    assert_eq!(about["crs"]["epsg"], 32632);
    assert_eq!(about["bands"][0]["unit"], "ft");
    assert_eq!(about["bands"][0]["name"], "ground");
    works(&["new.tif", "--in-place", "--metadata", "pilot="]);
    assert_eq!(test_files::description(&new, "pilot"), None);
    let before = fs::read(&new).unwrap();
    let printed = works(&["new.tif", "--in-place", "--nodata=-1"]);
    assert!(printed.contains("stays as it is"));
    assert!(fs::read(&new).unwrap() == before);

    // A file that cannot say which pixels have no data learns to, and is told of.
    test_files::write_bytes(&path, (64, 64, 1), (0.0, 0.0), 1.0, |x, y, _| (x + y) as u8);
    let printed = works(&["sample.tif", "--in-place", "--pixel", "3,4", "--no-data"]);
    assert_eq!(
        printed,
        "1 pixel without data\nthe nodata value is 255 from now on, which no pixel had\n"
    );
}

#[test]
fn edit_fills_raises_multiplies_and_smooths_and_says_what_did_not_fit() {
    let (folder, path) = sample("sample.tif");
    let edit = |arguments: &[&str]| -> (Option<i32>, String, String) {
        let output = (geotiffy().arg("edit").args(arguments).current_dir(&folder))
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let works = |arguments: &[&str]| -> String {
        let (code, printed, errors) = edit(arguments);
        assert_eq!((code, errors.as_str()), (Some(0), ""), "{arguments:?}");
        printed
    };
    let pixel = |file: &str, x: usize, y: usize| {
        test_files::overview(&folder.path().join(file), 1, 0)[y * 300 + x]
    };
    let before = |x, y| f64::from(test_files::value(x, y));

    // The west half without data, then filled where data is near enough.
    let west_half = [
        (500_000.0, 4_983_000.0),
        (501_500.0, 4_983_000.0),
        (501_500.0, 4_981_000.0),
        (500_000.0, 4_981_000.0),
    ];
    test_files::write_shapefile(&folder.path().join("zone.shp"), &[&west_half], Some(32631));
    works(&[
        "sample.tif",
        "holes.tif",
        "--polygons",
        "zone.shp",
        "--no-data",
    ]);
    let printed = works(&[
        "holes.tif",
        "--in-place",
        "--everywhere",
        "--fill",
        "--distance",
        "3",
    ]);
    let left = 200 * 147;
    assert_eq!(
        printed,
        format!("600 pixels filled\n{left} had no data near enough, and stay as they were\n")
    );
    assert_eq!(pixel("holes.tif", 146, 5), -9999.0);
    assert!((pixel("holes.tif", 147, 5) - before(150, 5)).abs() < 1.0);

    // An area of 3 by 2 pixels raised, multiplied and smoothed.
    let area = "--area=500100,4982900,500130,4982920";
    let printed = works(&["sample.tif", "raised.tif", area, "--add=-2.5"]);
    assert_eq!(printed, "6 pixels with -2.5 added\n");
    assert_eq!(pixel("raised.tif", 10, 8), before(10, 8) - 2.5);
    let printed = works(&["sample.tif", "doubled.tif", area, "--multiply", "2"]);
    assert_eq!(printed, "6 pixels multiplied by 2\n");
    assert_eq!(pixel("doubled.tif", 11, 9), before(11, 9) * 2.0);
    assert_eq!(pixel("doubled.tif", 13, 9), before(13, 9));
    let printed = works(&["sample.tif", "filled.tif", area, "--fill"]);
    assert_eq!(printed, "6 pixels filled\n");
    let printed = works(&["sample.tif", "even.tif", area, "--fill", "--smooth", "3"]);
    assert_eq!(printed, "6 pixels filled\n");
    assert_ne!(pixel("even.tif", 11, 9), pixel("filled.tif", 11, 9));
    assert_eq!(pixel("even.tif", 13, 9), before(13, 9));
    let (code, _, errors) = edit(&["sample.tif", "gaps.tif", area, "--fill", "--only-gaps"]);
    assert!(
        code == Some(1) && errors.contains("no gaps to fill"),
        "{errors}"
    );
    let printed = works(&[
        "sample.tif",
        "smooth.tif",
        "--pixel",
        "50,50",
        "--smooth",
        "2",
    ]);
    assert_eq!(printed, "1 pixel smoothed\n");
    // The values rise evenly, so their mean is that of the middle.
    assert!((pixel("smooth.tif", 50, 50) - before(50, 50)).abs() < 1e-3);
    // A pixel that stands out, levelled to the plane of those around it, or to the lowest of them, at its top left.
    works(&[
        "sample.tif",
        "bump.tif",
        "--pixel",
        "50,50",
        "--value",
        "500",
    ]);
    let printed = works(&[
        "bump.tif",
        "plane.tif",
        "--pixel",
        "50,50",
        "--level",
        "plane",
    ]);
    assert_eq!(printed, "1 pixel levelled\n");
    assert!((pixel("plane.tif", 50, 50) - before(50, 50)).abs() < 1e-3);
    works(&[
        "bump.tif", "low.tif", "--pixel", "50,50", "--level", "lowest",
    ]);
    assert_eq!(pixel("low.tif", 50, 50), before(49, 49));
    // The same pixel found as a spike, and filled as filling from around fills it. Within 300 m, the corners would stand out.
    let printed = works(&[
        "bump.tif",
        "despiked.tif",
        "--everywhere",
        "--spikes",
        "300",
        "--spikes-within",
        "25",
    ]);
    assert_eq!(printed, "1 spike filled\n");
    works(&[
        "bump.tif",
        "refilled.tif",
        "--pixel",
        "50,50",
        "--fill",
        "--distance",
        "100",
    ]);
    assert_eq!(pixel("despiked.tif", 50, 50), pixel("refilled.tif", 50, 50));
    assert!((pixel("despiked.tif", 50, 50) - before(50, 50)).abs() < 1.0);
    assert_eq!(pixel("despiked.tif", 51, 50), before(51, 50));
    works(&[
        "bump.tif",
        "bumps.tif",
        "--pixel",
        "100,100",
        "--value",
        "900",
    ]);
    let printed = works(&[
        "bumps.tif",
        "despiked.tif",
        "--overwrite",
        "--everywhere",
        "--spikes",
        "300",
        "--spikes-within",
        "25",
    ]);
    assert_eq!(printed, "2 spikes filled\n");
    // Smoothed keeping edges: the plane stays as it is, and a low bump on it goes down by at most the limit.
    let printed = works(&[
        "sample.tif",
        "kept.tif",
        "--everywhere",
        "--smooth-keeping-edges",
        "20",
    ]);
    assert_eq!(printed, format!("{} pixels smoothed\n", 300 * 200));
    for (x, y) in [(10, 10), (120, 80), (250, 150)] {
        assert_eq!(pixel("kept.tif", x, y), before(x, y));
    }
    works(&[
        "sample.tif",
        "bumped.tif",
        "--pixel",
        "120,80",
        "--add",
        "0.3",
    ]);
    works(&[
        "bumped.tif",
        "lowered.tif",
        "--everywhere",
        "--smooth-keeping-edges",
        "20",
        "--keeping-edges-within",
        "2",
        "--keeping-edges-rounds",
        "3",
        "--keeping-edges-at-most",
        "0.1",
    ]);
    let lowered = pixel("bumped.tif", 120, 80) - pixel("lowered.tif", 120, 80);
    // Without the limit, each of the other options changes what the bump becomes.
    let smoothed = |result: &str, options: &[&str]| {
        let mut arguments = vec![
            "bumped.tif",
            result,
            "--everywhere",
            "--smooth-keeping-edges",
            "20",
        ];
        arguments.extend(options);
        works(&arguments);
        pixel(result, 120, 80)
    };
    let both = smoothed(
        "both.tif",
        &["--keeping-edges-within", "2", "--keeping-edges-rounds", "3"],
    );
    let wider = smoothed("wider.tif", &["--keeping-edges-rounds", "3"]);
    let more = smoothed("more.tif", &["--keeping-edges-within", "2"]);
    assert!(both != wider && both != more, "{both} {wider} {more}");
    assert!(lowered > 0.09 && lowered <= 0.1 + 1e-5, "{lowered}");
    // The pixel copied back from the file it came from, and the area from a copy that lies 1 lower, meeting the heights at its
    // edge.
    let printed = works(&[
        "bump.tif",
        "back.tif",
        "--pixel",
        "50,50",
        "--copy-from",
        "sample.tif",
    ]);
    assert_eq!(printed, "1 pixel copied\n");
    assert_eq!(pixel("back.tif", 50, 50), before(50, 50));
    // The west of the file with holes has none.
    let printed = works(&[
        "sample.tif",
        "half.tif",
        "--everywhere",
        "--copy-from",
        "holes.tif",
    ]);
    assert_eq!(
        printed,
        format!(
            "{} pixels copied\n{left} have no data in the other file, and stay as they were\n",
            300 * 200 - left
        )
    );
    works(&["sample.tif", "lower.tif", "--everywhere", "--add=-1"]);
    let printed = works(&["sample.tif", "met.tif", area, "--copy-from", "lower.tif"]);
    assert_eq!(printed, "6 pixels copied\n");
    assert!((pixel("met.tif", 11, 9) - (before(11, 9) - 1.0)).abs() < 1e-3);
    let printed = works(&[
        "sample.tif",
        "met.tif",
        "--overwrite",
        area,
        "--copy-from",
        "lower.tif",
        "--meet-edge",
    ]);
    assert!(
        printed.starts_with("6 pixels copied\nraised by 1"),
        "{printed}"
    );
    assert!((pixel("met.tif", 11, 9) - before(11, 9)).abs() < 1e-3);
    let (code, _, errors) = edit(&[
        "sample.tif",
        "two.tif",
        area,
        "--copy-from",
        "lower.tif",
        "--copy-bands",
        "2",
    ]);
    assert!(code == Some(1) && errors.contains("no band 2"), "{errors}");

    // What 8 bits cannot hold.
    test_files::write_bytes(&path, (64, 64, 1), (0.0, 0.0), 1.0, |x, y, _| (x + y) as u8);
    let printed = works(&["sample.tif", "--in-place", "--everywhere", "--add", "200"]);
    // Those whose column and row add up to more than 55.
    assert_eq!(
        printed,
        "4096 pixels with 200 added\n2500 values did not fit in the file and were cut off at its limits\n"
    );

    for (arguments, part) in [
        (
            &["sample.tif", "new.tif", "--everywhere", "--distance", "3"][..],
            "--fill",
        ),
        (
            &[
                "sample.tif",
                "new.tif",
                "--everywhere",
                "--fill",
                "--add",
                "1",
            ],
            "cannot be used with",
        ),
        (
            &["sample.tif", "new.tif", "--everywhere", "--smooth", "51"],
            "from 1 to 50",
        ),
        (
            &["sample.tif", "new.tif", "--everywhere", "--meet-edge"],
            "--copy-from",
        ),
        (
            &["sample.tif", "new.tif", "--everywhere", "--spikes", "2"],
            "--spikes-within",
        ),
        (
            &[
                "sample.tif",
                "new.tif",
                "--everywhere",
                "--keeping-edges-rounds",
                "2",
            ],
            "--smooth-keeping-edges",
        ),
        (
            &[
                "sample.tif",
                "new.tif",
                "--everywhere",
                "--smooth-keeping-edges",
                "95",
            ],
            "to 90 degrees",
        ),
        (
            &[
                "sample.tif",
                "new.tif",
                "--everywhere",
                "--smooth",
                "2",
                "--smooth-keeping-edges",
                "10",
            ],
            "cannot be used with",
        ),
        (
            &[
                "sample.tif",
                "new.tif",
                "--pixel",
                "1,1",
                "--smooth",
                "2",
                "--value",
                "1",
            ],
            "cannot be used with",
        ),
    ] {
        let (code, _, errors) = edit(arguments);
        assert!(
            code.is_some_and(|code| code > 0) && errors.contains(part),
            "{arguments:?}: {errors}"
        );
    }
}

#[test]
fn edit_says_what_is_wrong_and_what_is_lost() {
    let (folder, path) = sample("sample.tif");
    let original = fs::read(&path).unwrap();
    let edit = |arguments: &[&str]| -> (Option<i32>, String) {
        let output = (geotiffy().arg("edit").args(arguments).current_dir(&folder))
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    for (arguments, part) in [
        (&["sample.tif"][..], "required"),
        (&["sample.tif", "new.tif"], "say what to change"),
        (
            &["sample.tif", "new.tif", "--value", "1"],
            "say which pixels",
        ),
        (
            &["sample.tif", "new.tif", "--bands", "1"],
            "say which pixels",
        ),
        (
            &["sample.tif", "new.tif", "--everywhere"],
            "say what the pixels get",
        ),
        (
            &[
                "sample.tif",
                "new.tif",
                "--everywhere",
                "--value",
                "1",
                "--no-data",
            ],
            "cannot be used with",
        ),
        (
            &[
                "sample.tif",
                "new.tif",
                "--everywhere",
                "--pixel",
                "1,1",
                "--no-data",
            ],
            "cannot be used with",
        ),
        (
            &["sample.tif", "new.tif", "--in-place", "--nodata", "1"],
            "cannot be used with",
        ),
        (
            &["sample.tif", "new.tif", "--keep-old", "--nodata", "1"],
            "cannot be used with",
        ),
        (
            &["sample.tif", "new.tif", "--nodata", "some"],
            "a number, nan or none",
        ),
        (
            &["sample.tif", "new.tif", "--pixel", "1", "--no-data"],
            "a column and a row",
        ),
        (
            &["sample.tif", "new.tif", "--metadata", "pilot"],
            "a name and a text",
        ),
        (
            &[
                "sample.tif",
                "new.tif",
                "--nodata",
                "none",
                "--replace-nodata",
            ],
            "needs a new value",
        ),
    ] {
        let (code, errors) = edit(arguments);
        assert_eq!(code, Some(2), "{arguments:?}: {errors}");
        assert!(errors.contains(part), "{errors}");
    }
    for (arguments, part) in [
        (
            &["sample.tif", "sample.tif", "--nodata", "1"][..],
            "is the file being read",
        ),
        (
            &["sample.tif", "new.tif", "--name", "2=red"],
            "there is no band 2",
        ),
        (
            &["sample.tif", "new.tif", "--name", "0=red"],
            "there is no band 0",
        ),
        (
            &["sample.tif", "new.tif", "--metadata", "pilot="],
            "no entry pilot",
        ),
        (&["sample.tif", "new.tif", "--scale", "0"], "a scale is"),
        (
            &[
                "sample.tif",
                "--in-place",
                "--pixel",
                "300,0",
                "--value",
                "1",
            ],
            "outside the file",
        ),
    ] {
        let (code, errors) = edit(arguments);
        assert_eq!(code, Some(1), "{arguments:?}: {errors}");
        assert!(
            errors.starts_with("error: ") && errors.lines().count() == 1 && errors.contains(part),
            "{errors}"
        );
    }
    assert!(fs::read(&path).unwrap() == original);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);

    let picture = folder.path().join("picture.png");
    let plain = folder.path().join("plain.tif");
    test_files::write_bytes(&plain, (600, 600, 3), (0.0, 0.0), 1.0, |x, _, _| {
        (x / 3) as u8
    });
    test_files::write_as(&plain, "PNG", &[], &picture);
    let change = ["--in-place", "--pixel", "3,3", "--value", "9"];
    let (code, errors) = edit(&[&["picture.png"], &change[..]].concat());
    assert!(
        code == Some(1) && errors.contains("not a GeoTIFF"),
        "{errors}"
    );
    let cloud = folder.path().join("cloud.tif");
    test_files::write_as(&plain, "COG", &["COMPRESS=JPEG"], &cloud);
    let (code, errors) = edit(&[&["cloud.tif"], &change[..]].concat());
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        errors.contains("a little detail is lost")
            && errors.contains("not cloud-optimized any more"),
        "{errors}"
    );
    // A new file loses the same.
    test_files::write_as(&plain, "COG", &["COMPRESS=JPEG"], &cloud);
    let pixel = ["--pixel", "3,3", "--value", "9"];
    let (code, errors) = edit(&[&["cloud.tif", "new.tif"], &pixel[..]].concat());
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        errors.contains("the new file is stored as JPEG or WebP")
            && errors.contains("the new file is not cloud-optimized any more"),
        "{errors}"
    );
    let (code, errors) = edit(&["cloud.tif", "again.tif", "--metadata", "pilot=Kim"]);
    assert_eq!(code, Some(0), "{errors}");
    assert!(!errors.contains("detail"), "{errors}");
}

#[test]
fn an_option_is_refused_when_what_it_belongs_to_is_missing() {
    let (folder, path) = sample("sample.tif");
    let original = fs::read(&path).unwrap();
    let outline = "500000,4983000,501000,4983000,501000,4982000";
    let edit = ["edit", "sample.tif", "--in-place", "--everywhere"];
    for (arguments, option) in [
        (
            &[&edit[..], &["--value", "1", "--only-gaps"]].concat()[..],
            "--only-gaps",
        ),
        (
            &[&edit[..], &["--add", "1", "--distance", "5"]].concat(),
            "--distance",
        ),
        (
            &[&edit[..], &["--smooth", "1", "--distance", "5"]].concat(),
            "--fill",
        ),
        (
            &[&edit[..], &["--value", "1", "--area-crs", "4326"]].concat(),
            "--area-crs",
        ),
        (
            &[
                "convert",
                "sample.tif",
                "new.tif",
                "--polygons",
                "areas.shp",
                "--area-crs",
                "4326",
            ],
            "--area-crs",
        ),
        (
            &[
                "zones",
                "sample.tif",
                "--polygons",
                "areas.shp",
                "--zones-band",
                "1",
            ],
            "--zones-band",
        ),
        (
            &[
                "zones",
                "sample.tif",
                "--zones",
                "sample.tif",
                "--name",
                "field",
            ],
            "--name",
        ),
        (
            &[
                "volume",
                "sample.tif",
                "--level",
                "1",
                "--against-band",
                "1",
            ],
            "--against-band",
        ),
        (
            &[
                "volume",
                "sample.tif",
                "--base",
                "mean",
                "--outline",
                outline,
                "--against-band",
                "1",
            ],
            "--against-band",
        ),
        (
            &[
                "volume",
                "sample.tif",
                "--level",
                "1",
                "--outline",
                outline,
                "--name",
                "field",
            ],
            "--name",
        ),
        (
            &[
                "volume",
                "sample.tif",
                "--level",
                "1",
                "--polygons",
                "areas.shp",
                "--outline-crs",
                "4326",
            ],
            "--outline-crs",
        ),
    ] {
        let output = (geotiffy().args(arguments).current_dir(&folder))
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}: {errors}");
        assert!(errors.contains(option), "{errors}");
    }
    assert!(fs::read(&path).unwrap() == original);
}

#[test]
fn an_option_that_would_do_nothing_beside_the_others_is_refused() {
    let (folder, path) = sample("sample.tif");
    let original = fs::read(&path).unwrap();
    let point = json!({"type": "Feature", "properties": {}, "geometry": {"type": "Point", "coordinates": [3.0, 45.0, 10.0]}});
    fs::write(folder.path().join("point.geojson"), point.to_string()).unwrap();
    for case in [
        "edit --copy-from sample.tif --only-gaps|--only-gaps",
        "edit --level lowest --only-gaps|--only-gaps",
        "edit --smooth-keeping-edges 20 --distance 3|--distance",
        "edit --value 5 --meet-edge|--meet-edge",
        "edit --value 5 --copy-bands 1|--copy-bands",
        "edit --value 5 --spikes-within 3|--spikes-within",
        "edit --value 5 --keeping-edges-within 3|--keeping-edges-within",
        "edit --value 5 --keeping-edges-rounds 3|--keeping-edges-rounds",
        "edit --value 5 --keeping-edges-at-most 3|--keeping-edges-at-most",
        "edit --value 5 --polygons-layer roofs|--polygons-layer",
        "edit --value 5 --layer roofs|--layer",
        "edit --value 5 --separator comma|--separator",
        "convert sample.tif new.tif --overwrite --tile-name site|--tile-name",
        "rasterize point.geojson new.tif --pixel-size 1 --polygons areas.shp --area-crs 4326|--area-crs",
        "volume sample.tif --between 1,2 --against-band 3|--against-band",
        "flow sample.tif --filled new.tif --at-crs 4326|--at-crs",
        "flow sample.tif --filled new.tif --stream-area 1|--stream-area",
        "flow sample.tif --basins new.tif --most-streams 5|--most-streams",
        "heights point.geojson new.gpkg --from ellipsoid --to EGM2008 --record|--record",
        "heights point.geojson new.gpkg --from ellipsoid --to EGM2008 --compression lzw|--compression",
        "heights point.geojson --unit ft|--unit",
        "heights sample.tif --band 7|--band",
        "heights sample.tif --overwrite|--overwrite",
        "heights sample.tif --layout strips|--layout",
    ] {
        let (arguments, option) = case.split_once('|').unwrap();
        let mut command = geotiffy();
        match arguments.strip_prefix("edit ") {
            Some(change) => command
                .args(["edit", "sample.tif", "--in-place", "--everywhere"])
                .args(change.split(' ')),
            None => command.args(arguments.split(' ')),
        };
        let output = command.current_dir(&folder).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{arguments}: {errors}");
        let reason = errors.lines().next().unwrap_or_default();
        assert!(reason.contains(option), "{arguments}: {errors}");
    }
    assert!(fs::read(&path).unwrap() == original);
    assert!(!folder.path().join("new.tif").exists() && !folder.path().join("new.gpkg").exists());
}

#[test]
fn one_file_is_not_given_for_two_results_whatever_it_is_called() {
    let (folder, _path) = sample("sample.tif");
    fs::create_dir(folder.path().join("sub")).unwrap();
    let place = "501000,4982000";
    let mut cases = vec![
        "flow sample.tif --filled x.tif --drained sub/../x.tif".to_owned(),
        format!("flow sample.tif --streams x.gpkg --path-from {place} --path x.gpkg"),
        format!(
            "flow sample.tif --path-from {place} --path x.gpkg --drains-to {place} --watershed ./x.gpkg"
        ),
        format!("viewshed sample.tif --at {place} --seen x.tif --heights-needed ./x.tif"),
    ];
    if cfg!(windows) {
        cases.push("flow sample.tif --filled x.tif --drained X.TIF".to_owned());
    }
    for case in cases {
        let output = (geotiffy().args(case.split(' ')).arg("--overwrite"))
            .current_dir(&folder)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{case}: {errors}");
        let says = ["is given for two of the files", "name the same file"];
        assert!(
            says.iter().any(|it| errors.contains(it)),
            "{case}: {errors}"
        );
        let made = fs::read_dir(&folder).unwrap().count();
        assert_eq!(made, 2, "{case}");
    }
}

#[test]
fn the_bands_that_an_index_took_are_no_failure_when_nobody_reads_them() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("photo.tif");
    test_files::write_bytes(&photo, (30, 20, 3), (0.0, 0.0), 1.0, |x, _, band| {
        (x + 50 * band) as u8
    });
    let result = folder.path().join("vari.tif");
    let mut child = (geotiffy().args(["index", "vari"]).args([&photo, &result]))
        .args(["--band", "red=1", "--band", "green=2", "--band", "blue=3"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stderr.take());
    assert_eq!(child.wait().unwrap().code(), Some(0));
    assert!(result.exists());
}

#[test]
fn notes_that_nobody_reads_are_no_failure() {
    let folder = tempfile::tempdir().unwrap();
    let plain = folder.path().join("plain.tif");
    test_files::write_bytes(&plain, (600, 600, 3), (0.0, 0.0), 1.0, |x, _, _| x as u8);
    let photo = folder.path().join("photo.tif");
    test_files::write_as(&plain, "COG", &["COMPRESS=JPEG"], &photo);
    let mut child = (geotiffy().arg("edit").arg(&photo))
        .args(["--in-place", "--pixel", "3,3", "--value", "9"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stderr.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output), "1 pixel set to 9\n");
}

#[test]
fn values_for_each_band_are_all_named_unless_they_are_the_same() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("photo.tif");
    test_files::write_bytes(&photo, (20, 20, 3), (0.0, 0.0), 1.0, |x, _, _| x as u8);
    for (value, said) in [
        ("255,0,0", "255, 0, 0"),
        ("7,7,7", "7"),
        ("1,2,1", "1, 2, 1"),
        ("9", "9"),
    ] {
        let output = (geotiffy().arg("edit").arg(&photo))
            .args(["--in-place", "--pixel", "3,3", "--value", value])
            .output()
            .unwrap();
        assert_eq!(stdout(&output), format!("1 pixel set to {said}\n"));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_disk_that_fills_up_while_editing_leaves_the_file_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("large.tif");
    test_files::write_large(&path);
    let original = fs::read(&path).unwrap();
    // First the copy of the file is too large, then already what is kept of the changed pixels.
    for (place, value) in [
        (&["--pixel", "1,1"][..], "--value=1"),
        (&["--everywhere"], "--value=1"),
    ] {
        let output = Command::new("bash")
            .args(["-c", "trap '' XFSZ; ulimit -f 256; exec \"$0\" edit \"$@\""])
            .arg(env!("CARGO_BIN_EXE_geotiffy"))
            .arg(&path)
            .args(["--in-place", value])
            .args(place)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert!(
            errors.starts_with("error: ") && errors.lines().count() == 1,
            "{errors}"
        );
        assert!(errors.contains("File too large"), "{errors}");
        assert_eq!(unfinished(folder.path()), None);
        assert!(fs::read(&path).unwrap() == original);
    }
}

/// Red, green, blue and opacity of a PNG.
fn pixels(file: &Path) -> (usize, usize, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(file).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (info.width as usize, info.height as usize, rgba)
}

#[test]
fn a_folder_beside_the_program_keeps_what_it_downloads() {
    use test_files::tile_server::TileServer;

    let (folder, path) = sample("sample.tif");
    let program = Path::new(env!("CARGO_BIN_EXE_geotiffy"));
    let portable = folder.path().join("USB stick é");
    fs::create_dir_all(portable.join("geotiffy-settings")).unwrap();
    let copy = portable.join(program.file_name().unwrap());
    fs::copy(program, &copy).unwrap();

    let server = TileServer::of_tiles();
    let output = Command::new(&copy)
        .env_remove("GEOTIFFY_SETTINGS")
        // Where the tiles would go if the folder were overlooked: not among the user's own.
        .env("LOCALAPPDATA", folder.path())
        .env("XDG_CACHE_HOME", folder.path())
        .env("HOME", folder.path())
        .arg("picture")
        .arg(&path)
        .arg(folder.path().join("map.png"))
        .args(["--basemap", &server.url()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let tiles = portable.join("geotiffy-settings/cache/tiles");
    assert!(fs::read_dir(tiles).unwrap().next().is_some());
}

#[test]
fn picture_draws_a_basemap_under_a_file_from_tiles_it_downloads_once() {
    use test_files::tile_server::TileServer;

    let (folder, path) = sample("sample.tif");
    let holes: Vec<(usize, usize)> = (10..20)
        .flat_map(|y| (30..40).map(move |x| (x, y)))
        .collect();
    test_files::make_holes(&path, &holes);
    let at = |name: &str| folder.path().join(name);
    let server = TileServer::of_tiles();
    let draw = |result: &str, more: &[&str]| {
        let output = geotiffy()
            .env("GEOTIFFY_SETTINGS", at("settings.ron"))
            .arg("picture")
            .arg(&path)
            .arg(at(result))
            .args(more)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    assert_eq!(draw("plain.png", &[]), (Some(0), String::new()));
    let url = server.url();
    assert_eq!(
        draw("tiles.png", &["--basemap", &url]),
        (Some(0), String::new())
    );
    let (width, height, plain) = pixels(&at("plain.png"));
    let (_, _, tiles) = pixels(&at("tiles.png"));
    assert_eq!((width, height), (300, 200));
    for (at, (plain, tiles)) in plain.chunks(4).zip(tiles.chunks(4)).enumerate() {
        let (x, y) = (at % width, at / width);
        match holes.contains(&(x, y)) {
            true => assert_eq!((plain[3], tiles[3]), (0, 255), "{x}, {y}"),
            false => assert_eq!(plain, tiles, "{x}, {y}"),
        }
    }
    // The tiles are kept beside the settings, and a second picture takes them from there.
    let asked = server.requests().len();
    assert!(asked > 0);
    assert!(at("cache").join("tiles").is_dir());
    assert_eq!(
        draw("again.png", &["--basemap", &url]),
        (Some(0), String::new())
    );
    assert_eq!(server.requests().len(), asked);
    assert_eq!(
        fs::read(at("again.png")).unwrap(),
        fs::read(at("tiles.png")).unwrap()
    );

    let (code, errors) = draw("no.png", &["--basemap", "esri"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("there is no basemap esri: choose openstreetmap or sentinel-2-cloudless"),
        "{errors}"
    );
    let (code, errors) = draw(
        "no.png",
        &["--basemap", "ftp://example.org/{z}/{x}/{y}.png"],
    );
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("starts with https:// or http://"),
        "{errors}"
    );
    let unplaced = at("unplaced.tif");
    test_files::write_half_hidden(&unplaced, Hiding::Mask);
    let output = geotiffy()
        .env("GEOTIFFY_SETTINGS", at("settings.ron"))
        .args([
            "picture",
            unplaced.to_str().unwrap(),
            at("no.png").to_str().unwrap(),
            "--basemap",
            &url,
        ])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        errors.contains("unplaced.tif: it has no coordinate system"),
        "{errors}"
    );
    assert!(!at("no.png").exists());
}

/// `127.0.0.1` is this computer, under a name that Windows takes for another one: nothing leaves it.
#[cfg(windows)]
#[test]
fn picture_opens_files_of_a_project_on_other_computers_only_when_allowed() {
    let (folder, _path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let layer = |file: &str, is_shown: bool| {
        json!({"file": file, "name": "Sample", "shown": is_shown, "opacity": 1.0,
               "style": {"geotiffy_style": 1, "show": {"relief": {"band": 1, "light": {"direction": 315, "height": 45, "exaggeration": 1}}}}})
    };
    let file = at("map.geotiffy");
    let draw = |far: &str, is_shown: bool, more: &[&str]| {
        let layers = [layer("sample.tif", true), layer(far, is_shown)];
        let project = json!({"geotiffy_project": 1, "crs": null, "view": null, "layers": layers});
        fs::write(&file, project.to_string()).unwrap();
        let mut command = geotiffy();
        command.arg("picture").arg(&file).arg(at("map.png"));
        let output = command.args(more).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let far = r"\\127.0.0.1\no-such-share\far.tif";
    for (far, is_shown) in [
        (far, true),
        (far, false),
        ("//127.0.0.1/no-such-share/far.tif", true),
    ] {
        let (code, errors) = draw(far, is_shown, &[]);
        assert_eq!(code, Some(1), "{far}");
        assert!(
            errors.contains("other computers: 127.0.0.1. If you trust it, give --other-computers"),
            "{errors}"
        );
        assert!(!at("map.png").exists());
    }

    let (code, errors) = draw(far, true, &["--other-computers"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("cannot draw") && errors.contains("no-such-share"),
        "it was looked for: {errors}"
    );
    let allowed = draw(far, false, &["--other-computers"]);
    assert_eq!(allowed, (Some(0), String::new()));
    assert!(at("map.png").exists());
}

#[test]
fn picture_of_a_project_leaves_out_a_service_it_names_but_draws_one_it_is_given() {
    use test_files::tile_server::TileServer;

    let (folder, path) = sample("sample.tif");
    let at = |name: &str| folder.path().join(name);
    let server = TileServer::of_tiles();
    // The view is wider than the file, so that the basemap shows beside it.
    let project = json!({
        "geotiffy_project": 2,
        "crs": {"name": "WGS 84 / UTM zone 31N", "epsg": 32631},
        "view": {"west": 499_000.0, "south": 4_980_000.0, "east": 504_000.0, "north": 4_984_000.0},
        "layers": [
            {"file": path.file_name().unwrap().to_str().unwrap(), "name": "Sample", "shown": true, "opacity": 1.0,
             "style": {"geotiffy_style": 1, "show": {"relief": {"band": 1, "light": {"direction": 315, "height": 45, "exaggeration": 1}}}}},
            {"name": "Mine", "shown": true, "opacity": 1.0,
             "basemap": {"name": "Mine", "address": server.url(), "finest_level": 18, "credit": "© mine"}},
        ],
    });
    let file = at("map.geotiffy");
    fs::write(&file, project.to_string()).unwrap();
    let output = geotiffy()
        .env("GEOTIFFY_SETTINGS", at("settings.ron"))
        .args([
            "picture",
            file.to_str().unwrap(),
            at("map.png").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert!(
        errors.contains("note: the basemap Mine is left out: it is a service that a user added"),
        "{errors}"
    );
    assert!(
        server.requests().is_empty(),
        "a project alone never connects"
    );
    let (_, _, alone) = pixels(&at("map.png"));
    assert_eq!(alone[3], 0, "the top left corner lies beside the file");

    let output = geotiffy()
        .env("GEOTIFFY_SETTINGS", at("settings.ron"))
        .args([
            "picture",
            file.to_str().unwrap(),
            at("under.png").to_str().unwrap(),
            "--basemap",
            &server.url(),
        ])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert!(!server.requests().is_empty());
    assert!(
        !errors.contains("credit"),
        "a service without a credit asks for none: {errors}"
    );
    let (_, _, under) = pixels(&at("under.png"));
    assert_eq!(under[3], 255, "the basemap given shows beside the file");
}

#[test]
fn licences_prints_the_terms_of_geotiffy_and_the_notices_of_what_is_inside() {
    let output = geotiffy().arg("licences").output().unwrap();
    assert!(output.status.success());
    let text = stdout(&output);
    for expected in [
        "MIT License\n",
        "Apache License\n",
        "GDAL/OGR Licensing\n",
        "Essentially all work was\ndone by Gerald Evenden",
        "This software is based in part on the work of the Independent JPEG Group.",
        "Sam Leffler",
        "Natural Resources Canada",
        "UBUNTU FONT LICENCE",
        "Fabio Crameri",
        "egui 0.",
    ] {
        assert!(text.contains(expected), "{expected:?} is missing");
    }
}

/// `cargo xtask notices` writes them, and is easily forgotten when a library changes.
#[test]
fn every_rust_library_in_the_program_has_a_notice_for_its_version() {
    let tree = Command::new(env!("CARGO"))
        .args(["tree", "--locked", "--offline", "--package", "geotiffy"])
        .args(["--edges", "normal", "--prefix", "none", "--format", "{p}"])
        .output()
        .unwrap();
    assert!(tree.status.success(), "{tree:?}");
    let tree = stdout(&tree);
    // "name v1.2.3", and the folder behind it when it is one of ours.
    let libraries = tree
        .lines()
        .filter(|line| !line.contains(" (/") && !line.contains(":\\"));
    let names: std::collections::BTreeSet<String> = libraries
        .filter_map(|line| {
            let mut words = line.split(' ');
            let name = words.next()?;
            Some(format!("{name} {}", words.next()?.strip_prefix('v')?))
        })
        .collect();
    assert!(names.len() > 100, "{names:?}");
    let notices = geotiffy_core::LICENCES.replace('\n', " ");
    let missing: Vec<&String> = names
        .iter()
        .filter(|name| {
            !notices.contains(&format!("{name},")) && !notices.contains(&format!("{name} ="))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "run `cargo xtask notices`: {missing:?} are missing"
    );
}

#[test]
fn compared_files_that_differ_have_an_exit_code_of_their_own() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().arg("compare").args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let transform = [500_000.0, 10.0, 0.0, 4_983_000.0, 0.0, -10.0];
    let write = |name: &str, values: &[f32]| {
        let path = at(name);
        test_files::write_numbers(Path::new(&path), (2, 2), values);
        test_files::lie_at(Path::new(&path), 32631, &transform);
        path
    };
    let old = write("old.tif", &[1.0, 2.0, 3.0, f32::NAN]);
    let new = write("new.tif", &[1.0, 2.0, 2.5, f32::NAN]);

    let (code, text, errors) = run(&[&old, &old]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(text.starts_with("The files are the same\n"), "{text}");
    let (code, text, errors) = run(&[&old, &new]);
    assert_eq!((code, errors.as_str()), (Some(3), ""));
    for expected in [
        "The files differ\n",
        "Size                  2 x 2 pixels\n",
        "Place                 from 500000, 4983000 in pixels of 10 x 10\n",
        "Coordinate system     WGS 84 / UTM zone 31N (EPSG:32631)\n",
        "  Pixels in both      3\n",
        "  Different           1 (33.33%)\n",
        "  Largest difference  -0.5 at 500005, 4982985 (column 0, row 1)\n",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    let (code, text, _) = run(&[&old, &new, "--tolerance", "0.5"]);
    assert_eq!(code, Some(0));
    assert!(
        text.starts_with("The files are the same within 0.5\n"),
        "{text}"
    );

    let (code, text, _) = run(&[&old, &new, "--json"]);
    assert_eq!(code, Some(3));
    let found: Value = serde_json::from_str(&text).unwrap();
    let largest =
        json!({ "difference": -0.5, "column": 0, "row": 1, "x": 500_005.0, "y": 4_982_985.0 });
    assert_eq!(found["bands"][0]["largest"], largest);
    let band = &found["bands"][0];
    let counts = ["pixels", "different", "only_first", "only_second"].map(|name| &band[name]);
    assert_eq!(counts, [&json!(3), &json!(1), &json!(0), &json!(0)]);
    for (name, expected) in [
        ("same", false),
        ("same_size", true),
        ("same_place", true),
        ("same_crs", true),
        ("same_number_of_bands", true),
        ("resampled", false),
    ] {
        assert_eq!(found[name], expected, "{name}");
    }
    assert_eq!(
        (&found["obstacle"], &found["tolerance"]),
        (&Value::Null, &json!(0.0))
    );

    // What reads the same is not left at that.
    let turned = write("turned.tif", &[1.0, 2.0, 3.0, f32::NAN]);
    let transform = [500_000.0, 10.0, 0.0, 4_982_980.0, 0.0, 10.0];
    test_files::lie_at(Path::new(&turned), 32631, &transform);
    let (code, text, _) = run(&[&old, &turned]);
    assert_eq!(code, Some(3));
    assert!(
        text.contains(" in both, but turned or mirrored\n"),
        "{text}"
    );

    // A failure is not a difference.
    let (code, _, errors) = run(&[&old, &at("missing.tif")]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("missing.tif"), "{errors}");
    for wrong in ["-1", "much", "NaN"] {
        assert_eq!(run(&[&old, &new, "--tolerance", wrong]).0, Some(2));
    }
}

#[test]
fn the_rasters_of_a_geopackage_are_listed_and_read_by_their_names() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).display().to_string();
    let (ground, photo, site) = (at("ground.tif"), at("photo.tif"), at("site.gpkg"));
    let corner = (500_000.0, 4_983_000.0);
    test_files::write_hills(Path::new(&ground), 32631, corner, (10.0, -10.0));
    let greys: Vec<u8> = (0..60 * 100).map(|index| (index % 251) as u8).collect();
    test_files::write_numbers(Path::new(&photo), (100, 60), &greys);
    test_files::lie_at(
        Path::new(&photo),
        32631,
        &[corner.0, 30.0, 0.0, corner.1, 0.0, -30.0],
    );
    test_files::add_to_geopackage(Path::new(&site), "ground", "TIFF", Path::new(&ground));
    test_files::add_to_geopackage(Path::new(&site), "photo", "PNG", Path::new(&photo));
    let wells = test_files::PackageLayer {
        name: "wells",
        epsg: Some(4326),
        shapes: test_files::OGRwkbGeometryType::wkbPoint,
        features: &[("POINT (3 45)", "north", 7)],
    };
    test_files::add_to_layers(Path::new(&site), &[wells]);
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8(output.stderr.clone()).unwrap();
        (output.status.code(), stdout(&output), errors)
    };
    let before = fs::read(&site).unwrap();

    let (code, printed, _) = run(&["info", &site, "--json"]);
    assert_eq!(code, Some(0));
    let found: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(found["layers"].as_array().unwrap().len(), 1);
    let utm = json!({ "name": "WGS 84 / UTM zone 31N", "epsg": 32631 });
    let expected = json!([
        { "name": "ground", "width": 300, "height": 200, "bands": 1, "crs": utm },
        { "name": "photo", "width": 100, "height": 60, "bands": 1, "crs": utm },
    ]);
    assert_eq!(found["rasters"], expected);
    let (_, text, _) = run(&["info", &site]);
    for line in [
        "Layers        1",
        "Rasters       2",
        "Raster 1      ground: 300 x 200 pixels, 1 band, WGS 84 / UTM zone 31N (EPSG:32631)",
    ] {
        assert!(text.lines().any(|it| it == line), "{text}");
    }

    // One of them is described as a file with one raster is.
    let json_of = |arguments: &[&str]| -> Value {
        let (code, printed, errors) = run(arguments);
        assert_eq!(code, Some(0), "{errors}");
        serde_json::from_str(&printed).unwrap()
    };
    let own = json_of(&["info", &ground, "--json"]);
    let packed = json_of(&["info", &site, "--json", "--layer", "ground"]);
    assert_eq!(
        (&own["layer"], &packed["layer"]),
        (&Value::Null, &json!("ground"))
    );
    assert_eq!(packed["format"], json!("GeoPackage"));
    for name in ["width", "height", "crs", "placement"] {
        assert_eq!(packed[name], own[name], "{name}");
    }
    let (_, text, _) = run(&["info", &site, "--layer", "ground"]);
    assert!(
        text.lines().any(|it| it == "Raster        ground"),
        "{text}"
    );
    let (code, _, errors) = run(&["info", &site, "--layer", "roads"]);
    assert_eq!(code, Some(1));
    let all = "it has no layer roads: it has wells, ground (a raster), photo (a raster)";
    assert!(errors.contains(all), "{errors}");

    // Its values are those of the file that it was made from.
    let own = json_of(&["stats", &ground, "--json"]);
    let packed = json_of(&["stats", &site, "--layer", "ground", "--json"]);
    assert_eq!(packed["bands"], own["bands"]);
    let (code, _, errors) = run(&["stats", &site]);
    assert_eq!(code, Some(1));
    let which = "it has 2 rasters, of which one has to be named: ground, photo";
    assert!(errors.contains(which), "{errors}");
    let (code, _, errors) = run(&["stats", &ground, "--layer", "ground"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("only the rasters of a GeoPackage, KML or KMZ have names"),
        "{errors}"
    );

    let (copy, again) = (at("copy.tif"), at("again.tif"));
    assert_eq!(
        run(&["convert", &site, &copy, "--layer", "ground"]).0,
        Some(0)
    );
    assert_eq!(run(&["convert", &ground, &again]).0, Some(0));
    assert_eq!(
        json_of(&["compare", &copy, &ground, "--json"])["same"],
        json!(true)
    );

    // A picture shows the one that is named, as that of its own file looks, or the layer of that name.
    let (own, packed, points) = (at("own.png"), at("packed.png"), at("points.png"));
    assert_eq!(run(&["picture", &ground, &own, "--size", "120"]).0, Some(0));
    let drawn = run(&[
        "picture", &site, &packed, "--size", "120", "--layer", "ground",
    ]);
    assert_eq!(drawn.0, Some(0), "{}", drawn.2);
    assert!(fs::read(&own).unwrap() == fs::read(&packed).unwrap());
    let drawn = run(&[
        "picture", &site, &points, "--size", "120", "--layer", "wells",
    ]);
    assert_eq!(drawn.0, Some(0), "{}", drawn.2);
    let (code, _, errors) = run(&["picture", &site, &at("no.png")]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("it has 3 layers, of which one has to be named"),
        "{errors}"
    );

    // A file with one raster needs no name, for any command.
    let alone = at("alone.gpkg");
    test_files::add_to_geopackage(Path::new(&alone), "heights", "TIFF", Path::new(&ground));
    let lines = at("lines.gpkg");
    let drawn = run(&["contours", &alone, &lines, "--interval", "50"]);
    assert_eq!(drawn.0, Some(0), "{}", drawn.2);
    let (code, _, errors) = run(&["edit", &alone, "--in-place", "--everywhere", "--value", "1"]);
    assert_eq!(code, Some(1), "{errors}");
    assert!(
        errors.contains("a raster of a GeoPackage is only read"),
        "{errors}"
    );
    assert!(fs::read(&site).unwrap() == before);
    assert!(!Path::new(&format!("{site}-wal")).exists());
}

#[test]
fn the_pictures_of_a_kmz_are_listed_and_read_by_their_names() {
    let folder = tempfile::tempdir().unwrap();
    let site = folder.path().join("site.kmz");
    let kml = "<kml><Document><Folder><name>Wells</name><Placemark><Point><coordinates>4,45.5</coordinates></Point>\
               </Placemark></Folder><GroundOverlay><name>Photo</name><Icon><href>files/photo.png</href></Icon><LatLonBox>\
               <north>46</north><south>45</south><east>5</east><west>3</west></LatLonBox></GroundOverlay></Document></kml>";
    let photo = test_files::png(4, 2, |x, y| match (x, y) {
        (0, 0) => [255, 0, 0],
        _ => [100, 100, 100],
    });
    test_files::write_zip(
        &site,
        &[("doc.kml", kml.as_bytes()), ("files/photo.png", &photo)],
    );
    let before = fs::read(&site).unwrap();
    let run = |arguments: &[&str]| {
        let output = geotiffy()
            .args(arguments)
            .current_dir(folder.path())
            .output()
            .unwrap();
        let errors = String::from_utf8(output.stderr.clone()).unwrap();
        (output.status.code(), stdout(&output), errors)
    };
    let json_of = |arguments: &[&str]| -> Value {
        let (code, printed, errors) = run(arguments);
        assert_eq!(code, Some(0), "{errors}");
        serde_json::from_str(&printed).unwrap()
    };

    let found = json_of(&["info", "site.kmz", "--json"]);
    let degrees = json!({ "name": "WGS 84", "epsg": 4326 });
    let expected =
        json!([{ "name": "Photo", "width": 4, "height": 2, "bands": 3, "crs": degrees }]);
    assert_eq!(
        (found["format"].clone(), found["rasters"].clone()),
        (json!("KMZ"), expected)
    );
    let told = json_of(&["info", "site.kmz", "--json", "--layer", "Photo"]);
    assert_eq!(
        (&told["format"], &told["layer"]),
        (&json!("KMZ"), &json!("Photo"))
    );
    let placement = &told["placement"];
    let sides = ["west", "south", "east", "north"].map(|side| placement[side].as_f64().unwrap());
    assert_eq!(sides, [3.0, 45.0, 5.0, 46.0]);

    // Drawn as a photo is, and copied to a GeoTIFF file that lies where it does.
    let drawn = run(&[
        "picture",
        "site.kmz",
        "photo.png",
        "--layer",
        "Photo",
        "--size",
        "40",
    ]);
    assert_eq!(drawn.0, Some(0), "{}", drawn.2);
    let decoder = png::Decoder::new(std::io::BufReader::new(
        fs::File::open(folder.path().join("photo.png")).unwrap(),
    ));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (4, 2));
    assert_eq!(
        (&pixels[..4], &pixels[pixels.len() - 4..]),
        (&[255, 0, 0, 255][..], &[100, 100, 100, 255][..])
    );
    let copied = run(&["convert", "site.kmz", "photo.tif", "--layer", "Photo"]);
    assert_eq!(copied.0, Some(0), "{}", copied.2);
    let copy = json_of(&["info", "photo.tif", "--json"]);
    assert_eq!((&copy["placement"], &copy["crs"]), (placement, &degrees));

    // Its only picture needs no name, and is only read.
    let (code, _, errors) = run(&[
        "edit",
        "site.kmz",
        "--in-place",
        "--everywhere",
        "--value",
        "1",
    ]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("a raster of a KMZ is only read"),
        "{errors}"
    );
    let (code, _, errors) = run(&["overviews", "site.kmz"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("a picture of a KML or KMZ is only read"),
        "{errors}"
    );
    assert!(fs::read(&site).unwrap() == before);
}

#[test]
fn sections_measure_the_cut_and_fill_across_a_line_and_draw_the_sections() {
    use test_files::{GROUND_CORNER as CORNER, write_ground};
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let (before, after) = (at("before.tif"), at("after.tif"));
    write_ground(
        Path::new(&before),
        CORNER,
        1.0,
        (300, 300),
        (0.0, 0.0),
        |_, _| 0.0,
    );
    // Lowered in the west, raised in the east, evenly from 1.6 m down to 2.4 m up.
    write_ground(
        Path::new(&after),
        CORNER,
        1.0,
        (300, 300),
        (0.0, 0.0),
        |x, _| (x - 130.0) / 50.0,
    );
    let line = format!(
        "{},{y},{},{y}",
        CORNER.0 + 50.0,
        CORNER.0 + 250.0,
        y = CORNER.1 - 150.0
    );
    let both = [
        "sections", &before, &after, "--line", &line, "--every", "20", "--width", "60",
    ];
    let near = |value: &Value, wanted: f64, within: f64| {
        (value.as_f64().unwrap() - wanted).abs() <= within
    };

    let output = geotiffy().args(both).output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    let text = stdout(&output);
    assert!(
        text.starts_with("Line          200.080 m long, 12 sections 20 m apart and 60 m wide\n"),
        "{text}"
    );
    assert!(text.contains("\nSurfaces      1 before ("), "{text}");
    for label in ["Cut", "Fill"] {
        let line = text.lines().find(|line| line.starts_with(label)).unwrap();
        assert!(
            line.contains(" m³ from the sections, ")
                && line.ends_with(" m³ from every pixel between them"),
            "{text}"
        );
    }
    let rows: Vec<&str> = text
        .lines()
        .skip_while(|line| !line.starts_with("Section"))
        .collect();
    assert_eq!(rows.len(), 13, "{text}");
    assert!(
        rows[0].contains("before on the line") && rows[0].contains("Cut m²"),
        "{text}"
    );
    assert!(
        rows[1].starts_with("1        0.000 ") && !rows[1].contains("no data"),
        "{text}"
    );

    let mut json_arguments = both.to_vec();
    json_arguments.push("--json");
    let found = run_json(&json_arguments);
    let sections = found["sections"].as_array().unwrap();
    assert_eq!(sections.len(), 12);
    assert_eq!(
        (&sections[0]["number"], &sections[0]["along"]),
        (&json!(1), &json!(0.0))
    );
    assert!(
        near(&sections[0]["left"][1], CORNER.1 - 120.0, 0.05),
        "{}",
        sections[0]
    );
    let points = sections[0]["points"].as_array().unwrap();
    assert!(
        near(&points[0]["offset"], -30.0, 1e-6)
            && points[0]["values"].as_array().unwrap().len() == 2
    );
    // The first section lies where the ground went 1.6 m down.
    assert!(
        near(&sections[0]["cut_area"], 96.0, 1.0) && near(&sections[0]["fill_area"], 0.0, 1e-9)
    );
    let volumes = &found["volumes"];
    let (cut, fill) = (3840.0 / 0.9996, 8640.0 / 0.9996);
    assert!(
        near(&volumes["cut"], cut, cut * 0.015) && near(&volumes["fill"], fill, fill * 0.015),
        "{volumes}"
    );
    for (grid, sections) in [("grid_cut", "cut"), ("grid_fill", "fill")] {
        let wanted = volumes[sections].as_f64().unwrap();
        assert!(near(&volumes[grid], wanted, wanted * 0.015), "{volumes}");
    }
    assert_eq!(
        (&found["crossing"], &found["in_metres"]),
        (&json!([]), &json!(true))
    );

    // One surface: its heights, and no cut or fill.
    let one = run_json(&[
        "sections", &before, "--line", &line, "--every", "100", "--width", "10", "--json",
    ]);
    assert!(
        one["volumes"].is_null() && one["sections"][0]["cut_area"].is_null(),
        "{one}"
    );
    assert_eq!(one["sections"].as_array().unwrap().len(), 4);

    let mut csv_arguments = both.to_vec();
    csv_arguments.push("--csv");
    let csv = stdout(&geotiffy().args(&csv_arguments).output().unwrap());
    assert!(
        csv.starts_with("section,along,offset,x,y,before,after\n1,0,-30,"),
        "{}",
        &csv[..200]
    );

    let drawing = at("sections.dxf");
    let mut drawing_arguments = both.to_vec();
    drawing_arguments.extend(["--drawing", &drawing]);
    let output = geotiffy().args(&drawing_arguments).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let drawn = std::fs::read_to_string(&drawing).unwrap();
    assert!(
        drawn.contains("\nTEXT\n") && drawn.contains("\n  1\nSection 1 at 0\n"),
        "a drawing without texts"
    );
    // In metres, where the surfaces are.
    assert!(
        drawn.contains("\n$INSUNITS\n 70\n6\n"),
        "a drawing in other units"
    );
    // Not over the old one, unless asked.
    let output = geotiffy().args(&drawing_arguments).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    drawing_arguments.push("--overwrite");
    assert_eq!(
        geotiffy()
            .args(&drawing_arguments)
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );

    let output = geotiffy()
        .args([
            "sections", &before, "--line", &line, "--every", "0", "--width", "10",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("distance between sections"), "{errors}");
}

#[test]
fn terrain_over_a_distance_and_curvatures_are_made_from_the_command_line() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let done = (Some(0), String::new());
    // A dome of 1000 m, whose curvature is a thousandth of a metre everywhere.
    let dome = at("dome.tif");
    let (radius, side) = (1000.0_f64, 101);
    test_files::write_surface(Path::new(&dome), (side, side), 5.0, |column, row| {
        let away = ((column as f64 - 50.0) * 5.0).hypot((row as f64 - 50.0) * 5.0);
        ((radius * radius - away * away).sqrt() - 800.0) as f32
    });
    let mean = at("mean.tif");
    let made = ["terrain", "mean-curvature", &dome, &mean, "--over", "25"];
    assert_eq!(run(&made), done);
    let info = run_json(&["info", &mean, "--json"]);
    assert_eq!(info["bands"][0]["unit"], "1/m");
    let stats = run_json(&["stats", &mean, "--json"]);
    let found = stats["bands"][0]["mean"].as_f64().unwrap();
    assert!((found * radius - 1.0).abs() < 0.02, "{found}");
    for what in ["profile-curvature", "plan-curvature"] {
        let new = at(&format!("{what}.tif"));
        assert_eq!(run(&["terrain", what, &dome, &new]), done, "{what}");
    }

    let (code, errors) = run(&["terrain", "roughness", &dome, &at("no.tif"), "--over", "25"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--over is for slope"), "{errors}");
    let (code, errors) = run(&["terrain", "slope", &dome, &at("no.tif"), "--over", "1"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("less than the side of a pixel, 5 m"),
        "{errors}"
    );
}

#[test]
fn a_statistic_around_each_pixel_is_made_from_the_command_line() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let done = (Some(0), String::new());
    // Each pixel holds its column, and within 5.5 m of one are those above, below and on each side of it, but not those
    // on its corners.
    let ramp = at("ramp.tif");
    test_files::write_surface(Path::new(&ramp), (40, 30), 5.0, |column, _| column as f32);
    let range = at("range.tif");
    let made = ["around", "range", &ramp, &range, "--within", "5.5"];
    assert_eq!(run(&made), done);
    let stats = run_json(&["stats", &range, "--json"]);
    let band = &stats["bands"][0];
    assert_eq!(
        (&band["lowest"], &band["highest"]),
        (&json!(1.0), &json!(2.0))
    );
    let unit = |file: &str| run_json(&["info", file, "--json"])["bands"][0]["unit"].clone();
    assert_eq!(unit(&range), unit(&ramp));

    let (code, errors) = run(&[
        "around",
        "most-common",
        &ramp,
        &at("no.tif"),
        "--within",
        "5",
    ]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("bands of whole numbers"), "{errors}");
    let (code, errors) = run(&["around", "mean", &ramp, &at("no.tif")]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--within"), "{errors}");
}

#[test]
fn rain_fills_ponds_in_part_and_soaks_into_soft_ground() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // Ground that falls 1 % to the west, on pixels of 10 cm, with a basin 30 cm deep and 4 m wide. All of it is a lawn.
    let (site, picture, soft) = (at("site.tif"), at("picture.tif"), at("soft.tif"));
    test_files::write_surface(Path::new(&site), (300, 160), 0.1, |column, row| {
        match (40..80).contains(&column) && (60..100).contains(&row) {
            true => 0.04 - 0.3,
            false => column as f32 * 0.001,
        }
    });
    let (west, north) = test_files::GROUND_CORNER;
    let transform = [west, 0.1, 0.0, north, 0.0, -0.1];
    test_files::write_rgba(Path::new(&picture), (300, 160), transform, 32631, |_, _| {
        [90, 130, 60, 255]
    });
    let near = |value: &Value, wanted: f64| {
        let value = value.as_f64().unwrap();
        assert!((value / wanted - 1.0).abs() < 2e-3, "{value} for {wanted}");
    };
    let ponds = ["ponds", &site, "--as-is", "--json"];
    let dry = run_json(&ponds);
    assert_eq!(
        (&dry["rain"], &dry["ponds"][0]["after_rain"]),
        (&Value::Null, &Value::Null)
    );
    let wet = run_json(&[&ponds[..], &["--rain", "10"]].concat());
    // The basin gets the rain of the strip east of it, with a pixel more on each side.
    let gets = 26.1 * 4.2 * 0.01;
    near(&wet["ponds"][0]["after_rain"]["volume"], gets);
    near(&wet["ponds"][0]["after_rain"]["depth"], gets / 16.0);
    near(&wet["rain"]["fell"], 30.0 * 16.0 * 0.01);
    near(&wet["rain"]["left"], 4.8 - gets);
    assert_eq!(wet["rain"]["soaked"], json!(0.0));
    // The full pond is described as without rain.
    assert_eq!(wet["ponds"][0]["volume"], dry["ponds"][0]["volume"]);

    assert_eq!(run(&["soft-ground", &picture, &soft]).0, Some(0));
    for told in [["--picture", &picture], ["--soft", &soft]] {
        let half = run_json(&[&ponds[..], &["--rain", "10", "--soaks", "50"], &told].concat());
        near(&half["rain"]["soaked"], 2.4);
        near(&half["ponds"][0]["after_rain"]["volume"], gets / 2.0);
    }

    let result = at("water.gpkg");
    let (code, text, errors) = run(&["ponds", &site, &result, "--as-is", "--rain", "10"]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(text.contains("\nOf 4.8"), "{text}");
    assert!(text.contains("0 of 1 are full."), "{text}");
    assert!(text.contains(" % full: 0.069 deep on 16.0"), "{text}");
    let drawn = run_json(&["info", &result, "--json"]);
    assert_eq!(drawn["layers"][0]["features"], json!(1));
    let (_, text, _) = run(&["ponds", &site, "--as-is", "--rain", "500"]);
    assert!(text.contains("m³, full, at "), "{text}");
    // Without rain there is nothing to draw.
    let none = at("none.gpkg");
    let (code, text, errors) = run(&["ponds", &site, &none, "--as-is", "--rain", "0"]);
    assert_eq!(code, Some(0));
    assert!(errors.contains("no file was written"), "{errors}");
    assert!(text.contains("m³, dry, at "), "{text}");
    assert!(!Path::new(&none).exists());

    for (wrong, code, why) in [
        (&["--rain", "-1"][..], 1, "0 or more"),
        (
            &["--rain", "1", "--soaks", "120", "--soft", &soft],
            1,
            "0 to 100 %",
        ),
        (&["--rain", "1", "--soaks", "50"], 2, "--picture"),
        (&["--rain", "1", "--soft", &soft], 2, "--soaks"),
        (&["--soaks", "50", "--soft", &soft], 2, "--rain"),
    ] {
        let (found, _, errors) = run(&[&ponds[..], wrong].concat());
        assert_eq!(found, Some(code), "{wrong:?}: {errors}");
        assert!(errors.contains(why), "{wrong:?}: {errors}");
    }
}

#[test]
fn what_was_seen_on_site_goes_from_a_layer_to_the_ponds_their_file_and_the_report() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // Two basins with upright sides in ground that falls to the west: 30 cm deep on 4 x 4 m, and 10 cm on 2 x 2 m.
    let site = at("site.tif");
    test_files::write_surface(Path::new(&site), (300, 160), 0.1, |column, row| {
        let within = |left: usize, top: usize, side: usize| {
            (left..left + side).contains(&column) && (top..top + side).contains(&row)
        };
        match () {
            () if within(40, 60, 40) => 0.04 - 0.3,
            () if within(230, 70, 20) => 0.23 - 0.1,
            () => column as f32 * 0.001,
        }
    });
    // Somebody drew a square in the small basin and one on the slope, and typed what was seen.
    let (west, north) = test_files::GROUND_CORNER;
    let square = |column: f64, row: f64, seen: &str| {
        let (x, y) = (west + column * 0.1, north - row * 0.1);
        let (east, south) = (x + 0.5, y - 0.5);
        format!(
            r#"{{"type":"Feature","properties":{{{seen}}},"geometry":{{"type":"Polygon","coordinates":[[[{x},{y}],[{east},{y}],[{east},{south}],[{x},{south}],[{x},{y}]]]}}}}"#
        )
    };
    let seen = at("seen.geojson");
    let typed = format!(
        r#"{{"type":"FeatureCollection","crs":{{"type":"name","properties":{{"name":"EPSG:32631"}}}},"features":[{},{}]}}"#,
        square(
            235.0,
            75.0,
            r#""state":"Confirmed","measured":0.04,"on_path":1,"note":"by the door""#
        ),
        square(150.0, 20.0, r#""state":"not there""#),
    );
    fs::write(&seen, typed).unwrap();
    let (result, report) = (at("ponds.gpkg"), at("ponds.html"));
    let with_checks = ["ponds", &site, "--as-is", "--checked", &seen];
    let (code, text, errors) =
        run(&[&with_checks[..], &[&result, "--report", &report, "--json"]].concat());
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        errors.contains("1 of the places that were looked at on site hold no pond now"),
        "{errors}"
    );
    let found: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(found["not_found"], json!(1));
    assert_eq!(found["ponds"][0]["seen"], Value::Null);
    let wanted =
        json!({ "state": "confirmed", "measured": 0.04, "on_path": true, "note": "by the door" });
    assert_eq!(found["ponds"][1]["seen"], wanted);
    let page = fs::read_to_string(&report).unwrap();
    for part in [
        "<h2>Places for ice</h2>",
        "4.0 cm, measured on site",
        "by the door",
        "1 place that was looked at",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    assert!(!page.contains(folder.path().to_str().unwrap()));
    // The file of the ponds says it too, and gives it back.
    let again = run_json(&["ponds", &site, "--as-is", "--checked", &result, "--json"]);
    assert_eq!(
        (&again["ponds"][1]["seen"], &again["not_found"]),
        (&wanted, &json!(0))
    );
    // Without a layer of checks the JSON is as it was.
    let plain = run_json(&["ponds", &site, "--as-is", "--json"]);
    assert!(plain.get("not_found").is_none() && plain["ponds"][1].get("seen").is_none());

    // A report is replaced only when asked, in the units asked for, and the survey never.
    let (code, _, errors) = run(&["ponds", &site, "--as-is", "--report", &report]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");
    let us = [
        "ponds",
        &site,
        "--as-is",
        "--report",
        &report,
        "--overwrite",
        "--units",
        "us",
    ];
    assert_eq!(run(&us).0, Some(0));
    let page = fs::read_to_string(&report).unwrap();
    assert!(
        page.contains(" gal of water") && !page.contains("Places for ice"),
        "{page}"
    );
    let survey = fs::read(&site).unwrap();
    let (code, _, errors) = run(&["ponds", &site, "--as-is", "--report", &site, "--overwrite"]);
    assert_eq!(code, Some(1), "{errors}");
    assert!(fs::read(&site).unwrap() == survey);
    // Nor the layer that says what was seen, which a report named like it would replace.
    let checks = fs::read(&seen).unwrap();
    let onto = [
        "ponds",
        &site,
        "--as-is",
        "--checked",
        &seen,
        "--report",
        &seen,
        "--overwrite",
    ];
    assert_eq!(run(&onto).0, Some(1));
    assert!(fs::read(&seen).unwrap() == checks);
    // Options that belong to nothing are refused.
    for wrong in [
        &["--overwrite"][..],
        &["--picture", &site],
        &["--units", "us"],
        &["--checked-layer", "ponds"],
    ] {
        let (code, _, errors) = run(&[&["ponds", &site, "--as-is"], wrong].concat());
        assert_eq!(code, Some(2), "{wrong:?}: {errors}");
    }
    let (code, _, errors) = run(&["ponds", &site, "--as-is", "--checked", &site]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("cannot open"), "{errors}");
}

#[test]
fn ponds_are_listed_and_drawn_and_a_drain_empties_one() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // Ground that falls 1 % to the west, on pixels of 10 cm, with two basins that have upright sides: 30 cm deep on 4 x 4 m, and
    // 10 cm on 2 x 2 m. A block with a smooth roof stands between them.
    let site = at("site.tif");
    test_files::write_surface(Path::new(&site), (300, 160), 0.1, |column, row| {
        let within = |left: usize, top: usize, side: usize| {
            (left..left + side).contains(&column) && (top..top + side).contains(&row)
        };
        let ground = column as f32 * 0.001;
        match () {
            () if within(40, 60, 40) => 0.04 - 0.3,
            () if within(230, 70, 20) => 0.23 - 0.1,
            () if within(130, 50, 60) => 4.0,
            () => ground,
        }
    });
    let found = run_json(&["ponds", &site, "--json"]);
    let ponds = found["ponds"].as_array().unwrap();
    assert_eq!(ponds.len(), 2, "{found}");
    let (west, north) = test_files::GROUND_CORNER;
    let near = |value: &Value, wanted: f64, within: f64| {
        let value = value.as_f64().unwrap();
        assert!((value - wanted).abs() < within, "{value} for {wanted}");
    };
    let large = &ponds[0];
    assert_eq!(
        (&large["number"], &large["place"]),
        (&json!(1), &json!("ground"))
    );
    // It runs over the lowest ground beside it, a pixel to the west.
    near(&large["depth"], 0.299, 1e-4);
    near(&large["level"], 0.039, 1e-4);
    near(&large["area"], 16.0, 0.02);
    near(&large["volume"], 16.0 * 0.299, 0.02);
    near(&large["spill"]["x"], west + 3.95, 1e-6);
    assert_eq!(large["held_by"]["kind"], json!("step"));
    near(&large["held_by"]["height"], 0.299, 1e-4);
    assert_eq!(
        (&large["unseen"], &found["in_metres"]),
        (&json!(0.0), &json!(true))
    );
    near(&ponds[1]["area"], 4.0, 0.01);

    let result = at("ponds.gpkg");
    let (code, text, errors) = run(&["ponds", &site, &result]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(
        text.starts_with("2 places hold water.\n   1  On the ground: 0.299 "),
        "{text}"
    );
    assert!(text.contains(", held by a step of 30 cm\n"), "{text}");
    let drawn = run_json(&["info", &result, "--json"]);
    assert_eq!(drawn["layers"][0]["features"], json!(2));
    let (code, _, errors) = run(&["ponds", &site, &result]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("exists"), "{errors}");

    // The drain in the large one leaves the other.
    let place = format!("{},{}", west + 6.0, north - 8.0);
    let drained = run_json(&["ponds", &site, "--drain", &place, "--json"]);
    assert_eq!(drained["ponds"].as_array().unwrap().len(), 1);
    near(&drained["ponds"][0]["area"], 4.0, 0.01);
    let same = run_json(&[
        "ponds",
        &site,
        "--drain",
        &place,
        "--drain-crs",
        "32631",
        "--json",
    ]);
    assert_eq!(same, drained);
    let deep = run_json(&["ponds", &site, "--least-depth", "0.2", "--json"]);
    assert_eq!(
        (deep["ponds"].as_array().unwrap().len(), &deep["smaller"]),
        (1, &json!(1))
    );
    let (code, text, errors) = run(&["ponds", &site, &at("none.gpkg"), "--least-area", "20"]);
    assert_eq!(
        (code, text.as_str()),
        (
            Some(0),
            "No place holds water. 2 smaller ones were left out.\n"
        )
    );
    assert!(errors.contains("no file was written"), "{errors}");
    assert!(!Path::new(&at("none.gpkg")).exists());

    // The kinds from a file are those that it finds itself.
    let kinds = at("kinds.tif");
    assert_eq!(run(&["not-ground", &site, &kinds, "--kinds"]).0, Some(0));
    let given = run_json(&["ponds", &site, "--kinds", &kinds, "--json"]);
    assert_eq!(given, found);
    let as_is = run_json(&["ponds", &site, "--as-is", "--json"]);
    assert_eq!(as_is["ponds"].as_array().unwrap().len(), 2);
    for wrong in [
        &["--as-is", "--kinds", &kinds][..],
        &["--kinds", &kinds, "--slope", "9"],
        &["--drain-crs", "4326"],
        &["--overwrite"],
    ] {
        assert_eq!(
            run(&[&["ponds", &site], wrong].concat()).0,
            Some(2),
            "{wrong:?}"
        );
    }
}

#[test]
fn what_is_not_ground_is_marked_and_filled_from_the_command_line() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    };
    let done = (Some(0), String::new());
    // Ground that rises 2 m in 100, and on it a building 20 m square and 8 m high.
    let building =
        |column: usize, row: usize| (40..60).contains(&column) && (30..50).contains(&row);
    let site = at("site.tif");
    test_files::write_surface(Path::new(&site), (100, 80), 1.0, |column, row| {
        0.02 * column as f32 + if building(column, row) { 8.0 } else { 0.0 }
    });
    let mask = at("mask.tif");
    assert_eq!(run(&["not-ground", &site, &mask]), done);
    let stats = |file: &str| run_json(&["stats", file, "--json"])["bands"][0].clone();
    let marked = stats(&mask);
    assert_eq!(
        (&marked["lowest"], &marked["highest"]),
        (&json!(1.0), &json!(1.0))
    );
    let pixels = marked["pixels_with_data"].as_u64().unwrap();
    assert!((380..=400).contains(&pixels), "{pixels} pixels marked");

    let bare = at("bare.tif");
    assert_eq!(
        run(&["edit", &site, &bare, "--marked-by", &mask, "--fill"]),
        done
    );
    let highest = stats(&bare)["highest"].as_f64().unwrap();
    assert!(highest < 2.1, "the highest is {highest} m");

    // The same in one step, with a mask or without.
    for (name, given) in [
        ("marked.tif", &["--not-ground", &mask][..]),
        ("found.tif", &[]),
    ] {
        let ground = at(name);
        let arguments = [&["ground", &site, &ground], given].concat();
        assert_eq!(run(&arguments), done);
        let same = run(&["compare", &bare, &ground]);
        assert_eq!(same, done, "{name}");
    }
    // The building has a smooth roof, so it is kept, and nothing else stands.
    let kinds = at("kinds.tif");
    assert_eq!(run(&["not-ground", &site, &kinds, "--kinds"]), done);
    assert_eq!(stats(&kinds)["lowest"], json!(2.0));
    let kept = stats(&kinds)["pixels_with_data"].as_u64().unwrap();
    for (name, given) in [
        ("kept.tif", &[][..]),
        ("kept-marked.tif", &["--not-ground", &kinds]),
    ] {
        let output = geotiffy()
            .args(["ground", &site, &at(name), "--keep-buildings"])
            .args(given)
            .output()
            .unwrap();
        let said = format!(
            "Took off what stands on 0 pixels, and filled them from the ground around. The buildings, on {kept} pixels, are as they were.\n"
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), said);
        assert_eq!(run(&["compare", &site, &at(name)]), done, "{name}");
    }

    let empty = at("empty.tif");
    let output = geotiffy()
        .args(["ground", &site, &empty, "--no-data", "--record"])
        .output()
        .unwrap();
    let said = format!("Took off what stands on {pixels} pixels, which have no data now.\n");
    assert_eq!(String::from_utf8_lossy(&output.stdout), said);
    let left = stats(&empty)["pixels_with_data"].as_u64().unwrap();
    assert_eq!(left, 100 * 80 - pixels);
    let (code, errors) = run(&[
        "ground",
        &site,
        &at("no.tif"),
        "--not-ground",
        &mask,
        "--slope",
        "9",
    ]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--not-ground"), "{errors}");

    let (code, errors) = run(&["not-ground", &site, &at("no.tif"), "--slope", "0"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("the slope of the ground"), "{errors}");
    let nothing = at("nothing.tif");
    test_files::write_surface(Path::new(&nothing), (100, 80), 1.0, |_, _| 0.0);
    let (code, errors) = run(&[
        "edit",
        &site,
        &at("no.tif"),
        "--marked-by",
        &nothing,
        "--fill",
    ]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("marks none of the pixels"), "{errors}");
    let (code, errors) = run(&[
        "edit",
        &site,
        &at("no.tif"),
        "--marked-by",
        &mask,
        "--everywhere",
        "--fill",
    ]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--marked-by"), "{errors}");
}

#[test]
fn features_picked_by_an_expression_are_counted_and_saved() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let printed = String::from_utf8_lossy(&output.stdout).into_owned();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), printed, errors)
    };
    let source = at("buildings.geojson");
    let feature = |x: u32, kind: &str, height: u32| {
        format!(
            r#"{{"type": "Feature", "geometry": {{"type": "Point", "coordinates": [{x}, 45]}}, "properties": {{"kind": "{kind}", "height": {height}}}}}"#
        )
    };
    let all = [
        feature(1, "roof", 12),
        feature(2, "tree", 8),
        feature(3, "roof", 5),
    ];
    std::fs::write(
        &source,
        format!(
            r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
            all.join(",")
        ),
    )
    .unwrap();

    let counted = run(&["select", &source, "--where", "kind = 'roof' and height > 6"]);
    assert_eq!(
        counted,
        (Some(0), "1 feature of 3\n".to_owned(), String::new())
    );

    let roofs = at("roofs.shp");
    let saved = run_json(&[
        "select",
        &source,
        &roofs,
        "--where",
        "kind = 'roof'",
        "--json",
    ]);
    assert_eq!(
        (&saved["features"], &saved["selected"], &saved["not_kept"]),
        (&json!(3), &json!(2), &json!([]))
    );
    let info = run_json(&["info", &roofs, "--json"]);
    assert_eq!(info["features"], json!(2));

    let (code, _, errors) = run(&["select", &source, "--where", "kind = roof"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("A text goes in single quotes, as 'roof'"),
        "{errors}"
    );
    let (code, _, errors) = run(&["select", &source, "--where", "height >"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--where is wrong at character 9"),
        "{errors}"
    );
    let (code, _, errors) = run(&["select", &source, &at("drawing.dxf")]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("must end in .gpkg, .geojson or .shp"),
        "{errors}"
    );
    // Never over the file read, and never over another without being asked.
    assert_eq!(run(&["select", &source, &source, "--overwrite"]).0, Some(1));
    assert_eq!(run(&["select", &source, &roofs]).0, Some(1));
    assert_eq!(run(&["select", &source, "--overwrite"]).0, Some(2));
}

#[test]
fn edit_changes_the_values_and_columns_of_features_in_their_own_file_or_into_a_new_one() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let printed = String::from_utf8_lossy(&output.stdout).into_owned();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), printed, errors)
    };
    let source = at("buildings.geojson");
    let feature = |x: u32, kind: &str, height: u32| {
        format!(
            r#"{{"type": "Feature", "geometry": {{"type": "Point", "coordinates": [{x}, 45]}}, "properties": {{"kind": "{kind}", "height": {height}}}}}"#
        )
    };
    let all = [
        feature(1, "roof", 12),
        feature(2, "tree", 8),
        feature(3, "roof", 5),
    ];
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        all.join(",")
    );
    std::fs::write(&source, text).unwrap();
    let properties = |path: &str| -> Vec<Value> {
        let read: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let features = read["features"].as_array().unwrap();
        features.iter().map(|it| it["properties"].clone()).collect()
    };

    let edited = run(&[
        "edit",
        &source,
        "--in-place",
        "--rename",
        "height=hgt",
        "--add-column",
        "note:text",
        "--set",
        "note='tall'",
        "--where",
        "hgt > 6",
        "--set",
        "hgt=hgt * 2",
        "--remove-column",
        "kind",
    ]);

    let said = "the column \"height\" is \"hgt\" now\nthe column \"kind\" is gone\nthe column \"note\" is added\n\
                2 features set in \"note\"\n2 features set in \"hgt\"\n";
    assert_eq!(edited, (Some(0), said.to_owned(), String::new()));
    let note = |properties: &Value| properties.get("note").filter(|it| !it.is_null()).cloned();
    let saved = properties(&source);
    let heights: Vec<&Value> = saved.iter().map(|it| &it["hgt"]).collect();
    assert_eq!(heights, [&json!(24), &json!(16), &json!(5)]);
    let notes: Vec<Option<Value>> = saved.iter().map(note).collect();
    assert_eq!(notes, [Some(json!("tall")), Some(json!("tall")), None]);
    assert!(saved.iter().all(|it| it.get("kind").is_none()));

    let before = std::fs::read(&source).unwrap();
    let copy = at("copy.gpkg");
    let copied = run(&["edit", &source, &copy, "--set", "hgt=1"]);
    assert_eq!(
        copied,
        (
            Some(0),
            "3 features set in \"hgt\"\n".to_owned(),
            String::new()
        )
    );
    assert_eq!(std::fs::read(&source).unwrap(), before);
    let counted = run(&["select", &copy, "--where", "hgt = 1"]);
    assert_eq!(counted.1, "3 features of 3\n");

    let same = run(&["edit", &source, "--in-place", "--set", "hgt=hgt"]);
    let said = "0 features set in \"hgt\"\nthe file holds all that already, so it stays as it is\n";
    assert_eq!(same, (Some(0), said.to_owned(), String::new()));
    let (code, _, errors) = run(&["edit", &source, "--in-place", "--remove-column", "nothing"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("there is no column \"nothing\""),
        "{errors}"
    );
    let (code, _, errors) = run(&["edit", &source, "--in-place", "--set", "hgt='x'"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--set hgt='x': the expression gives a text"),
        "{errors}"
    );
    assert_eq!(std::fs::read(&source).unwrap(), before);
    let (code, _, errors) = run(&[
        "edit",
        &source,
        "--in-place",
        "--set",
        "hgt=1",
        "--value",
        "3",
    ]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("give one or the other"), "{errors}");
    let (code, _, errors) = run(&["edit", &source, "--in-place", "--add-column", "when:date"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("date is no kind"), "{errors}");
}

#[test]
fn edit_moves_the_features_picked_and_removes_those_for_which_an_expression_is_true_after_the_values()
 {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let printed = String::from_utf8_lossy(&output.stdout).into_owned();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), printed, errors)
    };
    let source = at("buildings.geojson");
    let feature = |x: u32, kind: &str, height: u32| {
        format!(
            r#"{{"type": "Feature", "geometry": {{"type": "Point", "coordinates": [{x}, 45]}}, "properties": {{"kind": "{kind}", "height": {height}}}}}"#
        )
    };
    let all = [
        feature(1, "roof", 12),
        feature(2, "tree", 8),
        feature(3, "roof", 5),
    ];
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        all.join(",")
    );
    std::fs::write(&source, text).unwrap();
    let read = |path: &str| -> Vec<(Value, Value)> {
        let read: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let features = read["features"].as_array().unwrap();
        (features.iter())
            .map(|it| {
                (
                    it["geometry"]["coordinates"].clone(),
                    it["properties"]["height"].clone(),
                )
            })
            .collect()
    };

    let edited = run(&[
        "edit",
        &source,
        "--in-place",
        "--move",
        "0.5,-1",
        "--where",
        "kind = 'roof'",
        "--remove-where",
        "height < 6",
    ]);
    let said = "2 features moved by 0.5, -1\n1 feature removed\n";
    assert_eq!(edited, (Some(0), said.to_owned(), String::new()));
    assert_eq!(
        read(&source),
        [
            (json!([1.5, 44.0]), json!(12)),
            (json!([2.0, 45.0]), json!(8))
        ]
    );

    // The values are set before the features for which they are now small go.
    let copy = at("copy.geojson");
    let copied = run(&[
        "edit",
        &source,
        &copy,
        "--set",
        "height=height - 4",
        "--remove-where",
        "height < 6",
    ]);
    let said = "2 features set in \"height\"\n1 feature removed\n";
    assert_eq!(copied, (Some(0), said.to_owned(), String::new()));
    assert_eq!(read(&copy), [(json!([1.5, 44.0]), json!(8))]);

    let before = std::fs::read(&source).unwrap();
    let (code, _, errors) = run(&["edit", &source, "--in-place", "--where", "height > 1"]);
    assert_eq!(code, Some(2));
    assert!(
        errors.contains("--where says which features --set and --move change"),
        "{errors}"
    );
    let (code, _, errors) = run(&["edit", &source, "--in-place", "--move", "1"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("it takes 2 numbers"), "{errors}");
    let (code, _, errors) = run(&["edit", &source, "--in-place", "--remove-where", "height <"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--remove-where is wrong"), "{errors}");
    assert_eq!(std::fs::read(&source).unwrap(), before);
}

/// What `info` says of the one layer of a file, named as the file is.
fn layer_info(file: &str) -> Value {
    let stem = Path::new(file).file_stem().unwrap().to_str().unwrap();
    run_json(&["info", file, "--layer", stem, "--json"])
}

/// A GeoJSON file in the folder, of features given as a geometry and properties each, in a coordinate system by its EPSG code.
fn geojson(folder: &Path, name: &str, epsg: u32, features: &[(&str, &str)]) -> String {
    let features: Vec<String> = (features.iter())
        .map(|(geometry, properties)| {
            format!(r#"{{"type": "Feature", "geometry": {geometry}, "properties": {properties}}}"#)
        })
        .collect();
    let path = folder.join(name);
    let text = format!(
        r#"{{"type": "FeatureCollection", "crs": {{"type": "name", "properties": {{"name": "urn:ogc:def:crs:EPSG::{epsg}"}}}}, "features": [{}]}}"#,
        features.join(",")
    );
    fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

/// Two squares side by side of kind "a", and one of kind "b" apart from them, in metres.
fn three_squares(folder: &Path) -> String {
    let square = |west: u32| {
        let east = west + 10;
        format!(
            r#"{{"type": "Polygon", "coordinates": [[[{west}, 0], [{east}, 0], [{east}, 10], [{west}, 10], [{west}, 0]]]}}"#
        )
    };
    let (a, b, c) = (square(0), square(10), square(30));
    geojson(
        folder,
        "squares.geojson",
        32632,
        &[
            (&a, r#"{"kind": "a", "height": 1}"#),
            (&b, r#"{"kind": "a", "height": 2}"#),
            (&c, r#"{"kind": "b", "height": 3}"#),
        ],
    )
}

fn exit_out_and_errors(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = geotiffy().args(arguments).output().unwrap();
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code(), printed, errors)
}

#[test]
fn shapes_are_made_from_the_shapes_of_a_file_and_saved_as_a_new_one() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let source = three_squares(folder.path());
    let made = |command: &[&str], result: &str| {
        let mut arguments = vec![command[0], &source, result];
        arguments.extend(&command[1..]);
        arguments.push("--json");
        let made = run_json(&arguments);
        let info = layer_info(result);
        assert_eq!(made["made"], info["features"], "{command:?}");
        (made, info)
    };
    // To a micrometre, since corners worked out by geo can be off in the last digits.
    let extent = |info: &Value| {
        let extent = &info["extent"];
        ["west", "south", "east", "north"]
            .map(|side| (extent[side].as_f64().unwrap() * 1e6).round() / 1e6)
    };

    let (buffered, info) = made(&["buffer", "--distance", "1"], &at("buffered.gpkg"));
    assert_eq!(
        (&buffered["features"], &buffered["used"], &buffered["made"]),
        (&json!(3), &json!(3), &json!(3))
    );
    assert_eq!(buffered["left_out"], json!(0));
    assert_eq!(extent(&info), [-1.0, -1.0, 41.0, 11.0]);
    assert_eq!(info["crs"]["epsg"], json!(32632));
    let (dissolved, _) = made(
        &[
            "buffer",
            "--distance",
            "1",
            "--dissolve",
            "--ends",
            "square",
        ],
        &at("one.gpkg"),
    );
    assert_eq!(dissolved["made"], json!(1));
    // A shrunk square of kind "b" alone, and then all of them shrunk to nothing.
    let (code, printed, errors) = exit_out_and_errors(&[
        "buffer",
        &source,
        &at("shrunk.gpkg"),
        "--distance",
        "-2",
        "--where",
        "kind = 'b'",
        "--corners",
        "mitred",
    ]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(
        printed.starts_with("1 feature made from 1 of 3, saved in "),
        "{printed}"
    );
    assert_eq!(
        extent(&layer_info(&at("shrunk.gpkg"))),
        [32.0, 2.0, 38.0, 8.0]
    );
    let (code, _, errors) =
        exit_out_and_errors(&["buffer", &source, &at("gone.gpkg"), "--distance", "-6"]);
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        errors.contains("3 gave no shape, and are left out"),
        "{errors}"
    );

    let (by_kind, _) = made(&["dissolve", "--by", "kind"], &at("kinds.gpkg"));
    assert_eq!(by_kind["made"], json!(2));
    assert_eq!(made(&["dissolve"], &at("all.gpkg")).0["made"], json!(1));
    let (some, _) = made(
        &["dissolve", "--by", "kind", "--where", "height < 3"],
        &at("some-kinds.gpkg"),
    );
    assert_eq!((&some["used"], &some["made"]), (&json!(2), &json!(1)));
    assert_eq!(made(&["hull"], &at("hull.gpkg")).0["made"], json!(1));
    assert_eq!(
        made(&["hull", "--each"], &at("hulls.gpkg")).0["made"],
        json!(3)
    );
    assert_eq!(
        made(&["hull", "--by", "kind"], &at("hull-kinds.gpkg")).0["made"],
        json!(2)
    );
    let (concave, info) = made(&["hull", "--concave"], &at("concave.gpkg"));
    assert_eq!(
        (&concave["made"], &info["polygons"]),
        (&json!(1), &json!(1))
    );

    let (_, info) = made(&["centroids"], &at("centroids.gpkg"));
    assert_eq!(info["points"], json!(3));
    assert_eq!(extent(&info), [5.0, 5.0, 35.0, 5.0]);
    let (_, info) = made(&["centroids", "--inside"], &at("inside.gpkg"));
    assert_eq!(info["points"], json!(3));
    // A C shape: its centroid lies in the opening, at 9500 / 700 east, and a point on its surface does not.
    let c = r#"{"type": "Polygon", "coordinates": [[[0, 0], [30, 0], [30, 10], [10, 10], [10, 20], [30, 20], [30, 30], [0, 30], [0, 0]]]}"#;
    let c = geojson(folder.path(), "c.geojson", 32632, &[(c, "{}")]);
    let point = |options: &[&str], name: &str| {
        let mut arguments = vec!["centroids", &c, name];
        arguments.extend(options);
        assert_eq!(exit_out_and_errors(&arguments).0, Some(0));
        let [x, y, _, _] = extent(&layer_info(name));
        (x, y)
    };
    let (x, y) = point(&[], &at("c-centroid.gpkg"));
    assert_eq!(((x * 1e3).round(), y), ((9500.0 / 0.7_f64).round(), 15.0));
    let (x, y) = point(&["--inside"], &at("c-inside.gpkg"));
    assert!(x < 10.0 || !(10.0..=20.0).contains(&y), "{x}, {y}");
    // Its convex hull is a square, which a concave one cuts into.
    let hull = |options: &[&str], name: &str| {
        let mut arguments = vec!["hull", &c, name];
        arguments.extend(options);
        assert_eq!(exit_out_and_errors(&arguments).0, Some(0));
        layer_info(name)["corners"].as_u64().unwrap()
    };
    assert_eq!(hull(&[], &at("c-convex.gpkg")), 5);
    let concave = hull(&["--concave"], &at("c-concave.gpkg"));
    assert!(concave > 5, "{concave}");
    assert_eq!(
        made(&["simplify", "--tolerance", "0.5"], &at("simple.gpkg")).0["made"],
        json!(3)
    );
    assert_eq!(
        made(&["densify", "--longest", "2"], &at("dense.gpkg")).0["made"],
        json!(3)
    );
    let (_, info) = made(&["outlines"], &at("outlines.gpkg"));
    assert_eq!((&info["lines"], &info["polygons"]), (&json!(3), &json!(0)));
    assert_eq!(made(&["parts"], &at("parts.gpkg")).0["made"], json!(3));
    let (fixed, _) = made(&["fix"], &at("fixed.gpkg"));
    assert_eq!(fixed["problems"], json!([]));

    let (code, _, errors) =
        exit_out_and_errors(&["dissolve", &source, &at("x.gpkg"), "--by", "colour"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--by colour: the layer has no such column, and it has kind, height"),
        "{errors}"
    );
    let (code, _, errors) =
        exit_out_and_errors(&["buffer", &source, &at("x.gpkg"), "--distance", "0"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("the distance must be a number other than 0"),
        "{errors}"
    );
    let (code, _, errors) =
        exit_out_and_errors(&["simplify", &source, &at("x.dxf"), "--tolerance", "1"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("must end in .gpkg, .geojson or .shp"),
        "{errors}"
    );
    let (code, _, errors) =
        exit_out_and_errors(&["outlines", &source, &at("x.gpkg"), "--where", "kind = b"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("A text goes in single quotes"), "{errors}");
    // Never over the file read, and never over another without being asked.
    assert_eq!(
        exit_out_and_errors(&["parts", &source, &source, "--overwrite"]).0,
        Some(1)
    );
    assert_eq!(
        exit_out_and_errors(&["parts", &source, &at("parts.gpkg")]).0,
        Some(1)
    );
}

#[test]
fn validate_names_the_shapes_that_break_the_rules_and_fix_mends_them() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let bowtie =
        r#"{"type": "Polygon", "coordinates": [[[0, 0], [10, 10], [10, 0], [0, 10], [0, 0]]]}"#;
    let triangle = r#"{"type": "Polygon", "coordinates": [[[20, 0], [30, 0], [30, 10], [20, 0]]]}"#;
    let source = geojson(
        folder.path(),
        "bowtie.geojson",
        32632,
        &[(triangle, r#"{"n": 1}"#), (bowtie, r#"{"n": 2}"#)],
    );

    let (code, printed, errors) = exit_out_and_errors(&["validate", &source]);
    assert_eq!(code, Some(1));
    assert_eq!(
        printed,
        "Feature 1: polygon 1: the outline crosses itself\n"
    );
    assert!(
        errors.contains("features with problems: 1 of 2"),
        "{errors}"
    );
    let checked = run_json(&["validate", &source, "--json"]);
    assert_eq!(
        (&checked["features"], &checked["checked"], &checked["wrong"]),
        (&json!(2), &json!(2), &json!(1))
    );
    assert_eq!(
        checked["problems"],
        json!([{"feature": 1, "problem": "polygon 1: the outline crosses itself"}])
    );
    let (code, printed, _) = exit_out_and_errors(&["validate", &source, "--where", "n = 1"]);
    assert_eq!(
        (code, printed.as_str()),
        (Some(0), "No problems found in 1 feature\n")
    );

    let fixed = at("fixed.gpkg");
    let (code, printed, errors) = exit_out_and_errors(&["fix", &source, &fixed]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(
        printed.starts_with("2 features made from 2, saved in "),
        "{printed}"
    );
    let (code, printed, _) = exit_out_and_errors(&["validate", &fixed]);
    assert_eq!(
        (code, printed.as_str()),
        (Some(0), "No problems found in 2 features\n")
    );

    // A raster is checked for damage as before, and takes no expression.
    let (_raster_folder, raster) = sample("hills.tif");
    let raster = raster.to_str().unwrap();
    assert_eq!(exit_out_and_errors(&["validate", raster]).0, Some(0));
    let (code, _, errors) = exit_out_and_errors(&["validate", raster, "--where", "n = 1"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--where is for files of points, lines or polygons"),
        "{errors}"
    );
}

#[test]
fn convert_merge_and_polygons_take_files_of_features_as_well_as_rasters() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let squares = three_squares(folder.path());
    let lines = geojson(
        folder.path(),
        "lines.geojson",
        32632,
        &[
            (
                r#"{"type": "LineString", "coordinates": [[0, 20], [10, 20], [10, 30], [0, 30]]}"#,
                r#"{"kind": "fence", "length": 30.5}"#,
            ),
            (
                r#"{"type": "LineString", "coordinates": [[0, 40], [10, 40]]}"#,
                r#"{"kind": "wall", "length": 10}"#,
            ),
        ],
    );
    let (_raster_folder, raster) = sample("hills.tif");
    let raster = raster.to_str().unwrap();

    let converted = run_json(&[
        "convert",
        &squares,
        &at("degrees.gpkg"),
        "--crs",
        "4326",
        "--json",
    ]);
    assert_eq!(converted["made"], json!(3));
    let info = layer_info(&at("degrees.gpkg"));
    assert_eq!(info["crs"]["epsg"], json!(4326));
    // 0 m east in zone 32 is west of 9 degrees east, and the equator stays where it is.
    let west = info["extent"]["west"].as_f64().unwrap();
    assert!((4.0..9.0).contains(&west), "{west}");
    assert!(info["extent"]["south"].as_f64().unwrap().abs() < 1e-6);
    let (code, printed, errors) =
        exit_out_and_errors(&["convert", &squares, &at("a.shp"), "--where", "kind = 'a'"]);
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(
        printed.starts_with("2 features made from 2 of 3, saved in "),
        "{printed}"
    );
    let (code, _, errors) =
        exit_out_and_errors(&["convert", &squares, &at("x.gpkg"), "--bands", "1"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--bands is for rasters, and "), "{errors}");
    let (code, _, errors) =
        exit_out_and_errors(&["convert", raster, &at("x.tif"), "--where", "a = 1"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("are for files of points, lines or polygons, and "),
        "{errors}"
    );

    let merged = at("merged.gpkg");
    let joined = run_json(&["merge", &squares, &lines, &merged, "--json"]);
    assert_eq!(joined["features"], json!(5));
    let info = layer_info(&merged);
    assert_eq!(
        (&info["features"], &info["lines"], &info["polygons"]),
        (&json!(5), &json!(2), &json!(3))
    );
    let names: Vec<&str> = (info["columns"].as_array().unwrap().iter())
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["kind", "height", "length", "layer"]);
    let (code, _, errors) = exit_out_and_errors(&["merge", raster, &squares, &at("x.gpkg")]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("merge rasters or files of features, not both"),
        "{errors}"
    );

    let polygons = run_json(&["polygons", &lines, &at("closed.gpkg"), "--json"]);
    assert_eq!(
        (&polygons["made"], &polygons["left_out"]),
        (&json!(1), &json!(1))
    );
    let info = layer_info(&at("closed.gpkg"));
    assert_eq!(info["polygons"], json!(1));
    let (code, _, errors) =
        exit_out_and_errors(&["polygons", &lines, &at("x.gpkg"), "--band", "2"]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("--band is for rasters, and "), "{errors}");
}

/// How many features of a file an expression picks.
fn picked(file: &str, expression: &str) -> Value {
    run_json(&["select", file, "--where", expression, "--json"])["selected"].clone()
}

#[test]
fn features_are_cut_joined_counted_and_selected_with_those_of_another_file() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let squares = three_squares(folder.path());
    let cutter = geojson(
        folder.path(),
        "cutter.geojson",
        32632,
        &[(
            r#"{"type": "Polygon", "coordinates": [[[5, 0], [35, 0], [35, 10], [5, 10], [5, 0]]]}"#,
            r#"{"zone": "z"}"#,
        )],
    );
    let lines = geojson(
        folder.path(),
        "lines.geojson",
        32632,
        &[
            (
                r#"{"type": "LineString", "coordinates": [[0, 5], [40, 5]]}"#,
                r#"{"name": "h"}"#,
            ),
            (
                r#"{"type": "LineString", "coordinates": [[15, 0], [15, 10]]}"#,
                r#"{"name": "v"}"#,
            ),
            (
                r#"{"type": "LineString", "coordinates": [[25, -5], [25, 15]]}"#,
                r#"{"name": "w"}"#,
            ),
        ],
    );
    let points = geojson(
        folder.path(),
        "points.geojson",
        32632,
        &[
            (r#"{"type": "Point", "coordinates": [2, 2]}"#, r#"{"n": 1}"#),
            (
                r#"{"type": "Point", "coordinates": [12, 2]}"#,
                r#"{"n": 2}"#,
            ),
            (
                r#"{"type": "Point", "coordinates": [15, 5]}"#,
                r#"{"n": 3}"#,
            ),
            (
                r#"{"type": "Point", "coordinates": [24, 5]}"#,
                r#"{"n": 4}"#,
            ),
        ],
    );
    let made = |command: &[&str], source: &str, result: &str| -> Value {
        let mut arguments = vec![command[0], source, result];
        arguments.extend(&command[1..]);
        arguments.push("--json");
        let made = run_json(&arguments);
        assert_eq!(made["made"], layer_info(result)["features"], "{command:?}");
        made
    };

    let clipped = made(&["clip", "--with", &cutter], &squares, &at("clipped.gpkg"));
    assert_eq!(
        (&clipped["made"], &clipped["left_out"]),
        (&json!(3), &json!(0))
    );
    assert_eq!(
        (
            &clipped["with"],
            &clipped["with_features"],
            &clipped["with_used"]
        ),
        (&json!(cutter), &json!(1), &json!(1))
    );
    let info = layer_info(&at("clipped.gpkg"));
    let names: Vec<&str> = (info["columns"].as_array().unwrap().iter())
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["kind", "height"], "only their own values");
    let extent = &info["extent"];
    assert_eq!(
        ["west", "east"].map(|side| extent[side].as_f64().unwrap().round()),
        [5.0, 35.0]
    );
    let outside = made(
        &["difference", "--with", &cutter],
        &squares,
        &at("outside.gpkg"),
    );
    assert_eq!(
        (&outside["made"], &outside["left_out"]),
        (&json!(2), &json!(1))
    );
    made(
        &["intersection", "--with", &cutter],
        &squares,
        &at("both.gpkg"),
    );
    assert_eq!(
        picked(&at("both.gpkg"), "zone = 'z' and kind = 'a'"),
        json!(2)
    );
    let only_one = made(
        &["symmetrical-difference", "--with", &cutter],
        &squares,
        &at("one.gpkg"),
    );
    assert_eq!(only_one["made"], json!(3));
    assert_eq!(
        made(&["union", "--with", &cutter], &squares, &at("union.gpkg"))["made"],
        json!(6)
    );
    let some = made(
        &[
            "clip",
            "--with",
            &cutter,
            "--where",
            "kind = 'b'",
            "--with-where",
            "zone = 'z'",
        ],
        &squares,
        &at("some.gpkg"),
    );
    assert_eq!((&some["used"], &some["made"]), (&json!(1), &json!(1)));

    assert_eq!(
        made(&["crossings"], &lines, &at("crossings.gpkg"))["made"],
        json!(2)
    );
    let across = made(
        &[
            "crossings",
            "--with",
            &lines,
            "--where",
            "name <> 'h'",
            "--with-where",
            "name = 'h'",
        ],
        &lines,
        &at("across.gpkg"),
    );
    assert_eq!(
        (&across["used"], &across["with_used"], &across["made"]),
        (&json!(2), &json!(1), &json!(2))
    );
    assert_eq!(
        made(&["split", "--with", &lines], &squares, &at("split.gpkg"))["made"],
        json!(8)
    );
    let ring = geojson(
        folder.path(),
        "ring.geojson",
        32632,
        &[
            (
                r#"{"type": "LineString", "coordinates": [[0, 0], [10, 0], [10, 10]]}"#,
                "{}",
            ),
            (
                r#"{"type": "LineString", "coordinates": [[10, 10], [0, 10], [0, 0]]}"#,
                "{}",
            ),
            (
                r#"{"type": "LineString", "coordinates": [[3, -1], [3, 11]]}"#,
                "{}",
            ),
        ],
    );
    let enclosed = run_json(&[
        "polygons",
        &ring,
        &at("enclosed.gpkg"),
        "--enclosed",
        "--json",
    ]);
    assert_eq!(enclosed["made"], json!(2));
    // 30 and 70 square metres, shrunk by UTM's stretch here, where each line closed would give two triangles of 50.
    assert_eq!(
        picked(&at("enclosed.gpkg"), "$area > 69 and $area < 71"),
        json!(1)
    );

    let kinds = at("kinds.csv");
    fs::write(&kinds, "kind,label\na,Alpha\nb,Beta\na,Again\n").unwrap();
    let joined = made(
        &["join", "--with", &kinds, "--on", "kind"],
        &squares,
        &at("joined.gpkg"),
    );
    assert_eq!(joined["made"], json!(5));
    assert_eq!(picked(&at("joined.gpkg"), "label = 'Alpha'"), json!(2));
    let first = made(
        &[
            "join",
            "--with",
            &kinds,
            "--on",
            "kind",
            "--matches",
            "first",
        ],
        &squares,
        &at("first.gpkg"),
    );
    assert_eq!(first["made"], json!(3));
    assert_eq!(picked(&at("first.gpkg"), "label = 'Again'"), json!(0));
    let (code, _, errors) = exit_out_and_errors(&[
        "join",
        &squares,
        &at("x.gpkg"),
        "--with",
        &kinds,
        "--on",
        "kind",
        "--with-column",
        "colour",
    ]);
    assert_eq!(code, Some(1));
    assert!(
        errors
            .contains("--with-column colour: the layer has no such column, and it has kind, label"),
        "{errors}"
    );
    let within = made(
        &[
            "join-location",
            "--with",
            &cutter,
            "--test",
            "within",
            "--only-matched",
        ],
        &squares,
        &at("within.gpkg"),
    );
    assert_eq!(
        (&within["made"], &within["left_out"]),
        (&json!(1), &json!(2))
    );

    made(
        &["join-location", "--with", &points, "--matches", "summaries"],
        &squares,
        &at("summaries.gpkg"),
    );
    assert_eq!(
        picked(&at("summaries.gpkg"), "count = 2 and n_sum = 5"),
        json!(1)
    );
    made(
        &["count-in", "--with", &points, "--weight", "n"],
        &squares,
        &at("counts.gpkg"),
    );
    assert_eq!(
        picked(&at("counts.gpkg"), "count = 2 and n_sum = 5"),
        json!(1)
    );
    assert_eq!(picked(&at("counts.gpkg"), "count = 0"), json!(1));
    made(
        &["count-in", "--with", &lines, "--lengths"],
        &squares,
        &at("lengths.gpkg"),
    );
    // On the ellipsoid, which UTM stretches by a quarter of a percent here, far from the middle of its zone.
    assert_eq!(
        picked(&at("lengths.gpkg"), "length > 9.9 and length < 10.1"),
        json!(2)
    );
    assert_eq!(
        picked(
            &at("lengths.gpkg"),
            "length > 19.8 and length < 20.2 and count = 2"
        ),
        json!(1)
    );
    made(
        &["nearest", "--with", &squares],
        &points,
        &at("nearest.gpkg"),
    );
    assert_eq!(picked(&at("nearest.gpkg"), "distance = 0"), json!(3));
    assert_eq!(
        picked(&at("nearest.gpkg"), "distance = 4 and height = 2"),
        json!(1)
    );
    let near = made(
        &[
            "nearest",
            "--with",
            &squares,
            "--within",
            "1",
            "--only-matched",
        ],
        &points,
        &at("near.gpkg"),
    );
    assert_eq!((&near["made"], &near["left_out"]), (&json!(3), &json!(1)));

    // A table of points names no coordinate system: it is given one.
    let table = at("points.csv");
    fs::write(&table, "x,y,weight\n2,2,1\n12,2,2\n15,5,3\n").unwrap();
    let (code, _, errors) =
        exit_out_and_errors(&["count-in", &squares, &at("x.gpkg"), "--with", &table]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("the other layer has no coordinate system and the first has one: say which it is in first"),
        "{errors}"
    );
    made(
        &["count-in", "--with", &table, "--with-crs", "32632"],
        &squares,
        &at("table-counts.gpkg"),
    );
    assert_eq!(picked(&at("table-counts.gpkg"), "count = 2"), json!(1));
    let (code, printed, errors) = exit_out_and_errors(&[
        "select",
        &table,
        "--location",
        "within",
        "--with",
        &squares,
        "--crs",
        "32632",
        "--where",
        "weight > 1",
    ]);
    assert_eq!(
        (code, printed.as_str(), errors.as_str()),
        (Some(0), "2 features of 3\n", "")
    );
    let (code, _, errors) = exit_out_and_errors(&[
        "clip",
        &squares,
        &at("own.gpkg"),
        "--with",
        &cutter,
        "--crs",
        "4326",
    ]);
    assert_eq!(code, Some(0));
    assert!(
        errors.contains(
            "names its coordinate system, WGS 84 / UTM zone 32N, which counts instead of --crs"
        ),
        "{errors}"
    );

    let selected = |options: &[&str]| {
        let mut arguments = vec!["select", squares.as_str()];
        arguments.extend(options);
        arguments.push("--json");
        run_json(&arguments)["selected"].clone()
    };
    assert_eq!(
        selected(&["--location", "intersects", "--with", &cutter]),
        json!(3)
    );
    assert_eq!(
        selected(&["--location", "within", "--with", &cutter]),
        json!(1)
    );
    assert_eq!(
        selected(&[
            "--location",
            "within,apart",
            "--with",
            &points,
            "--with-where",
            "n = 1"
        ]),
        json!(2),
        "no polygon is within a point, and two lie apart from it"
    );
    let (code, printed, _) = exit_out_and_errors(&[
        "select",
        &squares,
        "--where",
        "kind = 'b'",
        "--location",
        "within",
        "--with",
        &cutter,
    ]);
    assert_eq!((code, printed.as_str()), (Some(0), "0 features of 3\n"));
    assert_eq!(
        exit_out_and_errors(&["select", &squares, "--location", "within"]).0,
        Some(2),
        "--location needs --with"
    );
    let (_raster_folder, raster) = sample("hills.tif");
    let (code, _, errors) = exit_out_and_errors(&[
        "polygons",
        raster.to_str().unwrap(),
        &at("x.gpkg"),
        "--enclosed",
    ]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--enclosed is for a file of lines, and "),
        "{errors}"
    );
}

#[test]
fn triangles_polygons_and_rasters_are_made_from_the_corners_of_a_file() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let point =
        |x: u32, y: u32, z: u32| format!(r#"{{"type": "Point", "coordinates": [{x}, {y}, {z}]}}"#);
    let points = [
        (point(0, 0, 1), r#"{"level": 1}"#),
        (point(10, 0, 2), r#"{"level": 2}"#),
        (point(10, 10, 3), r#"{"level": 3}"#),
        (point(0, 10, 4), r#"{"level": 4}"#),
        (point(5, 5, 15), r#"{"level": 5}"#),
        (point(5, 5, 15), r#"{"level": 6}"#),
    ];
    let points: Vec<(&str, &str)> = (points.iter())
        .map(|(geometry, properties)| (geometry.as_str(), *properties))
        .collect();
    let source = geojson(folder.path(), "points.geojson", 32632, &points);

    let triangles = run_json(&["delaunay", &source, &at("triangles.gpkg"), "--json"]);
    assert_eq!(
        (
            &triangles["made"],
            &triangles["merged"],
            &triangles["left_out"]
        ),
        (&json!(4), &json!(1), &json!(0))
    );
    assert_eq!(layer_info(&at("triangles.gpkg"))["polygons"], json!(4));
    let (code, printed, errors) = exit_out_and_errors(&["delaunay", &source, &at("again.gpkg")]);
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        printed.starts_with("4 features made from 6, saved in "),
        "{printed}"
    );
    assert!(
        errors.contains("1 corner lies at the place of another feature's, and became one with it"),
        "{errors}"
    );

    let cells = run_json(&[
        "voronoi",
        &source,
        &at("cells.gpkg"),
        "--margin",
        "0",
        "--json",
    ]);
    assert_eq!(cells["made"], json!(5));
    let extent = &layer_info(&at("cells.gpkg"))["extent"];
    let sides = ["west", "south", "east", "north"].map(|side| extent[side].as_f64().unwrap());
    assert_eq!(sides, [0.0, 0.0, 10.0, 10.0]);

    let surface = at("surface.tif");
    let made = run_json(&[
        "interpolate",
        &source,
        &surface,
        "--pixel-size",
        "1",
        "--json",
    ]);
    assert_eq!(
        (
            &made["points"],
            &made["merged"],
            &made["width"],
            &made["height"]
        ),
        (&json!(5), &json!(1), &json!(10), &json!(10))
    );
    let info = run_json(&["info", &surface, "--json"]);
    assert_eq!((&info["width"], &info["height"]), (&json!(10), &json!(10)));
    let (code, printed, errors) = exit_out_and_errors(&[
        "interpolate",
        &source,
        &at("near.tif"),
        "--like",
        &surface,
        "--by",
        "distance",
        "--values",
        "level",
        "--power",
        "3",
        "--points",
        "4",
        "--within",
        "20",
    ]);
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        printed.starts_with("10 x 10 pixels made from 5 points, saved in "),
        "{printed}"
    );
    // The levels, which go up to 6, rather than the heights, up to 15.
    let highest = |file: &str| {
        run_json(&["stats", file, "--json"])["bands"][0]["highest"]
            .as_f64()
            .unwrap()
    };
    assert!(highest(&surface) > 10.0 && highest(&at("near.tif")) < 6.0);

    let refused = |options: &[&str]| {
        let mut arguments = vec!["interpolate", &source];
        let result = at("refused.tif");
        arguments.push(&result);
        arguments.extend(options);
        let (code, _, errors) = exit_out_and_errors(&arguments);
        (code, errors)
    };
    let (code, errors) = refused(&["--pixel-size", "1", "--power", "3"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--power is for --by distance"), "{errors}");
    let (code, errors) = refused(&[]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--pixel-size"), "{errors}");
    let (code, errors) = refused(&["--pixel-size", "1", "--as-layer", "x"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("interpolate writes a raster"), "{errors}");
    let (code, errors) = refused(&["--pixel-size", "1", "--values", "depth"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--values depth: the layer has no such column, and it has level"),
        "{errors}"
    );
    assert!(!Path::new(&at("refused.tif")).exists());
}

#[test]
fn heatmaps_line_density_rasters_and_distances_are_made_from_the_features_of_a_file() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let point = |x: f64, y: f64| format!(r#"{{"type": "Point", "coordinates": [{x}, {y}]}}"#);
    let points = [
        (point(500010.5, 4980010.5), r#"{"count": 2, "kind": "a"}"#),
        (
            point(500030.5, 4980020.5),
            r#"{"count": null, "kind": "b"}"#,
        ),
        (point(500020.5, 4980040.5), r#"{"count": 1, "kind": "a"}"#),
    ];
    let points: Vec<(&str, &str)> = (points.iter())
        .map(|(geometry, properties)| (geometry.as_str(), *properties))
        .collect();
    let points = geojson(folder.path(), "points.geojson", 32633, &points);
    let lines = geojson(
        folder.path(),
        "lines.geojson",
        32633,
        &[(
            r#"{"type": "LineString", "coordinates": [[500000, 4980000], [500040, 4980030]]}"#,
            r#"{"code": 4}"#,
        )],
    );
    let square = geojson(
        folder.path(),
        "square.geojson",
        32633,
        &[(
            r#"{"type": "Polygon", "coordinates": [[[500000, 4980000], [500020, 4980000], [500020, 4980020], [500000, 4980020], [500000, 4980000]]]}"#,
            r#"{"code": 300}"#,
        )],
    );

    let heat = run_json(&[
        "heatmap",
        &points,
        &at("heat.tif"),
        "--radius",
        "15",
        "--pixel-size",
        "1",
        "--json",
    ]);
    assert_eq!(
        (
            &heat["features"],
            &heat["used"],
            &heat["points"],
            &heat["without_value"]
        ),
        (&json!(3), &json!(3), &json!(3), &json!(0))
    );
    // The points, from 500010.5 to 500030.5 and 4980010.5 to 4980040.5, widened by the radius.
    assert_eq!((&heat["width"], &heat["height"]), (&json!(51), &json!(61)));
    let (code, printed, errors) = exit_out_and_errors(&[
        "heatmap",
        &points,
        &at("weighed.tif"),
        "--radius",
        "15",
        "--pixel-size",
        "1",
        "--weight",
        "count",
    ]);
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        printed.starts_with("41 x 61 pixels made from 2 points, saved in "),
        "{printed}"
    );
    assert!(
        errors.contains("1 feature has no weight, and is left out"),
        "{errors}"
    );
    let highest = |file: &str| {
        run_json(&["stats", file, "--json"])["bands"][0]["highest"]
            .as_f64()
            .unwrap()
    };
    // Twice the peak of one point, per square kilometre: 3 / (pi r r) for each.
    let peak = 3.0 / (std::f64::consts::PI * 225.0) * 1e6;
    assert!((highest(&at("weighed.tif")) - 2.0 * peak).abs() < 1e-3 * peak);

    let density = run_json(&[
        "line-density",
        &lines,
        &at("density.tif"),
        "--radius",
        "5",
        "--pixel-size",
        "1",
        "--json",
    ]);
    assert_eq!(
        (&density["lines"], &density["width"], &density["height"]),
        (&json!(1), &json!(50), &json!(40))
    );

    let burned = run_json(&[
        "rasterize",
        &square,
        &at("burned.tif"),
        "--values",
        "code",
        "--like",
        &at("density.tif"),
        "--elsewhere",
        "-1",
        "--json",
    ]);
    assert_eq!(
        (&burned["rasterized"], &burned["numbers"], &burned["width"]),
        (&json!(1), &json!("Int16"), &json!(50))
    );
    let stats = run_json(&["stats", &at("burned.tif"), "--json"]);
    let band = &stats["bands"][0];
    assert_eq!(
        (band["lowest"].as_f64(), band["highest"].as_f64()),
        (Some(-1.0), Some(300.0))
    );
    let counted = run_json(&[
        "rasterize",
        &lines,
        &at("count.tif"),
        "--pixel-size",
        "1",
        "--overlap",
        "sum",
        "--all-touched",
        "--json",
    ]);
    assert_eq!(counted["numbers"], json!("Byte"));
    // In one pixel of 100 m, the two points with a count give their sum, or the highest.
    for (overlap, value) in [("sum", 3.0), ("highest", 2.0)] {
        let one = at(&format!("{overlap}.tif"));
        let arguments = [
            "rasterize",
            &points,
            &one,
            "--pixel-size",
            "100",
            "--values",
            "count",
            "--overlap",
            overlap,
        ];
        let (code, _, errors) = exit_out_and_errors(&arguments);
        assert_eq!(code, Some(0), "{errors}");
        assert!(
            errors.contains("1 feature has no value, and is left out"),
            "{errors}"
        );
        assert_eq!(highest(&one), value, "{overlap}");
    }

    // To the cells of a raster: those the square covers.
    let cells = run_json(&[
        "distance",
        &at("burned.tif"),
        &at("to-cells.tif"),
        "--to-values",
        "300",
        "--within",
        "10",
        "--json",
    ]);
    assert_eq!(
        (&cells["band"], &cells["cells"], &cells["width"]),
        (&json!(1), &json!(400), &json!(50))
    );
    let (code, printed, errors) =
        exit_out_and_errors(&["distance", &at("burned.tif"), &at("all-cells.tif")]);
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        printed.starts_with("50 x 40 pixels measured to 2000 cells, saved in "),
        "{printed}"
    );
    // To features: the points, within 3 m.
    let near = run_json(&[
        "distance",
        &points,
        &at("to-points.tif"),
        "--pixel-size",
        "1",
        "--within",
        "3",
        "--json",
    ]);
    assert_eq!(
        (&near["measured"], &near["width"], &near["height"]),
        (&json!(3), &json!(27), &json!(37))
    );
    assert!(highest(&at("to-points.tif")) <= 3.0);

    let refused = |arguments: &[&str]| {
        let (code, _, errors) = exit_out_and_errors(arguments);
        assert!(!Path::new(&at("refused.tif")).exists());
        (code, errors)
    };
    let result = at("refused.tif");
    let (code, errors) = refused(&["heatmap", &points, &result, "--radius", "15"]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--pixel-size"), "{errors}");
    let (code, errors) = refused(&[
        "heatmap",
        &lines,
        &result,
        "--radius",
        "15",
        "--pixel-size",
        "1",
    ]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("feature 0 is a line: a heatmap is made of points"),
        "{errors}"
    );
    let (code, errors) = refused(&[
        "heatmap",
        &points,
        &result,
        "--radius",
        "15",
        "--pixel-size",
        "1",
        "--weight",
        "size",
    ]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("--weight size: the layer has no such column"),
        "{errors}"
    );
    let (code, _) = refused(&[
        "rasterize",
        &square,
        &result,
        "--pixel-size",
        "1",
        "--values",
        "code",
        "--heights",
    ]);
    assert_eq!(code, Some(2));
    let (code, errors) = refused(&[
        "rasterize",
        &square,
        &result,
        "--pixel-size",
        "1",
        "--as-layer",
        "x",
    ]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("rasterize writes a raster"), "{errors}");
    let (code, errors) = refused(&["distance", &at("burned.tif"), &result, "--pixel-size", "1"]);
    assert_eq!(code, Some(2));
    assert!(
        errors.contains("the distance to cells has the pixels of the raster"),
        "{errors}"
    );
    let (code, errors) = refused(&[
        "distance",
        &at("burned.tif"),
        &result,
        "--where",
        "code > 1",
    ]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("are for a file of features"), "{errors}");
    let (code, errors) = refused(&[
        "distance",
        &points,
        &result,
        "--pixel-size",
        "1",
        "--band",
        "1",
    ]);
    assert_eq!(code, Some(2));
    assert!(
        errors.contains("--band and --to-values are for a raster"),
        "{errors}"
    );
    let (code, errors) = refused(&["distance", &at("burned.tif"), &result, "--to-values", "7"]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("no cell of band 1 has one of the values"),
        "{errors}"
    );
}

#[test]
fn features_take_the_values_of_a_raster_at_points_in_polygons_and_on_their_corners() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    // 20 x 20 pixels of 10 m: 100 + 2 per column - 3 per row in their middles, and none at column 4, row 4.
    let heights = at("heights.tif");
    let corner = (500_000.0, 4_983_000.0);
    test_files::write_heights(Path::new(&heights), (20, 20), corner, 10.0, |x, y| {
        match (x, y) == (4, 4) {
            true => f32::NAN,
            false => 100.0 + 2.0 * x as f32 - 3.0 * y as f32,
        }
    });
    let place = |column: f64, row: f64| (corner.0 + 10.0 * column, corner.1 - 10.0 * row);
    let point = |column: f64, row: f64| {
        let (x, y) = place(column, row);
        format!(r#"{{"type": "Point", "coordinates": [{x}, {y}]}}"#)
    };
    let points = [point(12.5, 15.5), point(4.5, 4.5), point(25.0, 3.0)];
    let points: Vec<(&str, &str)> = points.iter().map(|it| (it.as_str(), "{}")).collect();
    let points = geojson(folder.path(), "wells.geojson", 32631, &points);

    let valued = run_json(&[
        "values-at",
        &points,
        &at("valued.gpkg"),
        "--raster",
        &heights,
        "--json",
    ]);
    assert_eq!(
        (
            &valued["made"],
            &valued["without_value"],
            &valued["several"]
        ),
        (&json!(3), &json!(2), &json!(0))
    );
    assert!(valued["raster"].as_str().unwrap().ends_with("heights.tif"));
    assert_eq!(picked(&at("valued.gpkg"), "heights = 79"), json!(1));
    assert_eq!(picked(&at("valued.gpkg"), "heights is null"), json!(2));
    let (code, _, errors) = exit_out_and_errors(&[
        "values-at",
        &points,
        &at("named.gpkg"),
        "--raster",
        &heights,
        "--name",
        "h",
    ]);
    assert_eq!(code, Some(0), "{errors}");
    assert!(
        errors.contains(
            "note: 2 points lie beside the raster or on pixels without data, and have no value"
        ),
        "{errors}"
    );
    assert_eq!(picked(&at("named.gpkg"), "h = 79"), json!(1));
    // A table of points names no coordinate system: it is given one.
    let table = at("wells.csv");
    // Off the middle of a pixel: 79 from the nearest one, 79.5 between the four nearest.
    fs::write(&table, "x,y\n500123,4982848\n").unwrap();
    run_json(&[
        "values-at",
        &table,
        &at("table.gpkg"),
        "--raster",
        &heights,
        "--crs",
        "32631",
        "--nearest",
        "--json",
    ]);
    assert_eq!(picked(&at("table.gpkg"), "heights = 79"), json!(1));

    let square = |(west, north): (f64, f64), (east, south): (f64, f64)| {
        let corners = [
            (west, north),
            (east, north),
            (east, south),
            (west, south),
            (west, north),
        ];
        let corners: Vec<String> = (corners.iter())
            .map(|&(column, row)| {
                let (x, y) = place(column, row);
                format!("[{x}, {y}]")
            })
            .collect();
        format!(
            r#"{{"type": "Polygon", "coordinates": [[{}]]}}"#,
            corners.join(", ")
        )
    };
    let fields = [
        square((2.0, 2.0), (6.0, 6.0)),
        square((15.2, 15.2), (15.4, 15.4)),
    ];
    let fields: Vec<(&str, &str)> = fields.iter().map(|it| (it.as_str(), "{}")).collect();
    let fields = geojson(folder.path(), "fields.geojson", 32631, &fields);
    let summed = run_json(&[
        "stats-in",
        &fields,
        &at("summed.gpkg"),
        "--raster",
        &heights,
        "--stats",
        "pixels,mean,median",
        "--prefix",
        "z",
        "--json",
    ]);
    assert_eq!(
        (&summed["without_value"], &summed["too_small"]),
        (&json!(0), &json!(1))
    );
    let columns = &layer_info(&at("summed.gpkg"))["columns"];
    let names: Vec<&str> = (columns.as_array().unwrap().iter())
        .map(|it| it["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["z_pixels", "z_mean", "z_median"]);
    // 15 pixels: the one without data is left out.
    assert_eq!(
        picked(
            &at("summed.gpkg"),
            "z_pixels = 15 and z_mean > 96.53 and z_mean < 96.54"
        ),
        json!(1)
    );
    assert_eq!(
        picked(&at("summed.gpkg"), "z_pixels = 1 and z_mean = 85"),
        json!(1)
    );

    let line = {
        let (from, to) = (place(2.5, 5.5), place(17.5, 5.5));
        format!(
            r#"{{"type": "LineString", "coordinates": [[{}, {}], [{}, {}]]}}"#,
            from.0, from.1, to.0, to.1
        )
    };
    let road = geojson(folder.path(), "road.geojson", 32631, &[(&line, "{}")]);
    let draped = run_json(&[
        "drape",
        &road,
        &at("draped.gpkg"),
        "--raster",
        &heights,
        "--along-edges",
        "--above",
        "50",
        "--json",
    ]);
    assert_eq!(
        (&draped["kept"], &draped["between"]),
        (&json!(0), &json!(0))
    );
    let info = layer_info(&at("draped.gpkg"));
    assert_eq!(info["corners"], json!(16));
    assert_eq!(
        (&info["heights"]["lowest"], &info["heights"]["highest"]),
        (&json!(139.0), &json!(169.0))
    );

    let refused = |arguments: &[&str]| {
        let (code, _, errors) = exit_out_and_errors(arguments);
        (code, errors)
    };
    let (code, errors) = refused(&[
        "stats-in",
        &fields,
        &at("refused.gpkg"),
        "--raster",
        &heights,
        "--stats",
        "mode",
    ]);
    assert_eq!(code, Some(2));
    assert!(
        errors.contains("mode is none of pixels, sum, mean"),
        "{errors}"
    );
    let (code, errors) = refused(&[
        "stats-in",
        &fields,
        &at("refused.gpkg"),
        "--raster",
        &heights,
        "--stats",
        "most-common",
    ]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains("band 1 holds fractions: the most common value and the share of each are for whole numbers"),
        "{errors}"
    );
    let (code, errors) = refused(&[
        "values-at",
        &points,
        &at("refused.gpkg"),
        "--raster",
        &heights,
        "--band",
        "2",
        "--all-bands",
    ]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("--all-bands"), "{errors}");
    let (code, errors) = refused(&[
        "values-at",
        &fields,
        &at("refused.gpkg"),
        "--raster",
        &heights,
    ]);
    assert_eq!(code, Some(1));
    assert!(
        errors.contains(
            "feature 0 is a polygon: values are read at points, and statistics in polygons"
        ),
        "{errors}"
    );
    let (code, errors) = refused(&[
        "drape",
        &road,
        &at("refused.gpkg"),
        "--raster",
        &at("none.tif"),
    ]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("none.tif"), "{errors}");
    assert!(!Path::new(&at("refused.gpkg")).exists());
}

#[test]
fn a_jpeg_2000_or_jpeg_xl_picture_is_described_and_made_a_geotiff() {
    let folder = tempfile::tempdir().unwrap();
    let result = folder.path().join("new.tif");
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/data/decoded");
    for (name, format, bands) in [
        ("colours.jp2", "JPEG 2000", 3),
        ("heights.jxl", "JPEG XL", 1),
        ("strips.tif", "GeoTIFF with JPEG XL", 3),
    ] {
        let path = samples.join(name);
        let about = run(&["info", "--json"], &path);
        let about: serde_json::Value = serde_json::from_str(&stdout(&about)).unwrap();
        assert_eq!(about["format"], format, "{name}");
        assert_eq!(about["bands"].as_array().unwrap().len(), bands, "{name}");
        let arguments = ["convert".as_ref(), path.as_os_str(), result.as_os_str()];
        let made = geotiffy().args(arguments).arg("--overwrite").output();
        let made = made.unwrap();
        assert!(made.status.success(), "{name}: {made:?}");
        // The exit code of `compare` is 3 when pixels differ.
        let compared = geotiffy().arg("compare").args([&path, &result]).output();
        assert_eq!(compared.unwrap().status.code(), Some(0), "{name}");
    }
}

#[test]
fn a_raster_is_written_as_the_kind_of_file_that_the_name_says() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write(&at("heights.tif"), "ZSTD");
    test_files::write_photograph(&at("photo.tif"), true);
    let convert = |source: &str, result: &str, options: &[&str]| {
        let mut command = geotiffy();
        command.arg("convert").arg(at(source)).arg(at(result));
        command.args(options).output().unwrap()
    };
    for (source, result, options, format) in [
        ("photo.tif", "a.png", &[][..], "PNG"),
        ("photo.tif", "a.jpg", &["--quality", "40"], "JPEG"),
        ("photo.tif", "fine.jpg", &[], "JPEG"),
        ("photo.tif", "a.webp", &[], "WebP"),
        ("heights.tif", "a.img", &["--record"], "Imagine"),
        ("heights.tif", "a.gpkg", &[], "GeoPackage"),
        ("heights.tif", "a.asc", &[], "ASCII"),
        (
            "heights.tif",
            "b.xyz",
            &["--xyz-separator", "comma", "--xyz-header"],
            "XYZ",
        ),
    ] {
        let made = convert(source, result, options);
        assert!(made.status.success(), "{result}: {made:?}");
        let about = run(&["info", "--json"], &at(result));
        let about: serde_json::Value = serde_json::from_str(&stdout(&about)).unwrap();
        let found = about["format"].as_str().unwrap();
        assert!(found.contains(format), "{result}: {found}");
    }
    let size = |name: &str| std::fs::metadata(at(name)).unwrap().len();
    assert!(size("a.jpg") < size("fine.jpg"));
    let text = std::fs::read_to_string(at("b.xyz")).unwrap();
    assert!(text.starts_with("X,Y,Z\n500005,4982995,0\n"), "{text:.60}");

    for (source, result, options, reason) in [
        ("heights.tif", "no.png", &[][..], "8 or 16 bits"),
        ("heights.tif", "no.asc", &["--xyz-header"], "only XYZ text"),
        (
            "photo.tif",
            "no.png",
            &["--quality", "40"],
            "--quality is for",
        ),
    ] {
        let refused = convert(source, result, options);
        let said = String::from_utf8(refused.stderr).unwrap();
        assert!(!refused.status.success() && said.contains(reason), "{said}");
        assert!(!at(result).exists());
    }
}

#[test]
fn other_tools_and_edits_write_other_kinds_of_file_too() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write(&at("heights.tif"), "ZSTD");
    let ask = |arguments: &[&str]| {
        let made = geotiffy().current_dir(&folder).args(arguments).output();
        let made = made.unwrap();
        assert!(made.status.success(), "{arguments:?}: {made:?}");
    };
    ask(&["terrain", "hillshade", "heights.tif", "shade.png"]);
    ask(&["calculate", "A * 2", "heights.tif", "double.asc"]);
    ask(&["distance", "heights.tif", "far.xyz", "--to-values", "0"]);
    assert!(
        std::fs::read(at("shade.png"))
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    let text = std::fs::read_to_string(at("double.asc")).unwrap();
    assert!(text.lines().nth(6).unwrap().starts_with("0 1.5 3 "));
    let text = std::fs::read_to_string(at("far.xyz")).unwrap();
    assert!(text.starts_with("500005 4982995 0\n500015 4982995 10\n"));
}

/// SRTM heights are known by their name and size alone, and XYZ text by its lines.
#[test]
fn heights_as_srtm_and_as_text_are_made_a_geotiff() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let heights: Vec<u8> = (0..1201 * 1201)
        .flat_map(|index| ((index % 1201) as i16).to_be_bytes())
        .collect();
    std::fs::write(at("N10E020.hgt"), heights).unwrap();
    std::fs::write(
        at("points.xyz"),
        "10 20 1.5\n20 20 2.5\n10 10 3.5\n20 10 4.5\n",
    )
    .unwrap();
    for (name, format, width) in [
        ("N10E020.hgt", "SRTM heights", 1201),
        ("points.xyz", "XYZ text", 2),
    ] {
        let about = run(&["info", "--json"], &at(name));
        let about: serde_json::Value = serde_json::from_str(&stdout(&about)).unwrap();
        assert_eq!(about["format"], format);
        assert_eq!(about["width"], width);
        let result = at("new.tif");
        let made = (geotiffy().arg("convert"))
            .args([&at(name), &result])
            .arg("--overwrite")
            .output();
        assert!(made.unwrap().status.success());
        let compared = geotiffy()
            .arg("compare")
            .args([&at(name), &result])
            .output();
        assert_eq!(compared.unwrap().status.code(), Some(0), "{name}");
    }
}

#[test]
fn a_note_says_that_heights_without_a_unit_count_in_feet() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let (silent, named, slope) = (at("silent.tif"), at("named.tif"), at("slope.tif"));
    for file in [&silent, &named] {
        let corner = (6_500_000.0, 2_000_000.0);
        test_files::write_hills(Path::new(file), 2229, corner, (10.0, -10.0));
    }
    test_files::measure_in(Path::new(&named), "US survey foot");
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {errors}");
        (stdout(&output), errors.contains("silent.tif: The file does not say what its heights are measured in. They count as US survey feet"))
    };
    let place = ["--at", "6501000,1999000"];
    let commands: [&[&str]; 8] = [
        &["volume", "--level", "100"],
        &["volume", "--between", "100,200"],
        &["water", place[0], place[1]],
        &["viewshed", place[0], place[1]],
        &["flow", "--drains-to", "6501000,1999000"],
        &[
            "profile",
            "--line",
            "6501000,1999000,6502000,1999000",
            "--line-of-sight",
        ],
        &["change", &named],
        &["terrain", "slope", "--overwrite"],
    ];
    for command in commands {
        let of = |file: &str| {
            let mut all = command.to_vec();
            all.insert(
                if command[0] == "terrain" {
                    2
                } else {
                    command.len()
                },
                file,
            );
            if command[0] == "terrain" {
                all.insert(3, &slope);
            }
            run(&all)
        };
        let ((found, is_noted), (same, is_noted_too)) = (of(&silent), of(&named));
        assert!(is_noted && !is_noted_too, "{command:?}");
        // Those two show the values as the file has them.
        if command[0] != "profile" && !command.contains(&"--between") {
            let same = same.replace("named.tif", "silent.tif");
            assert_eq!(found, same, "{command:?}");
        }
    }
    // It matters not for the direction in which the ground falls.
    assert!(!run(&["terrain", "aspect", &silent, &at("aspect.tif")]).1);
    let volume = run_json(&["volume", &silent, "--level", "100", "--json"]);
    assert_eq!(volume["unit"], "US survey foot");
}

/// `geotiffy heights`, with a folder of its own for the models that are downloaded.
fn heights(folder: &Path, arguments: &[&str]) -> Output {
    geotiffy()
        .current_dir(folder)
        .env("GEOTIFFY_SETTINGS", folder.join("settings.ron"))
        .arg("heights")
        .args(arguments)
        .output()
        .unwrap()
}

#[test]
fn heights_shows_what_a_surface_counts_from_and_counts_it_from_the_sea() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    test_files::write_surface(&here.join("dsm.tif"), (20, 20), 100.0, |_, _| 100.0);
    let shown = heights(here, &["dsm.tif", "--json"]);
    let shown: Value = serde_json::from_slice(&shown.stdout).unwrap();
    assert_eq!(
        (&shown["heights"], &shown["from"]),
        (&Value::Null, &Value::Null)
    );
    let models: Vec<&str> = (shown["models"].as_array().unwrap().iter())
        .map(|it| it["name"].as_str().unwrap())
        .collect();
    assert!(models.ends_with(&["EGM2008", "EGM96"]), "{models:?}");
    assert_eq!(shown["models"][models.len() - 1]["here"], true);

    let refused = heights(here, &["dsm.tif", "sea.tif", "--to", "EGM2008"]);
    let error = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        error.contains("does not say what its heights count from"),
        "{error}"
    );
    let done = heights(
        here,
        &[
            "dsm.tif",
            "sea.tif",
            "--from",
            "ellipsoid",
            "--to",
            "EGM2008",
            "--json",
        ],
    );
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let done: Value = serde_json::from_slice(&done.stdout).unwrap();
    // As in the tests of the engine, by PROJ.
    let mean = done["added"]["mean"].as_f64().unwrap();
    assert!((mean + 47.11).abs() < 0.05, "{mean}");
    assert_eq!(done["to"], "EGM2008 height (EGM2008)");

    // Now the file says it, and needs no --from.
    let shown = stdout(&heights(here, &["sea.tif"]));
    assert!(shown.contains("EGM2008 height (by EGM2008)"), "{shown}");
    let back = heights(here, &["sea.tif", "back.tif", "--to", "ellipsoid"]);
    // Two that do not match are told apart by what compares them.
    std::fs::write(here.join("points.csv"), "name,x,y,h\na,500050,3999950,1\n").unwrap();
    let line = "500100,3999000,501900,3999000";
    for (arguments, is_told) in [
        (&["change", "sea.tif", "back.tif"][..], true),
        (&["change", "sea.tif", "sea.tif"], false),
        (&["change", "sea.tif", "dsm.tif"], false),
        (&["volume", "sea.tif", "--against", "back.tif"], true),
        (&["volume", "sea.tif", "--against", "dsm.tif"], false),
        (
            &[
                "sections", "sea.tif", "back.tif", "--line", line, "--every", "500", "--width",
                "100",
            ],
            true,
        ),
        (
            &[
                "sections", "sea.tif", "dsm.tif", "--line", line, "--every", "500", "--width",
                "100",
            ],
            false,
        ),
        (&["sample", "sea.tif", "points.csv", "--crs", "4979"], true),
        (&["sample", "sea.tif", "points.csv"], false),
    ] {
        let output = geotiffy()
            .current_dir(here)
            .args(arguments)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
        assert_eq!(
            errors.contains("with geotiffy heights"),
            is_told,
            "{errors}"
        );
    }
    for arguments in [
        &["info", "back.tif"][..],
        &["compare", "dsm.tif", "back.tif"],
    ] {
        let output = geotiffy()
            .current_dir(here)
            .args(arguments)
            .output()
            .unwrap();
        let text = stdout(&output);
        assert!(text.contains(", heights above the ellipsoid"), "{text}");
    }
    let text = stdout(&back);
    assert!(
        text.starts_with("From EGM2008 height (EGM2008) to above the ellipsoid: +47."),
        "{text}"
    );
}

#[test]
fn heights_asks_before_it_downloads_a_model() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    fs::write(here.join("points.csv"), "x,y,z\n2.3,48.8,120.5\n").unwrap();
    let arguments = [
        "points.csv",
        "sea.gpkg",
        "--crs",
        "4326",
        "--from",
        "ellipsoid",
        "--to",
        "RAF20",
    ];
    let output = heights(here, &arguments);
    let error = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(1), "{error}");
    assert!(
        error.contains("RAF20 is not on this computer yet")
            && error.contains("--download gets it from cdn.proj.org"),
        "{error}"
    );
    let files = fs::read_dir(here).unwrap().count();
    assert_eq!(files, 1);
}

#[test]
fn heights_counts_those_of_points_from_the_sea_in_a_column_or_in_the_points() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path();
    fs::write(here.join("points.csv"), "x,y,z,top\n3.0,48.0,150,200\n").unwrap();
    let to = ["--crs", "4326", "--from", "ellipsoid", "--to", "EGM2008"];
    let run = |result: &str, more: &[&str]| {
        let output = heights(here, &[&["points.csv", result], &to[..], more].concat());
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        geotiffy_core::Features::open(here.join(result), &mut |_| {
            std::ops::ControlFlow::Continue(())
        })
        .unwrap()
    };
    // 45.9428 m by PROJ, as in the tests of the engine.
    let made = run("in points.gpkg", &[]);
    let height = made.heights(0).unwrap().0;
    assert!((height - 104.0572).abs() < 0.003, "{height}");
    let made = run("in column.gpkg", &["--column", "top", "--unit", "ft"]);
    assert_eq!(made.heights(0).unwrap().0, 150.0);
    let column = made.column_named("top").unwrap();
    let Some(geotiffy_core::Entry::Number(top)) = made.entry(0, column) else {
        panic!("no number");
    };
    assert!((top - (200.0 - 45.9428 / 0.3048)).abs() < 0.01, "{top}");
}

#[test]
fn info_lists_the_layers_of_a_mission_and_says_what_the_heights_of_a_route_count_from() {
    let folder = tempfile::tempdir().unwrap();
    let flight = folder.path().join("flight.kmz");
    let place = |index: u32, x: f64| {
        format!(
            "<Placemark><Point><coordinates>{x},47.25</coordinates></Point><w:index>{index}</w:index>\
             <w:executeHeight>640.5</w:executeHeight></Placemark>"
        )
    };
    let routes = format!(
        "<kml xmlns:w=\"http://www.dji.com/wpmz/1.0.6\"><Document><Folder>\
         <w:executeHeightMode>WGS84</w:executeHeightMode>{}{}</Folder></Document></kml>",
        place(0, 11.5),
        place(1, 11.501)
    );
    test_files::write_zip(&flight, &[("wpmz/waylines.wpml", routes.as_bytes())]);
    let info = |more: &[&str]| {
        let output = (geotiffy().arg("info").arg(&flight).args(more))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        stdout(&output)
    };
    let found: Value = serde_json::from_str(&info(&["--json"])).unwrap();
    assert_eq!(found["format"], "DJI mission");
    let names: Vec<_> = (found["layers"].as_array().unwrap().iter())
        .map(|layer| layer["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Routes", "Waypoints"]);
    let routes = info(&["--layer", "Routes"]);
    assert!(
        routes.contains("WGS 84 (EPSG:4979), heights above the ellipsoid"),
        "{routes}"
    );
}

#[test]
fn a_folder_of_tiles_is_read_as_one_raster_and_what_is_left_out_is_named() {
    let folder = tempfile::tempdir().unwrap();
    let (whole, tiles) = (folder.path().join("whole.tif"), folder.path().join("tiles"));
    test_files::write(&whole, "ZSTD");
    fs::create_dir(&tiles).unwrap();
    // The two halves of the sample, and a file with other pixels.
    for (name, area, more) in [
        ("east.tif", "501500,4981000,503000,4983000", None),
        ("west.tif", "500000,4981000,501500,4983000", None),
        ("coarse.tif", "500000,4981000,503000,4983000", Some("20")),
    ] {
        let mut command = geotiffy();
        command.arg("convert").arg(&whole).arg(tiles.join(name));
        command.args(["--area", area]);
        command.args(more.iter().flat_map(|size| ["--pixel-size", size]));
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    let about = run_json(&["info", tiles.to_str().unwrap(), "--json"]);
    assert_eq!(
        (&about["width"], &about["height"]),
        (&json!(300), &json!(200))
    );
    assert_eq!(about["tiles"]["files"], json!(["east.tif", "west.tif"]));
    let left_out = &about["tiles"]["left_out"];
    assert_eq!(left_out.as_array().unwrap().len(), 1);
    assert_eq!(left_out[0]["file"], "coarse.tif");
    let reason = left_out[0]["reason"].as_str().unwrap();
    assert!(reason.contains("pixels"), "{reason}");
    let text = stdout(&run(&["info"], &tiles));
    for expected in [
        "Tiles         2\n".to_owned(),
        format!("Left out      coarse.tif: {reason}\n"),
    ] {
        assert!(text.contains(&expected), "no {expected:?} in\n{text}");
    }
    assert_eq!(
        run_json(&["info", whole.to_str().unwrap(), "--json"])["tiles"],
        json!(null)
    );

    // Whatever works something out says what it is without, and works it out for the rest.
    let (parts, one) = (run(&["stats"], &tiles), run(&["stats"], &whole));
    let note = format!(
        "note: {} is left out: {reason}\n",
        tiles.join("coarse.tif").display()
    );
    assert_eq!(String::from_utf8_lossy(&parts.stderr), note);
    let bands = |output: &Output| {
        let text = stdout(output);
        text[text.find("Band").unwrap_or(0)..].to_owned()
    };
    assert_eq!(bands(&parts), bands(&one));

    // They are only read.
    let output = geotiffy()
        .args(["edit", "--in-place", "--everywhere", "--add", "1"])
        .arg(&tiles)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8_lossy(&output.stderr);
    let refusal = "a folder of tiles is only read: convert it to a GeoTIFF file, and edit that";
    assert!(errors.contains(refusal), "{errors}");
}

/// `--overwrite` is for the result of an earlier run. A file that the new one is made from is never replaced by it.
#[test]
fn overwrite_never_replaces_a_file_that_the_result_is_made_from() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let (a, b) = (at("a.tif"), at("b.tif"));
    for (file, height) in [(&a, 5.0), (&b, 1.0)] {
        let corner = test_files::GROUND_CORNER;
        let still = (0.0, 0.0);
        test_files::write_ground(Path::new(file), corner, 1.0, (4, 4), still, |_, _| height);
    }
    let square = |name: &str, west: i32| {
        let file = at(name);
        let east = west + 2;
        let text = format!(
            r#"{{"type": "FeatureCollection", "features": [{{"type": "Feature", "properties": {{"name": "x"}}, "geometry":
            {{"type": "Polygon", "coordinates": [[[{west}, 0], [{east}, 0], [{east}, 2], [{west}, 2], [{west}, 0]]]}}}}]}}"#
        );
        std::fs::write(&file, text).unwrap();
        file
    };
    let (one, two) = (square("one.geojson", 0), square("two.geojson", 1));
    let cases: &[(&[&str], &str)] = &[
        (
            &["convert", &a, &b, "--like", &b, "--resampling", "nearest"],
            &b,
        ),
        (&["rasterize", &one, &b, "--like", &b], &b),
        (&["edit", &a, &b, "--copy-from", &b, "--everywhere"], &b),
        (&["edit", &a, &b, "--marked-by", &b, "--value", "7"], &b),
        (&["intersection", &one, &two, "--with", &two], &two),
        (&["join-location", &one, &two, "--with", &two], &two),
        (&["merge", &one, &two, &two], &two),
        (
            &[
                "select",
                &one,
                &two,
                "--location",
                "intersects",
                "--with",
                &two,
            ],
            &two,
        ),
    ];
    // The areas that are measured, in the coordinates of the surveys.
    let site = at("site.geojson");
    let (west, north) = test_files::GROUND_CORNER;
    let ring = [(0.0, 0.0), (4.0, 0.0), (4.0, -4.0), (0.0, 0.0)]
        .map(|(east, up)| format!("[{}, {}]", west + east, north + up));
    std::fs::write(
        &site,
        format!(
            r#"{{"type": "FeatureCollection", "crs": {{"type": "name", "properties": {{"name": "urn:ogc:def:crs:EPSG::32631"}}}},
            "features": [{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Polygon", "coordinates": [[{}]]}}}}]}}"#,
            ring.join(", ")
        ),
    )
    .unwrap();
    let mut cases = cases.to_vec();
    let change = ["change", &a, &b, "--areas", &site, "--polygons", &site];
    cases.push((&change, &site));
    for (arguments, input) in cases {
        let before = std::fs::read(input).unwrap();
        let output = geotiffy()
            .args(arguments)
            .arg("--overwrite")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status.code(), Some(1), "{arguments:?}: {errors}");
        assert!(
            errors.contains("the file being read") || errors.contains("is being read"),
            "{arguments:?}: {errors}"
        );
        assert!(
            std::fs::read(input).unwrap() == before,
            "{arguments:?} replaced it"
        );
    }
}

#[test]
fn findings_take_photos_which_are_copied_beside_the_file_and_can_say_the_place() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // Taken on the equator at the middle of UTM zone 31, looking east.
    let exif = [
        ("EXIF_GPSLatitude", "(0) (0) (0)"),
        ("EXIF_GPSLatitudeRef", "N"),
        ("EXIF_GPSLongitude", "(3) (0) (0)"),
        ("EXIF_GPSLongitudeRef", "E"),
        ("EXIF_DateTimeOriginal", "2026:08:26 10:11:12"),
    ];
    test_files::write_photo(Path::new(&at("door.jpg")), (32, 24), &exif, None);
    test_files::write_photo(Path::new(&at("wall.jpg")), (32, 24), &[], None);
    let site = at("site.gpkg");
    assert_eq!(
        run(&["findings", &site, "--new", "--crs", "32631"]).0,
        Some(0)
    );

    // The place and the day are those of the photo, and the photo is the finding's.
    let added = run(&[
        "findings",
        &site,
        "--add",
        "--at-photo",
        &at("door.jpg"),
        "--title",
        "A step",
    ]);
    assert_eq!(added.0, Some(0), "{}", added.2);
    let changed = run(&[
        "findings",
        &site,
        "--change",
        "1",
        "--photo",
        &at("wall.jpg"),
        "--json",
    ]);
    assert_eq!(changed.0, Some(0), "{}", changed.2);
    let listed: serde_json::Value = serde_json::from_str(&changed.1).unwrap();
    let first = &listed["findings"][0];
    // PROJ puts 3 degrees east on the equator at 500 000 m east and 0 m north, to less than a millimetre.
    assert!(
        (first["x"].as_f64().unwrap() - 500_000.0).abs() < 0.001,
        "{first}"
    );
    assert!(first["y"].as_f64().unwrap().abs() < 0.001, "{first}");
    assert_eq!(first["found"], "2026-08-26");
    assert_eq!(first["photos"], serde_json::json!(["door.jpg", "wall.jpg"]));
    assert_eq!(first["photos_gone"], serde_json::json!([]));
    let copies = folder.path().join("site-photos");
    assert_eq!(listed["photo_folder"], copies.to_str().unwrap());
    assert_eq!(
        std::fs::read(copies.join("door.jpg")).unwrap(),
        std::fs::read(at("door.jpg")).unwrap()
    );

    // A copy that is gone is said, and a photo is taken from the finding by its name.
    std::fs::remove_file(copies.join("door.jpg")).unwrap();
    let text = run(&["findings", &site]);
    assert!(
        text.1
            .contains("    Photos      door.jpg (gone), wall.jpg\n"),
        "{}",
        text.1
    );
    let fewer = run(&[
        "findings",
        &site,
        "--change",
        "1",
        "--remove-photo",
        "door.jpg",
        "--json",
    ]);
    let listed: serde_json::Value = serde_json::from_str(&fewer.1).unwrap();
    assert_eq!(
        listed["findings"][0]["photos"],
        serde_json::json!(["wall.jpg"])
    );
    assert!(copies.join("wall.jpg").exists());

    // What cannot be done is said, and the file stays as it was.
    let before = std::fs::read(&site).unwrap();
    for (arguments, expected) in [
        (
            vec!["--add", "--title", "No place"],
            "--add needs the place of the finding: --at, or --at-photo",
        ),
        (
            vec!["--add", "--title", "Nowhere", "--at-photo", &at("wall.jpg")],
            "wall.jpg does not say where it was taken",
        ),
        (
            vec!["--change", "1", "--photo", &site],
            "site.gpkg: it holds no raster",
        ),
        (
            vec!["--change", "1", "--remove-photo", "door.jpg"],
            "finding 1 has no photo \"door.jpg\"",
        ),
    ] {
        let all: Vec<&str> = ["findings", site.as_str()]
            .into_iter()
            .chain(arguments)
            .collect();
        let refused = run(&all);
        assert_ne!(refused.0, Some(0), "{all:?}");
        assert!(
            refused.2.contains(expected),
            "{}\nexpected: {expected}",
            refused.2
        );
        assert_eq!(std::fs::read(&site).unwrap(), before);
    }
}

#[test]
fn findings_are_written_as_a_report_for_a_browser_and_as_a_table_for_a_spreadsheet() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let site = at("site.gpkg");
    test_files::write_hills(
        Path::new(&at("hills.tif")),
        32631,
        (500_000.0, 4_983_000.0),
        (10.0, -10.0),
    );
    test_files::write_photo(Path::new(&at("door.jpg")), (32, 24), &[], None);
    assert_eq!(
        run(&["findings", &site, "--new", "--crs", "32631"]).0,
        Some(0)
    );
    for (title, place) in [("Step <1>", "500100,4982900"), ("Crack", "500400,4982700")] {
        let added = run(&[
            "findings",
            &site,
            "--add",
            "--title",
            title,
            "--at",
            place,
            "--photo",
            &at("door.jpg"),
        ]);
        assert_eq!(added.0, Some(0), "{}", added.2);
    }

    // Both at once, and nothing is listed then.
    let written = run(&[
        "findings",
        &site,
        "--report",
        &at("report.html"),
        "--csv",
        &at("site.csv"),
        "--under",
        &at("hills.tif"),
        "--report-title",
        "The site",
        "--per-page",
        "1",
    ]);
    assert_eq!(
        (written.0, written.1.as_str()),
        (Some(0), ""),
        "{}",
        written.2
    );
    assert!(
        written.2.contains("Wrote")
            && written.2.contains("report.html")
            && written.2.contains("site.csv")
    );
    assert!(!written.2.contains("Changed"), "{}", written.2);
    let html = fs::read_to_string(at("report.html")).unwrap();
    assert!(html.contains("<h1>The site</h1>") && html.contains("<h3>1. Step &lt;1&gt;</h3>"));
    assert!(html.contains("2 findings: 2 open, 0 fixed, 0 checked again, of site.gpkg."));
    // A page for each finding, with its photo, and a map.
    assert_eq!(
        html.matches("<section class=\"together new-page\">")
            .count(),
        2
    );
    assert_eq!(html.matches("<figure class=\"photo tall-110\">").count(), 2);
    assert!(html.contains("<svg "));
    let csv = fs::read_to_string(at("site.csv")).unwrap();
    assert_eq!(csv.matches("\r\n").count(), 3);
    assert!(csv.contains("\r\n2,Crack,,,open,"), "{csv}");

    // A file that is there stays, unless --overwrite says otherwise, and the findings are never replaced.
    let again = run(&["findings", &site, "--report", &at("report.html")]);
    assert_eq!(again.0, Some(1));
    assert!(again.2.contains("exists"), "{}", again.2);
    let again = run(&[
        "findings",
        &site,
        "--report",
        &at("report.html"),
        "--overwrite",
        "--json",
    ]);
    assert_eq!(again.0, Some(0), "{}", again.2);
    let json: serde_json::Value = serde_json::from_str(&again.1).unwrap();
    assert_eq!(json["report"], at("report.html"));
    assert_eq!(json["csv"], serde_json::Value::Null);
    // As many as fit, unless asked otherwise: only the first finding begins a page.
    let html = fs::read_to_string(at("report.html")).unwrap();
    assert_eq!(
        html.matches("<section class=\"together new-page\">")
            .count(),
        1
    );
    assert!(html.contains("<h1>Findings</h1>"));
    let over = run(&["findings", &site, "--csv", &site, "--overwrite"]);
    assert_eq!(over.0, Some(1));
    assert!(over.2.contains("its name must end in .csv"), "{}", over.2);

    // What goes with a report asks for one, and --overwrite for something to overwrite.
    for (arguments, says) in [
        (vec!["--per-page", "2"], "--report"),
        (
            vec!["--report", "r.html", "--per-page", "3"],
            "a printed page holds 1, 2 or fit",
        ),
        (
            vec!["--overwrite"],
            "--overwrite is for --new, --report and --csv",
        ),
    ] {
        let mut all = vec!["findings", site.as_str()];
        all.extend(arguments);
        let refused = run(&all);
        assert_eq!(refused.0, Some(2), "{all:?}");
        assert!(refused.2.contains(says), "{}", refused.2);
    }
}

#[test]
fn findings_are_kept_in_a_file_that_is_listed_added_to_and_changed() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let site = at("site.gpkg");
    let made = run(&[
        "findings",
        &site,
        "--new",
        "--crs",
        "32633",
        "--levels",
        "Note, At once",
        "--surveyed",
        "2026-12-31",
        "--equipment",
        "A drone with RTK",
    ]);
    assert_eq!((made.0, made.1.as_str()), (Some(0), ""), "{}", made.2);
    assert!(made.2.starts_with("note: Made "), "{}", made.2);
    // It is not made twice, unless asked.
    let again = run(&["findings", &site, "--new"]);
    assert_eq!(again.0, Some(1));
    assert!(
        again
            .2
            .ends_with("site.gpkg exists already: --overwrite replaces it\n"),
        "{}",
        again.2
    );

    let added = run(&[
        "findings",
        &site,
        "--add",
        "--at",
        "500010.5,4000020",
        "--title",
        "A step at the joint",
        "--level",
        "at once",
        "--measured",
        "1.25",
        "--unit",
        "in",
        "--measured-by",
        "site",
        "--limit",
        "0.5",
        "--limit-from",
        "The client's rule",
        "--to-do",
        "Grind the edge",
        "--found",
        "2027-01-01",
    ]);
    assert_eq!(added.0, Some(0), "{}", added.2);
    assert!(
        added.2.starts_with("note: Added finding 1 in "),
        "{}",
        added.2
    );
    // A place in longitude and latitude is converted to the coordinates of the file: 15 E is the middle of zone 33.
    let pond = run_json(&[
        "findings", &site, "--add", "--at", "15,0", "--at-crs", "4326", "--title", "A pond",
        "--json",
    ]);
    let second = &pond["findings"][1];
    assert!(
        (second["x"].as_f64().unwrap() - 500_000.0).abs() < 0.001,
        "{second}"
    );
    assert!(second["y"].as_f64().unwrap().abs() < 0.001, "{second}");

    let listed = run(&["findings", &site]);
    assert_eq!(listed.0, Some(0));
    let text = &listed.1;
    assert!(
        text.contains("\nCRS         WGS 84 / UTM zone 33N (EPSG:32633)\n"),
        "{text}"
    );
    assert!(text.contains("\nFindings    2: 2 open\n"), "{text}");
    assert!(text.contains("\nLevels      Note, At once\n"), "{text}");
    assert!(
        text.contains("\nSurveyed    2026-12-31\nEquipment   A drone with RTK\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "\n1  A step at the joint  (open, At once)\n    At          500010.5, 4000020\n"
        ),
        "{text}"
    );
    assert!(text.contains("\n    Measured    1.25 in (site), at most 0.5 in: fails\n    Limit from  The client's rule\n"), "{text}");
    assert!(text.contains("\n2  A pond  (open)\n"), "{text}");

    // A change leaves what is not given, and "none" takes a number away.
    let changed = run_json(&[
        "findings",
        &site,
        "--change",
        "1",
        "--state",
        "checked again",
        "--measured",
        "0.25",
        "--new-page",
        "yes",
        "--note",
        "ground on 2027-01-02",
        "--json",
    ]);
    let first = &changed["findings"][0];
    assert_eq!(first["number"], 1);
    assert_eq!(first["title"], "A step at the joint");
    assert_eq!(first["state"], "checked again");
    assert_eq!(first["level"], "At once");
    assert_eq!(
        (&first["measured"], &first["limit"]),
        (&json!(0.25), &json!(0.5))
    );
    assert_eq!(
        (&first["measured_by"], &first["limit_is"]),
        (&json!("site"), &json!("at most"))
    );
    assert_eq!(
        (&first["passes"], &first["new_page"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(first["found"], "2027-01-01");
    assert_eq!(changed["levels"], json!(["Note", "At once"]));
    assert_eq!(changed["survey"]["surveyed"], "2026-12-31");
    assert_eq!(changed["crs"]["epsg"], 32633);
    assert_eq!(changed["not_kept"], json!([]));
    let without = run_json(&[
        "findings", &site, "--change", "1", "--limit", "none", "--level", "none", "--json",
    ]);
    let first = &without["findings"][0];
    assert_eq!(
        (&first["limit"], &first["limit_is"], &first["passes"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    assert_eq!(first["level"], Value::Null);

    // The words of the levels are the user's, and one that a finding has can be renamed but not dropped.
    run(&["findings", &site, "--change", "2", "--level", "Note"]);
    let dropped = run(&["findings", &site, "--levels", "At once"]);
    assert_eq!(dropped.0, Some(1));
    assert_eq!(
        dropped.2,
        "error: 1 finding still has the level \"Note\": give it another level first\n"
    );
    let renamed = run_json(&[
        "findings",
        &site,
        "--rename-level",
        "note=Watch it",
        "--levels",
        "At once,Watch it",
        "--json",
    ]);
    assert_eq!(renamed["levels"], json!(["At once", "Watch it"]));
    assert_eq!(renamed["findings"][1]["level"], "Watch it");

    // What is wrong is said, and the file stays as it was.
    let before = std::fs::read(&site).unwrap();
    let loose = run(&["findings", &site, "--title", "Another"]);
    assert_eq!(loose.0, Some(2));
    assert!(loose.2.starts_with("error: say which finding that is for: --add for a new one, or --change with its number\n"), "{}", loose.2);
    let beyond = run(&["findings", &site, "--change", "3", "--note", "none"]);
    assert_eq!(
        (beyond.0, beyond.2.as_str()),
        (Some(1), "error: there is no finding 3: there are 2\n")
    );
    let day = run(&["findings", &site, "--change", "1", "--found", "yesterday"]);
    assert_eq!(
        (day.0, day.2.as_str()),
        (
            Some(1),
            "error: the day it was found is \"yesterday\": a day is written as 2027-01-31\n"
        )
    );
    let state = run(&["findings", &site, "--change", "1", "--state", "done"]);
    assert_eq!(state.0, Some(2));
    assert!(
        state
            .2
            .contains("it is one of open, fixed and \"checked again\""),
        "{}",
        state.2
    );
    assert_eq!(std::fs::read(&site).unwrap(), before);

    let removed = run(&["findings", &site, "--remove", "1"]);
    assert_eq!(removed.0, Some(0));
    assert!(
        removed
            .2
            .starts_with("note: Removed finding 1, \"A step at the joint\" in "),
        "{}",
        removed.2
    );
    let left = run_json(&["findings", &site, "--json"]);
    assert_eq!(left["findings"].as_array().unwrap().len(), 1);
    assert_eq!(left["findings"][0]["title"], "A pond");

    // A file with a column of its own is listed, and changed only when that is wanted.
    let typed = at("typed.geojson");
    std::fs::write(&typed, r#"{"type": "FeatureCollection", "features": [{"type": "Feature", "geometry": {"type": "Point", "coordinates": [10.5, 20.25]}, "properties": {"title": "A crack", "crew": "north"}}]}"#).unwrap();
    let other = at("other.gpkg");
    let saved = run(&["convert", &typed, &other, "--as-layer", "findings"]);
    assert_eq!(saved.0, Some(0), "{}", saved.2);
    let listed = run_json(&["findings", &other, "--json"]);
    assert_eq!(listed["not_kept"], json!(["crew"]));
    let refused = run(&["findings", &other, "--change", "1", "--who", "The crew"]);
    assert_eq!(refused.0, Some(1));
    assert!(refused.2.ends_with("other.gpkg holds what is not of findings, which a change does not keep: \"crew\". --drop-others goes on without it\n"), "{}", refused.2);
    let kept = run_json(&[
        "findings",
        &other,
        "--change",
        "1",
        "--who",
        "The crew",
        "--drop-others",
        "--json",
    ]);
    assert_eq!(kept["not_kept"], json!([]));
    assert_eq!(kept["findings"][0]["who"], "The crew");
}

#[test]
fn pack_puts_a_project_with_its_files_and_findings_into_a_folder_or_a_zip() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    fs::create_dir(at("job")).unwrap();
    let hills = at("job/hills.tif");
    test_files::write_hills(
        Path::new(&hills),
        32631,
        (500_000.0, 4_983_000.0),
        (2.0, -2.0),
    );
    test_files::build_overviews(Path::new(&hills), "AVERAGE", &[2], true);
    // A made-up place: on the equator at the middle of UTM zone 31.
    let exif = [
        ("EXIF_GPSLatitude", "(0) (0) (0)"),
        ("EXIF_GPSLatitudeRef", "N"),
        ("EXIF_GPSLongitude", "(3) (0) (0)"),
        ("EXIF_GPSLongitudeRef", "E"),
        ("EXIF_Model", "Model 5"),
    ];
    test_files::write_photo(Path::new(&at("door.jpg")), (32, 24), &exif, None);
    let site = at("job/site.gpkg");
    assert_eq!(
        run(&["findings", &site, "--new", "--crs", "32631"]).0,
        Some(0)
    );
    let added = run(&[
        "findings",
        &site,
        "--add",
        "--at-photo",
        &at("door.jpg"),
        "--title",
        "A step",
    ]);
    assert_eq!(added.0, Some(0), "{}", added.2);
    let relief = json!({"geotiffy_style": 1, "show": {"relief": {"band": 1, "light": {"direction": 315, "height": 45, "exaggeration": 1}}}});
    let project = json!({
        "geotiffy_project": 13,
        "crs": null,
        "view": null,
        "layers": [{"file": "hills.tif", "name": "Hills", "shown": true, "opacity": 1.0, "style": relief}],
        "findings": "site.gpkg",
    });
    let map = at("job/map.geotiffy");
    fs::write(&map, project.to_string()).unwrap();

    // What it would hold, without writing anything.
    let listed = run(&["pack", &map, "--list"]);
    assert_eq!(listed.0, Some(0), "{}", listed.2);
    let lines: Vec<&str> = listed.1.lines().collect();
    assert_eq!(lines.len(), 5, "{}", listed.1);
    assert!(
        lines[0].contains("  files/hills.tif  from "),
        "{}",
        listed.1
    );
    assert!(lines[4].starts_with("4 files, "), "{}", listed.1);
    assert_eq!(
        listed.2,
        "note: 1 photo goes as it is, with what it says of its place, its time and the camera\n"
    );
    let as_json = run_json(&["pack", &map, "--list", "--json"]);
    let names: Vec<&str> = (as_json["files"].as_array().unwrap().iter())
        .map(|file| file["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "files/hills.tif",
            "files/hills.tif.ovr",
            "findings/site.gpkg",
            "findings/site-photos/door.jpg"
        ]
    );
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);

    // A folder, with the report.
    let pack = at("To share");
    let packed = run_json(&[
        "pack",
        &map,
        &pack,
        "--report",
        "--report-title",
        "The site",
        "--per-page",
        "1",
        "--under",
        &hills,
        "--json",
    ]);
    assert_eq!(packed["zip"], false, "{packed}");
    assert_eq!(packed["project"], "To share.geotiffy");
    assert_eq!(packed["report"], "To share-report.html");
    assert_eq!(packed["csv"], "To share-findings.csv");
    assert_eq!(packed["count"], 7);
    let inside = |name: &str| Path::new(&pack).join(name);
    for file in as_json["files"].as_array().unwrap() {
        let name = file["name"].as_str().unwrap();
        assert_eq!(
            fs::metadata(inside(name)).unwrap().len(),
            file["bytes"].as_u64().unwrap(),
            "{name}"
        );
    }
    let html = fs::read_to_string(inside("To share-report.html")).unwrap();
    assert!(html.contains("<h1>The site</h1>") && html.contains("A step"));
    // The pack is a project like any other, with its findings.
    let moved = at("moved");
    fs::rename(&pack, &moved).unwrap();
    let there = Path::new(&moved).join("To share.geotiffy");
    let picture = run(&["picture", there.to_str().unwrap(), &at("map.png")]);
    assert_eq!(picture.0, Some(0), "{}", picture.2);
    let findings = Path::new(&moved).join("findings").join("site.gpkg");
    let found = run_json(&["findings", findings.to_str().unwrap(), "--json"]);
    assert_eq!(found["findings"][0]["title"], "A step");
    assert_eq!(found["findings"][0]["photos_gone"], json!([]));

    // A zip, which is never replaced unasked.
    let zip = at("site.zip");
    let packed = run(&["pack", &map, &zip]);
    assert_eq!(packed.0, Some(0), "{}", packed.2);
    assert!(packed.1.starts_with("Packed 5 files, "), "{}", packed.1);
    assert!(packed.1.trim_end().ends_with("site.zip"), "{}", packed.1);
    let bytes = fs::read(&zip).unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"));
    let has = |name: &str| {
        bytes
            .windows(name.len())
            .any(|part| part == name.as_bytes())
    };
    assert!(has("site/site.geotiffy") && has("site/findings/site-photos/door.jpg"));
    let again = run(&["pack", &map, &zip]);
    assert_eq!(again.0, Some(1));
    assert!(
        again.2.ends_with("site.zip: it exists already\n"),
        "{}",
        again.2
    );
    assert_eq!(run(&["pack", &map, &zip, "--overwrite"]).0, Some(0));

    // What cannot be.
    let wrong = run(&["pack", &map]);
    assert_eq!(wrong.0, Some(2), "{}", wrong.2);
    let wrong = run(&["pack", &map, &at("other"), "--per-page", "1"]);
    assert_eq!(wrong.0, Some(2), "{}", wrong.2);
    fs::remove_file(&hills).unwrap();
    let gone = run(&["pack", &map, &at("other")]);
    assert_eq!(gone.0, Some(1));
    assert!(
        gone.2.contains("the layer Hills: cannot read "),
        "{}",
        gone.2
    );
    assert!(!Path::new(&at("other")).exists());
}

#[test]
fn marks_draws_on_a_photo_beside_it_and_saves_a_picture_with_them() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let photo = at("door.jpg");
    let exif = [
        ("EXIF_GPSLatitude", "(0) (0) (0)"),
        ("EXIF_Model", "Model 5"),
    ];
    // A photo that is not there is said to be so, instead of having no marks.
    let (code, _, errors) = run(&["marks", &photo]);
    assert_eq!(code, Some(1));
    assert!(errors.contains("door.jpg is not there"), "{errors}");
    test_files::write_photo(Path::new(&photo), (640, 480), &exif, None);
    let before = fs::read(&photo).unwrap();
    assert_eq!(
        run(&["marks", &photo]),
        (Some(0), "No marks\n".to_owned(), String::new())
    );

    let drawn = run(&[
        "marks",
        &photo,
        "--arrow",
        "0.25,0.75,0.75,0.75",
        "--blur",
        "0, 0, 0.5, 2",
        "--text",
        "0.1,0.1,A step, 2 cm",
        "--colour",
        "yellow",
    ]);
    assert_eq!(drawn.0, Some(0), "{}", drawn.2);
    assert_eq!(
        drawn.1,
        "  1  arrow, yellow, from 0.250, 0.750 to 0.750, 0.750\n  2  blur, from 0.000, 0.000 to 0.500, 1.000\n  3  text, yellow, at 0.100, 0.100: A step, 2 cm\n3 marks\n"
    );
    assert!(Path::new(&at("door.jpg.marks")).is_file());
    assert_eq!(fs::read(&photo).unwrap(), before);

    // One more in another colour, one taken away by its number, and the picture of it all.
    let sent = at("sent.jpg");
    let changed = run(&[
        "marks",
        &photo,
        "--remove",
        "3",
        "--circle",
        "0.6,0.1,0.9,0.4",
        "--save",
        &sent,
        "--longest",
        "320",
        "--json",
    ]);
    assert_eq!(changed.0, Some(0), "{}", changed.2);
    let said: Value = serde_json::from_str(&changed.1).unwrap();
    assert_eq!(
        said["marks"],
        json!([
            {"kind": "arrow", "from": [0.25, 0.75], "to": [0.75, 0.75], "words": null, "colour": "yellow"},
            {"kind": "blur", "from": [0.0, 0.0], "to": [0.5, 1.0], "words": null, "colour": null},
            {"kind": "circle", "from": [0.6, 0.1], "to": [0.9, 0.4], "words": null, "colour": "red"},
        ])
    );
    assert_eq!(said["saved"], json!(sent));
    let about: Value = run_json(&["info", &sent, "--json"]);
    assert_eq!(
        (about["width"].as_u64(), about["height"].as_u64()),
        (Some(320), Some(240)),
        "{about}"
    );
    assert!(
        !fs::read(&sent)
            .unwrap()
            .windows(7)
            .any(|it| it == b"Model 5")
    );
    let again = run(&["marks", &photo, "--save", &sent]);
    assert_eq!(again.0, Some(1));
    assert!(again.2.contains("it exists already"), "{}", again.2);
    assert_eq!(
        run(&["marks", &photo, "--save", &sent, "--overwrite"]).0,
        Some(0)
    );

    // What cannot be: nothing is changed by any of it.
    for (arguments, reason) in [
        (vec!["--remove", "4"], "has no mark 4"),
        (vec!["--remove", "0"], "has no mark 0"),
        (vec!["--text", "0.5,0.5, "], "a text on a photo needs words"),
    ] {
        let refused = run(&[&["marks", &photo], &arguments[..]].concat());
        assert_eq!(refused.0, Some(1), "{arguments:?}");
        assert!(refused.2.contains(reason), "{}", refused.2);
    }
    for arguments in [
        vec!["--arrow", "0.1,0.2,0.3"],
        vec!["--blur", "0,0,1,nan"],
        vec!["--text", "0.5,words"],
        vec!["--colour", "green", "--arrow", "0,0,1,1"],
        vec!["--longest", "100"],
    ] {
        let refused = run(&[&["marks", &photo], &arguments[..]].concat());
        assert_eq!(refused.0, Some(2), "{arguments:?}: {}", refused.2);
    }
    assert!(run(&["marks", &photo]).1.ends_with("3 marks\n"));
    let cleared = run(&["marks", &photo, "--clear", "--arrow", "0,0,1,1"]);
    assert_eq!(
        cleared.1,
        "  1  arrow, red, from 0.000, 0.000 to 1.000, 1.000\n1 mark\n"
    );
    assert_eq!(run(&["marks", &photo, "--clear"]).1, "No marks\n");
    assert!(!Path::new(&at("door.jpg.marks")).exists());
}

#[test]
fn marks_are_for_photos_and_may_start_outside_the_picture_and_clear_takes_away_damaged_ones() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // A file that is no photo gets no marks, which nothing would ever draw.
    let note = at("note.txt");
    fs::write(&note, "words").unwrap();
    let refused = run(&["marks", &note, "--arrow", "0,0,1,1"]);
    assert_eq!(refused.0, Some(1));
    assert!(refused.2.contains("cannot open"), "{}", refused.2);
    assert!(!Path::new(&at("note.txt.marks")).exists());

    let photo = at("door.jpg");
    test_files::write_photo(Path::new(&photo), (640, 480), &[], None);
    // A place left of the picture starts with a hyphen, and is still a place: the mark is kept inside.
    let drawn = run(&["marks", &photo, "--arrow", "-0.5,0.5,0.5,0.5"]);
    assert_eq!(drawn.0, Some(0), "{}", drawn.2);
    assert_eq!(
        drawn.1,
        "  1  arrow, red, from 0.000, 0.500 to 0.500, 0.500\n1 mark\n"
    );
    let words = run(&["marks", &photo, "--text", "-1,0.5,-3 cm"]);
    assert_eq!(words.0, Some(0), "{}", words.2);
    assert!(
        words.1.contains("  2  text, red, at 0.000, 0.500: -3 cm\n"),
        "{}",
        words.1
    );
    // A picture has a side of a pixel at least.
    let none = run(&["marks", &photo, "--save", &at("sent.jpg"), "--longest", "0"]);
    assert_eq!(none.0, Some(2), "{}", none.2);
    assert!(none.2.contains("1 or more"), "{}", none.2);

    // Marks that cannot be read are said to be so, and --clear takes them away.
    fs::write(at("door.jpg.marks"), "not marks").unwrap();
    assert_eq!(run(&["marks", &photo]).0, Some(1));
    assert_eq!(
        run(&["marks", &photo, "--clear"]),
        (Some(0), "No marks\n".to_owned(), String::new())
    );
    assert!(!Path::new(&at("door.jpg.marks")).exists());
}

#[test]
fn a_report_that_exists_is_refused_before_findings_change_and_places_are_listed_to_a_millimetre() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    let site = at("site.gpkg");
    assert_eq!(
        run(&["findings", &site, "--new", "--crs", "32631"]).0,
        Some(0)
    );
    let add = |title: &str, place: &str, more: &[&str]| {
        run(&[
            &["findings", &site, "--add", "--title", title, "--at", place],
            more,
        ]
        .concat())
    };
    let first = add("A step", "500100.123456789,4982900.5", &[]);
    assert_eq!(first.0, Some(0), "{}", first.2);
    let listed = run(&["findings", &site]);
    assert!(
        listed.1.contains("At          500100.123, 4982900.5\n"),
        "{}",
        listed.1
    );

    // A script that adds a finding and asks for a report which is there already has added nothing: trying again adds one.
    for (option, name) in [("--report", "report.html"), ("--csv", "site.csv")] {
        let file = at(name);
        fs::write(&file, "kept").unwrap();
        let refused = add("A crack", "500400,4982700", &[option, &file]);
        assert_eq!(refused.0, Some(1), "{option}");
        assert!(refused.2.contains("it exists already"), "{}", refused.2);
        assert_eq!(fs::read_to_string(&file).unwrap(), "kept");
        let now = run_json(&["findings", &site, "--json"]);
        assert_eq!(now["findings"].as_array().unwrap().len(), 1, "{option}");
    }
    let written = add(
        "A crack",
        "500400,4982700",
        &["--report", &at("report.html"), "--overwrite"],
    );
    assert_eq!(written.0, Some(0), "{}", written.2);
    let now = run_json(&["findings", &site, "--json"]);
    assert_eq!(now["findings"].as_array().unwrap().len(), 2);
    assert!(
        fs::read_to_string(at("report.html"))
            .unwrap()
            .contains("A crack")
    );

    // In degrees a millimetre is the eighth decimal.
    let world = at("world.gpkg");
    assert_eq!(
        run(&["findings", &world, "--new", "--crs", "4326"]).0,
        Some(0)
    );
    let added = run(&[
        "findings",
        &world,
        "--add",
        "--title",
        "A step",
        "--at",
        "3.000000004444,0.25",
    ]);
    assert_eq!(added.0, Some(0), "{}", added.2);
    let listed = run(&["findings", &world]);
    assert!(listed.1.contains("At          3, 0.25\n"), "{}", listed.1);
}

#[test]
fn ponds_refuse_a_report_that_exists_before_they_write_the_result() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // Ground that falls 1 % to the west, on pixels of 10 cm, with a basin 30 cm deep and 4 m wide.
    let site = at("site.tif");
    test_files::write_surface(Path::new(&site), (300, 160), 0.1, |column, row| {
        match (40..80).contains(&column) && (60..100).contains(&row) {
            true => 0.04 - 0.3,
            false => column as f32 * 0.001,
        }
    });
    let (result, report) = (at("ponds.gpkg"), at("ponds.html"));
    fs::write(&report, "kept").unwrap();
    let refused = run(&["ponds", &site, &result, "--report", &report]);
    assert_eq!(refused.0, Some(1));
    assert!(
        refused.2.contains("ponds.html: it exists already"),
        "{}",
        refused.2
    );
    // Nothing is left of a run that failed, so that the same command works once the report is out of the way.
    assert!(!Path::new(&result).exists());
    assert_eq!(fs::read_to_string(&report).unwrap(), "kept");
    fs::remove_file(&report).unwrap();
    let written = run(&["ponds", &site, &result, "--report", &report]);
    assert_eq!(written.0, Some(0), "{}", written.2);
    assert!(Path::new(&result).is_file() && Path::new(&report).is_file());

    // Soft ground is told by colour: a picture of one band says so, instead of naming a temporary file.
    let grey = run(&[
        "ponds",
        &site,
        "--as-is",
        "--rain",
        "10",
        "--soaks",
        "50",
        "--picture",
        &site,
    ]);
    assert_eq!(grey.0, Some(1));
    assert!(
        grey.2.contains("the picture has fewer than three bands"),
        "{}",
        grey.2
    );
}

#[test]
fn pack_says_which_files_come_from_outside_the_folder_of_the_project() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
    let run = |arguments: &[&str]| {
        let output = geotiffy().args(arguments).output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    fs::create_dir_all(at("job")).unwrap();
    fs::create_dir_all(at("elsewhere")).unwrap();
    let corner = (500_000.0, 4_983_000.0);
    for name in ["job/hills.tif", "elsewhere/far.tif", "elsewhere/other.tif"] {
        test_files::write_hills(Path::new(&at(name)), 32631, corner, (10.0, -10.0));
    }
    let relief = json!({"geotiffy_style": 1, "show": {"relief": {"band": 1, "light": {"direction": 315, "height": 45, "exaggeration": 1}}}});
    let layer = |file: &str| json!({"file": file, "name": file, "shown": true, "opacity": 1.0, "style": relief});
    let write = |layers: &[&str]| {
        let project = json!({
            "geotiffy_project": 13,
            "crs": null,
            "view": null,
            "layers": layers.iter().map(|file| layer(file)).collect::<Vec<_>>(),
        });
        fs::write(at("job/map.geotiffy"), project.to_string()).unwrap();
    };
    let map = at("job/map.geotiffy");

    // A project of somebody else can name any file of the computer, so what is not beside it is said.
    write(&["hills.tif"]);
    assert_eq!(run(&["pack", &map, "--list"]).2, "");
    write(&["hills.tif", "../elsewhere/far.tif"]);
    let one = run(&["pack", &map, "--list"]);
    assert_eq!(one.0, Some(0), "{}", one.2);
    assert!(
        one.2
            .starts_with("note: 1 file comes from outside the folder of the project: "),
        "{}",
        one.2
    );
    assert!(one.2.trim_end().ends_with("far.tif"), "{}", one.2);
    write(&[
        "hills.tif",
        "../elsewhere/far.tif",
        "../elsewhere/other.tif",
    ]);
    let two = run_json(&["pack", &map, "--list", "--json"]);
    let notes = two["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "{two}");
    let note = notes[0].as_str().unwrap();
    assert!(
        note.starts_with("2 files come from outside the folder of the project, such as ")
            && note.ends_with("far.tif: --list shows them all"),
        "{note}"
    );
    // And when it is packed, too.
    let packed = run(&["pack", &map, &at("sent")]);
    assert_eq!(packed.0, Some(0), "{}", packed.2);
    assert!(
        packed.2.contains("2 files come from outside the folder"),
        "{}",
        packed.2
    );
}

#[test]
fn files_that_are_databases_are_named_from_the_current_folder_too() {
    let folder = tempfile::tempdir().unwrap();
    let run = |arguments: &[&str]| {
        let output = (geotiffy().args(arguments).current_dir(folder.path()))
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), stdout(&output), errors)
    };
    // Findings, which are read back from the file after every change.
    let made = run(&["findings", "site.gpkg", "--new", "--crs", "32631"]);
    assert_eq!(made.0, Some(0), "{}", made.2);
    let added = run(&[
        "findings",
        "site.gpkg",
        "--add",
        "--title",
        "A step",
        "--at",
        "500100,4982900",
    ]);
    assert_eq!(added.0, Some(0), "{}", added.2);
    let listed = run(&["findings", "site.gpkg"]);
    assert!(listed.1.contains("A step"), "{}{}", listed.1, listed.2);
    // And map tiles in one file.
    let grey = test_files::png(256, 256, |_, _| [90, 90, 90]);
    test_files::write_mbtiles(&folder.path().join("town.mbtiles"), &[], &[(3, 4, 4, grey)]);
    let about = run(&["info", "town.mbtiles"]);
    assert_eq!(about.0, Some(0), "{}", about.2);
}
