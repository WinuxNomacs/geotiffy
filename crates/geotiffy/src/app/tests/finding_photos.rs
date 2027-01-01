//! The photos of findings in the panel "Findings": added to the chosen finding, and those of a visit offered by their places.

use super::findings::{add_at, start};
use super::*;
use geotiffy_core::{Crs, Findings, convert_points, photo_folder};

fn hills() -> (TempDir, PathBuf) {
    file(|path| test_files::write_hills(path, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0)))
}

/// Degrees as EXIF writes them, with seconds to a few millimetres.
fn degrees(value: f64) -> String {
    let value = value.abs();
    let minutes = value.fract() * 60.0;
    format!(
        "({}) ({}) ({:.4})",
        value.trunc(),
        minutes.trunc(),
        minutes.fract() * 60.0
    )
}

/// Writes a photo that says it was taken at a place of the map, which is north of the equator and east of Greenwich.
fn photo_at(path: &Path, place: (f64, f64)) {
    let map = Crs::from_epsg(32631).unwrap();
    let wgs = Crs::from_epsg(4326).unwrap();
    let (longitude, latitude) = convert_points(&map, &wgs, &[place]).unwrap()[0].unwrap();
    let exif = [
        ("EXIF_GPSLatitude", degrees(latitude)),
        ("EXIF_GPSLatitudeRef", "N".to_owned()),
        ("EXIF_GPSLongitude", degrees(longitude)),
        ("EXIF_GPSLongitudeRef", "E".to_owned()),
        ("EXIF_GPSImgDirection", "(135)".to_owned()),
        ("EXIF_DateTimeOriginal", "2026:08:26 10:11:12".to_owned()),
    ];
    let exif: Vec<(&str, &str)> = exif.iter().map(|(name, value)| (*name, &**value)).collect();
    test_files::write_photo(path, (64, 48), &exif, None);
}

/// Gives the answer of the dialog that asks for photos, and waits for what comes of it.
fn give(window: &mut Window, by_place: bool, photos: &[&Path]) {
    let context = window.ctx.clone();
    let photos: Vec<PathBuf> = photos.iter().map(|photo| (*photo).to_owned()).collect();
    (app(window).findings).ask_for_photos(&context, by_place, move || Ok(photos));
    wait(window, "the photos", is_quiet);
    window.run_steps(4);
    wait(window, "the pictures of the photos", is_quiet);
    window.run_steps(4);
}

fn photos_of(file: &Path) -> Vec<Vec<String>> {
    let findings = Findings::open(file).unwrap();
    findings.all().iter().map(|it| it.photos.clone()).collect()
}

fn is_near(one: (f64, f64), other: (f64, f64), within: f64) -> bool {
    (one.0 - other.0).hypot(one.1 - other.1) <= within
}

#[test]
fn photos_go_to_the_chosen_finding_as_copies_and_one_is_seen_large_and_taken_away() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    let place = add_at(&mut window, 60.0, 40.0);
    window.get_by_label("Photos: none");
    let photo = folder.path().join("crack.jpg");
    photo_at(&photo, place);
    let text = folder.path().join("notes.txt");
    fs::write(&text, "no photo").unwrap();

    give(&mut window, false, &[&photo, &text]);
    assert_eq!(photos_of(&file), [["crack.jpg"]]);
    let copy = photo_folder(&file).join("crack.jpg");
    assert_eq!(fs::read(&copy).unwrap(), fs::read(&photo).unwrap());
    window.get_by_label("Photos: 1");
    // What is no photo is left out, and said.
    window.get_by_label_contains("Added 1 photo. Not added: ");
    window.get_by_label_contains("notes.txt");

    // Where it was taken is on the map, with where the camera looked.
    let map = Crs::from_epsg(32631).unwrap();
    let marks = app(&mut window).findings.photo_marks(Some(&map));
    let [(at, direction)] = marks[..] else {
        panic!("one mark: {marks:?}");
    };
    assert!(is_near(at, place, 0.05), "{at:?} {place:?}");
    assert_eq!(direction, Some(135.0));

    // A click on the small picture shows the photo large, in a window of its own.
    assert!(window.query_by_label("crack.jpg").is_none());
    click(&mut window, "Photo crack.jpg");
    wait(&mut window, "the large photo", is_quiet);
    window.run_steps(4);
    window.get_by_label("crack.jpg");
    assert!(window.query_by_label("Reading the photo…").is_none());

    // A copy that is gone is said, and not a reason to fail.
    fs::remove_file(&copy).unwrap();
    window.run_steps(4);
    window.get_by_label("crack.jpg (gone)");

    // Taken away from the finding, which is saved at once.
    click(&mut window, "Take the photo crack.jpg away");
    wait(&mut window, "the finding", is_quiet);
    assert_eq!(photos_of(&file), [Vec::<String>::new()]);
    window.get_by_label("Photos: none");
    // The original is as it was.
    assert!(photo.is_file());
}

