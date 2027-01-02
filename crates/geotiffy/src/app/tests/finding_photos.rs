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
pub(super) fn give(window: &mut Window, by_place: bool, photos: &[&Path]) {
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

/// Drags on the large photo, from one place to another, each as fractions of it.
fn drag_on_photo(window: &mut Window, from: (f32, f32), to: (f32, f32)) {
    let photo = window.get_by_label("Photo to draw on").rect();
    let at = |(across, down): (f32, f32)| {
        photo.min + vec2(across * photo.width(), down * photo.height())
    };
    window.hover_at(at(from));
    window.step();
    window.drag_at(at(from));
    window.step();
    window.hover_at(at(from) + (at(to) - at(from)) * 0.5);
    window.run_steps(2);
    window.hover_at(at(to));
    window.run_steps(2);
    window.drop_at(at(to));
    window.run_steps(4);
}

#[test]
fn marks_are_drawn_on_the_large_photo_kept_beside_it_and_taken_back() {
    use geotiffy_core::{MarkColour, MarkKind, photo_marks};
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, 60.0, 40.0);
    let photo = folder.path().join("crack.jpg");
    test_files::write_photo(&photo, (640, 480), &[("EXIF_Model", "Model 5")], None);
    give(&mut window, false, &[&photo]);
    let copy = photo_folder(&file).join("crack.jpg");
    let before = fs::read(&copy).unwrap();
    click(&mut window, "Photo crack.jpg");
    wait(&mut window, "the large photo", is_quiet);
    window.run_steps(4);
    // Without a tool the photo takes no drag, and nothing is listed.
    assert!(window.query_by_label("Photo to draw on").is_none());
    assert!(window.query_by_label("Marks:").is_none());
    assert!(
        window
            .get_by_label("Undo on the photo")
            .accesskit_node()
            .is_disabled()
    );

    click(&mut window, "Arrow");
    window.get_by_label("Drag on the photo.");
    drag_on_photo(&mut window, (0.25, 0.75), (0.75, 0.5));
    let marks = photo_marks(&copy).unwrap();
    let [arrow] = &marks[..] else {
        panic!("{marks:?}");
    };
    assert_eq!(
        (arrow.kind, arrow.colour),
        (MarkKind::Arrow, MarkColour::Red)
    );
    let near = |one: (f64, f64), other: (f64, f64)| is_near(one, other, 0.01);
    assert!(
        near(arrow.from, (0.25, 0.75)) && near(arrow.to.unwrap(), (0.75, 0.5)),
        "{arrow:?}"
    );
    window.get_by_label("Mark 1: arrow");
    // The photo itself is as it was: the marks are in the file beside it.
    assert_eq!(fs::read(&copy).unwrap(), before);
    assert!(photo_folder(&file).join("crack.jpg.marks").is_file());
    // A click is no arrow.
    drag_on_photo(&mut window, (0.5, 0.2), (0.5, 0.2));
    assert_eq!(photo_marks(&copy).unwrap().len(), 1);

    // The tool stays for the next one, in the colour that is chosen by then.
    choose(&mut window, "Colour of the marks", "Yellow");
    click(&mut window, "Blur");
    window.get_by_label("Drag over what is to be hidden.");
    drag_on_photo(&mut window, (0.5, 0.0), (1.0, 0.25));
    click(&mut window, "Text");
    // Words first.
    drag_on_photo(&mut window, (0.1, 0.1), (0.1, 0.1));
    window.get_by_label("Type the words first.");
    assert_eq!(photo_marks(&copy).unwrap().len(), 2);
    write_in(&mut window, "Words on the photo", "A crack");
    drag_on_photo(&mut window, (0.1, 0.1), (0.1, 0.1));
    let marks = photo_marks(&copy).unwrap();
    let kinds: Vec<_> = marks.iter().map(|mark| mark.kind).collect();
    assert_eq!(kinds, [MarkKind::Arrow, MarkKind::Blur, MarkKind::Text]);
    assert_eq!(
        (marks[2].words.as_str(), marks[2].colour),
        ("A crack", MarkColour::Yellow)
    );
    assert!(near(marks[2].from, (0.1, 0.1)), "{:?}", marks[2]);
    assert!(near(marks[1].to.unwrap(), (1.0, 0.25)), "{:?}", marks[1]);

    // One is chosen in the list and taken away, and that is taken back.
    assert!(
        window
            .get_by_label("Take the mark away")
            .accesskit_node()
            .is_disabled()
    );
    click(&mut window, "Mark 2: blur");
    click(&mut window, "Take the mark away");
    let kinds = |copy: &Path| -> Vec<_> {
        photo_marks(copy)
            .unwrap()
            .iter()
            .map(|mark| mark.kind)
            .collect()
    };
    assert_eq!(kinds(&copy), [MarkKind::Arrow, MarkKind::Text]);
    assert!(window.query_by_label("Mark 3: text").is_none());
    click(&mut window, "Undo on the photo");
    assert_eq!(
        kinds(&copy),
        [MarkKind::Arrow, MarkKind::Blur, MarkKind::Text]
    );
    click(&mut window, "Undo on the photo");
    click(&mut window, "Undo on the photo");
    assert_eq!(kinds(&copy), [MarkKind::Arrow]);
    click(&mut window, "Undo on the photo");
    // Without marks, the file beside the photo is gone, and there is nothing more to take back.
    assert!(!photo_folder(&file).join("crack.jpg.marks").exists());
    assert!(
        window
            .get_by_label("Undo on the photo")
            .accesskit_node()
            .is_disabled()
    );
    assert!(window.query_by_label("Marks:").is_none());

    // A copy with the marks is a picture that says nothing of the camera, and never replaces a file unasked.
    click(&mut window, "Blur");
    drag_on_photo(&mut window, (0.0, 0.0), (0.5, 0.5));
    let sent = folder.path().join("sent");
    let context = window.ctx.clone();
    let chosen = sent.clone();
    (app(&mut window).findings).save_marked_photo(&context, copy.clone(), move || Ok(Some(chosen)));
    wait(&mut window, "the copy", is_quiet);
    window.run_steps(4);
    let sent = folder.path().join("sent.jpg");
    window.get_by_label(&format!("Saved {}.", sent.display()));
    let bytes = fs::read(&sent).unwrap();
    assert!(!bytes.windows(7).any(|it| it == b"Model 5"));
    assert!(
        fs::read(&copy)
            .unwrap()
            .windows(7)
            .any(|it| it == b"Model 5")
    );
    // The bright quarter of the photo is hidden in it: one colour, neither bright nor dark.
    let picture = geotiffy_core::photo_picture(&sent, 640).unwrap();
    let red = |x: usize, y: usize| picture.rgba[(y * 640 + x) * 4];
    assert!(
        red(100, 100) > 230 && red(100, 100) == red(150, 150),
        "{} {}",
        red(100, 100),
        red(150, 150)
    );
    fs::write(&sent, "mine").unwrap();
    let chosen = folder.path().join("sent");
    (app(&mut window).findings).save_marked_photo(&context, copy.clone(), move || Ok(Some(chosen)));
    wait(&mut window, "the copy", is_quiet);
    window.run_steps(4);
    window.get_by_label_contains("it exists already.");
    assert_eq!(fs::read(&sent).unwrap(), b"mine");

    // Marks that cannot be read are said, and a new mark takes their place.
    fs::write(photo_folder(&file).join("crack.jpg.marks"), "{").unwrap();
    click(&mut window, "Close the photo");
    assert!(
        window
            .query_by_label("Save a copy with the marks")
            .is_none()
    );
    click(&mut window, "Photo crack.jpg");
    wait(&mut window, "the large photo", is_quiet);
    window.run_steps(4);
    window.get_by_label_contains("it is damaged");
    click(&mut window, "Circle");
    choose(&mut window, "Colour of the marks", "Black");
    drag_on_photo(&mut window, (0.2, 0.2), (0.4, 0.4));
    assert_eq!(kinds(&copy), [MarkKind::Circle]);
    assert_eq!(photo_marks(&copy).unwrap()[0].colour, MarkColour::Black);
    assert!(window.query_by_label_contains("it is damaged").is_none());
}

