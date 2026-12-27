//! What shows behind the layers where the map has nothing to show: on the 2D map here, in the 3D view by `fs_sky` in
//! `crates/scene/src/scene.wgsl`. It belongs to the window, not to the map: it stays still when the map moves.

use eframe::egui::containers::menu::{MenuConfig, SubMenuButton};
use eframe::egui::{
    Color32, Mesh, Painter, PopupCloseBehavior, Pos2, Rect, Stroke, Ui, pos2, vec2,
};

use super::panels::name;
use super::styling::choice;

/// The backgrounds to choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Grid,
    Sky,
    Space,
    Plain,
    Colour,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Grid,
        Kind::Sky,
        Kind::Space,
        Kind::Plain,
        Kind::Colour,
    ];

    /// As the list shows it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Grid => "Grid",
            Kind::Sky => "Sky",
            Kind::Space => "Deep space",
            Kind::Plain => "Plain",
            Kind::Colour => "Colour",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Kind::Grid => "An empty floor of squares; in 3D under the sky",
            Kind::Sky => "Blue above, pale at the horizon",
            Kind::Space => "Stars on black; in 3D all round",
            Kind::Plain => "One colour, light or dark as the window is",
            Kind::Colour => "One colour of your own",
        }
    }

    /// As the settings keep it.
    fn key(self) -> &'static str {
        match self {
            Kind::Grid => "grid",
            Kind::Sky => "sky",
            Kind::Space => "space",
            Kind::Plain => "plain",
            Kind::Colour => "colour",
        }
    }
}

/// The background chosen, with the colour of one's own, which is kept while another is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Background {
    pub kind: Kind,
    /// Opaque.
    pub colour: Color32,
}

impl Default for Background {
    fn default() -> Self {
        Background {
            kind: Kind::Grid,
            colour: Color32::from_rgb(38, 70, 83),
        }
    }
}

impl Background {
    /// The kind and the colour as the settings keep them: a word, and `#rrggbb`.
    pub fn keys(&self) -> (String, String) {
        let [red, green, blue, _] = self.colour.to_array();
        let colour = format!("#{red:02x}{green:02x}{blue:02x}");
        (self.kind.key().to_owned(), colour)
    }

    /// From what the settings keep. A word that is not known, as from a later version or a file changed by hand, is
    /// the grid, and so is a colour of one's own that is not a colour.
    pub fn of_keys(kind: &str, colour: &str) -> Self {
        let mut background = Background::default();
        let colour = colour_of(colour);
        if let Some(colour) = colour {
            background.colour = colour;
        }
        match Kind::ALL.into_iter().find(|known| known.key() == kind) {
            Some(Kind::Colour) if colour.is_none() => {}
            Some(kind) => background.kind = kind,
            None => {}
        }
        background
    }
}

/// `#rrggbb`.
fn colour_of(text: &str) -> Option<Color32> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let part = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Color32::from_rgb(part(0)?, part(2)?, part(4)?))
}

pub const ABOUT: &str =
    "What shows behind the layers where they have nothing to show, on the map and in 3D";

/// The entry "Background" of a menu. It stays open while backgrounds are tried.
pub fn choose(ui: &mut Ui, background: &mut Background) {
    let stays = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let menu = SubMenuButton::new("Background").config(stays).ui(ui, |ui| {
        for kind in Kind::ALL {
            let entry = ui.selectable_value(&mut background.kind, kind, kind.name());
            entry.on_hover_text(kind.hint());
        }
    });
    menu.0.on_hover_text(ABOUT);
}

/// The same as a list, with the colour of one's own below it.
pub fn choose_in_list(ui: &mut Ui, background: &mut Background) {
    choice(ui, "Background:", background.kind.name(), |ui| {
        for kind in Kind::ALL {
            let entry = ui.selectable_value(&mut background.kind, kind, kind.name());
            entry.on_hover_text(kind.hint());
        }
    });
    choose_colour(ui, background);
}

