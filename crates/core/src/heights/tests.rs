use std::collections::HashSet;
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use gdal::DriverManager;
use gdal::raster::{Buffer, RasterCreationOptions};
use gdal::spatial_ref::SpatialRef;
use test_files::tile_server::{Reply, Request, TileServer};

use super::*;

/// How far the sea lies above the ellipsoid by EGM96 and by EGM2008: PROJ 9.5.1 with the published files, through pyproj 3.7.2.
const REFERENCE: [(f64, f64, f64, f64); 7] = [
    (2.0, 48.0, 45.6148, 45.5381),
    (-179.99, 10.01, 12.6676, 12.8237),
    (179.995, -33.333, 41.4341, 41.4108),
    (80.123, 4.567, -105.8722, -105.7771),
    (150.02, -6.51, 69.9996, 69.2539),
    (0.0, 90.0, 13.6062, 14.8985),
    (12.3456, -89.99, -29.5362, -30.1395),
];

/// Heights are rounded to 5 mm in the program, and the reference to 0.1 mm.
const ROUNDING: f64 = 0.0026;

fn model(name: &str) -> &'static HeightModel {
    HeightModel::all()
        .iter()
        .find(|it| it.name == name)
        .unwrap()
}

/// A model of the plane `100 + longitude + 2 * latitude`, from 10 to 14 east and 50 to 52 north, with one number missing.
fn plane(path: &Path) {
    let options = RasterCreationOptions::from_iter(["COMPRESS=DEFLATE"]);
    let mut dataset = DriverManager::get_driver_by_name("GTiff")
        .unwrap()
        .create_with_band_type_with_options::<f32, _>(path, 9, 5, 1, &options)
        .unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(4326).unwrap())
        .unwrap();
    dataset
        .set_geo_transform(&[9.75, 0.5, 0.0, 52.25, 0.0, -0.5])
        .unwrap();
    let mut values: Vec<f32> = (0..5)
        .flat_map(|row| (0..9).map(move |column| (column as f32, row as f32)))
        .map(|(column, row)| 100.0 + (10.0 + column * 0.5) + 2.0 * (52.0 - row * 0.5))
        .collect();
    // At 14 east and 50 north.
    values[44] = -999.0;
    let mut band = dataset.rasterband(1).unwrap();
    band.set_no_data_value(Some(-999.0)).unwrap();
    band.write((0, 0), (9, 5), &mut Buffer::new((9, 5), values))
        .unwrap();
    dataset.close().unwrap();
}

#[test]
fn the_models_inside_give_what_proj_gives_with_the_published_files() {
    let mut egm96 = Grid::packed(EGM96).unwrap();
    let mut egm2008 = Grid::packed(EGM2008).unwrap();
    for (longitude, latitude, old, new) in REFERENCE {
        for (grid, expected) in [(&mut egm96, old), (&mut egm2008, new)] {
            let height = grid.height(longitude, latitude).unwrap();
            assert!(
                (height - expected).abs() < ROUNDING,
                "{longitude} {latitude}: {height}, not {expected}"
            );
        }
    }
}

#[test]
fn a_model_in_a_file_is_read_between_its_numbers_and_has_nothing_outside_them() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("plane.tif");
    crate::engine::start();
    plane(&path);
    let mut grid = Grid::file(&path).unwrap();
    for (longitude, latitude) in [(10.0, 52.0), (11.2, 50.9), (12.75, 51.5), (13.4, 50.1)] {
        let height = grid.height(longitude, latitude).unwrap();
        let expected = 100.0 + longitude + 2.0 * latitude;
        assert!((height - expected).abs() < 1e-4, "{height}, not {expected}");
    }
    for (longitude, latitude) in [(9.9, 51.0), (14.1, 51.0), (12.0, 52.1), (12.0, 49.9)] {
        assert!(grid.height(longitude, latitude).unwrap().is_nan());
    }
    // Beside the missing number, and right on its neighbour.
    assert!(grid.height(13.9, 50.1).unwrap().is_nan());
    assert!((grid.height(13.5, 50.0).unwrap() - 213.5).abs() < 1e-4);
}

