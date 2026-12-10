//! `query run` entry functions (`run`, `run_instrumented`) and the single inherent `impl Linter`
//! (`new`, `instrumented`, `lint`).

use super::composition::{build_and_run_rows, build_linter, build_silent_linter};
use super::connections::connect;
use super::schemas::{RunRequestSchema, RunRequestSchemaError};
use super::types::{Linter, WorkerPool};
use crate::domain::cache::types::KeptRun;
use crate::domain::language::types::LanguageRegistrations;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_query::Message;
use ryo_query::application::pipeline::types::{CorpusQueryRequest as QueryRequest, QueryReport};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::rows::errors::RowsError;
use ryo_query::inbound::use_cases::rows::types::{RunReport, RunRequest};
use ryo_query::outbound::memory::types::MemoryBudget;
use ryo_query::outbound::scheduler::interface::SchedulerPort;
use ryo_query::outbound::session_report::interface::SessionReportPort;

/// Diagnostic returned when `query::run` receives an empty query list.
const EMPTY_QUERIES_MESSAGE: &str = "at least one query is required";

impl Linter {
    /// Builds and wires every part of the linter once with silent instrumentation (`InstrumentsOff`)
    /// and a silent session report sink.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn new<C, S>(
        languages: LanguageRegistrations<InstrumentsOff>,
        pool: WorkerPool<S>,
        cache: C,
    ) -> Self
    where
        C: KeptRun + 'static,
        S: SchedulerPort + 'static,
    {
        build_silent_linter(connect(), languages, pool, cache)
    }

    /// Builds and wires every part of the linter once with the caller's measuring `kit` and
    /// session `report` sink.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn instrumented<C, K, R, S>(
        languages: LanguageRegistrations<K>,
        pool: WorkerPool<S>,
        cache: C,
        kit: K,
        report: R,
    ) -> Self
    where
        C: KeptRun + 'static,
        K: Instruments,
        R: SessionReportPort + 'static,
        S: SchedulerPort + 'static,
    {
        build_linter(connect(), languages, pool, cache, kit, report)
    }

    /// Executes every request in one round and returns one report or refusal per request in
    /// request order. An empty batch returns immediately without running any work or points.
    #[must_use = "inspect the returned query reports or errors"]
    pub fn lint(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        self.inner.query(requests)
    }
}

/// Runs one or more RyoQL queries over a repository held to `memory` and returns the formatted
/// tabular [`RunReport`].
///
/// # Errors
///
/// Returns [`RowsError`] when the request has zero queries, the root path is non-UTF-8, any query
/// fails heading validation or execution, the memory budget is exceeded, or a repository/memory
/// port fails.
pub fn run<K, S>(
    languages: LanguageRegistrations<K>,
    pool: &WorkerPool<S>,
    memory: MemoryBudget,
    request: RunRequest,
) -> Result<RunReport, RowsError>
where
    K: Instruments,
    S: SchedulerPort + 'static,
{
    run_instrumented(languages, pool, memory, request, InstrumentsOff)
}

/// Runs one or more RyoQL queries over a repository held to `memory` while recording
/// instrumentation points on `kit`.
///
/// # Errors
///
/// Returns [`RowsError`] when the request has zero queries, the root path is non-UTF-8, any query
/// fails heading validation or execution, the memory budget is exceeded, or a repository/memory
/// port fails.
pub fn run_instrumented<L, K, S>(
    languages: LanguageRegistrations<L>,
    pool: &WorkerPool<S>,
    memory: MemoryBudget,
    request: RunRequest,
    kit: K,
) -> Result<RunReport, RowsError>
where
    L: Instruments,
    K: Instruments,
    S: SchedulerPort + 'static,
{
    let checked = match RunRequest::try_from(RunRequestSchema { request }) {
        Ok(valid) => valid,
        Err(RunRequestSchemaError::EmptyQueries) => {
            return Err(RowsError::Query {
                reason: Message::from(EMPTY_QUERIES_MESSAGE),
            });
        }
    };
    build_and_run_rows(connect(), languages, pool, memory, checked, kit)
}
