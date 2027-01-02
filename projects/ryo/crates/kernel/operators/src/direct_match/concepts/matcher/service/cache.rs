//! Pure state, cache, and candidate helpers on `matcher::types` work data.

use super::super::constants::{
    COLD_SLOTS, FIELD_COUNTS_RETAIN_CAP, MEMO_MAX_ENTRIES, MEMO_RETAIN_CAP, SCRATCH_RETAIN_CAP,
    SIBLING_BUCKETS_RETAIN_CAP,
};
use super::super::schema::{
    BoundSlotLookup, BuildDepth, BuildGen, CollectKeysBase, EndFrame, MemoNodeIdx, PcPos, RegIdx,
    RootNode, RootTokenState, SiblingIndexTag, SlotSelect, TupleKeyBuf, WorkSteps,
};
use super::super::types::{
    AncKindCount, CachedDirectItem, Cand, CandFound, DirectItemsCache, MatcherState,
    MatcherWorkerScratch, RegSlot, RootTokenCache, SiblingKeyCache, SiblingKeyIndex, TokenRanks,
};
use super::worker_scratch;
use super::{anc_counts, sib_cache, slots_buf};
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::program_ir::schema::{AncCountQuery, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::{EdgeId, LexicalNoNode};
use crate::direct_match::concepts::vm_ops::schema::DirectItemsGranularity;
use crate::direct_walk::schema::AncestorFrame;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, SyntaxTokenList};
use ryo_language::{ByteSpan, Count, Flag, Offset};
use ryo_plan::pattern_plan::types::MatchElement;
use std::array;
use std::mem;

/// Allocate a fresh `MatcherState` for standalone unit tests without a worker service.
#[cfg(test)]
pub(super) fn new_state<Node>() -> MatcherState<Node>
where
    Node: Copy,
{
    let mut scratch = worker_scratch::new_worker_scratch();
    take_state(&mut scratch)
}

/// Construct a per-file `MatcherState` moving pre-allocated lifetime-free buffers out of `scratch`.
#[inline]
pub(super) fn take_state<Node>(scratch: &mut MatcherWorkerScratch) -> MatcherState<Node>
where
    Node: Copy,
{
    let sibling_slots = array::from_fn(|idx| {
        let mut buckets = FxHashMap::with_hasher(FxBuildHasher);
        if let Some(home) = scratch.sibling_buckets.get_mut(idx) {
            mem::swap(&mut buckets, home);
        }
        let bucket_entries = match scratch.sibling_bucket_entries.get_mut(idx) {
            Some(home) => mem::take(home),
            None => Vec::new(),
        };
        SiblingKeyIndex {
            tag: empty_sibling_tag(),
            buckets,
            bucket_entries,
            has_any_duplicate: Flag::Raised,
            credit: Count(0),
            build_gen: BuildGen(0),
            build_depth: BuildDepth(0),
        }
    });
    let mut field_counts = FxHashMap::with_hasher(FxBuildHasher);
    mem::swap(&mut field_counts, &mut scratch.field_counts);
    let mut anc_probe_memo = FxHashMap::with_hasher(FxBuildHasher);
    mem::swap(&mut anc_probe_memo, &mut scratch.anc_probe_memo);
    let mut anc_chain_memo = FxHashMap::with_hasher(FxBuildHasher);
    mem::swap(&mut anc_chain_memo, &mut scratch.anc_chain_memo);
    let mut sem_neg_memo = FxHashMap::with_hasher(FxBuildHasher);
    mem::swap(&mut sem_neg_memo, &mut scratch.sem_neg_memo);
    let desc_index = scratch.take_desc_index();
    MatcherState {
        prefixes: sib_cache::new_prefix_stack(),
        root_node: RootNode::Unset,
        root_tokens: SyntaxTokenList(mem::take(&mut scratch.root_tokens.0)),
        root_tokens_state: RootTokenState::Empty,
        cache_root_tokens: RootTokenCache::Direct,
        sibling_index: SiblingKeyCache {
            slots: sibling_slots,
            build_links: mem::take(&mut scratch.sibling_build_links),
            build_heads: mem::take(&mut scratch.sibling_build_heads),
            order: sib_cache::new_slot_order(),
            next_gen: BuildGen(0),
        },
        desc_index,
        nodes_buf: NodeList(Vec::new()),
        toks_buf: SyntaxTokenList(mem::take(&mut scratch.toks_buf.0)),
        sib_scratch: Vec::new(),
        field_counts,
        direct_items: DirectItemsCache {
            ranks: TokenRanks {
                owners: FxHashMap::with_hasher(FxBuildHasher),
                locations: Vec::new(),
            },
            slots: array::from_fn(|_| sib_cache::new_direct_items_slot()),
            order: sib_cache::new_slot_order(),
            spares: Vec::new(),
        },
        regs: array::from_fn(|_| RegSlot::Unset),
        slots: slots_buf::new_bound_slots_buf(),
        conts: [EndFrame::Emit; MAX_VM_REGS],
        cont_end_pc: [PcPos(u16::MAX); MAX_VM_REGS],
        cont_depth: Count(0),
        snap_slots: Vec::new(),
        snap_ends: mem::take(&mut scratch.snap_ends),
        key_stack: mem::take(&mut scratch.key_stack),
        collect_keys_base: CollectKeysBase::Inactive,
        anc_save: Vec::new(),
        anc_pool: mem::take(&mut scratch.anc_pool),
        anc_pool_peak: Count(0),
        anc_query_counts: mem::take(&mut scratch.anc_query_counts),
        anc_query_save: mem::take(&mut scratch.anc_query_save),
        anc_init_steps: WorkSteps(0),
        anc_probe_memo,
        anc_chain_memo,
        memo_nodes: Vec::new(),
        anc_chain_scratch: Vec::new(),
        desc_stack: Vec::new(),
        through_work: Vec::new(),
        sem_neg_memo,
        tuple_buf: mem::replace(&mut scratch.tuple_buf, TupleKeyBuf(Vec::new())),
    }
}

