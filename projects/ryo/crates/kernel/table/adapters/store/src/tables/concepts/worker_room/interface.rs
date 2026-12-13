//! Manage a worker’s piece postings, scratch space and identities.

use super::types::{DistinctScratch, PieceBlock, RoomStamp};
use crate::tables::concepts::packed_table::types::{PackedId, PackedTable};
use crate::tables::concepts::packed_words::types::WordsId;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::{CellWord, ColumnNumber, MatchedRows, RowCount, RowHit, RowNumber, Shape};
use std::cell::RefMut;
use std::rc::Rc;

/// Manage a worker’s piece postings, scratch space and identities.
pub(crate) trait WorkerRooms<I: RowMeasurement> {
    /// Room retaining recyclable key buffers.
    type Shared: KeyScratch;
    /// Clones the shared worker room handle for RAII owners such as `SharedKeyVec`.
    #[must_use = "discarding the room handle drops scratch recycling"]
    fn share_room(&self) -> Rc<Self::Shared>;
    /// Mints the next monotonic `RoomStamp` scoped to this worker room.
    fn next_stamp(&self) -> RoomStamp;
    /// Mints the next monotonic `PackedId` scoped to this worker room.
    fn next_packed_id(&self) -> PackedId;
    /// Mints the next monotonic `WordsId` scoped to this worker room.
    fn next_words_id(&self) -> WordsId;
    /// Borrows the reusable distinct scratch buffers mutably.
    fn borrow_distinct(&self) -> RefMut<'_, DistinctScratch>;
    /// Interns `shape` by content in the worker's schema interner.
    fn intern_shape(&self, shape: &Shape) -> Shape;
    /// Returns or creates the store's shared `PieceBlock` for `packed` so postings are reused across live populations.
    fn piece_block(&self, packed: &PackedTable) -> Rc<PieceBlock>;
    /// Returns a canonical empty `PackedTable` for `shape`, sharing its backing across repeated empty packs.
    fn empty_packed(&self, shape: &Shape) -> PackedTable;
    /// Borrows a cleared key scratch vector from this worker's room for `DistinctKeys`.
    fn take_key_scratch(&self) -> Vec<CellWord>;
    /// Enters a store instrumentation point on this worker's measuring adapter.
    fn enter(&self, point: StorePoint) -> I::Start;
    /// Report matched row count without charging a full input scan for an indexed lookup.
    fn leave_matches(&self, start: I::Start, matches: RowCount);
    /// Finds rows matching `key` in `block`'s `column`, building and caching its posting on first probe.
    fn find_in_piece(
        &self,
        block: &PieceBlock,
        column: ColumnNumber,
        key: CellWord,
        hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit;
    /// Returns a borrowed slice of row ordinals matching `key` in `block`'s `column`.
    #[must_use = "discarding the matched rows drops the piece lookup result"]
    fn rows_of_piece<'a>(
        &self,
        block: &'a PieceBlock,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a>;
}

/// Reuse distinct-key buffers on final release.
pub(crate) trait KeyScratch: core::fmt::Debug + 'static {
    /// Returns a key scratch vector to this room when the final `DistinctKeys` handle drops,
    /// discarding oversized outlier buffers so heavy queries do not pin multi-megabyte scratch.
    fn return_key_scratch(&self, vector: Vec<CellWord>);
}

/// Finish a row-counting span on the same kit that started it.
pub(crate) trait RowMeasurement: Instruments {
    /// Report input and output row counts on span completion.
    fn leave_rows(&self, start: Self::Start, rows_in: RowCount, rows_out: RowCount);
}
