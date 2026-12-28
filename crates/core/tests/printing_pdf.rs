//! Layouts printed as PDF: what a reader that is not ours draws of them is what the picture of the same page shows.

use std::fs;
use std::path::Path;

use geotiffy_core::{
    Align, Crs, Frame, Grid, ItemContent, LayerContent, LegendItem, MapItem, MapPlace, North,
    NorthArrowItem, Page, PageItem, Paper, Picture, PictureItem, Project, ProjectLayer,
    ProjectLayout, Raster, ScaleBarItem, TextItem, Units,
};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::peniko::ImageAlphaType;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use tempfile::TempDir;

const UTM: u32 = 32631;

/// A project of the hills in UTM, viewing all of them, in a folder of its own.
fn hills() -> (TempDir, Project) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_hills(&file, UTM, (500_000.0, 4_983_000.0), (10.0, -10.0));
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
    (folder, project)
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

/// A page 254 by 127 mm, which is 720 by 360 points, with these items.
fn page(name: &str, items: Vec<PageItem<usize>>) -> ProjectLayout {
    ProjectLayout {
        name: name.into(),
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

fn go_on(_: f64) -> std::ops::ControlFlow<()> {
    std::ops::ControlFlow::Continue(())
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

/// The first page of a PDF file as hayro draws it, on white, at a resolution.
fn rendered(file: &Path, dots_per_inch: u32) -> Picture {
    let pdf = hayro::hayro_syntax::Pdf::new(fs::read(file).unwrap()).unwrap();
    let pages = pdf.pages();
    assert_eq!(pages.len(), 1);
    let scale = dots_per_inch as f32 / 72.0;
    let pixmap = hayro::render(
        &pages[0],
        &RenderCache::new(),
        &InterpreterSettings::default(),
        // Our letters are drawn as the font has them, without hints.
        &RenderSettings {
            hinting: false,
            ..RenderSettings::default()
        },
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    let (width, height) = (usize::from(pixmap.width()), usize::from(pixmap.height()));
    Picture {
        width,
        height,
        rgba: pixmap.take_rgba8(ImageAlphaType::Alpha),
    }
}

/// How far apart two pictures are: the mean difference of their channels, and the share of pixels that differ by more
/// than a quarter in a channel.
fn apart(one: &Picture, other: &Picture) -> (f64, f64) {
    assert_eq!((one.width, one.height), (other.width, other.height));
    let (mut sum, mut far) = (0.0, 0);
    for (one, other) in one
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(other.rgba.as_chunks::<4>().0)
    {
        let differences = (0..3).map(|channel| one[channel].abs_diff(other[channel]));
        let largest = differences.clone().max().unwrap();
        sum += differences.map(f64::from).sum::<f64>() / 3.0;
        if largest > 64 {
            far += 1;
        }
    }
    let pixels = (one.width * one.height) as f64;
    (sum / pixels, far as f64 / pixels)
}

/// The largest difference of a channel between two pictures.
fn largest(one: &Picture, other: &Picture) -> u8 {
    assert_eq!((one.width, one.height), (other.width, other.height));
    (one.rgba.iter().zip(&other.rgba))
        .map(|(one, other)| one.abs_diff(*other))
        .max()
        .unwrap_or(0)
}

/// A page with an item of every kind: a map with a grid, a legend, a scale bar, a north arrow, a text, a picture, frames
/// and backgrounds.
fn every_kind(folder: &Path) -> ProjectLayout {
    let logo = folder.join("logo.png");
    fs::write(
        &logo,
        test_files::png(40, 20, |x, _| [255, (x * 6) as u8, 0]),
    )
    .unwrap();
    let mut map = item(
        5.0,
        5.0,
        120.0,
        100.0,
        ItemContent::Map(MapItem {
            name: "Map 1".into(),
            place: MapPlace::Area {
                west: 500_500.0,
                south: 4_981_500.0,
                east: 502_500.0,
                north: 4_982_500.0,
            },
            theme: None,
            scale: None,
            follows: None,
            marks: None,
            grid: Some(Grid::default()),
        }),
    );
    map.frame = Some(Frame::default());
    let mut legend = item(
        130.0,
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
        colour: [0, 128, 0, 160],
    });
    page(
        "Every kind",
        vec![
            map,
            legend,
            item(
                130.0,
                70.0,
                60.0,
                15.0,
                ItemContent::ScaleBar(ScaleBarItem {
                    map: "Map 1".into(),
                    units: Units::Metric,
                }),
            ),
            item(
                200.0,
                5.0,
                20.0,
                20.0,
                ItemContent::NorthArrow(NorthArrowItem {
                    map: "Map 1".into(),
                    north: North::True,
                }),
            ),
            item(
                130.0,
                90.0,
                60.0,
                30.0,
                ItemContent::Text(TextItem {
                    text: "Hills at {scale}\nprinted {date}".into(),
                    size: 14.0,
                    align: Align::Left,
                    colour: [0, 0, 120, 255],
                    map: None,
                }),
            ),
            picture,
        ],
    )
}

#[test]
fn a_page_written_as_pdf_is_drawn_by_another_reader_as_its_picture_shows_it() {
    let (folder, project) = hills();
    let layout = every_kind(folder.path());
    let web = geotiffy_core::Web::new(None);
    for dots_per_inch in [72, 144] {
        let printing = printing(&web, dots_per_inch);
        let picture = project
            .print_layout(&layout, &printing, &mut go_on)
            .unwrap();
        let file = folder.path().join(format!("page {dots_per_inch}.pdf"));
        project
            .print_layout_pdf(&layout, &file, &[], false, &printing, &mut go_on)
            .unwrap();
        // The picture, 40 by 20 pixels, keeps them: the page would only make them larger.
        let bytes = fs::read(&file).unwrap();
        let has = |text: &str| {
            bytes
                .windows(text.len())
                .any(|window| window == text.as_bytes())
        };
        assert!(has("/Width 40") && has("/Height 20"), "at {dots_per_inch}");
        let drawn = rendered(&file, dots_per_inch);
        let (mean, far) = apart(&drawn, &picture.drawing.picture);
        // Measured: 0.54 and 0.0016 at 72, 0.13 and 0.0006 at 144, where the two draw the edges of letters a little
        // differently.
        assert!(
            mean < 1.5 && far < 0.005,
            "at {dots_per_inch}: {mean} {far}"
        );
    }
}

/// The texts of a PDF, in order, as its content streams give them for copying: each run of letters says what it is.
pub(crate) fn texts(bytes: &[u8]) -> Vec<String> {
    let mut texts = Vec::new();
    let (open, close) = (b"stream\n".as_slice(), b"endstream".as_slice());
    let mut rest = bytes;
    while let Some(start) = rest.windows(open.len()).position(|window| window == open) {
        let after = &rest[start + open.len()..];
        let end = (after.windows(close.len()))
            .position(|window| window == close)
            .unwrap();
        let mut content = Vec::new();
        let decoded = std::io::Read::read_to_end(
            &mut flate2::read::ZlibDecoder::new(&after[..end]),
            &mut content,
        );
        rest = &after[end + close.len()..];
        if decoded.is_err() {
            continue;
        }
        let mark = b"/ActualText <FEFF".as_slice();
        let mut inside = content.as_slice();
        while let Some(at) = inside.windows(mark.len()).position(|window| window == mark) {
            let hex = &inside[at + mark.len()..];
            let hex = &hex[..hex.iter().position(|&byte| byte == b'>').unwrap()];
            let units: Vec<u16> = (hex.chunks(4))
                .map(|unit| u16::from_str_radix(std::str::from_utf8(unit).unwrap(), 16).unwrap())
                .collect();
            texts.push(String::from_utf16(&units).unwrap());
            inside = &inside[at + mark.len()..];
        }
    }
    texts
}

/// A text of the information of a PDF, as a reader gives its bytes: UTF-16 after its mark, or else one byte a letter.
fn information(bytes: &[u8]) -> String {
    match bytes.strip_prefix(&[0xfe, 0xff]) {
        Some(units) => {
            let units: Vec<u16> = (units.chunks(2))
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16(&units).unwrap()
        }
        None => bytes.iter().map(|&byte| char::from(byte)).collect(),
    }
}

#[test]
fn a_pdf_is_named_after_its_layout_finds_each_of_its_objects_and_is_the_same_each_time() {
    let (folder, project) = hills();
    let mut layout = every_kind(folder.path());
    // Characters that a string of a PDF has to escape, and letters beyond Latin.
    layout.name = r"Hills (north) \ Кама ) (".into();
    let web = geotiffy_core::Web::new(None);
    let printing = printing(&web, 72);
    let write = |name: &str| {
        let file = folder.path().join(name);
        project
            .print_layout_pdf(&layout, &file, &[], false, &printing, &mut go_on)
            .unwrap();
        fs::read(file).unwrap()
    };
    let bytes = write("one.pdf");
    assert_eq!(
        write("two.pdf"),
        bytes,
        "the same layout gives the same file"
    );
    let pdf = hayro::hayro_syntax::Pdf::new(bytes.clone()).unwrap();
    let about = pdf.metadata();
    assert_eq!(information(about.title.as_deref().unwrap()), layout.name);
    let creator = information(about.creator.as_deref().unwrap());
    assert_eq!(creator, format!("Geotiffy {}", env!("CARGO_PKG_VERSION")));
    // The table at the end says where each object begins.
    let mark = b"startxref";
    let at = (bytes.windows(mark.len()))
        .rposition(|window| window == mark)
        .unwrap();
    let after = std::str::from_utf8(&bytes[at + mark.len()..]).unwrap();
    let start: usize = after.split_whitespace().next().unwrap().parse().unwrap();
    let mut lines = std::str::from_utf8(&bytes[start..at]).unwrap().lines();
    assert_eq!(lines.next(), Some("xref"));
    let count: usize = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert!(count > 10, "{count}");
    assert_eq!(lines.next(), Some("0000000000 65535 f"));
    for number in 1..count {
        let entry = lines.next().unwrap();
        let offset: usize = entry[..10].parse().unwrap();
        assert!(entry.ends_with(" n"), "{entry}");
        let object = format!("{number} 0 obj");
        assert!(
            bytes[offset..].starts_with(object.as_bytes()),
            "object {number}"
        );
    }
    assert!(lines.next().unwrap().starts_with("trailer"));
}

/// Polygons that overlap, a line and points in UTM, named, with a label of their names. The file is in degrees.
fn features(folder: &Path, opacity: f32) -> ProjectLayer {
    let (utm, degrees) = (Crs::from_epsg(UTM).unwrap(), Crs::from_epsg(4326).unwrap());
    let in_degrees = |corners: &[(f64, f64)]| -> String {
        let corners = geotiffy_core::convert_points(&utm, &degrees, corners).unwrap();
        let corners: Vec<String> = (corners.iter())
            .map(|corner| {
                let (x, y) = corner.unwrap();
                format!("[{x}, {y}]")
            })
            .collect();
        corners.join(", ")
    };
    let square = |west: f64, south: f64| {
        let side = 700.0;
        in_degrees(&[
            (west, south),
            (west + side, south),
            (west + side, south + side),
            (west, south + side),
            (west, south),
        ])
    };
    let feature = |name: &str, geometry: String| {
        format!(
            r#"{{"type": "Feature", "properties": {{"name": "{name}"}}, "geometry": {geometry}}}"#
        )
    };
    let features = [
        feature(
            "West field",
            format!(
                r#"{{"type": "Polygon", "coordinates": [[{}]]}}"#,
                square(500_700.0, 4_981_600.0)
            ),
        ),
        feature(
            "East field",
            format!(
                r#"{{"type": "Polygon", "coordinates": [[{}]]}}"#,
                square(501_100.0, 4_981_700.0)
            ),
        ),
        feature(
            "Road",
            format!(
                r#"{{"type": "LineString", "coordinates": [{}]}}"#,
                in_degrees(&[
                    (500_550.0, 4_982_400.0),
                    (501_500.0, 4_982_100.0),
                    (502_400.0, 4_982_350.0)
                ])
            ),
        ),
        feature(
            "Well",
            format!(
                r#"{{"type": "MultiPoint", "coordinates": [{}]}}"#,
                in_degrees(&[(502_000.0, 4_981_700.0), (502_300.0, 4_981_900.0)])
            ),
        ),
    ];
    let file = folder.join("features.geojson");
    let text = format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        features.join(", ")
    );
    fs::write(&file, text).unwrap();
    ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        content: LayerContent::Vector {
            file,
            style: geotiffy_core::VectorStyle {
                colour: [200, 40, 40],
                width: 2.0,
                size: 8.0,
                fill: 0.6,
                shape: geotiffy_core::PointShape::Square,
                label: Some(geotiffy_core::Label {
                    by: geotiffy_core::Quantity::Column("name".into()),
                    size: 11.0,
                    colour: [20, 20, 120],
                }),
                ..geotiffy_core::VectorStyle::nth(0)
            },
            assumed: None,
            table: None,
            layer: None,
        },
        name: "Features".into(),
        is_visible: true,
        opacity,
    }
}

/// A page of one map item, of the area that the features lie in.
fn one_map(x: f64, width: f64) -> ProjectLayout {
    let mut map = item(
        x,
        5.0,
        width,
        117.0,
        ItemContent::Map(MapItem {
            name: "Map 1".into(),
            place: MapPlace::Area {
                west: 500_500.0,
                south: 4_981_500.0,
                east: 502_500.0,
                north: 4_982_500.0,
            },
            theme: None,
            scale: None,
            follows: None,
            marks: None,
            grid: None,
        }),
    );
    map.frame = Some(Frame::default());
    page("Map", vec![map])
}

/// The hills with contour lines and their labels, at an opacity, under the features at another, the first in the list on
/// top.
fn hills_and_features(
    folder: &Path,
    project: &Project,
    with_contours: bool,
    opacities: (f32, f32),
) -> Project {
    let mut project = project.clone();
    let hills = &mut project.layers[0];
    hills.opacity = opacities.1;
    if let LayerContent::File { style, .. } = &mut hills.content
        && with_contours
    {
        style.contours = Some(geotiffy_core::ContourLines {
            has_labels: true,
            colour: [60, 30, 0],
            ..geotiffy_core::ContourLines::new()
        });
    }
    project.layers.insert(0, features(folder, opacities.0));
    project
}

#[test]
fn lines_shapes_labels_and_contour_lines_of_a_map_are_drawn_from_a_pdf_as_its_picture_shows_them_at_any_opacity()
 {
    let (folder, project) = hills();
    let layout = one_map(5.0, 244.0);
    let web = geotiffy_core::Web::new(None);
    let printing = printing(&web, 144);
    for opacities in [(1.0, 1.0), (0.5, 0.7)] {
        let project = hills_and_features(folder.path(), &project, true, opacities);
        let picture = project
            .print_layout(&layout, &printing, &mut go_on)
            .unwrap();
        let file = folder.path().join(format!("map {opacities:?}.pdf"));
        project
            .print_layout_pdf(&layout, &file, &[], false, &printing, &mut go_on)
            .unwrap();
        let bytes = fs::read(&file).unwrap();
        // The labels are text that a reader finds, those of the features after those of the lines below them.
        let found = texts(&bytes);
        let of_features = ["West field", "East field", "Road", "Well"];
        assert!(found.ends_with(&of_features.map(String::from)), "{found:?}");
        assert!(
            found.len() > 4
                && found[..found.len() - 4]
                    .iter()
                    .all(|text| text.parse::<f64>().is_ok()),
            "{found:?}"
        );
        let drawn = rendered(&file, 144);
        let (mean, far) = apart(&drawn, &picture.drawing.picture);
        // Measured: 0.25 and 0.00003 at full opacity, 0.29 and 0.000001 at less. Overlapping fills that got darker where
        // they meet make the first 1.43.
        assert!(mean < 0.75 && far < 0.001, "{opacities:?}: {mean} {far}");
    }
}

#[test]
fn lines_shapes_and_points_of_a_map_in_a_pdf_stay_sharp_when_it_is_drawn_larger() {
    let (folder, project) = hills();
    let mut project = hills_and_features(folder.path(), &project, false, (1.0, 1.0));
    if let LayerContent::Vector { style, .. } = &mut project.layers[0].content {
        style.label = None;
    }
    let layout = one_map(5.0, 244.0);
    let web = geotiffy_core::Web::new(None);
    let file = folder.path().join("map.pdf");
    project
        .print_layout_pdf(&layout, &file, &[], false, &printing(&web, 72), &mut go_on)
        .unwrap();
    // Drawn four times as fine as it was written, it is the picture at that resolution, but for the hills.
    let picture = project
        .print_layout(&layout, &printing(&web, 288), &mut go_on)
        .unwrap();
    let (mean, far) = apart(&rendered(&file, 288), &picture.drawing.picture);
    // Measured: 0.26, and 0.0000005 far apart. Pictures of the features made larger are 0.54, and 0.0018 far apart.
    assert!(mean < 0.4 && far < 0.0002, "{mean} {far}");
}

#[test]
fn a_map_too_large_for_one_picture_is_written_into_a_pdf_in_pieces_that_show_it_as_its_picture_does()
 {
    let (folder, project) = hills();
    // Contour lines are traced a piece at a time too.
    let project = hills_and_features(folder.path(), &project, true, (1.0, 1.0));
    // 240 mm at 600 dots per inch is 5669 pixels: two pieces across.
    let layout = one_map(5.0, 240.0);
    let web = geotiffy_core::Web::new(None);
    let file = folder.path().join("large.pdf");
    project
        .print_layout_pdf(&layout, &file, &[], false, &printing(&web, 600), &mut go_on)
        .unwrap();
    let bytes = fs::read(&file).unwrap();
    let pictures = (bytes.windows(b"/Subtype/Image".len()))
        .filter(|window| *window == b"/Subtype/Image")
        .count();
    assert_eq!(pictures, 2);
    // The first reaches a pixel under the second, which other readers may otherwise draw a hairline between.
    let has = |text: &str| {
        bytes
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    };
    assert!(has("/Width 4097") && has("/Width 1573"));
    // Together they show what the picture of the page does.
    let picture = project
        .print_layout(&layout, &printing(&web, 600), &mut go_on)
        .unwrap();
    let (mean, far) = apart(&rendered(&file, 600), &picture.drawing.picture);
    // Measured: 0.2, and 0.00002 far apart. A piece of a picture or of contour lines out of its place makes them 3 and
    // 0.02 or more.
    assert!(mean < 0.5 && far < 0.0001, "{mean} {far}");
}

#[test]
fn labels_of_a_map_larger_than_a_picture_may_be_are_placed_in_fewer_pixels_and_drawn_as_large_on_paper()
 {
    let (folder, project) = hills();
    let mut project = hills_and_features(folder.path(), &project, false, (1.0, 1.0));
    // Only the features: a raster of half a billion pixels would take long.
    project.layers.truncate(1);
    let mut layout = one_map(5.0, 990.0);
    layout.page.paper = Paper::Own {
        width: 1000.0,
        height: 1000.0,
    };
    layout.items[0].height = 990.0;
    let web = geotiffy_core::Web::new(None);
    let write = |dots_per_inch: u32| {
        let file = folder.path().join(format!("large {dots_per_inch}.pdf"));
        project
            .print_layout_pdf(
                &layout,
                &file,
                &[],
                false,
                &printing(&web, dots_per_inch),
                &mut go_on,
            )
            .unwrap();
        file
    };
    // 23386 pixels a side: 547 million.
    let fine = write(600);
    let found = texts(&fs::read(&fine).unwrap());
    assert_eq!(found, ["West field", "East field", "Road", "Well"]);
    // As they are at a resolution where they have their places in all of its pixels.
    let coarse = write(72);
    let (mean, far) = apart(&rendered(&fine, 20), &rendered(&coarse, 20));
    // Measured, of a page that is mostly white: 0.004, and 0.000011 far apart. Labels left as small as in the fewer
    // pixels make 0.022 and 0.00023; labels as large in them as in all of its pixels 0.046 and 0.0005.
    assert!(mean < 0.01 && far < 0.00005, "{mean} {far}");
}

/// The filters of the pictures of a PDF, each with its width and how many bytes it takes, in the order they were written.
fn pictures(bytes: &[u8]) -> Vec<(String, usize, usize)> {
    let text = String::from_utf8_lossy(bytes);
    let mut found = Vec::new();
    let objects: Vec<&str> = text.split("/Subtype/Image").collect();
    for (before, object) in objects.iter().zip(&objects[1..]) {
        let head = &object[..object.find(">>").unwrap()];
        let length = before.rsplit("/Length ").next().unwrap();
        let length = length.split('/').next().unwrap().parse().unwrap();
        let filter = head.split("/Filter/").nth(1).unwrap();
        let filter = filter.split('/').next().unwrap().to_owned();
        let width = head.split("/Width ").nth(1).unwrap();
        let width = width.split('/').next().unwrap().parse().unwrap();
        found.push((filter, width, length));
    }
    found
}

#[test]
fn the_pictures_of_maps_in_a_pdf_can_be_jpeg_smaller_and_close_to_lossless_and_picture_items_keep_their_pixels()
 {
    let (folder, mut project) = hills();
    // Bright where they end, beside what is see-through, where a JPEG blurs.
    if let LayerContent::File { style, .. } = &mut project.layers[0].content
        && let geotiffy_core::Colours::Ramp { is_reversed, .. } = &mut style.colours
    {
        *is_reversed = true;
    }
    let mut layout = every_kind(folder.path());
    // Beyond the hills on the west, so that the map is see-through there.
    if let ItemContent::Map(map) = &mut layout.items[0].content {
        map.place = MapPlace::Area {
            west: 499_500.0,
            south: 4_981_500.0,
            east: 501_500.0,
            north: 4_982_500.0,
        };
        // A line of it would lie over the edge, at 500000.
        map.grid = None;
    }
    let web = geotiffy_core::Web::new(None);
    let write = |jpeg: Option<u8>| {
        let file = folder.path().join(format!("{jpeg:?}.pdf"));
        let printing = geotiffy_core::Printing {
            jpeg,
            ..printing(&web, 144)
        };
        project
            .print_layout_pdf(&layout, &file, &[], false, &printing, &mut go_on)
            .unwrap();
        file
    };
    let (lossless, lossy) = (write(None), write(Some(85)));
    let bytes = fs::read(&lossy).unwrap();
    // The map's colours, what it covers of the page, and the picture item as it is.
    let found = pictures(&bytes);
    let kinds: Vec<(&str, usize)> = (found.iter())
        .map(|(filter, width, _)| (filter.as_str(), *width))
        .collect();
    let expected = [
        ("FlateDecode", 681),
        ("DCTDecode", 681),
        ("FlateDecode", 40),
    ];
    assert_eq!(kinds, expected, "{found:?}");
    let before = pictures(&fs::read(&lossless).unwrap());
    // Measured: 35067 bytes lossless, 16980 as JPEG.
    let sizes = (before[1].2, found[1].2);
    assert!(sizes.1 * 2 < sizes.0, "{sizes:?}");
    let (drawn, before) = (rendered(&lossy, 144), rendered(&lossless, 144));
    // Measured: 0.14 apart, and 3 at most, beside what is see-through too.
    let (mean, most) = (apart(&drawn, &before).0, largest(&drawn, &before));
    assert!(mean < 0.5 && most < 12, "{mean} {most}");
}

#[test]
fn jpeg_pictures_are_refused_for_a_picture_of_a_page_and_at_a_quality_that_cannot_be() {
    let (folder, project) = hills();
    let layout = every_kind(folder.path());
    let web = geotiffy_core::Web::new(None);
    let printing = |jpeg| geotiffy_core::Printing {
        jpeg: Some(jpeg),
        ..printing(&web, 72)
    };
    let error = project
        .print_layout(&layout, &printing(85), &mut go_on)
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "cannot print the layout Every kind: only a PDF can have JPEG pictures: a picture of a page is lossless"
    );
    let error = project
        .print_item(&layout, 0, &printing(85), &mut go_on)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .ends_with("only a PDF can have JPEG pictures: a picture of a page is lossless")
    );
    for quality in [0, 101] {
        let file = folder.path().join("page.pdf");
        let error = project
            .print_layout_pdf(&layout, &file, &[], false, &printing(quality), &mut go_on)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            format!(
                "cannot print the layout Every kind: the quality of JPEG pictures is from 1 to 100, not {quality}"
            )
        );
        assert!(!file.exists());
    }
}

