//! Reads single files out of a zip: stored, or packed with deflate. The sizes that a zip names are never trusted.

use std::io::{ErrorKind, Read, Seek, SeekFrom};

use flate2::Crc;
use flate2::read::DeflateDecoder;

use crate::{Error, Result};

/// The end of the directory without its comment, and with the longest one.
const END: usize = 22;
const LONGEST_END: u64 = END as u64 + 0xFFFF;
/// The most that the directory may take: 65,535 files with long names.
const MOST_DIRECTORY: u32 = 32 * 1024 * 1024;

pub(crate) struct Zip<R> {
    file: R,
    directory: Vec<u8>,
}

struct Entry {
    flags: u16,
    method: u16,
    crc: u32,
    packed: u32,
    at: u32,
}

fn two(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn four(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn damaged(what: impl Into<String>) -> Error {
    Error::Damaged(what.into())
}

fn cannot(error: std::io::Error) -> Error {
    match error.kind() {
        ErrorKind::UnexpectedEof => damaged("the zip is cut short"),
        _ => damaged(error.to_string()),
    }
}

impl<R: Read + Seek> Zip<R> {
    /// Reads its directory. What is no zip is [`Error::NotAMission`].
    pub(crate) fn open(mut file: R) -> Result<Zip<R>> {
        let size = file.seek(SeekFrom::End(0)).map_err(cannot)?;
        let from = size.saturating_sub(LONGEST_END);
        file.seek(SeekFrom::Start(from)).map_err(cannot)?;
        let mut tail = Vec::new();
        (&mut file)
            .take(LONGEST_END)
            .read_to_end(&mut tail)
            .map_err(cannot)?;
        // The last one whose comment reaches to the end of the file: a comment can hold the same letters.
        let is_end = |at: &usize| {
            tail[*at..].starts_with(b"PK\x05\x06")
                && two(&tail, at + 20)
                    .is_some_and(|comment| at + END + comment as usize == tail.len())
        };
        let last = (tail.len() + 1).saturating_sub(END);
        let end = (0..last).rev().find(is_end).ok_or(Error::NotAMission)?;
        let (Some(length), Some(at)) = (four(&tail, end + 12), four(&tail, end + 16)) else {
            return Err(Error::NotAMission);
        };
        if length == u32::MAX || at == u32::MAX {
            return Err(damaged("it is a zip of the kind zip64, which is not read"));
        }
        if length > MOST_DIRECTORY {
            return Err(damaged("the directory of the zip is too large"));
        }
        let mut directory = vec![0; length as usize];
        file.seek(SeekFrom::Start(at.into())).map_err(cannot)?;
        file.read_exact(&mut directory).map_err(cannot)?;
        Ok(Zip { file, directory })
    }

    /// The bytes of a file by its name, small and capital letters being the same. `None` when there is none.
    pub(crate) fn read(&mut self, name: &str, most: u64) -> Result<Option<Vec<u8>>> {
        let Some(entry) = self.find(name)? else {
            return Ok(None);
        };
        if entry.flags & 1 != 0 {
            return Err(damaged(format!("{name} in it is locked with a password")));
        }
        let mut header = [0; 30];
        self.file
            .seek(SeekFrom::Start(entry.at.into()))
            .map_err(cannot)?;
        self.file.read_exact(&mut header).map_err(cannot)?;
        let (Some(names), Some(extra), true) = (
            two(&header, 26),
            two(&header, 28),
            header.starts_with(b"PK\x03\x04"),
        ) else {
            return Err(damaged(format!(
                "the zip does not hold {name} where it says"
            )));
        };
        self.file
            .seek(SeekFrom::Current(i64::from(names) + i64::from(extra)))
            .map_err(cannot)?;
        let packed = (&mut self.file).take(entry.packed.into());
        let mut bytes = Vec::new();
        let read = match entry.method {
            0 => packed.take(most + 1).read_to_end(&mut bytes),
            8 => DeflateDecoder::new(packed)
                .take(most + 1)
                .read_to_end(&mut bytes),
            _ => {
                return Err(damaged(format!(
                    "{name} in it is packed in a way that is not read"
                )));
            }
        };
        read.map_err(|_| damaged(format!("{name} in it is damaged")))?;
        if bytes.len() as u64 > most {
            return Err(damaged(format!(
                "{name} in it is too large: more than {most} bytes"
            )));
        }
        let mut crc = Crc::new();
        crc.update(&bytes);
        match crc.sum() == entry.crc {
            true => Ok(Some(bytes)),
            false => Err(damaged(format!("{name} in it is damaged"))),
        }
    }

    fn find(&self, wanted: &str) -> Result<Option<Entry>> {
        let mut at = 0;
        while at < self.directory.len() {
            let rest = &self.directory[at..];
            let entry = || {
                let sizes = (two(rest, 28)?, two(rest, 30)?, two(rest, 32)?);
                let lengths = [sizes.0, sizes.1, sizes.2].map(usize::from);
                let name = rest.get(46..46 + lengths[0])?;
                let entry = Entry {
                    flags: two(rest, 8)?,
                    method: two(rest, 10)?,
                    crc: four(rest, 16)?,
                    packed: four(rest, 20)?,
                    at: four(rest, 42)?,
                };
                let is_one = rest.starts_with(b"PK\x01\x02");
                is_one.then_some((name, entry, 46 + lengths.iter().sum::<usize>()))
            };
            let (name, entry, length) =
                entry().ok_or_else(|| damaged("the directory of the zip is damaged"))?;
            // Some programs of Windows write the other slash.
            let is_same = |(one, other): (&u8, u8)| {
                let one = if *one == b'\\' { b'/' } else { *one };
                one.eq_ignore_ascii_case(&other)
            };
            if name.len() == wanted.len() && name.iter().zip(wanted.bytes()).all(is_same) {
                return Ok(Some(entry));
            }
            at += length;
        }
        Ok(None)
    }
}
