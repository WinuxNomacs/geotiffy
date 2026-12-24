//! Rasters of features: their values on the pixels they cover, compared with GDAL's `gdal_rasterize`.

use std::ops::ControlFlow;
use std::path::Path;

use gdal::raster::{BurnSource, MergeAlgorithm, RasterizeOptions, rasterize};
use gdal::vector::{Geometry, LayerAccess};
use gdal::{Dataset, DriverManager};
use geotiffy_core::{
    ConvertOptions, Cut, FeatureValues, Features, Like, Numbers, Overlap, Raster, Rasterizing,
    Shape,
};

use crate::shape_tools::{go_on, layer, read};

/// The kind of numbers of the only band, its nodata value, and its values from the row of the north on, NaN for none.
fn band_of(path: &Path) -> (Numbers, Option<f64>, Vec<f64>) {
    let raster = Raster::open(path).unwrap();
    let info = raster.info();
    let numbers = Numbers::ALL
        .into_iter()
        .find(|it| it.name() == info.bands[0].data_type)
        .unwrap();
    let dataset = Dataset::open(path).unwrap();
    let band = dataset.rasterband(1).unwrap();
    let nodata = band.no_data_value();
    let size = dataset.raster_size();
    let values = band.read_as::<f64>((0, 0), size, size, None).unwrap();
    let values = (values.data().iter())
        .map(|&value| match Some(value) == nodata || value.is_nan() {
            true => f64::NAN,
            false => value,
        })
        .collect();
    (numbers, nodata, values)
}

/// What GDAL burns of the features of `source` on the pixels of `like`, each with its value, or with that and its heights.
fn gdal_rasterize(
    source: &Path,
    like: &Path,
    values: &[f64],
    all_touched: bool,
    heights: bool,
) -> Vec<f64> {
    let like = Dataset::open(like).unwrap();
    let size = like.raster_size();
    let driver = DriverManager::get_driver_by_name("MEM").unwrap();
    let mut made = (driver.create_with_band_type::<f64, _>("", size.0, size.1, 1)).unwrap();
    made.set_geo_transform(&like.geo_transform().unwrap())
        .unwrap();
    made.rasterband(1).unwrap().fill(f64::NAN, None).unwrap();
    let source = Dataset::open(source).unwrap();
    let mut layer = source.layer(0).unwrap();
    let geometries: Vec<Geometry> = (layer.features())
        .map(|feature| feature.geometry().unwrap().clone())
        .collect();
    let options = RasterizeOptions {
        all_touched,
        source: if heights {
            BurnSource::Z
        } else {
            BurnSource::UserSupplied
        },
        merge_algorithm: MergeAlgorithm::Replace,
        ..RasterizeOptions::default()
    };
    rasterize(&mut made, &[1], &geometries, values, Some(options)).unwrap();
    let band = made.rasterband(1).unwrap();
    band.read_as::<f64>((0, 0), size, size, None)
        .unwrap()
        .data()
        .to_vec()
}

fn on_pixels(values: FeatureValues, size: f64) -> Rasterizing {
    Rasterizing {
        values,
        overlap: Overlap::Last,
        all_touched: false,
        elsewhere: None,
        options: ConvertOptions {
            pixel_size: Some(size),
            ..Default::default()
        },
    }
}

/// Pixels that differ, as (column, row, ours, GDAL's), NaN matching NaN.
fn differences(ours: &[f64], gdal: &[f64], width: usize) -> Vec<(usize, usize, f64, f64)> {
    (ours.iter().zip(gdal).enumerate())
        .filter(|(_, (one, other))| !(one == other || one.is_nan() && other.is_nan()))
        .map(|(at, (&one, &other))| (at % width, at / width, one, other))
        .collect()
}

/// Polygons with a hole, lines with a bend and points, at places that lie on no side or corner of a pixel, in UTM.
fn shapes(folder: &Path) -> std::path::PathBuf {
    layer(
        folder,
        "shapes.geojson",
        Some(32633),
        &[
            (
                r#"{"type": "Polygon", "coordinates": [[[500003.3, 4980002.2], [500101.7, 4980011.4], [500088.6, 4980097.3],
                    [500012.1, 4980083.8], [500003.3, 4980002.2]], [[500040.3, 4980030.2], [500060.9, 4980030.2],
                    [500060.9, 4980060.7], [500040.3, 4980060.7], [500040.3, 4980030.2]]]}"#,
                r#"{"code": 3}"#,
            ),
            (
                r#"{"type": "LineString", "coordinates": [[500020.2, 4980120.3], [500140.7, 4980020.6], [500145.1, 4980125.9]]}"#,
                r#"{"code": 7}"#,
            ),
            (
                r#"{"type": "MultiLineString", "coordinates": [[[500001.1, 4980050.4], [500149.3, 4980056.2]],
                    [[500075.4, 4980001.3], [500077.9, 4980129.1]]]}"#,
                r#"{"code": 12}"#,
            ),
            (
                r#"{"type": "MultiPoint", "coordinates": [[500030.3, 4980010.6], [500120.8, 4980110.2], [500070.1, 4980070.4]]}"#,
                r#"{"code": 20}"#,
            ),
        ],
    )
}

