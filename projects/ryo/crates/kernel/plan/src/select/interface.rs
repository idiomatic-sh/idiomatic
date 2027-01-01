//! Public service contract for lowering fluent [`crate::select::types::Query`], `Selector`, `CountSelector`, and `CrossSelector` values into canonical query plans.

use super::errors::ArenaLowerError;
use super::types::Query;
use crate::query_builder::schema::MultiQuerySpec;
use ryo_relations::table::types::Count;

/// Lower fluent selector arenas into canonical single-file and multi-file query specifications.
pub trait SelectServicePort: Send + Sync {
    /// Lower any `Selector`, `CountSelector`, `CrossSelector`, or `Query` into a canonical `MultiQuerySpec`.
    ///
    /// # Errors
    /// Returns [`ArenaLowerError`] when any arm arena is invalid, cyclic, or violates stage rules.
    fn lower(&self, query: impl Into<Query>) -> Result<MultiQuerySpec, ArenaLowerError>;

    /// Lower `query` with a pack-scoped zero-based `rule_ordinal` isolating synthetic relation names.
    ///
    /// # Errors
    /// Returns [`ArenaLowerError`] when any arm arena is invalid, cyclic, or violates stage rules.
    fn lower_rule(
        &self,
        query: impl Into<Query>,
        rule_ordinal: Count,
    ) -> Result<MultiQuerySpec, ArenaLowerError>;
}
