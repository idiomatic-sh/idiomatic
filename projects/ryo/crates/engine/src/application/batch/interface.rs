//! Service contract coordinating single-file, streaming, and 2-stage multi-file batch execution.

use super::errors::BatchError;
use super::types::{
    BatchInMemoryReport, BatchInMemoryRequest, BatchMultiReport, BatchMultiRequest, BatchPullItem,
    BatchPullRequest, BatchStreamReport, BatchStreamRequest,
};

/// Orchestrate scheduled Stage-1 workers, warm-cache lifecycle, hosted validation, and Stage-2 compare.
pub(crate) trait BatchServicePort: Send + Sync {
    /// Execute an in-memory Stage-1 batch across the scheduled worker pool and warm cache.
    ///
    /// # Errors
    /// Returns [`BatchError`] on empty input, walk/cache failure, or worker panic.
    fn run_in_memory(
        &self,
        request: BatchInMemoryRequest,
    ) -> Result<BatchInMemoryReport, BatchError>;

    /// Execute a streaming Stage-1 batch loading bytes on demand and streaming hits to the sink.
    ///
    /// # Errors
    /// Returns [`BatchError`] on empty input, loader/sink/walk/cache failure, or worker panic.
    fn run_stream(&self, request: BatchStreamRequest) -> Result<BatchStreamReport, BatchError>;

    /// Execute Stage-1 matching/extraction and Stage-2 comparison over files and hosted tables.
    ///
    /// # Errors
    /// Returns [`BatchError`] on hosted validation, Stage-1 walk/panic, or Stage-2 compare errors.
    fn run_multi(&self, request: BatchMultiRequest) -> Result<BatchMultiReport, BatchError>;

    /// Open a bounded-memory pull stream yielding finalized hits and the final summary in publication order.
    ///
    /// # Errors
    /// Returns [`BatchError`] on empty input, duplicate paths, or warm-cache initialization failure.
    fn open_pull_stream(
        &self,
        request: BatchPullRequest,
    ) -> Result<impl Iterator<Item = Result<BatchPullItem, BatchError>> + '_, BatchError>;
}
