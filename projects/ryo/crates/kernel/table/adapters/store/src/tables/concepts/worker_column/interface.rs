//! Translate file-local columns and cache repeated reads.

use super::types::{ColumnCache, WorkerColumn};
use ryo_table::{CellKind, CellWord, ColumnNumber, RowNumber, WordMap};

/// Translate file-local columns and cache repeated reads.
pub(crate) trait LentColumns {
    /// Translated words preserve node ordinals.
    type Word: NodeWord;
    /// Reads one cell of a lent column, installing a full translation once `asked * 8 >= rows`.
    fn lent_cell(
        &self,
        cache: &ColumnCache,
        column: ColumnNumber,
        row: RowNumber,
        slice: &[CellWord],
        kind: CellKind,
        words: Option<&WordMap>,
    ) -> Self::Word;
    /// Opens a cursor on a lent column, installing a full translation once `asked * 4 >= rows`.
    fn lent_column<'c>(
        &self,
        cache: &'c ColumnCache,
        column: ColumnNumber,
        slice: &'c [CellWord],
        kind: CellKind,
        words: Option<&'c WordMap>,
    ) -> WorkerColumn<'c>;
}

/// Extract the node ordinal, preserving null values.
pub(crate) trait NodeWord {
    /// Translate the stored node to a file-local ordinal.
    fn local_node(self) -> CellWord;
}