#[test]
fn features_cover_the_pixels_that_gdal_rasterize_gives_them_in_every_part_of_a_raster() {
    let folder = tempfile::tempdir().unwrap();
    let source = shapes(folder.path());
    let features = read(&source);
    // Pixels of 0.5 m over 150 x 130 m: two parts across and two down.
    for all_touched in [false, true] {
        let result = folder.path().join(format!("rasterized-{all_touched}.tif"));
        let how = Rasterizing {
            all_touched,
            ..on_pixels(FeatureValues::Column(0), 0.5)
        };
        let made = features
            .rasterize(&how, None, &result, &mut go_on())
            .unwrap();
        assert_eq!((made.width, made.height), (297, 257));
        assert_eq!((made.features, made.without_value, made.outside), (4, 0, 0));
        assert_eq!(made.numbers, Numbers::UInt8);
        let (numbers, nodata, ours) = band_of(&result);
        assert_eq!((numbers, nodata), (Numbers::UInt8, Some(0.0)));
        let theirs = gdal_rasterize(
            &source,
            &result,
            &[3.0, 7.0, 12.0, 20.0],
            all_touched,
            false,
        );
        assert_eq!(differences(&ours, &theirs, made.width), []);
        // Every feature is there, and the hole is empty.
        for code in [3.0, 7.0, 12.0, 20.0] {
            assert!(ours.contains(&code), "{code}");
        }
        let (row, column) = ((4980129.5 - 4980045.0) / 0.5, (500050.0 - 500001.0) / 0.5);
        assert!(ours[row as usize * 297 + column as usize].is_nan());
    }
}

