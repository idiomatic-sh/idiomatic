//! Flat register bytecode VM compiler lowering `CompiledShape` / `VmTail` into compact `VmProgram`.

use super::{classify, vm_analysis, vm_edge};
use crate::direct_match::concepts::compiler_shape::types::ExportCaps;
use crate::direct_match::concepts::compiler_vm::constants::VM_INIT_CAP;
use crate::direct_match::concepts::compiler_vm::schema::{
    EmitEdgeCtx, EmitEdgeOut, EmitShapeCtx, OpenedEdgeSlot, VmBuilder, VmCompileConfig, VmEmitFrame,
};
use crate::direct_match::concepts::compiler_vm::types::{VmReg, VmRootStep};
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, LineExact, OpSpellingFilter, SlotTarget,
};
use crate::direct_match::concepts::vm_ops::schema::{VmOp, VmProgram, VmTupleSetCheck};
use crate::direct_match::errors::DirectCompileError;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement};
use std::mem;

/// Resolve the capture slot in the context of this shape and its parent.
fn bound_slot(ctx: EmitShapeCtx, shape: &CompiledShape) -> SlotTarget {
    if ctx.export_caps == ExportCaps::Export {
        match shape.capture {
            CaptureMode::Project => SlotTarget::Slot(Count(0)),
            CaptureMode::Operand(slot_idx) | CaptureMode::KeyOnly(slot_idx) => {
                SlotTarget::Slot(slot_idx)
            }
            CaptureMode::Local => SlotTarget::Absent,
        }
    } else {
        SlotTarget::Absent
    }
}

/// Construct an empty placeholder `CompiledShape` for ownership swaps.
fn empty_placeholder_shape() -> CompiledShape {
    CompiledShape {
        element: MatchElement::Node,
        kinds: Box::new([]),
        kind_mask: TokenSelection::All,
        tags: Box::new([]),
        op_spellings: OpSpellingFilter::Any,
        exclude_op_spellings: Box::new([]),
        source_one_of: Box::new([]),
        exclude_source_one_of: Box::new([]),
        field_index_tests: Box::new([]),
        fact_tests: Box::new([]),
        fact_or_tests: Box::new([]),
        join_tests: Box::new([]),
        matches: Box::new([]),
        excludes: Box::new([]),
        required_needles: Box::new([]),
        line_head: Flag::Lowered,
        line_exact: LineExact::Any,
        capture: CaptureMode::Local,
        capture_pattern: CapturePattern::Whole,
        edges: Box::new([]),
        has_captures: Flag::Lowered,
        uses_index: Flag::Lowered,
        requires_after: Flag::Lowered,
        requires_before: Flag::Lowered,
        needs_parent: Flag::Lowered,
    }
}

/// Emits local checks, regex checks, fact checks, and join checks for `shape`, returning `shape`.
pub(super) fn emit_shape_checks(
    builder: &mut VmBuilder,
    shape: CompiledShape,
    reg: VmReg,
    step: VmRootStep,
) -> Result<CompiledShape, DirectCompileError> {
    let shape = vm_analysis::emit_local_checks(builder, shape, reg);
    let shape = vm_analysis::emit_regex_checks(builder, shape, reg, step);
    vm_analysis::emit_fact_and_join_checks(builder, shape, reg)
}

/// Emits `CaptureWhole` / `CapturePattern` for `cap_pattern` if bound, returning updated `slots_so_far`.
pub(super) fn emit_shape_capture(
    builder: &mut VmBuilder,
    cap_pattern: CapturePattern,
    reg: VmReg,
    bound_slot: SlotTarget,
    slots_so_far: Count,
) -> Result<Count, DirectCompileError> {
    vm_edge::emit_shape_capture(builder, cap_pattern, reg, bound_slot, slots_so_far)
}

