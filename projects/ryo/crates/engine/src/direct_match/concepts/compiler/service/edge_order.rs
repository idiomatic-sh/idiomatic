//! Cost-tiered edge hoisting and row-independence classification for VM emission.

use crate::direct_match::schema::{CompiledEdge, CompiledShape, OpSpellingFilter};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement, Navigation, Seal};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EdgeCostTier {
    PureNodeGuard = 0,
    SelectiveNodeField = 1,
    GeneralNodeField = 2,
    AncestorOrKeyedSib = 3,
    UnkeyedSibling = 4,
    TokenScan = 5,
    DescendantScan = 6,
}

fn shape_touches_tokens(s: &CompiledShape) -> bool {
    s.element != MatchElement::Node
        || s.edges.iter().any(|ch| {
            matches!(
                ch.navigation,
                Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
            ) || shape_touches_tokens(&ch.target)
        })
}

fn shape_has_local_filter(s: &CompiledShape) -> bool {
    !s.source_one_of.is_empty()
        || !s.tags.is_empty()
        || !matches!(s.op_spellings, OpSpellingFilter::Any)
        || !s.fact_tests.is_empty()
        || !s.fact_or_tests.is_empty()
        || !s.join_tests.is_empty()
        || !s.matches.is_empty()
}

fn shape_has_descendant(s: &CompiledShape) -> bool {
    s.edges.iter().any(|ch| {
        matches!(ch.navigation, Navigation::Descendant) || shape_has_descendant(&ch.target)
    })
}

fn shape_has_selective_filter(s: &CompiledShape) -> bool {
    shape_has_local_filter(s)
        || s.edges.iter().any(|e| {
            !matches!(e.navigation, Navigation::Descendant)
                && e.target.element == MatchElement::Node
                && shape_has_selective_filter(&e.target)
        })
}

fn is_pure_node_chain(s: &CompiledShape) -> bool {
    s.has_captures == Flag::Lowered
        && s.fact_tests.is_empty()
        && s.fact_or_tests.is_empty()
        && s.join_tests.is_empty()
        && s.element == MatchElement::Node
        && s.edges.iter().all(|ch| {
            matches!(ch.key, EdgeKey::Unkeyed)
                && matches!(
                    ch.navigation,
                    Navigation::Parent | Navigation::Field(_) | Navigation::Child
                )
                && is_pure_node_chain(&ch.target)
        })
}

fn edge_cost_tier(e: &CompiledEdge) -> EdgeCostTier {
    if matches!(e.navigation, Navigation::Descendant) {
        return EdgeCostTier::DescendantScan;
    }
    if matches!(
        e.navigation,
        Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
    ) || e.target.element != MatchElement::Node
    {
        return EdgeCostTier::TokenScan;
    }
    let has_local = shape_has_local_filter(&e.target);
    if !has_local && shape_has_descendant(&e.target) {
        return EdgeCostTier::DescendantScan;
    }
    if !has_local && shape_touches_tokens(&e.target) {
        return EdgeCostTier::TokenScan;
    }
    let pure_node_guard = matches!(e.key, EdgeKey::Unkeyed)
        && matches!(
            e.navigation,
            Navigation::Parent | Navigation::Field(_) | Navigation::Child
        )
        && is_pure_node_chain(&e.target);
    if pure_node_guard {
        return EdgeCostTier::PureNodeGuard;
    }
    match e.navigation {
        Navigation::Parent | Navigation::Field(_) | Navigation::Child => {
            if has_local || shape_has_selective_filter(&e.target) {
                EdgeCostTier::SelectiveNodeField
            } else {
                EdgeCostTier::GeneralNodeField
            }
        }
        Navigation::Nearest | Navigation::Ancestor => EdgeCostTier::AncestorOrKeyedSib,
        Navigation::After | Navigation::Before => {
            if matches!(e.key, EdgeKey::Unkeyed) {
                EdgeCostTier::UnkeyedSibling
            } else {
                EdgeCostTier::AncestorOrKeyedSib
            }
        }
        Navigation::Descendant => EdgeCostTier::DescendantScan,
        Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading => {
            EdgeCostTier::TokenScan
        }
    }
}

