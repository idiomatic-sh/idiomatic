//! Inline full-depth `DagTrail`, `DirectLeaf` hit emission, and `ResumeLeaf` handoff helpers.

use super::TrieDispatchState;
use super::gates::{SiblingEdgesCache, admit_leaf_gate, gate_is_trivial, resolve_sib_edges};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::trie_dispatch::interface::{
    DagResumeHit, TrieDispatchInput, TrieDispatchOutput,
};
use crate::direct_match::concepts::vm_ir::schema::ClauseFastGate;
use crate::direct_match::concepts::vm_ir::trie::{DIRECT_PLAN_ROOT_SLOT0, MAX_DAG_RESUME_NODES};
use crate::direct_match::schema::internal::{
    AncKindsRef, DirectBoundNode, MAX_VM_REGS, MAX_VM_SLOTS,
};
use crate::direct_match::schema::{BoundSlot, ClauseId, DedupGen, NodeIdentity, RuleOrdinal};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{ByteSpan, Count, Flag};

/// One slot in the inline `DagTrail` register stack (zero heap allocation, no `Option`).
#[derive(Clone, Copy)]
enum DagTrailSlot<Node> {
    /// Unused trail slot.
    Empty,
    /// Descended node whose full `NodeFacts` have not yet been fetched.
    NodeOnly(Node),
    /// Node with materialized `NodeFacts`.
    Full {
        /// Syntax node handle.
        node: Node,
        /// Cached `NodeFacts` for `node`.
        facts: NodeFacts,
    },
}

/// Inline stack-allocated register trail recording every node bound along the active DAG path.
pub(super) struct DagTrail<Node> {
    /// Fixed inline register array sized to `MAX_VM_REGS`.
    slots: [DagTrailSlot<Node>; MAX_VM_REGS],
    /// Number of populated entries (`1..=MAX_VM_REGS`).
    len: u8,
}

impl<Node: Copy> DagTrail<Node> {
    /// Construct an empty persistent trail initialized once per file.
    #[inline]
    pub(super) const fn empty() -> Self {
        Self {
            slots: [DagTrailSlot::Empty; MAX_VM_REGS],
            len: 0,
        }
    }

    /// Reset the trail in place to `[Full { node: root, facts: root_facts }]` (touches only slot 0).
    #[inline]
    pub(super) fn reset_root(&mut self, root: Node, root_facts: NodeFacts) {
        if let Some(slot) = self.slots.first_mut() {
            *slot = DagTrailSlot::Full {
                node: root,
                facts: root_facts,
            };
        }
        self.len = 1;
    }

    /// Return the current trail length.
    #[inline]
    pub(super) const fn len(&self) -> u8 {
        self.len
    }

    /// Rewind the trail length back to `new_len`.
    #[inline]
    pub(super) fn truncate(&mut self, new_len: u8) {
        self.len = new_len.min(self.len);
    }

    /// Push one node with lazy `NodeFacts` resolution onto the trail.
    #[inline]
    pub(super) fn push_node_only(&mut self, node: Node) {
        let idx = usize::from(self.len);
        if let Some(slot) = self.slots.get_mut(idx) {
            *slot = DagTrailSlot::NodeOnly(node);
            self.len += 1;
        }
    }

    /// Push one node with already-materialized `NodeFacts` onto the trail.
    #[inline]
    pub(super) fn push_full(&mut self, node: Node, facts: NodeFacts) {
        let idx = usize::from(self.len);
        if let Some(slot) = self.slots.get_mut(idx) {
            *slot = DagTrailSlot::Full { node, facts };
            self.len += 1;
        }
    }

    /// Read the node handle stored at `trail_idx`.
    #[inline]
    pub(super) fn node_at(&self, trail_idx: u8) -> Result<Node, WalkError> {
        let idx = usize::from(trail_idx);
        if idx >= usize::from(self.len) {
            return Err(WalkError::Library);
        }
        match self.slots.get(idx).copied() {
            Some(DagTrailSlot::NodeOnly(node) | DagTrailSlot::Full { node, .. }) => Ok(node),
            Some(DagTrailSlot::Empty) | None => Err(WalkError::Library),
        }
    }

    /// Read `(node, facts)` at `trail_idx`, lazily fetching and caching `tree.node(node)` on first demand.
    #[inline]
    pub(super) fn full_at<T>(
        &mut self,
        tree: &T,
        trail_idx: u8,
    ) -> Result<(Node, NodeFacts), WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        let idx = usize::from(trail_idx);
        if idx >= usize::from(self.len) {
            return Err(WalkError::Library);
        }
        match self.slots.get(idx).copied() {
            Some(DagTrailSlot::Full { node, facts }) => Ok((node, facts)),
            Some(DagTrailSlot::NodeOnly(node)) => {
                let facts = tree.node(node);
                if let Some(slot) = self.slots.get_mut(idx) {
                    *slot = DagTrailSlot::Full { node, facts };
                }
                Ok((node, facts))
            }
            Some(DagTrailSlot::Empty) | None => Err(WalkError::Library),
        }
    }
}

/// Parameters for one direct-emit or resume-emit leaf evaluation.
#[derive(Clone, Copy)]
pub(super) struct LeafEmitReq {
    /// Target clause ordinal.
    pub(super) clause_id: ClauseId,
    /// Inline pre-matcher fast gate.
    pub(super) gate: ClauseFastGate,
    /// `plan_id` (for direct emit) or `spec_id` (for resume emit).
    pub(super) table_id: u16,
    /// Non-capturing deduplication generation.
    pub(super) dedup_gen: DedupGen,
    /// Capturing/streaming deduplication generation.
    pub(super) non_cap_dedup_gen: DedupGen,
}

