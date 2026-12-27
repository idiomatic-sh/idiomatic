//! Cross-slot join pushdown with equality transitivity.

use super::super::types::local::{EdgeRank, EqEdge, GroupMember, JoinSide, SlotProp};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledJoinTest, JoinAffix, JoinTarget,
};
use crate::direct_match::schema::CompiledCondition;
use crate::direct_match::schema::internal::CompiledShape;
use rustc_hash::FxHashMap;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchProperty, MatchValue, Seal,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Returns [`Flag::Raised`] if `prop` can be compared directly via a VM join test under `cmp`.
const fn is_joinable_prop(prop: MatchProperty, cmp: Comparison) -> Flag {
    let ok = match prop {
        MatchProperty::Text
        | MatchProperty::Op
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::FieldIndex
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column => true,
        MatchProperty::Fact(fact_prop) => {
            if matches!(fact_prop, SyntaxProperty::ExpressionKey) {
                matches!(cmp, Comparison::Equal | Comparison::Unequal)
            } else {
                matches!(classify::is_col(fact_prop), Flag::Lowered)
                    && matches!(classify::is_flow(fact_prop), Flag::Lowered)
            }
        }
        MatchProperty::File
        | MatchProperty::FileLines
        | MatchProperty::FileExecutable
        | MatchProperty::FileModule
        | MatchProperty::FileReadable => false,
    };
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Whether the current traversal path has stayed strictly along unkeyed `Exists` edges.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExistsPathKind {
    /// Every ancestor edge from root was unkeyed `Seal::Exists`.
    UnkeyedExists,
    /// At least one ancestor edge was keyed or non-`Exists`.
    Other,
}

/// Assigns pre-order evaluation ranks to slots uniquely bound along unkeyed `Exists` paths.
fn collect_ranks(root: &CompiledShape) -> FxHashMap<Count, EdgeRank> {
    let mut ranks: FxHashMap<Count, EdgeRank> = FxHashMap::default();
    let mut next_rank = Count(0);
    let mut stack = vec![(root, ExistsPathKind::UnkeyedExists)];
    while let Some((shape, path_kind)) = stack.pop() {
        let cur_rank = next_rank;
        next_rank.0 += 1;
        let bound = match shape.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(operand) | CaptureMode::KeyOnly(operand) => Some(operand),
            CaptureMode::Local => None,
        };
        if let Some(slot) = bound {
            let valid = path_kind == ExistsPathKind::UnkeyedExists
                && matches!(shape.capture_pattern, CapturePattern::Whole);
            if let Some(existing) = ranks.get_mut(&slot) {
                *existing = EdgeRank::Unranked;
            } else {
                let rank = if valid {
                    EdgeRank::At(cur_rank)
                } else {
                    EdgeRank::Unranked
                };
                ranks.extend([(slot, rank)]);
            }
        }
        stack.extend(shape.edges.iter().rev().map(|edge| {
            let child_kind = if path_kind == ExistsPathKind::UnkeyedExists
                && edge.seal == Seal::Exists
                && matches!(edge.key, EdgeKey::Unkeyed)
            {
                ExistsPathKind::UnkeyedExists
            } else {
                ExistsPathKind::Other
            };
            (&edge.target, child_kind)
        }));
    }
    ranks
}

/// Looks up the evaluation rank for `slot`, defaulting to [`EdgeRank::Unranked`].
fn rank_of(ranks: &FxHashMap<Count, EdgeRank>, slot: Count) -> EdgeRank {
    ranks.get(&slot).copied().unwrap_or(EdgeRank::Unranked)
}

/// Appends `test` onto `shape.join_tests` if an identical join test is not already present.
fn append_unique_join_test(shape: &mut CompiledShape, test: &CompiledJoinTest) {
    if !shape.join_tests.iter().any(|existing| {
        existing.other == test.other
            && existing.other_prop == test.other_prop
            && existing.self_prop == test.self_prop
            && existing.operator == test.operator
            && existing.other_affix == test.other_affix
            && existing.self_affix == test.self_affix
    }) {
        let mut tests = shape.join_tests.to_vec();
        tests.push(test.clone());
        shape.join_tests = tests.into_boxed_slice();
    }
}

