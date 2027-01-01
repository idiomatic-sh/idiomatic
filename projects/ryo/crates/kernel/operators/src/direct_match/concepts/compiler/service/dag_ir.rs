//! Single canonical lowering from `CompiledShape` into `ClauseIr` (`DagAtom` + `VmTail`).
//!
//! Every node-only AST clause routed through `DecisionDag` is lowered **once** here:
//! - All DAG-owned local and closed-structural predicates are extracted out of `CompiledShape`
//!   into [`ShapeIr::atoms`] (`Box<[DagAtom]>`).
//! - Positive direct node-only field edges (`StreamExists | ProbeExists`) are lowered iteratively
//!   into [`ShapeIr::dag_fields`] (`NodeClauseIr::nodes[1..]`).
//! - Only genuinely VM-only remainder (`Descendant`, `Sibling`, `Join`, `SemanticEdge`, complex
//!   facts/edges, non-whole captures) remains in [`ShapeIr::vm_shape`].
//!
//! Because `DagAtom` is removed from `vm_shape` once and consumed exhaustively by `DecisionDag`
//! (zero wildcards), no `DagAtom` can ever silently fall through to `VmProgram`.

use super::super::types::DraftClause;
use super::{classify, dag_ir_extract, pack_slots, trie_select, vm_analysis, vm_edge};
use crate::direct_match::concepts::compiler_dag_ir::constants::{
    LOWER_SCRATCH_RETAIN_CAP, MAX_IR_NODES, MAX_SHAPE_ATOMS, NO_CHILD_KIND_ATOM,
};
use crate::direct_match::concepts::compiler_dag_ir::schema::{
    ActiveLowerNode, ClauseIr, DagAtom, DagFieldEdge, DagLowerInputs, LowerCtx, LowerNodeSpec,
    LowerWork, LowerWorkItem, LowerWorkStep, LoweredNodeClause, NodeClauseIr, ShapeFilterHints,
    ShapeIr,
};
use crate::direct_match::concepts::compiler_dag_ir::types::{
    AtomBitMask, AtomSlotIdx, EdgeOrderIdx, IrNodeIdx, RequiredByteMask,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ExportCaps, FirstByteInfo, FirstByteMask,
};
use crate::direct_match::concepts::program_ir::schema::{
    CLAUSE_SCOPED_GUARDS_EMPTY, ClauseScopedGuards, CompiledEdge, CompiledShape,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, LineExact, OpSpellingFilter, SlotTarget,
};
use crate::direct_match::concepts::vm_trie::schema::ChildScanFact;
use crate::direct_match::errors::DirectCompileError;
use ryo_language::{Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchElement, Navigation, Seal,
};
use ryo_relations::description::types::FieldMultiplicity;
use std::mem;

/// Build an empty placeholder [`ShapeIr`] for reserving a pending slot in `LowerWork::nodes`.
fn placeholder_shape_ir() -> ShapeIr {
    ShapeIr {
        atoms: Box::new([]),
        all_atoms_mask: AtomBitMask(0),
        dag_fields: Box::new([]),
        whole_capture: SlotTarget::Absent,
        vm_shape: placeholder_root(MatchElement::Node, Box::new([])),
        orig_vm_edge_indices: Box::new([]),
        has_local_vm_work: Flag::Lowered,
        hints: ShapeFilterHints {
            first_byte: FirstByteInfo {
                mask: FirstByteMask([u64::MAX; 2]),
                allows_non_ascii_or_empty: Flag::Raised,
            },
            required_byte_mask: RequiredByteMask([0; 4]),
            has_shadowed: Flag::Lowered,
            multi_fields: Box::new([]),
            through_fields: Box::new([]),
            child_kind_hint: Box::new([]),
            child_kind_atom_idx: NO_CHILD_KIND_ATOM,
            parent_hint_kinds: Box::new([]),
        },
    }
}

