use std::fs;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Align, Atlas, Crs, Frame, Grid, ItemContent, LayerContent, LegendItem, MOST_LAYOUTS, MapItem,
    MapPlace, Marks, North, NorthArrowItem, Others, Page, PageItem, Paper, PictureItem, Project,
    ProjectLayer, ProjectLayout, Raster, ScaleBarItem, TextItem, Units,
};
use tempfile::TempDir;

const UTM: u32 = 32631;
/// The top left corner of the hills, and the size of their pixels.
const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);
const PIXEL: f64 = 10.0;

/// A project of the hills in UTM, viewing all of them, in a folder of its own.
fn hills() -> (TempDir, PathBuf, Project) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_hills(&file, UTM, CORNER, (PIXEL, -PIXEL));
    let raster = Raster::open(&file).unwrap();
    let style = raster.first_style().unwrap();
    let extent = geotiffy_core::PlacedRaster::new(raster, None)
        .unwrap()
        .extent();
    let project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: Some(Crs::from_epsg(UTM).unwrap()),
        view: Some(extent),
        layers: vec![ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            content: LayerContent::File {
                tiles: None,
                style,
                file,
                layer: None,
            },
            name: "Hills".into(),
            is_visible: true,
            opacity: 1.0,
        }],
    };
    let project_file = folder.path().join("map.geotiffy");
    (folder, project_file, project)
}

fn item(x: f64, y: f64, width: f64, height: f64, content: ItemContent<usize>) -> PageItem<usize> {
    PageItem {
        x,
        y,
        width,
        height,
        frame: None,
        background: None,
        content,
    }
}

fn map_item(name: &str, place: MapPlace) -> ItemContent<usize> {
    ItemContent::Map(MapItem {
        name: name.into(),
        place,
        theme: None,
        scale: None,
        follows: None,
        marks: None,
        grid: None,
    })
}

/// A page with an item of every kind.
fn every_kind(folder: &Path) -> ProjectLayout {
    let mut map = item(
        10.0,
        20.0,
        190.0,
        150.0,
        map_item("Map 1", MapPlace::View(1)),
    );
    map.frame = Some(Frame::default());
    map.background = Some([250, 250, 240, 255]);
    if let ItemContent::Map(map) = &mut map.content {
        map.scale = Some(25_000.0);
        map.grid = Some(Grid::default());
    }
    ProjectLayout {
        name: "Overview".into(),
        page: Page {
            paper: Paper::A4,
            landscape: true,
            margin: 12.5,
        },
        atlas: None,
        items: vec![
            map,
            item(
                10.0,
                175.0,
                60.0,
                25.0,
                ItemContent::Legend(LegendItem {
                    map: "Map 1".into(),
                    title: "Key".into(),
                    columns: 2,
                    left_out: vec![0],
                }),
            ),
            item(
                80.0,
                180.0,
                50.0,
                10.0,
                ItemContent::ScaleBar(ScaleBarItem {
                    map: "Map 1".into(),
                    units: Units::Imperial,
                }),
            ),
            item(
                140.0,
                180.0,
                15.0,
                15.0,
                ItemContent::NorthArrow(NorthArrowItem {
                    map: "Map 1".into(),
                    north: North::Grid,
                }),
            ),
            item(
                10.0,
                5.0,
                190.0,
                12.0,
                ItemContent::Text(TextItem {
                    text: "Hills\nprinted {date}".into(),
                    size: 18.0,
                    align: Align::Centre,
                    colour: [10, 20, 30, 255],
                    map: Some("Map 1".into()),
                }),
            ),
            item(
                170.0,
                180.0,
                20.0,
                20.0,
                ItemContent::Picture(PictureItem {
                    file: folder.join("pictures").join("logo.png"),
                }),
            ),
        ],
    }
}

fn saved(file: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
}

#[test]
fn a_project_keeps_its_layouts_with_every_kind_of_item_and_only_then_older_programs_refuse_it() {
    let (folder, file, mut project) = hills();
    project.save(&file, false).unwrap();
    assert!(saved(&file)["geotiffy_project"].as_u64().unwrap() < 9);
    assert!(saved(&file).get("layouts").is_none());
    let layout = every_kind(folder.path());
    project.arranged.layouts = vec![layout.clone()];
    project.save(&file, true).unwrap();
    let document = saved(&file);
    assert_eq!(document["geotiffy_project"], 9);
    // From the folder of the project, as the files of layers are.
    assert_eq!(
        document["layouts"][0]["items"][5]["picture"]["file"],
        "pictures/logo.png"
    );
    // Names as the rest of the file has them.
    assert!(document["layouts"][0]["items"][2]["scale_bar"].is_object());
    // Layers count from the top, from 1, as everywhere in the file.
    assert_eq!(
        document["layouts"][0]["items"][1]["legend"]["left_out"],
        serde_json::json!([1])
    );
    let opened = Project::load(&file).unwrap();
    assert_eq!(opened.arranged.layouts, [layout]);
}

/// Every kind of item, as an atlas of the first layer whose first map follows the feature, and a second map that marks it.
fn an_atlas(folder: &Path) -> ProjectLayout {
    let mut layout = every_kind(folder);
    layout.atlas = Some(Atlas {
        layer: 0,
        only: Some("height > 10".into()),
        order: Some("name".into()),
        descending: true,
        others: Others::Hidden,
    });
    if let ItemContent::Map(map) = &mut layout.items[0].content {
        map.follows = Some(25.0);
    }
    let mut locator = map_item("Where", MapPlace::View(1));
    if let ItemContent::Map(map) = &mut locator {
        map.marks = Some(Marks::of("Map 1"));
    }
    layout.items.push(item(150.0, 120.0, 40.0, 40.0, locator));
    layout
}

#[test]
fn a_project_keeps_an_atlas_its_map_that_follows_the_feature_and_one_that_marks_it() {
    let (folder, file, mut project) = hills();
    let layout = an_atlas(folder.path());
    project.arranged.layouts = vec![layout.clone()];
    project.save(&file, false).unwrap();
    let document = saved(&file);
    let atlas = &document["layouts"][0]["atlas"];
    // Layers count from the top, from 1, as everywhere in the file.
    assert_eq!(
        atlas,
        &serde_json::json!({"layer": 1, "only": "height > 10", "order": "name", "descending": true, "others": "hidden"})
    );
    assert_eq!(document["layouts"][0]["items"][0]["map"]["follows"], 25.0);
    assert_eq!(
        document["layouts"][0]["items"][6]["map"]["marks"],
        serde_json::json!({"map": "Map 1", "colour": [215, 25, 28, 255], "width": 1.5})
    );
    assert_eq!(Project::load(&file).unwrap().arranged.layouts, [layout]);
    // What is left out is as at first.
    let mut written = document.clone();
    written["layouts"][0]["atlas"] = serde_json::json!({"layer": 1});
    written["layouts"][0]["items"][6]["map"]["marks"] = serde_json::json!({"map": "Map 1"});
    fs::write(&file, written.to_string()).unwrap();
    let opened = Project::load(&file).unwrap();
    let opened = &opened.arranged.layouts[0];
    let atlas = opened.atlas.as_ref().unwrap();
    assert_eq!(
        (&atlas.only, &atlas.order, atlas.descending, atlas.others),
        (&None, &None, false, Others::Faded)
    );
    let ItemContent::Map(locator) = &opened.items[6].content else {
        panic!()
    };
    assert_eq!(locator.marks, Some(Marks::of("Map 1")));
    // A layout without them is saved without them.
    project.arranged.layouts = vec![every_kind(folder.path())];
    project.save(&file, true).unwrap();
    let document = saved(&file);
    assert!(document["layouts"][0].get("atlas").is_none());
    assert!(
        document["layouts"][0]["items"][0]["map"]
            .get("follows")
            .is_none()
    );
    assert!(
        document["layouts"][0]["items"][0]["map"]
            .get("marks")
            .is_none()
    );
}