/// The colour of one's own, while that is the background.
pub fn choose_colour(ui: &mut Ui, background: &mut Background) {
    if background.kind == Kind::Colour {
        let [red, green, blue, _] = background.colour.to_array();
        let mut colour = [red, green, blue];
        let button = ui.color_edit_button_srgb(&mut colour);
        name(&button, "Colour of the background");
        button.on_hover_text("The colour of the background");
        background.colour = Color32::from_rgb(colour[0], colour[1], colour[2]);
    }
}

pub fn draw(painter: &Painter, window: Rect, background: Background, is_dark: bool) {
    let painter = painter.with_clip_rect(window);
    match background.kind {
        Kind::Grid => draw_grid(&painter, window, is_dark),
        Kind::Sky => draw_sky(&painter, window),
        Kind::Space => draw_space(&painter, window),
        Kind::Plain => {
            painter.rect_filled(window, 0.0, plain(is_dark));
        }
        Kind::Colour => {
            painter.rect_filled(window, 0.0, background.colour);
        }
    }
}

/// The floor of the grid, and the background "Plain".
pub fn plain(is_dark: bool) -> Color32 {
    match is_dark {
        true => Color32::from_rgb(22, 24, 29),
        false => Color32::from_rgb(236, 239, 243),
    }
}

/// The colours of the grid: its floor, its lines, and every fifth line on the map or the lines of larger squares in 3D.
pub fn grid_colours(is_dark: bool) -> [Color32; 3] {
    match is_dark {
        true => [
            plain(true),
            Color32::from_rgb(45, 52, 64),
            Color32::from_rgb(70, 84, 106),
        ],
        false => [
            plain(false),
            Color32::from_rgb(208, 215, 224),
            Color32::from_rgb(174, 186, 202),
        ],
    }
}

/// An empty floor of squares, seen from above and behind.
fn draw_grid(painter: &Painter, window: Rect, is_dark: bool) {
    let [floor, line, strong] = grid_colours(is_dark);
    painter.rect_filled(window, 0.0, floor);
    if window.width() < 1.0 || window.height() < 1.0 {
        return;
    }
    // The horizon lies above the window, so that the floor fills all of it. Depth is 1 at the lower edge.
    let horizon = window.top() - 0.35 * window.height();
    let reach = window.bottom() - horizon;
    let farthest = reach / (window.top() - horizon);
    let square = SQUARE / reach;
    let middle = window.center().x;
    let stroke = |number: i32| match number % 5 {
        0 => Stroke::new(1.5, strong),
        _ => Stroke::new(1.0, line),
    };

    let rows = ((farthest - 1.0) / square) as i32 + 1;
    for row in 0..=rows {
        let depth = 1.0 + row as f32 * square;
        painter.hline(window.x_range(), horizon + reach / depth, stroke(row));
    }
    let columns = (window.width() / 2.0 * farthest / SQUARE) as i32 + 1;
    for column in -columns..=columns {
        let across = column as f32 * SQUARE;
        painter.line_segment(
            [
                pos2(middle + across, window.bottom()),
                pos2(middle + across / farthest, window.top()),
            ],
            stroke(column),
        );
    }
}

/// The width of the nearest squares, in points.
const SQUARE: f32 = 90.0;

/// The colours of the sky at the zenith and at the horizon, as `fs_sky` has them.
const ZENITH: [f32; 3] = [0.22, 0.40, 0.68];
const HORIZON: [f32; 3] = [0.80, 0.86, 0.92];

/// The colour of the sky at a height above the horizon, from 0 there to 1 at the zenith, as `fs_sky` has it.
pub fn sky(rise: f32) -> Color32 {
    let part = rise.clamp(0.0, 1.0).powf(0.55);
    let [red, green, blue] =
        std::array::from_fn(|at| HORIZON[at] + (ZENITH[at] - HORIZON[at]) * part);
    let byte = |value: f32| (value * 255.0).round() as u8;
    Color32::from_rgb(byte(red), byte(green), byte(blue))
}

/// How high the top of the window looks into the sky.
const SKY_AT_TOP: f32 = 0.5;

