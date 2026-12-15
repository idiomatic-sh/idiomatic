//! `Row_writer` data and conversions.
use crate::cells::types::FileId;

/// Borrowed spelling supplied by a row writer.
pub(super) type ReportSpelling<'a> = &'a str;

/// What a parser or a reader says about a file, borrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportText<'a>(&'a str);

impl<'a> From<&'a str> for ReportText<'a> {
    fn from(value: &'a str) -> Self {
        Self(value)
    }
}
impl<'a> From<ReportText<'a>> for &'a str {
    fn from(value: ReportText<'a>) -> Self {
        value.0
    }
}

/// Which rows of a relation are missing from a file that is read in part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Missing {
    /// Any row could be.
    Any,
    /// Only rows whose `kind` is this one could be: a question about the rows of another kind is not affected.
    Kind(RowKind),
}

/// The kind a row of a relation says it is, in the relation's own column of kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowKind(&'static str);

impl From<&'static str> for RowKind {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}
impl From<RowKind> for &'static str {
    fn from(value: RowKind) -> Self {
        value.0
    }
}
/// Attach the checked report text representation.
pub(super) const fn wrap_report_text(value: ReportSpelling<'_>) -> ReportText<'_> {
    ReportText(value)
}

/// Origin of a partial report in a typed batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportScope {
    /// Applies to the entire project.
    Project,
    /// Applies to one file.
    File(FileId),
}

/// A scoped report ready to send to the relation's destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartialReport<'a> {
    /// All project rows of the specified kind are affected.
    Project(ReportText<'a>, Missing),
    /// Only the named file's rows are affected.
    File(FileId, ReportText<'a>, Missing),
}
