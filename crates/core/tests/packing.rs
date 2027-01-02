//! A map packed to share: the project and everything it is made of, in a folder or a zip that opens anywhere.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Area, Crs, Finding, Findings, ItemContent, LayerContent, PackReport, Packing, Page, PageItem,
    Paper, PerPage, PictureItem, Project, ProjectLayer, ProjectLayout, Raster, Service, Style,
    VectorStyle, Web, keep_photo, photo_folder,
};
use geotiffy_core::{
    MarkColour, MarkKind, PhotoMark, keep_marks, marks_file, photo_facts, photo_marks,
    photo_picture,
};
use tempfile::TempDir;

const UTM: u32 = 32631;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn raster_layer(name: &str, file: &Path) -> ProjectLayer {
    ProjectLayer {
        name: name.into(),
        is_visible: true,
        opacity: 1.0,
        content: LayerContent::File {
            style: Raster::open(file).unwrap().first_style().unwrap(),
            file: file.to_owned(),
            layer: None,
            tiles: None,
        },
        shade: None,
        scales: Default::default(),
        heights_from: None,
    }
}

fn vector_layer(name: &str, file: &Path) -> ProjectLayer {
    ProjectLayer {
        name: name.into(),
        is_visible: true,
        opacity: 1.0,
        content: LayerContent::Vector {
            file: file.to_owned(),
            style: VectorStyle::nth(0),
            assumed: None,
            table: None,
            layer: None,
        },
        shade: None,
        scales: Default::default(),
        heights_from: None,
    }
}

fn map_of(layers: Vec<ProjectLayer>) -> Project {
    Project {
        crs: Some(Crs::from_epsg(UTM).unwrap()),
        view: Some(Area {
            west: 500_000.0,
            south: 4_982_000.0,
            east: 501_000.0,
            north: 4_983_000.0,
        }),
        layers,
        scene: None,
        arranged: Default::default(),
        views: Default::default(),
    }
}

/// Hills with overviews and a style beside them, and a field as a Shapefile, in one folder.
fn site(folder: &Path) -> Project {
    let hills = folder.join("hills.tif");
    test_files::write_hills(&hills, UTM, (500_000.0, 4_983_000.0), (2.0, -2.0));
    test_files::build_overviews(&hills, "AVERAGE", &[2, 4], true);
    let style = Raster::open(&hills).unwrap().first_style().unwrap();
    style
        .save(&Style::beside(&hills), &[&hills], false)
        .unwrap();
    let field = folder.join("field.shp");
    let outline = [
        (500_100.0, 4_982_900.0),
        (500_400.0, 4_982_900.0),
        (500_400.0, 4_982_600.0),
        (500_100.0, 4_982_900.0),
    ];
    test_files::write_shapefile(&field, &[&outline], Some(UTM));
    map_of(vec![
        vector_layer("Field", &field),
        raster_layer("Hills", &hills),
    ])
}

/// Every file below a folder, by its name from there with forward slashes, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    fn walk(folder: &Path, from: &Path, names: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, from, names);
            } else {
                let name = path.strip_prefix(from).unwrap().to_string_lossy();
                names.push(name.replace('\\', "/"));
            }
        }
    }
    let mut names = Vec::new();
    walk(folder, folder, &mut names);
    names.sort();
    names
}

fn drawn(project: &Project) -> Vec<u8> {
    let picture = (project.draw(200, &Web::new(None), &[], &mut go_on)).unwrap();
    assert_eq!(picture.notes, [] as [String; 0]);
    picture.drawing.picture.rgba
}

