//! Rasters written as other kinds of file than GeoTIFF.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use geotiffy_core::{
    BandDescription, Blank, Compression, ConvertOptions, Crs, Cut, Description, Fit, Formula,
    Joining, Layout, Named, NewRaster, Numbers, Patches, PlacedRaster, Raster, Result, Separator,
    Shape, Task, Window, XyzText, compute, convert, join, preview,
};
use test_files::{HEIGHT, Hiding, NODATA, WIDTH};

const HALF: usize = WIDTH / 2;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn write(source: &Path, result: &Path, options: &ConvertOptions) -> Result<Raster> {
    convert(&Raster::open(source)?, result, options, &mut go_on)?;
    Raster::open(result)
}

/// What the pixels of a band stand for, and not a number where there is no data.
fn values(raster: &Raster, band: usize) -> Vec<f64> {
    let info = raster.info();
    let everything = Window {
        x: 0,
        y: 0,
        width: info.width,
        height: info.height,
    };
    let mut values = (raster.read(band, everything, info.width, info.height)).unwrap();
    let nodata = info.bands[band - 1].nodata;
    for value in &mut values {
        if Some(*value) == nodata {
            *value = f64::NAN;
        }
    }
    values
}

fn is_hidden(file: &Path, column: usize, row: usize) -> bool {
    let placed = PlacedRaster::new(Raster::open(file).unwrap(), None).unwrap();
    let [west, across, _, north, _, down] = placed.raster().position().unwrap();
    let place = (
        west + across * (column as f64 + 0.5),
        north + down * (row as f64 + 0.5),
    );
    let pixel = placed.identify(place).unwrap().unwrap();
    pixel.is_hidden || pixel.bands[0].is_missing
}

/// Why a file of this name cannot be made.
fn refusal(source: &Path, result: &Path, options: &ConvertOptions) -> String {
    let source = Raster::open(source).unwrap();
    let error = convert(&source, result, options, &mut go_on).unwrap_err();
    error.to_string()
}

fn text(values: &[f64]) -> Vec<String> {
    values.iter().map(f64::to_string).collect()
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Whether the raster lies as the one of the test files does.
fn check_place(raster: &Raster) {
    let info = raster.info();
    let position = raster.position().unwrap();
    for (is, should) in (position.iter()).zip([500_000.0, 10.0, 0.0, 4_983_000.0, 0.0, -10.0]) {
        assert!((is - should).abs() < 1e-6, "{}: {position:?}", info.format);
    }
    let crs = info.crs.as_ref().unwrap();
    assert!(crs.name.contains("31N"), "{}: {}", info.format, crs.name);
}

#[test]
fn heights_keep_their_values_and_their_place_in_every_format_for_them() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let source = at("source.tif");
    test_files::write(&source, "ZSTD");
    test_files::make_holes(&source, &[(0, 0), (17, 40)]);
    let wanted = text(&values(&Raster::open(&source).unwrap(), 1));
    assert_eq!(wanted.iter().filter(|value| *value == "NaN").count(), 2);
    for (name, kind) in [
        ("a.img", "Float32"),
        ("a.gpkg", "Float32"),
        ("a.asc", "Float32"),
        ("b.xyz", "Float32"),
    ] {
        let copy = write(&source, &at(name), &ConvertOptions::default()).unwrap();
        assert_eq!(text(&values(&copy, 1)), wanted, "{name}");
        assert_eq!(copy.info().bands[0].data_type, kind, "{name}");
        check_place(&copy);
    }
}

