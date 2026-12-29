//! A folder of tiles that counts as one raster. What `join` writes from the same files is the reference.

use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::raster::Buffer;
use gdal::spatial_ref::SpatialRef;
use gdal::{Dataset, DriverManager, Metadata};
use geotiffy_core::{
    ConvertOptions, Joining, LayerContent, PlacedRaster, Project, ProjectLayer, Raster,
    TiledRaster, Web, Window, convert, join,
};
use tempfile::TempDir;

pub const SIDE: usize = 40;
pub const CORNER: (f64, f64) = (500_000.0, 5_200_000.0);
pub const PIXEL: f64 = 0.5;

/// How a tile hides pixels.
#[derive(Clone, Copy, PartialEq)]
pub enum Hiding {
    Nothing,
    Value(f64),
    /// By a band of its own.
    Opacity,
    /// By a file beside it.
    Mask,
}

pub struct Tile {
    /// Its first pixel.
    pub at: (usize, usize),
    pub size: (usize, usize),
    pub pixel: f64,
    pub epsg: u32,
    pub bands: usize,
    pub hiding: Hiding,
    /// Within the tile, counted from its corner.
    pub holes: fn(usize, usize) -> bool,
    /// What makes its values differ from those of the others.
    pub more: f64,
}

impl Default for Tile {
    fn default() -> Self {
        Tile {
            at: (0, 0),
            size: (SIDE, SIDE),
            pixel: PIXEL,
            epsg: 32632,
            bands: 1,
            hiding: Hiding::Nothing,
            holes: |_, _| false,
            more: 0.0,
        }
    }
}

/// The value of a band at a pixel of the whole.
pub fn value(band: usize, x: usize, y: usize) -> f64 {
    ((x * 3 + y * 7) % 90 + band * 20) as f64
}

impl Tile {
    pub fn at(column: usize, row: usize) -> Tile {
        Tile {
            at: (column * SIDE, row * SIDE),
            ..Tile::default()
        }
    }

