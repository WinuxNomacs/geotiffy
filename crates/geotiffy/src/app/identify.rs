//! The values of the layers at a place on the map.

use std::sync::Arc;

use eframe::egui::{self, Color32, Painter, Rect, Stroke, Ui};
use geotiffy_core::{
    BandValue, Crs, Entry, Features, LayerData, LayerId, Map, Number, Pixel, PlacedFeatures,
    PlacedRaster, Reach, ShapeKind, convert_points,
};

use super::files::LayerFile;
use super::jobs::Job;
use super::layers::warning;
use super::status::{degrees_text, number_text, place_text};
use super::view::Placing;

/// A layer to be asked.
pub struct Asked {
    pub layer: LayerId,
    pub file: LayerFile,
}

pub type Answer = (LayerId, Result<Option<Pixel>, String>);

/// What the rasters hold, and the features by layer.
type Answers = (Vec<Answer>, Vec<FoundIn>);

/// A vector layer to be asked.
pub struct AskedFeatures {
    pub layer: LayerId,
    pub placed: Arc<PlacedFeatures>,
    /// How far from the place a point or a line may lie, in the units of the map.
    pub reach: Reach,
}

/// Of so many features at a place, each is told. More would fill the panel with what nobody reads.
pub const MOST_FEATURES: usize = 10;

/// Of a feature with more columns, the first ones are shown.
const MOST_COLUMNS: usize = 200;

/// A text that is longer is shown up to here.
const LONGEST_TEXT: usize = 300;

/// Of a feature with more corners, only so many are drawn around it when it was clicked.
const MOST_CORNERS: usize = 20_000;

/// And of one with more parts, only so many.
const MOST_RINGS: usize = 2000;

