//! Cross-slot join pushdown with equality transitivity.

use super::super::types::{
    JoinAttachOutcome, PendingJoinAttach, PendingJoinBatch, PendingJoinOrigin, PendingJoinSlot,
};
use super::classify;
use crate::direct_match::concepts::compiler_shape::schema::{
    ActiveEqGroup, DsuMember, EqClassDsu, EqEdge, ExistsPathKind, GroupMember, JoinPushOutcome,
    JoinSide, OrientedJoinTest, RankedJoinSide, SlotBindRank, SlotProp,
};
use crate::direct_match::concepts::program_ir::schema::CompiledShape;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledJoinTest, JoinAffix, JoinTarget,
};
use crate::direct_match::schema::CompiledCondition;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchProperty, MatchValue, Seal,
};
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

/// Assigns pre-order evaluation ranks to slots uniquely bound along unkeyed `Exists` paths.
fn collect_ranks(root: &CompiledShape) -> FxHashMap<Count, SlotBindRank> {
    let mut ranks: FxHashMap<Count, SlotBindRank> = FxHashMap::with_hasher(FxBuildHasher);
    let mut next_rank = Count(0);
    let mut stack = vec![(root, ExistsPathKind::ExistsOnly)];
    while let Some((shape, path_kind)) = stack.pop() {
        let cur_rank = next_rank;
        next_rank.0 += 1;
        let bound = match shape.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(operand) | CaptureMode::KeyOnly(operand) => Some(operand),
            CaptureMode::Local => None,
        };
        if let Some(slot) = bound {
            let valid = path_kind == ExistsPathKind::ExistsOnly
                && matches!(shape.capture_pattern, CapturePattern::Whole);
            if let Some(existing) = ranks.get_mut(&slot) {
                *existing = SlotBindRank::Unranked;
            } else {
                let rank = if valid {
                    SlotBindRank::At(cur_rank)
                } else {
                    SlotBindRank::Unranked
                };
                ranks.extend([(slot, rank)]);
            }
        }
        stack.extend(shape.edges.iter().rev().map(|edge| {
            let child_kind = if path_kind == ExistsPathKind::ExistsOnly
                && edge.seal == Seal::Exists
                && matches!(edge.key, EdgeKey::Unkeyed)
            {
                ExistsPathKind::ExistsOnly
            } else {
                ExistsPathKind::NonExists
            };
            (&edge.target, child_kind)
        }));
    }
    ranks
}

/// Looks up the evaluation rank for `slot`, defaulting to [`SlotBindRank::Unranked`].
fn rank_of(ranks: &FxHashMap<Count, SlotBindRank>, slot: Count) -> SlotBindRank {
    match ranks.get(&slot) {
        Some(&rank) => rank,
        None => SlotBindRank::Unranked,
    }
}

