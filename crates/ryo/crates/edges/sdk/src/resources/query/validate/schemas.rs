//! Checked wire shapes for the `query validate` entry.

use ryo_ryoql::syntax::service::root as query_root;
use ryo_validate::ValidateRequest;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Caller-supplied validation request checked to have a non-blank root document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ValidateRequestSchema {
    /// Candidate validation request.
    pub(super) request: ValidateRequest,
}

/// Refusal returned when a validation request's root query text is blank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidateRequestSchemaError {
    /// Root query text contained only whitespace.
    BlankRoot,
}

impl TryFrom<ValidateRequestSchema> for ValidateRequest {
    type Error = ValidateRequestSchemaError;

    fn try_from(schema: ValidateRequestSchema) -> Result<Self, Self::Error> {
        if <&str>::from(query_root(&schema.request.text))
            .trim()
            .is_empty()
        {
            return Err(ValidateRequestSchemaError::BlankRoot);
        }
        Ok(schema.request)
    }
}
