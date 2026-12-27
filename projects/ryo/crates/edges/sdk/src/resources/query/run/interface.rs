//! Public SDK contracts for single-file, parallel/cached, and multi-file query execution.

use super::errors::RunError;
use super::multi_types::{MultiFileRunReport, MultiFileRunRequest};
use super::types::{RunReport, RunRequest};

/// Execute a batch of source files through the SDK boundary.
pub trait RunEntryServicePort {
    /// Check `request` at the edge schema boundary and delegate to the injected query workflow.
    ///
    /// # Errors
    /// Returns [`RunError`] when the input batch is empty, any path is blank, or the query workflow fails.
    fn run(&mut self, request: RunRequest) -> Result<RunReport, RunError>;
}

/// Execute a 2-stage multi-file query (Stage-1 extract + Stage-2 comparison) through the SDK boundary.
pub trait MultiFileRunEntryServicePort {
    /// Validate `request` at the edge schema boundary and execute Stage-1 + Stage-2 comparison.
    ///
    /// # Errors
    /// Returns [`RunError`] when the input request or hosted tables fail validation or execution fails.
    fn run_multi(&mut self, request: MultiFileRunRequest) -> Result<MultiFileRunReport, RunError>;
}
