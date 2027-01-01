//! Writes a zip whose files are stored as they are: what a pack holds is packed already, and storing is as fast as copying. Files
//! and zips of any size, in the way called zip64 where the old numbers are too small.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};
use crate::made_by::{civil, local_time};

/// The largest number that the old fields of a zip hold stands for "look in the zip64 part".
const OLD_MOST: u64 = 0xFFFF_FFFF;
const OLD_MOST_FILES: usize = 0xFFFF;

/// Names are UTF-8.
const FLAGS: u16 = 0x0800;
const PLAIN_VERSION: u16 = 20;
const ZIP64_VERSION: u16 = 45;

/// Read and written at once.
const CHUNK: usize = 1 << 20;

struct Entry {
    name: String,
    crc: u32,
    size: u64,
    offset: u64,
    time: u16,
    date: u16,
    changed: Option<u32>,
    is_large: bool,
}

pub(crate) struct ZipOut {
    file: File,
    entries: Vec<Entry>,
    written: u64,
    /// From this size on a number is written the zip64 way. Smaller in tests, which cannot write files of 4 GB.
    large_from: u64,
}

fn told(error: std::io::Error) -> Error {
    Error::new(error.to_string())
}

impl ZipOut {
    /// Into an empty file.
    pub(crate) fn new(file: File) -> Self {
        ZipOut {
            file,
            entries: Vec::new(),
            written: 0,
            large_from: OLD_MOST,
        }
    }

    #[cfg(test)]
    fn with_large_from(mut self, size: u64) -> Self {
        self.large_from = size;
        self
    }

    /// Adds a file of `size` bytes under a name with forward slashes. `on_bytes` hears of every piece, and can stop the work. A
    /// source that gives another number of bytes is an error: it changed meanwhile.
    pub(crate) fn add(
        &mut self,
        name: &str,
        changed: Option<SystemTime>,
        size: u64,
        from: &mut dyn Read,
        on_bytes: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<()> {
        if name.len() > usize::from(u16::MAX) {
            return Err(Error::new(format!("the name {name} is too long for a zip")));
        }
        let seconds = changed
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|since| since.as_secs());
        let (time, date) = dos_time(local_parts(seconds.unwrap_or(0)));
        let changed = seconds.and_then(|seconds| u32::try_from(seconds).ok());
        let is_large = size >= self.large_from;
        let offset = self.written;
        let mut header = Vec::with_capacity(64 + name.len());
        header.extend(0x0403_4b50_u32.to_le_bytes());
        header.extend(version(is_large).to_le_bytes());
        header.extend(FLAGS.to_le_bytes());
        // Stored.
        header.extend(0_u16.to_le_bytes());
        header.extend(time.to_le_bytes());
        header.extend(date.to_le_bytes());
        // The checksum, written once the bytes have been read.
        header.extend(0_u32.to_le_bytes());
        let old_size = match is_large {
            true => OLD_MOST as u32,
            false => size as u32,
        };
        header.extend(old_size.to_le_bytes());
        header.extend(old_size.to_le_bytes());
        header.extend((name.len() as u16).to_le_bytes());
        let mut extra = Vec::new();
        if is_large {
            extra.extend(1_u16.to_le_bytes());
            extra.extend(16_u16.to_le_bytes());
            extra.extend(size.to_le_bytes());
            extra.extend(size.to_le_bytes());
        }
        extra.extend(time_extra(changed));
        header.extend((extra.len() as u16).to_le_bytes());
        header.extend(name.as_bytes());
        header.extend(&extra);
        self.file.write_all(&header).map_err(told)?;
        let mut crc = flate2::Crc::new();
        let mut copied = 0_u64;
        let mut piece = vec![0_u8; CHUNK];
        loop {
            let count = from.read(&mut piece).map_err(told)?;
            if count == 0 {
                break;
            }
            copied += count as u64;
            if copied > size {
                break;
            }
            crc.update(&piece[..count]);
            self.file.write_all(&piece[..count]).map_err(told)?;
            on_bytes(count as u64)?;
        }
        if copied != size {
            return Err(Error::new(format!("{name} changed while it was packed")));
        }
        self.written = offset + header.len() as u64 + size;
        (self.file.seek(SeekFrom::Start(offset + 14))).map_err(told)?;
        (self.file.write_all(&crc.sum().to_le_bytes())).map_err(told)?;
        self.file
            .seek(SeekFrom::Start(self.written))
            .map_err(told)?;
        self.entries.push(Entry {
            name: name.to_owned(),
            crc: crc.sum(),
            size,
            offset,
            time,
            date,
            changed,
            is_large,
        });
        Ok(())
    }

