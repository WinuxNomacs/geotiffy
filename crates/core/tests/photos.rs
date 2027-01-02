//! Photos of findings: what they say about themselves, and their copies beside the file of findings.

use std::fs;
use std::path::{Path, PathBuf};

use geotiffy_core::{Crs, Finding, Findings, keep_photo, photo_facts, photo_folder};
use tempfile::TempDir;

fn folder() -> (TempDir, impl Fn(&str) -> PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    (folder, move |name: &str| path.join(name))
}

/// As a phone writes them: 10.5 degrees north and 20.25 degrees east, looking south-east.
const PHONE: [(&str, &str); 12] = [
    ("EXIF_GPSLatitude", "(10) (30) (0)"),
    ("EXIF_GPSLatitudeRef", "N"),
    ("EXIF_GPSLongitude", "(20) (15) (0)"),
    ("EXIF_GPSLongitudeRef", "E"),
    ("EXIF_GPSAltitude", "(12.5)"),
    ("EXIF_GPSAltitudeRef", "0x00"),
    ("EXIF_GPSImgDirection", "(135)"),
    ("EXIF_GPSImgDirectionRef", "T"),
    ("EXIF_DateTimeOriginal", "2026:08:26 10:11:12"),
    ("EXIF_Make", "Maker"),
    ("EXIF_Model", "Model 5"),
    ("EXIF_Orientation", "6"),
];

fn photo(path: &Path, exif: &[(&str, &str)]) {
    test_files::write_photo(path, (64, 48), exif, None);
}

fn error_of(photo: &Path) -> String {
    photo_facts(photo).unwrap_err().to_string()
}

#[test]
fn a_photo_says_where_and_when_it_was_taken_and_where_the_camera_looked() {
    let (_folder, at) = folder();
    photo(&at("phone.jpg"), &PHONE);
    let facts = photo_facts(&at("phone.jpg")).unwrap();
    let (longitude, latitude) = facts.place.unwrap();
    // Minutes are sixtieths: exact to what a fraction holds.
    assert!(
        (longitude - 20.25).abs() < 1e-9 && (latitude - 10.5).abs() < 1e-9,
        "{facts:?}"
    );
    assert_eq!(facts.height, Some(12.5));
    assert_eq!(facts.direction, Some(135.0));
    assert_eq!(facts.taken, "2026-08-26 10:11:12");
    assert_eq!(facts.camera, "Maker Model 5");
    assert_eq!(
        (facts.width, facts.height_in_pixels, facts.orientation),
        (64, 48, 6)
    );

    // South and west are below zero, and so is a height below the sea.
    let mut south = PHONE;
    south[1].1 = "S";
    south[3].1 = "W";
    south[5].1 = "0x01";
    photo(&at("south.jpg"), &south);
    let facts = photo_facts(&at("south.jpg")).unwrap();
    let (longitude, latitude) = facts.place.unwrap();
    assert!(
        (longitude + 20.25).abs() < 1e-9 && (latitude + 10.5).abs() < 1e-9,
        "{facts:?}"
    );
    assert_eq!(facts.height, Some(-12.5));
}

#[test]
fn a_photo_that_says_little_or_nonsense_has_no_place_and_is_still_a_photo() {
    let (_folder, at) = folder();
    photo(&at("bare.jpg"), &[]);
    let facts = photo_facts(&at("bare.jpg")).unwrap();
    assert_eq!(
        (facts.place, facts.height, facts.direction),
        (None, None, None)
    );
    assert_eq!(
        (
            facts.taken.as_str(),
            facts.camera.as_str(),
            facts.orientation
        ),
        ("", "", 1)
    );

    // A camera without a fix writes zeros, and nothing lies at 95 degrees north.
    let mut zeros = PHONE;
    zeros[0].1 = "(0) (0) (0)";
    zeros[2].1 = "(0) (0) (0)";
    photo(&at("zeros.jpg"), &zeros);
    assert_eq!(photo_facts(&at("zeros.jpg")).unwrap().place, None);
    let mut beyond = PHONE;
    beyond[0].1 = "(95) (0) (0)";
    beyond[6].1 = "(495)";
    beyond[8].1 = "some day";
    beyond[11].1 = "9";
    photo(&at("beyond.jpg"), &beyond);
    let facts = photo_facts(&at("beyond.jpg")).unwrap();
    assert_eq!(facts.place, None);
    // Around the compass once more.
    assert_eq!(facts.direction, Some(135.0));
    assert_eq!((facts.taken.as_str(), facts.orientation), ("", 1));
}

