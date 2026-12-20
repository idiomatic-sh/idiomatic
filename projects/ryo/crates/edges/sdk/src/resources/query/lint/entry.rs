//! Lint dispatch and panic-safe batch measurements.

use super::errors::LintError;
use super::interface::LintEntryServicePort;
use super::schemas;
use super::types::{
    LintLeaveGuard, LintOutcomes, LintPoint, QueryReport, QueryRequest, QueryRequests,
};
use instrumentation::{CountAmount, Instruments};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequest;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;

/// Measuring wrapper implementing [`LintEntryServicePort`] for `Linter`: skips empty batches
/// immediately and records `sdk.linter.lint` with `rows_in` and `rows_out` counts for every
/// non-empty round.
#[derive(Debug)]
pub(super) struct LintEntryService<U, K> {
    /// Inner query use case receiving each non-empty round once.
    inner: U,
    /// Measuring kit injected at `Linter::new` or `Linter::instrumented`.
    kit: K,
}

impl<U: QueryUseCase, K: Instruments> LintEntryServicePort for LintEntryService<U, K> {
    fn lint(&self, requests: QueryRequests) -> LintOutcomes<LintError> {
        LintOutcomes(
            schemas::read(requests.0).map_or_else(|_| Vec::new(), |batch| self.lint_round(batch)),
        )
    }
}

impl<U: QueryUseCase, K: Instruments> LintEntryService<U, K> {
    /// Retain the supplied query and its recorder across batches.
    pub(super) const fn new(inner: U, kit: K) -> Self {
        Self { inner, kit }
    }

    /// Time a nonempty round, including the inner dispatch. The guard balances unwinding.
    fn lint_round(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, LintError>> {
        let rows_in = CountAmount::from(u64::try_from(requests.len()).unwrap_or(u64::MAX));
        let start = self.kit.enter(LintPoint::Dispatch.into());
        let mut guard = LintLeaveGuard {
            kit: &self.kit,
            start: Some(start),
            rows_in,
            rows_out: CountAmount::from(0_u64),
        };
        let core_requests: Vec<BatchQueryRequest> =
            requests.into_iter().map(BatchQueryRequest::from).collect();
        let answers: Vec<Result<QueryReport, LintError>> = self
            .inner
            .query_batch(BatchQueryRequests(core_requests))
            .0
            .into_iter()
            .map(|result| result.map(QueryReport::from).map_err(LintError::from))
            .collect();
        guard.rows_out = CountAmount::from(u64::try_from(answers.len()).unwrap_or(u64::MAX));
        drop(guard);
        answers
    }
}
