//! Iterative expression, capture, and variable canonicalization helpers for auto-bound handles.

use super::super::types::{AutoOrdinal, AutoTag, CanonExprStep, CaptureRewrite, ExprCaptureItem};
use crate::query_builder::types::{
    CaptureName, EmitBound, FactCondition, FactDisjunction, FactExpr, FactSeries, LexicalTest,
    LiteralText, NodeTest, SuppressionPolicy, SuppressionScope,
};
use crate::select::constants::{AUTO_BIND_PREFIX, EMPTY_LITERAL, ROOT_VAR_CAPTURE};
use crate::select::errors::ArenaLowerError;
use crate::select::types::{
    AutoKey, EmitField, EmitTarget, EmitValue, KeyPair, MatchKey, MatchKeySide, NodeVar,
    NodeVarKind, PropRef, StepNode, VarBinding,
};
use rustc_hash::FxHashMap;
use ryo_relations::table::types::Count;
use std::mem;

/// Parse a `_b<digits>` auto-bound capture name back into its raw identifier.
pub(super) fn parse_auto_capture(name: &CaptureName) -> AutoOrdinal {
    let Some(rest) = name.as_ref().strip_prefix(AUTO_BIND_PREFIX) else {
        return AutoOrdinal::Absent;
    };
    match rest.parse::<u128>() {
        Ok(tag) => AutoOrdinal::Found(AutoTag(tag)),
        Err(_) => AutoOrdinal::Absent,
    }
}

/// Extract an auto-bound identifier from `var` when `var.kind` is [`NodeVarKind::Auto`].
pub(super) const fn var_auto_ordinal(var: NodeVar) -> AutoOrdinal {
    match var.kind {
        NodeVarKind::Auto(tag) => AutoOrdinal::Found(AutoTag(tag.0)),
        NodeVarKind::Scoped { .. } => AutoOrdinal::Absent,
    }
}

/// Collect auto-bound identifiers from one `FactExpr` iteratively (zero recursion).
pub(super) fn collect_fact_expr(root: &FactExpr) -> Vec<AutoTag> {
    let mut out = Vec::with_capacity(4_usize);
    let mut stack = vec![ExprCaptureItem::Expr(root)];
    while let Some(item) = stack.pop() {
        match item {
            ExprCaptureItem::Expr(expr) => match expr {
                FactExpr::Read(cap, _)
                | FactExpr::LeadingGap(cap)
                | FactExpr::TrailingGap(cap)
                | FactExpr::AncestorCount(cap, _)
                | FactExpr::ChildCount(cap, _) => {
                    if let AutoOrdinal::Found(ord) = parse_auto_capture(cap) {
                        out.push(ord);
                    }
                }
                FactExpr::Between(a, b) => {
                    if let AutoOrdinal::Found(ord) = parse_auto_capture(a) {
                        out.push(ord);
                    }
                    if let AutoOrdinal::Found(ord) = parse_auto_capture(b) {
                        out.push(ord);
                    }
                }
                FactExpr::Tuple(items) => {
                    stack.extend(items.iter().rev().map(ExprCaptureItem::Expr));
                }
                FactExpr::StripPrefix(inner, _)
                | FactExpr::StripSuffix(inner, _)
                | FactExpr::Lower(inner)
                | FactExpr::NaturalKey(inner)
                | FactExpr::CharLen(inner)
                | FactExpr::CountMatches(inner, _)
                | FactExpr::DistinctMatches(inner, _)
                | FactExpr::FirstInFile(inner)
                | FactExpr::PrevInFile(inner)
                | FactExpr::PriorCountInFile(inner)
                | FactExpr::CountInFile(inner) => stack.push(ExprCaptureItem::Expr(inner)),
                FactExpr::Concat(l, r) | FactExpr::Add(l, r) | FactExpr::Subtract(l, r) => {
                    stack.push(ExprCaptureItem::Expr(r));
                    stack.push(ExprCaptureItem::Expr(l));
                }
                FactExpr::Maximum(series) | FactExpr::DistinctCount(series) => {
                    stack.push(ExprCaptureItem::Series(series));
                }
                FactExpr::Path(_)
                | FactExpr::Text(_)
                | FactExpr::TextSet(_)
                | FactExpr::TupleSet(_)
                | FactExpr::Number(_) => {}
            },
            ExprCaptureItem::Series(series) => match series {
                FactSeries::Start(cap) | FactSeries::Column(cap, _) => {
                    if let AutoOrdinal::Found(ord) = parse_auto_capture(cap) {
                        out.push(ord);
                    }
                }
                FactSeries::Difference(l, r) | FactSeries::PriorMax(l, r) => {
                    stack.push(ExprCaptureItem::Series(r));
                    stack.push(ExprCaptureItem::Series(l));
                }
                FactSeries::Value(inner) => stack.push(ExprCaptureItem::Expr(inner)),
            },
        }
    }
    out
}

