//! Public failure contract for unified single-language and multi-language query execution.

use super::types::CompileErrorDetail;

/// Failure emitted by query compilation, validation, and execution resources.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The caller submitted an empty file batch.
    #[error("query batch must contain at least one source file")]
    EmptyFiles,
    /// A file entry in the batch had a blank path or blank disk root.
    #[error("batch source file path must not be blank")]
    BlankPath,
    /// A disk file entry contained an absolute path, NUL byte, or parent-directory traversal.
    #[error("batch disk file path must be a safe repository-relative path")]
    InvalidPath,
    /// Two entries in the batch declared the same file path identity.
    #[error("duplicate file path supplied to cross-file evaluation")]
    DuplicateFilePath,
    /// A rule list, rule identifier, or language registration failed validation.
    #[error("invalid query specification")]
    InvalidSpec,
    /// Query planning, language resolution, capability validation, or physical compilation rejected the query.
    #[error("query compilation failed: {0}")]
    Compile(CompileErrorDetail),
    /// Reading a batch file from disk failed.
    #[error("batch file I/O failed")]
    Io,
    /// Warm cache loading, payload validation, or atomic persistence failed.
    #[error("warm cache failed")]
    Cache,
    /// Parsing, matching, cross-file evaluation, or worker execution failed.
    #[error("query evaluation failed")]
    Evaluation,
}
