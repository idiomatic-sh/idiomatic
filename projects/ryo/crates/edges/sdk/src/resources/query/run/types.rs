//! Public SDK tabular run request, report, worker pool, language registrations, memory budget,
//! and `Runner` handle.

use super::connections;
use super::constants::{MISSING_ANSWER_MESSAGE, RUN_DISPATCH};
use crate::domain::language::types::WorkerFactories;
use crate::domain::query::types::{RyoQlQuery, Slot};
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use core::num::NonZeroUsize;
use instrumentation::PointName;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::connection::types::LanguageConnection;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, MaxRows, MemorySelection, QueryBasisPoints, QueryBatchReport,
    QueryBuildIdentity, QueryCacheKeepOutcome, QueryCacheSnapshot, QueryDiagnostic,
    QueryMemoryBytes, QueryNumber, QueryReport as CoreQueryReport, QueryRoundTally,
    RunReport as CoreRunReport, RunRequest as CoreRunRequest, SchedulerSelection,
    SessionReportOutput, UnreadFile,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery as CoreRyoQlQuery;
use ryo_table::table::types::{ColumnName, RowCount};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Positive number of worker threads requested when constructing a worker pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Workers(pub NonZeroUsize);

/// Worker thread concurrency count advertised by a [`WorkerPool`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkerCount(pub u32);

impl From<u32> for WorkerCount {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<WorkerCount> for u32 {
    fn from(value: WorkerCount) -> Self {
        value.0
    }
}

/// Converts a host parallelism `Count` into a positive [`WorkerCount`].
pub(crate) fn host_worker_count() -> WorkerCount {
    let raw = usize::from(connections::host_parallelism());
    WorkerCount::from(u32::try_from(raw).unwrap_or(u32::MAX).max(1_u32))
}

/// Clamps `asked` to `host` so oversized requests never spawn excessive OS threads.
#[must_use = "size worker pool from clamped count"]
pub(crate) fn clamp_to_host(asked: Workers, host: WorkerCount) -> WorkerCount {
    let cap = u32::from(host).max(1_u32);
    let requested = u32::try_from(asked.0.get()).unwrap_or(cap);
    WorkerCount::from(requested.min(cap).max(1_u32))
}

/// Worker execution pool selection supplied to SDK `Linter` and `Runner` constructors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerPool<K = ()> {
    /// Underlying scheduler selection passed into `ryo_query::factory::new`.
    pub(crate) selection: SchedulerSelection,
    /// Effective worker concurrency count advertised to callers.
    pub(crate) workers: WorkerCount,
    /// Caller's measuring kit preserved for `verify()` probes.
    pub(crate) kit: K,
}

impl<K> WorkerPool<K> {
    /// Returns the resolved worker concurrency count of this pool.
    #[must_use = "inspect the pool's effective worker count"]
    pub const fn workers(&self) -> WorkerCount {
        self.workers
    }
}

/// Ordered bundle of registered language providers passed into SDK lint, run, and validate calls.
pub struct LanguageRegistrations<K = (), Words = (), Trees = (), Syms = (), W = (), P = ()> {
    /// The caller's instruments shared by language providers and query execution.
    pub(crate) kit: K,
    /// Hoisted factories retaining this bundle's instruments and shared spare pools.
    pub(crate) workers: WorkerFactories<Trees, Words, Syms>,
    /// Registered language connections in registration order.
    pub(crate) connections: Vec<LanguageConnection<W, P>>,
}

impl<K: Clone, Words: Clone, Trees: Clone, Syms: Clone, W, P> Clone
    for LanguageRegistrations<K, Words, Trees, Syms, W, P>
{
    fn clone(&self) -> Self {
        Self {
            kit: self.kit.clone(),
            workers: self.workers.clone(),
            connections: self.connections.clone(),
        }
    }
}

impl<K, Words, Trees, Syms, W, P> Debug for LanguageRegistrations<K, Words, Trees, Syms, W, P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(LanguageRegistrations))
            .field(stringify!(connections), &self.connections.len())
            .finish_non_exhaustive()
    }
}

/// Wiring bundle passed into [`LanguageRegistrations::with_connections`] and
/// [`LanguageRegistrations::with_provider`] so language provider factories bind to the bundle's
/// hoisted instruments, dictionaries, syntax trees, symbol tables, relation services, and
/// registrar without trait-object erasure.
#[derive(Clone)]
pub struct ProviderWiring<K, Words, Trees, Syms> {
    /// The caller's instruments shared by language providers and query execution.
    pub(crate) kit: K,
    /// Shared dictionary interning service hoisted for this registration bundle.
    pub(crate) dictionaries: Words,
    /// Shared syntax tree factory with hoisted lookup spares.
    pub(crate) trees: Trees,
    /// Shared symbol table service hoisted for this registration bundle.
    pub(crate) symbols: Syms,
}

impl<K, Words, Trees, Syms> Debug for ProviderWiring<K, Words, Trees, Syms> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ProviderWiring))
            .finish_non_exhaustive()
    }
}

/// Memory size in bytes supplied to [`MemoryBudget::Bytes`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemoryBytes(pub u64);

