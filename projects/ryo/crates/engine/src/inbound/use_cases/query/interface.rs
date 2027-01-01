//! Public contracts for unified single-language and multi-language query compilation and execution.

use super::errors::QueryError;
use super::types::{
    BatchPath, BatchReport, BatchRequest, CompilePackRequest, CompiledPack, FileDelivery,
    FileHitChunk, FileIndex, LanguageEvalInput, LanguageEvalOutput, LanguageSpecs,
    LoadedSourceFile, StreamQueryReport, StreamQueryRequest, StreamStep, StreamTransportAction,
    StreamTransportReply,
};
use ryo_language::connection::errors::WalkError;
use ryo_operators::direct_match::interface::DirectMatchServicePort;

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

/// Transport capability bound at workflow composition (`BatchTransportService` or `StreamTransportService<L, S>`).
pub trait StreamTransportServicePort: Send + Sync {
    /// Execute one streaming loader or sink transport action.
    ///
    /// # Errors
    /// Returns [`QueryError::LoaderFailed`] or [`QueryError::SinkFailed`] on failure or when batch-only.
    fn dispatch(
        &self,
        action: StreamTransportAction<'_>,
    ) -> Result<StreamTransportReply, QueryError>;
}

/// Marker proving an active streaming loader and sink were injected at workflow composition.
pub trait StreamingEnabledServicePort: StreamTransportServicePort {
    /// Active streaming file loader type.
    type Loader: FileLoaderServicePort;
    /// Active streaming findings sink type.
    type Sink: QuerySinkServicePort;
}

/// Thread-local monomorphized per-language matcher workers opened once per worker thread.
pub trait LanguageWorkersServicePort {
    /// Execute buffered matching and optional extraction on the language slot carried by `input`.
    ///
    /// # Errors
    /// Propagates walk or index errors from the selected language provider.
    fn eval_language(
        &mut self,
        input: LanguageEvalInput<'_>,
    ) -> Result<LanguageEvalOutput, WalkError>;
}

/// Static monomorphized set of caller-selected language providers.
pub trait LanguageSetServicePort: Send + Sync {
    /// Collect static metadata for every registered language in registration order.
    fn collect_specs(&self) -> LanguageSpecs;

    /// Open the primary (language 0) monomorphized direct-match executor for the fast single-file lane.
    ///
    /// # Errors
    /// Returns [`WalkError::Library`] when the registered language set is empty.
    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<Self>, WalkError>;

    /// Open reusable worker-local monomorphized matchers across all registered languages.
    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<Self>;
}

/// Primary inbound contract compiling and executing unified single-file, streaming, and cross-file queries.
pub trait QueryUseCase {
    /// Bound language-set collaborator wired at workflow composition.
    type Languages: LanguageSetServicePort;
    /// Transport capability wired at workflow composition (`BatchTransportService` or `StreamTransportService<L, S>`).
    type Transport: StreamTransportServicePort;

    /// Compile a unified rule pack or pre-lowered match plans against the registered language providers.
    ///
    /// # Errors
    /// Returns [`QueryError`] on invalid specs, unknown/ambiguous languages, planning, or compilation errors.
    fn compile(&self, request: CompilePackRequest) -> Result<CompiledPack, QueryError>;

    /// Evaluate an in-memory or on-disk batch of source files against `request.program`.
    ///
    /// # Errors
    /// Returns [`QueryError`] on empty input, walk failure, cache error, compare error, or worker panic.
    fn query(&self, request: BatchRequest) -> Result<BatchReport, QueryError>;

    /// Stream every file's per-file findings through the bound streaming sink, loading bytes via the bound loader.
    ///
    /// Only callable when composed with `StreamTransportService<L, S>` (`StreamingEnabledServicePort`).
    ///
    /// # Errors
    /// Returns [`QueryError`] on empty input, loader/sink/walk/cache/compare error, or worker panic.
    fn query_stream(&self, request: StreamQueryRequest) -> Result<StreamQueryReport, QueryError>
    where
        Self::Transport: StreamingEnabledServicePort;

    /// Open a bounded-memory pull stream yielding finalized hits and a final [`StreamStep::Done`]
    /// summary in exact publication order without materializing a full [`BatchReport`].
    ///
    /// # Errors
    /// Returns [`QueryError`] on empty input, duplicate paths, contract mismatch, or cache init error.
    fn open_stream(
        &self,
        request: BatchRequest,
    ) -> Result<impl Iterator<Item = Result<StreamStep, QueryError>> + '_, QueryError>;
}