/// A feature that lies at the clicked place.
pub struct FoundFeature {
    /// Such as "Polygon", or "Points and line".
    pub kind: String,
    /// What its columns hold. `None` where the file does not say.
    pub entries: Vec<(String, Option<String>)>,
    /// How many columns are not shown.
    pub more_columns: usize,
    /// "Height" or "Heights", and what they are.
    pub height: Option<(&'static str, String)>,
    /// Where it lies on the map, to be drawn around.
    rings: Vec<Ring>,
}

/// A part of a feature to draw around.
pub struct Ring {
    kind: ShapeKind,
    corners: Vec<(f64, f64)>,
    /// The least and the greatest of its coordinates, to leave it out when the window shows another place.
    from: (f64, f64),
    to: (f64, f64),
}

/// The features of one layer at the clicked place, the one on top first.
pub struct FoundIn {
    pub layer: LayerId,
    pub features: Vec<FoundFeature>,
    /// How many more features of the layer lie there than are told.
    pub more: usize,
}

pub struct Identified {
    place: (f64, f64),
    /// What a point of the window was on the map when it was clicked: what lies near enough follows from it.
    scale: f64,
    /// In degrees, when the map is on the earth.
    longitude_latitude: Option<(f64, f64)>,
    /// The place as text, with as many digits as the map showed.
    place_text: String,
    job: Option<Job<Answers>>,
    answers: Vec<Answer>,
    /// The ground of the map, when the map does not show it.
    hidden_ground: Option<LayerId>,
    /// Of the vector layers, from the top down.
    features: Vec<FoundIn>,
    has_failed: bool,
}

impl Identified {
    #[expect(
        clippy::too_many_arguments,
        reason = "what is asked, all of it named where it is made"
    )]
    pub fn start(
        context: &egui::Context,
        place: (f64, f64),
        scale: f64,
        longitude_latitude: Option<(f64, f64)>,
        layers: Vec<Asked>,
        hidden_ground: Option<LayerId>,
        vectors: Vec<AskedFeatures>,
        map: Option<Crs>,
    ) -> Self {
        let job = Job::start(context, move || {
            let features = find(&vectors, place);
            let answer = |asked: Asked| (asked.layer, ask(&asked, place, map.as_ref()));
            (layers.into_iter().map(answer).collect(), features)
        });
        Identified {
            place,
            scale,
            longitude_latitude,
            place_text: place_text(place, scale),
            job: Some(job),
            answers: Vec::new(),
            hidden_ground,
            features: Vec::new(),
            has_failed: false,
        }
    }

    pub fn receive(&mut self) {
        if let Some(result) = self.job.as_ref().and_then(Job::result) {
            self.job = None;
            self.has_failed = result.is_none();
            (self.answers, self.features) = result.unwrap_or_default();
        }
    }

    #[cfg(test)]
    pub fn is_waiting(&self) -> bool {
        self.job.is_some()
    }

    pub fn place(&self) -> (f64, f64) {
        self.place
    }

    /// The scale of the map when the place was clicked.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The column and the row of the pixel of a layer there, if it has one.
    pub fn pixel(&self, layer: LayerId) -> Option<(usize, usize)> {
        let (_, answer) = self.answers.iter().find(|(other, _)| *other == layer)?;
        let pixel = answer.as_ref().ok()?.as_ref()?;
        Some((pixel.column, pixel.row))
    }

    /// What a raster layer holds there.
    #[cfg(test)]
    pub fn answer(&self, layer: LayerId) -> Option<&Pixel> {
        let (_, answer) = self.answers.iter().find(|(other, _)| *other == layer)?;
        answer.as_ref().ok()?.as_ref()
    }

    /// Says the place again, after the map has moved to another coordinate system or scale.
    pub fn name_place(&mut self, scale: f64) {
        self.scale = scale;
        self.place_text = place_text(self.place, scale);
    }

    /// The features that were found, by layer.
    #[cfg(test)]
    pub fn features(&self) -> &[FoundIn] {
        &self.features
    }

    /// Draws around the features that were found, and marks the place. `is_shown` says which layers can be seen. Over
    /// the ground of the 3D view, the lines follow its heights and lie over everything.
    pub fn draw(
        &self,
        painter: &Painter,
        window: Rect,
        placing: &Placing,
        is_shown: impl Fn(LayerId) -> bool,
    ) {
        let strokes = [(4.0, Color32::from_black_alpha(170)), (1.8, Color32::WHITE)];
        let found = self.features.iter().filter(|found| is_shown(found.layer));
        let rings: Vec<&Ring> = (found.flat_map(|found| &found.features))
            .flat_map(|it| &it.rings)
            .collect();
        draw_rings(painter, (window, placing), &rings, strokes);
        let Some(at) = placing.to_window(window, self.place) else {
            return;
        };
        if !window.expand(20.0).contains(at) {
            return;
        }
        for (width, colour) in [(4.0, Color32::from_black_alpha(170)), (1.8, Color32::WHITE)] {
            painter.circle_stroke(at, 7.0, Stroke::new(width, colour));
        }
        painter.circle_filled(at, 1.5, Color32::WHITE);
    }

    /// Moves the mark to another coordinate system. `None` when it has no place there. The features are asked for again
    /// once their layers lie in it.
    pub fn moved(mut self, from: &Crs, to: &Crs) -> Option<Self> {
        self.features.clear();
        self.place = *convert_points(from, to, &[self.place])
            .ok()?
            .first()?
            .as_ref()?;
        Some(self)
    }

    /// How much more the second layer has than the first one, when both show one band.
    fn difference(&self, map: &Map, layers: [LayerId; 2]) -> Option<String> {
        let found = layers.map(|id| {
            let (_, answer) = self.answers.iter().find(|(layer, _)| *layer == id)?;
            let pixel = answer.as_ref().ok()?.as_ref()?;
            let layer = map.layer(id)?;
            let LayerData::Raster(raster) = &layer.data else {
                return None;
            };
            let [band] = raster.style.bands()[..] else {
                return None;
            };
            let value = pixel.bands.get(band - 1)?;
            let is_short = raster.info.bands.get(band - 1)?.data_type == "Float32";
            (!pixel.is_hidden).then_some((&layer.name, value, is_short))
        });
        let [
            Some((one, less, is_short)),
            Some((other, more, is_also_short)),
        ] = found
        else {
            return None;
        };
        let difference = difference(less, more, is_short || is_also_short)?;
        Some(format!("{other} minus {one}: {difference}"))
    }

    /// `compared` are two layers whose difference is told too.
    pub fn show(&self, ui: &mut Ui, map: &Map, compared: Option<[LayerId; 2]>) {
        ui.strong(&self.place_text);
        if let Some(place) = self.longitude_latitude {
            ui.label(degrees_text(place));
        }
        if self.job.is_some() {
            ui.spinner();
            return;
        }
        if self.has_failed {
            warning(ui, "Reading the values stopped unexpectedly.");
        }
        let mut is_any = false;
        // Only of layers that are still on the map.
        let mut more_features = 0;
        for found in &self.features {
            let Some(layer) = map.layer(found.layer) else {
                continue;
            };
            more_features += found.more;
            if found.features.is_empty() {
                continue;
            }
            is_any = true;
            ui.separator();
            ui.add(egui::Label::new(egui::RichText::new(&layer.name).strong()).truncate());
            for (number, feature) in found.features.iter().enumerate() {
                show_feature(ui, feature, (found.layer, number));
            }
        }
        if more_features > 0 {
            let more = match more_features {
                1 => "And 1 more feature here.".to_owned(),
                more => format!("And {more} more features here."),
            };
            ui.weak(more);
        }
        for (id, answer) in &self.answers {
            let Some(layer) = map.layer(*id) else {
                continue;
            };
            if matches!(answer, Ok(None)) {
                continue;
            }
            is_any = true;
            ui.separator();
            ui.add(egui::Label::new(egui::RichText::new(&layer.name).strong()).truncate());
            if self.hidden_ground == Some(*id) {
                ui.weak("The ground of the map, which is hidden");
            }
            match answer {
                Ok(Some(pixel)) => show_pixel(ui, pixel, *id, &layer.data),
                Ok(None) => {}
                Err(problem) => warning(ui, problem),
            }
        }
        if let Some(difference) = compared.and_then(|layers| self.difference(map, layers)) {
            ui.separator();
            ui.add(egui::Label::new(difference).wrap());
        }
        if !is_any && !self.has_failed {
            ui.weak("No layer here.");
        }
    }
}