/// Emit local/regex/fact checks for `shape` and build an iterative [`VmEmitFrame`] for its edges.
pub(super) fn open_shape_frame(
    builder: &mut VmBuilder,
    shape: CompiledShape,
    ctx: EmitShapeCtx,
    opened: OpenedEdgeSlot,
) -> Result<VmEmitFrame, DirectCompileError> {
    if usize::from(ctx.reg.0) >= MAX_VM_REGS {
        return Err(DirectCompileError::InvalidCapture);
    }
    let mut shape = emit_shape_checks(builder, shape, ctx.reg, ctx.step)?;

    let slot = bound_slot(ctx, &shape);
    let has_cap_pattern = !matches!(shape.capture_pattern, CapturePattern::Whole);
    let mut first_cap_dep = shape.edges.len();
    for (idx, edge) in shape.edges.iter().enumerate() {
        if !matches!(edge.key, EdgeKey::Unkeyed)
            || edge.row_independent == Flag::Lowered
            || (classify::bind_seal(edge.seal) == Flag::Raised
                && edge.target.has_captures == Flag::Raised)
        {
            first_cap_dep = idx;
            break;
        }
    }

    let mut remaining_edges = mem::take(&mut shape.edges).into_vec();
    remaining_edges.reverse();

    let effective_anchor = if matches!(slot, SlotTarget::Slot(_)) {
        slot
    } else {
        ctx.prebound_anchor
    };
    let post_anchor =
        if has_cap_pattern || shape.element != MatchElement::Node || ctx.step != VmRootStep::Root {
            SlotTarget::Absent
        } else {
            effective_anchor
        };
    Ok(VmEmitFrame {
        remaining_edges,
        first_cap_dep: Count(first_cap_dep),
        next_pos: Count(0),
        cap_shape: shape,
        cap_emitted: Flag::Lowered,
        bound_slot: slot,
        post_anchor,
        ctx,
        next_reg: ctx.next_reg,
        next_slots: ctx.slots_so_far,
        opened,
    })
}

/// Iteratively emits `shape` and all nested edges into `builder`, returning updated `next_reg`.
pub(super) fn emit_shape(
    builder: &mut VmBuilder,
    shape: CompiledShape,
    ctx: EmitShapeCtx,
) -> Result<VmReg, DirectCompileError> {
    let root_frame = open_shape_frame(builder, shape, ctx, OpenedEdgeSlot::Root)?;
    let mut stack = vec![root_frame];
    while let Some(top) = stack.last_mut() {
        if let Some(edge) = top.remaining_edges.pop() {
            let pos = top.next_pos;
            top.next_pos.0 += 1;
            if pos == top.first_cap_dep && top.cap_emitted == Flag::Lowered {
                let cap_pattern =
                    mem::replace(&mut top.cap_shape.capture_pattern, CapturePattern::Whole);
                top.next_slots = vm_edge::emit_shape_capture(
                    builder,
                    cap_pattern,
                    top.ctx.reg,
                    top.bound_slot,
                    top.next_slots,
                )?;
                top.cap_emitted = Flag::Raised;
            }
            let anchor = if top.cap_emitted == Flag::Raised {
                top.post_anchor
            } else {
                SlotTarget::Absent
            };
            let edge_ctx = EmitEdgeCtx {
                anchor,
                src: top.ctx.reg,
                next_reg: top.next_reg,
                export_caps: top.ctx.export_caps,
                slots_so_far: top.next_slots,
            };
            let opened = vm_edge::open_edge(builder, &edge, edge_ctx)?;
            let mut edge = edge;
            let target_shape = mem::replace(&mut edge.target, empty_placeholder_shape());
            let child_frame = open_shape_frame(
                builder,
                target_shape,
                opened.child_ctx,
                OpenedEdgeSlot::Edge(opened),
            )?;
            stack.push(child_frame);
            continue;
        }
        let Some(mut finished) = stack.pop() else {
            break;
        };
        if finished.cap_emitted == Flag::Lowered {
            let cap_pattern = mem::replace(
                &mut finished.cap_shape.capture_pattern,
                CapturePattern::Whole,
            );
            finished.next_slots = vm_edge::emit_shape_capture(
                builder,
                cap_pattern,
                finished.ctx.reg,
                finished.bound_slot,
                finished.next_slots,
            )?;
        }
        match finished.opened {
            OpenedEdgeSlot::Root => return Ok(finished.next_reg),
            OpenedEdgeSlot::Edge(opened) => {
                let out = vm_edge::close_edge(builder, opened, finished.next_reg)?;
                if let Some(parent) = stack.last_mut() {
                    parent.next_reg = out.next_reg;
                    parent.next_slots = out.slots_so_far;
                }
            }
        }
    }
    Err(DirectCompileError::InvalidCapture)
}