#[test]
fn an_atlas_whose_layer_has_no_name_in_the_other_list_is_left_out() {
    let folder = tempfile::tempdir().unwrap();
    let layout = an_atlas(folder.path());
    let kept = layout.clone().with_layers(|place| Some(place + 3));
    assert_eq!(kept.atlas.unwrap().layer, 3);
    let gone = layout.with_layers(|place: usize| (place > 0).then_some(place));
    assert_eq!(gone.atlas, None);
    // The rest stays: the map still follows a feature once the layout is an atlas again.
    assert!(gone.following_map().is_some());
}

#[test]
fn a_page_has_the_size_of_its_paper_upright_or_across() {
    let page = |paper, landscape| Page {
        paper,
        landscape,
        margin: 10.0,
    };
    assert_eq!(page(Paper::A4, false).size(), (210.0, 297.0));
    assert_eq!(page(Paper::A4, true).size(), (297.0, 210.0));
    assert_eq!(page(Paper::Letter, true).size(), (279.4, 215.9));
    let own = Paper::Own {
        width: 400.0,
        height: 100.0,
    };
    assert_eq!(page(own, false).size(), (400.0, 100.0));
    assert_eq!(page(own, true).size(), (400.0, 100.0));
    let own = Paper::Own {
        width: 100.0,
        height: 400.0,
    };
    assert_eq!(page(own, true).size(), (400.0, 100.0));
    assert_eq!(Paper::of_name("a3"), Some(Paper::A3));
}

#[test]
fn a_text_keeps_its_lines_and_loses_other_control_characters_when_a_project_is_read() {
    let (folder, file, mut project) = hills();
    project.arranged.layouts = vec![every_kind(folder.path())];
    project.save(&file, false).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let text = text.replace(r"Hills\nprinted", r"Hi\u0007lls\nprinted");
    fs::write(&file, text).unwrap();
    let opened = Project::load(&file).unwrap();
    let ItemContent::Text(text) = &opened.arranged.layouts[0].items[4].content else {
        panic!()
    };
    assert_eq!(text.text, "Hills\nprinted {date}");
}

