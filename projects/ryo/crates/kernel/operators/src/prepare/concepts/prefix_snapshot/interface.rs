//! Encoding a compiled prefix into the graph's shared pools.
use super::types::SyntaxPrefixSnapshot;
use crate::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use crate::prepare::concepts::step_snapshot::service::PoolEncoder;

/// Project compiled matchers into their persistent representation.
pub(crate) trait PrefixSnapshots {
    /// Snapshot a [`SyntaxPrefixProgram`], interning compiled regexes and globs into `pools`.
    fn snapshot_prefix(
        &self,
        prefix: &SyntaxPrefixProgram,
        pools: &mut PoolEncoder,
    ) -> SyntaxPrefixSnapshot;
}
