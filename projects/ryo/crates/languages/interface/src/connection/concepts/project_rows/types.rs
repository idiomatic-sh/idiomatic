//! Buffered rows and partial reports for `ProjectEngine::file_rows`.

use crate::connection::types::FillerSentence;
use ryo_relations::{FileId, Missing, Relation};

/// Defines the tagged row enum across all admitted catalog relations.
macro_rules! project_row_enum {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        /// One typed row emitted by a per-file project reader.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum ProjectRow {
            $( $(
                #[doc = stringify!($module)]
                $variant(::ryo_relations::$module::$row),
            )* )*
        }
    };
}

ryo_relations::each_relation!(project_row_enum);

/// One buffered emission event in original call order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ProjectEntry {
    /// A typed relation row.
    Row(ProjectRow),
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

/// Concrete sink passed through `ProjectEngine::file_rows` and drained on success.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectFileRows {
    /// Buffered rows and partial reports in emission order.
    pub(super) entries: Vec<ProjectEntry>,
}
