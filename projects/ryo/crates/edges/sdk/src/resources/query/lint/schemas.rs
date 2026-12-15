//! Empty lint batches complete immediately without entering a measured workflow.
use ryo_query::application::pipeline::types::CorpusQueryRequest as QueryRequest;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Only nonempty batches reach the workflow and its dispatch clock.
pub(super) fn read(requests: Vec<QueryRequest>) -> Result<Vec<QueryRequest>, LintSchemaError> {
    Vec::try_from(LintSchema(requests))
}

/// Caller-supplied batch of lint requests.
pub(super) struct LintSchema(pub(super) Vec<QueryRequest>);

/// No requests require dispatch.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LintSchemaError {
    /// The caller submitted no work.
    Empty,
}

impl TryFrom<LintSchema> for Vec<QueryRequest> {
    type Error = LintSchemaError;

    fn try_from(batch: LintSchema) -> Result<Self, Self::Error> {
        if batch.0.is_empty() {
            Err(LintSchemaError::Empty)
        } else {
            Ok(batch.0)
        }
    }
}
