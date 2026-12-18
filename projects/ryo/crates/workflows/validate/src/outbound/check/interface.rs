//! What the `check` port asks of RyoQL: front check, success summary, and unknown-kind location.

use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{CheckedQuery, QueryRequest, QuerySummary};
use ryo_ryoql::query_tokens::types::{Attribution, QueryView};

/// The front check, success summary, and unknown-word location that validate consumes.
pub(crate) trait CheckOutboundPort: Send + Sync {
    /// Parses and checks the query; returns the linked query with its inputs or the check's refusal.
    ///
    /// # Errors
    ///
    /// Returns [`CheckError`] when parsing, linking, observation input checks, or declaration checks fail.
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError>;

    /// Collects catalog and named reads and written operators after judge succeeds, once in first-use order.
    fn summary(&self, checked: &CheckedQuery) -> QuerySummary;

    /// Finds where the linked query compares `word` with `kind`: `Located` when compared once, `Unlocated` otherwise.
    fn locate(&self, checked: &CheckedQuery, word: QueryView<'_>) -> Attribution;
}
