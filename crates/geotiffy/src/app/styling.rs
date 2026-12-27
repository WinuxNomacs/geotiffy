//! The panel to choose the style of a layer in.

use crate::app::keyboard::Following;
use std::collections::HashMap;

use eframe::egui::{self, ComboBox, DragValue, Key, RichText, Ui, vec2};
use geotiffy_core::{
    BandInfo, Channel, Classes, Colours, ContourLines, Finish, Layer, LayerData, LayerId, Light,
    MOST_CLASSES, MOST_HIDDEN, Map, Purpose, Ramp, Range, RasterInfo, RasterLayer, Rule, Shade,
    Smoothing, Split, Style, UniqueValues, Within,
};

use super::files::LayerFile;
use super::handles::{self, Group, Histograms, Of};
use super::labels::MapLabels;
use super::layers::{Action, note, warning};
use super::legend::{class_names, class_spread, number, show_ramp, texts, value_name};
use super::limits::Limits;
use super::panels;
use super::sources::conversion;
use super::status::number_text;
use super::vector_styling::{Asked, Others};
use super::vectors::VectorShown;

#[derive(Default)]
pub struct Styling {
    typed: Option<Typed>,
    /// A value to be added to a list.
    added: String,
    /// The values to hide that the user is typing, and whether they make no sense.
    hidden: Option<(LayerId, String, bool)>,
    /// What was counted for a vector layer whose values each have a colour.
    pub(super) others: Option<Others>,
    /// What was last asked of the numbers of a vector layer to divide them into classes.
    pub(super) asked: Option<Asked>,
    pub(super) histograms: Histograms,
    /// What lies between the limits of what is seen.
    pub(super) limits: Limits,
}

/// The file of a layer as it is drawn, with its unsaved edits, and the version of that.
type FileOf<'a> = &'a dyn Fn(LayerId) -> Option<(LayerFile, u64)>;

/// The ends of a range that the user is typing.
struct Typed {
    layer: LayerId,
    /// Counted from 0, in the style.
    channel: usize,
    /// What the fields were about when typing began. Something else chosen since takes their place.
    of: (usize, Rule, Option<Range>),
    texts: [String; 2],
    problem: Option<&'static str>,
}

/// What a layer can be shown as.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Colour,
    Ramp,
    Classes,
    Values,
    Relief,
    Palette,
}

impl Kind {
    fn of(style: &Style) -> Self {
        match &style.colours {
            Colours::Bands(_) => Kind::Colour,
            Colours::Ramp { .. } => Kind::Ramp,
            Colours::Classes(_) => Kind::Classes,
            Colours::Values(_) => Kind::Values,
            Colours::Relief { .. } => Kind::Relief,
            Colours::Palette { .. } => Kind::Palette,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Colour => "Three bands in colour",
            Kind::Ramp => "One band",
            Kind::Classes => "Classes",
            Kind::Values => "Unique values",
            Kind::Relief => "Relief (hillshade)",
            Kind::Palette => "The palette of the file",
        }
    }
}

