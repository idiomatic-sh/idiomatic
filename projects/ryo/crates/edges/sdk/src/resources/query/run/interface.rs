//! Public query run entry contracts.

use ryo_query::{QueryError, QueryReport, QueryRequest, RowsError, RunReport, RunRequest};

/// Executes a complete lint round with the SDK's instrumentation and root routing.
pub trait LintEntryServicePort: Send + Sync {
    /// Return one result per request, in input order.
    fn lint(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>>;
}

/// Executes a tabular query under the caller's memory budget.
pub trait RunEntryServicePort: Send + Sync {
    /// Run the checked request.
    ///
    /// # Errors
    /// Returns the path, query, budget or I/O failure reported during execution.
    fn run(&self, request: RunRequest) -> Result<RunReport, RowsError>;
}
