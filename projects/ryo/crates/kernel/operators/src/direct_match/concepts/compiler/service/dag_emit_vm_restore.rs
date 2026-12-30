//! Reconstruction of un-descended child `DagFieldEdge` subtrees, subtree frame opening, and live-in register analysis.

use super::{classify, vm};
use crate::direct_match::concepts::compiler_dag_ir::schema::{DagAtom, DagFieldEdge, ShapeIr};
use crate::direct_match::concepts::compiler_dag_ir::types::{
    EdgeOrderIdx, FieldNodeMask, IrNodeIdx,
};
use crate::direct_match::concepts::compiler_shape::types::{ByteBox, WordList};
use crate::direct_match::concepts::compiler_vm::constants::NO_VM_REG;
use crate::direct_match::concepts::compiler_vm::schema::{
    MergedEdge, NodeAtomRestoreBuf, NodeVmEmitState, OrderedMergedEdge, ResumeVmEmitState,
    SubtreeEmitFrame,
};
use crate::direct_match::concepts::compiler_vm::types::{LiveRegMask, VmReg, VmRootStep};
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactConst, CompiledFactTest, CompiledRegex, EdgeId, KeyOrderGuard,
    LineExact, OpSpellingFilter, SlotTarget,
};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::concepts::vm_trie::schema::ChildScanFact;
use crate::direct_match::errors::DirectCompileError;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Count, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, Navigation, Seal,
};
use std::mem;