impl Styling {
    /// The style of the chosen layer. `finding` are the layers whose ranges are not known yet.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        (map, chosen_layer): (&Map, &mut Option<LayerId>),
        (vectors, labels): (&HashMap<LayerId, VectorShown>, &MapLabels),
        (finding, file_of): (&[&LayerId], FileOf),
        actions: &mut Vec<Action>,
    ) {
        self.histograms
            .keep_only(|layer| map.layers().iter().any(|it| it.id() == layer));
        let has_style =
            |layer: &&Layer| matches!(layer.data, LayerData::Raster(_) | LayerData::Vector(_));
        let styled: Vec<&Layer> = map.layers().iter().filter(has_style).collect();
        let chosen = chosen_layer.and_then(|layer| map.layer(layer));
        let (Some(layer), false) = (chosen.or(styled.first().copied()), styled.is_empty()) else {
            ui.weak("No layers with a style yet.");
            return;
        };
        let (id, name) = (layer.id(), layer.name.as_str());
        choice(ui, "Layer:", name, |ui| {
            for other in &styled {
                ui.selectable_value(chosen_layer, Some(other.id()), &other.name);
            }
        });
        let raster = match &layer.data {
            LayerData::Raster(raster) => &**raster,
            LayerData::Vector(vector) => {
                let features = vectors.get(&id).map(|shown| &shown.features);
                let is_other = |layer: &&&Layer| {
                    layer.id() != id && matches!(layer.data, LayerData::Vector(_))
                };
                let others = styled.iter().filter(is_other);
                let others: Vec<(LayerId, &str)> = others
                    .map(|layer| (layer.id(), layer.name.as_str()))
                    .collect();
                let features = features.map(|features| (features, labels.counts(id)));
                return self.show_vector(ui, id, vector, features, &others, actions);
            }
            _ => {
                ui.weak("It has no style.");
                return;
            }
        };
        let rasters = styled.iter().filter_map(|layer| match &layer.data {
            LayerData::Raster(raster) => Some((layer.id(), layer.name.as_str(), &**raster)),
            _ => None,
        });
        let rasters: Vec<(LayerId, &str, &RasterLayer)> = rasters.collect();
        let mut style = raster.style.clone();
        self.show_kind(ui, &raster.info, &mut style);
        ui.separator();
        match &mut style.colours {
            Colours::Bands(channels) => {
                for (channel, colour) in channels.iter_mut().zip(["Red:", "Green:", "Blue:"]) {
                    choose_band(ui, colour, &raster.info, &mut channel.band, |_| true);
                }
            }
            Colours::Ramp {
                channel,
                ramp,
                is_reversed,
                light,
            } => {
                choose_band(ui, "Band:", &raster.info, &mut channel.band, |_| true);
                choose_ramp(ui, ramp);
                let size = vec2(ui.available_width(), 14.0);
                show_ramp(ui, *ramp, *is_reversed, &style.finish, size);
                ui.checkbox(is_reversed, "The other way round");
                let mut is_lit = light.is_some();
                let hint = "Light and shadow on the slopes, for a band that holds heights";
                ui.checkbox(&mut is_lit, "Shade the relief")
                    .on_hover_text(hint);
                *light = is_lit.then(|| light.unwrap_or(Light::USUAL));
                if let Some(light) = light {
                    show_light(ui, light, &raster.info);
                }
            }
            Colours::Classes(classes) => {
                choose_band(ui, "Band:", &raster.info, &mut classes.channel.band, |_| {
                    true
                });
                choose_split(ui, classes);
                let (mut ramp, mut is_reversed) = (classes.ramp(), classes.is_reversed());
                choose_ramp(ui, &mut ramp);
                ui.checkbox(&mut is_reversed, "The other way round");
                if (ramp, is_reversed) != (classes.ramp(), classes.is_reversed()) {
                    classes.set_ramp(ramp, is_reversed);
                }
            }
            Colours::Values(values) => {
                let before = values.band;
                choose_band(ui, "Band:", &raster.info, &mut values.band, |_| true);
                if values.band != before {
                    *values = UniqueValues::new(values.band);
                }
                let palette = raster.info.bands[values.band - 1].palette.as_deref();
                choose_value_colours(ui, values, palette);
            }
            Colours::Relief { band, light } => {
                choose_band(ui, "Band:", &raster.info, band, |_| true);
                show_light(ui, light, &raster.info);
            }
            Colours::Palette { band, .. } => {
                let has_palette = |band: &BandInfo| band.palette.is_some();
                choose_band(ui, "Band:", &raster.info, band, has_palette);
            }
        }
        show_conversion(ui, &raster.info, &style);
        let is_finding = finding.contains(&&id);
        let has_range = match &style.colours {
            Colours::Classes(classes) => classes.split == Split::EqualSteps,
            _ => !style.channels().is_empty(),
        };
        let file = file_of(id);
        if has_range {
            ui.separator();
            self.show_ranges(ui, (id, file.as_ref()), &raster.info, &mut style, actions);
        }
        if let Colours::Classes(classes) = &mut style.colours
            && classes.split == Split::EqualCounts
        {
            ui.separator();
            let channels = std::slice::from_mut(&mut classes.channel);
            choose_where(ui, channels, || actions.push(Action::LookAgain(id)));
        }
        show_notes(ui, &raster.info, &style, is_finding);
        match &mut style.colours {
            Colours::Classes(classes) => {
                ui.separator();
                let finish = &mut style.finish;
                let only = &mut finish.only;
                self.show_limits(ui, (id, file.as_ref()), &finish.hidden, classes, only);
                show_classes(ui, classes);
            }
            Colours::Values(values) => {
                ui.separator();
                self.show_values(ui, id, &raster.info, values, is_finding, actions);
            }
            _ => {}
        }
        if let [band] = style.bands()[..] {
            ui.separator();
            self.show_only(ui, (id, file.as_ref()), &raster.info, band, &mut style);
            ui.separator();
            show_contours(ui, &raster.info, band, &mut style.contours);
        } else {
            // They follow one band.
            style.contours = None;
        }
        ui.separator();
        show_shading(ui, (layer, map), &rasters, actions);
        ui.separator();
        egui::CollapsingHeader::new("Finishing")
            .id_salt("finishing")
            .show(ui, |ui| self.show_finish(ui, id, &mut style.finish));
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            file_buttons(ui, id, raster.live.is_none(), actions);
            if rasters.len() > 1 {
                ui.menu_button("Copy to", |ui| {
                    for (other, name, _) in rasters.iter().filter(|(other, ..)| *other != id) {
                        if ui.button(*name).clicked() {
                            // The parts of the light are those of the bands of this file.
                            let style = Style {
                                parts: Default::default(),
                                ..raster.style.clone()
                            };
                            actions.push(Action::UseStyle(*other, Box::new(style)));
                            ui.close();
                        }
                    }
                });
            }
        });
        // Drawn anew only when something is different.
        if style != raster.style {
            actions.push(Action::ChangeStyle(id, Box::new(style)));
        }
    }

    fn show_kind(&mut self, ui: &mut Ui, info: &RasterInfo, style: &mut Style) {
        let before = Kind::of(style);
        let mut kind = before;
        let has_palette = |band: &BandInfo| band.palette.is_some();
        let with_palette = info.bands.iter().position(has_palette);
        choice(ui, "Show as:", kind.name(), |ui| {
            for other in [
                Kind::Colour,
                Kind::Ramp,
                Kind::Classes,
                Kind::Values,
                Kind::Relief,
                Kind::Palette,
            ] {
                if other != Kind::Palette || with_palette.is_some() {
                    ui.selectable_value(&mut kind, other, other.name());
                }
            }
        });
        if kind == before {
            return;
        }
        self.typed = None;
        // Stays with the band that was seen.
        let band = style.bands().first().copied().unwrap_or(1);
        let light = style.light().copied().unwrap_or(Light::USUAL);
        style.colours = match (kind, with_palette) {
            (Kind::Colour, _) => {
                let last = info.bands.len().max(1);
                let bands = [1, 2, 3].map(|band: usize| band.min(last));
                let rule = match bands.iter().all(|&band| holds_bytes(info, band)) {
                    true => Rule::AsStored,
                    false => Rule::USUAL,
                };
                Colours::Bands(bands.map(|band| Channel::new(band, rule)))
            }
            (Kind::Palette, Some(index)) => Colours::Palette {
                band: index + 1,
                found: Vec::new(),
            },
            (Kind::Classes, _) => {
                let channel = Channel::new(band, Rule::Extremes);
                Colours::Classes(Classes::new(channel, Split::EqualSteps, 5, Ramp::Viridis))
            }
            (Kind::Values, _) => Colours::Values(UniqueValues::new(band)),
            (Kind::Relief, _) => Colours::Relief { band, light },
            _ => Style::grey(Channel::new(band, Rule::USUAL)).colours,
        };
    }

    fn show_ranges(
        &mut self,
        ui: &mut Ui,
        (layer, file): (LayerId, Option<&(LayerFile, u64)>),
        info: &RasterInfo,
        style: &mut Style,
        actions: &mut Vec<Action>,
    ) {
        let hidden = style.finish.hidden.clone();
        // On the histogram of one band, with the ends of its range.
        let mut only = style.finish.only;
        let is_one = style.channels().len() == 1;
        // Those of classes are their limits, which are shown with them.
        let has_handles = !matches!(style.colours, Colours::Classes(_));
        let is_byte = (style.channels().iter()).all(|channel| holds_bytes(info, channel.band));
        let can_centre = match &style.colours {
            Colours::Ramp { ramp, .. } => {
                matches!(ramp.purpose(), Purpose::Differences | Purpose::Heights)
            }
            _ => false,
        };
        let channels = style.channels_mut();
        if !is_byte {
            // Another band has been chosen.
            let as_stored = channels.iter_mut().filter(|it| it.rule == Rule::AsStored);
            as_stored.for_each(|channel| channel.rule = Rule::USUAL);
        }
        choose_rule(ui, channels, is_byte);
        let follows = |channel: &Channel| !matches!(channel.rule, Rule::AsStored | Rule::Typed);
        if channels.iter().any(follows) {
            choose_where(ui, channels, || actions.push(Action::LookAgain(layer)));
        }

        for (index, channel) in channels.iter_mut().enumerate() {
            self.show_range(ui, layer, index, channel);
            if has_handles {
                let only = is_one.then_some(&mut only);
                // Two channels can show the same band.
                ui.push_id(index, |ui| {
                    self.show_ends(ui, (layer, file), &hidden, channel, only);
                });
            }
        }
        if can_centre
            && let Some(range) = channels[0].range
            && range.low() != -range.high()
            && ui
                .button("Centre on 0")
                .on_hover_text(
                    "The middle of the ramp stands for 0, with the same distance on both sides",
                )
                .clicked()
        {
            let far = range.low().abs().max(range.high().abs());
            channels[0].range = Range::new(-far, far);
            channels[0].rule = Rule::Typed;
        }
        style.finish.only = only;
    }

    /// The histogram of the band of a channel, with a handle at each end of its range, and at the limits of what is seen if
    /// there are some.
    fn show_ends(
        &mut self,
        ui: &mut Ui,
        (layer, file): (LayerId, Option<&(LayerFile, u64)>),
        hidden: &[Range],
        channel: &mut Channel,
        only: Option<&mut Option<Range>>,
    ) {
        // Levels of 8 bits as they are go from 0 to 255.
        let as_stored = (channel.rule == Rule::AsStored).then(|| Range::new(0.0, 255.0));
        let Some(range) = channel.range.or(as_stored.flatten()) else {
            return;
        };
        let mut ends = [range.low(), range.high()];
        let band = channel.band;
        let names = [
            format!("Lower end of the range of band {band}"),
            format!("Upper end of the range of band {band}"),
        ];
        let mut limits = only
            .as_deref()
            .copied()
            .flatten()
            .map(|it| [it.low(), it.high()]);
        let limit_names = limit_names(band);
        let mut groups = vec![Group {
            values: &mut ends,
            names: &names,
            is_limit: false,
        }];
        groups.extend(limits.as_mut().map(|limits| Group {
            values: limits,
            names: &limit_names,
            is_limit: true,
        }));
        let moved = self.show_handles(ui, (layer, band), file, hidden, &mut groups, |_| None);
        if moved.first() == Some(&true)
            && let Some(range) = Range::new(ends[0], ends[1])
        {
            channel.range = Some(range);
            channel.rule = Rule::Typed;
        }
        if moved.get(1) == Some(&true)
            && let (Some(only), Some([low, high])) = (only, limits)
        {
            *only = Range::new(low, high);
        }
    }

    /// The histogram of the band of classes, with a handle at each limit, and the bars in the colours of the classes.
    fn show_limits(
        &mut self,
        ui: &mut Ui,
        (layer, file): (LayerId, Option<&(LayerFile, u64)>),
        hidden: &[Range],
        classes: &mut Classes,
        only: &mut Option<Range>,
    ) {
        let before = classes.limits().to_vec();
        if before.is_empty() {
            return;
        }
        let names: Vec<String> = (2..=before.len() + 1)
            .map(|class| format!("Where class {class} begins"))
            .collect();
        let colours: Vec<[u8; 4]> = (classes.classes().iter())
            .map(|class| class.colour)
            .collect();
        let colour = |value: f64| {
            let [red, green, blue, _] = colours[before.partition_point(|&limit| limit <= value)];
            Some(egui::Color32::from_rgb(red, green, blue))
        };
        let mut limits = before.clone();
        let band = (layer, classes.channel.band);
        let mut seen = only.map(|it| [it.low(), it.high()]);
        let seen_names = limit_names(band.1);
        let mut groups = vec![Group {
            values: &mut limits,
            names: &names,
            is_limit: false,
        }];
        groups.extend(seen.as_mut().map(|seen| Group {
            values: seen,
            names: &seen_names,
            is_limit: true,
        }));
        let moved = self.show_handles(ui, band, file, hidden, &mut groups, colour);
        if moved.first() == Some(&true) {
            for (index, (&limit, &was)) in limits.iter().zip(&before).enumerate() {
                if limit != was {
                    classes.set_limit(index, limit);
                }
            }
        }
        if moved.get(1) == Some(&true)
            && let Some([low, high]) = seen
        {
            *only = Range::new(low, high);
        }
    }

    /// "Show only values between two limits", for a style of one band, counted from 1: the limits, and what lies between
    /// them. Ranges and classes show their handles on their own histogram, and other styles on one of their own here.
    fn show_only(
        &mut self,
        ui: &mut Ui,
        (layer, file): (LayerId, Option<&(LayerFile, u64)>),
        info: &RasterInfo,
        band: usize,
        style: &mut Style,
    ) {
        let mut is_on = style.finish.only.is_some();
        let hint = "Everything else is see-through. Below them: the area that they cover, and for heights what lies above the lower one and what is missing below the upper one";
        let checkbox = ui.checkbox(&mut is_on, "Show only values between two limits");
        if checkbox.on_hover_text(hint).changed() {
            style.finish.only = match is_on {
                true => self.first_limits(layer, style),
                false => None,
            };
        }
        let Some(only) = style.finish.only else {
            return;
        };
        let (mut low, mut high) = (only.low(), only.high());
        let speed = ((high - low).abs() / 200.0).max(1e-6);
        ui.horizontal(|ui| {
            let label = ui.label("From:");
            ui.add(DragValue::new(&mut low).speed(speed))
                .labelled_by(label.id);
            let label = ui.label("to");
            ui.add(DragValue::new(&mut high).speed(speed))
                .labelled_by(label.id);
        });
        if (low, high) != (only.low(), only.high()) {
            style.finish.only = Range::new(low.min(high), low.max(high));
        }
        let has_histogram = match &style.colours {
            Colours::Ramp { channel, .. } => {
                channel.range.is_some() || channel.rule == Rule::AsStored
            }
            Colours::Classes(classes) => !classes.limits().is_empty(),
            _ => false,
        };
        if !has_histogram && let Some(only) = style.finish.only {
            let mut ends = [only.low(), only.high()];
            let names = limit_names(band);
            let mut groups = [Group {
                values: &mut ends,
                names: &names,
                is_limit: true,
            }];
            let hidden = style.finish.hidden.clone();
            let moved = self.show_handles(ui, (layer, band), file, &hidden, &mut groups, |_| None);
            if moved.first() == Some(&true) {
                style.finish.only = Range::new(ends[0], ends[1]);
            }
        }
        if let Some(only) = style.finish.only {
            self.limits.show(ui, layer, file, info, band, only);
        }
    }

    /// Where limits begin: around the middle half of the values, so that something is hidden at once and the handles stand
    /// apart from the ends of the range.
    fn first_limits(&self, layer: LayerId, style: &Style) -> Option<Range> {
        let band = *style.bands().first()?;
        let (low, high) = match self.histograms.counted((layer, band)) {
            Some(histogram) => (histogram.edge(0), histogram.edge(histogram.counts.len())),
            None => {
                let range = style.channels().first().and_then(|channel| channel.range)?;
                (range.low(), range.high())
            }
        };
        let quarter = (high - low) / 4.0;
        let step = (high - low) / 200.0;
        Range::new(
            handles::rounded(low + quarter, step),
            handles::rounded(high - quarter, step),
        )
        .or(Range::new(low, high))
    }

    /// The histogram of a band, counted from 1, with groups of handles. Says for each group whether one of its handles was
    /// moved, and nothing while there is no histogram.
    fn show_handles(
        &mut self,
        ui: &mut Ui,
        (layer, band): (LayerId, usize),
        file: Option<&(LayerFile, u64)>,
        hidden: &[Range],
        groups: &mut [Group],
        colour: impl Fn(f64) -> Option<egui::Color32>,
    ) -> Vec<bool> {
        let Some((file, version)) = file else {
            return Vec::new();
        };
        let of = Of {
            file: *version,
            hidden: hidden.to_vec(),
        };
        match self.histograms.of((layer, band), file, of, ui.ctx()) {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak("Counting the values");
                });
                Vec::new()
            }
            // The notes say that there are no pixels with data.
            Some(Ok(None)) => Vec::new(),
            Some(Err(problem)) => {
                warning(ui, &problem);
                Vec::new()
            }
            Some(Ok(Some(histogram))) => {
                let sizes: Vec<usize> = groups.iter().map(|group| group.values.len()).collect();
                let salt = (layer, band, sizes);
                let response = ui.scope(|ui| handles::show(ui, salt, &histogram, groups, colour));
                if histogram.is_estimate {
                    response
                        .response
                        .on_hover_text("Counted from samples, since the file is large");
                }
                response.inner
            }
        }
    }

    fn show_finish(&mut self, ui: &mut Ui, layer: LayerId, finish: &mut Finish) {
        for (label, value) in [
            ("Brightness:", &mut finish.brightness),
            ("Contrast:", &mut finish.contrast),
            ("Saturation:", &mut finish.saturation),
        ] {
            labelled(ui, label, |ui, label| {
                let slider = egui::Slider::new(value, Finish::PERCENT)
                    .suffix(" %")
                    .fixed_decimals(0);
                ui.add(slider).labelled_by(label);
            });
        }
        labelled(ui, "Gamma:", |ui, label| {
            let slider = egui::Slider::new(&mut finish.gamma, Finish::GAMMA)
                .logarithmic(true)
                .fixed_decimals(2);
            ui.add(slider).labelled_by(label).on_hover_text(
                "Above 1 the dark colours become lighter, below 1 the light ones darker",
            );
        });
        let name = |smoothing: Smoothing| match smoothing {
            Smoothing::None => "None",
            Smoothing::Bilinear => "Soft (bilinear)",
            Smoothing::Cubic => "Sharp (cubic)",
        };
        choice(ui, "Smoothing:", name(finish.smoothing), |ui| {
            for smoothing in [Smoothing::None, Smoothing::Bilinear, Smoothing::Cubic] {
                ui.selectable_value(&mut finish.smoothing, smoothing, name(smoothing));
            }
        });
        self.show_hidden(ui, layer, finish);
        let plain = Finish::default();
        let button = egui::Button::new("Reset");
        if ui.add_enabled(*finish != plain, button).clicked() {
            *finish = plain;
            self.hidden = None;
        }
    }

    /// What is typed counts once it makes sense, and until then the old values stay hidden.
    fn show_hidden(&mut self, ui: &mut Ui, layer: LayerId, finish: &mut Finish) {
        let typed = self.hidden.take_if(|(here, ..)| *here == layer);
        let shown = hidden_text(&finish.hidden);
        let (mut text, mut is_wrong) = match typed {
            Some((_, text, is_wrong)) => (text, is_wrong),
            None => (shown.clone(), false),
        };
        let mut is_entered = false;
        labelled(ui, "Hide:", |ui, label| {
            let field = egui::TextEdit::singleline(&mut text)
                .hint_text("-9999; 250 to 255")
                .desired_width(ui.available_width());
            let field = ui.add(field).labelled_by(label).on_hover_text(
                "Values that count as no data. In colour, a pixel is hidden when all three bands hold one of them",
            );
            is_wrong &= !field.changed();
            is_entered = field.lost_focus();
        });
        if text == shown || is_entered && ui.input(|input| input.key_pressed(Key::Escape)) {
            return;
        }
        if is_entered {
            match hidden_values(&text) {
                Some(hidden) => {
                    finish.hidden = hidden;
                    return;
                }
                None => is_wrong = true,
            }
        }
        if is_wrong {
            warning(
                ui,
                "It has to be numbers or ranges with ; between them, such as -9999; 250 to 255",
            );
        }
        self.hidden = Some((layer, text, is_wrong));
    }

    fn show_values(
        &mut self,
        ui: &mut Ui,
        layer: LayerId,
        info: &RasterInfo,
        values: &mut UniqueValues,
        is_finding: bool,
        actions: &mut Vec<Action>,
    ) {
        let count = values.values().len();
        if count > 0 {
            let band = values.band;
            let height = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical()
                .id_salt(("values", layer))
                .max_height(320.0)
                .show_rows_following(ui, height, count, |ui, rows| {
                    for index in rows {
                        let value = &mut values.values_mut()[index];
                        let text = value_name(info, band, value.value());
                        ui.push_id(index, |ui| {
                            ui.horizontal(|ui| {
                                choose_colour(ui, &mut value.colour, &text);
                                let size = vec2(64.0, height);
                                let label = egui::Label::new(&text).truncate();
                                ui.add_sized(size, label);
                                choose_name(ui, &mut value.name, "Name");
                            });
                        });
                    }
                });
        }
        ui.horizontal(|ui| {
            choose_colour(ui, &mut values.others, "every other value");
            ui.label("Every other value");
        });
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut self.added)
                .desired_width(80.0)
                .hint_text("A value");
            let field = ui.add(field);
            let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let number = self.added.trim().parse::<f64>().ok();
            let number = number.filter(|number| number.is_finite());
            let button = egui::Button::new("Add");
            if (ui.add_enabled(number.is_some(), button).clicked() || is_entered)
                && let Some(number) = number
            {
                // As the pixels of the band have it.
                let band = &info.bands[values.band - 1];
                let is_short = band.data_type == "Float32";
                let number = if is_short {
                    f64::from(number as f32)
                } else {
                    number
                };
                if values.add(number, band.palette.as_deref()) {
                    self.added.clear();
                }
            }
            let hint = "Adds the values that the file has and the list has not";
            let button = egui::Button::new("Look again");
            let button = ui.add_enabled(!is_finding, button).on_hover_text(hint);
            if button.clicked() {
                actions.push(Action::LookAgain(layer));
            }
        });
    }

    /// Two fields for the ends of a range. What is typed counts once it makes sense, and until then the old range stays.
    fn show_range(&mut self, ui: &mut Ui, layer: LayerId, index: usize, channel: &mut Channel) {
        let is_here = |typed: &Typed| (typed.layer, typed.channel) == (layer, index);
        // One that follows from the pixels may just have been found.
        let range = channel.range.filter(|_| channel.rule == Rule::Typed);
        let of = (channel.band, channel.rule, range);
        let shown = channel.range.as_ref().map(texts).unwrap_or_default();
        let typed = self.typed.take_if(|typed| is_here(typed));
        let (mut ends, mut problem) = match typed.filter(|typed| typed.of == of) {
            Some(typed) => (typed.texts, typed.problem),
            None => (shown.clone(), None),
        };
        let mut is_entered = false;
        ui.horizontal(|ui| {
            let names = ["Lowest value", "Highest value"];
            for (end, (text, name)) in ends.iter_mut().zip(names).enumerate() {
                if end == 1 {
                    ui.label("to");
                }
                let width = (ui.available_width() / (2 - end) as f32 - 24.0).clamp(40.0, 120.0);
                let field = egui::TextEdit::singleline(text).desired_width(width);
                let field = ui.add(field).on_hover_text(name);
                if field.changed() {
                    problem = None;
                }
                is_entered |= field.lost_focus();
            }
        });
        if is_entered && ui.input(|input| input.key_pressed(Key::Escape)) {
            return;
        }
        if ends == shown {
            return;
        }
        if is_entered {
            let was = channel.range.map(|range| [range.low(), range.high()]);
            let number = |end: usize| match was {
                // With all its digits.
                Some(was) if ends[end] == shown[end] => Ok(was[end]),
                _ => ends[end].trim().parse::<f64>(),
            };
            match (number(0), number(1)) {
                (Ok(low), Ok(high)) => match Range::new(low, high) {
                    Some(range) => {
                        channel.range = Some(range);
                        channel.rule = Rule::Typed;
                        return;
                    }
                    None => problem = Some("The first value has to be the lower one."),
                },
                _ => problem = Some("Both have to be numbers, such as 12.5"),
            }
        }
        if let Some(problem) = problem {
            warning(ui, problem);
        }
        self.typed = Some(Typed {
            layer,
            channel: index,
            of,
            texts: ends,
            problem,
        });
    }
}

