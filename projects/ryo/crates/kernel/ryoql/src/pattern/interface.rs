//! Parse one structural rule.
use super::types::MatchRule;
use crate::query_tokens::types::{ByteOffset, QueryView};

/// Structural syntax admission.
pub trait PatternServicePort: Send + Sync {
    /// Read a rule without rewriting any edges as relation calls.
    ///
    /// # Errors
    ///
    /// Returns the first unconsumed byte on malformed input.
    fn parse(&self, source: QueryView<'_>) -> Result<MatchRule, ByteOffset>;
}
