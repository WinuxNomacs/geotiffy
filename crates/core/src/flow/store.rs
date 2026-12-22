//! Tiles that wait between the steps of the work: in memory while they fit, and beyond that in files of a folder of their
//! own, which is deleted with them.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::error::{Error, Result};

pub(crate) struct Store {
    kept: HashMap<usize, Vec<u8>>,
    bytes: usize,
    /// The most bytes kept in memory.
    most: usize,
    /// Where the folder is made, once it is needed.
    beside: PathBuf,
    folder: Option<TempDir>,
    #[cfg(test)]
    pub(crate) fails: bool,
}

impl Store {
    pub(crate) fn new(beside: &Path, most: usize) -> Self {
        Store {
            kept: HashMap::new(),
            bytes: 0,
            most,
            beside: beside.to_owned(),
            folder: None,
            #[cfg(test)]
            fails: false,
        }
    }

    fn file(&mut self, tile: usize) -> Result<PathBuf> {
        self.named(&format!("{tile}.tile"))
    }

    fn named(&mut self, name: &str) -> Result<PathBuf> {
        if self.folder.is_none() {
            let folder = tempfile::Builder::new()
                .prefix("geotiffy-flow-")
                .tempdir_in(&self.beside)
                .map_err(|error| cannot_keep(&error))?;
            self.folder = Some(folder);
        }
        let folder = self.folder.as_ref().expect("it was just made");
        Ok(folder.path().join(name))
    }

    pub(crate) fn put(&mut self, tile: usize, bytes: Vec<u8>) -> Result<()> {
        if self.bytes + bytes.len() <= self.most {
            self.bytes += bytes.len();
            self.kept.insert(tile, bytes);
            return Ok(());
        }
        let file = self.file(tile)?;
        #[cfg(test)]
        if self.fails {
            return Err(cannot_keep(&std::io::Error::new(
                std::io::ErrorKind::StorageFull,
                "no space left on the disk",
            )));
        }
        fs::write(file, bytes).map_err(|error| cannot_keep(&error))
    }

    pub(crate) fn take(&mut self, tile: usize) -> Result<Vec<u8>> {
        if let Some(bytes) = self.kept.remove(&tile) {
            self.bytes -= bytes.len();
            return Ok(bytes);
        }
        let file = self.file(tile)?;
        let bytes = fs::read(&file).map_err(|error| cannot_keep(&error))?;
        let _ = fs::remove_file(file);
        Ok(bytes)
    }

    /// A tile that stays: from memory, or read from its file.
    pub(crate) fn read(&self, tile: usize) -> Result<Vec<u8>> {
        if let Some(bytes) = self.kept.get(&tile) {
            return Ok(bytes.clone());
        }
        let Some(folder) = &self.folder else {
            return Err(Error::new("a part of the work is missing"));
        };
        fs::read(folder.path().join(format!("{tile}.tile"))).map_err(|error| cannot_keep(&error))
    }

    /// Room for `count` numbers, all 0 at first: in memory while it fits beside the tiles, and otherwise in a file.
    pub(crate) fn spread(&mut self, count: u64) -> Result<Spread> {
        let bytes = count.saturating_mul(8);
        if self.bytes as u64 + bytes <= self.most as u64 {
            return Ok(Spread::Kept(vec![0; count as usize]));
        }
        let path = self.named("spread")?;
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| cannot_keep(&error))?;
        #[cfg(test)]
        if self.fails {
            return Err(cannot_keep(&std::io::Error::new(
                std::io::ErrorKind::StorageFull,
                "no space left on the disk",
            )));
        }
        file.set_len(bytes).map_err(|error| cannot_keep(&error))?;
        Ok(Spread::InFile(file))
    }

    /// Whether any tile has waited in a file.
    #[cfg(test)]
    pub(crate) fn used_files(&self) -> bool {
        self.folder.is_some()
    }
}

fn cannot_keep(error: &std::io::Error) -> Error {
    Error::new(format!(
        "cannot keep a part of the work on the disk: {error}"
    ))
}

pub(crate) fn from_heights(values: &[f64], bytes: &mut Vec<u8>) {
    bytes.reserve(values.len() * 8);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

pub(crate) fn from_labels(values: &[u32], bytes: &mut Vec<u8>) {
    bytes.reserve(values.len() * 4);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

pub(crate) fn from_floats(values: impl ExactSizeIterator<Item = f32>, bytes: &mut Vec<u8>) {
    bytes.reserve(values.len() * 4);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

pub(crate) fn floats(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect()
}

pub(crate) fn heights(bytes: &[u8]) -> Vec<f64> {
    let (chunks, _) = bytes.as_chunks::<8>();
    chunks
        .iter()
        .map(|chunk| f64::from_le_bytes(*chunk))
        .collect()
}

pub(crate) fn labels(bytes: &[u8]) -> Vec<u32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks
        .iter()
        .map(|chunk| u32::from_le_bytes(*chunk))
        .collect()
}

/// Numbers that are written in any order and read back.
pub(crate) enum Spread {
    Kept(Vec<u64>),
    InFile(File),
}

impl Spread {
    pub(crate) fn write(&mut self, at: u64, values: &[u64]) -> Result<()> {
        match self {
            Spread::Kept(kept) => {
                kept[at as usize..at as usize + values.len()].copy_from_slice(values);
                Ok(())
            }
            Spread::InFile(file) => {
                let mut bytes = Vec::with_capacity(values.len() * 8);
                for value in values {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                let written = file
                    .seek(SeekFrom::Start(at * 8))
                    .and_then(|_| file.write_all(&bytes));
                written.map_err(|error| cannot_keep(&error))
            }
        }
    }

    pub(crate) fn read(&mut self, at: u64, count: u64) -> Result<Vec<u64>> {
        match self {
            Spread::Kept(kept) => Ok(kept[at as usize..(at + count) as usize].to_vec()),
            Spread::InFile(file) => {
                let mut bytes = vec![0; count as usize * 8];
                let read = file
                    .seek(SeekFrom::Start(at * 8))
                    .and_then(|_| file.read_exact(&mut bytes));
                read.map_err(|error| cannot_keep(&error))?;
                let (chunks, _) = bytes.as_chunks::<8>();
                Ok(chunks
                    .iter()
                    .map(|chunk| u64::from_le_bytes(*chunk))
                    .collect())
            }
        }
    }
}