/// Construct a lexical `MatcherState` moving ONLY the 4 lexical scratch buffers out of `scratch`.
///
/// All AST-only scratch maps, vectors, and recycled descendant pools stay intact in `scratch`
/// across rejected files.
#[inline]
pub(super) fn take_lexical_state(
    scratch: &mut MatcherWorkerScratch,
) -> MatcherState<LexicalNoNode> {
    let sibling_slots = array::from_fn(|_| SiblingKeyIndex {
        tag: empty_sibling_tag(),
        buckets: FxHashMap::with_hasher(FxBuildHasher),
        bucket_entries: Vec::new(),
        has_any_duplicate: Flag::Raised,
        credit: Count(0),
        build_gen: BuildGen(0),
        build_depth: BuildDepth(0),
    });
    MatcherState {
        prefixes: sib_cache::new_prefix_stack(),
        root_node: RootNode::Unset,
        root_tokens: SyntaxTokenList(mem::take(&mut scratch.root_tokens.0)),
        root_tokens_state: RootTokenState::Empty,
        cache_root_tokens: RootTokenCache::Direct,
        sibling_index: SiblingKeyCache {
            slots: sibling_slots,
            build_links: Vec::new(),
            build_heads: Vec::new(),
            order: sib_cache::new_slot_order(),
            next_gen: BuildGen(0),
        },
        desc_index: worker_scratch::empty_desc_index(),
        nodes_buf: NodeList(Vec::new()),
        toks_buf: SyntaxTokenList(mem::take(&mut scratch.toks_buf.0)),
        sib_scratch: Vec::new(),
        field_counts: FxHashMap::with_hasher(FxBuildHasher),
        direct_items: DirectItemsCache {
            ranks: TokenRanks {
                owners: FxHashMap::with_hasher(FxBuildHasher),
                locations: Vec::new(),
            },
            slots: array::from_fn(|_| sib_cache::new_direct_items_slot()),
            order: sib_cache::new_slot_order(),
            spares: Vec::new(),
        },
        regs: array::from_fn(|_| RegSlot::Unset),
        slots: slots_buf::new_bound_slots_buf(),
        conts: [EndFrame::Emit; MAX_VM_REGS],
        cont_end_pc: [PcPos(u16::MAX); MAX_VM_REGS],
        cont_depth: Count(0),
        snap_slots: Vec::new(),
        snap_ends: mem::take(&mut scratch.snap_ends),
        key_stack: Vec::new(),
        collect_keys_base: CollectKeysBase::Inactive,
        anc_save: Vec::new(),
        anc_pool: Vec::new(),
        anc_pool_peak: Count(0),
        anc_query_counts: Vec::new(),
        anc_query_save: Vec::new(),
        anc_init_steps: WorkSteps(0),
        anc_probe_memo: FxHashMap::with_hasher(FxBuildHasher),
        anc_chain_memo: FxHashMap::with_hasher(FxBuildHasher),
        memo_nodes: Vec::new(),
        anc_chain_scratch: Vec::new(),
        desc_stack: Vec::new(),
        through_work: Vec::new(),
        sem_neg_memo: FxHashMap::with_hasher(FxBuildHasher),
        tuple_buf: mem::replace(&mut scratch.tuple_buf, TupleKeyBuf(Vec::new())),
    }
}

