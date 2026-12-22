//! Walk and project failure types.

use crate::author::types::ToolMessage;

/// Why a file walk failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WalkError {
    /// The worker's vocabulary or configuration differs from the checked language.
    #[error("the worker does not match the registered language")]
    WorkerMismatch,
    /// The parser diagnosed invalid syntax in this input.
    #[error("invalid source syntax")]
    Rejected,
    /// The parser library failed.
    #[error("the parser failed")]
    Library,
    /// The language does not read this file.
    #[error("the language does not read this file")]
    Unsupported,
}

/// Why a project read failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProjectError {
    /// Required repository context could not be established.
    #[error("project context: {}", reason.as_ref())]
    Context {
        /// The lookup failure retaining the path and cause.
        reason: ToolMessage,
    },
    /// A manifest failed to parse or a project tool failed.
    #[error("a manifest does not parse: {}", reason.as_ref())]
    Manifest {
        /// Explanation from the project tool.
        reason: ToolMessage,
    },
    /// The language does not read one file's project relations alone.
    #[error("the language does not read a file's project relations alone")]
    Unsupported,
}
