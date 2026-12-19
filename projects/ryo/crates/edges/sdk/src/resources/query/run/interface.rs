//! Public query run entry contracts.

use super::errors::RunError;
use super::types::{RunReport, RunRequest, Runner};

/// Executes a tabular query under the caller's memory budget.
pub trait RunEntryServicePort: Send + Sync {
    /// Run the checked request.
    ///
    /// # Errors
    /// Returns the path, query, budget or I/O failure reported during execution.
    fn run(&self, request: RunRequest) -> Result<RunReport, RunError>;
}

impl<U: RunEntryServicePort> Runner<U> {
    /// Runs one or more RyoQL queries over a repository held to the configured memory budget and
    /// returns the formatted tabular [`RunReport`].
    ///
    /// # Errors
    ///
    /// Returns [`RunError`] when the request has zero queries, the root path is non-UTF-8, any
    /// query fails heading validation or execution, the memory budget is exceeded, or a
    /// repository/memory port fails.
    pub fn run(&self, request: RunRequest) -> Result<RunReport, RunError> {
        self.inner.run(request)
    }
}
