//! Indices in the tool "Calculate": the bands that play their parts, the formula that they make, and the colours of the result.

use std::collections::BTreeMap;

use geotiffy_core::{Part, Ramp};
use test_files::{Spectral, reflectance};

use super::*;

/// A drone's file of five bands, each found by another sign: blue and near infrared by their role, green and red edge by their
/// wavelength, and red by its name.
fn drone() -> (TempDir, PathBuf) {
    let band = |role, wavelength, name| Spectral {
        role,
        wavelength,
        name,
    };
    let bands = [
        band(Some(5), None, None),
        band(None, Some(0.56), None),
        band(None, None, Some("Red")),
        band(None, Some(0.717), None),
        band(Some(20), None, None),
    ];
    let (folder, _) = file(|_| {});
    let path = folder.path().join("drone.tif");
    test_files::write_spectral(&path, &bands);
    (folder, path)
}

/// A file of one band, which its name may say the part of.
fn single(folder: &TempDir, name: &str) -> PathBuf {
    let path = folder.path().join(format!("{name}.tif"));
    test_files::write_spectral(&path, &[Spectral::default()]);
    path
}

/// Opens the tool "Calculate" for a layer, also when the panel "Analyse" is open already.
fn calculate(window: &mut Window, layer: &str) {
    click(window, &format!("More for {layer}"));
    (window.get_by_role_and_label(egui::Role::Button, "Analyse")).click();
    window.run_steps(4);
    wait(window, "the panel", is_quiet);
    choose(window, "Tool:", "Calculate");
}

fn formula(window: &mut Window) -> String {
    app(window).analysing.computing.formula().to_owned()
}

/// What a list shows as chosen, if it is there.
fn chosen(window: &Window, list: &str) -> Option<String> {
    let list = window.query_by_role_and_label(egui::Role::ComboBox, list)?;
    list.accesskit_node().value().map(|it| it.to_string())
}

/// Types a formula in place of the one in the field.
fn type_formula(window: &mut Window, text: &str) {
    (window.get_by_role(egui::Role::MultilineTextInput)).focus();
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    (window.get_by_role(egui::Role::MultilineTextInput)).type_text(text);
    window.run_steps(2);
    wait(window, "what will be made", is_quiet);
}

fn ramp_of(style: &Style) -> (Ramp, bool, usize) {
    match &style.colours {
        Colours::Ramp {
            channel,
            ramp,
            is_reversed,
            ..
        } => (*ramp, *is_reversed, channel.band),
        other => panic!("{other:?}"),
    }
}

/// The NDVI of the pixels of [`drone`], from the values that it stores.
fn ndvi_of_drone() -> Vec<f64> {
    let mut all = Vec::new();
    for y in 0..test_files::HEIGHT {
        for x in 0..test_files::WIDTH {
            let (n, r) = (reflectance(5, x, y) as f64, reflectance(3, x, y) as f64);
            all.push((n - r) / (n + r));
        }
    }
    all
}

fn alike(one: &[f64], other: &[f64]) -> bool {
    one.len() == other.len()
        && (one.iter().zip(other)).all(|(one, other)| (one - other).abs() < 1e-5)
}

