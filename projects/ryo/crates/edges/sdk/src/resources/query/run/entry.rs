//! `query run` composed entries: inherent `impl Linter` and inherent `impl Runner`.

use super::super::types::LanguageRegistrations;
use super::composition::{LintEntryService, LintLeaveGuard, SdkRunPoint};
use super::composition::{build_linter, build_runner, build_silent_linter, build_silent_runner};
use super::connections::{InstrumentsOff, connect};
use super::interface::{LintEntryServicePort, RunEntryServicePort};
use super::schemas::read as read_run_request;
use super::types::{Linter, Runner, WorkerPool};
use crate::domain::cache::types::KeptRun;
use instrumentation::{CountAmount, Instruments, PointName};
use ryo_query::application::pipeline::types::{CorpusQueryRequest as QueryRequest, QueryReport};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::rows::errors::RowsError;
use ryo_query::inbound::use_cases::rows::types::{RunReport, RunRequest};
use ryo_query::outbound::memory::types::MemoryBudget;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;

impl Linter<()> {
    /// Builds and wires every part of the linter once with silent instrumentation (`InstrumentsOff`)
    /// and a silent session report sink.
    ///
    /// Functions borrowing this handle can accept `&Linter<impl LintEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn new<C, S>(
        languages: LanguageRegistrations<
            InstrumentsOff,
            impl ryo_language::Dictionaries<Instruments = InstrumentsOff>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
        pool: WorkerPool<S>,
        cache: C,
    ) -> Linter<impl LintEntryServicePort>
    where
        C: KeptRun + 'static,
        S: SchedulerOutboundPort + 'static,
    {
        build_silent_linter(connect(), languages, pool, cache)
    }

    /// Builds and wires every part of the linter once with the registration bundle's instruments and
    /// session `report` sink.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn instrumented<C, K, R, S>(
        languages: LanguageRegistrations<
            K,
            impl ryo_language::Dictionaries<Instruments = K>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
        pool: WorkerPool<S>,
        cache: C,
        report: R,
    ) -> Linter<impl LintEntryServicePort>
    where
        C: KeptRun + 'static,
        K: Instruments,
        R: SessionReportOutboundPort + 'static,
        S: SchedulerOutboundPort + 'static,
    {
        build_linter(connect(), languages, pool, cache, report)
    }
}

impl<U: LintEntryServicePort> Linter<U> {
    /// Executes every request in one round and returns one report or refusal per request in
    /// request order. An empty batch returns immediately without running any work or points.
    #[must_use = "inspect the returned query reports or errors"]
    pub fn lint(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        self.inner.lint(requests)
    }
}

impl Runner<()> {
    /// Builds and wires a tabular query runner once over `languages`, `pool`, and `memory` with
    /// silent instrumentation (`InstrumentsOff`).
    ///
    /// Functions borrowing this handle can accept `&Runner<impl RunEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke run() on the constructed Runner"]
    pub fn new<S>(
        languages: LanguageRegistrations<
            InstrumentsOff,
            impl ryo_language::Dictionaries<Instruments = InstrumentsOff>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
        pool: WorkerPool<S>,
        memory: MemoryBudget,
    ) -> Runner<impl RunEntryServicePort>
    where
        S: SchedulerOutboundPort + 'static,
    {
        build_silent_runner(connect(), languages, pool, memory)
    }

    /// Builds and wires a tabular query runner once over `languages`, `pool`, and `memory` while
    /// recording instrumentation points on the registration bundle's kit.
    #[must_use = "invoke run() on the constructed Runner"]
    pub fn instrumented<K, S>(
        languages: LanguageRegistrations<
            K,
            impl ryo_language::Dictionaries<Instruments = K>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
        pool: WorkerPool<S>,
        memory: MemoryBudget,
    ) -> Runner<impl RunEntryServicePort>
    where
        K: Instruments,
        S: SchedulerOutboundPort + 'static,
    {
        build_runner(connect(), languages, pool, memory)
    }
}

impl<U: RunEntryServicePort> Runner<U> {
    /// Runs one or more RyoQL queries over a repository held to the configured memory budget and
    /// returns the formatted tabular [`RunReport`].
    ///
    /// # Errors
    ///
    /// Returns [`RowsError`] when the request has zero queries, the root path is non-UTF-8, any
    /// query fails heading validation or execution, the memory budget is exceeded, or a
    /// repository/memory port fails.
    pub fn run(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        let checked = read_run_request(request)?;
        self.inner.run(checked)
    }
}

impl<U: QueryUseCase, K: Instruments> LintEntryService<U, K> {
    /// Time a nonempty round, including the inner dispatch. The guard balances unwinding.
    pub(super) fn lint_round(
        &self,
        requests: Vec<QueryRequest>,
    ) -> Vec<Result<QueryReport, QueryError>> {
        let rows_in = CountAmount::from(u64::try_from(requests.len()).unwrap_or(u64::MAX));
        let start = self.kit.enter(PointName::from(SdkRunPoint::LinterLint));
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