/// Collect auto-bound ordinals from one `FactCondition`.
pub(super) fn collect_fact_cond(cond: &FactCondition) -> Vec<AutoTag> {
    let mut out = collect_fact_expr(&cond.lhs);
    out.extend(collect_fact_expr(&cond.rhs));
    out
}

/// Collect auto-bound ordinals from one `SuppressionPolicy`.
pub(super) fn collect_suppression(policy: &SuppressionPolicy) -> Vec<AutoTag> {
    match policy {
        SuppressionPolicy::Scoped {
            scope: SuppressionScope::Binding(cap),
            ..
        } => match parse_auto_capture(cap) {
            AutoOrdinal::Found(ord) => vec![ord],
            AutoOrdinal::Absent => Vec::new(),
        },
        SuppressionPolicy::None
        | SuppressionPolicy::Scoped { .. }
        | SuppressionPolicy::Comments { .. }
        | SuppressionPolicy::AuditComments { .. } => Vec::new(),
    }
}

/// Collect auto-bound ordinals from one `EmitBound`.
pub(super) fn collect_emit_bound(bound: &EmitBound) -> AutoOrdinal {
    let cap = match bound {
        EmitBound::Start(c)
        | EmitBound::End(c)
        | EmitBound::LineStart(c)
        | EmitBound::NextLine(c) => c,
    };
    parse_auto_capture(cap)
}

/// Collect auto-bound ordinals from one `EmitField`.
pub(super) fn collect_emit_field(field: &EmitField) -> Vec<AutoTag> {
    match &field.value {
        EmitValue::Prop(prop) => match var_auto_ordinal(prop.var) {
            AutoOrdinal::Found(ord) => vec![ord],
            AutoOrdinal::Absent => Vec::new(),
        },
        EmitValue::Expr(expr) => collect_fact_expr(&expr.inner),
    }
}

/// Collect auto-bound ordinals from one `MatchKeySide`.
pub(super) fn collect_key_side(side: &MatchKeySide) -> Vec<AutoTag> {
    match side {
        MatchKeySide::Prop(prop) => match var_auto_ordinal(prop.var) {
            AutoOrdinal::Found(ord) => vec![ord],
            AutoOrdinal::Absent => Vec::new(),
        },
        MatchKeySide::Expr(expr) => collect_fact_expr(&expr.inner),
    }
}

/// Collect auto-bound ordinals from one `MatchKey`.
pub(super) fn collect_match_key(key: &MatchKey) -> Vec<AutoTag> {
    match key {
        MatchKey::SameRootProp(_) => Vec::new(),
        MatchKey::Pair { left, right } => {
            let mut out = Vec::new();
            if let AutoOrdinal::Found(ord) = var_auto_ordinal(left.var) {
                out.push(ord);
            }
            if let AutoOrdinal::Found(ord) = var_auto_ordinal(right.var) {
                out.push(ord);
            }
            out
        }
        MatchKey::Sides { left, right } => {
            let mut out = collect_key_side(left);
            out.extend(collect_key_side(right));
            out
        }
        MatchKey::Many(pairs) => pairs
            .iter()
            .flat_map(|pair| {
                let mut out = collect_key_side(&pair.left);
                out.extend(collect_key_side(&pair.right));
                out
            })
            .collect(),
    }
}