#[test]
fn layouts_that_make_no_sense_are_refused_when_saved_and_when_read_with_the_reason() {
    let (folder, file, mut project) = hills();
    let good = an_atlas(folder.path());
    type Change = Box<dyn Fn(&mut Vec<ProjectLayout>)>;
    let on_item = |place: usize, change: fn(&mut PageItem<usize>)| -> Change {
        Box::new(move |layouts| change(&mut layouts[0].items[place]))
    };
    let cases: Vec<(Change, &str)> = vec![
        (
            Box::new(|layouts| layouts.push(layouts[0].clone())),
            "layout 2 has the name of another one",
        ),
        (
            Box::new(|layouts| layouts[0].name = " ".into()),
            "layout 1 has no name, or too long a one",
        ),
        (
            Box::new(|layouts| {
                let first = layouts[0].clone();
                *layouts = (0..=MOST_LAYOUTS)
                    .map(|place| ProjectLayout {
                        name: format!("Page {place}"),
                        ..first.clone()
                    })
                    .collect();
            }),
            "it has more than 100 layouts",
        ),
        (
            Box::new(|layouts| {
                layouts[0].page.paper = Paper::Own {
                    width: 6000.0,
                    height: 100.0,
                }
            }),
            "layout 1 has a page whose sides are not from 10 to 5000 mm",
        ),
        (
            Box::new(|layouts| layouts[0].page.margin = 150.0),
            "layout 1 has a margin that leaves no room on its page",
        ),
        (
            on_item(0, |item| item.width = 0.0),
            "layout 1 has an item 1 that has a place or a size that makes no sense",
        ),
        (
            on_item(0, |item| {
                item.frame = Some(Frame {
                    width: 50.0,
                    ..Frame::default()
                })
            }),
            "layout 1 has an item 1 that has a frame too wide",
        ),
        (
            Box::new(|layouts| {
                let map = layouts[0].items[0].clone();
                layouts[0].items.push(map);
            }),
            "layout 1 has an item 8 that is a map with the name of another one",
        ),
        (
            Box::new(|layouts| layouts[0].atlas.as_mut().unwrap().layer = 1),
            "layout 1 has an atlas of a layer that the project does not have",
        ),
        (
            Box::new(|layouts| layouts[0].atlas.as_mut().unwrap().only = Some("height >".into())),
            "layout 1 has an atlas whose expression is wrong",
        ),
        (
            Box::new(|layouts| layouts[0].atlas.as_mut().unwrap().order = Some(String::new())),
            "layout 1 has an atlas in the order of a column without a name",
        ),
        (
            on_item(6, |item| {
                let ItemContent::Map(map) = &mut item.content else {
                    panic!()
                };
                map.follows = Some(10.0);
            }),
            "layout 1 has more than one map that follows the feature of an atlas",
        ),
        (
            on_item(0, |item| {
                let ItemContent::Map(map) = &mut item.content else {
                    panic!()
                };
                map.follows = Some(501.0);
            }),
            "layout 1 has an item 1 that is a map that follows a feature with room around it not from 0 to 500 %",
        ),
        (
            on_item(6, |item| {
                let ItemContent::Map(map) = &mut item.content else {
                    panic!()
                };
                map.marks = Some(Marks::of("Where"));
            }),
            "layout 1 has an item 7 that is a map that marks where it lies itself",
        ),
        (
            on_item(6, |item| {
                let ItemContent::Map(map) = &mut item.content else {
                    panic!()
                };
                map.marks = Some(Marks {
                    width: 30.0,
                    ..Marks::of("Map 1")
                });
            }),
            "layout 1 has an item 7 that is a map that marks another one with too wide a line",
        ),
        (
            on_item(0, |item| {
                let ItemContent::Map(map) = &mut item.content else {
                    panic!()
                };
                map.place = MapPlace::View(3);
            }),
            "layout 1 has an item 1 that is a map of a place that makes no sense",
        ),
        (
            on_item(0, |item| {
                let ItemContent::Map(map) = &mut item.content else {
                    panic!()
                };
                map.scale = Some(0.5);
            }),
            "layout 1 has an item 1 that is a map whose scale is not a number of 1 or more",
        ),
        (
            on_item(0, |item| {
                let ItemContent::Map(map) = &mut item.content else {
                    panic!()
                };
                map.grid = Some(Grid {
                    spacing: Some(-1.0),
                    ..Grid::default()
                });
            }),
            "layout 1 has an item 1 that is a map whose grid is wrong: the spacing",
        ),
        (
            on_item(1, |item| {
                let ItemContent::Legend(legend) = &mut item.content else {
                    panic!()
                };
                legend.columns = 0;
            }),
            "layout 1 has an item 2 that is a legend whose columns are not from 1 to 10",
        ),
        (
            on_item(1, |item| {
                let ItemContent::Legend(legend) = &mut item.content else {
                    panic!()
                };
                legend.left_out = vec![1];
            }),
            "layout 1 has an item 2 that is a legend that leaves out a layer that the project does not have",
        ),
        (
            on_item(4, |item| {
                let ItemContent::Text(text) = &mut item.content else {
                    panic!()
                };
                text.size = 0.5;
            }),
            "layout 1 has an item 5 that is a text whose size is not from 1 to 500 points",
        ),
        (
            on_item(4, |item| {
                let ItemContent::Text(text) = &mut item.content else {
                    panic!()
                };
                text.text = "x".repeat(5001);
            }),
            "layout 1 has an item 5 that is a text longer than 5000 characters",
        ),
    ];
    project.arranged.layouts = vec![good.clone()];
    project.save(&file, false).unwrap();
    let document = saved(&file);
    for (change, reason) in &cases {
        let mut wrong = project.clone();
        change(&mut wrong.arranged.layouts);
        let error = wrong.save(&file, true).unwrap_err().to_string();
        assert!(error.contains(reason), "{error} for {reason}");
        // The same written by hand, past the checks of saving.
        let mut layouts: Vec<serde_json::Value> = (wrong.arranged.layouts.iter())
            .map(|layout| {
                serde_json::to_value(layout.clone().with_layers(|place| Some(place + 1))).unwrap()
            })
            .collect();
        for layout in &mut layouts {
            layout["items"][5]["picture"]["file"] = "pictures/logo.png".into();
        }
        let mut written = document.clone();
        written["layouts"] = layouts.into();
        fs::write(&file, written.to_string()).unwrap();
        let error = Project::load(&file).unwrap_err().to_string();
        assert!(error.contains(reason), "{error} for {reason}");
    }
    // There is no layer 0.
    let mut written = document.clone();
    written["layouts"][0]["items"][1]["legend"]["left_out"] = serde_json::json!([0]);
    fs::write(&file, written.to_string()).unwrap();
    let error = Project::load(&file).unwrap_err().to_string();
    assert!(
        error.contains("layout 1 has an item 2 that is a legend that leaves out a layer that the project does not have"),
        "{error}"
    );
    let mut written = document.clone();
    written["layouts"][0]["atlas"]["layer"] = 0.into();
    fs::write(&file, written.to_string()).unwrap();
    let error = Project::load(&file).unwrap_err().to_string();
    assert!(
        error.contains("layout 1 has an atlas of a layer that the project does not have"),
        "{error}"
    );
    let mut written = document.clone();
    written["layouts"][0]["atlas"]["others"] = "dimmed".into();
    fs::write(&file, written.to_string()).unwrap();
    let error = Project::load(&file).unwrap_err().to_string();
    assert!(error.contains("unknown variant `dimmed`"), "{error}");
    // What it names that the project lacks is said when it is printed, so the page still opens to be put right.
    let mut named = project.clone();
    named.arranged.layouts[0].items[1].content = ItemContent::Legend(LegendItem {
        map: "Gone".into(),
        title: String::new(),
        columns: 1,
        left_out: Vec::new(),
    });
    named.save(&file, true).unwrap();
    assert_eq!(
        Project::load(&file).unwrap().arranged.layouts,
        named.arranged.layouts
    );
}

fn go_on(_: f64) -> std::ops::ControlFlow<()> {
    std::ops::ControlFlow::Continue(())
}

fn print(
    project: &Project,
    layout: &ProjectLayout,
    dots_per_inch: u32,
) -> geotiffy_core::Result<geotiffy_core::MapPicture> {
    let web = geotiffy_core::Web::new(None);
    let printing = geotiffy_core::Printing {
        dots_per_inch,
        date: "2026-12-25".into(),
        project: "map".into(),
        web: &web,
        own: &[],
        in_3d: None,
        jpeg: None,
        page: None,
    };
    project.print_layout(layout, &printing, &mut go_on)
}

/// A page 254 by 127 mm, which is 720 by 360 pixels at 72 dots per inch, with these items.
fn page(items: Vec<PageItem<usize>>) -> ProjectLayout {
    ProjectLayout {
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
        items,
    }
}

fn whole_page(content: ItemContent<usize>) -> PageItem<usize> {
    item(0.0, 0.0, 254.0, 127.0, content)
}

/// Inside the hills, twice as wide as high.
const INSIDE: MapPlace = MapPlace::Area {
    west: 500_500.0,
    south: 4_981_500.0,
    east: 502_500.0,
    north: 4_982_500.0,
};

fn pixel(picture: &geotiffy_core::Picture, column: usize, row: usize) -> [u8; 4] {
    picture.rgba.as_chunks::<4>().0[row * picture.width + column]
}

/// How many pixels differ by more than `tolerance` in a channel.
fn differing(one: &geotiffy_core::Picture, other: &geotiffy_core::Picture, tolerance: u8) -> usize {
    assert_eq!((one.width, one.height), (other.width, other.height));
    (one.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(other.rgba.as_chunks::<4>().0))
    .filter(|(a, b)| {
        a.iter()
            .zip(b.iter())
            .any(|(a, b)| a.abs_diff(*b) > tolerance)
    })
    .count()
}

#[test]
fn a_map_item_shows_what_the_project_draws_of_its_place() {
    let (_folder, _file, mut project) = hills();
    let printed = print(
        &project,
        &page(vec![whole_page(map_item("Map 1", INSIDE))]),
        72,
    )
    .unwrap();
    let picture = printed.drawing.picture;
    assert_eq!((picture.width, picture.height), (720, 360));
    let MapPlace::Area {
        west,
        south,
        east,
        north,
    } = INSIDE
    else {
        panic!()
    };
    project.view = Some(geotiffy_core::Area {
        west,
        south,
        east,
        north,
    });
    let web = geotiffy_core::Web::new(None);
    let drawn = project
        .draw(
            geotiffy_core::PictureSize::Exactly(720, 360),
            &web,
            &[],
            &mut go_on,
        )
        .unwrap();
    // The hills have data everywhere, so nothing of the white page shows through.
    assert_eq!(differing(&picture, &drawn.drawing.picture, 1), 0);
    // With a grid over it.
    let mut gridded = map_item("Map 1", INSIDE);
    if let ItemContent::Map(map) = &mut gridded {
        map.grid = Some(Grid::default());
    }
    let with_grid = print(&project, &page(vec![whole_page(gridded)]), 72).unwrap();
    assert!(differing(&with_grid.drawing.picture, &picture, 10) > 1000);
}

