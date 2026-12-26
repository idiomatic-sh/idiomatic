//! Checked wire shapes for the `query run` SDK entry.

use super::errors::RunError;
use super::types::RunRequest;
use ryo_query::inbound::use_cases::query::types::QueryRequest;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Wire shape for caller-supplied batch execution requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunRequestSchema {
    /// Unchecked caller batch request.
    pub(super) request: RunRequest,
}

/// Refusal emitted when `RunRequestSchema` fails boundary validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum RunRequestSchemaError {
    /// The supplied batch contained no files.
    #[error("query batch is empty")]
    EmptyFiles,
    /// A file entry carried a blank path.
    #[error("source file path is blank")]
    BlankPath,
}

impl TryFrom<RunRequestSchema> for QueryRequest {
    type Error = RunRequestSchemaError;

    fn try_from(schema: RunRequestSchema) -> Result<Self, Self::Error> {
        if schema.request.files.is_empty() {
            return Err(RunRequestSchemaError::EmptyFiles);
        }
        if schema
            .request
            .files
            .iter()
            .any(|file| file.path.0.trim().is_empty())
        {
            return Err(RunRequestSchemaError::BlankPath);
        }
        Ok(Self {
            files: schema.request.files,
            recording: schema.request.recording,
        })
    }
}

/// Decode and validate a wire batch request into a core `QueryRequest`.
pub(super) fn read(request: RunRequest) -> Result<QueryRequest, RunError> {
    QueryRequest::try_from(RunRequestSchema { request }).map_err(|err| match err {
        RunRequestSchemaError::EmptyFiles => RunError::EmptyFiles,
        RunRequestSchemaError::BlankPath => RunError::BlankPath,
    })
}
