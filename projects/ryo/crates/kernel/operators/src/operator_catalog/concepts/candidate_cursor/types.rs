//! Mutable positions for active key and partner scans.
use crate::operator_catalog::concepts::select_execution::schema::PairDirection;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellWord, Count, RowCount, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
/// Current position and bound column for a sequential key scan.
pub(super) struct KeyRows<C> {
    /// Opened once when selecting this scan.
    pub(super) column: C,
    /// First unread row.
    pub(super) row: RowNumber,
    /// Number of rows in the source.
    pub(super) len: RowCount,
}

/// A partner selected once per join. Piece-local matches reuse one buffer across all driving keys.
pub(super) enum Partner<'a, S: TableRead> {
    /// Scan a small partner directly without building an index.
    Linear {
        /// Bound partner key and search position.
        rows: KeyRows<S::Cursor<'a>>,
        /// Driving key for this search.
        key: CellWord,
    },
    /// Postings borrowed directly from an indexed partner.
    Indexed {
        /// Partner providing the index.
        reader: &'a S,
        /// Column compared with the driving key.
        column: ColumnNumber,
        /// Remaining postings for the active key.
        remaining: &'a [RowNumber],
    },
    /// A file-spanning key must be looked up in every relevant piece.
    Pieces {
        /// Piece-aware partner.
        reader: &'a S,
        /// Key column of the partner.
        column: ColumnNumber,
        /// Reusable storage for the current key.
        rows: RowBuffer,
        /// First unread position in the buffer.
        index: Count,
    },
}

/// The driver and partner retained for a two-source equality predicate.
pub(super) struct JoinCandidates<'a, S: TableRead> {
    /// Driver skips null keys.
    pub(super) driver: KeyRows<S::Cursor<'a>>,
    /// Bound index or linear search on the other side.
    pub(super) partner: Partner<'a, S>,
    /// Map joined rows back to the written source order.
    pub(super) direction: PairDirection,
}
