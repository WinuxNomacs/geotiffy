//! A picture of a map, as a file.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use crate::basemap::{Basemap, Tiles};
use crate::error::{Error, Result};
use crate::labels::Labels;
use crate::new_file::NewFile;
use crate::picture::Picture;
use crate::placed::{Area, Drawing, PlacedRaster};
use crate::placed_features::{PlacedFeatures, VectorStyle};
use crate::relief::Shade;
use crate::style::{ContourLines, Style};

/// A layer that is part of the picture. Opacity goes from 0, which is see-through, to 1.
#[derive(Clone, Copy)]
pub enum Drawn<'a> {
    Raster {
        raster: &'a PlacedRaster,
        style: &'a Style,
        opacity: f32,
        /// Heights whose light falls on its colours.
        shade: Option<(&'a PlacedRaster, Shade)>,
    },
    /// The tiles of one level, which must hold all that the picture shows of it.
    Basemap {
        basemap: &'a Basemap,
        level: u8,
        tiles: &'a Tiles,
        opacity: f32,
    },
    /// Points, lines and polygons, without the features that `left_out` says yes to, by their number.
    Vector {
        features: &'a PlacedFeatures,
        style: &'a VectorStyle,
        opacity: f32,
        left_out: &'a [bool],
    },
    /// Another layer, of which only what lies in `within` is shown.
    Part { of: &'a Drawn<'a>, within: Area },
}

/// The most pixels drawn at once.
pub(crate) const STRIP: usize = 4 * 1024 * 1024;

/// The most pixels in the whole picture: 400 MB of memory.
pub(crate) const MOST_PIXELS: usize = 100 * 1000 * 1000;

/// Draws rasters over each other, the first one at the bottom. Where there is no data the picture is see-through.
pub fn draw_map(layers: &[Drawn], area: Area, width: usize, height: usize) -> Result<Drawing> {
    let is_possible = width
        .checked_mul(height)
        .is_some_and(|pixels| pixels > 0 && pixels <= MOST_PIXELS);
    if !is_possible {
        return Err(Error::new(format!(
            "cannot make a picture of {width} x {height} pixels"
        )));
    }
    let labels = labels_of(layers, area, width, height)?;
    let mut rgba = vec![0; width * height * 4];
    let mut is_rough = false;
    let rows = (STRIP / width).max(1);
    for (index, strip) in rgba.chunks_mut(rows * width * 4).enumerate() {
        let top = index * rows;
        let bottom = top + strip.len() / (width * 4);
        let at = |row: usize| area.north - area.height() * row as f64 / height as f64;
        let part = Area {
            north: at(top),
            south: at(bottom),
            ..area
        };
        for (layer, labels) in layers.iter().zip(&labels) {
            let labels = labels.as_ref().map(|labels| (labels, (0, top as i64)));
            is_rough |= layer.draw(strip, part, width, bottom - top, labels)?;
        }
    }
    Ok(Drawing {
        picture: Picture {
            width,
            height,
            rgba,
        },
        is_rough,
    })
}

/// The labels of each layer in a whole picture, which can then be drawn in parts: none is cut where two parts meet.
pub(crate) fn labels_of(
    layers: &[Drawn],
    area: Area,
    width: usize,
    height: usize,
) -> Result<Vec<Option<Labels>>> {
    let labels = layers.iter().map(|layer| layer.labels(area, width, height));
    labels.collect()
}

/// Draws a part of a map in at most [`STRIP`] pixels. `labels` are those of a larger picture, as [`labels_of`] gives them, in
/// which the part begins at the column and row `corner`.
pub(crate) fn draw_part(
    layers: &[Drawn],
    labels: &[Option<Labels>],
    corner: (i64, i64),
    part: Area,
    width: usize,
    height: usize,
) -> Result<Drawing> {
    assert!(width * height <= STRIP);
    let mut rgba = vec![0; width * height * 4];
    let mut is_rough = false;
    for (layer, labels) in layers.iter().zip(labels) {
        let labels = labels.as_ref().map(|labels| (labels, corner));
        is_rough |= layer.draw(&mut rgba, part, width, height, labels)?;
    }
    let picture = Picture {
        width,
        height,
        rgba,
    };
    Ok(Drawing { picture, is_rough })
}

