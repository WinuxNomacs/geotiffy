//! Heights of a surface counted from something else: the ellipsoid, or the sea by a model.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::spatial_ref::SpatialRef;
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};
use geotiffy_core::{
    AccuracyReport, Block, ChangeReport, ConvertHeights, ConvertOptions, ConvertedHeights, Crs,
    Entry, Features, HeightMismatch, HeightModel, HeightsFrom, HeightsIn, Like, LineFile, LineUp,
    ModelFolder, PlacedRaster, Raster, Report, Result, SurveyedPoints, Window,
};
use tempfile::TempDir;
use test_files::NODATA;

fn model(name: &str) -> HeightsFrom {
    let found = HeightModel::all().iter().find(|it| it.name == name);
    HeightsFrom::Model(found.unwrap())
}

/// 300 by 300 pixels of 100 m, whose first is 100 m high, with a hole.
fn surface(folder: &TempDir) -> PathBuf {
    let path = folder.path().join("surface.tif");
    test_files::write_surface(&path, (300, 300), 100.0, |x, y| match (x, y) {
        (5, 0) => f32::NAN,
        _ => 100.0 + (x + y) as f32 * 0.25,
    });
    path
}

fn convert(
    from: &Path,
    (old, new): (HeightsFrom, HeightsFrom),
    to: &Path,
) -> Result<ConvertedHeights> {
    let how = ConvertHeights {
        band: 1,
        from: old,
        to: new,
        options: ConvertOptions {
            record: true,
            ..ConvertOptions::default()
        },
    };
    Raster::open(from)?.convert_heights(&how, &ModelFolder::default(), to, &mut |_| {
        ControlFlow::Continue(())
    })
}

fn pixels(path: &Path) -> Vec<f64> {
    let raster = Raster::open(path).unwrap();
    let (width, height) = (raster.info().width, raster.info().height);
    let all = Window {
        x: 0,
        y: 0,
        width,
        height,
    };
    raster.read(1, all, width, height).unwrap()
}

fn heights(path: &Path) -> Option<String> {
    let raster = Raster::open(path).unwrap();
    raster.info().crs.as_ref().and_then(Crs::heights)
}

#[test]
fn heights_above_the_ellipsoid_become_heights_above_the_sea_and_come_back() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, sea, back) = (
        surface(&folder),
        folder.path().join("sea.tif"),
        folder.path().join("back.tif"),
    );
    let made = convert(&surface, (HeightsFrom::Ellipsoid, model("EGM2008")), &sea).unwrap();
    let (before, after) = (pixels(&surface), pixels(&sea));
    // The first and the last pixel: PROJ 9.5.1 with the published model, through pyproj 3.7.2, gives 47.1100 and 45.1227.
    assert!((after[0] - (100.0 - 47.11)).abs() < 0.003, "{}", after[0]);
    let last = before[89_999] - 45.1227;
    assert!((after[89_999] - last).abs() < 0.003, "{}", after[89_999]);
    assert_eq!(before[5], NODATA);
    assert!(after[5].is_nan());
    let (least, mean, most) = made.added;
    assert!(
        -48.0 < least && least < mean && mean < most && most < -44.0,
        "{made:?}"
    );
    assert_eq!((made.outside, made.unit), (0, None));
    assert!(made.notes.is_empty(), "{:?}", made.notes);
    // Every pixel stays where it is, and the file says what its heights are.
    let (raster, old) = (Raster::open(&sea).unwrap(), Raster::open(&surface).unwrap());
    assert_eq!(raster.position(), old.position());
    assert_eq!(heights(&surface), None);
    assert_eq!(heights(&sea).as_deref(), Some("EGM2008 height"));
    let crs = raster.info().crs.clone().unwrap();
    assert_eq!(crs.name, "WGS 84 / UTM zone 31N + EGM2008 height");
    let place = raster.middle_in_degrees().unwrap();
    assert_eq!(
        HeightsFrom::named(&crs, place).unwrap().unwrap(),
        model("EGM2008")
    );
    let made_by = raster.made_by().unwrap().text();
    assert!(made_by.contains("EGM2008 height (EGM2008)"), "{made_by}");

    convert(&sea, (model("EGM2008"), HeightsFrom::Ellipsoid), &back).unwrap();
    assert_eq!(heights(&back).as_deref(), Some("above the ellipsoid"));
    // Its system has the name of the one without heights, so the text says it.
    let system = |path| Raster::open(path).unwrap().info().crs.clone().unwrap();
    assert_eq!(system(&back).name, system(&surface).name);
    let texts = [&surface, &sea, &back].map(|path| system(path).text(false));
    assert_eq!(
        texts,
        [
            "WGS 84 / UTM zone 31N",
            "WGS 84 / UTM zone 31N + EGM2008 height",
            "WGS 84 / UTM zone 31N, heights above the ellipsoid"
        ]
    );
    let world = Crs::from_epsg(4979).unwrap().text(true);
    assert_eq!(world, "WGS 84 (EPSG:4979), heights above the ellipsoid");
    for (index, (one, other)) in before.iter().zip(pixels(&back)).enumerate() {
        assert!(
            index == 5 || (one - other).abs() < 1e-4,
            "{index}: {one}, {other}"
        );
    }
}