impl From<u64> for MemoryBytes {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<MemoryBytes> for u64 {
    fn from(value: MemoryBytes) -> Self {
        value.0
    }
}

/// Fraction of total machine memory expressed in basis points (`0..=10_000`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BasisPoints(pub u16);

impl From<u16> for BasisPoints {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<BasisPoints> for u16 {
    fn from(value: BasisPoints) -> Self {
        value.0
    }
}

/// Host memory ceiling enforced by [`Runner`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MemoryBudget {
    /// No memory ceiling (`u64::MAX`).
    #[default]
    Unbounded,
    /// Cap at currently available machine memory.
    Machine,
    /// Cap at an explicit byte ceiling.
    Bytes(MemoryBytes),
    /// Cap at a fraction of total RAM in basis points (`0..=10_000`).
    FractionOfTotal(BasisPoints),
}

impl From<MemoryBudget> for MemorySelection {
    fn from(budget: MemoryBudget) -> Self {
        match budget {
            MemoryBudget::Unbounded => Self::SysinfoUnbounded,
            MemoryBudget::Machine => Self::SysinfoMachine,
            MemoryBudget::Bytes(bytes) => Self::SysinfoBytes(QueryMemoryBytes(bytes.0)),
            MemoryBudget::FractionOfTotal(bps) => Self::SysinfoFractionBps(QueryBasisPoints(bps.0)),
        }
    }
}

/// Default maximum row count retained in a [`RunReport`].
const DEFAULT_ROW_LIMIT: usize = 1000_usize;

/// Maximum number of rows retained in a [`RunReport`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowLimit(pub usize);

impl Default for RowLimit {
    fn default() -> Self {
        Self(DEFAULT_ROW_LIMIT)
    }
}

impl From<usize> for RowLimit {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<RowLimit> for usize {
    fn from(value: RowLimit) -> Self {
        value.0
    }
}

impl From<RowLimit> for MaxRows {
    fn from(limit: RowLimit) -> Self {
        Self(limit.0)
    }
}

/// Projected column heading in a [`RunReport`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Heading(pub String);

impl From<String> for Heading {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for Heading {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<ColumnName> for Heading {
    fn from(name: ColumnName) -> Self {
        Self(name.as_ref().to_owned())
    }
}

impl AsRef<str> for Heading {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for Heading {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// One projected tabular row in a [`RunReport`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabularRow {
    /// Ordered cell slots matching the report's columns.
    pub cells: Vec<Slot>,
}

/// Input request for [`Runner::run`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRequest {
    /// Repository root directory on disk.
    pub root: PathBuf,
    /// One or more RyoQL queries to evaluate in input order.
    pub queries: Vec<RyoQlQuery>,
    /// Maximum number of rows retained in [`RunReport::rows`].
    pub limit: RowLimit,
}

impl From<RunRequest> for CoreRunRequest {
    fn from(request: RunRequest) -> Self {
        Self {
            root: request.root,
            queries: request
                .queries
                .into_iter()
                .map(CoreRyoQlQuery::from)
                .collect(),
            limit: MaxRows::from(request.limit),
        }
    }
}

/// Finished tabular result returned by [`Runner::run`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunReport {
    /// Unioned column headings across all queries.
    pub columns: Vec<Heading>,
    /// Projected rows truncated to `request.limit`.
    pub rows: Vec<TabularRow>,
    /// Total rows emitted before truncation.
    pub total: RowCount,
    /// Count of rows retained in `rows`.
    pub shown: RowCount,
    /// Files that could not be read or claimed during the run.
    pub unread: Vec<UnreadFile>,
}

impl From<CoreRunReport> for RunReport {
    fn from(report: CoreRunReport) -> Self {
        Self {
            columns: report.columns.into_iter().map(Heading::from).collect(),
            rows: report
                .rows
                .into_iter()
                .map(|row| TabularRow {
                    cells: row.cells.into_iter().map(Slot::from).collect(),
                })
                .collect(),
            total: report.total,
            shown: report.shown,
            unread: report.unread,
        }
    }
}

/// Composed tabular RyoQL query runner wired once at construction and safe to share across threads.
///
/// ```
/// use ryo::query::{LanguageRegistrations, MemoryBudget, Runner, WorkerPool};
///
/// let _runner = Runner::new(
///     LanguageRegistrations::instrumented(instrumentation::Off),
///     WorkerPool::current_thread(instrumentation::Off),
///     MemoryBudget::Unbounded,
/// );
/// ```
pub struct Runner<U> {
    /// Composed tabular run executor built once in `new` or `instrumented`.
    pub(crate) inner: U,
}

impl<U> Debug for Runner<U> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Runner)).finish_non_exhaustive()
    }
}

/// Reusable single-`QueryUseCase` wrapper for `Runner::run` backed by
/// `CorpusSelection::DynamicDisk` (sharing one Rayon pool and one budget across all roots).
pub(crate) struct RepositoryRowsUseCaseImpl<U> {
    /// Pre-composed dynamic-disk `QueryUseCase`, or a language setup conflict error.
    pub(crate) inner: Result<U, QueryDiagnostic>,
}

