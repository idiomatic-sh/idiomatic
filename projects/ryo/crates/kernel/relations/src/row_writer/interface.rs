//! The `row_writer` contract.
use super::types::{PartialReport, ReportScope};
use crate::row_writer::types::{Missing, ReportText};

/// Deliver a partial report to the destination of the current batch.
pub trait RowWriterServicePort {
    /// Resolve the original diagnostic to its project or file destination.
    fn deliver<'a>(
        &self,
        scope: ReportScope,
        report: ReportText<'a>,
        missing: Missing,
    ) -> PartialReport<'a>;
}
