//! Inline full-depth `DagTrail`, `DirectLeaf` hit emission, and `ResumeLeaf` handoff helpers.

use super::super::interface::{
    DagResumeHit, DecisionDagInput, DecisionDagOutput, DecisionDagServicePort, ResumeNodeLen,
    ResumeSpecId,
};
use super::super::types::{
    ClauseWordIndex, DagResolvedNode, DagTrail, DagTrailSlot, LeafClauseOrdinal, LeafEmitReq,
    LeafOverrideTable, PlanTableIndex, TrailIndex,
};
use super::{DecisionDagSessionService, trie_eval};
use crate::direct_match::concepts::matched_hits::schema::{
    HitHeader, MatchedHits, SlabLen, SlabStart,
};
use crate::direct_match::concepts::program_ir::constants::MAX_VM_SLOTS;
use crate::direct_match::concepts::program_ir::schema::{AncKindsRef, DirectBoundNode};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{BitWord, ClauseId};
use crate::direct_match::concepts::vm_trie::schema::{
    DIRECT_PLAN_ROOT_SLOT0, LeafOverrideLookup, MAX_DAG_RESUME_NODES, MultiLeafData,
};
use crate::direct_match::schema::{BoundSlot, NodeIdentity, RuleOrdinal};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{ByteSpan, Count, Flag};

impl<Node: Copy> DagTrail<Node> {
    /// Reset the trail in place to `[Full { node: root, facts: root_facts }]` (touches only slot 0).
    #[inline]
    pub(super) fn reset_root(&mut self, root: Node, root_facts: NodeFacts) {
        if let Some(slot) = self.slots.first_mut() {
            *slot = DagTrailSlot::Full {
                node: root,
                facts: root_facts,
            };
        }
        self.len = TrailIndex(1);
    }

    /// Return the current trail length.
    #[inline]
    pub(super) const fn mark(&self) -> TrailIndex {
        self.len
    }

    /// Restore the saved prefix and keep its resolved facts.
    #[inline]
    pub(super) fn rewind(&mut self, mark: TrailIndex) {
        self.len = TrailIndex(mark.0.min(self.len.0));
    }

    /// Append a path register. Resolve its facts only when a split or projection needs them.
    #[inline]
    pub(super) fn push(&mut self, node: Node) -> Result<TrailIndex, WalkError> {
        let register = self.len.0;
        let slot = self
            .slots
            .get_mut(usize::from(register))
            .ok_or(WalkError::Library)?;
        *slot = DagTrailSlot::NodeOnly(node);
        self.len = TrailIndex(register + 1);
        Ok(TrailIndex(register))
    }

    /// Read a node without materializing its facts.
    #[inline]
    pub(super) fn node_at(&self, trail_idx: TrailIndex) -> Result<Node, WalkError> {
        let idx = usize::from(trail_idx.0);
        if idx >= usize::from(self.len.0) {
            return Err(WalkError::Library);
        }
        match self.slots.get(idx).copied() {
            Some(DagTrailSlot::NodeOnly(node) | DagTrailSlot::Full { node, .. }) => Ok(node),
            Some(DagTrailSlot::Empty) | None => Err(WalkError::Library),
        }
    }
}

/// Test whether `span` contains at least one Phase-1 hit for `rule` in `active.exclude_rule_hits`.
#[inline]
fn span_contains_any_rule_hit(
    span: ByteSpan,
    rule: RuleOrdinal,
    active: ActiveScreenView<'_>,
) -> Flag {
    let exclude_rule_hits = active.exclude_rule_hits;
    let start_idx = exclude_rule_hits.partition_point(|hit| {
        hit.rule < rule || (hit.rule == rule && hit.span.start < span.start)
    });
    if let Some(tail) = exclude_rule_hits.get(start_idx..) {
        for hit in tail {
            if hit.rule != rule || hit.span.start > span.end {
                break;
            }
            if hit.span.end <= span.end {
                return Flag::Raised;
            }
        }
    }
    Flag::Lowered
}

