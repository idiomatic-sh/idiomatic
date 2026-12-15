//! Deliver partial reports to the current batch destination.

use super::interface::{RowWriterServicePort, Rows};
use super::types::{Missing, ReportScope, ReportText};
use instrumentation::Instruments;

/// Records partial reports without adding a clock to ordinary row delivery.
#[derive(Clone, Copy, Debug)]
pub(super) struct RowWriterService<'a, I> {
    /// Worker recording capability chosen at composition.
    instruments: &'a I,
}

impl<'a, I: Instruments> RowWriterService<'a, I> {
    /// Bind the worker's instruments for all batches it processes.
    pub(super) const fn new(instruments: &'a I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> RowWriterServicePort for RowWriterService<'_, I> {
    fn deliver<R>(
        &self,
        out: &mut impl Rows<R>,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    ) {
        self.instruments
            .measure(super::constants::PARTIAL.into(), || match scope {
                ReportScope::Project => out.partial(report, missing),
                ReportScope::File(file) => out.partial_at(file, report, missing),
            });
    }
}

impl ReportText<'static> {
    /// The parser encountered syntax errors.
    pub const SYNTAX_ERRORS: Self = super::types::wrap_report_text(super::constants::SYNTAX_ERRORS);
    /// The file could not be parsed.
    pub const UNPARSED: Self = super::types::wrap_report_text(super::constants::UNPARSED);
    /// A missing source location.
    pub const UNLOCATED: Self = super::types::wrap_report_text(super::constants::UNLOCATED);
}