#[test]
fn a_pack_holds_all_that_a_map_is_made_of_and_opens_where_it_lies() {
    let from = tempfile::tempdir().unwrap();
    let project = site(from.path());
    let before: Vec<(String, Vec<u8>)> = (names_in(from.path()).into_iter())
        .map(|name| (name.clone(), fs::read(from.path().join(name)).unwrap()))
        .collect();
    let packing = project.packing().unwrap();
    assert_eq!(packing.notes(), [] as [String; 0]);
    assert!(!packing.has_findings());
    let sum: u64 = before.iter().map(|(_, bytes)| bytes.len() as u64).sum();
    assert_eq!(packing.bytes(), sum);

    let to = tempfile::tempdir().unwrap();
    let pack = to.path().join("To share");
    let packed = packing.save(&pack, None, false, &mut go_on).unwrap();
    assert_eq!(packed.project, "To share.geotiffy");
    assert!(!packed.is_zip);
    assert_eq!(packed.report, None);
    let mut expected: Vec<String> = (before.iter())
        .map(|(name, _)| format!("files/{name}"))
        .collect();
    expected.insert(0, "To share.geotiffy".into());
    assert_eq!(names_in(&pack), expected);
    assert!(
        expected.contains(&"files/hills.tif.ovr".to_owned()),
        "{expected:?}"
    );
    assert!(
        expected.contains(&"files/field.dbf".to_owned()),
        "{expected:?}"
    );
    assert_eq!(packed.files, expected.len());
    // Nothing unfinished lies about.
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 1);

    // Every file went as it is, and those it was made from are as they were.
    for (name, bytes) in &before {
        assert_eq!(
            &fs::read(pack.join("files").join(name)).unwrap(),
            bytes,
            "{name}"
        );
        assert_eq!(&fs::read(from.path().join(name)).unwrap(), bytes, "{name}");
    }
    let changed = |file: &Path| fs::metadata(file).unwrap().modified().unwrap();
    assert_eq!(
        changed(&pack.join("files/hills.tif")),
        changed(&from.path().join("hills.tif"))
    );

    // The project names nothing of where it came from, and is the same map.
    let file = pack.join("To share.geotiffy");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""file": "files/hills.tif""#), "{text}");
    assert!(text.contains(r#""file": "files/field.shp""#), "{text}");
    let folder_name = from.path().file_name().unwrap().to_string_lossy();
    assert!(!text.contains(&*folder_name), "{text}");
    let opened = Project::load(&file).unwrap();
    let picture = drawn(&project);
    assert!(picture.chunks(4).any(|pixel| pixel != [0, 0, 0, 0]));

    // Also when it has been moved, and what it was made from is gone.
    let moved = to.path().join("elsewhere");
    fs::rename(&pack, &moved).unwrap();
    drop(opened);
    drop(from);
    let opened = Project::load(&moved.join("To share.geotiffy")).unwrap();
    assert!(opened.files().all(|file| file.starts_with(&moved)));
    assert_eq!(drawn(&opened), picture);
}

#[test]
fn files_of_the_same_name_in_two_folders_are_both_in_the_pack() {
    let from = tempfile::tempdir().unwrap();
    let (north, south) = (from.path().join("north"), from.path().join("south"));
    for (folder, corner) in [(&north, 4_983_000.0), (&south, 4_982_000.0)] {
        fs::create_dir(folder).unwrap();
        let file = folder.join("Hills.tif");
        test_files::write_hills(&file, UTM, (500_000.0, corner), (2.0, -2.0));
        test_files::build_overviews(&file, "AVERAGE", &[2], true);
    }
    // On Windows and macOS the same file, elsewhere another of the same name in small letters.
    let small = north.join("hills.tif");
    if !small.exists() {
        fs::copy(north.join("Hills.tif"), &small).unwrap();
    }
    let project = map_of(vec![
        raster_layer("North", &north.join("Hills.tif")),
        raster_layer("South", &south.join("Hills.tif")),
        raster_layer("North again", &north.join("Hills.tif")),
        raster_layer("Small", &small),
    ]);
    let to = tempfile::tempdir().unwrap();
    let pack = to.path().join("pack");
    (project.packing().unwrap())
        .save(&pack, None, false, &mut go_on)
        .unwrap();
    let names = names_in(&pack);
    let has = |name: &str| names.iter().any(|it| it == name);
    assert!(
        has("files/Hills.tif") && has("files/Hills.tif.ovr"),
        "{names:?}"
    );
    assert!(
        has("files/2/Hills.tif") && has("files/2/Hills.tif.ovr"),
        "{names:?}"
    );
    let opened = Project::load(&pack.join("pack.geotiffy")).unwrap();
    let files: Vec<&Path> = opened.layers.iter().filter_map(|it| it.file()).collect();
    assert_eq!(files[0], pack.join("files").join("Hills.tif"));
    assert_eq!(files[1], pack.join("files").join("2").join("Hills.tif"));
    assert_eq!(files[2], files[0]);
    let same = |one: &Path, other: &Path| fs::read(one).unwrap() == fs::read(other).unwrap();
    assert!(same(files[0], &north.join("Hills.tif")));
    assert!(same(files[1], &south.join("Hills.tif")));
    assert!(same(files[3], &small));
    // No two names of the pack differ only in their capitals: it is opened where those are one.
    let mut lower: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    lower.dedup();
    assert_eq!(lower.len(), names.len(), "{names:?}");
}

#[test]
fn a_pack_is_never_written_over_what_is_there() {
    let from = tempfile::tempdir().unwrap();
    let project = site(from.path());
    let packing = project.packing().unwrap();
    let to = tempfile::tempdir().unwrap();

    let filled = to.path().join("filled");
    fs::create_dir(&filled).unwrap();
    fs::write(filled.join("mine.txt"), "mine").unwrap();
    let error = (packing.save(&filled, None, true, &mut go_on)).unwrap_err();
    assert!(
        error.to_string().ends_with(
            "this folder holds files already, and a folder is never replaced: name another one"
        ),
        "{error}"
    );
    assert_eq!(names_in(&filled), ["mine.txt"]);

    let empty = to.path().join("empty");
    fs::create_dir(&empty).unwrap();
    packing.save(&empty, None, false, &mut go_on).unwrap();
    assert!(empty.join("empty.geotiffy").is_file());

    let zip = to.path().join("site.zip");
    fs::write(&zip, "mine").unwrap();
    let error = (packing.save(&zip, None, false, &mut go_on)).unwrap_err();
    assert!(error.to_string().ends_with("it exists already"), "{error}");
    assert_eq!(fs::read(&zip).unwrap(), b"mine");
    packing.save(&zip, None, true, &mut go_on).unwrap();
    assert!(fs::read(&zip).unwrap().starts_with(b"PK\x03\x04"));

    // Never over one of its own files.
    let hills = from.path().join("hills.tif");
    let mut project = project.clone();
    let as_zip = from.path().join("hills.zip");
    fs::rename(&hills, &as_zip).unwrap();
    project.layers[1] = raster_layer("Hills", &as_zip);
    let bytes = fs::read(&as_zip).unwrap();
    let error = (project.packing().unwrap())
        .save(&as_zip, None, true, &mut go_on)
        .unwrap_err();
    assert!(error.to_string().contains("cannot pack to"), "{error}");
    assert_eq!(fs::read(&as_zip).unwrap(), bytes);
}

#[test]
fn a_pack_that_is_stopped_leaves_nothing_behind() {
    let from = tempfile::tempdir().unwrap();
    let project = site(from.path());
    let packing = project.packing().unwrap();
    let to = tempfile::tempdir().unwrap();
    for name in ["pack", "pack.zip"] {
        let mut heard = Vec::new();
        let mut stop_late = |done: f64| {
            heard.push(done);
            match done < 0.5 {
                true => ControlFlow::Continue(()),
                false => ControlFlow::Break(()),
            }
        };
        let error = (packing.save(&to.path().join(name), None, false, &mut stop_late)).unwrap_err();
        assert!(error.is_cancelled(), "{error}");
        assert!(heard.len() > 1 && heard.is_sorted(), "{heard:?}");
        assert_eq!(fs::read_dir(to.path()).unwrap().count(), 0, "{name}");
    }
    let mut heard = Vec::new();
    let mut hear = |done: f64| {
        heard.push(done);
        ControlFlow::Continue(())
    };
    (packing.save(&to.path().join("pack"), None, false, &mut hear)).unwrap();
    assert_eq!(heard.last(), Some(&1.0), "{heard:?}");
}

#[test]
fn a_layer_whose_file_is_gone_is_named_and_nothing_is_packed() {
    let from = tempfile::tempdir().unwrap();
    let mut project = site(from.path());
    project.layers[1] = raster_layer("Hills", &from.path().join("hills.tif"));
    fs::remove_file(from.path().join("hills.tif")).unwrap();
    let error = project.packing().unwrap_err().to_string();
    assert!(
        error.starts_with("the layer Hills: cannot read "),
        "{error}"
    );
}

#[test]
fn a_folder_of_tiles_goes_as_a_folder_with_what_is_named_after_it() {
    let from = tempfile::tempdir().unwrap();
    let tiles = from.path().join("tiles");
    fs::create_dir(&tiles).unwrap();
    for (name, east) in [("a.tif", 500_000.0), ("b.tif", 502_048.0)] {
        test_files::write_hills(&tiles.join(name), UTM, (east, 4_983_000.0), (2.0, -2.0));
    }
    fs::write(tiles.join("notes.txt"), "not a tile").unwrap();
    let whole = Raster::open(&tiles).unwrap();
    let style = whole.first_style().unwrap();
    style.save(&Style::beside(&tiles), &[], false).unwrap();
    let mut layer = raster_layer("Tiles", &tiles);
    let mut some = layer.clone();
    some.name = "One of them".into();
    let LayerContent::File { tiles: named, .. } = &mut some.content else {
        panic!()
    };
    *named = Some(vec![tiles.join("a.tif")]);
    layer.opacity = 0.5;
    let widths = [
        whole.info().width,
        Raster::open(tiles.join("a.tif")).unwrap().info().width,
    ];
    assert!(widths[0] > widths[1]);
    drop(whole);
    for (layers, expected) in [
        (vec![layer.clone()], vec!["a.tif", "b.tif"]),
        (vec![some], vec!["a.tif"]),
    ] {
        let project = map_of(layers);
        let to = tempfile::tempdir().unwrap();
        let pack = to.path().join("pack");
        (project.packing().unwrap())
            .save(&pack, None, false, &mut go_on)
            .unwrap();
        let mut names: Vec<String> = (expected.iter())
            .map(|name| format!("files/tiles/{name}"))
            .collect();
        let style_name = Style::beside(Path::new("tiles"));
        names.push(format!("files/{}", style_name.display()));
        names.push("pack.geotiffy".into());
        names.sort();
        assert_eq!(names_in(&pack), names);
        let opened = Project::load(&pack.join("pack.geotiffy")).unwrap();
        let LayerContent::File { file, tiles, .. } = &opened.layers[0].content else {
            panic!()
        };
        assert_eq!(file, &pack.join("files").join("tiles"));
        let inside: Option<Vec<PathBuf>> = (expected.len() == 1).then(|| vec![file.join("a.tif")]);
        assert_eq!(tiles, &inside);
        assert_eq!(
            Raster::open(file).unwrap().info().width,
            widths[2 - expected.len()]
        );
    }
}

/// A made-up place and camera.
const PHONE: [(&str, &str); 6] = [
    ("EXIF_GPSLatitude", "(10) (30) (0)"),
    ("EXIF_GPSLatitudeRef", "N"),
    ("EXIF_GPSLongitude", "(20) (15) (0)"),
    ("EXIF_GPSLongitudeRef", "E"),
    ("EXIF_Make", "Maker"),
    ("EXIF_Model", "Model 5"),
];

/// The site with two findings, one with two photos of which one is gone, and a layout with a picture.
fn site_with_findings(from: &TempDir) -> (Project, PathBuf) {
    let mut project = site(from.path());
    let file = from.path().join("found.gpkg");
    let mut findings = Findings::new(Some(Crs::from_epsg(UTM).unwrap()));
    let at = |title: &str, east: f64| Finding {
        place: (500_000.0 + east, 4_982_800.0),
        title: title.to_owned(),
        ..Finding::default()
    };
    findings.add(at("Step", 100.0)).unwrap();
    findings.add(at("Crack", 300.0)).unwrap();
    findings.save(&file, false).unwrap();
    let camera = from.path().join("camera");
    fs::create_dir(&camera).unwrap();
    for name in ["step.jpg", "lost.jpg", "unused.jpg"] {
        test_files::write_photo(&camera.join(name), (64, 48), &PHONE, None);
        let kept = keep_photo(&file, &camera.join(name)).unwrap();
        if name != "unused.jpg" {
            findings.add_photo(0, &file, &camera.join(name)).unwrap();
            assert_eq!(kept, name);
        }
    }
    findings.save(&file, true).unwrap();
    fs::remove_file(photo_folder(&file).join("lost.jpg")).unwrap();
    project.arranged.findings = Some(file.clone());

    let logo = camera.join("logo.png");
    fs::write(&logo, test_files::png(40, 20, |_, _| [255, 0, 0])).unwrap();
    project.arranged.layouts.push(ProjectLayout {
        name: "Page".into(),
        page: Page {
            paper: Paper::Own {
                width: 254.0,
                height: 127.0,
            },
            landscape: false,
            margin: 10.0,
        },
        atlas: None,
        items: vec![PageItem {
            x: 10.0,
            y: 10.0,
            width: 40.0,
            height: 20.0,
            frame: None,
            background: None,
            content: ItemContent::Picture(PictureItem { file: logo }),
        }],
    });
    (project, file)
}

#[test]
fn findings_go_with_their_photos_as_they_are_and_a_report_when_asked() {
    let from = tempfile::tempdir().unwrap();
    let (project, file) = site_with_findings(&from);
    let packing = project.packing().unwrap();
    assert!(packing.has_findings());
    assert_eq!(packing.photos(), 1);
    assert_eq!(
        packing.notes(),
        [
            "1 photo goes as it is, with what it says of its place, its time and the camera",
            "1 photo of the findings is gone",
        ]
    );
    let to = tempfile::tempdir().unwrap();
    let pack = to.path().join("site");
    let hills = Raster::open(from.path().join("hills.tif")).unwrap();
    let report = PackReport {
        title: "The <site>",
        per_page: PerPage::One,
        under: Some(&hills),
    };
    let mut heard = Vec::new();
    let mut hear = |done: f64| {
        heard.push(done);
        ControlFlow::Continue(())
    };
    let packed = (packing.save(&pack, Some(&report), false, &mut hear)).unwrap();
    assert_eq!(heard.last(), Some(&1.0), "{heard:?}");
    let names = (
        "site-report.html".to_owned(),
        "site-findings.csv".to_owned(),
    );
    assert_eq!(packed.report, Some(names));
    let names = names_in(&pack);
    for name in [
        "findings/found.gpkg",
        "findings/found-photos/step.jpg",
        "pictures/logo.png",
        "site-findings.csv",
        "site-report.html",
        "site.geotiffy",
    ] {
        assert!(names.iter().any(|it| it == name), "{name} in {names:?}");
    }
    // Neither the photo that no finding names, nor the one that is gone.
    assert_eq!(
        names.iter().filter(|it| it.contains("-photos/")).count(),
        1,
        "{names:?}"
    );
    assert_eq!(packed.files, names.len());
    let photo = "found-photos/step.jpg";
    assert_eq!(
        fs::read(pack.join("findings").join(photo)).unwrap(),
        fs::read(from.path().join(photo)).unwrap()
    );

    let opened = Project::load(&pack.join("site.geotiffy")).unwrap();
    let there = opened.arranged.findings.clone().unwrap();
    assert_eq!(there, pack.join("findings").join("found.gpkg"));
    assert_eq!(
        Findings::open(&there).unwrap(),
        Findings::open(&file).unwrap()
    );
    let ItemContent::Picture(picture) = &opened.arranged.layouts[0].items[0].content else {
        panic!()
    };
    assert_eq!(picture.file, pack.join("pictures").join("logo.png"));

    let html = fs::read_to_string(pack.join("site-report.html")).unwrap();
    assert!(
        html.contains("<h1>The &lt;site&gt;</h1>"),
        "{}",
        &html[..2000]
    );
    assert!(html.contains("Step") && html.contains("Crack"));
    assert!(!html.contains("Model 5"));
    let csv = fs::read_to_string(pack.join("site-findings.csv")).unwrap();
    assert_eq!(csv.lines().count(), 3, "{csv}");

    // In a zip too, and without the report unless it is asked for.
    let zip = to.path().join("site.zip");
    let packed = packing.save(&zip, None, false, &mut go_on).unwrap();
    assert!(packed.is_zip);
    assert_eq!(packed.report, None);
    assert_eq!(packed.files, names.len() - 2);
    assert!(fs::metadata(&zip).unwrap().len() > packing.bytes());
}

#[test]
fn a_report_of_a_map_without_findings_is_refused() {
    let from = tempfile::tempdir().unwrap();
    let project = site(from.path());
    let to = tempfile::tempdir().unwrap();
    let error = (project.packing().unwrap())
        .save(
            &to.path().join("pack"),
            Some(&PackReport::default()),
            false,
            &mut go_on,
        )
        .unwrap_err();
    assert!(
        error
            .to_string()
            .ends_with("the map has no findings to report"),
        "{error}"
    );
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 0);
}