    pub fn write<T: gdal::raster::GdalType + Copy>(&self, path: &Path, number: fn(f64) -> T) {
        let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
        let has_opacity = self.hiding == Hiding::Opacity;
        let bands = self.bands + usize::from(has_opacity);
        let mut options = gdal::raster::RasterCreationOptions::default();
        if has_opacity {
            options.set_name_value("ALPHA", "YES").unwrap();
        }
        let (width, height) = self.size;
        let mut file = (driver
            .create_with_band_type_with_options::<T, _>(path, width, height, bands, &options))
        .unwrap();
        let corner = (
            CORNER.0 + self.at.0 as f64 * PIXEL,
            CORNER.1 - self.at.1 as f64 * PIXEL,
        );
        file.set_geo_transform(&[corner.0, self.pixel, 0.0, corner.1, 0.0, -self.pixel])
            .unwrap();
        let srs = SpatialRef::from_epsg(self.epsg).unwrap();
        file.set_spatial_ref(&srs).unwrap();
        let places = || (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        for band in 1..=bands {
            let values: Vec<T> = places()
                .map(|(x, y)| {
                    let is_hole = (self.holes)(x, y);
                    number(match self.hiding {
                        _ if band > self.bands => 255.0 * f64::from(u8::from(!is_hole)),
                        Hiding::Value(value) if is_hole => value,
                        _ => value(band, self.at.0 + x, self.at.1 + y) + self.more,
                    })
                })
                .collect();
            let mut band = file.rasterband(band).unwrap();
            if let Hiding::Value(value) = self.hiding {
                band.set_no_data_value(Some(value)).unwrap();
            }
            let mut values = Buffer::new((width, height), values);
            band.write((0, 0), (width, height), &mut values).unwrap();
        }
        if self.hiding == Hiding::Mask {
            let mut first = file.rasterband(1).unwrap();
            first.create_mask_band(true).unwrap();
            let mut mask = first.open_mask_band().unwrap();
            let shown = places().map(|(x, y)| if (self.holes)(x, y) { 0 } else { 255 });
            let mut shown = Buffer::new((width, height), shown.collect::<Vec<u8>>());
            mask.write((0, 0), (width, height), &mut shown).unwrap();
        }
        file.close().unwrap();
    }
}

fn folder(tiles: &[Tile]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (index, tile) in tiles.iter().enumerate() {
        let path = folder.path().join(format!("tile-{index}.tif"));
        tile.write::<u8>(&path, |value| value as u8);
    }
    folder
}

fn folder_of_heights(tiles: &[Tile]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (index, tile) in tiles.iter().enumerate() {
        let path = folder.path().join(format!("tile-{index}.tif"));
        tile.write::<f32>(&path, |value| value as f32);
    }
    folder
}

pub fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn whole(raster: &Raster) -> Window {
    Window {
        x: 0,
        y: 0,
        width: raster.info().width,
        height: raster.info().height,
    }
}

/// Every value, with none where the raster has no data, by GDAL's own mask.
pub fn values(raster: &Raster, path: &Path) -> Vec<Option<f64>> {
    let window = whole(raster);
    let mut all = Vec::new();
    // Written anew by our own tools, so that what hides pixels is read as they read it.
    let copy = path.with_extension("copy.tif");
    convert(raster, &copy, &ConvertOptions::default(), &mut go_on).unwrap();
    let copy = Dataset::open(copy).unwrap();
    for number in 1..=raster.info().bands.len() {
        if raster.info().opacity_band == Some(number) {
            continue;
        }
        let band = copy.rasterband(number).unwrap();
        let mask = band.open_mask_band().unwrap();
        let size = (window.width, window.height);
        let own = raster
            .read(number, window, size.0, size.1)
            .unwrap()
            .into_iter();
        let shown = mask.read_as::<u8>((0, 0), size, size, None).unwrap();
        let is_nan = |value: &f64| !value.is_nan();
        all.extend(
            own.zip(shown.data())
                .map(|(value, &shown)| Some(value).filter(|value| shown > 0 && is_nan(value))),
        );
    }
    all
}

/// The files of a folder, as `join` makes one of them.
fn joined(folder: &Path) -> (TempDir, PathBuf) {
    let tiled = TiledRaster::of_folder(folder).unwrap();
    let sources: Vec<Raster> = (tiled.tiles().iter())
        .map(|tile| Raster::open(tile).unwrap())
        .collect();
    let elsewhere = tempfile::tempdir().unwrap();
    let result = elsewhere.path().join("joined.tif");
    let options = ConvertOptions::default();
    join(&sources, Joining::OnTop, &result, &options, &mut go_on).unwrap();
    (elsewhere, result)
}

fn assert_is_as_joined(tiles: &TempDir) {
    let (elsewhere, reference) = joined(tiles.path());
    let reference = Raster::open(&reference).unwrap();
    let raster = Raster::open(tiles.path()).unwrap();
    let (own, other) = (raster.info(), reference.info());
    assert_eq!((own.width, own.height), (other.width, other.height));
    // PROJ may word it in another way, but it has the same name and code.
    let named =
        |crs: &Option<geotiffy_core::Crs>| crs.as_ref().map(|crs| (crs.name.clone(), crs.epsg));
    assert_eq!(named(&own.crs), named(&other.crs));
    assert_eq!(own.placement, other.placement);
    let own = values(&raster, &elsewhere.path().join("own"));
    let other = values(&reference, &elsewhere.path().join("other"));
    assert!(own.iter().any(Option::is_some));
    assert_eq!(own.len(), other.len());
    let differs = (0..own.len()).find(|&index| own[index] != other[index]);
    assert_eq!(differs.map(|index| (index, own[index], other[index])), None);
}

#[test]
fn a_folder_of_tiles_is_one_raster_with_the_values_of_each_at_its_place() {
    let tiles = folder(&[
        Tile::at(1, 0),
        Tile::at(0, 1),
        Tile::at(1, 1),
        Tile::at(0, 0),
    ]);
    let raster = Raster::open(tiles.path()).unwrap();
    let info = raster.info();
    assert_eq!((info.width, info.height), (2 * SIDE, 2 * SIDE));
    assert_eq!(info.path, tiles.path());
    assert_eq!(info.format, "tiles");
    // Nothing is missing, so nothing says that something could be.
    assert!(!info.has_mask && info.bands[0].nodata.is_none());
    let place = info.placement.unwrap();
    assert_eq!((place.west, place.north), CORNER);
    let read = (raster.read(1, whole(&raster), 2 * SIDE, 2 * SIDE)).unwrap();
    for (index, read) in read.iter().enumerate() {
        let (x, y) = (index % (2 * SIDE), index / (2 * SIDE));
        assert_eq!(*read, value(1, x, y), "at {x}, {y}");
    }
    let tiled = raster.tiled().unwrap();
    assert_eq!((tiled.tiles().len(), tiled.left_out().len()), (4, 0));
    assert_is_as_joined(&tiles);
}

#[test]
fn a_place_without_a_tile_has_no_data() {
    let some = [Tile::at(0, 0), Tile::at(1, 1)];
    let photos = folder(&some);
    let raster = Raster::open(photos.path()).unwrap();
    assert!(raster.info().has_mask);
    assert_is_as_joined(&photos);
    let heights = folder_of_heights(&some);
    let raster = Raster::open(heights.path()).unwrap();
    assert!(raster.info().bands[0].nodata.unwrap().is_nan());
    assert_is_as_joined(&heights);
}

#[test]
fn where_tiles_overlap_the_later_one_is_seen_and_the_other_through_its_holes() {
    let pair = |hiding: Hiding| {
        [
            Tile {
                hiding,
                holes: |x, y| x < 5 && y < 5,
                ..Tile::default()
            },
            Tile {
                at: (SIDE / 2, 10),
                hiding,
                holes: |x, y| (x + y) % 7 == 0,
                more: 31.0,
                ..Tile::default()
            },
        ]
    };
    for hiding in [Hiding::Nothing, Hiding::Value(255.0), Hiding::Mask] {
        assert_is_as_joined(&folder(&pair(hiding)));
    }
    for hiding in [Hiding::Nothing, Hiding::Value(-9999.0)] {
        assert_is_as_joined(&folder_of_heights(&pair(hiding)));
    }
    let photos = pair(Hiding::Opacity).map(|tile| Tile { bands: 3, ..tile });
    let photos = folder(&photos);
    let raster = Raster::open(photos.path()).unwrap();
    assert_eq!(raster.info().opacity_band, Some(4));
    assert_is_as_joined(&photos);
}

#[test]
fn tiles_that_hide_pixels_in_different_ways_keep_what_each_hides() {
    let holes = |x: usize, y: usize| x == y;
    let tiles = folder(&[
        // The value that hides pixels in the next one is a real one here.
        Tile::at(0, 0),
        Tile {
            hiding: Hiding::Value(value(1, 3, 3)),
            holes,
            ..Tile::at(1, 0)
        },
        Tile {
            hiding: Hiding::Mask,
            holes,
            ..Tile::at(0, 1)
        },
        Tile {
            hiding: Hiding::Opacity,
            holes,
            ..Tile::at(1, 1)
        },
    ]);
    let raster = Raster::open(tiles.path()).unwrap();
    assert_eq!(raster.tiled().unwrap().left_out(), []);
    assert_eq!(
        (raster.info().bands.len(), raster.info().has_mask),
        (1, true)
    );
    let elsewhere = tempfile::tempdir().unwrap();
    let shown = values(&raster, &elsewhere.path().join("own"));
    let hidden = value(1, 3, 3);
    for (index, shown) in shown.iter().enumerate() {
        let (x, y) = (index % (2 * SIDE), index / (2 * SIDE));
        let is_hole = (x, y) != (x % SIDE, y % SIDE) && x % SIDE == y % SIDE;
        let own = value(1, x, y);
        let is_hidden = is_hole || x >= SIDE && y < SIDE && own == hidden;
        assert_eq!(*shown, (!is_hidden).then_some(own), "at {x}, {y}");
    }
}

#[test]
fn what_does_not_fit_the_largest_number_is_left_out_with_the_reason() {
    let tiles = folder(&[
        // First by name, and still not what the others are measured by.
        Tile {
            epsg: 32633,
            ..Tile::at(0, 0)
        },
        Tile::at(0, 0),
        Tile::at(1, 0),
        Tile {
            pixel: 0.25,
            ..Tile::at(2, 0)
        },
        Tile {
            bands: 3,
            ..Tile::at(3, 0)
        },
    ]);
    let between = tiles.path().join("tile-5.tif");
    Tile::at(1, 1).write::<u8>(&between, |value| value as u8);
    let mut file = gdal::Dataset::open_ex(
        &between,
        gdal::DatasetOptions {
            open_flags: gdal::GdalOpenFlags::GDAL_OF_UPDATE,
            ..Default::default()
        },
    )
    .unwrap();
    let mut transform = file.geo_transform().unwrap();
    transform[0] += PIXEL / 2.0;
    file.set_geo_transform(&transform).unwrap();
    file.close().unwrap();
    Tile::at(2, 1).write::<f32>(&tiles.path().join("tile-6.tif"), |value| value as f32);
    fs::write(tiles.path().join("tile-7.tif"), "no raster").unwrap();
    // Not a raster by its name, and one in a folder inside: neither is looked at.
    fs::write(tiles.path().join("about.txt"), "text").unwrap();
    fs::create_dir(tiles.path().join("more")).unwrap();
    Tile::at(5, 5).write::<u8>(&tiles.path().join("more/tile.tif"), |value| value as u8);

    let tiled = TiledRaster::of_folder(tiles.path()).unwrap();
    let names = |paths: &mut dyn Iterator<Item = &PathBuf>| -> Vec<String> {
        paths
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            .collect()
    };
    let used = names(&mut tiled.tiles().iter());
    assert_eq!(used, ["tile-1.tif", "tile-2.tif"]);
    let reasons = [
        (
            "tile-0.tif",
            "its coordinate system is WGS 84 / UTM zone 33N",
        ),
        (
            "tile-3.tif",
            "its pixels are 0.25 x 0.25, and those of the others 0.5 x 0.5",
        ),
        ("tile-4.tif", "it has 3 bands, and the others 1"),
        (
            "tile-5.tif",
            "its pixels do not lie on those of the others, but between them",
        ),
        (
            "tile-6.tif",
            "its numbers are Float32, and those of the others Byte",
        ),
        ("tile-7.tif", "not one of the kinds that can be opened"),
    ];
    assert_eq!(tiled.left_out().len(), reasons.len());
    for (left_out, (name, reason)) in tiled.left_out().iter().zip(reasons) {
        assert_eq!(left_out.path, tiles.path().join(name));
        assert!(left_out.reason.contains(reason), "{}", left_out.reason);
    }
    assert_eq!(tiled.open().unwrap().info().width, 2 * SIDE);
}

#[test]
fn a_folder_without_rasters_or_with_only_broken_ones_says_so() {
    let empty = tempfile::tempdir().unwrap();
    let error = Raster::open(empty.path()).err().unwrap().to_string();
    assert!(error.contains("there is no raster in it"), "{error}");
    fs::write(empty.path().join("a.tif"), "no raster").unwrap();
    let error = Raster::open(empty.path()).err().unwrap().to_string();
    assert!(
        error.contains("none of its 1 rasters can be opened: a.tif: "),
        "{error}"
    );
}

#[test]
fn a_tile_that_changed_or_was_added_is_seen_when_the_folder_is_opened_again() {
    let tiles = folder(&[Tile::at(0, 0), Tile::at(1, 0)]);
    let first = Raster::open(tiles.path()).unwrap();
    assert_eq!(first.info().width, 2 * SIDE);
    Tile::at(2, 0).write::<u8>(&tiles.path().join("tile-2.tif"), |value| value as u8);
    let second = Raster::open(tiles.path()).unwrap();
    assert_eq!(second.info().width, 3 * SIDE);
    // One that is open stays as it was.
    let window = whole(&first);
    assert!(first.read(1, window, window.width, window.height).is_ok());
}

#[test]
fn named_files_are_one_raster_without_the_others_of_their_folder() {
    let tiles = folder(&[Tile::at(0, 0), Tile::at(1, 0), Tile::at(2, 0)]);
    let named = [2, 1].map(|index| tiles.path().join(format!("tile-{index}.tif")));
    let tiled = TiledRaster::of_files(&named).unwrap();
    assert!(!tiled.is_whole_folder());
    assert_eq!(tiled.folder(), tiles.path());
    let raster = tiled.open().unwrap();
    assert_eq!(raster.info().width, 2 * SIDE);
    let west = raster.info().placement.unwrap().west;
    assert_eq!(west, CORNER.0 + SIDE as f64 * PIXEL);
}

#[test]
fn overviews_of_all_tiles_are_one_file_that_only_serves_the_tiles_it_was_made_of() {
    let tiles = folder(&[
        Tile {
            size: (600, 600),
            hiding: Hiding::Mask,
            holes: |x, _| x < 300,
            ..Tile::default()
        },
        Tile {
            at: (600, 0),
            size: (600, 600),
            ..Tile::default()
        },
    ]);
    let raster = Raster::open(tiles.path()).unwrap();
    let has_some = |raster: &Raster| raster.info().bands[0].overviews > 0;
    assert!(!has_some(&raster));
    let (small, window) = ((150, 75), whole(&raster));
    let new = raster.build_overviews(false, &mut go_on).unwrap();
    assert!(new.install().unwrap().is_none());
    let overviews = tiles.path().join("geotiffy-tiles.ovr");
    assert!(overviews.is_file());
    let with = Raster::open(tiles.path()).unwrap();
    let made = Dataset::open(&overviews).unwrap();
    assert!(made.metadata_item("GEOTIFFY_TILES", "").is_some());
    drop(made);
    assert!(has_some(&with));
    assert!(!with.has_old_overviews());
    // Averages now, and the hidden half is still hidden.
    let read = with.read(1, window, small.0, small.1).unwrap();
    let before = raster.read(1, window, small.0, small.1).unwrap();
    assert_ne!(read, before);
    let placed = PlacedRaster::new(Raster::open(tiles.path()).unwrap(), None).unwrap();
    let style = placed.raster().first_style().unwrap();
    let drawn = placed.draw_whole(&style, 150).unwrap();
    assert!(!drawn.is_rough);
    let opacity = |column: usize| drawn.picture.rgba[(40 * 150 + column) * 4 + 3];
    assert_eq!([0, 36, 38, 149].map(opacity), [0, 0, 255, 255]);
    drop(placed);
    assert!(overviews.with_extension("ovr.msk").is_file());
    let elsewhere = tempfile::tempdir().unwrap();
    let shown = values(&with, &elsewhere.path().join("own"));
    assert_eq!(shown[0], None);
    assert_eq!(shown[299], None);
    assert_eq!(shown[300], Some(value(1, 300, 0)));

    // Another tile: they are not those of this folder any more, and are replaced without asking.
    drop((raster, with));
    Tile {
        at: (0, 600),
        size: (600, 600),
        ..Tile::default()
    }
    .write::<u8>(&tiles.path().join("tile-2.tif"), |value| value as u8);
    let more = Raster::open(tiles.path()).unwrap();
    assert!(!has_some(&more));
    let new = more.build_overviews(false, &mut go_on).unwrap();
    assert!(new.install().unwrap().is_none());
    let more = Raster::open(tiles.path()).unwrap();
    assert!(has_some(&more));
    assert_eq!(more.info().height, 1200);
}

#[test]
fn a_result_never_replaces_a_tile_that_is_being_read() {
    let tiles = folder(&[Tile::at(0, 0), Tile::at(1, 0)]);
    let raster = Raster::open(tiles.path()).unwrap();
    let options = ConvertOptions {
        overwrite: true,
        ..ConvertOptions::default()
    };
    let tile = tiles.path().join("tile-1.tif");
    let before = fs::read(&tile).unwrap();
    let error = convert(&raster, &tile, &options, &mut go_on).unwrap_err();
    let error = error.to_string();
    assert!(error.contains("may be one of them"), "{error}");
    assert_eq!(fs::read(&tile).unwrap(), before);
}

#[test]
fn more_tiles_than_gdal_keeps_open_are_read_by_several_threads() {
    const COLUMNS: usize = 20;
    let tiles: Vec<Tile> = (0..COLUMNS * 15)
        .map(|index| Tile::at(index % COLUMNS, index / COLUMNS))
        .collect();
    let tiles = folder(&tiles);
    let tiled = TiledRaster::of_folder(tiles.path()).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let raster = tiled.open().unwrap();
                let window = whole(&raster);
                let read = raster.read(1, window, window.width, window.height).unwrap();
                let differs = (0..read.len()).find(|&index| {
                    read[index] != value(1, index % window.width, index / window.width)
                });
                assert_eq!(differs, None);
            });
        }
    });
}

