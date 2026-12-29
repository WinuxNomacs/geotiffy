//! What changed between two surveys: cut, fill, and the areas of each.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Base, Block, ChangeReport, Changing, CutAndFill, Outline, Outlines, Raster, Report,
    ReportTable, Window, write_change_areas,
};
use tempfile::TempDir;
use test_files::{NODATA, write_heights};

const CORNER: (f64, f64) = (500_000.0, 4_000_000.0);
/// So that a pixel covers 4 square metres.
const PIXEL: f64 = 2.0;
const SIZE: (usize, usize) = (40, 30);

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

/// Sloping ground, without data in its first pixel.
fn ground(x: usize, y: usize) -> f32 {
    match (x, y) {
        (0, 0) => f32::NAN,
        _ => 100.0 + 0.1 * x as f32 - 0.05 * y as f32,
    }
}

/// A heap of 2 metres with a hole dug 1 metre deep in it, a pit of 1 metre that is 1.5 deep in one place, a speck raised by half a
/// metre and a change of 4 millimetres. Without data in the last pixel.
fn changed(x: usize, y: usize) -> f32 {
    let change = match (x, y) {
        (9..11, 7) => -1.0,
        (5..15, 5..10) => 2.0,
        (27, 22) => -1.5,
        (25..30, 20..24) => -1.0,
        (35, 2) => 0.5,
        (20, 15) => 0.004,
        (39, 29) => f32::NAN,
        _ => 0.0,
    };
    ground(x, y) + change
}

fn surveys() -> (TempDir, PathBuf, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let (before, after) = (
        folder.path().join("before.tif"),
        folder.path().join("after.tif"),
    );
    write_heights(&before, SIZE, CORNER, PIXEL, ground);
    write_heights(&after, SIZE, CORNER, PIXEL, changed);
    (folder, before, after)
}

fn all(path: &Path) -> Vec<f64> {
    let raster = Raster::open(path).unwrap();
    let window = Window {
        x: 0,
        y: 0,
        width: SIZE.0,
        height: SIZE.1,
    };
    let values = raster.read(1, window, SIZE.0, SIZE.1).unwrap();
    let real = |value: f64| match value == NODATA {
        true => f64::NAN,
        false => value,
    };
    values.into_iter().map(real).collect()
}

/// The ground that a pixel covers, in square metres: a map in UTM stretches it a little, here by 0.08 %.
fn ground_of_pixel(found: &CutAndFill) -> f64 {
    let area = found.area_without_data / 2.0;
    assert!(near(area, PIXEL * PIXEL, 0.01), "{found:?}");
    area
}

/// Cut, fill, what is ignored, and the area without data, from the values as they are stored.
fn summed(before: &Path, after: &Path, ignore_below: f64, area: f64) -> [f64; 4] {
    let mut sums = [0.0; 4];
    for (after, before) in all(after).into_iter().zip(all(before)) {
        let change = after - before;
        match change {
            _ if change.is_nan() => sums[3] += area,
            _ if change.abs() < ignore_below => sums[2] += change.abs() * area,
            _ if change < 0.0 => sums[0] -= change * area,
            _ => sums[1] += change * area,
        }
    }
    sums
}

fn near(found: f64, wanted: f64, within: f64) -> bool {
    (found - wanted).abs() <= within
}

