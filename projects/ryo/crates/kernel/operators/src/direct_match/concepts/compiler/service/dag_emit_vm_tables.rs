//! Topological IR tree analysis, prefix-tree pruning, and single-clause `VmTail` compilation.

use super::{dag_emit_vm_restore, vm};
use crate::direct_match::concepts::compiler_dag_ir::constants::MAX_IR_NODES;
use crate::direct_match::concepts::compiler_dag_ir::schema::{NodeClauseIr, ShapeIr};
use crate::direct_match::concepts::compiler_dag_ir::types::{FieldNodeMask, IrNodeIdx};
use crate::direct_match::concepts::compiler_shape::types::{ClauseU16, ExportCaps};
use crate::direct_match::concepts::compiler_vm::constants::NO_VM_REG;
use crate::direct_match::concepts::compiler_vm::schema::{
    ClauseLeafPlan, CompiledNodeClause, EmitEdgeCtx, IrTreeSummary, LeafOverrideEntry,
    LeafPatchAcc, LiveSlots, MergedEdge, PreparedLeafPatch, RegNodeBind, ReserveStep,
    ResumeBuildAcc, ResumePlanSpec, ResumeVmEmitState, ShapeDepthWork, SlotNodeBind,
    TupleCheckBatch, VmCompileConfig,
};
use crate::direct_match::concepts::compiler_vm::types::{CaptureSlotU16, PeakRegCount, VmReg};
use crate::direct_match::concepts::program_ir::constants::{MAX_VM_REGS, MAX_VM_SLOTS};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, ClauseFastGate, SlotTarget,
};
use crate::direct_match::concepts::vm_ops::schema::VmProgram;
use crate::direct_match::concepts::vm_trie::schema::{ClauseSet, MAX_DAG_RESUME_NODES};
use crate::direct_match::errors::DirectCompileError;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::CaptureMode;
use std::{iter, mem};

/// Compute O(N + E) bottom-up topological summary over `nodes` (`parent_idx < child_idx` invariant).
pub(super) fn summarize_ir_tree(nodes: &[ShapeIr], valid: FieldNodeMask) -> IrTreeSummary {
    let mut local_work = 0_u64;
    let mut subtree_work = 0_u64;
    let mut subtree_cap = 0_u64;
    let mut stream_any = 0_u64;
    let mut stream_fields = 0_u64;
    let mut descendants = [FieldNodeMask(0); MAX_IR_NODES];
    for (idx, node) in nodes.iter().enumerate() {
        if idx >= MAX_IR_NODES {
            break;
        }
        let bit = 1_u64 << idx;
        let is_valid = idx == 0 || (valid.0 & bit) != 0;
        if let Some(slot) = descendants.get_mut(idx) {
            *slot = FieldNodeMask(bit);
        }
        if node.has_local_vm_work == Flag::Raised {
            subtree_work |= bit;
            if is_valid {
                local_work |= bit;
            }
        }
        if !matches!(node.whole_capture, SlotTarget::Absent) {
            subtree_cap |= bit;
        }
    }
    for (idx, edge) in nodes
        .iter()
        .enumerate()
        .rev()
        .flat_map(|(i, n)| n.dag_fields.iter().map(move |e| (i, e)))
    {
        if idx >= MAX_IR_NODES {
            continue;
        }
        let pbit = 1_u64 << idx;
        let cidx = usize::from(edge.child_idx.0);
        if cidx >= MAX_IR_NODES {
            continue;
        }
        let cbit = 1_u64 << cidx;
        let parent_valid = idx == 0 || (valid.0 & pbit) != 0;
        if (valid.0 & cbit) == 0 {
            subtree_work |= pbit;
            if parent_valid {
                local_work |= pbit;
            }
        } else {
            let child_desc = match descendants.get(cidx) {
                Some(&mask) => mask.0,
                None => 0,
            };
            if let Some(slot) = descendants.get_mut(idx) {
                slot.0 |= child_desc;
            }
            if (subtree_work & cbit) != 0 {
                subtree_work |= pbit;
            }
            if (subtree_cap & cbit) != 0 {
                subtree_cap |= pbit;
            }
            if parent_valid && (edge.exec == AxisExec::StreamExists || (stream_any & cbit) != 0) {
                stream_any |= pbit;
                stream_fields |= cbit;
            }
        }
    }
    IrTreeSummary {
        local_work_mask: FieldNodeMask(local_work),
        subtree_work_mask: FieldNodeMask(subtree_work),
        subtree_cap_mask: FieldNodeMask(subtree_cap),
        stream_fields_mask: FieldNodeMask(stream_fields),
        descendants,
    }
}

