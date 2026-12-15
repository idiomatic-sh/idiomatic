//! Deliver partial reports to the current batch destination.

use super::interface::{RowWriterServicePort, RowsServicePort};
use super::types::{Missing, PartialReport, ReportScope, ReportText};
use crate::cells::types::FileId;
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
    type Writer<'a, Row, W>
        = BoundWriter<'a, I, W>
    where
        Self: 'a,
        W: RowsServicePort<Row> + 'a;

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

/// Tie a worker's report routing and a caller's typed destination together for one drain.
pub(super) struct BoundWriter<'a, I, W> {
    /// Report routing service selected by the worker.
    reports: &'a RowWriterService<I>,
    /// Typed receiver for ordinary rows and partial deliveries.
    out: &'a mut W,
}
impl<'a, I, W> From<(&'a RowWriterService<I>, &'a mut W)> for BoundWriter<'a, I, W> {
    fn from((reports, out): (&'a RowWriterService<I>, &'a mut W)) -> Self {
        Self { reports, out }
    }
}
impl<I: Instruments, W> BoundWriter<'_, I, W> {
    /// Preserve the original row type when dispatching a partial.
    fn route<Row>(&mut self, scope: ReportScope, report: ReportText<'_>, missing: Missing)
    where
        W: RowsServicePort<Row>,
    {
        match self.reports.deliver(scope, report, missing) {
            PartialReport::Project(text, rows) => self.out.partial(text, rows),
            PartialReport::File(file, text, rows) => self.out.partial_at(file, text, rows),
        }
    }
}
impl<I: Instruments, W: RowsServicePort<Row>, Row> RowsServicePort<Row> for BoundWriter<'_, I, W> {
    fn write(&mut self, row: Row) {
        self.out.write(row);
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.route::<Row>(ReportScope::Project, report, missing);
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.route::<Row>(ReportScope::File(file), report, missing);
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