#[test]
fn cut_and_fill_are_summed_as_the_pixels_say_and_small_changes_are_ignored() {
    let (_folder, before_file, after_file) = surveys();
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    for ignore_below in [0.0, 0.01] {
        let found = after
            .cut_and_fill(1, &before, 1, ignore_below, &mut go_on)
            .unwrap();
        let pixel = ground_of_pixel(&found);
        let [cut, fill, ignored, without] = summed(&before_file, &after_file, ignore_below, pixel);
        assert!(found.in_metres);
        // Pixels in other rows cover a little more or less ground.
        assert!(
            near(found.cut, cut, 1e-4) && near(found.fill, fill, 1e-4),
            "{found:?} {cut} {fill}"
        );
        assert!(
            near(found.ignored_cut + found.ignored_fill, ignored, 1e-4),
            "{found:?}"
        );
        assert!(near(found.area_without_data, without, 1e-4));
        let area = found.cut_area + found.fill_area + found.ignored_area + found.area_without_data;
        assert!(near(area, (SIZE.0 * SIZE.1) as f64 * pixel, 0.01), "{area}");
        // What the heights were made with, but for the rounding of the file.
        let fill = 48.0 * 2.0 + 0.5 + if ignore_below > 0.0 { 0.0 } else { 0.004 };
        assert!(near(found.fill, fill * pixel, 0.01), "{found:?}");
        assert!(
            near(found.cut, (2.0 + 19.0 + 1.5) * pixel, 0.01),
            "{found:?}"
        );
        assert!(near(found.net(), found.fill - found.cut, 0.0));
        assert!(near(found.largest_cut.unwrap(), 1.5, 1e-4));
        assert!(near(found.largest_fill.unwrap(), 2.0, 1e-4));
    }
    let ignoring = after.cut_and_fill(1, &before, 1, 0.01, &mut go_on).unwrap();
    let pixel = ground_of_pixel(&ignoring);
    assert!(
        near(ignoring.ignored_fill, 0.004 * pixel, 1e-4),
        "{ignoring:?}"
    );
    assert!(near(ignoring.fill_area, 49.0 * pixel, 1e-6));
    // As the volume between them.
    let base = Base::Raster {
        raster: &before,
        band: 1,
    };
    let volume = &after.volumes(1, None, &base, &mut go_on).unwrap().volumes[0];
    let all = after.cut_and_fill(1, &before, 1, 0.0, &mut go_on).unwrap();
    assert!(near(volume.above, all.fill, 1e-9) && near(volume.below, all.cut, 1e-9));
}

#[test]
fn heights_in_another_unit_are_compared_in_that_of_the_later_survey() {
    let (folder, _, after_file) = surveys();
    let before_file = folder.path().join("feet.tif");
    write_heights(&before_file, SIZE, CORNER, PIXEL, |x, y| {
        ground(x, y) / 0.3048
    });
    test_files::measure_in(&before_file, "ft");
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    let found = after.cut_and_fill(1, &before, 1, 0.01, &mut go_on).unwrap();
    let pixel = ground_of_pixel(&found);
    assert!(
        near(found.fill, (48.0 * 2.0 + 0.5) * pixel, 0.01),
        "{found:?}"
    );
    assert!(near(found.cut, 22.5 * pixel, 0.01), "{found:?}");
}

#[test]
fn each_patch_of_cut_and_fill_is_an_area_numbered_by_its_volume() {
    let (folder, before_file, after_file) = surveys();
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    let result = folder.path().join("areas.gpkg");
    let how = Changing {
        ignore_below: 0.01,
        smallest: 2,
        ..Changing::default()
    };
    let made = write_change_areas(&after, 1, &before, 1, &how, &result, false, &mut go_on).unwrap();
    assert_eq!(
        made.totals,
        after.cut_and_fill(1, &before, 1, 0.01, &mut go_on).unwrap()
    );
    let pixel = ground_of_pixel(&made.totals);
    // The speck is too small to number.
    assert_eq!(made.left_out, 1);
    assert!(near(made.left_out_fill, 0.5 * pixel, 1e-4) && made.left_out_cut == 0.0);
    let found: Vec<_> = (made.areas.iter())
        .map(|area| (area.number, area.is_cut, area.pixels))
        .collect();
    // The heap, with a hole where the pit within it lies, the pit, and the hole.
    assert_eq!(found, [(1, false, 48), (2, true, 20), (3, true, 2)]);
    for area in &made.areas {
        assert!(
            near(area.area, area.pixels as f64 * pixel, 1e-6),
            "{area:?}"
        );
    }
    let volumes = made.areas.iter().map(|area| area.volume);
    for (volume, wanted) in volumes.zip([48.0 * 2.0, 22.5 - 2.0, 2.0]) {
        assert!(near(volume, wanted * pixel, 0.01), "{volume} {wanted}");
    }
    assert!(near(made.areas[1].largest, 1.5, 1e-4));
    let heap = made.areas[0].bounds;
    assert_eq!(
        (heap.west, heap.east, heap.north, heap.south),
        (
            CORNER.0 + 10.0,
            CORNER.0 + 30.0,
            CORNER.1 - 10.0,
            CORNER.1 - 20.0
        )
    );

    let written = test_files::read_changed_areas(&result);
    assert_eq!(written.len(), 3);
    for (area, found) in written.iter().zip(&made.areas) {
        assert_eq!(area.number as usize, found.number);
        assert_eq!(area.change, if found.is_cut { "cut" } else { "fill" });
        // Each polygon is the patch whose numbers it carries, and its area is that on the map.
        assert!(
            near(area.drawn_area, found.pixels as f64 * PIXEL * PIXEL, 1e-6),
            "{area:?}"
        );
        assert!(near(area.area, found.area, 1e-9));
        assert!(near(area.volume, found.volume, 1e-9) && near(area.largest, found.largest, 1e-9));
        let bounds = found.bounds;
        assert_eq!(
            area.bounds,
            (bounds.west, bounds.south, bounds.east, bounds.north)
        );
    }

    // Every patch, as a GeoJSON file.
    let every = folder.path().join("every.geojson");
    let how = Changing { smallest: 1, ..how };
    let made = write_change_areas(&after, 1, &before, 1, &how, &every, false, &mut go_on).unwrap();
    assert_eq!((made.areas.len(), made.left_out), (4, 0));
    assert_eq!(test_files::read_changed_areas(&every).len(), 4);
}

