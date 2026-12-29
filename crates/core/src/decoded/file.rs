//! The file that stands for a picture: a TIFF without compression, whose tiles are decoded when they are read.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::SystemTime;

use crate::error::{Error, Result, printable};

use super::picture::{self, Numbers, Picture, Source, Tiles};
use super::tiff::{self, Field, Order, Structure};
use super::units::{self, Ahead, Attempt, Failure};
use super::{MOST_DECODED, jpeg_xl, jpeg2000, srtm, xyz};

/// The numbers by which TIFF files say that they hold JPEG XL: GDAL's, and that of DNG 1.7.
const JPEG_XL: [u64; 2] = [50_002, 52_546];

/// A picture that a file holds, or an ordinary file beside one.
pub(super) struct Virtual {
    /// Of all files opened, for what is kept of them.
    number: u64,
    file: File,
    length: u64,
    contents: Contents,
}

enum Contents {
    Plain,
    Picture {
        head: Vec<u8>,
        tiles: Vec<Tiles>,
        picture: Picture,
        source: Box<dyn Source>,
    },
    /// A TIFF file with JPEG XL inside. All of it comes after a new start, and new descriptions of its images after it.
    Tiff {
        order: Order,
        head: Vec<u8>,
        images: Vec<u8>,
        blocks: Vec<Blocks>,
    },
}

/// The tiles or strips of an image that are decoded.
struct Blocks {
    tiles: Tiles,
    /// Where each lies in the file.
    stored: Vec<(u64, u64)>,
    size: (usize, usize),
    /// The rows of the last strip, which can have fewer.
    last_rows: usize,
    /// How many blocks hold all pixels of one band, or of all where these lie together.
    in_a_plane: usize,
    bands: usize,
    numbers: Numbers,
}

/// The file as it was when it was opened.
type Stamp = (PathBuf, u64, Option<SystemTime>);

/// What is kept for one who reads the file.
#[derive(Default)]
pub(super) struct Reader {
    /// The tile that was read last, of which the next part is asked for soon.
    last: Option<(u64, Arc<Vec<u8>>)>,
    ahead: Ahead,
}

/// Those that are open, so that threads which read the same file share what is known of it.
static OPEN: Mutex<Vec<(Stamp, Weak<Virtual>)>> = Mutex::new(Vec::new());

#[cfg(windows)]
fn read_some(file: &File, at: u64, to: &mut [u8]) -> std::io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, to, at)
}

#[cfg(unix)]
fn read_some(file: &File, at: u64, to: &mut [u8]) -> std::io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, to, at)
}