#[test]
fn what_the_tiles_say_about_their_bands_is_kept() {
    let tiles = folder_of_heights(&[Tile::at(0, 0), Tile::at(1, 0)]);
    for index in 0..2 {
        let path = tiles.path().join(format!("tile-{index}.tif"));
        test_files::measure_in(&path, "ft");
        let mut file = Dataset::open_ex(
            &path,
            gdal::DatasetOptions {
                open_flags: gdal::GdalOpenFlags::GDAL_OF_UPDATE,
                ..Default::default()
            },
        )
        .unwrap();
        file.rasterband(1)
            .unwrap()
            .set_description("ground <1>")
            .unwrap();
        file.set_metadata_item("ANYTHING", "else", "").unwrap();
        file.close().unwrap();
    }
    let raster = Raster::open(tiles.path()).unwrap();
    let band = &raster.info().bands[0];
    assert_eq!(band.unit.as_deref(), Some("ft"));
    assert_eq!(band.name.as_deref(), Some("ground <1>"));
    assert_eq!(band.data_type, "Float32");
}

#[test]
fn the_system_of_a_folder_equals_that_of_a_file_opened_on_the_same_thread() {
    let folder = tempfile::tempdir().unwrap();
    for column in 0..2 {
        let path = folder.path().join(format!("{column}.tif"));
        Tile::at(column, 0).write(&path, |value| value as f32);
    }
    // Known here before any file is read, which the threads that read the tiles do not.
    let known = geotiffy_core::Crs::from_epsg(32632).unwrap();
    let raster = Raster::open(folder.path()).unwrap();
    assert_eq!(raster.info().crs.as_ref(), Some(&known));
}

