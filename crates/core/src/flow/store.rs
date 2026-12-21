//! Tiles that wait between the steps of the work: in memory while they fit, and beyond that in files of a folder of their
//! own, which is deleted with them.

use std::collections::HashMap;
use std::fs;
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
        if self.folder.is_none() {
            let folder = tempfile::Builder::new()
                .prefix("geotiffy-flow-")
                .tempdir_in(&self.beside)
                .map_err(|error| cannot_keep(&error))?;
            self.folder = Some(folder);
        }
        let folder = self.folder.as_ref().expect("it was just made");
        Ok(folder.path().join(format!("{tile}.tile")))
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
