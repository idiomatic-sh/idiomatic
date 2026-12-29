//! Direct single-IR `DirectLeaf` / `ResumeLeaf` leaf patcher and `VmTail` compiler.
//!
//! Replaces `dag_patch.rs`, `dag_patch/verify.rs`, `dag_patch/audit.rs`, and `VmOpMap`:
//! - Clauses with zero remaining VM work emit `DirectLeaf` directly with an empty `VmProgram`.
//! - Clauses with remaining VM work emit ONLY their unconsumed `VmTail` (zero root `DagAtom`s,
//!   zero pure always-descended `DagFieldRef`s) and patch `ResumeLeaf` at `resume_pc = 0`.

mod restore;
mod tables;

use super::super::types::{BuiltTries, DraftClause, ExportCaps, VmReg, VmRootStep};
use super::classify;
use super::dag_ir::{ClauseIr, NodeClauseIr, ShapeIr};
use super::vm::{self, VmCompileConfig};
use super::vm_edge::{EmitEdgeCtx, VmEdgeEmitter};
use crate::direct_match::concepts::vm_ir::ops::VmProgram;
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, ClauseFastGate, SlotTarget,
};
use crate::direct_match::concepts::vm_ir::trie::{
    DagResumeSpec, DirectPlan, LeafOverride, MAX_DAG_RESUME_NODES, TrieNode,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use crate::direct_match::schema::dag_contract::DagCoverageSummary;
use crate::direct_match::schema::internal::MAX_VM_REGS;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement};
use std::mem;

/// Finalized clauses, patched `DecisionDag` tables, and coverage summary produced from [`ClauseIr`].
pub(super) struct EmittedPackIr {
    /// Finalized per-clause compiled metadata and `VmTail` bytecode.
    pub(super) clauses: Vec<CompiledClause>,
    /// Direct-emit slot-binding plans indexed by `plan_id`.
    pub(super) direct_plans: Box<[DirectPlan]>,
    /// Prefix-handoff resume specs indexed by `spec_id`.
    pub(super) resume_specs: Box<[DagResumeSpec]>,
    /// Flat arena of sorted `(cid, LeafOverride)` slices indexed by `MultiLeafData`.
    pub(super) leaf_overrides: Box<[(u16, LeafOverride)]>,
    /// Per-clause flag raised iff capture slot `0` is bound strictly on root node `0`.
    pub(super) slot0_only_on_root: Box<[Flag]>,
    /// Compile-time `DecisionDag` fusion coverage summary.
    pub(super) coverage: DagCoverageSummary,
}

/// Pre-seeded `ResumeLeaf` handoff specification for one clause.
pub(super) struct ResumePlanSpec {
    /// `(vm_reg, ir_node_idx)` pre-seeded register bindings.
    pub(super) regs: Box<[(u8, u16)]>,
    /// `(slot_u16, ir_node_idx)` pre-bound whole-node captures.
    pub(super) slots: Box<[(u16, u16)]>,
    /// `ir_node_idx` ancestors pushed onto `extra_ancestors`.
    pub(super) ancs: Box<[u16]>,
    /// Raised iff every pre-bound field edge was `ProbeExists` (stop after first witness).
    pub(super) probe_once: Flag,
    /// Raised iff any pre-bound field edge is streamed per child.
    pub(super) streams_child: Flag,
    /// Bitmask of `NodeClauseIr::nodes` indices whose `TrieNode::Field` must set `stream_children = Raised`.
    pub(super) stream_fields: u64,
}

/// Per-clause leaf emission plan derived directly from [`NodeClauseIr`] + `always_fields`.
pub(super) enum ClauseLeafPlan {
    /// Standard `VmTail` execution starting at `pc = 0` with root in register 0 (`SingleLeaf` / `Leaf`).
    VmTail {
        /// Raised for `NodeOnly` clauses counted in `DagCoverageSummary`.
        is_node_only: Flag,
    },
    /// 100% DAG-proven direct hit emission (empty `VmProgram`).
    Direct {
        /// `(slot_u16, ir_node_idx)` bindings materialized from leaf `field_bindings`.
        binds: Box<[(u16, u16)]>,
        /// Bitmask of `NodeClauseIr::nodes` indices whose `TrieNode::Field` must set `stream_children = Raised`.
        stream_fields: u64,
    },
    /// Pre-seeded `ResumeLeaf` at `resume_pc = 0` handing off bound field registers/captures to `VmTail`.
    Resume(ResumePlanSpec),
}