/// Attempt to lower a positive direct node-only `Navigation::Field` edge into `DagFieldEdge`,
/// pushing its target onto `work.queue` for iterative lowering, or retaining it as VM-only.
pub(super) fn try_lower_dag_field_edge(
    edge: CompiledEdge,
    orig_edge_idx: EdgeOrderIdx,
    field: FieldCode,
    spec: LowerNodeSpec,
    ctx: &LowerCtx<'_>,
    work: &mut LowerWork,
) -> Result<(), DirectCompileError> {
    let sub_export = if spec.export_caps == ExportCaps::Export
        && classify::bind_seal(edge.seal) == Flag::Raised
        && edge.target.has_captures == Flag::Raised
        && dag_ir_extract::shape_binds_live_slot(&edge.target, ctx.live_slots) == Flag::Raised
    {
        ExportCaps::Export
    } else {
        ExportCaps::Probe
    };
    let exec = vm_analysis::resolve_axis_exec(edge.seal, sub_export)?;
    let probe_under_stream_multi = spec.inside_stream_exists == Flag::Raised
        && exec == AxisExec::ProbeExists
        && ctx.multi_valued_fields[field] == FieldMultiplicity::Multiple;
    if !matches!(exec, AxisExec::StreamExists | AxisExec::ProbeExists) || probe_under_stream_multi {
        work.kept_edges_buf.push(edge);
        work.vm_edge_indices_buf.push(orig_edge_idx);
        return Ok(());
    }
    let child_idx = match u16::try_from(work.nodes.len()) {
        Ok(val) => IrNodeIdx(val),
        Err(..) => {
            work.kept_edges_buf.push(edge);
            work.vm_edge_indices_buf.push(orig_edge_idx);
            return Ok(());
        }
    };
    let narrow_kind = trie_select::is_narrow_kind_set(&edge.target, ctx.max_kind);
    if narrow_kind == Flag::Lowered && !edge.target.kinds.is_empty() {
        work.kept_edges_buf.push(edge);
        work.vm_edge_indices_buf.push(orig_edge_idx);
        return Ok(());
    }
    let track_anc = if ctx.track_anc_all == Flag::Raised || edge.target.needs_parent == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let child_kinds: Box<[KindBits]> = edge.target.kinds.iter().copied().collect();
    let next_stream = if spec.inside_stream_exists == Flag::Raised || exec == AxisExec::StreamExists
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    work.nodes.push(placeholder_shape_ir());
    work.pending_nodes.0 += 1;
    let mut edge = edge;
    let target_shape = mem::replace(
        &mut edge.target,
        placeholder_root(MatchElement::Node, Box::new([])),
    );
    work.queue.push(LowerWorkItem {
        shape: target_shape,
        spec: LowerNodeSpec {
            slot_idx: child_idx,
            is_root: Flag::Lowered,
            scoped_guards: CLAUSE_SCOPED_GUARDS_EMPTY,
            export_caps: sub_export,
            inside_stream_exists: next_stream,
        },
    });
    work.fields_buf.push(DagFieldEdge {
        orig_edge_idx,
        child_idx,
        field,
        kinds: child_kinds,
        narrow_kind,
        exec,
        track_anc,
        edge_id: edge.id,
        seal: edge.seal,
        row_independent: edge.row_independent,
        order_guard: edge.order_guard,
    });
    Ok(())
}

