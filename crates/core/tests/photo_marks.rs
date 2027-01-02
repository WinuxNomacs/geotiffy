//! What is drawn on photos of findings: kept beside the photo, put onto its pixels, and what hides cannot be undone.

use std::fs;
use std::path::PathBuf;

use geotiffy_core::{
    Block, Crs, Finding, Findings, FindingsReport, MOST_MARK_TEXT, MOST_MARKS, MarkColour,
    MarkKind, Photo, PhotoMark, Picture, Which, draw_marks, keep_marks, marked_picture, marks_file,
    photo_facts, photo_folder, photo_marks, photo_picture, save_marked,
};
use tempfile::TempDir;

fn folder() -> (TempDir, impl Fn(&str) -> PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    (folder, move |name: &str| path.join(name))
}

fn mark(kind: MarkKind, from: (f64, f64), to: (f64, f64), colour: MarkColour) -> PhotoMark {
    PhotoMark {
        kind,
        from,
        to: Some(to),
        words: String::new(),
        colour,
    }
}

fn words(text: &str, at: (f64, f64)) -> PhotoMark {
    PhotoMark {
        kind: MarkKind::Text,
        from: at,
        to: None,
        words: text.to_owned(),
        colour: MarkColour::White,
    }
}

fn blur(from: (f64, f64), to: (f64, f64)) -> PhotoMark {
    mark(MarkKind::Blur, from, to, MarkColour::Red)
}

/// A picture in which no two pixels next to each other are alike, so that anything left of it would show.
fn busy(width: usize, height: usize) -> Picture {
    let rgba = (0..width * height)
        .flat_map(|at| {
            let (x, y) = (at % width, at / width);
            let noise = (x * 7919 + y * 104_729 + x * y * 31) % 251;
            [
                noise as u8,
                (noise * 3 % 256) as u8,
                (255 - noise) as u8,
                255,
            ]
        })
        .collect();
    Picture {
        width,
        height,
        rgba,
    }
}

fn grey(width: usize, height: usize) -> Picture {
    Picture {
        width,
        height,
        rgba: [128, 128, 128, 255].repeat(width * height),
    }
}

fn pixel(picture: &Picture, x: usize, y: usize) -> [u8; 4] {
    let at = (y * picture.width + x) * 4;
    picture.rgba[at..at + 4].try_into().unwrap()
}

#[test]
fn marks_are_kept_beside_the_photo_which_stays_as_it_is_and_go_when_none_are_left() {
    let (_folder, at) = folder();
    let photo = at("crack.jpg");
    test_files::write_photo(&photo, (64, 48), &[], None);
    let before = fs::read(&photo).unwrap();
    assert_eq!(photo_marks(&photo).unwrap(), []);

    let drawn = [
        mark(MarkKind::Arrow, (0.1, 0.2), (0.5, 0.6), MarkColour::Yellow),
        words("  the\ncrack ", (0.3, 0.4)),
        // What reaches beyond the picture ends at its edge, and a blur has no colour of its own.
        mark(MarkKind::Blur, (-0.5, 0.25), (1.5, 2.0), MarkColour::Black),
    ];
    keep_marks(&photo, &drawn).unwrap();
    assert_eq!(marks_file(&photo), at("crack.jpg.marks"));
    assert!(at("crack.jpg.marks").is_file());
    assert_eq!(fs::read(&photo).unwrap(), before);
    let kept = photo_marks(&photo).unwrap();
    assert_eq!(kept[0], drawn[0]);
    assert_eq!(kept[1], words("the crack", (0.3, 0.4)));
    assert_eq!(kept[2], blur((0.0, 0.25), (1.0, 1.0)));
    // No unfinished file stays beside it.
    assert_eq!(fs::read_dir(at("")).unwrap().count(), 2);

    keep_marks(&photo, &kept[..1]).unwrap();
    assert_eq!(photo_marks(&photo).unwrap(), kept[..1]);
    keep_marks(&photo, &[]).unwrap();
    assert!(!at("crack.jpg.marks").exists());
    assert_eq!(photo_marks(&photo).unwrap(), []);
    keep_marks(&photo, &[]).unwrap();

    let error = keep_marks(&at("gone.jpg"), &kept).unwrap_err().to_string();
    assert!(error.contains("gone.jpg is not there"), "{error}");
    assert!(!at("gone.jpg.marks").exists());
}

