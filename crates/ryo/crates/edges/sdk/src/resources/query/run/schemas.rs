//! Checked wire shapes for the `query run` entry.

use ryo_query::RunRequest;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Caller-supplied `query::run` request checked to hold at least one query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunRequestSchema {
    /// Candidate run request.
    pub(super) request: RunRequest,
}

/// Refusal returned when a `query::run` request contains no queries.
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
