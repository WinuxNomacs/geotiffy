//! Indices of plants and water: the bands found by what files say about them, and the values of each index.

use std::ops::ControlFlow;

use geotiffy_core::{
    Candidate, Choice, Formula, Index, Made, Named, Part, Raster, Read, Sign, Task, Window,
    check_reflectance, choose, compute, index_formula,
};
use test_files::{HEIGHT, Spectral, WIDTH, reflectance};

/// GDAL's colour interpretations.
const BLUE: i32 = 5;
const NEAR_INFRARED: i32 = 20;

/// Blue by its role, green by its wavelength, red by its name, red edge by its wavelength and near infrared by its role.
const BANDS: [Spectral; 5] = [
    Spectral {
        role: Some(BLUE),
        wavelength: None,
        name: None,
    },
    Spectral {
        role: None,
        wavelength: Some(0.56),
        name: None,
    },
    Spectral {
        role: None,
        wavelength: None,
        name: Some("Red"),
    },
    Spectral {
        role: None,
        wavelength: Some(0.717),
        name: None,
    },
    Spectral {
        role: Some(NEAR_INFRARED),
        wavelength: None,
        name: None,
    },
];

/// What each index is, worked out by hand from the values of its parts.
fn by_hand(index: Index, x: usize, y: usize) -> f64 {
    let value = |band| f64::from(reflectance(band, x, y));
    let (b, g, r, e, n) = (value(1), value(2), value(3), value(4), value(5));
    let ratio = |top: f64, bottom: f64| match bottom == 0.0 {
        true => f64::NAN,
        false => top / bottom,
    };
    match index {
        Index::Ndvi => ratio(n - r, n + r),
        Index::Ndre => ratio(n - e, n + e),
        Index::Ndwi => ratio(g - n, g + n),
        Index::Savi => ratio(1.5 * (n - r), n + r + 0.5),
        Index::Evi => ratio(2.5 * (n - r), n + 6.0 * r - 7.5 * b + 1.0),
        Index::Vari => ratio(g - r, g + r - b),
        Index::Exg => ratio(2.0 * g - r - b, r + g + b),
        Index::Gli => ratio(2.0 * g - r - b, 2.0 * g + r + b),
    }
}

#[test]
fn each_index_is_worked_out_from_the_bands_that_the_file_says_play_its_parts() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("spectral.tif");
    test_files::write_spectral(&path, &BANDS);
    let raster = Raster::open(&path).unwrap();
    let bands = &raster.info().bands;
    let said: Vec<_> = (bands.iter())
        .map(|band| (band.role.as_deref(), band.wavelength, band.name.as_deref()))
        .collect();
    assert_eq!(
        said,
        [
            (Some("Blue"), None, None),
            (None, Some(0.56), None),
            (None, None, Some("Red")),
            (None, Some(0.717), None),
            (Some("NIR"), None, None),
        ]
    );
    let candidates: Vec<Candidate> = (bands.iter())
        .map(|about| Candidate {
            about,
            file_name: Some("spectral"),
            is_alone: false,
            kept: None,
        })
        .collect();
    let named = [Named {
        name: "spectral",
        raster: &raster,
    }];
    for index in Index::ALL {
        let chosen = choose(index, &candidates);
        let band_of = |part: Part| {
            let found = chosen
                .iter()
                .find(|(it, _)| *it == part)
                .map(|(_, choice)| choice);
            match found {
                Some(Choice::Found(place, _)) => place + 1,
                other => panic!("{}: {part:?} is {other:?}", index.name()),
            }
        };
        for &part in index.parts() {
            let wanted = match part {
                Part::Blue => 1,
                Part::Green => 2,
                Part::Red => 3,
                Part::RedEdge => 4,
                Part::NearInfrared => 5,
            };
            assert_eq!(band_of(part), wanted, "{}: {part:?}", index.name());
        }
        let text = index.formula(|part| format!("\"spectral@{}\"", band_of(part)), 1.0);
        let task = Task::Calculate(Formula::parse(&text).unwrap());
        let result = folder.path().join(format!("{}.tif", index.word()));
        compute(&task, &named, &result, &Default::default(), &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap();
        let made = Raster::open(&result).unwrap();
        let whole = Window {
            x: 0,
            y: 0,
            width: WIDTH,
            height: HEIGHT,
        };
        let values = made.read(1, whole, WIDTH, HEIGHT).unwrap();
        let shown = test_files::visible(&result);
        for (place, (&value, is_shown)) in values.iter().zip(shown).enumerate() {
            let value = if is_shown { value } else { f64::NAN };
            let (x, y) = (place % WIDTH, place / WIDTH);
            let wanted = by_hand(index, x, y);
            let close = (value - wanted).abs() <= 1e-5 * wanted.abs().max(1.0);
            assert!(
                close || (value.is_nan() && wanted.is_nan()),
                "{} at {x}, {y}: {value} and not {wanted}",
                index.name()
            );
        }
    }

    // Each sign is used where it is the surest that a band gives.
    assert_eq!(
        choose(Index::Evi, &candidates),
        [
            (Part::NearInfrared, Choice::Found(4, Sign::Role)),
            (Part::Red, Choice::Found(2, Sign::Name)),
            (Part::Blue, Choice::Found(0, Sign::Role)),
        ]
    );
}