/// Emits one outgoing navigation edge and its nested target sub-program into `builder`.
pub(super) fn emit_edge(
    builder: &mut VmBuilder,
    mut edge: CompiledEdge,
    ctx: EmitEdgeCtx,
) -> Result<EmitEdgeOut, DirectCompileError> {
    let opened = vm_edge::open_edge(builder, &edge, ctx)?;
    let target_shape = mem::replace(&mut edge.target, empty_placeholder_shape());
    let updated_child_reg = emit_shape(builder, target_shape, opened.child_ctx)?;
    vm_edge::close_edge(builder, opened, updated_child_reg)
}

/// Construct an initialized [`VmBuilder`] for direct single-IR `VmTail` emission.
pub(super) fn new_vm_builder(config: VmCompileConfig) -> VmBuilder {
    VmBuilder {
        ops: Vec::with_capacity(VM_INIT_CAP),
        joins: Vec::new(),
        needles: Vec::new(),
        max_slots: Count(0),
        track_anc_all: config.track_anc_all,
        owner_dep_slots: config.owner_dep_slots,
        node_kinds: config.node_kinds,
        live_slots: config.live_slots,
    }
}

/// Append trailing tuple-set checks and terminal `VmOp::Emit`, finalizing a [`VmProgram`].
pub(super) fn finish_vm_builder(
    mut builder: VmBuilder,
    tuple_checks: Vec<VmTupleSetCheck>,
) -> Result<VmProgram, DirectCompileError> {
    for tc in tuple_checks {
        builder.ops.push(VmOp::CheckTupleSet(Box::new(tc)));
    }
    builder.ops.push(VmOp::Emit);
    if builder.ops.len() > usize::from(u16::MAX) {
        return Err(DirectCompileError::VmCapacityExceeded);
    }
    Ok(VmProgram {
        ops: builder.ops.into_boxed_slice(),
        joins: builder.joins.into_boxed_slice(),
        needles: builder.needles.into_boxed_slice(),
    })
}

/// Compiles a standalone `CompiledShape` and trailing tuple-set checks into a `VmProgram`.
pub(super) fn compile_vm(
    root: &mut CompiledShape,
    config: VmCompileConfig,
    tuple_checks: Vec<VmTupleSetCheck>,
) -> Result<VmProgram, DirectCompileError> {
    let mut builder = new_vm_builder(config);
    let root_ctx = EmitShapeCtx {
        reg: VmReg(0),
        next_reg: VmReg(1),
        step: VmRootStep::Root,
        export_caps: ExportCaps::Export,
        slots_so_far: Count(0),
        prebound_anchor: SlotTarget::Absent,
    };
    let saved_needles = root.required_needles.iter().cloned().collect();
    let owned_root = mem::replace(root, empty_placeholder_shape());
    let final_reg = emit_shape(&mut builder, owned_root, root_ctx)?;
    root.required_needles = saved_needles;
    if usize::from(final_reg.0) > MAX_VM_REGS {
        return Err(DirectCompileError::InvalidCapture);
    }
    finish_vm_builder(builder, tuple_checks)
}