#[test]
fn what_cannot_be_a_mark_is_refused_and_what_was_kept_stays() {
    let (_folder, at) = folder();
    let photo = at("crack.jpg");
    test_files::write_photo(&photo, (64, 48), &[], None);
    let good = [mark(
        MarkKind::Circle,
        (0.1, 0.1),
        (0.4, 0.4),
        MarkColour::Red,
    )];
    keep_marks(&photo, &good).unwrap();
    let mut arrow = mark(MarkKind::Arrow, (0.1, 0.1), (0.4, 0.4), MarkColour::Red);
    arrow.to = None;
    let long: String = "a".repeat(MOST_MARK_TEXT + 1);
    let many = vec![good[0].clone(); MOST_MARKS + 1];
    for (marks, reason) in [
        (
            vec![blur((f64::NAN, 0.0), (1.0, 1.0))],
            "the place of a mark is no number",
        ),
        (
            vec![blur((0.0, 0.0), (1.0, f64::INFINITY))],
            "the place of a mark is no number",
        ),
        (
            vec![words(" \n ", (0.5, 0.5))],
            "a text on a photo needs words",
        ),
        (
            vec![words(&long, (0.5, 0.5))],
            "a text on a photo has at most 200 characters",
        ),
        (vec![arrow], "an arrow on a photo needs two places"),
        (many, "a photo has at most 200 marks"),
    ] {
        let error = keep_marks(&photo, &marks).unwrap_err().to_string();
        assert!(error.ends_with(reason), "{error}");
        assert!(error.contains("cannot keep the marks"), "{error}");
        assert_eq!(photo_marks(&photo).unwrap(), good);
    }
    // As many as a photo can have, and text as long as it can be, are kept.
    let most = vec![words(&long[1..], (0.5, 0.5)); MOST_MARKS];
    keep_marks(&photo, &most).unwrap();
    assert_eq!(photo_marks(&photo).unwrap().len(), MOST_MARKS);
}

#[test]
fn a_file_of_marks_that_is_damaged_or_newer_is_said_to_be_so() {
    let (_folder, at) = folder();
    let photo = at("crack.jpg");
    test_files::write_photo(&photo, (64, 48), &[], None);
    let one = r#"{"kind":"arrow","from":[0.1,0.2],"to":[0.3,0.4],"colour":"black"}"#;
    for (text, reason) in [
        ("{\"version\":1,\"marks\":[".to_owned(), "it is damaged: "),
        ("not marks".to_owned(), "it is damaged: "),
        (
            format!(
                "{{\"version\":1,\"marks\":[{}]}}",
                one.replace("arrow", "star")
            ),
            "it is damaged: ",
        ),
        (
            format!(
                "{{\"version\":1,\"marks\":[{}]}}",
                one.replace("\"kind\"", "\"more\":1,\"kind\"")
            ),
            "it is damaged: ",
        ),
        (
            format!("{{\"version\":2,\"marks\":[{one}],\"new\":true}}"),
            "it was written by a newer Geotiffy than this one",
        ),
        (
            format!(
                "{{\"version\":1,\"marks\":[{}]}}",
                one.replace("\"to\":[0.3,0.4],", "")
            ),
            "an arrow on a photo needs two places",
        ),
        (
            format!(
                "{{\"version\":1,\"marks\":[{one}]}}{}",
                " ".repeat(1024 * 1024)
            ),
            "it is too large to be a file of marks",
        ),
    ] {
        fs::write(at("crack.jpg.marks"), text).unwrap();
        let error = photo_marks(&photo).unwrap_err().to_string();
        assert!(error.contains("cannot read the marks"), "{error}");
        assert!(error.contains("crack.jpg.marks: "), "{error}");
        assert!(error.contains(reason), "{reason}: {error}");
        // Nothing of the photo is shown without them: they may hide something.
        let error = marked_picture(&photo, 64).unwrap_err().to_string();
        assert!(error.contains(reason), "{reason}: {error}");
    }
    fs::write(
        at("crack.jpg.marks"),
        format!("{{\"version\":1,\"marks\":[{one}]}}"),
    )
    .unwrap();
    let marks = photo_marks(&photo).unwrap();
    assert_eq!(
        marks,
        [mark(
            MarkKind::Arrow,
            (0.1, 0.2),
            (0.3, 0.4),
            MarkColour::Black
        )]
    );
}

