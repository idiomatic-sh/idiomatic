//! Scoped ancestor guard computation, hit-buffer helpers, profiling observer dispatch, and passive `WalkPassState` maintenance.

use super::super::constants::{
    ANCESTORS_RETAIN_CAP, BINDING_GROUPS_RETAIN_CAP, BINDING_NODES_RETAIN_CAP,
    DAG_RESUMES_RETAIN_CAP, GUARD_UNDO_RETAIN_CAP,
};
#[cfg(test)]
use super::super::types::SpatialSpan;
use super::super::types::{
    BindingGroupSpan, ClauseBitWordBase, GuardDepth, GuardId, GuardMask, GuardUndoEntry,
    KindSpanCsr, LexExecState, LexStackMark, LexStage, LexVmScratch, LineLiveChunks, LiveGuards,
    PassSetup, SpatialSetCache, VmPc, WalkBalanceState, WalkPassAsciiByte, WalkPassInput,
    WalkPassScratch, WalkPassState,
};
use super::lines;
use crate::direct_match::concepts::matched_hits::schema::{
    HitHeader, MatchedHits, SlabLen, SlabStart,
};
#[cfg(test)]
use crate::direct_match::concepts::program_ir::schema::SpatialSetId;
use crate::direct_match::concepts::screener::types::{ScreenerScratch, TokenRootPlan};
use crate::direct_match::concepts::token_roots::interface::{TokenRootHitList, TokenRootsScratch};
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, LexicalNoNode, Nanos, SourceBytes,
};
use crate::direct_match::schema::{
    DirectProgram, DirectProgramBody, RuleOrdinal, ScopedAncestorGuard, WalkObserver,
};
use crate::direct_walk::schema::AncestorFrame;
#[cfg(test)]
use ryo_language::Offset;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeList, SyntaxTokenList, TokenSelection,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits};
use std::collections::BTreeMap;
use std::mem;

impl WalkPassInput<'_, '_> {
    /// Return `Flag::Raised` iff profiling is active on this pass.
    #[inline(always)]
    pub(super) const fn is_profiled(&self) -> Flag {
        match self.observer {
            WalkObserver::Quiet => Flag::Lowered,
            WalkObserver::Profiled(_) => Flag::Raised,
        }
    }

    /// Record total wall time spent inside one walk pass.
    #[inline]
    pub(super) fn on_total_walk_end(&mut self, start: Nanos, now: Nanos) {
        if let WalkObserver::Profiled(prof) = self.observer {
            prof.walk.total_walk_ns += now.0.saturating_sub(start.0);
        }
    }

    /// Record entry into an active AST node visit.
    #[inline]
    pub(super) fn on_visit_enter(&mut self, kidx: Count) {
        if let WalkObserver::Profiled(prof) = self.observer {
            prof.nodes_visited.0 += 1;
            if prof.per_kind_nodes.len() <= kidx.0 {
                prof.per_kind_nodes.resize(kidx.0 + 1, Count(0));
            }
            if let Some(slot) = prof.per_kind_nodes.get_mut(kidx.0) {
                slot.0 += 1;
            }
        }
    }

    /// Record exit from an active AST node visit.
    #[inline]
    pub(super) fn on_visit_leave(&mut self, start: Nanos, now: Nanos) {
        if let WalkObserver::Profiled(prof) = self.observer {
            prof.walk.visitor_ns += now.0.saturating_sub(start.0);
        }
    }

    /// Record trie and fast-gate overhead after finishing candidate clauses on one node.
    #[inline]
    pub(super) fn on_node_loop_end(
        &mut self,
        start: Nanos,
        now: Nanos,
        kidx: Count,
        match_acc_ns: Nanos,
    ) {
        if let WalkObserver::Profiled(prof) = self.observer {
            let tot = now.0.saturating_sub(start.0);
            let gate = tot.saturating_sub(match_acc_ns.0);
            prof.walk.hot_gate_ns += gate;
            if prof.per_kind_gate_ns.len() <= kidx.0 {
                prof.per_kind_gate_ns.resize(kidx.0 + 1, 0);
            }
            if let Some(slot) = prof.per_kind_gate_ns.get_mut(kidx.0) {
                *slot += gate;
            }
        }
    }