#[test]
fn a_picture_keeps_its_colours_its_place_and_what_is_hidden() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    for is_hidden in [false, true] {
        let source = at("source.tif");
        test_files::write_photograph(&source, is_hidden);
        for name in ["a.png", "a.webp", "a.gpkg", "a.img", "a.jpg"] {
            let options = ConvertOptions {
                overwrite: true,
                ..Default::default()
            };
            let copy = write(&source, &at(name), &options).unwrap();
            check_place(&copy);
            // JPEG loses detail.
            let most = if name == "a.jpg" { 12.0 } else { 0.0 };
            for band in 1..=3 {
                let values = values(&copy, band);
                for (x, y) in [(HALF + 3, 20), (WIDTH - 1, HEIGHT - 1), (HALF, 0)] {
                    let should = f64::from(test_files::colour(band, x, y));
                    let is = values[y * WIDTH + x];
                    assert!((is - should).abs() <= most, "{name}, band {band}: {is}");
                }
            }
            assert_eq!(self::is_hidden(&at(name), 3, 3), is_hidden, "{name}");
            assert!(!self::is_hidden(&at(name), HALF + 3, 3), "{name}");
        }
    }
    let found = names(folder.path());
    for name in ["a.pgw", "a.wpw", "a.jgw", "a.png.aux.xml"] {
        assert!(found.iter().any(|it| it == name), "{name}: {found:?}");
    }
}

#[test]
fn sixteen_bits_and_how_opaque_they_are_stay_in_a_png() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    for (hiding, edge) in [(Hiding::Opacity, 32_768.0), (Hiding::Mask, 65_535.0)] {
        let source = at("source.tif");
        test_files::write_half_hidden(&source, hiding);
        let options = ConvertOptions {
            overwrite: true,
            ..Default::default()
        };
        let copy = write(&source, &at("a.png"), &options).unwrap();
        assert_eq!(copy.info().bands.len(), 2);
        assert_eq!(copy.info().bands[0].data_type, "UInt16");
        let (grey, opacity) = (values(&copy, 1), values(&copy, 2));
        assert_eq!(&grey[HALF..HALF + 2], [100.0, 200.0]);
        assert_eq!((opacity[0], opacity[HALF]), (0.0, 65_535.0));
        assert_eq!(opacity[WIDTH - 1], edge);
        assert!(copy.info().crs.is_none());
    }
}

#[test]
fn classes_keep_their_colours() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("source.tif");
    test_files::write_classes(&source);
    let old = Raster::open(&source).unwrap();
    for name in ["a.png", "a.img"] {
        let result = folder.path().join(name);
        let copy = write(&source, &result, &ConvertOptions::default()).unwrap();
        assert_eq!(values(&copy, 1), values(&old, 1), "{name}");
        let palettes = [&old, &copy].map(|it| it.info().bands[0].palette.clone().unwrap());
        for class in [10, 90] {
            assert_eq!(palettes[0][class], palettes[1][class], "{name}");
        }
    }
    let result = folder.path().join("a.gpkg");
    let error = refusal(&source, &result, &ConvertOptions::default());
    assert!(error.contains("holds no palette"), "{error}");
}

/// Numbers that had no value for no data, in a file that has nothing else to say it.
#[test]
fn whole_numbers_in_a_geopackage_get_a_free_value_for_no_data() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("source.tif");
    test_files::write_half_hidden(&source, Hiding::Mask);
    test_files::place_in_utm(&source);
    let result = folder.path().join("a.gpkg");
    let copy = write(&source, &result, &ConvertOptions::default()).unwrap();
    let values = values(&copy, 1);
    assert!(values[0].is_nan() && values[HALF - 1].is_nan());
    assert_eq!(&values[HALF..HALF + 2], [100.0, 200.0]);
    check_place(&copy);
}

#[test]
fn a_part_converted_on_the_way_is_written_as_asked() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write(&at("source.tif"), "ZSTD");
    let options = ConvertOptions {
        crs: Some(Crs::from_epsg(3857).unwrap()),
        numbers: Some(Numbers::UInt8),
        fit: Fit::CutOff,
        ..Default::default()
    };
    let tiff = write(&at("source.tif"), &at("a.tif"), &options).unwrap();
    for name in ["a.png", "a.gpkg", "a.asc"] {
        let copy = write(&at("source.tif"), &at(name), &options).unwrap();
        assert_eq!(copy.info().width, tiff.info().width, "{name}");
        let (x, y) = (tiff.info().width / 2, tiff.info().height / 2);
        let middle = y * tiff.info().width + x;
        assert_eq!(values(&copy, 1)[middle], values(&tiff, 1)[middle], "{name}");
        let (right, bottom) = (tiff.info().width - 1, tiff.info().height - 1);
        let corners = |name: &str| {
            [(0, 0), (right, 0), (0, bottom), (right, bottom)]
                .map(|(column, row)| is_hidden(&at(name), column, row))
        };
        assert_eq!(corners(name), corners("a.tif"), "{name}");
        assert!(corners(name).contains(&true));
    }
}

