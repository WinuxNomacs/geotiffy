use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Area, Arranged, Basemap, Bookmark, Camera, ColourBy, Colours, Crs, DecimalMark, Drawn, Formula,
    HeightsFrom, In3d, Key, LayerContent, Light, Live, MOST_LAYERS, Named, Picture, PictureSize,
    PlacedRaster, PointShape, Project, ProjectGroup, ProjectLayer, ProjectRow, ProjectScene,
    ProjectSplit, ProjectTheme, ProjectViews, Quantity, Raise, Ramp, Raster, Recipe, Scales,
    SecondView, Separator, Service, Shade, Split, Statistic, Style, Styled, TableColumn,
    TableReading, Terrain, ThemeLayer, Tiles, VectorStyle, Web, convert_points, draw_map,
};
use tempfile::TempDir;
use test_files::tile_server::{TileServer, tile_colour};

const UTM: u32 = 32617;

/// Two layers of hills in a folder, one of them in a folder below, side by side with some overlap.
fn survey() -> (TempDir, PathBuf, Project) {
    let folder = tempfile::tempdir().unwrap();
    let top = folder.path().join("hills.tif");
    fs::create_dir(folder.path().join("data")).unwrap();
    let below = folder.path().join("data").join("lower.tif");
    test_files::write_hills(&top, UTM, (500_000.0, 4_500_000.0), (2.0, -2.0));
    test_files::write_hills(&below, UTM, (500_100.0, 4_499_900.0), (4.0, -4.0));
    let style = |file: &Path, ramp| {
        let mut style = Raster::open(file).unwrap().first_style().unwrap();
        let Colours::Ramp { ramp: chosen, .. } = &mut style.colours else {
            panic!("{style:?}")
        };
        *chosen = ramp;
        style
    };
    let project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: Some(Crs::from_epsg(UTM).unwrap()),
        view: Some(Area {
            west: 500_050.0,
            south: 4_499_500.0,
            east: 500_450.0,
            north: 4_499_900.0,
        }),
        layers: vec![
            ProjectLayer {
                heights_from: None,
                scales: Default::default(),
                shade: None,
                content: LayerContent::File {
                    tiles: None,
                    style: style(&top, Ramp::Batlow),
                    file: top,
                    layer: None,
                },
                name: "Hills".into(),
                is_visible: true,
                opacity: 0.5,
            },
            ProjectLayer {
                heights_from: None,
                scales: Default::default(),
                shade: None,
                content: LayerContent::File {
                    tiles: None,
                    style: style(&below, Ramp::Viridis),
                    file: below,
                    layer: None,
                },
                name: "Lower".into(),
                is_visible: true,
                opacity: 1.0,
            },
        ],
    };
    let file = folder.path().join("survey.geotiffy");
    (folder, file, project)
}

#[test]
fn a_project_opens_with_the_layers_styles_system_and_view_it_was_saved_with() {
    let (_folder, file, mut project) = survey();
    project.layers[1].is_visible = false;
    project.save(&file, false).unwrap();
    assert_eq!(Project::load(&file).unwrap(), project);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""file": "hills.tif""#), "{text}");
    assert!(text.contains(r#""file": "data/lower.tif""#), "{text}");

    // Without a system that can be written down whole, its code is enough.
    let mut document: serde_json::Value = serde_json::from_str(&text).unwrap();
    document["crs"]["definition"] = serde_json::Value::Null;
    fs::write(&file, document.to_string()).unwrap();
    assert_eq!(Project::load(&file).unwrap().crs, project.crs);
}

#[test]
fn a_folder_moved_with_its_project_still_opens_and_files_elsewhere_keep_their_place() {
    let (folder, file, mut project) = survey();
    let elsewhere = tempfile::tempdir().unwrap();
    let outside = elsewhere.path().join("outside.tif");
    test_files::write_hills(&outside, UTM, (500_000.0, 4_500_000.0), (2.0, -2.0));
    if let LayerContent::File { file, .. } = &mut project.layers[0].content {
        file.clone_from(&outside);
    }
    project.save(&file, false).unwrap();

    let moved = tempfile::tempdir().unwrap();
    let moved_folder = moved.path().join("copy");
    fs::create_dir_all(moved_folder.join("data")).unwrap();
    fs::copy(&file, moved_folder.join("survey.geotiffy")).unwrap();
    let lower = Path::new("data").join("lower.tif");
    fs::copy(folder.path().join(&lower), moved_folder.join(&lower)).unwrap();
    drop(folder);

    let opened = Project::load(&moved_folder.join("survey.geotiffy")).unwrap();
    let files: Vec<&Path> = opened
        .layers
        .iter()
        .filter_map(ProjectLayer::file)
        .collect();
    let outside = std::path::absolute(&outside).unwrap();
    let lower = std::path::absolute(moved_folder.join(lower)).unwrap();
    assert_eq!(files, [outside.as_path(), lower.as_path()]);
    assert!(opened.draw(100, &Web::new(None), &[], &mut go_on).is_ok());
}

#[test]
fn damaged_or_hostile_projects_are_refused_with_the_reason() {
    let (folder, file, project) = survey();
    project.save(&file, false).unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let changed = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut document = saved.clone();
        change(&mut document);
        document.to_string()
    };
    let layer = saved["layers"][0].clone();
    let basemap = |service: serde_json::Value| serde_json::json!({"name": "Streets", "shown": true, "opacity": 1.0, "basemap": service});
    let cases: Vec<(String, &str)> = vec![
        ("{ \"layers\": ".into(), "it is damaged"),
        (
            r#"{"geotiffy_style": 1}"#.into(),
            "it is not a project made by Geotiffy",
        ),
        (
            changed(&|it| it["geotiffy_project"] = 14.into()),
            "it was made by a later version of Geotiffy",
        ),
        (
            changed(&|it| it["extra"] = 1.into()),
            "it is damaged: unknown field",
        ),
        (
            changed(&|it| it["layers"] = vec![layer.clone(); MOST_LAYERS + 1].into()),
            "it has more than 1000 layers",
        ),
        (
            changed(&|it| it["layers"][1]["opacity"] = 2.0.into()),
            "it is damaged: some of its numbers make no sense",
        ),
        (
            changed(&|it| it["view"]["east"] = 0.into()),
            "it is damaged: some of its numbers make no sense",
        ),
        (
            changed(&|it| it["layers"][1]["name"] = "a".repeat(1001).into()),
            "layer 2 has too long a name",
        ),
        (
            changed(&|it| it["layers"][0]["file"] = "".into()),
            "layer 1 names its file in a way that is not allowed",
        ),
        (
            changed(&|it| it["layers"][0]["style"]["geotiffy_style"] = 9.into()),
            "layer 1 has a style made by a later version of Geotiffy",
        ),
        (
            changed(&|it| it["layers"][0]["style"]["show"]["ramp"]["colours"] = "nothing".into()),
            "layer 1 has a style that is damaged",
        ),
        (
            changed(&|it| {
                it["layers"][0]["basemap"] = serde_json::json!({"service": "openstreetmap"})
            }),
            "layer 1 is neither a raster with its style, nor a vector file with its look, nor a basemap",
        ),
        (
            changed(&|it| {
                it["layers"][0] = serde_json::json!({"name": "", "shown": true, "opacity": 1.0})
            }),
            "layer 1 is neither a raster with its style, nor a vector file with its look, nor a basemap",
        ),
        (
            changed(&|it| it["layers"][0] = basemap(serde_json::json!({"service": "esri"}))),
            "layer 1 shows a basemap that cannot be used: this version of Geotiffy does not know its service",
        ),
        (
            changed(&|it| {
                it["layers"][0] =
                    basemap(serde_json::json!({"service": "openstreetmap", "address": "x"}))
            }),
            "layer 1 shows a basemap that cannot be used: it names its service in a way that is not allowed",
        ),
        (
            changed(&|it| {
                it["layers"][0] = basemap(
                    serde_json::json!({"name": "Mine", "address": "file:///c/tiles/{z}/{x}/{y}.png"}),
                )
            }),
            "layer 1 shows a basemap that cannot be used: the address of a service starts with https:// or http://",
        ),
        (
            changed(&|it| {
                it["layers"][0] = basemap(
                    serde_json::json!({"name": "Mine\u{1b}[2J", "address": "https://a.org/"}),
                )
            }),
            "layer 1 shows a basemap that cannot be used: a service needs a name of 1 to 100 characters",
        ),
        (
            changed(&|it| {
                it["layers"][0] = basemap(
                    serde_json::json!({"name": "Mine", "address": "https://a.org/", "finest_level": 23}),
                )
            }),
            "layer 1 shows a basemap that cannot be used: the finest level of a service is at most 22",
        ),
        // GDAL would read a file or an address given in place of a system.
        (
            changed(&|it| it["crs"]["definition"] = "/etc/passwd".into()),
            "its coordinate system is not one that can be read",
        ),
        (
            changed(&|it| it["crs"]["definition"] = serde_json::json!({"type": "ProjectedCRS"})),
            "its coordinate system is not one that can be read",
        ),
        (
            changed(&|it| {
                it["crs"]["definition"] = serde_json::Value::Null;
                it["crs"]["epsg"] = (-1).into();
            }),
            "its coordinate system is not one that can be read",
        ),
        (
            changed(&|it| it["decorations"] = serde_json::json!({"grid": {"spacing": -1.0}})),
            "the spacing of the grid must be a number above 0",
        ),
        (
            changed(&|it| {
                it["decorations"] =
                    serde_json::json!({"scale_bar": {"units": "furlongs", "place": "top"}})
            }),
            "it is damaged: unknown variant `furlongs`",
        ),
        (
            changed(&|it| {
                it["decorations"] =
                    serde_json::json!({"title": {"text": "a".repeat(501), "place": "top"}})
            }),
            "the title is longer than 500 characters",
        ),
    ];
    let hostile = folder.path().join("hostile.geotiffy");
    for (text, expected) in cases {
        fs::write(&hostile, &text).unwrap();
        let error = Project::load(&hostile).unwrap_err().to_string();
        let start = format!("cannot open the project {}: {expected}", hostile.display());
        assert!(error.starts_with(&start), "{error}\nexpected: {expected}");
    }
    fs::write(&hostile, vec![b' '; 64 * 1024 * 1024 + 1]).unwrap();
    let error = Project::load(&hostile).unwrap_err().to_string();
    assert!(error.ends_with("it is too large for a project"), "{error}");
}

#[test]
fn a_project_keeps_its_file_of_findings_by_a_name_that_moves_with_it() {
    let (folder, file, mut project) = survey();
    let saved = |file: &Path| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
    };
    project.save(&file, false).unwrap();
    assert!(saved(&file).get("findings").is_none());
    let before = saved(&file)["geotiffy_project"].as_u64().unwrap();
    assert!(before < 13, "{before}");
    // Beside the project: named from its folder, so that both can move together.
    let findings = file.parent().unwrap().join("notes").join("site.gpkg");
    project.arranged.findings = Some(findings.clone());
    project.save(&file, true).unwrap();
    let mut document = saved(&file);
    // Versions before it read 12 at most.
    assert_eq!(document["geotiffy_project"], 13);
    assert_eq!(document["findings"], "notes/site.gpkg");
    let opened = Project::load(&file).unwrap();
    assert_eq!(opened.arranged.findings, Some(findings));
    assert_eq!(opened, project);
    // Elsewhere: named in full.
    let elsewhere = tempfile::tempdir().unwrap();
    let far = elsewhere.path().join("far.gpkg");
    project.arranged.findings = Some(far.clone());
    project.save(&file, true).unwrap();
    assert_eq!(saved(&file)["findings"], far.to_str().unwrap());
    assert_eq!(Project::load(&file).unwrap().arranged.findings, Some(far));

    let hostile = folder.path().join("hostile.geotiffy");
    // Windows reaches devices through such names.
    let device = if cfg!(windows) {
        "\\\\.\\PhysicalDrive0"
    } else {
        ""
    };
    for name in ["", device] {
        document["findings"] = name.into();
        fs::write(&hostile, document.to_string()).unwrap();
        let refused = Project::load(&hostile).unwrap_err().to_string();
        assert!(
            refused.contains("its file of findings cannot be named"),
            "{refused}"
        );
    }
}

