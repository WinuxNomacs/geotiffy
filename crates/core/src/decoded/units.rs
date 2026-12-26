//! What was decoded last, kept in memory for all files together: a tile of a file is asked for in pieces, and by several threads.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::compute::join_all;

/// The memory for it. What is being read stays in memory beyond this.
const MOST_BYTES: usize = 512 * 1024 * 1024;

/// The most of it that is decoded before it is asked for.
const MOST_AHEAD: usize = 128 * 1024 * 1024;

/// A file, a level of it and a tile of that.
pub(super) type Key = (u64, usize, usize);

/// Why something could not be decoded.
#[derive(Debug, Clone)]
pub(super) struct Failure {
    pub(super) message: String,
    /// Trying again would end the same way.
    pub(super) is_lasting: bool,
}

pub(super) type Attempt<T> = Result<T, Failure>;

pub(super) type Outcome = Attempt<Arc<Vec<u8>>>;

/// Held while it is decoded, so that others who need the same wait instead of doing it again.
type Slot = Arc<Mutex<Option<Outcome>>>;

struct Kept {
    slot: Slot,
    bytes: usize,
    last_used: u64,
}

struct Units {
    kept: HashMap<Key, Kept>,
    clock: u64,
}

static UNITS: Mutex<Option<Units>> = Mutex::new(None);

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What `decode` gave for this key, or gives now.
fn unit(key: Key, decode: impl FnOnce() -> Attempt<Vec<u8>>) -> Outcome {
    let slot = {
        let mut units = locked(&UNITS);
        let units = units.get_or_insert_with(|| Units {
            kept: HashMap::new(),
            clock: 0,
        });
        units.clock += 1;
        let clock = units.clock;
        let kept = units.kept.entry(key).or_insert_with(|| Kept {
            slot: Slot::default(),
            bytes: 0,
            last_used: clock,
        });
        kept.last_used = clock;
        kept.slot.clone()
    };
    let mut held = locked(&slot);
    if let Some(known) = &*held {
        return known.clone();
    }
    let outcome = decode().map(Arc::new);
    let is_kept = !matches!(&outcome, Err(failure) if !failure.is_lasting);
    if is_kept {
        *held = Some(outcome.clone());
        let bytes = outcome.as_ref().map_or(0, |unit| unit.len());
        make_room(key, bytes);
    }
    outcome
}

/// Whether it is decoded, or being decoded.
fn is_known(key: Key) -> bool {
    (locked(&UNITS).as_ref()).is_some_and(|units| units.kept.contains_key(&key))
}

/// What one reader of a file asked for last. One that asks for a unit after the other goes on so, as when all of a file is
/// read: then those after it are decoded at the same time.
#[derive(Default)]
pub(super) struct Ahead {
    /// The unit that would come next.
    next: Option<Key>,
    /// How many were decoded the last time.
    count: usize,
}

impl Ahead {
    /// Decodes this unit unless it is known, and maybe more of the `count` that its level has, each of which takes `bytes`.
    pub(super) fn unit(
        &mut self,
        key: Key,
        count: usize,
        bytes: usize,
        decode: &(dyn Fn(usize) -> Attempt<Vec<u8>> + Sync),
    ) -> Outcome {
        let (file, level, index) = key;
        if is_known(key) {
            return unit(key, || decode(index));
        }
        let most = (thread::available_parallelism().map_or(1, usize::from))
            .min(MOST_AHEAD / bytes.max(1))
            .min(count - index)
            .max(1);
        let wanted = match self.next == Some(key) {
            true => (self.count * 2).min(most),
            false => 1,
        };
        self.count = wanted;
        self.next = Some((file, level, index + wanted));
        if wanted > 1 {
            thread::scope(|scope| {
                let threads = (index + 1..index + wanted).map(|index| {
                    scope.spawn(move || {
                        // What goes wrong shows when it is asked for.
                        let _ = unit((file, level, index), || decode(index));
                    })
                });
                let threads = threads.collect();
                let _ = unit(key, || decode(index));
                join_all(threads);
            });
        }
        unit(key, || decode(index))
    }
}

/// Notes how large the new one is, and lets go of those not used for longest.
fn make_room(new: Key, bytes: usize) {
    let mut units = locked(&UNITS);
    let Some(units) = units.as_mut() else {
        return;
    };
    if let Some(kept) = units.kept.get_mut(&new) {
        kept.bytes = bytes;
    }
    let mut total: usize = units.kept.values().map(|kept| kept.bytes).sum();
    while total > MOST_BYTES {
        let oldest = (units.kept.iter())
            .filter(|(key, kept)| **key != new && kept.bytes > 0)
            .min_by_key(|(_, kept)| kept.last_used)
            .map(|(key, _)| *key);
        let Some(gone) = oldest.and_then(|key| units.kept.remove(&key)) else {
            break;
        };
        total -= gone.bytes;
    }
}

/// Lets go of everything of a file that nothing reads any more.
pub(super) fn forget(file: u64) {
    if let Some(units) = locked(&UNITS).as_mut() {
        units.kept.retain(|key, _| key.0 != file);
    }
}
