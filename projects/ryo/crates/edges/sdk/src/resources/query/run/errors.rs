//! Public failure types for the `query run` SDK entry.

use ryo_query::inbound::use_cases::query::errors::QueryError;

/// Failure emitted by the SDK `query run` entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    /// The caller submitted an empty file batch.
    #[error("query batch must contain at least one source file")]
    EmptyFiles,
    /// A file entry in the batch had a blank path.
    #[error("batch source file path must not be blank")]
    BlankPath,
    /// The underlying query workflow failed during execution.
    #[error("query workflow failed: {0}")]
    Workflow(#[from] QueryError),
}