/// Reference: the scale of UTM on its middle meridian is 0.9996 (the definition of UTM), and the hills lie within 3 km of it,
/// where the scale differs from that by less than 1e-7.
#[test]
fn a_map_item_at_a_scale_covers_that_many_times_its_width_on_the_ground() {
    let (_folder, _file, project) = hills();
    let mut at_scale = map_item("Map 1", MapPlace::View(1));
    if let ItemContent::Map(map) = &mut at_scale {
        map.scale = Some(10_000.0);
    }
    let printed = print(&project, &page(vec![whole_page(at_scale)]), 72).unwrap();
    let view = project.view.unwrap();
    let middle = (
        (view.west + view.east) / 2.0,
        (view.south + view.north) / 2.0,
    );
    // 254 mm across at 1:10,000 is 2540 m on the ground, and 2540 * 0.9996 m of the grid.
    let (half_width, half_height) = (2540.0 * 0.9996 / 2.0, 1270.0 * 0.9996 / 2.0);
    let expected = MapPlace::Area {
        west: middle.0 - half_width,
        east: middle.0 + half_width,
        south: middle.1 - half_height,
        north: middle.1 + half_height,
    };
    let reference = print(
        &project,
        &page(vec![whole_page(map_item("Map 1", expected))]),
        72,
    )
    .unwrap();
    assert_eq!(
        differing(&printed.drawing.picture, &reference.drawing.picture, 2),
        0
    );
    // A scale that is not 1:10,000 shows another area.
    let mut other = map_item("Map 1", MapPlace::View(1));
    if let ItemContent::Map(map) = &mut other {
        map.scale = Some(10_100.0);
    }
    let other = print(&project, &page(vec![whole_page(other)]), 72).unwrap();
    assert!(differing(&other.drawing.picture, &reference.drawing.picture, 2) > 1000);
}

/// A layer of one line across the middle of the hills, from west to east, in degrees.
fn line_layer(folder: &Path, width: f32) -> ProjectLayer {
    line_between(
        folder,
        width,
        [(500_200.0, 4_982_000.0), (502_800.0, 4_982_000.0)],
    )
}

/// A layer of one black line between two points in UTM.
fn line_between(folder: &Path, width: f32, ends: [(f64, f64); 2]) -> ProjectLayer {
    let (utm, degrees) = (Crs::from_epsg(UTM).unwrap(), Crs::from_epsg(4326).unwrap());
    let ends = geotiffy_core::convert_points(&utm, &degrees, &ends).unwrap();
    let ends: Vec<String> = (ends.iter())
        .map(|end| {
            let (x, y) = end.unwrap();
            format!("[{x}, {y}]")
        })
        .collect();
    let file = folder.join("line.geojson");
    let text = format!(
        r#"{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "LineString", "coordinates": [{}]}}}}"#,
        ends.join(", ")
    );
    fs::write(&file, text).unwrap();
    ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        content: LayerContent::Vector {
            file,
            style: geotiffy_core::VectorStyle {
                colour: [0, 0, 0],
                width,
                ..geotiffy_core::VectorStyle::nth(0)
            },
            assumed: None,
            table: None,
            layer: None,
        },
        name: "Line".into(),
        is_visible: true,
        opacity: 1.0,
    }
}

/// How dark a column of a picture is in all, in pixels of black.
fn darkness(picture: &geotiffy_core::Picture, column: usize) -> f64 {
    (0..picture.height)
        .map(|row| f64::from(255 - pixel(picture, column, row)[0]) / 255.0)
        .sum()
}

#[test]
fn lines_of_a_vector_layer_are_as_many_points_wide_on_paper_as_in_the_window() {
    let (folder, _file, mut project) = hills();
    project.layers = vec![line_layer(folder.path(), 2.0)];
    let layout = page(vec![whole_page(map_item("Map 1", INSIDE))]);
    for (dots_per_inch, pixels) in [(72, 2.0), (288, 8.0)] {
        let printed = print(&project, &layout, dots_per_inch).unwrap();
        let picture = &printed.drawing.picture;
        let dark = darkness(picture, picture.width / 2);
        assert!((dark - pixels).abs() < 0.5, "{dark} at {dots_per_inch}");
    }
}

#[test]
fn contour_lines_are_as_far_apart_on_paper_as_in_the_window() {
    let (_folder, _file, project) = hills();
    let LayerContent::File { file, style, .. } = &project.layers[0].content else {
        panic!()
    };
    let raster = geotiffy_core::PlacedRaster::new(Raster::open(file).unwrap(), None).unwrap();
    let mut style = style.clone();
    style.contours = Some(geotiffy_core::ContourLines::new());
    let in_window = raster.contour_interval(&style, 10.0).unwrap();
    style.contours.as_mut().unwrap().scale = 4.0;
    let on_paper = raster.contour_interval(&style, 2.5).unwrap();
    assert!(in_window.is_some());
    assert_eq!(on_paper, in_window);
}

#[test]
fn a_picture_is_fitted_into_its_item_and_a_background_and_frame_are_drawn() {
    let (folder, _file, project) = hills();
    // Twice as wide as high, red.
    let logo = folder.path().join("logo.png");
    fs::write(&logo, test_files::png(40, 20, |_, _| [255, 0, 0])).unwrap();
    // 100 by 100 pixels at 72 dots per inch, from 100 pixels across and 50 down.
    let mm = |pixels: f64| pixels * 25.4 / 72.0;
    let mut framed = item(
        mm(100.0),
        mm(50.0),
        mm(100.0),
        mm(100.0),
        ItemContent::Picture(PictureItem { file: logo }),
    );
    framed.background = Some([0, 0, 255, 255]);
    framed.frame = Some(Frame {
        width: 4.0,
        colour: [0, 255, 0, 255],
    });
    let printed = print(&project, &page(vec![framed]), 72).unwrap();
    let picture = &printed.drawing.picture;
    // The picture fills the item across, and half of it down, in the middle.
    assert_eq!(pixel(picture, 150, 100), [255, 0, 0, 255]);
    assert_eq!(pixel(picture, 105, 100), [255, 0, 0, 255]);
    assert_eq!(pixel(picture, 150, 70), [0, 0, 255, 255]);
    assert_eq!(pixel(picture, 150, 130), [0, 0, 255, 255]);
    // The frame on its edge, and the page white around it.
    assert_eq!(pixel(picture, 150, 50), [0, 255, 0, 255]);
    assert_eq!(pixel(picture, 150, 30), [255, 255, 255, 255]);
    assert_eq!(pixel(picture, 50, 100), [255, 255, 255, 255]);
}

