//! The heights that the 3D view lays its tiles on.

use gdal::Dataset;
use geotiffy_core::{Area, Crs, HeightGrid, PlacedRaster, Raster};
use tempfile::TempDir;

const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);

fn hills(folder: &TempDir) -> std::path::PathBuf {
    let path = folder.path().join("hills.tif");
    test_files::write_hills(&path, 32631, CORNER, (10.0, -10.0));
    path
}

/// GDAL's height between the four pixels around a place, as `gdallocationinfo -r bilinear` gives it.
fn gdal_height(dataset: &Dataset, (x, y): (f64, f64)) -> Option<f64> {
    let band = dataset.rasterband(1).unwrap();
    let (pixel, line) = ((x - CORNER.0) / 10.0, (CORNER.1 - y) / 10.0);
    let (mut real, mut imaginary) = (0.0, 0.0);
    // SAFETY: the band belongs to the open dataset, and both values are written to locals.
    let result = unsafe {
        gdal_sys::GDALRasterInterpolateAtPoint(
            band.c_rasterband(),
            pixel,
            line,
            gdal_sys::GDALRIOResampleAlg::GRIORA_Bilinear,
            &mut real,
            &mut imaginary,
        )
    };
    (result == gdal_sys::CPLErr::CE_None).then_some(real)
}

#[test]
fn the_heights_of_a_tile_are_those_gdal_finds_between_the_pixels() {
    let folder = tempfile::tempdir().unwrap();
    let path = hills(&folder);
    let map = Crs::from_epsg(32631).unwrap();
    let placed = PlacedRaster::new(Raster::open(&path).unwrap(), Some(&map)).unwrap();
    // A height for each pixel, between the middles of the pixels, around the first hill.
    let west = CORNER.0 + 403.7;
    let north = CORNER.1 - 211.3;
    let area = Area {
        west,
        east: west + 640.0,
        north,
        south: north - 640.0,
    };
    let grid = placed.heights(1, area, 64).unwrap();
    assert_eq!(grid.heights.len(), 67 * 67);
    let dataset = Dataset::open(&path).unwrap();
    let mut compared = 0;
    for row in 0..67 {
        for column in 0..67 {
            let place = (
                west + (column as f64 - 1.0) * 10.0,
                north - (row as f64 - 1.0) * 10.0,
            );
            let ours = f64::from(grid.heights[row * 67 + column]);
            let Some(theirs) = gdal_height(&dataset, place) else {
                continue;
            };
            if ours.is_finite() {
                assert!((ours - theirs).abs() < 1e-3, "{place:?}: {ours} {theirs}");
                compared += 1;
            }
        }
    }
    assert!(compared > 4000, "{compared}");
    // And between them, in the middle of a cell.
    let (x, y) = (west + 325.0, north - 125.0);
    let between = grid.height_at((x, y)).unwrap();
    assert!((between - gdal_height(&dataset, (x, y)).unwrap()).abs() < 0.05);
}

#[test]
fn a_tile_has_no_heights_beyond_the_raster_or_in_its_hole() {
    let folder = tempfile::tempdir().unwrap();
    let placed = PlacedRaster::new(Raster::open(hills(&folder)).unwrap(), None).unwrap();
    let extent = placed.extent();
    // Half of it lies to the west of the raster.
    let area = Area {
        west: extent.west - 320.0,
        east: extent.west + 320.0,
        north: extent.north - 100.0,
        south: extent.north - 740.0,
    };
    let grid = placed.heights(1, area, 64).unwrap();
    assert_eq!(
        grid.height_at((extent.west - 100.0, extent.north - 300.0)),
        None
    );
    assert!(
        grid.height_at((extent.west + 100.0, extent.north - 300.0))
            .is_some()
    );
    // The whole raster with its hole, at the top right, from an overview or the pixels.
    let whole = placed.heights(1, extent, 16).unwrap();
    let missing = whole
        .heights
        .iter()
        .filter(|height| height.is_nan())
        .count();
    assert!(
        missing > 0 && missing < whole.heights.len() / 2,
        "{missing}"
    );
    let (low, high) = whole.range().unwrap();
    let (usual_low, usual_high) = placed.height_range(1).unwrap().unwrap();
    assert!(
        low <= usual_low && usual_high <= high,
        "{low} {high} {usual_low} {usual_high}"
    );
}

#[test]
fn heights_of_a_band_it_lacks_or_of_too_many_cells_are_refused() {
    let folder = tempfile::tempdir().unwrap();
    let placed = PlacedRaster::new(Raster::open(hills(&folder)).unwrap(), None).unwrap();
    let extent = placed.extent();
    for band in [0, 2] {
        let refused = placed.heights(band, extent, 8).unwrap_err().to_string();
        assert!(refused.contains("no band"), "{refused}");
        assert!(placed.height_range(band).is_err());
    }
    for cells in [0, 100_000] {
        assert!(placed.heights(1, extent, cells).is_err());
    }
    let sampled = HeightGrid::sampled_area(&extent, 10);
    assert!((sampled.width() - extent.width() * 13.0 / 10.0).abs() < 1e-6);
}
