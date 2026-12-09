//! Opaque column batches transferred across the column pool boundary.

use ryo_table::{CellWord, Count, RowCount};

/// A thread's pooled cell capacity budget or count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CellBudget(pub usize);

/// Index into the thread-local power-of-two size-class buckets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SizeClass(pub usize);

/// Unique identifier for one active `PoolShare` on its thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShareId(pub u64);

/// One active `PoolShare` entry recorded on its thread so out-of-order drops restore cleanly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShareEntry {
    /// Identifier of the active share guard.
    pub id: ShareId,
    /// Pool cell limit installed by this share guard.
    pub limit: CellBudget,
}

/// A table's list of columns, as the pool hands out and reclaims it.
#[derive(Debug, Default)]
pub struct PoolColumns(Vec<Vec<CellWord>>);

impl PoolColumns {
    /// Reserves only outer capacity for `width` columns.
    #[must_use = "discarding the allocated batch loses its reserved outer capacity"]
    pub fn with_capacity(width: Count) -> Self {
        Self(Vec::with_capacity(usize::from(width)))
    }

    /// Takes cleared donor buffers from the end, reserving `room` and allocating missing buffers.
    pub fn take_from(&mut self, donor: &mut Self, room: RowCount, width: Count) {
        let wanted = usize::from(width);
        let rows = usize::from(room);
        self.0.reserve(wanted);
        for _ in 0..wanted {
            let mut buffer = donor.0.pop().unwrap_or_default();
            buffer.clear();
            if buffer.capacity() < rows {
                buffer.reserve_exact(rows);
            }
            self.0.push(buffer);
        }
    }

    /// Wraps an internal column vector list for transfer across the pool contract.
    pub(crate) const fn from_vec(columns: Vec<Vec<CellWord>>) -> Self {
        Self(columns)
    }

    /// Extracts the underlying column vectors inside the store crate.
    pub(crate) fn into_vec(self) -> Vec<Vec<CellWord>> {
        self.0
    }

    /// Borrows the underlying column vectors mutably inside the store crate.
    pub(crate) const fn as_mut_vec(&mut self) -> &mut Vec<Vec<CellWord>> {
        &mut self.0
    }
}
