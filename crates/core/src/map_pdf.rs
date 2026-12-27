//! A map item written into a PDF: its rasters and basemaps as pictures, and its points, lines, polygons, contour lines and
//! labels as paths and text, each layer over those below it as in a picture of the map.

use std::io::Write;

use crate::error::{Error, Result};
use crate::labels::{Labels, PlacedLabel};
use crate::map_picture::{Drawn, MOST_PIXELS, draw_map};
use crate::pdf::{Ops, Pdf, PdfCanvas};
use crate::placed::{Area, PlacedRaster};
use crate::style::{ContourLines, Style};

/// The longest side of a piece of a picture, in pixels. A map is written as pictures of pieces side by side, so that one
/// larger than a picture may be has no limit, and each piece takes at most 64 MB of memory while it is drawn.
const PIECE: usize = 4096;

/// How far beyond the map shapes are kept, in pixels: where they are cut is never seen.
const BEYOND: f64 = 4.0;

/// Writes the layers of a map, from the bottom up, as they lie in `width` by `height` pixels that show `area`. The
/// operators place them in those pixels, from the top left. Says too whether a picture in it is rough.
pub(crate) fn write_map<W: Write>(
    pdf: &mut Pdf<W>,
    layers: &[Drawn],
    area: Area,
    width: usize,
    height: usize,
) -> Result<(Ops, bool)> {
    let size = Size {
        area,
        width,
        height,
    };
    // Rasters with contour lines are drawn as pictures without them: the lines are paths.
    let without_lines: Vec<Option<Style>> = (layers.iter())
        .map(|layer| match layer {
            Drawn::Raster { style, .. } if style.contours.is_some() => Some(Style {
                contours: None,
                ..(*style).clone()
            }),
            _ => None,
        })
        .collect();
    let mut ops = Ops::default();
    let mut is_rough = false;
    // Layers drawn together as one picture.
    let mut run: Vec<Drawn> = Vec::new();
    for (layer, without_lines) in layers.iter().zip(&without_lines) {
        match (*layer, without_lines) {
            (
                Drawn::Raster {
                    raster,
                    style,
                    opacity,
                    shade,
                },
                Some(without_lines),
            ) => {
                is_rough |= pictures(pdf, &mut ops, &run, size)?;
                run.clear();
                let alone = Drawn::Raster {
                    raster,
                    style: without_lines,
                    opacity: 1.0,
                    shade,
                };
                let mut inner = Ops::default();
                is_rough |= pictures(pdf, &mut inner, &[alone], size)?;
                contour_lines(pdf, &mut inner, raster, style, size).map_err(|error| {
                    let file = &raster.raster().info().path;
                    error.context(format_args!("cannot draw {}", file.display()))
                })?;
                lay(pdf, &mut ops, &inner, opacity, size)?;
            }
            (
                Drawn::Vector {
                    features,
                    style,
                    opacity,
                    left_out,
                },
                _,
            ) => {
                is_rough |= pictures(pdf, &mut ops, &run, size)?;
                run.clear();
                // A map larger than a picture may be places them in fewer pixels, as large on paper.
                let fewer = size.for_labels();
                let labels = match style.label.is_some() {
                    true => {
                        let style = style.clone().in_pixels(1.0 / fewer.factor as f32);
                        let labels = features.labels_leaving_out(
                            &style,
                            area,
                            fewer.width,
                            fewer.height,
                            left_out,
                        )?;
                        (!labels.is_empty()).then_some(labels)
                    }
                    false => None,
                };
                let mut inner = Ops::default();
                let mut canvas = PdfCanvas::new(pdf, &mut inner, size.bounds());
                features.draw_on(&mut canvas, style, area, (width, height), left_out);
                canvas.finish().map_err(written)?;
                if let Some(labels) = &labels {
                    draw_labels(pdf, &mut inner, labels, size, fewer)?;
                }
                lay(pdf, &mut ops, &inner, opacity, size)?;
            }
            _ => run.push(*layer),
        }
    }
    is_rough |= pictures(pdf, &mut ops, &run, size)?;
    Ok((ops, is_rough))
}

/// The pixels of a map, and what they show.
#[derive(Clone, Copy)]
struct Size {
    area: Area,
    width: usize,
    height: usize,
}

impl Size {
    /// Its pixels and [`BEYOND`] more on each side: left, top, right and bottom.
    fn bounds(&self) -> [f64; 4] {
        [
            -BEYOND,
            -BEYOND,
            self.width as f64 + BEYOND,
            self.height as f64 + BEYOND,
        ]
    }

    /// What `width` by `height` of its pixels show from the pixel `left`, `top`.
    fn part(&self, (left, top): (usize, usize), (width, height): (usize, usize)) -> Area {
        let across =
            |pixel: usize| self.area.west + self.area.width() * pixel as f64 / self.width as f64;
        let down =
            |pixel: usize| self.area.north - self.area.height() * pixel as f64 / self.height as f64;
        Area {
            west: across(left),
            east: across(left + width),
            north: down(top),
            south: down(top + height),
        }
    }

    /// The pixels that labels are given their places in: as many as it has, or as many as a picture may have, as many times
    /// fewer each way.
    fn for_labels(&self) -> Fewer {
        let pixels = self.width.saturating_mul(self.height);
        let factor = (pixels as f64 / MOST_PIXELS as f64).sqrt().max(1.0);
        Fewer {
            factor,
            width: ((self.width as f64 / factor) as usize).max(1),
            height: ((self.height as f64 / factor) as usize).max(1),
        }
    }

