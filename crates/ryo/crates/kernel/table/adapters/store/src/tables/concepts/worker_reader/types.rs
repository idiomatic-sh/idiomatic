//! `WorkerReader`, `WorkerPieces` and raw untranslated `RawFillReader`.

use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::population::types::{PieceSelection, Population};
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::PieceBlock;
use crate::tables::concepts::worker_table::types::{FilledInner, WorkerTableInner};
use instrumentation::Instruments;
use ryo_table::Count;
use std::marker::PhantomData;

/// Borrowed backing read by a `WorkerReader`.
#[derive(Debug)]
pub(crate) enum ReaderSource<'t, P: ColumnPool, I> {
    /// Whole table handle (computed, filled, or population).
    Table(&'t WorkerTableInner<P, I>),
    /// One piece borrowed from a `Population` during `Tables::pieces`.
    Piece {
        /// Shared packed piece block.
        block: &'t PieceBlock,
        /// Worker room service resolving lazy piece postings.
        rooms: &'t RoomService<I>,
        /// Phantom borrow tying the reader to the store's pool type.
        _pool: PhantomData<&'t P>,
    },
    /// Empty released table handle.
    Empty,
}

impl<P: ColumnPool, I> Clone for ReaderSource<'_, P, I> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<P: ColumnPool, I> Copy for ReaderSource<'_, P, I> {}

/// A `Copy` reader over one table or piece (pointers only, no destructor).
#[derive(Debug)]
pub struct WorkerReader<'t, P: ColumnPool, I> {
    /// Borrowed backing table or piece.
    source: ReaderSource<'t, P, I>,
}

impl<'t, P: ColumnPool, I> WorkerReader<'t, P, I> {
    /// Wraps a borrowed `ReaderSource` in a `WorkerReader`.
    #[inline]
    #[must_use = "discarding the reader drops the table view"]
    pub(crate) const fn from_source(source: ReaderSource<'t, P, I>) -> Self {
        Self { source }
    }

    /// Returns the underlying `ReaderSource`.
    #[inline]
    #[must_use = "discarding the source drops the reader backing"]
    pub(crate) const fn source(&self) -> ReaderSource<'t, P, I> {
        self.source
    }
}

#[expect(
    clippy::expl_impl_clone_on_copy,
    reason = "api.txt requires hand-written Clone bounded on I: Instruments (not deriving I: Clone)"
)]
impl<P: ColumnPool, I: Instruments> Clone for WorkerReader<'_, P, I> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<P: ColumnPool, I: Instruments> Copy for WorkerReader<'_, P, I> {}

/// Iterator state for `WorkerPieces`.
#[derive(Debug)]
pub(crate) enum PiecesCursor<'t, P: ColumnPool, I> {
    /// Selected pieces from a `Population`.
    Population {
        /// Population owning the ordered piece blocks.
        population: &'t Population,
        /// Subset of pieces selected for the probed key.
        selection: PieceSelection<'t>,
        /// Next offset within `selection`.
        index: Count,
        /// Worker room service resolving lazy piece postings.
        rooms: &'t RoomService<I>,
        /// Phantom borrow tying the iterator to the store's pool type.
        _pool: PhantomData<&'t P>,
    },
    /// Non-population table yielded as its own single piece.
    Single(Option<WorkerReader<'t, P, I>>),
}

/// Iterator over the pieces of a table a key can inhabit, each a `WorkerReader` read in place.
#[derive(Debug)]
pub struct WorkerPieces<'t, P: ColumnPool, I> {
    /// Active piece-iteration cursor state.
    cursor: PiecesCursor<'t, P, I>,
}

impl<'t, P: ColumnPool, I> WorkerPieces<'t, P, I> {
    /// Wraps a `PiecesCursor` in a `WorkerPieces` iterator.
    #[must_use = "discarding the piece iterator skips all matching pieces"]
    pub(crate) const fn from_cursor(cursor: PiecesCursor<'t, P, I>) -> Self {
        Self { cursor }
    }

    /// Borrows the underlying iterator cursor mutably.
    pub(crate) fn cursor_mut(&mut self) -> &mut PiecesCursor<'t, P, I> {
        &mut self.cursor
    }
}

/// Raw untranslated `Copy` reader returned by `Tables::raw` for validated fill extent checks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawFillReader<'t> {
    /// Shared validated language fill read without translation.
    pub filled: &'t FilledInner,
}
