//! Iterative Stage-2 expression lowering and comparison validation.

use super::super::errors::ComparePlanError;
use super::super::service::regex_check::{
    validate_glob_pattern, validate_glob_set, validate_text_regex,
};
use super::super::types::{CompareComparison, CompareExpr};
use super::env::{
    CompareEnv, ExprDomain, expr_domain, finish_capture_expr, finish_strip_expr,
    validate_all_text_items,
};
use crate::pattern_plan::types::Comparison;
use ryo_ryoql::pattern::types::{WrittenComparison, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;

/// Unary text function kind lowered in Stage-2 scalar expressions.
#[derive(Clone, Copy)]
enum UnaryTextOp {
    /// Lowercase text.
    Lower,
    /// Character count.
    Len,
    /// Natural sort key.
    NaturalKey,
}

/// Affix side for `strip_prefix` / `strip_suffix`.
#[derive(Clone, Copy)]
pub(super) enum StripSide {
    /// Strip prefix.
    Prefix,
    /// Strip suffix.
    Suffix,
}

/// Closed arithmetic operator kind.
#[derive(Clone, Copy)]
enum ArithmeticOp {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
}

/// Worklist step for iterative post-order Stage-2 expression lowering.
enum LowerExprWork<'a> {
    /// Descend into a `WrittenValue`.
    Visit(&'a WrittenValue),
    /// Combine the last `usize` expressions into a `Tuple`.
    BuildTuple(usize),
    /// Combine the top two expressions into an `Add`.
    BuildAdd,
    /// Combine the top two expressions into a `Subtract`.
    BuildSubtract,
    /// Left-fold the last `usize` text expressions into `Concat`.
    BuildConcat(usize),
    /// Validate and wrap the top text expression in `Capture`.
    BuildCapture(&'a WordText),
    /// Wrap the top text expression in `StripPrefix` or `StripSuffix`.
    BuildStrip(&'a WordText, StripSide),
    /// Wrap the top text expression in `Lower`, `CharLen`, or `NaturalKey`.
    BuildUnaryText(UnaryTextOp),
}

/// Iterative post-order lowerer for Stage-2 scalar expressions.
struct ExprLowerer<'a> {
    /// Explicit traversal work stack.
    work: Vec<LowerExprWork<'a>>,
    /// Evaluated post-order value stack.
    values: Vec<CompareExpr>,
}

impl<'a> ExprLowerer<'a> {
    /// Enqueue children for a Stage-2 scalar function call.
    fn enqueue_call(
        &mut self,
        func: &str,
        args: &'a [WrittenValue],
    ) -> Result<(), ComparePlanError> {
        match (func, args) {
            ("concat", [_, rest @ ..]) if !rest.is_empty() => {
                self.work.push(LowerExprWork::BuildConcat(args.len()));
                self.work
                    .extend(args.iter().rev().map(LowerExprWork::Visit));
                Ok(())
            }
            ("capture", [source, WrittenValue::Bytes(pattern)]) => {
                self.work.push(LowerExprWork::BuildCapture(pattern));
                self.work.push(LowerExprWork::Visit(source));
                Ok(())
            }
            ("strip_prefix", [source, WrittenValue::Bytes(affix)]) => {
                self.work
                    .push(LowerExprWork::BuildStrip(affix, StripSide::Prefix));
                self.work.push(LowerExprWork::Visit(source));
                Ok(())
            }
            ("strip_suffix", [source, WrittenValue::Bytes(affix)]) => {
                self.work
                    .push(LowerExprWork::BuildStrip(affix, StripSide::Suffix));
                self.work.push(LowerExprWork::Visit(source));
                Ok(())
            }
            ("lower", [source]) => {
                self.work
                    .push(LowerExprWork::BuildUnaryText(UnaryTextOp::Lower));
                self.work.push(LowerExprWork::Visit(source));
                Ok(())
            }
            ("len", [source]) => {
                self.work
                    .push(LowerExprWork::BuildUnaryText(UnaryTextOp::Len));
                self.work.push(LowerExprWork::Visit(source));
                Ok(())
            }
            ("natural_key", [source]) => {
                self.work
                    .push(LowerExprWork::BuildUnaryText(UnaryTextOp::NaturalKey));
                self.work.push(LowerExprWork::Visit(source));
                Ok(())
            }
            _ => Err(ComparePlanError::InvalidExpression),
        }
    }

    /// Pop the top two numeric expressions and combine them as `Add` or `Subtract`.
    fn finish_arithmetic(&mut self, op: ArithmeticOp) -> Result<(), ComparePlanError> {
        let (Some(right), Some(left)) = (self.values.pop(), self.values.pop()) else {
            return Err(ComparePlanError::InvalidExpression);
        };
        if expr_domain(&left) != ExprDomain::Number || expr_domain(&right) != ExprDomain::Number {
            return Err(ComparePlanError::InvalidExpression);
        }
        let expr = match op {
            ArithmeticOp::Add => CompareExpr::Add(Box::new(left), Box::new(right)),
            ArithmeticOp::Subtract => CompareExpr::Subtract(Box::new(left), Box::new(right)),
        };
        self.values.push(expr);
        Ok(())
    }

    /// Left-fold the last `count` text-like expressions into a `CompareExpr::Concat` chain.
    fn finish_concat(&mut self, count: usize) -> Result<(), ComparePlanError> {
        let start = self.values.len().saturating_sub(count);
        let mut drained = self.values.drain(start..);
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
        self.values.push(acc);
        Ok(())
    }

    /// Wrap the top text-like expression in `Lower`, `CharLen`, or `NaturalKey`.
    fn finish_unary_text(&mut self, op: UnaryTextOp) -> Result<(), ComparePlanError> {
        let Some(input) = self.values.pop() else {
            return Err(ComparePlanError::InvalidExpression);
        };
        if expr_domain(&input) != ExprDomain::TextLike {
            return Err(ComparePlanError::InvalidExpression);
        }
        let expr = match op {
            UnaryTextOp::Lower => CompareExpr::Lower(Box::new(input)),
            UnaryTextOp::Len => CompareExpr::CharLen(Box::new(input)),
            UnaryTextOp::NaturalKey => CompareExpr::NaturalKey(Box::new(input)),
        };
        self.values.push(expr);
        Ok(())
    }
}

/// Lower one Stage-2 scalar expression iteratively.
pub(super) fn lower_expr(
    value: &WrittenValue,
    env: &CompareEnv<'_>,
) -> Result<CompareExpr, ComparePlanError> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(LowerExprWork::Visit(value));
    let mut lowerer = ExprLowerer {
        work,
        values: Vec::with_capacity(8_usize),
    };
    while let Some(step) = lowerer.work.pop() {
        match step {
            LowerExprWork::Visit(cur) => match cur {
                WrittenValue::Tuple(items) => {
                    if items.len() < 2 {
                        return Err(ComparePlanError::InvalidExpression);
                    }
                    lowerer.work.push(LowerExprWork::BuildTuple(items.len()));
                    lowerer
                        .work
                        .extend(items.iter().rev().map(LowerExprWork::Visit));
                }
                WrittenValue::Add(lhs, rhs) => {
                    lowerer.work.push(LowerExprWork::BuildAdd);
                    lowerer.work.push(LowerExprWork::Visit(rhs));
                    lowerer.work.push(LowerExprWork::Visit(lhs));
                }
                WrittenValue::Subtract(lhs, rhs) => {
                    lowerer.work.push(LowerExprWork::BuildSubtract);
                    lowerer.work.push(LowerExprWork::Visit(rhs));
                    lowerer.work.push(LowerExprWork::Visit(lhs));
                }
                WrittenValue::Call(func, args) => lowerer.enqueue_call(func.as_ref(), args)?,
                WrittenValue::Property(..)
                | WrittenValue::Bytes(_)
                | WrittenValue::Number(_)
                | WrittenValue::ByteSet(_)
                | WrittenValue::NumberSet(_)
                | WrittenValue::Param(_)
                | WrittenValue::TupleSet(_)
                | WrittenValue::Path(_) => lowerer.values.push(env.lower_expr_leaf(cur)?),
            },
            LowerExprWork::BuildTuple(count) => {
                let start = lowerer.values.len().saturating_sub(count);
                let items = lowerer.values.drain(start..).collect();
                lowerer.values.push(CompareExpr::Tuple(items));
            }
            LowerExprWork::BuildAdd => lowerer.finish_arithmetic(ArithmeticOp::Add)?,
            LowerExprWork::BuildSubtract => lowerer.finish_arithmetic(ArithmeticOp::Subtract)?,
            LowerExprWork::BuildConcat(count) => lowerer.finish_concat(count)?,
            LowerExprWork::BuildCapture(pattern) => {
                let Some(input) = lowerer.values.pop() else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                lowerer.values.push(finish_capture_expr(input, pattern)?);
            }
            LowerExprWork::BuildStrip(affix, side) => {
                let Some(input) = lowerer.values.pop() else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                lowerer.values.push(finish_strip_expr(input, affix, side)?);
            }
            LowerExprWork::BuildUnaryText(op) => lowerer.finish_unary_text(op)?,
        }
    }
    lowerer
        .values
        .pop()
        .ok_or(ComparePlanError::InvalidExpression)
}

/// Closed order classification for tuple comparisons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TupleOrdering {
    /// Equality / set membership comparison.
    Unordered,
    /// Ordering comparison (`<`, `<=`, `>`, `>=`).
    Ordered,
}