#[test]
fn xyz_text_is_written_as_asked() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write(&at("source.tif"), "ZSTD");
    test_files::make_holes(&at("source.tif"), &[(1, 0)]);
    let read = |name: &str, xyz: XyzText| {
        let options = ConvertOptions {
            xyz,
            ..Default::default()
        };
        write(&at("source.tif"), &at(name), &options).unwrap();
        let text = fs::read_to_string(at(name)).unwrap();
        let lines: Vec<String> = text.lines().map(String::from).collect();
        lines
    };
    let plain = read("plain.xyz", XyzText::default());
    assert_eq!(plain.len(), WIDTH * HEIGHT - 1);
    assert_eq!(plain[..2], ["500005 4982995 0", "500025 4982995 1.5"]);
    let named = read(
        "named.xyz",
        XyzText {
            separator: Separator::Semicolon,
            has_header: true,
            missing: Some(-1.0),
        },
    );
    assert_eq!(named.len(), WIDTH * HEIGHT + 1);
    assert_eq!(
        named[..3],
        ["X;Y;Z", "500005;4982995;0", "500015;4982995;-1"]
    );
}

/// Text says what the numbers in the file stand for, from the north on.
#[test]
fn text_holds_what_is_seen_and_what_the_numbers_stand_for() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let lines = |name: &str| -> Vec<String> {
        let text = fs::read_to_string(at(name)).unwrap();
        text.lines().map(String::from).collect()
    };
    let plain = ConvertOptions::default();

    test_files::write_half_hidden(&at("hidden.tif"), Hiding::Mask);
    write(&at("hidden.tif"), &at("a.asc"), &plain).unwrap();
    let row: Vec<String> = lines("a.asc")[6].split(' ').map(String::from).collect();
    assert_eq!(row[HALF - 1..HALF + 2], ["-9999", "100", "200"]);
    write(&at("hidden.tif"), &at("b.xyz"), &plain).unwrap();
    assert_eq!(lines("b.xyz").len(), HALF * HEIGHT);
    assert_eq!(lines("b.xyz")[0], "150.5 199.5 100");

    // Bytes that stand for a half more than ten times themselves, in a file that begins in the south.
    let blank = Blank {
        width: 2,
        height: 2,
        numbers: Numbers::UInt8,
        position: Some([100.0, 1.0, 0.0, 50.0, 0.0, 1.0]),
        about: Description {
            crs: None,
            nodata: Some(9.0),
            bands: vec![BandDescription {
                scale: 10.0,
                offset: 0.5,
                ..Default::default()
            }],
            metadata: Vec::new(),
        },
        has_opacity: false,
        compression: Compression::Deflate,
        layout: Layout::Tiles,
        xyz: XyzText::default(),
        overwrite: false,
    };
    let mut new = NewRaster::create(&at("south.tif"), blank, &[]).unwrap();
    let all = Window {
        x: 0,
        y: 0,
        width: 2,
        height: 2,
    };
    new.write(1, all, &[1, 2, 3, 9]).unwrap();
    new.finish(&mut go_on).unwrap();
    write(&at("south.tif"), &at("c.xyz"), &plain).unwrap();
    assert_eq!(
        lines("c.xyz"),
        ["100.5 51.5 30.5", "100.5 50.5 10.5", "101.5 50.5 20.5"]
    );
    write(&at("south.tif"), &at("d.asc"), &plain).unwrap();
    assert_eq!(lines("d.asc")[3], "yllcorner    50");
    assert_eq!(lines("d.asc")[6..], ["30.5 -9999", "10.5 20.5"]);
}

