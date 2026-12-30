//! Maps made into tiles, and tiles in one file opened as a raster.

use std::collections::BTreeMap;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Area, Colours, Crs, Decorations, Label, LayerContent, NorthArrow, PictureSize, PlacedRaster,
    Project, ProjectLayer, Quantity, Range, Raster, Rule, Scales, Service, TileFormat, TileLevel,
    TileOptions, VectorStyle, Web, Window, Within,
};
use tempfile::TempDir;
use test_files::tile_server::{Reply, TileServer};

const UTM: u32 = 32617;

/// Half the side of the world in Web Mercator.
const HALF: f64 = std::f64::consts::PI * 6_378_137.0;

type Tile = (u8, u32, u32);

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn layer(content: LayerContent) -> ProjectLayer {
    ProjectLayer {
        heights_from: None,
        scales: Default::default(),
        shade: None,
        content,
        name: "Layer".into(),
        is_visible: true,
        opacity: 1.0,
    }
}

fn raster_layer(file: &Path) -> ProjectLayer {
    layer(LayerContent::File {
        tiles: None,
        style: Raster::open(file).unwrap().first_style().unwrap(),
        file: file.to_owned(),
        layer: None,
    })
}

fn wells_layer(file: &Path, size: f32) -> ProjectLayer {
    layer(LayerContent::Vector {
        file: file.to_owned(),
        assumed: None,
        style: VectorStyle {
            label: Some(Label {
                size,
                ..Label::new(Quantity::Column("name".into()))
            }),
            ..VectorStyle::nth(0)
        },
        layer: None,
        table: None,
    })
}

/// Named points at places in degrees.
fn write_wells(file: &Path, places: &[(f64, f64)]) {
    let feature = |(index, (x, y)): (usize, &(f64, f64))| {
        format!(
            r#"{{"type": "Feature", "properties": {{"name": "Well number {index}"}},
            "geometry": {{"type": "Point", "coordinates": [{x}, {y}]}}}}"#
        )
    };
    let features: Vec<String> = places.iter().enumerate().map(feature).collect();
    let text = features.join(",");
    let text = format!(r#"{{"type": "FeatureCollection", "features": [{text}]}}"#);
    fs::write(file, text).unwrap();
}

fn project(layers: Vec<ProjectLayer>) -> Project {
    Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs: Some(Crs::from_epsg(UTM).unwrap()),
        view: None,
        layers,
    }
}

/// A map of hills of 2 m pixels, a part of which has no data, and of wells of which some lie outside them.
fn survey() -> (TempDir, Project) {
    let folder = tempfile::tempdir().unwrap();
    let hills = folder.path().join("hills.tif");
    test_files::write_hills(&hills, UTM, (500_000.0, 4_500_000.0), (2.0, -2.0));
    test_files::make_holes(&hills, &[(0, 0), (1, 0), (0, 1), (1, 1)]);
    let wells = folder.path().join("wells.geojson");
    let places: Vec<_> = (0..12)
        .map(|index| {
            (
                -80.9995 + 0.0006 * f64::from(index),
                40.6485 - 0.0001 * f64::from(index),
            )
        })
        .collect();
    write_wells(&wells, &places);
    let project = project(vec![wells_layer(&wells, 14.0), raster_layer(&hills)]);
    (folder, project)
}

/// The colours of a picture file.
fn pixels(file: &Path) -> (usize, Vec<u8>) {
    let raster = Raster::open(file).unwrap();
    let info = raster.info();
    let everything = Window {
        x: 0,
        y: 0,
        width: info.width,
        height: info.height,
    };
    let bands: Vec<Vec<f64>> = (1..=info.bands.len())
        .map(|band| {
            raster
                .read(band, everything, info.width, info.height)
                .unwrap()
        })
        .collect();
    let rgba = (0..info.width * info.height).flat_map(|at| {
        [0, 1, 2, 3].map(|band| {
            bands
                .get(band)
                .map_or(255, |band: &Vec<f64>| band[at] as u8)
        })
    });
    (info.width, rgba.collect())
}