/// Cohesive stack validator checking element-wise tuple domain compatibility iteratively.
struct TupleValidator<'a> {
    /// Whether the comparison operator imposes ordering (`<`, `<=`, `>`, `>=`).
    ordering: TupleOrdering,
    /// Pending nested tuple pairs awaiting element-wise validation.
    stack: Vec<(&'a CompareExpr, &'a CompareExpr)>,
}

impl<'a> TupleValidator<'a> {
    /// Validate one zipped pair of tuple slices and push nested tuple pairs onto `self.stack`.
    fn validate_pair_items(
        &mut self,
        l_items: &'a [CompareExpr],
        r_items: &'a [CompareExpr],
    ) -> Result<(), ComparePlanError> {
        for (l_item, r_item) in l_items.iter().zip(r_items) {
            let l_dom = expr_domain(l_item);
            let r_dom = expr_domain(r_item);
            if l_dom != r_dom {
                return Err(ComparePlanError::InvalidExpression);
            }
            if self.ordering == TupleOrdering::Ordered && l_dom == ExprDomain::Span {
                return Err(ComparePlanError::InvalidExpression);
            }
            if matches!(l_dom, ExprDomain::Tuple(_)) {
                self.stack.push((l_item, r_item));
            }
        }
        Ok(())
    }
}