#[test]
fn what_is_not_in_a_pack_is_said() {
    let from = tempfile::tempdir().unwrap();
    let mut project = site(from.path());
    let service = |key: Option<&str>, name: &str| ProjectLayer {
        content: LayerContent::Basemap(Service {
            key: key.map(str::to_owned),
            name: name.into(),
            url: "https://tiles.example/{z}/{x}/{y}.png".into(),
            finest_level: 19,
            credit: "Example".into(),
            link: None,
            terms: None,
        }),
        ..raster_layer(name, &from.path().join("hills.tif"))
    };
    project.layers.push(service(Some("streets"), "Streets"));
    project.layers.push(service(None, "Our own"));

    // A virtual raster of a file in another folder.
    let far = from.path().join("far");
    fs::create_dir(&far).unwrap();
    fs::rename(from.path().join("hills.tif"), far.join("hills.tif")).unwrap();
    fs::remove_file(from.path().join("hills.tif.ovr")).unwrap();
    let virtual_raster = from.path().join("all.vrt");
    let style = Raster::open(far.join("hills.tif"))
        .unwrap()
        .first_style()
        .unwrap();
    let size = Raster::open(far.join("hills.tif")).unwrap().info().width;
    let text = format!(
        r#"<VRTDataset rasterXSize="{size}" rasterYSize="{size}"><VRTRasterBand dataType="Float32" band="1"><SimpleSource>
        <SourceFilename relativeToVRT="1">far/hills.tif</SourceFilename><SourceBand>1</SourceBand></SimpleSource></VRTRasterBand></VRTDataset>"#
    );
    fs::write(&virtual_raster, text).unwrap();
    project.layers[1] = raster_layer("Hills", &far.join("hills.tif"));
    let LayerContent::File { file, .. } = &mut project.layers[1].content else {
        panic!()
    };
    *file = virtual_raster;
    project.layers[1].name = "Virtual".into();
    drop(style);

    let packing = project.packing().unwrap();
    assert_eq!(
        packing.notes(),
        [
            "Streets is drawn from the internet, also where the pack is opened",
            "Our own is a service that was added on this computer: it is not drawn elsewhere until it is added there",
            "Virtual names files in other folders, which are not in the pack",
        ]
    );
    let names: Vec<&str> = packing.files().iter().map(|it| it.name.as_str()).collect();
    assert!(names.contains(&"files/all.vrt"), "{names:?}");
    assert!(
        !names.iter().any(|name| name.contains("hills.tif")),
        "{names:?}"
    );
}

