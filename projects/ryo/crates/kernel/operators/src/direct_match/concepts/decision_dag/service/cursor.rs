//! Explicit-stack register-carrying cursor traversal for fused `DispatchTrie` execution.

use super::super::interface::{DecisionDagInput, DecisionDagOutput, DecisionDagServicePort};
use super::super::types::{
    BranchTarget, ClauseWordIndex, FieldBranch, LeafClauseOrdinal, LeafEmitReq, ParentHops,
    PlanTableIndex, PoppedFrame, SingleLeafSpec, TrailIndex, TrieFrame,
};
use super::{DecisionDagSessionService, trie_eval};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DedupGen, SourceBytes, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{
    ChildFactScanData, ChildScanFact, DirectLeafData, KindLut, MultiLeafData, ResumeLeafData,
    SplitKey, TrieNode,
};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxFactBytesView};

/// Report whether evaluating `key` requires materialized `NodeFacts` (`tree.node(cur)`).
#[inline]
const fn split_needs_facts(key: &SplitKey) -> Flag {
    let needs = matches!(
        key,
        SplitKey::Tag(_)
            | SplitKey::Text(_)
            | SplitKey::NotInText { .. }
            | SplitKey::TextRegex(_)
            | SplitKey::FirstByte(_)
            | SplitKey::HasByte { .. }
            | SplitKey::FactCmpSpan { .. }
    );
    if needs { Flag::Raised } else { Flag::Lowered }
}

