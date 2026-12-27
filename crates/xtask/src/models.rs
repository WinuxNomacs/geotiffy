//! Packs the world's geoid models, which the program carries, from the files that are published.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fs::{self, File};
use std::io::BufReader;

use tiff::decoder::{Decoder, DecodingResult, Limits};

#[path = "../../core/src/heights/packed.rs"]
mod packed;

use packed::Packed;

use crate::downloads::{Download, WorldModel, world_models};

/// Heights are rounded to 5 mm, so they are at most 2.5 mm off: the models themselves are centimetres off at best.
const MICROMETRES: u32 = 5000;

pub fn pack_all() -> Result<(), String> {
    for model in world_models() {
        let WorldModel { packed, published } = &model;
        let target = crate::root().join(packed);
        let there = fs::read(&target).ok();
        if there.is_some_and(|bytes| {
            Packed::new(bytes.leak()).is_some_and(|it| it.checksum == published.sha256)
        }) {
            println!("{packed} is already here");
            continue;
        }
        // Under another name first, so that half a file is never taken for one.
        let partial = target.with_extension("part");
        (fs::write(&partial, pack(published)?).and_then(|()| fs::rename(&partial, &target)))
            .map_err(|error| format!("cannot save {}: {error}", target.display()))?;
        println!("packed {packed}");
    }
    Ok(())
}

/// The published file is fetched first, unless it is there. Every number is compared with it once packed.
fn pack(published: &Download) -> Result<&'static [u8], String> {
    println!("{}", crate::fetch(published)?);
    let wrong = |error: tiff::TiffError| format!("cannot read {}: {error}", published.path);
    let file = File::open(crate::root().join(&published.path))
        .map_err(|error| format!("cannot open {}: {error}", published.path))?;
    let mut decoder = Decoder::new(BufReader::new(file))
        .map_err(wrong)?
        .with_limits(Limits::unlimited());
    let (columns, rows) = decoder.dimensions().map_err(wrong)?;
    let DecodingResult::F32(values) = decoder.read_image().map_err(wrong)? else {
        return Err(format!(
            "{} holds other numbers than it did",
            published.path
        ));
    };
    let (columns, rows) = (columns as usize, rows as usize);
    let bytes = packed::pack(&values, columns, rows, MICROMETRES, published.sha256)?.leak();
    let packed = Packed::new(bytes).ok_or("the packed grid cannot be read")?;
    // Half a step, and what a fraction of 32 bits cannot hold.
    let most = f64::from(MICROMETRES) / 2e6 + 1e-5;
    // The pieces that the current rows lie in.
    let mut unpacked = HashMap::new();
    for (index, &value) in values.iter().enumerate() {
        if index % (columns * packed::SIDE) == 0 {
            unpacked.clear();
        }
        let (piece, at) = packed.place(index % columns, index / columns);
        let heights = match unpacked.entry(piece) {
            Entry::Occupied(there) => there.into_mut(),
            Entry::Vacant(new) => {
                new.insert(packed.piece(piece).ok_or("a packed piece cannot be read")?)
            }
        };
        if (f64::from(heights[at]) - f64::from(value)).abs() > most {
            return Err(format!("{value} came out as {}", heights[at]));
        }
    }
    Ok(bytes)
}
