//! Words and numeric limits used by `row_writer`.

/// A missing source location.
pub const UNLOCATED: crate::row_writer::types::ReportText<'static> =
    super::types::wrap_report_text("unlocated");
