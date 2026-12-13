//! Forward encoded rows and record delivery of partial reports.

use super::types::{Missing, ReportScope, ReportText, RowKind};
use crate::catalog::types::Relation;
use crate::cells::interface::EncodedRows;
use instrumentation::Instruments;

/// Constructs a row kind from UTF-8 bytes.
///
/// # Panics
///
/// Invalid UTF-8 cannot name a catalog entry.
#[must_use = "use the decoded catalog spelling"]
pub const fn row_kind_literal<const N: usize>(
    bytes: &'static super::types::RowKindBytes<N>,
) -> RowKind {
    super::types::wrap_row_kind(crate::catalog::service::checked_spelling(bytes))
}

/// Borrow the destination for one batch. Ordinary rows pass through without a clock.
pub(crate) struct ReportWriter<'a, W, I> {
    /// Destination for both words and diagnostics in their original order.
    out: &'a mut W,
    /// Instruments borrowed from the batch projector.
    instruments: &'a I,
}

impl<'a, W: EncodedRows, I: Instruments> ReportWriter<'a, W, I> {
    /// Bind the batch destination and the worker's measurement capability.
    pub(crate) const fn new(out: &'a mut W, instruments: &'a I) -> Self {
        Self { out, instruments }
    }
}

impl<W: EncodedRows, I: Instruments> EncodedRows for ReportWriter<'_, W, I> {
    #[inline]
    fn words(&mut self, relation: Relation, words: &[ryo_table::CellWord]) {
        self.out.words(relation, words);
    }

    fn report(
        &mut self,
        relation: Relation,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    ) {
        self.instruments
            .measure(super::constants::PARTIAL.into(), || {
                self.out.report(relation, scope, report, missing);
            });
    }
}
