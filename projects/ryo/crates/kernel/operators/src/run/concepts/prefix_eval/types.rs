//! Scratch records used while seeding active matchers.
use crate::prepare::concepts::steps::types::RelationInput;
use crate::run::types::NativeExtent;
use ryo_table::Count;

/// Cached relation-extent pair avoiding repeated callback lookups inside `seed_active_states`.
#[derive(Clone, Copy)]
pub(super) struct CachedRelationExtent {
    /// Cached relation input ordinal.
    pub(super) relation: RelationInput,
    /// Resolved native extent for `relation`.
    pub(super) extent: NativeExtent,
}

/// Counts of runnable single-node, multi-hop, and union matchers seeded for the current file.
#[derive(Clone, Copy)]
pub(super) struct SeededCounts {
    /// Active single-node CSR matchers.
    pub(super) single_nodes: Count,
    /// Active multi-hop tree-pattern matchers.
    pub(super) patterns: Count,
    /// Active union matchers.
    pub(super) unions: Count,
}
