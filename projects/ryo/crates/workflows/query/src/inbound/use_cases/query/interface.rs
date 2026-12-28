//! Inbound batch and streaming query contracts for structural execution.

use super::errors::QueryError;
use super::types::{
    BatchPath, FileDelivery, FileIndex, LoadedSourceFile, QueryReport, QueryRequest,
    StreamQueryReport, StreamQueryRequest,
};
use ryo_operators::direct_match::schema::DirectHit;

/// On-demand per-file loader invoked by workers strictly inside `InFlightByteBudget`.
pub trait FileLoaderPort: Send + Sync {
    /// Load raw bytes and file-context metadata for `(index, path)`.
    ///
    /// # Errors
    /// Return [`QueryError::LoaderFailed`] when the underlying file cannot be loaded.
    fn load_file(&self, index: FileIndex, path: &BatchPath)
    -> Result<LoadedSourceFile, QueryError>;
}

/// Thread-safe per-file streaming sink receiving bounded mid-file hit chunks and completed files.
pub trait QuerySinkPort: Send + Sync {
    /// Consume one bounded mid-file chunk of finalized hits for `file_index` before file completion.
    ///
    /// # Errors
    /// Return [`QueryError::SinkFailed`] to abort the batch cleanly.
    fn on_file_chunk(&self, file_index: FileIndex, hits: &[DirectHit]) -> Result<(), QueryError>;

    /// Consume one completed file's acceptance, remaining tail hits, diagnostics, and per-file counters.
    ///
    /// # Errors
    /// Return [`QueryError::SinkFailed`] to abort the batch cleanly.
    fn on_file(&self, delivery: FileDelivery) -> Result<(), QueryError>;
}

/// Execute a bound compiled structural pack over a batch of source files.
pub trait QueryUseCase {
    /// Evaluate every file in `request` in deterministic order.
    ///
    /// # Errors
    /// Returns [`QueryError::EmptyFiles`] when no files are provided, or propagates walk failures other than `WalkError::Rejected`.
    fn query(&self, request: QueryRequest) -> Result<QueryReport, QueryError>;
}

/// Execute a bound compiled structural pack streaming each file's findings immediately to a sink.
pub trait StreamingQueryUseCase: QueryUseCase {
    /// Evaluate every file in `request` in parallel with LPT scheduling, bounded in-flight bytes,
    /// lazy `pread` warm caching, and immediate per-file delivery into `sink`.
    ///
    /// # Errors
    /// Returns [`QueryError::EmptyFiles`] when no files are provided, or propagates walk, cache,
    /// loader, or sink failures deterministically.
    fn query_stream<L, S>(
        &self,
        request: StreamQueryRequest,
        loader: &L,
        sink: &S,
    ) -> Result<StreamQueryReport, QueryError>
    where
        L: FileLoaderPort,
        S: QuerySinkPort;
}
