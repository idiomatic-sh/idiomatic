//! Edge axis instruction builders and open/close patching for `VmBuilder` (acyclic: `vm_analysis` -> `vm_edge` -> `vm`).

use super::{classify, shape_wrapper, trie_select, vm_analysis};
use crate::direct_match::concepts::compiler_shape::types::ExportCaps;
use crate::direct_match::concepts::compiler_vm::schema::{
    EdgeEmitSpec, EmitEdgeCtx, EmitEdgeOut, EmitShapeCtx, LiveSlots, OpenedEdge, VmBuilder,
    VmDescBounds,
};
use crate::direct_match::concepts::compiler_vm::types::{
    TokenScopeNeed, VmOpIdx, VmReg, VmRootStep,
};
use crate::direct_match::concepts::program_ir::constants::{MAX_VM_REGS, MAX_VM_SLOTS};
use crate::direct_match::concepts::program_ir::schema::{
    CompiledEdge, CompiledShape, SkipDescendMask,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, CapturePattern, CompiledJoinTest, DynNeedleTarget, EdgeId, FieldScope,
    InlineKindsMatch, JoinAffix, JoinTarget, KeyOrigin, KindFilter, NeedleSlot, SibKeyMode,
    SibPosFilter, SlotTarget, TokScope,
};
use crate::direct_match::concepts::vm_ops::schema::{
    ChildAxisData, DescAxisData, NodeAxisData, OrderedProbe, SemanticEdgeData, SibAxisData,
    SiblingRange, VmOp,
};
use crate::direct_match::errors::DirectCompileError;
use ryo_language::walk::concepts::syntax_tree::schema::{EMPTY_KIND_MASK, SemanticEdge};
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal,
};
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// Build a compact [`KindFilter`] from a target's sorted syntax kinds.
pub(super) fn build_kind_filter(kinds: &[KindBits]) -> KindFilter {
    match kinds {
        [] => KindFilter::Any,
        [first] => KindFilter::One(*first),
        [first, second] => KindFilter::Two(*first, *second),
        _ => {
            let mut built = EMPTY_KIND_MASK;
            built.extend(kinds.iter().copied());
            KindFilter::Mask(Box::new(built))
        }
    }
}

