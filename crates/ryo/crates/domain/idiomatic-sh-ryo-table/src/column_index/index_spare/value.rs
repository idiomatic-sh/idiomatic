//! Scratch and retained posting buffers local to one index holder.

use crate::column_index::constants::{IX_CELLS, MAP_CAPACITY, MAP_COUNT, SCRATCH_CAPACITY};
use crate::column_index::types::IndexKey;
use crate::tables::types::RowNumber;
use rustc_hash::FxHashMap;

/// Working memory shared across index builds by one worker.
#[derive(Default, Debug)]
pub struct IndexSpare {
    /// Input keys retained after a fitting build.
    keys: Vec<IndexKey>,
    /// Dense scatter cursor for every key.
    fill: Vec<u32>,
    /// Sparse sorted key and source ordinal pairs.
    order: Vec<(IndexKey, RowNumber)>,
    /// Free row and offset buffers sharing one capacity budget.
    buffers: Vec<Vec<RowNumber>>,
    /// Empty maps from earlier sparse indexes.
    maps: Vec<FxHashMap<IndexKey, (u32, u32)>>,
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
    pub(in crate::column_index) fn cursors(&mut self) -> &mut Vec<u32> {
        self.fill.clear();
        &mut self.fill
    }

    /// Reuses the key/ordinal pairs for a sparse build.
    pub(in crate::column_index) fn ordered(&mut self) -> &mut Vec<(IndexKey, RowNumber)> {
        self.order.clear();
        &mut self.order
    }

    /// Returns all fitting scratch together; a large build frees the entire scratch set.
    pub(in crate::column_index) fn finish(&mut self, keys: Vec<IndexKey>) {
        if keys.capacity() <= SCRATCH_CAPACITY && self.order.capacity() <= SCRATCH_CAPACITY {
            self.keys = keys;
        } else {
            self.keys = Vec::new();
            self.fill = Vec::new();
            self.order = Vec::new();
        }
    }

    /// Takes a cleared sparse map, reserving up to the build limit for its input.
    pub(in crate::column_index) fn map(&mut self, count: usize) -> FxHashMap<IndexKey, (u32, u32)> {
        let mut map = self.maps.pop().unwrap_or_default();
        map.reserve(count.min(SCRATCH_CAPACITY));
        map
    }

    /// Withdraws a row or offset buffer and releases its retention budget.
    pub(in crate::column_index) fn buffer(&mut self) -> Vec<RowNumber> {
        let buffer = self.buffers.pop().unwrap_or_default();
        self.cells -= buffer.capacity();
        buffer
    }

    /// Returns a row or offset buffer if the worker has room to keep it.
    pub(in crate::column_index) fn keep(&mut self, mut buffer: Vec<RowNumber>) {
        let room = buffer.capacity();
        if room > 0 && room <= IX_CELLS - self.cells {
            buffer.clear();
            self.cells += room;
            self.buffers.push(buffer);
        }
    }

    /// Keeps a fitting sparse map for a subsequent index.
    pub(in crate::column_index) fn keep_map(&mut self, mut map: FxHashMap<IndexKey, (u32, u32)>) {
        if map.capacity() > 0 && map.capacity() <= MAP_CAPACITY && self.maps.len() < MAP_COUNT {
            map.clear();
            self.maps.push(map);
        }
    }
}

#[cfg(test)]
#[path = "caps_test.rs"]
mod caps_test;