#[test]
fn a_project_keeps_the_ground_that_was_said_and_only_then_older_programs_refuse_it() {
    let (folder, file, mut project) = survey();
    let saved = |file: &Path| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
    };
    project.save(&file, false).unwrap();
    assert!(saved(&file).get("ground").is_none());
    project.arranged.ground = Some(1);
    project.save(&file, true).unwrap();
    let mut document = saved(&file);
    // Versions before it read 11 at most. Layers count from 1.
    assert_eq!(document["geotiffy_project"], 12);
    assert_eq!(document["ground"], 2);
    assert_eq!(Project::load(&file).unwrap(), project);

    let hostile = folder.path().join("hostile.geotiffy");
    for ground in [0, 100] {
        document["ground"] = ground.into();
        fs::write(&hostile, document.to_string()).unwrap();
        let refused = Project::load(&hostile).unwrap_err().to_string();
        assert!(
            refused.contains("its ground is a layer that is not a raster of the project"),
            "{refused}"
        );
    }
}

#[test]
fn a_project_keeps_its_3d_view_and_only_then_older_programs_refuse_it() {
    let (folder, file, mut project) = survey();
    let saved = |file: &Path| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
    };
    project.save(&file, false).unwrap();
    assert_eq!(saved(&file)["geotiffy_project"], 1);
    assert!(saved(&file).get("scene").is_none());
    let scene = ProjectScene {
        heights: 1,
        camera: Camera {
            target: (500_200.0, 4_499_700.0),
            height: 12.5,
            heading: 4.0,
            tilt: 0.9,
            distance: 800.0,
        },
        exaggeration: 2.5,
        is_lit: false,
    };
    project.scene = Some(scene);
    project.save(&file, true).unwrap();
    let document = saved(&file);
    // Versions before it read 4 at most.
    assert_eq!(document["geotiffy_project"], 5);
    let heading = document["scene"]["heading"].as_f64().unwrap();
    assert!(
        (heading - 229.183_118).abs() < 1e-5,
        "in degrees: {heading}"
    );
    let opened = Project::load(&file).unwrap();
    let kept = opened.scene.unwrap();
    let camera = |scene: &ProjectScene| {
        let Camera {
            target,
            height,
            heading,
            tilt,
            distance,
        } = scene.camera;
        [target.0, target.1, height, heading, tilt, distance]
    };
    let is_near =
        (camera(&kept).iter().zip(camera(&scene))).all(|(one, other)| (one - other).abs() < 1e-9);
    assert!(is_near, "{kept:?}");
    assert_eq!(
        (kept.heights, kept.exaggeration, kept.is_lit),
        (1, 2.5, false)
    );
    assert_eq!(
        Project {
            scene: None,
            ..opened
        },
        Project {
            scene: None,
            ..project
        }
    );

    let hostile = folder.path().join("hostile.geotiffy");
    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed);
        fs::write(&hostile, changed.to_string()).unwrap();
        Project::load(&hostile).unwrap_err().to_string()
    };
    let not_a_raster =
        "its 3D view takes its heights from a layer that is not a raster of the project";
    assert_eq!(document["scene"]["layer"], 2, "counted from 1");
    for layer in [0, 3] {
        assert!(refused(&|it| it["scene"]["layer"] = layer.into()).ends_with(not_a_raster));
    }
    let basemap = serde_json::json!({"name": "Streets", "shown": true, "opacity": 1.0, "basemap": {"service": "openstreetmap"}});
    assert!(refused(&|it| it["layers"][1] = basemap.clone()).ends_with(not_a_raster));
    let nonsense = "it is damaged: some numbers of its 3D view make no sense";
    for (field, value) in [
        ("tilt", 90.0),
        ("tilt", -1.0),
        ("distance", 0.0),
        ("exaggeration", 50.0),
        ("exaggeration", 0.0),
    ] {
        let error = refused(&|it| it["scene"][field] = value.into());
        assert!(error.ends_with(nonsense), "{field} {value}: {error}");
    }
    let error = refused(&|it| it["scene"]["fly"] = true.into());
    assert!(error.contains("it is damaged: unknown field"), "{error}");
    // A heading of any size is a direction.
    let mut turned = document.clone();
    turned["scene"]["heading"] = (-90.0).into();
    fs::write(&hostile, turned.to_string()).unwrap();
    let heading = Project::load(&hostile)
        .unwrap()
        .scene
        .unwrap()
        .camera
        .heading;
    assert!(
        (heading - 1.5 * std::f64::consts::PI).abs() < 1e-12,
        "{heading}"
    );
}

#[test]
fn a_project_keeps_its_two_views_with_their_themes_and_only_then_needs_the_version_of_themes() {
    let (folder, file, mut project) = survey();
    let saved = |file: &Path| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
    };
    project.save(&file, false).unwrap();
    let document = saved(&file);
    assert!(document.get("views").is_none() && document.get("theme").is_none());
    project.arranged.themes = vec![ProjectTheme {
        name: "Lower only".into(),
        layers: vec![ThemeLayer {
            layer: 1,
            is_visible: true,
            opacity: 1.0,
            style: None,
        }],
        groups: Vec::new(),
    }];
    let other = Area {
        west: 500_100.0,
        south: 4_499_600.0,
        east: 500_300.0,
        north: 4_499_800.0,
    };
    let scene = ProjectScene {
        heights: 1,
        camera: Camera {
            target: (500_200.0, 4_499_700.0),
            height: 12.5,
            heading: 0.0,
            tilt: 0.0,
            distance: 800.0,
        },
        exaggeration: 2.0,
        is_lit: true,
    };
    project.views = ProjectViews {
        theme: Some("Lower only".into()),
        second: Some(SecondView {
            split: ProjectSplit::Below,
            share: 0.25,
            follows: true,
            view: Some(other),
            scene: Some(scene),
            theme: Some("Lower only".into()),
        }),
    };
    project.save(&file, true).unwrap();
    let document = saved(&file);
    assert_eq!(document["geotiffy_project"], 7);
    assert_eq!(document["theme"], "Lower only");
    let views = &document["views"];
    assert_eq!(
        (&views["split"], &views["share"], &views["follows"]),
        (&"below".into(), &0.25.into(), &true.into())
    );
    assert_eq!(views["other"]["scene"]["layer"], 2, "counted from 1");
    assert_eq!(views["other"]["theme"], "Lower only");
    assert_eq!(Project::load(&file).unwrap(), project);
    // Without its themes, a project with two views still needs the version that has them.
    project.views.theme = None;
    project.views.second.as_mut().unwrap().theme = None;
    project.arranged.themes.clear();
    project.save(&file, true).unwrap();
    assert_eq!(saved(&file)["geotiffy_project"], 7);
    assert_eq!(Project::load(&file).unwrap(), project);

    let hostile = folder.path().join("hostile.geotiffy");
    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed);
        fs::write(&hostile, changed.to_string()).unwrap();
        Project::load(&hostile).unwrap_err().to_string()
    };
    let shares = "it is damaged: its views share the window in a way that makes no sense";
    for share in [0.0, 0.1, 0.9, 1.0] {
        let error = refused(&|it| it["views"]["share"] = share.into());
        assert!(error.ends_with(shares), "{share}: {error}");
    }
    let unknown = "a view of it is drawn with a map theme that it does not have";
    assert!(refused(&|it| it["theme"] = "Elsewhere".into()).ends_with(unknown));
    assert!(refused(&|it| it["views"]["other"]["theme"] = "Elsewhere".into()).ends_with(unknown));
    let nonsense = "it is damaged: some of its numbers make no sense";
    assert!(refused(&|it| it["views"]["other"]["view"]["east"] = 0.0.into()).ends_with(nonsense));
    let not_a_raster =
        "its 3D view takes its heights from a layer that is not a raster of the project";
    assert!(
        refused(&|it| it["views"]["other"]["scene"]["layer"] = 3.into()).ends_with(not_a_raster)
    );
    for (place, change) in [
        (
            "split",
            &(|it: &mut serde_json::Value| it["views"]["split"] = "across".into())
                as &dyn Fn(&mut serde_json::Value),
        ),
        ("views", &|it: &mut serde_json::Value| {
            it["views"]["fly"] = true.into()
        }),
        ("other", &|it: &mut serde_json::Value| {
            it["views"]["other"]["fly"] = true.into()
        }),
    ] {
        let error = refused(change);
        assert!(error.contains("it is damaged: unknown"), "{place}: {error}");
    }
}

#[test]
fn a_project_is_drawn_as_a_view_kept_it_from_above_or_in_3d_and_at_a_bookmark_kept_in_3d_with_its_camera()
 {
    let (_folder, _file, mut project) = survey();
    let camera = |heading: f64| Camera {
        target: (500_200.0, 4_499_700.0),
        height: 12.5,
        heading,
        tilt: 0.9,
        distance: 800.0,
    };
    let scene = |heights: usize| ProjectScene {
        heights,
        camera: camera(0.0),
        exaggeration: 2.0,
        is_lit: false,
    };
    let place = Area {
        west: 500_100.0,
        south: 4_499_600.0,
        east: 500_300.0,
        north: 4_499_800.0,
    };
    project.arranged.themes = vec![ProjectTheme {
        name: "Lower only".into(),
        layers: vec![ThemeLayer {
            layer: 1,
            is_visible: true,
            opacity: 1.0,
            style: None,
        }],
        groups: Vec::new(),
    }];
    project.arranged.bookmarks = vec![
        Bookmark {
            name: "Above".into(),
            area: place,
            crs: project.crs.clone(),
            camera: None,
        },
        Bookmark {
            name: "South".into(),
            area: place,
            crs: project.crs.clone(),
            camera: Some(camera(3.0)),
        },
    ];
    project.scene = Some(scene(1));
    project.views.second = Some(SecondView {
        split: ProjectSplit::Beside,
        share: 0.5,
        follows: false,
        view: Some(place),
        scene: None,
        theme: Some("Lower only".into()),
    });
    let shown = |project: &Project| -> Vec<bool> {
        project
            .layers
            .iter()
            .map(|layer| layer.is_visible)
            .collect()
    };
    // As it is, from above; view 1 in 3D; view 2 from above, at its place, with its theme.
    let (drawn, seen) = project.as_drawn(None, None, None).unwrap();
    assert_eq!((drawn, seen), (project.clone(), None));
    let (drawn, seen) = project.as_drawn(Some(1), None, None).unwrap();
    assert_eq!((drawn.view, seen), (project.view, Some(scene(1))));
    let (drawn, seen) = project.as_drawn(Some(2), None, None).unwrap();
    assert_eq!(
        (drawn.view, seen, shown(&drawn)),
        (Some(place), None, vec![false, true])
    );
    // A theme asked for takes the place of that of the view.
    project.arranged.themes.push(ProjectTheme {
        name: "Upper only".into(),
        layers: vec![ThemeLayer {
            layer: 0,
            is_visible: true,
            opacity: 1.0,
            style: None,
        }],
        groups: Vec::new(),
    });
    let (drawn, _) = project.as_drawn(Some(2), Some("Upper only"), None).unwrap();
    assert_eq!(shown(&drawn), [true, false]);
    // A bookmark kept from above is drawn from above, also in a view in 3D; one kept in 3D with its camera, over the heights
    // of the view's 3D view, or else of the top raster.
    let (drawn, seen) = project.as_drawn(Some(1), None, Some("Above")).unwrap();
    assert_eq!((drawn.view, seen), (Some(place), None));
    let (_, seen) = project.as_drawn(Some(1), None, Some("South")).unwrap();
    assert_eq!(
        seen,
        Some(ProjectScene {
            camera: camera(3.0),
            ..scene(1)
        })
    );
    let (_, seen) = project.as_drawn(None, None, Some("South")).unwrap();
    let top = ProjectScene {
        heights: 0,
        camera: camera(3.0),
        exaggeration: 1.0,
        is_lit: true,
    };
    assert_eq!(seen, Some(top));
    // What it does not have.
    let error = |view, bookmark| {
        project
            .as_drawn(view, None, bookmark)
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        error(Some(3), None),
        "a project has views 1 and 2, and no view 3"
    );
    assert_eq!(
        error(None, Some("Sky")),
        "the project has no bookmark called Sky: it has Above, South"
    );
    let mut alone = project.clone();
    alone.views.second = None;
    assert_eq!(
        alone.as_drawn(Some(2), None, None).unwrap_err().to_string(),
        "the project has one view, and no view 2"
    );
    alone
        .layers
        .retain(|layer| !matches!(layer.content, LayerContent::File { .. }));
    alone.scene = None;
    alone.arranged.themes.clear();
    assert_eq!(
        alone
            .as_drawn(None, None, Some("South"))
            .unwrap_err()
            .to_string(),
        "the bookmark South was kept in 3D, and the project has no raster layer for its heights"
    );
}