#[test]
fn a_drone_says_where_its_camera_looked_beside_the_picture() {
    let (_folder, at) = folder();
    let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:drone-dji="http://www.dji.com/drone-dji/1.0/" drone-dji:GimbalYawDegree="-45.50" drone-dji:GimbalPitchDegree="-90.00"/></rdf:RDF></x:xmpmeta>"#;
    test_files::write_photo(&at("drone.jpg"), (64, 48), &PHONE[..6], Some(xmp));
    let facts = photo_facts(&at("drone.jpg")).unwrap();
    assert_eq!(facts.direction, Some(314.5));
    assert!(facts.place.is_some());
}

#[test]
fn what_is_no_photo_is_refused_with_what_it_is() {
    let (_folder, at) = folder();
    test_files::write_bytes(&at("map.tif"), (8, 8, 1), (0.0, 8.0), 1.0, |_, _, _| 1);
    let error = error_of(&at("map.tif"));
    assert!(
        error.ends_with("is no photo: it is a GeoTIFF file, and photos are JPEG or PNG pictures"),
        "{error}"
    );
    fs::write(at("phone.HEIC"), b"ftypheic").unwrap();
    let error = error_of(&at("phone.HEIC"));
    assert!(
        error.ends_with("is a HEIC picture, which Geotiffy does not read: save it as a JPEG first"),
        "{error}"
    );
    fs::write(at("words.jpg"), b"not a picture").unwrap();
    let error = error_of(&at("words.jpg"));
    assert!(error.contains("words.jpg"), "{error}");
    let error = error_of(&at("gone.jpg"));
    assert!(error.contains("gone.jpg"), "{error}");
}

#[test]
fn photos_are_copied_beside_the_findings_once_and_never_over_another() {
    let (_folder, at) = folder();
    let file = at("site.gpkg");
    assert_eq!(photo_folder(&file), at("site-photos"));
    fs::create_dir(at("one")).unwrap();
    fs::create_dir(at("two")).unwrap();
    photo(&at("one").join("IMG_1.jpg"), &PHONE);
    // Another picture with the same name, as two cameras make them.
    photo(&at("two").join("IMG_1.jpg"), &[]);
    let original = fs::read(at("one").join("IMG_1.jpg")).unwrap();

    assert_eq!(
        keep_photo(&file, &at("one").join("IMG_1.jpg")).unwrap(),
        "IMG_1.jpg"
    );
    assert_eq!(
        fs::read(at("site-photos").join("IMG_1.jpg")).unwrap(),
        original
    );
    // Again: the same copy, and no second one.
    assert_eq!(
        keep_photo(&file, &at("one").join("IMG_1.jpg")).unwrap(),
        "IMG_1.jpg"
    );
    assert_eq!(
        keep_photo(&file, &at("two").join("IMG_1.jpg")).unwrap(),
        "IMG_1-2.jpg"
    );
    assert_eq!(
        keep_photo(&file, &at("two").join("IMG_1.jpg")).unwrap(),
        "IMG_1-2.jpg"
    );
    // One that lies in the folder already is itself.
    assert_eq!(
        keep_photo(&file, &at("site-photos").join("IMG_1-2.jpg")).unwrap(),
        "IMG_1-2.jpg"
    );
    let mut names: Vec<_> = fs::read_dir(at("site-photos"))
        .unwrap()
        .map(|it| it.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["IMG_1-2.jpg", "IMG_1.jpg"]);
    // The originals are as they were, with all they say.
    assert_eq!(fs::read(at("one").join("IMG_1.jpg")).unwrap(), original);
    assert_eq!(
        fs::read(at("site-photos").join("IMG_1.jpg")).unwrap(),
        original
    );

    // What is no picture is not copied.
    fs::write(at("words.jpg"), b"not a picture").unwrap();
    assert!(keep_photo(&file, &at("words.jpg")).is_err());
    assert!(!at("site-photos").join("words.jpg").exists());
}

