//! Iterative Stage-2 scalar expression, comparison, emit-field, count-header, and cyclic lowering.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{
    CompareComparison, CompareDistinct, CompareEmitField, CompareExpr, ComparePredicate,
};
use super::super::constants::{
    EMPTY_TEXT, FN_CAPTURE, FN_CONCAT, FN_LEN, FN_LOWER, FN_NATURAL_KEY, FN_STRIP_PREFIX,
    FN_STRIP_SUFFIX, OP_ENDS_WITH, OP_EQ, OP_EXCLUDES, OP_GE, OP_GLOB, OP_GT, OP_IN, OP_LE, OP_LT,
    OP_MATCHES, OP_NE, OP_NOT_ENDS_WITH, OP_NOT_GLOB, OP_NOT_IN, OP_NOT_STARTS_WITH,
    OP_STARTS_WITH,
};
use super::super::schema::PlanTextSlice;
use super::super::types::{
    ArithmeticOp, BoundCompareAlias, CompareEnv, ExprDomain, LowerExprState, LowerExprWork,
    PreparedCount, StripSide, UnaryTextOp,
};
use super::{lower_leaf, regex_glob};
use crate::pattern_plan::types::Comparison;
use ryo_relations::cells::types::Integer;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{
    WrittenCompareBinding, WrittenCompareEmitField, WrittenComparison, WrittenDistinctSpec,
    WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::mem;

impl LowerExprState {
    /// Expand one owned `WrittenValue` onto the post-order Stage-2 expression lowering stacks.
    fn visit_written(
        &mut self,
        mut cur: WrittenValue,
        env: &CompareEnv<'_>,
    ) -> Result<(), ComparePlanError> {
        match &mut cur {
            WrittenValue::Tuple(items) => {
                let taken = mem::take(items);
                if taken.len() < 2_usize {
                    return Err(ComparePlanError::InvalidExpression);
                }
                self.work
                    .push(LowerExprWork::BuildTuple(Count(taken.len())));
                self.work
                    .extend(taken.into_iter().rev().map(LowerExprWork::Visit));
            }
            WrittenValue::Add(lhs, rhs) => {
                let taken_lhs =
                    mem::replace(&mut **lhs, WrittenValue::Number(Integer::from(0_i64)));
                let taken_rhs =
                    mem::replace(&mut **rhs, WrittenValue::Number(Integer::from(0_i64)));
                self.work
                    .push(LowerExprWork::BuildArithmetic(ArithmeticOp::Add));
                self.work.push(LowerExprWork::Visit(taken_rhs));
                self.work.push(LowerExprWork::Visit(taken_lhs));
            }
            WrittenValue::Subtract(lhs, rhs) => {
                let taken_lhs =
                    mem::replace(&mut **lhs, WrittenValue::Number(Integer::from(0_i64)));
                let taken_rhs =
                    mem::replace(&mut **rhs, WrittenValue::Number(Integer::from(0_i64)));
                self.work
                    .push(LowerExprWork::BuildArithmetic(ArithmeticOp::Subtract));
                self.work.push(LowerExprWork::Visit(taken_rhs));
                self.work.push(LowerExprWork::Visit(taken_lhs));
            }
            WrittenValue::Call(func, args) => {
                let taken_func = mem::replace(func, WordText::from(EMPTY_TEXT));
                let taken_args = mem::take(args);
                self.visit_call(&taken_func, taken_args)?;
            }
            WrittenValue::Property(..)
            | WrittenValue::Bytes(_)
            | WrittenValue::Number(_)
            | WrittenValue::ByteSet(_)
            | WrittenValue::NumberSet(_)
            | WrittenValue::Param(_)
            | WrittenValue::TupleSet(_)
            | WrittenValue::Path(_) => self.values.push(lower_leaf::lower_expr_leaf(cur, env)?),
        }
        Ok(())
    }

    /// Expand one Stage-2 function call onto `self.work`.
    fn visit_call(
        &mut self,
        func: &WordText,
        args: Vec<WrittenValue>,
    ) -> Result<(), ComparePlanError> {
        let mut iter = args.into_iter();
        match func.as_ref() {
            FN_CONCAT => {
                let len = iter.len();
                if len < 2_usize {
                    return Err(ComparePlanError::InvalidExpression);
                }
                self.work.push(LowerExprWork::BuildConcat(Count(len)));
                self.work.extend(iter.rev().map(LowerExprWork::Visit));
            }
            FN_CAPTURE => {
                let (Some(source), Some(mut second), None) =
                    (iter.next(), iter.next(), iter.next())
                else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                let WrittenValue::Bytes(pattern) = &mut second else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                let taken_pattern = mem::replace(pattern, WordText::from(EMPTY_TEXT));
                self.work.push(LowerExprWork::BuildCapture(taken_pattern));
                self.work.push(LowerExprWork::Visit(source));
            }
            FN_STRIP_PREFIX => {
                let (Some(source), Some(mut second), None) =
                    (iter.next(), iter.next(), iter.next())
                else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                let WrittenValue::Bytes(affix) = &mut second else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                let taken_affix = mem::replace(affix, WordText::from(EMPTY_TEXT));
                self.work
                    .push(LowerExprWork::BuildStrip(taken_affix, StripSide::Prefix));
                self.work.push(LowerExprWork::Visit(source));
            }
            FN_STRIP_SUFFIX => {
                let (Some(source), Some(mut second), None) =
                    (iter.next(), iter.next(), iter.next())
                else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                let WrittenValue::Bytes(affix) = &mut second else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                let taken_affix = mem::replace(affix, WordText::from(EMPTY_TEXT));
                self.work
                    .push(LowerExprWork::BuildStrip(taken_affix, StripSide::Suffix));
                self.work.push(LowerExprWork::Visit(source));
            }
            FN_LOWER => {
                let (Some(source), None) = (iter.next(), iter.next()) else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                self.work
                    .push(LowerExprWork::BuildUnaryText(UnaryTextOp::Lower));
                self.work.push(LowerExprWork::Visit(source));
            }
            FN_LEN => {
                let (Some(source), None) = (iter.next(), iter.next()) else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                self.work
                    .push(LowerExprWork::BuildUnaryText(UnaryTextOp::Len));
                self.work.push(LowerExprWork::Visit(source));
            }
            FN_NATURAL_KEY => {
                let (Some(source), None) = (iter.next(), iter.next()) else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                self.work
                    .push(LowerExprWork::BuildUnaryText(UnaryTextOp::NaturalKey));
                self.work.push(LowerExprWork::Visit(source));
            }
            _ => return Err(ComparePlanError::InvalidExpression),
        }
        Ok(())
    }

    /// Apply one post-order reduction step during Stage-2 scalar expression lowering.
    fn reduce_step(&mut self, step: LowerExprWork) -> Result<(), ComparePlanError> {
        match step {
            LowerExprWork::Visit(_) => return Err(ComparePlanError::InvalidExpression),
            LowerExprWork::BuildTuple(count) => {
                let start = self.values.len().saturating_sub(count.0);
                let items = self.values.drain(start..).collect();
                self.values.push(CompareExpr::Tuple(items));
            }
            LowerExprWork::BuildArithmetic(op) => {
                let (Some(right), Some(left)) = (self.values.pop(), self.values.pop()) else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                if lower_leaf::expr_domain(&left) != ExprDomain::Number
                    || lower_leaf::expr_domain(&right) != ExprDomain::Number
                {
                    return Err(ComparePlanError::InvalidExpression);
                }
                self.values.push(match op {
                    ArithmeticOp::Add => CompareExpr::Add(Box::new(left), Box::new(right)),
                    ArithmeticOp::Subtract => {
                        CompareExpr::Subtract(Box::new(left), Box::new(right))
                    }
                });
            }
            LowerExprWork::BuildConcat(count) => {
                lower_leaf::fold_concat_expr(&mut self.values, count)?;
            }
            LowerExprWork::BuildCapture(pattern) => {
                let Some(input) = self.values.pop() else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                if lower_leaf::expr_domain(&input) != ExprDomain::TextLike {
                    return Err(ComparePlanError::InvalidExpression);
                }
                regex_glob::validate_text_regex(PlanTextSlice(pattern.as_ref()))?;
                self.values
                    .push(CompareExpr::Capture(Box::new(input), pattern));
            }
            LowerExprWork::BuildStrip(affix, side) => {
                let Some(input) = self.values.pop() else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                if lower_leaf::expr_domain(&input) != ExprDomain::TextLike {
                    return Err(ComparePlanError::InvalidExpression);
                }
                self.values.push(match side {
                    StripSide::Prefix => CompareExpr::StripPrefix(Box::new(input), affix),
                    StripSide::Suffix => CompareExpr::StripSuffix(Box::new(input), affix),
                });
            }
            LowerExprWork::BuildUnaryText(op) => {
                let Some(input) = self.values.pop() else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                if lower_leaf::expr_domain(&input) != ExprDomain::TextLike {
                    return Err(ComparePlanError::InvalidExpression);
                }
                self.values.push(match op {
                    UnaryTextOp::Lower => CompareExpr::Lower(Box::new(input)),
                    UnaryTextOp::Len => CompareExpr::CharLen(Box::new(input)),
                    UnaryTextOp::NaturalKey => CompareExpr::NaturalKey(Box::new(input)),
                });
            }
        }
        Ok(())
    }
}

/// Iteratively lower an owned Stage-2 scalar `WrittenValue` into a `CompareExpr`.
pub(super) fn lower_expr(
    value: WrittenValue,
    env: &CompareEnv<'_>,
) -> Result<CompareExpr, ComparePlanError> {
    let mut state = LowerExprState {
        work: Vec::with_capacity(8_usize),
        values: Vec::with_capacity(8_usize),
    };
    state.work.push(LowerExprWork::Visit(value));
    while let Some(step) = state.work.pop() {
        if let LowerExprWork::Visit(cur) = step {
            state.visit_written(cur, env)?;
        } else {
            state.reduce_step(step)?;
        }
    }
    state
        .values
        .pop()
        .ok_or(ComparePlanError::InvalidExpression)
}

/// Lower one owned Stage-2 scalar `WrittenComparison`.
pub(super) fn lower_comparison(
    comp: WrittenComparison,
    env: &CompareEnv<'_>,
) -> Result<CompareComparison, ComparePlanError> {
    let left_expr = lower_expr(comp.left, env)?;
    let right_expr = lower_expr(comp.right, env)?;
    let left_dom = lower_leaf::expr_domain(&left_expr);
    let right_dom = lower_leaf::expr_domain(&right_expr);
    if left_dom != right_dom {
        return Err(ComparePlanError::InvalidExpression);
    }
    let operator = match comp.operator.as_ref() {
        OP_EQ => Comparison::Equal,
        OP_NE => Comparison::Unequal,
        OP_LT => Comparison::Less,
        OP_LE => Comparison::AtMost,
        OP_GT => Comparison::Greater,
        OP_GE => Comparison::AtLeast,
        OP_MATCHES if left_dom == ExprDomain::TextLike => {
            let CompareExpr::Text(pattern) = &right_expr else {
                return Err(ComparePlanError::InvalidExpression);
            };
            regex_glob::validate_text_regex(PlanTextSlice(pattern.as_ref()))?;
            Comparison::Matches
        }
        OP_EXCLUDES if left_dom == ExprDomain::TextLike => {
            let CompareExpr::Text(pattern) = &right_expr else {
                return Err(ComparePlanError::InvalidExpression);
            };
            regex_glob::validate_text_regex(PlanTextSlice(pattern.as_ref()))?;
            Comparison::Excludes
        }
        OP_STARTS_WITH if left_dom == ExprDomain::TextLike => Comparison::StartsWith,
        OP_NOT_STARTS_WITH if left_dom == ExprDomain::TextLike => Comparison::NotStartsWith,
        OP_ENDS_WITH if left_dom == ExprDomain::TextLike => Comparison::EndsWith,
        OP_NOT_ENDS_WITH if left_dom == ExprDomain::TextLike => Comparison::NotEndsWith,
        OP_GLOB if left_dom == ExprDomain::TextLike => {
            lower_leaf::validate_glob_operand(&right_expr)?;
            Comparison::Glob
        }
        OP_NOT_GLOB if left_dom == ExprDomain::TextLike => {
            lower_leaf::validate_glob_operand(&right_expr)?;
            Comparison::NotGlob
        }
        OP_IN
            if matches!(
                right_expr,
                CompareExpr::TextSet(_) | CompareExpr::NumberSet(_) | CompareExpr::TupleSet(_)
            ) =>
        {
            Comparison::In
        }
        OP_NOT_IN
            if matches!(
                right_expr,
                CompareExpr::TextSet(_) | CompareExpr::NumberSet(_) | CompareExpr::TupleSet(_)
            ) =>
        {
            Comparison::NotIn
        }
        _ => return Err(ComparePlanError::InvalidExpression),
    };
    if matches!(
        (left_dom, operator),
        (
            ExprDomain::Span,
            Comparison::Less | Comparison::AtMost | Comparison::Greater | Comparison::AtLeast
        )
    ) {
        return Err(ComparePlanError::InvalidExpression);
    }
    if matches!(left_dom, ExprDomain::Tuple(_)) {
        lower_leaf::validate_tuple_comparison(&left_expr, &right_expr, operator)?;
    }
    Ok(CompareComparison {
        left_expr,
        operator,
        right_expr,
    })
}

/// Lower one owned structured emit payload field.
pub(super) fn lower_emit_field(
    field: WrittenCompareEmitField,
    env: &CompareEnv<'_>,
) -> Result<CompareEmitField, ComparePlanError> {
    let expr = lower_expr(field.value, env)?;
    if matches!(
        expr,
        CompareExpr::TextSet(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::TupleSet(_)
            | CompareExpr::Tuple(_)
    ) {
        return Err(ComparePlanError::InvalidExpression);
    }
    Ok(CompareEmitField {
        name: field.name,
        expr,
    })
}

/// Prepare and validate an owned `count(...)` header and push its inner binding onto `env`.
pub(super) fn prepare_count(
    env: &mut CompareEnv<'_>,
    binding: WrittenCompareBinding,
    distinct: WrittenDistinctSpec,
    operator: &WordText,
    rhs: WrittenValue,
) -> Result<PreparedCount, ComparePlanError> {
    let schema = lower_leaf::resolve_relation(env, &binding.relation)?;
    let lowered_distinct = match distinct {
        WrittenDistinctSpec::AllRows => CompareDistinct::AllRows,
        WrittenDistinctSpec::DistinctColumn(col_name) => {
            let Some(col_idx) = schema.columns.iter().position(|col| col.name == col_name) else {
                return Err(ComparePlanError::UnknownColumn(col_name));
            };
            CompareDistinct::Column(Count::from(col_idx))
        }
    };
    let lowered_rhs = lower_expr(rhs, env)?;
    if lower_leaf::expr_domain(&lowered_rhs) != ExprDomain::Number {
        return Err(ComparePlanError::InvalidExpression);
    }
    let comparison = match operator.as_ref() {
        OP_EQ => Comparison::Equal,
        OP_NE => Comparison::Unequal,
        OP_LT => Comparison::Less,
        OP_LE => Comparison::AtMost,
        OP_GT => Comparison::Greater,
        OP_GE => Comparison::AtLeast,
        _ => return Err(ComparePlanError::InvalidExpression),
    };
    env.bindings.push(BoundCompareAlias {
        alias: binding.alias,
        schema,
    });
    Ok(PreparedCount {
        relation: binding.relation,
        distinct: lowered_distinct,
        comparison,
        rhs: lowered_rhs,
    })
}

/// Lower an owned `cyclic(edge_rel, src_col, dst_col, from_expr, to_expr)` predicate.
pub(super) fn lower_cyclic_pred(
    env: &CompareEnv<'_>,
    edge_relation: WordText,
    src_column: &WordText,
    dst_column: &WordText,
    from_expr: WrittenValue,
    to_expr: WrittenValue,
) -> Result<ComparePredicate, ComparePlanError> {
    let schema = lower_leaf::resolve_relation(env, &edge_relation)?;
    let Some((src_idx, src_col)) = schema
        .columns
        .iter()
        .enumerate()
        .find(|(_, col)| col.name == *src_column)
    else {
        return Err(ComparePlanError::UnknownColumn(src_column.clone()));
    };
    let Some((dst_idx, dst_col)) = schema
        .columns
        .iter()
        .enumerate()
        .find(|(_, col)| col.name == *dst_column)
    else {
        return Err(ComparePlanError::UnknownColumn(dst_column.clone()));
    };
    let from_lowered = lower_expr(from_expr, env)?;
    let to_lowered = lower_expr(to_expr, env)?;
    let edge_dom = lower_leaf::cell_expr_domain(src_col.cell_type);
    if edge_dom != lower_leaf::cell_expr_domain(dst_col.cell_type)
        || lower_leaf::expr_domain(&from_lowered) != edge_dom
        || lower_leaf::expr_domain(&to_lowered) != edge_dom
    {
        return Err(ComparePlanError::InvalidExpression);
    }
    Ok(ComparePredicate::Cyclic {
        edge_relation,
        src_column: Count::from(src_idx),
        dst_column: Count::from(dst_idx),
        from_expr: from_lowered,
        to_expr: to_lowered,
    })
}