#[test]
fn a_scale_bar_a_north_arrow_and_a_text_are_drawn_in_their_items_and_nowhere_else() {
    let (_folder, _file, project) = hills();
    let mm = |pixels: f64| pixels * 25.4 / 72.0;
    let map = item(0.0, 0.0, mm(400.0), mm(360.0), map_item("Map 1", INSIDE));
    let items = [
        ItemContent::ScaleBar(ScaleBarItem {
            map: "Map 1".into(),
            units: Units::Metric,
        }),
        ItemContent::NorthArrow(NorthArrowItem {
            map: "Map 1".into(),
            north: North::True,
        }),
        ItemContent::Text(TextItem {
            text: "Hills at {scale}\n{date}".into(),
            size: 12.0,
            align: Align::Left,
            colour: [0, 0, 0, 255],
            map: None,
        }),
    ];
    for content in items {
        let kind = content.kind();
        let drawn = item(mm(450.0), mm(100.0), mm(200.0), mm(100.0), content);
        let printed = print(&project, &page(vec![map.clone(), drawn]), 72).unwrap();
        let picture = &printed.drawing.picture;
        let is_marked = |column: usize, row: usize| pixel(picture, column, row) != [255; 4];
        let inside = (450..650).flat_map(|column| (100..200).map(move |row| (column, row)));
        let marked = inside
            .filter(|&(column, row)| is_marked(column, row))
            .count();
        assert!(marked > 50, "{kind}: {marked}");
        let outside = (410..720).flat_map(|column| (0..360).map(move |row| (column, row)));
        let mut outside = outside
            .filter(|&(column, row)| !((440..660).contains(&column) && (90..210).contains(&row)));
        assert!(
            !outside.any(|(column, row)| is_marked(column, row)),
            "{kind}"
        );
        assert!(printed.notes.is_empty(), "{kind}: {:?}", printed.notes);
    }
}

#[test]
fn what_a_page_names_that_the_project_lacks_is_an_error_that_names_the_item() {
    let (folder, _file, mut project) = hills();
    let map = || whole_page(map_item("Map 1", INSIDE));
    let on_map =
        |content: ItemContent<usize>| page(vec![map(), item(10.0, 10.0, 50.0, 20.0, content)]);
    let cases: Vec<(ProjectLayout, &str)> = vec![
        (
            page(vec![whole_page(map_item("Map 1", MapPlace::View(2)))]),
            "cannot print the layout Page: cannot draw its map Map 1 (item 1): the project has one view, and no view 2",
        ),
        (
            page(vec![whole_page(map_item(
                "Map 1",
                MapPlace::Bookmark("Harbour".into()),
            ))]),
            "cannot draw its map Map 1 (item 1): ",
        ),
        (
            page(vec![whole_page(ItemContent::Map(MapItem {
                theme: Some("Summer".into()),
                ..match map_item("Map 1", INSIDE) {
                    ItemContent::Map(map) => map,
                    _ => unreachable!(),
                }
            }))]),
            "cannot draw its map Map 1 (item 1): ",
        ),
        (
            on_map(ItemContent::Legend(LegendItem {
                map: "Gone".into(),
                title: String::new(),
                columns: 1,
                left_out: Vec::new(),
            })),
            "cannot draw its item 2: it is the legend of the map Gone, which the page does not have",
        ),
        (
            on_map(ItemContent::ScaleBar(ScaleBarItem {
                map: "Gone".into(),
                units: Units::Metric,
            })),
            "cannot draw its item 2: it is the scale bar of the map Gone",
        ),
        (
            page(vec![item(
                10.0,
                10.0,
                50.0,
                20.0,
                ItemContent::Text(TextItem {
                    text: "At {scale}".into(),
                    size: 12.0,
                    align: Align::Left,
                    colour: [0, 0, 0, 255],
                    map: None,
                }),
            )]),
            "cannot draw its item 1: it names {scale} or {crs}, and the page has no map",
        ),
        (
            on_map(ItemContent::Picture(PictureItem {
                file: folder.path().join("missing.png"),
            })),
            "cannot draw its item 2: cannot read ",
        ),
        (
            on_map(ItemContent::Picture(PictureItem {
                file: folder.path().join("hills.tif"),
            })),
            "it is not a PNG or JPEG file",
        ),
    ];
    for (layout, reason) in cases {
        let error = print(&project, &layout, 72).unwrap_err().to_string();
        assert!(error.contains(reason), "{error} for {reason}");
    }
    // Not the bookmark, but its name, says what is missing.
    let error = print(
        &project,
        &page(vec![whole_page(map_item(
            "Map 1",
            MapPlace::Bookmark("Harbour".into()),
        ))]),
        72,
    );
    assert!(error.unwrap_err().to_string().contains("Harbour"));
    project.arranged.layouts = vec![page(vec![map()])];
    let web = geotiffy_core::Web::new(None);
    let printing = geotiffy_core::Printing {
        dots_per_inch: 72,
        date: String::new(),
        project: String::new(),
        web: &web,
        own: &[],
        in_3d: None,
        jpeg: None,
        page: None,
    };
    let error = project
        .print("Overview", &printing, &mut go_on)
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "the project has no layout Overview: it has Page"
    );
}

#[test]
fn a_page_larger_than_a_picture_can_be_is_refused_with_the_resolution_that_fits() {
    let (_folder, _file, project) = hills();
    let layout = ProjectLayout {
        page: Page {
            paper: Paper::A0,
            landscape: false,
            margin: 10.0,
        },
        ..page(Vec::new())
    };
    // 841 by 1189 mm at 254 dots per inch is 8410 by 11890 pixels, at 255 it is 8443 by 11937: past 100 million.
    let error = print(&project, &layout, 600).unwrap_err().to_string();
    assert!(error.contains("would be 19866 by 28087 pixels at 600 dots per inch, more than 100 million: it fits at 254 dots per inch"), "{error}");
    assert!(print(&project, &layout, 254).is_ok());
    let error = print(&project, &layout, 50).unwrap_err().to_string();
    assert!(
        error.contains("it can be printed at 72 to 600 dots per inch, not at 50"),
        "{error}"
    );
}

#[test]
fn a_layer_is_shown_on_a_page_at_its_scales_as_measured_on_paper() {
    let (_folder, _file, mut project) = hills();
    // Up to 1:12,000. A page at 1:10,000 is at 1:13,333 by the 96 points to an inch of a window.
    project.layers[0].scales = geotiffy_core::Scales {
        closest: None,
        farthest: Some(12_000.0),
    };
    let at = |scale: f64| {
        let mut map = map_item("Map 1", MapPlace::View(1));
        if let ItemContent::Map(map) = &mut map {
            map.scale = Some(scale);
        }
        let printed = print(&project, &page(vec![whole_page(map)]), 72).unwrap();
        pixel(&printed.drawing.picture, 360, 180)
    };
    assert_ne!(at(10_000.0), [255; 4], "shown at 1:10,000");
    assert_eq!(at(13_000.0), [255; 4], "hidden at 1:13,000");
}

