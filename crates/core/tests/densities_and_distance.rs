//! Rasters of features: their values on the pixels they cover, compared with GDAL's `gdal_rasterize`; heatmaps of points and
//! the density of lines, against what they add up to and values worked out by hand; and distances, to cells compared with
//! GDAL's `gdal_proximity` and to features with `geo`'s, both against the nearest tried one by one.

use std::ops::ControlFlow;
use std::path::Path;

use gdal::raster::{BurnSource, MergeAlgorithm, RasterizeOptions, rasterize};
use gdal::vector::{Geometry, LayerAccess};
use gdal::{Dataset, DriverManager};
use geotiffy_core::{
    ConvertOptions, Cut, Density, DistanceToCells, DistanceToFeatures, FeatureValues, Features,
    Like, Numbers, Overlap, Raster, Rasterizing, Shape,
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

fn density(radius: f64, weight: Option<usize>, size: f64) -> Density {
    Density {
        radius,
        weight,
        options: ConvertOptions {
            pixel_size: Some(size),
            ..Default::default()
        },
    }
}

/// The values of the only band, and the sum of those that are numbers.
fn summed(path: &Path) -> (Vec<f64>, f64) {
    let (numbers, nodata, values) = band_of(path);
    assert_eq!(numbers, Numbers::Float32);
    assert!(nodata.unwrap().is_nan());
    let sum = values.iter().filter(|it| !it.is_nan()).sum();
    (values, sum)
}

/// Points with a column of weights, in a system of the EPSG register.
fn weighted_points(folder: &Path, epsg: u32, points: &[((f64, f64), &str)]) -> Features {
    let geometries: Vec<(String, String)> = (points.iter())
        .map(|&((x, y), weight)| {
            (
                format!(r#"{{"type": "Point", "coordinates": [{x}, {y}]}}"#),
                format!(r#"{{"count": {weight}}}"#),
            )
        })
        .collect();
    let features: Vec<(&str, &str)> = (geometries.iter())
        .map(|(geometry, properties)| (geometry.as_str(), properties.as_str()))
        .collect();
    read(&layer(
        folder,
        &format!("points-{epsg}.geojson"),
        Some(epsg),
        &features,
    ))
}

#[test]
fn a_heatmap_adds_up_over_its_area_to_the_number_of_points_or_the_sum_of_their_weights() {
    let folder = tempfile::tempdir().unwrap();
    // A lone point on the middle of a pixel, and four others that overlap.
    let points = weighted_points(
        folder.path(),
        32633,
        &[
            ((500200.5, 4980200.5), "1"),
            ((500010.3, 4980020.7), "2"),
            ((500030.6, 4980011.2), "3"),
            ((500025.1, 4980040.9), "4"),
            ((500045.8, 4980030.4), "0.5"),
            ((500100.2, 4980100.3), "null"),
        ],
    );
    let result = folder.path().join("heat.tif");
    let made = (points.heatmap(&density(30.0, None, 1.0), None, &result, &mut go_on())).unwrap();
    // Widened by the radius, from 499980.3 to 500230.5 across and 4979981.2 to 4980230.5 up, rounded out to whole metres:
    // in two parts across.
    assert_eq!((made.width, made.height), (251, 250));
    assert_eq!((made.used, made.without_value, made.outside), (6, 0, 0));
    let (values, sum) = summed(&result);
    // A pixel of 1 m is a millionth of a square kilometre.
    assert!((sum / 1e6 - 6.0).abs() < 1e-3, "{sum}");
    // On the lone point, and 10 m east of it: 3 / (pi r r) (1 - d d / r r)^2 per square metre.
    let at = |x: f64, y: f64| {
        let (column, row) = ((x - 499980.0) as usize, (4980231.0 - y) as usize);
        values[row * made.width + column]
    };
    let peak = 3.0 / (std::f64::consts::PI * 900.0) * 1e6;
    assert!((at(500200.5, 4980200.5) - peak).abs() < 1e-3 * peak);
    let beside = peak * (1.0 - 100.0 / 900.0f64).powi(2);
    assert!((at(500210.5, 4980200.5) - beside).abs() < 1e-3 * peak);
    assert_eq!(at(500240.5, 4980200.5), 0.0);

    // Weighed by a column, the point without a weight left out.
    let result = folder.path().join("weighed.tif");
    let made = (points.heatmap(&density(30.0, Some(0), 1.0), None, &result, &mut go_on())).unwrap();
    assert_eq!((made.used, made.without_value), (5, 1));
    let (_, sum) = summed(&result);
    assert!((sum / 1e6 - 10.5).abs() < 1e-3, "{sum}");
    let radius = points.suggested_radius(Some(0), None).unwrap().unwrap();
    assert!(radius > 10.0 && radius < 200.0, "{radius}");
}

#[test]
fn a_heatmap_is_per_square_kilometre_on_a_grid_in_feet_or_in_degrees() {
    let folder = tempfile::tempdir().unwrap();
    // NAD83 / New York Long Island, in US survey feet: 0.3048006 m.
    let feet = weighted_points(
        folder.path(),
        2263,
        &[((1000020.3, 200040.6), "1"), ((1000110.8, 200070.2), "1")],
    );
    let result = folder.path().join("feet.tif");
    feet.heatmap(&density(100.0, None, 2.0), None, &result, &mut go_on())
        .unwrap();
    let (_, sum) = summed(&result);
    let foot: f64 = 1200.0 / 3937.0;
    let square_kilometres = (2.0 * foot) * (2.0 * foot) / 1e6;
    assert!(
        (sum * square_kilometres - 2.0).abs() < 2e-3,
        "{}",
        sum * square_kilometres
    );

    // In degrees at 60 north: distances in metres, by the cosine of the latitude across.
    let degrees = weighted_points(
        folder.path(),
        4326,
        &[
            ((10.0003, 60.0002), "1"),
            ((10.0071, 60.0011), "1"),
            ((10.0035, 60.0058), "1"),
        ],
    );
    let result = folder.path().join("degrees.tif");
    let made =
        (degrees.heatmap(&density(200.0, None, 0.0001), None, &result, &mut go_on())).unwrap();
    let (_, sum) = summed(&result);
    let raster = Raster::open(&result).unwrap();
    let [_, _, _, north, _, up] = raster.position().unwrap();
    let middle = (north + up * made.height as f64 / 2.0).to_radians();
    let metres = 6_371_008.8f64.to_radians() * 0.0001;
    let square_kilometres = metres * metres * middle.cos() / 1e6;
    assert!(
        (sum * square_kilometres - 3.0).abs() < 3e-3,
        "{}",
        sum * square_kilometres
    );
}

#[test]
fn line_density_is_the_length_within_the_circle_over_its_area_and_adds_up_to_the_length() {
    let folder = tempfile::tempdir().unwrap();
    let lines = read(&layer(
        folder.path(),
        "lines.geojson",
        Some(32633),
        &[
            (
                r#"{"type": "LineString", "coordinates": [[500000, 4980100], [500300, 4980100]]}"#,
                r#"{"weight": 1}"#,
            ),
            (
                r#"{"type": "MultiLineString", "coordinates": [[[500020.2, 4980010.3], [500060.7, 4980050.9], [500040.1, 4980070.6]]]}"#,
                r#"{"weight": 2}"#,
            ),
        ],
    ));
    let result = folder.path().join("lines.tif");
    let made =
        (lines.line_density(&density(20.0, None, 1.0), Some(&[0]), &result, &mut go_on())).unwrap();
    // On the sides of pixels, so that their middles are half a pixel off it, and their circles reach as far as the pixels.
    assert_eq!((made.width, made.height, made.used), (340, 40, 1));
    let (values, sum) = summed(&result);
    // A circle around a pixel 0.5 m off the line holds a chord of 2 sqrt(r r - 0.25) of it, and one 5.5 m off one of
    // 2 sqrt(r r - 30.25).
    let at =
        |x: f64, y: f64| values[(4980120.0 - y) as usize * made.width + (x - 499980.0) as usize];
    let area = std::f64::consts::PI * 400.0;
    let on = 2.0 * (400.0f64 - 0.25).sqrt() / area * 1e3;
    assert!((at(500150.5, 4980100.5) - on).abs() < 1e-4 * on);
    let off = 2.0 * (400.0f64 - 30.25).sqrt() / area * 1e3;
    assert!((at(500150.5, 4980105.5) - off).abs() < 1e-4 * on);
    // Kilometres per square kilometre over square kilometres: the 0.3 km of the line, to within how the middles of the
    // pixels sample the sharp edge of each circle, 0.12% here.
    assert!((sum / 1e6 - 0.3).abs() < 2e-3 * 0.3, "{sum}");

    // Both, the second counting twice: 0.3 km and twice its 0.0859 km.
    let result = folder.path().join("both.tif");
    let made =
        (lines.line_density(&density(20.0, Some(0), 1.0), None, &result, &mut go_on())).unwrap();
    assert_eq!(made.used, 2);
    let (_, sum) = summed(&result);
    let second = (40.5f64.hypot(40.6) + 20.6f64.hypot(19.7)) / 1e3;
    assert!(
        (sum / 1e6 - (0.3 + 2.0 * second)).abs() < 2e-3 * (0.3 + 2.0 * second),
        "{sum}"
    );
    let outlook = lines
        .line_density_outlook(&density(20.0, Some(0), 1.0), None)
        .unwrap();
    assert_eq!((outlook.width, outlook.height), (made.width, made.height));
}

#[test]
fn densities_are_refused_for_other_shapes_or_without_what_they_need_and_a_stop_leaves_no_file() {
    let folder = tempfile::tempdir().unwrap();
    let mixed = read(&layer(
        folder.path(),
        "mixed.geojson",
        Some(32633),
        &[
            (
                r#"{"type": "Point", "coordinates": [500010.5, 4980010.5]}"#,
                r#"{"name": "a", "weight": null}"#,
            ),
            (
                r#"{"type": "LineString", "coordinates": [[500000.5, 4980000.5], [500030.5, 4980000.5]]}"#,
                r#"{"name": "b", "weight": null}"#,
            ),
            (
                r#"{"type": "Polygon", "coordinates": [[[500000, 4980000], [500010, 4980000], [500010, 4980010], [500000, 4980000]]]}"#,
                r#"{"name": "c", "weight": 2}"#,
            ),
        ],
    ));
    let result = folder.path().join("result.tif");
    let heatmap = |how: &Density, among: &[usize]| {
        let error = mixed
            .heatmap(how, Some(among), &result, &mut go_on())
            .unwrap_err();
        assert!(!result.exists());
        error.to_string()
    };
    let lines = |how: &Density, among: &[usize]| {
        let error = (mixed.line_density(how, Some(among), &result, &mut go_on())).unwrap_err();
        assert!(!result.exists());
        error.to_string()
    };
    let plain = density(10.0, None, 1.0);
    assert_eq!(
        heatmap(&plain, &[0, 1]),
        "feature 1 is a line: a heatmap is made of points, and line density takes lines"
    );
    assert_eq!(
        heatmap(&plain, &[2]),
        "feature 2 is a polygon: a heatmap is made of points, which centroids make of polygons"
    );
    assert_eq!(
        lines(&plain, &[0]),
        "feature 0 is a point, which has no length: a heatmap takes points"
    );
    assert_eq!(
        lines(&plain, &[2]),
        "feature 2 is a polygon: line density takes lines, which polygons become as their outlines"
    );
    assert_eq!(
        heatmap(&density(0.0, None, 1.0), &[0]),
        "the radius must be more than 0"
    );
    assert_eq!(heatmap(&plain, &[]), "there are no features to work from");
    assert_eq!(
        heatmap(&density(10.0, Some(0), 1.0), &[0]),
        "the column name does not hold numbers"
    );
    assert_eq!(
        heatmap(&density(10.0, Some(1), 1.0), &[0]),
        "no feature has a weight and a place on the pixels"
    );
    let no_size = Density {
        options: ConvertOptions::default(),
        ..plain.clone()
    };
    assert_eq!(
        lines(&no_size, &[1]),
        "the pixels need a size, or to be those of another file"
    );

    let mut stop = |_| ControlFlow::Break(());
    assert!(
        mixed
            .heatmap(&plain, Some(&[0]), &result, &mut stop)
            .is_err()
    );
    assert!(
        mixed
            .line_density(&plain, Some(&[1]), &result, &mut stop)
            .is_err()
    );
    assert!(!result.exists());
}

/// A raster of one band of 32-bit fractions with these values, row by row from the north, and -9999 for none.
fn grid(
    path: &Path,
    epsg: u32,
    transform: [f64; 6],
    (width, height): (usize, usize),
    values: Vec<f32>,
) {
    let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
    let mut file = (driver.create_with_band_type::<f32, _>(path, width, height, 1)).unwrap();
    file.set_spatial_ref(&gdal::spatial_ref::SpatialRef::from_epsg(epsg).unwrap())
        .unwrap();
    file.set_geo_transform(&transform).unwrap();
    let mut band = file.rasterband(1).unwrap();
    band.set_no_data_value(Some(-9999.0)).unwrap();
    let mut buffer = gdal::raster::Buffer::new((width, height), values);
    band.write((0, 0), (width, height), &mut buffer).unwrap();
}

/// Cells with values at places that a sequence of numbers picks, in a raster of none otherwise: (column, row, value).
fn scattered(width: usize, height: usize, count: usize) -> (Vec<(usize, usize, f32)>, Vec<f32>) {
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |most: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % most as u64) as usize
    };
    let mut values = vec![-9999.0; width * height];
    let mut cells = Vec::new();
    for index in 0..count {
        let (column, row) = (next(width), next(height));
        let value = [1.0, 2.0, 7.0][index % 3];
        if values[row * width + column] == -9999.0 {
            values[row * width + column] = value;
            cells.push((column, row, value));
        }
    }
    (cells, values)
}

/// GDAL's `gdal_proximity` of the cells of `source` with these values, in the units of its coordinate system.
fn gdal_proximity(source: &Path, values: &str) -> Vec<f64> {
    let source = Dataset::open(source).unwrap();
    let size = source.raster_size();
    let driver = DriverManager::get_driver_by_name("MEM").unwrap();
    let mut made = (driver.create_with_band_type::<f32, _>("", size.0, size.1, 1)).unwrap();
    made.set_geo_transform(&source.geo_transform().unwrap())
        .unwrap();
    let options: gdal::cpl::CslStringList =
        [format!("VALUES={values}"), "DISTUNITS=GEO".to_owned()]
            .into_iter()
            .collect();
    let from = source.rasterband(1).unwrap();
    let to = made.rasterband(1).unwrap();
    // SAFETY: both bands belong to datasets that are open for the whole call, and the options outlive it.
    let result = unsafe {
        gdal_sys::GDALComputeProximity(
            from.c_rasterband(),
            to.c_rasterband(),
            options.as_ptr(),
            None,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(result, gdal_sys::CPLErr::CE_None);
    let band = made.rasterband(1).unwrap();
    band.read_as::<f64>((0, 0), size, size, None)
        .unwrap()
        .data()
        .to_vec()
}

fn to_cells(values: Vec<f64>, within: Option<f64>) -> DistanceToCells {
    DistanceToCells {
        band: 1,
        values,
        within,
        options: ConvertOptions::default(),
    }
}

#[test]
fn the_distance_to_cells_is_exact_and_never_more_than_gdal_proximity_finds_on_a_grid_in_metres() {
    let folder = tempfile::tempdir().unwrap();
    // Pixels of 2 m, in two parts across and two down.
    let (width, height) = (300, 270);
    let (cells, values) = scattered(width, height, 40);
    let source = folder.path().join("cells.tif");
    let transform = [500000.0, 2.0, 0.0, 4980000.0, 0.0, -2.0];
    grid(&source, 32633, transform, (width, height), values);
    let raster = Raster::open(&source).unwrap();
    let result = folder.path().join("distance.tif");
    let made = (raster.distance(&to_cells(Vec::new(), None), &result, &mut go_on())).unwrap();
    assert_eq!((made.width, made.height), (width, height));
    assert_eq!(made.found, cells.len() as u64);
    let (numbers, nodata, ours) = band_of(&result);
    assert_eq!(numbers, Numbers::Float32);
    assert!(nodata.unwrap().is_nan());
    let opened = Raster::open(&result).unwrap();
    assert_eq!(opened.position(), Some(transform));
    assert_eq!(opened.info().crs, raster.info().crs);
    // Nothing is left of the scratch file.
    let left: Vec<_> = (std::fs::read_dir(folder.path()).unwrap())
        .map(|it| it.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");

    // The nearest of all such cells, tried one by one.
    let nearest = |column: usize, row: usize, of: &[f32]| {
        (cells.iter())
            .filter(|cell| of.contains(&cell.2))
            .map(|&(x, y, _)| {
                (2.0 * (column as f64 - x as f64)).hypot(2.0 * (row as f64 - y as f64))
            })
            .fold(f64::INFINITY, f64::min)
    };
    for (at, value) in ours.iter().enumerate() {
        let expected = nearest(at % width, at / width, &[1.0, 2.0, 7.0]);
        assert!((value - expected).abs() < 1e-4, "{at}: {value} {expected}");
    }
    // GDAL's always measures to a cell, but not always to the nearest one.
    let theirs = gdal_proximity(&source, "1,2,7");
    let shorter = ours
        .iter()
        .zip(&theirs)
        .filter(|(one, other)| **one > **other + 1e-3)
        .count();
    assert_eq!(shorter, 0);
    let same = ours
        .iter()
        .zip(&theirs)
        .filter(|(one, other)| (**one - **other).abs() < 1e-3)
        .count();
    assert!(
        same as f64 > 0.99 * ours.len() as f64,
        "{same} of {}",
        ours.len()
    );

    // To some values, within a distance.
    let result = folder.path().join("within.tif");
    let made =
        (raster.distance(&to_cells(vec![2.0, 7.0], Some(30.0)), &result, &mut go_on())).unwrap();
    assert_eq!(
        made.found,
        cells.iter().filter(|it| it.2 != 1.0).count() as u64
    );
    let (_, _, within) = band_of(&result);
    let mut far = 0;
    for (at, value) in within.iter().enumerate() {
        let expected = nearest(at % width, at / width, &[2.0, 7.0]);
        match expected <= 30.0 {
            true => assert!((value - expected).abs() < 1e-4, "{at}: {value} {expected}"),
            false => {
                far += 1;
                assert!(value.is_nan(), "{at}: {value} {expected}");
            }
        }
    }
    assert!(far > 0);
}

#[test]
fn the_distance_to_cells_in_degrees_is_in_metres_each_row_by_its_own_latitude() {
    let folder = tempfile::tempdir().unwrap();
    // From 80 to 77 north, where a degree east is 30% longer at the south than at the north.
    let (width, height) = (60, 300);
    let (cells, values) = scattered(width, height, 6);
    let source = folder.path().join("degrees.tif");
    grid(
        &source,
        4326,
        [10.0, 0.01, 0.0, 80.0, 0.0, -0.01],
        (width, height),
        values,
    );
    let result = folder.path().join("distance.tif");
    (Raster::open(&source).unwrap())
        .distance(&to_cells(Vec::new(), None), &result, &mut go_on())
        .unwrap();
    let (_, _, ours) = band_of(&result);
    let degree = 6_371_008.8f64.to_radians();
    for (at, value) in ours.iter().enumerate() {
        let (column, row) = (at % width, at / width);
        let latitude = (80.0 - 0.01 * (row as f64 + 0.5)).to_radians();
        let expected = (cells.iter())
            .map(|&(x, y, _)| {
                let across = (column as f64 - x as f64) * 0.01 * degree * latitude.cos();
                let up = (row as f64 - y as f64) * 0.01 * degree;
                across.hypot(up)
            })
            .fold(f64::INFINITY, f64::min);
        // 32-bit fractions of tens of kilometres.
        assert!(
            (value - expected).abs() < 1e-6 * expected + 1e-3,
            "{at}: {value} {expected}"
        );
    }
}

fn to_features(within: Option<f64>, size: f64) -> DistanceToFeatures {
    DistanceToFeatures {
        within,
        options: ConvertOptions {
            pixel_size: Some(size),
            ..Default::default()
        },
    }
}

#[test]
fn the_distance_to_features_is_that_to_their_shapes_and_0_inside_polygons() {
    let folder = tempfile::tempdir().unwrap();
    let source = shapes(folder.path());
    let features = read(&source);
    let result = folder.path().join("distance.tif");
    let made = (features.distance(&to_features(None, 0.5), None, &result, &mut go_on())).unwrap();
    assert_eq!((made.width, made.height, made.found), (297, 257, 4));
    let (numbers, _, ours) = band_of(&result);
    assert_eq!(numbers, Numbers::Float32);
    let [west, _, _, north, _, _] = Raster::open(&result).unwrap().position().unwrap();

    let dataset = Dataset::open(&source).unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let shapes: Vec<geo::Geometry> = (layer.features())
        .map(|feature| geo::Geometry::try_from(feature.geometry().unwrap()).unwrap())
        .collect();
    use geo::{Distance, Euclidean};
    let mut inside = 0;
    for (at, value) in ours.iter().enumerate() {
        let (column, row) = (at % made.width, at / made.width);
        let middle = geo::Point::new(
            west + 0.5 * (column as f64 + 0.5),
            north - 0.5 * (row as f64 + 0.5),
        );
        let expected = (shapes.iter())
            .map(|shape| Euclidean.distance(&middle, shape))
            .fold(f64::INFINITY, f64::min);
        if expected == 0.0 {
            inside += 1;
        }
        assert!(
            (value - expected).abs() < 1e-4 + 1e-6 * expected,
            "{column}, {row}: {value} {expected}"
        );
    }
    assert!(inside > 1000, "{inside}");
    // In the hole, the distance is to its edge.
    let hole = ours
        [((north - 4980045.0) / 0.5) as usize * made.width + ((500050.25 - west) / 0.5) as usize];
    assert!(hole > 5.0 && hole < 15.0, "{hole}");

    // Within 10 m of the points alone: the grid reaches as far around them.
    let result = folder.path().join("within.tif");
    let how = to_features(Some(10.0), 1.0);
    let made = (features.distance(&how, Some(&[3]), &result, &mut go_on())).unwrap();
    assert_eq!(made.found, 1);
    // From 500020.3 to 500130.8 across and 4980000.6 to 4980120.2 up, rounded out to whole metres.
    assert_eq!((made.width, made.height), (111, 121));
    let outlook = features.distance_outlook(&how, Some(&[3])).unwrap();
    assert_eq!((outlook.width, outlook.height), (made.width, made.height));
    let (_, _, within) = band_of(&result);
    let numbers = within.iter().filter(|it| !it.is_nan()).count();
    // Three circles of 10 m, apart, on pixels of 1 m.
    let circles = 3.0 * std::f64::consts::PI * 100.0;
    assert!(
        (numbers as f64 - circles).abs() < 0.03 * circles,
        "{numbers} {circles}"
    );
    assert!(within.iter().all(|it| it.is_nan() || *it <= 10.0));
}

#[test]
fn the_distance_to_features_in_degrees_is_in_metres_each_row_by_its_own_latitude() {
    let folder = tempfile::tempdir().unwrap();
    let point = weighted_points(folder.path(), 4326, &[((20.00037, 70.00041), "1")]);
    let result = folder.path().join("degrees.tif");
    let made = (point.distance(
        &to_features(Some(500.0), 0.001),
        None,
        &result,
        &mut go_on(),
    ))
    .unwrap();
    let [west, across, _, north, _, up] = Raster::open(&result).unwrap().position().unwrap();
    // The grid reaches 500 m around the point: about 13 pixels of 0.001 degrees east and west, 5 north and south.
    assert!(made.width >= 27 && made.width <= 30, "{}", made.width);
    assert!(made.height >= 9 && made.height <= 12, "{}", made.height);
    let (_, _, ours) = band_of(&result);
    let degree = 6_371_008.8f64.to_radians();
    let mut measured = 0;
    for (at, value) in ours.iter().enumerate() {
        let (column, row) = (at % made.width, at / made.width);
        let (x, y) = (
            west + across * (column as f64 + 0.5),
            north + up * (row as f64 + 0.5),
        );
        let expected =
            ((x - 20.00037) * degree * y.to_radians().cos()).hypot((y - 70.00041) * degree);
        match expected <= 500.0 {
            true => {
                measured += 1;
                assert!(
                    (value - expected).abs() < 1e-3,
                    "{column}, {row}: {value} {expected}"
                );
            }
            false => assert!(value.is_nan(), "{column}, {row}: {value} {expected}"),
        }
    }
    assert!(measured > 50, "{measured}");
}

#[test]
fn distances_are_refused_without_what_they_need_and_a_stop_leaves_no_file() {
    let folder = tempfile::tempdir().unwrap();
    let (width, height) = (20, 10);
    let mut values = vec![-9999.0; width * height];
    values[45] = 3.0;
    let source = folder.path().join("cells.tif");
    grid(
        &source,
        32633,
        [500000.0, 1.0, 0.0, 4980000.0, 0.0, -1.0],
        (width, height),
        values,
    );
    let raster = Raster::open(&source).unwrap();
    let empty = folder.path().join("empty.tif");
    grid(
        &empty,
        32633,
        [500000.0, 1.0, 0.0, 4980000.0, 0.0, -1.0],
        (width, height),
        vec![-9999.0; width * height],
    );
    let result = folder.path().join("result.tif");
    let refused = |raster: &Raster, how: &DistanceToCells| {
        let error = raster.distance(how, &result, &mut go_on()).unwrap_err();
        assert!(!result.exists());
        error.to_string()
    };
    assert_eq!(
        refused(&raster, &to_cells(Vec::new(), Some(0.0))),
        "the distance within must be more than 0"
    );
    assert_eq!(
        refused(&raster, &to_cells(vec![f64::NAN], None)),
        "the values to measure to must be numbers"
    );
    assert_eq!(
        refused(&raster, &to_cells(vec![4.0], None)),
        "no cell of band 1 has one of the values"
    );
    assert_eq!(
        refused(&Raster::open(&empty).unwrap(), &to_cells(Vec::new(), None)),
        "no cell of band 1 has a value"
    );
    let other_band = DistanceToCells {
        band: 2,
        ..to_cells(Vec::new(), None)
    };
    assert_eq!(refused(&raster, &other_band), "there is no band 2");
    let mut stop = |_| ControlFlow::Break(());
    assert!(
        raster
            .distance(&to_cells(Vec::new(), None), &result, &mut stop)
            .is_err()
    );
    assert!(!result.exists());
    // Nothing is left of the scratch files.
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 2);

    let features = squares(folder.path(), ["1", "2", "4", "8"]);
    let refused = |how: &DistanceToFeatures, among: Option<&[usize]>| {
        let error = features
            .distance(how, among, &result, &mut go_on())
            .unwrap_err();
        assert!(!result.exists());
        error.to_string()
    };
    assert_eq!(
        refused(&to_features(Some(-1.0), 1.0), None),
        "the distance within must be more than 0"
    );
    assert_eq!(
        refused(&to_features(None, 1.0), Some(&[])),
        "there are no features to measure from"
    );
    let no_size = DistanceToFeatures {
        options: ConvertOptions::default(),
        ..to_features(None, 1.0)
    };
    assert_eq!(
        refused(&no_size, None),
        "the pixels need a size, or to be those of another file"
    );
    assert!(
        features
            .distance(&to_features(None, 1.0), None, &result, &mut stop)
            .is_err()
    );
    assert!(!result.exists());
}

#[test]
fn cells_are_found_by_the_values_that_the_file_can_only_come_near() {
    let folder = tempfile::tempdir().unwrap();
    let mut values = vec![-9999.0; 100];
    values[34] = 0.1;
    values[78] = 0.2;
    let singles = folder.path().join("singles.tif");
    let place = [500_000.0, 1.0, 0.0, 4_980_000.0, 0.0, -1.0];
    grid(&singles, 32633, place, (10, 10), values);
    // Whole numbers that stand for tenths: 3 is 0.30000000000000004.
    let scaled = folder.path().join("scaled.tif");
    let mut whole = [9_u8; 100];
    whole[34] = 3;
    test_files::write_numbers(&scaled, (10, 10), &whole);
    test_files::give_meaning(&scaled, 0.1, 0.0);
    for (file, value) in [(&singles, 0.1), (&scaled, 0.3)] {
        let raster = Raster::open(file).unwrap();
        let result = folder.path().join("distance.tif");
        let how = to_cells(vec![value], None);
        let made = raster.distance(&how, &result, &mut go_on());
        assert_eq!(made.unwrap().found, 1, "{value}");
        let (_, _, away) = band_of(&result);
        assert_eq!((away[34], away[37]), (0.0, 3.0));
        std::fs::remove_file(&result).unwrap();
    }
}

#[test]
fn what_lies_exactly_as_far_as_asked_is_within() {
    let folder = tempfile::tempdir().unwrap();
    // On the middle of a pixel, with pixels of 1 m around it to 3 m away.
    let source = layer(
        folder.path(),
        "point.geojson",
        Some(32633),
        &[(
            r#"{"type": "Point", "coordinates": [500003.5, 4980003.5]}"#,
            "{}",
        )],
    );
    let like = folder.path().join("like.tif");
    let cells = |side: f64| {
        let mut values = vec![-9999.0; 49];
        values[24] = 1.0;
        let place = [500_000.0, side, 0.0, 4_980_007.0, 0.0, -side];
        grid(&like, 32633, place, (7, 7), values);
        Raster::open(&like).unwrap()
    };
    let count = |file: &Path| {
        let (_, _, away) = band_of(file);
        away.iter().filter(|it| !it.is_nan()).count()
    };
    // Those within a circle of 3 pixels: 29 of 49, 4 of them at its very edge.
    let raster = cells(1.0);
    let result = folder.path().join("features.tif");
    let how = DistanceToFeatures {
        within: Some(3.0),
        options: ConvertOptions {
            like: Some(Like::of(&raster).unwrap()),
            ..Default::default()
        },
    };
    (read(&source).distance(&how, None, &result, &mut go_on())).unwrap();
    assert_eq!(count(&result), 29);
    // Of 0.1, three of which are a little more than 0.3.
    let raster = cells(0.1);
    let result = folder.path().join("cells.tif");
    let how = to_cells(Vec::new(), Some(0.3));
    raster.distance(&how, &result, &mut go_on()).unwrap();
    assert_eq!(count(&result), 29);
}
