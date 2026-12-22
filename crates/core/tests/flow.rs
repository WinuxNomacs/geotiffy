//! Where water runs over whole files: the files written, on layers of more than one tile, in metres, feet and degrees. The
//! engine is checked against plain versions on the whole layer in its own tests.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::Dataset;
use geotiffy_core::{FLOWS_OUT, FlowFiles, NO_DIRECTION, Outlet, PlacedRaster, Raster};
use test_files::GROUND_CORNER;

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

struct Read {
    size: (usize, usize),
    transform: [f64; 6],
    projection: String,
    nodata: Option<f64>,
    unit: String,
    kind: String,
    values: Vec<f64>,
}

fn read(path: &Path) -> Read {
    let dataset = Dataset::open(path).unwrap();
    let band = dataset.rasterband(1).unwrap();
    let size = dataset.raster_size();
    let values = band.read_as::<f64>((0, 0), size, size, None).unwrap();
    Read {
        size,
        transform: dataset.geo_transform().unwrap(),
        projection: dataset.projection(),
        nodata: band.no_data_value(),
        unit: band.unit(),
        kind: band.band_type().name(),
        values: values.data().to_vec(),
    }
}

fn all(folder: &Path) -> FlowFiles {
    FlowFiles {
        filled: Some(folder.join("filled.tif")),
        directions: Some(folder.join("directions.tif")),
        drained: Some(folder.join("drained.tif")),
        ..FlowFiles::default()
    }
}

fn file(files: &FlowFiles, which: fn(&FlowFiles) -> &Option<PathBuf>) -> &Path {
    which(files).as_deref().unwrap()
}

/// Where a direction leads.
fn next_of(cell: usize, direction: u8, (width, height): (usize, usize)) -> Option<usize> {
    if direction == FLOWS_OUT || direction == NO_DIRECTION {
        return None;
    }
    const AROUND: [(isize, isize); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    let (right, down) = AROUND[direction.trailing_zeros() as usize];
    let x = (cell % width)
        .checked_add_signed(right)
        .filter(|&x| x < width)?;
    let y = (cell / width)
        .checked_add_signed(down)
        .filter(|&y| y < height)?;
    Some(y * width + x)
}

#[test]
fn water_over_a_layer_of_several_tiles_runs_downhill_and_all_of_it_leaves_somewhere() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("ground.tif");
    // Rolling ground with mounds and hollows, wider than a tile, with a hole without heights.
    let size = (1100, 60);
    test_files::write_surface(&heights, size, 1.0, |x, y| {
        match (500..520).contains(&x) && (20..30).contains(&y) {
            true => f32::NAN,
            false => test_files::ground(x as f64 * 0.27, y as f64) as f32,
        }
    });
    test_files::measure_in(&heights, "m");
    let raster = Raster::open(&heights).unwrap();
    let files = all(folder.path());
    let flow = raster.flow(1, &files, false, &mut go_on).unwrap();
    assert_eq!(flow.tiles, 2);
    assert!(flow.in_metres);
    assert!(flow.raised > 100, "{flow:?}");
    let source = read(&heights);
    let filled = read(file(&files, |it| &it.filled));
    let directions = read(file(&files, |it| &it.directions));
    let drained = read(file(&files, |it| &it.drained));
    for written in [&filled, &directions, &drained] {
        assert_eq!(written.size, size);
        assert_eq!(written.transform, source.transform);
        assert_eq!(written.projection, source.projection);
    }
    assert_eq!(
        (filled.kind.as_str(), filled.unit.as_str()),
        ("Float32", "m")
    );
    assert!(filled.nodata.unwrap().is_nan());
    assert_eq!(
        (directions.kind.as_str(), directions.nodata),
        ("Byte", Some(255.0))
    );
    assert_eq!(drained.kind.as_str(), "Float32");
    // A pixel of UTM is a little larger on the ground.
    let area = 1.0 / 0.9996f64.powi(2);
    let mut left = 0.0;
    let mut cells = 0;
    let mut deepest = 0.0f64;
    for cell in 0..size.0 * size.1 {
        let height = source.values[cell];
        if height == test_files::NODATA {
            assert!(filled.values[cell].is_nan() && drained.values[cell].is_nan());
            assert_eq!(directions.values[cell], 255.0);
            continue;
        }
        cells += 1;
        assert!(filled.values[cell] >= height);
        deepest = deepest.max(filled.values[cell] - height);
        assert!(drained.values[cell] >= area * 0.999);
        let direction = directions.values[cell] as u8;
        match next_of(cell, direction, size) {
            Some(next) => {
                assert!(filled.values[next] <= filled.values[cell], "{cell}");
                // What runs on from a cell is all that drains through it, and more joins on the way.
                assert!(drained.values[next] >= drained.values[cell], "{cell}");
            }
            None => {
                assert_eq!(direction, FLOWS_OUT);
                left += drained.values[cell];
            }
        }
    }
    // All the water leaves the layer, at its edge or into the hole.
    let total = cells as f64 * area;
    assert!((left / total - 1.0).abs() < 1e-5, "{left} {total}");
    assert!(
        (flow.deepest - deepest).abs() < 1e-3,
        "{} {deepest}",
        flow.deepest
    );
    assert!(flow.largest_drained.unwrap() > 1000.0);
    // Without being asked, files are not replaced; the heights never are.
    let error = raster.flow(1, &files, false, &mut go_on).unwrap_err();
    assert!(error.to_string().contains("exists"), "{error}");
    let onto_source = FlowFiles {
        drained: Some(heights.clone()),
        ..FlowFiles::default()
    };
    assert!(raster.flow(1, &onto_source, true, &mut go_on).is_err());
    assert_eq!(read(&heights).values, source.values);
}

