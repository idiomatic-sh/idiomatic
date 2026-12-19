//! Requests and receipts exchanged with the project table provider.
use crate::scan::types::{FileLanguage, PartialRead};
use ryo_language::author::types::{Bytes, SourcePath};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::Count;
/// Whether a stored project part can decide a pre-screen witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WitnessAvailability {
    /// All rows are available, including a known empty part.
    Known,
    /// Part needs the later visit; discard any tentative rows.
    Unavailable,
}

/// Outcome of consulting one selected project layout during a file visit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectFileRead {
    /// Partial reads attributed to this layout.
    pub partial: Vec<PartialRead>,
    /// One for an actual successful in-visit layout read; zero for a slice-only read.
    pub visit_projects: Count,
}

/// Borrowed per-file inputs passed to [`super::interface::FileTablesServicePort::file_tables`].
#[derive(Debug)]
pub struct FileTablesRequest<'a> {
    /// File identifier within the current run.
    pub file: FileId,
    /// Relative source path for the file.
    pub path: SourcePath<'a>,
    /// Per-file project notes extracted during the walk (or empty).
    pub notes: &'a Bytes,
    /// Claimed or unclaimed language status for this file.
    pub language: FileLanguage,
    /// Ordered list of layout relations to fill.
    pub wanted: &'a [Relation],
    /// Worker symbol dictionary for interning filled text cells.
    pub words: &'a mut Dictionary,
}
