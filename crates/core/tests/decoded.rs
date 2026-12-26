//! JPEG 2000 and JPEG XL, which are decoded without GDAL: every pixel, where they lie, their smaller versions, and what happens
//! when they are damaged or made to do harm. The files come from `data/decoded/make.py`.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::thread;

use geotiffy_core::{ConvertOptions, Formula, Live, Named, Raster, Recipe, Window, convert};

const WIDTH: usize = 300;
const HEIGHT: usize = 200;
const ALL: [&str; 10] = [
    "colours.jp2",
    "opacity.jp2",
    "heights.jp2",
    "bare.j2k",
    "untiled.jp2",
    "opacity.jxl",
    "heights.jxl",
    "inside.tif",
    "strips.tif",
    "apart.tif",
];

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/decoded")
        .join(name)
}

/// The same formula as in the script.
fn level(x: usize, y: usize, band: usize) -> f64 {
    (x / 2 + y / 3 + (band - 1) * 10) as f64
}

/// The value of a pixel as each file stores it.
fn stored(name: &str, x: usize, y: usize, band: usize) -> f64 {
    let level = level(x, y, band);
    match name {
        "heights.jp2" => level * 7.0 - 900.0,
        "untiled.jp2" | "inside.tif" => level * 11.0,
        "heights.jxl" => level * 0.25,
        _ => level,
    }
}

const EVERYTHING: Window = Window {
    x: 0,
    y: 0,
    width: WIDTH,
    height: HEIGHT,
};

fn read(raster: &Raster, band: usize) -> Vec<f64> {
    raster.read(band, EVERYTHING, WIDTH, HEIGHT).unwrap()
}

fn assert_pixels(name: &str, raster: &Raster) {
    for band in 1..=raster.info().bands.len() {
        for (index, value) in read(raster, band).into_iter().enumerate() {
            let (x, y) = (index % WIDTH, index / WIDTH);
            assert_eq!(
                value,
                stored(name, x, y, band),
                "{name}, band {band}: {x}, {y}"
            );
        }
    }
}

