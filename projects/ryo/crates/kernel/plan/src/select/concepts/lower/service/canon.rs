//! Deterministic preorder canonicalization of 128-bit random auto-bound variable handles.

use super::super::types::{AutoOrdinal, AutoTag};
use super::canon_expr;
use crate::query_builder::types::{FactDisjunction, LexicalTest, NodeTest};
use crate::select::errors::ArenaLowerError;
use crate::select::types::{
    ArenaCond, ArenaEdge, Arm, CountSelector, CrossOperation, CrossSelector, DistinctBy,
    EmitTarget, PropRef, Query, Selector, StepKey, StepNode, VarBinding,
};
use rustc_hash::{FxBuildHasher, FxHashMap};

/// Collect auto-bound ordinals from one `StepNode`.
fn collect_step_node(node: &StepNode) -> Vec<AutoTag> {
    let mut out = Vec::new();
    if let VarBinding::Bound(var) = node.binding
        && let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(var)
    {
        out.push(ord);
    }
    out.extend(node.joins.iter().filter_map(|join| {
        match canon_expr::var_auto_ordinal(join.other) {
            AutoOrdinal::Found(ord) => Some(ord),
            AutoOrdinal::Absent => None,
        }
    }));
    out.extend(node.auto_tests.iter().filter_map(|test| match test {
        NodeTest::Join { other, .. } => match canon_expr::parse_auto_capture(other) {
            AutoOrdinal::Found(ord) => Some(ord),
            AutoOrdinal::Absent => None,
        },
        NodeTest::Tag(_)
        | NodeTest::Op(_)
        | NodeTest::ExcludeOp(_)
        | NodeTest::Text(_)
        | NodeTest::TextIn(_)
        | NodeTest::TextNotIn(_)
        | NodeTest::StartsWith(_)
        | NodeTest::NotStartsWith(_)
        | NodeTest::EndsWith(_)
        | NodeTest::NotEndsWith(_)
        | NodeTest::Line(_)
        | NodeTest::LineHead
        | NodeTest::Matches(_)
        | NodeTest::Excludes(_)
        | NodeTest::Capture(_)
        | NodeTest::Fact(_) => None,
    }));
    out.extend(node.line_tests.iter().filter_map(|test| match test {
        LexicalTest::Join { other, .. } => match canon_expr::parse_auto_capture(other) {
            AutoOrdinal::Found(ord) => Some(ord),
            AutoOrdinal::Absent => None,
        },
        LexicalTest::Text(_)
        | LexicalTest::TextIn(_)
        | LexicalTest::TextNotIn(_)
        | LexicalTest::StartsWith(_)
        | LexicalTest::NotStartsWith(_)
        | LexicalTest::EndsWith(_)
        | LexicalTest::NotEndsWith(_)
        | LexicalTest::Line(_)
        | LexicalTest::LineHead
        | LexicalTest::Matches(_)
        | LexicalTest::Excludes(_)
        | LexicalTest::Capture(_)
        | LexicalTest::Fact(_) => None,
    }));
    out.extend(node.conds.iter().flat_map(canon_expr::collect_fact_cond));
    out
}

/// Collect auto-bound ordinals from one `EmitTarget`.
fn collect_emit_target(target: &EmitTarget) -> Vec<AutoTag> {
    let mut out = Vec::new();
    match target {
        EmitTarget::Root | EmitTarget::First | EmitTarget::FullLine => {}
        EmitTarget::FirstVar(v) | EmitTarget::LineVar(v) | EmitTarget::Var(v) => {
            if let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(*v) {
                out.push(ord);
            }
        }
        EmitTarget::Span(a, b) | EmitTarget::Keyed { primary: a, key: b } => {
            if let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(*a) {
                out.push(ord);
            }
            if let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(*b) {
                out.push(ord);
            }
        }
        EmitTarget::Bounds {
            primary,
            start,
            end,
        } => {
            if let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(*primary) {
                out.push(ord);
            }
            if let AutoOrdinal::Found(ord) = canon_expr::collect_emit_bound(start) {
                out.push(ord);
            }
            if let AutoOrdinal::Found(ord) = canon_expr::collect_emit_bound(end) {
                out.push(ord);
            }
        }
    }
    out
}