/// Three squares that overlap, with the values 1, 2 and 4, one over the next, and one far from them.
fn squares(folder: &Path, values: [&str; 4]) -> Features {
    let square = |west: f64, south: f64, side: f64| {
        let (east, north) = (west + side, south + side);
        format!(
            r#"{{"type": "Polygon", "coordinates": [[[{west}, {south}], [{east}, {south}], [{east}, {north}], [{west}, {north}], [{west}, {south}]]]}}"#
        )
    };
    let shapes = [
        square(0.0, 0.0, 4.0),
        square(2.0, 0.0, 4.0),
        square(3.0, 0.0, 4.0),
        square(9.0, 0.0, 1.0),
    ];
    let properties: Vec<String> = (values.iter())
        .map(|value| format!(r#"{{"value": {value}}}"#))
        .collect();
    let features: Vec<(&str, &str)> = (shapes.iter().zip(&properties))
        .map(|(shape, properties)| (shape.as_str(), properties.as_str()))
        .collect();
    read(&layer(folder, "squares.geojson", Some(32633), &features))
}

#[test]
fn where_features_overlap_pixels_take_the_last_the_sum_the_lowest_or_the_highest_in_the_smallest_kind_that_holds_them()
 {
    let folder = tempfile::tempdir().unwrap();
    let features = squares(folder.path(), ["1", "2", "4", "8"]);
    let row = |how: &Rasterizing, name: &str| {
        let result = folder.path().join(name);
        let made = (features.rasterize(how, None, &result, &mut go_on())).unwrap();
        assert_eq!((made.width, made.height), (10, 4));
        let (numbers, nodata, values) = band_of(&result);
        assert_eq!(numbers, made.numbers);
        // The row of the south, which all four cross.
        (numbers, nodata, values[30..].to_vec())
    };
    let nan = f64::NAN;
    let with = |overlap| Rasterizing {
        overlap,
        ..on_pixels(FeatureValues::Column(0), 1.0)
    };
    let text = |values: &[f64]| format!("{values:?}");
    let (numbers, nodata, last) = row(&with(Overlap::Last), "last.tif");
    assert_eq!((numbers, nodata), (Numbers::UInt8, Some(0.0)));
    assert_eq!(
        text(&last),
        text(&[1.0, 1.0, 2.0, 4.0, 4.0, 4.0, 4.0, nan, nan, 8.0])
    );
    let (numbers, _, sum) = row(&with(Overlap::Sum), "sum.tif");
    assert_eq!(numbers, Numbers::UInt8);
    assert_eq!(
        text(&sum),
        text(&[1.0, 1.0, 3.0, 7.0, 6.0, 6.0, 4.0, nan, nan, 8.0])
    );
    let (_, _, lowest) = row(&with(Overlap::Lowest), "lowest.tif");
    assert_eq!(
        text(&lowest),
        text(&[1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 4.0, nan, nan, 8.0])
    );
    let (_, _, highest) = row(&with(Overlap::Highest), "highest.tif");
    assert_eq!(
        text(&highest),
        text(&[1.0, 1.0, 2.0, 4.0, 4.0, 4.0, 4.0, nan, nan, 8.0])
    );

    // 1 for each feature, summed, counts them; with a value elsewhere, no pixel is without one.
    let count = Rasterizing {
        overlap: Overlap::Sum,
        elsewhere: Some(0.0),
        ..on_pixels(FeatureValues::One, 1.0)
    };
    let (numbers, nodata, counted) = row(&count, "count.tif");
    assert_eq!((numbers, nodata), (Numbers::UInt8, None));
    assert_eq!(counted, [1.0, 1.0, 2.0, 3.0, 2.0, 2.0, 1.0, 0.0, 0.0, 1.0]);
    // A pixel that a polygon covers and its outline passes through counts once.
    let touched = Rasterizing {
        all_touched: true,
        ..count
    };
    let (_, _, counted) = row(&touched, "touched.tif");
    assert_eq!(counted[9], 1.0);

    // Values that 8 bits cannot hold, negative ones and fractions take larger kinds.
    let wide = squares(folder.path(), ["300", "2", "4", "8"]);
    let made = (wide.rasterize(
        &with(Overlap::Last),
        None,
        &folder.path().join("wide.tif"),
        &mut go_on(),
    ))
    .unwrap();
    assert_eq!(made.numbers, Numbers::UInt16);
    let negative = squares(folder.path(), ["-5", "2", "4", "8"]);
    let made = (negative.rasterize(
        &with(Overlap::Last),
        None,
        &folder.path().join("negative.tif"),
        &mut go_on(),
    ))
    .unwrap();
    assert_eq!(made.numbers, Numbers::Int16);
    // 0 is among the values, so the highest that 16 bits hold stands for none.
    let (_, nodata, _) = band_of(&folder.path().join("negative.tif"));
    assert_eq!(nodata, Some(32767.0));
    let fractions = squares(folder.path(), ["0.25", "2", "4", "8"]);
    let result = folder.path().join("fractions.tif");
    let made = (fractions.rasterize(&with(Overlap::Sum), None, &result, &mut go_on())).unwrap();
    assert_eq!(made.numbers, Numbers::Float32);
    let (_, nodata, values) = band_of(&result);
    assert!(nodata.unwrap().is_nan());
    assert_eq!(values[2], 2.25);
}

#[test]
fn points_and_lines_give_their_heights_as_gdal_burns_them_and_features_without_a_value_are_left_out()
 {
    let folder = tempfile::tempdir().unwrap();
    let source = layer(
        folder.path(),
        "heights.geojson",
        Some(32633),
        &[
            (
                r#"{"type": "LineString", "coordinates": [[500000.3, 4980000.4, 100], [500030.6, 4980012.2, 130], [500031.2, 4980029.7, 95.5]]}"#,
                r#"{"name": "a"}"#,
            ),
            (
                r#"{"type": "MultiPoint", "coordinates": [[500010.2, 4980025.3, 50], [500025.7, 4980005.1, 60.5]]}"#,
                r#"{"name": "b"}"#,
            ),
            (
                r#"{"type": "Point", "coordinates": [500005.5, 4980020.5]}"#,
                r#"{"name": "c"}"#,
            ),
        ],
    );
    let features = read(&source);
    let result = folder.path().join("heights.tif");
    let made = (features.rasterize(
        &on_pixels(FeatureValues::Heights, 1.0),
        None,
        &result,
        &mut go_on(),
    ))
    .unwrap();
    // The point without a height is left out.
    assert_eq!((made.features, made.without_value), (2, 1));
    assert_eq!(made.numbers, Numbers::Float32);
    let (_, _, ours) = band_of(&result);
    // GDAL burns the point without a height with NaN, which leaves its pixel as it was.
    let theirs = gdal_rasterize(&source, &result, &[0.0, 0.0, f64::NAN], false, true);
    // Ours are 32-bit fractions.
    let close = (ours.iter().zip(&theirs))
        .filter(|(one, other)| !(one.is_nan() && other.is_nan()))
        .all(|(one, other)| (one - other).abs() < 1e-3);
    assert!(close, "{:?}", differences(&ours, &theirs, made.width));
    assert!(
        ours.iter()
            .any(|it| *it > 100.0 && *it < 130.0 && it.fract() != 0.0)
    );

    let polygons = squares(folder.path(), ["1", "2", "4", "8"]);
    let refused = polygons.rasterize(
        &on_pixels(FeatureValues::Heights, 1.0),
        None,
        &result,
        &mut go_on(),
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        "the features have no heights"
    );
}

#[test]
fn rasterizing_is_refused_without_what_it_needs_keeps_to_a_cut_and_a_stop_leaves_no_file() {
    let folder = tempfile::tempdir().unwrap();
    let features = squares(folder.path(), ["1", "2", "4", "8"]);
    let result = folder.path().join("result.tif");
    let refused = |how: &Rasterizing, among: Option<&[usize]>| {
        let error = features
            .rasterize(how, among, &result, &mut go_on())
            .unwrap_err();
        assert!(!result.exists());
        error.to_string()
    };
    let named = read(&layer(
        folder.path(),
        "named.geojson",
        Some(32633),
        &[(
            r#"{"type": "Point", "coordinates": [1.5, 1.5]}"#,
            r#"{"name": "a"}"#,
        )],
    ));
    let error = (named.rasterize(
        &on_pixels(FeatureValues::Column(0), 1.0),
        None,
        &result,
        &mut go_on(),
    ))
    .unwrap_err();
    assert_eq!(error.to_string(), "the column name does not hold numbers");
    assert_eq!(
        refused(&on_pixels(FeatureValues::One, 1.0), Some(&[])),
        "there are no features to put on the pixels"
    );
    assert_eq!(
        refused(&on_pixels(FeatureValues::One, 1.0), Some(&[4])),
        "there is no feature 4: there are 4"
    );
    let no_size = Rasterizing {
        options: ConvertOptions::default(),
        ..on_pixels(FeatureValues::One, 1.0)
    };
    assert_eq!(
        refused(&no_size, None),
        "the pixels need a size, or to be those of another file"
    );
    let nowhere = Rasterizing {
        elsewhere: Some(f64::INFINITY),
        ..on_pixels(FeatureValues::One, 1.0)
    };
    assert_eq!(
        refused(&nowhere, None),
        "the value elsewhere must be a number"
    );

    // On the pixels of another file, cut by a polygon: pixels outside it have none, though elsewhere has a value.
    let grid = folder.path().join("grid.tif");
    let one = Rasterizing {
        elsewhere: Some(5.0),
        ..on_pixels(FeatureValues::One, 1.0)
    };
    features.rasterize(&one, None, &grid, &mut go_on()).unwrap();
    let cut = Rasterizing {
        options: ConvertOptions {
            like: Some(Like::of(&Raster::open(&grid).unwrap()).unwrap()),
            cut: Some(Cut {
                shape: Shape::Polygons(vec![vec![vec![
                    (0.0, 0.0),
                    (5.0, 0.0),
                    (5.0, 4.0),
                    (0.0, 4.0),
                ]]]),
                crs: None,
            }),
            ..Default::default()
        },
        ..one.clone()
    };
    let made = features
        .rasterize(&cut, Some(&[1, 3]), &result, &mut go_on())
        .unwrap();
    assert_eq!(made.features, 2);
    let (_, nodata, values) = band_of(&result);
    assert_eq!(nodata, Some(0.0));
    let row = &values[..10];
    let text = format!("{row:?}");
    let nan = f64::NAN;
    assert_eq!(
        text,
        format!("{:?}", [5.0, 5.0, 1.0, 1.0, 1.0, nan, nan, nan, nan, nan])
    );
    // What the outlook says is what was made.
    let outlook = features.rasterize_outlook(&cut, Some(&[1, 3])).unwrap();
    assert_eq!((outlook.width, outlook.height, outlook.bytes), (10, 4, 40));

    std::fs::remove_file(&result).unwrap();
    let mut stop = |_| ControlFlow::Break(());
    let stopped = features.rasterize(&one, None, &result, &mut stop);
    assert!(stopped.is_err());
    assert!(!result.exists());
}