/// A viewport of a PDF that places a map on the earth, as read back from its file.
#[derive(Debug)]
struct ReadViewport {
    name: String,
    /// Left, bottom, right and top, in points from the bottom left of the page.
    bounds: Vec<f64>,
    /// Latitude, longitude, four times: the bottom left, top left, top right and bottom right.
    degrees: Vec<f64>,
    system: String,
    epsg: Option<i32>,
    wkt: String,
}

fn from_hex(hex: &str) -> Vec<u8> {
    (hex.as_bytes().chunks(2))
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn viewports(bytes: &[u8]) -> Vec<ReadViewport> {
    let text = String::from_utf8_lossy(bytes);
    let between = |text: &str, from: &str, to: &str| -> String {
        let start = text.find(from).unwrap() + from.len();
        text[start..start + text[start..].find(to).unwrap()].to_owned()
    };
    let numbers = |list: String| -> Vec<f64> {
        list.split_whitespace()
            .map(|number| number.parse().unwrap())
            .collect()
    };
    (text.split("/Type /Viewport").skip(1))
        .map(|viewport| {
            let name = from_hex(&between(viewport, "/Name <FEFF", ">"));
            let units: Vec<u16> = (name.chunks(2))
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            ReadViewport {
                name: String::from_utf16(&units).unwrap(),
                bounds: numbers(between(viewport, "/BBox [", "]")),
                degrees: numbers(between(viewport, "/GPTS [", "]")),
                system: between(viewport, "/GCS <</Type /", " "),
                epsg: viewport
                    .contains("/EPSG ")
                    .then(|| between(viewport, "/EPSG ", " ").parse().unwrap()),
                wkt: String::from_utf8(from_hex(&between(viewport, "/WKT <", ">"))).unwrap(),
            }
        })
        .collect()
}

/// Where the corners of the part of the map item of `every_kind` that is on a page of 360 points lie on the map: from the
/// rectangle of a viewport, through the whole item, which shows `place` in full around its middle.
fn corners_on_map(bounds: &[f64], place: [f64; 4], item: [f64; 4]) -> Vec<(f64, f64)> {
    let mm = 72.0 / 25.4;
    let [west, south, east, north] = place;
    let [x, y, width, height] = item.map(|it| it * mm);
    let per_point = ((east - west) / width).max((north - south) / height);
    let middle = ((west + east) / 2.0, (south + north) / 2.0);
    let easting = |left: f64| middle.0 + (left - (x + width / 2.0)) * per_point;
    let northing = |up: f64| middle.1 - ((360.0 - up) - (y + height / 2.0)) * per_point;
    let [left, bottom, right, top] = [bounds[0], bounds[1], bounds[2], bounds[3]];
    vec![
        (easting(left), northing(bottom)),
        (easting(left), northing(top)),
        (easting(right), northing(top)),
        (easting(right), northing(bottom)),
    ]
}

#[test]
fn a_map_item_in_a_pdf_says_where_the_corners_of_its_part_on_the_page_lie_on_the_earth() {
    let (folder, project) = hills();
    let web = geotiffy_core::Web::new(None);
    let place = [500_500.0, 4_981_500.0, 502_500.0, 4_982_500.0];
    // Wholly on the page, and with its left a fifth off it.
    for x in [5.0, -24.0] {
        let mut layout = every_kind(folder.path());
        layout.items[0].x = x;
        let file = folder.path().join(format!("placed {x}.pdf"));
        let printing = printing(&web, 72);
        let printed = project
            .print_layout_pdf(&layout, &file, &[], false, &printing, &mut go_on)
            .unwrap();
        assert!(printed.notes.is_empty(), "{:?}", printed.notes);
        let found = viewports(&fs::read(&file).unwrap());
        let [viewport] = &found[..] else {
            panic!("{found:?}")
        };
        assert_eq!(
            (
                viewport.name.as_str(),
                viewport.system.as_str(),
                viewport.epsg
            ),
            ("Map 1", "PROJCS", Some(UTM as i32))
        );
        assert!(
            viewport.wkt.starts_with("PROJCS[\"WGS 84 / UTM zone 31N\""),
            "{}",
            viewport.wkt
        );
        // The page's rectangle of the item, or its part from the edge of the page.
        let left = (x.max(0.0) * 72.0 / 25.4).round();
        let right = ((x + 120.0) * 72.0 / 25.4).round();
        assert_eq!(
            viewport.bounds,
            [left, 360.0 - 298.0, right, 360.0 - 14.0],
            "at {x}"
        );
        let corners = corners_on_map(&viewport.bounds, place, [x, 5.0, 120.0, 100.0]);
        let (utm, degrees) = (Crs::from_epsg(UTM).unwrap(), Crs::from_epsg(4326).unwrap());
        let expected = geotiffy_core::convert_points(&utm, &degrees, &corners).unwrap();
        for (corner, expected) in viewport.degrees.chunks(2).zip(expected) {
            let (longitude, latitude) = expected.unwrap();
            // A billionth of a degree is a tenth of a millimetre.
            assert!(
                (corner[0] - latitude).abs() < 1e-8 && (corner[1] - longitude).abs() < 1e-8,
                "at {x}: {corner:?} against {latitude} {longitude}"
            );
        }
    }
}

#[test]
fn a_map_in_degrees_is_placed_on_the_earth_by_its_own_corners() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hills.tif");
    test_files::write_hills(&file, 4326, (2.0, 45.2), (0.001, -0.001));
    let (_hills_folder, mut project) = hills();
    project.crs = Some(Crs::from_epsg(4326).unwrap());
    if let LayerContent::File { file: shown, .. } = &mut project.layers[0].content {
        *shown = file.clone();
    }
    let place = [2.05, 45.05, 2.25, 45.15];
    let mut layout = every_kind(folder.path());
    if let ItemContent::Map(map) = &mut layout.items[0].content {
        map.place = MapPlace::Area {
            west: place[0],
            south: place[1],
            east: place[2],
            north: place[3],
        };
        map.grid = None;
    }
    let web = geotiffy_core::Web::new(None);
    let pdf = folder.path().join("degrees.pdf");
    project
        .print_layout_pdf(&layout, &pdf, &[], false, &printing(&web, 72), &mut go_on)
        .unwrap();
    let found = viewports(&fs::read(&pdf).unwrap());
    let [viewport] = &found[..] else {
        panic!("{found:?}")
    };
    assert_eq!(
        (viewport.system.as_str(), viewport.epsg),
        ("GEOGCS", Some(4326))
    );
    assert!(
        viewport.wkt.starts_with("GEOGCS[\"WGS 84\""),
        "{}",
        viewport.wkt
    );
    let corners = corners_on_map(&viewport.bounds, place, [5.0, 5.0, 120.0, 100.0]);
    for (corner, (longitude, latitude)) in viewport.degrees.chunks(2).zip(corners) {
        assert!(
            (corner[0] - latitude).abs() < 1e-8 && (corner[1] - longitude).abs() < 1e-8,
            "{corner:?} against {latitude} {longitude}"
        );
    }
}

