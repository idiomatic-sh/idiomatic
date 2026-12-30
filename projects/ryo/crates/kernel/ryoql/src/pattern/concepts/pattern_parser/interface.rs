//! Internal parser contract for single structural rules and multi-stage query programs.

use crate::pattern::types::{MatchRule, PatternError, QueryProgram};
use crate::query_tokens::types::QueryView;

/// Iterative structural RyoQL parser contract.
pub trait PatternParserServicePort: Send + Sync {
    /// Parse a single Stage-1 structural `match` rule with optional alternatives.
    ///
    /// # Errors
    ///
    /// Returns the offending document and byte offset on malformed input.
    fn parse_rule(&self, source: QueryView<'_>) -> Result<MatchRule, PatternError>;

    /// Parse a full multi-stage RyoQL query program (`param`, `match`/`extract`, `compare`).
    ///
    /// # Errors
    ///
    /// Returns the offending document and byte offset on malformed input.
    fn parse_program(&self, source: QueryView<'_>) -> Result<QueryProgram, PatternError>;
}
