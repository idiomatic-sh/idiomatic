//! Observations made at the fixture's reading and writing boundaries.
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counts actual boundary calls made against a worker's tables.
#[derive(Debug, Default)]
pub(crate) struct Crossings {
    /// Column cursors opened on untranslated provider words.
    pub raw_columns: AtomicUsize,
    /// Scalar reads of language cells.
    pub fact_cell: AtomicUsize,
    /// Cursor reads of language cells.
    pub fact_at: AtomicUsize,
    /// Scalar reads of owned cells.
    pub owned_cell: AtomicUsize,
    /// Cursor reads of owned cells.
    pub owned_at: AtomicUsize,
    /// Gather and append operations.
    pub set_calls: AtomicUsize,
    /// Cells appended through cursors.
    pub gathered_cells: AtomicUsize,
}
impl Crossings {
    /// Read counters in fixture order.
    pub(crate) fn snapshot(&self) -> [usize; 6] {
        [
            &self.fact_cell,
            &self.fact_at,
            &self.owned_cell,
            &self.owned_at,
            &self.set_calls,
            &self.gathered_cells,
        ]
        .map(|counter| counter.load(Ordering::Relaxed))
    }
}
/// Add the observed number of calls or cells.
pub(crate) fn add(counter: &AtomicUsize, value: usize) {
    let _previous = counter.fetch_add(value, Ordering::Relaxed);
}