#[test]
fn indices_of_reflectance_refuse_bands_that_hold_none_until_the_factor_is_given() {
    let folder = tempfile::tempdir().unwrap();
    let spectral = folder.path().join("spectral.tif");
    test_files::write_spectral(&spectral, &BANDS);
    let satellite = folder.path().join("satellite.tif");
    // Blue, green, red and near infrared, with 1000 times the number of the band, and the column.
    test_files::write_satellite(&satellite);
    let (spectral, satellite) = (
        Raster::open(&spectral).unwrap(),
        Raster::open(&satellite).unwrap(),
    );
    let read = |raster, band| Read {
        name: "the file",
        raster,
        band,
    };
    for index in [Index::Savi, Index::Evi] {
        assert!(check_reflectance(index, &[read(&spectral, 5), read(&spectral, 3)], 1.0).is_ok());
        let refusal = check_reflectance(index, &[read(&satellite, 3), read(&satellite, 4)], 1.0)
            .unwrap_err()
            .to_string();
        assert!(
            refusal.contains("half the values of band 3 of the file lie above 3150"),
            "{refusal}"
        );
        assert!(check_reflectance(index, &[read(&satellite, 4)], 0.0001).is_ok());
        assert!(check_reflectance(index, &[read(&satellite, 4)], 0.0).is_err());
    }
    // A ratio is the same for any scale.
    assert!(check_reflectance(Index::Ndvi, &[read(&satellite, 4)], 1.0).is_ok());
}

#[test]
fn a_style_keeps_a_part_only_for_a_band_that_the_file_has() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("spectral.tif");
    test_files::write_spectral(&path, &BANDS);
    let raster = Raster::open(&path).unwrap();
    let mut style = raster.first_style().unwrap();
    style.parts.insert(Part::NearInfrared, 5);
    assert!(style.check(raster.info()).is_ok());
    style.parts.insert(Part::RedEdge, 6);
    let refusal = style.check(raster.info()).unwrap_err().to_string();
    assert_eq!(
        refusal,
        "the style says that band 6 is red edge, but the file does not have it"
    );
}

