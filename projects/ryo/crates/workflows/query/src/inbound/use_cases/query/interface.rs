//! Public contracts for compiling and executing single-file, streaming, and multi-file queries.

use super::errors::QueryError;
use super::types::{
    BatchPath, CompileMultiRequest, CompilePackRequest, CompiledMultiPack, CompiledPack,
    FileDelivery, FileHitChunk, FileIndex, LoadedSourceFile, MultiFileReport, MultiFileRequest,
    QueryReport, QueryRequest, StreamQueryReport, StreamQueryRequest,
};

/// On-demand per-file loader invoked by streaming workers inside the engine's in-flight byte budget.
pub trait FileLoaderServicePort: Send + Sync {
    /// Load raw source bytes and file-context metadata for `(index, path)`.
    ///
    /// # Errors
    /// Return [`QueryError::LoaderFailed`] to abort batch execution cleanly.
    fn load_file(&self, index: FileIndex, path: &BatchPath)
    -> Result<LoadedSourceFile, QueryError>;
}

/// Thread-safe per-file streaming findings sink receiving bounded mid-file chunks and completed files.
pub trait QuerySinkServicePort: Send + Sync {
    /// Consume one bounded mid-file chunk of finalized hits for `file_index` before file completion.
    ///
    /// # Errors
    /// Return [`QueryError::SinkFailed`] to abort batch execution cleanly.
    fn on_file_chunk(
        &self,
        file_index: FileIndex,
        hits: FileHitChunk<'_>,
    ) -> Result<(), QueryError>;

    /// Consume one completed file's acceptance, remaining tail hits, diagnostics, and per-file counters.
    ///
    /// # Errors
    /// Return [`QueryError::SinkFailed`] to abort batch execution cleanly.
    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError>;
}

/// Primary inbound contract compiling and executing single-file, streaming, and 2-stage queries.
pub trait QueryUseCase {
    /// On-demand streaming file loader handle injected at workflow composition.
    type Loader: FileLoaderServicePort;
    /// Streaming per-file findings sink handle injected at workflow composition.
    type Sink: QuerySinkServicePort;

    /// Compile a Stage-1 rule pack or pre-lowered match plans against the bound language provider.
    ///
    /// # Errors
    /// Returns [`QueryError`] on invalid specs, planning errors, or compilation errors.
    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError>;

    /// Compile a 2-stage multi-file pack or pre-lowered query plan against the bound provider.
    ///
    /// # Errors
    /// Returns [`QueryError`] on invalid specs, schema collisions, planning, or compilation errors.
    fn compile_multi(&self, request: CompileMultiRequest) -> Result<CompiledMultiPack, QueryError>;

    /// Evaluate an in-memory batch of source files against `request.program`.
    ///
    /// # Errors
    /// Returns [`QueryError`] on empty input, walk failure, cache error, or worker panic.
    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError>;

    /// Stream every file's findings through the injected `Sink`, loading bytes via `Loader`.
    ///
    /// # Errors
    /// Returns [`QueryError`] on empty input, loader/sink/walk/cache error, or worker panic.
    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError>;

    /// Execute Stage-1 matching/extraction and Stage-2 cross-file comparison over `request.files`.
    ///
    /// # Errors
    /// Returns [`QueryError`] on hosted validation, Stage-1 walk/panic, or Stage-2 errors.
    fn query_multi(&self, request: MultiFileRequest) -> Result<MultiFileReport, QueryError>;
}
