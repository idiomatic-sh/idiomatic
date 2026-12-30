//! Public SDK contracts for compiling and executing single-file, streaming, and multi-file queries.

use super::errors::RunError;
use super::types::{
    BatchPath, BuiltMultiQueryPackSpec, BuiltQueryPackSpec, CompiledMultiFileQuery, CompiledQuery,
    FileDelivery, FileIndex, LoadedSourceFile, MultiFilePackSpec, MultiFileRunReport,
    MultiFileRunRequest, QueryPackSpec, RunReport, RunRequest, SdkHitChunk, StreamRunReport,
    StreamRunRequest,
};

/// On-demand per-file loader invoked by streaming workers inside the engine's in-flight byte budget.
pub trait FileLoaderServicePort: Send + Sync {
    /// Load raw source bytes and file-context metadata for `(index, path)`.
    ///
    /// # Errors
    /// Return [`RunError::LoaderFailed`] to abort batch execution cleanly.
    fn load_file(&self, index: FileIndex, path: &BatchPath) -> Result<LoadedSourceFile, RunError>;
}

/// Thread-safe per-file streaming findings sink receiving bounded mid-file chunks and completed files.
pub trait QuerySinkServicePort: Send + Sync {
    /// Consume one bounded mid-file chunk of finalized hits for `file_index` before file completion.
    ///
    /// # Errors
    /// Return [`RunError::SinkFailed`] to abort batch execution cleanly.
    fn on_file_chunk(&self, file_index: FileIndex, hits: SdkHitChunk<'_>) -> Result<(), RunError>;

    /// Consume one completed file's acceptance, remaining tail hits, diagnostics, and per-file counters.
    ///
    /// # Errors
    /// Return [`RunError::SinkFailed`] to abort batch execution cleanly.
    fn on_file(&self, delivery: FileDelivery) -> Result<(), RunError>;
}

/// Execute single-file, streaming, and 2-stage multi-file queries through the SDK boundary.
pub trait RunEntryServicePort {
    /// On-demand streaming file loader handle injected at SDK construction.
    type Loader: FileLoaderServicePort;
    /// Streaming per-file findings sink handle injected at SDK construction.
    type Sink: QuerySinkServicePort;

    /// Validate and compile a Stage-1 rule pack against the bound language provider.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] or [`RunError::Compile`] on malformed rules or plans.
    fn compile(&self, spec: QueryPackSpec) -> Result<CompiledQuery, RunError>;

    /// Validate, verify, and compile typed Stage-1 queries against the bound language provider.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] or [`RunError::Compile`] on invalid specs or builder faults.
    fn compile_queries(&self, spec: BuiltQueryPackSpec) -> Result<CompiledQuery, RunError>;

    /// Validate and compile a 2-stage multi-file rule pack against the bound language provider.
    ///
    /// # Errors
    /// Returns [`RunError`] on invalid specs, schema collisions, planning, or compilation errors.
    fn compile_multi(&self, spec: MultiFilePackSpec) -> Result<CompiledMultiFileQuery, RunError>;

    /// Validate, verify, and compile typed 2-stage multi-file queries against the bound provider.
    ///
    /// # Errors
    /// Returns [`RunError`] on invalid specs, schema collisions, builder faults, or compilation errors.
    fn compile_multi_queries(
        &self,
        spec: BuiltMultiQueryPackSpec,
    ) -> Result<CompiledMultiFileQuery, RunError>;

    /// Check `request` at the edge schema boundary and evaluate an in-memory source file batch.
    ///
    /// # Errors
    /// Returns [`RunError`] when the input batch is empty, any path is blank, or execution fails.
    fn run(&self, request: RunRequest) -> Result<RunReport, RunError>;

    /// Validate `request` at the edge boundary and stream every file's outcome through `Sink`.
    ///
    /// # Errors
    /// Returns [`RunError`] when the batch is empty, any path is blank, or loading/execution/sink fails.
    fn run_stream(&self, request: StreamRunRequest) -> Result<StreamRunReport, RunError>;

    /// Validate `request` at the edge boundary and execute Stage-1 + Stage-2 comparison.
    ///
    /// # Errors
    /// Returns [`RunError`] when validation, hosted table checks, or Stage-1/Stage-2 execution fails.
    fn run_multi(&self, request: MultiFileRunRequest) -> Result<MultiFileRunReport, RunError>;
}
