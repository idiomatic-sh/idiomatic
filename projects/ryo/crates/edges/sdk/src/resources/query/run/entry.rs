//! Dispatch checked SDK run requests to the selected query workflow.

use super::errors::RunError;
use super::interface::RunEntryServicePort;
use super::schemas;
use super::types::{RunPoint, RunReport, RunRequest};
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::RunRequest as CoreRunRequest;

/// Validates the SDK wire request before contacting the supplied query workflow.
pub(super) struct RunEntryService<W, I> {
    /// The operation selected at construction.
    workflow: W,
    /// Recorder supplied by the same registration as the workflow.
    instruments: I,
}

impl<W: QueryUseCase, I: Instruments> RunEntryService<W, I> {
    /// Retain the same workflow across all calls.
    pub(super) const fn new(workflow: W, instruments: I) -> Self {
        Self {
            workflow,
            instruments,
        }
    }
}

impl<W: QueryUseCase, I: Instruments> RunEntryServicePort for RunEntryService<W, I> {
    fn run(&self, request: RunRequest) -> Result<RunReport, RunError> {
        let checked = schemas::read(request)?;
        self.instruments.measure(RunPoint::Dispatch.into(), || {
            self.workflow
                .rows(CoreRunRequest::from(checked))
                .map(RunReport::from)
                .map_err(RunError::from)
        })
    }
}
