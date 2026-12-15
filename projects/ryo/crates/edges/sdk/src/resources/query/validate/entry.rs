//! Dispatch requests through the workflow held by the SDK validator.

use super::interface::ValidateEntryServicePort;
use super::schemas::read as read_validate_request;
use super::types::{ValidationPoint, Validator};
use instrumentation::Instruments;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};

impl<U: ValidateEntryServicePort> Validator<U> {
    /// Validates a RyoQL query against the registered languages without running it over a
    /// repository.
    ///
    /// # Errors
    ///
    /// Returns [`ValidateError`] when syntax, typing, lowering, or kind checking refuses the
    /// query.
    pub fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        self.inner.validate(request)
    }
}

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
        let checked = read_validate_request(request)?;
        self.instruments
            .measure(ValidationPoint::Dispatch.into(), || {
                self.workflow.validate(checked)
            })
    }
}