fn files_of(folder: &TempDir, count: usize) -> Vec<PathBuf> {
    let name = |index| folder.path().join(format!("tile-{index}.tif"));
    (0..count).map(name).collect()
}

#[test]
fn parts_of_one_map_lie_side_by_side_and_maps_of_one_place_do_not() {
    let shifted = |x, y| Tile {
        at: (x, y),
        ..Tile::default()
    };
    let is_one_map = |tiles: &[Tile]| {
        let folder = folder(tiles);
        let tiled = TiledRaster::of_files(&files_of(&folder, tiles.len())).unwrap();
        assert_eq!(tiled.tiles().len(), tiles.len());
        tiled.lie_side_by_side()
    };
    assert!(is_one_map(&[
        Tile::at(0, 0),
        Tile::at(1, 0),
        Tile::at(1, 1)
    ]));
    // They overlap at their edges, and one between two is missing.
    assert!(is_one_map(&[shifted(0, 0), shifted(SIDE - 8, 0)]));
    assert!(is_one_map(&[Tile::at(0, 0), Tile::at(2, 0)]));
    // Two surveys of one place, also when one reaches farther.
    assert!(!is_one_map(&[Tile::at(0, 0), Tile::at(0, 0)]));
    assert!(!is_one_map(&[shifted(0, 0), shifted(SIDE / 4, 0)]));
    // Another place.
    assert!(!is_one_map(&[
        Tile::at(0, 0),
        Tile::at(1, 0),
        Tile::at(9, 0)
    ]));
    assert!(!is_one_map(&[Tile::at(0, 0)]));
}