#[test]
fn a_map_without_a_coordinate_system_or_in_3d_is_not_placed_on_the_earth_and_the_notes_say_so() {
    let (folder, project) = hills();
    let web = geotiffy_core::Web::new(None);
    // A picture as a raster, which says nothing of where it lies.
    let picture = folder.path().join("plain.png");
    fs::write(
        &picture,
        test_files::png(60, 40, |x, y| [(x * 4) as u8, (y * 6) as u8, 90]),
    )
    .unwrap();
    let mut plain = project.clone();
    plain.crs = None;
    plain.view = None;
    if let LayerContent::File { file, style, .. } = &mut plain.layers[0].content {
        *file = picture.clone();
        *style = Raster::open(&picture).unwrap().first_style().unwrap();
    }
    let mut layout = every_kind(folder.path());
    layout.items.truncate(1);
    if let ItemContent::Map(map) = &mut layout.items[0].content {
        map.place = MapPlace::View(1);
        map.grid = None;
    }
    let file = folder.path().join("plain.pdf");
    let printed = plain
        .print_layout_pdf(&layout, &file, &[], false, &printing(&web, 72), &mut go_on)
        .unwrap();
    assert!(viewports(&fs::read(&file).unwrap()).is_empty());
    assert_eq!(
        printed.notes,
        ["map Map 1: the PDF does not place it on the earth: the map has no coordinate system"]
    );
    // Seen in 3D, by a stand-in for the 3D view.
    let mut seen = project.clone();
    seen.scene = Some(geotiffy_core::ProjectScene {
        heights: 0,
        camera: geotiffy_core::Camera {
            target: (501_500.0, 4_982_000.0),
            height: 0.0,
            heading: 0.0,
            tilt: 0.5,
            distance: 2000.0,
        },
        exaggeration: 1.0,
        is_lit: false,
    });
    let in_3d = |_: &Project,
                 _: &geotiffy_core::ProjectScene,
                 (width, height): (usize, usize),
                 _: geotiffy_core::OnProgress| {
        Ok(geotiffy_core::MapPicture {
            drawing: geotiffy_core::Drawing {
                picture: Picture {
                    width,
                    height,
                    rgba: vec![128; width * height * 4],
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
    let file = folder.path().join("seen.pdf");
    let printed = seen
        .print_layout_pdf(&layout, &file, &[], false, &printing, &mut go_on)
        .unwrap();
    assert!(viewports(&fs::read(&file).unwrap()).is_empty());
    assert_eq!(
        printed.notes,
        ["map Map 1: the PDF does not place it on the earth: it is seen in 3D"]
    );
}
