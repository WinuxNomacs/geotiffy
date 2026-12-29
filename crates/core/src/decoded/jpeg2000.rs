//! JPEG 2000, decoded by `hayro-jpeg2000`. It decodes whole images only, so each tile is handed to it as an image of its own.

use std::time::{Duration, Instant};

use hayro_jpeg2000::{CancelHandle, DecodeSettings, DecoderContext, Image};

use crate::error::{Error, Result, printable};

use super::boxes::{Part, parts};
use super::picture::{Colours, Numbers, Picture, Place, Rect, Source};
use super::tiff::ReadAt;
use super::units::{Attempt, Failure};
use super::{MOST_DECODED, georeference};

/// What a file with boxes starts with, and one without.
pub(super) const SIGNATURE: &[u8] = b"\x00\x00\x00\x0CjP  \r\n\x87\n";
pub(super) const BARE_SIGNATURE: &[u8] = b"\xFF\x4F\xFF\x51";

/// A tile that takes longer is taken for one made to take forever.
const LONGEST: Duration = Duration::from_secs(60);
/// The most bytes of the header before the first tile.
const MOST_HEADER: usize = 16 * 1024 * 1024;
const MOST_TILE_PARTS: usize = 1_000_000;
/// Of a tile, each with its own small parts: the decoder sets all of them up before it looks at the pixels.
const MOST_PACKETS: u64 = 4_000_000;
const MOST_CODE_BLOCKS: u64 = 4_000_000;
/// Of the whole file, each counted before anything is decoded: the components of every tile.
const MOST_PARTS: u64 = 10_000_000;
/// Numbers with more bits are not held exactly by the fractions the decoder works with.
const MOST_BITS: u8 = 24;

const START: u16 = 0xFF4F;
const SIZES: u16 = 0xFF51;
const CODING: u16 = 0xFF52;
const CODING_OF_ONE: u16 = 0xFF53;
const TILE_LENGTHS: u16 = 0xFF55;
const PACKET_LENGTHS: u16 = 0xFF57;
const PACKED_HEADERS: u16 = 0xFF60;
const TILE_PART: u16 = 0xFF90;
const DATA: u16 = 0xFF93;
const END: u16 = 0xFFD9;

/// How the pixels of a component are coded.
#[derive(Debug, Clone)]
struct Coding {
    /// How often the size can be halved.
    levels: u8,
    /// Powers of two: the width and height of a block.
    block: (u32, u32),
    /// The same for the areas of each level, from the coarsest, or none for areas without a limit.
    precincts: Vec<(u32, u32)>,
}

#[derive(Debug, Clone)]
struct Component {
    bits: u8,
    is_signed: bool,
}