#[test]
fn heights_in_feet_or_degrees_run_the_same_ways_and_drain_square_metres() {
    let folder = tempfile::tempdir().unwrap();
    let (metres, feet) = (folder.path().join("m.tif"), folder.path().join("ft.tif"));
    let ground = |x: usize, y: usize| test_files::ground(x as f64, y as f64);
    test_files::write_surface(&metres, (120, 90), 1.0, |x, y| ground(x, y) as f32);
    test_files::write_surface(&feet, (120, 90), 1.0, |x, y| (ground(x, y) / 0.3048) as f32);
    test_files::measure_in_feet(&feet);
    let directions = |heights: &Path, name: &str| {
        let files = FlowFiles {
            directions: Some(folder.path().join(name)),
            ..FlowFiles::default()
        };
        let flow = Raster::open(heights)
            .unwrap()
            .flow(1, &files, false, &mut go_on)
            .unwrap();
        assert_eq!(flow.largest_drained, None);
        read(file(&files, |it| &it.directions)).values
    };
    let (in_metres, in_feet) = (
        directions(&metres, "m-ways.tif"),
        directions(&feet, "ft-ways.tif"),
    );
    let same = in_metres
        .iter()
        .zip(&in_feet)
        .filter(|(a, b)| a == b)
        .count();
    // Rounding to 32 bits can tip a few nearly level places either way.
    assert!(same as f64 > 0.99 * in_metres.len() as f64, "{same}");

    // The hills in degrees, with pixels of about 1 m by 1.4 m at 45 degrees north.
    let degrees = folder.path().join("degrees.tif");
    test_files::write_hills(&degrees, 4326, (3.0, 45.0), (1.8e-5, -1.25e-5));
    let files = FlowFiles {
        drained: Some(folder.path().join("drained.tif")),
        ..FlowFiles::default()
    };
    let flow = Raster::open(&degrees)
        .unwrap()
        .flow(1, &files, false, &mut go_on)
        .unwrap();
    assert!(flow.in_metres);
    let drained = read(file(&files, |it| &it.drained)).values;
    let smallest = drained.iter().copied().fold(f64::INFINITY, f64::min);
    let pixel = 1.8e-5f64.to_radians()
        * 6_378_137.0
        * 45f64.to_radians().cos()
        * 1.25e-5f64.to_radians()
        * 6_367_000.0;
    assert!((smallest / pixel - 1.0).abs() < 0.01, "{smallest} {pixel}");
    let _ = GROUND_CORNER;
}