#[test]
fn named_tiles_have_overviews_of_their_own_unless_they_are_those_of_the_folder() {
    let large = |column: usize| Tile {
        at: (column * 600, 0),
        size: (600, 600),
        ..Tile::default()
    };
    let folder = folder(&[large(0), large(1), large(2)]);
    let files = files_of(&folder, 3);
    let made = |raster: &Raster| {
        raster
            .build_overviews(false, &mut |_| ControlFlow::Continue(()))
            .unwrap()
            .install()
            .unwrap();
    };
    let overviews = |raster: Raster| raster.info().bands[0].overviews;
    made(&Raster::open(folder.path()).unwrap());
    let whole = fs::read(folder.path().join("geotiffy-tiles.ovr")).unwrap();

    // A project names all of them: the same tiles, and the same overviews.
    assert!(overviews(TiledRaster::of_files(&files).unwrap().open().unwrap()) > 0);
    let some = || TiledRaster::of_files(&files[1..]).unwrap().open().unwrap();
    assert_eq!(overviews(some()), 0);
    made(&some());
    assert!(overviews(some()) > 0);
    assert!(fs::read(folder.path().join("geotiffy-tiles.ovr")).unwrap() == whole);
    assert!(overviews(Raster::open(folder.path()).unwrap()) > 0);
    // A style beside the folder is that of all.
    assert!(
        some().style_file().is_err() && Raster::open(folder.path()).unwrap().style_file().is_ok()
    );
}