/// The files of tiles in a folder.
fn tiles(folder: &Path) -> BTreeMap<Tile, PathBuf> {
    let inside = |folder: &Path| -> Vec<PathBuf> {
        let entries = fs::read_dir(folder).unwrap();
        entries.map(|entry| entry.unwrap().path()).collect()
    };
    let number = |path: &Path| path.file_stem().unwrap().to_str().unwrap().parse().unwrap();
    let mut tiles = BTreeMap::new();
    for level in inside(folder).into_iter().filter(|path| path.is_dir()) {
        for column in inside(&level) {
            for row in inside(&column) {
                tiles.insert((number(&level) as u8, number(&column), number(&row)), row);
            }
        }
    }
    tiles
}

/// The tiles of a level put together, with the first column and row and how many there are of each.
fn together(folder: &Path, level: u8) -> (Vec<u8>, usize, usize, Area) {
    let tiles = tiles(folder);
    let of_level = || tiles.iter().filter(|((of, ..), _)| *of == level);
    let left = of_level().map(|((_, x, _), _)| *x).min().unwrap();
    let right = of_level().map(|((_, x, _), _)| *x).max().unwrap() + 1;
    let top = of_level().map(|((_, _, y), _)| *y).min().unwrap();
    let bottom = of_level().map(|((_, _, y), _)| *y).max().unwrap() + 1;
    let side = pixels(of_level().next().unwrap().1).0;
    let (across, down) = (
        (right - left) as usize * side,
        (bottom - top) as usize * side,
    );
    let mut all = vec![0; across * down * 4];
    for ((_, x, y), file) in of_level() {
        let (is, rgba) = pixels(file);
        assert_eq!(is, side);
        for (row, colours) in rgba.chunks_exact(side * 4).enumerate() {
            let at = ((*y - top) as usize * side + row) * across + (*x - left) as usize * side;
            all[at * 4..(at + side) * 4].copy_from_slice(colours);
        }
    }
    let ground = 2.0 * HALF / f64::from(1_u32 << level);
    let area = Area {
        west: f64::from(left) * ground - HALF,
        east: f64::from(right) * ground - HALF,
        north: HALF - f64::from(top) * ground,
        south: HALF - f64::from(bottom) * ground,
    };
    (all, across, down, area)
}

/// The same place drawn as one picture.
fn picture(project: &Project, area: Area, width: usize, height: usize) -> Vec<u8> {
    let project = Project {
        crs: Some(Crs::from_epsg(3857).unwrap()),
        view: Some(area),
        ..project.clone()
    };
    let size = PictureSize::Exactly(width, height);
    let map = project
        .draw(size, &Web::new(None), &[], &mut go_on)
        .unwrap();
    map.drawing.picture.rgba
}

/// How many pixels differ by more than this in a colour or in how much is seen of it.
fn differing(one: &[u8], other: &[u8], by: u8) -> usize {
    assert_eq!(one.len(), other.len());
    let pairs = one.as_chunks::<4>().0.iter().zip(other.as_chunks::<4>().0);
    let differs = |(one, other): &(&[u8; 4], &[u8; 4])| {
        // What cannot be seen has no colour.
        (one[3] > 0 || other[3] > 0) && one.iter().zip(*other).any(|(a, b)| a.abs_diff(*b) > by)
    };
    pairs.filter(differs).count()
}

fn levels(range: std::ops::RangeInclusive<u8>) -> TileOptions {
    TileOptions {
        levels: Some(range),
        ..Default::default()
    }
}