#[test]
fn a_project_keeps_its_bookmarks_and_a_bookmark_shows_its_place_in_another_system_too() {
    let (folder, file, mut project) = survey();
    let place = Area {
        west: 500_100.0,
        south: 4_499_600.0,
        east: 500_300.0,
        north: 4_499_800.0,
    };
    let camera = Camera {
        target: (500_200.0, 4_499_700.0),
        height: 12.5,
        heading: 0.5,
        tilt: 0.3,
        distance: 800.0,
    };
    project.arranged.bookmarks = vec![
        Bookmark {
            name: "Hills".into(),
            area: place,
            crs: project.crs.clone(),
            camera: None,
        },
        Bookmark {
            name: "From the south".into(),
            area: place,
            crs: project.crs.clone(),
            camera: Some(camera),
        },
    ];
    project.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(document["geotiffy_project"], 7);
    let kept = &document["bookmarks"];
    assert_eq!(
        (&kept[0]["name"], &kept[0]["view"]["west"]),
        (&"Hills".into(), &500_100.0.into())
    );
    assert!(kept[0].get("camera").is_none());
    assert_eq!(kept[1]["crs"]["epsg"], 32617);
    let heading = kept[1]["camera"]["heading"].as_f64().unwrap();
    assert!(
        (heading - 0.5f64.to_degrees()).abs() < 1e-9,
        "in degrees: {heading}"
    );
    let opened = Project::load(&file).unwrap();
    assert_eq!(opened.arranged.bookmarks[0], project.arranged.bookmarks[0]);
    let (opened, wanted) = (
        &opened.arranged.bookmarks[1],
        &project.arranged.bookmarks[1],
    );
    let opened_camera = opened.camera.unwrap();
    assert!((opened_camera.heading - camera.heading).abs() < 1e-12 && opened.area == wanted.area);

    // The project at a bookmark shows its place, and names those it has when it has no such one.
    assert_eq!(project.at_bookmark("Hills").unwrap().view, Some(place));
    let mut unplaced = project.clone();
    unplaced.crs = None;
    let at = unplaced.at_bookmark("Hills").unwrap();
    assert_eq!(
        (at.crs, at.view),
        (project.crs.clone(), Some(place)),
        "in the system of the bookmark"
    );
    let error = project.at_bookmark("Sky").unwrap_err().to_string();
    assert_eq!(
        error,
        "the project has no bookmark called Sky: it has Hills, From the south"
    );

    // Kept in UTM zone 17, it shows in zone 18 what PROJ 9.8.1 (pyproj 3.8.0) makes of its corners.
    let next_zone = Crs::from_epsg(32618).unwrap();
    let bookmark = &project.arranged.bookmarks[1];
    let there = bookmark.area_in(Some(&next_zone)).unwrap();
    let corners = [
        -7_330.820_736,
        4_516_920.853_138,
        -7_116.950_601,
        4_517_134.723_273,
    ];
    let found = [there.west, there.south, there.east, there.north];
    assert!(
        found
            .iter()
            .zip(corners)
            .all(|(found, corner)| (found - corner).abs() < 0.01),
        "{there:?}"
    );
    let target = bookmark
        .camera_in(Some(&next_zone))
        .unwrap()
        .unwrap()
        .target;
    assert!((target.0 + 7_223.885_651).abs() < 1e-5 && (target.1 - 4_517_027.788_081).abs() < 1e-5);
    // Without a system on either side, its numbers are taken as they are.
    assert_eq!(bookmark.area_in(None).unwrap(), place);
    let unplaced = Bookmark {
        crs: None,
        ..bookmark.clone()
    };
    assert_eq!(unplaced.area_in(Some(&next_zone)).unwrap(), place);
    assert_eq!(unplaced.camera_in(Some(&next_zone)).unwrap(), Some(camera));
    // A place that the system of the map does not reach is an error, not a jump.
    let beyond = Bookmark {
        name: "Beyond".into(),
        area: Area {
            west: 0.0,
            south: 91.0,
            east: 1.0,
            north: 95.0,
        },
        crs: Some(Crs::from_epsg(4326).unwrap()),
        camera: None,
    };
    let error = beyond
        .area_in(project.crs.as_ref())
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        "the bookmark Beyond lies where the coordinate system of the map does not reach"
    );

    // Two of one name are not saved.
    let mut twice = project.clone();
    twice.arranged.bookmarks[1].name = "Hills".into();
    let error = twice.save(&file, true).unwrap_err().to_string();
    assert!(
        error.ends_with("bookmark 2 has the name of another one"),
        "{error}"
    );
    let hostile = folder.path().join("hostile.geotiffy");
    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed);
        fs::write(&hostile, changed.to_string()).unwrap();
        Project::load(&hostile).unwrap_err().to_string()
    };
    let error = refused(&|it| it["bookmarks"][1]["name"] = "Hills".into());
    assert!(
        error.ends_with("bookmark 2 has the name of another one"),
        "{error}"
    );
    let error = refused(&|it| it["bookmarks"][0]["name"] = " ".into());
    assert!(
        error.ends_with("bookmark 1 has no name, or too long a one"),
        "{error}"
    );
    let error = refused(&|it| it["bookmarks"][0]["view"]["east"] = 0.0.into());
    assert!(
        error.ends_with("it is damaged: some of its numbers make no sense"),
        "{error}"
    );
    let error = refused(&|it| it["bookmarks"][1]["camera"]["tilt"] = 95.0.into());
    assert!(
        error.ends_with("bookmark 2 has a camera that makes no sense"),
        "{error}"
    );
    let error = refused(&|it| it["bookmarks"][0]["zoom"] = 2.into());
    assert!(
        error.contains("it is damaged: unknown field `zoom`"),
        "{error}"
    );
}

#[test]
fn saving_never_replaces_a_layer_and_replaces_a_project_only_when_asked() {
    let (_folder, file, project) = survey();
    let layer = project.layers[0].file().unwrap().to_owned();
    let before = fs::read(&layer).unwrap();
    assert!(project.save(&layer, true).is_err());
    assert_eq!(fs::read(&layer).unwrap(), before);
    let other = file.with_file_name("other.tif");
    fs::write(&other, "a raster").unwrap();
    let error = project.save(&other, true).unwrap_err().to_string();
    assert!(error.contains("must end in .geotiffy"), "{error}");
    assert_eq!(fs::read_to_string(&other).unwrap(), "a raster");

    project.save(&file, false).unwrap();
    let mut other = project.clone();
    other.layers.pop();
    let error = other.save(&file, false).unwrap_err().to_string();
    assert!(error.starts_with("cannot save the project"), "{error}");
    assert_eq!(Project::load(&file).unwrap(), project);
    other.save(&file, true).unwrap();
    assert_eq!(Project::load(&file).unwrap(), other);
}

#[test]
fn a_project_draws_its_shown_layers_in_order_over_its_view() {
    let (_folder, _file, mut project) = survey();
    let open = |layer: &ProjectLayer| {
        let raster = Raster::open(layer.file().unwrap()).unwrap();
        PlacedRaster::new(raster, project.crs.as_ref()).unwrap()
    };
    let (top, below) = (open(&project.layers[0]), open(&project.layers[1]));
    let view = project.view.unwrap();
    let styles: Vec<Style> = [(&top, 0), (&below, 1)]
        .iter()
        .map(|(raster, place)| {
            raster
                .find_ranges(project.layers[*place].style().unwrap(), view)
                .unwrap()
        })
        .collect();
    // The view is 400 m wide and the finest layer has pixels of 2 m.
    let web = Web::new(None);
    let drawing = project.draw(1000, &web, &[], &mut go_on).unwrap().drawing;
    assert_eq!((drawing.picture.width, drawing.picture.height), (200, 200));
    let layers = [
        Drawn::Raster {
            raster: &below,
            style: &styles[1],
            opacity: 1.0,
            shade: None,
        },
        Drawn::Raster {
            raster: &top,
            style: &styles[0],
            opacity: 0.5,
            shade: None,
        },
    ];
    assert_eq!(
        drawing.picture.rgba,
        draw_map(&layers, view, 200, 200).unwrap().picture.rgba
    );

    let small = project.draw(50, &web, &[], &mut go_on).unwrap().drawing;
    assert_eq!((small.picture.width, small.picture.height), (50, 50));

    project.layers[0].is_visible = false;
    project.view = None;
    let drawing = project.draw(10_000, &web, &[], &mut go_on).unwrap().drawing;
    let whole = below
        .draw_whole(project.layers[1].style().unwrap(), 10_000)
        .unwrap();
    assert_eq!(drawing.picture.rgba, whole.picture.rgba);

    project.layers[1].opacity = 0.0;
    let error = project
        .draw(100, &web, &[], &mut go_on)
        .unwrap_err()
        .to_string();
    assert_eq!(error, "the project shows nothing to draw");
    project.layers[1].opacity = 1.0;
    drop((top, below));
    fs::remove_file(project.layers[1].file().unwrap()).unwrap();
    let error = project
        .draw(100, &web, &[], &mut go_on)
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("cannot draw"), "{error}");
}