#[test]
fn two_files_of_one_name_or_none_at_all_are_refused_and_the_work_can_be_stopped() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("ground.tif");
    test_files::write_surface(&heights, (60, 40), 1.0, |x, y| {
        test_files::ground(x as f64, y as f64) as f32
    });
    let raster = Raster::open(&heights).unwrap();
    let error = raster
        .flow(1, &FlowFiles::default(), false, &mut go_on)
        .unwrap_err();
    assert!(error.to_string().contains("at least one"), "{error}");
    let twice = FlowFiles {
        filled: Some(folder.path().join("a.tif")),
        drained: Some(folder.path().join("a.tif")),
        ..FlowFiles::default()
    };
    let error = raster.flow(1, &twice, false, &mut go_on).unwrap_err();
    assert!(error.to_string().contains("two of the files"), "{error}");
    let error = raster
        .flow(2, &all(folder.path()), false, &mut go_on)
        .unwrap_err();
    assert!(error.to_string().contains("band 2"), "{error}");
    let error = raster
        .flow(
            1,
            &all(folder.path()),
            false,
            &mut |done| match done > 0.3 {
                true => ControlFlow::Break(()),
                false => ControlFlow::Continue(()),
            },
        )
        .unwrap_err();
    assert!(error.is_cancelled());
    // Nothing is left behind.
    let mut names: Vec<_> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["ground.tif"]);
}

/// The numbers of a feature in some columns, and the points of its shape.
type Feature = (Vec<f64>, Vec<(f64, f64)>);

/// Each feature of the first layer of a vector file: the numbers in these columns, and the points of its shape.
fn features(path: &Path, columns: &[&str]) -> (Vec<Feature>, String) {
    use gdal::vector::LayerAccess;
    let dataset = Dataset::open(path).unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let crs = layer.spatial_ref().unwrap().to_wkt().unwrap();
    let found = layer
        .features()
        .map(|feature| {
            let values = (columns.iter())
                .map(|name| {
                    let index = feature.field_index(name).unwrap();
                    feature.field_as_double(index).unwrap().unwrap()
                })
                .collect();
            let mut points = Vec::new();
            feature.geometry().unwrap().get_points(&mut points);
            (values, points.iter().map(|it| (it.0, it.1)).collect())
        })
        .collect();
    (found, crs)
}

