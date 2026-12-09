//! `DistinctKeys` iterator and its shared `WorkerRoom`-backed key storage.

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
        self.room.return_key_scratch(words);
    }
}

/// Internal cursor state owned by `DistinctKeys`.
#[derive(Debug)]
pub(super) struct DistinctKeysState {
    /// Shared or inline key backing.
    pub storage: DistinctKeysStorage,
    /// Zero-based index of the next key to yield.
    pub position: Count,
}

/// Owned sorted unique-key iterator with independent cursor position and shared backing.
#[derive(Debug)]
pub struct DistinctKeys(DistinctKeysState);

impl From<DistinctKeysState> for DistinctKeys {
    fn from(state: DistinctKeysState) -> Self {
        Self(state)
    }
}

impl AsRef<DistinctKeysState> for DistinctKeys {
    fn as_ref(&self) -> &DistinctKeysState {
        &self.0
    }
}

impl AsMut<DistinctKeysState> for DistinctKeys {
    fn as_mut(&mut self) -> &mut DistinctKeysState {
        &mut self.0
    }
}

impl Clone for DistinctKeys {
    fn clone(&self) -> Self {
        let storage = match &self.0.storage {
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
        Self(DistinctKeysState {
            storage,
            position: self.0.position,
        })
    }
}