#[test]
fn the_tiles_of_a_level_put_together_are_the_map_as_one_picture() {
    let (folder, project) = survey();
    for (name, is_double, range) in [("single", false, 14..=17), ("double", true, 15..=16)] {
        let result = folder.path().join(name);
        let options = TileOptions {
            is_double,
            ..levels(range.clone())
        };
        let saved = project
            .save_tiles(&options, &result, false, &mut go_on)
            .unwrap();
        assert_eq!(saved.notes, Vec::<String>::new());
        assert!(!saved.is_rough);
        let files = tiles(&result);
        assert_eq!(saved.tiles(), files.len() as u64);
        let sizes = files.values().map(|file| file.metadata().unwrap().len());
        assert_eq!(saved.bytes, sizes.sum::<u64>());
        for level in range {
            let count = files.keys().filter(|(of, ..)| *of == level).count() as u64;
            let made = TileLevel {
                level,
                tiles: count,
            };
            assert!(saved.levels.contains(&made), "{made:?}: {:?}", saved.levels);
            if is_double {
                continue;
            }
            let (all, width, height, area) = together(&result, level);
            let wanted = picture(&project, area, width, height);
            let differing = differing(&all, &wanted, 2);
            assert!(differing * 1000 < width * height, "{level}: {differing}");
        }
    }

    // Twice as many pixels for the same tiles, and lines and letters as large as those pixels have it: shrunk by half, they
    // are those of the single ones, but for how their edges are smoothed.
    let (single, width, height, area) = together(&folder.path().join("single"), 16);
    let (double, twice, _, place) = together(&folder.path().join("double"), 16);
    assert_eq!((twice, place), (width * 2, area));
    let shrunk: Vec<u8> = (0..width * height * 4)
        .map(|at| {
            let (x, y, channel) = (at / 4 % width, at / 4 / width, at % 4);
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(right, down)| {
                double[((y * 2 + down) * twice + x * 2 + right) * 4 + channel]
            });
            (four.map(u32::from).iter().sum::<u32>() / 4) as u8
        })
        .collect();
    let differing = differing(&single, &shrunk, 60);
    assert!(differing * 50 < width * height, "{differing}");
}

#[test]
fn tiles_in_one_file_open_as_a_raster_that_lies_where_the_map_is() {
    let (folder, project) = survey();
    let folder = folder.path();
    let mut colours = Vec::new();
    for (format, name) in [
        (TileFormat::Png, "PNG"),
        (TileFormat::WebP, "WEBP"),
        (TileFormat::Jpeg, "JPEG"),
    ] {
        let result = folder.join(format!("{name}.mbtiles"));
        let options = TileOptions {
            format,
            quality: format.has_quality().then_some(95),
            name: Some("It's a map".into()),
            ..levels(14..=16)
        };
        let saved = project
            .save_tiles(&options, &result, false, &mut go_on)
            .unwrap();
        let raster = Raster::open(&result).unwrap();
        let info = raster.info();
        assert_eq!(
            (info.format, info.compression.as_deref()),
            ("MBTiles", Some(name))
        );
        assert_eq!(info.bands[0].block_size, (256, 256));
        assert!(info.bands[0].overviews >= 1);

        // By itself on a map that shows the same place, it is the map.
        let area = PlacedRaster::new(raster, None).unwrap().extent();
        let pixel = 2.0 * HALF / 65536.0 / 256.0;
        let size = [area.width() / pixel, area.height() / pixel];
        assert!(
            size.iter().all(|side| (side - side.round()).abs() < 1e-3),
            "{size:?}"
        );
        let [width, height] = size.map(|side| side.round() as usize);
        let is = picture(
            &self::project(vec![raster_layer(&result)]),
            area,
            width,
            height,
        );
        let wanted = picture(&project, area, width, height);
        let by = if format == TileFormat::Png { 2 } else { 40 };
        let wanted: Vec<u8> = match format {
            // White where there is nothing, and see-through where no tile is.
            TileFormat::Jpeg => is
                .as_chunks::<4>()
                .0
                .iter()
                .zip(wanted.as_chunks::<4>().0)
                .flat_map(|(is, wanted)| match (is[3], wanted[3]) {
                    (0, 0) => [0; 4],
                    (_, 0) => [255; 4],
                    _ => [wanted[0], wanted[1], wanted[2], 255],
                })
                .collect(),
            _ => wanted,
        };
        let differing = differing(&is, &wanted, by);
        assert!(
            differing * 100 < width * height,
            "{name}: {differing} of {width} x {height}"
        );
        colours.push(saved.bytes);
        let [west, south, east, north] = saved.bounds;
        let middle = [f64::midpoint(west, east), f64::midpoint(south, north)];
        assert!(
            (middle[0] + 80.996).abs() < 0.002 && (middle[1] - 40.6475).abs() < 0.002,
            "{middle:?}"
        );
    }
    assert!(
        colours[1] < colours[0] && colours[2] < colours[0],
        "{colours:?}"
    );

    // Reading writes nothing beside the file.
    let names = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name());
    let mut names: Vec<String> = names.map(|name| name.into_string().unwrap()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "JPEG.mbtiles",
            "PNG.mbtiles",
            "WEBP.mbtiles",
            "hills.tif",
            "wells.geojson"
        ]
    );
}