/// Returns `Flag::Raised` if `root` positively binds at least one slot in `live_slots`.
fn shape_binds_live_slot(root: &CompiledShape, live_slots: &BTreeSet<Count>) -> Flag {
    let mut stack = vec![root];
    while let Some(shape) = stack.pop() {
        let here = match shape.capture {
            CaptureMode::Project => live_slots.contains(&Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => live_slots.contains(&slot),
            CaptureMode::Local => false,
        };
        if here {
            return Flag::Raised;
        }
        stack.extend(
            shape
                .edges
                .iter()
                .filter(|edge| classify::bind_seal(edge.seal) == Flag::Raised)
                .map(|edge| &edge.target),
        );
    }
    Flag::Lowered
}

/// Extracts stop kinds from an `EdgePath`, returning an empty slice for non-`Outside` paths.
fn edge_stops(through: &EdgePath) -> Box<[KindBits]> {
    match through {
        EdgePath::Outside(kinds) => kinds.as_slice().into(),
        EdgePath::Direct | EdgePath::Through(_) | EdgePath::ThroughAny(_) => Box::new([]),
    }
}

/// Resolves whether a keyed edge compares against the root capture or a nested capture.
const fn resolve_key_origin(edge_key: EdgeKey, target: &CompiledShape) -> KeyOrigin {
    match edge_key {
        EdgeKey::Equal { sibling, .. }
            if matches!(target.capture_pattern, CapturePattern::Whole)
                && match target.capture {
                    CaptureMode::Project => sibling.0 == 0,
                    CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => sibling.0 == slot.0,
                    CaptureMode::Local => false,
                } =>
        {
            KeyOrigin::Root
        }
        EdgeKey::Unkeyed | EdgeKey::Equal { .. } => KeyOrigin::Nested,
    }
}

/// Returns the memoization edge identifier for probe-only ancestor/nearest/parent axes.
fn ancestor_memo_id(edge: &CompiledEdge, exec: AxisExec) -> EdgeId {
    let allow_empty_target = matches!(edge.navigation, Navigation::Ancestor | Navigation::Nearest);
    if edge.row_independent == Flag::Raised
        && (allow_empty_target || !edge.target.edges.is_empty())
        && matches!(exec, AxisExec::ProbeExists | AxisExec::ProbeAbsent)
    {
        edge.id
    } else {
        EdgeId(0)
    }
}

/// Only a pure, non-exporting ordered join can discard all but the prior extreme.
/// A root axis cannot execute inside a nested key projection that suppresses outer joins.
fn sibling_range(ops: &[VmOp], joins: &[CompiledJoinTest], anchor: SlotTarget) -> SiblingRange {
    let [
        VmOp::SiblingAxis(axis),
        VmOp::CheckJoin { self_reg, join_idx },
        VmOp::EndSub,
    ] = ops
    else {
        return SiblingRange::All;
    };
    if axis.src != 0
        || axis.dst != *self_reg
        || axis.nav != Navigation::After
        || axis.element != MatchElement::Node
        || !matches!(axis.exec, AxisExec::ProbeExists | AxisExec::ProbeAbsent)
        || !matches!(axis.key_mode, SibKeyMode::Unkeyed)
    {
        return SiblingRange::All;
    }
    let Some(CompiledJoinTest {
        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        self_affix: JoinAffix::None,
        other: JoinTarget::Slot(slot),
        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        other_affix: JoinAffix::None,
        operator,
    }) = joins.get(usize::from(*join_idx))
    else {
        return SiblingRange::All;
    };
    // A correlated outer binding could make many probes compare the same
    // arbitrarily large value. This is a self-join on the local name only.
    if anchor != SlotTarget::Slot(*slot) {
        return SiblingRange::All;
    }
    let improves = if matches!(operator, Comparison::Greater | Comparison::AtLeast) {
        Ordering::Greater
    } else if matches!(operator, Comparison::Less | Comparison::AtMost) {
        Ordering::Less
    } else {
        return SiblingRange::All;
    };
    SiblingRange::PriorExtreme(OrderedProbe {
        improves,
        other: *slot,
        operator: *operator,
    })
}

/// Builds a `VmOp::SiblingAxis` instruction for keyed child/field or sibling axes.
fn build_sibling_op(edge: &CompiledEdge, spec: EdgeEmitSpec, anc: AncScope) -> VmOp {
    let target = &edge.target;
    let origin = spec.key_origin;
    let sibling = match edge.key {
        EdgeKey::Equal { sibling, .. } => sibling,
        EdgeKey::Unkeyed => Count(0),
    };
    let cache_scope = if origin == KeyOrigin::Root
        || vm_analysis::edge_target_is_cacheable(target, sibling) == Flag::Raised
    {
        AncScope::Track
    } else {
        AncScope::None
    };
    VmOp::SiblingAxis(Box::new(SibAxisData {
        src: spec.src.0,
        dst: spec.dst.0,
        sub_len: 0,
        edge_id: edge.id,
        nav: edge.navigation,
        element: target.element,
        kinds: spec.kinds,
        key_mode: classify::resolve_sib_key(edge.key, origin, cache_scope),
        range: SiblingRange::All,
        order_guard: edge.order_guard,
        exec: spec.exec,
        anc,
    }))
}

/// Builds a `VmOp::FieldNode` or `VmOp::FieldNodeMulti` instruction for direct node-only fields.
fn build_direct_field_op(field: FieldCode, spec: EdgeEmitSpec) -> VmOp {
    if let InlineKindsMatch::Inline(inline_k) = InlineKindsMatch::from(&spec.kinds) {
        VmOp::FieldNode {
            src: spec.src.0,
            dst: spec.dst.0,
            field,
            kinds: inline_k,
            sub_len: 0,
            exec: spec.exec,
            anc: spec.push_anc,
        }
    } else {
        VmOp::FieldNodeMulti(Box::new(NodeAxisData {
            src: spec.src.0,
            dst: spec.dst.0,
            sub_len: 0,
            memo_id: EdgeId(0),
            field,
            kinds: spec.kinds,
            stops: Box::new([]),
            exec: spec.exec,
            anc: spec.push_anc,
        }))
    }
}

/// Builds a `VmOp::ChildAxis` instruction for `Field` or `Child` navigation.
fn build_child_axis_op(
    edge: &CompiledEdge,
    field: FieldScope,
    spec: EdgeEmitSpec,
) -> Result<VmOp, DirectCompileError> {
    Ok(VmOp::ChildAxis(Box::new(ChildAxisData {
        src: spec.src.0,
        dst: spec.dst.0,
        sub_len: 0,
        field,
        element: edge.target.element,
        kinds: spec.kinds,
        tok_scope: spec.tok_scope,
        through: shape_wrapper::compile_child_through(&edge.through)?,
        pos_filter: spec.pos_filter,
        exec: spec.exec,
        anc: spec.push_anc,
    })))
}

/// Builds a `VmOp::ParentNode` or `VmOp::ParentNodeMulti` instruction.
fn build_parent_op(spec: EdgeEmitSpec) -> VmOp {
    let memo_id = spec.memo_id;
    if memo_id == EdgeId(0)
        && let InlineKindsMatch::Inline(inline_k) = InlineKindsMatch::from(&spec.kinds)
    {
        VmOp::ParentNode {
            src: spec.src.0,
            dst: spec.dst.0,
            kinds: inline_k,
            sub_len: 0,
            exec: spec.exec,
            anc: spec.sub_anc,
        }
    } else {
        VmOp::ParentNodeMulti(Box::new(NodeAxisData {
            src: spec.src.0,
            dst: spec.dst.0,
            sub_len: 0,
            memo_id,
            field: FieldCode(0),
            kinds: spec.kinds,
            stops: Box::new([]),
            exec: spec.exec,
            anc: spec.sub_anc,
        }))
    }
}

/// Resolves the runtime token visibility scope required by `target`.
fn resolve_target_tok_scope(target: &CompiledShape) -> TokScope {
    if target.element == MatchElement::Node {
        return TokScope::All;
    }
    match vm_analysis::token_scope_need(target) {
        TokenScopeNeed::All => TokScope::All,
        TokenScopeNeed::SignificantOnly => TokScope::SignificantOnly,
        TokenScopeNeed::Filtered => {
            if target.kinds.is_empty() {
                TokScope::All
            } else {
                let mut mask = EMPTY_KIND_MASK;
                mask.extend(target.kinds.iter().copied());
                TokScope::Filtered(Box::new(mask))
            }
        }
    }
}

/// Computes the pre-resolved [`EdgeEmitSpec`] for one navigation edge.
pub(super) fn build_edge_emit_spec(
    builder: &VmBuilder,
    edge: &CompiledEdge,
    src: VmReg,
    dst: VmReg,
    sub_export: ExportCaps,
) -> Result<EdgeEmitSpec, DirectCompileError> {
    let target = &edge.target;
    let exec = vm_analysis::resolve_axis_exec(edge.seal, sub_export)?;
    let kinds = build_kind_filter(target.kinds.as_ref());
    let tok_scope = resolve_target_tok_scope(target);
    let pos_filter = match (target.requires_after, target.requires_before) {
        (Flag::Lowered, Flag::Lowered) => SibPosFilter::Any,
        (Flag::Raised, Flag::Lowered) => SibPosFilter::NeedsPrev,
        (Flag::Lowered, Flag::Raised) => SibPosFilter::NeedsNext,
        (Flag::Raised, Flag::Raised) => SibPosFilter::NeedsBoth,
    };
    let push_anc = if builder.track_anc_all == Flag::Raised || target.needs_parent == Flag::Raised {
        AncScope::Track
    } else {
        AncScope::None
    };
    let sub_anc = if builder.track_anc_all == Flag::Raised
        || vm_analysis::shape_needs_anc(target) == Flag::Raised
    {
        AncScope::Track
    } else {
        AncScope::None
    };
    Ok(EdgeEmitSpec {
        src,
        dst,
        exec,
        sub_export,
        kinds,
        tok_scope,
        pos_filter,
        push_anc,
        sub_anc,
        stops: edge_stops(&edge.through),
        key_origin: resolve_key_origin(edge.key, target),
        memo_id: ancestor_memo_id(edge, exec),
    })
}

/// Builds a `VmOp::DescendantAxis` instruction with needle, bound, key, and flat-token flags.
pub(super) fn build_descendant_op(
    builder: &mut VmBuilder,
    edge: &CompiledEdge,
    spec: EdgeEmitSpec,
) -> Result<VmOp, DirectCompileError> {
    let target = &edge.target;
    let stops = spec.stops;
    let key_mode = match edge.key {
        EdgeKey::Unkeyed => SibKeyMode::Unkeyed,
        EdgeKey::Equal { sibling, .. } => {
            let origin = spec.key_origin;
            if origin == KeyOrigin::Nested
                && vm_analysis::edge_target_is_cacheable(target, sibling) == Flag::Lowered
            {
                return Err(DirectCompileError::CyclicEdgeKey);
            }
            classify::resolve_sib_key(edge.key, origin, AncScope::Track)
        }
    };
    let is_keyed = !matches!(key_mode, SibKeyMode::Unkeyed);
    let needles_idx = if is_keyed || target.required_needles.is_empty() {
        NeedleSlot::Absent
    } else {
        let idx = match u16::try_from(builder.needles.len()) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        builder
            .needles
            .push(target.required_needles.iter().cloned().collect());
        NeedleSlot::At(idx)
    };
    let dyn_needle = if is_keyed || matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))) {
        DynNeedleTarget::Absent
    } else {
        vm_analysis::find_dyn_text_needle(target)
    };
    let anc_depth = vm_analysis::desc_anc_depth(target);
    let VmDescBounds {
        min_bound,
        max_bound,
    } = vm_analysis::find_desc_bounds(target);
    let export_slot_ok = match spec.sub_export {
        ExportCaps::Probe => true,
        ExportCaps::Export => match target.capture {
            CaptureMode::Local => true,
            CaptureMode::Project => (builder.owner_dep_slots.0 & 1) == 0,
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                slot.0 < 64 && (builder.owner_dep_slots.0 & (1_u64 << slot.0)) == 0
            }
        },
    };
    let flat_tokens = if target.element == MatchElement::Token
        && stops.is_empty()
        && target.edges.is_empty()
        && target.field_index_tests.is_empty()
        && target.fact_tests.is_empty()
        && target.fact_or_tests.is_empty()
        && target.uses_index == Flag::Lowered
        && builder.track_anc_all == Flag::Lowered
        && target.join_tests.iter().all(|join| {
            !matches!(
                join.self_prop,
                MatchProperty::Fact(_) | MatchProperty::FieldIndex | MatchProperty::Op
            )
        })
        && export_slot_ok
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    Ok(VmOp::DescendantAxis(Box::new(DescAxisData {
        src: spec.src.0,
        dst: spec.dst.0,
        sub_len: 0,
        edge_id: edge.id,
        element: target.element,
        kinds: spec.kinds,
        tok_scope: spec.tok_scope,
        stops,
        skip_mask: match &edge.skip_descend_mask {
            SkipDescendMask::Empty => Box::new(EMPTY_KIND_MASK),
            SkipDescendMask::Mask(mask) => Box::new(**mask),
        },
        key_mode,
        needles_idx,
        dyn_needle,
        min_bound,
        max_bound,
        flat_tokens,
        exec: spec.exec,
        anc: spec.push_anc,
        anc_depth,
    })))
}

