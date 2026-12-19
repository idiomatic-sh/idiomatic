//! Dispatch requests through the workflow held by the SDK validator.

use super::errors::ValidateError;
use super::interface::ValidateEntryServicePort;
use super::schemas;
use super::types::{ValidateReport, ValidateRequest, ValidationPoint};
use instrumentation::Instruments;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest as CoreValidateRequest;

/// Bind one workflow to the SDK recorder for every dispatch.
pub(super) struct ValidateEntryService<V, I> {
    /// Composed validator selected by the caller.
    workflow: V,
    /// Measurement kit supplied at construction.
    instruments: I,
}

impl<V: ValidateUseCase, I: Instruments> ValidateEntryService<V, I> {
    /// Keep both collaborators for the lifetime of this entry.
    pub(super) const fn new(workflow: V, instruments: I) -> Self {
        Self {
            workflow,
            instruments,
        }
    }
}

impl<V: ValidateUseCase, I: Instruments> ValidateEntryServicePort for ValidateEntryService<V, I> {
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        let checked = schemas::read(request)?;
        self.instruments
            .measure(ValidationPoint::Dispatch.into(), || {
                self.workflow
                    .validate(CoreValidateRequest::from(checked))
                    .map(ValidateReport::from)
                    .map_err(ValidateError::from)
            })
    }
}