pub(super) struct Jpeg2000 {
    /// The markers before the first tile, without those that speak of all tiles. The sizes come first.
    header: Vec<u8>,
    layers: u16,
    /// The area of the picture in the coordinates of the file.
    area: Rect,
    /// The size of a tile, and where the first one starts.
    tile: (u32, u32),
    origin: (u32, u32),
    across: u32,
    components: Vec<Component>,
    /// The component that each band shows.
    bands: Vec<usize>,
    /// How many bits the opacity has when it is spread to the numbers of the other bands.
    spread: Option<(usize, u8)>,
    is_luma: bool,
    numbers: Numbers,
    /// Where the parts of each tile lie in the file.
    tiles: Vec<Vec<(u64, u64)>>,
    levels: u8,
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn damaged() -> Error {
    Error::new("the header of the JPEG 2000 data is damaged")
}

/// What the boxes around the pixels say.
#[derive(Default)]
struct Around {
    /// The number of the colours, when the file names a kind.
    colours: Option<u32>,
    /// What each value stands for, in 16 bits a colour.
    palette: Option<Vec<[u16; 3]>>,
    /// For each component, whether it is opacity, and which colour it belongs to.
    roles: Vec<(usize, bool, u16)>,
}

pub(super) fn open(read: ReadAt<'_>, length: u64) -> Result<(Picture, Jpeg2000)> {
    let head = read(0, 12.min(length as usize))?;
    if head.starts_with(BARE_SIGNATURE) {
        return Jpeg2000::read(read, 0, length, &Around::default(), None);
    }
    let parts = parts(read, 0, length)?;
    let pixels = (parts.iter())
        .find(|part| &part.kind == b"jp2c")
        .ok_or_else(|| Error::new("the JPEG 2000 file holds no pixels"))?;
    let around = Around::of(read, &parts)?;
    let place = georeference::of(read, &parts)?;
    let end = pixels.start + pixels.length;
    Jpeg2000::read(read, pixels.start, end, &around, place)
}

impl Around {
    fn of(read: ReadAt<'_>, parts: &[Part]) -> Result<Around> {
        let mut around = Around::default();
        for part in parts {
            match &part.kind {
                b"colr" if around.colours.is_none() => {
                    let contents = part.contents(read, 64 * 1024 * 1024)?;
                    if contents.first() == Some(&1) {
                        around.colours = long(&contents, 3);
                    }
                }
                b"pclr" => {
                    around.palette = palette(&part.contents(read, 1024 * 1024)?);
                    if around.palette.is_none() {
                        return Err(Error::new("its palette is damaged or of an unusual kind"));
                    }
                }
                b"cdef" => {
                    let contents = part.contents(read, 1024 * 1024)?;
                    around.roles = (contents
                        .get(2..)
                        .unwrap_or_default()
                        .as_chunks::<6>()
                        .0
                        .iter())
                    .filter_map(|role| {
                        let (component, kind) = (short(role, 0)?, short(role, 2)?);
                        Some((component.into(), kind == 1 || kind == 2, short(role, 4)?))
                    })
                    .collect();
                }
                _ => {}
            }
        }
        Ok(around)
    }
}

/// The colours of a palette with three or four columns of at most 8 bits.
fn palette(contents: &[u8]) -> Option<Vec<[u16; 3]>> {
    let entries = short(contents, 0)? as usize;
    let columns = *contents.get(2)? as usize;
    let depths = contents.get(3..3 + columns)?;
    if !(1..=256).contains(&entries) || columns < 3 || depths.iter().any(|&bits| bits != 7) {
        return None;
    }
    let values = contents.get(3 + columns..)?;
    (0..entries)
        .map(|entry| {
            let colour = values.get(entry * columns..entry * columns + 3)?;
            Some([colour[0], colour[1], colour[2]].map(|level| u16::from(level) * 257))
        })
        .collect()
}

impl Coding {
    /// From what follows the number of layers and the like: the levels, the size of blocks, and those of areas.
    fn read(bytes: &[u8], has_precincts: bool) -> Option<Coding> {
        let levels = *bytes.first()?;
        let block = (u32::from(*bytes.get(1)?) + 2, u32::from(*bytes.get(2)?) + 2);
        if levels > 32 || block.0 > 10 || block.1 > 10 || block.0 + block.1 > 12 {
            return None;
        }
        let precincts = match has_precincts {
            true => (bytes.get(5..6 + levels as usize)?.iter())
                .map(|&size| (u32::from(size & 15), u32::from(size >> 4)))
                .collect(),
            false => Vec::new(),
        };
        Some(Coding {
            levels,
            block,
            precincts,
        })
    }

