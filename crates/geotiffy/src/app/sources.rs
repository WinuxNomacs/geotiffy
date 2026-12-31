//! The layers that the panels can use, with their files.

use std::collections::HashMap;

use eframe::egui::Ui;
use geotiffy_core::{Colours, HeightsFrom, LayerData, LayerId, Map, RasterInfo, Style};

use super::Shown;
use super::files::LayerFile;
use super::ground::{Likeness, likeliest};
use super::styling::{band_name, choice};

/// The file of a layer, as it is now.
#[derive(Clone)]
pub struct Source {
    pub layer: LayerId,
    pub file: LayerFile,
    /// Changes when the file is read again.
    pub version: u64,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        (self.layer, self.version) == (other.layer, other.version)
    }
}

/// A layer whose values can be used.
pub struct Candidate<'a> {
    pub source: Source,
    pub name: &'a str,
    pub is_visible: bool,
    /// Whether it has a place on the map.
    pub is_placed: bool,
    pub info: &'a RasterInfo,
    pub style: &'a Style,
    /// What the user says its heights count from, for a file that does not say it.
    pub said: Option<HeightsFrom>,
    pub likeness: Likeness,
    /// Whether it is the ground of the map.
    pub is_ground: bool,
}

impl Candidate<'_> {
    pub fn layer(&self) -> LayerId {
        self.source.layer
    }

    /// The first band that the map shows of it.
    pub fn band(&self) -> usize {
        self.style.bands().first().copied().unwrap_or(1)
    }

    /// Whether the map shows one band of it whose values can be compared, and not a photo or classes.
    pub fn shows_heights(&self) -> bool {
        let colours = &self.style.colours;
        matches!(
            colours,
            Colours::Ramp { .. } | Colours::Classes(_) | Colours::Relief { .. }
        )
    }
}

/// A layer that the user picks from a list, and one of its bands.
#[derive(Default)]
pub struct Pick {
    pub layer: Option<LayerId>,
    band: Option<(LayerId, usize)>,
}

impl Pick {
    /// The picked one, or else the uppermost one on the map. Never the one to leave out.
    pub fn chosen<'a, 'b>(
        &self,
        rasters: &'a [Candidate<'b>],
        without: Option<LayerId>,
    ) -> Option<&'a Candidate<'b>> {
        let all = || rasters.iter().filter(|it| Some(it.layer()) != without);
        (all().find(|it| Some(it.layer()) == self.layer))
            .or_else(|| all().find(|it| it.is_visible))
            .or_else(|| all().next())
    }

    /// The same for heights: the picked one, or else the ground of the map, or what looks most like heights.
    pub fn chosen_heights<'a, 'b>(
        &self,
        rasters: &'a [Candidate<'b>],
        without: Option<LayerId>,
    ) -> Option<&'a Candidate<'b>> {
        let all = || rasters.iter().filter(|it| Some(it.layer()) != without);
        (all().find(|it| Some(it.layer()) == self.layer))
            .or_else(|| all().find(|it| it.is_ground))
            .or_else(|| likeliest(all()))
            .or_else(|| self.chosen(rasters, without))
    }

    pub fn band(&self, raster: &Candidate) -> usize {
        let is_there = |&(layer, band): &(LayerId, usize)| {
            layer == raster.layer() && band <= raster.info.bands.len()
        };
        let chosen = self.band.filter(is_there);
        chosen.map_or_else(|| raster.band(), |(_, band)| band)
    }

    pub fn choose_layer(
        &mut self,
        ui: &mut Ui,
        label: &str,
        rasters: &[Candidate],
        without: Option<LayerId>,
    ) {
        let Some(chosen) = self.chosen(rasters, without) else {
            return;
        };
        self.layer = Some(chosen.layer());
        self.list(ui, label, chosen, rasters, without);
    }

    fn list(
        &mut self,
        ui: &mut Ui,
        label: &str,
        chosen: &Candidate,
        rasters: &[Candidate],
        without: Option<LayerId>,
    ) {
        // A list of one says nothing, but for the name of a layer that is not the one in use.
        if rasters.len() > 1 {
            let mut picked = chosen.layer();
            choice(ui, label, chosen.name, |ui| {
                for other in rasters.iter().filter(|it| Some(it.layer()) != without) {
                    ui.selectable_value(&mut picked, other.layer(), other.name);
                }
            });
            if picked != chosen.layer() {
                self.layer = Some(picked);
            }
        }
    }

    /// A layer with heights, and its band where there are several. Until the user picks one, it follows the ground of the map.
    pub fn choose_heights(
        &mut self,
        ui: &mut Ui,
        label: &str,
        band_label: &str,
        rasters: &[Candidate],
        without: Option<LayerId>,
    ) {
        if let Some(chosen) = self.chosen_heights(rasters, without) {
            self.list(ui, label, chosen, rasters, without);
        }
        if let Some(chosen) = self.chosen_heights(rasters, without) {
            self.choose_band(ui, band_label, chosen);
        }
    }

    /// The layer, and its band where there are several.
    pub fn choose(
        &mut self,
        ui: &mut Ui,
        label: &str,
        band_label: &str,
        rasters: &[Candidate],
        without: Option<LayerId>,
    ) {
        self.choose_layer(ui, label, rasters, without);
        if let Some(chosen) = self.chosen(rasters, without) {
            self.choose_band(ui, band_label, chosen);
        }
    }

    /// The band, where there are several.
    pub fn choose_band(&mut self, ui: &mut Ui, band_label: &str, chosen: &Candidate) {
        if chosen.info.bands.len() > 1 {
            let mut band = self.band(chosen);
            choice(ui, band_label, &band_name(chosen.info, band), |ui| {
                for number in 1..=chosen.info.bands.len() {
                    ui.selectable_value(&mut band, number, band_name(chosen.info, number));
                }
            });
            self.band = Some((chosen.layer(), band));
        }
    }
}

/// Turns stored values into what they stand for, which is what a click on the map shows.
pub fn conversion(info: &RasterInfo, band: usize) -> (f64, f64) {
    let band = info.bands.get(band - 1);
    band.map_or((1.0, 0.0), |band| band.conversion)
}

/// The layers with a raster, from the top down. `ground` is the one that is the ground of the map.
pub fn candidates<'a>(
    map: &'a Map,
    shown: &HashMap<LayerId, Shown>,
    ground: Option<LayerId>,
) -> Vec<Candidate<'a>> {
    let layers = map.layers().iter().filter_map(|layer| {
        let (LayerData::Raster(raster), Some(shown)) = (&layer.data, shown.get(&layer.id())) else {
            return None;
        };
        Some(Candidate {
            source: Source {
                layer: layer.id(),
                file: shown.file.clone(),
                version: shown.version.file,
            },
            name: &layer.name,
            is_visible: layer.is_visible,
            is_placed: shown.position.is_ok(),
            info: &raster.info,
            style: &raster.style,
            said: layer.heights_from,
            likeness: Likeness::of(&layer.name, &raster.info, raster.live.as_ref()),
            is_ground: Some(layer.id()) == ground,
        })
    });
    layers.collect()
}