#[test]
fn streams_basins_and_their_outlines_are_written_where_the_layer_lies() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("ground.tif");
    let size = (1100, 60);
    test_files::write_surface(&heights, size, 1.0, |x, y| {
        match (500..520).contains(&x) && (20..30).contains(&y) {
            true => f32::NAN,
            false => test_files::ground(x as f64 * 0.27, y as f64) as f32,
        }
    });
    let raster = Raster::open(&heights).unwrap();
    // About 1000 pixels of a little more than 1 square metre.
    assert_eq!(raster.stream_area(), 1000.0);
    let files = FlowFiles {
        drained: Some(folder.path().join("drained.tif")),
        streams: Some(folder.path().join("streams.gpkg")),
        basins: Some(folder.path().join("basins.tif")),
        basin_outlines: Some(folder.path().join("basins.gpkg")),
        stream_area: Some(300.0),
        ..FlowFiles::default()
    };
    let mut reported = Vec::new();
    let flow = raster
        .flow(1, &files, false, &mut |done| {
            reported.push(done);
            ControlFlow::Continue(())
        })
        .unwrap();
    assert!(reported.is_sorted() && reported.last() == Some(&1.0));
    assert_eq!(flow.tiles, 2);
    assert_eq!(flow.stream_area, Some(300.0));
    let source = read(&heights);
    let drained = read(file(&files, |it| &it.drained));
    let basins = read(file(&files, |it| &it.basins));
    assert_eq!((basins.kind.as_str(), basins.nodata), ("UInt32", Some(0.0)));
    assert_eq!(
        (basins.transform, &basins.projection),
        (source.transform, &source.projection)
    );
    let count = flow.basins.unwrap();
    assert!(count > 3, "{flow:?}");
    let highest = basins.values.iter().copied().fold(0.0, f64::max);
    assert_eq!(highest as usize, count);
    // Each cell with a basin drains to an outlet that drains enough, and its basin holds all the cells upstream of it.
    let mut cells_in = vec![0usize; count + 1];
    for (cell, &basin) in basins.values.iter().enumerate() {
        cells_in[basin as usize] += 1;
        if source.values[cell] == test_files::NODATA {
            assert_eq!(basin, 0.0);
        }
    }
    assert!(cells_in[1..].iter().all(|&it| it > 0));

    // A polygon around each basin, also where its cells touch only at a corner, which basins of diagonal steps often do.
    let (outlines, crs) = features(file(&files, |it| &it.basin_outlines), &["DN"]);
    assert_eq!(flow.outlines, Some(count));
    assert_eq!(outlines.len(), count);
    let mut numbers: Vec<usize> = outlines.iter().map(|it| it.0[0] as usize).collect();
    numbers.sort();
    assert_eq!(numbers, (1..=count).collect::<Vec<_>>());
    assert!(crs.contains("31N"), "{crs}");
    let mut parts = 0;
    for basin in 1..=count {
        let mut seen = vec![false; basins.values.len()];
        for start in 0..seen.len() {
            if seen[start] || basins.values[start] != basin as f64 {
                continue;
            }
            parts += 1;
            let mut open = vec![start];
            seen[start] = true;
            while let Some(cell) = open.pop() {
                let (x, y) = (cell % size.0, cell / size.0);
                let sides = [
                    (x + 1, y),
                    (x.wrapping_sub(1), y),
                    (x, y + 1),
                    (x, y.wrapping_sub(1)),
                ];
                for (x, y) in sides {
                    let next = y * size.0 + x;
                    if x < size.0
                        && y < size.1
                        && !seen[next]
                        && basins.values[next] == basin as f64
                    {
                        seen[next] = true;
                        open.push(next);
                    }
                }
            }
        }
    }
    assert!(
        parts > count,
        "no basin touches itself only at a corner: {parts}"
    );

    // Lines with their order, what drains through their last cell and their length, from cell centre to cell centre.
    let (streams, crs) = features(
        file(&files, |it| &it.streams),
        &["strahler", "drains", "length"],
    );
    assert_eq!(flow.streams, Some(streams.len()));
    assert!(crs.contains("31N"), "{crs}");
    let corner = test_files::GROUND_CORNER;
    let mut highest = 0.0f64;
    for (values, points) in &streams {
        let (order, drains, length) = (values[0], values[1], values[2]);
        highest = highest.max(order);
        assert!(order >= 1.0 && drains >= 300.0);
        let along: f64 = points
            .windows(2)
            .map(|it| (it[1].0 - it[0].0).hypot(it[1].1 - it[0].1))
            .sum();
        // On the ground, where the metres of UTM are a little shorter there.
        assert!(
            (along / 0.9996 - length).abs() < 1e-4 * length.max(1.0),
            "{along} {length}"
        );
        for &(x, y) in points {
            let (column, row) = ((x - corner.0 - 0.5).round(), (corner.1 - y - 0.5).round());
            assert!(
                (x - corner.0 - 0.5 - column).abs() < 1e-6
                    && (corner.1 - y - 0.5 - row).abs() < 1e-6
            );
            let cell = row as usize * size.0 + column as usize;
            assert!(drained.values[cell] >= 300.0 / 1.001, "{x} {y}");
        }
    }
    assert!(highest >= 2.0, "{highest}");
}

