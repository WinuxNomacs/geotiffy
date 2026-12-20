//! Indices of plants and water: the bands found by what files say about them, and the values of each index.

use std::ops::ControlFlow;

use geotiffy_core::{
    Candidate, Choice, Formula, Index, Named, Part, Raster, Sign, Task, Window, choose, compute,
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
