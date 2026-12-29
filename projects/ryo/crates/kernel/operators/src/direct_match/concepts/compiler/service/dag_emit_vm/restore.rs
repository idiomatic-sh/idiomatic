//! Reconstruction of un-descended child `DagFieldRef` subtrees and VM live-in register analysis.

use super::super::dag_ir::{DagAtom, DagFieldRef, ShapeIr};
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactConst, CompiledFactTest, CompiledRegex, EdgeId, KeyOrderGuard,
    LineExact, OpSpellingFilter,
};
use crate::direct_match::concepts::vm_ir::trie::ChildScanFact;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape, MAX_VM_REGS};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Flag, KindBits};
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

/// Append one `CompiledFactTest` onto `shape.fact_tests`.
fn push_fact_test(shape: &mut CompiledShape, ft: CompiledFactTest) {
    let mut vec = mem::take(&mut shape.fact_tests).into_vec();
    vec.push(ft);
    shape.fact_tests = vec.into_boxed_slice();
}

/// Append one `CompiledEdge` onto `shape.edges`.
fn push_closed_edge(
    shape: &mut CompiledShape,
    navigation: Navigation,
    seal: Seal,
    target: CompiledShape,
) {
    let mut edges = mem::take(&mut shape.edges).into_vec();
    edges.push(CompiledEdge {
        id: EdgeId(0),
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
        row_independent: Flag::Raised,
        order_guard: KeyOrderGuard::Any,
        skip_descend_mask: KindMask::EMPTY,
    });
    shape.edges = edges.into_boxed_slice();
}

/// Push one compiled regex onto `shape.matches` (`expect_match == Raised`) or `shape.excludes`.
fn push_source_regex(shape: &mut CompiledShape, re: CompiledRegex, expect_match: Flag) {
    let target = if expect_match == Flag::Raised {
        &mut shape.matches
    } else {
        &mut shape.excludes
    };
    let mut vec = mem::take(target).into_vec();
    vec.push(re);
    *target = vec.into_boxed_slice();
}

/// Restore `DagAtom::FactExact` onto `shape.fact_tests`.
fn restore_fact_exact(
    shape: &mut CompiledShape,
    property: ryo_language::SyntaxProperty,
    words: Box<[Box<[u8]>]>,
) {
    let mut vec = words.into_vec();
    let (operator, expected) = if vec.len() == 1
        && let Some(only) = vec.pop()
    {
        (Comparison::Equal, CompiledFactConst::Bytes(only))
    } else {
        (
            Comparison::In,
            CompiledFactConst::ByteSet(vec.into_boxed_slice()),
        )
    };
    push_fact_test(
        shape,
        CompiledFactTest {
            property,
            operator,
            expected,
        },
    );
}

/// Restore one un-descended child's [`DagAtom`] onto `shape` (exhaustive, zero wildcards).
fn restore_atom_to_shape(atom: DagAtom, shape: &mut CompiledShape) {
    match atom {
        DagAtom::ScopedGuards(_) => {}
        DagAtom::Tag(tag) => shape.tags = Box::new([tag]),
        DagAtom::OpExact(words) => shape.op_spellings = OpSpellingFilter::OneOf(words),
        DagAtom::SourceExact(words) => {
            let mut vec = mem::take(&mut shape.source_one_of).into_vec();
            vec.push(words);
            shape.source_one_of = vec.into_boxed_slice();
        }
        DagAtom::SourceNotIn(words) => {
            let mut vec = mem::take(&mut shape.exclude_source_one_of).into_vec();
            vec.extend(words.into_vec());
            shape.exclude_source_one_of = vec.into_boxed_slice();
        }
        DagAtom::SourcePrefix { prefix, positive } => {
            push_source_regex(shape, CompiledRegex::StartsWith(prefix), positive);
        }
        DagAtom::SourceRegex {
            regex,
            expect_match,
        } => push_source_regex(shape, regex, expect_match),
        DagAtom::FactExact { property, words } => restore_fact_exact(shape, property, words),
        DagAtom::FactZero(property) => push_fact_test(
            shape,
            CompiledFactTest {
                property,
                operator: Comparison::Equal,
                expected: CompiledFactConst::Number(0),
            },
        ),
        DagAtom::FactNotIn { property, excluded } => push_fact_test(
            shape,
            CompiledFactTest {
                property,
                operator: Comparison::NotIn,
                expected: CompiledFactConst::ByteSet(excluded),
            },
        ),
        DagAtom::FactRegex {
            property,
            regex,
            expect_match,
        } => push_fact_test(
            shape,
            CompiledFactTest {
                property,
                operator: if expect_match == Flag::Raised {
                    Comparison::Matches
                } else {
                    Comparison::Excludes
                },
                expected: CompiledFactConst::Regex(Box::new(regex)),
            },
        ),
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
            push_closed_edge(shape, Navigation::Child, seal, target);
        }
        DagAtom::ParentKindOnly(kinds) => {
            push_closed_edge(
                shape,
                Navigation::Parent,
                Seal::Exists,
                empty_node_shape(kinds),
            );
        }
        DagAtom::AbsentField(field) => {
            push_closed_edge(
                shape,
                Navigation::Field(field),
                Seal::Absent,
                empty_node_shape(Box::new([])),
            );
        }
    }
}