fn project_of(folder: &Path, tiles: Option<Vec<PathBuf>>) -> Project {
    let layer = ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        content: LayerContent::File {
            style: Raster::open(folder).unwrap().first_style().unwrap(),
            file: folder.to_owned(),
            layer: None,
            tiles,
        },
        name: "Tiles".into(),
        is_visible: true,
        opacity: 1.0,
    };
    Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: None,
        view: None,
        layers: vec![layer],
    }
}

#[test]
fn a_project_keeps_the_tiles_of_a_layer_by_their_names_in_the_folder() {
    let folder = tempfile::tempdir().unwrap();
    let tiles = folder.path().join("tiles");
    fs::create_dir(&tiles).unwrap();
    for column in 0..3 {
        let path = tiles.join(format!("{column}.tif"));
        Tile::at(column, 0).write(&path, |value| value as u8);
    }
    let file = folder.path().join("site.geotiffy");
    let named: Vec<PathBuf> = [0, 1]
        .map(|column| tiles.join(format!("{column}.tif")))
        .into();
    let project = project_of(&tiles, Some(named));
    project.save(&file, false).unwrap();
    let document: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(document["geotiffy_project"], 11);
    assert_eq!(document["layers"][0]["file"], "tiles");
    assert_eq!(
        document["layers"][0]["tiles"],
        serde_json::json!(["0.tif", "1.tif"])
    );
    let opened = Project::load(&file).unwrap();
    assert_eq!(opened.layers, project.layers);

    let drawn = |project: &Project| {
        let mut go_on = |_| ControlFlow::Continue(());
        let picture = project.draw(600, &Web::new(None), &[], &mut go_on).unwrap();
        (
            picture.drawing.picture.width,
            picture.drawing.picture.height,
        )
    };
    assert_eq!(drawn(&opened), (2 * SIDE, SIDE));
    // Without names, all that fit, also those that came later. Earlier versions of the program cannot open that either.
    let all = project_of(&tiles, None);
    all.save(&file, true).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""geotiffy_project": 11"#) && !text.contains("\"tiles\":"));
    assert_eq!(drawn(&Project::load(&file).unwrap()), (3 * SIDE, SIDE));
    // The others stay when one is gone.
    fs::remove_file(tiles.join("1.tif")).unwrap();
    assert_eq!(drawn(&opened), (SIDE, SIDE));
    // And the picture says that it is not whole.
    let mut go_on = |_| ControlFlow::Continue(());
    let picture = (opened.draw(600, &Web::new(None), &[], &mut go_on)).unwrap();
    let [note] = &picture.notes[..] else {
        panic!("{:?}", picture.notes)
    };
    assert!(note.contains("1.tif is left out: "), "{note}");
}