/// Attaches a deduplicated join test onto the uniquely bound shape capturing `slot`.
fn attach_join(shape: &mut CompiledShape, slot: Count, test: &CompiledJoinTest) -> Flag {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        if classify::shape_binds_slot(cur, slot) == Flag::Raised {
            append_unique_join_test(cur, test);
            return Flag::Raised;
        }
        stack.extend(
            cur.edges
                .iter_mut()
                .rev()
                .filter(|edge| edge.seal == Seal::Exists && matches!(edge.key, EdgeKey::Unkeyed))
                .map(|edge| &mut edge.target),
        );
    }
    Flag::Lowered
}

/// Unpacks a `Text` or `Op` slot read with an affix transform.
fn unpack_affix_read(inner: &MatchValue, affix: JoinAffix) -> JoinSide {
    match inner {
        MatchValue::Read(slot, prop @ (MatchProperty::Text | MatchProperty::Op)) => {
            JoinSide::Side {
                slot: *slot,
                prop: *prop,
                affix,
            }
        }
        MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Tuple(_)
        | MatchValue::TupleSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..)
        | MatchValue::LeadingGap(_)
        | MatchValue::TrailingGap(_)
        | MatchValue::StripPrefix(..)
        | MatchValue::StripSuffix(..)
        | MatchValue::Concat(..)
        | MatchValue::Lower(_)
        | MatchValue::NaturalKey(_)
        | MatchValue::CharLen(_)
        | MatchValue::CountMatches(..)
        | MatchValue::DistinctMatches(..)
        | MatchValue::AncestorCount(..)
        | MatchValue::ChildCount(..)
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_)
        | MatchValue::Add(..)
        | MatchValue::Subtract(..) => JoinSide::Absent,
    }
}

/// Unpacks a value expression into a slot-property read with an optional affix transform.
fn unpack_join_side(value: &MatchValue) -> JoinSide {
    match value {
        MatchValue::Read(slot, prop) => JoinSide::Side {
            slot: *slot,
            prop: *prop,
            affix: JoinAffix::None,
        },
        MatchValue::StripPrefix(inner, fix) => unpack_affix_read(
            inner.as_ref(),
            JoinAffix::StripPrefix(fix.as_ref().as_bytes().into()),
        ),
        MatchValue::StripSuffix(inner, fix) => unpack_affix_read(
            inner.as_ref(),
            JoinAffix::StripSuffix(fix.as_ref().as_bytes().into()),
        ),
        MatchValue::Add(lhs, rhs) => match (lhs.as_ref(), rhs.as_ref()) {
            (
                MatchValue::Read(
                    slot,
                    prop @ (MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column),
                ),
                MatchValue::Number(delta),
            )
            | (
                MatchValue::Number(delta),
                MatchValue::Read(
                    slot,
                    prop @ (MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column),
                ),
            ) => JoinSide::Side {
                slot: *slot,
                prop: *prop,
                affix: JoinAffix::Add(i64::from(*delta)),
            },
            _ => JoinSide::Absent,
        },
        MatchValue::Subtract(lhs, rhs) => match (lhs.as_ref(), rhs.as_ref()) {
            (
                MatchValue::Read(
                    slot,
                    prop @ (MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column),
                ),
                MatchValue::Number(delta),
            ) => match i64::from(*delta).checked_neg() {
                Some(neg) => JoinSide::Side {
                    slot: *slot,
                    prop: *prop,
                    affix: JoinAffix::Add(neg),
                },
                None => JoinSide::Absent,
            },
            _ => JoinSide::Absent,
        },
        MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Tuple(_)
        | MatchValue::TupleSet(_)
        | MatchValue::Number(_)
        | MatchValue::Between(..)
        | MatchValue::LeadingGap(_)
        | MatchValue::TrailingGap(_)
        | MatchValue::Concat(..)
        | MatchValue::Lower(_)
        | MatchValue::NaturalKey(_)
        | MatchValue::CharLen(_)
        | MatchValue::CountMatches(..)
        | MatchValue::DistinctMatches(..)
        | MatchValue::AncestorCount(..)
        | MatchValue::ChildCount(..)
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_) => JoinSide::Absent,
    }
}