#[test]
fn what_cannot_be_numbered_is_refused_and_leaves_nothing() {
    let (_folder, before_file, after_file) = surveys();
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    let refused = |how: Changing, name: &str| {
        let folder = tempfile::tempdir().unwrap();
        let result = folder.path().join(name);
        let made = write_change_areas(&after, 1, &before, 1, &how, &result, false, &mut go_on);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
        made.unwrap_err().to_string()
    };
    let usual = Changing {
        ignore_below: 0.01,
        ..Changing::default()
    };
    let cases = [
        (
            usual.clone(),
            "areas.dxf",
            "GeoJSON, a Shapefile or a GeoPackage",
        ),
        (
            Changing {
                ignore_below: -1.0,
                ..usual.clone()
            },
            "areas.gpkg",
            "0 or more",
        ),
        (
            Changing {
                ignore_below: f64::NAN,
                ..usual.clone()
            },
            "areas.gpkg",
            "0 or more",
        ),
        (
            Changing {
                ignore_below: 10.0,
                ..usual.clone()
            },
            "areas.gpkg",
            "nothing changed by as much",
        ),
        (
            Changing {
                smallest: 1000,
                ..usual.clone()
            },
            "areas.gpkg",
            "smaller than 1000 pixels",
        ),
        (
            Changing {
                most: 2,
                ..usual.clone()
            },
            "areas.gpkg",
            "it would make 4 areas, and at most 2",
        ),
        (
            Changing {
                smallest: 0,
                ..usual.clone()
            },
            "areas.gpkg",
            "1 pixel or more",
        ),
    ];
    for (how, name, wanted) in cases {
        let message = refused(how, name);
        assert!(message.contains(wanted), "{message}");
    }
    let stopped = |done: f64| match done > 0.5 {
        true => ControlFlow::Break(()),
        false => ControlFlow::Continue(()),
    };
    let folder = tempfile::tempdir().unwrap();
    let result = folder.path().join("areas.gpkg");
    let made = write_change_areas(&after, 1, &before, 1, &usual, &result, false, &mut {
        stopped
    });
    assert!(made.unwrap_err().is_cancelled());
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

fn rectangle(name: &str, x: (f64, f64), y: (f64, f64)) -> Outline {
    let at = |x: f64, y: f64| (CORNER.0 + x * PIXEL, CORNER.1 - y * PIXEL);
    Outline {
        name: name.into(),
        polygons: vec![vec![vec![
            at(x.0, y.0),
            at(x.1, y.0),
            at(x.1, y.1),
            at(x.0, y.1),
        ]]],
    }
}

fn areas(after: &Raster, list: Vec<Outline>) -> Outlines {
    Outlines {
        list,
        crs: after.info().crs.clone(),
        fields: Vec::new(),
        left_out: 0,
    }
}

#[test]
fn cut_and_fill_inside_areas_are_those_of_their_pixels_each_on_its_own() {
    let (_folder, before, after) = surveys();
    let (before, after) = (Raster::open(before).unwrap(), Raster::open(after).unwrap());
    let outlines = areas(
        &after,
        vec![
            rectangle("everything", (0.0, 40.0), (0.0, 30.0)),
            rectangle("heap", (4.0, 16.0), (4.0, 11.0)),
            rectangle("pit", (24.0, 31.0), (19.0, 25.0)),
            rectangle("over the edge", (30.0, 50.0), (0.0, 10.0)),
        ],
    );
    let found = after
        .cut_and_fill_within(1, &before, 1, 0.01, &outlines, &mut go_on)
        .unwrap();
    let whole = after.cut_and_fill(1, &before, 1, 0.01, &mut go_on).unwrap();
    let [everything, heap, pit, edge] = &found[..] else {
        panic!("{found:?}");
    };
    let same = |one: f64, other: f64| near(one, other, 1e-6);
    assert!(same(everything.cut, whole.cut) && same(everything.fill, whole.fill));
    assert!(same(everything.area_without_data, whole.area_without_data));
    assert_eq!(everything.largest_cut, whole.largest_cut);
    let pixel = ground_of_pixel(&whole);
    let close = |one: f64, other: f64| near(one, other, 0.01);
    // The hole of two pixels in the heap is cut.
    assert!(close(heap.fill, 48.0 * 2.0 * pixel), "{heap:?}");
    assert!(close(heap.cut, 2.0 * pixel), "{heap:?}");
    assert!(close(pit.cut, 20.5 * pixel) && pit.fill == 0.0, "{pit:?}");
    assert!(close(edge.fill, 0.5 * pixel) && edge.cut == 0.0, "{edge:?}");
    // Ten columns of ten rows lie beside the surveys.
    assert!(near(edge.area_without_data, 100.0 * pixel, 0.5), "{edge:?}");
}

#[test]
fn a_change_report_gives_the_totals_each_area_and_a_picture_with_cut_in_red() {
    let (_folder, before_file, after_file) = surveys();
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    let outlines = areas(
        &after,
        vec![
            rectangle("heap", (4.0, 16.0), (4.0, 11.0)),
            rectangle("<b>pit</b>", (24.0, 31.0), (19.0, 25.0)),
        ],
    );
    let mut asked = ChangeReport {
        units: None,
        band: 1,
        before: &before,
        before_band: 1,
        ignore_below: 0.01,
        outlines: Some(&outlines),
    };
    let report = after.change_report(&asked, &mut go_on).unwrap();
    assert_eq!(report.title, "Change from before.tif to after.tif");
    let tables = |report: &Report| -> Vec<ReportTable> {
        let tables = report.blocks.iter().filter_map(|block| match block {
            Block::Table(table) => Some(table.clone()),
            _ => None,
        });
        tables.collect()
    };
    let number = |cell: &str| -> f64 { cell.replace('\u{202f}', "").parse().unwrap() };
    let whole = after.cut_and_fill(1, &before, 1, 0.01, &mut go_on).unwrap();
    let within = after
        .cut_and_fill_within(1, &before, 1, 0.01, &outlines, &mut go_on)
        .unwrap();
    let [totals, each, compared] = &tables(&report)[..] else {
        panic!("{:?}", tables(&report));
    };
    for (row, volume) in totals.rows.iter().zip([whole.cut, whole.fill, whole.net()]) {
        assert!(near(number(&row[1]), volume, 0.051), "{row:?} {volume}");
    }
    assert!(totals.rows[3][0].starts_with("Ignored, less than 0.01"));
    assert_eq!(
        (&*each.rows[0][0], &*each.rows[1][0]),
        ("heap", "<b>pit</b>")
    );
    for (row, change) in each.rows.iter().zip(&within) {
        assert!(near(number(&row[1]), change.cut, 0.051), "{row:?}");
        assert!(near(number(&row[2]), change.fill, 0.051), "{row:?}");
        assert!(near(number(&row[3]), change.net(), 0.051), "{row:?}");
    }
    // The earlier one comes first.
    assert_eq!(
        (&*compared.rows[0][1], &*compared.rows[1][1]),
        ("before.tif", "after.tif")
    );

    let figure = report.blocks.iter().find_map(|block| match block {
        Block::Figure(figure) => Some(figure),
        _ => None,
    });
    let figure = figure.unwrap();
    let (width, height) = (figure.picture.width, figure.picture.height);
    assert_eq!((width, height), (640, 480));
    let colour = |x: usize, y: usize| {
        let at = ((y * 16 + 8) * width + x * 16 + 8) * 4;
        <[u8; 4]>::try_from(&figure.picture.rgba[at..at + 4]).unwrap()
    };
    let (fill, cut, none, without) = (colour(6, 6), colour(26, 21), colour(20, 15), colour(0, 0));
    assert!(fill[2] > fill[0] && cut[0] > cut[2], "{fill:?} {cut:?}");
    assert!(none[0] == none[1] && none[3] == 255, "ignored: {none:?}");
    assert_eq!(without[3], 0);
    // The heap's outline lies around it.
    let (x, y) = figure.outlines[0][0];
    assert!(near(x, 64.0, 0.5) && near(y, 64.0, 0.5), "{x} {y}");
    // Its name is in its middle.
    let (name, (x, y)) = &figure.labels[0];
    assert!(
        name == "heap" && near(*x, 160.0, 1.0) && near(*y, 120.0, 1.0),
        "{x} {y}"
    );
    let html = report.html().unwrap();
    assert!(html.contains("&lt;b&gt;pit") && !html.contains("<b>pit"));

    // Without areas and with nothing ignored.
    asked.outlines = None;
    asked.ignore_below = 0.0;
    let report = after.change_report(&asked, &mut go_on).unwrap();
    let found = tables(&report);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].rows[3][0], "Not changed");
    let error = after
        .change_report(&asked, &mut |_| ControlFlow::Break(()))
        .unwrap_err();
    assert!(error.is_cancelled());
}