/// Returns [`Flag::Raised`] if `tests` already contains an identical join test.
fn contains_join_test(tests: &[CompiledJoinTest], test: &CompiledJoinTest) -> Flag {
    for existing in tests {
        if existing.other == test.other
            && existing.other_prop == test.other_prop
            && existing.self_prop == test.self_prop
            && existing.operator == test.operator
            && existing.other_affix == test.other_affix
            && existing.self_affix == test.self_affix
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Unpacks a value expression into a slot-property read with an optional affix transform.
fn unpack_join_side(value: &MatchValue) -> JoinSide {
    match value {
        MatchValue::Read(slot, prop) => JoinSide::Side {
            slot: *slot,
            prop: *prop,
            affix: JoinAffix::None,
        },
        MatchValue::StripPrefix(inner, fix) | MatchValue::StripSuffix(inner, fix) => {
            if let MatchValue::Read(slot, prop @ (MatchProperty::Text | MatchProperty::Op)) =
                inner.as_ref()
            {
                let raw = fix.as_ref().as_bytes().into();
                let affix = if matches!(value, MatchValue::StripPrefix(..)) {
                    JoinAffix::StripPrefix(raw)
                } else {
                    JoinAffix::StripSuffix(raw)
                };
                JoinSide::Side {
                    slot: *slot,
                    prop: *prop,
                    affix,
                }
            } else {
                JoinSide::Absent
            }
        }
        MatchValue::Add(lhs, rhs) | MatchValue::Subtract(lhs, rhs) => {
            let unpacked = match (value, lhs.as_ref(), rhs.as_ref()) {
                (MatchValue::Add(..), MatchValue::Read(slot, prop), MatchValue::Number(delta))
                | (MatchValue::Add(..), MatchValue::Number(delta), MatchValue::Read(slot, prop)) => {
                    Some((*slot, *prop, i64::from(*delta)))
                }
                (
                    MatchValue::Subtract(..),
                    MatchValue::Read(slot, prop),
                    MatchValue::Number(delta),
                ) => i64::from(*delta)
                    .checked_neg()
                    .map(|neg| (*slot, *prop, neg)),
                _ => None,
            };
            match unpacked {
                Some((
                    slot,
                    prop @ (MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column),
                    delta,
                )) => JoinSide::Side {
                    slot,
                    prop,
                    affix: JoinAffix::Add(delta),
                },
                _ => JoinSide::Absent,
            }
        }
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

/// Builds the oriented join test targeting the later-bound of two distinct ranked slots.
fn orient_cross_slot_join(
    left: RankedJoinSide,
    right: RankedJoinSide,
    cmp: Comparison,
) -> OrientedJoinTest {
    if left.rank.0 < right.rank.0 {
        OrientedJoinTest {
            target_slot: right.slot,
            test: CompiledJoinTest {
                other: JoinTarget::Slot(left.slot),
                other_prop: left.prop,
                other_affix: left.affix,
                self_prop: right.prop,
                self_affix: right.affix,
                operator: classify::flip_comparison(cmp),
            },
        }
    } else {
        OrientedJoinTest {
            target_slot: left.slot,
            test: CompiledJoinTest {
                other: JoinTarget::Slot(right.slot),
                other_prop: right.prop,
                other_affix: right.affix,
                self_prop: left.prop,
                self_affix: left.affix,
                operator: cmp,
            },
        }
    }
}

/// Interns `node` at `rank` in `dsu` and returns its dense DSU index.
pub(super) fn dsu_intern(dsu: &mut EqClassDsu, node: SlotProp, rank: Count) -> Count {
    if let Some(&idx) = dsu.node_ids.get(&node) {
        return idx;
    }
    let idx = Count(dsu.members.len());
    dsu.parent.push(idx);
    dsu.members.push(DsuMember {
        root_idx: idx,
        member: GroupMember {
            rank,
            slot: node.slot,
            prop: node.prop,
        },
    });
    dsu.node_ids.extend([(node, idx)]);
    idx
}

/// Finds the representative root of `node` in `dsu` with path halving.
pub(super) fn dsu_find_root(dsu: &mut EqClassDsu, mut node: Count) -> Count {
    while let Some(&parent) = dsu.parent.get(node.0) {
        if parent == node {
            break;
        }
        if let Some(&grandparent) = dsu.parent.get(parent.0)
            && let Some(slot) = dsu.parent.get_mut(node.0)
        {
            *slot = grandparent;
        }
        node = match dsu.parent.get(node.0) {
            Some(&next) => next,
            None => parent,
        };
    }
    node
}

/// Merges the equivalence classes containing `idx_a` and `idx_b` in `dsu`.
pub(super) fn dsu_union(dsu: &mut EqClassDsu, idx_a: Count, idx_b: Count) {
    let root_a = dsu_find_root(dsu, idx_a);
    let root_b = dsu_find_root(dsu, idx_b);
    if root_a != root_b
        && let Some(slot) = dsu.parent.get_mut(root_b.0)
    {
        *slot = root_a;
    }
}

impl PendingJoinBatch {
    /// Attaches all pending join tests targeting `slot` onto `shape`, recording attached outcomes.
    fn attach_slot(&mut self, shape: &mut CompiledShape, slot: Count) {
        let start = self
            .pending
            .partition_point(|entry| entry.target_slot < slot);
        let Some(tail) = self.pending.get_mut(start..) else {
            return;
        };
        for entry in tail {
            if entry.target_slot != slot {
                break;
            }
            if let PendingJoinSlot::Pending(test) =
                core::mem::replace(&mut entry.slot, PendingJoinSlot::Attached)
            {
                if contains_join_test(&shape.join_tests, &test) == Flag::Lowered {
                    classify::push_boxed(&mut shape.join_tests, test);
                }
                if let PendingJoinOrigin::Condition(cond_idx) = entry.origin
                    && let Some(outcome) = self.outcomes.get_mut(cond_idx.0)
                {
                    *outcome = JoinAttachOutcome::Attached;
                }
            }
        }
    }
}

/// Analyzes a single condition for cross-slot or self-slot join pushdown.
fn plan_join_condition(
    cond: &CompiledCondition,
    ranks: &FxHashMap<Count, SlotBindRank>,
    col_slots: &BTreeSet<Count>,
) -> JoinPushOutcome {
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
        return JoinPushOutcome::NotPushable;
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
        return JoinPushOutcome::NotPushable;
    };
    if is_joinable_prop(left_prop, cmp) != Flag::Raised
        || is_joinable_prop(right_prop, cmp) != Flag::Raised
        || is_blocked_by_col_slot(col_slots, left_slot, left_prop) == Flag::Raised
        || is_blocked_by_col_slot(col_slots, right_slot, right_prop) == Flag::Raised
    {
        return JoinPushOutcome::NotPushable;
    }
    let (SlotBindRank::At(left_rank), SlotBindRank::At(right_rank)) =
        (rank_of(ranks, left_slot), rank_of(ranks, right_slot))
    else {
        return JoinPushOutcome::NotPushable;
    };
    if left_slot == right_slot {
        return JoinPushOutcome::Push(OrientedJoinTest {
            target_slot: left_slot,
            test: CompiledJoinTest {
                other: JoinTarget::SelfCand,
                other_prop: right_prop,
                other_affix: right_affix,
                self_prop: left_prop,
                self_affix: left_affix,
                operator: cmp,
            },
        });
    }
    let no_affix = matches!(left_affix, JoinAffix::None) && matches!(right_affix, JoinAffix::None);
    let oriented = orient_cross_slot_join(
        RankedJoinSide {
            slot: left_slot,
            rank: left_rank,
            prop: left_prop,
            affix: left_affix,
        },
        RankedJoinSide {
            slot: right_slot,
            rank: right_rank,
            prop: right_prop,
            affix: right_affix,
        },
        cmp,
    );
    if cmp == Comparison::Equal && no_affix {
        JoinPushOutcome::PushWithEq {
            oriented,
            eq_edge: EqEdge {
                left: SlotProp {
                    slot: left_slot,
                    prop: left_prop,
                },
                right: SlotProp {
                    slot: right_slot,
                    prop: right_prop,
                },
            },
        }
    } else {
        JoinPushOutcome::Push(oriented)
    }
}

/// Derives transitive equality joins linking each equivalence class to its earliest-bound slot.
fn compute_transitive_joins(
    eq_edges: &[EqEdge],
    ranks: &FxHashMap<Count, SlotBindRank>,
) -> Vec<OrientedJoinTest> {
    let mut dsu = EqClassDsu {
        node_ids: FxHashMap::with_hasher(FxBuildHasher),
        parent: Vec::new(),
        members: Vec::new(),
    };
    for &edge in eq_edges {
        if let (SlotBindRank::At(left_rank), SlotBindRank::At(right_rank)) = (
            rank_of(ranks, edge.left.slot),
            rank_of(ranks, edge.right.slot),
        ) {
            let idx_a = dsu_intern(&mut dsu, edge.left, left_rank);
            let idx_b = dsu_intern(&mut dsu, edge.right, right_rank);
            dsu_union(&mut dsu, idx_a, idx_b);
        }
    }
    let member_len = dsu.members.len();
    let mut group_counts = vec![0_usize; member_len];
    for member_idx in 0..member_len {
        let root_idx = dsu_find_root(&mut dsu, Count(member_idx));
        if let Some(entry) = dsu.members.get_mut(member_idx) {
            entry.root_idx = root_idx;
        }
        if let Some(count) = group_counts.get_mut(root_idx.0) {
            *count += 1;
        }
    }
    dsu.members
        .sort_unstable_by_key(|entry| (entry.root_idx, entry.member.rank));
    let mut active = ActiveEqGroup::None;
    let mut out = Vec::with_capacity(member_len);
    for entry in dsu.members {
        match active {
            ActiveEqGroup::Active {
                root: active_root,
                earliest,
            } if active_root == entry.root_idx => {
                if let Some(&count) = group_counts.get(entry.root_idx.0)
                    && count >= 3
                    && entry.member.slot != earliest.slot
                {
                    out.push(OrientedJoinTest {
                        target_slot: entry.member.slot,
                        test: CompiledJoinTest {
                            other: JoinTarget::Slot(earliest.slot),
                            other_prop: earliest.prop,
                            other_affix: JoinAffix::None,
                            self_prop: entry.member.prop,
                            self_affix: JoinAffix::None,
                            operator: Comparison::Equal,
                        },
                    });
                }
            }
            ActiveEqGroup::None | ActiveEqGroup::Active { .. } => {
                active = ActiveEqGroup::Active {
                    root: entry.root_idx,
                    earliest: entry.member,
                };
            }
        }
    }
    out
}

/// Pushes cross-slot join conditions and their transitive equality consequences onto `root`.
pub(super) fn push_join_tests(
    root: &mut CompiledShape,
    mut conditions: Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) -> Vec<CompiledCondition> {
    let ranks = collect_ranks(root);
    let mut eq_edges = Vec::with_capacity(conditions.len());
    let mut pending = Vec::with_capacity(conditions.len());
    let cond_slice: &[CompiledCondition] = conditions.as_slice();
    for (idx, cond) in cond_slice.iter().enumerate() {
        match plan_join_condition(cond, &ranks, col_slots) {
            JoinPushOutcome::NotPushable => {}
            JoinPushOutcome::Push(oriented) => {
                let order = Count(pending.len());
                pending.push(PendingJoinAttach {
                    target_slot: oriented.target_slot,
                    order,
                    origin: PendingJoinOrigin::Condition(Count(idx)),
                    slot: PendingJoinSlot::Pending(oriented.test),
                });
            }
            JoinPushOutcome::PushWithEq { oriented, eq_edge } => {
                eq_edges.push(eq_edge);
                let order = Count(pending.len());
                pending.push(PendingJoinAttach {
                    target_slot: oriented.target_slot,
                    order,
                    origin: PendingJoinOrigin::Condition(Count(idx)),
                    slot: PendingJoinSlot::Pending(oriented.test),
                });
            }
        }
    }
    for join in compute_transitive_joins(&eq_edges, &ranks) {
        let order = Count(pending.len());
        pending.push(PendingJoinAttach {
            target_slot: join.target_slot,
            order,
            origin: PendingJoinOrigin::Transitive,
            slot: PendingJoinSlot::Pending(join.test),
        });
    }
    if pending.is_empty() {
        return conditions;
    }
    pending.sort_unstable_by_key(|entry| (entry.target_slot, entry.order));
    let mut batch = PendingJoinBatch {
        pending,
        outcomes: vec![JoinAttachOutcome::Keep; conditions.len()],
    };
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => batch.attach_slot(cur, Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                batch.attach_slot(cur, slot);
            }
            CaptureMode::Local => {}
        }
        stack.extend(
            cur.edges
                .iter_mut()
                .rev()
                .filter(|edge| edge.seal == Seal::Exists && matches!(edge.key, EdgeKey::Unkeyed))
                .map(|edge| &mut edge.target),
        );
    }
    let mut idx = 0_usize;
    conditions.retain(|_| {
        let keep = !matches!(batch.outcomes.get(idx), Some(JoinAttachOutcome::Attached));
        idx += 1_usize;
        keep
    });
    conditions
}