    /// How many areas and blocks it makes of a tile. Each is something the decoder sets up.
    fn count(&self, tile: Rect) -> (u64, u64) {
        let (mut areas, mut blocks) = (0_u64, 0_u64);
        let pieces = |from: u64, to: u64, power: u32| to.div_ceil(1 << power) - (from >> power);
        for resolution in 0..=self.levels {
            let level = tile.reduced(self.levels - resolution);
            let (wide, high) =
                (self.precincts.get(resolution as usize).copied()).unwrap_or((15, 15));
            if level.width() == 0 || level.height() == 0 {
                continue;
            }
            let here =
                pieces(level.left, level.right, wide) * pieces(level.top, level.bottom, high);
            areas = areas.saturating_add(here);
            // Those of the bands of a level are half as large.
            let half = u32::from(resolution > 0);
            let block = (
                self.block.0.min(wide.saturating_sub(half)),
                self.block.1.min(high.saturating_sub(half)),
            );
            let bands = if resolution == 0 { 1 } else { 3 };
            let part = tile.reduced((self.levels - resolution) + half as u8);
            let here = (part.width() / (1 << block.0) + 2) * (part.height() / (1 << block.1) + 2);
            // An area has its own blocks, even if they are partly outside.
            blocks = blocks.saturating_add(here.saturating_mul(bands));
        }
        (areas, blocks)
    }
}

impl Jpeg2000 {
    fn read(
        read: ReadAt<'_>,
        start: u64,
        end: u64,
        around: &Around,
        place: Option<Place>,
    ) -> Result<(Picture, Jpeg2000)> {
        if short(&read(start, 2)?, 0) != Some(START) {
            return Err(damaged());
        }
        let mut at = start + 2;
        let mut header = Vec::new();
        let mut sizes = None;
        let mut coding = None;
        let mut codings = Vec::new();
        loop {
            let head = read(at, 4)?;
            let marker = short(&head, 0).ok_or_else(damaged)?;
            if marker == TILE_PART {
                break;
            }
            let length = short(&head, 2).ok_or_else(damaged)?;
            if marker < 0xFF00 || length < 2 || header.len() > MOST_HEADER {
                return Err(damaged());
            }
            let whole = read(at, usize::from(length) + 2)?;
            at += whole.len() as u64;
            match marker {
                SIZES if sizes.is_none() && header.is_empty() => sizes = Some(whole.clone()),
                SIZES => return Err(damaged()),
                CODING => coding = Some(coding_of(&whole).ok_or_else(damaged)?),
                CODING_OF_ONE => codings.push(whole.clone()),
                TILE_LENGTHS | PACKET_LENGTHS => continue,
                PACKED_HEADERS => {
                    return Err(Error::new(
                        "it keeps the headers of all tiles together, which is not supported",
                    ));
                }
                _ => {}
            }
            header.extend_from_slice(&whole);
        }
        let sizes = sizes.ok_or_else(damaged)?;
        let (layers, coding) = coding.ok_or_else(damaged)?;
        let number = |index: usize| long(&sizes, 6 + 4 * index).ok_or_else(damaged);
        let area = Rect {
            left: number(2)?.into(),
            top: number(3)?.into(),
            right: number(0)?.into(),
            bottom: number(1)?.into(),
        };
        let tile = (number(4)?, number(5)?);
        let origin = (number(6)?, number(7)?);
        let count = usize::from(short(&sizes, 38).ok_or_else(damaged)?);
        let is_sound = area.left < area.right
            && area.top < area.bottom
            && tile.0 > 0
            && tile.1 > 0
            && u64::from(origin.0) <= area.left
            && u64::from(origin.1) <= area.top
            && u64::from(origin.0) + u64::from(tile.0) > area.left
            && u64::from(origin.1) + u64::from(tile.1) > area.top
            && count > 0
            && sizes.len() == 40 + 3 * count;
        if !is_sound {
            return Err(damaged());
        }
        let mut components = Vec::new();
        for component in sizes[40..].as_chunks::<3>().0 {
            if component[1..] != [1, 1] {
                return Err(Error::new(
                    "its colours are stored at a lower resolution than its brightness, which is not supported",
                ));
            }
            let bits = (component[0] & 0x7F) + 1;
            if bits > MOST_BITS {
                return Err(Error::new(format!(
                    "its numbers have {bits} bits, of which at most {MOST_BITS} can be read exactly"
                )));
            }
            components.push(Component {
                bits,
                is_signed: component[0] & 0x80 != 0,
            });
        }
        let across = (area.right - u64::from(origin.0)).div_ceil(tile.0.into());
        let down = (area.bottom - u64::from(origin.1)).div_ceil(tile.1.into());
        if across * down > 65_535 {
            return Err(damaged());
        }
        if across * down * count as u64 > MOST_PARTS {
            return Err(Error::new("its tiles are cut into too many pieces"));
        }

        let mut all = vec![coding; count];
        for one in &codings {
            let (component, coding) = coding_of_one(one, count).ok_or_else(damaged)?;
            *all.get_mut(component).ok_or_else(damaged)? = coding;
        }
        let levels = all.iter().map(|coding| coding.levels).min().unwrap_or(0);
        let tiles = tile_parts(read, at, end, (across * down) as usize)?;

        let mut file = Jpeg2000 {
            header,
            layers,
            area,
            tile,
            origin,
            across: across as u32,
            bands: (0..count).collect(),
            spread: None,
            is_luma: around.colours == Some(18) && count >= 3,
            numbers: Numbers::Byte,
            components,
            tiles,
            levels,
        };
        for index in 0..file.tiles.len() {
            file.check(&all, file.tile_area(index))?;
        }
        let picture = file.describe(around, place)?;
        Ok((picture, file))
    }

