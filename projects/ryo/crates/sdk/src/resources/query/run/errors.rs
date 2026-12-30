//! Public SDK-owned failure contract for single-file, streaming, parallel/cached, and multi-file query runs.

/// Failure emitted by SDK query compilation, validation, and execution resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    /// The caller submitted an empty file batch (or an empty multi-file request with no hosted tables).
    #[error("query batch must contain at least one source file")]
    EmptyFiles,
    /// A file entry in the batch had a blank path.
    #[error("batch source file path must not be blank")]
    BlankPath,
    /// A query specification, rule entry, parameter name, or provider configuration failed validation.
    #[error("invalid query specification")]
    InvalidSpec,
    /// RyoQL query planning, capability validation, or physical compilation rejected the query.
    #[error("query compilation failed")]
    Compile,
    /// A parser, tree, or policy walk failure aborted batch evaluation.
    #[error("source evaluation failed")]
    Walk,
    /// Warm cache loading, payload validation, or atomic persistence failed.
    #[error("warm cache failed")]
    Cache,
    /// An execution worker panicked while evaluating a source file.
    #[error("execution worker panicked")]
    WorkerPanicked,
    /// An extracted or hosted relation attempted to use the reserved built-in name `files`.
    #[error("relation name `files` is reserved for the built-in files table")]
    ReservedRelationName,
    /// Two extracted or hosted relations declared the same name.
    #[error("duplicate relation name supplied to multi-file comparison")]
    DuplicateRelationName,
    /// A hosted relation declared a blank/duplicate column name or mismatched row width.
    #[error("hosted relation schema or row width is invalid")]
    InvalidHostedRelation,
    /// A caller-supplied hosted table disagreed with expected schema, column order, cell type, nullability, or span bounds.
    #[error(
        "hosted relation schema, column order, cell type, nullability, or span bounds mismatch"
    )]
    HostedSchemaMismatch,
    /// Stage-2 comparison refused to run under `RejectedFilePolicy::FailComparison` because Stage 1 rejected files.
    #[error("Stage-2 comparison refused because one or more Stage-1 files were syntax-rejected")]
    IncompleteStageOne,
    /// Two entries in the multi-file request declared the same file path identity.
    #[error("duplicate file path supplied to multi-file comparison")]
    DuplicateFilePath,
    /// Stage-2 cross-file comparison evaluation failed.
    #[error("cross-file comparison failed")]
    Compare,
    /// Caller-supplied streaming file loader failed to read a batch file.
    #[error("streaming file loader failed")]
    LoaderFailed,
    /// Caller-supplied streaming findings sink rejected a delivered file outcome.
    #[error("streaming findings sink failed")]
    SinkFailed,
    /// A corpus, cache, or rule-ordinal count overflowed its encoding width.
    #[error("encoding count or rule ordinal overflowed")]
    EncodingOverflow,
    /// A compiled query was executed against an SDK entry bound to a different provider contract.
    #[error("compiled query provider contract does not match executing SDK entry")]
    ProviderContractMismatch,
}
