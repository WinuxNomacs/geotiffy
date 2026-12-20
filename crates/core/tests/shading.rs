//! Colours lit and darkened by the heights of another raster.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use geotiffy_core::{
    Area, Channel, Colours, ConvertOptions, Crs, Drawn, Light, Picture, PlacedRaster, Ramp, Raster,
    Rule, Shade, Style, convert, draw_map,
};
use tempfile::TempDir;
use test_files::{HEIGHT, WIDTH};

const UTM: u32 = 32631;
const CORNER: (f64, f64) = (500_000.0, 4_983_000.0);

fn hills(folder: &TempDir, name: &str, corner: (f64, f64)) -> PathBuf {
    let path = folder.path().join(name);
    test_files::write_hills(&path, UTM, corner, (10.0, -10.0));
    path
}

fn placed(path: &Path, map: &Crs) -> PlacedRaster {
    PlacedRaster::new(Raster::open(path).unwrap(), Some(map)).unwrap()
}

/// The hills in a ramp, with the light of their own slopes or without.
fn ramp(raster: &PlacedRaster, light: Option<Light>) -> Style {
    let style = Style::from(Colours::Ramp {
        channel: Channel::new(1, Rule::USUAL),
        ramp: Ramp::Batlow,
        is_reversed: false,
        light,
    });
    raster.find_ranges(&style, raster.extent()).unwrap()
}

fn draw(raster: &PlacedRaster, style: &Style, shade: Option<(&PlacedRaster, Shade)>) -> Picture {
    draw_over(raster.extent(), raster, style, shade)
}

fn draw_over(
    area: Area,
    raster: &PlacedRaster,
    style: &Style,
    shade: Option<(&PlacedRaster, Shade)>,
) -> Picture {
    let layer = Drawn::Raster {
        raster,
        style,
        opacity: 1.0,
        shade,
    };
    draw_map(&[layer], area, WIDTH, HEIGHT).unwrap().picture
}

/// The largest difference of a part of a colour, and their mean, of the pixels that both pictures show.
fn differences(one: &Picture, other: &Picture) -> (u8, f64) {
    let pairs = (one.rgba.chunks(4).zip(other.rgba.chunks(4)))
        .filter(|(one, other)| one[3] == 255 && other[3] == 255);
    let parts: Vec<u8> = pairs
        .flat_map(|(one, other)| (0..3).map(|part| one[part].abs_diff(other[part])))
        .collect();
    let sum: f64 = parts.iter().map(|it| f64::from(*it)).sum();
    (
        parts.iter().copied().max().unwrap(),
        sum / parts.len() as f64,
    )
}

#[test]
fn heights_light_the_colours_of_another_raster_as_its_own_slopes_would() {
    let folder = tempfile::tempdir().unwrap();
    let (colours, heights) = (
        hills(&folder, "colours.tif", CORNER),
        hills(&folder, "heights.tif", CORNER),
    );
    let map = Crs::from_epsg(UTM).unwrap();
    let (colours, heights) = (placed(&colours, &map), placed(&heights, &map));
    let light = Light {
        direction: 290.0,
        height: 35.0,
        exaggeration: 2.0,
        from_several_sides: false,
    };
    let plain = draw(&colours, &ramp(&colours, None), None);
    let own = draw(&colours, &ramp(&colours, Some(light)), None);
    let shaded = |strength| {
        let shade = Shade {
            band: 1,
            light,
            strength,
        };
        draw(&colours, &ramp(&colours, None), Some((&heights, shade)))
    };
    // At full strength, as the ramp with its own light: the brightness passes through a grey of 256 levels.
    let (largest, _) = differences(&shaded(1.0), &own);
    assert!(largest <= 2, "{largest}");
    assert_eq!(shaded(0.0).rgba, plain.rgba);
    // Halfway between.
    let half = shaded(0.5);
    let pairs = (half.rgba.iter()).zip(plain.rgba.iter().zip(&own.rgba));
    for (half, (plain, own)) in pairs {
        let middle = (f64::from(*plain) + f64::from(*own)) / 2.0;
        assert!(
            (f64::from(*half) - middle).abs() <= 1.5,
            "{half} {plain} {own}"
        );
    }
    assert!(differences(&half, &plain).1 > 2.0, "it is shaded at all");
}