/// Check Phase-2 `exclude_in_root` span pruning when `active.has_exclude_rule_hits` is raised.
#[inline]
fn passes_exclude_in_root<Node>(
    active: ActiveScreenView<'_>,
    input: &DecisionDagInput<'_, Node>,
    clause_id: ClauseId,
) -> Flag {
    if active.has_exclude_rule_hits == Flag::Lowered {
        return Flag::Raised;
    }
    let Some(clause) = input.program.body.clauses.get(clause_id.0) else {
        return Flag::Lowered;
    };
    if clause.exclude_in_root == Flag::Lowered {
        return Flag::Raised;
    }
    span_contains_any_rule_hit(input.root_facts.span, clause.rule, active)
}

impl<Owner, T> DecisionDagSessionService<'_, Owner, T>
where
    Owner: DecisionDagServicePort,
    T: SyntaxTreeServicePort,
{
    /// Append one root-only single-slot DAG-direct hit into `hits`.
    #[inline]
    fn push_single_root(
        &self,
        hits: &mut MatchedHits<T::Node>,
        clause: ClauseId,
        slot: Count,
        node: T::Node,
        facts: NodeFacts,
    ) -> Result<(), WalkError> {
        let Ok(bindings_start) = u32::try_from(hits.bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(anc_start) = u32::try_from(hits.anc_counts.len()) else {
            return Err(WalkError::Library);
        };
        if hits.bindings.capacity() == 0 {
            hits.bindings.reserve(16);
        }
        hits.bindings.push(BoundSlot {
            slot,
            id: NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            start: facts.span.start,
            end: facts.span.end,
            field_index: Count(usize::MAX),
            node: DirectBoundNode::Node(node),
            anc_ref: AncKindsRef::None,
        });
        hits.headers.push(HitHeader {
            clause,
            bindings_start: SlabStart(bindings_start),
            bindings_len: SlabLen(1),
            anc_start: SlabStart(anc_start),
            anc_len: SlabLen(0),
        });
        Ok(())
    }

    /// Append one multi-slot DAG-direct hit with pre-built `slots` and zero `anc_counts` entries.
    #[inline]
    fn push_direct_slots(
        &self,
        hits: &mut MatchedHits<T::Node>,
        clause: ClauseId,
        slots: &[BoundSlot<T::Node>],
    ) -> Result<(), WalkError> {
        let Ok(bindings_start) = u32::try_from(hits.bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(bindings_len) = u16::try_from(slots.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(anc_start) = u32::try_from(hits.anc_counts.len()) else {
            return Err(WalkError::Library);
        };
        if hits.bindings.capacity() == 0 && !slots.is_empty() {
            hits.bindings.reserve(slots.len().max(16));
        }
        hits.bindings.extend_from_slice(slots);
        hits.headers.push(HitHeader {
            clause,
            bindings_start: SlabStart(bindings_start),
            bindings_len: SlabLen(bindings_len),
            anc_start: SlabStart(anc_start),
            anc_len: SlabLen(0),
        });
        Ok(())
    }
    /// Read `(node, facts)` at `trail_idx`, lazily fetching and caching `tree.node(node)` on first demand.
    #[inline]
    pub(super) fn trail_full_at(
        &mut self,
        trail_idx: TrailIndex,
    ) -> Result<DagResolvedNode<T::Node>, WalkError> {
        let idx = usize::from(trail_idx.0);
        if idx >= usize::from(self.trail.len.0) {
            return Err(WalkError::Library);
        }
        match self.trail.slots.get(idx).copied() {
            Some(DagTrailSlot::Full { node, facts }) => Ok(DagResolvedNode { node, facts }),
            Some(DagTrailSlot::NodeOnly(node)) => {
                let facts = self.tree.node(node);
                if let Some(slot) = self.trail.slots.get_mut(idx) {
                    *slot = DagTrailSlot::Full { node, facts };
                }
                Ok(DagResolvedNode { node, facts })
            }
            Some(DagTrailSlot::Empty) | None => Err(WalkError::Library),
        }
    }

    /// Emit one multi-slot DAG-proven direct hit into `out.hits` (outlined to keep `run_cursor` stack small).
    #[inline(never)]
    fn emit_direct_plan(
        &mut self,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        req: LeafEmitReq,
    ) -> Result<(), WalkError> {
        let Some(plan) = input
            .program
            .body
            .direct_plans
            .get(usize::from(req.table_id.0))
        else {
            return Err(WalkError::Library);
        };
        let eff_gen = if plan.captures_child == Flag::Raised {
            req.non_cap_dedup_gen
        } else {
            req.dedup_gen
        };
        let admitted = if eff_gen.0 == 0 && trie_eval::gate_is_trivial(req.gate) == Flag::Raised {
            Flag::Raised
        } else {
            self.admit_leaf_gate(input, req.clause_id, req.gate, eff_gen)
        };
        if admitted == Flag::Lowered {
            return Ok(());
        }
        let count = plan.binds.len();
        if count > MAX_VM_SLOTS {
            return Err(WalkError::Library);
        }
        let mut buf = [BoundSlot {
            slot: Count(0),
            id: NodeIdentity {
                start: input.root_facts.span.start,
                end: input.root_facts.span.end,
                kind: input.root_facts.kind,
            },
            start: input.root_facts.span.start,
            end: input.root_facts.span.end,
            field_index: Count(usize::MAX),
            node: DirectBoundNode::Node(input.root),
            anc_ref: AncKindsRef::None,
        }; MAX_VM_SLOTS];
        for (dst, bind) in buf.iter_mut().zip(plan.binds.iter()) {
            let resolved = self.trail_full_at(TrailIndex(bind.trail_idx))?;
            *dst = BoundSlot {
                slot: Count(usize::from(bind.slot)),
                id: NodeIdentity {
                    start: resolved.facts.span.start,
                    end: resolved.facts.span.end,
                    kind: resolved.facts.kind,
                },
                start: resolved.facts.span.start,
                end: resolved.facts.span.end,
                field_index: Count(usize::MAX),
                node: DirectBoundNode::Node(resolved.node),
                anc_ref: AncKindsRef::None,
            };
        }
        self.scratch.direct_leaf_emits.0 += 1;
        let slice = buf.get(..count).ok_or(WalkError::Library)?;
        self.push_direct_slots(out.hits, req.clause_id, slice)
    }

    /// Emit one 100% DAG-proven direct hit straight into `out.hits` without touching `matcher`.
    #[inline]
    pub(super) fn emit_direct_hit(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        req: LeafEmitReq,
    ) -> Result<(), WalkError> {
        if passes_exclude_in_root(active, input, req.clause_id) == Flag::Lowered {
            return Ok(());
        }
        if req.table_id.0 == DIRECT_PLAN_ROOT_SLOT0 {
            let admitted =
                if req.dedup_gen.0 == 0 && trie_eval::gate_is_trivial(req.gate) == Flag::Raised {
                    Flag::Raised
                } else {
                    self.admit_leaf_gate(input, req.clause_id, req.gate, req.dedup_gen)
                };
            if admitted == Flag::Raised {
                self.scratch.direct_leaf_emits.0 += 1;
                self.push_single_root(
                    out.hits,
                    req.clause_id,
                    Count(0),
                    input.root,
                    input.root_facts,
                )?;
            }
            return Ok(());
        }
        self.emit_direct_plan(input, out, req)
    }

    /// Emit one prefix-proven `DagResumeHit` into `out.resumes` for handoff to `matcher` at `resume_pc`.
    #[inline(never)]
    pub(super) fn emit_resume_hit(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        req: LeafEmitReq,
    ) -> Result<(), WalkError> {
        if passes_exclude_in_root(active, input, req.clause_id) == Flag::Lowered {
            return Ok(());
        }
        let Some(spec) = input
            .program
            .body
            .resume_specs
            .get(usize::from(req.table_id.0))
        else {
            return Err(WalkError::Library);
        };
        let eff_gen = if spec.streams_child == Flag::Raised {
            req.non_cap_dedup_gen
        } else {
            req.dedup_gen
        };
        let admitted = if eff_gen.0 == 0 && trie_eval::gate_is_trivial(req.gate) == Flag::Raised {
            Flag::Raised
        } else {
            self.admit_leaf_gate(input, req.clause_id, req.gate, eff_gen)
        };
        if admitted == Flag::Lowered {
            return Ok(());
        }
        let count = spec.trail_indices.len();
        let Ok(node_len) = u8::try_from(count) else {
            return Err(WalkError::Library);
        };
        if count > MAX_DAG_RESUME_NODES {
            return Err(WalkError::Library);
        }
        let mut nodes = [input.root; MAX_DAG_RESUME_NODES];
        for (dst, &trail_idx) in nodes.iter_mut().zip(spec.trail_indices.iter()) {
            *dst = self.trail.node_at(TrailIndex(trail_idx))?;
        }
        self.scratch.resume_leaf_emits.0 += 1;
        out.resumes.push(DagResumeHit {
            cid: req.clause_id,
            spec_id: ResumeSpecId(req.table_id.0),
            node_len: ResumeNodeLen(node_len),
            nodes,
        });
        Ok(())
    }

    /// Emit all admitted clauses from one bitset word of a multi-clause leaf carrying direct/resume overrides.
    #[inline(never)]
    pub(super) fn emit_leaf_word_with_overrides(
        &mut self,
        active: ActiveScreenView<'_>,
        input: &DecisionDagInput<'_, T::Node>,
        out: &mut DecisionDagOutput<'_, T::Node>,
        leaf: &MultiLeafData,
        word_idx: ClauseWordIndex,
        live: BitWord,
    ) -> Result<(), WalkError> {
        let mut rem = live.0;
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
            let override_mode = match u16::try_from(cid_usize) {
                Ok(cid_u16) => trie_eval::lookup_leaf_override(
                    leaf,
                    LeafOverrideTable(input.program.body.leaf_overrides.as_ref()),
                    LeafClauseOrdinal(cid_u16),
                )?,
                Err(_) => return Err(WalkError::Library),
            };
            match override_mode {
                LeafOverrideLookup::Direct(plan_id) => {
                    self.emit_direct_hit(
                        active,
                        input,
                        out,
                        LeafEmitReq {
                            clause_id,
                            gate,
                            table_id: PlanTableIndex(plan_id),
                            dedup_gen: self.dedup_gen,
                            non_cap_dedup_gen: self.non_cap_dedup_gen,
                        },
                    )?;
                }
                LeafOverrideLookup::Resume(spec_id) => {
                    self.emit_resume_hit(
                        active,
                        input,
                        out,
                        LeafEmitReq {
                            clause_id,
                            gate,
                            table_id: PlanTableIndex(spec_id),
                            dedup_gen: self.dedup_gen,
                            non_cap_dedup_gen: self.non_cap_dedup_gen,
                        },
                    )?;
                }
                LeafOverrideLookup::Matcher => {
                    if self.dedup_gen.0 == 0 && trie_eval::gate_is_trivial(gate) == Flag::Raised {
                        out.candidates.push(clause_id);
                    } else if self.admit_leaf_gate(input, clause_id, gate, self.dedup_gen)
                        == Flag::Raised
                    {
                        out.candidates.push(clause_id);
                    } else {
                        // Candidate rejected by leaf gate or deduplication.
                    }
                }
            }
        }
        Ok(())
    }
}
