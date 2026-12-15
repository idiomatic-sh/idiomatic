//! Public query validate entry contracts.

use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::types::ValidateReport;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;

/// Executes validation with the SDK's instrumentation.
pub trait ValidateEntryServicePort: Send + Sync {
    /// Check the request and dispatch it to the selected workflow.
    ///
    /// # Errors
    /// Returns the syntax, typing, lowering or kind-checking failure.
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
}
