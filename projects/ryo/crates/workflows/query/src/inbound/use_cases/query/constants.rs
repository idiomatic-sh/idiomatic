//! Instrumentation point literals, count labels, and built-in `files` relation identifiers.

/// Instrumentation point measured around batch query execution (`query` and `query_stream`).
pub(crate) const QUERY_RUN_POINT: &str = "query.run";
/// Instrumentation point measured around query pack compilation (`compile` and `compile_multi`).
pub(crate) const QUERY_COMPILE_POINT: &str = "query.compile";
/// Instrumentation point measured around 2-stage multi-file query execution (`query_multi`).
pub(crate) const QUERY_MULTI_POINT: &str = "query.multi";
/// Count name recording submitted file inputs.
pub(crate) const COUNT_ROWS_IN: &str = "rows_in";
/// Count name recording emitted output entries.
pub(crate) const COUNT_ROWS_OUT: &str = "rows_out";
/// Count name recording live-evaluated files.
pub(crate) const COUNT_FILES_EXECUTED: &str = "files_executed";
/// Count name recording warm-cache replayed files.
pub(crate) const COUNT_FILES_FROM_CACHE: &str = "files_from_cache";
/// Count name recording parser-rejected files.
pub(crate) const COUNT_FILES_REJECTED: &str = "files_rejected";
/// Reserved name of the built-in corpus `files` relation visible to Stage-2 `compare` clauses.
pub(crate) const BUILTIN_FILES_RELATION: &str = "files";
/// Column name storing repository-relative paths in the built-in `files` relation.
pub(crate) const FILES_COL_PATH: &str = "path";
/// Column name storing logical line counts in the built-in `files` relation.
pub(crate) const FILES_COL_LINES: &str = "lines";
/// Column name storing exact source byte lengths in the built-in `files` relation.
pub(crate) const FILES_COL_BYTES: &str = "bytes";
/// Maximum hits delivered in one mid-file streaming chunk before spilling or flushing.
pub(crate) const STREAM_CHUNK_HITS: usize = 8192_usize;
/// Empty module path used for in-memory Stage-1 evaluations.
pub(crate) const EMPTY_MODULE_TEXT: &str = "";