    /// Refuses a tile that the decoder would need too much memory or time for.
    fn check(&self, codings: &[Coding], tile: Rect) -> Result<()> {
        let pixels = tile.width() * tile.height();
        if pixels.saturating_mul(4 * codings.len() as u64) > MOST_DECODED {
            return Err(Error::new(format!(
                "it stores its pixels in blocks of {} x {}, which is too large",
                tile.width(),
                tile.height()
            )));
        }
        let (mut packets, mut blocks) = (0_u64, 0_u64);
        for coding in codings {
            let (areas, more) = coding.count(tile);
            packets = packets.saturating_add(areas.saturating_mul(self.layers.into()));
            blocks = blocks.saturating_add(more);
        }
        if packets > MOST_PACKETS || blocks > MOST_CODE_BLOCKS {
            return Err(Error::new("its tiles are cut into too many pieces"));
        }
        Ok(())
    }

    fn describe(&mut self, around: &Around, place: Option<Place>) -> Result<Picture> {
        let count = self.components.len();
        // The colours in their order, then what is left.
        let mut order: Vec<(u16, usize)> = Vec::new();
        let mut opacity = None;
        for index in 0..count {
            let role = around.roles.iter().find(|role| role.0 == index);
            if let Some((_, true, _)) = role {
                opacity = opacity.or(Some(index));
            }
            let place = match role {
                Some(&(_, false, colour)) if (1..=3).contains(&colour) => colour,
                _ => 4,
            };
            order.push((place, index));
        }
        if around.roles.iter().any(|role| !role.1) {
            order.sort_unstable();
        }
        self.bands = order.into_iter().map(|(_, index)| index).collect();
        let opacity_band = opacity.and_then(|it| self.bands.iter().position(|&band| band == it));

        let others = |index: &usize| Some(*index) != opacity;
        let is_signed = (0..count)
            .filter(others)
            .any(|it| self.components[it].is_signed);
        // An unsigned band among signed ones needs a bit more.
        let bits = (0..count).filter(others).map(|index| {
            let component = &self.components[index];
            component.bits + u8::from(is_signed && !component.is_signed)
        });
        let bits = bits.max().unwrap_or(self.components[0].bits);
        self.numbers = match (bits, is_signed) {
            (..=8, false) => Numbers::Byte,
            (..=8, true) => Numbers::Int8,
            (..=16, false) => Numbers::UInt16,
            (..=16, true) => Numbers::Int16,
            (_, false) => Numbers::UInt32,
            (_, true) => Numbers::Int32,
        };
        self.spread = opacity
            .filter(|&index| self.components[index].bits < bits)
            .map(|index| (index, bits));
        let colours = count - usize::from(opacity.is_some());
        let shown = match (&around.palette, around.colours) {
            (Some(palette), _) if count == 1 && self.numbers == Numbers::Byte => {
                Colours::Palette(palette.clone())
            }
            (Some(_), _) => {
                return Err(Error::new("it has a palette for more than one band"));
            }
            (None, Some(16 | 18)) if colours >= 3 => Colours::Rgb,
            // GDAL calls three bands grey when it was not told what they are.
            (None, _) if colours == 3 => Colours::Rgb,
            _ => Colours::Grey,
        };
        Ok(Picture {
            size: (self.area.width() as usize, self.area.height() as usize),
            bands: count,
            numbers: self.numbers,
            colours: shown,
            opacity: opacity_band,
            levels: usize::from(self.levels),
            place,
            compression: Some("JPEG2000"),
            format: "JPEG 2000",
        })
    }