/// Pending reconstruction frame on the iterative work stack of [`reconstruct_field_edge`].
struct ReconstructFrame {
    /// Edge metadata wrapped around `vm_shape` once `sub_fields` finish rebuilding.
    field_ref: DagFieldRef,
    /// Partially restored target shape for `field_ref`.
    vm_shape: CompiledShape,
    /// Remaining un-rebuilt child `DagFieldRef`s (processed in reverse order).
    remaining: Vec<DagFieldRef>,
    /// Rebuilt child edges accumulated in original order.
    rebuilt: Vec<CompiledEdge>,
}

/// Start one iterative reconstruction frame for `field_ref`, restoring its `DagAtom`s.
fn open_reconstruct_frame(nodes: &mut [ShapeIr], field_ref: DagFieldRef) -> ReconstructFrame {
    let idx = usize::from(field_ref.child_idx);
    let (atoms, sub_fields, mut vm_shape): (Box<[DagAtom]>, Box<[DagFieldRef]>, CompiledShape) =
        match nodes.get_mut(idx) {
            Some(node) => (
                mem::take(&mut node.atoms),
                mem::take(&mut node.dag_fields),
                mem::replace(&mut node.vm_shape, empty_node_shape(Box::new([]))),
            ),
            None => (
                Box::new([]),
                Box::new([]),
                empty_node_shape(field_ref.kinds.clone()),
            ),
        };
    for atom in atoms.into_vec() {
        restore_atom_to_shape(atom, &mut vm_shape);
    }
    let mut remaining = sub_fields.into_vec();
    remaining.reverse();
    let rebuilt = Vec::with_capacity(remaining.len() + vm_shape.edges.len());
    ReconstructFrame {
        field_ref,
        vm_shape,
        remaining,
        rebuilt,
    }
}

/// Iteratively reconstruct an un-descended [`DagFieldRef`] subtree back into a [`CompiledEdge`].
pub(super) fn reconstruct_field_edge(
    nodes: &mut [ShapeIr],
    root_ref: &DagFieldRef,
) -> CompiledEdge {
    let mut stack = vec![open_reconstruct_frame(nodes, root_ref.clone())];
    loop {
        let Some(top) = stack.last_mut() else {
            return CompiledEdge {
                id: root_ref.edge_id,
                navigation: Navigation::Field(root_ref.field),
                through: EdgePath::Direct,
                seal: root_ref.seal,
                key: EdgeKey::Unkeyed,
                target: empty_node_shape(root_ref.kinds.clone()),
                row_independent: root_ref.row_independent,
                order_guard: root_ref.order_guard,
                skip_descend_mask: root_ref.skip_descend_mask,
            };
        };
        if let Some(next_child) = top.remaining.pop() {
            stack.push(open_reconstruct_frame(nodes, next_child));
            continue;
        }
        let Some(mut frame) = stack.pop() else {
            continue;
        };
        if !frame.rebuilt.is_empty() {
            frame
                .rebuilt
                .extend(mem::take(&mut frame.vm_shape.edges).into_vec());
            frame.vm_shape.edges = frame.rebuilt.into_boxed_slice();
        }
        let edge = CompiledEdge {
            id: frame.field_ref.edge_id,
            navigation: Navigation::Field(frame.field_ref.field),
            through: EdgePath::Direct,
            seal: frame.field_ref.seal,
            key: EdgeKey::Unkeyed,
            target: frame.vm_shape,
            row_independent: frame.field_ref.row_independent,
            order_guard: frame.field_ref.order_guard,
            skip_descend_mask: frame.field_ref.skip_descend_mask,
        };
        if let Some(parent) = stack.last_mut() {
            parent.rebuilt.push(edge);
        } else {
            return edge;
        }
    }
}

