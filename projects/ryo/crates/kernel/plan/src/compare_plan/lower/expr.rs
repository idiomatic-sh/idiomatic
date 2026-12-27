//! Stage-2 expression environment, iterative expression lowering, and comparison validation.

use super::super::errors::ComparePlanError;
use super::super::service::regex_check::{
    validate_glob_pattern, validate_glob_set, validate_text_regex,
};
use super::super::types::{
    CompareCellType, CompareColumnRef, CompareComparison, CompareExpr, RelationSchema,
};
use crate::pattern_plan::types::Comparison;
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, NumberSet, TupleWordSet, WordSet, WrittenComparison, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Static expression value domain in Stage-2 `compare` queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExprDomain {
    /// Text or file path string.
    TextLike,
    /// Signed 64-bit integer.
    Number,
    /// File-qualified byte span.
    Span,
    /// Fixed-arity tuple of scalars.
    Tuple(usize),
}

impl From<CompareCellType> for ExprDomain {
    fn from(cell: CompareCellType) -> Self {
        match cell {
            CompareCellType::Text | CompareCellType::File => Self::TextLike,
            CompareCellType::Number => Self::Number,
            CompareCellType::Span => Self::Span,
        }
    }
}

/// Resolve the static domain of a lowered `CompareExpr`.
pub(super) fn expr_domain(expr: &CompareExpr) -> ExprDomain {
    match expr {
        CompareExpr::Column(col_ref) => ExprDomain::from(col_ref.cell_type),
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
        CompareExpr::Tuple(items) => ExprDomain::Tuple(items.len()),
        CompareExpr::TupleSet(rows) => ExprDomain::Tuple(rows.first().map_or(0_usize, Vec::len)),
    }
}

/// Active binding scope during Stage-2 lowering.
pub(super) struct CompareEnv<'a> {
    /// All known relations (hosted + Stage-1 extracted).
    pub(super) schemas: &'a BTreeMap<&'a str, &'a RelationSchema>,
    /// Declared `const` aliases available in the query.
    pub(super) consts: &'a [ConstDefinition],
    /// Ordered visible bindings (`alias -> (binding_index, schema)`).
    pub(super) bindings: Vec<(WordText, &'a RelationSchema)>,
}

