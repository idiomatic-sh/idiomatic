//! Parse one structural rule.
use super::types::{MatchRule, PatternError};
use crate::query_tokens::types::QueryView;

/// Structural syntax admission.
pub trait PatternServicePort: Send + Sync {
    /// Read a rule without rewriting any edges as relation calls.
    ///
    /// # Errors
    ///
    /// Returns the offending document and byte offset on malformed input.
    fn parse(&self, source: QueryView<'_>) -> Result<MatchRule, PatternError>;
}
