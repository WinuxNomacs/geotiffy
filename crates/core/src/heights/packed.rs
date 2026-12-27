//! The world's geoid models as the program carries them: whole numbers of steps, in square pieces that are each compressed on
//! their own, so that a survey needs only one or two of them. `cargo xtask fetch` packs them from the published files, which
//! is why this file uses nothing else of the engine.
//!
//! The published files hold fractions of 32 bits, whose last digits are noise and do not compress. In a piece each number is
//! kept as what it differs from the one that its neighbours to the left, above, and above to the left make likely. Those
//! differences are small, so their upper bytes, which come first, are nearly all 0.
//!
//! A file: `MAGIC`, then the checksum of the published file as 64 letters, then the columns, the rows and the micrometres in a step as `u32`, then where each piece ends, counted
//! from the end of this list, as `u32`, then the pieces from the north west on, along the rows. All of it little-endian.

use std::io::{Read, Write};

const MAGIC: &[u8; 8] = b"heights1";
/// How many numbers a piece is wide and high. Those at the east and south edges can be smaller.
pub const SIDE: usize = 240;
/// How long a checksum is: SHA-256 in hexadecimal digits.
const CHECKSUM: usize = 64;
const START: usize = MAGIC.len() + CHECKSUM + 3 * 4;

/// Packs the rows of a grid from the north down, in metres, which are those of the file with this checksum. An error when it holds what is no height.
pub fn pack(
    values: &[f32],
    columns: usize,
    rows: usize,
    micrometres: u32,
    checksum: &str,
) -> Result<Vec<u8>, String> {
    if values.len() != columns * rows || values.is_empty() || checksum.len() != CHECKSUM {
        return Err("the grid has another size than it says".into());
    }
    let step = f64::from(micrometres) / 1e6;
    let mut ends = Vec::new();
    let mut pieces = Vec::new();
    for top in (0..rows).step_by(SIDE) {
        for left in (0..columns).step_by(SIDE) {
            let (width, height) = (SIDE.min(columns - left), SIDE.min(rows - top));
            let mut steps = Vec::with_capacity(width * height);
            for y in top..top + height {
                for &value in &values[y * columns + left..][..width] {
                    let number = (f64::from(value) / step).round();
                    // No geoid is farther from its ellipsoid than about 110 m.
                    if number.is_nan() || number.abs() > f64::from(i16::MAX) {
                        return Err(format!("the grid holds {value}, which is no height"));
                    }
                    steps.push(number as i32);
                }
            }
            let (mut upper, mut lower) = (Vec::new(), Vec::new());
            for (index, &number) in steps.iter().enumerate() {
                let difference = number - likely(&steps, width, index);
                // 0, -1, 1, -2, 2 become 0, 1, 2, 3, 4.
                let folded = ((difference << 1) ^ (difference >> 31)) as u32;
                let folded = u16::try_from(folded).map_err(|_| "the grid jumps too far")?;
                upper.push((folded >> 8) as u8);
                lower.push(folded as u8);
            }
            let mut packer =
                flate2::write::DeflateEncoder::new(&mut pieces, flate2::Compression::best());
            (packer.write_all(&upper))
                .and_then(|()| packer.write_all(&lower))
                .and_then(|()| packer.finish().map(drop))
                .map_err(|error| error.to_string())?;
            ends.push(u32::try_from(pieces.len()).map_err(|_| "the grid is too large")?);
        }
    }
    let mut file = MAGIC.to_vec();
    file.extend(checksum.as_bytes());
    for number in [columns as u32, rows as u32, micrometres] {
        file.extend(number.to_le_bytes());
    }
    for end in ends {
        file.extend(end.to_le_bytes());
    }
    file.extend(pieces);
    Ok(file)
}

/// What the number at `index` is likely to be, from those before it in its piece.
fn likely(steps: &[i32], width: usize, index: usize) -> i32 {
    match (index.is_multiple_of(width), index >= width) {
        (false, true) => steps[index - 1] + steps[index - width] - steps[index - width - 1],
        (false, false) => steps[index - 1],
        (true, true) => steps[index - width],
        (true, false) => 0,
    }
}

/// A packed grid, whose pieces are unpacked one at a time.
#[derive(Debug, Clone, Copy)]
pub struct Packed {
    bytes: &'static [u8],
    /// Of the published file that it was packed from.
    pub checksum: &'static str,
    pub columns: usize,
    pub rows: usize,
    step: f64,
}

impl Packed {
    /// `None` when these are not the bytes of a packed grid.
    pub fn new(bytes: &'static [u8]) -> Option<Packed> {
        let (checksum, rest) = bytes.strip_prefix(MAGIC)?.split_at_checked(CHECKSUM)?;
        let number = |index: usize| -> Option<u32> {
            Some(u32::from_le_bytes(
                rest.get(index * 4..index * 4 + 4)?.try_into().ok()?,
            ))
        };
        let packed = Packed {
            bytes,
            checksum: std::str::from_utf8(checksum).ok()?,
            columns: number(0)? as usize,
            rows: number(1)? as usize,
            step: f64::from(number(2)?) / 1e6,
        };
        let is_whole = packed.columns > 0
            && packed.rows > 0
            && packed.piece_bytes(packed.pieces() - 1).is_some();
        is_whole.then_some(packed)
    }

    fn across(&self) -> usize {
        self.columns.div_ceil(SIDE)
    }

    fn pieces(&self) -> usize {
        self.across() * self.rows.div_ceil(SIDE)
    }

    fn piece_bytes(&self, piece: usize) -> Option<&'static [u8]> {
        let end = |piece: usize| -> Option<usize> {
            let at = START + piece * 4;
            let end = u32::from_le_bytes(self.bytes.get(at..at + 4)?.try_into().ok()?);
            Some(START + self.pieces() * 4 + end as usize)
        };
        let start = match piece {
            0 => START + self.pieces() * 4,
            _ => end(piece - 1)?,
        };
        self.bytes.get(start..end(piece)?)
    }

    /// The piece that a number is in, and its place there.
    pub fn place(&self, column: usize, row: usize) -> (usize, usize) {
        let left = column / SIDE;
        let width = SIDE.min(self.columns - left * SIDE);
        (
            row / SIDE * self.across() + left,
            row % SIDE * width + column % SIDE,
        )
    }

    /// The heights in a piece, in metres. `None` when its bytes are damaged.
    pub fn piece(&self, piece: usize) -> Option<Vec<f32>> {
        let (left, top) = (piece % self.across() * SIDE, piece / self.across() * SIDE);
        let width = SIDE.min(self.columns.checked_sub(left)?);
        let count = width * SIDE.min(self.rows.checked_sub(top)?);
        let mut bytes = Vec::with_capacity(count * 2);
        flate2::read::DeflateDecoder::new(self.piece_bytes(piece)?)
            .take(count as u64 * 2)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() != count * 2 {
            return None;
        }
        let mut steps: Vec<i32> = Vec::with_capacity(count);
        for index in 0..count {
            let folded = i32::from(bytes[index]) << 8 | i32::from(bytes[count + index]);
            let difference = (folded >> 1) ^ -(folded & 1);
            steps.push(likely(&steps, width, index).wrapping_add(difference));
        }
        Some(
            steps
                .into_iter()
                .map(|number| (f64::from(number) * self.step) as f32)
                .collect(),
        )
    }
}
