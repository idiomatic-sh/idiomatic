//! Explicit-stack register-carrying cursor traversal for fused `DispatchTrie` execution.

use super::DecisionDagState;
use super::dag_emit::{DagEmitMut, DagTrail, LeafEmitReq, emit_direct_hit, emit_resume_hit};
use super::gates::{
    SiblingEdgesCache, SingleLeafSpec, admit_leaf_gate, gate_is_trivial, resolve_sib_edges,
};
use super::lookup::{
    kind_lut_all_dead, kind_lut_get, lookup_split, split_branches_all_dead, trie_is_empty,
};
use super::stack::{PoppedFrame, TrailPush, TrieFrame, TrieFrameStack};
use crate::direct_match::concepts::decision_dag::interface::{DecisionDagInput, DecisionDagOutput};
use crate::direct_match::concepts::matcher::local_eval;
use crate::direct_match::concepts::matcher::types::FactInput;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::eval;
use crate::direct_match::concepts::vm_ir::trie::eval::is_terminal_leaf;
use crate::direct_match::concepts::vm_ir::trie::{
    DirectLeafData, KindLut, LeafOverrideLookup, MultiLeafData, ResumeLeafData, SplitKey, TrieNode,
};
use crate::direct_match::schema::{BitWord, ClauseId, DedupGen, SourceBytes};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeFacts};
use ryo_language::{FieldCode, Flag, SyntaxProperty};

mod field;

/// Zero-overhead iterator over set bit positions (`0..64`) of a single `u64` word.
struct SetBits(u64);

impl Iterator for SetBits {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.0 == 0 {
            return None;
        }
        let bit = usize::try_from(self.0.trailing_zeros()).ok()?;
        self.0 &= self.0 - 1;
        Some(bit)
    }
}

/// Fields unpacked from `TrieNode::Field`.
pub(super) struct FieldBranch<'a> {
    /// Syntax field queried on `cursor.cur`.
    field: FieldCode,
    /// Kind lookup table for matching field children.
    by_kind: &'a KindLut,
    /// Wildcard trie for any field child kind.
    any_kind: TrieId,
    /// Trie branch taken when the field has zero children.
    absent: TrieId,
    /// Trie branch taken when the field has multiple children.
    multi_only: TrieId,
    /// Unconditional wildcard branch.
    wildcard: TrieId,
    /// Raised iff a descendant `DirectLeaf`/`ResumeLeaf`/`Leaf` captures or resumes on this field.
    stream_children: Flag,
}

/// Mutable register-carrying traversal cursor threaded through per-node trie dispatch steps.
pub(super) struct DispatchCursor<'a, 'out, Node> {
    /// Current syntax node under inspection.
    pub(super) cur: Node,
    /// Cached node facts for `cur`.
    pub(super) cur_facts: NodeFacts,
    /// Current trie node identifier.
    pub(super) cur_id: TrieId,
    /// Current deduplication generation for non-capturing clauses.
    pub(super) dedup_gen: DedupGen,
    /// Current deduplication generation for capturing/streaming clauses.
    pub(super) non_cap_dedup_gen: DedupGen,
    /// Persistent inline full-depth register trail borrowed from `DecisionDagReader`.
    pub(super) trail: &'a mut DagTrail<Node>,
    /// Lazily resolved sibling-edge cache for the root node.
    pub(super) sib_edges: SiblingEdgesCache,
    /// Reusable deduplication state from `DecisionDagService`.
    pub(super) state: &'a mut DecisionDagState,
    /// Reusable child buffer (kept warm across nodes within one file; zero per-node `shrink_to`).
    pub(super) field_buf: &'a mut Vec<Node>,
    /// Explicit inline-first branch stack.
    pub(super) stack: &'a mut TrieFrameStack<Node>,
    /// Output sinks (`candidates`, `resumes`, `hits`) for the current visited root node.
    pub(super) out: DecisionDagOutput<'out, Node>,
}

impl<Node: Copy> DispatchCursor<'_, '_, Node> {
    /// Allocate or reuse a non-zero deduplication generation for branching trie traversal.
    #[inline]
    pub(super) fn advance_gen(&mut self, dedup_gen: DedupGen) -> DedupGen {
        if dedup_gen.0 != 0 {
            return dedup_gen;
        }
        let next = self.state.node_gen.0.wrapping_add(1);
        self.state.node_gen = if next == 0 {
            DedupGen(1)
        } else {
            DedupGen(next)
        };
        self.state.node_gen
    }

