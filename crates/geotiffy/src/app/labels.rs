//! The labels of vector layers, and of the heavier contour lines of rasters, on the map. Text in tiles would shrink and jump
//! as the tiles are shown smaller and larger between the steps of zooming, so each labelled layer has one picture of its
//! labels, drawn for the view at the pixels of the screen. Until the picture of a new view is ready, the last one moves
//! with the map.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Shape, pos2};
use geotiffy_core::{
    Area, ContourLines, Crs, Labels, LayerId, Picture, PlacedFeatures, PlacedRaster, Style,
    VectorStyle,
};

use super::files::LayerFile;
use super::jobs::Job;
use super::reader::Version;
use super::view::View;

/// What the labels in a view came to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub shown: usize,
    /// Those that would lie over others.
    pub left_out: usize,
    /// Those with letters that the font lacks.
    pub with_unknown_letters: usize,
}

/// What the panel "Style" is told of the labels of a layer: their counts, or why they could not be drawn.
pub type Told = Result<Counts, String>;

/// What a picture of labels is drawn for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Wanted {
    /// Of what the layer is drawn from: its features, where they lie, and its look.
    version: Version,
    area: Area,
    /// In pixels of the screen. With more of them to a point of the window, the text has more too.
    size: (usize, usize),
    /// For contour lines: how wide a pixel of the tiles is on the map, which their difference follows.
    pixel: f64,
}

struct Drawn {
    of: Wanted,
    /// `None` when the view has no labels.
    texture: Option<egui::TextureHandle>,
    result: Told,
}

type Work = Result<(Counts, Option<Picture>), String>;

#[derive(Default)]
struct OfLayer {
    drawn: Option<Drawn>,
    job: Option<(Wanted, Job<Work>)>,
}

/// What draws one layer's labels.
pub struct From<'a> {
    pub of: Labelled<'a>,
    pub version: Version,
    pub opacity: f32,
}

pub enum Labelled<'a> {
    /// Its features on the map, and their look in points of the window.
    Features {
        features: &'a Arc<PlacedFeatures>,
        style: &'a VectorStyle,
    },
    /// The heavier contour lines of a raster, in tiles whose pixels are `pixel` wide on the map.
    Contours {
        file: &'a LayerFile,
        map: Option<&'a Crs>,
        style: &'a Style,
        pixel: f64,
    },
}

/// What labels come to, and their picture when there are any.
fn pictured(labels: &Labels) -> (Counts, Option<Picture>) {
    let counts = Counts {
        shown: labels.placed.len(),
        left_out: labels.left_out,
        with_unknown_letters: labels.with_unknown_letters,
    };
    (counts, (!labels.is_empty()).then(|| labels.picture()))
}

#[derive(Default)]
pub struct MapLabels {
    layers: HashMap<LayerId, OfLayer>,
}

impl MapLabels {
    /// Forgets the layers that have no labels to show any more: those without labels, hidden ones, and those that are gone.
    pub fn keep_only(&mut self, labelled: &[LayerId]) {
        self.layers.retain(|layer, _| labelled.contains(layer));
    }

    /// How many labels the layer has in the view that was last drawn, or why they could not be drawn.
    pub fn counts(&self, layer: LayerId) -> Option<&Told> {
        Some(&self.layers.get(&layer)?.drawn.as_ref()?.result)
    }

    /// Whether no labels are being drawn.
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.layers.values().all(|layer| layer.job.is_none())
    }

    /// The part of the map that the labels of a layer were last drawn for, and whether there is a picture of them.
    #[cfg(test)]
    pub fn drawn(&self, layer: LayerId) -> Option<(Area, bool)> {
        let drawn = self.layers.get(&layer)?.drawn.as_ref()?;
        Some((drawn.of.area, drawn.texture.is_some()))
    }

    /// The labels of a layer as they are drawn now, and starts drawing them for this view when they are of another.
    pub fn draw(
        &mut self,
        layer: LayerId,
        from: From,
        (window, view): (Rect, View),
        context: &egui::Context,
    ) -> Option<Shape> {
        let of_layer = self.layers.entry(layer).or_default();
        if let Some((of, job)) = &of_layer.job
            && let Some(result) = job.result()
        {
            let result = result.unwrap_or_else(|| Err("The labels could not be drawn.".to_owned()));
            let (result, picture) = match result {
                Ok((counts, picture)) => (Ok(counts), picture),
                Err(message) => (Err(message), None),
            };
            let texture = picture.map(|picture| {
                let size = [picture.width, picture.height];
                let image = egui::ColorImage::from_rgba_unmultiplied(size, &picture.rgba);
                context.load_texture("labels", image, egui::TextureOptions::LINEAR)
            });
            of_layer.drawn = Some(Drawn {
                of: *of,
                texture,
                result,
            });
            of_layer.job = None;
        }
        let pixels_per_point = context.pixels_per_point();
        let pixels = window.size() * pixels_per_point;
        let wanted = Wanted {
            version: from.version,
            area: view.area(window),
            size: (pixels.x.round() as usize, pixels.y.round() as usize),
            pixel: match from.of {
                Labelled::Features { .. } => 0.0,
                Labelled::Contours { pixel, .. } => pixel,
            },
        };
        let is_drawn = of_layer.drawn.as_ref().is_some_and(|it| it.of == wanted);
        // One at a time: while the map moves, the next begins when the last has ended, with the view of that moment.
        if !is_drawn && of_layer.job.is_none() && wanted.size.0 > 0 && wanted.size.1 > 0 {
            let job = match from.of {
                Labelled::Features { features, style } => {
                    let features = features.clone();
                    let style = super::vectors::in_pixels(style.clone(), pixels_per_point);
                    Job::start(context, move || {
                        let (width, height) = wanted.size;
                        let labels = features
                            .labels(&style, wanted.area, width, height)
                            .map_err(|error| error.to_string())?;
                        Ok(pictured(&labels))
                    })
                }
                Labelled::Contours {
                    file, map, style, ..
                } => {
                    let (file, map, style) = (file.clone(), map.cloned(), style.clone());
                    let size = ContourLines::LABEL_SIZE * pixels_per_point;
                    Job::start(context, move || {
                        let (_in_use, raster) = file.open()?;
                        let raster = PlacedRaster::new(raster, map.as_ref());
                        let labels = raster.and_then(|raster| {
                            let Some(interval) = raster.contour_interval(&style, wanted.pixel)?
                            else {
                                return Ok(None);
                            };
                            raster.contour_labels(&style, interval, wanted.area, wanted.size, size)
                        });
                        let labels = labels.map_err(|error| error.to_string())?;
                        Ok(labels.map_or((Counts::default(), None), |labels| pictured(&labels)))
                    })
                }
            };
            of_layer.job = Some((wanted, job));
        }
        let drawn = of_layer.drawn.as_ref()?;
        let texture = drawn.texture.as_ref()?;
        // Labels of another look or of other features are not shown where the layer lies now.
        if drawn.of.version != from.version {
            return None;
        }
        let area = drawn.of.area;
        let place = Rect::from_two_pos(
            view.to_window(window, (area.west, area.north)),
            view.to_window(window, (area.east, area.south)),
        );
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let tint = Color32::from_white_alpha((from.opacity * 255.0).round() as u8);
        Some(Shape::image(texture.id(), place, whole, tint))
    }
}
