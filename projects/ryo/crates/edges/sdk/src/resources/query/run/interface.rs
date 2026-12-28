//! Public SDK contracts for single-file, streaming, parallel/cached, and multi-file query execution.

use super::errors::RunError;
use super::multi_types::{CorpusFileMeta, MultiFileRunReport, MultiFileRunRequest};
use super::stream_types::{FileDelivery, LoadedSourceFile, StreamRunReport, StreamRunRequest};
use super::types::{BatchPath, FileIndex, MatchHit, RunReport, RunRequest};

/// On-demand per-file loader invoked by streaming workers inside the engine's in-flight byte budget.
pub trait FileLoaderPort: Send + Sync {
    /// Load raw source bytes and file-context metadata for `(index, path)`.
    ///
    /// # Errors
    /// Return [`RunError::LoaderFailed`] to abort batch execution cleanly.
    fn load_file(&self, index: FileIndex, path: &BatchPath) -> Result<LoadedSourceFile, RunError>;
}

/// Thread-safe per-file streaming findings sink receiving bounded mid-file chunks and completed files.
pub trait QuerySinkPort: Send + Sync {
    /// Consume one bounded mid-file chunk of finalized hits for `file_index` before file completion.
    ///
    /// # Errors
    /// Return [`RunError::SinkFailed`] to abort batch execution cleanly.
    fn on_file_chunk(&self, file_index: FileIndex, hits: &[MatchHit]) -> Result<(), RunError>;

    /// Consume one completed file's acceptance, remaining tail hits, diagnostics, and per-file counters.
    ///
    /// # Errors
    /// Return [`RunError::SinkFailed`] to abort batch execution cleanly.
    fn on_file(&self, delivery: FileDelivery) -> Result<(), RunError>;
}

/// Execute a batch of source files through the SDK boundary.
pub trait RunEntryServicePort {
    /// Check `request` at the edge schema boundary and delegate to the injected query workflow.
    ///
    /// # Errors
    /// Returns [`RunError`] when the input batch is empty, any path is blank, or the query workflow fails.
    fn run(&self, request: RunRequest) -> Result<RunReport, RunError>;
}

/// Execute a batch of source files streaming per-file findings immediately into a caller sink.
pub trait StreamRunEntryServicePort: RunEntryServicePort {
    /// Validate `request` at the edge boundary and stream every file's outcome through `sink`
    /// with LPT work-stealing, 96 MiB in-flight byte budgeting, and lazy `pread` warm caching.
    ///
    /// # Errors
    /// Returns [`RunError`] when the batch is empty, any path is blank, or loading/execution/sink fails.
    fn run_stream<L, S>(
        &self,
        request: StreamRunRequest,
        loader: &L,
        sink: &S,
    ) -> Result<StreamRunReport, RunError>
    where
        L: FileLoaderPort,
        S: QuerySinkPort;
}

/// Execute a 2-stage multi-file query (Stage-1 extract + Stage-2 comparison) through the SDK boundary.
pub trait MultiFileRunEntryServicePort {
    /// Validate `request` at the edge schema boundary and execute Stage-1 + Stage-2 comparison.
    ///
    /// # Errors
    /// Returns [`RunError`] when the input request or hosted tables fail validation or execution fails.
    fn run_multi(&self, request: MultiFileRunRequest) -> Result<MultiFileRunReport, RunError>;

    /// Validate `request` and `additional_files` (other-language corpus entries exposed in the
    /// built-in `files` table) and execute Stage-1 + Stage-2 comparison.
    ///
    /// # Errors
    /// Returns [`RunError`] when validation, duplicate-path checks, or execution fails.
    fn run_multi_with_corpus(
        &self,
        request: MultiFileRunRequest,
        additional_files: Vec<CorpusFileMeta>,
    ) -> Result<MultiFileRunReport, RunError>;
}