/// The sky as it looks towards the horizon, which lies along the lower edge.
fn draw_sky(painter: &Painter, window: Rect) {
    const BANDS: usize = 24;
    let mut mesh = Mesh::default();
    for band in 0..=BANDS {
        let part = band as f32 / BANDS as f32;
        let y = window.top() + part * window.height();
        let colour = sky((1.0 - part) * SKY_AT_TOP);
        mesh.colored_vertex(pos2(window.left(), y), colour);
        mesh.colored_vertex(pos2(window.right(), y), colour);
        if band > 0 {
            let at = 2 * band as u32;
            mesh.add_triangle(at - 2, at - 1, at);
            mesh.add_triangle(at - 1, at + 1, at);
        }
    }
    painter.add(mesh);
}

/// The black of space.
pub const SPACE: Color32 = Color32::from_rgb(4, 5, 12);

/// Stars and a faint band across them.
fn draw_space(painter: &Painter, window: Rect) {
    painter.rect_filled(window, 0.0, SPACE);
    draw_band(painter, window);
    for star in stars(window) {
        painter.circle_filled(star.at, star.radius, star.colour);
    }
}

/// The band of faint light, as the Milky Way: along a line through the corner of the screen, so that it does not move
/// when the window does.
fn draw_band(painter: &Painter, window: Rect) {
    let along = vec2(BAND_ANGLE.cos(), BAND_ANGLE.sin());
    let across = vec2(-along.y, along.x);
    let corners = [
        window.left_top(),
        window.right_top(),
        window.left_bottom(),
        window.right_bottom(),
    ];
    let on_line = |corner: Pos2| corner.to_vec2().dot(along);
    let start = corners
        .into_iter()
        .map(on_line)
        .fold(f32::INFINITY, f32::min);
    let end = corners
        .into_iter()
        .map(on_line)
        .fold(f32::NEG_INFINITY, f32::max);
    let glow = Color32::from_rgba_unmultiplied(150, 165, 210, 26);
    let mut mesh = Mesh::default();
    for (offset, colour) in [
        (-BAND_WIDTH, Color32::TRANSPARENT),
        (0.0, glow),
        (BAND_WIDTH, Color32::TRANSPARENT),
    ] {
        let side = across * offset;
        mesh.colored_vertex((along * start + side).to_pos2(), colour);
        mesh.colored_vertex((along * end + side).to_pos2(), colour);
    }
    for at in [0, 2] {
        mesh.add_triangle(at, at + 1, at + 2);
        mesh.add_triangle(at + 1, at + 3, at + 2);
    }
    painter.add(mesh);
}

/// The angle of the band below the horizontal, and half its width, in points.
const BAND_ANGLE: f32 = 0.42;
const BAND_WIDTH: f32 = 150.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Star {
    at: Pos2,
    radius: f32,
    colour: Color32,
}

/// The side of the squares of the screen that hold a star each, at most, in points.
const CELL: f32 = 36.0;

/// Beyond so many squares, fewer of them hold a star, so that a very large window does not draw too many.
const MOST_CELLS: f32 = 12_000.0;

/// The stars within a window. Each square of the screen, counted from its corner, holds its own, so that they stay
/// where they are when the window is resized or a panel beside it moves.
fn stars(window: Rect) -> Vec<Star> {
    let first = (window.min.to_vec2() / CELL).floor();
    let last = (window.max.to_vec2() / CELL).ceil();
    let cells = (last.x - first.x) * (last.y - first.y);
    let thinned = (MOST_CELLS / cells).min(1.0);
    let along = vec2(BAND_ANGLE.cos(), BAND_ANGLE.sin());
    let across = vec2(-along.y, along.x);
    let mut stars = Vec::new();
    for row in first.y as i64..last.y as i64 {
        for column in first.x as i64..last.x as i64 {
            let random = hash(column, row);
            let part = |shift: u32| ((random >> shift) & 0xffff) as f32 / 65_536.0;
            let corner = vec2(column as f32, row as f32) * CELL;
            // More stars along the band.
            let off_band = (corner.dot(across) / BAND_WIDTH).abs();
            let chance = (0.3 + 0.35 * (1.0 - off_band / 1.5).max(0.0)) * thinned;
            if part(0) >= chance {
                continue;
            }
            let at = (corner + vec2(part(16), part(32)) * CELL).to_pos2();
            if !window.contains(at) {
                continue;
            }
            // Most are faint, a few are bright.
            let brightness = part(48);
            let light = 0.3 + 0.7 * brightness.powi(3);
            let tint = match random % 3 {
                0 => [1.0, 0.9, 0.8],
                1 => [0.8, 0.88, 1.0],
                _ => [1.0, 1.0, 1.0],
            };
            let [red, green, blue] = tint.map(|value: f32| (value * light * 255.0) as u8);
            stars.push(Star {
                at,
                radius: 0.6 + 1.2 * brightness.powi(8),
                colour: Color32::from_rgb(red, green, blue),
            });
        }
    }
    stars
}

