//! `query run` SDK entry delegating to an injected `QueryUseCase`.

use super::errors::RunError;
use super::interface::RunEntryServicePort;
use super::schemas;
use super::types::{RunReport, RunRequest};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// SDK boundary adapter validating wire inputs before calling `QueryUseCase`.
#[derive(Debug)]
pub(super) struct RunEntryService<U> {
    /// Injected batch query workflow.
    operation: U,
}

impl<U: QueryUseCase> RunEntryService<U> {
    /// Bind the caller-selected query workflow.
    pub(super) const fn new(operation: U) -> Self {
        Self { operation }
    }
}

impl<U: QueryUseCase> RunEntryServicePort for RunEntryService<U> {
    fn run(&mut self, request: RunRequest) -> Result<RunReport, RunError> {
        let core_request = schemas::read(request)?;
        let report = self.operation.query(core_request)?;
        tracing::debug!(files = report.files.len());
        Ok(RunReport {
            files: report.files,
            profile: report.profile,
        })
    }
}