    /// Record clause dispatch counts before matching.
    #[inline]
    pub(super) fn on_clause_start(&mut self, kidx: Count, rule: RuleOrdinal, cid: ClauseId) {
        if let WalkObserver::Profiled(prof) = self.observer {
            prof.anchor_dispatches.0 += 1;
            if prof.per_kind_dispatches.len() <= kidx.0 {
                prof.per_kind_dispatches.resize(kidx.0 + 1, Count(0));
            }
            if let Some(slot) = prof.per_kind_dispatches.get_mut(kidx.0) {
                slot.0 += 1;
            }
            if prof.per_rule_dispatches.len() <= rule.0 {
                prof.per_rule_dispatches.resize(rule.0 + 1, Count(0));
            }
            if let Some(slot) = prof.per_rule_dispatches.get_mut(rule.0) {
                slot.0 += 1;
            }
            if prof.per_clause_dispatches.len() <= cid.0 {
                prof.per_clause_dispatches.resize(cid.0 + 1, Count(0));
            }
            if let Some(slot) = prof.per_clause_dispatches.get_mut(cid.0) {
                slot.0 += 1;
            }
        }
    }

    /// Record clause match duration and hit delta without returning elapsed nanoseconds.
    #[inline]
    pub(super) fn record_clause_end(
        &mut self,
        start: Nanos,
        now: Nanos,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        added: Count,
    ) {
        if self.on_clause_end(start, now, kidx, rule, cid, added).0 == 0 {
            return;
        }
    }

    /// Record clause match duration and hit delta, returning elapsed nanoseconds.
    #[inline]
    pub(super) fn on_clause_end(
        &mut self,
        start: Nanos,
        now: Nanos,
        kidx: Count,
        rule: RuleOrdinal,
        cid: ClauseId,
        added: Count,
    ) -> Nanos {
        if let WalkObserver::Profiled(prof) = self.observer {
            let dt = now.0.saturating_sub(start.0);
            prof.walk.match_root_ns += dt;
            if prof.per_kind_match_ns.len() <= kidx.0 {
                prof.per_kind_match_ns.resize(kidx.0 + 1, 0);
            }
            if let Some(slot) = prof.per_kind_match_ns.get_mut(kidx.0) {
                *slot += dt;
            }
            if let Some(slot) = prof.per_rule_ns.get_mut(rule.0) {
                *slot += dt;
            }
            if let Some(slot) = prof.per_clause_ns.get_mut(cid.0) {
                *slot += dt;
            }
            if added.0 > 0 {
                prof.structural_hits.0 += added.0;
                if prof.per_rule_hits.len() <= rule.0 {
                    prof.per_rule_hits.resize(rule.0 + 1, Count(0));
                }
                if let Some(slot) = prof.per_rule_hits.get_mut(rule.0) {
                    slot.0 += added.0;
                }
                if prof.per_clause_hits.len() <= cid.0 {
                    prof.per_clause_hits.resize(cid.0 + 1, Count(0));
                }
                if let Some(slot) = prof.per_clause_hits.get_mut(cid.0) {
                    slot.0 += added.0;
                }
            }
            return Nanos(dt);
        }
        Nanos(0)
    }

    /// Record profiling counters for direct hits emitted inside `DecisionDag::dispatch`.
    #[inline]
    pub(super) fn record_dag_direct_hits(
        &mut self,
        headers: &[HitHeader],
        program: &DirectProgram,
        kidx: Count,
        now: Nanos,
    ) {
        for hdr in headers {
            if let Some(clause) = program.body.clauses.get(hdr.clause.0) {
                self.on_clause_start(kidx, clause.rule, hdr.clause);
                if self
                    .on_clause_end(now, now, kidx, clause.rule, hdr.clause, Count(1))
                    .0
                    == 0
                {
                    continue;
                }
            }
        }
    }

