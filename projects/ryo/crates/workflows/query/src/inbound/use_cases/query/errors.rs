//! Failure types for batch structural query execution.

use ryo_language::connection::errors::WalkError;

/// Failure emitted when a batch query request is refused or encounters a non-syntax walk error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QueryError {
    /// The caller supplied an empty file batch.
    #[error("query batch must contain at least one source file")]
    EmptyFiles,
    /// A parser, tree, or policy failure aborted batch execution.
    #[error("batch walk failed: {0}")]
    Walk(#[from] WalkError),
}