#[test]
fn a_project_cannot_name_tiles_outside_of_their_folder() {
    let folder = folder(&[Tile::at(0, 0)]);
    let file = folder.path().join("site.geotiffy");
    let project = project_of(folder.path(), Some(files_of(&folder, 1)));
    project.save(&file, false).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    // Backslashes and drives are ordinary letters of a name on other systems, and a first slash is nothing on Windows.
    let of_system: &[&str] = match cfg!(windows) {
        true => &[
            "C:/other.tif",
            r"..\other.tif",
            r"a\..\..\other.tif",
            r"a/\\server\share\other.tif",
        ],
        false => &["/other.tif"],
    };
    let everywhere = ["../other.tif", "a/../../other.tif", "", "."];
    for name in everywhere.iter().chain(of_system) {
        let mut document = saved.clone();
        document["layers"][0]["tiles"] = serde_json::json!([name]);
        fs::write(&file, document.to_string()).unwrap();
        let error = Project::load(&file).unwrap_err().to_string();
        assert!(
            error.contains("names a tile that does not lie in its folder"),
            "{name}: {error}"
        );
    }
    let mut document = saved.clone();
    document["layers"][0]["layer"] = "photo".into();
    fs::write(&file, document.to_string()).unwrap();
    let error = Project::load(&file).unwrap_err().to_string();
    assert!(
        error.contains("names tiles, but is no raster made of them"),
        "{error}"
    );
    // Nor can one be written.
    let outside = project_of(
        folder.path(),
        Some(vec![std::env::temp_dir().join("other.tif")]),
    );
    let error = outside.save(&file, true).unwrap_err().to_string();
    assert!(error.contains("does not lie in the folder"), "{error}");
}
