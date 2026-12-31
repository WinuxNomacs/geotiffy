//! What heights count from, in the window: the tool "Convert heights" for surfaces and points, and what the tools and jobs that
//! compare heights say when two files count from different things.

use std::sync::Arc;

use eframe::egui::{self, Ui};
use geotiffy_core::{
    ConvertedHeights, Crs, Features, HeightMismatch, HeightModel, HeightsFrom, HeightsIn, Holds,
    LayerId, ModelFolder,
};

use crate::output::bytes_text;

use super::layers::{Action, note, warning};
use super::making::{Around, Making, Recipe};
use super::shaping::{self, FeatureLayer};
use super::sources::{Candidate, Pick, Source};
use super::styling::choice;

/// From what heights count from to what they are to count from.
pub type Way = (HeightsFrom, HeightsFrom);

/// The button of the tools and jobs that compare heights.
pub const CONVERT: &str = "Convert the heights";
pub const LEAVE: &str = "Leave them as they are";

/// The units that heights of points can be in: what the engine calls it, and its name.
const UNITS: [(&str, &str); 3] = [
    ("m", "metres"),
    ("ft", "feet"),
    ("US survey foot", "US survey feet"),
];

/// The folder with the downloaded models. The tests have none, so that they find the same everywhere and download nothing.
pub fn models() -> ModelFolder {
    match cfg!(test) {
        true => ModelFolder::default(),
        false => ModelFolder::usual(),
    }
}

/// What heights can count from at a place in degrees, each with what it is called in the lists. Without a place there are none.
pub fn all_at(place: Option<(f64, f64)>) -> Vec<(HeightsFrom, String)> {
    let Some((longitude, latitude)) = place else {
        return Vec::new();
    };
    let models = HeightModel::at(longitude, latitude).map(|model| {
        let heights = HeightsFrom::Model(model);
        (heights, format!("{heights}: {}", model.area))
    });
    let ellipsoid = (HeightsFrom::Ellipsoid, "Above the ellipsoid".to_owned());
    std::iter::once(ellipsoid).chain(models).collect()
}

/// "The ground counts from:", for a surface whose file does not say it. Returns what the user picks.
pub fn choose_ground(
    ui: &mut Ui,
    place: Option<(f64, f64)>,
    said: Option<HeightsFrom>,
) -> Option<HeightsFrom> {
    let label = ui.label("The ground counts from:");
    let mut picked = None;
    let hint = "What the heights of this layer count from. Its file does not say it: ask who made it, since a wrong choice \
                moves what flies over it up or down";
    egui::ComboBox::from_id_salt("what the ground counts from")
        .selected_text(said.map_or("choose".to_owned(), |it| it.to_string()))
        .width(160.0)
        .truncate()
        .show_ui(ui, |ui| {
            for (heights, name) in all_at(place) {
                if ui.selectable_label(said == Some(heights), name).clicked() {
                    picked = Some(heights);
                }
            }
        })
        .response
        .labelled_by(label.id)
        .on_hover_text(hint);
    picked
}

/// A button that gets the models that are missing, or that they are on their way. Returns whether it was clicked.
pub fn download_button(ui: &mut Ui, missing: &[&HeightModel], is_fetching: bool) -> bool {
    if is_fetching {
        ui.spinner();
        ui.label("Downloading the model of the sea");
        return false;
    }
    let button = ui.button(match missing.len() {
        1 => "Download the model",
        _ => "Download the models",
    });
    button.on_hover_text(download_text(missing)).clicked()
}

/// What the user is told before models are downloaded.
pub fn download_text(missing: &[&HeightModel]) -> String {
    let named = missing
        .iter()
        .map(|it| format!("{} ({})", it.name, bytes_text(it.bytes())));
    let (them, are, they) = match missing.len() {
        1 => ("it", "is", "it is"),
        _ => ("them", "are", "they are"),
    };
    format!(
        "{} {are} not on this computer yet. Converting downloads {them} once from {}, which then sees that {they} asked for, and \
         keeps {them}.",
        named.collect::<Vec<_>>().join(" and "),
        models().server()
    )
}

