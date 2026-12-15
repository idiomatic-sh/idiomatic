//! Dispatch checked SDK run requests to the selected rows workflow.
use super::interface::RunEntryServicePort;
use super::schemas::read as read_run_request;
use super::types::{RunPoint, Runner};
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::rows::errors::RowsError;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::inbound::use_cases::rows::types::{RunReport, RunRequest};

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
        self.inner.run(request)
    }
}

/// Validates the SDK wire request before contacting the supplied rows workflow.
pub(super) struct RunEntryService<W, I> {
    /// The operation selected at construction.
    workflow: W,
    /// Recorder supplied by the same registration as the workflow.
    instruments: I,
}

impl<W: RowsUseCase, I: Instruments> RunEntryService<W, I> {
    /// Retain the same workflow across all calls.
    pub(super) const fn new(workflow: W, instruments: I) -> Self {
        Self {
            workflow,
            instruments,
        }
    }
}

impl<W: RowsUseCase, I: Instruments> RunEntryServicePort for RunEntryService<W, I> {
    fn run(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        let checked = read_run_request(request)?;
        self.instruments
            .measure(RunPoint::Dispatch.into(), || self.workflow.rows(checked))
    }
}

/// A registered query plan opens a fresh corpus at the requested root under one captured budget.
pub(crate) struct RepositoryRowsUseCaseImpl<M, B> {
    /// The memory probe selected at registration.
    pub(crate) memory: M,
    /// Bind the runtime root and measured budget to the configured query graph.
    pub(crate) bind: Result<B, ryo_query::Message>,
}

impl<M, B, U> RowsUseCase for RepositoryRowsUseCaseImpl<M, B>
where
    M: ryo_query::MemoryOutboundPort,
    B: Fn(ryo_language::RootPath, ryo_query::MemoryBytes) -> U + Send + Sync,
    U: RowsUseCase,
{
    fn rows(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        let bind = self.bind.as_ref().map_err(|reason| RowsError::Query {
            reason: reason.clone(),
        })?;
        let budget = self.memory.budget().map_err(|err| RowsError::Io {
            what: ryo_query::Port::Memory,
            reason: ryo_query::ReadFailure::from(err.to_string()),
        })?;
        let root = super::connections::canonical_root_key(&request.root).unwrap_or_else(|| {
            ryo_language::RootPath::from(request.root.to_string_lossy().into_owned())
        });
        bind(root, budget).rows(request)
    }
}
