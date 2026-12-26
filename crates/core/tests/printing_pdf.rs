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