#[test]
fn colours_beyond_the_heights_or_where_they_have_no_data_stay_as_they_are() {
    let folder = tempfile::tempdir().unwrap();
    let colours = hills(&folder, "colours.tif", CORNER);
    // Only the right half.
    let east = CORNER.0 + 10.0 * (WIDTH / 2) as f64;
    let heights = hills(&folder, "heights.tif", (east, CORNER.1));
    let map = Crs::from_epsg(UTM).unwrap();
    let (colours, heights) = (placed(&colours, &map), placed(&heights, &map));
    let style = ramp(&colours, None);
    let plain = draw(&colours, &style, None);
    let shade = Shade::new(1, Light::USUAL);
    let shaded = draw(&colours, &style, Some((&heights, shade)));
    let row = WIDTH * 4;
    for (plain, shaded) in plain.rgba.chunks(row).zip(shaded.rgba.chunks(row)) {
        // Short of the edge of the heights, where the light of the pixels beside it is smoothed in.
        let left = (WIDTH / 2 - 2) * 4;
        assert_eq!(plain[..left], shaded[..left]);
    }
    assert!(differences(&plain, &shaded).1 > 1.0);

    // Where the colours do not reach, nothing is drawn, whatever the heights there.
    let (colours, heights) = (heights, colours);
    let style = ramp(&colours, None);
    let shaded = draw_over(heights.extent(), &colours, &style, Some((&heights, shade)));
    let empty = shaded.rgba.chunks(4).filter(|it| it[3] == 0);
    assert!(empty.clone().count() >= WIDTH / 2 * HEIGHT);
    assert!(empty.into_iter().all(|it| it == [0; 4]));
}

#[test]
fn heights_in_another_coordinate_system_shade_the_same_places() {
    let folder = tempfile::tempdir().unwrap();
    let colours = hills(&folder, "colours.tif", CORNER);
    let heights = hills(&folder, "heights.tif", CORNER);
    let mercator = folder.path().join("mercator.tif");
    let options = ConvertOptions {
        crs: Some(Crs::from_epsg(3857).unwrap()),
        ..Default::default()
    };
    let source = Raster::open(&heights).unwrap();
    convert(&source, &mercator, &options, &mut |_| {
        ControlFlow::Continue(())
    })
    .unwrap();
    let map = Crs::from_epsg(UTM).unwrap();
    let colours = placed(&colours, &map);
    let style = ramp(&colours, None);
    let shade = Shade::new(1, Light::USUAL);
    let draw_with = |path: &Path| draw(&colours, &style, Some((&placed(path, &map), shade)));
    let (same, warped) = (draw_with(&heights), draw_with(&mercator));
    // Bent twice, and measured on the slopes of another grid.
    let (_, mean) = differences(&same, &warped);
    assert!(mean < 3.0, "{mean}");
}

#[test]
fn shading_that_cannot_be_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let path = hills(&folder, "hills.tif", CORNER);
    let map = Crs::from_epsg(UTM).unwrap();
    let raster = placed(&path, &map);
    let style = ramp(&raster, None);
    let area: Area = raster.extent();
    for shade in [
        Shade::new(2, Light::USUAL),
        Shade::new(0, Light::USUAL),
        Shade {
            strength: 1.5,
            ..Shade::new(1, Light::USUAL)
        },
        Shade {
            strength: f64::NAN,
            ..Shade::new(1, Light::USUAL)
        },
        Shade::new(
            1,
            Light {
                height: 0.0,
                ..Light::USUAL
            },
        ),
    ] {
        let layer = Drawn::Raster {
            raster: &raster,
            style: &style,
            opacity: 1.0,
            shade: Some((&raster, shade)),
        };
        assert!(draw_map(&[layer], area, 10, 10).is_err(), "{shade:?}");
    }
}