/// Validate element-wise tuple domain compatibility for a comparison operator iteratively.
fn validate_tuple_comparison(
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
    let mut validator = TupleValidator {
        ordering,
        stack: vec![(left, right)],
    };
    while let Some((lhs, rhs)) = validator.stack.pop() {
        match (lhs, rhs) {
            (CompareExpr::Tuple(l_items), CompareExpr::Tuple(r_items)) => {
                if l_items.len() != r_items.len() {
                    return Err(ComparePlanError::InvalidExpression);
                }
                validator.validate_pair_items(l_items, r_items)?;
            }
            (CompareExpr::Tuple(l_items), CompareExpr::TupleSet(_)) => {
                if validator.ordering == TupleOrdering::Ordered {
                    return Err(ComparePlanError::InvalidExpression);
                }
                validate_all_text_items(l_items)?;
            }
            _ => return Err(ComparePlanError::InvalidExpression),
        }
    }
    Ok(())
}

/// Validate a glob or glob-set right-hand operand using the shared regex/glob validator.
fn validate_glob_operand(right: &CompareExpr) -> Result<(), ComparePlanError> {
    match right {
        CompareExpr::Text(glob) => validate_glob_pattern(glob.as_ref()),
        CompareExpr::TextSet(globs) => validate_glob_set(globs),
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

/// Lower a comparison operator spelling against its left and right expressions.
fn lower_comparison_op(
    operator: &str,
    left: &CompareExpr,
    right: &CompareExpr,
) -> Result<Comparison, ComparePlanError> {
    let left_dom = expr_domain(left);
    let right_dom = expr_domain(right);
    if left_dom != right_dom {
        return Err(ComparePlanError::InvalidExpression);
    }
    let cmp = match operator {
        "=" => Comparison::Equal,
        "!=" => Comparison::Unequal,
        "<" => Comparison::Less,
        "<=" => Comparison::AtMost,
        ">" => Comparison::Greater,
        ">=" => Comparison::AtLeast,
        "matches" if left_dom == ExprDomain::TextLike => {
            let CompareExpr::Text(pattern) = right else {
                return Err(ComparePlanError::InvalidExpression);
            };
            validate_text_regex(pattern.as_ref())?;
            Comparison::Matches
        }
        "excludes" if left_dom == ExprDomain::TextLike => {
            let CompareExpr::Text(pattern) = right else {
                return Err(ComparePlanError::InvalidExpression);
            };
            validate_text_regex(pattern.as_ref())?;
            Comparison::Excludes
        }
        "starts_with" if left_dom == ExprDomain::TextLike => Comparison::StartsWith,
        "not starts_with" if left_dom == ExprDomain::TextLike => Comparison::NotStartsWith,
        "ends_with" if left_dom == ExprDomain::TextLike => Comparison::EndsWith,
        "not ends_with" if left_dom == ExprDomain::TextLike => Comparison::NotEndsWith,
        "glob" if left_dom == ExprDomain::TextLike => {
            validate_glob_operand(right)?;
            Comparison::Glob
        }
        "not glob" if left_dom == ExprDomain::TextLike => {
            validate_glob_operand(right)?;
            Comparison::NotGlob
        }
        "in" if matches!(
            right,
            CompareExpr::TextSet(_) | CompareExpr::NumberSet(_) | CompareExpr::TupleSet(_)
        ) =>
        {
            Comparison::In
        }
        "not in"
            if matches!(
                right,
                CompareExpr::TextSet(_) | CompareExpr::NumberSet(_) | CompareExpr::TupleSet(_)
            ) =>
        {
            Comparison::NotIn
        }
        _ => return Err(ComparePlanError::InvalidExpression),
    };
    if matches!(
        (left_dom, cmp),
        (
            ExprDomain::Span,
            Comparison::Less | Comparison::AtMost | Comparison::Greater | Comparison::AtLeast
        )
    ) {
        return Err(ComparePlanError::InvalidExpression);
    }
    if matches!(left_dom, ExprDomain::Tuple(_)) {
        validate_tuple_comparison(left, right, cmp)?;
    }
    Ok(cmp)
}

/// Lower one scalar `WrittenComparison`.
pub(super) fn lower_comparison(
    comp: &WrittenComparison,
    env: &CompareEnv<'_>,
) -> Result<CompareComparison, ComparePlanError> {
    let left = lower_expr(&comp.left, env)?;
    let right = lower_expr(&comp.right, env)?;
    let comparison = lower_comparison_op(comp.operator.as_ref(), &left, &right)?;
    Ok(CompareComparison {
        left,
        comparison,
        right,
    })
}