    /// Record token-root elapsed time (both AST-owned and flat).
    #[inline]
    pub(super) fn on_tokens_end(&mut self, start: Nanos, now: Nanos) {
        if let WalkObserver::Profiled(prof) = self.observer {
            prof.walk.token_root_ns += now.0.saturating_sub(start.0);
        }
    }
}

impl WalkPassScratch {
    /// Clear lexical hit buffers while capping retained capacities.
    #[inline]
    pub(super) fn clear_lexical_hits(
        &mut self,
        max_headers: Count,
        max_bindings: Count,
        max_anc: Count,
    ) {
        self.lexical_headers.clear();
        if self.lexical_headers.capacity() > max_headers.0 {
            self.lexical_headers.shrink_to(max_headers.0);
        }
        self.lexical_bindings.clear();
        if self.lexical_bindings.capacity() > max_bindings.0 {
            self.lexical_bindings.shrink_to(max_bindings.0);
        }
        self.lexical_anc_counts.clear();
        if self.lexical_anc_counts.capacity() > max_anc.0 {
            self.lexical_anc_counts.shrink_to(max_anc.0);
        }
    }

    /// Move lexical hit buffers into an ephemeral `MatchedHits<LexicalNoNode>` (O(1)).
    #[inline(always)]
    pub(super) fn take_lexical_hits(&mut self) -> MatchedHits<LexicalNoNode> {
        MatchedHits {
            headers: mem::take(&mut self.lexical_headers),
            bindings: mem::take(&mut self.lexical_bindings),
            anc_counts: mem::take(&mut self.lexical_anc_counts),
        }
    }

    /// Restore lexical hit buffers from an ephemeral `MatchedHits<LexicalNoNode>` (O(1)).
    #[inline(always)]
    pub(super) fn put_lexical_hits(&mut self, hits: MatchedHits<LexicalNoNode>) {
        self.lexical_headers = hits.headers;
        self.lexical_bindings = hits.bindings;
        self.lexical_anc_counts = hits.anc_counts;
    }