/// Construct an unset `SiblingIndexTag` sentinel.
pub(super) const fn empty_sibling_tag<Node>() -> SiblingIndexTag<Node> {
    SiblingIndexTag {
        owner: RootNode::Unset,
        edge: EdgeId(0),
        granularity: DirectItemsGranularity::NodesOnly,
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
    pub(super) fn find_slot(&self, want: Count) -> BoundSlotLookup<Node> {
        match self
            .slots
            .as_slice()
            .iter()
            .find(|bound| bound.slot == want)
            .copied()
        {
            Some(bound) => BoundSlotLookup::Found(bound),
            None => BoundSlotLookup::Absent,
        }
    }

    /// Resolve an outer operand before asking the provider for either side of a byte join.
    pub(super) fn join_node(&self, slot: Count) -> RootNode<Node> {
        match self.find_slot(slot) {
            BoundSlotLookup::Found(bound) => match bound.node {
                DirectBoundNode::Node(node) => RootNode::Bound(node),
                DirectBoundNode::Token { .. } | DirectBoundNode::Leaf => RootNode::Unset,
            },
            BoundSlotLookup::Absent => RootNode::Unset,
        }
    }

    /// Look up `want` for pruning/bounds while remaining 100% outer-slot independent during `CollectKeys`.
    #[inline]
    pub(super) fn find_slot_for_pruning(&self, want: Count) -> BoundSlotLookup<Node> {
        match self.collect_keys_base {
            CollectKeysBase::Inactive => self.find_slot(want),
            CollectKeysBase::Active(base) => match self
                .slots
                .as_slice()
                .get(base.0..)
                .and_then(|inner| inner.iter().find(|bound| bound.slot == want))
                .copied()
            {
                Some(bound) => BoundSlotLookup::Found(bound),
                None => BoundSlotLookup::Absent,
            },
        }
    }

    /// Look up the most recently bound capture slot matching `want`.
    #[inline]
    pub(super) fn find_latest_slot(&self, want: Count) -> BoundSlotLookup<Node> {
        match self
            .slots
            .as_slice()
            .iter()
            .rev()
            .find(|bound| bound.slot == want)
            .copied()
        {
            Some(bound) => BoundSlotLookup::Found(bound),
            None => BoundSlotLookup::Absent,
        }
    }

    /// Truncate `slots` back to `len`.
    #[inline]
    pub(super) fn truncate_slots(&mut self, len: Count) {
        self.slots.truncate(len);
    }

    /// Truncate `nodes_buf` back to `len`.
    #[inline]
    pub(super) fn truncate_nodes_buf(&mut self, len: Count) {
        self.nodes_buf.0.truncate(len.0);
    }

    /// Truncate `toks_buf` back to `len`.
    #[inline]
    pub(super) fn truncate_toks_buf(&mut self, len: Count) {
        self.toks_buf.0.truncate(len.0);
    }

    /// Truncate `sib_scratch` back to `len`.
    #[inline]
    pub(super) fn truncate_sib_scratch(&mut self, len: Count) {
        self.sib_scratch.truncate(len.0);
    }

    /// Truncate `anc_save` back to `len`.
    #[inline]
    pub(super) fn truncate_anc_save(&mut self, len: Count) {
        self.anc_save.truncate(len.0);
    }

    /// Truncate `anc_chain_scratch` back to `len`.
    #[inline]
    pub(super) fn truncate_anc_chain_scratch(&mut self, len: Count) {
        self.anc_chain_scratch.truncate(len.0);
    }

    /// Truncate `desc_stack` back to `len`.
    #[inline]
    pub(super) fn truncate_desc_stack(&mut self, len: Count) {
        self.desc_stack.truncate(len.0);
    }

    /// Truncate `through_work` back to `len`.
    #[inline]
    pub(super) fn truncate_through_work(&mut self, len: Count) {
        self.through_work.truncate(len.0);
    }

    /// Truncate snapshot buffers back to `(slots_len, ends_len)`.
    #[inline]
    pub(super) fn truncate_snaps(&mut self, slots_len: Count, ends_len: Count) {
        self.snap_slots.truncate(slots_len.0);
        self.snap_ends.truncate(ends_len.0);
    }

    /// Rewind `anc_pool` to `target` without truncating evidence referenced by any live snapshot.
    #[inline]
    pub(super) fn unwind_anc_pool(&mut self, target: Count) {
        self.anc_pool
            .truncate(target.0.max(anc_counts::live_anc_pin(&self.snap_ends).0));
    }

    /// Clear all per-file probe memos and `memo_nodes` together if any reaches `MEMO_MAX_ENTRIES`.
    #[inline]
    pub(super) fn maybe_evict_memos(&mut self) {
        if self.anc_probe_memo.len() >= MEMO_MAX_ENTRIES
            || self.anc_chain_memo.len() >= MEMO_MAX_ENTRIES
            || self.sem_neg_memo.len() >= MEMO_MAX_ENTRIES
            || self.memo_nodes.len() >= MEMO_MAX_ENTRIES
        {
            self.evict_memos_cold();
        }
    }

    /// Cold eviction clearing all per-file probe memos and `memo_nodes` atomically to bound mega-file RSS.
    #[cold]
    #[inline(never)]
    fn evict_memos_cold(&mut self) {
        self.anc_probe_memo.clear();
        if self.anc_probe_memo.capacity() > MEMO_RETAIN_CAP {
            self.anc_probe_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.anc_chain_memo.clear();
        if self.anc_chain_memo.capacity() > MEMO_RETAIN_CAP {
            self.anc_chain_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.sem_neg_memo.clear();
        if self.sem_neg_memo.capacity() > MEMO_RETAIN_CAP {
            self.sem_neg_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.memo_nodes.clear();
        if self.memo_nodes.capacity() > MEMO_RETAIN_CAP {
            self.memo_nodes.shrink_to(MEMO_RETAIN_CAP);
        }
    }

    /// Intern `node` into `self.memo_nodes`, returning its dense handle for recycled memo maps.
    #[inline]
    pub(super) fn intern_memo_node(&mut self, node: Node) -> Result<MemoNodeIdx, WalkError> {
        let Ok(idx) = u32::try_from(self.memo_nodes.len()) else {
            return Err(WalkError::Library);
        };
        self.memo_nodes.push(node);
        Ok(MemoNodeIdx(idx))
    }

    /// Verify that recycled memo slot `slot` holds exact `Node` equality with `node`.
    #[inline]
    pub(super) fn memo_node_matches(&self, slot: MemoNodeIdx, node: Node) -> Flag
    where
        Node: PartialEq,
    {
        if let Ok(idx) = usize::try_from(slot.0)
            && self
                .memo_nodes
                .get(idx)
                .is_some_and(|&stored| stored == node)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Clear `tuple_buf` with a bounded capacity cap.
    #[inline]
    pub(super) fn clear_tuple_buf(&mut self) {
        self.tuple_buf.0.clear();
        if self.tuple_buf.0.capacity() > SCRATCH_RETAIN_CAP {
            self.tuple_buf.0.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }

    /// Clear `field_counts` with a bounded capacity cap.
    #[inline]
    pub(super) fn clear_field_counts(&mut self) {
        self.field_counts.clear();
        if self.field_counts.capacity() > FIELD_COUNTS_RETAIN_CAP {
            self.field_counts.shrink_to(FIELD_COUNTS_RETAIN_CAP);
        }
    }

    /// Clear `root_tokens` with a bounded capacity cap.
    #[inline]
    pub(super) fn clear_root_tokens(&mut self) {
        self.root_tokens.0.clear();
        if self.root_tokens.0.capacity() > SCRATCH_RETAIN_CAP {
            self.root_tokens.0.shrink_to(SCRATCH_RETAIN_CAP);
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
        anc_counts::anc_counts_load_snapshot(&mut self.anc_query_counts, &self.anc_query_save, pos)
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
        base_counts: &[AncKindCount],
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
            let summed = anc_counts::sum_query_base_counts(&query.kinds, base_counts)?;
            self.anc_init_steps = WorkSteps(self.anc_init_steps.0.saturating_add(summed.steps.0));
            self.anc_query_counts.push(summed.sum);
        }
        for frame in extra {
            anc_counts::anc_counts_add_kind(&mut self.anc_query_counts, queries, frame.kind)?;
            self.anc_init_steps = WorkSteps(self.anc_init_steps.0.saturating_add(1));
        }
        Ok(())
    }

    /// Clear `anc_query_counts`, `anc_query_save`, and `anc_pool` with bounded capacity caps.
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
        self.slots.clear_bounded(Count(SCRATCH_RETAIN_CAP));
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

    /// Reset per-program caches and memos when switching `DirectProgram` on the same syntax tree.
    pub(super) fn reset_for_program(&mut self) {
        self.root_node = RootNode::Unset;
        self.root_tokens_state = RootTokenState::Empty;
        self.clear_root_tokens();
        self.prefixes = sib_cache::new_prefix_stack();
        for slot in &mut self.sibling_index.slots {
            slot.tag = empty_sibling_tag();
            slot.buckets.clear();
            if slot.buckets.capacity() > SIBLING_BUCKETS_RETAIN_CAP {
                slot.buckets.shrink_to(SIBLING_BUCKETS_RETAIN_CAP);
            }
            slot.bucket_entries.clear();
            if slot.bucket_entries.capacity() > SCRATCH_RETAIN_CAP {
                slot.bucket_entries.shrink_to(SCRATCH_RETAIN_CAP);
            }
            slot.has_any_duplicate = Flag::Raised;
            slot.credit = Count(0);
            slot.build_gen = BuildGen(0);
            slot.build_depth = BuildDepth(0);
        }
        self.sibling_index.rewind_build_scratch(Count(0), Count(0));
        self.sibling_index.order = sib_cache::new_slot_order();
        self.sibling_index.next_gen = BuildGen(0);
        self.desc_index.reset_for_program();
        self.anc_probe_memo.clear();
        if self.anc_probe_memo.capacity() > MEMO_RETAIN_CAP {
            self.anc_probe_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.anc_chain_memo.clear();
        if self.anc_chain_memo.capacity() > MEMO_RETAIN_CAP {
            self.anc_chain_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.sem_neg_memo.clear();
        if self.sem_neg_memo.capacity() > MEMO_RETAIN_CAP {
            self.sem_neg_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.memo_nodes.clear();
        if self.memo_nodes.capacity() > MEMO_RETAIN_CAP {
            self.memo_nodes.shrink_to(MEMO_RETAIN_CAP);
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
            Self::Token { token, idx, .. } if !matches!(element, MatchElement::Node) => {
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

impl<Node> SiblingKeyCache<Node>
where
    Node: PartialEq,
{
    /// Reserve an unpinned slot for a new sibling index.
    pub(super) fn evict(&mut self, width: Count) -> Result<Count, WalkError> {
        let idx = self
            .order
            .recent
            .iter()
            .rev()
            .copied()
            .filter(|&idx| {
                self.slots
                    .get(idx.0)
                    .is_some_and(|slot| slot.build_depth == BuildDepth(0))
            })
            .take(COLD_SLOTS)
            .min_by_key(|&idx| self.slots.get(idx.0).map(|slot| slot.credit))
            .ok_or(WalkError::Library)?;
        let slot = self.slots.get_mut(idx.0).ok_or(WalkError::Library)?;
        self.order.floor = self.order.floor.max(slot.credit);
        slot.credit = self.order.touch(idx, width);
        Ok(idx)
    }

    /// Renew a matching index or reserve an unpinned slot for its construction.
    #[inline]
    pub(super) fn select(
        &mut self,
        tag: &SiblingIndexTag<Node>,
        width: Count,
    ) -> Result<SlotSelect, WalkError> {
        if let Some((idx, slot)) = self
            .slots
            .iter_mut()
            .enumerate()
            .find(|(_, slot)| slot.build_depth == BuildDepth(0) && &slot.tag == tag)
        {
            slot.credit = self.order.touch(Count(idx), width);
            return Ok(SlotSelect {
                idx: Count(idx),
                hit: Flag::Raised,
            });
        }
        Ok(SlotSelect {
            idx: self.evict(width)?,
            hit: Flag::Lowered,
        })
    }
}