/// The second value less the first one. `None` where that has no meaning. With `is_short`, one of them is stored in 32 bits, which
/// hold about 8 digits.
fn difference(one: &BandValue, other: &BandValue, is_short: bool) -> Option<String> {
    let number = |band: &BandValue| match band.value {
        _ if band.is_missing => None,
        Number::Complex(..) => None,
        Number::Integer(value) => Some(band.converted.unwrap_or(value as f64)),
        Number::Real(value) => Some(band.converted.unwrap_or(value)),
    };
    let (less, more) = (number(one)?, number(other)?);
    let mut difference = more - less;
    if !difference.is_finite() {
        return None;
    }
    let largest = less.abs().max(more.abs());
    if is_short && largest > 0.0 {
        let decimals = (7.0 - largest.log10().floor()).clamp(0.0, 60.0) as usize;
        difference = format!("{difference:.decimals$}").parse().ok()?;
    }
    if let (Some(one), Some(other)) = (&one.unit, &other.unit)
        && one != other
    {
        return None;
    }
    let sign = if difference > 0.0 { "+" } else { "" };
    let unit = one.unit.as_ref().or(other.unit.as_ref());
    let unit = unit.map(|unit| format!(" {unit}")).unwrap_or_default();
    Some(format!("{sign}{}{unit}", number_text(difference)))
}

fn ask(asked: &Asked, place: (f64, f64), map: Option<&Crs>) -> Result<Option<Pixel>, String> {
    let (_in_use, raster) = asked.file.open()?;
    PlacedRaster::new(raster, map)
        .and_then(|raster| raster.identify(place))
        .map_err(|error| format!("It cannot be read here: {error}"))
}

