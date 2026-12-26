use std::path::{Path, PathBuf};

use geotiffy_core::{
    Channel, Classes, ColourBy, Colours, LegendKey, Light, PointShape, Quantity, Ramp, Raster,
    Rule, Split, Style, Symbol, UniqueValues, VectorStyle, raster_key, vector_key,
};
use tempfile::TempDir;

fn file(write: impl FnOnce(&Path)) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("sample.tif");
    write(&path);
    (folder, path)
}

fn heights() -> (TempDir, Raster) {
    let (folder, path) = file(|path| test_files::write(path, "NONE"));
    (folder, Raster::open(path).unwrap())
}

#[test]
fn a_ramp_has_its_colours_after_the_finish_from_low_to_high_and_the_ends_of_its_range() {
    let (_folder, raster) = heights();
    let colours = Colours::Ramp {
        channel: Channel::new(1, Rule::Extremes),
        ramp: Ramp::Viridis,
        is_reversed: true,
        light: None,
    };
    let mut style = raster.find_ranges(&Style::from(colours)).unwrap();
    style.finish.brightness = 100.0;
    let Some(LegendKey::Ramp { colours, ends }) = raster_key(raster.info(), &style) else {
        panic!("{:?}", raster_key(raster.info(), &style));
    };
    assert_eq!(colours.len(), 256);
    // As bright as can be: white, whatever the ramp.
    assert!(colours.iter().all(|colour| *colour == [255, 255, 255, 255]));
    style.finish.brightness = 0.0;
    let Some(LegendKey::Ramp { colours, .. }) = raster_key(raster.info(), &style) else {
        panic!();
    };
    let [red, green, blue] = Ramp::Viridis.colours()[255];
    assert_eq!(
        colours[0],
        [red, green, blue, 255],
        "reversed: the last colour first"
    );
    let Colours::Ramp { channel, .. } = &style.colours else {
        panic!()
    };
    let range = channel.range.unwrap();
    let texts = geotiffy_core::range_texts(&range);
    assert_eq!(ends, Some((texts[0].clone(), texts[1].clone())));
}

#[test]
fn classes_are_named_by_their_names_or_else_by_what_their_values_lie_between() {
    let (_folder, raster) = heights();
    let channel = Channel::new(1, Rule::Extremes);
    let classes = Colours::Classes(Classes::new(channel, Split::EqualSteps, 3, Ramp::Viridis));
    let mut style = raster.find_ranges(&Style::from(classes)).unwrap();
    let Colours::Classes(classes) = &mut style.colours else {
        panic!()
    };
    classes.classes_mut()[1].name = " Middle ".into();
    let names = geotiffy_core::class_names(classes, (1.0, 0.0));
    let colours: Vec<[u8; 4]> = classes.classes().iter().map(|class| class.colour).collect();
    let Some(LegendKey::Swatches {
        entries,
        count,
        one,
        many,
    }) = raster_key(raster.info(), &style)
    else {
        panic!();
    };
    assert_eq!((count, one, many), (3, "class", "classes"));
    let texts: Vec<&str> = entries.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(texts, [names[0].as_str(), "Middle", names[2].as_str()]);
    assert!(names[0].starts_with("below "), "{names:?}");
    let found: Vec<[u8; 4]> = entries.iter().map(|(colour, _)| *colour).collect();
    assert_eq!(found, colours);
}

#[test]
fn bands_and_relief_are_said_in_words() {
    let (_folder, raster) = heights();
    let bands = Colours::Bands([1, 2, 3].map(|band| Channel::new(band, Rule::AsStored)));
    let said = raster_key(raster.info(), &Style::from(bands));
    let words = "Bands 1, 2 and 3 as red, green and blue";
    assert_eq!(said, Some(LegendKey::Note(words.into())));
    let light = Light::USUAL;
    let relief = Colours::Relief { band: 1, light };
    let said = raster_key(raster.info(), &Style::from(relief));
    let words = "Relief, with light from 315°";
    assert_eq!(said, Some(LegendKey::Note(words.into())));
}

#[test]
fn a_palette_lists_the_values_found_with_their_colours_and_none_without_a_palette() {
    let (_folder, path) = file(test_files::write_classes);
    let raster = Raster::open(&path).unwrap();
    let style = raster.first_style().unwrap();
    let key = raster_key(raster.info(), &style);
    let entries = vec![
        ([0, 90, 200, 255], "10".to_owned()),
        ([60, 160, 60, 255], "90".to_owned()),
    ];
    assert_eq!(key, Some(LegendKey::Palette { entries, count: 2 }));
    let (_folder, raster) = heights();
    let style = Style::from(Colours::Palette {
        band: 1,
        found: vec![1],
    });
    assert_eq!(raster_key(raster.info(), &style), None);
}

#[test]
fn unique_values_are_written_with_the_digits_their_band_holds() {
    let (_folder, path) = file(|path| test_files::write_pixel(path, 1, 0.1_f32));
    let raster = Raster::open(&path).unwrap();
    let style = Style::from(Colours::Values(UniqueValues::new(1)));
    let style = raster.find_ranges(&style).unwrap();
    let Colours::Values(values) = &style.colours else {
        panic!()
    };
    let Some(LegendKey::Swatches { entries, count, .. }) = raster_key(raster.info(), &style) else {
        panic!();
    };
    // A band of 32-bit numbers, which hold 0.1 as 0.100000001490116.
    let colour = values.values()[0].colour;
    assert_eq!((entries, count), (vec![(colour, "0.1".to_owned())], 1));
}

#[test]
fn a_vector_key_says_what_it_is_by_and_draws_its_swatches_as_the_features_look() {
    let mut style = VectorStyle::nth(0);
    style.shape = PointShape::Diamond;
    let one = vector_key(&style, [3, 0, 0]);
    let [red, green, blue] = style.colour;
    assert_eq!(one.key, LegendKey::One([red, green, blue, 255]));
    assert_eq!(
        (one.by, one.symbol),
        (None, Symbol::Point(PointShape::Diamond))
    );
    assert_eq!(vector_key(&style, [3, 2, 0]).symbol, Symbol::Line);
    assert_eq!(vector_key(&style, [3, 2, 1]).symbol, Symbol::Area);
    style.colours = ColourBy::Classes {
        of: Quantity::Column("depth".into()),
        ramp: Ramp::Viridis,
        is_reversed: false,
        split: Split::EqualSteps,
        limits: vec![10.0, 20.0],
    };
    let classes = vector_key(&style, [0, 0, 4]);
    assert_eq!(classes.by.as_deref(), Some("By depth"));
    let LegendKey::Swatches { entries, count, .. } = classes.key else {
        panic!("{:?}", classes.key)
    };
    let texts: Vec<&str> = entries.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(texts, ["Below 10", "10 to 20", "20 and more"]);
    assert_eq!(count, 3);
    style.colours = ColourBy::File;
    let file = vector_key(&style, [1, 0, 0]);
    assert_eq!(file.key, LegendKey::Note("As the file says".into()));
}
