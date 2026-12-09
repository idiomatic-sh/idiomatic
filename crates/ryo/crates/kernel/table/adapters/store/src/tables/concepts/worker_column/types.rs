//! `Copy` column cursors (`WorkerColumn`) and shared lent-column translation caches.

use crate::tables::concepts::packed_words::types::Words;
use ryo_table::{CellWord, WordMap};
use std::cell::{Cell, OnceCell};

/// Count of lent reads against one column used to trigger full-column translation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReadAsks(pub u32);

/// Internal representation of a borrowed column cursor.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ColumnCursor<'c> {
    /// Computed or already-translated column slice.
    Owned(&'c [CellWord]),
    /// Lent numeric/span/file/flag provider column slice (never copied or translated).
    Numbers(&'c [CellWord]),
    /// Lent node provider column slice (strips high file half while preserving `NULL`).
    Nodes(&'c [CellWord]),
    /// Lent symbol provider column slice (translates through the installed `WordMap`).
    Words(&'c [CellWord], &'c WordMap),
    /// Packed piece column decoded in place.
    Packed(&'c Words),
    /// Empty column with zero rows.
    Empty,
}

/// A `Copy` column cursor matched once per column for repeated row reads.
#[derive(Clone, Copy, Debug)]
pub struct WorkerColumn<'c> {
    /// Borrowed representation backing this column cursor.
    cursor: ColumnCursor<'c>,
}

impl<'c> WorkerColumn<'c> {
    /// Wraps an internal `ColumnCursor` as a public `WorkerColumn`.
    #[inline]
    #[must_use = "discarding the column cursor drops the column view"]
    pub(crate) const fn from_cursor(cursor: ColumnCursor<'c>) -> Self {
        Self { cursor }
    }

    /// Returns the underlying cursor variant.
    #[inline]
    #[must_use = "discarding the cursor drops the column view"]
    pub(crate) const fn cursor(self) -> ColumnCursor<'c> {
        self.cursor
    }
}

/// Per-column threshold-triggered translation cache shared across views of a lent filled table.
#[derive(Debug)]
pub(crate) struct ColumnCache {
    /// Per-column lazily translated run-namespace word buffers.
    pub cells: Vec<OnceCell<Vec<CellWord>>>,
    /// Per-column lent read counters triggering translation thresholds.
    pub reads: Vec<Cell<ReadAsks>>,
}