#[test]
fn photos_of_a_visit_are_offered_to_the_nearest_finding_or_make_a_new_one() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    let first = add_at(&mut window, -100.0, -50.0);
    let second = add_at(&mut window, 100.0, 50.0);
    let at = |name: &str| folder.path().join(name);
    // Five metres from the first finding, far from both, and one that says no place.
    photo_at(&at("near.jpg"), (first.0 + 3.0, first.1 + 4.0));
    let far = (first.0 - 300.0, second.1 - 400.0);
    photo_at(&at("far.jpg"), far);
    test_files::write_photo(&at("plain.jpg"), (64, 48), &[], None);
    fs::write(at("notes.txt"), "no photo").unwrap();
    let all = [
        at("near.jpg"),
        at("far.jpg"),
        at("plain.jpg"),
        at("notes.txt"),
    ];
    let all: Vec<&Path> = all.iter().map(|it| it.as_path()).collect();

    // Nothing is added before the user has seen where each goes.
    give(&mut window, true, &all);
    window.get_by_label("4 photos");
    window.get_by_label("5 m from finding 1");
    window.get_by_label("It does not say where it was taken.");
    // Those that say a place are on the map while they are offered.
    let map = Crs::from_epsg(32631).unwrap();
    let marks = app(&mut window).findings.photo_marks(Some(&map));
    assert_eq!(marks.len(), 2, "{marks:?}");
    assert!(is_near(marks[1].0, far, 0.05), "{marks:?}");
    assert_eq!(photos_of(&file), [Vec::<String>::new(), Vec::new()]);
    assert!(!photo_folder(&file).exists());
    click(&mut window, "Give up");
    assert!(window.query_by_label("4 photos").is_none());
    assert_eq!(photos_of(&file).len(), 2);

    give(&mut window, true, &all);
    // The one without a place would go to the chosen finding, the second: it is left out here.
    choose(&mut window, "Where plain.jpg goes", "Left out");
    click(&mut window, "Add them");
    wait(&mut window, "the copies", is_quiet);
    window.run_steps(4);
    wait(&mut window, "the pictures of the photos", is_quiet);

    let kept = Findings::open(&file).unwrap();
    let photos: Vec<_> = kept.all().iter().map(|it| it.photos.clone()).collect();
    assert_eq!(photos, [vec!["near.jpg"], vec![], vec!["far.jpg"]]);
    let new = &kept.all()[2];
    assert_eq!(
        (new.title.as_str(), new.found.as_str()),
        ("far", "2026-08-26")
    );
    assert!(is_near(new.place, far, 0.05), "{:?} {far:?}", new.place);
    let mut copies = fs::read_dir(photo_folder(&file))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    copies.sort();
    assert_eq!(copies, ["far.jpg", "near.jpg"]);
    window.get_by_label("Added 2 photos, 1 of them as new findings.");
    assert_eq!(app(&mut window).findings.chosen, Some(2));
    window.get_by_label("Photo far.jpg");
}

#[test]
fn a_photo_without_a_place_goes_to_the_chosen_finding_when_it_is_not_left_out() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, -100.0, -50.0);
    add_at(&mut window, 100.0, 50.0);
    let plain = folder.path().join("plain.png");
    test_files::write_photo(&folder.path().join("plain.jpg"), (64, 48), &[], None);
    fs::rename(folder.path().join("plain.jpg"), &plain).unwrap();
    // A JPEG by what is in it, whatever its name says: copied under the name it has.
    give(&mut window, true, &[&plain]);
    click(&mut window, "Add them");
    wait(&mut window, "the copies", is_quiet);
    assert_eq!(photos_of(&file), [vec![], vec!["plain.png".to_owned()]]);
}