fn hidden_text(hidden: &[Range]) -> String {
    let texts = hidden
        .iter()
        .map(|range| match range.low() == range.high() {
            true => range.low().to_string(),
            false => format!("{} to {}", range.low(), range.high()),
        });
    texts.collect::<Vec<_>>().join("; ")
}

/// `None` when some of it is no number, or there are too many.
fn hidden_values(text: &str) -> Option<Vec<Range>> {
    let parts = text
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty());
    let range = |part: &str| {
        let (low, high) = part.split_once(" to ").unwrap_or((part, part));
        Range::new(low.trim().parse().ok()?, high.trim().parse().ok()?)
    };
    let hidden: Vec<Range> = parts.map(range).collect::<Option<_>>()?;
    (hidden.len() <= MOST_HIDDEN).then_some(hidden)
}

/// A style is about the numbers in the file, and all else in the window shows what they stand for.
/// Of the handles at the limits of what is seen.
fn limit_names(band: usize) -> [String; 2] {
    [
        format!("Lowest value seen of band {band}"),
        format!("Highest value seen of band {band}"),
    ]
}

fn show_conversion(ui: &mut Ui, info: &RasterInfo, style: &Style) {
    let is_about_numbers = !matches!(
        style.colours,
        Colours::Relief { .. } | Colours::Palette { .. }
    );
    let band = style.bands().first().copied().unwrap_or(1);
    let (scale, offset) = conversion(info, band);
    if is_about_numbers && (scale, offset) != (1.0, 0.0) {
        let offset = match offset {
            0.0 => String::new(),
            offset if offset < 0.0 => format!(" - {}", number_text(-offset)),
            offset => format!(" + {}", number_text(offset)),
        };
        let text = format!(
            "The numbers here are those stored in the file. They stand for themselves × {}{offset}.",
            number_text(scale)
        );
        note(ui, &text);
    }
}