#[test]
fn the_space_that_is_free_is_told_where_the_pack_would_lie() {
    let to = tempfile::tempdir().unwrap();
    let free = Packing::free_space(&to.path().join("pack")).unwrap();
    assert!(free > 0);
    assert_eq!(
        Packing::free_space(&to.path().join("none").join("pack")),
        None
    );
}

#[test]
fn a_photo_with_something_hidden_leaves_with_that_in_its_pixels_and_says_little() {
    let from = tempfile::tempdir().unwrap();
    let (project, file) = site_with_findings(&from);
    let photos = photo_folder(&file);
    // A second photo, which lies on its side and says all that a phone says, for the other finding.
    let taken = from.path().join("camera").join("crack.jpg");
    let mut phone = PHONE.to_vec();
    phone.extend([
        ("EXIF_GPSLatitudeRef", "S"),
        ("EXIF_GPSImgDirection", "(135)"),
        ("EXIF_GPSImgDirectionRef", "T"),
        ("EXIF_DateTimeOriginal", "2026:08:26 10:11:12"),
        ("EXIF_Orientation", "6"),
    ]);
    test_files::write_photo(&taken, (640, 480), &phone, None);
    let mut findings = Findings::open(&file).unwrap();
    findings.add_photo(1, &file, &taken).unwrap();
    findings.save(&file, true).unwrap();
    let mark = |kind: MarkKind, from: (f64, f64), to: (f64, f64)| PhotoMark {
        kind,
        from,
        to: Some(to),
        words: String::new(),
        colour: MarkColour::Red,
    };
    // Upright it is 480 wide and 640 high, with its bright quarter at the top right. What is hidden lies across its edge.
    let arrow = mark(MarkKind::Arrow, (0.25, 0.75), (0.75, 0.75));
    let hide = mark(MarkKind::Blur, (0.25, 0.0), (0.75, 0.75));
    keep_marks(&photos.join("crack.jpg"), &[arrow.clone(), hide]).unwrap();
    // What is only drawn on hides nothing: that photo goes as it is, with its marks.
    keep_marks(&photos.join("step.jpg"), std::slice::from_ref(&arrow)).unwrap();

    let packing = project.packing().unwrap();
    assert_eq!(packing.photos(), 2);
    assert_eq!(
        packing.notes(),
        [
            "1 photo goes with what is hidden in its pixels, and says only its place, its direction and its time",
            "1 photo goes as it is, with what it says of its place, its time and the camera",
            "1 photo of the findings is gone",
        ]
    );
    let to = tempfile::tempdir().unwrap();
    let pack = to.path().join("site");
    let mut heard = Vec::new();
    let mut hear = |done: f64| {
        heard.push(done);
        ControlFlow::Continue(())
    };
    let packed = packing.save(&pack, None, false, &mut hear).unwrap();
    assert_eq!(heard.last(), Some(&1.0), "{heard:?}");
    let names = names_in(&pack);
    assert_eq!(packed.files, names.len(), "{names:?}");
    let size = |name: &String| fs::metadata(pack.join(name)).unwrap().len();
    assert_eq!(
        packed.bytes,
        names.iter().map(size).sum::<u64>() - size(&"site.geotiffy".to_owned())
    );
    let there = pack.join("findings").join("found-photos");
    for name in ["step.jpg", "step.jpg.marks"] {
        assert_eq!(
            fs::read(there.join(name)).unwrap(),
            fs::read(photos.join(name)).unwrap(),
            "{name}"
        );
    }

    let sent = there.join("crack.jpg");
    assert_ne!(
        fs::read(&sent).unwrap(),
        fs::read(photos.join("crack.jpg")).unwrap()
    );
    // Upright, so that it needs no turning, and it says where, in which direction and when, and not with what.
    let (facts, before) = (
        photo_facts(&sent).unwrap(),
        photo_facts(&photos.join("crack.jpg")).unwrap(),
    );
    assert_eq!(
        (facts.width, facts.height_in_pixels, facts.orientation),
        (480, 640, 1)
    );
    let (place, was) = (facts.place.unwrap(), before.place.unwrap());
    assert_eq!(was, (20.25, -10.5));
    // A tenth of a second of arc, which is about three metres... and far less is lost: a millionth of a degree.
    assert!(
        (place.0 - was.0).abs() < 1e-6 && (place.1 - was.1).abs() < 1e-6,
        "{place:?}"
    );
    assert_eq!(facts.direction, Some(135.0));
    assert_eq!(facts.taken, "2026-08-26 10:11:12");
    assert_eq!(
        (before.camera.as_str(), facts.camera.as_str()),
        ("Maker Model 5", "")
    );
    assert_eq!(facts.height, None);
    let bytes = fs::read(&sent).unwrap();
    assert!(!bytes.windows(5).any(|it| it == b"Maker"));
    // What was hidden is one colour now, between the bright and the dark that it covered, and the rest is as it was.
    let picture = photo_picture(&sent, 640).unwrap();
    let pixel = |x: usize, y: usize| picture.rgba[(y * 480 + x) * 4];
    // Squares of 80 pixels: those across the edge, from 200 to 280, are neither bright nor dark any more.
    let across = [
        pixel(210, 100),
        pixel(270, 100),
        pixel(239, 310),
        pixel(241, 250),
    ];
    assert!((120..190).contains(&across[0]), "{across:?}");
    assert!(
        across.iter().all(|it| it.abs_diff(across[0]) < 8),
        "{across:?}"
    );
    assert!(pixel(420, 100) > 230 && pixel(420, 400) < 90 && pixel(100, 100) < 90);
    // The arrow is not in its pixels: it stays a mark that can be changed, in the file beside it.
    assert!(pixel(200, 480) < 90, "{}", pixel(200, 480));
    assert_eq!(photo_marks(&sent).unwrap(), std::slice::from_ref(&arrow));

    // The photo beside the findings is as it was, with both its marks.
    assert_eq!(photo_marks(&photos.join("crack.jpg")).unwrap().len(), 2);
    assert_eq!(photo_facts(&photos.join("crack.jpg")).unwrap(), before);

    // In a zip, the same: the photo that hides something is not in it as it was.
    let zip = to.path().join("site.zip");
    let zipped = packing.save(&zip, None, false, &mut go_on).unwrap();
    assert_eq!(zipped.files, packed.files);
    let bytes = fs::read(&zip).unwrap();
    let holds = |part: &[u8]| bytes.windows(part.len()).any(|it| it == part);
    assert!(holds(&fs::read(photos.join("step.jpg")).unwrap()));
    assert!(!holds(&fs::read(photos.join("crack.jpg")).unwrap()));
    assert!(holds(&fs::read(&sent).unwrap()[..2000]));
    assert!(holds(b"site/findings/found-photos/crack.jpg.marks"));
    assert!(!holds(b"\"blur\""));

    // Only a blur: no file of marks goes along. And marks that cannot be read may hide something, so nothing is packed.
    keep_marks(
        &photos.join("crack.jpg"),
        &[mark(MarkKind::Blur, (0.0, 0.0), (1.0, 1.0))],
    )
    .unwrap();
    let only = to.path().join("only");
    (project.packing().unwrap())
        .save(&only, None, false, &mut go_on)
        .unwrap();
    assert!(!only.join("findings/found-photos/crack.jpg.marks").exists());
    assert!(only.join("findings/found-photos/crack.jpg").is_file());
    fs::write(marks_file(&photos.join("crack.jpg")), "{").unwrap();
    let error = project.packing().unwrap_err().to_string();
    assert!(
        error.starts_with("the findings: cannot read the marks"),
        "{error}"
    );
    assert!(error.contains("crack.jpg.marks: it is damaged"), "{error}");
}