#[test]
fn colours_that_follow_the_view_are_those_of_the_whole_map_in_every_tile() {
    let folder = tempfile::tempdir().unwrap();
    let hills = folder.path().join("hills.tif");
    test_files::write_hills(&hills, UTM, (500_000.0, 4_500_000.0), (2.0, -2.0));
    let mut layer = raster_layer(&hills);
    let LayerContent::File { style, .. } = &mut layer.content else {
        panic!()
    };
    let Colours::Ramp { channel, .. } = &mut style.colours else {
        panic!()
    };
    (channel.within, channel.rule) = (Within::View, Rule::Extremes);
    // As it was found in some view before.
    channel.range = Range::new(0.0, 1.0);
    let project = project(vec![layer]);
    let result = folder.path().join("tiles");
    project
        .save_tiles(&levels(16..=16), &result, false, &mut go_on)
        .unwrap();
    let (all, width, height, area) = together(&result, 16);
    let wanted = picture(&project, area, width, height);
    let differing = differing(&all, &wanted, 2);
    assert!(differing * 1000 < width * height, "{differing}");
}

#[test]
fn a_label_reaches_into_a_tile_that_nothing_else_lies_in() {
    let folder = tempfile::tempdir().unwrap();
    let wells = folder.path().join("wells.geojson");
    // Just west of the middle of the world, so that the label beside the first goes over the edge of its tile.
    write_wells(&wells, &[(-0.001, 0.01), (-0.02, 0.01)]);
    let project = Project {
        crs: Some(Crs::from_epsg(4326).unwrap()),
        ..project(vec![wells_layer(&wells, 20.0)])
    };
    let result = folder.path().join("tiles");
    let saved = project
        .save_tiles(&levels(12..=12), &result, false, &mut go_on)
        .unwrap();
    let names: Vec<Tile> = tiles(&result).into_keys().collect();
    assert_eq!(names, [(12, 2047, 2047), (12, 2048, 2047)]);
    assert!(saved.bounds[2] > 0.001, "{:?}", saved.bounds);
    let (all, width, height, area) = together(&result, 12);
    assert_eq!(
        differing(&all, &picture(&project, area, width, height), 2),
        0
    );
}

#[test]
fn layers_without_a_coordinate_system_lie_where_the_map_has_them() {
    let folder = tempfile::tempdir().unwrap();
    let (hills, bare) = (
        folder.path().join("hills.tif"),
        folder.path().join("bare.asc"),
    );
    test_files::write_hills(&hills, UTM, (500_000.0, 4_500_000.0), (2.0, -2.0));
    fs::write(
        &bare,
        "ncols 2\nnrows 2\nxllcorner 500100\nyllcorner 4499700\ncellsize 100\n1 2\n3 4\n",
    )
    .unwrap();
    let with = |layers| Project {
        crs: Some(Crs::from_epsg(UTM).unwrap()),
        ..project(layers)
    };
    let result = folder.path().join("tiles");
    let both = with(vec![raster_layer(&bare), raster_layer(&hills)]);
    let saved = both
        .save_tiles(&levels(16..=16), &result, false, &mut go_on)
        .unwrap();
    // As large as the hills alone, which the other lies in.
    let alone = folder.path().join("alone");
    let hills =
        with(vec![raster_layer(&hills)]).save_tiles(&levels(16..=16), &alone, false, &mut go_on);
    assert_eq!(saved.bounds, hills.unwrap().bounds);
    let (one, ..) = together(&result, 16);
    let (other, ..) = together(&alone, 16);
    // 200 m of 1.8 m pixels each way.
    let covered = differing(&one, &other, 0);
    assert!((11_000..14_500).contains(&covered), "{covered}");

    let nowhere = Project {
        crs: None,
        ..with(vec![raster_layer(&bare)])
    };
    let error = nowhere.save_tiles(
        &levels(16..=16),
        &folder.path().join("no"),
        false,
        &mut go_on,
    );
    let error = error.unwrap_err().to_string();
    assert!(
        error.contains("the map has no coordinate system"),
        "{error}"
    );
}

