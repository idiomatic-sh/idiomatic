//! `WorkerReader`, `WorkerPieces` and raw untranslated `RawFillReader`.

use crate::tables::concepts::population::types::{PieceSelection, Population};
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;

use crate::tables::concepts::worker_room::types::PieceBlock;
use crate::tables::concepts::worker_table::types::{FilledInner, WorkerTableInner};
use ryo_table::table::types::Count;
use std::marker::PhantomData;

/// Borrowed backing read by a `WorkerReader`.
pub(crate) enum ReaderSource<'t, C: WorkerTableServicePort> {
    /// Whole table handle (computed, filled, or population).
    Table(&'t WorkerTableInner<C>),
    /// One piece borrowed from a `Population` during `WorkerTablesServicePort::pieces`.
    Piece {
        /// Shared packed piece block.
        block: &'t PieceBlock,
        /// Worker room service resolving lazy piece postings.
        rooms: &'t C::Rooms,
        /// Phantom borrow tying the reader to the store's pool type.
        _pool: PhantomData<&'t C>,
    },
    /// Empty released table handle.
    Empty,
}

impl<C: WorkerTableServicePort> Clone for ReaderSource<'_, C> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: WorkerTableServicePort> Copy for ReaderSource<'_, C> {}

/// A `Copy` reader over one table or piece (pointers only, no destructor).
pub(crate) struct WorkerReader<'t, C: WorkerTableServicePort>(pub(super) ReaderSource<'t, C>);

impl<C: WorkerTableServicePort> Clone for WorkerReader<'_, C> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: WorkerTableServicePort> Copy for WorkerReader<'_, C> {}

/// Iterator state for `WorkerPieces`.
pub(crate) enum PiecesCursor<'t, C: WorkerTableServicePort> {
    /// Selected pieces from a `Population`.
    Population {
        /// Population owning the ordered piece blocks.
        population: &'t Population,
        /// Subset of pieces selected for the probed key.
        selection: PieceSelection<'t>,
        /// Next offset within `selection`.
        index: Count,
        /// Worker room service resolving lazy piece postings.
        rooms: &'t C::Rooms,
        /// Phantom borrow tying the iterator to the store's pool type.
        _pool: PhantomData<&'t C>,
    },
    /// Non-population table yielded as its own single piece.
    Single(Option<ReaderSource<'t, C>>),
}

/// Iterator over the pieces of a table a key can inhabit, each a `WorkerReader` read in place.
pub(crate) struct WorkerPieces<'t, C: WorkerTableServicePort>(pub(super) PiecesCursor<'t, C>);

/// Raw untranslated `Copy` reader returned by `WorkerTablesServicePort::raw` for validated fill extent checks.
#[derive(Debug)]
pub(crate) struct RawFillReader<'t, L> {
    /// Shared validated language fill read without translation.
    pub(super) filled: &'t FilledInner,
    /// The chosen column reader family.
    pub(super) columns: PhantomData<L>,
}

impl<L> Clone for RawFillReader<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<L> Copy for RawFillReader<'_, L> {}
impl<'t, L> From<&'t FilledInner> for RawFillReader<'t, L> {
    fn from(filled: &'t FilledInner) -> Self {
        Self {
            filled,
            columns: PhantomData,
        }
    }
}