/// Clear `node_idx` and all its descendant `dag_fields` bits from `mask` in one topological pass.
pub(super) fn clear_subtree_bits(
    nodes: &[ShapeIr],
    node_idx: IrNodeIdx,
    mask: FieldNodeMask,
) -> FieldNodeMask {
    let root_idx = usize::from(node_idx.0);
    let mut cleared = if root_idx < MAX_IR_NODES {
        1_u64 << root_idx
    } else {
        0_u64
    };
    for (idx, edge) in nodes
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.dag_fields.iter().map(move |e| (i, e)))
    {
        if idx < MAX_IR_NODES && (cleared & (1_u64 << idx)) != 0 {
            cleared |= 1_u64 << edge.child_idx.0;
        }
    }
    FieldNodeMask(mask.0 & !cleared)
}

/// Run one fixed-point pruning step for `track_anc` scoping under `valid`.
fn prune_one_track_anc_step(
    nodes: &[ShapeIr],
    valid: FieldNodeMask,
    tuple_checks_count: Count,
) -> FieldNodeMask {
    let summary = summarize_ir_tree(nodes, valid);
    let has_tuple_checks = tuple_checks_count.0 > 0;
    let mut next_valid = valid.0;
    for (idx, edge) in nodes
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.dag_fields.iter().map(move |e| (i, e)))
    {
        if idx >= MAX_IR_NODES || (idx != 0 && (next_valid & (1_u64 << idx)) == 0) {
            continue;
        }
        let cidx = usize::from(edge.child_idx.0);
        if cidx >= MAX_IR_NODES
            || (next_valid & (1_u64 << cidx)) == 0
            || edge.track_anc == Flag::Lowered
        {
            continue;
        }
        if (summary.subtree_work_mask.0 & (1_u64 << cidx)) == 0 {
            continue;
        }
        let child_desc = match summary.descendants.get(cidx) {
            Some(&mask) => mask.0,
            None => 0,
        };
        let work_outside = has_tuple_checks || (summary.local_work_mask.0 & !child_desc) != 0;
        if work_outside {
            next_valid &= !child_desc;
            break;
        }
    }
    FieldNodeMask(next_valid)
}

/// Prune `always_fields` to a sound prefix tree respecting parent closure and `track_anc` scoping.
pub(super) fn prune_valid_fields(ir: &NodeClauseIr, always_fields: FieldNodeMask) -> FieldNodeMask {
    let nodes = ir.nodes.as_ref();
    let mut valid = always_fields.0;
    for (idx, edge) in nodes
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.dag_fields.iter().map(move |e| (i, e)))
    {
        if idx != 0 && idx < MAX_IR_NODES && (valid & (1_u64 << idx)) == 0 {
            valid &= !(1_u64 << edge.child_idx.0);
        }
    }
    let mut cur = FieldNodeMask(valid);
    let tuple_count = Count(ir.tuple_checks.len());
    loop {
        let next = prune_one_track_anc_step(nodes, cur, tuple_count);
        if next == cur {
            return cur;
        }
        cur = next;
    }
}

