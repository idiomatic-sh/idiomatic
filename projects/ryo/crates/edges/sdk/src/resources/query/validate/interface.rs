//! Public query validate entry contracts.

use super::errors::ValidateError;
use super::types::{ValidateReport, ValidateRequest, Validator};

/// Executes validation with the SDK's instrumentation.
pub trait ValidateEntryServicePort: Send + Sync {
    /// Check the request and dispatch it to the selected workflow.
    ///
    /// # Errors
    /// Returns the syntax, typing, lowering or kind-checking failure.
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
}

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