/// What colours the pixels of a style, and what it could not find.
fn show_notes(ui: &mut Ui, info: &RasterInfo, style: &Style, is_finding: bool) {
    if is_finding {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.small(match style.colours {
                Colours::Values(_) => "Looking for the values",
                Colours::Classes(_) => "Looking for the limits",
                _ => "Looking for the range",
            });
        });
    } else {
        show_findings(ui, info, style);
    }
    let is_complex = |band: usize| info.bands.get(band - 1).is_some_and(BandInfo::is_complex);
    if style.bands().into_iter().any(is_complex) {
        note(ui, "Of its complex numbers only the real part is shown.");
    }
}

fn show_findings(ui: &mut Ui, info: &RasterInfo, style: &Style) {
    const NO_DATA: &str = "The file has no pixels with data.";
    match &style.colours {
        Colours::Values(values) => {
            let (listed, found) = (values.values().len(), values.found());
            if listed == 0 {
                warning(ui, NO_DATA);
            } else if found > listed {
                let text = format!(
                    "The band has at least {found} different values, and these are the {listed} most common. \
                     Classes may suit it better."
                );
                warning(ui, &text);
            } else if values.is_estimate() {
                let text = "Found in samples, since the file is large or damaged. Rare values may be missing.";
                note(ui, text);
            }
            return;
        }
        Colours::Classes(classes) if classes.split == Split::Typed => return,
        Colours::Classes(classes) if classes.channel.range.is_some() => {
            let count = classes.classes().len();
            if count < classes.count() {
                let text = "There are fewer classes than asked for, since many pixels have the same value.";
                note(ui, text);
            }
        }
        _ => {}
    }
    if style.light().is_some() && info.crs.is_none() {
        let text = "The file has no coordinate system, so the width of its pixels is taken to be in metres.";
        note(ui, text);
    }
    let channels = style.channels();
    let follows = |channel: &Channel| !matches!(channel.rule, Rule::AsStored | Rule::Typed);
    if channels.iter().any(|channel| channel.range.is_none()) {
        let text = match channels[0].within {
            Within::File => NO_DATA,
            Within::View => "The map showed no pixels with data of this layer.",
        };
        warning(ui, text);
    } else if channels.iter().any(|it| it.is_estimate && follows(it)) {
        let text = "An estimate, from overviews or samples, since the file is large.";
        note(ui, text);
    }
}