/// Classify and lower one outgoing `CompiledEdge` of `shape` into `work`, returning the updated `child_kind_atom_idx`.
pub(super) fn lower_single_edge(
    mut edge: CompiledEdge,
    orig_edge_idx: EdgeOrderIdx,
    spec: LowerNodeSpec,
    ctx: &LowerCtx<'_>,
    hints: &ShapeFilterHints,
    next_atom_idx: Count,
    work: &mut LowerWork,
) -> Result<AtomSlotIdx, DirectCompileError> {
    if spec.is_root == Flag::Raised
        && edge.navigation == Navigation::Parent
        && edge.seal == Seal::Exists
        && matches!(edge.through, EdgePath::Direct)
        && matches!(edge.key, EdgeKey::Unkeyed)
        && edge.target.element == MatchElement::Node
        && edge.target.capture == CaptureMode::Local
        && edge.target.has_captures == Flag::Lowered
        && edge.target.edges.is_empty()
        && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
        && trie_select::is_narrow_kind_set(&edge.target, ctx.max_kind) == Flag::Raised
    {
        work.atoms_buf
            .push(DagAtom::ParentKindOnly(mem::take(&mut edge.target.kinds)));
        return Ok(hints.child_kind_atom_idx);
    }
    if let Navigation::Field(field) = edge.navigation
        && matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
        && matches!(edge.through, EdgePath::Direct)
        && matches!(edge.key, EdgeKey::Unkeyed)
        && edge.target.element == MatchElement::Node
        && edge.target.kinds.is_empty()
        && edge.target.capture == CaptureMode::Local
        && edge.target.has_captures == Flag::Lowered
        && edge.target.edges.is_empty()
        && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
    {
        work.atoms_buf.push(DagAtom::AbsentField(field));
        return Ok(hints.child_kind_atom_idx);
    }
    if edge.navigation == Navigation::Child
        && matches!(
            edge.seal,
            Seal::Exists | Seal::Absent | Seal::Count(Count(0))
        )
        && matches!(edge.through, EdgePath::Direct)
        && matches!(edge.key, EdgeKey::Unkeyed)
        && dag_ir_extract::is_closed_child_target(&edge.target) == Flag::Raised
    {
        let expect_exists = if edge.seal == Seal::Exists {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let kinds = vm_edge::build_kind_filter(edge.target.kinds.as_ref());
        let fact = match mem::take(&mut edge.target.fact_tests).into_vec().pop() {
            Some(ft) => ChildScanFact::Borrowed(Box::new(ft)),
            None => ChildScanFact::Any,
        };
        let mut next_child_kind_atom_idx = hints.child_kind_atom_idx;
        if expect_exists == Flag::Raised
            && matches!(fact, ChildScanFact::Any)
            && hints.child_kind_atom_idx == NO_CHILD_KIND_ATOM
            && hints.child_kind_hint.as_ref() == edge.target.kinds.as_ref()
            && let Ok(atom_u8) = u8::try_from(next_atom_idx.0)
        {
            next_child_kind_atom_idx = AtomSlotIdx(atom_u8);
        }
        work.atoms_buf.push(DagAtom::ClosedChildScan {
            kinds,
            fact,
            expect_exists,
            raw_kinds: mem::take(&mut edge.target.kinds),
        });
        return Ok(next_child_kind_atom_idx);
    }
    if let Navigation::Field(field) = edge.navigation
        && matches!(edge.through, EdgePath::Direct)
        && matches!(edge.key, EdgeKey::Unkeyed)
        && edge.target.requires_after == Flag::Lowered
        && edge.target.requires_before == Flag::Lowered
        && trie_select::is_node_only_target(&edge.target, ctx.node_kinds) == Flag::Raised
        && work.nodes.len() < MAX_IR_NODES
    {
        try_lower_dag_field_edge(edge, orig_edge_idx, field, spec, ctx, work)?;
        return Ok(hints.child_kind_atom_idx);
    }
    work.kept_edges_buf.push(edge);
    work.vm_edge_indices_buf.push(orig_edge_idx);
    Ok(hints.child_kind_atom_idx)
}

/// Compute `all_atoms_mask` with bits `0..atom_count` set (`0` when empty).
const fn compute_all_atoms_mask(atom_count: Count) -> AtomBitMask {
    if atom_count.0 >= MAX_SHAPE_ATOMS {
        AtomBitMask(u64::MAX)
    } else {
        AtomBitMask((1_u64 << atom_count.0) - 1)
    }
}

/// Finalize one active node's lowered [`ShapeIr`] from `work`'s reusable scratch buffers.
pub(super) fn finalize_active_lower_node(
    mut active: ActiveLowerNode,
    ctx: &LowerCtx<'_>,
    work: &mut LowerWork,
) -> Result<(), DirectCompileError> {
    if work.atoms_buf.len() > MAX_SHAPE_ATOMS {
        return Err(DirectCompileError::VmCapacityExceeded);
    }
    let all_atoms_mask = compute_all_atoms_mask(Count(work.atoms_buf.len()));
    active.shape.edges = work.kept_edges_buf.drain(..).collect();
    let whole_capture = if ctx.can_capture_inline == Flag::Raised
        && active.spec.export_caps == ExportCaps::Export
        && matches!(active.shape.capture_pattern, CapturePattern::Whole)
    {
        match active.shape.capture {
            CaptureMode::Project => SlotTarget::Slot(Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => SlotTarget::Slot(slot),
            CaptureMode::Local => SlotTarget::Absent,
        }
    } else {
        SlotTarget::Absent
    };
    let has_local_vm_work = dag_ir_extract::shape_has_local_vm_work(&active.shape, whole_capture);
    let atoms: Box<[DagAtom]> = work.atoms_buf.drain(..).collect();
    let dag_fields: Box<[DagFieldEdge]> = work.fields_buf.drain(..).collect();
    let orig_vm_edge_indices: Box<[EdgeOrderIdx]> = work.vm_edge_indices_buf.drain(..).collect();
    let slot_idx = usize::from(active.spec.slot_idx.0);
    if let Some(slot) = work.nodes.get_mut(slot_idx) {
        *slot = ShapeIr {
            atoms,
            all_atoms_mask,
            dag_fields,
            whole_capture,
            vm_shape: active.shape,
            orig_vm_edge_indices,
            has_local_vm_work,
            hints: active.hints,
        };
        work.pending_nodes.0 = work.pending_nodes.0.saturating_sub(1);
    }
    if work.atoms_buf.capacity() > LOWER_SCRATCH_RETAIN_CAP {
        work.atoms_buf.shrink_to(LOWER_SCRATCH_RETAIN_CAP);
    }
    if work.fields_buf.capacity() > LOWER_SCRATCH_RETAIN_CAP {
        work.fields_buf.shrink_to(LOWER_SCRATCH_RETAIN_CAP);
    }
    if work.kept_edges_buf.capacity() > LOWER_SCRATCH_RETAIN_CAP {
        work.kept_edges_buf.shrink_to(LOWER_SCRATCH_RETAIN_CAP);
    }
    if work.vm_edge_indices_buf.capacity() > LOWER_SCRATCH_RETAIN_CAP {
        work.vm_edge_indices_buf.shrink_to(LOWER_SCRATCH_RETAIN_CAP);
    }
    Ok(())
}

/// Prepare an [`ActiveLowerNode`] for one queued [`LowerWorkItem`].
pub(super) fn enter_lower_node(
    item: LowerWorkItem,
    ctx: &LowerCtx<'_>,
    work: &mut LowerWork,
) -> ActiveLowerNode {
    let (hints, mut shape) = if item.spec.is_root == Flag::Raised {
        let root_hints =
            dag_ir_extract::extract_root_filter_hints(&item.shape, ctx.node_kinds, ctx.max_kind);
        let mut owned = item.shape;
        work.root_needles = mem::take(&mut owned.required_needles);
        let stripped = dag_ir_extract::extract_root_local_atoms(
            owned,
            item.spec.scoped_guards,
            &mut work.atoms_buf,
        );
        (root_hints, stripped)
    } else {
        let nested_hints = dag_ir_extract::extract_nested_filter_hints(&item.shape, ctx.max_kind);
        let stripped = dag_ir_extract::extract_nested_local_atoms(item.shape, &mut work.atoms_buf);
        (nested_hints, stripped)
    };
    let mut remaining_edges = mem::take(&mut shape.edges).into_vec();
    remaining_edges.reverse();
    ActiveLowerNode {
        shape,
        spec: item.spec,
        hints,
        remaining_edges,
        next_orig_idx: Count(0),
    }
}

/// Iteratively lower `root_shape` into `work`'s reusable arena and return [`LoweredNodeClause`].
pub(super) fn lower_node_clause(
    root_shape: CompiledShape,
    scoped_guards: ClauseScopedGuards,
    ctx: &LowerCtx<'_>,
    work: &mut LowerWork,
) -> Result<LoweredNodeClause, DirectCompileError> {
    work.nodes.clear();
    if work.nodes.capacity() > LOWER_SCRATCH_RETAIN_CAP {
        work.nodes.shrink_to(LOWER_SCRATCH_RETAIN_CAP);
    }
    work.queue.clear();
    if work.queue.capacity() > LOWER_SCRATCH_RETAIN_CAP {
        work.queue.shrink_to(LOWER_SCRATCH_RETAIN_CAP);
    }
    work.nodes.push(placeholder_shape_ir());
    work.pending_nodes = Count(1);
    work.root_needles = Box::new([]);
    let mut step = LowerWorkStep::Enter(LowerWorkItem {
        shape: root_shape,
        spec: LowerNodeSpec {
            slot_idx: IrNodeIdx(0),
            is_root: Flag::Raised,
            scoped_guards,
            export_caps: ExportCaps::Export,
            inside_stream_exists: Flag::Lowered,
        },
    });
    loop {
        match step {
            LowerWorkStep::Enter(item) => {
                step = LowerWorkStep::DrainEdges(enter_lower_node(item, ctx, work));
            }
            LowerWorkStep::DrainEdges(mut active) => {
                if let Some(edge) = active.remaining_edges.pop() {
                    let orig_edge_idx = match u16::try_from(active.next_orig_idx.0) {
                        Ok(val) => EdgeOrderIdx(val),
                        Err(..) => return Err(DirectCompileError::VmCapacityExceeded),
                    };
                    active.next_orig_idx.0 += 1;
                    active.hints.child_kind_atom_idx = lower_single_edge(
                        edge,
                        orig_edge_idx,
                        active.spec,
                        ctx,
                        &active.hints,
                        Count(work.atoms_buf.len()),
                        work,
                    )?;
                    step = LowerWorkStep::DrainEdges(active);
                } else {
                    finalize_active_lower_node(active, ctx, work)?;
                    match work.queue.pop() {
                        Some(next_item) => step = LowerWorkStep::Enter(next_item),
                        None => break,
                    }
                }
            }
        }
    }
    if work.pending_nodes.0 != 0 {
        return Err(DirectCompileError::InvalidCapture);
    }
    let nodes: Box<[ShapeIr]> = work.nodes.drain(..).collect();
    Ok(LoweredNodeClause {
        nodes,
        root_needles: mem::take(&mut work.root_needles),
    })
}

/// Build an empty placeholder root preserving `element` and `kinds` for post-lowering metadata.
fn placeholder_root(element: MatchElement, kinds: Box<[KindBits]>) -> CompiledShape {
    CompiledShape {
        element,
        kinds,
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

/// Lower every draft clause ONCE into [`ClauseIr`], lowering ALL in-DAG clauses natively into `NodeClauseIr`.
pub(super) fn lower_drafts_to_ir(
    drafts: &mut [DraftClause],
    inputs: &DagLowerInputs<'_>,
) -> Result<Vec<ClauseIr>, DirectCompileError> {
    let mut out = Vec::with_capacity(drafts.len());
    let mut work = LowerWork {
        nodes: Vec::with_capacity(8),
        pending_nodes: Count(0),
        queue: Vec::with_capacity(8),
        root_needles: Box::new([]),
        atoms_buf: Vec::with_capacity(8),
        fields_buf: Vec::with_capacity(8),
        kept_edges_buf: Vec::with_capacity(8),
        vm_edge_indices_buf: Vec::with_capacity(8),
    };
    for (idx, draft) in drafts.iter_mut().enumerate() {
        let screen_hints = dag_ir_extract::compute_screen_prune_hints(&draft.root);
        let track_anc_all = if draft.clause.anc_count_queries.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        let owner_dep_slots =
            pack_slots::compute_owner_dep_slots(&draft.clause.conditions, &draft.clause.or_groups);
        let extra = match inputs.extra_exported.get(draft.clause.rule.0) {
            Some(slice) => slice.as_ref(),
            None => &[],
        };
        let live_slots = pack_slots::compute_live_export_slots(&draft.clause, &draft.root, extra);
        let tuple_checks = pack_slots::extract_vm_tuple_checks(&mut draft.clause);
        let routed_in_dag = match inputs.in_dag.get(idx) {
            Some(&flag) => flag,
            None => Flag::Lowered,
        };
        if routed_in_dag == Flag::Lowered {
            out.push(ClauseIr::NonDag {
                screen_hints,
                live_slots,
                tuple_checks,
                owner_dep_slots,
                track_anc_all,
            });
            continue;
        }
        let can_capture_inline = if draft.clause.uses_index == Flag::Lowered
            && draft.clause.anc_count_queries.is_empty()
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let ctx = LowerCtx {
            node_kinds: inputs.node_kinds,
            max_kind: inputs.max_kind,
            multi_valued_fields: inputs.multi_valued_fields,
            live_slots: &live_slots,
            can_capture_inline,
            track_anc_all,
        };
        let preserved_kinds: Box<[KindBits]> = draft.root.kinds.iter().copied().collect();
        let placeholder = placeholder_root(draft.root.element, preserved_kinds);
        let root_owned = mem::replace(&mut draft.root, placeholder);
        let LoweredNodeClause {
            nodes,
            root_needles,
        } = lower_node_clause(root_owned, draft.clause.scoped_guards, &ctx, &mut work)?;
        out.push(ClauseIr::Node(Box::new(NodeClauseIr {
            nodes,
            can_capture_inline,
            screen_hints,
            root_needles,
            live_slots,
            tuple_checks,
            owner_dep_slots,
            track_anc_all,
        })));
    }
    Ok(out)
}
