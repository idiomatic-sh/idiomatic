//! Cross-slot join pushdown with equality transitivity.

use super::pushdown::{flip_comparison, shape_binds_slot};
use super::{is_col, is_flow};
use crate::direct_match::schema::{
    CapturePattern, CompiledCondition, CompiledJoinTest, CompiledShape, JoinAffix,
};
use ryo_language::SyntaxProperty;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchProperty, MatchValue, Seal,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

const fn is_joinable_prop(p: MatchProperty, cmp: Comparison) -> bool {
    match p {
        MatchProperty::Text
        | MatchProperty::Op
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::FieldIndex => true,
        MatchProperty::Fact(fp) => {
            if matches!(fp, SyntaxProperty::ExpressionKey) {
                matches!(cmp, Comparison::Equal | Comparison::Unequal)
            } else {
                !is_col(fp) && !is_flow(fp) && !matches!(fp, SyntaxProperty::NumericOrder)
            }
        }
        MatchProperty::File
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column => false,
    }
}

pub(super) fn push_join_tests(
    root: &mut CompiledShape,
    conditions: &mut Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) {
    fn collect_ranks(
        s: &CompiledShape,
        exists_only: bool,
        next_rank: &mut usize,
        ranks: &mut Vec<(Count, Option<usize>)>,
    ) {
        let cur_rank = *next_rank;
        *next_rank += 1;
        let bound = match s.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(c) => Some(c),
            CaptureMode::Local => None,
        };
        if let Some(sl) = bound {
            let valid = exists_only && matches!(s.capture_pattern, CapturePattern::Whole);
            if let Some(entry) = ranks.iter_mut().find(|(k, _)| *k == sl) {
                entry.1 = None;
            } else {
                ranks.push((sl, valid.then_some(cur_rank)));
            }
        }
        for e in &s.edges {
            collect_ranks(
                &e.target,
                exists_only && e.seal == Seal::Exists && matches!(e.key, EdgeKey::Unkeyed),
                next_rank,
                ranks,
            );
        }
    }
    let mut ranks: Vec<(Count, Option<usize>)> = Vec::new();
    let mut next_rank = 0_usize;
    collect_ranks(root, true, &mut next_rank, &mut ranks);
    let rank_of = |sl: Count| {
        ranks
            .iter()
            .find_map(|(k, r)| (*k == sl).then_some(*r))
            .flatten()
    };

    fn attach_join(s: &mut CompiledShape, slot: Count, test: &CompiledJoinTest) -> bool {
        if shape_binds_slot(s, slot) {
            let mut v = s.join_tests.to_vec();
            if !v.iter().any(|x| {
                x.other_slot == test.other_slot
                    && x.other_prop == test.other_prop
                    && x.self_prop == test.self_prop
                    && x.operator == test.operator
                    && matches!(
                        (&x.other_affix, &test.other_affix),
                        (JoinAffix::None, JoinAffix::None)
                    )
                    && matches!(
                        (&x.self_affix, &test.self_affix),
                        (JoinAffix::None, JoinAffix::None)
                    )
            }) {
                v.push(test.clone());
                s.join_tests = v.into_boxed_slice();
            }
            return true;
        }
        for e in &mut s.edges {
            if e.seal == Seal::Exists
                && matches!(e.key, EdgeKey::Unkeyed)
                && attach_join(&mut e.target, slot, test)
            {
                return true;
            }
        }
        false
    }

    fn unpack_join_side(v: &MatchValue) -> Option<(Count, MatchProperty, JoinAffix)> {
        match v {
            MatchValue::Read(s, p) => Some((*s, *p, JoinAffix::None)),
            MatchValue::StripPrefix(inner, fix) => match inner.as_ref() {
                MatchValue::Read(s, p @ (MatchProperty::Text | MatchProperty::Op)) => {
                    Some((*s, *p, JoinAffix::StripPrefix(fix.as_ref().as_bytes().into())))
                }
                _ => None,
            },
            MatchValue::StripSuffix(inner, fix) => match inner.as_ref() {
                MatchValue::Read(s, p @ (MatchProperty::Text | MatchProperty::Op)) => {
                    Some((*s, *p, JoinAffix::StripSuffix(fix.as_ref().as_bytes().into())))
                }
                _ => None,
            },
            _ => None,
        }
    }

    let mut eq_edges: Vec<((Count, MatchProperty), (Count, MatchProperty))> = Vec::new();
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
        ) && let (Some((s1, p1, a1)), Some((s2, p2, a2))) = (
            unpack_join_side(&cc.condition.left),
            unpack_join_side(&cc.condition.right),
        ) && s1 != s2
            && is_joinable_prop(p1, cmp)
            && is_joinable_prop(p2, cmp)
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
            && let (Some(r1), Some(r2)) = (rank_of(s1), rank_of(s2))
        {
            if cmp == Comparison::Equal
                && matches!(a1, JoinAffix::None)
                && matches!(a2, JoinAffix::None)
            {
                eq_edges.push(((s1, p1), (s2, p2)));
            }
            let (target_slot, test) = if r1 < r2 {
                (
                    s2,
                    CompiledJoinTest {
                        other_slot: s1,
                        other_prop: p1,
                        other_affix: a1,
                        self_prop: p2,
                        self_affix: a2,
                        operator: flip_comparison(cmp),
                    },
                )
            } else {
                (
                    s1,
                    CompiledJoinTest {
                        other_slot: s2,
                        other_prop: p2,
                        other_affix: a2,
                        self_prop: p1,
                        self_affix: a1,
                        operator: cmp,
                    },
                )
            };
            attach_join(root, target_slot, &test)
        } else {
            false
        };
        if !pushed {
            keep.push(cc);
        }
    }
    *conditions = keep;
    push_transitive_equalities(root, &eq_edges, &rank_of, attach_join);
}

