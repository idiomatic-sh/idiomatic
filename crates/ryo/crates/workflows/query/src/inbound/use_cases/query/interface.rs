//! Contract for the `query` inbound use case.

use super::errors::QueryError;
use crate::application::pipeline::types::{QueryReport, QueryRequest};

/// Executes a batch of query requests over repository corpora, answering one report or refusal per
/// request in original request order.
pub trait QueryUseCase: Send + Sync {
    /// Runs every request in `requests` as one coordinated job and answers one `Result` per slot.
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>>;
}
