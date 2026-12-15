//! Public query run entry contracts.

use ryo_query::{RowsError, RunReport, RunRequest};

/// Executes a tabular query under the caller's memory budget.
pub trait RunEntryServicePort: Send + Sync {
    /// Run the checked request.
    ///
    /// # Errors
    /// Returns the path, query, budget or I/O failure reported during execution.
    fn run(&self, request: RunRequest) -> Result<RunReport, RowsError>;
}