#[test]
fn a_level_shows_the_layers_of_its_scale_and_others_have_no_tiles() {
    let (folder, mut project) = survey();
    // Level 14 is about 1 : 27,000 there, 15 half that and 16 a quarter.
    project.layers[1].scales = Scales {
        closest: Some(20_000.0),
        farthest: None,
    };
    project.layers[0].scales = Scales {
        closest: None,
        farthest: Some(10_000.0),
    };
    let result = folder.path().join("tiles");
    let saved = project
        .save_tiles(&levels(14..=16), &result, false, &mut go_on)
        .unwrap();
    let made: Vec<u8> = saved.levels.iter().map(|level| level.level).collect();
    assert_eq!(made, [14, 16]);
    let about: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(result.join("tiles.json")).unwrap()).unwrap();
    assert_eq!(
        (&about["minzoom"], &about["maxzoom"]),
        (&14.into(), &16.into())
    );
    assert_eq!(about["tiles"][0], "{z}/{x}/{y}.png");
    let seen = |level| {
        let (all, ..) = together(&result, level);
        all.as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] > 0)
            .count()
    };
    // The hills cover far more than wells do.
    assert!(
        seen(14) > 4_000 && (1..30_000).contains(&seen(16)),
        "{} {}",
        seen(14),
        seen(16)
    );

    project.layers.remove(0);
    project.layers[0].scales.closest = Some(1e9);
    let error = project.save_tiles(
        &levels(14..=16),
        &folder.path().join("no"),
        false,
        &mut go_on,
    );
    let error = error.unwrap_err().to_string();
    assert!(
        error.contains("the map shows nothing at these levels"),
        "{error}"
    );
    assert!(!folder.path().join("no").exists());
}

#[test]
fn a_basemap_and_the_decorations_are_left_out_and_nothing_is_downloaded() {
    let (folder, mut project) = survey();
    let server = TileServer::start(|_| Reply::new(500, Vec::new()));
    let service = Service::own("My tiles", &server.url(), 18, "me").unwrap();
    project.layers.push(layer(LayerContent::Basemap(service)));
    project.arranged.decorations = Decorations {
        north_arrow: Some(NorthArrow::default()),
        ..Default::default()
    };
    let plan = project.plan_tiles(&levels(15..=15), &mut go_on).unwrap();
    let result = folder.path().join("tiles");
    let saved = project
        .save_tiles(&levels(15..=15), &result, false, &mut go_on)
        .unwrap();
    assert_eq!(plan.notes, saved.notes);
    assert_eq!(saved.notes.len(), 2, "{:?}", saved.notes);
    assert!(
        saved.notes[0].contains("the basemap My tiles is left out"),
        "{:?}",
        saved.notes
    );
    assert!(saved.notes[1].contains("decorations"), "{:?}", saved.notes);
    assert!(server.requests().is_empty());

    project.layers.drain(..2);
    let error = project
        .plan_tiles(&levels(15..=15), &mut go_on)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("no layer that tiles can be made of"),
        "{error}"
    );
}

