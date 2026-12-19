//! `WorkerReader`, `WorkerPieces` and raw untranslated `RawFillReader`.

use crate::tables::concepts::packed_population::types::{PieceSelection, Population};
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;

use crate::tables::concepts::worker_room::types::PieceBlock;
use crate::tables::concepts::worker_table::types::WorkerTableInner;
use ryo_table::table::types::Count;
use std::marker::PhantomData;

/// Borrowed inner table handle matching a worker table service's components.
type TableInnerRef<'t, C> = &'t WorkerTableInner<
    <C as WorkerTableServicePort>::Pool,
    <C as WorkerTableServicePort>::Rooms,
    <C as WorkerTableServicePort>::Indexes,
    <C as WorkerTableServicePort>::Columns,
    <C as WorkerTableServicePort>::Population,
>;

/// Borrowed backing read by a `WorkerReader`.
pub(crate) enum ReaderSource<'t, C: WorkerTableServicePort> {
    /// Whole table handle (computed, filled, or population).
    Table(TableInnerRef<'t, C>),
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
pub(crate) struct WorkerPieces<'t, C: WorkerTableServicePort, R>(
    pub(super) PiecesCursor<'t, C>,
    pub(super) PhantomData<R>,
);