/// Mutable cursor references bundled for `emit_direct_hit` and `emit_resume_hit`.
pub(super) struct DagEmitMut<'a, 'out, Node> {
    /// Reusable per-worker deduplication state.
    pub(super) state: &'a mut TrieDispatchState,
    /// Lazily resolved sibling-edge cache for `root`.
    pub(super) sib_edges: &'a mut SiblingEdgesCache,
    /// Active inline `DagTrail`.
    pub(super) trail: &'a mut DagTrail<Node>,
    /// Output sinks (`candidates`, `resumes`, `hits`).
    pub(super) out: &'a mut TrieDispatchOutput<'out, Node>,
}

/// Test whether `span` contains at least one Phase-1 hit for `rule` in sorted `exclude_rule_hits`.
#[inline]
fn span_contains_any_rule_hit(
    span: ByteSpan,
    rule: RuleOrdinal,
    exclude_rule_hits: &[(RuleOrdinal, ByteSpan)],
) -> Flag {
    let start_idx = exclude_rule_hits.partition_point(|&(hit_rule, hit_span)| {
        hit_rule < rule || (hit_rule == rule && hit_span.start < span.start)
    });
    if let Some(tail) = exclude_rule_hits.get(start_idx..) {
        for &(hit_rule, hit_span) in tail {
            if hit_rule != rule || hit_span.start > span.end {
                break;
            }
            if hit_span.end <= span.end {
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
    input: &TrieDispatchInput<'_, Node>,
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
    span_contains_any_rule_hit(input.root_facts.span, clause.rule, active.exclude_rule_hits)
}

/// Emit one multi-slot DAG-proven direct hit into `ctx.out.hits` (outlined to keep `cursor::run` stack small).
#[inline(never)]
fn emit_direct_plan<T>(
    tree: &T,
    input: &TrieDispatchInput<'_, T::Node>,
    ctx: &mut DagEmitMut<'_, '_, T::Node>,
    req: LeafEmitReq,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let Some(plan) = input
        .program
        .body
        .direct_plans
        .get(usize::from(req.table_id))
    else {
        return Err(WalkError::Library);
    };
    let eff_gen = if plan.captures_child == Flag::Raised {
        req.non_cap_dedup_gen
    } else {
        req.dedup_gen
    };
    let admitted = if eff_gen.0 == 0 && gate_is_trivial(req.gate) == Flag::Raised {
        Flag::Raised
    } else {
        let edges = resolve_sib_edges(tree, input.root, ctx.sib_edges, req.gate);
        admit_leaf_gate(ctx.state, edges, input, req.clause_id, req.gate, eff_gen)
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
        let (node, facts) = ctx.trail.full_at(tree, bind.trail_idx)?;
        *dst = BoundSlot {
            slot: Count(usize::from(bind.slot)),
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
        };
    }
    ctx.state.direct_leaf_emits += 1;
    let slice = buf.get(..count).ok_or(WalkError::Library)?;
    ctx.out.hits.push_direct_slots(req.clause_id, slice)
}

/// Emit one 100% DAG-proven direct hit straight into `ctx.out.hits` without touching `matcher`.
#[inline]
pub(super) fn emit_direct_hit<T>(
    tree: &T,
    active: ActiveScreenView<'_>,
    input: &TrieDispatchInput<'_, T::Node>,
    ctx: &mut DagEmitMut<'_, '_, T::Node>,
    req: LeafEmitReq,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if passes_exclude_in_root(active, input, req.clause_id) == Flag::Lowered {
        return Ok(());
    }
    if req.table_id == DIRECT_PLAN_ROOT_SLOT0 {
        let admitted = if req.dedup_gen.0 == 0 && gate_is_trivial(req.gate) == Flag::Raised {
            Flag::Raised
        } else {
            let edges = resolve_sib_edges(tree, input.root, ctx.sib_edges, req.gate);
            admit_leaf_gate(
                ctx.state,
                edges,
                input,
                req.clause_id,
                req.gate,
                req.dedup_gen,
            )
        };
        if admitted == Flag::Raised {
            ctx.state.direct_leaf_emits += 1;
            ctx.out
                .hits
                .push_single_root(req.clause_id, Count(0), input.root, input.root_facts)?;
        }
        return Ok(());
    }
    emit_direct_plan(tree, input, ctx, req)
}

/// Emit one prefix-proven `DagResumeHit` into `ctx.out.resumes` for handoff to `matcher` at `resume_pc`.
#[inline(never)]
pub(super) fn emit_resume_hit<T>(
    tree: &T,
    active: ActiveScreenView<'_>,
    input: &TrieDispatchInput<'_, T::Node>,
    ctx: &mut DagEmitMut<'_, '_, T::Node>,
    req: LeafEmitReq,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if passes_exclude_in_root(active, input, req.clause_id) == Flag::Lowered {
        return Ok(());
    }
    let Some(spec) = input
        .program
        .body
        .resume_specs
        .get(usize::from(req.table_id))
    else {
        return Err(WalkError::Library);
    };
    let eff_gen = if spec.streams_child == Flag::Raised {
        req.non_cap_dedup_gen
    } else {
        req.dedup_gen
    };
    let admitted = if eff_gen.0 == 0 && gate_is_trivial(req.gate) == Flag::Raised {
        Flag::Raised
    } else {
        let edges = resolve_sib_edges(tree, input.root, ctx.sib_edges, req.gate);
        admit_leaf_gate(ctx.state, edges, input, req.clause_id, req.gate, eff_gen)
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
        *dst = ctx.trail.node_at(trail_idx)?;
    }
    ctx.state.resume_leaf_emits += 1;
    ctx.out.resumes.push(DagResumeHit {
        cid: req.clause_id,
        spec_id: req.table_id,
        node_len,
        nodes,
    });
    Ok(())
}