#[test]
fn an_index_finds_its_bands_and_its_result_is_drawn_in_colours_that_suit_it() {
    let (folder, path) = drone();
    let mut window = open(&[&path]);
    calculate(&mut window, "drone");
    choose(&mut window, "Index:", "NDVI");
    let ndvi = r#"("drone@5" - "drone@3") / ("drone@5" + "drone@3")"#;
    assert_eq!(formula(&mut window), ndvi);
    assert_eq!(
        chosen(&window, "Red:").as_deref(),
        Some("drone, band 3: Red")
    );
    choose(&mut window, "Index:", "NDWI");
    let ndwi = r#"("drone@2" - "drone@5") / ("drone@2" + "drone@5")"#;
    assert_eq!(formula(&mut window), ndwi);

    // A live layer, named after the index, in its colours.
    choose(&mut window, "Index:", "NDVI");
    choose(&mut window, "Result:", "A layer on the map");
    click(&mut window, "Add to the map");
    wait(&mut window, "the live layer", is_quiet);
    assert_eq!(layers(&mut window), ["NDVI", "drone"]);
    assert_eq!(ramp_of(&style(&mut window, 0)), (Ramp::Bamako, true, 1));
    let app = app(&mut window);
    let (_in_use, raster) = app.shown[&app.map.layers()[0].id()].file.open().unwrap();
    let whole = geotiffy_core::Window {
        x: 0,
        y: 0,
        width: test_files::WIDTH,
        height: test_files::HEIGHT,
    };
    let live = raster.read(1, whole, whole.width, whole.height).unwrap();
    assert!(alike(&live, &ndvi_of_drone()));

    // A file too, which the formula of NDWI is written to.
    calculate(&mut window, "drone");
    choose(&mut window, "Index:", "NDWI");
    choose(&mut window, "Result:", "A file");
    let written = folder.path().join("water.tif");
    make(&mut window, Maker::Analysis, &written);
    assert_eq!(layers(&mut window), ["water", "NDVI", "drone"]);
    assert_eq!(ramp_of(&style(&mut window, 0)), (Ramp::Broc, true, 1));
    // The other files that it writes open as they would.
    choose(&mut window, "Index:", "A formula");
    type_formula(&mut window, r#""drone@1" + 1"#);
    let other = folder.path().join("other.tif");
    make(&mut window, Maker::Analysis, &other);
    assert_eq!(ramp_of(&style(&mut window, 0)), (Ramp::Grey, false, 1));
    choose(&mut window, "Index:", "NDWI");
    choose(&mut window, "Tool:", "Terrain");
    let slope = folder.path().join("slope.tif");
    make(&mut window, Maker::Analysis, &slope);
    assert_eq!(layers(&mut window)[0], "slope");
    assert_ne!(ramp_of(&style(&mut window, 0)).0, Ramp::Broc);
}

#[test]
fn the_factor_of_reflectance_goes_into_the_indices_that_need_it() {
    let (_folder, path) = drone();
    let mut window = open(&[&path]);
    calculate(&mut window, "drone");
    choose(&mut window, "Index:", "SAVI");
    let savi = r#"1.5 * ("drone@5" - "drone@3") / ("drone@5" + "drone@3" + 0.5)"#;
    assert_eq!(formula(&mut window), savi);
    write_in(&mut window, "Reflectance is the value times:", "0.0001");
    let factored = r#"1.5 * (("drone@5" * 0.0001) - ("drone@3" * 0.0001)) / (("drone@5" * 0.0001) + ("drone@3" * 0.0001) + 0.5)"#;
    assert_eq!(formula(&mut window), factored);
    write_in(&mut window, "Reflectance is the value times:", "none");
    window.get_by_label("The factor of reflectance has to be a number above 0.");
    assert_eq!(formula(&mut window), "");
    assert!(!is_enabled(&window, "Write to a file"));
}

#[test]
fn whole_numbers_are_taken_for_reflectance_only_with_a_factor() {
    let (_folder, path) = file(test_files::write_satellite);
    let mut window = open(&[&path]);
    calculate(&mut window, "map");
    choose(&mut window, "Index:", "EVI");
    let whole =
        "holds whole numbers, which are seldom reflectance: give the factor that makes them so.";
    window.get_by_label_contains(whole);
    write_in(&mut window, "Reflectance is the value times:", "0.0001");
    assert!(window.query_by_label_contains(whole).is_none());
    assert!(formula(&mut window).contains(r#"("map@1" * 0.0001)"#));
    // Others take the values as they are.
    choose(&mut window, "Index:", "NDVI");
    assert!(window.query_by_label_contains(whole).is_none());
}

#[test]
fn a_band_chosen_for_a_part_is_kept_in_the_style_of_its_layer_and_no_other_band_plays_it() {
    let (folder, _) = file(|_| {});
    let red = single(&folder, "red");
    let other = single(&folder, "other");
    let mut window = open(&[&red, &other]);
    calculate(&mut window, "red");
    choose(&mut window, "Index:", "NDVI");
    window.get_by_label("No band says that it is near infrared: choose one.");
    assert_eq!(formula(&mut window), "");
    assert!(!is_enabled(&window, "Write to a file"));

    choose(&mut window, "Near infrared:", "other");
    let kept = BTreeMap::from([(Part::NearInfrared, 1)]);
    assert_eq!(layers(&mut window), ["other", "red"]);
    assert_eq!(style(&mut window, 0).parts, kept);
    let ndvi = r#"("other@1" - "red@1") / ("other@1" + "red@1")"#;
    assert_eq!(formula(&mut window), ndvi);
    // Kept while the look changes.
    choose(&mut window, "Index:", "A formula");
    click(&mut window, "More for other");
    click(&mut window, "Style");
    choose(&mut window, "Colours:", "batlow");
    assert_eq!(style(&mut window, 0).parts, kept);

    // Red as near infrared is red no more, and the other band is near infrared no more.
    calculate(&mut window, "red");
    choose(&mut window, "Index:", "NDVI");
    choose(&mut window, "Near infrared:", "red");
    assert!(style(&mut window, 0).parts.is_empty());
    assert_eq!(style(&mut window, 1).parts, kept);
    window.get_by_label("No band says that it is red: choose one.");
    // A style copied to another layer takes no parts with it, and leaves those of that layer.
    for (from, to) in [("red", "other"), ("other", "red")] {
        click(&mut window, &format!("More for {from}"));
        (window.get_by_role_and_label(egui::Role::Button, "Style")).click();
        window.run_steps(4);
        // Its histograms are counted first, which moves what lies below them. And a missed click leaves the panel on the other layer.
        wait(&mut window, "the panel", is_quiet);
        assert_eq!(chosen(&window, "Layer:").as_deref(), Some(from));
        click(&mut window, "Copy to");
        (window.get_by_role_and_label(egui::Role::Button, to)).click();
        window.run_steps(4);
        wait(&mut window, "the style", is_quiet);
        assert!(style(&mut window, 0).parts.is_empty());
        assert_eq!(style(&mut window, 1).parts, kept);
    }
    calculate(&mut window, "red");

    // A band plays one part at a time.
    choose(&mut window, "Red:", "other");
    assert_eq!(
        style(&mut window, 0).parts,
        BTreeMap::from([(Part::Red, 1)])
    );
    choose(&mut window, "Near infrared:", "other");
    assert_eq!(style(&mut window, 0).parts, kept);
    assert!(style(&mut window, 1).parts.is_empty());

    // Changed by hand, the formula is one of its own.
    let doubled = r#"("red@1" - "other@1") * 2"#;
    type_formula(&mut window, doubled);
    assert_eq!(chosen(&window, "Index:").as_deref(), Some("A formula"));
    assert_eq!(formula(&mut window), doubled);
    assert_eq!(chosen(&window, "Red:"), None);
}
