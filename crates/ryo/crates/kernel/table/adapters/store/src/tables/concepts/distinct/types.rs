//! `DistinctKeys` iterator and its shared `WorkerRoom`-backed key storage.

use crate::tables::concepts::worker_room::service::return_key_scratch;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use ryo_table::{CellWord, Count};
use std::cell::RefCell;
use std::rc::Rc;

/// Backing storage for `DistinctKeys`, returning scratch memory to `WorkerRoom` on final drop.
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
    /// Shared sorted deduplicated vector backed by `WorkerRoom::key_scratch`.
    Shared(Rc<SharedKeyVec>),
}

/// Shared sorted vector that returns its allocation to `WorkerRoom` when its final owner drops.
#[derive(Debug)]
pub(crate) struct SharedKeyVec {
    /// Sorted unique words recycled to `room` on final drop.
    pub words: RefCell<Vec<CellWord>>,
    /// Cached key count.
    pub len: Count,
    /// Owning worker room receiving the scratch vector on drop.
    pub room: Rc<WorkerRoom>,
}

impl Drop for SharedKeyVec {
    fn drop(&mut self) {
        let words = core::mem::take(&mut *self.words.borrow_mut());
        return_key_scratch(&self.room, words);
    }
}

/// Owned sorted unique-key iterator with independent cursor position and shared backing.
#[derive(Debug)]
pub struct DistinctKeys {
    /// Shared or inline key backing.
    storage: DistinctKeysStorage,
    /// Zero-based index of the next key to yield.
    position: Count,
}

impl DistinctKeys {
    /// Creates a `DistinctKeys` cursor positioned at the beginning of `storage`.
    #[must_use = "discarding the key iterator drops the computed keys"]
    pub(crate) fn from_storage(storage: DistinctKeysStorage) -> Self {
        Self {
            storage,
            position: Count::from(0),
        }
    }

    /// Borrows the backing storage of this iterator.
    #[must_use = "discarding storage reference drops key lookup"]
    pub(crate) const fn storage(&self) -> &DistinctKeysStorage {
        &self.storage
    }

    /// Returns the current zero-based cursor position.
    #[must_use = "discarding cursor drops iterator index"]
    pub(crate) const fn cursor(&self) -> Count {
        self.position
    }

    /// Advances the cursor by one key.
    pub(crate) fn advance(&mut self) {
        self.position = Count::from(usize::from(self.position).saturating_add(1));
    }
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
