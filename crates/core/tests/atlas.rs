use std::fs;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Align, Atlas, AtlasPage, AtlasPages, Crs, ItemContent, LayerContent, MapItem, MapPlace, Marks,
    Others, Page, PageItem, Paper, Picture, Project, ProjectLayer, ProjectLayout, Raster, TextItem,
    VectorStyle, Web,
};
use tempfile::TempDir;

use crate::printing_pdf::texts;

const UTM: u32 = 32631;
/// The hills, in UTM.
const HILLS: MapPlace = MapPlace::Area {
    west: 500_000.0,
    south: 4_981_000.0,
    east: 503_000.0,
    north: 4_983_000.0,
};
/// Of the features, which is not that of the marks.
const BLUE: [u8; 3] = [0, 0, 200];

fn go_on(_: f64) -> std::ops::ControlFlow<()> {
    std::ops::ControlFlow::Continue(())
}

/// A file of features in degrees, given in UTM: squares by their west, south, east and north, a point, and one without a
/// place. Their names, heights and kinds are Alpha 5 Peak, Beta 20 peak, Gamma 15 Spring/Well (the point), Delta 30 Peak
/// (without a place) and Epsilon 12 Peak.
fn sites(folder: &Path) -> PathBuf {
    let (utm, degrees) = (Crs::from_epsg(UTM).unwrap(), Crs::from_epsg(4326).unwrap());
    let in_degrees = |corners: &[(f64, f64)]| -> Vec<String> {
        let converted = geotiffy_core::convert_points(&utm, &degrees, corners).unwrap();
        (converted.iter())
            .map(|corner| {
                let (x, y) = corner.unwrap();
                format!("[{x}, {y}]")
            })
            .collect()
    };
    let square = |west: f64, south: f64, east: f64, north: f64| {
        let corners = [
            (west, south),
            (east, south),
            (east, north),
            (west, north),
            (west, south),
        ];
        let ring = in_degrees(&corners).join(", ");
        format!(r#"{{"type": "Polygon", "coordinates": [[{ring}]]}}"#)
    };
    let point = |x: f64, y: f64| {
        let at = &in_degrees(&[(x, y)])[0];
        format!(r#"{{"type": "Point", "coordinates": {at}}}"#)
    };
    let feature = |name: &str, height: u32, geometry: &str| {
        let kind = match name {
            "Beta" => "peak",
            "Gamma" => "Spring/Well",
            _ => "Peak",
        };
        format!(
            r#"{{"type": "Feature", "properties": {{"name": "{name}", "height": {height}, "kind": "{kind}"}}, "geometry": {geometry}}}"#
        )
    };
    let features = [
        feature(
            "Alpha",
            5,
            &square(500_200.0, 4_982_200.0, 500_600.0, 4_982_600.0),
        ),
        feature(
            "Beta",
            20,
            &square(501_500.0, 4_981_300.0, 502_300.0, 4_982_100.0),
        ),
        feature("Gamma", 15, &point(502_700.0, 4_982_700.0)),
        feature("Delta", 30, "null"),
        feature(
            "Epsilon",
            12,
            &square(500_300.0, 4_981_200.0, 500_700.0, 4_981_400.0),
        ),
    ];
    let file = folder.join("sites.geojson");
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        features.join(", ")
    );
    fs::write(&file, text).unwrap();
    file
}

/// The hills in UTM under the sites in blue, in a folder of its own.
fn hills_and_sites() -> (TempDir, Project) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_hills(&file, UTM, (500_000.0, 4_983_000.0), (10.0, -10.0));
    let style = Raster::open(&file).unwrap().first_style().unwrap();
    let hills = ProjectLayer {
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
    };
    let sites = ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        content: LayerContent::Vector {
            file: sites(folder.path()),
            style: VectorStyle {
                colour: BLUE,
                fill: 1.0,
                width: 0.0,
                size: 6.0,
                ..VectorStyle::nth(0)
            },
            assumed: None,
            table: None,
            layer: None,
        },
        name: "Sites".into(),
        is_visible: true,
        opacity: 1.0,
    };
    let project = Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: Some(Crs::from_epsg(UTM).unwrap()),
        view: None,
        layers: vec![sites, hills],
    };
    (folder, project)
}