#[test]
fn a_map_theme_shows_layers_and_groups_as_it_keeps_them_and_hides_a_layer_it_does_not_name() {
    let (folder, file, mut project) = survey();
    let web = Web::new(None);
    let draw = |project: &Project| {
        let drawn = project.draw(PictureSize::Exactly(100, 100), &web, &[], &mut go_on);
        drawn.unwrap().drawing.picture
    };
    // hills [below] .lower
    project.arranged = Arranged {
        ground: None,
        findings: None,
        groups: vec![ProjectGroup {
            name: "below".into(),
            is_visible: true,
            is_open: true,
        }],
        rows: vec![
            ProjectRow {
                is_group: false,
                place: 0,
                depth: 0,
            },
            ProjectRow {
                is_group: true,
                place: 0,
                depth: 0,
            },
            ProjectRow {
                is_group: false,
                place: 1,
                depth: 1,
            },
        ],
        themes: Vec::new(),
        bookmarks: Vec::new(),
        decorations: Default::default(),
        layouts: Vec::new(),
    };
    let mut other = project.layers[0].style().unwrap().clone();
    let Colours::Ramp { ramp, .. } = &mut other.colours else {
        panic!("{other:?}")
    };
    *ramp = Ramp::Viridis;
    let theme = ProjectTheme {
        name: "Ground".into(),
        layers: vec![ThemeLayer {
            layer: 0,
            is_visible: true,
            opacity: 0.5,
            style: Some(Styled::Raster(Box::new(other.clone()))),
        }],
        groups: vec![(0, false)],
    };
    project.arranged.themes = vec![theme.clone()];
    let themed = project.with_theme("Ground").unwrap();
    assert_eq!(themed.layers[0].opacity, 0.5);
    assert_eq!(themed.layers[0].style(), Some(&other));
    assert!(!themed.layers[1].is_visible, "the theme does not name it");
    assert!(!themed.arranged.groups[0].is_visible);
    let mut by_hand = project.clone();
    by_hand.layers[0].opacity = 0.5;
    let LayerContent::File { style, .. } = &mut by_hand.layers[0].content else {
        panic!("a raster")
    };
    *style = other;
    by_hand.layers[1].is_visible = false;
    assert_eq!(draw(&themed).rgba, draw(&by_hand).rgba);
    assert_ne!(draw(&themed).rgba, draw(&project).rgba);
    let error = project.with_theme("Sky").unwrap_err().to_string();
    assert!(
        error.contains("the project has no map theme called Sky: it has Ground"),
        "{error}"
    );

    project.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(document["geotiffy_project"], 7);
    let saved = &document["themes"][0];
    assert_eq!(saved["name"], "Ground");
    assert_eq!(saved["layers"][0]["layer"], 1);
    assert_eq!(saved["layers"][0]["opacity"], 0.5);
    assert!(saved["layers"][0]["style"]["geotiffy_style"].is_number());
    assert_eq!(
        saved["groups"],
        serde_json::json!([{ "group": 1, "shown": false }])
    );
    assert_eq!(Project::load(&file).unwrap(), project);
    // A theme alone needs the version that has them.
    let mut flat = project.clone();
    flat.arranged = Arranged {
        themes: vec![ProjectTheme {
            groups: Vec::new(),
            ..theme.clone()
        }],
        ..Default::default()
    };
    flat.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(document["geotiffy_project"], 7);
    assert_eq!(Project::load(&file).unwrap(), flat);

    // In a file.
    project.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let hostile = folder.path().join("hostile.geotiffy");
    let changed = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed["themes"]);
        changed
    };
    for (changed, message) in [
        (
            changed(&|themes| themes[0]["layers"][0]["layer"] = 3.into()),
            "map theme 1 names a layer that the project does not have, or one twice",
        ),
        (
            changed(&|themes| themes[0]["layers"][0]["layer"] = 0.into()),
            "map theme 1 names a layer that the project does not have, or one twice",
        ),
        (
            changed(&|themes| themes[0]["groups"][0]["group"] = 2.into()),
            "map theme 1 names a group that the project does not have, or one twice",
        ),
        (
            changed(&|themes| {
                let layer = &mut themes[0]["layers"][0];
                layer["look"] = serde_json::json!({"colour": "#ff0000", "line_width": 1.0, "point_size": 4.0, "fill": 0.5});
                layer.as_object_mut().unwrap().remove("style");
            }),
            "map theme 1 gives layer 1 an opacity or a style that does not suit it",
        ),
        (
            changed(&|themes| themes[0]["layers"][0]["opacity"] = 2.into()),
            "map theme 1 gives layer 1 an opacity or a style that does not suit it",
        ),
        (
            changed(&|themes| {
                let again = themes[0].clone();
                themes.as_array_mut().unwrap().push(again);
            }),
            "map theme 2 has the name of another one",
        ),
        (
            changed(&|themes| themes[0]["name"] = " ".into()),
            "map theme 1 has no name, or too long a one",
        ),
        (
            changed(&|themes| themes[0]["layers"][0]["style"]["geotiffy_style"] = 99.into()),
            "map theme 1 has a style made by a later version of Geotiffy",
        ),
    ] {
        fs::write(&hostile, changed.to_string()).unwrap();
        let error = Project::load(&hostile).unwrap_err().to_string();
        assert!(error.contains(message), "{error}");
    }
    // Given.
    let mut wrong = project.clone();
    wrong.arranged.themes[0].layers[0].layer = 2;
    let error = wrong.save(&hostile, true).unwrap_err().to_string();
    assert!(
        error.contains("map theme 1 names a layer that the project does not have, or one twice"),
        "{error}"
    );
}

#[test]
fn layers_in_a_hidden_group_are_left_out_and_groups_are_kept_inside_each_other() {
    let (folder, file, mut project) = survey();
    let web = Web::new(None);
    let draw = |project: &Project| {
        let drawn = project.draw(PictureSize::Exactly(100, 100), &web, &[], &mut go_on);
        drawn.unwrap().drawing.picture
    };
    let mut without_hills = project.clone();
    without_hills.layers[0].is_visible = false;
    let (with, without) = (draw(&project), draw(&without_hills));
    assert_ne!(with.rgba, without.rgba);

    // [outer] .[inner] ..hills lower [empty]
    let group = |name: &str| ProjectGroup {
        name: name.into(),
        is_visible: true,
        is_open: name != "inner",
    };
    let row = |is_group, place, depth| ProjectRow {
        is_group,
        place,
        depth,
    };
    project.arranged = Arranged {
        groups: vec![group("outer"), group("inner"), group("empty")],
        rows: vec![
            row(true, 0, 0),
            row(true, 1, 1),
            row(false, 0, 2),
            row(false, 1, 0),
            row(true, 2, 0),
        ],
        ..Default::default()
    };
    assert_eq!(draw(&project).rgba, with.rgba);
    project.arranged.groups[1].is_visible = false;
    assert_eq!(draw(&project).rgba, without.rgba);
    project.arranged.groups[1].is_visible = true;
    project.arranged.groups[0].is_visible = false;
    assert_eq!(draw(&project).rgba, without.rgba);
    // A layer added under all, as the command picture adds a basemap, has a row of its own.
    let mut added = project.clone();
    added.add_below(added.layers[1].clone());
    assert_eq!(added.arranged.rows.last(), Some(&row(false, 2, 0)));
    let drawn = added.draw(PictureSize::Exactly(100, 100), &web, &[], &mut go_on);
    assert!(drawn.is_ok(), "{:?}", drawn.err());

    project.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(document["geotiffy_project"], 7);
    let outer = &document["layers"][0]["group"];
    assert_eq!(
        (&outer["name"], &outer["shown"], &outer["open"]),
        (&"outer".into(), &false.into(), &true.into())
    );
    let inner = &outer["layers"][0]["group"];
    assert_eq!(
        (&inner["name"], &inner["open"]),
        (&"inner".into(), &false.into())
    );
    assert_eq!(inner["layers"][0]["name"], project.layers[0].name.as_str());
    assert_eq!(
        document["layers"][1]["name"],
        project.layers[1].name.as_str()
    );
    assert_eq!(
        document["layers"][2]["group"]["layers"],
        serde_json::json!([])
    );
    assert_eq!(Project::load(&file).unwrap(), project);
    let mut flat = project.clone();
    flat.arranged = Arranged::default();
    flat.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert!(document["geotiffy_project"].as_u64().unwrap() < 7);
    assert_eq!(Project::load(&file).unwrap(), flat);

    // In a file.
    let hostile = folder.path().join("hostile.geotiffy");
    project.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let mut unknown = document.clone();
    unknown["layers"][0]["group"]["colour"] = "red".into();
    let mut deep = serde_json::json!([]);
    for _ in 0..40 {
        deep = serde_json::json!([{ "group": { "name": "g", "shown": true, "open": true, "layers": deep } }]);
    }
    let mut too_deep = document.clone();
    too_deep["layers"] = deep;
    for (changed, message) in [
        (unknown, "it is damaged: unknown field `colour`"),
        (
            too_deep,
            "it is damaged: its groups lie too deep inside each other",
        ),
    ] {
        fs::write(&hostile, changed.to_string()).unwrap();
        let error = Project::load(&hostile).unwrap_err().to_string();
        assert!(error.contains(message), "{error}");
    }
    // Given.
    let mut out_of_order = project.clone();
    out_of_order.arranged.rows.swap(2, 3);
    let mut inside_a_layer = project.clone();
    inside_a_layer.arranged.rows[3].depth = 3;
    let mut in_no_row = project.clone();
    in_no_row.arranged.rows.clear();
    // As deep as a file may have them, which opens again, and one deeper.
    let nested = |count: usize| {
        let mut nested = project.clone();
        nested.arranged = Arranged {
            groups: (0..count).map(|_| group("g")).collect(),
            rows: (0..count)
                .map(|place| row(true, place, place))
                .chain([row(false, 0, count), row(false, 1, 0)])
                .collect(),
            ..Default::default()
        };
        nested
    };
    nested(32).save(&file, true).unwrap();
    assert_eq!(Project::load(&file).unwrap(), nested(32));
    for (wrong, message) in [
        (
            out_of_order,
            "its list of layers does not hold each layer and each group once, in order",
        ),
        (
            inside_a_layer,
            "its list of layers has a row inside something that is not a group",
        ),
        (in_no_row, "its groups are in no row of its list of layers"),
        (
            nested(33),
            "its groups lie more than 32 deep inside each other",
        ),
    ] {
        let error = wrong.save(&hostile, true).unwrap_err().to_string();
        assert!(error.ends_with(message), "{error}");
        let error = wrong
            .draw(100, &web, &[], &mut go_on)
            .unwrap_err()
            .to_string();
        assert!(error.ends_with(message), "{error}");
    }
}

#[test]
fn a_project_keeps_what_the_heights_of_a_raster_count_from() {
    let (folder, file, mut project) = survey();
    let said = HeightsFrom::asked("EGM2008", (3.0, 45.0)).unwrap();
    project.layers[0].heights_from = Some(said);
    project.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    // Earlier programs refuse it, since they would lose the answer.
    assert_eq!(document["geotiffy_project"], 10);
    assert_eq!(document["layers"][0]["heights_from"], "EGM2008");
    assert!(document["layers"][1].get("heights_from").is_none());
    assert_eq!(Project::load(&file).unwrap(), project);
    let hostile = folder.path().join("hostile.geotiffy");
    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed["layers"][0]);
        fs::write(&hostile, changed.to_string()).unwrap();
        Project::load(&hostile).unwrap_err().to_string()
    };
    let error = refused(&|layer| layer["heights_from"] = "the moon".into());
    let unknown = "counts its heights from something that this version of Geotiffy does not know";
    assert!(error.contains(unknown), "{error}");
    let service = serde_json::json!({ "service": "openstreetmap" });
    let error = refused(&|layer| {
        *layer = serde_json::json!({ "name": "Streets", "shown": true, "opacity": 1.0,
            "basemap": service, "heights_from": "ellipsoid" });
    });
    assert!(
        error.ends_with("layer 1 says what its heights count from, and is not a raster"),
        "{error}"
    );
}

#[test]
fn a_layer_is_drawn_only_at_its_scales_and_only_then_older_programs_refuse_the_project() {
    let (folder, file, mut project) = survey();
    project.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert!(document["geotiffy_project"].as_u64().unwrap() < 7);
    assert!(document["layers"][0].get("scales").is_none());

    let web = Web::new(None);
    // Of the same size, which hiding the finest layer would change.
    let draw = |project: &Project, side: usize| {
        let drawn = project.draw(PictureSize::Exactly(side, side), &web, &[], &mut go_on);
        drawn.unwrap().drawing.picture
    };
    let mut without_hills = project.clone();
    without_hills.layers[0].is_visible = false;
    // The view is 400 m wide: 200 pixels of 2 m are 1:7560 on the ground, and 100 of 4 m 1:15120.
    let (near, far) = (draw(&project, 200), draw(&project, 100));
    let (near_without, far_without) = (draw(&without_hills, 200), draw(&without_hills, 100));
    assert!(near.rgba != near_without.rgba && far.rgba != far_without.rgba);
    project.layers[0].scales = Scales {
        closest: None,
        farthest: Some(10_000.0),
    };
    assert_eq!(draw(&project, 200).rgba, near.rgba);
    assert_eq!(draw(&project, 100).rgba, far_without.rgba);
    let mut from_afar = project.clone();
    from_afar.layers[0].scales = Scales {
        closest: Some(10_000.0),
        farthest: None,
    };
    assert_eq!(draw(&from_afar, 200).rgba, near_without.rgba);
    assert_eq!(draw(&from_afar, 100).rgba, far.rgba);
    // Both ends count.
    from_afar.layers[0].scales.farthest = Some(12_000.0);
    assert_eq!(draw(&from_afar, 100).rgba, far_without.rgba);

    project.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(document["geotiffy_project"], 7);
    assert_eq!(
        document["layers"][0]["scales"],
        serde_json::json!({ "farthest": 10_000.0 })
    );
    assert!(document["layers"][1].get("scales").is_none());
    assert_eq!(Project::load(&file).unwrap(), project);

    let hostile = folder.path().join("hostile.geotiffy");
    for (scales, message) in [
        (
            serde_json::json!({ "closest": -1.0 }),
            "has a scale that is not a number above 0 and up to a million million",
        ),
        (
            serde_json::json!({ "farthest": 1e13 }),
            "has a scale that is not a number above 0 and up to a million million",
        ),
        (
            serde_json::json!({ "closest": 20_000.0, "farthest": 10_000.0 }),
            "is shown from a closest scale that is farther than its farthest",
        ),
    ] {
        let mut changed = document.clone();
        changed["layers"][0]["scales"] = scales;
        fs::write(&hostile, changed.to_string()).unwrap();
        let error = Project::load(&hostile).unwrap_err().to_string();
        assert!(error.ends_with(&format!("layer 1 {message}")), "{error}");
    }
    project.layers[0].scales.closest = Some(0.0);
    let error = project.save(&hostile, true).unwrap_err().to_string();
    assert!(
        error.ends_with(
            "layer 1 has a scale that is not a number above 0 and up to a million million"
        ),
        "{error}"
    );
}