#[test]
fn a_packed_grid_comes_back_to_half_a_step_and_a_damaged_one_does_not_come_back() {
    let (columns, rows) = (SIDES.0, SIDES.1);
    let values: Vec<f32> = (0..columns * rows)
        .map(|index| {
            let (x, y) = ((index % columns) as f32, (index / columns) as f32);
            80.0 * (x / 40.0).sin() * (y / 25.0).cos() - 20.0
        })
        .collect();
    let checksum = "0".repeat(64);
    let bytes = packed::pack(&values, columns, rows, 5000, &checksum).unwrap();
    let grid = packed::Packed::new(bytes.clone().leak()).unwrap();
    assert_eq!((grid.columns, grid.rows), (columns, rows));
    for (index, &value) in values.iter().enumerate() {
        let (piece, at) = grid.place(index % columns, index / columns);
        // Only the pieces' edges, where a mistake would show, since each call unpacks one.
        if at < 2 {
            let height = grid.piece(piece).unwrap()[at];
            assert!((height - value).abs() <= 0.002_51, "{height}, not {value}");
        }
    }
    let last = grid.piece(5).unwrap();
    assert!((last[last.len() - 1] - values[values.len() - 1]).abs() <= 0.002_51);

    assert!(packed::Packed::new(bytes[..bytes.len() - 1].to_vec().leak()).is_none());
    let mut other = bytes;
    other[0] = b'H';
    assert!(packed::Packed::new(other.leak()).is_none());
}

/// Two pieces and a bit across, and one and a bit down.
const SIDES: (usize, usize) = (500, 300);

#[test]
fn every_model_of_the_list_leads_from_a_system_to_heights_that_the_register_has() {
    let mut seen = HashSet::new();
    for model in HeightModel::all() {
        assert!(seen.insert((&model.file, model.to)), "{} twice", model.file);
        let from = Crs::from_epsg(model.from).unwrap();
        assert_eq!(from.heights().as_deref(), Some("above the ellipsoid"));
        let to = Crs::from_epsg(model.to).unwrap();
        assert!(to.vertical_datum().is_some(), "{}", model.file);
        let [west, south, east, north] = model.bounds;
        assert!(south < north && west != east, "{}", model.file);
        let middle = west + (east - west).rem_euclid(360.0) / 2.0;
        assert!(model.is_inside() || model.covers(middle, (south + north) / 2.0));
        if let Some(download) = &model.download {
            assert!(download.bytes > 1000, "{}", model.file);
            assert_eq!(download.sha256.len(), 64, "{}", model.file);
            assert!(model.file.ends_with(".tif") && !model.file.contains(['/', '\\']));
        }
    }
}

#[test]
fn the_models_for_a_place_start_with_those_of_its_country() {
    let at = |longitude, latitude| -> Vec<&str> {
        HeightModel::at(longitude, latitude)
            .map(|it| it.name.as_str())
            .collect()
    };
    assert_eq!(at(-98.0, 35.0), ["GEOID18", "GEOID12B", "EGM2008", "EGM96"]);
    // Alaska goes across the date line.
    assert_eq!(at(175.0, 52.5), ["GEOID12B", "EGM2008", "EGM96"]);
    assert_eq!(at(-150.0, 61.0)[0], "GEOID12B");
    assert_eq!(at(2.3, 48.8), ["RAF20", "EGM2008", "EGM96"]);
    assert_eq!(at(-30.0, 0.0), ["EGM2008", "EGM96"]);
}

#[test]
fn what_a_file_names_is_matched_to_a_model_for_its_place() {
    let named = |code, place| {
        let crs = Crs::from_epsg(code).unwrap();
        HeightsFrom::named(&crs, place).map(|it| it.map(|it| it.to_string()))
    };
    let kansas = (-98.0, 39.0);
    // NAD83(2011) with NAVD88 in metres, and a grid of a state with NAVD88 in US survey feet.
    assert_eq!(
        named(6349, kansas),
        Some(Ok("NAVD88 height (GEOID18)".into()))
    );
    assert_eq!(
        named(8801, kansas).unwrap().unwrap(),
        "NAVD88 height (GEOID18)"
    );
    // RGF93 with NGF-IGN69, WGS 84 with EGM2008.
    assert_eq!(
        named(5698, (2.3, 48.8)).unwrap().unwrap(),
        "NGF-IGN69 height (RAF20)"
    );
    assert_eq!(
        named(9518, kansas).unwrap().unwrap(),
        "EGM2008 height (EGM2008)"
    );
    assert_eq!(named(4979, kansas).unwrap().unwrap(), "above the ellipsoid");
    assert_eq!(named(32631, kansas), None);
    // NAVD88 in France.
    let error = named(6349, (2.3, 48.8)).unwrap().unwrap_err();
    assert!(error.to_string().contains("no model is known"), "{error}");
}