#[test]
fn heights_go_from_one_model_to_another() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, new) = (surface(&folder), folder.path().join("new.tif"));
    convert(&surface, (model("EGM96"), model("EGM2008")), &new).unwrap();
    // As above: 46.7477 by EGM96 and 47.1100 by EGM2008.
    let first = pixels(&new)[0];
    assert!((first - (100.0 + 46.7477 - 47.11)).abs() < 0.006, "{first}");
}

#[test]
fn heights_in_feet_stay_in_feet_and_the_system_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, sea) = (surface(&folder), folder.path().join("sea.tif"));
    let way = (HeightsFrom::Ellipsoid, model("EGM2008"));
    test_files::measure_in(&surface, "US survey foot");
    convert(&surface, way, &sea).unwrap();
    let raster = Raster::open(&sea).unwrap();
    let axis = raster
        .info()
        .crs
        .as_ref()
        .unwrap()
        .definition()
        .unwrap()
        .to_owned();
    assert!(axis.contains("US survey foot"), "{axis}");
    drop(raster);
    let sea = folder.path().join("sea in feet.tif");
    test_files::measure_in_feet(&surface);
    let made = convert(&surface, way, &sea).unwrap();
    assert_eq!(made.unit.as_deref(), Some("ft"));
    let first = pixels(&sea)[0];
    assert!((first - (100.0 - 47.11 / 0.3048)).abs() < 0.01, "{first}");
    assert_eq!(heights(&sea).as_deref(), Some("EGM2008 height"));
    let raster = Raster::open(&sea).unwrap();
    assert_eq!(raster.info().bands[0].height_unit(), Some("ft"));
    let axis = raster
        .info()
        .crs
        .as_ref()
        .unwrap()
        .definition()
        .unwrap()
        .to_owned();
    assert!(axis.contains("0.3048"), "{axis}");
}

#[test]
fn a_system_from_before_satellites_does_not_name_heights_above_an_ellipsoid() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, result) = (surface(&folder), folder.path().join("result.tif"));
    let placed = folder.path().join("placed.tif");
    // ED50, whose ellipsoid is another one.
    std::fs::copy(&surface, &placed).unwrap();
    assign(&placed, 23031);
    let made = convert(&placed, (model("EGM2008"), HeightsFrom::Ellipsoid), &result).unwrap();
    assert_eq!(heights(&result), None);
    let notes = made.notes.join("\n");
    assert!(
        notes.contains("EGM2008 counts from the ellipsoid of WGS 84"),
        "{notes}"
    );
    assert!(
        notes.contains("cannot name heights above the ellipsoid"),
        "{notes}"
    );
    // Not the 100 m or so that the two ellipsoids lie apart.
    let first = pixels(&result)[0];
    assert!((first - 147.11).abs() < 0.01, "{first}");
}