impl<'a> CompareEnv<'a> {
    /// Look up a relation schema by name.
    pub(super) fn relation(&self, name: &WordText) -> Result<&'a RelationSchema, ComparePlanError> {
        self.schemas
            .get(name.as_ref())
            .copied()
            .ok_or_else(|| ComparePlanError::UnknownRelation(name.clone()))
    }

    /// Resolve `alias.column` in the active binding scope.
    pub(super) fn resolve_column(
        &self,
        alias: &WordText,
        column: &WordText,
    ) -> Result<CompareColumnRef, ComparePlanError> {
        let Some((binding_idx, (_, schema))) = self
            .bindings
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (name, _))| name == alias)
        else {
            return Err(ComparePlanError::UnknownAlias(alias.clone()));
        };
        let Some((col_idx, col_schema)) = schema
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

    /// Resolve a `WordSet` against `consts`.
    fn resolve_word_set(&self, set: &WordSet) -> Result<Vec<WordText>, ComparePlanError> {
        match set {
            WordSet::Literal(items) => Ok(items.clone()),
            WordSet::Const(name) => {
                let def = self
                    .consts
                    .iter()
                    .find(|item| item.name == *name)
                    .ok_or_else(|| ComparePlanError::UnknownConst(name.clone()))?;
                let ConstValue::Words(items) = &def.value else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                Ok(items.clone())
            }
            WordSet::Param(name) => Err(ComparePlanError::UndeclaredParam(name.clone())),
        }
    }

    /// Resolve a `TupleWordSet` against `consts`.
    fn resolve_tuple_set(
        &self,
        set: &TupleWordSet,
    ) -> Result<Vec<Vec<WordText>>, ComparePlanError> {
        let rows = match set {
            TupleWordSet::Literal(items) => items,
            TupleWordSet::Const(name) => {
                let def = self
                    .consts
                    .iter()
                    .find(|item| item.name == *name)
                    .ok_or_else(|| ComparePlanError::UnknownConst(name.clone()))?;
                let ConstValue::Tuples(items) = &def.value else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                items
            }
        };
        let Some(first) = rows.first() else {
            return Err(ComparePlanError::InvalidExpression);
        };
        if first.len() < 2 || rows.iter().any(|row| row.len() != first.len()) {
            return Err(ComparePlanError::InvalidExpression);
        }
        Ok(rows.clone())
    }
}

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
enum StripSide {
    /// Strip prefix.
    Prefix,
    /// Strip suffix.
    Suffix,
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

/// Lower a non-compound leaf `WrittenValue`.
fn lower_expr_leaf(
    value: &WrittenValue,
    env: &CompareEnv<'_>,
) -> Result<CompareExpr, ComparePlanError> {
    match value {
        WrittenValue::Property(alias, column) => {
            Ok(CompareExpr::Column(env.resolve_column(alias, column)?))
        }
        WrittenValue::Bytes(word) => Ok(CompareExpr::Text(word.clone())),
        WrittenValue::Number(num) => Ok(CompareExpr::Number(*num)),
        WrittenValue::ByteSet(set) => Ok(CompareExpr::TextSet(env.resolve_word_set(set)?)),
        WrittenValue::NumberSet(NumberSet::Literal(items)) => {
            Ok(CompareExpr::NumberSet(items.clone()))
        }
        WrittenValue::NumberSet(NumberSet::Param(name)) | WrittenValue::Param(name) => {
            Err(ComparePlanError::UndeclaredParam(name.clone()))
        }
        WrittenValue::TupleSet(set) => Ok(CompareExpr::TupleSet(env.resolve_tuple_set(set)?)),
        WrittenValue::Path(_)
        | WrittenValue::Tuple(_)
        | WrittenValue::Add(..)
        | WrittenValue::Subtract(..)
        | WrittenValue::Call(..) => Err(ComparePlanError::InvalidExpression),
    }
}

/// Enqueue children for a Stage-2 scalar function call (`concat`, `capture`, `lower`, `strip_prefix`, `strip_suffix`, `len`, `natural_key`).
fn enqueue_call<'a>(
    func: &str,
    args: &'a [WrittenValue],
    work: &mut Vec<LowerExprWork<'a>>,
) -> Result<(), ComparePlanError> {
    match (func, args) {
        ("concat", [_, rest @ ..]) if !rest.is_empty() => {
            work.push(LowerExprWork::BuildConcat(args.len()));
            work.extend(args.iter().rev().map(LowerExprWork::Visit));
            Ok(())
        }
        ("capture", [source, WrittenValue::Bytes(pattern)]) => {
            work.push(LowerExprWork::BuildCapture(pattern));
            work.push(LowerExprWork::Visit(source));
            Ok(())
        }
        ("strip_prefix", [source, WrittenValue::Bytes(affix)]) => {
            work.push(LowerExprWork::BuildStrip(affix, StripSide::Prefix));
            work.push(LowerExprWork::Visit(source));
            Ok(())
        }
        ("strip_suffix", [source, WrittenValue::Bytes(affix)]) => {
            work.push(LowerExprWork::BuildStrip(affix, StripSide::Suffix));
            work.push(LowerExprWork::Visit(source));
            Ok(())
        }
        ("lower", [source]) => {
            work.push(LowerExprWork::BuildUnaryText(UnaryTextOp::Lower));
            work.push(LowerExprWork::Visit(source));
            Ok(())
        }
        ("len", [source]) => {
            work.push(LowerExprWork::BuildUnaryText(UnaryTextOp::Len));
            work.push(LowerExprWork::Visit(source));
            Ok(())
        }
        ("natural_key", [source]) => {
            work.push(LowerExprWork::BuildUnaryText(UnaryTextOp::NaturalKey));
            work.push(LowerExprWork::Visit(source));
            Ok(())
        }
        _ => Err(ComparePlanError::InvalidExpression),
    }
}

