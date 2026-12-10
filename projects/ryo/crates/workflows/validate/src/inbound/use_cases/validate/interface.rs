//! The `validate` use case contract offered to the SDK and CLI edges.

use super::errors::ValidateError;
use super::types::{ValidateReport, ValidateRequest};

/// The verdict on one RyoQL query, offered to the SDK and CLI edges.
pub trait ValidateUseCase: Send + Sync {
    /// Asks for kinds first, checks one query, and judges it after the front check succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`ValidateError::Refused`], [`ValidateError::Uncompilable`], or [`ValidateError::UnknownKind`].
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError>;
}
