//! File walk failure types.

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
