//! Scratch records used while seeding active matchers.
use crate::compare::types::LiteralWord;
use crate::run::types::NativeExtent;
use crate::run::types::TextCarriage;
use crate::steps::types::RelationInput;
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::Presence;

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

/// Per-kind position slices and vocabulary metadata passed to `eval_kind_bucket`.
pub(crate) struct KindBucketSlice<'a> {
    /// Interned dictionary word for the active kind.
    pub(super) kind_word: LiteralWord,
    /// Whether elements of this kind carry source text.
    pub(super) carriage: TextCarriage,
    /// Whether the tree contains embedded segments past `own_end`.
    pub(super) has_embedded: Presence,
    /// Host-file positions of this kind (`< own_end`).
    pub(super) own_ids: &'a [Position],
    /// All positions of this kind (host + embedded).
    pub(super) ids: &'a [Position],
}
