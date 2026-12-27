//! Pure state, cache, and candidate helpers on `matcher::types` work data.

use super::super::types::{
    CachedDirectItem, Cand, CandFound, CollectKeysBase, DescIndexTag, DescKeyCache, DescKeyIndex,
    DescLookupEntry, DirectItemsCache, DirectItemsGranularity, DirectItemsSlot, EndFrame,
    MatcherState, PcPos, RegIdx, RegSlot, RootNode, RootTokenCache, RootTokenState, SiblingBucket,
    SiblingIndexTag, SiblingKeyCache, SiblingKeyIndex, SlotLookup, SlotSelect,
};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_match::schema::NodeIdentity;
use crate::direct_match::schema::internal::{AncCountQuery, MAX_VM_REGS};
use crate::direct_walk::schema::AncestorFrame;
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::MatchElement;
use std::array;

/// Construct a fresh reusable `MatcherState` with zero eager per-file heap allocations.
pub(super) fn new_state<Node>() -> MatcherState<Node> {
    MatcherState {
        root_node: RootNode::Unset,
        root_tokens: Vec::new(),
        root_tokens_state: RootTokenState::Empty,
        cache_root_tokens: RootTokenCache::Direct,
        sibling_index: SiblingKeyCache {
            slots: array::from_fn(|_| empty_sibling_index()),
            lru_tick: 0,
            next_gen: 0,
        },
        desc_index: DescKeyCache {
            slots: Vec::new(),
            slot_lookup: FxHashMap::default(),
            next_gen: 0,
            active_pinned: 0,
            peak_pinned: 0,
            probe_visits: 0,
            anc_walk_steps: 0,
        },
        nodes_buf: Vec::new(),
        toks_buf: Vec::new(),
        sib_scratch: Vec::new(),
        field_counts: FxHashMap::default(),
        direct_items: DirectItemsCache {
            slots: array::from_fn(|_| DirectItemsSlot {
                owner: RootNode::Unset,
                granularity: DirectItemsGranularity::NodesOnly,
                sorted_by_start: Flag::Lowered,
                last_used: 0,
                items: Vec::new(),
            }),
            lru_tick: 0,
        },
        regs: array::from_fn(|_| RegSlot::Unset),
        slots: Vec::new(),
        conts: [EndFrame::Emit; MAX_VM_REGS],
        cont_end_pc: [PcPos(u16::MAX); MAX_VM_REGS],
        cont_depth: Count(0),
        snap_slots: Vec::new(),
        snap_ends: Vec::new(),
        key_stack: Vec::new(),
        collect_keys_base: CollectKeysBase::Inactive,
        anc_save: Vec::new(),
        anc_pool: Vec::new(),
        anc_pool_peak: 0,
        anc_query_counts: Vec::new(),
        anc_query_save: Vec::new(),
        anc_probe_memo: FxHashMap::default(),
        anc_chain_memo: FxHashMap::default(),
        anc_chain_scratch: Vec::new(),
        desc_stack: Vec::new(),
        sem_neg_memo: FxHashMap::default(),
        tuple_buf: Vec::new(),
    }
}

/// Construct an unset `SiblingIndexTag` sentinel.
pub(super) fn empty_sibling_tag<Node>() -> SiblingIndexTag<Node> {
    SiblingIndexTag {
        owner: RootNode::Unset,
        edge: EdgeId(0),
        granularity: DirectItemsGranularity::NodesOnly,
    }
}

/// Construct an empty `SiblingKeyIndex` LRU cache slot.
fn empty_sibling_index<Node>() -> SiblingKeyIndex<Node> {
    SiblingKeyIndex {
        tag: empty_sibling_tag(),
        buckets: FxHashMap::default(),
        has_any_duplicate: Flag::Raised,
        last_used: 0,
        build_gen: 0,
        build_depth: 0,
    }
}

/// Construct an unset `DescIndexTag` sentinel.
pub(super) fn empty_desc_tag<Node>() -> DescIndexTag<Node> {
    DescIndexTag {
        owner: RootNode::Unset,
        owner_id: NodeIdentity {
            start: Offset(0),
            end: Offset(0),
            kind: KindBits(0),
        },
        edge: EdgeId(0),
    }
}

