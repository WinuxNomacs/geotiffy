//! The structure of a TIFF file: enough to write one whose pixels are decoded when they are read, and to read the tags of one.

use crate::error::{Error, Result};

/// Fields larger than this are not taken over from a file.
const MOST_FIELD_BYTES: u64 = 256 * 1024 * 1024;
/// More images in one file than this are not looked at.
const MOST_IMAGES: usize = 1024;

pub(super) const WIDTH: u16 = 256;
pub(super) const HEIGHT: u16 = 257;
pub(super) const BITS: u16 = 258;
pub(super) const COMPRESSION: u16 = 259;
pub(super) const PHOTOMETRIC: u16 = 262;
pub(super) const STRIP_OFFSETS: u16 = 273;
pub(super) const SAMPLES: u16 = 277;
pub(super) const ROWS_PER_STRIP: u16 = 278;
pub(super) const STRIP_BYTES: u16 = 279;
pub(super) const PLANES: u16 = 284;
pub(super) const PREDICTOR: u16 = 317;
pub(super) const COLOUR_MAP: u16 = 320;
pub(super) const TILE_WIDTH: u16 = 322;
pub(super) const TILE_HEIGHT: u16 = 323;
pub(super) const TILE_OFFSETS: u16 = 324;
pub(super) const TILE_BYTES: u16 = 325;
pub(super) const EXTRA_SAMPLES: u16 = 338;
pub(super) const SAMPLE_FORMAT: u16 = 339;
pub(super) const KIND_OF_IMAGE: u16 = 254;
/// The tags that say where a GeoTIFF lies.
pub(super) const PLACE: [u16; 6] = [33550, 33922, 34264, 34735, 34736, 34737];
/// They point to other structures in the file, which is not copied.
const POINTERS: [u16; 4] = [330, 34665, 34853, 40965];

/// What GDAL writes of its own: a text of XML, and the value that stands for no data.
const GDAL_METADATA: u16 = 42112;
const GDAL_NODATA: u16 = 42113;

const ASCII: u16 = 2;
const SHORT: u16 = 3;
const LONG: u16 = 4;
const LONG8: u16 = 16;

/// Reads a part of a file.
pub(super) type ReadAt<'a> = &'a (dyn Fn(u64, usize) -> Result<Vec<u8>> + Sync);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Order {
    Little,
    Big,
}

impl Order {
    fn number(self, bytes: &[u8]) -> u64 {
        let add = |sum: u64, byte: &u8| sum << 8 | u64::from(*byte);
        match self {
            Order::Little => bytes.iter().rev().fold(0, add),
            Order::Big => bytes.iter().fold(0, add),
        }
    }

    fn put(self, number: u64, bytes: usize, to: &mut Vec<u8>) {
        match self {
            Order::Little => to.extend_from_slice(&number.to_le_bytes()[..bytes]),
            Order::Big => to.extend_from_slice(&number.to_be_bytes()[8 - bytes..]),
        }
    }
}

/// One tag with its values, in the order of bytes of its file.
#[derive(Debug, Clone)]
pub(super) struct Field {
    pub(super) tag: u16,
    kind: u16,
    count: u64,
    data: Vec<u8>,
}

impl Field {
    fn of(tag: u16, kind: u16, values: &[u64], order: Order) -> Field {
        let size = size_of_kind(kind).expect("a kind of ours");
        let mut data = Vec::with_capacity(values.len() * size);
        for &value in values {
            order.put(value, size, &mut data);
        }
        Field {
            tag,
            kind,
            count: values.len() as u64,
            data,
        }
    }

    pub(super) fn shorts(tag: u16, values: &[u16], order: Order) -> Field {
        let values: Vec<u64> = values.iter().map(|&value| value.into()).collect();
        Field::of(tag, SHORT, &values, order)
    }

    fn text(tag: u16, text: &str, order: Order) -> Field {
        let bytes = text.bytes().chain([0]).map(u64::from);
        Field::of(tag, ASCII, &bytes.collect::<Vec<_>>(), order)
    }