fn assign(path: &Path, epsg: u32) {
    let options = DatasetOptions {
        open_flags: GdalOpenFlags::GDAL_OF_UPDATE,
        ..Default::default()
    };
    let mut dataset = Dataset::open_ex(path, options).unwrap();
    dataset
        .set_spatial_ref(&SpatialRef::from_epsg(epsg).unwrap())
        .unwrap();
    dataset.close().unwrap();
}

#[test]
fn what_cannot_be_converted_says_why_and_leaves_no_file() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, result) = (surface(&folder), folder.path().join("result.tif"));
    let fails = |from: &Path, way, expected: &str| {
        let error = convert(from, way, &result).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
        assert!(!result.exists());
    };
    let sea = model("EGM2008");
    fails(&surface, (sea, sea), "are EGM2008 height (EGM2008) already");
    fails(
        &surface,
        (HeightsFrom::Ellipsoid, model("RAF20")),
        "RAF20 for France - mainland onshore is not on this computer yet",
    );
    let nowhere = folder.path().join("nowhere.tif");
    test_files::write_empty(&nowhere, (4, 4));
    fails(&nowhere, (HeightsFrom::Ellipsoid, sea), "coordinate system");
    test_files::measure_in(&surface, "bananas");
    fails(&surface, (HeightsFrom::Ellipsoid, sea), "bananas");
}

/// Three points in longitudes and latitudes, the last without a height, with heights in their corners and in a column.
fn points(folder: &TempDir) -> PathBuf {
    let path = folder.path().join("points.geojson");
    let point = |place: &str, name: &str, height: &str| {
        format!(
            r#"{{"type": "Feature", "geometry": {{"type": "Point", "coordinates": [{place}]}},
                "properties": {{"name": "{name}", "h": {height}}}}}"#
        )
    };
    let all = [
        point("3.0, 48.0, 150", "a", "150"),
        point("3.0, 48.0, 90.5", "b", "91"),
        point("3.0, 48.0", "c", "null"),
    ];
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        all.join(",")
    );
    std::fs::write(&path, text).unwrap();
    path
}

fn read(path: &Path) -> Features {
    Features::open(path, &mut |_| ControlFlow::Continue(())).unwrap()
}

/// By EGM2008 at 3 degrees east and 48 north: PROJ 9.5.1 with the published model, through pyproj 3.7.2.
const SEA: f64 = 45.9428;

#[test]
fn points_have_their_heights_counted_from_the_sea_in_their_corners() {
    let folder = tempfile::tempdir().unwrap();
    let before = read(&points(&folder));
    let way = (HeightsFrom::Ellipsoid, model("EGM2008"));
    let models = ModelFolder::default();
    let (after, made) = (before.convert_heights(HeightsIn::Shapes, way, None, &models)).unwrap();
    let low = after.heights(0).unwrap().0;
    assert!((low - (150.0 - SEA)).abs() < 0.003, "{low}");
    assert!((after.heights(1).unwrap().0 - (90.5 - SEA)).abs() < 0.003);
    assert_eq!(after.heights(2), None);
    assert!((made.added.1 + SEA).abs() < 0.003, "{made:?}");
    // The column stays, and so do the points before.
    assert_eq!(after.entry(0, 1), Some(Entry::Whole(150)));
    assert_eq!(before.heights(0).unwrap().0, 150.0);
    let highest = after.info().heights.unwrap().1;
    assert!((highest - (150.0 - SEA)).abs() < 0.003, "{highest}");
    let crs = after.info().crs.clone().unwrap();
    assert_eq!(crs.heights().as_deref(), Some("EGM2008 height"));

    // Written and read again, with the system of the heights.
    let file = folder.path().join("points.gpkg");
    after
        .save(&file, None, None, false, &mut |_| ControlFlow::Continue(()))
        .unwrap();
    let again = read(&file);
    assert!((again.heights(0).unwrap().0 - low).abs() < 1e-9);
    assert_eq!(
        again.info().crs.as_ref().and_then(Crs::heights).as_deref(),
        Some("EGM2008 height")
    );
    let place =
        |features: &Features| features.shapes(0).next().unwrap().rings().next().unwrap().0[0];
    assert_eq!(place(&again), (3.0, 48.0));
}

