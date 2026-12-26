//! Cross-slot join pushdown with equality transitivity.

use super::super::types::{EdgeRank, EqEdge, GroupMember, JoinSide, SlotProp, SlotRankEntry};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledJoinTest, JoinAffix, JoinTarget,
};
use crate::direct_match::schema::{CompiledCondition, CompiledShape};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchProperty, MatchValue, Seal,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

const fn is_joinable_prop(p: MatchProperty, cmp: Comparison) -> Flag {
    let ok = match p {
        MatchProperty::Text
        | MatchProperty::Op
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::FieldIndex
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column => true,
        MatchProperty::Fact(fp) => {
            if matches!(fp, SyntaxProperty::ExpressionKey) {
                matches!(cmp, Comparison::Equal | Comparison::Unequal)
            } else {
                matches!(classify::is_col(fp), Flag::Lowered)
                    && matches!(classify::is_flow(fp), Flag::Lowered)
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

fn collect_ranks(
    s: &CompiledShape,
    exists_only: Flag,
    next_rank: &mut Count,
    ranks: &mut Vec<SlotRankEntry>,
) {
    let cur_rank = *next_rank;
    next_rank.0 += 1;
    let bound = match s.capture {
        CaptureMode::Project => Some(Count(0)),
        CaptureMode::Operand(c) => Some(c),
        CaptureMode::Local => None,
    };
    if let Some(sl) = bound {
        let valid =
            exists_only == Flag::Raised && matches!(s.capture_pattern, CapturePattern::Whole);
        if let Some(entry) = ranks.iter_mut().find(|e| e.slot == sl) {
            entry.rank = EdgeRank::Unranked;
        } else {
            ranks.push(SlotRankEntry {
                slot: sl,
                rank: if valid {
                    EdgeRank::At(cur_rank)
                } else {
                    EdgeRank::Unranked
                },
            });
        }
    }
    for e in &s.edges {
        let child_exists = if exists_only == Flag::Raised
            && e.seal == Seal::Exists
            && matches!(e.key, EdgeKey::Unkeyed)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        collect_ranks(&e.target, child_exists, next_rank, ranks);
    }
}

fn rank_of(ranks: &[SlotRankEntry], sl: Count) -> EdgeRank {
    ranks
        .iter()
        .find_map(|e| (e.slot == sl).then_some(e.rank))
        .unwrap_or(EdgeRank::Unranked)
}

fn attach_join(s: &mut CompiledShape, slot: Count, test: &CompiledJoinTest) -> Flag {
    if classify::shape_binds_slot(s, slot) == Flag::Raised {
        let mut v = s.join_tests.to_vec();
        if !v.iter().any(|x| {
            x.other == test.other
                && x.other_prop == test.other_prop
                && x.self_prop == test.self_prop
                && x.operator == test.operator
                && x.other_affix == test.other_affix
                && x.self_affix == test.self_affix
        }) {
            v.push(test.clone());
            s.join_tests = v.into_boxed_slice();
        }
        return Flag::Raised;
    }
    for e in &mut s.edges {
        if e.seal == Seal::Exists
            && matches!(e.key, EdgeKey::Unkeyed)
            && attach_join(&mut e.target, slot, test) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

fn unpack_join_side(v: &MatchValue) -> JoinSide {
    match v {
        MatchValue::Read(s, p) => JoinSide::Side {
            slot: *s,
            prop: *p,
            affix: JoinAffix::None,
        },
        MatchValue::StripPrefix(inner, fix) => match inner.as_ref() {
            MatchValue::Read(s, p @ (MatchProperty::Text | MatchProperty::Op)) => JoinSide::Side {
                slot: *s,
                prop: *p,
                affix: JoinAffix::StripPrefix(fix.as_ref().as_bytes().into()),
            },
            _ => JoinSide::Absent,
        },
        MatchValue::StripSuffix(inner, fix) => match inner.as_ref() {
            MatchValue::Read(s, p @ (MatchProperty::Text | MatchProperty::Op)) => JoinSide::Side {
                slot: *s,
                prop: *p,
                affix: JoinAffix::StripSuffix(fix.as_ref().as_bytes().into()),
            },
            _ => JoinSide::Absent,
        },
        MatchValue::Add(l, r) => match (l.as_ref(), r.as_ref()) {
            (
                MatchValue::Read(
                    s,
                    p @ (MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column),
                ),
                MatchValue::Number(n),
            )
            | (
                MatchValue::Number(n),
                MatchValue::Read(
                    s,
                    p @ (MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column),
                ),
            ) => JoinSide::Side {
                slot: *s,
                prop: *p,
                affix: JoinAffix::Add(i64::from(*n)),
            },
            _ => JoinSide::Absent,
        },
        MatchValue::Subtract(l, r) => match (l.as_ref(), r.as_ref()) {
            (
                MatchValue::Read(
                    s,
                    p @ (MatchProperty::Start
                    | MatchProperty::End
                    | MatchProperty::FieldIndex
                    | MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column),
                ),
                MatchValue::Number(n),
            ) => match i64::from(*n).checked_neg() {
                Some(neg) => JoinSide::Side {
                    slot: *s,
                    prop: *p,
                    affix: JoinAffix::Add(neg),
                },
                None => JoinSide::Absent,
            },
            _ => JoinSide::Absent,
        },
        _ => JoinSide::Absent,
    }
}

pub(super) fn push_join_tests(
    root: &mut CompiledShape,
    conditions: &mut Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) {
    let mut ranks: Vec<SlotRankEntry> = Vec::new();
    let mut next_rank = Count(0);
    collect_ranks(root, Flag::Raised, &mut next_rank, &mut ranks);

    let mut eq_edges: Vec<EqEdge> = Vec::new();
    let mut keep = Vec::with_capacity(conditions.len());
    for cc in conditions.drain(..) {
        let cmp = cc.condition.comparison;
        let pushed = if matches!(
            cmp,
            Comparison::Equal
                | Comparison::Unequal
                | Comparison::Less
                | Comparison::AtMost
                | Comparison::Greater
                | Comparison::AtLeast
        ) && let (
            JoinSide::Side {
                slot: s1,
                prop: p1,
                affix: a1,
            },
            JoinSide::Side {
                slot: s2,
                prop: p2,
                affix: a2,
            },
        ) = (
            unpack_join_side(&cc.condition.left),
            unpack_join_side(&cc.condition.right),
        ) && is_joinable_prop(p1, cmp) == Flag::Raised
            && is_joinable_prop(p2, cmp) == Flag::Raised
            && !(col_slots.contains(&s1)
                && matches!(
                    p1,
                    MatchProperty::Start | MatchProperty::End | MatchProperty::Text
                ))
            && !(col_slots.contains(&s2)
                && matches!(
                    p2,
                    MatchProperty::Start | MatchProperty::End | MatchProperty::Text
                ))
            && let (EdgeRank::At(r1), EdgeRank::At(r2)) = (rank_of(&ranks, s1), rank_of(&ranks, s2))
        {
            if s1 == s2 {
                attach_join(
                    root,
                    s1,
                    &CompiledJoinTest {
                        other: JoinTarget::SelfCand,
                        other_prop: p2,
                        other_affix: a2,
                        self_prop: p1,
                        self_affix: a1,
                        operator: cmp,
                    },
                )
            } else {
                if cmp == Comparison::Equal
                    && matches!(a1, JoinAffix::None)
                    && matches!(a2, JoinAffix::None)
                {
                    eq_edges.push(EqEdge {
                        left: SlotProp { slot: s1, prop: p1 },
                        right: SlotProp { slot: s2, prop: p2 },
                    });
                }
                let (target_slot, test) = if r1.0 < r2.0 {
                    (
                        s2,
                        CompiledJoinTest {
                            other: JoinTarget::Slot(s1),
                            other_prop: p1,
                            other_affix: a1,
                            self_prop: p2,
                            self_affix: a2,
                            operator: classify::flip_comparison(cmp),
                        },
                    )
                } else {
                    (
                        s1,
                        CompiledJoinTest {
                            other: JoinTarget::Slot(s2),
                            other_prop: p2,
                            other_affix: a2,
                            self_prop: p1,
                            self_affix: a1,
                            operator: cmp,
                        },
                    )
                };
                attach_join(root, target_slot, &test)
            }
        } else {
            Flag::Lowered
        };
        if pushed == Flag::Lowered {
            keep.push(cc);
        }
    }
    *conditions = keep;
    push_transitive_equalities(root, &eq_edges, &ranks);
}

fn find_root(p: &mut [Count], mut x: Count) -> Count {
    while p[x.0] != x {
        p[x.0] = p[p[x.0].0];
        x = p[x.0];
    }
    x
}

fn push_transitive_equalities(
    root: &mut CompiledShape,
    eq_edges: &[EqEdge],
    ranks: &[SlotRankEntry],
) {
    let mut nodes: Vec<SlotProp> = Vec::new();
    for &edge in eq_edges {
        if !nodes.contains(&edge.left) {
            nodes.push(edge.left);
        }
        if !nodes.contains(&edge.right) {
            nodes.push(edge.right);
        }
    }
    let mut parent: Vec<Count> = (0..nodes.len()).map(Count).collect();
    for &edge in eq_edges {
        if let (Some(ia), Some(ib)) = (
            nodes.iter().position(|x| x == &edge.left),
            nodes.iter().position(|x| x == &edge.right),
        ) {
            let ra = find_root(&mut parent, Count(ia));
            let rb = find_root(&mut parent, Count(ib));
            if ra != rb {
                parent[rb.0] = ra;
            }
        }
    }
    for i in 0..nodes.len() {
        let ri = find_root(&mut parent, Count(i));
        let mut group: Vec<GroupMember> = Vec::new();
        for (j, node) in nodes.iter().enumerate() {
            if find_root(&mut parent, Count(j)) == ri
                && let EdgeRank::At(rk) = rank_of(ranks, node.slot)
            {
                group.push(GroupMember {
                    rank: rk,
                    slot: node.slot,
                    prop: node.prop,
                });
            }
        }
        if group.len() < 3 {
            continue;
        }
        group.sort_unstable_by_key(|m| m.rank);
        let earliest = group[0];
        for &m in &group[1..] {
            if m.slot != earliest.slot {
                match attach_join(
                    root,
                    m.slot,
                    &CompiledJoinTest {
                        other: JoinTarget::Slot(earliest.slot),
                        other_prop: earliest.prop,
                        other_affix: JoinAffix::None,
                        self_prop: m.prop,
                        self_affix: JoinAffix::None,
                        operator: Comparison::Equal,
                    },
                ) {
                    Flag::Raised | Flag::Lowered => {}
                }
            }
        }
    }
}
