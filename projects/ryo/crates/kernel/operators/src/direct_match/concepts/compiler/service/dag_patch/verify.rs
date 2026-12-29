//! Pure prefix-verification, liveness, and path-lookup helpers for `dag_patch`.

use super::super::super::types::local::{DagStepKind, VmOpMap};
use super::super::super::types::{DagPathNode, NO_DAG_PATH, PendingChildSplit};
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, CompiledFactConst, CompiledFactTest, EdgeId, InlineKinds, KIND_WILDCARD,
    KindFilter, OpSpellingFilter,
};
use crate::direct_match::concepts::vm_ir::trie::MAX_DAG_RESUME_NODES;
use crate::direct_match::schema::internal::MAX_VM_REGS;
use ryo_language::{FieldCode, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

/// Lookup outcome for a compile-time `(op_pc, EdgeId)` mapping.
#[derive(Clone, Copy)]
pub(super) enum OpEdgeLookup {
    /// Opcode had no recorded edge mapping.
    Absent,
    /// Exact edge identifier recorded for the opcode.
    Found(EdgeId),
}

/// Lookup outcome mapping a fact property to a `PendingChildSplit`.
#[derive(Clone, Copy)]
enum PendingSplitLookup {
    /// Property is not tracked by trie splits.
    Absent,
    /// Matching trie split kind.
    Found(PendingChildSplit),
}

/// Optional property uniqueness guard for local fact-check verification.
#[derive(Clone, Copy)]
enum FactUniqueGuard {
    /// No fact uniqueness check required (non-fact local split).
    None,
    /// Verify that `(reg, prop)` appears at most once in `ops`.
    Single(SyntaxProperty),
}

/// Unpacked metadata for a candidate prefix `VmOp::FieldNode` / `VmOp::FieldNodeMulti`.
#[derive(Clone, Copy)]
pub(super) struct FieldOpView {
    /// Source register holding parent node.
    pub(super) src: u8,
    /// Destination register receiving field child.
    pub(super) dst: u8,
    /// Field code navigated.
    pub(super) field: FieldCode,
    /// Sub-block instruction count.
    pub(super) sub_len: u16,
    /// Axis quantifier execution strategy.
    pub(super) exec: AxisExec,
    /// Ancestor tracking policy.
    pub(super) anc: AncScope,
    /// Raised iff the VM kind filter accepts any kind (`KindFilter::Any`).
    pub(super) kind_is_any: Flag,
}

/// Outcome of unpacking a field axis VM opcode.
#[derive(Clone, Copy)]
pub(super) enum FieldOpMatch {
    /// Opcode is not a direct field axis.
    Other,
    /// Unpacked direct field axis metadata.
    Field(FieldOpView),
}

/// Outcome of interning a trail index into `DagResumeSpec::trail_indices`.
#[derive(Clone, Copy)]
pub(super) enum InternedTrail {
    /// Exceeded `MAX_DAG_RESUME_NODES` inline capacity.
    Full,
    /// Assigned dense node index (`0..MAX_DAG_RESUME_NODES`).
    At(u8),
}

/// Outcome of searching a DAG path for a matching `FieldEdge` before any `ChildKindBarrier`.
#[derive(Clone, Copy)]
pub(super) enum FieldStepLookup {
    /// No matching field edge before a `ChildKindBarrier`.
    Absent,
    /// Matched field edge target trail index and `TrieNode::Field` arena index.
    Found {
        /// `DagTrail` index holding the matched child node.
        trail_idx: u8,
        /// Arena index of the `TrieNode::Field` node.
        trie_node_idx: u32,
    },
}

/// Look up the exact `EdgeId` recorded for `pc` in a sorted `(pc, EdgeId)` table.
pub(super) fn lookup_op_edge(table: &[(u16, EdgeId)], pc: usize) -> OpEdgeLookup {
    let Ok(pc_u16) = u16::try_from(pc) else {
        return OpEdgeLookup::Absent;
    };
    let Ok(idx) = table.binary_search_by_key(&pc_u16, |&(op_pc, _)| op_pc) else {
        return OpEdgeLookup::Absent;
    };
    match table.get(idx) {
        Some(&(_, id)) => OpEdgeLookup::Found(id),
        None => OpEdgeLookup::Absent,
    }
}

/// Report whether every remaining instruction in `ops[start..]` is strictly `EndSub` or `Emit`.
pub(super) fn rest_only_end_or_emit(ops: &[VmOp], start: usize) -> Flag {
    let ok = ops.get(start..).is_some_and(|tail| {
        tail.iter()
            .all(|op| matches!(op, VmOp::EndSub | VmOp::Emit))
    });
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Count how many fact-check instructions in `ops` test `(reg, prop)`.
fn count_fact_ops_for_reg_prop(ops: &[VmOp], reg: u8, prop: SyntaxProperty) -> usize {
    let mut count = 0_usize;
    for op in ops {
        let hit = match op {
            VmOp::CheckFact { reg: op_reg, test } => *op_reg == reg && test.property == prop,
            VmOp::FieldNode { .. }
            | VmOp::FieldNodeMulti(_)
            | VmOp::ParentNode { .. }
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::CaptureWhole { .. }
            | VmOp::CapturePattern { .. }
            | VmOp::CheckPrefix { .. }
            | VmOp::ExcludePrefix { .. }
            | VmOp::CheckFactOr { .. }
            | VmOp::CheckFieldIndex { .. }
            | VmOp::CheckTag { .. }
            | VmOp::CheckOp { .. }
            | VmOp::CheckSource { .. }
            | VmOp::CheckLine { .. }
            | VmOp::CheckRegex { .. }
            | VmOp::CheckJoin { .. }
            | VmOp::CheckTupleSet(_)
            | VmOp::ChildAxis(_)
            | VmOp::DescendantAxis(_)
            | VmOp::SiblingAxis(_)
            | VmOp::EndSub
            | VmOp::Emit => false,
        };
        if hit {
            count += 1;
        }
    }
    count
}

/// Map a zero-compared fact property to its corresponding `PendingChildSplit`.
const fn fact_zero_pending(prop: SyntaxProperty) -> PendingSplitLookup {
    match prop {
        SyntaxProperty::BindingReads => {
            PendingSplitLookup::Found(PendingChildSplit::BindingReadsZero)
        }
        SyntaxProperty::BindingValueReads => {
            PendingSplitLookup::Found(PendingChildSplit::BindingValueReadsZero)
        }
        SyntaxProperty::NumericExact => {
            PendingSplitLookup::Found(PendingChildSplit::NumericExactZero)
        }
        SyntaxProperty::StringEscaped => {
            PendingSplitLookup::Found(PendingChildSplit::StringEscapedZero)
        }
        SyntaxProperty::ExpressionPure => {
            PendingSplitLookup::Found(PendingChildSplit::ExpressionPureZero)
        }
        SyntaxProperty::FlowReachable => {
            PendingSplitLookup::Found(PendingChildSplit::FlowReachableZero)
        }
        SyntaxProperty::FlowImplicitReturn => {
            PendingSplitLookup::Found(PendingChildSplit::FlowImplicitReturnZero)
        }
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey => PendingSplitLookup::Absent,
    }
}

/// Map an exact-bytes fact property to its corresponding `PendingChildSplit`.
const fn fact_exact_pending(prop: SyntaxProperty) -> PendingSplitLookup {
    match prop {
        SyntaxProperty::StaticName => PendingSplitLookup::Found(PendingChildSplit::StaticName),
        SyntaxProperty::QualifiedName => {
            PendingSplitLookup::Found(PendingChildSplit::QualifiedName)
        }
        SyntaxProperty::BindingState => PendingSplitLookup::Found(PendingChildSplit::BindingState),
        SyntaxProperty::BindingAccess => {
            PendingSplitLookup::Found(PendingChildSplit::BindingAccess)
        }
        SyntaxProperty::BindingKind => PendingSplitLookup::Found(PendingChildSplit::BindingKind),
        SyntaxProperty::BindingTarget => {
            PendingSplitLookup::Found(PendingChildSplit::BindingTarget)
        }
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::ScopeId
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference
        | SyntaxProperty::ConstantKey => PendingSplitLookup::Absent,
    }
}

/// Test whether `steps` contains a `LocalSplit` matching `(trail_idx, shape_edge_id, want)`.
fn path_has_local_split(
    steps: &[DagPathNode],
    trail_idx: u8,
    shape_edge_id: EdgeId,
    want: PendingChildSplit,
) -> Flag {
    let hit = steps.iter().any(|node| {
        node.trail_idx == trail_idx
            && matches!(
                node.kind,
                DagStepKind::LocalSplit {
                    shape_edge_id: sid,
                    split,
                } if sid == shape_edge_id && split == want
            )
    });
    if hit { Flag::Raised } else { Flag::Lowered }
}

/// Outcome of classifying a `VmOp::CheckFact` predicate against DAG local-split kinds.
#[derive(Clone, Copy)]
enum FactSplitMatch {
    /// Fact test is not discharged by a DAG local split.
    Absent,
    /// Fact test is discharged by `split` under `guard`.
    Matched(PendingChildSplit, FactUniqueGuard),
}

/// Classify a `CompiledFactTest` into a DAG-provable local split, if any.
fn classify_check_fact_split(test: &CompiledFactTest) -> FactSplitMatch {
    if matches!(
        test.property,
        SyntaxProperty::StaticName | SyntaxProperty::StringDecoded
    ) && (matches!(
        (test.operator, &test.expected),
        (Comparison::NotIn, CompiledFactConst::ByteSet(set)) if !set.is_empty()
    ) || (test.operator == Comparison::Unequal
        && matches!(&test.expected, CompiledFactConst::Bytes(_))))
    {
        let split = if test.property == SyntaxProperty::StaticName {
            PendingChildSplit::NotInStaticName
        } else {
            PendingChildSplit::NotInStringDecoded
        };
        return FactSplitMatch::Matched(split, FactUniqueGuard::None);
    }
    if test.operator == Comparison::Equal && matches!(test.expected, CompiledFactConst::Number(0)) {
        return match fact_zero_pending(test.property) {
            PendingSplitLookup::Found(pending) => {
                FactSplitMatch::Matched(pending, FactUniqueGuard::Single(test.property))
            }
            PendingSplitLookup::Absent => FactSplitMatch::Absent,
        };
    }
    if test.operator == Comparison::Equal
        && matches!(&test.expected, CompiledFactConst::Bytes(expected) if !expected.is_empty())
    {
        return match fact_exact_pending(test.property) {
            PendingSplitLookup::Found(pending) => {
                FactSplitMatch::Matched(pending, FactUniqueGuard::Single(test.property))
            }
            PendingSplitLookup::Absent => FactSplitMatch::Absent,
        };
    }
    if test.operator == Comparison::In
        && matches!(
            &test.expected,
            CompiledFactConst::ByteSet(set)
                if !set.is_empty() && set.len() <= 64 && set.iter().all(|word| !word.is_empty())
        )
    {
        return match fact_exact_pending(test.property) {
            PendingSplitLookup::Found(pending) => {
                FactSplitMatch::Matched(pending, FactUniqueGuard::Single(test.property))
            }
            PendingSplitLookup::Absent => FactSplitMatch::Absent,
        };
    }
    FactSplitMatch::Absent
}

/// Test whether a local predicate `op` at `pc` is already proved by `steps`.
pub(super) fn local_op_is_proven(
    ops: &[VmOp],
    op_map: &VmOpMap,
    steps: &[DagPathNode],
    reg_to_trail: &[u8; MAX_VM_REGS],
    pc: usize,
    op: &VmOp,
) -> Flag {
    let OpEdgeLookup::Found(shape_edge_id) = lookup_op_edge(&op_map.local_shapes, pc) else {
        return Flag::Lowered;
    };
    let (reg, want, guard) = match op {
        VmOp::CheckTag { reg, tags } if tags.len() == 1 => {
            (*reg, PendingChildSplit::Tag, FactUniqueGuard::None)
        }
        VmOp::CheckOp { reg, data }
            if data.exclude.is_empty()
                && matches!(&data.allow, OpSpellingFilter::OneOf(set) if !set.is_empty() && set.len() <= 8) =>
        {
            (*reg, PendingChildSplit::Op, FactUniqueGuard::None)
        }
        VmOp::CheckSource { reg, data }
            if data.exclude.is_empty()
                && data.allow.len() == 1
                && data
                    .allow
                    .first()
                    .is_some_and(|first| !first.is_empty() && first.len() <= 64) =>
        {
            (*reg, PendingChildSplit::Text, FactUniqueGuard::None)
        }
        VmOp::CheckSource { reg, data } if data.allow.is_empty() && !data.exclude.is_empty() => {
            (*reg, PendingChildSplit::NotInText, FactUniqueGuard::None)
        }
        VmOp::CheckFact { reg, test } => match classify_check_fact_split(test) {
            FactSplitMatch::Matched(pending, guard) => (*reg, pending, guard),
            FactSplitMatch::Absent => return Flag::Lowered,
        },
        VmOp::CheckTag { .. }
        | VmOp::CheckOp { .. }
        | VmOp::CheckSource { .. }
        | VmOp::FieldNode { .. }
        | VmOp::FieldNodeMulti(_)
        | VmOp::ParentNode { .. }
        | VmOp::ParentNodeMulti(_)
        | VmOp::NearestNode(_)
        | VmOp::AncestorNode(_)
        | VmOp::SemanticEdge(_)
        | VmOp::CaptureWhole { .. }
        | VmOp::CapturePattern { .. }
        | VmOp::CheckPrefix { .. }
        | VmOp::ExcludePrefix { .. }
        | VmOp::CheckFactOr { .. }
        | VmOp::CheckFieldIndex { .. }
        | VmOp::CheckLine { .. }
        | VmOp::CheckRegex { .. }
        | VmOp::CheckJoin { .. }
        | VmOp::CheckTupleSet(_)
        | VmOp::ChildAxis(_)
        | VmOp::DescendantAxis(_)
        | VmOp::SiblingAxis(_)
        | VmOp::EndSub
        | VmOp::Emit => return Flag::Lowered,
    };
    let Some(&trail_idx) = reg_to_trail.get(usize::from(reg)) else {
        return Flag::Lowered;
    };
    if trail_idx == u8::MAX {
        return Flag::Lowered;
    }
    if let FactUniqueGuard::Single(prop) = guard
        && count_fact_ops_for_reg_prop(ops, reg, prop) != 1
    {
        return Flag::Lowered;
    }
    path_has_local_split(steps, trail_idx, shape_edge_id, want)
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

/// Extract [`FieldOpView`] if `op` is a `FieldNode` or `FieldNodeMulti`.
pub(super) fn unpack_field_op(op: &VmOp) -> FieldOpMatch {
    match op {
        VmOp::FieldNode {
            src,
            dst,
            field,
            kinds,
            sub_len,
            exec,
            anc,
        } => FieldOpMatch::Field(FieldOpView {
            src: *src,
            dst: *dst,
            field: *field,
            sub_len: *sub_len,
            exec: *exec,
            anc: *anc,
            kind_is_any: if matches!(kinds, InlineKinds { k0, .. } if *k0 == KIND_WILDCARD) {
                Flag::Raised
            } else {
                Flag::Lowered
            },
        }),
        VmOp::FieldNodeMulti(data) => FieldOpMatch::Field(FieldOpView {
            src: data.src,
            dst: data.dst,
            field: data.field,
            sub_len: data.sub_len,
            exec: data.exec,
            anc: data.anc,
            kind_is_any: if matches!(data.kinds, KindFilter::Any) {
                Flag::Raised
            } else {
                Flag::Lowered
            },
        }),
        VmOp::ParentNode { .. }
        | VmOp::ParentNodeMulti(_)
        | VmOp::NearestNode(_)
        | VmOp::AncestorNode(_)
        | VmOp::SemanticEdge(_)
        | VmOp::CaptureWhole { .. }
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
        | VmOp::ChildAxis(_)
        | VmOp::DescendantAxis(_)
        | VmOp::SiblingAxis(_)
        | VmOp::EndSub
        | VmOp::Emit => FieldOpMatch::Other,
    }
}

/// Reconstruct the forward-ordered `DagPathNode` sequence from `path_head`.
pub(super) fn reconstruct_path(
    path_pool: &[DagPathNode],
    mut head: u32,
    out: &mut Vec<DagPathNode>,
) {
    out.clear();
    let mut guard = 0_usize;
    while head != NO_DAG_PATH && guard < 128 {
        guard += 1;
        let Ok(idx) = usize::try_from(head) else {
            break;
        };
        let Some(&node) = path_pool.get(idx) else {
            break;
        };
        out.push(node);
        head = node.parent;
    }
    out.reverse();
}

/// Intern `trail_idx` into `trail_indices` (capped at `MAX_DAG_RESUME_NODES`), returning its dense `node_idx`.
pub(super) fn intern_resume_trail(trail_indices: &mut Vec<u8>, trail_idx: u8) -> InternedTrail {
    if let Some(pos) = trail_indices.iter().position(|&item| item == trail_idx) {
        return match u8::try_from(pos) {
            Ok(idx) => InternedTrail::At(idx),
            Err(_) => InternedTrail::Full,
        };
    }
    if trail_indices.len() >= MAX_DAG_RESUME_NODES {
        return InternedTrail::Full;
    }
    match u8::try_from(trail_indices.len()) {
        Ok(idx) => {
            trail_indices.push(trail_idx);
            InternedTrail::At(idx)
        }
        Err(_) => InternedTrail::Full,
    }
}

/// Find a matching `FieldEdge` step occurring strictly before any `ChildKindBarrier`.
pub(super) fn find_field_edge_before_barrier(
    steps: &[DagPathNode],
    src_trail: u8,
    fv: FieldOpView,
    edge_id: EdgeId,
) -> FieldStepLookup {
    for node in steps {
        if matches!(node.kind, DagStepKind::ChildKindBarrier) {
            return FieldStepLookup::Absent;
        }
        if node.src_trail_idx == src_trail
            && let DagStepKind::FieldEdge {
                field,
                edge_id: eid,
                narrow_kind_checked,
                trie_node_idx,
            } = node.kind
            && field == fv.field
            && eid == edge_id
            && (fv.kind_is_any == Flag::Raised || narrow_kind_checked == Flag::Raised)
        {
            return FieldStepLookup::Found {
                trail_idx: node.trail_idx,
                trie_node_idx,
            };
        }
    }
    FieldStepLookup::Absent
}
