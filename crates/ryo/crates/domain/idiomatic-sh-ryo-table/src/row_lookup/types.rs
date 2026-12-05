//! Index keys, postings, and reusable worker buffers.

use super::constants::{IX_CELLS, MAP_CAPACITY, MAP_COUNT, SCRATCH_CAPACITY};
use crate::table::types::{Half, RowNumber};
use rustc_hash::FxHashMap;

/// The word identifying an index posting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IndexKey(u64);

impl From<u64> for IndexKey {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<IndexKey> for u64 {
    fn from(value: IndexKey) -> Self {
        value.0
    }
}

/// A sparse build sorts by key, then source row ordinal.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct KeyedRow {
    /// The posting key.
    pub key: IndexKey,
    /// The source ordinal.
    pub row: RowNumber,
}

/// One run in the index's row array, in two compact posting words.
#[derive(Clone, Copy, Debug)]
pub(super) struct Posting {
    /// Offset of the first matching row in the index.
    pub start: Half,
    /// Number of rows for this key.
    pub length: Half,
}

/// Working memory shared across index builds by one worker.
#[derive(Default, Debug)]
pub struct IndexSpare {
    /// Input keys retained after a fitting build.
    keys: Vec<IndexKey>,
    /// Dense scatter cursor for every key.
    fill: Vec<u32>,
    /// Sparse sorted key and source ordinal pairs.
    order: Vec<KeyedRow>,
    /// Free row and offset buffers sharing one capacity budget.
    buffers: Vec<Vec<RowNumber>>,
    /// Empty maps from earlier sparse indexes.
    maps: Vec<FxHashMap<IndexKey, Posting>>,
    /// Total capacity in free row and offset buffers.
    cells: usize,
}

impl IndexSpare {
    /// Takes the cleared key scratch for a new index build.
    pub fn keys(&mut self) -> Vec<IndexKey> {
        let mut keys = core::mem::take(&mut self.keys);
        keys.clear();
        keys
    }

    /// Reuses the scatter cursors for a dense build.
    pub(super) fn cursors(&mut self) -> &mut Vec<u32> {
        self.fill.clear();
        &mut self.fill
    }

    /// Reuses the key/ordinal pairs for a sparse build.
    pub(super) fn ordered(&mut self) -> &mut Vec<KeyedRow> {
        self.order.clear();
        &mut self.order
    }

    /// Returns all fitting scratch together; a large build frees the entire scratch set.
    pub(super) fn finish(&mut self, keys: Vec<IndexKey>) {
        if keys.capacity() <= SCRATCH_CAPACITY && self.order.capacity() <= SCRATCH_CAPACITY {
            self.keys = keys;
        } else {
            self.keys = Vec::new();
            self.fill = Vec::new();
            self.order = Vec::new();
        }
    }

    /// Takes a cleared sparse map, reserving up to the build limit for its input.
    pub(super) fn map(&mut self, count: usize) -> FxHashMap<IndexKey, Posting> {
        let mut map = self.maps.pop().unwrap_or_default();
        map.reserve(count.min(SCRATCH_CAPACITY));
        map
    }

    /// Withdraws a row or offset buffer and releases its retention budget.
    pub(super) fn buffer(&mut self) -> Vec<RowNumber> {
        let buffer = self.buffers.pop().unwrap_or_default();
        self.cells -= buffer.capacity();
        buffer
    }

    /// Returns a row or offset buffer if the worker has room to keep it.
    pub(super) fn keep(&mut self, mut buffer: Vec<RowNumber>) {
        let room = buffer.capacity();
        if room > 0 && room <= IX_CELLS - self.cells {
            buffer.clear();
            self.cells += room;
            self.buffers.push(buffer);
        }
    }

    /// Keeps a fitting sparse map for a subsequent index.
    pub(super) fn keep_map(&mut self, mut map: FxHashMap<IndexKey, Posting>) {
        if map.capacity() > 0 && map.capacity() <= MAP_CAPACITY && self.maps.len() < MAP_COUNT {
            map.clear();
            self.maps.push(map);
        }
    }
}
