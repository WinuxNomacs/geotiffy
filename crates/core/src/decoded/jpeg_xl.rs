//! JPEG XL, decoded by the decoder of its own project, written in Rust. A picture is decoded as a whole.

use std::sync::{Mutex, PoisonError};
use std::thread;

use jxl::api::{
    Endianness, Event, ExtraChannel, JxlBasicInfo, JxlBitDepth, JxlColorType, JxlDataFormat,
    JxlDecoder, JxlDecoderOptions, JxlOutputBuffer, JxlParallelRunner, JxlParallelRunnerFun,
    JxlPixelFormat, ProfileLevel,
};

use crate::compute::join_all;
use crate::error::{Error, Result, printable};

use super::boxes::parts;
use super::picture::{Colours, Numbers, Picture, Rect, Source};
use super::tiff::ReadAt;
use super::units::{Attempt, Failure};
use super::{MOST_DECODED, georeference};

pub(super) const SIGNATURE: &[u8] = b"\x00\x00\x00\x0CJXL \r\n\x87\n";
pub(super) const BARE_SIGNATURE: &[u8] = b"\xFF\x0A";

/// The most of a file that is read to learn what it holds: its colour profile comes before the pixels.
const HEADER: usize = 1024 * 1024;

pub(super) struct JpegXl {
    size: (usize, usize),
    length: u64,
}

struct Threads(usize);

impl JxlParallelRunner for Threads {
    fn run(&mut self, count: usize, work: &JxlParallelRunnerFun<'_>) -> jxl::error::Result<()> {
        let failed = Mutex::new(None);
        thread::scope(|scope| {
            let threads = (0..count).map(|index| {
                let failed = &failed;
                scope.spawn(move || {
                    if let Err(error) = work(index) {
                        *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
                    }
                })
            });
            join_all(threads.collect());
        });
        let failed = failed.into_inner().unwrap_or_else(PoisonError::into_inner);
        failed.map_or(Ok(()), Err)
    }

    fn num_threads(&self) -> usize {
        self.0
    }
}

/// What one picture holds, and its pixels when they were asked for.
pub(super) struct Decoded {
    pub(super) size: (usize, usize),
    pub(super) bands: usize,
    pub(super) numbers: Numbers,
    is_grey: bool,
    opacity: Option<usize>,
    /// The bands of a pixel lie together, with the lowest byte of each number first.
    pub(super) pixels: Vec<u8>,
}

fn decoder() -> JxlDecoder {
    let mut options = JxlDecoderOptions::default();
    // Another program can turn a picture; where it lies on the map is for the pixels as they are stored.
    options.adjust_orientation = false;
    options.sample_limit = Some((MOST_DECODED / 4) as usize);
    options.max_profile_level = ProfileLevel::Main10;
    JxlDecoder::new(options)
}

/// How its numbers are kept.
fn numbers_of(info: &JxlBasicInfo) -> std::result::Result<(Numbers, JxlDataFormat), String> {
    let endianness = Endianness::LittleEndian;
    match info.bit_depth {
        JxlBitDepth::Int { bits_per_sample } => match bits_per_sample {
            1..=8 => Ok((
                Numbers::Byte,
                JxlDataFormat::U8 {
                    bit_depth: bits_per_sample as u8,
                },
            )),
            9..=16 => Ok((
                Numbers::UInt16,
                JxlDataFormat::U16 {
                    endianness,
                    bit_depth: bits_per_sample as u8,
                },
            )),
            _ => Err(format!(
                "its numbers have {bits_per_sample} bits, which is not supported"
            )),
        },
        JxlBitDepth::Float { .. } => Ok((Numbers::Float32, JxlDataFormat::F32 { endianness })),
    }
}