#[test]
fn points_have_their_heights_counted_from_the_sea_in_a_column() {
    let folder = tempfile::tempdir().unwrap();
    let before = read(&points(&folder));
    let way = (HeightsFrom::Ellipsoid, model("EGM2008"));
    let models = ModelFolder::default();
    // In feet.
    let column = HeightsIn::Column(1);
    let (after, _) = before
        .convert_heights(column, way, Some("ft"), &models)
        .unwrap();
    let Some(Entry::Number(height)) = after.entry(1, 1) else {
        panic!("{:?}", after.entry(1, 1));
    };
    assert!((height - (91.0 - SEA / 0.3048)).abs() < 0.01, "{height}");
    assert_eq!(after.entry(2, 1), None);
    // The corners stay, and the system says nothing of a column.
    assert_eq!(after.heights(1).unwrap().0, 90.5);
    assert_eq!(after.info().crs, before.info().crs);

    let fails = |held, expected: &str| {
        let error = before
            .convert_heights(held, way, None, &models)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
    };
    fails(HeightsIn::Column(0), "the column name holds text");
    fails(HeightsIn::Column(9), "no such column");
}

#[test]
fn surveyed_points_above_the_sea_check_a_surface_above_the_ellipsoid_once_recounted() {
    let folder = tempfile::tempdir().unwrap();
    let path = surface(&folder);
    let raster = Raster::open(&path).unwrap();
    let crs = raster.info().crs.clone().unwrap();
    // As above: the surface is 100 m high in the first pixel, where the sea lies 47.1100 m above the ellipsoid.
    let place = (500_050.0, 3_999_950.0, Some(100.0 - 47.11));
    let points = SurveyedPoints::of_places(&[place], Some(&crs), Some(&crs)).unwrap();
    let placed = PlacedRaster::new(raster, Some(&crs)).unwrap();
    let mean = |points: &SurveyedPoints| {
        let check = placed
            .check(1, points, &mut |_| ControlFlow::Continue(()))
            .unwrap();
        check.summary.unwrap().mean
    };
    assert!((mean(&points) - 47.11).abs() < 0.003);
    let way = (model("EGM2008"), HeightsFrom::Ellipsoid);
    let recounted = points.recounted(way, 1.0, &ModelFolder::default()).unwrap();
    assert!(mean(&recounted).abs() < 0.003, "{}", mean(&recounted));
}

#[test]
fn heights_are_named_by_a_model_by_a_code_or_as_the_ellipsoid_for_their_place() {
    let oklahoma = (-98.0, 35.0);
    let asked = |name: &str, place| HeightsFrom::asked(name, place).map(|it| it.to_string());
    for (name, expected) in [
        ("Ellipsoid", "above the ellipsoid"),
        (" egm2008 ", "EGM2008 height (EGM2008)"),
        ("GEOID12B", "NAVD88 height (GEOID12B)"),
        ("5703", "NAVD88 height (GEOID18)"),
        // In US survey feet: the unit is that of the file, and what they count from is the same.
        ("epsg:6360", "NAVD88 height (GEOID18)"),
    ] {
        assert_eq!(asked(name, oklahoma).unwrap(), expected);
    }
    for (name, expected) in [
        (
            "sea",
            "\"sea\" is no model of heights: for this place there are GEOID18, GEOID12B, EGM2008, EGM96 and ellipsoid",
        ),
        (
            "RAF20",
            "RAF20 is for France - mainland onshore, and these heights lie elsewhere",
        ),
        (
            "5720",
            "no model is known that leads to NGF-IGN69 height here",
        ),
        ("32631", "WGS 84 / UTM zone 31N, is no system of heights"),
    ] {
        let error = asked(name, oklahoma).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }

    // From what the file names, unless someone says otherwise.
    let flat = Crs::from_epsg(4326).unwrap();
    let named = Crs::from_epsg(9518).unwrap();
    let way = |crs, from| HeightsFrom::way(Some(crs), Some(oklahoma), from, "GEOID18");
    assert_eq!(way(&named, None).unwrap().0, model("EGM2008"));
    let said = way(&named, Some("ellipsoid")).unwrap().0;
    assert_eq!(said, HeightsFrom::Ellipsoid);
    let error = way(&flat, None).unwrap_err().to_string();
    assert!(
        error.contains("does not say what its heights count from"),
        "{error}"
    );
}