/// Pre-seeded `ResumeLeaf` accumulator populated while emitting `VmTail` for a [`NodeClauseIr`].
struct ResumeBuildAcc {
    /// Assigned `(vm_reg, ir_node_idx)` pairs for pre-seeded registers (strictly sorted by `vm_reg`).
    regs: Vec<(u8, u16)>,
    /// Pre-bound `(slot_u16, ir_node_idx)` whole-node captures.
    slots: Vec<(u16, u16)>,
    /// `ir_node_idx` ancestors pushed onto `extra_ancestors`.
    ancs: Vec<u16>,
    /// Dedicated pre-seeded register assigned to each `ir.nodes[idx]` (`u8::MAX` if no VM emit needed).
    node_regs: Vec<u8>,
    /// Next free scratch VM register (strictly greater than every pre-seeded register in `regs`).
    next_reg: VmReg,
    /// Raised if any pre-bound field edge was `StreamExists`.
    has_stream_exists: Flag,
    /// Raised if any pre-bound field edge was `ProbeExists`.
    has_probe_exists: Flag,
    /// Bitmask of `NodeClauseIr::nodes` indices whose `TrieNode::Field` must stream children.
    stream_fields: u64,
}

/// Return `Flag::Raised` iff `nodes[node_idx]` has local VM work or an unconsumed child field edge.
fn node_needs_vm_register(
    nodes: &[ShapeIr],
    node_idx: usize,
    valid: u64,
    can_capture_inline: Flag,
) -> Flag {
    let Some(node) = nodes.get(node_idx) else {
        return Flag::Lowered;
    };
    if node.has_local_vm_work == Flag::Raised {
        return Flag::Raised;
    }
    let has_unconsumed_field = node
        .dag_fields
        .iter()
        .any(|edge| (valid & (1_u64 << edge.child_idx)) == 0);
    if has_unconsumed_field {
        return Flag::Raised;
    }
    let pre_captured = valid != 0
        && can_capture_inline == Flag::Raised
        && matches!(node.whole_capture, SlotTarget::Slot(_));
    if !pre_captured && node.vm_shape.capture != CaptureMode::Local {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Phase A: pre-assign dedicated VM registers (`0..=K`), inline captures, and `ancs` across the
/// `valid` tree BEFORE emitting any `VmOp`, guaranteeing no probe edge can clobber a pre-seeded reg.
fn reserve_resume_subtree(
    nodes: &[ShapeIr],
    node_idx: usize,
    valid: u64,
    can_capture_inline: Flag,
    acc: &mut ResumeBuildAcc,
) -> Result<(), DirectCompileError> {
    let Some(node) = nodes.get(node_idx) else {
        return Ok(());
    };
    if valid != 0
        && can_capture_inline == Flag::Raised
        && let SlotTarget::Slot(slot) = node.whole_capture
        && let (Ok(slot_u16), Ok(node_u16)) = (u16::try_from(slot.0), u16::try_from(node_idx))
    {
        acc.slots.push((slot_u16, node_u16));
    }
    for edge in &node.dag_fields {
        let cidx = usize::from(edge.child_idx);
        if (valid & (1_u64 << cidx)) == 0 {
            continue;
        }
        let child_has_work = tables::subtree_has_vm_work(nodes, cidx, valid);
        let child_has_cap = tables::subtree_has_inline_capture(nodes, cidx, valid);
        if child_has_work == Flag::Lowered && child_has_cap == Flag::Lowered {
            continue;
        }
        if edge.exec == AxisExec::StreamExists {
            acc.has_stream_exists = Flag::Raised;
        } else {
            acc.has_probe_exists = Flag::Raised;
        }
        acc.stream_fields |= 1_u64 << cidx;
        if node_needs_vm_register(nodes, cidx, valid, can_capture_inline) == Flag::Raised {
            let child_reg = acc.next_reg;
            if usize::from(child_reg.0) >= MAX_VM_REGS {
                return Err(DirectCompileError::InvalidCapture);
            }
            acc.next_reg = VmReg(child_reg.0 + 1);
            if let Some(slot) = acc.node_regs.get_mut(cidx) {
                *slot = child_reg.0;
            }
            acc.regs.push((child_reg.0, edge.child_idx));
        }
        if child_has_work == Flag::Raised
            && edge.track_anc == Flag::Raised
            && let Ok(par_u16) = u16::try_from(node_idx)
        {
            acc.ancs.push(par_u16);
        }
        reserve_resume_subtree(nodes, cidx, valid, can_capture_inline, acc)?;
    }
    Ok(())
}

/// Find the first merged edge position that depends on or exports a capture slot.
fn first_cap_dep_pos(ordered: &[(u16, restore::MergedEdge)]) -> usize {
    ordered
        .iter()
        .position(|(_, item)| match item {
            restore::MergedEdge::ValidField(_) => true,
            restore::MergedEdge::VmEdge(edge) => {
                !matches!(edge.key, EdgeKey::Unkeyed)
                    || edge.row_independent == Flag::Lowered
                    || (classify::bind_seal(edge.seal) == Flag::Raised
                        && edge.target.has_captures == Flag::Raised)
            }
        })
        .unwrap_or(ordered.len())
}

/// Extracted per-node VM emission state taken out of `nodes[node_idx]`.
struct NodeVmEmitState {
    /// Own `vm_shape` moved out of `nodes[node_idx]`.
    own_shape: crate::direct_match::schema::internal::CompiledShape,
    /// Original edge indices parallel to `own_shape.edges`.
    orig_vm_indices: Box<[u16]>,
    /// Pre-captured whole-node slot, if any.
    whole_cap: SlotTarget,
    /// Raised iff `whole_cap` was pre-bound in `acc.slots`.
    pre_captured: Flag,
}

/// Extract `nodes[node_idx]`'s VM state and clear `capture` when pre-bound in `acc.slots`.
fn take_node_for_vm_emit(
    node: &mut ShapeIr,
    valid: u64,
    can_capture_inline: Flag,
) -> NodeVmEmitState {
    let orig_vm_indices = mem::take(&mut node.orig_vm_edge_indices);
    let whole_cap = node.whole_capture;
    let pre_captured = if valid != 0
        && can_capture_inline == Flag::Raised
        && matches!(whole_cap, SlotTarget::Slot(_))
    {
        node.vm_shape.capture = CaptureMode::Local;
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let own_shape = mem::replace(&mut node.vm_shape, restore::empty_node_shape(Box::new([])));
    NodeVmEmitState {
        own_shape,
        orig_vm_indices,
        whole_cap,
        pre_captured,
    }
}

/// Phase B: emit ONLY remaining `VmTail` instructions across `valid` in exact `edge_order.rs` order.
fn emit_valid_subtree_vm(
    builder: &mut super::super::types::VmBuilder,
    nodes: &mut [ShapeIr],
    node_idx: usize,
    valid: u64,
    can_capture_inline: Flag,
    acc: &mut ResumeBuildAcc,
) -> Result<(), DirectCompileError> {
    let Some(node) = nodes.get_mut(node_idx) else {
        return Ok(());
    };
    let NodeVmEmitState {
        mut own_shape,
        orig_vm_indices,
        whole_cap,
        pre_captured,
    } = take_node_for_vm_emit(node, valid, can_capture_inline);
    let own_edges = mem::take(&mut own_shape.edges);
    let ordered = restore::collect_ordered_node_edges(
        nodes,
        node_idx,
        valid,
        acc.stream_fields,
        own_edges,
        &orig_vm_indices,
    );
    let assigned_reg = acc.node_regs.get(node_idx).copied().unwrap_or(u8::MAX);
    let step = if node_idx == 0 {
        VmRootStep::Root
    } else {
        VmRootStep::Nested
    };
    if assigned_reg != u8::MAX {
        let reg = VmReg(assigned_reg);
        builder.emit_local_checks(&mut own_shape, reg);
        builder.emit_regex_checks(&mut own_shape, reg, step);
        builder.emit_fact_and_join_checks(&mut own_shape, reg)?;
    }
    let bound_slot = match own_shape.capture {
        CaptureMode::Project => SlotTarget::Slot(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => SlotTarget::Slot(slot),
        CaptureMode::Local => SlotTarget::Absent,
    };
    let has_cap_pattern = !matches!(own_shape.capture_pattern, CapturePattern::Whole);
    let first_cap_dep = first_cap_dep_pos(&ordered);
    let mut next_slots = Count(acc.slots.len());
    let mut emitted_cap = Flag::Lowered;
    let effective_anchor =
        if has_cap_pattern || own_shape.element != MatchElement::Node || step != VmRootStep::Root {
            SlotTarget::Absent
        } else if matches!(bound_slot, SlotTarget::Slot(_)) {
            bound_slot
        } else if pre_captured == Flag::Raised && node_idx == 0 {
            whole_cap
        } else {
            SlotTarget::Absent
        };
    for (pos, (_, item)) in ordered.into_iter().enumerate() {
        if pos == first_cap_dep && emitted_cap == Flag::Lowered && assigned_reg != u8::MAX {
            next_slots = builder.emit_shape_capture(
                &mut own_shape,
                VmReg(assigned_reg),
                bound_slot,
                next_slots,
            )?;
            emitted_cap = Flag::Raised;
        }
        match item {
            restore::MergedEdge::ValidField(cidx) => emit_valid_subtree_vm(
                builder,
                nodes,
                usize::from(cidx),
                valid,
                can_capture_inline,
                acc,
            )?,
            restore::MergedEdge::VmEdge(mut edge) => {
                let anchor = if emitted_cap == Flag::Raised {
                    effective_anchor
                } else {
                    SlotTarget::Absent
                };
                let out = VmEdgeEmitter(builder).emit_edge(
                    &mut edge,
                    EmitEdgeCtx {
                        anchor,
                        src: VmReg(assigned_reg),
                        next_reg: acc.next_reg,
                        export_caps: ExportCaps::Export,
                        slots_so_far: next_slots,
                    },
                )?;
                acc.next_reg = out.next_reg;
                next_slots = out.slots_so_far;
            }
        }
    }
    if emitted_cap == Flag::Lowered && assigned_reg != u8::MAX {
        let _final_slots = builder.emit_shape_capture(
            &mut own_shape,
            VmReg(assigned_reg),
            bound_slot,
            next_slots,
        )?;
    }
    Ok(())
}

/// Emit `VmTail` for `ir` under a fixed `valid` field bitmask.
fn try_compile_resume_tail(
    mut ir: NodeClauseIr,
    valid: u64,
    node_kinds: KindMask,
) -> Result<(VmProgram, ClauseLeafPlan), DirectCompileError> {
    let mut builder = vm::new_vm_builder(VmCompileConfig {
        track_anc_all: ir.track_anc_all,
        owner_dep_slots: ir.owner_dep_slots,
        node_kinds,
        live_slots: ir.live_slots,
    });
    let mut node_regs = vec![u8::MAX; ir.nodes.len()];
    if let Some(root_slot) = node_regs.first_mut() {
        *root_slot = 0;
    }
    let mut acc = ResumeBuildAcc {
        regs: vec![(0_u8, 0_u16)],
        slots: Vec::new(),
        ancs: Vec::new(),
        node_regs,
        next_reg: VmReg(1),
        has_stream_exists: Flag::Lowered,
        has_probe_exists: Flag::Lowered,
        stream_fields: 0,
    };
    reserve_resume_subtree(&ir.nodes, 0, valid, ir.can_capture_inline, &mut acc)?;
    emit_valid_subtree_vm(
        &mut builder,
        &mut ir.nodes,
        0,
        valid,
        ir.can_capture_inline,
        &mut acc,
    )?;
    let vm_prog = vm::finish_vm_builder(builder, ir.tuple_checks)?;
    let live_mask = restore::collect_live_in_regs(&vm_prog.ops);
    let live_regs: Vec<(u8, u16)> = acc
        .regs
        .into_iter()
        .filter(|&(reg, _)| (live_mask & (1_u32 << u32::from(reg))) != 0)
        .collect();
    let needs_resume = acc.stream_fields != 0
        || !acc.ancs.is_empty()
        || !acc.slots.is_empty()
        || live_regs.iter().any(|&(reg, node)| reg != 0 || node != 0);
    if !needs_resume {
        return Ok((
            vm_prog,
            ClauseLeafPlan::VmTail {
                is_node_only: Flag::Raised,
            },
        ));
    }
    let probe_once =
        if acc.has_probe_exists == Flag::Raised && acc.has_stream_exists == Flag::Lowered {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    let streams_child = if acc.stream_fields != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    Ok((
        vm_prog,
        ClauseLeafPlan::Resume(ResumePlanSpec {
            regs: live_regs.into_boxed_slice(),
            slots: acc.slots.into_boxed_slice(),
            ancs: acc.ancs.into_boxed_slice(),
            probe_once,
            streams_child,
            stream_fields: acc.stream_fields,
        }),
    ))
}

/// Compile one [`NodeClauseIr`] into `(VmProgram, ClauseLeafPlan)` using `always_fields`.
fn compile_node_clause_ir(
    ir: NodeClauseIr,
    always_fields: u64,
    node_kinds: KindMask,
) -> Result<(VmProgram, ClauseLeafPlan), DirectCompileError> {
    let mut valid = tables::prune_valid_fields(&ir, always_fields);
    while usize::try_from(valid.count_ones()).unwrap_or(usize::MAX) >= MAX_DAG_RESUME_NODES {
        let highest = 63_u32.saturating_sub(valid.leading_zeros());
        tables::clear_subtree_bits(&ir.nodes, usize::try_from(highest).unwrap_or(0), &mut valid);
    }
    if ir.can_capture_inline == Flag::Raised
        && ir.tuple_checks.is_empty()
        && tables::subtree_has_vm_work(&ir.nodes, 0, valid) == Flag::Lowered
    {
        let mut binds = Vec::new();
        if tables::collect_direct_captures(&ir.nodes, 0, valid, &mut binds) == Flag::Raised {
            let (_, stream_fields) = tables::collect_stream_fields(&ir.nodes, 0, valid);
            return Ok((
                VmProgram {
                    ops: Box::new([]),
                    joins: Box::new([]),
                    needles: Box::new([]),
                },
                ClauseLeafPlan::Direct {
                    binds: binds.into_boxed_slice(),
                    stream_fields,
                },
            ));
        }
    }
    while valid != 0
        && tables::estimate_resume_peak_regs(&ir.nodes, valid, ir.can_capture_inline) > MAX_VM_REGS
    {
        let highest = 63_u32.saturating_sub(valid.leading_zeros());
        tables::clear_subtree_bits(&ir.nodes, usize::try_from(highest).unwrap_or(0), &mut valid);
    }
    try_compile_resume_tail(ir, valid, node_kinds)
}

/// Intersect `consumed_fields` across all leaves reached by each clause.
fn compute_always_fields(
    clause_count: usize,
    leaf_bindings: &[super::super::types::LeafBindingRecord],
) -> Vec<u64> {
    let mut seen_leaf = vec![Flag::Lowered; clause_count];
    let mut always_fields = vec![0_u64; clause_count];
    for record in leaf_bindings {
        for entry in &record.entries {
            let idx = usize::from(entry.cid);
            if let (Some(seen), Some(mask)) = (seen_leaf.get_mut(idx), always_fields.get_mut(idx)) {
                if *seen == Flag::Lowered {
                    *seen = Flag::Raised;
                    *mask = entry.consumed_fields;
                } else {
                    *mask &= entry.consumed_fields;
                }
            }
        }
    }
    always_fields
}

/// Return `Flag::Raised` iff `plan` + `vm_ops` bind capture slot `0` strictly on root node `0`.
fn plan_binds_slot0_only_on_root(
    plan: &ClauseLeafPlan,
    vm_ops: &[crate::direct_match::concepts::vm_ir::ops::VmOp],
) -> Flag {
    use crate::direct_match::concepts::vm_ir::ops::VmOp;
    let mut saw_slot0 = Flag::Lowered;
    match plan {
        ClauseLeafPlan::Direct { binds, .. } => {
            for &(slot, node_idx) in binds {
                if slot == 0 {
                    if node_idx != 0 {
                        return Flag::Lowered;
                    }
                    saw_slot0 = Flag::Raised;
                }
            }
            return saw_slot0;
        }
        ClauseLeafPlan::Resume(spec) => {
            for &(slot, node_idx) in &spec.slots {
                if slot == 0 {
                    if node_idx != 0 {
                        return Flag::Lowered;
                    }
                    saw_slot0 = Flag::Raised;
                }
            }
        }
        ClauseLeafPlan::VmTail { .. } => {}
    }
    for op in vm_ops {
        if let VmOp::CaptureWhole { reg, slot } = op
            && slot.0 == 0
        {
            if *reg != 0 {
                return Flag::Lowered;
            }
            saw_slot0 = Flag::Raised;
        } else if let VmOp::CapturePattern {
            reg,
            slot: SlotTarget::Slot(slot),
            ..
        } = op
            && slot.0 == 0
        {
            if *reg != 0 {
                return Flag::Lowered;
            }
            saw_slot0 = Flag::Raised;
        } else {
            // Non-slot-0 operations do not bind finding identity slot 0.
        }
    }
    saw_slot0
}

/// Emit `VmTail` bytecode directly from [`ClauseIr`] and patch `DirectLeaf`/`ResumeLeaf` onto `built`.
pub(super) fn emit_vm_tails_and_patch_leaves(
    drafts: Vec<DraftClause>,
    clause_irs: Vec<ClauseIr>,
    built: &mut BuiltTries,
    fast_gates: &[ClauseFastGate],
    node_kinds: KindMask,
) -> Result<EmittedPackIr, DirectCompileError> {
    let clause_count = drafts.len();
    let always_fields = compute_always_fields(clause_count, &built.leaf_bindings);
    let mut clauses = Vec::with_capacity(clause_count);
    let mut leaf_plans: Vec<ClauseLeafPlan> = Vec::with_capacity(clause_count);
    for (idx, (mut draft, ir)) in drafts.into_iter().zip(clause_irs).enumerate() {
        match ir {
            ClauseIr::Node(node_ir) => {
                let root_needles = node_ir.root_needles.clone();
                let always = always_fields.get(idx).copied().unwrap_or(0);
                let (vm_prog, leaf_plan) = compile_node_clause_ir(*node_ir, always, node_kinds)?;
                draft.clause.vm = vm_prog;
                draft.clause.root_needles = root_needles;
                clauses.push(draft.clause);
                leaf_plans.push(leaf_plan);
            }
            ClauseIr::Passthrough {
                live_slots,
                tuple_checks,
                owner_dep_slots,
                track_anc_all,
                ..
            } => {
                let vm_prog = vm::compile_vm(
                    &mut draft.root,
                    VmCompileConfig {
                        track_anc_all,
                        owner_dep_slots,
                        node_kinds,
                        live_slots,
                    },
                    tuple_checks,
                )?;
                draft.clause.vm = vm_prog;
                draft.clause.root_needles = mem::take(&mut draft.root.required_needles);
                clauses.push(draft.clause);
                leaf_plans.push(ClauseLeafPlan::VmTail {
                    is_node_only: Flag::Lowered,
                });
            }
        }
    }

    let mut interner = tables::DagTableInterner::new();
    let mut stream_field_nodes: Vec<u32> = Vec::new();
    let mut leaf_overrides: Vec<(u16, LeafOverride)> = Vec::new();
    let mut counts = tables::LeafPatchCounts {
        direct: 0,
        resume: 0,
        matcher: 0,
    };
    let leaf_bindings = mem::take(&mut built.leaf_bindings);
    for record in &leaf_bindings {
        let Ok(arena_idx) = usize::try_from(record.leaf_id.0) else {
            continue;
        };
        let mut overrides = tables::build_leaf_overrides(
            &record.entries,
            &leaf_plans,
            &built.field_bindings,
            &mut interner,
            &mut stream_field_nodes,
            &mut counts,
        );
        if !overrides.is_empty()
            && let Some(node) = built.arena.get_mut(arena_idx)
        {
            tables::apply_leaf_overrides(node, fast_gates, &mut overrides, &mut leaf_overrides);
        }
    }
    for field_idx in stream_field_nodes {
        if let Ok(idx) = usize::try_from(field_idx)
            && let Some(TrieNode::Field {
                stream_children, ..
            }) = built.arena.get_mut(idx)
        {
            *stream_children = Flag::Raised;
        }
    }

    let slot0_only_on_root: Box<[Flag]> = leaf_plans
        .iter()
        .zip(&clauses)
        .map(|(plan, clause)| plan_binds_slot0_only_on_root(plan, &clause.vm.ops))
        .collect::<Vec<_>>()
        .into_boxed_slice();

    Ok(EmittedPackIr {
        clauses,
        direct_plans: interner.direct_plans.into_boxed_slice(),
        resume_specs: interner.resume_specs.into_boxed_slice(),
        leaf_overrides: leaf_overrides.into_boxed_slice(),
        slot0_only_on_root,
        coverage: DagCoverageSummary {
            direct_leaf_entries: Count(counts.direct),
            resume_leaf_entries: Count(counts.resume),
            matcher_leaf_entries: Count(counts.matcher),
            unfused_dag_required: Box::new([]),
        },
    })
}
