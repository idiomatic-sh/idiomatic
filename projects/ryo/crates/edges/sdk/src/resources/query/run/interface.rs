//! Public contract for the `query run` SDK entry.

use super::errors::RunError;
use super::types::{RunReport, RunRequest};

/// Execute a batch of source files through the SDK boundary.
pub trait RunEntryServicePort {
    /// Check `request` at the edge schema boundary and delegate to the injected query workflow.
    ///
    /// # Errors
    /// Returns [`RunError`] when the input batch is empty, any path is blank, or the query workflow fails.
    fn run(&mut self, request: RunRequest) -> Result<RunReport, RunError>;
}