#[test]
fn a_finding_takes_photos_and_gives_them_back_and_they_are_kept_in_the_file() {
    let (_folder, at) = folder();
    let file = at("site.gpkg");
    photo(&at("IMG_1.jpg"), &PHONE);
    photo(&at("IMG_2.jpg"), &[]);
    let mut findings = Findings::new(Some(Crs::from_epsg(4326).unwrap()));
    let finding = Finding {
        place: (20.25, 10.5),
        title: "A step".into(),
        ..Finding::default()
    };
    findings.add(finding).unwrap();
    assert_eq!(
        findings.add_photo(0, &file, &at("IMG_1.jpg")).unwrap(),
        "IMG_1.jpg"
    );
    assert_eq!(
        findings.add_photo(0, &file, &at("IMG_2.jpg")).unwrap(),
        "IMG_2.jpg"
    );
    // Twice is once.
    findings.add_photo(0, &file, &at("IMG_1.jpg")).unwrap();
    assert_eq!(findings.all()[0].photos, ["IMG_1.jpg", "IMG_2.jpg"]);
    findings.save(&file, false).unwrap();
    assert_eq!(
        Findings::open(&file).unwrap().all()[0].photos,
        ["IMG_1.jpg", "IMG_2.jpg"]
    );

    findings.remove_photo(0, "IMG_1.jpg").unwrap();
    assert_eq!(findings.all()[0].photos, ["IMG_2.jpg"]);
    // Its copy stays: it may be the only one by now.
    assert!(at("site-photos").join("IMG_1.jpg").exists());
    let error = findings
        .remove_photo(0, "IMG_1.jpg")
        .unwrap_err()
        .to_string();
    assert_eq!(error, "finding 1 has no photo \"IMG_1.jpg\"");
    let error = findings
        .add_photo(3, &file, &at("IMG_1.jpg"))
        .unwrap_err()
        .to_string();
    assert_eq!(error, "there is no finding 4: there is 1");
}

#[test]
fn the_finding_nearest_to_a_photo_is_found_with_how_far_it_is() {
    // UTM zone 31 north: the middle of the zone is at 3 degrees east, and the equator at 0 m north.
    let mut findings = Findings::new(Some(Crs::from_epsg(32631).unwrap()));
    assert_eq!(findings.nearest((3.0, 0.0)).unwrap(), None);
    for (title, place) in [
        ("Far", (500_300.0, 400.0)),
        ("Near", (500_000.0, 40.0)),
        ("Nearer", (500_000.0, 10.0)),
    ] {
        findings
            .add(Finding {
                place,
                title: title.into(),
                ..Finding::default()
            })
            .unwrap();
    }
    let (index, metres) = findings.nearest((3.0, 0.0)).unwrap().unwrap();
    assert_eq!(index, 2);
    // On the middle of the zone a metre of the map is 0.9996 of one on the ground, and the mean radius is not the ellipsoid: within 1 %.
    assert!((metres - 10.0).abs() < 0.1, "{metres}");
    // Without a coordinate system nothing is near.
    let mut nowhere = Findings::new(None);
    nowhere
        .add(Finding {
            place: (1.0, 2.0),
            title: "One".into(),
            ..Finding::default()
        })
        .unwrap();
    assert_eq!(nowhere.nearest((3.0, 0.0)).unwrap(), None);
}