#[test]
fn a_map_item_partly_off_the_page_shows_the_part_of_its_place_that_lies_on_it() {
    let (folder, _file, mut project) = hills();
    let without_line = project.clone();
    // A line from south to north through the middle of the 181st column of what lies on the page, 1000 m over 360 pixels:
    // a raster's pixels, larger than the page's, would not show it moved by one.
    let x = 501_500.0 + 180.5 * 1000.0 / 360.0;
    let line = line_between(folder.path(), 1.0, [(x, 4_981_400.0), (x, 4_982_600.0)]);
    project.layers.insert(0, line);
    // Half of it lies to the left of the page: what is left is the east half of the place.
    let half_off = item(-127.0, 0.0, 254.0, 127.0, map_item("Map 1", INSIDE));
    let printed = print(&project, &page(vec![half_off]), 72).unwrap();
    let east_half = MapPlace::Area {
        west: 501_500.0,
        south: 4_981_500.0,
        east: 502_500.0,
        north: 4_982_500.0,
    };
    let reference = print(
        &project,
        &page(vec![item(
            0.0,
            0.0,
            127.0,
            127.0,
            map_item("Map 1", east_half),
        )]),
        72,
    )
    .unwrap();
    let left_half = |picture: &geotiffy_core::Picture| {
        let rows = (0..360).flat_map(|row| (0..360).map(move |column| (column, row)));
        let rgba = rows
            .flat_map(|(column, row)| pixel(picture, column, row))
            .collect();
        geotiffy_core::Picture {
            width: 360,
            height: 360,
            rgba,
        }
    };
    let (printed, reference) = (
        left_half(&printed.drawing.picture),
        left_half(&reference.drawing.picture),
    );
    assert_eq!(differing(&printed, &reference, 0), 0);
    assert_eq!(pixel(&printed, 359, 180)[3], 255);
    // The line is where its place on the ground puts it.
    let half_off = item(-127.0, 0.0, 254.0, 127.0, map_item("Map 1", INSIDE));
    let unlined = left_half(
        &print(&without_line, &page(vec![half_off]), 72)
            .unwrap()
            .drawing
            .picture,
    );
    let change = |column| {
        differing(
            &column_of(&printed, column),
            &column_of(&unlined, column),
            0,
        )
    };
    let changed: Vec<usize> = (0..360).filter(|column| change(*column) > 300).collect();
    assert_eq!(changed, [180]);
}

/// One column of a picture, as a picture.
fn column_of(picture: &geotiffy_core::Picture, column: usize) -> geotiffy_core::Picture {
    let rgba = (0..picture.height)
        .flat_map(|row| pixel(picture, column, row))
        .collect();
    geotiffy_core::Picture {
        width: 1,
        height: picture.height,
        rgba,
    }
}

#[test]
fn a_legend_writes_the_values_at_the_ends_of_a_ramp_as_its_map_finds_them() {
    let (_folder, _file, mut project) = hills();
    // The legend of a map of each place, beside it.
    let legend_of = |project: &Project, place: MapPlace| {
        let legend = ItemContent::Legend(LegendItem {
            map: "Map 1".into(),
            title: String::new(),
            columns: 1,
            left_out: Vec::new(),
        });
        let layout = page(vec![
            item(0.0, 0.0, 127.0, 127.0, map_item("Map 1", place)),
            item(127.0, 0.0, 127.0, 127.0, legend),
        ]);
        let printed = print(project, &layout, 72).unwrap().drawing.picture;
        let rows = (0..360).flat_map(|row| (360..720).map(move |column| (column, row)));
        let rgba = rows
            .flat_map(|(column, row)| pixel(&printed, column, row))
            .collect();
        geotiffy_core::Picture {
            width: 360,
            height: 360,
            rgba,
        }
    };
    let low_part = MapPlace::Area {
        west: 501_500.0,
        south: 4_981_500.0,
        east: 502_500.0,
        north: 4_982_500.0,
    };
    let within = |project: &mut Project, within| {
        let LayerContent::File { style, .. } = &mut project.layers[0].content else {
            panic!()
        };
        style.channels_mut()[0].within = within;
    };
    // Ranges of the whole file: the same ends whatever the map shows.
    within(&mut project, geotiffy_core::Within::File);
    let whole_file = legend_of(&project, INSIDE);
    assert_eq!(
        differing(&whole_file, &legend_of(&project, low_part.clone()), 0),
        0
    );
    // Ranges of what the map shows: the same ramp, with other numbers at its ends.
    within(&mut project, geotiffy_core::Within::View);
    let (inside, low) = (legend_of(&project, INSIDE), legend_of(&project, low_part));
    assert!(differing(&inside, &low, 30) > 10);
    assert!(differing(&inside, &whole_file, 30) > 10);
}

fn printing(web: &geotiffy_core::Web, dots_per_inch: u32) -> geotiffy_core::Printing<'_> {
    geotiffy_core::Printing {
        dots_per_inch,
        date: "2026-12-25".into(),
        project: "map".into(),
        web,
        own: &[],
        in_3d: None,
        jpeg: None,
        page: None,
    }
}

/// Lays an item printed alone over a page, where it lies on it.
fn lay_on(page: &mut geotiffy_core::Picture, printed: &geotiffy_core::PrintedItem) {
    let picture = &printed.picture.drawing.picture;
    for row in 0..picture.height {
        for column in 0..picture.width {
            let over = pixel(picture, column, row);
            let at = ((printed.top + row) * page.width + printed.left + column) * 4;
            let alpha = f32::from(over[3]) / 255.0;
            for channel in 0..3 {
                let below = f32::from(page.rgba[at + channel]);
                page.rgba[at + channel] =
                    (f32::from(over[channel]) * alpha + below * (1.0 - alpha)).round() as u8;
            }
        }
    }
}