    /// The value that stands for no data.
    pub(super) fn nodata(value: &str, order: Order) -> Field {
        Field::text(GDAL_NODATA, value, order)
    }

    /// What the numbers of the first band are measured in.
    pub(super) fn unit(name: &str, order: Order) -> Field {
        let text = format!(
            "<GDALMetadata><Item name=\"UNITTYPE\" sample=\"0\" role=\"unittype\">{name}</Item></GDALMetadata>"
        );
        Field::text(GDAL_METADATA, &text, order)
    }

    pub(super) fn long(tag: u16, value: u32, order: Order) -> Field {
        Field::of(tag, LONG, &[value.into()], order)
    }

    pub(super) fn places(tag: u16, values: &[u64], order: Order) -> Field {
        Field::of(tag, LONG8, values, order)
    }

    /// Its values, when they are whole numbers.
    pub(super) fn numbers(&self, order: Order) -> Vec<u64> {
        match self.kind {
            1 | SHORT | LONG | 13 | LONG8 | 18 => {
                let size = size_of_kind(self.kind).expect("one of the list");
                (self.data.chunks_exact(size))
                    .map(|value| order.number(value))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The same values in another order of bytes.
    fn turned(mut self, from: Order, to: Order) -> Field {
        if from != to {
            // A fraction is two numbers of four bytes.
            let size = match self.kind {
                5 | 10 => 4,
                kind => size_of_kind(kind).unwrap_or(1),
            };
            turn(&mut self.data, size);
        }
        self
    }
}

/// Reverses the bytes of each number.
pub(super) fn turn(bytes: &mut [u8], size: usize) {
    if size > 1 {
        bytes.chunks_exact_mut(size).for_each(<[u8]>::reverse);
    }
}

fn size_of_kind(kind: u16) -> Option<usize> {
    match kind {
        1 | 2 | 6 | 7 => Some(1),
        SHORT | 8 => Some(2),
        LONG | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 | LONG8 | 17 | 18 => Some(8),
        _ => None,
    }
}

/// The images of a file, each as its tags.
pub(super) struct Structure {
    pub(super) order: Order,
    pub(super) images: Vec<Vec<Field>>,
}

impl Structure {
    pub(super) fn read(read: ReadAt<'_>) -> Result<Structure> {
        let broken = || Error::new("the structure of the TIFF file is damaged");
        let head = read(0, 8)?;
        let order = match head.get(..2) {
            Some(b"II") => Order::Little,
            Some(b"MM") => Order::Big,
            _ => return Err(Error::new("not a TIFF file")),
        };
        let is_big = match order.number(&head[2..4]) {
            42 => false,
            43 => true,
            _ => return Err(Error::new("not a TIFF file")),
        };
        // The sizes of an offset, of the number of tags, and of a tag.
        let (wide, counted, entry) = if is_big { (8, 8, 20) } else { (4, 2, 12) };
        let mut next = match is_big {
            true => order.number(&read(8, 8)?),
            false => order.number(&head[4..8]),
        };
        let mut images = Vec::new();
        let mut seen = Vec::new();
        let mut taken = 0;
        while next != 0 {
            if seen.contains(&next) || seen.len() == MOST_IMAGES {
                return Err(broken());
            }
            seen.push(next);
            let count = order.number(&read(next, counted)?);
            if count > 4096 {
                return Err(broken());
            }
            let table = next.checked_add(counted as u64).ok_or_else(broken)?;
            let table_bytes = count as usize * entry;
            let tags = read(table, table_bytes + wide)?;
            let mut fields = Vec::new();
            for tag in tags[..table_bytes].chunks_exact(entry) {
                let kind = order.number(&tag[2..4]) as u16;
                let count = order.number(&tag[4..4 + wide]);
                let value = &tag[4 + wide..];
                let Some(size) = size_of_kind(kind) else {
                    continue;
                };
                let bytes = (count.checked_mul(size as u64))
                    .filter(|&bytes| bytes <= MOST_FIELD_BYTES)
                    .ok_or_else(broken)?;
                taken += bytes;
                if taken > MOST_FIELD_BYTES {
                    return Err(broken());
                }
                let data = match bytes as usize {
                    bytes if bytes <= wide => value[..bytes].to_vec(),
                    bytes => read(order.number(value), bytes)?,
                };
                fields.push(Field {
                    tag: order.number(&tag[..2]) as u16,
                    kind,
                    count,
                    data,
                });
            }
            images.push(fields);
            next = order.number(&tags[table_bytes..]);
        }
        Ok(Structure { order, images })
    }
}

/// The tags that say where the first image of a TIFF file in memory lies, in the order of bytes asked for.
pub(super) fn place_of(file: &[u8], order: Order) -> Result<Vec<Field>> {
    let structure = Structure::read(&|from, bytes| {
        (usize::try_from(from).ok())
            .and_then(|from| file.get(from..from.checked_add(bytes)?))
            .map(<[u8]>::to_vec)
            .ok_or_else(|| Error::new("what says where the file lies is damaged"))
    })?;
    let fields = structure.images.into_iter().next().unwrap_or_default();
    Ok((fields.into_iter())
        .filter(|field| PLACE.contains(&field.tag))
        .map(|field| field.turned(structure.order, order))
        .collect())
}

/// The bytes a TIFF file starts with, when its first image is at `first`.
pub(super) fn head(order: Order, first: u64) -> Vec<u8> {
    let mut bytes = match order {
        Order::Little => b"II".to_vec(),
        Order::Big => b"MM".to_vec(),
    };
    order.put(43, 2, &mut bytes);
    order.put(8, 2, &mut bytes);
    order.put(0, 2, &mut bytes);
    order.put(first, 8, &mut bytes);
    bytes
}

/// How many bytes [`write`] makes of these.
pub(super) fn length(images: &[Vec<Field>]) -> u64 {
    (images.iter())
        .map(|fields| {
            let kept = fields.iter().filter(|field| !is_pointer(field));
            let data = kept
                .clone()
                .map(|field| field.data.len().next_multiple_of(8));
            let apart: usize = data.filter(|&bytes| bytes > 8).sum();
            (8 + 20 * kept.count() + 8).next_multiple_of(8) + apart
        })
        .sum::<usize>() as u64
}

fn is_pointer(field: &Field) -> bool {
    POINTERS.contains(&field.tag)
}

/// The images one after the other, for a file that has them from `start` on, which is a multiple of 8.
pub(super) fn write(images: &[Vec<Field>], order: Order, start: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (index, fields) in images.iter().enumerate() {
        let mut fields: Vec<&Field> = fields.iter().filter(|field| !is_pointer(field)).collect();
        fields.sort_by_key(|field| field.tag);
        let table = (8 + 20 * fields.len() + 8).next_multiple_of(8);
        let mut apart = start + (bytes.len() + table) as u64;
        let mut data = Vec::new();
        order.put(fields.len() as u64, 8, &mut bytes);
        for field in &fields {
            order.put(field.tag.into(), 2, &mut bytes);
            order.put(field.kind.into(), 2, &mut bytes);
            order.put(field.count, 8, &mut bytes);
            let mut value = field.data.clone();
            value.resize(value.len().next_multiple_of(8).max(8), 0);
            if value.len() == 8 {
                bytes.extend_from_slice(&value);
            } else {
                order.put(apart, 8, &mut bytes);
                apart += value.len() as u64;
                data.extend_from_slice(&value);
            }
        }
        let next = if index + 1 < images.len() { apart } else { 0 };
        order.put(next, 8, &mut bytes);
        bytes.resize(bytes.len().next_multiple_of(8), 0);
        bytes.extend_from_slice(&data);
    }
    bytes
}
