//! Words and numeric limits used by `row_writer`.

/// A missing source location.
pub(super) const UNLOCATED: &str = "unlocated";

/// Delivery of one partial report to the worker's destination.
pub(super) const PARTIAL: &str = "relations.row_writer.partial";
/// The file could not be parsed.
pub(super) const UNPARSED: &str = "the file could not be parsed";
/// The parser encountered syntax errors.
pub(super) const SYNTAX_ERRORS: &str = "the file has syntax errors";