/// One outgoing edge of a `ShapeIr` node merged back into exact `edge_order.rs` topological order.
pub(super) enum MergedEdge {
    /// Always-descended `DagFieldRef` child node to recurse into inline.
    ValidField(u16),
    /// VM edge (`vm_shape.edges` or reconstructed unconsumed `DagFieldRef`) emitted via `VmEdgeEmitter`.
    VmEdge(Box<CompiledEdge>),
}

/// Extract and sort `node_idx`'s outgoing edges into exact `edge_order.rs` topological order.
pub(super) fn collect_ordered_node_edges(
    nodes: &mut [ShapeIr],
    node_idx: usize,
    valid: u64,
    stream_fields: u64,
    own_edges: Box<[CompiledEdge]>,
    orig_vm_indices: &[u16],
) -> Vec<(u16, MergedEdge)> {
    let dag_fields = match nodes.get_mut(node_idx) {
        Some(node) => mem::take(&mut node.dag_fields),
        None => Box::new([]),
    };
    let mut ordered: Vec<(u16, MergedEdge)> =
        Vec::with_capacity(dag_fields.len() + orig_vm_indices.len());
    for edge in dag_fields.into_vec() {
        let cidx = usize::from(edge.child_idx);
        if (valid & (1_u64 << cidx)) != 0 {
            if (stream_fields & (1_u64 << cidx)) != 0 {
                ordered.push((edge.orig_edge_idx, MergedEdge::ValidField(edge.child_idx)));
            }
        } else {
            let orig = edge.orig_edge_idx;
            let rebuilt = reconstruct_field_edge(nodes, &edge);
            ordered.push((orig, MergedEdge::VmEdge(Box::new(rebuilt))));
        }
    }
    for (vm_edge, &orig_idx) in own_edges.into_vec().into_iter().zip(orig_vm_indices) {
        ordered.push((orig_idx, MergedEdge::VmEdge(Box::new(vm_edge))));
    }
    ordered.sort_unstable_by_key(|(orig_idx, _)| *orig_idx);
    ordered
}

/// Return a bitmask of VM registers (`0..MAX_VM_REGS`) read before being written in `ops`.
pub(super) fn collect_live_in_regs(ops: &[VmOp]) -> u32 {
    let mut read_mask = 0_u32;
    let mut written_mask = 0_u32;
    let mut mark_read = |reg: u8, written: u32| {
        if usize::from(reg) < MAX_VM_REGS {
            let bit = 1_u32 << u32::from(reg);
            if (written & bit) == 0 {
                read_mask |= bit;
            }
        }
    };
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
            | VmOp::CapturePattern { reg, .. } => mark_read(*reg, written_mask),
            VmOp::CheckJoin { self_reg, .. } => mark_read(*self_reg, written_mask),
            VmOp::FieldNode { src, dst, .. } | VmOp::ParentNode { src, dst, .. } => {
                mark_read(*src, written_mask);
                if usize::from(*dst) < MAX_VM_REGS {
                    written_mask |= 1_u32 << u32::from(*dst);
                }
            }
            VmOp::FieldNodeMulti(data)
            | VmOp::ParentNodeMulti(data)
            | VmOp::NearestNode(data)
            | VmOp::AncestorNode(data) => {
                mark_read(data.src, written_mask);
                if usize::from(data.dst) < MAX_VM_REGS {
                    written_mask |= 1_u32 << u32::from(data.dst);
                }
            }
            VmOp::SemanticEdge(data) => {
                mark_read(data.src, written_mask);
                if usize::from(data.dst) < MAX_VM_REGS {
                    written_mask |= 1_u32 << u32::from(data.dst);
                }
            }
            VmOp::ChildAxis(data) => {
                mark_read(data.src, written_mask);
                if usize::from(data.dst) < MAX_VM_REGS {
                    written_mask |= 1_u32 << u32::from(data.dst);
                }
            }
            VmOp::DescendantAxis(data) => {
                mark_read(data.src, written_mask);
                if usize::from(data.dst) < MAX_VM_REGS {
                    written_mask |= 1_u32 << u32::from(data.dst);
                }
            }
            VmOp::SiblingAxis(data) => {
                mark_read(data.src, written_mask);
                if usize::from(data.dst) < MAX_VM_REGS {
                    written_mask |= 1_u32 << u32::from(data.dst);
                }
            }
            VmOp::CheckTupleSet(_) | VmOp::EndSub | VmOp::Emit => {}
        }
    }
    read_mask
}
