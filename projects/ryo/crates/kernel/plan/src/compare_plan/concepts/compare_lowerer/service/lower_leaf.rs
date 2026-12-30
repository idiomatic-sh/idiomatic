//! Leaf Stage-2 domain classification, resolution, concatenation folding, and tuple/glob validation.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{
    CompareCellType, CompareColumnRef, CompareEmitAnchor, CompareExpr, RelationSchema,
};
use super::super::constants::{EMPTY_TEXT, FILE_COL_NAME};
use super::super::schema::PlanTextSlice;
use super::super::types::{CompareEnv, ExprDomain, TupleCheckItem, TupleExprPair, TupleOrdering};
use super::regex_glob;
use crate::pattern_plan::types::Comparison;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{
    ConstValue, NumberSet, TupleWordSet, WordSet, WrittenEmitColumn, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::mem;

/// Classify a `CompareCellType` into its Stage-2 `ExprDomain`.
pub(super) fn cell_expr_domain(cell: CompareCellType) -> ExprDomain {
    match cell {
        CompareCellType::Text | CompareCellType::File => ExprDomain::TextLike,
        CompareCellType::Number => ExprDomain::Number,
        CompareCellType::Span => ExprDomain::Span,
    }
}

/// Classify a `CompareExpr` into its static Stage-2 `ExprDomain`.
pub(super) fn expr_domain(expr: &CompareExpr) -> ExprDomain {
    match expr {
        CompareExpr::Column(col_ref) => cell_expr_domain(col_ref.cell_type),
        CompareExpr::Text(_)
        | CompareExpr::TextSet(_)
        | CompareExpr::Concat(..)
        | CompareExpr::Capture(..)
        | CompareExpr::Lower(_)
        | CompareExpr::StripPrefix(..)
        | CompareExpr::StripSuffix(..)
        | CompareExpr::NaturalKey(_) => ExprDomain::TextLike,
        CompareExpr::Number(_)
        | CompareExpr::NumberSet(_)
        | CompareExpr::CharLen(_)
        | CompareExpr::Add(..)
        | CompareExpr::Subtract(..) => ExprDomain::Number,
        CompareExpr::Tuple(items) => ExprDomain::Tuple(Count(items.len())),
        CompareExpr::TupleSet(rows) => {
            ExprDomain::Tuple(Count(rows.first().map_or(0_usize, Vec::len)))
        }
    }
}

/// Look up a relation schema by name in `env`.
pub(super) fn resolve_relation<'a>(
    env: &CompareEnv<'a>,
    name: &WordText,
) -> Result<&'a RelationSchema, ComparePlanError> {
    env.schemas
        .get(&PlanTextSlice(name.as_ref()))
        .copied()
        .ok_or_else(|| ComparePlanError::UnknownRelation(name.clone()))
}

/// Resolve `alias.column` inside `env`.
fn resolve_column(
    env: &CompareEnv<'_>,
    alias: &WordText,
    column: &WordText,
) -> Result<CompareColumnRef, ComparePlanError> {
    let Some((binding_idx, entry)) = env
        .bindings
        .iter()
        .enumerate()
        .rev()
        .find(|(_, item)| item.alias == *alias)
    else {
        return Err(ComparePlanError::UnknownAlias(alias.clone()));
    };
    let Some((col_idx, col_schema)) = entry
        .schema
        .columns
        .iter()
        .enumerate()
        .find(|(_, col)| col.name == *column)
    else {
        return Err(ComparePlanError::UnknownColumn(column.clone()));
    };
    Ok(CompareColumnRef {
        binding: Count::from(binding_idx),
        column: Count::from(col_idx),
        cell_type: col_schema.cell_type,
    })
}

/// Resolve `WordSet` against `env.consts`.
fn resolve_word_set(env: &CompareEnv<'_>, set: WordSet) -> Result<Vec<WordText>, ComparePlanError> {
    match set {
        WordSet::Literal(items) => Ok(items),
        WordSet::Const(name) => {
            let def = env
                .consts
                .iter()
                .find(|item| item.name == name)
                .ok_or_else(|| ComparePlanError::UnknownConst(name))?;
            let ConstValue::Words(items) = &def.value else {
                return Err(ComparePlanError::InvalidExpression);
            };
            Ok(items.clone())
        }
        WordSet::Param(name) => Err(ComparePlanError::UndeclaredParam(name)),
    }
}