/// Another raster whose heights light and darken the colours of this one, as a hillshade does, and how strongly.
fn show_shading(
    ui: &mut Ui,
    (layer, map): (&Layer, &Map),
    rasters: &[(LayerId, &str, &RasterLayer)],
    actions: &mut Vec<Action>,
) {
    let id = layer.id();
    let mut shade = layer.shade;
    let name_of = |heights: LayerId| (map.layer(heights)).map_or("", |it| it.name.as_str());
    let chosen = shade.map_or("Nothing", |(heights, _)| name_of(heights));
    choice(ui, "Shade with:", chosen, |ui| {
        if ui.selectable_label(shade.is_none(), "Nothing").clicked() {
            shade = None;
        }
        for (other, name, _) in rasters.iter().filter(|(other, ..)| *other != id) {
            let is_chosen = shade.is_some_and(|(heights, _)| heights == *other);
            let hint =
                "Its heights light and darken the colours of this layer, as a hillshade does";
            let label = ui.selectable_label(is_chosen, *name).on_hover_text(hint);
            if label.clicked() && !is_chosen {
                // The light stays as it was.
                let kept = shade.map_or(Shade::new(1, Light::USUAL), |(_, kept)| kept);
                shade = Some((*other, Shade { band: 1, ..kept }));
            }
        }
    });
    if let Some((heights, shade)) = &mut shade
        && let Some((_, _, raster)) = rasters.iter().find(|(other, ..)| other == heights)
    {
        if raster.info.bands.len() > 1 {
            choose_band(ui, "Its band:", &raster.info, &mut shade.band, |_| true);
        }
        // A relief has a light of its own above it.
        ui.push_id("shading", |ui| {
            show_light(ui, &mut shade.light, &raster.info);
        });
        labelled(ui, "Strength:", |ui, label| {
            let mut percent = (shade.strength * 100.0).round();
            let slider = egui::Slider::new(&mut percent, 0.0..=100.0)
                .step_by(1.0)
                .suffix("%");
            let hint = "How much the colours are lit and darkened: at 100% as much as a hillshade";
            let slider = ui.add(slider).labelled_by(label).on_hover_text(hint);
            if slider.changed() {
                shade.strength = percent / 100.0;
            }
        });
    }
    if shade != layer.shade {
        actions.push(Action::Shade(id, shade));
    }
}

