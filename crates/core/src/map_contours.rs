//! Contour lines over the colours of a raster on a map. Each picture reads the values of the band where it lies and a little
//! around it, so that the lines of pictures side by side meet at their edges.

use crate::canvas::{Canvas, Pixels};
use crate::contours::{Levels, trace};
use crate::error::Result;
use crate::feature_colours::Quantity;
use crate::identify::number_text;
use crate::labels::{Label, Labels, along_lines};
use crate::picture::Picture;
use crate::placed::{Area, PlacedRaster};
use crate::style::{ContourLines, Style};

/// The most pixels that contour lines are traced in at once to label them: 128 MB of values.
const MOST_TRACED: f64 = 16.0 * 1024.0 * 1024.0;

impl PlacedRaster {
    /// The difference between two contour lines of a style in a picture whose pixels are `pixel` wide on the map: the one
    /// that it gives, or one that follows the zoom, of 1, 2 or 5 times a power of ten. `None` when it draws none: without
    /// contour lines, without data, on level ground, or when they would lie closer together than [`ContourLines::CLOSEST`]
    /// pixels.
    pub fn contour_interval(&self, style: &Style, pixel: f64) -> Result<Option<f64>> {
        let (Some(lines), Some(band)) = (&style.contours, style.contour_band()) else {
            return Ok(None);
        };
        style.check(self.raster().info())?;
        let Some(range) = self.band_range(band, &style.finish)? else {
            return Ok(None);
        };
        // Across the raster, in points of the picture.
        let extent = self.extent();
        let across = extent.width().max(extent.height()) / (pixel * f64::from(lines.scale));
        let span = range.high() - range.low();
        if !(span > 0.0 && across.is_finite() && across > 0.0) {
            return Ok(None);
        }
        let apart = |pixels: f64| span * pixels / across;
        Ok(match lines.every {
            None => Some(rounded_up(apart(ContourLines::SPACING))),
            Some(every) => (every >= apart(ContourLines::CLOSEST)).then_some(every),
        })
    }

    /// Draws the contour lines of a style over a picture of `area`: every fifth one, at a multiple of five differences, twice
    /// as wide.
    pub fn draw_contours(&self, picture: &mut Picture, style: &Style, area: Area) -> Result<()> {
        let (width, height) = (picture.width, picture.height);
        let mut canvas = Pixels::new(&mut picture.rgba, width, height);
        self.draw_contours_on(&mut canvas, style, area, (width, height))
    }

    /// The same on a canvas of `width` by `height` pixels.
    pub(crate) fn draw_contours_on(
        &self,
        canvas: &mut impl Canvas,
        style: &Style,
        area: Area,
        (width, height): (usize, usize),
    ) -> Result<()> {
        let Some(interval) = self.contour_interval(style, area.width() / width as f64)? else {
            return Ok(());
        };
        let lines = style.contours.as_ref().expect("it has contour lines");
        // Enough for half the width of a heavier line, and the pixel beyond.
        let border = (lines.width * lines.scale + 2.0).ceil() as usize;
        let every = Levels::Every {
            interval,
            base: 0.0,
        };
        let is_drawn = self.trace_in(
            style,
            area,
            (width, height),
            border,
            &every,
            |level, line| {
                let number = (level / interval).round() as i64;
                let wide = match number % ContourLines::HEAVIER == 0 {
                    true => 2.0 * lines.width,
                    false => lines.width,
                } * lines.scale;
                let at = |(x, y): (f64, f64)| (x as f32, y as f32);
                for &[from, to] in line.array_windows() {
                    canvas.line(at(from), at(to), wide);
                }
            },
        )?;
        // Too many lines in so little room would take long: none are drawn.
        if is_drawn {
            canvas.lay(lines.colour, 1.0);
        }
        Ok(())
    }