fn item(x: f64, width: f64, content: ItemContent<usize>) -> PageItem<usize> {
    PageItem {
        x,
        y: 0.0,
        width,
        height: 127.0,
        frame: None,
        background: None,
        content,
    }
}

fn map(name: &str, place: MapPlace) -> MapItem {
    MapItem {
        name: name.into(),
        place,
        theme: None,
        scale: None,
        grid: None,
        follows: None,
        marks: None,
    }
}

/// A page 254 by 127 mm, 720 by 360 pixels at 72 dots per inch: on the left a square map that follows the feature with 25 %
/// around it, on the right a square one of the hills that marks it, and a text over both. An atlas of the sites higher than
/// 10, the highest first: Beta, Gamma, Epsilon.
fn atlas(others: Others) -> ProjectLayout {
    let following = MapItem {
        follows: Some(25.0),
        ..map(
            "Site",
            MapPlace::Area {
                west: 500_000.0,
                south: 4_981_000.0,
                east: 501_000.0,
                north: 4_982_000.0,
            },
        )
    };
    let locator = MapItem {
        marks: Some(Marks::of("Site")),
        ..map("Where", HILLS)
    };
    let text = TextItem {
        text: "{feature.name}, page {page} of {pages}".into(),
        size: 10.0,
        align: Align::Left,
        colour: [33, 33, 33, 255],
        map: None,
    };
    ProjectLayout {
        name: "Sites".into(),
        page: Page {
            paper: Paper::Own {
                width: 254.0,
                height: 127.0,
            },
            landscape: false,
            margin: 0.0,
        },
        atlas: Some(Atlas {
            layer: 0,
            only: Some("height > 10".into()),
            order: Some("height".into()),
            descending: true,
            others,
        }),
        items: vec![
            item(0.0, 127.0, ItemContent::Map(following)),
            item(127.0, 127.0, ItemContent::Map(locator)),
            PageItem {
                height: 10.0,
                ..item(5.0, 200.0, ItemContent::Text(text))
            },
        ],
    }
}

fn printing<'a>(web: &'a Web, page: Option<AtlasPage<'a>>) -> geotiffy_core::Printing<'a> {
    geotiffy_core::Printing {
        dots_per_inch: 72,
        date: "2026-12-26".into(),
        project: "sites".into(),
        web,
        own: &[],
        in_3d: None,
        jpeg: None,
        page,
    }
}

fn pages(project: &Project, layout: &ProjectLayout) -> AtlasPages {
    project.atlas_pages(layout, &mut go_on).unwrap().unwrap()
}

fn pixel(picture: &Picture, (column, row): (usize, usize)) -> [u8; 4] {
    picture.rgba.as_chunks::<4>().0[row * picture.width + column]
}

fn close(one: f64, other: f64, within: f64) -> bool {
    (one - other).abs() <= within
}

#[test]
fn the_pages_of_an_atlas_are_the_chosen_features_with_a_place_in_the_order_of_a_column() {
    let (_folder, project) = hills_and_sites();
    let mut layout = atlas(Others::Faded);
    // Delta is higher than 10, but has no place.
    let made = pages(&project, &layout);
    assert_eq!((made.features(), made.without_place), (&[1, 2, 4][..], 1));
    assert_eq!(made.value(0, "name").as_deref(), Some("Beta"));
    assert_eq!(made.value(2, "height").as_deref(), Some("12"));
    assert_eq!(made.value(0, "owner"), None);
    assert_eq!(made.value(3, "name"), None);
    assert_eq!(made.columns(), ["name", "height", "kind"]);
    // Without an order, as in the file; without an expression, all of them.
    let atlas = layout.atlas.as_mut().unwrap();
    atlas.order = None;
    assert_eq!(pages(&project, &layout).features(), [1, 2, 4]);
    layout.atlas.as_mut().unwrap().only = None;
    let all = pages(&project, &layout);
    assert_eq!((all.features(), all.without_place), (&[0, 1, 2, 4][..], 1));
    // A layout without an atlas has no pages.
    layout.atlas = None;
    assert!(project.atlas_pages(&layout, &mut go_on).unwrap().is_none());
}