/// Pop the last `count` lowered expressions and push a `CompareExpr::Tuple`.
fn finish_tuple(values: &mut Vec<CompareExpr>, count: usize) {
    let start = values.len().saturating_sub(count);
    let items = values.drain(start..).collect();
    values.push(CompareExpr::Tuple(items));
}

/// Pop the top two numeric expressions and combine them as `Add` or `Subtract`.
fn finish_arithmetic(
    values: &mut Vec<CompareExpr>,
    is_add: ArithmeticOp,
) -> Result<(), ComparePlanError> {
    let (Some(right), Some(left)) = (values.pop(), values.pop()) else {
        return Err(ComparePlanError::InvalidExpression);
    };
    if expr_domain(&left) != ExprDomain::Number || expr_domain(&right) != ExprDomain::Number {
        return Err(ComparePlanError::InvalidExpression);
    }
    let expr = match is_add {
        ArithmeticOp::Add => CompareExpr::Add(Box::new(left), Box::new(right)),
        ArithmeticOp::Subtract => CompareExpr::Subtract(Box::new(left), Box::new(right)),
    };
    values.push(expr);
    Ok(())
}

/// Closed arithmetic operator kind.
#[derive(Clone, Copy)]
enum ArithmeticOp {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
}

/// Left-fold the last `count` text-like expressions into a `CompareExpr::Concat` chain.
fn finish_concat(values: &mut Vec<CompareExpr>, count: usize) -> Result<(), ComparePlanError> {
    let start = values.len().saturating_sub(count);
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

/// Validate and wrap the top text-like expression in `CompareExpr::Capture`.
fn finish_capture(
    values: &mut Vec<CompareExpr>,
    pattern: &WordText,
) -> Result<(), ComparePlanError> {
    let Some(input) = values.pop() else {
        return Err(ComparePlanError::InvalidExpression);
    };
    if expr_domain(&input) != ExprDomain::TextLike {
        return Err(ComparePlanError::InvalidExpression);
    }
    validate_text_regex(pattern.as_ref())?;
    values.push(CompareExpr::Capture(Box::new(input), pattern.clone()));
    Ok(())
}

/// Wrap the top text-like expression in `StripPrefix` or `StripSuffix`.
fn finish_strip(
    values: &mut Vec<CompareExpr>,
    affix: &WordText,
    side: StripSide,
) -> Result<(), ComparePlanError> {
    let Some(input) = values.pop() else {
        return Err(ComparePlanError::InvalidExpression);
    };
    if expr_domain(&input) != ExprDomain::TextLike {
        return Err(ComparePlanError::InvalidExpression);
    }
    let expr = match side {
        StripSide::Prefix => CompareExpr::StripPrefix(Box::new(input), affix.clone()),
        StripSide::Suffix => CompareExpr::StripSuffix(Box::new(input), affix.clone()),
    };
    values.push(expr);
    Ok(())
}

/// Wrap the top text-like expression in `Lower`, `CharLen`, or `NaturalKey`.
fn finish_unary_text(
    values: &mut Vec<CompareExpr>,
    op: UnaryTextOp,
) -> Result<(), ComparePlanError> {
    let Some(input) = values.pop() else {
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
    values.push(expr);
    Ok(())
}

/// Lower one Stage-2 scalar expression iteratively.
pub(super) fn lower_expr(
    value: &WrittenValue,
    env: &CompareEnv<'_>,
) -> Result<CompareExpr, ComparePlanError> {
    let mut work = vec![LowerExprWork::Visit(value)];
    let mut values = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            LowerExprWork::Visit(cur) => match cur {
                WrittenValue::Tuple(items) => {
                    if items.len() < 2 {
                        return Err(ComparePlanError::InvalidExpression);
                    }
                    work.push(LowerExprWork::BuildTuple(items.len()));
                    work.extend(items.iter().rev().map(LowerExprWork::Visit));
                }
                WrittenValue::Add(lhs, rhs) => {
                    work.push(LowerExprWork::BuildAdd);
                    work.push(LowerExprWork::Visit(rhs));
                    work.push(LowerExprWork::Visit(lhs));
                }
                WrittenValue::Subtract(lhs, rhs) => {
                    work.push(LowerExprWork::BuildSubtract);
                    work.push(LowerExprWork::Visit(rhs));
                    work.push(LowerExprWork::Visit(lhs));
                }
                WrittenValue::Call(func, args) => enqueue_call(func.as_ref(), args, &mut work)?,
                WrittenValue::Property(..)
                | WrittenValue::Bytes(_)
                | WrittenValue::Number(_)
                | WrittenValue::ByteSet(_)
                | WrittenValue::NumberSet(_)
                | WrittenValue::Param(_)
                | WrittenValue::TupleSet(_)
                | WrittenValue::Path(_) => values.push(lower_expr_leaf(cur, env)?),
            },
            LowerExprWork::BuildTuple(count) => finish_tuple(&mut values, count),
            LowerExprWork::BuildAdd => finish_arithmetic(&mut values, ArithmeticOp::Add)?,
            LowerExprWork::BuildSubtract => finish_arithmetic(&mut values, ArithmeticOp::Subtract)?,
            LowerExprWork::BuildConcat(count) => finish_concat(&mut values, count)?,
            LowerExprWork::BuildCapture(pattern) => finish_capture(&mut values, pattern)?,
            LowerExprWork::BuildStrip(affix, side) => finish_strip(&mut values, affix, side)?,
            LowerExprWork::BuildUnaryText(op) => finish_unary_text(&mut values, op)?,
        }
    }
    values.pop().ok_or(ComparePlanError::InvalidExpression)
}

