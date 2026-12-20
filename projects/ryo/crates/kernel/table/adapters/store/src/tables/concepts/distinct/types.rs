//! `DistinctKeys` iterator and its shared worker-room-backed key storage.

use crate::tables::concepts::worker_room::types::KeyScratchEntries;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use std::cell::RefCell;
use std::rc::Rc;

/// Backing storage for `DistinctKeys`, returning scratch memory to its worker room on final drop.
#[derive(Debug)]
pub(crate) enum DistinctKeysStorage {
    /// Empty or single constant word (zero heap allocation).
    Inline {
        /// Constant cell word yielded when `len` is non-zero.
        word: CellWord,
        /// Number of keys (`0` or `1`).
        len: Count,
    },
    /// Contiguous sequence `base..base + len` (zero heap allocation).
    Sequence {
        /// Starting word of the sequence.
        base: CellWord,
        /// Number of consecutive words in the sequence.
        len: Count,
    },
    /// Shared sorted deduplicated vector backed by the worker room's key scratch pool.
    Shared(Rc<SharedKeyVec>),
}

/// Shared sorted vector that returns its allocation to its worker room when its final owner drops.
#[derive(Debug)]
pub(crate) struct SharedKeyVec {
    /// Sorted unique words recycled to `scratch` on final drop.
    pub(crate) words: Vec<CellWord>,
    /// Cached key count.
    pub(crate) len: Count,
    /// Owning worker room's key scratch pool receiving the buffer on drop.
    pub(crate) scratch: Rc<RefCell<KeyScratchEntries>>,
}

/// Maximum number of sorted key scratch vectors kept per worker room.
const MAX_KEY_SCRATCH: usize = 16;
/// Maximum retained capacity of a single recycled key scratch vector (64K cells = 512 KiB).
const MAX_KEY_SCRATCH_CAP: usize = 65_536;

impl Drop for SharedKeyVec {
    fn drop(&mut self) {
        let mut vector = core::mem::take(&mut self.words);
        if vector.capacity() == 0 || vector.capacity() > MAX_KEY_SCRATCH_CAP {
            return;
        }
        vector.clear();
        let mut cache = self.scratch.borrow_mut();
        if cache.0.len() < MAX_KEY_SCRATCH {
            cache.0.push(vector);
        }
    }
}

/// Owned sorted unique-key iterator with independent cursor position and shared backing.
#[derive(Debug)]
pub struct DistinctKeys {
    /// Shared or inline key backing.
    pub(super) storage: DistinctKeysStorage,
    /// Zero-based index of the next key to yield.
    pub(super) position: Count,
}

impl Clone for DistinctKeys {
    fn clone(&self) -> Self {
        let storage = match &self.storage {
            DistinctKeysStorage::Inline { word, len } => DistinctKeysStorage::Inline {
                word: *word,
                len: *len,
            },
            DistinctKeysStorage::Sequence { base, len } => DistinctKeysStorage::Sequence {
                base: *base,
                len: *len,
            },
            DistinctKeysStorage::Shared(shared) => DistinctKeysStorage::Shared(Rc::clone(shared)),
        };
        Self {
            storage,
            position: self.position,
        }
    }
}