#[test]
fn heights_taken_for_others_than_the_file_names_come_with_a_note() {
    let folder = tempfile::tempdir().unwrap();
    let before = read(&points(&folder));
    let models = ModelFolder::default();
    let sea = (HeightsFrom::Ellipsoid, model("EGM2008"));
    let (above_sea, made) =
        (before.convert_heights(HeightsIn::Shapes, sea, None, &models)).unwrap();
    assert_eq!((made.unit.as_deref(), made.notes.len()), (Some("m"), 0));
    let wrong = (HeightsFrom::Ellipsoid, model("EGM96"));
    let (_, made) = (above_sea.convert_heights(HeightsIn::Shapes, wrong, None, &models)).unwrap();
    assert_eq!(
        made.notes,
        [
            "the file says that its heights are EGM2008 height, and they were taken for above the ellipsoid"
        ]
    );
}

#[test]
fn files_of_points_keep_what_their_heights_count_from_or_say_that_they_cannot() {
    let folder = tempfile::tempdir().unwrap();
    let before = read(&points(&folder));
    let way = (HeightsFrom::Ellipsoid, model("EGM2008"));
    let models = ModelFolder::default();
    let (after, _) = (before.convert_heights(HeightsIn::Shapes, way, None, &models)).unwrap();
    for name in ["points.gpkg", "points.shp", "after.geojson"] {
        let file = folder.path().join(name);
        let not_kept = after
            .not_kept(LineFile::named(&file).unwrap(), None)
            .unwrap();
        after
            .save(&file, None, None, false, &mut |_| ControlFlow::Continue(()))
            .unwrap();
        let again = read(&file);
        let height = again.heights(0).unwrap().0;
        assert!(
            (height - after.heights(0).unwrap().0).abs() < 1e-6,
            "{name}: {height}"
        );
        let heights = again.info().crs.as_ref().and_then(Crs::heights);
        let said = not_kept
            .iter()
            .any(|it| it.contains("what heights count from"));
        assert_eq!(
            heights.as_deref() == Some("EGM2008 height"),
            !said,
            "{name}: {heights:?}, {not_kept:?}"
        );
    }
}

#[test]
fn files_whose_heights_count_from_different_things_do_not_match_and_the_way_between_them_is_known()
{
    let crs = |code| Crs::from_epsg(code).unwrap();
    // WGS 84 with heights above its ellipsoid, and with those of EGM2008 and of EGM96.
    let (ellipsoid, sea, old) = (crs(4979), crs(9518), crs(9707));
    let place = Some((3.0, 48.0));
    let found = HeightMismatch::between(&ellipsoid, &sea, place).unwrap();
    let models = ModelFolder::default();
    assert_eq!(found.way, Ok((HeightsFrom::Ellipsoid, model("EGM2008"))));
    assert!(found.missing(&models).is_empty());
    let text = found.text("june", "may");
    let expected = "those of june are named above the ellipsoid, and those of may EGM2008 height.";
    assert!(text.contains(expected), "{text}");
    let found = HeightMismatch::between(&sea, &old, place).unwrap();
    assert_eq!(found.way, Ok((model("EGM2008"), model("EGM96"))));

    // The same, or not said: NAVD88 in metres and in US survey feet, in two systems.
    let same = [(&sea, &sea), (&crs(5498), &crs(6360)), (&sea, &crs(4326))];
    for (one, other) in same {
        assert_eq!(HeightMismatch::between(one, other, place), None);
    }

    // A country's model has to be downloaded, and leads nowhere outside it.
    let navd88 = crs(5498);
    let there = HeightMismatch::between(&navd88, &sea, Some((-100.0, 40.0))).unwrap();
    assert_eq!(there.missing(&models).len(), 1);
    let elsewhere = HeightMismatch::between(&navd88, &sea, place).unwrap();
    let why = elsewhere.way.unwrap_err();
    assert!(
        why.contains("no model is known that leads to its heights, NAVD88"),
        "{why}"
    );
}