/// Builds the placeholder VM instruction for a single navigation edge.
pub(super) fn build_edge_op(
    builder: &mut VmBuilder,
    edge: &CompiledEdge,
    spec: EdgeEmitSpec,
) -> Result<VmOp, DirectCompileError> {
    let target = &edge.target;
    let target_is_node_only =
        trie_select::is_node_only_target(target, builder.node_kinds) == Flag::Raised;
    let op = match edge.navigation {
        Navigation::Field(_) | Navigation::Child
            if !matches!(edge.key, EdgeKey::Unkeyed)
                && target_is_node_only
                && matches!(edge.through, EdgePath::Direct)
                && spec.pos_filter == SibPosFilter::Any
                && target.field_index_tests.is_empty() =>
        {
            let anc = spec.push_anc;
            build_sibling_op(edge, spec, anc)
        }
        Navigation::Field(_) | Navigation::Child if !matches!(edge.key, EdgeKey::Unkeyed) => {
            return Err(DirectCompileError::CyclicEdgeKey);
        }
        Navigation::Declaration
        | Navigation::Shadowed
        | Navigation::Parent
        | Navigation::Nearest
        | Navigation::Ancestor
            if !matches!(edge.key, EdgeKey::Unkeyed) =>
        {
            return Err(DirectCompileError::CyclicEdgeKey);
        }
        Navigation::Field(field)
            if target_is_node_only
                && matches!(edge.through, EdgePath::Direct)
                && spec.pos_filter == SibPosFilter::Any =>
        {
            build_direct_field_op(field, spec)
        }
        Navigation::Field(field) => build_child_axis_op(edge, FieldScope::Field(field), spec)?,
        Navigation::Child => build_child_axis_op(edge, FieldScope::Any, spec)?,
        Navigation::Declaration | Navigation::Shadowed => {
            let sem_edge = if edge.navigation == Navigation::Declaration {
                SemanticEdge::Declaration
            } else {
                SemanticEdge::Shadowed
            };
            let memo_id = if edge.row_independent == Flag::Raised && !target.edges.is_empty() {
                edge.id
            } else {
                EdgeId(0)
            };
            VmOp::SemanticEdge(Box::new(SemanticEdgeData {
                src: spec.src.0,
                dst: spec.dst.0,
                sub_len: 0,
                memo_id,
                edge: sem_edge,
                kinds: spec.kinds,
                exec: spec.exec,
                anc: spec.sub_anc,
            }))
        }
        Navigation::Parent => build_parent_op(spec),
        Navigation::Nearest => VmOp::NearestNode(Box::new(NodeAxisData {
            src: spec.src.0,
            dst: spec.dst.0,
            sub_len: 0,
            memo_id: spec.memo_id,
            field: FieldCode(0),
            kinds: spec.kinds,
            stops: spec.stops,
            exec: spec.exec,
            anc: spec.sub_anc,
        })),
        Navigation::Ancestor => VmOp::AncestorNode(Box::new(NodeAxisData {
            src: spec.src.0,
            dst: spec.dst.0,
            sub_len: 0,
            memo_id: spec.memo_id,
            field: FieldCode(0),
            kinds: spec.kinds,
            stops: spec.stops,
            exec: spec.exec,
            anc: spec.sub_anc,
        })),
        Navigation::Descendant => build_descendant_op(builder, edge, spec)?,
        Navigation::After
        | Navigation::Before
        | Navigation::Prev
        | Navigation::Prior
        | Navigation::Next
        | Navigation::Leading => build_sibling_op(edge, spec, AncScope::None),
    };
    Ok(op)
}

