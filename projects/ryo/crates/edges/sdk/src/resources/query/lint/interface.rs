//! Caller-facing lint operation.
use ryo_query::application::pipeline::types::{CorpusQueryRequest as QueryRequest, QueryReport};
use ryo_query::inbound::use_cases::query::errors::QueryError;

/// Executes a complete lint round with the SDK's instrumentation and root routing.
pub trait LintEntryServicePort: Send + Sync {
    /// Return one result per request, in input order.
    fn lint(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>>;
}