#[test]
fn a_picture_can_have_an_exact_size_and_a_map_without_a_system_gets_that_of_its_lowest_raster() {
    let (folder, _file, mut project) = survey();
    let web = Web::new(None);
    let mut add = |place: usize, name: &str, write: &dyn Fn(&Path)| {
        let file = folder.path().join(name);
        write(&file);
        let style = Raster::open(&file).unwrap().first_style().unwrap();
        let layer = ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            name: name.into(),
            is_visible: true,
            opacity: 1.0,
            content: LayerContent::File {
                tiles: None,
                file,
                style,
                layer: None,
            },
        };
        project.layers.insert(place, layer);
    };
    // The first is in degrees, and lies in view. The last has no system, so it cannot give the map one.
    add(0, "degrees.tif", &|file| {
        test_files::write_hills(file, 4326, (-81.0, 40.649), (0.00001, -0.00001));
    });
    add(3, "nowhere.tif", &|file| {
        test_files::write_numbers(file, (2, 2), &[1_f32, 2.0, 3.0, 4.0]);
    });
    let draw = |project: &Project| {
        let drawn = project.draw(PictureSize::Exactly(200, 200), &web, &[], &mut go_on);
        drawn.unwrap().drawing.picture
    };
    let expected = draw(&project);
    project.crs = None;
    assert!(draw(&project) == expected, "the layers lie elsewhere");
    project.layers[0].is_visible = false;
    assert!(draw(&project) != expected, "the layer in degrees is seen");

    let wide = project.draw(PictureSize::Exactly(700, 30), &web, &[], &mut go_on);
    let picture = wide.unwrap().drawing.picture;
    assert_eq!((picture.width, picture.height), (700, 30));
}

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

/// A service that a user added, with a key, served from 127.0.0.1.
fn own_service(server: &TileServer) -> Service {
    Service::own(
        "My tiles",
        &format!("{}?key=secret", server.url()),
        18,
        "© my tiles",
    )
    .unwrap()
}

fn basemap_layer(service: Service) -> ProjectLayer {
    ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        name: service.name.clone(),
        is_visible: true,
        opacity: 1.0,
        content: LayerContent::Basemap(service),
    }
}

