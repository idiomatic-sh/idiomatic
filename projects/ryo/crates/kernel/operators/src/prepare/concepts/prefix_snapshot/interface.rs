//! Encoding a compiled prefix into the graph's shared pools.
use super::types::{PrefixMatcherSnapshot, SyntaxPrefixSnapshot};
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::prepare::concepts::prefix::types::{PrefixMatcher, SyntaxPrefixProgram};
use crate::prepare::concepts::snapshot::types::PreparedRestoreFault;
use crate::prepare::concepts::step_snapshot::types::PoolEncoder;
use crate::prepare::types::BoundNode;
use regex::bytes::Regex;

/// Project compiled matchers into their persistent representation.
pub trait PrefixSnapshotServicePort {
    /// Extract compiled matchers in program order.
    fn snap_matchers(&self, matchers: &[PrefixMatcher]) -> Vec<PrefixMatcherSnapshot>;
    /// Snapshot a [`SyntaxPrefixProgram`], interning compiled regexes and globs into `pools`.
    fn snapshot_prefix(
        &self,
        prefix: &SyntaxPrefixProgram,
        pools: &mut PoolEncoder,
    ) -> SyntaxPrefixSnapshot;

    /// Validate a stored prefix against restored nodes and pools.
    ///
    /// # Errors
    /// Rejects inconsistent node counts, invalid pool entries or invalid matcher references.
    fn restore_prefix(
        &self,
        snap: SyntaxPrefixSnapshot,
        regexes: &[Regex],
        globs: &[TextGlobProgram],
        nodes: &[BoundNode],
    ) -> Result<SyntaxPrefixProgram, PreparedRestoreFault>;
}