/// A number that looks random for each square of the screen, the same each time.
fn hash(column: i64, row: i64) -> u64 {
    let mut mixed = (column as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (row as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_background_is_kept_as_words_and_what_is_not_known_is_the_grid() {
        for kind in Kind::ALL {
            let background = Background {
                kind,
                colour: Color32::from_rgb(1, 128, 255),
            };
            let (kind, colour) = background.keys();
            assert_eq!(Background::of_keys(&kind, &colour), background);
        }
        assert_eq!(
            Background::default().keys(),
            ("grid".into(), "#264653".into())
        );
        // A later version's, or nothing, as in the settings of a version before backgrounds.
        assert_eq!(Background::of_keys("aurora", "#ffffff").kind, Kind::Grid);
        assert_eq!(Background::of_keys("", ""), Background::default());
        // A colour of one's own needs a colour; the others keep theirs.
        for colour in ["#12345", "#1234567", "#12345g", "123456", "#+12345", "#ééé"] {
            assert_eq!(
                Background::of_keys("colour", colour),
                Background::default(),
                "{colour}"
            );
            let sky = Background::of_keys("sky", colour);
            assert_eq!(
                (sky.kind, sky.colour),
                (Kind::Sky, Background::default().colour)
            );
        }
        assert_eq!(
            Background::of_keys("colour", "#A0b1C2").colour,
            Color32::from_rgb(0xa0, 0xb1, 0xc2)
        );
    }

    #[test]
    fn stars_stay_where_they_are_when_the_window_is_resized_or_moved() {
        let small = Rect::from_min_size(pos2(300.0, 40.0), vec2(900.0, 600.0));
        let large = Rect::from_min_size(pos2(0.0, 0.0), vec2(1900.0, 1000.0));
        let seen = stars(small);
        assert!(seen.len() > 100, "{}", seen.len());
        let of_large = stars(large);
        let within: Vec<_> = of_large
            .into_iter()
            .filter(|star| small.contains(star.at))
            .collect();
        assert_eq!(within, seen);
        // Some bright ones, more faint ones.
        let bright = seen.iter().filter(|star| star.radius > 1.2).count();
        assert!(
            bright > 0 && bright * 4 < seen.len(),
            "{bright} of {}",
            seen.len()
        );
    }

    #[test]
    fn a_very_large_window_draws_a_bounded_number_of_stars() {
        let full_hd = stars(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))).len();
        let eight_k = stars(Rect::from_min_size(Pos2::ZERO, vec2(7680.0, 4320.0))).len();
        let huge = stars(Rect::from_min_size(Pos2::ZERO, vec2(30_000.0, 20_000.0))).len();
        assert!(full_hd > 500, "{full_hd}");
        assert!(eight_k < MOST_CELLS as usize, "{eight_k}");
        assert!(huge < MOST_CELLS as usize, "{huge}");
        assert!(stars(Rect::NOTHING).is_empty());
    }

    #[test]
    fn the_sky_goes_from_pale_at_the_horizon_to_blue_above() {
        assert_eq!(sky(0.0), Color32::from_rgb(204, 219, 235));
        assert_eq!(sky(1.0), Color32::from_rgb(56, 102, 173));
        assert_eq!(sky(-1.0), sky(0.0));
        let higher = sky(SKY_AT_TOP);
        assert!(higher.b() > higher.r() + 60, "{higher:?}");
    }
}