#[test]
fn what_is_hidden_cannot_be_worked_out_from_what_is_left() {
    let before = busy(400, 300);
    let mut picture = before.clone();
    // From 100 to 300 across and from 60 to 180 down: squares of 40 pixels, three down and five across.
    let hide = [blur((0.75, 0.6), (0.25, 0.2))];
    draw_marks(&mut picture, &hide, Which::Blurs);
    let mut colours = std::collections::HashSet::new();
    for y in 0..300 {
        for x in 0..400 {
            let is_inside = (100..300).contains(&x) && (60..180).contains(&y);
            match is_inside {
                true => {
                    colours.insert(pixel(&picture, x, y));
                    let corner = (100 + (x - 100) / 40 * 40, 60 + (y - 60) / 40 * 40);
                    assert_eq!(
                        pixel(&picture, x, y),
                        pixel(&picture, corner.0, corner.1),
                        "{x} {y}"
                    );
                }
                false => assert_eq!(pixel(&picture, x, y), pixel(&before, x, y), "{x} {y}"),
            }
        }
    }
    assert!(colours.len() <= 15, "{}", colours.len());
    assert!(colours.len() > 1);

    // The same pixels in another order within a square give the same square: only their mean is left.
    let mut shuffled = before.clone();
    // The first pixel of the first square, and one from its middle.
    let (one, other) = ((60 * 400 + 100) * 4, (80 * 400 + 120) * 4);
    for part in 0..4 {
        shuffled.rgba.swap(one + part, other + part);
    }
    assert_ne!(shuffled, before);
    draw_marks(&mut shuffled, &hide, Which::All);
    assert_eq!(shuffled, picture);

    // At another size of the same photo, the same part of it is hidden as coarsely.
    let mut small = busy(200, 150);
    draw_marks(&mut small, &hide, Which::All);
    assert_eq!(pixel(&small, 50, 30), pixel(&small, 69, 49));
    assert_ne!(pixel(&small, 50, 30), pixel(&small, 70, 30));

    // A blur too small to hide anything grows to one square, here of 10 pixels, around its middle.
    let mut dot = before.clone();
    draw_marks(&mut dot, &[blur((0.5, 0.5), (0.5, 0.5))], Which::All);
    let changed: Vec<(usize, usize)> = (0..300)
        .flat_map(|y| (0..400).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&dot, x, y) != pixel(&before, x, y))
        .collect();
    assert!(
        changed.len() > 90 && changed.len() <= 100,
        "{}",
        changed.len()
    );
    assert!(
        changed
            .iter()
            .all(|&(x, y)| (195..205).contains(&x) && (145..155).contains(&y))
    );
    assert_eq!(pixel(&dot, 195, 145), pixel(&dot, 204, 154));
    // At the very corner too.
    let mut corner = before.clone();
    draw_marks(&mut corner, &[blur((1.0, 1.0), (1.0, 1.0))], Which::All);
    assert_eq!(pixel(&corner, 390, 290), pixel(&corner, 399, 299));
    assert_eq!(pixel(&corner, 389, 290), pixel(&before, 389, 290));
}