impl<U: QueryUseCase> QueryUseCase for RepositoryRowsUseCaseImpl<U> {
    fn query(&self, mut request: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        let inner = self
            .inner
            .as_ref()
            .map_err(|reason| CoreQueryError::Language {
                reason: reason.0.clone(),
            })?;
        let _key = connections::prepare_request(&mut request).map_err(connections::corpus_error)?;
        inner.query(request)
    }

    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        BatchQueryOutcomes(self.query_batch_with_tally(requests).results)
    }

    fn query_batch_with_tally(
        &self,
        mut requests: BatchQueryRequests,
    ) -> QueryBatchReport<CoreQueryError> {
        let inner = match self.inner.as_ref() {
            Ok(inner) => inner,
            Err(reason) => {
                return QueryBatchReport {
                    results: vec![
                        Err(CoreQueryError::Language {
                            reason: reason.0.clone(),
                        });
                        requests.len()
                    ],
                    round_tally: QueryRoundTally::default(),
                };
            }
        };
        // Dispatch the valid requests together and restore refused slots in caller order.
        let total = requests.len();
        let mut refused = BTreeMap::new();
        let mut refused_rules = 0_usize;
        for (index, request) in requests.0.iter_mut().enumerate() {
            if let Err(reason) = connections::prepare_request(request) {
                refused_rules = refused_rules.saturating_add(request.rules.len());
                let _previous = refused.insert(index, reason);
            }
        }
        if refused.is_empty() {
            return inner.query_batch_with_tally(requests);
        }
        let valid: Vec<_> = requests
            .0
            .into_iter()
            .enumerate()
            .filter_map(|(index, request)| (!refused.contains_key(&index)).then_some(request))
            .collect();
        let (answers, mut round_tally) = if valid.is_empty() {
            (Vec::new(), QueryRoundTally::default())
        } else {
            let report = inner.query_batch_with_tally(BatchQueryRequests(valid));
            (report.results, report.round_tally)
        };
        let mut answers = answers.into_iter();
        let count = i64::try_from(refused.len()).unwrap_or(i64::MAX);
        let rules = i64::try_from(refused_rules).unwrap_or(i64::MAX);
        round_tally.calls.0 = round_tally.calls.0.saturating_add(count);
        round_tally.failed_calls.0 = round_tally.failed_calls.0.saturating_add(count);
        round_tally.requests.0 = round_tally.requests.0.saturating_add(rules);
        round_tally.refused.0 = round_tally.refused.0.saturating_add(count);
        let results = (0..total)
            .map(|index| {
                if let Some(reason) = refused.remove(&index) {
                    let occurrences = round_tally
                        .reasons
                        .entry(reason.clone())
                        .or_insert(QueryNumber(0));
                    occurrences.0 = occurrences.0.saturating_add(1);
                    Err(connections::corpus_error(reason))
                } else {
                    answers.next().unwrap_or_else(|| {
                        Err(CoreQueryError::Execution {
                            reason: String::from(MISSING_ANSWER_MESSAGE),
                        })
                    })
                }
            })
            .collect();
        QueryBatchReport {
            results,
            round_tally,
        }
    }

    fn rows(&self, mut request: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        let inner = self
            .inner
            .as_ref()
            .map_err(|reason| CoreQueryError::Language {
                reason: reason.0.clone(),
            })?;
        let _key =
            connections::prepare_root(&mut request.root).map_err(connections::corpus_error)?;
        inner.rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        let inner = self
            .inner
            .as_ref()
            .map_err(|reason| CoreQueryError::Language {
                reason: reason.0.clone(),
            })?;
        inner.check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        match self.inner.as_ref() {
            Ok(inner) => inner.session_report(),
            Err(_) => SessionReportOutput::Absent,
        }
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        let inner = self
            .inner
            .as_ref()
            .map_err(|reason| CoreQueryError::Language {
                reason: reason.0.clone(),
            })?;
        inner.cache_read()
    }

    fn cache_keep(&self, scopes: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        let inner = self
            .inner
            .as_ref()
            .map_err(|reason| CoreQueryError::Language {
                reason: reason.0.clone(),
            })?;
        inner.cache_keep(scopes)
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        let inner = self
            .inner
            .as_ref()
            .map_err(|reason| CoreQueryError::Language {
                reason: reason.0.clone(),
            })?;
        inner.cache_build_identity()
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        let inner = self
            .inner
            .as_ref()
            .map_err(|reason| CoreQueryError::Language {
                reason: reason.0.clone(),
            })?;
        inner.verify_scheduler()
    }
}

/// Measured dispatch point for `query run`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RunPoint {
    /// Dispatch one checked tabular query request.
    Dispatch,
}

impl From<RunPoint> for PointName {
    fn from(point: RunPoint) -> Self {
        match point {
            RunPoint::Dispatch => const { instrumentation::point_literal(RUN_DISPATCH) },
        }
    }
}

/// Validated `Runner::run` request carrying at least one query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CheckedRunRequest(pub(super) RunRequest);