/// Collect auto-bound ordinals from one `Selector` in deterministic preorder.
fn collect_selector(sel: &Selector) -> Vec<AutoTag> {
    let mut out = Vec::new();
    out.extend(sel.arena.nodes.iter().flat_map(collect_step_node));
    out.extend(sel.arena.edges.iter().flat_map(|edge| match edge.key {
        StepKey::SameProp { owner, sibling, .. } => {
            let mut pair = Vec::new();
            if let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(owner) {
                pair.push(ord);
            }
            if let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(sibling) {
                pair.push(ord);
            }
            pair
        }
        StepKey::Auto => Vec::new(),
    }));
    out.extend(collect_emit_target(&sel.emit_target));
    out.extend(sel.conditions.iter().flat_map(|cond| {
        let mut pair = Vec::new();
        if let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(cond.lhs.var) {
            pair.push(ord);
        }
        if let AutoOrdinal::Found(ord) = canon_expr::var_auto_ordinal(cond.rhs.var) {
            pair.push(ord);
        }
        pair
    }));
    out.extend(sel.or_groups.iter().flat_map(|group| {
        group
            .branches
            .iter()
            .flat_map(|branch| branch.iter().flat_map(canon_expr::collect_fact_cond))
    }));
    out.extend(
        sel.payload_fields
            .iter()
            .flat_map(canon_expr::collect_emit_field),
    );
    out.extend(canon_expr::collect_suppression(&sel.suppression));
    out
}

/// Collect auto-bound ordinals from one `Arm`.
fn collect_arm(arm: &Arm) -> Vec<AutoTag> {
    let mut out = Vec::new();
    match arm {
        Arm::Single(sel) => out.extend(collect_selector(sel)),
        Arm::Group(group) => {
            out.extend(collect_selector(&group.source));
            out.extend(group.keys.iter().flat_map(canon_expr::collect_key_side));
            if let DistinctBy::By(side) = &group.distinct {
                out.extend(canon_expr::collect_key_side(side));
            }
            out.extend(
                group
                    .payload_fields
                    .iter()
                    .flat_map(canon_expr::collect_emit_field),
            );
            out.extend(canon_expr::collect_suppression(&group.suppression));
        }
        Arm::Cross(cross) => {
            match &cross.operation {
                CrossOperation::Matching { left, right, on }
                | CrossOperation::Without { left, right, on } => {
                    out.extend(collect_selector(left));
                    out.extend(collect_selector(right));
                    out.extend(canon_expr::collect_match_key(on));
                }
                CrossOperation::Cycles { edges, from, to }
                | CrossOperation::ReachableCount {
                    edges, from, to, ..
                } => {
                    out.extend(collect_selector(edges));
                    out.extend(canon_expr::collect_key_side(from));
                    out.extend(canon_expr::collect_key_side(to));
                }
            }
            out.extend(
                cross
                    .payload_fields
                    .iter()
                    .flat_map(canon_expr::collect_emit_field),
            );
            out.extend(canon_expr::collect_suppression(&cross.suppression));
        }
    }
    out
}