    fn tile_area(&self, index: usize) -> Rect {
        let along = |place: u64, origin: u32, size: u32, from: u64, to: u64| {
            let start = u64::from(origin) + place * u64::from(size);
            (start.max(from), (start + u64::from(size)).min(to))
        };
        let (row, column) = (
            index as u64 / u64::from(self.across),
            index as u64 % u64::from(self.across),
        );
        let area = self.area;
        let (left, right) = along(column, self.origin.0, self.tile.0, area.left, area.right);
        let (top, bottom) = along(row, self.origin.1, self.tile.1, area.top, area.bottom);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The tile as a file of its own.
    fn alone(&self, read: ReadAt<'_>, index: usize) -> Result<Vec<u8>> {
        let parts = &self.tiles[index];
        if parts.is_empty() {
            return Err(Error::new("a tile of the file is missing"));
        }
        let mut alone = START.to_be_bytes().to_vec();
        let start = alone.len();
        alone.extend_from_slice(&self.header);
        let tile = self.tile_area(index);
        let numbers = [
            tile.right,
            tile.bottom,
            tile.left,
            tile.top,
            self.tile.0.into(),
            self.tile.1.into(),
            tile.left,
            tile.top,
        ];
        for (index, number) in numbers.into_iter().enumerate() {
            let at = start + 6 + 4 * index;
            alone[at..at + 4].copy_from_slice(&(number as u32).to_be_bytes());
        }
        for &(from, bytes) in parts {
            let part = alone.len();
            alone.extend_from_slice(&read(from, bytes as usize)?);
            // It is tile 0 now, and one that went to the end of the file says how long it is.
            alone[part + 4..part + 6].fill(0);
            alone[part + 6..part + 10].copy_from_slice(&(bytes as u32).to_be_bytes());
            self.check_part(&alone[part..])?;
        }
        alone.extend_from_slice(&END.to_be_bytes());
        Ok(alone)
    }

    /// A tile can say anew how it is coded, for which the limits hold too.
    fn check_part(&self, part: &[u8]) -> Result<()> {
        let mut at = 12;
        while let Some(marker) = short(part, at).filter(|&marker| marker != DATA) {
            let length = usize::from(short(part, at + 2).ok_or_else(damaged)?);
            let whole = part.get(at..at + 2 + length).ok_or_else(damaged)?;
            let coding = match marker {
                CODING => {
                    let (layers, coding) = coding_of(whole).ok_or_else(damaged)?;
                    if layers > self.layers.max(64) {
                        return Err(Error::new("its tiles are cut into too many pieces"));
                    }
                    Some(coding)
                }
                CODING_OF_ONE => {
                    let count = self.components.len();
                    Some(coding_of_one(whole, count).ok_or_else(damaged)?.1)
                }
                _ => None,
            };
            if let Some(coding) = coding {
                let largest = Rect {
                    left: 0,
                    top: 0,
                    right: u64::from(self.tile.0).min(self.area.width()),
                    bottom: u64::from(self.tile.1).min(self.area.height()),
                };
                self.check(&vec![coding; self.components.len()], largest)?;
            }
            at += 2 + length.max(2);
        }
        Ok(())
    }
}

fn coding_of(marker: &[u8]) -> Option<(u16, Coding)> {
    let style = *marker.get(4)?;
    let coding = Coding::read(marker.get(9..)?, style & 1 != 0)?;
    Some((short(marker, 6)?, coding))
}

fn coding_of_one(marker: &[u8], components: usize) -> Option<(usize, Coding)> {
    let (component, rest) = match components < 257 {
        true => (usize::from(*marker.get(4)?), 5),
        false => (usize::from(short(marker, 4)?), 6),
    };
    let style = *marker.get(rest)?;
    let coding = Coding::read(marker.get(rest + 1..)?, style & 1 != 0)?;
    Some((component, coding))
}

/// Where the parts of each tile lie, by the lengths they give.
fn tile_parts(
    read: ReadAt<'_>,
    mut at: u64,
    end: u64,
    count: usize,
) -> Result<Vec<Vec<(u64, u64)>>> {
    let mut tiles = vec![Vec::new(); count];
    let mut known = 0;
    // The rest of a file that was cut off is missing, which shows when those tiles are read.
    while end.saturating_sub(at) >= 12 {
        let head = read(at, 12)?;
        if short(&head, 0) != Some(TILE_PART) {
            break;
        }
        let tile = usize::from(short(&head, 4).ok_or_else(damaged)?);
        let length = match long(&head, 6).ok_or_else(damaged)? {
            // To the end, where the last marker is.
            0 => {
                let has_end = short(&read(end - 2, 2)?, 0) == Some(END);
                end - at - if has_end { 2 } else { 0 }
            }
            length => length.into(),
        };
        known += 1;
        if length < 14 || known > MOST_TILE_PARTS {
            return Err(damaged());
        }
        if length <= end - at && length <= u32::MAX.into() {
            tiles.get_mut(tile).ok_or_else(damaged)?.push((at, length));
        }
        at += length;
    }
    Ok(tiles)
}

impl Source for Jpeg2000 {
    fn count(&self) -> usize {
        self.tiles.len()
    }

