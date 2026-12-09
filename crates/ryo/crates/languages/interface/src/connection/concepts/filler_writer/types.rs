//! Storage types for column-buffered catalog fills.

use crate::connection::types::{FactAnswer, PartialRows};
use core::marker::PhantomData;
use instrumentation::CountAmount;
use ryo_relations::{CatalogMembership, RelationsItem, Rows};
use ryo_table::CellWord;

/// Statically monomorphized fill callback avoiding `dyn Rows` indirect calls per row.
pub(crate) trait FillRunner<R: RelationsItem>
where
    CatalogMembership: From<[R; 0]>,
{
    /// Drives the fill directly against a concrete `Rows<R::Row>` sink.
    fn call(self, rows: &mut impl Rows<R::Row>) -> crate::connection::types::Fill;
}

/// Result of completing one column-buffered relation fill.
pub(crate) struct FillResult {
    /// Answer returned to the engine.
    pub answer: FactAnswer,
    /// Number of rows written into the sink.
    pub rows: CountAmount,
}

/// Whether partial-fill evidence has already been recorded for the active fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PartialState {
    /// No partial evidence has been recorded yet.
    Empty,
    /// The first partial evidence is already recorded.
    Recorded,
}

/// Monomorphized column-by-column `Rows` sink with zero indirect calls per row.
pub(crate) struct FillerWriter<'o, R, P>
where
    P: FnMut(&[CellWord]),
{
    /// Static monomorphized row push closure writing directly into column spares.
    push: &'o mut P,
    /// First partial evidence recorded by either `partial` or `partial_at`.
    partial: &'o mut Option<PartialRows>,
    /// Catalog relation item being filled.
    relation: PhantomData<fn() -> R>,
}

/// Constructs a `FillerWriter` borrowing the static row pusher and partial slot.
pub(super) const fn create_writer<'o, R, P>(
    push: &'o mut P,
    partial: &'o mut Option<PartialRows>,
) -> FillerWriter<'o, R, P>
where
    P: FnMut(&[CellWord]),
{
    FillerWriter {
        push,
        partial,
        relation: PhantomData,
    }
}

/// Appends one encoded row slice via `writer`'s static monomorphized pusher.
#[inline]
pub(super) fn push_words<R, P>(writer: &mut FillerWriter<'_, R, P>, words: &[CellWord])
where
    P: FnMut(&[CellWord]),
{
    (writer.push)(words);
}

/// Reports whether partial-fill evidence has already been recorded on `writer`.
#[inline]
pub(super) const fn partial_state<R, P>(writer: &FillerWriter<'_, R, P>) -> PartialState
where
    P: FnMut(&[CellWord]),
{
    match writer.partial {
        Some(_) => PartialState::Recorded,
        None => PartialState::Empty,
    }
}

/// Records the first partial-fill evidence observed on `writer`.
pub(super) fn record_partial<R, P>(writer: &mut FillerWriter<'_, R, P>, evidence: PartialRows)
where
    P: FnMut(&[CellWord]),
{
    if writer.partial.is_none() {
        *writer.partial = Some(evidence);
    }
}
