//! Contract for the unified `query` inbound use case.

use super::errors::QueryError;
use super::types::{
    BatchQueryOutcomes, BatchQueryRequest, BatchQueryRequests, QueryBatchReport,
    QueryBuildIdentity, QueryCacheKeepOutcome, QueryCacheSnapshot, QueryKeptScopes, QueryReport,
    RunReport, RunRequest, SessionReportOutput,
};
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
    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<QueryError>;

    /// Runs every request in `requests` as one coordinated job and returns both per-slot results
    /// and the typed per-round [`QueryBatchReport::round_tally`] even when all slots fail.
    fn query_batch_with_tally(&self, requests: BatchQueryRequests) -> QueryBatchReport<QueryError>;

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

    /// Reads the current persisted findings snapshot directly from the configured cache adapter.
    ///
    /// # Errors
    ///
    /// Returns [`QueryError::Io`] naming [`super::types::FailedPort::Cache`] when the underlying
    /// cache store cannot be accessed or its build identity cannot be resolved.
    fn cache_read(&self) -> Result<QueryCacheSnapshot, QueryError>;

    /// Persists `scopes` into the configured cache adapter (file, memory, or discard).
    ///
    /// # Errors
    ///
    /// Returns [`QueryError::Io`] naming [`super::types::FailedPort::Cache`] when the underlying
    /// cache store cannot be written, synced, or identified.
    fn cache_keep(&self, scopes: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, QueryError>;

    /// Returns the resolved binary build identity status scoping the configured cache store
    /// (`Tagged` for file-backed caches, `Unscoped` for in-memory and discard caches).
    ///
    /// # Errors
    ///
    /// Returns [`QueryError::Io`] naming [`super::types::FailedPort::Cache`] when a file-backed
    /// cache's build identity could not be resolved.
    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, QueryError>;

    /// Dispatches a real probe through the configured worker scheduler to prove pool
    /// initialization and execution succeed.
    ///
    /// # Errors
    ///
    /// Returns [`QueryError::Execution`] if the configured scheduler is unavailable or fails to
    /// initialize or run work.
    fn verify_scheduler(&self) -> Result<(), QueryError>;
}