/// Lines along which the band has the same value, over its colours.
fn show_contours(ui: &mut Ui, info: &RasterInfo, band: usize, contours: &mut Option<ContourLines>) {
    let mut is_shown = contours.is_some();
    let hint = "Lines along which the band has the same value, over its colours";
    (ui.checkbox(&mut is_shown, "Contour lines")).on_hover_text(hint);
    match (is_shown, contours.is_some()) {
        (true, false) => *contours = Some(ContourLines::new()),
        (false, true) => *contours = None,
        _ => {}
    }
    let Some(lines) = contours else {
        return;
    };
    let name = |follows: bool| match follows {
        true => "Following the zoom",
        false => "A typed difference",
    };
    let follows = lines.every.is_none();
    choice(ui, "Every:", name(follows), |ui| {
        let hint = "Further apart as the map shows more of the raster: about one line every 32 pixels where it rises evenly";
        if (ui.selectable_label(follows, name(true)).on_hover_text(hint)).clicked() {
            lines.every = None;
        }
        if ui.selectable_label(!follows, name(false)).clicked() && follows {
            lines.every = Some(10.0);
        }
    });
    if let Some(every) = &mut lines.every {
        labelled(ui, "Difference:", |ui, label| {
            let unit = (info.bands[band - 1].unit.as_deref()).filter(|unit| !unit.is_empty());
            let speed = (*every * 0.01).max(1e-6);
            let mut field = DragValue::new(every).range(1e-6..=1e12).speed(speed);
            if let Some(unit) = unit {
                field = field.suffix(format!(" {unit}"));
            }
            let hint = "Between two lines, in the values of the band. Lines that would lie closer together than 2 pixels are not drawn";
            ui.add(field).labelled_by(label).on_hover_text(hint);
        });
    }
    labelled(ui, "Colour:", |ui, _| {
        let button = ui.color_edit_button_srgb(&mut lines.colour);
        panels::name(&button, "Colour of the contour lines");
    });
    labelled(ui, "Width:", |ui, label| {
        let field = DragValue::new(&mut lines.width)
            .range(ContourLines::WIDTHS)
            .speed(0.05)
            .max_decimals(2)
            .suffix(" px");
        let hint = "Every fifth line is twice as wide";
        ui.add(field).labelled_by(label).on_hover_text(hint);
    });
    let hint = "Along every fifth line, where there is room";
    (ui.checkbox(&mut lines.has_labels, "Values on the heavier lines")).on_hover_text(hint);
    let hint = "Without the colours of the style, over the layers below";
    (ui.checkbox(&mut lines.is_alone, "Lines alone")).on_hover_text(hint);
}