#[test]
fn the_plan_has_the_levels_of_the_map_and_about_the_size_of_the_result() {
    let (folder, project) = survey();
    for format in TileFormat::ALL {
        let options = TileOptions {
            format,
            ..Default::default()
        };
        let plan = project.plan_tiles(&options, &mut go_on).unwrap();
        let of: Vec<u8> = plan.levels.iter().map(|level| level.level).collect();
        // Pixels of 2 m on the ground are 2.6 m of Web Mercator there, and those of level 16 have 2.4. The 790 m of the map are
        // less than the 1,223 m of a tile of level 15.
        assert_eq!(of, [15, 16]);
        let result = folder.path().join(format.name());
        let saved = project
            .save_tiles(&options, &result, false, &mut go_on)
            .unwrap();
        // Labels at the edge of the map take tiles of their own.
        assert!(
            plan.tiles().abs_diff(saved.tiles()) <= 3,
            "{plan:?} {saved:?}"
        );
        let times = plan.estimated_bytes as f64 / saved.bytes as f64;
        assert!((0.4..2.5).contains(&times), "{format:?}: {times}");
    }
    let too_many = project.plan_tiles(&levels(0..=22), &mut go_on);
    let error = too_many.map(|plan| plan.tiles()).unwrap_or_default();
    // The hills are small enough for the finest level. The world is not.
    assert!(error > 5_000, "{error}");
    let world = folder.path().join("world.tif");
    test_files::write_world(&world);
    let world = Project {
        crs: None,
        ..self::project(vec![raster_layer(&world)])
    };
    let error = world
        .plan_tiles(&levels(0..=12), &mut go_on)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("1000000 is the most: choose a coarser finest level"),
        "{error}"
    );
    let refused = |options: TileOptions| {
        project
            .plan_tiles(&options, &mut go_on)
            .unwrap_err()
            .to_string()
    };
    #[allow(clippy::reversed_empty_ranges)]
    let backwards = levels(5..=3);
    assert!(refused(backwards).contains("has to come before"));
    assert!(refused(levels(3..=23)).contains("at most 22"));
    assert!(
        refused(TileOptions {
            quality: Some(80),
            ..Default::default()
        })
        .contains("PNG keeps every detail")
    );
    let none = TileOptions {
        quality: Some(0),
        format: TileFormat::Jpeg,
        ..Default::default()
    };
    assert!(refused(none).contains("from 1 to 100"));
}

#[test]
fn stopping_or_failing_leaves_what_was_there_and_nothing_beside_it() {
    let (folder, project) = survey();
    let folder = folder.path();
    let filled = folder.join("filled");
    fs::create_dir(&filled).unwrap();
    fs::write(filled.join("mine.txt"), "mine").unwrap();
    let one = folder.join("one.mbtiles");
    fs::write(&one, "another").unwrap();
    let names = || {
        let names = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    };
    let before = names();
    let options = levels(14..=17);
    for overwrite in [false, true] {
        let error = project
            .save_tiles(&options, &filled, overwrite, &mut go_on)
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("this folder holds files already"),
            "{error}"
        );
    }
    let error = project
        .save_tiles(&options, &one, false, &mut go_on)
        .unwrap_err();
    assert!(error.to_string().contains("exists"), "{error}");
    // Stopped while it draws, and while it reads back.
    for at in [0.5, 0.96] {
        for result in [folder.join("new"), one.clone()] {
            let mut stop = |done: f64| match done > at {
                true => ControlFlow::Break(()),
                false => ControlFlow::Continue(()),
            };
            let error = project
                .save_tiles(&options, &result, true, &mut stop)
                .unwrap_err();
            assert!(error.is_cancelled(), "{error}");
            assert_eq!(names(), before);
        }
    }
    assert_eq!(fs::read_to_string(&one).unwrap(), "another");
    assert_eq!(fs::read_to_string(filled.join("mine.txt")).unwrap(), "mine");

    // An empty folder is as good as none, and a file is replaced when that is asked for.
    fs::remove_file(filled.join("mine.txt")).unwrap();
    project
        .save_tiles(&options, &filled, false, &mut go_on)
        .unwrap();
    assert!(filled.join("tiles.json").is_file());
    project
        .save_tiles(&options, &one, true, &mut go_on)
        .unwrap();
    assert_eq!(Raster::open(&one).unwrap().info().format, "MBTiles");
    assert_eq!(names(), before);
}

