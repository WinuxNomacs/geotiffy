//! Text in the built-in font: its letters as outlines, which the ink fills.

use skrifa::charmap::Charmap;
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::GlyphMetrics;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider, OutlineGlyphCollection};

use crate::ink::Ink;

/// The font of the window, so that a map looks the same wherever it is drawn. It has Latin, Greek and Cyrillic letters.
pub(crate) const FONT: &[u8] = epaint_default_fonts::UBUNTU_LIGHT;

/// How far a curve may lie from the straight pieces it is drawn as, in pixels.
const FLATNESS: f32 = 0.05;

/// Writes text of one size.
pub(crate) struct Writer {
    charmap: Charmap<'static>,
    outlines: OutlineGlyphCollection<'static>,
    widths: GlyphMetrics<'static>,
    size: f32,
    /// How far capital letters rise above the line they stand on, in pixels.
    pub(crate) capital: f32,
    /// How far any letter rises above that line, and how far one hangs below it.
    pub(crate) rise: f32,
    pub(crate) fall: f32,
}

/// Text as letters of the font, each with where it begins on the line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Written {
    pub(crate) letters: Vec<(GlyphId, f32)>,
    /// From the beginning of the first letter to the end of the last, in pixels.
    pub(crate) width: f32,
    /// How many of its characters the font lacks. Each is drawn as the sign that the font has for that.
    pub(crate) missing: usize,
}

impl Writer {
    /// For letters of a size in pixels, which is the height of a line of them.
    pub(crate) fn new(size: f32) -> Self {
        let font = FontRef::new(FONT).expect("the built-in font is whole");
        let (size, place) = (Size::new(size), LocationRef::default());
        let metrics = font.metrics(size, place);
        Writer {
            charmap: font.charmap(),
            outlines: font.outline_glyphs(),
            widths: font.glyph_metrics(size, place),
            size: size.ppem().unwrap_or(0.0),
            capital: metrics.cap_height.unwrap_or(metrics.ascent * 0.75),
            rise: metrics.ascent,
            fall: -metrics.descent,
        }
    }

    /// Lays text out on a line, from left to right.
    pub(crate) fn write(&self, text: &str) -> Written {
        let mut written = Written {
            letters: Vec::with_capacity(text.len()),
            width: 0.0,
            missing: 0,
        };
        for character in text.chars() {
            let letter = self.charmap.map(character).unwrap_or_else(|| {
                written.missing += 1;
                GlyphId::NOTDEF
            });
            written.letters.push((letter, written.width));
            written.width += self.widths.advance_width(letter).unwrap_or(0.0);
        }
        written
    }

    /// Adds text to the ink. The line it stands on begins at `from`, in pixels, and goes on in `direction`, which is one
    /// pixel long. With an `edge`, each letter gets a line of that width around it too, for the ground that text is
    /// read against.
    pub(crate) fn draw(
        &self,
        written: &Written,
        ink: &mut Ink,
        from: (f32, f32),
        direction: (f32, f32),
        edge: f32,
    ) {
        // Up from the line, in a picture whose rows are counted downwards.
        let up = (direction.1, -direction.0);
        for &(letter, start) in &written.letters {
            let Some(outline) = self.outlines.get(letter) else {
                continue;
            };
            let mut pen = Pen {
                ink,
                place: |x: f32, y: f32| {
                    let along = start + x;
                    (
                        from.0 + direction.0 * along + up.0 * y,
                        from.1 + direction.1 * along + up.1 * y,
                    )
                },
                edge,
                first: (0.0, 0.0),
                last: (0.0, 0.0),
            };
            let settings = DrawSettings::unhinted(Size::new(self.size), LocationRef::default());
            // A letter that cannot be drawn is left out: the font is ours, so that does not happen.
            if outline.draw(settings, &mut pen).is_ok() {
                ink.fill(1.0);
            }
        }
    }
}

impl Writer {
    /// The size of its letters, in pixels: the height of a line of them.
    pub(crate) fn size(&self) -> f32 {
        self.size
    }

