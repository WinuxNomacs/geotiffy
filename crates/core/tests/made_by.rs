//! The record of how a file was made: written only when asked, by every tool that writes a raster, with the steps before it.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use gdal::{Dataset, DatasetOptions, GdalOpenFlags, Metadata};
use geotiffy_core::{
    Change, Compression, ConvertOptions, Edit, Editing, Filling, FlowFiles, Formula, Joining,
    Layout, MadeBy, Named, Patches, Raster, Reclassification, Row, Seeing, Sighting, Spot,
    Statistic, Task, Terrain, compute, convert, join,
};

fn go_on(_: f64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn recorded() -> ConvertOptions {
    ConvertOptions {
        record: true,
        ..Default::default()
    }
}

fn made_by(file: &Path) -> Option<MadeBy> {
    Raster::open(file).unwrap().made_by()
}

fn setting<'a>(made: &'a MadeBy, name: &str) -> Option<&'a str> {
    let found = made.settings.iter().find(|setting| setting.name == name);
    found.map(|setting| setting.value.as_str())
}

/// A file made by a recorded conversion of `hills.tif`, in a folder of its own.
fn converted(folder: &Path) -> PathBuf {
    let hills = folder.join("hills.tif");
    test_files::write(&hills, "DEFLATE");
    let copy = folder.join("copy.tif");
    let options = ConvertOptions {
        compression: Compression::Zstd,
        ..recorded()
    };
    convert(&Raster::open(&hills).unwrap(), &copy, &options, &mut go_on).unwrap();
    copy
}

fn calculate(sources: &[(&str, &Path)], formula: &str, result: &Path, options: &ConvertOptions) {
    let rasters: Vec<Raster> = sources
        .iter()
        .map(|(_, file)| Raster::open(file).unwrap())
        .collect();
    let named: Vec<Named> = (sources.iter().zip(&rasters))
        .map(|((name, _), raster)| Named { name, raster })
        .collect();
    let task = Task::Calculate(Formula::parse(formula).unwrap());
    compute(&task, &named, result, options, &mut go_on).unwrap();
}