/// What came of a conversion. `place` is what has a height, such as "pixel".
pub fn converted_text((from, to): Way, made: &ConvertedHeights, place: &str) -> String {
    let unit = made.unit.as_deref().unwrap_or("m");
    let (least, mean, most) = made.added;
    let mut text = format!(
        "The heights were converted from {from} to {to}: {mean:+.3} {unit} on average, from {least:+.3} to {most:+.3}."
    );
    match made.outside {
        0 => {}
        1 => text += &format!(" 1 {place} lies outside the model, and has no height now."),
        many => {
            text += &format!(" {many} {place}s lie outside the model, and have no height now.");
        }
    }
    for told in &made.notes {
        text += &format!(" {}", super::table::sentence(told));
    }
    text
}

/// Two layers whose heights count from different things, with what the conversion needs.
#[derive(Debug, Clone)]
pub struct Mismatched {
    found: HeightMismatch,
    missing: Vec<&'static HeightModel>,
}

impl Mismatched {
    /// The heights of `one` are those that would be converted.
    pub fn between(one: &Crs, other: &Crs, place: Option<(f64, f64)>) -> Option<Mismatched> {
        let found = HeightMismatch::between(one, other, place)?;
        Some(Mismatched {
            missing: found.missing(&models()),
            found,
        })
    }

    pub fn way(&self) -> Option<Way> {
        self.found.way.clone().ok()
    }

    /// What is the matter, and what the conversion takes.
    pub fn show(&self, ui: &mut Ui, one: &str, other: &str) {
        warning(ui, &self.found.text(one, other));
        match &self.found.way {
            Err(problem) => note(ui, &format!("They cannot be converted: {problem}.")),
            Ok(_) if !self.missing.is_empty() => note(ui, &download_text(&self.missing)),
            Ok(_) => {}
        }
    }

    pub fn recipe(&self, band: usize) -> Option<Recipe> {
        let (from, to) = self.way()?;
        Some(Recipe::Heights {
            band,
            way: (from, to),
            downloads: !self.missing.is_empty(),
        })
    }
}

/// Whether two rasters match, looked up once for each pair since the models have to be asked.
#[derive(Default)]
pub struct Matching {
    known: Option<(Source, Source, Option<Mismatched>)>,
}

impl Matching {
    /// Says it, where the heights cannot be converted on the way.
    pub fn warn(&mut self, ui: &mut Ui, one: &Candidate, other: &Candidate) {
        if let Some(mismatched) = self.of(one, other) {
            warning(ui, &mismatched.found.text(one.name, other.name));
            note(
                ui,
                "\"Convert heights\" in the list of tools brings one of them to what the other counts from.",
            );
        }
    }

    pub fn of(&mut self, one: &Candidate, other: &Candidate) -> Option<&Mismatched> {
        let is_known = |(known_one, known_other, _): &(Source, Source, _)| {
            (known_one, known_other) == (&one.source, &other.source)
        };
        if !self.known.as_ref().is_some_and(is_known) {
            let systems = one.info.crs.as_ref().zip(other.info.crs.as_ref());
            let found = systems
                .and_then(|(own, others)| Mismatched::between(own, others, one.info.middle()));
            self.known = Some((one.source.clone(), other.source.clone(), found));
        }
        self.known.as_ref()?.2.as_ref()
    }
}

/// A layer that the tool takes.
enum Measured<'a, 'b, 'c> {
    Raster(&'a Candidate<'b>),
    Features(&'a FeatureLayer<'c>),
}

impl Measured<'_, '_, '_> {
    fn layer(&self) -> LayerId {
        match self {
            Measured::Raster(raster) => raster.layer(),
            Measured::Features(chosen) => chosen.layer,
        }
    }

    fn name(&self) -> &str {
        match self {
            Measured::Raster(raster) => raster.name,
            Measured::Features(chosen) => &chosen.name,
        }
    }

    fn crs(&self) -> Option<&Crs> {
        match self {
            Measured::Raster(raster) => raster.info.crs.as_ref(),
            Measured::Features(chosen) => {
                (chosen.features.info().crs.as_ref()).or(chosen.system.as_ref())
            }
        }
    }
}

/// What a layer says of its heights, and what they can be converted to where it lies.
struct Known {
    layer: LayerId,
    crs: Option<Crs>,
    /// What its heights are called.
    named: Option<String>,
    /// The same for the engine, or why it is of no use.
    from: Option<Result<HeightsFrom, String>>,
    /// Those for its place, each with what it is called in the lists. Without a place there are none.
    all: Vec<(HeightsFrom, String)>,
    height_unit: &'static str,
}