#[test]
fn a_photo_is_shown_upright_and_no_larger_than_asked() {
    use geotiffy_core::photo_picture;
    let (_folder, at) = folder();
    // The top left quarter of what the camera stored is nearly white, and the rest is darker.
    let is_bright = |picture: &geotiffy_core::Picture, x: usize, y: usize| {
        let at = (y * picture.width + x) * 4;
        assert_eq!(picture.rgba[at + 3], 255);
        picture.rgba[at..at + 3].iter().all(|it| *it > 230)
    };
    // Where the bright quarter is seen, by the orientation that the camera wrote: left or right, and top or bottom.
    for (orientation, size, (right, bottom)) in [
        ("1", (64, 48), (false, false)),
        ("2", (64, 48), (true, false)),
        ("3", (64, 48), (true, true)),
        ("4", (64, 48), (false, true)),
        ("5", (48, 64), (false, false)),
        ("6", (48, 64), (true, false)),
        ("7", (48, 64), (true, true)),
        ("8", (48, 64), (false, true)),
    ] {
        let file = at(&format!("turned-{orientation}.jpg"));
        photo(&file, &[("EXIF_Orientation", orientation)]);
        let picture = photo_picture(&file, 64).unwrap();
        assert_eq!((picture.width, picture.height), size, "{orientation}");
        assert_eq!(picture.rgba.len(), size.0 * size.1 * 4);
        let corner = |right: bool, bottom: bool| {
            let x = if right { size.0 - 5 } else { 4 };
            let y = if bottom { size.1 - 5 } else { 4 };
            is_bright(&picture, x, y)
        };
        for (is_right, is_bottom) in [(false, false), (true, false), (false, true), (true, true)] {
            let expected = (is_right, is_bottom) == (right, bottom);
            assert_eq!(
                corner(is_right, is_bottom),
                expected,
                "{orientation}: {is_right} {is_bottom}"
            );
        }
    }
    // Half as long: the same picture, smaller. More than it has is what it has.
    let small = photo_picture(&at("turned-6.jpg"), 32).unwrap();
    assert_eq!((small.width, small.height), (24, 32));
    assert!(is_bright(&small, 20, 3) && !is_bright(&small, 3, 3));
    let all = photo_picture(&at("turned-1.jpg"), 100_000).unwrap();
    assert_eq!((all.width, all.height), (64, 48));
    assert!(photo_picture(&at("gone.jpg"), 64).is_err());
}

#[test]
fn a_png_of_few_colours_or_of_sixteen_bits_is_shown_in_its_colours() {
    use geotiffy_core::photo_picture;
    let (_folder, at) = folder();
    let ends = |picture: &geotiffy_core::Picture| {
        let pixel = |x: usize| <[u8; 4]>::try_from(&picture.rgba[x * 4..x * 4 + 4]).unwrap();
        (pixel(0), pixel(7))
    };
    // The numbers of a list of colours are no shades of grey.
    test_files::write_plain_png(&at("listed.png"), true);
    let listed = photo_picture(&at("listed.png"), 64).unwrap();
    assert_eq!(ends(&listed), ([200, 10, 20, 255], [10, 20, 200, 255]));
    // Sixteen bits are brought to eight, and not cut off at 255.
    test_files::write_plain_png(&at("deep.png"), false);
    let deep = photo_picture(&at("deep.png"), 64).unwrap();
    assert_eq!(ends(&deep), ([50, 50, 50, 255], [200, 200, 200, 255]));
}

#[test]
fn a_photo_that_says_it_has_more_pixels_than_any_camera_takes_is_refused() {
    let (_folder, at) = folder();
    test_files::write_plain_png(&at("huge.png"), false);
    test_files::claim_size(&at("huge.png"), 30_000, 30_000);
    let error = error_of(&at("huge.png"));
    assert!(
        error.ends_with(
            "huge.png says that it has 30000 x 30000 pixels, and a photo has 400 million at most"
        ),
        "{error}"
    );
}

#[test]
fn a_photo_named_as_the_marks_of_one_are_is_not_copied() {
    let (_folder, at) = folder();
    photo(&at("a.jpg.marks"), &[]);
    let error = keep_photo(&at("site.gpkg"), &at("a.jpg.marks"))
        .unwrap_err()
        .to_string();
    assert!(
        error.ends_with("a.jpg.marks has a name that ends in .marks, which is for what is drawn on a photo: give it another name"),
        "{error}"
    );
    assert!(!photo_folder(&at("site.gpkg")).join("a.jpg.marks").exists());
}