#[test]
fn a_file_that_is_not_the_published_one_is_not_taken_for_the_model() {
    let folder = tempfile::tempdir().unwrap();
    let models = ModelFolder::new(folder.path().to_owned());
    let raf20 = model("RAF20");
    assert!(models.has(model("EGM2008")) && !models.has(raf20));
    std::fs::write(
        folder.path().join(&raf20.file),
        vec![0; raf20.bytes() as usize],
    )
    .unwrap();
    assert!(!models.has(raf20));
    let Err(error) = raf20.grid(&models) else {
        panic!("it was read");
    };
    let error = error.to_string();
    assert!(
        error.contains("RAF20") && error.contains("download it first"),
        "{error}"
    );
}

#[test]
fn the_change_of_each_pixel_is_that_of_its_own_place() {
    // 1 km wide, across several numbers of the grid, in a projection, and far from its middle.
    let crs = Crs::from_epsg(32631).unwrap();
    let transform = [300_000.0, 1000.0, 0.0, 5_800_000.0, 0.0, -1000.0];
    let part = Window {
        x: 7,
        y: 5,
        width: 75,
        height: 41,
    };
    let models = ModelFolder::default();
    let to = HeightsFrom::Model(model("EGM2008"));
    let mut change = HeightChange::new(&crs, HeightsFrom::Ellipsoid, to, &models).unwrap();
    let all = change.of_pixels(transform, part).unwrap();
    let places: Vec<(f64, f64)> = (0..part.width * part.height)
        .map(|index| {
            let column = (part.x + index % part.width) as f64 + 0.5;
            let row = (part.y + index / part.width) as f64 + 0.5;
            (300_000.0 + column * 1000.0, 5_800_000.0 - row * 1000.0)
        })
        .collect();
    let exact = change.at(&places).unwrap();
    for (index, (one, other)) in all.iter().zip(&exact).enumerate() {
        assert!((one - other).abs() < 0.002, "{index}: {one}, not {other}");
    }
    for (width, height) in [(1, 1), (1, 33), (33, 1), (32, 65)] {
        let small = Window {
            width,
            height,
            ..part
        };
        let some = change.of_pixels(transform, small).unwrap();
        assert_eq!(some.len(), width * height);
        assert!((some[0] - all[0]).abs() < 0.002);
        let last = (height.min(41) - 1) * part.width + width - 1;
        let at = (height.min(41) - 1) * width + width - 1;
        assert!((some[at] - all[last]).abs() < 0.002);
    }
}

#[test]
fn a_raster_across_the_date_line_changes_by_what_lies_there() {
    let crs = Crs::from_epsg(4326).unwrap();
    // From 179 degrees east to 179 west.
    let transform = [179.0, 0.05, 0.0, 10.5, 0.0, -0.05];
    let part = Window {
        x: 0,
        y: 0,
        width: 40,
        height: 20,
    };
    let to = HeightsFrom::Model(model("EGM96"));
    let mut change =
        HeightChange::new(&crs, HeightsFrom::Ellipsoid, to, &ModelFolder::default()).unwrap();
    let all = change.of_pixels(transform, part).unwrap();
    let mut grid = Grid::packed(EGM96).unwrap();
    for (index, change) in all.iter().enumerate() {
        let longitude = 179.0 + ((index % 40) as f64 + 0.5) * 0.05;
        let latitude = 10.5 - ((index / 40) as f64 + 0.5) * 0.05;
        let sea = grid.height(longitude, latitude).unwrap();
        assert!(
            (change + sea).abs() < 1e-3,
            "{index}: {change}, not {}",
            -sea
        );
    }
}