#[test]
fn only_what_is_kept_for_a_file_goes_along_and_not_all_that_begins_with_its_name() {
    let from = tempfile::tempdir().unwrap();
    let mut project = site(from.path());
    // A copy, notes and a document named after the raster are not of the map.
    for name in [
        "hills.tif.bak",
        "hills.tif.notes.txt",
        "hills.tif.contract.docx",
    ] {
        fs::write(from.path().join(name), "not of the map").unwrap();
    }
    // Nor is the download that the tiles came from, or a project named after their folder.
    let tiles = from.path().join("tiles");
    fs::create_dir(&tiles).unwrap();
    test_files::write_hills(
        &tiles.join("a.tif"),
        UTM,
        (500_000.0, 4_983_000.0),
        (2.0, -2.0),
    );
    for name in ["tiles.zip", "tiles.geotiffy"] {
        fs::write(from.path().join(name), "not of the map").unwrap();
    }
    project.layers.push(raster_layer("Tiles", &tiles));
    let to = tempfile::tempdir().unwrap();
    let pack = to.path().join("pack");
    (project.packing().unwrap())
        .save(&pack, None, false, &mut go_on)
        .unwrap();
    let names = names_in(&pack);
    let kept: Vec<&String> = (names.iter())
        .filter(|name| name.starts_with("files/hills.tif") || name.starts_with("files/tiles."))
        .collect();
    assert_eq!(
        kept,
        [
            "files/hills.tif",
            "files/hills.tif.ovr",
            "files/hills.tif.style.json"
        ]
    );
    assert!(
        names.iter().any(|name| name == "files/tiles/a.tif"),
        "{names:?}"
    );
}