/// Create an empty node-only `CompiledShape` skeleton for restoring closed `DagAtom` edges.
pub(super) fn empty_node_shape(kinds: Box<[KindBits]>) -> CompiledShape {
    let kind_mask = if kinds.is_empty() {
        TokenSelection::All
    } else {
        let mut mask = KindMask::EMPTY;
        mask.extend(kinds.iter().copied());
        TokenSelection::Only(mask)
    };
    CompiledShape {
        element: MatchElement::Node,
        kinds,
        kind_mask,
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

/// Build a closed direct `CompiledEdge` restored from a `DagAtom`.
fn make_closed_edge(navigation: Navigation, seal: Seal, target: CompiledShape) -> CompiledEdge {
    CompiledEdge {
        id: EdgeId(0),
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
        row_independent: Flag::Raised,
        order_guard: KeyOrderGuard::Any,
        skip_descend_mask: KindMask::EMPTY,
    }
}

/// Construct a `CompiledFactTest` from a restored `DagAtom::FactExact` word list.
fn make_fact_exact_test(property: SyntaxProperty, words: WordList) -> CompiledFactTest {
    let mut vec = words.0.into_vec();
    let (operator, expected) = if vec.len() == 1
        && let Some(only) = vec.pop()
    {
        (Comparison::Equal, CompiledFactConst::Bytes(only))
    } else {
        (
            Comparison::In,
            CompiledFactConst::ByteSet(vec.into_iter().collect()),
        )
    };
    CompiledFactTest {
        property,
        operator,
        expected,
    }
}

/// Append one restored [`DagAtom`] onto `buf` and scalar fields of `shape` (exhaustive, zero wildcards).
pub(super) fn push_atom_into_restore_buf(
    atom: DagAtom,
    buf: &mut NodeAtomRestoreBuf,
    shape: CompiledShape,
) -> CompiledShape {
    let mut shape = shape;
    match atom {
        DagAtom::ScopedGuards(_) => {}
        DagAtom::Tag(tag) => shape.tags = Box::new([tag]),
        DagAtom::OpExact(words) => shape.op_spellings = OpSpellingFilter::OneOf(words.0),
        DagAtom::SourceExact(words) => buf.source_one_of.push(words),
        DagAtom::SourceNotIn(words) => {
            buf.exclude_source
                .extend(words.0.into_vec().into_iter().map(ByteBox));
        }
        DagAtom::SourcePrefix { prefix, positive } => {
            let re = CompiledRegex::StartsWith(prefix.0);
            if positive == Flag::Raised {
                buf.matches.push(re);
            } else {
                buf.excludes.push(re);
            }
        }
        DagAtom::SourceRegex {
            regex,
            expect_match,
        } => {
            if expect_match == Flag::Raised {
                buf.matches.push(regex);
            } else {
                buf.excludes.push(regex);
            }
        }
        DagAtom::FactExact { property, words } => {
            buf.fact_tests.push(make_fact_exact_test(property, words));
        }
        DagAtom::FactZero(property) => buf.fact_tests.push(CompiledFactTest {
            property,
            operator: Comparison::Equal,
            expected: CompiledFactConst::Number(0),
        }),
        DagAtom::FactNotIn { property, excluded } => buf.fact_tests.push(CompiledFactTest {
            property,
            operator: Comparison::NotIn,
            expected: CompiledFactConst::ByteSet(excluded.0),
        }),
        DagAtom::FactRegex {
            property,
            regex,
            expect_match,
        } => buf.fact_tests.push(CompiledFactTest {
            property,
            operator: if expect_match == Flag::Raised {
                Comparison::Matches
            } else {
                Comparison::Excludes
            },
            expected: CompiledFactConst::Regex(Box::new(regex)),
        }),
        DagAtom::ClosedChildScan {
            fact,
            expect_exists,
            raw_kinds,
            ..
        } => {
            let mut target = empty_node_shape(raw_kinds);
            if let ChildScanFact::Borrowed(ft) = fact {
                target.fact_tests = Box::new([*ft]);
            }
            let seal = if expect_exists == Flag::Raised {
                Seal::Exists
            } else {
                Seal::Absent
            };
            buf.closed_edges
                .push(make_closed_edge(Navigation::Child, seal, target));
        }
        DagAtom::ParentKindOnly(kinds) => {
            buf.closed_edges.push(make_closed_edge(
                Navigation::Parent,
                Seal::Exists,
                empty_node_shape(kinds),
            ));
        }
        DagAtom::AbsentField(field) => {
            buf.closed_edges.push(make_closed_edge(
                Navigation::Field(field),
                Seal::Absent,
                empty_node_shape(Box::new([])),
            ));
        }
    }
    shape
}

/// Seed `buf` with `shape`'s existing vec-backed collections before restoring `DagAtom`s.
pub(super) fn seed_restore_buf(
    buf: &mut NodeAtomRestoreBuf,
    mut shape: CompiledShape,
) -> CompiledShape {
    buf.fact_tests
        .extend(mem::take(&mut shape.fact_tests).into_vec());
    buf.closed_edges
        .extend(mem::take(&mut shape.edges).into_vec());
    buf.matches.extend(mem::take(&mut shape.matches).into_vec());
    buf.excludes
        .extend(mem::take(&mut shape.excludes).into_vec());
    buf.source_one_of.extend(
        mem::take(&mut shape.source_one_of)
            .into_vec()
            .into_iter()
            .map(WordList),
    );
    buf.exclude_source.extend(
        mem::take(&mut shape.exclude_source_one_of)
            .into_vec()
            .into_iter()
            .map(ByteBox),
    );
    shape
}

/// Flush restored collections from `buf` back onto `shape`, leaving `buf` empty with capacity retained.
pub(super) fn flush_restore_buf(
    buf: &mut NodeAtomRestoreBuf,
    mut shape: CompiledShape,
) -> CompiledShape {
    shape.fact_tests = buf.fact_tests.drain(..).collect();
    shape.edges = buf.closed_edges.drain(..).collect();
    shape.matches = buf.matches.drain(..).collect();
    shape.excludes = buf.excludes.drain(..).collect();
    shape.source_one_of = buf.source_one_of.drain(..).map(|wl| wl.0).collect();
    shape.exclude_source_one_of = buf.exclude_source.drain(..).map(|bb| bb.0).collect();
    shape
}

/// Restore all `DagAtom`s across every node whose bit is raised in `subtree_mask` in one flat pass.
pub(super) fn restore_subtree_atoms(nodes: &mut [ShapeIr], subtree_mask: FieldNodeMask) {
    let mut buf = NodeAtomRestoreBuf {
        fact_tests: Vec::with_capacity(8),
        closed_edges: Vec::with_capacity(8),
        matches: Vec::with_capacity(4),
        excludes: Vec::with_capacity(4),
        source_one_of: Vec::with_capacity(4),
        exclude_source: Vec::with_capacity(4),
    };
    let mut next_idx = 0_usize;
    let mut active_idx = usize::MAX;
    let mut active_shape = empty_node_shape(Box::new([]));
    let mut cur_atoms: Vec<DagAtom> = Vec::new();
    while next_idx < nodes.len() || active_idx != usize::MAX {
        if let Some(atom) = cur_atoms.pop() {
            active_shape = push_atom_into_restore_buf(atom, &mut buf, active_shape);
            continue;
        }
        if active_idx != usize::MAX {
            let finished = flush_restore_buf(&mut buf, active_shape);
            if let Some(node) = nodes.get_mut(active_idx) {
                node.vm_shape = finished;
            }
            active_shape = empty_node_shape(Box::new([]));
            active_idx = usize::MAX;
        }
        if next_idx < nodes.len() {
            let idx = next_idx;
            next_idx += 1;
            if idx < 64
                && (subtree_mask.0 & (1_u64 << idx)) != 0
                && let Some(node) = nodes.get_mut(idx)
                && !node.atoms.is_empty()
            {
                let taken_shape = mem::replace(&mut node.vm_shape, empty_node_shape(Box::new([])));
                active_shape = seed_restore_buf(&mut buf, taken_shape);
                cur_atoms = mem::take(&mut node.atoms).into_vec();
                cur_atoms.reverse();
                active_idx = idx;
            }
        }
    }
}

/// Rebuild all nested `dag_fields` edges bottom-up across `subtree_mask` in reverse topological order.
pub(super) fn rebuild_subtree_edges(nodes: &mut [ShapeIr], subtree_mask: FieldNodeMask) {
    let mut rebuilt_buf: Vec<CompiledEdge> = Vec::with_capacity(8);
    let mut cur_fields: Vec<DagFieldEdge> = Vec::new();
    let mut next_rev = nodes.len();
    let mut active_idx = usize::MAX;
    while next_rev > 0 || active_idx != usize::MAX {
        if let Some(field_edge) = cur_fields.pop() {
            let target = match nodes.get_mut(usize::from(field_edge.child_idx.0)) {
                Some(child) => mem::replace(&mut child.vm_shape, empty_node_shape(Box::new([]))),
                None => empty_node_shape(field_edge.kinds),
            };
            rebuilt_buf.push(CompiledEdge {
                id: field_edge.edge_id,
                navigation: Navigation::Field(field_edge.field),
                through: EdgePath::Direct,
                seal: field_edge.seal,
                key: EdgeKey::Unkeyed,
                target,
                row_independent: field_edge.row_independent,
                order_guard: field_edge.order_guard,
                skip_descend_mask: field_edge.skip_descend_mask,
            });
            continue;
        }
        if active_idx != usize::MAX {
            if let Some(node) = nodes.get_mut(active_idx) {
                rebuilt_buf.extend(mem::take(&mut node.vm_shape.edges).into_vec());
                node.vm_shape.edges = rebuilt_buf.drain(..).collect();
            }
            active_idx = usize::MAX;
        }
        if next_rev > 0 {
            next_rev -= 1;
            let idx = next_rev;
            if idx < 64
                && (subtree_mask.0 & (1_u64 << idx)) != 0
                && let Some(node) = nodes.get_mut(idx)
                && !node.dag_fields.is_empty()
            {
                cur_fields = mem::take(&mut node.dag_fields).into_vec();
                cur_fields.reverse();
                active_idx = idx;
            }
        }
    }
}

/// Extract and sort `node_idx`'s outgoing edges into exact `edge_order.rs` topological order.
pub(super) fn collect_ordered_node_edges(
    nodes: &mut [ShapeIr],
    node_idx: IrNodeIdx,
    valid: FieldNodeMask,
    stream_fields: FieldNodeMask,
    own_edges: Box<[CompiledEdge]>,
    orig_vm_indices: &[EdgeOrderIdx],
) -> Vec<OrderedMergedEdge> {
    let dag_fields = match nodes.get_mut(usize::from(node_idx.0)) {
        Some(node) => mem::take(&mut node.dag_fields),
        None => Box::new([]),
    };
    let mut subtree_mask = 0_u64;
    for edge in &dag_fields {
        let cidx = usize::from(edge.child_idx.0);
        if (valid.0 & (1_u64 << cidx)) == 0 {
            subtree_mask |= 1_u64 << cidx;
        }
    }
    if subtree_mask != 0 {
        for (idx, edge) in nodes
            .iter()
            .enumerate()
            .flat_map(|(i, n)| n.dag_fields.iter().map(move |e| (i, e)))
        {
            if idx < 64 && (subtree_mask & (1_u64 << idx)) != 0 {
                subtree_mask |= 1_u64 << edge.child_idx.0;
            }
        }
        restore_subtree_atoms(nodes, FieldNodeMask(subtree_mask));
        rebuild_subtree_edges(nodes, FieldNodeMask(subtree_mask));
    }
    let mut ordered: Vec<OrderedMergedEdge> =
        Vec::with_capacity(dag_fields.len() + orig_vm_indices.len());
    for edge in dag_fields.into_vec() {
        let cidx = usize::from(edge.child_idx.0);
        if (valid.0 & (1_u64 << cidx)) != 0 {
            if (stream_fields.0 & (1_u64 << cidx)) != 0 {
                ordered.push(OrderedMergedEdge {
                    orig_edge_idx: edge.orig_edge_idx,
                    edge: MergedEdge::ValidField(edge.child_idx),
                });
            }
        } else {
            let target = match nodes.get_mut(cidx) {
                Some(child) => mem::replace(&mut child.vm_shape, empty_node_shape(Box::new([]))),
                None => empty_node_shape(edge.kinds),
            };
            let rebuilt = CompiledEdge {
                id: edge.edge_id,
                navigation: Navigation::Field(edge.field),
                through: EdgePath::Direct,
                seal: edge.seal,
                key: EdgeKey::Unkeyed,
                target,
                row_independent: edge.row_independent,
                order_guard: edge.order_guard,
                skip_descend_mask: edge.skip_descend_mask,
            };
            ordered.push(OrderedMergedEdge {
                orig_edge_idx: edge.orig_edge_idx,
                edge: MergedEdge::VmEdge(Box::new(rebuilt)),
            });
        }
    }
    for (vm_edge, &orig_idx) in own_edges.into_vec().into_iter().zip(orig_vm_indices) {
        ordered.push(OrderedMergedEdge {
            orig_edge_idx: orig_idx,
            edge: MergedEdge::VmEdge(Box::new(vm_edge)),
        });
    }
    ordered.sort_unstable_by_key(|item| item.orig_edge_idx);
    ordered
}

/// Find the first merged edge position that depends on or exports a capture slot.
fn first_cap_dep_pos(ordered: &[OrderedMergedEdge]) -> Count {
    let mut pos = ordered.len();
    for (idx, item) in ordered.iter().enumerate() {
        let dep = match &item.edge {
            MergedEdge::ValidField(_) => true,
            MergedEdge::VmEdge(edge) => {
                !matches!(edge.key, EdgeKey::Unkeyed)
                    || edge.row_independent == Flag::Lowered
                    || (classify::bind_seal(edge.seal) == Flag::Raised
                        && edge.target.has_captures == Flag::Raised)
            }
        };
        if dep {
            pos = idx;
            break;
        }
    }
    Count(pos)
}

/// Open one iterative [`SubtreeEmitFrame`] for `node_idx` by emitting its local checks and sorting edges.
pub(super) fn open_subtree_emit_frame(
    state: &mut ResumeVmEmitState,
    node_idx: IrNodeIdx,
) -> Result<SubtreeEmitFrame, DirectCompileError> {
    let idx = usize::from(node_idx.0);
    let Some(node) = state.nodes.get_mut(idx) else {
        return Err(DirectCompileError::InvalidCapture);
    };
    let orig_vm_indices = mem::take(&mut node.orig_vm_edge_indices);
    let whole_cap = node.whole_capture;
    let pre_captured = if state.valid.0 != 0
        && state.can_capture_inline == Flag::Raised
        && matches!(whole_cap, SlotTarget::Slot(_))
    {
        node.vm_shape.capture = CaptureMode::Local;
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let own_shape = mem::replace(&mut node.vm_shape, empty_node_shape(Box::new([])));
    let NodeVmEmitState {
        mut own_shape,
        orig_vm_indices,
        whole_cap,
        pre_captured,
    } = NodeVmEmitState {
        own_shape,
        orig_vm_indices,
        whole_cap,
        pre_captured,
    };
    let own_edges = mem::take(&mut own_shape.edges);
    let mut ordered = collect_ordered_node_edges(
        &mut state.nodes,
        node_idx,
        state.valid,
        state.acc.stream_fields,
        own_edges,
        &orig_vm_indices,
    );
    let assigned_reg = match state.acc.node_regs.get(idx) {
        Some(&reg) => reg,
        None => NO_VM_REG,
    };
    let step = if node_idx.0 == 0 {
        VmRootStep::Root
    } else {
        VmRootStep::Nested
    };
    if assigned_reg != NO_VM_REG {
        own_shape = vm::emit_shape_checks(&mut state.builder, own_shape, assigned_reg, step)?;
    }
    let bound_slot = match own_shape.capture {
        CaptureMode::Project => SlotTarget::Slot(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => SlotTarget::Slot(slot),
        CaptureMode::Local => SlotTarget::Absent,
    };
    let has_cap_pattern = !matches!(own_shape.capture_pattern, CapturePattern::Whole);
    let first_cap_dep = first_cap_dep_pos(&ordered);
    let effective_anchor =
        if has_cap_pattern || own_shape.element != MatchElement::Node || step != VmRootStep::Root {
            SlotTarget::Absent
        } else if matches!(bound_slot, SlotTarget::Slot(_)) {
            bound_slot
        } else if pre_captured == Flag::Raised && node_idx.0 == 0 {
            whole_cap
        } else {
            SlotTarget::Absent
        };
    ordered.reverse();
    Ok(SubtreeEmitFrame {
        own_shape,
        assigned_reg,
        bound_slot,
        effective_anchor,
        first_cap_dep,
        next_pos: Count(0),
        remaining: ordered,
        next_slots: Count(state.acc.slots.len()),
        emitted_cap: Flag::Lowered,
    })
}

/// Update `read_mask` if `reg` is read before being written in `written_mask`.
fn mark_live_read(read_mask: LiveRegMask, written_mask: LiveRegMask, reg: VmReg) -> LiveRegMask {
    if usize::from(reg.0) < MAX_VM_REGS {
        let bit = 1_u32 << u32::from(reg.0);
        if (written_mask.0 & bit) == 0 {
            return LiveRegMask(read_mask.0 | bit);
        }
    }
    read_mask
}

/// Update `written_mask` when `dst` is written by an axis op.
fn mark_reg_written(written_mask: LiveRegMask, dst: VmReg) -> LiveRegMask {
    if usize::from(dst.0) < MAX_VM_REGS {
        return LiveRegMask(written_mask.0 | (1_u32 << u32::from(dst.0)));
    }
    written_mask
}

/// Return a bitmask of VM registers (`0..MAX_VM_REGS`) read before being written in `ops`.
pub(super) fn collect_live_in_regs(ops: &[VmOp]) -> LiveRegMask {
    let mut read_mask = LiveRegMask(0);
    let mut written_mask = LiveRegMask(0);
    for op in ops {
        match op {
            VmOp::CheckPrefix { reg, .. }
            | VmOp::ExcludePrefix { reg, .. }
            | VmOp::CheckFact { reg, .. }
            | VmOp::CheckFactOr { reg, .. }
            | VmOp::CheckFieldIndex { reg, .. }
            | VmOp::CheckTag { reg, .. }
            | VmOp::CheckOp { reg, .. }
            | VmOp::CheckSource { reg, .. }
            | VmOp::CheckLine { reg, .. }
            | VmOp::CheckRegex { reg, .. }
            | VmOp::CaptureWhole { reg, .. }
            | VmOp::CapturePattern { reg, .. } => {
                read_mask = mark_live_read(read_mask, written_mask, VmReg(*reg));
            }
            VmOp::CheckJoin { self_reg, .. } => {
                read_mask = mark_live_read(read_mask, written_mask, VmReg(*self_reg));
            }
            VmOp::FieldNode { src, dst, .. } | VmOp::ParentNode { src, dst, .. } => {
                read_mask = mark_live_read(read_mask, written_mask, VmReg(*src));
                written_mask = mark_reg_written(written_mask, VmReg(*dst));
            }
            VmOp::FieldNodeMulti(data)
            | VmOp::ParentNodeMulti(data)
            | VmOp::NearestNode(data)
            | VmOp::AncestorNode(data) => {
                read_mask = mark_live_read(read_mask, written_mask, VmReg(data.src));
                written_mask = mark_reg_written(written_mask, VmReg(data.dst));
            }
            VmOp::SemanticEdge(data) => {
                read_mask = mark_live_read(read_mask, written_mask, VmReg(data.src));
                written_mask = mark_reg_written(written_mask, VmReg(data.dst));
            }
            VmOp::ChildAxis(data) => {
                read_mask = mark_live_read(read_mask, written_mask, VmReg(data.src));
                written_mask = mark_reg_written(written_mask, VmReg(data.dst));
            }
            VmOp::DescendantAxis(data) => {
                read_mask = mark_live_read(read_mask, written_mask, VmReg(data.src));
                written_mask = mark_reg_written(written_mask, VmReg(data.dst));
            }
            VmOp::SiblingAxis(data) => {
                read_mask = mark_live_read(read_mask, written_mask, VmReg(data.src));
                written_mask = mark_reg_written(written_mask, VmReg(data.dst));
            }
            VmOp::CheckTupleSet(_) | VmOp::EndSub | VmOp::Emit => {}
        }
    }
    read_mask
}