/// The features at a place, from the top layer down: [`MOST_FEATURES`] in all, and for each layer how many more.
fn find(layers: &[AskedFeatures], place: (f64, f64)) -> Vec<FoundIn> {
    let mut left = MOST_FEATURES;
    let mut all = Vec::new();
    for asked in layers {
        let found = asked.placed.find(place, asked.reach, left);
        left -= found.features.len();
        let features = found.features.iter();
        all.push(FoundIn {
            layer: asked.layer,
            features: features
                .map(|&feature| tell(&asked.placed, feature))
                .collect(),
            more: found.more,
        });
    }
    all
}

/// A text of a file as it is shown: on one line, without what steers a terminal or a screen, and not longer than
/// [`LONGEST_TEXT`].
pub fn shown(text: &str) -> String {
    let clean = |it: char| if it.is_control() { ' ' } else { it };
    let mut shown: String = text.chars().take(LONGEST_TEXT).map(clean).collect();
    if text.chars().nth(LONGEST_TEXT).is_some() {
        shown.push_str("...");
    }
    shown
}

/// Draws around parts of features, in each stroke, the wider first. Those out of sight are passed over.
pub fn draw_rings(
    painter: &Painter,
    (window, placing): (Rect, &Placing),
    rings: &[&Ring],
    strokes: [(f32, Color32); 2],
) {
    let seen = window.expand(20.0);
    for (width, colour) in strokes {
        for ring in rings {
            // On the flat map, north is up, so that the least of the map is at the bottom.
            if let Placing::Flat(view) = placing {
                let (left_bottom, right_top) = (
                    view.to_window(window, ring.from),
                    view.to_window(window, ring.to),
                );
                if !seen.intersects(Rect::from_two_pos(left_bottom, right_top)) {
                    continue;
                }
            }
            match ring.kind {
                ShapeKind::Points => {
                    let points =
                        (ring.corners.iter()).filter_map(|&place| placing.to_window(window, place));
                    for at in points.filter(|at| seen.contains(*at)) {
                        painter.circle_stroke(at, 9.0, Stroke::new(width, colour));
                    }
                }
                _ => {
                    for piece in placing.path(window, &ring.corners) {
                        painter.add(egui::Shape::line(piece, Stroke::new(width, colour)));
                    }
                }
            }
        }
    }
}

impl Ring {
    /// How many corners it has.
    pub fn len(&self) -> usize {
        self.corners.len()
    }
}

/// The parts of a feature to draw around: of very many, and of very long ones, evenly chosen ones.
pub fn rings(placed: &PlacedFeatures, feature: usize) -> Vec<Ring> {
    let every = placed.rings(feature).count().div_ceil(MOST_RINGS).max(1);
    let kept = || placed.rings(feature).step_by(every);
    let corners: usize = kept().map(|(_, ring)| ring.len()).sum();
    let step = corners.div_ceil(MOST_CORNERS).max(1);
    let ring = |(kind, ring): (ShapeKind, &[(f64, f64)])| {
        // A small part beside a very long one keeps its shape.
        let step = step.min(ring.len() / 8).max(1);
        let mut corners: Vec<(f64, f64)> = ring.iter().copied().step_by(step).collect();
        // The last corner closes an outline.
        if (ring.len() - 1) % step != 0 {
            corners.push(ring[ring.len() - 1]);
        }
        let around = |pick: fn(f64, f64) -> f64, start: f64| {
            let fold =
                |(x, y): (f64, f64), corner: &(f64, f64)| (pick(x, corner.0), pick(y, corner.1));
            corners.iter().fold((start, start), fold)
        };
        Ring {
            kind,
            from: around(f64::min, f64::INFINITY),
            to: around(f64::max, f64::NEG_INFINITY),
            corners,
        }
    };
    kept().map(ring).collect()
}