impl Drawn<'_> {
    /// The labels of the layer in a picture of `area`. `None` for a layer without any.
    fn labels(&self, area: Area, width: usize, height: usize) -> Result<Option<Labels>> {
        match *self {
            Drawn::Vector {
                features,
                style,
                left_out,
                ..
            } if style.label.is_some() => {
                let labels = features.labels_leaving_out(style, area, width, height, left_out)?;
                Ok((!labels.is_empty()).then_some(labels))
            }
            Drawn::Raster { raster, style, .. } => {
                let labels = || {
                    let interval = raster.contour_interval(style, area.width() / width as f64)?;
                    let Some(interval) = interval else {
                        return Ok(None);
                    };
                    let scale = style.contours.as_ref().map_or(1.0, |lines| lines.scale);
                    let size = ContourLines::LABEL_SIZE * scale;
                    raster.contour_labels(style, interval, area, (width, height), size)
                };
                labels().map_err(|error: Error| {
                    let file = &raster.raster().info().path;
                    error.context(format_args!("cannot draw {}", file.display()))
                })
            }
            Drawn::Part { of, .. } => of.labels(area, width, height),
            _ => Ok(None),
        }
    }

    /// Draws the layer over a picture of `area`, which begins at a column and a row of the whole picture that its labels
    /// were placed in, and says whether it is rough.
    fn draw(
        &self,
        below: &mut [u8],
        area: Area,
        width: usize,
        height: usize,
        labels: Option<(&Labels, (i64, i64))>,
    ) -> Result<bool> {
        match *self {
            Drawn::Raster {
                raster,
                style,
                opacity,
                shade,
            } => {
                let cannot = |raster: &PlacedRaster, error: Error| {
                    let file = &raster.raster().info().path;
                    error.context(format_args!("cannot draw {}", file.display()))
                };
                let mut drawing = (raster.draw(style, area, width, height))
                    .map_err(|error| cannot(raster, error))?;
                let mut is_rough = drawing.is_rough;
                if let Some((heights, shade)) = &shade {
                    is_rough |= (heights.shade(&mut drawing.picture, shade, area))
                        .map_err(|error| cannot(heights, error))?;
                }
                (raster.draw_contours(&mut drawing.picture, style, area))
                    .map_err(|error| cannot(raster, error))?;
                if let Some((labels, corner)) = labels {
                    labels.print_part(&mut drawing.picture.rgba, corner, width, height);
                }
                lay_over(below, &drawing.picture.rgba, opacity);
                Ok(is_rough)
            }
            Drawn::Basemap {
                basemap,
                level,
                tiles,
                opacity,
            } => {
                let picture = basemap.draw(area, width, height, level, tiles);
                let picture = picture.map_err(|error| {
                    let name = &basemap.service().name;
                    error.context(format_args!("cannot draw the basemap {name}"))
                })?;
                lay_over(below, &picture.rgba, opacity);
                Ok(false)
            }
            Drawn::Vector {
                features,
                style,
                opacity,
                left_out,
            } => {
                let picture = features.draw_leaving_out(style, area, width, height, left_out);
                let mut picture = picture.map_err(|error| {
                    let file = &features.features().info().path;
                    error.context(format_args!("cannot draw {}", file.display()))
                })?;
                if let Some((labels, corner)) = labels {
                    labels.print_part(&mut picture.rgba, corner, width, height);
                }
                lay_over(below, &picture.rgba, opacity);
                Ok(false)
            }
            Drawn::Part { of, within } => {
                let before = below.to_vec();
                let is_rough = of.draw(below, area, width, height, labels)?;
                // The first pixel whose middle lies beyond an edge, so that two parts side by side share none.
                let beyond = |distance: f64, whole: f64, count: usize| {
                    let first = (distance / whole * count as f64 - 0.5).ceil();
                    first.clamp(0.0, count as f64) as usize
                };
                let column = |x: f64| beyond(x - area.west, area.width(), width);
                let row = |y: f64| beyond(area.north - y, area.height(), height);
                let columns = column(within.west)..column(within.east);
                let rows = row(within.north)..row(within.south);
                let pixels = below.as_chunks_mut::<4>().0.iter_mut();
                for (index, (pixel, before)) in pixels.zip(before.as_chunks::<4>().0).enumerate() {
                    let is_inside =
                        columns.contains(&(index % width)) && rows.contains(&(index / width));
                    if !is_inside {
                        *pixel = *before;
                    }
                }
                Ok(is_rough)
            }
        }
    }
}

fn lay_over(below: &mut [u8], above: &[u8], opacity: f32) {
    let opacity = opacity.clamp(0.0, 1.0);
    let (below, above) = (below.as_chunks_mut::<4>().0, above.as_chunks::<4>().0);
    for (below, above) in below.iter_mut().zip(above) {
        let over = f32::from(above[3]) / 255.0 * opacity;
        if over >= 1.0 || below[3] == 0 {
            *below = *above;
            below[3] = (over * 255.0).round() as u8;
            continue;
        }
        let under = f32::from(below[3]) / 255.0 * (1.0 - over);
        let whole = over + under;
        for channel in 0..3 {
            let mixed = f32::from(above[channel]) * over + f32::from(below[channel]) * under;
            below[channel] = (mixed / whole).round() as u8;
        }
        below[3] = (whole * 255.0).round() as u8;
    }
}

/// What the system said, without the words of the library around it.
fn system_error(error: png::EncodingError) -> io::Error {
    match error {
        png::EncodingError::IoError(error) => error,
        error => error.into(),
    }
}

impl Picture {
    /// Writes the picture as a PNG file. `sources` are the files it shows: it never replaces one of them.
    pub fn save_png(&self, file: &Path, sources: &[&Path], overwrite: bool) -> Result<()> {
        self.save_png_credited(file, sources, overwrite, &[])
    }