    /// Its pixels in pieces of at most [`PIECE`] a side, from the top left: the first pixel of each, and its size.
    fn pieces(&self) -> Vec<((usize, usize), (usize, usize))> {
        let mut pieces = Vec::new();
        for top in (0..self.height).step_by(PIECE) {
            for left in (0..self.width).step_by(PIECE) {
                let size = (PIECE.min(self.width - left), PIECE.min(self.height - top));
                pieces.push(((left, top), size));
            }
        }
        pieces
    }
}

/// Fewer pixels than a map has, each `factor` of its pixels across and down.
#[derive(Clone, Copy)]
struct Fewer {
    factor: f64,
    width: usize,
    height: usize,
}

fn written(error: std::io::Error) -> Error {
    Error::new(error.to_string())
}

/// Lays what `inner` draws over what lies below, at an opacity: at once, so that where its parts meet nothing gets darker.
fn lay<W: Write>(
    pdf: &mut Pdf<W>,
    ops: &mut Ops,
    inner: &Ops,
    opacity: f32,
    size: Size,
) -> Result<()> {
    if inner.is_empty() {
        return Ok(());
    }
    if opacity >= 1.0 {
        ops.append(inner);
        return Ok(());
    }
    (pdf.group(ops, inner, size.bounds(), opacity)).map_err(written)
}

/// Writes the picture of layers drawn over each other, in pieces. Each piece but the last of a row or a column reaches a
/// pixel under the next one, so that no hairline of what lies below shows where they meet. Says whether one is rough.
fn pictures<W: Write>(
    pdf: &mut Pdf<W>,
    ops: &mut Ops,
    layers: &[Drawn],
    size: Size,
) -> Result<bool> {
    if layers.is_empty() {
        return Ok(false);
    }
    let mut is_rough = false;
    for ((left, top), (width, height)) in size.pieces() {
        let width = width + usize::from(left + width < size.width);
        let height = height + usize::from(top + height < size.height);
        let part = size.part((left, top), (width, height));
        let drawing = draw_map(layers, part, width, height)?;
        is_rough |= drawing.is_rough;
        let place = (left as f64, top as f64, width as f64, height as f64);
        (pdf.picture(ops, &drawing.picture, place, true)).map_err(written)?;
    }
    Ok(is_rough)
}

/// Writes the contour lines of a raster as paths, traced a piece at a time, and their labels as text.
fn contour_lines<W: Write>(
    pdf: &mut Pdf<W>,
    ops: &mut Ops,
    raster: &PlacedRaster,
    style: &Style,
    size: Size,
) -> Result<()> {
    let Some(lines) = &style.contours else {
        return Ok(());
    };
    for ((left, top), (width, height)) in size.pieces() {
        let piece = Size {
            area: size.part((left, top), (width, height)),
            width,
            height,
        };
        let mut inner = Ops::default();
        let mut canvas = PdfCanvas::new(pdf, &mut inner, piece.bounds());
        let drawn = raster.draw_contours_on(&mut canvas, style, piece.area, (width, height));
        canvas.finish().map_err(written)?;
        drawn?;
        if !inner.is_empty() {
            ops.raw("q");
            ops.op(&[1.0, 0.0, 0.0, 1.0, left as f64, top as f64], "cm");
            ops.append(&inner);
            ops.raw("Q");
        }
    }
    // The labels have their places in the whole map at once, so that none is cut where two pieces meet.
    let pixel = size.area.width() / size.width as f64;
    let Some(interval) = raster.contour_interval(style, pixel)? else {
        return Ok(());
    };
    let fewer = size.for_labels();
    let label_size = ContourLines::LABEL_SIZE * lines.scale / fewer.factor as f32;
    let placed = raster.contour_labels(
        style,
        interval,
        size.area,
        (fewer.width, fewer.height),
        label_size,
    )?;
    if let Some(labels) = placed {
        draw_labels(pdf, ops, &labels, size, fewer)?;
    }
    Ok(())
}

/// Writes labels placed in fewer pixels than the map has over it, made as much larger.
fn draw_labels<W: Write>(
    pdf: &mut Pdf<W>,
    ops: &mut Ops,
    labels: &Labels,
    size: Size,
    fewer: Fewer,
) -> Result<()> {
    let mut inner = Ops::default();
    let mut canvas = PdfCanvas::new(pdf, &mut inner, [0.0; 4]);
    let all: Vec<&PlacedLabel> = labels.placed.iter().collect();
    labels.draw_on(&mut canvas, &all, (0.0, 0.0));
    canvas.finish().map_err(written)?;
    if inner.is_empty() {
        return Ok(());
    }
    let (across, down) = (
        size.width as f64 / fewer.width as f64,
        size.height as f64 / fewer.height as f64,
    );
    let is_scaled = across != 1.0 || down != 1.0;
    if is_scaled {
        ops.raw("q");
        ops.op(&[across, 0.0, 0.0, down, 0.0, 0.0], "cm");
    }
    ops.append(&inner);
    if is_scaled {
        ops.raw("Q");
    }
    Ok(())
}