/// Fills as much as the file has.
fn read_into(file: &File, at: u64, to: &mut [u8]) -> std::io::Result<usize> {
    let mut done = 0;
    while done < to.len() {
        match read_some(file, at + done as u64, &mut to[done..]) {
            Ok(0) => break,
            Ok(more) => done += more,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(done)
}

fn read_exactly(file: &File, length: u64, at: u64, bytes: usize) -> Result<Vec<u8>> {
    if at.checked_add(bytes as u64).is_none_or(|end| end > length) {
        return Err(Error::new("the file ends too early"));
    }
    let mut read = vec![0; bytes];
    let said = |error: std::io::Error| Error::new(error.to_string());
    match read_into(file, at, &mut read).map_err(said)? {
        done if done == bytes => Ok(read),
        _ => Err(Error::new("the file ends too early")),
    }
}

impl Virtual {
    /// Opens a file, or takes it when it is open already and still the same.
    pub(super) fn open(path: &Path) -> Result<Arc<Virtual>> {
        let said = |error: std::io::Error| Error::new(error.to_string());
        let file = File::open(path).map_err(said)?;
        let about = file.metadata().map_err(said)?;
        if !about.is_file() {
            return Err(Error::new("not a file"));
        }
        let stamp: Stamp = (path.to_owned(), about.len(), about.modified().ok());
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        open.retain(|(_, file)| file.strong_count() > 0);
        let known = open.iter().find(|(known, _)| *known == stamp);
        if let Some(known) = known.and_then(|(_, file)| file.upgrade()) {
            return Ok(known);
        }
        drop(open);
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let length = about.len();
        let new = Arc::new(Virtual {
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            contents: Contents::of(&file, length, path)?,
            file,
            length,
        });
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        open.push((stamp, Arc::downgrade(&new)));
        Ok(new)
    }

    pub(super) fn length(&self) -> u64 {
        match &self.contents {
            Contents::Plain => self.length,
            Contents::Picture { head, tiles, .. } => tiles
                .last()
                .map_or(head.len() as u64, |tiles| tiles.range().end),
            Contents::Tiff {
                head,
                images,
                blocks,
                ..
            } => blocks.iter().map(|blocks| blocks.tiles.range().end).fold(
                head.len() as u64 + self.length.next_multiple_of(8) + images.len() as u64,
                u64::max,
            ),
        }
    }

    /// The kind of file and of compression, when it is decoded here.
    pub(super) fn kind(&self) -> Option<(&'static str, Option<&'static str>)> {
        match &self.contents {
            Contents::Plain => None,
            Contents::Picture { picture, .. } => Some((picture.format, picture.compression)),
            Contents::Tiff { .. } => Some((super::TIFF_WITH_JPEG_XL, Some("JXL"))),
        }
    }

    /// Reads from `at` on, as much as there is in one piece.
    pub(super) fn read(&self, at: u64, to: &mut [u8], reader: &mut Reader) -> Result<usize> {
        let copy = |from: &[u8], skipped: u64, to: &mut [u8]| {
            let from = &from[skipped as usize..];
            let bytes = from.len().min(to.len());
            to[..bytes].copy_from_slice(&from[..bytes]);
            bytes
        };
        let from_file = |at: u64, to: &mut [u8]| {
            read_into(&self.file, at, to).map_err(|error| Error::new(error.to_string()))
        };
        match &self.contents {
            Contents::Plain => return from_file(at, to),
            Contents::Picture { head, .. } | Contents::Tiff { head, .. }
                if at < head.len() as u64 =>
            {
                return Ok(copy(head, at, to));
            }
            Contents::Tiff { head, images, .. } => {
                let start = head.len() as u64;
                let after = start + self.length.next_multiple_of(8);
                if at < start + self.length {
                    let most = to.len().min((start + self.length - at) as usize);
                    return from_file(at - start, &mut to[..most]);
                }
                if at < after {
                    let most = to.len().min((after - at) as usize);
                    to[..most].fill(0);
                    return Ok(most);
                }
                if at < after + images.len() as u64 {
                    return Ok(copy(images, at - after, to));
                }
            }
            Contents::Picture { .. } => {}
        }
        let ranges: Vec<&Tiles> = match &self.contents {
            Contents::Picture { tiles, .. } => tiles.iter().collect(),
            Contents::Tiff { blocks, .. } => blocks.iter().map(|blocks| &blocks.tiles).collect(),
            Contents::Plain => Vec::new(),
        };
        let Some((level, tiles)) =
            (ranges.iter().enumerate()).find(|it| it.1.range().contains(&at))
        else {
            return Ok(0);
        };
        let index = (at - tiles.start) / tiles.bytes;
        let start = tiles.start + index * tiles.bytes;
        let tile = match &reader.last {
            Some((known, tile)) if *known == start => tile.clone(),
            _ => {
                let tile = (self.tile(level, index as usize, &mut reader.ahead))
                    .map_err(|it| Error::new(it.message))?;
                reader.last = Some((start, tile.clone()));
                tile
            }
        };
        Ok(match (at - start) as usize {
            skipped if skipped < tile.len() => copy(&tile, skipped as u64, to),
            _ => 0,
        })
    }

    fn tile(&self, level: usize, index: usize, ahead: &mut Ahead) -> Attempt<Arc<Vec<u8>>> {
        let read = |at: u64, bytes: usize| read_exactly(&self.file, self.length, at, bytes);
        match &self.contents {
            Contents::Picture {
                picture, source, ..
            } => {
                let pixel = picture.bands * picture.numbers.bytes();
                let bytes = (source.largest() * pixel) >> (2 * level);
                let decode = |index: usize| source.decode(&read, level, index);
                let mut unit = |index: usize| {
                    ahead.unit((self.number, level, index), source.count(), bytes, &decode)
                };
                picture::tile(picture, source.as_ref(), level, index, &mut unit).map(Arc::new)
            }
            Contents::Tiff { blocks, order, .. } => {
                let blocks = &blocks[level];
                let decode = |index: usize| blocks.decode(&read, index, *order);
                let (count, bytes) = (blocks.tiles.count, blocks.tiles.bytes as usize);
                ahead.unit((self.number, level, index), count, bytes, &decode)
            }
            Contents::Plain => unreachable!("an ordinary file has no tiles"),
        }
    }
}

impl Drop for Virtual {
    fn drop(&mut self) {
        units::forget(self.number);
    }
}

impl Contents {
    fn of(file: &File, length: u64, path: &Path) -> Result<Contents> {
        let read = |at: u64, bytes: usize| read_exactly(file, length, at, bytes);
        let head = read(0, 12.min(length as usize))?;
        let is = |signature: &[u8]| head.starts_with(signature);
        let of_picture = |picture: Picture, source: Box<dyn Source>| {
            let (head, tiles) = picture::as_tiff(&picture)
                .ok_or_else(|| Error::new("it has too many pixels or bands to be read"))?;
            Ok(Contents::Picture {
                head,
                tiles,
                picture,
                source,
            })
        };
        if is(jpeg2000::SIGNATURE) || is(jpeg2000::BARE_SIGNATURE) {
            let (picture, source) = jpeg2000::open(&read, length)?;
            return of_picture(picture, Box::new(source));
        }
        if is(jpeg_xl::SIGNATURE) || is(jpeg_xl::BARE_SIGNATURE) {
            let (picture, source) = jpeg_xl::open(&read, length)?;
            return of_picture(picture, Box::new(source));
        }
        if srtm::is_named_so(path) {
            let (picture, source) = srtm::open(path, length)?;
            return of_picture(picture, Box::new(source));
        }
        if xyz::is_named_so(path) && !head.contains(&0) {
            let (picture, source) = xyz::open(&read, length, path)?;
            return of_picture(picture, Box::new(source));
        }
        if is(b"II") || is(b"MM") {
            // Beside a picture lie files that are ordinary TIFF files, such as its overviews.
            let structure = Structure::read(&read)?;
            if structure
                .images
                .iter()
                .any(|image| holds_jpeg_xl(image, structure.order))
            {
                return with_jpeg_xl(structure, length);
            }
        }
        Ok(Contents::Plain)
    }
}

fn numbers(image: &[Field], tag: u16, order: Order) -> Vec<u64> {
    (image.iter().find(|field| field.tag == tag)).map_or(Vec::new(), |field| field.numbers(order))
}

fn number(image: &[Field], tag: u16, order: Order) -> Option<u64> {
    numbers(image, tag, order).first().copied()
}

fn holds_jpeg_xl(image: &[Field], order: Order) -> bool {
    number(image, tiff::COMPRESSION, order).is_some_and(|kind| JPEG_XL.contains(&kind))
}

/// The same file without the compression: what is stored in another way stays where it is, only further on by the new start.
fn with_jpeg_xl(structure: Structure, length: u64) -> Result<Contents> {
    let order = structure.order;
    let shift = tiff::head(order, 0).len() as u64;
    let first = shift + length.next_multiple_of(8);
    // Where the decoded blocks lie depends on how long the descriptions are, which does not depend on where they lie.
    let build = |mut start: u64| -> Result<(Vec<Vec<Field>>, Vec<Blocks>)> {
        let mut images = Vec::new();
        let mut decoded = Vec::new();
        for image in &structure.images {
            let mut fields = image.clone();
            let is_tiled = number(image, tiff::TILE_WIDTH, order).is_some();
            let (places, lengths) = match is_tiled {
                true => (tiff::TILE_OFFSETS, tiff::TILE_BYTES),
                false => (tiff::STRIP_OFFSETS, tiff::STRIP_BYTES),
            };
            let stored: Vec<(u64, u64)> = (numbers(image, places, order).into_iter())
                .zip(numbers(image, lengths, order))
                .collect();
            let (moved, sizes): (Vec<u64>, Vec<u64>) = match holds_jpeg_xl(image, order) {
                true => {
                    let blocks = Blocks::of(image, order, start, stored.clone())?;
                    let row = (blocks.size.0 * blocks.bands * blocks.numbers.bytes()) as u64;
                    let places = (stored.iter().enumerate()).map(|(index, &(at, bytes))| {
                        let rows = blocks.rows(index);
                        match at == 0 || bytes == 0 {
                            // Left out because it holds nothing.
                            true => (0, 0),
                            false => (start + index as u64 * blocks.tiles.bytes, row * rows as u64),
                        }
                    });
                    let places = places.unzip();
                    start = blocks.tiles.range().end;
                    decoded.push(blocks);
                    fields
                        .retain(|field| ![tiff::COMPRESSION, tiff::PREDICTOR].contains(&field.tag));
                    fields.push(Field::shorts(tiff::COMPRESSION, &[1], order));
                    places
                }
                false => (stored.iter())
                    .map(|&(at, bytes)| (if at == 0 { 0 } else { at.saturating_add(shift) }, bytes))
                    .unzip(),
            };
            fields.retain(|field| field.tag != places && field.tag != lengths);
            fields.push(Field::places(places, &moved, order));
            fields.push(Field::places(lengths, &sizes, order));
            images.push(fields);
        }
        Ok((images, decoded))
    };
    let (images, _) = build(0)?;
    let (images, blocks) = build(first + tiff::length(&images))?;
    Ok(Contents::Tiff {
        order,
        head: tiff::head(order, first),
        images: tiff::write(&images, order, first),
        blocks,
    })
}

impl Blocks {
    fn of(image: &[Field], order: Order, start: u64, stored: Vec<(u64, u64)>) -> Result<Blocks> {
        let broken = || Error::new("the structure of the TIFF file is damaged");
        let number = |tag: u16| number(image, tag, order).map(|it| it as usize);
        let (width, height) = (number(tiff::WIDTH), number(tiff::HEIGHT));
        let (width, height) = width.zip(height).ok_or_else(broken)?;
        let samples = number(tiff::SAMPLES).unwrap_or(1);
        let is_apart = number(tiff::PLANES) == Some(2);
        let bands = if is_apart { 1 } else { samples };
        let size = match number(tiff::TILE_WIDTH) {
            Some(across) => (across, number(tiff::TILE_HEIGHT).ok_or_else(broken)?),
            None => (
                width,
                number(tiff::ROWS_PER_STRIP).unwrap_or(height).min(height),
            ),
        };
        if size.0 == 0 || size.1 == 0 || height == 0 || bands == 0 {
            return Err(broken());
        }
        let last_rows = match number(tiff::TILE_WIDTH) {
            Some(_) => size.1,
            None => height - (height - 1) / size.1 * size.1,
        };
        let planes = if is_apart { samples } else { 1 };
        let in_a_plane =
            (width.div_ceil(size.0) as u64).saturating_mul(height.div_ceil(size.1) as u64);
        let expected = in_a_plane.saturating_mul(planes as u64);
        if (stored.len() as u64) < expected {
            return Err(Error::new(
                "the file lists fewer blocks than its size needs",
            ));
        }
        let bits = numbers(image, tiff::BITS, order);
        let format = number(tiff::SAMPLE_FORMAT).unwrap_or(1);
        let is_one_kind = bits.windows(2).all(|pair| pair[0] == pair[1]);
        let numbers = match (bits.first(), format) {
            (Some(8), 1) if is_one_kind => Numbers::Byte,
            (Some(16), 1) if is_one_kind => Numbers::UInt16,
            (Some(32), 3) if is_one_kind => Numbers::Float32,
            _ => {
                return Err(Error::new(
                    "its JPEG XL data has a kind of number that is not supported",
                ));
            }
        };
        let bytes = (size.0 as u64)
            .checked_mul(size.1 as u64)
            .and_then(|pixels| pixels.checked_mul(bands as u64 * 4))
            .filter(|&bytes| bytes <= MOST_DECODED)
            .ok_or_else(|| {
                Error::new(format!(
                    "the file stores its pixels in blocks of {} x {}, which is too large",
                    size.0, size.1
                ))
            })?
            / 4
            * numbers.bytes() as u64;
        Ok(Blocks {
            tiles: Tiles {
                start,
                bytes,
                count: stored.len(),
            },
            stored,
            size,
            last_rows,
            in_a_plane: in_a_plane as usize,
            bands,
            numbers,
        })
    }

    /// The rows of a block: the last strip of each plane can have fewer than the others.
    fn rows(&self, index: usize) -> usize {
        match (index + 1).is_multiple_of(self.in_a_plane) {
            true => self.last_rows,
            false => self.size.1,
        }
    }

    fn decode(&self, read: tiff::ReadAt<'_>, index: usize, order: Order) -> Attempt<Vec<u8>> {
        let lasting = |message: String| Failure {
            message,
            is_lasting: true,
        };
        let (at, bytes) = self.stored[index];
        let data =
            read(at, usize::try_from(bytes).unwrap_or(usize::MAX)).map_err(|error| Failure {
                message: error.to_string(),
                is_lasting: false,
            })?;
        // Blocks are small, and threads that read several do more than threads within one.
        let decoded = jpeg_xl::decode(&data, Some(1)).map_err(|reason| {
            lasting(format!("a block cannot be decoded: {}", printable(&reason)))
        })?;
        let rows = self.rows(index);
        let is_as_said = decoded.size.0 == self.size.0
            && (decoded.size.1 == self.size.1 || decoded.size.1 == rows)
            && decoded.bands == self.bands
            && decoded.numbers == self.numbers;
        if !is_as_said {
            return Err(lasting(
                "a block holds something else than the file says".into(),
            ));
        }
        let mut pixels = decoded.pixels;
        if order == Order::Big {
            tiff::turn(&mut pixels, self.numbers.bytes());
        }
        Ok(pixels)
    }
}