#[test]
fn a_change_report_of_surveys_that_are_the_same_says_that_nothing_changed() {
    let (_folder, before, _) = surveys();
    let survey = Raster::open(before).unwrap();
    let asked = ChangeReport {
        units: None,
        band: 1,
        before: &survey,
        before_band: 1,
        ignore_below: 0.0,
        outlines: None,
    };
    let report = survey.change_report(&asked, &mut go_on).unwrap();
    let said = "Nothing changed by as much as is not ignored.";
    assert!(report.blocks.contains(&Block::Text(said.into())));
}

#[test]
fn a_change_report_in_units_of_the_united_states_has_the_same_change() {
    let (_folder, before_file, after_file) = surveys();
    let (before, after) = (
        Raster::open(&before_file).unwrap(),
        Raster::open(&after_file).unwrap(),
    );
    let heap = areas(&after, vec![rectangle("heap", (4.0, 16.0), (4.0, 11.0))]);
    let ask = |units| {
        let asked = ChangeReport {
            units,
            band: 1,
            before: &before,
            before_band: 1,
            ignore_below: 0.3048,
            outlines: Some(&heap),
        };
        after.change_report(&asked, &mut go_on).unwrap()
    };
    let (us, metric) = (ask(Some(geotiffy_core::Measures::Us)), ask(None));
    let tables = |report: &Report| -> Vec<ReportTable> {
        let tables = report.blocks.iter().filter_map(|block| match block {
            Block::Table(table) => Some(table.clone()),
            _ => None,
        });
        tables.collect()
    };
    let number = |text: &str| -> f64 { text.replace('\u{202f}', "").parse().unwrap_or(f64::NAN) };
    let (of_us, of_metric) = (tables(&us), tables(&metric));
    assert_eq!(of_us[0].titles, ["Everywhere", "Volume, yd³", "Area, ft²"]);
    assert_eq!(of_us[0].rows[3][0], "Ignored, less than 1 ft: cut");
    let totals = after
        .cut_and_fill(1, &before, 1, 0.3048, &mut go_on)
        .unwrap();
    for (row, volume, area) in [
        (0, totals.cut, totals.cut_area),
        (1, totals.fill, totals.fill_area),
    ] {
        assert!(volume > 0.0);
        assert!((number(&of_us[0].rows[row][1]) - volume / 0.9144_f64.powi(3)).abs() < 0.06);
        assert!((number(&of_us[0].rows[row][2]) - area / 0.3048_f64.powi(2)).abs() < 0.06);
    }
    assert_eq!(of_us[1].titles[1..4], ["Cut, yd³", "Fill, yd³", "Net, yd³"]);
    assert_eq!(of_us[1].titles[4], "Area of cut, ft²");
    let (one, other) = (
        number(&of_us[1].rows[0][2]),
        number(&of_metric[1].rows[0][2]),
    );
    assert!(
        (one * 0.764_555 - other).abs() < 0.1,
        "{one} yd3, {other} m3"
    );
    // The unit of each file is still told as it is.
    assert_eq!(of_us[2], of_metric[2]);
    let largest = totals.largest_fill.unwrap() / 0.3048;
    let said = format!(
        "raised by {} ft at most",
        (largest * 1000.0).round() / 1000.0
    );
    assert!(
        (us.blocks.iter()).any(|it| matches!(it, Block::Text(text) if text.contains(&said))),
        "{said}"
    );
}