fn failure(path: &Path) -> String {
    match Raster::open(path) {
        Ok(_) => panic!("it was opened"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn every_pixel_is_what_was_stored_and_stays_so_in_a_geotiff() {
    let folder = tempfile::tempdir().unwrap();
    for name in ALL {
        let raster = Raster::open(sample(name)).unwrap();
        let info = raster.info();
        assert_eq!((info.width, info.height), (WIDTH, HEIGHT), "{name}");
        let (format, compression) = match name.rsplit_once('.').unwrap().1 {
            "tif" => ("GeoTIFF with JPEG XL", "JXL"),
            "jxl" => ("JPEG XL", "JXL"),
            _ => ("JPEG 2000", "JPEG2000"),
        };
        assert_eq!(
            (info.format, info.compression.as_deref()),
            (format, Some(compression))
        );
        let (bands, numbers) = match name {
            "colours.jp2" | "strips.tif" | "apart.tif" => (3, "Byte"),
            "opacity.jp2" | "opacity.jxl" => (4, "Byte"),
            "heights.jp2" => (1, "Int16"),
            "heights.jxl" => (1, "Float32"),
            "bare.j2k" => (1, "Byte"),
            _ => (1, "UInt16"),
        };
        assert_eq!(
            (info.bands.len(), info.bands[0].data_type.as_str()),
            (bands, numbers),
            "{name}"
        );
        assert_eq!(info.opacity_band, (bands == 4).then_some(4), "{name}");
        let first = if bands > 1 { "Red" } else { "Gray" };
        assert_eq!(info.bands[0].role.as_deref(), Some(first), "{name}");
        assert_pixels(name, &raster);

        let copy = folder.path().join(format!("{name}.tif"));
        convert(&raster, &copy, &ConvertOptions::default(), &mut go_on).unwrap();
        assert_pixels(name, &Raster::open(&copy).unwrap());
    }
}

#[test]
fn where_a_picture_lies_comes_from_inside_it_or_from_a_file_beside_it() {
    for (name, epsg) in [
        ("colours.jp2", 32631),
        ("inside.tif", 32631),
        ("heights.jp2", 31467),
    ] {
        let raster = Raster::open(sample(name)).unwrap();
        let place = raster.info().placement.unwrap();
        assert_eq!(
            (place.west, place.north),
            (500_000.0, 4_983_000.0),
            "{name}"
        );
        assert_eq!(
            (place.pixel_width, place.pixel_height),
            (10.0, 10.0),
            "{name}"
        );
        assert_eq!(
            raster.info().crs.as_ref().unwrap().epsg,
            Some(epsg),
            "{name}"
        );
    }
    let folder = tempfile::tempdir().unwrap();
    for (name, beside) in [("bare.j2k", "bare.wld"), ("opacity.jxl", "opacity.wld")] {
        let path = folder.path().join(name);
        fs::copy(sample(name), &path).unwrap();
        assert_eq!(
            Raster::open(&path).unwrap().info().placement,
            None,
            "{name}"
        );
        // The middle of the first pixel.
        fs::write(folder.path().join(beside), "2\n0\n0\n-2\n101\n199\n").unwrap();
        let place = Raster::open(&path).unwrap().info().placement.unwrap();
        assert_eq!(
            (place.west, place.north, place.pixel_width),
            (100.0, 200.0, 2.0),
            "{name}"
        );
    }
}

/// The sums are those of OpenJPEG 2.5.4 in rasterio 1.5.2, printed by the script.
#[test]
fn a_smaller_version_is_the_one_the_file_holds() {
    let sums: [(&str, &[f64]); 5] = [
        ("colours.jp2", &[1_607_550.0, 1_757_550.0, 1_907_550.0]),
        (
            "opacity.jp2",
            &[1_607_550.0, 1_757_550.0, 1_907_550.0, 2_057_550.0],
        ),
        ("heights.jp2", &[-2_261_550.0]),
        ("bare.j2k", &[1_607_550.0]),
        ("untiled.jp2", &[17_658_102.0]),
    ];
    for (name, sums) in sums {
        let raster = Raster::open(sample(name)).unwrap();
        assert!(raster.info().bands[0].overviews >= 1, "{name}");
        for (index, &expected) in sums.iter().enumerate() {
            let half = raster
                .read(index + 1, EVERYTHING, WIDTH / 2, HEIGHT / 2)
                .unwrap();
            assert_eq!(
                half.iter().sum::<f64>(),
                expected,
                "{name}, band {}",
                index + 1
            );
        }
    }
    // Its second image, which holds every other pixel.
    let raster = Raster::open(sample("inside.tif")).unwrap();
    assert_eq!(raster.info().bands[0].overviews, 1);
    let half = raster.read(1, EVERYTHING, WIDTH / 2, HEIGHT / 2).unwrap();
    for (index, value) in half.into_iter().enumerate() {
        let (x, y) = (index % 150, index / 150);
        assert_eq!(value, stored("inside.tif", 2 * x, 2 * y, 1), "{x}, {y}");
    }
}

#[test]
fn what_a_tiff_file_stores_in_another_way_is_read_beside_the_jpeg_xl() {
    let raster = Raster::open(sample("inside.tif")).unwrap();
    assert!(raster.info().has_mask);
    let data = raster.read_data(&[1], EVERYTHING, WIDTH, HEIGHT).unwrap();
    for (index, value) in data.into_iter().enumerate() {
        let (x, y) = (index % WIDTH, index / WIDTH);
        assert_eq!(value.is_nan(), x < 60 && y < 50, "{x}, {y}");
    }
}

#[test]
fn threads_that_read_the_same_picture_get_the_same_pixels() {
    thread::scope(|scope| {
        for start in 0..8 {
            scope.spawn(move || {
                for name in ALL.iter().cycle().skip(start).take(ALL.len()) {
                    assert_pixels(name, &Raster::open(sample(name)).unwrap());
                }
            });
        }
    });
}

#[test]
fn a_formula_and_overviews_take_such_a_picture_as_any_other() {
    let folder = tempfile::tempdir().unwrap();
    let heights = Raster::open(sample("untiled.jp2")).unwrap();
    let named = [Named {
        name: "heights",
        raster: &heights,
    }];
    let formula = Recipe::Formula(Formula::parse("heights / 11").unwrap());
    let live = Live::new(&formula, &named).unwrap();
    let worked_out = read(&live.open().unwrap(), 1);
    assert!(
        (worked_out.iter().enumerate()).all(|(index, &value)| {
            (value - level(index % WIDTH, index / WIDTH, 1)).abs() < 1e-3
        })
    );

    let path = folder.path().join("picture.jxl");
    fs::copy(sample("opacity.jxl"), &path).unwrap();
    let raster = Raster::open(&path).unwrap();
    assert_eq!(raster.info().bands[0].overviews, 0);
    let overviews = raster.build_overviews(false, &mut go_on).unwrap();
    drop(raster);
    assert!(overviews.install().unwrap().is_none());
    let raster = Raster::open(&path).unwrap();
    assert!(raster.info().bands[0].overviews > 0);
    assert_pixels("opacity.jxl", &raster);
}

/// A JPEG 2000 file of these boxes around the pixels of `bare.j2k`.
fn boxed(inside: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let part = |kind: &[u8; 4], contents: &[u8]| {
        let mut part = (contents.len() as u32 + 8).to_be_bytes().to_vec();
        part.extend_from_slice(kind);
        part.extend_from_slice(contents);
        part
    };
    let header: Vec<u8> = (inside.iter())
        .flat_map(|(kind, contents)| part(kind, contents))
        .collect();
    [
        part(b"jP  ", b"\r\n\x87\n"),
        part(b"ftyp", b"jp2 \0\0\0\0jp2 "),
        part(b"jp2h", &header),
        part(b"jp2c", &fs::read(sample("bare.j2k")).unwrap()),
    ]
    .concat()
}

#[test]
fn a_palette_gives_each_value_its_colour() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("palette.jp2");
    // 256 colours in three columns of 8 bits.
    let mut palette = vec![1, 0, 3, 7, 7, 7];
    palette.extend((0..=255_u8).flat_map(|value| [value, 255 - value, 7]));
    let map = vec![0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 1, 2];
    fs::write(&path, boxed(&[(b"pclr", palette), (b"cmap", map)])).unwrap();
    let raster = Raster::open(&path).unwrap();
    let colours = raster.info().bands[0].palette.as_ref().unwrap();
    assert_eq!(colours.len(), 256);
    assert_eq!(
        (colours[0], colours[200]),
        ([0, 255, 7, 255], [200, 55, 7, 255])
    );
    assert_pixels("bare.j2k", &raster);
}

/// Brightness and differences of colour, by the numbers of the standard.
#[test]
fn colours_kept_as_brightness_and_differences_become_red_green_and_blue() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("brightness.jp2");
    let mut file = fs::read(sample("colours.jp2")).unwrap();
    let colours = (file.windows(4).position(|part| part == b"colr")).unwrap();
    assert_eq!(file[colours + 4..colours + 11], [1, 0, 0, 0, 0, 0, 17]);
    file[colours + 10] = 18;
    fs::write(&path, &file).unwrap();
    let raster = Raster::open(&path).unwrap();
    let bands: Vec<Vec<f64>> = (1..=3).map(|band| read(&raster, band)).collect();
    for index in 0..WIDTH * HEIGHT {
        let [bright, blue, red] = [1, 2, 3].map(|band| level(index % WIDTH, index / WIDTH, band));
        let (blue, red) = (blue - 128.0, red - 128.0);
        let expected = [
            bright + 1.402 * red,
            bright - 0.344136 * blue - 0.714136 * red,
            bright + 1.772 * blue,
        ];
        for (band, expected) in bands.iter().zip(expected) {
            assert!(
                (band[index] - expected.clamp(0.0, 255.0)).abs() <= 0.51,
                "{index}"
            );
        }
    }
}

/// Reads all of a file as `validate` does.
fn read_all(path: &Path) -> Result<(), String> {
    let raster = Raster::open(path).map_err(|error| error.to_string())?;
    let check = (raster.check(&mut go_on)).map_err(|error| error.to_string())?;
    match check.damage.first() {
        Some(damage) => Err(damage.message.clone()),
        None => Ok(()),
    }
}

#[test]
fn a_picture_cut_short_is_an_error_that_says_so() {
    let folder = tempfile::tempdir().unwrap();
    for name in ALL {
        assert_eq!(read_all(&sample(name)), Ok(()), "{name}");
        let whole = fs::read(sample(name)).unwrap();
        for part in 0..20 {
            let path = folder.path().join(format!("{part}-{name}"));
            fs::write(&path, &whole[..whole.len() * part / 21]).unwrap();
            assert!(read_all(&path).is_err(), "{name}, part {part}");
        }
    }
    let path = folder.path().join("tiles.jp2");
    let whole = fs::read(sample("colours.jp2")).unwrap();
    fs::write(&path, &whole[..whole.len() * 3 / 4]).unwrap();
    assert_eq!(
        read_all(&path).unwrap_err(),
        "a tile of the file is missing"
    );
    let raster = Raster::open(&path).unwrap();
    let result = folder.path().join("result.tif");
    let error = convert(&raster, &result, &ConvertOptions::default(), &mut go_on);
    let error = error.unwrap_err().to_string();
    assert!(error.contains("a tile of the file is missing"), "{error}");
    assert!(!result.exists());
}

/// Damage can make any size or place in a file wrong. The test is that this ends, and without a crash.
#[test]
fn damaged_pictures_do_not_crash() {
    let rounds: u32 = std::env::var("DAMAGE_ROUNDS").map_or(60, |rounds| rounds.parse().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let mut state = 7_u32;
    let mut random = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize % below
    };
    let mut cases = Vec::new();
    for name in ALL {
        let whole = fs::read(sample(name)).unwrap();
        for _ in 0..rounds {
            let mut bytes = whole.clone();
            for _ in 0..1 + random(4) {
                let reach = if random(2) == 0 { 300 } else { bytes.len() };
                let place = random(reach.min(bytes.len()));
                bytes[place] = match random(3) {
                    0 => 0,
                    1 => 255,
                    _ => bytes[place] ^ (1 << random(8)),
                };
            }
            cases.push((name, bytes));
        }
    }
    let noticed = std::sync::atomic::AtomicUsize::new(0);
    test_files::in_parallel(&cases, |thread, (name, bytes)| {
        let path = folder.path().join(format!("{thread}-{name}"));
        fs::write(&path, bytes).unwrap();
        if let Err(damage) = read_all(&path) {
            assert!(!damage.contains("unexpectedly"), "{name}: {damage}");
            noticed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    });
    assert!(noticed.into_inner() > cases.len() / 4);
}

/// Each number is changed where the file says it, after the marker or box with that name.
#[test]
fn a_small_file_that_claims_to_be_huge_is_refused_before_it_is_decoded() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("huge.jp2");
    let whole = fs::read(sample("untiled.jp2")).unwrap();
    let after = |marker: [u8; 2]| whole.windows(2).position(|pair| pair == marker).unwrap() + 2;
    let (sizes, coding) = (after([0xFF, 0x51]) + 4, after([0xFF, 0x52]) + 2);
    let with = |changes: &[(usize, u32)]| {
        let mut file = whole.clone();
        for &(place, number) in changes {
            file[sizes + 4 * place..][..4].copy_from_slice(&number.to_be_bytes());
        }
        fs::write(&path, file).unwrap();
        failure(&path)
    };
    // The width and height, and those of a tile.
    let error = with(&[(0, 40_000), (1, 40_000), (4, 40_000), (5, 40_000)]);
    let expected = "blocks of 40000 x 40000, which is too large";
    assert!(error.contains(expected), "{error}");
    let expected = "the header of the JPEG 2000 data is damaged";
    let error = with(&[(0, u32::MAX), (1, u32::MAX)]);
    assert!(error.contains(expected), "{error}");
    // More tiles than there can be.
    let error = with(&[(0, 1000), (1, 1000), (4, 1), (5, 1)]);
    assert!(error.contains(expected), "{error}");

    // The most layers there can be, each with areas of one pixel, whose sizes come after the numbers of all tiles.
    let mut file = whole.clone();
    file[coding] |= 1;
    file[coding + 2..coding + 4].fill(255);
    let levels = usize::from(file[coding + 5]);
    let length = file[coding - 1];
    file[coding - 1] = length + levels as u8 + 1;
    file.splice(coding + 10..coding + 10, vec![0; levels + 1]);
    let pixels = file.windows(4).position(|part| part == b"jp2c").unwrap() - 4;
    // To the end of the file.
    file[pixels..pixels + 4].fill(0);
    fs::write(&path, &file).unwrap();
    let error = failure(&path);
    assert!(error.contains("cut into too many pieces"), "{error}");
}