impl<Owner, T> DecisionDagSessionService<'_, Owner, T>
where
    Owner: DecisionDagServicePort,
    T: SyntaxTreeServicePort,
{
    /// Allocate or reuse a non-zero deduplication generation for branching trie traversal.
    #[inline]
    pub(super) fn advance_gen(&mut self, dedup_gen: DedupGen) -> DedupGen {
        if dedup_gen.0 != 0 {
            return dedup_gen;
        }
        let next = self.scratch.node_gen.0.wrapping_add(1);
        self.scratch.node_gen = if next == 0 {
            DedupGen(1)
        } else {
            DedupGen(next)
        };
        self.scratch.node_gen
    }

    /// Push a branch onto `self.stack` when `id` is non-empty and live in `trie_live`.
    #[inline]
    pub(super) fn push_if_live(&mut self, trie_live: &[BitWord], id: TrieId) {
        if trie_eval::trie_is_empty(id) == Flag::Lowered
            && trie_eval::trie_is_live(trie_live, id) == Flag::Raised
        {
            self.stack.push(TrieFrame {
                id,
                dedup_gen: self.dedup_gen,
                non_cap_dedup_gen: self.non_cap_dedup_gen,
                mark: self.trail.mark(),
                target: BranchTarget::Register(self.register),
            });
        }
    }

    /// Emit all admitted clauses from one bitset word of a multi-clause trie leaf.
    #[inline]
    fn emit_leaf_word(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        leaf: &MultiLeafData,
        word_idx: ClauseWordIndex,
        mask: BitWord,
    ) -> Result<(), WalkError> {
        let Some(&admitted) = active.admitted_bits.get(usize::from(word_idx.0)) else {
            return Ok(());
        };
        let live = mask.0 & admitted.0;
        if live == 0 {
            return Ok(());
        }
        if leaf.overrides_len != 0 {
            return self.emit_leaf_word_with_overrides(
                active,
                input,
                out,
                leaf,
                word_idx,
                BitWord(live),
            );
        }
        let mut rem = live;
        for _ in 0..u64::BITS {
            if rem == 0 {
                break;
            }
            let Ok(bit) = usize::try_from(rem.trailing_zeros()) else {
                return Err(WalkError::Library);
            };
            rem &= rem - 1;
            let cid_usize = (usize::from(word_idx.0) << 6_u32) | bit;
            let clause_id = ClauseId(cid_usize);
            let Some(&gate) = input.program.body.fast_gates.get(cid_usize) else {
                return Err(WalkError::Library);
            };
            if self.dedup_gen.0 == 0 && trie_eval::gate_is_trivial(gate) == Flag::Raised {
                out.candidates.push(clause_id);
            } else if self.admit_leaf_gate(input, clause_id, gate, self.dedup_gen) == Flag::Raised {
                out.candidates.push(clause_id);
            } else {
                // Candidate rejected by leaf gate or deduplication.
            }
        }
        Ok(())
    }

    /// Evaluate a `TrieNode::SingleLeaf` node and emit its clause to `candidates` if admitted.
    #[inline]
    fn step_single_leaf(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        spec: &SingleLeafSpec,
    ) {
        if active
            .admitted_bits
            .get(usize::from(spec.word.0))
            .is_some_and(|admitted| (admitted.0 & spec.bit.0) != 0)
        {
            let clause_id = ClauseId(usize::from(spec.cid.0));
            if self.dedup_gen.0 == 0 && trie_eval::gate_is_trivial(spec.gate) == Flag::Raised {
                out.candidates.push(clause_id);
            } else if self.admit_leaf_gate(input, clause_id, spec.gate, self.dedup_gen)
                == Flag::Raised
            {
                out.candidates.push(clause_id);
            } else {
                // Candidate rejected by leaf gate or deduplication.
            }
        }
        self.cur_id = TRIE_EMPTY;
    }

    /// Evaluate a `TrieNode::DirectLeaf` node, pushing directly into `MatchedHits` with zero `matcher` call.
    #[inline]
    fn step_direct_leaf(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        data: &DirectLeafData,
    ) -> Result<(), WalkError> {
        if active
            .admitted_bits
            .get(usize::from(data.word))
            .is_some_and(|admitted| (admitted.0 & data.bit) != 0)
        {
            self.emit_direct_hit(
                active,
                input,
                out,
                LeafEmitReq {
                    clause_id: ClauseId(usize::from(data.cid)),
                    gate: data.gate,
                    table_id: PlanTableIndex(data.plan_id),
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
    fn step_resume_leaf(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        data: &ResumeLeafData,
    ) -> Result<(), WalkError> {
        if active
            .admitted_bits
            .get(usize::from(data.word))
            .is_some_and(|admitted| (admitted.0 & data.bit) != 0)
        {
            self.emit_resume_hit(
                active,
                input,
                out,
                LeafEmitReq {
                    clause_id: ClauseId(usize::from(data.cid)),
                    gate: data.gate,
                    table_id: PlanTableIndex(data.spec_id),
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
    fn step_leaf(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        leaf: &MultiLeafData,
    ) -> Result<(), WalkError> {
        self.emit_leaf_word(
            active,
            input,
            out,
            leaf,
            ClauseWordIndex(leaf.clauses.word0),
            BitWord(leaf.clauses.mask0),
        )?;
        for &(word_idx, mask) in &leaf.clauses.extra {
            self.emit_leaf_word(
                active,
                input,
                out,
                leaf,
                ClauseWordIndex(word_idx),
                BitWord(mask),
            )?;
        }
        self.cur_id = TRIE_EMPTY;
        Ok(())
    }

    /// Evaluate a `TrieNode::Split` dispatch node, skipping dead constrained branches without tree queries.
    #[inline]
    fn step_split_node(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        key: &SplitKey,
        wildcard: TrieId,
    ) -> Result<(), WalkError> {
        let trie_live = active.trie_live;
        if trie_eval::split_branches_all_dead(active.admitted_bits, trie_live, key) == Flag::Raised
        {
            self.cur_id = trie_eval::live_or_empty(trie_live, wildcard);
            return Ok(());
        }
        let sub = if split_needs_facts(key) == Flag::Raised {
            let resolved = self.trail_full_at(self.register)?;
            self.lookup_split(input, key, resolved.node, resolved.facts)?
        } else {
            let current = self.trail.node_at(self.register)?;
            self.lookup_split_node_only(input, key, current)?
        };
        if trie_eval::trie_is_empty(sub) == Flag::Lowered
            && trie_eval::trie_is_live(trie_live, sub) == Flag::Raised
        {
            if trie_eval::trie_is_empty(wildcard) == Flag::Lowered {
                self.push_if_live(trie_live, wildcard);
            }
            self.cur_id = sub;
        } else {
            self.cur_id = trie_eval::live_or_empty(trie_live, wildcard);
        }
        Ok(())
    }

    /// Evaluate a `TrieNode::Parent` dispatch node, binding the ascended parent onto `self.trail`.
    #[inline(never)]
    fn step_parent_node(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        steps: ParentHops,
        by_kind: &KindLut,
        wildcard: TrieId,
    ) -> Result<(), WalkError> {
        let trie_live = active.trie_live;
        if trie_eval::kind_lut_all_dead(active.admitted_bits, trie_live, by_kind) == Flag::Raised {
            self.cur_id = trie_eval::live_or_empty(trie_live, wildcard);
            return Ok(());
        }
        let step_n = usize::from(steps.0);
        if let Some(anc_idx) = input.ancestors.len().checked_sub(step_n)
            && let Some(&par) = input.ancestors.get(anc_idx)
        {
            let sub_live =
                trie_eval::live_or_empty(trie_live, trie_eval::kind_lut_get(by_kind, par.kind));
            if trie_eval::trie_is_empty(sub_live) == Flag::Lowered {
                self.push_if_live(trie_live, wildcard);
                self.register = self.trail.push(par.node)?;
                self.cur_id = sub_live;
                return Ok(());
            }
        }
        self.cur_id = trie_eval::live_or_empty(trie_live, wildcard);
        Ok(())
    }

    /// Evaluate a `TrieNode::ChildKind` dispatch node.
    #[inline(never)]
    fn step_child_kind_node(
        &mut self,
        active: ActiveScreenView<'_>,
        by_kind: &KindLut,
        wildcard: TrieId,
    ) -> Result<(), WalkError> {
        let trie_live = active.trie_live;
        if trie_eval::kind_lut_all_dead(active.admitted_bits, trie_live, by_kind) == Flag::Raised {
            self.cur_id = trie_eval::live_or_empty(trie_live, wildcard);
            return Ok(());
        }
        let base = self.field_buf.0.len();
        let owner = self.trail.node_at(self.register)?;
        self.tree.children(owner, &mut self.field_buf);
        let end = self.field_buf.0.len();
        let mut pushed_any = Flag::Lowered;
        if base < end {
            let mut cur_gen = self.dedup_gen;
            let mut cur_non_cap_gen = self.non_cap_dedup_gen;
            let mut seen_kinds = KindMask::EMPTY;
            for idx in (base..end).rev() {
                let Some(&child) = self.field_buf.0.get(idx) else {
                    continue;
                };
                let child_kind = self.tree.node_kind(child);
                if seen_kinds[child_kind] == Flag::Raised {
                    continue;
                }
                seen_kinds.extend([child_kind]);
                let sub_live = trie_eval::live_or_empty(
                    trie_live,
                    trie_eval::kind_lut_get(by_kind, child_kind),
                );
                if trie_eval::trie_is_empty(sub_live) == Flag::Lowered {
                    if pushed_any == Flag::Lowered {
                        self.push_if_live(trie_live, wildcard);
                        cur_gen = self.advance_gen(cur_gen);
                        cur_non_cap_gen = self.advance_gen(cur_non_cap_gen);
                        pushed_any = Flag::Raised;
                    }
                    self.stack.push(TrieFrame {
                        id: sub_live,
                        dedup_gen: cur_gen,
                        non_cap_dedup_gen: cur_non_cap_gen,
                        mark: self.trail.mark(),
                        target: BranchTarget::Register(self.register),
                    });
                }
            }
        }
        self.field_buf.0.truncate(base);
        self.cur_id = if pushed_any == Flag::Lowered {
            trie_eval::live_or_empty(trie_live, wildcard)
        } else {
            TRIE_EMPTY
        };
        Ok(())
    }

    /// Evaluate a closed `TrieNode::ChildFactScan` direct-child existence/absence node.
    #[inline(never)]
    fn step_child_fact_scan(
        &mut self,
        active: ActiveScreenView<'_>,
        scan: &ChildFactScanData,
    ) -> Result<(), WalkError> {
        let trie_live = active.trie_live;
        if trie_eval::trie_is_live(trie_live, scan.next) == Flag::Lowered {
            self.cur_id = trie_eval::live_or_empty(trie_live, scan.wildcard);
            return Ok(());
        }
        let base = self.field_buf.0.len();
        let owner = self.trail.node_at(self.register)?;
        self.tree.children(owner, &mut self.field_buf);
        let end = self.field_buf.0.len();
        let mut found = Flag::Lowered;
        for idx in base..end {
            let Some(&child) = self.field_buf.0.get(idx) else {
                break;
            };
            let child_kind = self.tree.node_kind(child);
            if trie_eval::kind_filter_matches(&scan.kinds, child_kind) == Flag::Lowered {
                continue;
            }
            let matched = match &scan.fact {
                ChildScanFact::Any => Flag::Raised,
                ChildScanFact::Borrowed(test) => {
                    let fact = self.tree.fact_bytes(child, test.property)?;
                    match SyntaxFactBytesView::from(&fact) {
                        SyntaxFactBytesView::Bytes(slice) => {
                            trie_eval::check_fact_test_bytes(SourceBytes(slice.into()), test)
                        }
                        SyntaxFactBytesView::Absent => Flag::Lowered,
                    }
                }
            };
            if matched == Flag::Raised {
                found = Flag::Raised;
                break;
            }
        }
        self.field_buf.0.truncate(base);
        if found == scan.expect_exists {
            self.push_if_live(trie_live, scan.wildcard);
            self.cur_id = scan.next;
        } else {
            self.cur_id = trie_eval::live_or_empty(trie_live, scan.wildcard);
        }
        Ok(())
    }

    /// Drive the single canonical explicit-stack cursor loop starting from a verified-live `first_node`.
    #[inline]
    pub(super) fn run_cursor(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        first_node: &TrieNode,
    ) -> Result<(), WalkError> {
        let arena = &input.program.body.trie_arena;
        let mut node = first_node;
        loop {
            match node {
                TrieNode::Split { key, wildcard } => {
                    self.step_split_node(active, input, key, *wildcard)?;
                }
                TrieNode::SingleLeaf {
                    cid,
                    word,
                    bit,
                    gate,
                } => self.step_single_leaf(
                    active,
                    input,
                    out,
                    &SingleLeafSpec {
                        cid: LeafClauseOrdinal(*cid),
                        word: ClauseWordIndex(*word),
                        bit: BitWord(*bit),
                        gate: *gate,
                    },
                ),
                TrieNode::DirectLeaf(data) => {
                    self.step_direct_leaf(active, input, out, data)?;
                }
                TrieNode::ResumeLeaf(data) => {
                    self.step_resume_leaf(active, input, out, data)?;
                }
                TrieNode::Leaf(leaf) => self.step_leaf(active, input, out, leaf)?,
                TrieNode::ResetToRoot { next } => {
                    self.register = TrailIndex(0);
                    self.cur_id = trie_eval::live_or_empty(active.trie_live, *next);
                }
                TrieNode::Field {
                    field,
                    by_kind,
                    any_kind,
                    absent,
                    multi_only,
                    wildcard,
                    stream_children,
                } => self.step_field_node(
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
                )?,
                TrieNode::Parent {
                    steps,
                    by_kind,
                    wildcard,
                } => {
                    self.step_parent_node(active, input, ParentHops(*steps), by_kind, *wildcard)?;
                }
                TrieNode::ChildKind { by_kind, wildcard } => {
                    self.step_child_kind_node(active, by_kind, *wildcard)?;
                }
                TrieNode::ChildFactScan(scan) => {
                    self.step_child_fact_scan(active, scan)?;
                }
            }
            if trie_eval::trie_is_empty(self.cur_id) == Flag::Raised {
                let PoppedFrame::Frame(frame) = self.stack.pop() else {
                    return Ok(());
                };
                self.cur_id = frame.id;
                self.dedup_gen = frame.dedup_gen;
                self.non_cap_dedup_gen = frame.non_cap_dedup_gen;
                self.trail.rewind(frame.mark);
                self.register = match frame.target {
                    BranchTarget::Register(register) => register,
                    BranchTarget::Child(child) => self.trail.push(child)?,
                };
            }
            let Ok(node_idx) = usize::try_from(self.cur_id.0) else {
                return Err(WalkError::Library);
            };
            let next_node = arena.get(node_idx).ok_or(WalkError::Library)?;
            node = next_node;
        }
    }
}
