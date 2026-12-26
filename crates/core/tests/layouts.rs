use std::fs;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Align, Crs, Frame, Grid, ItemContent, LayerContent, LegendItem, MOST_LAYOUTS, MapItem,
    MapPlace, North, NorthArrowItem, Page, PageItem, Paper, PictureItem, Project, ProjectLayer,
    ProjectLayout, Raster, ScaleBarItem, TextItem, Units,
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
            scales: Default::default(),
            shade: None,
            content: LayerContent::File {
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
    let opened = Project::load(&file).unwrap();
    assert_eq!(opened.arranged.layouts, [layout]);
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
    let good = every_kind(folder.path());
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
            "layout 1 has an item 7 that is a map with the name of another one",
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
            .map(|layout| serde_json::to_value(layout).unwrap())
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