/// Rewrite one `NodeVar` through `map`.
pub(super) fn rewrite_var(var: NodeVar, map: &FxHashMap<AutoTag, AutoTag>) -> NodeVar {
    if let NodeVarKind::Auto(tag) = var.kind
        && let Some(&canon) = map.get(&AutoTag(tag.0))
    {
        return NodeVar {
            kind: NodeVarKind::Auto(AutoKey(canon.0)),
        };
    }
    var
}

/// Rewrite one `CaptureName` through `map`.
pub(super) fn rewrite_capture(name: CaptureName, map: &FxHashMap<AutoTag, AutoTag>) -> CaptureName {
    if let AutoOrdinal::Found(ord) = parse_auto_capture(&name)
        && let Some(&canon) = map.get(&ord)
    {
        return NodeVar {
            kind: NodeVarKind::Auto(AutoKey(canon.0)),
        }
        .capture_name();
    }
    name
}

/// Rewrite one `EmitBound` through `map`.
pub(super) fn rewrite_emit_bound(bound: EmitBound, map: &FxHashMap<AutoTag, AutoTag>) -> EmitBound {
    match bound {
        EmitBound::Start(c) => EmitBound::Start(rewrite_capture(c, map)),
        EmitBound::End(c) => EmitBound::End(rewrite_capture(c, map)),
        EmitBound::LineStart(c) => EmitBound::LineStart(rewrite_capture(c, map)),
        EmitBound::NextLine(c) => EmitBound::NextLine(rewrite_capture(c, map)),
    }
}

/// Apply `mode` to one `CaptureName`.
fn apply_capture_rewrite(name: CaptureName, mode: CaptureRewrite<'_>) -> CaptureName {
    match mode {
        CaptureRewrite::AutoMap(map) => rewrite_capture(name, map),
        CaptureRewrite::ReplaceRoot(replacement) => {
            if name.as_ref() == ROOT_VAR_CAPTURE {
                CaptureName::from(replacement.as_ref())
            } else {
                name
            }
        }
    }
}

