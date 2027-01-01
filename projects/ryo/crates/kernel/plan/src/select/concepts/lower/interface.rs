//! Contract for the internal `select::concepts::lower` sub-concept.

use crate::query_builder::schema::MultiQuerySpec;
use crate::select::errors::ArenaLowerError;
use crate::select::types::Query;
use ryo_relations::table::types::Count;

/// Internal lowering service contract translating flat selector arenas into canonical query plans.
pub trait LowerServicePort: Send + Sync {
    /// Lower any `Selector`, `CountSelector`, `CrossSelector`, or `Query` into a canonical `MultiQuerySpec`.
    ///
    /// # Errors
    /// Returns [`ArenaLowerError`] when any arm arena is invalid, cyclic, or violates stage rules.
    fn lower(&self, query: impl Into<Query>) -> Result<MultiQuerySpec, ArenaLowerError>;

    /// Lower `query` scoped by zero-based pack `rule_ordinal`.
    ///
    /// # Errors
    /// Returns [`ArenaLowerError`] when any arm arena is invalid, cyclic, or violates stage rules.
    fn lower_rule(
        &self,
        query: impl Into<Query>,
        rule_ordinal: Count,
    ) -> Result<MultiQuerySpec, ArenaLowerError>;
}
