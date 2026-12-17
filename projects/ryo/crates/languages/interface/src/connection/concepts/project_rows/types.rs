//! Buffered rows and partial reports for per-file and whole-project reads.

use crate::connection::types::FillerSentence;
use ryo_relations::{catalog::types::Relation, cells::types::FileId, row_writer::types::Missing};

/// Defines the tagged row enum across all admitted catalog relations.
macro_rules! project_row_enum {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        /// One typed row emitted by a project reader.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum ProjectRow {
            $( $(
                #[doc = stringify!($module)]
                $variant(::ryo_relations::catalog::schema::$row),
            )* )*
        }

        /// A contiguous sequence from a single relation, stored at the row's own width.
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub(super) enum ProjectRun {
            $( $(
                #[doc = stringify!($module)]
                $variant(Vec<::ryo_relations::catalog::schema::$row>),
            )* )*
        }
    };
}

ryo_relations::each_relation!(project_row_enum);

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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectFileRows {
    /// Buffered rows and partial reports in emission order.
    pub(super) entries: Vec<ProjectEntry>,
}

/// A completed transfer from a drained batch to its typed destination.
#[derive(Clone, Copy, Debug)]
pub struct Delivery;