#[test]
fn photos_that_are_offered_follow_their_finding_when_one_before_it_is_deleted() {
    let (folder, path) = hills();
    let mut window = open(&[&path]);
    let file = start(&mut window, folder.path());
    add_at(&mut window, -100.0, -50.0);
    let second = add_at(&mut window, 100.0, 50.0);
    let near = folder.path().join("near.jpg");
    photo_at(&near, (second.0 + 3.0, second.1 + 4.0));
    give(&mut window, true, &[&near]);
    window.get_by_label("5 m from finding 2");

    click_map(&mut window, -100.0, -50.0);
    window.run_steps(4);
    assert_eq!(app(&mut window).findings.chosen, Some(0));
    click(&mut window, "Delete");
    click(&mut window, "Delete it for good");
    wait(&mut window, "the rest", is_quiet);
    window.run_steps(4);
    // The finding it goes to has the first number now.
    window.get_by_label("5 m from finding 1");
    click(&mut window, "Add them");
    wait(&mut window, "the copies", is_quiet);
    window.run_steps(4);
    wait(&mut window, "the pictures of the photos", is_quiet);
    assert_eq!(photos_of(&file), [vec!["near.jpg".to_owned()]]);
    assert!(is_near(
        Findings::open(&file).unwrap().all()[0].place,
        second,
        0.05
    ));
}