#[test]
fn an_atlas_whose_pages_cannot_be_made_says_why() {
    let (folder, mut project) = hills_and_sites();
    let fails = |project: &Project, change: &dyn Fn(&mut Atlas<usize>)| {
        let mut layout = atlas(Others::Faded);
        change(layout.atlas.as_mut().unwrap());
        project
            .atlas_pages(&layout, &mut go_on)
            .unwrap_err()
            .to_string()
    };
    let error = fails(&project, &|atlas| atlas.only = Some("owner = 'me'".into()));
    assert!(
        error.starts_with("cannot make the pages of the atlas of Sites: ")
            && error.contains("owner"),
        "{error}"
    );
    let error = fails(&project, &|atlas| atlas.order = Some("owner".into()));
    assert!(
        error
            .ends_with("its pages are in the order of the column owner, which Sites does not have"),
        "{error}"
    );
    let error = fails(&project, &|atlas| atlas.layer = 1);
    assert!(
        error.ends_with("its layer Hills holds no points, lines or polygons"),
        "{error}"
    );
    // More pages than an atlas may have.
    let points: Vec<String> = (0..=geotiffy_core::MOST_PAGES)
        .map(|it| {
            format!(
                r#"{{"type": "Feature", "properties": {{}}, "geometry": {{"type": "Point", "coordinates": [3.0, {}]}}}}"#,
                44.0 + it as f64 * 1e-5
            )
        })
        .collect();
    let many = folder.path().join("many.geojson");
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        points.join(", ")
    );
    fs::write(&many, text).unwrap();
    if let LayerContent::Vector { file, .. } = &mut project.layers[0].content {
        *file = many;
    }
    let error = fails(&project, &|atlas| {
        atlas.only = None;
        atlas.order = None;
    });
    assert!(
        error.ends_with(
            "it would have 10001 pages, more than 10000: an expression can choose fewer features"
        ),
        "{error}"
    );
}

/// What the map item of this place shows on a page of the atlas: its area, from a print of it alone.
fn shown(
    project: &Project,
    layout: &ProjectLayout,
    item: usize,
    page: Option<AtlasPage>,
) -> geotiffy_core::Area {
    let web = Web::new(None);
    let printed = (project.print_item(layout, item, &printing(&web, page), &mut go_on)).unwrap();
    printed.area.unwrap()
}

#[test]
fn a_map_that_follows_shows_the_feature_of_each_page_with_room_around_it() {
    let (_folder, project) = hills_and_sites();
    let layout = atlas(Others::Faded);
    let made = pages(&project, &layout);
    // Beta is 800 m wide and high, and has 200 m around it on each side; Epsilon is 400 by 200, and so 600 m by 300 with
    // what is around it, in a square of 600.
    let at = |page| shown(&project, &layout, 0, Some(AtlasPage { pages: &made, page }));
    for (page, expected) in [
        (0, (501_300.0, 4_981_100.0, 502_500.0, 4_982_300.0)),
        (2, (500_200.0, 4_981_000.0, 500_800.0, 4_981_600.0)),
    ] {
        let area = at(page);
        let found = (area.west, area.south, area.east, area.north);
        let is_close = [
            close(found.0, expected.0, 0.01),
            close(found.1, expected.1, 0.01),
            close(found.2, expected.2, 0.01),
            close(found.3, expected.3, 0.01),
        ];
        assert!(is_close.iter().all(|it| *it), "page {page}: {found:?}");
    }
    // Without a page asked for, the first; without an atlas, the map's own place.
    assert_eq!(shown(&project, &layout, 0, None), at(0));
    let own = ProjectLayout {
        atlas: None,
        ..layout.clone()
    };
    let area = shown(&project, &own, 0, None);
    assert_eq!(
        (area.west, area.south, area.east, area.north),
        (500_000.0, 4_981_000.0, 501_000.0, 4_982_000.0)
    );
}