    /// Push a branch onto `self.stack` when `id` is non-empty and live in `trie_live`.
    #[inline]
    pub(super) fn push_if_live(&mut self, trie_live: &[BitWord], id: TrieId) {
        if trie_is_empty(id) == Flag::Lowered && eval::trie_is_live(trie_live, id) == Flag::Raised {
            self.stack.push(TrieFrame {
                cur: self.cur,
                cur_facts: self.cur_facts,
                id,
                dedup_gen: self.dedup_gen,
                non_cap_dedup_gen: self.non_cap_dedup_gen,
                trail_len: self.trail.len(),
                trail_push: TrailPush::None,
            });
        }
    }

    /// Emit all admitted clauses from one bitset word of a multi-clause leaf carrying direct/resume overrides.
    #[inline(never)]
    fn emit_leaf_word_with_overrides<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        leaf: &MultiLeafData,
        word_idx: u16,
        live: u64,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        for bit in SetBits(live) {
            let cid_usize = (usize::from(word_idx) << 6_u32) | bit;
            let clause_id = ClauseId(cid_usize);
            let Some(&gate) = input.program.body.fast_gates.get(cid_usize) else {
                continue;
            };
            let override_mode = match u16::try_from(cid_usize) {
                Ok(cid_u16) => {
                    leaf.lookup_override(input.program.body.leaf_overrides.as_ref(), cid_u16)
                }
                Err(_) => LeafOverrideLookup::Matcher,
            };
            match override_mode {
                LeafOverrideLookup::Direct(plan_id) => {
                    let mut emit_ctx = DagEmitMut {
                        state: self.state,
                        sib_edges: &mut self.sib_edges,
                        trail: self.trail,
                        out: &mut self.out,
                    };
                    emit_direct_hit(
                        tree,
                        active,
                        input,
                        &mut emit_ctx,
                        LeafEmitReq {
                            clause_id,
                            gate,
                            table_id: plan_id,
                            dedup_gen: self.dedup_gen,
                            non_cap_dedup_gen: self.non_cap_dedup_gen,
                        },
                    )?;
                }
                LeafOverrideLookup::Resume(spec_id) => {
                    let mut emit_ctx = DagEmitMut {
                        state: self.state,
                        sib_edges: &mut self.sib_edges,
                        trail: self.trail,
                        out: &mut self.out,
                    };
                    emit_resume_hit(
                        tree,
                        active,
                        input,
                        &mut emit_ctx,
                        LeafEmitReq {
                            clause_id,
                            gate,
                            table_id: spec_id,
                            dedup_gen: self.dedup_gen,
                            non_cap_dedup_gen: self.non_cap_dedup_gen,
                        },
                    )?;
                }
                LeafOverrideLookup::Matcher => {
                    if self.dedup_gen.0 == 0 && gate_is_trivial(gate) == Flag::Raised {
                        self.out.candidates.push(clause_id);
                    } else {
                        let edges = resolve_sib_edges(tree, input.root, &mut self.sib_edges, gate);
                        if admit_leaf_gate(
                            self.state,
                            edges,
                            input,
                            clause_id,
                            gate,
                            self.dedup_gen,
                        ) == Flag::Raised
                        {
                            self.out.candidates.push(clause_id);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Emit all admitted clauses from one bitset word of a multi-clause trie leaf.
    #[inline]
    fn emit_leaf_word<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        leaf: &MultiLeafData,
        word_idx: u16,
        mask: u64,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let Some(&admitted) = active.admitted_bits.get(usize::from(word_idx)) else {
            return Ok(());
        };
        let live = mask & admitted.0;
        if live == 0 {
            return Ok(());
        }
        if leaf.overrides_len != 0 {
            return self.emit_leaf_word_with_overrides(tree, active, input, leaf, word_idx, live);
        }
        for bit in SetBits(live) {
            let cid_usize = (usize::from(word_idx) << 6_u32) | bit;
            let clause_id = ClauseId(cid_usize);
            let Some(&gate) = input.program.body.fast_gates.get(cid_usize) else {
                continue;
            };
            if self.dedup_gen.0 == 0 && gate_is_trivial(gate) == Flag::Raised {
                self.out.candidates.push(clause_id);
            } else {
                let edges = resolve_sib_edges(tree, input.root, &mut self.sib_edges, gate);
                if admit_leaf_gate(self.state, edges, input, clause_id, gate, self.dedup_gen)
                    == Flag::Raised
                {
                    self.out.candidates.push(clause_id);
                }
            }
        }
        Ok(())
    }

    /// Evaluate a `TrieNode::SingleLeaf` node and emit its clause to `candidates` if admitted.
    #[inline]
    fn step_single_leaf<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        spec: &SingleLeafSpec,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        if active
            .admitted_bits
            .get(usize::from(spec.word))
            .is_some_and(|admitted| (admitted.0 & spec.bit) != 0)
        {
            let clause_id = ClauseId(usize::from(spec.cid));
            if self.dedup_gen.0 == 0 && gate_is_trivial(spec.gate) == Flag::Raised {
                self.out.candidates.push(clause_id);
            } else {
                let edges = resolve_sib_edges(tree, input.root, &mut self.sib_edges, spec.gate);
                if admit_leaf_gate(
                    self.state,
                    edges,
                    input,
                    clause_id,
                    spec.gate,
                    self.dedup_gen,
                ) == Flag::Raised
                {
                    self.out.candidates.push(clause_id);
                }
            }
        }
        self.cur_id = TRIE_EMPTY;
    }

    /// Evaluate a `TrieNode::DirectLeaf` node, pushing directly into `HitSlab` with zero `matcher` call.
    #[inline]
    fn step_direct_leaf<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        data: &DirectLeafData,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        if active
            .admitted_bits
            .get(usize::from(data.word))
            .is_some_and(|admitted| (admitted.0 & data.bit) != 0)
        {
            let mut emit_ctx = DagEmitMut {
                state: self.state,
                sib_edges: &mut self.sib_edges,
                trail: self.trail,
                out: &mut self.out,
            };
            emit_direct_hit(
                tree,
                active,
                input,
                &mut emit_ctx,
                LeafEmitReq {
                    clause_id: ClauseId(usize::from(data.cid)),
                    gate: data.gate,
                    table_id: data.plan_id,
                    dedup_gen: self.dedup_gen,
                    non_cap_dedup_gen: self.non_cap_dedup_gen,
                },
            )?;
        }
        self.cur_id = TRIE_EMPTY;
        Ok(())
    }

    /// Evaluate a `TrieNode::ResumeLeaf` node, emitting a pre-seeded `DagResumeHit` for `matcher`.
    #[inline]
    fn step_resume_leaf<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        data: &ResumeLeafData,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        if active
            .admitted_bits
            .get(usize::from(data.word))
            .is_some_and(|admitted| (admitted.0 & data.bit) != 0)
        {
            let mut emit_ctx = DagEmitMut {
                state: self.state,
                sib_edges: &mut self.sib_edges,
                trail: self.trail,
                out: &mut self.out,
            };
            emit_resume_hit(
                tree,
                active,
                input,
                &mut emit_ctx,
                LeafEmitReq {
                    clause_id: ClauseId(usize::from(data.cid)),
                    gate: data.gate,
                    table_id: data.spec_id,
                    dedup_gen: self.dedup_gen,
                    non_cap_dedup_gen: self.non_cap_dedup_gen,
                },
            )?;
        }
        self.cur_id = TRIE_EMPTY;
        Ok(())
    }

    /// Evaluate a multi-clause `TrieNode::Leaf` node.
    #[inline]
    fn step_leaf<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        leaf: &MultiLeafData,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        self.emit_leaf_word(
            tree,
            active,
            input,
            leaf,
            leaf.clauses.word0,
            leaf.clauses.mask0,
        )?;
        for &(word_idx, mask) in &leaf.clauses.extra {
            self.emit_leaf_word(tree, active, input, leaf, word_idx, mask)?;
        }
        self.cur_id = TRIE_EMPTY;
        Ok(())
    }