    /// Append the current lexical VM binding stack as one hit into `lexical_headers`/`lexical_bindings`.
    #[inline]
    pub(super) fn push_lexical_hit(&mut self) -> Result<(), WalkError> {
        let slots = &self.lex_vm.bindings;
        let Ok(bindings_start) = u32::try_from(self.lexical_bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(bindings_len) = u16::try_from(slots.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(anc_start) = u32::try_from(self.lexical_anc_counts.len()) else {
            return Err(WalkError::Library);
        };
        if self.lexical_bindings.capacity() == 0 && !slots.is_empty() {
            self.lexical_bindings.reserve(slots.len().max(16));
        }
        self.lexical_bindings.extend_from_slice(slots);
        self.lexical_headers.push(HitHeader {
            clause: self.lex_vm.active_cid,
            bindings_start: SlabStart(bindings_start),
            bindings_len: SlabLen(bindings_len),
            anc_start: SlabStart(anc_start),
            anc_len: SlabLen(0),
        });
        Ok(())
    }
}

/// Construct an empty reusable `SpatialSetCache` with zero eager heap allocations.
pub(super) const fn empty_spatial_cache() -> SpatialSetCache {
    SpatialSetCache {
        by_kind: KindSpanCsr {
            sorted_scratch: Vec::new(),
            ranges: BTreeMap::new(),
            spans: Vec::new(),
        },
        sets: Vec::new(),
        merged_index: BTreeMap::new(),
        merged_unions: Vec::new(),
    }
}

/// Construct an empty reusable `LexVmScratch` with zero eager heap allocations.
pub(super) const fn empty_lex_vm() -> LexVmScratch {
    LexVmScratch {
        pc: VmPc(0),
        active_cid: ClauseId(0),
        exec_state: LexExecState::Idle,
        fact_or_idx: LexStackMark(0),
        regs: Vec::new(),
        bindings: Vec::new(),
        tuple_buf: Vec::new(),
        frames: Vec::new(),
        frame_toks: Vec::new(),
        group_spans: Vec::new(),
        sub_hit_ranges: Vec::new(),
        sub_hit_bindings: Vec::new(),
        slot_pos: Vec::new(),
        direct_entries: Vec::new(),
        direct_toks: SyntaxTokenList(Vec::new()),
        pending: Vec::new(),
        pending_cursor: LexStackMark(0),
        stage: LexStage::FlatTokens,
        flat_idx: LexStackMark(0),
        tok_idx: LexStackMark(0),
        ent_idx: LexStackMark(0),
        file_idx: LexStackMark(0),
        line_idx: LexStackMark(0),
        has_lines: Flag::Lowered,
    }
}

/// Construct a fresh reusable `WalkPassScratch` wrapping child `screener` and `token_roots` scratch.
pub(super) fn new_walk_pass_scratch(
    screener: ScreenerScratch,
    token_roots: TokenRootsScratch,
) -> WalkPassScratch {
    WalkPassScratch {
        screener,
        token_roots,
        line_starts: Vec::new(),
        candidates: Vec::with_capacity(16),
        active_lines: Vec::new(),
        anc_kind_counts: Vec::new(),
        spatial_spans: Vec::new(),
        line_tokens: Vec::new(),
        line_live: LineLiveChunks {
            cur: Vec::new(),
            prev: Vec::new(),
            next: Vec::new(),
        },
        token_hits: TokenRootHitList(Vec::new()),
        spatial_cache: empty_spatial_cache(),
        lexical_tokens: SyntaxTokenList(Vec::new()),
        lex_vm: empty_lex_vm(),
        lexical_headers: Vec::new(),
        lexical_bindings: Vec::new(),
        lexical_anc_counts: Vec::new(),
    }
}

/// Construct an empty reusable `WalkPassState` with zero eager heap allocations.
pub(super) const fn empty_walk_pass_state<Node>() -> WalkPassState<Node> {
    WalkPassState {
        token_plan: TokenRootPlan {
            check_tokens: Flag::Lowered,
            selection: TokenSelection::Only(KindMask::EMPTY),
            owner_kind_mask: KindMask::EMPTY,
            all_owners_eligible: Flag::Lowered,
            has_flat_tokens: Flag::Lowered,
            flat_selection: TokenSelection::Only(KindMask::EMPTY),
        },
        needs_ancestors: Flag::Lowered,
        exclude_span_pruned: Flag::Lowered,
        ancestors: Vec::new(),
        track_anc_counts: Flag::Lowered,
        extra_anc: Vec::new(),
        dag_resumes: Vec::new(),
        binding_nodes: NodeList(Vec::new()),
        binding_groups: Vec::new(),
        walk_depth: Count(0),
        token_pruned_depth: Count(0),
        active_spatial_mask: KindMask::EMPTY,
        has_spatial: Flag::Lowered,
        balance: WalkBalanceState::Balanced,
        live_guards_mask: GuardMask(0),
        guard_trigger_mask: KindMask::EMPTY,
        active_guards: GuardMask(0),
        guard_depths: [GuardDepth(0); 64],
        guard_undo: Vec::new(),
        pass_headers: Vec::new(),
        pass_bindings: Vec::new(),
        pass_anc_counts: Vec::new(),
        guard_headers: Vec::new(),
        guard_bindings: Vec::new(),
        guard_anc_counts: Vec::new(),
    }
}

/// Accumulate scoped-guard bitmasks for all set clause bits in one 64-bit admission word.
fn accumulate_word_guards(
    word: BitWord,
    base_cid: ClauseBitWordBase,
    body: &DirectProgramBody,
) -> GuardMask {
    let mut bits = word.0;
    let mut mask = 0_u64;
    while bits != 0 {
        let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        if let Some(clause) = body.clauses.get(base_cid.0 | bit) {
            mask |= clause.scoped_guards.req | clause.scoped_guards.forbid;
        }
    }
    GuardMask(mask)
}

/// Non-generic live scoped-guard computation shared across all tree monomorphizations.
#[inline(never)]
pub(super) fn compute_live_guards(
    admitted_bits: &[BitWord],
    body: &DirectProgramBody,
) -> LiveGuards {
    if body.scoped_guards.is_empty() {
        return LiveGuards {
            live_mask: GuardMask(0),
            trigger_mask: KindMask::EMPTY,
        };
    }
    let mut live_mask = 0_u64;
    for (word_idx, &word) in admitted_bits.iter().enumerate() {
        if word.0 != 0 {
            live_mask |= accumulate_word_guards(word, ClauseBitWordBase(word_idx << 6_u32), body).0;
        }
    }
    if live_mask == 0 {
        return LiveGuards {
            live_mask: GuardMask(0),
            trigger_mask: KindMask::EMPTY,
        };
    }
    let mut trigger_mask = KindMask::EMPTY;
    let mut rem = live_mask;
    while rem != 0 {
        let Ok(gid) = usize::try_from(rem.trailing_zeros()) else {
            break;
        };
        rem &= rem - 1;
        if let Some(guard) = body.scoped_guards.get(gid) {
            trigger_mask.extend(guard.trigger_kinds.iter().copied());
        }
    }
    LiveGuards {
        live_mask: GuardMask(live_mask),
        trigger_mask,
    }
}

/// Fast O(1) parent/grandparent kind prefilter check before running a guard VM.
#[inline]
pub(super) fn passes_parent_prefilter<Node>(
    guard: &ScopedAncestorGuard,
    ancestors: &[AncestorFrame<Node>],
) -> Flag {
    if guard.has_parent_mask == Flag::Raised {
        let Some(par) = ancestors.last() else {
            return Flag::Lowered;
        };
        if guard.parent_mask[par.kind] == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    if guard.has_grandparent_mask == Flag::Raised {
        let Some(grand_idx) = ancestors.len().checked_sub(2) else {
            return Flag::Lowered;
        };
        let Some(grand) = ancestors.get(grand_idx) else {
            return Flag::Lowered;
        };
        if guard.grandparent_mask[grand.kind] == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Extract the leading ASCII byte of `span` in `source` (`0xFF` when empty or non-ASCII).
#[inline]
pub(super) fn leading_ascii_byte(
    source: SourceBytes<'_>,
    span: ByteSpan,
) -> Result<WalkPassAsciiByte, WalkError> {
    Ok(WalkPassAsciiByte(
        match lines::slice_span(source, span)?.0.first().copied() {
            Some(byte) if byte < 128 => byte,
            _ => 0xFF_u8,
        },
    ))
}

impl<Node: Copy + Eq> WalkPassState<Node> {
    /// Move active pass hit buffers into an ephemeral `MatchedHits` view (O(1)).
    #[inline(always)]
    pub(super) fn take_pass_hits(&mut self) -> MatchedHits<Node> {
        MatchedHits {
            headers: mem::take(&mut self.pass_headers),
            bindings: mem::take(&mut self.pass_bindings),
            anc_counts: mem::take(&mut self.pass_anc_counts),
        }
    }

    /// Restore active pass hit buffers from an ephemeral `MatchedHits` view (O(1)).
    #[inline(always)]
    pub(super) fn put_pass_hits(&mut self, hits: MatchedHits<Node>) {
        self.pass_headers = hits.headers;
        self.pass_bindings = hits.bindings;
        self.pass_anc_counts = hits.anc_counts;
    }

    /// Swap active pass hit buffers with caller's `MatchedHits` (O(1)).
    #[inline(always)]
    pub(super) fn swap_pass_hits(&mut self, hits: &mut MatchedHits<Node>) {
        mem::swap(&mut self.pass_headers, &mut hits.headers);
        mem::swap(&mut self.pass_bindings, &mut hits.bindings);
        mem::swap(&mut self.pass_anc_counts, &mut hits.anc_counts);
    }

    /// Clear guard hit buffers and move them into an ephemeral `MatchedHits` view (O(1)).
    #[inline]
    pub(super) fn take_clean_guard_hits(&mut self) -> MatchedHits<Node> {
        self.guard_headers.clear();
        if self.guard_headers.capacity() > 16 {
            self.guard_headers.shrink_to(16);
        }
        self.guard_bindings.clear();
        if self.guard_bindings.capacity() > 16 {
            self.guard_bindings.shrink_to(16);
        }
        self.guard_anc_counts.clear();
        if self.guard_anc_counts.capacity() > 16 {
            self.guard_anc_counts.shrink_to(16);
        }
        MatchedHits {
            headers: mem::take(&mut self.guard_headers),
            bindings: mem::take(&mut self.guard_bindings),
            anc_counts: mem::take(&mut self.guard_anc_counts),
        }
    }

    /// Restore guard hit buffers from an ephemeral `MatchedHits` view (O(1)).
    #[inline(always)]
    pub(super) fn put_guard_hits(&mut self, hits: MatchedHits<Node>) {
        self.guard_headers = hits.headers;
        self.guard_bindings = hits.bindings;
        self.guard_anc_counts = hits.anc_counts;
    }

    /// Clear and capacity-cap `extra_anc` before starting a node session.
    #[inline]
    pub(super) fn clear_extra_anc(&mut self) {
        self.extra_anc.clear();
        if self.extra_anc.capacity() > ANCESTORS_RETAIN_CAP {
            self.extra_anc.shrink_to(ANCESTORS_RETAIN_CAP);
        }
    }

    /// Clear and capacity-cap `dag_resumes` after draining node resumes.
    #[inline]
    pub(super) fn clear_dag_resumes(&mut self) {
        self.dag_resumes.clear();
        if self.dag_resumes.capacity() > DAG_RESUMES_RETAIN_CAP {
            self.dag_resumes.shrink_to(DAG_RESUMES_RETAIN_CAP);
        }
    }

    /// Reset all bounded per-pass traversal buffers and guard state before executing a pass.
    pub(super) fn reset_for_pass(
        &mut self,
        token_plan: TokenRootPlan,
        live_guards: LiveGuards,
        setup: PassSetup,
    ) {
        self.token_plan = token_plan;
        self.track_anc_counts = setup.track_anc_counts;
        self.needs_ancestors = setup.needs_ancestors;
        self.exclude_span_pruned = setup.exclude_span_pruned;
        self.active_spatial_mask = setup.spatial.mask;
        self.has_spatial = setup.spatial.active;
        self.ancestors.clear();
        if self.ancestors.capacity() > ANCESTORS_RETAIN_CAP {
            self.ancestors.shrink_to(ANCESTORS_RETAIN_CAP);
        }
        self.clear_extra_anc();
        self.clear_dag_resumes();
        self.binding_nodes.0.clear();
        if self.binding_nodes.0.capacity() > BINDING_NODES_RETAIN_CAP {
            self.binding_nodes.0.shrink_to(BINDING_NODES_RETAIN_CAP);
        }
        self.binding_groups.clear();
        if self.binding_groups.capacity() > BINDING_GROUPS_RETAIN_CAP {
            self.binding_groups.shrink_to(BINDING_GROUPS_RETAIN_CAP);
        }
        self.walk_depth = Count(0);
        self.token_pruned_depth = Count(0);
        self.balance = WalkBalanceState::Balanced;
        self.active_guards = GuardMask(0);
        self.guard_depths = [GuardDepth(0); 64];
        self.guard_undo.clear();
        if self.guard_undo.capacity() > GUARD_UNDO_RETAIN_CAP {
            self.guard_undo.shrink_to(GUARD_UNDO_RETAIN_CAP);
        }
        let cleaned = self.take_clean_guard_hits();
        self.put_guard_hits(cleaned);
        self.live_guards_mask = live_guards.live_mask;
        self.guard_trigger_mask = live_guards.trigger_mask;
    }

    /// Record a `BindingGroupSpan` when newly appended binding nodes span a non-empty range.
    #[inline]
    pub(super) fn record_binding_group(
        &mut self,
        clause_start: LexStackMark,
        clause_end: LexStackMark,
        node_start: LexStackMark,
    ) {
        let node_end = LexStackMark(self.binding_nodes.0.len());
        if node_end.0 > node_start.0 {
            self.binding_groups.push(BindingGroupSpan {
                clause_start,
                clause_end,
                node_start,
                node_end,
            });
        }
    }

    /// Verify that preorder `enter`/`leave` calls remained balanced with an empty ancestor stack.
    #[inline]
    pub(super) fn verify_balanced(&self) -> Result<(), WalkError> {
        if self.balance == WalkBalanceState::Corrupted
            || self.walk_depth.0 != 0
            || !self.ancestors.is_empty()
        {
            return Err(WalkError::Library);
        }
        Ok(())
    }

    /// Push one ancestor frame onto `self.ancestors`.
    #[inline]
    pub(super) fn push_ancestor(&mut self, node: Node, kind: KindBits) {
        self.ancestors.push(AncestorFrame { node, kind });
    }

    /// Pop the top ancestor frame from `self.ancestors`, verifying `node` matches.
    #[inline]
    pub(super) fn pop_ancestor(&mut self, node: Node) -> Result<KindBits, WalkError> {
        let popped = self.ancestors.pop().ok_or(WalkError::Library)?;
        if popped.node != node {
            return Err(WalkError::Library);
        }
        Ok(popped.kind)
    }

    /// Record a matched scoped ancestor guard at `next_depth` and push its unwind entry.
    #[inline]
    pub(super) fn record_guard_hit(
        &mut self,
        gid: GuardId,
        next_depth: Count,
    ) -> Result<(), WalkError> {
        let idx = usize::from(gid.0);
        if let Some(depth_slot) = self.guard_depths.get_mut(idx) {
            depth_slot.0 = depth_slot.0.checked_add(1).ok_or(WalkError::Library)?;
        }
        self.active_guards.0 |= 1_u64 << idx;
        self.guard_undo.push(GuardUndoEntry {
            depth: next_depth,
            guard_id: gid,
        });
        Ok(())
    }

    /// Unwind any scoped ancestor guards activated at `self.walk_depth` upon leaving a node.
    #[inline]
    pub(super) fn leave_scoped_guards(&mut self) {
        while self
            .guard_undo
            .last()
            .is_some_and(|entry| entry.depth == self.walk_depth)
        {
            if let Some(entry) = self.guard_undo.pop() {
                let gid = usize::from(entry.guard_id.0);
                if let Some(depth_slot) = self.guard_depths.get_mut(gid) {
                    depth_slot.0 = depth_slot.0.saturating_sub(1);
                    if depth_slot.0 == 0 {
                        self.active_guards.0 &= !(1_u64 << gid);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) fn assert_spatial_set_cache_dedup() {
    let mut collected: Vec<SpatialSpan> = (0_u32..100_u32)
        .map(|idx| SpatialSpan {
            kind: KindBits(10),
            span: ByteSpan {
                start: Offset(idx * 10),
                end: Offset(idx * 10 + 4),
            },
        })
        .collect();
    let mut single_cache = empty_spatial_cache();
    single_cache.reset_from_collected(&collected, Count(50));
    let (inside, outside) = (
        ByteSpan {
            start: Offset(20),
            end: Offset(24),
        },
        ByteSpan {
            start: Offset(25),
            end: Offset(28),
        },
    );
    for idx in 0_u16..50_u16 {
        let kinds = [KindBits(10), KindBits(100 + idx)];
        assert_eq!(
            single_cache.line_inside(inside, SpatialSetId(idx), &kinds),
            Flag::Raised
        );
        assert_eq!(
            single_cache.line_outside(outside, SpatialSetId(idx), &kinds),
            Flag::Raised
        );
    }
    assert_eq!(single_cache.merged_union_count(), Count(0));
    collected.extend((0_u32..100_u32).map(|idx| SpatialSpan {
        kind: KindBits(11),
        span: ByteSpan {
            start: Offset(idx * 10 + 4),
            end: Offset(idx * 10 + 8),
        },
    }));
    let mut multi_cache = empty_spatial_cache();
    multi_cache.reset_from_collected(&collected, Count(20));
    let bridged = ByteSpan {
        start: Offset(20),
        end: Offset(28),
    };
    for idx in 0_u16..20_u16 {
        assert_eq!(
            multi_cache.line_inside(
                bridged,
                SpatialSetId(idx),
                &[KindBits(10), KindBits(11), KindBits(200 + idx)]
            ),
            Flag::Raised
        );
    }
    assert_eq!(multi_cache.merged_union_count(), Count(1));
}
