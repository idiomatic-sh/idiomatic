//! Deliver partial reports to the current batch destination.

use super::interface::RowWriterServicePort;
use super::types::{Missing, PartialReport, ReportScope, ReportText};
use instrumentation::Instruments;

/// Records partial reports without adding a clock to ordinary row delivery.
#[derive(Clone, Copy, Debug)]
pub(super) struct RowWriterService<I> {
    /// Worker recording capability chosen at composition.
    instruments: I,
}

impl<I: Instruments> RowWriterService<I> {
    /// Bind the worker's instruments for all batches it processes.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> RowWriterServicePort for RowWriterService<I> {
    fn deliver<'a>(
        &self,
        scope: ReportScope,
        report: ReportText<'a>,
        missing: Missing,
    ) -> PartialReport<'a> {
        self.instruments
            .measure(super::constants::PARTIAL.into(), || match scope {
                ReportScope::Project => PartialReport::Project(report, missing),
                ReportScope::File(file) => PartialReport::File(file, report, missing),
            })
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