/// Reads what the picture holds, and its pixels too with `threads`. A file of which only the start is given has no pixels.
pub(super) fn decode(data: &[u8], threads: Option<usize>) -> std::result::Result<Decoded, String> {
    let said = |error: jxl::error::Error| printable(&error.to_string());
    let cut_off = || "the data ends too early".to_owned();
    let mut decoder = decoder();
    let mut runner = Threads(threads.unwrap_or(1));
    let mut input = data;
    loop {
        match decoder
            .process(&mut input, None, Some(&mut runner))
            .map_err(said)?
        {
            Event::BasicInfo => break,
            Event::NeedMoreInput { .. } | Event::Complete => return Err(cut_off()),
            _ => {}
        }
    }
    let info = decoder.basic_info().ok_or_else(cut_off)?.clone();
    let (numbers, format) = numbers_of(&info)?;
    let is_grey = (decoder.current_pixel_format()).is_some_and(|it| it.color_type.is_grayscale());
    let colours = if is_grey { 1 } else { 3 };
    let extra = info.extra_channels.len();
    let bands = colours + extra;
    let (width, height) = info.size;
    let mut decoded = Decoded {
        size: info.size,
        bands,
        numbers,
        is_grey,
        opacity: (info.extra_channels.iter())
            .position(|it| it.ec_type == ExtraChannel::Alpha)
            .map(|index| colours + index),
        pixels: Vec::new(),
    };
    if threads.is_none() {
        return Ok(decoded);
    }
    let bytes = (width as u64)
        .checked_mul(height as u64)
        .and_then(|pixels| pixels.checked_mul(4 * bands as u64))
        .filter(|&bytes| bytes <= MOST_DECODED)
        .ok_or("it is too large to decode at once")?
        / 4
        * numbers.bytes() as u64;
    decoder
        .set_pixel_format(JxlPixelFormat {
            color_type: match is_grey {
                true => JxlColorType::Grayscale,
                false => JxlColorType::Rgb,
            },
            color_data_format: Some(format),
            extra_channel_format: vec![Some(format); extra],
        })
        .map_err(said)?;
    let size = numbers.bytes();
    let plane = width * height * size;
    // Numbers of up to 4 bytes have to start where such numbers may. The colours come together, each other band apart.
    let mut space = vec![0_u32; (bytes as usize).div_ceil(4) + 1 + extra];
    // SAFETY: any bytes make numbers and the reverse, and the length is that of the same memory.
    let space =
        unsafe { std::slice::from_raw_parts_mut(space.as_mut_ptr().cast::<u8>(), space.len() * 4) };
    let apart = (plane * colours).next_multiple_of(4);
    let next = plane.next_multiple_of(4);
    loop {
        let (first, mut rest) = space.split_at_mut(apart);
        let row = width * colours * size;
        let mut buffers = vec![JxlOutputBuffer::new_with_stride(first, height, row, row)];
        for _ in 0..extra {
            let (one, others) = rest.split_at_mut(next);
            let row = width * size;
            buffers.push(JxlOutputBuffer::new_with_stride(one, height, row, row));
            rest = others;
        }
        match (decoder.process(&mut input, Some(&mut buffers), Some(&mut runner))).map_err(said)? {
            // Of moving pictures, the first one.
            Event::FrameComplete { .. } => break,
            Event::NeedMoreInput { .. } | Event::Complete => return Err(cut_off()),
            _ => {}
        }
    }
    if extra == 0 {
        decoded.pixels = space[..plane * colours].to_vec();
        return Ok(decoded);
    }
    decoded.pixels = vec![0; bytes as usize];
    let colour_bytes = colours * size;
    for (index, pixel) in decoded.pixels.chunks_exact_mut(bands * size).enumerate() {
        pixel[..colour_bytes].copy_from_slice(&space[index * colour_bytes..][..colour_bytes]);
        for band in 0..extra {
            let from = apart + band * next + index * size;
            pixel[colour_bytes + band * size..][..size].copy_from_slice(&space[from..][..size]);
        }
    }
    Ok(decoded)
}

pub(super) fn open(read: ReadAt<'_>, length: u64) -> Result<(Picture, JpegXl)> {
    let head = read(0, HEADER.min(length as usize))?;
    let about = decode(&head, None).map_err(Error::new)?;
    let place = match head.starts_with(SIGNATURE) {
        true => georeference::of(read, &parts(read, 0, length)?)?,
        false => None,
    };
    let pixels = about.size.0 as u64 * about.size.1 as u64;
    if pixels.saturating_mul(4 * about.bands as u64) > MOST_DECODED {
        return Err(Error::new(format!(
            "it stores its pixels in one block of {} x {}, which is too large",
            about.size.0, about.size.1
        )));
    }
    let picture = Picture {
        size: about.size,
        bands: about.bands,
        numbers: about.numbers,
        colours: match about.is_grey {
            true => Colours::Grey,
            false => Colours::Rgb,
        },
        opacity: about.opacity,
        levels: 0,
        place,
        compression: Some("JXL"),
        format: "JPEG XL",
    };
    let size = about.size;
    Ok((picture, JpegXl { size, length }))
}

/// As many as the machine has, and no more than help.
pub(super) fn threads() -> usize {
    thread::available_parallelism().map_or(1, |it| it.get().min(16))
}

impl Source for JpegXl {
    fn count(&self) -> usize {
        1
    }

    fn largest(&self) -> usize {
        self.size.0 * self.size.1
    }

    fn units(&self, _: usize, _: Rect) -> Vec<(usize, Rect)> {
        let whole = Rect {
            left: 0,
            top: 0,
            right: self.size.0 as u64,
            bottom: self.size.1 as u64,
        };
        vec![(0, whole)]
    }

    fn decode(&self, read: ReadAt<'_>, _: usize, _: usize) -> Attempt<Vec<u8>> {
        let data = read(0, self.length as usize).map_err(|error| Failure {
            message: error.to_string(),
            is_lasting: false,
        })?;
        let decoded = decode(&data, Some(threads())).map_err(|reason| Failure {
            message: format!("the picture cannot be decoded: {reason}"),
            is_lasting: true,
        })?;
        Ok(decoded.pixels)
    }
}
