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
    match ranks.get(&slot) {
        Some(&rank) => rank,
        None => EdgeRank::Unranked,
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

/// Disjoint-set union table for transitive equality classes over ranked `(slot, property)` pairs.
struct EqClassDsu {
    /// Map from `(slot, property)` to its dense DSU index.
    node_ids: FxHashMap<(Count, MatchProperty), usize>,
    /// DSU parent links indexed by dense member ID.
    parent: Vec<Count>,
    /// Members tagged with their eventual representative root index.
    members: Vec<(usize, GroupMember)>,
}

impl EqClassDsu {
    /// Creates an empty DSU table.
    fn new() -> Self {
        Self {
            node_ids: FxHashMap::default(),
            parent: Vec::new(),
            members: Vec::new(),
        }
    }

    /// Interns `node` at `rank` and returns its dense DSU index.
    fn intern(&mut self, node: SlotProp, rank: Count) -> usize {
        let key = (node.slot, node.prop);
        if let Some(&idx) = self.node_ids.get(&key) {
            return idx;
        }
        let idx = self.members.len();
        self.parent.push(Count(idx));
        self.members.push((
            idx,
            GroupMember {
                rank,
                slot: node.slot,
                prop: node.prop,
            },
        ));
        self.node_ids.extend([(key, idx)]);
        idx
    }

    /// Finds the representative root of `node` with path halving.
    fn find_root(&mut self, mut node: Count) -> Count {
        while let Some(&parent) = self.parent.get(node.0) {
            if parent == node {
                break;
            }
            if let Some(&grandparent) = self.parent.get(parent.0)
                && let Some(slot) = self.parent.get_mut(node.0)
            {
                *slot = grandparent;
            }
            node = match self.parent.get(node.0) {
                Some(&next) => next,
                None => parent,
            };
        }
        node
    }

    /// Merges the equivalence classes containing `idx_a` and `idx_b`.
    fn union(&mut self, idx_a: usize, idx_b: usize) {
        let root_a = self.find_root(Count(idx_a));
        let root_b = self.find_root(Count(idx_b));
        if root_a != root_b
            && let Some(slot) = self.parent.get_mut(root_b.0)
        {
            *slot = root_a;
        }
    }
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

/// Stateful pushdown driver attaching cross-slot and transitive equality joins onto a root shape.
struct JoinPusher<'a> {
    /// Root shape mutated with pushed join tests.
    root: &'a mut CompiledShape,
    /// Pre-order evaluation ranks of uniquely bound unkeyed `Exists` slots.
    ranks: FxHashMap<Count, EdgeRank>,
    /// Collection-expanded capture slots.
    col_slots: &'a BTreeSet<Count>,
    /// Recorded plain equality edges for transitive closure.
    eq_edges: Vec<EqEdge>,
}

impl<'a> JoinPusher<'a> {
    /// Creates a join pusher for `root` and `col_slots`.
    fn new(root: &'a mut CompiledShape, col_slots: &'a BTreeSet<Count>) -> Self {
        let ranks = collect_ranks(root);
        Self {
            root,
            ranks,
            col_slots,
            eq_edges: Vec::new(),
        }
    }

    /// Attaches a deduplicated join test onto the uniquely bound shape capturing `slot`.
    fn attach_join(&mut self, slot: Count, test: CompiledJoinTest) -> Flag {
        let mut stack = vec![&mut *self.root];
        while let Some(cur) = stack.pop() {
            if classify::shape_binds_slot(cur, slot) == Flag::Raised {
                if contains_join_test(&cur.join_tests, &test) == Flag::Lowered {
                    classify::push_boxed(&mut cur.join_tests, test);
                }
                return Flag::Raised;
            }
            stack.extend(
                cur.edges
                    .iter_mut()
                    .rev()
                    .filter(|edge| {
                        edge.seal == Seal::Exists && matches!(edge.key, EdgeKey::Unkeyed)
                    })
                    .map(|edge| &mut edge.target),
            );
        }
        Flag::Lowered
    }

    /// Attempts to push a single joinable condition onto the later-bound slot shape.
    fn try_push_condition(&mut self, cond: &CompiledCondition) -> Flag {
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
            || is_blocked_by_col_slot(self.col_slots, left_slot, left_prop) == Flag::Raised
            || is_blocked_by_col_slot(self.col_slots, right_slot, right_prop) == Flag::Raised
        {
            return Flag::Lowered;
        }
        let (EdgeRank::At(left_rank), EdgeRank::At(right_rank)) = (
            rank_of(&self.ranks, left_slot),
            rank_of(&self.ranks, right_slot),
        ) else {
            return Flag::Lowered;
        };
        if left_slot == right_slot {
            return self.attach_join(
                left_slot,
                CompiledJoinTest {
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
            self.eq_edges.push(EqEdge {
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
        self.attach_join(target_slot, test)
    }

    /// Derives transitive equality joins linking each equivalence class to its earliest-bound slot.
    fn push_transitive_equalities(&mut self) {
        let mut dsu = EqClassDsu::new();
        for &edge in &self.eq_edges {
            if let (EdgeRank::At(left_rank), EdgeRank::At(right_rank)) = (
                rank_of(&self.ranks, edge.left.slot),
                rank_of(&self.ranks, edge.right.slot),
            ) {
                let idx_a = dsu.intern(edge.left, left_rank);
                let idx_b = dsu.intern(edge.right, right_rank);
                dsu.union(idx_a, idx_b);
            }
        }
        let member_len = dsu.members.len();
        let mut group_counts = vec![0_usize; member_len];
        for member_idx in 0..member_len {
            let root_idx = dsu.find_root(Count(member_idx)).0;
            if let Some(entry) = dsu.members.get_mut(member_idx) {
                entry.0 = root_idx;
            }
            if let Some(count) = group_counts.get_mut(root_idx) {
                *count += 1;
            }
        }
        dsu.members
            .sort_unstable_by_key(|&(root_idx, member)| (root_idx, member.rank));
        let mut active = ActiveEqGroup::None;
        for (root_idx, member) in dsu.members {
            match active {
                ActiveEqGroup::Active {
                    root: active_root,
                    earliest,
                } if active_root == root_idx => {
                    if let Some(&count) = group_counts.get(root_idx)
                        && count >= 3
                        && member.slot != earliest.slot
                    {
                        match self.attach_join(
                            member.slot,
                            CompiledJoinTest {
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
}

/// Pushes cross-slot join conditions and their transitive equality consequences onto `root`.
pub(super) fn push_join_tests(
    root: &mut CompiledShape,
    mut conditions: Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) -> Vec<CompiledCondition> {
    let mut pusher = JoinPusher::new(root, col_slots);
    conditions.retain(|cond| pusher.try_push_condition(cond) == Flag::Lowered);
    pusher.push_transitive_equalities();
    conditions
}