#[test]
fn at_a_scale_of_its_own_or_for_a_point_a_map_that_follows_is_only_centred_on_the_feature() {
    let (_folder, project) = hills_and_sites();
    let mut layout = atlas(Others::Faded);
    let made = pages(&project, &layout);
    let page = |page| Some(AtlasPage { pages: &made, page });
    // Gamma is a point: the map's own place, 1000 m wide, around it.
    let area = shown(&project, &layout, 0, page(1));
    assert!(close(area.centre().0, 502_700.0, 0.01) && close(area.centre().1, 4_982_700.0, 0.01));
    assert!(close(area.width(), 1000.0, 0.01), "{}", area.width());
    // At 1:10,000, a map 127 mm wide shows about 1270 m, around the middle of Beta.
    if let ItemContent::Map(map) = &mut layout.items[0].content {
        map.scale = Some(10_000.0);
    }
    let area = shown(&project, &layout, 0, page(0));
    assert!(close(area.centre().0, 501_900.0, 0.01) && close(area.centre().1, 4_981_700.0, 0.01));
    assert!(close(area.width(), 1270.0, 1.0), "{}", area.width());
}

/// The page of the atlas, printed.
fn printed(project: &Project, layout: &ProjectLayout, page: usize) -> geotiffy_core::MapPicture {
    let made = pages(project, layout);
    let web = Web::new(None);
    let page = Some(AtlasPage { pages: &made, page });
    project
        .print_layout(layout, &printing(&web, page), &mut go_on)
        .unwrap()
}

/// The middles of Alpha and Beta on the map of the hills, on the right: it shows 3000 m across in 360 pixels, from 4983500
/// down.
const ALPHA: (usize, usize) = (360 + 48, 132);
const BETA: (usize, usize) = (360 + 228, 216);

#[test]
fn the_other_features_of_the_atlas_layer_are_faded_hidden_or_drawn_as_styled() {
    let (_folder, mut project) = hills_and_sites();
    let page = |others| printed(&project, &atlas(others), 0).drawing.picture;
    let (styled, faded, hidden) = (
        page(Others::Styled),
        page(Others::Faded),
        page(Others::Hidden),
    );
    // The feature of the page, Beta, is drawn as styled in all of them.
    let blue = [BLUE[0], BLUE[1], BLUE[2], 255];
    for picture in [&styled, &faded, &hidden] {
        assert_eq!(pixel(picture, BETA), blue);
    }
    // Alpha, another one, as styled, a third of the way, or not at all.
    assert_eq!(pixel(&styled, ALPHA), blue);
    project.layers[0].is_visible = false;
    let without = printed(&project, &atlas(Others::Styled), 0).drawing.picture;
    assert_eq!(pixel(&hidden, ALPHA), pixel(&without, ALPHA));
    let (below, over, found) = (
        pixel(&without, ALPHA),
        pixel(&styled, ALPHA),
        pixel(&faded, ALPHA),
    );
    for channel in 0..3 {
        let expected = 0.7 * f64::from(below[channel]) + 0.3 * f64::from(over[channel]);
        assert!(
            close(f64::from(found[channel]), expected, 2.0),
            "{found:?} between {below:?} and {over:?}"
        );
    }
}