/// Rewrite one `Selector` through `map`.
fn rewrite_selector(
    mut sel: Selector,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> Result<Selector, ArenaLowerError> {
    sel.arena.nodes = sel
        .arena
        .nodes
        .into_iter()
        .map(|node| canon_expr::rewrite_step_node(node, map))
        .collect::<Result<Vec<_>, ArenaLowerError>>()?;
    sel.arena.edges = sel
        .arena
        .edges
        .into_iter()
        .map(|mut edge| {
            if let StepKey::SameProp {
                owner,
                sibling,
                property,
            } = edge.key
            {
                edge.key = StepKey::SameProp {
                    owner: canon_expr::rewrite_var(owner, map),
                    sibling: canon_expr::rewrite_var(sibling, map),
                    property,
                };
            }
            ArenaEdge { ..edge }
        })
        .collect();
    sel.emit_target = canon_expr::rewrite_emit_target(sel.emit_target, map);
    sel.conditions = sel
        .conditions
        .into_iter()
        .map(|cond| ArenaCond {
            lhs: PropRef {
                var: canon_expr::rewrite_var(cond.lhs.var, map),
                property: cond.lhs.property,
            },
            comparison: cond.comparison,
            rhs: PropRef {
                var: canon_expr::rewrite_var(cond.rhs.var, map),
                property: cond.rhs.property,
            },
        })
        .collect();
    sel.or_groups = sel
        .or_groups
        .into_iter()
        .map(|group| {
            let branches = group
                .branches
                .into_iter()
                .map(|branch| {
                    branch
                        .into_iter()
                        .map(|cond| canon_expr::rewrite_fact_cond(cond, map))
                        .collect::<Result<Vec<_>, ArenaLowerError>>()
                })
                .collect::<Result<Vec<_>, ArenaLowerError>>()?;
            Ok(FactDisjunction { branches })
        })
        .collect::<Result<Vec<_>, ArenaLowerError>>()?;
    sel.payload_fields = sel
        .payload_fields
        .into_iter()
        .map(|field| canon_expr::rewrite_emit_field(field, map))
        .collect::<Result<Vec<_>, ArenaLowerError>>()?;
    sel.suppression = canon_expr::rewrite_suppression(sel.suppression, map);
    Ok(sel)
}

/// Rewrite one `Arm` through `map`.
fn rewrite_arm(arm: Arm, map: &FxHashMap<AutoTag, AutoTag>) -> Result<Arm, ArenaLowerError> {
    match arm {
        Arm::Single(sel) => Ok(Arm::Single(Box::new(rewrite_selector(*sel, map)?))),
        Arm::Group(mut group) => {
            group.source = rewrite_selector(group.source, map)?;
            group.keys = group
                .keys
                .into_iter()
                .map(|side| canon_expr::rewrite_key_side(side, map))
                .collect::<Result<Vec<_>, ArenaLowerError>>()?;
            group.distinct = match group.distinct {
                DistinctBy::AllRows => DistinctBy::AllRows,
                DistinctBy::By(side) => DistinctBy::By(canon_expr::rewrite_key_side(side, map)?),
            };
            group.payload_fields = group
                .payload_fields
                .into_iter()
                .map(|field| canon_expr::rewrite_emit_field(field, map))
                .collect::<Result<Vec<_>, ArenaLowerError>>()?;
            group.suppression = canon_expr::rewrite_suppression(group.suppression, map);
            Ok(Arm::Group(Box::new(CountSelector { ..*group })))
        }
        Arm::Cross(mut cross) => {
            cross.operation = match cross.operation {
                CrossOperation::Matching { left, right, on } => CrossOperation::Matching {
                    left: rewrite_selector(left, map)?,
                    right: rewrite_selector(right, map)?,
                    on: canon_expr::rewrite_match_key(on, map)?,
                },
                CrossOperation::Without { left, right, on } => CrossOperation::Without {
                    left: rewrite_selector(left, map)?,
                    right: rewrite_selector(right, map)?,
                    on: canon_expr::rewrite_match_key(on, map)?,
                },
                CrossOperation::Cycles { edges, from, to } => CrossOperation::Cycles {
                    edges: rewrite_selector(edges, map)?,
                    from: canon_expr::rewrite_key_side(from, map)?,
                    to: canon_expr::rewrite_key_side(to, map)?,
                },
                CrossOperation::ReachableCount {
                    edges,
                    from,
                    to,
                    threshold,
                } => CrossOperation::ReachableCount {
                    edges: rewrite_selector(edges, map)?,
                    from: canon_expr::rewrite_key_side(from, map)?,
                    to: canon_expr::rewrite_key_side(to, map)?,
                    threshold,
                },
            };
            cross.payload_fields = cross
                .payload_fields
                .into_iter()
                .map(|field| canon_expr::rewrite_emit_field(field, map))
                .collect::<Result<Vec<_>, ArenaLowerError>>()?;
            cross.suppression = canon_expr::rewrite_suppression(cross.suppression, map);
            Ok(Arm::Cross(Box::new(CrossSelector { ..*cross })))
        }
    }
}

/// Canonicalize all 128-bit random auto-bound variable handles in `query` into deterministic preorder ordinals.
pub(super) fn canonicalize_query(mut query: Query) -> Result<Query, ArenaLowerError> {
    let mut seen: Vec<AutoTag> = Vec::new();
    seen.extend(query.matches.iter().flat_map(collect_arm));
    seen.extend(query.exclusions.iter().flat_map(collect_selector));
    seen.extend(canon_expr::collect_suppression(&query.suppression));
    if seen.is_empty() {
        return Ok(query);
    }
    let mut map: FxHashMap<AutoTag, AutoTag> =
        FxHashMap::with_capacity_and_hasher(seen.len(), FxBuildHasher);
    let mut next = 0_u128;
    for ord in seen {
        if !map.contains_key(&ord) {
            map.extend([(ord, AutoTag(next))]);
            next += 1_u128;
        }
    }
    query.matches = query
        .matches
        .into_iter()
        .map(|arm| rewrite_arm(arm, &map))
        .collect::<Result<Vec<_>, ArenaLowerError>>()?;
    query.exclusions = query
        .exclusions
        .into_iter()
        .map(|excl| rewrite_selector(excl, &map))
        .collect::<Result<Vec<_>, ArenaLowerError>>()?;
    query.suppression = canon_expr::rewrite_suppression(query.suppression, &map);
    Ok(query)
}
