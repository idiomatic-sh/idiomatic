//! Parse one structural rule or complete multi-stage query program.
use super::types::{MatchRule, PatternError, QueryProgram};
use crate::query_tokens::types::QueryView;

/// Structural syntax admission.
pub trait PatternServicePort: Send + Sync {
    /// Read a Stage-1 structural `match` rule without rewriting any edges as relation calls.
    ///
    /// # Errors
    ///
    /// Returns the offending document and byte offset on malformed input.
    fn parse(&self, source: QueryView<'_>) -> Result<MatchRule, PatternError>;

    /// Read a full RyoQL query program supporting `param`, Stage-1 `match`/`extract`, and Stage-2 `compare`.
    ///
    /// # Errors
    ///
    /// Returns the offending document and byte offset on malformed input.
    fn parse_program(&self, source: QueryView<'_>) -> Result<QueryProgram, PatternError>;
}