#[test]
fn each_item_printed_alone_is_what_the_page_shows_where_it_lies_and_see_through_around_it() {
    let (folder, _file, project) = hills();
    let logo = folder.path().join("logo.png");
    fs::write(&logo, test_files::png(40, 20, |_, _| [255, 0, 0])).unwrap();
    let mut map = item(-20.0, 5.0, 120.0, 100.0, map_item("Map 1", INSIDE));
    map.frame = Some(Frame::default());
    if let ItemContent::Map(map) = &mut map.content {
        map.grid = Some(Grid::default());
    }
    let mut legend = item(
        105.0,
        5.0,
        60.0,
        60.0,
        ItemContent::Legend(LegendItem {
            map: "Map 1".into(),
            title: "Key".into(),
            columns: 1,
            left_out: Vec::new(),
        }),
    );
    legend.background = Some([240, 240, 200, 255]);
    let mut picture = item(
        200.0,
        70.0,
        40.0,
        40.0,
        ItemContent::Picture(PictureItem { file: logo }),
    );
    picture.frame = Some(Frame {
        width: 4.0,
        colour: [0, 128, 0, 255],
    });
    let items = vec![
        map,
        legend,
        item(
            105.0,
            70.0,
            60.0,
            15.0,
            ItemContent::ScaleBar(ScaleBarItem {
                map: "Map 1".into(),
                units: Units::Metric,
            }),
        ),
        item(
            170.0,
            70.0,
            20.0,
            20.0,
            ItemContent::NorthArrow(NorthArrowItem {
                map: "Map 1".into(),
                north: North::True,
            }),
        ),
        // Its words reach past its rectangle.
        item(
            170.0,
            5.0,
            20.0,
            10.0,
            ItemContent::Text(TextItem {
                text: "Hills at {scale}, {date}".into(),
                size: 14.0,
                align: Align::Left,
                colour: [0, 0, 0, 255],
                map: None,
            }),
        ),
        picture,
    ];
    let layout = page(items);
    let web = geotiffy_core::Web::new(None);
    for dots_per_inch in [72, 150] {
        let whole = project
            .print_layout(&layout, &printing(&web, dots_per_inch), &mut go_on)
            .unwrap();
        let whole = whole.drawing.picture;
        let mut laid = geotiffy_core::Picture {
            width: whole.width,
            height: whole.height,
            rgba: vec![255; whole.rgba.len()],
        };
        for place in 0..layout.items.len() {
            let printed = project
                .print_item(&layout, place, &printing(&web, dots_per_inch), &mut go_on)
                .unwrap();
            let alone = &printed.picture.drawing.picture;
            let kind = layout.items[place].content.kind();
            assert!(alone.width > 0 && alone.height > 0, "{kind}");
            assert!(
                printed.left + alone.width <= whole.width
                    && printed.top + alone.height <= whole.height,
                "{kind} is within the page"
            );
            if kind != "map" {
                let clear = alone.rgba.as_chunks::<4>().0.iter().filter(|it| it[3] == 0);
                assert!(
                    clear.count() > 0,
                    "{kind} is see-through around what it draws"
                );
            }
            lay_on(&mut laid, &printed);
        }
        assert_eq!(differing(&laid, &whole, 2), 0, "at {dots_per_inch}");
    }
    // The map partly off the page begins at its left edge, and says what it shows of the earth, also off the page;
    // its legend holds only what the legend draws, and has no area.
    let map = project
        .print_item(&layout, 0, &printing(&web, 72), &mut go_on)
        .unwrap();
    assert_eq!(map.left, 0);
    let area = map.area.unwrap();
    let MapPlace::Area {
        west,
        east,
        south,
        north,
    } = INSIDE
    else {
        panic!()
    };
    // The place, 2000 by 1000 m, fitted into 120 by 100 mm: 2000 m across, 2000 * 100 / 120 m up.
    assert!(
        (area.west - west).abs() < 1e-6 && (area.east - east).abs() < 1e-6,
        "{area:?}"
    );
    let up = 2000.0 * 100.0 / 120.0;
    let middle = (south + north) / 2.0;
    assert!((area.south - (middle - up / 2.0)).abs() < 1e-6, "{area:?}");
    assert!((area.north - (middle + up / 2.0)).abs() < 1e-6, "{area:?}");
    let legend = project
        .print_item(&layout, 1, &printing(&web, 72), &mut go_on)
        .unwrap();
    assert_eq!(legend.area, None);
    let mm = |pixels: usize| pixels as f64 * 25.4 / 72.0;
    // A pixel more on each side, for the edges of what it draws.
    assert!((mm(legend.left) - 105.0).abs() < 1.0, "{}", legend.left);
    assert!(mm(legend.picture.drawing.picture.width) < 62.0);
}

#[test]
fn an_item_is_previewed_more_coarsely_than_a_page_is_printed() {
    let (_folder, _file, project) = hills();
    let layout = ProjectLayout {
        page: Page {
            paper: Paper::A0,
            landscape: false,
            margin: 10.0,
        },
        ..page(vec![item(
            0.0,
            0.0,
            841.0,
            1189.0,
            map_item("Map 1", INSIDE),
        )])
    };
    let web = geotiffy_core::Web::new(None);
    let preview = project
        .print_item(&layout, 0, &printing(&web, 10), &mut go_on)
        .unwrap();
    // 841 by 1189 mm at 10 dots per inch.
    let picture = &preview.picture.drawing.picture;
    assert_eq!((picture.width, picture.height), (331, 468));
    let refused = |result: geotiffy_core::Result<()>| result.unwrap_err().to_string();
    let error = refused(
        project
            .print_item(&layout, 0, &printing(&web, 9), &mut go_on)
            .map(drop),
    );
    assert!(
        error.contains("it can be printed at 10 to 600 dots per inch, not at 9"),
        "{error}"
    );
    let error = refused(
        project
            .print_layout(&layout, &printing(&web, 10), &mut go_on)
            .map(drop),
    );
    assert!(
        error.contains("it can be printed at 72 to 600 dots per inch, not at 10"),
        "{error}"
    );
    let error = refused(
        project
            .print_item(&layout, 1, &printing(&web, 72), &mut go_on)
            .map(drop),
    );
    assert!(error.contains("it has 1 items, and no item 2"), "{error}");
}

#[test]
fn a_map_item_renamed_or_removed_takes_the_items_that_name_it_along() {
    let folder = tempfile::tempdir().unwrap();
    let mut layout = every_kind(folder.path());
    let mut locator = map_item("Map 2", INSIDE);
    if let ItemContent::Map(map) = &mut locator {
        map.marks = Some(Marks::of("Map 1"));
    }
    layout.items.push(item(0.0, 0.0, 50.0, 50.0, locator));
    assert_eq!(layout.new_map_name(), "Map 3");
    layout.rename_map("Map 1", "Overview");
    let marks = |layout: &ProjectLayout| match &layout.items.last().unwrap().content {
        ItemContent::Map(map) => map.marks.clone(),
        _ => panic!(),
    };
    assert_eq!(marks(&layout), Some(Marks::of("Overview")));
    let named: Vec<Option<&str>> = (layout.items.iter())
        .map(|item| match &item.content {
            ItemContent::Map(map) => Some(map.name.as_str()),
            ItemContent::Text(text) => text.map.as_deref(),
            content => content.map(),
        })
        .collect();
    assert_eq!(
        named,
        [
            Some("Overview"),
            Some("Overview"),
            Some("Overview"),
            Some("Overview"),
            Some("Overview"),
            None,
            Some("Map 2")
        ]
    );
    assert_eq!(layout.new_map_name(), "Map 1");
    // Its legend, scale bar and north arrow go with it; the text stays, with the first map.
    layout.remove_item(0);
    let kinds: Vec<&str> = layout
        .items
        .iter()
        .map(|item| item.content.kind())
        .collect();
    assert_eq!(kinds, ["text", "picture", "map"]);
    let ItemContent::Text(text) = &layout.items[0].content else {
        panic!()
    };
    assert_eq!(text.map, None);
    // The map that marked it stays, and marks nothing.
    assert_eq!(marks(&layout), None);
    // Another item goes alone.
    layout.remove_item(1);
    let kinds: Vec<&str> = layout
        .items
        .iter()
        .map(|item| item.content.kind())
        .collect();
    assert_eq!(kinds, ["text", "map"]);
    layout.remove_item(5);
    assert_eq!(layout.items.len(), 2);
}