/// Patches the sub-program length of the axis instruction emitted at `op_idx`.
pub(super) fn patch_sub_len(
    builder: &mut VmBuilder,
    op_idx: VmOpIdx,
    anchor: SlotTarget,
) -> Result<(), DirectCompileError> {
    let range = sibling_range(
        builder
            .ops
            .get(op_idx.0..)
            .ok_or(DirectCompileError::InvalidCapture)?,
        &builder.joins,
        anchor,
    );
    if matches!(range, SiblingRange::PriorExtreme(_)) {
        // The entire subprogram is this one join, just emitted at the tail.
        builder.ops.truncate(op_idx.0 + 1);
        builder.ops.push(VmOp::EndSub);
        builder
            .joins
            .truncate(builder.joins.len().saturating_sub(1));
    }
    let sub_len = match u16::try_from(builder.ops.len().saturating_sub(op_idx.0)) {
        Ok(val) => val,
        Err(..) => return Err(DirectCompileError::InvalidCapture),
    };
    let Some(op_slot) = builder.ops.get_mut(op_idx.0) else {
        return Err(DirectCompileError::InvalidCapture);
    };
    match op_slot {
        VmOp::FieldNode {
            sub_len: len_slot, ..
        }
        | VmOp::ParentNode {
            sub_len: len_slot, ..
        } => {
            *len_slot = sub_len;
        }
        VmOp::FieldNodeMulti(data)
        | VmOp::ParentNodeMulti(data)
        | VmOp::NearestNode(data)
        | VmOp::AncestorNode(data) => data.sub_len = sub_len,
        VmOp::SemanticEdge(data) => data.sub_len = sub_len,
        VmOp::ChildAxis(data) => data.sub_len = sub_len,
        VmOp::DescendantAxis(data) => data.sub_len = sub_len,
        VmOp::SiblingAxis(data) => {
            data.sub_len = sub_len;
            data.range = range;
        }
        VmOp::CaptureWhole { .. }
        | VmOp::CapturePattern { .. }
        | VmOp::CheckPrefix { .. }
        | VmOp::ExcludePrefix { .. }
        | VmOp::CheckFact { .. }
        | VmOp::CheckFactOr { .. }
        | VmOp::CheckFieldIndex { .. }
        | VmOp::CheckTag { .. }
        | VmOp::CheckOp { .. }
        | VmOp::CheckSource { .. }
        | VmOp::CheckLine { .. }
        | VmOp::CheckRegex { .. }
        | VmOp::CheckJoin { .. }
        | VmOp::CheckTupleSet(_)
        | VmOp::EndSub
        | VmOp::Emit => {}
    }
    Ok(())
}