/// Resolve `TupleWordSet` against `env.consts`.
fn resolve_tuple_set(
    env: &CompareEnv<'_>,
    set: TupleWordSet,
) -> Result<Vec<Vec<WordText>>, ComparePlanError> {
    let rows = match set {
        TupleWordSet::Literal(items) => items,
        TupleWordSet::Const(name) => {
            let def = env
                .consts
                .iter()
                .find(|item| item.name == name)
                .ok_or_else(|| ComparePlanError::UnknownConst(name))?;
            let ConstValue::Tuples(items) = &def.value else {
                return Err(ComparePlanError::InvalidExpression);
            };
            items.clone()
        }
    };
    let Some(first) = rows.first() else {
        return Err(ComparePlanError::InvalidExpression);
    };
    if first.len() < 2_usize || rows.iter().any(|row| row.len() != first.len()) {
        return Err(ComparePlanError::InvalidExpression);
    }
    Ok(rows)
}

/// Lower one owned non-compound leaf `WrittenValue`.
pub(super) fn lower_expr_leaf(
    mut value: WrittenValue,
    env: &CompareEnv<'_>,
) -> Result<CompareExpr, ComparePlanError> {
    let out = match &mut value {
        WrittenValue::Property(alias, column) => {
            CompareExpr::Column(resolve_column(env, alias, column)?)
        }
        WrittenValue::Bytes(word) => {
            CompareExpr::Text(mem::replace(word, WordText::from(EMPTY_TEXT)))
        }
        WrittenValue::Number(num) => CompareExpr::Number(*num),
        WrittenValue::ByteSet(set) => {
            let taken = mem::replace(set, WordSet::Literal(Vec::new()));
            CompareExpr::TextSet(resolve_word_set(env, taken)?)
        }
        WrittenValue::NumberSet(NumberSet::Literal(items)) => {
            CompareExpr::NumberSet(mem::take(items))
        }
        WrittenValue::NumberSet(NumberSet::Param(name)) | WrittenValue::Param(name) => {
            return Err(ComparePlanError::UndeclaredParam(mem::replace(
                name,
                WordText::from(EMPTY_TEXT),
            )));
        }
        WrittenValue::TupleSet(set) => {
            let taken = mem::replace(set, TupleWordSet::Literal(Vec::new()));
            CompareExpr::TupleSet(resolve_tuple_set(env, taken)?)
        }
        WrittenValue::Path(_)
        | WrittenValue::Tuple(_)
        | WrittenValue::Add(..)
        | WrittenValue::Subtract(..)
        | WrittenValue::Call(..) => return Err(ComparePlanError::InvalidExpression),
    };
    Ok(out)
}

/// Resolve `CompareEmitAnchor` for `emit <alias>[.<col>]`.
pub(super) fn resolve_emit_anchor(
    env: &CompareEnv<'_>,
    emit_alias: &WordText,
    emit_column: &WrittenEmitColumn,
) -> Result<CompareEmitAnchor, ComparePlanError> {
    match emit_column {
        WrittenEmitColumn::Explicit(col_name) => {
            let col_ref = resolve_column(env, emit_alias, col_name)?;
            match col_ref.cell_type {
                CompareCellType::Span => Ok(CompareEmitAnchor::SpanColumn(col_ref)),
                CompareCellType::File | CompareCellType::Text => {
                    Ok(CompareEmitAnchor::FileColumn(col_ref))
                }
                CompareCellType::Number => Err(ComparePlanError::InvalidExpression),
            }
        }
        WrittenEmitColumn::Implicit => {
            let Some((binding_idx, entry)) = env
                .bindings
                .iter()
                .enumerate()
                .find(|(_, item)| item.alias == *emit_alias)
            else {
                return Err(ComparePlanError::UnknownAlias(emit_alias.clone()));
            };
            if let Some((col_idx, _)) = entry
                .schema
                .columns
                .iter()
                .enumerate()
                .find(|(_, col)| col.cell_type == CompareCellType::Span)
            {
                return Ok(CompareEmitAnchor::SpanColumn(CompareColumnRef {
                    binding: Count::from(binding_idx),
                    column: Count::from(col_idx),
                    cell_type: CompareCellType::Span,
                }));
            }
            if let Some((col_idx, col)) = entry
                .schema
                .columns
                .iter()
                .enumerate()
                .find(|(_, col)| col.cell_type == CompareCellType::File)
            {
                return Ok(CompareEmitAnchor::FileColumn(CompareColumnRef {
                    binding: Count::from(binding_idx),
                    column: Count::from(col_idx),
                    cell_type: col.cell_type,
                }));
            }
            if let Some((col_idx, col)) =
                entry.schema.columns.iter().enumerate().find(|(_, col)| {
                    col.name.as_ref() == FILE_COL_NAME && col.cell_type == CompareCellType::Text
                })
            {
                return Ok(CompareEmitAnchor::FileColumn(CompareColumnRef {
                    binding: Count::from(binding_idx),
                    column: Count::from(col_idx),
                    cell_type: col.cell_type,
                }));
            }
            Err(ComparePlanError::InvalidExpression)
        }
    }
}