    /// Writes the directory, without which it is no zip.
    pub(crate) fn finish(mut self) -> Result<()> {
        let start = self.written;
        let mut directory = Vec::new();
        for entry in &self.entries {
            let is_far = entry.offset >= self.large_from;
            let old = |number: u64, is_large: bool| match is_large {
                true => OLD_MOST as u32,
                false => number as u32,
            };
            let mut extra = Vec::new();
            if entry.is_large || is_far {
                let mut numbers = Vec::new();
                if entry.is_large {
                    numbers.extend(entry.size.to_le_bytes());
                    numbers.extend(entry.size.to_le_bytes());
                }
                if is_far {
                    numbers.extend(entry.offset.to_le_bytes());
                }
                extra.extend(1_u16.to_le_bytes());
                extra.extend((numbers.len() as u16).to_le_bytes());
                extra.extend(numbers);
            }
            extra.extend(time_extra(entry.changed));
            directory.extend(0x0201_4b50_u32.to_le_bytes());
            directory.extend(ZIP64_VERSION.to_le_bytes());
            directory.extend(version(entry.is_large || is_far).to_le_bytes());
            directory.extend(FLAGS.to_le_bytes());
            directory.extend(0_u16.to_le_bytes());
            directory.extend(entry.time.to_le_bytes());
            directory.extend(entry.date.to_le_bytes());
            directory.extend(entry.crc.to_le_bytes());
            directory.extend(old(entry.size, entry.is_large).to_le_bytes());
            directory.extend(old(entry.size, entry.is_large).to_le_bytes());
            directory.extend((entry.name.len() as u16).to_le_bytes());
            directory.extend((extra.len() as u16).to_le_bytes());
            // No comment, on the first disk, nothing said about what it holds or who may read it.
            directory.extend([0_u8; 10]);
            directory.extend(old(entry.offset, is_far).to_le_bytes());
            directory.extend(entry.name.as_bytes());
            directory.extend(extra);
        }
        let count = self.entries.len();
        let length = directory.len() as u64;
        let is_large = count >= OLD_MOST_FILES || start >= self.large_from || length >= OLD_MOST;
        if is_large {
            directory.extend(0x0606_4b50_u32.to_le_bytes());
            directory.extend(44_u64.to_le_bytes());
            directory.extend(ZIP64_VERSION.to_le_bytes());
            directory.extend(ZIP64_VERSION.to_le_bytes());
            directory.extend([0_u8; 8]);
            directory.extend((count as u64).to_le_bytes());
            directory.extend((count as u64).to_le_bytes());
            directory.extend(length.to_le_bytes());
            directory.extend(start.to_le_bytes());
            directory.extend(0x0706_4b50_u32.to_le_bytes());
            directory.extend(0_u32.to_le_bytes());
            directory.extend((start + length).to_le_bytes());
            directory.extend(1_u32.to_le_bytes());
        }
        let old_count = match is_large {
            true => OLD_MOST_FILES as u16,
            false => count as u16,
        };
        let old = |number: u64| match is_large {
            true => OLD_MOST as u32,
            false => number as u32,
        };
        directory.extend(0x0605_4b50_u32.to_le_bytes());
        directory.extend([0_u8; 4]);
        directory.extend(old_count.to_le_bytes());
        directory.extend(old_count.to_le_bytes());
        directory.extend(old(length).to_le_bytes());
        directory.extend(old(start).to_le_bytes());
        directory.extend(0_u16.to_le_bytes());
        self.file.write_all(&directory).map_err(told)?;
        self.file.sync_all().map_err(told)
    }
}