fn says(report: &Report, text: &str) -> bool {
    let texts = report.blocks.iter().filter_map(|block| match block {
        Block::Text(text) => Some(text),
        _ => None,
    });
    texts.into_iter().any(|it| it.contains(text))
}

const NOT_THE_SAME: &str = "The heights do not count from the same";

#[test]
fn a_change_report_says_when_heights_do_not_match_and_when_they_were_converted() {
    let folder = tempfile::tempdir().unwrap();
    let first = surface(&folder);
    let at = |name: &str| folder.path().join(name);
    let (sea, ellipsoid, back) = (at("sea.tif"), at("ellipsoid.tif"), at("back.tif"));
    let way = (HeightsFrom::Ellipsoid, model("EGM2008"));
    convert(&first, way, &sea).unwrap();
    convert(&sea, (way.1, way.0), &ellipsoid).unwrap();
    convert(&ellipsoid, way, &back).unwrap();
    let report = |before: &Path, after: &Path| {
        let before = Raster::open(before).unwrap();
        let asked = ChangeReport {
            units: None,
            band: 1,
            before: &before,
            before_band: 1,
            ignore_below: 0.0,
            outlines: None,
        };
        let after = Raster::open(after).unwrap();
        let go_on = &mut |_| ControlFlow::Continue(());
        after.change_report(&asked, go_on).unwrap()
    };
    let mixed = report(&sea, &ellipsoid);
    assert!(says(&mixed, NOT_THE_SAME));
    assert!(says(&mixed, "those of sea.tif are named EGM2008 height"));
    let right = report(&sea, &back);
    assert!(!says(&right, NOT_THE_SAME));
    let converted =
        "of back.tif were converted: from above the ellipsoid to EGM2008 height (EGM2008).";
    assert!(says(&right, converted));
    // One says nothing, so nobody knows.
    assert!(!says(&report(&first, &back), NOT_THE_SAME));

    // Still so once it is lined up.
    let moved = at("moved.tif");
    let options = ConvertOptions {
        record: true,
        ..ConvertOptions::default()
    };
    let (one, other) = (Raster::open(&back).unwrap(), Raster::open(&sea).unwrap());
    let go_on = &mut |_| ControlFlow::Continue(());
    geotiffy_core::line_up(
        &one,
        1,
        &other,
        1,
        &LineUp::default(),
        &moved,
        &options,
        go_on,
    )
    .unwrap();
    assert!(says(&report(&sea, &moved), "of moved.tif were converted"));
}

#[test]
fn an_accuracy_report_says_when_heights_do_not_match_and_when_they_were_converted() {
    let folder = tempfile::tempdir().unwrap();
    let sea = folder.path().join("sea.tif");
    let way = (HeightsFrom::Ellipsoid, model("EGM2008"));
    convert(&surface(&folder), way, &sea).unwrap();
    let raster = Raster::open(&sea).unwrap();
    let map = raster.info().crs.clone().unwrap();
    let place = (500_050.0, 3_999_950.0, Some(100.0));
    let points = SurveyedPoints::of_places(&[place], Some(&map), Some(&map)).unwrap();
    let placed = PlacedRaster::new(raster, Some(&map)).unwrap();
    let ellipsoid = Crs::from_epsg(4979).unwrap();
    let report = |points: &SurveyedPoints| {
        let go_on = &mut |_| ControlFlow::Continue(());
        let check = placed.check(1, points, go_on).unwrap();
        let asked = AccuracyReport {
            units: None,
            check: &check,
            band: 1,
            points: "points.csv",
            points_crs: Some(&ellipsoid),
            allowed: None,
        };
        placed.accuracy_report(&asked).unwrap()
    };
    let mixed = report(&points);
    assert!(says(&mixed, NOT_THE_SAME));
    assert!(says(&mixed, "the points above the ellipsoid"));
    let right = report(&points.recounted(way, 1.0, &ModelFolder::default()).unwrap());
    assert!(!says(&right, NOT_THE_SAME));
    assert!(says(
        &right,
        "converted before the check: from above the ellipsoid to EGM2008"
    ));
}

