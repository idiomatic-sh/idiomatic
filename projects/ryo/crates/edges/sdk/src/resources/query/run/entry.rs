//! `query run` SDK entries validating wire inputs before delegating to query workflows.

use super::errors::RunError;
use super::interface::{MultiFileRunEntryServicePort, RunEntryServicePort};
use super::multi_types::{MultiFileRunReport, MultiFileRunRequest};
use super::schemas;
use super::types::{RunReport, RunRequest};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::multi_file::MultiFileQueryUseCase;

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
        let report = self
            .operation
            .query(core_request)
            .map_err(schemas::map_query_error)?;
        tracing::debug!(
            files = report.files.len(),
            rejected = report.rejected_files.len()
        );
        Ok(schemas::write_report(report))
    }
}

/// SDK boundary adapter validating wire inputs before calling `MultiFileQueryUseCase`.
#[derive(Debug)]
pub(super) struct MultiFileRunEntryService<U> {
    /// Injected 2-stage multi-file query workflow.
    operation: U,
}

impl<U: MultiFileQueryUseCase> MultiFileRunEntryService<U> {
    /// Bind the caller-selected multi-file query workflow.
    pub(super) const fn new(operation: U) -> Self {
        Self { operation }
    }
}

impl<U: MultiFileQueryUseCase> MultiFileRunEntryServicePort for MultiFileRunEntryService<U> {
    fn run_multi(&mut self, request: MultiFileRunRequest) -> Result<MultiFileRunReport, RunError> {
        let core_request = schemas::read_multi_file(request)?;
        let report = self
            .operation
            .query_multi(core_request)
            .map_err(schemas::map_multi_error)?;
        tracing::debug!(
            files = report.files.len(),
            rejected = report.rejected_files.len(),
            compare_hits = report.compare_hits.len()
        );
        Ok(schemas::write_multi_report(report))
    }
}