pub fn show_light(ui: &mut Ui, light: &mut Light, info: &RasterInfo) {
    let number = |value, range: std::ops::RangeInclusive<f64>| {
        DragValue::new(value).range(range).max_decimals(2)
    };
    let name = |several: bool| match several {
        false => "From one side",
        true => "From several sides",
    };
    choice(ui, "Light:", name(light.from_several_sides), |ui| {
        ui.selectable_value(&mut light.from_several_sides, false, name(false));
        let hint = "From the southwest round to the north at once, each as strong as a slope faces it, so that ridges show whichever way they run";
        (ui.selectable_value(&mut light.from_several_sides, true, name(true))).on_hover_text(hint);
    });
    if !light.from_several_sides {
        labelled(ui, "Light from:", |ui, label| {
            let field = number(&mut light.direction, 0.0..=360.0).suffix("°");
            let hint = "Clockwise from the top: 315° is the top left. From below, mountains look like valleys";
            ui.add(field).labelled_by(label).on_hover_text(hint);
        });
    }
    labelled(ui, "At height:", |ui, label| {
        let field = number(&mut light.height, 1.0..=90.0).suffix("°");
        let hint = "Above the horizon. A low light brings out gentle slopes";
        ui.add(field).labelled_by(label).on_hover_text(hint);
    });
    labelled(ui, "Heights:", |ui, label| {
        let field = number(&mut light.exaggeration, 0.0..=1000.0)
            .speed(0.02)
            .suffix("×");
        let hint = match info.crs {
            Some(_) => "Makes the relief this many times higher than it is",
            None => "Makes the relief this many times higher",
        };
        ui.add(field).labelled_by(label).on_hover_text(hint);
    });
}

fn choose_split(ui: &mut Ui, classes: &mut Classes) {
    let name = |split: Split| match split {
        Split::EqualSteps => "Equal steps",
        Split::EqualCounts => "Equal numbers of pixels",
        Split::Typed => "Typed in",
    };
    let before = classes.split;
    choice(ui, "Limits:", name(before), |ui| {
        for split in [Split::EqualSteps, Split::EqualCounts, Split::Typed] {
            ui.selectable_value(&mut classes.split, split, name(split));
        }
    });
    if classes.split != before {
        // Of as many classes as there are, whatever was asked for.
        let count = match classes.split {
            Split::Typed => classes.classes().len(),
            _ => classes.count(),
        };
        classes.set_count(count);
    }
    labelled(ui, "Classes:", |ui, label| {
        let mut count = classes.count();
        let field = DragValue::new(&mut count)
            .range(1..=MOST_CLASSES)
            .speed(0.05);
        ui.add(field).labelled_by(label);
        if count != classes.count() {
            classes.set_count(count);
        }
    });
}

/// The colour, the lower end and the name of each class.
fn show_classes(ui: &mut Ui, classes: &mut Classes) {
    let (texts, spread) = (class_names(classes, (1.0, 0.0)), class_spread(classes));
    for (index, text) in texts.iter().enumerate() {
        steady(ui, ("class", index), |ui| {
            choose_colour(ui, &mut classes.classes_mut()[index].colour, text);
            let size = vec2(72.0, ui.spacing().interact_size.y);
            if index == 0 {
                ui.add_sized(size, egui::Label::new(RichText::new("lowest").weak()));
            } else {
                show_limit(ui, classes, index - 1, spread, size);
            }
            let name = &mut classes.classes_mut()[index].name;
            choose_name(ui, name, text);
        });
    }
}

/// A limit moves between the ones beside it.
fn show_limit(ui: &mut Ui, classes: &mut Classes, index: usize, spread: f64, size: egui::Vec2) {
    let limits = classes.limits();
    let before = limits[index];
    let below = index.checked_sub(1).map_or(f64::MIN, |it| limits[it]);
    let above = limits.get(index + 1).copied().unwrap_or(f64::MAX);
    let mut limit = before;
    let field = DragValue::new(&mut limit)
        .range(below..=above)
        .speed(spread / 200.0)
        .update_while_editing(false)
        .custom_formatter(|value, _| number(value, spread));
    ui.add_sized(size, field)
        .on_hover_text("Where the class begins");
    // Leaving the field without a change must not round the limit to what is shown.
    let shown = number(before, spread).parse();
    if limit != before && shown != Ok(limit) {
        classes.set_limit(index, limit);
    }
}

fn choose_colour(ui: &mut Ui, colour: &mut [u8; 4], of: &str) {
    let button = ui.color_edit_button_srgba_unmultiplied(colour);
    panels::name(&button, &format!("Colour of {of}"));
}

/// Without a name, the values themselves stand for a class.
fn choose_name(ui: &mut Ui, name: &mut String, instead: &str) {
    let field = egui::TextEdit::singleline(name)
        .hint_text(instead)
        .char_limit(200)
        .desired_width(ui.available_width());
    ui.add(field)
        .on_hover_text("The name that the legend shows");
}

fn choose_value_colours(ui: &mut Ui, values: &mut UniqueValues, palette: Option<&[[u8; 4]]>) {
    let own = match palette {
        Some(_) => "Those of the file",
        None => "Easy to tell apart",
    };
    let (mut ramp, mut is_reversed) = (values.ramp(), values.is_reversed());
    choice(ui, "Colours:", ramp.map_or(own, Ramp::name), |ui| {
        ui.selectable_value(&mut ramp, None, own);
        ui.separator();
        list_ramps(ui, |ui, other| {
            ui.selectable_value(&mut ramp, Some(other), other.name());
        });
    });
    if ramp.is_some() {
        ui.checkbox(&mut is_reversed, "The other way round");
    }
    if (ramp, is_reversed) != (values.ramp(), values.is_reversed()) {
        values.set_ramp(ramp, is_reversed, palette);
    }
}

/// A row whose fields keep what is being typed when something appears or goes above it: egui tells fields apart by counting
/// what comes before them. `name` has to be the only one of its kind beside the others.
/// What keeps a style, brings one back, or starts over. A live layer has no file to keep it beside.
pub fn file_buttons(ui: &mut Ui, id: LayerId, has_file: bool, actions: &mut Vec<Action>) {
    for (text, hint, action) in [
        (
            "Save",
            "Keeps the style beside the file, which opens in it from then on",
            Action::SaveStyle(id),
        ),
        (
            "Save as",
            "Writes the style to a file of your choice",
            Action::SaveStyleAs(id),
        ),
        (
            "Load",
            "Gives the layer a style that was saved",
            Action::LoadStyle(id),
        ),
        (
            "First look",
            "Shows the layer as if nothing had been chosen",
            Action::FirstStyle(id),
        ),
    ] {
        let is_possible = has_file || !matches!(action, Action::SaveStyle(_));
        let button = ui.add_enabled(is_possible, egui::Button::new(text));
        let why = "It is worked out from other layers, and has no file to keep it beside. Save it elsewhere";
        if button
            .on_hover_text(hint)
            .on_disabled_hover_text(why)
            .clicked()
        {
            actions.push(action);
        }
    }
}

pub fn steady(ui: &mut Ui, name: impl egui::AsIdSalt, show: impl FnOnce(&mut Ui)) {
    let id = ui.scope_id().with("steady").with(name);
    ui.horizontal(|ui| ui.scope_builder(egui::UiBuilder::new().scope_id(id), show));
}

