//! `WorkerReader`, `WorkerPieces` and raw untranslated `RawFillReader`.

use crate::tables::concepts::population::types::{PieceSelection, Population};
use crate::tables::concepts::worker_table::interface::FillColumns;

use crate::tables::concepts::worker_room::types::PieceBlock;
use crate::tables::concepts::worker_table::types::{FilledInner, WorkerTableInner};
use ryo_table::Count;

/// Borrowed backing read by a `WorkerReader`.
#[derive(Debug)]
pub(crate) enum ReaderSource<'t, C: FillColumns> {
    /// Whole table handle (computed, filled, or population).
    Table(&'t WorkerTableInner<C>),
    /// One piece borrowed from a `Population` during `Tables::pieces`.
    Piece {
        /// Shared packed piece block.
        block: &'t PieceBlock,
        /// Worker room service resolving lazy piece postings.
        worker: &'t C,
    },
    /// Empty released table handle.
    Empty,
}

impl<C: FillColumns> Clone for ReaderSource<'_, C> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: FillColumns> Copy for ReaderSource<'_, C> {}

/// A `Copy` reader over one table or piece (pointers only, no destructor).
#[derive(Debug)]
pub struct WorkerReader<'t, C: FillColumns>(pub(super) ReaderSource<'t, C>);

impl<C: FillColumns> Clone for WorkerReader<'_, C> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: FillColumns> Copy for WorkerReader<'_, C> {}

/// Iterator state for `WorkerPieces`.
#[derive(Debug)]
pub(crate) enum PiecesCursor<'t, C: FillColumns> {
    /// Selected pieces from a `Population`.
    Population {
        /// Population owning the ordered piece blocks.
        population: &'t Population,
        /// Subset of pieces selected for the probed key.
        selection: PieceSelection<'t>,
        /// Next offset within `selection`.
        index: Count,
        /// Worker room service resolving lazy piece postings.
        worker: &'t C,
    },
    /// Non-population table yielded as its own single piece.
    Single(Option<WorkerReader<'t, C>>),
}

/// Iterator over the pieces of a table a key can inhabit, each a `WorkerReader` read in place.
#[derive(Debug)]
pub struct WorkerPieces<'t, C: FillColumns>(pub(super) PiecesCursor<'t, C>);

/// Raw untranslated `Copy` reader returned by `Tables::raw` for validated fill extent checks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawFillReader<'t> {
    /// Shared validated language fill read without translation.
    pub filled: &'t FilledInner,
}