#[test]
fn a_locator_marks_where_the_following_map_lies_within_its_own_edges() {
    let (_folder, project) = hills_and_sites();
    let mut layout = atlas(Others::Faded);
    let mark = [215, 25, 28, 255];
    let set_marks = |layout: &mut ProjectLayout, marks: Option<Marks>| {
        if let ItemContent::Map(map) = &mut layout.items[1].content {
            map.marks = marks;
        }
    };
    // 3 points wide, so that the pixels along its middle are wholly its own.
    set_marks(
        &mut layout,
        Some(Marks {
            width: 3.0,
            ..Marks::of("Site")
        }),
    );
    // Beta's map, 501300 to 502500 across and 4981100 to 4982300 up, on the map of the hills: its top is 144 down.
    let top = |picture: &Picture| pixel(picture, (360 + 228, 144));
    let picture = printed(&project, &layout, 0).drawing.picture;
    assert_eq!(top(&picture), mark);
    assert_ne!(pixel(&picture, (360 + 228, 170)), mark, "inside it");
    // Printed alone, it marks the same place.
    let made = pages(&project, &layout);
    let web = Web::new(None);
    let page = Some(AtlasPage {
        pages: &made,
        page: 0,
    });
    let alone = (project.print_item(&layout, 1, &printing(&web, page), &mut go_on)).unwrap();
    let at = (228 + 360 - alone.left, 144 - alone.top);
    assert_eq!(pixel(&alone.picture.drawing.picture, at), mark);
    // Epsilon's map with as much around it as it is large shows 499900 to 501100 across and 4980700 to 4981900 up: its west
    // side lies past the left edge of the map of the hills, at 348, and is cut off there.
    if let ItemContent::Map(map) = &mut layout.items[0].content {
        map.follows = Some(100.0);
    }
    let picture = printed(&project, &layout, 2).drawing.picture;
    assert_eq!(pixel(&picture, (400, 192)), mark, "its top, 192 down");
    let mut unmarked = layout.clone();
    set_marks(&mut unmarked, None);
    let unmarked = printed(&project, &unmarked, 2).drawing.picture;
    // A round end may reach a little past the edge.
    let past_the_edge = (186..198).flat_map(|row| (340..357).map(move |column| (column, row)));
    for at in past_the_edge {
        assert_eq!(pixel(&picture, at), pixel(&unmarked, at), "{at:?}");
    }
    // The map it marks is said when it is missing.
    set_marks(&mut layout, Some(Marks::of("Gone")));
    let web = Web::new(None);
    let error = (project.print_layout(&layout, &printing(&web, None), &mut go_on))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(
            "cannot draw its item 2: it marks where the map Gone lies, which the page does not have"
        ),
        "{error}"
    );
}

#[test]
fn texts_say_what_the_feature_of_the_page_holds_and_which_page_it_is() {
    let (folder, project) = hills_and_sites();
    let mut layout = atlas(Others::Faded);
    let made = pages(&project, &layout);
    let web = Web::new(None);
    let file = folder.path().join("page.pdf");
    let page = Some(AtlasPage {
        pages: &made,
        page: 1,
    });
    (project.print_layout_pdf(
        &layout,
        &file,
        &[],
        false,
        &printing(&web, page),
        &mut go_on,
    ))
    .unwrap();
    let found = texts(&fs::read(&file).unwrap());
    assert!(
        found.contains(&"Gamma, page 2 of 3".to_owned()),
        "{found:?}"
    );
    // A column the layer lacks is an error that names the item.
    if let ItemContent::Text(text) = &mut layout.items[2].content {
        text.text = "{feature.owner}".into();
    }
    let error = (project.print_layout(&layout, &printing(&web, page), &mut go_on))
        .unwrap_err()
        .to_string();
    assert!(
        error.ends_with("cannot draw its item 3: it names the column owner, which the layer of the atlas does not have"),
        "{error}"
    );
    // Without an atlas, the field stays as it is, and is a page of one.
    if let ItemContent::Text(text) = &mut layout.items[2].content {
        text.text = "{feature.name}, page {page} of {pages}".into();
    }
    layout.atlas = None;
    (project.print_layout_pdf(&layout, &file, &[], true, &printing(&web, None), &mut go_on))
        .unwrap();
    let found = texts(&fs::read(&file).unwrap());
    assert!(
        found.contains(&"{feature.name}, page 1 of 1".to_owned()),
        "{found:?}"
    );
    let printed = (project.print_layout(&layout, &printing(&web, None), &mut go_on)).unwrap();
    assert!(
        (printed.notes.iter()).any(|note| note == "item 3: {feature...} is left as it is: the layout is not an atlas"),
        "{:?}",
        printed.notes
    );
}

