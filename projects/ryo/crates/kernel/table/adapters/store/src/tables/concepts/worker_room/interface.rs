//! Operations for worker room.
use super::types::{DistinctScratch, PieceBlock, RoomBudgets, RoomStamp};
use crate::tables::concepts::packed_table::types::{PackedId, PackedTable};
use crate::tables::concepts::packed_words::types::WordsId;
use crate::tables::types::StorePoint;

use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::MatchedRows;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use std::cell::{RefCell, RefMut};
use std::rc::Rc;

/// Own the worker’s interned shapes, caches and scratch buffers.
pub trait WorkerRoomServicePort {
    /// Token returned when a measured operation begins.
    type Start;
    /// Clone a handle to this worker room's reusable key scratch pool for `DistinctKeys` release.
    fn share_key_scratch(&self) -> Rc<RefCell<Vec<Vec<CellWord>>>>;
    /// Identify the next table created on this worker.
    fn next_stamp(&self) -> RoomStamp;
    /// Allocate an identity for a newly packed table.
    fn next_packed_id(&self) -> PackedId;
    /// Allocate an identity for an immutable column.
    fn next_words_id(&self) -> WordsId;
    /// Lend the reusable grouping buffers exclusively.
    fn borrow_distinct(&self) -> RefMut<'_, DistinctScratch>;
    /// Resolve an equal shape to the same worker-local allocation.
    fn intern_shape(&self, shape: &Shape) -> Shape;
    /// Share lazy postings between readers of the same packed block.
    fn piece_block(&self, packed: &PackedTable) -> Rc<PieceBlock>;
    /// Reuse the canonical empty block of this shape.
    fn empty_packed(&self, shape: &Shape) -> PackedTable;
    /// Acquire a temporary buffer for sorting and deduplicating keys.
    fn take_key_scratch(&self) -> Vec<CellWord>;
    /// Share-scaled retention ceilings for scratch buffers and returned fill columns.
    fn budgets(&self) -> RoomBudgets;
    /// Start measuring the selected worker operation.
    fn enter(&self, point: StorePoint) -> Self::Start;
    /// Close a lookup span with its result count.
    fn leave_matches(&self, start: Self::Start, matches: RowCount);
    /// Close a span with input and output cardinalities.
    fn leave_rows(&self, start: Self::Start, rows_in: RowCount, rows_out: RowCount);
    /// Stream matching row ordinals without constructing an identity array.
    fn find_in_piece<'a>(
        &'a self,
        block: &'a PieceBlock,
        column: ColumnNumber,
        key: CellWord,
    ) -> impl Iterator<Item = RowNumber> + 'a;
    /// Borrow the matching ordinals, building the postings on first use.
    fn rows_of_piece<'a>(
        &self,
        block: &'a PieceBlock,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a>;
}
