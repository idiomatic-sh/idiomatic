//! Checked wire shapes for the `query run` entry.

use super::constants::EMPTY_QUERIES_MESSAGE;
use super::errors::RunError;
use super::types::RunRequest;
use ryo_query::inbound::use_cases::query::types::QueryDiagnostic;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Caller-supplied `Runner::run` request checked to hold at least one query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunRequestSchema {
    /// Candidate run request.
    pub(super) request: RunRequest,
}

/// Refusal returned when a `Runner::run` request contains no queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RunRequestSchemaError {
    /// No queries were supplied.
    EmptyQueries,
}

impl TryFrom<RunRequestSchema> for RunRequest {
    type Error = RunRequestSchemaError;

    fn try_from(schema: RunRequestSchema) -> Result<Self, Self::Error> {
        if schema.request.queries.is_empty() {
            return Err(RunRequestSchemaError::EmptyQueries);
        }
        Ok(schema.request)
    }
}

/// Decodes `request` through [`RunRequestSchema`], mapping empty query lists into [`RowsError`].
///
/// # Errors
///
/// Returns [`RowsError::Query`] when no queries were supplied or [`RowsError::PathNotText`] when
/// `request.root` is not valid UTF-8.
pub(super) fn read(request: RunRequest) -> Result<RunRequest, RunError> {
    match RunRequest::try_from(RunRequestSchema { request }) {
        Ok(valid) if valid.root.to_str().is_none() => {
            Err(RunError::PathNotText { path: valid.root })
        }
        Ok(valid) => Ok(valid),
        Err(RunRequestSchemaError::EmptyQueries) => Err(RunError::Query {
            reason: QueryDiagnostic::from(EMPTY_QUERIES_MESSAGE),
        }),
    }
}