/// Construct an empty `DescKeyIndex` slot.
fn empty_desc_index<Node>() -> DescKeyIndex<Node> {
    DescKeyIndex {
        tag: empty_desc_tag(),
        cands: Vec::new(),
        anc_pool: Vec::new(),
        cand_anc_counts: Vec::new(),
        buckets: FxHashMap::default(),
        multi_bucket_keys: Vec::new(),
        build_gen: 0,
        build_depth: 0,
    }
}

impl<Node> Cand<Node>
where
    Node: Copy,
{
    /// Return the byte span covered by this node or token candidate.
    #[inline]
    pub(super) const fn span(self) -> ByteSpan {
        match self {
            Self::Node { facts, .. } => facts.span,
            Self::Token { token, .. } => token.span,
        }
    }
}

impl<Node> MatcherState<Node>
where
    Node: Copy,
{
    /// Read a VM register by index, returning `WalkError::Library` if unset or out of bounds.
    #[inline]
    pub(super) fn reg(&self, reg: RegIdx) -> Result<Cand<Node>, WalkError> {
        match self.regs.get(usize::from(reg.0)).copied() {
            Some(RegSlot::Bound(cand)) => Ok(cand),
            Some(RegSlot::Unset) | None => Err(WalkError::Library),
        }
    }

    /// Write `cand` into inline VM register `idx`.
    #[inline]
    pub(super) fn set_reg(&mut self, idx: Count, cand: Cand<Node>) {
        if let Some(slot) = self.regs.get_mut(idx.0) {
            *slot = RegSlot::Bound(cand);
        }
    }

    /// Look up the first bound capture slot matching `want`.
    #[inline]
    pub(super) fn find_slot(&self, want: Count) -> SlotLookup<Node> {
        match self.slots.iter().find(|bound| bound.slot == want).copied() {
            Some(bound) => SlotLookup::Found(bound),
            None => SlotLookup::Absent,
        }
    }

    /// Look up `want` for pruning/bounds while remaining 100% outer-slot independent during `CollectKeys`.
    #[inline]
    pub(super) fn find_slot_for_pruning(&self, want: Count) -> SlotLookup<Node> {
        match self.collect_keys_base {
            CollectKeysBase::Inactive => self.find_slot(want),
            CollectKeysBase::Active(base) => match self
                .slots
                .get(base.0..)
                .and_then(|inner| inner.iter().find(|bound| bound.slot == want))
                .copied()
            {
                Some(bound) => SlotLookup::Found(bound),
                None => SlotLookup::Absent,
            },
        }
    }

    /// Look up the most recently bound capture slot matching `want`.
    #[inline]
    pub(super) fn find_latest_slot(&self, want: Count) -> SlotLookup<Node> {
        match self
            .slots
            .iter()
            .rev()
            .find(|bound| bound.slot == want)
            .copied()
        {
            Some(bound) => SlotLookup::Found(bound),
            None => SlotLookup::Absent,
        }
    }
}

