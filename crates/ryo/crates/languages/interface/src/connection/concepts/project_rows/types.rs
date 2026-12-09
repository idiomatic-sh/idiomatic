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

/// Internal entry buffer backing `ProjectFileRows`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ProjectFileRowsState {
    /// Buffered rows and partial reports in emission order.
    pub entries: Vec<ProjectEntry>,
}

/// Concrete sink passed through `ProjectEngine::file_rows` and drained on success.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectFileRows(ProjectFileRowsState);

impl From<ProjectFileRowsState> for ProjectFileRows {
    #[inline]
    fn from(state: ProjectFileRowsState) -> Self {
        Self(state)
    }
}

impl AsMut<ProjectFileRowsState> for ProjectFileRows {
    #[inline]
    fn as_mut(&mut self) -> &mut ProjectFileRowsState {
        &mut self.0
    }
}
