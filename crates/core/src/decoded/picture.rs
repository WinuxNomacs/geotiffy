//! What a decoder says of a picture, and the TIFF file that stands for it.

use std::ops::Range;

use super::tiff::{self, Field, Order};
use super::units::{Failure, Outcome};

/// The side of the tiles that GDAL sees, whatever the file has.
const TILE: usize = 512;
/// The most tiles of one level, whose places are listed.
const MOST_TILES: usize = 2_000_000;
/// The most bytes of one tile, enough for 1000 bands of 16 bits. A small file can say that it has thousands of bands.
const MOST_TILE_BYTES: u64 = 512 * 1024 * 1024;

/// An area in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rect {
    pub(super) left: u64,
    pub(super) top: u64,
    pub(super) right: u64,
    pub(super) bottom: u64,
}

impl Rect {
    pub(super) fn width(&self) -> u64 {
        self.right.saturating_sub(self.left)
    }

    pub(super) fn height(&self) -> u64 {
        self.bottom.saturating_sub(self.top)
    }

    /// The same area with its sides halved this often.
    pub(super) fn reduced(&self, times: u8) -> Rect {
        let halved = |place: u64| match 1_u64.checked_shl(times.into()) {
            Some(by) => place.div_ceil(by),
            None => u64::from(place > 0),
        };
        Rect {
            left: halved(self.left),
            top: halved(self.top),
            right: halved(self.right),
            bottom: halved(self.bottom),
        }
    }
}

/// The kind of number of all bands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Numbers {
    Byte,
    Int8,
    UInt16,
    Int16,
    UInt32,
    Int32,
    Float32,
    Float64,
}

impl Numbers {
    pub(super) fn bytes(self) -> usize {
        match self {
            Numbers::Byte | Numbers::Int8 => 1,
            Numbers::UInt16 | Numbers::Int16 => 2,
            Numbers::UInt32 | Numbers::Int32 | Numbers::Float32 => 4,
            Numbers::Float64 => 8,
        }
    }

    /// As TIFF numbers them.
    fn format(self) -> u16 {
        match self {
            Numbers::Byte | Numbers::UInt16 | Numbers::UInt32 => 1,
            Numbers::Int8 | Numbers::Int16 | Numbers::Int32 => 2,
            Numbers::Float32 | Numbers::Float64 => 3,
        }
    }

    /// Puts the values of a band between those of the others, with the lowest byte first.
    pub(super) fn store(self, plane: &[f32], band: usize, bands: usize, to: &mut [u8]) {
        let size = self.bytes();
        let pixels = to.chunks_exact_mut(bands * size);
        for (pixel, &value) in pixels.zip(plane) {
            let to = &mut pixel[band * size..(band + 1) * size];
            match self {
                Numbers::Byte => to[0] = value as u8,
                Numbers::Int8 => to[0] = (value as i8).cast_unsigned(),
                Numbers::UInt16 => to.copy_from_slice(&(value as u16).to_le_bytes()),
                Numbers::Int16 => to.copy_from_slice(&(value as i16).to_le_bytes()),
                Numbers::UInt32 => to.copy_from_slice(&(value as u32).to_le_bytes()),
                Numbers::Int32 => to.copy_from_slice(&(value as i32).to_le_bytes()),
                Numbers::Float32 => to.copy_from_slice(&value.to_le_bytes()),
                Numbers::Float64 => to.copy_from_slice(&f64::from(value).to_le_bytes()),
            }
        }
    }
}

pub(super) enum Colours {
    Grey,
    Rgb,
    Palette(Vec<[u16; 3]>),
}

/// The tags that say where a picture lies, and what its numbers mean.
pub(super) type Place = Vec<Field>;

pub(super) struct Picture {
    pub(super) size: (usize, usize),
    pub(super) bands: usize,
    pub(super) numbers: Numbers,
    pub(super) colours: Colours,
    /// The band that says how opaque pixels are, counted from 0.
    pub(super) opacity: Option<usize>,
    /// How many smaller versions the file holds, each half the size of the one before.
    pub(super) levels: usize,
    pub(super) place: Option<Place>,
    pub(super) compression: Option<&'static str>,
    pub(super) format: &'static str,
}

/// What decodes a picture, in units of its own: its tiles, or all of it.
pub(super) trait Source: Send + Sync {
    /// How many units each level has.
    fn count(&self) -> usize;

    /// The most pixels of a unit.
    fn largest(&self) -> usize;

    /// The units of a level that hold a part of this area, each with its own.
    fn units(&self, level: usize, wanted: Rect) -> Vec<(usize, Rect)>;

