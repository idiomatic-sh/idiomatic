//! Pure state, cache, and candidate helpers on `matcher::types` work data.

use super::super::constants::SCRATCH_RETAIN_CAP;
use super::super::types::{
    CachedDirectItem, Cand, CandFound, CollectKeysBase, DescKeyCache, DirectItemsCache,
    DirectItemsGranularity, DirectItemsSlot, EndFrame, MatcherState, PcPos, RegIdx, RegSlot,
    RootNode, RootTokenCache, RootTokenState, SiblingBucket, SiblingIndexTag, SiblingKeyCache,
    SiblingKeyIndex, SlotLookup, SlotSelect, SnapEnd,
};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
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
            edge_lists: Vec::new(),
            slot_lookup: FxHashMap::default(),
            probe_scratch: Vec::new(),
            build_dfs_stack: Vec::new(),
            build_open_stack: Vec::new(),
            build_abs_counts: Vec::new(),
            build_frame_abs: Vec::new(),
            build_links: Vec::new(),
            build_multi_heads: Vec::new(),
            build_by_start_scratch: Vec::new(),
            pending_nested: Vec::new(),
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
        anc_init_steps: 0,
        anc_probe_memo: FxHashMap::default(),
        anc_chain_memo: FxHashMap::default(),
        anc_chain_scratch: Vec::new(),
        desc_stack: Vec::new(),
        through_work: Vec::new(),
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

    /// Truncate `slots` back to `len`.
    #[inline]
    pub(super) fn truncate_slots(&mut self, len: usize) {
        self.slots.truncate(len);
    }

    /// Truncate `nodes_buf` back to `len`.
    #[inline]
    pub(super) fn truncate_nodes_buf(&mut self, len: usize) {
        self.nodes_buf.truncate(len);
    }

    /// Truncate `toks_buf` back to `len`.
    #[inline]
    pub(super) fn truncate_toks_buf(&mut self, len: usize) {
        self.toks_buf.truncate(len);
    }

    /// Truncate `sib_scratch` back to `len`.
    #[inline]
    pub(super) fn truncate_sib_scratch(&mut self, len: usize) {
        self.sib_scratch.truncate(len);
    }

    /// Truncate `anc_save` back to `len`.
    #[inline]
    pub(super) fn truncate_anc_save(&mut self, len: usize) {
        self.anc_save.truncate(len);
    }

    /// Truncate `anc_chain_scratch` back to `len`.
    #[inline]
    pub(super) fn truncate_anc_chain_scratch(&mut self, len: usize) {
        self.anc_chain_scratch.truncate(len);
    }

    /// Truncate `desc_stack` back to `len`.
    #[inline]
    pub(super) fn truncate_desc_stack(&mut self, len: usize) {
        self.desc_stack.truncate(len);
    }

    /// Truncate `through_work` back to `len`.
    #[inline]
    pub(super) fn truncate_through_work(&mut self, len: usize) {
        self.through_work.truncate(len);
    }

    /// Truncate snapshot buffers back to `(slots_len, ends_len)`.
    #[inline]
    pub(super) fn truncate_snaps(&mut self, slots_len: usize, ends_len: usize) {
        self.snap_slots.truncate(slots_len);
        self.snap_ends.truncate(ends_len);
    }

    /// Rewind `anc_pool` to `target` without truncating evidence referenced by any live snapshot.
    #[inline]
    pub(super) fn unwind_anc_pool(&mut self, target: usize) {
        self.anc_pool
            .truncate(target.max(live_anc_pin(&self.snap_ends)));
    }

    /// Clear `tuple_buf` while capping peak retained capacity.
    #[inline]
    pub(super) fn clear_tuple_buf(&mut self) {
        self.tuple_buf.clear();
        if self.tuple_buf.capacity() > SCRATCH_RETAIN_CAP {
            self.tuple_buf.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }

    /// Clear `field_counts` while capping peak retained capacity.
    #[inline]
    pub(super) fn clear_field_counts(&mut self) {
        self.field_counts.clear();
        if self.field_counts.capacity() > SCRATCH_RETAIN_CAP {
            self.field_counts.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }

    /// Clear `root_tokens` while capping peak retained capacity.
    #[inline]
    pub(super) fn clear_root_tokens(&mut self) {
        self.root_tokens.clear();
        if self.root_tokens.capacity() > SCRATCH_RETAIN_CAP {
            self.root_tokens.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }

    /// Save a snapshot of `anc_query_counts` onto `anc_query_save` in O(Q).
    #[inline]
    pub(super) fn save_anc_counts(&mut self) -> Count {
        let pos = Count(self.anc_query_save.len());
        if !self.anc_query_counts.is_empty() {
            self.anc_query_save
                .extend_from_slice(&self.anc_query_counts);
        }
        pos
    }

    /// Load a saved snapshot at `pos` from `anc_query_save` into `anc_query_counts`.
    #[inline]
    pub(super) fn load_anc_counts_snapshot(&mut self, pos: Count) -> Result<(), WalkError> {
        anc_counts_load_snapshot(&mut self.anc_query_counts, &self.anc_query_save, pos)
    }

    /// Restore `anc_query_counts` from `anc_query_save` at `pos` and truncate `anc_query_save`.
    #[inline]
    pub(super) fn restore_anc_counts(&mut self, pos: Count) -> Result<(), WalkError> {
        if !self.anc_query_counts.is_empty() {
            let end = pos
                .0
                .checked_add(self.anc_query_counts.len())
                .ok_or(WalkError::Library)?;
            let slice = self
                .anc_query_save
                .get(pos.0..end)
                .ok_or(WalkError::Library)?;
            self.anc_query_counts.copy_from_slice(slice);
        }
        self.anc_query_save.truncate(pos.0);
        Ok(())
    }

    /// Initialize `anc_query_counts` in O(Q * |kinds|) from `base_counts` plus `extra`.
    pub(super) fn init_anc_counts_from_base(
        &mut self,
        queries: &[AncCountQuery],
        base: &[AncestorFrame<Node>],
        base_counts: &[u32],
        extra: &[AncestorFrame<Node>],
    ) -> Result<(), WalkError> {
        self.anc_query_counts.clear();
        if self.anc_query_counts.capacity() > SCRATCH_RETAIN_CAP {
            self.anc_query_counts.shrink_to(SCRATCH_RETAIN_CAP);
        }
        if queries.is_empty() {
            return Ok(());
        }
        if !base.is_empty() && base_counts.is_empty() {
            return Err(WalkError::Library);
        }
        self.anc_query_counts.reserve(queries.len());
        for query in queries {
            let (sum, steps) = sum_query_base_counts(&query.kinds, base_counts)?;
            self.anc_init_steps = self.anc_init_steps.saturating_add(steps);
            self.anc_query_counts.push(sum);
        }
        for frame in extra {
            anc_counts_add_kind(&mut self.anc_query_counts, queries, frame.kind)?;
            self.anc_init_steps = self.anc_init_steps.saturating_add(1);
        }
        Ok(())
    }

    /// Clear `anc_query_counts`, `anc_query_save`, and `anc_pool` after a VM invocation.
    #[inline]
    pub(super) fn clear_anc_run_buffers(&mut self) {
        if !self.anc_pool.is_empty() {
            self.anc_pool.clear();
            if self.anc_pool.capacity() > SCRATCH_RETAIN_CAP {
                self.anc_pool.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        if !self.anc_query_counts.is_empty() {
            self.anc_query_counts.clear();
            if self.anc_query_counts.capacity() > SCRATCH_RETAIN_CAP {
                self.anc_query_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        if !self.anc_query_save.is_empty() {
            self.anc_query_save.clear();
            if self.anc_query_save.capacity() > SCRATCH_RETAIN_CAP {
                self.anc_query_save.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
    }

    /// Clear all per-invocation VM scratch stacks after an abnormal error exit.
    #[cold]
    #[inline(never)]
    pub(super) fn clear_vm_scratch_on_err(&mut self) {
        self.slots.clear();
        if self.slots.capacity() > SCRATCH_RETAIN_CAP {
            self.slots.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.cont_depth = Count(0);
        self.snap_slots.clear();
        if self.snap_slots.capacity() > SCRATCH_RETAIN_CAP {
            self.snap_slots.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.snap_ends.clear();
        if self.snap_ends.capacity() > SCRATCH_RETAIN_CAP {
            self.snap_ends.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.key_stack.clear();
        if self.key_stack.capacity() > SCRATCH_RETAIN_CAP {
            self.key_stack.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.collect_keys_base = CollectKeysBase::Inactive;
        self.anc_save.clear();
        if self.anc_save.capacity() > SCRATCH_RETAIN_CAP {
            self.anc_save.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.clear_anc_run_buffers();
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

/// Return the highest `anc_pool` index referenced by any currently live collector snapshot.
#[inline]
pub(super) fn live_anc_pin(snap_ends: &[SnapEnd]) -> usize {
    snap_ends.last().map_or(0, |end| end.anc_end.0)
}

/// Sum `base_counts` over one `AncCountQuery`'s constant-sized kind list in O(|kinds|).
#[inline]
fn sum_query_base_counts(kinds: &[KindBits], base_counts: &[u32]) -> Result<(u32, u64), WalkError> {
    let mut sum = 0_u32;
    let mut steps = 0_u64;
    for &kind in kinds {
        let kidx = usize::from(u16::from(kind));
        let val = match base_counts.get(kidx) {
            Some(&count) => count,
            None => 0,
        };
        sum = sum.checked_add(val).ok_or(WalkError::Library)?;
        steps = steps.saturating_add(1);
    }
    Ok((sum, steps))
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

/// Decrement every `AncCountQuery` counter whose sorted `kinds` contains `kind` in O(Q), failing loudly on underflow.
#[inline]
pub(super) fn anc_counts_sub_kind(
    counts: &mut [u32],
    queries: &[AncCountQuery],
    kind: KindBits,
) -> Result<(), WalkError> {
    if queries.is_empty() {
        return Ok(());
    }
    for (count, query) in counts.iter_mut().zip(queries.iter()) {
        if query.kinds.binary_search(&kind).is_ok() {
            *count = count.checked_sub(1).ok_or(WalkError::Library)?;
        }
    }
    Ok(())
}

/// Initialize `counts` from a semantic-edge ancestor slice `extra`.
pub(super) fn anc_counts_init_slice<Node>(
    counts: &mut Vec<u32>,
    queries: &[AncCountQuery],
    extra: &[AncestorFrame<Node>],
) -> Result<(), WalkError> {
    counts.clear();
    if queries.is_empty() {
        return Ok(());
    }
    counts.resize(queries.len(), 0);
    for frame in extra {
        anc_counts_add_kind(counts, queries, frame.kind)?;
    }
    Ok(())
}

/// Subtract counts for every frame in `frames` from `counts`, failing loudly on underflow.
pub(super) fn anc_counts_sub_slice<Node>(
    counts: &mut [u32],
    queries: &[AncCountQuery],
    frames: &[AncestorFrame<Node>],
) -> Result<(), WalkError> {
    if queries.is_empty() {
        return Ok(());
    }
    for frame in frames {
        anc_counts_sub_kind(counts, queries, frame.kind)?;
    }
    Ok(())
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
    let end = pos.0.checked_add(counts.len()).ok_or(WalkError::Library)?;
    let slice = save.get(pos.0..end).ok_or(WalkError::Library)?;
    counts.copy_from_slice(slice);
    Ok(())
}

/// Add the relative count delta `(cand_abs - owner_abs)` into `counts` in O(Q) with loud underflow/overflow checks.
#[inline]
pub(super) fn anc_counts_add_relative(
    counts: &mut [u32],
    cand_abs: &[u32],
    owner_abs: &[u32],
) -> Result<(), WalkError> {
    if counts.len() != cand_abs.len() || counts.len() != owner_abs.len() {
        return Err(WalkError::Library);
    }
    for ((dst, &cand_c), &owner_c) in counts.iter_mut().zip(cand_abs.iter()).zip(owner_abs.iter()) {
        let delta = cand_c.checked_sub(owner_c).ok_or(WalkError::Library)?;
        *dst = dst.checked_add(delta).ok_or(WalkError::Library)?;
    }
    Ok(())
}