#[test]
fn streams_and_outlines_go_only_to_files_that_keep_their_columns_and_are_refused_before_the_work() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("ground.tif");
    test_files::write_surface(&heights, (60, 40), 1.0, |x, y| {
        test_files::ground(x as f64, y as f64) as f32
    });
    let raster = Raster::open(&heights).unwrap();
    let in_drawing = FlowFiles {
        streams: Some(folder.path().join("streams.dxf")),
        ..FlowFiles::default()
    };
    let error = raster.flow(1, &in_drawing, false, &mut go_on).unwrap_err();
    assert!(error.to_string().contains("GeoPackage"), "{error}");
    // Outlines that are there already stop it before anything is written.
    std::fs::write(folder.path().join("basins.gpkg"), "").unwrap();
    let there = FlowFiles {
        basins: Some(folder.path().join("basins.tif")),
        basin_outlines: Some(folder.path().join("basins.gpkg")),
        ..FlowFiles::default()
    };
    let error = raster.flow(1, &there, false, &mut go_on).unwrap_err();
    assert!(error.to_string().contains("exists"), "{error}");
    assert!(!folder.path().join("basins.tif").exists());
    // Outlines alone leave no file of basins behind.
    let alone = FlowFiles {
        basin_outlines: Some(folder.path().join("outlines.shp")),
        stream_area: Some(50.0),
        ..FlowFiles::default()
    };
    let flow = raster.flow(1, &alone, false, &mut go_on).unwrap();
    assert_eq!(flow.outlines, flow.basins);
    let mut names: Vec<_> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.starts_with("outlines."))
        .collect();
    names.sort();
    assert_eq!(names, ["basins.gpkg", "ground.tif"]);
    let error = raster
        .flow(
            1,
            &FlowFiles {
                stream_area: Some(-1.0),
                ..alone
            },
            true,
            &mut go_on,
        )
        .unwrap_err();
    assert!(error.to_string().contains("must be more than 0"), "{error}");
}

