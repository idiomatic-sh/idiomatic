//! Buffered rows and partial reports for per-file and whole-project reads.

use super::schema::{ProjectRow, ProjectRun};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::types::FillerSentence;
use ryo_relations::{catalog::types::Relation, cells::types::FileId, row_writer::types::Missing};

/// One buffered row, uninterrupted relation run, or partial report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ProjectEntry {
    /// A typed relation row.
    Row(ProjectRow),
    /// Two or more consecutive rows belonging to the same relation.
    Run(ProjectRun),
    /// A file-unqualified partial report.
    Partial {
        /// Relation reported partial.
        relation: Relation,
        /// Explanatory sentence.
        cause: FillerSentence,
        /// Missing row scope.
        missing: Missing,
    },
    /// A file-qualified partial report.
    PartialAt {
        /// Relation reported partial.
        relation: Relation,
        /// Explicit file identifier.
        file: FileId,
        /// Explanatory sentence.
        cause: FillerSentence,
        /// Missing row scope.
        missing: Missing,
    },
}

/// Batch of project rows and partial reports in original emission order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectFileRows {
    /// Buffered rows and partial reports in emission order.
    pub(super) entries: Vec<ProjectEntry>,
}

impl ProjectFileRows {
    /// Create an empty project row batch.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

/// Co-mutated symbol table and project row batch passed to project readers.
#[derive(Debug)]
pub struct ProjectOutput<'a> {
    /// Per-run symbol table for project spellings.
    pub symbols: &'a mut Symbols,
    /// Destination row batch receiving emitted project rows and partial reports.
    pub rows: &'a mut ProjectFileRows,
}

/// A completed transfer from a drained batch to its typed destination.
#[derive(Clone, Copy, Debug)]
pub struct Delivery;