fn push_transitive_equalities(
    root: &mut CompiledShape,
    eq_edges: &[((Count, MatchProperty), (Count, MatchProperty))],
    rank_of: &impl Fn(Count) -> Option<usize>,
    attach_join: fn(&mut CompiledShape, Count, &CompiledJoinTest) -> bool,
) {
    let mut nodes: Vec<(Count, MatchProperty)> = Vec::new();
    for &(a, b) in eq_edges {
        if !nodes.contains(&a) {
            nodes.push(a);
        }
        if !nodes.contains(&b) {
            nodes.push(b);
        }
    }
    let mut parent: Vec<usize> = (0..nodes.len()).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for &(a, b) in eq_edges {
        if let (Some(ia), Some(ib)) = (
            nodes.iter().position(|x| x == &a),
            nodes.iter().position(|x| x == &b),
        ) {
            let (ra, rb) = (find(&mut parent, ia), find(&mut parent, ib));
            if ra != rb {
                parent[rb] = ra;
            }
        }
    }
    for i in 0..nodes.len() {
        let ri = find(&mut parent, i);
        let mut group: Vec<(usize, Count, MatchProperty)> = Vec::new();
        for j in 0..nodes.len() {
            if find(&mut parent, j) == ri
                && let Some(rk) = rank_of(nodes[j].0)
            {
                group.push((rk, nodes[j].0, nodes[j].1));
            }
        }
        if group.len() < 3 {
            continue;
        }
        group.sort_unstable_by_key(|(rk, _, _)| *rk);
        let (_, earliest_slot, earliest_prop) = group[0];
        for &(_, sl, pr) in &group[1..] {
            if sl != earliest_slot {
                let _ = attach_join(
                    root,
                    sl,
                    &CompiledJoinTest {
                        other_slot: earliest_slot,
                        other_prop: earliest_prop,
                        other_affix: JoinAffix::None,
                        self_prop: pr,
                        self_affix: JoinAffix::None,
                        operator: Comparison::Equal,
                    },
                );
            }
        }
    }
}