/// What a feature is and holds, as text.
fn tell(placed: &PlacedFeatures, feature: usize) -> FoundFeature {
    let features: &Features = placed.features();
    let has = |kind: ShapeKind| features.shapes(feature).any(|shape| shape.kind == kind);
    let kinds = [
        (ShapeKind::Points, "points"),
        (ShapeKind::Line, "line"),
        (ShapeKind::Polygon, "polygon"),
    ];
    let kinds: Vec<&str> = (kinds
        .iter()
        .filter(|(kind, _)| has(*kind))
        .map(|(_, name)| *name))
    .collect();
    let mut kind = kinds.join(" and ");
    if let Some(first) = kind.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let columns = &features.info().columns;
    let entry = |(column, described): (usize, &geotiffy_core::Column)| {
        let text = features.entry(feature, column).map(|entry| match entry {
            Entry::Text(text) => shown(text),
            Entry::Whole(number) => number.to_string(),
            Entry::Number(number) => number_text(number),
        });
        (shown(&described.name), text)
    };
    let height = features
        .heights(feature)
        .map(|(low, high)| match low == high {
            true => ("Height", number_text(low)),
            false => (
                "Heights",
                format!("{} to {}", number_text(low), number_text(high)),
            ),
        });
    FoundFeature {
        kind,
        entries: columns
            .iter()
            .enumerate()
            .take(MOST_COLUMNS)
            .map(entry)
            .collect(),
        more_columns: columns.len().saturating_sub(MOST_COLUMNS),
        height,
        rings: rings(placed, feature),
    }
}

fn show_feature(ui: &mut Ui, feature: &FoundFeature, id: (LayerId, usize)) {
    ui.weak(&feature.kind);
    egui::Grid::new(("feature", id))
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (name, entry) in &feature.entries {
                ui.label(name);
                match entry {
                    Some(text) => ui.add(egui::Label::new(text).wrap()),
                    None => ui.weak("nothing"),
                };
                ui.end_row();
            }
            if let Some((name, text)) = &feature.height {
                ui.label(*name);
                ui.label(text);
                ui.end_row();
            }
        });
    if feature.more_columns > 0 {
        ui.weak(format!("And {} more columns.", feature.more_columns));
    }
}

fn show_pixel(ui: &mut Ui, pixel: &Pixel, layer: LayerId, data: &LayerData) {
    let LayerData::Raster(raster) = data else {
        return;
    };
    if pixel.is_hidden {
        ui.weak("See-through here: the file hides this pixel.");
    }
    egui::Grid::new(("bands", layer))
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (index, band) in pixel.bands.iter().enumerate() {
                let is_opacity = raster.info.opacity_band == Some(index + 1);
                ui.label(band_name(index + 1, band, is_opacity));
                ui.label(value_text(band));
                ui.end_row();
            }
        });
    let text = format!("Column {}, row {}", pixel.column, pixel.row);
    ui.weak(text)
        .on_hover_text("Of the pixel, counted from 0 at the top left corner");
}

fn band_name(number: usize, band: &BandValue, is_opacity: bool) -> String {
    match &band.name {
        Some(name) => format!("Band {number}: {name}"),
        None if is_opacity => format!("Band {number}: opacity"),
        None => format!("Band {number}"),
    }
}

