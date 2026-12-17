//! Mutable working data of the compaction pass.
use crate::screen::concepts::compile::types::WitnessEdge;
use crate::screen::concepts::compile::types::{DomainId, NeedId, ScreenDomain, ScreenNeed};
use crate::screen::concepts::word_patterns::types::CompiledPattern;
use rustc_hash::FxHashMap;
use ryo_table::table::types::Count;

/// Compaction map remapping old instruction indices to compact surviving indices.
pub(super) struct CompactArena<T> {
    /// Original instruction vector consumed in place.
    pub(super) old: Vec<T>,
    /// Remapped destination index per old index, or `Count::from(UNSEEN_INDEX)`.
    pub(super) remap: Vec<Count>,
    /// Surviving compacted instructions.
    pub(super) kept: Vec<T>,
}

/// Reachability compactor preserving canonical `ANY`/`EMPTY` slots and algebraic identities.
pub(super) struct ReachableCompactor<'a> {
    /// Compiled patterns checked when resolving `InvalidPattern`.
    pub(super) patterns: &'a [CompiledPattern],
    /// Node domain compaction arena.
    pub(super) domains: CompactArena<ScreenDomain>,
    /// File need compaction arena.
    pub(super) needs: CompactArena<ScreenNeed>,
    /// Deduplication map from compacted `DomainId` to compacted `NeedId` for `Need::Some`.
    pub(super) some_by_domain: Vec<Count>,
    /// Structural deduplication map for compacted domains (hash-consing shared syntax/fact witnesses).
    pub(super) domain_dedup: FxHashMap<ScreenDomain, DomainId>,
    /// Structural deduplication map for compacted needs (hash-consing shared predicates).
    pub(super) need_dedup: FxHashMap<ScreenNeed, NeedId>,
    /// Original `NeedId` index for each kept compacted need.
    pub(super) need_origins: Vec<Count>,
}

/// Lazy neighbor edges indexed by the candidate domain.
pub(super) struct LazyEdges(pub(super) Vec<Option<WitnessEdge>>);