    /// Gives the outlines of the letters to `pen` as the font has them, curves and all, where [`Writer::draw`] would draw
    /// them.
    pub(crate) fn trace(
        &self,
        written: &Written,
        from: (f32, f32),
        direction: (f32, f32),
        pen: &mut impl OutlinePen,
    ) {
        let up = (direction.1, -direction.0);
        for &(letter, start) in &written.letters {
            let Some(outline) = self.outlines.get(letter) else {
                continue;
            };
            let place = |x: f32, y: f32| {
                let along = start + x;
                (
                    from.0 + direction.0 * along + up.0 * y,
                    from.1 + direction.1 * along + up.1 * y,
                )
            };
            let mut placing = Placing {
                pen: &mut *pen,
                place,
            };
            let settings = DrawSettings::unhinted(Size::new(self.size), LocationRef::default());
            let _ = outline.draw(settings, &mut placing);
        }
    }
}

/// Hands an outline on to another pen, each of its places moved to where it is drawn.
struct Placing<'a, P: OutlinePen, Place: Fn(f32, f32) -> (f32, f32)> {
    pen: &'a mut P,
    place: Place,
}

impl<P: OutlinePen, Place: Fn(f32, f32) -> (f32, f32)> OutlinePen for Placing<'_, P, Place> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = (self.place)(x, y);
        self.pen.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = (self.place)(x, y);
        self.pen.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let ((cx0, cy0), (x, y)) = ((self.place)(cx0, cy0), (self.place)(x, y));
        self.pen.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (c0, c1, to) = (
            (self.place)(cx0, cy0),
            (self.place)(cx1, cy1),
            (self.place)(x, y),
        );
        self.pen.curve_to(c0.0, c0.1, c1.0, c1.1, to.0, to.1);
    }

    fn close(&mut self) {
        self.pen.close();
    }
}

/// Takes the outline of a letter as the font gives it, and hands it to the ink in straight pieces.
struct Pen<'a, Place: Fn(f32, f32) -> (f32, f32)> {
    ink: &'a mut Ink,
    /// Where a place of the letter is in the picture.
    place: Place,
    edge: f32,
    first: (f32, f32),
    last: (f32, f32),
}

impl<Place: Fn(f32, f32) -> (f32, f32)> Pen<'_, Place> {
    fn piece(&mut self, to: (f32, f32)) {
        let (from, to) = (
            (self.place)(self.last.0, self.last.1),
            (self.place)(to.0, to.1),
        );
        self.ink.side(from, to);
        if self.edge > 0.0 {
            self.ink.line(from, to, self.edge);
        }
    }

    /// A curve in as many pieces as keep them within [`FLATNESS`] of it. `bend` is how far it leaves the straight way.
    fn curve(&mut self, bend: f32, at: impl Fn(f32) -> (f32, f32)) {
        let pieces = (bend / FLATNESS).sqrt().ceil().clamp(1.0, 32.0) as usize;
        for piece in 1..=pieces {
            let to = at(piece as f32 / pieces as f32);
            self.piece(to);
            self.last = to;
        }
    }
}