#[test]
fn a_project_keeps_its_basemaps_without_the_key_of_a_service_a_user_added() {
    let (_folder, file, mut project) = survey();
    project.save(&file, false).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains(r#""geotiffy_project": 1,"#),
        "read by versions before basemaps: {text}"
    );

    let server = TileServer::of_tiles();
    let osm = Service::find("openstreetmap").unwrap();
    project.layers.insert(1, basemap_layer(osm));
    project.layers.push(basemap_layer(own_service(&server)));
    project.save(&file, true).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""geotiffy_project": 2,"#), "{text}");
    assert!(text.contains(r#""service": "openstreetmap""#), "{text}");
    assert!(!text.contains("secret"), "{text}");

    let opened = Project::load(&file).unwrap();
    assert_eq!(opened.layers[..3], project.layers[..3]);
    let LayerContent::Basemap(kept) = &opened.layers[3].content else {
        panic!("{:?}", opened.layers[3]);
    };
    let without_key = Service {
        url: server.url(),
        ..own_service(&server)
    };
    assert_eq!(*kept, without_key);
}

#[test]
fn a_project_draws_a_basemap_under_its_rasters_only_from_a_service_this_computer_knows() {
    let (_folder, _file, mut project) = survey();
    project.layers.remove(0);
    let server = TileServer::of_tiles();
    let service = own_service(&server);
    project.layers.push(basemap_layer(service.clone()));
    // As a project that was saved keeps it, without its key.
    let mut kept = project.clone();
    if let LayerContent::Basemap(service) = &mut kept.layers[1].content {
        service.url = server.url();
    }
    let web = Web::new(None);

    let unknown = kept.draw(1000, &web, &[], &mut go_on).unwrap();
    assert!(server.requests().is_empty());
    assert_eq!(unknown.notes.len(), 1, "{:?}", unknown.notes);
    assert!(
        unknown.notes[0].starts_with("the basemap My tiles is left out"),
        "{:?}",
        unknown.notes
    );
    assert!(unknown.credits.is_empty());

    // A service of the same name at another address is another service, and so is one of another name.
    let elsewhere = Service {
        url: "https://elsewhere.example/{z}/{x}/{y}.png?key=secret".into(),
        ..service.clone()
    };
    let renamed = Service {
        name: "Other tiles".into(),
        ..service.clone()
    };
    let other = kept
        .draw(1000, &web, &[elsewhere, renamed], &mut go_on)
        .unwrap();
    assert!(server.requests().is_empty());
    assert_eq!(other.notes, unknown.notes);

    let known = kept
        .draw(1000, &web, std::slice::from_ref(&service), &mut go_on)
        .unwrap();
    assert!(known.notes.is_empty(), "{:?}", known.notes);
    assert_eq!(known.credits, ["© my tiles"]);
    let requests = server.requests();
    assert!(!requests.is_empty());
    assert!(
        requests
            .iter()
            .all(|request| request.path.ends_with("?key=secret"))
    );

    // Beside the raster the tiles show, and on it the raster.
    let crs = project.crs.clone().unwrap();
    let view = project.view.unwrap();
    let picture = &known.drawing.picture;
    let basemap = Basemap::new(service, &crs).unwrap();
    let level = basemap.level(view, picture.width, picture.height).unwrap();
    let mut tiles = Tiles::default();
    for number in basemap.needed(view, picture.width, picture.height, level) {
        let rgba = (0..256)
            .flat_map(|row| (0..256).map(move |column| (column, row)))
            .flat_map(|(column, row)| tile_colour(number.level, number.x, number.y, column, row))
            .collect();
        let tile = Picture {
            width: 256,
            height: 256,
            rgba,
        };
        tiles.insert(number, Some(std::sync::Arc::new(tile)));
    }
    let under = (basemap.draw(view, picture.width, picture.height, level, &tiles)).unwrap();
    let alone = project.layers.remove(1);
    let raster = project
        .draw(1000, &web, &[], &mut go_on)
        .unwrap()
        .drawing
        .picture;
    project.layers.push(alone);
    let (mut beside, mut on) = (0, 0);
    for at in (0..picture.rgba.len()).step_by(4) {
        let expected = match raster.rgba[at + 3] {
            0 => &under.rgba[at..at + 4],
            255 => &raster.rgba[at..at + 4],
            _ => continue,
        };
        assert_eq!(&picture.rgba[at..at + 4], expected, "pixel {}", at / 4);
        match raster.rgba[at + 3] {
            0 => beside += 1,
            _ => on += 1,
        }
    }
    assert!(
        beside > 1000 && on > 1000,
        "{beside} beside, {on} on the raster"
    );

    // A raster alone over the same tiles looks the same.
    let ProjectLayer {
        content: LayerContent::File { file, style, .. },
        ..
    } = &project.layers[0]
    else {
        unreachable!("it is a file");
    };
    let hills = PlacedRaster::new(Raster::open(file).unwrap(), Some(&crs)).unwrap();
    let style = hills.find_ranges(style, view).unwrap();
    let own = own_service(&server);
    let size = (picture.width, picture.height);
    let alone = (hills.draw_over(&own, Some(&crs), &style, view, size, &web, &mut go_on)).unwrap();
    assert!(alone.drawing.picture == *picture && alone.credits == known.credits);

    // Tiles that cannot be downloaded are left out, and said so.
    let failing = TileServer::start(|_| test_files::tile_server::Reply::new(500, Vec::new()));
    let service = own_service(&failing);
    if let LayerContent::Basemap(kept) = &mut project.layers[1].content {
        *kept = service.clone();
    }
    let missing = project.draw(1000, &web, &[service], &mut go_on).unwrap();
    assert_eq!(missing.notes.len(), 1, "{:?}", missing.notes);
    let note = &missing.notes[0];
    assert!(
        note.contains("tiles of My tiles are missing: cannot download tile"),
        "{note}"
    );
    assert!(
        missing.credits.is_empty(),
        "no tile shows, so none is credited"
    );
}

/// A layer of a GeoJSON file in degrees, with one polygon over these corners of the survey's map.
fn field_layer(folder: &Path, corners: &[(f64, f64)]) -> ProjectLayer {
    let (utm, degrees) = (Crs::from_epsg(UTM).unwrap(), Crs::from_epsg(4326).unwrap());
    let mut ring = convert_points(&utm, &degrees, corners).unwrap();
    ring.push(ring[0]);
    let ring: Vec<String> = (ring.iter())
        .map(|corner| {
            let (x, y) = corner.unwrap();
            format!("[{x}, {y}]")
        })
        .collect();
    let file = folder.join("field.geojson");
    let text = format!(
        r#"{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Polygon", "coordinates": [[{}]]}}}}"#,
        ring.join(", ")
    );
    fs::write(&file, text).unwrap();
    ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        content: LayerContent::Vector {
            file,
            style: VectorStyle {
                colour: [255, 0, 255],
                width: 2.0,
                size: 6.0,
                fill: 1.0,
                ..VectorStyle::nth(0)
            },
            assumed: None,
            table: None,
            layer: None,
        },
        name: "Field".into(),
        is_visible: true,
        opacity: 1.0,
    }
}

/// The west half of what the survey's project has in view.
const WEST_HALF: [(f64, f64); 4] = [
    (500_050.0, 4_499_500.0),
    (500_250.0, 4_499_500.0),
    (500_250.0, 4_499_900.0),
    (500_050.0, 4_499_900.0),
];

#[test]
fn a_project_keeps_its_vector_layers_and_only_then_older_programs_refuse_it() {
    let (folder, file, mut project) = survey();
    project.save(&file, false).unwrap();
    let version = |file: &Path| {
        let text = fs::read_to_string(file).unwrap();
        let document: serde_json::Value = serde_json::from_str(&text).unwrap();
        document["geotiffy_project"].as_u64().unwrap()
    };
    assert_eq!(version(&file), 1);

    project
        .layers
        .insert(0, field_layer(folder.path(), &WEST_HALF));
    let LayerContent::Vector { assumed, .. } = &mut project.layers[0].content else {
        panic!()
    };
    *assumed = Some(Crs::from_epsg(4326).unwrap());
    project.save(&file, true).unwrap();
    assert_eq!(version(&file), 3);
    assert_eq!(Project::load(&file).unwrap(), project);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""file": "field.geojson""#), "{text}");
    assert!(text.contains("\"colour\": \"#ff00ff\""), "{text}");

    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut document: serde_json::Value = serde_json::from_str(&text).unwrap();
        change(&mut document["layers"][0]);
        fs::write(&file, document.to_string()).unwrap();
        Project::load(&file).unwrap_err().to_string()
    };
    // The shape of its points and the rule for its colours are kept too, and only written when there are any.
    assert!(
        !text.contains("shape") && !text.contains("colour_by"),
        "{text}"
    );
    let rules = [
        ColourBy::Ramp {
            of: Quantity::Height,
            ramp: Ramp::Batlow,
            is_reversed: true,
            low: 0.0,
            high: 12.5,
        },
        ColourBy::Classes {
            of: Quantity::Column("yield".into()),
            ramp: Ramp::Viridis,
            is_reversed: false,
            split: Split::EqualCounts,
            limits: vec![1.0, 2.0],
        },
        ColourBy::Values {
            column: "kind".into(),
            values: vec![
                (Key::Text("oak".into()), [1, 2, 3]),
                (Key::Whole(7), [4, 5, 6]),
            ],
            others: [7, 8, 9],
        },
    ];
    for rule in rules {
        let mut shaped = project.clone();
        let LayerContent::Vector { style, .. } = &mut shaped.layers[0].content else {
            panic!()
        };
        (style.shape, style.colours) = (PointShape::Diamond, rule);
        shaped.save(&file, true).unwrap();
        assert_eq!(Project::load(&file).unwrap(), shaped);
        let kept = fs::read_to_string(&file).unwrap();
        assert!(
            kept.contains(r#""shape": "diamond""#) && kept.contains("colour_by"),
            "{kept}"
        );
    }
    // Where the 3D view draws them is kept as well, in the version that has the 3D view, and only written when it is not
    // at their heights.
    assert!(!text.contains("in_3d"), "{text}");
    for in_3d in [
        In3d::OnGround,
        In3d::Raised(Raise::Column("storeys".into())),
        In3d::Raised(Raise::By(3.5)),
    ] {
        let mut raised = project.clone();
        let LayerContent::Vector { style, .. } = &mut raised.layers[0].content else {
            panic!()
        };
        style.in_3d = in_3d;
        raised.save(&file, true).unwrap();
        assert_eq!(version(&file), 5);
        assert_eq!(Project::load(&file).unwrap(), raised);
    }
    let both = refused(&|layer| {
        layer["vector"]["in_3d"] = serde_json::json!({"on_ground": true, "raised_by": 2})
    });
    assert!(
        both.contains("layer 1 says in more than one way where the 3D view draws it"),
        "{both}"
    );
    let shape = refused(&|layer| layer["vector"]["shape"] = "star".into());
    assert!(
        shape.contains("layer 1 has points of a shape that this version of Geotiffy does not know"),
        "{shape}"
    );
    let rule = refused(&|layer| {
        layer["vector"]["colour_by"] = serde_json::json!({"ramp": "grey", "range": [2, 1]})
    });
    assert!(
        rule.contains("layer 1 gives colours by a rule that makes no sense"),
        "{rule}"
    );

    let named = refused(&|layer| layer["file"] = "field.tif".into());
    assert!(
        named.contains(
            "layer 1 has the look of points, lines and polygons, but its file is not named as one"
        ),
        "{named}"
    );
    let colour = refused(&|layer| layer["vector"]["colour"] = "magenta".into());
    assert!(
        colour.contains("layer 1 has a colour that is not written as #rrggbb"),
        "{colour}"
    );
    for (name, value) in [
        ("fill", 1.5),
        ("line_width", -1.0),
        ("point_size", 1e9),
        ("fill", f64::NAN),
    ] {
        let numbers = refused(&|layer| layer["vector"][name] = value.into());
        assert!(numbers.contains("damaged"), "{name}: {numbers}");
    }
    // What could not be opened again is not written either, and the project that was there stays.
    fs::write(&file, &text).unwrap();
    for change in [
        (|style: &mut VectorStyle, _: &mut f32| style.width = 150.0)
            as fn(&mut VectorStyle, &mut f32),
        |style, _| style.size = f32::NAN,
        |style, _| style.fill = -0.5,
        |style, _| style.in_3d = In3d::Raised(Raise::By(-1.0)),
        |_, opacity| *opacity = f32::INFINITY,
    ] {
        let mut project = project.clone();
        let layer = &mut project.layers[0];
        let LayerContent::Vector { style, .. } = &mut layer.content else {
            panic!()
        };
        change(style, &mut layer.opacity);
        let error = project.save(&file, true).unwrap_err().to_string();
        assert!(
            error.contains("layer 1 has an opacity, a width or a size that makes no sense"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }

    let both = refused(&|layer| layer["style"] = serde_json::json!({}));
    assert!(
        both.contains("damaged") || both.contains("neither"),
        "{both}"
    );
}

#[test]
fn a_project_draws_its_vector_layers_among_the_others_in_the_system_of_the_map() {
    let (folder, _file, mut project) = survey();
    project
        .layers
        .insert(0, field_layer(folder.path(), &WEST_HALF));
    let draw = |project: &Project| {
        let drawn = project.draw(100, &Web::new(None), &[], &mut go_on).unwrap();
        assert_eq!(drawn.notes, [""; 0]);
        drawn.drawing.picture
    };
    let pixel = |picture: &Picture, column: usize, row: usize| {
        let at = (row * picture.width + column) * 4;
        <[u8; 4]>::try_from(&picture.rgba[at..at + 4]).unwrap()
    };
    let field = [255, 0, 255, 255];
    let picture = draw(&project);
    assert_eq!((picture.width, picture.height), (100, 100));
    assert_eq!(pixel(&picture, 25, 50), field);
    assert_ne!(pixel(&picture, 75, 50), field);
    // Its edge lies where the map says, although the file is in degrees: to a pixel, which is 4 m here.
    assert_eq!(pixel(&picture, 48, 50), field);
    assert_ne!(pixel(&picture, 52, 50), field);

    // Below the hills, which hide half of it.
    let below = {
        let mut project = project.clone();
        let layer = project.layers.remove(0);
        project.layers.push(layer);
        draw(&project)
    };
    let [red, green, blue, _] = pixel(&below, 25, 50);
    assert!(red < 255 && green > 0 && blue < 255, "{red} {green} {blue}");

    // Alone and without a view, it sets the system of the map, and all of it is drawn.
    let alone = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: None,
        view: None,
        layers: vec![project.layers[0].clone()],
    };
    let picture = draw(&alone);
    assert_eq!(
        pixel(&picture, picture.width / 2, picture.height / 2),
        field
    );

    // Shown twice, the file is read and placed once, and both layers are drawn.
    let twice = {
        let mut project = alone.clone();
        let mut again = project.layers[0].clone();
        again.opacity = 0.5;
        project.layers.push(again);
        draw(&project)
    };
    // Where the field hides all below it: the soft edge of its outline, in the margin of the picture, is drawn twice.
    let solid = |picture: &Picture| -> Vec<[u8; 4]> { picture.rgba.as_chunks::<4>().0.to_vec() };
    let (once, twice) = (solid(&picture), solid(&twice));
    assert!(once.iter().filter(|it| it[3] == 255).count() > 5000);
    for (once, twice) in once.iter().zip(&twice).filter(|(once, _)| once[3] == 255) {
        assert_eq!(once, twice);
    }

    // Stopped while a file is read, it ends.
    let stopped = alone.draw(100, &Web::new(None), &[], &mut |_| ControlFlow::Break(()));
    assert!(stopped.unwrap_err().is_cancelled());

    fs::remove_file(folder.path().join("field.geojson")).unwrap();
    let gone = project
        .draw(100, &Web::new(None), &[], &mut go_on)
        .unwrap_err();
    assert!(gone.to_string().contains("field.geojson"), "{gone}");
}

/// A single point has neither width nor height, and a project that shows nothing else is still drawn.
#[test]
fn a_project_of_a_single_point_is_drawn_around_it() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("point.geojson");
    fs::write(&file, r#"{"type": "Point", "coordinates": [3.5, 45.25]}"#).unwrap();
    let project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: None,
        view: None,
        layers: vec![ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            content: LayerContent::Vector {
                file,
                style: VectorStyle::nth(0),
                assumed: None,
                table: None,
                layer: None,
            },
            name: "Point".into(),
            is_visible: true,
            opacity: 1.0,
        }],
    };
    let drawn = project.draw(64, &Web::new(None), &[], &mut go_on).unwrap();
    let picture = drawn.drawing.picture;
    assert_eq!((picture.width, picture.height), (64, 64));
    assert_eq!(picture.rgba[(32 * 64 + 32) * 4 + 3], 255);
    assert_eq!(picture.rgba[3], 0);
}

fn one_vector_layer(file: PathBuf) -> Project {
    Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: None,
        view: None,
        layers: vec![ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            content: LayerContent::Vector {
                file,
                style: VectorStyle::nth(0),
                assumed: None,
                table: None,
                layer: None,
            },
            name: "Features".into(),
            is_visible: true,
            opacity: 1.0,
        }],
    }
}

#[test]
fn a_file_without_anything_that_has_a_place_is_named_when_nothing_else_is_drawn() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("empty.geojson");
    fs::write(
        &file,
        r#"{"type": "Feature", "properties": {"name": "nowhere"}, "geometry": null}"#,
    )
    .unwrap();
    let project = one_vector_layer(file);
    let error = project
        .draw(64, &Web::new(None), &[], &mut go_on)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("empty.geojson") && error.contains("it holds no points, lines or polygons"),
        "{error}"
    );
}

/// Points lie on the very edge of all that a file covers, and are as wide as any other.
#[test]
fn a_picture_of_everything_has_room_for_the_points_on_its_edge() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("corners.geojson");
    fs::write(
        &file,
        r#"{"type": "MultiPoint", "coordinates": [[3.0, 45.0], [4.0, 46.0]]}"#,
    )
    .unwrap();
    let drawn = one_vector_layer(file)
        .draw(100, &Web::new(None), &[], &mut go_on)
        .unwrap();
    let picture = drawn.drawing.picture;
    assert_eq!((picture.width, picture.height), (100, 100));
    let is_drawn = |x: usize, y: usize| picture.rgba[(y * 100 + x) * 4 + 3] > 127;
    let covered = |columns: std::ops::Range<usize>, rows: std::ops::Range<usize>| {
        (rows.clone())
            .flat_map(|y| columns.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| is_drawn(x, y))
            .count()
    };
    // A disc 6 pixels across covers about 28 of them: each point is whole, in its corner.
    let (south_west, north_east) = (covered(0..50, 50..100), covered(50..100, 0..50));
    assert!(
        (24..=34).contains(&south_west) && (24..=34).contains(&north_east),
        "{south_west} {north_east}"
    );
    // And nothing of them touches the edge.
    let on_edge = covered(0..100, 0..1)
        + covered(0..100, 99..100)
        + covered(0..1, 0..100)
        + covered(99..100, 0..100);
    assert_eq!(on_edge, 0);
}

