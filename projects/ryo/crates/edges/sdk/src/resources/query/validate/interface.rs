//! Public query validate entry contracts.

use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::types::ValidateReport;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;

/// Executes validation with the SDK's instrumentation.
pub trait ValidateEntryServicePort: Send + Sync {
    /// Validate a checked request against the registered languages.
    ///
    /// # Errors
    /// Returns the syntax, typing, lowering or kind-checking failure.
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
}