impl<Node> CachedDirectItem<Node>
where
    Node: Copy,
{
    /// Return the start byte offset of this cached direct child item.
    #[inline]
    pub(super) const fn start_offset(&self) -> Offset {
        match *self {
            Self::Node { facts, .. } => facts.span.start,
            Self::Token { token, .. } => token.span.start,
        }
    }

    /// Return the end byte offset of this cached direct child item.
    #[inline]
    pub(super) const fn end_offset(&self) -> Offset {
        match *self {
            Self::Node { facts, .. } => facts.span.end,
            Self::Token { token, .. } => token.span.end,
        }
    }

    /// Return `Flag::Raised` if this item is an AST node or a significant (non-trivia) token.
    #[inline]
    pub(super) const fn is_significant(&self) -> Flag {
        if matches!(
            self,
            Self::Node { .. }
                | Self::Token {
                    token: SyntaxToken {
                        significance: TokenSignificance::Significant,
                        ..
                    },
                    ..
                }
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Project this cached direct child item into a VM candidate matching `element`.
    #[inline]
    pub(super) const fn into_cand(
        self,
        parent: AncestorFrame<Node>,
        element: MatchElement,
    ) -> CandFound<Node> {
        match self {
            Self::Node { node, facts, idx } if !matches!(element, MatchElement::Token) => {
                CandFound::Found(Cand::Node {
                    node,
                    facts,
                    fi: idx,
                })
            }
            Self::Token { token, idx } if !matches!(element, MatchElement::Node) => {
                CandFound::Found(Cand::Token {
                    owner: parent,
                    token,
                    fi: idx,
                    pos: idx,
                })
            }
            Self::Node { .. } | Self::Token { .. } => CandFound::Absent,
        }
    }
}

impl DirectItemsGranularity {
    /// Return `Flag::Raised` when a cache slot populated with `self` satisfies `needed`.
    #[inline]
    pub(super) const fn satisfies(self, needed: Self) -> Flag {
        let ok = matches!(
            (self, needed),
            (
                Self::AllTokens,
                Self::NodesOnly | Self::SignificantTokens | Self::AllTokens
            ) | (
                Self::SignificantTokens,
                Self::NodesOnly | Self::SignificantTokens
            ) | (Self::NodesOnly, Self::NodesOnly)
        );
        if ok { Flag::Raised } else { Flag::Lowered }
    }
}

impl SiblingBucket {
    /// Append candidate index `cand_idx` to this hash bucket without duplicating the last entry.
    pub(super) fn push_dedup(&mut self, cand_idx: Count) {
        match self {
            Self::One(first) => {
                if *first != cand_idx {
                    let prev = *first;
                    *self = Self::Many(vec![prev, cand_idx]);
                }
            }
            Self::Many(list) => {
                if list.last() != Some(&cand_idx) {
                    list.push(cand_idx);
                }
            }
        }
    }
}

impl<Node> SiblingKeyCache<Node>
where
    Node: PartialEq,
{
    /// Return the index of the least-recently-used unpinned sibling key cache slot.
    #[inline]
    pub(super) fn lru_slot(&self) -> Result<Count, WalkError> {
        let mut found = Flag::Lowered;
        let mut best_idx = 0_usize;
        let mut best_tick = u64::MAX;
        for (idx, slot) in self.slots.iter().enumerate() {
            if slot.build_depth != 0 {
                continue;
            }
            if found == Flag::Lowered || slot.last_used < best_tick {
                found = Flag::Raised;
                best_tick = slot.last_used;
                best_idx = idx;
            }
        }
        if found == Flag::Raised {
            Ok(Count(best_idx))
        } else {
            Err(WalkError::Library)
        }
    }

    /// Select the matching unpinned slot for `tag` or evict the LRU unpinned slot, updating timestamps.
    #[inline]
    pub(super) fn select(&mut self, tag: &SiblingIndexTag<Node>) -> Result<SlotSelect, WalkError> {
        self.lru_tick = self.lru_tick.wrapping_add(1);
        let tick = self.lru_tick;
        if let Some(idx) = self
            .slots
            .iter()
            .position(|slot| slot.build_depth == 0 && &slot.tag == tag)
        {
            if let Some(slot) = self.slots.get_mut(idx) {
                slot.last_used = tick;
            }
            return Ok(SlotSelect {
                idx: Count(idx),
                hit: Flag::Raised,
            });
        }
        let idx = self.lru_slot()?.0;
        if let Some(slot) = self.slots.get_mut(idx) {
            slot.last_used = tick;
        }
        Ok(SlotSelect {
            idx: Count(idx),
            hit: Flag::Lowered,
        })
    }
}

impl<Node> DescKeyCache<Node>
where
    Node: PartialEq,
{
    /// Select the matching unpinned slot for `tag` in O(1) or grow cleanly with zero LRU eviction.
    #[inline]
    pub(super) fn select(&mut self, tag: &DescIndexTag<Node>) -> SlotSelect {
        let lookup_key = (tag.owner_id, tag.edge);
        if let Some(entry) = self.slot_lookup.get(&lookup_key) {
            let hit_idx = match entry {
                DescLookupEntry::One(idx) => self
                    .slots
                    .get(*idx)
                    .is_some_and(|slot| slot.build_depth == 0 && slot.tag.owner == tag.owner)
                    .then_some(*idx),
                DescLookupEntry::Many(indices) => indices.iter().copied().find(|idx| {
                    self.slots
                        .get(*idx)
                        .is_some_and(|slot| slot.build_depth == 0 && slot.tag.owner == tag.owner)
                }),
            };
            if let Some(idx) = hit_idx {
                return SlotSelect {
                    idx: Count(idx),
                    hit: Flag::Raised,
                };
            }
        }
        let idx = self.slots.len();
        self.slots.push(empty_desc_index());
        match self.slot_lookup.get_mut(&lookup_key) {
            Some(DescLookupEntry::One(existing)) => {
                let prev = *existing;
                if let Some(slot_entry) = self.slot_lookup.get_mut(&lookup_key) {
                    *slot_entry = DescLookupEntry::Many(vec![prev, idx]);
                }
            }
            Some(DescLookupEntry::Many(list)) => {
                list.push(idx);
            }
            None => {
                self.slot_lookup
                    .extend([(lookup_key, DescLookupEntry::One(idx))]);
            }
        }
        SlotSelect {
            idx: Count(idx),
            hit: Flag::Lowered,
        }
    }
}

/// Increment every `AncCountQuery` counter whose sorted `kinds` contains `kind` in O(Q).
#[inline]
pub(super) fn anc_counts_add_kind(
    counts: &mut [u32],
    queries: &[AncCountQuery],
    kind: KindBits,
) -> Result<(), WalkError> {
    if queries.is_empty() {
        return Ok(());
    }
    for (count, query) in counts.iter_mut().zip(queries.iter()) {
        if query.kinds.binary_search(&kind).is_ok() {
            *count = count.checked_add(1).ok_or(WalkError::Library)?;
        }
    }
    Ok(())
}

/// Decrement every `AncCountQuery` counter whose sorted `kinds` contains `kind` in O(Q).
#[inline]
pub(super) fn anc_counts_sub_kind(counts: &mut [u32], queries: &[AncCountQuery], kind: KindBits) {
    if queries.is_empty() {
        return;
    }
    for (count, query) in counts.iter_mut().zip(queries.iter()) {
        if query.kinds.binary_search(&kind).is_ok() {
            *count = count.saturating_sub(1);
        }
    }
}

/// Initialize `counts` from `base` and `extra` ancestor slices once at VM entry.
pub(super) fn anc_counts_init<Node>(
    counts: &mut Vec<u32>,
    queries: &[AncCountQuery],
    base: &[AncestorFrame<Node>],
    extra: &[AncestorFrame<Node>],
) -> Result<(), WalkError> {
    counts.clear();
    if queries.is_empty() {
        return Ok(());
    }
    counts.resize(queries.len(), 0);
    for frame in base {
        anc_counts_add_kind(counts, queries, frame.kind)?;
    }
    for frame in extra {
        anc_counts_add_kind(counts, queries, frame.kind)?;
    }
    Ok(())
}

/// Subtract counts for every frame in `frames` from `counts`.
pub(super) fn anc_counts_sub_slice<Node>(
    counts: &mut [u32],
    queries: &[AncCountQuery],
    frames: &[AncestorFrame<Node>],
) {
    if queries.is_empty() {
        return;
    }
    for frame in frames {
        anc_counts_sub_kind(counts, queries, frame.kind);
    }
}

/// Save a snapshot of `counts` onto `save` in O(Q), returning its start watermark.
#[inline]
pub(super) fn anc_counts_save(counts: &[u32], save: &mut Vec<u32>) -> Count {
    let pos = Count(save.len());
    if !counts.is_empty() {
        save.extend_from_slice(counts);
    }
    pos
}

/// Load a saved snapshot at `pos` from `save` into `counts` without truncating `save`.
#[inline]
pub(super) fn anc_counts_load_snapshot(
    counts: &mut [u32],
    save: &[u32],
    pos: Count,
) -> Result<(), WalkError> {
    if counts.is_empty() {
        return Ok(());
    }
    let slice = save
        .get(pos.0..pos.0 + counts.len())
        .ok_or(WalkError::Library)?;
    counts.copy_from_slice(slice);
    Ok(())
}

/// Restore `counts` from `save` at `pos` and truncate `save` back to `pos`.
#[inline]
pub(super) fn anc_counts_restore(counts: &mut [u32], save: &mut Vec<u32>, pos: Count) {
    if !counts.is_empty()
        && let Some(slice) = save.get(pos.0..pos.0 + counts.len())
    {
        counts.copy_from_slice(slice);
    }
    save.truncate(pos.0);
}

/// Add a precomputed relative count delta slice into `counts` in O(Q) with loud overflow checks.
#[inline]
pub(super) fn anc_counts_add_delta(counts: &mut [u32], delta: &[u32]) -> Result<(), WalkError> {
    if counts.len() != delta.len() {
        return Err(WalkError::Library);
    }
    for (dst, &add) in counts.iter_mut().zip(delta.iter()) {
        *dst = dst.checked_add(add).ok_or(WalkError::Library)?;
    }
    Ok(())
}