fn value_text(band: &BandValue) -> String {
    let unit = match &band.unit {
        Some(unit) => format!(" {unit}"),
        None => String::new(),
    };
    match band.converted {
        _ if band.is_missing => format!("no data ({})", band.value),
        Some(converted) => format!(
            "{}{unit} (stored as {})",
            number_text(converted),
            band.value
        ),
        None => format!("{}{unit}", band.value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difference_has_the_digits_that_the_files_hold() {
        let band = |value: f64, unit: Option<&str>| BandValue {
            name: None,
            value: Number::Real(value),
            is_missing: false,
            converted: None,
            unit: unit.map(str::to_owned),
        };
        let (low, high) = (band(-19.604818, None), band(100.39518, Some("m")));
        assert_eq!(difference(&low, &high, true).unwrap(), "+120 m");
        assert_eq!(difference(&low, &high, false).unwrap(), "+119.999998 m");
        assert_eq!(difference(&high, &low, true).unwrap(), "-120 m");
        assert_eq!(difference(&low, &low, true).unwrap(), "0");
        assert_eq!(
            difference(&band(1e-9, None), &band(3e-9, None), true).unwrap(),
            "+0.000000002"
        );
        assert!(difference(&high, &band(1.0, Some("ft")), false).is_none());
        let missing = BandValue {
            is_missing: true,
            ..band(0.0, None)
        };
        assert!(difference(&low, &missing, false).is_none());
    }

    #[test]
    fn a_text_is_shown_on_one_line_and_up_to_a_length() {
        assert_eq!(shown("a\u{1b}[2J\r\nb"), "a [2J  b");
        let long = "é".repeat(LONGEST_TEXT + 1);
        assert_eq!(shown(&long), format!("{}...", "é".repeat(LONGEST_TEXT)));
        assert_eq!(
            shown(&long[..LONGEST_TEXT * 2]).chars().count(),
            LONGEST_TEXT
        );
    }

    #[test]
    fn of_a_feature_with_very_many_parts_or_corners_some_are_drawn_around() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("large.geojson");
        let points: Vec<String> = (0..5000).map(|it| format!("[{it}, 1]")).collect();
        let corners: Vec<String> = (0..=50_000).map(|it| format!("[{it}, 2]")).collect();
        let text = format!(
            r#"{{"type": "FeatureCollection", "features": [
                {{"type": "Feature", "properties": {{}}, "geometry": {{"type": "MultiPoint", "coordinates": [{}]}}}},
                {{"type": "Feature", "properties": {{}}, "geometry": {{"type": "LineString", "coordinates": [{}]}}}}]}}"#,
            points.join(", "),
            corners.join(", ")
        );
        std::fs::write(&file, text).unwrap();
        let features = Features::open(&file, &mut |_| std::ops::ControlFlow::Continue(())).unwrap();
        let placed = PlacedFeatures::new(Arc::new(features), None, None).unwrap();

        let spots = rings(&placed, 0);
        assert!(
            spots.len() > 1000 && spots.len() <= MOST_RINGS,
            "{}",
            spots.len()
        );
        let line = rings(&placed, 1);
        assert_eq!(line.len(), 1);
        let count = line[0].corners.len();
        assert!(count > 10_000 && count <= MOST_CORNERS + 1, "{count}");
        // From end to end all the same.
        assert_eq!((line[0].from, line[0].to), ((0.0, 2.0), (50_000.0, 2.0)));
        assert_eq!(line[0].corners.last(), Some(&(50_000.0, 2.0)));
    }

    #[test]
    fn a_small_part_beside_a_very_long_one_keeps_its_shape() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("parts.geojson");
        let long: Vec<String> = (0..=50_000).map(|it| format!("[{it}, 2]")).collect();
        let text = format!(
            r#"{{"type": "FeatureCollection", "features": [{{"type": "Feature", "properties": {{}}, "geometry":
                {{"type": "MultiLineString", "coordinates": [[{}], [[0, 5], [1, 5], [1, 6], [0, 6], [0, 5]]]}}}}]}}"#,
            long.join(", ")
        );
        std::fs::write(&file, text).unwrap();
        let features = Features::open(&file, &mut |_| std::ops::ControlFlow::Continue(())).unwrap();
        let placed = PlacedFeatures::new(Arc::new(features), None, None).unwrap();
        let parts = rings(&placed, 0);
        assert!(parts[0].corners.len() <= MOST_CORNERS + 1);
        let square = [(0.0, 5.0), (1.0, 5.0), (1.0, 6.0), (0.0, 6.0), (0.0, 5.0)];
        assert_eq!(parts[1].corners, square);
    }

    #[test]
    fn a_value_is_shown_with_what_the_file_says_about_it() {
        let band = BandValue {
            name: Some("warmth".into()),
            value: Number::Integer(215),
            is_missing: false,
            converted: Some(215.0 * 0.1 - 20.0),
            unit: Some("°C".into()),
        };
        assert_eq!(value_text(&band), "1.5 °C (stored as 215)");
        assert_eq!(band_name(2, &band, false), "Band 2: warmth");
        let missing = BandValue {
            name: None,
            value: Number::Real(-9999.0),
            is_missing: true,
            converted: None,
            ..band
        };
        assert_eq!(value_text(&missing), "no data (-9999)");
        assert_eq!(band_name(4, &missing, true), "Band 4: opacity");
    }
}