#[test]
fn a_folder_of_tiles_with_a_number_for_a_name_keeps_clear_of_files_of_the_same_name() {
    let from = tempfile::tempdir().unwrap();
    let mut layers = Vec::new();
    for (folder, east) in [("one", 500_000.0), ("other", 503_000.0), ("2", 506_000.0)] {
        let folder = from.path().join(folder);
        fs::create_dir(&folder).unwrap();
        test_files::write_hills(
            &folder.join("dem.tif"),
            UTM,
            (east, 4_983_000.0),
            (2.0, -2.0),
        );
        layers.push(match folder.ends_with("2") {
            true => raster_layer("Tiles", &folder),
            false => raster_layer("One", &folder.join("dem.tif")),
        });
    }
    let project = map_of(layers);
    let packing = project.packing().unwrap();
    let mut names: Vec<String> = (packing.files().iter())
        .map(|file| file.name.to_lowercase())
        .collect();
    names.sort();
    let count = names.len();
    names.dedup();
    assert_eq!((names.len(), count), (3, 3), "{names:?}");
    let to = tempfile::tempdir().unwrap();
    let pack = to.path().join("pack");
    packing.save(&pack, None, false, &mut go_on).unwrap();
    // Each layer of the pack has its own file.
    let opened = Project::load(&pack.join("pack.geotiffy")).unwrap();
    let same = |one: &Path, other: &Path| fs::read(one).unwrap() == fs::read(other).unwrap();
    let files: Vec<&Path> = opened.layers.iter().filter_map(|it| it.file()).collect();
    assert!(same(files[0], &from.path().join("one").join("dem.tif")));
    assert!(same(files[1], &from.path().join("other").join("dem.tif")));
    assert!(same(
        &files[2].join("dem.tif"),
        &from.path().join("2").join("dem.tif")
    ));
}

