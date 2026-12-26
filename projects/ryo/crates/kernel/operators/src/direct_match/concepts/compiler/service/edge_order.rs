//! Cost-tiered edge hoisting and row-independence classification for VM emission.

use super::super::types::{BestEdge, CostBucket, EdgeCostTier, EdgeOrderKey, EdgeSlot};
use crate::direct_match::concepts::vm_ir::schema::{JoinTarget, OpSpellingFilter};
use crate::direct_match::schema::{CompiledEdge, CompiledShape};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement, Navigation, Seal};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::mem;

fn shape_touches_tokens(s: &CompiledShape) -> Flag {
    if s.element != MatchElement::Node
        || s.edges.iter().any(|ch| {
            matches!(
                ch.navigation,
                Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
            ) || shape_touches_tokens(&ch.target) == Flag::Raised
        })
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn shape_has_local_filter(s: &CompiledShape) -> Flag {
    if !s.source_one_of.is_empty()
        || !s.tags.is_empty()
        || !matches!(s.op_spellings, OpSpellingFilter::Any)
        || !s.fact_tests.is_empty()
        || !s.fact_or_tests.is_empty()
        || !s.join_tests.is_empty()
        || !s.matches.is_empty()
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn shape_has_descendant(s: &CompiledShape) -> Flag {
    if s.edges.iter().any(|ch| {
        matches!(ch.navigation, Navigation::Descendant)
            || shape_has_descendant(&ch.target) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn shape_has_absent_descendant(s: &CompiledShape) -> Flag {
    if s.edges.iter().any(|ch| {
        (matches!(ch.seal, Seal::Absent | Seal::Count(Count(0)))
            && (matches!(ch.navigation, Navigation::Descendant)
                || shape_has_descendant(&ch.target) == Flag::Raised))
            || shape_has_absent_descendant(&ch.target) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn shape_has_selective_filter(s: &CompiledShape) -> Flag {
    if shape_has_local_filter(s) == Flag::Raised
        || s.edges.iter().any(|e| {
            !matches!(e.navigation, Navigation::Descendant)
                && e.target.element == MatchElement::Node
                && shape_has_selective_filter(&e.target) == Flag::Raised
        })
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn is_pure_node_chain(s: &CompiledShape) -> Flag {
    if s.has_captures == Flag::Lowered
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
                && is_pure_node_chain(&ch.target) == Flag::Raised
        })
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn shape_has_positive_value_filter(s: &CompiledShape) -> Flag {
    if !s.source_one_of.is_empty()
        || !s.tags.is_empty()
        || !matches!(s.op_spellings, OpSpellingFilter::Any)
        || !s.fact_tests.is_empty()
        || !s.fact_or_tests.is_empty()
        || !s.matches.is_empty()
        || s.edges.iter().any(|e| {
            !matches!(e.seal, Seal::Absent | Seal::Count(Count(0)))
                && shape_has_positive_value_filter(&e.target) == Flag::Raised
        })
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

fn edge_cost_tier(e: &CompiledEdge) -> EdgeCostTier {
    if matches!(e.navigation, Navigation::Descendant) {
        if matches!(e.seal, Seal::Absent | Seal::Count(Count(0))) {
            return EdgeCostTier::AbsentDescendantGuard;
        }
        return if shape_has_positive_value_filter(&e.target) == Flag::Raised {
            EdgeCostTier::SelectiveDescendantScan
        } else {
            EdgeCostTier::DescendantScan
        };
    }
    if matches!(
        e.navigation,
        Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
    ) || e.target.element != MatchElement::Node
    {
        return EdgeCostTier::TokenScan;
    }
    let has_local = shape_has_local_filter(&e.target) == Flag::Raised;
    let has_selective = has_local || shape_has_selective_filter(&e.target) == Flag::Raised;
    if !has_selective && shape_has_absent_descendant(&e.target) == Flag::Raised {
        return EdgeCostTier::AbsentDescendantGuard;
    }
    if !has_selective && shape_has_descendant(&e.target) == Flag::Raised {
        return if shape_has_positive_value_filter(&e.target) == Flag::Raised {
            EdgeCostTier::SelectiveDescendantScan
        } else {
            EdgeCostTier::DescendantScan
        };
    }
    if !has_selective && shape_touches_tokens(&e.target) == Flag::Raised {
        return EdgeCostTier::TokenScan;
    }
    let pure_node_guard = matches!(e.key, EdgeKey::Unkeyed)
        && matches!(
            e.navigation,
            Navigation::Parent | Navigation::Field(_) | Navigation::Child
        )
        && is_pure_node_chain(&e.target) == Flag::Raised;
    if pure_node_guard {
        return EdgeCostTier::PureNodeGuard;
    }
    match e.navigation {
        Navigation::Parent
        | Navigation::Field(_)
        | Navigation::Child
        | Navigation::Declaration
        | Navigation::Shadowed => {
            if has_local || shape_has_selective_filter(&e.target) == Flag::Raised {
                EdgeCostTier::SelectiveNodeField
            } else {
                EdgeCostTier::GeneralNodeField
            }
        }
        Navigation::Nearest | Navigation::Ancestor => {
            if e.target.has_captures == Flag::Raised && !e.target.edges.is_empty() {
                EdgeCostTier::StreamingAncestor
            } else {
                EdgeCostTier::AncestorGuard
            }
        }
        Navigation::After | Navigation::Before => {
            if matches!(e.key, EdgeKey::Unkeyed) {
                EdgeCostTier::UnkeyedSibling
            } else {
                EdgeCostTier::KeyedSibling
            }
        }
        Navigation::Descendant => EdgeCostTier::DescendantScan,
        Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading => {
            EdgeCostTier::TokenScan
        }
    }
}

fn collect_bound(s: &CompiledShape, out: &mut BTreeSet<Count>) {
    match s.capture {
        CaptureMode::Project => {
            out.extend([Count(0)]);
        }
        CaptureMode::Operand(c) => {
            out.extend([c]);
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
        out.extend([owner]);
    }
    for jt in &e.target.join_tests {
        if let JoinTarget::Slot(slot) = jt.other {
            out.extend([slot]);
        }
    }
    for ch in &e.target.edges {
        collect_deps(ch, out);
    }
}

pub(super) fn hoist_cheap_structural_guards(shape: &mut CompiledShape, has_window: Flag) {
    let mut edges = mem::take(&mut shape.edges).into_vec();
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
                deps[i].retain(|k| k != s);
            }
        }
        let mut placed = vec![Flag::Lowered; n];
        let mut order = Vec::with_capacity(n);
        for _ in 0..n {
            let mut best = BestEdge::None;
            for (i, e) in edges.iter().enumerate() {
                if placed[i] == Flag::Raised {
                    continue;
                }
                let ready = bound.iter().enumerate().all(|(p, ps)| {
                    p == i || placed[p] == Flag::Raised || deps[i].is_disjoint(ps)
                });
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
                let key = EdgeOrderKey {
                    cap_bucket: CostBucket(cap_bucket),
                    tier,
                    original: Count(i),
                };
                if match best {
                    BestEdge::None => true,
                    BestEdge::Pick { key: bk, .. } => key < bk,
                } {
                    best = BestEdge::Pick { idx: Count(i), key };
                }
            }
            if let BestEdge::Pick { idx: chosen, .. } = best {
                placed[chosen.0] = Flag::Raised;
                order.push(chosen.0);
            } else {
                for (i, done) in placed.iter().enumerate() {
                    if *done == Flag::Lowered {
                        order.push(i);
                    }
                }
                break;
            }
        }
        let mut tmp: Vec<EdgeSlot> = edges.drain(..).map(EdgeSlot::Edge).collect();
        for i in order {
            if let EdgeSlot::Edge(e) = mem::replace(&mut tmp[i], EdgeSlot::Empty) {
                edges.push(e);
            }
        }
    }
    shape.edges = edges.into_boxed_slice();
}

fn collect_inner_slots(s: &CompiledShape, out: &mut BTreeSet<Count>) {
    match s.capture {
        CaptureMode::Project => {
            out.extend([Count(0)]);
        }
        CaptureMode::Operand(c) => {
            out.extend([c]);
        }
        CaptureMode::Local => {}
    }
    for e in &s.edges {
        collect_inner_slots(&e.target, out);
    }
}

fn uses_outer_slot(s: &CompiledShape, inner: &BTreeSet<Count>) -> Flag {
    if s.join_tests.iter().any(|jt| match jt.other {
        JoinTarget::Slot(slot) => !inner.contains(&slot),
        JoinTarget::SelfCand => false,
    }) {
        return Flag::Raised;
    }
    for e in &s.edges {
        if let EdgeKey::Equal { owner, .. } = e.key
            && !inner.contains(&owner)
        {
            return Flag::Raised;
        }
        if uses_outer_slot(&e.target, inner) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

pub(super) fn mark_row_independent_edges(shape: &mut CompiledShape) {
    for e in &mut shape.edges {
        mark_row_independent_edges(&mut e.target);
        if matches!(e.key, EdgeKey::Unkeyed) {
            let mut inner = BTreeSet::new();
            collect_inner_slots(&e.target, &mut inner);
            if uses_outer_slot(&e.target, &inner) == Flag::Lowered {
                e.row_independent = Flag::Raised;
            }
        }
    }
}
