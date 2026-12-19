//! Public SDK tabular run request, report, worker pool, language registrations, memory budget,
//! and `Runner` handle.

use super::super::lint::types::Slot;
use super::super::validate::types::RyoQlQuery;
use super::connections;
use super::constants::RUN_DISPATCH;
use super::errors::SchedulerError;
use crate::domain::language::types::WorkerFactories;
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use core::num::NonZeroUsize;
use instrumentation::{Instruments, PointName};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::RootPath;
use ryo_language::connection::types::LanguageConnection;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, MaxRows, MemorySelection, QueryBasisPoints, QueryDiagnostic,
    QueryMemoryBytes, QueryReport as CoreQueryReport, QueryWorkers, RunReport as CoreRunReport,
    RunRequest as CoreRunRequest, SchedulerSelection, SessionReportOutput, UnreadFile,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery as CoreRyoQlQuery;
use ryo_table::table::types::{ColumnName, RowCount};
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

/// Converts a host parallelism [`Count`] into a positive [`WorkerCount`].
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
pub struct WorkerPool {
    /// Underlying scheduler selection passed into `ryo_query::factory::new`.
    pub(crate) selection: SchedulerSelection,
    /// Effective worker concurrency count advertised to callers.
    pub(crate) workers: WorkerCount,
}

impl From<Workers> for WorkerPool {
    fn from(workers: Workers) -> Self {
        let clamped = clamp_to_host(workers, host_worker_count());
        Self {
            selection: SchedulerSelection::Rayon(QueryWorkers(u32::from(clamped))),
            workers: clamped,
        }
    }
}

impl WorkerPool {
    /// Returns the resolved worker concurrency count of this pool.
    #[must_use = "inspect the pool's effective worker count"]
    pub const fn workers(&self) -> WorkerCount {
        self.workers
    }

    /// Eagerly validates that this pool configuration is runnable.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] if the pool was configured as unavailable.
    pub fn verify(&self) -> Result<(), SchedulerError> {
        match &self.selection {
            SchedulerSelection::Sequential | SchedulerSelection::Rayon(_) => Ok(()),
            SchedulerSelection::Unavailable(reason) => Err(SchedulerError {
                reason: reason.clone(),
            }),
        }
    }

    /// Builds a Rayon worker pool sized to the host's available parallelism.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn default_with<I>(_kit: I) -> Self
    where
        I: Instruments,
    {
        let host = host_worker_count();
        Self {
            selection: SchedulerSelection::Rayon(QueryWorkers(u32::from(host))),
            workers: host,
        }
    }

    /// Builds a Rayon worker pool clamped to host parallelism.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn with_workers<I>(workers: Workers, _kit: I) -> Self
    where
        I: Instruments,
    {
        let clamped = clamp_to_host(workers, host_worker_count());
        Self {
            selection: SchedulerSelection::Rayon(QueryWorkers(u32::from(clamped))),
            workers: clamped,
        }
    }

    /// Builds a single-worker pool that runs every job inline on the calling thread.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn current_thread<I>(_kit: I) -> Self
    where
        I: Instruments,
    {
        Self {
            selection: SchedulerSelection::Sequential,
            workers: WorkerCount::from(1_u32),
        }
    }

    /// Builds an unavailable worker pool carrying `reason` for error-path verification.
    #[must_use = "pass the unavailable WorkerPool into Linter or Runner"]
    pub fn unavailable(reason: impl Into<QueryDiagnostic>) -> Self {
        Self {
            selection: SchedulerSelection::Unavailable(reason.into()),
            workers: WorkerCount::from(1_u32),
        }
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

/// Per-root tabular [`QueryUseCase`] wrapper binding the caller's runtime repository root onto
/// `ryo_query::factory::new` on demand for `Runner::run`.
pub(crate) struct RepositoryRowsUseCaseImpl<B> {
    /// Bind the runtime canonical root to a composed `QueryUseCase`.
    pub(crate) bind: Result<B, QueryDiagnostic>,
}

impl<B, U> QueryUseCase for RepositoryRowsUseCaseImpl<B>
where
    B: Fn(RootPath) -> U + Send + Sync,
    U: QueryUseCase,
{
    fn query(&self, mut request: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        let bind = self.bind.as_ref().map_err(|reason| CoreQueryError::Query {
            reason: reason.0.clone(),
        })?;
        let root = if let Some(canonical) = connections::canonical_root_key(&request.root) {
            request.root = PathBuf::from(canonical.as_ref());
            canonical
        } else {
            RootPath::from(request.root.to_string_lossy().into_owned())
        };
        bind(root).query(request)
    }

    fn query_batch(
        &self,
        requests: Vec<BatchQueryRequest>,
    ) -> Vec<Result<CoreQueryReport, CoreQueryError>> {
        requests.into_iter().map(|req| self.query(req)).collect()
    }

    fn rows(&self, mut request: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        let bind = self.bind.as_ref().map_err(|reason| CoreQueryError::Query {
            reason: reason.0.clone(),
        })?;
        let root = if let Some(canonical) = connections::canonical_root_key(&request.root) {
            request.root = PathBuf::from(canonical.as_ref());
            canonical
        } else {
            RootPath::from(request.root.to_string_lossy().into_owned())
        };
        bind(root).rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        let bind = self.bind.as_ref().map_err(|reason| CoreQueryError::Query {
            reason: reason.0.clone(),
        })?;
        bind(RootPath::default()).check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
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