/// How a table was read belongs to the layer: the same file can be two layers, read in two ways.
#[test]
fn a_project_keeps_how_a_table_is_read_as_points_and_draws_it_so() {
    let folder = tempfile::tempdir().unwrap();
    let table = folder.path().join("points.txt");
    fs::write(&table, "0;0\n10,0;0\n").unwrap();
    let layer = |east: usize, north: usize| ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        content: LayerContent::Vector {
            file: table.clone(),
            style: VectorStyle::nth(0),
            assumed: None,
            table: Some(TableReading {
                separator: Separator::Semicolon,
                decimal: DecimalMark::Comma,
                has_header: false,
                east: TableColumn::Numbered(east),
                north: TableColumn::Numbered(north),
                height: None,
            }),
            layer: None,
        },
        name: "Points".into(),
        is_visible: true,
        opacity: 1.0,
    };
    let mut project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: None,
        view: None,
        layers: vec![layer(1, 2), layer(2, 1)],
    };
    // Points at the west and the east of the south from one layer, and at the north of the west from the other.
    let drawn = project.draw(64, &Web::new(None), &[], &mut go_on).unwrap();
    let picture = drawn.drawing.picture;
    assert_eq!((picture.width, picture.height), (64, 64));
    let is_drawn_in = |columns: std::ops::Range<usize>, rows: std::ops::Range<usize>| {
        rows.flat_map(|row| columns.clone().map(move |column| (column, row)))
            .any(|(column, row)| picture.rgba[(row * 64 + column) * 4 + 3] > 0)
    };
    let corners = [
        is_drawn_in(0..16, 0..16),
        is_drawn_in(48..64, 0..16),
        is_drawn_in(0..16, 48..64),
        is_drawn_in(48..64, 48..64),
    ];
    assert_eq!(corners, [true, false, true, true]);

    // Saved and opened again it is the same, with names where the table has a header.
    let LayerContent::Vector { table: kept, .. } = &mut project.layers[1].content else {
        panic!()
    };
    *kept = Some(TableReading {
        separator: Separator::Spaces,
        decimal: DecimalMark::Point,
        has_header: true,
        east: TableColumn::Named("Easting".into()),
        north: TableColumn::Numbered(3),
        height: Some(TableColumn::Named("z".into())),
    });
    let file = folder.path().join("points.geotiffy");
    project.save(&file, false).unwrap();
    assert_eq!(Project::load(&file).unwrap(), project);
    let text = fs::read_to_string(&file).unwrap();
    let document: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(document["geotiffy_project"], 3);
    assert_eq!(
        document["layers"][0]["vector"]["table"],
        serde_json::json!({ "separator": "semicolon", "decimal": "comma", "header": false, "east": 1, "north": 2 })
    );
    assert_eq!(
        document["layers"][1]["vector"]["table"],
        serde_json::json!({ "separator": "spaces", "decimal": "point", "header": true, "east": "Easting", "north": 3, "height": "z" })
    );
    // The table has no such header now: the layer cannot be drawn, and the message says what is missing.
    let error = project
        .draw(64, &Web::new(None), &[], &mut go_on)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("points.txt") && error.contains("it has no column Easting"),
        "{error}"
    );

    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut document = document.clone();
        change(&mut document["layers"][0]);
        fs::write(&file, document.to_string()).unwrap();
        Project::load(&file).unwrap_err().to_string()
    };
    for (change, reason) in [
        (
            &(|layer: &mut serde_json::Value| layer["file"] = "points.geojson".into())
                as &dyn Fn(&mut serde_json::Value),
            "its file is not named as a table of text",
        ),
        (
            &|layer| layer["file"] = "points.tif".into(),
            "its file is not named as one of those",
        ),
        (
            &|layer| layer["vector"]["table"]["east"] = "x".into(),
            "which has no header",
        ),
        (
            &|layer| layer["vector"]["table"]["north"] = 0.into(),
            "from 0, and not from 1",
        ),
        (
            &|layer| layer["vector"]["table"]["separator"] = "dots".into(),
            "a separator that is not known",
        ),
        (
            &|layer| layer["vector"]["table"]["decimal"] = ";".into(),
            "a decimal mark that is not known",
        ),
        (
            &|layer| layer["vector"]["table"]["east"] = "x".repeat(10_000).into(),
            "too long a name",
        ),
    ] {
        let error = refused(change);
        assert!(
            error.contains("layer 1") && error.contains(reason),
            "{reason}: {error}"
        );
    }
    assert!(
        refused(&|layer| layer["vector"]["table"]["more"] = 1.into()).contains("points.geotiffy")
    );
}

fn live_layer(name: &str, recipe: Recipe, sources: &[(&str, usize)]) -> ProjectLayer {
    ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        name: name.into(),
        is_visible: true,
        opacity: 1.0,
        content: LayerContent::Live {
            recipe,
            sources: (sources.iter())
                .map(|(name, place)| (name.to_string(), *place))
                .collect(),
            style: Style::grey(geotiffy_core::Channel::new(1, geotiffy_core::Rule::USUAL)),
        },
    }
}

fn terrain(terrain: Terrain) -> Recipe {
    Recipe::Terrain {
        band: 1,
        terrain,
        over: None,
    }
}

fn formula(text: &str) -> Recipe {
    Recipe::Formula(Formula::parse(text).unwrap())
}

/// Over the hills of the survey: a formula over them and a live layer below it, and that live layer, a hillshade of them.
fn with_live() -> (TempDir, PathBuf, Project) {
    let (folder, file, mut project) = survey();
    let light = Light {
        direction: 300.0,
        height: 40.0,
        exaggeration: 2.0,
        from_several_sides: true,
    };
    let lives = [
        live_layer(
            "Difference",
            formula("hills - \"shade@1\""),
            &[("hills", 2), ("shade", 1)],
        ),
        live_layer("Shade", terrain(Terrain::Hillshade(light)), &[("Hills", 2)]),
    ];
    project.layers.splice(0..0, lives);
    (folder, file, project)
}

#[test]
fn a_project_keeps_its_live_layers_and_only_then_older_programs_refuse_it() {
    let (folder, file, project) = with_live();
    project.save(&file, false).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let document: serde_json::Value = serde_json::from_str(&text).unwrap();
    // 0.1.0 reads version 3 at most.
    assert_eq!(document["geotiffy_project"], 4);
    assert_eq!(Project::load(&file).unwrap(), project);
    let sources = serde_json::json!([{"layer": 3, "name": "hills"}, {"layer": 2, "name": "shade"}]);
    assert_eq!(document["layers"][0]["live"]["sources"], sources);
    assert_eq!(
        document["layers"][1]["live"]["light"]["several_sides"],
        true
    );
    for kind in [
        Terrain::Slope { in_percent: true },
        Terrain::Slope { in_percent: false },
        Terrain::Aspect,
        Terrain::Ruggedness,
        Terrain::Roughness,
        Terrain::Position,
    ] {
        let mut other = project.clone();
        let LayerContent::Live { recipe, .. } = &mut other.layers[1].content else {
            panic!()
        };
        *recipe = Recipe::Terrain {
            band: 1,
            terrain: kind,
            over: None,
        };
        other.save(&file, true).unwrap();
        assert_eq!(Project::load(&file).unwrap(), other, "{kind:?}");
    }

    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed["layers"]);
        let hostile = folder.path().join("hostile.geotiffy");
        fs::write(&hostile, changed.to_string()).unwrap();
        let error = Project::load(&hostile).unwrap_err().to_string();
        let start = format!("cannot open the project {}: ", hostile.display());
        error.strip_prefix(&start).expect(&error).to_owned()
    };
    type Change<'a> = &'a dyn Fn(&mut serde_json::Value);
    let cases: Vec<(Change, &str)> = vec![
        (
            &|layers| layers[1]["live"]["sources"][0]["layer"] = 9.into(),
            "layer 2 is worked out from a layer that is not in the project",
        ),
        (
            &|layers| layers[1]["live"]["sources"][0]["layer"] = 0.into(),
            "layer 2 is worked out from a layer that is not in the project",
        ),
        (
            &|layers| {
                layers[3] = serde_json::json!({"name": "Streets", "shown": true, "opacity": 1.0, "basemap": {"service": "openstreetmap"}});
                layers[1]["live"]["sources"][0]["layer"] = 4.into();
            },
            "layer 2 is worked out from a layer that is not a raster",
        ),
        (
            &|layers| layers[1]["live"]["sources"][0]["layer"] = 2.into(),
            "layer 2 is worked out from itself, directly or through other layers",
        ),
        (
            &|layers| layers[1]["live"]["sources"][0]["layer"] = 1.into(),
            "is worked out from itself, directly or through other layers",
        ),
        (
            &|layers| layers[1]["live"]["sources"][0]["name"] = "".into(),
            "layer 2 calls a layer that it is worked out from by no name, or too long a one",
        ),
        (
            &|layers| layers[0]["live"]["formula"] = "hills +".into(),
            "layer 1 has a formula that cannot be read, at character",
        ),
        (
            &|layers| layers[0]["live"]["formula"] = "nothing * 2".into(),
            "layer 1 has a formula that does not suit the layers it is worked out from, at character 1: no file is called nothing",
        ),
        (
            &|layers| layers[0]["live"]["formula"] = "hills * 2".into(),
            "layer 1 is worked out from a layer that its formula does not use",
        ),
        (
            &|layers| layers[0]["live"]["band"] = 1.into(),
            "layer 1 has a formula with the settings of a terrain",
        ),
        (
            &|layers| layers[0]["live"]["terrain"] = "slope".into(),
            "layer 1 is worked out neither by a formula nor as a terrain",
        ),
        (
            &|layers| {
                let more = layers[1]["live"]["sources"][0].clone();
                layers[1]["live"]["sources"]
                    .as_array_mut()
                    .unwrap()
                    .push(more);
            },
            "layer 2 is a terrain, which is worked out from one layer",
        ),
        (
            &|layers| layers[1]["live"]["terrain"] = "curvature".into(),
            "layer 2 has a terrain that this version of Geotiffy does not know",
        ),
        (
            &|layers| layers[1]["live"]["percent"] = true.into(),
            "layer 2 has a terrain with settings that do not belong to it",
        ),
        (
            &|layers| layers[1]["live"]["light"] = serde_json::Value::Null,
            "layer 2 has a terrain with settings that do not belong to it",
        ),
        (
            &|layers| layers[1]["live"]["light"]["height"] = 0.into(),
            "layer 2 has a light that cannot be",
        ),
        (
            &|layers| layers[1]["live"]["band"] = 0.into(),
            "layer 2 counts the bands from 0, and not from 1",
        ),
        (
            &|layers| layers[1]["live"]["band"] = serde_json::Value::Null,
            "layer 2 has a terrain without the band of its heights",
        ),
        (
            &|layers| layers[1]["file"] = "hills.tif".into(),
            "layer 2 is neither a raster with its style, nor a vector file with its look, nor a basemap, nor a live layer",
        ),
        (
            &|layers| layers[1]["layer"] = "first".into(),
            "layer 2 names a raster of its file, but has no style of a raster, or no file",
        ),
        (
            &|layers| layers[1]["live"]["extra"] = 1.into(),
            "it is damaged: unknown field",
        ),
    ];
    for (change, expected) in cases {
        let error = refused(change);
        assert!(error.contains(expected), "{error}\nexpected: {expected}");
    }

    // What could not be opened again is not written either: a chain of live layers, each worked out from the one below
    // it, over the hills.
    let chain = |count: usize| {
        let lives = (0..count).map(|place| live_layer("Copy", formula("A"), &[("a", place + 1)]));
        let mut layers: Vec<ProjectLayer> = lives.collect();
        layers.push(project.layers[2].clone());
        Project {
            arranged: Default::default(),
            views: Default::default(),
            scene: None,
            crs: project.crs.clone(),
            view: project.view,
            layers,
        }
    };
    chain(16).save(&file, true).unwrap();
    let before = fs::read_to_string(&file).unwrap();
    let error = chain(17).save(&file, true).unwrap_err().to_string();
    assert!(
        error.ends_with("layer 1 is worked out through more than 16 live layers"),
        "{error}"
    );
    // Nor one that reads each layer below several times, which takes four times as long with each.
    let mut again = chain(5);
    for (place, layer) in again.layers.iter_mut().take(5).enumerate() {
        let sources = ["a", "b", "c", "d"].map(|name| (name, place + 1));
        *layer = live_layer("Sum", formula("A + B + C + D"), &sources);
    }
    let error = again.save(&file, true).unwrap_err().to_string();
    assert!(
        error.ends_with("layer 1 reads its files more than 1000 times, through other live layers"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
}

#[test]
fn a_project_draws_its_live_layers_from_the_files_of_their_sources_also_hidden_ones_above() {
    let (_folder, _file, survey) = survey();
    let hills = survey.layers[0].clone();
    let light = Light {
        direction: 315.0,
        height: 45.0,
        exaggeration: 1.0,
        from_several_sides: false,
    };
    // The shade lies above the formula that reads it, and both it and the hills are hidden.
    let mut shade = live_layer("Shade", terrain(Terrain::Hillshade(light)), &[("Hills", 2)]);
    shade.is_visible = false;
    let twice = live_layer("Twice", formula("A * 2"), &[("Shade", 0)]);
    let mut hidden = hills.clone();
    hidden.is_visible = false;
    let project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: survey.crs.clone(),
        view: survey.view,
        layers: vec![shade, twice, hidden],
    };

    // The same, made by hand.
    let source = Raster::open(hills.file().unwrap()).unwrap();
    let made_shade = Live::new(
        &terrain(Terrain::Hillshade(light)),
        &[Named {
            name: "Hills",
            raster: &source,
        }],
    )
    .unwrap();
    let shaded = made_shade.open().unwrap();
    let made_twice = Live::new(
        &formula("A * 2"),
        &[Named {
            name: "Shade",
            raster: &shaded,
        }],
    )
    .unwrap();
    let placed = PlacedRaster::new(made_twice.open().unwrap(), project.crs.as_ref()).unwrap();
    let view = project.view.unwrap();
    let style = placed
        .find_ranges(project.layers[1].style().unwrap(), view)
        .unwrap();
    let drawn = Drawn::Raster {
        raster: &placed,
        style: &style,
        opacity: 1.0,
        shade: None,
    };
    let expected = draw_map(&[drawn], view, 200, 200).unwrap().picture;

    let web = Web::new(None);
    let picture = project
        .draw(1000, &web, &[], &mut go_on)
        .unwrap()
        .drawing
        .picture;
    assert_eq!((picture.width, picture.height), (200, 200));
    assert_eq!(picture.rgba, expected.rgba);
    assert!(
        picture
            .rgba
            .chunks(4)
            .any(|pixel| pixel[..3] != expected.rgba[..3]),
        "a picture with more than one colour"
    );

    // Without the file of a source, it says which.
    drop((placed, made_twice, shaded, made_shade, source));
    fs::remove_file(hills.file().unwrap()).unwrap();
    let error = (project.draw(100, &web, &[], &mut go_on))
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with(&format!("cannot open {}", hills.file().unwrap().display())),
        "{error}"
    );
}