/// Collect whole-node capture bindings across `nodes[0]` and `valid` field nodes in topological order.
fn collect_direct_captures(
    nodes: &[ShapeIr],
    valid: FieldNodeMask,
) -> Result<Vec<SlotNodeBind>, DirectCompileError> {
    let mut out = Vec::with_capacity(nodes.len());
    for (idx, node) in nodes.iter().enumerate() {
        let active = idx == 0 || (idx < MAX_IR_NODES && (valid.0 & (1_u64 << idx)) != 0);
        if !active {
            continue;
        }
        if let SlotTarget::Slot(slot) = node.whole_capture {
            let slot_u16 = match u16::try_from(slot.0) {
                Ok(val) => CaptureSlotU16(val),
                Err(..) => return Err(DirectCompileError::InvalidCapture),
            };
            let node_u16 = match u16::try_from(idx) {
                Ok(val) => IrNodeIdx(val),
                Err(..) => return Err(DirectCompileError::InvalidCapture),
            };
            out.push(SlotNodeBind {
                slot: slot_u16,
                node_idx: node_u16,
            });
        }
    }
    Ok(out)
}

/// Compute per-node maximum `vm_shape` edge nesting depths using a single flat worklist.
fn compute_vm_shape_depths(nodes: &[ShapeIr]) -> [Count; MAX_IR_NODES] {
    let mut depths = [Count(0); MAX_IR_NODES];
    let mut stack: Vec<ShapeDepthWork<'_>> = Vec::with_capacity(nodes.len() * 2);
    for (idx, node) in nodes.iter().enumerate() {
        if idx >= MAX_IR_NODES {
            break;
        }
        if !node.vm_shape.edges.is_empty()
            && let Ok(idx_u16) = u16::try_from(idx)
        {
            stack.push(ShapeDepthWork {
                node_idx: IrNodeIdx(idx_u16),
                edges: &node.vm_shape.edges,
                depth: Count(1),
            });
        }
    }
    while let Some(item) = stack.pop() {
        let Some((edge, rest)) = item.edges.split_first() else {
            continue;
        };
        if !rest.is_empty() {
            stack.push(ShapeDepthWork {
                node_idx: item.node_idx,
                edges: rest,
                depth: item.depth,
            });
        }
        let idx = usize::from(item.node_idx.0);
        if let Some(slot) = depths.get_mut(idx)
            && item.depth.0 > slot.0
        {
            *slot = item.depth;
        }
        if !edge.target.edges.is_empty() {
            stack.push(ShapeDepthWork {
                node_idx: item.node_idx,
                edges: &edge.target.edges,
                depth: Count(item.depth.0 + 1),
            });
        }
    }
    depths
}