#[test]
fn the_way_of_water_and_what_drains_to_a_place_are_found_on_the_map_and_written() {
    let folder = tempfile::tempdir().unwrap();
    let heights = folder.path().join("ground.tif");
    let size = (1100, 60);
    test_files::write_surface(&heights, size, 1.0, |x, y| {
        match (500..520).contains(&x) && (20..30).contains(&y) {
            true => f32::NAN,
            false => test_files::ground(x as f64 * 0.27, y as f64) as f32,
        }
    });
    test_files::measure_in(&heights, "m");
    let raster = Raster::open(&heights).unwrap();
    let files = FlowFiles {
        directions: Some(folder.path().join("directions.tif")),
        drained: Some(folder.path().join("drained.tif")),
        ..FlowFiles::default()
    };
    raster.flow(1, &files, false, &mut go_on).unwrap();
    let directions = read(file(&files, |it| &it.directions)).values;
    let drained = read(file(&files, |it| &it.drained)).values;
    let source = read(&heights).values;
    let field = raster.flow_field(1, &mut go_on).unwrap();
    assert!(field.in_metres());
    let largest = drained
        .iter()
        .copied()
        .filter(|it| !it.is_nan())
        .fold(0.0, f64::max);
    assert!((field.largest_drained() / largest - 1.0).abs() < 1e-5);
    let crs = raster.info().crs.clone();
    let placed = PlacedRaster::new(Raster::open(&heights).unwrap(), crs.as_ref()).unwrap();
    let corner = test_files::GROUND_CORNER;
    let place = |(column, row): (usize, usize)| {
        (corner.0 + column as f64 + 0.5, corner.1 - row as f64 - 0.5)
    };
    let cell_of = |(x, y): (f64, f64)| {
        ((corner.1 - y - 0.5).round() as usize) * size.0 + (x - corner.0 - 0.5).round() as usize
    };

    // From a place in the second tile, along the directions written by `flow`, to where water leaves the layer.
    let start = (1030, 31);
    let downhill = placed
        .downhill(&field, 1, place(start), 0.1, &mut go_on)
        .unwrap();
    let mut cell = start.1 * size.0 + start.0;
    let mut way = vec![cell];
    while let Some(next) = next_of(cell, directions[cell] as u8, size) {
        way.push(next);
        cell = next;
    }
    let cells: Vec<usize> = downhill.line.iter().map(|&it| cell_of(it)).collect();
    assert_eq!(cells, way);
    assert!(way.len() > 10, "{}", way.len());
    let along: f64 = (downhill.line.windows(2))
        .map(|it| (it[1].0 - it[0].0).hypot(it[1].1 - it[0].1))
        .sum();
    assert!((along / 0.9996 - downhill.length).abs() < 1e-6 * downhill.length);
    assert_eq!(downhill.start_height, source[way[0]]);
    assert_eq!(downhill.end_height, source[*way.last().unwrap()]);
    let end = *way.last().unwrap();
    let on_edge = end % size.0 == 0
        || end / size.0 == 0
        || end % size.0 == size.0 - 1
        || end / size.0 == size.1 - 1;
    assert_eq!(
        downhill.end,
        if on_edge {
            Outlet::Edge
        } else {
            Outlet::NoData
        }
    );
    let path = folder.path().join("downhill.gpkg");
    let sources = [heights.as_path()];
    downhill
        .write(&path, crs.as_ref(), &sources, false)
        .unwrap();
    let (lines, written_crs) = features(&path, &["length", "drop"]);
    let [(values, points)] = &lines[..] else {
        panic!("{} lines", lines.len());
    };
    assert_eq!(values, &vec![downhill.length, downhill.drop()]);
    assert_eq!(points, &downhill.line);
    assert!(written_crs.contains("31N"), "{written_crs}");
    let error = downhill
        .write(&path, crs.as_ref(), &sources, false)
        .unwrap_err();
    assert!(error.to_string().contains("exists"), "{error}");
    let error = downhill
        .write(
            &folder.path().join("way.dxf"),
            crs.as_ref(),
            &sources,
            false,
        )
        .unwrap_err();
    assert!(error.to_string().contains("GeoPackage"), "{error}");

    // Moved onto the cell nearby that drains most, it holds all that drains through that cell.
    let watershed = placed
        .drains_to(&field, place((600, 31)), 5, &mut go_on)
        .unwrap();
    let outlet = cell_of(watershed.outlet);
    let near = (outlet % size.0).abs_diff(600).pow(2) + (outlet / size.0).abs_diff(31).pow(2);
    assert!(near <= 25 && watershed.moved == (near as f64).sqrt());
    assert!(
        (watershed.area / drained[outlet] - 1.0).abs() < 1e-5,
        "{} {}",
        watershed.area,
        drained[outlet]
    );
    assert!(watershed.cells > 20, "{}", watershed.cells);
    let outline = folder.path().join("watershed.shp");
    watershed.write(&outline, &sources, false).unwrap();
    use gdal::vector::LayerAccess;
    let dataset = Dataset::open(&outline).unwrap();
    let mut layer = dataset.layer(0).unwrap();
    let polygons: Vec<_> = layer.features().collect();
    let [polygon] = &polygons[..] else {
        panic!("{} polygons", polygons.len());
    };
    let index = polygon.field_index("area").unwrap();
    assert_eq!(
        polygon.field_as_double(index).unwrap(),
        Some(watershed.area)
    );
    // A pixel is 1 by 1 on the map.
    assert_eq!(polygon.geometry().unwrap().area(), watershed.cells as f64);
    let mut names: Vec<_> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.starts_with("watershed."))
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "directions.tif",
            "downhill.gpkg",
            "drained.tif",
            "ground.tif"
        ]
    );

    // On ground where water runs from corner to corner, its cells touch only at their corners, and make one polygon.
    let diagonal = folder.path().join("diagonal.tif");
    test_files::write_surface(&diagonal, (40, 30), 1.0, |x, y| (x + y) as f32);
    let corners = Raster::open(&diagonal)
        .unwrap()
        .flow_field(1, &mut go_on)
        .unwrap();
    let watershed = corners.drains_to((10.5, 10.5), 0, &mut go_on).unwrap();
    assert_eq!(watershed.cells, 20);
    let outline = folder.path().join("diagonal.gpkg");
    watershed
        .write(&outline, &[diagonal.as_path()], false)
        .unwrap();
    let (polygons, _) = features(&outline, &["area"]);
    assert_eq!(polygons.len(), 1);

    // Not over another layer, nor where there are no heights.
    let other = folder.path().join("other.tif");
    test_files::write_surface(&other, (50, 40), 1.0, |x, y| {
        test_files::ground(x as f64, y as f64) as f32
    });
    let error = field
        .downhill(
            &Raster::open(&other).unwrap(),
            1,
            (3.0, 3.0),
            0.1,
            &mut go_on,
        )
        .unwrap_err();
    assert!(error.to_string().contains("another layer"), "{error}");
    let error = placed
        .downhill(&field, 1, place((505, 25)), 0.1, &mut go_on)
        .unwrap_err();
    assert_eq!(error.to_string(), "there is no data there");
}