#[test]
fn an_ascii_grid_has_a_free_value_for_no_data() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write(&at("source.tif"), "ZSTD");
    write(&at("source.tif"), &at("a.asc"), &ConvertOptions::default()).unwrap();
    let text = fs::read_to_string(at("a.asc")).unwrap();
    let head: Vec<&str> = text.lines().take(6).collect();
    assert_eq!(
        head,
        [
            "ncols        300",
            "nrows        200",
            "xllcorner    500000",
            "yllcorner    4981000",
            "cellsize     10",
            &format!("NODATA_value  {NODATA}"),
        ]
    );
    assert_eq!(text.lines().nth(6).unwrap().split(' ').count(), WIDTH);
    assert!(
        fs::read_to_string(at("a.prj"))
            .unwrap()
            .starts_with("PROJCS")
    );

    // A value of its own that others are below.
    test_files::write_pixel(&at("low.tif"), 1, -20_000_i16);
    write(&at("low.tif"), &at("low.asc"), &ConvertOptions::default()).unwrap();
    let text = fs::read_to_string(at("low.asc")).unwrap();
    assert!(text.contains("NODATA_value  -99999\n-20000\n"), "{text}");
}

#[test]
fn what_a_format_cannot_hold_is_refused_before_the_work() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write(&at("heights.tif"), "ZSTD");
    test_files::write_multispectral(&at("multi.tif"));
    test_files::write(&at("turned.tif"), "ZSTD");
    test_files::turn(&at("turned.tif"));
    test_files::write_pixel(&at("long.tif"), 1, 1_i64);
    test_files::write_photograph(&at("photo.tif"), false);
    let plain = ConvertOptions::default;
    let with = |compression| ConvertOptions {
        compression,
        ..Default::default()
    };
    for (source, name, options, reason) in [
        ("heights.tif", "a.png", plain(), "8 or 16 bits"),
        ("heights.tif", "a.jpg", plain(), "8 bits"),
        ("multi.tif", "a.png", plain(), "one or three bands"),
        ("multi.tif", "a.gpkg", plain(), "one or three bands"),
        ("photo.tif", "a.asc", plain(), "holds one band"),
        ("photo.tif", "a.xyz", plain(), "holds one band"),
        ("long.tif", "a.img", plain(), "this kind of number"),
        ("turned.tif", "a.asc", plain(), "are turned"),
        ("turned.tif", "a.gpkg", plain(), "are turned"),
        ("multi.tif", "a.tga", plain(), ".png, .jpg"),
        (
            "photo.tif",
            "a.png",
            with(Compression::Lzw),
            "LZW is not one of PNG",
        ),
        (
            "heights.tif",
            "a.asc",
            ConvertOptions {
                record: true,
                ..plain()
            },
            "cannot say how it was made",
        ),
    ] {
        let error = refusal(&at(source), &at(name), &options);
        assert!(error.contains(reason), "{name}: {error}");
        assert!(!at(name).exists());
    }

    // The coordinate system of a Shapefile of the same name.
    fs::write(at("same.shp"), "").unwrap();
    fs::write(at("same.prj"), "its own").unwrap();
    let options = ConvertOptions {
        overwrite: true,
        ..plain()
    };
    let error = refusal(&at("heights.tif"), &at("same.asc"), &options);
    assert!(error.contains("Shapefile"), "{error}");
    assert_eq!(fs::read_to_string(at("same.prj")).unwrap(), "its own");
}

/// The window asks before the file is written.
#[test]
fn a_preview_knows_what_the_format_holds() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("source.tif");
    test_files::write(&source, "ZSTD");
    let source = Raster::open(&source).unwrap();
    let ask = |name: &str| -> Result<()> {
        let options = ConvertOptions::default().for_file(Path::new(name))?;
        preview(&source, &options).map(|_| ())
    };
    ask("a.asc").unwrap();
    assert!(ask("a.png").unwrap_err().to_string().contains("16 bits"));
}

#[test]
fn a_file_says_how_it_was_made() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write_photograph(&at("source.tif"), false);
    let options = ConvertOptions {
        record: true,
        ..Default::default()
    };
    for name in ["a.png", "a.gpkg", "a.img", "a.webp", "a.jpg"] {
        let copy = write(&at("source.tif"), &at(name), &options).unwrap();
        let made = copy.made_by().unwrap_or_else(|| panic!("{name}"));
        assert_eq!(made.tool, "convert", "{name}");
    }
}