#[test]
fn a_file_of_tiles_that_never_ends_saying_what_it_is_is_given_up() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("endless.mbtiles");
    let grey = test_files::png(256, 256, |_, _| [90, 90, 90]);
    test_files::write_mbtiles(&file, &[], &[(3, 4, 4, grey)]);
    let database = folder.path().join("endless.db");
    fs::rename(&file, &database).unwrap();
    let endless = "CREATE VIEW metadata AS SELECT 'format' AS name, 'png' AS value UNION ALL SELECT * FROM (WITH RECURSIVE on_and_on(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM on_and_on) SELECT 'n' || i, 'v' FROM on_and_on)";
    test_files::change_database(&database, &["DROP TABLE metadata", endless], false);
    fs::rename(&database, &file).unwrap();

    let refused = Raster::open(&file).err().unwrap().to_string();

    assert!(refused.contains("a view without an end"), "{refused}");
}

#[test]
fn a_damaged_or_other_file_of_tiles_is_a_message() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.mbtiles");
    let open = |about: &[(&str, &str)], tiles: &[(i64, i64, i64, Vec<u8>)]| {
        test_files::write_mbtiles(&file, about, tiles);
        let raster = Raster::open(&file)?;
        let (width, height) = (raster.info().width, raster.info().height);
        let all = Window {
            x: 0,
            y: 0,
            width,
            height,
        };
        raster.read(1, all, 64, 64)
    };
    let refused =
        |about: &[(&str, &str)], tiles: &[(i64, i64, i64, Vec<u8>)]| match open(about, tiles) {
            Ok(values) => panic!(
                "{} values of {about:?}, {} tiles",
                values.len(),
                tiles.len()
            ),
            Err(error) => error.to_string(),
        };
    let grey = |side: usize| test_files::png(side, side, |_, _| [90, 90, 90]);
    let png = [("format", "png")];

    // A sound one, without any place in it: it is where its tiles are.
    let values = open(&png, &[(3, 4, 4, grey(256))]).unwrap();
    assert_eq!(
        values.iter().filter(|value| **value == 90.0).count(),
        64 * 64
    );

    let message = refused(&png, &[]);
    assert!(message.contains("it holds no map tiles"), "{message}");
    let message = refused(&[("format", "pbf")], &[(0, 0, 0, vec![26, 0])]);
    assert!(message.contains("its tiles hold shapes"), "{message}");
    let message = refused(&png, &[(23, 0, 0, grey(256))]);
    assert!(
        message.contains("tiles of level 23, and 22 is the finest"),
        "{message}"
    );
    let message = refused(&png, &[(3, 4, 4, grey(256)), (3, 5, 4, grey(512))]);
    assert!(message.contains("nconsistent"), "{message}");
    let message = refused(&png, &[(3, 4, 4, grey(4096))]);
    assert!(message.contains("larger than 2048"), "{message}");
    // It says that it is huge, and holds nothing.
    let mut liar = grey(256);
    liar[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
    let message = refused(&png, &[(3, 4, 4, liar)]);
    assert!(!message.is_empty());
    let cut = grey(256);
    let message = refused(&png, &[(3, 4, 4, cut[..60].to_vec())]);
    assert!(!message.is_empty());

    // A view can go on forever.
    test_files::write_mbtiles(&file, &png, &[]);
    let endless = "CREATE VIEW tiles AS WITH RECURSIVE n(zoom_level) AS (SELECT 0 UNION ALL SELECT 0 FROM n) \
         SELECT zoom_level, 0 AS tile_column, 0 AS tile_row, NULL AS tile_data FROM n";
    let database = file.with_extension("db");
    fs::rename(&file, &database).unwrap();
    test_files::change_database(&database, &["DROP TABLE tiles", endless], false);
    fs::rename(&database, &file).unwrap();
    let message = Raster::open(&file).err().unwrap().to_string();
    assert!(message.contains("a view without an end"), "{message}");

    fs::write(&file, "SQLite format 3\0 and then nothing that is one").unwrap();
    assert!(Raster::open(&file).is_err());
    let layers = [test_files::PackageLayer {
        name: "tiles",
        epsg: None,
        shapes: gdal::vector::OGRwkbGeometryType::wkbNone,
        features: &[],
    }];
    let database = folder.path().join("b.db");
    test_files::write_database(&database, "SQLite", &layers);
    fs::rename(&database, &file).unwrap();
    let message = Raster::open(&file).err().unwrap().to_string();
    assert!(message.contains("it holds no map tiles"), "{message}");
}