    /// The labels of the heavier contour lines of a style that lie `interval` apart, as [`PlacedRaster::contour_interval`]
    /// gives it for the picture of the lines, in a picture of `area` in `width` by `height` pixels, with text `size` pixels
    /// high. `None` when it has none.
    pub fn contour_labels(
        &self,
        style: &Style,
        interval: f64,
        area: Area,
        (width, height): (usize, usize),
        size: f32,
    ) -> Result<Option<Labels>> {
        let Some(lines) = style.contours.as_ref().filter(|lines| lines.has_labels) else {
            return Ok(None);
        };
        if !(interval.is_finite() && interval > 0.0) || width == 0 || height == 0 {
            return Ok(None);
        }
        let heavier = interval * ContourLines::HEAVIER as f64;
        let every = Levels::Every {
            interval: heavier,
            base: 0.0,
        };
        // A very large picture is traced in fewer pixels than it has, whose lines lie within a pixel or two of its own.
        let coarser = ((width as f64 * height as f64 / MOST_TRACED).sqrt().ceil() as usize).max(1);
        let traced = (width.div_ceil(coarser), height.div_ceil(coarser));
        let scale = (
            width as f64 / traced.0 as f64,
            height as f64 / traced.1 as f64,
        );
        let mut found = Vec::new();
        let is_traced = self.trace_in(style, area, traced, 1, &every, |level, line| {
            let line = line.iter().map(|&(x, y)| (x * scale.0, y * scale.1));
            found.push((level_text(level, heavier), level, line.collect()));
        })?;
        if !is_traced {
            return Ok(None);
        }
        let label = Label {
            by: Quantity::Height,
            size,
            colour: lines.colour,
        };
        let labels = along_lines(&found, &label, area, width, height);
        Ok((!labels.is_empty()).then_some(labels))
    }

    /// Traces the lines of the band of a style at some levels, in a picture of `area` in so many pixels and `border` more on
    /// each side, and gives each with its height and its points in pixels of the picture. Says whether they were all traced:
    /// not when there would be too many.
    fn trace_in(
        &self,
        style: &Style,
        area: Area,
        (width, height): (usize, usize),
        border: usize,
        levels: &Levels,
        mut place: impl FnMut(f64, &[(f64, f64)]),
    ) -> Result<bool> {
        let band = style.contour_band().expect("it has contour lines");
        let (across, down) = (area.width() / width as f64, area.height() / height as f64);
        let more = border as f64;
        let wider = Area {
            west: area.west - more * across,
            south: area.south - more * down,
            east: area.east + more * across,
            north: area.north + more * down,
        };
        let (width, height) = (width + 2 * border, height + 2 * border);
        let values = self.values_at(band, &style.finish, wider, width, height)?;
        let mut points = Vec::new();
        let mut draw = |level: f64, line: &[(f64, f64)]| {
            points.clear();
            points.extend(line.iter().map(|&(x, y)| (x - more, y - more)));
            place(level, &points);
            Ok(())
        };
        Ok(trace(levels, &values, width, &mut draw).is_ok())
    }
}

/// The smallest of 1, 2 and 5 times a power of ten that is not below a number above 0.
fn rounded_up(number: f64) -> f64 {
    let power = 10_f64.powf(number.log10().floor());
    let steps = [1.0, 2.0, 5.0, 10.0];
    // Within what dividing can be off by, a step is the number itself.
    let step = steps
        .into_iter()
        .find(|step| step * power >= number * (1.0 - 1e-12));
    step.unwrap_or(10.0) * power
}

/// A height as the label of a line: with as many decimals as the difference between two lines has.
fn level_text(height: f64, step: f64) -> String {
    let decimals = (0..=9)
        .find(|&decimals| {
            let scaled = step * 10_f64.powi(decimals);
            (scaled - scaled.round()).abs() < 1e-6 * scaled.max(1.0)
        })
        .unwrap_or(9);
    match decimals {
        0 => number_text(height.round()),
        decimals => format!("{height:.*}", decimals as usize),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difference_that_follows_the_zoom_is_one_two_or_five_times_a_power_of_ten() {
        let cases = [
            (0.9, 1.0),
            (1.0, 1.0),
            (1.1, 2.0),
            (2.0, 2.0),
            (3.0, 5.0),
            (7.0, 10.0),
            (12.5, 20.0),
            (0.03, 0.05),
            (420.0, 500.0),
        ];
        for (number, rounded) in cases {
            let found = rounded_up(number);
            assert!(
                (found - rounded).abs() < 1e-12 * rounded,
                "{number}: {found}"
            );
        }
    }

    #[test]
    fn a_label_has_the_decimals_of_the_difference_between_lines() {
        assert_eq!(level_text(1250.0, 50.0), "1250");
        assert_eq!(level_text(-20.0, 10.0), "-20");
        assert_eq!(level_text(0.5 * 3.0, 0.5), "1.5");
        assert_eq!(level_text(0.2 * 7.0, 0.2), "1.4");
        assert_eq!(level_text(0.05 * 3.0, 0.05), "0.15");
    }
}