#[test]
fn two_systems_of_satellites_have_ellipsoids_apart_and_an_older_one_counts_from_the_model_s() {
    // PROJ 9.5.1: the ellipsoid of GDA94 lies 0.0956 m below that of GDA2020 here, and that of ITRF2014 0.9635 m above that of
    // NAD83(2011).
    let apart = |from, to, place| {
        let way = ToEllipsoid::new(&Crs::from_epsg(from).unwrap(), to).unwrap();
        way.convert(&[place])[0].2
    };
    assert!((apart(4283, 7843, (150.0, -33.0)) + 0.0956).abs() < 0.0002);
    assert!((apart(9000, 6319, (-100.0, 40.0)) - 0.9635).abs() < 0.0002);
    // OSGB36, whose ellipsoid lies some 50 m away.
    assert_eq!(apart(27700, 4937, (400_000.0, 300_000.0)), 0.0);
}

/// A model that a test server can have: any bytes, with their checksum.
fn small_model(bytes: &[u8]) -> &'static HeightModel {
    let digest = Sha256::digest(bytes);
    Box::leak(Box::new(HeightModel {
        file: "small.tif".into(),
        name: "SMALL".into(),
        from: 4979,
        to: 3855,
        accuracy: None,
        bounds: [0.0, 0.0, 1.0, 1.0],
        area: "Nowhere".into(),
        owner: "Nobody".into(),
        licence: "none".into(),
        download: Some(Download {
            bytes: bytes.len() as u64,
            sha256: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
        }),
    }))
}

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).map_or(0, Iterator::count)
}

#[test]
fn a_model_is_downloaded_once_and_only_the_published_one_is_kept() {
    let bytes: Vec<u8> = (0..300_000_u32).map(|it| (it * 7 % 251) as u8).collect();
    let model = small_model(&bytes);
    let web = Web::with_timeout(None, Duration::from_secs(5));
    let server = TileServer::start(move |_| Reply::new(200, bytes.clone()));
    let place = tempfile::tempdir().unwrap();
    // It is made when it is needed.
    let folder = place.path().join("height-models");
    let models = ModelFolder::new(folder.clone()).from_server(server.address.clone());
    assert!(!models.has(model));
    models.download(model, &web, &mut go_on).unwrap();
    assert!(models.has(model));
    models.download(model, &web, &mut go_on).unwrap();
    assert_eq!(server.requests().len(), 1);
    assert_eq!(server.requests()[0].path, "/small.tif");
    assert_eq!(files_in(&folder), 1);

    // As long, but one byte is another.
    let mut wrong = std::fs::read(folder.join("small.tif")).unwrap();
    wrong[200_000] ^= 1;
    let longer = [wrong.clone(), vec![0; 10]].concat();
    for (body, folder) in [
        (wrong.clone(), "a"),
        (longer, "b"),
        (wrong[..9000].to_vec(), "c"),
    ] {
        let server = TileServer::start(move |_| Reply::new(200, body.clone()));
        let folder = place.path().join(folder);
        let models = ModelFolder::new(folder.clone()).from_server(server.address.clone());
        let error = models
            .download(model, &web, &mut go_on)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("SMALL") && error.contains("not the file that was published"),
            "{error}"
        );
        assert!(!models.has(model));
        assert_eq!(files_in(&folder), 0);
    }
}

#[test]
fn a_download_that_fails_stops_or_is_stopped_says_so_and_leaves_nothing() {
    let model = small_model(b"some bytes");
    let place = tempfile::tempdir().unwrap();
    let with = |answer: fn(&Request) -> Reply, seconds, on_progress: OnProgress| {
        let server = TileServer::start(answer);
        let models = ModelFolder::new(place.path().into()).from_server(server.address.clone());
        let web = Web::with_timeout(None, Duration::from_secs(seconds));
        let error = models.download(model, &web, on_progress).unwrap_err();
        assert_eq!(files_in(place.path()), 0);
        error
    };
    let error = with(|_| Reply::new(404, Vec::new()), 5, &mut go_on).to_string();
    assert!(error.contains("answered with 404"), "{error}");
    let slow = |_: &Request| Reply::new(200, b"some bytes".to_vec()).after(Duration::from_secs(20));
    let started = Instant::now();
    let error = with(slow, 1, &mut go_on).to_string();
    assert!(error.contains("stopped answering"), "{error}");
    let error = with(slow, 30, &mut |_| ControlFlow::Break(()));
    assert!(error.is_cancelled(), "{error}");
    assert!(started.elapsed() < Duration::from_secs(10));

    let nowhere = ModelFolder::default();
    let web = Web::with_timeout(None, Duration::from_secs(1));
    let error = nowhere
        .download(model, &web, &mut go_on)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no folder"), "{error}");
}
