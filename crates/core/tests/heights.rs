//! Heights of a surface counted from something else: the ellipsoid, or the sea by a model.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::spatial_ref::SpatialRef;
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};
use geotiffy_core::{
    ConvertHeights, ConvertOptions, ConvertedHeights, Crs, HeightModel, HeightsFrom, ModelFolder,
    Raster, Result, Window,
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