#[test]
fn something_hidden_on_a_photo_while_the_pack_is_written_stops_it() {
    let from = tempfile::tempdir().unwrap();
    let (project, file) = site_with_findings(&from);
    let packing = project.packing().unwrap();
    // A large pack takes minutes from here to its photos.
    let hide = PhotoMark {
        kind: MarkKind::Blur,
        from: (0.2, 0.2),
        to: Some((0.6, 0.6)),
        words: String::new(),
        colour: MarkColour::Red,
    };
    keep_marks(&photo_folder(&file).join("step.jpg"), &[hide]).unwrap();
    for name in ["pack", "pack.zip"] {
        let to = tempfile::tempdir().unwrap();
        let error = packing
            .save(&to.path().join(name), None, false, &mut go_on)
            .unwrap_err()
            .to_string();
        assert!(
            error.ends_with("step.jpg changed while it was packed: pack again"),
            "{error}"
        );
        assert_eq!(fs::read_dir(to.path()).unwrap().count(), 0);
    }
}

#[test]
fn pictures_that_a_kml_file_names_are_said_not_to_be_in_the_pack() {
    let from = tempfile::tempdir().unwrap();
    let kml = from.path().join("site.kml");
    fs::write(
        &kml,
        r#"<?xml version="1.0" encoding="UTF-8"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document>
        <Placemark><name>well</name><Point><coordinates>3.0,45.0</coordinates></Point></Placemark>
        <GroundOverlay><name>ground</name><Icon><href>images/ortho.png</href></Icon>
        <LatLonBox><north>45.1</north><south>45.0</south><east>3.1</east><west>3.0</west></LatLonBox></GroundOverlay>
        </Document></kml>"#,
    )
    .unwrap();
    let project = map_of(vec![vector_layer("Wells", &kml)]);
    let packing = project.packing().unwrap();
    assert_eq!(
        packing.notes(),
        [
            "Wells is a KML file that names pictures, which are not in the pack: it shows without them there"
        ]
    );
}

#[test]
fn the_file_of_findings_counts_among_the_files_on_other_computers() {
    let from = tempfile::tempdir().unwrap();
    let mut project = site(from.path());
    project.arranged.findings = Some(PathBuf::from(r"\\far\share\found.gpkg"));
    let home = from.path().join("site.geotiffy");
    let expected: &[&str] = if cfg!(windows) { &["far"] } else { &[] };
    assert_eq!(project.other_computers(&home), expected);
}