#[test]
fn marks_are_drawn_in_their_colours_over_what_is_hidden_and_stay_inside_the_picture() {
    let is = |picture: &Picture, x: usize, y: usize, colour: MarkColour| {
        let [red, green, blue] = colour.rgb();
        assert_eq!(pixel(picture, x, y), [red, green, blue, 255], "{x} {y}");
    };
    let mut picture = grey(500, 250);
    let marks = [
        mark(MarkKind::Arrow, (0.1, 0.2), (0.5, 0.2), MarkColour::Red),
        // Drawn after the arrow, and still under it.
        blur((0.0, 0.0), (1.0, 0.5)),
        mark(MarkKind::Circle, (0.6, 0.5), (0.9, 0.9), MarkColour::Yellow),
    ];
    draw_marks(&mut picture, &marks, Which::All);
    // The shaft, and the head just before the tip, which is wider than the shaft.
    is(&picture, 150, 50, MarkColour::Red);
    is(&picture, 242, 50, MarkColour::Red);
    is(&picture, 242, 52, MarkColour::Red);
    assert_eq!(
        pixel(&picture, 150, 51),
        [0, 0, 0, 255],
        "the edge it is read against"
    );
    assert_eq!(pixel(&picture, 150, 60), [128, 128, 128, 255]);
    assert_eq!(
        pixel(&picture, 260, 50),
        [128, 128, 128, 255],
        "beyond the tip"
    );
    // The oval: its right, left, top and bottom, and nothing in its middle.
    for (x, y) in [(449, 175), (300, 175), (375, 125), (375, 224)] {
        is(&picture, x, y, MarkColour::Yellow);
    }
    assert_eq!(pixel(&picture, 375, 175), [128, 128, 128, 255]);

    // For a copy that leaves the computer, only what hides.
    let mut hidden = busy(500, 250);
    let before = hidden.clone();
    draw_marks(&mut hidden, &marks, Which::Blurs);
    assert_eq!(pixel(&hidden, 150, 50), pixel(&hidden, 151, 51));
    assert_eq!(hidden.rgba[500 * 125 * 4..], before.rgba[500 * 125 * 4..]);

    // Text begins where it was put, in its colour with a dark edge.
    let count = |picture: &Picture,
                 colour: [u8; 4],
                 columns: std::ops::Range<usize>,
                 rows: std::ops::Range<usize>| {
        rows.flat_map(|y| columns.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(picture, x, y) == colour)
            .count()
    };
    let white = [255, 255, 255, 255];
    let mut written = grey(500, 250);
    draw_marks(&mut written, &[words("Crack", (0.2, 0.4))], Which::All);
    assert!(count(&written, white, 100..200, 100..125) > 20);
    let dark = (100..125)
        .flat_map(|y| (100..200).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&written, x, y)[0] < 90)
        .count();
    assert!(dark > 20, "{dark}");
    assert_eq!(count(&written, white, 0..98, 0..250), 0);
    assert_eq!(count(&written, white, 0..500, 0..98), 0);
    assert_eq!(count(&written, white, 0..500, 130..250), 0);
    // Put at the right edge, it begins further left, and at the bottom further up: all of it is seen.
    let mut pushed = grey(500, 250);
    draw_marks(&mut pushed, &[words("Crack", (1.0, 1.0))], Which::All);
    assert!(count(&pushed, white, 400..500, 220..250) > 20);
    assert_eq!(count(&pushed, white, 497..500, 0..250), 0);
    assert_eq!(count(&pushed, white, 0..500, 247..250), 0);
    // The longest text there can be goes on in lines below, so that all of it is seen.
    let mut long = grey(500, 250);
    let most = "Wide words ".repeat(19);
    draw_marks(
        &mut long,
        &[words(&most[..MOST_MARK_TEXT], (0.5, 0.5))],
        Which::All,
    );
    assert!(count(&long, white, 0..250, 125..150) > 20);
    assert!(count(&long, white, 250..500, 125..150) > 20);
    assert!(count(&long, white, 0..500, 170..250) > 20, "no lines below");
    assert_eq!(count(&long, white, 0..500, 0..120), 0);
    assert_eq!(count(&long, white, 0..500, 247..250), 0);
    assert_eq!(
        count(&long, white, 0..2, 0..250) + count(&long, white, 498..500, 0..250),
        0
    );

    // Marks on a picture of nothing, and of one pixel, do no harm.
    let mut none = Picture {
        width: 0,
        height: 0,
        rgba: Vec::new(),
    };
    draw_marks(&mut none, &marks, Which::All);
    let mut one = grey(1, 1);
    draw_marks(&mut one, &marks, Which::All);
    draw_marks(&mut one, &[words("Crack", (0.0, 0.0))], Which::All);
}