#[test]
fn a_conversion_records_its_tool_settings_and_the_file_read_by_name_only() {
    let folder = tempfile::tempdir().unwrap();
    let made = made_by(&converted(folder.path())).unwrap();
    assert_eq!(
        (made.program.as_str(), made.tool.as_str()),
        ("Geotiffy", "convert")
    );
    assert_eq!(made.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(setting(&made, "Compression"), Some("Zstandard"));
    assert_eq!(setting(&made, "Layout"), Some("tiles"));
    assert_eq!(made.read.len(), 1);
    assert_eq!(made.read[0].name, "hills.tif");
    assert!(made.read[0].made_by.is_none());
    // As 2026-12-22T10:31:05Z.
    let date = made.date.as_bytes();
    assert_eq!(
        (date.len(), date[4], date[10], date[19]),
        (20, b'-', b'T', b'Z')
    );
    // No folder of the computer it was made on.
    let text = Dataset::open(folder.path().join("copy.tif"))
        .unwrap()
        .metadata_item("MADE_BY", "GEOTIFFY")
        .unwrap();
    let folder_name = folder.path().file_name().unwrap().to_str().unwrap();
    assert!(!text.contains(folder_name), "{text}");
}

#[test]
fn nothing_is_recorded_unless_asked() {
    let folder = tempfile::tempdir().unwrap();
    let hills = folder.path().join("hills.tif");
    test_files::write(&hills, "DEFLATE");
    let copy = folder.path().join("copy.tif");
    let options = ConvertOptions::default();
    convert(&Raster::open(&hills).unwrap(), &copy, &options, &mut go_on).unwrap();
    assert_eq!(made_by(&copy), None);
}

#[test]
fn a_file_made_without_a_record_does_not_carry_that_of_its_source() {
    let folder = tempfile::tempdir().unwrap();
    let copy = converted(folder.path());
    let source = Raster::open(&copy).unwrap();
    // A copy that only stores the pixels in another way, a cloud-optimized one, and one with computed pixels.
    for (name, options) in [
        ("again.tif", ConvertOptions::default()),
        (
            "cloud.tif",
            ConvertOptions {
                layout: Layout::CloudOptimized,
                ..Default::default()
            },
        ),
        (
            "smaller.tif",
            ConvertOptions {
                pixel_size: Some(20.0),
                ..Default::default()
            },
        ),
    ] {
        let result = folder.path().join(name);
        convert(&source, &result, &options, &mut go_on).unwrap();
        assert_eq!(made_by(&result), None, "{name}");
    }
    let sum = folder.path().join("sum.tif");
    calculate(&[("A", &copy)], "A + 1", &sum, &ConvertOptions::default());
    assert_eq!(made_by(&sum), None);
}

#[test]
fn a_file_made_from_a_recorded_one_keeps_its_record_as_the_step_before() {
    let folder = tempfile::tempdir().unwrap();
    let copy = converted(folder.path());
    let sum = folder.path().join("sum.tif");
    calculate(&[("A", &copy)], "A + 1", &sum, &recorded());
    let made = made_by(&sum).unwrap();
    assert_eq!(made.tool, "calculate");
    assert_eq!(setting(&made, "Formula"), Some("A + 1"));
    assert_eq!(setting(&made, "A"), Some("copy.tif"));
    let before = made.read[0].made_by.as_deref().unwrap();
    assert_eq!(
        (before.tool.as_str(), before.read[0].name.as_str()),
        ("convert", "hills.tif")
    );
    assert_eq!(made.steps(), 2);
}

#[test]
fn a_cloud_optimized_file_holds_its_record_and_keeps_its_layout() {
    let folder = tempfile::tempdir().unwrap();
    let hills = folder.path().join("hills.tif");
    test_files::write(&hills, "DEFLATE");
    let raster = Raster::open(&hills).unwrap();
    let cloud = ConvertOptions {
        layout: Layout::CloudOptimized,
        ..recorded()
    };
    let computed = ConvertOptions {
        pixel_size: Some(20.0),
        ..cloud.clone()
    };
    let rounded = ConvertOptions {
        compression: Compression::Rounded { tolerance: 0.01 },
        layout: Layout::Tiles,
        ..recorded()
    };
    // Copied, computed and then copied, and rounded, which goes through a file aside too.
    for (name, options) in [
        ("copied.tif", cloud),
        ("computed.tif", computed),
        ("rounded.tif", rounded),
    ] {
        let result = folder.path().join(name);
        convert(&raster, &result, &options, &mut go_on).unwrap();
        let made = made_by(&result).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(
            (made.tool.as_str(), made.read[0].name.as_str()),
            ("convert", "hills.tif")
        );
        if options.layout == Layout::CloudOptimized {
            let layout = Dataset::open(&result)
                .unwrap()
                .metadata_item("LAYOUT", "IMAGE_STRUCTURE");
            assert_eq!(layout.as_deref(), Some("COG"), "{name}");
        }
    }
}

#[test]
fn each_tool_that_computes_records_its_own_name_and_settings() {
    let folder = tempfile::tempdir().unwrap();
    let hills = folder.path().join("hills.tif");
    test_files::write_hills(&hills, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
    let raster = Raster::open(&hills).unwrap();
    let named = [Named {
        name: "A",
        raster: &raster,
    }];
    let rows = vec![
        Row {
            from: None,
            to: Some(50.0),
            new: Some(1.0),
        },
        Row {
            from: Some(50.0),
            to: None,
            new: Some(2.0),
        },
    ];
    let table = Reclassification::new(rows, false).unwrap();
    let classes = folder.path().join("classes.tif");
    let tasks = [
        (
            "slope.tif",
            Task::Terrain {
                band: 1,
                terrain: Terrain::Slope { in_percent: true },
                over: None,
            },
            "terrain",
            "Measure",
            "slope in percent",
        ),
        (
            "bends.tif",
            Task::Terrain {
                band: 1,
                terrain: Terrain::MeanCurvature,
                over: Some(30.0),
            },
            "terrain",
            "Over a distance of",
            "30 m",
        ),
        (
            "median.tif",
            Task::Around {
                band: 1,
                statistic: Statistic::Median,
                within: 25.0,
            },
            "around",
            "Within",
            "25 m",
        ),
        (
            "spread.tif",
            Task::Around {
                band: 1,
                statistic: Statistic::Spread,
                within: 25.0,
            },
            "around",
            "Statistic",
            "spread (standard deviation)",
        ),
        (
            "classes.tif",
            Task::Reclassify { band: 1, table },
            "reclassify",
            "Other values",
            "no data",
        ),
    ];
    for (name, task, tool, said, value) in tasks {
        let result = folder.path().join(name);
        compute(&task, &named, &result, &recorded(), &mut go_on).unwrap();
        let made = made_by(&result).unwrap();
        assert_eq!(made.tool, tool);
        assert_eq!(setting(&made, "Band"), Some("1"));
        assert_eq!(setting(&made, said), Some(value), "{:?}", made.settings);
    }
    // Small patches are taken out of a file aside, which is then stored again.
    let classes = Raster::open(&classes).unwrap();
    let sieve = Task::RemovePatches {
        band: 1,
        patches: Patches {
            smallest: 4,
            with_corners: false,
        },
    };
    let named = [Named {
        name: "A",
        raster: &classes,
    }];
    let result = folder.path().join("sieved.tif");
    compute(&sieve, &named, &result, &recorded(), &mut go_on).unwrap();
    let made = made_by(&result).unwrap();
    assert_eq!(made.tool, "sieve");
    assert_eq!(setting(&made, "Smallest patch kept"), Some("4 pixels"));
    assert_eq!(made.read[0].made_by.as_ref().unwrap().tool, "reclassify");
}

#[test]
fn a_merge_records_every_file_it_read() {
    let folder = tempfile::tempdir().unwrap();
    let (west, east) = (
        folder.path().join("west.tif"),
        folder.path().join("east.tif"),
    );
    test_files::write_hills(&west, 32631, (500_000.0, 4_983_000.0), (10.0, -10.0));
    test_files::write_hills(&east, 32631, (502_000.0, 4_983_000.0), (10.0, -10.0));
    let sources = [Raster::open(&west).unwrap(), Raster::open(&east).unwrap()];
    let result = folder.path().join("both.tif");
    join(&sources, Joining::OnTop, &result, &recorded(), &mut go_on).unwrap();
    let made = made_by(&result).unwrap();
    assert_eq!(made.tool, "merge");
    let names: Vec<&str> = made.read.iter().map(|read| read.name.as_str()).collect();
    assert_eq!(names, ["west.tif", "east.tif"]);
}

#[test]
fn water_viewshed_and_flow_record_their_files() {
    let folder = tempfile::tempdir().unwrap();
    let bowl = folder.path().join("bowl.tif");
    test_files::write_surface(&bowl, (60, 60), 1.0, |x, y| {
        let (x, y) = (x as f32 - 30.0, y as f32 - 30.0);
        (x * x + y * y) * 0.01
    });
    let raster = Raster::open(&bowl).unwrap();

    let water = raster
        .water(1, (30.5, 30.5), &Filling::default(), &mut go_on)
        .unwrap();
    let depths = folder.path().join("depths.tif");
    water.write_depths(&depths, &[&bowl], false, true).unwrap();
    let made = made_by(&depths).unwrap();
    assert_eq!(
        (made.tool.as_str(), made.read[0].name.as_str()),
        ("water", "bowl.tif")
    );
    assert_eq!(setting(&made, "Level"), Some("where it spills over"));
    let unrecorded = folder.path().join("unrecorded.tif");
    water
        .write_depths(&unrecorded, &[&bowl], false, false)
        .unwrap();
    assert_eq!(made_by(&unrecorded), None);

    let viewshed = raster
        .viewshed(1, (30.5, 30.5), &Seeing::default(), &mut go_on)
        .unwrap();
    let seen = folder.path().join("seen.tif");
    viewshed
        .write(&seen, &[&bowl], false, Sighting::HeightNeeded, true)
        .unwrap();
    let made = made_by(&seen).unwrap();
    assert_eq!(made.tool, "viewshed");
    assert_eq!(
        setting(&made, "Shows"),
        Some("the height needed to be seen")
    );

    let files = FlowFiles {
        filled: Some(folder.path().join("filled.tif")),
        directions: Some(folder.path().join("directions.tif")),
        record: true,
        ..Default::default()
    };
    raster.flow(1, &files, false, &mut go_on).unwrap();
    let filled = made_by(files.filled.as_ref().unwrap()).unwrap();
    let directions = made_by(files.directions.as_ref().unwrap()).unwrap();
    assert_eq!(
        (filled.tool.as_str(), directions.tool.as_str()),
        ("flow", "flow")
    );
    assert_eq!(
        setting(&filled, "Holds"),
        Some("the heights with their hollows filled")
    );
    assert_eq!(setting(&directions, "Holds"), Some("the direction of flow"));
}

#[test]
fn saving_edits_records_them_and_saving_without_a_record_takes_the_old_one_away() {
    let folder = tempfile::tempdir().unwrap();
    let copy = converted(folder.path());
    let mut editing = Editing::new(&Raster::open(&copy).unwrap()).unwrap();
    let edit = Edit {
        spot: Spot::Pixel { column: 3, row: 4 },
        bands: Vec::new(),
        change: Change::Values(vec![5.0]),
    };
    editing.edit(&edit, &mut go_on).unwrap();
    let saved = editing.prepare_save(true, &mut go_on).unwrap();
    editing.finish_save(saved, false).unwrap();
    let made = made_by(&copy).unwrap();
    assert_eq!(made.tool, "edit");
    assert_eq!(
        setting(&made, "Edit 1"),
        Some("set to 5: the pixel in column 3, row 4")
    );
    assert_eq!(made.read[0].made_by.as_ref().unwrap().tool, "convert");

    // Only the edits since the last save, into a new file.
    let other = Edit {
        change: Change::NoData,
        ..edit
    };
    editing.edit(&other, &mut go_on).unwrap();
    let elsewhere = folder.path().join("elsewhere.tif");
    editing
        .save_as(&elsewhere, false, true, &mut go_on)
        .unwrap();
    let made = made_by(&elsewhere).unwrap();
    assert_eq!(
        setting(&made, "Edit 1"),
        Some("set to no data: the pixel in column 3, row 4")
    );
    assert_eq!(setting(&made, "Edit 2"), None);
    assert_eq!(made.read[0].made_by.as_ref().unwrap().tool, "edit");

    let saved = editing.prepare_save(false, &mut go_on).unwrap();
    editing.finish_save(saved, false).unwrap();
    assert_eq!(made_by(&copy), None);
}

#[test]
fn a_damaged_record_in_a_source_is_left_out_and_the_new_file_has_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let hills = folder.path().join("hills.tif");
    test_files::write(&hills, "DEFLATE");
    {
        let options = DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_UPDATE | GdalOpenFlags::GDAL_OF_RASTER,
            ..Default::default()
        };
        let mut dataset = Dataset::open_ex(&hills, options).unwrap();
        dataset
            .set_metadata_item("MADE_BY", "{\"program\": [", "GEOTIFFY")
            .unwrap();
    }
    assert_eq!(made_by(&hills), None);
    let sum = folder.path().join("sum.tif");
    calculate(&[("A", &hills)], "A * 2", &sum, &recorded());
    let made = made_by(&sum).unwrap();
    assert_eq!(made.read[0].name, "hills.tif");
    assert!(made.read[0].made_by.is_none());
}