#[test]
fn an_atlas_printed_as_one_pdf_has_a_page_for_each_feature_in_its_order_each_placed_on_the_earth() {
    let (folder, project) = hills_and_sites();
    let layout = atlas(Others::Faded);
    let web = Web::new(None);
    let file = folder.path().join("atlas.pdf");
    (project.print_layout_pdf(
        &layout,
        &file,
        &[],
        false,
        &printing(&web, None),
        &mut go_on,
    ))
    .unwrap();
    let bytes = fs::read(&file).unwrap();
    let pdf = hayro::hayro_syntax::Pdf::new(bytes.clone()).unwrap();
    assert_eq!(pdf.pages().len(), 3);
    let found = texts(&bytes);
    let wanted = [
        "Beta, page 1 of 3",
        "Gamma, page 2 of 3",
        "Epsilon, page 3 of 3",
    ];
    let at: Vec<Option<usize>> = (wanted.iter())
        .map(|text| found.iter().position(|found| found == text))
        .collect();
    assert!(
        at.iter().all(Option::is_some) && at.is_sorted(),
        "{found:?}"
    );
    // Each page says where its own maps lie on the earth.
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("/VP[").count(), 3);
    assert_eq!(text.matches("/Type /Viewport").count(), 6);
    // The locator is the same on each page, and its picture is written once: with the three of the map that follows, and
    // the two that say what those cover, six. Each written for its page would be ten.
    assert_eq!(text.matches("/Image").count(), 6);
}

#[test]
fn a_page_that_the_atlas_does_not_have_is_an_error_that_says_how_many_it_has() {
    let (_folder, project) = hills_and_sites();
    let mut layout = atlas(Others::Faded);
    let made = pages(&project, &layout);
    let web = Web::new(None);
    let page = Some(AtlasPage {
        pages: &made,
        page: 5,
    });
    let error = (project.print_layout(&layout, &printing(&web, page), &mut go_on))
        .unwrap_err()
        .to_string();
    assert!(
        error.ends_with("cannot print the layout Sites: its atlas has 3 pages, and no page 6"),
        "{error}"
    );
    layout.atlas.as_mut().unwrap().only = Some("height > 100".into());
    let error = (project.print_layout(&layout, &printing(&web, None), &mut go_on))
        .unwrap_err()
        .to_string();
    assert!(
        error.ends_with("its atlas has no pages: no feature of its layer with a place was chosen"),
        "{error}"
    );
}