#[test]
fn the_formula_of_an_index_names_the_bands_given_found_or_kept_beside_the_files() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write_spectral(&at("drone.tif"), &BANDS);
    let plain = [Spectral::default()];
    test_files::write_spectral(&at("red.tif"), &plain);
    test_files::write_spectral(&at("near infrared.tif"), &plain);
    test_files::write_satellite(&at("satellite.tif"));
    let open = |names: &[&str]| -> Vec<(String, Raster)> {
        (names.iter())
            .map(|name| {
                (
                    name.to_string(),
                    Raster::open(at(&format!("{name}.tif"))).unwrap(),
                )
            })
            .collect()
    };
    let made = |files: &[(String, Raster)], index, given: &[(Part, &str)], reflectance| {
        let named: Vec<Named> = (files.iter())
            .map(|(name, raster)| Named { name, raster })
            .collect();
        index_formula(index, &named, given, reflectance).map_err(|error| error.to_string())
    };

    let drone = open(&["drone"]);
    assert_eq!(
        made(&drone, Index::Ndvi, &[], 1.0),
        Ok(Made {
            text: "(A@5 - A@3) / (A@5 + A@3)".into(),
            bands: vec![(Part::NearInfrared, 0, 5), (Part::Red, 0, 3)],
        })
    );
    // Files of one band say their part by their names.
    let apart = open(&["red", "near infrared"]);
    assert_eq!(
        made(&apart, Index::Ndvi, &[], 1.0).unwrap().text,
        "(B@1 - A@1) / (B@1 + A@1)"
    );
    // Given bands come first, in each way of naming them.
    for (given, text) in [
        ("4", "(A@4 - A@3) / (A@4 + A@3)"),
        ("A@4", "(A@4 - A@3) / (A@4 + A@3)"),
        ("\"drone\"@4", "(A@4 - A@3) / (A@4 + A@3)"),
        ("drone", "(A@1 - A@3) / (A@1 + A@3)"),
    ] {
        let found = made(&drone, Index::Ndvi, &[(Part::NearInfrared, given)], 1.0);
        assert_eq!(found.unwrap().text, text, "{given}");
    }
    for (given, refusal) in [
        (
            vec![(Part::NearInfrared, "9")],
            "\"9\" names no band of the files",
        ),
        (
            vec![(Part::NearInfrared, "B@1")],
            "\"B@1\" names no band of the files",
        ),
        (
            vec![(Part::NearInfrared, "4x")],
            "\"4x\" names no band of the files",
        ),
        (
            vec![(Part::NearInfrared, "elsewhere@1")],
            "names no band of the files",
        ),
        (vec![(Part::Blue, "1")], "NDVI reads no blue"),
        (
            vec![(Part::Red, "1"), (Part::Red, "2")],
            "red is given twice",
        ),
    ] {
        let found = made(&drone, Index::Ndvi, &given, 1.0).unwrap_err();
        assert!(found.contains(refusal), "{found}");
    }
    let twice = open(&["drone", "red"]);
    let found = made(&twice, Index::Ndvi, &[], 1.0).unwrap_err();
    assert_eq!(
        found,
        "band 3 of drone, band 1 of red all say that they are red: say which one is"
    );
    let found = made(&open(&["red"]), Index::Ndvi, &[], 1.0).unwrap_err();
    assert_eq!(
        found,
        "no band says that it is near infrared: say which one is"
    );

    // What a person chose, in the style beside the file, comes before what the file says.
    let mut style = drone[0].1.first_style().unwrap();
    style.parts.insert(Part::NearInfrared, 2);
    style
        .save(
            &Raster::open(at("drone.tif")).unwrap().style_file().unwrap(),
            &[],
            false,
        )
        .unwrap();
    let kept = open(&["drone"]);
    assert_eq!(
        made(&kept, Index::Ndvi, &[], 1.0).unwrap().text,
        "(A@2 - A@3) / (A@2 + A@3)"
    );

    // Whole numbers are no reflectance, until the factor makes them so.
    let satellite = open(&["satellite"]);
    let given = [(Part::NearInfrared, "4"), (Part::Red, "3")];
    let found = made(&satellite, Index::Savi, &given, 1.0).unwrap_err();
    assert!(found.contains("SAVI supposes reflectance"), "{found}");
    let text = made(&satellite, Index::Savi, &given, 0.0001).unwrap().text;
    assert_eq!(
        text,
        "1.5 * ((A@4 * 0.0001) - (A@3 * 0.0001)) / ((A@4 * 0.0001) + (A@3 * 0.0001) + 0.5)"
    );
    assert!(made(&satellite, Index::Ndvi, &given, 1.0).is_ok());
}