/// Closed order classification for tuple comparisons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TupleOrdering {
    /// Equality / set membership comparison.
    Unordered,
    /// Ordering comparison (`<`, `<=`, `>`, `>=`).
    Ordered,
}

/// Validate one zipped pair of tuple item slices and enqueue any nested tuple pairs.
fn validate_tuple_pair_items<'a>(
    l_items: &'a [CompareExpr],
    r_items: &'a [CompareExpr],
    ordering: TupleOrdering,
    stack: &mut Vec<(&'a CompareExpr, &'a CompareExpr)>,
) -> Result<(), ComparePlanError> {
    for (l_item, r_item) in l_items.iter().zip(r_items) {
        let l_dom = expr_domain(l_item);
        let r_dom = expr_domain(r_item);
        if l_dom != r_dom {
            return Err(ComparePlanError::InvalidExpression);
        }
        if ordering == TupleOrdering::Ordered && l_dom == ExprDomain::Span {
            return Err(ComparePlanError::InvalidExpression);
        }
        if matches!(l_dom, ExprDomain::Tuple(_)) {
            stack.push((l_item, r_item));
        }
    }
    Ok(())
}

/// Closed verdict for whether all tuple elements have `ExprDomain::TextLike`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextTupleCheck {
    /// All elements are text-like.
    AllText,
    /// At least one element is not text-like.
    HasNonText,
}

/// Check whether every element of `items` has `ExprDomain::TextLike`.
fn check_all_text_like(items: &[CompareExpr]) -> TextTupleCheck {
    if items
        .iter()
        .all(|item| expr_domain(item) == ExprDomain::TextLike)
    {
        TextTupleCheck::AllText
    } else {
        TextTupleCheck::HasNonText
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
    let mut stack = vec![(left, right)];
    while let Some((lhs, rhs)) = stack.pop() {
        match (lhs, rhs) {
            (CompareExpr::Tuple(l_items), CompareExpr::Tuple(r_items)) => {
                if l_items.len() != r_items.len() {
                    return Err(ComparePlanError::InvalidExpression);
                }
                validate_tuple_pair_items(l_items, r_items, ordering, &mut stack)?;
            }
            (CompareExpr::Tuple(l_items), CompareExpr::TupleSet(_)) => {
                if ordering == TupleOrdering::Ordered
                    || check_all_text_like(l_items) == TextTupleCheck::HasNonText
                {
                    return Err(ComparePlanError::InvalidExpression);
                }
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