    fn largest(&self) -> usize {
        let within = |size: u32, whole: u64| u64::from(size).min(whole) as usize;
        within(self.tile.0, self.area.width()) * within(self.tile.1, self.area.height())
    }

    fn units(&self, level: usize, wanted: Rect) -> Vec<(usize, Rect)> {
        // In the coordinates of the file, reduced as its tiles are.
        let area = self.area.reduced(level as u8);
        let within = |index: usize| {
            let tile = self.tile_area(index).reduced(level as u8);
            Rect {
                left: tile.left - area.left,
                top: tile.top - area.top,
                right: tile.right - area.left,
                bottom: tile.bottom - area.top,
            }
        };
        let across = self.across as usize;
        let columns = (0..across).filter(|&column| {
            let tile = within(column);
            tile.left < wanted.right && tile.right > wanted.left
        });
        let columns: Vec<usize> = columns.collect();
        let rows = (0..self.tiles.len() / across).filter(|&row| {
            let tile = within(row * across);
            tile.top < wanted.bottom && tile.bottom > wanted.top
        });
        rows.flat_map(|row| columns.iter().map(move |column| row * across + column))
            .map(|index| (index, within(index)))
            .collect()
    }

    fn decode(&self, read: ReadAt<'_>, level: usize, index: usize) -> Attempt<Vec<u8>> {
        let reading = |error: Error| Failure {
            message: error.to_string(),
            is_lasting: false,
        };
        let failed = |message: String| Failure {
            message,
            is_lasting: true,
        };
        let alone = self.alone(read, index).map_err(reading)?;
        let whole = self.tile_area(index);
        let size = whole.reduced(level as u8);
        let (width, height) = (size.width() as usize, size.height() as usize);
        let count = self.components.len();
        let mut decoded = vec![0; width * height * count * self.numbers.bytes()];
        if decoded.is_empty() {
            return Ok(decoded);
        }
        let started = Instant::now();
        let halved = |length: u64| u32::try_from((length >> level).max(1)).unwrap_or(u32::MAX);
        let settings = DecodeSettings {
            strict: true,
            target_resolution: (level > 0).then(|| (halved(whole.width()), halved(whole.height()))),
            cancel: Some(CancelHandle::new(move || started.elapsed() > LONGEST)),
            ..DecodeSettings::default()
        };
        let cannot = |error: &dyn std::fmt::Display| match started.elapsed() > LONGEST {
            true => failed("a tile takes too long to decode".into()),
            false => failed(format!(
                "a tile cannot be decoded: {}",
                printable(&error.to_string())
            )),
        };
        let channels = count.min(255) as u8;
        let image =
            Image::from_codestream(&alone, channels, &settings).map_err(|it| cannot(&it))?;
        let mut context = DecoderContext::default();
        let result = image.decode(&mut context).map_err(|it| cannot(&it))?;
        let planes = result.components();
        // What the decoder gives is the size asked for, or larger where this tile cannot be halved so often.
        let given = (0..=level as u8)
            .rev()
            .map(|level| whole.reduced(level))
            .find(|given| {
                (planes.first()).is_some_and(|plane| {
                    plane.samples().len() as u64 == given.width() * given.height()
                })
            })
            .filter(|_| planes.len() == count)
            .ok_or_else(|| failed("a tile has another size than the file says".into()))?;
        let places = Places {
            from: (given.width() as usize, given.height() as usize),
            to: (width, height),
        };
        let mut taken = Vec::with_capacity(count);
        for &component in &self.bands {
            let about = &self.components[component];
            // The decoder takes all numbers for unsigned, and moves them up.
            let half = (1_u32 << (about.bits - 1)) as f32;
            let top = ((1_u64 << about.bits) - 1) as f32;
            let (moved, low, high) = match about.is_signed {
                true => (half, -half, half - 1.0),
                false => (0.0, 0.0, top),
            };
            let larger = (self.spread)
                .filter(|(index, _)| *index == component)
                .map_or(1.0, |(_, bits)| ((1_u64 << bits) - 1) as f32 / top);
            let plane = places.nearest(planes[component].samples());
            let plane = (plane.into_iter())
                .map(|value| ((value - moved).round().clamp(low, high) * larger).round());
            taken.push(plane.collect::<Vec<f32>>());
        }
        if self.is_luma {
            to_rgb(&mut taken, self.components[0].bits);
        }
        for (band, plane) in taken.iter().enumerate() {
            self.numbers.store(plane, band, count, &mut decoded);
        }
        Ok(decoded)
    }
}

/// From one size to a smaller one.
struct Places {
    from: (usize, usize),
    to: (usize, usize),
}

impl Places {
    fn nearest(&self, samples: &[f32]) -> Vec<f32> {
        if self.from == self.to {
            return samples.to_vec();
        }
        let mut taken = Vec::with_capacity(self.to.0 * self.to.1);
        for y in 0..self.to.1 {
            let row = y * self.from.1 / self.to.1 * self.from.0;
            taken.extend((0..self.to.0).map(|x| samples[row + x * self.from.0 / self.to.0]));
        }
        taken
    }
}

/// Brightness and two differences of colour to red, green and blue, by the numbers of sYCC (IEC 61966-2-1).
fn to_rgb(planes: &mut [Vec<f32>], bits: u8) {
    let half = (1_u32 << (bits - 1)) as f32;
    let top = ((1_u64 << bits) - 1) as f32;
    for index in 0..planes[0].len() {
        let (y, blue, red) = (
            planes[0][index],
            planes[1][index] - half,
            planes[2][index] - half,
        );
        let colours = [
            y + 1.402 * red,
            y - 0.344_136 * blue - 0.714_136 * red,
            y + 1.772 * blue,
        ];
        for (plane, colour) in planes.iter_mut().zip(colours) {
            plane[index] = colour.round().clamp(0.0, top);
        }
    }
}
