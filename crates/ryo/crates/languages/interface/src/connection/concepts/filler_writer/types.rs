//! Storage types for column-buffered catalog fills.

use crate::connection::types::{FactAnswer, PartialRows};
use core::marker::PhantomData;
use instrumentation::CountAmount;
use ryo_table::CellWord;

/// Result of completing one column-buffered relation fill.
pub(crate) struct FillResult {
    /// Answer returned to the engine.
    pub answer: FactAnswer,
    /// Number of rows written into the sink.
    pub rows: CountAmount,
}

/// Column-by-column `Rows` sink forwarding row words into a fill closure.
pub(crate) struct FillerWriter<'o, R> {
    /// Row callback appending cells into lazily taken store column spares.
    push: &'o mut (dyn FnMut(&[CellWord]) + 'o),
    /// First partial evidence recorded by either `partial` or `partial_at`.
    partial: &'o mut Option<PartialRows>,
    /// Catalog relation item being filled.
    relation: PhantomData<fn() -> R>,
}

/// Constructs a `FillerWriter` borrowing the row push callback and partial slot.
pub(super) fn create_writer<'o, R>(
    push: &'o mut (dyn FnMut(&[CellWord]) + 'o),
    partial: &'o mut Option<PartialRows>,
) -> FillerWriter<'o, R> {
    FillerWriter {
        push,
        partial,
        relation: PhantomData,
    }
}

/// Forwards one encoded row slice through `writer`'s push callback.
pub(super) fn push_words<R>(writer: &mut FillerWriter<'_, R>, words: &[CellWord]) {
    (writer.push)(words);
}

/// Records the first partial-fill evidence observed on `writer`.
pub(super) fn record_partial<R>(writer: &mut FillerWriter<'_, R>, evidence: PartialRows) {
    if writer.partial.is_none() {
        *writer.partial = Some(evidence);
    }
}