/// Left-fold the last `count` text expressions on `values` into `CompareExpr::Concat`.
pub(super) fn fold_concat_expr(
    values: &mut Vec<CompareExpr>,
    count: Count,
) -> Result<(), ComparePlanError> {
    let start = values.len().saturating_sub(count.0);
    let mut drained = values.drain(start..);
    let Some(mut acc) = drained.next() else {
        return Err(ComparePlanError::InvalidExpression);
    };
    if expr_domain(&acc) != ExprDomain::TextLike {
        return Err(ComparePlanError::InvalidExpression);
    }
    for next in drained {
        if expr_domain(&next) != ExprDomain::TextLike {
            return Err(ComparePlanError::InvalidExpression);
        }
        acc = CompareExpr::Concat(Box::new(acc), Box::new(next));
    }
    values.push(acc);
    Ok(())
}

/// Verify element-wise tuple domains are compatible with `cmp` using a single flat worklist loop.
pub(super) fn validate_tuple_comparison(
    left: &CompareExpr,
    right: &CompareExpr,
    cmp: Comparison,
) -> Result<(), ComparePlanError> {
    let ordering = if matches!(
        cmp,
        Comparison::Less | Comparison::AtMost | Comparison::Greater | Comparison::AtLeast
    ) {
        TupleOrdering::Ordered
    } else {
        TupleOrdering::Unordered
    };
    let mut stack = vec![TupleCheckItem::Pair(TupleExprPair { left, right })];
    while let Some(item) = stack.pop() {
        match item {
            TupleCheckItem::TextOnly(expr) => {
                if expr_domain(expr) != ExprDomain::TextLike {
                    return Err(ComparePlanError::InvalidExpression);
                }
            }
            TupleCheckItem::Pair(pair) => match (pair.left, pair.right) {
                (CompareExpr::Tuple(l_items), CompareExpr::Tuple(r_items)) => {
                    if l_items.len() != r_items.len() {
                        return Err(ComparePlanError::InvalidExpression);
                    }
                    stack.extend(l_items.iter().zip(r_items).rev().map(|(l_item, r_item)| {
                        TupleCheckItem::Pair(TupleExprPair {
                            left: l_item,
                            right: r_item,
                        })
                    }));
                }
                (CompareExpr::Tuple(l_items), CompareExpr::TupleSet(_)) => {
                    if ordering == TupleOrdering::Ordered {
                        return Err(ComparePlanError::InvalidExpression);
                    }
                    stack.extend(l_items.iter().rev().map(TupleCheckItem::TextOnly));
                }
                (lhs, rhs) => {
                    let l_dom = expr_domain(lhs);
                    let r_dom = expr_domain(rhs);
                    if l_dom != r_dom {
                        return Err(ComparePlanError::InvalidExpression);
                    }
                    if ordering == TupleOrdering::Ordered && l_dom == ExprDomain::Span {
                        return Err(ComparePlanError::InvalidExpression);
                    }
                    if matches!(l_dom, ExprDomain::Tuple(_)) {
                        return Err(ComparePlanError::InvalidExpression);
                    }
                }
            },
        }
    }
    Ok(())
}

/// Verify that a glob or glob-set right-hand operand compiles cleanly.
pub(super) fn validate_glob_operand(right: &CompareExpr) -> Result<(), ComparePlanError> {
    match right {
        CompareExpr::Text(glob) => regex_glob::validate_glob_pattern(PlanTextSlice(glob.as_ref())),
        CompareExpr::TextSet(globs) => regex_glob::validate_glob_set(globs.as_slice()),
        CompareExpr::Column(_)
        | CompareExpr::Number(_)
        | CompareExpr::NumberSet(_)
        | CompareExpr::Tuple(_)
        | CompareExpr::TupleSet(_)
        | CompareExpr::Concat(..)
        | CompareExpr::Capture(..)
        | CompareExpr::Lower(_)
        | CompareExpr::StripPrefix(..)
        | CompareExpr::StripSuffix(..)
        | CompareExpr::CharLen(_)
        | CompareExpr::NaturalKey(_)
        | CompareExpr::Add(..)
        | CompareExpr::Subtract(..) => Err(ComparePlanError::InvalidExpression),
    }
}