/// Returns [`Flag::Raised`] if `slot` is collection-expanded and `prop` is span-sensitive.
fn is_blocked_by_col_slot(col_slots: &BTreeSet<Count>, slot: Count, prop: MatchProperty) -> Flag {
    if col_slots.contains(&slot)
        && matches!(
            prop,
            MatchProperty::Start | MatchProperty::End | MatchProperty::Text
        )
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Builds the oriented `(target_slot, CompiledJoinTest)` pair for two distinct ranked slots.
fn orient_cross_slot_join(
    left: (Count, Count, MatchProperty, JoinAffix),
    right: (Count, Count, MatchProperty, JoinAffix),
    cmp: Comparison,
) -> (Count, CompiledJoinTest) {
    let (left_slot, left_rank, left_prop, left_affix) = left;
    let (right_slot, right_rank, right_prop, right_affix) = right;
    if left_rank.0 < right_rank.0 {
        (
            right_slot,
            CompiledJoinTest {
                other: JoinTarget::Slot(left_slot),
                other_prop: left_prop,
                other_affix: left_affix,
                self_prop: right_prop,
                self_affix: right_affix,
                operator: classify::flip_comparison(cmp),
            },
        )
    } else {
        (
            left_slot,
            CompiledJoinTest {
                other: JoinTarget::Slot(right_slot),
                other_prop: right_prop,
                other_affix: right_affix,
                self_prop: left_prop,
                self_affix: left_affix,
                operator: cmp,
            },
        )
    }
}

/// Attempts to push a single joinable condition onto the later-bound slot shape.
fn try_push_join_condition(
    root: &mut CompiledShape,
    cond: &CompiledCondition,
    ranks: &FxHashMap<Count, EdgeRank>,
    col_slots: &BTreeSet<Count>,
    eq_edges: &mut Vec<EqEdge>,
) -> Flag {
    let cmp = cond.condition.comparison;
    if !matches!(
        cmp,
        Comparison::Equal
            | Comparison::Unequal
            | Comparison::Less
            | Comparison::AtMost
            | Comparison::Greater
            | Comparison::AtLeast
    ) {
        return Flag::Lowered;
    }
    let (
        JoinSide::Side {
            slot: left_slot,
            prop: left_prop,
            affix: left_affix,
        },
        JoinSide::Side {
            slot: right_slot,
            prop: right_prop,
            affix: right_affix,
        },
    ) = (
        unpack_join_side(&cond.condition.left),
        unpack_join_side(&cond.condition.right),
    )
    else {
        return Flag::Lowered;
    };
    if is_joinable_prop(left_prop, cmp) != Flag::Raised
        || is_joinable_prop(right_prop, cmp) != Flag::Raised
        || is_blocked_by_col_slot(col_slots, left_slot, left_prop) == Flag::Raised
        || is_blocked_by_col_slot(col_slots, right_slot, right_prop) == Flag::Raised
    {
        return Flag::Lowered;
    }
    let (EdgeRank::At(left_rank), EdgeRank::At(right_rank)) =
        (rank_of(ranks, left_slot), rank_of(ranks, right_slot))
    else {
        return Flag::Lowered;
    };
    if left_slot == right_slot {
        return attach_join(
            root,
            left_slot,
            &CompiledJoinTest {
                other: JoinTarget::SelfCand,
                other_prop: right_prop,
                other_affix: right_affix,
                self_prop: left_prop,
                self_affix: left_affix,
                operator: cmp,
            },
        );
    }
    if cmp == Comparison::Equal
        && matches!(left_affix, JoinAffix::None)
        && matches!(right_affix, JoinAffix::None)
    {
        eq_edges.push(EqEdge {
            left: SlotProp {
                slot: left_slot,
                prop: left_prop,
            },
            right: SlotProp {
                slot: right_slot,
                prop: right_prop,
            },
        });
    }
    let (target_slot, test) = orient_cross_slot_join(
        (left_slot, left_rank, left_prop, left_affix),
        (right_slot, right_rank, right_prop, right_affix),
        cmp,
    );
    attach_join(root, target_slot, &test)
}

/// Pushes cross-slot join conditions and their transitive equality consequences onto `root`.
pub(super) fn push_join_tests(
    root: &mut CompiledShape,
    conditions: &mut Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) {
    let ranks = collect_ranks(root);

    let mut eq_edges: Vec<EqEdge> = Vec::new();
    let mut keep = Vec::with_capacity(conditions.len());
    for cond in conditions.drain(..) {
        if try_push_join_condition(root, &cond, &ranks, col_slots, &mut eq_edges) == Flag::Lowered {
            keep.push(cond);
        }
    }
    *conditions = keep;
    push_transitive_equalities(root, &eq_edges, &ranks);
}

/// Disjoint-set union find with path halving.
fn find_root(parents: &mut [Count], mut node: Count) -> Count {
    while let Some(&parent) = parents.get(node.0) {
        if parent == node {
            break;
        }
        if let Some(&grandparent) = parents.get(parent.0)
            && let Some(slot) = parents.get_mut(node.0)
        {
            *slot = grandparent;
        }
        node = parents.get(node.0).copied().unwrap_or(parent);
    }
    node
}

/// Interns `node` into `node_ids`/`nodes` and returns its dense index.
fn intern_slot_prop(
    node: SlotProp,
    node_ids: &mut FxHashMap<(Count, MatchProperty), usize>,
    nodes: &mut Vec<SlotProp>,
) -> usize {
    let key = (node.slot, node.prop);
    if let Some(&idx) = node_ids.get(&key) {
        return idx;
    }
    let idx = nodes.len();
    nodes.push(node);
    node_ids.extend([(key, idx)]);
    idx
}

/// Active equivalence class tracked while sweeping rank-sorted DSU members.
#[derive(Clone, Copy)]
enum ActiveEqGroup {
    /// No equivalence class started yet.
    None,
    /// Current equivalence class root and its earliest-bound member.
    Active {
        /// Representative DSU root index.
        root: usize,
        /// Earliest-bound slot-property member in the class.
        earliest: GroupMember,
    },
}

/// Derives transitive equality joins linking each equivalence class to its earliest-bound slot.
fn push_transitive_equalities(
    root: &mut CompiledShape,
    eq_edges: &[EqEdge],
    ranks: &FxHashMap<Count, EdgeRank>,
) {
    let mut node_ids: FxHashMap<(Count, MatchProperty), usize> = FxHashMap::default();
    let mut nodes: Vec<SlotProp> = Vec::new();
    let mut indexed_edges: Vec<(usize, usize)> = Vec::with_capacity(eq_edges.len());
    for &edge in eq_edges {
        let idx_a = intern_slot_prop(edge.left, &mut node_ids, &mut nodes);
        let idx_b = intern_slot_prop(edge.right, &mut node_ids, &mut nodes);
        indexed_edges.push((idx_a, idx_b));
    }
    let mut parent: Vec<Count> = (0..nodes.len()).map(Count).collect();
    for (idx_a, idx_b) in indexed_edges {
        let root_a = find_root(&mut parent, Count(idx_a));
        let root_b = find_root(&mut parent, Count(idx_b));
        if root_a != root_b
            && let Some(slot) = parent.get_mut(root_b.0)
        {
            *slot = root_a;
        }
    }
    let mut group_counts = vec![0_usize; nodes.len()];
    let mut members: Vec<(usize, GroupMember)> = Vec::with_capacity(nodes.len());
    for (member_idx, &node) in nodes.iter().enumerate() {
        let root_idx = find_root(&mut parent, Count(member_idx)).0;
        if let EdgeRank::At(rank) = rank_of(ranks, node.slot) {
            if let Some(count) = group_counts.get_mut(root_idx) {
                *count += 1;
            }
            members.push((
                root_idx,
                GroupMember {
                    rank,
                    slot: node.slot,
                    prop: node.prop,
                },
            ));
        }
    }
    members.sort_unstable_by_key(|&(root_idx, member)| (root_idx, member.rank));
    let mut active = ActiveEqGroup::None;
    for (root_idx, member) in members {
        match active {
            ActiveEqGroup::Active {
                root: active_root,
                earliest,
            } if active_root == root_idx => {
                if group_counts.get(root_idx).copied().unwrap_or(0) >= 3
                    && member.slot != earliest.slot
                {
                    match attach_join(
                        root,
                        member.slot,
                        &CompiledJoinTest {
                            other: JoinTarget::Slot(earliest.slot),
                            other_prop: earliest.prop,
                            other_affix: JoinAffix::None,
                            self_prop: member.prop,
                            self_affix: JoinAffix::None,
                            operator: Comparison::Equal,
                        },
                    ) {
                        Flag::Raised | Flag::Lowered => {}
                    }
                }
            }
            ActiveEqGroup::None | ActiveEqGroup::Active { .. } => {
                active = ActiveEqGroup::Active {
                    root: root_idx,
                    earliest: member,
                };
            }
        }
    }
}