    /// Evaluate a `TrieNode::Split` dispatch node, skipping dead constrained branches without tree queries.
    #[inline]
    fn step_split_node<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        key: &SplitKey,
        wildcard: TrieId,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let trie_live = active.trie_live;
        if split_branches_all_dead(active, key) == Flag::Raised {
            self.cur_id = eval::live_or_empty(trie_live, wildcard);
            return Ok(());
        }
        let sub = match lookup_split(tree, input, key, self.cur, self.cur_facts) {
            Ok(id) => id,
            Err(err) => {
                self.stack.reset();
                return Err(err);
            }
        };
        if trie_is_empty(sub) == Flag::Lowered && eval::trie_is_live(trie_live, sub) == Flag::Raised
        {
            if trie_is_empty(wildcard) == Flag::Lowered {
                self.push_if_live(trie_live, wildcard);
            }
            self.cur_id = sub;
        } else {
            self.cur_id = eval::live_or_empty(trie_live, wildcard);
        }
        Ok(())
    }

    /// Evaluate a `TrieNode::Parent` dispatch node, binding the ascended parent onto `self.trail`.
    #[inline(never)]
    fn step_parent_node<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        steps: u8,
        by_kind: &KindLut,
        wildcard: TrieId,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let trie_live = active.trie_live;
        if kind_lut_all_dead(active, by_kind) == Flag::Raised {
            self.cur_id = eval::live_or_empty(trie_live, wildcard);
            return;
        }
        let step_n = usize::from(steps);
        if let Some(anc_idx) = input.ancestors.len().checked_sub(step_n)
            && let Some(&par) = input.ancestors.get(anc_idx)
        {
            let sub_live = eval::live_or_empty(trie_live, kind_lut_get(by_kind, par.kind));
            if trie_is_empty(sub_live) == Flag::Lowered {
                self.push_if_live(trie_live, wildcard);
                if is_terminal_leaf(&input.program.body.trie_arena, sub_live) == Flag::Lowered {
                    let par_facts = tree.node(par.node);
                    self.cur = par.node;
                    self.cur_facts = par_facts;
                    self.trail.push_full(par.node, par_facts);
                } else {
                    self.trail.push_node_only(par.node);
                }
                self.cur_id = sub_live;
                return;
            }
        }
        self.cur_id = eval::live_or_empty(trie_live, wildcard);
    }

    /// Evaluate a `TrieNode::ChildKind` dispatch node.
    #[inline(never)]
    fn step_child_kind_node<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        by_kind: &KindLut,
        wildcard: TrieId,
    ) where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let trie_live = active.trie_live;
        if kind_lut_all_dead(active, by_kind) == Flag::Raised {
            self.cur_id = eval::live_or_empty(trie_live, wildcard);
            return;
        }
        let base = self.field_buf.len();
        tree.children(self.cur, self.field_buf);
        let end = self.field_buf.len();
        let mut pushed_any = Flag::Lowered;
        if base < end {
            let mut cur_gen = self.dedup_gen;
            let mut cur_non_cap_gen = self.non_cap_dedup_gen;
            let mut seen_kinds = KindMask::EMPTY;
            for idx in (base..end).rev() {
                let Some(&child) = self.field_buf.get(idx) else {
                    continue;
                };
                let child_kind = tree.node_kind(child);
                if seen_kinds[child_kind] == Flag::Raised {
                    continue;
                }
                seen_kinds.extend([child_kind]);
                let sub_live = eval::live_or_empty(trie_live, kind_lut_get(by_kind, child_kind));
                if trie_is_empty(sub_live) == Flag::Lowered {
                    if pushed_any == Flag::Lowered {
                        self.push_if_live(trie_live, wildcard);
                        cur_gen = self.advance_gen(cur_gen);
                        cur_non_cap_gen = self.advance_gen(cur_non_cap_gen);
                        pushed_any = Flag::Raised;
                    }
                    self.stack.push(TrieFrame {
                        cur: self.cur,
                        cur_facts: self.cur_facts,
                        id: sub_live,
                        dedup_gen: cur_gen,
                        non_cap_dedup_gen: cur_non_cap_gen,
                        trail_len: self.trail.len(),
                        trail_push: TrailPush::None,
                    });
                }
            }
        }
        self.field_buf.truncate(base);
        self.cur_id = if pushed_any == Flag::Lowered {
            eval::live_or_empty(trie_live, wildcard)
        } else {
            TRIE_EMPTY
        };
    }

    /// Drive the single canonical explicit-stack cursor loop starting from a verified-live `first_node`.
    #[inline]
    pub(super) fn run<T>(
        &mut self,
        tree: &T,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, Node>,
        first_node: &TrieNode,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let arena = &input.program.body.trie_arena;
        let mut node = first_node;
        loop {
            match node {
                TrieNode::Split { key, wildcard } => {
                    self.step_split_node(tree, active, input, key, *wildcard)?;
                }
                TrieNode::SingleLeaf {
                    cid,
                    word,
                    bit,
                    gate,
                } => self.step_single_leaf(
                    tree,
                    active,
                    input,
                    &SingleLeafSpec {
                        cid: *cid,
                        word: *word,
                        bit: *bit,
                        gate: *gate,
                    },
                ),
                TrieNode::DirectLeaf(data) => {
                    self.step_direct_leaf(tree, active, input, data)?;
                }
                TrieNode::ResumeLeaf(data) => {
                    self.step_resume_leaf(tree, active, input, data)?;
                }
                TrieNode::Leaf(leaf) => self.step_leaf(tree, active, input, leaf)?,
                TrieNode::ResetToRoot { next } => {
                    self.cur = input.root;
                    self.cur_facts = input.root_facts;
                    self.cur_id = eval::live_or_empty(active.trie_live, *next);
                }
                TrieNode::Field {
                    field,
                    by_kind,
                    any_kind,
                    absent,
                    multi_only,
                    wildcard,
                    stream_children,
                } => field::step_field_node(
                    self,
                    tree,
                    arena,
                    active,
                    &FieldBranch {
                        field: *field,
                        by_kind,
                        any_kind: *any_kind,
                        absent: *absent,
                        multi_only: *multi_only,
                        wildcard: *wildcard,
                        stream_children: *stream_children,
                    },
                ),
                TrieNode::Parent {
                    steps,
                    by_kind,
                    wildcard,
                } => {
                    self.step_parent_node(tree, active, input, *steps, by_kind, *wildcard);
                }
                TrieNode::NameTests { branches, wildcard } => {
                    // Read the name once. Defer matching continuations in reverse order
                    // so overlapping predicates run in source order before the wildcard.
                    let live = active.trie_live;
                    self.cur_id = eval::live_or_empty(live, *wildcard);
                    let mut admitted = branches
                        .iter()
                        .rev()
                        .filter(|branch| eval::trie_is_live(live, branch.next) == Flag::Raised)
                        .peekable();
                    if admitted.peek().is_some() {
                        let result =
                            tree.with_fact_bytes(self.cur, SyntaxProperty::StaticName, |bytes| {
                                admitted.by_ref().for_each(|branch| {
                                    if local_eval::check_fact_test(
                                        FactInput::Bytes(SourceBytes(bytes)),
                                        &branch.pattern,
                                    ) == Flag::Raised
                                    {
                                        self.push_if_live(live, self.cur_id);
                                        self.cur_id = branch.next;
                                    }
                                });
                            });
                        if let Err(error) = result {
                            self.stack.reset();
                            return Err(error);
                        }
                    }
                }
                TrieNode::ChildKind { by_kind, wildcard } => {
                    self.step_child_kind_node(tree, active, by_kind, *wildcard);
                }
            }
            if trie_is_empty(self.cur_id) == Flag::Raised {
                let PoppedFrame::Frame(frame) = self.stack.pop() else {
                    return Ok(());
                };
                self.cur = frame.cur;
                self.cur_facts = frame.cur_facts;
                self.cur_id = frame.id;
                self.dedup_gen = frame.dedup_gen;
                self.non_cap_dedup_gen = frame.non_cap_dedup_gen;
                self.trail.truncate(frame.trail_len);
                match frame.trail_push {
                    TrailPush::None => {}
                    TrailPush::PushFull => self.trail.push_full(frame.cur, frame.cur_facts),
                    TrailPush::PushNodeOnly => self.trail.push_node_only(frame.cur),
                }
            }
            let Ok(node_idx) = usize::try_from(self.cur_id.0) else {
                self.stack.reset();
                return Err(WalkError::Library);
            };
            let Some(next_node) = arena.get(node_idx) else {
                self.stack.reset();
                return Err(WalkError::Library);
            };
            node = next_node;
        }
    }
}