    /// The same, with the credits of the services whose tiles it shows written into it, as its copyright.
    pub fn save_png_credited(
        &self,
        file: &Path,
        sources: &[&Path],
        overwrite: bool,
        credits: &[String],
    ) -> Result<()> {
        let save = || {
            if !(file.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("png")) {
                return Err(Error::new("its name must end in .png"));
            }
            let new = NewFile::create(file, sources, overwrite)?;
            let writer =
                File::create_new(new.path()).map_err(|error| Error::new(error.to_string()))?;
            self.write_png(writer, credits)
                .map_err(|error| Error::new(error.to_string()))?;
            new.finish()
        };
        save()
            .map_err(|error: Error| error.context(format_args!("cannot write {}", file.display())))
    }

    /// A PNG file without a band of opacity where nothing is see-through.
    pub(crate) fn write_small_png(&self, file: impl Write) -> io::Result<()> {
        let pixels = self.rgba.as_chunks::<4>().0;
        if pixels.iter().any(|pixel| pixel[3] != 255) {
            return self.write_png(file, &[]);
        }
        let colours: Vec<u8> = (pixels.iter())
            .flat_map(|&[red, green, blue, _]| [red, green, blue])
            .collect();
        let mut encoder = png::Encoder::new(file, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(system_error)?;
        writer.write_image_data(&colours).map_err(system_error)?;
        writer.finish().map_err(system_error)
    }

    pub(crate) fn write_png(&self, file: impl Write, credits: &[String]) -> io::Result<()> {
        let too_large = |_| io::Error::other("the picture is too large");
        let (width, height) = (
            u32::try_from(self.width).map_err(too_large)?,
            u32::try_from(self.height).map_err(too_large)?,
        );
        let mut file = BufWriter::new(file);
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        if !credits.is_empty() {
            (encoder.add_itxt_chunk("Copyright".into(), credits.join("; ")))
                .map_err(system_error)?;
        }
        let mut writer = encoder.write_header().map_err(system_error)?;
        writer.write_image_data(&self.rgba).map_err(system_error)?;
        writer.finish().map_err(system_error)?;
        // Dropping it would hide that the last part could not be written.
        file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_of_map_tiles_carries_the_credits_of_their_services() {
        let picture = Picture {
            width: 2,
            height: 1,
            rgba: vec![255; 8],
        };
        let credits = [
            "© OpenStreetMap contributors".to_owned(),
            "© mine".to_owned(),
        ];
        let mut written = Vec::new();
        picture.write_png(&mut written, &credits).unwrap();
        let decoder = png::Decoder::new(io::Cursor::new(&written));
        let reader = decoder.read_info().unwrap();
        let texts: Vec<(String, String)> = (reader.info().utf8_text.iter())
            .map(|chunk| (chunk.keyword.clone(), chunk.get_text().unwrap()))
            .collect();
        let expected = (
            "Copyright".to_owned(),
            "© OpenStreetMap contributors; © mine".to_owned(),
        );
        assert_eq!(texts, [expected]);
        let mut plain = Vec::new();
        picture.write_png(&mut plain, &[]).unwrap();
        let decoder = png::Decoder::new(io::Cursor::new(&plain));
        assert!(decoder.read_info().unwrap().info().utf8_text.is_empty());
    }

    #[test]
    fn layers_are_mixed_by_their_opacity() {
        let mix = |below: [u8; 4], above: [u8; 4], opacity: f32| {
            let mut below = below;
            lay_over(&mut below, &above, opacity);
            below
        };
        let (black, white, nothing) = ([0, 0, 0, 255], [255; 4], [0; 4]);
        assert_eq!(mix(black, white, 1.0), white);
        assert_eq!(mix(black, white, 0.0), black);
        assert_eq!(mix(black, white, 0.5), [128, 128, 128, 255]);
        assert_eq!(mix(black, nothing, 1.0), black);
        assert_eq!(mix(nothing, white, 0.5), [255, 255, 255, 128]);
        // Half of what shows through half of it: a quarter is see-through.
        assert_eq!(mix([0, 0, 0, 128], white, 0.5), [170, 170, 170, 192]);
    }

    /// Takes only so many bytes, as a full disk does.
    struct Full(usize);

    impl Write for Full {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > self.0 {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.0 -= bytes.len();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_disk_that_is_full_at_any_point_is_an_error() {
        let mut state = 1_u32;
        let mut noise = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        let picture = Picture {
            width: 64,
            height: 64,
            rgba: (0..64 * 64 * 4).map(|_| noise()).collect(),
        };
        let mut whole = Vec::new();
        picture.write_png(&mut whole, &[]).unwrap();
        assert!(whole.len() > 12_000);
        for room in [0, 10, 5000, whole.len() - 1] {
            let error = picture.write_png(Full(room), &[]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::StorageFull, "{room}");
        }
        picture.write_png(Full(whole.len()), &[]).unwrap();
    }
}