/// Return `Flag::Raised` iff `node` at `node_idx` needs a dedicated pre-seeded VM register.
fn node_needs_vm_register(
    node: &ShapeIr,
    node_idx: IrNodeIdx,
    local_work_mask: FieldNodeMask,
    valid: FieldNodeMask,
    inline_cap_enabled: Count,
) -> Flag {
    if usize::from(node_idx.0) < MAX_IR_NODES && (local_work_mask.0 & (1_u64 << node_idx.0)) != 0 {
        return Flag::Raised;
    }
    let pre_captured = valid.0 != 0
        && inline_cap_enabled.0 != 0
        && matches!(node.whole_capture, SlotTarget::Slot(_));
    if !pre_captured && !matches!(node.vm_shape.capture, CaptureMode::Local) {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Conservatively estimate maximum simultaneous VM registers (`reserved + edge nesting`) for `valid`.
pub(super) fn estimate_resume_peak_regs(
    nodes: &[ShapeIr],
    shape_depths: &[Count; MAX_IR_NODES],
    valid: FieldNodeMask,
    inline_cap_enabled: Count,
) -> PeakRegCount {
    let summary = summarize_ir_tree(nodes, valid);
    let mut unconsumed_depth = [0_usize; MAX_IR_NODES];
    let mut reachable = 1_u64;
    for (idx, edge) in nodes
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.dag_fields.iter().map(move |e| (i, e)))
    {
        if idx >= MAX_IR_NODES || (reachable & (1_u64 << idx)) == 0 {
            continue;
        }
        let cidx = usize::from(edge.child_idx.0);
        if cidx >= MAX_IR_NODES {
            continue;
        }
        let cbit = 1_u64 << cidx;
        if (valid.0 & cbit) != 0 {
            let child_active = (summary.subtree_work_mask.0 & cbit) != 0
                || (summary.subtree_cap_mask.0 & cbit) != 0;
            if child_active {
                reachable |= cbit;
                if let Some(slot) = unconsumed_depth.get_mut(cidx) {
                    *slot = 0;
                }
            }
        } else {
            reachable |= cbit;
            let parent_depth = match unconsumed_depth.get(idx) {
                Some(&val) => val,
                None => 0,
            };
            if let Some(slot) = unconsumed_depth.get_mut(cidx) {
                *slot = parent_depth + 1;
            }
        }
    }
    let mut reserved = 1_usize;
    let mut max_extra = 0_usize;
    for (idx, node) in nodes.iter().enumerate() {
        if idx >= MAX_IR_NODES || (reachable & (1_u64 << idx)) == 0 {
            continue;
        }
        let is_valid_child = idx != 0 && (valid.0 & (1_u64 << idx)) != 0;
        let idx_u16 = match u16::try_from(idx) {
            Ok(val) => IrNodeIdx(val),
            Err(..) => continue,
        };
        if is_valid_child
            && node_needs_vm_register(
                node,
                idx_u16,
                summary.local_work_mask,
                valid,
                inline_cap_enabled,
            ) == Flag::Raised
        {
            reserved += 1;
        }
        let u_depth = match unconsumed_depth.get(idx) {
            Some(&val) => val,
            None => 0,
        };
        let s_depth = match shape_depths.get(idx) {
            Some(&val) => val.0,
            None => 0,
        };
        let total_here = u_depth + s_depth;
        if total_here > max_extra {
            max_extra = total_here;
        }
    }
    PeakRegCount(reserved + max_extra)
}

/// Phase A (iterative preorder): pre-assign dedicated VM registers (`0..=K`), inline captures, and `ancs`
/// across the `valid` tree BEFORE emitting any `VmOp`.
pub(super) fn reserve_resume_subtree(
    nodes: &[ShapeIr],
    valid: FieldNodeMask,
    inline_cap_enabled: Count,
    acc: &mut ResumeBuildAcc,
) -> Result<(), DirectCompileError> {
    let summary = summarize_ir_tree(nodes, valid);
    let mut stack = vec![ReserveStep::Node(IrNodeIdx(0))];
    while let Some(step) = stack.pop() {
        match step {
            ReserveStep::Node(node_idx) => {
                let idx = usize::from(node_idx.0);
                let Some(node) = nodes.get(idx) else {
                    continue;
                };
                if valid.0 != 0
                    && inline_cap_enabled.0 != 0
                    && let SlotTarget::Slot(slot) = node.whole_capture
                    && let Ok(slot_u16) = u16::try_from(slot.0)
                {
                    acc.slots.push(SlotNodeBind {
                        slot: CaptureSlotU16(slot_u16),
                        node_idx,
                    });
                }
                if !node.dag_fields.is_empty() {
                    stack.push(ReserveStep::Edge {
                        parent_idx: node_idx,
                        edge_pos: Count(0),
                    });
                }
            }
            ReserveStep::Edge {
                parent_idx,
                edge_pos,
            } => {
                let p_idx = usize::from(parent_idx.0);
                let Some(parent) = nodes.get(p_idx) else {
                    continue;
                };
                let Some(edge) = parent.dag_fields.get(edge_pos.0) else {
                    continue;
                };
                if edge_pos.0 + 1 < parent.dag_fields.len() {
                    stack.push(ReserveStep::Edge {
                        parent_idx,
                        edge_pos: Count(edge_pos.0 + 1),
                    });
                }
                let cidx = usize::from(edge.child_idx.0);
                if cidx >= MAX_IR_NODES || (valid.0 & (1_u64 << cidx)) == 0 {
                    continue;
                }
                let cbit = 1_u64 << cidx;
                let child_has_work = (summary.subtree_work_mask.0 & cbit) != 0;
                let child_has_cap = (summary.subtree_cap_mask.0 & cbit) != 0;
                if !child_has_work && !child_has_cap {
                    continue;
                }
                if edge.exec == AxisExec::StreamExists {
                    acc.has_stream_exists = Flag::Raised;
                } else {
                    acc.has_probe_exists = Flag::Raised;
                }
                acc.stream_fields.0 |= cbit;
                if let Some(child_node) = nodes.get(cidx)
                    && node_needs_vm_register(
                        child_node,
                        edge.child_idx,
                        summary.local_work_mask,
                        valid,
                        inline_cap_enabled,
                    ) == Flag::Raised
                {
                    let child_reg = acc.next_reg;
                    if usize::from(child_reg.0) >= MAX_VM_REGS {
                        return Err(DirectCompileError::InvalidCapture);
                    }
                    acc.next_reg = VmReg(child_reg.0 + 1);
                    if let Some(slot) = acc.node_regs.get_mut(cidx) {
                        *slot = child_reg;
                    }
                    acc.regs.push(RegNodeBind {
                        reg: child_reg,
                        node_idx: edge.child_idx,
                    });
                }
                if child_has_work && edge.track_anc == Flag::Raised {
                    acc.ancs.push(parent_idx);
                }
                stack.push(ReserveStep::Node(edge.child_idx));
            }
        }
    }
    Ok(())
}

/// Phase B (iterative): emit ONLY remaining `VmTail` instructions across `valid` in exact `edge_order.rs` order.
pub(super) fn emit_valid_subtree_vm(
    state: &mut ResumeVmEmitState,
) -> Result<(), DirectCompileError> {
    let root_frame = dag_emit_vm_restore::open_subtree_emit_frame(state, IrNodeIdx(0))?;
    let mut stack = vec![root_frame];
    while let Some(top) = stack.last_mut() {
        if let Some(ordered_item) = top.remaining.pop() {
            let pos = top.next_pos;
            top.next_pos.0 += 1;
            if pos == top.first_cap_dep
                && top.emitted_cap == Flag::Lowered
                && top.assigned_reg != NO_VM_REG
            {
                let cap_pattern =
                    mem::replace(&mut top.own_shape.capture_pattern, CapturePattern::Whole);
                top.next_slots = vm::emit_shape_capture(
                    &mut state.builder,
                    cap_pattern,
                    top.assigned_reg,
                    top.bound_slot,
                    top.next_slots,
                )?;
                top.emitted_cap = Flag::Raised;
            }
            match ordered_item.edge {
                MergedEdge::ValidField(cidx) => {
                    let child_frame = dag_emit_vm_restore::open_subtree_emit_frame(state, cidx)?;
                    stack.push(child_frame);
                }
                MergedEdge::VmEdge(edge) => {
                    let anchor = if top.emitted_cap == Flag::Raised {
                        top.effective_anchor
                    } else {
                        SlotTarget::Absent
                    };
                    let out = vm::emit_edge(
                        &mut state.builder,
                        *edge,
                        EmitEdgeCtx {
                            anchor,
                            src: top.assigned_reg,
                            next_reg: state.acc.next_reg,
                            export_caps: ExportCaps::Export,
                            slots_so_far: top.next_slots,
                        },
                    )?;
                    state.acc.next_reg = out.next_reg;
                    top.next_slots = out.slots_so_far;
                }
            }
            continue;
        }
        let Some(mut finished) = stack.pop() else {
            break;
        };
        if finished.emitted_cap == Flag::Lowered && finished.assigned_reg != NO_VM_REG {
            let cap_pattern = mem::replace(
                &mut finished.own_shape.capture_pattern,
                CapturePattern::Whole,
            );
            let final_slots = vm::emit_shape_capture(
                &mut state.builder,
                cap_pattern,
                finished.assigned_reg,
                finished.bound_slot,
                finished.next_slots,
            )?;
            debug_assert!(final_slots.0 <= MAX_VM_SLOTS);
        }
    }
    Ok(())
}

/// Emit `VmTail` for `ir` under a fixed `valid` field bitmask.
fn try_compile_resume_tail(
    ir: NodeClauseIr,
    valid: FieldNodeMask,
    node_kinds: KindMask,
) -> Result<CompiledNodeClause, DirectCompileError> {
    let builder = vm::new_vm_builder(VmCompileConfig {
        track_anc_all: ir.track_anc_all,
        owner_dep_slots: ir.owner_dep_slots,
        node_kinds,
        live_slots: LiveSlots::Active(ir.live_slots),
    });
    let mut node_regs = vec![NO_VM_REG; ir.nodes.len()];
    if let Some(root_slot) = node_regs.first_mut() {
        *root_slot = VmReg(0);
    }
    let mut acc = ResumeBuildAcc {
        regs: vec![RegNodeBind {
            reg: VmReg(0),
            node_idx: IrNodeIdx(0),
        }],
        slots: Vec::new(),
        ancs: Vec::new(),
        node_regs,
        next_reg: VmReg(1),
        has_stream_exists: Flag::Lowered,
        has_probe_exists: Flag::Lowered,
        stream_fields: FieldNodeMask(0),
    };
    let inline_cap_enabled = Count(usize::from(ir.can_capture_inline == Flag::Raised));
    reserve_resume_subtree(&ir.nodes, valid, inline_cap_enabled, &mut acc)?;
    let mut emit_state = ResumeVmEmitState {
        builder,
        nodes: ir.nodes,
        valid,
        can_capture_inline: ir.can_capture_inline,
        acc,
    };
    emit_valid_subtree_vm(&mut emit_state)?;
    let vm_prog =
        vm::finish_vm_builder(emit_state.builder, TupleCheckBatch::Checks(ir.tuple_checks))?;
    let live_mask = dag_emit_vm_restore::collect_live_in_regs(&vm_prog.ops);
    let live_regs: Vec<RegNodeBind> = emit_state
        .acc
        .regs
        .into_iter()
        .filter(|bind| (live_mask.0 & (1_u32 << u32::from(bind.reg.0))) != 0)
        .collect();
    let needs_resume = emit_state.acc.stream_fields.0 != 0
        || !emit_state.acc.ancs.is_empty()
        || !emit_state.acc.slots.is_empty()
        || live_regs
            .iter()
            .any(|bind| bind.reg.0 != 0 || bind.node_idx.0 != 0);
    if !needs_resume {
        return Ok(CompiledNodeClause {
            vm: vm_prog,
            plan: ClauseLeafPlan::VmTail,
        });
    }
    let probe_once = if emit_state.acc.has_probe_exists == Flag::Raised
        && emit_state.acc.has_stream_exists == Flag::Lowered
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let streams_child = if emit_state.acc.stream_fields.0 != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    Ok(CompiledNodeClause {
        vm: vm_prog,
        plan: ClauseLeafPlan::Resume(ResumePlanSpec {
            regs: live_regs.into_boxed_slice(),
            slots: emit_state.acc.slots.into_boxed_slice(),
            ancs: emit_state.acc.ancs.into_boxed_slice(),
            probe_once,
            streams_child,
            stream_fields: emit_state.acc.stream_fields,
        }),
    })
}

/// Extract the highest set bit ordinal (`0..64`) from a non-zero `FieldNodeMask`.
fn highest_set_field_node(mask: FieldNodeMask) -> IrNodeIdx {
    let highest = 63_u32.saturating_sub(mask.0.leading_zeros());
    match u16::try_from(highest) {
        Ok(val) => IrNodeIdx(val),
        Err(..) => IrNodeIdx(0),
    }
}

/// Return `Flag::Raised` iff `mask` has at least `MAX_DAG_RESUME_NODES` set bits.
fn exceeds_resume_node_limit(mask: FieldNodeMask) -> Flag {
    match usize::try_from(mask.0.count_ones()) {
        Ok(count) if count < MAX_DAG_RESUME_NODES => Flag::Lowered,
        Ok(_) | Err(..) => Flag::Raised,
    }
}

/// Compile one [`NodeClauseIr`] into [`CompiledNodeClause`] using `always_fields`.
pub(super) fn compile_node_clause_ir(
    ir: NodeClauseIr,
    always_fields: FieldNodeMask,
    node_kinds: KindMask,
) -> Result<CompiledNodeClause, DirectCompileError> {
    let mut valid = prune_valid_fields(&ir, always_fields);
    while exceeds_resume_node_limit(valid) == Flag::Raised {
        let highest = highest_set_field_node(valid);
        valid = clear_subtree_bits(&ir.nodes, highest, valid);
    }
    let summary = summarize_ir_tree(&ir.nodes, valid);
    if ir.can_capture_inline == Flag::Raised
        && ir.tuple_checks.is_empty()
        && (summary.subtree_work_mask.0 & 1_u64) == 0
        && let Ok(binds) = collect_direct_captures(&ir.nodes, valid)
    {
        return Ok(CompiledNodeClause {
            vm: VmProgram {
                ops: Box::new([]),
                joins: Box::new([]),
                needles: Box::new([]),
            },
            plan: ClauseLeafPlan::Direct {
                binds: binds.into_boxed_slice(),
                stream_fields: summary.stream_fields_mask,
            },
        });
    }
    let shape_depths = compute_vm_shape_depths(&ir.nodes);
    let inline_cap_enabled = Count(usize::from(ir.can_capture_inline == Flag::Raised));
    while valid.0 != 0
        && estimate_resume_peak_regs(&ir.nodes, &shape_depths, valid, inline_cap_enabled).0
            > MAX_VM_REGS
    {
        let highest = highest_set_field_node(valid);
        valid = clear_subtree_bits(&ir.nodes, highest, valid);
    }
    try_compile_resume_tail(ir, valid, node_kinds)
}

/// Return `Flag::Raised` iff `cid` is present in `clauses`.
pub(super) fn clause_set_contains(clauses: &ClauseSet, cid: ClauseU16) -> Flag {
    let word = cid.0 >> 6_u16;
    let bit = 1_u64 << (cid.0 & 63_u16);
    if clauses.word0 == word && (clauses.mask0 & bit) != 0 {
        return Flag::Raised;
    }
    for &(extra_word, extra_mask) in &clauses.extra {
        if extra_word == word && (extra_mask & bit) != 0 {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Validate that every clause in `clauses` has a `fast_gates` entry and every override belongs to `clauses` without duplicates.
pub(super) fn validate_multi_leaf_overrides(
    clauses: &ClauseSet,
    fast_gates: &[ClauseFastGate],
    overrides: &[LeafOverrideEntry],
) -> Result<(), DirectCompileError> {
    for (word, mask) in
        iter::once((clauses.word0, clauses.mask0)).chain(clauses.extra.iter().copied())
    {
        if mask == 0 {
            continue;
        }
        let Ok(highest_bit) = usize::try_from(63_u32 - mask.leading_zeros()) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let max_cid = (usize::from(word) << 6_u32) | highest_bit;
        if fast_gates.get(max_cid).is_none() {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    let mut prev_cid = ClauseU16(0);
    let mut has_prev = Flag::Lowered;
    for entry in overrides {
        if has_prev == Flag::Raised && entry.cid.0 <= prev_cid.0 {
            return Err(DirectCompileError::InvalidCapture);
        }
        if clause_set_contains(clauses, entry.cid) == Flag::Lowered {
            return Err(DirectCompileError::InvalidCapture);
        }
        prev_cid = entry.cid;
        has_prev = Flag::Raised;
    }
    Ok(())
}

/// Append validated, sorted `acc.current_overrides` onto `acc.leaf_overrides` for a multi-clause `TrieNode::Leaf`.
pub(super) fn commit_multi_leaf_overrides(
    clauses: &ClauseSet,
    fast_gates: &[ClauseFastGate],
    acc: &mut LeafPatchAcc,
) -> Result<PreparedLeafPatch, DirectCompileError> {
    acc.current_overrides
        .sort_unstable_by_key(|entry| entry.cid);
    validate_multi_leaf_overrides(clauses, fast_gates, &acc.current_overrides)?;
    let Ok(start) = u32::try_from(acc.leaf_overrides.len()) else {
        return Err(DirectCompileError::VmCapacityExceeded);
    };
    let Ok(len) = u16::try_from(acc.current_overrides.len()) else {
        return Err(DirectCompileError::VmCapacityExceeded);
    };
    acc.leaf_overrides.extend_from_slice(&acc.current_overrides);
    Ok(PreparedLeafPatch::Multi { start, len })
}