#[test]
fn a_surface_that_names_its_heights_keeps_them_and_their_unit_on_another_grid() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, sea) = (surface(&folder), folder.path().join("sea.tif"));
    test_files::measure_in_feet(&surface);
    let way = (HeightsFrom::Ellipsoid, model("EGM2008"));
    convert(&surface, way, &sea).unwrap();
    let old = Raster::open(&sea).unwrap();
    let ends = |values: &[f64]| {
        let known = values.iter().filter(|it| it.is_finite() && **it != NODATA);
        known.fold((f64::MAX, f64::MIN), |(low, high), &it| {
            (low.min(it), high.max(it))
        })
    };
    let expected = ends(&pixels(&sea));

    // The next zone, and the grid of a file whose system names other heights, which these do not get by lying on it.
    let other = folder.path().join("other.tif");
    test_files::write_surface(&other, (150, 150), 200.0, |_, _| 0.0);
    let above = folder.path().join("above.tif");
    convert(&other, (model("EGM2008"), HeightsFrom::Ellipsoid), &above).unwrap();
    let like = Like::of(&Raster::open(&above).unwrap()).unwrap();
    let ways = [
        ConvertOptions {
            crs: Some(Crs::from_epsg(32632).unwrap()),
            ..Default::default()
        },
        ConvertOptions {
            like: Some(like),
            ..Default::default()
        },
    ];
    for (options, name) in ways.iter().zip(["zone.tif", "like.tif"]) {
        let result = folder.path().join(name);
        geotiffy_core::convert(&old, &result, options, &mut |_| ControlFlow::Continue(())).unwrap();
        let found = ends(&pixels(&result));
        assert!(
            (found.0 - expected.0).abs() < 2.0 && (found.1 - expected.1).abs() < 2.0,
            "{name}: {found:?}, not {expected:?}"
        );
        let made = Raster::open(&result).unwrap();
        assert_eq!(made.info().bands[0].height_unit(), Some("ft"), "{name}");
        assert_ne!(
            heights(&result).as_deref(),
            Some("above the ellipsoid"),
            "{name}"
        );
    }
}

/// Around a pole, longitudes go all the way around, and the places between two pixels are not between their longitudes.
#[test]
fn heights_around_a_pole_change_by_what_the_model_says_at_each_place() {
    let folder = tempfile::tempdir().unwrap();
    let (surface, sea) = (folder.path().join("ice.tif"), folder.path().join("sea.tif"));
    test_files::write_surface(&surface, (301, 301), 100.0, |_, _| 100.0);
    // 5 km for each pixel, with the pole in the middle one.
    let half = 301.0 * 2500.0;
    test_files::lie_at(&surface, 3031, &[-half, 5000.0, 0.0, half, 0.0, -5000.0]);
    let way = (HeightsFrom::Ellipsoid, model("EGM2008"));
    convert(&surface, way, &sea).unwrap();
    let found = pixels(&sea);

    // The same places as points, each converted for itself.
    let some: Vec<(usize, usize)> = (0..301)
        .step_by(7)
        .flat_map(|row| (0..301).step_by(7).map(move |column| (column, row)))
        .collect();
    let features: Vec<String> = (some.iter())
        .map(|&(column, row)| {
            let x = (column as f64 - 150.0) * 5000.0;
            let y = (150.0 - row as f64) * 5000.0;
            let (longitude, latitude) = geotiffy_core::transform_point(3031, 4326, x, y).unwrap();
            format!(
                r#"{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Point", "coordinates": [{longitude}, {latitude}, 100]}}}}"#
            )
        })
        .collect();
    let file = folder.path().join("places.geojson");
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        features.join(",")
    );
    std::fs::write(&file, text).unwrap();
    let models = ModelFolder::default();
    let (exact, _) = (read(&file).convert_heights(HeightsIn::Shapes, way, None, &models)).unwrap();
    for (index, &(column, row)) in some.iter().enumerate() {
        let (one, other) = (found[row * 301 + column], exact.heights(index).unwrap().0);
        assert!(
            (one - other).abs() < 0.02,
            "{column}, {row}: {one}, not {other}"
        );
    }
}