#[test]
fn a_project_keeps_the_shading_of_its_layers_and_draws_it_also_from_hidden_heights() {
    let (folder, file, mut project) = survey();
    project.save(&file, false).unwrap();
    let unshaded = project
        .draw(1000, &Web::new(None), &[], &mut go_on)
        .unwrap();
    // The lower hills shaded by the upper ones, which are hidden.
    let shade = Shade {
        band: 1,
        light: Light {
            direction: 300.0,
            height: 40.0,
            exaggeration: 2.0,
            from_several_sides: true,
        },
        strength: 0.7,
    };
    project.layers[1].shade = Some((0, shade));
    project.layers[0].is_visible = false;
    project.save(&file, true).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let document: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(document["geotiffy_project"], 4);
    let kept = serde_json::json!({"layer": 1, "band": 1, "strength": 0.7,
        "light": {"direction": 300.0, "height": 40.0, "exaggeration": 2.0, "several_sides": true}});
    assert_eq!(document["layers"][1]["shade"], kept);
    assert!(document["layers"][0].get("shade").is_none());
    assert_eq!(Project::load(&file).unwrap(), project);

    let open = |place: usize| {
        let raster = Raster::open(project.layers[place].file().unwrap()).unwrap();
        PlacedRaster::new(raster, project.crs.as_ref()).unwrap()
    };
    let (heights, lower) = (open(0), open(1));
    let view = project.view.unwrap();
    let style = (lower.find_ranges(project.layers[1].style().unwrap(), view)).unwrap();
    let drawn = Drawn::Raster {
        raster: &lower,
        style: &style,
        opacity: 1.0,
        shade: Some((&heights, shade)),
    };
    let expected = draw_map(&[drawn], view, 100, 100).unwrap().picture;
    let picture = (project
        .draw(1000, &Web::new(None), &[], &mut go_on)
        .unwrap())
    .drawing
    .picture;
    assert_eq!(picture.rgba, expected.rgba);
    assert_ne!(picture.rgba, unshaded.drawing.picture.rgba);

    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed["layers"]);
        let hostile = folder.path().join("hostile.geotiffy");
        fs::write(&hostile, changed.to_string()).unwrap();
        let error = Project::load(&hostile).unwrap_err().to_string();
        let start = format!("cannot open the project {}: ", hostile.display());
        error.strip_prefix(&start).expect(&error).to_owned()
    };
    let to_basemap = |layer: &mut serde_json::Value| {
        let shade = layer.get("shade").cloned();
        *layer = serde_json::json!({"name": "Streets", "shown": true, "opacity": 1.0, "basemap": {"service": "openstreetmap"}});
        if let Some(shade) = shade {
            layer["shade"] = shade;
        }
    };
    let basemap_below = |layers: &mut serde_json::Value| to_basemap(&mut layers[0]);
    let basemap_shaded = |layers: &mut serde_json::Value| {
        layers[0]["shade"] = layers[1]["shade"].clone();
        to_basemap(&mut layers[0]);
    };
    type Change<'a> = &'a dyn Fn(&mut serde_json::Value);
    let cases: Vec<(Change, &str)> = vec![
        (
            &|layers| layers[1]["shade"]["layer"] = 2.into(),
            "layer 2 is shaded by its own heights",
        ),
        (
            &|layers| layers[1]["shade"]["layer"] = 3.into(),
            "layer 2 is shaded by a layer that is not a raster of the project",
        ),
        (
            &|layers| layers[1]["shade"]["layer"] = 0.into(),
            "layer 2 is shaded by a layer that is not a raster of the project",
        ),
        (
            &basemap_below,
            "layer 2 is shaded by a layer that is not a raster of the project",
        ),
        (
            &basemap_shaded,
            "layer 1 is shaded, but only a raster can be",
        ),
        (
            &|layers| layers[1]["shade"]["strength"] = 2.into(),
            "layer 2 is shaded with a band, a light or a strength that makes no sense",
        ),
        (
            &|layers| layers[1]["shade"]["band"] = 0.into(),
            "layer 2 is shaded with a band, a light or a strength that makes no sense",
        ),
        (
            &|layers| layers[1]["shade"]["light"]["height"] = 0.into(),
            "layer 2 is shaded with a band, a light or a strength that makes no sense",
        ),
        (
            &|layers| layers[1]["shade"]["more"] = 1.into(),
            "it is damaged: unknown field",
        ),
    ];
    for (change, expected) in cases {
        let error = refused(change);
        assert!(error.contains(expected), "{error}\nexpected: {expected}");
    }

    // What could not be opened again is not written either.
    let mut itself = project.clone();
    itself.layers[1].shade = Some((1, shade));
    let error = itself.save(&file, true).unwrap_err().to_string();
    assert!(
        error.ends_with("layer 2 is shaded by its own heights"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), text);

    // Heights worked out while they are drawn, from hidden hills, shade too.
    let mut steeper = live_layer("Steeper", formula("A * 3"), &[("a", 2)]);
    steeper.is_visible = false;
    let mut hills = project.layers[0].clone();
    hills.is_visible = false;
    let with_live = Project {
        scene: None,
        layers: vec![steeper, project.layers[1].clone(), hills],
        ..project.clone()
    };
    let source = Raster::open(project.layers[0].file().unwrap()).unwrap();
    let named = [Named {
        name: "a",
        raster: &source,
    }];
    let made = Live::new(&formula("A * 3"), &named).unwrap();
    let steeper = PlacedRaster::new(made.open().unwrap(), project.crs.as_ref()).unwrap();
    let drawn = Drawn::Raster {
        raster: &lower,
        style: &style,
        opacity: 1.0,
        shade: Some((&steeper, shade)),
    };
    let expected = draw_map(&[drawn], view, 100, 100).unwrap().picture;
    let picture = (with_live
        .draw(1000, &Web::new(None), &[], &mut go_on)
        .unwrap())
    .drawing
    .picture;
    assert_eq!(picture.rgba, expected.rgba);
    assert_ne!(picture.rgba, unshaded.drawing.picture.rgba);
}

#[test]
fn terrain_over_a_distance_and_curvature_are_kept_and_only_then_programs_before_them_refuse_the_project()
 {
    let (folder, file, project) = with_live();
    let with = |recipe: Recipe| {
        let mut other = project.clone();
        let LayerContent::Live { recipe: kept, .. } = &mut other.layers[1].content else {
            panic!()
        };
        *kept = recipe;
        other
    };
    let slope = Terrain::Slope { in_percent: true };
    for (recipe, version) in [
        (
            Recipe::Terrain {
                band: 1,
                terrain: slope,
                over: Some(30.0),
            },
            6,
        ),
        (terrain(Terrain::MeanCurvature), 6),
        (terrain(Terrain::ProfileCurvature), 6),
        (terrain(Terrain::PlanCurvature), 6),
        (terrain(slope), 4),
    ] {
        let other = with(recipe.clone());
        other.save(&file, true).unwrap();
        let document: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(document["geotiffy_project"], version, "{recipe:?}");
        assert_eq!(Project::load(&file).unwrap(), other, "{recipe:?}");
    }

    let over = with(Recipe::Terrain {
        band: 1,
        terrain: slope,
        over: Some(30.0),
    });
    over.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(document["layers"][1]["live"]["over"], 30.0);
    let hostile = folder.path().join("hostile.geotiffy");
    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed["layers"]);
        fs::write(&hostile, changed.to_string()).unwrap();
        Project::load(&hostile).unwrap_err().to_string()
    };
    let error = refused(&|layers| layers[1]["live"]["over"] = (-5.0).into());
    assert!(
        error.ends_with("layer 2 has a distance that is not above 0"),
        "{error}"
    );
    let error = refused(&|layers| {
        layers[1]["live"]["terrain"] = "roughness".into();
        layers[1]["live"]["percent"] = false.into();
    });
    assert!(
        error.ends_with("layer 2 has a distance for a terrain that has none"),
        "{error}"
    );
    let error = refused(&|layers| layers[0]["live"]["over"] = 30.0.into());
    assert!(
        error.ends_with("layer 1 has a formula with the settings of a terrain"),
        "{error}"
    );
}

#[test]
fn a_statistic_around_each_pixel_is_kept_and_programs_before_it_refuse_the_project() {
    let (folder, file, project) = with_live();
    let mut other = project.clone();
    let LayerContent::Live { recipe, .. } = &mut other.layers[1].content else {
        panic!()
    };
    *recipe = Recipe::Around {
        band: 1,
        statistic: Statistic::Median,
        within: 25.0,
    };
    other.save(&file, true).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(document["geotiffy_project"], 6);
    let live = &document["layers"][1]["live"];
    assert_eq!(
        (&live["around"], &live["within"], &live["band"]),
        (&"median".into(), &25.0.into(), &1.into())
    );
    assert_eq!(Project::load(&file).unwrap(), other);

    let hostile = folder.path().join("hostile.geotiffy");
    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut changed = document.clone();
        change(&mut changed["layers"][1]["live"]);
        fs::write(&hostile, changed.to_string()).unwrap();
        Project::load(&hostile).unwrap_err().to_string()
    };
    for (change, message) in [
        (
            &(|live: &mut serde_json::Value| live["within"] = 0.0.into())
                as &dyn Fn(&mut serde_json::Value),
            "has a distance that is not above 0",
        ),
        (
            &|live: &mut serde_json::Value| live["around"] = "mode".into(),
            "has a statistic that this version of Geotiffy does not know",
        ),
        (
            &|live: &mut serde_json::Value| live["within"] = serde_json::Value::Null,
            "has a statistic without its distance",
        ),
        (
            &|live: &mut serde_json::Value| live["over"] = 30.0.into(),
            "has a statistic with the settings of a terrain",
        ),
        (
            &|live: &mut serde_json::Value| live["terrain"] = "slope".into(),
            "is worked out neither by a formula nor as a terrain",
        ),
    ] {
        let error = refused(change);
        assert!(error.ends_with(&format!("layer 2 {message}")), "{error}");
    }
}
