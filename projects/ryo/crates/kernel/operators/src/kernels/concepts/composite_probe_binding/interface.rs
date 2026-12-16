//! Select a reader for the worker’s physical cursor types.
use crate::kernels::concepts::composite_probe::interface::CompositeProbeServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, RowHit};

/// Lend the same comparison policy to each pair of physical key projections.
pub trait CompositeProbeBindingServicePort {
    /// Decide whether a pair of words may participate in a match.
    /// The reader always requires raw equality, even if the policy accepts unequal words.
    /// The answer must be stable across all comparisons within a scan.
    fn word_match(&self, left: CellWord, right: CellWord) -> RowHit;
    /// Open a reader on complete keys, suffixes or two rows from the same input.
    type Reader<'a, L, R>: CompositeProbeServicePort
        + Copy
        + From<(&'a Self, &'a [L], &'a [R])>
        + 'a
    where
        Self: 'a,
        L: ColumnRead + 'a,
        R: ColumnRead + 'a;
}