#[test]
fn a_photo_that_lies_on_its_side_is_marked_as_it_is_seen() {
    let (_folder, at) = folder();
    let photo = at("turned.jpg");
    // Stored 640 wide and 480 high, and seen upright 480 wide and 640 high.
    test_files::write_photo(&photo, (640, 480), &[("EXIF_Orientation", "6")], None);
    let plain = photo_picture(&photo, 640).unwrap();
    keep_marks(
        &photo,
        &[mark(
            MarkKind::Arrow,
            (0.25, 0.75),
            (0.75, 0.75),
            MarkColour::Red,
        )],
    )
    .unwrap();
    let marked = marked_picture(&photo, 640).unwrap();
    assert_eq!((marked.width, marked.height), (480, 640));
    let [red, green, blue, _] = pixel(&marked, 200, 480);
    assert!(red > green + 50 && red > blue + 50, "{red} {green} {blue}");
    assert_eq!(pixel(&marked, 200, 160), pixel(&plain, 200, 160));
    assert_eq!(pixel(&marked, 100, 480), pixel(&plain, 100, 480));
    // Smaller, the arrow is at the same part of the picture.
    let small = marked_picture(&photo, 160).unwrap();
    assert_eq!((small.width, small.height), (120, 160));
    let [red, green, blue, _] = pixel(&small, 50, 120);
    assert!(red > green + 50 && red > blue + 50, "{red} {green} {blue}");
}

#[test]
fn a_marked_photo_is_saved_as_a_picture_that_says_nothing_of_where_it_was_taken() {
    let (_folder, at) = folder();
    let photo = at("crack.jpg");
    let exif = [
        ("EXIF_GPSLatitude", "(10) (30) (0)"),
        ("EXIF_GPSLatitudeRef", "N"),
        ("EXIF_GPSLongitude", "(20) (15) (0)"),
        ("EXIF_GPSLongitudeRef", "E"),
        ("EXIF_DateTimeOriginal", "2026:08:26 10:11:12"),
        ("EXIF_Make", "Maker"),
    ];
    test_files::write_photo(&photo, (640, 480), &exif, None);
    assert!(photo_facts(&photo).unwrap().place.is_some());
    keep_marks(
        &photo,
        &[
            blur((0.0, 0.0), (0.5, 0.5)),
            mark(MarkKind::Arrow, (0.25, 0.75), (0.75, 0.75), MarkColour::Red),
        ],
    )
    .unwrap();
    for name in ["sent.jpg", "sent.PNG"] {
        let sent = at(name);
        save_marked(&photo, &sent, 320, false).unwrap();
        let facts = photo_facts(&sent).unwrap();
        assert_eq!((facts.width, facts.height_in_pixels), (320, 240), "{name}");
        assert_eq!(
            (facts.place, facts.taken.as_str(), facts.camera.as_str()),
            (None, "", ""),
            "{name}"
        );
        let bytes = fs::read(&sent).unwrap();
        assert!(!bytes.windows(4).any(|it| it == b"Exif"), "{name}");
        assert_eq!(
            bytes.starts_with(b"\x89PNG"),
            name.ends_with("PNG"),
            "{name}"
        );
        let picture = photo_picture(&sent, 320).unwrap();
        let [red, green, blue, _] = pixel(&picture, 100, 180);
        assert!(
            red > green + 50 && red > blue + 50,
            "{name}: {red} {green} {blue}"
        );

        let error = save_marked(&photo, &sent, 320, false)
            .unwrap_err()
            .to_string();
        assert!(error.ends_with("it exists already"), "{error}");
        save_marked(&photo, &sent, 160, true).unwrap();
        assert_eq!(photo_facts(&sent).unwrap().width, 160);
    }
    // Never over the photo itself, nor over its marks.
    let before = fs::read(&photo).unwrap();
    let error = save_marked(&photo, &photo, 320, true)
        .unwrap_err()
        .to_string();
    assert!(error.ends_with("it is the file being read"), "{error}");
    assert_eq!(fs::read(&photo).unwrap(), before);
    assert!(save_marked(&photo, &marks_file(&photo), 320, true).is_err());
    assert_eq!(photo_marks(&photo).unwrap().len(), 2);
}

