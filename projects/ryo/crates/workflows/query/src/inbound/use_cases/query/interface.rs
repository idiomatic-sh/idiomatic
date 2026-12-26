//! Inbound batch query contract for structural execution.

use super::errors::QueryError;
use super::types::{QueryReport, QueryRequest};

/// Execute a bound compiled structural pack over a batch of source files.
pub trait QueryUseCase {
    /// Evaluate every file in `request` in deterministic order.
    ///
    /// # Errors
    /// Returns [`QueryError::EmptyFiles`] when no files are provided, or propagates walk failures other than `WalkError::Rejected`.
    fn query(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError>;
}
