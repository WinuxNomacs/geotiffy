//! The boxes that JPEG 2000 and JPEG XL files are made of.

use crate::error::{Error, Result};

use super::tiff::ReadAt;

/// More boxes than this are not looked at.
const MOST_BOXES: usize = 10_000;
/// Boxes within boxes.
const DEEPEST: usize = 8;

/// A box: its kind, and where its contents lie in the file.
#[derive(Debug, Clone, Copy)]
pub(super) struct Part {
    pub(super) kind: [u8; 4],
    pub(super) start: u64,
    pub(super) length: u64,
}

impl Part {
    /// Its contents, when they are no longer than `most`.
    pub(super) fn contents(&self, read: ReadAt<'_>, most: u64) -> Result<Vec<u8>> {
        if self.length > most {
            return Err(Error::new(format!(
                "its part \"{}\" is too large",
                self.kind.escape_ascii()
            )));
        }
        read(self.start, self.length as usize)
    }
}

/// All boxes from `start` to `end`, each followed by those inside it when its kind holds others.
pub(super) fn parts(read: ReadAt<'_>, start: u64, end: u64) -> Result<Vec<Part>> {
    let mut found = Vec::new();
    walk(read, start, end, 0, &mut found)?;
    Ok(found)
}

fn walk(
    read: ReadAt<'_>,
    mut at: u64,
    end: u64,
    depth: usize,
    found: &mut Vec<Part>,
) -> Result<()> {
    let number = |bytes: &[u8]| {
        bytes
            .iter()
            .fold(0, |sum, &byte| sum << 8 | u64::from(byte))
    };
    while end.saturating_sub(at) >= 8 {
        if found.len() == MOST_BOXES || depth == DEEPEST {
            return Err(Error::new("it is made of too many parts"));
        }
        let head = read(at, 8)?;
        let kind = [head[4], head[5], head[6], head[7]];
        let (skipped, whole) = match number(&head[..4]) {
            // To the end of what holds it.
            0 => (8, end - at),
            1 if end - at >= 16 => (16, number(&read(at + 8, 8)?)),
            whole => (8, whole),
        };
        // A file that was cut off still has a start.
        let whole = whole.min(end - at);
        if whole < skipped {
            return Err(Error::new("the structure of the file is damaged"));
        }
        let part = Part {
            kind,
            start: at + skipped,
            length: whole - skipped,
        };
        found.push(part);
        if matches!(&kind, b"jp2h" | b"asoc" | b"jumb") {
            walk(read, part.start, part.start + part.length, depth + 1, found)?;
        }
        at += whole;
    }
    Ok(())
}