#[test]
fn the_report_shows_a_photo_with_what_is_drawn_on_it() {
    let (_folder, at) = folder();
    test_files::write_photo(&at("crack.jpg"), (640, 480), &[], None);
    let file = at("site.gpkg");
    let mut findings = Findings::new(Some(Crs::from_epsg(32631).unwrap()));
    findings
        .add(Finding {
            place: (500_000.0, 4_982_800.0),
            title: "Crack".into(),
            ..Finding::default()
        })
        .unwrap();
    findings.save(&file, false).unwrap();
    findings.add_photo(0, &file, &at("crack.jpg")).unwrap();
    findings.save(&file, true).unwrap();
    let copy = photo_folder(&file).join("crack.jpg");
    keep_marks(
        &copy,
        &[mark(
            MarkKind::Arrow,
            (0.25, 0.75),
            (0.75, 0.75),
            MarkColour::Red,
        )],
    )
    .unwrap();

    let report = (findings.report(&FindingsReport {
        file: Some(&file),
        ..FindingsReport::default()
    }))
    .unwrap();
    fn photos(blocks: &[Block]) -> Vec<&Photo> {
        blocks
            .iter()
            .flat_map(|block| match block {
                Block::Photo(photo) => vec![photo],
                Block::Together(blocks) => photos(blocks),
                Block::Beside(left, right) => [photos(left), photos(right)].concat(),
                _ => Vec::new(),
            })
            .collect()
    }
    let [photo] = photos(&report.blocks)[..] else {
        panic!("no photo");
    };
    fs::write(at("from-report.jpg"), &photo.jpeg).unwrap();
    let picture = photo_picture(&at("from-report.jpg"), 640).unwrap();
    let (x, y) = (picture.width * 2 / 5, picture.height * 3 / 4);
    let [red, green, blue, _] = pixel(&picture, x, y);
    assert!(red > green + 50 && red > blue + 50, "{red} {green} {blue}");

    // Marks that cannot be read may hide something: the photo is not shown, and the report says why.
    fs::write(marks_file(&copy), "{").unwrap();
    let report = (findings.report(&FindingsReport {
        file: Some(&file),
        ..FindingsReport::default()
    }))
    .unwrap();
    assert!(photos(&report.blocks).is_empty());
    let html = report.html().unwrap();
    assert!(
        html.contains("The photo crack.jpg is not shown: cannot read the marks"),
        "{html}"
    );
}

#[test]
fn a_box_that_is_a_pixel_more_than_whole_squares_leaves_no_pixel_as_it_was() {
    let before = busy(400, 300);
    let mut picture = before.clone();
    // From 100 to 171 across and from 90 to 111 down: squares of 10 pixels, and one pixel more each way.
    let hide = [blur((0.2501, 0.3001), (0.4274, 0.3699))];
    draw_marks(&mut picture, &hide, Which::Blurs);
    for y in 90..111 {
        for x in 100..171 {
            // No square is a strip one pixel wide or high: each pixel has its colour beside it, and above or below it.
            let same = |other_x: usize, other_y: usize| {
                (100..171).contains(&other_x)
                    && (90..111).contains(&other_y)
                    && pixel(&picture, other_x, other_y) == pixel(&picture, x, y)
            };
            assert!(same(x - 1, y) || same(x + 1, y), "{x} {y}");
            assert!(same(x, y - 1) || same(x, y + 1), "{x} {y}");
        }
    }
    assert_ne!(pixel(&picture, 170, 110), pixel(&before, 170, 110));
}

/// Windows knows a file by more than one name. Whatever leads to a photo leads to its marks, which can hide something.
#[cfg(windows)]
#[test]
fn the_marks_of_a_photo_are_found_by_any_name_that_leads_to_it() {
    let (_folder, at) = folder();
    test_files::write_photo(&at("Face.jpg"), (64, 48), &[], None);
    let hide = [blur((0.2, 0.2), (0.6, 0.6))];
    keep_marks(&at("Face.jpg"), &hide).unwrap();
    for name in ["Face.jpg", "FACE.JPG", "Face.jpg."] {
        assert_eq!(photo_marks(&at(name)).unwrap().len(), 1, "{name}");
    }
}
