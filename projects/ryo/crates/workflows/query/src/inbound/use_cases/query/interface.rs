//! Contract for the unified `query` inbound use case.

use super::errors::QueryError;
use super::types::{BatchQueryRequest, QueryReport, RunReport, RunRequest, SessionReportOutput};
use ryo_engine::rule_budget::types::BudgetCheck;

/// Executes RyoQL queries, multi-slot query batches, tabular row projections, budget probes, and
/// session reporting over repository corpora.
pub trait QueryUseCase: Send + Sync {
    /// Runs one [`BatchQueryRequest`] through the query workflow and returns its report or error.
    ///
    /// # Errors
    ///
    /// Returns [`QueryError`] on admission, language, parameter, host-table, corpus, or execution
    /// failures.
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError>;

    /// Runs every request in `requests` as one coordinated job and answers one `Result` per slot
    /// in original request order.
    fn query_batch(&self, requests: Vec<BatchQueryRequest>)
    -> Vec<Result<QueryReport, QueryError>>;

    /// Runs `request.queries` over `request.root` under the configured memory budget, retaining
    /// every row count in `total` and up to `request.limit` rows in `rows`.
    ///
    /// # Errors
    ///
    /// Returns [`QueryError`] on non-text root paths, refused queries, corpus or memory I/O
    /// errors, memory budget violations, or evaluation failures.
    fn rows(&self, request: RunRequest) -> Result<RunReport, QueryError>;

    /// Evaluates current resident memory against the configured run memory limit.
    ///
    /// # Errors
    ///
    /// Returns [`QueryError::Io`] naming [`super::types::FailedPort::Memory`] when host memory
    /// cannot be probed.
    fn check_budget(&self) -> Result<BudgetCheck, QueryError>;

    /// Returns the cumulative session report line produced by the bound session reporter.
    fn session_report(&self) -> SessionReportOutput;
}