fn version(is_large: bool) -> u16 {
    match is_large {
        true => ZIP64_VERSION,
        false => PLAIN_VERSION,
    }
}

/// When the file was changed, as seconds since 1970, for the programs that read more than the date of DOS.
fn time_extra(changed: Option<u32>) -> Vec<u8> {
    let Some(changed) = changed else {
        return Vec::new();
    };
    let mut extra = Vec::with_capacity(9);
    extra.extend(0x5455_u16.to_le_bytes());
    extra.extend(5_u16.to_le_bytes());
    extra.push(1);
    extra.extend(changed.to_le_bytes());
    extra
}

/// A time in seconds since 1970 as the year, month, day, hour, minute and second where this computer is, which is what the
/// date of DOS means: the programs that read no more than it, as the Explorer of Windows does, show it as it is. The time of
/// Greenwich when the computer cannot tell its own.
fn local_parts(seconds: u64) -> [i64; 6] {
    local_time(seconds).unwrap_or_else(|| {
        let (year, month, day) = civil((seconds / 86_400) as i64);
        let of_day = (seconds % 86_400) as i64;
        [
            year,
            month,
            day,
            of_day / 3600,
            of_day / 60 % 60,
            of_day % 60,
        ]
    })
}

/// The time and the date as DOS wrote them, which begin in 1980 and end in 2107.
fn dos_time([year, month, day, hour, minute, second]: [i64; 6]) -> (u16, u16) {
    if !(1980..=2107).contains(&year) {
        return (0, 1 << 5 | 1);
    }
    let time = hour << 11 | minute << 5 | (second / 2);
    let date = (year - 1980) << 9 | month << 5 | day;
    (time as u16, date as u16)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn number(bytes: &[u8], at: usize, length: usize) -> u64 {
        let mut whole = [0_u8; 8];
        whole[..length].copy_from_slice(&bytes[at..at + length]);
        u64::from_le_bytes(whole)
    }

    /// What a zip holds, read the way its standard says: from the end, through the directory, to each file.
    fn read(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
        let end = zip.len() - 22;
        assert_eq!(number(zip, end, 4), 0x0605_4b50);
        let mut count = number(zip, end + 10, 2);
        let mut length = number(zip, end + 12, 4);
        let mut start = number(zip, end + 16, 4);
        if count == 0xFFFF || length == OLD_MOST || start == OLD_MOST {
            let locator = end - 20;
            assert_eq!(number(zip, locator, 4), 0x0706_4b50);
            let record = number(zip, locator + 8, 8) as usize;
            assert_eq!(number(zip, record, 4), 0x0606_4b50);
            count = number(zip, record + 32, 8);
            length = number(zip, record + 40, 8);
            start = number(zip, record + 48, 8);
            assert_eq!(record as u64, start + length);
        }
        let mut at = start as usize;
        let mut files = Vec::new();
        for _ in 0..count {
            assert_eq!(number(zip, at, 4), 0x0201_4b50);
            let crc = number(zip, at + 16, 4) as u32;
            let mut size = number(zip, at + 24, 4);
            let names = number(zip, at + 28, 2) as usize;
            let extras = number(zip, at + 30, 2) as usize;
            let mut offset = number(zip, at + 42, 4);
            let name = String::from_utf8(zip[at + 46..at + 46 + names].to_vec()).unwrap();
            let mut extra = at + 46 + names;
            let extra_end = extra + extras;
            while extra < extra_end {
                let (id, length) = (number(zip, extra, 2), number(zip, extra + 2, 2) as usize);
                if id == 1 {
                    let mut field = extra + 4;
                    if size == OLD_MOST {
                        size = number(zip, field, 8);
                        assert_eq!(number(zip, field + 8, 8), size);
                        field += 16;
                    }
                    if offset == OLD_MOST {
                        offset = number(zip, field, 8);
                        field += 8;
                    }
                    assert_eq!(field, extra + 4 + length, "{name}");
                }
                extra += 4 + length;
            }
            at = extra_end;
            let local = offset as usize;
            assert_eq!(number(zip, local, 4), 0x0403_4b50);
            assert_eq!(number(zip, local + 14, 4) as u32, crc, "{name}");
            let data = local
                + 30
                + number(zip, local + 26, 2) as usize
                + number(zip, local + 28, 2) as usize;
            let bytes = zip[data..data + size as usize].to_vec();
            let mut sum = flate2::Crc::new();
            sum.update(&bytes);
            assert_eq!(sum.sum(), crc, "{name}");
            files.push((name, bytes));
        }
        assert_eq!(at as u64, start + length);
        files
    }

    fn written(large_from: u64) -> Vec<u8> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.zip");
        let mut zip = ZipOut::new(File::create_new(&path).unwrap()).with_large_from(large_from);
        let changed = UNIX_EPOCH + Duration::from_secs(1_798_761_600);
        let mut heard = 0;
        let mut on_bytes = |count: u64| {
            heard += count;
            Ok(())
        };
        zip.add(
            "site/a.txt",
            Some(changed),
            5,
            &mut &b"hello"[..],
            &mut on_bytes,
        )
        .unwrap();
        let long = vec![7_u8; 3 * CHUNK + 5];
        zip.add(
            "site/files/Übung.tif",
            None,
            long.len() as u64,
            &mut &long[..],
            &mut on_bytes,
        )
        .unwrap();
        zip.add("site/empty", None, 0, &mut &b""[..], &mut on_bytes)
            .unwrap();
        zip.finish().unwrap();
        assert_eq!(heard, 5 + long.len() as u64);
        std::fs::read(path).unwrap()
    }

    #[test]
    fn what_is_written_is_read_back_the_same() {
        for large_from in [OLD_MOST, 100, 4] {
            let files = read(&written(large_from));
            let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
            assert_eq!(names, ["site/a.txt", "site/files/Übung.tif", "site/empty"]);
            assert_eq!(files[0].1, b"hello");
            assert_eq!(files[1].1, vec![7_u8; 3 * CHUNK + 5]);
            assert!(files[2].1.is_empty());
        }
    }

    #[test]
    fn only_a_large_zip_is_written_the_new_way() {
        let has = |zip: &[u8], mark: u32| {
            zip.windows(4)
                .any(|window| window == mark.to_le_bytes().as_slice())
        };
        assert!(!has(&written(OLD_MOST), 0x0606_4b50));
        assert!(has(&written(100), 0x0606_4b50));
    }

    #[test]
    fn a_file_that_changes_while_it_is_packed_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let file = File::create_new(folder.path().join("a.zip")).unwrap();
        let mut zip = ZipOut::new(file);
        for size in [4, 6] {
            let error = zip
                .add("a.txt", None, size, &mut &b"hello"[..], &mut |_| Ok(()))
                .unwrap_err();
            assert_eq!(error.to_string(), "a.txt changed while it was packed");
        }
    }

    #[test]
    fn the_time_is_that_of_dos() {
        assert_eq!(dos_time([2027, 1, 1, 0, 0, 0]), (0, 47 << 9 | 1 << 5 | 1));
        let time = 12 << 11 | 34 << 5 | 28;
        assert_eq!(dos_time([2027, 1, 1, 12, 34, 56]).0, time);
        // Before DOS.
        assert_eq!(dos_time([1970, 1, 1, 0, 0, 0]), (0, 1 << 5 | 1));
        // Where this computer is: at most a day from the time of Greenwich, and a whole number of quarters of an hour.
        let [year, month, day, hour, minute, second] = local_parts(1_798_761_600 + 45_296);
        assert!((year, month) == (2027, 1) || (year, month, day) == (2026, 12, 31));
        assert!((0..24).contains(&hour) && (minute - 34).rem_euclid(15) == 0 && second == 56);
    }
}
