//! Atomic crossing counter recorder for `Tables` boundary contracts (`PATTERN.md` §6.8 / `N23`).

use crate::fake_store::CrossingCounter;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Atomic boundary call counters shared across a [`Crossings`] handle and its worker stores.
#[derive(Debug, Default)]
struct CrossingsInner {
    /// Column cursors opened on untranslated provider fills.
    raw_columns: AtomicUsize,
    /// Scalar `StoredRead::cell` reads on language fact tables.
    fact_cell: AtomicUsize,
    /// Cursor `ColumnRead::at` reads on language fact tables.
    fact_at: AtomicUsize,
    /// Scalar `StoredRead::cell` reads on owned or population tables.
    owned_cell: AtomicUsize,
    /// Cursor `ColumnRead::at` reads on owned or population tables.
    owned_at: AtomicUsize,
    /// Bulk `TableWrite::gather` / `TableWrite::append` calls.
    set_calls: AtomicUsize,
    /// Total cells copied by `gather` / `append`.
    gathered_cells: AtomicUsize,
}

/// Snapshot of every recorded boundary crossing counter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CrossingSnapshot {
    /// Column cursors opened on raw provider words.
    pub raw_columns: usize,
    /// Scalar cell reads on language fact tables.
    pub fact_cell: usize,
    /// Cursor cell reads on language fact tables.
    pub fact_at: usize,
    /// Scalar cell reads on owned/population tables.
    pub owned_cell: usize,
    /// Cursor cell reads on owned/population tables.
    pub owned_at: usize,
    /// Bulk gather/append calls.
    pub set_calls: usize,
    /// Cells copied during gather/append.
    pub gathered_cells: usize,
}

/// Cloneable handle recording exact `Tables` boundary crossings.
#[derive(Clone, Debug, Default)]
pub(crate) struct Crossings(Arc<CrossingsInner>);

impl Crossings {
    /// Reads a point-in-time snapshot of all crossing counters.
    pub(crate) fn snapshot(&self) -> CrossingSnapshot {
        CrossingSnapshot {
            raw_columns: self.0.raw_columns.load(Ordering::Relaxed),
            fact_cell: self.0.fact_cell.load(Ordering::Relaxed),
            fact_at: self.0.fact_at.load(Ordering::Relaxed),
            owned_cell: self.0.owned_cell.load(Ordering::Relaxed),
            owned_at: self.0.owned_at.load(Ordering::Relaxed),
            set_calls: self.0.set_calls.load(Ordering::Relaxed),
            gathered_cells: self.0.gathered_cells.load(Ordering::Relaxed),
        }
    }

    /// Resets all crossing counters to zero.
    pub(crate) fn reset(&self) {
        self.0.raw_columns.store(0_usize, Ordering::Relaxed);
        self.0.fact_cell.store(0_usize, Ordering::Relaxed);
        self.0.fact_at.store(0_usize, Ordering::Relaxed);
        self.0.owned_cell.store(0_usize, Ordering::Relaxed);
        self.0.owned_at.store(0_usize, Ordering::Relaxed);
        self.0.set_calls.store(0_usize, Ordering::Relaxed);
        self.0.gathered_cells.store(0_usize, Ordering::Relaxed);
    }
}

impl CrossingCounter for Crossings {
    fn on_read(&self, fact: bool, cursor: bool) {
        let counter = match (fact, cursor) {
            (true, true) => &self.0.fact_at,
            (true, false) => &self.0.fact_cell,
            (false, true) => &self.0.owned_at,
            (false, false) => &self.0.owned_cell,
        };
        let _prev = counter.fetch_add(1_usize, Ordering::Relaxed);
    }

    fn on_raw_column(&self) {
        let _prev = self.0.raw_columns.fetch_add(1_usize, Ordering::Relaxed);
    }

    fn on_set_call(&self, gathered: usize) {
        let _prev_calls = self.0.set_calls.fetch_add(1_usize, Ordering::Relaxed);
        let _prev_cells = self.0.gathered_cells.fetch_add(gathered, Ordering::Relaxed);
    }
}