fn names(files: &[PathBuf]) -> Vec<String> {
    (files.iter())
        .map(|file| file.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_field_of_its_pages_in_the_name_of_a_file_makes_a_file_of_each_page_named_after_it() {
    let (folder, project) = hills_and_sites();
    let layout = atlas(Others::Faded);
    let web = Web::new(None);
    let file = folder
        .path()
        .join("{layout} {feature.name} {page} of {pages}.pdf");
    let printed = (project.print_layout_files(
        &layout,
        &file,
        &[],
        false,
        &printing(&web, None),
        &mut go_on,
    ))
    .unwrap();
    assert_eq!(
        names(&printed.files),
        [
            "Sites Beta 1 of 3.pdf",
            "Sites Gamma 2 of 3.pdf",
            "Sites Epsilon 3 of 3.pdf"
        ]
    );
    for (file, name) in printed.files.iter().zip(["Beta", "Gamma", "Epsilon"]) {
        assert_eq!(file.parent(), Some(folder.path()));
        let bytes = fs::read(file).unwrap();
        let pdf = hayro::hayro_syntax::Pdf::new(bytes.clone()).unwrap();
        assert_eq!(pdf.pages().len(), 1);
        let found = texts(&bytes);
        assert!(
            (found.iter()).any(|text| text.starts_with(&format!("{name}, page"))),
            "{found:?}"
        );
    }
    // A picture of each page. What no name can hold becomes _, and names that differ only in case are told apart.
    let file = folder.path().join("{feature.kind}.png");
    let printed = (project.print_layout_files(
        &layout,
        &file,
        &[],
        false,
        &printing(&web, None),
        &mut go_on,
    ))
    .unwrap();
    assert_eq!(
        names(&printed.files),
        ["peak.png", "Spring_Well.png", "Peak (2).png"]
    );
    for file in &printed.files {
        let bytes = fs::read(file).unwrap();
        let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!((number(16), number(20)), (720, 360));
    }
    // Only the page asked for.
    let made = pages(&project, &layout);
    let page = Some(AtlasPage {
        pages: &made,
        page: 1,
    });
    let file = folder.path().join("{page} of {pages}.pdf");
    let printed = (project.print_layout_files(
        &layout,
        &file,
        &[],
        false,
        &printing(&web, page),
        &mut go_on,
    ))
    .unwrap();
    assert_eq!(names(&printed.files), ["2 of 3.pdf"]);
}

#[test]
fn the_files_of_an_atlas_are_checked_before_any_is_written_and_a_picture_holds_one_page() {
    let (folder, project) = hills_and_sites();
    let mut layout = atlas(Others::Faded);
    let web = Web::new(None);
    let at = |name: &str| folder.path().join(name);
    let error = |layout: &ProjectLayout, file: &Path, sources: &[&Path], overwrite: bool| {
        (project.print_layout_files(
            layout,
            file,
            sources,
            overwrite,
            &printing(&web, None),
            &mut go_on,
        ))
        .unwrap_err()
        .to_string()
    };
    let found = error(&layout, &at("all.png"), &[], false);
    assert!(
        found.ends_with("cannot print the layout Sites: its atlas has 3 pages, and a PNG picture holds one: put {page} in the name of the file for a file of each"),
        "{found}"
    );
    assert!(!at("all.png").exists());
    // A file that exists, or one that is read, stops all of them before any is written.
    fs::write(at("3.pdf"), "kept").unwrap();
    let found = error(&layout, &at("{page}.pdf"), &[], false);
    assert!(
        found.ends_with(&format!(
            "cannot write {}: it exists already",
            at("3.pdf").display()
        )),
        "{found}"
    );
    assert!(!at("1.pdf").exists() && !at("2.pdf").exists());
    assert_eq!(fs::read_to_string(at("3.pdf")).unwrap(), "kept");
    let found = error(&layout, &at("{page}.pdf"), &[&at("3.pdf")], true);
    assert!(
        found.ends_with(&format!(
            "cannot write {}: it is the file being read",
            at("3.pdf").display()
        )),
        "{found}"
    );
    assert!(!at("1.pdf").exists());
    let found = error(&layout, &at("{page}.tif"), &[], false);
    assert!(
        found.ends_with(": its name must end in .pdf or .png"),
        "{found}"
    );
    let found = error(&layout, &at("{feature.owner}.pdf"), &[], false);
    assert!(
        found.ends_with("the name of the file names the column owner, which the layer of the atlas does not have"),
        "{found}"
    );
    layout.atlas = None;
    let found = error(&layout, &at("{feature.name}.pdf"), &[], false);
    assert!(
        found.ends_with("the name of the file has {feature.name}, and the layout is not an atlas"),
        "{found}"
    );
}

#[test]
fn a_name_of_a_file_made_of_fields_is_one_that_every_system_can_hold() {
    let (folder, project) = hills_and_sites();
    let mut layout = atlas(Others::Faded);
    layout.atlas = None;
    let web = Web::new(None);
    let named = |project_name: &str, file: &str| {
        let printing = geotiffy_core::Printing {
            project: project_name.into(),
            ..printing(&web, None)
        };
        let printed = (project.print_layout_files(
            &layout,
            &folder.path().join(file),
            &[],
            true,
            &printing,
            &mut go_on,
        ))
        .unwrap();
        names(&printed.files).remove(0)
    };
    assert_eq!(named("a/b:c*d", "{project}.pdf"), "a_b_c_d.pdf");
    assert_eq!(named("con", "{project}.pdf"), "_con.pdf");
    assert_eq!(named("Lpt1", "{project}.x.pdf"), "_Lpt1.x.pdf");
    assert_eq!(named("", "{project}.pdf"), "1.pdf");
    // Too long, it is cut where a letter ends.
    let long = format!("a{}", "é".repeat(150));
    let name = named(&long, "{project}.pdf");
    assert_eq!(name, format!("a{}.pdf", "é".repeat(99)));
    // What is not a field stays as it is, and so does a name without fields.
    assert_eq!(named("x", "{other} {date}.pdf"), "{other} 2026-12-26.pdf");
    assert_eq!(named("x", "plain.pdf"), "plain.pdf");
}