impl Known {
    fn of(measured: &Measured) -> Known {
        let crs = measured.crs();
        let (place, height_unit) = match measured {
            Measured::Raster(raster) => (raster.info.middle(), "m"),
            Measured::Features(chosen) => {
                let features = shaping::assuming(chosen.features.clone(), chosen.system.clone());
                (features.middle_in_degrees(), features.height_unit())
            }
        };
        let from = crs
            .zip(place)
            .and_then(|(crs, place)| HeightsFrom::named(crs, place));
        Known {
            layer: measured.layer(),
            crs: crs.cloned(),
            named: crs.and_then(Crs::heights),
            from: from.map(|from| from.map_err(|error| error.to_string())),
            all: all_at(place),
            height_unit,
        }
    }

    fn label(&self, heights: Option<HeightsFrom>) -> &str {
        let found = self.all.iter().find(|it| Some(it.0) == heights);
        found.map_or("choose", |it| it.1.as_str())
    }
}

/// The tool "Convert heights".
#[derive(Default)]
pub struct Counting {
    pub layer: Option<LayerId>,
    band: Pick,
    known: Option<Known>,
    /// What the user chose, for the layer that is known.
    from: Option<HeightsFrom>,
    to: Option<HeightsFrom>,
    /// The column that the features have their heights in, by its name. Without one, their shapes.
    column: Option<String>,
    unit: Option<&'static str>,
    /// The models to download for a way, as they were when nothing or something was being written.
    missing: Option<(Way, bool, Vec<&'static HeightModel>)>,
    /// What the button "Make a new file" makes, while it is shown.
    #[cfg(test)]
    pub offered: Option<(LayerId, shaping::Recipe)>,
}

impl Counting {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        (rasters, layers): (&[Candidate], &[FeatureLayer]),
        making: &mut Making,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let find = |layer: Option<LayerId>| {
            let raster = rasters.iter().find(|it| Some(it.layer()) == layer);
            let features = layers.iter().find(|it| Some(it.layer) == layer);
            (raster.map(Measured::Raster)).or(features.map(Measured::Features))
        };
        let first = (rasters
            .iter()
            .find(|it| it.is_ground)
            .or(rasters.first())
            .map(Measured::Raster))
        .or(layers.first().map(Measured::Features));
        let Some(measured) = find(self.layer).or(first) else {
            making.rest();
            return;
        };
        self.layer = Some(measured.layer());
        choice(ui, "Layer:", measured.name(), |ui| {
            for raster in rasters {
                ui.selectable_value(&mut self.layer, Some(raster.layer()), raster.name);
            }
            for chosen in layers {
                ui.selectable_value(&mut self.layer, Some(chosen.layer), &chosen.name);
            }
        });
        note(
            ui,
            "Counts heights from something else, in a new file: from the ellipsoid, as satellite receivers give them, to the sea as a model of it has it, or back.",
        );
        let is_new =
            |known: &Known| known.layer != measured.layer() || known.crs.as_ref() != measured.crs();
        if self.known.as_ref().is_none_or(is_new) {
            self.known = Some(Known::of(&measured));
            (self.from, self.to) = (None, None);
            (self.column, self.unit) = (None, None);
        }
        match &measured {
            Measured::Raster(raster) => self.band.choose_band(ui, "Band:", raster),
            Measured::Features(chosen) => self.show_held(ui, &chosen.features),
        }
        let Some(known) = &self.known else {
            return;
        };
        if known.all.is_empty() {
            making.rest();
            warning(
                ui,
                "The layer does not say where it lies, so nobody can tell how far the sea is from the ellipsoid there.",
            );
            return;
        }
        // Nothing says what a column counts from.
        let named = known.named.as_ref().filter(|_| self.column.is_none());
        let from = match (named, &known.from) {
            (Some(named), Some(Ok(from))) => {
                note(ui, &format!("The file names its heights: {named}."));
                Some(*from)
            }
            (Some(_), Some(Err(problem))) => {
                warning(ui, &super::table::sentence(problem));
                None
            }
            _ => {
                note(
                    ui,
                    "Nothing says what these heights count from: ask who made the survey, since a wrong choice moves everything up or down.",
                );
                None
            }
        };
        let from = self.from.or(from);
        for (label, now, chosen) in [
            ("They count from:", from, &mut self.from),
            ("Convert to:", self.to, &mut self.to),
        ] {
            choice(ui, label, known.label(now), |ui| {
                for (heights, name) in &known.all {
                    if ui.selectable_label(now == Some(*heights), name).clicked() {
                        *chosen = Some(*heights);
                    }
                }
            });
        }
        if let Some(HeightsFrom::Model(model)) = self.to {
            note(ui, &about_model(model));
        }
        let way = match from.zip(self.to) {
            None => Err("Choose what the heights count from, and what they are to count from."),
            Some((from, to)) if from == to => Err("The heights count from that already."),
            Some(way) => Ok(way),
        };
        let is_writing = making.writing.is_some();
        let missing = match way {
            Ok(way) => {
                let is_known = |it: &(Way, bool, _)| (it.0, it.1) == (way, is_writing);
                if !self.missing.as_ref().is_some_and(is_known) {
                    let missing = [way.0, way.1].into_iter();
                    let missing = missing.filter_map(|it| it.missing(&models())).collect();
                    self.missing = Some((way, is_writing, missing));
                }
                self.missing.as_ref().map_or(&[][..], |it| &it.2)
            }
            Err(_) => &[],
        };
        let downloads = !missing.is_empty();
        if downloads {
            note(ui, &download_text(missing));
        }
        match measured {
            Measured::Raster(raster) => {
                ui.separator();
                making.begin(("heights", Some(raster.layer())), 0);
                making.show_storage(ui);
                ui.separator();
                match way {
                    Ok(way) => {
                        let band = self.band.band(raster);
                        let recipe = Recipe::Heights {
                            band,
                            way,
                            downloads,
                        };
                        making.ask(recipe, vec![raster.source.clone()], around);
                    }
                    Err(missing) => {
                        making.rest();
                        note(ui, missing);
                    }
                }
                let button = match downloads {
                    true => "Download and write to a file",
                    false => "Write to a file",
                };
                let hint = "Writes a new file and adds it to the map. The layer stays as it is";
                making.show_end(ui, button, hint, actions);
            }
            Measured::Features(chosen) => {
                making.rest();
                ui.separator();
                let way = match way {
                    Ok(way) => way,
                    Err(missing) => return note(ui, missing),
                };
                let recipe = shaping::Recipe::Heights {
                    held: self.held(&chosen.features),
                    way,
                    unit: self.unit.unwrap_or(known.height_unit),
                    downloads,
                };
                let button = match downloads {
                    true => "Download and make a new file",
                    false => "Make a new file",
                };
                #[cfg(test)]
                {
                    self.offered = Some((chosen.layer, recipe.clone()));
                }
                if ui.button(button).clicked() {
                    actions.push(Action::MakeShapes(chosen.layer, recipe, false));
                }
            }
        }
    }

