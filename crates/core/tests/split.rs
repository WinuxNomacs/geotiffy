//! A raster written as a folder of tiles. The reference is the one file that `convert` or `join` makes with the same options.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use gdal::Dataset;
use geotiffy_core::{
    Area, Compression, ConvertOptions, Crs, Cut, Fit, Joining, MadeBy, Numbers, Raster, Shape,
    TilesMade, Tiling, convert, convert_split, join, join_split,
};
use tempfile::TempDir;

use crate::tiled::{CORNER, Hiding, PIXEL, Tile, go_on, value, values};

const WIDTH: usize = 100;
const HEIGHT: usize = 70;

fn source(folder: &TempDir, tile: Tile) -> Raster {
    let path = folder.path().join("site.tif");
    let size = (WIDTH, HEIGHT);
    Tile { size, ..tile }.write::<u8>(&path, |value| value as u8);
    Raster::open(path).unwrap()
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Fails unless the folder opens as one raster like this file, with nothing left out.
fn assert_is_as(folder: &Path, reference: &Path) {
    let (own, other) = (
        Raster::open(folder).unwrap(),
        Raster::open(reference).unwrap(),
    );
    assert_eq!(own.tiled().unwrap().left_out(), []);
    let (about, wanted) = (own.info(), other.info());
    assert_eq!((about.width, about.height), (wanted.width, wanted.height));
    assert_eq!(about.placement, wanted.placement);
    assert_eq!(
        about.crs.as_ref().and_then(|crs| crs.epsg),
        wanted.crs.as_ref().and_then(|crs| crs.epsg)
    );
    for (own, wanted) in about.bands.iter().zip(&wanted.bands) {
        assert_eq!(own.data_type, wanted.data_type);
        assert_eq!(own.conversion, wanted.conversion);
    }
    let elsewhere = tempfile::tempdir().unwrap();
    let own = values(&own, &elsewhere.path().join("own"));
    let wanted = values(&other, &elsewhere.path().join("wanted"));
    assert!(wanted.iter().any(Option::is_some));
    assert!(own == wanted, "the values differ");
}

/// The problem that splitting this raster has.
fn problem(raster: &Raster, folder: &Path, tiling: &Tiling) -> String {
    let options = ConvertOptions::default();
    let made = convert_split(raster, folder, tiling, &options, &mut go_on);
    made.unwrap_err().to_string()
}

#[test]
fn tiles_have_the_pixels_of_their_place_and_are_named_by_column_and_row() {
    let folder = tempfile::tempdir().unwrap();
    let raster = source(&folder, Tile::default());
    let tiles = folder.path().join("tiles");
    let options = ConvertOptions::default();
    let made = convert_split(&raster, &tiles, &Tiling::of(40), &options, &mut go_on).unwrap();
    assert_eq!(made, TilesMade { tiles: 6, empty: 0 });
    let wanted = ["c1_r1", "c1_r2", "c2_r1", "c2_r2", "c3_r1", "c3_r2"];
    assert_eq!(
        names(&tiles),
        wanted.map(|place| format!("site_{place}.tif"))
    );
    // As GDAL reads the smallest one, in the corner.
    let last = Dataset::open(tiles.join("site_c3_r2.tif")).unwrap();
    assert_eq!(last.raster_size(), (20, 30));
    let place = last.geo_transform().unwrap();
    let corner = (CORNER.0 + 80.0 * PIXEL, CORNER.1 - 40.0 * PIXEL);
    assert_eq!((place[0], place[3]), corner);
    let band = last.rasterband(1).unwrap();
    let read = band.read_as::<f64>((0, 0), (20, 30), (20, 30), None);
    for (index, read) in read.unwrap().data().iter().enumerate() {
        assert_eq!(*read, value(1, 80 + index % 20, 40 + index / 20));
    }
    assert_is_as(&tiles, &raster.info().path);
}

#[test]
fn numbers_in_names_have_as_many_digits_as_the_last_so_that_files_sort_by_place() {
    let folder = tempfile::tempdir().unwrap();
    let tile = Tile {
        size: (16 * 11, 16 * 2),
        ..Tile::default()
    };
    let path = folder.path().join("long.tif");
    tile.write::<u8>(&path, |value| value as u8);
    let raster = Raster::open(path).unwrap();
    let tiles = folder.path().join("tiles");
    let tiling = Tiling {
        side: 16,
        name: Some("north field".into()),
    };
    let options = ConvertOptions::default();
    convert_split(&raster, &tiles, &tiling, &options, &mut go_on).unwrap();
    let names = names(&tiles);
    assert_eq!(names[0], "north field_c01_r1.tif");
    assert_eq!(names.last().unwrap(), "north field_c11_r2.tif");
}

#[test]
fn tiles_without_data_are_left_out_and_counted_whatever_says_so() {
    for hiding in [Hiding::Value(255.0), Hiding::Opacity, Hiding::Mask] {
        let folder = tempfile::tempdir().unwrap();
        // The second tile of the first row, but for one pixel of its neighbour.
        let tile = Tile {
            hiding,
            holes: |x, y| (40..80).contains(&x) && y < 40 || (x, y) == (3, 3),
            ..Tile::default()
        };
        let raster = source(&folder, tile);
        let tiles = folder.path().join("tiles");
        let options = ConvertOptions::default();
        let made = convert_split(&raster, &tiles, &Tiling::of(40), &options, &mut go_on).unwrap();
        assert_eq!(made, TilesMade { tiles: 5, empty: 1 });
        assert!(!tiles.join("site_c2_r1.tif").exists());
        assert_is_as(&tiles, &raster.info().path);
    }
}

#[test]
fn a_raster_without_any_data_makes_no_folder() {
    let folder = tempfile::tempdir().unwrap();
    let tile = Tile {
        hiding: Hiding::Value(255.0),
        holes: |_, _| true,
        ..Tile::default()
    };
    let raster = source(&folder, tile);
    let problem = problem(&raster, &folder.path().join("tiles"), &Tiling::of(40));
    assert!(problem.contains("no pixel of it holds data"), "{problem}");
    assert_eq!(names(folder.path()), ["site.tif"]);
}

#[test]
fn tiles_of_a_changed_raster_are_those_of_the_one_file_that_the_changes_make() {
    let folder = tempfile::tempdir().unwrap();
    let raster = source(&folder, Tile::default());
    let cut = Cut {
        shape: Shape::Area(Area {
            west: CORNER.0 + 7.0,
            south: CORNER.1 - 30.0,
            east: CORNER.0 + 45.0,
            north: CORNER.1 - 3.0,
        }),
        crs: None,
    };
    let changes = [
        // Only stored in another way, from a corner that is not that of the file.
        ConvertOptions {
            cut: Some(cut.clone()),
            ..ConvertOptions::default()
        },
        ConvertOptions {
            crs: Some(Crs::from_epsg(4326).unwrap()),
            ..ConvertOptions::default()
        },
        // The lowest and the highest are those of all pixels, and not of each tile.
        ConvertOptions {
            numbers: Some(Numbers::UInt16),
            fit: Fit::Stretch(None),
            cut: Some(cut),
            ..ConvertOptions::default()
        },
    ];
    for (index, options) in changes.iter().enumerate() {
        let one = folder.path().join(format!("one-{index}.tif"));
        convert(&raster, &one, options, &mut go_on).unwrap();
        let tiles = folder.path().join(format!("tiles-{index}"));
        convert_split(&raster, &tiles, &Tiling::of(32), options, &mut go_on).unwrap();
        assert!(names(&tiles).len() > 1);
        assert_is_as(&tiles, &one);
    }
}

#[test]
fn merged_files_become_the_tiles_of_the_one_file_that_they_would() {
    let folder = tempfile::tempdir().unwrap();
    let sources: Vec<Raster> = [Tile::at(0, 0), Tile::at(1, 1)]
        .iter()
        .enumerate()
        .map(|(index, tile)| {
            let path = folder.path().join(format!("part-{index}.tif"));
            tile.write::<f32>(&path, |value| value as f32);
            Raster::open(path).unwrap()
        })
        .collect();
    let options = ConvertOptions::default();
    let one = folder.path().join("one.tif");
    join(&sources, Joining::OnTop, &one, &options, &mut go_on).unwrap();
    let tiles = folder.path().join("tiles");
    let tiling = Tiling::of(20);
    let made = join_split(
        &sources,
        Joining::OnTop,
        &tiles,
        &tiling,
        &options,
        &mut go_on,
    );
    // Two of the four quarters have no file.
    assert_eq!(made.unwrap(), TilesMade { tiles: 8, empty: 8 });
    assert_is_as(&tiles, &one);
}

#[test]
fn jpeg_tiles_of_a_photograph_keep_which_pixels_hold_no_data() {
    let folder = tempfile::tempdir().unwrap();
    let tile = Tile {
        bands: 3,
        hiding: Hiding::Value(255.0),
        holes: |x, y| x + y < 30,
        ..Tile::default()
    };
    let raster = source(&folder, tile);
    let options = ConvertOptions {
        compression: Compression::Jpeg { quality: 90 },
        ..ConvertOptions::default()
    };
    let tiles = folder.path().join("tiles");
    convert_split(&raster, &tiles, &Tiling::of(40), &options, &mut go_on).unwrap();
    let whole = Raster::open(&tiles).unwrap();
    assert_eq!(whole.tiled().unwrap().left_out(), []);
    let shown = values(&whole, &folder.path().join("own"));
    for (index, shown) in shown.iter().take(WIDTH * HEIGHT).enumerate() {
        let (x, y) = (index % WIDTH, index / WIDTH);
        assert_eq!(shown.is_none(), x + y < 30, "at {x}, {y}");
    }
}

#[test]
fn a_folder_that_holds_something_is_never_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let raster = source(&folder, Tile::default());
    let tiles = folder.path().join("tiles");
    fs::create_dir(&tiles).unwrap();
    fs::write(tiles.join("notes.txt"), "mine").unwrap();
    let options = ConvertOptions {
        overwrite: true,
        ..ConvertOptions::default()
    };
    let made = convert_split(&raster, &tiles, &Tiling::of(40), &options, &mut go_on);
    let problem = made.unwrap_err().to_string();
    assert!(problem.contains("holds files already"), "{problem}");
    assert_eq!(names(&tiles), ["notes.txt"]);
    assert_eq!(names(folder.path()), ["site.tif", "tiles"]);
}

