//! What points, lines, outlines and letters are drawn on: the pixels of a picture, or the paths and text of a PDF. The
//! drawing of features, contour lines and labels chooses what to draw and where once, and draws it on either.

use crate::ink::Ink;
use crate::placed_features::cut;
use crate::text::{Writer, Written};

/// Places are in pixels of the picture, from its top left.
pub(crate) trait Canvas {
    /// Adds a side of an outline, which [`Canvas::fill`] fills once all its sides are there.
    fn side(&mut self, from: (f64, f64), to: (f64, f64));

    /// Says that a ring of the outline has all its sides.
    fn close_ring(&mut self) {}

    /// Fills the outline whose sides were added, covering so much, from 0 to 1, of each pixel inside it. Where it holds
    /// another ring, that is a hole, whichever way each goes round.
    fn fill(&mut self, strength: f32);

    /// A line with round ends from one place to another. From a place to itself, that is a dot.
    fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32);

    /// The ground that letters are read against: their outlines filled, with a line of `width` around them.
    fn edges(
        &mut self,
        writer: &Writer,
        written: &Written,
        from: (f32, f32),
        direction: (f32, f32),
        width: f32,
    );

    /// Letters of `text`, as `written` lays them out, standing on a line that begins at `from` and goes on in `direction`,
    /// which is one pixel long. With a `weight`, each letter gets a line of that width around it, which makes the light
    /// font darker.
    fn letters(
        &mut self,
        writer: &Writer,
        written: &Written,
        text: &str,
        from: (f32, f32),
        direction: (f32, f32),
        weight: f32,
    );

    /// Lays all that was drawn since it was last laid over what lies below, in one colour, covering so much, from 0 to 1,
    /// of it where the drawing is whole. Where things drawn together meet, nothing gets darker.
    fn lay(&mut self, colour: [u8; 3], alpha: f32);
}

/// The pixels of a picture, or of rows of it.
pub(crate) struct Pixels<'a> {
    ink: Ink,
    rgba: &'a mut [u8],
    width: usize,
    height: usize,
}

impl<'a> Pixels<'a> {
    /// Over `rgba`, which holds `width` by `height` pixels.
    pub(crate) fn new(rgba: &'a mut [u8], width: usize, height: usize) -> Self {
        Pixels {
            ink: Ink::new(width, height),
            rgba,
            width,
            height,
        }
    }
}

impl Canvas for Pixels<'_> {
    /// What lies above or below the picture adds nothing, and what lies left of it adds as much as a side straight down
    /// its left edge. Cutting it so, before the numbers are made shorter, keeps them exact.
    fn side(&mut self, from: (f64, f64), to: (f64, f64)) {
        let (width, height) = (self.width as f64, self.height as f64);
        let Some((from, to)) = cut(from, to, [f64::NEG_INFINITY, 0.0, f64::INFINITY, height])
        else {
            return;
        };
        // Where it crosses the left and the right edge, in order.
        let along = |x: f64| (x - from.0) / (to.0 - from.0);
        let mut parts = [0.0, along(0.0), along(width), 1.0];
        for part in &mut parts[1..3] {
            if !part.is_finite() {
                *part = 0.0;
            }
            *part = part.clamp(0.0, 1.0);
        }
        parts.sort_unstable_by(f64::total_cmp);
        let at = |part: f64| {
            (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            )
        };
        for pair in parts.windows(2) {
            let (one, other) = (at(pair[0]), at(pair[1]));
            if one == other {
                continue;
            }
            // What lies beside the picture is laid on its edge. On the left it fills the rows; on the right it fills
            // nothing, but the fill adds up only as far as sides reach, and without it would stop short of the right edge.
            let ink = &mut self.ink;
            match (one.0 + other.0) / 2.0 {
                middle if middle < 0.0 => ink.side((0.0, narrow(one).1), (0.0, narrow(other).1)),
                middle if middle > width => {
                    ink.side(
                        (width as f32, narrow(one).1),
                        (width as f32, narrow(other).1),
                    );
                }
                _ => ink.side(narrow(one), narrow(other)),
            }
        }
    }

    fn fill(&mut self, strength: f32) {
        self.ink.fill(strength);
    }

    fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32) {
        self.ink.line(from, to, width);
    }

    fn edges(
        &mut self,
        writer: &Writer,
        written: &Written,
        from: (f32, f32),
        direction: (f32, f32),
        width: f32,
    ) {
        writer.draw(written, &mut self.ink, from, direction, width);
    }

    fn letters(
        &mut self,
        writer: &Writer,
        written: &Written,
        _text: &str,
        from: (f32, f32),
        direction: (f32, f32),
        weight: f32,
    ) {
        writer.draw(written, &mut self.ink, from, direction, weight);
    }

    fn lay(&mut self, colour: [u8; 3], alpha: f32) {
        self.ink.print_faded(self.rgba, colour, alpha);
    }
}

pub(crate) fn narrow((x, y): (f64, f64)) -> (f32, f32) {
    (x as f32, y as f32)
}
