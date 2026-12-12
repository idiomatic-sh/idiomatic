//! Predicate canonicalization and source-alias alpha-normalization for cross-rule CSE.

use crate::expansion::concepts::state::service::remap_call;
use crate::lower::concepts::canonical::types::{
    ColTextDisjunct, ColTextGroup, ExprRank, UnwrittenMode,
};
use rustc_hash::FxHashMap;
use ryo_operators::compare::service::expression;
use ryo_operators::operator_catalog::service::items as select_items;
use ryo_operators::{
    AliasName, Comparator, ConstantEntry, ExpressionColumn, ExpressionPair, FunctionCall,
    LiteralText, OperatorCall, PlanConstant, PlanExpression, PlanNumber, ProbeMark, RowComparison,
    RowCondition, SelectArguments, SelectItem, SelectedColumns, SourceAlias, StepNumber,
};
use ryo_table::{ColumnName, Count};
use ryo_tree::Presence;
use std::cmp::Ordering;

/// Canonical alias string assigned to source `index` during alpha-normalization.
pub(crate) fn canonical_alias(index: Count) -> SourceAlias {
    let raw = usize::from(index);
    SourceAlias::Written(AliasName::from(format!("${raw}")))
}

/// Reports whether `alias` is already the canonical positional alias `$index`.
fn is_canonical_alias(alias: &SourceAlias, index: Count) -> Presence {
    if let SourceAlias::Written(name) = alias
        && let Some(suffix) = name.as_ref().strip_prefix('$')
        && let Ok(parsed) = suffix.parse::<usize>()
        && parsed == usize::from(index)
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether `select` already has canonical positional `$0..$k` aliases.
pub(crate) fn select_has_canonical_aliases(select: &SelectArguments) -> Presence {
    let all_canon = !select.sources.is_empty()
        && select.sources.iter().enumerate().all(|(idx, src)| {
            is_canonical_alias(&src.alias, Count::from(idx)) == Presence::Present
        });
    if all_canon {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether `expr` is a literal constant (`Literal` or `Number`).
fn is_constant_expr(expr: &PlanExpression) -> Presence {
    if matches!(expr, PlanExpression::Literal(_) | PlanExpression::Number(_)) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether `expr` is pure/total (cannot trigger admission or evaluation faults on reorder).
fn is_pure_expr(expr: &PlanExpression) -> Presence {
    let pure = match expr {
        PlanExpression::Column(_)
        | PlanExpression::Literal(PlanConstant::Text(_) | PlanConstant::Number(_))
        | PlanExpression::Number(_) => true,
        PlanExpression::Not(inner) => is_pure_expr(inner) == Presence::Present,
        PlanExpression::And(pair) | PlanExpression::Or(pair) => {
            is_pure_expr(&pair.left) == Presence::Present
                && is_pure_expr(&pair.right) == Presence::Present
        }
        PlanExpression::Compare(cmp) => {
            is_pure_expr(&cmp.left) == Presence::Present
                && is_pure_expr(&cmp.right) == Presence::Present
        }
        PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
            is_pure_expr(&pair.left) == Presence::Present
                && matches!(
                    pair.right.as_ref(),
                    PlanExpression::List(items)
                        if items.iter().all(|item| is_pure_expr(item) == Presence::Present)
                )
        }
        PlanExpression::Call(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(
            PlanConstant::List(_) | PlanConstant::Map(_) | PlanConstant::Absent,
        ) => false,
    };
    if pure {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Deterministic total ordering over [`SourceAlias`].
fn cmp_alias(left: &SourceAlias, right: &SourceAlias) -> Ordering {
    match (left, right) {
        (SourceAlias::Unwritten, SourceAlias::Unwritten) => Ordering::Equal,
        (SourceAlias::Unwritten, SourceAlias::Written(_)) => Ordering::Less,
        (SourceAlias::Written(_), SourceAlias::Unwritten) => Ordering::Greater,
        (SourceAlias::Written(lhs), SourceAlias::Written(rhs)) => lhs.as_ref().cmp(rhs.as_ref()),
    }
}

/// Deterministic total ordering over [`ExpressionColumn`].
fn cmp_col(left: &ExpressionColumn, right: &ExpressionColumn) -> Ordering {
    cmp_alias(&left.alias, &right.alias)
        .then_with(|| left.column.as_ref().cmp(right.column.as_ref()))
}

/// Deterministic total ordering over [`PlanNumber`].
fn cmp_number(left: PlanNumber, right: PlanNumber) -> Ordering {
    match (left, right) {
        (PlanNumber::Whole(lhs), PlanNumber::Whole(rhs)) => lhs.cmp(&rhs),
        (PlanNumber::Whole(_), PlanNumber::Fraction(_)) => Ordering::Less,
        (PlanNumber::Fraction(_), PlanNumber::Whole(_)) => Ordering::Greater,
        (PlanNumber::Fraction(lhs), PlanNumber::Fraction(rhs)) => lhs.cmp(&rhs),
    }
}

/// Deterministic total ordering over [`ConstantEntry`].
fn cmp_const_entry(left: &ConstantEntry, right: &ConstantEntry) -> Ordering {
    left.key
        .as_ref()
        .cmp(right.key.as_ref())
        .then_with(|| cmp_constant(&left.value, &right.value))
}

/// Deterministic total ordering over [`PlanConstant`].
fn cmp_constant(left: &PlanConstant, right: &PlanConstant) -> Ordering {
    let rank = |constant: &PlanConstant| match constant {
        PlanConstant::Absent => 0_u8,
        PlanConstant::Number(_) => 1_u8,
        PlanConstant::Text(_) => 2_u8,
        PlanConstant::List(_) => 3_u8,
        PlanConstant::Map(_) => 4_u8,
    };
    rank(left)
        .cmp(&rank(right))
        .then_with(|| match (left, right) {
            (PlanConstant::Number(lhs), PlanConstant::Number(rhs)) => cmp_number(*lhs, *rhs),
            (PlanConstant::Text(lhs), PlanConstant::Text(rhs)) => lhs.as_ref().cmp(rhs.as_ref()),
            (PlanConstant::List(lhs), PlanConstant::List(rhs)) => cmp_slice(lhs, rhs, cmp_constant),
            (PlanConstant::Map(lhs), PlanConstant::Map(rhs)) => {
                cmp_slice(lhs, rhs, cmp_const_entry)
            }
            _ => Ordering::Equal,
        })
}

/// Lexicographic slice comparison using comparator `cmp_item`.
fn cmp_slice<T>(left: &[T], right: &[T], cmp_item: fn(&T, &T) -> Ordering) -> Ordering {
    for (lhs, rhs) in left.iter().zip(right.iter()) {
        let ord = cmp_item(lhs, rhs);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    left.len().cmp(&right.len())
}

/// Variant rank for [`PlanExpression`].
fn expr_rank(expr: &PlanExpression) -> ExprRank {
    ExprRank(match expr {
        PlanExpression::Column(_) => 0_u8,
        PlanExpression::Literal(_) => 1_u8,
        PlanExpression::Number(_) => 2_u8,
        PlanExpression::List(_) => 3_u8,
        PlanExpression::Compare(_) => 4_u8,
        PlanExpression::In(_) => 5_u8,
        PlanExpression::NotIn(_) => 6_u8,
        PlanExpression::Call(_) => 7_u8,
        PlanExpression::Not(_) => 8_u8,
        PlanExpression::And(_) => 9_u8,
        PlanExpression::Or(_) => 10_u8,
    })
}

/// Deterministic total ordering over [`PlanExpression`].
fn cmp_expr(left: &PlanExpression, right: &PlanExpression) -> Ordering {
    expr_rank(left)
        .cmp(&expr_rank(right))
        .then_with(|| match (left, right) {
            (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) => cmp_col(lhs, rhs),
            (PlanExpression::Literal(lhs), PlanExpression::Literal(rhs)) => cmp_constant(lhs, rhs),
            (PlanExpression::Number(lhs), PlanExpression::Number(rhs)) => cmp_number(*lhs, *rhs),
            (PlanExpression::List(lhs), PlanExpression::List(rhs)) => cmp_slice(lhs, rhs, cmp_expr),
            (PlanExpression::Compare(lhs), PlanExpression::Compare(rhs)) => lhs
                .comparator
                .cmp(&rhs.comparator)
                .then_with(|| cmp_expr(&lhs.left, &rhs.left))
                .then_with(|| cmp_expr(&lhs.right, &rhs.right)),
            (PlanExpression::In(lhs), PlanExpression::In(rhs))
            | (PlanExpression::NotIn(lhs), PlanExpression::NotIn(rhs))
            | (PlanExpression::And(lhs), PlanExpression::And(rhs))
            | (PlanExpression::Or(lhs), PlanExpression::Or(rhs)) => {
                cmp_expr(&lhs.left, &rhs.left).then_with(|| cmp_expr(&lhs.right, &rhs.right))
            }
            (PlanExpression::Call(lhs), PlanExpression::Call(rhs)) => lhs
                .function
                .cmp(&rhs.function)
                .then_with(|| cmp_slice(&lhs.arguments, &rhs.arguments, cmp_expr)),
            (PlanExpression::Not(lhs), PlanExpression::Not(rhs)) => cmp_expr(lhs, rhs),
            _ => Ordering::Equal,
        })
}

/// Sort and deduplicate homogeneous `Text` or `Whole` literal lists inside `In` / `NotIn`.
fn canonicalize_membership_list(items: Vec<PlanExpression>) -> Vec<PlanExpression> {
    let all_text = items
        .iter()
        .all(|item| matches!(item, PlanExpression::Literal(PlanConstant::Text(_))));
    if all_text {
        let mut texts: Vec<LiteralText> = items
            .into_iter()
            .filter_map(|item| {
                if let PlanExpression::Literal(PlanConstant::Text(text)) = item {
                    Some(text)
                } else {
                    None
                }
            })
            .collect();
        texts.sort_by(|lhs, rhs| lhs.as_ref().cmp(rhs.as_ref()));
        texts.dedup();
        return texts
            .into_iter()
            .map(|text| PlanExpression::Literal(PlanConstant::Text(text)))
            .collect();
    }
    let all_whole = items
        .iter()
        .all(|item| matches!(item, PlanExpression::Number(PlanNumber::Whole(_))));
    if all_whole {
        let mut nums: Vec<ryo_operators::WholeNumber> = items
            .into_iter()
            .filter_map(|item| {
                if let PlanExpression::Number(PlanNumber::Whole(num)) = item {
                    Some(num)
                } else {
                    None
                }
            })
            .collect();
        nums.sort();
        nums.dedup();
        return nums
            .into_iter()
            .map(|num| PlanExpression::Number(PlanNumber::Whole(num)))
            .collect();
    }
    items
}

/// Flatten nested `Or` nodes into a flat vector of already-canonicalized disjuncts.
fn flatten_or(expr: PlanExpression, out: &mut Vec<PlanExpression>) {
    if let PlanExpression::Or(pair) = expr {
        flatten_or(*pair.left, out);
        flatten_or(*pair.right, out);
    } else {
        out.push(expr);
    }
}

/// Flatten nested `And` nodes into a flat vector of already-canonicalized conjuncts.
fn flatten_and(expr: PlanExpression, out: &mut Vec<PlanExpression>) {
    if let PlanExpression::And(pair) = expr {
        flatten_and(*pair.left, out);
        flatten_and(*pair.right, out);
    } else {
        out.push(expr);
    }
}

/// Extract column and text literals if `expr` is `col = "text"` or `col in ["text", ...]`.
fn extract_col_text_disjunct(expr: &PlanExpression) -> Option<ColTextDisjunct<'_>> {
    match expr {
        PlanExpression::Compare(cmp)
            if cmp.comparator == Comparator::Equal
                && let PlanExpression::Column(col) = cmp.left.as_ref()
                && let PlanExpression::Literal(PlanConstant::Text(text)) = cmp.right.as_ref() =>
        {
            Some(ColTextDisjunct {
                column: col,
                texts: vec![text.clone()],
            })
        }
        PlanExpression::In(pair)
            if let PlanExpression::Column(col) = pair.left.as_ref()
                && let PlanExpression::List(items) = pair.right.as_ref()
                && !items.is_empty()
                && items
                    .iter()
                    .all(|item| matches!(item, PlanExpression::Literal(PlanConstant::Text(_)))) =>
        {
            let texts = items
                .iter()
                .filter_map(|item| {
                    if let PlanExpression::Literal(PlanConstant::Text(text)) = item {
                        Some(text.clone())
                    } else {
                        None
                    }
                })
                .collect();
            Some(ColTextDisjunct { column: col, texts })
        }
        PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_)
        | PlanExpression::Or(_) => None,
    }
}

/// Collapse pure `Or` disjuncts of `col = "a" or col = "b"` into `col in ["a", "b"]` and sort.
fn canonicalize_pure_or(disjuncts: Vec<PlanExpression>) -> PlanExpression {
    let mut col_groups: Vec<ColTextGroup> = Vec::new();
    let mut col_lookup: FxHashMap<ExpressionColumn, Count> = FxHashMap::default();
    for disjunct in &disjuncts {
        if let Some(found) = extract_col_text_disjunct(disjunct) {
            if let Some(&slot) = col_lookup.get(found.column) {
                if let Some(entry) = col_groups.get_mut(usize::from(slot)) {
                    entry.texts.extend(found.texts);
                    entry.count = Count::from(usize::from(entry.count) + 1_usize);
                }
            } else {
                let slot = Count::from(col_groups.len());
                let _prev = col_lookup.insert(found.column.clone(), slot);
                col_groups.push(ColTextGroup {
                    column: found.column.clone(),
                    texts: found.texts,
                    count: Count::from(1_usize),
                });
            }
        }
    }

    let mut rebuilt: Vec<PlanExpression> = Vec::with_capacity(disjuncts.len());
    let mut emitted_group = vec![Presence::Absent; col_groups.len()];
    for disjunct in disjuncts {
        if let Some(found) = extract_col_text_disjunct(&disjunct)
            && let Some(&slot) = col_lookup.get(found.column)
            && let Some(group) = col_groups.get_mut(usize::from(slot))
            && usize::from(group.count) >= 2_usize
        {
            if let Some(flag) = emitted_group.get_mut(usize::from(slot))
                && *flag == Presence::Absent
            {
                *flag = Presence::Present;
                group
                    .texts
                    .sort_by(|lhs, rhs| lhs.as_ref().cmp(rhs.as_ref()));
                group.texts.dedup();
                if let [only] = group.texts.as_slice() {
                    rebuilt.push(PlanExpression::Compare(RowComparison {
                        comparator: Comparator::Equal,
                        left: Box::new(PlanExpression::Column(group.column.clone())),
                        right: Box::new(PlanExpression::Literal(PlanConstant::Text(only.clone()))),
                    }));
                } else {
                    let list_items = group
                        .texts
                        .iter()
                        .cloned()
                        .map(|text| PlanExpression::Literal(PlanConstant::Text(text)))
                        .collect();
                    rebuilt.push(PlanExpression::In(ExpressionPair {
                        left: Box::new(PlanExpression::Column(group.column.clone())),
                        right: Box::new(PlanExpression::List(list_items)),
                    }));
                }
            }
        } else {
            rebuilt.push(disjunct);
        }
    }

    rebuilt.sort_by(cmp_expr);
    rebuilt.dedup();
    fold_left_or(rebuilt)
}

/// Fold a non-empty list of disjuncts into a left-associated `Or` tree.
fn fold_left_or(items: Vec<PlanExpression>) -> PlanExpression {
    let mut iter = items.into_iter();
    let Some(first) = iter.next() else {
        return PlanExpression::Literal(PlanConstant::Absent);
    };
    iter.fold(first, |acc, next| {
        PlanExpression::Or(ExpressionPair {
            left: Box::new(acc),
            right: Box::new(next),
        })
    })
}

/// Fold a non-empty list of conjuncts into a left-associated `And` tree.
fn fold_left_and(items: Vec<PlanExpression>) -> PlanExpression {
    let mut iter = items.into_iter();
    let Some(first) = iter.next() else {
        return PlanExpression::Literal(PlanConstant::Absent);
    };
    iter.fold(first, |acc, next| {
        PlanExpression::And(ExpressionPair {
            left: Box::new(acc),
            right: Box::new(next),
        })
    })
}

/// Canonicalize the right-hand side of an `In` or `NotIn` expression.
fn canonicalize_membership_rhs(right: &PlanExpression) -> PlanExpression {
    if let PlanExpression::List(items) = right {
        let mapped: Vec<_> = items.iter().map(canonicalize_expr).collect();
        PlanExpression::List(canonicalize_membership_list(mapped))
    } else {
        canonicalize_expr(right)
    }
}

/// Canonicalize a boolean/scalar [`PlanExpression`] while preserving exact RyoQL NULL and fault semantics.
pub(crate) fn canonicalize_expr(expr: &PlanExpression) -> PlanExpression {
    match expr {
        PlanExpression::Column(col) => PlanExpression::Column(col.clone()),
        PlanExpression::Literal(constant) => PlanExpression::Literal(constant.clone()),
        PlanExpression::Number(num) => PlanExpression::Number(*num),
        PlanExpression::List(items) => {
            PlanExpression::List(items.iter().map(canonicalize_expr).collect())
        }
        PlanExpression::Call(call) => PlanExpression::Call(FunctionCall {
            function: call.function,
            arguments: call.arguments.iter().map(canonicalize_expr).collect(),
        }),
        PlanExpression::Not(inner) => PlanExpression::Not(Box::new(canonicalize_expr(inner))),
        PlanExpression::Compare(cmp) => {
            let mut left = canonicalize_expr(&cmp.left);
            let mut right = canonicalize_expr(&cmp.right);
            if matches!(cmp.comparator, Comparator::Equal | Comparator::NotEqual) {
                let swap = (is_constant_expr(&left) == Presence::Present
                    && is_constant_expr(&right) == Presence::Absent)
                    || (matches!(left, PlanExpression::Column(_))
                        && matches!(right, PlanExpression::Column(_))
                        && cmp_expr(&left, &right) == Ordering::Greater);
                if swap {
                    std::mem::swap(&mut left, &mut right);
                }
            }
            PlanExpression::Compare(RowComparison {
                comparator: cmp.comparator,
                left: Box::new(left),
                right: Box::new(right),
            })
        }
        PlanExpression::In(pair) => PlanExpression::In(ExpressionPair {
            left: Box::new(canonicalize_expr(&pair.left)),
            right: Box::new(canonicalize_membership_rhs(&pair.right)),
        }),
        PlanExpression::NotIn(pair) => PlanExpression::NotIn(ExpressionPair {
            left: Box::new(canonicalize_expr(&pair.left)),
            right: Box::new(canonicalize_membership_rhs(&pair.right)),
        }),
        PlanExpression::Or(pair) => {
            let left = canonicalize_expr(&pair.left);
            let right = canonicalize_expr(&pair.right);
            let mut disjuncts = Vec::new();
            flatten_or(left, &mut disjuncts);
            flatten_or(right, &mut disjuncts);
            if disjuncts
                .iter()
                .all(|item| is_pure_expr(item) == Presence::Present)
            {
                canonicalize_pure_or(disjuncts)
            } else {
                fold_left_or(disjuncts)
            }
        }
        PlanExpression::And(pair) => {
            let left = canonicalize_expr(&pair.left);
            let right = canonicalize_expr(&pair.right);
            let mut conjuncts = Vec::new();
            flatten_and(left, &mut conjuncts);
            flatten_and(right, &mut conjuncts);
            let mut out = Vec::with_capacity(conjuncts.len());
            let mut pure_run: Vec<PlanExpression> = Vec::new();
            for item in conjuncts {
                if is_pure_expr(&item) == Presence::Present {
                    pure_run.push(item);
                } else {
                    if !pure_run.is_empty() {
                        pure_run.sort_by(cmp_expr);
                        pure_run.dedup();
                        out.append(&mut pure_run);
                    }
                    out.push(item);
                }
            }
            if !pure_run.is_empty() {
                pure_run.sort_by(cmp_expr);
                pure_run.dedup();
                out.append(&mut pure_run);
            }
            fold_left_and(out)
        }
    }
}

/// Checks whether every [`ExpressionColumn`] inside `expr` satisfies `pred`.
pub(crate) fn all_expr_columns(
    expr: &PlanExpression,
    pred: &impl Fn(&ExpressionColumn) -> Presence,
) -> Presence {
    let ok = match expr {
        PlanExpression::Column(col) => pred(col) == Presence::Present,
        PlanExpression::Literal(_) | PlanExpression::Number(_) => true,
        PlanExpression::Not(inner) => all_expr_columns(inner, pred) == Presence::Present,
        PlanExpression::And(pair)
        | PlanExpression::Or(pair)
        | PlanExpression::In(pair)
        | PlanExpression::NotIn(pair) => {
            all_expr_columns(&pair.left, pred) == Presence::Present
                && all_expr_columns(&pair.right, pred) == Presence::Present
        }
        PlanExpression::Compare(cmp) => {
            all_expr_columns(&cmp.left, pred) == Presence::Present
                && all_expr_columns(&cmp.right, pred) == Presence::Present
        }
        PlanExpression::List(items) => items
            .iter()
            .all(|item| all_expr_columns(item, pred) == Presence::Present),
        PlanExpression::Call(call) => call
            .arguments
            .iter()
            .all(|arg| all_expr_columns(arg, pred) == Presence::Present),
    };
    if ok {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Maps every [`ExpressionColumn`] inside `expr` using `map_col`.
fn map_expr_columns(
    expr: &PlanExpression,
    map_col: &impl Fn(&ExpressionColumn) -> ExpressionColumn,
) -> PlanExpression {
    match expr {
        PlanExpression::Column(col) => PlanExpression::Column(map_col(col)),
        PlanExpression::Literal(constant) => PlanExpression::Literal(constant.clone()),
        PlanExpression::Number(num) => PlanExpression::Number(*num),
        PlanExpression::Not(inner) => {
            PlanExpression::Not(Box::new(map_expr_columns(inner, map_col)))
        }
        PlanExpression::And(pair) => PlanExpression::And(ExpressionPair {
            left: Box::new(map_expr_columns(&pair.left, map_col)),
            right: Box::new(map_expr_columns(&pair.right, map_col)),
        }),
        PlanExpression::Or(pair) => PlanExpression::Or(ExpressionPair {
            left: Box::new(map_expr_columns(&pair.left, map_col)),
            right: Box::new(map_expr_columns(&pair.right, map_col)),
        }),
        PlanExpression::In(pair) => PlanExpression::In(ExpressionPair {
            left: Box::new(map_expr_columns(&pair.left, map_col)),
            right: Box::new(map_expr_columns(&pair.right, map_col)),
        }),
        PlanExpression::NotIn(pair) => PlanExpression::NotIn(ExpressionPair {
            left: Box::new(map_expr_columns(&pair.left, map_col)),
            right: Box::new(map_expr_columns(&pair.right, map_col)),
        }),
        PlanExpression::Compare(cmp) => PlanExpression::Compare(RowComparison {
            comparator: cmp.comparator,
            left: Box::new(map_expr_columns(&cmp.left, map_col)),
            right: Box::new(map_expr_columns(&cmp.right, map_col)),
        }),
        PlanExpression::List(items) => PlanExpression::List(
            items
                .iter()
                .map(|item| map_expr_columns(item, map_col))
                .collect(),
        ),
        PlanExpression::Call(call) => PlanExpression::Call(FunctionCall {
            function: call.function,
            arguments: call
                .arguments
                .iter()
                .map(|arg| map_expr_columns(arg, map_col))
                .collect(),
        }),
    }
}

/// Rewrites every [`ExpressionColumn`] alias inside `expr` using `rewrite_alias`.
pub(crate) fn rewrite_expr_aliases(
    expr: &PlanExpression,
    rewrite_alias: &impl Fn(&SourceAlias) -> SourceAlias,
) -> PlanExpression {
    map_expr_columns(expr, &|col| ExpressionColumn {
        column: col.column.clone(),
        alias: rewrite_alias(&col.alias),
    })
}

/// Rewrites every [`ExpressionColumn`] column name inside `expr` using `col_map`.
pub(crate) fn rewrite_expr_columns(
    expr: &PlanExpression,
    col_map: &FxHashMap<ColumnName, ColumnName>,
) -> PlanExpression {
    map_expr_columns(expr, &|col| ExpressionColumn {
        column: col_map
            .get(&col.column)
            .cloned()
            .unwrap_or_else(|| col.column.clone()),
        alias: col.alias.clone(),
    })
}

/// Checks whether every column in a `Select`'s items, condition, and probe satisfies `pred`.
pub(crate) fn all_select_columns(
    select: &SelectArguments,
    pred: &impl Fn(&ExpressionColumn) -> Presence,
) -> Presence {
    let cols_ok = match &select.columns {
        SelectedColumns::All => true,
        SelectedColumns::Items(shared) => select_items(shared)
            .iter()
            .all(|item| all_expr_columns(&item.value, pred) == Presence::Present),
    };
    let cond_ok = match &select.condition {
        RowCondition::Every => true,
        RowCondition::Tested(cond) => all_expr_columns(expression(cond), pred) == Presence::Present,
    };
    let probe_ok = match &select.probe {
        ProbeMark::Unmarked | ProbeMark::Probed(_) => true,
        ProbeMark::Filtered(expr) => all_expr_columns(expr, pred) == Presence::Present,
    };
    if cols_ok && cond_ok && probe_ok {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Rewrite aliases across `select`'s items, condition, and probe, canonicalizing predicate trees.
fn rewrite_select_body(
    select: &mut SelectArguments,
    rewrite: &impl Fn(&ExpressionColumn) -> SourceAlias,
) {
    let map_col = |col: &ExpressionColumn| ExpressionColumn {
        column: col.column.clone(),
        alias: rewrite(col),
    };
    if let SelectedColumns::Items(shared) = &select.columns {
        let items: Vec<SelectItem> = select_items(shared)
            .iter()
            .map(|item| SelectItem {
                name: item.name.clone(),
                value: map_expr_columns(&item.value, &map_col),
            })
            .collect();
        select.columns = SelectedColumns::Items(items.into());
    }
    if let RowCondition::Tested(cond) = &select.condition {
        let rewritten = map_expr_columns(expression(cond), &map_col);
        select.condition = RowCondition::Tested(canonicalize_expr(&rewritten).into());
    }
    if let ProbeMark::Filtered(expr) = &select.probe {
        let rewritten = map_expr_columns(expr, &map_col);
        select.probe = ProbeMark::Filtered(Box::new(canonicalize_expr(&rewritten)));
    }
}

/// Alpha-normalize source aliases and canonicalize predicates in place according to `mode`.
pub(crate) fn canonicalize_select_in_place(select: &mut SelectArguments, mode: UnwrittenMode<'_>) {
    if let [first_src] = select.sources.as_slice() {
        let orig_alias = first_src.alias.clone();
        let valid_aliases = all_select_columns(select, &|col| {
            if col.alias == SourceAlias::Unwritten || col.alias == orig_alias {
                Presence::Present
            } else {
                Presence::Absent
            }
        });
        if valid_aliases == Presence::Present {
            let canon = canonical_alias(Count::from(0_usize));
            if let [src] = select.sources.as_mut_slice() {
                src.alias = canon.clone();
            }
            rewrite_select_body(select, &|col| {
                let rewritable = (col.alias == orig_alias && orig_alias != SourceAlias::Unwritten)
                    || (col.alias == SourceAlias::Unwritten
                        && match mode {
                            UnwrittenMode::CheckedShape(shape) => {
                                ryo_table::table::service::columns(shape)
                                    .iter()
                                    .any(|field| field.name == col.column)
                            }
                            UnwrittenMode::PreserveAll => false,
                            UnwrittenMode::NormalizeForKey => true,
                        });
                if rewritable {
                    canon.clone()
                } else {
                    col.alias.clone()
                }
            });
            return;
        }
    } else if select.sources.len() >= 2_usize {
        let mut alias_map: FxHashMap<AliasName, SourceAlias> = FxHashMap::default();
        let mut all_distinct_written = true;
        for (idx, src) in select.sources.iter().enumerate() {
            if let SourceAlias::Written(name) = &src.alias {
                if alias_map
                    .insert(name.clone(), canonical_alias(Count::from(idx)))
                    .is_some()
                {
                    all_distinct_written = false;
                    break;
                }
            } else {
                all_distinct_written = false;
                break;
            }
        }
        if all_distinct_written {
            for (idx, src) in select.sources.iter_mut().enumerate() {
                src.alias = canonical_alias(Count::from(idx));
            }
            rewrite_select_body(select, &|col| match &col.alias {
                SourceAlias::Written(name) => alias_map
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| col.alias.clone()),
                SourceAlias::Unwritten => SourceAlias::Unwritten,
            });
            return;
        }
    } else {
        // Zero-source select: fall through to predicate-only canonicalization below.
    }

    if let RowCondition::Tested(cond) = &select.condition {
        let orig = expression(cond);
        let canon = canonicalize_expr(orig);
        if canon != *orig {
            select.condition = RowCondition::Tested(canon.into());
        }
    }
    if let ProbeMark::Filtered(expr) = &select.probe {
        let canon = canonicalize_expr(expr);
        if canon != **expr {
            select.probe = ProbeMark::Filtered(Box::new(canon));
        }
    }
}

/// Build an alpha-normalized, predicate-canonicalized [`OperatorCall`] for [`MergedNodeKey`].
pub(crate) fn canonicalize_call_for_key(call: &OperatorCall) -> OperatorCall {
    let mut remapped = remap_call(call, |_| StepNumber::from(0_usize));
    let OperatorCall::Select(select) = &mut remapped else {
        return remapped;
    };
    if select_has_canonical_aliases(select) == Presence::Present {
        return remapped;
    }
    canonicalize_select_in_place(select, UnwrittenMode::NormalizeForKey);
    remapped
}

/// If `call` is a `Select` whose condition simplifies under predicate canonicalization, return an
/// owned copy preserving the rule's real source aliases so downstream execution benefits too.
pub(crate) fn canonicalize_stored_call(call: &OperatorCall) -> Option<OperatorCall> {
    let OperatorCall::Select(select) = call else {
        return None;
    };
    if select_has_canonical_aliases(select) == Presence::Present {
        return None;
    }
    let RowCondition::Tested(cond) = &select.condition else {
        return None;
    };
    let orig = expression(cond);
    let canon = canonicalize_expr(orig);
    if canon == *orig {
        return None;
    }
    let mut updated = select.clone();
    updated.condition = RowCondition::Tested(canon.into());
    Some(OperatorCall::Select(updated))
}
