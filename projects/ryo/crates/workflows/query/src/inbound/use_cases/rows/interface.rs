//! Contract for the `rows` inbound use case.

use super::errors::RowsError;
use super::types::{RunReport, RunRequest};

/// Executes queries over a repository root under a resident-memory budget and returns a finished
/// tabular report.
pub trait RowsUseCase: Send + Sync {
    /// Runs `request.queries` over `request.root`, keeping every row count in `total` and up to
    /// `request.limit` rows in `rows`.
    ///
    /// # Errors
    ///
    /// Returns [`RowsError`] on non-text root paths, refused queries, corpus or memory I/O errors,
    /// budget violations before or after execution, or evaluation failures.
    fn rows(&self, request: RunRequest) -> Result<RunReport, RowsError>;
}
