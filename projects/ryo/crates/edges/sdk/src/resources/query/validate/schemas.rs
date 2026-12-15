//! Checked wire shapes for the `query validate` entry.
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{Attribution, ByteOffset, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Refusal message emitted when a validation request supplies a blank root query document.
const BLANK_QUERY_MESSAGE: &str = "query text is blank";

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
        if <&str>::from(ryo_ql_syntax::root(&schema.request.text))
            .trim()
            .is_empty()
        {
            return Err(ValidateRequestSchemaError::BlankRoot);
        }
        Ok(schema.request)
    }
}

/// Decodes `request` through [`ValidateRequestSchema`], mapping blank roots into [`ValidateError`].
///
/// # Errors
///
/// Returns [`ValidateError::Refused`] when the root query text is blank.
pub(super) fn read(request: ValidateRequest) -> Result<ValidateRequest, ValidateError> {
    let root_len = <&str>::from(ryo_ql_syntax::root(&request.text)).len();
    match ValidateRequest::try_from(ValidateRequestSchema { request }) {
        Ok(valid) => Ok(valid),
        Err(ValidateRequestSchemaError::BlankRoot) => Err(ValidateError::Refused {
            error: RefusedQuery {
                kind: RefusedKind::Syntax,
                message: RefusalMessage::from(String::from(BLANK_QUERY_MESSAGE)),
                span: QuerySpan {
                    start: ByteOffset::from(0_usize),
                    end: ByteOffset::from(root_len),
                },
                origin: Attribution::Unlocated,
            },
        }),
    }
}