    /// Where the features have their heights, and what these are measured in.
    fn show_held(&mut self, ui: &mut Ui, features: &Arc<Features>) {
        let columns = &features.info().columns;
        let has_heights = features.has_heights().0;
        let numbers = || columns.iter().filter(|it| it.holds != Holds::Text);
        let is_there = |name: &String| numbers().any(|it| it.name == *name);
        self.column.take_if(|name| !is_there(name));
        if self.column.is_none() && !has_heights {
            self.column = numbers().next().map(|it| it.name.clone());
        }
        let in_shapes = "The shapes";
        let chosen = self.column.as_deref().unwrap_or(in_shapes).to_owned();
        choice(ui, "Heights in:", &chosen, |ui| {
            if has_heights {
                ui.selectable_value(&mut self.column, None, in_shapes);
            }
            for column in numbers() {
                let name = format!("The column {}", column.name);
                ui.selectable_value(&mut self.column, Some(column.name.clone()), name);
            }
        });
        let usual = self.known.as_ref().map_or("m", |it| it.height_unit);
        let unit = self.unit.unwrap_or(usual);
        let name = UNITS.iter().find(|it| it.0 == unit).map_or(unit, |it| it.1);
        choice(ui, "Measured in:", name, |ui| {
            for (unit, name) in UNITS {
                ui.selectable_value(&mut self.unit, Some(unit), name);
            }
        });
    }

    fn held(&self, features: &Features) -> HeightsIn {
        let columns = &features.info().columns;
        let column = self.column.as_ref();
        column
            .and_then(|name| columns.iter().position(|it| it.name == *name))
            .map_or(HeightsIn::Shapes, HeightsIn::Column)
    }
}

/// Where a model is for, how good it is, and whose it is.
fn about_model(model: &HeightModel) -> String {
    let accuracy = match model.accuracy {
        Some(metres) => format!(", good to about {metres} m"),
        None => String::new(),
    };
    format!(
        "{} is for this area: {}{accuracy}. It is by {}.",
        model.name, model.area, model.owner
    )
}