pub(super) fn hoist_cheap_structural_guards(shape: &mut CompiledShape, has_window: Flag) {
    fn collect_bound(s: &CompiledShape, out: &mut BTreeSet<Count>) {
        match s.capture {
            CaptureMode::Project => {
                let _ = out.insert(Count(0));
            }
            CaptureMode::Operand(c) => {
                let _ = out.insert(c);
            }
            CaptureMode::Local => {}
        }
        for e in &s.edges {
            if !matches!(e.seal, Seal::Absent | Seal::Count(Count(0))) {
                collect_bound(&e.target, out);
            }
        }
    }
    fn collect_deps(e: &CompiledEdge, out: &mut BTreeSet<Count>) {
        if let EdgeKey::Equal { owner, .. } = e.key {
            let _ = out.insert(owner);
        }
        for jt in &e.target.join_tests {
            let _ = out.insert(jt.other_slot);
        }
        for ch in &e.target.edges {
            collect_deps(ch, out);
        }
    }
    let mut edges = std::mem::take(&mut shape.edges).into_vec();
    for e in &mut edges {
        hoist_cheap_structural_guards(&mut e.target, has_window);
    }
    let n = edges.len();
    if n > 1 {
        let preserve_cap = has_window == Flag::Raised
            && edges
                .iter()
                .filter(|e| {
                    !matches!(e.seal, Seal::Absent | Seal::Count(Count(0)))
                        && e.target.has_captures == Flag::Raised
                })
                .count()
                > 1;
        let mut bound = vec![BTreeSet::new(); n];
        let mut deps = vec![BTreeSet::new(); n];
        for (i, e) in edges.iter().enumerate() {
            if !matches!(e.seal, Seal::Absent | Seal::Count(Count(0))) {
                collect_bound(&e.target, &mut bound[i]);
            }
            collect_deps(e, &mut deps[i]);
            for s in &bound[i] {
                let _ = deps[i].remove(s);
            }
        }
        let mut placed = vec![false; n];
        let mut order = Vec::with_capacity(n);
        for _ in 0..n {
            let mut best: Option<(usize, (u8, EdgeCostTier, usize))> = None;
            for (i, e) in edges.iter().enumerate() {
                if placed[i] {
                    continue;
                }
                let ready = bound
                    .iter()
                    .enumerate()
                    .all(|(p, ps)| p == i || placed[p] || deps[i].is_disjoint(ps));
                if !ready {
                    continue;
                }
                let is_cap = !matches!(e.seal, Seal::Absent | Seal::Count(Count(0)))
                    && e.target.has_captures == Flag::Raised;
                let raw_tier = edge_cost_tier(e);
                let cap_bucket = if !preserve_cap {
                    0_u8
                } else if is_cap {
                    1_u8
                } else if raw_tier >= EdgeCostTier::TokenScan {
                    2_u8
                } else {
                    0_u8
                };
                let tier = if cap_bucket == 1 {
                    EdgeCostTier::DescendantScan
                } else {
                    raw_tier
                };
                let key = (cap_bucket, tier, i);
                if best.is_none_or(|(_, bk)| key < bk) {
                    best = Some((i, key));
                }
            }
            if let Some((chosen, _)) = best {
                placed[chosen] = true;
                order.push(chosen);
            } else {
                for (i, done) in placed.iter().enumerate() {
                    if !*done {
                        order.push(i);
                    }
                }
                break;
            }
        }
        let mut tmp: Vec<Option<CompiledEdge>> = edges.drain(..).map(Some).collect();
        for i in order {
            if let Some(e) = tmp[i].take() {
                edges.push(e);
            }
        }
    }
    shape.edges = edges.into_boxed_slice();
}

pub(super) fn mark_row_independent_edges(shape: &mut CompiledShape) {
    fn collect_inner_slots(s: &CompiledShape, out: &mut BTreeSet<Count>) {
        match s.capture {
            CaptureMode::Project => {
                let _ = out.insert(Count(0));
            }
            CaptureMode::Operand(c) => {
                let _ = out.insert(c);
            }
            CaptureMode::Local => {}
        }
        for e in &s.edges {
            collect_inner_slots(&e.target, out);
        }
    }
    fn uses_outer_slot(s: &CompiledShape, inner: &BTreeSet<Count>) -> bool {
        if s.join_tests.iter().any(|jt| !inner.contains(&jt.other_slot)) {
            return true;
        }
        for e in &s.edges {
            if let EdgeKey::Equal { owner, .. } = e.key
                && !inner.contains(&owner)
            {
                return true;
            }
            if uses_outer_slot(&e.target, inner) {
                return true;
            }
        }
        false
    }
    for e in &mut shape.edges {
        mark_row_independent_edges(&mut e.target);
        if matches!(e.key, EdgeKey::Unkeyed) {
            let mut inner = BTreeSet::new();
            collect_inner_slots(&e.target, &mut inner);
            if !uses_outer_slot(&e.target, &inner) {
                e.row_independent = Flag::Raised;
            }
        }
    }
}