/// Something to choose, with what it is for in front of it.
pub fn labelled(ui: &mut Ui, label: &str, show: impl FnOnce(&mut Ui, egui::Id)) {
    steady(ui, label, |ui| {
        // All begin in line.
        let start = ui.cursor().left() + 80.0;
        let label = ui.label(label);
        ui.add_space((start - ui.cursor().left()).max(0.0));
        show(ui, label.id);
    });
}

/// A list to choose from.
pub fn choice(ui: &mut Ui, label: &str, chosen: &str, show: impl FnOnce(&mut Ui)) {
    labelled(ui, label, |ui, label| {
        ComboBox::from_id_salt(label)
            .selected_text(chosen)
            .width(ui.available_width())
            .truncate()
            // Room for every tool of the panel "Analyse", where the window has it (see `App::new`).
            .height(720.0)
            .show_ui(ui, show)
            .response
            .labelled_by(label);
    });
}

fn choose_band(
    ui: &mut Ui,
    label: &str,
    info: &RasterInfo,
    chosen: &mut usize,
    is_possible: impl Fn(&BandInfo) -> bool,
) {
    let name = band_name(info, *chosen);
    choice(ui, label, &name, |ui| {
        for (index, band) in info.bands.iter().enumerate() {
            if is_possible(band) {
                ui.selectable_value(chosen, index + 1, band_name(info, index + 1));
            }
        }
    });
}

pub fn band_name(info: &RasterInfo, number: usize) -> String {
    let band = number
        .checked_sub(1)
        .and_then(|index| info.bands.get(index));
    // These say nothing about what the band holds.
    let telling = |role: &&String| !["Gray", "Palette"].contains(&role.as_str());
    let about = band.and_then(|band| band.name.as_ref().or(band.role.as_ref().filter(telling)));
    match about {
        Some(about) => format!("{number}: {about}"),
        None => number.to_string(),
    }
}

fn holds_bytes(info: &RasterInfo, number: usize) -> bool {
    (info.bands.get(number - 1)).is_some_and(|band| band.data_type == "Byte")
}

pub fn choose_ramp(ui: &mut Ui, chosen: &mut Ramp) {
    choice(ui, "Colours:", chosen.name(), |ui| {
        list_ramps(ui, |ui, ramp| {
            ui.selectable_value(chosen, ramp, ramp.name());
        });
    });
}

fn list_ramps(ui: &mut Ui, mut show: impl FnMut(&mut Ui, Ramp)) {
    let mut purpose = Purpose::Anything;
    for ramp in Ramp::ALL {
        if ramp.purpose() != purpose {
            purpose = ramp.purpose();
            ui.separator();
            let text = match purpose {
                Purpose::Anything => "For any values",
                Purpose::Differences => "For differences, the middle standing out",
                Purpose::Heights => "For heights, the sea below the middle",
                Purpose::Directions => "For directions, ending as it begins",
            };
            ui.label(RichText::new(text).weak().small());
        }
        ui.horizontal(|ui| {
            show_ramp(ui, ramp, false, &Finish::default(), vec2(90.0, 12.0));
            show(ui, ramp);
        });
    }
}

fn choose_rule(ui: &mut Ui, channels: &mut [Channel], is_byte: bool) {
    let rule = channels[0].rule;
    let is_shared = channels.iter().all(|channel| channel.rule == rule);
    // Typing one range leaves the others as they are.
    let mut chosen = if is_shared { rule } else { Rule::Typed };
    let before = chosen;
    let name = |rule: Rule| match rule {
        Rule::AsStored => "As stored, 0 to 255",
        Rule::Extremes => "Lowest to highest",
        Rule::Percentiles { .. } => "Without outliers",
        Rule::Deviations(_) => "Around the mean",
        Rule::Typed => "Typed in",
    };
    choice(ui, "Range:", name(chosen), |ui| {
        for rule in [
            Rule::AsStored,
            Rule::USUAL,
            Rule::Extremes,
            Rule::Deviations(2.0),
            Rule::Typed,
        ] {
            let is_chosen = name(rule) == name(chosen);
            if (rule != Rule::AsStored || is_byte)
                && ui.selectable_label(is_chosen, name(rule)).clicked()
                && !is_chosen
            {
                chosen = rule;
            }
        }
    });
    match &mut chosen {
        Rule::Percentiles { low, high } => {
            ui.horizontal(|ui| {
                ui.label("From");
                let share = |value, range| {
                    DragValue::new(value)
                        .range(range)
                        .speed(0.1)
                        .max_decimals(2)
                        .suffix(" %")
                };
                let (bottom, top) = (*low, *high);
                ui.add(share(low, 0.0..=top));
                ui.label("to");
                ui.add(share(high, bottom..=100.0));
                ui.label("of the pixels");
            });
        }
        Rule::Deviations(count) => {
            ui.horizontal(|ui| {
                ui.add(
                    DragValue::new(count)
                        .range(0.1..=10.0)
                        .speed(0.02)
                        .max_decimals(2),
                );
                ui.label("standard deviations on each side");
            });
        }
        _ => {}
    }
    if chosen != before {
        for channel in channels {
            channel.rule = chosen;
        }
    }
}

fn choose_where(ui: &mut Ui, channels: &mut [Channel], look_again: impl FnOnce()) {
    let mut within = channels[0].within;
    ui.horizontal_wrapped(|ui| {
        crate::app::look::radio_value(ui, &mut within, Within::File, "In the whole file");
        crate::app::look::radio_value(ui, &mut within, Within::View, "In what the map shows");
    });
    if within == Within::View && channels[0].within == within {
        let hint = "The range stays as it is while the map moves, until you ask for it again";
        if ui.small_button("Look again").on_hover_text(hint).clicked() {
            look_again();
        }
    }
    for channel in channels {
        channel.within = within;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_to_hide_are_read_as_they_are_shown() {
        for text in ["", "-9999", "-9999; 250 to 255", "-3 to -1.5; 0.1"] {
            assert_eq!(hidden_text(&hidden_values(text).unwrap()), text);
        }
        assert_eq!(
            hidden_text(&hidden_values(" 1;;  2   to 3 ;").unwrap()),
            "1; 2 to 3"
        );
        for text in ["none", "3 to 1", "1 to", "1, 2", "NaN", "inf"] {
            assert!(hidden_values(text).is_none(), "{text}");
        }
        assert!(hidden_values(&"1;".repeat(MOST_HIDDEN + 1)).is_none());
    }
}