/// Emits the placeholder axis op for `edge` and prepares the nested target shape context.
pub(super) fn open_edge(
    builder: &mut VmBuilder,
    edge: &CompiledEdge,
    ctx: EmitEdgeCtx,
) -> Result<OpenedEdge, DirectCompileError> {
    let dst = ctx.next_reg;
    if usize::from(dst.0) >= MAX_VM_REGS {
        return Err(DirectCompileError::InvalidCapture);
    }
    let target = &edge.target;
    let sub_export = if ctx.export_caps == ExportCaps::Export
        && classify::bind_seal(edge.seal) == Flag::Raised
        && target.has_captures == Flag::Raised
        && matches!(
            &builder.live_slots,
            LiveSlots::Active(slot_set)
                if shape_binds_live_slot(target, slot_set) == Flag::Raised
        ) {
        ExportCaps::Export
    } else {
        ExportCaps::Probe
    };
    let child_next_reg = VmReg(
        dst.0
            .checked_add(1)
            .ok_or(DirectCompileError::InvalidCapture)?,
    );
    let keyed = if matches!(edge.key, EdgeKey::Unkeyed) {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let op_idx = VmOpIdx(builder.ops.len());
    let spec = build_edge_emit_spec(builder, edge, ctx.src, dst, sub_export)?;
    let placeholder = build_edge_op(builder, edge, spec)?;
    builder.ops.push(placeholder);
    let before_max = builder.max_slots;
    let child_export = if sub_export == ExportCaps::Export || keyed == Flag::Raised {
        ExportCaps::Export
    } else {
        ExportCaps::Probe
    };
    let temp_key_slot = match (&mut builder.live_slots, edge.key) {
        (LiveSlots::Active(slot_set), EdgeKey::Equal { sibling, .. }) => {
            if slot_set.insert(sibling) {
                SlotTarget::Slot(sibling)
            } else {
                SlotTarget::Absent
            }
        }
        (LiveSlots::Empty, EdgeKey::Equal { .. }) => {
            return Err(DirectCompileError::InvalidCapture);
        }
        (LiveSlots::Empty | LiveSlots::Active(_), EdgeKey::Unkeyed) => SlotTarget::Absent,
    };
    Ok(OpenedEdge {
        op_idx,
        anchor: ctx.anchor,
        before_max,
        orig_next_reg: ctx.next_reg,
        orig_slots_so_far: ctx.slots_so_far,
        sub_export,
        temp_key_slot,
        child_ctx: EmitShapeCtx {
            reg: dst,
            next_reg: child_next_reg,
            step: VmRootStep::Nested,
            export_caps: child_export,
            slots_so_far: ctx.slots_so_far,
            prebound_anchor: SlotTarget::Absent,
        },
    })
}

/// Closes an `OpenedEdge` by restoring temporary key liveness, appending `EndSub`, and patching `sub_len`.
pub(super) fn close_edge(
    builder: &mut VmBuilder,
    opened: OpenedEdge,
    updated_child_reg: VmReg,
) -> Result<EmitEdgeOut, DirectCompileError> {
    if let SlotTarget::Slot(sibling) = opened.temp_key_slot
        && let LiveSlots::Active(slot_set) = &mut builder.live_slots
        && slot_set.remove(&sibling)
    {}
    let out = if opened.sub_export == ExportCaps::Export {
        EmitEdgeOut {
            next_reg: updated_child_reg,
            slots_so_far: Count(builder.max_slots.0.max(opened.before_max.0)),
        }
    } else {
        EmitEdgeOut {
            next_reg: opened.orig_next_reg,
            slots_so_far: opened.orig_slots_so_far,
        }
    };
    builder.ops.push(VmOp::EndSub);
    patch_sub_len(builder, opened.op_idx, opened.anchor)?;
    Ok(out)
}

/// Emits `CaptureWhole` / `CapturePattern` for `cap_pattern` if bound, returning updated `slots_so_far`.
pub(super) fn emit_shape_capture(
    builder: &mut VmBuilder,
    cap_pattern: CapturePattern,
    reg: VmReg,
    bound_slot: SlotTarget,
    mut slots_so_far: Count,
) -> Result<Count, DirectCompileError> {
    let has_cap_pattern = !matches!(cap_pattern, CapturePattern::Whole);
    if matches!(bound_slot, SlotTarget::Slot(_)) || has_cap_pattern {
        if matches!(bound_slot, SlotTarget::Slot(_)) {
            slots_so_far.0 += 1;
            if slots_so_far.0 > MAX_VM_SLOTS {
                return Err(DirectCompileError::InvalidCapture);
            }
            builder.max_slots = Count(builder.max_slots.0.max(slots_so_far.0));
        }
        if let SlotTarget::Slot(slot) = bound_slot
            && matches!(cap_pattern, CapturePattern::Whole)
        {
            builder.ops.push(VmOp::CaptureWhole { reg: reg.0, slot });
        } else {
            builder.ops.push(VmOp::CapturePattern {
                reg: reg.0,
                slot: bound_slot,
                pattern: Box::new(cap_pattern),
            });
        }
    }
    Ok(slots_so_far)
}