#[test]
fn tiles_that_are_stopped_leave_nothing_behind() {
    let folder = tempfile::tempdir().unwrap();
    let raster = source(&folder, Tile::default());
    let options = ConvertOptions::default();
    let mut last = 0.0;
    let mut stop_late = |done: f64| {
        assert!(done >= last, "{done} after {last}");
        last = done;
        match done > 0.6 {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        }
    };
    let tiles = folder.path().join("tiles");
    let made = convert_split(&raster, &tiles, &Tiling::of(40), &options, &mut stop_late);
    assert!(made.unwrap_err().is_cancelled());
    assert_eq!(names(folder.path()), ["site.tif"]);
}

#[test]
fn tiles_that_could_not_be_opened_as_one_are_refused() {
    let folder = tempfile::tempdir().unwrap();
    let raster = source(&folder, Tile::default());
    let tiles = folder.path().join("tiles");
    let too_small = problem(&raster, &tiles, &Tiling::of(15));
    assert!(too_small.contains("16 pixels or more"), "{too_small}");
    let named = |name: &str| Tiling {
        side: 40,
        name: Some(name.into()),
    };
    for name in ["../site", "a\\b", "", "C:site"] {
        let refused = problem(&raster, &tiles, &named(name));
        assert!(refused.contains("cannot begin with"), "{refused}");
    }
    let file = problem(&raster, &folder.path().join("a.tif"), &Tiling::of(40));
    assert!(file.contains("the name of a file"), "{file}");
    let outlook = geotiffy_core::Outlook {
        width: 16 * 200,
        height: 16 * 101,
        ..geotiffy_core::preview(&raster, &ConvertOptions::default()).unwrap()
    };
    let too_many = Tiling::of(16).count(&outlook).unwrap_err().to_string();
    assert!(too_many.contains("20200 tiles"), "{too_many}");
    assert_eq!(Tiling::of(32).count(&outlook).unwrap(), (100, 51));

    let path = folder.path().join("nowhere.tif");
    let driver = gdal::DriverManager::get_driver_by_name("GTiff").unwrap();
    driver.create(&path, 50, 50, 1).unwrap().close().unwrap();
    let nowhere = problem(&Raster::open(path).unwrap(), &tiles, &Tiling::of(40));
    assert!(nowhere.contains("does not say where it lies"), "{nowhere}");
    assert_eq!(names(folder.path()), ["nowhere.tif", "site.tif"]);
}

#[test]
fn each_tile_says_how_it_was_made_when_asked_to() {
    let folder = tempfile::tempdir().unwrap();
    let raster = source(&folder, Tile::default());
    let options = ConvertOptions {
        record: true,
        ..ConvertOptions::default()
    };
    let tiles = folder.path().join("tiles");
    convert_split(&raster, &tiles, &Tiling::of(40), &options, &mut go_on).unwrap();
    for name in names(&tiles) {
        let tile = Raster::open(tiles.join(name)).unwrap();
        let made: MadeBy = tile.made_by().unwrap();
        assert_eq!(made.tool, "convert");
        assert_eq!(made.read[0].name, "site.tif");
        let mut said = made.settings.iter();
        let split = said.find(|said| said.name == "Split into tiles of");
        assert_eq!(split.unwrap().value, "40 x 40 pixels");
    }
}