/// More than a whole tile of a GeoPackage has no data.
#[test]
fn wide_gaps_stay_gaps() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    test_files::write(&at("whole.tif"), "ZSTD");
    // The half in the north and west of its diagonal, with pixels of 3 m.
    let (west, east, south, north) = (500_000.0, 503_000.0, 4_981_000.0, 4_983_000.0);
    let half = vec![vec![(west, south), (west, north), (east, north)]];
    let options = ConvertOptions {
        cut: Some(Cut {
            shape: Shape::Polygons(vec![half]),
            crs: None,
        }),
        pixel_size: Some(3.0),
        ..Default::default()
    };
    let wanted = write(&at("whole.tif"), &at("a.tif"), &options).unwrap();
    let info = wanted.info();
    assert!(info.width > 600 && info.height > 600);
    let wanted = text(&values(&wanted, 1));
    // XYZ text only says where the points with data are, so there the file ends with them.
    for name in ["a.gpkg", "a.img", "a.asc"] {
        let copy = write(&at("whole.tif"), &at(name), &options).unwrap();
        assert!(text(&values(&copy, 1)) == wanted, "{name}");
    }
}

#[test]
fn every_tool_writes_the_format_that_the_name_says() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    let source = at("source.tif");
    test_files::write(&source, "ZSTD");
    let raster = Raster::open(&source).unwrap();
    let named = [Named {
        name: "A",
        raster: &raster,
    }];
    let patches = Patches {
        smallest: 5,
        with_corners: false,
    };
    let steps = ConvertOptions {
        numbers: Some(Numbers::Int16),
        fit: Fit::CutOff,
        ..Default::default()
    };
    let plain = ConvertOptions::default();
    let calculate = Task::Calculate(Formula::parse("A + 1").unwrap());
    let remove = Task::RemovePatches { band: 1, patches };
    for ending in ["tif", "gpkg", "asc"] {
        let at = |tool: &str| at(&format!("{tool} {ending}.{ending}"));
        let sources = [(); 2].map(|()| Raster::open(&source).unwrap());
        join(&sources, Joining::OnTop, &at("join"), &plain, &mut go_on).unwrap();
        compute(&calculate, &named, &at("calculate"), &plain, &mut go_on).unwrap();
        compute(&remove, &named, &at("patches"), &steps, &mut go_on).unwrap();
        let blank = Blank {
            width: 2,
            height: 2,
            numbers: Numbers::Float32,
            position: raster.position(),
            about: Description {
                crs: raster.info().crs.clone(),
                nodata: None,
                bands: vec![BandDescription::default()],
                metadata: Vec::new(),
            },
            has_opacity: false,
            compression: Compression::Deflate,
            layout: Layout::Tiles,
            xyz: XyzText::default(),
            overwrite: false,
        };
        let mut new = NewRaster::create(&at("new"), blank, &[]).unwrap();
        let all = Window {
            x: 0,
            y: 0,
            width: 2,
            height: 2,
        };
        let pixels: Vec<u8> = [0.5_f32, 0.1, -3.0, 4.0]
            .into_iter()
            .flat_map(f32::to_ne_bytes)
            .collect();
        new.write(1, all, &pixels).unwrap();
        new.finish(&mut go_on).unwrap();
    }
    for tool in ["join", "calculate", "patches", "new"] {
        let read = |ending: &str| Raster::open(at(&format!("{tool} {ending}.{ending}"))).unwrap();
        let wanted = values(&read("tif"), 1);
        for (ending, format) in [("gpkg", "GeoPackage"), ("asc", "ASCII grid")] {
            let copy = read(ending);
            assert_eq!(text(&values(&copy, 1)), text(&wanted), "{tool} {format}");
            assert!(
                copy.info().format.contains(format),
                "{}",
                copy.info().format
            );
            check_place(&copy);
        }
    }
}