/// The part of a scale's view that `scale` asks for does not depend on how much the map showed before.
#[test]
fn a_map_at_a_scale_covers_the_same_ground_from_a_view_as_wide_as_the_earth_as_from_a_near_one() {
    let (_folder, _file, mut project) = hills();
    // Web Mercator, whose scale changes from place to place, at about 45 degrees north.
    project.crs = Some(Crs::from_epsg(3857).unwrap());
    let web = geotiffy_core::Web::new(None);
    let (x, y) = (334_111.0, 5_621_521.0);
    let shown = |half: f64, scale: f64| {
        let place = MapPlace::Area {
            west: x - half,
            east: x + half,
            south: y - half / 2.0,
            north: y + half / 2.0,
        };
        let mut content = map_item("Map 1", place);
        if let ItemContent::Map(map) = &mut content {
            map.scale = Some(scale);
        }
        let layout = page(vec![whole_page(content)]);
        let printed = project.print_item(&layout, 0, &printing(&web, 72), &mut go_on);
        printed.unwrap().area.unwrap().width()
    };
    for scale in [5_000.0, 1_000_000.0] {
        let near = shown(100.0 * scale / 5_000.0, scale);
        for half in [20_000.0, 2_000_000.0, 20_000_000.0, 60_000_000.0] {
            let width = shown(half, scale);
            assert!((width / near - 1.0).abs() < 1e-6, "{half}: {width}, {near}");
        }
    }
    // 254 mm at 1:5000 are 1270 m, and a metre there is 1 / cos(45) long on the map, give or take the flattening.
    let expected = 1270.0 / 45f64.to_radians().cos();
    assert!((shown(20_000_000.0, 5_000.0) / expected - 1.0).abs() < 0.01);
}

#[test]
fn the_north_arrow_of_a_map_in_3d_points_north_as_its_camera_looks() {
    let (_folder, _file, mut project) = hills();
    let arrow = ItemContent::NorthArrow(NorthArrowItem {
        map: "Map 1".into(),
        north: North::True,
    });
    let layout = page(vec![
        item(0.0, 0.0, 100.0, 100.0, map_item("Map 1", MapPlace::View(1))),
        item(150.0, 30.0, 60.0, 60.0, arrow),
    ]);
    let web = geotiffy_core::Web::new(None);
    // A stand-in for the 3D view, all white.
    let in_3d = |_: &Project,
                 _: &geotiffy_core::ProjectScene,
                 (width, height): (usize, usize),
                 _: geotiffy_core::OnProgress| {
        Ok(geotiffy_core::MapPicture {
            drawing: geotiffy_core::Drawing {
                picture: geotiffy_core::Picture {
                    width,
                    height,
                    rgba: vec![255; width * height * 4],
                },
                is_rough: false,
            },
            credits: Vec::new(),
            notes: Vec::new(),
        })
    };
    let printing = geotiffy_core::Printing {
        in_3d: Some(&in_3d),
        ..printing(&web, 72)
    };
    let mut seen = |heading: f64| {
        project.scene = Some(geotiffy_core::ProjectScene {
            heights: 0,
            camera: geotiffy_core::Camera {
                target: (501_500.0, 4_982_000.0),
                height: 0.0,
                heading,
                tilt: 0.5,
                distance: 2000.0,
            },
            exaggeration: 1.0,
            is_lit: false,
        });
        let printed = project.print_layout(&layout, &printing, &mut go_on);
        let picture = printed.unwrap().drawing.picture;
        // Where the arrow is marked, from the left and from the top.
        let mut around = [usize::MAX, usize::MAX, 0, 0];
        for row in 0..picture.height {
            for column in 300..picture.width {
                if pixel(&picture, column, row) != [255; 4] {
                    around[0] = around[0].min(column);
                    around[1] = around[1].min(row);
                    around[2] = around[2].max(column);
                    around[3] = around[3].max(row);
                }
            }
        }
        (around[2] - around[0], around[3] - around[1])
    };
    let quarter = std::f64::consts::FRAC_PI_2;
    let (ahead, aside) = (seen(0.0), seen(quarter));
    // Upright when the camera looks north, and lying when it looks east.
    assert!(ahead.1 > ahead.0 + 5, "{ahead:?}");
    assert!(aside.0 > aside.1 + 5, "{aside:?}");
}

#[test]
fn a_tab_in_a_text_of_a_page_keeps_the_words_beside_it_apart() {
    let (folder, file, mut project) = hills();
    let with = |text: &str| {
        let mut layout = every_kind(folder.path());
        let ItemContent::Text(item) = &mut layout.items[4].content else {
            panic!()
        };
        item.text = text.into();
        layout
    };
    project.arranged.layouts = vec![with("Hills\tprinted")];
    project.save(&file, false).unwrap();
    let opened = Project::load(&file).unwrap();
    assert_eq!(opened.arranged.layouts, [with("Hills printed")]);
    let only = |text| {
        let mut layout = with(text);
        layout.items = vec![layout.items.swap_remove(4)];
        if let ItemContent::Text(text) = &mut layout.items[0].content {
            text.map = None;
        }
        print(&project, &layout, 72).unwrap().drawing.picture
    };
    assert!(only("Hills\tprinted") == only("Hills printed"));
    assert!(only("Hillsprinted") != only("Hills printed"));
}

/// Along a parallel far from the equator, the way over the earth between two places has a longest. A scale that asks for more
/// than it once made the map endlessly wide, with nothing on it.
#[test]
fn a_map_at_a_small_scale_far_from_the_equator_still_shows_the_earth() {
    let (_folder, _file, mut project) = hills();
    project.crs = Some(Crs::from_epsg(4326).unwrap());
    let web = geotiffy_core::Web::new(None);
    let width = |scale: f64| {
        let place = MapPlace::Area {
            west: 5.0,
            east: 15.0,
            south: 57.5,
            north: 62.5,
        };
        let mut content = map_item("Map 1", place);
        if let ItemContent::Map(map) = &mut content {
            map.scale = Some(scale);
        }
        let layout = page(vec![whole_page(content)]);
        let printed = project.print_item(&layout, 0, &printing(&web, 72), &mut go_on);
        printed.unwrap().area.unwrap().width()
    };
    for scale in [2e8, 2.5e8, 8e8] {
        // 254 mm on paper at the length of a degree along 60 degrees north, 55.8 km.
        let expected = 0.254 * scale / 55_800.0;
        let width = width(scale);
        assert!(
            (width / expected - 1.0).abs() < 0.01,
            "{scale}: {width}, not {expected}"
        );
    }
}
