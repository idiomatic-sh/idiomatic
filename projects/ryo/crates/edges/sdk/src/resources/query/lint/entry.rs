//! Lint dispatch and panic-safe batch measurements.
use super::interface::LintEntryServicePort;
use super::schemas;
use super::types::{LintLeaveGuard, LintPoint, Linter};
use instrumentation::{CountAmount, Instruments};
use ryo_query::application::pipeline::types::{CorpusQueryRequest as QueryRequest, QueryReport};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

impl<U: LintEntryServicePort> Linter<U> {
    /// Executes every request in one round and returns one report or refusal per request in
    /// request order. An empty batch returns immediately without running any work or points.
    #[must_use = "inspect the returned query reports or errors"]
    pub fn lint(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        self.inner.lint(requests)
    }
}

/// Measuring wrapper implementing [`LintEntryServicePort`] for `Linter`: skips empty batches immediately
/// and records `sdk.linter.lint` with `rows_in` and `rows_out` counts for every non-empty round.
#[derive(Debug)]
pub(super) struct LintEntryService<U, K> {
    /// Inner query use case receiving each non-empty round once.
    inner: U,
    /// Measuring kit injected at `Linter::new` or `Linter::instrumented`.
    kit: K,
}

impl<U: QueryUseCase, K: Instruments> LintEntryServicePort for LintEntryService<U, K> {
    fn lint(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        schemas::read(requests).map_or_else(|_| Vec::new(), |batch| self.lint_round(batch))
    }
}

impl<U: QueryUseCase, K: Instruments> LintEntryService<U, K> {
    /// Retain the supplied query and its recorder across batches.
    pub(super) const fn new(inner: U, kit: K) -> Self {
        Self { inner, kit }
    }

    /// Time a nonempty round, including the inner dispatch. The guard balances unwinding.
    fn lint_round(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        let rows_in = CountAmount::from(u64::try_from(requests.len()).unwrap_or(u64::MAX));
        let start = self.kit.enter(LintPoint::Dispatch.into());
        let mut guard = LintLeaveGuard {
            kit: &self.kit,
            start: Some(start),
            rows_in,
            rows_out: CountAmount::from(0_u64),
        };
        let answers = self.inner.query(requests);
        guard.rows_out = CountAmount::from(u64::try_from(answers.len()).unwrap_or(u64::MAX));
        drop(guard);
        answers
    }
}