/// Rewrite one `SuppressionPolicy` through `map`.
pub(super) fn rewrite_suppression(
    policy: SuppressionPolicy,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> SuppressionPolicy {
    match policy {
        SuppressionPolicy::Scoped {
            argument,
            scope: SuppressionScope::Binding(cap),
        } => SuppressionPolicy::Scoped {
            argument,
            scope: SuppressionScope::Binding(rewrite_capture(cap, map)),
        },
        other @ (SuppressionPolicy::None
        | SuppressionPolicy::Scoped {
            scope: SuppressionScope::Finding,
            ..
        }
        | SuppressionPolicy::Comments { .. }
        | SuppressionPolicy::AuditComments { .. }) => other,
    }
}

/// Iteratively rewrite capture names inside `root` according to `mode`, failing loudly on stack invariant errors.
pub(super) fn rewrite_fact_expr_with(
    root: FactExpr,
    mode: CaptureRewrite<'_>,
) -> Result<FactExpr, ArenaLowerError> {
    let empty_lit = || LiteralText::from(EMPTY_LITERAL);
    let take_expr = |slot: &mut FactExpr| mem::replace(slot, FactExpr::Text(empty_lit()));
    let take_series = |slot: &mut FactSeries| {
        mem::replace(slot, FactSeries::Start(CaptureName::from(EMPTY_LITERAL)))
    };
    let mut work = vec![CanonExprStep::VisitExpr(root)];
    let mut exprs: Vec<FactExpr> = Vec::with_capacity(4_usize);
    let mut series_out: Vec<FactSeries> = Vec::with_capacity(2_usize);
    while let Some(step) = work.pop() {
        match step {
            CanonExprStep::VisitExpr(mut expr) => match &mut expr {
                FactExpr::Path(_)
                | FactExpr::Text(_)
                | FactExpr::TextSet(_)
                | FactExpr::TupleSet(_)
                | FactExpr::Number(_) => exprs.push(expr),
                FactExpr::Read(cap, prop) => {
                    let next = apply_capture_rewrite(
                        mem::replace(cap, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    exprs.push(FactExpr::Read(next, *prop));
                }
                FactExpr::Between(a, b) => {
                    let na = apply_capture_rewrite(
                        mem::replace(a, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    let nb = apply_capture_rewrite(
                        mem::replace(b, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    exprs.push(FactExpr::Between(na, nb));
                }
                FactExpr::LeadingGap(c) => {
                    let nc = apply_capture_rewrite(
                        mem::replace(c, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    exprs.push(FactExpr::LeadingGap(nc));
                }
                FactExpr::TrailingGap(c) => {
                    let nc = apply_capture_rewrite(
                        mem::replace(c, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    exprs.push(FactExpr::TrailingGap(nc));
                }
                FactExpr::AncestorCount(c, kinds) => {
                    let nc = apply_capture_rewrite(
                        mem::replace(c, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    exprs.push(FactExpr::AncestorCount(nc, mem::take(kinds)));
                }
                FactExpr::ChildCount(c, kinds) => {
                    let nc = apply_capture_rewrite(
                        mem::replace(c, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    exprs.push(FactExpr::ChildCount(nc, mem::take(kinds)));
                }
                FactExpr::Tuple(items) => {
                    let taken = mem::take(items);
                    work.push(CanonExprStep::BuildTuple(Count(taken.len())));
                    work.extend(taken.into_iter().rev().map(CanonExprStep::VisitExpr));
                }
                FactExpr::StripPrefix(inner, lit) => {
                    work.push(CanonExprStep::BuildStripPrefix(mem::replace(
                        lit,
                        empty_lit(),
                    )));
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::StripSuffix(inner, lit) => {
                    work.push(CanonExprStep::BuildStripSuffix(mem::replace(
                        lit,
                        empty_lit(),
                    )));
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::Concat(l, r) => {
                    work.push(CanonExprStep::BuildConcat);
                    work.push(CanonExprStep::VisitExpr(take_expr(r.as_mut())));
                    work.push(CanonExprStep::VisitExpr(take_expr(l.as_mut())));
                }
                FactExpr::Lower(inner) => {
                    work.push(CanonExprStep::BuildLower);
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::NaturalKey(inner) => {
                    work.push(CanonExprStep::BuildNaturalKey);
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::CharLen(inner) => {
                    work.push(CanonExprStep::BuildCharLen);
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::CountMatches(inner, pat) => {
                    let taken_pat = mem::replace(pat, EMPTY_LITERAL.into());
                    work.push(CanonExprStep::BuildCountMatches(taken_pat));
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::DistinctMatches(inner, pat) => {
                    let taken_pat = mem::replace(pat, EMPTY_LITERAL.into());
                    work.push(CanonExprStep::BuildDistinctMatches(taken_pat));
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::Maximum(series) => {
                    work.push(CanonExprStep::BuildMaximum);
                    work.push(CanonExprStep::VisitSeries(take_series(series)));
                }
                FactExpr::DistinctCount(series) => {
                    work.push(CanonExprStep::BuildDistinctCount);
                    work.push(CanonExprStep::VisitSeries(take_series(series)));
                }
                FactExpr::FirstInFile(inner) => {
                    work.push(CanonExprStep::BuildFirstInFile);
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::PrevInFile(inner) => {
                    work.push(CanonExprStep::BuildPrevInFile);
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::PriorCountInFile(inner) => {
                    work.push(CanonExprStep::BuildPriorCountInFile);
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::CountInFile(inner) => {
                    work.push(CanonExprStep::BuildCountInFile);
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
                FactExpr::Add(l, r) => {
                    work.push(CanonExprStep::BuildAdd);
                    work.push(CanonExprStep::VisitExpr(take_expr(r.as_mut())));
                    work.push(CanonExprStep::VisitExpr(take_expr(l.as_mut())));
                }
                FactExpr::Subtract(l, r) => {
                    work.push(CanonExprStep::BuildSubtract);
                    work.push(CanonExprStep::VisitExpr(take_expr(r.as_mut())));
                    work.push(CanonExprStep::VisitExpr(take_expr(l.as_mut())));
                }
            },
            CanonExprStep::VisitSeries(mut series) => match &mut series {
                FactSeries::Start(cap) => {
                    let nc = apply_capture_rewrite(
                        mem::replace(cap, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    series_out.push(FactSeries::Start(nc));
                }
                FactSeries::Column(cap, prop) => {
                    let nc = apply_capture_rewrite(
                        mem::replace(cap, CaptureName::from(EMPTY_LITERAL)),
                        mode,
                    );
                    series_out.push(FactSeries::Column(nc, *prop));
                }
                FactSeries::Difference(l, r) => {
                    work.push(CanonExprStep::BuildDifference);
                    work.push(CanonExprStep::VisitSeries(take_series(r.as_mut())));
                    work.push(CanonExprStep::VisitSeries(take_series(l.as_mut())));
                }
                FactSeries::PriorMax(l, r) => {
                    work.push(CanonExprStep::BuildPriorMax);
                    work.push(CanonExprStep::VisitSeries(take_series(r.as_mut())));
                    work.push(CanonExprStep::VisitSeries(take_series(l.as_mut())));
                }
                FactSeries::Value(inner) => {
                    work.push(CanonExprStep::BuildSeriesValue);
                    work.push(CanonExprStep::VisitExpr(take_expr(inner.as_mut())));
                }
            },
            CanonExprStep::BuildTuple(len) => {
                let start = exprs
                    .len()
                    .checked_sub(len.0)
                    .ok_or(ArenaLowerError::InvalidArena)?;
                let items = exprs.split_off(start);
                exprs.push(FactExpr::Tuple(items));
            }
            CanonExprStep::BuildStripPrefix(lit) => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::StripPrefix(Box::new(inner), lit));
            }
            CanonExprStep::BuildStripSuffix(lit) => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::StripSuffix(Box::new(inner), lit));
            }
            CanonExprStep::BuildConcat => {
                let rhs = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                let lhs = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::Concat(Box::new(lhs), Box::new(rhs)));
            }
            CanonExprStep::BuildLower => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::Lower(Box::new(inner)));
            }
            CanonExprStep::BuildNaturalKey => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::NaturalKey(Box::new(inner)));
            }
            CanonExprStep::BuildCharLen => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::CharLen(Box::new(inner)));
            }
            CanonExprStep::BuildCountMatches(pat) => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::CountMatches(Box::new(inner), pat));
            }
            CanonExprStep::BuildDistinctMatches(pat) => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::DistinctMatches(Box::new(inner), pat));
            }
            CanonExprStep::BuildMaximum => {
                let series = series_out.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::Maximum(series));
            }
            CanonExprStep::BuildDistinctCount => {
                let series = series_out.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::DistinctCount(series));
            }
            CanonExprStep::BuildFirstInFile => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::FirstInFile(Box::new(inner)));
            }
            CanonExprStep::BuildPrevInFile => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::PrevInFile(Box::new(inner)));
            }
            CanonExprStep::BuildPriorCountInFile => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::PriorCountInFile(Box::new(inner)));
            }
            CanonExprStep::BuildCountInFile => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::CountInFile(Box::new(inner)));
            }
            CanonExprStep::BuildAdd => {
                let rhs = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                let lhs = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::Add(Box::new(lhs), Box::new(rhs)));
            }
            CanonExprStep::BuildSubtract => {
                let rhs = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                let lhs = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                exprs.push(FactExpr::Subtract(Box::new(lhs), Box::new(rhs)));
            }
            CanonExprStep::BuildDifference => {
                let rhs = series_out.pop().ok_or(ArenaLowerError::InvalidArena)?;
                let lhs = series_out.pop().ok_or(ArenaLowerError::InvalidArena)?;
                series_out.push(FactSeries::Difference(Box::new(lhs), Box::new(rhs)));
            }
            CanonExprStep::BuildPriorMax => {
                let rhs = series_out.pop().ok_or(ArenaLowerError::InvalidArena)?;
                let lhs = series_out.pop().ok_or(ArenaLowerError::InvalidArena)?;
                series_out.push(FactSeries::PriorMax(Box::new(lhs), Box::new(rhs)));
            }
            CanonExprStep::BuildSeriesValue => {
                let inner = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
                series_out.push(FactSeries::Value(Box::new(inner)));
            }
        }
    }
    let result = exprs.pop().ok_or(ArenaLowerError::InvalidArena)?;
    if !exprs.is_empty() || !series_out.is_empty() {
        return Err(ArenaLowerError::InvalidArena);
    }
    Ok(result)
}

/// Iteratively rewrite all `AUTO_BIND_SCOPE` capture names inside `root`.
pub(super) fn rewrite_fact_expr(
    root: FactExpr,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> Result<FactExpr, ArenaLowerError> {
    rewrite_fact_expr_with(root, CaptureRewrite::AutoMap(map))
}

/// Iteratively rewrite explicit root capture `_var_0` references inside `root` to `replacement`.
pub(super) fn rewrite_fact_expr_root(
    root: FactExpr,
    replacement: &CaptureName,
) -> Result<FactExpr, ArenaLowerError> {
    rewrite_fact_expr_with(root, CaptureRewrite::ReplaceRoot(replacement))
}

/// Rewrite one `FactCondition` replacing explicit root `_var_0` references with `replacement`.
pub(super) fn rewrite_fact_cond_root(
    cond: FactCondition,
    replacement: &CaptureName,
) -> Result<FactCondition, ArenaLowerError> {
    Ok(FactCondition {
        lhs: rewrite_fact_expr_root(cond.lhs, replacement)?,
        op: cond.op,
        rhs: rewrite_fact_expr_root(cond.rhs, replacement)?,
    })
}

/// Rewrite one `FactDisjunction` replacing explicit root `_var_0` references with `replacement`.
pub(super) fn rewrite_disjunction_root(
    group: FactDisjunction,
    replacement: &CaptureName,
) -> Result<FactDisjunction, ArenaLowerError> {
    let branches = group
        .branches
        .into_iter()
        .map(|branch| {
            branch
                .into_iter()
                .map(|cond| rewrite_fact_cond_root(cond, replacement))
                .collect::<Result<Vec<_>, ArenaLowerError>>()
        })
        .collect::<Result<Vec<_>, ArenaLowerError>>()?;
    Ok(FactDisjunction { branches })
}

/// Rewrite one `FactCondition` through `map`.
pub(super) fn rewrite_fact_cond(
    cond: FactCondition,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> Result<FactCondition, ArenaLowerError> {
    Ok(FactCondition {
        lhs: rewrite_fact_expr(cond.lhs, map)?,
        op: cond.op,
        rhs: rewrite_fact_expr(cond.rhs, map)?,
    })
}

/// Rewrite one `EmitField` through `map`.
pub(super) fn rewrite_emit_field(
    field: EmitField,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> Result<EmitField, ArenaLowerError> {
    Ok(EmitField {
        name: field.name,
        value: match field.value {
            EmitValue::Prop(prop) => EmitValue::Prop(PropRef {
                var: rewrite_var(prop.var, map),
                property: prop.property,
            }),
            EmitValue::Expr(mut expr) => {
                expr.inner = rewrite_fact_expr(expr.inner, map)?;
                EmitValue::Expr(expr)
            }
        },
    })
}

/// Rewrite one `MatchKeySide` through `map`.
pub(super) fn rewrite_key_side(
    side: MatchKeySide,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> Result<MatchKeySide, ArenaLowerError> {
    match side {
        MatchKeySide::Prop(prop) => Ok(MatchKeySide::Prop(PropRef {
            var: rewrite_var(prop.var, map),
            property: prop.property,
        })),
        MatchKeySide::Expr(mut expr) => {
            expr.inner = rewrite_fact_expr(expr.inner, map)?;
            Ok(MatchKeySide::Expr(expr))
        }
    }
}

/// Rewrite one `MatchKey` through `map`.
pub(super) fn rewrite_match_key(
    key: MatchKey,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> Result<MatchKey, ArenaLowerError> {
    match key {
        MatchKey::SameRootProp(prop) => Ok(MatchKey::SameRootProp(prop)),
        MatchKey::Pair { left, right } => Ok(MatchKey::Pair {
            left: PropRef {
                var: rewrite_var(left.var, map),
                property: left.property,
            },
            right: PropRef {
                var: rewrite_var(right.var, map),
                property: right.property,
            },
        }),
        MatchKey::Sides { left, right } => Ok(MatchKey::Sides {
            left: rewrite_key_side(left, map)?,
            right: rewrite_key_side(right, map)?,
        }),
        MatchKey::Many(pairs) => Ok(MatchKey::Many(
            pairs
                .into_iter()
                .map(|pair| {
                    Ok(KeyPair {
                        left: rewrite_key_side(pair.left, map)?,
                        right: rewrite_key_side(pair.right, map)?,
                    })
                })
                .collect::<Result<Vec<_>, ArenaLowerError>>()?,
        )),
    }
}

/// Rewrite one `StepNode` through `map`.
pub(super) fn rewrite_step_node(
    mut node: StepNode,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> Result<StepNode, ArenaLowerError> {
    if let VarBinding::Bound(var) = node.binding {
        node.binding = VarBinding::Bound(rewrite_var(var, map));
    }
    for join in &mut node.joins {
        join.other = rewrite_var(join.other, map);
    }
    node.auto_tests = node
        .auto_tests
        .into_iter()
        .map(|test| match test {
            NodeTest::Join {
                other,
                other_prop,
                self_prop,
                comparison,
            } => NodeTest::Join {
                other: rewrite_capture(other, map),
                other_prop,
                self_prop,
                comparison,
            },
            other @ (NodeTest::Tag(_)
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
            | NodeTest::Fact(_)) => other,
        })
        .collect();
    node.line_tests = node
        .line_tests
        .into_iter()
        .map(|test| match test {
            LexicalTest::Join {
                other,
                other_prop,
                self_prop,
                comparison,
            } => LexicalTest::Join {
                other: rewrite_capture(other, map),
                other_prop,
                self_prop,
                comparison,
            },
            other @ (LexicalTest::Text(_)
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
            | LexicalTest::Fact(_)) => other,
        })
        .collect();
    node.conds = node
        .conds
        .into_iter()
        .map(|cond| rewrite_fact_cond(cond, map))
        .collect::<Result<Vec<_>, ArenaLowerError>>()?;
    Ok(node)
}

/// Rewrite one `EmitTarget` through `map`.
pub(super) fn rewrite_emit_target(
    target: EmitTarget,
    map: &FxHashMap<AutoTag, AutoTag>,
) -> EmitTarget {
    match target {
        EmitTarget::Root => EmitTarget::Root,
        EmitTarget::First => EmitTarget::First,
        EmitTarget::FirstVar(v) => EmitTarget::FirstVar(rewrite_var(v, map)),
        EmitTarget::FullLine => EmitTarget::FullLine,
        EmitTarget::LineVar(v) => EmitTarget::LineVar(rewrite_var(v, map)),
        EmitTarget::Var(v) => EmitTarget::Var(rewrite_var(v, map)),
        EmitTarget::Span(a, b) => EmitTarget::Span(rewrite_var(a, map), rewrite_var(b, map)),
        EmitTarget::Bounds {
            primary,
            start,
            end,
        } => EmitTarget::Bounds {
            primary: rewrite_var(primary, map),
            start: rewrite_emit_bound(start, map),
            end: rewrite_emit_bound(end, map),
        },
        EmitTarget::Keyed { primary, key } => EmitTarget::Keyed {
            primary: rewrite_var(primary, map),
            key: rewrite_var(key, map),
        },
    }
}
