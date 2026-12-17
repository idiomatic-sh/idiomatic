//! Predicate canonicalization and source-alias alpha-normalization for cross-rule CSE.
use super::types::{
    ColTextDisjunct, ColTextGroup, ColumnRewrite, ColumnScope, ConstantRank, ExpressionRank,
    UnwrittenMode,
};
use crate::lower::concepts::canonical::interface::CanonicalServicePort;
use crate::lower::concepts::canonical::interface::MergeKeyServicePort;
use crate::lower::concepts::canonical::interface::ProjectionColumnsServicePort;
use crate::lower::concepts::canonical::interface::ScanConditionServicePort;
use crate::lower::concepts::canonical::interface::SelectNormalizationServicePort;
use crate::lower::types::ProjectedColumns;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ConstantEntry;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::ShapeColumn;
use ryo_tree::tree_read::types::Presence;
use std::cmp::Ordering;

/// Canonical alias string assigned to source `index` during alpha-normalization.
fn canonical_alias(index: Count) -> SourceAlias {
    let raw = usize::from(index);
    SourceAlias::Written(AliasName::from(format!("${raw}")))
}

/// Check every source against its positional alias.
fn select_has_canonical_aliases(select: &SelectArguments) -> Presence {
    let all_canon = !select.sources.is_empty() && select.sources.iter().enumerate().all(|(idx,src)| {
        matches!(&src.alias, SourceAlias::Written(name) if name.as_ref().strip_prefix('$').is_some_and(|suffix| suffix.parse::<usize>() == Ok(idx)))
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

/// Stable ordering of constant variants in canonical predicates.
fn constant_rank(constant: &PlanConstant) -> ConstantRank {
    ConstantRank(match constant {
        PlanConstant::Absent => 0_u8,
        PlanConstant::Number(_) => 1_u8,
        PlanConstant::Text(_) => 2_u8,
        PlanConstant::List(_) => 3_u8,
        PlanConstant::Map(_) => 4_u8,
    })
}

/// Deterministic total ordering over [`PlanConstant`].
fn cmp_constant(left: &PlanConstant, right: &PlanConstant) -> Ordering {
    constant_rank(left)
        .cmp(&constant_rank(right))
        .then_with(|| match (left, right) {
            (PlanConstant::Number(lhs), PlanConstant::Number(rhs)) => cmp_number(*lhs, *rhs),
            (PlanConstant::Text(lhs), PlanConstant::Text(rhs)) => lhs.as_ref().cmp(rhs.as_ref()),
            (PlanConstant::List(lhs), PlanConstant::List(rhs)) => lhs
                .iter()
                .zip(rhs.iter())
                .map(|(first, second)| cmp_constant(first, second))
                .find(|ord| *ord != Ordering::Equal)
                .unwrap_or_else(|| lhs.len().cmp(&rhs.len())),
            (PlanConstant::Map(lhs), PlanConstant::Map(rhs)) => lhs
                .iter()
                .zip(rhs.iter())
                .map(|(first, second)| cmp_const_entry(first, second))
                .find(|ord| *ord != Ordering::Equal)
                .unwrap_or_else(|| lhs.len().cmp(&rhs.len())),
            _ => Ordering::Equal,
        })
}

/// Compare expression lists by their first difference, then by length.
fn cmp_exprs(left: &[PlanExpression], right: &[PlanExpression]) -> Ordering {
    left.iter()
        .zip(right)
        .map(|(lhs, rhs)| cmp_expr(lhs, rhs))
        .find(|ord| *ord != Ordering::Equal)
        .unwrap_or_else(|| left.len().cmp(&right.len()))
}

/// Stable ordering of expression variants in canonical predicates.
fn expression_rank(expr: &PlanExpression) -> ExpressionRank {
    ExpressionRank(match expr {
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
    expression_rank(left)
        .cmp(&expression_rank(right))
        .then_with(|| match (left, right) {
            (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) => cmp_col(lhs, rhs),
            (PlanExpression::Literal(lhs), PlanExpression::Literal(rhs)) => cmp_constant(lhs, rhs),
            (PlanExpression::Number(lhs), PlanExpression::Number(rhs)) => cmp_number(*lhs, *rhs),
            (PlanExpression::List(lhs), PlanExpression::List(rhs)) => cmp_exprs(lhs, rhs),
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
                .then_with(|| cmp_exprs(&lhs.arguments, &rhs.arguments)),
            (PlanExpression::Not(lhs), PlanExpression::Not(rhs)) => cmp_expr(lhs, rhs),
            _ => Ordering::Equal,
        })
}

/// Sort only homogeneous text and whole-number memberships.
fn canonicalize_membership_list(mut items: Vec<PlanExpression>) -> Vec<PlanExpression> {
    if items
        .iter()
        .all(|item| matches!(item, PlanExpression::Literal(PlanConstant::Text(_))))
        || items
            .iter()
            .all(|item| matches!(item, PlanExpression::Number(PlanNumber::Whole(_))))
    {
        items.sort_by(cmp_expr);
        items.dedup();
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
fn canonicalize_expr(expr: &PlanExpression) -> PlanExpression {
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

/// Accept a column only when it is visible in this scope.
fn in_scope(col: &ExpressionColumn, scope: &ColumnScope<'_>) -> Presence {
    let matches_source =
        |alias: &SourceAlias| col.alias == SourceAlias::Unwritten || col.alias == *alias;
    let visible = match scope {
        ColumnScope::Source(alias) => matches_source(alias),
        ColumnScope::Shape(alias, shape) => {
            matches_source(alias) && shape.iter().any(|field| field.name == col.column)
        }
        ColumnScope::Projection(alias, columns) => {
            matches_source(alias) && columns.contains_key(&col.column)
        }
        ColumnScope::Scan(select, _, columns) if select.sources.len() == 1 => {
            columns.contains(&col.column)
        }
        ColumnScope::Scan(select, step, columns) => {
            matches!(col.alias, SourceAlias::Written(_))
                && (columns.contains(&col.column)
                    || !select
                        .sources
                        .iter()
                        .any(|src| src.step == *step && src.alias == col.alias))
        }
    };
    if visible {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Check all column references in an expression.
fn all_expr_columns(expr: &PlanExpression, scope: &ColumnScope<'_>) -> Presence {
    let ok = match expr {
        PlanExpression::Column(col) => return in_scope(col, scope),
        PlanExpression::Literal(_) | PlanExpression::Number(_) => true,
        PlanExpression::Not(inner) => all_expr_columns(inner, scope) == Presence::Present,
        PlanExpression::And(pair)
        | PlanExpression::Or(pair)
        | PlanExpression::In(pair)
        | PlanExpression::NotIn(pair) => {
            all_expr_columns(&pair.left, scope) == Presence::Present
                && all_expr_columns(&pair.right, scope) == Presence::Present
        }
        PlanExpression::Compare(cmp) => {
            all_expr_columns(&cmp.left, scope) == Presence::Present
                && all_expr_columns(&cmp.right, scope) == Presence::Present
        }
        PlanExpression::List(items) => items
            .iter()
            .all(|item| all_expr_columns(item, scope) == Presence::Present),
        PlanExpression::Call(call) => call
            .arguments
            .iter()
            .all(|arg| all_expr_columns(arg, scope) == Presence::Present),
    };
    if ok {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Substitute a column name or source alias.
fn rewrite_column(col: &ExpressionColumn, rewrite: &ColumnRewrite<'_>) -> ExpressionColumn {
    let alias = match rewrite {
        ColumnRewrite::Names(names) => {
            return ExpressionColumn {
                column: names.get(&col.column).unwrap_or(&col.column).clone(),
                alias: col.alias.clone(),
            };
        }
        ColumnRewrite::Single(original, canon, mode) => {
            let rewritable = (col.alias == **original && **original != SourceAlias::Unwritten)
                || (col.alias == SourceAlias::Unwritten
                    && match mode {
                        UnwrittenMode::CheckedShape(shape) => {
                            shape.as_ref().iter().any(|field| field.name == col.column)
                        }
                        UnwrittenMode::PreserveAll => false,
                        UnwrittenMode::NormalizeForKey => true,
                    });
            if rewritable { *canon } else { &col.alias }
        }
        ColumnRewrite::Join(aliases) => match &col.alias {
            SourceAlias::Written(name) => aliases.get(name).unwrap_or(&col.alias),
            SourceAlias::Unwritten => &col.alias,
        },
    };
    ExpressionColumn {
        column: col.column.clone(),
        alias: alias.clone(),
    }
}

/// Apply a substitution throughout the expression.
fn map_expr_columns(expr: &PlanExpression, rewrite: &ColumnRewrite<'_>) -> PlanExpression {
    let map = |value: &PlanExpression| map_expr_columns(value, rewrite);
    let pair = |items: &ExpressionPair| ExpressionPair {
        left: Box::new(map(&items.left)),
        right: Box::new(map(&items.right)),
    };
    match expr {
        PlanExpression::Column(col) => PlanExpression::Column(rewrite_column(col, rewrite)),
        PlanExpression::Literal(_) | PlanExpression::Number(_) => expr.clone(),
        PlanExpression::Not(inner) => PlanExpression::Not(Box::new(map(inner))),
        PlanExpression::And(items) => PlanExpression::And(pair(items)),
        PlanExpression::Or(items) => PlanExpression::Or(pair(items)),
        PlanExpression::In(items) => PlanExpression::In(pair(items)),
        PlanExpression::NotIn(items) => PlanExpression::NotIn(pair(items)),
        PlanExpression::Compare(cmp) => PlanExpression::Compare(RowComparison {
            comparator: cmp.comparator,
            left: Box::new(map(&cmp.left)),
            right: Box::new(map(&cmp.right)),
        }),
        PlanExpression::List(items) => PlanExpression::List(items.iter().map(map).collect()),
        PlanExpression::Call(call) => PlanExpression::Call(FunctionCall {
            function: call.function,
            arguments: call.arguments.iter().map(map).collect(),
        }),
    }
}

/// Checks whether every column in a `Select`'s items, condition, and probe is in scope.
fn all_select_columns(select: &SelectArguments, scope: &ColumnScope<'_>) -> Presence {
    let cols_ok = match &select.columns {
        SelectedColumns::All => true,
        SelectedColumns::Items(shared) => shared
            .as_ref()
            .iter()
            .all(|item| all_expr_columns(&item.value, scope) == Presence::Present),
    };
    let cond_ok = match &select.condition {
        RowCondition::Every => true,
        RowCondition::Tested(cond) => all_expr_columns(cond.as_ref(), scope) == Presence::Present,
    };
    let probe_ok = match &select.probe {
        ProbeMark::Unmarked | ProbeMark::Probed(_) => true,
        ProbeMark::Filtered(expr) => all_expr_columns(expr, scope) == Presence::Present,
    };
    if cols_ok && cond_ok && probe_ok {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Rewrite aliases across `select`'s items, condition, and probe, canonicalizing predicate trees.
fn rewrite_select_body(select: &mut SelectArguments, rewrite: &ColumnRewrite<'_>) {
    if let SelectedColumns::Items(shared) = &select.columns {
        let items: Vec<SelectItem> = shared
            .as_ref()
            .iter()
            .map(|item| SelectItem {
                name: item.name.clone(),
                value: map_expr_columns(&item.value, rewrite),
            })
            .collect();
        select.columns = SelectedColumns::Items(items.into());
    }
    if let RowCondition::Tested(cond) = &select.condition {
        let rewritten = map_expr_columns(cond.as_ref(), rewrite);
        select.condition = RowCondition::Tested(canonicalize_expr(&rewritten).into());
    }
    if let ProbeMark::Filtered(expr) = &select.probe {
        let rewritten = map_expr_columns(expr, rewrite);
        select.probe = ProbeMark::Filtered(Box::new(canonicalize_expr(&rewritten)));
    }
}

/// Alpha-normalize source aliases and canonicalize predicates in place according to `mode`.
fn canonicalize_select_in_place(select: &mut SelectArguments, mode: UnwrittenMode<'_>) {
    if let [first_src] = select.sources.as_slice() {
        let orig_alias = first_src.alias.clone();
        let valid_aliases = all_select_columns(select, &ColumnScope::Source(&orig_alias));
        if valid_aliases == Presence::Present {
            let canon = canonical_alias(Count::from(0_usize));
            if let [src] = select.sources.as_mut_slice() {
                src.alias = canon.clone();
            }
            rewrite_select_body(select, &ColumnRewrite::Single(&orig_alias, &canon, mode));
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
            rewrite_select_body(select, &ColumnRewrite::Join(&alias_map));
            return;
        }
    } else {
        // Zero-source select: fall through to predicate-only canonicalization below.
    }

    if let RowCondition::Tested(cond) = &select.condition {
        let orig = cond.as_ref();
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

/// Resolve unwritten source aliases and normalize predicates before interning.
#[derive(Clone, Debug)]
pub(super) struct CanonicalService<I> {
    /// Shared with the step interner.
    instruments: I,
}

impl<I: Instruments> CanonicalService<I> {
    /// Bind the measuring adapter.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SelectNormalizationServicePort for CanonicalService<I> {
    /// Normalize each select against the shape of its sole source when available.
    fn normalize_select(&self, select: &mut SelectArguments, shapes: &[Shape]) {
        let point = concat!(module_path!(), stringify!(::normalize_select)).into();
        self.instruments.measure(point, || {
            let mode = if let [src] = select.sources.as_slice()
                && let Some(shape) = shapes.get(usize::from(src.step))
            {
                UnwrittenMode::CheckedShape(shape)
            } else {
                UnwrittenMode::PreserveAll
            };
            canonicalize_select_in_place(select, mode);
        });
    }
}

impl<I: Instruments> MergeKeyServicePort for CanonicalService<I> {
    fn normalize_key(&self, select: &mut SelectArguments) {
        if select_has_canonical_aliases(select) == Presence::Absent {
            canonicalize_select_in_place(select, UnwrittenMode::NormalizeForKey);
        }
    }

    fn has_canonical_aliases(&self, select: &SelectArguments) -> Presence {
        select_has_canonical_aliases(select)
    }

    fn canonicalize_expr(&self, expr: &PlanExpression) -> PlanExpression {
        canonicalize_expr(expr)
    }
}

impl<I: Instruments> ProjectionColumnsServicePort for CanonicalService<I> {
    fn projected_columns(&self, select: &SelectArguments, columns: &ProjectedColumns) -> Presence {
        let [source] = select.sources.as_slice() else {
            return Presence::Absent;
        };
        all_select_columns(select, &ColumnScope::Projection(&source.alias, &columns.0))
    }

    fn rewrite_expr_columns(
        &self,
        expr: &PlanExpression,
        columns: &ProjectedColumns,
    ) -> PlanExpression {
        map_expr_columns(expr, &ColumnRewrite::Names(&columns.0))
    }
}

impl<I: Instruments> ScanConditionServicePort for CanonicalService<I> {
    fn scan_alias(&self) -> SourceAlias {
        canonical_alias(Count::from(0_usize))
    }

    fn references_projected_columns(
        &self,
        select: &SelectArguments,
        step: StepNumber,
        columns: &[ColumnName],
    ) -> Presence {
        all_select_columns(select, &ColumnScope::Scan(select, step, columns))
    }

    fn resolves_condition(
        &self,
        expr: &PlanExpression,
        alias: &SourceAlias,
        shape: &[ShapeColumn],
    ) -> Presence {
        all_expr_columns(expr, &ColumnScope::Shape(alias, shape))
    }

    fn scan_condition(
        &self,
        select: &SelectArguments,
        expr: &PlanExpression,
        alias: &SourceAlias,
        canonical: &SourceAlias,
    ) -> PlanExpression {
        if select_has_canonical_aliases(select) == Presence::Present {
            expr.clone()
        } else {
            canonicalize_expr(&map_expr_columns(
                expr,
                &ColumnRewrite::Single(alias, canonical, UnwrittenMode::NormalizeForKey),
            ))
        }
    }
}

impl<I: Instruments> CanonicalServicePort for CanonicalService<I> {}
