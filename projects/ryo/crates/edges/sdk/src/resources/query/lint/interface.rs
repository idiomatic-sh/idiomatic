//! Caller-facing lint operation.

use super::errors::LintError;
use super::types::{LintOutcomes, Linter, QueryReport, QueryRequest, QueryRequests};

/// Executes a complete lint round with the SDK's instrumentation and root routing.
pub trait LintEntryServicePort: Send + Sync {
    /// Return one result per request, in input order.
    fn lint(&self, requests: QueryRequests) -> LintOutcomes<LintError>;
}

impl<U: LintEntryServicePort> Linter<U> {
    /// Executes every request in one round and returns one report or refusal per request in
    /// request order. An empty batch returns immediately without running any work or points.
    #[must_use = "inspect the returned query reports or errors"]
    pub fn lint(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, LintError>> {
        self.inner.lint(QueryRequests(requests)).0
    }
}