    /// The bands of a pixel lie together, with the lowest byte of each number first.
    fn decode(&self, read: tiff::ReadAt<'_>, level: usize, unit: usize)
    -> Result<Vec<u8>, Failure>;
}

/// The tiles of one image as GDAL sees them, one after the other in the file that stands for the picture.
#[derive(Debug, Clone)]
pub(super) struct Tiles {
    /// Where the first one starts, and from each to the next.
    pub(super) start: u64,
    pub(super) bytes: u64,
    pub(super) count: usize,
}

impl Tiles {
    pub(super) fn range(&self) -> Range<u64> {
        self.start..self.start + self.bytes * self.count as u64
    }
}

/// The start of a TIFF file that describes the picture, and where it says that the tiles are.
pub(super) fn as_tiff(picture: &Picture) -> Option<(Vec<u8>, Vec<Tiles>)> {
    let area = Rect {
        left: 0,
        top: 0,
        right: picture.size.0 as u64,
        bottom: picture.size.1 as u64,
    };
    let order = Order::Little;
    let pixel = picture.bands * picture.numbers.bytes();
    let bytes = (TILE * TILE * pixel) as u64;
    let mut sizes = Vec::new();
    for level in 0..=picture.levels.min(30) {
        let size = area.reduced(level as u8);
        // GDAL finds no use for one that is this small.
        if level > 0 && size.width().max(size.height()) < 128 {
            break;
        }
        sizes.push((size.width(), size.height()));
    }
    let counts: Vec<usize> = (sizes.iter())
        .map(|size| (size.0.div_ceil(TILE as u64) * size.1.div_ceil(TILE as u64)) as usize)
        .collect();
    if bytes > MOST_TILE_BYTES
        || counts[0] > MOST_TILES
        || sizes[0].0 > i32::MAX as u64
        || sizes[0].1 > i32::MAX as u64
    {
        return None;
    }
    let images = |start: u64| {
        let mut start = start;
        let mut images = Vec::new();
        let mut tiles = Vec::new();
        for (level, (&(width, height), &count)) in sizes.iter().zip(&counts).enumerate() {
            let here = Tiles {
                start,
                bytes,
                count,
            };
            let places: Vec<u64> = (0..count as u64).map(|tile| start + tile * bytes).collect();
            start = here.range().end;
            tiles.push(here);
            images.push(image(
                picture,
                level,
                (width, height),
                &places,
                bytes,
                order,
            ));
        }
        (images, tiles)
    };
    // The places have the same length whatever they are.
    let after = 16 + tiff::length(&images(0).0);
    let (images, tiles) = images(after);
    let mut file = tiff::head(order, 16);
    file.extend_from_slice(&tiff::write(&images, order, 16));
    debug_assert_eq!(file.len() as u64, after);
    Some((file, tiles))
}

fn image(
    picture: &Picture,
    level: usize,
    (width, height): (u64, u64),
    places: &[u64],
    bytes: u64,
    order: Order,
) -> Vec<Field> {
    let bands = picture.bands;
    let shorts = |tag: u16, values: &[u16]| Field::shorts(tag, values, order);
    let long = |tag: u16, value: u64| Field::long(tag, value as u32, order);
    let (photometric, colours) = match picture.colours {
        Colours::Grey => (1, 1),
        Colours::Rgb => (2, 3),
        Colours::Palette(_) => (3, 1),
    };
    let mut fields = vec![
        long(tiff::KIND_OF_IMAGE, u64::from(level > 0)),
        long(tiff::WIDTH, width),
        long(tiff::HEIGHT, height),
        shorts(tiff::BITS, &vec![picture.numbers.bytes() as u16 * 8; bands]),
        shorts(tiff::COMPRESSION, &[1]),
        shorts(tiff::PHOTOMETRIC, &[photometric]),
        shorts(tiff::SAMPLES, &[bands as u16]),
        shorts(tiff::PLANES, &[1]),
        long(tiff::TILE_WIDTH, TILE as u64),
        long(tiff::TILE_HEIGHT, TILE as u64),
        Field::places(tiff::TILE_OFFSETS, places, order),
        Field::places(tiff::TILE_BYTES, &vec![bytes; places.len()], order),
        shorts(tiff::SAMPLE_FORMAT, &vec![picture.numbers.format(); bands]),
    ];
    if bands > colours {
        let extra = |band: usize| if picture.opacity == Some(band) { 2 } else { 0 };
        let extra: Vec<u16> = (colours..bands).map(extra).collect();
        fields.push(shorts(tiff::EXTRA_SAMPLES, &extra));
    }
    if let Colours::Palette(palette) = &picture.colours {
        // All reds, then all greens, then all blues.
        let map: Vec<u16> = (0..3)
            .flat_map(|part| (0..256).map(move |entry| (part, entry)))
            .map(|(part, entry)| palette.get(entry).map_or(0, |colour| colour[part]))
            .collect();
        fields.push(shorts(tiff::COLOUR_MAP, &map));
    }
    if let (0, Some(place)) = (level, &picture.place) {
        fields.extend(place.iter().cloned());
    }
    fields
}

/// Puts together one tile as GDAL sees it, from the units it lies in.
pub(super) fn tile(
    picture: &Picture,
    source: &dyn Source,
    level: usize,
    index: usize,
    unit: &mut dyn FnMut(usize) -> Outcome,
) -> Result<Vec<u8>, Failure> {
    let size = Rect {
        left: 0,
        top: 0,
        right: picture.size.0 as u64,
        bottom: picture.size.1 as u64,
    }
    .reduced(level as u8);
    let across = (size.right as usize).div_ceil(TILE);
    let (left, top) = (
        (index % across * TILE) as u64,
        (index / across * TILE) as u64,
    );
    let area = Rect {
        left,
        top,
        right: (left + TILE as u64).min(size.right),
        bottom: (top + TILE as u64).min(size.bottom),
    };
    let pixel = picture.bands * picture.numbers.bytes();
    let mut tile = vec![0; TILE * TILE * pixel];
    for (index, whole) in source.units(level, area) {
        let decoded = unit(index)?;
        let (from, to) = (area.left.max(whole.left), area.right.min(whole.right));
        let bytes = to.saturating_sub(from) as usize * pixel;
        for y in area.top.max(whole.top)..area.bottom.min(whole.bottom) {
            let read = ((y - whole.top) * whole.width() + (from - whole.left)) as usize * pixel;
            let write = ((y - area.top) as usize * TILE + (from - area.left) as usize) * pixel;
            let part = decoded.get(read..read + bytes).ok_or_else(|| Failure {
                message: "a tile has another size than the file says".into(),
                is_lasting: true,
            })?;
            tile[write..write + bytes].copy_from_slice(part);
        }
    }
    Ok(tile)
}