impl<Place: Fn(f32, f32) -> (f32, f32)> OutlinePen for Pen<'_, Place> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        (self.first, self.last) = ((x, y), (x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.piece((x, y));
        self.last = (x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let from = self.last;
        let bend = (from.0 - 2.0 * cx0 + x).hypot(from.1 - 2.0 * cy0 + y) / 4.0;
        self.curve(bend, |part| {
            let (one, two, three) = (
                (1.0 - part) * (1.0 - part),
                2.0 * part * (1.0 - part),
                part * part,
            );
            (
                one * from.0 + two * cx0 + three * x,
                one * from.1 + two * cy0 + three * y,
            )
        });
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let from = self.last;
        let bend = f32::max(
            (from.0 - 2.0 * cx0 + cx1).hypot(from.1 - 2.0 * cy0 + cy1),
            (cx0 - 2.0 * cx1 + x).hypot(cy0 - 2.0 * cy1 + y),
        ) * 0.75;
        self.curve(bend, |part| {
            let rest = 1.0 - part;
            let (one, two, three, four) = (
                rest * rest * rest,
                3.0 * part * rest * rest,
                3.0 * part * part * rest,
                part * part * part,
            );
            (
                one * from.0 + two * cx0 + three * cx1 + four * x,
                one * from.1 + two * cy0 + three * cy1 + four * y,
            )
        });
    }

    fn close(&mut self) {
        if self.last != self.first {
            self.piece(self.first);
            self.last = self.first;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(ink: &mut Ink, width: usize, height: usize) -> (Vec<u8>, f64) {
        let mut rgba = vec![0; width * height * 4];
        ink.print(&mut rgba, [0, 0, 0]);
        let alpha: Vec<u8> = rgba.chunks(4).map(|pixel| pixel[3]).collect();
        let all = alpha.iter().map(|&it| f64::from(it) / 255.0).sum();
        (alpha, all)
    }

    /// Checked against the font as fontTools 4.55.3 reads it, in units of 1000 to the size: H is 692 wide, i 237 and a
    /// space 228, and capitals are 693 high.
    #[test]
    fn text_is_as_wide_as_the_font_says_its_letters_are() {
        let writer = Writer::new(1000.0);
        for (text, width) in [("H", 692.0), ("i", 237.0), (" ", 228.0), ("Hi i", 1394.0)] {
            let written = writer.write(text);
            assert_eq!((written.width, written.missing), (width, 0), "{text:?}");
        }
        let small = Writer::new(10.0);
        assert!((small.write("Hi i").width - 13.94).abs() < 1e-3);
        assert_eq!(writer.capital, 693.0);
        assert!(writer.rise > writer.capital && writer.fall > 0.0);
    }

    /// Against fontTools again: the outline of H covers 116432 square units from 90 to 602 across and up to 693, and
    /// that of o, which is all curves and has a hole, 90152.4.
    #[test]
    fn letters_are_filled_where_their_outlines_are() {
        let writer = Writer::new(100.0);
        let draw = |text: &str| {
            let mut ink = Ink::new(80, 100);
            writer.draw(&writer.write(text), &mut ink, (0.0, 90.0), (1.0, 0.0), 0.0);
            covered(&mut ink, 80, 100)
        };
        let (alpha, all) = draw("H");
        assert!((all - 1164.32).abs() < 5.0, "{all}");
        let at = |x: usize, y: usize| alpha[y * 80 + x];
        // Two stems with a bar halfway up between them.
        assert_eq!((at(12, 25), at(12, 85), at(57, 25)), (255, 255, 255));
        assert_eq!((at(35, 25), at(35, 85)), (0, 0));
        assert!(at(35, 55) > 200, "{}", at(35, 55));
        // Nothing beyond the box around it.
        assert_eq!(
            (at(12, 19), at(12, 91), at(7, 55), at(62, 55)),
            (0, 0, 0, 0)
        );
        let (alpha, all) = draw("o");
        assert!((all - 901.52).abs() < 5.0, "{all}");
        // The hole in its middle, which is 29.1 from the left and 25.85 above the line.
        assert_eq!(alpha[64 * 80 + 29], 0);
    }

    #[test]
    fn text_can_be_turned_and_given_an_edge() {
        let writer = Writer::new(40.0);
        let written = writer.write("Ho");
        let draw = |direction: (f32, f32), edge: f32| {
            let mut ink = Ink::new(100, 100);
            writer.draw(&written, &mut ink, (50.0, 50.0), direction, edge);
            covered(&mut ink, 100, 100)
        };
        let (level, area) = draw((1.0, 0.0), 0.0);
        // Turned a quarter, it goes down the picture: what was right of the start is below it now, and what was above
        // the line is right of it.
        let (turned, area_turned) = draw((0.0, 1.0), 0.0);
        assert!(
            (area - area_turned).abs() < area * 0.02,
            "{area} {area_turned}"
        );
        for (x, y) in [(5, 5), (20, 10), (33, 14)] {
            let (one, other) = (
                level[(50 - y) * 100 + 50 + x],
                turned[(50 + x) * 100 + 50 + y - 1],
            );
            assert!(one.abs_diff(other) <= 2, "{one} and {other} at {x}, {y}");
        }
        // An edge makes every stroke wider by its half on both sides, and covers the letter itself.
        let (edged, area_edged) = draw((1.0, 0.0), 3.0);
        assert!(area_edged > area * 1.5, "{area} {area_edged}");
        assert!(
            edged
                .iter()
                .zip(&level)
                .all(|(edged, level)| *edged >= level.saturating_sub(1))
        );
    }

    #[test]
    fn a_character_that_the_font_lacks_is_counted_and_drawn_as_its_sign_for_that() {
        let writer = Writer::new(40.0);
        let written = writer.write("a\u{4e2d}\u{6587}b");
        assert_eq!(written.missing, 2);
        assert!(written.width > writer.write("ab").width + 10.0);
        let mut ink = Ink::new(200, 60);
        writer.draw(
            &writer.write("\u{4e2d}"),
            &mut ink,
            (5.0, 50.0),
            (1.0, 0.0),
            0.0,
        );
        assert!(covered(&mut ink, 200, 60).1 > 20.0);
        // Text that is empty is nothing.
        assert_eq!(writer.write("").width, 0.0);
    }
}
